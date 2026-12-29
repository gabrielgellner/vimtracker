//! A sampler track's own loop, `Loop`, a step's `SLP` (#1244): where in what plays a looping note
//! goes back to, as an Elektron's `LOOP` is beside its `STRT` and `LEN`.

use std::f64::consts::TAU;

use vt_engine::render::render_frames;
use vt_model::settings::SettingId;

use crate::support;

const RATE: u32 = 48_000;
/// A tenth of a second: a low tone for its first half and one four times as high for its second.
const FRAMES: usize = 4800;
const LOW_HZ: f64 = 200.0;
const HIGH_HZ: f64 = 800.0;

fn two_tones() -> Vec<[f32; 2]> {
    (0..FRAMES)
        .map(|at| {
            let hertz = if at < FRAMES / 2 { LOW_HZ } else { HIGH_HZ };
            let value = (TAU * hertz * at as f64 / f64::from(RATE)).sin() as f32 * 0.5;
            [value, value]
        })
        .collect()
}

/// How often a second the held note rises through zero, from 150 ms in, once it's gone through
/// the sample and is going round, for 400 ms.
fn rises(row: &str, set: &[(SettingId, u8)]) -> f64 {
    let mut song = support::song(&[row]);
    song.tracks[0].set_setting(SettingId::PLAY, 1);
    for (id, value) in set {
        song.tracks[0].set_setting(*id, *value);
    }
    song.millibpm = 30_000;
    let frames = RATE as usize * 55 / 100;
    let out = render_frames(
        support::version(&song, support::pool(two_tones())),
        RATE,
        frames,
    );
    let left: Vec<f32> = out
        .chunks(2)
        .skip(RATE as usize * 15 / 100)
        .map(|frame| frame[0])
        .collect();
    let count = (0..left.len() - 1)
        .filter(|&at| left[at] < 0.0 && left[at + 1] >= 0.0)
        .count();
    count as f64 * f64::from(RATE) / left.len() as f64
}

#[test]
fn a_looping_note_goes_back_to_the_tracks_loop() {
    let plain = "C-3 7F --- --- ---";
    // Round all of it, half the time on each tone.
    let whole = rises(plain, &[]);
    assert!((whole - (LOW_HZ + HIGH_HZ) / 2.0).abs() < 15.0, "{whole}");
    // From half way, only the high one is left once it's gone through.
    let half = rises(plain, &[(SettingId::SAMPLE_LOOP, 0x80)]);
    assert!((half - HIGH_HZ).abs() < 15.0, "{half}");
    // It's a share of what plays: of the first half, its last quarter is the low tone.
    let cut = [
        (SettingId::SAMPLE_LENGTH, 0x80),
        (SettingId::SAMPLE_LOOP, 0xC0),
    ];
    // The loop isn't a whole number of the tone's cycles, so each join adds a rise or so.
    let low = rises(plain, &cut);
    assert!((LOW_HZ..LOW_HZ * 1.3).contains(&low), "{low}");
}

#[test]
fn a_step_locks_the_loop() {
    let locked = rises("C-3 7F sampler.loop:80 --- ---", &[]);
    assert!((locked - HIGH_HZ).abs() < 15.0, "{locked}");
}

#[test]
fn a_note_played_once_takes_no_notice_of_it() {
    let mut song = support::song(&["C-3 7F --- --- ---"]);
    song.tracks[0].set_setting(SettingId::SAMPLE_LOOP, 0x80);
    song.millibpm = 30_000;
    let out = render_frames(
        support::version(&song, support::pool(two_tones())),
        RATE,
        RATE as usize / 2,
    );
    let after = &out[(FRAMES + 200) * 2..];
    assert!(after.iter().all(|value| value.abs() < 1e-4), "it ended");
}
