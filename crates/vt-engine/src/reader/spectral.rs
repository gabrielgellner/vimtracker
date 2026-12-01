//! The spectral stretcher a sampler's voice reads through under the `Spectral` warp (#290):
//! Signalsmith Stretch, the library behind the recipes' offline stretch (decisions 506 to 508),
//! run as the voice plays. Its pitch and speed are apart as under `Stretch`, but it's stretched
//! by a phase vocoder rather than by grains, so it lengthens and holds a tone as the offline
//! stretch does, at a share of a core per voice.
//!
//! A pitch moves as decision 508's shift moves it, exactly as varispeed does: the sound is
//! stretched at its own pitch to the speed over the pitch, then read back at the pitch, between
//! its frames on a cubic, so a note, a glide or an LFO moves every frequency by just what it
//! asks. The library's own transpose was a few cents sharp an octave down.
//!
//! The stretchers are made with the engine's, off the audio thread, and kept in a pool: for each
//! of the presets the song's entries ask for, `Fast`, `Normal` or `High`, [`VOICES`] of two
//! channels and as many of one, for a sound from a mono file, which takes about 40% less work. A
//! note takes one as it starts and gives it back once nothing plays it. How many play at once is
//! held to the work of [`VOICES`] at `Normal` in stereo, each counting by its preset and channels,
//! so `High`'s finer hop halves how many play and a mono sound lets more. The input
//! is the note's own sound read as the voice would read it, its loop, reverse and fades and all,
//! by a copy of the voice's reader running ahead of it by the stretcher's latency, so the note's
//! first frame is the sound's first and each frame after is on time. Where it's heard is kept to
//! where the voice's reader is, so `Tempo` and the loop's end stay in step with it.

use vt_model::bank::LiveQuality;
use vt_model::playable::Span;
use vt_model::samples::Frames;
use vt_stretch::Live;

use super::Reader;

/// How many voices at `Normal`, in stereo, can stretch spectrally at once, and how many
/// stretchers of each preset and kind the pool keeps. A note past them, or past their work,
/// plays through the `Stretch` warp's time-domain stretcher instead, as it does through a voice
/// with no pool.
pub(crate) const VOICES: usize = 8;

/// How many notes at `Normal`, in stereo, can start spectrally in one run, all at the same
/// moment, each costing about a millisecond of the audio thread as its stretcher's first windows
/// are worked out. More start through the `Stretch` warp's stretcher.
pub(crate) const STARTS_A_RUN: usize = 4;

/// What a voice's stretching costs, in tenths of one at `Normal` in stereo, by its preset and
/// whether it's mono, from `just costs machines` and `live_cost` (decisions 511, 514 and 515):
/// `Fast` two thirds of `Normal`, `High` nearly twice, one channel seven tenths of two. Starting
/// one costs the same shares of a start, as a start works out its first windows.
pub(crate) fn work(quality: LiveQuality, mono: bool) -> usize {
    match (quality, mono) {
        (LiveQuality::Fast, false) | (LiveQuality::Normal, true) => 7,
        (LiveQuality::Normal, false) => 10,
        (LiveQuality::High, false) => 19,
        (LiveQuality::Fast, true) => 5,
        (LiveQuality::High, true) => 13,
    }
}

/// The most work playing at once, and starting in a run.
const MOST_WORK: usize = VOICES * 10;
const MOST_START_WORK: usize = STARTS_A_RUN * 10;

/// How many frames the stretcher makes at a time.
const CHUNK: usize = 32;

/// The most frames of the sound the stretcher reads for each it makes, and the pitches it plays
/// between, as multiples of the sound's own.
const MOST_RATE: f64 = 8.0;
const LEAST_PITCH: f64 = 1.0 / 16.0;
const MOST_PITCH: f64 = 8.0;

/// A voice's claim on one of the pool's stretchers: which, of which preset, and which note it
/// was taken for, so a voice whose stretcher has gone to a newer note knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Ticket {
    group: u8,
    slot: u8,
    note: u32,
}

