//! The effects that shape a sound's level: a compressor and a limiter.

use serde::{Deserialize, Serialize};

use crate::constants::UNITY_LEVEL;

use super::{
    Entry, GAIN_PARAM, Kind, MIX_PARAM, Mode, OFF_ON, Place, SOURCE_NAMES, Shown, Units, hex_param,
    place_of, places_of, source_track,
};

/// A compressor's character, each modelled on its own reference and tuned against it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CompressorType {
    /// Transparent and digital, with an exact ratio and knee, as Ableton's Compressor is.
    #[default]
    Clean,
    /// An SSL console's bus compressor, fitted to the one in Arturia's Bus FORCE: set ratios,
    /// attacks and releases, an automatic release, and its detector hearing what it's already
    /// turned down.
    Console,
    /// Ableton Live's Glue Compressor, another model of the same SSL, fitted to it: its own
    /// switches, a knee that softens as the ratio falls, and a limit on how far it turns down.
    Glue,
    /// A dbx 165A, fitted to Arturia's Comp VCA-65: an RMS detector, the "over easy" knee 31 dB
    /// wide, and an attack and a release that are rates, in dB a millisecond and dB a second.
    #[serde(rename = "VCA")]
    Vca,
    /// A UREI 1176, fitted to Arturia's Comp FET-76: its four ratios and all buttons in, a
    /// near-instant attack and a release that lets go of a short peak sooner than a long one.
    #[serde(rename = "FET")]
    Fet,
    /// A Neve 33609's diode bridge, fitted to Arturia's Comp DIODE-609: a grab at the threshold,
    /// a slow, soft attack, its recovery switch with its two automatic positions, and the even
    /// harmonics its half-wave detector puts on the bass.
    Diode,
    /// A Gates Sta-Level's variable-mu tube, fitted to Arturia's Comp TUBE-STA: the ratio grows
    /// with the level, its three recoveries, and its input transformer saturating on loud bass.
    Tube,
}

impl CompressorType {
    /// Every type, in the order `+` goes through them.
    pub const ALL: [Self; 7] = [
        Self::Clean,
        Self::Console,
        Self::Glue,
        Self::Vca,
        Self::Fet,
        Self::Diode,
        Self::Tube,
    ];
}

const COMPRESSOR_TYPE_NAMES: [&str; 7] =
    ["Clean", "Console", "Glue", "VCA", "FET", "Diode", "Tube"];

/// The console compressor's ratios, as its switch has them.
pub const CONSOLE_RATIOS: [f32; 3] = [2.0, 4.0, 10.0];
const CONSOLE_RATIO_NAMES: [&str; 3] = ["2:1", "4:1", "10:1"];
const CONSOLE_ATTACK_NAMES: [&str; 6] = ["0.1 ms", "0.3 ms", "1 ms", "3 ms", "10 ms", "30 ms"];
/// The console compressor's releases in ms, as its switch has them, before `Auto`.
pub const CONSOLE_RELEASES_MS: [f32; 4] = [100.0, 300.0, 600.0, 1200.0];
/// Where `Auto` is among the console compressor's releases: after the set times.
pub const CONSOLE_AUTO_RELEASE: u8 = CONSOLE_RELEASES_MS.len() as u8;
const CONSOLE_RELEASE_NAMES: [&str; 5] = ["0.1 s", "0.3 s", "0.6 s", "1.2 s", "Auto"];

/// Glue's ratios, attacks and releases, as Live shows its switches. Its attacks are in ms, and
/// its releases are named in seconds, as the SSL's are, though they don't take that long: what
/// each takes is the engine's.
pub const GLUE_RATIOS: [f32; 3] = [2.0, 4.0, 10.0];
const GLUE_RATIO_NAMES: [&str; 3] = ["2:1", "4:1", "10:1"];
pub(super) const GLUE_ATTACK_NAMES: [&str; 7] = [
    "0.01 ms", "0.1 ms", "0.3 ms", "1 ms", "3 ms", "10 ms", "30 ms",
];
const GLUE_RELEASE_NAMES: [&str; 7] =
    ["0.1 s", "0.2 s", "0.4 s", "0.6 s", "0.8 s", "1.2 s", "Auto"];
