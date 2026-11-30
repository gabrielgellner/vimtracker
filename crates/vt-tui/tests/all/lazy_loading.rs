//! Lazy loading (#287): a song's files open with their first second decoded, play at once, and
//! decode the rest in the background; a render waits for them all; and one memory budget lets go
//! of what's cheapest to make again, never what the song plays.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use vt_engine::engine::Engine;
use vt_engine::link::{Command, Realtime, connect};
use vt_engine::published::Published;
use vt_engine::render::render_frames;
use vt_model::action::Action;
use vt_model::decoding::Pending;
use vt_model::project;
use vt_model::samples::SamplePool;
use vt_model::song::Song;
use vt_tui::app::App;
use vt_tui::run::{RenderRequest, render};

use crate::common::{block, command, folder, new_app, press};

const RATE: u32 = 48_000;

/// A mono 16-bit file at the program's rate, so many seconds of a tone that differs file to file.
fn tone(path: &Path, seconds: f32, pitch: f32) {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: RATE,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(path, spec).unwrap();
    for at in 0..(seconds * RATE as f32) as usize {
        let value = (at as f32 * pitch * 0.001).sin() * 12_000.0;
        writer.write_sample(value as i16).unwrap();
    }
    writer.finalize().unwrap();
}

/// A saved project whose tracks each play one of its files, so many seconds long, from the first
/// row.
fn project(seconds: &[f32]) -> (PathBuf, Song) {
    let folder = folder();
    std::fs::create_dir_all(folder.join("samples")).unwrap();
    let mut song = Song::new(seconds.len());
    song.limiter = false;
    for (track, length) in seconds.iter().enumerate() {
        let path = format!("samples/{track}.wav");
        tone(&folder.join(&path), *length, 20.0 + track as f32 * 7.0);
        song.sample_on(track, &path).unwrap();
        let phrase = Arc::make_mut(song.tracks[track].phrases.get_mut(&0).unwrap());
        *phrase.step_mut(0).unwrap() = "C-3 -- --- --- ---".parse().unwrap();
    }
    project::create_project(&folder, &song).unwrap();
    (folder, song)
}

/// An app with no song open yet, connected to an engine at the program's rate.
fn app() -> (App, Realtime) {
    let song = Song::new(1);
    let samples = Arc::new(SamplePool::default());
    let version = Arc::new(Published::new(Arc::new(song.clone()), Arc::clone(&samples)));
    let (handle, realtime) = connect(Engine::new(RATE, version));
    (new_app(song, None, samples, handle, RATE), realtime)
}

/// Done when a song of many long files opens and plays before they've all decoded: what's decoded
/// as it opens is each file's first second, a third of the work here, and what plays then is what
/// plays with every file whole.
#[test]
fn a_song_of_long_files_is_ready_after_a_third_of_the_decoding_and_plays_the_same() {
    let (folder, song) = project(&[3.0; 6]);
    let mut pool = SamplePool::default();
    let (pending, errors) = project::open_samples(Some(&folder), &song, RATE, &mut pool);
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(pending.len(), 6);
    let ready: u64 = pending.iter().map(Pending::decoded).sum();
    let total: u64 = pending.iter().map(Pending::length).sum();
    assert_eq!(ready, 6 * u64::from(RATE), "each file's first second");
    assert_eq!(total, 3 * ready, "of three each");
    // Whole, as a render of the song loads them.
    let mut whole = SamplePool::default();
    assert!(project::load_samples(Some(&folder), &song, RATE, &mut whole).is_empty());
    let play = |pool: &SamplePool| {
        let version = Published::new(Arc::new(song.clone()), Arc::new(pool.clone()));
        render_frames(Arc::new(version), RATE, RATE as usize / 2)
    };
    let lazily = play(&pool);
    assert!(lazily.iter().any(|sample| *sample != 0.0), "it plays");
    assert_eq!(lazily, play(&whole), "the same as with every file whole");
    // Decoded to its end, each file's sound is the one loading it whole gives.
    for mut more in pending {
        more.finish().unwrap();
        assert!(pool.finish_decoding(more.id, more.whole()));
        let loaded = whole.id_of(&more.path).unwrap();
        assert_eq!(pool.get(more.id), whole.get(loaded), "{}", more.path);
    }
    std::fs::remove_dir_all(&folder).unwrap();
}

