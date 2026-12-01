//! `:snap`, an A/B snapshot of the song after the Hapax's Snapshot (decision 502): the first keeps
//! the song aside, each after swaps with it as an undo step, and the one kept isn't saved.

use crate::common::*;

#[test]
fn snap_keeps_the_song_aside_and_swaps_with_it() {
    let (mut app, _realtime) = app_with(&["C-3 40 --- --- ---", "--- -- --- --- ---"]);
    command(&mut app, "seed 1");
    let depth = app.services.history.undo_depth();
    command(&mut app, "snap");
    assert!(
        app.services.status.contains("Kept this version aside"),
        "{}",
        app.services.status
    );
    assert_eq!(
        app.services.history.undo_depth(),
        depth,
        "keeping isn't an edit"
    );
    command(&mut app, "seed 2");
    command(&mut app, "snap");
    assert_eq!(app.song().seed, 1, "the version kept");
    assert!(
        app.services.status.contains("Swapped"),
        "{}",
        app.services.status
    );
    command(&mut app, "snap");
    assert_eq!(app.song().seed, 2, "and back");
    // `u` swaps back, the version kept with it.
    press(&mut app, "u");
    assert_eq!(app.song().seed, 1);
    command(&mut app, "snap");
    assert_eq!(app.song().seed, 2);
    command(&mut app, "snap take");
    command(&mut app, "snap");
    assert!(
        app.services.status.contains("is this one"),
        "{}",
        app.services.status
    );
    command(&mut app, "snap drop");
    assert!(app.services.history.held().is_none());
    command(&mut app, "snap drop");
    assert!(
        app.services.status.contains("No version"),
        "{}",
        app.services.status
    );
}

#[test]
fn the_version_kept_aside_is_not_saved() {
    let (mut app, _realtime) = app();
    let path = folder();
    command(&mut app, &format!("w {}", path.display()));
    command(&mut app, "seed 7");
    command(&mut app, "snap");
    command(&mut app, "seed 8");
    command(&mut app, "w");
    let saved = vt_model::project::load_song(&path).unwrap();
    assert_eq!(saved.seed, 8, "the song worked on is what's saved");
    assert_eq!(app.services.history.held().unwrap().seed, 7);
    let _ = std::fs::remove_dir_all(&path);
}
