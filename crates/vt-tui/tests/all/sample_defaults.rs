//! Reusing a sample's edit outside its song (#278): `:sample default` keeps it as its file's
//! default in the library, `:kit save` keeps the bank's edits in a kit, and a file joining the
//! bank is seeded once from the kit's edit, else its default, else its markers, else nothing.
//! Every folder here is a test's own, never the real `~/Music/vimtracker`.

use std::path::{Path, PathBuf};

use vt_model::action::Action;
use vt_model::bank::{BankEntry, ContentHash, Loop, Points};
use vt_model::kit::{KIT_FORMAT, KitFile, save_kit, sound_of_entry};
use vt_model::riff::{Cue, Markers, with_markers};
use vt_tui::app::App;

use crate::common::*;

/// A second of a quiet tone at 48 kHz.
fn second_of_wav(path: &Path) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 48_000,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(path, spec).unwrap();
    for at in 0..48_000 {
        writer.write_sample((at % 96) as i16 * 100).unwrap();
    }
    writer.finalize().unwrap();
}

/// A second of tone with cue points at these frames, as a sliced chain from the M8 has.
fn wav_with_cues(path: &Path, frames: &[u64]) {
    second_of_wav(path);
    let markers = Markers {
        cues: frames
            .iter()
            .zip(1..)
            .map(|(&frame, id)| Cue {
                id,
                frame,
                label: None,
            })
            .collect(),
        ..Markers::default()
    };
    let bytes = with_markers(&std::fs::read(path).unwrap(), &markers).unwrap();
    std::fs::write(path, bytes).unwrap();
}

/// Every file under a folder, relative to it, in order.
fn files_under(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut folders = vec![folder.to_path_buf()];
    while let Some(next) = folders.pop() {
        for entry in std::fs::read_dir(&next).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                folders.push(path);
            } else {
                found.push(path.strip_prefix(folder).unwrap().to_path_buf());
            }
        }
    }
    found.sort();
    found
}

/// The current track's bank entry.
fn entry_of(app: &App) -> BankEntry {
    let number = app.song().tracks[app.services.cursor.track].sample();
    app.song().bank.get(number).unwrap().clone()
}

/// Points sliced in four, the third named `a`, the second a little quieter, with a loop.
fn sliced_points() -> Points {
    let mut points = Points::default();
    points.reslice(&[0, 12_000, 24_000, 36_000]);
    points.set_mark('a', 2);
    points.slices[1].over.gain_db = Some(-3.0);
    points.slices[3].over.reverse = Some(true);
    points.loop_ = Some(Loop {
        start: 24_000,
        end: 48_000,
        crossfade: 0,
    });
    points
}

/// Slice the current track's sample as [`sliced_points`] says, and play it a semitone up.
fn slice_it(app: &mut App) {
    let number = app.song().tracks[app.services.cursor.track].sample();
    let mut entry = entry_of(app);
    entry.edit.points = sliced_points();
    entry.edit.play.tune = 1;
    app.services.apply(&Action::SetBankEntry {
        number,
        entry: Some(entry),
    });
}

fn use_defaults(app: &mut App, folder: &Path) {
    app.services.settings.defaults = folder.display().to_string();
}

