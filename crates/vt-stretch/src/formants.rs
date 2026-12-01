//! Keeping a shifted sound's formants where they were (#1193, decision 517): a stage of its own
//! over the shift, after the stretch and the resample, rather than inside the stretch.
//!
//! The shift moves every frequency by its ratio, formants too. Here the original's spectral
//! envelope is read in each window, by the true envelope (Röbel and Rodet, 2005, after Imai and
//! Abe): the log spectrum smoothed by its low cepstrum, then raised to wherever the spectrum is
//! above the smoothing and smoothed again, until the smoothing passes within a decibel of every
//! peak, so it rides the harmonics' tops rather than their average. The shifted sound's window at
//! the same moment is multiplied, bin by bin, by the envelope where the bin is over the envelope
//! where its content came from, a frequency the ratio lower; its harmonics are then as loud as
//! the original's envelope says at their new pitch. The gain is as smooth as the envelope, so it
//! leaves what's between the harmonics as quiet, relative to them, as the shift made it.
//!
//! It needs no guess at the pitch: the cepstrum's cut, a millisecond, is fixed, and the envelope
//! is read from the original, not from the shifted sound. Signalsmith's own formant compensation,
//! which decision 508 used inside the stretch, guesses each window's pitch to size a peak hold,
//! and where the guess is off lifts what's between the harmonics.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use realfft::num_complex::Complex;
use realfft::{ComplexToReal, RealFftPlanner, RealToComplex};

/// The window, in seconds, rounded to a power of two in frames: 2048 at 48 kHz.
const WINDOW_SECONDS: f64 = 2048.0 / 48_000.0;
/// How many windows overlap at each frame.
const OVERLAP: usize = 4;
/// Where the cepstrum is cut, in seconds of quefrency: the envelope keeps detail no finer than
/// about a kilohertz, a formant's breadth, whatever the voice's pitch.
const CEPSTRUM_SECONDS: f64 = 0.001;
/// The most rounds the true envelope takes to reach the peaks, and how near is near enough, in dB.
const ROUNDS: usize = 40;
const NEAR_DB: f64 = 1.0;
/// How far under a window's loudest bin the envelope reads, in dB: quieter bins are taken as this.
const FLOOR_DB: f64 = 100.0;
/// The most the gain lifts or lowers a bin, in dB, so nothing the shift left near silent, as the
/// top an octave down, is lifted into hearing.
const LIMIT_DB: f64 = 24.0;
/// A window quieter than this, at its loudest bin, is left as it is.
const SILENT: f64 = 1e-9;

/// The shifted sound `shifted`, made from `input` by multiplying every frequency by `transpose`
/// at the same length, with its formants put back where `input` had them. Both are as long; `rate`
/// sizes the window. False if it was cancelled on the way.
pub(crate) fn keep(
    input: &[[f32; 2]],
    shifted: &mut [[f32; 2]],
    transpose: f64,
    rate: u32,
    cancel: &AtomicBool,
) -> bool {
    let frames = shifted.len().min(input.len());
    if frames == 0 {
        return true;
    }
    let size = ((f64::from(rate.max(1)) * WINDOW_SECONDS).round() as usize)
        .next_power_of_two()
        .max(64);
    let hop = size / OVERLAP;
    let order = ((f64::from(rate) * CEPSTRUM_SECONDS).round() as usize).clamp(4, size / 4);
    let mut stage = Stage::new(size, order);
    // Padded a window before and two after, so every frame is under as many windows.
    let padded = frames + 3 * size;
    let mut mid = vec![0.0_f64; padded];
    let mut channels = [vec![0.0_f64; padded], vec![0.0_f64; padded]];
    for at in 0..frames {
        mid[size + at] = 0.5 * (f64::from(input[at][0]) + f64::from(input[at][1]));
        channels[0][size + at] = f64::from(shifted[at][0]);
        channels[1][size + at] = f64::from(shifted[at][1]);
    }
    let mut out = [vec![0.0_f64; padded], vec![0.0_f64; padded]];
    let mut weight = vec![0.0_f64; padded];
    let mut at = 0;
    while at + size < padded {
        if cancel.load(Ordering::Relaxed) {
            return false;
        }
        let gained = stage.gain(&mid[at..at + size], transpose).is_some();
        for (channel, written) in channels.iter().zip(out.iter_mut()) {
            stage.apply(&channel[at..at + size], gained, &mut written[at..at + size]);
        }
        for (sum, window) in weight[at..at + size].iter_mut().zip(&stage.window) {
            *sum += window * window;
        }
        at += hop;
    }
    for (frame, at) in shifted.iter_mut().zip(size..size + frames) {
        let norm = weight[at].max(1e-9);
        *frame = [(out[0][at] / norm) as f32, (out[1][at] / norm) as f32];
    }
    true
}

