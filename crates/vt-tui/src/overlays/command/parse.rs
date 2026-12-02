//! The `:` command line.

use std::path::PathBuf;
use vt_model::scale::{ScaleKind, parse_root};
use vt_model::summing::Summing;

use thiserror::Error;
use vt_engine::recorder::{DEFAULT_THRESHOLD, RecordQuantise};
use vt_model::bank::{MAX_CENTS, MAX_SLICES, MIN_NORMALIZE, MOST_PAN, MOST_STEPS, is_mark};
use vt_model::bloom::{MAX_BRANCHES, PATH_WORDS, Path};
use vt_model::constants::{MAX_GROUPS, MAX_LABEL_CHARS};
use vt_model::groove::{GrooveId, SWING_PERCENTS};
use vt_model::insert::INSERTS;
use vt_model::kit::MAX_TUNE;
use vt_model::label::{GROUP_NAME_CHARS, NAME_RULE, is_group_name, is_name};
use vt_model::lane::MOST_DIVISION;
use vt_model::order::Order;
use vt_model::recipe::{
    DEFAULT_TAIL_MS, FASTEST, MAX_CENTS as MAX_SHIFT_CENTS, MAX_SHIFT, MAX_TAIL_MS, Quality,
    SAME_SPEED, SLOWEST, StretchTo,
};
use vt_model::shape::MAX_MUTATION;
use vt_model::song::{LAUNCH_WORDS, Launch};
use vt_model::speed::Speed;

use crate::pages::sample::warping::{WARP_WORDS, WarpChange};
use crate::services::looping::LooperLine;
use crate::services::sampling::RecordWhat;
use crate::services::writing::{EXPORT_WORDS, ExportKind};
use vt_model::looper::LoopAction;

/// What `:preset` does: a sound preset for the cursor's track, or on the FX page an effect preset
/// for the slot under the cursor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PresetLine {
    /// List the presets folder's, to load one.
    Browse,
    /// Save it under a name, with folders before it, writing over one of that name only if forced.
    Save { name: String, force: bool },
    /// Load one by its name.
    Load(String),
}

/// `:preset`'s words.
pub(crate) const PRESET_WORDS: [&str; 2] = ["save", "load"];

/// Read `:preset`'s argument, or `:preset!`'s, which only saves.
fn preset(argument: &str, force: bool) -> Result<Line, LineError> {
    let (word, name) = argument
        .split_once(char::is_whitespace)
        .map_or((argument, ""), |(word, name)| (word, name.trim()));
    let line = match (word, name.is_empty()) {
        ("", _) if !force => PresetLine::Browse,
        ("save", false) => PresetLine::Save {
            name: name.to_owned(),
            force,
        },
        ("load", false) if !force => PresetLine::Load(name.to_owned()),
        _ => return Err(LineError::Preset),
    };
    Ok(Line::Preset(line))
}

/// `:kit save name`, or `:kit! save name`, which writes over a kit of that name; none if the
/// argument doesn't start with `save`, so `:kit` reads it as a kit.
fn kit_save(argument: &str, force: bool) -> Option<Result<Line, LineError>> {
    let name = match argument.split_once(char::is_whitespace) {
        Some((KIT_SAVE, name)) => name.trim(),
        None if argument == KIT_SAVE => "",
        _ => return None,
    };
    Some(if name.is_empty() {
        Err(LineError::KitSave)
    } else {
        Ok(Line::KitSave {
            name: name.to_owned(),
            force,
        })
    })
}

/// The word `:kit` saves the bank as a kit with.
pub(crate) const KIT_SAVE: &str = "save";

/// What `:patch` does, on the cursor's track.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PatchLine {
    /// List the presets folder's patches, to add one; `over` puts it over the last mod slots and
    /// macros where there are too few free, as `:patch!`.
    Browse { over: bool },
    /// Save the track's macros and what they move under a name, writing over a patch of that
    /// name only if forced.
    Save { name: String, force: bool },
    /// Add one by its name.
    Load { name: String, over: bool },
}

/// Read `:patch`'s argument, or `:patch!`'s, which writes over a patch saved or puts one loaded
/// over the last slots and macros.
fn patch(argument: &str, force: bool) -> Result<Line, LineError> {
    let (word, name) = argument
        .split_once(char::is_whitespace)
        .map_or((argument, ""), |(word, name)| (word, name.trim()));
    let line = match (word, name.is_empty()) {
        ("", _) => PatchLine::Browse { over: force },
        ("save", false) => PatchLine::Save {
            name: name.to_owned(),
            force,
        },
        ("load", false) => PatchLine::Load {
            name: name.to_owned(),
            over: force,
        },
        _ => return Err(LineError::Patch),
    };
    Ok(Line::Patch(line))
}

/// What `:snap` does with the version of the song held aside (decision 502).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Snap {
    /// Keep the current version aside, or swap with the one held.
    Swap,
    /// Keep the current version aside in place of the one held.
    Take,
    /// Let go of the one held.
    Drop,
}

/// The words `:snap` takes after it.
const SNAP_WORDS: [&str; 2] = ["take", "drop"];

/// A parsed command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    /// Save, or save to a new folder. With no folder yet, the explorer chooses one. Forced, it
    /// writes over a read-only song in its own folder.
    Write {
        path: Option<PathBuf>,
        force: bool,
    },
    /// Open a project, or choose one in the explorer. Forced, it throws away unsaved changes.
    Edit {
        path: Option<PathBuf>,
        force: bool,
    },
    Quit {
        force: bool,
    },
    /// Start a project, or choose where in the explorer. Forced, it throws away unsaved changes.
    New {
        path: Option<PathBuf>,
        force: bool,
    },
    /// Put a sample on this track, or browse a folder of them, or choose one in the explorer.
    Sample(Option<PathBuf>),
    /// Keep the current track's sample's edit as its file's default, in the defaults folder.
    SampleDefault,
    /// Point the current track's sample at another file, keeping its edits: this one, or one
    /// chosen in the explorer.
    SampleLocate(Option<PathBuf>),
    /// List every file the song plays that's missing, or, with a folder, look through it and
    /// every folder in it for them all by their content (decision 500).
    SampleMissing(Option<PathBuf>),
    /// Change where the sample this track plays starts, ends or loops, or how it plays.
    SampleChange(SampleChange),
    /// Slice the sample this track plays, or change how one of its slices plays, within a range of
    /// it or all of it.
    Slice(SliceChange, Option<SliceRange>),
    /// Name a slice of the sample this track plays with a letter: one by its number, or the one
    /// here.
    Mark {
        letter: char,
        slice: Option<u8>,
    },
    /// List the letters naming slices of the sample this track plays.
    Marks,
    /// Put warp markers on the sample this track plays, take its feel as a groove, snap them or
    /// clear them (#290).
    Warp(WarpChange),
    /// Take these letters off the slices of the sample this track plays, or every letter.
    DelMarks(Option<Vec<char>>),
    /// Make a kit's sounds the ones to choose from, by name or path, or choose a kit.
    Kit(Option<PathBuf>),
    /// Save the bank's entries, with their edits, as a kit of this name in the first kit folder,
    /// writing over one of that name only if forced.
    KitSave {
        name: String,
        force: bool,
    },
    /// List the bank, to choose what this track plays.
    Bank,
    /// Remove the bank's samples nothing plays.
    BankClean,
    /// Copy the sample this track plays into the bank's first free number, over the same files,
    /// and have the track play the copy.
    BankDup,
    /// Bring this track's sample to a peak level, in hundredths of a dBFS, or stop normalising it.
    Normalize(Option<i16>),
    /// Start and end this track's sample where its sound does.
    Trim,
    /// Freeze this track's sample through some of its slots, by place from 0, or every one
    /// holding an effect, with a tail in ms.
    Freeze {
        slots: Option<Vec<usize>>,
        tail_ms: u32,
    },
    /// Take this track's sample's last freeze away.
    Unfreeze,
    /// Stretch this track's sample to a speed or the song's tempo, or none to open the sample
    /// page's strip of its stretch and shift.
    Stretch(Option<StretchLine>),
    /// Shift this track's sample's pitch, or none to open the strip.
    Shift(Option<ShiftLine>),
    /// What this track's sample plays, as a new sample over a new file in `samples/`, keeping its
    /// settings, or with them printed in.
    Resample {
        print: bool,
    },
    /// Write what this track's sample plays into one new file in `samples/`, and play that.
    Bake,
    /// Write what this track's sample plays to a path outside the project, writing over a file
    /// there only if forced.
    Export {
        kind: ExportKind,
        path: Option<PathBuf>,
        force: bool,
    },
    /// List the files in `samples/` nothing refers to, or delete them, or the one named.
    Clean {
        delete: bool,
        name: Option<String>,
    },
    /// Record into a new sample: what, if it says, and when, if it says, else as set up last.
    Record {
        what: Option<RecordWhat>,
        quantise: Option<RecordQuantise>,
    },
    /// Stop the recording going on.
    RecordStop,
    /// Take the recording going on back.
    RecordCancel,
    /// Tell the cursor's track's Looper what to do, keep its loop, or clear it (#289).
    Looper(LooperLine),
    /// Put a kit's sounds on tracks, by name or path.
    KitTracks(PathBuf),
    /// Name this track, or clear its name.
    Name(Option<String>),
    /// Keep playing the section being edited, or go back to playing the song.
    Loop,
    Bpm(u32),
    /// Set the tempo from the current track's sample, so it plays at its own speed for as many
    /// steps as it lasts: grab tempo.
    GrabTempo,
    /// A loop's length.
    Len(usize),
    /// Give the cursor's FX column a lane, change its division, or none to follow the notes again.
    Lane(LaneLine),
    /// Play this phrase's rows in an order, or choose one from a list.
    Order(Option<Order>),
    /// Give this phrase a speed of its own, `Some(None)` to follow its track's again, or with
    /// nothing choose one from a list (decision 486).
    Speed(Option<Option<Speed>>),
    /// Grow branches from this phrase, after Qu-Bit's Bloom, with as many branches, as much
    /// mutation and the path given, or with none given choose a path from a list.
    Bloom {
        branches: Option<u8>,
        mutation: Option<u8>,
        path: Option<Path>,
    },
    TrackAdd(usize),
    TrackDel,
    /// Put tracks in a group, from 1 to `MAX_GROUPS`, or take them out of any: those numbered
    /// from the first to the last, counted from 1, or the cursor's.
    Group {
        group: Option<u8>,
        tracks: Option<(usize, usize)>,
    },
    /// Name the cursor's group, or the group the cursor's track is in, or clear its name.
    GroupName(Option<String>),
    Mute,
    Solo,
    Double,
    /// Apply the live generator under the cursor.
    GenApply,
    SetSkip(u32),
    SetLimiter(bool),
    /// How the master sums what reaches it.
    SetSumming(Summing),
    /// Make the song read-only, so `:w` to its own folder refuses, or let it be written again.
    ReadOnly(bool),
    SetScale(ScaleKind),
    SetRoot(u8),
    ScaleOn(bool),
    /// Choose a kind of scale from a list.
    PickScale,
    /// Move this phrase's notes to the nearest in the scale.
    FitToScale,
    Seed(u64),
    /// A new seed at random.
    RollSeed,
    /// `:snap`: keep this version of the song aside, or swap with the one kept (decision 502).
    Snap(Snap),
    /// The groove every track plays with unless it has its own.
    Groove(GrooveId),
    /// Choose the project's groove from a list, or the track's.
    PickGroove {
        track: bool,
    },
    Chain(u32),
    /// Render the loop, into a file the explorer chooses the folder of if there's no path.
    Render {
        path: Option<PathBuf>,
        rows: Option<usize>,
        tail: bool,
        /// Write one file per group, and per track in none, into the path, as a folder.
        stems: bool,
        /// Write the stems of each track instead, those in groups too.
        each_track: bool,
    },
    /// This track's own groove, or none to follow the project's.
    TrackGroove(Option<GrooveId>),
    TrackLevel(u8),
    /// Name the macro under the cursor, or with nothing give it back its first mapping's name.
    MacroName(String),
    /// Browse, save or load a preset for what's under the cursor.
    Preset(PresetLine),
    /// Browse, save or add a patch on the cursor's track.
    Patch(PatchLine),
    Reset(Option<usize>),
    /// Set when launched chains start, or show it.
    Launch(Option<Launch>),
    /// Label the chain under the cursor, or clear its label.
    Label(Option<String>),
}

