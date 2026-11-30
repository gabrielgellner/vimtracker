//! Kit files: what they say about a kit and each of its sounds, and what they refuse.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use vt_model::bank::{BankEntry, ContentHash, Loop};
use vt_model::kit::{KIT_FORMAT, KitFile, SoundFile, load_kit, save_kit, sound_of_entry};

#[test]
fn a_kit_without_its_format_or_of_another_is_refused_saying_so() {
    let old = kit(r#"(sounds: [(path: "a.wav")])"#);
    let error = load_kit(&old).unwrap_err().to_string();
    assert!(
        error.contains("808 Core.ron") && error.contains("no format_version"),
        "{error}"
    );
    assert!(
        error.contains(":kit save"),
        "says how to make it again: {error}"
    );
    // A later format, with a field this one doesn't know, says which format, not the field.
    let later = kit(r#"(format_version: 2, sounds: [(path: "a.wav", pads: 4)])"#);
    let error = load_kit(&later).unwrap_err().to_string();
    assert!(
        error.contains("format 2") && error.contains("reads format 1"),
        "{error}"
    );
    assert!(!error.contains("pads"), "{error}");
}

/// An entry over `breaks/amen.wav` in `folder`, sliced in four with a mark, a slice's own gain
/// and a loop, and played reversed and quieter.
fn sliced_entry(folder: &Path) -> BankEntry {
    let mut entry = BankEntry::of_file(
        folder.join("breaks/amen.wav").display().to_string(),
        ContentHash(7),
    );
    entry.label = "AM".into();
    entry.name = "Amen".into();
    entry.edit.points.reslice(&[0, 100, 200, 300]);
    entry.edit.points.set_mark('a', 2);
    entry.edit.points.slices[1].over.gain_db = Some(-3.0);
    entry.edit.points.loop_ = Some(Loop {
        start: 100,
        end: 300,
        crossfade: 0,
    });
    entry.edit.play.gain_db = -1.5;
    entry.edit.play.reverse = true;
    entry
}

#[test]
fn a_sound_carries_its_entrys_edit_with_paths_relative_to_the_kit() {
    let path = kit("()");
    let folder = path.parent().unwrap();
    let entry = sliced_entry(folder);
    let sound = sound_of_entry(&entry, |path: &str| PathBuf::from(path), folder, Some(3));
    assert_eq!(sound.path, "breaks/amen.wav");
    assert_eq!((sound.gain, sound.tune), (0.0, 0), "they're in its edit");
    assert_eq!(sound.choke, Some(3));
    let edit = sound.edit.clone().unwrap();
    assert_eq!(edit.timeline.segments[0].source.path, "breaks/amen.wav");
    assert_eq!(edit.points, entry.edit.points);

    let file = KitFile {
        format_version: KIT_FORMAT,
        sounds: vec![sound],
        ..KitFile::default()
    };
    save_kit(&path, &file).unwrap();
    let loaded = load_kit(&path).unwrap();
    let read = &loaded.sounds[0];
    assert_eq!(read.label, "AM");
    assert_eq!(read.name, "Amen");
    assert_eq!(read.path, folder.join("breaks/amen.wav"));
    assert_eq!(read.play(), entry.edit.play);
    let read_edit = read.edit.as_ref().unwrap();
    assert_eq!(
        read_edit.timeline.segments[0].source.path,
        folder.join("breaks/amen.wav").display().to_string(),
        "found from the kit's folder"
    );
    assert_eq!(
        read_edit.points, entry.edit.points,
        "slices, marks and loop"
    );
    assert_eq!(read_edit.play, entry.edit.play);
}

#[test]
fn an_entry_with_only_a_gain_and_tune_is_saved_as_a_plain_sound() {
    let path = kit("()");
    let folder = path.parent().unwrap();
    let mut entry = BankEntry::of_file("/elsewhere/kick.wav", ContentHash(9));
    entry.edit.play.gain_db = 2.0;
    entry.edit.play.tune = -5;
    let sound = sound_of_entry(&entry, |path: &str| PathBuf::from(path), folder, None);
    assert_eq!(sound.edit, None);
    assert_eq!((sound.gain, sound.tune), (2.0, -5));
    assert_eq!(
        sound.path, "/elsewhere/kick.wav",
        "outside the kit's folder"
    );
    assert_eq!(sound.name, "", "its file's name");
}

#[test]
fn a_sounds_gain_or_tune_beside_its_edit_is_refused() {
    let edit = ron::to_string(&sliced_entry(Path::new("")).edit).unwrap();
    let path = kit(&format!(
        "(format_version: 1, sounds: [(label: \"AM\", path: \"amen.wav\", gain: 2.0, edit: Some({edit}))])"
    ));
    let error = load_kit(&path).unwrap_err().to_string();
    assert!(
        error.contains("AM: its gain and tune go in its edit"),
        "{error}"
    );
}

fn kit(text: &str) -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let folder = std::env::temp_dir().join(format!(
        "vt-kit-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join("808 Core.ron");
    fs::write(&path, text).unwrap();
    path
}

#[test]
fn a_kit_says_where_it_came_from_and_what_each_sound_is() {
    let path = kit(r#"(
        format_version: 1,
        name: "808 Core Kit",
        source: "Ableton Core Library",
        category: "Drum Machines",
        sounds: [
            (label: "bd", name: "Bass Drum 808", path: "Kick/Kick 808 Tone1.wav",
             variants: ["Kick/Kick 808 Tone5.wav"],
             layers: ["Kick/Soft.wav", "/library/Kick/Hard.wav"],
             choke: None, gain: -3.5, tune: -12),
            (label: "CH", name: "Closed Hat", path: "~/hats/closed.wav", choke: Some(1)),
            (label: "OH", name: "Open Hat", path: "hats/open.wav", choke: Some(1), tune: 2),
        ],
    )"#);
    let folder = path.parent().unwrap();
    let home = PathBuf::from(std::env::var_os("HOME").unwrap());
    let kit = load_kit(&path).unwrap();
    assert_eq!(kit.name, "808 Core Kit");
    assert_eq!(kit.source, "Ableton Core Library");
    assert_eq!(kit.category, "Drum Machines");
    let [bd, ch, oh] = &kit.sounds[..] else {
        panic!("three sounds, not {}", kit.sounds.len());
    };
    assert_eq!(bd.label, "BD");
    assert_eq!(bd.name, "Bass Drum 808");
    assert_eq!(bd.path, folder.join("Kick/Kick 808 Tone1.wav"));
    assert_eq!(bd.variants, [folder.join("Kick/Kick 808 Tone5.wav")]);
    assert_eq!(
        bd.layers,
        [
            folder.join("Kick/Soft.wav"),
            Path::new("/library/Kick/Hard.wav").to_owned()
        ]
    );
    assert_eq!((bd.choke, bd.gain, bd.tune), (None, -3.5, -12));
    assert_eq!(ch.path, home.join("hats/closed.wav"));
    assert_eq!((ch.choke, ch.gain, ch.tune), (Some(1), 0.0, 0));
    assert_eq!((oh.choke, oh.tune), (Some(1), 2));
}

#[test]
fn a_label_and_a_path_are_enough() {
    let path = kit(
        r#"(format_version: 1, sounds: [(label: "BD", path: "kick.wav"), (path: "fx/zap.wav")])"#,
    );
    let kit = load_kit(&path).unwrap();
    assert_eq!(kit.name, "808 Core", "the file's name");
    assert_eq!((kit.source.as_str(), kit.category.as_str()), ("", ""));
    assert_eq!(kit.sounds[0].name, "kick");
    assert_eq!(kit.sounds[1].label, "");
    assert_eq!(kit.sounds[1].name, "zap");
    assert!(kit.sounds.iter().all(|s| s.variants.is_empty()
        && s.layers.is_empty()
        && s.choke.is_none()
        && s.gain == 0.0
        && s.tune == 0));
}

#[test]
fn a_sound_out_of_range_is_refused_by_its_label_or_path() {
    for (sound, expected) in [
        (
            r#"(label: "OH", path: "a.wav", choke: Some(0))"#,
            "OH: choke group 0",
        ),
        (
            r#"(label: "OH", path: "a.wav", choke: Some(17))"#,
            "OH: choke group 17",
        ),
        (r#"(path: "a.wav", tune: 49)"#, "a.wav: tune 49"),
        (r#"(label: "BD", path: "a.wav", tune: -49)"#, "BD: tune -49"),
        (r#"(label: "B", path: "a.wav")"#, "\"B\" can't be a name"),
        (r#"(label: "BD", path: "a.wav", pitch: 2)"#, "pitch"),
    ] {
        let path = kit(&format!("(format_version: 1, sounds: [{sound}])"));
        let error = load_kit(&path).unwrap_err().to_string();
        assert!(error.contains(expected), "{sound}: {error}");
        assert!(error.contains("808 Core.ron"), "{error}");
    }
    let path = kit(r#"(format_version: 1, sounds: [(path: "a.wav", choke: Some(16), tune: 48)])"#);
    assert!(load_kit(&path).is_ok(), "the ends are allowed");
}

#[test]
fn a_kit_file_writes_only_what_it_says_and_reads_back() {
    let file = KitFile {
        format_version: 1,
        name: "909".into(),
        source: "Ableton Core Library".into(),
        category: String::new(),
        sounds: vec![
            SoundFile {
                label: "CH".into(),
                path: "/909/Hihat Closed 909.wav".into(),
                choke: Some(1),
                ..SoundFile::default()
            },
            SoundFile {
                path: "/909/Kick 909 1.wav".into(),
                variants: vec!["/909/Kick 909 2.wav".into()],
                gain: 1.5,
                tune: -2,
                ..SoundFile::default()
            },
        ],
    };
    let text = ron::to_string(&file).unwrap();
    assert!(
        !text.contains("category") && !text.contains("layers"),
        "{text}"
    );
    assert_eq!(ron::from_str::<KitFile>(&text).unwrap(), file);
}

#[test]
fn a_sounds_gain_and_tune_are_read_as_written_and_default_to_zero() {
    let path = kit(r#"(format_version: 1, sounds: [
        (path: "a.wav"),
        (path: "b.wav", gain: -6.0, tune: 3),
        (path: "c.wav", gain: 20.0, tune: -48),
        (path: "d.wav", gain: -100.0, tune: 48),
    ])"#);
    let kit = load_kit(&path).unwrap();
    let read: Vec<(f32, i8)> = kit.sounds.iter().map(|s| (s.gain, s.tune)).collect();
    assert_eq!(
        read,
        [(0.0, 0), (-6.0, 3), (20.0, -48), (-100.0, 48)],
        "in decibels and semitones, as the file has them, out to the tune's ends"
    );
}
