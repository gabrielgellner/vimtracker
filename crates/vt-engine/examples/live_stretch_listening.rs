//! A listening set for the live stretcher (#285): each file given, as it is, then transposed -12, -5
//! and +7 semitones with its pitch and speed apart, the `Stretch` warp, and played at 0.5x, 0.8x
//! and 1.25x speed under `Play`'s `Tempo` at its own pitch, each played by the engine as a song
//! plays it, on one track, at 48 kHz, as 32-bit float WAVs in a folder of its own per file.
//!
//! `cargo run --release -p vt-engine --example live_stretch_listening -- <folder> <name>=<file> ...`,
//! where a file can be `live:Samples/...` in Ableton Live's Core Library. With `--spectral` first,
//! the stretched ones play under the `Spectral` warp instead, Signalsmith Stretch per voice (#290).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use vt_engine::engine::Engine;
use vt_engine::published::Published;
use vt_model::analysis::Analysis;
use vt_model::bank::{BankEntry, ContentHash, Warp};
use vt_model::sample::decode_sample;
use vt_model::samples::SamplePool;
use vt_model::settings::{PlayMode, SettingId};
use vt_model::song::Song;

const RATE: u32 = 48_000;
/// The shifts, in semitones, and the speeds, in thousandths, as `stretch_compare.py` names them.
pub const SHIFTS: [i8; 3] = [-12, -5, 7];
pub const SPEEDS: [u32; 3] = [500, 800, 1250];
/// The tempo a sample is said to be at, so the song's tempo against it is the speed.
const OWN_MILLIBPM: u32 = 120_000;

fn main() {
    let mut args = std::env::args().skip(1).peekable();
    let warp = if args.next_if(|arg| arg == "--spectral").is_some() {
        Warp::Spectral
    } else {
        Warp::Stretch
    };
    let Some(folder) = args.next().map(PathBuf::from) else {
        eprintln!("live_stretch_listening [--spectral] <folder> <name>=<file> ...");
        std::process::exit(2);
    };
    for given in args {
        let Some((name, file)) = given.split_once('=') else {
            eprintln!("{given}: give it as name=file");
            std::process::exit(2);
        };
        let path = vt_model::live::resolve(file).unwrap_or_else(|| PathBuf::from(file));
        let into = folder.join(name);
        std::fs::create_dir_all(&into).expect("the folder is made");
        listen(&path, &into, warp);
    }
}

/// Every render of one file into its folder, stretched under a warp.
fn listen(path: &Path, into: &Path, warp: Warp) {
    let bytes = std::fs::read(path).expect("the file is read");
    let hash = ContentHash::of(&bytes);
    let decoded = decode_sample(path).unwrap_or_else(|error| panic!("{error}"));
    let mut pool = SamplePool::default();
    let id = pool
        .load("sound", path, RATE)
        .unwrap_or_else(|error| panic!("{error}"));
    let frames = pool.get(id).expect("it's loaded").frames.len();
    pool.insert_analysis(Arc::new(Analysis::of(hash, &decoded)));
    let pool = Arc::new(pool);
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
    play(
        "00-original.wav",
        song(hash, Warp::Repitch, PlayMode::OneShot, 0, OWN_MILLIBPM),
        frames,
    );
    for (at, semitones) in SHIFTS.into_iter().enumerate() {
        let direction = if semitones < 0 { "down" } else { "up" };
        let name = format!("1{at}-shift-{direction}{:02}.wav", semitones.abs());
        play(
            &name,
            song(hash, warp, PlayMode::OneShot, semitones, OWN_MILLIBPM),
            frames,
        );
    }
    for (at, speed) in SPEEDS.into_iter().enumerate() {
        let name = format!("2{at}-speed-{:.2}x.wav", f64::from(speed) / 1000.0);
        let millibpm = OWN_MILLIBPM * speed / 1000;
        let length = (frames as f64 * 1000.0 / f64::from(speed)).round() as usize;
        play(
            &name,
            song(hash, warp, PlayMode::Tempo, 0, millibpm),
            length,
        );
    }
}

/// One track playing the sound once from its start, transposed so many semitones, at a tempo
/// against [`OWN_MILLIBPM`], the sound's own.
fn song(hash: ContentHash, warp: Warp, play: PlayMode, semitones: i8, millibpm: u32) -> Song {
    const NAMES: [&str; 12] = [
        "C-", "C#", "D-", "D#", "E-", "F-", "F#", "G-", "G#", "A-", "A#", "B-",
    ];
    let mut song = Song::new(1);
    song.limiter = false;
    song.millibpm = millibpm;
    let mut entry = BankEntry::of_file("sound", hash);
    entry.edit.play.warp = warp;
    entry.edit.hints.millibpm = Some(OWN_MILLIBPM);
    song.bank.set(1, Some(entry));
    let track = &mut song.tracks[0];
    track.set_setting(SettingId::SAMPLE, 1);
    track.set_setting(SettingId::PLAY, play as u8);
    track.mods[0].adsr.attack_ms = 0;
    track.mods[0].adsr.release_ms = 0;
    let phrase = Arc::make_mut(track.phrases.get_mut(&0).expect("a phrase"));
    phrase.set_len(4096);
    let midi = 60 + i32::from(semitones);
    let note = format!("{}{}", NAMES[(midi % 12) as usize], midi / 12 - 2);
    *phrase.step_mut(0).expect("a step") =
        format!("{note} 7F --- --- ---").parse().expect("a step");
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
