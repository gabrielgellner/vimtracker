//! Signalsmith Stretch (MIT, by Geraint Luff and Signalsmith Audio), for stretching a sound in
//! time and shifting its pitch offline, off the audio thread: a recipe's `Stretch` and `Shift`
//! steps (#284). Its C++ headers, Stretch 1.4.0 and Linear 0.6.4, are kept in `cpp/` as they were
//! released, with their licences, and built through a small C interface of our own,
//! `cpp/wrapper.cpp`, which seeds the stretcher so a render repeats bit for bit (decision 506).
//!
//! A sound is stretched whole, as the library's `exact` does it: the input's start is sought so
//! the output starts on it, the rest processed a chunk at a time, so a render can be cancelled
//! between chunks, and the last of it flushed, so the output is exactly as long as asked.
//!
//! A shift is a stretch and a resample (decision 508): the sound stretched at its own pitch to as
//! many times as long as the shift multiplies its pitch, then played back at its own length through
//! `rubato`'s sinc resampler, so its pitch moves by exactly that and the stretcher never transposes,
//! as varispeed does it. Signalsmith's own transpose, which moves spectral peaks within each window,
//! measured a cent or two sharp and further from varispeed, and with its formant compensation,
//! which round 1 rated, it was heard flanging.

#![warn(unreachable_pub)]

use std::ffi::c_int;
use std::sync::atomic::{AtomicBool, Ordering};

/// How many of the input's frames are processed at once between checks for a cancel.
const CHUNK: usize = 16_384;

#[repr(C)]
struct Raw {
    _private: [u8; 0],
}

unsafe extern "C" {
    fn vt_stretch_new(channels: c_int, block: c_int, interval: c_int, seed: u64) -> *mut Raw;
    fn vt_stretch_free(stretch: *mut Raw);
    fn vt_stretch_output_seek_length(stretch: *const Raw, playback_rate: f32) -> c_int;
    fn vt_stretch_set_formant_factor(stretch: *mut Raw, factor: f32);
    fn vt_stretch_output_seek(stretch: *mut Raw, inputs: *const *const f32, length: c_int)
    -> c_int;
    fn vt_stretch_process(
        stretch: *mut Raw,
        inputs: *const *const f32,
        input_length: c_int,
        outputs: *const *mut f32,
        output_length: c_int,
    ) -> c_int;
    fn vt_stretch_flush(
        stretch: *mut Raw,
        outputs: *const *mut f32,
        length: c_int,
        playback_rate: f32,
    ) -> c_int;
}

/// How a stretcher is set up and what it does to a sound.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Options {
    /// The length of its analysis window, in frames: longer is smoother on held notes and
    /// softer on hits.
    pub block: usize,
    /// How far each window moves on from the last, in frames: less is more windows over each
    /// stretch of sound, smoother and slower.
    pub interval: usize,
    /// What its random numbers are drawn from, which it uses only when stretching to more than
    /// twice as long.
    pub seed: u64,
}

/// One stretcher, freed when it's dropped.
struct Stretcher(*mut Raw);

impl Drop for Stretcher {
    fn drop(&mut self) {
        // SAFETY: made by `vt_stretch_new`, freed once, here.
        unsafe { vt_stretch_free(self.0) }
    }
}

/// A length as the C interface takes it.
fn int(length: usize) -> Option<c_int> {
    c_int::try_from(length).ok()
}

/// A stereo sound stretched or squeezed to `length` frames at the same pitch, or none if it was
/// cancelled on the way or the library failed. A sound too short for the library's windows is
/// padded with silence for it, and the padding cut after.
pub fn stretch(
    input: &[[f32; 2]],
    length: usize,
    options: &Options,
    cancel: &AtomicBool,
) -> Option<Vec<[f32; 2]>> {
    stretch_with_formants(input, length, 1.0, options, cancel)
}

