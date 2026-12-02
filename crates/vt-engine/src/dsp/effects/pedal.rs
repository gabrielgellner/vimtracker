//! The `Distort` effect's guitar pedals, each modelled on a pedal's circuit and tuned against a
//! reference by its output alone, through `tools/compare`.
//!
//! - `Overdrive` is an Ibanez TS-808 Tube Screamer's clipping and tone stages, from ElectroSmash's
//!   "Tube Screamer Analysis" and from D. T. Yeh, J. S. Abel and J. O. Smith, "Simplified,
//!   physically-informed models of distortion and overdrive guitar effects pedals" (DAFx-07). An
//!   op-amp's gain branch, 4.7k and 47 nF to ground, only lets through what's over 720 Hz, and the
//!   gain it gets, the feedback's 51k and `Drive`'s 500k over the 4.7k, is clipped by a pair of
//!   1N914 diodes across that feedback, with its 51 pF taking off the highs as `Drive` goes up.
//!   What's clipped is added to the clean sound, so the bass passes clean under clipped mids: the
//!   Tube Screamer's mid hump. A 723 Hz low-pass, 1k and 220 nF, then darkens it, and the tone
//!   stage after it cuts or lifts the highs from there by as much as `Tone` asks, up to the 15 dB
//!   its 220R and 1k give either way: at `80` it does nothing, so the highs fall away past the
//!   mids, as both the circuit and Ableton Live's Pedal in its Overdrive mode have them (decision
//!   266). `Amount`'s taper stays the circuit's log pot, as Pedal's Drive differs from it.
//! - `Hot` is the same Tube Screamer with Pedal's Drive in place of the circuit's (decision 527): a
//!   linear 1.8M pot, so its gain rises evenly with `Amount` and the bass in its gain branch is
//!   driven into the diodes along with the mids, clipping from as quiet as Pedal's does at every
//!   Drive. After the tone stage come Pedal's `Bass`, a peak around 91 Hz, and its `Mid`, a peak
//!   at one of three places, each fitted to Pedal's by its output.
//! - `Distortion` is an op-amp distortion's, as ElectroSmash's "ProCo RAT Analysis" lays out:
//!   high gain, then clipping to ground, then a tone low-pass. Its gain, its clip's knee and offset,
//!   and its level are fitted to Arturia's Dist OPAMP-21, after Tech 21's SansAmp, in its `Modern` mode,
//!   which has no EQ of its own: a clip much harder than a diode's, which stays flat at the
//!   ceiling however hard it's driven. `Tone` is a 12 dB an octave low-pass, as the RAT's `Filter`
//!   is a low-pass, though a gentler one.
//!
//! Each runs its clipping at four times the rate. The circuit values are the published
//! schematics'; everything else, the scaling, the fitting and the code, is this program's own.

use std::f32::consts::TAU;

use vt_model::insert::DistortType;

use crate::dsp::blocks::biquad::Biquad;
use crate::dsp::blocks::coefficient::of_corner;
use crate::dsp::blocks::oversampler::QuadrupleOversampler;
use crate::dsp::blocks::plaits_parts::Svf;
use crate::dsp::blocks::sides::{SameBits, Sides, same_bits_by_fields};
use crate::dsp::blocks::smoother::Smoothed;

/// How many volts full scale stands for in the Tube Screamer: about what a TB-303 puts out, a volt
/// from peak to peak.
const VOLTS_AT_FULL_SCALE: f32 = 0.5;
/// How many times the rate the clipping runs at.
const OVERSAMPLING: f32 = 4.0;

/// A 1N914's saturation current, in amps, and its thermal voltage times its ideality, in volts.
const DIODE_SATURATION_CURRENT: f32 = 2.52e-9;
const DIODE_THERMAL_VOLTAGE: f32 = 1.752 * 0.025_85;
/// How many Newton steps solve a diode pair's voltage. Each starts from above and closes in, and
/// five are within a microvolt for anything a pedal is given.
const DIODE_STEPS: usize = 5;

