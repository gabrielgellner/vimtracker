//! Offline stretch and shift with Signalsmith Stretch (#284): recipe steps rendered into the
//! render cache, a stretch scaling every point with the sound, fitted to the song's tempo and
//! rendered again when it changes, a shift keeping the length and the slices, set with `:stretch`
//! and `:shift` or on the sample page's strip.

use std::sync::Arc;
use std::time::Instant;

use ratatui::crossterm::event::KeyCode;
use vt_engine::engine::Engine;
use vt_engine::link::{Realtime, connect};
use vt_engine::published::{Published, render_key};
use vt_model::analysis::Analysis;
use vt_model::bank::{BankEntry, ContentHash};
use vt_model::insert::{Distort, Insert};
use vt_model::playable::Playable;
use vt_model::recipe::{Quality, Step, StretchTo};
use vt_model::sample::{Decoded, SampleData};
use vt_model::samples::SamplePool;
use vt_model::settings::SettingId;
use vt_model::song::{Machine, Song};
use vt_tui::app::App;
use vt_tui::input::keys::{Key, parse_sequence};
use vt_tui::input::mode::View;
use vt_tui::overlays::picker::Pick;
use vt_tui::pages::sample::stretching::StretchField;

const RATE: u32 = 48_000;
/// One second, in four slices of a quarter each once `:slice 4` cuts it.
const LENGTH: usize = 48_000;
const QUARTER: u64 = 12_000;
const TONE: ContentHash = ContentHash(0x284);

/// A second of a chord with a click on each quarter, so a stretch has both to keep.
fn sound() -> Decoded {
    let samples = (0..LENGTH)
        .flat_map(|at| {
            let time = at as f32 / RATE as f32;
            let tone = [220.0_f32, 277.2, 329.6]
                .iter()
                .map(|hz| (time * hz * std::f32::consts::TAU).sin())
                .sum::<f32>()
                * 0.2;
            let click = if at as u64 % QUARTER < 64 { 0.5 } else { 0.0 };
            [tone + click, tone * 0.8 + click]
        })
        .collect();
    Decoded {
        samples,
        channels: 2,
        rate: RATE,
    }
}

/// An app whose one sampler track plays `tone.wav` as entry `01`, on the sample page with the
/// entry cut into four slices, said to last a bar, and a distortion in its first slot.
fn on_page() -> (App, Realtime) {
    let mut song = Song::new(1);
    song.limiter = false;
    let mut pool = SamplePool::default();
    let decoded = sound();
    pool.insert(
        "tone.wav",
        SampleData {
            frames: decoded.samples.as_chunks::<2>().0.to_vec(),
        },
    );
    pool.insert_analysis(Arc::new(Analysis::of(TONE, &decoded)));
    let number = song.bank.add(BankEntry::of_file("tone.wav", TONE)).unwrap();
    let track = &mut song.tracks[0];
    track.machine = Machine::Sampler;
    track.set_setting(SettingId::SAMPLE, number);
    track.inserts[0] = Insert::Distort(Distort {
        amount: 0xD0,
        ..Distort::DEFAULT
    });
    let samples = Arc::new(pool);
    let version = Arc::new(Published::new(Arc::new(song.clone()), Arc::clone(&samples)));
    let (handle, realtime) = connect(Engine::new(RATE, version));
    let mut app = crate::common::new_app(song, None, samples, handle, RATE);
    app.services.use_render_cache(None);
    keys(&mut app, "Space 0");
    assert_eq!(app.modes.view, View::Sample);
    command(&mut app, "slice 4");
    command(&mut app, "sample bars 1");
    (app, realtime)
}

fn keys(app: &mut App, names: &str) {
    for key in parse_sequence(names).unwrap() {
        app.key(key, Instant::now());
        app.key_released(key, Instant::now());
    }
}

fn typed(app: &mut App, text: &str) {
    for c in text.chars() {
        app.key(Key::new(KeyCode::Char(c)), Instant::now());
    }
}

fn command(app: &mut App, line: &str) {
    keys(app, ":");
    typed(app, line);
    app.key(Key::new(KeyCode::Enter), Instant::now());
}

fn steps(app: &App) -> Vec<Step> {
    app.song().bank.get(1).unwrap().edit.recipe.steps.clone()
}