/// Where `Auto` is among Glue's releases: after the set ones.
pub const GLUE_AUTO_RELEASE: u8 = GLUE_RELEASE_NAMES.len() as u8 - 1;
/// The most Glue's `Range` lets it turn down, in dB, where it starts, as Live's does.
pub(crate) const MOST_RANGE_DB: f32 = 70.0;

/// Glue's `Range` in dB, for a value on the `00` to `FF` scale: from 0 dB, where it doesn't turn
/// down at all, to [`MOST_RANGE_DB`].
pub fn range_db(value: f32) -> f32 {
    value / 255.0 * MOST_RANGE_DB
}

/// The VCA type's attack, a rate in dB a millisecond: from [`VCA_FASTEST_ATTACK`] at `00` to a
/// hundredth of it at `FF`, evenly in ratio, as the dbx 165A's knob runs from fast to slow.
pub fn vca_attack_db_per_ms(value: f32) -> f32 {
    VCA_FASTEST_ATTACK * 0.01_f32.powf(value / 255.0)
}
/// The fastest the VCA type turns down, in dB a millisecond.
pub const VCA_FASTEST_ATTACK: f32 = 80.0;

/// The VCA type's release, a rate in dB a second: from [`VCA_FASTEST_RELEASE`] at `00` to
/// [`VCA_SLOWEST_RELEASE`] at `FF`, evenly in ratio, the 165A's whole knob as Comp VCA-65
/// measures.
pub fn vca_release_db_per_s(value: f32) -> f32 {
    VCA_FASTEST_RELEASE * (VCA_SLOWEST_RELEASE / VCA_FASTEST_RELEASE).powf(value / 255.0)
}
/// The fastest and slowest the VCA type lets go, in dB a second.
pub const VCA_FASTEST_RELEASE: f32 = 4000.0;
pub const VCA_SLOWEST_RELEASE: f32 = 16.0;

/// The FET type's ratio buttons, the last all four pressed at once.
const FET_RATIO_NAMES: [&str; 5] = ["4:1", "8:1", "12:1", "20:1", "All"];
/// The FET type's attacks and releases, its knobs' seven numbers from the fastest, 7, named by
/// how long Comp FET-76 takes at each to go 63% of the way: turning down, and letting go after
/// half a second's hold.
const FET_ATTACK_NAMES: [&str; 7] = [
    "0.9 ms", "1.4 ms", "1.8 ms", "2 ms", "3.9 ms", "5.2 ms", "7 ms",
];
const FET_RELEASE_NAMES: [&str; 7] = [
    "46 ms", "115 ms", "200 ms", "460 ms", "500 ms", "640 ms", "970 ms",
];
/// The diode type's ratio switch and its recovery, two of them automatic, as the 33609 has them.
const DIODE_RATIO_NAMES: [&str; 7] = ["1.1:1", "1.2:1", "1.5:1", "2:1", "3:1", "4:1", "6:1"];
const DIODE_RELEASE_NAMES: [&str; 6] = ["100 ms", "400 ms", "800 ms", "1.5 s", "A1", "A2"];
/// The tube type's recovery switch, as the Sta-Level has it, and Comp TUBE-STA's time knob.
const TUBE_RECOVERY_NAMES: [&str; 3] = ["Single", "Double", "Triple"];
/// Comp TUBE-STA's recovery time knob at 2, 4, 6 and 8, named by how long its `Single` recovery
/// takes to let go 63% of the way after a long hold at each; `Double` and `Triple` go sooner.
const TUBE_TIME_NAMES: [&str; 4] = ["1.4 s", "3.3 s", "3.8 s", "4.5 s"];
/// Where Comp TUBE-STA loads its time knob, at about 4.
const TUBE_DEFAULT_TIME: u8 = 1;

/// A compressor's threshold in dB, for a value on the `00` to `FF` scale: from -60 dB to 0 dB.
pub fn threshold_db(value: f32) -> f32 {
    value / 255.0 * 60.0 - 60.0
}

