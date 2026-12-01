//! The Looper machine's engine side (#289): recording the input into a loop, playing it, and
//! overdubbing it a layer at a time, after the Octatrack's pickup machines and the OP-1's tape.
//!
//! - **Passes.** Each time round the loop that records is a pass, written into a buffer the app
//!   made off this thread, a [`Blank`], so nothing here allocates. A pass that's done writes
//!   [`LOOP_FADE`] frames more, its tail, then goes to the app as a [`LooperEvent::Layer`], which
//!   keeps it in a file and adds it to the song's loop as an undo step of its own.
//! - **Who plays what.** The loop a version has is played from the pool; a pass that's done is
//!   played from its own buffer until a version has it, which the pool says by holding its sound
//!   loaded, so it's never heard twice or dropped for a moment. A new loop is played from its
//!   own first pass, the version's loop set aside, until a version has it.
//! - **When.** A step's `LPR` acts where its row lands. By hand, recording a set `Length` and
//!   playing from silence wait for the next line of a grid as long as the loop, at most a bar, and
//!   the rest is at once; with the song stopped they wait for it to start. Stopping the song lets
//!   go of what records and silences the loop, and starting it plays the loop from its top.
//! - **Declicks.** Its layers declick their own joins ([`vt_model::looper`]); a jump of the place
//!   heard, a start or a stop crossfades over [`LOOP_FADE`] frames, as these are cuts the engine
//!   makes.

use std::sync::Arc;

use vt_model::constants::{BAR_STEPS, TICKS_PER_QUARTER, TICKS_PER_STEP};
use vt_model::growing::Growing;
use vt_model::looper::{LOOP_FADE, LayerShape, LoopAction, Recount, cycle_frame, fall, rise};
use vt_model::samples::{Frames, SampleId, SamplePool, Sound};

/// The buffers a looper holds for passes to come.
pub const BLANKS: usize = 4;
/// The passes a looper keeps at once: one being written, those writing their tails, and those
/// done that no version has yet.
const PASSES: usize = 8;
/// The events a looper keeps until the callback passes them on.
const EVENTS: usize = 32;

/// A buffer the app made for a pass, with its place in the pool, where the app put it under the
/// file it will be written to.
#[derive(Debug, Clone)]
pub struct Blank {
    pub id: SampleId,
    pub take: Arc<Growing>,
}

/// A loop as a version gives it: the rate it counts its frames at, its length, and its layers by
/// their places in the pool.
#[derive(Debug, Clone, PartialEq)]
pub struct PlayLoop {
    pub rate: u32,
    pub frames: u64,
    pub steps: u32,
    pub layers: Vec<(SampleId, LayerShape)>,
}

/// A new loop's length, from its first pass, at the rate it was recorded at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NewLoop {
    pub rate: u32,
    pub frames: u64,
    pub steps: u32,
}

/// What a looper has to tell the app.
#[derive(Debug, Clone)]
pub enum LooperEvent {
    /// A pass has started in a blank, so the app makes another.
    Took { track: usize, id: SampleId },
    /// A pass is done, its tail and all: a layer of the loop, or the first of a new one.
    Layer {
        track: usize,
        id: SampleId,
        take: Arc<Growing>,
        shape: LayerShape,
        new_loop: Option<NewLoop>,
    },
    /// A pass let go of, as a set `Length`'s first is when the song stops, to be freed.
    Dropped {
        track: usize,
        id: SampleId,
        take: Arc<Growing>,
    },
    /// A pass a version has now, its buffer to be freed off this thread.
    Spent { take: Arc<Growing> },
}

/// What a hand asks of a looper: what comes next of record, play and overdub, as one key does,
/// or an action of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LooperPress {
    Next,
    Do(LoopAction),
}

/// What a looper is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LoopMode {
    #[default]
    Stopped,
    /// Recording a new loop's first pass.
    Recording,
    Playing,
    Overdubbing,
}

impl LoopMode {
    /// Its name, as the Sound page shows it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Stopped => "Stop",
            Self::Recording => "Rec",
            Self::Playing => "Play",
            Self::Overdubbing => "Dub",
        }
    }
}