/// The Tube Screamer's gain branch to ground: 4.7k and 47 nF, so only what's over 720 Hz is
/// clipped.
const OVERDRIVE_GAIN_RESISTOR: f32 = 4_700.0;
const OVERDRIVE_GAIN_CAPACITOR: f32 = 47e-9;
/// Its feedback: 51k, `Drive`'s 500k log pot, and 51 pF across them.
const OVERDRIVE_FEEDBACK_RESISTOR: f32 = 51_000.0;
const OVERDRIVE_DRIVE_POT: f32 = 500_000.0;
const OVERDRIVE_FEEDBACK_CAPACITOR: f32 = 51e-12;
/// The low-pass before its tone stage: 1k and 220 nF.
const OVERDRIVE_TONE_HZ: f32 = 723.0;
/// The tone stage, a treble cut and lift around an op-amp: its 220R and 220 nF to ground, from the
/// tone pot's wiper, and the 1k in the op-amp's feedback. Turned fully up they lift the highs by
/// 1 + 1k / 220R, 14.9 dB, from 593 Hz to 3.3 kHz; turned down they cut them as far; in the middle
/// they do nothing.
const OVERDRIVE_TONE_SHUNT_RESISTOR: f32 = 220.0;
const OVERDRIVE_TONE_SHUNT_CAPACITOR: f32 = 220e-9;
const OVERDRIVE_TONE_FEEDBACK_RESISTOR: f32 = 1_000.0;
/// Where its output's highs roll off.
const OVERDRIVE_TOP_HZ: f32 = 12_000.0;
/// Its `Level`, set so a 303 line at about -16 dBFS RMS, as the riff it was fitted on was, comes
/// out as loud as it went in at `Amount`'s and `Tone`'s defaults: within 0.05 dB still with the
/// darker tone stage, as most of a 303 line is under its mids.
const OVERDRIVE_LEVEL: f32 = 0.43;

/// `Hot`'s drive pot in place of the Tube Screamer's 500k log one: linear and 1.8M, so its gain
/// rises evenly with `Amount`, as Pedal's Drive does, from the circuit's 20.7 dB at `00` to
/// 1.85M over 4.7k, 51.9 dB, at `FF`, where the circuit reaches 41.4. Fitted so a sine starts to
/// clip within a dB of where Pedal's does at every Drive (decision 527).
const HOT_DRIVE_POT: f32 = 1_800_000.0;
/// The lowest its feedback capacitor's corner falls to is the Tube Screamer's with its drive fully
/// up, 5.7 kHz, as the feedback's resistance stands at no more than the circuit's there: with the
/// whole 1.85M the 51 pF would take the highs off from 1.7 kHz, which Pedal doesn't.
const HOT_FEEDBACK_CORNER_RESISTOR: f32 = OVERDRIVE_FEEDBACK_RESISTOR + OVERDRIVE_DRIVE_POT;
/// `Hot`'s level against `Overdrive`'s: 3 dB down, so a 303 line comes out as loud as through
/// Pedal at the same Drive, within a few tenths of a dB at 25, 50 and 100%.
const HOT_TRIM: f32 = 0.708;
/// `Hot`'s bands after its clip, each a peak: where, how wide and how far it lifts or cuts at its
/// ends, as Pedal's `Bass` and its `Mid` at each `Mid Freq` measure.
const HOT_BASS: (f32, f32, f32) = (91.0, 0.85, 12.6);
const HOT_MIDS: [(f32, f32, f32); 3] = [
    (521.0, 1.37, 7.8),
    (1_039.0, 0.58, 7.0),
    (1_834.0, 0.31, 6.7),
];
/// How much of a band's lift or cut its knob gives at a quarter, half and three quarters of the way
/// from the middle to either end, as Pedal's knobs do: most of it in the first half.
const HOT_BAND_TAPER: [f32; 5] = [0.0, 0.275, 0.67, 0.815, 1.0];