/// A compressor's ratio for a value on the `00` to `FF` scale: 1:1 at `00`, rising faster as it
/// goes, to 20:1 just below the top, and as hard as a limiter at `FF`.
pub fn ratio(value: f32) -> f32 {
    if value >= 255.0 {
        f32::INFINITY
    } else {
        1.0 + (value / 255.0).powi(2) * 19.0
    }
}

/// A compressor's attack in ms: from 0.1 ms at `00` to 100 ms at `FF`, evenly in ratio.
pub fn attack_ms(value: f32) -> f32 {
    0.1 * 1000_f32.powf(value / 255.0)
}

/// A compressor's release in ms: from 10 ms at `00` to a second at `FF`, evenly in ratio.
pub fn release_ms(value: f32) -> f32 {
    10.0 * 100_f32.powf(value / 255.0)
}

const COMPRESSOR_TYPE_PARAM: Entry = Entry {
    meaning: "its character: clean, two SSLs, a dbx, an 1176, a Neve or a tube",
    name: "Type",
    key: "type",
    // Choosing a type chooses a sound, so steps don't lock it.
    label: None,
    kind: Kind::Stepped {
        choices: &COMPRESSOR_TYPE_NAMES,
        wraps: true,
    },
    default: 0,
    place: Place::Type,
};
const SOURCE_PARAM: Entry = Entry {
    meaning: "what it listens to: its own sound, or another track to duck under",
    name: "Source",
    key: "source",
    // What it hears is part of how it's set up, so steps don't change it.
    label: None,
    kind: Kind::Stepped {
        choices: &SOURCE_NAMES,
        wraps: false,
    },
    default: 0,
    place: Place::Own,
};
const THRESHOLD_PARAM: Entry = hex_param(
    "Threshold",
    "threshold",
    "THRS",
    Compressor::DEFAULT.threshold,
)
.units(Units::Threshold)
.means("the level where it starts turning down");
const RATIO_PARAM: Entry = hex_param("Ratio", "ratio", "RTIO", Compressor::DEFAULT.ratio)
    .units(Units::Ratio)
    .means("how much it turns down what goes over the threshold");
const ATTACK_PARAM: Entry = hex_param("Attack", "attack", "ATK", Compressor::DEFAULT.attack)
    .units(Units::Attack)
    .means("how fast it turns down once the sound goes over");
const RELEASE_PARAM: Entry = hex_param("Release", "release", "REL", Compressor::DEFAULT.release)
    .units(Units::Release)
    .means("how fast it lets go once the sound falls back");
const AUTO_GAIN_PARAM: Entry = Entry {
    meaning: "makes up what it turns down, so it comes out as loud as it went in",
    name: "Auto",
    key: "auto",
    label: Some("AUTO"),
    kind: Kind::Stepped {
        choices: &OFF_ON,
        wraps: true,
    },
    default: 0,
    place: Place::Own,
};
/// Every type's makeup, from 0 dB at `00` to [`MOST_MAKEUP_DB`] at `FF`, on top of what `Auto`
/// gives back.
const MAKEUP_PARAM: Entry = hex_param("Makeup", "makeup", "MKUP", Compressor::DEFAULT.makeup)
    .units(Units::Makeup)
    .means("turns up what it's turned down, on top of Auto");
