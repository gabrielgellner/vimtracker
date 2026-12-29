//! The tutorials' songs, the generators chapter's, the glides and slides chapter's and the sample
//! editor chapter's (built in [`tutorial_breaks`](crate::tutorial_breaks)), in
//! `docs/manual/src/tutorials/songs`: each is built here through the model, as its chapter builds
//! it by keys, and kept on disk as a project folder the manual links to and the program opens. A test checks each file is what its builder makes, so a
//! change to the song format can't leave them stale, and another plays every one. Each is
//! read-only, so a `:w` in the program can't change the repository's copy by accident (decision
//! 313): `:w` and a folder saves a copy to carry on in.
//!
//! The patches that come with the program (decision 318) are made here too, each from one of
//! the songs' tracks with the macros a module's panel would have, and kept in
//! `crates/vt-model/factory/patches`, which the program reads them from as it's built. A test
//! checks each file is what its builder makes, as the songs are.
//!
//! After a change to the format or to a builder, `just tutorial-songs` writes them again.

use std::path::PathBuf;
use std::sync::Arc;

use vt_engine::published::Published;
use vt_engine::render::{RenderOptions, render_loop};
use vt_model::accumulator::{Accumulation, AtLimit};
use vt_model::action::{Action, edit};
use vt_model::arpeggio::{ArpMode, ArpRate, Arpeggio};
use vt_model::bloom::{Bloom, Path};
use vt_model::generator::Span;
use vt_model::lfo::Shape as Wave;
use vt_model::macros::{GEN_ZERO, GenColumn, MacroMap, MacroTarget, Zone};
use vt_model::modulation::ModKind;
use vt_model::order::{Cartesian, Order, Snake};
use vt_model::preset::{FACTORY_PATCHES, PatchGen, PatchPreset};
use vt_model::project::{load_song, save_song};
use vt_model::samples::SamplePool;
use vt_model::scale::{Scale, ScaleKind};
use vt_model::selection::StepRange;
use vt_model::settings::{SettingId, glide_value};
use vt_model::shape::{
    Acid, Bar, CellStart, Cells, Divisions, DrumPart, Edge, FillKind, Follow, GenParam, Grids,
    Loops, MoveList, Mutations, Own, Random, Ring, Role, Shape, ShapeColumn, Source, Tonnetz,
    TonnetzMove, TonnetzVoice, Walk, WaveRate, Where, World, divisions_seed, on_track, track_seed,
};
use vt_model::song::{GlideMode, Lane, Machine, Phrase, Song, SynthVoice, Track, VoiceMode};
use vt_model::speed::Speed;
use vt_model::step::{FxCommand, Note, Step};
use vt_model::steps::StepsMode;

use crate::support;

const RATE: u32 = 48_000;

/// Where the songs are kept, a folder each.
fn songs_folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/manual/src/tutorials/songs")
}

/// Every song, by its folder's name, in the chapter's order, each read-only.
fn songs() -> Vec<(&'static str, Song)> {
    let songs = vec![
        ("turing-machine", turing_machine()),
        ("turing-two-ways", turing_two_ways()),
        ("deja-vu", deja_vu()),
        ("euclid", euclid()),
        ("fugue", fugue()),
        ("kria", kria()),
        ("metropolix", metropolix()),
        ("eloquencer", eloquencer()),
        ("live-generators", live_generators()),
        ("acid-lines", acid_lines()),
        ("walks", walks()),
        ("grids", grids()),
        ("random-rhythm", random_rhythm()),
        ("noise-ring", noise_ring()),
        ("marbles", marbles()),
        ("marbles-t", marbles_t()),
        ("world-rhythms", world_rhythms()),
        ("variations", variations()),
        ("rene", rene()),
        ("bloom", bloom()),
        ("clock-multiplier", clock_multiplier()),
        ("cells", cells()),
        ("tonnetz", tonnetz()),
        ("glide-speeds", glide_speeds()),
        ("slide-into", slide_into()),
        ("slide-run", slide_run()),
        ("legato-slides", legato_slides()),
        ("glide-always", glide_always()),
        ("glide-one-row", glide_one_row()),
        ("acid-slide", acid_slide()),
        ("mini-lines", mini_lines()),
        ("kit-line", kit_line()),
    ];
    songs
        .into_iter()
        .chain(crate::tutorial_breaks::songs())
        .map(|(name, song)| {
            let song = Song {
                saved_read_only: true,
                ..song
            };
            (name, song)
        })
        .collect()
}

// Building blocks.

/// A song of so many tracks, at a tempo and in a scale.
fn song(name: &str, bpm: u32, root: u8, kind: ScaleKind, tracks: usize) -> Song {
    let mut song = Song::new(tracks);
    song.name = name.to_owned();
    song.millibpm = bpm * 1000;
    song.saved_scale = Scale {
        on: true,
        root,
        kind,
    };
    song
}

/// Give a track a name, a synth voice and its phrase `00`, from rows in the steps' text.
fn voice(song: &mut Song, track: usize, name: &str, voice: SynthVoice, rows: &[&str]) {
    let track = &mut song.tracks[track];
    track.name = name.to_owned();
    track.machine = Machine::Plaits(voice);
    let steps: Vec<Step> = rows.iter().map(|row| row.parse().unwrap()).collect();
    track.phrases.insert(0, Arc::new(Phrase::from_steps(steps)));
}

/// Set one of a track's settings by the key its file saves it under, such as `acid.cutoff`.
fn set(song: &mut Song, track: usize, key: &str, value: u8) {
    let id = SettingId::from_key(key).unwrap_or_else(|| panic!("no setting {key}"));
    song.tracks[track].set_setting(id, value);
}

/// A rest, and a note at the velocity notes are typed with.
const REST: &str = "--- -- --- --- ---";

/// Rows of one note where `pattern` has an `x`, and rests elsewhere.
fn hits(pattern: &str, note: &str) -> Vec<String> {
    pattern
        .chars()
        .map(|c| match c {
            'x' => format!("{note} 64 --- --- ---"),
            'X' => format!("{note} 7F --- --- ---"),
            _ => REST.to_owned(),
        })
        .collect()
}

fn texts(rows: &[String]) -> Vec<&str> {
    rows.iter().map(String::as_str).collect()
}

/// A quiet ADSR on the note's volume, for a pluck that dies away to `sustain` percent.
fn pluck(song: &mut Song, track: usize, decay_ms: u16, sustain: u8, release_ms: u16) {
    let adsr = &mut song.tracks[track].mods[0].adsr;
    adsr.decay_ms = decay_ms;
    adsr.sustain = sustain;
    adsr.release_ms = release_ms;
}

/// Make a mod slot a `Steps` slot going to `Pitch`, in the scale or not, as the Mod page does,
/// with these values.
#[allow(clippy::too_many_arguments)]
fn steps_on_pitch(
    song: &mut Song,
    track: usize,
    slot: usize,
    mode: StepsMode,
    in_scale: bool,
    depth: i16,
    values: &[i16],
    mutate: u8,
) {
    let slot = &mut song.tracks[track].mods[slot];
    slot.kind = ModKind::Steps;
    slot.destination = Some(SettingId::PITCH);
    slot.in_scale = in_scale;
    slot.depth = depth;
    slot.steps.mode = mode;
    slot.steps.length = values.len() as u8;
    slot.steps.values[..values.len()].copy_from_slice(values);
    slot.steps.mutate = mutate;
}

/// Put one of track 1's settings, by its key, on a macro with a name, between two ends in the
/// setting's own values, as `M`, `gm` and `:macro` do, with the macro turned to `value`.
fn knob(song: &mut Song, at: usize, name: &str, key: &str, ends: (u16, u16), value: u16) {
    let id = SettingId::from_key(key).unwrap_or_else(|| panic!("no setting {key}"));
    let held = &mut song.tracks[0].macros[at];
    held.name = Some(name.to_owned());
    held.value = value;
    held.maps.push(MacroMap {
        target: MacroTarget::Setting(id),
        min: ends.0,
        max: ends.1,
        curve: 0,
        s: 0,
        zone: Default::default(),
        member: None,
    });
}

/// Run an edit on the song, as a key in the program would.
fn apply(song: Song, action: &Action) -> Song {
    let next = edit(&Arc::new(song), action).expect("the edit applies");
    Arc::unwrap_or_clone(next)
}

/// The shape panel as it opens, with these ends and rows chosen.
fn shape(kind: FillKind, from: u8, to: u8, place: Where) -> Shape {
    Shape {
        from,
        to,
        kind,
        place,
        seed: 1,
        ..Shape::default()
    }
}

/// Keep a shape live on phrase `00`'s rows, from the first to `rows`, as `L` does in the panel.
fn generate(song: Song, track: usize, column: ShapeColumn, rows: usize, shape: Shape) -> Song {
    apply(
        song,
        &Action::Generate {
            track,
            phrase: 0,
            column,
            span: Span::rows(StepRange::between(0, rows - 1)),
            shape,
            list: Box::default(),
            rhythm: Box::default(),
        },
    )
}

/// The Note column of a track with no notes, writing at the velocity notes are typed with.
fn empty_notes(song: &Song) -> ShapeColumn {
    ShapeColumn::Note {
        scale: song.saved_scale,
        writes: Some(0x64),
    }
}

/// A note's number, from its name.
fn note(name: &str) -> u8 {
    match format!("{name} -- --- --- ---")
        .parse::<Step>()
        .unwrap()
        .note
    {
        Note::On(number) => number,
        _ => panic!("no note {name}"),
    }
}

/// A kick on every beat, quietly enough to sit under a line.
fn four_on_the_floor(song: &mut Song, track: usize) {
    voice(
        song,
        track,
        "BD",
        SynthVoice::Kick,
        &texts(&hits("x...x...x...x...", "C-1")),
    );
    set(song, track, "kick.decay", 0x70);
    song.tracks[track].level = 0xF0;
}

/// A closed hat on the off-beats.
fn off_beat_hats(song: &mut Song, track: usize) {
    voice(
        song,
        track,
        "HH",
        SynthVoice::Hat,
        &texts(&hits("..x...x...x...x.", "C-4")),
    );
    set(song, track, "hat.decay", 0x30);
    song.tracks[track].level = 0xC8;
}

// The songs.

/// A Turing Machine: a written rhythm, and a Steps slot choosing each note's pitch in the scale,
/// its `Mutate` the big knob.
fn turing_machine() -> Song {
    let mut song = song("turing-machine", 118, 0, ScaleKind::Minor, 3);
    song.seed = 0x7A;
    let mut rows = hits("x.xx.x.xx.xx.xx.", "C-2");
    rows[0] = "C-2 7F --- --- ---".to_owned();
    rows[7] = "C-2 64 HLD1 --- --- ---".to_owned();
    rows[8] = "C-2 7F --- --- ---".to_owned();
    voice(&mut song, 0, "TM", SynthVoice::Acid, &texts(&rows));
    set(&mut song, 0, "acid.cutoff", 0x58);
    set(&mut song, 0, "acid.resonance", 0xB0);
    set(&mut song, 0, "acid.envmod", 0xA0);
    set(&mut song, 0, "acid.decay", 0x60);
    song.tracks[0].level = 0xC4;
    song.tracks[0].send_a = 0xA0;
    // The loop it drifted to when it was kept: root, root, a third, root, the sixth below, the
    // sixth above, root, the fifth, each moving the note by up to an octave.
    steps_on_pitch(
        &mut song,
        0,
        3,
        StepsMode::Note,
        true,
        0x0C,
        &[0x00, 0x00, 0x40, 0x00, -0x55, 0xAA, 0x00, 0x95],
        20,
    );
    // Its knobs, as the hardware's: `Change` its big knob, from locked to every step new;
    // `Length` its switch, from 2 steps to 16; and `Range` its scale knob, how far the line goes,
    // from none to two octaves either way. Each is turned to where the slot is, so the macros
    // play the loop as it was kept.
    let knobs = [
        ("Change", "mod4.mutate", (0x0000, 0x6400), 0x3300),
        ("Length", "mod4.length", (0x0100, 0x0F00), 0x6D00),
        ("Range", "mod4.depth", (0x8000, 0x8C00), 0x7F00),
    ];
    for (at, (name, key, ends, value)) in knobs.into_iter().enumerate() {
        knob(&mut song, at, name, key, ends, value);
    }
    four_on_the_floor(&mut song, 1);
    off_beat_hats(&mut song, 2);
    song
}

/// The Turing Machine twice, for the chapter on a mod against a generator: track 1 is
/// `turing-machine`'s own, a written rhythm of one note and a Steps slot moving each note's pitch;
/// track 2 has an empty phrase and a `Random` kept live on its Note column, drawn again a little
/// each pass. Each has `Change` on its first macro, on its own `Mutate`. Track 2 starts muted, so
/// one is heard at a time.
fn turing_two_ways() -> Song {
    let mut song = song("turing-two-ways", 118, 0, ScaleKind::Minor, 4);
    song.seed = 0x7A;
    let mut rows = hits("x.xx.x.xx.xx.xx.", "C-2");
    rows[0] = "C-2 7F --- --- ---".to_owned();
    rows[8] = "C-2 7F --- --- ---".to_owned();
    voice(&mut song, 0, "MOD", SynthVoice::Acid, &texts(&rows));
    voice(&mut song, 1, "GEN", SynthVoice::Acid, &[REST; 16]);
    for track in 0..2 {
        set(&mut song, track, "acid.cutoff", 0x58);
        set(&mut song, track, "acid.resonance", 0xB0);
        set(&mut song, track, "acid.envmod", 0xA0);
        set(&mut song, track, "acid.decay", 0x60);
        song.tracks[track].level = 0xC4;
        song.tracks[track].send_a = 0xA0;
    }
    // The mod: eight steps, one a note, each moving the note by up to an octave in the scale.
    steps_on_pitch(
        &mut song,
        0,
        3,
        StepsMode::Note,
        true,
        0x0C,
        &[0x00, 0x00, 0x40, 0x00, -0x55, 0xAA, 0x00, 0x95],
        20,
    );
    knob(
        &mut song,
        0,
        "Change",
        "mod4.mutate",
        (0x0000, 0x6400),
        0x3300,
    );
    four_on_the_floor(&mut song, 2);
    off_beat_hats(&mut song, 3);
    // The generator: notes within the same two octaves, on ten rows of the bar, a new variation
    // each pass drawing a fifth of them again.
    let mut line = shape(
        FillKind::Random,
        note("C-1"),
        note("C-3"),
        Where::Euclid {
            hits: 10,
            rotate: 0,
        },
    );
    line.seed = 5;
    line.vary = 1;
    line.mutate = 20;
    let notes = empty_notes(&song);
    let mut song = generate(song, 1, notes, 16, line);
    gen_knob(
        &mut song.tracks[1],
        0,
        "Change",
        (GenColumn::Note, GenParam::Mutate),
        (0, 100),
        20,
    );
    song.tracks[1].saved_mute = true;
    song
}

/// Marbles' Déjà vu: a locked loop of eight notes played in a random order, with a little
/// `Mutate` bringing in new ones, and chance on the hats for its random gates.
fn deja_vu() -> Song {
    let mut song = song("deja-vu", 100, 2, ScaleKind::Dorian, 3);
    song.seed = 0xD7;
    // A pulse of `D-3`s, accented every other step, whose pitches are the Steps slot's loop.
    voice(
        &mut song,
        0,
        "X1",
        SynthVoice::String,
        &[
            "D-3 64 --- --- ---",
            "D-3 50 --- --- ---",
            "D-3 64 --- --- ---",
            "D-3 50 --- --- ---",
            "D-3 64 --- --- ---",
            "D-3 50 --- --- ---",
            "D-3 64 --- --- ---",
            "D-3 50 --- --- ---",
        ],
    );
    set(&mut song, 0, "string.decay", 0xB0);
    set(&mut song, 0, "string.bright", 0x50);
    song.tracks[0].level = 0xC8;
    song.tracks[0].send_a = 0xB0;
    song.tracks[0].send_b = 0xB8;
    // The loop: D F A C D A G C up from `D-3`, at a depth of `0C`, so `FF` is an octave.
    steps_on_pitch(
        &mut song,
        0,
        3,
        StepsMode::Note,
        true,
        0x0C,
        &[0, 0x40, 0x95, 0xD5, 0xFF, 0x95, 0x6A, 0xD5],
        0,
    );
    // The knob: `Mutate` from all new to none on its left half, `Jump` from none to every step on
    // its right, turned to three quarters, so the written loop plays out of order half the time.
    deja_vu_knob(&mut song.tracks[0], 0xC000);
    // A drone under it, its filter wandering, as Marbles' Y does.
    voice(
        &mut song,
        1,
        "Y1",
        SynthVoice::VirtualAnalog,
        &["D-1 50 SGL8 --- --- ---", "A-1 40 SGL8 --- --- ---"],
    );
    let drone = &mut song.tracks[1];
    drone.cutoff = 0x60;
    drone.resonance = 0x40;
    drone.level = 0xD0;
    drone.mods[3].destination = Some(SettingId::CUT);
    drone.mods[3].depth = 0x30;
    drone.mods[3].lfo.shape = Wave::Smooth;
    drone.mods[3].lfo.rate = vt_model::lfo::Rate::Note(7680);
    // Marbles' T: a hat on every step, each with its own chance of playing, from the shape panel.
    voice(
        &mut song,
        2,
        "T1",
        SynthVoice::Hat,
        &texts(&hits(&"x".repeat(16), "C-4")),
    );
    let chances = shape(FillKind::Random, 0x50, 0xF0, Where::AllRows);
    let mut song = apply(
        song,
        &Action::Shape {
            track: 2,
            phrase: 0,
            range: StepRange::between(0, 15),
            column: ShapeColumn::Fx {
                slot: 0,
                command: FxCommand::Cha,
            },
            shape: chances,
            list: Box::default(),
            rhythm: Box::default(),
        },
    );
    set(&mut song, 2, "hat.decay", 0x28);
    song.tracks[2].send_a = 0x90;
    song.tracks[2].level = 0xC0;
    song
}

