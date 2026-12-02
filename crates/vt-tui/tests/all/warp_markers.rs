//! Warp markers on the sample page (#290): `g W` puts one on every sound, each on its nearest
//! step, `g w` pins the sound under the cursor or takes its marker away, `]w` and `[w` go from
//! one to the next, `Pin` moves a marker's step, and `:warp` snaps, clears and takes the loop's
//! feel as a groove, each one undo step.

use std::sync::Arc;
use std::time::Instant;

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::KeyCode;
use vt_engine::engine::Engine;
use vt_engine::link::{Realtime, connect};
use vt_engine::published::Published;
use vt_model::analysis::Analysis;
use vt_model::bank::{BankEntry, ContentHash, Fill, Warp};
use vt_model::groove::GrooveId;
use vt_model::sample::{Decoded, SampleData};
use vt_model::samples::SamplePool;
use vt_model::settings::SettingId;
use vt_model::song::{Machine, Song};
use vt_model::warp::{STEP_TICKS, WarpMarker};
use vt_tui::app::App;
use vt_tui::input::keys::{Key, parse_sequence};
use vt_tui::input::mode::View;
use vt_tui::pages::sample::settings::SampleSetting;
use vt_tui::run::draw_screen;

const RATE: u32 = 48_000;
/// A second, 16 steps of 3000 frames.
const LENGTH: usize = 48_000;
const STEP: usize = 3000;
/// How far off its step each hit was played: every other one a sixth of a step late, 40 ticks.
fn hit(step: usize) -> usize {
    step * STEP + if step % 2 == 1 { 500 } else { 0 }
}

/// A second of hits, one on each step, the odd ones played late, each a burst that decays.
fn signal() -> Decoded {
    let mut frames = vec![[0.0_f32; 2]; LENGTH];
    for step in 0..16 {
        for into in 0..1000 {
            let decay = (-(into as f32) / 200.0).exp();
            let value = if (into / 20) % 2 == 0 { 0.8 } else { -0.8 } * decay;
            frames[hit(step) + into] = [value, value];
        }
    }
    Decoded {
        samples: frames.iter().flatten().copied().collect(),
        channels: 2,
        rate: RATE,
    }
}

/// An app on the sample page of a track playing the hits, which last 16 steps if `steps`.
fn on_page(steps: bool) -> (App, Realtime) {
    let mut song = Song::new(1);
    let mut pool = SamplePool::default();
    let decoded = signal();
    pool.insert(
        "hits.wav",
        SampleData {
            frames: decoded.samples.as_chunks::<2>().0.to_vec(),
        },
    );
    pool.insert_analysis(Arc::new(Analysis::of(ContentHash(0xC3), &decoded)));
    let mut entry = BankEntry::of_file("hits.wav", ContentHash(0xC3));
    if steps {
        entry.edit.hints.set_length_steps(Some(16));
    }
    let number = song.bank.add(entry).unwrap();
    song.tracks[0].machine = Machine::Sampler;
    song.tracks[0].set_setting(SettingId::SAMPLE, number);
    let samples = Arc::new(pool);
    let version = Arc::new(Published::new(Arc::new(song.clone()), Arc::clone(&samples)));
    let (handle, realtime) = connect(Engine::new(RATE, version));
    let mut app = crate::common::new_app(song, None, samples, handle, RATE);
    keys(&mut app, "Space 0");
    assert_eq!(app.modes.view, View::Sample);
    (app, realtime)
}

fn keys(app: &mut App, names: &str) {
    for key in parse_sequence(names).unwrap() {
        app.key(key, Instant::now());
        app.key_released(key, Instant::now());
    }
}

fn command(app: &mut App, line: &str) {
    keys(app, ":");
    for c in line.chars() {
        app.key(Key::new(KeyCode::Char(c)), Instant::now());
    }
    app.key(Key::new(KeyCode::Enter), Instant::now());
}

fn warps(app: &App) -> Vec<WarpMarker> {
    app.song().bank.get(1).unwrap().edit.points.warps.clone()
}

#[test]
fn g_capital_w_puts_a_marker_on_every_sound_each_on_its_nearest_step() {
    let (mut app, _realtime) = on_page(true);
    keys(&mut app, "g W");
    let made = warps(&app);
    assert_eq!(made.len(), 15, "{}", app.services.status);
    for marker in &made {
        let step = marker.tick / STEP_TICKS;
        assert_eq!(marker.tick % STEP_TICKS, 0);
        assert!(
            marker.frame.abs_diff(hit(step as usize) as u64) < 200,
            "{marker:?}"
        );
    }
    assert!(app.services.status.contains("15 warp markers"));
    keys(&mut app, "u");
    assert!(warps(&app).is_empty(), "one undo step");
}

