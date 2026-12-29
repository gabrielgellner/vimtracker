//! A sampler's `Keys` on `Slices` (#1245): a note's pitch chooses its slice, a slice a semitone up
//! from `C-3`, and each plays as recorded, as Simpler's Slice mode and tracker-ce's Beat Slice put
//! a slice on each key.

use std::f64::consts::TAU;

use vt_engine::render::render_frames;
use vt_model::settings::SettingId;
use vt_model::song::Song;

use crate::support;

const RATE: u32 = 48_000;
/// A sixteenth at the song's 120 bpm.
const STEP: usize = 6000;
/// Four slices of a step each, each a tone of its own in whole cycles.
const TONES: [f64; 4] = [200.0, 400.0, 800.0, 1600.0];

fn sound() -> Vec<[f32; 2]> {
    (0..STEP * TONES.len())
        .map(|at| {
            let value = (TAU * TONES[at / STEP] * at as f64 / f64::from(RATE)).sin() as f32 * 0.5;
            [value, value]
        })
        .collect()
}

/// These notes, a step each, on the sound cut into its four slices, with `Keys` on `Slices` or
/// not and the track's `Slice` on this one.
fn song(notes: &[&str], keys: bool, slice: u8) -> Song {
    let rows: Vec<String> = notes
        .iter()
        .map(|note| format!("{note} 7F --- --- ---"))
        .collect();
    let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
    let mut song = support::song(&rows);
    let mut entry = song.bank.get(1).unwrap().clone();
    let starts: Vec<u64> = (0..TONES.len()).map(|at| (at * STEP) as u64).collect();
    entry.edit.points.reslice(&starts);
    song.bank.set(1, Some(entry));
    song.tracks[0].set_setting(SettingId::SLICE_KEYS, u8::from(keys));
    song.tracks[0].set_setting(SettingId::SLICE, slice);
    song
}

/// The tone heard in each step, from how often its middle rises through zero.
fn heard(song: &Song, steps: usize) -> Vec<f64> {
    let out = render_frames(
        support::version(song, support::pool(sound())),
        RATE,
        steps * STEP,
    );
    let left: Vec<f32> = out.chunks(2).map(|frame| frame[0]).collect();
    (0..steps)
        .map(|step| {
            let part = &left[step * STEP + 600..(step + 1) * STEP - 600];
            let count = (0..part.len() - 1)
                .filter(|&at| part[at] < 0.0 && part[at + 1] >= 0.0)
                .count();
            count as f64 * f64::from(RATE) / part.len() as f64
        })
        .collect()
}

fn near(heard: &[f64], wanted: &[f64]) {
    assert_eq!(heard.len(), wanted.len());
    for (step, (heard, wanted)) in heard.iter().zip(wanted).enumerate() {
        assert!(
            // Counted over a tenth of a second, so to 10 Hz: the tones are an octave apart.
            (heard - wanted).abs() < 12.0 + wanted * 0.01,
            "step {step}: {heard} Hz, not {wanted}"
        );
    }
}

#[test]
fn each_note_from_c_3_plays_the_next_slice_as_recorded() {
    let notes = ["C-3", "D-3", "C#3", "D#3"];
    near(
        &heard(&song(&notes, true, 0), 4),
        &[TONES[0], TONES[2], TONES[1], TONES[3]],
    );
    // With `Keys` on `Chromatic`, as a track starts, each plays the track's slice at the note's pitch.
    let semitone = 2_f64.powf(1.0 / 12.0);
    near(
        &heard(&song(&notes, false, 0), 4),
        &[
            TONES[0],
            TONES[0] * semitone.powi(2),
            TONES[0] * semitone,
            TONES[0] * semitone.powi(3),
        ],
    );
}

#[test]
fn the_notes_count_from_the_tracks_slice_and_stop_at_the_first_and_the_last() {
    // From slice `01`, `C-3` is the second, a note below it the first and no lower, and a note
    // far above the last, as a slice past the last is.
    let notes = ["C-3", "B-2", "A-2", "C-4"];
    near(
        &heard(&song(&notes, true, 1), 4),
        &[TONES[1], TONES[0], TONES[0], TONES[3]],
    );
}

#[test]
fn a_slice_locked_on_a_row_is_where_that_rows_note_counts_from() {
    let mut song = song(&["C-3", "C-3", "C#3"], true, 0);
    let phrase = std::sync::Arc::make_mut(song.tracks[0].phrases.get_mut(&0).unwrap());
    *phrase.step_mut(1).unwrap() = "C-3 7F sampler.slice:02 --- ---".parse().unwrap();
    *phrase.step_mut(2).unwrap() = "C#3 7F sampler.slice:02 --- ---".parse().unwrap();
    near(&heard(&song, 3), &[TONES[0], TONES[2], TONES[3]]);
}