/// Euclidean rhythms: each drum's hits spread as evenly as they go, kept live so `Rotate` can turn
/// them, with the hats on triplets for a real polyrhythm, and a bass made the same way.
fn euclid() -> Song {
    let mut song = song("euclid", 124, 0, ScaleKind::Minor, 4);
    song.seed = 0xE5;
    let blank = vec![REST; 16];
    voice(&mut song, 0, "BD", SynthVoice::Kick, &blank);
    voice(&mut song, 1, "SD", SynthVoice::Snare, &blank);
    voice(&mut song, 2, "HH", SynthVoice::Hat, &blank[..12]);
    voice(&mut song, 3, "BS", SynthVoice::Acid, &blank);
    let notes = empty_notes(&song);
    let on = |name: &str, hits: u16, rotate: u16| {
        shape(
            FillKind::Ramp,
            note(name),
            note(name),
            Where::Euclid { hits, rotate },
        )
    };
    let mut song = generate(song, 0, notes, 16, on("C-1", 5, 0));
    song = generate(song, 1, notes, 16, on("G-2", 2, 4));
    song = generate(song, 2, notes, 12, on("C-4", 7, 0));
    let mut octaves = shape(
        FillKind::Alternate,
        note("C-2"),
        note("C-3"),
        Where::Euclid { hits: 7, rotate: 2 },
    );
    octaves.run = 1;
    song = generate(song, 3, notes, 16, octaves);
    set(&mut song, 0, "kick.decay", 0x90);
    song.tracks[0].level = 0xF0;
    set(&mut song, 1, "snare.decay", 0x60);
    song.tracks[1].level = 0xCC;
    song.tracks[1].send_b = 0x98;
    song.tracks[2].speed = Speed::EighthTriplet;
    set(&mut song, 2, "hat.decay", 0x38);
    song.tracks[2].level = 0xCC;
    set(&mut song, 3, "acid.cutoff", 0x50);
    set(&mut song, 3, "acid.resonance", 0x90);
    set(&mut song, 3, "acid.envmod", 0x90);
    song.tracks[3].level = 0xD4;
    song
}

/// The fugue's theme, on its first track.
const FUGUE_THEME: [&str; 8] = [
    "A-3 64 --- --- ---",
    "E-4 50 --- --- ---",
    "D-4 64 --- --- ---",
    "C-4 50 --- --- ---",
    "B-3 64 --- --- ---",
    "C-4 50 --- --- ---",
    "G#3 64 --- --- ---",
    "B-3 50 --- --- ---",
];

/// Fugue Machine: one theme on the first track, in eighths, and three tracks following it live
/// with `Follow`, each at its own speed and turned its own way: a fifth up at double time,
/// inverted and an octave down at a quarter of the speed, the canon's slow voice, and backwards
/// and two rows late in triplets. An edit to the theme reaches all three.
fn fugue() -> Song {
    let mut song = song("fugue", 92, 9, ScaleKind::HarmonicMinor, 4);
    song.seed = 0xF0;
    voice(&mut song, 0, "V1", SynthVoice::Fm, &FUGUE_THEME);
    song.tracks[0].speed = Speed::Eighth;
    let theme = Source::default();
    let voices = [
        (
            "V2",
            SynthVoice::String,
            Speed::Sixteenth,
            Follow {
                transpose: 4,
                ..Follow::default()
            },
        ),
        (
            "V3",
            SynthVoice::VirtualAnalog,
            Speed::Half,
            Follow {
                invert: true,
                transpose: -7,
                ..Follow::default()
            },
        ),
        (
            "V4",
            SynthVoice::Modal,
            Speed::EighthTriplet,
            Follow {
                reverse: true,
                rotate: 2,
                ..Follow::default()
            },
        ),
    ];
    for (track, (name, sound, speed, follow)) in voices.into_iter().enumerate() {
        let track = track + 1;
        voice(&mut song, track, name, sound, &[REST; 8]);
        song.tracks[track].speed = speed;
        let mut answer = shape(FillKind::Follow, 0, 0, Where::AllRows);
        answer.follow = Follow {
            source: theme,
            ..follow
        };
        let notes = empty_notes(&song);
        song = generate(song, track, notes, 8, answer);
    }
    // The fastest voice runs up and down what it follows, as one of Fugue Machine's playheads can.
    let mut phrase = (*song.tracks[1].phrases[&0]).clone();
    phrase.set_order(Order::UpDown);
    song.tracks[1].phrases.insert(0, Arc::new(phrase));
    set(&mut song, 0, "fm.ratio", 0x80);
    set(&mut song, 0, "fm.index", 0x40);
    pluck(&mut song, 0, 400, 40, 200);
    song.tracks[0].level = 0xC8;
    song.tracks[0].send_b = 0xA0;
    set(&mut song, 1, "string.decay", 0x90);
    song.tracks[1].level = 0xC0;
    song.tracks[1].send_a = 0xA0;
    song.tracks[1].pan = 0x60;
    song.tracks[2].cutoff = 0x70;
    pluck(&mut song, 2, 900, 60, 300);
    song.tracks[2].level = 0xD8;
    set(&mut song, 3, "modal.decay", 0x90);
    song.tracks[3].level = 0xD8;
    song.tracks[3].send_b = 0xB0;
    song.tracks[3].pan = 0xA0;
    song
}

/// Kria's length loop, a lane of 4 on FX 1, a row a step: short, long, a stab, nearly legato.
const KRIA_LENGTHS: [&str; 4] = ["20", "C0", "08", "E6"];

/// Kria's ratchet loop, a lane of 3 on FX 2 at `/3`: two hits, one, three.
const KRIA_RATCHETS: [&str; 3] = ["03", "", "02"];

/// Kria's probability loop, a lane of 7 on FX 3 at `/2`, at Kria's own chances: 50%, 100%
/// twice, 25%, 100% twice, 50%.
const KRIA_CHANCES: [&str; 7] = ["80", "", "", "40", "", "", "80"];

/// A lane from the phrase's first row, each of its rows lasting `division` steps.
fn slow_lane(length: usize, division: usize) -> Lane {
    Lane {
        division,
        ..Lane::new(0, length)
    }
}

/// Kria: each part of a note, its trigger, pitch, octave, length, ratchet and probability, a loop
/// of its own length, some at a division of their own, drifting against the others; and a second
/// line from one `Acid` fill whose five parts loop on lengths of their own (decision 331).
fn kria() -> Song {
    let mut song = song("kria", 120, 4, ScaleKind::MinorPentatonic, 4);
    song.seed = 0x4B;
    // The trigger loop, 16 steps, its notes all the scale's root, and three loops on the FX
    // columns' lanes beside it.
    let lead: Vec<String> = hits("x.x.xx.x.xx.x.xx", "E-3")
        .iter()
        .enumerate()
        .map(|(row, written)| {
            let cell = |loop_values: &[&str], command: &str| match loop_values.get(row) {
                Some(value) if !value.is_empty() => format!("{command}:{value}"),
                _ => "---".to_owned(),
            };
            format!(
                "{} {} {} {}",
                &written[..6],
                cell(&KRIA_LENGTHS, "gate"),
                cell(&KRIA_RATCHETS, "ret"),
                cell(&KRIA_CHANCES, "cha"),
            )
        })
        .collect();
    voice(&mut song, 0, "KR", SynthVoice::VirtualAnalog, &texts(&lead));
    let mut phrase = (*song.tracks[0].phrases[&0]).clone();
    phrase.set_lane(0, Some(Lane::new(0, KRIA_LENGTHS.len())));
    phrase.set_lane(1, Some(slow_lane(KRIA_RATCHETS.len(), 3)));
    phrase.set_lane(2, Some(slow_lane(KRIA_CHANCES.len(), 2)));
    song.tracks[0].phrases.insert(0, Arc::new(phrase));
    pluck(&mut song, 0, 300, 50, 80);
    song.tracks[0].cutoff = 0x90;
    song.tracks[0].resonance = 0x50;
    song.tracks[0].level = 0xD0;
    song.tracks[0].send_a = 0xA4;
    // The pitch loop, 5 steps, and the octave loop, 3, both running on sixteenths.
    steps_on_pitch(
        &mut song,
        0,
        3,
        StepsMode::Free,
        true,
        0xFF,
        &[0x00, 0x03, 0x07, 0x05, 0x0A],
        0,
    );
    steps_on_pitch(
        &mut song,
        0,
        4,
        StepsMode::Free,
        false,
        0xFF,
        &[0x00, 0x00, 0x0C],
        0,
    );
    // A second track, one `Acid` fill on a phrase of 16: a trigger loop of 12, a note loop of 7,
    // an octave loop of 5, an accent loop of 3 and a slide loop of 4, coming round every 420 rows.
    voice(&mut song, 1, "BS", SynthVoice::Acid, &[REST; 16]);
    let mut line = shape(FillKind::Acid, note("E-2"), note("E-3"), Where::Beats(60));
    line.seed = 3;
    line.acid = Acid {
        octave: 30,
        accent: 40,
        slide: 30,
        loops: Loops {
            trigs: 12,
            notes: 7,
            octaves: 5,
            accents: 3,
            slides: 4,
        },
        ..Acid::default()
    };
    let notes = empty_notes(&song);
    let mut song = generate(song, 1, notes, 16, line);
    set(&mut song, 1, "acid.cutoff", 0x48);
    set(&mut song, 1, "acid.resonance", 0xA0);
    song.tracks[1].level = 0xD0;
    four_on_the_floor(&mut song, 2);
    // Hats in threes against the fours.
    voice(
        &mut song,
        3,
        "HH",
        SynthVoice::Hat,
        &[
            "C-4 60 --- --- ---",
            "C-4 20 --- --- ---",
            "C-4 38 --- --- ---",
        ],
    );
    set(&mut song, 3, "hat.decay", 0x30);
    song.tracks[3].level = 0xC4;
    song
}

/// The Metropolix: eight stages with their own pulses and gates, an accumulator moving two of
/// them, a pendulum order, and a second track arpeggiating at half the clock.
fn metropolix() -> Song {
    let mut song = song("metropolix", 126, 9, ScaleKind::Minor, 4);
    song.seed = 0x3E;
    voice(
        &mut song,
        0,
        "MX",
        SynthVoice::Acid,
        &[
            "A-1 7F SGL2 --- --- ---",
            "A-1 50 MLT2 --- --- ---",
            "C-2 64 HLD2 --- --- ---",
            "E-2 64 SGL1 acu:01 --- ---",
            "--- -- RST2 --- --- ---",
            "G-1 64 SGL2 --- --- ---",
            "A-1 7F MLT3 --- --- ---",
            "D-2 64 SGL2 acu:FF --- ---",
        ],
    );
    let mut phrase = (*song.tracks[0].phrases[&0]).clone();
    phrase.set_order(Order::UpDown);
    song.tracks[0].phrases.insert(0, Arc::new(phrase));
    song.tracks[0].accumulation = Accumulation {
        up: 4,
        down: 4,
        at_limit: AtLimit::Bounce,
        ..Accumulation::default()
    };
    set(&mut song, 0, "acid.cutoff", 0x50);
    set(&mut song, 0, "acid.resonance", 0xC0);
    set(&mut song, 0, "acid.envmod", 0xB0);
    set(&mut song, 0, "acid.decay", 0x50);
    song.tracks[0].level = 0xC0;
    song.tracks[0].send_a = 0x98;
    // Chords as arpeggios, a stage each half bar on a track at half the clock.
    voice(
        &mut song,
        1,
        "AR",
        SynthVoice::VirtualAnalog,
        &[
            "A-3 50 SGL4 arp:24 --- ---",
            "F-3 50 SGL4 arp:24 --- ---",
            "C-4 50 SGL4 arp:24 --- ---",
            "G-3 50 SGL4 arp:24 --- ---",
        ],
    );
    let arp = &mut song.tracks[1];
    arp.speed = Speed::Eighth;
    arp.arpeggio = Arpeggio {
        rate: ArpRate::ThirtySecond,
        mode: ArpMode::UpDown,
        octaves: 2,
        retrig: true,
    };
    arp.cutoff = 0x88;
    arp.level = 0xE0;
    arp.send_a = 0xB0;
    arp.send_b = 0x98;
    pluck(&mut song, 1, 120, 20, 60);
    four_on_the_floor(&mut song, 2);
    voice(
        &mut song,
        3,
        "HH",
        SynthVoice::Hat,
        &[
            REST,
            REST,
            "C-4 50 --- --- ---",
            REST,
            REST,
            REST,
            "C-4 50 --- --- ---",
            REST,
            REST,
            REST,
            "C-4 50 --- --- ---",
            REST,
            REST,
            REST,
            "C-4 50 MLT2 --- --- ---",
            REST,
        ],
    );
    set(&mut song, 3, "hat.decay", 0x30);
    song.tracks[3].level = 0xC8;
    song
}

/// Winter Modular's Eloquencer: a written line whose rows each have a chance of moving their note
/// and of a longer or shorter gate, and hats with a chance of ratcheting and a velocity that
/// wanders, all with `RND` (decision 323), the hats' on a lane of their own.
fn eloquencer() -> Song {
    let mut song = song("eloquencer", 116, 2, ScaleKind::Minor, 3);
    song.seed = 0xE1;
    let root = "D-3 64 rnd:31 gate:60 rnd:A4";
    voice(
        &mut song,
        0,
        "EQ",
        SynthVoice::VirtualAnalog,
        &[
            root,
            REST,
            "A-3 50 rnd:62 --- ---",
            "F-3 50 --- --- ---",
            root,
            "C-4 50 rnd:A2 --- ---",
            REST,
            "A-3 50 rnd:62 --- ---",
            root,
            REST,
            "E-3 50 rnd:83 --- ---",
            "F-3 50 --- --- ---",
            "G-3 64 rnd:62 gate:40 rnd:A6",
            "A-3 50 rnd:A2 --- ---",
            REST,
            "C-4 50 rnd:F3 --- ---",
        ],
    );
    let line = &mut song.tracks[0];
    line.cutoff = 0x90;
    line.level = 0xD0;
    line.send_a = 0xA0;
    line.send_b = 0x90;
    pluck(&mut song, 0, 260, 45, 80);
    // A hat on each off-beat and one before each beat, and their chances on a lane of 3 on FX 1
    // and 2, so they go round the hats: one row of three a chance of ratcheting, two a velocity
    // that wanders.
    let (off_beat, before) = ("C-4 50 --- --- ---", "C-4 40 --- --- ---");
    voice(
        &mut song,
        1,
        "HH",
        SynthVoice::Hat,
        &[
            "--- -- ret:02 rnd:61 ---",
            "--- -- velocitydelta:80 rnd:F3 ---",
            "C-4 50 velocitydelta:80 rnd:F3 ---",
            before,
            REST,
            REST,
            off_beat,
            before,
            REST,
            REST,
            off_beat,
            before,
            REST,
            REST,
            off_beat,
            before,
        ],
    );
    let mut phrase = (*song.tracks[1].phrases[&0]).clone();
    phrase.set_lane(0, Some(Lane::new(0, 3)));
    phrase.set_lane(1, Some(Lane::new(0, 3)));
    song.tracks[1].phrases.insert(0, Arc::new(phrase));
    set(&mut song, 1, "hat.decay", 0x30);
    song.tracks[1].level = 0xC8;
    four_on_the_floor(&mut song, 2);
    song
}

/// Live generators: Euclidean accents on the hats, a bass line written by the shape panel, and a
/// filter wave on a lane of its own, all still tied to their settings.
fn live_generators() -> Song {
    let mut song = song("live-generators", 122, 5, ScaleKind::Minor, 4);
    song.seed = 0x1C;
    four_on_the_floor(&mut song, 0);
    voice(
        &mut song,
        1,
        "HH",
        SynthVoice::Hat,
        &texts(&hits(&"x".repeat(16), "C-4")),
    );
    let hats = &mut song.tracks[1];
    for step in 0..16 {
        let mut phrase = (*hats.phrases[&0]).clone();
        phrase.step_mut(step).unwrap().velocity = Some(0x34);
        hats.phrases.insert(0, Arc::new(phrase));
    }
    set(&mut song, 1, "hat.decay", 0x2C);
    song.tracks[1].level = 0xCC;
    voice(&mut song, 2, "BS", SynthVoice::Acid, &[REST; 16]);
    voice(
        &mut song,
        3,
        "SD",
        SynthVoice::Snare,
        &texts(&hits("....x.......x...", "G-2")),
    );
    song.tracks[3].level = 0xC8;
    song.tracks[3].send_b = 0x98;
    let accents = shape(
        FillKind::Ramp,
        0x7F,
        0x7F,
        Where::Euclid { hits: 5, rotate: 0 },
    );
    let mut song = generate(song, 1, ShapeColumn::Velocity, 16, accents);
    let mut line = shape(
        FillKind::Random,
        note("F-1"),
        note("F-2"),
        Where::Euclid { hits: 9, rotate: 0 },
    );
    line.seed = 3;
    let notes = empty_notes(&song);
    song = generate(song, 2, notes, 16, line);
    // A wave on Acid's cutoff, on a lane of 12 rows at `/4`, a row every four steps: one slow
    // sweep over three bars.
    song = apply(
        song,
        &Action::SetLane {
            track: 2,
            phrase: 0,
            slot: 0,
            lane: Some(Lane {
                division: 4,
                ..Lane::new(0, 12)
            }),
        },
    );
    let cutoff = FxCommand::Set(SettingId::from_key("acid.cutoff").unwrap());
    let mut wave = shape(FillKind::Wave, 0x30, 0xA0, Where::AllRows);
    wave.rate = WaveRate::Cycles(1);
    song = apply(
        song,
        &Action::Generate {
            track: 2,
            phrase: 0,
            column: ShapeColumn::Fx {
                slot: 0,
                command: cutoff,
            },
            span: Span::Lane,
            shape: wave,
            list: Box::default(),
            rhythm: Box::default(),
        },
    );
    set(&mut song, 2, "acid.resonance", 0xB0);
    set(&mut song, 2, "acid.envmod", 0x70);
    song.tracks[2].level = 0xC8;
    song.tracks[2].send_a = 0xA0;
    song
}

