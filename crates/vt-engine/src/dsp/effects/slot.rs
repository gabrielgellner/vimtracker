//! A track's slot: what it keeps for whichever effect it holds, and what plays it. An effect with
//! a long buffer keeps it in [`super::memory`]'s pool, and its DSP is in a file of its own; the
//! small effects are kept in every slot, and so is what [`Distort`](super::distort) keeps.
//!
//! What the slot needs to know of each effect comes from its DSP's [`SlotEffect`] and from its
//! description in the model, so an effect with a long buffer that the slot rings needs nothing
//! here.

use vt_model::constants::{CUT_FADE_FRAMES, MAX_TRACKS, UNITY_LEVEL};
use vt_model::insert::{Distort, DistortType, EffectKind, Insert, Place, Shown, Warps};
use vt_model::settings::Entry;
use vt_model::song::level_gain;

use crate::dsp::blocks::sides::{SameBits, same_sides};
use crate::dsp::blocks::smoother::Smoothed;
use crate::dsp::dynamics::compressor::Compressor as Dynamics;
use crate::dsp::dynamics::eq::ThreeBands;
use crate::dsp::dynamics::glue::PeakClip;
use crate::dsp::effects::colour::Saturation;
use crate::dsp::effects::distort::Distortion;
use crate::dsp::effects::exciter::Exciter as Excitement;
use crate::dsp::effects::memory::{BUFFERED_FACTS, Memory, MemoryPool, SILENT, SongPlace};
use crate::dsp::effects::phaser::Phaser as AllPasses;
use crate::dsp::filters::lpg::LowPassGate as Gate;
use crate::dsp::filters::vowel::Formants;
use crate::rng::Pcg32;

/// The note a slot's oscillator plays before the track has played one: middle C.
pub const DEFAULT_NOTE: f32 = 60.0;
/// How long switching a slot out or back in takes, in ms: long enough not to click, and short
/// enough that a step's lock of its bypass lands with the step.
pub(crate) const BYPASS_FADE_MS: f32 = 5.0;

/// What a slot effect does, besides how it's played: it's made on the edit thread, follows what's
/// set, is emptied for the pool and says how long its tail lasts, what it does with a sound that's
/// the same on both sides and how the slot blends it. One with a long buffer is reached through
/// [`Memory`]'s `match`es, which `memories!` writes, never through `dyn` (decision 340). One small
/// enough to keep in every slot is a variant of [`Kept`], which `kept!` writes; the pool never
/// holds it, so it has no tail the slot waits on. Nothing here may allocate but `new`, which
/// runs on the edit thread.
///
/// Each effect's own methods mostly have these names already, and an `impl` hands each call on to
/// them: a method of the type's own is picked over the trait's, so `self.follow(settings)` inside
/// one isn't a call back into it.
pub(crate) trait SlotEffect: Sized {
    /// Its settings, as its `Insert` holds them.
    type Settings: Copy;

    /// What it does with a sound that's the same on both sides. `Mono::Stereo` is always safe, and
    /// `tests/all/mono.rs` checks every other claim.
    const MONO: Mono = Mono::Stereo;
    /// How the slot blends what it gives with the sound going in, and turns it up or down.
    const MIXING: Mixing = Mixing::Wet;

    /// Made on the edit thread, with its long buffers.
    fn new(rate: u32) -> Self;
    /// Take what's set now, where the song is and this many frames in.
    fn follow(&mut self, settings: Self::Settings, song: SongPlace, frames: u64);
    /// Jump its settings to what's set, rather than gliding there: as it's only just started,
    /// and, kept in a slot, on every row read and preview while the track is quiet
    /// ([`InsertState::settle`]). Only settings jump: what the sound left in it, a filter's or
    /// a detector's state, a buffer or a phase, is its own and stays. One in the pool may jump
    /// more as it starts, its buffer empty: a delay's time, a tape's speed or a mode's crossfade.
    fn settle(&mut self) {}
    /// Jump as `settle` does, in the pool, on a row read or preview while the track is quiet
    /// ([`InsertState::settle`]): once its slot has heard it give nothing for `quiet_frames`
    /// with nothing coming in, so it holds nothing it would play. One whose quiet can't show
    /// that jumps only what can't step what it may still hold, or nothing.
    fn settle_quiet(&mut self) {
        self.settle();
    }
    /// Empty what it keeps, before the pool hands it out again.
    fn clear(&mut self);
    /// How many quiet frames in a row mean nothing's left in it, which is when it stops working
    /// and a quiet row may jump it by `settle_quiet`: `u32::MAX` while what it holds can always
    /// come back, frozen or looping.
    fn quiet_frames(&self, rate: u32) -> u32;
    /// Move what goes by the frame rather than by what it's done to where it is this many frames
    /// in, as taking its settings does.
    fn keep_time(&mut self, _frames: u64, _song: SongPlace) {}
    /// Give what draws random numbers its own generator, from the track's.
    fn seed(&mut self, _rng: Pcg32) {}
    /// Whether it's about to play something of its own with nothing going in, so it has to be
    /// woken.
    fn waking(&self) -> bool {
        false
    }
    /// A step has switched the slot's trigger on.
    fn strike(&mut self) {}
}

/// A slot effect the slot plays through its `ring`: a frame in, and what's wet out, with nothing
/// more from the slot. The limiter, Warps, the resonator, the comb and the frequency shifter aren't
/// rung: the slot plays each itself, handing it the note, its glide or another track.
pub(crate) trait Rung: SlotEffect {
    fn process(&mut self, input: [f32; 2]) -> [f32; 2];
}

/// Take what's set now, where the song is and this many frames in, and jump there if it's only
/// just started, `fresh`, rather than gliding from where it was.
#[inline]
pub(crate) fn follow_fresh<E: SlotEffect>(
    effect: &mut E,
    settings: E::Settings,
    song: SongPlace,
    frames: u64,
    fresh: bool,
) {
    effect.follow(settings, song, frames);
    if fresh {
        effect.settle();
    }
}

/// Each track's sound after its slots and before its level and mute, from the latest frame, for a
/// compressor that hears another track. A track renders in order, so one later than the listener
/// is heard a frame late, which is far too little to hear.
#[derive(Debug, Clone)]
pub struct SidechainFrames {
    pub frames: [[f32; 2]; MAX_TRACKS],
    /// How many sound tracks there are, so the returns' places are known.
    pub sounds: usize,
}

impl Default for SidechainFrames {
    fn default() -> Self {
        Self {
            frames: [[0.0; 2]; MAX_TRACKS],
            sounds: 0,
        }
    }
}

impl SidechainFrames {
    /// A track's latest frame, or silence for one that isn't there. A setting's range keeps a
    /// key on a track, so one past them is a mistake the tests should hear of.
    pub(crate) fn of(&self, track: usize) -> [f32; 2] {
        debug_assert!(track < self.frames.len(), "no track {track} to key from");
        self.frames.get(track).copied().unwrap_or_default()
    }
}

/// What an effect does with a sound that's the same on both sides, bit for bit, as a mono voice's
/// is until something spreads it. A slot is told whether what comes in is, by the slot before or by
/// the track looking once, and an effect that keeps it so tells the slot after.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mono {
    /// Each side goes through the same steps with its own state and nothing between them, so it
    /// works the left out alone and gives it to both, keeping the right's state to copy from the
    /// left's the moment the sides differ (`Sides`). What comes out is exactly what working out
    /// both gives. After the sides have differed, their states can stay apart for a while, so it
    /// works out both until they're the same again, and the slot looks at what comes out.
    OneSide,
    /// One state for both sides, such as a compressor's linked detector, and the same done to
    /// each: what comes out is the same on both sides, with nothing more to save, so the slot
    /// passes that on without looking.
    Linked,
    /// It spreads the sides apart or mixes them, or hasn't been looked at for this: it works out
    /// both, and the slot looks at what comes out.
    Stereo,
}

/// How a slot blends what its effect gives with the sound going in, by the effect's `Mix`, and
/// turns what comes out up or down by its `Gain`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mixing {
    /// What it gives is all wet, blended with the sound by `Mix`, then turned by `Gain`. Written
    /// so all wet and all dry are exact.
    Wet,
    /// What it gives is all wet. The sound stays at full while `Mix` brings what it gives up to
    /// full by the middle, and then the sound goes down, as a Space Echo's `Mix` does on
    /// TAPE-201, so turning it up from `00` to the middle only adds echo. Then turned by `Gain`;
    /// all wet and all dry are exact.
    Held,
    /// What it makes is added to the sound, as an Aural Exciter's is, so `Mix` at `00` is the
    /// sound alone and at `FF` the sound with all it makes.
    Added,
    /// It's blended with the sound by `Mix`, with nothing after: a compressor's makeup is its own,
    /// on what it turned down, so compressing in parallel turns up only that.
    Parallel,
    /// What it gives is already its own blend of the sound and what it made, as Clouds' and
    /// Beads' are, so the slot only turns it by `Gain`. Until its recording comes, the sound
    /// passes.
    Inside,
    /// It's all wet, and what it leaves alone comes through as it is, as an EQ's does, so the slot
    /// only turns it by `Gain`.
    AllWet,
}

/// What a slot needs to know of an effect: from its DSP's [`SlotEffect`], and where its `Mix` and
/// `Gain` are, from its description.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Facts {
    mono: Mono,
    mixing: Mixing,
    /// Where its `Mix` and its `Gain` are among the settings it keeps, found when `FACTS` is
    /// made.
    mix: Option<usize>,
    gain: Option<usize>,
}

impl Facts {
    /// What a DSP says of itself.
    pub(crate) const fn of<E: SlotEffect>() -> Self {
        Self {
            mono: E::MONO,
            mixing: E::MIXING,
            mix: None,
            gain: None,
        }
    }
}

/// An empty slot's: it passes the sound as it came, which is the same on both sides if it was.
const EMPTY: Facts = Facts {
    mono: Mono::Linked,
    mixing: Mixing::Wet,
    mix: None,
    gain: None,
};

/// A compressor's detector, and Glue's clip after its mix, which the slot keeps together.
#[derive(Debug, Clone, Copy, Default)]
struct Squeeze {
    dynamics: Dynamics,
    peak_clip: PeakClip,
}

