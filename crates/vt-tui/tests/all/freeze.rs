//! Freezing a sample through slot effects (#281): a recipe step, rendered off the edit thread into
//! the render cache, in memory and on disk, which undo, redo and reopening the song find there.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use ratatui::crossterm::event::KeyCode;
use vt_engine::engine::Engine;
use vt_engine::link::{Realtime, connect};
use vt_engine::published::{Published, render_key};
use vt_model::bank::{BankEntry, ContentHash};
use vt_model::insert::{Distort, Insert};
use vt_model::recipe::{Reverse, Step};
use vt_model::sample::SampleData;
use vt_model::samples::SamplePool;
use vt_model::settings::SettingId;
use vt_model::song::{Machine, Song};
use vt_tui::app::App;
use vt_tui::input::keys::parse_sequence;

use crate::common::{command, folder, new_app};

const RATE: u32 = 48_000;

/// Noise from a fixed seed, a tenth of a second of it.
fn noise() -> SampleData {
    let mut state: u32 = 0x1234_5678;
    let frames = (0..4800)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            let value = (state as f32 / u32::MAX as f32 - 0.5) * 0.8;
            [value, value * 0.5]
        })
        .collect();
    SampleData { frames }
}

/// A song whose one sampler track plays bank entry `01`, a file of noise, on its first row, with
/// a distortion in its first slot. Frozen through that slot already, if `frozen`.
fn song(frozen: bool) -> Song {
    let mut song = Song::new(1);
    song.limiter = false;
    let mut entry = BankEntry::of_file("noise.wav", ContentHash(0x0123));
    if frozen {
        entry.edit.recipe.steps.push(Step::Freeze {
            chain: vec![crushed()],
            range: None,
            tail_ms: 100,
            reverse: Reverse::Off,
        });
    }
    song.bank.set(1, Some(entry));
    let track = &mut song.tracks[0];
    track.machine = Machine::Sampler;
    track.set_setting(SettingId::SAMPLE, 1);
    track.inserts[0] = crushed();
    let phrase = Arc::make_mut(track.phrases.get_mut(&0).unwrap());
    *phrase.step_mut(0).unwrap() = "C-3 -- --- --- ---".parse().unwrap();
    song
}

fn crushed() -> Insert {
    Insert::Distort(Distort {
        amount: 0xD0,
        ..Distort::DEFAULT
    })
}

/// An app on that song, keeping renders in `cache` if it's given, and only in memory if not.
fn app(song: Song, cache: Option<&Path>) -> (App, Realtime) {
    let mut pool = SamplePool::default();
    pool.insert("noise.wav", noise());
    let samples = Arc::new(pool);
    let version = Arc::new(Published::new(Arc::new(song.clone()), Arc::clone(&samples)));
    let (handle, realtime) = connect(Engine::new(RATE, version));
    let mut app = new_app(song, None, samples, handle, RATE);
    app.services.use_render_cache(cache.map(Path::to_path_buf));
    (app, realtime)
}

fn keys(app: &mut App, names: &str) {
    for key in parse_sequence(names).unwrap() {
        app.key(key, Instant::now());
        app.key_released(key, Instant::now());
    }
}