/// An acid line from the shape panel's `Acid` fill: notes, accents and slides rolled together on
/// an empty Note column, and kept live so `gl` and `r` can roll another.
fn acid_lines() -> Song {
    let mut song = song("acid-lines", 126, 0, ScaleKind::Minor, 4);
    song.seed = 0xAC;
    voice(&mut song, 0, "TB", SynthVoice::Acid, &[REST; 16]);
    let mut riff = shape(FillKind::Acid, note("C-2"), note("C-3"), Where::Beats(50));
    riff.seed = 5;
    let notes = empty_notes(&song);
    let mut song = generate(song, 0, notes, 16, riff);
    set(&mut song, 0, "acid.cutoff", 0x50);
    set(&mut song, 0, "acid.resonance", 0xC0);
    set(&mut song, 0, "acid.envmod", 0xA0);
    set(&mut song, 0, "acid.decay", 0x58);
    song.tracks[0].level = 0xC4;
    song.tracks[0].send_a = 0xA0;
    four_on_the_floor(&mut song, 1);
    off_beat_hats(&mut song, 2);
    voice(
        &mut song,
        3,
        "SD",
        SynthVoice::Snare,
        &texts(&hits("....x.......x...", "G-2")),
    );
    song.tracks[3].level = 0xC8;
    song.tracks[3].send_b = 0x98;
    song
}

/// Wandering lines from the shape panel's `Walk` and `1/f` fills, each kept live: a `1/f` tune,
/// a bass that walks a degree at a time, and hats whose velocity walks.
fn walks() -> Song {
    let mut song = song("walks", 96, 9, ScaleKind::Minor, 4);
    song.seed = 0x1F;
    voice(&mut song, 0, "LD", SynthVoice::String, &[REST; 32]);
    set(&mut song, 0, "string.decay", 0xA0);
    set(&mut song, 0, "string.bright", 0x60);
    song.tracks[0].level = 0xC0;
    song.tracks[0].send_a = 0x90;
    song.tracks[0].send_b = 0xA8;
    voice(&mut song, 1, "BS", SynthVoice::VirtualAnalog, &[REST; 16]);
    song.tracks[1].cutoff = 0x58;
    song.tracks[1].resonance = 0x30;
    song.tracks[1].level = 0xC8;
    voice(
        &mut song,
        2,
        "HH",
        SynthVoice::Hat,
        &texts(&hits(&"x".repeat(16), "C-4")),
    );
    set(&mut song, 2, "hat.decay", 0x2C);
    song.tracks[2].level = 0xCC;
    four_on_the_floor(&mut song, 3);
    // The tune: `1/f` on every other row of two bars, between A-2 and A-4.
    let mut tune = shape(FillKind::Pink, note("A-2"), note("A-4"), Where::Every(2));
    tune.seed = 4;
    let notes = empty_notes(&song);
    let mut song = generate(song, 0, notes, 32, tune);
    // The bass: a walk of a degree at most a note, on a Euclidean 7 of 16.
    let mut bass = shape(
        FillKind::Walk,
        note("A-1"),
        note("A-2"),
        Where::Euclid { hits: 7, rotate: 0 },
    );
    bass.walk = Walk {
        step: 1,
        edge: Edge::Reflect,
    };
    bass.seed = 2;
    let notes = empty_notes(&song);
    song = generate(song, 1, notes, 16, bass);
    // The hats' velocity, a step of up to `10` a hat between `30` and `70`.
    let mut hats = shape(FillKind::Walk, 0x30, 0x70, Where::Notes);
    hats.walk = Walk {
        step: 0x10,
        edge: Edge::Reflect,
    };
    hats.seed = 6;
    song = generate(song, 2, ShapeColumn::Velocity, 16, hats);
    song
}

/// A beat from Grids' map, after Mutable Instruments' Grids: `S` across a kick's, a snare's and a
/// hat's tracks, each with one note typed on its first row for its pitch, kept live, each track
/// its own part of the same place on the map, with chaos so its two bars differ; and an `Acid`
/// bass.
fn grids() -> Song {
    let mut song = song("grids", 118, 9, ScaleKind::Minor, 4);
    song.seed = 0x6D;
    let first = |note: &str| {
        let mut rows = vec![format!("{note} 64 --- --- ---")];
        rows.extend((1..32).map(|_| REST.to_owned()));
        rows
    };
    voice(&mut song, 0, "BD", SynthVoice::Kick, &texts(&first("C-1")));
    set(&mut song, 0, "kick.decay", 0x70);
    song.tracks[0].level = 0xF0;
    voice(&mut song, 1, "SD", SynthVoice::Snare, &texts(&first("G-2")));
    song.tracks[1].level = 0xC8;
    song.tracks[1].send_b = 0x90;
    voice(&mut song, 2, "HH", SynthVoice::Hat, &texts(&first("C-4")));
    set(&mut song, 2, "hat.decay", 0x30);
    song.tracks[2].level = 0xC0;
    voice(
        &mut song,
        3,
        "BS",
        SynthVoice::Acid,
        &texts(&hits("x..x..x...x.x...", "A-1")),
    );
    set(&mut song, 3, "acid.cutoff", 0x48);
    set(&mut song, 3, "acid.resonance", 0x90);
    song.tracks[3].level = 0xB8;
    // The beat: X 40, Y 40, the hats busier than the others, and chaos so the bars differ.
    let mut beat = shape(FillKind::Grids, note("C-3"), note("C-4"), Where::AllRows);
    beat.grids = Grids {
        x: 0x40,
        y: 0x40,
        density: [0x80, 0x80, 0xA0],
        chaos: 0xC0,
        part: None,
        ..Grids::default()
    };
    let column = ShapeColumn::Note {
        scale: song.saved_scale,
        writes: None,
    };
    let parts = [DrumPart::Kick, DrumPart::Snare, DrumPart::Hats];
    for (track, part) in parts.into_iter().enumerate() {
        let shape = Shape {
            seed: track_seed(beat.seed, track),
            grids: Grids {
                part: Some(part),
                ..beat.grids
            },
            ..beat
        };
        song = generate(song, track, column, 32, shape);
    }
    song
}

/// After Vermona's randomRHYTHM: three drums at `1/32`, each a live `Divisions` over a bar, the
/// kick channel `A`, a woodblock channel `B` heavy with triplets, and the hats `A+B`, the strikes
/// of both, all from one seed; under a snare on the backbeat and a bass, written.
fn random_rhythm() -> Song {
    let mut song = song("random-rhythm", 108, 9, ScaleKind::Minor, 5);
    song.seed = 0x60;
    let first = |note: &str| {
        let mut rows = vec![format!("{note} 64 --- --- ---")];
        rows.extend((1..32).map(|_| REST.to_owned()));
        rows
    };
    voice(&mut song, 0, "BD", SynthVoice::Kick, &texts(&first("C-1")));
    set(&mut song, 0, "kick.decay", 0x68);
    song.tracks[0].level = 0xF0;
    voice(&mut song, 1, "WB", SynthVoice::Modal, &texts(&first("E-4")));
    song.tracks[1].level = 0xA8;
    song.tracks[1].send_b = 0x70;
    voice(&mut song, 2, "HH", SynthVoice::Hat, &texts(&first("C-4")));
    set(&mut song, 2, "hat.decay", 0x28);
    song.tracks[2].level = 0xB0;
    for track in song.tracks.iter_mut().take(3) {
        track.speed = Speed::ThirtySecond;
    }
    voice(
        &mut song,
        3,
        "SD",
        SynthVoice::Snare,
        &texts(&hits("....x.......x...", "G-2")),
    );
    song.tracks[3].level = 0xC0;
    song.tracks[3].send_b = 0x90;
    let bass = [
        "A-1 64 --- --- ---",
        REST,
        REST,
        "A-1 50 --- --- ---",
        REST,
        REST,
        "C-2 64 --- --- ---",
        REST,
        REST,
        REST,
        "A-1 64 --- --- ---",
        REST,
        "G-1 64 --- --- ---",
        REST,
        "E-1 50 --- --- ---",
        REST,
    ];
    voice(&mut song, 4, "BS", SynthVoice::VirtualAnalog, &bass);
    song.tracks[4].cutoff = 0x48;
    song.tracks[4].resonance = 0x40;
    song.tracks[4].level = 0xC8;
    // The panel's sliders: channel A on the beats, with a few eighths and sixteenths; channel B
    // on the triplets, with a few eighths; each three tracks take A, B and A+B, and one seed.
    let mut dice = shape(
        FillKind::Divisions,
        note("C-3"),
        note("C-4"),
        Where::AllRows,
    );
    dice.seed = 13;
    dice.divisions = Divisions {
        chances: [[90, 20, 10, 0, 10, 0], [0, 25, 0, 35, 40, 10]],
        channel: None,
        bar: Bar::FourFine,
        ticks: None,
    };
    let column = ShapeColumn::Note {
        scale: song.saved_scale,
        writes: None,
    };
    for track in 0..3 {
        let shape = Shape {
            seed: divisions_seed(dice.seed, track),
            divisions: dice.divisions.for_track(track),
            ..dice
        };
        song = generate(song, track, column, 32, shape);
    }
    song
}

/// After the Wiard Noise Ring, Malekko's Richter Noise Ring in Eurorack: a bell whose rhythm and
/// pitch come from one shift register, a live `Ring` with a little `Change`, so it drifts from
/// pass to pass; and a bass from a second, locked, its loop of five bits coming in a row earlier
/// each bar of sixteen; under a kick and hats.
fn noise_ring() -> Song {
    let mut song = song("noise-ring", 112, 2, ScaleKind::Dorian, 4);
    song.seed = 0x66;
    voice(&mut song, 0, "NR", SynthVoice::Modal, &[REST; 16]);
    song.tracks[0].level = 0xB8;
    song.tracks[0].send_a = 0x80;
    song.tracks[0].send_b = 0xA0;
    voice(&mut song, 1, "BS", SynthVoice::VirtualAnalog, &[REST; 16]);
    song.tracks[1].cutoff = 0x50;
    song.tracks[1].resonance = 0x38;
    song.tracks[1].level = 0xC0;
    four_on_the_floor(&mut song, 2);
    off_beat_hats(&mut song, 3);
    // The bell: eight bits going round, a little over half of them 1s, one in seven replaced as
    // it comes round, over two octaves of D dorian.
    let mut bell = shape(FillKind::Ring, note("D-3"), note("D-5"), Where::AllRows);
    bell.ring = Ring {
        change: 15,
        chance: 55,
        length: 8,
        ..Ring::default()
    };
    bell.seed = 12;
    let notes = empty_notes(&song);
    let mut song = generate(song, 0, notes, 16, bell);
    // The bass: locked, a loop of five bits over an octave, so it comes in a row earlier each
    // bar and back to where it started every five.
    let mut bass = shape(FillKind::Ring, note("D-1"), note("D-2"), Where::AllRows);
    bass.ring = Ring {
        change: 0,
        chance: 60,
        length: 5,
        ..Ring::default()
    };
    bass.seed = 13;
    let notes = empty_notes(&song);
    song = generate(song, 1, notes, 16, bass);
    song
}

/// Shaped random values, after Mutable Instruments' Marbles' X section, each a live `Random`: a
/// tune its `Steps` keeps to a chord's four notes, its `Spread` a bell round the middle of two
/// octaves; a bass at its range's two ends alone, an octave apart, the low one more often; and
/// hats whose velocities gather toward the top.
fn marbles() -> Song {
    let mut song = song("marbles", 112, 2, ScaleKind::Dorian, 4);
    song.seed = 0x3B;
    voice(&mut song, 0, "X1", SynthVoice::String, &[REST; 32]);
    set(&mut song, 0, "string.decay", 0x90);
    set(&mut song, 0, "string.bright", 0x58);
    song.tracks[0].level = 0xC0;
    song.tracks[0].send_a = 0xA0;
    song.tracks[0].send_b = 0xA0;
    voice(&mut song, 1, "X2", SynthVoice::VirtualAnalog, &[REST; 16]);
    song.tracks[1].cutoff = 0x50;
    song.tracks[1].resonance = 0x38;
    song.tracks[1].level = 0xC8;
    voice(
        &mut song,
        2,
        "HH",
        SynthVoice::Hat,
        &texts(&hits(&"x".repeat(16), "C-4")),
    );
    set(&mut song, 2, "hat.decay", 0x2C);
    song.tracks[2].level = 0xC8;
    four_on_the_floor(&mut song, 3);
    // The tune: D, A, F and C, the four most important degrees of D dorian, a Dm7, on every other
    // row of two bars, gathered round the middle of D-3 to D-5.
    let mut tune = shape(FillKind::Random, note("D-3"), note("D-5"), Where::Every(2));
    tune.random = Random {
        spread: 40,
        steps: 4,
        ..Random::default()
    };
    tune.seed = 3;
    let notes = empty_notes(&song);
    let mut song = generate(song, 0, notes, 32, tune);
    // The bass: the two ends alone, D-1 seven notes in ten and D-2 the rest, on a Euclidean 7 of
    // 16.
    let mut bass = shape(
        FillKind::Random,
        note("D-1"),
        note("D-2"),
        Where::Euclid { hits: 7, rotate: 0 },
    );
    bass.random = Random {
        spread: 100,
        bias: -40,
        ..Random::default()
    };
    bass.seed = 2;
    let notes = empty_notes(&song);
    song = generate(song, 1, notes, 16, bass);
    // The hats' velocity, a bell leaning toward the top of `30` to `7F`.
    let mut hats = shape(FillKind::Random, 0x30, 0x7F, Where::Notes);
    hats.random = Random {
        spread: 25,
        bias: 50,
        ..Random::default()
    };
    hats.seed = 6;
    song = generate(song, 2, ShapeColumn::Velocity, 16, hats);
    song
}

/// Marbles' rhythms, after Mutable Instruments' Marbles' T section (decision 321), each the
/// `Where` of a live generator writing notes of its own: a hat and a modal percussion line
/// trading sixteenths on one `Complementary` coin, a kick on a `Markov` eight-row loop, a bass
/// whose `3 states` hold some notes into the next, and a string's notes in `Clusters`.
fn marbles_t() -> Song {
    let mut song = song("marbles-t", 120, 9, ScaleKind::Minor, 5);
    song.seed = 0x7B;
    let blank = vec![REST; 16];
    voice(&mut song, 0, "HH", SynthVoice::Hat, &blank);
    set(&mut song, 0, "hat.decay", 0x2C);
    song.tracks[0].level = 0xB8;
    voice(&mut song, 1, "PC", SynthVoice::Modal, &blank);
    song.tracks[1].level = 0xC0;
    song.tracks[1].send_b = 0x70;
    voice(&mut song, 2, "BD", SynthVoice::Kick, &blank);
    set(&mut song, 2, "kick.decay", 0x70);
    song.tracks[2].level = 0xF0;
    voice(&mut song, 3, "BS", SynthVoice::VirtualAnalog, &blank);
    song.tracks[3].cutoff = 0x48;
    song.tracks[3].resonance = 0x30;
    song.tracks[3].level = 0xC8;
    voice(&mut song, 4, "ST", SynthVoice::String, &blank);
    set(&mut song, 4, "string.decay", 0x80);
    song.tracks[4].level = 0xB0;
    song.tracks[4].send_a = 0x90;
    song.tracks[4].send_b = 0x90;
    let notes = empty_notes(&song);
    // The hat and the percussion: one coin a row, the hat taking 65 rows in a hundred, `S` across
    // both, then the percussion's fill made a `Random` between A-3 and A-4.
    let coin = Where::Complementary {
        share: 65,
        second: false,
    };
    let mut hats = shape(FillKind::Ramp, note("C-4"), note("C-4"), coin);
    hats.seed = 4;
    let mut song = generate(song, 0, notes, 16, on_track(&hats, 0));
    let mut tuned = on_track(&hats, 1);
    tuned.kind = FillKind::Random;
    (tuned.from, tuned.to) = (note("A-3"), note("A-4"));
    song = generate(song, 1, notes, 16, tuned);
    // The kick: Markov at 90%, an eight-row loop that changes now and then.
    let mut kick = shape(FillKind::Ramp, note("C-1"), note("C-1"), Where::Markov(90));
    kick.seed = 4;
    song = generate(song, 2, notes, 16, kick);
    // The bass: three states at 80%, mostly ties, between A-1 and A-2.
    let mut bass = shape(
        FillKind::Random,
        note("A-1"),
        note("A-2"),
        Where::States(80),
    );
    bass.seed = 2;
    song = generate(song, 3, notes, 16, bass);
    // The string: clusters on a third of the rows, a `Random` between A-3 and A-5.
    let mut string = shape(
        FillKind::Random,
        note("A-3"),
        note("A-5"),
        Where::Clusters(35),
    );
    string.seed = 0;
    song = generate(song, 4, notes, 16, string);
    song
}

