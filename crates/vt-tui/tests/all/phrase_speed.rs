//! A phrase's own speed (decision 486): `:speed` sets it or lists the choices, the grid's title
//! shows it, and the Gen page's `Phrase` device edits it with the track page's keys, `=` and `-`
//! through the list, `K` and `i` to choose and `x` back to `--`. The phrase view's header has it
//! as a cursor stop beside the phrase's `Order`, with the same keys (decision 487).

use ratatui::crossterm::event::KeyCode;
use vt_model::order::Order;
use vt_model::speed::Speed;
use vt_tui::app::App;
use vt_tui::controls::Control;
use vt_tui::input::mode::Mode;
use vt_tui::overlays::command::parse::Line;
use vt_tui::overlays::picker::Pick;
use vt_tui::pages::phrase::HeaderStop;
use vt_tui::widgets::theme;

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

/// Where the header's stop's value is drawn on the title's row, and its background.
fn stop_drawn(app: &App, label: &str) -> (String, ratatui::style::Color) {
    let buffer = screen(app);
    let title = heading(app);
    let at = title
        .find(&format!("{label} "))
        .unwrap_or_else(|| panic!("no {label} in {title}"));
    let x = (title[..at].chars().count() + label.len() + 1) as u16;
    let value: String = (x..buffer.area.width)
        .map(|x| buffer[(x, 0)].symbol())
        .collect::<String>()
        .split(' ')
        .next()
        .unwrap()
        .to_owned();
    (value, buffer[(x, 0)].bg)
}

/// The status line's second row: what's said there.
fn message(app: &App) -> String {
    let backend = ratatui::backend::TestBackend::new(160, 2);
    let mut terminal = ratatui::Terminal::new(backend).unwrap();
    terminal
        .draw(|frame| vt_tui::screen::status::draw(frame, frame.area(), app))
        .unwrap();
    let buffer = terminal.backend().buffer().clone();
    (0..160).map(|x| buffer[(x, 1)].symbol()).collect()
}

/// The header always shows the phrase's `Order` and `Speed`, `--` while it follows its track,
/// and `k` on the first row goes up onto `Speed`, as `k` goes up into a device's title on the
/// track page; `j` comes back down to the first row (decision 487).
#[test]
fn k_on_the_first_row_goes_up_into_the_header_and_j_comes_back() {
    let (mut app, _rt) = app_with(&["C-3 40 --- --- ---", E, E, E]);
    assert!(
        heading(&app).contains("Order Forward  Speed --"),
        "{}",
        heading(&app)
    );
    assert_ne!(
        stop_drawn(&app, "Speed").1,
        theme::ROSEWATER,
        "no cursor yet"
    );
    keys(&mut app, "jj");
    keys(&mut app, "k");
    assert_eq!(
        app.services.cursor.step, 1,
        "k above the first row moves a row"
    );
    assert_eq!(app.phrase_view.header, None);
    keys(&mut app, "k");
    assert_eq!(app.services.cursor.step, 0);
    assert_eq!(app.phrase_view.header, None, "on row 00 first");
    keys(&mut app, "k");
    assert_eq!(app.phrase_view.header, Some(HeaderStop::Speed));
    let (value, bg) = stop_drawn(&app, "Speed");
    assert_eq!(value, "--");
    assert_eq!(bg, theme::ROSEWATER, "the cursor's on it");
    // `k` again stays, and row 00 has no cursor.
    keys(&mut app, "k");
    assert_eq!(app.phrase_view.header, Some(HeaderStop::Speed));
    let buffer = screen(&app);
    assert!(
        (0..buffer.area.width).all(|x| buffer[(x, 2)].bg != theme::ROSEWATER),
        "row 00 has no cursor"
    );
    // `h` and `l` go between `Order` and `Speed`, and `0` and `$` to either.
    keys(&mut app, "h");
    assert_eq!(app.phrase_view.header, Some(HeaderStop::Order));
    assert_eq!(stop_drawn(&app, "Order").1, theme::ROSEWATER);
    keys(&mut app, "$");
    assert_eq!(app.phrase_view.header, Some(HeaderStop::Speed));
    keys(&mut app, "0");
    assert_eq!(app.phrase_view.header, Some(HeaderStop::Order));
    // The arrows go along it too.
    special(&mut app, KeyCode::Right);
    assert_eq!(app.phrase_view.header, Some(HeaderStop::Speed));
    special(&mut app, KeyCode::Left);
    assert_eq!(app.phrase_view.header, Some(HeaderStop::Order));
    // `j` goes back to row 00, and `k` back up to the stop it left.
    keys(&mut app, "j");
    assert_eq!(app.phrase_view.header, None);
    assert_eq!(app.services.cursor.step, 0);
    keys(&mut app, "k");
    assert_eq!(app.phrase_view.header, Some(HeaderStop::Order));
    // A count goes on down the rows, and so do `G` and the view's moves.
    keys(&mut app, "3j");
    assert_eq!(
        (app.phrase_view.header, app.services.cursor.step),
        (None, 2)
    );
    keys(&mut app, "kkk");
    assert!(app.phrase_view.header.is_some());
    keys(&mut app, "G");
    assert_eq!(app.phrase_view.header, None);
    assert_eq!(app.services.cursor.step, 3);
}