/// `Distortion`'s gain before it clips, in dB, at `Amount` `00`, and how much more `FF` adds:
/// Dist OPAMP-21's `Drive` from about 5% to 100%, as `Amount`'s place is that `Drive`'s.
const DISTORTION_LEAST_GAIN_DB: f32 = 17.5;
const DISTORTION_GAIN_RANGE_DB: f32 = 25.6;
/// How hard its clip's knee is, as the power in `x / (1 + |x|^n)^(1/n)`: a hard clip with only a
/// little rounding, fitted to Dist OPAMP-21's harmonics as it starts to clip.
const DISTORTION_KNEE: f32 = 10.0;
/// How far off centre its clip sits, as a share of its ceiling, as an op-amp's two rails or a pair
/// of diodes never quite match: one side clips a little before the other, which gives Dist
/// OPAMP-21's 2nd harmonic, about 28 dB under the fundamental just over the clip and falling as
/// it's driven harder.
const DISTORTION_OFFSET: f32 = 0.086;
/// What its clip's ceiling comes out at: Dist OPAMP-21's, 0.157, raised 3 dB so a 303 line
/// comes out as loud as it went in at the defaults.
const DISTORTION_CEILING: f32 = 0.22;
/// Its two high-passes going in, as Dist OPAMP-21's bass falls.
const DISTORTION_HIGH_PASS_HZ: f32 = 22.0;
/// Where `Tone` puts its low-pass, at `00` and at `FF`, evenly in octaves between.
const DISTORTION_DARKEST_HZ: f32 = 500.0;
const DISTORTION_BRIGHTEST_HZ: f32 = 12_000.0;
/// A Butterworth's resonance, for a tone low-pass with no peak.
const BUTTERWORTH: f32 = std::f32::consts::FRAC_1_SQRT_2;

/// The coupling capacitor out of each pedal, as a high-pass, which takes out the offset an uneven
/// sound's clipping leaves: as low as Dist OPAMP-21's, whose offset falls back over about 120 ms
/// once a note stops.
const OUTPUT_COUPLING_HZ: f32 = 1.3;

/// Below this, with nothing going in, the pedal has rung out and rests at an exact zero, so its
/// filters never decay into denormals.
const QUIET: f32 = 1e-9;

/// A log pot's share of its resistance at a place from `0` to `1`: a tenth at the middle.
#[inline]
fn audio_taper(place: f32) -> f32 {
    (100_f32.powf(place) - 1.0) / 99.0
}

/// The voltage across a pair of diodes, back to back, with a resistor across them or before them,
/// for the voltage `w` the resistor alone would have: it solves `w = v + k sinh(v / vt)`, where `k`
/// is twice the diodes' saturation current times the resistor.
#[inline]
pub(crate) fn diode_pair(w: f32, k: f32) -> f32 {
    let size = w.abs();
    // Both the resistor's straight line and the diodes' curve are over the solution, so starting
    // from the lower of the two, Newton's steps come down onto it and never past it.
    let mut v = size.min(DIODE_THERMAL_VOLTAGE * (size / k).asinh());
    for _ in 0..DIODE_STEPS {
        let rising = (v / DIODE_THERMAL_VOLTAGE).exp();
        let falling = 1.0 / rising;
        let error = v + k * 0.5 * (rising - falling) - size;
        let slope = 1.0 + k / DIODE_THERMAL_VOLTAGE * 0.5 * (rising + falling);
        v = (v - error / slope).max(0.0);
    }
    v.copysign(w)
}

/// How much of a band's lift or cut a knob from `-1` to `1` gives, from `-1` to `1`.
#[inline]
fn band_share(knob: f32) -> f32 {
    let along = knob.abs().min(1.0) * 4.0;
    let below = (along as usize).min(3);
    let within = along - below as f32;
    let share =
        HOT_BAND_TAPER[below] + (HOT_BAND_TAPER[below + 1] - HOT_BAND_TAPER[below]) * within;
    share.copysign(knob)
}