/// What the app's told about the watched track's looper.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LooperShown {
    pub mode: LoopMode,
    /// Where it is in the loop, and how long the loop is, none before it has one.
    pub at: u64,
    pub frames: u64,
    /// How many frames the first pass has recorded.
    pub recorded: u64,
    /// How many layers it plays.
    pub layers: usize,
    /// An action waiting for its frame, the grid or the song to start.
    pub waiting: Option<LoopAction>,
    /// Whether it plays again as the song starts.
    pub paused: bool,
}

/// The tempo an action was asked at, which its lengths in steps are worked out at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Tempo {
    pub rate: u32,
    pub millibpm: u32,
}

impl Tempo {
    /// Frames in so many of the song's steps, exactly as the sequencer has them.
    pub(crate) fn frames(self, steps: u64) -> u64 {
        let numerator =
            u128::from(steps) * u128::from(TICKS_PER_STEP) * 60 * u128::from(self.rate) * 1000;
        let denominator = u128::from(TICKS_PER_QUARTER) * u128::from(self.millibpm.max(1));
        (numerator / denominator) as u64
    }

    /// The nearest whole number of steps to so many frames.
    fn steps_near(self, frames: u64) -> u64 {
        let step = self.frames(1_000_000) as f64 / 1_000_000.0;
        (frames as f64 / step).round() as u64
    }
}

/// When an action is to happen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum When {
    /// After so many more frames.
    In(u64),
    /// At the next line of a grid so many steps apart.
    Grid(u64),
    /// As the song starts.
    OnStart,
}

/// An action waiting, with the track's `Length` and the tempo as it was asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Pending {
    action: LoopAction,
    when: When,
    plan: Plan,
}

/// What a new loop is recorded to: the track's `Length`, at a tempo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Plan {
    pub tempo: Tempo,
    pub length: Option<u16>,
}

/// A pass of the loop's, written into its blank.
#[derive(Debug, Clone)]
struct Pass {
    id: SampleId,
    take: Arc<Growing>,
    shape: LayerShape,
    /// Being written as the loop goes round.
    open: bool,
    /// Frames of its tail still to write once it's closed.
    tail: u64,
    /// A new loop's first: its length once it's closed.
    first: Option<NewLoop>,
    /// Whether it's been sent to the app, and waits for a version to have it.
    sent: bool,
    /// The loop it's a pass of, so one of a loop set aside isn't heard on the next.
    generation: u32,
}

/// A new loop's first pass as it records.
#[derive(Debug, Clone, Copy)]
struct Recording {
    /// The frames it lasts, with a set `Length`, and its steps.
    target: Option<(u64, u32)>,
    /// What follows it.
    then: LoopMode,
    tempo: Tempo,
}

/// A crossfade from what was heard, at a place or nothing, to what is.
#[derive(Debug, Clone, Copy)]
struct Fade {
    from: Option<u64>,
    into: u64,
}

/// A new loop recorded here that no version has yet, which plays in place of the version's.
#[derive(Debug, Clone, Copy)]
struct Own {
    frames: u64,
    first: SampleId,
}

/// One track's looper.
#[derive(Debug, Clone)]
pub(crate) struct Looper {
    track: usize,
    /// The rate it plays at, which a version's loop counted at another is counted again at.
    rate: u32,
    mode: LoopMode,
    /// The place heard in the loop.
    at: u64,
    passes: [Option<Pass>; PASSES],
    blanks: [Option<Blank>; BLANKS],
    own: Option<Own>,
    recording: Option<Recording>,
    pending: Option<Pending>,
    /// Whether it plays from its top as the song starts: it was playing as the song stopped, or
    /// its loop came with a song opened, and nothing has told it to stop since.
    paused: bool,
    fade: Option<Fade>,
    generation: u32,
    events: [Option<LooperEvent>; EVENTS],
    /// The oldest event and how many there are.
    first_event: usize,
    event_count: usize,
}