/// Named rhythms, after Noise Engineering's Zularic Repetitor (decision 327), each a live
/// generator's `Where` writing notes of its own: the son clave's three parts across three tracks,
/// the clave, the bass's tumbao and the conga's open tones, the conga a child; and the 12/8 bembé
/// bell and its four beats on two tracks at `1/8T`, twelve rows a bar, the bell a child that
/// varies each pass.
fn world_rhythms() -> Song {
    let mut song = song("world-rhythms", 100, 9, ScaleKind::Minor, 5);
    song.seed = 0x5A;
    let sixteen = vec![REST; 16];
    let twelve = vec![REST; 12];
    voice(&mut song, 0, "CL", SynthVoice::Modal, &sixteen);
    set(&mut song, 0, "modal.decay", 0x30);
    song.tracks[0].level = 0xA8;
    song.tracks[0].send_b = 0x60;
    voice(&mut song, 1, "BS", SynthVoice::VirtualAnalog, &sixteen);
    song.tracks[1].cutoff = 0x40;
    song.tracks[1].resonance = 0x28;
    song.tracks[1].level = 0xD0;
    voice(&mut song, 2, "CG", SynthVoice::Modal, &sixteen);
    song.tracks[2].level = 0xC0;
    song.tracks[2].send_b = 0x50;
    voice(&mut song, 3, "BL", SynthVoice::Hat, &twelve);
    set(&mut song, 3, "hat.decay", 0x30);
    song.tracks[3].level = 0x98;
    voice(&mut song, 4, "BD", SynthVoice::Kick, &twelve);
    set(&mut song, 4, "kick.decay", 0x60);
    song.tracks[4].level = 0xD8;
    for track in song.tracks.iter_mut().skip(3) {
        track.speed = Speed::EighthTriplet;
    }
    let notes = empty_notes(&song);
    // The son: `S` across the first three tracks, each the next part, then each fill its own.
    let son = Where::Rhythm {
        rhythm: World::SonClave,
        part: Role::Bell,
        child: 100,
    };
    let mut trio = shape(FillKind::Ramp, note("E-5"), note("E-5"), son);
    trio.seed = 4;
    song = generate(song, 0, notes, 16, on_track(&trio, 0));
    let mut bass = on_track(&trio, 1);
    bass.kind = FillKind::Alternate;
    (bass.from, bass.to) = (note("A-1"), note("E-2"));
    song = generate(song, 1, notes, 16, bass);
    let mut conga = on_track(&trio, 2);
    conga.kind = FillKind::Alternate;
    (conga.from, conga.to) = (note("E-3"), note("A-3"));
    if let Where::Rhythm { child, .. } = &mut conga.place {
        *child = 80;
    }
    song = generate(song, 2, notes, 16, conga);
    // The bembé at `1/8T`: its bell a child at 75%, a new one each pass, and its four beats.
    let bembe = Where::Rhythm {
        rhythm: World::Bembe,
        part: Role::Bell,
        child: 75,
    };
    let mut pair = shape(FillKind::Ramp, note("C-4"), note("C-4"), bembe);
    pair.seed = 3;
    pair.vary = 1;
    song = generate(song, 3, notes, 12, on_track(&pair, 0));
    let mut beats = on_track(&pair, 1);
    (beats.from, beats.to) = (note("C-1"), note("C-1"));
    beats.vary = 0;
    if let Where::Rhythm { child, .. } = &mut beats.place {
        *child = 100;
    }
    song = generate(song, 4, notes, 12, beats);
    song
}

/// An `Acid` line written by hand, and a live `Variation` of it at order 2, a new one every four
/// passes: something like the line, learned from its own notes, accents and slides alone.
fn variations() -> Song {
    let mut song = song("variations", 124, 0, ScaleKind::Minor, 4);
    song.seed = 0x5A;
    let line = [
        "C-2 7F --- --- ---",
        "C-2 50 --- --- ---",
        "C-3 50 HLD1 --- --- ---",
        "C-2 50 --- --- ---",
        REST,
        "D#2 50 --- --- ---",
        "C-2 7F --- --- ---",
        "G-2 50 HLD1 --- --- ---",
        "A#1 50 --- --- ---",
        REST,
        "C-2 50 --- --- ---",
        "C-3 7F --- --- ---",
        REST,
        "G-2 50 HLD1 --- --- ---",
        "D#2 50 --- --- ---",
        "C-2 50 --- --- ---",
    ];
    voice(&mut song, 0, "TB", SynthVoice::Acid, &line);
    set(&mut song, 0, "acid.cutoff", 0x58);
    set(&mut song, 0, "acid.resonance", 0xB0);
    set(&mut song, 0, "acid.envmod", 0x90);
    set(&mut song, 0, "acid.decay", 0x60);
    song.tracks[0].level = 0xC4;
    song.tracks[0].send_a = 0x90;
    let mut variation = shape(FillKind::Variation, 0, 0, Where::AllRows);
    variation.seed = 3;
    variation.vary = 4;
    let column = ShapeColumn::Note {
        scale: song.saved_scale,
        writes: None,
    };
    let mut song = generate(song, 0, column, 16, variation);
    four_on_the_floor(&mut song, 1);
    off_beat_hats(&mut song, 2);
    voice(
        &mut song,
        3,
        "SD",
        SynthVoice::Snare,
        &texts(&hits("....x.......x...", "G-2")),
    );
    song.tracks[3].level = 0xC8;
    song.tracks[3].send_b = 0x98;
    song
}

/// René: sixteen notes read as a 4×4 grid, a line a chord, walked by the Cartesian order's two
/// counters at different rates; a bass of two lines, an octave apart, wound through by a snake
/// down its columns; and a beat.
fn rene() -> Song {
    let mut song = song("rene", 112, 2, ScaleKind::Minor, 4);
    song.seed = 0x5E;
    // A line of the grid each: Dm7, Bbmaj7, Fmaj7 and C7, so X moves through a chord and Y moves
    // to the next.
    voice(
        &mut song,
        0,
        "RN",
        SynthVoice::VirtualAnalog,
        &[
            "D-3 7F --- --- ---",
            "F-3 50 --- --- ---",
            "A-3 64 --- --- ---",
            "C-4 50 --- --- ---",
            "A#2 7F --- --- ---",
            "D-3 50 --- --- ---",
            "F-3 64 --- --- ---",
            "A-3 50 --- --- ---",
            "F-3 7F --- --- ---",
            "A-3 50 --- --- ---",
            "C-4 64 --- --- ---",
            "E-4 50 --- --- ---",
            "C-3 7F --- --- ---",
            "E-3 50 --- --- ---",
            "G-3 64 --- --- ---",
            "A#3 50 --- --- ---",
        ],
    );
    let mut phrase = (*song.tracks[0].phrases[&0]).clone();
    phrase.set_order(Order::Cartesian(Cartesian::new(1, 3)));
    song.tracks[0].phrases.insert(0, Arc::new(phrase));
    let lead = &mut song.tracks[0];
    lead.cutoff = 0x90;
    lead.level = 0xD0;
    lead.send_a = 0xB0;
    lead.send_b = 0x90;
    pluck(&mut song, 0, 140, 20, 80);
    // Two lines of four, the second an octave up, read down the columns: root and octave.
    voice(
        &mut song,
        1,
        "BS",
        SynthVoice::Acid,
        &[
            "D-1 7F --- --- ---",
            "D-1 64 --- --- ---",
            "A#0 64 --- --- ---",
            "C-1 64 --- --- ---",
            "D-2 64 --- --- ---",
            "F-1 64 --- --- ---",
            "A#1 7F --- --- ---",
            "C-2 64 --- --- ---",
        ],
    );
    let mut phrase = (*song.tracks[1].phrases[&0]).clone();
    phrase.set_order(Order::Snake(Snake::Columns));
    song.tracks[1].phrases.insert(0, Arc::new(phrase));
    set(&mut song, 1, "acid.cutoff", 0x48);
    set(&mut song, 1, "acid.resonance", 0xA0);
    set(&mut song, 1, "acid.envmod", 0x90);
    song.tracks[1].level = 0xB8;
    four_on_the_floor(&mut song, 2);
    off_beat_hats(&mut song, 3);
    song
}

/// Bloom's trunk, a bar in D dorian.
const BLOOM_TRUNK: [&str; 16] = [
    "D-3 7F --- --- ---",
    REST,
    "A-3 50 --- --- ---",
    "F-3 64 --- --- ---",
    REST,
    "C-4 50 --- --- ---",
    "A-3 64 --- --- ---",
    REST,
    "G-3 7F --- --- ---",
    REST,
    "E-3 50 --- --- ---",
    "F-3 64 --- --- ---",
    REST,
    "D-3 50 --- --- ---",
    "C-3 64 --- --- ---",
    REST,
];

/// Qu-Bit's Bloom: a trunk of a bar on the first track and four branches grown from it with
/// `:bloom 4 2 trunk`, each a new phrase following the one before it live, with two changes; the
/// chain plays the trunk before each branch, eight bars that stray and come home. A bass, a kick
/// and hats under it.
fn bloom() -> Song {
    let mut song = song("bloom", 116, 2, ScaleKind::Dorian, 4);
    song.seed = 0xB1;
    voice(&mut song, 0, "BL", SynthVoice::VirtualAnalog, &BLOOM_TRUNK);
    let scale = song.saved_scale;
    let mut song = apply(
        song,
        &Action::Bloom {
            track: 0,
            chain: 0,
            slot: 0,
            scale,
            bloom: Bloom {
                branches: 4,
                mutation: 2,
                mutate: Mutations::default(),
                path: Path::Trunk,
                seed: 0xB1,
            },
        },
    );
    let lead = &mut song.tracks[0];
    lead.cutoff = 0x88;
    lead.level = 0xC8;
    lead.send_a = 0xA8;
    lead.send_b = 0x90;
    pluck(&mut song, 0, 220, 25, 120);
    voice(
        &mut song,
        1,
        "BS",
        SynthVoice::Acid,
        &texts(&hits("X..x..x...x..x..", "D-1")),
    );
    set(&mut song, 1, "acid.cutoff", 0x40);
    set(&mut song, 1, "acid.resonance", 0x90);
    set(&mut song, 1, "acid.envmod", 0x70);
    song.tracks[1].level = 0xB4;
    four_on_the_floor(&mut song, 2);
    off_beat_hats(&mut song, 3);
    song
}

/// The 4ms Shuffling Clock Multiplier's Rotate and Skip (decision 328): three tracks in group 1,
/// each its own clock, at `1/16`, `1/8` and `1/8T`, which `Space o` turns round; and a hat on every
/// sixteenth whose live column of `CHA 00` on the rows a `Chance` picks drops a seeded pattern of
/// them, its amount on the hat's `Skip` macro.
fn clock_multiplier() -> Song {
    let mut song = song("clock-multiplier", 118, 9, ScaleKind::Minor, 5);
    song.seed = 0x5C;
    let tracks: [(&str, SynthVoice, Speed, [&str; 8]); 3] = [
        (
            "BL",
            SynthVoice::Modal,
            Speed::Sixteenth,
            [
                "A-4 64 --- --- ---",
                "C-5 50 --- --- ---",
                "E-5 64 --- --- ---",
                REST,
                "G-4 50 --- --- ---",
                "E-5 64 --- --- ---",
                "D-5 50 --- --- ---",
                REST,
            ],
        ),
        (
            "PL",
            SynthVoice::VirtualAnalog,
            Speed::Eighth,
            [
                "A-3 64 --- --- ---",
                "E-3 50 --- --- ---",
                "C-4 64 --- --- ---",
                "G-3 50 --- --- ---",
                "A-3 64 --- --- ---",
                "D-4 50 --- --- ---",
                "E-3 64 --- --- ---",
                "C-4 50 --- --- ---",
            ],
        ),
        (
            "BS",
            SynthVoice::VirtualAnalog,
            Speed::EighthTriplet,
            [
                "A-1 64 --- --- ---",
                REST,
                "A-2 50 --- --- ---",
                "E-1 64 --- --- ---",
                REST,
                "G-1 64 --- --- ---",
                "A-1 50 --- --- ---",
                REST,
            ],
        ),
    ];
    for (track, (name, sound, speed, rows)) in tracks.into_iter().enumerate() {
        voice(&mut song, track, name, sound, &rows);
        song.tracks[track].speed = speed;
        song.tracks[track].group = Some(1);
    }
    set(&mut song, 0, "modal.decay", 0x80);
    song.tracks[0].level = 0xC0;
    song.tracks[0].send_b = 0xA0;
    song.tracks[0].pan = 0xA0;
    song.tracks[1].cutoff = 0x78;
    pluck(&mut song, 1, 260, 20, 120);
    song.tracks[1].level = 0xB8;
    song.tracks[1].send_a = 0x90;
    song.tracks[1].pan = 0x60;
    song.tracks[2].cutoff = 0x48;
    song.tracks[2].resonance = 0x30;
    song.tracks[2].level = 0xC8;
    four_on_the_floor(&mut song, 3);
    voice(
        &mut song,
        4,
        "HH",
        SynthVoice::Hat,
        &texts(&hits("XxxxXxxxXxxxXxxx", "C-4")),
    );
    set(&mut song, 4, "hat.decay", 0x28);
    song.tracks[4].level = 0xB0;
    // The skip: `CHA 00`, never playing, on about a third of the rows of a lane of 7, so the
    // skips go round the bar rather than repeat each bar.
    song = apply(
        song,
        &Action::SetLane {
            track: 4,
            phrase: 0,
            slot: 0,
            lane: Some(Lane::new(0, 7)),
        },
    );
    let mut skip = shape(FillKind::Ramp, 0, 0, Where::Chance(35));
    skip.seed = 0x2B;
    song = apply(
        song,
        &Action::Generate {
            track: 4,
            phrase: 0,
            column: ShapeColumn::Fx {
                slot: 0,
                command: FxCommand::Cha,
            },
            span: Span::Lane,
            shape: skip,
            list: Box::default(),
            rhythm: Box::default(),
        },
    );
    gen_knob(
        &mut song.tracks[4],
        0,
        "Skip",
        (GenColumn::Fx(0), GenParam::Chance),
        (0, 100),
        35,
    );
    song
}

/// The five percussion tracks `cells` plays across, each a cell of one automaton: its name, its
/// voice and its note.
const CELL_TRACKS: [(&str, SynthVoice, &str); 5] = [
    ("HH", SynthVoice::Hat, "C-4"),
    ("RS", SynthVoice::Snare, "C-3"),
    ("WB", SynthVoice::Modal, "E-4"),
    ("SH", SynthVoice::Dust, "C-5"),
    ("LT", SynthVoice::Modal, "A-2"),
];

/// After dan derks' *less concepts*, rhythms from Wolfram's elementary cellular automata (decision
/// 326): a plucked lead whose rows are rule 30's cells, growing from one in the middle a
/// generation each pass; five percussion tracks, each a cell of rule 26 and each row a
/// generation, carrying on from pass to pass; over a written kick and bass.
fn cells() -> Song {
    let mut song = song("cells", 112, 9, ScaleKind::Minor, 8);
    song.seed = 0xCA;
    voice(&mut song, 0, "LD", SynthVoice::String, &[REST; 16]);
    let lead = &mut song.tracks[0];
    lead.level = 0xC0;
    lead.send_a = 0x90;
    lead.send_b = 0x70;
    let mut grows = shape(FillKind::Random, note("A-3"), note("A-5"), Where::AllRows);
    grows.seed = 0x30;
    grows.place = Where::Cells(Cells {
        rule: 30,
        start: CellStart::One,
        ..Cells::default()
    });
    grows.vary = 1;
    let column = empty_notes(&song);
    let mut song = generate(song, 0, column, 16, grows);
    let levels = [0xA8, 0xA0, 0xA0, 0x90, 0xB8];
    for (nth, (name, machine, _)) in CELL_TRACKS.into_iter().enumerate() {
        voice(&mut song, 1 + nth, name, machine, &[REST; 16]);
        song.tracks[1 + nth].level = levels[nth];
    }
    set(&mut song, 1, "hat.decay", 0x28);
    song.tracks[3].send_b = 0x70;
    // The panel across the five: rule 26 from one cell in the middle, each a cell, a note of its
    // own as `gl` gives it on each.
    let across = Cells {
        rule: 26,
        start: CellStart::One,
        ..Cells::default()
    };
    let mut hits = shape(FillKind::Ramp, 0, 0, Where::AllRows);
    hits.seed = 0x1A;
    hits.vary = 1;
    for (nth, (_, _, pitch)) in CELL_TRACKS.into_iter().enumerate() {
        let shape = Shape {
            from: note(pitch),
            to: note(pitch),
            seed: track_seed(hits.seed, nth),
            place: Where::Cells(across.for_track(hits.seed, nth, &[false; 5])),
            ..hits
        };
        song = generate(song, 1 + nth, column, 16, shape);
    }
    four_on_the_floor(&mut song, 6);
    let bass = [
        "A-1 64 --- --- ---",
        REST,
        REST,
        "A-1 50 --- --- ---",
        REST,
        REST,
        "E-1 64 --- --- ---",
        REST,
        "A-1 64 --- --- ---",
        REST,
        REST,
        "C-2 50 --- --- ---",
        REST,
        "G-1 64 --- --- ---",
        REST,
        REST,
    ];
    voice(&mut song, 7, "BS", SynthVoice::VirtualAnalog, &bass);
    song.tracks[7].cutoff = 0x50;
    song.tracks[7].resonance = 0x30;
    song.tracks[7].level = 0xC4;
    song
}

/// The walk `tonnetz` plays, `L R L R R L R L`: from C major by a leading-tone exchange, a
/// relative, and so on up to D major and back down the same way, eight chords that end where they
/// began, in G major.
fn tonnetz_walk() -> Tonnetz {
    use TonnetzMove::{L, R};
    Tonnetz {
        list: MoveList::new(&[L, R, L, R, R, L, R, L]),
        in_scale: true,
        ..Tonnetz::default()
    }
}

