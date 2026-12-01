//! Kits: a named list of sounds to put on tracks, in order. A kit refers to its sounds where
//! they are, so making one copies nothing. A sound can carry its bank entry's whole edit, its
//! slices, marks, loop and how it plays, so a sliced break saved as a kit plays the same in any
//! song (#278).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::bank::{BankEntry, SampleEdit};
use crate::label::{NAME_RULE, is_name};
use crate::project::ProjectError;
use crate::ron_file;

/// The kit format this program reads and writes. A kit of any other, or one from before kits had
/// a number, is refused, saying so: there's no converting an old one, which is made again.
pub const KIT_FORMAT: u32 = 1;

/// The choke groups a sound can be in, numbered from 1 as Ableton's are.
pub const CHOKE_GROUPS: u8 = 16;
/// How far a sound can be tuned, in semitones either way, as far as Ableton's Simpler goes.
pub const MAX_TUNE: i8 = 48;

/// What a kit file holds, as it's written. Everything but the sounds can be left out.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KitFile {
    /// [`KIT_FORMAT`], first, so a kit of another format is told apart before its fields are
    /// read, as every new field is one an older reader refuses.
    pub format_version: u32,
    /// What it's called, or empty to go by the file's name.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// Where it came from, such as "Ableton Core Library".
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source: String,
    /// What kind of kit it is, such as "Drum Machines", for the kit picker to group by.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub category: String,
    pub sounds: Vec<SoundFile>,
}

/// One sound in a kit file. Paths can be absolute, start with `~/`, name a place in Ableton
/// Live's Core Library as `live:Samples/...`, or be relative to the kit.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SoundFile {
    /// The name its track takes, such as `BD`, or empty for none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    /// What the sound is, such as "Bass Drum 909", or empty to go by its file's name.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    pub path: String,
    /// Other tones of the same sound, to choose between later.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variants: Vec<String>,
    /// Velocity layers, soft to hard.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<String>,
    /// The group of sounds that cut each other off, as an open hat and a closed one do.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub choke: Option<u8>,
    /// In decibels.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub gain: f32,
    /// In semitones.
    #[serde(default, skip_serializing_if = "is_zero_tune")]
    pub tune: i8,
    /// Its whole edit, as its bank entry has it: its slices, marks, points and how it plays, its
    /// gain and tune among them, so `gain` and `tune` aren't given beside it. Its files' paths are
    /// relative to the kit, as `path` is, or absolute.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edit: Option<SampleEdit>,
}

fn is_zero(gain: &f32) -> bool {
    *gain == 0.0
}

fn is_zero_tune(tune: &i8) -> bool {
    *tune == 0
}

/// A kit as it's used, with its sounds' paths found.
#[derive(Debug, Clone, PartialEq)]
pub struct Kit {
    pub name: String,
    pub source: String,
    pub category: String,
    pub sounds: Vec<KitEntry>,
}

/// A sound from a kit.
#[derive(Debug, Clone, PartialEq)]
pub struct KitEntry {
    pub path: PathBuf,
    /// The name its track takes, in capitals, or empty for none.
    pub label: String,
    /// What the sound is, or its file's name if the kit doesn't say.
    pub name: String,
    pub variants: Vec<PathBuf>,
    pub layers: Vec<PathBuf>,
    pub choke: Option<u8>,
    /// In decibels, for its sample's entry in the bank rather than its track's level.
    pub gain: f32,
    /// In semitones, for its sample's entry in the bank rather than its track's pitch.
    pub tune: i8,
    /// The kit's edit of it, with its files' paths found, which its entry in the bank takes
    /// whole, in place of `gain` and `tune`.
    pub edit: Option<SampleEdit>,
}

impl KitEntry {
    /// How its entry plays: as its edit says, or with the kit's gain and tune.
    pub fn play(&self) -> crate::bank::PlayParams {
        match &self.edit {
            Some(edit) => edit.play,
            None => crate::bank::PlayParams {
                gain_db: self.gain,
                tune: self.tune,
                ..crate::bank::PlayParams::default()
            },
        }
    }
}

/// Read a kit file, its sounds in file order. A sound whose label can't be a name, or whose
/// choke group, gain or tune is out of range, stops it.
pub fn load_kit(path: &Path) -> Result<Kit, ProjectError> {
    let text = ron_file::read_text(path)?;
    let refuse = |detail: String| ProjectError::Parse {
        path: path.display().to_string(),
        detail,
    };
    match ron_file::probe_optional(&text, path, "format_version")? {
        Some(KIT_FORMAT) => {}
        Some(found) => {
            return Err(refuse(format!(
                "it's a kit of format {found}, and this vimtracker reads format {KIT_FORMAT}"
            )));
        }
        None => {
            return Err(refuse(format!(
                "it has no format_version, so it's from before kits carried edits; this \
                 vimtracker reads only kits of format {KIT_FORMAT}: make it again, with :kit save \
                 or vimtracker kits import-ableton"
            )));
        }
    }
    let file: KitFile = ron_file::parse(&text, path)?;
    let folder = path.parent().unwrap_or_else(|| Path::new(""));
    let mut sounds: Vec<KitEntry> = Vec::with_capacity(file.sounds.len());
    for sound in &file.sounds {
        check(sound).map_err(refuse)?;
        let found = resolve(folder, &sound.path);
        let name = if sound.name.is_empty() {
            file_stem(&found)
        } else {
            sound.name.clone()
        };
        let all = |paths: &[String]| paths.iter().map(|p| resolve(folder, p)).collect();
        let edit = sound.edit.clone().map(|mut edit| {
            for segment in &mut edit.timeline.segments {
                segment.source.path = resolve(folder, &segment.source.path).display().to_string();
            }
            edit
        });
        sounds.push(KitEntry {
            label: sound.label.to_ascii_uppercase(),
            name,
            variants: all(&sound.variants),
            layers: all(&sound.layers),
            choke: sound.choke,
            gain: sound.gain,
            tune: sound.tune,
            edit,
            path: found,
        });
    }
    let name = if file.name.is_empty() {
        file_stem(path)
    } else {
        file.name
    };
    Ok(Kit {
        name,
        source: file.source,
        category: file.category,
        sounds,
    })
}