impl Looper {
    pub(crate) fn new(track: usize, rate: u32) -> Self {
        Self {
            track,
            rate,
            mode: LoopMode::Stopped,
            at: 0,
            passes: Default::default(),
            blanks: Default::default(),
            own: None,
            recording: None,
            pending: None,
            paused: false,
            fade: None,
            generation: 0,
            events: Default::default(),
            first_event: 0,
            event_count: 0,
        }
    }

    /// Hold a blank for a pass to come, or give it back if there's no room.
    pub(crate) fn supply(&mut self, blank: Blank) -> Option<Blank> {
        match self.blanks.iter_mut().find(|slot| slot.is_none()) {
            Some(slot) => {
                *slot = Some(blank);
                None
            }
            None => Some(blank),
        }
    }

    /// Whether it has anything to do each frame: something to play, write, wait for or fade.
    #[inline]
    pub(crate) fn busy(&self) -> bool {
        self.mode != LoopMode::Stopped
            || self.fade.is_some()
            || matches!(
                self.pending,
                Some(Pending {
                    when: When::In(_),
                    ..
                })
            )
            || self
                .passes
                .iter()
                .flatten()
                .any(|pass| pass.open || pass.tail > 0)
    }

    /// Whether it makes any sound now.
    #[inline]
    pub(crate) fn sounding(&self) -> bool {
        matches!(self.mode, LoopMode::Playing | LoopMode::Overdubbing) || self.fade.is_some()
    }

    /// Whether it writes the input, or may within the run.
    #[inline]
    pub(crate) fn listens(&self) -> bool {
        self.busy()
    }

    /// The length of the loop it plays: its own new one, or the version's, counted at its rate.
    fn length(&self, played: Option<&PlayLoop>) -> u64 {
        match self.own {
            Some(own) => own.frames,
            None => played.map_or(0, |played| self.recount(played).frame(played.frames)),
        }
    }

    /// How a version's loop's frames are counted at the rate it plays at.
    #[inline]
    fn recount(&self, played: &PlayLoop) -> Recount {
        Recount {
            from: played.rate,
            to: self.rate,
        }
    }

    /// Whether it has a loop to play.
    fn has_loop(&self, played: Option<&PlayLoop>) -> bool {
        self.length(played) > 0
    }

    /// The loop's length in steps, for the grid a start waits for.
    fn steps(&self, played: Option<&PlayLoop>) -> u64 {
        let own = self.passes.iter().flatten().find_map(|pass| {
            pass.first
                .filter(|_| self.own.is_some_and(|own| own.first == pass.id))
        });
        match own {
            Some(first) => u64::from(first.steps),
            None => played.map_or(0, |played| u64::from(played.steps)),
        }
    }

    /// The place heard, if any.
    fn audible(&self, played: Option<&PlayLoop>) -> Option<u64> {
        match self.mode {
            LoopMode::Playing | LoopMode::Overdubbing if self.has_loop(played) => Some(self.at),
            _ => None,
        }
    }

    /// What one key does next: record with no loop, close a free first pass and play, or carry a
    /// set one on into an overdub, overdub what plays, play an overdub on, and play from
    /// silence.
    pub(crate) fn next_action(&self, played: Option<&PlayLoop>) -> LoopAction {
        match self.mode {
            LoopMode::Recording => match self.recording.and_then(|recording| recording.target) {
                Some(_) => LoopAction::Overdub,
                None => LoopAction::Play,
            },
            LoopMode::Playing => LoopAction::Overdub,
            LoopMode::Overdubbing => LoopAction::Play,
            LoopMode::Stopped if self.has_loop(played) => LoopAction::Play,
            LoopMode::Stopped => LoopAction::Record,
        }
    }

    /// When an action asked for by hand happens: with the song stopped, as it starts, but a stop
    /// at once; playing, recording a set `Length` and playing from silence on the next line of a
    /// grid as long as the loop, at most a bar, and the rest at once.
    pub(crate) fn hand_when(
        &self,
        action: LoopAction,
        plan: Plan,
        playing: bool,
        played: Option<&PlayLoop>,
    ) -> When {
        if !playing {
            return match action {
                LoopAction::Stop => When::In(0),
                _ => When::OnStart,
            };
        }
        let closes = self.mode == LoopMode::Recording;
        let grid = |steps: u64| When::Grid(steps.clamp(1, BAR_STEPS as u64));
        match action {
            LoopAction::Record if !closes => match plan.length {
                Some(steps) => grid(u64::from(steps)),
                None => When::In(0),
            },
            LoopAction::Play if self.mode == LoopMode::Stopped && self.has_loop(played) => {
                grid(self.steps(played))
            }
            _ => When::In(0),
        }
    }