/// The bus type's switches, shown by the same names as the clean type's knobs. Their labels are
/// their own, as a slot's labels name one setting each.
const CONSOLE_RATIO_PARAM: Entry = Entry {
    meaning: "how much it turns down what goes over the threshold",
    name: "Ratio",
    key: "consoleratio",
    label: Some("CRTO"),
    kind: Kind::Stepped {
        choices: &CONSOLE_RATIO_NAMES,
        wraps: false,
    },
    default: Compressor::DEFAULT.console_ratio,
    place: Place::Own,
};
const CONSOLE_ATTACK_PARAM: Entry = Entry {
    meaning: "how fast it turns down once the sound goes over",
    name: "Attack",
    key: "consoleattack",
    label: Some("CATK"),
    kind: Kind::Stepped {
        choices: &CONSOLE_ATTACK_NAMES,
        wraps: false,
    },
    default: Compressor::DEFAULT.console_attack,
    place: Place::Own,
};
const CONSOLE_RELEASE_PARAM: Entry = Entry {
    meaning: "how fast it lets go; Auto lets go of short peaks fast, long ones slowly",
    name: "Release",
    key: "consolerelease",
    label: Some("CREL"),
    kind: Kind::Stepped {
        choices: &CONSOLE_RELEASE_NAMES,
        wraps: false,
    },
    default: Compressor::DEFAULT.console_release,
    place: Place::Own,
};
/// Glue's switches, shown by the same names again, with labels of their own.
const GLUE_RATIO_PARAM: Entry = Entry {
    meaning: "how much it turns down what goes over the threshold",
    name: "Ratio",
    key: "glueratio",
    label: Some("GRTO"),
    kind: Kind::Stepped {
        choices: &GLUE_RATIO_NAMES,
        wraps: false,
    },
    default: Compressor::DEFAULT.glue_ratio,
    place: Place::Own,
};
const GLUE_ATTACK_PARAM: Entry = Entry {
    meaning: "how fast it turns down once the sound goes over",
    name: "Attack",
    key: "glueattack",
    label: Some("GATK"),
    kind: Kind::Stepped {
        choices: &GLUE_ATTACK_NAMES,
        wraps: false,
    },
    default: Compressor::DEFAULT.glue_attack,
    place: Place::Own,
};
const GLUE_RELEASE_PARAM: Entry = Entry {
    meaning: "how fast it lets go; Auto lets go of short peaks fast, long ones slowly",
    name: "Release",
    key: "gluerelease",
    label: Some("GREL"),
    kind: Kind::Stepped {
        choices: &GLUE_RELEASE_NAMES,
        wraps: false,
    },
    default: Compressor::DEFAULT.glue_release,
    place: Place::Own,
};
/// Glue's `Range`, the most it turns down, from none at `00` to [`MOST_RANGE_DB`] at `FF`.
const RANGE_PARAM: Entry = hex_param("Range", "range", "RNGE", Compressor::DEFAULT.range)
    .units(Units::Range)
    .means("the most it turns down");
