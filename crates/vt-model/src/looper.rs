//! The Looper machine's loop: how long it is and the layers it's made of, each a file in the
//! project's `samples/`, after the Octatrack's pickup machines and the OP-1's tape (#289).
//!
//! - **Layers.** The first pass records the loop; every overdub pass after it is a layer of its
//!   own, so `u` takes them back one at a time, last first. Up to [`MOST_LAYERS`] are kept; past
//!   that the two oldest are merged into one, rendered as they sounded.
//! - **A layer** covers a stretch of the loop from where it was punched in to where it was let go,
//!   at most once round. Its file has [`LOOP_FADE`] frames more past its end, what came in next,
//!   its tail.
//! - **Declicks.** The engine makes the joins, so it declicks them: a layer punched in rises over
//!   [`LOOP_FADE`] frames, and its tail falls over as many past its end, so at the loop's end a
//!   take crossfades into its own start. A layer that carries on from the one before it across the
//!   loop's end is that layer's continuation, so the one before's tail isn't heard and it doesn't
//!   rise.
//!
//! The engine plays a loop with [`cycle_frame`], and the app renders the same sums with it to
//! merge layers and to keep a loop as a bank entry, so all three agree frame for frame.

use serde::{Deserialize, Serialize};

use crate::bank::Source;
use crate::samples::Frames;

/// How many frames a join of the loop's is declicked over: a layer's rise and its tail's fall,
/// about 1.3 ms at 48 kHz, as the engine's other cuts are.
pub const LOOP_FADE: u64 = 64;

/// The most layers a loop keeps. Past it, the two oldest are merged.
pub const MOST_LAYERS: usize = 8;

/// The most steps a loop's `Length` can be: 64 bars.
pub const MOST_LOOP_STEPS: u16 = 1024;

/// The files a song's loops play, each layer's.
pub fn loop_sources(song: &crate::song::Song) -> impl Iterator<Item = &Source> {
    song.tracks
        .iter()
        .filter_map(|track| track.looped.as_ref())
        .flat_map(|looped| looped.layers.iter().map(|layer| &layer.source))
}

/// The files a song's loops play, to change where they are.
pub fn loop_sources_mut(song: &mut crate::song::Song) -> impl Iterator<Item = &mut Source> {
    song.tracks
        .iter_mut()
        .filter_map(|track| track.looped.as_mut())
        .flat_map(|looped| looped.layers.iter_mut().map(|layer| &mut layer.source))
}

/// What a Looper is told to do, by a step's `LPR` or by hand: its value's meaning.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoopAction {
    /// Let go of what it records and fall silent: `00`.
    Stop,
    /// Record a new loop: `01`. With a `Length` it lasts that many steps from where it starts;
    /// `Free`, it lasts until the next press, rounded to whole steps.
    Record,
    /// Record each pass round the loop as a layer on top of what's there: `02`.
    Overdub,
    /// Play the loop from its top, or let go of an overdub and play on: `03`.
    Play,
}

impl LoopAction {
    /// Every action, by its value.
    pub const ALL: [Self; 4] = [Self::Stop, Self::Record, Self::Overdub, Self::Play];

    /// The action a value names, if it names one.
    pub fn of_value(value: u8) -> Option<Self> {
        Self::ALL.get(usize::from(value)).copied()
    }

    /// Its name, for the status line and lists.
    pub fn name(self) -> &'static str {
        match self {
            Self::Stop => "stop",
            Self::Record => "record",
            Self::Overdub => "overdub",
            Self::Play => "play",
        }
    }
}

/// A looper's loop, kept in the song.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Loop {
    /// The rate it was recorded at, which its frames and its layers' shapes count at. Played at
    /// another, they're counted again at that rate, so it keeps its length in time and its steps
    /// (#1179).
    pub rate: u32,
    /// How long it is, in frames at its rate.
    pub frames: u64,
    /// The song's steps it lasted as it was recorded.
    pub steps: u32,
    /// Its layers, oldest first: the first pass, then each overdub.
    pub layers: Vec<Layer>,
}

impl Loop {
    /// How its frames are counted at a rate it plays at.
    pub fn recount(&self, rate: u32) -> Recount {
        Recount {
            from: self.rate,
            to: rate,
        }
    }
}

