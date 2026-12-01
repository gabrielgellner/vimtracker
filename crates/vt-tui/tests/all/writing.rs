//! Resample, bake, export and clean (#283): the only commands that write audio, each into a new
//! file. A resampled or baked entry plays the very frames it played before, every source's bytes
//! are left as they were, exports read back through #279's own readers with their slices, and
//! `:clean` offers only what nothing refers to, the undo history included.
//!
//! The entries here are frozen and cut from two files, as #281 and #280 make them. The issue's
//! stretched entries wait for the stretch modes, #284 and #285.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use vt_engine::engine::Engine;
use vt_engine::link::{Realtime, connect};
use vt_engine::published::{Published, render_key};
use vt_model::bank::{BankEntry, ContentHash, PlayParams, Segment, Source, Timeline};
use vt_model::insert::{Distort, Insert};
use vt_model::playable::{Playable, Span};
use vt_model::recipe::{Reverse, Step};
use vt_model::sample::load_sample;
use vt_model::samples::{Rates, SamplePool};
use vt_model::seeding;
use vt_model::settings::SettingId;
use vt_model::song::{Machine, Song};
use vt_model::writing::{Depth, OCTATRACK_RATE, wav_bytes};
use vt_tui::app::App;
use vt_tui::input::keys::parse_sequence;

use crate::common::{command, folder, new_app};

const RATE: u32 = 48_000;

/// Noise from a seed, a tenth of a second of it.
fn noise(seed: u32) -> Vec<[f32; 2]> {
    let mut state = seed;
    (0..4800)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            let value = (state as f32 / u32::MAX as f32 - 0.5) * 0.8;
            [value, value * 0.5]
        })
        .collect()
}

fn crushed() -> Insert {
    Insert::Distort(Distort {
        amount: 0xD0,
        ..Distort::DEFAULT
    })
}

/// A project with `one.wav` and `two.wav` in its `samples/`, and a song whose one sampler track
/// plays entry `01` on its first row, as `edit` leaves it.
struct Project {
    folder: PathBuf,
    sources: BTreeMap<PathBuf, Vec<u8>>,
}

impl Project {
    fn new() -> Self {
        let folder = folder();
        let samples = folder.join("samples");
        std::fs::create_dir_all(&samples).unwrap();
        let mut sources = BTreeMap::new();
        for (name, seed) in [("one.wav", 0x1234_5678), ("two.wav", 0x0BAD_F00D)] {
            let bytes = wav_bytes(&noise(seed), RATE, Depth::Float).unwrap();
            std::fs::write(samples.join(name), &bytes).unwrap();
            sources.insert(samples.join(name), bytes);
        }
        Self { folder, sources }
    }

    fn source(&self, name: &str) -> Source {
        let bytes = &self.sources[&self.folder.join("samples").join(name)];
        Source {
            path: format!("samples/{name}"),
            hash: ContentHash::of(bytes),
        }
    }

    /// An app on a song playing entry `01`, `edit` making it.
    fn app(&self, edit: impl FnOnce(&mut BankEntry)) -> (App, Realtime) {
        let mut song = Song::new(1);
        song.limiter = false;
        let mut entry = BankEntry::of_file("samples/one.wav", self.source("one.wav").hash);
        entry.name = "break".to_owned();
        edit(&mut entry);
        song.bank.set(1, Some(entry));
        let track = &mut song.tracks[0];
        track.machine = Machine::Sampler;
        track.set_setting(SettingId::SAMPLE, 1);
        let phrase = Arc::make_mut(track.phrases.get_mut(&0).unwrap());
        *phrase.step_mut(0).unwrap() = "C-3 -- --- --- ---".parse().unwrap();
        let mut pool = SamplePool::default();
        for name in ["one.wav", "two.wav"] {
            let path = format!("samples/{name}");
            pool.load(&path, &self.folder.join(&path), RATE).unwrap();
        }
        // As opening the song does, a timeline cut from files is composed from them.
        if let Some(composed) = vt_model::timeline::compose_bank(&song.bank, &pool, RATE) {
            pool = composed;
        }
        let samples = Arc::new(pool);
        let version = Arc::new(Published::new(Arc::new(song.clone()), Arc::clone(&samples)));
        let (handle, realtime) = connect(Engine::new(RATE, version));
        let mut app = new_app(song, Some(self.folder.clone()), samples, handle, RATE);
        app.services.use_render_cache(None);
        app.services.finish_renders();
        (app, realtime)
    }