/// A stereo sound's pitch multiplied by `transpose`, 2 being an octave up, at the same length, its
/// formants, a voice's character, kept where they were if `keep_formants` or moved with the pitch
/// if not, or none if it was cancelled on the way or the library failed. It's stretched to
/// `transpose` times as long at its own pitch, its formants moved the other way if they're kept,
/// then resampled back to its length, which moves every frequency, formants too, by `transpose`.
pub fn shift(
    input: &[[f32; 2]],
    transpose: f64,
    keep_formants: bool,
    options: &Options,
    cancel: &AtomicBool,
) -> Option<Vec<[f32; 2]>> {
    if input.is_empty() {
        return Some(Vec::new());
    }
    let long = ((input.len() as f64 * transpose).round() as usize).max(1);
    let formants = if keep_formants {
        (1.0 / transpose) as f32
    } else {
        1.0
    };
    let stretched = stretch_with_formants(input, long, formants, options, cancel)?;
    if cancel.load(Ordering::Relaxed) {
        return None;
    }
    resample(&stretched, input.len())
}

/// The frames resampled to `length` frames, as though played back that much faster or slower, by
/// `rubato`'s windowed sinc: 256 taps under a Blackman-Harris window, its cutoff the highest that
/// keeps aliasing under the window's sidelobes, lowered below the output's Nyquist when it's
/// shorter. None if `rubato` refuses, which it does only for a ratio out of its range.
fn resample(input: &[[f32; 2]], length: usize) -> Option<Vec<[f32; 2]>> {
    use rubato::audioadapter_buffers::direct::InterleavedSlice;
    use rubato::{
        Async, FixedAsync, Resampler, SincInterpolationParameters, SincInterpolationType,
        WindowFunction,
    };
    if input.is_empty() || length == 0 {
        return Some(vec![[0.0; 2]; length]);
    }
    let ratio = length as f64 / input.len() as f64;
    let parameters = SincInterpolationParameters::new(256, WindowFunction::BlackmanHarris2)
        .oversampling_factor(256)
        .interpolation(SincInterpolationType::Cubic);
    let mut resampler =
        Async::<f32>::new_sinc(ratio, 1.0, &parameters, 1024, 2, FixedAsync::Input).ok()?;
    let frames = input.len();
    let needed = resampler.process_all_needed_output_len(frames);
    let mut output = vec![0.0; needed * 2];
    let source = InterleavedSlice::new(input.as_flattened(), 2, frames).ok()?;
    let mut target = InterleavedSlice::new_mut(&mut output, 2, needed).ok()?;
    let (_, written) = resampler
        .process_all_into_buffer(&source, &mut target, frames, None)
        .ok()?;
    output.truncate(written * 2);
    let mut out = output.as_chunks::<2>().0.to_vec();
    out.resize(length, [0.0; 2]);
    Some(out)
}

