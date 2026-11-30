//! The Looper machine (#289): the input recorded into a loop on the grid, overdubbed a layer at a
//! time, each layer an undo step, kept as a bank entry, and told what to do by a step's `LPR`.
//! Measured with a fake input in place of a device, as the recorder's tests are.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use ratatui::crossterm::event::KeyCode;
use rtrb::Producer;
use vt_engine::engine::{Engine, Transport};
use vt_engine::link::{Realtime, connect};
use vt_engine::published::Published;
use vt_model::looper::{LOOP_FADE, MOST_LAYERS};
use vt_model::samples::SamplePool;
use vt_model::song::{Machine, Phrase, Song};
use vt_model::step::Step;
use vt_tui::app::App;
use vt_tui::input::keys::Key;

use crate::common::*;

const RATE: u32 = 48_000;
/// A step at 120 BPM, and a bar.
const STEP: usize = 6000;
const BAR: usize = STEP * 16;
const BLOCK: usize = 256;

/// The input as the fake device gives it: a frame for each frame from the start.
type Input = fn(usize) -> [f32; 2];

/// A project folder of the test's own, empty.
fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("vt-looper-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    folder
}

/// The app, the audio side and the fake input, with every frame played so far.
struct Rig {
    app: App,
    rt: Realtime,
    input: Producer<f32>,
    out: Vec<[f32; 2]>,
}

/// A project whose first track is a Looper of this `Length`, its phrase these rows, with the
/// limiter off and a fake input open.
fn rig(folder: &Path, length: Option<u16>, rows: &[&str]) -> Rig {
    let mut song = Song::new(2);
    song.limiter = false;
    song.tracks[0].machine = Machine::Looper;
    song.tracks[0].loop_length = length;
    let mut steps: Vec<Step> = rows.iter().map(|text| text.parse().unwrap()).collect();
    steps.resize(steps.len().max(16), Step::default());
    song.tracks[0]
        .phrases
        .insert(0, Arc::new(Phrase::from_steps(steps)));
    let samples = Arc::new(SamplePool::default());
    let version = Arc::new(Published::new(Arc::new(song.clone()), Arc::clone(&samples)));
    let (handle, mut rt) = connect(Engine::new(RATE, version));
    let mut app = new_app(song, Some(folder.to_path_buf()), samples, handle, RATE);
    let (input, heard) = rtrb::RingBuffer::new(vt_engine::link::INPUT_QUEUE);
    rt.listen(heard);
    app.audio_page.audio.input = Some("Fake input".to_owned());
    app.audio_page.audio.running = true;
    let mut rig = Rig {
        app,
        rt,
        input,
        out: Vec::new(),
    };
    // The app gives the Looper its buffers.
    rig.run(BLOCK * 4, silence);
    rig.out.clear();
    rig
}

fn silence(_: usize) -> [f32; 2] {
    [0.0; 2]
}

impl Rig {
    /// Run so many frames, a block at a time, the input given for each and the app's frame after
    /// each, keeping every frame played.
    fn run(&mut self, frames: usize, input: Input) {
        let mut block = vec![0.0; BLOCK * 2];
        for _ in 0..frames.div_ceil(BLOCK) {
            let from = self.out.len();
            for at in from..from + BLOCK {
                let [left, right] = input(at);
                self.input.push(left).unwrap();
                self.input.push(right).unwrap();
            }
            self.rt.process(&mut block);
            self.out.extend_from_slice(block.as_chunks::<2>().0);
            self.app.tick();
        }
    }

    /// Run until a frame of the output, which must be a block's start.
    fn run_to(&mut self, frame: usize, input: Input) {
        assert!(frame >= self.out.len() && (frame - self.out.len()).is_multiple_of(BLOCK));
        self.run(frame - self.out.len(), input);
    }

    fn play(&mut self) {
        let tab = Key::new(KeyCode::Tab);
        self.app.key(tab, Instant::now());
        self.app.key_released(tab, Instant::now());
    }

    fn command(&mut self, line: &str) {
        tap(&mut self.app, ":");
        for c in line.chars() {
            self.app.key(Key::new(KeyCode::Char(c)), Instant::now());
        }
        self.app.key(Key::new(KeyCode::Enter), Instant::now());
    }

    fn layers(&self) -> usize {
        self.app.song().tracks[0]
            .looped
            .as_ref()
            .map_or(0, |looped| looped.layers.len())
    }
}