/// The stretchers the voices take as they start, made off the audio thread, so taking one
/// allocates nothing: a group for each preset the song asks for, in [`LiveQuality::ALL`]'s
/// order, each made once and kept, so a group added later moves in without allocating.
pub(crate) struct SpectralPool {
    groups: [Option<Box<[Slot]>>; 3],
    /// The last note one was taken for.
    notes: u32,
    /// How much work was started in this run.
    starts: usize,
}

impl std::fmt::Debug for SpectralPool {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SpectralPool")
            .field("presets", &self.presets())
            .field("taken", &self.taken())
            .finish_non_exhaustive()
    }
}

/// Which of the presets, in [`LiveQuality::ALL`]'s order.
pub(crate) type Presets = [bool; 3];

/// One stretcher and what feeds it.
struct Slot {
    live: Live,
    /// Whether it stretches one channel, for a sound from a mono file, whose two are the same.
    mono: bool,
    /// The note it's playing, if it's taken, whether a voice still holds it, and whether that
    /// voice is fading out, so a newer note can take it.
    note: Option<u32>,
    held: bool,
    fading: bool,
    /// Its input and output latencies, in frames.
    latencies: (f64, f64),
    /// What it reads the sound through, ahead of the voice, and whether that has reached the
    /// sound's end.
    feed: Reader,
    ended: bool,
    /// How many of the sound's frames it has been fed since the note started.
    fed: f64,
    /// How far into the sound, since the note started, the next frame it makes is from.
    made_at: f64,
    /// How far the voice had read as the note started here.
    base: f64,
    /// The frames it has made and not yet passed, and where the voice reads among them.
    made: Vec<[f32; 2]>,
    at: f64,
    /// Its input and output, one channel each; a stretcher of one channel uses the first.
    inputs: [Vec<f32>; 2],
    outputs: [[f32; CHUNK]; 2],
}

impl SpectralPool {
    /// A pool of the `Normal` preset's stretchers, at the program's rate, or none if the library
    /// failed. It allocates.
    #[cfg(test)]
    pub(crate) fn new(rate: u32) -> Option<Self> {
        Self::with_presets(rate, [false, true, false])
    }

    /// A pool with the presets asked for, each [`VOICES`] stretchers of two channels and as many
    /// of one, at the program's rate, or none if the library failed or none is asked for. It
    /// allocates.
    pub(crate) fn with_presets(rate: u32, presets: Presets) -> Option<Self> {
        if !presets.contains(&true) {
            return None;
        }
        let mut groups: [Option<Box<[Slot]>>; 3] = [None, None, None];
        for (group, quality) in groups.iter_mut().zip(LiveQuality::ALL) {
            if presets[quality.index()] {
                let (window, hop) = quality.quality().windows(rate);
                let slots = (0..2 * VOICES)
                    .map(|at| Slot::new(window, hop, at >= VOICES))
                    .collect::<Option<Vec<_>>>()?;
                *group = Some(slots.into_boxed_slice());
            }
        }
        Some(Self {
            groups,
            notes: 0,
            starts: 0,
        })
    }

    /// Which presets it has stretchers for.
    pub(crate) fn presets(&self) -> Presets {
        std::array::from_fn(|at| self.groups[at].is_some())
    }

    /// Take into it the presets another pool has that it hasn't, leaving the other with the rest.
    /// It moves them, so it allocates nothing, and can run on the audio thread.
    pub(crate) fn merge(&mut self, other: &mut Self) {
        for (own, theirs) in self.groups.iter_mut().zip(other.groups.iter_mut()) {
            if own.is_none() {
                *own = theirs.take();
            }
        }
    }

    /// Every stretcher, of every preset, with its preset's place.
    fn slots(&self) -> impl Iterator<Item = (usize, &Slot)> {
        self.groups
            .iter()
            .enumerate()
            .filter_map(|(at, group)| Some((at, group.as_deref()?)))
            .flat_map(|(at, group)| group.iter().map(move |slot| (at, slot)))
    }

    fn slots_mut(&mut self) -> impl Iterator<Item = &mut Slot> {
        self.groups
            .iter_mut()
            .flatten()
            .flat_map(|group| group.iter_mut())
    }

