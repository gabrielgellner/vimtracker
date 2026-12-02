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
//! which round 1 rated, it was heard flanging. A shift that keeps the formants puts them back
//! after the resample, in a stage of its own (`formants`, decision 517), rather than inside the
//! stretch, where the library's peak hold, sized by its own guess at the pitch, lifted what lay
//! between the harmonics wherever the guess was off.
//!
//! [`Live`] runs the same stretcher as the audio plays, one per voice under the `Spectral` warp
//! (#290, decision 511): made off the audio thread, then started, fed and read on it with nothing
//! allocated.

#![warn(unreachable_pub)]

mod formants;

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
    /// The sound's rate, in frames a second, which sizes the windows that keep a shift's formants.
    pub rate: u32,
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
    stretch_at_pitch(input, length, options, cancel)
}

/// A stereo sound's pitch multiplied by `transpose`, 2 being an octave up, at the same length, its
/// formants, a voice's character, kept where they were if `keep_formants` or moved with the pitch
/// if not, or none if it was cancelled on the way or the library failed. It's stretched to
/// `transpose` times as long at its own pitch, then resampled back to its length, which moves
/// every frequency, formants too, by `transpose`; to keep the formants, a stage of its own then
/// puts the original's spectral envelope back over it, window by window (decision 517).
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
    let stretched = stretch_at_pitch(input, long, options, cancel)?;
    if cancel.load(Ordering::Relaxed) {
        return None;
    }
    let mut shifted = resample(&stretched, input.len())?;
    if keep_formants && !formants::keep(input, &mut shifted, transpose, options.rate, cancel) {
        return None;
    }
    Some(shifted)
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

/// A stretch at the sound's own pitch, its formants where they were.
fn stretch_at_pitch(
    input: &[[f32; 2]],
    length: usize,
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

/// The live side's stretcher, as the C interface makes it.
#[repr(C)]
struct RawLive {
    _private: [u8; 0],
}

unsafe extern "C" {
    fn vt_live_new(channels: c_int, block: c_int, interval: c_int, split: c_int) -> *mut RawLive;
    fn vt_live_free(live: *mut RawLive);
    fn vt_live_input_latency(live: *const RawLive) -> c_int;
    fn vt_live_output_latency(live: *const RawLive) -> c_int;
    fn vt_live_seek_length(live: *const RawLive, playback_rate: f32) -> c_int;
    fn vt_live_start(
        live: *mut RawLive,
        seed: u64,
        inputs: *const *const f32,
        length: c_int,
    ) -> c_int;
    fn vt_live_set_transpose(live: *mut RawLive, factor: f32);
    fn vt_live_process(
        live: *mut RawLive,
        inputs: *const *const f32,
        input_length: c_int,
        outputs: *const *mut f32,
        output_length: c_int,
    ) -> c_int;
}

/// A stretcher that runs as the audio plays, one per voice that stretches spectrally live (#290),
/// of one channel or two. Making it allocates everything it will need, so it's made off the audio
/// thread and kept; after that, [`Live::start`], [`Live::set_transpose`] and [`Live::process`]
/// allocate nothing and take no lock. Each window's work is split over the frames until the next
/// window, as the library's `splitComputation` does, so a block of audio carries a share of it
/// rather than all of it at once; that adds a window's hop to the output's latency, which the
/// start's seek takes up, so a note still starts on time.
pub struct Live {
    raw: *mut RawLive,
    channels: usize,
    block: usize,
    interval: usize,
}

// SAFETY: the stretcher is owned by this one value and touched only through `&mut self`, or
// `&self` for its latencies, which read fields set as it was made.
unsafe impl Send for Live {}

impl Drop for Live {
    fn drop(&mut self) {
        // SAFETY: made by `vt_live_new`, freed once, here.
        unsafe { vt_live_free(self.raw) }
    }
}

impl std::fmt::Debug for Live {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Live")
            .field("channels", &self.channels)
            .field("block", &self.block)
            .field("interval", &self.interval)
            .finish_non_exhaustive()
    }
}

/// The channels' pointers, as the C interface takes them, if there are as many as the stretcher's
/// and all are `length` long.
fn pointers<T>(
    channels: usize,
    slices: impl ExactSizeIterator<Item = (usize, *const T)>,
) -> Option<([*const T; 2], usize)> {
    if slices.len() != channels {
        return None;
    }
    let mut out = [std::ptr::null(); 2];
    let mut length = None;
    for (at, (len, pointer)) in slices.enumerate() {
        if *length.get_or_insert(len) != len {
            return None;
        }
        out[at] = pointer;
    }
    Some((out, length.unwrap_or(0)))
}

impl Live {
    /// A stretcher of `channels`, one or two, with a window of `block` frames, `interval` apart,
    /// or none if the library failed. It allocates.
    pub fn new(channels: usize, block: usize, interval: usize) -> Option<Self> {
        Self::with_split(channels, block, interval, true)
    }

