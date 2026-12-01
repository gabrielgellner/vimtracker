//! A sampler plays the bank entry its `Sample` is on as each note starts: the track's own, or a
//! step's `SMP` lock, as Elektron's sample locks do, with each entry's own gain and tune.

use std::sync::Arc;

use vt_engine::published::Published;
use vt_engine::render::render_frames;
use vt_model::bank::{BankEntry, ContentHash, PlayParams};
use vt_model::lfo::{Lfo, Rate, Shape};
use vt_model::modulation::ModSlot;
use vt_model::sample::SampleData;
use vt_model::samples::SamplePool;
use vt_model::settings::SettingId;
use vt_model::song::Song;

const RATE: u32 = 48_000;
/// 6000 frames per step at 120 BPM.
const STEP: usize = 6000;
/// Long enough to outlast any note here.
const LENGTH: usize = RATE as usize * 4;

/// Files at a steady level each, and a ramp from silence up, by name.
fn pool() -> Arc<SamplePool> {
    let mut pool = SamplePool::default();
    for (name, level) in [("quiet", 0.25), ("loud", 0.5), ("louder", 0.75)] {
        let frames = vec![[level, level]; LENGTH];
        pool.insert(name, SampleData { frames });
    }
    let ramp = (0..LENGTH)
        .map(|at| at as f32 / LENGTH as f32)
        .map(|value| [value, value])
        .collect();
    pool.insert("ramp", SampleData { frames: ramp });
    Arc::new(pool)
}

/// The bank: `01` quiet, `02` loud, `03` louder and `04` the ramp, with nothing at `05`.
fn bank(song: &mut Song) {
    for (number, name) in [(1, "quiet"), (2, "loud"), (3, "louder"), (4, "ramp")] {
        song.bank
            .set(number, Some(BankEntry::of_file(name, ContentHash::UNKNOWN)));
    }
}

/// One track on bank entry `sample`, playing these rows, with notes that start and stop at once.
fn song(sample: u8, rows: &[&str]) -> Song {
    let mut song = Song::new(1);
    song.limiter = false;
    bank(&mut song);
    let track = &mut song.tracks[0];
    track.set_setting(SettingId::SAMPLE, sample);
    track.mods[0].adsr.attack_ms = 0;
    track.mods[0].adsr.release_ms = 0;
    let phrase = Arc::make_mut(track.phrases.get_mut(&0).unwrap());
    for (at, text) in rows.iter().enumerate() {
        *phrase.step_mut(at).unwrap() = text.parse().unwrap();
    }
    song
}

fn render(song: Song, frames: usize) -> Vec<f32> {
    render_frames(
        Arc::new(Published::new(Arc::new(song), pool())),
        RATE,
        frames,
    )
}

/// The left channel's level partway into a step, once a new note's fade-in has passed.
fn on_step(out: &[f32], step: usize) -> f32 {
    out[(step * STEP + STEP / 2) * 2].abs()
}

fn close(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() < expected.abs() * 0.01 + 1e-6,
        "{actual} and {expected}"
    );
}

#[test]
fn a_step_locks_another_sample_for_its_note_and_the_next_goes_back() {
    let out = render(
        song(
            1,
            &[
                "C-3 -- --- --- ---",
                "C-3 -- sampler.sample:02 --- ---",
                "C-3 -- --- --- ---",
            ],
        ),
        STEP * 3,
    );
    let quiet = on_step(&out, 0);
    assert!(quiet > 0.0);
    close(on_step(&out, 1), quiet * 2.0);
    close(on_step(&out, 2), quiet);
}

#[test]
fn a_held_sample_lock_stays_for_the_notes_after_it() {
    let out = render(
        song(
            1,
            &[
                "C-3 -- --- --- ---",
                "C-3 -- sampler.sample:03h --- ---",
                "C-3 -- --- --- ---",
            ],
        ),
        STEP * 3,
    );
    let quiet = on_step(&out, 0);
    close(on_step(&out, 1), quiet * 3.0);
    close(on_step(&out, 2), quiet * 3.0);
}

