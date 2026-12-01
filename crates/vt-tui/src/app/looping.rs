//! The Looper machine (#289): `Space L` and `:looper` telling the cursor's track's Looper what to
//! do, keeping its buffers supplied, and taking in its layers as they're done. What it keeps and
//! how it says so are in [`crate::services::looping`].

use std::sync::Arc;

use vt_engine::engine::Transport;
use vt_engine::link::Command;
use vt_engine::looper::{Blank, LoopMode, LooperEvent, LooperPress, NewLoop};
use vt_engine::recorder::write_recording;
use vt_model::action::Action;
use vt_model::bank::{BankEntry, ContentHash, Points, Source};
use vt_model::growing::Growing;
use vt_model::looper::{
    LOOP_FADE, Layer, LayerShape, Loop, LoopAction, MOST_LAYERS, length_name, render_cycle, whole,
};
use vt_model::sample::SampleData;
use vt_model::samples::{Frames, SampleId, SamplePool};
use vt_model::song::{Machine, Song};

use crate::app::App;
use crate::services::looping::{LooperLine, Supplied};
use crate::services::sampling::MOST_SECONDS;

/// How many buffers each Looper is kept ahead.
const AHEAD_BLANKS: usize = 2;
/// How far ahead of what's written chunks are made, in seconds, past the loop's own length.
const AHEAD_SECONDS: u64 = 4;

/// Whether a song's track is a Looper.
fn is_looper(song: &Song, track: usize) -> bool {
    song.tracks
        .get(track)
        .is_some_and(|track| track.is_sound() && track.machine == Machine::Looper)
}

/// A track as the status line names it.
fn track_name(song: &Song, track: usize) -> String {
    match song.tracks.get(track) {
        Some(found) if !found.name.is_empty() => format!("{:02} {}", track + 1, found.name),
        _ => format!("{:02}", track + 1),
    }
}

/// Every frame of a loop's layers, as the pool holds them at the program's rate, those it doesn't
/// as silence, each shape counted at that rate as the engine counts it.
fn layer_frames<'a>(
    looped: &Loop,
    pool: &'a SamplePool,
    rate: u32,
) -> Vec<(LayerShape, Frames<'a>)> {
    let recount = looped.recount(rate);
    looped
        .layers
        .iter()
        .map(|layer| {
            let frames = pool
                .id_of(&layer.source.path)
                .and_then(|id| pool.frames(id))
                .unwrap_or(Frames::Loaded(&[]));
            (recount.shape(layer.shape), frames)
        })
        .collect()
}

/// A loop's length counted at a rate, as the engine plays it.
fn frames_at(looped: &Loop, rate: u32) -> u64 {
    looped.recount(rate).frame(looped.frames)
}

impl App {
    /// `Space L` and `:looper`: tell the cursor's track's Looper what to do, keep its loop as a new
    /// bank entry, or take its loop away.
    pub(crate) fn looper_line(&mut self, line: LooperLine) {
        let track = self.services.cursor.track;
        if !is_looper(self.song(), track) {
            self.services.status = format!(
                "Track {} isn't a Looper: choose Looper as its machine on the Sound page",
                track_name(self.song(), track)
            );
            return;
        }
        let press = match line {
            LooperLine::Keep => return self.keep_loop(track),
            LooperLine::Clear => return self.clear_loop(track),
            LooperLine::Next => LooperPress::Next,
            LooperLine::Do(action) => LooperPress::Do(action),
        };
        if !self.audio_page.audio.running {
            self.services.status =
                "Audio has stopped, so nothing loops. Space 9 L chooses a device".to_owned();
            return;
        }
        if self.audio_page.audio.input.is_none() {
            self.services.status =
                "No input is open, so the Looper records silence: Space 9 L, then Input".to_owned();
        }
        if !self.services.handle.send(Command::Looper { track, press }) {
            self.services.status = "Audio has stopped, so nothing loops".to_owned();
            return;
        }
        let action = match press {
            LooperPress::Do(action) => Some(action),
            LooperPress::Next => self.next_looper_action(track),
        };
        if let Some(action) = action
            && self.audio_page.audio.input.is_some()
        {
            self.services.status = self.looper_said(track, action);
        }
    }

