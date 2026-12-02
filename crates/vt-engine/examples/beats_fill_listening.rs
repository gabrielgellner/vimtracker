//! A listening set for `Beats`' fills (#1200): each loop given played under `Play`'s `Tempo` at
//! 0.8x and 0.6x its own tempo, with a warp marker on every sound its `Sens` finds, as `g W` puts
//! them, by `Beats` with each fill, `Gap`, `Bounce` and `Tail`, and by the `Stretch` warp for
//! comparison, each played by the engine as a song plays it, on one track, at 48 kHz, as 32-bit
//! float WAVs in a folder of its own per loop.
//!
//! `cargo run --release -p vt-engine --example beats_fill_listening -- <folder> <name>=<file>@<bpm> ...`,
//! where a file can be `live:Samples/...` in Ableton Live's Core Library and lasts a whole number
//! of steps at its tempo. `tools/compare/beats_fill_compare.py` runs it and makes the blind set.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use vt_engine::engine::Engine;
use vt_engine::published::Published;
use vt_model::analysis::Analysis;
use vt_model::bank::{BankEntry, ContentHash, Fill, Warp};
use vt_model::onsets::DEFAULT_SENS;
use vt_model::sample::decode_sample;
use vt_model::samples::SamplePool;
use vt_model::settings::{PlayMode, SettingId};
use vt_model::song::Song;

const RATE: u32 = 48_000;
/// The speeds, in thousandths, as `beats_fill_compare.py` names them.
const SPEEDS: [u32; 2] = [800, 600];

fn main() {
    let mut args = std::env::args().skip(1);
    let Some(folder) = args.next().map(PathBuf::from) else {
        eprintln!("beats_fill_listening <folder> <name>=<file>@<bpm> ...");
        std::process::exit(2);
    };
    for given in args {
        let parsed = given.split_once('=').and_then(|(name, rest)| {
            let (file, bpm) = rest.rsplit_once('@')?;
            Some((name, file, bpm.parse::<f64>().ok()?))
        });
        let Some((name, file, bpm)) = parsed else {
            eprintln!("{given}: give it as name=file@bpm");
            std::process::exit(2);
        };
        let path = vt_model::live::resolve(file).unwrap_or_else(|| PathBuf::from(file));
        let into = folder.join(name);
        std::fs::create_dir_all(&into).expect("the folder is made");
        listen(&path, &into, bpm);
    }
}

/// Every render of one loop into its folder.
fn listen(path: &Path, into: &Path, bpm: f64) {
    let bytes = std::fs::read(path).expect("the file is read");
    let hash = ContentHash::of(&bytes);
    let decoded = decode_sample(path).unwrap_or_else(|error| panic!("{error}"));
    let file_frames = (decoded.samples.len() / usize::from(decoded.channels.max(1))) as u64;
    let seconds = file_frames as f64 / f64::from(decoded.rate);
    // A step is a sixteenth, a quarter of a beat.
    let steps = (seconds * bpm / 60.0 * 4.0).round().max(1.0) as u32;
    let analysis = Analysis::of(hash, &decoded);
    let onsets = analysis.onsets(DEFAULT_SENS);
    let mut pool = SamplePool::default();
    let id = pool
        .load("sound", path, RATE)
        .unwrap_or_else(|error| panic!("{error}"));
    let frames = pool.get(id).expect("it's loaded").frames.len();
    pool.insert_analysis(Arc::new(analysis));
    let pool = Arc::new(pool);
    let mut entry = BankEntry::of_file("sound", hash);
    entry.edit.hints.set_length_steps(Some(steps));
    let made = entry
        .edit
        .points
        .warps_from_sounds(&onsets, file_frames, steps, |_| 0);
    println!(
        "{}: {steps} steps, {made} markers over {} sounds",
        path.display(),
        onsets.len()
    );
    let play = |name: &str, song: Song, length: usize| {
        let mut engine = Engine::new(
            RATE,
            Arc::new(Published::new(Arc::new(song), Arc::clone(&pool))),
        );
        engine.play_from(0);
        let mut out = vec![0.0; length * 2];
        engine.process(&mut out);
        let frames: Vec<[f32; 2]> = out.as_chunks::<2>().0.to_vec();
        write(&into.join(name), &frames);
        println!("{}", into.join(name).display());
    };
    let candidates = [
        ("gap", Warp::Beats, Fill::Gap),
        ("bounce", Warp::Beats, Fill::Bounce),
        ("tail", Warp::Beats, Fill::Tail),
        ("stretch", Warp::Stretch, Fill::Gap),
    ];
    for speed in SPEEDS {
        let millibpm = (bpm * f64::from(speed)).round() as u32;
        let length = (frames as f64 * 1000.0 / f64::from(speed)).round() as usize;
        for (key, warp, fill) in candidates {
            let mut entry = entry.clone();
            entry.edit.play.warp = warp;
            entry.edit.play.fill = fill;
            let name = format!("{:.2}x-{key}.wav", f64::from(speed) / 1000.0);
            play(&name, song(entry, millibpm), length);
        }
    }
}

/// One track playing an entry once round on `Tempo`, at a tempo.
fn song(entry: BankEntry, millibpm: u32) -> Song {
    let mut song = Song::new(1);
    song.limiter = false;
    song.millibpm = millibpm;
    song.bank.set(1, Some(entry));
    let track = &mut song.tracks[0];
    track.set_setting(SettingId::SAMPLE, 1);
    track.set_setting(SettingId::PLAY, PlayMode::Tempo as u8);
    track.mods[0].adsr.attack_ms = 0;
    track.mods[0].adsr.release_ms = 0;
    let phrase = Arc::make_mut(track.phrases.get_mut(&0).expect("a phrase"));
    phrase.set_len(4096);
    *phrase.step_mut(0).expect("a step") = "C-3 7F --- --- ---".parse().expect("a step");
    song
}

/// Frames as a 32-bit float stereo WAV.
fn write(file: &Path, frames: &[[f32; 2]]) {
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: RATE,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut writer = hound::WavWriter::create(file, spec).expect("the file is made");
    for value in frames.iter().flatten() {
        writer.write_sample(*value).expect("it's written");
    }
    writer.finalize().expect("it's finished");
}
