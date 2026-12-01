//! Recording a new sample, `Space R`: starting and stopping it, following it as it's
//! written, and what the sample page shows while it is. It's `App`'s, as the recording is
//! `App`'s and stopping it shows the sample page; what it records from and how it says so
//! are in [`crate::services::sampling`].

use std::path::{Path, PathBuf};
use std::sync::Arc;

use vt_engine::link::Command;
use vt_engine::recorder::{
    Ending, RecordQuantise, Recorded, RecorderEvent, Trigged, is_mono, margin_frames,
    write_recording,
};
use vt_model::action::Action;
use vt_model::bank::{BankEntry, ContentHash};
use vt_model::growing::Growing;
use vt_model::project;
use vt_model::sample::SampleData;
use vt_model::samples::SamplePool;
use vt_model::song::Song;

use crate::app::App;
use crate::input::mode::View;
use crate::pages::sample::Shown;
use crate::services::sampling::{
    Live, MOST_SECONDS, Primed, RecordWhat, Source, has_rec, still_recording,
};

/// How far ahead of what's written chunks are made, in seconds, so a slow frame here never leaves
/// the recorder without room.
const AHEAD_SECONDS: u64 = 4;

/// A source as the status line names it.
fn source_name(song: &Song, source: Source) -> String {
    match source {
        Source::Master => "the master".to_owned(),
        Source::Input => "the input".to_owned(),
        Source::Track(index) => match song.tracks.get(index) {
            Some(track) if !track.name.is_empty() => {
                format!("track {:02} {}", index + 1, track.name)
            }
            _ => format!("track {:02}", index + 1),
        },
    }
}

/// When a recording waits for, in words.
fn on(quantise: RecordQuantise) -> String {
    match quantise {
        RecordQuantise::Now => "now".to_owned(),
        RecordQuantise::Beat => "on the next beat".to_owned(),
        RecordQuantise::Bar => "on the next bar".to_owned(),
        RecordQuantise::Threshold(db) => format!("once it passes {db} dBFS"),
        RecordQuantise::Trig => "at a step's REC".to_owned(),
    }
}

/// Whether a song's entry at a number plays a path.
fn plays(song: &Song, number: u8, path: &str) -> bool {
    song.bank
        .get(number)
        .and_then(BankEntry::source)
        .is_some_and(|source| source.path == path)
}

/// A song without its entry at a number.
fn without(song: &Song, number: u8) -> Song {
    let mut song = song.clone();
    song.bank.set(number, None);
    song
}

/// Whether a song saved in a folder plays a file.
fn plays_file(song: &Song, folder: &Path, file: &Path) -> bool {
    let layers = vt_model::looper::loop_sources(song);
    song.bank
        .iter()
        .flat_map(|(_, entry)| entry.sources())
        .chain(layers)
        .any(|source| project::resolve_sample(Some(folder), &source.path) == file)
}

impl App {
    /// `Space R` and the sample page's `R`: record what's set up, or stop the recording going on.
    pub(crate) fn toggle_sampling(&mut self) {
        if self.sampling.live.is_some() {
            self.stop_sampling();
        } else {
            let from_page = self.modes.view == View::Sample;
            self.start_sampling(from_page);
        }
    }

    /// `:record`: set up what's recorded and when, from what's given, and start.
    pub(crate) fn record_command(
        &mut self,
        what: Option<RecordWhat>,
        quantise: Option<RecordQuantise>,
    ) {
        if let Some(live) = &self.sampling.live {
            self.services.status = format!(
                "Already recording into {:02X}: Space R or :record stop stops it",
                live.number
            );
            return;
        }
        let source = match what {
            None => None,
            Some(RecordWhat::Master) => Some(Source::Master),
            Some(RecordWhat::Input) => Some(Source::Input),
            Some(RecordWhat::ThisTrack) => Some(Source::Track(self.services.cursor.track)),
            Some(RecordWhat::Track(number)) => {
                let sounds = self.song().sound_tracks();
                if number == 0 || number > sounds {
                    self.services.status = format!(":record takes a track from 1 to {sounds}");
                    return;
                }
                Some(Source::Track(number - 1))
            }
        };
        if let Some(source) = source {
            self.sampling.source = source;
        }
        if let Some(quantise) = quantise {
            self.sampling.quantise = quantise;
        }
        let from_page = self.modes.view == View::Sample;
        self.start_sampling(from_page);
    }