    /// The same, its work split over each hop or not: unsplit, each window's work is done whole
    /// on the frame it falls due, for measuring what the split saves a block.
    #[doc(hidden)]
    pub fn with_split(channels: usize, block: usize, interval: usize, split: bool) -> Option<Self> {
        let channels = channels.clamp(1, 2);
        let block = block.max(2);
        let interval = interval.max(1);
        // SAFETY: a new stretcher, checked for null.
        let raw = unsafe {
            vt_live_new(
                int(channels)?,
                int(block)?,
                int(interval)?,
                c_int::from(split),
            )
        };
        (!raw.is_null()).then_some(Self {
            raw,
            channels,
            block,
            interval,
        })
    }

    /// How many channels it takes, its window and its hop, in frames.
    pub fn channels(&self) -> usize {
        self.channels
    }

    pub fn block(&self) -> usize {
        self.block
    }

    pub fn interval(&self) -> usize {
        self.interval
    }

    /// How far ahead of what it plays its input is, in input frames, as it plays at `rate`, so
    /// many frames of input a frame of output: what [`Live::start`] takes.
    pub fn seek_length(&self, rate: f32) -> usize {
        // SAFETY: the library's own call on a stretcher it made.
        unsafe { vt_live_seek_length(self.raw, rate) }.max(0) as usize
    }

    /// Its input and output latencies, in frames.
    pub fn latencies(&self) -> (usize, usize) {
        // SAFETY: as above.
        unsafe {
            (
                vt_live_input_latency(self.raw).max(0) as usize,
                vt_live_output_latency(self.raw).max(0) as usize,
            )
        }
    }

    /// Start again from silence, its random numbers drawn from `seed`, the input `inputs`, the
    /// [`Live::seek_length`] frames from where the sound starts at the rate it will play, so the
    /// next frame [`Live::process`] gives is the input's first. False if the library failed, or
    /// the channels are the wrong number or differ in length.
    pub fn start(&mut self, seed: u64, inputs: &[&[f32]]) -> bool {
        let Some((reading, length)) = pointers(
            self.channels,
            inputs
                .iter()
                .map(|channel| (channel.len(), channel.as_ptr())),
        ) else {
            return false;
        };
        let Some(length) = int(length) else {
            return false;
        };
        // SAFETY: as above, reading `length` frames of each channel.
        unsafe { vt_live_start(self.raw, seed, reading.as_ptr(), length) != 0 }
    }

    /// Move its pitch by `factor`, 2 being an octave up, from the next window it works out.
    pub fn set_transpose(&mut self, factor: f32) {
        // SAFETY: as above.
        unsafe { vt_live_set_transpose(self.raw, factor) }
    }

