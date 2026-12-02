//! 808-style snare and hi-hat, from Mutable Instruments' Plaits. Ported to Rust from
//! `drums/analog_snare_drum.h` and `drums/hi_hat.h` with its square noise, and the state variable
//! filter in `stmlib/dsp/filter.h`.
//!
//! Copyright 2014, 2016 Emilie Gillet.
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

use super::Settings;
use super::virtual_analog::{BLOCK, Moving};
use crate::dsp::blocks::clip::soft_clip;
use crate::dsp::blocks::plaits_parts::Svf;
use crate::dsp::voices::SynthEngine;
use crate::rng::Pcg32;
use vt_model::machine::SynthVoice;
use vt_model::settings::voice_place;

#[inline]
fn semitones(interval: f32) -> f32 {
    2_f32.powf(interval / 12.0)
}

const SNARE_MODES: usize = 5;
const SNARE_RATIOS: [f32; SNARE_MODES] = [1.00, 2.00, 3.18, 4.16, 5.62];

/// One snare hit. It's plain data, so a track's state can hold one ahead of time.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Snare {
    rate: f32,
    rng: Pcg32,
    pulse_remaining: i32,
    pulse: f32,
    pulse_height: f32,
    /// Whether the strike's height is set, from its accent, which comes with the first block.
    struck: bool,
    pulse_lp: f32,
    noise_envelope: f32,
    /// How much of the noise is heard over the shell, as the last block ended on, which each block
    /// moves from to its own in a straight line, so `Snappy` turned while the snare rings doesn't
    /// step the shell's level.
    snappy: f32,
    /// Whether the next block takes its `Snappy` at once: a new note's, with its row's lock, and a
    /// cut voice's (decision 520).
    take: bool,
    resonators: [Svf; SNARE_MODES],
    noise_filter: Svf,
    output: [f32; BLOCK],
    at: usize,
}

impl SynthEngine for Snare {
    const NOISE: bool = true;

    fn new(rate: u32) -> Self {
        Self {
            rate: rate as f32,
            rng: Pcg32::new(0, 0),
            pulse_remaining: (1.0e-3 * rate as f32) as i32,
            pulse: 0.0,
            pulse_height: 0.0,
            struck: false,
            pulse_lp: 0.0,
            noise_envelope: 2.0,
            snappy: 0.0,
            take: true,
            resonators: [Svf::default(); SNARE_MODES],
            noise_filter: Svf::default(),
            output: [0.0; BLOCK],
            at: BLOCK,
        }
    }

    /// Choose this hit's noise.
    fn seed_noise(&mut self, seed: u32) {
        self.rng = Pcg32::new(u64::from(seed), 1);
    }

    /// The next frame, at a frequency as a fraction of the sample rate.
    #[inline]
    fn next(&mut self, frequency: f32, settings: Settings) -> f32 {
        if self.at == BLOCK {
            self.render(frequency.max(1e-5), settings);
            self.at = 0;
        }
        let sample = self.output[self.at];
        self.at += 1;
        sample
    }

    fn snap(&mut self) {
        self.take = true;
    }
}