    /// Ask for an action, in place of any waiting.
    pub(crate) fn ask(&mut self, action: LoopAction, when: When, plan: Plan) {
        self.pending = Some(Pending { action, when, plan });
    }

    /// The grid a waiting action waits for a line of, if it does.
    pub(crate) fn waits_for_line(&self) -> Option<u64> {
        match self.pending {
            Some(Pending {
                when: When::Grid(steps),
                ..
            }) => Some(steps),
            _ => None,
        }
    }

    /// A line of the grid it waits for falls so many frames from now.
    pub(crate) fn line(&mut self, frames: u64) {
        if let Some(pending) = &mut self.pending
            && matches!(pending.when, When::Grid(_))
        {
            pending.when = When::In(frames);
        }
    }

    /// Whether a pass of its own is this place in the pool.
    pub(crate) fn holds_pass(&self, id: SampleId) -> bool {
        self.passes.iter().flatten().any(|pass| pass.id == id)
    }

    /// A loop has come from outside, as a song opened brings one: stopped, it plays from its top
    /// as the song starts, as one playing when the song stopped does.
    pub(crate) fn loop_arrived(&mut self) {
        if self.mode == LoopMode::Stopped && self.pending.is_none() {
            self.paused = true;
        }
    }

    /// The song has started: an action waiting for it happens now, or a loop playing as it
    /// stopped plays again from its top.
    pub(crate) fn transport_started(&mut self, plan: Plan, played: Option<&PlayLoop>) {
        let waiting = self.pending.filter(|pending| pending.when == When::OnStart);
        if let Some(pending) = waiting {
            self.pending = None;
            self.apply(pending.action, pending.plan, played);
        } else if self.paused {
            self.apply(LoopAction::Play, plan, played);
        }
        self.paused = false;
    }

    /// The song has stopped: a free first pass closes, a set one is let go of, an overdub ends,
    /// and the loop falls silent, to play again as the song starts. An action waiting for a
    /// frame goes, and one waiting for the grid waits for the song to start.
    pub(crate) fn transport_stopped(&mut self, played: Option<&PlayLoop>) {
        match self.pending.map(|pending| pending.when) {
            Some(When::In(_)) => self.pending = None,
            Some(When::Grid(_)) => {
                if let Some(pending) = &mut self.pending {
                    pending.when = When::OnStart;
                }
            }
            Some(When::OnStart) | None => {}
        }
        let heard = self.audible(played);
        let was_playing = heard.is_some();
        match self.mode {
            LoopMode::Recording => {
                let free = self
                    .recording
                    .is_some_and(|recording| recording.target.is_none());
                if free {
                    self.close_free();
                } else {
                    self.drop_open();
                    self.recording = None;
                }
            }
            LoopMode::Overdubbing => self.close_open(),
            LoopMode::Playing | LoopMode::Stopped => {}
        }
        // Stopped again, as starting the song stops it first, it still plays as the song starts.
        self.paused |= was_playing || self.mode == LoopMode::Playing;
        self.mode = LoopMode::Stopped;
        self.turn(heard, played);
    }

    /// Let go of everything, as the track's no longer a Looper: what it writes is dropped and it
    /// falls silent.
    pub(crate) fn let_go(&mut self, played: Option<&PlayLoop>) {
        if self.mode == LoopMode::Stopped && self.pending.is_none() && self.fade.is_none() {
            return;
        }
        let heard = self.audible(played);
        self.drop_open();
        self.recording = None;
        self.pending = None;
        self.paused = false;
        self.mode = LoopMode::Stopped;
        self.turn(heard, played);
    }

