//! The smoothing audit (#260, decision 519): every setting a step, a macro or modulation moves,
//! jumped between two values every 64 frames, as a knob or an LFO steps it block by block, while
//! a sound plays through it, and what comes out checked for a step: a frame that moves further
//! than the sound ever does held at either value or halfway, or than the jumping sound itself
//! does in the frames around it.
//!
//! Every setting is in [`TABLE`], as one that must glide or one allowed to step and why, so a
//! setting added later fails [`every_setting_is_in_the_table`] until it's placed there. A slot's,
//! a mod slot's, a lane's and a macro's settings stand for every slot's, as their code is the
//! same. Each is moved by a macro on its track, turned by a new version every 64 frames as a hand
//! on a knob would, which reaches every setting by the path a lock and a knob take (`set_base`).
//!
//! `cargo test -p vt-engine --test all smoothing::report -- --ignored --nocapture` prints what
//! each setting did.

use std::collections::BTreeSet;
use std::sync::Arc;

use vt_engine::engine::Engine;
use vt_engine::published::Published;
use vt_model::insert::{EffectKind, Insert};
use vt_model::macros::{Macro, MacroMap, MacroTarget, Zone};
use vt_model::modulation::ModKind;
use vt_model::sample::SampleData;
use vt_model::samples::SamplePool;
use vt_model::settings::{Kind, Owner, Place, SettingId};
use vt_model::song::{FilterType, Machine, Phrase, Song, TrackKind};
use vt_model::step::Step;
use vt_model::summing::Summing;

const RATE: u32 = 48_000;
/// How often the setting jumps: a block, as a knob or an LFO steps it.
const BLOCK: usize = 64;
/// How long the sound plays before the setting starts moving, and how long it moves.
const SETTLE: usize = RATE as usize / 4;
const MOVING: usize = RATE as usize / 2;
/// How far either side of a frame the sound held still is looked at for its own movement: 10 ms,
/// longer than a cycle of anything the tests play.
const AROUND: usize = 480;
/// How many frames either side the jumping sound's own movement is looked at, leaving out the
/// frames next to the one measured, so a click two frames wide doesn't hide itself.
const NEAR: usize = 16;
/// A floor under the sound's own movement, so a jump in a near-silent sound isn't measured against
/// nothing: about -80 dB of full scale a frame.
const FLOOR: f32 = 1e-4;
/// How many times further than the sound's own movement a frame may move. Settings that glide
/// reach 2.5 at most; the steps this audit found reached 3.3 to 35.
const MOST: f32 = 3.0;

