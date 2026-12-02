//! The `FET` compressor, after the UREI 1176LN, fitted to Arturia's Comp FET-76 with
//! `tools/compare` (#338). Only Comp FET-76's outputs were measured, with its `SC Time Warp` at the
//! 0.5 it loads at, where the side-chain is neither ahead nor behind: at 0 it turns down before a
//! step arrives, a look-ahead, and over 0.5 it lets the step through first.
//!
//! **A fixed threshold.** The 1176 has none to turn: its input knob drives the sound into a fixed
//! one, and its output knob brings it back. Comp FET-76's curves are the same at every input, to
//! 0.01 dB, once read against the level inside it, so `Threshold` here is where that fixed one
//! falls on what comes in, and what comes out is brought back by as much, unity under it.
//!
//! **Hard and steep.** Every ratio's knee is 1 to 2 dB wide, and each is steeper than its button
//! says once over: `4:1` turns down 0.80 dB a dB at first, nearer 6:1, bending to 0.9 by 30 dB
//! over, and `20:1` 0.99. `All`, the four buttons pressed together, starts 1.5 dB lower than `4:1`
//! and is as steep as `20:1`. Each is fitted to Comp FET-76's curve to within 0.03 dB RMS.
//!
//! **A peak detector,** full-wave, so the gain ripples at twice a bass note's pitch and puts odd
//! harmonics on it as it turns down, as Comp FET-76 does: its 3rd at 100 Hz is about 20 dB over
//! its 3rd at 1 kHz.
//!
//! **Times.** The attack's seven places are the knob's numbers from 7, the fastest, each a time
//! constant set so it goes 63% of the way when Comp FET-76 does, 0.9 to 7 ms; Comp FET-76's slow
//! places then creep on for tens of ms, which a one-pole doesn't.
//! The release is the timing capacitor with a second hung on it, as `analog` has it: each place's
//! own time with one coupling for all, fitted to Comp FET-76's releases after half a second's hold,
//! so a short peak lets go sooner than a long one.
//!
//! **Its output clips** at +4.7 dBFS on its negative half only, flat, as Comp FET-76's output
//! amplifier does, with its 2nd harmonic as loud as its 3rd: it's reached only by a sound that
//! comes out that hot.
//!
//! **Left out:** the short-peak release's rebound: after a 50 ms burst Comp FET-76 lets go of 7 of
//! its 10 dB within 10 ms, then turns down again to 5.6 dB over 100 ms before letting go, which a
//! pair of capacitors can't do; here it lets go of a short peak in about 300 ms against 450 for a
//! long hold.

use vt_model::insert::{Compressor as Settings, threshold_db};

use super::analog::{Caps, Curve, FLOOR, GlidingCurve, Steps, Times};
use crate::dsp::blocks::sides::same_bits_by_fields;
use crate::dsp::blocks::smoother::Smoothed;

/// Each ratio button's curve, `4:1`, `8:1`, `12:1`, `20:1` and all of them, fitted to Comp
/// FET-76's at three inputs, in dB over the threshold inside it, as a sine settles. The detector
/// hears each a little later, by [`RIPPLE_DB`], as its capacitor lets go between a wave's peaks.
const CURVES: [Curve; 5] = [
    curve(0.8003, 0.001774, 1.0431, 1.5514, 0.0, 30.0),
    curve(0.8619, 0.001028, 1.9150, 1.1659, 0.9124, 30.0),
    curve(0.9604, 0.000244, 3.8564, 1.0295, 0.0, 30.0),
    curve(0.9855, 0.0000448, 5.5069, 2.1555, 0.0, 30.0),
    curve(0.9823, 0.0000195, -0.4987, 1.1262, 0.1087, 1.1493),
];
const RIPPLE_DB: f32 = 0.2;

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

/// The attack's time constant at each place, in ms, from 7 on the knob, the fastest, each set so
/// it turns down 63% of the way when Comp FET-76 does there.
const ATTACKS_MS: [f32; 7] = [0.4, 0.7, 0.9, 1.1, 2.15, 2.8, 3.9];
/// The release's own time at each place, in ms, from 7, and how fast it lets go into the second
/// capacitor and that fills, fitted together to Comp FET-76's releases after half a second's
/// burst and 50 ms one at each.
const RELEASES_MS: [f32; 7] = [56.3, 119.1, 200.1, 389.1, 470.2, 617.8, 925.6];
const INTO_SECOND_MS: f32 = 709.7;
const SECOND_FILLS_MS: f32 = 275.7;
/// Where its output amplifier clips its negative half, and how softly it bends there.
const CLIPS_AT: f32 = 1.72;
const CLIP_BEND: f32 = 0.05;

