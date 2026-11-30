//! A section's tempo (#708): a section with a tempo of its own plays at it from its first step,
//! and the next plays at its own or the song's again, with no ramp. Every frame is still counted
//! from an origin, which moves to the section's start, so nothing builds up.

use std::sync::Arc;

use vt_engine::engine::{Engine, SectionLoop, frame_of_step};
use vt_engine::published::Published;
use vt_engine::render::{RenderOptions, render_loop, render_stems};
use vt_model::groove::{Groove, GrooveId};
use vt_model::sample::SampleData;
use vt_model::samples::SamplePool;
use vt_model::song::{Chain, ChainEntry, Phrase, Section, Song};

const RATE: u32 = 48_000;
/// A step at the song's 120 BPM, and at the second section's 60.
const STEP: usize = 6000;
const SLOW: usize = 12_000;
/// A nudge's unit, a 24th of a sixteenth, at 120 BPM.
const NUDGE: usize = 250;

/// A short hit, so each note's start shows.
fn hits() -> Arc<SamplePool> {
    let mut pool = SamplePool::default();
    pool.insert(
        "s",
        SampleData {
            frames: vec![[1.0, 1.0]; 10],
        },
    );
    Arc::new(pool)
}

/// One track at 120 BPM and a section for each of these lists of rows, each its own chain, at
/// these tempos of their own, `None` following the song's.
fn song(sections: &[(&[&str], Option<u32>)]) -> Song {
    let mut song = Song::new(1);
    song.sample_on(0, "s");
    song.tracks[0].mods[0].adsr.attack_ms = 0;
    song.tracks[0].mods[0].adsr.release_ms = 0;
    song.limiter = false;
    song.sections.clear();
    for (at, (rows, millibpm)) in sections.iter().enumerate() {
        let id = at as u32 + 0x10;
        let steps = rows.iter().map(|text| text.parse().unwrap()).collect();
        let track = &mut song.tracks[0];
        track
            .phrases
            .insert(id, Arc::new(Phrase::from_steps(steps)));
        let entries = vec![ChainEntry {
            phrase: id,
            transpose: 0,
        }];
        let label = String::new();
        track.chains.insert(id, Arc::new(Chain { entries, label }));
        song.sections.push(Section {
            chains: vec![Some(id)],
            millibpm: *millibpm,
            ..Section::default()
        });
    }
    song
}

const FOUR: &[&str] = &["C-3 --", "C-3 --", "C-3 --", "C-3 --"];

/// Four steps at the song's tempo, then four at 60 BPM.
fn slower() -> Song {
    song(&[(FOUR, None), (FOUR, Some(60_000))])
}

fn version(song: &Song) -> Arc<Published> {
    Arc::new(Published::new(Arc::new(song.clone()), hits()))
}

/// Where notes begin in what's played.
fn starts(out: &[f32]) -> Vec<usize> {
    let left: Vec<f32> = out.iter().step_by(2).copied().collect();
    let on = |at: usize| left[at].abs() > 0.001;
    (0..left.len())
        .filter(|&at| on(at) && (at == 0 || !on(at - 1)))
        .collect()
}

/// Play on so many frames.
fn run(engine: &mut Engine, frames: usize) -> Vec<f32> {
    let mut out = vec![0.0; frames * 2];
    engine.process(&mut out);
    out
}

#[test]
fn a_section_at_another_tempo_lands_its_steps_at_it() {
    let mut engine = Engine::new(RATE, version(&slower()));
    engine.play_from(0);
    assert_eq!(engine.millibpm(), 120_000);
    let out = run(&mut engine, 4 * STEP + 4 * SLOW + STEP);
    let first = 4 * STEP;
    assert_eq!(
        starts(&out),
        [
            0,
            STEP,
            2 * STEP,
            3 * STEP,
            first,
            first + SLOW,
            first + 2 * SLOW,
            first + 3 * SLOW,
            // The song's tempo again, from the first section's first step.
            first + 4 * SLOW,
        ]
    );
    assert_eq!(engine.millibpm(), 120_000, "back at the song's");
}

#[test]
fn the_tempo_playing_is_the_sections() {
    let mut engine = Engine::new(RATE, version(&slower()));
    engine.play_from(0);
    run(&mut engine, 4 * STEP + 100);
    assert_eq!(engine.millibpm(), 60_000);
    assert_eq!(engine.section(), 1);
}