    /// Start recording what's set up into a new bank entry.
    fn start_sampling(&mut self, from_page: bool) {
        let source = self.sampling.source;
        let quantise = self.sampling.quantise;
        if self.services.live.read_only {
            self.services.status =
                "This song is read-only, so nothing is recorded into its folder".to_owned();
            return;
        }
        if source == Source::Input && self.audio_page.audio.input.is_none() {
            self.services.status =
                "No input is open: Space 9 L, then Input, chooses one".to_owned();
            return;
        }
        if let Source::Track(index) = source
            && index >= self.song().tracks.len()
        {
            self.services.status = format!("There's no track {:02} to record", index + 1);
            return;
        }
        let Some(number) = self.song().bank.free() else {
            self.services.status =
                "The bank is full, at 255 samples: :bank clean removes those nothing plays"
                    .to_owned();
            return;
        };
        let (name, file, path, folder) = self.fresh_file();
        let take = self.fresh_take();
        // The recorder's waiting for a `REC` is taken back as this starts.
        self.sampling.primed = None;
        let mut pool = SamplePool::clone(&self.services.samples);
        let id = pool.insert_growing(&path, Arc::clone(&take));
        self.services.samples = Arc::new(pool);
        let mut entry = BankEntry::of_file(path.clone(), ContentHash::UNKNOWN);
        entry.name = name;
        entry.edit.points.start = margin_frames(self.services.rate);
        self.services.apply(&Action::SetBankEntry {
            number,
            entry: Some(entry),
        });
        let latency = match source {
            Source::Input => self.input_latency(),
            Source::Master | Source::Track(_) => 0,
        };
        let sent =
            self.services
                .handle
                .record(Arc::clone(&take), source.engine(), quantise, latency);
        let live = Live {
            take,
            number,
            path,
            file,
            folder,
            id,
            source,
            quantise,
            latency,
            started: false,
            stopping: false,
            from_page,
            trigged: false,
        };
        if !sent {
            self.drop_recording(&live);
            self.services.status =
                "Audio has stopped, so nothing records. Space 9 L chooses a device".to_owned();
            return;
        }
        let waits = match (quantise, self.services.reported.transport) {
            (RecordQuantise::Now | RecordQuantise::Threshold(_), _)
            | (_, vt_engine::engine::Transport::Playing) => on(quantise),
            _ => "as the song starts".to_owned(),
        };
        self.services.status = format!(
            "Recording {} into {number:02X} {waits}: Space R stops it",
            source_name(self.song(), source)
        );
        self.sampling.live = Some(live);
    }

    /// A file for a new recording, named afresh: its name, the file, the path its entry plays,
    /// and the project it's recorded in, if the song is saved, or the system's temporary folder.
    pub(super) fn fresh_file(&mut self) -> (String, PathBuf, String, Option<PathBuf>) {
        let (folder, files) = match &self.services.folder {
            Some(folder) => (Some(folder.clone()), folder.join("samples")),
            None => (None, std::env::temp_dir().join("vimtracker-recordings")),
        };
        let name = self
            .services
            .names
            .fresh(|name| files.join(format!("{name}.wav")).exists());
        let file = files.join(format!("{name}.wav"));
        let path = match &folder {
            Some(_) => format!("samples/{name}.wav"),
            None => file.display().to_string(),
        };
        (name, file, path, folder)
    }

    /// A sample to record into, with room made for its first seconds.
    fn fresh_take(&self) -> Arc<Growing> {
        let take = Growing::new(u64::from(self.services.rate) * MOST_SECONDS);
        take.make_room(u64::from(self.services.rate) * AHEAD_SECONDS);
        Arc::new(take)
    }

    /// Keep the recorder waiting for a step's `REC` while the song has one and nothing else
    /// records, with what's set up, and take it back once the song has none, or what's set up
    /// has changed. A take a `REC` starts goes into the entry its track's `SMP` names.
    fn prime_for_recs(&mut self) {
        let song = Arc::clone(self.song());
        let recs = match &self.sampling.recs {
            Some((seen, recs)) if Arc::ptr_eq(seen, &song) => *recs,
            _ => {
                let recs = has_rec(&song);
                self.sampling.recs = Some((song, recs));
                recs
            }
        };
        let source = self.sampling.source;
        if let Some(primed) = &self.sampling.primed {
            if !recs || primed.source != source {
                self.services.handle.send(Command::CancelRecording);
                self.sampling.primed = None;
            }
            return;
        }
        let wanted = recs
            && self.sampling.live.is_none()
            && !self.sampling.prime_refused
            && !self.services.live.read_only
            && self.audio_page.audio.running
            && (source != Source::Input || self.audio_page.audio.input.is_some());
        if !wanted {
            return;
        }
        let latency = match source {
            Source::Input => self.input_latency(),
            Source::Master | Source::Track(_) => 0,
        };
        let take = self.fresh_take();
        let sent = self.services.handle.record(
            Arc::clone(&take),
            source.engine(),
            RecordQuantise::Trig,
            latency,
        );
        if sent {
            self.sampling.primed = Some(Primed {
                take,
                source,
                latency,
            });
        } else {
            self.sampling.prime_refused = true;
        }
    }