/// One window's workings: the transforms, the window and the buffers they use, made once.
struct Stage {
    size: usize,
    order: usize,
    window: Vec<f64>,
    forward: Arc<dyn RealToComplex<f64>>,
    inverse: Arc<dyn ComplexToReal<f64>>,
    time: Vec<f64>,
    spectrum: Vec<Complex<f64>>,
    scratch_forward: Vec<Complex<f64>>,
    scratch_inverse: Vec<Complex<f64>>,
    /// The window's log magnitudes, the envelope's working and the envelope itself, in nepers.
    log: Vec<f64>,
    raised: Vec<f64>,
    envelope: Vec<f64>,
    /// The gain for each bin, as a ratio.
    gains: Vec<f64>,
}

impl Stage {
    fn new(size: usize, order: usize) -> Self {
        let mut planner = RealFftPlanner::<f64>::new();
        let forward = planner.plan_fft_forward(size);
        let inverse = planner.plan_fft_inverse(size);
        let bins = size / 2 + 1;
        // A periodic Hann window, so the squares of the overlapping windows sum level.
        let window = (0..size)
            .map(|at| 0.5 - 0.5 * (std::f64::consts::TAU * at as f64 / size as f64).cos())
            .collect();
        Self {
            size,
            order,
            window,
            scratch_forward: forward.make_scratch_vec(),
            scratch_inverse: inverse.make_scratch_vec(),
            forward,
            inverse,
            time: vec![0.0; size],
            spectrum: vec![Complex::default(); bins],
            log: vec![0.0; bins],
            raised: vec![0.0; bins],
            envelope: vec![0.0; bins],
            gains: vec![1.0; bins],
        }
    }

    /// The gains for the window of the original `frame` into `gains`, or none if it's silent.
    fn gain(&mut self, frame: &[f64], transpose: f64) -> Option<()> {
        for ((time, sample), window) in self.time.iter_mut().zip(frame).zip(&self.window) {
            *time = sample * window;
        }
        self.forward
            .process_with_scratch(
                &mut self.time,
                &mut self.spectrum,
                &mut self.scratch_forward,
            )
            .ok()?;
        let loudest = self
            .spectrum
            .iter()
            .map(|bin| bin.norm())
            .fold(0.0, f64::max);
        if loudest < SILENT {
            return None;
        }
        let floor = loudest * 10_f64.powf(-FLOOR_DB / 20.0);
        for (log, bin) in self.log.iter_mut().zip(&self.spectrum) {
            *log = bin.norm().max(floor).ln();
        }
        self.true_envelope()?;
        // Each bin's gain: the envelope here over the envelope a ratio lower, where the shift
        // brought this bin's content from, held at the top bin's past the end, less a limit.
        let bins = self.envelope.len();
        let limit = LIMIT_DB / 20.0 * std::f64::consts::LN_10;
        let last = bins - 1;
        for bin in 0..bins {
            let from = bin as f64 / transpose;
            let source = if from >= last as f64 {
                self.envelope[last]
            } else {
                let below = from.floor() as usize;
                let part = from - below as f64;
                self.envelope[below] * (1.0 - part) + self.envelope[below + 1] * part
            };
            self.gains[bin] = (self.envelope[bin] - source).clamp(-limit, limit).exp();
        }
        Some(())
    }

    /// The true envelope of `log` into `envelope`: smoothed by the low cepstrum, raised to the
    /// spectrum where it's above, and smoothed again, until within `NEAR_DB` of every bin.
    fn true_envelope(&mut self) -> Option<()> {
        let near = NEAR_DB / 20.0 * std::f64::consts::LN_10;
        self.raised.copy_from_slice(&self.log);
        self.smooth()?;
        for _ in 0..ROUNDS {
            let above = self
                .log
                .iter()
                .zip(&self.envelope)
                .map(|(log, envelope)| log - envelope)
                .fold(f64::NEG_INFINITY, f64::max);
            if above < near {
                break;
            }
            for ((raised, log), envelope) in
                self.raised.iter_mut().zip(&self.log).zip(&self.envelope)
            {
                *raised = log.max(*envelope);
            }
            self.smooth()?;
        }
        Some(())
    }