impl Snare {
    fn render(&mut self, f0: f32, settings: Settings) {
        const SNAPPY: usize = voice_place(SynthVoice::Snare, "snappy");
        const TONE: usize = voice_place(SynthVoice::Snare, "tone");
        const DECAY: usize = voice_place(SynthVoice::Snare, "decay");
        const ACCENT: usize = voice_place(SynthVoice::Snare, "accent");
        let snappy = settings.at(SNAPPY);
        let tone = settings.at(TONE);
        let decay = settings.at(DECAY);
        let accent = settings.at(ACCENT);
        if !self.struck {
            self.pulse_height = 3.0 + 7.0 * accent;
            self.struck = true;
        }
        let mix = (snappy * 1.1 - 0.05).clamp(0.0, 1.0);
        let mut mixes = Moving::towards(if self.take { mix } else { self.snappy }, mix);
        self.snappy = mix;
        self.take = false;
        let decay_xt = decay * (1.0 + decay * (decay - 1.0));
        let pulse_decay = 1.0 - 1.0 / (0.1e-3 * self.rate);
        let q = 2000.0 * semitones(decay_xt * 84.0);
        let noise_decay = 1.0 - 0.0017 * semitones(-decay * (50.0 + snappy * 10.0));
        let exciter_leak = snappy * (2.0 - snappy) * 0.1;

        for (index, resonator) in self.resonators.iter_mut().enumerate() {
            let f = (f0 * SNARE_RATIOS[index]).min(0.499);
            let width = if index == 0 { q } else { q * 0.25 };
            resonator.set_fast(f, 1.0 + f * width);
        }

        let mut gain = [0.0; SNARE_MODES];
        if tone < 0.666_667 {
            // 808-style, with two modes.
            let tone = tone * 1.5;
            gain[0] = 1.5 + (1.0 - tone) * (1.0 - tone) * 4.5;
            gain[1] = 2.0 * tone + 0.15;
        } else {
            // What the 808 could have been with more.
            let mut tone = (tone - 0.666_667) * 3.0;
            gain[0] = 1.5 - tone * 0.5;
            gain[1] = 2.15 - tone * 0.7;
            for level in &mut gain[2..] {
                *level = tone;
                tone *= tone;
            }
        }

        let f_noise = (f0 * 16.0).clamp(0.0, 0.499);
        self.noise_filter.set_fast(f_noise, 1.0 + f_noise * 1.5);

        for out in &mut self.output {
            let pulse = if self.pulse_remaining > 0 {
                self.pulse_remaining -= 1;
                self.pulse = if self.pulse_remaining > 0 {
                    self.pulse_height
                } else {
                    self.pulse_height - 1.0
                };
                self.pulse
            } else {
                self.pulse *= pulse_decay;
                self.pulse
            };
            self.pulse_lp += (pulse - self.pulse_lp) * 0.75;

            let mut shell = 0.0;
            for (index, resonator) in self.resonators.iter_mut().enumerate() {
                let excitation = if index == 0 {
                    (pulse - self.pulse_lp) + 0.006 * pulse
                } else {
                    0.026 * pulse
                };
                let (_, band) = resonator.process(excitation);
                shell += gain[index] * (band + excitation * exciter_leak);
            }
            let shell = soft_clip(shell);

            let hiss = (2.0 * self.rng.unit() - 1.0).max(0.0);
            self.noise_envelope *= noise_decay;
            let snappy = mixes.next();
            let hiss = hiss * self.noise_envelope * snappy * 2.0;
            let (_, hiss) = self.noise_filter.process(hiss);
            *out = hiss + shell * (1.0 - snappy);
        }
    }
}

const HAT_RATIOS: [f32; 6] = [1.0, 1.304, 1.466, 1.787, 1.932, 2.536];

/// One hi-hat hit. It's plain data, so a track's state can hold one ahead of time.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Hat {
    rate: f32,
    rng: Pcg32,
    envelope: f32,
    fresh: bool,
    noise_clock: f32,
    noise_sample: f32,
    phases: [u32; 6],
    colour: Svf,
    high_pass: Svf,
    output: [f32; BLOCK],
    at: usize,
}

impl SynthEngine for Hat {
    const NOISE: bool = true;

    fn new(rate: u32) -> Self {
        Self {
            rate: rate as f32,
            rng: Pcg32::new(0, 0),
            envelope: 0.0,
            fresh: true,
            noise_clock: 0.0,
            noise_sample: 0.0,
            phases: [0; 6],
            colour: Svf::default(),
            high_pass: Svf::default(),
            output: [0.0; BLOCK],
            at: BLOCK,
        }
    }

    /// Choose this hit's noise.
    fn seed_noise(&mut self, seed: u32) {
        self.rng = Pcg32::new(u64::from(seed), 2);
    }

    /// The next frame, at a frequency as a fraction of the sample rate.
    #[inline]
    fn next(&mut self, frequency: f32, settings: Settings) -> f32 {
        if self.at == BLOCK {
            self.render(frequency.max(1e-5), settings);
            self.at = 0;
        }
        let sample = self.output[self.at];
        self.at += 1;
        sample
    }
}