impl SlotEffect for Squeeze {
    type Settings = <Dynamics as SlotEffect>::Settings;

    const MONO: Mono = <Dynamics as SlotEffect>::MONO;
    const MIXING: Mixing = <Dynamics as SlotEffect>::MIXING;

    fn new(rate: u32) -> Self {
        Self {
            dynamics: SlotEffect::new(rate),
            peak_clip: SlotEffect::new(rate),
        }
    }

    fn follow(&mut self, settings: Self::Settings, song: SongPlace, frames: u64) {
        SlotEffect::follow(&mut self.dynamics, settings, song, frames);
        SlotEffect::follow(&mut self.peak_clip, settings, song, frames);
    }

    fn settle(&mut self) {
        SlotEffect::settle(&mut self.dynamics);
        SlotEffect::settle(&mut self.peak_clip);
    }

    fn clear(&mut self) {
        *self = Self::default();
    }

    /// None: it's worked every frame, so the slot never waits on its tail.
    fn quiet_frames(&self, _rate: u32) -> u32 {
        0
    }
}

impl SameBits for Squeeze {
    #[inline]
    fn same_bits(&self, other: &Self) -> bool {
        self.dynamics.same_bits(&other.dynamics) && self.peak_clip.same_bits(&other.peak_clip)
    }
}

/// Makes [`Kept`], what a slot keeps for an effect small enough to keep in every slot rather than
/// in the pool, from one list of them, with `KEPT_IN_SLOT` and everything that hands a call on to
/// one of them by `match`. Each entry is the effect's name, which its [`EffectKind`], its `Insert`
/// and its `Kept` share, and its DSP, which implements [`SlotEffect`] and `Default`. The first
/// list's settle with nothing coming in, so a frame can leave one as it was, bit for bit
/// (`SameBits`); the second's go on by themselves, as a phaser's sweep and a vowel filter's block
/// do, so they never settle. How each is played is its own arm of [`InsertState::effect`], which
/// the compiler asks for. An effect with a long buffer is listed in `memories!` instead.
macro_rules! kept {
    (
        settling: $($still:ident($still_dsp:ty)),+ $(,)?;
        moving: $($moving:ident($moving_dsp:ty)),+ $(,)?;
    ) => {
        kept!(
            @made [$($still($still_dsp),)+ $($moving($moving_dsp),)+] [$($still),+] [$($moving),+]
        );
    };
    (@made [$($kind:ident($dsp:ty),)+] [$($still:ident),+] [$($moving:ident),+]) => {
        /// What a slot keeps for its effect, if the effect is small enough to keep in every slot:
        /// one of them at a time, inline, so nothing here allocates.
        #[derive(Debug, Clone)]
        enum Kept {
            /// An empty slot, or an effect with a long buffer, which is in the slot's `Memory`.
            None,
            $($kind($dsp),)+
        }

        /// The effects kept in every slot rather than in the pool, each with what its DSP says
        /// of itself.
        const KEPT_IN_SLOT: [(EffectKind, Facts); [$(EffectKind::$kind),+].len()] =
            [$((EffectKind::$kind, Facts::of::<$dsp>()),)+];

        impl Kept {
            /// What an effect keeps as it starts, and nothing for one that isn't kept here.
            fn of(insert: Insert) -> Self {
                match insert {
                    $(Insert::$kind(_) => Self::$kind(<$dsp>::default()),)+
                    _ => Self::None,
                }
            }

            /// Take what's set now, where the song is and this many frames in, and jump there if
            /// it's only just started, `fresh`.
            #[inline]
            fn follow(&mut self, insert: Insert, song: SongPlace, frames: u64, fresh: bool) {
                match (self, insert) {
                    $((Self::$kind(dsp), Insert::$kind(settings)) => {
                        follow_fresh(dsp, settings, song, frames, fresh);
                    })+
                    _ => {}
                }
            }

            /// Jump to what's set rather than gliding there, by its own `settle`, so no kept
            /// effect is left out.
            fn settle(&mut self) {
                match self {
                    Self::None => {}
                    $(Self::$kind(dsp) => SlotEffect::settle(dsp),)+
                }
            }

            /// Whether it goes on by itself with nothing coming in, so it never settles.
            fn moves_by_itself(&self) -> bool {
                match self {
                    $(Self::$moving(_))|+ => true,
                    Self::None $(| Self::$still(_))+ => false,
                }
            }

            /// Whether everything a frame can change is as it is in `other`, bit for bit, but for
            /// what goes on by itself, which isn't looked at.
            fn same_bits(&self, other: &Self) -> bool {
                match (self, other) {
                    (Self::None, Self::None) => true,
                    $((Self::$still(mine), Self::$still(theirs)) => mine.same_bits(theirs),)+
                    $((Self::$moving(_), Self::$moving(_)) => true,)+
                    _ => false,
                }
            }
        }
    };
}

kept! {
    settling: Distort(Distortion), Eq(ThreeBands), Compressor(Squeeze), Lpg(Gate),
        Exciter(Excitement), Colour(Saturation);
    moving: Phaser(AllPasses), Vowel(Formants);
}

/// What every effect is to its slot, by [`EffectKind`]. Each has to be kept in the slot or in the
/// pool, not both, and has to have the `Mix` and `Gain` its mixing takes, or it doesn't build.
static FACTS: [Facts; EffectKind::COUNT] = {
    let mut found = BUFFERED_FACTS;
    let mut at = 0;
    while at < KEPT_IN_SLOT.len() {
        let (kind, facts) = KEPT_IN_SLOT[at];
        assert!(
            found[kind as usize].is_none(),
            "an effect is kept in its slot and in the pool"
        );
        found[kind as usize] = Some(facts);
        at += 1;
    }
    let mut facts = [EMPTY; EffectKind::COUNT];
    let mut at = 0;
    while at < EffectKind::COUNT {
        let Some(mut these) = found[at] else {
            panic!("an effect has no DSP");
        };
        let params = EffectKind::ALL[at].params();
        these.mix = output(params, "mix");
        these.gain = output(params, "gain");
        let (mixes, turns) = match these.mixing {
            Mixing::Wet | Mixing::Held | Mixing::Added => (true, true),
            Mixing::Parallel => (true, false),
            Mixing::Inside | Mixing::AllWet => (false, true),
        };
        assert!(
            !mixes || these.mix.is_some(),
            "an effect that mixes has no Mix"
        );
        assert!(
            !turns || these.gain.is_some(),
            "an effect that turns has no Gain"
        );
        facts[at] = these;
        at += 1;
    }
    facts
};

/// The place among `params` of the one stored as `key` among what comes out, if there's one.
const fn output(params: &[Entry], key: &str) -> Option<usize> {
    let mut at = 0;
    while at < params.len() {
        let param = &params[at];
        if matches!(param.place, Place::Output) && same_bytes(param.key.as_bytes(), key.as_bytes())
        {
            return Some(at);
        }
        at += 1;
    }
    None
}

const fn same_bytes(one: &[u8], other: &[u8]) -> bool {
    if one.len() != other.len() {
        return false;
    }
    let mut at = 0;
    while at < one.len() {
        if one[at] != other[at] {
            return false;
        }
        at += 1;
    }
    true
}

/// What the slot needs to know of the effect in it.
#[inline]
fn facts(insert: Insert) -> &'static Facts {
    match insert.kind() {
        Some(kind) => &FACTS[kind as usize],
        None => &EMPTY,
    }
}

/// What the slot eases and blends for an effect, as set: its amount, its mix and its gain.
fn levels(insert: Insert) -> (u8, u8, u8) {
    if insert.kind().is_none() {
        return (0, 0, UNITY_LEVEL);
    }
    let facts = facts(insert);
    let mix = || facts.mix.and_then(|at| insert.read(at)).unwrap_or(0xFF);
    let gain = || {
        facts
            .gain
            .and_then(|at| insert.read(at))
            .unwrap_or(UNITY_LEVEL)
    };
    let (mix, gain) = match facts.mixing {
        Mixing::Wet | Mixing::Held | Mixing::Added => (mix(), gain()),
        Mixing::Parallel => (mix(), UNITY_LEVEL),
        Mixing::Inside | Mixing::AllWet => (0xFF, gain()),
    };
    let amount = match insert {
        // `Down` sweeps how long it holds as the shaping modes sweep how hard they drive.
        Insert::Distort(Distort {
            kind: DistortType::Down,
            rate,
            ..
        }) => rate,
        Insert::Distort(Distort { amount, .. }) => amount,
        _ => 0,
    };
    (amount, mix, gain)
}

/// `wet` brought up to full by the middle of `mix` with `dry` at full, then `dry` taken down, and
/// both turned by `gain`, so all wet and all dry are exact.
#[inline]
pub(crate) fn held(wet: [f32; 2], dry: [f32; 2], mix: f32, gain: f32) -> [f32; 2] {
    let (wet_share, dry_share) = held_shares(mix);
    [
        (wet[0] * wet_share + dry[0] * dry_share) * gain,
        (wet[1] * wet_share + dry[1] * dry_share) * gain,
    ]
}

/// What [`held`] takes of the wet and of the dry at a mix from 0 to 1.
#[inline]
pub(crate) fn held_shares(mix: f32) -> (f32, f32) {
    ((2.0 * mix).min(1.0), (2.0 - 2.0 * mix).min(1.0))
}

/// `wet` blended with `dry` by `mix`, then turned by `gain`, so all wet and all dry are exact.
#[inline]
fn mixed(wet: [f32; 2], dry: [f32; 2], mix: f32, gain: f32) -> [f32; 2] {
    [
        (wet[0] * mix + dry[0] * (1.0 - mix)) * gain,
        (wet[1] * mix + dry[1] * (1.0 - mix)) * gain,
    ]
}