    /// How many of a voice's frames at a pitch its stretcher's output takes to be heard at a
    /// preset: how far ahead what it's fed now is heard.
    pub(super) fn lookahead(&self, quality: LiveQuality, pitch: f64) -> f64 {
        let latency = self.groups[quality.index()]
            .as_deref()
            .and_then(<[Slot]>::first)
            .map_or(0.0, |slot| slot.latencies.1);
        latency / pitch.clamp(LEAST_PITCH, MOST_PITCH)
    }

    /// How many are taken.
    pub(crate) fn taken(&self) -> usize {
        self.slots().filter(|(_, slot)| slot.note.is_some()).count()
    }

    /// The work of those taken, in tenths of a voice at `Normal` in stereo.
    fn working(&self) -> usize {
        self.slots()
            .filter(|(_, slot)| slot.note.is_some())
            .map(|(at, slot)| work(LiveQuality::ALL[at], slot.mono))
            .sum()
    }

    /// Start a run: give back each stretcher no voice holds now, given every voice's ticket and
    /// whether it's fading out.
    pub(crate) fn keep(&mut self, tickets: impl IntoIterator<Item = (Ticket, bool)>) {
        for slot in self.slots_mut() {
            slot.held = false;
            slot.fading = false;
        }
        for (ticket, fading) in tickets {
            if let Some(slot) = self.slot(ticket) {
                slot.held = true;
                slot.fading |= fading;
            }
        }
        for slot in self.slots_mut() {
            if !slot.held {
                slot.note = None;
            }
        }
        self.starts = 0;
    }

    /// Take a stretcher of a preset, of one channel or two, for a note: a free one while its
    /// work keeps within the work of [`VOICES`] at `Normal`, or failing that one of its preset
    /// and kind whose voice is fading out, the first of either, or none if the pool hasn't the
    /// preset, or enough are playing or have started this run.
    fn take(&mut self, quality: LiveQuality, mono: bool) -> Option<Ticket> {
        let cost = work(quality, mono);
        if self.starts + cost > MOST_START_WORK {
            return None;
        }
        let room = self.working() + cost <= MOST_WORK;
        let group = quality.index();
        let slots = self.groups[group].as_deref_mut()?;
        let kind = |slot: &Slot| slot.mono == mono;
        let free = room
            .then(|| {
                slots
                    .iter()
                    .position(|slot| kind(slot) && slot.note.is_none())
            })
            .flatten();
        let place = free.or_else(|| {
            slots
                .iter()
                .position(|slot| kind(slot) && slot.note.is_some() && slot.fading)
        })?;
        self.notes = self.notes.wrapping_add(1);
        self.starts += cost;
        let slot = &mut slots[place];
        slot.note = Some(self.notes);
        slot.held = true;
        slot.fading = false;
        Some(Ticket {
            group: group as u8,
            slot: place as u8,
            note: self.notes,
        })
    }

    /// The stretcher a ticket holds, if it still does.
    fn slot(&mut self, ticket: Ticket) -> Option<&mut Slot> {
        self.groups
            .get_mut(usize::from(ticket.group))?
            .as_deref_mut()?
            .get_mut(usize::from(ticket.slot))
            .filter(|slot| slot.note == Some(ticket.note))
    }

    /// Take a stretcher of a preset, of one channel for a sound from a mono file, and start it on
    /// the note `reader` plays from where it is, or none if there's none to take.
    #[allow(
        clippy::too_many_arguments,
        reason = "a note's place, sound, seed, pitch, speed, lead, preset and channels, read once"
    )]
    pub(super) fn start(
        &mut self,
        reader: &Reader,
        data: Frames<'_>,
        seed: u64,
        pitch: f64,
        time: f64,
        lead: Option<f64>,
        quality: LiveQuality,
        mono: bool,
    ) -> Option<Ticket> {
        let ticket = self.take(quality, mono)?;

        let slot = self.slot(ticket)?;
        if slot.start(reader, data, seed, pitch, time, lead) {
            Some(ticket)
        } else {
            slot.note = None;
            None
        }
    }

    /// The next frame of the note a ticket holds a stretcher for, at the pitch, the speed through
    /// the sound, how fast it will move through it over the stretcher's latency where that differs,
    /// and how far the voice has read, or none if its stretcher has gone to a newer note.
    #[allow(
        clippy::too_many_arguments,
        reason = "a voice's pitch, speed, lead and place, each read once a frame"
    )]
    pub(super) fn next(
        &mut self,
        ticket: Ticket,
        data: Frames<'_>,
        span: Option<Span>,
        pitch: f64,
        time: f64,
        lead: Option<f64>,
        read: f64,
    ) -> Option<[f32; 2]> {
        Some(self.slot(ticket)?.next(data, span, pitch, time, lead, read))
    }
}

