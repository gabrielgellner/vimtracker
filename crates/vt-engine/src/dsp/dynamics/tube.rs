//! The `Tube` compressor, after the Gates Sta-Level's variable-mu tube, fitted to Arturia's Comp
//! TUBE-STA with `tools/compare` (#338). Only Comp TUBE-STA's outputs were measured.
//!
//! **A fixed threshold.** The Sta-Level has an input and an output and no threshold: its tube
//! starts to turn down at a fixed level inside it, and Comp TUBE-STA's curve is the same at every
//! input, to 0.01 dB, once read against that level. So `Threshold` here is where it falls on what
//! comes in, and what comes out is brought back by as much, unity under it. So is everything inside:
//! its transformer saturates by how far over the threshold a sound is, as Comp TUBE-STA's does by
//! how hard its input drives it.
//!
//! **Variable mu.** A remote-cutoff tube's gain falls further the harder its grid is pushed, so the
//! ratio grows with the level: 2.5 dB within the first 3 dB over, then 0.60 dB a dB, steepening by
//! 0.005 a dB, about 4:1 10 dB over and 10:1 by 40, fitted to Comp TUBE-STA's curve at two inputs
//! to within 0.04 dB RMS.
//!
//! **Its detector** is full-wave, its attack a few tenths of a millisecond. Its recovery switch is
//! the Sta-Level's: `Single` creeps on down for about 80 ms after it grabs, as its timing capacitor
//! fills a second one, and lets go slowly; `Double` and `Triple` let go of a short peak in about
//! the time of a long one at a third of the time. The time knob is Comp TUBE-STA's, at 2, 4, 6 and
//! 8, named by how long `Single` takes to let go 63% after a long hold. Each place's times were
//! fitted to Comp TUBE-STA's after 50 ms, half a second and three seconds' bursts.
//!
//! **Colour.** Its input transformer saturates on the bass, as a transformer's core does, its flux
//! growing as the pitch falls: the lows under 37 Hz are bent over by a soft clip 4.4 times its
//! threshold's level, so a 50 Hz tone 20 dB over comes out with a 3rd harmonic near -30 dB, and a
//! kilohertz's about -50. Its output has a 2nd harmonic about -55 dB on the bass and -75 dB at
//! 1 kHz while it turns down, whatever the level, from an even curve on its output's lows.
//! Comp TUBE-STA's 50 Hz 3rd climbs faster than this, to -17 dB at 28 dB over, where this stays
//! near -30.

use vt_model::insert::{Compressor as Settings, threshold_db};

use super::analog::{Caps, Curve, FLOOR, Steps, Times};
use crate::dsp::blocks::coefficient::of_corner;
use crate::dsp::blocks::sides::same_bits_by_fields;
use crate::dsp::blocks::smoother::Smoothed;

