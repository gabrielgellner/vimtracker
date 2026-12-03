//! Warp markers (#290): under `Play`'s `Tempo`, each marker pins a frame of the sample to a step,
//! and the sound between two markers plays over the steps between them, so a loosely played loop
//! lands every hit on its step, at every warp: `Re-pitch` by its speed, so its pitch moves stretch
//! by stretch, `Beats` by starting each marked sound on its step, and `Stretch` and `Spectral` by
//! stretching, at the sound's pitch.

use std::sync::Arc;

use vt_engine::engine::Engine;
use vt_engine::published::Published;
use vt_model::analysis::Analysis;
use vt_model::bank::{BankEntry, ContentHash, Fill, Warp};
use vt_model::onsets::Onset;
use vt_model::sample::{Decoded, SampleData};
use vt_model::samples::SamplePool;
use vt_model::settings::{PlayMode, SettingId};
use vt_model::song::Song;
use vt_model::warp::{STEP_TICKS, WarpMarker};

use crate::tutorial_breaks::{find_break, pool_for, skipped};

const RATE: u32 = 48_000;
/// Each sample's length: a second, 16 steps of 3000 frames.
const LENGTH: usize = RATE as usize;
const STEPS: u32 = 16;
const STEP: usize = LENGTH / STEPS as usize;
/// How far off its step each hit was played, in frames: up to 400 either way, 8 ms.
const OFF: [i64; 16] = [
    0, 310, -260, 180, -400, 90, 350, -150, 40, -300, 220, 400, -200, 120, -350, 260,
];
/// How long a hit sounds before it's silent, in the file's frames.
const HIT: usize = 1200;
/// A step at 120 BPM, at 48 kHz: the loop lasts two seconds, so it plays at half speed.
const OUT_STEP: usize = 6000;

/// Where each hit starts in the file.
fn hit_start(step: usize) -> usize {
    (step as i64 * STEP as i64 + OFF[step]) as usize
}