/// A change to the sample the current track plays, its bank entry, from `:sample` and a word.
/// Times are in microseconds, so a line compares exactly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SampleChange {
    /// Where it starts.
    Start(u64),
    /// Where it ends, or none for the file's end.
    End(Option<u64>),
    /// Its loop's start and end and its crossfade, or none.
    Loop(Option<(u64, u64, u64)>),
    /// Whether it plays reversed, or the other way to how it is.
    Reverse(Option<bool>),
    /// How long it fades in and out.
    Fade(u64, u64),
    /// Its gain, in hundredths of a dB.
    Gain(i32),
    /// Its tune, in semitones and cents.
    Tune(i8, i8),
    /// How many bars long it is, for `:slice beat` and `Play`'s `Tempo`, or none to go by the
    /// song's tempo.
    Bars(Option<u16>),
    /// How many of the song's steps it lasts, as `Bars` says in bars.
    Steps(Option<u32>),
}

/// The words `:sample` takes to change the track's sample, rather than a file to load.
pub(crate) const SAMPLE_WORDS: [&str; 12] = [
    "start", "end", "loop", "reverse", "fade", "gain", "tune", "bars", "steps", "default",
    "locate", "missing",
];

/// The most bars `:sample bars` takes.
pub(crate) const MOST_BARS: u16 = 256;

/// A change to the slices of the sample the current track plays, from `:slice`. A slice's own
/// setting that's none plays as the entry does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SliceChange {
    /// Cut it into this many slices of the same length, as `:slice 16` does.
    Even(usize),
    /// Take its slices away, so it plays as one.
    Clear,
    /// A slice at each sound's start, as its `Sens` finds them.
    Transients,
    /// A slice each note of this length, as `:slice beat 1/16` is a sixteenth, at the song's tempo
    /// or the sample's length in bars.
    Beat(u32),
    /// A slice at each sound after silence, for single hits recorded in a row.
    Silence,
    /// The slice's gain, in hundredths of a dB.
    Gain(Option<i32>),
    /// Its pan, from 50 to the left, below 0, to 50 to the right.
    Pan(Option<i8>),
    /// Its tune, in semitones.
    Tune(Option<i8>),
    /// Whether it plays reversed.
    Reverse(Option<bool>),
    /// How long it fades in and out, in microseconds.
    Fade(Option<(u64, u64)>),
}

/// The words `:slice` takes, beside a number of slices.
pub(crate) const SLICE_WORDS: [&str; 9] = [
    "clear",
    "transients",
    "beat",
    "silence",
    "gain",
    "pan",
    "tune",
    "reverse",
    "fade",
];

/// What `:slice beat` cuts by with no length: a sixteenth, a step.
pub(crate) const DEFAULT_BEAT: u32 = 16;

/// The shortest note `:slice beat` takes, as `1/128`.
pub(crate) const SHORTEST_BEAT: u32 = 128;

/// One end of a range of a sample's frames, as Vim's addresses name lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Address {
    /// `'a`: the slice a letter names.
    Mark(char),
    /// `'<` and `'>`: the first and last frame of the last selection.
    SelectionStart,
    SelectionEnd,
}

/// The frames a command acts on, as a range of lines before a Vim command: `%` for all of the
/// sample, or from one address to another, `'a,'b`, which is from one alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SliceRange {
    Whole,
    Between(Address, Address),
}

/// One address at the start of a text, and what follows it.
fn address(text: &str) -> Option<(Address, &str)> {
    let rest = text.strip_prefix('\'')?;
    let mut chars = rest.chars();
    let found = match chars.next()? {
        '<' => Address::SelectionStart,
        '>' => Address::SelectionEnd,
        letter if is_mark(letter) => Address::Mark(letter),
        _ => return None,
    };
    Some((found, chars.as_str()))
}

/// A command line's range, if it starts with one, as `'<,'>slice transients` does, and the rest of
/// it. It's an error if it starts as a range but isn't one.
pub(crate) fn split_range(text: &str) -> Result<(Option<SliceRange>, &str), LineError> {
    let text = text.trim_start();
    if let Some(rest) = text.strip_prefix('%') {
        return Ok((Some(SliceRange::Whole), rest.trim_start()));
    }
    if !text.starts_with('\'') {
        return Ok((None, text));
    }
    let (first, rest) = address(text).ok_or(LineError::Range)?;
    let (last, rest) = match rest.strip_prefix(',') {
        Some(rest) => address(rest).ok_or(LineError::Range)?,
        None => (first, rest),
    };
    Ok((Some(SliceRange::Between(first, last)), rest.trim_start()))
}

/// A note's length as `:slice beat` takes it: `1/16`, or `16`, a sixteenth.
fn note_length(text: &str) -> Option<u32> {
    let denominator = text.strip_prefix("1/").unwrap_or(text);
    denominator
        .parse::<u32>()
        .ok()
        .filter(|denominator| (1..=SHORTEST_BEAT).contains(denominator))
}

/// The most an entry's gain can be moved by `:sample gain`, in dB either way.
pub(crate) const MOST_SAMPLE_DB: f32 = 24.0;

/// A time as `:sample` takes it, in microseconds: seconds, as `1.5` or `1.5s`, or milliseconds,
/// as `250ms`.
fn time(text: &str) -> Option<u64> {
    let (number, scale) = match text.strip_suffix("ms") {
        Some(number) => (number, 1000.0),
        None => (text.strip_suffix('s').unwrap_or(text), 1_000_000.0),
    };
    let value: f64 = number.parse().ok()?;
    (value.is_finite() && value >= 0.0).then(|| (value * scale).round() as u64)
}

/// Read `:sample`'s arguments: a word and what it takes, or else a file to load.
fn sample(argument: &str) -> Result<Line, LineError> {
    let mut words = argument.split_whitespace();
    let word = words.next().unwrap_or("");
    if !SAMPLE_WORDS.contains(&word) {
        return Ok(Line::Sample(optional_path(argument)));
    }
    if word == "locate" {
        let file = argument.trim_start().strip_prefix("locate").unwrap_or("");
        return Ok(Line::SampleLocate(optional_path(file.trim())));
    }
    if word == "missing" {
        let folder = argument.trim_start().strip_prefix("missing").unwrap_or("");
        return Ok(Line::SampleMissing(optional_path(folder.trim())));
    }
    let rest: Vec<&str> = words.collect();
    if word == "default" {
        return match rest[..] {
            [] => Ok(Line::SampleDefault),
            _ => Err(LineError::SampleChange),
        };
    }
    let times = |texts: &[&str]| {
        texts
            .iter()
            .map(|text| time(text))
            .collect::<Option<Vec<_>>>()
    };
    let change = match (word, &rest[..]) {
        ("start", []) => Some(SampleChange::Start(0)),
        ("start", [at]) => time(at).map(SampleChange::Start),
        ("end", []) => Some(SampleChange::End(None)),
        ("end", [at]) => time(at).map(|at| SampleChange::End(Some(at))),
        ("loop", ["off"]) => Some(SampleChange::Loop(None)),
        ("loop", [_, _] | [_, _, _]) => times(&rest).map(|found| {
            SampleChange::Loop(Some((
                found[0],
                found[1],
                found.get(2).copied().unwrap_or(0),
            )))
        }),
        ("reverse", []) => Some(SampleChange::Reverse(None)),
        ("reverse", ["on"]) => Some(SampleChange::Reverse(Some(true))),
        ("reverse", ["off"]) => Some(SampleChange::Reverse(Some(false))),
        ("fade", [] | ["off"]) => Some(SampleChange::Fade(0, 0)),
        ("fade", [_, _]) => times(&rest).map(|found| SampleChange::Fade(found[0], found[1])),
        ("gain", [db]) => db
            .trim_end_matches("dB")
            .parse::<f32>()
            .ok()
            .filter(|db| db.abs() <= MOST_SAMPLE_DB)
            .map(|db| SampleChange::Gain((db * 100.0).round() as i32)),
        ("bars", ["off"]) => Some(SampleChange::Bars(None)),
        ("bars", [bars]) => bars
            .parse::<u16>()
            .ok()
            .filter(|bars| (1..=MOST_BARS).contains(bars))
            .map(|bars| SampleChange::Bars(Some(bars))),
        ("steps", ["off"]) => Some(SampleChange::Steps(None)),
        ("steps", [count]) => steps(count)
            .and_then(|steps| u32::try_from(steps).ok())
            .filter(|steps| (1..=MOST_STEPS).contains(steps))
            .map(|steps| SampleChange::Steps(Some(steps))),
        ("tune", [semitones] | [semitones, _]) => {
            let semitones = semitones.parse::<i8>().ok().filter(|s| s.abs() <= MAX_TUNE);
            let cents = match rest.get(1) {
                Some(cents) => cents.parse::<i8>().ok().filter(|c| c.abs() <= MAX_CENTS),
                None => Some(0),
            };
            semitones.zip(cents).map(|(s, c)| SampleChange::Tune(s, c))
        }
        _ => None,
    };
    change
        .map(Line::SampleChange)
        .ok_or(LineError::SampleChange)
}

/// Read `:mark`'s arguments: a letter, and a slice's number in hex, as `SLI` shows it, or nothing
/// for the slice here.
fn mark(argument: &str) -> Result<Line, LineError> {
    let (letter, slice) = match argument.split_whitespace().collect::<Vec<_>>()[..] {
        [letter] => (letter, None),
        [letter, slice] => (
            letter,
            Some(u8::from_str_radix(slice, 16).map_err(|_| LineError::Mark)?),
        ),
        _ => return Err(LineError::Mark),
    };
    let mut letters = letter.chars();
    match (letters.next(), letters.next()) {
        (Some(letter), None) if is_mark(letter) => Ok(Line::Mark { letter, slice }),
        _ => Err(LineError::Mark),
    }
}

/// Read `:delmarks`'s letters, as Vim's are: each alone, run together, or a range, `a-c`, with
/// spaces between or not.
fn delmarks(argument: &str) -> Result<Line, LineError> {
    let text: Vec<char> = argument.chars().filter(|c| !c.is_whitespace()).collect();
    let mut letters = Vec::new();
    let mut at = 0;
    while at < text.len() {
        let from = text[at];
        if !is_mark(from) {
            return Err(LineError::DelMarks);
        }
        match text.get(at + 1..at + 3) {
            Some(['-', to]) if is_mark(*to) && from <= *to => {
                letters.extend(from..=*to);
                at += 3;
            }
            Some(['-', _]) => return Err(LineError::DelMarks),
            _ => {
                letters.push(from);
                at += 1;
            }
        }
    }
    if letters.is_empty() {
        return Err(LineError::DelMarks);
    }
    letters.sort_unstable();
    letters.dedup();
    Ok(Line::DelMarks(Some(letters)))
}

/// Read `:slice`'s arguments: a number of slices, `clear`, or one of a slice's own settings and
/// its value, where no value plays it as the entry does.
fn slice(argument: &str) -> Result<Line, LineError> {
    let words: Vec<&str> = argument.split_whitespace().collect();
    let change = match &words[..] {
        [count] if steps(count).is_some() => steps(count)
            .filter(|count| *count <= MAX_SLICES)
            .map(SliceChange::Even),
        ["clear"] => Some(SliceChange::Clear),
        ["transients"] => Some(SliceChange::Transients),
        ["silence"] => Some(SliceChange::Silence),
        ["beat"] => Some(SliceChange::Beat(DEFAULT_BEAT)),
        ["beat", length] => note_length(length).map(SliceChange::Beat),
        ["gain"] => Some(SliceChange::Gain(None)),
        ["gain", db] => db
            .trim_end_matches("dB")
            .parse::<f32>()
            .ok()
            .filter(|db| db.abs() <= MOST_SAMPLE_DB)
            .map(|db| SliceChange::Gain(Some((db * 100.0).round() as i32))),
        ["pan"] => Some(SliceChange::Pan(None)),
        ["pan", pan] => pan
            .parse::<i8>()
            .ok()
            .filter(|pan| pan.abs() <= MOST_PAN)
            .map(|pan| SliceChange::Pan(Some(pan))),
        ["tune"] => Some(SliceChange::Tune(None)),
        ["tune", semitones] => semitones
            .parse::<i8>()
            .ok()
            .filter(|semitones| semitones.abs() <= MAX_TUNE)
            .map(|semitones| SliceChange::Tune(Some(semitones))),
        ["reverse"] => Some(SliceChange::Reverse(None)),
        ["reverse", "on"] => Some(SliceChange::Reverse(Some(true))),
        ["reverse", "off"] => Some(SliceChange::Reverse(Some(false))),
        ["fade"] => Some(SliceChange::Fade(None)),
        ["fade", "off"] => Some(SliceChange::Fade(Some((0, 0)))),
        ["fade", fade_in, fade_out] => time(fade_in)
            .zip(time(fade_out))
            .map(|fades| SliceChange::Fade(Some(fades))),
        _ => None,
    };
    change
        .map(|change| Line::Slice(change, None))
        .ok_or(LineError::Slice)
}