    /// Do an action now.
    fn apply(&mut self, action: LoopAction, plan: Plan, played: Option<&PlayLoop>) {
        let heard = self.audible(played);
        match action {
            LoopAction::Stop => {
                match self.mode {
                    LoopMode::Recording => {
                        if self
                            .recording
                            .is_some_and(|recording| recording.target.is_none())
                        {
                            self.close_free();
                        } else {
                            self.drop_open();
                            self.recording = None;
                        }
                    }
                    LoopMode::Overdubbing => self.close_open(),
                    LoopMode::Playing | LoopMode::Stopped => {}
                }
                self.mode = LoopMode::Stopped;
                // Told to stop, it stays stopped as the song starts.
                self.paused = false;
            }
            LoopAction::Record => self.record_or_close(plan, LoopMode::Playing),
            LoopAction::Overdub => match self.mode {
                LoopMode::Recording => self.close_or_then(LoopMode::Overdubbing),
                _ if !self.has_loop(played) => {
                    self.record_or_close(plan, LoopMode::Overdubbing);
                }
                LoopMode::Stopped => {
                    self.at = 0;
                    self.mode = LoopMode::Overdubbing;
                    self.open_pass(0, false);
                }
                LoopMode::Playing => {
                    self.mode = LoopMode::Overdubbing;
                    self.open_pass(self.at, false);
                }
                LoopMode::Overdubbing => {}
            },
            LoopAction::Play => match self.mode {
                LoopMode::Recording => self.close_or_then(LoopMode::Playing),
                LoopMode::Overdubbing => {
                    self.close_open();
                    self.mode = LoopMode::Playing;
                }
                LoopMode::Playing | LoopMode::Stopped if self.has_loop(played) => {
                    self.at = 0;
                    self.mode = LoopMode::Playing;
                }
                LoopMode::Playing | LoopMode::Stopped => {}
            },
        }
        self.turn(heard, played);
    }

    /// Record: close a free first pass going on, or start a new loop.
    fn record_or_close(&mut self, plan: Plan, then: LoopMode) {
        if self.mode == LoopMode::Recording
            && self
                .recording
                .is_some_and(|recording| recording.target.is_none())
        {
            if let Some(recording) = &mut self.recording {
                recording.then = then;
            }
            self.close_free();
            return;
        }
        // What records now is let go of, and the loop set aside.
        self.drop_open();
        let Some(blank) = self.take_blank() else {
            self.mode = LoopMode::Stopped;
            return;
        };
        let target = plan
            .length
            .map(|steps| (plan.tempo.frames(u64::from(steps)), u32::from(steps)));
        self.recording = Some(Recording {
            target,
            then,
            tempo: plan.tempo,
        });
        self.push_pass(Pass {
            id: blank.id,
            take: blank.take,
            shape: LayerShape::default(),
            open: true,
            tail: 0,
            first: None,
            sent: false,
            generation: self.generation,
        });
        self.mode = LoopMode::Recording;
        self.at = 0;
    }

    /// Close a free first pass going on, or have a set one carry on into this once it's done.
    fn close_or_then(&mut self, then: LoopMode) {
        let Some(recording) = &mut self.recording else {
            return;
        };
        recording.then = then;
        if recording.target.is_none() {
            self.close_free();
        }
    }

    /// A free first pass closes here: it's as long as the whole steps nearest what it's recorded,
    /// at least one. Short of them it records on to them; past them, what it recorded past is
    /// its tail, and the loop plays on from as far into it.
    fn close_free(&mut self) {
        let Some(recording) = self.recording else {
            return;
        };
        let Some(pass) = self.first_open() else {
            return;
        };
        let written = pass.take.written();
        let steps = recording.tempo.steps_near(written).max(1);
        let frames = recording.tempo.frames(steps);
        let steps = u32::try_from(steps).unwrap_or(u32::MAX);
        if frames > written {
            if let Some(recording) = &mut self.recording {
                recording.target = Some((frames, steps));
            }
            return;
        }
        self.close_first(frames, steps, written - frames);
    }

    /// The first pass going on, if there is one.
    fn first_open(&self) -> Option<&Pass> {
        self.passes
            .iter()
            .flatten()
            .find(|pass| pass.open && pass.generation == self.generation && pass.first.is_none())
            .filter(|_| self.mode == LoopMode::Recording)
    }

