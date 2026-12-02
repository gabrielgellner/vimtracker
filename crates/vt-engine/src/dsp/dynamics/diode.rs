//! The `Diode` compressor, after the Neve 33609's diode-bridge gain cell, fitted to Arturia's Comp
//! DIODE-609 with `tools/compare` (#338), its limiter switched off. Only Comp DIODE-609's outputs
//! were measured.
//!
//! **A grab at the threshold.** As a diode bridge starts to conduct, it turns down 1.6 to 2.8 dB
//! within the first 3 dB over the threshold at every ratio, then follows its ratio, steepening the
//! further over it goes: `2:1` turns down 0.36 dB a dB just past the grab and 0.55 by 40 dB over,
//! and `1.1:1` stops at 3.2 dB. Each ratio's curve is fitted to Comp DIODE-609's from 30 dB under
//! the threshold to 42 over, to within 0.03 to 0.11 dB RMS.
//!
//! **A half-wave detector.** It hears the positive half of the wave, so its gain ripples at a bass
//! note's own pitch and puts even harmonics on it as it turns down, the 2nd louder than the 3rd:
//! Comp DIODE-609's 2nd at 50 Hz is -34 dB 13 dB down, and at 1 kHz -61 dB, as this has it.
//!
//! **Soft and slow.** Its attack charges through a second stage, so it starts gently, but lets go
//! straight from the first, so the gain's ripple at a note's pitch still comes through: about 5 ms
//! to 63% at its fastest, against Comp DIODE-609's 3, which its attack knob doesn't go under below
//! 10 ms, and 27 ms at its 75 ms, as Comp DIODE-609's. `Attack` is the knob's ms.
//! Its recovery switch's four times let go as one exponential each, 113, 402, 882 and 1520 ms to
//! 63%, and `A1` and `A2` are the second capacitor, letting go of a 50 ms burst in 250 and 65 ms
//! and a three-second hold in 1.1 and 2.0 s.
//!
//! **Left out:** Comp DIODE-609's limiter, its input drive, which the 33609 hasn't, and a residue
//! of its transformer's under every level, a 3rd harmonic about -85 dBFS at 50 Hz whatever the
//! level, and a 2nd at -80 dB at -3 dBFS.

use vt_model::insert::{Compressor as Settings, attack_ms, threshold_db};

use super::analog::{Caps, Curve, FLOOR, GlidingCurve, Steps, Times};
use crate::dsp::blocks::sides::same_bits_by_fields;
use crate::dsp::blocks::smoother::Smoothed;

/// Each ratio's curve, `1.1:1` to `6:1`, fitted to Comp DIODE-609's at a -30 dB threshold.
const CURVES: [Curve; 7] = [
    curve(0.05619, -0.000884, -0.4371, 0.8688, 2.3492, 2.5453),
    curve(0.09558, 0.006284, 1.5261, 6.0350, 2.1824, 0.8805),
    curve(0.23614, 0.005570, 1.0428, 4.2846, 1.6215, 0.5793),
    curve(0.35597, 0.004601, 3.2176, 9.2159, 2.0257, 0.5117),
    curve(0.59337, 0.001408, 5.3690, 15.0799, 2.7529, 0.9846),
    curve(0.61928, 0.001369, -0.1453, 1.7364, 0.2125, 0.1),
    curve(0.79436, -0.000536, 0.0007, 4.4560, 0.0, 30.0),
];
/// Where its half-wave detector, which lets go between a wave's peaks, hears each curve against
/// where a sine settles, fitted with its attacks and recoveries.
const DETECTOR_DB: f32 = -0.80;

const fn curve(slope: f32, bend: f32, centre: f32, knee: f32, grab: f32, grab_over: f32) -> Curve {
    Curve {
        slope,
        bend,
        centre,
        knee,
        grab,
        grab_over,
    }
}

/// The attack's own time constant for the knob's ms: none faster than [`FASTEST_ATTACK_MS`], then
/// growing as each was fitted to Comp DIODE-609's 63% at 20, 40 and 75 ms.
const FASTEST_ATTACK_MS: f32 = 0.33;
const ATTACK_PER_MS: f32 = 0.16;
const ATTACK_FROM_MS: f32 = 7.0;
/// The second stage the attack charges through.
const SMOOTHING_MS: f32 = 3.95;
/// The recovery switch's set times, in ms, and `A1` and `A2`, each its own time, how fast it lets
/// go into the second capacitor and how fast that fills.
const RECOVERIES_MS: [f32; 4] = [113.3, 401.6, 881.7, 1520.1];
const AUTOMATIC_MS: [[f32; 3]; 2] = [[311.4, 47.2, 124.1], [348.6, 55.7, 362.3]];