/// Why a command line was refused.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum LineError {
    #[error("unknown command: {0}")]
    Unknown(String),
    #[error(
        ":name takes {NAME_RULE}, so a kit line can play it, or on a group 1 to {GROUP_NAME_CHARS} letters or digits, or nothing to clear it"
    )]
    Name,
    #[error(":bpm takes a number from 20 to 400, or sample for the track's sample's own tempo")]
    Bpm,
    #[error(":len takes a number of steps, 1 or more, with 0x for hex: 0x10")]
    Len,
    #[error(
        ":lane takes a number of rows, 1 or more, with how many steps each lasts after a slash, 1 to {MOST_DIVISION}, as 4/2 or /3, or nothing to follow the notes again"
    )]
    Lane,
    #[error(":gen takes apply, to apply the live column under the cursor")]
    Gen,
    #[error(
        ":kit save name saves the bank as a kit in the first kit folder, and :kit! save name writes over one"
    )]
    KitSave,
    #[error(
        ":preset lists the presets, :preset save name saves one, :preset load name loads one, and :preset! save name writes over one"
    )]
    Preset,
    #[error(
        ":patch lists the patches, :patch save name saves the track's macros and what they move, :patch load name adds one, and :patch! puts one over the last slots and macros, or writes over one saved"
    )]
    Patch,
    #[error(
        ":speed takes a note division, 1/32 to 1/1 with the triplets and dotted ones, -- or off to follow the track's Speed, or nothing to choose"
    )]
    Speed,
    #[error(
        ":order takes forward, reverse, up-down, up-down-inc, down-up, down-up-inc, odd-even, hopscotch, converge, diverge, growing, shrinking, pedal, brownian, shuffle, quasi-random, random, shuffle or random and beat or bar, jump and how many rows on 2 to 16, arp and how many rows a run takes 2 to 16 and how far on each starts 1 to 16, snake and a snake or its number 1 to 8, or cartesian and its X and Y rates 1 to 16 with X and Y lengths 1 to 8, the numbers if you like, or nothing to choose"
    )]
    Order,
    #[error(
        ":bloom takes a number of branches from 1 to {MAX_BRANCHES}, then a mutation from 0 to {MAX_MUTATION}, and a path: forward, trunk, pendulum, ping-pong or shuffle"
    )]
    Bloom,
    #[error(":bank takes clean or dup, or nothing to list the bank")]
    Bank,
    #[error(
        ":sample takes a file, or start, end, loop from to [crossfade] or off, reverse, fade in out, gain dB, tune st [ct], bars n or steps n or off, with times as 1.5 or 250ms"
    )]
    SampleChange,
    #[error(
        ":slice takes a number of slices up to 256, clear, transients, beat 1/16, silence, or gain dB, pan -50 to 50, tune st, reverse on or off, or fade in out, each alone to play as the sample"
    )]
    Slice,
    #[error(
        ":mark takes a letter, a to z, and a slice's number in hex, or none for the slice here"
    )]
    Mark,
    #[error(
        ":warp takes sounds, groove, take and a groove of the project's own from 1 to 8 (1 alone), snap, clear or auto"
    )]
    Warp,
    #[error("A range is % or marks, as 'a,'b or '<,'>")]
    Range,
    #[error(":{0} takes no range: only :slice does")]
    NoRange(String),
    #[error(":delmarks takes letters, as a b, abc or a-c, and :delmarks! takes every one away")]
    DelMarks,
    #[error(":normalize takes a peak level in dBFS from -60 to 0, such as -0.3, or off")]
    Normalize,
    #[error(
        ":freeze takes the slots to freeze through, as 1 or 24, and a tail up to 60000 ms, as 1500ms"
    )]
    Freeze,
    #[error(
        ":stretch takes a speed from 0.25 to 4, as 0.8 or 1.25x, tempo or off, and fast, normal or high"
    )]
    Stretch,
    #[error(
        ":shift takes semitones from -24 to 24, as -5 or +7, cents as 10c, formant, and fast, normal or high, or off"
    )]
    Shift,
    #[error(":resample takes play, to print its settings in, or nothing")]
    Resample,
    #[error(":{0} takes nothing")]
    Alone(&'static str),
    #[error(":clean takes nothing, and :clean! a file's name in samples/ or nothing for every one")]
    Clean,
    #[error(
        ":record takes master, track, a track's number or input, and now, beat, bar or thr with a level in dBFS, or stop or cancel"
    )]
    Record,
    #[error(":looper takes rec, dub, play, stop, keep or clear, or nothing for what Space L does")]
    Looper,
    #[error(":track takes add [n] or del")]
    Track,
    #[error(
        ":group takes a group from 1 to {MAX_GROUPS} or off, then tracks, as 1-4, or none for this one"
    )]
    Group,
    #[error(":group name takes 1 to {GROUP_NAME_CHARS} letters or digits, or nothing to clear it")]
    GroupName,
    #[error(
        ":set takes skip=n, limiter=on or off, sum=plain or console, scale=dorian, on or off, root=d, or readonly or readwrite"
    )]
    Set,
    #[error(":scale takes fit, or nothing to choose from a list")]
    Scale,
    #[error(":chain takes a chain ID in hex")]
    Chain,
    #[error(":render takes a path, --rows n, --tail, --stems and --split")]
    Render,
    #[error(":seed takes a hex number, so 42 is 0x42, or nothing for a new one at random")]
    Seed,
    #[error(
        ":snap takes nothing to keep this version aside or swap with the one kept, take to keep this one in its place, or drop to let it go"
    )]
    Snap,
    #[error(":groove takes a groove's name, such as swing-66, or nothing to choose from a list")]
    Groove,
    #[error(":tgroove takes a groove's name, such as mpc-58, off, or nothing to choose")]
    TrackGroove,
    #[error(":swing takes 50, 52, 54, 56, 58, 60, 62, 64, 66 or 70, a swing groove's percent")]
    Swing,
    #[error(":tvol takes a level in hex, from 00 to FF")]
    TrackLevel,
    #[error(":reset takes a number of steps, 1 or more, with 0x for hex, or off")]
    Reset,
    #[error(":launch takes step, 1/4, 1/2, 1bar, 2bar, 4bar, 8bar, a number of steps, or chain")]
    Launch,
    #[error(":label takes up to 32 characters, or nothing to clear it")]
    Label,
}

/// Expand a leading `~/` using the home directory.
fn path(text: &str) -> PathBuf {
    crate::services::config::expand_home(text)
}

/// Read a tempo as thousandths of a BPM, so `137.63` is exact.
pub(crate) fn millibpm(text: &str) -> Option<u32> {
    let (whole, fraction) = text.split_once('.').unwrap_or((text, ""));
    if fraction.len() > 3 || (whole.is_empty() && fraction.is_empty()) {
        return None;
    }
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if !digits(whole) || !digits(fraction) {
        return None;
    }
    let whole: u32 = if whole.is_empty() {
        0
    } else {
        whole.parse().ok()?
    };
    let scaled: u32 = format!("{fraction:0<3}").parse().ok()?;
    whole.checked_mul(1000)?.checked_add(scaled)
}

/// Read a number of steps, 1 or more: decimal, or hex after `0x` as in Rust, since rows are numbered
/// in hex on screen.
/// What `:lane` asks for: none, to follow the notes again; or a lane of so many rows, each lasting
/// so many of the track's steps after a slash, as `4/2`, either left out to keep the lane's own,
/// as `/3`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaneLine {
    Off,
    Set {
        length: Option<usize>,
        division: Option<usize>,
    },
}

/// `:lane`'s argument.
fn lane(text: &str) -> Option<LaneLine> {
    if text.is_empty() {
        return Some(LaneLine::Off);
    }
    let (length, division) = match text.split_once('/') {
        Some((length, division)) => (length, Some(division)),
        None => (text, None),
    };
    let length = match length {
        "" if division.is_some() => None,
        _ => Some(steps(length)?),
    };
    let division = match division {
        Some(division) => Some(steps(division).filter(|steps| *steps <= MOST_DIVISION)?),
        None => None,
    };
    Some(LaneLine::Set { length, division })
}

fn steps(text: &str) -> Option<usize> {
    let parsed = match text.strip_prefix("0x") {
        Some(digits) => usize::from_str_radix(digits, 16).ok(),
        None => text.parse().ok(),
    };
    parsed.filter(|steps| *steps > 0)
}

/// The swing groove at a percent, which `:swing` is a shorthand for: 50 is straight.
pub(crate) fn swing(text: &str) -> Option<GrooveId> {
    let percent: u16 = text.trim_end_matches('%').parse().ok()?;
    debug_assert!(SWING_PERCENTS.contains(&66));
    GrooveId::swing(percent)
}

/// A groove's name as the command line writes it: lower case, with a hyphen for each space, so
/// `Swing 66` is `swing-66`.
pub(crate) fn groove_word(id: GrooveId) -> String {
    id.name().to_lowercase().replace(' ', "-")
}

/// Read `:group`'s arguments: a group or `off`, then the tracks, by their numbers as one or a
/// range, as `3` or `1-4`, or nothing for the cursor's.
fn group(argument: &str) -> Result<Line, LineError> {
    if let ["name", name @ ..] = &argument.split_whitespace().collect::<Vec<_>>()[..] {
        return match name {
            [] => Ok(Line::GroupName(None)),
            [name] if is_group_name(name) => Ok(Line::GroupName(Some(name.to_ascii_uppercase()))),
            _ => Err(LineError::GroupName),
        };
    }
    let mut words = argument.split_whitespace();
    let group = match words.next().ok_or(LineError::Group)? {
        "off" => None,
        number => Some(
            number
                .parse::<u8>()
                .ok()
                .filter(|group| (1..=MAX_GROUPS).contains(&usize::from(*group)))
                .ok_or(LineError::Group)?,
        ),
    };
    let number = |text: &str| text.parse::<usize>().ok().filter(|track| *track > 0);
    let tracks = match words.next() {
        None => None,
        Some(range) => {
            let (first, last) = range.split_once('-').unwrap_or((range, range));
            let (first, last) = number(first).zip(number(last)).ok_or(LineError::Group)?;
            Some((first.min(last), first.max(last)))
        }
    };
    if words.next().is_some() {
        return Err(LineError::Group);
    }
    Ok(Line::Group { group, tracks })
}

/// Read `:bloom`'s arguments, in any order: the first number the branches, the second the
/// mutation, and a path's word. With none, a path is chosen from a list.
fn bloom(argument: &str) -> Result<Line, LineError> {
    let (mut branches, mut mutation, mut path) = (None, None, None);
    for word in argument.split_whitespace() {
        match (word.parse::<u8>(), Path::named(word)) {
            (Ok(count), _) if branches.is_none() => {
                if !(1..=MAX_BRANCHES).contains(&count) {
                    return Err(LineError::Bloom);
                }
                branches = Some(count);
            }
            (Ok(changes), _) if mutation.is_none() && changes <= MAX_MUTATION => {
                mutation = Some(changes);
            }
            (_, Some(named)) if path.is_none() => path = Some(named),
            _ => return Err(LineError::Bloom),
        }
    }
    Ok(Line::Bloom {
        branches,
        mutation,
        path,
    })
}

/// `:render`'s flags, which its parser reads and completion finishes. `--split` renders stems of
/// each track rather than each group, so it means `--stems` too.
pub(crate) const RENDER_FLAGS: [&str; 4] = ["--rows", "--tail", "--stems", "--split"];

