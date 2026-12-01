//! Auto-warp (#290): a guess at how a loop keeps to the tempo when it doesn't say, as Ableton's
//! Auto-Warp guesses a clip's tempo and Bitwig's import guesses a loop's: how many steps it lasts,
//! from its length, the tempo its file or name gives, and where its sounds start, and which warp
//! plays it best, `Beats` for drums and `Spectral` for anything held.
//!
//! The length is a guess only where nothing better says it: an ACID chunk's beats or an
//! Octatrack's `.ot` seed it before this is asked. With a tempo from the file or its name, the
//! length is that tempo's number of steps, if it comes out a whole number of beats; without one,
//! it's the whole number of beats, a power of two, whose tempo puts the sounds on its steps and is
//! nearest the song's, between [`LEAST_BPM`] and [`MOST_BPM`]. The warp is `Beats` where the
//! sounds start often and fall away between, as drums do, and `Spectral` where they don't.

use std::ops::Range;

use crate::analysis::Analysis;
use crate::bank::Warp;

/// The tempos a guess without a tempo to go by lies between, in BPM: Ableton's Auto-Warp
/// guesses within about the same, and a loop at twice or half is the same loop.
pub const LEAST_BPM: f64 = 60.0;
pub const MOST_BPM: f64 = 200.0;

/// How far a tempo's length may be from a whole number of beats and still count, as a share of
/// a beat: a loop cut a few milliseconds long or short.
const BEAT_SLACK: f64 = 0.06;

/// How far a sound may be from a step and still count as on it, as a share of a step.
const ON_STEP: f64 = 0.2;

/// A length whose sounds fit its steps at least this share as well as the best fitting does is
/// as likely; the tempo nearest the song's is chosen among them.
const AS_WELL: f64 = 0.75;

/// How many sounds a beat a loop needs, and how far its level must fall between them in
/// decibels, on the median, to be taken for drums.
const DRUM_SOUNDS_A_BEAT: f64 = 0.75;
const DRUM_FALL_DB: f32 = 9.0;

/// What auto-warp makes of a loop.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Guess {
    /// How many steps it lasts, if it could tell.
    pub steps: Option<u32>,
    /// The tempo that makes it, in BPM, as the status line says it.
    pub bpm: Option<f64>,
    pub warp: Warp,
}

/// A step's length in seconds at a tempo: a sixteenth, four to a beat.
fn step_seconds(bpm: f64) -> f64 {
    15.0 / bpm
}

/// How many steps a loop of `seconds` lasts at a tempo, if that's within [`BEAT_SLACK`] of a
/// whole number of beats.
pub fn steps_at(seconds: f64, bpm: f64) -> Option<u32> {
    let beats = seconds / step_seconds(bpm) / 4.0;
    let whole = beats.round();
    (whole >= 1.0 && (beats - whole).abs() <= BEAT_SLACK).then(|| (whole as u32) * 4)
}

/// How well sounds at these times in seconds, each with its strength, fall on the steps of a loop
/// of `seconds` lasting `steps`: the share of their strength within [`ON_STEP`] of a step.
fn fit(onsets: &[(f64, f32)], seconds: f64, steps: u32) -> f64 {
    let total: f64 = onsets
        .iter()
        .map(|(_, strength)| f64::from(*strength))
        .sum();
    if total <= 0.0 {
        return 0.0;
    }
    let step = seconds / f64::from(steps);
    let on: f64 = onsets
        .iter()
        .filter(|(time, _)| {
            let at = time / step;
            (at - at.round()).abs() <= ON_STEP
        })
        .map(|(_, strength)| f64::from(*strength))
        .sum();
    on / total
}

