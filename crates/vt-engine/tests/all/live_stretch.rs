//! The live stretchers (#285, #290): with the `Stretch` warp, a sample's pitch and speed are
//! apart, so a transpose keeps its length and `Play`'s `Tempo` keeps its pitch, stretched per voice
//! by the Deluge's time-domain stretcher, and with `Spectral` the same, by Signalsmith Stretch.
//! Linked, with the other warps, it plays as it always has.

use std::sync::Arc;

use vt_engine::engine::Engine;
use vt_engine::published::Published;
use vt_model::analysis::Analysis;
use vt_model::bank::{BankEntry, ContentHash, LiveQuality, Warp};
use vt_model::constants::{TICKS_PER_QUARTER, TICKS_PER_STEP};
use vt_model::random::SplitMix64;
use vt_model::sample::{Decoded, SampleData};
use vt_model::samples::SamplePool;
use vt_model::settings::{PlayMode, SettingId};
use vt_model::song::Song;

const RATE: u32 = 48_000;
/// Each sample's length: a second.
const LENGTH: usize = RATE as usize;
/// The tone's frequency, a whole number of cycles in the second.
const TONE: f64 = 441.0;

/// A second of noise from a seed, at a level.
fn noise(seed: u64, level: f32) -> Vec<[f32; 2]> {
    let mut rng = SplitMix64::new(seed);
    (0..LENGTH)
        .map(|_| {
            let left = (rng.next_u64() >> 40) as f32 / (1 << 24) as f32 * 2.0 - 1.0;
            let right = (rng.next_u64() >> 40) as f32 / (1 << 24) as f32 * 2.0 - 1.0;
            [left * level, right * level]
        })
        .collect()
}

/// The sounds the tests play, each with its analysis, so the stretcher has its percussiveness.
fn pool() -> Arc<SamplePool> {
    let mut pool = SamplePool::default();
    let tone: Vec<[f32; 2]> = (0..LENGTH)
        .map(|at| {
            let value = (std::f64::consts::TAU * TONE * at as f64 / f64::from(RATE)).sin() as f32;
            [value * 0.5, value * 0.5]
        })
        .collect();
    // Four drum hits a quarter second apart: a noise burst over a falling sine, each decaying.
    let hits: Vec<[f32; 2]> = {
        let burst = noise(3, 0.6);
        (0..LENGTH)
            .map(|at| {
                let into = at % (LENGTH / 4);
                let decay = (-(into as f32) / 1500.0).exp();
                let body = (into as f32 * 0.02 * (1.0 + decay)).sin() * 0.5;
                let value = (body + burst[at][0] * decay) * decay;
                [value, value * 0.9]
            })
            .collect()
    };
    let mut clicks = vec![[0.0_f32; 2]; LENGTH];
    for at in (0..LENGTH).step_by(4801) {
        clicks[at] = [1.0, -1.0];
    }
    for (number, (name, frames)) in [
        ("tone", tone),
        ("hits", hits),
        ("silence", vec![[0.0; 2]; LENGTH]),
        ("clicks", clicks),
        ("noise", noise(9, 1.0)),
    ]
    .into_iter()
    .enumerate()
    {
        let decoded = Decoded {
            samples: frames.iter().flatten().copied().collect(),
            channels: 2,
            rate: RATE,
        };
        pool.insert_analysis(Arc::new(Analysis::of(hash(number), &decoded)));
        pool.insert(name, SampleData { frames });
    }
    Arc::new(pool)
}

/// The content hash each sound is given, in `pool`'s order.
fn hash(number: usize) -> ContentHash {
    ContentHash(100 + number as u128)
}

fn hash_of(file: &str) -> ContentHash {
    let names = ["tone", "hits", "silence", "clicks", "noise"];
    hash(names.iter().position(|name| *name == file).unwrap())
}