/// What a setting must do when it jumps.
#[derive(Clone, Copy, Debug)]
enum Verdict {
    /// Glide, so a jump moves no frame more than [`MOST`] times the sound's own movement.
    Glides,
    /// Allowed to step, for this reason.
    Steps(&'static str),
}

/// An owner's settings by key: those that glide, as a list of keys, and those allowed to step,
/// each with why.
struct Owned {
    owner: &'static str,
    glides: &'static str,
    steps: &'static [(&'static str, &'static str)],
}

/// An owner whose every setting glides.
const fn glides(owner: &'static str, glides: &'static str) -> Owned {
    Owned {
        owner,
        glides,
        steps: &[],
    }
}

// Why a setting may step.
/// A type, mode, wave or switch, picked from a list and heard at once as picked, as on the
/// instruments these are modelled on: "honest DSP settings", a click a user causes is theirs.
const CHOICE: &str = "a choice from a list, heard as picked";
/// What plays and when rather than how it sounds: it's heard at the next note or step.
const SEQUENCING: &str = "sets what plays and when, heard at the next note or step";
/// Taken as each note starts, so it can't step a sound already playing.
const PER_NOTE: &str = "taken as each note starts";
/// What a modulator does: the setting it moves glides by its own smoothing, whatever the
/// modulator does, and the modulator's own steps (a stepped LFO, Steps) are its sound.
const MODULATOR: &str = "shapes a modulator, whose destination glides by its own smoothing";
/// How a later move of another setting is made, a time or a switch's speed: with that one held
/// still there's nothing to hear, and what it shapes glides.
const HOW_IT_MOVES: &str = "how another setting's move is made, so nothing to hear alone";
/// The chance of an event, which starts as it comes: its onsets are the sound.
const CHANCE: &str = "the chance of an event, whose onsets are its sound";
/// Taken by each of Dust's particles as it fires, as Plaits does: a jump changes how the next
/// impulse rings, and the steps measured are those impulses, the sound itself.
const PER_PARTICLE: &str = "taken by each particle as it fires, as Plaits does";

const TABLE: &[Owned] = &[
    Owned {
        owner: "Track",
        glides: "vol pan cut res sna snb pitch mode level drive punch lowcut highcut safe \
                 keytrack",
        steps: &[
            ("type", CHOICE),
            ("gate", SEQUENCING),
            ("gatedelta", SEQUENCING),
            ("groove", SEQUENCING),
            ("speed", SEQUENCING),
            ("glide", PER_NOTE),
            ("velocitydelta", PER_NOTE),
            ("quantise", SEQUENCING),
            ("phase", PER_NOTE),
            ("voicemode", PER_NOTE),
            ("glidemode", PER_NOTE),
            ("jump", SEQUENCING),
            ("order", SEQUENCING),
            ("reverse", SEQUENCING),
            ("orderx", SEQUENCING),
            ("ordery", SEQUENCING),
            ("phraselength", SEQUENCING),
            ("phrasestart", SEQUENCING),
            ("chancedelta", SEQUENCING),
            ("chancetarget", SEQUENCING),
            ("cue", SEQUENCING),
            ("diceloop", SEQUENCING),
            ("dicemutate", SEQUENCING),
            ("dicejump", SEQUENCING),
            ("swing", SEQUENCING),
            ("chainorder", SEQUENCING),
            ("chainjump", SEQUENCING),
            ("velocityrange", PER_NOTE),
            ("thin", SEQUENCING),
        ],
    },
    // The machines.
    glides("VirtualAnalog", "detune square saw drift"),
    glides("VirtualAnalogVcf", "resonance frequency wave drift"),
    Owned {
        owner: "Acid",
        glides: "wave cutoff resonance envmod drive drift",
        steps: &[
            ("decay", PER_NOTE),
            ("accent", PER_NOTE),
            ("slide", PER_NOTE),
        ],
    },
    glides(
        "Supersaw",
        "stack detune warp mix saws shape width phase drift",
    ),
    glides("Fm", "ratio index feedback"),
    glides("PhaseDistortion", "ratio amount skew"),
    glides("Waveshaping", "shape fold slope"),
    glides("Formant", "interval formant width"),
    glides("Additive", "bumps peak shape"),
    glides("Wavetable", "bank wave row"),
    glides("WaveTerrain", "terrain size offset"),
    glides("SixOp", "patch bright time accent"),
    Owned {
        owner: "FourOp",
        glides: "feedback ring beat fine1 level1 warp1 amount1 attack1 decay1 sustain1 \
                 fine2 level2 warp2 amount2 attack2 decay2 sustain2 fine3 level3 warp3 \
                 amount3 attack3 decay3 sustain3 fine4 level4 warp4 amount4 attack4 decay4 \
                 sustain4 ratio1 ratio2 ratio3 ratio4 wave1 wave2 wave3 wave4",
        steps: &[
            ("algorithm", CHOICE),
            ("release1", PER_NOTE),
            ("release2", PER_NOTE),
            ("release3", PER_NOTE),
            ("release4", PER_NOTE),
        ],
    },
    glides("Chord", "chord inversion wave"),
    glides("Chiptune", "chord inversion shape drift"),
    glides("Swarm", "spread density overlap"),
    glides("String", "material bright decay accent"),
    glides("Modal", "material bright decay accent"),
    Owned {
        owner: "Dust",
        glides: "spread density",
        steps: &[("filter", PER_PARTICLE)],
    },
    glides("Noise", "type clock ring"),
    glides("Kick", "punch tone decay accent"),
    glides("Snare", "snappy tone decay accent"),
    glides("Hat", "noise tone decay accent"),
    glides("Speech", "model species word prosody speed"),
    glides("CSaw", "notch depth"),
    glides("Morph", "shape fuzz"),
    glides("SawSquare", "width mix"),
    glides("HardSync", "wave interval mix"),
    glides("Triple", "wave second third"),
    glides("Ring", "first second"),
    glides("SawComb", "tune feedback"),
    glides("Toy", "clock bend"),
    glides("ZFilter", "type cutoff shape"),
    glides("FeedbackFm", "amount ratio"),
    glides("ChaoticFm", "amount ratio"),
    glides("Vosim", "formant second"),
    glides("Fof", "vowel voice"),
    glides("Bowed", "pressure position"),
    glides("Blown", "breath tone"),
    glides("Fluted", "breath jet"),
    glides("Bell", "decay detune"),
    glides("Drum", "decay tone"),
    glides("WaveMap", "across down"),
    glides("WaveLine", "scan steps"),
    glides("Paraphonic", "wave chord"),
    glides("TwinPeaks", "sharpness spacing"),
    glides("Clocked", "loop steps"),
    glides("GrainCloud", "length spread"),
    Owned {
        owner: "Modem",
        glides: "baud",
        steps: &[("data", PER_NOTE)],
    },
    Owned {
        owner: "Sampler",
        glides: "",
        steps: &[
            ("sample", PER_NOTE),
            ("slice", PER_NOTE),
            ("start", PER_NOTE),
            ("length", PER_NOTE),
            ("play", PER_NOTE),
            ("reverse", PER_NOTE),
            ("loop", PER_NOTE),
            ("keys", PER_NOTE),
        ],
    },
    // The slot effects.
    Owned {
        owner: "Distort",
        glides: "amount bits rate mix gain tone mulaw track bass mid",
        steps: &[("type", CHOICE), ("midfreq", CHOICE)],
    },
    Owned {
        owner: "Delay",
        glides: "time feedback width lowcut highcut drive wow mix gain",
        steps: &[("pingpong", CHOICE), ("retime", HOW_IT_MOVES)],
    },
    glides(
        "Reverb",
        "pre decay damp lowdamp lowcut highcut mod width mix gain",
    ),
    glides("Chorus", "type rate depth mix gain"),
    glides("Eq", "lowfreq low midfreq mid highfreq high midq gain"),
    Owned {
        owner: "Compressor",
        glides: "source threshold ratio attack release consoleratio consoleattack \
                 consolerelease glueratio glueattack gluerelease auto mix makeup peakclip range \
                 vcaattack vcarelease fetratio fetattack fetrelease dioderatio dioderelease \
                 tuberecovery tubetime",
        steps: &[("type", CHOICE)],
    },
    glides("Limit", "input ceiling release mix gain"),
    glides("Phaser", "rate depth centre feedback stages mix gain"),
    glides("Flanger", "rate depth delay feedback mix gain"),
    glides("Tape", "drive tone bias bump wow flutter mix gain"),
    glides(
        "Plate",
        "pre decay damp lowdamp highcut size mod width mix gain",
    ),
    glides("Pitch", "pitch fine size feedback mix gain"),
    glides(
        "Grains",
        "time size density spread freeze random pitch shape mix gain",
    ),
    glides("Warps", "algo timbre source level pitch shape mix gain"),
    glides("Lpg", "mode amount base res response source mix gain"),
    glides("Reso", "tune material bright decay position width mix gain"),
    glides("Comb", "mode tune feedback tone spread mix gain"),
    glides("Vowel", "vowel size res track mix gain"),
    glides("FreqShift", "shift spread track time feedback mix gain"),
    glides(
        "Spring",
        "decay size damp spin reflect chaos knock mix gain",
    ),
    glides("Space", "decay size damp mod mix gain"),
    Owned {
        owner: "Rotary",
        glides: "fast doppler tremolo drive width mix gain",
        steps: &[("inertia", HOW_IT_MOVES)],
    },
    glides("Exciter", "drive tone attack release mix gain"),
    Owned {
        owner: "Stutter",
        glides: "mix gain",
        steps: &[
            ("trig", SEQUENCING),
            ("length", SEQUENCING),
            ("repeats", SEQUENCING),
            ("decay", SEQUENCING),
        ],
    },
    Owned {
        owner: "Clouds",
        glides: "mode position size pitch density texture blend spread feedback reverb \
                 quality gain",
        steps: &[("freeze", CHOICE)],
    },
    Owned {
        owner: "Beads",
        glides: "mode time size shape pitch density random freeze feedback blend reverb \
                 quality gain",
        steps: &[("clock", CHOICE)],
    },
    Owned {
        owner: "Echo",
        glides: "mode rate sync intensity input wow bass treble reverb echo mix gain",
        steps: &[("inertia", HOW_IT_MOVES)],
    },
    Owned {
        owner: "Colour",
        glides: "drive even hard emph iron mix gain",
        steps: &[("type", CHOICE)],
    },
    glides(
        "Reel",
        "drive sat bias speed gap space thick wow flutter oversampling mix gain",
    ),
    Owned {
        owner: "Deck",
        glides: "drive hiss wow flutter drops chew track wowrate flutrate degrade erase \
                 azimuth crosstalk mix gain tape",
        steps: &[("type", CHOICE), ("gens", CHOICE), ("snap", CHANCE)],
    },
    glides(
        "Hall",
        "pre decay lows damp size early mod lowcut highcut width mix gain",
    ),
    // The rest of a track's.
    Owned {
        owner: "Mod",
        glides: "depth phase polarity deform",
        steps: &[],
    },
    glides("Bypass", "bypass"),
    glides("Macro", "macro"),
    Owned {
        owner: "ModOwn",
        glides: "attack decay sustain body colour mutate rate shape hold peak curve fade ratchet",
        steps: &[
            ("release", PER_NOTE),
            ("smooth", MODULATOR),
            ("jump", MODULATOR),
            ("spread", MODULATOR),
            ("bias", MODULATOR),
            ("length", MODULATOR),
            ("loop", MODULATOR),
            ("lfomode", MODULATOR),
            ("stepsmode", MODULATOR),
            ("from", MODULATOR),
        ],
    },
    Owned {
        owner: "Accumulation",
        glides: "",
        steps: &[
            ("up", SEQUENCING),
            ("down", SEQUENCING),
            ("atlimit", SEQUENCING),
            ("adds", SEQUENCING),
            ("reset", SEQUENCING),
        ],
    },
    Owned {
        owner: "Arpeggio",
        glides: "",
        steps: &[
            ("rate", SEQUENCING),
            ("octaves", SEQUENCING),
            ("mode", SEQUENCING),
        ],
    },
    Owned {
        owner: "Lane",
        glides: "",
        steps: &[
            ("length", SEQUENCING),
            ("rate", SEQUENCING),
            ("start", SEQUENCING),
            ("jump", SEQUENCING),
            ("hold", SEQUENCING),
            ("order", SEQUENCING),
            ("reverse", SEQUENCING),
        ],
    },
];

/// How the master sums, which only reaches overlaps: a sound alone is the same either way.
const SUMMING: &str = "how the master sums, a choice from a list heard as picked, which \
                       changes only where sounds overlap";

/// The song's own settings the master shows, which aren't the registry's, so no macro, lock or
/// modulation moves them: each by its `:set` key, with what it must do when it jumps. A new song
/// version moves them, as picking one does.
const SONG: &[(&str, Verdict)] = &[
    ("limiter", Verdict::Steps(CHOICE)),
    ("sum", Verdict::Steps(SUMMING)),
];

/// An owner, a setting of its, and what else of the same owner is set first.
type Context = (&'static str, &'static str, &'static [(&'static str, u8)]);

