//! A sample looped over one cycle of a wave plays as an oscillator (#1243): `C-3` is a C whatever
//! length the cycle was made at, and the loop joins as it is, so a sine stays a sine.

use std::f64::consts::TAU;

use std::sync::Arc;

use vt_engine::render::render_frames;
use vt_model::playable::{CYCLE_FRAMES, MIDDLE_C_HZ};
use vt_model::sample::SampleData;
use vt_model::samples::{Rates, SamplePool};
use vt_model::settings::SettingId;

use crate::support;

const RATE: u32 = 48_000;

/// One cycle of a sine, this many frames long.
fn sine(frames: usize) -> Vec<[f32; 2]> {
    (0..frames)
        .map(|at| {
            let value = (TAU * at as f64 / frames as f64).sin() as f32 * 0.5;
            [value, value]
        })
        .collect()
}

/// Half a second of one note on a sample of these frames, looped, its left side, from 100 ms in.
fn held(frames: Vec<[f32; 2]>, note: &str) -> Vec<f32> {
    held_in(support::pool(frames), note)
}

fn held_in(pool: Arc<SamplePool>, note: &str) -> Vec<f32> {
    played(pool, note, 1)
}

/// The same with the track's `Play` on this choice: 0 once, 1 `Loop`, 2 `Ping-pong`.
fn played(pool: Arc<SamplePool>, note: &str, play: u8) -> Vec<f32> {
    let mut song = support::song(&[&format!("{note} 7F --- --- ---")]);
    song.tracks[0].set_setting(SettingId::from_key("sampler.play").unwrap(), play);
    song.millibpm = 30_000;
    let out = render_frames(support::version(&song, pool), RATE, RATE as usize * 6 / 10);
    out.chunks(2)
        .skip(RATE as usize / 10)
        .map(|frame| frame[0])
        .collect()
}

/// The frequency of a steady tone, from how far apart it rises through zero.
fn hertz(out: &[f32]) -> f64 {
    let rises: Vec<f64> = (0..out.len() - 1)
        .filter(|&at| out[at] < 0.0 && out[at + 1] >= 0.0)
        .map(|at| at as f64 + f64::from(-out[at] / (out[at + 1] - out[at])))
        .collect();
    assert!(rises.len() > 2, "too few cycles to hear a pitch");
    f64::from(RATE) * (rises.len() - 1) as f64 / (rises[rises.len() - 1] - rises[0])
}

/// How much of a tone isn't a sine at this frequency, as a share of its level.
fn impurity(out: &[f32], hertz: f64) -> f64 {
    let (mut sin, mut cos, mut power) = (0.0, 0.0, 0.0);
    for (at, &value) in out.iter().enumerate() {
        let phase = TAU * hertz * at as f64 / f64::from(RATE);
        sin += f64::from(value) * phase.sin();
        cos += f64::from(value) * phase.cos();
        power += f64::from(value) * f64::from(value);
    }
    let count = out.len() as f64;
    let (sin, cos) = (2.0 * sin / count, 2.0 * cos / count);
    let rest: f64 = out
        .iter()
        .enumerate()
        .map(|(at, &value)| {
            let phase = TAU * hertz * at as f64 / f64::from(RATE);
            (f64::from(value) - sin * phase.sin() - cos * phase.cos()).powi(2)
        })
        .sum();
    (rest / power).sqrt()
}

#[test]
fn a_cycle_of_any_length_plays_c_on_c_3() {
    for frames in [184, 337, 600, 1024, 2048] {
        let found = hertz(&held(sine(frames), "C-3"));
        assert!(
            (found - MIDDLE_C_HZ).abs() < 0.3,
            "{frames} frames: {found} Hz"
        );
    }
}

#[test]
fn a_cycle_follows_the_note() {
    let found = hertz(&held(sine(600), "A-3"));
    assert!((found - 440.0).abs() < 0.5, "{found} Hz");
    let found = hertz(&held(sine(600), "C-2"));
    assert!((found - MIDDLE_C_HZ / 2.0).abs() < 0.3, "{found} Hz");
}

#[test]
fn a_sine_cycle_stays_a_sine_where_it_joins() {
    for (frames, note) in [(600, "C-3"), (184, "C-3"), (2048, "C-3"), (600, "C-5")] {
        let out = held(sine(frames), note);
        let found = hertz(&out);
        let rest = impurity(&out, found);
        assert!(
            rest < 0.01,
            "{frames} frames at {note}: {rest} isn't the sine"
        );
    }
}

#[test]
fn a_loop_longer_than_a_cycle_plays_as_recorded() {
    let frames = CYCLE_FRAMES as usize * 2;
    let found = hertz(&held(sine(frames), "C-5"));
    let recorded = f64::from(RATE) / frames as f64 * 4.0;
    assert!((found - recorded).abs() < 0.3, "{found} Hz, not {recorded}");
}

/// A cycle of 600 frames made at 44.1 kHz lasts 653.06 of the program's at 48 kHz, in a sound of
/// 654: it goes round at its own length, so it's in tune and still joins.
#[test]
fn a_cycle_from_a_file_at_another_rate_is_in_tune_and_joins() {
    let exact = 600.0 * 48_000.0 / 44_100.0;
    let frames: Vec<[f32; 2]> = (0..654)
        .map(|at| {
            let value = (TAU * f64::from(at) / exact).sin() as f32 * 0.5;
            [value, value]
        })
        .collect();
    let mut pool = SamplePool::default();
    pool.insert_converted(
        "s",
        SampleData { frames },
        Rates {
            file: 44_100,
            loaded: 48_000,
        },
    );
    let out = held_in(Arc::new(pool), "C-3");
    let found = hertz(&out);
    assert!((found - MIDDLE_C_HZ).abs() < 0.3, "{found} Hz");
    let rest = impurity(&out, found);
    assert!(rest < 0.01, "{rest} isn't the sine");
}

/// Only a note going round it forwards plays it as an oscillator: back and forth, a short sound
/// plays at the speed it was recorded, twice its length a turn, as any sound does.
#[test]
fn a_short_sound_played_back_and_forth_is_as_recorded() {
    let frames = 600;
    let out = played(support::pool(sine(frames)), "C-3", 2);
    let found = hertz(&out);
    // Forwards then backwards, a sine turns over each time round, so it repeats every two turns:
    // half of 80 Hz, the cycle as recorded, and nowhere near middle C.
    let recorded = f64::from(RATE) / frames as f64 / 2.0;
    assert!((found - recorded).abs() < 1.0, "{found} Hz, not {recorded}");
}
