//! The library of per-file defaults: one file per content hash, written only in its own folder,
//! found again by the file's content wherever it's moved.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use vt_model::bank::{BankEntry, ContentHash, Segment, Source};
use vt_model::file_defaults::{
    DEFAULT_FORMAT, Saved, default_path, file_count, load_default, save_default,
};

fn folder() -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let folder = std::env::temp_dir().join(format!(
        "vt-defaults-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    folder
}

/// Every file under a folder, as paths relative to it.
fn files_under(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut folders = vec![folder.to_path_buf()];
    while let Some(next) = folders.pop() {
        for entry in fs::read_dir(&next).unwrap().flatten() {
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

const HASH: ContentHash = ContentHash(0x1234_5678_9abc_def0_1122_3344_5566_7788);

/// An entry over `path`, sliced in three with a mark and a slice of its own gain.
fn sliced(path: &str) -> BankEntry {
    let mut entry = BankEntry::of_file(path, HASH);
    entry.edit.points.reslice(&[0, 1000, 2000]);
    entry.edit.points.set_mark('k', 1);
    entry.edit.points.slices[2].over.pan = Some(-20);
    entry.edit.play.reverse = true;
    entry.edit.hints.root = Some(48);
    entry
}

#[test]
fn saving_a_default_writes_one_file_named_by_its_hash_and_only_in_its_folder() {
    let root = folder();
    let samples = root.join("samples");
    fs::create_dir_all(&samples).unwrap();
    fs::write(samples.join("break.wav"), b"RIFF").unwrap();
    let before = files_under(&root);
    let defaults = root.join("Music/vimtracker/defaults");
    let entry = sliced(&samples.join("break.wav").display().to_string());

    assert_eq!(
        save_default(&defaults, &entry, HASH),
        Ok(Saved::Written { replaced: false })
    );
    let mut after = before;
    after.push(PathBuf::from(format!(
        "Music/vimtracker/defaults/{HASH}.ron"
    )));
    after.sort();
    assert_eq!(files_under(&root), after, "nothing beside the sample");
    assert_eq!(
        default_path(&defaults, HASH),
        defaults.join("123456789abcdef01122334455667788.ron"),
        "32 hex digits"
    );
    let text = fs::read_to_string(default_path(&defaults, HASH)).unwrap();
    assert!(
        text.contains(&format!("format_version: {DEFAULT_FORMAT}")),
        "{text}"
    );
    assert_eq!(
        save_default(&defaults, &entry, HASH),
        Ok(Saved::Written { replaced: true })
    );
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_moved_or_renamed_file_finds_its_default_by_its_content() {
    let defaults = folder();
    let entry = sliced("/old/place/break.wav");
    save_default(&defaults, &entry, HASH).unwrap();

    let moved = Source {
        path: "/new/place/renamed.wav".to_owned(),
        hash: HASH,
    };
    let edit = load_default(&defaults, &moved).unwrap().unwrap();
    assert_eq!(
        edit.timeline.segments[0].source, moved,
        "plays the file it's for"
    );
    assert_eq!(
        edit.points, entry.edit.points,
        "slices, marks and their own settings"
    );
    assert_eq!(edit.play, entry.edit.play);
    assert_eq!(edit.hints, entry.edit.hints);

    let other = Source {
        path: "/old/place/break.wav".to_owned(),
        hash: ContentHash(5),
    };
    assert_eq!(load_default(&defaults, &other), Ok(None), "another content");
    let unknown = Source {
        path: "/old/place/break.wav".to_owned(),
        hash: ContentHash::UNKNOWN,
    };
    assert_eq!(load_default(&defaults, &unknown), Ok(None));
    fs::remove_dir_all(&defaults).unwrap();
}

#[test]
fn an_entry_playing_its_file_as_it_is_takes_its_default_away() {
    let defaults = folder();
    save_default(&defaults, &sliced("/a/break.wav"), HASH).unwrap();
    let plain = BankEntry::of_file("/a/break.wav", HASH);
    assert_eq!(
        save_default(&defaults, &plain, HASH),
        Ok(Saved::Cleared { had: true })
    );
    assert!(!default_path(&defaults, HASH).exists());
    assert_eq!(
        save_default(&defaults, &plain, HASH),
        Ok(Saved::Cleared { had: false })
    );
    assert!(files_under(&defaults).is_empty());
    fs::remove_dir_all(&defaults).unwrap();
}

#[test]
fn an_entry_over_several_files_saves_nothing_and_says_to_use_a_kit() {
    let defaults = folder();
    let mut entry = sliced("/a/break.wav");
    assert_eq!(file_count(&entry), 1);
    entry.edit.timeline.segments.push(Segment {
        source: Source {
            path: "/a/break.wav".to_owned(),
            hash: HASH,
        },
    });
    assert_eq!(file_count(&entry), 1, "one file twice is one file");
    entry.edit.timeline.segments.push(Segment {
        source: Source {
            path: "/a/fill.wav".to_owned(),
            hash: ContentHash(3),
        },
    });
    assert_eq!(file_count(&entry), 2);
    let error = save_default(&defaults, &entry, HASH).unwrap_err();
    assert!(
        error.contains("2 files") && error.contains(":kit save"),
        "{error}"
    );
    assert!(files_under(&defaults).is_empty());
    fs::remove_dir_all(&defaults).unwrap();
}

#[test]
fn a_default_of_another_format_is_refused_naming_it() {
    let defaults = folder();
    let source = Source {
        path: "/a/break.wav".to_owned(),
        hash: HASH,
    };
    let path = default_path(&defaults, HASH);
    fs::write(&path, "(format_version: 9, edit: (), later: true)").unwrap();
    let error = load_default(&defaults, &source).unwrap_err();
    assert!(
        error.contains("format 9") && error.contains(&format!("{HASH}.ron")),
        "{error}"
    );
    fs::write(&path, "(edit: ())").unwrap();
    let error = load_default(&defaults, &source).unwrap_err();
    assert!(error.contains("no format_version"), "{error}");
    fs::remove_dir_all(&defaults).unwrap();
}