/// How entry `01` plays once its render is in: its render's length and each slice's start in it.
fn played(app: &mut App) -> (usize, Vec<u64>) {
    app.services.finish_renders();
    let entry = app.song().bank.get(1).unwrap().clone();
    let key = render_key(app.song(), 1, &entry);
    let playable = Playable::rendered(&entry, &app.services.samples, key, None).unwrap();
    assert!(!playable.pending, "rendered");
    let length = app
        .services
        .samples
        .get(playable.sample)
        .unwrap()
        .frames
        .len();
    let starts = playable.spans.iter().map(|span| span.start).collect();
    (length, starts)
}

/// Whether each frame is within `by` of the one it should be.
fn near(found: &[u64], wanted: &[u64], by: u64) -> bool {
    found.len() == wanted.len()
        && found
            .iter()
            .zip(wanted)
            .all(|(found, wanted)| found.abs_diff(*wanted) <= by)
}

#[test]
fn a_stretch_by_a_speed_scales_the_length_and_the_slices_land_on_the_scaled_frames() {
    let (mut app, _realtime) = on_page();
    command(&mut app, "stretch 0.5");
    assert!(
        app.services.status.contains("plays at 0.500x"),
        "{}",
        app.services.status
    );
    assert_eq!(
        steps(&app),
        [Step::Stretch {
            to: StretchTo::Speed(500),
            quality: Quality::Normal,
        }]
    );
    let (length, starts) = played(&mut app);
    assert!(length.abs_diff(2 * LENGTH) <= 2, "{length} frames");
    assert!(near(&starts, &[0, 24_000, 48_000, 72_000], 1), "{starts:?}");
    command(&mut app, "stretch 1.25x high");
    let (length, starts) = played(&mut app);
    assert!(length.abs_diff(38_400) <= 2, "{length} frames");
    assert!(near(&starts, &[0, 9600, 19_200, 28_800], 1), "{starts:?}");
    command(&mut app, "stretch off");
    assert!(steps(&app).is_empty());
}

#[test]
fn a_shifted_sample_keeps_its_length_and_slices() {
    let (mut app, _realtime) = on_page();
    command(&mut app, "shift -5 formant");
    assert!(
        app.services
            .status
            .contains("shifted -5 st, its formants kept"),
        "{}",
        app.services.status
    );
    let (length, starts) = played(&mut app);
    assert_eq!(length, LENGTH);
    assert_eq!(starts, [0, QUARTER, 2 * QUARTER, 3 * QUARTER]);
    let entry = app.song().bank.get(1).unwrap().clone();
    let key = render_key(app.song(), 1, &entry).unwrap();
    let render = app.services.samples.render(key).unwrap();
    assert_ne!(
        app.services.samples.get(render).unwrap().frames,
        sound().samples.as_chunks::<2>().0.to_vec(),
        "the pitch moved"
    );
    command(&mut app, "shift off");
    assert!(steps(&app).is_empty());
}

#[test]
fn a_loop_fitted_to_the_tempo_renders_again_when_it_changes_and_undoing_it_hits_the_cache() {
    let (mut app, _realtime) = on_page();
    // A second said to last a bar is 240 BPM: at the song's 120 it's twice as long.
    command(&mut app, "stretch tempo");
    let (length, starts) = played(&mut app);
    assert!(length.abs_diff(2 * LENGTH) <= 2, "{length} frames");
    assert!(near(&starts, &[0, 24_000, 48_000, 72_000], 1), "{starts:?}");
    let rendered = app.services.renderer.rendered;
    let entry = app.song().bank.get(1).unwrap().clone();
    let at_120 = render_key(app.song(), 1, &entry).unwrap();
    command(&mut app, "bpm 160");
    let at_160 = render_key(app.song(), 1, &entry).unwrap();
    assert_ne!(at_160, at_120, "the tempo is in its key");
    assert!(app.services.render_pending(1));
    // While its render is on its way, it plays the one before, its slices where they were.
    let waiting =
        Playable::rendered(&entry, &app.services.samples, Some(at_160), Some(at_120)).unwrap();
    assert!(waiting.pending);
    assert_eq!(waiting.render, Some(at_120));
    assert!(near(
        &waiting
            .spans
            .iter()
            .map(|span| span.start)
            .collect::<Vec<_>>(),
        &[0, 24_000, 48_000, 72_000],
        1
    ));
    let (length, starts) = played(&mut app);
    assert!(length.abs_diff(72_000) <= 2, "{length} frames at 160 BPM");
    assert!(near(&starts, &[0, 18_000, 36_000, 54_000], 1), "{starts:?}");
    assert_eq!(app.services.renderer.rendered, rendered + 1);
    keys(&mut app, "u");
    assert_eq!(app.song().millibpm, 120_000);
    assert!(
        !app.services.render_pending(1),
        "in memory, so nothing to wait for"
    );
    app.services.finish_renders();
    assert_eq!(
        app.services.renderer.rendered,
        rendered + 1,
        "nothing rendered again"
    );
}