impl Hat {
    fn render(&mut self, f0: f32, settings: Settings) {
        const NOISE: usize = voice_place(SynthVoice::Hat, "noise");
        const TONE: usize = voice_place(SynthVoice::Hat, "tone");
        const DECAY: usize = voice_place(SynthVoice::Hat, "decay");
        const ACCENT: usize = voice_place(SynthVoice::Hat, "accent");
        let noisiness = settings.at(NOISE);
        let tone = settings.at(TONE);
        let decay = settings.at(DECAY);
        let accent = settings.at(ACCENT);
        let envelope_decay = 1.0 - 0.003 * semitones(-decay * 84.0);
        if self.fresh {
            self.envelope = (1.5 + 0.5 * (1.0 - decay)) * (0.3 + 0.7 * accent);
            self.fresh = false;
        }

        // Six square waves make the metallic noise.
        let mut increments = [0_u32; 6];
        for (increment, ratio) in increments.iter_mut().zip(HAT_RATIOS) {
            *increment = ((2.0 * f0 * ratio).min(0.499) * 4_294_967_296.0) as u32;
        }
        let cutoff = (150.0 / self.rate * semitones(tone * 72.0)).clamp(0.0, 16_000.0 / self.rate);
        self.colour.set_exact(cutoff, 3.0 + 3.0 * tone);
        self.high_pass.set_exact(cutoff, 0.5);

        // Clocked noise, which isn't in the 808, adds variety.
        let noisiness = noisiness * noisiness;
        let noise_f = (f0 * (16.0 + 16.0 * (1.0 - noisiness))).clamp(0.0, 0.5);

        for out in &mut self.output {
            let mut high = 0;
            for (phase, increment) in self.phases.iter_mut().zip(increments) {
                *phase = phase.wrapping_add(increment);
                high += *phase >> 31;
            }
            let metallic = 0.33 * high as f32 - 1.0;
            let (_, coloured) = self.colour.process(metallic);

            self.noise_clock += noise_f;
            if self.noise_clock >= 1.0 {
                self.noise_clock -= 1.0;
                self.noise_sample = self.rng.unit() - 0.5;
            }
            let mixed = coloured + noisiness * (self.noise_sample - coloured);

            self.envelope *= envelope_decay;
            let swung = mixed * if mixed > 0.0 { 4.0 } else { 0.1 };
            let swung = swung / (1.0 + swung.abs());
            let (high_passed, _) = self.high_pass.process((swung + 0.1) * self.envelope);
            *out = high_passed;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::signals::peak;

    const RATE: u32 = 48_000;

    fn plain() -> Settings {
        Settings {
            harmonics: 0.5,
            timbre: 0.4,
            morph: 0.4,
            ..Settings::default()
        }
    }

    fn snare(hertz: f32, settings: Settings, frames: usize) -> Vec<f32> {
        let mut voice = Snare::new(RATE);
        (0..frames)
            .map(|_| voice.next(hertz / RATE as f32, settings))
            .collect()
    }

    fn hat(hertz: f32, settings: Settings, frames: usize) -> Vec<f32> {
        let mut voice = Hat::new(RATE);
        (0..frames)
            .map(|_| voice.next(hertz / RATE as f32, settings))
            .collect()
    }

    #[test]
    fn a_snare_hits_and_dies_away() {
        let out = snare(200.0, plain(), 48_000);
        assert!(peak(&out[..2_400]) > 0.1, "{}", peak(&out[..2_400]));
        assert!(peak(&out[38_400..]) < peak(&out[..2_400]) * 0.05);
    }

    #[test]
    fn a_hat_hits_and_dies_away() {
        let out = hat(500.0, plain(), 48_000);
        assert!(peak(&out[..2_400]) > 0.05, "{}", peak(&out[..2_400]));
        assert!(peak(&out[38_400..]) < peak(&out[..2_400]) * 0.05);
    }

    #[test]
    fn morph_is_how_long_each_rings() {
        let tail = |run: fn(f32, Settings, usize) -> Vec<f32>, hertz: f32, morph: f32| {
            let settings = Settings { morph, ..plain() };
            peak(&run(hertz, settings, 24_000)[9_600..])
        };
        assert!(tail(snare, 200.0, 0.8) > tail(snare, 200.0, 0.1) * 2.0);
        assert!(tail(hat, 500.0, 0.8) > tail(hat, 500.0, 0.1) * 2.0);
    }

    #[test]
    fn snappy_mixes_noise_into_a_snare() {
        // With none it's only the shell, and the same whatever the noise.
        let hit = |harmonics: f32, seed: u32| {
            let mut voice = Snare::new(RATE);
            voice.seed_noise(seed);
            let settings = Settings {
                harmonics,
                ..plain()
            };
            (0..4_800)
                .map(|_| voice.next(200.0 / RATE as f32, settings))
                .collect::<Vec<f32>>()
        };
        assert_eq!(hit(0.0, 1), hit(0.0, 2));
        assert_ne!(hit(0.8, 1), hit(0.8, 2));
        assert_eq!(hit(0.8, 1), hit(0.8, 1), "repeatable");
    }

    #[test]
    fn tone_changes_a_hat() {
        let dark = Settings {
            timbre: 0.1,
            ..plain()
        };
        let bright = Settings {
            timbre: 0.9,
            ..plain()
        };
        assert_ne!(hat(500.0, dark, 4_800), hat(500.0, bright, 4_800));
    }

    #[test]
    fn every_setting_at_any_note_stays_finite_and_in_range() {
        for hertz in [20.0, 100.0, 400.0, 2_000.0, 12_000.0, 30_000.0] {
            for harmonics in [0.0, 0.5, 1.0] {
                for timbre in [0.0, 0.5, 0.7, 1.0] {
                    for morph in [0.0, 0.5, 1.0] {
                        let settings = Settings {
                            harmonics,
                            timbre,
                            morph,
                            ..Settings::default()
                        };
                        for run in [snare, hat] {
                            for sample in run(hertz, settings, 4_800) {
                                assert!(
                                    sample.is_finite() && sample.abs() < 3.0,
                                    "{sample} at {hertz} {settings:?}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}