#[test]
fn a_render_is_each_sections_steps_at_its_tempo() {
    let song = slower();
    assert_eq!(frame_of_step(&song, RATE, 4) as usize, 4 * STEP);
    assert_eq!(frame_of_step(&song, RATE, 8) as usize, 4 * STEP + 4 * SLOW);
    // Round again, the first section at the song's tempo.
    assert_eq!(
        frame_of_step(&song, RATE, 9) as usize,
        4 * STEP + 4 * SLOW + STEP
    );
    let out = render_loop(version(&song), RATE, RenderOptions::default());
    assert_eq!(out.len(), (4 * STEP + 4 * SLOW) * 2);
    let first = 4 * STEP;
    assert_eq!(
        starts(&out),
        [
            0,
            STEP,
            2 * STEP,
            3 * STEP,
            first,
            first + SLOW,
            first + 2 * SLOW,
            first + 3 * SLOW
        ]
    );
    // A second time round the song is the same again, at each section's tempo.
    let options = RenderOptions {
        rows: Some(16),
        ..RenderOptions::default()
    };
    let twice = render_loop(version(&song), RATE, options);
    assert_eq!(twice.len(), 2 * out.len());
    assert_eq!(twice[..out.len()], out[..]);
    // Stems are the same length, a section at a time.
    let stems = render_stems(
        &Published::new(Arc::new(song), hits()),
        RATE,
        RenderOptions::default(),
    );
    assert!(stems.iter().all(|stem| stem.samples.len() == out.len()));
}

#[test]
fn a_render_with_every_section_at_the_songs_tempo_is_as_it_was() {
    // A section given the song's own tempo, and one at a tempo the steps don't divide evenly
    // into frames, both count from one origin with no moves.
    for millibpm in [120_000, 137_630] {
        let mut same = song(&[(FOUR, Some(millibpm)), (FOUR, Some(millibpm))]);
        same.millibpm = millibpm;
        let plain = {
            let mut plain = same.clone();
            for section in &mut plain.sections {
                section.millibpm = None;
            }
            plain
        };
        for step in 0..20 {
            assert_eq!(
                frame_of_step(&same, RATE, step),
                vt_engine::engine::sample_of_tick(
                    step * vt_model::constants::TICKS_PER_STEP,
                    RATE,
                    millibpm
                )
            );
        }
        let rendered = |song: &Song| render_loop(version(song), RATE, RenderOptions::default());
        assert_eq!(rendered(&same), rendered(&plain));
    }
}

#[test]
fn a_step_worked_out_ahead_across_the_start_lands_at_the_new_tempo() {
    // Pushed early by its groove, the second section's first and third steps are worked out ahead
    // of their places, the first before the first section has ended.
    let mut early = slower();
    early.grooves = vec![Groove::pattern(&[0, 0, 0, 0, -60, 0, -60, 0])];
    early.groove = GrooveId::custom(0).unwrap();
    // Its second step nudged early too, worked out after the move at the new tempo, so the nudge
    // is twice as long in frames.
    let rows = ["C-3 --", "C-3 -- -4", "C-3 --", "C-3 --"];
    let phrase = Arc::make_mut(early.tracks[0].phrases.get_mut(&0x11).unwrap());
    *phrase = Phrase::from_steps(rows.iter().map(|text| text.parse().unwrap()).collect());
    let mut engine = Engine::new(RATE, version(&early));
    engine.play_from(0);
    let out = run(&mut engine, 4 * STEP + 4 * SLOW);
    // 60 ticks early is 1500 frames at 120 BPM, and 3000 at 60.
    let first = 4 * STEP;
    assert_eq!(
        starts(&out),
        [
            0,
            STEP,
            2 * STEP,
            3 * STEP,
            first - 3000,
            first + SLOW - 4 * 2 * NUDGE,
            first + 2 * SLOW - 3000,
            first + 3 * SLOW,
        ]
    );
}

#[test]
fn the_steps_before_a_section_worked_out_early_still_play_at_the_tempo_before() {
    // While the second section's first step is worked out early, the first is still heard, and
    // the tempo playing is still its.
    let mut early = slower();
    early.grooves = vec![Groove::pattern(&[0, 0, 0, 0, -60, 0, -60, 0])];
    early.groove = GrooveId::custom(0).unwrap();
    let mut engine = Engine::new(RATE, version(&early));
    engine.play_from(0);
    // 30 ticks before the first section ends, after the second's first step has been worked out.
    run(&mut engine, 4 * STEP - 750);
    assert_eq!(engine.section(), 1, "worked out");
    assert_eq!(
        engine.millibpm(),
        120_000,
        "but still heard at the first's tempo"
    );
    run(&mut engine, 1000);
    assert_eq!(engine.millibpm(), 60_000);
}

