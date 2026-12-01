//! A Looper's saved loop as a song opened plays it: from its top as the song starts (#1181), and
//! at another rate than it was recorded at, keeping its length in time and its pitch (#1179).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use vt_engine::engine::Engine;
use vt_engine::published::{Handover, Published};
use vt_engine::recorder::write_recording;
use vt_model::bank::{ContentHash, Source};
use vt_model::looper::{LOOP_FADE, Layer, LayerShape, Loop};
use vt_model::samples::SamplePool;
use vt_model::song::{Machine, Phrase, Song};
use vt_model::step::Step;

/// The rate the loop was recorded at, and two bars at 120 BPM there.
const RECORDED: u32 = 48_000;
const LOOP_FRAMES: u64 = 192_000;
/// The tone's pitch, and how long it lasts from the loop's top: a second, a quarter of the loop.
const PITCH: f64 = 441.0;
const TONE_SECONDS: f64 = 1.0;

/// A project folder of the test's own, with the loop's one layer written in it at 48 kHz: a
/// second of a tone from its top, then silence, and its tail.
fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("vt-looper-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    let tone = (TONE_SECONDS * f64::from(RECORDED)) as u64;
    let frames: Vec<[f32; 2]> = (0..LOOP_FRAMES + LOOP_FADE)
        .map(|at| {
            let phase = std::f64::consts::TAU * PITCH * at as f64 / f64::from(RECORDED);
            let sample = if at < tone {
                phase.sin() as f32 * 0.5
            } else {
                0.0
            };
            [sample, sample]
        })
        .collect();
    write_recording(&folder.join("layer.wav"), RECORDED, &frames, false).unwrap();
    folder
}

/// A song whose first track is a Looper holding that loop, as one opened from its folder, its
/// phrase these rows.
fn song(rows: &[&str]) -> Song {
    let mut song = Song::new(2);
    song.limiter = false;
    let track = &mut song.tracks[0];
    track.machine = Machine::Looper;
    track.loop_length = Some(32);
    track.looped = Some(Loop {
        rate: RECORDED,
        frames: LOOP_FRAMES,
        steps: 32,
        layers: vec![Layer {
            source: Source {
                path: "layer.wav".to_owned(),
                hash: ContentHash::UNKNOWN,
            },
            shape: LayerShape {
                start: 0,
                frames: LOOP_FRAMES,
                joined: false,
            },
        }],
    });
    let mut steps: Vec<Step> = rows.iter().map(|row| row.parse().unwrap()).collect();
    steps.resize(steps.len().max(16), Step::default());
    track.phrases.insert(0, Arc::new(Phrase::from_steps(steps)));
    song
}

/// The version of a song opened from a folder at a rate, its files loaded as the program loads
/// them.
fn opened(song: Song, folder: &Path, rate: u32) -> Arc<Published> {
    let mut pool = SamplePool::default();
    let errors = vt_model::project::load_samples(Some(folder), &song, rate, &mut pool);
    assert!(errors.is_empty(), "{errors:?}");
    Arc::new(Published::new(Arc::new(song), Arc::new(pool)))
}

/// The left side of a render.
fn left(out: &[f32]) -> Vec<f32> {
    out.chunks(2).map(|frame| frame[0]).collect()
}

/// The first frame from `from` on louder than a tenth of the loop's tone at full level.
fn onset(heard: &[f32], from: usize) -> Option<usize> {
    heard[from..]
        .iter()
        .position(|x| x.abs() > 0.02)
        .map(|at| at + from)
}

/// The tone's pitch over a stretch, from its rising zero crossings.
fn pitch(heard: &[f32], rate: u32) -> f64 {
    let rising = heard
        .windows(2)
        .filter(|pair| pair[0] < 0.0 && pair[1] >= 0.0)
        .count();
    rising as f64 * f64::from(rate) / heard.len() as f64
}

/// Played at 44.1 kHz, a loop recorded at 48 kHz still lasts its two bars, four seconds, and its
/// tone keeps its pitch and its second; at 48 kHz it's as it was recorded. A phrase of four bars
/// plays it from its top once, so it's the loop's own length that brings it round.
#[test]
fn a_loop_keeps_its_length_and_pitch_at_another_rate() {
    let folder = folder("rates");
    let mut rows = vec!["--- --"; 64];
    rows[0] = "--- -- lpr:03";
    for rate in [48_000_u32, 44_100] {
        let version = opened(song(&rows), &folder, rate);
        let second = rate as usize;
        let bars = 4 * second;
        let heard = left(&vt_engine::render::render_frames(
            version,
            rate,
            bars + second + second / 2,
        ));
        let first = onset(&heard, 0).expect("the loop plays from its top");
        assert!(first < 64, "{rate}: from its top, not {first}");
        // Silent for the rest of its two bars, then round again, four seconds at any rate.
        let again = onset(&heard, second + 512).expect("it comes round");
        assert!(
            again.abs_diff(bars) < 64,
            "{rate}: round again at {again}, not {bars}"
        );
        // Its tone for a second, at its pitch, then silence.
        let after = onset(&heard, again + second + 512);
        assert!(after.is_none(), "{rate}: the tone lasts its second");
        let held = &heard[again + 1000..again + second - 1000];
        assert!(held.iter().any(|x| x.abs() > 0.1), "{rate}: the tone plays");
        let found = pitch(held, rate);
        assert!((found - PITCH).abs() < 2.0, "{rate}: {found} Hz");
    }
    let _ = std::fs::remove_dir_all(folder);
}

/// A song opened with a loop in its Looper plays it from its top as the song starts, with no
/// `LPR` asking, as a loop recorded this session does (#1181): opened as the program starts, and
/// opened in place of another song on an engine that's played and stopped.
#[test]
fn an_opened_song_s_loop_plays_from_its_top_as_the_song_starts() {
    let folder = folder("start");
    let rate = RECORDED;
    let version = opened(song(&[]), &folder, rate);
    let heard = left(&vt_engine::render::render_frames(
        Arc::clone(&version),
        rate,
        rate as usize / 2,
    ));
    let first = onset(&heard, 0).expect("the loop plays as the song starts");
    assert!(first < 64, "from its top, not {first}");

    let empty = Arc::new(Published::new(
        Arc::new(Song::new(2)),
        Arc::new(SamplePool::default()),
    ));
    let mut engine = Engine::new(rate, empty);
    let mut out = vec![0.0; 4096];
    engine.play_from(0);
    engine.process(&mut out);
    engine.return_to_start();
    engine.process(&mut out);
    engine.hand_over(Handover::new(version));
    engine.play_from(0);
    let mut out = vec![0.0; rate as usize];
    engine.process(&mut out);
    let heard = left(&out);
    let first = onset(&heard, 0).expect("the loop plays as the song starts");
    assert!(first < 64, "from its top, not {first}");
    let _ = std::fs::remove_dir_all(folder);
}

/// Told to stop by an `LPR 00`, it stays stopped as the song starts again, until something plays
/// it: the song started again from row 4, past the `LPR`, is silent.
#[test]
fn a_loop_told_to_stop_stays_stopped_as_the_song_starts_again() {
    let folder = folder("stopped");
    let rate = RECORDED;
    let version = opened(song(&["--- -- lpr:00"]), &folder, rate);
    let mut engine = Engine::new(rate, version);
    let mut out = vec![0.0; rate as usize];
    engine.play_from(0);
    engine.process(&mut out);
    engine.return_to_start();
    engine.play_from(4);
    engine.process(&mut out);
    assert!(left(&out).iter().all(|x| x.abs() < 1e-4), "silent");
    let _ = std::fs::remove_dir_all(folder);
}