#[test]
fn a_stretch_by_a_speed_keeps_its_render_through_a_tempo_change() {
    let (mut app, _realtime) = on_page();
    command(&mut app, "stretch 0.8");
    app.services.finish_renders();
    command(&mut app, "bpm 150");
    assert!(!app.services.render_pending(1));
}

#[test]
fn the_strip_sets_the_stretch_and_shift_and_enter_keeps_them() {
    let (mut app, _realtime) = on_page();
    command(&mut app, "stretch");
    assert!(app.sample_page.stretch.is_some(), "{}", app.services.status);
    assert_eq!(
        app.sample_page.badge(app.modes.view, app.modes.mode),
        Some("STRETCH")
    );
    // Stretch from 1.000x down ten steps of a hundredth, then along to Shift and up a fifth.
    keys(&mut app, "1 0 -");
    keys(&mut app, "l 7 =");
    keys(&mut app, "l l =");
    assert!(steps(&app).is_empty(), "nothing kept yet");
    let strip = app.sample_page.stretch.as_ref().unwrap();
    assert_eq!(strip.spec.to, Some(StretchTo::Speed(900)));
    assert_eq!((strip.spec.semitones, strip.spec.formant), (7, true));
    keys(&mut app, "Enter");
    assert!(app.sample_page.stretch.is_none());
    assert_eq!(steps(&app).len(), 2);
    let (length, starts) = played(&mut app);
    assert!(length.abs_diff(53_333) <= 2, "{length}");
    assert_eq!(starts.len(), 4);
    keys(&mut app, "u");
    assert!(steps(&app).is_empty());
    // `K` on the waveform lists them after the settings, and a value from the strip's own `K`.
    keys(&mut app, "K");
    let picker = app.overlays.picker.as_ref().unwrap();
    assert!(
        picker
            .items()
            .iter()
            .any(|item| item.pick == Pick::StretchStrip(StretchField::Shift))
    );
    crate::common::special(&mut app, KeyCode::Esc);
    command(&mut app, "stretch");
    keys(&mut app, "K");
    let picker = app.overlays.picker.as_ref().unwrap();
    assert!(
        picker.items().iter().any(|item| item.pick
            == Pick::StretchValue {
                field: StretchField::Stretch,
                value: 0
            }),
        "the tempo is listed"
    );
    crate::common::special(&mut app, KeyCode::Esc);
    crate::common::special(&mut app, KeyCode::Esc);
    assert!(app.sample_page.stretch.is_none(), "Esc leaves it");
    assert!(steps(&app).is_empty());
}

#[test]
fn unfreezing_leaves_the_stretch_and_a_freeze_after_it_finds_its_region() {
    let (mut app, _realtime) = on_page();
    command(&mut app, "freeze 1 0ms");
    command(&mut app, "stretch 0.5");
    assert!(matches!(
        steps(&app)[..],
        [Step::Stretch { .. }, Step::Freeze { .. }]
    ));
    let (length, _) = played(&mut app);
    assert!(
        length.abs_diff(2 * LENGTH) <= 2,
        "the freeze over the stretched sound"
    );
    command(&mut app, "unfreeze");
    assert!(matches!(steps(&app)[..], [Step::Stretch { .. }]));
    command(&mut app, "unfreeze");
    assert!(app.services.status.contains("isn't frozen"));
}