/// A clip that's straight through, then flat at 1, with a knee.
#[inline]
fn hard_knee(x: f32) -> f32 {
    x / (1.0 + x.abs().powf(DISTORTION_KNEE)).powf(1.0 / DISTORTION_KNEE)
}

/// `Distortion`'s clip: the knee, a little off centre, with nothing out for nothing in.
#[inline]
fn off_centre_clip(x: f32) -> f32 {
    hard_knee(x + DISTORTION_OFFSET) - hard_knee(DISTORTION_OFFSET)
}

/// One side's filters and oversampling.
#[derive(Debug, Clone, Copy, Default)]
struct Channel {
    oversampler: QuadrupleOversampler,
    /// The low-passes whose difference from what goes in is a high-pass: the Tube Screamer's gain
    /// branch at the higher rate, or `Distortion`'s two going in.
    high_pass: [f32; 2],
    /// The Tube Screamer's feedback capacitor, at the higher rate.
    feedback: f32,
    /// Its 723 Hz low-pass, its tone stage's shelf and its output's low-pass.
    tone: f32,
    shelf: f32,
    top: f32,
    /// `Distortion`'s tone low-pass.
    low_pass: Svf,
    /// `Hot`'s bass and middle bands.
    bass: [f32; 2],
    mid: [f32; 2],
    /// The output's coupling capacitor, as the low-pass its high-pass is the difference from.
    coupling: f32,
}

impl Channel {
    /// Whether anything is left ringing in it.
    fn rung_out(&self, last: f32) -> bool {
        last.abs() < QUIET
            && self.high_pass.iter().all(|state| state.abs() < QUIET)
            && self.feedback.abs() < QUIET
            && self.tone.abs() < QUIET
            && self.shelf.abs() < QUIET
            && self.top.abs() < QUIET
            && self.coupling.abs() < QUIET
            && self
                .bass
                .iter()
                .chain(&self.mid)
                .all(|state| state.abs() < QUIET)
    }

    /// One side through the Tube Screamer.
    #[inline]
    fn overdrive(&mut self, input: f32, worked: &Coefficients) -> f32 {
        let Coefficients {
            gain,
            diodes,
            gain_branch: branch,
            feedback,
            ..
        } = *worked;
        let Self {
            oversampler,
            high_pass,
            feedback: held,
            ..
        } = &mut *self;
        let volts = input * VOLTS_AT_FULL_SCALE;
        let driven = oversampler.process(volts, |x| {
            // The current through the gain branch, as a voltage across the feedback's resistance.
            high_pass[0] += (x - high_pass[0]) * branch;
            let through = (x - high_pass[0]) * gain;
            *held += (through - *held) * feedback;
            x + diode_pair(*held, diodes)
        });
        self.tone += (driven - self.tone) * worked.tone_low_pass;
        // The shelf: under it as it was, over it times `treble`.
        self.shelf += (self.tone - self.shelf) * worked.shelf;
        let toned = self.shelf + (self.tone - self.shelf) * worked.treble;
        self.top += (toned - self.top) * worked.top;
        self.top * OVERDRIVE_LEVEL / VOLTS_AT_FULL_SCALE
    }

    /// One side through the hotter Tube Screamer, then its bands.
    #[inline]
    fn hot(&mut self, input: f32, worked: &Coefficients) -> f32 {
        let driven = self.overdrive(input, worked) * HOT_TRIM;
        let bassed = worked.bass.process(&mut self.bass, driven);
        worked.mid.process(&mut self.mid, bassed)
    }

    /// One side through the op-amp distortion.
    #[inline]
    fn distortion(&mut self, input: f32, worked: &Coefficients) -> f32 {
        let (drive, high_pass) = (worked.drive, worked.distortion_high_pass);
        let mut x = input * drive;
        for state in &mut self.high_pass {
            *state += (x - *state) * high_pass;
            x -= *state;
        }
        let clipped = self.oversampler.process(x, off_centre_clip);
        self.low_pass.low_pass(clipped) * DISTORTION_CEILING
    }
}

