//! A block of audio: the levels it reports, timing where its time goes, the sequencing
//! through it, and the render of every track, group, return and the master.

use std::sync::Arc;

use vt_model::constants::{MAX_GROUPS, MAX_TRACKS, TICKS_PER_QUARTER, TICKS_PER_STEP};
use vt_model::playable::PercMap;
use vt_model::warp::WarpMap;

use crate::mixer::{Reading, into_sum, master, out_of_sum};
use crate::published::Bank;
use crate::recorder::RecordSource;
use crate::timing::{Part as TimedPart, PartTimes, SlotTimes};
use crate::track_state::{RunContext, ShapedFrame};
use crate::voice::Voice;

use super::{Engine, RestingBuses, Transport};

impl Engine {
    /// Fill interleaved stereo output. This doesn't allocate, lock or print.
    /// The master's levels since this was last asked.
    pub(crate) fn take_reading(&mut self) -> Reading {
        std::mem::take(&mut self.reading)
    }

    /// Each track's levels over the last so many frames. A silent track skips adding to its reading,
    /// so the frames are given here, and an average counts the silence.
    pub(crate) fn take_track_readings(&mut self, frames: u32) -> [Reading; MAX_TRACKS] {
        let mut readings = [Reading::default(); MAX_TRACKS];
        for (reading, track) in readings.iter_mut().zip(self.tracks.iter_mut()) {
            *reading = std::mem::take(&mut track.reading);
            reading.frames = frames;
        }
        readings
    }

    /// The highest level of a track's sides since this was last asked, right after its trim and
    /// before its filter, for the Output device's meter. Every track's starts again from silence,
    /// so one watched next doesn't begin with what it played while it wasn't.
    pub fn take_after_trim(&mut self, index: usize) -> [f32; 2] {
        let taken = self
            .tracks
            .get(index)
            .map_or([0.0; 2], |track| track.after_trim);
        for track in &mut self.tracks {
            track.after_trim = [0.0; 2];
        }
        taken
    }

    pub fn process(&mut self, out: &mut [f32]) {
        self.stopwatch.restart_lap();
        let mut written = 0;
        let total = out.len() / 2;
        while written < total {
            let playing = self.transport == Transport::Playing;
            // A track's own step that falls before the song's next is worked out first, so every
            // step is worked out in the order it falls.
            let track_step = if playing {
                self.next_track_step()
            } else {
                None
            };
            if let Some((index, 0)) = track_step {
                let at = self.tracks[index].clock.beat;
                self.track_step(index, at, false);
                continue;
            }
            if playing && self.frames_until_next_step() == 0 {
                self.fire_step();
                self.next_step += 1;
                self.place += 1;
                self.section_place += 1;
                continue;
            }
            if playing {
                self.fire_due_events();
            }
            self.track_new_notes();
            if self.lfo_countdown == 0 {
                self.update_lfos();
                self.lfo_countdown = LFO_UPDATE_FRAMES;
            }
            let until_event = if playing {
                self.frames_until_next_step()
                    .min(self.frames_until_track_event())
                    .min(track_step.map_or(u64::MAX, |(_, frames)| frames))
            } else {
                u64::MAX
            };
            let run = until_event
                .min((total - written) as u64)
                .min(u64::from(self.lfo_countdown))
                .max(1) as usize;
            self.lfo_countdown -= run as u32;
            self.render(&mut out[written * 2..(written + run) * 2]);
            self.rendered += run as u64;
            if playing {
                self.frames_since_origin += run as i64;
                self.clock += run as u64;
            }
            written += run;
        }
        self.recorder.end_block();
        self.stopwatch.lap(TimedPart::Sequencing);
    }

    /// Start timing where the engine's time goes, a track and a slot at a time, from now. This
    /// allocates, so it's done before audio starts.
    pub fn time_parts(&mut self) {
        self.stopwatch.start();
        for track in self.tracks.iter_mut() {
            track.slot_times = SlotTimes::running();
        }
    }