/// After Ornament & Crime's Harrington 1200 and Automatonnetz (decision 332): one walk on the
/// Tonnetz, played three ways. A pad on the `Chord` voice, a chord each half note with its root
/// and its chord locked; three plucked strings across, each a voice of the triad, an arpeggio that
/// moves one note at a time; and a bass on the roots; over a kick and hats.
fn tonnetz() -> Song {
    let mut song = song("tonnetz", 92, 7, ScaleKind::Major, 7);
    song.seed = 0x590;
    let walk = Shape {
        tonnetz: tonnetz_walk(),
        seed: 0x59,
        ..shape(FillKind::Tonnetz, note("C-3"), note("C-3"), Where::AllRows)
    };
    // The pad: eight half notes, a chord each.
    voice(&mut song, 0, "CH", SynthVoice::Chord, &[REST; 8]);
    song.tracks[0].speed = Speed::Half;
    song.tracks[0].level = 0xA0;
    song.tracks[0].send_b = 0x70;
    set(&mut song, 0, "chord.wave", 0x30);
    let column = empty_notes(&song);
    let pad = Shape {
        tonnetz: Tonnetz {
            voice: Some(TonnetzVoice::Chord),
            ..walk.tonnetz
        },
        ..walk
    };
    let mut song = generate(song, 0, column, 8, pad);
    // The three strings across, as `S` shapes them: each a voice, from C-4, on a Euclidean eight
    // of 64 sixteenths, the middle two and the top four rows later, so each chord goes up.
    let across = Shape {
        from: note("C-4"),
        to: note("C-4"),
        place: Where::Euclid { hits: 8, rotate: 0 },
        tonnetz: Tonnetz {
            voice: None,
            ..walk.tonnetz
        },
        ..walk
    };
    for (nth, name) in ["LO", "MD", "HI"].into_iter().enumerate() {
        let track = 1 + nth;
        voice(&mut song, track, name, SynthVoice::String, &[REST; 64]);
        song.tracks[track].level = 0x98;
        song.tracks[track].send_a = 0x60;
        let shape = Shape {
            place: Where::Euclid {
                hits: 8,
                rotate: 2 * nth as u16,
            },
            ..on_track(&across, nth)
        };
        song = generate(song, track, column, 64, shape);
    }
    // The bass, on the roots.
    voice(&mut song, 4, "BS", SynthVoice::VirtualAnalog, &[REST; 8]);
    song.tracks[4].speed = Speed::Half;
    song.tracks[4].cutoff = 0x48;
    song.tracks[4].level = 0xB8;
    let bass = Shape {
        from: note("C-1"),
        to: note("C-1"),
        tonnetz: Tonnetz {
            voice: Some(TonnetzVoice::Root),
            ..walk.tonnetz
        },
        ..walk
    };
    song = generate(song, 4, column, 8, bass);
    four_on_the_floor(&mut song, 5);
    off_beat_hats(&mut song, 6);
    song
}

// The glides and slides chapter's songs: a few rows each on one `VA`, or an `Acid`, no drums.

/// A song of one synth track, `LD`, in C minor at 120 BPM, playing these rows. A `VA`'s notes are
/// plucked, falling to `Sustain` 40%, so a struck note is heard climbing back up and a slid one
/// isn't.
fn glide_song(name: &str, synth: SynthVoice, rows: &[&str]) -> Song {
    let mut song = song(name, 120, 0, ScaleKind::Minor, 1);
    voice(&mut song, 0, "LD", synth, rows);
    if synth != SynthVoice::Acid {
        pluck(&mut song, 0, 250, 40, 50);
    }
    song
}

/// One melody three times over in `Legato`, every note sliding from the last, at a slow, a medium
/// and a fast glide, each held from its first row with `GLD`'s hold mark.
fn glide_speeds() -> Song {
    let mut rows = Vec::new();
    for speed in GLIDE_SPEEDS {
        for (at, note) in GLIDE_MELODY.iter().enumerate() {
            let glide = match at {
                0 => format!(" glide:{speed}h"),
                _ => String::new(),
            };
            rows.push(format!("{note} 64 SGL2{glide}"));
        }
    }
    let mut song = glide_song("glide-speeds", SynthVoice::VirtualAnalog, &texts(&rows));
    song.tracks[0].voice_mode = VoiceMode::Legato;
    song
}

/// `glide-speeds`' melody, a note every two steps, and its three glides: about 360, 63 and 11 ms.
const GLIDE_MELODY: [&str; 8] = ["C-3", "G-3", "D#3", "F-3", "G-3", "A#3", "C-4", "G-3"];
const GLIDE_SPEEDS: [&str; 3] = ["C0", "80", "40"];

/// A struck bass line on a `Mono` track, with two notes slid into rather than struck: a `HLD` on
/// the row before each, and `GLD` on its own row for how long the slide takes.
fn slide_into() -> Song {
    glide_song(
        "slide-into",
        SynthVoice::VirtualAnalog,
        &[
            "C-2 64",
            "C-2 64",
            "C-3 64",
            "C-2 64 HLD1",
            "G-2 64 glide:90",
            "C-2 64",
            "A#2 64",
            "C-2 64",
            "C-2 64",
            "C-2 64",
            "C-3 64 HLD1",
            "D#3 64 glide:60",
            "C-2 64",
            "G-2 64",
            "A#2 64",
            "G-2 64",
        ],
    )
}

/// One run slid through six notes with one attack, a `HLD` on each but the last, twice: first each
/// step in the same time, the track's `Glide` of 60 ms, then by its interval, `GLD` on each row
/// for 20 ms a semitone, as a tracker's `3xx` and `300` slide at one speed.
fn slide_run() -> Song {
    let run = |glides: [&str; 6]| -> Vec<String> {
        SLIDE_RUN
            .iter()
            .zip(glides)
            .enumerate()
            .map(|(at, (note, glide))| {
                let gate = if at == SLIDE_RUN.len() - 1 {
                    "SGL6"
                } else {
                    "HLD2"
                };
                let glide = match glide {
                    "" => String::new(),
                    glide => format!(" glide:{glide}"),
                };
                format!("{note} 64 {gate}{glide}")
            })
            .collect()
    };
    let mut rows = run([""; 6]);
    rows.extend(run(["", "7E", "6F", "6F", "91", "B1"]));
    let mut song = glide_song("slide-run", SynthVoice::VirtualAnalog, &texts(&rows));
    song.tracks[0].glide = glide_value(60.0);
    song
}

/// `slide-run`'s notes, two steps each but the last, which lasts six.
const SLIDE_RUN: [&str; 6] = ["C-3", "D#3", "F-3", "G-3", "C-4", "C-3"];

/// A line in `Legato`, some of its rows let go halfway by `LEN`: the note after one of those is
/// struck, and the note after a row held to the next slides, as on a 303.
fn legato_slides() -> Song {
    let rows: Vec<String> = LEGATO_LINE
        .iter()
        .map(|(note, short)| match short {
            true => format!("{note} 64 gate:80"),
            false => format!("{note} 64"),
        })
        .collect();
    let mut song = glide_song("legato-slides", SynthVoice::VirtualAnalog, &texts(&rows));
    song.tracks[0].voice_mode = VoiceMode::Legato;
    song.tracks[0].glide = 0x80;
    song
}

/// `legato-slides`' line: each note, and whether it's let go halfway.
const LEGATO_LINE: [(&str, bool); 16] = [
    ("C-2", true),
    ("C-2", true),
    ("C-3", false),
    ("D#3", true),
    ("C-2", false),
    ("G-2", true),
    ("C-2", true),
    ("A#2", false),
    ("C-3", false),
    ("G-2", true),
    ("C-2", true),
    ("C-2", false),
    ("D#2", true),
    ("F-2", true),
    ("G-2", false),
    ("A#2", true),
];

/// `glide-always`' line, and `glide-one-row`'s without its locks.
const ALWAYS_LINE: [&str; 16] = [
    "C-3 64", "G-3 64", "D#3 64", "C-4 64", "G-3 64", "OFF --", REST, "C-3 64", "C-3 64", "G-3 64",
    "D#3 64", "A#3 64", "G-3 64", "F-3 64", "D#3 64", "OFF --",
];

/// A line at `Glide mode` `Always`: every note struck, its pitch gliding from the last one's, but
/// not after an `OFF` has let the sound die away.
fn glide_always() -> Song {
    let mut song = glide_song("glide-always", SynthVoice::VirtualAnalog, &ALWAYS_LINE);
    song.tracks[0].glide_mode = GlideMode::Always;
    song.tracks[0].glide = 0x90;
    song
}

/// `glide-always`' line at `Ties`, where no struck note glides, but for one locked to `Always` by
/// `GMOD`, struck and gliding, and one locked to `Legato` by `VMOD`, slid into from the last.
fn glide_one_row() -> Song {
    let mut rows = ALWAYS_LINE.map(str::to_owned);
    rows[3] += " glidemode:01";
    rows[0xB] += " voicemode:01";
    let mut song = glide_song("glide-one-row", SynthVoice::VirtualAnalog, &texts(&rows));
    song.tracks[0].glide = 0x90;
    song
}

/// `legato-slides`' line written for a 303: an `Acid`, its own `Gate` letting each note go halfway,
/// with a `HLD` on each row held to the next, so `Acid`'s own `Slide` takes it there, and an accent
/// on each beat.
fn acid_slide() -> Song {
    let rows: Vec<String> = LEGATO_LINE
        .iter()
        .enumerate()
        .map(|(at, (note, short))| {
            let velocity = if at % 4 == 0 { "7F" } else { "64" };
            match short {
                true => format!("{note} {velocity}"),
                false => format!("{note} {velocity} HLD1"),
            }
        })
        .collect();
    let mut song = glide_song("acid-slide", SynthVoice::Acid, &texts(&rows));
    set(&mut song, 0, "acid.cutoff", 0x50);
    set(&mut song, 0, "acid.resonance", 0xC0);
    set(&mut song, 0, "acid.envmod", 0xA0);
    set(&mut song, 0, "acid.decay", 0x58);
    song
}

// The shipped patches.

/// Where the shipped patches are kept, a file each, which the program includes as it's built.
fn patches_folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../vt-model/factory/patches")
}

/// Put one of a track's settings on a macro with a name, between two ends in the setting's own
/// values, turned to where the setting is, as the first mapping on a macro is, so the patch
/// plays as the song does.
fn panel_knob(track: &mut Track, at: usize, name: &str, key: &str, ends: (u16, u16)) {
    let id = SettingId::from_key(key).unwrap_or_else(|| panic!("no setting {key}"));
    let map = MacroMap {
        target: MacroTarget::Setting(id),
        min: ends.0,
        max: ends.1,
        curve: 0,
        s: 0,
        zone: Default::default(),
        member: None,
    };
    let value = map.macro_for(track.value_of(id));
    let held = &mut track.macros[at];
    held.name = Some(name.to_owned());
    held.value = value;
    held.maps.push(map);
}

/// Put a setting of the live generator on a column on a macro with a name, between two of the
/// setting's own numbers, turned to `number`, where the generator has it.
fn gen_knob(
    track: &mut Track,
    at: usize,
    name: &str,
    (column, param): (GenColumn, GenParam),
    ends: (i32, i32),
    number: i32,
) {
    let map = MacroMap::numbers(MacroTarget::Gen { column, param }, ends);
    let value = map.macro_for((number + GEN_ZERO) as u16);
    assert_eq!(
        map.number_at(f32::from(value) / 256.0),
        number,
        "{name} turned to where its generator is"
    );
    let held = &mut track.macros[at];
    held.name = Some(name.to_owned());
    held.value = value;
    held.maps.push(map);
}

/// A track's phrase `00`.
fn first_phrase(track: &Track) -> &Phrase {
    &track.phrases[&0]
}

/// A track's patch, with the live generators its macros hold on phrase `00`.
fn patch_of(track: &Track) -> PatchPreset {
    PatchPreset::of(track, Some(first_phrase(track))).expect("its macros hold something")
}

/// The shape of the first live generator on phrase `00`.
fn first_shape(track: &Track) -> Shape {
    first_phrase(track).generators()[0].shape
}

/// Euclid's hits and rotation in a shape.
fn euclid_of(shape: Shape) -> (i32, i32) {
    match shape.place {
        Where::Euclid { hits, rotate } => (i32::from(hits), i32::from(rotate)),
        place => panic!("not Euclid: {place:?}"),
    }
}

/// `Hits` and `Rotate` on the first two macros, for a Euclidean generator on a column.
fn euclid_knobs(track: &mut Track, column: GenColumn) {
    let (hits, rotate) = euclid_of(first_shape(track));
    gen_knob(track, 0, "Hits", (column, GenParam::Hits), (0, 16), hits);
    gen_knob(
        track,
        1,
        "Rotate",
        (column, GenParam::Rotate),
        (0, 15),
        rotate,
    );
}

/// The Turing Machine: the song's Steps slot with its three macros, `Change`, `Length` and
/// `Range`, as they are.
fn turing_machine_patch() -> PatchPreset {
    patch_of(&turing_machine().tracks[0])
}

/// Déjà vu: the song's Steps slot with its whole knob, `Deja vu`, as the song has it; and
/// `Spread` its `Depth`, how far a note goes, from none to two octaves either way.
fn deja_vu_patch() -> PatchPreset {
    let mut track = deja_vu().tracks[0].clone();
    panel_knob(&mut track, 1, "Spread", "mod4.depth", (0x8000, 0x8C00));
    patch_of(&track)
}

/// Marbles' Déjà vu knob on macro 1 of a track whose `Mod 4` is Steps, turned to `value`: its
/// left half, `00` to `7F`, turns `Mutate` from `100%` down to `0%`, new values to a locked loop,
/// and its right half, `80` to `FF`, turns `Jump` from `0%` up to `100%`, the loop played out of
/// order, more often as it turns, every step at full.
fn deja_vu_knob(track: &mut Track, value: u16) {
    let map = |key: &str, ends: (u16, u16), zone: (u8, u8)| MacroMap {
        target: MacroTarget::Setting(SettingId::from_key(key).unwrap()),
        min: ends.0,
        max: ends.1,
        curve: 0,
        s: 0,
        zone: Zone::new(zone.0, zone.1).unwrap(),
        member: None,
    };
    let held = &mut track.macros[0];
    held.name = Some("Deja vu".to_owned());
    held.value = value;
    held.maps = vec![
        map("mod4.mutate", (0x6400, 0x0000), (0x00, 0x7F)),
        map("mod4.jump", (0x0000, 0x6400), (0x80, 0xFF)),
    ];
}

/// Kria: the pitch loop and the octave loop, `Steps` slots in `Free`, each with its loop's
/// length on a macro from 1 step to 16; and the length, ratchet and probability loops, the lanes
/// on FX 1 to 3, each made live as a `List` of its values on the rows that hold one, which comes
/// with its lane, its length on a macro of its own, `Length loop`, `Ratchet loop` and
/// `Chance loop`, turning the column's `Length` to a lane of 1 to 16 (decision 347). A patch
/// carries a lane's length and not its division, so the ratchet and probability loops come a row
/// a step.
fn kria_patch() -> PatchPreset {
    let mut song = kria();
    let written = first_phrase(&song.tracks[0]).steps().to_vec();
    let gate = FxCommand::Set(SettingId::from_key("gate").unwrap());
    let loops = [
        (gate, &KRIA_LENGTHS[..]),
        (FxCommand::Ret, &KRIA_RATCHETS[..]),
        (FxCommand::Cha, &KRIA_CHANCES[..]),
    ];
    for (slot, (command, cells)) in loops.into_iter().enumerate() {
        let values: Vec<u8> = cells
            .iter()
            .filter(|cell| !cell.is_empty())
            .map(|cell| u8::from_str_radix(cell, 16).unwrap())
            .collect();
        // The rows holding a value come at an even spacing on each lane, from its first.
        let every = cells.len().div_ceil(values.len()) as u16;
        let place = match values.len() == cells.len() {
            true => Where::AllRows,
            false => Where::Every(every),
        };
        let list = shape(FillKind::List, 0, 0, place);
        song = apply(
            song,
            &Action::Generate {
                track: 0,
                phrase: 0,
                column: ShapeColumn::Fx { slot, command },
                span: Span::Lane,
                shape: list,
                list: values.into(),
                rhythm: Box::default(),
            },
        );
    }
    let mut track = song.tracks[0].clone();
    assert_eq!(
        first_phrase(&track).steps(),
        written,
        "the live loops write what the song has"
    );
    panel_knob(&mut track, 0, "Pitch loop", "mod4.length", (0x0000, 0x0F00));
    panel_knob(
        &mut track,
        1,
        "Octave loop",
        "mod5.length",
        (0x0000, 0x0F00),
    );
    let lane_knobs = [
        ("Length loop", KRIA_LENGTHS.len()),
        ("Ratchet loop", KRIA_RATCHETS.len()),
        ("Chance loop", KRIA_CHANCES.len()),
    ];
    for (slot, (name, rows)) in lane_knobs.into_iter().enumerate() {
        // From a lane of 1 row to one of 16, a row a step of the macro.
        let shortest = (0x81 - rows as u16) << 8;
        let longest = (0x90 - rows as u16) << 8;
        let key = format!("lane{}.length", slot + 1);
        panel_knob(&mut track, 2 + slot, name, &key, (shortest, longest));
    }
    let mut preset = patch_of(&track);
    let phrase = first_phrase(&track);
    for found in phrase.generators() {
        preset.patch.generators.push(PatchGen::of(found, phrase));
    }
    preset
}

/// Acid loops: the second Kria line, an `Acid` with its five loops on macros, each from one row
/// to sixteen, as Kria's loops go: `Trig loop`, `Note loop`, `Oct loop`, `Acc loop` and
/// `Sld loop`.
fn acid_loops_patch() -> PatchPreset {
    let mut track = kria().tracks[1].clone();
    let loops = first_shape(&track).acid.loops;
    let knobs = [
        ("Trig loop", GenParam::TrigLoop, loops.trigs),
        ("Note loop", GenParam::NoteLoop, loops.notes),
        ("Oct loop", GenParam::OctaveLoop, loops.octaves),
        ("Acc loop", GenParam::AccentLoop, loops.accents),
        ("Sld loop", GenParam::SlideLoop, loops.slides),
    ];
    for (at, (name, param, rows)) in knobs.into_iter().enumerate() {
        let knob = (GenColumn::Note, param);
        gen_knob(&mut track, at, name, knob, (1, 16), i32::from(rows));
    }
    patch_of(&track)
}

