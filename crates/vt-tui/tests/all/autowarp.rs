//! Auto-warp (#290): a loop joining the bank that doesn't say how long it is gets a length in
//! steps and a warp guessed from its sounds, as an undo step of its own after the file, while
//! `auto_warp` is on; `:warp auto` does it on asking; an entry already in the bank never changes
//! by itself.

use std::path::Path;

use vt_model::bank::{BankEntry, Warp};
use vt_tui::app::App;

use crate::common::*;

/// Two seconds of mono: sixteen decaying hits, a bar at 120 BPM, or a held tone.
fn write(path: &Path, hits: bool) {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 48_000,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(path, spec).unwrap();
    for at in 0..96_000_u32 {
        let t = f64::from(at) / 48_000.0;
        let tone = (t * 2.0 * std::f64::consts::PI * 220.0).sin();
        let value = if hits {
            let since = f64::from(at % 6_000) / 48_000.0;
            let noise = (f64::from(at).sin() * 43_758.545).fract();
            0.8 * (-since * 40.0).exp() * (0.5 * tone + 0.5 * noise)
        } else {
            0.4 * tone
        };
        writer.write_sample((value * 32_000.0) as i16).unwrap();
    }
    writer.finalize().unwrap();
}

fn entry_of(app: &App) -> BankEntry {
    let number = app.song().tracks[app.services.cursor.track].sample();
    app.song().bank.get(number).unwrap().clone()
}

#[test]
fn a_loop_joining_the_bank_is_auto_warped_and_u_leaves_it_out() {
    let dir = folder().join("Drum Loops");
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("break.wav");
    write(&file, true);
    let (mut app, _rt) = app();
    app.services.settings.auto_warp = true;
    command(&mut app, &format!("sample {}", file.display()));
    assert_eq!(
        app.services.status,
        "Track 01 plays 01 break, loaded into the bank with 1 bar at 120 BPM and Beats, by \
         auto-warp: u leaves them out"
    );
    let entry = entry_of(&app);
    assert_eq!(entry.edit.hints.length_steps(), Some(16));
    assert_eq!(entry.edit.play.warp, Warp::Beats);
    press(&mut app, "u");
    let entry = entry_of(&app);
    assert_eq!(
        entry.edit.hints.length_steps(),
        None,
        "the file stays, as it was"
    );
    assert_eq!(entry.edit.play.warp, Warp::Repitch);
    std::fs::remove_dir_all(dir.parent().unwrap()).unwrap();
}

#[test]
fn a_held_loop_named_with_its_tempo_warps_spectrally_and_a_one_shot_is_left_alone() {
    let dir = folder();
    std::fs::create_dir_all(&dir).unwrap();
    let pad = dir.join("Pad 60 bpm.wav");
    write(&pad, false);
    let (mut app, _rt) = app();
    app.services.settings.auto_warp = true;
    command(&mut app, &format!("sample {}", pad.display()));
    let entry = entry_of(&app);
    assert_eq!(
        entry.edit.hints.length_steps(),
        Some(8),
        "two beats at 60: {}",
        app.services.status
    );
    assert_eq!(entry.edit.play.warp, Warp::Spectral);
    // A file nothing says is a loop joins as it is.
    press(&mut app, "W");
    let tone = dir.join("tone.wav");
    write(&tone, true);
    command(&mut app, &format!("sample {}", tone.display()));
    assert!(
        !app.services.status.contains("auto-warped"),
        "{}",
        app.services.status
    );
    assert_eq!(entry_of(&app).edit.play.warp, Warp::Repitch);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn warp_auto_guesses_for_an_entry_already_in_the_bank_on_asking_only() {
    let dir = folder();
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("hits.wav");
    write(&file, true);
    let (mut app, _rt) = app();
    command(&mut app, &format!("sample {}", file.display()));
    assert_eq!(entry_of(&app).edit.play.warp, Warp::Repitch);
    command(&mut app, "warp auto");
    assert_eq!(
        app.services.status,
        "01 hits auto-warped as 1 bar at 120 BPM and Beats: u to undo"
    );
    assert_eq!(entry_of(&app).edit.hints.length_steps(), Some(16));
    command(&mut app, "warp auto");
    assert!(
        app.services.status.contains("already says how long it is"),
        "{}",
        app.services.status
    );
    press(&mut app, "u");
    assert_eq!(entry_of(&app).edit.hints.length_steps(), None);
    assert_eq!(entry_of(&app).edit.play.warp, Warp::Repitch);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A WAV's bytes with an ACID chunk after its audio: so many beats of quarters at a tempo.
fn with_acid(bytes: &[u8], beats: u32, tempo: f32) -> Vec<u8> {
    let mut body = 0x04_u32.to_le_bytes().to_vec();
    body.extend_from_slice(&[60, 0, 0, 0x80]);
    body.extend_from_slice(&0_f32.to_le_bytes());
    body.extend_from_slice(&beats.to_le_bytes());
    body.extend_from_slice(&4_u16.to_le_bytes());
    body.extend_from_slice(&4_u16.to_le_bytes());
    body.extend_from_slice(&tempo.to_le_bytes());
    let mut file = bytes.to_vec();
    file.extend_from_slice(b"acid");
    file.extend_from_slice(&(body.len() as u32).to_le_bytes());
    file.extend_from_slice(&body);
    let size = (file.len() - 8) as u32;
    file[4..8].copy_from_slice(&size.to_le_bytes());
    file
}

#[test]
fn an_acid_chunk_seeds_the_length_and_tempo_and_auto_warp_adds_the_warp() {
    let dir = folder();
    std::fs::create_dir_all(&dir).unwrap();
    let plain = dir.join("plain.wav");
    write(&plain, true);
    let acid = with_acid(&std::fs::read(&plain).unwrap(), 4, 120.0);
    let file = dir.join("groove.wav");
    std::fs::write(&file, &acid).unwrap();
    let (mut app, _rt) = app();
    command(&mut app, &format!("sample {}", file.display()));
    assert_eq!(
        app.services.status,
        "Track 01 plays 01 groove, loaded into the bank with 1 bar and 120 BPM, from its ACID \
         chunk: u leaves them out"
    );
    let entry = entry_of(&app);
    assert_eq!(entry.edit.hints.length_steps(), Some(16));
    assert_eq!(entry.edit.hints.millibpm, Some(120_000));
    assert_eq!(entry.edit.play.warp, Warp::Repitch, "auto-warp is off");
    // With auto-warp on, the length is the chunk's, and the warp comes from the sounds.
    press(&mut app, "W");
    app.services.settings.auto_warp = true;
    let other = dir.join("other.wav");
    std::fs::write(&other, with_acid(&acid, 4, 120.0)).unwrap();
    command(&mut app, &format!("sample {}", other.display()));
    assert_eq!(
        app.services.status,
        "Track 02 plays 02 other, loaded into the bank with 1 bar and 120 BPM, from its ACID \
         chunk, and Beats by auto-warp: u leaves them out"
    );
    assert_eq!(entry_of(&app).edit.play.warp, Warp::Beats);
    std::fs::remove_dir_all(&dir).unwrap();
}