/// Its curve, fitted to Comp TUBE-STA's in dB over its fixed threshold inside it.
const CURVE: Curve = Curve {
    slope: 0.6017,
    bend: 0.004873,
    centre: -2.5627,
    knee: 8.3739,
    grab: 2.5406,
    grab_over: 1.5528,
};
/// Each recovery's times at each place on the time knob, as Comp TUBE-STA's were fitted: the
/// attack, the release, the first letting go into the second and that filling, all in ms, then
/// where the detector hears the curve against where a sine settles, in dB.
const TIMES: [[[f32; 5]; 4]; 3] = [
    [
        [0.232, 34.26, 1.0, 36.96, -0.204],
        [0.250, 108.8, 1.0, 33.65, -0.198],
        [0.255, 290.3, 1.0, 31.49, -0.096],
        [0.267, 484.6, 1.0, 32.55, -0.325],
    ],
    [
        [0.01, 401.7, 6213.1, 4422.3, 1.462],
        [0.01, 1080.4, 6278.6, 3016.0, 1.161],
        [0.381, 1929.1, 907.3, 378.8, 0.693],
        [0.120, 3074.0, 1214.5, 545.8, 0.720],
    ],
    [
        [0.01, 393.8, 2490.1, 3769.9, -0.082],
        [0.01, 1097.8, 2407.4, 3243.7, -0.092],
        [0.01, 2712.0, 2123.0, 3279.8, -0.129],
        [0.01, 5402.4, 2173.3, 3953.7, -0.053],
    ],
];
/// What smooths the reduction after the capacitors, in ms.
const SMOOTHING_MS: f32 = 0.3;
/// The input transformer: the lows it saturates, under this corner in Hz, and where their soft
/// clip bends, times the threshold's level.
const TRANSFORMER_HZ: f32 = 36.55;
const TRANSFORMER_CLIP: f32 = 4.42;
/// The output's even curve: on its lows under this corner, how much of their square it adds, at
/// the threshold's level, and the high-pass that keeps that square's offset out.
const EVEN_HZ: f32 = 300.0;
const EVEN: f32 = 0.004;
const EVEN_OFFSET_HZ: f32 = 10.0;
/// How far it turns down before its even curve is half there, in dB: Comp TUBE-STA has none
/// under its threshold, under -130 dB, and about -55 dB on the bass at any amount over it.
const EVEN_BIAS_DB: f32 = 2.0;
/// The tube's own soft clip on everything, 86 times the threshold's level, about 39 dB over it,
/// so a kilohertz 30 dB over comes out with a 3rd harmonic near -40 dB, as Comp TUBE-STA's does.
const TUBE_CLIP: f32 = 86.0;
/// Under this, about -400 dB, a filter's state is let go to an exact zero.
const SETTLED: f32 = 1e-20;

/// The settings it reads, which its times are worked out again for when they change.
fn key(settings: Settings) -> [u8; 4] {
    [
        settings.threshold,
        settings.tube_recovery,
        settings.tube_time,
        0,
    ]
}

fn place(settings: Settings) -> [f32; 5] {
    let recovery = usize::from(settings.tube_recovery).min(TIMES.len() - 1);
    let time = usize::from(settings.tube_time).min(TIMES[0].len() - 1);
    TIMES[recovery][time]
}

/// How far a steady sine at `level` dB is turned down once it's settled.
pub(crate) fn settled(level: f32, settings: Settings) -> f32 {
    CURVE.reduction(level - threshold_db(f32::from(settings.threshold)))
}

/// What it moves each frame for its settings.
#[derive(Debug, Clone, Copy, Default)]
struct Moves {
    caps: Steps,
    transformer: f32,
    even: f32,
    even_offset: f32,
}

same_bits_by_fields!(Moves {
    caps,
    transformer,
    even,
    even_offset,
});

/// One side's colour: the transformer's lows, the output's lows, and their square's offset.
#[derive(Debug, Clone, Copy, Default)]
struct Colour {
    lows: f32,
    out_lows: f32,
    offset: f32,
}

same_bits_by_fields!(Colour {
    lows,
    out_lows,
    offset,
});

/// The capacitors, each side's colour and where its curve sits.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Tube {
    caps: Caps,
    colour: [Colour; 2],
    threshold: Smoothed,
    /// Where the detector hears the curve's middle, which each place on the switches moves.
    centre: Smoothed,
    moves: Option<([u8; 4], Moves)>,
}

same_bits_by_fields!(Tube {
    caps,
    colour,
    threshold,
    centre,
    moves,
});

impl Tube {
    pub(crate) fn reduction(&self) -> f32 {
        self.caps.reduction()
    }

    pub(crate) fn settle(&mut self) {
        self.moves = None;
    }