    /// What `Space L` does next on a track's Looper, as the engine last said it was, if it said.
    fn next_looper_action(&self, track: usize) -> Option<LoopAction> {
        let shown = self.services.reported.looper?;
        let has_loop = self.song().tracks.get(track)?.looped.is_some() || shown.frames > 0;
        Some(match shown.mode {
            LoopMode::Recording if self.song().tracks[track].loop_length.is_some() => {
                LoopAction::Overdub
            }
            LoopMode::Recording | LoopMode::Overdubbing => LoopAction::Play,
            LoopMode::Playing => LoopAction::Overdub,
            LoopMode::Stopped if has_loop => LoopAction::Play,
            LoopMode::Stopped => LoopAction::Record,
        })
    }

    /// What the status line says of an action asked of a Looper.
    fn looper_said(&self, track: usize, action: LoopAction) -> String {
        let name = track_name(self.song(), track);
        let length = self.song().tracks[track].loop_length;
        let playing = self.services.reported.transport == Transport::Playing;
        let when = |grid: bool| match (playing, grid) {
            (false, _) => " as the song starts",
            (true, true) => " on the grid",
            (true, false) => "",
        };
        match action {
            LoopAction::Record => format!(
                "Looper {name} records {}{}",
                length_name(length),
                when(length.is_some())
            ),
            LoopAction::Overdub => format!("Looper {name} overdubs{}", when(false)),
            LoopAction::Play => format!("Looper {name} plays{}", when(false)),
            LoopAction::Stop => format!("Looper {name} stops"),
        }
    }

    /// `:looper clear`: stop the Looper and take its loop away, as an undo step.
    fn clear_loop(&mut self, track: usize) {
        self.services.handle.send(Command::Looper {
            track,
            press: LooperPress::Do(LoopAction::Stop),
        });
        if self.song().tracks[track].looped.is_none() {
            self.services.status = format!("Looper {} has no loop", track_name(self.song(), track));
            return;
        }
        self.services.apply(&Action::SetLoop {
            track,
            looped: None,
        });
        self.services.status = format!(
            "Looper {}'s loop taken away: u brings it back",
            track_name(self.song(), track)
        );
    }

    /// `:looper keep`: render the loop once round, every layer as it plays, into a new bank
    /// entry in `samples/`, lasting its steps, so the sample page can slice, cut and freeze it.
    fn keep_loop(&mut self, track: usize) {
        let name = track_name(self.song(), track);
        let Some(looped) = self.song().tracks[track].looped.clone() else {
            self.services.status = format!("Looper {name} has no loop to keep");
            return;
        };
        if self.services.live.read_only {
            self.services.status =
                "This song is read-only, so nothing is written into its folder".to_owned();
            return;
        }
        let Some(number) = self.song().bank.free() else {
            self.services.status =
                "The bank is full, at 255 samples: :bank clean removes those nothing plays"
                    .to_owned();
            return;
        };
        let pool = Arc::clone(&self.services.samples);
        let rate = self.services.rate;
        let layers = layer_frames(&looped, &pool, rate);
        let recount = looped.recount(rate);
        let length = frames_at(&looped, rate);
        let frames = render_cycle(&layers, 0..layers.len(), length, recount.tail());
        drop(layers);
        // Written as `:resample` writes, a new file named by its hash, never over another.
        let entry_name = format!("loop {}", track_name(self.song(), track));
        let source =
            match self
                .services
                .write_sample(&entry_name, &frames, &Points::default(), None)
            {
                Ok((source, _)) => source,
                Err(error) => {
                    self.services.status = format!("The loop couldn't be written: {error}");
                    return;
                }
            };
        let mut entry = BankEntry::of_file(source.path, source.hash);
        entry.name = entry_name;
        entry.edit.hints.set_length_steps(Some(looped.steps));
        self.services.apply(&Action::SetBankEntry {
            number,
            entry: Some(entry),
        });
        let seconds = length as f64 / f64::from(rate);
        self.services.status = format!(
            "Kept Looper {name}'s loop as {number:02X}, {seconds:.2} s over {} steps. SMP {number:02X} plays it",
            looped.steps
        );
    }