    /// A step's `REC` has started the take the recorder waited with: it goes into the entry the
    /// `REC`'s track names, recorded over in its own file if a `REC` recorded it this session,
    /// so a pattern resampling itself every loop keeps one entry and one file, or else replacing
    /// what the entry held as one undo step.
    fn start_trigged(&mut self, primed: Primed, trig: Trigged) {
        let number = trig.number;
        let rate = self.services.rate;
        let again = self
            .song()
            .bank
            .get(number)
            .and_then(BankEntry::source)
            .and_then(|source| {
                self.sampling
                    .retaken
                    .iter()
                    .find(|(path, _, _)| *path == source.path)
                    .cloned()
            });
        let (path, file, folder) = match again {
            Some(found) => found,
            None => {
                let (_, file, path, folder) = self.fresh_file();
                self.sampling
                    .retaken
                    .push((path.clone(), file.clone(), folder.clone()));
                (path, file, folder)
            }
        };
        let mut pool = SamplePool::clone(&self.services.samples);
        pool.forget(&path);
        let id = pool.insert_growing(&path, Arc::clone(&primed.take));
        self.services.samples = Arc::new(pool);
        let fresh = |name: String, play| {
            let mut entry = BankEntry::of_file(path.clone(), ContentHash::UNKNOWN);
            entry.name = name;
            entry.edit.play = play;
            entry.edit.points.start = margin_frames(rate);
            entry
        };
        if self
            .song()
            .bank
            .get(number)
            .and_then(BankEntry::source)
            .map(|source| &source.path)
            == Some(&path)
        {
            // Recorded over: every version playing the last take plays this one, from its start,
            // as named and played as it was.
            self.services.history.amend(|song| {
                let entry = song.bank.get(number)?;
                if entry.source().map(|source| &source.path) != Some(&path) {
                    return None;
                }
                let mut song = song.clone();
                let entry = fresh(entry.name.clone(), entry.edit.play);
                song.bank.set(number, Some(entry));
                Some(song)
            });
            self.services.dirty = true;
            self.after_history();
        } else {
            let name = Path::new(&path)
                .file_stem()
                .map_or_else(String::new, |stem| stem.to_string_lossy().into_owned());
            let entry = fresh(name, Default::default());
            self.services.apply(&Action::SetBankEntry {
                number,
                entry: Some(entry),
            });
        }
        self.sampling.live = Some(Live {
            take: primed.take,
            number,
            path,
            file,
            folder,
            id,
            source: primed.source,
            quantise: RecordQuantise::Trig,
            latency: primed.latency,
            started: true,
            stopping: false,
            from_page: false,
            trigged: true,
        });
    }

    /// How many frames late the input hears what plays: out through the output's buffer and
    /// device, and back in through the input's.
    fn input_latency(&self) -> u64 {
        let micros = self.audio_page.audio.latency_us + self.audio_page.audio.input_latency_us;
        micros * u64::from(self.services.rate) / 1_000_000
    }

    /// Stop the recording going on, on the beat or bar if it started on one while playing. One
    /// still waiting to start is taken back.
    pub(crate) fn stop_sampling(&mut self) {
        let Some(live) = &mut self.sampling.live else {
            self.services.status = "Nothing is recording".to_owned();
            return;
        };
        if !live.started {
            self.cancel_sampling();
            return;
        }
        live.stopping = true;
        let (quantise, latency, number) = (live.quantise, live.latency, live.number);
        self.services
            .handle
            .send(Command::StopRecording { quantise, latency });
        let playing = self.services.reported.transport == vt_engine::engine::Transport::Playing;
        let when = match quantise.steps() {
            Some(_) if playing => on(quantise),
            _ => "now".to_owned(),
        };
        self.services.status = format!("Stopping {number:02X} {when}");
    }

