//! A note new on its row while fill is on gets a `CND FILL`, as the Hapax marks a note added
//! while fill is held (decision 503): typed in Insert or recorded while playing.

use ratatui::crossterm::event::KeyCode;
use vt_model::step::{FxCommand, Note};

use crate::common::*;

/// What the first FX column of each row holds, as the phrase view shows a condition.
fn conditions(app: &vt_tui::app::App) -> Vec<Option<u8>> {
    let id = app.services.phrase_id().unwrap();
    let track = app.services.cursor.track;
    app.song().tracks[track].phrases[&id]
        .steps()
        .iter()
        .map(|step| {
            step.fx
                .iter()
                .find(|slot| slot.command == Some(FxCommand::Cnd))
                .map(|slot| slot.coarse())
        })
        .collect()
}

#[test]
fn a_note_typed_while_fill_is_on_is_a_fill() {
    let (mut app, _realtime) = app_with(&[
        "--- -- --- --- ---",
        "E-3 40 --- --- ---",
        "--- -- cha:80 cnd:12 ---",
        "--- -- --- --- ---",
    ]);
    let enter = |app: &mut vt_tui::app::App, fill: bool| {
        app.services.live.fill = fill;
        tap(app, "ia");
        special(app, KeyCode::Esc);
        tap(app, "j");
    };
    // Typed on an empty row it's a fill; over a note it's that note changed, and stays as it was.
    enter(&mut app, true);
    enter(&mut app, true);
    enter(&mut app, true);
    enter(&mut app, false);
    let steps = steps(&app);
    assert!(steps[0].starts_with("C-3"), "{steps:?}");
    assert!(steps[3].starts_with("C-3"), "{steps:?}");
    assert_eq!(
        conditions(&app),
        [Some(0x01), None, Some(0x12), None],
        "{steps:?}"
    );
}

#[test]
fn a_fill_with_no_column_free_says_so() {
    let (mut app, _realtime) = app_with(&["--- -- cha:80 cha:40 cha:20"]);
    app.services.live.fill = true;
    press(&mut app, "ia");
    assert!(
        app.services.status.contains("no FX column is free"),
        "{}",
        app.services.status
    );
    assert_eq!(conditions(&app), [None]);
}

#[test]
fn a_note_recorded_while_fill_is_on_is_a_fill() {
    let (mut app, mut rt) = recording_app(vec![Default::default(); 4]);
    let mut at = play_from_the_top(&mut app, &mut rt);
    press_at(&mut app, at, " r");
    tap_at(&mut app, at, "i");
    app.services.live.fill = true;
    play_to(&mut app, &mut rt, &mut at, 9.0);
    let a = vt_tui::input::keys::Key::char('a');
    app.key(a, time_at(at));
    app.services.live.fill = false;
    play_to(&mut app, &mut rt, &mut at, 10.0);
    app.key_released(a, time_at(at));
    let rows = rows_of(&app, 1);
    assert_eq!(rows[1].note, Note::On(60), "{rows:?}");
    assert_eq!(conditions(&app), [None, Some(0x01), None, None]);
}
