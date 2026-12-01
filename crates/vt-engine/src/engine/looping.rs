//! The engine's side of the Looper machine (#289): what a hand or a step's `LPR` asks of a
//! track's looper, and when, the song's transport and grid meeting it.

use vt_model::constants::{MAX_TRACKS, TICKS_PER_STEP};
use vt_model::looper::LoopAction;
use vt_model::song::Machine;

use crate::looper::{Blank, LooperEvent, LooperPress, LooperShown, Plan, Tempo, When};

use super::{Engine, Transport};

impl Engine {
    /// Whether a track is a Looper in the version playing.
    fn is_looper(&self, index: usize) -> bool {
        self.current
            .song
            .tracks
            .get(index)
            .is_some_and(|track| track.is_sound() && track.machine == Machine::Looper)
    }

    /// What a new loop on a track records to now: its `Length`, at the tempo playing.
    fn looper_plan(&self, index: usize) -> Plan {
        let length = self
            .current
            .song
            .tracks
            .get(index)
            .and_then(|track| track.loop_length);
        Plan {
            tempo: Tempo {
                rate: self.rate,
                millibpm: self.millibpm(),
            },
            length,
        }
    }

    /// A hand asks a Looper for an action, or what one key does next: with the song stopped it
    /// waits for it to start, but a stop is at once; playing, recording a set `Length` and playing
    /// from silence wait for the grid, and the rest is at once.
    pub fn press_looper(&mut self, index: usize, press: LooperPress) {
        if index >= MAX_TRACKS || !self.is_looper(index) {
            return;
        }
        let plan = self.looper_plan(index);
        let playing = self.transport == Transport::Playing;
        let played = self.current.played_loop(index);
        let looper = &mut self.tracks[index].looper;
        let action = match press {
            LooperPress::Next => looper.next_action(played),
            LooperPress::Do(action) => action,
        };
        let when = looper.hand_when(action, plan, playing, played);
        looper.ask(action, when, plan);
    }

    /// A row's `LPR` on a Looper, its note landing so many frames from now: its action happens
    /// there.
    pub(super) fn looper_trig(&mut self, index: usize, value: u8, from: u64) {
        let Some(action) = LoopAction::of_value(value) else {
            return;
        };
        if !self.is_looper(index) {
            return;
        }
        let plan = self.looper_plan(index);
        self.tracks[index].looper.ask(action, When::In(from), plan);
    }

    /// The song's step about to fire: a looper waiting for a line of a grid it's on gets its
    /// action on the line's frame.
    pub(super) fn looper_lines(&mut self) {
        let tracks = self.current.song.tracks.len().min(MAX_TRACKS);
        for index in 0..tracks {
            let Some(steps) = self.tracks[index].looper.waits_for_line() else {
                continue;
            };
            if !self.on_grid_line(steps) {
                continue;
            }
            let frames = self.frames_until(self.next_step * TICKS_PER_STEP);
            self.tracks[index].looper.line(frames);
        }
    }

    /// The song has started: each Looper does what waited for it, or plays again from its top.
    pub(super) fn loopers_started(&mut self) {
        let tracks = self.current.song.tracks.len().min(MAX_TRACKS);
        for index in 0..tracks {
            if !self.is_looper(index) {
                continue;
            }
            let plan = self.looper_plan(index);
            let played = self.current.played_loop(index);
            self.tracks[index].looper.transport_started(plan, played);
        }
    }

    /// The song has stopped: each Looper lets go of what it records and falls silent.
    pub(super) fn loopers_stopped(&mut self) {
        for index in 0..MAX_TRACKS.min(self.tracks.len()) {
            let played = self.current.played_loop(index);
            self.tracks[index].looper.transport_stopped(played);
        }
    }

    /// A loop a version brings that wasn't recorded here and shares no layer with the one before,
    /// as a song opened has, plays from its top as the song starts, as a loop recorded here does
    /// (#1181). Called before [`follow_loopers`](Self::follow_loopers) lets go of the passes a
    /// version has.
    pub(super) fn greet_loops(&mut self, old: Option<&vt_model::song::Song>) {
        let tracks = self.current.song.tracks.len().min(MAX_TRACKS);
        for index in 0..tracks {
            if !self.is_looper(index) {
                continue;
            }
            let Some(looped) = self.current.song.tracks[index].looped.as_ref() else {
                continue;
            };
            let before = old
                .and_then(|old| old.tracks.get(index))
                .and_then(|track| track.looped.as_ref());
            let shared = before.is_some_and(|before| {
                looped.layers.iter().any(|layer| {
                    before
                        .layers
                        .iter()
                        .any(|was| was.source.path == layer.source.path)
                })
            });
            let looper = &self.tracks[index].looper;
            let recorded_here = self
                .current
                .played_loop(index)
                .is_some_and(|played| played.layers.iter().any(|(id, _)| looper.holds_pass(*id)));
            if !shared && !recorded_here {
                self.tracks[index].looper.loop_arrived();
            }
        }
    }

    /// A new version: each Looper plays from it the passes it has, and one that's no longer a
    /// Looper lets go of everything.
    pub(super) fn follow_loopers(&mut self) {
        for index in 0..MAX_TRACKS.min(self.tracks.len()) {
            if !self.is_looper(index) {
                self.tracks[index].looper.let_go(None);
            }
            let samples = &self.current.samples;
            self.tracks[index].looper.settle(samples);
        }
    }

    /// Give a Looper a buffer for a pass to come, or give it back if it has no room.
    pub fn supply_looper(&mut self, index: usize, blank: Blank) -> Option<Blank> {
        match self.tracks.get_mut(index) {
            Some(track) => track.looper.supply(blank),
            None => Some(blank),
        }
    }

    /// The oldest thing any Looper has to tell the app.
    pub fn take_looper_event(&mut self) -> Option<LooperEvent> {
        self.tracks
            .iter_mut()
            .find_map(|track| track.looper.take_event())
    }

    /// What a track's Looper is doing, for the screen.
    pub fn looper_shown(&self, index: usize) -> LooperShown {
        match self.tracks.get(index) {
            Some(track) => track.looper.shown(self.current.played_loop(index)),
            None => LooperShown::default(),
        }
    }
}