    /// `:record cancel`: take the recording back. It's never written, and its entry goes.
    pub(crate) fn cancel_sampling(&mut self) {
        let Some(live) = self.sampling.live.take() else {
            self.services.status = "Nothing is recording".to_owned();
            return;
        };
        self.services.handle.send(Command::CancelRecording);
        self.drop_recording(&live);
        self.services.status = format!("Recording into {:02X} taken back", live.number);
    }

    /// Take a recording's entry out of every version, and its sample out of the pool's paths.
    fn drop_recording(&mut self, live: &Live) {
        let (number, path) = (live.number, live.path.clone());
        self.services
            .history
            .amend(|song| plays(song, number, &path).then(|| without(song, number)));
        let mut pool = SamplePool::clone(&self.services.samples);
        pool.forget(&live.path);
        self.services.samples = Arc::new(pool);
        self.services.dirty = true;
        self.after_history();
    }

    /// The audio has changed, so the engine recording is gone: its recording goes too.
    pub(crate) fn lose_sampling(&mut self) {
        // The new audio's recorder waits for a `REC` afresh.
        self.sampling.primed = None;
        self.sampling.prime_refused = false;
        if let Some(live) = self.sampling.live.take() {
            self.drop_recording(&live);
            self.services.status = format!(
                "Recording into {:02X} dropped, as the audio changed",
                live.number
            );
        }
    }

    /// Each frame: keep chunks made ahead of the recording, and take in what the recorder says.
    pub(crate) fn follow_sampling(&mut self) {
        if let Some(live) = &self.sampling.live {
            live.take
                .make_room(u64::from(self.services.rate) * AHEAD_SECONDS);
        }
        while let Some(event) = self.services.handle.recorder_event() {
            match event {
                RecorderEvent::Started { take, trig: None } => {
                    if let Some(live) = &mut self.sampling.live
                        && Arc::ptr_eq(&live.take, &take)
                    {
                        live.started = true;
                    }
                }
                RecorderEvent::Started {
                    take,
                    trig: Some(trig),
                } => {
                    // One taken back since it started is dropped as it ends.
                    let ours = self
                        .sampling
                        .primed
                        .as_ref()
                        .is_some_and(|primed| Arc::ptr_eq(&primed.take, &take));
                    if ours
                        && self.sampling.live.is_none()
                        && let Some(primed) = self.sampling.primed.take()
                    {
                        self.start_trigged(primed, trig);
                    }
                }
                RecorderEvent::Ended(recorded) => self.recording_ended(recorded),
            }
        }
        self.prime_for_recs();
    }

    /// A recording has ended: keep it, unless it was taken back.
    fn recording_ended(&mut self, recorded: Recorded) {
        let ours = self
            .sampling
            .live
            .as_ref()
            .is_some_and(|live| Arc::ptr_eq(&live.take, &recorded.take));
        if !ours || recorded.ending == Ending::Cancelled {
            // Taken back here already, or one before it that was.
            return;
        }
        let Some(live) = self.sampling.live.take() else {
            return;
        };
        match self.keep_recording(&live, &recorded) {
            Ok(said) => self.services.status = said,
            Err(error) => {
                self.drop_recording(&live);
                self.services.status = format!("The recording couldn't be written: {error}");
            }
        }
    }

