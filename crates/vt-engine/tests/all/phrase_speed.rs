//! A phrase's own speed (decision 486): it replaces its track's `Speed` wherever it's chained, a
//! `RATE` lock goes over it from its step as over a track's, its steps keep to their speed's grid
//! counted from the chain's start, and sections, renders and playing from a row count it.

use std::sync::Arc;

use vt_engine::engine::Engine;
use vt_engine::render::{RenderOptions, render_frames, render_loop};
use vt_model::sample::SampleData;
use vt_model::samples::SamplePool;
use vt_model::song::{Chain, ChainEntry, Phrase, Song};
use vt_model::speed::Speed;

use crate::support::version;

const RATE: u32 = 48_000;
/// 6000 frames a sixteenth at 120 BPM.
const STEP: usize = 6000;

/// A short hit, so each note's start shows.
fn hits_pool() -> Arc<SamplePool> {
    let mut pool = SamplePool::default();
    pool.insert(
        "s",
        SampleData {
            frames: vec![[1.0, 1.0]; 10],
        },
    );
    Arc::new(pool)
}

/// A phrase of these rows, at its own speed if it has one.
fn phrase(rows: &[&str], speed: Option<Speed>) -> Arc<Phrase> {
    let mut phrase = Phrase::from_steps(rows.iter().map(|row| row.parse().unwrap()).collect());
    phrase.set_speed(speed);
    Arc::new(phrase)
}

/// One track at `speed` whose chain plays these phrases in turn, in a section of `length` if
/// given.
fn song(speed: Speed, phrases: &[Arc<Phrase>], length: Option<usize>) -> Song {
    let mut song = Song::new(1);
    song.limiter = false;
    song.sample_on(0, "s");
    let track = &mut song.tracks[0];
    track.speed = speed;
    track.mods[0].adsr.attack_ms = 0;
    track.mods[0].adsr.release_ms = 0;
    let mut entries = Vec::new();
    for (id, phrase) in phrases.iter().enumerate() {
        track.phrases.insert(id as u32, Arc::clone(phrase));
        entries.push(ChainEntry {
            phrase: id as u32,
            transpose: 0,
        });
    }
    track.chains.insert(
        0,
        Arc::new(Chain {
            entries,
            label: String::new(),
        }),
    );
    song.sections[0].length = length;
    song
}

/// Where notes begin, in sixteenths, over this many sixteenths.
fn hits(song: &Song, steps: usize) -> Vec<f64> {
    let out: Vec<f32> = render_frames(version(song, hits_pool()), RATE, steps * STEP)
        .chunks(2)
        .map(|frame| frame[0])
        .collect();
    let on = |at: usize| out[at].abs() > 0.001;
    (0..out.len())
        .filter(|&at| on(at) && (at == 0 || !on(at - 1)))
        .map(|at| at as f64 / STEP as f64)
        .collect()
}

const FOUR: [&str; 4] = ["C-3 --"; 4];

#[test]
fn an_eighth_phrase_after_a_sixteenth_one_plays_eighths_on_a_sixteenth_track() {
    let played = song(
        Speed::Sixteenth,
        &[phrase(&FOUR, None), phrase(&FOUR, Some(Speed::Eighth))],
        None,
    );
    assert_eq!(
        hits(&played, 13),
        [0.0, 1.0, 2.0, 3.0, 4.0, 6.0, 8.0, 10.0, 12.0]
    );
    // The section is four sixteenths and four eighths long, in the song's steps.
    assert_eq!(played.section_length(&played.sections[0]), 12);
    let out = render_loop(
        version(&played, hits_pool()),
        RATE,
        RenderOptions::default(),
    );
    assert_eq!(out.len(), 12 * STEP * 2);
}

#[test]
fn the_same_phrase_on_an_eighth_track_plays_eighths_and_a_sixteenth_one_replaces_the_tracks() {
    // At `1/8` on a track at `1/8`, it's as the track's own.
    let same = song(
        Speed::Eighth,
        &[phrase(&FOUR, None), phrase(&FOUR, Some(Speed::Eighth))],
        None,
    );
    let eighths: Vec<f64> = (0..8).map(|step| f64::from(step * 2)).collect();
    assert_eq!(hits(&same, 16), eighths);
    assert_eq!(same.section_length(&same.sections[0]), 16);
    // A phrase at `1/16` on it plays sixteenths, whatever the track's.
    let faster = song(
        Speed::Eighth,
        &[phrase(&FOUR, None), phrase(&FOUR, Some(Speed::Sixteenth))],
        None,
    );
    assert_eq!(
        hits(&faster, 12),
        [0.0, 2.0, 4.0, 6.0, 8.0, 9.0, 10.0, 11.0]
    );
    assert_eq!(faster.section_length(&faster.sections[0]), 12);
}