    /// Take `inputs`, the frames that follow what it took last, and fill `outputs`, the stretch
    /// running at as many input frames to an output frame as their lengths say. False if the
    /// library failed, or the channels are the wrong number or a pair differ in length.
    pub fn process(&mut self, inputs: &[&[f32]], outputs: &mut [&mut [f32]]) -> bool {
        let Some((reading, input_length)) = pointers(
            self.channels,
            inputs
                .iter()
                .map(|channel| (channel.len(), channel.as_ptr())),
        ) else {
            return false;
        };
        let Some((writing, output_length)) = pointers(
            self.channels,
            outputs
                .iter_mut()
                .map(|channel| (channel.len(), channel.as_mut_ptr().cast_const())),
        ) else {
            return false;
        };
        let writing = writing.map(<*const f32>::cast_mut);
        let (Some(input_length), Some(output_length)) = (int(input_length), int(output_length))
        else {
            return false;
        };
        // SAFETY: as above, reading and writing within the slices' lengths.
        unsafe {
            vt_live_process(
                self.raw,
                reading.as_ptr(),
                input_length,
                writing.as_ptr(),
                output_length,
            ) != 0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options() -> Options {
        Options {
            block: 5760,
            interval: 1440,
            seed: 7,
            rate: 48_000,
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

    /// A live stretcher's output for so many frames, fed a voice's 32 frames at a time at `rate`
    /// input frames to an output frame, as the sampler feeds it, from the input's first frame.
    fn stream(live: &mut Live, input: &[[f32; 2]], rate: f64, frames: usize) -> Vec<[f32; 2]> {
        let at = |from: usize, to: usize, channel: usize| -> Vec<f32> {
            (from..to)
                .map(|place| input.get(place).map_or(0.0, |frame| frame[channel]))
                .collect()
        };
        let seek = live.seek_length(rate as f32);
        assert!(live.start(7, &[&at(0, seek, 0), &at(0, seek, 1)]));
        let (mut fed, mut owed) = (seek, 0.0);
        let mut out = Vec::new();
        let (mut left, mut right) = ([0.0; 32], [0.0; 32]);
        while out.len() < frames {
            owed += rate * 32.0;
            let take = owed.floor() as usize;
            owed -= take as f64;
            let ins = [at(fed, fed + take, 0), at(fed, fed + take, 1)];
            assert!(live.process(&[&ins[0], &ins[1]], &mut [&mut left, &mut right]));
            fed += take;
            out.extend(left.iter().zip(&right).map(|(l, r)| [*l, *r]));
        }
        out.truncate(frames);
        out
    }

    fn live() -> Live {
        Live::new(2, 5760, 1440).unwrap()
    }

    /// The first frame from `from` on where the sound rises over a level.
    fn rises_at(frames: &[[f32; 2]], from: usize, level: f32) -> usize {
        frames[from..]
            .iter()
            .position(|frame| frame[0].abs() > level)
            .map_or(usize::MAX, |at| at + from)
    }

    #[test]
    fn a_live_stretch_starts_on_time_and_keeps_its_hits_on_time() {
        // A tone from the first frame, and a burst of it after a gap, 200 ms in.
        let mut dry = sine(48_000, 330.0);
        for frame in &mut dry[4_800..9_600] {
            *frame = [0.0; 2];
        }
        for rate in [0.5, 0.8, 1.0, 1.25] {
            let mut live = live();
            let out = stream(&mut live, &dry, rate, (40_000.0 / rate) as usize);
            let starts = rises_at(&out, 0, 0.05);
            assert!(starts < 48, "{rate}: starts at {starts}");
            // Where it reaches half its level, within 2 ms: a window smears the burst's
            // attack either way, earlier where it lengthens, but doesn't move it.
            let expected = (9_600.0 / rate) as usize;
            let heard = rises_at(&out, (7_200.0 / rate) as usize, 0.25);
            assert!(
                heard.abs_diff(expected) < 96,
                "{rate}: {heard} for {expected}"
            );
        }
    }

    fn noise(frames: usize) -> Vec<[f32; 2]> {
        let mut seed = 3_u64;
        (0..frames)
            .map(|_| {
                seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                let value = (seed >> 40) as f32 / (1 << 24) as f32 * 2.0 - 1.0;
                [value, -value * 0.5]
            })
            .collect()
    }

    #[test]
    fn a_live_stretch_repeats_bit_for_bit_whatever_it_played_before() {
        let dry = noise(30_000);
        // Slower than half speed, where the library draws random phases.
        let fresh = stream(&mut live(), &dry, 0.4, 40_000);
        let mut used = live();
        used.set_transpose(1.3);
        stream(&mut used, &sine(20_000, 200.0), 1.7, 9_000);
        used.set_transpose(1.0);
        let again = stream(&mut used, &dry, 0.4, 40_000);
        assert_eq!(bits(&fresh), bits(&again));
    }

    #[cfg(target_os = "macos")]
    fn allocations() -> usize {
        #[repr(C)]
        #[derive(Default)]
        struct Statistics {
            blocks_in_use: u32,
            size_in_use: usize,
            max_size_in_use: usize,
            size_allocated: usize,
        }
        unsafe extern "C" {
            fn malloc_zone_statistics(zone: *const u8, statistics: *mut Statistics);
        }
        let mut statistics = Statistics::default();
        // SAFETY: a null zone asks for every zone's, written into one struct.
        unsafe { malloc_zone_statistics(std::ptr::null(), &mut statistics) };
        statistics.size_allocated
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_live_stretch_allocates_nothing_once_made() {
        // Alone, in a process of its own, as the other tests allocate on their threads meanwhile.
        if std::env::var_os("VT_STRETCH_ALONE").is_none() {
            let alone = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "tests::a_live_stretch_allocates_nothing_once_made",
                ])
                .args(["--test-threads", "1"])
                .env("VT_STRETCH_ALONE", "1")
                .output()
                .unwrap();
            let said = String::from_utf8_lossy(&alone.stdout);
            assert!(
                alone.status.success() && said.contains("1 passed"),
                "{said}"
            );
            return;
        }
        let dry = noise(60_000);
        let mut live = live();
        let inputs = [
            dry.iter().map(|frame| frame[0]).collect::<Vec<_>>(),
            dry.iter().map(|frame| frame[1]).collect::<Vec<_>>(),
        ];
        let mut out = [vec![0.0; 32], vec![0.0; 32]];
        let before = allocations();
        let mut grew = 0;
        for (rate, transpose) in [(0.4_f32, 1.0), (1.25, 1.5), (0.8, 0.6), (2.0, 2.0)] {
            live.set_transpose(transpose);
            let seek = live.seek_length(rate);
            assert!(live.start(9, &[&inputs[0][..seek], &inputs[1][..seek]]));
            let mut fed = seek;
            for _ in 0..600 {
                let take = (rate * 32.0) as usize;
                let [left, right] = &mut out;
                assert!(live.process(
                    &[&inputs[0][fed..fed + take], &inputs[1][fed..fed + take]],
                    &mut [left, right]
                ));
                fed += take;
            }
            grew = grew.max(allocations().saturating_sub(before));
        }
        assert_eq!(grew, 0, "the zones grew by {grew} bytes");
    }
}
