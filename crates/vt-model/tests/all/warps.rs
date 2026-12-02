//! Warp markers (#290): an entry's frames pinned to steps, saved with the entry, undone as one
//! step with the edit that made them, and carried by cutting and pasting its timeline.

use std::sync::Arc;

use vt_model::action::{Action, edit};
use vt_model::bank::{BankEntry, ContentHash, Points, Warp};
use vt_model::history::History;
use vt_model::playable::Span;
use vt_model::project::{load_song, save_song};
use vt_model::song::Song;
use vt_model::warp::{STEP_TICKS, StretchPlay, WarpMap, WarpMarker};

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
        let marker = WarpMarker::new(frame, step * STEP_TICKS);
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

#[test]
fn a_markers_own_warp_and_tune_save_and_load_and_say_nothing_while_it_has_none() {
    // A marker as every marker starts says only its frame and tick, so songs saved before stay
    // the same.
    let plain = ron::to_string(&WarpMarker::new(3200, STEP_TICKS)).unwrap();
    assert!(
        !plain.contains("warp") && !plain.contains("tune"),
        "{plain}"
    );
    let dir = std::env::temp_dir().join(format!("vt-warps-own-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut song = song();
    let mut entry = marked(&song);
    entry.edit.points.warps[1].warp = Some(Warp::Stretch);
    entry.edit.points.warps[1].tune = Some(-5);
    song.bank.set(1, Some(entry));
    save_song(&dir, &song).unwrap();
    let loaded = load_song(&dir).unwrap();
    let warps = &points(&loaded).warps;
    assert_eq!(warps, &points(&song).warps);
    assert_eq!(
        (warps[1].warp, warps[1].tune),
        (Some(Warp::Stretch), Some(-5))
    );
    assert_eq!((warps[0].warp, warps[0].tune), (None, None));
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn an_entry_plays_by_a_warp_its_markers_ask_for_only_while_it_says_its_steps() {
    let song = song();
    let mut entry = marked(&song);
    assert!(entry.plays_by(Warp::Repitch) && !entry.plays_by(Warp::Beats));
    entry.edit.points.warps[0].warp = Some(Warp::Beats);
    assert!(entry.plays_by(Warp::Beats));
    entry.edit.hints.set_length_steps(None);
    assert!(
        !entry.plays_by(Warp::Beats),
        "markers pin nothing without steps"
    );
}

#[test]
fn the_time_map_plays_each_stretch_by_its_markers_own_warp_and_tune() {
    let pins = [(0.0, 0), (1000.0, 240), (2000.0, 480), (4000.0, 960)];
    let map = WarpMap::new(&pins, 0.0, 4000.0, 960).unwrap();
    assert!(!map.has_own());
    assert!(
        !map.clone()
            .with_plays(&[StretchPlay::default(); 3])
            .has_own()
    );
    let beats = StretchPlay {
        warp: Some(Warp::Beats),
        tune: Some(7),
    };
    let map = map.with_plays(&[StretchPlay::default(), beats, StretchPlay::default()]);
    assert!(map.has_own());
    assert_eq!(map.stretch_at(500.0), (0, StretchPlay::default()));
    assert_eq!(map.stretch_at(1000.0), (1, beats));
    assert_eq!(map.stretch_at(1999.0), (1, beats));
    assert_eq!(map.stretch_at(2000.0), (2, StretchPlay::default()));
    assert_eq!(map.stretch_at(9000.0).0, 2, "past the end, the last");
    // A span played by it: `Beats`, and its tune in place of the sound's, the cents kept.
    let span = Span {
        tune: 2,
        speed: 2_f64.powf(2.5 / 12.0),
        stretch: true,
        ..Span::whole(4000)
    };
    let played = span.played(beats);
    assert!(played.beats && !played.stretch && !played.spectral);
    assert!((played.speed - 2_f64.powf(7.5 / 12.0)).abs() < 1e-12);
    assert_eq!(span.played(StretchPlay::default()), span);
}