/// How many steps a loop of `seconds` lasts, with its sounds at these times in seconds from its
/// start, each with its strength, guessed: a whole number of beats that's a power of two, whose
/// tempo is between [`LEAST_BPM`] and [`MOST_BPM`], its sounds on its steps nearly as well as any
/// such, and nearest the song's tempo. None for one too short or long for any.
pub fn guess_steps(seconds: f64, onsets: &[(f64, f32)], song_bpm: f64) -> Option<u32> {
    if seconds <= 0.0 {
        return None;
    }
    let candidates: Vec<(u32, f64)> = (0..=10)
        .map(|power| 4_u32 << power)
        .filter_map(|steps| {
            let bpm = f64::from(steps) * step_seconds(1.0) / seconds;
            (LEAST_BPM..=MOST_BPM)
                .contains(&bpm)
                .then(|| (steps, fit(onsets, seconds, steps)))
        })
        .collect();
    let best = candidates.iter().map(|(_, fit)| *fit).fold(0.0, f64::max);
    let off = |steps: u32| {
        let bpm = f64::from(steps) * step_seconds(1.0) / seconds;
        (bpm / song_bpm.max(1.0)).ln().abs()
    };
    candidates
        .into_iter()
        .filter(|(_, fit)| *fit >= AS_WELL * best)
        .min_by(|a, b| off(a.0).total_cmp(&off(b.0)))
        .map(|(steps, _)| steps)
}

/// Whether a stretch of a file sounds like drums: sounds starting at least
/// [`DRUM_SOUNDS_A_BEAT`] a beat, its level falling by [`DRUM_FALL_DB`] or more between them on the
/// median, as hits ring out and a held note or a pad doesn't.
pub fn is_percussive(analysis: &Analysis, frames: Range<u64>, onsets: &[u64], beats: f64) -> bool {
    if onsets.len() < 2 || beats <= 0.0 {
        return false;
    }
    if (onsets.len() as f64) < DRUM_SOUNDS_A_BEAT * beats {
        return false;
    }
    // The peak is read in the pyramid's finest buckets, so the tail stops one short of the next
    // sound, which would otherwise be in its last.
    let bucket = crate::analysis::Pyramid::bucket_frames(0);
    let attack = u64::from(analysis.rate / 50).max(bucket);
    let mut falls: Vec<f32> = onsets
        .iter()
        .zip(onsets.iter().skip(1).chain(std::iter::once(&frames.end)))
        .filter_map(|(&from, &to)| {
            let gap = to.saturating_sub(from);
            if gap < 4 * attack {
                return None;
            }
            let peak = analysis.pyramid.peak(from..from + attack);
            let tail = analysis.pyramid.peak(to - gap / 4..to - bucket);
            (peak > 0.0).then(|| 20.0 * (peak / tail.max(1e-6)).log10())
        })
        .collect();
    if falls.is_empty() {
        return false;
    }
    falls.sort_by(f32::total_cmp);
    falls[falls.len() / 2] >= DRUM_FALL_DB
}

