//! Warp markers (#290): an entry's frames pinned to steps, saved with the entry, undone as one
//! step with the edit that made them, and carried by cutting and pasting its timeline.

use std::sync::Arc;

use vt_model::action::{Action, edit};
use vt_model::bank::{BankEntry, ContentHash, Points};
use vt_model::history::History;
use vt_model::project::{load_song, save_song};
use vt_model::song::Song;
use vt_model::warp::{STEP_TICKS, WarpMarker};

/// A second's entry, at 48 kHz, a bar long.
const LENGTH: u64 = 48_000;

fn song() -> Song {
    let mut song = Song::new(1);
    let mut entry = BankEntry::of_file("break.wav", ContentHash::UNKNOWN);
    entry.edit.hints.set_length_steps(Some(16));
    song.bank.set(1, Some(entry));
    song
}

fn points(song: &Song) -> &Points {
    &song.bank.get(1).unwrap().edit.points
}

/// The entry with a hit late on step 1 and one early on step 2 pinned to them.
fn marked(song: &Song) -> BankEntry {
    let mut entry = song.bank.get(1).unwrap().clone();
    for (frame, step) in [(3200, 1), (5800, 2)] {
        let marker = WarpMarker {
            frame,
            tick: step * STEP_TICKS,
        };
        assert!(entry.edit.points.put_warp(marker, LENGTH, 16).is_some());
    }
    entry
}

#[test]
fn markers_are_one_undo_step_with_the_edit_that_makes_them() {
    let first = Arc::new(song());
    let mut history = History::new(Arc::clone(&first));
    let action = Action::SetBankEntry {
        number: 1,
        entry: Some(marked(&first)),
    };
    let next = edit(history.current(), &action).unwrap();
    history.commit(Arc::clone(&next));
    assert_eq!(points(&next).warps.len(), 2);
    let back = history.undo().unwrap();
    assert!(points(back).warps.is_empty());
    let again = history.redo().unwrap();
    assert_eq!(points(again).warps, points(&next).warps);
}

#[test]
fn markers_save_and_load_with_the_entry() {
    let dir = std::env::temp_dir().join(format!("vt-warps-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut song = song();
    let entry = marked(&song);
    song.bank.set(1, Some(entry));
    save_song(&dir, &song).unwrap();
    let text = std::fs::read_to_string(dir.join("song.ron")).unwrap();
    assert!(text.contains("warp: ["), "under their own name: {text}");
    let loaded = load_song(&dir).unwrap();
    assert_eq!(points(&loaded).warps, points(&song).warps);
    std::fs::remove_dir_all(&dir).ok();
    // An entry with none says nothing of them.
    let plain = ron::to_string(&Points::default()).unwrap();
    assert!(!plain.contains("warp"), "{plain}");
}