/// Read `:render`'s arguments. Anything that isn't a flag is the path, which can hold spaces.
fn render(argument: &str) -> Result<Line, LineError> {
    let [rows_flag, tail_flag, stems_flag, split_flag] = RENDER_FLAGS;
    let mut words = Vec::new();
    let mut rows = None;
    let mut tail = false;
    let mut stems = false;
    let mut each_track = false;
    let mut parts = argument.split_whitespace();
    while let Some(part) = parts.next() {
        if part == tail_flag {
            tail = true;
        } else if part == stems_flag {
            stems = true;
        } else if part == split_flag {
            stems = true;
            each_track = true;
        } else if part == rows_flag {
            let count = parts.next().and_then(|n| n.parse().ok());
            rows = Some(count.filter(|n| *n > 0).ok_or(LineError::Render)?);
        } else {
            words.push(part);
        }
    }
    Ok(Line::Render {
        path: (!words.is_empty()).then(|| path(&words.join(" "))),
        rows,
        tail,
        stems,
        each_track,
    })
}

/// What comes after a command's name, or after a `:set` key's `=`, which says what completion
/// finishes there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Takes {
    /// Nothing, or a number or text that nothing completes.
    Nothing,
    /// One of these words, or for some commands a number in their place.
    Words(&'static [&'static str]),
    /// A project's folder.
    Folder,
    /// A sample file.
    Sample,
    /// A WAV file, or a folder for stems, then `:render`'s flags.
    Render,
    /// `ot` or `slices`, then a WAV file, or a folder for slices.
    Export,
    /// A kit by name, from the kit folders, or by path, then `all`.
    Kit,
    /// One of [`SETTINGS`], as `key=value`.
    Setting,
    /// `on`, `off`, or a kind of scale.
    Scale,
    /// A root note.
    Root,
    /// A groove's name, and for some commands `off`.
    Groove { off: bool },
    /// An order's word, and after `snake` a snake's.
    Order,
    /// `:preset`'s word, then a preset's name.
    Preset,
    /// `:patch`'s word, then a patch's name.
    Patch,
}

/// The words `:speed` takes: `off`, for the track's speed, and each speed's name.
const SPEED_WORDS: [&str; 13] = [
    "off", "1/32", "1/16T", "1/16", "1/8T", "1/16D", "1/8", "1/4T", "1/8D", "1/4", "1/4D", "1/2",
    "1/1",
];

/// The words `:record` takes, beside a track's number.
/// What `:looper` takes.
const LOOPER_WORDS: &[&str] = &["rec", "dub", "play", "stop", "keep", "clear"];

/// `:looper`: an action for the cursor's track's Looper, keeping its loop or clearing it, or with
/// nothing, what `Space L` does next.
fn looper(argument: &str) -> Result<Line, LineError> {
    let line = match argument {
        "" => LooperLine::Next,
        "rec" | "record" => LooperLine::Do(LoopAction::Record),
        "dub" | "overdub" => LooperLine::Do(LoopAction::Overdub),
        "play" => LooperLine::Do(LoopAction::Play),
        "stop" => LooperLine::Do(LoopAction::Stop),
        "keep" => LooperLine::Keep,
        "clear" => LooperLine::Clear,
        _ => return Err(LineError::Looper),
    };
    Ok(Line::Looper(line))
}

const RECORD_WORDS: &[&str] = &[
    "master", "track", "input", "now", "beat", "bar", "thr", "stop", "cancel",
];

/// `:record`'s words, in any order: what to record and when, or `stop` or `cancel` alone.
fn record(argument: &str) -> Result<Line, LineError> {
    match argument {
        "stop" => return Ok(Line::RecordStop),
        "cancel" => return Ok(Line::RecordCancel),
        _ => {}
    }
    let (mut what, mut quantise) = (None, None);
    let mut words = argument.split_whitespace().peekable();
    while let Some(word) = words.next() {
        let (said_what, said_when) = match word {
            "master" => (Some(RecordWhat::Master), None),
            "track" => (Some(RecordWhat::ThisTrack), None),
            "input" => (Some(RecordWhat::Input), None),
            "now" => (None, Some(RecordQuantise::Now)),
            "beat" => (None, Some(RecordQuantise::Beat)),
            "bar" => (None, Some(RecordQuantise::Bar)),
            // The Digitakt's threshold, at a level in dBFS from -60 to 0 if one follows. A number
            // over 0 after it is a track's.
            "thr" => {
                let level = match words.peek().map(|next| next.parse::<i8>()) {
                    Some(Ok(level)) if level <= 0 => {
                        if level < -60 {
                            return Err(LineError::Record);
                        }
                        words.next();
                        level
                    }
                    _ => DEFAULT_THRESHOLD,
                };
                (None, Some(RecordQuantise::Threshold(level)))
            }
            number => match number.parse::<usize>() {
                Ok(number) => (Some(RecordWhat::Track(number)), None),
                Err(_) => return Err(LineError::Record),
            },
        };
        if said_what.is_some() && what.is_some() || said_when.is_some() && quantise.is_some() {
            return Err(LineError::Record);
        }
        what = what.or(said_what);
        quantise = quantise.or(said_when);
    }
    Ok(Line::Record { what, quantise })
}

/// `:export`'s argument: `ot` or `slices`, then a path, or a path alone for a WAV.
fn export(argument: &str, force: bool) -> Result<Line, LineError> {
    let [ot, slices] = EXPORT_WORDS;
    let (word, rest) = argument
        .split_once(char::is_whitespace)
        .map_or((argument, ""), |(word, rest)| (word, rest.trim()));
    let (kind, rest) = match word {
        word if word == ot => (ExportKind::Ot, rest),
        word if word == slices => (ExportKind::Slices, rest),
        _ => (ExportKind::Wav, argument),
    };
    Ok(Line::Export {
        kind,
        path: optional_path(rest),
        force,
    })
}

/// A command: its name, what it does, what it takes, and how its argument is read.
#[derive(Debug, Clone, Copy)]
pub struct Command {
    pub name: &'static str,
    pub meaning: &'static str,
    pub takes: Takes,
    /// Read the argument, already trimmed.
    parse: fn(&str) -> Result<Line, LineError>,
}

/// `:freeze`'s slots, as their numbers from 1 run together, `24`, and its tail, as `1500ms`, each
/// left out for every slot holding an effect and a tail of [`DEFAULT_TAIL_MS`].
fn freeze(argument: &str) -> Result<Line, LineError> {
    let mut slots = None;
    let mut tail_ms = DEFAULT_TAIL_MS;
    for word in argument.split_whitespace() {
        if let Some(ms) = word.strip_suffix("ms") {
            tail_ms = ms
                .parse::<u32>()
                .ok()
                .filter(|ms| *ms <= MAX_TAIL_MS)
                .ok_or(LineError::Freeze)?;
        } else if slots.is_none() {
            let mut chosen = Vec::new();
            for digit in word.chars() {
                let slot = digit
                    .to_digit(10)
                    .map(|slot| slot as usize)
                    .filter(|slot| (1..=INSERTS).contains(slot))
                    .ok_or(LineError::Freeze)?;
                if !chosen.contains(&(slot - 1)) {
                    chosen.push(slot - 1);
                }
            }
            slots = Some(chosen);
        } else {
            return Err(LineError::Freeze);
        }
    }
    Ok(Line::Freeze { slots, tail_ms })
}

/// What `:stretch` sets: a speed, the tempo, or off, and how carefully, each kept as it was if
/// it isn't said.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StretchLine {
    /// How fast it plays, none inside for its own speed, or none to keep it.
    pub to: Option<Option<StretchTo>>,
    pub quality: Option<Quality>,
}

/// What `:shift` sets: semitones and cents, the formants, and how carefully, each kept as it was
/// if it isn't said. A pitch said without `formant` lets the formants move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShiftLine {
    pub pitch: Option<(i8, i8)>,
    pub formant: Option<bool>,
    pub quality: Option<Quality>,
}

/// How carefully, as `:stretch` and `:shift` take it.
fn quality_word(word: &str) -> Option<Quality> {
    Quality::ALL
        .into_iter()
        .find(|quality| quality.name().eq_ignore_ascii_case(word))
}

/// The words `:stretch` and `:shift` complete.
const STRETCH_WORDS: &[&str] = &["tempo", "off", "fast", "normal", "high"];
const SHIFT_WORDS: &[&str] = &["formant", "off", "fast", "normal", "high"];

/// `:stretch`'s speed, `tempo` or `off`, and its quality, in any order, or nothing to open the
/// strip.
fn stretch(argument: &str) -> Result<Line, LineError> {
    if argument.is_empty() {
        return Ok(Line::Stretch(None));
    }
    let mut to = None;
    let mut quality = None;
    for word in argument.split_whitespace() {
        if let Some(found) = quality_word(word) {
            quality = Some(found);
            continue;
        }
        if to.is_some() {
            return Err(LineError::Stretch);
        }
        to = Some(match word {
            "tempo" => Some(StretchTo::Tempo),
            "off" => None,
            _ => {
                let speed: f64 = word
                    .strip_suffix('x')
                    .unwrap_or(word)
                    .parse()
                    .map_err(|_| LineError::Stretch)?;
                let thousandths = (speed * f64::from(SAME_SPEED)).round();
                if !(f64::from(SLOWEST)..=f64::from(FASTEST)).contains(&thousandths) {
                    return Err(LineError::Stretch);
                }
                Some(StretchTo::Speed(thousandths as u16))
                    .filter(|to| *to != StretchTo::Speed(SAME_SPEED))
            }
        });
    }
    if to.is_none() && quality.is_none() {
        return Err(LineError::Stretch);
    }
    Ok(Line::Stretch(Some(StretchLine { to, quality })))
}

/// `:shift`'s semitones, cents as `10c`, `formant` and its quality, in any order, `off`, or
/// nothing to open the strip.
fn shift(argument: &str) -> Result<Line, LineError> {
    if argument.is_empty() {
        return Ok(Line::Shift(None));
    }
    let (mut semitones, mut cents) = (None, None);
    let (mut formant, mut off, mut quality) = (false, false, None);
    for word in argument.split_whitespace() {
        if let Some(found) = quality_word(word) {
            quality = Some(found);
        } else if word == "formant" {
            formant = true;
        } else if word == "off" {
            off = true;
        } else if let Some(said) = word.strip_suffix('c') {
            cents = Some(
                said.parse::<i8>()
                    .ok()
                    .filter(|cents| cents.abs() <= MAX_SHIFT_CENTS)
                    .ok_or(LineError::Shift)?,
            );
        } else {
            semitones = Some(
                word.trim_start_matches('+')
                    .parse::<i8>()
                    .ok()
                    .filter(|semitones| semitones.abs() <= MAX_SHIFT)
                    .ok_or(LineError::Shift)?,
            );
        }
    }
    let pitch = match (off, semitones, cents) {
        (true, None, None) => Some((0, 0)),
        (true, _, _) => return Err(LineError::Shift),
        (false, None, None) => None,
        (false, semitones, cents) => Some((semitones.unwrap_or(0), cents.unwrap_or(0))),
    };
    let formant = match pitch {
        Some(_) => Some(formant),
        None => formant.then_some(true),
    };
    if pitch.is_none() && formant.is_none() && quality.is_none() {
        return Err(LineError::Shift);
    }
    Ok(Line::Shift(Some(ShiftLine {
        pitch,
        formant,
        quality,
    })))
}

/// A `:set` key: its name, what it sets, what its value is, and how the value is read.
#[derive(Debug, Clone, Copy)]
pub struct Setting {
    pub key: &'static str,
    pub meaning: &'static str,
    pub takes: Takes,
    parse: fn(&str) -> Option<Line>,
}

/// `on` and `off`, for settings that turn something on.
const ON_OFF: &[&str] = &["on", "off"];

/// How the master can sum, for `:set sum`.
const SUMS: &[&str] = &["plain", "console"];

/// Every `:set` key, which the parser reads and completion finishes.
pub const SETTINGS: [Setting; 5] = [
    Setting {
        key: "skip",
        meaning: "Steps the arrows jump in Insert",
        takes: Takes::Nothing,
        parse: |value| value.parse().ok().map(Line::SetSkip),
    },
    Setting {
        key: "limiter",
        meaning: "The limiter after the master's Level",
        takes: Takes::Words(ON_OFF),
        parse: |value| match value {
            "on" => Some(Line::SetLimiter(true)),
            "off" => Some(Line::SetLimiter(false)),
            _ => None,
        },
    },
    Setting {
        key: "sum",
        meaning: "How the master sums: plain or console",
        takes: Takes::Words(SUMS),
        parse: |value| match value {
            "plain" => Some(Line::SetSumming(Summing::Plain)),
            "console" => Some(Line::SetSumming(Summing::Console)),
            _ => None,
        },
    },
    Setting {
        key: "scale",
        meaning: "The kind of scale, or on or off",
        takes: Takes::Scale,
        parse: |value| match value {
            "on" => Some(Line::ScaleOn(true)),
            "off" => Some(Line::ScaleOn(false)),
            kind => ScaleKind::parse(kind).map(Line::SetScale),
        },
    },
    Setting {
        key: "root",
        meaning: "The scale's root note",
        takes: Takes::Root,
        parse: |value| parse_root(value).map(Line::SetRoot),
    },
];