/// One track playing a file's entry with a warp and a way of playing, a note on its first step,
/// at a tempo, the entry lasting 8 steps, a second at 120 BPM.
fn song(file: &str, warp: Warp, play: PlayMode, note: &str, millibpm: u32) -> Song {
    let mut song = Song::new(1);
    song.limiter = false;
    song.millibpm = millibpm;
    let mut entry = BankEntry::of_file(file, hash_of(file));
    entry.edit.play.warp = warp;
    entry.edit.hints.set_length_steps(Some(8));
    song.bank.set(1, Some(entry));
    let track = &mut song.tracks[0];
    track.set_setting(SettingId::SAMPLE, 1);
    track.set_setting(SettingId::PLAY, play as u8);
    track.mods[0].adsr.attack_ms = 0;
    track.mods[0].adsr.release_ms = 0;
    let phrase = Arc::make_mut(track.phrases.get_mut(&0).unwrap());
    phrase.set_len(4096);
    *phrase.step_mut(0).unwrap() = format!("{note} -- --- --- ---").parse().unwrap();
    song
}

fn engine(song: Song) -> Engine {
    let mut engine = Engine::new(RATE, Arc::new(Published::new(Arc::new(song), pool())));
    engine.play_from(0);
    engine
}

/// Play on so many frames, and give both channels.
fn run(engine: &mut Engine, frames: usize) -> Vec<f32> {
    let mut out = vec![0.0; frames * 2];
    engine.process(&mut out);
    out
}

/// How long the note sounds, in frames, to the block of 32 it ends in.
fn sounds_for(engine: &mut Engine) -> usize {
    let mut played = 0;
    while engine.playheads(0)[0].is_some() || played == 0 {
        run(engine, 32);
        played += 32;
        assert!(played < LENGTH * 8, "it never ends");
    }
    played
}

/// The warps that keep pitch and speed apart.
const APART: [Warp; 2] = [Warp::Stretch, Warp::Spectral];

/// The note `semitones` from `C-3`.
fn note(semitones: i32) -> String {
    const NAMES: [&str; 12] = [
        "C-", "C#", "D-", "D#", "E-", "F-", "F#", "G-", "G#", "A-", "A#", "B-",
    ];
    let midi = 60 + semitones;
    format!("{}{}", NAMES[(midi % 12) as usize], midi / 12 - 2)
}

#[test]
fn independent_transposes_from_an_octave_down_to_an_octave_up_keep_the_length() {
    for warp in APART {
        for semitones in -12..=12 {
            let mut engine = engine(song(
                "hits",
                warp,
                PlayMode::OneShot,
                &note(semitones),
                120_000,
            ));
            let lasts = sounds_for(&mut engine);
            // Within a grain's shortest at the tables' rate, and a declick past the end.
            assert!(
                (LENGTH..LENGTH + 700).contains(&lasts),
                "{warp:?} {semitones}: {lasts} frames"
            );
        }
    }
}

#[test]
fn linked_transposes_change_the_length_as_they_always_have() {
    for (semitones, lasts) in [(12, LENGTH / 2), (0, LENGTH), (-12, LENGTH * 2)] {
        for warp in [Warp::Repitch, Warp::Beats] {
            let mut engine = engine(song(
                "hits",
                warp,
                PlayMode::OneShot,
                &note(semitones),
                120_000,
            ));
            let found = sounds_for(&mut engine);
            assert!(
                (lasts..lasts + 128).contains(&found),
                "{warp:?} {semitones}: {found} frames, not {lasts}"
            );
        }
    }
}

/// How many times a channel crosses zero upward.
fn crossings(samples: &[f32]) -> usize {
    samples
        .windows(2)
        .filter(|pair| pair[0] < 0.0 && pair[1] >= 0.0)
        .count()
}

#[test]
fn a_stretched_tone_moves_its_pitch_and_keeps_its_length() {
    for warp in APART {
        for semitones in [-12, -5, 7, 12] {
            let mut engine = engine(song(
                "tone",
                warp,
                PlayMode::OneShot,
                &note(semitones),
                120_000,
            ));
            let out = run(&mut engine, LENGTH);
            let left: Vec<f32> = out.iter().step_by(2).copied().collect();
            // The middle half second, away from the ends.
            let found = crossings(&left[LENGTH / 4..LENGTH * 3 / 4]) as f64 * 2.0;
            let expected = TONE * 2_f64.powf(f64::from(semitones) / 12.0);
            assert!(
                (found / expected - 1.0).abs() < 0.01,
                "{warp:?} {semitones}: {found} Hz, not {expected}"
            );
            assert!(left[LENGTH * 3 / 4..].iter().any(|level| level.abs() > 0.1));
        }
    }
}