/// How many frames of the sound the stretcher reads for each it makes over what it has yet to
/// give, at a pitch: the rate it makes at now, or, where the voice's speed through the sound
/// changes ahead, as at a warp marker, `lead`, how fast on average the voice will move through it
/// over that while, so what's fed now is what will be heard when it comes out.
fn ahead(lead: Option<f64>, pitch: f64, rate: f64) -> f64 {
    lead.map_or(rate, |lead| {
        (lead / pitch.clamp(LEAST_PITCH, MOST_PITCH)).clamp(0.0, MOST_RATE)
    })
}

/// A span as the feed reads it: the sound itself, its pitch and speed together.
fn plain(span: Span) -> Span {
    Span {
        stretch: false,
        spectral: false,
        ..span
    }
}

impl Slot {
    fn new(window: usize, hop: usize, mono: bool) -> Option<Self> {
        let live = Live::new(if mono { 1 } else { 2 }, window, hop)?;
        let (input, output) = live.latencies();
        // Room for the longest start, at the fastest rate, and a chunk after it.
        let room = live.seek_length(MOST_RATE as f32) + (MOST_RATE as usize + 1) * CHUNK;
        let feed = Reader::default();
        Some(Self {
            live,
            mono,
            note: None,
            held: false,
            fading: false,
            latencies: (input as f64, output as f64),
            feed,
            ended: false,
            fed: 0.0,
            made_at: 0.0,
            base: 0.0,
            made: Vec::with_capacity(4 * CHUNK),
            at: 0.0,
            inputs: [Vec::with_capacity(room), Vec::with_capacity(room)],
            outputs: [[0.0; CHUNK]; 2],
        })
    }

    /// How many frames of the sound it reads ahead of what it plays, at a rate.
    fn seek_length(&self, rate: f64) -> f64 {
        (self.latencies.0 + rate * self.latencies.1).floor()
    }

    /// Start on the note `reader` plays from where it is, seeking so the first frame it makes is
    /// the one there.
    fn start(
        &mut self,
        reader: &Reader,
        data: Frames<'_>,
        seed: u64,
        pitch: f64,
        time: f64,
        lead: Option<f64>,
    ) -> bool {
        self.feed = reader.feeding();
        self.ended = false;
        let pitch = pitch.clamp(LEAST_PITCH, MOST_PITCH);
        let rate = (time / pitch).clamp(0.0, MOST_RATE);
        let seek = self.seek_length(ahead(lead, pitch, rate)) as usize;
        self.read_into(data, seek);
        self.fed = seek as f64;
        self.made_at = 0.0;
        self.base = reader.read;
        self.made.clear();
        self.at = 0.0;
        let [left, right] = &self.inputs;
        if self.mono {
            self.live.start(seed, &[left])
        } else {
            self.live.start(seed, &[left, right])
        }
    }

    /// Read `count` frames of the sound through the feed into the inputs, silence once it's ended.
    fn read_into(&mut self, data: Frames<'_>, count: usize) {
        let room = self.inputs[0].capacity();
        let count = count.min(room);
        let [left, right] = &mut self.inputs;
        left.clear();
        right.clear();
        for _ in 0..count {
            let frame = if self.ended {
                [0.0; 2]
            } else {
                match self.feed.next(data) {
                    Some(frame) => {
                        self.ended = !self.feed.advance(1.0);
                        frame
                    }
                    None => {
                        self.ended = true;
                        [0.0; 2]
                    }
                }
            };
            left.push(frame[0]);
            right.push(frame[1]);
        }
    }