    /// `raised` smoothed into `envelope` by keeping its cepstrum up to `order`, the last of it
    /// at half weight.
    fn smooth(&mut self) -> Option<()> {
        for (bin, raised) in self.spectrum.iter_mut().zip(&self.raised) {
            *bin = Complex::new(*raised, 0.0);
        }
        self.inverse
            .process_with_scratch(
                &mut self.spectrum,
                &mut self.time,
                &mut self.scratch_inverse,
            )
            .ok()?;
        let (size, order) = (self.size, self.order);
        let scale = 1.0 / size as f64;
        for (at, value) in self.time.iter_mut().enumerate() {
            let quefrency = at.min(size - at);
            let keep = if quefrency < order {
                1.0
            } else if quefrency == order {
                0.5
            } else {
                0.0
            };
            *value *= keep * scale;
        }
        self.forward
            .process_with_scratch(
                &mut self.time,
                &mut self.spectrum,
                &mut self.scratch_forward,
            )
            .ok()?;
        for (envelope, bin) in self.envelope.iter_mut().zip(&self.spectrum) {
            *envelope = bin.re;
        }
        Some(())
    }

    /// The window of a channel's `frame` with the gains applied if `gained`, windowed again and
    /// added into `out`.
    fn apply(&mut self, frame: &[f64], gained: bool, out: &mut [f64]) {
        for ((time, sample), window) in self.time.iter_mut().zip(frame).zip(&self.window) {
            *time = sample * window;
        }
        if gained {
            if self
                .forward
                .process_with_scratch(
                    &mut self.time,
                    &mut self.spectrum,
                    &mut self.scratch_forward,
                )
                .is_err()
            {
                return;
            }
            for (bin, gain) in self.spectrum.iter_mut().zip(&self.gains) {
                *bin *= *gain;
            }
            // The inverse wants the DC and Nyquist bins real, as they are from a real signal.
            self.spectrum[0].im = 0.0;
            let last = self.spectrum.len() - 1;
            self.spectrum[last].im = 0.0;
            if self
                .inverse
                .process_with_scratch(
                    &mut self.spectrum,
                    &mut self.time,
                    &mut self.scratch_inverse,
                )
                .is_err()
            {
                return;
            }
            let scale = 1.0 / self.size as f64;
            for value in &mut self.time {
                *value *= scale;
            }
        }
        for ((sum, value), window) in out.iter_mut().zip(&self.time).zip(&self.window) {
            *sum += value * window;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Options, shift};

    const RATE: f64 = 48_000.0;

    /// A vowel's spectrum, `A` as a low voice sings it: five formants over a floor, their peaks 20
    /// to 6 dB above it, and a source falling 6 dB an octave, as a complex gain at `hz`.
    fn vowel(hz: f64) -> (f64, f64) {
        let formants = [
            (730.0, 90.0, 10.0),
            (1090.0, 110.0, 8.0),
            (2440.0, 170.0, 5.0),
            (3400.0, 250.0, 3.0),
            (4500.0, 300.0, 2.0),
        ];
        let mut sum = Complex::new(1.0, 0.0);
        for (centre, width, peak) in formants {
            let across = Complex::new(0.0, width * hz);
            sum += across * peak / (Complex::new(centre * centre - hz * hz, 0.0) + across);
        }
        let gain = sum / Complex::new(1.0, hz / 200.0);
        (gain.norm(), gain.arg())
    }

    /// The vowel sung steadily at `pitch` for a second and a half, its harmonics to 20 kHz.
    fn sung(pitch: f64) -> Vec<[f32; 2]> {
        let harmonics: Vec<_> = (1..=(20_000.0 / pitch) as usize)
            .map(|k| (k as f64 * pitch, vowel(k as f64 * pitch)))
            .collect();
        let mut out: Vec<f64> = (0..72_000)
            .map(|at| {
                let time = at as f64 / RATE;
                harmonics
                    .iter()
                    .map(|(hz, (level, phase))| {
                        level * (std::f64::consts::TAU * hz * time + phase).cos()
                    })
                    .sum()
            })
            .collect();
        let peak = out
            .iter()
            .fold(0.0_f64, |most, value| most.max(value.abs()));
        out.iter_mut().for_each(|value| *value *= 0.5 / peak);
        out.iter().map(|value| [*value as f32; 2]).collect()
    }

    /// The power of a sound's middle 16 384 frames at `hz`, by a DFT under a Hann window, in dB.
    fn power_at(sound: &[[f32; 2]], hz: f64) -> f64 {
        let middle = &sound[21_600..21_600 + 16_384];
        let count = middle.len() as f64;
        let (mut re, mut im) = (0.0, 0.0);
        for (at, frame) in middle.iter().enumerate() {
            let window = 0.5 - 0.5 * (std::f64::consts::TAU * at as f64 / count).cos();
            let phase = std::f64::consts::TAU * hz * at as f64 / RATE;
            re += f64::from(frame[0]) * window * phase.cos();
            im += f64::from(frame[0]) * window * phase.sin();
        }
        10.0 * (re * re + im * im + 1e-30).log10()
    }

    /// How far, in dB on average, the harmonics of a sound sung at `pitch` sit from the vowel's
    /// envelope at their pitch, below 5 kHz and within 50 dB of the loudest, the sound's level
    /// matched by the median over those within 20 dB.
    fn envelope_error(sound: &[[f32; 2]], pitch: f64) -> f64 {
        let mut pairs: Vec<(f64, f64)> = (1..=(5_000.0 / pitch) as usize)
            .map(|k| {
                let hz = k as f64 * pitch;
                (power_at(sound, hz), 20.0 * vowel(hz).0.log10())
            })
            .collect();
        let loudest = pairs.iter().map(|pair| pair.1).fold(f64::MIN, f64::max);
        pairs.retain(|pair| pair.1 > loudest - 50.0);
        let mut near: Vec<f64> = pairs
            .iter()
            .filter(|pair| pair.1 > loudest - 20.0)
            .map(|pair| pair.0 - pair.1)
            .collect();
        near.sort_by(f64::total_cmp);
        let offset = near[near.len() / 2];
        pairs
            .iter()
            .map(|(heard, truth)| (heard - truth - offset).abs())
            .sum::<f64>()
            / pairs.len() as f64
    }

    /// How far above what's halfway between them a sound's harmonics stand, in dB, below 5 kHz:
    /// what a gain that follows each harmonic rather than the envelope lifts.
    fn harmonics_over_between(sound: &[[f32; 2]], pitch: f64) -> f64 {
        let sum = |offset: f64| {
            (1..(5_000.0 / pitch) as usize)
                .map(|k| 10_f64.powf(power_at(sound, (k as f64 + offset) * pitch) / 10.0))
                .sum::<f64>()
        };
        10.0 * (sum(0.0) / sum(0.5)).log10()
    }

    fn options() -> Options {
        Options {
            block: 5760,
            interval: 720,
            seed: 7,
            rate: 48_000,
        }
    }

    #[test]
    fn a_shift_keeping_the_formants_matches_the_vowel_sung_at_the_new_pitch() {
        let never = AtomicBool::new(false);
        // Decision 508's way, Signalsmith's formant compensation inside the stretch, measured by
        // this test, 12 and 5 down and 7 and 12 up: at 110 Hz, where its pitch guess fails, 44.3,
        // 25.1, 40.6 and 2.8 dB from the vowel, its harmonics 44.7, 23.2, 49.8 and 0.6 dB over
        // what's between them; at 220 Hz, where it holds, 1.6, 1.6, 1.9 and 1.4 dB, and 89 to 118
        // over. This stage: 2.6, 2.4, 3.0 and 4.0 dB and 64 to 99 over at 110 Hz, 2.4, 2.3, 3.7
        // and 4.5 dB and 90 to 122 over at 220 Hz; the formants moved, 4.2 to 5.7 dB.
        for pitch in [110.0, 220.0] {
            let dry = sung(pitch);
            for semitones in [-12.0, -5.0, 7.0, 12.0] {
                let transpose = 2_f64.powf(semitones / 12.0);
                let new = pitch * transpose;
                let kept = shift(&dry, transpose, true, &options(), &never).unwrap();
                let moved = shift(&dry, transpose, false, &options(), &never).unwrap();
                assert_eq!(kept.len(), dry.len());
                let (error, moved_error) =
                    (envelope_error(&kept, new), envelope_error(&moved, new));
                assert!(
                    error < 5.0 && error < moved_error,
                    "{pitch} Hz by {semitones}: {error:.2} dB from the vowel kept, {moved_error:.2} moved"
                );
                let over = harmonics_over_between(&kept, new);
                assert!(
                    over > 60.0,
                    "{pitch} Hz by {semitones}: harmonics {over:.1} dB over"
                );
            }
        }
    }

    #[test]
    fn keeping_the_formants_gives_the_same_bits_twice_and_leaves_silence_silent() {
        let never = AtomicBool::new(false);
        let dry = sung(165.0);
        for transpose in [0.5, 0.8, 1.5, 2.0] {
            let once = shift(&dry, transpose, true, &options(), &never).unwrap();
            let again = shift(&dry, transpose, true, &options(), &never).unwrap();
            assert!(
                once.iter()
                    .flatten()
                    .zip(again.iter().flatten())
                    .all(|(a, b)| a.to_bits() == b.to_bits()),
                "{transpose}"
            );
        }
        let mut silent = vec![[0.0_f32; 2]; 30_000];
        let input = silent.clone();
        assert!(keep(&input, &mut silent, 1.5, 48_000, &never));
        assert!(silent.iter().flatten().all(|value| *value == 0.0));
    }

    #[test]
    fn keeping_the_formants_is_cancelled() {
        let cancelled = AtomicBool::new(true);
        let input = sung(220.0);
        let mut shifted = input.clone();
        assert!(!keep(&input, &mut shifted, 1.5, 48_000, &cancelled));
    }
}