#[test]
fn playing_from_a_section_starts_at_its_tempo() {
    let mut engine = Engine::new(RATE, version(&slower()));
    engine.play_section(1, 0);
    assert_eq!(engine.millibpm(), 60_000);
    let out = run(&mut engine, 4 * SLOW + STEP);
    assert_eq!(
        starts(&out),
        [0, SLOW, 2 * SLOW, 3 * SLOW, 4 * SLOW],
        "and the first section's at the song's after it"
    );
    // From partway through, and with a section of no length before it skipped over.
    let mut skipping = song(&[(FOUR, None), (&[], Some(90_000)), (FOUR, Some(60_000))]);
    skipping.sections[1].chains = vec![None];
    let mut engine = Engine::new(RATE, version(&skipping));
    engine.play_section(2, 2);
    assert_eq!(starts(&run(&mut engine, 2 * SLOW)), [0, SLOW]);
    engine.play_section(1, 0);
    let out = run(&mut engine, 4 * SLOW);
    assert_eq!(
        starts(&out),
        [0, SLOW, 2 * SLOW, 3 * SLOW],
        "at the next one's"
    );
}

#[test]
fn an_edit_while_playing_keeps_the_sections_tempo() {
    let song = slower();
    let mut engine = Engine::new(RATE, version(&song));
    engine.play_from(0);
    run(&mut engine, 4 * STEP + SLOW / 2);
    // The song's tempo changes while the section with its own plays.
    let mut edited = song;
    edited.millibpm = 100_000;
    engine.swap(version(&edited));
    assert_eq!(engine.millibpm(), 60_000);
    let out = run(&mut engine, 3 * SLOW);
    assert_eq!(
        starts(&out),
        [SLOW / 2, SLOW / 2 + SLOW, SLOW / 2 + 2 * SLOW]
    );
    // Its own tempo changed is heard at once, from where it's got to.
    let mut faster = edited;
    faster.sections[1].millibpm = Some(120_000);
    engine.swap(version(&faster));
    assert_eq!(engine.millibpm(), 120_000);
    // Half a slow step to its last step, now half a step, and then the song's new tempo, 7200
    // frames a step, from the first section's start.
    let out = run(&mut engine, STEP / 2 + 7200 + 100);
    assert_eq!(starts(&out), [STEP / 2, STEP / 2 + 7200]);
}

#[test]
fn a_launch_leaves_the_tempo_with_the_section_and_a_loop_keeps_each_its_own() {
    let mut engine = Engine::new(RATE, version(&slower()));
    engine.loop_sections(Some(SectionLoop::one(1)));
    engine.play_section(1, 0);
    run(&mut engine, 100);
    // The first section's chain launched on the slow section plays at the slow section's tempo.
    engine.launch(0, Some(0x10));
    let out = run(&mut engine, 8 * SLOW);
    assert_eq!(engine.millibpm(), 60_000);
    let found = starts(&out);
    assert_eq!(found.len(), 8, "{found:?}");
    assert!(
        found.windows(2).all(|pair| pair[1] - pair[0] == SLOW),
        "{found:?}"
    );
    // Looping both, each keeps its own.
    let mut engine = Engine::new(RATE, version(&slower()));
    engine.loop_sections(Some(SectionLoop::new(0, 1)));
    engine.play_from(0);
    let out = run(&mut engine, 2 * (4 * STEP + 4 * SLOW));
    let found = starts(&out);
    let gaps: Vec<usize> = found.windows(2).map(|pair| pair[1] - pair[0]).collect();
    assert_eq!(
        gaps,
        [vec![STEP; 4], vec![SLOW; 4], vec![STEP; 4], vec![SLOW; 3]].concat()
    );
}

#[test]
fn a_delay_synced_to_the_tempo_follows_the_sections() {
    use vt_model::insert::{Delay, Insert};
    // A hit at the slow section's start, and a sixteenth's delay heard alone, once round.
    let rests: &[&str] = &["--- --", "--- --", "--- --", "--- --"];
    let hit: &[&str] = &["C-3 --", "--- --", "--- --", "--- --"];
    let mut delayed = song(&[(rests, None), (hit, Some(60_000))]);
    delayed.tracks[0].inserts[0] = Insert::Delay(Delay {
        time: 6,
        feedback: 0,
        ping_pong: 0,
        mix: 0xFF,
        retime: 1,
        ..Delay::DEFAULT
    });
    let mut engine = Engine::new(RATE, version(&delayed));
    engine.play_from(0);
    let out = run(&mut engine, 4 * STEP + 2 * SLOW);
    let left: Vec<f32> = out.iter().step_by(2).copied().collect();
    // Its repeat comes a step of the section's tempo after the hit, not the song's.
    let echo = (4 * STEP + 100..left.len())
        .max_by(|a, b| left[*a].abs().total_cmp(&left[*b].abs()))
        .unwrap();
    assert!(echo.abs_diff(4 * STEP + SLOW) < 50, "{echo}");
    let early = &left[5 * STEP - 200..5 * STEP + 200];
    assert!(early.iter().all(|level| level.abs() < 0.01));
}