/// Glue's soft clip at the very end, after its makeup and its mix, as Live's `Peak Clip In` is:
/// off, as Live loads it, or on.
const PEAK_CLIP_PARAM: Entry = Entry {
    meaning: "soft clips what comes out, last, so it stays under -0.5 dB",
    name: "Peak Clip",
    key: "peakclip",
    label: Some("PCLP"),
    kind: Kind::Stepped {
        choices: &OFF_ON,
        wraps: true,
    },
    default: Compressor::DEFAULT.peak_clip,
    place: Place::Own,
};
/// The VCA type's attack and release, rates in dB a millisecond and a second.
const VCA_ATTACK_PARAM: Entry = hex_param(
    "Attack",
    "vcaattack",
    "VATK",
    Compressor::DEFAULT.vca_attack,
)
.units(Units::VcaAttack)
.means("how fast it turns down once the sound goes over, in dB a millisecond");
const VCA_RELEASE_PARAM: Entry = hex_param(
    "Release",
    "vcarelease",
    "VREL",
    Compressor::DEFAULT.vca_release,
)
.units(Units::VcaRelease)
.means("how fast it lets go once the sound falls back, in dB a second");
/// The FET type's buttons and knobs.
const FET_RATIO_PARAM: Entry = Entry {
    meaning: "how much it turns down what goes over; All is every button pressed in",
    name: "Ratio",
    key: "fetratio",
    label: Some("FRTO"),
    kind: Kind::Stepped {
        choices: &FET_RATIO_NAMES,
        wraps: false,
    },
    default: Compressor::DEFAULT.fet_ratio,
    place: Place::Own,
};
const FET_ATTACK_PARAM: Entry = Entry {
    meaning: "how fast it turns down once the sound goes over",
    name: "Attack",
    key: "fetattack",
    label: Some("FATK"),
    kind: Kind::Stepped {
        choices: &FET_ATTACK_NAMES,
        wraps: false,
    },
    default: Compressor::DEFAULT.fet_attack,
    place: Place::Own,
};
const FET_RELEASE_PARAM: Entry = Entry {
    meaning: "how fast it lets go after a long hold; a short peak goes sooner",
    name: "Release",
    key: "fetrelease",
    label: Some("FREL"),
    kind: Kind::Stepped {
        choices: &FET_RELEASE_NAMES,
        wraps: false,
    },
    default: Compressor::DEFAULT.fet_release,
    place: Place::Own,
};
/// The diode type's switches.
const DIODE_RATIO_PARAM: Entry = Entry {
    meaning: "how much it turns down what goes over the threshold",
    name: "Ratio",
    key: "dioderatio",
    label: Some("DRTO"),
    kind: Kind::Stepped {
        choices: &DIODE_RATIO_NAMES,
        wraps: false,
    },
    default: Compressor::DEFAULT.diode_ratio,
    place: Place::Own,
};
const DIODE_RELEASE_PARAM: Entry = Entry {
    meaning: "how fast it recovers; A1 and A2 let go of short peaks fast and long ones slowly",
    name: "Recovery",
    key: "dioderelease",
    label: Some("DREL"),
    kind: Kind::Stepped {
        choices: &DIODE_RELEASE_NAMES,
        wraps: false,
    },
    default: Compressor::DEFAULT.diode_release,
    place: Place::Own,
};
/// The tube type's recovery switch and time.
const TUBE_RECOVERY_PARAM: Entry = Entry {
    meaning: "how it recovers: Double and Triple let go of short peaks sooner",
    name: "Recovery",
    key: "tuberecovery",
    label: Some("TREC"),
    kind: Kind::Stepped {
        choices: &TUBE_RECOVERY_NAMES,
        wraps: false,
    },
    default: Compressor::DEFAULT.tube_recovery,
    place: Place::Own,
};
const TUBE_TIME_PARAM: Entry = Entry {
    meaning: "how long it takes to recover from a long hold",
    name: "Release",
    key: "tubetime",
    label: Some("TREL"),
    kind: Kind::Stepped {
        choices: &TUBE_TIME_NAMES,
        wraps: false,
    },
    default: Compressor::DEFAULT.tube_time,
    place: Place::Own,
};
/// A compressor's whole mix, which it starts at, for compressing in parallel when turned down.
const COMPRESSOR_MIX_PARAM: Entry = Entry {
    default: 0xFF,
    meaning: "how much is compressed; below FF the dry sound blends in, in parallel",
    ..MIX_PARAM
};
/// Every setting a compressor has in any of its types, in the order songs number them. Each type
/// shows only its own.
pub(crate) const COMPRESSOR_PARAMS: [Entry; 26] = [
    COMPRESSOR_TYPE_PARAM,
    SOURCE_PARAM,
    THRESHOLD_PARAM,
    RATIO_PARAM,
    ATTACK_PARAM,
    RELEASE_PARAM,
    CONSOLE_RATIO_PARAM,
    CONSOLE_ATTACK_PARAM,
    CONSOLE_RELEASE_PARAM,
    GLUE_RATIO_PARAM,
    GLUE_ATTACK_PARAM,
    GLUE_RELEASE_PARAM,
    RANGE_PARAM,
    AUTO_GAIN_PARAM,
    COMPRESSOR_MIX_PARAM,
    MAKEUP_PARAM,
    PEAK_CLIP_PARAM,
    VCA_ATTACK_PARAM,
    VCA_RELEASE_PARAM,
    FET_RATIO_PARAM,
    FET_ATTACK_PARAM,
    FET_RELEASE_PARAM,
    DIODE_RATIO_PARAM,
    DIODE_RELEASE_PARAM,
    TUBE_RECOVERY_PARAM,
    TUBE_TIME_PARAM,
];
/// `Clean`'s, in the order the page lists them: the type over what it hears, then the threshold
/// over the ratio, the attack over the release, and Auto over the mix, with the makeup last. On
/// the page its detector, its times and what comes out each have a column.
const CLEAN: Mode = Mode {
    shown: &places_of(
        &COMPRESSOR_PARAMS,
        [
            "type",
            "source",
            "threshold",
            "ratio",
            "attack",
            "release",
            "auto",
            "mix",
            "makeup",
        ],
    ),
    grid: Some(&[
        &["threshold", "ratio"],
        &["attack", "release", "source"],
        &["makeup", "auto"],
        &["mix"],
    ]),
};
/// `Console`'s: its switches in place of the clean type's knobs, and the rest as `Clean` has them.
const CONSOLE: Mode = Mode {
    shown: &places_of(
        &COMPRESSOR_PARAMS,
        [
            "type",
            "source",
            "threshold",
            "consoleratio",
            "consoleattack",
            "consolerelease",
            "auto",
            "mix",
            "makeup",
        ],
    ),
    grid: Some(&[
        &["threshold", "consoleratio"],
        &["consoleattack", "consolerelease", "source"],
        &["makeup", "auto"],
        &["mix"],
    ]),
};
/// `Glue`'s: its switches as `Console` has its own, and its `Range` over the makeup, so the rest
/// keep the places they have in the other types, then its `Peak Clip` in a column of its own, last
/// as it's last in what Glue does.
const GLUE: Mode = Mode {
    shown: &places_of(
        &COMPRESSOR_PARAMS,
        [
            "type",
            "source",
            "threshold",
            "glueratio",
            "glueattack",
            "gluerelease",
            "auto",
            "mix",
            "range",
            "makeup",
            "peakclip",
        ],
    ),
    grid: Some(&[
        &["threshold", "glueratio", "range"],
        &["glueattack", "gluerelease", "source"],
        &["makeup", "auto"],
        &["mix", "peakclip"],
    ]),
};
/// The VCA's: its rates in place of the clean type's times, and the rest as `Clean` has them.
const VCA: Mode = Mode {
    shown: &places_of(
        &COMPRESSOR_PARAMS,
        [
            "type",
            "source",
            "threshold",
            "ratio",
            "vcaattack",
            "vcarelease",
            "auto",
            "mix",
            "makeup",
        ],
    ),
    grid: Some(&[
        &["threshold", "ratio"],
        &["vcaattack", "vcarelease", "source"],
        &["makeup", "auto"],
        &["mix"],
    ]),
};
/// The FET's: its buttons and its two knobs.
const FET: Mode = Mode {
    shown: &places_of(
        &COMPRESSOR_PARAMS,
        [
            "type",
            "source",
            "threshold",
            "fetratio",
            "fetattack",
            "fetrelease",
            "auto",
            "mix",
            "makeup",
        ],
    ),
    grid: Some(&[
        &["threshold", "fetratio"],
        &["fetattack", "fetrelease", "source"],
        &["makeup", "auto"],
        &["mix"],
    ]),
};
/// The diode's: its ratio and recovery switches, and the clean type's attack in ms, as Comp
/// DIODE-609's attack knob is in ms.
const DIODE: Mode = Mode {
    shown: &places_of(
        &COMPRESSOR_PARAMS,
        [
            "type",
            "source",
            "threshold",
            "dioderatio",
            "attack",
            "dioderelease",
            "auto",
            "mix",
            "makeup",
        ],
    ),
    grid: Some(&[
        &["threshold", "dioderatio"],
        &["attack", "dioderelease", "source"],
        &["makeup", "auto"],
        &["mix"],
    ]),
};
/// The tube's: no ratio and no attack, as the Sta-Level has neither, only its recovery.
const TUBE: Mode = Mode {
    shown: &places_of(
        &COMPRESSOR_PARAMS,
        [
            "type",
            "source",
            "threshold",
            "tuberecovery",
            "tubetime",
            "auto",
            "mix",
            "makeup",
        ],
    ),
    grid: Some(&[
        &["threshold", "tuberecovery"],
        &["tubetime", "source"],
        &["makeup", "auto"],
        &["mix"],
    ]),
};
/// Each type's, in the order of [`CompressorType::ALL`].
pub(super) const COMPRESSOR_SHOWN: Shown = Shown::ByType {
    type_at: place_of(&COMPRESSOR_PARAMS, "type"),
    modes: &[CLEAN, CONSOLE, GLUE, VCA, FET, DIODE, TUBE],
};