impl SameBits for Channel {
    #[inline]
    fn same_bits(&self, other: &Self) -> bool {
        // The output's first, as what's most likely to differ.
        self.coupling.same_bits(&other.coupling)
            && self.top.same_bits(&other.top)
            && self.bass.same_bits(&other.bass)
            && self.mid.same_bits(&other.mid)
            && self.shelf.same_bits(&other.shelf)
            && self.tone.same_bits(&other.tone)
            && self.feedback.same_bits(&other.feedback)
            && self.high_pass.same_bits(&other.high_pass)
            && self.low_pass.same_bits(&other.low_pass)
            && self.oversampler.same_bits(&other.oversampler)
    }
}

/// The coefficients for the pedals' settings, the same on both sides.
#[derive(Debug, Clone, Copy)]
struct Coefficients {
    /// The Tube Screamer's gain, its diodes' `k`, and its one-poles: the gain branch and feedback
    /// at the higher rate, and its tone low-pass, tone shelf and output at the normal rate, with
    /// the shelf's gain over its corner.
    gain: f32,
    diodes: f32,
    gain_branch: f32,
    feedback: f32,
    tone_low_pass: f32,
    shelf: f32,
    top: f32,
    treble: f32,
    /// `Hot`'s bands.
    bass: Biquad,
    mid: Biquad,
    /// `Distortion`'s gain going in, and its high-passes' one-pole.
    drive: f32,
    distortion_high_pass: f32,
    /// The output coupling's one-pole.
    coupling: f32,
}

same_bits_by_fields!(Coefficients {
    gain,
    diodes,
    gain_branch,
    feedback,
    tone_low_pass,
    shelf,
    top,
    treble,
    bass,
    mid,
    drive,
    distortion_high_pass,
    coupling,
});

impl Default for Coefficients {
    fn default() -> Self {
        Self {
            gain: 0.0,
            diodes: 1.0,
            gain_branch: 0.0,
            feedback: 0.0,
            tone_low_pass: 0.0,
            shelf: 0.0,
            top: 0.0,
            treble: 1.0,
            bass: Biquad::FLAT,
            mid: Biquad::FLAT,
            drive: 1.0,
            distortion_high_pass: 0.0,
            coupling: 0.0,
        }
    }
}

/// What the pedals keep from frame to frame, small enough to keep in every slot. Nothing here
/// allocates.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Pedal {
    /// Each side's filters and oversampling, worked out once for both while a sound is the same
    /// on both sides, as a mono voice's is: most of a pedal's time is its clipping at four times
    /// the rate.
    channels: Sides<Channel>,
    tone: Smoothed,
    /// `Hot`'s bands, each from `-1` to `1`, and where its middle one sits.
    bass: Smoothed,
    mid: Smoothed,
    mid_freq: u8,
    /// The pedal, the settings and the rate the coefficients below were worked out for.
    worked_out: [f32; 7],
    coefficients: Coefficients,
    /// Whether it's resting at zero, with nothing going in.
    resting: bool,
}

same_bits_by_fields!(Pedal {
    channels,
    tone,
    bass,
    mid,
    mid_freq,
    worked_out,
    coefficients,
    resting,
});

impl Default for Pedal {
    fn default() -> Self {
        Self {
            channels: Sides::default(),
            tone: Smoothed::at(0.5),
            bass: Smoothed::at(0.0),
            mid: Smoothed::at(0.0),
            mid_freq: 1,
            worked_out: [f32::NAN; 7],
            coefficients: Coefficients::default(),
            resting: true,
        }
    }
}

impl Pedal {
    /// Follow the slot's `Tone`, from `0` to `1`, and `Hot`'s `Bass` and `Mid`, from `-1` to `1`,
    /// and `Mid freq`, a place among its three.
    pub(crate) fn follow(&mut self, tone: f32, bass: f32, mid: f32, mid_freq: u8) {
        self.tone.target = tone;
        self.bass.target = bass;
        self.mid.target = mid;
        self.mid_freq = mid_freq.min(HOT_MIDS.len() as u8 - 1);
    }