/// What else of the same owner is set first, so a setting is heard at all: a band's gain before
/// its frequency, a delay short enough to come back while the test listens.
const CONTEXT: &[Context] = &[
    ("Fm", "ratio", &[("index", 0x80)]),
    ("Fm", "feedback", &[("index", 0x80)]),
    ("Acid", "decay", &[("envmod", 0xC0)]),
    // All four operators heard together, each bent where its bend's amount is moved, and the
    // fourth, which feeds back, turned up.
    ("FourOp", "feedback", &[("algorithm", 9), ("level4", 0xC0)]),
    ("FourOp", "amount1", &[("warp1", 1)]),
    ("FourOp", "amount2", &[("warp2", 1)]),
    (
        "FourOp",
        "amount3",
        &[("algorithm", 9), ("level3", 0xC0), ("warp3", 1)],
    ),
    (
        "FourOp",
        "amount4",
        &[("algorithm", 9), ("level4", 0xC0), ("warp4", 1)],
    ),
    ("FourOp", "decay1", &[("sustain1", 0x40)]),
    ("FourOp", "decay2", &[("sustain2", 0x40)]),
    (
        "FourOp",
        "decay3",
        &[("algorithm", 9), ("level3", 0xC0), ("sustain3", 0x40)],
    ),
    (
        "FourOp",
        "decay4",
        &[("algorithm", 9), ("level4", 0xC0), ("sustain4", 0x40)],
    ),
    ("FourOp", "ratio3", &[("algorithm", 9), ("level3", 0xC0)]),
    ("FourOp", "fine3", &[("algorithm", 9), ("level3", 0xC0)]),
    ("FourOp", "level3", &[("algorithm", 9)]),
    ("FourOp", "wave3", &[("algorithm", 9), ("level3", 0xC0)]),
    ("FourOp", "warp3", &[("algorithm", 9), ("level3", 0xC0)]),
    ("FourOp", "attack3", &[("algorithm", 9), ("level3", 0xC0)]),
    ("FourOp", "sustain3", &[("algorithm", 9), ("level3", 0xC0)]),
    ("FourOp", "ratio4", &[("algorithm", 9), ("level4", 0xC0)]),
    ("FourOp", "fine4", &[("algorithm", 9), ("level4", 0xC0)]),
    ("FourOp", "level4", &[("algorithm", 9)]),
    ("FourOp", "wave4", &[("algorithm", 9), ("level4", 0xC0)]),
    ("FourOp", "warp4", &[("algorithm", 9), ("level4", 0xC0)]),
    ("FourOp", "attack4", &[("algorithm", 9), ("level4", 0xC0)]),
    ("FourOp", "sustain4", &[("algorithm", 9), ("level4", 0xC0)]),
    // Repeats that come back while it listens.
    ("Delay", "feedback", &[("time", 1)]),
    ("Delay", "lowcut", &[("time", 1), ("feedback", 0x80)]),
    ("Delay", "highcut", &[("time", 1), ("feedback", 0x80)]),
    ("Delay", "drive", &[("time", 1), ("feedback", 0x80)]),
    ("Delay", "wow", &[("time", 1), ("feedback", 0x80)]),
    ("Delay", "width", &[("time", 1), ("feedback", 0x80)]),
    ("Delay", "retime", &[("time", 1), ("feedback", 0x80)]),
    // A band's frequency and width with the band turned up.
    ("Eq", "lowfreq", &[("low", 0xFF)]),
    ("Eq", "midfreq", &[("mid", 0xFF)]),
    ("Eq", "midq", &[("mid", 0xFF)]),
    ("Eq", "highfreq", &[("high", 0xFF)]),
    ("Limit", "release", &[("input", 0xFF)]),
    ("Limit", "ceiling", &[("input", 0xC0)]),
    // Turned well down, so the range and the clip have something to do.
    ("Compressor", "range", &[("threshold", 0x10)]),
    ("Compressor", "peakclip", &[("makeup", 0xFF)]),
];