    fn follow(&mut self, settings: Settings, rate: u32) -> Moves {
        if let Some((was, moves)) = self.moves
            && was == key(settings)
        {
            return moves;
        }
        let jump = self.moves.is_none();
        self.threshold.target = threshold_db(f32::from(settings.threshold));
        if jump {
            self.threshold.settle();
        }
        let [attack, release, into_second, second_fills, detector] = place(settings);
        self.centre.target = CURVE.centre + detector;
        if jump {
            self.centre.settle();
        }
        let rate_f = rate as f32;
        let moves = Moves {
            caps: Steps::of(
                Times {
                    attack,
                    release,
                    into_second,
                    second_fills,
                    smoothing: SMOOTHING_MS,
                    smooths_rising_only: false,
                },
                rate,
            ),
            transformer: of_corner(TRANSFORMER_HZ, rate_f),
            even: of_corner(EVEN_HZ, rate_f),
            even_offset: of_corner(EVEN_OFFSET_HZ, rate_f),
        };
        self.moves = Some((key(settings), moves));
        moves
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
        let moves = self.follow(settings, rate);
        let threshold = self.threshold.next(smoothing);
        let peak = key[0].abs().max(key[1].abs()).max(FLOOR);
        let heard = Curve {
            centre: self.centre.next(smoothing),
            ..CURVE
        };
        let asked = heard.reduction(20.0 * peak.log10() - threshold);
        let reduction = self.caps.next(asked, moves.caps);
        let gain = 10_f32.powf(-reduction / 20.0);
        // The further toward cut-off the tube's biased, the less even its curve.
        let biased = reduction / (reduction + EVEN_BIAS_DB);
        // Inside it, the threshold is at full scale.
        let drive = 10_f32.powf(-threshold / 20.0);
        let mut out = [0.0; 2];
        for (side, colour) in self.colour.iter_mut().enumerate() {
            let inside = input[side] * drive;
            colour.lows += (inside - colour.lows) * moves.transformer;
            let bent = TRANSFORMER_CLIP * (colour.lows / TRANSFORMER_CLIP).tanh();
            let driven = inside - colour.lows + bent;
            let turned = TUBE_CLIP * (driven / TUBE_CLIP).tanh() * gain;
            colour.out_lows += (turned - colour.out_lows) * moves.even;
            let square = EVEN * biased * colour.out_lows * colour.out_lows;
            colour.offset += (square - colour.offset) * moves.even_offset;
            out[side] = (turned + square - colour.offset) / drive;
            // Let the filters go back to an exact zero once they're all but there, as a track's
            // filter does, so silence after a sound is silence.
            for state in [&mut colour.lows, &mut colour.out_lows, &mut colour.offset] {
                if state.abs() < SETTLED {
                    *state = 0.0;
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use vt_model::insert::CompressorType;

    use super::*;

    #[test]
    fn its_ratio_grows_with_the_level_as_comp_tube_stas_does() {
        // Comp TUBE-STA with its input at 24 dB, how far a 1 kHz sine is turned down by how far
        // over its fixed threshold it is (`statics`).
        let measured = [
            (-1.0, 3.00),
            (5.0, 7.47),
            (11.0, 11.55),
            (20.0, 18.62),
            (29.0, 26.37),
        ];
        let settings = Settings {
            kind: CompressorType::Tube,
            threshold: 0x80,
            ..Settings::DEFAULT
        };
        // Past its grab, it turns down more for each dB the further over it is.
        let slope = |a: f32, b: f32| {
            (settled(threshold_db(128.0) + b, settings)
                - settled(threshold_db(128.0) + a, settings))
                / (b - a)
        };
        assert!(slope(5.0, 11.0) + 0.1 < slope(20.0, 29.0));
        for (over, down) in measured {
            let ours = settled(threshold_db(128.0) + over, settings);
            assert!((ours - down).abs() < 0.2, "{over}: {ours} {down}");
        }
    }

    #[test]
    fn under_its_threshold_it_passes_the_mids_untouched() {
        let settings = Settings {
            kind: CompressorType::Tube,
            threshold: 0x80,
            ..Settings::DEFAULT
        };
        let mut tube = Tube::default();
        let mut most = 0.0_f32;
        for frame in 0..48_000 {
            let x = 0.01 * (frame as f32 * std::f32::consts::TAU * 1000.0 / 48_000.0).sin();
            let y = tube.process([x; 2], [x; 2], settings, 1.0, 48_000);
            if frame > 24_000 {
                most = most.max((y[0] - x).abs());
            }
        }
        assert!(most < 1e-4, "{most}");
    }
}