/// What a track keeps for one of its slots. Nothing here allocates.
#[derive(Debug, Clone)]
pub struct InsertState {
    /// What its effect keeps, if it needs a long buffer.
    memory: Option<Memory>,
    /// How many frames in a row it's been quiet. It starts with nothing to play.
    quiet: u32,
    insert: Insert,
    amount: Smoothed,
    mix: Smoothed,
    gain: Smoothed,
    /// What its effect keeps, if it's small enough to keep in every slot: a distortion's shaper
    /// beside its `Amount`, `Mix` and `Gain`, an EQ's bands, a compressor's detector and Glue's
    /// clip, a phaser's all-passes, a low-pass gate's follower, vactrol and filters, a vowel
    /// filter's formants, or an exciter's filters, detectors and oversampling.
    kept: Kept,
    /// How far the slot is switched in: `1` in, `0` bypassed. It crossfades in a straight line
    /// over [`BYPASS_FADE_MS`], so switching doesn't click.
    on: Smoothed,
    /// The track's note, as a MIDI note with its `Pitch` added, for an oscillator or resonator to
    /// follow.
    note: f32,
    /// The generator an effect that draws random numbers starts from, from the track's seed, so
    /// a song renders the same each time: Clouds' and Beads' grains.
    rng: Pcg32,
    /// A distortion of the type it was in, fading out under the new one's start, while a sound
    /// goes through it (decision 414).
    leaving: Option<Leaving>,
}

/// A distortion fading out as the slot's changes type: what it kept, how it was set, how hard it
/// drove, and how many frames of its fade are left. The new type starts afresh, so its filters'
/// and oversampling's empty start and the jump from one shape to the other are under the fade.
#[derive(Debug, Clone, Copy)]
struct Leaving {
    distortion: Distortion,
    settings: Distort,
    amount: f32,
    left: u32,
}

impl Leaving {
    /// How much of the old type is heard, as far into the fade as it is: half a cosine over
    /// [`CUT_FADE_FRAMES`], flat at both ends, the new type rising as it falls, so the two always
    /// add to the whole of what they share.
    fn share(&self) -> f32 {
        let into = 1.0 - self.left as f32 / CUT_FADE_FRAMES as f32;
        0.5 * (1.0 + (std::f32::consts::PI * into).cos())
    }
}

impl Default for InsertState {
    fn default() -> Self {
        Self {
            memory: None,
            quiet: u32::MAX,
            insert: Insert::Empty,
            amount: Smoothed::at(0.0),
            mix: Smoothed::at(0.0),
            gain: Smoothed::at(1.0),
            kept: Kept::None,
            on: Smoothed::at(1.0),
            note: DEFAULT_NOTE,
            rng: Pcg32::new(0, 0),
            leaving: None,
        }
    }
}

/// Whether it's the same effect, so it carries on rather than starting afresh. One that shows
/// each type's own settings, as Distort and Comp do, is a different effect in each type.
fn same_effect(before: Insert, after: Insert) -> bool {
    let kind = after.kind();
    before.kind() == kind
        && kind.is_none_or(|kind| match kind.spec().shown {
            Shown::All => true,
            Shown::ByType { type_at, .. } => {
                before.read(usize::from(type_at)) == after.read(usize::from(type_at))
            }
        })
}

impl InsertState {
    /// Take what's now in the slot, with what it keeps coming from and going back to the pool. If
    /// there's none free yet, it's silent and asks again next time.
    pub(crate) fn hold(
        &mut self,
        insert: Insert,
        pool: &mut MemoryPool,
        song: SongPlace,
        frames: u64,
    ) {
        // An empty slot taking an empty slot again has nothing to set: an empty slot's own
        // settings are never heard, and an effect put in it starts afresh.
        if matches!((self.insert, insert), (Insert::Empty, Insert::Empty)) && self.memory.is_none()
        {
            return;
        }
        let fresh = !same_effect(self.insert, insert);
        if fresh {
            self.give_back(pool);
        }
        self.take(insert, fresh, song, frames);
        let started = self.memory.is_none();
        if started {
            self.memory = pool.take(insert);
            if let Some(memory) = &mut self.memory {
                memory.seed(self.rng);
            }
        }
        if let Some(memory) = &mut self.memory {
            memory.follow(insert, song, frames, started);
            // A knock rings the tank with nothing going in, and a stutter just triggered has a
            // piece to take, so neither may stay asleep.
            if memory.waking() {
                self.quiet = 0;
            }
        }
    }

    /// Whether taking the same settings again would change nothing: it has what its effect keeps,
    /// if it keeps anything, and nothing in it is about to wake.
    pub(crate) fn holding(&self) -> bool {
        match &self.memory {
            Some(memory) => !memory.waking(),
            None => !Memory::kept_by(self.insert),
        }
    }

    /// What taking its settings again would still change, while they stay the same: what goes by
    /// the frame.
    pub(crate) fn keep_time(&mut self, frames: u64, song: SongPlace) {
        if let Some(memory) = &mut self.memory {
            memory.keep_time(frames, song);
        }
    }

    /// A step has switched the slot's trigger on: a stutter in it starts again from what comes in
    /// next, even if it's on already. Nothing else has one.
    pub(crate) fn strike(&mut self) {
        if let Some(memory) = &mut self.memory {
            memory.strike();
            if memory.waking() {
                self.quiet = 0;
            }
        }
    }

    /// Start drawing random numbers again from a generator of the track's, as playing from the top
    /// does, so what it plays repeats.
    pub(crate) fn reseed(&mut self, rng: Pcg32) {
        self.rng = rng;
        if let Some(memory) = &mut self.memory {
            memory.seed(rng);
        }
    }

    /// Give what it keeps back to the pool.
    pub(crate) fn give_back(&mut self, pool: &mut MemoryPool) {
        if let Some(memory) = self.memory.take() {
            pool.put(memory);
        }
        self.quiet = u32::MAX;
    }

    /// Take what's now in the slot, as `hold` does with the song standing still. A different
    /// effect starts afresh. What it keeps must be given back first, as this drops it.
    pub fn set(&mut self, insert: Insert) {
        self.take(
            insert,
            !same_effect(self.insert, insert),
            SongPlace::STILL,
            0,
        );
    }

    /// Take what's now in the slot, where the song is and this many frames in, starting afresh if
    /// `fresh`. Its long buffer follows in `hold`.
    fn take(&mut self, insert: Insert, fresh: bool, song: SongPlace, frames: u64) {
        let (amount, mix, gain) = levels(insert);
        let (amount, mix, gain) = (
            f32::from(amount) / 255.0,
            f32::from(mix) / 255.0,
            level_gain(f32::from(gain)),
        );
        if fresh {
            // A distortion changing type as it works fades the old type out under the new.
            let leaving = match (&self.kept, self.insert, insert) {
                (Kept::Distort(distortion), Insert::Distort(settings), Insert::Distort(_)) => {
                    Some(Leaving {
                        distortion: *distortion,
                        settings,
                        amount: self.amount.value,
                        left: CUT_FADE_FRAMES,
                    })
                }
                _ => None,
            };
            let (on, note, rng) = (self.on, self.note, self.rng);
            *self = Self::default();
            self.leaving = leaving;
            self.on = on;
            self.note = note;
            self.rng = rng;
            self.amount = Smoothed::at(amount);
            self.mix = Smoothed::at(mix);
            self.gain = Smoothed::at(gain);
            self.kept = Kept::of(insert);
        }
        self.kept.follow(insert, song, frames, fresh);
        self.insert = insert;
        self.amount.target = amount;
        self.mix.target = mix;
        self.gain.target = gain;
    }

    /// How far a compressor or limiter in the slot is turning down now, in dB, for a meter. Any
    /// other effect, or a bypassed one, turns down nothing.
    pub(crate) fn reduction(&self) -> f32 {
        if self.on.target == 0.0 {
            return 0.0;
        }
        match (&self.kept, self.insert, &self.memory) {
            (Kept::Compressor(squeeze), _, _) => squeeze.dynamics.reduction(),
            (_, Insert::Limit(_), Some(Memory::Limit(limiter))) => limiter.reduction(),
            _ => 0.0,
        }
    }

    /// How far a low-pass gate in the slot is open now, its level and cutoff from `0` to `1`, for
    /// the FX page's zoom to draw. Any other effect has none.
    pub(crate) fn opening(&self) -> Option<(f32, f32)> {
        match &self.kept {
            Kept::Lpg(gate) => Some(gate.opening()),
            _ => None,
        }
    }

    /// The track's note as it's heard, with its `Pitch`, which a resonator, comb, vowel filter or
    /// oscillator in the slot follows.
    pub(crate) fn note(&self) -> f32 {
        self.note
    }

    /// Whether it's got something left to play with nothing going in.
    #[inline]
    pub(crate) fn ringing(&self, rate: u32) -> bool {
        self.memory
            .as_ref()
            .is_some_and(|memory| self.quiet < memory.quiet_frames(rate))
    }

    /// What the slot would give for `input`, and whether its two sides are the same, if taking it
    /// would leave everything it keeps as it was, so that it would give the same for the same
    /// input every frame after. A mix bus whose slots all have settled like this with silence
    /// coming in can skip them until something comes in or changes. What it hears from another
    /// track has to stay as `sidechains` has it now. `smoothing` is what its settings move by.
    ///
    /// A copy of the slot, without its long buffer, takes the frame, and what it keeps is compared
    /// with the slot's bit for bit. One with a long buffer does no work only with nothing coming in
    /// and nothing ringing, and is otherwise never settled. A phaser's sweep, a vowel filter's
    /// block and `Down`'s hold go on by themselves, so they never settle either.
    pub(crate) fn settled(
        &self,
        input: [f32; 2],
        same: bool,
        smoothing: f32,
        rate: u32,
        sidechains: &SidechainFrames,
    ) -> Option<([f32; 2], bool)> {
        let moves_by_itself = self.kept.moves_by_itself()
            || matches!(
                self.insert,
                Insert::Distort(Distort {
                    kind: DistortType::Down,
                    ..
                })
            );
        let buffer_working =
            Memory::kept_by(self.insert) && (input != [0.0, 0.0] || self.ringing(rate));
        if !self.on.value.same_bits(&self.on.target)
            || moves_by_itself
            || buffer_working
            || self.leaving.is_some()
        {
            return None;
        }
        // An empty slot keeps nothing, so there's nothing to try.
        if let Some(passed) = self.passed_through(input, same) {
            return Some(passed);
        }
        let mut tried = self.without_memory();
        let out = tried.process_sides(input, same, smoothing, rate, sidechains);
        tried.kept_as(self).then_some(out)
    }