    /// Write a layer's frames to a file as a 32-bit float WAV, in stereo so it reads back exactly
    /// as it played, and give its hash.
    fn write_layer(
        &self,
        file: &std::path::Path,
        frames: &[[f32; 2]],
    ) -> std::io::Result<ContentHash> {
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent)?;
        }
        write_recording(file, self.services.rate, frames, false)?;
        ContentHash::of_file(file)
    }

    /// Count a file as written this session, to remove on quitting unless the saved song plays it.
    fn note_made(&mut self, file: &std::path::Path, folder: Option<std::path::PathBuf>) {
        if !self.sampling.made.iter().any(|(made, _)| made == file) {
            self.sampling.made.push((file.to_path_buf(), folder));
        }
    }

    /// The audio has changed, so the engine's Loopers and their buffers are gone.
    pub(crate) fn lose_loopers(&mut self) {
        let lost: Vec<String> = self
            .looping
            .supplied
            .drain(..)
            .chain(self.looping.taken.drain(..))
            .map(|supplied| supplied.path)
            .collect();
        let mut pool = SamplePool::clone(&self.services.samples);
        for path in &lost {
            pool.let_go(path);
        }
        self.services.samples = Arc::new(pool);
        self.looping.refused = false;
    }

    /// Each frame: take in what the Loopers say, keep each supplied with buffers, and make room
    /// ahead of what they write.
    pub(crate) fn follow_loopers(&mut self) {
        while let Some(event) = self.services.handle.looper_event() {
            match event {
                LooperEvent::Took { id, .. } => {
                    if let Some(at) = self
                        .looping
                        .supplied
                        .iter()
                        .position(|supplied| supplied.blank.id == id)
                    {
                        let taken = self.looping.supplied.remove(at);
                        self.looping.taken.push(taken);
                    }
                }
                LooperEvent::Layer {
                    track,
                    id,
                    take,
                    shape,
                    new_loop,
                } => self.layer_done(track, id, &take, shape, new_loop),
                LooperEvent::Dropped { id, .. } => {
                    let found = self
                        .looping
                        .supplied
                        .iter()
                        .position(|supplied| supplied.blank.id == id)
                        .map(|at| self.looping.supplied.remove(at))
                        .or_else(|| {
                            self.looping
                                .taken
                                .iter()
                                .position(|supplied| supplied.blank.id == id)
                                .map(|at| self.looping.taken.remove(at))
                        });
                    if let Some(found) = found {
                        let mut pool = SamplePool::clone(&self.services.samples);
                        pool.let_go(&found.path);
                        self.services.samples = Arc::new(pool);
                    }
                }
                // Freed here, off the audio thread.
                LooperEvent::Spent { take } => drop(take),
            }
        }
        self.supply_loopers();
        let rate = u64::from(self.services.rate);
        for supplied in self.looping.supplied.iter().chain(&self.looping.taken) {
            let length = self
                .song()
                .tracks
                .get(supplied.track)
                .and_then(|track| track.looped.as_ref())
                .map_or(0, |looped| frames_at(looped, self.services.rate));
            supplied
                .blank
                .take
                .make_room(rate * AHEAD_SECONDS + length + LOOP_FADE);
        }
    }

    /// Keep each Looper track two buffers ahead, each in the pool under the file it will be
    /// written to.
    fn supply_loopers(&mut self) {
        if self.looping.refused || !self.audio_page.audio.running || self.services.live.read_only {
            return;
        }
        let tracks = self.song().tracks.len();
        for track in 0..tracks {
            if !is_looper(self.song(), track) {
                continue;
            }
            let have = self
                .looping
                .supplied
                .iter()
                .filter(|supplied| supplied.track == track)
                .count();
            for _ in have..AHEAD_BLANKS {
                if !self.supply(track) {
                    self.looping.refused = true;
                    return;
                }
            }
        }
    }

    /// Give a Looper a buffer, with room for its loop and some seconds more: whether the audio
    /// took it.
    fn supply(&mut self, track: usize) -> bool {
        let rate = u64::from(self.services.rate);
        let length = self.song().tracks[track]
            .looped
            .as_ref()
            .map_or(0, |looped| frames_at(looped, self.services.rate));
        let take = Growing::new(rate * MOST_SECONDS + length);
        take.make_room(rate * AHEAD_SECONDS + length + LOOP_FADE);
        let take = Arc::new(take);
        // A name another buffer holds in the pool, its file not written yet, is passed over.
        let (mut file, mut path, mut folder);
        loop {
            (_, file, path, folder) = self.fresh_file();
            if self.services.samples.id_of(&path).is_none() {
                break;
            }
        }
        let mut pool = SamplePool::clone(&self.services.samples);
        let id = pool.insert_growing(&path, Arc::clone(&take));
        self.services.samples = Arc::new(pool);
        let blank = Blank {
            id,
            take: Arc::clone(&take),
        };
        if self.services.handle.supply_looper(track, blank).is_err() {
            let mut pool = SamplePool::clone(&self.services.samples);
            pool.let_go(&path);
            self.services.samples = Arc::new(pool);
            return false;
        }
        self.looping.supplied.push(Supplied {
            track,
            blank: Blank { id, take },
            path,
            file,
            folder,
        });
        true
    }

    /// A Looper's pass is done: write it, and add it to the track's loop as an undo step, or
    /// make it a new loop. Past the most layers kept, the two oldest are rendered into one in the
    /// same step. The pool holds it loaded from now, which tells the engine a version has it.
    fn layer_done(
        &mut self,
        track: usize,
        id: SampleId,
        take: &Arc<Growing>,
        shape: LayerShape,
        new_loop: Option<NewLoop>,
    ) {
        let Some(at) = self
            .looping
            .taken
            .iter()
            .position(|supplied| supplied.blank.id == id)
        else {
            return;
        };
        let supplied = self.looping.taken.remove(at);
        let frames = take.to_frames();
        let hash = match self.write_layer(&supplied.file, &frames) {
            Ok(hash) => hash,
            Err(error) => {
                self.services.status = format!("The Looper's layer couldn't be written: {error}");
                ContentHash::UNKNOWN
            }
        };
        self.note_made(&supplied.file, supplied.folder.clone());
        let mut pool = SamplePool::clone(&self.services.samples);
        pool.finish_growing(id, SampleData { frames });
        self.services.samples = Arc::new(pool);
        let layer = Layer {
            source: Source {
                path: supplied.path.clone(),
                hash,
            },
            shape,
        };
        let looped = match new_loop {
            Some(new_loop) => Some(Loop {
                rate: new_loop.rate,
                frames: new_loop.frames,
                steps: new_loop.steps,
                layers: vec![layer],
            }),
            None => self
                .song()
                .tracks
                .get(track)
                .and_then(|found| found.looped.clone())
                .map(|mut looped| {
                    // Recorded at the program's rate, its shape is counted at the loop's.
                    let recount = looped.recount(self.services.rate).back();
                    looped.layers.push(Layer {
                        shape: recount.shape(layer.shape),
                        ..layer
                    });
                    looped
                }),
        };
        let looped = looped.filter(|_| is_looper(self.song(), track));
        let Some(mut looped) = looped else {
            // No loop to add it to: the version still needs the pool, so the engine lets it go.
            self.services.publish();
            return;
        };
        if looped.layers.len() > MOST_LAYERS {
            self.merge_oldest(&mut looped);
        }
        let layers = looped.layers.len();
        let name = track_name(self.song(), track);
        let committed = self.services.applied(&Action::SetLoop {
            track,
            looped: Some(looped),
        });
        if !committed {
            self.services.publish();
            return;
        }
        let said = match new_loop {
            Some(new_loop) => format!(
                "Looper {name} has a loop of {} steps: u takes it back",
                new_loop.steps
            ),
            None => format!("Looper {name} has {layers} layers: u takes the last back"),
        };
        self.services.status = said;
    }

    /// Render a loop's two oldest layers into one, as they sounded with those after them, and
    /// put it in their place.
    fn merge_oldest(&mut self, looped: &mut Loop) {
        let pool = Arc::clone(&self.services.samples);
        let rate = self.services.rate;
        let layers = layer_frames(looped, &pool, rate);
        let tail = looped.recount(rate).tail();
        let frames = render_cycle(&layers, 0..2, frames_at(looped, rate), tail);
        drop(layers);
        // A new file named by its hash, never over another, as `:resample` writes.
        let source =
            match self
                .services
                .write_sample("loop layers", &frames, &Points::default(), None)
            {
                Ok((source, _)) => source,
                Err(error) => {
                    // Unwritten, the two stay as they are, a layer past the most for now.
                    self.services.status =
                        format!("The Looper's layers couldn't be merged: {error}");
                    return;
                }
            };
        // Written at the program's rate, the pool converting it as it does every layer, but
        // counted at the loop's, as its other layers are.
        let merged = Layer {
            source,
            shape: whole(looped.frames),
        };
        looped.layers.splice(0..2, [merged]);
    }
}