#[test]
fn each_spectral_preset_moves_the_pitch_and_keeps_the_length_by_its_own_windows() {
    let mut renders = Vec::new();
    for quality in LiveQuality::ALL {
        let mut song = song("tone", Warp::Spectral, PlayMode::OneShot, &note(7), 120_000);
        let mut entry = song.bank.get(1).unwrap().clone();
        entry.edit.play.quality = quality;
        song.bank.set(1, Some(entry));
        let out = run(&mut engine(song), LENGTH);
        let left: Vec<f32> = out.iter().step_by(2).copied().collect();
        let found = crossings(&left[LENGTH / 4..LENGTH * 3 / 4]) as f64 * 2.0;
        let expected = TONE * 2_f64.powf(7.0 / 12.0);
        assert!(
            (found / expected - 1.0).abs() < 0.01,
            "{quality:?}: {found} Hz, not {expected}"
        );
        assert!(left[LENGTH * 3 / 4..].iter().any(|level| level.abs() > 0.1));
        renders.push(out);
    }
    // Each preset's windows make a sound of their own.
    assert_ne!(renders[0], renders[1]);
    assert_ne!(renders[1], renders[2]);
}

/// How many frames a step lasts at a tempo.
fn step_frames(millibpm: u32) -> f64 {
    let quarter = 60.0 * f64::from(RATE) * 1000.0 / f64::from(millibpm);
    quarter * TICKS_PER_STEP as f64 / TICKS_PER_QUARTER as f64
}

#[test]
fn under_tempo_it_follows_the_tempo_and_keeps_its_pitch() {
    for (warp, millibpm) in APART
        .into_iter()
        .flat_map(|warp| [(warp, 90_000), (warp, 150_000)])
    {
        let mut engine = engine(song("tone", warp, PlayMode::Tempo, "C-3", millibpm));
        let lasts = 8.0 * step_frames(millibpm);
        let out = run(&mut engine, (lasts * 0.5) as usize);
        let found = engine.playheads(0)[0].expect("it plays").frame as f64;
        assert!(
            (found - LENGTH as f64 * 0.5).abs() < 2.0,
            "{warp:?} {millibpm}: at {found}"
        );
        let left: Vec<f32> = out.iter().step_by(2).copied().collect();
        let quarter = left.len() / 4;
        let hertz =
            crossings(&left[quarter..quarter * 3]) as f64 * f64::from(RATE) / (quarter * 2) as f64;
        assert!(
            (hertz / TONE - 1.0).abs() < 0.01,
            "{warp:?} {millibpm}: {hertz} Hz"
        );
    }
}

#[test]
fn a_transpose_under_tempo_moves_only_its_pitch() {
    for warp in APART {
        let mut engine = engine(song("tone", warp, PlayMode::Tempo, "G-3", 120_000));
        let out = run(&mut engine, LENGTH / 2);
        assert!((engine.playheads(0)[0].unwrap().frame as i64 - LENGTH as i64 / 2).abs() <= 1);
        let left: Vec<f32> = out.iter().step_by(2).copied().collect();
        let hertz = crossings(&left[LENGTH / 8..LENGTH * 3 / 8]) as f64 * 4.0;
        let expected = TONE * 2_f64.powf(7.0 / 12.0);
        assert!(
            (hertz / expected - 1.0).abs() < 0.01,
            "{warp:?}: {hertz} Hz"
        );
    }
}

/// The first frame from `from` on where the left channel rises past a level.
fn rises_at(out: &[f32], from: usize, level: f32) -> Option<usize> {
    out.iter()
        .step_by(2)
        .skip(from)
        .position(|found| found.abs() > level)
        .map(|at| at + from)
}

