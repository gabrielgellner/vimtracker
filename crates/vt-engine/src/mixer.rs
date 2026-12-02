//! The final stage: how the master sums what reaches it, and the limiter.
//!
//! The limiter is a safety and not part of the sound. It does nothing up to full level and clips
//! hard above it, so the fix for hearing it is to turn the mix down.
//!
//! **Console summing** (#175, decision 522) is Airwindows' Console9, the summing at the heart of
//! ConsoleX: each sound reaching the master is encoded by Console9Channel's curve, the sum is
//! decoded by Console9Buss's, and the two curves are each other's inverse, so a sound alone comes
//! out as it went in and only where sounds overlap does the sum change. The encode bends a sample
//! `y` towards full scale as `1 - (1 - y)^φ`, the decode back as `1 - (1 - y)^(1/φ)`, each mirrored
//! for the negative side and held at full scale past it.
//!
//! A sound reaches the encode where it would with Console9Channel's fader and pan at their
//! defaults: its fader's unity, 0.7639, and its pan's centre, 0.7071, as a track's own `Level` and
//! `Pan` come first here as they do there, and its own pan gives the full level at the centre where
//! Console9's gives 3 dB less. The decode puts back what those took away, so the sum stays at the
//! level of a plain one. It's worked in `f64`, as Airwindows does, from and back to the `f32` the
//! mix is summed in, as a DAW's float buss is. Airwindows' noise against denormals and its dither
//! to the float buss are left out, so silence stays silence and the same sound always comes out
//! the same.
//!
//! Adapted from `plugins/LinuxVST/src/Console9Channel/Console9ChannelProc.cpp` and
//! `plugins/LinuxVST/src/Console9Buss/Console9BussProc.cpp` at
//! <https://github.com/airwindows/airwindows>, MIT:
//!
//! Copyright (c) 2018 Chris Johnson.
//!
//! Permission is hereby granted, free of charge, to any person obtaining a copy of this software
//! and associated documentation files (the "Software"), to deal in the Software without
//! restriction, including without limitation the rights to use, copy, modify, merge, publish,
//! distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the
//! Software is furnished to do so, subject to the following conditions:
//!
//! The above copyright notice and this permission notice shall be included in all copies or
//! substantial portions of the Software.
//!
//! THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING
//! BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
//! NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM,
//! DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
//! OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.

use vt_model::summing::Summing;

/// Console9Channel's pan at its centre: `sin(1.57079633 - 0.785398165)`, from its own rounded
/// quarter turn, so a little over 1/√2.
const PAN_CENTRE: f64 = 0.707_106_782_319_722_7;
/// Console9Channel's fader at its middle, its unity.
const FADER_UNITY: f64 = 0.763_932_022_500_211;
/// What Console9Channel scales a sample by before its curve, 1/φ.
const INTO_CURVE: f64 = 0.618_033_988_749_895;
/// The power of the encode's curve, φ, whose `1.618033988749895` is the same `f64`, and of the
/// decode's, 1/φ, as each plugin writes it.
const ENCODE_POWER: f64 = std::f64::consts::GOLDEN_RATIO;
const DECODE_POWER: f64 = 0.618_033_988_749_894_9;
/// What the decode multiplies by after its curve, to put back the pan, fader and scale the encode
/// took before its own, so a sound alone comes out at the level it went in.
const OUT_OF_CURVE: f64 = 1.0 / (PAN_CENTRE * FADER_UNITY * INTO_CURVE);

/// `1 - (1 - x)^power`, mirrored for the negative side and held at full scale past it, as both
/// plugins write it: through `log1p` and `expm1`, which stay exact as `x` passes through zero.
#[inline]
fn bend(x: f64, power: f64) -> f64 {
    if x > 1.0 {
        1.0
    } else if x > 0.0 {
        -((-x).ln_1p() * power).exp_m1()
    } else if x < -1.0 {
        -1.0
    } else if x < 0.0 {
        (x.ln_1p() * power).exp_m1()
    } else {
        x
    }
}

/// A sample on its way into Console9's sum: Console9Channel's encode, after its fader and pan at
/// their defaults.
#[inline]
pub fn console_encode(sample: f32) -> f32 {
    let into = f64::from(sample) * PAN_CENTRE * FADER_UNITY * INTO_CURVE;
    bend(into, ENCODE_POWER) as f32
}

/// The sum of encoded samples, decoded: Console9Buss's decode, at the level a plain sum has.
#[inline]
pub fn console_decode(sum: f32) -> f32 {
    (bend(f64::from(sum), DECODE_POWER) * OUT_OF_CURVE) as f32
}

/// A frame on its way into the master's sum, as `summing` sums.
#[inline]
pub fn into_sum(frame: [f32; 2], summing: Summing) -> [f32; 2] {
    match summing {
        Summing::Plain => frame,
        Summing::Console => frame.map(console_encode),
    }
}

/// The master's sum, as `summing` sums, ready for the master's slots.
#[inline]
pub fn out_of_sum(frame: [f32; 2], summing: Summing) -> [f32; 2] {
    match summing {
        Summing::Plain => frame,
        Summing::Console => frame.map(console_decode),
    }
}

/// A sample, or silence if it is a broken value, so that can't reach a device.
#[inline]
fn finite(sample: f32) -> f32 {
    if sample.is_finite() { sample } else { 0.0 }
}

/// Finish a summed stereo frame, keeping it in range if the limiter is on.
#[inline]
pub fn master(frame: [f32; 2], limiter: bool) -> [f32; 2] {
    frame.map(|sample| {
        let sample = finite(sample);
        if limiter {
            sample.clamp(-1.0, 1.0)
        } else {
            sample
        }
    })
}