/// Euclid: the bass's `Alternate` of `C-2` and `C-3` on Euclid 7 of 16, with `Hits` and
/// `Rotate`.
fn euclid_patch() -> PatchPreset {
    let mut track = euclid().tracks[3].clone();
    euclid_knobs(&mut track, GenColumn::Note);
    patch_of(&track)
}

/// Accents: the hats' Velocity, `7F` on Euclid 5 of their notes, with `Hits` and `Rotate`.
fn accents_patch() -> PatchPreset {
    let mut track = live_generators().tracks[1].clone();
    euclid_knobs(&mut track, GenColumn::Velocity);
    patch_of(&track)
}

/// An acid line: the `Acid` fill from `C-2` to `C-3`, with its five dice on macros, each over
/// all it takes: `Density`, `Notes`, `Octave`, `Accent` and `Slide`.
fn acid_line_patch() -> PatchPreset {
    let mut track = acid_lines().tracks[0].clone();
    let line = first_shape(&track);
    let acid = line.acid;
    let Where::Beats(density) = line.place else {
        panic!("the line plays on the beats");
    };
    let knobs = [
        ("Density", GenParam::Density, (0, 100), density),
        ("Notes", GenParam::Notes, (1, 8), acid.notes),
        ("Octave", GenParam::Octave, (0, 100), acid.octave),
        ("Accent", GenParam::Accent, (0, 100), acid.accent),
        ("Slide", GenParam::Slide, (0, 100), acid.slide),
    ];
    for (at, (name, param, ends, number)) in knobs.into_iter().enumerate() {
        let knob = (GenColumn::Note, param);
        gen_knob(&mut track, at, name, knob, ends, i32::from(number));
    }
    patch_of(&track)
}

/// A drunk walk: the walks' bass, a `Walk` of a degree at most on Euclid 7 of 16, with `Step`
/// from a degree to a leap of up to seven, an octave in a scale of seven, and `Hits`.
fn drunk_walk_patch() -> PatchPreset {
    let mut track = walks().tracks[1].clone();
    let shape = first_shape(&track);
    let step = i32::from(shape.walk.step);
    gen_knob(
        &mut track,
        0,
        "Step",
        (GenColumn::Note, GenParam::Step),
        (1, 7),
        step,
    );
    let (hits, _) = euclid_of(shape);
    gen_knob(
        &mut track,
        1,
        "Hits",
        (GenColumn::Note, GenParam::Hits),
        (0, 16),
        hits,
    );
    patch_of(&track)
}

/// The Noise Ring: the bell's `Ring`, with the module's two knobs, `Change` and `Chance`, each
/// over all it takes, and the loop's `Length`, from one bit to sixteen.
fn noise_ring_patch() -> PatchPreset {
    let mut track = noise_ring().tracks[0].clone();
    let ring = first_shape(&track).ring;
    let knobs = [
        ("Change", GenParam::Change, (0, 100), ring.change),
        ("Chance", GenParam::Ones, (0, 100), ring.chance),
        ("Length", GenParam::RingLength, (1, 16), ring.length),
    ];
    for (at, (name, param, ends, number)) in knobs.into_iter().enumerate() {
        let knob = (GenColumn::Note, param);
        gen_knob(&mut track, at, name, knob, ends, i32::from(number));
    }
    patch_of(&track)
}

/// Marbles' X: the marbles' tune, a `Random` on every other row, with its `Spread`, `Bias` and
/// `Steps`, the module's three knobs, `Steps` from the root alone to all seven degrees.
fn marbles_x_patch() -> PatchPreset {
    let mut track = marbles().tracks[0].clone();
    let random = first_shape(&track).random;
    let knobs = [
        (
            "Spread",
            GenParam::Spread,
            (0, 100),
            i32::from(random.spread),
        ),
        ("Bias", GenParam::Bias, (-100, 100), i32::from(random.bias)),
        ("Steps", GenParam::Steps, (1, 7), i32::from(random.steps)),
    ];
    for (at, (name, param, ends, number)) in knobs.into_iter().enumerate() {
        gen_knob(&mut track, at, name, (GenColumn::Note, param), ends, number);
    }
    patch_of(&track)
}

/// Variations: the `Variation` the song keeps live over its own line, with its `Order` and its
/// `Temperature`.
fn variations_patch() -> PatchPreset {
    let mut track = variations().tracks[0].clone();
    let variation = first_shape(&track).variation;
    let order = i32::from(variation.order);
    let temperature = i32::from(variation.temperature);
    gen_knob(
        &mut track,
        0,
        "Order",
        (GenColumn::Note, GenParam::Order),
        (1, 3),
        order,
    );
    let knob = (GenColumn::Note, GenParam::Temperature);
    gen_knob(&mut track, 1, "Temperature", knob, (0, 100), temperature);
    patch_of(&track)
}

/// Every shipped patch, by its name, in the chapter's order, each tagged `generative` and with
/// what it acts on, as the study's §5.4 has them.
fn patches() -> Vec<(&'static str, PatchPreset)> {
    let patches: [(&str, PatchPreset, &[&str]); 11] = [
        ("Turing Machine", turing_machine_patch(), &["pitch"]),
        ("Deja vu", deja_vu_patch(), &["pitch"]),
        ("Euclid", euclid_patch(), &["rhythm"]),
        ("Kria", kria_patch(), &["pitch"]),
        ("Acid loops", acid_loops_patch(), &["303", "rhythm"]),
        ("Accents", accents_patch(), &["accent"]),
        ("Acid line", acid_line_patch(), &["303"]),
        ("Drunk walk", drunk_walk_patch(), &["pitch"]),
        ("Noise Ring", noise_ring_patch(), &["pitch", "rhythm"]),
        ("Marbles X", marbles_x_patch(), &["pitch"]),
        ("Variations", variations_patch(), &["pitch"]),
    ];
    patches
        .into_iter()
        .map(|(name, preset, acts_on)| {
            let mut tags = vec!["generative".to_owned()];
            tags.extend(acts_on.iter().map(|tag| (*tag).to_owned()));
            (name, PatchPreset { tags, ..preset })
        })
        .collect()
}

// The tests.

/// What `save_song` writes for a song, read back as text.
fn saved_text(song: &Song, scratch: &std::path::Path) -> String {
    save_song(scratch, song).unwrap();
    std::fs::read_to_string(scratch.join("song.ron")).unwrap()
}

#[test]
fn each_tutorial_song_on_disk_is_what_its_builder_makes() {
    let scratch = std::env::temp_dir().join(format!("vt-tutorial-{}", std::process::id()));
    let bless = std::env::var_os("VT_BLESS").is_some();
    for (name, song) in songs() {
        let folder = songs_folder().join(name);
        if bless {
            save_song(&folder, &song).unwrap();
            continue;
        }
        let made = saved_text(&song, &scratch);
        let kept = std::fs::read_to_string(folder.join("song.ron"))
            .unwrap_or_else(|_| panic!("{name} is missing: run just tutorial-songs"));
        assert!(
            made == kept,
            "{name} on disk isn't what its builder makes: run just tutorial-songs"
        );
    }
    let _ = std::fs::remove_dir_all(scratch);
}

#[test]
fn each_tutorial_songs_patch_on_disk_is_what_its_builder_makes() {
    let scratch = std::env::temp_dir().join(format!("vt-factory-{}", std::process::id()));
    let bless = std::env::var_os("VT_BLESS").is_some();
    let made = patches();
    for (name, preset) in &made {
        let path = patches_folder().join(format!("{name}.ron"));
        if bless {
            vt_model::preset::save(&path, preset, true).unwrap();
            continue;
        }
        let fresh = scratch.join(format!("{name}.ron"));
        vt_model::preset::save(&fresh, preset, true).unwrap();
        let kept = std::fs::read_to_string(&path)
            .unwrap_or_else(|_| panic!("{name} is missing: run just tutorial-songs"));
        assert!(
            std::fs::read_to_string(&fresh).unwrap() == kept,
            "{name} on disk isn't what its builder makes: run just tutorial-songs"
        );
    }
    let _ = std::fs::remove_dir_all(scratch);
    if bless {
        return;
    }
    let names: Vec<&str> = made.iter().map(|(name, _)| *name).collect();
    let shipped: Vec<&str> = FACTORY_PATCHES.iter().map(|(name, _)| *name).collect();
    assert_eq!(shipped, names, "the program ships each, in this order");
    let mut files: Vec<String> = std::fs::read_dir(patches_folder())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    files.sort();
    let mut wanted: Vec<String> = names.iter().map(|name| format!("{name}.ron")).collect();
    wanted.sort();
    assert_eq!(files, wanted, "a file for each, and no others");
}

/// What's on disk is what the builders make (above), so each song is heard once, from its
/// builder, in the test after this.
#[test]
fn every_tutorial_song_is_read_only_and_loads() {
    let mut names: Vec<String> = std::fs::read_dir(songs_folder())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(
        names.len(),
        songs().len() + live_songs().len(),
        "a folder for each song"
    );
    for name in names {
        let song = load_song(&songs_folder().join(&name)).unwrap();
        assert!(
            song.saved_read_only,
            "{name} is read-only, so :w can't change it"
        );
        assert!(
            song.bank.is_empty()
                || LIVE_SONGS.contains(&name.as_str())
                || crate::tutorial_breaks::plays_the_break(&name),
            "{name} plays synths only, or Live's own audio, so it brings no samples of its own"
        );
    }
}

/// Their live generators rest, so the engine plays each as written, sample for sample as before
/// it could render them (decision 288), and each plays for over a second, below full scale. The
/// sample editor chapter's play a break from Ableton Live's Core Library, so they're heard only
/// where Live is installed.
#[test]
fn every_tutorial_song_renders_as_it_did_before_the_engine_ran_generators() {
    let found = crate::tutorial_breaks::find_break();
    for (name, song) in songs() {
        let pool = match (crate::tutorial_breaks::plays_the_break(name), &found) {
            (false, _) => SamplePool::default(),
            (true, Some(file)) => crate::tutorial_breaks::pool_for(&song, file),
            (true, None) => {
                crate::tutorial_breaks::skipped(&format!("Rendering {name}"));
                continue;
            }
        };
        let version = Arc::new(Published::new(Arc::new(song), Arc::new(pool)));
        let out = render_loop(version, RATE, RenderOptions::default());
        support::golden(&format!("tutorial-{name}"), &out);
        assert!(out.len() > RATE as usize, "{name} plays for over a second");
        let (peak, rms) = (support::peak(&out), support::rms(&out));
        assert!(rms > 0.02, "{name} is nearly silent: RMS {rms}");
        assert!(peak < 0.99, "{name} reaches full scale: peak {peak}");
    }
}

/// In `turing-two-ways`, the mod's phrase holds its rhythm on one note, as the slot moves what's
/// heard and never what's written, and the generator's holds the line it wrote: ten notes in C
/// minor between `C-1` and `C-3`. Each track's first macro is `Change`, on its own `Mutate`.
#[test]
fn the_two_turing_machines_keep_their_lines_in_different_places() {
    let song = turing_two_ways();
    let notes = |track: usize| -> Vec<u8> {
        first_phrase(&song.tracks[track])
            .steps()
            .iter()
            .filter_map(|step| match step.note {
                Note::On(number) => Some(number),
                _ => None,
            })
            .collect()
    };
    let written = notes(0);
    assert_eq!(written.len(), 10);
    assert!(written.iter().all(|&number| number == note("C-2")));
    assert!(first_phrase(&song.tracks[0]).generators().is_empty());

    let drawn = notes(1);
    assert_eq!(drawn.len(), 10, "Euclid's ten hits");
    let (low, high) = (note("C-1"), note("C-3"));
    for &number in &drawn {
        assert!((low..=high).contains(&number), "{number} is out of range");
        assert!(
            song.saved_scale.contains(number),
            "{number} isn't in C minor"
        );
    }
    let mut pitches = drawn;
    pitches.sort_unstable();
    pitches.dedup();
    assert!(pitches.len() >= 4, "a line, not a note: {pitches:?}");
    let shape = first_shape(&song.tracks[1]);
    assert_eq!((shape.vary, shape.mutate), (1, 20));

    for track in 0..2 {
        assert_eq!(song.tracks[track].macros[0].name.as_deref(), Some("Change"));
    }
    assert!(song.tracks[1].saved_mute && !song.tracks[0].saved_mute);
}

/// In `marbles-t`, the hat and the percussion toss one coin, so every row is one's or the
/// other's, and a turn of the share on both keeps it so, as the chapter's first thing to try
/// says.
#[test]
fn marbles_t_hat_and_percussion_take_every_row_between_them() {
    let song = load_song(&songs_folder().join("marbles-t")).unwrap();
    let plays = |song: &Song, track: usize| -> Vec<bool> {
        song.tracks[track].phrases[&0]
            .steps()
            .iter()
            .map(|step| matches!(step.note, Note::On(_)))
            .collect()
    };
    let between = |song: &Song| {
        let (hat, percussion) = (plays(song, 0), plays(song, 1));
        hat.iter().zip(&percussion).all(|(a, b)| a != b)
    };
    assert!(between(&song));
    let mut turned = song;
    for track in 0..2 {
        let mut shape = turned.tracks[track].phrases[&0].generators()[0].shape;
        if let Where::Complementary { share, .. } = &mut shape.place {
            *share = 30;
        }
        turned = apply(
            turned,
            &Action::Reshape {
                track,
                phrase: 0,
                generator: 0,
                shape,
                list: None,
                rhythm: None,
            },
        );
    }
    assert!(between(&turned));
    assert!(plays(&turned, 0).iter().filter(|hit| **hit).count() < 8);
}

/// In `world-rhythms`, the clave, bass and conga are the son's three parts as written, the conga a
/// child of its open tones, and the bembé's bell a child of its twelve pulses over its four
/// beats, as the chapter's table shows.
#[test]
fn world_rhythms_parts_are_their_patterns_and_the_children_play_some_of_them() {
    let song = load_song(&songs_folder().join("world-rhythms")).unwrap();
    let plays = |track: usize| -> String {
        song.tracks[track].phrases[&0]
            .steps()
            .iter()
            .map(|step| match step.note {
                Note::On(_) => 'x',
                _ => '.',
            })
            .collect()
    };
    assert_eq!(plays(0), "x..x..x...x.x...");
    assert_eq!(plays(1), "...x..x....x..x.");
    assert_eq!(plays(4), "x..x..x..x..");
    let within = |child: String, mother: &str| {
        let fewer = child.matches('x').count() < mother.matches('x').count();
        let inside = child
            .chars()
            .zip(mother.chars())
            .all(|(a, b)| a == '.' || b == 'x');
        fewer && inside && child.contains('x')
    };
    assert!(within(plays(2), "......xx......xx"), "{}", plays(2));
    assert!(within(plays(3), "x.x.xx.x.x.x"), "{}", plays(3));
    assert_eq!(song.tracks[3].speed, Speed::EighthTriplet);
}

/// The variation is something like the line under it, and order 3 at temperature 0 gives the
/// line back, as the chapter's first thing to try says.
#[test]
fn the_variation_is_like_its_line_and_order_3_cold_writes_the_line_back() {
    let song = Arc::new(load_song(&songs_folder().join("variations")).unwrap());
    let phrase = &song.tracks[0].phrases[&0];
    let generator = &phrase.generators()[0];
    let line: Vec<String> = generator
        .under(phrase.steps())
        .iter()
        .map(ToString::to_string)
        .collect();
    let written: Vec<String> = phrase.steps().iter().map(ToString::to_string).collect();
    assert_ne!(written, line, "a variation, not the line");
    assert!(written.iter().all(|row| line.contains(row)), "{written:?}");
    let shape = Shape {
        variation: vt_model::shape::Variation {
            order: 3,
            temperature: 0,
        },
        ..generator.shape
    };
    let close = edit(
        &song,
        &Action::Reshape {
            track: 0,
            phrase: 0,
            generator: 0,
            shape,
            list: None,
            rhythm: None,
        },
    )
    .unwrap();
    let back: Vec<String> = close.tracks[0].phrases[&0]
        .steps()
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(back, line);
}

/// The bell's ring drifts, so its second pass isn't its first, while the bass's, locked, plays
/// its loop of five a row earlier each bar and comes back to its first bar on the sixth, as the
/// chapter says.
#[test]
fn the_noise_rings_bell_drifts_and_its_bass_comes_in_a_row_earlier_each_bar() {
    let song = load_song(&songs_folder().join("noise-ring")).unwrap();
    let notes = |track: usize, pass: i64| -> Vec<Note> {
        let phrase = first_phrase(&song.tracks[track]);
        let generator = &phrase.generators()[0];
        let under = generator.under(phrase.steps());
        let rows = generator.rows().unwrap();
        let shape = generator.shape.on_pass(pass);
        let mut out = vec![Note::Empty; rows.len()];
        for (row, step) in vt_model::shape::written(&under, rows, generator.column, &shape) {
            out[row] = step.note;
        }
        out
    };
    assert_eq!(
        notes(0, 0),
        first_phrase(&song.tracks[0])
            .steps()
            .iter()
            .map(|s| s.note)
            .collect::<Vec<_>>()
    );
    assert_ne!(notes(0, 1), notes(0, 0), "the bell drifts");
    let (first, second) = (notes(1, 0), notes(1, 1));
    assert!(first.iter().any(|note| matches!(note, Note::On(_))));
    assert_eq!(second[..15], first[1..], "a row earlier");
    assert_eq!(notes(1, 5), first, "and round again on the sixth bar");
}