#[test]
fn a_spectral_note_starts_on_time_and_keeps_its_hits_in_time() {
    // At 60 BPM the second of hits lasts two seconds, each hit half a second after the last.
    let mut engine = engine(song("hits", Warp::Spectral, PlayMode::Tempo, "C-3", 60_000));
    let out = run(&mut engine, LENGTH * 2);
    let peak = peak(&out);
    let dry = run(
        &mut self::engine(song(
            "hits",
            Warp::Repitch,
            PlayMode::OneShot,
            "C-3",
            60_000,
        )),
        LENGTH / 8,
    );
    let first = rises_at(&out, 0, peak * 0.1).unwrap();
    let dry_first = rises_at(&dry, 0, peak * 0.1).unwrap();
    // Within a millisecond of where the sound itself rises there.
    assert!(
        first.abs_diff(dry_first) < 48,
        "the first hit at {first}, not {dry_first}"
    );
    for hit in 1..4 {
        let due = hit * LENGTH / 2;
        let heard = rises_at(&out, due - LENGTH / 8, peak * 0.3).unwrap();
        // Within 5 ms: a window smears a hit's attack a little either way.
        assert!(heard.abs_diff(due) < 240, "hit {hit} at {heard}, due {due}");
    }
}

/// A song stretching a sound with a warp on several notes, a step apart, round a loop.
fn busy_with(file: &str, warp: Warp) -> Song {
    let mut song = song(file, warp, PlayMode::Loop, "C-3", 132_000);
    let phrase = Arc::make_mut(song.tracks[0].phrases.get_mut(&0).unwrap());
    for (row, semitones) in [(0, -12), (3, 5), (6, -5), (9, 12), (12, 7), (14, 0)] {
        *phrase.step_mut(row).unwrap() = format!("{} -- --- --- ---", note(semitones))
            .parse()
            .unwrap();
    }
    song
}

#[test]
fn renders_with_the_stretcher_repeat_bit_for_bit() {
    for warp in APART {
        let first = run(&mut engine(busy_with("hits", warp)), LENGTH * 3);
        let second = run(&mut engine(busy_with("hits", warp)), LENGTH * 3);
        assert!(first.iter().any(|level| level.abs() > 0.1));
        assert!(
            first
                .iter()
                .zip(&second)
                .all(|(a, b)| a.to_bits() == b.to_bits()),
            "{warp:?}"
        );
    }
}

/// The root mean square of both channels.
fn rms(out: &[f32]) -> f32 {
    (out.iter().map(|level| level * level).sum::<f32>() / out.len().max(1) as f32).sqrt()
}

/// The loudest frame of either channel.
fn peak(out: &[f32]) -> f32 {
    out.iter().fold(0.0, |most, level| most.max(level.abs()))
}

#[test]
fn output_stays_bounded_on_silence_clicks_and_full_scale_noise() {
    for warp in APART {
        let silent = run(&mut engine(busy_with("silence", warp)), LENGTH * 2);
        assert!(silent.iter().all(|level| *level == 0.0), "{warp:?}");
    }
    for (file, warp) in ["clicks", "noise"]
        .into_iter()
        .flat_map(|file| APART.map(|warp| (file, warp)))
    {
        // Played as it is, it's as loud as it gets through the track.
        let played = run(
            &mut engine(song(file, Warp::Repitch, PlayMode::Loop, "C-3", 120_000)),
            LENGTH * 2,
        );
        let (dry, dry_rms) = (peak(&played), rms(&played));
        assert!(dry > 0.5, "{file}: {dry}");
        let stretched = run(&mut engine(busy_with(file, warp)), LENGTH * 3);
        let tempo = run(
            &mut engine(song(file, warp, PlayMode::Tempo, "C-4", 61_000)),
            LENGTH * 3,
        );
        for out in [stretched, tempo] {
            let (found, power) = (peak(&out), rms(&out));
            assert!(out.iter().all(|level| level.is_finite()), "{file} {warp:?}");
            if warp == Warp::Stretch {
                // The heads' crossfade never goes past what it reads (the reader's own tests
                // check that exactly); through the track's filter a stretched sound's peak is a
                // little different.
                assert!(found <= dry * 1.5, "{file} {warp:?}: {found} over {dry}");
            } else {
                // A spectral stretch keeps the level, but where it spreads phases at random, as
                // past twice as long, full-scale noise peaks higher, as any noise with random
                // phases does.
                assert!(found <= dry * 3.0, "{file} {warp:?}: {found} over {dry}");
                assert!(
                    power <= dry_rms * 1.5,
                    "{file} {warp:?}: {power} RMS over {dry_rms}"
                );
            }
        }
    }
}