    /// The slot as it is but for its long buffer, which it doesn't have, to try a frame on.
    /// Each field is copied by hand rather than by `..self.clone()`, as cloning the slot would
    /// copy its `Memory` too, allocating on the audio thread.
    fn without_memory(&self) -> Self {
        let Self {
            memory: _,
            quiet,
            insert,
            amount,
            mix,
            gain,
            kept,
            on,
            note,
            rng,
            leaving,
        } = self;
        Self {
            memory: None,
            quiet: *quiet,
            insert: *insert,
            amount: *amount,
            mix: *mix,
            gain: *gain,
            kept: kept.clone(),
            on: *on,
            note: *note,
            rng: *rng,
            leaving: *leaving,
        }
    }

    /// Whether everything a frame can change, but for a long buffer, a phaser's and a vowel
    /// filter's, is as it is in `other`, bit for bit.
    fn kept_as(&self, other: &Self) -> bool {
        self.quiet == other.quiet
            && self.amount.same_bits(&other.amount)
            && self.mix.same_bits(&other.mix)
            && self.gain.same_bits(&other.gain)
            && self.on.same_bits(&other.on)
            && self.kept.same_bits(&other.kept)
    }

    /// Keep up what skipping these frames of silence, once the slot has settled, would leave
    /// behind: how long Warps has been quiet.
    pub(crate) fn rested(&mut self, frames: u32) {
        if let (Insert::Warps(_), Some(Memory::Warps(_))) = (self.insert, &self.memory) {
            self.quiet = self.quiet.saturating_add(frames);
        }
    }

    /// One frame through what the slot keeps. Once it's quiet with nothing going in, it does no work.
    #[inline]
    fn ring(&mut self, input: [f32; 2], rate: u32) -> [f32; 2] {
        let nothing_in = input == [0.0, 0.0];
        if nothing_in && !self.ringing(rate) {
            return [0.0, 0.0];
        }
        let Some(memory) = &mut self.memory else {
            return [0.0, 0.0];
        };
        let wet = memory.process(input);
        let quiet = nothing_in && wet[0].abs() < SILENT && wet[1].abs() < SILENT;
        self.quiet = if quiet {
            self.quiet.saturating_add(1)
        } else {
            0
        };
        wet
    }

    /// One frame through a limiter, all wet, and the dry frame as late. Like `ring`, once it's quiet
    /// with nothing going in it does no work, and it starts again as if it had let go.
    #[inline]
    fn limit(&mut self, input: [f32; 2], smoothing: f32, rate: u32) -> [[f32; 2]; 2] {
        let nothing_in = input == [0.0, 0.0];
        let resting = !self.ringing(rate);
        if nothing_in && resting {
            return [[0.0; 2]; 2];
        }
        let Some(Memory::Limit(limiter)) = &mut self.memory else {
            return [[0.0; 2]; 2];
        };
        if resting {
            limiter.rest();
        }
        let [wet, dry] = limiter.process(input, smoothing);
        let quiet = nothing_in && wet.iter().chain(&dry).all(|sample| sample.abs() < SILENT);
        self.quiet = if quiet {
            self.quiet.saturating_add(1)
        } else {
            0
        };
        [wet, dry]
    }

    /// One frame through Warps, all wet, hearing another track or playing its oscillator. It keeps
    /// going while either the slot's own sound or the track it hears has something in it, then
    /// fades out over its tail, so its oscillator and vocoder never stop dead.
    #[inline]
    fn warps(
        &mut self,
        input: [f32; 2],
        settings: Warps,
        smoothing: f32,
        sidechains: &SidechainFrames,
    ) -> [f32; 2] {
        let heard = |frame: [f32; 2]| frame[0].abs() >= SILENT || frame[1].abs() >= SILENT;
        let modulator = settings
            .source_track(sidechains.sounds)
            .map(|track| sidechains.of(track));
        let busy = heard(input) || modulator.is_some_and(heard);
        let Some(Memory::Warps(warps)) = &mut self.memory else {
            return [0.0; 2];
        };
        self.quiet = if busy {
            0
        } else {
            self.quiet.saturating_add(1)
        };
        let tail = warps.quiet_frames();
        if self.quiet >= tail {
            return [0.0; 2];
        }
        let fade = 1.0 - self.quiet as f32 / tail as f32;
        [warps.process(input, modulator, self.note, smoothing) * fade; 2]
    }

    /// One frame through a resonator or comb, all wet, tuned to the track's note, or a frequency
    /// shifter following it. Like `ring`, once it's quiet with nothing going in it does no work,
    /// and when it starts again it's at the note and what's set, rather than gliding there from
    /// where it stopped.
    #[inline]
    fn resonate(&mut self, input: [f32; 2], smoothing: f32, rate: u32) -> [f32; 2] {
        let nothing_in = input == [0.0, 0.0];
        let resting = !self.ringing(rate);
        if nothing_in && resting {
            return [0.0; 2];
        }
        let wet = match &mut self.memory {
            Some(Memory::Reso(resonator)) => {
                if resting {
                    resonator.settle();
                }
                resonator.process(input, self.note, smoothing)
            }
            Some(Memory::Comb(comb)) => {
                if resting {
                    comb.settle();
                }
                comb.process(input, self.note, smoothing)
            }
            Some(Memory::FreqShift(shifter)) => {
                if resting {
                    shifter.settle();
                }
                shifter.process(input, self.note, smoothing)
            }
            _ => return [0.0; 2],
        };
        let quiet = nothing_in && wet[0].abs() < SILENT && wet[1].abs() < SILENT;
        self.quiet = if quiet {
            self.quiet.saturating_add(1)
        } else {
            0
        };
        wet
    }

    /// Follow the track's note, for an oscillator, resonator, comb, vowel filter or frequency
    /// shifter of the slot's own.
    pub(crate) fn follow_note(&mut self, note: f32) {
        self.note = note;
    }

    /// Switch the slot out, or back in. It keeps running underneath, so a tail or a compressor's
    /// state carries on as if it had never gone.
    pub fn bypass(&mut self, bypassed: bool) {
        self.on.target = if bypassed { 0.0 } else { 1.0 };
    }

    /// Jump to the settings rather than gliding there: its switch, amount, mix and gain, every
    /// setting of an effect kept in the slot, and an effect in the pool by its `settle_quiet`.
    /// The track calls it on every row read, and every preview started, while nothing's sounding
    /// through it and no slot's tail is [`ringing`](Self::ringing), so a jump has nothing to
    /// step. An effect in the pool jumps all of its `settle` too as it's taken from the pool,
    /// with its buffer empty, and a resonator, comb or frequency shifter as it wakes.
    pub fn settle(&mut self) {
        self.leaving = None;
        self.on.settle();
        self.amount.settle();
        self.mix.settle();
        self.gain.settle();
        self.kept.settle();
        if let Some(memory) = &mut self.memory {
            memory.settle_quiet();
        }
    }

    /// How hard its distortion goes, eased, for Distort's tests.
    #[cfg(test)]
    pub(crate) fn amount(&self) -> Smoothed {
        self.amount
    }

    /// Whether the slot has no effect in it.
    pub(crate) fn is_empty(&self) -> bool {
        matches!(self.insert, Insert::Empty)
    }

