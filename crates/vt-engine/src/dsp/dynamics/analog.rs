//! What the analog compressor types, `VCA`, `FET`, `Diode` and `Tube`, share (#338): a static
//! curve fitted to their references' and a timing capacitor with a second one hung on it, so a
//! release can depend on the programme. Each type has its own detector, numbers and colour in its
//! own file; none of them allocates or locks.
//!
//! **The curve** is how far a steady level is turned down, in dB, for how far over the type's own
//! zero it is: none, then a quadratic knee `knee` dB wide around `centre`, then `slope` dB for each
//! dB over, bending by `bend` for each dB squared, as a diode's or a tube's gain cell does, plus a
//! grab of up to `grab` dB right over the knee, gone `grab_over` dB in, as a diode bridge has when
//! it starts to conduct. Every one was fitted by least squares to its reference's static curve, a
//! 1 kHz sine stepped up a dB at a time, so each is a measurement and not a circuit's equation.
//!
//! **The capacitors** hold the reduction in dB. The attack charges the first toward what the curve
//! asks while that's more; it lets go by its release and into the second all the while, and the
//! second fills from it. After a long hold the second is full and holds the first up, so it lets go
//! slowly; after a short peak it's empty and takes what the first had, so it goes quickly, as the
//! Neve's and the 1176's programme-dependent releases do (and as `Console`'s Auto is built). A
//! third, optional, smooths what the first holds, for a diode's soft attack.

use crate::dsp::blocks::coefficient::of_time;
use crate::dsp::blocks::sides::same_bits_by_fields;
use crate::dsp::blocks::smoother::Smoothed;

/// Below this, a level counts as silence, about -120 dB, so the log stays finite.
pub(crate) const FLOOR: f32 = 1e-6;

/// A static curve: how far a steady level is turned down for how far over it is, in dB.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Curve {
    pub slope: f32,
    pub bend: f32,
    pub centre: f32,
    pub knee: f32,
    pub grab: f32,
    pub grab_over: f32,
}

impl Curve {
    /// How far a level `over` dB past the type's zero is turned down, in dB.
    #[inline]
    pub(crate) fn reduction(&self, over: f32) -> f32 {
        reduction(
            over,
            [
                self.slope,
                self.bend,
                self.centre,
                self.knee,
                self.grab,
                self.grab_over,
            ],
        )
    }
}

/// How far past its knee a curve was measured, in dB. Past it, it goes on as a line at the slope
/// it had there, never falling, so a fitted bend can't turn back on a level no reference heard.
const MEASURED_DB: f32 = 45.0;

#[inline]
fn reduction(over: f32, [slope, bend, centre, knee, grab, grab_over]: [f32; 6]) -> f32 {
    let into = over - centre + knee / 2.0;
    if into <= 0.0 {
        return 0.0;
    }
    let past = if into < knee {
        into * into / (2.0 * knee)
    } else {
        over - centre
    };
    let at =
        |past: f32| slope * past + bend * past * past + grab * (1.0 - (-past / grab_over).exp());
    if past <= MEASURED_DB {
        at(past)
    } else {
        let steepness =
            slope + 2.0 * bend * MEASURED_DB + grab / grab_over * (-MEASURED_DB / grab_over).exp();
        at(MEASURED_DB) + steepness.max(0.0) * (past - MEASURED_DB)
    }
}

/// A curve gliding to where a setting puts it, each of its numbers on its own.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct GlidingCurve {
    parts: [Smoothed; 6],
}

same_bits_by_fields!(GlidingCurve { parts });

impl GlidingCurve {
    /// Head for `curve`, jumping there if `jump`.
    pub(crate) fn aim(&mut self, curve: Curve, jump: bool) {
        let numbers = [
            curve.slope,
            curve.bend,
            curve.centre,
            curve.knee,
            curve.grab,
            curve.grab_over,
        ];
        for (part, number) in self.parts.iter_mut().zip(numbers) {
            part.target = number;
            if jump {
                part.settle();
            }
        }
    }