/// `tonnetz`'s pad, strings and bass play one walk: the pad's roots are the bass's two octaves
/// up and its chords locked as the walk's, the strings between them its three notes, and from one
/// chord to the next exactly one string moves, by a semitone or a tone, as the chapter says.
#[test]
fn tonnetz_plays_one_walk_three_ways_one_note_moving_at_a_time() {
    use vt_model::shape::CHORD_SETTING;
    let song = load_song(&songs_folder().join("tonnetz")).unwrap();
    let steps = |track: usize| first_phrase(&song.tracks[track]).steps().to_vec();
    let pitch = |step: &Step| match step.note {
        Note::On(note) => note,
        _ => panic!("a note on every chord's row"),
    };
    let scale = song.saved_scale;
    let chords = tonnetz_walk().chords(note("C-3"), 0x59, scale, 9);
    let names: Vec<String> = chords.iter().map(|chord| chord.name()).collect();
    assert_eq!(names, ["C", "Em", "G", "Bm", "D", "Bm", "G", "Em", "C"]);
    let (pad, bass) = (steps(0), steps(4));
    let lock = FxCommand::Set(CHORD_SETTING);
    for (row, chord) in chords[..8].iter().enumerate() {
        assert_eq!(pitch(&pad[row]) % 12, chord.root, "row {row}");
        assert_eq!(pitch(&bass[row]) % 12, chord.root, "row {row}");
        let locked = pad[row]
            .fx
            .iter()
            .find(|fx| fx.command == Some(lock))
            .unwrap();
        assert_eq!(locked.coarse(), chord.chord(), "row {row}");
    }
    let strings: Vec<Vec<u8>> = (1..=3)
        .map(|track| {
            let steps = steps(track);
            (0..8)
                .map(|chord| pitch(&steps[chord * 8 + (track - 1) * 2]))
                .collect()
        })
        .collect();
    for chord in 0..8 {
        let mut heard: Vec<u8> = strings.iter().map(|voice| voice[chord] % 12).collect();
        let mut wanted = chords[chord].notes().to_vec();
        heard.sort();
        wanted.sort();
        assert_eq!(heard, wanted, "chord {chord}");
        if chord > 0 {
            let moved: Vec<i16> = strings
                .iter()
                .map(|voice| i16::from(voice[chord]) - i16::from(voice[chord - 1]))
                .filter(|by| *by != 0)
                .collect();
            assert_eq!(moved.len(), 1, "chord {chord}: {moved:?}");
            assert!(matches!(moved[0].abs(), 1 | 2), "chord {chord}: {moved:?}");
        }
    }
}

/// The kick plays channel A and the woodblock B, each with triplets nudged between the rows,
/// and the hats exactly the strikes of both, as the chapter's bar shows.
#[test]
fn the_random_rhythms_hats_play_the_kicks_and_the_woodblocks_strikes() {
    let song = load_song(&songs_folder().join("random-rhythm")).unwrap();
    let strikes = |track: usize| -> Vec<(usize, i8)> {
        song.tracks[track].phrases[&0]
            .steps()
            .iter()
            .enumerate()
            .filter(|(_, step)| matches!(step.note, Note::On(_)))
            .map(|(row, step)| (row, step.nudge))
            .collect()
    };
    let drawn = |track: usize| -> String {
        let mut bar = vec!['.'; 32];
        for (row, nudge) in strikes(track) {
            bar[row] = match nudge {
                0 => 'x',
                nudge if nudge < 0 => '<',
                _ => '>',
            };
        }
        bar.into_iter().collect()
    };
    assert_eq!(drawn(0), "x.....x.x.......x.......x.......");
    assert_eq!(drawn(1), "x..<x......<x>..x.......x..<.>..");
    assert_eq!(drawn(2), "x..<x.x.x..<x>..x.......x..<.>..");
    let mut both = strikes(0);
    both.extend(strikes(1));
    both.sort();
    both.dedup_by_key(|(row, _)| *row);
    assert_eq!(strikes(2), both);
    let channels: Vec<_> = (0..3)
        .map(|track| {
            song.tracks[track].phrases[&0].generators()[0]
                .shape
                .divisions
                .channel
        })
        .collect();
    use vt_model::shape::Channel;
    assert_eq!(
        channels,
        [Some(Channel::A), Some(Channel::B), Some(Channel::Both)]
    );
}

/// Read down the five percussion tracks, row by row, `cells` plays rule 26's picture from one
/// cell, and the next pass carries on from the last row; the lead's first pass is rule 30's one
/// cell in the middle, and each pass after it a generation more, as the chapter shows.
#[test]
fn the_cells_tracks_play_one_automaton_and_the_lead_grows_from_one_cell() {
    let song = load_song(&songs_folder().join("cells")).unwrap();
    let on = |track: usize, pass: i64| -> String {
        let phrase = &song.tracks[track].phrases[&0];
        let generator = &phrase.generators()[0];
        let under = generator.under(phrase.steps());
        let rows = generator.rows().unwrap();
        vt_model::shape::written(
            &under,
            rows,
            generator.column,
            &generator.shape.on_pass(pass),
        )
        .into_iter()
        .fold(vec!['.'; 16], |mut bar, (row, _)| {
            bar[row] = 'x';
            bar
        })
        .into_iter()
        .collect()
    };
    let picture = |pass: i64| -> Vec<String> {
        let tracks: Vec<String> = (1..6).map(|track| on(track, pass)).collect();
        (0..16)
            .map(|row| tracks.iter().map(|track| &track[row..=row]).collect())
            .collect()
    };
    let rule_26 = [
        "..x..", ".x.x.", "x...x", ".x.xx", "...x.", "..x.x", "xx...", "x.x.x", "....x", "x..x.",
        ".xx..", "xx.x.", "x....", ".x..x", "..xx.", ".xx.x", ".x...", "x.x..", "...xx", "x.xx.",
    ];
    assert_eq!(picture(0), rule_26[..16]);
    assert_eq!(picture(1)[..4], rule_26[16..]);
    assert_eq!(picture(1)[4..], rule_26[..12], "and round its cycle of 20");
    assert_eq!(on(0, 0), "........x.......");
    assert_eq!(on(0, 1), ".......xxx......");
    assert_eq!(on(0, 2), "......xx..x.....");
    // What's written is the first pass, and each track is a generator of its own.
    assert_eq!(
        song.tracks[0].phrases[&0]
            .steps()
            .iter()
            .filter(|step| matches!(step.note, Note::On(_)))
            .count(),
        1
    );
}

#[test]
fn the_fugues_three_voices_follow_its_theme_and_an_edit_to_it_reaches_them() {
    let song = Arc::new(load_song(&songs_folder().join("fugue")).unwrap());
    let notes = |song: &Song, track: usize| -> Vec<String> {
        song.tracks[track].phrases[&0]
            .steps()
            .iter()
            .map(|step| step.to_string()[..3].to_owned())
            .collect()
    };
    // The theme in eighths, the answer at double time, the slow voice at half notes, a quarter of
    // the theme's speed, and the backwards one in triplets.
    let speeds: Vec<Speed> = song.tracks[..4].iter().map(|track| track.speed).collect();
    assert_eq!(
        speeds,
        [
            Speed::Eighth,
            Speed::Sixteenth,
            Speed::Half,
            Speed::EighthTriplet
        ]
    );
    // A fifth up in A harmonic minor, four degrees.
    assert_eq!(
        notes(&song, 1),
        ["E-4", "B-4", "A-4", "G#4", "F-4", "G#4", "D-4", "F-4"]
    );
    // Inverted about A-3, then an octave down.
    assert_eq!(
        notes(&song, 2),
        ["A-2", "D-2", "E-2", "F-2", "G#2", "F-2", "B-2", "G#2"]
    );
    // Backwards, then two rows late.
    assert_eq!(
        notes(&song, 3),
        ["E-4", "A-3", "B-3", "G#3", "C-4", "B-3", "C-4", "D-4"]
    );
    // The theme's E up to F: one edit, and every voice has it.
    let edited = edit(
        &song,
        &Action::SetNote {
            track: 0,
            phrase: 0,
            step: 1,
            note: Note::On(note("F-4")),
        },
    )
    .unwrap();
    assert_eq!(notes(&edited, 1)[1], "C-5");
    assert_eq!(notes(&edited, 2)[1], "C-2");
    assert_eq!(notes(&edited, 3)[0], "F-4");
    for track in &edited.tracks[1..4] {
        assert_eq!(track.phrases[&0].generators().len(), 1);
    }
}

/// The chapter's Bloom: each branch follows the one before it and strays further from the trunk,
/// the chain plays the trunk before each, and an edit to the trunk reaches every branch.
#[test]
fn the_blooms_branches_stray_further_and_an_edit_to_the_trunk_reaches_them() {
    let song = Arc::new(load_song(&songs_folder().join("bloom")).unwrap());
    let rows = |song: &Song, phrase: u32| -> Vec<String> {
        song.tracks[0].phrases[&phrase]
            .steps()
            .iter()
            .map(ToString::to_string)
            .collect()
    };
    let apart = |a: &[String], b: &[String]| a.iter().zip(b).filter(|(a, b)| a != b).count();
    let chain: Vec<u32> = song.tracks[0].chains[&0]
        .entries
        .iter()
        .map(|entry| entry.phrase)
        .collect();
    assert_eq!(chain, [0, 1, 0, 2, 0, 3, 0, 4]);
    let trunk = rows(&song, 0);
    let mut strayed = Vec::new();
    for branch in 1..=4 {
        let generator = &song.tracks[0].phrases[&branch].generators()[0];
        assert_eq!(generator.source().unwrap().phrase, branch - 1);
        assert!(apart(&rows(&song, branch), &rows(&song, branch - 1)) <= 2 * 4);
        strayed.push(apart(&rows(&song, branch), &trunk));
    }
    assert!(strayed[3] > strayed[0], "{strayed:?}");
    // The trunk's G-3 on row 8 down to an F-3: every branch plays it.
    let edited = edit(
        &song,
        &Action::SetNote {
            track: 0,
            phrase: 0,
            step: 8,
            note: Note::On(note("F-3")),
        },
    )
    .unwrap();
    for branch in 1..=4 {
        assert_eq!(&rows(&edited, branch)[8][..3], "F-3", "branch {branch}");
    }
}

// Listening to the glides and slides chapter's songs.

/// Frames in a step of theirs, at 120 BPM, and in a ms.
const GLIDE_STEP: usize = 6000;
const MS: usize = RATE as usize / 1000;

/// A glide song's left channel from the top, for its steps and a little after.
fn lead(song: Song) -> Vec<f32> {
    let frames = song.song_steps() * GLIDE_STEP + 20 * MS;
    let version = Arc::new(Published::new(
        Arc::new(song),
        Arc::new(SamplePool::default()),
    ));
    vt_engine::render::render_frames(version, RATE, frames)
        .chunks(2)
        .map(|frame| frame[0])
        .collect()
}

/// How many semitones above `C-3` the lead plays from `ms` after the start of a step for 10 ms,
/// or 25 ms in the bass, by how far apart it rises through zero.
fn semitones(out: &[f32], step: usize, ms: usize) -> f64 {
    let at = step * GLIDE_STEP + ms * MS;
    let window = |ms| {
        (at..at + ms * MS)
            .filter(|at| out[*at] < 0.0 && out[at + 1] >= 0.0)
            .map(|at| at as f64 + f64::from(-out[at] / (out[at + 1] - out[at])))
            .collect::<Vec<f64>>()
    };
    let mut crossings = window(10);
    if crossings.len() < 3 {
        crossings = window(25);
    }
    assert!(crossings.len() > 1, "too few crossings to hear a pitch");
    let (first, last) = (crossings[0], crossings[crossings.len() - 1]);
    let hertz = f64::from(RATE) * (crossings.len() - 1) as f64 / (last - first);
    12.0 * (hertz / 261.63).log2()
}

/// How much louder the lead is just after `at` than just before: well over 1 where a note is
/// struck and climbs back from `Sustain`, about 1 or under where one is slid into and falls on.
fn rise(out: &[f32], step: usize) -> f32 {
    let at = step * GLIDE_STEP;
    let rms = |from: usize| {
        let window = &out[from..from + 20 * MS];
        (window.iter().map(|x| x * x).sum::<f32>() / window.len() as f32).sqrt()
    };
    rms(at + 5 * MS) / rms(at - 25 * MS)
}

#[test]
fn glide_speeds_slides_every_note_slowly_then_at_medium_then_fast() {
    let out = lead(glide_speeds());
    for step in 1..48 {
        assert!(
            rise(&out, step) < 1.1,
            "step {step} is slid into, not struck"
        );
    }
    // `C-3` up to `G-3`, the second note of each pass: 40 ms in, the slow glide is a third of the
    // way, the medium one nearly there and the fast one there; and the slow one is still short as
    // the next note comes.
    let up = |pass: usize, ms| semitones(&out, pass * 16 + 2, ms);
    assert!(up(0, 40) < 3.5, "slow: {}", up(0, 40));
    assert!(up(0, 230) < 6.5, "slow, at the next note: {}", up(0, 230));
    assert!((5.5..6.9).contains(&up(1, 40)), "medium: {}", up(1, 40));
    assert!(
        (up(1, 120) - 7.0).abs() < 0.1,
        "medium, landed: {}",
        up(1, 120)
    );
    assert!((up(2, 20) - 7.0).abs() < 0.1, "fast: {}", up(2, 20));
}

#[test]
fn slide_into_slides_two_notes_and_strikes_the_rest() {
    let out = lead(slide_into());
    for step in 1..16 {
        let slid = step == 4 || step == 0xB;
        let rise = rise(&out, step);
        assert_eq!(rise < 1.0, slid, "step {step}: {rise}");
        assert_eq!(rise > 1.5, !slid, "step {step}: {rise}");
    }
    // `C-2` up to `G-2` at `GLD 90`, about 98 ms, and `C-3` up to `D#3` at `GLD 60`, about 27.
    let slow = semitones(&out, 4, 10);
    assert!(slow > -11.0 && slow < -6.0, "{slow}");
    assert!((semitones(&out, 0xB, 0) - 1.0).abs() < 0.5);
    assert!((semitones(&out, 0xB, 40) - 3.0).abs() < 0.1);
}

#[test]
fn slide_run_strikes_once_and_its_second_pass_slides_at_one_speed() {
    let out = lead(slide_run());
    for step in 1..32 {
        assert_eq!(rise(&out, step) > 1.5, step == 0x10, "step {step}");
    }
    // Each move is two steps. In the same time, 60 ms, each is the same share of the way 20 ms
    // in, small or big; at 20 ms a semitone, the small ones land as quickly and the octave down
    // takes four times as long.
    let moves = [(0.0, 3.0), (3.0, 5.0), (5.0, 7.0), (7.0, 12.0), (12.0, 0.0)];
    for (at, (from, to)) in moves.into_iter().enumerate() {
        let share = (semitones(&out, 2 + 2 * at, 20) - from) / (to - from);
        assert!((0.6..0.8).contains(&share), "move {at}: {share}");
    }
    let octave = |pass: usize| semitones(&out, pass * 16 + 0xA, 90);
    assert!(octave(0) < 0.5, "same time: {}", octave(0));
    assert!(octave(1) > 2.0, "by the interval: {}", octave(1));
    assert!((semitones(&out, 0x14, 40) - 5.0).abs() < 0.15);
}

#[test]
fn legato_slides_strikes_after_a_short_note_and_slides_after_a_held_one() {
    let out = lead(legato_slides());
    for step in 1..16 {
        let slid = !LEGATO_LINE[step - 1].1;
        let rise = rise(&out, step);
        assert_eq!(rise < 1.1, slid, "step {step}: {rise}");
    }
}

#[test]
fn glide_always_strikes_every_note_and_glides_all_but_the_one_after_silence() {
    let out = lead(glide_always());
    for step in [1, 2, 3, 4, 7, 8, 9, 0xA, 0xB, 0xC, 0xD, 0xE] {
        assert!(rise(&out, step) > 1.5, "step {step} is struck");
    }
    // `C-3` to `G-3`, then down to `D#3`, each partway at 10 ms.
    assert!((1.0..5.0).contains(&semitones(&out, 1, 10)));
    assert!((3.5..6.5).contains(&semitones(&out, 2, 10)));
    // After the `OFF` and a rest, `C-3` starts at its own pitch.
    assert!(semitones(&out, 7, 10).abs() < 0.1);
}

#[test]
fn glide_one_row_glides_one_struck_note_and_slides_into_another() {
    let out = lead(glide_one_row());
    // At `Ties` a struck note starts at its pitch, but `GMOD 01`'s glides there.
    assert!((semitones(&out, 1, 10) - 7.0).abs() < 0.1);
    assert!((semitones(&out, 2, 10) - 3.0).abs() < 0.1);
    assert!((4.0..9.0).contains(&semitones(&out, 3, 10)));
    assert!(rise(&out, 3) > 1.5, "struck");
    // `VMOD 01`'s note slides from the last, its gate still open.
    assert!(rise(&out, 0xB) < 1.0, "slid into");
    assert!((4.0..8.0).contains(&semitones(&out, 0xB, 10)));
}

#[test]
fn acid_slide_slides_after_each_hld_by_its_own_slide() {
    let out = lead(acid_slide());
    for step in 1..16 {
        let slid = !LEGATO_LINE[step - 1].1;
        let rise = rise(&out, step);
        assert_eq!(rise < 1.5, slid, "step {step}: {rise}");
    }
    // `Slide` at `00` is a 303's 60 ms: `C-3` up to `D#3` is most of the way at 20 ms.
    let early = semitones(&out, 3, 20);
    assert!((1.8..2.8).contains(&early), "{early}");
    assert!((semitones(&out, 3, 90) - 3.0).abs() < 0.1);
}

// The Mini lines chapter's songs: a bass entered as mini lines with `!`, a fill at a phrase speed of
// its own, and a kit line across three drums. Synths only, so CI renders them.