    /// Write a recording to its file and make its entry whole.
    fn keep_recording(&mut self, live: &Live, recorded: &Recorded) -> std::io::Result<String> {
        let mut frames = recorded.take.to_frames();
        let (before, end) = (recorded.before as usize, recorded.end as usize);
        let end = end.min(frames.len());
        let mono = is_mono(&frames[before.min(end)..end]);
        if let Some(parent) = live.file.parent() {
            std::fs::create_dir_all(parent)?;
        }
        write_recording(&live.file, self.services.rate, &frames, mono)?;
        let hash = ContentHash::of_file(&live.file)?;
        // A file a `REC` records over is counted once.
        if !self
            .sampling
            .made
            .iter()
            .any(|(file, _)| *file == live.file)
        {
            self.sampling
                .made
                .push((live.file.clone(), live.folder.clone()));
        }
        // As the file reads back: one side on both.
        if mono {
            for frame in &mut frames {
                frame[1] = frame[0];
            }
        }
        let total = frames.len() as u64;
        let mut pool = SamplePool::clone(&self.services.samples);
        pool.finish_growing(live.id, SampleData { frames });
        self.services.samples = Arc::new(pool);
        let (number, path) = (live.number, live.path.clone());
        let end = recorded.end;
        let steps = recorded.steps;
        self.services.history.amend(|song| {
            if !plays(song, number, &path) {
                return None;
            }
            let mut song = song.clone();
            let mut entry = song.bank.get(number)?.clone();
            for source in entry.sources_mut() {
                source.hash = hash;
            }
            if entry.edit.points.end.is_none() && end < total {
                entry.edit.points.end = Some(end);
            }
            if let Some(steps) = steps
                && entry.edit.hints.length_steps().is_none()
            {
                entry.edit.hints.set_length_steps(Some(steps as u32));
            }
            song.bank.set(number, Some(entry));
            Some(song)
        });
        self.services.dirty = true;
        self.after_history();
        if live.from_page || self.modes.view == View::Sample {
            self.sample_page.pinned = Some((self.services.cursor.track, number));
        }
        let seconds = (end - recorded.before) as f64 / f64::from(self.services.rate);
        let channels = if mono { "mono" } else { "stereo" };
        let full = match recorded.ending {
            Ending::Full => ", where it ran out of room",
            Ending::Stopped | Ending::Cancelled => "",
        };
        let title = self
            .song()
            .bank
            .get(number)
            .map_or_else(String::new, BankEntry::title);
        let by = if live.trigged {
            "REC recorded"
        } else {
            "Recorded"
        };
        Ok(format!(
            "{by} {number:02X} {title}, {seconds:.2} s in {channels}{full}. SMP {number:02X} plays it"
        ))
    }

    /// On quitting: remove each file recorded this session that the song as saved in its project
    /// doesn't play, or its autosave, and take back any recording going on.
    pub(crate) fn drop_unkept_recordings(&mut self) {
        if self.sampling.live.is_some() {
            self.cancel_sampling();
        }
        if self.sampling.primed.take().is_some() {
            self.services.handle.send(Command::CancelRecording);
        }
        for (file, folder) in std::mem::take(&mut self.sampling.made) {
            let kept = folder.as_deref().is_some_and(|folder| {
                let saved = [project::load_song(folder), project::load_autosave(folder)];
                saved
                    .iter()
                    .flatten()
                    .any(|song| plays_file(song, folder, &file))
            });
            if !kept {
                let _ = std::fs::remove_file(&file);
            }
        }
    }

    /// The recording's seconds so far, and its entry's number, for the status line: none while
    /// nothing records, and no seconds while it waits to start.
    pub(crate) fn sampling_shown(&self) -> Option<(u8, Option<f64>)> {
        let live = self.sampling.live.as_ref()?;
        let seconds = live.started.then(|| {
            let written = live
                .take
                .written()
                .saturating_sub(margin_frames(self.services.rate));
            written as f64 / f64::from(self.services.rate)
        });
        Some((live.number, seconds))
    }

    /// Why the sample page can't show an entry that's still recording, if it is one.
    pub fn still_recording(&self, number: u8) -> Option<String> {
        still_recording(self.sampling_shown(), number)
    }

    /// The bank entry the cursor's track plays, or one a jump chose for it, with its analysis, or
    /// why the sample page can't show it, as the recording here allows.
    pub fn sample_shown(&self) -> Result<Shown, String> {
        self.sample_page
            .shown_while(&self.services, self.sampling_shown())
    }

    /// Bring the sample page up to date with the sample the cursor's track plays, starting afresh
    /// if it's another, and say what it shows. It's `App`'s, as the recording is.
    pub fn sample_page_here(&mut self) -> Result<Shown, String> {
        let shown = self.sample_shown();
        self.sample_page.settle_here(&shown);
        shown
    }

    /// Bring the sample page up to date with what it shows, while it's the view, after a key or
    /// a frame's work may have changed that: another track, another sample or a recording that
    /// has ended. So drawing it and sending its pictures change nothing.
    pub(crate) fn settle_sample_page(&mut self) {
        if self.modes.view == View::Sample
            && let Ok(shown) = self.sample_page_here()
        {
            // A freeze `;` asked to hear before its render was in plays once it is.
            self.sample_page
                .hear_freeze_when_in(&shown, &mut self.services);
            self.sample_page
                .hear_stretch_when_in(&shown, &mut self.services);
        }
    }
}