/// Settings moved between values of their own rather than a quarter and three quarters of the
/// way: a read further back than the sound has played is silence either way.
const VALUES: &[(&str, &str, u8, u8)] = &[("Grains", "time", 0x02, 0x08)];

/// Another setting of the same owner, by its key.
fn sibling(id: SettingId, key: &str) -> Option<SettingId> {
    SettingId::all().find(|other| other.owner().0 == id.owner().0 && other.entry().key == key)
}

/// The table's name for a setting's owner, every slot, mod slot, lane and macro standing for all
/// of them, as their code is the same.
fn owner_name(id: SettingId) -> String {
    match id.owner().0 {
        Owner::Track => "Track".into(),
        Owner::Voice(voice) => format!("{voice:?}"),
        Owner::Slot { effect, .. } => format!("{effect:?}"),
        Owner::Mod(_) => "Mod".into(),
        Owner::Bypass(_) => "Bypass".into(),
        Owner::Sampler => "Sampler".into(),
        Owner::Macro(_) => "Macro".into(),
        Owner::ModOwn(_) => "ModOwn".into(),
        Owner::Accumulation => "Accumulation".into(),
        Owner::Arpeggio => "Arpeggio".into(),
        Owner::Lane(_) => "Lane".into(),
    }
}

/// What the table says of a setting, and how often it says it, which must be once.
fn verdicts(id: SettingId) -> Vec<Verdict> {
    let owner = owner_name(id);
    let key = id.entry().key;
    let mut found = Vec::new();
    for owned in TABLE.iter().filter(|owned| owned.owner == owner) {
        if owned.glides.split_whitespace().any(|k| k == key) {
            found.push(Verdict::Glides);
        }
        for &(k, why) in owned.steps {
            if k == key {
                found.push(Verdict::Steps(why));
            }
        }
    }
    found
}

fn verdict(id: SettingId) -> Verdict {
    verdicts(id)[0]
}

/// One setting of each, by its owner's name and its key: the first slot's, mod slot's, lane's
/// and macro's standing for the rest.
fn each_setting() -> Vec<SettingId> {
    let mut seen = BTreeSet::new();
    SettingId::all()
        .filter(|&id| seen.insert((owner_name(id), id.entry().key)))
        .collect()
}