/// A `:set` option switched on by its name and off by its opposite's, each with a short name that
/// does the same: `:set readonly` or `:set ro`, and `:set readwrite` or `:set rw`. Vim's `no`
/// before the name, `:set noro`, switches it off too, quietly, for Vim's hands.
#[derive(Debug, Clone, Copy)]
pub struct Switch {
    pub name: &'static str,
    pub short: &'static str,
    /// The opposite's name and short name, which switch it off.
    pub(crate) opposite: &'static str,
    pub(crate) opposite_short: &'static str,
    /// What switching it on and off does.
    pub on: &'static str,
    pub off: &'static str,
    line: fn(bool) -> Line,
}

impl Switch {
    /// What a word does with this option: `name` or `short` switch it on, and the opposite's
    /// names, or either of its own after `no`, off.
    fn read(&self, word: &str) -> Option<Line> {
        let named = |word: &str| word == self.name || word == self.short;
        if named(word) {
            Some((self.line)(true))
        } else if word == self.opposite
            || word == self.opposite_short
            || word.strip_prefix("no").is_some_and(named)
        {
            Some((self.line)(false))
        } else {
            None
        }
    }
}

/// Every option `:set` switches by name, which the parser reads and completion finishes.
pub(crate) const SWITCHES: [Switch; 1] = [Switch {
    name: "readonly",
    short: "ro",
    opposite: "readwrite",
    opposite_short: "rw",
    on: "Make the song read-only, so :w won't write over it",
    off: "Let :w write over the song again",
    line: Line::ReadOnly,
}];

/// A path that can be left out.
fn optional_path(argument: &str) -> Option<PathBuf> {
    (!argument.is_empty()).then(|| path(argument))
}

/// Every command, in the order completion lists them, which the parser reads and completion
/// finishes.
pub(crate) const COMMANDS: [Command; 64] = [
    Command {
        name: "w",
        meaning: "Save, or save to a new folder",
        takes: Takes::Folder,
        parse: |argument| {
            Ok(Line::Write {
                path: optional_path(argument),
                force: false,
            })
        },
    },
    Command {
        name: "w!",
        meaning: "Save, even over a read-only song",
        takes: Takes::Folder,
        parse: |argument| {
            Ok(Line::Write {
                path: optional_path(argument),
                force: true,
            })
        },
    },
    Command {
        name: "e",
        meaning: "Open a project",
        takes: Takes::Folder,
        parse: |argument| {
            Ok(Line::Edit {
                path: optional_path(argument),
                force: false,
            })
        },
    },
    Command {
        name: "e!",
        meaning: "Open a project and discard changes",
        takes: Takes::Folder,
        parse: |argument| {
            Ok(Line::Edit {
                path: optional_path(argument),
                force: true,
            })
        },
    },
    Command {
        name: "new",
        meaning: "Start a new project",
        takes: Takes::Folder,
        parse: |argument| {
            Ok(Line::New {
                path: optional_path(argument),
                force: false,
            })
        },
    },
    Command {
        name: "new!",
        meaning: "Start a new project and discard changes",
        takes: Takes::Folder,
        parse: |argument| {
            Ok(Line::New {
                path: optional_path(argument),
                force: true,
            })
        },
    },
    Command {
        name: "q",
        meaning: "Quit",
        takes: Takes::Nothing,
        parse: |_| Ok(Line::Quit { force: false }),
    },
    Command {
        name: "q!",
        meaning: "Quit and discard changes",
        takes: Takes::Nothing,
        parse: |_| Ok(Line::Quit { force: true }),
    },
    Command {
        name: "render",
        meaning: "Render the loop to a WAV",
        takes: Takes::Render,
        parse: render,
    },
    Command {
        name: "sample",
        meaning: "Load a sample on this track, or set where it starts, ends and loops",
        takes: Takes::Sample,
        parse: sample,
    },
    Command {
        name: "slice",
        meaning: "Slice this track's sample into so many, or clear, or set how a slice plays",
        takes: Takes::Words(&SLICE_WORDS),
        parse: slice,
    },
    Command {
        name: "mark",
        meaning: "Name a slice of this track's sample with a letter, a to z",
        takes: Takes::Nothing,
        parse: mark,
    },
    Command {
        name: "warp",
        meaning: "Warp this track's sample: markers by sounds, groove, take, snap or clear, or auto",
        takes: Takes::Words(&WARP_WORDS),
        parse: |argument| {
            let change = match argument.split_whitespace().collect::<Vec<_>>()[..] {
                ["sounds"] => WarpChange::Sounds,
                ["groove"] => WarpChange::Groove,
                ["take"] => WarpChange::Take(1),
                ["take", number] => WarpChange::Take(number.parse().map_err(|_| LineError::Warp)?),
                ["snap"] => WarpChange::Snap,
                ["clear"] => WarpChange::Clear,
                ["auto"] => WarpChange::Auto,
                _ => return Err(LineError::Warp),
            };
            Ok(Line::Warp(change))
        },
    },
    Command {
        name: "marks",
        meaning: "List the letters naming slices of this track's sample",
        takes: Takes::Nothing,
        parse: |argument| match argument {
            "" => Ok(Line::Marks),
            _ => Err(LineError::Unknown(format!("marks {argument}"))),
        },
    },
    Command {
        name: "delmarks",
        meaning: "Take letters off the slices of this track's sample, as a-c",
        takes: Takes::Nothing,
        parse: delmarks,
    },
    Command {
        name: "delmarks!",
        meaning: "Take every letter off the slices of this track's sample",
        takes: Takes::Nothing,
        parse: |argument| match argument {
            "" => Ok(Line::DelMarks(None)),
            _ => Err(LineError::DelMarks),
        },
    },
    Command {
        name: "kit",
        meaning: "Choose a kit, put one on tracks with all, or save the bank as one",
        takes: Takes::Kit,
        parse: |argument| {
            if let Some(line) = kit_save(argument, false) {
                return line;
            }
            Ok(match argument.strip_suffix(KIT_ALL) {
                Some(kit) if kit.ends_with(' ') => Line::KitTracks(path(kit.trim_end())),
                _ => Line::Kit(optional_path(argument)),
            })
        },
    },
    Command {
        name: "kit!",
        meaning: "Save the bank as a kit, writing over one of the same name",
        takes: Takes::Nothing,
        parse: |argument| kit_save(argument, true).unwrap_or(Err(LineError::KitSave)),
    },
    Command {
        name: "bank",
        meaning: "List the project's samples, clean to remove those nothing plays, or dup to copy this one",
        takes: Takes::Words(&["clean", "dup"]),
        parse: |argument| match argument {
            "" => Ok(Line::Bank),
            "clean" => Ok(Line::BankClean),
            "dup" => Ok(Line::BankDup),
            _ => Err(LineError::Bank),
        },
    },
    Command {
        name: "normalize",
        meaning: "Bring this track's sample to a peak level in dBFS, 0 if none, or off",
        takes: Takes::Words(&["off"]),
        parse: |argument| match argument {
            "" => Ok(Line::Normalize(Some(0))),
            "off" => Ok(Line::Normalize(None)),
            _ => argument
                .parse::<f32>()
                .ok()
                .filter(|level| (MIN_NORMALIZE..=0.0).contains(level))
                .map(|level| Line::Normalize(Some((level * 100.0).round() as i16)))
                .ok_or(LineError::Normalize),
        },
    },
    Command {
        name: "record",
        meaning: "Record the master, a track or the input into a new sample, now, on the beat or bar, or past a level",
        takes: Takes::Words(RECORD_WORDS),
        parse: record,
    },
    Command {
        name: "looper",
        meaning: "Tell this track's Looper to rec, dub, play or stop, keep its loop as a sample, or clear it",
        takes: Takes::Words(LOOPER_WORDS),
        parse: looper,
    },
    Command {
        name: "freeze",
        meaning: "Freeze this track's sample through its slots, or those given, with a tail in ms",
        takes: Takes::Nothing,
        parse: freeze,
    },
    Command {
        name: "unfreeze",
        meaning: "Take this track's sample's last freeze away",
        takes: Takes::Nothing,
        parse: |argument| match argument {
            "" => Ok(Line::Unfreeze),
            _ => Err(LineError::Freeze),
        },
    },
    Command {
        name: "stretch",
        meaning: "Stretch this track's sample to a speed or the song's tempo, at the same pitch",
        takes: Takes::Words(STRETCH_WORDS),
        parse: stretch,
    },
    Command {
        name: "shift",
        meaning: "Shift this track's sample's pitch in semitones, at the same length",
        takes: Takes::Words(SHIFT_WORDS),
        parse: shift,
    },
    Command {
        name: "resample",
        meaning: "This track's sample as a new one over a new file, or with play its settings printed in",
        takes: Takes::Words(&["play"]),
        parse: |argument| match argument {
            "" => Ok(Line::Resample { print: false }),
            "play" => Ok(Line::Resample { print: true }),
            _ => Err(LineError::Resample),
        },
    },
    Command {
        name: "bake",
        meaning: "Write what this track's sample plays into one new file, and play that",
        takes: Takes::Nothing,
        parse: |argument| match argument {
            "" => Ok(Line::Bake),
            _ => Err(LineError::Alone("bake")),
        },
    },
    Command {
        name: "export",
        meaning: "Write this track's sample outside the project: a WAV with cues, ot, or slices",
        takes: Takes::Export,
        parse: |argument| export(argument, false),
    },
    Command {
        name: "export!",
        meaning: "Export, writing over a file already there",
        takes: Takes::Export,
        parse: |argument| export(argument, true),
    },
    Command {
        name: "clean",
        meaning: "List the files in samples/ that nothing refers to, to delete",
        takes: Takes::Nothing,
        parse: |argument| match argument {
            "" => Ok(Line::Clean {
                delete: false,
                name: None,
            }),
            _ => Err(LineError::Clean),
        },
    },
    Command {
        name: "clean!",
        meaning: "Delete the files in samples/ that nothing refers to, or the one named",
        takes: Takes::Nothing,
        parse: |argument| {
            Ok(Line::Clean {
                delete: true,
                name: (!argument.is_empty()).then(|| argument.to_owned()),
            })
        },
    },
    Command {
        name: "trim",
        meaning: "Start and end this track's sample where its sound does",
        takes: Takes::Nothing,
        parse: |_| Ok(Line::Trim),
    },
    Command {
        name: "set",
        meaning: "Set skip, limiter, sum, scale, root or readonly",
        takes: Takes::Setting,
        parse: |argument| {
            if let Some(line) = SWITCHES.iter().find_map(|switch| switch.read(argument)) {
                return Ok(line);
            }
            let (key, value) = argument.split_once('=').ok_or(LineError::Set)?;
            let setting = SETTINGS.iter().find(|setting| setting.key == key);
            setting
                .and_then(|setting| (setting.parse)(value))
                .ok_or(LineError::Set)
        },
    },
    Command {
        name: "scale",
        meaning: "Choose a scale, or fit notes to it",
        takes: Takes::Words(&["fit"]),
        parse: |argument| match argument {
            "" => Ok(Line::PickScale),
            "fit" => Ok(Line::FitToScale),
            _ => Err(LineError::Scale),
        },
    },
    Command {
        name: "bpm",
        meaning: "The tempo, or sample for the tempo the track's sample plays at its own speed at",
        takes: Takes::Words(&["sample"]),
        parse: |argument| match argument {
            "sample" => Ok(Line::GrabTempo),
            _ => millibpm(argument).map(Line::Bpm).ok_or(LineError::Bpm),
        },
    },
    Command {
        name: "groove",
        meaning: "The project's groove, or choose one",
        takes: Takes::Groove { off: false },
        parse: |argument| match argument {
            "" => Ok(Line::PickGroove { track: false }),
            _ => GrooveId::named(argument)
                .map(Line::Groove)
                .ok_or(LineError::Groove),
        },
    },
    Command {
        name: "tgroove",
        meaning: "This track's groove, or off to follow the project's",
        takes: Takes::Groove { off: true },
        parse: |argument| match argument {
            "" => Ok(Line::PickGroove { track: true }),
            "off" => Ok(Line::TrackGroove(None)),
            _ => GrooveId::named(argument)
                .map(|groove| Line::TrackGroove(Some(groove)))
                .ok_or(LineError::TrackGroove),
        },
    },
    Command {
        name: "swing",
        meaning: "The project's groove, as a swing percent",
        takes: Takes::Nothing,
        parse: |argument| swing(argument).map(Line::Groove).ok_or(LineError::Swing),
    },
    Command {
        name: "tvol",
        meaning: "This track's level, in hex",
        takes: Takes::Nothing,
        parse: |argument| {
            u8::from_str_radix(argument, 16)
                .map(Line::TrackLevel)
                .map_err(|_| LineError::TrackLevel)
        },
    },
    Command {
        name: "preset",
        meaning: "Load a preset of this sound or FX slot, or save or load one by name",
        takes: Takes::Preset,
        parse: |argument| preset(argument, false),
    },
    Command {
        name: "preset!",
        meaning: "Save a preset, writing over one of the same name",
        takes: Takes::Preset,
        parse: |argument| preset(argument, true),
    },
    Command {
        name: "patch",
        meaning: "Add a patch to this track, keeping its sound, or save or add one by name",
        takes: Takes::Patch,
        parse: |argument| patch(argument, false),
    },
    Command {
        name: "patch!",
        meaning: "Add a patch over the last mod slots and macros, or save over one",
        takes: Takes::Patch,
        parse: |argument| patch(argument, true),
    },
    Command {
        name: "macro",
        meaning: "Name the macro under the cursor, or with nothing go back to its first setting's",
        takes: Takes::Nothing,
        parse: |argument| Ok(Line::MacroName(argument.to_owned())),
    },
    Command {
        name: "len",
        meaning: "The phrase's or lane's length",
        takes: Takes::Nothing,
        parse: |argument| steps(argument).map(Line::Len).ok_or(LineError::Len),
    },
    Command {
        name: "lane",
        meaning: "Give this FX column a lane",
        takes: Takes::Nothing,
        parse: |argument| lane(argument).map(Line::Lane).ok_or(LineError::Lane),
    },
    Command {
        name: "order",
        meaning: "The order this phrase's rows play in",
        takes: Takes::Order,
        parse: |argument| match argument {
            "" => Ok(Line::Order(None)),
            _ => Order::named(argument)
                .map(|order| Line::Order(Some(order)))
                .ok_or(LineError::Order),
        },
    },
    Command {
        name: "speed",
        meaning: "This phrase's own speed, in place of its track's",
        takes: Takes::Words(&SPEED_WORDS),
        parse: |argument| match argument {
            "" => Ok(Line::Speed(None)),
            "--" | "off" => Ok(Line::Speed(Some(None))),
            _ => Speed::named(argument)
                .map(|speed| Line::Speed(Some(Some(speed))))
                .ok_or(LineError::Speed),
        },
    },
    Command {
        name: "bloom",
        meaning: "Grow branches from this phrase, each a mutation of the one before",
        takes: Takes::Words(&PATH_WORDS),
        parse: bloom,
    },
    Command {
        name: "reset",
        meaning: "Start every track again after this many steps, or off",
        takes: Takes::Words(&["off"]),
        parse: |argument| match argument {
            "off" => Ok(Line::Reset(None)),
            _ => steps(argument)
                .map(|steps| Line::Reset(Some(steps)))
                .ok_or(LineError::Reset),
        },
    },
    Command {
        name: "launch",
        meaning: "When launched chains start",
        takes: Takes::Words(&LAUNCH_WORDS),
        parse: |argument| match argument {
            "" => Ok(Line::Launch(None)),
            _ => Launch::named(argument)
                .or_else(|| steps(argument).and_then(Launch::every))
                .map(|launch| Line::Launch(Some(launch)))
                .ok_or(LineError::Launch),
        },
    },
    Command {
        name: "track",
        meaning: "Add tracks, or delete the last",
        takes: Takes::Words(&["add", "del"]),
        parse: |argument| match argument.split_whitespace().collect::<Vec<_>>()[..] {
            ["add"] => Ok(Line::TrackAdd(1)),
            ["add", count] => count
                .parse()
                .ok()
                .filter(|count| *count > 0)
                .map(Line::TrackAdd)
                .ok_or(LineError::Track),
            ["del"] => Ok(Line::TrackDel),
            _ => Err(LineError::Track),
        },
    },
    Command {
        name: "group",
        meaning: "Put tracks in a group, take them out, or name it",
        takes: Takes::Words(&["off", "name"]),
        parse: group,
    },
    Command {
        name: "name",
        meaning: "Name this track",
        takes: Takes::Nothing,
        // A group's longer name is refused off a group as the line runs, by the cursor's track.
        parse: |argument| match argument {
            "" => Ok(Line::Name(None)),
            _ if is_name(argument) || is_group_name(argument) => {
                Ok(Line::Name(Some(argument.to_ascii_uppercase())))
            }
            _ => Err(LineError::Name),
        },
    },
    Command {
        name: "label",
        meaning: "Label this chain",
        takes: Takes::Nothing,
        parse: |argument| match argument {
            "" => Ok(Line::Label(None)),
            _ if argument.chars().count() <= MAX_LABEL_CHARS => {
                Ok(Line::Label(Some(argument.to_owned())))
            }
            _ => Err(LineError::Label),
        },
    },
    Command {
        name: "chain",
        meaning: "Put a chain on this track",
        takes: Takes::Nothing,
        parse: |argument| {
            u32::from_str_radix(argument, 16)
                .map(Line::Chain)
                .map_err(|_| LineError::Chain)
        },
    },
    Command {
        name: "double",
        meaning: "Double the phrase, notes and all",
        takes: Takes::Nothing,
        parse: |_| Ok(Line::Double),
    },
    Command {
        name: "gen",
        meaning: "gen apply: apply the live column here, leaving plain values",
        takes: Takes::Nothing,
        parse: |argument| match argument {
            "apply" => Ok(Line::GenApply),
            _ => Err(LineError::Gen),
        },
    },
    Command {
        name: "loop",
        meaning: "Keep playing this section, or the song again",
        takes: Takes::Nothing,
        parse: |_| Ok(Line::Loop),
    },
    Command {
        name: "mute",
        meaning: "Mute this track",
        takes: Takes::Nothing,
        parse: |_| Ok(Line::Mute),
    },
    Command {
        name: "solo",
        meaning: "Solo this track",
        takes: Takes::Nothing,
        parse: |_| Ok(Line::Solo),
    },
    Command {
        name: "seed",
        meaning: "The seed chance FX play from, in hex, or a new one at random",
        takes: Takes::Nothing,
        parse: |argument| {
            if argument.is_empty() {
                return Ok(Line::RollSeed);
            }
            parse_seed(argument)
                .map(Line::Seed)
                .map_err(|_| LineError::Seed)
        },
    },
    Command {
        name: "snap",
        meaning: "Keep this version of the song aside, or swap with the one kept",
        takes: Takes::Words(&SNAP_WORDS),
        parse: |argument| match argument {
            "" => Ok(Line::Snap(Snap::Swap)),
            "take" => Ok(Line::Snap(Snap::Take)),
            "drop" => Ok(Line::Snap(Snap::Drop)),
            _ => Err(LineError::Snap),
        },
    },
];