/// Why a sound can't be used, if it can't.
fn check(sound: &SoundFile) -> Result<(), String> {
    let label = sound.label.as_str();
    if !label.is_empty() && !is_name(label) {
        return Err(format!("{label:?} can't be a name: a name is {NAME_RULE}"));
    }
    let who = || {
        if label.is_empty() {
            sound.path.clone()
        } else {
            label.to_owned()
        }
    };
    if let Some(group) = sound.choke
        && !(1..=CHOKE_GROUPS).contains(&group)
    {
        return Err(format!(
            "{}: choke group {group} isn't one of 1 to {CHOKE_GROUPS}",
            who()
        ));
    }
    if !sound.gain.is_finite() {
        return Err(format!(
            "{}: gain {} isn't a number of dB",
            who(),
            sound.gain
        ));
    }
    if sound.tune.unsigned_abs() > MAX_TUNE.unsigned_abs() {
        return Err(format!(
            "{}: tune {} is more than {MAX_TUNE} semitones",
            who(),
            sound.tune
        ));
    }
    if let Some(edit) = &sound.edit {
        if sound.gain != 0.0 || sound.tune != 0 {
            return Err(format!(
                "{}: its gain and tune go in its edit's play, not beside it",
                who()
            ));
        }
        if edit.timeline.segments.is_empty() {
            return Err(format!("{}: its edit plays no file", who()));
        }
        if !edit.play.gain_db.is_finite() {
            return Err(format!("{}: its edit's gain isn't a number of dB", who()));
        }
        if edit.play.tune.unsigned_abs() > MAX_TUNE.unsigned_abs() {
            return Err(format!(
                "{}: its edit's tune {} is more than {MAX_TUNE} semitones",
                who(),
                edit.play.tune
            ));
        }
    }
    Ok(())
}

/// A bank entry as a kit's sound, for `:kit save`: its first file's path as `file` gives it, the
/// files relative to the kit's folder where they're inside it, as `kit_path` makes them, and its
/// edit only where it's more than a gain and a tune, which then go in its edit.
pub fn sound_of_entry(
    entry: &BankEntry,
    file: impl Fn(&str) -> PathBuf,
    kit_folder: &Path,
    choke: Option<u8>,
) -> SoundFile {
    let first = entry
        .source()
        .map_or_else(PathBuf::new, |source| file(&source.path));
    let name = if entry.name == file_stem(&first) {
        String::new()
    } else {
        entry.name.clone()
    };
    let play = entry.edit.play;
    let plain = entry.source().map(|source| {
        let mut plain = BankEntry::of_file(source.path.clone(), source.hash).edit;
        plain.play.gain_db = play.gain_db;
        plain.play.tune = play.tune;
        plain
    });
    let mut sound = SoundFile {
        label: entry.label.clone(),
        name,
        path: kit_path(kit_folder, &first),
        choke,
        ..SoundFile::default()
    };
    if plain.as_ref() == Some(&entry.edit) {
        sound.gain = play.gain_db;
        sound.tune = play.tune;
    } else {
        let mut edit = entry.edit.clone();
        for segment in &mut edit.timeline.segments {
            segment.source.path = kit_path(kit_folder, &file(&segment.source.path));
        }
        sound.edit = Some(edit);
    }
    sound
}

/// A file's path as a kit in this folder writes it: relative to the folder if it's inside it, by
/// its place in Live's library if it's there, and absolute if not.
pub fn kit_path(kit_folder: &Path, file: &Path) -> String {
    let real = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let inside = file
        .strip_prefix(kit_folder)
        .map(Path::to_path_buf)
        .or_else(|_| {
            real(file)
                .strip_prefix(real(kit_folder))
                .map(Path::to_path_buf)
        });
    match inside {
        Ok(relative) => relative.display().to_string(),
        Err(_) => crate::live::store(file).unwrap_or_else(|| file.display().to_string()),
    }
}

/// Write a kit file, whole or not at all, making its folders.
pub fn save_kit(path: &Path, kit: &KitFile) -> Result<(), ProjectError> {
    Ok(ron_file::write(path, kit)?)
}

fn file_stem(path: &Path) -> String {
    path.file_stem()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
}

fn resolve(folder: &Path, sound: &str) -> PathBuf {
    if let Some(file) = crate::live::resolve(sound) {
        return file;
    }
    if let Some(rest) = sound.strip_prefix("~/")
        && let Some(home) = std::env::var_os("HOME")
    {
        return PathBuf::from(home).join(rest);
    }
    folder.join(sound)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sound_paths_are_relative_to_the_kit_unless_absolute() {
        assert_eq!(
            resolve(Path::new("/kits"), "../drums/kick.wav"),
            Path::new("/kits/../drums/kick.wav")
        );
        assert_eq!(
            resolve(Path::new("/kits"), "/drums/kick.wav"),
            Path::new("/drums/kick.wav")
        );
    }
}