    /// Where the engine's time has gone since [`Engine::time_parts`], if it was asked.
    pub fn part_times(&mut self) -> Option<PartTimes> {
        for (index, track) in self.tracks.iter_mut().enumerate() {
            self.stopwatch.add_slots(index, &mut track.slot_times);
        }
        self.stopwatch.times().cloned()
    }

    /// Which of the groups, returns and master can be left out of a run, as working them out would
    /// give the same frame every frame and change nothing. A group rests while none of its tracks
    /// plays, given as each playing track's group, and the returns and master while no track plays
    /// at all and every group rests; the master too once each of its slots has settled. A note, a
    /// preview or an audition plays a track, and an edit, a lock or the transport changes what a
    /// bus is set to, so each run asks again. Done once, a resting group or return hears its
    /// silence, which is all that changes about it while it rests.
    fn resting_buses(&mut self, routes: &[Option<usize>], run: RunContext) -> RestingBuses {
        let mut resting = RestingBuses::default();
        if !self.resting {
            return resting;
        }
        let groups = self.sounds();
        let return_a = self.returns();
        let master = return_a + 2;
        let mut fed = [false; MAX_GROUPS];
        for &group in routes.iter().flatten() {
            fed[group] = true;
        }
        for (group, rests) in resting.groups.iter_mut().enumerate() {
            let index = groups + group;
            *rests = !fed[group] && self.tracks[index].group_rests(run);
            if *rests {
                self.tracks[index].rest_bus();
                self.sidechains.frames[index] = [0.0; 2];
            }
        }
        if !routes.is_empty() || !resting.groups.iter().all(|&rests| rests) {
            return resting;
        }
        for (place, rests) in resting.returns.iter_mut().enumerate() {
            let index = return_a + place;
            *rests = !self.tracks[index].ringing(run.rate);
            if *rests {
                self.tracks[index].rest_bus();
                self.sidechains.frames[index] = [0.0; 2];
            }
        }
        // Every other track is silent now, so whatever a slot of the master hears is.
        // A monitored input is heard through the master, so it can't rest.
        if resting.returns.iter().all(|&rests| rests) && !self.monitoring() {
            resting.master = self.tracks[master].master_rests(run, &self.sidechains);
        }
        resting
    }