    /// What an empty slot gives for a frame while it isn't fading, which is all
    /// [`InsertState::process_sides`] does with one: the frame as it came, with a NaN or an
    /// infinity heard as silence, and whether its sides are the same. It keeps nothing, so it's
    /// passed by without working through the rest. None for any other slot.
    #[inline]
    #[allow(
        clippy::float_cmp,
        reason = "the switch's ramp lands on its target exactly"
    )]
    pub(crate) fn passed_through(&self, input: [f32; 2], same: bool) -> Option<([f32; 2], bool)> {
        if !self.is_empty() || self.on.value != self.on.target {
            return None;
        }
        let out = input.map(|sample| if sample.is_finite() { sample } else { 0.0 });
        Some((out, same || same_sides(out)))
    }

    /// What its effect does with a sound that's the same on both sides, as its DSP's
    /// `SlotEffect::MONO` says. An empty slot is linked: it passes the sound as it came.
    pub fn mono(&self) -> Mono {
        facts(self.insert).mono
    }

    /// One frame through the slot, faded toward what came in as it's bypassed.
    #[inline]
    pub fn process(
        &mut self,
        input: [f32; 2],
        smoothing: f32,
        rate: u32,
        sidechains: &SidechainFrames,
    ) -> [f32; 2] {
        self.process_sides(input, same_sides(input), smoothing, rate, sidechains)
            .0
    }

    /// The same, with `same` saying whether the frame's two sides are the same, bit for bit, as
    /// the slot before found or made them, and saying whether those of what comes out are, for
    /// the slot after. False is always safe. A linked effect passes true on without looking; any other
    /// looks at what comes out, as one that works one side out for both can have sides that
    /// still differ for a while after the sound's did.
    #[inline]
    pub fn process_sides(
        &mut self,
        input: [f32; 2],
        same: bool,
        smoothing: f32,
        rate: u32,
        sidechains: &SidechainFrames,
    ) -> ([f32; 2], bool) {
        // A NaN or an infinity would stay in any filter or loop it reached, silencing the slot for
        // good whatever clips it on the way round, so it's heard as a frame of silence instead.
        // Sides that were the same, bit for bit, still are.
        let input = input.map(|sample| if sample.is_finite() { sample } else { 0.0 });
        let kept = same && self.mono() == Mono::Linked;
        let wet = self.effect(input, same, smoothing, rate, sidechains);
        #[allow(
            clippy::float_cmp,
            reason = "the switch's ramp lands on its target exactly"
        )]
        let out = if self.on.value == self.on.target {
            if self.on.target > 0.0 { wet } else { input }
        } else {
            // A straight line rather than a smoother's curve, so a step's lock is done within a
            // few ms of its step, however long it lasts.
            let by = 1000.0 / (BYPASS_FADE_MS * rate as f32);
            let on = if self.on.target > self.on.value {
                (self.on.value + by).min(self.on.target)
            } else {
                (self.on.value - by).max(self.on.target)
            };
            self.on.value = on;
            [
                input[0] + (wet[0] - input[0]) * on,
                input[1] + (wet[1] - input[1]) * on,
            ]
        };
        (out, kept || same_sides(out))
    }

    /// One frame through the effect. An empty slot does nothing else.
    #[inline]
    fn effect(
        &mut self,
        input: [f32; 2],
        same: bool,
        smoothing: f32,
        rate: u32,
        sidechains: &SidechainFrames,
    ) -> [f32; 2] {
        // The slot takes its effect and what it keeps for it together, so the two agree, and each
        // kept effect's arm reads its settings from the effect.
        let (wet, dry) = match &mut self.kept {
            Kept::None => match self.insert {
                Insert::Empty => return input,
                // The dry sound comes out as late as the limited one, so blending them doesn't
                // comb.
                Insert::Limit(_) => {
                    let [wet, dry] = self.limit(input, smoothing, rate);
                    (wet, dry)
                }
                Insert::Warps(settings) => {
                    (self.warps(input, settings, smoothing, sidechains), input)
                }
                Insert::Reso(_) | Insert::Comb(_) | Insert::FreqShift(_) => {
                    (self.resonate(input, smoothing, rate), input)
                }
                // Every other effect the slot rings. One that blends inside itself passes the
                // sound until its recording comes.
                insert => {
                    let waiting = self.memory.is_none() && facts(insert).mixing == Mixing::Inside;
                    let wet = if waiting {
                        input
                    } else {
                        self.ring(input, rate)
                    };
                    (wet, input)
                }
            },
            Kept::Compressor(squeeze) => {
                let Insert::Compressor(settings) = self.insert else {
                    return input;
                };
                // It hears its own input, or another track's as it was after its slots.
                let key = settings
                    .source_track(sidechains.sounds)
                    .map_or(input, |track| sidechains.of(track));
                let wet = squeeze
                    .dynamics
                    .process(input, key, settings, smoothing, rate);
                // Glue's clip is the last thing it does, after its makeup and the mix.
                let out = blended(
                    self.insert,
                    &mut self.mix,
                    &mut self.gain,
                    wet,
                    input,
                    smoothing,
                );
                return squeeze.peak_clip.process(out, rate);
            }
            Kept::Lpg(gate) => {
                let Insert::Lpg(settings) = self.insert else {
                    return input;
                };
                // It's opened by its own input, or another track's as it was after its slots.
                let key = settings
                    .source_track(sidechains.sounds)
                    .map_or(input, |track| sidechains.of(track));
                let wet = gate.process(input, same, key, settings, smoothing, rate);
                (wet, input)
            }
            Kept::Vowel(vowel) => {
                let wet = vowel.process(input, same, self.note, smoothing, rate);
                (wet, input)
            }
            Kept::Exciter(exciter) => (exciter.process(input, same, smoothing, rate), input),
            Kept::Colour(colour) => (colour.process(input, same, smoothing, rate), input),
            Kept::Phaser(phaser) => (phaser.process(input, smoothing, rate), input),
            Kept::Eq(eq) => (eq.process(input, same, smoothing, rate), input),
            Kept::Distort(distort) => {
                let Insert::Distort(settings) = self.insert else {
                    return input;
                };
                let amount = self.amount.next(smoothing);
                let mut wet =
                    distort.process(input, same, settings, amount, self.note, smoothing, rate);
                if let Some(leaving) = &mut self.leaving {
                    let old = leaving.distortion.process(
                        input,
                        same,
                        leaving.settings,
                        leaving.amount,
                        self.note,
                        smoothing,
                        rate,
                    );
                    leaving.left -= 1;
                    let share = leaving.share();
                    wet = [0, 1].map(|side| wet[side] + (old[side] - wet[side]) * share);
                    if leaving.left == 0 {
                        self.leaving = None;
                    }
                }
                (wet, input)
            }
        };
        blended(
            self.insert,
            &mut self.mix,
            &mut self.gain,
            wet,
            dry,
            smoothing,
        )
    }
}