/// Auto-warp's guess for an entry playing `frames` of a file, at a song's tempo in BPM, with the
/// tempo its file or name gives in BPM, if any, and how many steps it says it lasts, if it does:
/// that length, or else one from the tempo, or else one guessed from its sounds; and its warp by
/// its sounds, at `Sens` `sens`.
pub fn guess(
    analysis: &Analysis,
    frames: Range<u64>,
    sens: u8,
    said_steps: Option<u32>,
    own_bpm: Option<f64>,
    song_bpm: f64,
) -> Guess {
    let rate = f64::from(analysis.rate.max(1));
    let frames = frames.start.min(frames.end)..frames.end;
    let seconds = (frames.end - frames.start) as f64 / rate;
    let kept = crate::onsets::sens_threshold(sens);
    let onsets: Vec<(u64, f32)> = analysis
        .onsets
        .iter()
        .filter(|onset| onset.strength >= kept && frames.contains(&onset.frame))
        .map(|onset| (onset.frame, onset.strength))
        .collect();
    let times: Vec<(f64, f32)> = onsets
        .iter()
        .map(|(frame, strength)| ((frame - frames.start) as f64 / rate, *strength))
        .collect();
    let steps = said_steps
        .or_else(|| own_bpm.and_then(|bpm| steps_at(seconds, bpm)))
        .or_else(|| guess_steps(seconds, &times, song_bpm));
    let bpm = steps.map(|steps| f64::from(steps) * step_seconds(1.0) / seconds.max(1e-9));
    let beats = steps.map_or(seconds * song_bpm / 60.0, |steps| f64::from(steps) / 4.0);
    let starts: Vec<u64> = onsets.iter().map(|(frame, _)| *frame).collect();
    let warp = if is_percussive(analysis, frames, &starts, beats) {
        Warp::Beats
    } else {
        Warp::Spectral
    };
    Guess { steps, bpm, warp }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bank::ContentHash;
    use crate::sample::Decoded;

    const RATE: u32 = 48_000;

    /// A decaying hit at each of these times in seconds over `seconds` of silence, or a held
    /// tone with a soft swell at each, as mono.
    fn sound(seconds: f64, hits: &[f64], held: bool) -> Analysis {
        let frames = (seconds * f64::from(RATE)) as usize;
        let mut samples = vec![0.0_f32; frames];
        for (at, value) in samples.iter_mut().enumerate() {
            let t = at as f64 / f64::from(RATE);
            let since = hits
                .iter()
                .filter(|hit| **hit <= t)
                .map(|hit| t - hit)
                .fold(f64::INFINITY, f64::min);
            let tone = (t * 2.0 * std::f64::consts::PI * 220.0).sin();
            *value = if held {
                (0.4 * tone * (1.0 + 0.5 * (-since * 30.0).exp())) as f32
            } else if since.is_finite() {
                let noise = ((at as f64 * 12.9898).sin() * 43_758.545).fract();
                (0.8 * (-since * 40.0).exp() * (0.5 * tone + noise - 0.5)) as f32
            } else {
                0.0
            };
        }
        Analysis::of(
            ContentHash(7),
            &Decoded {
                samples,
                channels: 1,
                rate: RATE,
            },
        )
    }

    /// Times in seconds of `count` hits evenly over `seconds`.
    fn even(seconds: f64, count: usize) -> Vec<f64> {
        (0..count)
            .map(|at| at as f64 * seconds / count as f64)
            .collect()
    }

    #[test]
    fn a_tempo_gives_the_steps_where_it_comes_out_whole_beats() {
        // Two bars at 125 BPM are 3.84 seconds.
        assert_eq!(steps_at(3.84, 125.0), Some(32));
        assert_eq!(steps_at(3.85, 125.0), Some(32), "a hair long");
        assert_eq!(steps_at(3.84 * 1.1, 125.0), None, "not whole beats");
    }

    #[test]
    fn a_guess_finds_the_tempo_whose_steps_hold_the_sounds_nearest_the_songs() {
        // Sixteenths over two seconds: a bar at 120.
        let times: Vec<(f64, f32)> = even(2.0, 16).into_iter().map(|t| (t, 1.0)).collect();
        assert_eq!(guess_steps(2.0, &times, 120.0), Some(16));
        // The song at 90 still finds 120, as 60 puts the sounds between its steps.
        assert_eq!(guess_steps(2.0, &times, 90.0), Some(16));
        // Eighths over 1.5 s: 80 or 160 BPM, both whole; the one nearer the song's wins.
        let eighths: Vec<(f64, f32)> = even(1.5, 8).into_iter().map(|t| (t, 1.0)).collect();
        assert_eq!(guess_steps(1.5, &eighths, 150.0), Some(16));
        assert_eq!(guess_steps(1.5, &eighths, 85.0), Some(8));
        // Nothing to go by but the length: the nearest the song's tempo.
        assert_eq!(guess_steps(8.0, &[], 120.0), Some(64));
        assert_eq!(
            guess_steps(0.01, &[], 120.0),
            None,
            "too short for any tempo"
        );
    }

    #[test]
    fn drums_warp_by_beats_and_held_sounds_spectrally() {
        let hits = even(2.0, 16);
        let drums = sound(2.0, &hits, false);
        let guess = guess(&drums, 0..drums.frames(), 50, None, None, 120.0);
        assert_eq!(guess.steps, Some(16));
        assert_eq!(guess.warp, Warp::Beats);
        assert!((guess.bpm.unwrap() - 120.0).abs() < 1e-6);
        let pad = sound(2.0, &[0.0, 1.0], true);
        let guess = super::guess(&pad, 0..pad.frames(), 50, None, None, 120.0);
        assert_eq!(guess.warp, Warp::Spectral);
    }

    #[test]
    fn what_the_entry_or_its_file_says_comes_first() {
        let drums = sound(2.0, &even(2.0, 16), false);
        let whole = 0..drums.frames();
        assert_eq!(
            guess(&drums, whole.clone(), 50, Some(24), None, 120.0).steps,
            Some(24),
            "its own length"
        );
        assert_eq!(
            guess(&drums, whole, 50, None, Some(60.0), 120.0).steps,
            Some(8),
            "a tempo from its name"
        );
    }
}