/// The word after a kit that puts its sounds on tracks.
pub(crate) const KIT_ALL: &str = "all";

/// The command with this name.
pub fn find(name: &str) -> Option<&'static Command> {
    COMMANDS.iter().find(|command| command.name == name)
}

/// Split a command line, without its leading `:`, into the command's name and its argument.
pub fn split(text: &str) -> (&str, &str) {
    let text = text.trim();
    match text.split_once(char::is_whitespace) {
        Some((name, rest)) => (name, rest.trim()),
        None => (text, ""),
    }
}

/// Parse a command line, without its leading `:`, and the range before it if it has one.
pub fn parse(text: &str) -> Result<Line, LineError> {
    let (range, text) = split_range(text)?;
    let (name, argument) = split(text);
    let command = find(name).ok_or_else(|| LineError::Unknown(name.to_owned()))?;
    match ((command.parse)(argument)?, range) {
        (line, None) => Ok(line),
        (Line::Slice(change, _), range) => Ok(Line::Slice(change, range)),
        _ => Err(LineError::NoRange(name.to_owned())),
    }
}

/// A seed as typed, in hex as the program shows it, either case: `42` is `0x42`.
pub(crate) fn parse_seed(text: &str) -> Result<u64, std::num::ParseIntError> {
    u64::from_str_radix(text, 16)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launch_takes_a_name_or_a_number_of_steps() {
        let every = |steps| Ok(Line::Launch(Launch::every(steps)));
        assert_eq!(parse("launch"), Ok(Line::Launch(None)));
        assert_eq!(parse("launch step"), every(1));
        assert_eq!(parse("launch 1/4"), every(4));
        assert_eq!(parse("launch 1/2"), every(8));
        assert_eq!(parse("launch 1bar"), every(16));
        assert_eq!(parse("launch 2bar"), every(32));
        assert_eq!(parse("launch 4bar"), every(64));
        assert_eq!(parse("launch 8bar"), every(128));
        assert_eq!(parse("launch 12"), every(12));
        assert_eq!(parse("launch 0x10"), every(16));
        assert_eq!(
            parse("launch chain"),
            Ok(Line::Launch(Some(Launch::ChainEnd)))
        );
        assert_eq!(parse("launch 0"), Err(LineError::Launch));
        assert_eq!(parse("launch soon"), Err(LineError::Launch));
    }

    #[test]
    fn a_label_is_free_text_up_to_a_limit() {
        assert_eq!(parse("label"), Ok(Line::Label(None)));
        assert_eq!(
            parse("label verse bass"),
            Ok(Line::Label(Some("verse bass".to_owned())))
        );
        let longest = "x".repeat(MAX_LABEL_CHARS);
        assert_eq!(
            parse(&format!("label {longest}")),
            Ok(Line::Label(Some(longest.clone())))
        );
        assert_eq!(parse(&format!("label {longest}x")), Err(LineError::Label));
    }

    #[test]
    fn tempos_are_exact_thousandths() {
        assert_eq!(parse("bpm 137.63"), Ok(Line::Bpm(137_630)));
        assert_eq!(parse("bpm 120"), Ok(Line::Bpm(120_000)));
        assert_eq!(parse("bpm sample"), Ok(Line::GrabTempo));
        assert_eq!(parse("bpm 99.5"), Ok(Line::Bpm(99_500)));
        assert_eq!(parse("bpm 99.1234"), Err(LineError::Bpm));
        assert_eq!(parse("bpm fast"), Err(LineError::Bpm));
    }

    #[test]
    fn group_takes_a_group_or_off_and_tracks() {
        let group = |group, tracks| Ok(Line::Group { group, tracks });
        assert_eq!(parse("group 1 1-4"), group(Some(1), Some((1, 4))));
        assert_eq!(parse("group 4 3"), group(Some(4), Some((3, 3))));
        assert_eq!(
            parse("group 2 6-5"),
            group(Some(2), Some((5, 6))),
            "either way round"
        );
        assert_eq!(parse("group 2"), group(Some(2), None), "the cursor's track");
        assert_eq!(parse("group off"), group(None, None));
        assert_eq!(parse("group off 2-3"), group(None, Some((2, 3))));
        for wrong in [
            "group",
            "group 0 1",
            "group 5 1",
            "group 1 0-2",
            "group 1 a-b",
            "group 1 1 2",
        ] {
            assert_eq!(parse(wrong), Err(LineError::Group), "{wrong}");
        }
    }

    #[test]
    fn group_name_takes_up_to_five_letters_or_digits() {
        assert_eq!(
            parse("group name drums"),
            Ok(Line::GroupName(Some("DRUMS".into())))
        );
        assert_eq!(
            parse("group name 909"),
            Ok(Line::GroupName(Some("909".into())))
        );
        assert_eq!(parse("group name"), Ok(Line::GroupName(None)), "clears it");
        for wrong in ["group name DRUMSS", "group name KIT-8", "group name BD SD"] {
            assert_eq!(parse(wrong), Err(LineError::GroupName), "{wrong}");
        }
    }

    #[test]
    fn commands_parse() {
        let groove = |name: &str| GrooveId::named(name).unwrap();
        let write = |path: Option<&str>, force| Line::Write {
            path: path.map(Into::into),
            force,
        };
        let edit = |path: Option<&str>, force| Line::Edit {
            path: path.map(Into::into),
            force,
        };
        let new = |path: Option<&str>, force| Line::New {
            path: path.map(Into::into),
            force,
        };
        let render = |path: Option<&str>, rows, tail, stems, each_track| Line::Render {
            path: path.map(Into::into),
            rows,
            tail,
            stems,
            each_track,
        };
        let record = |what, quantise| Line::Record { what, quantise };
        let cases = [
            ("w", Ok(write(None, false))),
            ("w a/b", Ok(write(Some("a/b"), false))),
            ("w!", Ok(write(None, true))),
            ("q!", Ok(Line::Quit { force: true })),
            ("len 32", Ok(Line::Len(32))),
            ("seed 42", Ok(Line::Seed(0x42))),
            ("snap", Ok(Line::Snap(Snap::Swap))),
            ("snap take", Ok(Line::Snap(Snap::Take))),
            ("snap drop", Ok(Line::Snap(Snap::Drop))),
            ("snap now", Err(LineError::Snap)),
            ("seed 3A9F12C4", Ok(Line::Seed(0x3A9F_12C4))),
            ("seed 3a9f12c4", Ok(Line::Seed(0x3A9F_12C4))),
            ("seed", Ok(Line::RollSeed)),
            (
                "render a b.wav --rows 8 --tail",
                Ok(render(Some("a b.wav"), Some(8), true, false, false)),
            ),
            (
                "render out --stems",
                Ok(render(Some("out"), None, false, true, false)),
            ),
            // A stem of each track is stems.
            (
                "render out --split",
                Ok(render(Some("out"), None, false, true, true)),
            ),
            // The explorer chooses where.
            ("render --tail", Ok(render(None, None, true, false, false))),
            ("swing 66", Ok(Line::Groove(groove("Swing 66")))),
            ("swing 50", Ok(Line::Groove(GrooveId::STRAIGHT))),
            ("swing 66.7", Err(LineError::Swing)),
            ("swing 68", Err(LineError::Swing)),
            ("groove mpc-58", Ok(Line::Groove(groove("MPC 58")))),
            ("groove Swing 66", Ok(Line::Groove(groove("swing66")))),
            ("groove", Ok(Line::PickGroove { track: false })),
            ("groove fast", Err(LineError::Groove)),
            (
                "tgroove custom-2",
                Ok(Line::TrackGroove(Some(groove("Custom 2")))),
            ),
            ("tgroove off", Ok(Line::TrackGroove(None))),
            ("tgroove", Ok(Line::PickGroove { track: true })),
            ("reset 64", Ok(Line::Reset(Some(64)))),
            ("reset off", Ok(Line::Reset(None))),
            ("reset 0x40", Ok(Line::Reset(Some(64)))),
            ("len 16", Ok(Line::Len(16))),
            ("len 0x10", Ok(Line::Len(16))),
            ("len 0xfF", Ok(Line::Len(255))),
            // Plain numbers stay decimal.
            ("len 10", Ok(Line::Len(10))),
            ("tvol C0", Ok(Line::TrackLevel(0xC0))),
            ("tvol", Err(LineError::TrackLevel)),
            ("tvol 100", Err(LineError::TrackLevel)),
            ("track add", Ok(Line::TrackAdd(1))),
            ("track add 4", Ok(Line::TrackAdd(4))),
            ("track add 0", Err(LineError::Track)),
            ("track del", Ok(Line::TrackDel)),
            ("set skip=8", Ok(Line::SetSkip(8))),
            ("set skip", Err(LineError::Set)),
            ("set scale=dorian", Ok(Line::SetScale(ScaleKind::Dorian))),
            (
                "set scale=harmonic minor",
                Ok(Line::SetScale(ScaleKind::HarmonicMinor)),
            ),
            (
                "set scale=Minor-Pentatonic",
                Ok(Line::SetScale(ScaleKind::MinorPentatonic)),
            ),
            ("set scale=on", Ok(Line::ScaleOn(true))),
            ("set scale=off", Ok(Line::ScaleOn(false))),
            ("set scale=nope", Err(LineError::Set)),
            ("set root=F#", Ok(Line::SetRoot(6))),
            ("set root=h", Err(LineError::Set)),
            ("scale", Ok(Line::PickScale)),
            ("scale fit", Ok(Line::FitToScale)),
            ("scale nope", Err(LineError::Scale)),
            ("set limiter=off", Ok(Line::SetLimiter(false))),
            ("set limiter=on", Ok(Line::SetLimiter(true))),
            ("set limiter=2", Err(LineError::Set)),
            ("set sum=console", Ok(Line::SetSumming(Summing::Console))),
            ("set sum=plain", Ok(Line::SetSumming(Summing::Plain))),
            ("set sum=loud", Err(LineError::Set)),
            ("set other=1", Err(LineError::Set)),
            // Read-only is switched by name, as Vim's `readonly` is.
            ("set readonly", Ok(Line::ReadOnly(true))),
            ("set ro", Ok(Line::ReadOnly(true))),
            ("set readwrite", Ok(Line::ReadOnly(false))),
            ("set rw", Ok(Line::ReadOnly(false))),
            ("set noreadonly", Ok(Line::ReadOnly(false))),
            ("set noro", Ok(Line::ReadOnly(false))),
            ("set noreadonlyx", Err(LineError::Set)),
            ("set no", Err(LineError::Set)),
            ("set norw", Err(LineError::Set)),
            ("name bd", Ok(Line::Name(Some("BD".into())))),
            ("name", Ok(Line::Name(None))),
            // A group's name parses, and only a group's track takes it.
            ("name drums", Ok(Line::Name(Some("DRUMS".into())))),
            ("name 1A", Ok(Line::Name(Some("1A".into())))),
            ("name drumss", Err(LineError::Name)),
            ("name b-", Ok(Line::Name(Some("B-".into())))),
            ("name h_", Ok(Line::Name(Some("H_".into())))),
            ("name B*", Err(LineError::Name)),
            ("name -B", Err(LineError::Name)),
            ("sample a b.wav", Ok(Line::Sample(Some("a b.wav".into())))),
            ("sample", Ok(Line::Sample(None))),
            ("e", Ok(edit(None, false))),
            ("e!", Ok(edit(None, true))),
            ("e! songs/two", Ok(edit(Some("songs/two"), true))),
            ("new", Ok(new(None, false))),
            ("new! songs/three", Ok(new(Some("songs/three"), true))),
            ("kit", Ok(Line::Kit(None))),
            ("kit 909", Ok(Line::Kit(Some("909".into())))),
            ("kit 909 all", Ok(Line::KitTracks("909".into()))),
            (
                "kit save my breaks",
                Ok(Line::KitSave {
                    name: "my breaks".into(),
                    force: false,
                }),
            ),
            (
                "kit! save 909",
                Ok(Line::KitSave {
                    name: "909".into(),
                    force: true,
                }),
            ),
            ("kit save", Err(LineError::KitSave)),
            ("kit! 909", Err(LineError::KitSave)),
            ("sample default", Ok(Line::SampleDefault)),
            ("sample locate", Ok(Line::SampleLocate(None))),
            ("sample missing", Ok(Line::SampleMissing(None))),
            (
                "sample missing old drive",
                Ok(Line::SampleMissing(Some("old drive".into()))),
            ),
            (
                "sample locate a b.wav",
                Ok(Line::SampleLocate(Some("a b.wav".into()))),
            ),
            ("sample default now", Err(LineError::SampleChange)),
            ("bank", Ok(Line::Bank)),
            ("bank clean", Ok(Line::BankClean)),
            ("bank dup", Ok(Line::BankDup)),
            ("bank all", Err(LineError::Bank)),
            ("normalize -0.3", Ok(Line::Normalize(Some(-30)))),
            ("normalize", Ok(Line::Normalize(Some(0)))),
            ("normalize off", Ok(Line::Normalize(None))),
            ("normalize 1", Err(LineError::Normalize)),
            ("normalize -61", Err(LineError::Normalize)),
            ("normalize loud", Err(LineError::Normalize)),
            ("trim", Ok(Line::Trim)),
            (
                "freeze",
                Ok(Line::Freeze {
                    slots: None,
                    tail_ms: DEFAULT_TAIL_MS,
                }),
            ),
            (
                "freeze 31 250ms",
                Ok(Line::Freeze {
                    slots: Some(vec![2, 0]),
                    tail_ms: 250,
                }),
            ),
            (
                "freeze 0ms",
                Ok(Line::Freeze {
                    slots: None,
                    tail_ms: 0,
                }),
            ),
            ("freeze 5", Err(LineError::Freeze)),
            ("freeze 2 70000ms", Err(LineError::Freeze)),
            ("freeze 2 3", Err(LineError::Freeze)),
            ("unfreeze", Ok(Line::Unfreeze)),
            ("unfreeze 1", Err(LineError::Freeze)),
            ("stretch", Ok(Line::Stretch(None))),
            (
                "stretch 0.8",
                Ok(Line::Stretch(Some(StretchLine {
                    to: Some(Some(StretchTo::Speed(800))),
                    quality: None,
                }))),
            ),
            (
                "stretch high 1.25x",
                Ok(Line::Stretch(Some(StretchLine {
                    to: Some(Some(StretchTo::Speed(1250))),
                    quality: Some(Quality::High),
                }))),
            ),
            (
                "stretch tempo",
                Ok(Line::Stretch(Some(StretchLine {
                    to: Some(Some(StretchTo::Tempo)),
                    quality: None,
                }))),
            ),
            (
                "stretch off",
                Ok(Line::Stretch(Some(StretchLine {
                    to: Some(None),
                    quality: None,
                }))),
            ),
            (
                "stretch 1",
                Ok(Line::Stretch(Some(StretchLine {
                    to: Some(None),
                    quality: None,
                }))),
            ),
            (
                "stretch fast",
                Ok(Line::Stretch(Some(StretchLine {
                    to: None,
                    quality: Some(Quality::Fast),
                }))),
            ),
            ("stretch 0.1", Err(LineError::Stretch)),
            ("stretch 5", Err(LineError::Stretch)),
            ("stretch 2 3", Err(LineError::Stretch)),
            ("shift", Ok(Line::Shift(None))),
            (
                "shift -5 formant",
                Ok(Line::Shift(Some(ShiftLine {
                    pitch: Some((-5, 0)),
                    formant: Some(true),
                    quality: None,
                }))),
            ),
            (
                "shift +7 10c fast",
                Ok(Line::Shift(Some(ShiftLine {
                    pitch: Some((7, 10)),
                    formant: Some(false),
                    quality: Some(Quality::Fast),
                }))),
            ),
            (
                "shift off",
                Ok(Line::Shift(Some(ShiftLine {
                    pitch: Some((0, 0)),
                    formant: Some(false),
                    quality: None,
                }))),
            ),
            (
                "shift formant high",
                Ok(Line::Shift(Some(ShiftLine {
                    pitch: None,
                    formant: Some(true),
                    quality: Some(Quality::High),
                }))),
            ),
            ("shift off 5", Err(LineError::Shift)),
            ("shift 25", Err(LineError::Shift)),
            ("shift 60c", Err(LineError::Shift)),
            ("resample", Ok(Line::Resample { print: false })),
            ("resample play", Ok(Line::Resample { print: true })),
            ("resample loud", Err(LineError::Resample)),
            ("bake", Ok(Line::Bake)),
            ("bake 2", Err(LineError::Alone("bake"))),
            (
                "export ~/out/amen.wav",
                Ok(Line::Export {
                    kind: ExportKind::Wav,
                    path: Some(path("~/out/amen.wav")),
                    force: false,
                }),
            ),
            (
                "export! ot /tmp/a b.wav",
                Ok(Line::Export {
                    kind: ExportKind::Ot,
                    path: Some(PathBuf::from("/tmp/a b.wav")),
                    force: true,
                }),
            ),
            (
                "export slices",
                Ok(Line::Export {
                    kind: ExportKind::Slices,
                    path: None,
                    force: false,
                }),
            ),
            (
                "clean",
                Ok(Line::Clean {
                    delete: false,
                    name: None,
                }),
            ),
            ("clean old.wav", Err(LineError::Clean)),
            (
                "clean! old take.wav",
                Ok(Line::Clean {
                    delete: true,
                    name: Some("old take.wav".to_owned()),
                }),
            ),
            ("record", Ok(record(None, None))),
            (
                "record bar 3",
                Ok(record(
                    Some(RecordWhat::Track(3)),
                    Some(RecordQuantise::Bar),
                )),
            ),
            (
                "record input now",
                Ok(record(Some(RecordWhat::Input), Some(RecordQuantise::Now))),
            ),
            ("record stop", Ok(Line::RecordStop)),
            ("record cancel", Ok(Line::RecordCancel)),
            (
                "record input thr",
                Ok(record(
                    Some(RecordWhat::Input),
                    Some(RecordQuantise::Threshold(-30)),
                )),
            ),
            (
                "record thr -18 input",
                Ok(record(
                    Some(RecordWhat::Input),
                    Some(RecordQuantise::Threshold(-18)),
                )),
            ),
            ("record thr -61", Err(LineError::Record)),
            ("record thr bar", Err(LineError::Record)),
            ("record master input", Err(LineError::Record)),
            ("record loud", Err(LineError::Record)),
        ];
        for (input, expected) in cases {
            assert_eq!(parse(input), expected, "{input}");
        }
        // These fail, whatever the error.
        for wrong in [
            "render a.wav --rows 0",
            "seed x",
            "seed 3G",
            // A groove replaces it.
            "tswing 60",
            "reset 0",
            "reset",
            "len 0x",
            "len 0x0",
            "len 0",
            "len 0xg",
            "len x10",
            "len 0X10",
            "reset x40",
            "reset 0x0",
        ] {
            assert!(parse(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn mark_takes_a_letter_and_a_slice_and_delmarks_letters_as_vims_do() {
        assert_eq!(
            parse("mark a"),
            Ok(Line::Mark {
                letter: 'a',
                slice: None
            })
        );
        assert_eq!(
            parse("mark z 0F"),
            Ok(Line::Mark {
                letter: 'z',
                slice: Some(15)
            })
        );
        assert_eq!(parse("mark A 3"), Err(LineError::Mark));
        assert_eq!(parse("mark ab 3"), Err(LineError::Mark));
        assert_eq!(parse("mark a 100"), Err(LineError::Mark));
        assert_eq!(parse("mark"), Err(LineError::Mark));
        assert_eq!(parse("marks"), Ok(Line::Marks));
        let letters = |letters: &str| Ok(Line::DelMarks(Some(letters.chars().collect())));
        assert_eq!(parse("delmarks a"), letters("a"));
        assert_eq!(parse("delmarks a-c"), letters("abc"));
        assert_eq!(parse("delmarks b a"), letters("ab"));
        assert_eq!(parse("delmarks a-cx"), letters("abcx"));
        assert_eq!(parse("delmarks c-a"), Err(LineError::DelMarks));
        assert_eq!(parse("delmarks"), Err(LineError::DelMarks));
        assert_eq!(parse("delmarks 3"), Err(LineError::DelMarks));
        assert_eq!(parse("delmarks!"), Ok(Line::DelMarks(None)));
    }

    #[test]
    fn warp_takes_a_word_and_take_a_groove_of_the_projects_own() {
        assert_eq!(parse("warp sounds"), Ok(Line::Warp(WarpChange::Sounds)));
        assert_eq!(parse("warp groove"), Ok(Line::Warp(WarpChange::Groove)));
        assert_eq!(parse("warp take"), Ok(Line::Warp(WarpChange::Take(1))));
        assert_eq!(parse("warp take 3"), Ok(Line::Warp(WarpChange::Take(3))));
        assert_eq!(parse("warp auto"), Ok(Line::Warp(WarpChange::Auto)));
        assert_eq!(parse("warp snap"), Ok(Line::Warp(WarpChange::Snap)));
        assert_eq!(parse("warp clear"), Ok(Line::Warp(WarpChange::Clear)));
        assert_eq!(parse("warp"), Err(LineError::Warp));
        assert_eq!(parse("warp take x"), Err(LineError::Warp));
    }

    #[test]
    fn slice_takes_a_count_clear_or_a_slices_own_setting() {
        let slice = |change| Ok(Line::Slice(change, None));
        assert_eq!(parse("slice 16"), slice(SliceChange::Even(16)));
        assert_eq!(parse("slice 0x40"), slice(SliceChange::Even(64)));
        assert_eq!(parse("slice 256"), slice(SliceChange::Even(256)));
        assert_eq!(parse("slice 257"), Err(LineError::Slice));
        assert_eq!(parse("slice 0"), Err(LineError::Slice));
        assert_eq!(parse("slice clear"), slice(SliceChange::Clear));
        assert_eq!(
            parse("slice gain -4.5"),
            slice(SliceChange::Gain(Some(-450)))
        );
        assert_eq!(parse("slice gain"), slice(SliceChange::Gain(None)));
        assert_eq!(parse("slice pan -50"), slice(SliceChange::Pan(Some(-50))));
        assert_eq!(parse("slice pan 51"), Err(LineError::Slice));
        assert_eq!(parse("slice tune 7"), slice(SliceChange::Tune(Some(7))));
        assert_eq!(
            parse("slice reverse off"),
            slice(SliceChange::Reverse(Some(false)))
        );
        assert_eq!(parse("slice reverse"), slice(SliceChange::Reverse(None)));
        assert_eq!(
            parse("slice fade 10ms 0.2"),
            slice(SliceChange::Fade(Some((10_000, 200_000))))
        );
        assert_eq!(parse("slice fade"), slice(SliceChange::Fade(None)));
        assert_eq!(parse("slice"), Err(LineError::Slice));
        assert_eq!(parse("slice transients"), slice(SliceChange::Transients));
        assert_eq!(parse("slice silence"), slice(SliceChange::Silence));
        assert_eq!(parse("slice beat 1/16"), slice(SliceChange::Beat(16)));
        assert_eq!(parse("slice beat 8"), slice(SliceChange::Beat(8)));
        assert_eq!(parse("slice beat"), slice(SliceChange::Beat(16)));
        assert_eq!(parse("slice beat 1/0"), Err(LineError::Slice));
        assert_eq!(parse("slice beat 2/3"), Err(LineError::Slice));
    }

    #[test]
    fn slice_takes_a_range_of_marks_or_the_selection_as_vims_lines_do() {
        use Address::{Mark, SelectionEnd, SelectionStart};
        let ranged = |range, change| Ok(Line::Slice(change, Some(range)));
        assert_eq!(
            parse("'a,'b slice 8"),
            ranged(
                SliceRange::Between(Mark('a'), Mark('b')),
                SliceChange::Even(8)
            )
        );
        assert_eq!(
            parse("'<,'>slice transients"),
            ranged(
                SliceRange::Between(SelectionStart, SelectionEnd),
                SliceChange::Transients
            )
        );
        assert_eq!(
            parse("'c slice clear"),
            ranged(
                SliceRange::Between(Mark('c'), Mark('c')),
                SliceChange::Clear
            )
        );
        assert_eq!(
            parse("%slice beat 1/8"),
            ranged(SliceRange::Whole, SliceChange::Beat(8))
        );
        assert_eq!(parse("'A,'b slice 8"), Err(LineError::Range));
        assert_eq!(parse("'a, slice 8"), Err(LineError::Range));
        assert_eq!(
            parse("'a,'b trim"),
            Err(LineError::NoRange("trim".to_owned()))
        );
    }

    #[test]
    fn sample_takes_words_for_its_points_and_play_settings() {
        let change = |text: &str| {
            parse(text).map(|line| match line {
                Line::SampleChange(change) => Some(change),
                _ => None,
            })
        };
        assert_eq!(
            change("sample start 1.5"),
            Ok(Some(SampleChange::Start(1_500_000)))
        );
        assert_eq!(
            change("sample start 250ms"),
            Ok(Some(SampleChange::Start(250_000)))
        );
        assert_eq!(change("sample start"), Ok(Some(SampleChange::Start(0))));
        assert_eq!(
            change("sample end 2s"),
            Ok(Some(SampleChange::End(Some(2_000_000))))
        );
        assert_eq!(change("sample end"), Ok(Some(SampleChange::End(None))));
        assert_eq!(
            change("sample loop 0.5 1 20ms"),
            Ok(Some(SampleChange::Loop(Some((500_000, 1_000_000, 20_000)))))
        );
        assert_eq!(
            change("sample loop 0.5 1"),
            Ok(Some(SampleChange::Loop(Some((500_000, 1_000_000, 0)))))
        );
        assert_eq!(
            change("sample loop off"),
            Ok(Some(SampleChange::Loop(None)))
        );
        assert_eq!(
            change("sample reverse"),
            Ok(Some(SampleChange::Reverse(None)))
        );
        assert_eq!(
            change("sample reverse on"),
            Ok(Some(SampleChange::Reverse(Some(true))))
        );
        assert_eq!(
            change("sample fade 10ms 0.2"),
            Ok(Some(SampleChange::Fade(10_000, 200_000)))
        );
        assert_eq!(
            change("sample gain -3.5"),
            Ok(Some(SampleChange::Gain(-350)))
        );
        assert_eq!(
            change("sample tune -2 30"),
            Ok(Some(SampleChange::Tune(-2, 30)))
        );
        assert_eq!(change("sample tune 7"), Ok(Some(SampleChange::Tune(7, 0))));
        assert_eq!(
            change("sample bars 2"),
            Ok(Some(SampleChange::Bars(Some(2))))
        );
        assert_eq!(
            change("sample steps 8"),
            Ok(Some(SampleChange::Steps(Some(8))))
        );
        assert_eq!(
            change("sample steps 0x20"),
            Ok(Some(SampleChange::Steps(Some(32))))
        );
        assert_eq!(change("sample steps 0"), Err(LineError::SampleChange));
        assert_eq!(change("sample steps 4097"), Err(LineError::SampleChange));
        assert_eq!(
            change("sample bars off"),
            Ok(Some(SampleChange::Bars(None)))
        );
        assert_eq!(change("sample bars 0"), Err(LineError::SampleChange));
        for bad in [
            "sample start -1",
            "sample start soon",
            "sample loop 1",
            "sample gain 40",
            "sample tune 1 100",
            "sample reverse maybe",
        ] {
            assert_eq!(parse(bad), Err(LineError::SampleChange), "{bad}");
        }
        assert_eq!(
            parse("sample starting.wav"),
            Ok(Line::Sample(Some("starting.wav".into()))),
            "a file whose name starts with a word"
        );
    }

    #[test]
    fn bad_commands_are_refused() {
        assert_eq!(parse("len 0"), Err(LineError::Len));
        assert_eq!(parse("len"), Err(LineError::Len));
        assert_eq!(parse("lane"), Ok(Line::Lane(LaneLine::Off)));
        let set = |length, division| Ok(Line::Lane(LaneLine::Set { length, division }));
        assert_eq!(parse("lane 3"), set(Some(3), None));
        assert_eq!(parse("lane 4/2"), set(Some(4), Some(2)));
        assert_eq!(parse("lane /3"), set(None, Some(3)));
        assert_eq!(parse("lane 0"), Err(LineError::Lane));
        assert_eq!(
            parse("lane 4/17"),
            Err(LineError::Lane),
            "16 steps a row at most"
        );
        assert_eq!(parse("lane 4/0"), Err(LineError::Lane));
        assert_eq!(parse("lane /"), Err(LineError::Lane));
        assert_eq!(parse("order"), Ok(Line::Order(None)));
        assert_eq!(
            parse("order Up-Down-Inc"),
            Ok(Line::Order(Some(Order::UpDownInc)))
        );
        assert_eq!(parse("order sideways"), Err(LineError::Order));
        assert_eq!(parse("nope"), Err(LineError::Unknown("nope".into())));
    }

    #[test]
    fn speed_takes_a_division_or_off() {
        assert_eq!(parse("speed"), Ok(Line::Speed(None)));
        assert_eq!(
            parse("speed 1/8"),
            Ok(Line::Speed(Some(Some(Speed::Eighth))))
        );
        assert_eq!(
            parse("speed 1/8t"),
            Ok(Line::Speed(Some(Some(Speed::EighthTriplet))))
        );
        assert_eq!(parse("speed off"), Ok(Line::Speed(Some(None))));
        assert_eq!(parse("speed --"), Ok(Line::Speed(Some(None))));
        assert_eq!(parse("speed 1/12"), Err(LineError::Speed));
        assert_eq!(SPEED_WORDS[1..], vt_model::speed::SPEED_NAMES);
    }
}