/// A 220 Hz sine at about half level, swelling and falling three times a second so what's read
/// from further back differs, 40 s long, for a sampler to play.
fn pool() -> Arc<SamplePool> {
    let frames = (0..RATE as usize * 40)
        .map(|at| {
            let time = at as f32 / RATE as f32;
            let swell = 0.4 + 0.1 * (std::f32::consts::TAU * 3.0 * time).sin();
            let s = swell * (std::f32::consts::TAU * 220.0 * time).sin();
            [s, s * 0.9]
        })
        .collect();
    let mut pool = SamplePool::default();
    pool.insert("s", SampleData { frames });
    Arc::new(pool)
}

/// A phrase with a note every so many rows. It's `C-4`, an octave over middle C, so a setting that
/// follows the note has something to follow.
fn rows(every: usize, length: usize) -> Arc<Phrase> {
    let steps = (0..length)
        .map(|row| {
            if row % every == 0 {
                "C-4 7F --- --- ---".parse().unwrap()
            } else {
                Step::default()
            }
        })
        .collect();
    Arc::new(Phrase::from_steps(steps))
}

/// Where a setting is moved and what plays through it.
#[derive(Clone)]
struct Setup {
    name: String,
    song: Song,
    /// The track whose macro moves the setting.
    track: usize,
    id: SettingId,
    a: u16,
    b: u16,
}

/// A one-track song playing a long sine from the sampler, through the effect if it's an effect's,
/// or a voice's note every half second.
fn song_for(id: SettingId) -> Song {
    let mut song = Song::new(1);
    song.limiter = false;
    match id.owner().0 {
        Owner::Voice(voice) => {
            song.tracks[0].machine = Machine::Plaits(voice);
            song.tracks[0].phrases.insert(0, rows(4, 16));
        }
        owner => {
            song.sample_on(0, "s");
            song.tracks[0].phrases.insert(0, rows(64, 64));
            if let Owner::Slot { slot, effect } = owner {
                song.tracks[0].inserts[slot] = Insert::ALL[effect as usize + 1];
            }
        }
    }
    song
}

/// The two values a setting jumps between: a quarter and three quarters of the way, or for a
/// list its default and the next, or the last two.
fn values(id: SettingId) -> (u16, u16) {
    let entry = id.entry();
    let owner = owner_name(id);
    if let Some((_, _, a, b)) = VALUES
        .iter()
        .find(|(o, k, _, _)| *o == owner && *k == entry.key)
    {
        return (u16::from(*a) << 8, u16::from(*b) << 8);
    }
    match entry.kind {
        Kind::Continuous { top, .. } => (u16::from(top / 4) << 8, u16::from(top / 4 * 3) << 8),
        Kind::Stepped { choices, .. } => {
            let from = entry.default.min(choices.len().saturating_sub(2) as u8);
            (u16::from(from) << 8, u16::from(from + 1) << 8)
        }
    }
}

/// The setups a setting is moved in: on its own, under each type of what it's part of, or on
/// each kind of track for the mix's.
fn setups(id: SettingId) -> Vec<Setup> {
    let (a, b) = values(id);
    let owner = owner_name(id);
    let mut base = Setup {
        name: format!("{owner} {}", id.entry().key),
        song: song_for(id),
        track: 0,
        id,
        a,
        b,
    };
    let context = CONTEXT
        .iter()
        .filter(|(o, k, _)| *o == owner && *k == id.entry().key);
    for (_, _, set) in context {
        for (key, value) in *set {
            let other = sibling(id, key).unwrap_or_else(|| panic!("{owner} has no {key}"));
            base.song.tracks[0].set_value_of(other, u16::from(*value) << 8);
        }
    }
    let mut setups = Vec::new();
    match id.owner() {
        (Owner::Slot { slot, effect }, at) => {
            // Under each of its type's choices, where it has a type and isn't it.
            let typed = effect.params().iter().enumerate().find(|(place, param)| {
                param.place == Place::Type
                    && *place != at
                    && matches!(param.kind, Kind::Stepped { .. })
            });
            if let Some((place, param)) = typed {
                let type_id = SettingId::slot(slot, effect, place).unwrap();
                for (choice, name) in param.choices().iter().enumerate() {
                    let mut typed = base.clone();
                    typed.song.tracks[0].set_value_of(type_id, (choice as u16) << 8);
                    typed.name = format!("{} ({name})", base.name);
                    setups.push(typed);
                }
            } else {
                setups.push(base);
            }
        }
        (Owner::Bypass(slot), _) => {
            base.song.tracks[0].inserts[slot] = Insert::ALL[EffectKind::Distort as usize + 1];
            setups.push(base);
        }
        (Owner::Track, _) if is_filter(id) => {
            for filter in FilterType::ALL {
                let mut with = base.clone();
                let track = &mut with.song.tracks[0];
                track.filter = filter;
                track.cutoff = 0x90;
                track.resonance = 0x60;
                with.name = format!("{} ({})", base.name, filter.name());
                setups.push(with);
            }
        }
        (Owner::Track, _) if is_mix(id) => {
            setups.push(base.clone());
            // The same on a group, on return A, sent to, and on the master.
            for kind in [TrackKind::Group(1), TrackKind::ReturnA, TrackKind::Master] {
                let mut with = base.clone();
                with.song.tracks[0].group = Some(1);
                with.song.tracks[0].send_a = 0xC0;
                with.track = with.song.fixed_track(kind).unwrap();
                with.name = format!("{} on {kind:?}", base.name);
                setups.push(with);
            }
        }
        (Owner::Mod(_), at) => {
            // The second slot as an LFO on the cutoff, the first shaping the notes.
            let slot = &mut base.song.tracks[0].mods[1];
            slot.kind = ModKind::Lfo;
            slot.destination = Some(SettingId::CUT);
            slot.depth = 40;
            base.song.tracks[0].cutoff = 0x90;
            base.id = SettingId::modulator(1, at).unwrap();
            setups.push(base);
        }
        (Owner::ModOwn(_), at) => {
            // The second slot, as each type that has the setting, on the cutoff, with a note
            // every half second to start what's struck.
            for kind in ModKind::ALL {
                let mut with = base.clone();
                with.song.tracks[0].phrases.insert(0, rows(4, 16));
                let slot = &mut with.song.tracks[0].mods[1];
                slot.kind = kind;
                if slot.own_value(at).is_none() {
                    continue;
                }
                slot.destination = Some(SettingId::CUT);
                slot.depth = 40;
                with.song.tracks[0].cutoff = 0x90;
                with.id = SettingId::mod_own(1, at).unwrap();
                with.name = format!("{} ({kind:?})", base.name);
                setups.push(with);
            }
        }
        (Owner::Macro(_), _) => {
            // The second macro, turning the cutoff, moved by the first.
            base.song.tracks[0].cutoff = 0x90;
            base.song.tracks[0].macros[1]
                .maps
                .push(map(SettingId::CUT, 0x4000, 0xC000));
            base.id = SettingId::macro_at(1).unwrap();
            setups.push(base);
        }
        _ => setups.push(base),
    }
    setups
}