/// Frames counted at one rate counted again at another, to the nearest, as the pool converts a
/// file at another rate than the program's: how a loop recorded at one rate plays at another,
/// its layers' files converted by the pool and their shapes by this.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Recount {
    pub from: u32,
    pub to: u32,
}

impl Recount {
    /// Counted at the rate it was.
    pub const SAME: Self = Self { from: 1, to: 1 };

    /// Whether it changes nothing.
    #[inline]
    pub fn same(self) -> bool {
        self.from == self.to || self.from == 0 || self.to == 0
    }

    /// A frame counted again, to the nearest.
    #[inline]
    pub fn frame(self, frame: u64) -> u64 {
        if self.same() {
            return frame;
        }
        let (from, to) = (u64::from(self.from), u64::from(self.to));
        match frame.checked_mul(to) {
            Some(scaled) => (scaled + from / 2) / from,
            None => crate::samples::Rates {
                file: self.from,
                loaded: self.to,
            }
            .loaded_frame(frame),
        }
    }

    /// A layer's shape counted again: its start and end each to the nearest, so layers that meet
    /// still meet and one that ends at the loop's end still does.
    #[inline]
    pub fn shape(self, shape: LayerShape) -> LayerShape {
        if self.same() {
            return shape;
        }
        let start = self.frame(shape.start);
        let end = self.frame(shape.start + shape.frames);
        LayerShape {
            start,
            frames: end - start,
            joined: shape.joined,
        }
    }

    /// The same counted back the other way.
    pub fn back(self) -> Self {
        Self {
            from: self.to,
            to: self.from,
        }
    }

    /// How many frames a layer's tail, [`LOOP_FADE`] frames of its file, falls over counted
    /// again: at a lower rate its converted file has fewer, so it falls over a frame less than
    /// those, as rounding its end may take one, and never reads past its file's end into a cut.
    #[inline]
    pub fn tail(self) -> u64 {
        if self.same() || self.to >= self.from {
            return LOOP_FADE;
        }
        (LOOP_FADE * u64::from(self.to) / u64::from(self.from))
            .saturating_sub(1)
            .max(1)
    }
}

/// One pass of a loop: its file, and where in the loop it plays.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Layer {
    pub source: Source,
    pub shape: LayerShape,
}

/// Where a layer plays in its loop, which its file's frames fill from their first.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayerShape {
    /// The place in the loop its first frame plays at.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub start: u64,
    /// How many of the loop's frames it covers from there. The file's frames past them are its
    /// tail.
    pub frames: u64,
    /// Whether it carries on from the layer before across the loop's end, so it doesn't rise and
    /// the one before's tail isn't heard.
    #[serde(default, skip_serializing_if = "is_off")]
    pub joined: bool,
}

fn is_zero(value: &u64) -> bool {
    *value == 0
}

fn is_off(value: &bool) -> bool {
    !*value
}

/// How much of a layer is heard `at` frames into its rise: a quarter of a sine, the power
/// complement of [`fall`].
#[inline]
pub fn rise(at: u64) -> f32 {
    let into = (at as f32 + 0.5) / LOOP_FADE as f32;
    (std::f32::consts::FRAC_PI_2 * into.min(1.0)).sin()
}

/// How much of a layer's tail is heard `at` frames past its end: a quarter of a cosine.
#[inline]
pub fn fall(at: u64) -> f32 {
    fall_over(at, LOOP_FADE)
}

/// How much of a tail falling over so many frames is heard `at` frames past its end.
#[inline]
pub fn fall_over(at: u64, frames: u64) -> f32 {
    let into = (at as f32 + 0.5) / frames.max(1) as f32;
    (std::f32::consts::FRAC_PI_2 * into.min(1.0)).cos()
}

