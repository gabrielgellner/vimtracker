//! `:sample missing` (decision 500): every file the song plays that's missing, bank entries' and
//! Loopers' layers' alike, listed as Live's File Manager lists a set's, with a search of a folder
//! and every folder in it for them all by their content, as one undo step; a missing layer
//! located by hand; and a song opened with files missing saying so once.

use std::path::Path;

use ratatui::crossterm::event::KeyCode;
use vt_model::action::Action;
use vt_model::bank::{BankEntry, ContentHash, Points, Source};
use vt_model::looper::{Layer, LayerShape, Loop};
use vt_model::song::Machine;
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

fn source_of(path: &Path) -> Source {
    Source {
        path: path.display().to_string(),
        hash: ContentHash::of_file(path).unwrap(),
    }
}

/// Sample `01` playing `kick` sliced in two, `02` playing it again tuned up, `03` playing
/// `snare`, and track 2 a Looper whose two layers are `take` and `dub`.
fn song_of(app: &mut App, kick: &Path, snare: &Path, take: &Path, dub: &Path) {
    let mut first = BankEntry::of_file(kick.display().to_string(), source_of(kick).hash);
    let mut points = Points::default();
    points.reslice(&[0, 24_000]);
    first.edit.points = points;
    let mut again = first.clone();
    again.edit.play.tune = 7;
    let snared = BankEntry::of_file(snare.display().to_string(), source_of(snare).hash);
    let layer = |path: &Path, start| Layer {
        source: source_of(path),
        shape: LayerShape {
            start,
            frames: 24_000,
            joined: false,
        },
    };
    let looped = Loop {
        rate: 48_000,
        frames: 48_000,
        steps: 16,
        layers: vec![layer(take, 0), layer(dub, 24_000)],
    };
    app.services.apply(&Action::Batch(vec![
        Action::SetBankEntry {
            number: 1,
            entry: Some(first),
        },
        Action::SetBankEntry {
            number: 2,
            entry: Some(again),
        },
        Action::SetBankEntry {
            number: 3,
            entry: Some(snared),
        },
        Action::SetTrackMachine {
            track: 1,
            machine: Machine::Looper,
        },
        Action::SetLoop {
            track: 1,
            looped: Some(looped),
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

/// The open picker's rows, each its label and what it means.
fn listed(app: &App) -> Vec<(String, String)> {
    let picker = app.overlays.picker.as_ref().expect("a picker is open");
    picker
        .items()
        .iter()
        .map(|item| (item.label.clone(), item.meaning.clone()))
        .collect()
}

#[test]
fn every_missing_file_is_listed_and_a_folder_search_finds_them_all_as_one_undo_step() {
    let root = folder();
    let old = root.join("old");
    let (kick, snare, take, dub) = (
        old.join("kick.wav"),
        old.join("snare.wav"),
        old.join("take.wav"),
        old.join("dub.wav"),
    );
    second_of_wav(&kick, 96);
    second_of_wav(&snare, 50);
    second_of_wav(&take, 70);
    second_of_wav(&dub, 30);
    let (mut app, _rt) = app();
    song_of(&mut app, &kick, &snare, &take, &dub);
    let before = app.song().clone();

    // Moved to a drive of their own, two folders down and renamed; the snare is gone for good.
    let drive = root.join("drive");
    let deep = drive.join("one/two");
    std::fs::create_dir_all(&deep).unwrap();
    std::fs::rename(&kick, deep.join("kick renamed.wav")).unwrap();
    std::fs::rename(&take, drive.join("one/take.wav")).unwrap();
    std::fs::rename(&dub, deep.join("dub.wav")).unwrap();
    std::fs::remove_file(&snare).unwrap();
    // Something else on the drive with a name it might be confused by, which isn't the snare.
    second_of_wav(&drive.join("snare.wav"), 51);

    command(&mut app, "sample missing");
    assert_eq!(app.modes.mode, Mode::Picker);
    assert_eq!(
        listed(&app),
        [
            (
                "Search a folder for all 4".to_owned(),
                "by what's in each, in the folder and every folder in it".to_owned()
            ),
            ("kick.wav".to_owned(), "Sample 01, 02".to_owned()),
            ("snare.wav".to_owned(), "Sample 03".to_owned()),
            ("take.wav".to_owned(), "Track 02's loop".to_owned()),
            ("dub.wav".to_owned(), "Track 02's loop".to_owned()),
        ]
    );
    assert_eq!(
        app.services.status,
        "4 files the song plays can't be found: Enter on the first row searches a folder for \
         them, on a file chooses where it is"
    );

    // The first row chooses a folder, from the places samples are kept.
    only_samples(&mut app, &drive);
    special(&mut app, KeyCode::Enter);
    assert_eq!(app.modes.mode, Mode::Picker);
    let picker = app.overlays.picker.as_ref().unwrap();
    assert_eq!(picker.title, "Search in");
    assert!(
        picker.hint.unwrap().starts_with("l open  Enter search"),
        "{:?}",
        picker.hint
    );
    assert_eq!(explorer_rows(&app)[..2], ["v samples", "  > one"]);
    // On the place itself, the drive, rather than the folder in it.
    press(&mut app, "k");
    special(&mut app, KeyCode::Enter);
    assert_eq!(app.modes.mode, Mode::Normal);
    assert_eq!(
        app.services.status,
        "Found 3 missing files in drive; 1 still missing, which :sample missing lists"
    );

    let song = app.song();
    let first = song.bank.get(1).unwrap();
    let source = first.source().unwrap();
    assert!(
        source.path.ends_with("one/two/kick renamed.wav"),
        "{}",
        source.path
    );
    assert_eq!(
        source.hash,
        before.bank.get(1).unwrap().source().unwrap().hash
    );
    assert_eq!(
        first.edit.points,
        before.bank.get(1).unwrap().edit.points,
        "slices kept"
    );
    assert_eq!(
        song.bank.get(2).unwrap().source(),
        Some(source),
        "both entries"
    );
    assert_eq!(song.bank.get(2).unwrap().edit.play.tune, 7);
    assert_eq!(
        song.bank.get(3),
        before.bank.get(3),
        "the snare isn't the other file of its name"
    );
    let looped = song.tracks[1].looped.as_ref().unwrap();
    let was = before.tracks[1].looped.as_ref().unwrap();
    assert!(looped.layers[0].source.path.ends_with("one/take.wav"));
    assert!(looped.layers[1].source.path.ends_with("one/two/dub.wav"));
    assert_eq!(
        looped.layers[1].shape, was.layers[1].shape,
        "where it plays kept"
    );
    assert_eq!((looped.frames, looped.steps), (was.frames, was.steps));
    assert!(
        app.services
            .samples
            .id_of(&looped.layers[1].source.path)
            .is_some(),
        "loaded to play"
    );

    command(&mut app, "sample missing");
    assert_eq!(listed(&app)[0].0, "Search a folder for it");
    assert_eq!(listed(&app).len(), 2, "the snare alone");
    special(&mut app, KeyCode::Esc);

    press(&mut app, "u");
    assert_eq!(*app.song(), before, "one undo step");
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_search_typed_after_the_command_and_one_that_finds_nothing_say_so() {
    let root = folder();
    let old = root.join("old");
    let (kick, snare, take, dub) = (
        old.join("kick.wav"),
        old.join("snare.wav"),
        old.join("take.wav"),
        old.join("dub.wav"),
    );
    for (at, file) in [&kick, &snare, &take, &dub].into_iter().enumerate() {
        second_of_wav(file, 40 + at as i32);
    }
    let (mut app, _rt) = app();
    song_of(&mut app, &kick, &snare, &take, &dub);
    let empty = root.join("empty");
    std::fs::create_dir_all(&empty).unwrap();

    command(&mut app, &format!("sample missing {}", empty.display()));
    assert_eq!(app.services.status, "No file the song plays is missing");
    command(&mut app, "sample missing");
    assert_eq!(app.modes.mode, Mode::Normal, "no list to show");

    let moved = root.join("moved");
    std::fs::rename(&old, &moved).unwrap();
    command(&mut app, &format!("sample missing {}", empty.display()));
    assert_eq!(
        app.services.status,
        "None of the 4 missing files is in empty"
    );
    command(&mut app, &format!("sample missing {}", moved.display()));
    assert_eq!(
        app.services.status,
        "Found 4 missing files in moved, keeping their slices, points and edits"
    );
    command(&mut app, "sample missing");
    assert_eq!(app.services.status, "No file the song plays is missing");
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_missing_loopers_layer_is_located_from_the_list() {
    let root = folder();
    let old = root.join("old");
    let (kick, snare, take, dub) = (
        old.join("kick.wav"),
        old.join("snare.wav"),
        old.join("take.wav"),
        old.join("dub.wav"),
    );
    for (at, file) in [&kick, &snare, &take, &dub].into_iter().enumerate() {
        second_of_wav(file, 40 + at as i32);
    }
    let (mut app, _rt) = app();
    song_of(&mut app, &kick, &snare, &take, &dub);
    let before = app.song().clone();
    let elsewhere = root.join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    std::fs::rename(&dub, elsewhere.join("overdub.wav")).unwrap();

    command(&mut app, "sample missing");
    assert_eq!(
        listed(&app)[1],
        ("dub.wav".to_owned(), "Track 02's loop".to_owned())
    );
    only_samples(&mut app, &elsewhere);
    press(&mut app, "j");
    special(&mut app, KeyCode::Enter);
    assert_eq!(app.modes.mode, Mode::Picker);
    assert!(
        app.overlays
            .picker
            .as_ref()
            .unwrap()
            .hint
            .unwrap()
            .starts_with("Enter locate"),
        "the sample explorer, locating"
    );
    assert_eq!(
        app.services.status,
        "Choose the file in place of dub.wav, which is missing, for track 02's loop: everything \
         else stays"
    );
    press(&mut app, "/overdub");
    special(&mut app, KeyCode::Enter);
    assert_eq!(app.modes.mode, Mode::Normal);
    assert_eq!(
        app.services.status,
        "Track 02's loop plays overdub.wav, keeping its place in the loop"
    );
    let looped = app.song().tracks[1].looped.clone().unwrap();
    assert!(
        looped.layers[1]
            .source
            .path
            .ends_with("elsewhere/overdub.wav")
    );
    assert_eq!(
        looped.layers[0],
        before.tracks[1].looped.as_ref().unwrap().layers[0]
    );
    press(&mut app, "u");
    assert_eq!(*app.song(), before);
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_song_opened_with_files_missing_says_so_once_and_names_the_command() {
    let root = folder();
    let kick = root.join("kick.wav");
    second_of_wav(&kick, 96);
    let project = root.join("song");
    let (mut app, _rt) = app();
    command(&mut app, &format!("sample {}", kick.display()));
    command(&mut app, &format!("w {}", project.display()));
    assert!(!app.services.dirty, "{}", app.services.status);
    for file in std::fs::read_dir(project.join("samples")).unwrap() {
        std::fs::remove_file(file.unwrap().path()).unwrap();
    }

    let (mut again, _again) = crate::common::app();
    command(&mut again, &format!("e {}", project.display()));
    assert_eq!(
        again.services.status,
        "1 file the song plays is missing: :sample missing lists it and searches a folder for it"
    );
    std::fs::remove_dir_all(&root).unwrap();
}