/// A second of drum hits played loosely, one near each step: a noise burst over a falling sine,
/// decaying fast and silent before the next; and a ramp, so a frame's level says where it was read.
fn pool() -> Arc<SamplePool> {
    let mut pool = SamplePool::default();
    let mut seed = 7_u64;
    let mut noise = move || {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (seed >> 40) as f32 / (1 << 24) as f32 * 2.0 - 1.0
    };
    let mut hits = vec![[0.0_f32; 2]; LENGTH];
    for step in 0..STEPS as usize {
        let start = hit_start(step);
        for into in 0..HIT {
            let decay = (-(into as f32) / 300.0).exp();
            let body = (into as f32 * 0.05).sin() * 0.5;
            let value = (body + noise() * 0.5) * decay;
            hits[start + into] = [value, value];
        }
    }
    let ramp: Vec<[f32; 2]> = (0..LENGTH)
        .map(|at| at as f32 / LENGTH as f32)
        .map(|value| [value, value])
        .collect();
    // A held tone, 480 Hz, a hundred frames a cycle, so a stretch of it is heard as one.
    let tone: Vec<[f32; 2]> = (0..LENGTH)
        .map(|at| (at as f32 * std::f32::consts::TAU / 100.0).sin() * 0.5)
        .map(|value| [value, value])
        .collect();
    let files = [("hits", hits), ("ramp", ramp), ("tone", tone)];
    for (number, (name, frames)) in files.into_iter().enumerate() {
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

fn hash(number: usize) -> ContentHash {
    ContentHash(300 + number as u128)
}

/// One track playing a file's entry on `Tempo` with a warp, the entry lasting 16 steps, at a
/// tempo, a note on its first step of a phrase long enough that it isn't played again, with these
/// markers, each a frame and a tick.
fn song(file: &str, warp: Warp, millibpm: u32, markers: &[(u64, u64)]) -> Song {
    let markers: Vec<WarpMarker> = markers
        .iter()
        .map(|&(frame, tick)| WarpMarker::new(frame, tick))
        .collect();
    song_of(file, warp, Fill::Gap, millibpm, &markers)
}

/// The same with markers that may play by their own warp or tune, and a fill for `Beats`.
fn song_of(file: &str, warp: Warp, fill: Fill, millibpm: u32, markers: &[WarpMarker]) -> Song {
    let mut song = Song::new(1);
    song.limiter = false;
    song.millibpm = millibpm;
    let number = ["hits", "ramp", "tone"]
        .iter()
        .position(|name| *name == file)
        .unwrap();
    let mut entry = BankEntry::of_file(file, hash(number));
    entry.edit.play.warp = warp;
    entry.edit.play.fill = fill;
    entry.edit.hints.set_length_steps(Some(STEPS));
    for marker in markers {
        let put = entry.edit.points.put_warp(*marker, LENGTH as u64, STEPS);
        assert!(put.is_some(), "{marker:?}");
    }
    song.bank.set(1, Some(entry));
    let track = &mut song.tracks[0];
    track.set_setting(SettingId::SAMPLE, 1);
    track.set_setting(SettingId::PLAY, PlayMode::Tempo as u8);
    track.mods[0].adsr.attack_ms = 0;
    track.mods[0].adsr.release_ms = 0;
    let phrase = Arc::make_mut(track.phrases.get_mut(&0).unwrap());
    phrase.set_len(4096);
    *phrase.step_mut(0).unwrap() = "C-3 -- --- --- ---".parse().unwrap();
    song
}

/// Each hit pinned to its step.
fn markers() -> Vec<(u64, u64)> {
    (1..STEPS as usize)
        .map(|step| (hit_start(step) as u64, step as u64 * STEP_TICKS))
        .collect()
}

fn engine(song: Song, pool: Arc<SamplePool>) -> Engine {
    let mut engine = Engine::new(RATE, Arc::new(Published::new(Arc::new(song), pool)));
    engine.play_from(0);
    engine
}

/// Play on so many frames, and give the left channel.
fn run(engine: &mut Engine, frames: usize) -> Vec<f32> {
    let mut out = vec![0.0; frames * 2];
    engine.process(&mut out);
    out.iter().step_by(2).copied().collect()
}

/// The first frame from `from` on whose level is past `level`.
fn rises_at(out: &[f32], from: usize, level: f32) -> Option<usize> {
    out[from..]
        .iter()
        .position(|found| found.abs() > level)
        .map(|at| at + from)
}

fn peak(out: &[f32]) -> f32 {
    out.iter().fold(0.0, |most, level| most.max(level.abs()))
}

/// Where each step's hit is heard in what's played, a step at a time from the second on, with
/// its step's start at `step` frames apart: the first rise past a third of the loudest, from
/// 1500 frames before it's due.
fn heard(out: &[f32], step: usize) -> Vec<(usize, usize)> {
    let peak = peak(out);
    (1..STEPS as usize)
        .map(|hit| {
            let due = hit * step;
            let found = rises_at(out, due - 1500, peak * 0.3).expect("the hit is heard");
            (due, found)
        })
        .collect()
}

/// How far off its step the furthest hit is heard, in frames.
fn furthest(out: &[f32], step: usize) -> usize {
    heard(out, step)
        .into_iter()
        .map(|(due, found)| due.abs_diff(found))
        .max()
        .unwrap_or(0)
}

#[test]
fn without_markers_the_loose_hits_play_off_the_grid() {
    let pool = pool();
    let out = run(
        &mut engine(song("hits", Warp::Repitch, 120_000, &[]), pool),
        LENGTH * 2,
    );
    // Each frame off in the file is two in what's played, at half speed.
    let off = furthest(&out, OUT_STEP);
    assert!(off >= 700, "{off}");
}

#[test]
fn with_a_marker_on_each_hit_every_hit_lands_on_its_step_at_every_warp() {
    let pool = pool();
    // Re-pitch and Beats land on the frame; the stretchers within their own timing, a grain's
    // splice for `Stretch`, a window's smear for `Spectral`, as decisions 510 and 511 measure it.
    for (warp, within) in [
        (Warp::Repitch, 24),
        (Warp::Beats, 64),
        (Warp::Stretch, 120),
        (Warp::Spectral, 240),
    ] {
        let out = run(
            &mut engine(song("hits", warp, 120_000, &markers()), Arc::clone(&pool)),
            LENGTH * 2,
        );
        for (due, found) in heard(&out, OUT_STEP) {
            assert!(
                due.abs_diff(found) <= within,
                "{warp:?}: a hit due at {due} is heard at {found}"
            );
        }
    }
}

#[test]
fn beats_with_markers_start_each_marked_sound_on_its_step_at_its_own_speed() {
    let out = run(
        &mut engine(song("hits", Warp::Beats, 120_000, &markers()), pool()),
        LENGTH * 2,
    );
    // Each hit plays as it was recorded, at its own speed: it's silent again a hit's length on.
    for (due, _) in heard(&out, OUT_STEP) {
        let quiet = out[due + HIT + 100..due + HIT + 400]
            .iter()
            .all(|level| level.abs() < 0.01);
        assert!(quiet, "the hit due at {due} plays at its own speed");
    }
}

#[test]
fn re_pitch_plays_each_stretch_at_its_own_speed_and_so_its_own_pitch() {
    // The ramp's first quarter pinned to its first half: a quarter of its speed, then three
    // quarters, over two seconds a round.
    let song = song("ramp", Warp::Repitch, 120_000, &[(12_000, 8 * STEP_TICKS)]);
    let mut engine = engine(song, pool());
    let first = run(&mut engine, 24_000);
    let at = |engine: &Engine| engine.playheads(0)[0].expect("it plays").frame;
    assert!(at(&engine).abs_diff(6000) <= 1, "{}", at(&engine));
    run(&mut engine, 24_000);
    assert!(at(&engine).abs_diff(12_000) <= 1, "{}", at(&engine));
    let second = run(&mut engine, 24_000);
    assert!(at(&engine).abs_diff(30_000) <= 1, "{}", at(&engine));
    // Its level climbs a quarter as fast as recorded, then three quarters.
    let slope = |out: &[f32]| (out[20_000] - out[10_000]) / 10_000.0 * LENGTH as f32;
    assert!((slope(&first) - 0.25).abs() < 0.01, "{}", slope(&first));
    assert!((slope(&second) - 0.75).abs() < 0.01, "{}", slope(&second));
    // Round again, and on over many bars, never drifting.
    run(&mut engine, 24_000 + 96_000 * 15 + 24_000);
    assert!(at(&engine).abs_diff(6000) <= 1, "{}", at(&engine));
}

#[test]
fn a_tempo_change_while_it_plays_keeps_the_markers_on_their_steps() {
    let pool = pool();
    for warp in [Warp::Repitch, Warp::Beats] {
        let first = song("hits", warp, 120_000, &markers());
        let mut faster = first.clone();
        faster.millibpm = 150_000;
        let mut engine = engine(first, Arc::clone(&pool));
        // Four steps at 120, then the rest at 150, a step of 4800 frames.
        let before = run(&mut engine, 4 * OUT_STEP);
        engine.swap(Arc::new(Published::new(
            Arc::new(faster),
            Arc::clone(&pool),
        )));
        let after = run(&mut engine, 12 * 4800 + 2000);
        let out: Vec<f32> = before.into_iter().chain(after).collect();
        let peak = peak(&out);
        for hit in 5..STEPS as usize {
            let due = 4 * OUT_STEP + (hit - 4) * 4800;
            let found = rises_at(&out, due - 1500, peak * 0.3).unwrap();
            assert!(
                due.abs_diff(found) <= 64,
                "{warp:?}: hit {hit} due at {due}, heard at {found}"
            );
        }
    }
}

#[test]
fn markers_only_pin_the_sound_under_tempo() {
    // Played once through at its own speed, the markers change nothing.
    let mut song = song("hits", Warp::Repitch, 120_000, &markers());
    song.tracks[0].set_setting(SettingId::PLAY, PlayMode::OneShot as u8);
    let out = run(&mut engine(song, pool()), LENGTH);
    let peak = peak(&out);
    for step in 1..STEPS as usize {
        let due = hit_start(step);
        let found = rises_at(&out, due - 500, peak * 0.3).unwrap();
        assert!(due.abs_diff(found) <= 4, "{due} {found}");
    }
}

#[test]
fn a_note_heard_from_the_keys_under_tempo_follows_the_markers_as_the_tracks_own_do() {
    let pool = pool();
    let heard = |markers: &[(u64, u64)]| {
        let mut song = song("hits", Warp::Repitch, 120_000, markers);
        let phrase = Arc::make_mut(song.tracks[0].phrases.get_mut(&0).unwrap());
        *phrase.step_mut(0).unwrap() = vt_model::step::Step::default();
        let mut engine = Engine::new(
            RATE,
            Arc::new(Published::new(Arc::new(song), Arc::clone(&pool))),
        );
        engine.hold_preview(0, 60, 127);
        furthest(&run(&mut engine, LENGTH * 2), OUT_STEP)
    };
    let loose = heard(&[]);
    assert!(loose >= 700, "without markers, off the grid: {loose}");
    let pinned = heard(&markers());
    assert!(pinned <= 24, "with them, on its steps: {pinned}");
}

#[test]
fn renders_with_markers_repeat_bit_for_bit() {
    let pool = pool();
    for warp in Warp::ALL {
        let render = || {
            let mut out = vec![0.0; LENGTH * 4];
            engine(song("hits", warp, 132_000, &markers()), Arc::clone(&pool)).process(&mut out);
            out
        };
        let (first, second) = (render(), render());
        assert!(
            first
                .iter()
                .zip(&second)
                .all(|(a, b)| a.to_bits() == b.to_bits()),
            "{warp:?}"
        );
    }
}

/// Live's Jazz Break, two bars of sixteenths played by hand, with markers from its sounds: at 100
/// BPM every hit is where its step starts, whichever warp keeps its place.
#[test]
fn a_real_breaks_hits_land_on_their_steps() {
    let Some(file) = find_break() else {
        skipped("Warping the break");
        return;
    };
    const PATH: &str = "live:Samples/Loops/Drums/Full/Jazz Break 125 bpm.aif";
    const HASH: ContentHash = ContentHash(0x5923_2e32_0ddf_e293_ffce_509b_9f7f_689e);
    const FRAMES: u64 = 169_344;
    let decoded = vt_model::sample::decode_sample(&file).unwrap();
    let hits = Analysis::of(HASH, &decoded).onsets(vt_model::onsets::DEFAULT_SENS);
    for warp in [Warp::Repitch, Warp::Stretch, Warp::Spectral] {
        let mut song = Song::new(1);
        song.limiter = false;
        song.millibpm = 100_000;
        let mut entry = BankEntry::of_file(PATH, HASH);
        entry.edit.play.warp = warp;
        entry.edit.hints.set_length_steps(Some(32));
        let made = entry
            .edit
            .points
            .warps_from_sounds(&hits, FRAMES, 32, |_| 0);
        assert_eq!(made, 31, "a marker on every hit but the first");
        song.bank.set(1, Some(entry.clone()));
        let track = &mut song.tracks[0];
        track.set_setting(SettingId::SAMPLE, 1);
        track.set_setting(SettingId::PLAY, PlayMode::Tempo as u8);
        let phrase = Arc::make_mut(track.phrases.get_mut(&0).unwrap());
        phrase.set_len(4096);
        *phrase.step_mut(0).unwrap() = "C-3 -- --- --- ---".parse().unwrap();
        let pool = Arc::new(pool_for(&song, &file));
        let mut engine = engine(song, pool);
        // A step at 100 BPM is 7200 frames.
        let mut played = 0;
        for marker in &entry.edit.points.warps {
            let step = (marker.tick / STEP_TICKS) as usize;
            let to = step * 7200;
            run(&mut engine, to - played);
            played = to;
            let at = engine.playheads(0)[0].expect("it plays").frame as f64;
            let expected = marker.frame as f64 * f64::from(RATE) / 44_100.0;
            assert!(
                (at - expected).abs() <= 2.0,
                "{warp:?}: step {step} at {at}, its hit at {expected}"
            );
        }
    }
}

/// A marker on a step playing the stretch from it by a warp of its own, and perhaps a tune.
fn own(step: usize, warp: Option<Warp>, tune: Option<i8>) -> WarpMarker {
    WarpMarker {
        warp,
        tune,
        ..WarpMarker::new((step * STEP) as u64, step as u64 * STEP_TICKS)
    }
}

/// How fast the ramp climbs between two frames of what's played, against as recorded.
fn climb(out: &[f32], from: usize, to: usize) -> f32 {
    (out[to] - out[from]) / (to - from) as f32 * LENGTH as f32
}

#[test]
fn a_markers_own_warp_plays_the_stretch_from_it_and_the_sounds_warp_takes_over_after() {
    // The ramp at half speed, `Re-pitch`, but for steps 8 to 12, which play by `Beats`: the sound
    // marked on step 8 starts on its step at its own speed, then leaves a gap until step 12.
    let markers = [
        own(4, None, None),
        own(8, Some(Warp::Beats), None),
        own(12, None, None),
    ];
    let song = song_of("ramp", Warp::Repitch, Fill::Gap, 120_000, &markers);
    let out = run(&mut engine(song, pool()), LENGTH * 2);
    let at = |frame: usize| frame as f32 / LENGTH as f32;
    // Re-pitch before: half as fast as recorded.
    assert!((climb(&out, 13_000, 23_000) - 0.5).abs() < 0.01);
    assert!((out[20_000] - at(10_000)).abs() < 0.002, "{}", out[20_000]);
    // Beats from step 8: at its own speed from its marker, then silent.
    assert!((out[50_000] - at(26_000)).abs() < 0.002, "{}", out[50_000]);
    assert!((climb(&out, 50_000, 58_000) - 1.0).abs() < 0.01);
    assert!(out[62_000..70_000].iter().all(|level| level.abs() < 1e-4));
    // Re-pitch again from step 12, from where the time is.
    assert!((out[80_000] - at(40_000)).abs() < 0.002, "{}", out[80_000]);
    assert!((climb(&out, 76_000, 92_000) - 0.5).abs() < 0.01);
}

#[test]
fn a_markers_own_tune_moves_the_pitch_of_its_stretch_alone() {
    // Steps 8 to 12 by `Beats` an octave up, so their sound plays twice as fast; the rest by
    // `Beats` at the sound's own tune.
    let markers = [own(8, None, Some(12)), own(12, None, None)];
    let song = song_of("ramp", Warp::Beats, Fill::Gap, 120_000, &markers);
    let out = run(&mut engine(song, pool()), LENGTH * 2);
    assert!((climb(&out, 5000, 13_000) - 1.0).abs() < 0.01);
    assert!((climb(&out, 49_000, 53_000) - 2.0).abs() < 0.02);
    assert!((climb(&out, 73_000, 81_000) - 1.0).abs() < 0.01);
}

#[test]
fn a_markers_own_warp_and_tune_the_same_as_the_sounds_play_the_same_bits() {
    let pool = pool();
    for warp in Warp::ALL {
        let render = |song: Song| {
            let mut out = vec![0.0; LENGTH * 4];
            engine(song, Arc::clone(&pool)).process(&mut out);
            out
        };
        let plain = render(song("hits", warp, 132_000, &markers()));
        let marked: Vec<WarpMarker> = markers()
            .into_iter()
            .map(|(frame, tick)| WarpMarker {
                warp: Some(warp),
                tune: Some(0),
                ..WarpMarker::new(frame, tick)
            })
            .collect();
        let own = render(song_of("hits", warp, Fill::Gap, 132_000, &marked));
        assert!(
            plain
                .iter()
                .zip(&own)
                .all(|(a, b)| a.to_bits() == b.to_bits()),
            "{warp:?}"
        );
    }
}

/// A file under `Beats` with a marker on every step: at 120 BPM each sound lasts half its step,
/// played at its own speed, and the rest is filled as `fill` says.
fn filled(file: &str, fill: Fill, millibpm: u32) -> Vec<f32> {
    let markers: Vec<WarpMarker> = (1..STEPS as usize)
        .map(|step| own(step, None, None))
        .collect();
    let song = song_of(file, Warp::Beats, fill, millibpm, &markers);
    run(&mut engine(song, pool()), LENGTH * 2)
}

/// The root of the mean square of some frames.
fn rms(out: &[f32]) -> f32 {
    (out.iter().map(|level| level * level).sum::<f32>() / out.len() as f32).sqrt()
}

/// The most a frame moves from the one before.
fn jump(out: &[f32]) -> f32 {
    out.windows(2)
        .map(|pair| (pair[1] - pair[0]).abs())
        .fold(0.0, f32::max)
}

#[test]
fn beats_leaves_a_gap_where_a_sound_ends_early_unless_it_fills_it() {
    let at = |frame: usize| frame as f32 / LENGTH as f32;
    let gap = filled("ramp", Fill::Gap, 120_000);
    let bounce = filled("ramp", Fill::Bounce, 120_000);
    let tail = filled("ramp", Fill::Tail, 120_000);
    for step in 2..15 {
        let due = step * OUT_STEP;
        let end = at((step + 1) * STEP);
        // Every fill starts each sound on its step, as recorded.
        for out in [&gap, &bounce, &tail] {
            assert!((out[due + 200] - at(step * STEP + 200)).abs() < 0.002);
            assert!((climb(out, due + 300, due + 900) - 1.0).abs() < 0.02);
        }
        // The gap is silent, up to the next sound's pre-roll, 5 ms before it.
        assert!(
            gap[due + 3100..due + 5700]
                .iter()
                .all(|level| level.abs() < 1e-6)
        );
        // `Bounce` reads back and forth over the sound's last 50 ms, dying away.
        let gone = &bounce[due + 3100..due + 5700];
        assert!(gone.iter().all(|level| *level <= end + 1e-4));
        let early: f32 = gone[..400].iter().map(|level| level.abs()).sum();
        let late: f32 = gone[gone.len() - 400..]
            .iter()
            .map(|level| level.abs())
            .sum();
        assert!(early > 4.0 * late && late > 0.0, "{early} {late}");
        // `Tail` plays the sound's first half as it is, then stretches the rest over the step,
        // never reading past the sound's end.
        assert!((climb(&tail, due + 300, due + 1400) - 1.0).abs() < 0.02);
        assert!(
            tail[due..due + 5900]
                .iter()
                .all(|level| *level <= end + 1e-4)
        );
    }
}

#[test]
fn a_tail_holds_a_tone_through_the_gap_and_a_bounce_lets_it_die_away() {
    let gap = filled("tone", Fill::Gap, 120_000);
    let bounce = filled("tone", Fill::Bounce, 120_000);
    let tail = filled("tone", Fill::Tail, 120_000);
    let sounding = rms(&gap[2 * OUT_STEP + 500..2 * OUT_STEP + 2500]);
    for step in 2..15 {
        let due = step * OUT_STEP;
        let late = due + 4000..due + 5700;
        assert!(rms(&gap[late.clone()]) < 1e-6);
        let held = rms(&tail[late.clone()]);
        assert!(
            held > 0.6 * sounding,
            "step {step}: {held} against {sounding}"
        );
        let dying = rms(&bounce[late]);
        assert!(
            dying > 0.02 && dying < 0.6 * sounding,
            "step {step}: {dying}"
        );
        // Neither clicks: no frame moves much further than the tone's own steepest.
        for out in [&tail, &bounce] {
            let most = jump(&out[due + 100..due + OUT_STEP - 100]);
            assert!(most < 0.06, "step {step}: {most}");
            assert!(
                out[due..due + OUT_STEP]
                    .iter()
                    .all(|level| level.abs() <= 0.52)
            );
        }
    }
}

#[test]
fn a_fill_changes_nothing_where_each_sound_lasts_to_the_next() {
    // At 300 BPM a step is 2400 frames, shorter than each sound's 3000.
    let gap = filled("ramp", Fill::Gap, 300_000);
    for fill in [Fill::Bounce, Fill::Tail] {
        let out = filled("ramp", fill, 300_000);
        assert!(
            gap.iter()
                .zip(&out)
                .all(|(a, b)| a.to_bits() == b.to_bits()),
            "{fill:?}"
        );
    }
}

/// A snare on steps 0, 4, 8 and 12 of a second, each a noise held at 0.4 for 2600 frames then
/// gone, with an onset found half a step into each, 1500 frames, off the grid: inside the sound,
/// a change of its colour, where nothing rises; or, `burst`, a second hit at 0.9 there. Played
/// under `Beats` at 120 BPM, half its speed, with a marker on each hit after the first, as `g W`
/// puts them (#1207).
fn snare(burst: bool) -> Vec<f32> {
    let mut seed = 11_u64;
    let mut noise = move || {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (seed >> 40) as f32 / (1 << 24) as f32 * 2.0 - 1.0
    };
    let mut frames = vec![[0.0_f32; 2]; LENGTH];
    for hit in [0, 4, 8, 12] {
        for into in 0..2600 {
            let level = if burst && into >= 1500 { 0.9 } else { 0.4 };
            let value = noise() * level;
            frames[hit * STEP + into] = [value, value];
        }
    }
    let decoded = Decoded {
        samples: frames.iter().flatten().copied().collect(),
        channels: 2,
        rate: RATE,
    };
    let mut analysis = Analysis::of(hash(9), &decoded);
    // Strong enough that the entry's `Sens` keeps them all.
    analysis.onsets = [0, 4, 8, 12]
        .into_iter()
        .flat_map(|hit| [hit * STEP, hit * STEP + 1500])
        .map(|frame| Onset {
            frame: frame as u64,
            strength: 1.0,
        })
        .collect();
    let mut pool = SamplePool::default();
    pool.insert_analysis(Arc::new(analysis));
    pool.insert("snare", SampleData { frames });
    let mut song = song("hits", Warp::Beats, 120_000, &[]);
    let mut entry = BankEntry::of_file("snare", hash(9));
    entry.edit.play.warp = Warp::Beats;
    entry.edit.hints.set_length_steps(Some(STEPS));
    for hit in [4, 8, 12] {
        let marker = WarpMarker::new((hit * STEP) as u64, hit as u64 * STEP_TICKS);
        let put = entry.edit.points.put_warp(marker, LENGTH as u64, STEPS);
        assert!(put.is_some());
    }
    song.bank.set(1, Some(entry));
    run(&mut engine(song, Arc::new(pool)), LENGTH * 2)
}

#[test]
fn beats_plays_a_sound_whole_through_an_onset_inside_it_and_cuts_at_a_second_hit() {
    let held = snare(false);
    let burst = snare(true);
    for hit in [4, 8, 12] {
        let due = hit * OUT_STEP;
        // Inside the sound it plays on at its own speed, with no gap and no second attack: its
        // 2600 frames of noise, each 5 ms of it at the noise's level, then nothing.
        for window in held[due + 100..due + 2500].chunks(240) {
            assert!(rms(window) > 0.15, "step {hit}: {}", rms(window));
        }
        assert!(peak(&held[due + 2700..due + 5700]) < 1e-6, "step {hit}");
        // A second hit still starts a sound, on its place between the steps: silent before its
        // pre-roll, heard as the clock reaches it, half a step on, 3000 frames.
        assert!(rms(&burst[due + 1500..due + 2700]) < 1e-6, "step {hit}");
        let heard = rises_at(&burst, due + 2700, 0.6).expect("the second hit is heard");
        assert!(heard.abs_diff(due + 3000) < 30, "step {hit}: {heard}");
    }
}

/// A bass line, legato: a note on each of steps 0 to 7, each its own pitch, held at 0.5 into the
/// next with no break, the line stopping at step 8, and a note out of silence on step 12 held to
/// the end; an onset found on each note and, as `g W` puts them, a marker on each after the
/// first. Played under `Beats` at 120 BPM, half its speed (#1216).
fn bass_line() -> Vec<f32> {
    let mut frames = vec![[0.0_f32; 2]; LENGTH];
    let mut phase = 0.0_f32;
    for (frame, value) in frames.iter_mut().enumerate() {
        let step = frame / STEP;
        if (8..12).contains(&step) {
            phase = 0.0;
            continue;
        }
        // From 100 frames a cycle down by 6 a step, continuous in phase.
        phase += std::f32::consts::TAU / (100.0 - 6.0 * (step % 8) as f32);
        let level = phase.sin() * 0.5;
        *value = [level, level];
    }
    let decoded = Decoded {
        samples: frames.iter().flatten().copied().collect(),
        channels: 2,
        rate: RATE,
    };
    let notes = [0, 1, 2, 3, 4, 5, 6, 7, 12];
    let mut analysis = Analysis::of(hash(10), &decoded);
    analysis.onsets = notes
        .iter()
        .map(|step| Onset {
            frame: (step * STEP) as u64,
            strength: 1.0,
        })
        .collect();
    let mut pool = SamplePool::default();
    pool.insert_analysis(Arc::new(analysis));
    pool.insert("bass", SampleData { frames });
    let mut song = song("hits", Warp::Beats, 120_000, &[]);
    let mut entry = BankEntry::of_file("bass", hash(10));
    entry.edit.play.warp = Warp::Beats;
    entry.edit.hints.set_length_steps(Some(STEPS));
    for step in &notes[1..] {
        let marker = WarpMarker::new((step * STEP) as u64, *step as u64 * STEP_TICKS);
        let put = entry.edit.points.put_warp(marker, LENGTH as u64, STEPS);
        assert!(put.is_some());
    }
    song.bank.set(1, Some(entry));
    run(&mut engine(song, Arc::new(pool)), LENGTH * 2)
}

#[test]
fn beats_plays_a_legato_line_on_through_its_marked_notes_and_cuts_where_one_rises() {
    let out = bass_line();
    // The eight notes play on at their own speed, with no gap between them: every 5 ms of their
    // 24 000 frames at the tone's level, where cut at each marker the second half of each step
    // was silent.
    for (number, window) in out[100..23_900].chunks(240).enumerate() {
        assert!(rms(window) > 0.3, "window {number}: {}", rms(window));
    }
    assert!(peak(&out[24_200..71_000]) < 1e-6);
    // The note out of silence still starts on its step, 72 000 frames in, after its pre-roll.
    let heard = rises_at(&out, 71_000, 0.3).expect("the note is heard");
    assert!(heard.abs_diff(72_000) < 30, "{heard}");
}