/// The most a compressor's `Makeup` turns up what it's turned down, in dB, as a limiter's `Input`
/// turns up what goes in.
pub const MOST_MAKEUP_DB: f32 = 24.0;

/// A compressor's makeup in dB, for a value on the `00` to `FF` scale: from 0 dB to +24 dB.
pub fn makeup_db(value: f32) -> f32 {
    value / 255.0 * MOST_MAKEUP_DB
}

/// A compressor's settings. One a file doesn't have starts as new.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Compressor {
    /// Its character. Each type keeps its own settings, so changing type and back finds them as
    /// they were; those that mean the same in each are shared.
    pub kind: CompressorType,
    pub threshold: u8,
    /// `Clean`'s ratio, attack and release, on the `00` to `FF` scale.
    pub ratio: u8,
    pub attack: u8,
    pub release: u8,
    /// `Console`'s ratio, attack and release, each a place among its switch's.
    pub console_ratio: u8,
    pub console_attack: u8,
    pub console_release: u8,
    /// `Glue`'s, the same, and the most it turns down, from 0 dB at `00` to 70 dB at `FF`, as
    /// [`range_db`] has it.
    pub glue_ratio: u8,
    pub glue_attack: u8,
    pub glue_release: u8,
    pub range: u8,
    /// `1` for `Glue` to soft clip what comes out, after its makeup and its mix, to -0.5 dBFS.
    pub peak_clip: u8,
    /// `VCA`'s attack and release rates, on the `00` to `FF` scale, as
    /// [`vca_attack_db_per_ms`] and [`vca_release_db_per_s`] have them.
    pub vca_attack: u8,
    pub vca_release: u8,
    /// `FET`'s ratio button, and its attack and release, places among their choices, from the
    /// fastest.
    pub fet_ratio: u8,
    pub fet_attack: u8,
    pub fet_release: u8,
    /// `Diode`'s ratio and recovery, places among their switches'. Its attack is `attack`.
    pub diode_ratio: u8,
    pub diode_release: u8,
    /// `Tube`'s recovery switch and its time.
    pub tube_recovery: u8,
    pub tube_time: u8,
    /// What it hears: `0` for its own input, a track's number, or a return after the tracks.
    pub source: u8,
    /// `1` to make up by itself how much quieter it comes out than it went in, each measured over
    /// about a second, so it comes out as loud as it went in. Off for ducking, which shouldn't be louder unducked.
    pub auto: u8,
    /// From `00`, all dry, to `FF`, all compressed, for compressing in parallel.
    pub mix: u8,
    /// How much it turns up what it's turned down, before the mix and on top of `Auto`: from
    /// 0 dB at `00` to +24 dB at `FF`, as [`makeup_db`] has it.
    pub makeup: u8,
}

