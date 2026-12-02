//! The `VCA` compressor, after the dbx 165A, fitted to Arturia's Comp VCA-65 with `tools/compare`
//! (#338). Only Comp VCA-65's outputs were measured.
//!
//! **An RMS detector.** The 165A hears the power of what comes in, not its peaks: a square wave at a
//! sine's RMS is turned down within 0.6 dB of the sine, where a peak detector would differ by
//! 3 dB. Its averaging is quick, so a bass note's power ripples, and the gain with it: that
//! ripple, the 3rd harmonic of a 50 Hz tone at -23 to -27 dB while it turns down, and a 2nd from
//! the detector's small offset, -48 dB just over the threshold falling to -71, is all the colour
//! Comp VCA-65 has. Under its threshold it adds nothing, under -150 dB.
//!
//! **Over easy.** Its knee is a quadratic 31.2 dB wide, centred 2.1 dB over the threshold on a
//! sine's peak, the same at every setting of the ratio, which sets only the slope it bends into:
//! measured from 10 dB under the threshold to 40 over, at -40, -20 and 0 dB thresholds, the
//! curve is that knee times `1 - 1/ratio` to within 0.03 dB RMS.
//!
//! **Rates.** The 165A's attack and release are rates, as its panel has them: the reduction moves
//! toward what the curve asks by at most so many dB a millisecond turning down and so many a
//! second letting go, so a release is a straight line in dB. Comp VCA-65's release knob runs from
//! about 2000 dB/s to 18 dB/s, and its attack from about 64 dB/ms to 0.9; the RMS averaging slows
//! with the attack, from 0.76 ms at its fastest to about 4 ms, as fitted to its bursts.
//!
//! **Left out:** its automatic attack and release, and its PeakStop limiter.

use vt_model::insert::{
    Compressor as Settings, ratio, threshold_db, vca_attack_db_per_ms, vca_release_db_per_s,
};

use super::analog::FLOOR;
use crate::dsp::blocks::coefficient::of_time;
use crate::dsp::blocks::sides::same_bits_by_fields;
use crate::dsp::blocks::smoother::Smoothed;

/// The over-easy knee: its width and where its middle is over the threshold, on a sine's peak.
const KNEE_DB: f32 = 31.165;
const CENTRE_DB: f32 = 2.117;
/// A sine's peak over its RMS, in dB, so the curve reads on the peak scale every type uses.
const PEAK_OVER_RMS_DB: f32 = 3.0103;
/// The RMS averaging's time at the fastest attack, and how it grows as the attack slows, up to
/// [`SLOWEST_AVERAGING_MS`], fitted to Comp VCA-65's bursts at six places on its attack knob.
const FASTEST_AVERAGING_MS: f32 = 0.757;
const FASTEST_FITTED_ATTACK: f32 = 63.6;
const AVERAGING_POWER: f32 = 0.75;
const SLOWEST_AVERAGING_MS: f32 = 4.0;
/// A second, short averaging after the first, as the ripple at 1 kHz falls away faster than one
/// stage's would: Comp VCA-65's 3rd harmonic is 25 dB lower at 1 kHz than at 100 Hz.
const SECOND_AVERAGING_MS: f32 = 0.3;
/// The detector's offset, about -66 dBFS, which tilts its ripple to the wave's own pitch and so
/// puts a 2nd harmonic on the bass that's loudest just over the threshold, as Comp VCA-65's is:
/// -49 dB at 50 Hz 0 dB over a -30 dB threshold and -61 dB 20 dB over. Its own power is taken back
/// out, so silence is still heard as silence.
const OFFSET: f32 = 0.0005;

/// How long the RMS averages over, in ms, for an attack of so many dB a millisecond.
fn averaging_ms(attack: f32) -> f32 {
    (FASTEST_AVERAGING_MS * (FASTEST_FITTED_ATTACK / attack).powf(AVERAGING_POWER))
        .min(SLOWEST_AVERAGING_MS)
}

/// The over-easy knee: how far over the curve is, before the ratio's slope.
#[inline]
fn over_easy(over: f32) -> f32 {
    let into = over - CENTRE_DB + KNEE_DB / 2.0;
    if into <= 0.0 {
        0.0
    } else if into < KNEE_DB {
        into * into / (2.0 * KNEE_DB)
    } else {
        over - CENTRE_DB
    }
}

/// The share of each dB over that the ratio turns down, `1 - 1/ratio`.
fn slope(settings: Settings) -> f32 {
    1.0 - 1.0 / ratio(f32::from(settings.ratio))
}

/// The settings it reads, which its rates are worked out again for when they change.
fn key(settings: Settings) -> [u8; 4] {
    [
        settings.threshold,
        settings.ratio,
        settings.vca_attack,
        settings.vca_release,
    ]
}

/// How far a steady sine at `level` dB is turned down once it's settled.
pub(crate) fn settled(level: f32, settings: Settings) -> f32 {
    slope(settings) * over_easy(level - threshold_db(f32::from(settings.threshold)))
}