/// The screen as text, drawn on the author's screen with no pictures.
fn screen(app: &mut App) -> String {
    let mut terminal = Terminal::new(TestBackend::new(163, 42)).unwrap();
    terminal
        .draw(|frame| draw_screen(frame, app, None, Instant::now()))
        .unwrap();
    let buffer = terminal.backend().buffer();
    (0..buffer.area.height)
        .map(|y| {
            (0..buffer.area.width)
                .map(|x| buffer[(x, y)].symbol().chars().next().unwrap_or(' '))
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn the_page_says_where_each_marker_pins_and_where_the_cursor_lands() {
    let (mut app, _realtime) = on_page(true);
    assert!(!screen(&mut app).contains("Pin "), "no markers, no Pin");
    keys(&mut app, "g W ] w");
    let shown = screen(&mut app);
    assert!(shown.contains("on the warp marker on step 1"), "{shown}");
    assert!(shown.contains("Pin 1"), "{shown}");
    assert!(shown.contains("step 1  "), "the cursor's step: {shown}");
}

#[test]
fn without_steps_there_is_nothing_to_pin_to() {
    let (mut app, _realtime) = on_page(false);
    keys(&mut app, "g W");
    assert!(warps(&app).is_empty());
    assert!(
        app.services.status.contains("Steps"),
        "{}",
        app.services.status
    );
}

#[test]
fn brackets_go_from_marker_to_marker_and_g_w_takes_one_away_or_pins_it_again() {
    let (mut app, _realtime) = on_page(true);
    keys(&mut app, "g W");
    let made = warps(&app);
    keys(&mut app, "] w");
    assert_eq!(app.sample_page.cursor, made[0].frame);
    keys(&mut app, "3 ] w");
    assert_eq!(app.sample_page.cursor, made[3].frame);
    keys(&mut app, "[ w");
    assert_eq!(app.sample_page.cursor, made[2].frame);
    // Taken away, and pinned again to the step nearest where it lands now, which is its own.
    keys(&mut app, "g w");
    assert_eq!(warps(&app).len(), 14);
    keys(&mut app, "g w");
    assert_eq!(warps(&app), made);
    assert!(
        app.services.status.contains("step 3"),
        "{}",
        app.services.status
    );
}

#[test]
fn pin_moves_the_markers_step_and_x_puts_it_back_on_its_nearest() {
    let (mut app, _realtime) = on_page(true);
    keys(&mut app, "g W ] w");
    let first = warps(&app)[0];
    app.sample_page.setting = Some(SampleSetting::Pin);
    keys(&mut app, "=");
    assert_eq!(warps(&app)[0].tick, first.tick + 10, "a 24th of a step");
    keys(&mut app, "x");
    assert_eq!(warps(&app)[0].tick, first.tick, "back on its nearest step");
    keys(&mut app, "+");
    // A step on would pass the next marker's, so it stops just before.
    assert_eq!(warps(&app)[0].tick, warps(&app)[1].tick - 1);
    keys(&mut app, "u u u");
    assert_eq!(warps(&app)[0], first);
}

#[test]
fn warp_commands_snap_clear_and_take_the_loops_feel_as_a_groove() {
    let (mut app, _realtime) = on_page(true);
    command(&mut app, "warp sounds");
    assert_eq!(warps(&app).len(), 15);
    command(&mut app, "warp take 2");
    let groove = app.song().groove(GrooveId::custom(1).unwrap());
    // Every odd step was played 500 frames late, 40 ticks.
    for (step, push) in groove.pushes().iter().enumerate() {
        let expected = if step % 2 == 1 { 40 } else { 0 };
        assert_eq!(*push, expected, "step {step}");
    }
    command(&mut app, "warp clear");
    assert!(warps(&app).is_empty());
    command(&mut app, "warp take");
    assert!(
        app.services.status.contains("no warp markers"),
        "{}",
        app.services.status
    );
}

#[test]
fn warp_take_takes_the_feel_over_as_many_steps_as_the_groove_has() {
    let (mut app, _realtime) = on_page(true);
    command(&mut app, "warp sounds");
    // Custom 1 set to two steps, a swing's length, on the project page.
    app.services
        .apply(&vt_model::action::Action::SetCustomGroove {
            custom: 0,
            groove: vt_model::groove::Groove::default().with_steps(2),
        });
    command(&mut app, "warp take 1");
    let groove = app.song().groove(GrooveId::custom(0).unwrap());
    assert_eq!(groove.steps(), 2, "{}", app.services.status);
    assert_eq!(
        groove.pushes()[..2],
        [0, 40],
        "every second step 40 ticks late"
    );
    assert!(
        app.services.status.contains("feel over 2 steps"),
        "{}",
        app.services.status
    );
    // A groove as it starts is a bar.
    command(&mut app, "warp take 2");
    assert!(
        app.services.status.contains("feel over a bar"),
        "{}",
        app.services.status
    );
}

#[test]
fn with_markers_the_row_above_the_ruler_counts_the_bars_and_beats_where_they_land() {
    let (mut app, _realtime) = on_page(true);
    // The row above the ruler, blank without markers.
    let ruler = |app: &mut App| screen(app).lines().nth(1).unwrap_or_default().to_owned();
    let plain = ruler(&mut app);
    assert!(plain.trim().is_empty(), "without markers: {plain}");
    keys(&mut app, "g W");
    let warped = ruler(&mut app);
    for beat in ["╵1 ", "╵1.2", "╵1.3", "╵1.4"] {
        assert!(warped.contains(beat), "{beat} in {warped}");
    }
    // Each beat is where its step's sound is: the second at step 4's hit, a quarter through.
    let at = |text: &str, label: &str| text.find(label).map(|at| text[..at].chars().count());
    let first = at(&warped, "╵1 ").unwrap();
    let second = at(&warped, "╵1.2").unwrap();
    let fourth = at(&warped, "╵1.4").unwrap();
    assert!(
        (second - first) * 3 == fourth - first
            || (second - first) * 3 + 1 == fourth - first
            || (second - first) * 3 == fourth - first + 1,
        "{warped}"
    );
    command(&mut app, "warp clear");
    assert!(ruler(&mut app).trim().is_empty());
}

#[test]
fn warp_groove_pins_each_sound_where_the_tracks_groove_puts_its_step() {
    let (mut app, _realtime) = on_page(true);
    command(&mut app, "groove Swing 66");
    command(&mut app, "warp groove");
    let made = warps(&app);
    assert_eq!(made.len(), 15, "{}", app.services.status);
    // Swing 66 puts every other step 76.8 ticks late, 77.
    let late = made
        .iter()
        .find(|marker| marker.tick / STEP_TICKS == 1)
        .unwrap();
    assert!(late.tick > STEP_TICKS + 60, "{late:?}");
    let on = made
        .iter()
        .find(|marker| marker.tick / STEP_TICKS == 2)
        .unwrap();
    assert_eq!(on.tick, 2 * STEP_TICKS);
}

#[test]
fn a_markers_own_warp_and_tune_are_set_on_the_slices_row_and_x_plays_it_as_the_sound() {
    let (mut app, _realtime) = on_page(true);
    keys(&mut app, "g W 2 ] w");
    let shown = screen(&mut app);
    // As every marker starts, the stretch from it plays as the sound does.
    assert!(shown.contains("warp Re-pitch  tune +0 st"), "{shown}");
    assert!(!shown.contains("Fill "), "no Beats, no fill: {shown}");
    app.sample_page.setting = Some(SampleSetting::PinWarp);
    keys(&mut app, "=");
    let second = warps(&app)[1];
    assert_eq!(second.warp, Some(Warp::Beats), "{}", app.services.status);
    assert!(
        app.services.status.contains("The marker on 2's warp Beats"),
        "{}",
        app.services.status
    );
    assert!(
        warps(&app)
            .iter()
            .filter(|marker| marker.warp.is_some())
            .count()
            == 1
    );
    let shown = screen(&mut app);
    assert!(shown.contains("warp Beats"), "{shown}");
    assert!(
        shown.contains("Fill Gap"),
        "a marker's Beats has a fill: {shown}"
    );
    // Its tune, in semitones, from the sound's.
    app.sample_page.setting = Some(SampleSetting::PinTune);
    keys(&mut app, "3 =");
    assert_eq!(warps(&app)[1].tune, Some(3));
    assert!(screen(&mut app).contains("tune +3 st"));
    // `x` plays it as the sound again, and `u` undoes each.
    keys(&mut app, "x");
    assert_eq!(warps(&app)[1].tune, None);
    keys(&mut app, "x");
    assert!(
        app.services.status.contains("already plays as the sample"),
        "{}",
        app.services.status
    );
    keys(&mut app, "u u");
    assert_eq!(warps(&app)[1], second);
}

#[test]
fn k_on_a_markers_warp_lists_the_sounds_first_then_every_warp() {
    let (mut app, _realtime) = on_page(true);
    keys(&mut app, "g W ] w");
    app.sample_page.setting = Some(SampleSetting::PinWarp);
    keys(&mut app, "K");
    let shown = screen(&mut app);
    assert!(shown.contains("As the sample, Re-pitch"), "{shown}");
    for name in ["Beats", "Stretch", "Spectral"] {
        assert!(shown.contains(name), "{name}: {shown}");
    }
}

#[test]
fn fill_is_the_entrys_and_picked_from_its_list() {
    let (mut app, _realtime) = on_page(true);
    app.sample_page.setting = Some(SampleSetting::Warp);
    keys(&mut app, "=");
    assert_eq!(app.song().bank.get(1).unwrap().edit.play.warp, Warp::Beats);
    assert!(screen(&mut app).contains("Fill Gap"));
    app.sample_page.setting = Some(SampleSetting::Fill);
    keys(&mut app, "=");
    assert_eq!(app.song().bank.get(1).unwrap().edit.play.fill, Fill::Bounce);
    keys(&mut app, "=");
    assert_eq!(app.song().bank.get(1).unwrap().edit.play.fill, Fill::Tail);
    assert!(screen(&mut app).contains("Fill Tail"));
    keys(&mut app, "x");
    assert_eq!(app.song().bank.get(1).unwrap().edit.play.fill, Fill::Gap);
}