/// The track's filter's settings, which are moved under each type.
fn is_filter(id: SettingId) -> bool {
    [
        SettingId::CUT,
        SettingId::RES,
        SettingId::FILTER_MODE,
        SettingId::DRIVE,
        SettingId::PUNCH,
        SettingId::SAFE,
        SettingId::KEY_TRACK,
    ]
    .contains(&id)
}

/// The mix's settings, which are moved on a group, a return and the master too.
fn is_mix(id: SettingId) -> bool {
    [
        SettingId::VOL,
        SettingId::LEVEL,
        SettingId::PAN,
        SettingId::SEND_A,
        SettingId::SEND_B,
    ]
    .contains(&id)
}

fn map(id: SettingId, min: u16, max: u16) -> MacroMap {
    MacroMap {
        target: MacroTarget::Setting(id),
        min,
        max,
        curve: 0,
        s: 0,
        zone: Zone::WHOLE,
        member: None,
    }
}

/// How a render moves its setting.
#[derive(Clone, Copy, PartialEq)]
enum Moves {
    /// Held with the macro at this value.
    HeldAt(u16),
    /// To `a` and `b` in turn, a block each.
    Jumping,
}

/// What comes out, with the setup's macro turned by a new version every block once the sound has
/// settled, as `moves` says. A held render gets its new versions too, so all that differs is the
/// value.
fn render(setup: &Setup, moves: Moves, pool: &Arc<SamplePool>) -> Vec<[f32; 2]> {
    let mut song = setup.song.clone();
    let turn = |song: &mut Song, value: u16| {
        song.tracks[setup.track].macros[0].value = value;
    };
    song.tracks[setup.track].macros[0] = Macro {
        name: None,
        value: 0,
        maps: vec![map(setup.id, setup.a, setup.b)],
    };
    if let Moves::HeldAt(value) = moves {
        turn(&mut song, value);
    }
    let mut version = Arc::new(Published::new(Arc::new(song.clone()), Arc::clone(pool)));
    let mut engine = Engine::new(RATE, Arc::clone(&version));
    engine.play_from(0);
    let mut out = vec![[0.0_f32; 2]; SETTLE + MOVING];
    let mut block = [0.0_f32; BLOCK * 2];
    for (index, frames) in out.chunks_mut(BLOCK).enumerate() {
        if index * BLOCK >= SETTLE {
            let value = match moves {
                Moves::HeldAt(value) => value,
                Moves::Jumping => (index % 2) as u16 * 0xFF00,
            };
            turn(&mut song, value);
            version = Arc::new(Published::after(
                Arc::new(song.clone()),
                Arc::clone(pool),
                Some(&version),
            ));
            engine.swap(Arc::clone(&version));
        }
        engine.process(&mut block[..frames.len() * 2]);
        for (frame, pair) in frames.iter_mut().zip(block.chunks(2)) {
            *frame = [pair[0], pair[1]];
        }
    }
    out
}

/// How far each frame moved from the last, the further of its sides.
fn moves(out: &[[f32; 2]]) -> Vec<f32> {
    let mut moved = vec![0.0; out.len()];
    for at in 1..out.len() {
        moved[at] = (out[at][0] - out[at - 1][0])
            .abs()
            .max((out[at][1] - out[at - 1][1]).abs());
    }
    moved
}

/// The worst frame of a jumping sound: how many times further it moved than the sound's own
/// movement, where, and the two movements.
#[derive(Debug, Default)]
struct Worst {
    ratio: f32,
    at: usize,
    moved: f32,
    own: f32,
}

/// The worst frame from `from` on of a jumping sound, against the same held still and against
/// itself around each frame.
fn worst(held: &[Vec<[f32; 2]>], jumping: &[[f32; 2]], from: usize) -> Worst {
    let held: Vec<Vec<f32>> = held.iter().map(|out| moves(out)).collect();
    let jumped = moves(jumping);
    let mut worst = Worst::default();
    for at in from..jumping.len() {
        let around = at.saturating_sub(AROUND)..(at + AROUND).min(jumping.len());
        let still = held
            .iter()
            .flat_map(|moves| &moves[around.clone()])
            .fold(0.0_f32, |most, &m| most.max(m));
        let near = (at.saturating_sub(NEAR)..at.saturating_sub(1))
            .chain((at + 2)..(at + NEAR + 1).min(jumping.len()))
            .map(|near| jumped[near])
            .fold(0.0_f32, f32::max);
        let own = still.max(near);
        let ratio = jumped[at] / (own + FLOOR);
        if ratio > worst.ratio || ratio.is_nan() {
            worst = Worst {
                ratio,
                at: at - from,
                moved: jumped[at],
                own,
            };
        }
    }
    worst
}