#[test]
fn a_lock_without_a_note_leaves_the_sounding_note_and_ends_with_the_next() {
    // As any lock does: it lasts until the next note, which brings back the track's own, and a
    // note keeps the sample it started with.
    let out = render(
        song(
            1,
            &[
                "C-3 -- --- --- ---",
                "--- -- sampler.sample:02 --- ---",
                "C-3 -- --- --- ---",
                "C-3 -- --- --- ---",
            ],
        ),
        STEP * 4,
    );
    let quiet = on_step(&out, 0);
    close(on_step(&out, 1), quiet);
    close(on_step(&out, 2), quiet);
    let held = render(
        song(
            1,
            &[
                "C-3 -- --- --- ---",
                "--- -- sampler.sample:02h --- ---",
                "C-3 -- --- --- ---",
            ],
        ),
        STEP * 3,
    );
    close(on_step(&held, 2), quiet * 2.0);
}

#[test]
fn off_and_a_number_with_nothing_in_it_are_silent() {
    let out = render(
        song(
            2,
            &[
                "C-3 -- sampler.sample:00 --- ---",
                "C-3 -- sampler.sample:05 --- ---",
                "C-3 -- --- --- ---",
            ],
        ),
        STEP * 3,
    );
    assert_eq!(on_step(&out, 0), 0.0);
    assert_eq!(on_step(&out, 1), 0.0);
    assert!(on_step(&out, 2) > 0.0);
    let new_track = render(song(0, &["C-3 -- --- --- ---"]), STEP);
    assert!(
        new_track.iter().all(|value| *value == 0.0),
        "a new track, at 00, plays nothing"
    );
}

#[test]
fn two_tracks_play_one_entry_and_each_locks_its_own() {
    let mut song = song(1, &["C-3 -- sampler.sample:02 --- ---"]);
    song.add_track();
    song.tracks[1].set_setting(SettingId::SAMPLE, 1);
    let phrase = Arc::make_mut(song.tracks[1].phrases.get_mut(&0).unwrap());
    *phrase.step_mut(0).unwrap() = "C-3 -- --- --- ---".parse().unwrap();
    // Panned apart, so each channel is one track's.
    song.tracks[0].pan = 0x00;
    song.tracks[1].pan = 0xFF;
    song.tracks[1].mods[0].adsr.attack_ms = 0;
    let out = render(song, STEP);
    let (left, right) = (out[STEP], out[STEP + 1]);
    close(left, right * 2.0);
}

#[test]
fn an_entrys_gain_and_tune_are_its_own_on_any_track() {
    let plain = render(song(4, &["C-3 -- --- --- ---"]), STEP);
    let mut tuned = song(4, &["C-3 -- --- --- ---"]);
    let ramp = BankEntry {
        edit: vt_model::bank::SampleEdit {
            play: PlayParams {
                gain_db: -6.0,
                tune: 12,
                ..PlayParams::default()
            },
            ..tuned.bank.get(4).unwrap().edit.clone()
        },
        ..tuned.bank.get(4).unwrap().clone()
    };
    tuned.bank.set(4, Some(ramp));
    let tuned = render(tuned, STEP);
    // An octave up reads the ramp twice as fast, and -6 dB is about half as loud.
    let at = STEP / 2 * 2;
    let ratio = tuned[at] / plain[at];
    assert!((ratio - 2.0 * 0.501).abs() < 0.01, "{ratio}");
}