/// What comes out of a slot's effect: what it gave, `wet`, with the `dry` sound as its effect's
/// [`Mixing`] says, at the slot's mix and gain.
#[inline]
fn blended(
    insert: Insert,
    mix: &mut Smoothed,
    gain: &mut Smoothed,
    wet: [f32; 2],
    dry: [f32; 2],
    smoothing: f32,
) -> [f32; 2] {
    match facts(insert).mixing {
        Mixing::Wet => {
            let mix = mix.next(smoothing);
            let gain = gain.next(smoothing);
            mixed(wet, dry, mix, gain)
        }
        Mixing::Held => {
            let mix = mix.next(smoothing);
            let gain = gain.next(smoothing);
            held(wet, dry, mix, gain)
        }
        Mixing::Added => {
            let mix = mix.next(smoothing);
            let gain = gain.next(smoothing);
            [
                (dry[0] + wet[0] * mix) * gain,
                (dry[1] + wet[1] * mix) * gain,
            ]
        }
        Mixing::Parallel => {
            let mix = mix.next(smoothing);
            mixed(wet, dry, mix, 1.0)
        }
        Mixing::Inside | Mixing::AllWet => {
            let gain = gain.next(smoothing);
            wet.map(|sample| sample * gain)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::effects::memory::BUFFERED;
    use crate::dsp::signals::{peak, sines};
    use vt_model::insert::{Compressor, CompressorType, Delay, Equaliser};
    use vt_model::random::NumericalRecipesLcg;

    #[test]
    #[allow(clippy::float_cmp, reason = "all dry and all wet are exact")]
    fn held_mixing_keeps_the_sound_to_the_middle_and_its_ends_exact() {
        let (wet, dry) = ([0.3, -0.7], [0.11, 0.5]);
        assert_eq!(held(wet, dry, 0.0, 1.0), dry);
        assert_eq!(held(wet, dry, 1.0, 1.0), wet);
        assert_eq!(held_shares(0.25), (0.5, 1.0));
        assert_eq!(held_shares(0.5), (1.0, 1.0));
        assert_eq!(held_shares(0.75), (1.0, 0.5));
    }

    const RATE: u32 = 48_000;
    /// Settings take effect at once, as the smoother has nothing to do.
    const NO_SMOOTHING: f32 = 1.0;

    #[test]
    fn every_kept_effect_settles_on_what_moved_while_it_was_quiet() {
        use vt_model::insert::{Exciter, LowPassGate, Phaser, Vowel};
        // A track coming back after its slot's settings moved while it was quiet, by an edit, a
        // lock left over or playing from the top, starts on them as a slot just filled does,
        // rather than gliding there from where it was (#923).
        let effects = [
            Insert::Distort(Distort::DEFAULT),
            Insert::Eq(Equaliser::DEFAULT),
            Insert::Compressor(Compressor::DEFAULT),
            Insert::Compressor(Compressor {
                kind: CompressorType::Console,
                ..Compressor::DEFAULT
            }),
            Insert::Compressor(Compressor {
                kind: CompressorType::Glue,
                ..Compressor::DEFAULT
            }),
            Insert::Lpg(LowPassGate::DEFAULT),
            Insert::Exciter(Exciter::DEFAULT),
            Insert::Colour(vt_model::insert::Colour::DEFAULT),
            Insert::Phaser(Phaser::DEFAULT),
            Insert::Vowel(Vowel::DEFAULT),
        ];
        for (kind, _) in KEPT_IN_SLOT {
            assert!(
                effects.iter().any(|insert| insert.kind() == Some(kind)),
                "{kind:?} isn't tried"
            );
        }
        let sidechains = SidechainFrames::default();
        let smoothing = crate::dsp::blocks::smoother::coefficient(RATE);
        let tone: Vec<f32> = sines(RATE as usize / 50, 220.0, 0.5, RATE).collect();
        for was in effects {
            // Every setting moved but a phaser's rate, which would have moved its sweep on while
            // it was quiet.
            let phaser = matches!(was, Insert::Phaser(_));
            let moved = settings_moved(was, |key| phaser && key == "rate");
            // Quiet for a while, one set so all along and the other moved at the end, then each
            // settled, as a row read while the track's quiet settles it.
            let quiet = |insert| {
                let mut state = InsertState::default();
                state.set(insert);
                for _ in 0..RATE / 10 {
                    state.process([0.0; 2], smoothing, RATE, &sidechains);
                }
                state
            };
            let mut set = quiet(moved);
            let mut moving = quiet(was);
            moving.set(moved);
            for state in [&mut set, &mut moving] {
                state.settle();
            }
            // Not opposite sides, as a gate hears the two together.
            let heard = |state: &mut InsertState| -> Vec<[u32; 2]> {
                tone.iter()
                    .map(|&sample| {
                        state
                            .process([sample, sample * 0.5], smoothing, RATE, &sidechains)
                            .map(f32::to_bits)
                    })
                    .collect()
            };
            assert_eq!(
                heard(&mut moving),
                heard(&mut set),
                "{moved:?} glided rather than starting on what's set"
            );
        }
    }

    /// `was` with every setting moved, each in the top half of its range to a quarter of the way
    /// up and the rest to three quarters, but its type, its mix and its gain, which the slot
    /// eases; what it hears, which stays its own input; and those whose key `kept` names.
    fn settings_moved(was: Insert, kept: impl Fn(&str) -> bool) -> Insert {
        let params = was.kind().unwrap().params();
        let moved = (0..params.len())
            .filter(|&at| {
                !matches!(params[at].place, Place::Type | Place::Output)
                    && params[at].key != "source"
                    && !kept(params[at].key)
            })
            .fold(was, |insert, at| {
                let value = insert.read(at).unwrap();
                let top = params[at].kind.top();
                let to = if value > top / 2 {
                    top / 4
                } else {
                    top - top / 4
                };
                insert.write(at, f32::from(to))
            });
        assert_ne!(moved, was, "{was:?} has settings to move");
        moved
    }

    /// Where the song is for the pooled effects' tests: still, at 120 BPM.
    const AT_120: SongPlace = SongPlace {
        frames_per_tick: 25.0,
        ..SongPlace::STILL
    };

    /// A slot holding `insert`, with a long buffer of its own from a pool made for it, which
    /// it keeps, to hold another setting of the same effect.
    fn pooled(insert: Insert) -> (InsertState, MemoryPool) {
        let mut song = vt_model::song::Song::new(1);
        song.tracks[0].inserts[0] = insert;
        let mut pool = MemoryPool::for_song(&song, RATE);
        let mut state = InsertState::default();
        state.hold(insert, &mut pool, AT_120, 0);
        assert!(state.memory.is_some(), "{insert:?} has a long buffer");
        (state, pool)
    }

    /// Each effect with a long buffer, in each of its types and modes.
    fn every_pooled_effect() -> Vec<Insert> {
        let pooled: Vec<Insert> = every_type_of_every_effect()
            .into_iter()
            .filter(|&insert| Memory::kept_by(insert))
            .collect();
        for kind in EffectKind::ALL {
            assert_eq!(
                pooled.iter().any(|insert| insert.kind() == Some(kind)),
                BUFFERED[kind as usize],
                "{kind:?}"
            );
        }
        pooled
    }

    /// The effects in the pool that jump nothing on a quiet row: their own level can keep what
    /// they hold from the quiet their slot hears, so a jump could step a sound still in them
    /// (`an_echo_clouds_and_beads_can_hold_a_sound_their_slot_hears_as_quiet`).
    const HELD_BACK: [EffectKind; 3] = [EffectKind::Echo, EffectKind::Clouds, EffectKind::Beads];

    /// Whether `insert` is one of [`HELD_BACK`].
    fn held_back(insert: Insert) -> bool {
        insert.kind().is_some_and(|kind| HELD_BACK.contains(&kind))
    }

    #[test]
    fn every_pooled_effect_settles_on_what_moved_while_it_was_quiet() {
        // As a kept effect does, an effect in the pool starts on what moved while its track was
        // quiet, rather than gliding there from where it was (#929). It had jumped only as it
        // was taken from the pool. But for those held back.
        let sidechains = SidechainFrames::default();
        let smoothing = crate::dsp::blocks::smoother::coefficient(RATE);
        // A second of a tone and two of what's left, long enough for a delay's and an echo's
        // repeats and grains from a second back.
        let tone: Vec<f32> = sines(RATE as usize, 220.0, 0.5, RATE)
            .chain(std::iter::repeat_n(0.0, RATE as usize * 2))
            .collect();
        let mut glided = Vec::new();
        for was in every_pooled_effect() {
            if held_back(was) {
                continue;
            }
            // Every setting moved but a spring's knock and a stutter's trigger, which set it
            // going rather than setting how it goes, and a freeze, which would hold the empty
            // recording and so hear nothing.
            let moved = settings_moved(was, |key| matches!(key, "knock" | "trig" | "freeze"));
            // Quiet for a while, one set so all along and the other moved at the end, then each
            // settled, as a row read while the track's quiet settles it.
            let quiet = |insert| {
                let (mut state, pool) = pooled(insert);
                for _ in 0..RATE / 10 {
                    state.process([0.0; 2], smoothing, RATE, &sidechains);
                }
                (state, pool)
            };
            let (mut set, _) = quiet(moved);
            let (mut moving, mut pool) = quiet(was);
            moving.hold(moved, &mut pool, AT_120, 0);
            for state in [&mut set, &mut moving] {
                state.settle();
            }
            // A stutter is struck with the note, as it passes the sound until then.
            let heard = |state: &mut InsertState| -> Vec<[u32; 2]> {
                state.strike();
                tone.iter()
                    .map(|&sample| {
                        state
                            .process([sample, sample * 0.5], smoothing, RATE, &sidechains)
                            .map(f32::to_bits)
                    })
                    .collect()
            };
            let (mut unmoved, _) = quiet(was);
            let set = heard(&mut set);
            assert_ne!(heard(&mut unmoved), set, "{was:?}: the move isn't heard");
            if heard(&mut moving) != set {
                glided.push(moved);
            }
        }
        assert!(
            glided.is_empty(),
            "these glided rather than starting on what's set: {glided:#?}"
        );
    }

    /// `insert` with the setting stored as `key` at `value`, if it has one.
    fn with_key(insert: Insert, key: &str, value: u8) -> Insert {
        let params = insert.kind().unwrap().params();
        match params.iter().position(|param| param.key == key) {
            Some(at) => insert.write(at, f32::from(value)),
            None => insert,
        }
    }

    /// Whether the slot plays an effect in the pool through its `ring`, rather than playing it
    /// itself with its note or another track.
    fn rung(insert: Insert) -> bool {
        !matches!(
            insert,
            Insert::Limit(_)
                | Insert::Warps(_)
                | Insert::Reso(_)
                | Insert::Comb(_)
                | Insert::FreqShift(_)
        )
    }

    /// A slot holding `insert` after two seconds of a tone, different on each side,
    /// and holding `then` from then on.
    fn after_a_tone(insert: Insert, then: Insert) -> InsertState {
        let smoothing = crate::dsp::blocks::smoother::coefficient(RATE);
        let sidechains = SidechainFrames::default();
        let (mut state, mut pool) = pooled(insert);
        state.strike();
        for sample in sines(RATE as usize * 2, 220.0, 0.5, RATE) {
            state.process([sample, -sample * 0.7], smoothing, RATE, &sidechains);
        }
        state.hold(then, &mut pool, AT_120, 0);
        state
    }

    /// What `memory` plays on with nothing coming in for `seconds`, as its loudest.
    fn plays_on(memory: &Memory, seconds: f32) -> f32 {
        let mut memory = memory.clone();
        let frames = (seconds * RATE as f32) as usize;
        peak((0..frames).flat_map(|_| memory.process([0.0; 2])))
    }

    #[test]
    fn a_slot_rings_while_its_effect_in_the_pool_holds_anything_it_would_play() {
        // A track settles an effect in the pool only once none of its slots is `ringing()`
        // (#929), which is once each has given nothing for its `quiet_frames` with nothing coming
        // in. Then what it holds must play nothing more, or a jump could step it. Each effect, in
        // each type and at its longest tail, is given 40 seconds to stop. A frozen recording,
        // which Grains, Clouds and Beads loop, and a delay at full feedback have to keep it
        // ringing. The limiter, Warps, the resonator, the comb and the frequency shifter aren't
        // rung: their slot settles each itself as it wakes, by the same test.
        let smoothing = crate::dsp::blocks::smoother::coefficient(RATE);
        let sidechains = SidechainFrames::default();
        let mut tried = Vec::new();
        for insert in every_pooled_effect()
            .into_iter()
            .filter(|&insert| rung(insert))
        {
            tried.push((insert, insert, false));
            // Its longest tail.
            let long = ["feedback", "decay", "intensity", "repeats"]
                .into_iter()
                .fold(insert, |insert, key| with_key(insert, key, 0xFF));
            tried.push((long, long, false));
            // Recording, then frozen.
            if by_key(insert, "freeze").is_some() {
                tried.push((insert, with_key(insert, "freeze", 1), true));
            }
        }
        let full = Insert::Delay(Delay {
            feedback: 0xFF,
            ..Delay::DEFAULT
        });
        tried.push((full, full, true));
        for (insert, then, holds) in tried {
            let mut state = after_a_tone(insert, then);
            let mut stopped = false;
            for _ in 0..RATE * 40 {
                state.process([0.0; 2], smoothing, RATE, &sidechains);
                if !state.ringing(RATE) {
                    stopped = true;
                    break;
                }
            }
            let memory = state.memory.as_ref().unwrap();
            let left = plays_on(memory, 2.0);
            if stopped {
                assert!(left < SILENT, "{then:?} stopped ringing holding {left}");
            }
            if holds {
                assert!(!stopped, "{then:?} stopped ringing");
                assert!(left > 0.01, "{then:?} holds only {left}");
            }
        }
    }

    #[test]
    fn an_effect_in_the_pool_settled_on_a_quiet_row_steps_into_nothing_it_held() {
        // After a sound, once its slot stops ringing, its settings move one way or the other
        // while the track is quiet, and a quiet row settles it, as `TrackState::settle` does if no
        // slot rings then (#929). What it plays at once must be nothing: a jump of a delay's
        // time, a pre-delay or a size into what it played before would step. Those held back
        // jump nothing.
        let smoothing = crate::dsp::blocks::smoother::coefficient(RATE);
        let sidechains = SidechainFrames::default();
        for was in every_pooled_effect()
            .into_iter()
            .filter(|&insert| rung(insert) && !held_back(insert))
        {
            let keep = |key: &str| matches!(key, "knock" | "trig" | "freeze");
            let moved = settings_moved(was, keep);
            for (from, to) in [(was, moved), (moved, settings_moved(moved, keep))] {
                let mut state = after_a_tone(from, from);
                for _ in 0..RATE * 40 {
                    if !state.ringing(RATE) {
                        break;
                    }
                    state.process([0.0; 2], smoothing, RATE, &sidechains);
                }
                assert!(!state.ringing(RATE), "{from:?} rings on");
                let mut pool = MemoryPool::for_song(&vt_model::song::Song::new(1), RATE);
                state.hold(to, &mut pool, AT_120, 0);
                if state.ringing(RATE) {
                    // The track doesn't settle it.
                    continue;
                }
                state.settle();
                let first = plays_on(state.memory.as_ref().unwrap(), 0.005);
                assert!(
                    first < SILENT,
                    "{to:?}, from {from:?}, reads {first} at once"
                );
            }
        }
    }

    #[test]
    fn a_delay_on_a_quiet_row_jumps_only_as_far_back_as_its_quiet_has_shown_empty() {
        // Its slot stops ringing once it's given nothing for its reach, which shows that much of
        // its buffer is empty, but not what's further back: what it played before. A time moved
        // longer while the track was quiet, jumped to on a quiet row, would read straight into
        // that, a step (#929). It glides there instead, as it did before, and a time moved
        // shorter jumps.
        let smoothing = crate::dsp::blocks::smoother::coefficient(RATE);
        let sidechains = SidechainFrames::default();
        let at = |time: u8| {
            Insert::Delay(Delay {
                time,
                feedback: 0,
                mix: 0xFF,
                ..Delay::DEFAULT
            })
        };
        // From an eighth to a bar, and to a sixteenth.
        let (eighth, bar, sixteenth) = (9, 17, 6);
        for (to, jumps) in [(bar, false), (sixteenth, true)] {
            let mut state = after_a_tone(at(eighth), at(eighth));
            for _ in 0..RATE * 10 {
                if !state.ringing(RATE) {
                    break;
                }
                state.process([0.0; 2], smoothing, RATE, &sidechains);
            }
            let mut pool = MemoryPool::for_song(&vt_model::song::Song::new(1), RATE);
            state.hold(at(to), &mut pool, AT_120, 0);
            assert!(!state.ringing(RATE), "the track settles it");
            state.settle();
            let Some(Memory::Delay(delay)) = &state.memory else {
                unreachable!("a delay keeps a long buffer");
            };
            let set = f64::from(vt_model::lfo::DIVISION_TICKS[usize::from(to)]) * 25.0;
            assert_eq!((delay.frames() - set).abs() < 0.5, jumps, "to {to}");
            let first = plays_on(state.memory.as_ref().unwrap(), 0.005);
            assert!(first < SILENT, "to {to}, it reads {first} at once");
        }
    }

    #[test]
    fn an_echo_clouds_and_beads_can_hold_a_sound_their_slot_hears_as_quiet() {
        // So none of them is settled on a quiet row (#929): with `Echo` down or `Blend` all dry,
        // what goes round in them goes on with none of it coming out, and stays once the slot
        // stops ringing, to be heard once the level's up.
        let smoothing = crate::dsp::blocks::smoother::coefficient(RATE);
        let sidechains = SidechainFrames::default();
        let echo = vt_model::insert::Echo::DEFAULT;
        let clouds = vt_model::insert::Clouds::DEFAULT;
        let beads = vt_model::insert::Beads {
            mode: vt_model::insert::BeadsMode::Delay,
            ..vt_model::insert::Beads::DEFAULT
        };
        for (hiding, heard) in [
            (
                Insert::Echo(vt_model::insert::Echo {
                    echo: 0,
                    intensity: 0xFF,
                    ..echo
                }),
                Insert::Echo(vt_model::insert::Echo {
                    intensity: 0xFF,
                    ..echo
                }),
            ),
            (
                Insert::Clouds(vt_model::insert::Clouds {
                    blend: 0,
                    feedback: 0xFF,
                    ..clouds
                }),
                Insert::Clouds(vt_model::insert::Clouds {
                    blend: 0xFF,
                    feedback: 0xFF,
                    ..clouds
                }),
            ),
            (
                Insert::Beads(vt_model::insert::Beads {
                    blend: 0,
                    feedback: 0xFF,
                    ..beads
                }),
                Insert::Beads(vt_model::insert::Beads {
                    blend: 0xFF,
                    feedback: 0xFF,
                    ..beads
                }),
            ),
        ] {
            // Heard while the tone plays, then hidden.
            let mut state = after_a_tone(heard, hiding);
            let mut stopped = false;
            for _ in 0..RATE * 30 {
                state.process([0.0; 2], smoothing, RATE, &sidechains);
                if !state.ringing(RATE) {
                    stopped = true;
                    break;
                }
            }
            assert!(stopped, "{hiding:?} kept ringing");
            let mut memory = state.memory.clone().unwrap();
            memory.follow(heard, AT_120, 0, false);
            let left = plays_on(&memory, 1.0);
            assert!(left > 0.01, "{hiding:?} held only {left}");
        }
    }

    #[test]
    fn an_empty_slot_passed_by_gives_what_working_it_through_does() {
        let sidechains = SidechainFrames::default();
        let frames = [
            [0.25, -0.5],
            [0.3, 0.3],
            [-0.0, 0.0],
            [f32::NAN, 0.1],
            [f32::INFINITY, f32::INFINITY],
        ];
        for bypassed in [false, true] {
            let mut state = InsertState::default();
            state.bypass(bypassed);
            state.settle();
            for frame in frames {
                for same in [false, true] {
                    let passed = state.passed_through(frame, same).unwrap();
                    let worked = state.process_sides(frame, same, NO_SMOOTHING, RATE, &sidechains);
                    assert_eq!(passed.0.map(f32::to_bits), worked.0.map(f32::to_bits));
                    assert_eq!(passed.1, worked.1);
                    assert_eq!(
                        state.settled(frame, same, NO_SMOOTHING, RATE, &sidechains),
                        Some(passed)
                    );
                }
            }
            // Fading in or out, it's worked through, as the fade moves.
            state.bypass(!bypassed);
            assert!(state.passed_through([0.1, 0.2], false).is_none());
        }
        let mut soft = InsertState::default();
        soft.set(Insert::Distort(Distort {
            kind: DistortType::Soft,
            amount: 0x80,
            ..Distort::DEFAULT
        }));
        assert!(soft.passed_through([0.1, 0.2], false).is_none());
    }

    #[test]
    fn an_empty_slot_leaves_the_sound_alone() {
        let mut state = InsertState::default();
        for sample in sines(1000, 220.0, 0.5, RATE) {
            assert_eq!(
                state.process([sample, -sample], 0.01, RATE, &SidechainFrames::default()),
                [sample, -sample]
            );
        }
    }

    #[test]
    fn bypassing_fades_rather_than_jumps_and_lands_on_the_input() {
        let mut state = InsertState::default();
        state.set(Insert::Distort(Distort {
            gain: 0x80,
            ..Distort::DEFAULT
        }));
        state.settle();
        let smoothing = crate::dsp::blocks::smoother::coefficient(RATE);
        let mut last = state.process([0.5; 2], smoothing, RATE, &SidechainFrames::default())[0];
        state.bypass(true);
        for _ in 0..RATE / 10 {
            let out = state.process([0.5; 2], smoothing, RATE, &SidechainFrames::default())[0];
            assert!((out - last).abs() < 0.03, "{last} to {out}");
            last = out;
        }
        assert_eq!(last, 0.5);
    }
    /// Every effect, with what comes round set high, fed a NaN once among ordinary sound: what
    /// comes out after stays finite and dies away, rather than the slot going silent for good.
    #[test]
    fn a_nan_going_in_is_gone_at_once_and_what_was_ringing_dies_away() {
        use vt_model::insert::*;
        let looped = [
            Insert::Delay(Delay {
                feedback: 0xE0,
                time: 6,
                ..Delay::DEFAULT
            }),
            Insert::Delay(Delay {
                feedback: 0xE0,
                time: 6,
                low_cut: 0x40,
                high_cut: 0xC0,
                drive: 0xFF,
                ..Delay::DEFAULT
            }),
            Insert::Reverb(Reverb {
                decay: 0xBD,
                ..Reverb::DEFAULT
            }),
            Insert::Plate(Plate {
                decay: 0xBD,
                ..Plate::DEFAULT
            }),
            Insert::Spring(Spring {
                decay: 0xFF,
                ..Spring::DEFAULT
            }),
            // Its longest tail takes over a minute to die away, so this one's its middle.
            Insert::Space(Space::DEFAULT),
            Insert::Hall(Hall {
                decay: 0x90,
                ..Hall::DEFAULT
            }),
            Insert::Phaser(Phaser {
                feedback: 0xFF,
                ..Phaser::DEFAULT
            }),
            Insert::Flanger(Flanger {
                feedback: 0xFF,
                ..Flanger::DEFAULT
            }),
            Insert::Pitch(Pitch {
                feedback: 0xFF,
                ..Pitch::DEFAULT
            }),
            Insert::Reso(Resonator::DEFAULT),
            Insert::Comb(Comb::DEFAULT),
            Insert::Comb(Comb {
                feedback: 0x10,
                ..Comb::DEFAULT
            }),
        ];
        let filtered = [
            Insert::Chorus(Chorus::DEFAULT),
            Insert::Chorus(Chorus {
                kind: ChorusType::Ensemble,
                ..Chorus::DEFAULT
            }),
            Insert::Eq(Equaliser::DEFAULT),
            Insert::Compressor(Compressor::DEFAULT),
            Insert::Limit(Limiter::DEFAULT),
            Insert::Tape(Tape::DEFAULT),
            Insert::Grains(Grains::DEFAULT),
            Insert::Warps(Warps::DEFAULT),
            Insert::Lpg(LowPassGate::DEFAULT),
            Insert::Vowel(Vowel::DEFAULT),
            Insert::Rotary(Rotary {
                fast: 1,
                drive: 0xFF,
                ..Rotary::DEFAULT
            }),
            Insert::Exciter(Exciter {
                drive: 0xFF,
                tone: 0x00,
                ..Exciter::DEFAULT
            }),
            Insert::Stutter(Stutter {
                trig: 1,
                ..Stutter::DEFAULT
            }),
            Insert::Distort(Distort {
                kind: DistortType::Hard,
                ..Distort::DEFAULT
            }),
            Insert::Distort(Distort {
                kind: DistortType::Overdrive,
                ..Distort::DEFAULT
            }),
            Insert::Distort(Distort {
                kind: DistortType::Hot,
                bass: 0xFF,
                mid: 0x00,
                ..Distort::DEFAULT
            }),
        ];
        let smoothing = crate::dsp::blocks::smoother::coefficient(RATE);
        let sidechains = SidechainFrames::default();
        for insert in looped.into_iter().chain(filtered) {
            let mut song = vt_model::song::Song::new(1);
            song.tracks[0].inserts[0] = insert;
            let mut pool = MemoryPool::for_song(&song, RATE);
            let mut state = InsertState::default();
            let song = SongPlace {
                frames_per_tick: 25.0,
                ..SongPlace::STILL
            };
            state.hold(insert, &mut pool, song, 0);
            state.settle();
            for sample in sines(RATE as usize / 4, 220.0, 0.5, RATE) {
                state.process([sample, -sample * 0.5], smoothing, RATE, &sidechains);
            }
            state.process([f32::NAN, f32::INFINITY], smoothing, RATE, &sidechains);
            let after: Vec<f32> = (0..RATE * 12)
                .flat_map(|_| state.process([0.0; 2], smoothing, RATE, &sidechains))
                .collect();
            assert!(after.iter().all(|s| s.is_finite()), "{insert:?}");
            let last = peak(&after[after.len() - RATE as usize / 5..]);
            assert!(last < 1e-3, "{insert:?}: {last}");
        }
    }

    /// Every effect, every compressor type with `Auto` and Glue's clip on, and every distortion.
    fn every_effect() -> Vec<Insert> {
        let mut inserts = Insert::ALL.to_vec();
        inserts.extend(CompressorType::ALL.map(|kind| {
            Insert::Compressor(Compressor {
                kind,
                auto: 1,
                peak_clip: 1,
                ..Compressor::DEFAULT
            })
        }));
        inserts.extend(DistortType::ALL.map(|kind| {
            Insert::Distort(Distort {
                kind,
                amount: 0xA0,
                ..Distort::DEFAULT
            })
        }));
        inserts
    }

    /// Every effect in each of its types and modes, with what the slot reads of it set apart from
    /// its defaults.
    fn every_type_of_every_effect() -> Vec<Insert> {
        let mut inserts = Vec::new();
        for insert in every_effect() {
            let Some(kind) = insert.kind() else {
                inserts.push(insert);
                continue;
            };
            let mut set = insert;
            for (at, param) in kind.params().iter().enumerate() {
                if let "mix" | "gain" | "amount" | "rate" = param.key {
                    set = set.write(at, (0x13 + 0x1D * at) as f32);
                }
            }
            inserts.push(set);
            for (at, param) in kind.params().iter().enumerate() {
                if param.place == Place::Type {
                    for value in 0..=param.kind.top() {
                        inserts.push(set.write(at, f32::from(value)));
                    }
                }
            }
        }
        inserts
    }

    /// The setting stored as `key` of an effect, found by its key alone.
    fn by_key(insert: Insert, key: &str) -> Option<u8> {
        let kind = insert.kind()?;
        let at = kind.params().iter().position(|param| param.key == key)?;
        insert.read(at)
    }

    /// What the slot eases and blends for each effect is read from the effect's own settings, by
    /// the rule its mixing gives: `Mix` unless it gives its own blend or is all wet, and `Gain`
    /// unless it's blended in parallel. Distort's drive is the one amount, `Rate` for `Down`.
    #[test]
    fn the_slot_reads_each_effects_levels_from_its_own_settings() {
        for insert in every_type_of_every_effect() {
            let Some(kind) = insert.kind() else {
                assert_eq!(levels(insert), (0, 0, UNITY_LEVEL));
                continue;
            };
            let mix = || by_key(insert, "mix").expect("a Mix");
            let gain = || by_key(insert, "gain").expect("a Gain");
            let (mix, gain) = match FACTS[kind as usize].mixing {
                Mixing::Wet | Mixing::Held | Mixing::Added => (mix(), gain()),
                Mixing::Parallel => (mix(), UNITY_LEVEL),
                Mixing::Inside | Mixing::AllWet => (0xFF, gain()),
            };
            let amount = match insert {
                Insert::Distort(Distort {
                    kind: DistortType::Down,
                    ..
                }) => by_key(insert, "rate").expect("a Rate"),
                Insert::Distort(_) => by_key(insert, "amount").expect("an Amount"),
                _ => 0,
            };
            assert_eq!(levels(insert), (amount, mix, gain), "{insert:?}");
        }
    }

    /// An effect carries on through a change of its settings, but one whose types don't all show
    /// the same settings is another effect in each type, and starts afresh.
    #[test]
    fn an_effect_whose_types_show_their_own_settings_starts_afresh_in_another() {
        let inserts = every_type_of_every_effect();
        let type_of = |insert: Insert| {
            let kind = insert.kind()?;
            let at = kind
                .params()
                .iter()
                .position(|param| param.place == Place::Type)?;
            insert.read(at)
        };
        let by_type = |insert: Insert| {
            inserts
                .iter()
                .filter(|other| other.kind() == insert.kind())
                .any(|other| other.params() != insert.params())
        };
        for &insert in &inserts {
            for &other in &inserts {
                let same = insert.kind() == other.kind()
                    && (!by_type(insert) || type_of(insert) == type_of(other));
                assert_eq!(same_effect(insert, other), same, "{insert:?} {other:?}");
            }
        }
    }

    #[test]
    fn each_effect_is_kept_in_its_slot_or_in_the_pool() {
        for kind in EffectKind::ALL {
            let kept = KEPT_IN_SLOT.iter().any(|(listed, _)| *listed == kind);
            assert_ne!(kept, BUFFERED_FACTS[kind as usize].is_some(), "{kind:?}");
        }
    }

    /// A slot holding `insert`, with a long buffer of its own if it takes one.
    fn holding(insert: Insert) -> InsertState {
        let mut song = vt_model::song::Song::new(1);
        song.tracks[0].inserts[0] = insert;
        let mut pool = MemoryPool::for_song(&song, RATE);
        let mut state = InsertState::default();
        let song = SongPlace {
            frames_per_tick: 100.0,
            ..SongPlace::STILL
        };
        state.hold(insert, &mut pool, song, 0);
        state.settle();
        state
    }

    #[test]
    fn a_settled_slot_gives_what_it_said_it_would_for_silence() {
        // After a sound, it's asked every 16 frames of silence, and each frame until the next is
        // worked out as usual and has to be what it said, as a resting mix trusts it.
        let smoothing = crate::dsp::blocks::smoother::coefficient(RATE);
        let sidechains = SidechainFrames::default();
        for insert in every_effect() {
            let mut state = holding(insert);
            for sample in sines(RATE as usize / 20, 220.0, 0.5, RATE) {
                state.process_sides([sample, sample * 0.8], false, smoothing, RATE, &sidechains);
            }
            let mut settled = 0;
            for _ in 0..RATE as usize / 16 {
                let said = state.settled([0.0; 2], true, smoothing, RATE, &sidechains);
                for _ in 0..16 {
                    let out = state.process_sides([0.0; 2], true, smoothing, RATE, &sidechains);
                    if let Some((frame, same)) = said {
                        assert!(frame.same_bits(&out.0), "{insert:?}: {frame:?} {out:?}");
                        assert_eq!(same, out.1, "{insert:?}");
                    }
                }
                settled += usize::from(said.is_some());
            }
            let never = matches!(
                insert,
                Insert::Phaser(_)
                    | Insert::Vowel(_)
                    | Insert::Distort(Distort {
                        kind: DistortType::Down,
                        ..
                    })
            );
            if never {
                assert_eq!(settled, 0, "{insert:?}");
            }
        }
    }

    /// A burst of a loud sine with noise on it, different on each side, then silence for at most
    /// `seconds`, until the slot has given exact silence for a second and, if `settles`, has
    /// settled. Returns when, in seconds, or none if it never did.
    #[allow(clippy::float_cmp, reason = "silence is exact zeros")]
    fn falls_silent(insert: Insert, seconds: usize, settles: bool) -> Option<f32> {
        let smoothing = crate::dsp::blocks::smoother::coefficient(RATE);
        let sidechains = SidechainFrames::default();
        let mut state = holding(insert);
        let mut rng = NumericalRecipesLcg::new(1);
        for sample in sines(RATE as usize / 5, 220.0, 0.9, RATE) {
            let noise = (rng.next_u32() >> 9) as f32 / (1 << 23) as f32 - 0.5;
            let frame = [sample + noise, sample * 0.7 - noise];
            state.process_sides(frame, false, smoothing, RATE, &sidechains);
        }
        let mut silent_since = None;
        for frame in 0..seconds * RATE as usize {
            let (out, _) = state.process_sides([0.0; 2], true, smoothing, RATE, &sidechains);
            if out != [0.0; 2] {
                silent_since = None;
                continue;
            }
            let since = *silent_since.get_or_insert(frame);
            let settled = !settles
                || state
                    .settled([0.0; 2], true, smoothing, RATE, &sidechains)
                    .is_some();
            if frame - since >= RATE as usize && settled {
                return Some(frame as f32 / RATE as f32);
            }
        }
        None
    }

    #[test]
    fn every_effect_falls_to_an_exact_silence_after_a_sound() {
        // Left to itself, a filter's state fell into the denormals and traded the smallest floats
        // between its states for good, so a delay after it rang for ever and a resting mix never
        // rested. Each slot now gives exact silence soon after a sound, and has settled too, but
        // for what moves by itself and what takes longer by design: a compressor's `Auto` follows
        // the level for a minute and a half before it settles, and a low-pass gate's vactrol takes
        // minutes to forget it was lit.
        for insert in every_effect() {
            let settles = !matches!(
                insert,
                Insert::Phaser(_)
                    | Insert::Vowel(_)
                    | Insert::Compressor(_)
                    | Insert::Lpg(_)
                    | Insert::Distort(Distort {
                        kind: DistortType::Down,
                        ..
                    })
            );
            assert!(
                falls_silent(insert, 30, settles).is_some(),
                "{insert:?} still sounds or moves after 30 s"
            );
        }
    }

    #[test]
    fn an_eq_at_its_narrowest_settles_too() {
        // The EQ at its narrowest and loudest.
        let narrow = Insert::Eq(Equaliser {
            low: 0xFF,
            mid: 0xFF,
            mid_q: 0xFF,
            high: 0xFF,
            ..Equaliser::DEFAULT
        });
        assert!(falls_silent(narrow, 30, true).is_some());
    }

    #[test]
    fn a_slot_has_settled_only_while_nothing_moves_it() {
        let smoothing = crate::dsp::blocks::smoother::coefficient(RATE);
        let sidechains = SidechainFrames::default();
        let silence = |state: &InsertState, input: [f32; 2]| {
            state
                .settled(input, same_sides(input), smoothing, RATE, &sidechains)
                .is_some()
        };
        let mut eq = holding(Insert::Eq(Equaliser::DEFAULT));
        assert!(
            !silence(&eq, [0.0; 2]),
            "its first frame works out its bands"
        );
        eq.process_sides([0.0; 2], true, smoothing, RATE, &sidechains);
        assert!(silence(&eq, [0.0; 2]), "and then it has settled");
        assert!(!silence(&eq, [0.5; 2]), "a sound moves it");
        eq.set(Insert::Eq(Equaliser {
            low: 0x20,
            ..Equaliser::DEFAULT
        }));
        assert!(!silence(&eq, [0.0; 2]), "a setting on its way moves it");
        let delay = holding(Insert::Delay(Delay::DEFAULT));
        assert!(silence(&delay, [0.0; 2]), "an empty delay has settled");
        assert!(
            !silence(&delay, [1e-30; 2]),
            "a long buffer settles only with nothing coming in"
        );
        let mut bypassed = holding(Insert::Eq(Equaliser::DEFAULT));
        bypassed.bypass(true);
        assert!(!silence(&bypassed, [0.0; 2]), "a switch fading moves it");
    }
}