/// What one setup did: its worst frame, and whether the setting is heard there at all.
struct Measured {
    worst: Worst,
    heard: bool,
}

fn measure(setup: &Setup, pool: &Arc<SamplePool>) -> Measured {
    let held: Vec<_> = [0, 0x8000, 0xFF00]
        .map(|value| render(setup, Moves::HeldAt(value), pool))
        .into();
    let jumping = render(setup, Moves::Jumping, pool);
    Measured {
        worst: worst(&held, &jumping, SETTLE),
        heard: held[0][SETTLE..] != held[2][SETTLE..],
    }
}

/// Measure many setups on every core.
fn measure_all(setups: Vec<Setup>) -> Vec<(Setup, Measured)> {
    let pool = pool();
    let threads = std::thread::available_parallelism().map_or(4, usize::from);
    let chunk = setups.len().div_ceil(threads).max(1);
    let mut setups = setups;
    let mut handles = Vec::new();
    while !setups.is_empty() {
        let rest = setups.split_off(chunk.min(setups.len()));
        let mine = std::mem::replace(&mut setups, rest);
        let pool = Arc::clone(&pool);
        handles.push(std::thread::spawn(move || {
            mine.into_iter()
                .map(|setup| {
                    let measured = measure(&setup, &pool);
                    (setup, measured)
                })
                .collect::<Vec<_>>()
        }));
    }
    handles
        .into_iter()
        .flat_map(|handle| handle.join().unwrap())
        .collect()
}