impl Default for Compressor {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl Compressor {
    /// As it starts: `Clean`, at -15 dB, about 3.7:1, a quick attack and a 100 ms release,
    /// hearing itself. `Console` starts at 4:1 with a 10 ms attack and `Auto` release, the G-bus's
    /// usual place on a drum bus, and `Glue` where Live loads it: 4:1, a 1 ms attack, a 0.6 s
    /// release, all of its range and no clip. The others start where their references load:
    /// `VCA` with its knobs at their middles, about 17 dB/ms and 550 dB/s; `FET` at 4:1 with both
    /// knobs on 4; `Diode` at 2:1 and 100 ms; and `Tube` on `Single`.
    pub const DEFAULT: Self = Self {
        kind: CompressorType::Clean,
        threshold: 0xC0,
        ratio: 0x60,
        attack: 0x55,
        release: 0x80,
        console_ratio: 1,
        console_attack: 4,
        console_release: CONSOLE_AUTO_RELEASE,
        glue_ratio: 1,
        glue_attack: 3,
        glue_release: 3,
        range: 0xFF,
        peak_clip: 0,
        vca_attack: 0x56,
        vca_release: 0x5B,
        fet_ratio: 0,
        fet_attack: 3,
        fet_release: 3,
        diode_ratio: 3,
        diode_release: 0,
        tube_recovery: 0,
        tube_time: TUBE_DEFAULT_TIME,
        source: 0,
        auto: 0,
        mix: 0xFF,
        makeup: 0,
    };

