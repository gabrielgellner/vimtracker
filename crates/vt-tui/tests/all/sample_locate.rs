//! `:sample locate` (#1183): pointing a bank entry at another file, chosen in the explorer or
//! typed, keeps its slices, points and edits, as Live's File Manager's Locate does; a file of
//! other content is taken too, with a warning, and `u` takes it back.

use std::path::Path;

use ratatui::crossterm::event::KeyCode;
use vt_model::action::Action;
use vt_model::bank::{BankEntry, ContentHash, Points};
use vt_tui::app::App;
use vt_tui::input::mode::Mode;
use vt_tui::services::config::Settings;

use crate::common::*;

/// A second of a quiet tone at 48 kHz, its pitch from `period`, so two periods are two files.
fn second_of_wav(path: &Path, period: i32) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 48_000,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(path, spec).unwrap();
    for at in 0..48_000 {
        writer.write_sample((at % period) as i16 * 100).unwrap();
    }
    writer.finalize().unwrap();
}

fn entry_of(app: &App) -> BankEntry {
    app.song().bank.get(1).unwrap().clone()
}

/// Sample `01` sliced in four, the third named `a`, played a semitone up, and a second entry,
/// `02`, playing the same file a fifth up, as a kit tunes one file twice.
fn sliced_twice(app: &mut App, file: &Path) {
    command(app, &format!("sample {}", file.display()));
    let mut entry = entry_of(app);
    let mut points = Points::default();
    points.reslice(&[0, 12_000, 24_000, 36_000]);
    points.set_mark('a', 2);
    entry.edit.points = points;
    entry.edit.play.tune = 1;
    let mut fifth = entry.clone();
    fifth.edit.play.tune = 7;
    app.services.apply(&Action::Batch(vec![
        Action::SetBankEntry {
            number: 1,
            entry: Some(entry),
        },
        Action::SetBankEntry {
            number: 2,
            entry: Some(fifth),
        },
    ]));
}

fn only_samples(app: &mut App, folder: &Path) {
    app.services.settings = Settings {
        kits: Vec::new(),
        samples: vec![folder.display().to_string()],
        presets: String::new(),
        defaults: String::new(),
        describe: false,
        ..Settings::none()
    };
}

#[test]
fn a_missing_file_chosen_in_the_explorer_keeps_its_slices_and_every_entry_playing_it_follows() {
    let root = folder();
    let was = root.join("old/amen.wav");
    second_of_wav(&was, 96);
    let (mut app, _rt) = app();
    sliced_twice(&mut app, &was);
    let before = entry_of(&app);
    let hash = before.source().unwrap().hash;

    let moved = root.join("moved/amen renamed.wav");
    std::fs::create_dir_all(moved.parent().unwrap()).unwrap();
    std::fs::rename(&was, &moved).unwrap();
    only_samples(&mut app, &root.join("moved"));
    command(&mut app, "sample locate");
    assert_eq!(app.modes.mode, Mode::Picker);
    let picker = app.overlays.picker.as_ref().unwrap();
    assert!(
        picker.hint.unwrap().starts_with("Enter locate"),
        "{:?}",
        picker.hint
    );
    assert_eq!(
        app.services.status,
        "Choose the file sample 01 plays in place of amen.wav, which is missing: its slices, \
         points and edits stay"
    );
    assert_eq!(
        explorer_rows(&app)[..2],
        ["v samples", "    amen renamed.wav"]
    );
    press(&mut app, "/renamed");
    special(&mut app, KeyCode::Enter);
    assert_eq!(app.modes.mode, Mode::Normal);
    assert_eq!(
        app.services.status,
        "Sample 01 and 1 other entry play amen renamed.wav, keeping their slices, points and edits"
    );

    let after = entry_of(&app);
    let source = after.source().unwrap();
    assert!(
        source.path.ends_with("moved/amen renamed.wav"),
        "{}",
        source.path
    );
    assert_eq!(source.hash, hash, "the same content");
    assert_eq!(after.edit.points, before.edit.points);
    assert_eq!(after.edit.play, before.edit.play);
    assert_eq!(after.name, before.name);
    let other = app.song().bank.get(2).unwrap();
    assert_eq!(
        other.source(),
        Some(source),
        "the other entry playing it follows"
    );
    assert_eq!(other.edit.play.tune, 7);
    assert_eq!(
        app.song().tracks[0].sample(),
        1,
        "the track plays what it did"
    );

    press(&mut app, "u");
    assert_eq!(entry_of(&app), before, "one undo step");
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_file_of_other_content_is_taken_with_a_warning() {
    let root = folder();
    let was = root.join("amen.wav");
    second_of_wav(&was, 96);
    let other = root.join("think.wav");
    second_of_wav(&other, 50);
    let (mut app, _rt) = app();
    sliced_twice(&mut app, &was);
    let before = entry_of(&app);

    command(&mut app, &format!("sample locate {}", other.display()));
    assert_eq!(
        app.services.status,
        "Sample 01 and 1 other entry play think.wav, which isn't the file they were made from: \
         their slices and points may not fit it, and u takes it back"
    );
    let after = entry_of(&app);
    let source = after.source().unwrap();
    assert!(source.path.ends_with("think.wav"), "{}", source.path);
    assert_eq!(
        source.hash,
        ContentHash::of_file(&other).unwrap(),
        "the new file's content, so loading the song doesn't say it's changed"
    );
    assert_eq!(after.edit.points, before.edit.points);
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn locate_says_why_with_no_sample_to_point_elsewhere() {
    let (mut app, _rt) = app();
    command(&mut app, "sample locate");
    assert_eq!(app.modes.mode, Mode::Normal);
    assert_eq!(app.services.status, "Track 01 plays no sample");
}