/// The song rendered with `:render`, four rows of it, as bytes.
fn rendered(app: &mut App, name: &str) -> Vec<u8> {
    let path: PathBuf =
        std::env::temp_dir().join(format!("vt-freeze-{}-{name}.wav", std::process::id()));
    let _ = std::fs::remove_file(&path);
    command(app, &format!("render {} --rows 4", path.display()));
    assert!(
        app.services.status.contains("Rendered"),
        "{}",
        app.services.status
    );
    let bytes = std::fs::read(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    bytes
}

#[test]
fn a_frozen_sample_plays_its_render_and_unfreezes() {
    let (mut app, _realtime) = app(song(false), None);
    command(&mut app, "freeze 1 100ms");
    assert!(
        app.services.status.contains("frozen through Distort"),
        "{}",
        app.services.status
    );
    let entry = app.song().bank.get(1).unwrap().clone();
    assert_eq!(entry.edit.recipe.steps.len(), 1);
    app.services.finish_renders();
    assert!(!app.services.render_pending(1));
    let key = render_key(app.song(), 1, &entry).unwrap();
    let id = app
        .services
        .samples
        .render(key)
        .expect("the render is in the pool");
    let render = app.services.samples.get(id).unwrap();
    assert_eq!(render.frames.len(), 4800 + 4800, "with its 100 ms tail");
    assert_ne!(
        render.frames[..4800],
        noise().frames[..],
        "through the distortion"
    );
    command(&mut app, "unfreeze");
    assert!(app.song().bank.get(1).unwrap().edit.recipe.is_empty());
    command(&mut app, "unfreeze");
    assert!(app.services.status.contains("isn't frozen"));
}

#[test]
fn undo_and_redo_of_a_freeze_come_from_the_cache_at_once() {
    let (mut app, _realtime) = app(song(false), None);
    command(&mut app, "freeze");
    app.services.finish_renders();
    assert_eq!(app.services.renderer.rendered, 1);
    // A change to the recipe renders again, and undoing it finds the first in memory.
    command(&mut app, "freeze 1 0ms");
    app.services.finish_renders();
    assert_eq!(app.services.renderer.rendered, 2);
    keys(&mut app, "u");
    assert!(
        !app.services.render_pending(1),
        "in memory, so nothing to wait for"
    );
    keys(&mut app, "C-r");
    assert!(!app.services.render_pending(1));
    keys(&mut app, "u u");
    assert!(app.song().bank.get(1).unwrap().edit.recipe.is_empty());
    keys(&mut app, "C-r");
    assert!(!app.services.render_pending(1));
    app.services.finish_renders();
    assert_eq!(app.services.renderer.rendered, 2, "nothing rendered again");
}

#[test]
fn a_render_survives_reopening_the_song_from_the_disk_cache() {
    let cache = folder();
    let (mut first, _realtime) = app(song(true), Some(&cache));
    first.services.finish_renders();
    assert_eq!(
        (
            first.services.renderer.rendered,
            first.services.renderer.cached
        ),
        (1, 0)
    );
    let files = std::fs::read_dir(&cache).unwrap().count();
    assert_eq!(files, 1, "one WAV in the renders folder");
    let (mut again, _realtime) = app(song(true), Some(&cache));
    again.services.finish_renders();
    assert_eq!(
        (
            again.services.renderer.rendered,
            again.services.renderer.cached
        ),
        (0, 1),
        "read from disk, not rendered"
    );
    let key = render_key(again.song(), 1, again.song().bank.get(1).unwrap()).unwrap();
    let from_disk = again.services.samples.render(key).unwrap();
    let made = first.services.samples.render(key).unwrap();
    assert_eq!(
        again.services.samples.get(from_disk),
        first.services.samples.get(made)
    );
    std::fs::remove_dir_all(&cache).unwrap();
}

#[test]
fn render_waits_so_pending_renders_change_nothing() {
    let (mut settled, _realtime) = app(song(true), None);
    settled.services.finish_renders();
    let none_pending = rendered(&mut settled, "settled");
    let (mut fresh, _realtime) = app(song(true), None);
    assert!(
        fresh.services.render_pending(1),
        "still rendering as it starts"
    );
    let pending = rendered(&mut fresh, "fresh");
    assert_eq!(pending, none_pending);
    let (mut dry, _realtime) = app(song(false), None);
    assert_ne!(
        rendered(&mut dry, "dry"),
        none_pending,
        "the freeze is heard"
    );
}

#[test]
fn a_pending_render_is_marked_in_the_bank_list_and_on_the_sound_page() {
    let (mut app, _realtime) = app(song(true), None);
    let waiting = vt_tui::widgets::glyphs::WAITING;
    let marked = |app: &mut App| {
        command(app, "bank");
        let picker = app.overlays.picker.as_ref().unwrap();
        let listed = picker.items()[1].label.contains(waiting);
        crate::common::special(app, KeyCode::Esc);
        keys(app, "Space t");
        let shown = crate::common::track_page_text(app)
            .concat()
            .contains(waiting);
        (listed, shown)
    };
    assert_eq!(marked(&mut app), (true, true));
    app.services.finish_renders();
    assert_eq!(marked(&mut app), (false, false));
}

#[test]
fn the_memory_budget_lets_go_of_old_renders_and_never_the_songs() {
    let (mut app, mut realtime) = app(song(false), None);
    app.services.settings.memory_mb = 0;
    command(&mut app, "freeze");
    app.services.finish_renders();
    let entry = |app: &App| app.song().bank.get(1).unwrap().clone();
    let first = render_key(app.song(), 1, &entry(&app)).unwrap();
    command(&mut app, "freeze 1 0ms");
    app.services.finish_renders();
    let second = render_key(app.song(), 1, &entry(&app)).unwrap();
    assert!(app.services.samples.render(first).is_some());
    // Once the engine has taken the newest version and plays neither, the old one goes.
    crate::common::block(&mut realtime, &mut app);
    crate::common::block(&mut realtime, &mut app);
    assert!(
        app.services.samples.render(first).is_none(),
        "over the budget"
    );
    assert!(
        app.services.samples.render(second).is_some(),
        "the song's stays"
    );
    // Undoing back to it renders it again.
    keys(&mut app, "u");
    assert!(app.services.render_pending(1));
    app.services.finish_renders();
    assert!(app.services.samples.render(first).is_some());
}