/// The app opens a project lazily, plays at once, and its files come in whole in the background,
/// voices reading on through the change.
#[test]
fn a_project_opened_plays_while_its_files_decode_in_the_background() {
    let (folder, _) = project(&[2.5, 3.0]);
    let (mut app, mut realtime) = app();
    command(&mut app, &format!("e {}", folder.display()));
    let id = app.services.samples.id_of("samples/1.wav").unwrap();
    assert!(
        app.services.song_loader.is_loading("samples/1.wav")
            || app.services.samples.get(id).is_some(),
        "decoding, or already done"
    );
    app.services.handle.send(Command::PlayFrom { step: 0 });
    let until = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while app.services.song_loader.is_waiting() && std::time::Instant::now() < until {
        block(&mut realtime, &mut app);
    }
    assert!(!app.services.song_loader.is_waiting());
    let mut whole = SamplePool::default();
    project::load_samples(Some(&folder), app.song(), RATE, &mut whole);
    for path in ["samples/0.wav", "samples/1.wav"] {
        let lazily = app
            .services
            .samples
            .get(app.services.samples.id_of(path).unwrap());
        assert_eq!(lazily, whole.get(whole.id_of(path).unwrap()), "{path}");
    }
    std::fs::remove_dir_all(&folder).unwrap();
}

/// `:render` waits for every file to finish decoding, so it writes the very bytes a render of
/// the saved project does, however far the background had got: here, nowhere past the starts.
#[test]
fn render_waits_for_every_file_to_finish_decoding() {
    let (folder, _) = project(&[3.0, 2.0, 4.0]);
    let (mut app, _realtime) = app();
    app.services.song_loader.hold(true);
    command(&mut app, &format!("e {}", folder.display()));
    assert!(
        app.services.song_loader.is_waiting(),
        "held past the starts"
    );
    let lazily = folder.join("lazily.wav");
    command(&mut app, &format!("render {} --rows 48", lazily.display()));
    assert!(
        app.services.status.contains("Rendered"),
        "{}",
        app.services.status
    );
    assert!(
        !app.services.song_loader.is_waiting(),
        "every file finished"
    );
    let whole = folder.join("whole.wav");
    render(&RenderRequest {
        project: folder.clone(),
        out: whole.clone(),
        rate: RATE,
        rows: Some(48),
        seed: None,
        tail: false,
        stems: false,
        split: false,
    })
    .unwrap();
    let written = std::fs::read(&lazily).unwrap();
    assert!(written.len() > RATE as usize * 5, "past the files' starts");
    assert_eq!(written, std::fs::read(&whole).unwrap());
    app.services.song_loader.hold(false);
    std::fs::remove_dir_all(&folder).unwrap();
}

/// Memory stays within the budget with more sample data than it holds: files only the undo
/// history plays go, the song's stay, and undo opens a file let go of again, to the same frames.
#[test]
fn the_memory_budget_lets_go_of_files_the_song_no_longer_plays_and_undo_brings_them_back() {
    // Four files of a second, 384 KB each: 1.5 MB, over a budget of 1 MB.
    let (folder, _) = project(&[1.0; 4]);
    let (mut app, mut realtime) = app();
    app.services.settings.memory_mb = 1;
    command(&mut app, &format!("e {}", folder.display()));
    let before: Vec<_> = (0..4)
        .map(|at| {
            let path = format!("samples/{at}.wav");
            let id = app.services.samples.id_of(&path).unwrap();
            app.services.samples.get(id).unwrap().clone()
        })
        .collect();
    // All four play, so all are pinned, over the budget as they are.
    block(&mut realtime, &mut app);
    block(&mut realtime, &mut app);
    assert!(app.services.renderer.tier.bytes() > 1024 * 1024);
    assert!((0..4).all(|at| {
        app.services
            .samples
            .id_of(&format!("samples/{at}.wav"))
            .is_some()
    }));
    // The song stops playing the last three, which only its undo history then plays.
    let remove = (2..=4)
        .map(|number| Action::SetBankEntry {
            number,
            entry: None,
        })
        .collect();
    app.services.apply(&Action::Batch(remove));
    block(&mut realtime, &mut app);
    block(&mut realtime, &mut app);
    assert!(
        app.services.renderer.tier.bytes() <= 1024 * 1024,
        "{} bytes held",
        app.services.renderer.tier.bytes()
    );
    assert!(
        app.services.samples.id_of("samples/0.wav").is_some(),
        "the song's stays"
    );
    let gone = (1..4)
        .filter(|at| {
            app.services
                .samples
                .id_of(&format!("samples/{at}.wav"))
                .is_none()
        })
        .count();
    assert_eq!(gone, 2, "only as many as bring it within the budget");
    // Undo plays them again: they're opened again and decoded to the same frames.
    press(&mut app, "u");
    app.services.finish_loading();
    for (at, frames) in before.iter().enumerate() {
        let path = format!("samples/{at}.wav");
        let id = app.services.samples.id_of(&path).expect("opened again");
        assert_eq!(app.services.samples.get(id), Some(frames), "{path}");
    }
    std::fs::remove_dir_all(&folder).unwrap();
}