    /// The track it hears, by its place among the tracks, if not its own input. The returns come
    /// after the sound tracks, at `sounds` and the one after.
    pub fn source_track(self, sounds: usize) -> Option<usize> {
        source_track(self.source, sounds)
    }

    effect_settings! {
        kind: CompressorType,
        source,
        threshold,
        ratio,
        attack,
        release,
        console_ratio,
        console_attack,
        console_release,
        glue_ratio,
        glue_attack,
        glue_release,
        range,
        auto,
        mix,
        makeup,
        peak_clip,
        vca_attack,
        vca_release,
        fet_ratio,
        fet_attack,
        fet_release,
        diode_ratio,
        diode_release,
        tube_recovery,
        tube_time,
    }
}

/// How much a limiter's `Input` turns up what goes in at most, in dB.
pub(crate) const MOST_INPUT_DB: f32 = 24.0;
/// How far below 0 dB a limiter's `Ceiling` goes.
pub(crate) const LOWEST_CEILING_DB: f32 = -24.0;

/// A limiter's drive in dB, for a value on the `00` to `FF` scale: from 0 dB to +24 dB.
pub fn input_db(value: f32) -> f32 {
    value / 255.0 * MOST_INPUT_DB
}

/// A limiter's ceiling in dB, for a value on the `00` to `FF` scale: from -24 dB to 0 dB.
pub fn ceiling_db(value: f32) -> f32 {
    LOWEST_CEILING_DB * (1.0 - value / 255.0)
}

/// A limiter's release in ms: from 1 ms at `00` to a second at `FF`, evenly in ratio, so `AA` is
/// 100 ms.
pub fn limit_release_ms(value: f32) -> f32 {
    1000_f32.powf(value / 255.0)
}

/// A limiter's, in the order the page shows them.
pub(crate) const LIMIT_PARAMS: [Entry; 5] = [
    hex_param("Input", "input", "INPT", Limiter::DEFAULT.input)
        .units(Units::Input)
        .means("turns up what goes in, to push it harder and louder"),
    hex_param("Ceiling", "ceiling", "CEIL", Limiter::DEFAULT.ceiling)
        .units(Units::Ceiling)
        .means("the most that comes out"),
    hex_param("Release", "release", "REL", Limiter::DEFAULT.release)
        .units(Units::LimitRelease)
        .means("how fast it lets go once a peak has passed"),
    Entry {
        default: 0xFF,
        meaning: "how much is limited; below FF the dry sound, as late, blends in",
        ..MIX_PARAM
    },
    GAIN_PARAM.means("turns what comes out up or down, after the ceiling, so it can go over"),
];

/// A look-ahead limiter's settings. One a file doesn't have starts as new.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Limiter {
    /// How much it turns up what goes in, from 0 dB at `00` to +24 dB at `FF`, to push it harder.
    pub input: u8,
    /// The most that comes out, from -24 dB at `00` to 0 dB at `FF`.
    pub ceiling: u8,
    /// How fast it lets go once a peak has passed.
    pub release: u8,
    /// From `00`, all dry, to `FF`, all limited. The dry sound is as late as the limited one.
    pub mix: u8,
    /// What comes out, on the level scale.
    pub gain: u8,
}

impl Default for Limiter {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl Limiter {
    /// As it starts: nothing added going in, a ceiling just under 0 dB at about -0.3 dB, and a
    /// 100 ms release.
    pub const DEFAULT: Self = Self {
        input: 0x00,
        ceiling: 0xFC,
        release: 0xAA,
        mix: 0xFF,
        gain: UNITY_LEVEL,
    };

    effect_settings! {
        input,
        ceiling,
        release,
        mix,
        gain,
    }
}