    /// Close a new loop's first pass at so many frames, which it's already this far past: it's
    /// the loop from now, played from as far in, and what follows it starts.
    fn close_first(&mut self, frames: u64, steps: u32, past: u64) {
        let then = self
            .recording
            .map_or(LoopMode::Playing, |recording| recording.then);
        self.recording = None;
        let generation = self.generation;
        let Some(pass) = self
            .passes
            .iter_mut()
            .flatten()
            .find(|pass| pass.open && pass.generation == generation)
        else {
            return;
        };
        // The loop it was recorded over is set aside, and its passes with it.
        self.generation = generation.wrapping_add(1);
        pass.generation = self.generation;
        pass.open = false;
        pass.shape = LayerShape {
            start: 0,
            frames,
            joined: false,
        };
        pass.first = Some(NewLoop {
            rate: self.rate,
            frames,
            steps,
        });
        pass.tail = LOOP_FADE.saturating_sub(past);
        self.own = Some(Own {
            frames,
            first: pass.id,
        });
        self.at = past % frames.max(1);
        self.mode = then;
        if then == LoopMode::Overdubbing {
            let joined = self.at == 0;
            self.open_pass(self.at, joined);
        }
        self.finish_tails();
    }

    /// Start an overdub's pass here, carrying on from the one before or not.
    fn open_pass(&mut self, start: u64, joined: bool) {
        let Some(blank) = self.take_blank() else {
            // No buffer is ready, so it only plays.
            if self.mode == LoopMode::Overdubbing {
                self.mode = LoopMode::Playing;
            }
            return;
        };
        self.push_pass(Pass {
            id: blank.id,
            take: blank.take,
            shape: LayerShape {
                start,
                frames: 0,
                joined,
            },
            open: true,
            tail: 0,
            first: None,
            sent: false,
            generation: self.generation,
        });
    }

    /// Close the overdub pass going on: it writes its tail, then goes to the app.
    fn close_open(&mut self) {
        let generation = self.generation;
        let mut empty = None;
        for (place, slot) in self.passes.iter_mut().enumerate() {
            if let Some(pass) = slot
                && pass.open
                && pass.generation == generation
                && pass.first.is_none()
            {
                pass.open = false;
                pass.tail = LOOP_FADE;
                if pass.shape.frames == 0 {
                    empty = Some(place);
                }
            }
        }
        if let Some(place) = empty {
            self.drop_pass(place);
        }
    }

    /// Let go of any pass being written, unheard.
    fn drop_open(&mut self) {
        while let Some(place) = self
            .passes
            .iter()
            .position(|pass| pass.as_ref().is_some_and(|pass| pass.open))
        {
            self.drop_pass(place);
        }
    }

    /// Let go of a pass, its buffer back to the app.
    fn drop_pass(&mut self, place: usize) {
        if let Some(pass) = self.take_pass(place) {
            self.say(LooperEvent::Dropped {
                track: self.track,
                id: pass.id,
                take: pass.take,
            });
        }
    }

    /// A blank to write into, if one's ready.
    fn take_blank(&mut self) -> Option<Blank> {
        if self.passes.iter().all(Option::is_some) || self.event_count + 2 > EVENTS {
            return None;
        }
        let blank = self.blanks.iter_mut().find_map(Option::take)?;
        self.say(LooperEvent::Took {
            track: self.track,
            id: blank.id,
        });
        Some(blank)
    }

    /// Put a pass after the others.
    fn push_pass(&mut self, pass: Pass) {
        if let Some(slot) = self.passes.iter_mut().find(|slot| slot.is_none()) {
            *slot = Some(pass);
        }
    }

    /// Take a pass out, those after it moving up so they stay in order.
    fn take_pass(&mut self, place: usize) -> Option<Pass> {
        let pass = self.passes[place].take();
        self.passes[place..].rotate_left(1);
        pass
    }

    /// Tell the app something, oldest first. With no room, which the passes' limit keeps from
    /// happening, a buffer is kept rather than freed here.
    fn say(&mut self, event: LooperEvent) {
        if self.event_count == EVENTS {
            std::mem::forget(event);
            return;
        }
        let at = (self.first_event + self.event_count) % EVENTS;
        self.events[at] = Some(event);
        self.event_count += 1;
    }