    /// Jump to the settings, for playing from the start or a pedal just chosen.
    pub(crate) fn settle(&mut self) {
        self.tone.settle();
        self.bass.settle();
        self.mid.settle();
    }

    /// Work out the coefficients for these settings, if they've moved.
    fn work_out(&mut self, kind: DistortType, amount: f32, tone: f32, rate: f32) {
        let hot = kind == DistortType::Hot;
        let (bass, mid) = if hot {
            (self.bass.value, self.mid.value)
        } else {
            (0.0, 0.0)
        };
        let key = [
            f32::from(hot),
            amount,
            tone,
            bass,
            mid,
            f32::from(self.mid_freq),
            rate,
        ];
        #[allow(
            clippy::float_cmp,
            reason = "the same settings to the bit need nothing worked out again"
        )]
        if self.worked_out == key {
            return;
        }
        self.worked_out = key;
        let higher = rate * OVERSAMPLING;
        let worked = &mut self.coefficients;
        // The Tube Screamer, or `Hot`'s hotter one.
        let (feedback, capacitor_feedback) = if hot {
            let feedback = OVERDRIVE_FEEDBACK_RESISTOR + HOT_DRIVE_POT * amount;
            (feedback, feedback.min(HOT_FEEDBACK_CORNER_RESISTOR))
        } else {
            let feedback = OVERDRIVE_FEEDBACK_RESISTOR + OVERDRIVE_DRIVE_POT * audio_taper(amount);
            (feedback, feedback)
        };
        worked.gain = feedback / OVERDRIVE_GAIN_RESISTOR;
        worked.diodes = 2.0 * DIODE_SATURATION_CURRENT * feedback;
        let branch_hz = 1.0 / (TAU * OVERDRIVE_GAIN_RESISTOR * OVERDRIVE_GAIN_CAPACITOR);
        worked.gain_branch = of_corner(branch_hz, higher);
        let feedback_hz = 1.0 / (TAU * capacitor_feedback * OVERDRIVE_FEEDBACK_CAPACITOR);
        worked.feedback = of_corner(feedback_hz.min(higher * 0.45), higher);
        worked.tone_low_pass = of_corner(OVERDRIVE_TONE_HZ, rate);
        worked.top = of_corner(OVERDRIVE_TOP_HZ.min(rate * 0.45), rate);
        // The tone stage: a first-order shelf whose zero and pole sit evenly either side of the
        // middle of the 593 Hz to 3.3 kHz they span fully up, as far apart as its gain, which goes
        // evenly in dB from the full cut at `00` to the full lift at `FF`, as Pedal's Treble does.
        let most = 1.0 + OVERDRIVE_TONE_FEEDBACK_RESISTOR / OVERDRIVE_TONE_SHUNT_RESISTOR;
        let lifted_hz =
            1.0 / (TAU * OVERDRIVE_TONE_SHUNT_RESISTOR * OVERDRIVE_TONE_SHUNT_CAPACITOR);
        let middle_hz = lifted_hz / most.sqrt();
        worked.treble = most.powf(2.0 * tone - 1.0);
        worked.shelf = of_corner((middle_hz * worked.treble.sqrt()).min(rate * 0.45), rate);
        if hot {
            let (hertz, q, most) = HOT_BASS;
            worked.bass = Biquad::peak(hertz, q, most * band_share(bass), rate);
            let (hertz, q, most) = HOT_MIDS[usize::from(self.mid_freq)];
            worked.mid = Biquad::peak(hertz, q, most * band_share(mid), rate);
        }
        // The op-amp distortion.
        worked.drive =
            10_f32.powf((DISTORTION_LEAST_GAIN_DB + amount * DISTORTION_GAIN_RANGE_DB) / 20.0);
        worked.distortion_high_pass = of_corner(DISTORTION_HIGH_PASS_HZ, rate);
        worked.coupling = of_corner(OUTPUT_COUPLING_HZ, rate);
        let tone_hz =
            DISTORTION_DARKEST_HZ * (DISTORTION_BRIGHTEST_HZ / DISTORTION_DARKEST_HZ).powf(tone);
        for channel in self.channels.both_mut() {
            channel.low_pass.set_exact(tone_hz / rate, BUTTERWORTH);
        }
    }

    /// One frame through the pedal `kind`, driven by `amount` from `0` to `1`. A kind that isn't a
    /// pedal leaves it as it is. `same` says its two sides are the same, bit for bit.
    #[inline]
    pub(crate) fn process(
        &mut self,
        kind: DistortType,
        input: [f32; 2],
        same: bool,
        amount: f32,
        smoothing: f32,
        rate: u32,
    ) -> [f32; 2] {
        let nothing_in = input == [0.0, 0.0];
        if nothing_in && self.resting {
            return [0.0; 2];
        }
        self.resting = false;
        let tone = self.tone.next(smoothing);
        self.bass.next(smoothing);
        self.mid.next(smoothing);
        self.work_out(kind, amount, tone, rate as f32);
        let worked = self.coefficients;
        let out = self.channels.process(input, same, |channel, input| {
            let pedal = match kind {
                DistortType::Overdrive => channel.overdrive(input, &worked),
                DistortType::Hot => channel.hot(input, &worked),
                DistortType::Distortion => channel.distortion(input, &worked),
                _ => return input,
            };
            channel.coupling += (pedal - channel.coupling) * worked.coupling;
            pedal - channel.coupling
        });
        if nothing_in
            && self
                .channels
                .current()
                .iter()
                .zip(out)
                .all(|(channel, last)| channel.rung_out(last))
        {
            // Start again from nothing, so no filter decays into denormals.
            self.channels = Sides::default();
            self.worked_out = [f32::NAN; 7];
            self.resting = true;
            return [0.0; 2];
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The diode pair's voltage by bisection, in double precision.
    fn bisected(w: f64, k: f64) -> f64 {
        let vt = f64::from(DIODE_THERMAL_VOLTAGE);
        let (mut low, mut high) = (0.0, w.abs());
        for _ in 0..200 {
            let middle = 0.5 * (low + high);
            if middle + k * (middle / vt).sinh() > w.abs() {
                high = middle;
            } else {
                low = middle;
            }
        }
        (0.5 * (low + high)).copysign(w)
    }

    #[test]
    fn the_diodes_are_solved_to_within_a_microvolt() {
        for k in [2.6e-4_f32, 2.8e-3, 5e-6] {
            for w in [
                -40.0_f32, -3.0, -0.5, -0.01, 0.0, 1e-4, 0.05, 0.3, 0.8, 2.0, 25.0, 300.0,
            ] {
                let solved = diode_pair(w, k);
                let exact = bisected(f64::from(w), f64::from(k));
                assert!(
                    (f64::from(solved) - exact).abs() < 1e-6,
                    "k {k}, w {w}: {solved} against {exact}"
                );
            }
        }
    }

    #[test]
    fn the_diodes_follow_a_small_voltage_and_hold_a_large_one_under_a_volt() {
        let k = 2.0 * DIODE_SATURATION_CURRENT * OVERDRIVE_FEEDBACK_RESISTOR;
        assert!((diode_pair(0.01, k) - 0.01).abs() < 1e-4);
        assert!(diode_pair(100.0, k) < 0.9);
        assert!(
            diode_pair(100.0, k) > diode_pair(10.0, k),
            "it keeps rising, slowly"
        );
        assert_eq!(diode_pair(-0.4, k), -diode_pair(0.4, k));
    }

    #[test]
    fn the_hard_knee_is_straight_then_flat() {
        assert!((hard_knee(0.1) - 0.1).abs() < 1e-6);
        assert!((hard_knee(5.0) - 1.0).abs() < 1e-6);
        assert!((hard_knee(1.0) - 0.933).abs() < 1e-3);
        assert_eq!(hard_knee(-3.0), -hard_knee(3.0));
    }
}