#[test]
fn a_rate_lock_in_the_phrase_goes_over_its_speed_until_the_next_note() {
    // `02` is a sixteenth. The note after ends the lock, and the eighth after it lasts to the
    // next eighth counted from the chain's start, so the phrase stays on its eighths.
    let locked = song(
        Speed::Sixteenth,
        &[
            phrase(&FOUR, None),
            phrase(
                &["C-3 -- speed:02", "C-3 --", "C-3 --", "C-3 --"],
                Some(Speed::Eighth),
            ),
        ],
        Some(16),
    );
    assert_eq!(hits(&locked, 9), [0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 8.0]);
}

#[test]
fn a_rate_lock_lasts_its_note_into_the_next_phrase() {
    // A quarter locked on the first phrase's second row lasts to the next quarter, and on
    // through the next phrase's empty row, as the lock lasts its note, until a note ends it.
    let carried = song(
        Speed::Sixteenth,
        &[
            phrase(&["C-3 --", "C-3 -- speed:08"], None),
            phrase(&["--- --", "C-3 --"], Some(Speed::Eighth)),
        ],
        Some(16),
    );
    assert_eq!(hits(&carried, 9), [0.0, 1.0, 8.0]);
}

#[test]
fn a_held_rate_lasts_its_note_over_the_phrases_speed_and_then_gives_way() {
    // Held with `h`, a sixteenth plays its note's empty rows at sixteenths too, and the next
    // note goes back to the phrase's eighths, as the phrase's speed replaces what the track holds.
    let held = song(
        Speed::Sixteenth,
        &[phrase(
            &["C-3 -- speed:02h", "--- --", "--- --", "C-3 --"],
            Some(Speed::Eighth),
        )],
        Some(16),
    );
    assert_eq!(hits(&held, 5), [0.0, 3.0, 4.0]);
}

#[test]
fn a_phrase_at_a_new_speed_keeps_to_its_grid_from_the_chains_start() {
    // After three sixteenths the first eighth is cut short to the next eighth from where the
    // chain started, as a `RATE` lock's is (decision 82).
    let played = song(
        Speed::Sixteenth,
        &[
            phrase(&["C-3 --"; 3], None),
            phrase(&FOUR, Some(Speed::Eighth)),
        ],
        None,
    );
    assert_eq!(hits(&played, 10), [0.0, 1.0, 2.0, 3.0, 4.0, 6.0, 8.0]);
    assert_eq!(played.section_length(&played.sections[0]), 10);
}

#[test]
fn each_track_is_heard_on_its_phrases_step_and_playing_from_a_row_counts_it() {
    let played = song(
        Speed::Sixteenth,
        &[phrase(&FOUR, None), phrase(&FOUR, Some(Speed::Eighth))],
        None,
    );
    let mut engine = Engine::new(RATE, version(&played, hits_pool()));
    engine.play_from(0);
    let mut out = vec![0.0; (7 * STEP) * 2];
    engine.process(&mut out);
    let heard = engine.track_heard(0);
    assert_eq!(heard.count, 5);
    assert_eq!(heard.ticks, 480);
    assert_eq!(heard.speed, Speed::Eighth);
    // The second phrase's second row is six sixteenths in.
    let mut engine = Engine::new(RATE, version(&played, hits_pool()));
    engine.play_section_at(0, 5, Some(0));
    assert_eq!(engine.position(), 6);
    let mut out = vec![0.0; STEP * 2];
    engine.process(&mut out);
    assert_eq!(engine.track_heard(0).count, 5);
    // Playing from a song's step walks the track's steps at each phrase's speed.
    let mut engine = Engine::new(RATE, version(&played, hits_pool()));
    engine.play_from(8);
    let mut out = vec![0.0; STEP * 2];
    engine.process(&mut out);
    assert_eq!(engine.track_heard(0).count, 6);
}