#[test]
fn a_sliced_break_saved_as_its_default_comes_in_sliced_wherever_it_has_moved() {
    let root = folder();
    let defaults = root.join("Music/vimtracker/defaults");
    let amen = root.join("samples/amen.wav");
    second_of_wav(&amen);

    let (mut first, _rt) = app();
    use_defaults(&mut first, &defaults);
    command(&mut first, &format!("sample {}", amen.display()));
    slice_it(&mut first);
    command(&mut first, "sample default");
    assert_eq!(
        first.services.status,
        "Sample 01's edit is amen.wav's default, with 4 slices and a loop: it comes in so when \
         it's next added, and songs already playing it keep theirs"
    );
    let hash = ContentHash::of_file(&amen).unwrap();
    assert_eq!(
        files_under(&root),
        [
            PathBuf::from(format!("Music/vimtracker/defaults/{hash}.ron")),
            PathBuf::from("samples/amen.wav"),
        ],
        "written only in the defaults folder, and nothing beside the sample"
    );

    // Another song, the same sound moved and renamed.
    let moved = root.join("elsewhere/think break.wav");
    std::fs::create_dir_all(moved.parent().unwrap()).unwrap();
    std::fs::copy(&amen, &moved).unwrap();
    let (mut second, _rt) = app();
    use_defaults(&mut second, &defaults);
    command(&mut second, &format!("sample {}", moved.display()));
    assert_eq!(
        second.services.status,
        "Track 01 plays 01 think break, loaded into the bank with 4 slices and a loop, from its \
         default: u leaves them out"
    );
    let seeded = entry_of(&second);
    assert_eq!(
        seeded.edit.points,
        sliced_points(),
        "slices, marks and their settings"
    );
    assert_eq!(seeded.edit.play.tune, 1);
    assert_eq!(
        seeded.source().unwrap().path,
        moved.canonicalize().unwrap().display().to_string(),
        "it plays the file where it is now"
    );
    press(&mut second, "u");
    assert!(entry_of(&second).edit.points.is_whole(), "u leaves it out");
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn saving_a_default_changes_no_song_already_playing_the_file() {
    let root = folder();
    let defaults = root.join("defaults");
    let amen = root.join("amen.wav");
    second_of_wav(&amen);
    let (mut playing, _rt) = app();
    use_defaults(&mut playing, &defaults);
    command(&mut playing, &format!("sample {}", amen.display()));

    let (mut saving, _rt) = app();
    use_defaults(&mut saving, &defaults);
    command(&mut saving, &format!("sample {}", amen.display()));
    slice_it(&mut saving);
    command(&mut saving, "sample default");

    assert!(entry_of(&playing).edit.points.is_whole());
    // Chosen again, it's the entry the song already has, as the song's copy wins.
    press(&mut playing, "W");
    command(&mut playing, &format!("sample {}", amen.display()));
    assert!(
        playing.services.status.ends_with("from the bank"),
        "{}",
        playing.services.status
    );
    assert!(entry_of(&playing).edit.points.is_whole());
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn sample_default_says_why_when_it_keeps_nothing() {
    let root = folder();
    let amen = root.join("amen.wav");
    second_of_wav(&amen);
    let (mut app, _rt) = app();
    command(&mut app, "sample default");
    assert_eq!(app.services.status, "Track 01 plays no sample");
    command(&mut app, &format!("sample {}", amen.display()));
    command(&mut app, "sample default");
    assert!(
        app.services
            .status
            .starts_with("There's no defaults folder"),
        "{}",
        app.services.status
    );

    let defaults = root.join("defaults");
    use_defaults(&mut app, &defaults);
    command(&mut app, "sample default");
    assert_eq!(
        app.services.status,
        "Sample 01 plays amen.wav as it is, so there's no default to keep"
    );
    assert!(!defaults.exists(), "nothing written");
    slice_it(&mut app);
    command(&mut app, "sample default");
    press(&mut app, "u");
    command(&mut app, "sample default");
    assert_eq!(
        app.services.status,
        "Sample 01 plays amen.wav as it is, so its default is taken away"
    );
    assert!(files_under(&defaults).is_empty());
    std::fs::remove_dir_all(&root).unwrap();
}

/// A kit in `folder` of one sound, `chain.wav`, carrying an edit of eight slices.
fn kit_with_an_edit(folder: &Path, chain: &Path) -> PathBuf {
    let hash = ContentHash::of_file(chain).unwrap();
    let mut entry = BankEntry::of_file(chain.display().to_string(), hash);
    entry.label = "CH".into();
    entry
        .edit
        .points
        .reslice(&(0..8).map(|at| at * 6000).collect::<Vec<_>>());
    let sound = sound_of_entry(&entry, |path: &str| PathBuf::from(path), folder, None);
    let path = folder.join("edited.ron");
    let kit = KitFile {
        format_version: KIT_FORMAT,
        sounds: vec![sound],
        ..KitFile::default()
    };
    save_kit(&path, &kit).unwrap();
    path
}

#[test]
fn a_new_entry_is_seeded_from_the_kits_edit_then_its_default_then_its_markers_then_nothing() {
    let root = folder();
    let defaults = root.join("defaults");
    let chain = root.join("drums/chain.wav");
    // Its markers: three slices.
    wav_with_cues(&chain, &[0, 16_000, 32_000]);
    let plain = root.join("drums/plain.wav");
    second_of_wav(&plain);
    let slices = |app: &App| entry_of(app).edit.points.slices.len();

    // Its default: four slices, saved from a song.
    let (mut saving, _rt) = app();
    use_defaults(&mut saving, &defaults);
    command(&mut saving, &format!("sample {}", chain.display()));
    assert_eq!(slices(&saving), 3, "its markers, with no default yet");
    slice_it(&mut saving);
    command(&mut saving, "sample default");

    // The kit's own edit comes first, as the kit's sound is, in one undo step.
    let edited = kit_with_an_edit(&root, &chain);
    let (mut app_kit, _rt) = app();
    use_defaults(&mut app_kit, &defaults);
    command(&mut app_kit, &format!("kit {} all", edited.display()));
    assert_eq!(app_kit.services.status, "Kit edited: 1 tracks");
    assert_eq!(slices(&app_kit), 8);
    assert_eq!(entry_of(&app_kit).label, "CH");

    // A kit's sound with no edit takes its default, keeping the kit's gain.
    let plain_kit = root.join("plain.ron");
    std::fs::write(
        &plain_kit,
        r#"(format_version: 1, sounds: [(path: "drums/chain.wav", gain: -2.0)])"#,
    )
    .unwrap();
    let (mut app_plain_kit, _rt) = app();
    use_defaults(&mut app_plain_kit, &defaults);
    command(
        &mut app_plain_kit,
        &format!("kit {} all", plain_kit.display()),
    );
    assert_eq!(
        app_plain_kit.services.status,
        "Kit plain: 1 tracks, 1 sound with its default: u leaves them out"
    );
    assert_eq!(entry_of(&app_plain_kit).edit.points, sliced_points());
    assert_eq!(entry_of(&app_plain_kit).edit.play.gain_db, -2.0);

    // A file on its own takes its default over its markers.
    let (mut app_default, _rt) = app();
    use_defaults(&mut app_default, &defaults);
    command(&mut app_default, &format!("sample {}", chain.display()));
    assert_eq!(entry_of(&app_default).edit.points, sliced_points());

    // With no default, its markers.
    let (mut app_markers, _rt) = app();
    command(&mut app_markers, &format!("sample {}", chain.display()));
    assert_eq!(slices(&app_markers), 3);
    assert!(
        app_markers.services.status.contains("from its markers"),
        "{}",
        app_markers.services.status
    );

    // With neither, nothing.
    let (mut app_nothing, _rt) = app();
    use_defaults(&mut app_nothing, &defaults);
    command(&mut app_nothing, &format!("sample {}", plain.display()));
    assert_eq!(
        app_nothing.services.status,
        "Track 01 plays 01 plain, loaded into the bank"
    );
    assert!(entry_of(&app_nothing).edit.points.is_whole());
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_default_that_wont_read_is_skipped_for_the_files_markers_saying_so() {
    let root = folder();
    let defaults = root.join("defaults");
    let chain = root.join("chain.wav");
    wav_with_cues(&chain, &[0, 16_000, 32_000]);
    let hash = ContentHash::of_file(&chain).unwrap();
    std::fs::create_dir_all(&defaults).unwrap();
    std::fs::write(
        defaults.join(format!("{hash}.ron")),
        "(format_version: 7, edit: ())",
    )
    .unwrap();
    let (mut app, _rt) = app();
    use_defaults(&mut app, &defaults);
    command(&mut app, &format!("sample {}", chain.display()));
    assert_eq!(entry_of(&app).edit.points.slices.len(), 3);
    assert!(
        app.services.status.contains("from its markers")
            && app.services.status.contains("is of format 7"),
        "{}",
        app.services.status
    );
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_kit_saved_from_the_bank_loads_in_another_song_with_the_same_slices() {
    let root = folder();
    let kits = root.join("kits");
    let amen = root.join("samples/amen.wav");
    second_of_wav(&amen);
    let kick = kits.join("drums/kick.wav");
    std::fs::create_dir_all(kick.parent().unwrap()).unwrap();
    wav(&kick);

    let (mut saving, _rt) = app();
    saving.services.settings.kits = vec![kits.display().to_string()];
    command(&mut saving, "kit save breaks");
    assert_eq!(
        saving.services.status,
        "The bank is empty, so there's no kit to save"
    );
    command(&mut saving, &format!("sample {}", amen.display()));
    slice_it(&mut saving);
    press(&mut saving, "W");
    command(&mut saving, &format!("sample {}", kick.display()));
    command(&mut saving, "sample tune 3");
    command(&mut saving, "kit save breaks");
    assert_eq!(
        saving.services.status,
        format!(
            "Saved the bank's 2 samples as kit breaks, in {}: :kit breaks uses it",
            kits.display()
        )
    );
    let text = std::fs::read_to_string(kits.join("breaks.ron")).unwrap();
    assert!(text.contains("format_version: 1"), "{text}");
    assert!(
        text.contains("path: \"drums/kick.wav\""),
        "relative inside the kit's folder: {text}"
    );
    assert!(text.contains("tune: 3"), "a plain sound's tune: {text}");

    command(&mut saving, "kit save breaks");
    assert_eq!(
        saving.services.status,
        "There's a kit breaks already: :kit! save breaks writes over it"
    );
    command(&mut saving, "kit! save breaks");
    assert!(saving.services.status.starts_with("Saved"));

    let (mut loading, _rt) = app();
    loading.services.settings.kits = vec![kits.display().to_string()];
    command(&mut loading, "kit breaks all");
    assert_eq!(loading.services.status, "Kit breaks: 2 tracks");
    let first = entry_of(&loading);
    assert_eq!(
        first.edit.points,
        sliced_points(),
        "the same slices and marks"
    );
    assert_eq!(first.edit.play.tune, 1);
    press(&mut loading, "W");
    assert_eq!(entry_of(&loading).edit.play.tune, 3);
    assert_eq!(
        sample_of(&loading, 1),
        Some(kick.canonicalize().unwrap().display().to_string())
    );
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_kit_from_before_kits_had_a_format_is_refused_saying_so() {
    let root = folder();
    std::fs::create_dir_all(&root).unwrap();
    let old = root.join("old.ron");
    std::fs::write(&old, r#"(sounds: [(path: "kick.wav")])"#).unwrap();
    let (mut app, _rt) = app();
    command(&mut app, &format!("kit {} all", old.display()));
    assert!(
        app.services.status.contains("no format_version")
            && app.services.status.contains("old.ron"),
        "{}",
        app.services.status
    );
    assert!(app.song().bank.is_empty());
    std::fs::remove_dir_all(&root).unwrap();
}
