//! A sampler's `Sustain` (#1246): a note goes round its sample's loop while it's held, and from
//! its end plays on out of the loop to the sample's end, under the envelope's release, as an
//! Akai's loop until release does. `Loop` stays in the loop.

use std::f64::consts::TAU;

use vt_engine::render::render_frames;
use vt_model::bank::Loop;
use vt_model::settings::{PlayMode, SettingId};
use vt_model::song::Song;

use crate::support;

const RATE: u32 = 48_000;
/// A sixteenth at the song's 120 bpm.
const STEP: usize = 6000;
const ATTACK_HZ: f64 = 200.0;
const LOOP_HZ: f64 = 800.0;
const TAIL_HZ: f64 = 400.0;
const LOOP: (u64, u64) = (2400, 4800);
const FRAMES: usize = 14_400;

/// An attack, a stretch to loop and a tail, each a tone of its own in whole cycles.
fn sound() -> Vec<[f32; 2]> {
    (0..FRAMES)
        .map(|at| {
            let hertz = match at as u64 {
                at if at < LOOP.0 => ATTACK_HZ,
                at if at < LOOP.1 => LOOP_HZ,
                _ => TAIL_HZ,
            };
            let value = (TAU * hertz * at as f64 / f64::from(RATE)).sin() as f32 * 0.5;
            [value, value]
        })
        .collect()
}

/// A note held for two steps and let go, with a release of 600 ms, on the sound looped or not.
fn song(mode: PlayMode, looped: bool) -> Song {
    let mut song = support::song(&[
        "C-3 7F --- --- ---",
        "--- -- --- --- ---",
        "OFF -- --- --- ---",
    ]);
    song.tracks[0].set_setting(SettingId::PLAY, mode as u8);
    song.tracks[0].mods[0].adsr.release_ms = 600;
    if looped {
        let mut entry = song.bank.get(1).unwrap().clone();
        entry.edit.points.loop_ = Some(Loop {
            start: LOOP.0,
            end: LOOP.1,
            crossfade: 0,
        });
        song.bank.set(1, Some(entry));
    }
    song
}

/// Its left side, for the first second.
fn rendered(song: &Song) -> Vec<f32> {
    let out = render_frames(
        support::version(song, support::pool(sound())),
        RATE,
        RATE as usize,
    );
    out.chunks(2).map(|frame| frame[0]).collect()
}

/// How often a second a stretch of it rises through zero.
fn rises(out: &[f32]) -> f64 {
    let count = (0..out.len() - 1)
        .filter(|&at| out[at] < 0.0 && out[at + 1] >= 0.0)
        .count();
    count as f64 * f64::from(RATE) / out.len() as f64
}

#[test]
fn a_sustained_note_leaves_its_loop_at_its_end_and_plays_the_tail() {
    let sustained = rendered(&song(PlayMode::Sustain, true));
    let looped = rendered(&song(PlayMode::Loop, true));
    // Held, both go round the loop.
    let held = STEP..2 * STEP - 200;
    assert_eq!(sustained[held.clone()], looped[held.clone()]);
    assert!((rises(&sustained[held]) - LOOP_HZ).abs() < 20.0);
    // Let go at the third step, `Sustain` is out of the loop within one more turn of it, and
    // into the tail; `Loop` is still going round.
    let after = 2 * STEP + (LOOP.1 - LOOP.0) as usize + 200;
    let released = after..after + 4000;
    let tail = rises(&sustained[released.clone()]);
    assert!((tail - TAIL_HZ).abs() < 20.0, "{tail}");
    let round = rises(&looped[released]);
    assert!((round - LOOP_HZ).abs() < 20.0, "{round}");
    // The tail ends where the sample does, before the release is over, and the loop doesn't.
    let over = 2 * STEP + FRAMES..2 * STEP + FRAMES + 4000;
    assert!(
        sustained[over.clone()]
            .iter()
            .all(|value| value.abs() < 1e-4)
    );
    assert!(looped[over].iter().any(|value| value.abs() > 1e-3));
}

#[test]
fn a_loop_that_reaches_the_end_goes_on_round_when_a_sustained_note_is_let_go() {
    // With no loop of its own, all of it is the loop, and there's no tail to play.
    let sustained = rendered(&song(PlayMode::Sustain, false));
    let looped = rendered(&song(PlayMode::Loop, false));
    assert_eq!(sustained, looped);
    let released = 2 * STEP + 1000..2 * STEP + FRAMES;
    assert!(sustained[released].iter().any(|value| value.abs() > 1e-3));
}