    /// The oldest thing to tell the app.
    pub(crate) fn take_event(&mut self) -> Option<LooperEvent> {
        if self.event_count == 0 {
            return None;
        }
        let event = self.events[self.first_event].take();
        self.first_event = (self.first_event + 1) % EVENTS;
        self.event_count -= 1;
        event
    }

    /// A pass that's written its tail goes to the app.
    fn finish_tails(&mut self) {
        let track = self.track;
        let mut said = [None; PASSES];
        for (place, pass) in self.passes.iter_mut().enumerate() {
            if let Some(pass) = pass
                && !pass.open
                && pass.tail == 0
                && !pass.sent
            {
                pass.sent = true;
                said[place] = Some(place);
            }
        }
        for place in said.into_iter().flatten() {
            if let Some(pass) = &self.passes[place] {
                let event = LooperEvent::Layer {
                    track,
                    id: pass.id,
                    take: Arc::clone(&pass.take),
                    shape: pass.shape,
                    new_loop: pass.first,
                };
                self.say(event);
            }
        }
    }

    /// A version has come: the passes it has, as its pool holds them loaded, are played from it
    /// from now, their buffers sent back to be freed, and a new loop it has is its.
    pub(crate) fn settle(&mut self, samples: &SamplePool) {
        let mut place = 0;
        while place < PASSES {
            let kept = self.passes[place].as_ref().is_some_and(|pass| {
                pass.sent && matches!(samples.sound(pass.id), Some(Sound::Loaded(_)))
            });
            if !kept || self.event_count == EVENTS {
                place += 1;
                continue;
            }
            if let Some(pass) = self.take_pass(place) {
                if self.own.is_some_and(|own| own.first == pass.id) {
                    self.own = None;
                }
                self.say(LooperEvent::Spent { take: pass.take });
            }
        }
    }

    /// Start a crossfade from what was heard to what is, if they differ.
    fn turn(&mut self, heard: Option<u64>, played: Option<&PlayLoop>) {
        if heard != self.audible(played) {
            self.fade = Some(Fade {
                from: heard,
                into: 0,
            });
        }
    }

    /// One frame: an action whose frame it is happens, what's heard is played, the input is
    /// written into what records, and the loop moves on.
    #[inline]
    pub(crate) fn next(
        &mut self,
        input: [f32; 2],
        played: Option<&PlayLoop>,
        samples: &SamplePool,
    ) -> [f32; 2] {
        let due = match &mut self.pending {
            Some(Pending {
                when: When::In(left),
                action,
                plan,
            }) => {
                if *left == 0 {
                    Some((*action, *plan))
                } else {
                    *left -= 1;
                    None
                }
            }
            _ => None,
        };
        if let Some((action, plan)) = due {
            self.pending = None;
            self.apply(action, plan, played);
        }
        // Written before it's heard, so a pass's tail just past its end is heard as it's written.
        self.write(input);
        let out = self.hear(played, samples);
        self.advance(played);
        out
    }

    /// What's heard of the loop at a place.
    fn sound_at(&self, at: u64, played: Option<&PlayLoop>, samples: &SamplePool) -> [f32; 2] {
        let length = self.length(played);
        if length == 0 {
            return [0.0; 2];
        }
        let recount = played.map_or(Recount::SAME, |played| self.recount(played));
        let tail = recount.tail();
        let versioned = played
            .filter(|_| self.own.is_none())
            .into_iter()
            .flat_map(|played| played.layers.iter())
            .map(move |(id, shape)| (recount.shape(*shape), samples.frames(*id), true, tail));
        let generation = self.generation;
        let own = self
            .passes
            .iter()
            .flatten()
            .filter(move |pass| pass.generation == generation)
            .map(|pass| {
                let data = Some(Frames::Growing(&pass.take));
                (pass.shape, data, !pass.open, LOOP_FADE)
            });
        cycle_frame(versioned.chain(own), length, at % length)
    }