/// A stretch with the formants moved by `formants`, 1 leaving them where they were.
fn stretch_with_formants(
    input: &[[f32; 2]],
    length: usize,
    formants: f32,
    options: &Options,
    cancel: &AtomicBool,
) -> Option<Vec<[f32; 2]>> {
    if length == 0 {
        return Some(Vec::new());
    }
    if input.is_empty() {
        return Some(vec![[0.0; 2]; length]);
    }
    // SAFETY: the library's own calls on a stretcher it made, with buffers as long as they say.
    let raw = unsafe {
        vt_stretch_new(
            2,
            int(options.block.max(2))?,
            int(options.interval.max(1))?,
            options.seed,
        )
    };
    if raw.is_null() {
        return None;
    }
    let stretcher = Stretcher(raw);
    // SAFETY: as above.
    unsafe {
        vt_stretch_set_formant_factor(stretcher.0, formants);
    }
    // How much faster than it was the sound plays.
    let rate = input.len() as f64 / length as f64;
    // SAFETY: as above.
    let seek = unsafe { vt_stretch_output_seek_length(stretcher.0, rate as f32) }.max(0) as usize;
    // The input's padded with silence until it's longer than the seek, the output with it.
    let padded = input.len().max(seek + options.interval.max(1) + 1);
    let out_length = if padded == input.len() {
        length
    } else {
        ((padded as f64 / rate).round() as usize).max(length)
    };
    let mut inputs = [vec![0.0_f32; padded], vec![0.0_f32; padded]];
    for (at, frame) in input.iter().enumerate() {
        inputs[0][at] = frame[0];
        inputs[1][at] = frame[1];
    }
    let mut outputs = [vec![0.0_f32; out_length], vec![0.0_f32; out_length]];
    let reading = |at: usize| [inputs[0][at..].as_ptr(), inputs[1][at..].as_ptr()];
    // SAFETY: as above, the seek reading `seek` frames of the input.
    if unsafe { vt_stretch_output_seek(stretcher.0, reading(0).as_ptr(), int(seek)?) } == 0 {
        return None;
    }
    // Where the processing hands over to the flush, as `exact` has it.
    let handover = (out_length as f64 - seek as f64 / rate).max(0.0) as usize;
    let mut read = seek;
    let mut written = 0;
    while read < padded {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        let until = (read + CHUNK).min(padded);
        let to = (((until - seek) as f64 * handover as f64 / (padded - seek) as f64).round()
            as usize)
            .min(handover);
        let writing = [
            outputs[0][written..].as_mut_ptr(),
            outputs[1][written..].as_mut_ptr(),
        ];
        // SAFETY: as above, reading `until - read` frames on from `read`, and writing
        // `to - written` on from `written`, both within their buffers.
        let done = unsafe {
            vt_stretch_process(
                stretcher.0,
                reading(read).as_ptr(),
                int(until - read)?,
                writing.as_ptr(),
                int(to - written)?,
            )
        };
        if done == 0 {
            return None;
        }
        read = until;
        written = to;
    }
    let writing = [
        outputs[0][handover..].as_mut_ptr(),
        outputs[1][handover..].as_mut_ptr(),
    ];
    // SAFETY: as above, writing the rest of the output from `handover`.
    let flushed = unsafe {
        vt_stretch_flush(
            stretcher.0,
            writing.as_ptr(),
            int(out_length - handover)?,
            rate as f32,
        )
    };
    if flushed == 0 {
        return None;
    }
    Some(
        (0..length)
            .map(|at| [outputs[0][at], outputs[1][at]])
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options() -> Options {
        Options {
            block: 5760,
            interval: 1440,
            seed: 7,
        }
    }

    fn sine(frames: usize, hz: f32) -> Vec<[f32; 2]> {
        (0..frames)
            .map(|at| {
                let value = (at as f32 * hz * std::f32::consts::TAU / 48_000.0).sin() * 0.5;
                [value, value]
            })
            .collect()
    }

    /// How many times a channel crosses zero going up, as a rough measure of its pitch.
    fn rises(frames: &[[f32; 2]]) -> usize {
        frames
            .windows(2)
            .filter(|pair| pair[0][0] <= 0.0 && pair[1][0] > 0.0)
            .count()
    }

    #[test]
    fn a_stretch_is_as_long_as_asked_and_keeps_its_pitch() {
        let never = AtomicBool::new(false);
        let dry = sine(48_000, 440.0);
        let out = stretch(&dry, 96_000, &options(), &never).unwrap();
        assert_eq!(out.len(), 96_000);
        // Twice as long at the same pitch crosses zero twice as often, give or take the edges.
        let (dry_rises, out_rises) = (rises(&dry), rises(&out));
        assert!(
            out_rises.abs_diff(dry_rises * 2) < 20,
            "{dry_rises} then {out_rises}"
        );
        let peak = out[20_000..70_000]
            .iter()
            .map(|frame| frame[0].abs())
            .fold(0.0, f32::max);
        assert!((0.3..0.7).contains(&peak), "kept its level: {peak}");
    }

    fn bits(frames: &[[f32; 2]]) -> Vec<u32> {
        frames
            .iter()
            .flatten()
            .map(|value| value.to_bits())
            .collect()
    }

    /// Where a sound's spectrum peaks within a semitone of `near`, over its middle half under a
    /// Hann window, searched in steps of a tenth of a cent: a tone's pitch, whatever else is
    /// further from it.
    fn peak_frequency(frames: &[[f32; 2]], near: f64) -> f64 {
        let middle = &frames[frames.len() / 4..frames.len() * 3 / 4];
        let count = middle.len() as f64;
        let power = |hz: f64| {
            let (mut re, mut im) = (0.0, 0.0);
            for (at, frame) in middle.iter().enumerate() {
                let window = 0.5 - 0.5 * (std::f64::consts::TAU * at as f64 / count).cos();
                let phase = std::f64::consts::TAU * hz * at as f64 / 48_000.0;
                re += f64::from(frame[0]) * window * phase.cos();
                im += f64::from(frame[0]) * window * phase.sin();
            }
            re * re + im * im
        };
        let best = |from: f64, step: f64, steps: i32| {
            (-steps..=steps)
                .map(|at| from + f64::from(at) * step)
                .max_by(|a, b| {
                    power(near * 2_f64.powf(a / 1200.0))
                        .total_cmp(&power(near * 2_f64.powf(b / 1200.0)))
                })
                .unwrap()
        };
        let coarse = best(0.0, 5.0, 20);
        near * 2_f64.powf(best(coarse, 0.1, 50) / 1200.0)
    }

    #[test]
    fn a_shift_keeps_the_length_and_level_and_moves_the_pitch_by_what_it_asks() {
        let never = AtomicBool::new(false);
        let dry = sine(96_000, 440.0);
        for cents in [-2400.0, -1200.0, -500.0, 700.0, 710.0, 1200.0, 2400.0] {
            let transpose = 2_f64.powf(cents / 1200.0);
            let out = shift(&dry, transpose, false, &options(), &never).unwrap();
            assert_eq!(out.len(), dry.len());
            let expected = 440.0 * transpose;
            let error = 1200.0 * (peak_frequency(&out, expected) / expected).log2();
            // Past an octave up the stretch is to more than twice as long, where the stretcher
            // spreads its phases at random, and the pitch wanders a little about where it was.
            let within = if cents > 1200.0 { 2.0 } else { 0.5 };
            assert!(error.abs() < within, "{cents} cents: {error:+.3} cents off");
            let peak = out[30_000..70_000]
                .iter()
                .map(|frame| frame[0].abs())
                .fold(0.0, f32::max);
            assert!(
                (0.45..0.55).contains(&peak),
                "{cents} cents kept its level: {peak}"
            );
        }
    }

    #[test]
    fn a_shift_keeping_the_formants_moves_the_pitch_to_within_a_cent() {
        let never = AtomicBool::new(false);
        let dry = sine(96_000, 440.0);
        for cents in [-1200.0, -500.0, 700.0, 710.0, 1200.0] {
            let transpose = 2_f64.powf(cents / 1200.0);
            let out = shift(&dry, transpose, true, &options(), &never).unwrap();
            assert_eq!(out.len(), dry.len());
            let expected = 440.0 * transpose;
            let error = 1200.0 * (peak_frequency(&out, expected) / expected).log2();
            assert!(error.abs() < 1.0, "{cents} cents: {error:+.3} cents off");
        }
    }

    #[test]
    fn the_same_stretch_gives_the_same_bits_even_past_twice_as_long() {
        let never = AtomicBool::new(false);
        let dry = sine(20_000, 300.0);
        let once = stretch(&dry, 70_000, &options(), &never).unwrap();
        let again = stretch(&dry, 70_000, &options(), &never).unwrap();
        assert_eq!(bits(&once), bits(&again));
    }

    #[test]
    fn the_same_shift_gives_the_same_bits() {
        let never = AtomicBool::new(false);
        let dry = sine(30_000, 300.0);
        for (transpose, keep_formants) in [(0.75, false), (1.5, true), (2.5, false)] {
            let once = shift(&dry, transpose, keep_formants, &options(), &never).unwrap();
            let again = shift(&dry, transpose, keep_formants, &options(), &never).unwrap();
            assert_eq!(bits(&once), bits(&again), "{transpose}");
        }
    }

    #[test]
    fn a_shift_of_a_sound_shorter_than_the_window_keeps_its_length() {
        let never = AtomicBool::new(false);
        for frames in [1, 2, 100, 5_000] {
            let out = shift(&sine(frames, 440.0), 1.5, true, &options(), &never).unwrap();
            assert_eq!(out.len(), frames);
            assert!(out.iter().flatten().all(|value| value.is_finite()));
        }
        assert!(
            shift(&[], 1.5, false, &options(), &never)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn a_sound_shorter_than_the_window_is_padded_and_cut() {
        let never = AtomicBool::new(false);
        let out = stretch(&sine(100, 440.0), 150, &options(), &never).unwrap();
        assert_eq!(out.len(), 150);
        assert!(out.iter().flatten().all(|value| value.is_finite()));
        assert_eq!(stretch(&[], 10, &options(), &never).unwrap().len(), 10);
        assert!(
            stretch(&sine(100, 1.0), 0, &options(), &never)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn a_cancelled_stretch_gives_nothing() {
        let cancel = AtomicBool::new(true);
        assert!(stretch(&sine(48_000, 440.0), 48_000, &options(), &cancel).is_none());
        assert!(shift(&sine(48_000, 440.0), 1.5, false, &options(), &cancel).is_none());
    }
}