/// What a level meter needs to know about some frames of the master.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Reading {
    /// The highest level going into the limiter.
    pub before: [f32; 2],
    /// The highest level coming out of it.
    pub after: [f32; 2],
    /// The samples going in, squared and added up, for an average over [`Self::frames`].
    pub power: [f32; 2],
    pub frames: u32,
}

impl Reading {
    /// Count one frame, given the mix going into [`master`] and what came out.
    #[inline]
    pub fn add(&mut self, mixed: [f32; 2], out: [f32; 2]) {
        for channel in 0..2 {
            let before = finite(mixed[channel]);
            self.before[channel] = self.before[channel].max(before.abs());
            self.after[channel] = self.after[channel].max(out[channel].abs());
            self.power[channel] += before * before;
        }
        self.frames += 1;
    }

    /// Count `frames` of the same frame, going into [`master`] and coming out. Silence leaves the
    /// peaks and power as they were, so it's only counted.
    pub fn add_steady(&mut self, mixed: [f32; 2], out: [f32; 2], frames: u32) {
        let silent = |frame: [f32; 2]| frame.iter().all(|sample| sample.to_bits() == 0);
        if silent(mixed) && silent(out) {
            self.frames += frames;
            return;
        }
        for _ in 0..frames {
            self.add(mixed, out);
        }
    }

    /// Add another reading, keeping the highest peaks of the two.
    pub fn merge(&mut self, other: Self) {
        for channel in 0..2 {
            self.before[channel] = self.before[channel].max(other.before[channel]);
            self.after[channel] = self.after[channel].max(other.after[channel]);
            self.power[channel] += other.power[channel];
        }
        self.frames += other.frames;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn through(level: f32) -> f32 {
        master([level; 2], true)[0]
    }

    #[test]
    fn up_to_full_level_nothing_changes_at_all() {
        for level in [0.0, 0.001, 0.25, 0.5, 0.75, 0.999, 1.0, -0.25, -0.999, -1.0] {
            assert_eq!(through(level), level);
        }
    }

    #[test]
    fn above_full_level_it_clips_hard() {
        for level in [1.001, 1.5, 4.0, 1000.0] {
            assert_eq!(through(level), 1.0);
            assert_eq!(through(-level), -1.0);
        }
    }

    #[test]
    fn with_the_limiter_off_nothing_changes() {
        let loud = 8.0;
        assert_eq!(master([loud, -loud], false), [loud, -loud]);
    }

    #[test]
    fn a_broken_value_becomes_silence_either_way() {
        for broken in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(master([broken, 0.5], true), [0.0, 0.5]);
            assert_eq!(master([broken, 0.5], false), [0.0, 0.5]);
        }
    }

    #[test]
    fn a_broken_value_cannot_stick_on_the_meter() {
        let mut reading = Reading::default();
        let mixed = [f32::NAN, f32::INFINITY];
        reading.add(mixed, master(mixed, true));
        assert_eq!(reading.before, [0.0, 0.0]);
        assert_eq!(reading.power, [0.0, 0.0]);
    }

    /// A sound alone comes through Console9's sum as it went in, to within two steps of the last
    /// bit, as the encoded sample is rounded to the `f32` the mix sums in, up to where the encode
    /// holds it.
    #[test]
    fn a_sound_alone_comes_out_of_console_as_it_went_in() {
        let mut worst = 0.0_f32;
        for step in -2900..=2900 {
            let x = step as f32 / 1000.0;
            let back = console_decode(console_encode(x));
            if x != 0.0 {
                worst = worst.max(((back - x) / x).abs());
            }
        }
        assert!(worst <= 2.0 * f32::EPSILON, "{worst}");
        assert_eq!(console_decode(console_encode(0.0)), 0.0);
        // Past where the encode holds, about 9.5 dB over full scale, the sum is held there too.
        let most = console_decode(console_encode(100.0));
        assert!((most - 2.995).abs() < 0.01, "{most}");
        assert_eq!(console_decode(console_encode(-100.0)), -most);
    }

    /// Two sounds together sum to more than a plain sum where their peaks meet, as the encode
    /// bends each down and the decode bends the sum up further, barely differently while they're
    /// quiet, and the same either way round.
    #[test]
    fn sounds_together_sum_louder_where_their_peaks_meet() {
        let sum = |a: f32, b: f32| console_decode(console_encode(a) + console_encode(b));
        let loud = sum(0.8, 0.8);
        assert!(loud > 1.8 && loud < 1.9, "{loud}");
        let quiet = sum(0.01, 0.01);
        assert!((quiet - 0.02).abs() < 0.0002, "{quiet}");
        assert_eq!(sum(0.3, -0.2), -sum(-0.3, 0.2));
        // Opposite sounds still cancel.
        assert_eq!(sum(0.5, -0.5), 0.0);
    }

    #[test]
    fn plain_summing_changes_nothing() {
        let frame = [0.75, -1.5];
        assert_eq!(into_sum(frame, Summing::Plain), frame);
        assert_eq!(out_of_sum(frame, Summing::Plain), frame);
    }

    #[test]
    fn a_reading_measures_before_and_after_the_limiter() {
        let mut reading = Reading::default();
        let mixed = [2.0, 0.25];
        reading.add(mixed, master(mixed, true));
        assert_eq!(reading.before, [2.0, 0.25]);
        assert_eq!(reading.after, [1.0, 0.25]);
        assert_eq!(reading.power, [4.0, 0.0625]);
        assert_eq!(reading.frames, 1);
    }
}