#[test]
fn an_lfo_on_sample_moves_which_entry_a_note_starts_with() {
    let mut moved = song(2, &["--- -- --- --- ---", "C-3 -- --- --- ---"]);
    moved.tracks[0].mods[3] = ModSlot::lfo(
        Some(SettingId::SAMPLE),
        Lfo {
            shape: Shape::Square,
            rate: Rate::Note(960 * 8),
            ..Lfo::default()
        },
    )
    .with_depth(0x01);
    let out = render(moved, STEP * 2);
    let heard = on_step(&out, 1);
    let quiet = render(song(1, &["C-3 -- --- --- ---"]), STEP);
    let quiet = on_step(&quiet, 0);
    assert!(
        (heard - quiet).abs() < 1e-3 || (heard - quiet * 3.0).abs() < 1e-3,
        "a whole entry either way of 02: {heard}, against {quiet} for 01"
    );
}

/// Entry `04`, the ramp, frozen through an empty chain with this tail.
fn frozen(song: &mut Song, tail_ms: u32) -> vt_model::recipe::RenderKey {
    let mut entry = song.bank.get(4).unwrap().clone();
    entry.edit.recipe.steps = vec![vt_model::recipe::Step::Freeze {
        chain: vec![vt_model::insert::Insert::Empty],
        range: None,
        tail_ms,
        reverse: vt_model::recipe::Reverse::Off,
    }];
    song.bank.set(4, Some(entry.clone()));
    vt_engine::published::render_key(song, 4, &entry).unwrap()
}

#[test]
fn a_pending_render_plays_the_previous_render_and_then_the_dry_sound() {
    use vt_model::samples::Rates;
    let mut song = song(4, &["C-3 -- --- --- ---"]);
    let first = frozen(&mut song, 10);
    let mut pool = SamplePool::clone(&pool());
    let render = Arc::new(SampleData {
        frames: vec![[0.9, 0.9]; LENGTH],
    });
    let id = pool.insert_render(first, render, Rates::SAME, 1.0);
    let pool = Arc::new(pool);
    let dry = pool.id_of("ramp").unwrap();
    let rendered = Published::new(Arc::new(song.clone()), Arc::clone(&pool));
    let playing = rendered.bank[4].as_ref().unwrap();
    assert_eq!(
        (playing.sample, playing.render, playing.pending),
        (id, Some(first), false)
    );
    // A new recipe whose render isn't in yet: the previous render plays, pending.
    let second = frozen(&mut song, 20);
    assert_ne!(first, second);
    let after = Published::after(Arc::new(song.clone()), Arc::clone(&pool), Some(&rendered));
    let playing = after.bank[4].as_ref().unwrap();
    assert_eq!(
        (playing.sample, playing.render, playing.pending),
        (id, Some(first), true)
    );
    let heard = render_frames(Arc::new(after), RATE, STEP);
    assert!((heard[STEP] - 0.9).abs() < 0.01, "{}", heard[STEP]);
    // With no render before it, the dry sound plays, pending.
    let fresh = Published::new(Arc::new(song), Arc::clone(&pool));
    let playing = fresh.bank[4].as_ref().unwrap();
    assert_eq!(
        (playing.sample, playing.render, playing.pending),
        (dry, None, true)
    );
}

#[test]
fn a_render_let_go_of_leaves_its_id_empty_for_good() {
    use vt_model::samples::Rates;
    let mut song = song(4, &["C-3 -- --- --- ---"]);
    let key = frozen(&mut song, 10);
    let mut pool = SamplePool::clone(&pool());
    let data = Arc::new(SampleData {
        frames: vec![[0.5; 2]; 10],
    });
    let id = pool.insert_render(key, data, Rates::SAME, 1.0);
    let kept = Published::new(Arc::new(song.clone()), Arc::new(pool.clone()));
    assert!(pool.drop_render(key));
    assert!(pool.sound(id).is_none() && pool.render(key).is_none());
    assert_eq!(
        pool.insert("another", SampleData { frames: vec![] }),
        id + 1
    );
    // The version before still holds it for any voice playing it.
    assert!(kept.samples.sound(id).is_some());
    let after = Published::after(Arc::new(song), Arc::new(pool), Some(&kept));
    assert_eq!(
        after.bank[4].as_ref().unwrap().render,
        None,
        "dry, until it's rendered again"
    );
}