/// The settings it reads, which its times are worked out again for when they change.
fn key(settings: Settings) -> [u8; 4] {
    [
        settings.threshold,
        settings.diode_ratio,
        settings.attack,
        settings.diode_release,
    ]
}

fn curve_of(settings: Settings) -> Curve {
    CURVES[usize::from(settings.diode_ratio).min(CURVES.len() - 1)]
}

fn heard_curve(settings: Settings) -> Curve {
    let curve = curve_of(settings);
    Curve {
        centre: curve.centre + DETECTOR_DB,
        ..curve
    }
}

/// How far a steady sine at `level` dB is turned down once it's settled.
pub(crate) fn settled(level: f32, settings: Settings) -> f32 {
    curve_of(settings).reduction(level - threshold_db(f32::from(settings.threshold)))
}

/// Its capacitors' times for the knob and the switch.
fn times(settings: Settings) -> Times {
    let knob = attack_ms(f32::from(settings.attack));
    let attack = (ATTACK_PER_MS * (knob - ATTACK_FROM_MS)).max(FASTEST_ATTACK_MS);
    let [release, into_second, second_fills] = match usize::from(settings.diode_release) {
        set if set < RECOVERIES_MS.len() => [RECOVERIES_MS[set], 0.0, 0.0],
        automatic => AUTOMATIC_MS[(automatic - RECOVERIES_MS.len()).min(1)],
    };
    Times {
        attack,
        release,
        into_second,
        second_fills,
        smoothing: SMOOTHING_MS,
        smooths_rising_only: true,
    }
}

/// The capacitors and where its curve sits.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Diode {
    caps: Caps,
    threshold: Smoothed,
    curve: GlidingCurve,
    steps: Option<([u8; 4], Steps)>,
}

same_bits_by_fields!(Diode {
    caps,
    threshold,
    curve,
    steps,
});

impl Diode {
    pub(crate) fn reduction(&self) -> f32 {
        self.caps.reduction()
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
        let jump = self.steps.is_none();
        self.threshold.target = threshold_db(f32::from(settings.threshold));
        if jump {
            self.threshold.settle();
        }
        self.curve.aim(heard_curve(settings), jump);
        let steps = Steps::of(times(settings), rate);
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
        // The positive half of the louder side.
        let heard = key[0].max(key[1]).max(FLOOR);
        let asked = self.curve.next(20.0 * heard.log10() - threshold, smoothing);
        let gain = 10_f32.powf(-self.caps.next(asked, steps) / 20.0);
        input.map(|sample| sample * gain)
    }
}

#[cfg(test)]
mod tests {
    use vt_model::insert::CompressorType;

    use super::*;

    #[test]
    fn each_ratio_grabs_then_follows_comp_diode_609s_curve() {
        // Comp DIODE-609 at a -30 dB threshold, how far a 1 kHz sine is turned down, by how far
        // over the threshold it is, in dB (`statics`): 1.1:1, 2:1 and 4:1.
        let measured = [
            (0, [(3.0, 1.95), (9.0, 2.75), (18.0, 3.07), (30.0, 3.22)]),
            (3, [(3.0, 2.09), (9.0, 4.28), (18.0, 8.24), (30.0, 14.89)]),
            (5, [(3.0, 2.32), (9.0, 5.91), (18.0, 11.79), (30.0, 20.34)]),
        ];
        for (ratio, points) in measured {
            let settings = Settings {
                kind: CompressorType::Diode,
                threshold: 0x80,
                diode_ratio: ratio,
                ..Settings::DEFAULT
            };
            for (over, down) in points {
                let ours = settled(threshold_db(128.0) + over, settings);
                assert!((ours - down).abs() < 0.25, "{ratio} {over}: {ours} {down}");
            }
        }
    }

    #[test]
    fn a1_lets_go_of_a_short_burst_sooner_than_a_long_one() {
        let settings = Settings {
            kind: CompressorType::Diode,
            threshold: 0x80,
            diode_release: 4,
            ..Settings::DEFAULT
        };
        let left_after = |hold: usize| {
            let mut diode = Diode::default();
            for frame in 0..hold {
                let x = (frame as f32 * 0.13).sin() * 0.5;
                diode.process([x; 2], [x; 2], settings, 1.0, 48_000);
            }
            let held = diode.reduction();
            for _ in 0..12_000 {
                diode.process([0.0; 2], [0.0; 2], settings, 1.0, 48_000);
            }
            diode.reduction() / held
        };
        assert!(left_after(2_400) < left_after(144_000) * 0.7);
    }
}