/// On the header's `Speed`, the keys are the track page's `Speed`'s: `=` and `-` move through
/// `--` and the speeds, stopping at either end, `K` and `i` list them, `x` goes back to `--`,
/// each one undo step, and the status line says what it plays at.
#[test]
fn the_headers_speed_takes_the_track_pages_speed_keys() {
    let (mut app, _rt) = app_with(&["C-3 40 --- --- ---", E, E, E]);
    keys(&mut app, "k");
    assert_eq!(app.phrase_view.header, Some(HeaderStop::Speed));
    let line = status_line(&app);
    assert!(
        line.contains("Phrase speed, this phrase follows its track's Speed, 1/16"),
        "{line}"
    );
    keys(&mut app, "=");
    assert_eq!(own(&app), Some(Speed::ThirtySecond));
    assert_eq!(stop_drawn(&app, "Speed").0, "1/32");
    let line = status_line(&app);
    assert!(
        line.contains("Phrase speed, this phrase plays at 1/32 on any track"),
        "{line}"
    );
    assert!(
        app.services.status.contains("plays at 1/32 on any track"),
        "{}",
        app.services.status
    );
    keys(&mut app, "2=");
    assert_eq!(own(&app), Some(Speed::Sixteenth), "a count moves as many");
    // One undo step a press, and the cursor stays up there.
    keys(&mut app, "u");
    assert_eq!(own(&app), Some(Speed::ThirtySecond));
    keys(&mut app, "u");
    assert_eq!(own(&app), None);
    keys(&mut app, "^r");
    assert_eq!(own(&app), Some(Speed::ThirtySecond));
    assert_eq!(app.phrase_view.header, Some(HeaderStop::Speed));
    // `-` stops at `--`, and `+` goes sixteen on, stopping at the last.
    keys(&mut app, "---");
    assert_eq!(own(&app), None);
    keys(&mut app, "+");
    assert_eq!(own(&app), Speed::ALL.last().copied());
    keys(&mut app, "=");
    assert_eq!(own(&app), Speed::ALL.last().copied());
    // `x` goes back to `--`, and on `--` changes nothing.
    keys(&mut app, "x");
    assert_eq!(own(&app), None);
    let depth = app.services.history.undo_depth();
    keys(&mut app, "x");
    assert_eq!(app.services.history.undo_depth(), depth, "nothing to undo");
    // `K` lists `--` and the speeds, as `:speed` does, on the one it plays at.
    keys(&mut app, "K");
    let picker = app.overlays.picker.as_ref().expect("K lists them");
    assert_eq!(picker.items().len(), Speed::ALL.len() + 1);
    assert_eq!(picker.current().unwrap().label, "--");
    keys(&mut app, "/1/8t<Enter>");
    assert_eq!(own(&app), Some(Speed::EighthTriplet));
    assert_eq!(app.phrase_view.header, Some(HeaderStop::Speed));
    // `i` lists them too, rather than starting Insert.
    keys(&mut app, "i");
    assert!(app.overlays.picker.is_some(), "i lists them");
    keys(&mut app, "/1/4<Enter>");
    assert_eq!(own(&app), Some(Speed::Quarter));
    assert_eq!(app.modes.mode, Mode::Normal);
    // Nothing changed the rows.
    assert_eq!(steps(&app)[0], "C-3 40 --- --- ---");
}

/// Beside it, the header's `Order` takes `:order`'s list with the same keys, `x` going back to
/// `Forward`.
#[test]
fn the_headers_order_takes_orders_list() {
    let (mut app, _rt) = app_with(&[E; 8]);
    let order = |app: &App| app.services.phrase_here().unwrap().order();
    keys(&mut app, "kh");
    let line = status_line(&app);
    assert!(
        line.contains("Phrase order, this phrase plays Forward"),
        "{line}"
    );
    keys(&mut app, "=");
    assert_eq!(order(&app), Order::ALL[1]);
    assert!(
        heading(&app).contains(&format!("Order {}", Order::ALL[1])),
        "{}",
        heading(&app)
    );
    keys(&mut app, "-");
    assert_eq!(order(&app), Order::Forward);
    keys(&mut app, "-");
    assert_eq!(order(&app), Order::Forward, "it stops at the first");
    keys(&mut app, "K");
    let picker = app.overlays.picker.as_ref().expect("K lists them");
    assert_eq!(picker.items().len(), Order::ALL.len());
    assert_eq!(picker.current().unwrap().label, "Forward");
    keys(&mut app, "/reverse<Enter>");
    assert_eq!(order(&app), Order::Reverse);
    keys(&mut app, "u");
    assert_eq!(order(&app), Order::Forward);
    keys(&mut app, "^r");
    assert_eq!(order(&app), Order::Reverse);
    keys(&mut app, "x");
    assert_eq!(order(&app), Order::Forward);
}

/// A key that edits the rows is refused on the header, so it never changes a row the cursor
/// isn't seen on, and with nothing else said the status line says what the keys do there.
#[test]
fn keys_for_the_rows_are_refused_on_the_header() {
    let (mut app, _rt) = app_with(&["C-3 40 --- --- ---", E, E, E]);
    keys(&mut app, "k");
    assert!(
        message(&app).contains("= and - move through the list"),
        "{}",
        message(&app)
    );
    for typed in ["dd", "v", "V", "p", "r", "s", "~"] {
        keys(&mut app, typed);
        assert_eq!(app.modes.mode, Mode::Normal, "{typed} stays in Normal");
        assert!(
            app.services.status.contains("j goes back to them"),
            "{typed}: {}",
            app.services.status
        );
        assert_eq!(steps(&app)[0], "C-3 40 --- --- ---", "{typed}");
        assert_eq!(app.phrase_view.header, Some(HeaderStop::Speed));
    }
}
