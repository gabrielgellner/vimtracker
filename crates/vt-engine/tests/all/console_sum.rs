//! The master's `Sum` on `Console` (#175, decision 522): each track, group, return and the input
//! monitored is encoded by Airwindows' Console9 as it reaches the master, and the sum decoded, so
//! a sound alone is as it was and only overlaps change. Off, the sum is plain and every render
//! is as it was, which the other goldens hold.

use std::f32::consts::TAU;
use std::path::PathBuf;
use std::sync::Arc;

use vt_engine::published::Published;
use vt_engine::render::{RenderOptions, render_frames, render_loop};
use vt_model::project::load_song;
use vt_model::sample::SampleData;
use vt_model::samples::SamplePool;
use vt_model::song::Song;
use vt_model::summing::Summing;

use crate::support;

const RATE: u32 = 48_000;
const STEP: usize = 6000;

/// A loud tone a little shorter than a step.
fn pool() -> Arc<SamplePool> {
    let mut pool = SamplePool::default();
    let frames = (0..5000)
        .map(|frame| {
            let sample = 0.8 * (frame as f32 * 220.0 / RATE as f32 * TAU).sin();
            [sample, sample * 0.7]
        })
        .collect();
    pool.insert("tone", SampleData { frames });
    Arc::new(pool)
}

/// Tracks playing the tone, each on the steps given, with nothing sent.
fn song(hits: &[&[usize]]) -> Song {
    let mut song = Song::new(hits.len());
    song.limiter = false;
    for (track, steps) in hits.iter().enumerate() {
        song.sample_on(track, "tone");
        song.tracks[track].mods[0].adsr.attack_ms = 0;
        song.tracks[track].mods[0].adsr.release_ms = 0;
        let phrase = Arc::make_mut(song.tracks[track].phrases.get_mut(&0).unwrap());
        for &step in *steps {
            *phrase.step_mut(step).unwrap() = "C-3 -- --- --- ---".parse().unwrap();
        }
    }
    song
}

fn render(song: &Song, summing: Summing) -> Vec<f32> {
    let mut song = song.clone();
    song.summing = summing;
    render_frames(
        Arc::new(Published::new(Arc::new(song), pool())),
        RATE,
        STEP * 4,
    )
}

/// The furthest apart two renders are, as a share of the first's peak.
fn apart(a: &[f32], b: &[f32]) -> f32 {
    let most = a
        .iter()
        .zip(b)
        .fold(0.0_f32, |most, (a, b)| most.max((a - b).abs()));
    most / support::peak(a)
}

#[test]
fn a_new_song_sums_plainly() {
    assert_eq!(Song::new(1).summing, Summing::Plain);
}

/// One track alone comes out as it does summed plainly, to the last bit or two.
#[test]
fn a_track_alone_is_as_it_was() {
    let song = song(&[&[0, 2]]);
    let (plain, console) = (
        render(&song, Summing::Plain),
        render(&song, Summing::Console),
    );
    assert!(support::peak(&plain) > 0.5);
    assert!(apart(&plain, &console) < 1e-6);
}

/// Tracks apart in time don't meet, so they're as they were too; together they sum louder where
/// their peaks meet than a plain sum.
#[test]
fn tracks_change_only_where_they_meet() {
    let apart_in_time = song(&[&[0], &[2]]);
    let plain = render(&apart_in_time, Summing::Plain);
    assert!(apart(&plain, &render(&apart_in_time, Summing::Console)) < 1e-6);
    let together = song(&[&[0], &[0]]);
    let plain = render(&together, Summing::Plain);
    let console = render(&together, Summing::Console);
    assert!(apart(&plain, &console) > 0.05);
    assert!(support::peak(&console) > support::peak(&plain));
}

/// A group sums its tracks plainly and is encoded as one sound at the master, so a group alone is
/// as it was, however many of its tracks play together.
#[test]
fn a_group_sums_its_own_tracks_plainly() {
    let mut grouped = song(&[&[0], &[0]]);
    grouped.tracks[0].group = Some(1);
    grouped.tracks[1].group = Some(1);
    let plain = render(&grouped, Summing::Plain);
    assert!(support::peak(&plain) > 1.0);
    assert!(apart(&plain, &render(&grouped, Summing::Console)) < 1e-6);
}

/// A return is a sound reaching the master as a track is, so a track and what it sends meet:
/// here return A's delay brings the first hit back over the second.
#[test]
fn a_return_meets_the_track_that_sends_to_it() {
    let mut sent = song(&[&[0, 3]]);
    sent.tracks[0].send_a = 0xFF;
    let plain = render(&sent, Summing::Plain);
    assert!(apart(&plain, &render(&sent, Summing::Console)) > 0.01);
}