    /// Every source still holds the bytes it was made with.
    fn sources_unchanged(&self) {
        for (file, bytes) in &self.sources {
            assert_eq!(&std::fs::read(file).unwrap(), bytes, "{}", file.display());
        }
    }

    /// The files in `samples/`, by name.
    fn files(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.folder.join("samples"))
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// Frozen through a distortion with a 50 ms tail.
fn frozen(entry: &mut BankEntry) {
    entry.edit.recipe.steps.push(Step::Freeze {
        chain: vec![crushed()],
        range: None,
        tail_ms: 50,
        reverse: Reverse::Off,
    });
}

/// A timeline of part of `one.wav` and part of `two.wav`, turned round.
fn stitched(project: &Project) -> impl FnOnce(&mut BankEntry) {
    let one = project.source("one.wav");
    let two = project.source("two.wav");
    move |entry: &mut BankEntry| {
        entry.edit.timeline = Timeline {
            segments: vec![
                Segment {
                    len: Some(3000),
                    ..Segment::whole(one)
                },
                Segment {
                    start: 500,
                    len: Some(2000),
                    reverse: true,
                    ..Segment::whole(two)
                },
            ],
        };
    }
}

/// What an entry plays: its sound as the pool holds it, and its spans.
fn plays(app: &App, number: u8) -> (Vec<[f32; 2]>, Vec<Span>) {
    let song = app.song();
    let entry = song.bank.get(number).unwrap();
    let key = render_key(song, number, entry);
    let playable = Playable::rendered(entry, &app.services.samples, key, None).unwrap();
    assert!(!playable.pending);
    let frames = app
        .services
        .samples
        .get(playable.sample)
        .unwrap()
        .frames
        .clone();
    (frames, playable.spans.to_vec())
}

/// The song rendered with `:render`, four rows of it, as bytes.
fn rendered(app: &mut App, name: &str) -> Vec<u8> {
    let path = std::env::temp_dir().join(format!("vt-writing-{}-{name}.wav", std::process::id()));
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

fn keys(app: &mut App, names: &str) {
    for key in parse_sequence(names).unwrap() {
        app.key(key, Instant::now());
        app.key_released(key, Instant::now());
    }
}

fn status(app: &App) -> &str {
    &app.services.status
}

/// A folder of the test's own, outside the project, for exports.
fn outside() -> PathBuf {
    let path = folder();
    std::fs::create_dir_all(&path).unwrap();
    path
}

#[test]
fn a_baked_entry_plays_the_same_frames_and_undo_brings_its_recipe_back() {
    let project = Project::new();
    let one = project.source("one.wav");
    let (mut app, _realtime) = project.app(|entry| {
        frozen(entry);
        stitched(&project)(entry);
    });
    command(&mut app, "slice 4");
    command(&mut app, "mark a 2");
    let before = plays(&app, 1);
    let song_before = rendered(&mut app, "bake-before");
    let entry_before = app.song().bank.get(1).unwrap().clone();
    command(&mut app, "bake");
    assert!(
        status(&app).contains("baked into samples/break-"),
        "{}",
        status(&app)
    );
    let baked = app.song().bank.get(1).unwrap().clone();
    assert!(baked.edit.recipe.is_empty());
    assert!(baked.edit.timeline.is_plain());
    assert_eq!(baked.edit.points.marked('a'), Some(2));
    assert_eq!(plays(&app, 1), before, "the same frames, the same spans");
    assert_eq!(rendered(&mut app, "bake-after"), song_before);
    project.sources_unchanged();
    let file = baked.source().unwrap().path.clone();
    assert_eq!(
        project.files().len(),
        3,
        "one new file: {:?}",
        project.files()
    );
    // Its cue chunks are its slices.
    let written = project.folder.join(&file);
    let bytes = std::fs::read(&written).unwrap();
    let seed = seeding::seed(&written, &bytes, before.0.len() as u64);
    assert_eq!(seed.points.slices.len(), 4);
    assert_eq!(seed.points.marked('a'), Some(2));
    // One undo step brings the recipe and the timeline back, and the file stays.
    keys(&mut app, "u");
    assert_eq!(app.song().bank.get(1).unwrap(), &entry_before);
    assert!(written.exists());
    assert_eq!(plays(&app, 1), before);
    // Baking the same again finds its file.
    command(&mut app, "bake");
    assert!(status(&app).contains("already there"), "{}", status(&app));
    assert_eq!(project.files().len(), 3);
    // Something plain has nothing to bake.
    keys(&mut app, "u");
    app.services.apply(&vt_model::action::Action::SetBankEntry {
        number: 1,
        entry: Some(BankEntry::of_file(one.path.clone(), one.hash)),
    });
    command(&mut app, "bake");
    assert!(status(&app).contains("nothing to bake"), "{}", status(&app));
    project.sources_unchanged();
}

#[test]
fn a_resampled_entry_plays_the_same_as_the_original() {
    let project = Project::new();
    let (mut app, _realtime) = project.app(|entry| {
        frozen(entry);
        stitched(&project)(entry);
        entry.edit.play = PlayParams {
            gain_db: -3.0,
            tune: 2,
            fade_out: 300,
            ..PlayParams::default()
        };
    });
    command(&mut app, "slice 3");
    let original = app.song().bank.get(1).unwrap().clone();
    let before = plays(&app, 1);
    let song_before = rendered(&mut app, "resample-before");
    command(&mut app, "resample");
    assert!(
        status(&app).contains("Sample 02 is 01 resampled"),
        "{}",
        status(&app)
    );
    assert_eq!(
        app.song().bank.get(1),
        Some(&original),
        "the first is untouched"
    );
    assert_eq!(
        app.song().tracks[0].sample(),
        2,
        "the track plays the new one"
    );
    let new = app.song().bank.get(2).unwrap();
    assert!(new.edit.recipe.is_empty() && new.edit.timeline.is_plain());
    assert_eq!(plays(&app, 2), before);
    assert_eq!(rendered(&mut app, "resample-after"), song_before);
    project.sources_unchanged();
    // One undo step takes it all back, and the file stays.
    keys(&mut app, "u");
    assert!(app.song().bank.get(2).is_none());
    assert_eq!(app.song().tracks[0].sample(), 1);
    assert_eq!(project.files().len(), 3);
}

#[test]
fn resampling_with_its_settings_printed_in_plays_them_plainly() {
    let project = Project::new();
    let (mut app, _realtime) = project.app(|entry| {
        entry.edit.play = PlayParams {
            gain_db: -6.0,
            reverse: true,
            ..PlayParams::default()
        };
    });
    let (frames, _) = plays(&app, 1);
    command(&mut app, "resample play");
    assert!(status(&app).contains("printed in"), "{}", status(&app));
    let new = app.song().bank.get(2).unwrap().clone();
    assert_eq!(new.edit.play, PlayParams::default());
    let (printed, spans) = plays(&app, 2);
    assert_eq!(spans, [Span::whole(printed.len() as u64)]);
    assert_eq!(printed.len(), frames.len());
    let gain = 10_f32.powf(-6.0 / 20.0);
    assert_eq!(printed[0], [frames[4799][0] * gain, frames[4799][1] * gain]);
    assert_eq!(printed[4799], [frames[0][0] * gain, frames[0][1] * gain]);
    project.sources_unchanged();
}

#[test]
fn exports_read_back_with_their_slices_and_never_land_on_a_source() {
    let project = Project::new();
    let (mut app, _realtime) = project.app(frozen);
    command(&mut app, "slice 4");
    command(&mut app, "mark b 1");
    let (frames, spans) = plays(&app, 1);
    let starts: Vec<u64> = app
        .song()
        .bank
        .get(1)
        .unwrap()
        .edit
        .points
        .slices
        .iter()
        .map(|slice| slice.start)
        .collect();
    let out = outside();

    // An M8-style WAV: the frames, with a cue at each slice.
    let wav = out.join("break.wav");
    command(&mut app, &format!("export {}", wav.display()));
    assert!(status(&app).contains("with 4 cues"), "{}", status(&app));
    let bytes = std::fs::read(&wav).unwrap();
    assert_eq!(load_sample(&wav, RATE).unwrap().frames, frames);
    let seed = seeding::seed(&wav, &bytes, frames.len() as u64);
    let read: Vec<u64> = seed.points.slices.iter().map(|slice| slice.start).collect();
    assert_eq!(read, starts);
    assert_eq!(seed.points.marked('b'), Some(1));
    command(&mut app, &format!("export {}", wav.display()));
    assert!(
        status(&app).contains("is there already"),
        "{}",
        status(&app)
    );
    command(&mut app, &format!("export! {}", wav.display()));
    assert!(status(&app).contains("Exported"), "{}", status(&app));

    // For the Octatrack: at 44.1 kHz, with an .ot beside it that its reader takes.
    let ot = out.join("ot").join("break.wav");
    command(&mut app, &format!("export ot {}", ot.display()));
    assert!(status(&app).contains("with 4 slices"), "{}", status(&app));
    let bytes = std::fs::read(&ot).unwrap();
    let spec = hound::WavReader::open(&ot).unwrap().spec();
    assert_eq!(
        (spec.sample_rate, spec.bits_per_sample),
        (OCTATRACK_RATE, 24)
    );
    let length = hound::WavReader::open(&ot).unwrap().duration();
    let seed = seeding::seed(&ot, &bytes, u64::from(length));
    assert_eq!(seed.from, ["break.ot"]);
    let at = Rates {
        file: RATE,
        loaded: OCTATRACK_RATE,
    };
    let read: Vec<u64> = seed.points.slices.iter().map(|slice| slice.start).collect();
    let expected: Vec<u64> = starts.iter().map(|start| at.loaded_frame(*start)).collect();
    assert_eq!(read, expected);

    // One file per slice, each the slice's frames.
    let sliced = out.join("slices");
    command(&mut app, &format!("export slices {}", sliced.display()));
    assert!(status(&app).contains("4 slices"), "{}", status(&app));
    for (at, span) in spans.iter().enumerate() {
        let file = sliced.join(format!("break-{:02}.wav", at + 1));
        let range = span.start as usize..span.end as usize;
        assert_eq!(
            load_sample(&file, RATE).unwrap().frames,
            frames[range],
            "slice {at}"
        );
    }

    // Never inside the project, and never over a source, even forced.
    command(
        &mut app,
        &format!("export {}", project.folder.join("x.wav").display()),
    );
    assert!(
        status(&app).contains("inside the project"),
        "{}",
        status(&app)
    );
    let source = project.folder.join("samples/one.wav");
    command(&mut app, &format!("export! {}", source.display()));
    assert!(
        status(&app).contains("inside the project"),
        "{}",
        status(&app)
    );
    assert_eq!(project.files().len(), 2, "nothing written in the project");
    project.sources_unchanged();
    std::fs::remove_dir_all(&out).unwrap();
}

#[test]
fn clean_offers_only_what_nothing_refers_to_the_undo_history_included() {
    let project = Project::new();
    let (mut app, _realtime) = project.app(|entry| {
        frozen(entry);
        stitched(&project)(entry);
    });
    std::fs::write(project.folder.join("samples/old.wav"), b"old").unwrap();
    let listed = |app: &mut App| -> Vec<String> {
        command(app, "clean");
        let names = app
            .overlays
            .picker
            .as_ref()
            .map(|picker| {
                picker
                    .items()
                    .iter()
                    .skip(1)
                    .map(|item| item.label.clone())
                    .collect()
            })
            .unwrap_or_default();
        crate::common::special(app, ratatui::crossterm::event::KeyCode::Esc);
        names
    };
    assert_eq!(listed(&mut app), ["old.wav"]);
    command(&mut app, "bake");
    let baked = app
        .song()
        .bank
        .get(1)
        .unwrap()
        .source()
        .unwrap()
        .path
        .clone();
    let baked_name = baked.trim_start_matches("samples/").to_owned();
    // `one.wav` is in the undo history, and once undone the bake is to redo.
    assert_eq!(listed(&mut app), ["old.wav"]);
    keys(&mut app, "u");
    assert_eq!(listed(&mut app), ["old.wav"]);
    // A new edit drops the redo, so nothing refers to the bake.
    command(&mut app, "bpm 130");
    let mut both = vec![baked_name.clone(), "old.wav".to_owned()];
    both.sort();
    assert_eq!(listed(&mut app), both);
    command(&mut app, "clean! one.wav");
    assert!(status(&app).contains("in use"), "{}", status(&app));
    command(&mut app, &format!("clean! {baked_name}"));
    assert!(status(&app).contains("Deleted 1 file"), "{}", status(&app));
    command(&mut app, "clean!");
    assert!(status(&app).contains("Deleted 1 file"), "{}", status(&app));
    assert_eq!(project.files(), ["one.wav", "two.wav"]);
    command(&mut app, "clean");
    assert!(
        status(&app).contains("Every file in samples/"),
        "{}",
        status(&app)
    );
    project.sources_unchanged();
}