/// The settings it reads, which its times are worked out again for when they change.
fn key(settings: Settings) -> [u8; 4] {
    [
        settings.threshold,
        settings.fet_ratio,
        settings.fet_attack,
        settings.fet_release,
    ]
}

fn curve_of(settings: Settings) -> Curve {
    CURVES[usize::from(settings.fet_ratio).min(CURVES.len() - 1)]
}

/// The curve the detector follows: a sine's settled curve, moved by its ripple.
fn heard_curve(settings: Settings) -> Curve {
    let curve = curve_of(settings);
    Curve {
        slope: curve.slope * SAG,
        bend: curve.bend * SAG,
        centre: curve.centre + RIPPLE_DB,
        ..curve
    }
}

/// How much more the detector asks for than a sine settles on, as its capacitor sags between the
/// wave's peaks by a share of what it holds.
const SAG: f32 = 1.03;

/// How far a steady sine at `level` dB is turned down once it's settled.
pub(crate) fn settled(level: f32, settings: Settings) -> f32 {
    curve_of(settings).reduction(level - threshold_db(f32::from(settings.threshold)))
}

/// Its output amplifier's clip, on the negative half alone.
#[inline]
fn clipped(sample: f32) -> f32 {
    let knee = CLIPS_AT - CLIP_BEND;
    if sample >= -knee {
        sample
    } else {
        -knee - CLIP_BEND * ((-sample - knee) / CLIP_BEND).tanh()
    }
}

/// The capacitors and where its curve sits.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Fet {
    caps: Caps,
    threshold: Smoothed,
    curve: GlidingCurve,
    steps: Option<([u8; 4], Steps)>,
}

same_bits_by_fields!(Fet {
    caps,
    threshold,
    curve,
    steps,
});

impl Fet {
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
        let at = |times: &[f32; 7], place: u8| times[usize::from(place).min(times.len() - 1)];
        let steps = Steps::of(
            Times {
                attack: at(&ATTACKS_MS, settings.fet_attack),
                release: at(&RELEASES_MS, settings.fet_release),
                into_second: INTO_SECOND_MS,
                second_fills: SECOND_FILLS_MS,
                smoothing: 0.0,
                smooths_rising_only: false,
            },
            rate,
        );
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
        let peak = key[0].abs().max(key[1].abs()).max(FLOOR);
        let asked = self.curve.next(20.0 * peak.log10() - threshold, smoothing);
        let gain = 10_f32.powf(-self.caps.next(asked, steps) / 20.0);
        input.map(|sample| clipped(sample * gain))
    }
}

#[cfg(test)]
mod tests {
    use vt_model::insert::CompressorType;

    use super::*;

    #[test]
    fn each_ratio_is_comp_fet_76s_curve() {
        // Comp FET-76 at its input -24 dB, how far a 1 kHz sine is turned down, by how far over its
        // fixed threshold it is inside, in dB (`fet_static`): 4:1 and 20:1.
        let measured = [
            (
                0,
                [
                    (2.0, 0.84),
                    (6.0, 4.00),
                    (10.0, 7.30),
                    (20.0, 15.78),
                    (30.0, 24.70),
                ],
            ),
            (
                3,
                [
                    (6.0, 0.52),
                    (8.0, 2.46),
                    (12.0, 6.40),
                    (20.0, 14.29),
                    (30.0, 24.17),
                ],
            ),
        ];
        for (ratio, points) in measured {
            let settings = Settings {
                kind: CompressorType::Fet,
                threshold: 0x80,
                fet_ratio: ratio,
                ..Settings::DEFAULT
            };
            for (over, down) in points {
                let ours = settled(threshold_db(128.0) + over, settings);
                assert!((ours - down).abs() < 0.15, "{ratio} {over}: {ours} {down}");
            }
        }
    }

    #[test]
    fn its_clip_is_flat_on_the_negative_half_alone() {
        assert_eq!(clipped(3.0), 3.0);
        assert_eq!(clipped(-1.0), -1.0);
        assert!((clipped(-10.0) + CLIPS_AT).abs() < 1e-3);
    }
}