    /// How far `over` is turned down by the curve where it's got to this frame.
    #[inline]
    pub(crate) fn next(&mut self, over: f32, smoothing: f32) -> f32 {
        let numbers = self.parts.each_mut().map(|part| part.next(smoothing));
        reduction(over, numbers)
    }
}

/// The capacitors' times, in ms; a second capacitor's of `0` means it has none, and a smoothing
/// of `0` means none.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Times {
    pub attack: f32,
    pub release: f32,
    /// How fast the first lets go into the second, and how fast the second fills.
    pub into_second: f32,
    pub second_fills: f32,
    pub smoothing: f32,
    /// Whether the smoothing only slows it turning down, following the first at once as it lets
    /// go, as a diode charging a capacitor through a resistor and emptying it through itself does.
    pub smooths_rising_only: bool,
}

/// [`Times`] as how far each moves a frame.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Steps {
    attack: f32,
    release: f32,
    into_second: f32,
    second_fills: f32,
    smoothing: f32,
    rising_only: bool,
}

same_bits_by_fields!(Steps {
    attack,
    release,
    into_second,
    second_fills,
    smoothing,
    rising_only,
});

impl Steps {
    pub(crate) fn of(times: Times, rate: u32) -> Self {
        let step = |ms: f32| {
            if ms > 0.0 {
                of_time(ms / 1000.0, rate)
            } else {
                0.0
            }
        };
        Self {
            attack: step(times.attack),
            release: step(times.release),
            into_second: step(times.into_second),
            second_fills: step(times.second_fills),
            smoothing: if times.smoothing > 0.0 {
                step(times.smoothing)
            } else {
                1.0
            },
            rising_only: times.smooths_rising_only,
        }
    }
}

/// The capacitors' voltages, the reduction in dB.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Caps {
    first: f32,
    second: f32,
    smoothed: f32,
}

same_bits_by_fields!(Caps {
    first,
    second,
    smoothed,
});

impl Caps {
    /// One frame: let go, then charge toward `asked` if it's more, and the second and the
    /// smoothing follow. It gives how far to turn down now, in dB.
    #[inline]
    pub(crate) fn next(&mut self, asked: f32, steps: Steps) -> f32 {
        let was = self.first;
        let let_go = was - was * steps.release - (was - self.second) * steps.into_second;
        self.first = if asked > let_go {
            let_go + (asked - let_go) * steps.attack
        } else {
            let_go
        };
        self.second += (self.first - self.second) * steps.second_fills;
        self.smoothed = if steps.rising_only && self.first < self.smoothed {
            self.first
        } else {
            self.smoothed + (self.first - self.smoothed) * steps.smoothing
        };
        self.smoothed
    }

    /// How far it's turning down now, in dB.
    pub(crate) fn reduction(&self) -> f32 {
        self.smoothed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_curve_is_flat_under_its_knee_and_continuous_through_it() {
        let curve = Curve {
            slope: 0.75,
            bend: 0.001,
            centre: 1.0,
            knee: 4.0,
            grab: 2.0,
            grab_over: 1.5,
        };
        assert_eq!(curve.reduction(-1.01), 0.0);
        let mut last = 0.0;
        for tenth in -100..400 {
            let now = curve.reduction(tenth as f32 / 10.0);
            assert!(now >= last && now - last < 0.3, "{tenth}: {last} to {now}");
            last = now;
        }
    }

    #[test]
    fn a_short_peak_lets_go_sooner_than_a_long_hold() {
        let times = Times {
            attack: 0.1,
            release: 300.0,
            into_second: 50.0,
            second_fills: 200.0,
            smoothing: 0.0,
            smooths_rising_only: false,
        };
        let steps = Steps::of(times, 48_000);
        let left_after = |hold: usize| {
            let mut caps = Caps::default();
            for _ in 0..hold {
                caps.next(10.0, steps);
            }
            for _ in 0..4_800 {
                caps.next(0.0, steps);
            }
            caps.reduction()
        };
        assert!(left_after(2_400) < left_after(96_000) * 0.7);
    }
}