    /// What's heard this frame, crossfaded from what was.
    fn hear(&mut self, played: Option<&PlayLoop>, samples: &SamplePool) -> [f32; 2] {
        let now = match self.audible(played) {
            Some(at) => self.sound_at(at, played, samples),
            None => [0.0; 2],
        };
        let Some(fade) = self.fade else {
            return now;
        };
        let length = self.length(played).max(1);
        let was = match fade.from {
            Some(from) => self.sound_at((from + fade.into) % length, played, samples),
            None => [0.0; 2],
        };
        let (up, down) = (rise(fade.into), fall(fade.into));
        let into = fade.into + 1;
        self.fade = (into < LOOP_FADE).then_some(Fade { into, ..fade });
        [now[0] * up + was[0] * down, now[1] * up + was[1] * down]
    }

    /// Write the input into the pass being recorded, and the tails of those done.
    fn write(&mut self, input: [f32; 2]) {
        let mut full = false;
        let mut tails_done = false;
        for pass in self.passes.iter_mut().flatten() {
            if pass.open {
                if !pass.take.push(input) {
                    full = true;
                    continue;
                }
                pass.shape.frames += 1;
            } else if pass.tail > 0 {
                // A tail that finds no room ends where it is.
                pass.tail = if pass.take.push(input) {
                    pass.tail - 1
                } else {
                    0
                };
                tails_done |= pass.tail == 0;
            }
        }
        if full {
            match self.mode {
                // Out of room, a first pass closes where it is, whole steps of it.
                LoopMode::Recording => {
                    if let Some(recording) = &mut self.recording {
                        recording.target = None;
                    }
                    self.close_full();
                }
                _ => self.close_open(),
            }
        }
        if tails_done {
            self.finish_tails();
        }
    }

    /// A first pass out of room closes on the whole steps it has, or goes if it has none.
    fn close_full(&mut self) {
        let Some(recording) = self.recording else {
            return;
        };
        let Some(written) = self.first_open().map(|pass| pass.take.written()) else {
            return;
        };
        let step = recording.tempo.frames(1).max(1);
        let steps = written / step;
        if steps == 0 {
            self.drop_open();
            self.recording = None;
            self.mode = LoopMode::Stopped;
            return;
        }
        let frames = recording.tempo.frames(steps);
        let steps = u32::try_from(steps).unwrap_or(u32::MAX);
        self.close_first(frames, steps, written - frames);
    }

    /// Move on a frame: round the loop, an overdub's pass closing at its end and the next
    /// starting, carried on from it; or a first pass closing at its set length.
    fn advance(&mut self, played: Option<&PlayLoop>) {
        match self.mode {
            LoopMode::Playing | LoopMode::Overdubbing => {
                let length = self.length(played);
                if length == 0 {
                    self.mode = LoopMode::Stopped;
                    self.close_open();
                    return;
                }
                self.at += 1;
                if self.at >= length {
                    self.at = 0;
                    if self.mode == LoopMode::Overdubbing {
                        self.close_open();
                        self.open_pass(0, true);
                    }
                }
            }
            LoopMode::Recording => {
                let target = self.recording.and_then(|recording| recording.target);
                let written = self.first_open().map(|pass| pass.take.written());
                if let (Some((frames, steps)), Some(written)) = (target, written)
                    && written >= frames
                {
                    self.close_first(frames, steps, written - frames);
                }
            }
            LoopMode::Stopped => {}
        }
    }

    /// What the app's shown of it.
    pub(crate) fn shown(&self, played: Option<&PlayLoop>) -> LooperShown {
        let versioned = played
            .filter(|_| self.own.is_none())
            .map_or(0, |played| played.layers.len());
        let generation = self.generation;
        let own = self
            .passes
            .iter()
            .flatten()
            .filter(|pass| pass.generation == generation && !pass.open)
            .count();
        LooperShown {
            mode: self.mode,
            at: self.at,
            frames: self.length(played),
            recorded: self.first_open().map_or(0, |pass| pass.take.written()),
            layers: versioned + own,
            waiting: self.pending.map(|pending| pending.action),
            paused: self.paused,
        }
    }
}