/// What it moves each frame for its settings.
#[derive(Debug, Clone, Copy, Default)]
struct Steps {
    up: f32,
    down: f32,
    averaging: f32,
    second: f32,
}

same_bits_by_fields!(Steps {
    up,
    down,
    averaging,
    second,
});

/// The detector's power, after each averaging, and how far it's turning down.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Vca {
    power: f32,
    smoothed: f32,
    reduction: f32,
    threshold: Smoothed,
    slope: Smoothed,
    steps: Option<([u8; 4], Steps)>,
}

same_bits_by_fields!(Vca {
    power,
    smoothed,
    reduction,
    threshold,
    slope,
    steps,
});

impl Vca {
    pub(crate) fn reduction(&self) -> f32 {
        self.reduction
    }

    pub(crate) fn settle(&mut self) {
        self.steps = None;
    }

    fn follow(&mut self, settings: Settings, rate: u32) -> Steps {
        if let Some((was, steps)) = self.steps
            && was == key(settings)
        {
            return steps;
        }
        self.threshold.target = threshold_db(f32::from(settings.threshold));
        self.slope.target = slope(settings);
        if self.steps.is_none() {
            self.threshold.settle();
            self.slope.settle();
        }
        let attack = vca_attack_db_per_ms(f32::from(settings.vca_attack));
        let steps = Steps {
            up: attack * 1000.0 / rate as f32,
            down: vca_release_db_per_s(f32::from(settings.vca_release)) / rate as f32,
            averaging: of_time(averaging_ms(attack) / 1000.0, rate),
            second: of_time(SECOND_AVERAGING_MS / 1000.0, rate),
        };
        self.steps = Some((key(settings), steps));
        steps
    }

    #[inline]
    pub(crate) fn process(
        &mut self,
        input: [f32; 2],
        key: [f32; 2],
        settings: Settings,
        smoothing: f32,
        rate: u32,
    ) -> [f32; 2] {
        let steps = self.follow(settings, rate);
        let threshold = self.threshold.next(smoothing);
        let slope = self.slope.next(smoothing);
        // Both sides share one detector, hearing the louder.
        let heard = if key[0].abs() >= key[1].abs() {
            key[0]
        } else {
            key[1]
        };
        let squared = (heard + OFFSET) * (heard + OFFSET) - OFFSET * OFFSET;
        self.power += (squared - self.power) * steps.averaging;
        self.smoothed += (self.power - self.smoothed) * steps.second;
        let level = 10.0 * self.smoothed.max(FLOOR * FLOOR).log10() + PEAK_OVER_RMS_DB;
        let asked = slope * over_easy(level - threshold);
        self.reduction = if asked > self.reduction {
            asked.min(self.reduction + steps.up)
        } else {
            asked.max(self.reduction - steps.down)
        };
        let gain = 10_f32.powf(-self.reduction / 20.0);
        input.map(|sample| sample * gain)
    }
}

#[cfg(test)]
mod tests {
    use vt_model::insert::CompressorType;

    use super::*;

    const RATE: u32 = 48_000;

    #[test]
    fn the_knee_is_comp_vca_65s_at_every_ratio() {
        // Comp VCA-65 at a -40 dB threshold with Compression at 1.0, about inf:1, turning down a
        // 1 kHz sine: in dB over the threshold, and how far it's turned down (`vca_static`).
        let measured = [
            (-14.0, 0.03),
            (-10.0, 0.26),
            (-6.0, 0.93),
            (-2.0, 2.10),
            (2.0, 3.79),
            (6.0, 6.02),
            (10.0, 8.77),
            (14.0, 12.03),
            (18.0, 15.81),
            (22.0, 19.78),
        ];
        let limit = Settings {
            kind: CompressorType::Vca,
            threshold: 0x55,
            ratio: 0xFF,
            ..Settings::DEFAULT
        };
        for (over, down) in measured {
            let ours = settled(threshold_db(85.0) + over, limit) * 0.995;
            assert!((ours - down).abs() < 0.15, "{over}: {ours} against {down}");
        }
    }

    #[test]
    fn it_lets_go_at_its_rate_in_db() {
        let settings = Settings {
            kind: CompressorType::Vca,
            threshold: 0x80,
            ratio: 0xFF,
            vca_release: 0xC0,
            ..Settings::DEFAULT
        };
        let rate_db = vca_release_db_per_s(f32::from(settings.vca_release));
        let mut vca = Vca::default();
        let tone = |frame: usize| (frame as f32 * 0.13).sin();
        for frame in 0..RATE as usize / 2 {
            let x = tone(frame);
            vca.process([x; 2], [x; 2], settings, 1.0, RATE);
        }
        let held = vca.reduction();
        // A tenth of a second of silence lets go a tenth of its rate, a straight line in dB.
        for _ in 0..RATE / 10 {
            vca.process([0.0; 2], [0.0; 2], settings, 1.0, RATE);
        }
        let gone = held - vca.reduction();
        assert!(
            (gone - rate_db / 10.0).abs() < 0.5,
            "{gone} against {rate_db}"
        );
    }
}