    /// Render voices and effects into a run of frames with no events in it.
    fn render(&mut self, out: &mut [f32]) {
        self.stopwatch.lap(TimedPart::Sequencing);
        self.keep_time();
        let samples = Arc::clone(&self.current.samples);
        let current = Arc::clone(&self.current);
        let limiter = self.current.song.limiter;
        // How the master sums, which takes each sound on its way into the sum and the sum itself.
        let summing = self.current.song.summing;
        let groups = self.sounds();
        let return_a = self.returns();
        let (return_b, master_track) = (return_a + 1, return_a + 2);
        let wet_only = self.return_soloed();
        self.sidechains.sounds = groups;
        // A note or a preview only starts between runs, and a skipped track doesn't change, so a
        // track that's silent at the start of this one stays silent through it and is only asked
        // once. The others are asked each frame, as one can fall silent part way.
        // The fixed tracks have their turn after the rest: the groups with what their tracks play,
        // then the returns with what's sent to them.
        // The preview voices sounding are found once too, so with none there's nothing to ask.
        let previews = self.previews.sounding();
        let mut playing = [0_usize; MAX_TRACKS];
        // Where each playing track goes: its group's place among the groups, or the master.
        let mut routes = [None; MAX_TRACKS];
        // While a return is soloed, a group is heard only if it or one of its tracks is soloed.
        let mut lit = [false; MAX_GROUPS];
        for (group, lit) in lit.iter_mut().enumerate() {
            *lit = self.tracks[groups + group].solo;
        }
        let mut count = 0;
        for index in 0..self.tracks.len() {
            if (groups..=master_track).contains(&index) {
                continue;
            }
            // Its group is looked up only if it's soloed or playing, as nothing else needs it.
            let route = || self.group_of(index).map(|group| group - groups);
            let track = &self.tracks[index];
            if track.solo
                && let Some(group) = route()
            {
                lit[group] = true;
            }
            let previewing = self.previews.on_track(&previews, index);
            let looping = track.looper.busy();
            if !track.sounding() && !previewing && !looping && !track.ringing(self.rate) {
                self.sidechains.frames[index] = [0.0; 2];
                // Silent, a mute's fade has nothing to fade, so a note it plays later while a
                // compressor hears it doesn't start with the end of one.
                let track = &mut self.tracks[index];
                track.heard.settle();
                track.feeds.settle();
            } else {
                playing[count] = index;
                routes[count] = route();
                count += 1;
            }
        }
        // What each playing track's voices stretch by, looked up once a run, as a note only starts
        // between runs.
        // And the time maps they keep to the tempo by, through their entries' warp markers.
        let mut percs = [[None; 2]; MAX_TRACKS];
        let mut warps = [[None; 2]; MAX_TRACKS];
        for &index in &playing[..count] {
            let track = &self.tracks[index];
            percs[index] = [
                perc_of(&current.bank, &track.voice),
                perc_of(&current.bank, &track.tail),
            ];
            warps[index] = [
                warp_of(&current.bank, &track.voice),
                warp_of(&current.bank, &track.tail),
            ];
        }
        // The preview voices' too, so a note heard from the keys under `Tempo` follows its
        // entry's markers and stretches as the track's own notes do.
        let mut preview_maps: crate::preview::Maps<'_> = [(None, None); crate::preview::PLACES];
        for (maps, voice) in preview_maps.iter_mut().zip(self.previews.voices()) {
            *maps = (perc_of(&current.bank, voice), warp_of(&current.bank, voice));
        }
        // The spectral stretchers no voice holds any longer go back to the pool, here between runs,
        // as notes only start between them.
        if let Some(pool) = &mut self.spectral {
            let tracks = self
                .tracks
                .iter()
                .flat_map(|track| [&track.voice, &track.tail]);
            let voices = tracks.chain(self.previews.voices());
            pool.keep(voices.filter_map(Voice::spectral_ticket));
        }
        let run = self.run;
        let resting = self.resting_buses(&routes[..count], run);
        self.rested = resting;
        let tap = self.recorder.source();
        let tap_track = match tap {
            RecordSource::Track(index) => Some(index),
            RecordSource::Master | RecordSource::Input => None,
        };
        // The input is read once a frame, for the recorder, the mix, a Looper, or all of them.
        let monitoring = self.monitoring();
        let looping = playing[..count]
            .iter()
            .any(|&index| self.tracks[index].looper.listens());
        let reads_input = monitoring || tap == RecordSource::Input || looping;
        if !reads_input {
            self.recorder.skip_input(out.len() / 2);
        }
        if let Some(rest) = resting.master {
            // Nothing in the mix moves, so every frame of the run is the same, nearly always
            // silence.
            let frames = (out.len() / 2) as u32;
            let finished = master(rest.out, limiter);
            let master_track = &mut self.tracks[master_track];
            master_track.rest_master(&rest, frames);
            master_track.reading.add_steady(rest.out, finished, frames);
            self.reading.add_steady(rest.out, finished, frames);
            for frame in out.as_chunks_mut::<2>().0 {
                *frame = finished;
            }
            // Every track is silent, and the master gives the same frame throughout.
            match tap {
                RecordSource::Master => self.recorder.hear_steady(finished, frames),
                RecordSource::Track(_) => self.recorder.hear_steady([0.0; 2], frames),
                RecordSource::Input => {
                    for _ in 0..frames {
                        let input = self.recorder.next_input();
                        self.recorder.hear(input);
                    }
                }
            }
            self.stopwatch.lap(TimedPart::Mixing);
            return;
        }
        for frame in out.as_chunks_mut::<2>().0 {
            self.stopwatch.lap(TimedPart::Mixing);
            let input = if reads_input {
                self.recorder.next_input()
            } else {
                [0.0; 2]
            };
            // What the recorder hears of the track it listens to, silence unless it plays.
            let mut tapped = [0.0_f32; 2];
            let mut mix = [0.0_f32; 2];
            let mut buses = [[0.0_f32; 2]; MAX_GROUPS];
            let mut send_a = [0.0_f32; 2];
            let mut send_b = [0.0_f32; 2];
            for (&index, &route) in playing[..count].iter().zip(&routes[..count]) {
                let track = &mut self.tracks[index];
                let preview = self.previews.next(
                    &previews,
                    index,
                    &samples,
                    &self.files,
                    self.spectral.as_deref_mut(),
                    &preview_maps,
                );
                let looping = track.looper.busy();
                if !track.sounding() && preview.is_none() && !looping && !track.ringing(self.rate) {
                    self.sidechains.frames[index] = [0.0; 2];
                    self.stopwatch.lap(TimedPart::Voice(index));
                    continue;
                }
                let [voice_perc, tail_perc] = percs[index];
                let [voice_warp, tail_warp] = warps[index];
                let mut main = track.voice.next_warped(
                    samples.frames(track.voice.sample()),
                    voice_perc,
                    self.spectral.as_deref_mut(),
                    voice_warp,
                );
                if looping {
                    let played = self.current.played_loop(index);
                    let looped = track.looper.next(input, played, &samples);
                    main[0] += looped[0];
                    main[1] += looped[1];
                }
                let tail = track.tail.next_warped(
                    samples.frames(track.tail.sample()),
                    tail_perc,
                    self.spectral.as_deref_mut(),
                    tail_warp,
                );
                self.stopwatch.lap(TimedPart::Voice(index));
                let preview = preview.unwrap_or([0.0; 2]);
                let shaped = track.shape(
                    [
                        main[0] + tail[0] + preview[0],
                        main[1] + tail[1] + preview[1],
                    ],
                    run,
                    &self.sidechains,
                );
                self.sidechains.frames[index] = track.sidechain;
                // Muted but heard by a compressor or Warps, it plays on, faded out of the mix and
                // sends.
                let heard = track.heard.next(run.smoothing);
                let feeds = track.feeds.next(run.smoothing);
                let dry = shaped.dry.map(|sample| sample * heard);
                track.reading.add(dry, dry);
                if tap_track == Some(index) {
                    tapped = dry;
                }
                // A track in a group always goes to it, and the group decides what's heard. What
                // it gives the group may be more than what's heard of it, while the group's heard
                // by a compressor and is silent itself.
                match route {
                    Some(group) => {
                        buses[group][0] += shaped.dry[0] * feeds;
                        buses[group][1] += shaped.dry[1] * feeds;
                    }
                    None if !wet_only || track.solo => {
                        let summed = into_sum(dry, summing);
                        mix[0] += summed[0];
                        mix[1] += summed[1];
                    }
                    None => {}
                }
                send_a[0] += shaped.send_a[0] * heard;
                send_a[1] += shaped.send_a[1] * heard;
                send_b[0] += shaped.send_b[0] * heard;
                send_b[1] += shaped.send_b[1] * heard;
                self.stopwatch.lap(TimedPart::Shaping(index));
            }
            let sidechains = &mut self.sidechains;
            for (group, bus) in buses.into_iter().enumerate() {
                let index = groups + group;
                // A group at rest gives exactly what it would working out its silence. The zeros
                // are still added, as adding one turns a `-0.0` into a `0.0`.
                let shaped = if resting.groups[group] {
                    ShapedFrame::SILENT
                } else {
                    let shaped = self.tracks[index].process_group(bus, run, sidechains);
                    sidechains.frames[index] = self.tracks[index].sidechain;
                    shaped
                };
                if tap_track == Some(index) {
                    tapped = shaped.dry;
                }
                if !wet_only || lit[group] {
                    let summed = into_sum(shaped.dry, summing);
                    mix[0] += summed[0];
                    mix[1] += summed[1];
                }
                send_a[0] += shaped.send_a[0];
                send_a[1] += shaped.send_a[1];
                send_b[0] += shaped.send_b[0];
                send_b[1] += shaped.send_b[1];
                self.stopwatch.lap(TimedPart::Shaping(index));
            }
            let mut from = [[0.0_f32; 2]; 2];
            for ((index, send), (from, rests)) in [(return_a, send_a), (return_b, send_b)]
                .into_iter()
                .zip(from.iter_mut().zip(resting.returns))
            {
                if !rests {
                    *from = self.tracks[index].process_return(send, run, sidechains);
                    sidechains.frames[index] = self.tracks[index].sidechain;
                }
                if tap_track == Some(index) {
                    tapped = *from;
                }
                self.stopwatch.lap(TimedPart::Shaping(index));
            }
            let [from_a, from_b] = from.map(|from| into_sum(from, summing));
            let mut mixed = [
                mix[0] + from_a[0] + from_b[0],
                mix[1] + from_a[1] + from_b[1],
            ];
            // The input monitored is heard through the master, as the Digitakt's and Octatrack's
            // inputs are mixed in, and a recording of the master has it.
            if monitoring {
                let summed = into_sum(input, summing);
                mixed[0] += summed[0];
                mixed[1] += summed[1];
            }
            let mixed = out_of_sum(mixed, summing);
            let mastered = self.tracks[master_track].process_master(mixed, run, &self.sidechains);
            self.stopwatch.lap(TimedPart::Shaping(master_track));
            let out = master(mastered, limiter);
            self.tracks[master_track].reading.add(mastered, out);
            self.reading.add(mastered, out);
            *frame = out;
            let heard = match tap {
                RecordSource::Master => out,
                RecordSource::Track(index) if index == master_track => mastered,
                RecordSource::Track(_) => tapped,
                RecordSource::Input => input,
            };
            self.recorder.hear(heard);
            self.stopwatch.lap(TimedPart::Limiting);
        }
        self.stopwatch.lap(TimedPart::Mixing);
    }