/// What a layer gives at a place in a loop so many frames long, from its frames, with its tail
/// falling over so many frames, none if it isn't heard: its own frame there, risen into if it was
/// punched in, and its tail falling away past its end, round the loop's end if that's where it
/// ends.
#[inline]
pub fn layer_frame(
    shape: LayerShape,
    data: Frames<'_>,
    length: u64,
    at: u64,
    tail: u64,
) -> [f32; 2] {
    let mut out = [0.0_f32; 2];
    if at >= shape.start && at < shape.start + shape.frames {
        let into = at - shape.start;
        if let Some((frame, _)) = data.pair(into as usize) {
            let gain = if !shape.joined && into < LOOP_FADE {
                rise(into)
            } else {
                1.0
            };
            out[0] += frame[0] * gain;
            out[1] += frame[1] * gain;
        }
    }
    if tail > 0 && length > 0 {
        let end = (shape.start + shape.frames) % length;
        let past = (at + length - end) % length;
        if past < tail
            && let Some((frame, _)) = data.pair((shape.frames + past) as usize)
        {
            let gain = fall_over(past, tail);
            out[0] += frame[0] * gain;
            out[1] += frame[1] * gain;
        }
    }
    out
}

/// The sum of some layers at a place in a loop so many frames long, oldest first, each with its
/// frames and the frames its tail falls over: a layer's tail is heard unless the next carries on
/// from it, and `heard` says which are summed, so a pass still being written can hide the tail
/// before it without being heard itself.
#[inline]
pub fn cycle_frame<'a>(
    layers: impl Iterator<Item = (LayerShape, Option<Frames<'a>>, bool, u64)>,
    length: u64,
    at: u64,
) -> [f32; 2] {
    let mut out = [0.0_f32; 2];
    let mut before: Option<(LayerShape, Option<Frames<'a>>, bool, u64)> = None;
    for layer in layers {
        if let Some((shape, Some(data), true, tail)) = before {
            let tail = if layer.0.joined { 0 } else { tail };
            let frame = layer_frame(shape, data, length, at, tail);
            out[0] += frame[0];
            out[1] += frame[1];
        }
        before = Some(layer);
    }
    if let Some((shape, Some(data), true, tail)) = before {
        let frame = layer_frame(shape, data, length, at, tail);
        out[0] += frame[0];
        out[1] += frame[1];
    }
    out
}

/// Every frame of a loop once round, from its first place, of the layers `from..to` among them,
/// each with its frames, a layer's tail heard, falling over `tail` frames, unless the layer after
/// it, merged or not, carries on from it. It's what the engine plays of them, so merging the two
/// oldest, or keeping the whole loop, sounds as it did.
pub fn render_cycle(
    layers: &[(LayerShape, Frames<'_>)],
    keep: std::ops::Range<usize>,
    length: u64,
    tail: u64,
) -> Vec<[f32; 2]> {
    (0..length)
        .map(|at| {
            let mut out = [0.0_f32; 2];
            for place in keep.clone() {
                let Some((shape, data)) = layers.get(place) else {
                    continue;
                };
                let heard = layers.get(place + 1).is_none_or(|(after, _)| !after.joined);
                let tail = if heard { tail } else { 0 };
                let frame = layer_frame(*shape, *data, length, at, tail);
                out[0] += frame[0];
                out[1] += frame[1];
            }
            out
        })
        .collect()
}

/// The shape a layer rendered from others once round the loop has: the whole loop from its start,
/// with no rise and no tail, as both are in what it rendered.
pub fn whole(length: u64) -> LayerShape {
    LayerShape {
        start: 0,
        frames: length,
        joined: true,
    }
}

/// A loop's `Length` as the Sound page shows it: `Free`, whole bars as `1bar`, and anything else
/// in steps, as `Reset` names them.
pub fn length_name(length: Option<u16>) -> String {
    match length {
        None => "Free".to_owned(),
        Some(steps) => crate::song::reset_name(Some(steps)),
    }
}

/// A loop's `Length` from what's typed: `free` or `off`, or steps and bars as `Reset` takes them.
/// The outer `None` is for text that isn't one.
pub fn length_named(text: &str) -> Option<Option<u16>> {
    let trimmed = text.trim().to_ascii_lowercase();
    if trimmed == "free" {
        return Some(None);
    }
    crate::song::reset_named(&trimmed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn constant(value: f32, frames: usize) -> Vec<[f32; 2]> {
        vec![[value, -value]; frames]
    }

    #[test]
    fn a_take_crossfades_into_its_own_start_at_the_loop_s_end() {
        let length = 1000;
        // A take of 1, its tail of 1 too, as a held note going on past the loop's end would be.
        let frames = constant(1.0, (length + LOOP_FADE) as usize);
        let shape = LayerShape {
            start: 0,
            frames: length,
            joined: false,
        };
        let data = Frames::Loaded(&frames);
        let heard: Vec<f32> = (0..length)
            .map(|at| layer_frame(shape, data, length, at, LOOP_FADE)[0])
            .collect();
        // Away from the join it's the take; across it, rise and fall keep the power.
        assert!(
            heard[100..]
                .iter()
                .all(|&sample| (sample - 1.0).abs() < 1e-6)
        );
        for (at, sample) in heard[..LOOP_FADE as usize].iter().enumerate() {
            let power = rise(at as u64).powi(2) + fall(at as u64).powi(2);
            assert!((power - 1.0).abs() < 1e-5);
            assert!(*sample >= 1.0 - 1e-6 && *sample <= std::f32::consts::SQRT_2 + 1e-6);
        }
    }

    #[test]
    fn a_layer_carried_on_hides_the_tail_before_it() {
        let length = 400;
        let first = constant(0.5, (length + LOOP_FADE) as usize);
        // The second has no tail, so what's heard at the loop's start is only its own.
        let second = constant(0.25, length as usize);
        let a = LayerShape {
            start: 100,
            frames: 300,
            joined: false,
        };
        let b = LayerShape {
            start: 0,
            frames: 400,
            joined: true,
        };
        let layers = [
            (a, Some(Frames::Loaded(&first)), true, LOOP_FADE),
            (b, Some(Frames::Loaded(&second)), true, LOOP_FADE),
        ];
        // At the loop's start, a's tail is hidden and b doesn't rise.
        let at_start = cycle_frame(layers.iter().copied(), length, 0);
        assert_eq!(at_start, [0.25, -0.25]);
        // A pass not heard still hides the tail before it.
        let hidden = [
            layers[0],
            (b, Some(Frames::Loaded(&second)), false, LOOP_FADE),
        ];
        assert_eq!(cycle_frame(hidden.iter().copied(), length, 0), [0.0, 0.0]);
        // Alone, a's tail falls away past its end, round the loop's end.
        let alone = cycle_frame(layers[..1].iter().copied(), length, 0);
        assert!((alone[0] - 0.5 * fall(0)).abs() < 1e-6);
        // Rendered, merging both gives what they gave.
        let rendered = render_cycle(
            &[(a, Frames::Loaded(&first)), (b, Frames::Loaded(&second))],
            0..2,
            length,
            LOOP_FADE,
        );
        for (at, frame) in rendered.iter().enumerate() {
            assert_eq!(
                *frame,
                cycle_frame(layers.iter().copied(), length, at as u64)
            );
        }
    }

    #[test]
    fn a_loop_counted_at_another_rate_keeps_its_time_and_its_layers_meet() {
        // Two bars at 120 BPM, recorded at 48 kHz, its second layer over the second bar.
        let recount = Recount {
            from: 48_000,
            to: 44_100,
        };
        assert_eq!(recount.frame(192_000), 176_400, "four seconds either way");
        let first = recount.shape(whole(192_000));
        let second = recount.shape(LayerShape {
            start: 96_001,
            frames: 95_999,
            joined: false,
        });
        assert_eq!(first, whole(176_400));
        assert_eq!(
            second.start + second.frames,
            176_400,
            "it still ends at the end"
        );
        assert_eq!(second.start, 88_201);
        // Fewer frames of tail at the lower rate, and as many at the same or a higher one.
        assert!(recount.tail() < LOOP_FADE * 44_100 / 48_000);
        assert_eq!(recount.back().tail(), LOOP_FADE);
        assert_eq!(Recount::SAME.tail(), LOOP_FADE);
        assert_eq!(Recount::SAME.frame(12_345), 12_345);
    }

    #[test]
    fn lengths_are_named_and_typed_as_reset_has_them() {
        assert_eq!(length_name(None), "Free");
        assert_eq!(length_name(Some(32)), "2bar");
        assert_eq!(length_name(Some(5)), "5-step");
        assert_eq!(length_named("free"), Some(None));
        assert_eq!(length_named("off"), Some(None));
        assert_eq!(length_named("2bar"), Some(Some(32)));
        assert_eq!(length_named("0x10"), Some(Some(16)));
        assert_eq!(length_named("soon"), None);
    }
}