/// A tone that says where it is: no two frames near each other alike, the sides apart.
fn tone(at: usize) -> [f32; 2] {
    let phase = at as f32 * 0.013;
    [phase.sin() * 0.25, (phase * 1.7).cos() * 0.2]
}

/// Another, for an overdub.
fn other(at: usize) -> [f32; 2] {
    let phase = at as f32 * 0.031;
    [phase.cos() * 0.125, phase.sin() * 0.1]
}

/// The largest difference between frames played and frames expected, either side.
fn apart(played: &[[f32; 2]], expected: impl Iterator<Item = [f32; 2]>) -> f32 {
    played
        .iter()
        .zip(expected)
        .map(|(played, expected)| {
            (played[0] - expected[0])
                .abs()
                .max((played[1] - expected[1]).abs())
        })
        .fold(0.0, f32::max)
}

/// How near the output is to what the loop holds: a track at its defaults passes it within a
/// rounding of its level.
const NEAR: f32 = 1e-5;

/// The rows of a phrase of so many bars, these on them by row and the rest empty.
fn rows(bars: usize, rows: &[(usize, &'static str)]) -> Vec<&'static str> {
    let mut steps = vec!["--- -- --- --- ---"; bars * 16];
    for (row, text) in rows {
        steps[*row] = text;
    }
    steps
}

/// Silence, from the first frame on.
fn silent(frames: &[[f32; 2]]) -> bool {
    frames
        .iter()
        .all(|frame| frame.iter().all(|sample| sample.abs() < f32::MIN_POSITIVE))
}

/// The tone on the first bar, and the other after it.
fn tone_then_other(at: usize) -> [f32; 2] {
    if at < BAR { tone(at) } else { other(at) }
}

#[test]
fn a_set_length_records_from_the_next_bar_for_exactly_its_steps_and_plays_it_back() {
    let folder = folder("length");
    let mut rig = rig(&folder, Some(16), &[]);
    rig.play();
    // Pressed partway through the first bar, it waits for the second.
    rig.run(BLOCK * 80, tone);
    tap(&mut rig.app, " L");
    assert!(
        rig.app.services.status.contains("records 1bar on the grid"),
        "{}",
        rig.app.services.status
    );
    rig.run_to(4 * BAR, tone);
    let looped = rig.app.song().tracks[0].looped.clone().expect("a loop");
    assert_eq!(looped.frames, BAR as u64, "a bar, to the frame");
    assert_eq!(looped.steps, 16);
    assert_eq!(looped.layers.len(), 1);
    // Nothing of the loop is heard while it records.
    assert!(silent(&rig.out[..2 * BAR]));
    // Then the second bar's input plays back from the third, and again from the fourth, past
    // the crossfade at its start.
    let fade = LOOP_FADE as usize;
    for round in [2, 3] {
        let from = round * BAR;
        let near = apart(
            &rig.out[from + fade..from + BAR],
            (BAR + fade..2 * BAR).map(tone),
        );
        assert!(near < NEAR, "round {round}: {near} apart");
    }
    // The loop's end goes into its start with no jump bigger than the tone's own.
    let steepest = (BAR..2 * BAR)
        .map(|at| (tone(at + 1)[0] - tone(at)[0]).abs())
        .fold(0.0, f32::max);
    for pair in rig.out[3 * BAR - 4..3 * BAR + fade + 4].windows(2) {
        let jump = (pair[1][0] - pair[0][0]).abs();
        assert!(jump < steepest * 3.0, "{jump} against {steepest}");
    }
    // It's a file in the project's samples, and an undo step.
    let path = &looped.layers[0].source.path;
    assert!(folder.join(path).exists(), "{path}");
    tap(&mut rig.app, "u");
    assert!(rig.app.song().tracks[0].looped.is_none());
}

#[test]
fn free_runs_to_the_second_press_rounded_to_whole_steps() {
    let fade = LOOP_FADE as usize;
    // Pressed 4.69 steps in, it rounds up to 5 and records on to them.
    let folder = folder("free-up");
    let mut rig = rig(&folder, None, &[]);
    rig.play();
    tap(&mut rig.app, " L");
    rig.run_to(BLOCK * 110, tone);
    tap(&mut rig.app, " L");
    rig.run_to(BLOCK * 400, tone);
    let looped = rig.app.song().tracks[0].looped.clone().expect("a loop");
    assert_eq!((looped.frames, looped.steps), (5 * STEP as u64, 5));
    let from = 5 * STEP;
    let near = apart(
        &rig.out[from + fade..from + 5 * STEP],
        (fade..5 * STEP).map(tone),
    );
    assert!(near < NEAR, "rounded up: {near}");
    // Pressed 4.35 steps in, it rounds down to 4, and plays on from as far past them.
    let folder = self::folder("free-down");
    let mut rig = self::rig(&folder, None, &[]);
    rig.play();
    tap(&mut rig.app, " L");
    let press = BLOCK * 102;
    rig.run_to(press, tone);
    tap(&mut rig.app, " L");
    rig.run_to(BLOCK * 400, tone);
    let looped = rig.app.song().tracks[0].looped.clone().expect("a loop");
    assert_eq!((looped.frames, looped.steps), (4 * STEP as u64, 4));
    let length = 4 * STEP;
    let past = press - length;
    let near = apart(
        &rig.out[press + fade..press + length - past],
        (past + fade..length).map(tone),
    );
    assert!(near < NEAR, "rounded down: {near}");
    let again = press + length - past;
    let near = apart(
        &rig.out[again + fade..again + length],
        (fade..length).map(tone),
    );
    assert!(near < NEAR, "round again: {near}");
}

#[test]
fn lpr_records_overdubs_and_plays_where_its_rows_land_and_each_layer_is_an_undo_step() {
    // Record a bar on the first, overdub the second, play from the third.
    let folder = folder("layers");
    let steps = rows(
        8,
        &[
            (0, "--- -- lpr:01"),
            (16, "--- -- lpr:02"),
            (32, "--- -- lpr:03"),
        ],
    );
    let mut rig = rig(&folder, Some(16), &steps);
    rig.play();
    rig.run_to(3 * BAR, tone_then_other);
    assert_eq!(rig.layers(), 2, "the take and the overdub");
    let fade = LOOP_FADE as usize;
    // While the take was overdubbed, only the take was heard.
    let near = apart(&rig.out[BAR + fade..2 * BAR], (fade..BAR).map(tone));
    assert!(near < NEAR, "overdubbing: {near}");
    // Third bar: the two layers summed.
    let summed = |at: usize| {
        let [a, b] = [tone(at), other(BAR + at)];
        [a[0] + b[0], a[1] + b[1]]
    };
    let from = 2 * BAR;
    let near = apart(&rig.out[from + fade..from + BAR], (fade..BAR).map(summed));
    assert!(near < NEAR, "summed: {near}");
    // `u` takes the overdub back: the take alone from then on.
    tap(&mut rig.app, "u");
    assert_eq!(rig.layers(), 1);
    rig.run_to(4 * BAR, tone_then_other);
    let from = 3 * BAR;
    let near = apart(&rig.out[from + BLOCK..from + BAR], (BLOCK..BAR).map(tone));
    assert!(near < NEAR, "undone: {near}");
    // `Ctrl-r` puts it back.
    let redo = vt_tui::input::keys::parse_sequence("C-r").unwrap()[0];
    rig.app.key(redo, Instant::now());
    assert_eq!(rig.layers(), 2);
}

#[test]
fn lpr_lands_on_its_row_for_the_track_s_length_and_stops_where_told() {
    // Four steps from row 4, stopped on row 12, played again from the next bar's top.
    let folder = folder("rows");
    let steps = rows(
        2,
        &[
            (4, "--- -- lpr:01"),
            (12, "--- -- lpr:00"),
            (16, "--- -- lpr:03"),
            (24, "--- -- lpr:00"),
        ],
    );
    let mut rig = rig(&folder, Some(4), &steps);
    rig.play();
    rig.run_to(2 * BAR, tone);
    let looped = rig.app.song().tracks[0].looped.clone().expect("a loop");
    assert_eq!(looped.frames, 4 * STEP as u64);
    let fade = LOOP_FADE as usize;
    // Nothing was heard before row 4 or while it recorded.
    assert!(silent(&rig.out[..8 * STEP]));
    // Recorded from row 4's frame, it plays from row 8's.
    let near = apart(
        &rig.out[8 * STEP + fade..12 * STEP],
        (4 * STEP + fade..8 * STEP).map(tone),
    );
    assert!(near < NEAR, "played: {near}");
    // Stopped on row 12, silent past its fade.
    assert!(silent(&rig.out[12 * STEP + fade..16 * STEP]));
    // Played from the top on row 16.
    let near = apart(
        &rig.out[16 * STEP + fade..20 * STEP],
        (4 * STEP + fade..8 * STEP).map(tone),
    );
    assert!(near < NEAR, "again: {near}");
}

#[test]
fn past_eight_layers_the_oldest_are_merged_as_they_sounded() {
    // `LPR 02` with no loop records one, then overdubs every bar after it.
    let folder = folder("merge");
    let mut rig = rig(&folder, Some(16), &rows(1, &[(0, "--- -- lpr:02")]));
    /// Each bar at a level of its own, so every pass is told apart in the sum.
    fn input(at: usize) -> [f32; 2] {
        let [a, b] = other(at);
        let scale = 1.0 / ((at / BAR) as f32 + 1.0);
        [a * scale, b * scale]
    }
    rig.play();
    // Eleven bars: the first records, ten overdub.
    rig.run_to(11 * BAR, input);
    assert_eq!(rig.layers(), MOST_LAYERS, "kept at {MOST_LAYERS}");
    // The twelfth is heard as the first and the ten passes after it summed, the merged ones as
    // they sounded.
    rig.run_to(12 * BAR, input);
    let expected = |at: usize| {
        let mut sum = [0.0_f32; 2];
        for bar in 0..11 {
            let [a, b] = input(bar * BAR + at);
            sum[0] += a;
            sum[1] += b;
        }
        sum
    };
    let fade = LOOP_FADE as usize;
    let from = 11 * BAR;
    let near = apart(&rig.out[from + fade..from + BAR], (fade..BAR).map(expected));
    assert!(near < NEAR * 4.0, "{near}");
}

#[test]
fn keep_writes_the_loop_once_round_as_a_new_bank_entry() {
    let folder = folder("keep");
    let steps = rows(
        8,
        &[
            (0, "--- -- lpr:01"),
            (16, "--- -- lpr:02"),
            (32, "--- -- lpr:03"),
        ],
    );
    let mut rig = rig(&folder, Some(16), &steps);
    rig.play();
    rig.run_to(3 * BAR, tone_then_other);
    let undo = rig.app.services.history.undo_depth();
    rig.command("looper keep");
    assert!(
        rig.app.services.status.contains("as 01"),
        "{}",
        rig.app.services.status
    );
    assert_eq!(
        rig.app.services.history.undo_depth(),
        undo + 1,
        "an undo step"
    );
    let entry = rig.app.song().bank.get(1).expect("an entry").clone();
    assert_eq!(entry.edit.hints.length_steps(), Some(16));
    let path = entry.source().unwrap().path.clone();
    let file = folder.join(&path);
    assert!(file.exists(), "{path}");
    // The file is what the loop plays, once round, frame for frame.
    let mut reader = hound::WavReader::open(&file).unwrap();
    let samples: Vec<f32> = reader.samples::<f32>().map(Result::unwrap).collect();
    let kept: Vec<[f32; 2]> = samples.as_chunks::<2>().0.to_vec();
    assert_eq!(kept.len(), BAR);
    let from = 2 * BAR;
    let near = apart(&rig.out[from..from + BAR], kept.iter().copied());
    assert!(near < NEAR, "{near}");
}

#[test]
fn the_song_stopping_silences_the_loop_and_starting_plays_it_from_its_top() {
    let folder = folder("transport");
    let mut rig = rig(&folder, Some(16), &[]);
    rig.play();
    tap(&mut rig.app, " L");
    rig.run_to(BAR + BLOCK * 20, tone);
    assert!(rig.app.song().tracks[0].looped.is_some());
    rig.play();
    rig.run(BLOCK * 4, tone);
    assert_eq!(rig.app.services.reported.transport, Transport::Paused);
    let paused = rig.out.len() - BLOCK * 3;
    assert!(silent(&rig.out[paused..]), "silent once faded");
    // Played again, the loop starts from its top.
    let from = rig.out.len();
    rig.play();
    rig.run(BLOCK * 40, tone);
    let fade = LOOP_FADE as usize;
    let near = apart(
        &rig.out[from + fade..from + BLOCK * 40],
        (fade..BLOCK * 40).map(tone),
    );
    assert!(near < NEAR, "{near}");
}

#[test]
fn lpr_is_listed_only_on_a_looper_and_looper_is_a_machine() {
    let mut song = Song::new(2);
    song.tracks[0].machine = Machine::Looper;
    let events = vt_model::step::FxCommand::on_track(&song.tracks[0]);
    assert!(events.contains(&vt_model::step::FxCommand::Lpr));
    let events = vt_model::step::FxCommand::on_track(&song.tracks[1]);
    assert!(!events.contains(&vt_model::step::FxCommand::Lpr));
    assert_eq!(Machine::ALL[1], Machine::Looper);
}