    /// Tell every note keeping to the song's tempo, under `Play`'s `Tempo`, how long a step is at
    /// the tempo now, before a run: from the same tempo the sequencer times its steps by, so a
    /// loop lasting 16 steps comes round again as the 17th step does, however long it plays.
    fn keep_time(&mut self) {
        let step = TICKS_PER_STEP as f64 * 60.0 * f64::from(self.rate) * 1000.0
            / (TICKS_PER_QUARTER as f64 * f64::from(self.millibpm()));
        let bank = &self.current.bank;
        for track in self.tracks.iter_mut() {
            keep_voice_time(&mut track.voice, bank, step);
            keep_voice_time(&mut track.tail, bank, step);
        }
        self.previews
            .follow(|voice| keep_voice_time(voice, bank, step), |_| {});
    }
}

/// How often LFOs are worked out, in frames. Their values are smoothed in between.
const LFO_UPDATE_FRAMES: u32 = 32;

/// The percussiveness a voice's live stretch chooses its grains by, if it stretches a sample whose
/// analysis is in.
fn perc_of<'a>(bank: &'a Bank, voice: &Voice) -> Option<&'a PercMap> {
    if !voice.stretches() {
        return None;
    }
    let playable = bank.get(usize::from(voice.entry()?))?.as_deref()?;
    (playable.sample == voice.sample())
        .then_some(playable.perc.as_ref())
        .flatten()
}

/// The time map a voice keeping to the tempo plays its sample by, through its entry's warp
/// markers, if it has one.
fn warp_of<'a>(bank: &'a Bank, voice: &Voice) -> Option<&'a WarpMap> {
    if !voice.keeps_time() {
        return None;
    }
    let playable = bank.get(usize::from(voice.entry()?))?.as_deref()?;
    (playable.sample == voice.sample())
        .then_some(playable.warp.as_ref())
        .flatten()
}

/// Tell a voice keeping to the tempo how long a step is, and with `Beats`, where its entry's sounds
/// are around its clock.
fn keep_voice_time(voice: &mut Voice, bank: &Bank, step: f64) {
    if !voice.keeps_time() {
        return;
    }
    let playable = voice
        .entry()
        .and_then(|entry| bank.get(usize::from(entry))?.as_deref())
        .filter(|playable| playable.sample == voice.sample());
    voice.keep_time(step, |span, place| match playable {
        Some(playable) => playable.beat_around(span, place),
        None => (f64::NEG_INFINITY, f64::INFINITY),
    });
}