fn songs_folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/manual/src/tutorials/songs")
}

/// A tutorial song from its folder, summed as given.
fn tutorial(name: &str, summing: Summing) -> Vec<f32> {
    let mut song = load_song(&songs_folder().join(name)).unwrap();
    song.summing = summing;
    let version = Arc::new(Published::new(Arc::new(song), Arc::default()));
    render_loop(version, RATE, RenderOptions::default())
}

/// Songs of several tracks and the returns, summed through Console, which are held as they
/// sound.
#[test]
fn golden_tutorial_songs_summed_through_console() {
    for name in ["kit-line", "cells"] {
        let out = tutorial(name, Summing::Console);
        support::golden(&format!("console-{name}"), &out);
        let plain = tutorial(name, Summing::Plain);
        assert_eq!(out.len(), plain.len());
        assert!(out != plain, "{name} sums the same either way");
    }
}

/// How far each tutorial song moves summed through Console, printed, and with `VT_CONSOLE_DUMP`
/// set to a folder, both renders written there as raw `f32` stereo for listening.
#[test]
#[ignore = "a report, run by hand"]
fn report() {
    let dump = std::env::var_os("VT_CONSOLE_DUMP").map(PathBuf::from);
    let mut names: Vec<String> = std::fs::read_dir(songs_folder())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    for name in names {
        let song = load_song(&songs_folder().join(&name)).unwrap();
        if !song.bank.is_empty() {
            continue;
        }
        let plain = tutorial(&name, Summing::Plain);
        let console = tutorial(&name, Summing::Console);
        let difference: Vec<f32> = plain.iter().zip(&console).map(|(a, b)| b - a).collect();
        let db = |x: f32| 20.0 * x.log10();
        println!(
            "{name:20} peak {:6.2} dB -> {:6.2} dB, rms {:6.2} -> {:6.2}, difference rms {:6.2} dB ({:5.1} dB under)",
            db(support::peak(&plain)),
            db(support::peak(&console)),
            db(support::rms(&plain)),
            db(support::rms(&console)),
            db(support::rms(&difference)),
            db(support::rms(&plain)) - db(support::rms(&difference)),
        );
        if let Some(dump) = &dump {
            for (which, out) in [("plain", &plain), ("console", &console)] {
                let bytes: Vec<u8> = out.iter().flat_map(|s| s.to_le_bytes()).collect();
                std::fs::write(dump.join(format!("{name}-{which}.f32")), bytes).unwrap();
            }
        }
    }
}

/// The listening set's renders (decision 522): with `VT_CONSOLE_LISTEN` set to a folder, each song
/// named in `VT_CONSOLE_SONGS` (comma separated) played for 10 s, summed plainly and through
/// Console, as written and pushed, every track's, group's and return's `Level` 6 dB higher, as raw
/// `f32` stereo.
#[test]
#[ignore = "renders for listening, run by hand"]
fn listening() {
    let Some(folder) = std::env::var_os("VT_CONSOLE_LISTEN").map(PathBuf::from) else {
        return;
    };
    let names = std::env::var("VT_CONSOLE_SONGS").unwrap_or_default();
    for name in names.split(',').filter(|name| !name.is_empty()) {
        for pushed in [false, true] {
            let mut song = load_song(&songs_folder().join(name)).unwrap();
            // Off, so a pushed mix isn't clipped: the set turns both down together instead.
            song.limiter = false;
            if pushed {
                let master = song.fixed_track(vt_model::song::TrackKind::Master);
                for (at, track) in song.tracks.iter_mut().enumerate() {
                    if Some(at) != master {
                        track.level = track
                            .level
                            .saturating_add(24)
                            .min(vt_model::constants::MAX_LEVEL);
                    }
                }
            }
            for summing in Summing::ALL {
                let mut song = song.clone();
                song.summing = summing;
                let version = Arc::new(Published::new(Arc::new(song), Arc::default()));
                let out = render_frames(version, RATE, RATE as usize * 10);
                let bytes: Vec<u8> = out.iter().flat_map(|s| s.to_le_bytes()).collect();
                let which = format!(
                    "{name}-{}-{}.f32",
                    if pushed { "pushed" } else { "written" },
                    summing.name().to_lowercase()
                );
                std::fs::write(folder.join(which), bytes).unwrap();
            }
        }
    }
}