    /// Pass over `count` frames of the sound without feeding them, as a jump in rate asks for more
    /// than the stretcher keeps.
    fn skip(&mut self, data: Frames<'_>, count: usize) {
        for _ in 0..count {
            if self.ended {
                return;
            }
            if self.feed.next(data).is_none() || !self.feed.advance(1.0) {
                self.ended = true;
            }
        }
    }

    fn next(
        &mut self,
        data: Frames<'_>,
        span: Option<Span>,
        pitch: f64,
        time: f64,
        lead: Option<f64>,
        read: f64,
    ) -> [f32; 2] {
        // The feed follows the note's span as it changes, as moving a point does.
        if let Some(span) = span.map(plain)
            && self.feed.span != Some(span)
        {
            self.feed.respan(span);
        }
        let pitch = pitch.clamp(LEAST_PITCH, MOST_PITCH);
        while self.at + 2.0 >= self.made.len() as f64 {
            if !self.make(data, pitch, time, read, lead) {
                return [0.0; 2];
            }
        }
        let frame = cubic(&self.made, self.at);
        self.at += pitch;
        // What's been passed goes, but for a frame before where it reads, for the cubic.
        let passed = (self.at.floor() as usize).saturating_sub(1);
        if passed >= CHUNK {
            self.made.drain(..passed);
            self.at -= passed as f64;
        }
        if frame.iter().all(|value| value.is_finite()) {
            frame
        } else {
            [0.0; 2]
        }
    }

    /// Make a chunk of frames, reading as much of the sound as keeps where it's heard where the
    /// voice is: the frames it makes now are reached as the voice reads on at this pitch and
    /// speed, so at the chunk's end the sound should be as far on as the voice will be by then.
    fn make(
        &mut self,
        data: Frames<'_>,
        pitch: f64,
        time: f64,
        read: f64,
        lead: Option<f64>,
    ) -> bool {
        let gone = read - self.base;
        let until = (self.made.len() + CHUNK) as f64;
        let due = gone + (until - self.at) * time / pitch;
        let rate = ((due - self.made_at) / CHUNK as f64).clamp(0.0, MOST_RATE);
        self.made_at += rate * CHUNK as f64;
        let target = (self.made_at + self.seek_length(ahead(lead, pitch, rate))).round();
        let mut take = (target - self.fed).max(0.0) as usize;
        let room = self.inputs[0].capacity();
        if take > room {
            self.skip(data, take - room);
            self.fed += (take - room) as f64;
            take = room;
        }
        self.read_into(data, take);
        self.fed += take as f64;
        let [left, right] = &self.inputs;
        let [out_left, out_right] = &mut self.outputs;
        let processed = if self.mono {
            self.live.process(&[left], &mut [out_left])
        } else {
            self.live
                .process(&[left, right], &mut [out_left, out_right])
        };
        if !processed {
            return false;
        }
        if self.mono {
            self.made
                .extend(self.outputs[0].iter().map(|value| [*value; 2]));
        } else {
            self.made.extend(
                self.outputs[0]
                    .iter()
                    .zip(&self.outputs[1])
                    .map(|(left, right)| [*left, *right]),
            );
        }
        true
    }
}

/// The frames between two of them, on a Catmull-Rom cubic through the four around, the first
/// held before the start.
fn cubic(frames: &[[f32; 2]], at: f64) -> [f32; 2] {
    let index = at.floor() as usize;
    let t = (at - index as f64) as f32;
    let get = |place: usize| frames[place.min(frames.len() - 1)];
    let [a, b, c, d] = [
        get(index.saturating_sub(1)),
        get(index),
        get(index + 1),
        get(index + 2),
    ];
    std::array::from_fn(|channel| {
        let (a, b, c, d) = (a[channel], b[channel], c[channel], d[channel]);
        b + 0.5 * t * (c - a + t * (2.0 * a - 5.0 * b + 4.0 * c - d + t * (3.0 * (b - c) + d - a)))
    })
}
