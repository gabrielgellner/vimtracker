//! A span printed as a note at its root plays it, for `:resample play` (#283): read by the same
//! [`Reader`] a sampler's voice reads with, once through from its start to its end, at its tune's
//! speed, reversed, faded and declicked as it plays, and at its gain and pan. It's the sound
//! before a voice's envelope, filter and slots, which a track adds, so the new entry plays the
//! old one's settings without them.

use vt_model::constants::DECLICK_FRAMES;
use vt_model::playable::Span;
use vt_model::samples::Frames;

use crate::reader::{Cut, Reader};

/// A span of a sound printed once through, as a one-shot note at its root reads it.
pub fn print_span(frames: &[[f32; 2]], span: Span) -> Vec<[f32; 2]> {
    let data = Frames::Loaded(frames);
    let mut reader = Reader::new(Some(span), Cut::default());
    let speed = span.speed.max(f64::MIN_POSITIVE);
    // Its frames at its speed, and the fade out a declick takes past its end, with room to spare.
    let most = (span.end.saturating_sub(span.start) as f64 / speed) as usize
        + 4 * DECLICK_FRAMES as usize
        + 16;
    let mut out = Vec::with_capacity(most);
    while out.len() < most {
        let Some(frame) = reader.next(data) else {
            break;
        };
        out.push([
            frame[0] * span.gain * span.pan[0],
            frame[1] * span.gain * span.pan[1],
        ]);
        if !reader.advance(speed) {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ramp() -> Vec<[f32; 2]> {
        (0..1000)
            .map(|at| {
                let value = at as f32 / 1000.0;
                [value, -value]
            })
            .collect()
    }

    #[test]
    fn a_whole_span_as_it_is_prints_its_frames() {
        let frames = ramp();
        let printed = print_span(&frames, Span::whole(1000));
        assert_eq!(printed, frames);
    }

    #[test]
    fn gain_pan_and_reverse_are_printed_in() {
        let frames = ramp();
        let span = Span {
            gain: 0.5,
            pan: [1.0, 0.0],
            reverse: true,
            ..Span::whole(1000)
        };
        let printed = print_span(&frames, span);
        assert_eq!(printed.len(), 1000);
        assert_eq!(printed[0], [frames[999][0] * 0.5, 0.0]);
        assert_eq!(printed[999], [frames[0][0] * 0.5, 0.0]);
    }

    #[test]
    fn an_octave_up_prints_half_as_many_frames() {
        let span = Span {
            speed: 2.0,
            ..Span::whole(1000)
        };
        let printed = print_span(&ramp(), span);
        assert_eq!(printed.len(), 500);
    }
}
