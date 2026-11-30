//! A phrase's own speed (decision 486): `:speed` sets it or lists the choices, the grid's title
//! shows it, and the Gen page's `Phrase` device edits it with the track page's keys, `=` and `-`
//! through the list, `K` and `i` to choose and `x` back to `--`.

use ratatui::crossterm::event::KeyCode;
use vt_model::speed::Speed;
use vt_tui::app::App;
use vt_tui::controls::Control;
use vt_tui::overlays::command::parse::Line;
use vt_tui::overlays::picker::Pick;

use crate::common::*;

const E: &str = "--- -- --- --- ---";

fn own(app: &App) -> Option<Speed> {
    app.services.phrase_here().unwrap().speed()
}

fn heading(app: &App) -> String {
    let buffer = screen(app);
    (0..buffer.area.width)
        .map(|x| buffer[(x, 0)].symbol())
        .collect()
}

#[test]
fn speed_gives_the_phrase_its_own_and_the_title_shows_it() {
    let (mut app, _rt) = app_with(&[E; 8]);
    assert_eq!(own(&app), None);
    assert!(!heading(&app).contains("1/16"), "the track's isn't named");
    command(&mut app, "speed 1/8");
    assert_eq!(own(&app), Some(Speed::Eighth));
    assert!(heading(&app).contains("1/8"), "{}", heading(&app));
    assert!(
        app.services.status.contains("plays at 1/8 on any track"),
        "{}",
        app.services.status
    );
    // The track's own is left as it was.
    assert_eq!(app.song().tracks[0].speed, Speed::Sixteenth);
    command(&mut app, "speed 1/12");
    assert_eq!(own(&app), Some(Speed::Eighth));
    assert!(
        app.services.status.contains(":speed takes"),
        "{}",
        app.services.status
    );
    // With nothing after it, a list opens on the speed it plays at, `--` first.
    command(&mut app, "speed");
    let picker = app.overlays.picker.as_ref().expect("the list is open");
    assert_eq!(
        picker.current().map(|item| item.pick.clone()),
        Some(Pick::Line(Line::Speed(Some(Some(Speed::Eighth)))))
    );
    assert_eq!(picker.shown().count(), Speed::ALL.len() + 1);
    assert_eq!(picker.items()[0].label, "--");
    special(&mut app, KeyCode::Esc);
    command(&mut app, "speed off");
    assert_eq!(own(&app), None);
    assert!(
        app.services.status.contains("follows its track's Speed"),
        "{}",
        app.services.status
    );
    assert!(!heading(&app).contains("1/8"), "{}", heading(&app));
    // One undo step each.
    press(&mut app, "u");
    assert_eq!(own(&app), Some(Speed::Eighth));
}

/// The Gen page's `Phrase` device has the phrase's `Speed` beside the window's `Cue`, edited as
/// the track page's `Speed` is.
#[test]
fn the_phrase_device_edits_it_with_the_track_pages_keys() {
    let (mut app, _rt) = app_with(&[E; 8]);
    keys(&mut app, " 8gg");
    assert_eq!(
        app.track_control(),
        Control::Base(vt_model::action::TrackControl::Order)
    );
    keys(&mut app, "j$");
    assert_eq!(app.track_control(), Control::PhraseSpeed(0));
    let text = fx_page_text(&app).join("\n");
    assert!(text.contains("Speed"), "{text}");
    // `=` and `-` move through the list from `--`, stopping at its ends.
    keys(&mut app, "=");
    assert_eq!(own(&app), Some(Speed::ThirtySecond));
    keys(&mut app, "==");
    assert_eq!(own(&app), Some(Speed::Sixteenth));
    keys(&mut app, "----");
    assert_eq!(own(&app), None, "-- is the list's first");
    // `K` lists the choices with what each means, on the one it plays at.
    keys(&mut app, "K");
    let picker = app.overlays.picker.as_ref().expect("K lists them");
    let names: Vec<String> = picker.items().iter().map(listed).collect();
    assert!(
        names[0].starts_with("--  Follows the track's Speed"),
        "{names:?}"
    );
    assert!(
        names
            .iter()
            .any(|name| name.starts_with("1/8  Half as fast")),
        "{names:?}"
    );
    keys(&mut app, "/1/8d<Enter>");
    assert_eq!(own(&app), Some(Speed::DottedEighth));
    // `x` goes back to following the track's.
    keys(&mut app, "x");
    assert_eq!(own(&app), None);
    // `i` lists them too, as on the track page.
    keys(&mut app, "i");
    assert!(app.overlays.picker.is_some(), "i lists them");
    keys(&mut app, "/1/4t<Enter>");
    assert_eq!(
        own(&app),
        Some(Speed::QuarterTriplet),
        "{}",
        app.services.status
    );
    assert_eq!(app.song().tracks[0].speed, Speed::Sixteenth);
}