/// Fill a column of a phrase's every row from a `Mini` line counted from row 00, as `!` and
/// `Enter` write it: plain rows.
fn mini_line(
    song: Song,
    track: usize,
    phrase: u32,
    column: ShapeColumn,
    step: u8,
    text: &str,
) -> Song {
    let rows = song.tracks[track].phrases[&phrase].steps().len();
    apply(
        song,
        &Action::Shape {
            track,
            phrase,
            range: StepRange::between(0, rows - 1),
            column,
            shape: Shape {
                kind: FillKind::Mini,
                mini: Own {
                    step,
                    ..Own::default()
                },
                seed: 1,
                ..Shape::default()
            },
            list: Box::default(),
            rhythm: text.into(),
        },
    )
}

/// The bass both songs play, entered on an `Acid` with three mini lines: its notes, its accents and
/// its tie.
fn mini_bass(mut song: Song, track: usize) -> Song {
    voice(&mut song, track, "BS", SynthVoice::Acid, &[REST; 16]);
    set(&mut song, track, "acid.cutoff", 0x48);
    set(&mut song, track, "acid.resonance", 0xA0);
    set(&mut song, track, "acid.envmod", 0x90);
    song.tracks[track].level = 0xB8;
    let notes = empty_notes(&song);
    let song = mini_line(song, track, 0, notes, 2, MINI_BASS);
    let song = mini_line(song, track, 0, ShapeColumn::Velocity, 4, MINI_ACCENTS);
    mini_line(song, track, 0, ShapeColumn::Length, 2, MINI_TIES)
}

/// The bass's three lines, on its Note, Velocity and Length columns.
const MINI_BASS: &str = "C-2 . C-2 [. G-2] D#2 . C-3 [. A#2]";
const MINI_ACCENTS: &str = "7F 40 60 40";
const MINI_TIES: &str = ". . . [. _] . . . .";
/// The fill, on a phrase of its own at `1/32`.
const MINI_FILL: &str = "[C-3 A#2 G-2 D#2]*2 [C-2 D#2 G-2 A#2]*2";

/// A bass from three mini lines, and a fill of its own at twice the speed, written at `1/32` on the
/// phrase, under the kick and the hats.
fn mini_lines() -> Song {
    let mut song = song("mini-lines", 120, 0, ScaleKind::Minor, 3);
    song = mini_bass(song, 0);
    let rests: Vec<Step> = (0..16).map(|_| REST.parse().unwrap()).collect();
    song.tracks[0]
        .phrases
        .insert(1, Arc::new(Phrase::from_steps(rests)));
    let notes = empty_notes(&song);
    song = mini_line(song, 0, 1, notes, 8, MINI_FILL);
    song = apply(
        song,
        &Action::SetPhraseSpeed {
            track: 0,
            phrase: 1,
            speed: Some(Speed::ThirtySecond),
        },
    );
    let chain = Arc::make_mut(song.tracks[0].chains.get_mut(&0).unwrap());
    chain.entries = [0, 0, 0, 1, 1]
        .into_iter()
        .map(|phrase| vt_model::song::ChainEntry {
            phrase,
            transpose: 0,
        })
        .collect();
    four_on_the_floor(&mut song, 1);
    off_beat_hats(&mut song, 2);
    song
}

/// The kit line: one line across three drums of group 1, kept live, each playing where its name
/// is, at its own note.
const KIT_LINE: &str = "bd . sn . . bd sn [. bd], hh hh hh hh? hh hh hh [hh hh]";

/// Three drums named `BD`, `SN` and `HH` in group 1, one kit line across them kept live, and
/// `mini-lines`' bass.
fn kit_line() -> Song {
    let mut song = song("kit-line", 120, 0, ScaleKind::Minor, 4);
    let drums = [
        ("BD", SynthVoice::Kick, "C-1"),
        ("SN", SynthVoice::Snare, "G-2"),
        ("HH", SynthVoice::Hat, "C-4"),
    ];
    for (track, (name, synth, _)) in drums.iter().enumerate() {
        voice(&mut song, track, name, *synth, &[REST; 16]);
        song.tracks[track].group = Some(1);
    }
    set(&mut song, 0, "kick.decay", 0x70);
    song.tracks[0].level = 0xF0;
    song.tracks[1].level = 0xC8;
    song.tracks[1].send_b = 0x60;
    set(&mut song, 2, "hat.decay", 0x30);
    song.tracks[2].level = 0xB0;
    let kit = song.next_kit_line(1);
    let column = empty_notes(&song);
    let lines = drums
        .iter()
        .enumerate()
        .map(|(track, (_, _, from))| Action::Generate {
            track,
            phrase: 0,
            column,
            span: Span::rows(StepRange::between(0, 15)),
            shape: Shape {
                kind: FillKind::Mini,
                from: note(from),
                seed: 1,
                kit: Some(kit),
                mini: Own {
                    step: 2,
                    ..Own::default()
                },
                ..Shape::default()
            },
            list: Box::default(),
            rhythm: KIT_LINE.into(),
        })
        .collect();
    let song = apply(song, &Action::Batch(lines));
    mini_bass(song, 3)
}

/// The mini lines write what the chapter's rows show: the bass's notes, accents and tie, and the
/// fill's eight notes twice at `1/32`.
#[test]
fn mini_lines_bass_and_fill_are_what_their_lines_write() {
    let song = load_song(&songs_folder().join("mini-lines")).unwrap();
    let rows = |phrase: u32| -> Vec<String> {
        song.tracks[0].phrases[&phrase]
            .steps()
            .iter()
            .map(ToString::to_string)
            .collect()
    };
    let bass = rows(0);
    let notes: Vec<&str> = bass.iter().map(|row| &row[..3]).collect();
    assert_eq!(
        notes,
        [
            "C-2", "---", "---", "---", "C-2", "---", "---", "G-2", "D#2", "---", "---", "---",
            "C-3", "---", "---", "A#2"
        ]
    );
    assert_eq!(&bass[0][4..6], "7F", "{}", bass[0]);
    assert_eq!(&bass[4][4..6], "40", "{}", bass[4]);
    assert!(bass[7].contains("HLD"), "G-2 ties into D#2: {}", bass[7]);
    let fill = rows(1);
    let fill: Vec<&str> = fill.iter().map(|row| &row[..3]).collect();
    assert_eq!(
        fill,
        [
            "C-3", "A#2", "G-2", "D#2", "C-3", "A#2", "G-2", "D#2", "C-2", "D#2", "G-2", "A#2",
            "C-2", "D#2", "G-2", "A#2"
        ]
    );
    assert_eq!(
        song.tracks[0].phrases[&1].speed(),
        Some(Speed::ThirtySecond)
    );
}

/// The kit line plays each drum where its name is, the hat's `?` a `CHA` on its row.
#[test]
fn the_kit_lines_drums_play_their_names() {
    let song = load_song(&songs_folder().join("kit-line")).unwrap();
    let drawn = |track: usize| -> String {
        song.tracks[track].phrases[&0]
            .steps()
            .iter()
            .map(|step| match step.note {
                Note::On(_) => 'x',
                _ => '.',
            })
            .collect()
    };
    assert_eq!(drawn(0), "x.........x....x");
    assert_eq!(drawn(1), "....x.......x...");
    assert_eq!(drawn(2), "x.x.x.x.x.x.x.xx");
    let hat = song.tracks[2].phrases[&0].steps()[6].to_string();
    assert!(hat.contains("cha:80"), "{hat}");
    for track in 0..3 {
        let generator = &song.tracks[track].phrases[&0].generators()[0];
        assert_eq!(generator.rhythm(), KIT_LINE);
        assert!(generator.shape.kit.is_some());
    }
}

// The Looper chapter's songs, which play loops from Ableton Live's Core Library: a Looper's loop
// of two layers recorded from them, and the same loop kept as a sample. Live's audio isn't the
// repository's to ship, so the songs name its files by their places in Live's library, and their
// renders are checked only where Live is installed; that each file on disk is what its builder
// makes is checked everywhere.

/// Whether the loops are there, in the Live the program finds, or else says the check is skipped.
fn live_loops_installed() -> bool {
    let found = vt_model::project::resolve_sample(None, &live_loop(LIVE_BREAK).path).is_file();
    if !found {
        eprintln!("Skipped: no Ableton Live Core Library with {LIVE_BREAK} in /Applications");
    }
    found
}

/// The songs that play Live's sounds, by their folders' names.
const LIVE_SONGS: [&str; 2] = ["looper", "looper-kept"];

/// The Live songs, as [`songs`] gives the rest, each read-only.
fn live_songs() -> Vec<(&'static str, Song)> {
    [("looper", looper()), ("looper-kept", looper_kept())]
        .into_iter()
        .map(|(name, song)| {
            let song = Song {
                saved_read_only: true,
                ..song
            };
            (name, song)
        })
        .collect()
}

/// A drum loop of Live's, by its place under `Samples/Loops/Drums`.
fn live_loop(path: &str) -> vt_model::bank::Source {
    vt_model::bank::Source {
        path: format!("live:Samples/Loops/Drums/{path}"),
        hash: vt_model::bank::ContentHash::UNKNOWN,
    }
}

const LIVE_BREAK: &str = "Full/Break Funky 102 bpm.aif";
const LIVE_SHAKER: &str = "Percussion/Shaker 102 bpm.aif";

/// The songs' tempo, the loops' own, and the loop's length: two bars.
const LOOPER_BPM: u32 = 102;
const LOOP_STEPS: u64 = 32;

/// Frames in so many steps at the songs' tempo, as the engine counts a loop's.
fn looper_frames(steps: u64, rate: u64) -> u64 {
    use vt_model::constants::{TICKS_PER_QUARTER, TICKS_PER_STEP};
    steps * TICKS_PER_STEP * 60 * rate * 1000 / (TICKS_PER_QUARTER * u64::from(LOOPER_BPM) * 1000)
}

/// A bass under the loop, on an `Acid`, a bar long.
fn looper_bass(song: &mut Song, track: usize) {
    voice(
        song,
        track,
        "BS",
        SynthVoice::Acid,
        &[
            "E-1 7F",
            REST,
            REST,
            "E-1 64",
            REST,
            REST,
            "G-1 64",
            REST,
            "E-1 7F",
            REST,
            "D-2 64 HLD1",
            "E-2 64",
            REST,
            "B-1 64",
            REST,
            "D-2 64",
        ],
    );
    set(song, track, "acid.cutoff", 0x50);
    set(song, track, "acid.resonance", 0x90);
    set(song, track, "acid.envmod", 0x80);
    song.tracks[track].level = 0xB0;
}

/// A Looper whose loop is two bars of Live's funk break, recorded at `Length` `2bar`, and a
/// shaker overdubbed over its second bar; its phrase's `LPR`s play it from row 00, keep it to
/// the bars at row 20, and stop it for the last two beats, under a bass.
fn looper() -> Song {
    let mut song = song("looper", LOOPER_BPM, 4, ScaleKind::Minor, 2);
    let frames = looper_frames(LOOP_STEPS, u64::from(RATE));
    let mut rows = vec![REST.to_owned(); 64];
    rows[0x00] = "--- -- lpr:03".to_owned();
    rows[0x20] = "--- -- lpr:03".to_owned();
    rows[0x38] = "--- -- lpr:00".to_owned();
    let track = &mut song.tracks[0];
    track.name = "LP".to_owned();
    track.level = 0xA0;
    track.machine = Machine::Looper;
    track.loop_length = Some(LOOP_STEPS as u16);
    track.looped = Some(vt_model::looper::Loop {
        rate: RATE,
        frames,
        steps: LOOP_STEPS as u32,
        layers: vec![
            vt_model::looper::Layer {
                source: live_loop(LIVE_BREAK),
                shape: vt_model::looper::LayerShape {
                    start: 0,
                    frames,
                    joined: false,
                },
            },
            vt_model::looper::Layer {
                source: live_loop(LIVE_SHAKER),
                shape: vt_model::looper::LayerShape {
                    start: frames / 2,
                    frames: frames / 2,
                    joined: false,
                },
            },
        ],
    });
    let steps: Vec<Step> = rows.iter().map(|row| row.parse().unwrap()).collect();
    track.phrases.insert(0, Arc::new(Phrase::from_steps(steps)));
    looper_bass(&mut song, 1);
    song
}

/// The break's two bars kept as a sample, `01`, its length in steps so `Play` `Tempo` keeps it
/// to the song, played by a sampler once forwards and once reversed, under the same bass.
fn looper_kept() -> Song {
    let mut song = song("looper-kept", LOOPER_BPM, 4, ScaleKind::Minor, 2);
    // The break's file is at 44.1 kHz; its first two bars, as the loop recorded them.
    let mut entry = vt_model::bank::BankEntry::of_file(
        live_loop(LIVE_BREAK).path,
        vt_model::bank::ContentHash::UNKNOWN,
    );
    entry.name = "loop LP".to_owned();
    entry.edit.timeline.segments[0].len = Some(looper_frames(LOOP_STEPS, 44_100));
    entry.edit.hints.set_length_steps(Some(LOOP_STEPS as u32));
    song.bank.set(1, Some(entry));
    let played = |reversed: bool| {
        let mut rows = vec![REST.to_owned(); LOOP_STEPS as usize];
        rows[0] = match reversed {
            false => "C-3 64".to_owned(),
            true => "C-3 64 --- --- sampler.reverse:01".to_owned(),
        };
        let steps: Vec<Step> = rows.iter().map(|row| row.parse().unwrap()).collect();
        Arc::new(Phrase::from_steps(steps))
    };
    let track = &mut song.tracks[0];
    track.name = "LP".to_owned();
    track.level = 0xA0;
    track.phrases.insert(0, played(false));
    track.phrases.insert(1, played(true));
    let chain = Arc::make_mut(track.chains.get_mut(&0).unwrap());
    chain.entries = [0, 1]
        .into_iter()
        .map(|phrase| vt_model::song::ChainEntry {
            phrase,
            transpose: 0,
        })
        .collect();
    set(&mut song, 0, "sampler.sample", 1);
    set(&mut song, 0, "sampler.play", 4);
    looper_bass(&mut song, 1);
    song
}

#[test]
fn each_tutorial_song_with_live_sounds_on_disk_is_what_its_builder_makes() {
    let scratch = std::env::temp_dir().join(format!("vt-tutorial-live-{}", std::process::id()));
    let bless = std::env::var_os("VT_BLESS").is_some();
    for (name, song) in live_songs() {
        let folder = songs_folder().join(name);
        if bless {
            save_song(&folder, &song).unwrap();
            continue;
        }
        let made = saved_text(&song, &scratch);
        let kept = std::fs::read_to_string(folder.join("song.ron"))
            .unwrap_or_else(|_| panic!("{name} is missing: run just tutorial-songs"));
        assert!(
            made == kept,
            "{name} on disk isn't what its builder makes: run just tutorial-songs"
        );
    }
    let _ = std::fs::remove_dir_all(scratch);
}

/// Each plays from its folder, Live's files loaded as the program loads them, as it did before.
/// Without Live's Core Library, as on CI, there's nothing to play, so it says so and passes.
#[test]
fn every_tutorial_song_with_live_sounds_renders_as_it_did() {
    if !live_loops_installed() {
        return;
    }
    for name in LIVE_SONGS {
        let folder = songs_folder().join(name);
        let song = load_song(&folder).unwrap();
        let mut pool = SamplePool::default();
        let errors = vt_model::project::load_samples(Some(&folder), &song, RATE, &mut pool);
        assert!(errors.is_empty(), "{name}: {errors:?}");
        let version = Arc::new(Published::new(Arc::new(song), Arc::new(pool)));
        let out = render_loop(version, RATE, RenderOptions::default());
        support::golden(&format!("tutorial-{name}"), &out);
        let (peak, rms) = (support::peak(&out), support::rms(&out));
        assert!(rms > 0.02, "{name} is nearly silent: RMS {rms}");
        assert!(peak < 0.99, "{name} reaches full scale: peak {peak}");
    }
}

/// A Live song's loop alone, its bass muted, from its folder: each beat's RMS over so many beats.
/// None without Live's Core Library.
fn live_beats(name: &str, beats: usize) -> Option<Vec<f32>> {
    if !live_loops_installed() {
        return None;
    }
    let folder = songs_folder().join(name);
    let mut song = load_song(&folder).unwrap();
    song.tracks[1].level = 0;
    let mut pool = SamplePool::default();
    assert!(vt_model::project::load_samples(Some(&folder), &song, RATE, &mut pool).is_empty());
    let beat = looper_frames(4, u64::from(RATE)) as usize;
    let version = Arc::new(Published::new(Arc::new(song), Arc::new(pool)));
    let out = vt_engine::render::render_frames(version, RATE, beats * beat);
    Some(
        out.chunks(2 * beat)
            .map(|frames| (frames.iter().map(|x| x * x).sum::<f32>() / frames.len() as f32).sqrt())
            .collect(),
    )
}

/// The loop plays from row 00 as the song starts, and `LPR 00` on row 38 stops it for the last
/// two beats, till row 00's `LPR 03` plays it again.
#[test]
fn the_looper_plays_from_row_00_and_stops_for_the_last_two_beats() {
    let Some(beats) = live_beats("looper", 18) else {
        return;
    };
    for (beat, rms) in beats.iter().enumerate() {
        let stopped = beat == 14 || beat == 15;
        assert_eq!(*rms < 0.01, stopped, "beat {beat}: {beats:?}");
    }
}

/// The kept loop plays two bars on one note, at `Play` `Tempo`, then the same two bars reversed.
#[test]
fn the_kept_loop_plays_two_bars_forwards_then_back() {
    let Some(beats) = live_beats("looper-kept", 16) else {
        return;
    };
    assert!(beats.iter().all(|rms| *rms > 0.01), "{beats:?}");
    let back: Vec<f32> = beats[8..].iter().rev().copied().collect();
    let apart = beats[..8]
        .iter()
        .zip(&back)
        .map(|(a, b)| (a - b).abs() / a.max(*b))
        .fold(0.0_f32, f32::max);
    assert!(
        apart < 0.2,
        "the second time is the first backwards: {beats:?}"
    );
}