/// Every setting of these owners that must glide does: each setup's worst frame within [`MOST`],
/// and the setting heard in one setup at least, or the test proves nothing. A setup stands for its
/// setting by its owner's name and its place, as a mod slot's are moved on the second slot.
fn check(owners: impl Fn(&Owner) -> bool) {
    let ids: Vec<SettingId> = each_setting()
        .into_iter()
        .filter(|id| owners(&id.owner().0))
        .filter(|&id| !matches!(verdict(id), Verdict::Steps(_)))
        .collect();
    let setups: Vec<Setup> = ids.iter().flat_map(|&id| setups(id)).collect();
    let measured = measure_all(setups);
    let mut failures = Vec::new();
    for &id in &ids {
        let mine: Vec<_> = measured
            .iter()
            .filter(|(setup, _)| {
                setup.id.owner().1 == id.owner().1 && owner_name(setup.id) == owner_name(id)
            })
            .collect();
        if !mine.iter().any(|(_, measured)| measured.heard) {
            failures.push(format!(
                "{} {}: not heard; give it a CONTEXT or a reason to step",
                owner_name(id),
                id.entry().key
            ));
        }
        for (setup, measured) in mine {
            let worst = &measured.worst;
            if worst.ratio > MOST || worst.ratio.is_nan() {
                failures.push(format!(
                    "{}: a frame {} in moved {:.4}, {:.1} times the sound's own {:.4}",
                    setup.name, worst.at, worst.moved, worst.ratio, worst.own
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn every_setting_is_in_the_table_once() {
    let wrong: BTreeSet<String> = SettingId::all()
        .filter(|&id| verdicts(id).len() != 1)
        .map(|id| format!("{} {}", owner_name(id), id.entry().key))
        .collect();
    assert!(wrong.is_empty(), "not in the table once: {wrong:#?}");
}

#[test]
fn the_table_names_only_settings_there_are() {
    let there: BTreeSet<(String, &str)> = SettingId::all()
        .map(|id| (owner_name(id), id.entry().key))
        .collect();
    let named = TABLE.iter().flat_map(|owned| {
        let keys = owned.glides.split_whitespace();
        let keys = keys.chain(owned.steps.iter().map(|(key, _)| *key));
        keys.map(|key| (owned.owner.to_string(), key))
    });
    let unknown: Vec<_> = named.filter(|named| !there.contains(named)).collect();
    assert!(unknown.is_empty(), "no such settings: {unknown:?}");
    let valued = VALUES.iter().map(|(owner, key, _, _)| (owner, key));
    for (owner, key) in CONTEXT
        .iter()
        .map(|(owner, key, _)| (owner, key))
        .chain(valued)
    {
        assert!(
            there.contains(&(owner.to_string(), key)),
            "no such setting {owner} {key}"
        );
    }
}

#[test]
fn the_measure_finds_a_step_and_passes_a_glide() {
    let sine = |frame: usize, level: f32| {
        let s = level * (frame as f32 / RATE as f32 * 220.0 * std::f32::consts::TAU).sin();
        [s, s]
    };
    let frames = RATE as usize / 4;
    let held: Vec<Vec<[f32; 2]>> = [0.25, 0.5]
        .map(|level| (0..frames).map(|at| sine(at, level)).collect())
        .into();
    // The level stepping between the two every block.
    let stepped: Vec<_> = (0..frames)
        .map(|at| {
            sine(
                at,
                if (at / BLOCK).is_multiple_of(2) {
                    0.25
                } else {
                    0.5
                },
            )
        })
        .collect();
    // The same gliding there over 10 ms.
    let mut level = 0.25;
    let glided: Vec<_> = (0..frames)
        .map(|at| {
            let to = if (at / BLOCK).is_multiple_of(2) {
                0.25
            } else {
                0.5
            };
            level += (to - level) * 0.002;
            sine(at, level)
        })
        .collect();
    assert!(worst(&held, &stepped, 0).ratio > 3.0 * MOST);
    assert!(worst(&held, &glided, 0).ratio < 1.2);
}

#[test]
fn the_track_mix_filter_and_modulation_glide() {
    check(|owner| !matches!(owner, Owner::Voice(_) | Owner::Slot { .. } | Owner::Sampler));
}

#[test]
fn every_machine_glides() {
    check(|owner| matches!(owner, Owner::Voice(_) | Owner::Sampler));
}

#[test]
fn every_slot_effect_glides() {
    check(|owner| matches!(owner, Owner::Slot { .. }));
}

/// Two loud tones of their own, a fifth apart, on two tracks, overlapping throughout, for the
/// song's settings to be heard on.
fn two_tones() -> (Song, Arc<SamplePool>) {
    let frames = (0..RATE as usize * 40)
        .map(|at| {
            let time = at as f32 / RATE as f32;
            let low = 0.7 * (std::f32::consts::TAU * 220.0 * time).sin();
            let high = 0.7 * (std::f32::consts::TAU * 330.0 * time).sin();
            [low, high]
        })
        .collect();
    let mut pool = SamplePool::default();
    pool.insert("s", SampleData { frames });
    let mut song = Song::new(2);
    song.limiter = false;
    for track in 0..2 {
        song.sample_on(track, "s");
        song.tracks[track].phrases.insert(0, rows(64, 64));
    }
    // Each track plays one side of the sample, as each tone.
    song.tracks[0].pan = 0x00;
    song.tracks[1].pan = 0xFF;
    (song, Arc::new(pool))
}

/// A song setting put at one of its two values, or the other.
fn set_song(song: &mut Song, key: &str, second: bool) {
    match key {
        "limiter" => song.limiter = !second,
        "sum" => {
            song.summing = if second {
                Summing::Console
            } else {
                Summing::Plain
            };
        }
        _ => panic!("no song setting {key}"),
    }
}

/// What comes out with a song setting held at one value, or jumping between them every block,
/// a new version each block either way.
fn render_song(key: &str, held: Option<bool>) -> Vec<[f32; 2]> {
    let (mut song, pool) = two_tones();
    // Loud enough that the limiter has something to do.
    if key == "limiter" {
        song.tracks[0].level = 0xFF;
        song.tracks[1].level = 0xFF;
    }
    set_song(&mut song, key, held.unwrap_or(false));
    let mut version = Arc::new(Published::new(Arc::new(song.clone()), Arc::clone(&pool)));
    let mut engine = Engine::new(RATE, Arc::clone(&version));
    engine.play_from(0);
    let mut out = vec![[0.0_f32; 2]; SETTLE + MOVING];
    let mut block = [0.0_f32; BLOCK * 2];
    for (index, frames) in out.chunks_mut(BLOCK).enumerate() {
        if index * BLOCK >= SETTLE {
            set_song(&mut song, key, held.unwrap_or(index % 2 == 1));
            version = Arc::new(Published::after(
                Arc::new(song.clone()),
                Arc::clone(&pool),
                Some(&version),
            ));
            engine.swap(Arc::clone(&version));
        }
        engine.process(&mut block[..frames.len() * 2]);
        for (frame, pair) in frames.iter_mut().zip(block.chunks(2)) {
            *frame = [pair[0], pair[1]];
        }
    }
    out
}

/// How a song setting does jumping: its worst frame, and whether it's heard at all.
fn measure_song(key: &str) -> Measured {
    let held = [render_song(key, Some(false)), render_song(key, Some(true))];
    let jumping = render_song(key, None);
    Measured {
        worst: worst(&held, &jumping, SETTLE),
        heard: held[0][SETTLE..] != held[1][SETTLE..],
    }
}

/// Each of the song's settings in [`SONG`] is heard where the test plays it, so the table says
/// something of each, and one said to glide does.
#[test]
fn the_songs_settings_are_heard_and_those_that_glide_do() {
    for &(key, verdict) in SONG {
        let measured = measure_song(key);
        assert!(measured.heard, "{key} isn't heard");
        if let Verdict::Glides = verdict {
            assert!(measured.worst.ratio <= MOST, "{key}: {:?}", measured.worst);
        }
    }
}

/// Every setting, each setup, printed, those allowed to step too.
#[test]
#[ignore = "a report, run by hand"]
fn report() {
    for &(key, verdict) in SONG {
        let worst = measure_song(key).worst;
        println!(
            "{:8.2} at {:5} moved {:.4} own {:.4} | Song {key} | {verdict:?}",
            worst.ratio, worst.at, worst.moved, worst.own,
        );
    }
    let setups: Vec<Setup> = each_setting().into_iter().flat_map(setups).collect();
    let mut measured = measure_all(setups);
    measured.sort_by(|a, b| b.1.worst.ratio.total_cmp(&a.1.worst.ratio));
    for (setup, measured) in measured {
        let worst = &measured.worst;
        println!(
            "{:8.2} at {:5} moved {:.4} own {:.4} heard {:5} | {} | {}",
            worst.ratio,
            worst.at,
            worst.moved,
            worst.own,
            measured.heard,
            setup.name,
            match verdict(setup.id) {
                Verdict::Glides => "glides".to_string(),
                Verdict::Steps(why) => format!("steps: {why}"),
            },
        );
    }
}
