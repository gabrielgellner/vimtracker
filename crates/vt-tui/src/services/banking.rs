//! The project's bank of samples: adding files to it from the explorer, `:sample` and kits,
//! listing it for a track's `Sample` and a step's `SMP`, and removing what nothing plays.

use std::fs;
use std::path::Path;
use std::sync::Arc;

use vt_model::action::Action;
use vt_model::bank::{BankEntry, ContentHash, PlayParams, SampleEdit, Source};
use vt_model::file_defaults::{self, Saved};
use vt_model::kit::{self, KIT_FORMAT, KitFile, SoundFile};
use vt_model::label::GROUP_NAME_CHARS;
use vt_model::preset::is_preset_name;
use vt_model::project::{self, ProjectError};
use vt_model::samples::SamplePool;
use vt_model::seeding;
use vt_model::song::Song;

use crate::services::Services;

/// What a kit says about one of its sounds, for the entry it becomes: its label, name and how it
/// plays, and its whole edit if the kit carries one, which the entry takes in place of the rest.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Seed {
    pub label: String,
    pub name: String,
    pub play: PlayParams,
    pub edit: Option<SampleEdit>,
}

/// What's said when the bank has no room.
pub(crate) const FULL: &str =
    "The bank is full, at 255 samples: :bank clean removes those nothing plays";

/// A bank entry's number and name as a list or a row shows it: `03 BD Bass Drum`, or `Off`.
pub(crate) fn sample_text(song: &Song, number: u8) -> String {
    match (number, song.bank.get(number)) {
        (0, _) => "Off".to_owned(),
        (number, Some(entry)) => format!("{number:02X} {}", entry.title()),
        (number, None) => format!("{number:02X} ---"),
    }
}

/// What the status line says of a `Sample` value: its entry and the file it plays.
pub fn sample_shown(song: &Song, number: u8) -> String {
    match (number, song.bank.get(number)) {
        (0, _) => "Off: no sample".to_owned(),
        (number, Some(entry)) => {
            let file = entry
                .source()
                .map_or("", |source| source.path.rsplit('/').next().unwrap_or(""));
            format!("{number:02X} {}: {file}", entry.title())
        }
        (number, None) => format!("{number:02X}: nothing in the bank there, so it's silent"),
    }
}

/// Words that say a kit is a kit rather than which one, so they don't name its group.
const GENERIC_WORDS: [&str; 12] = [
    "kit", "kits", "drum", "drums", "core", "pack", "packs", "rack", "racks", "set", "the", "vol",
];

/// What a group whose kit's name says nothing better is called.
pub(crate) const KIT_GROUP_NAME: &str = "DRUMS";

/// A name's words, split at spaces and punctuation, leaving out those that only say it's a kit.
fn telling_words(name: &str) -> impl Iterator<Item = &str> {
    name.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .filter(|word| !GENERIC_WORDS.contains(&word.to_ascii_lowercase().as_str()))
}

/// A group's name from its kit's: the first word of its name, in capitals, up to the five
/// characters a group's name holds, so `909 Core Kit` names it `909` and `Rytm Analog` `RYTM`.
/// A first word that's generic, as `Kit-808`'s `Kit` is, gives way to the kit's category, by its
/// first word that isn't and fits whole, or else `DRUMS`, as `Drum Machines` gives.
pub fn group_name(kit: &str, category: &str) -> String {
    let first = kit
        .split(|c: char| !c.is_ascii_alphanumeric())
        .find(|word| !word.is_empty());
    let name = match first {
        Some(word) if telling_words(word).next().is_some() => word,
        _ => telling_words(category)
            .find(|word| word.len() <= GROUP_NAME_CHARS)
            .unwrap_or(KIT_GROUP_NAME),
    };
    name.chars()
        .take(GROUP_NAME_CHARS)
        .collect::<String>()
        .to_ascii_uppercase()
}

impl Services {
    /// How a song refers to a sample: relative to the project if it's inside, so a bundled
    /// project can be moved, by its place in Live's library if it's there, so the song plays with
    /// any Live, or else where it is. `:w` to a new folder is what copies samples.
    pub(crate) fn store_sample(&self, source: &Path) -> Result<String, ProjectError> {
        let full = source.canonicalize().map_err(|error| ProjectError::Io {
            path: source.display().to_string(),
            source: error,
        })?;
        let project = self.folder.as_deref().and_then(|f| f.canonicalize().ok());
        if let Some(inside) = project.as_deref().and_then(|f| full.strip_prefix(f).ok()) {
            return Ok(inside.display().to_string());
        }
        Ok(vt_model::live::store(&full).unwrap_or_else(|| full.display().to_string()))
    }

    /// Find a sound preset's bank entry in the bank, or load its file to add it: the number it's at,
    /// and the edit that adds it if it's new. Its file is kept as a sample added from where it is
    /// would be, inside the project by its place there, and an entry the same in every way is the
    /// same entry, so loading a preset twice adds it once.
    pub(crate) fn bank_preset_sample(
        &mut self,
        entry: &BankEntry,
    ) -> Result<(u8, Option<Action>), String> {
        let mut entry = entry.clone();
        for source in entry.sources_mut() {
            let file = &project::resolve_sample(None, &source.path);
            let bytes = fs::read(file).map_err(|error| format!("{}: {error}", file.display()))?;
            source.hash = ContentHash::of(&bytes);
            source.path = self.store_sample(file).map_err(|error| error.to_string())?;
        }
        if let Some((number, _)) = self.song().bank.iter().find(|(_, own)| **own == entry) {
            return Ok((number, None));
        }
        let number = self.song().bank.free().ok_or_else(|| FULL.to_owned())?;
        let mut pool = SamplePool::clone(&self.samples);
        for source in entry.sources() {
            let resolved = project::resolve_sample(self.folder.as_deref(), &source.path);
            pool.load(&source.path, &resolved, self.rate)
                .map_err(|error| error.to_string())?;
        }
        self.samples = Arc::new(pool);
        let add = Action::SetBankEntry {
            number,
            entry: Some(entry),
        };
        Ok((number, Some(add)))
    }
}

/// What's said with no defaults folder.
const NO_DEFAULTS: &str =
    "There's no defaults folder: set defaults in settings.ron, in the config folder";

/// What's said with no kit folder.
const NO_KIT_FOLDER: &str =
    "There's no kit folder to save in: set kits in settings.ron, in the config folder";

impl Services {
    /// The file of an entry that `:sample locate` points somewhere else: the first that's
    /// missing, or, with none missing, the first it plays.
    pub(crate) fn file_to_locate(&self, number: u8) -> Option<Source> {
        let entry = self.song().bank.get(number)?;
        let folder = self.folder.as_deref();
        entry
            .sources()
            .find(|source| !project::resolve_sample(folder, &source.path).is_file())
            .or_else(|| entry.source())
            .cloned()
    }

    /// `:sample locate`: have every entry playing a bank entry's file play `file` in its place,
    /// keeping its slices, points and edits, as one undo step, as Live's File Manager's Locate
    /// does. A file with other content than the one it was made from is taken too, as its
    /// content may have been changed on purpose, and the status line says so (decision 499).
    pub(crate) fn locate_sample(&mut self, number: u8, file: &Path) {
        let Some(old) = self.file_to_locate(number) else {
            self.status = format!("Sample {number:02X} plays no file");
            return;
        };
        let stored = match self.store_sample(file) {
            Ok(stored) => stored,
            Err(error) => {
                self.status = error.to_string();
                return;
            }
        };
        let resolved = project::resolve_sample(self.folder.as_deref(), &stored);
        let hash = match ContentHash::of_file(&resolved) {
            Ok(hash) => hash,
            Err(error) => {
                self.status = format!("{}: {error}", resolved.display());
                return;
            }
        };
        let mut pool = SamplePool::clone(&self.samples);
        if let Err(error) = pool.load(&stored, &resolved, self.rate) {
            self.status = error.to_string();
            return;
        }
        let new = Source { path: stored, hash };
        let actions: Vec<Action> = self
            .song()
            .bank
            .iter()
            .filter(|(_, entry)| entry.sources().any(|source| source.path == old.path))
            .map(|(at, entry)| {
                let mut entry = entry.clone();
                for source in entry.sources_mut() {
                    if source.path == old.path {
                        source.clone_from(&new);
                    }
                }
                Action::SetBankEntry {
                    number: at,
                    entry: Some(entry),
                }
            })
            .collect();
        let others = actions.len().saturating_sub(1);
        self.samples = Arc::new(pool);
        if !self.applied(&Action::Batch(actions)) {
            return;
        }
        let name = resolved.file_name().map_or_else(
            || new.path.clone(),
            |name| name.to_string_lossy().into_owned(),
        );
        let (who, its, was) = match others {
            0 => (format!("Sample {number:02X} plays"), "its", "it was"),
            1 => (
                format!("Sample {number:02X} and 1 other entry play"),
                "their",
                "they were",
            ),
            count => (
                format!("Sample {number:02X} and {count} other entries play"),
                "their",
                "they were",
            ),
        };
        self.status = if !old.hash.is_known() || old.hash == hash {
            format!("{who} {name}, keeping {its} slices, points and edits")
        } else {
            format!(
                "{who} {name}, which isn't the file {was} made from: {its} slices and points may \
                 not fit it, and u takes it back"
            )
        };
    }

    /// `:sample default`: keep the current track's sample's edit as its file's default, in the
    /// defaults folder and nowhere else, so the file comes into another song's bank with it. An
    /// entry playing the file as it is takes its default away, and one over several files saves
    /// nothing, as that's a kit's to keep. Songs already playing the file keep their own.
    pub(crate) fn save_sample_default(&mut self) {
        let (number, entry) = match self.track_entry() {
            Ok(found) => found,
            Err(error) => {
                self.status = error;
                return;
            }
        };
        let Some(folder) = self.settings.defaults_folder() else {
            self.status = NO_DEFAULTS.to_owned();
            return;
        };
        let Some(source) = entry.source() else {
            self.status = format!("Sample {number:02X} plays no file");
            return;
        };
        let resolved = project::resolve_sample(self.folder.as_deref(), &source.path);
        let file = resolved
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        let hash = if source.hash.is_known() {
            Ok(source.hash)
        } else {
            ContentHash::of_file(&resolved).map_err(|error| format!("{file}: {error}"))
        };
        let saved = hash.and_then(|hash| file_defaults::save_default(&folder, &entry, hash));
        let what = seeding::edit_words(&entry.edit);
        let with = if what.is_empty() {
            String::new()
        } else {
            format!(", with {what}")
        };
        self.status = match saved {
            Ok(Saved::Written { replaced }) => {
                let before = if replaced {
                    ", in place of the one before"
                } else {
                    ""
                };
                format!(
                    "Sample {number:02X}'s edit is {file}'s default{with}{before}: it comes in \
                     so when it's next added, and songs already playing it keep theirs"
                )
            }
            Ok(Saved::Cleared { had: true }) => {
                format!("Sample {number:02X} plays {file} as it is, so its default is taken away")
            }
            Ok(Saved::Cleared { had: false }) => {
                format!("Sample {number:02X} plays {file} as it is, so there's no default to keep")
            }
            Err(error) => format!("Sample {number:02X}: {error}"),
        };
    }

    /// `:kit save name`: write the bank's entries, in order, as a kit of that name in the first
    /// kit folder, each with its edit where it has more than a gain and a tune, its files' paths
    /// relative to the kit where they're inside its folder, and the choke group of the first
    /// track playing it. A kit of that name is written over only if forced.
    pub(crate) fn save_bank_kit(&mut self, name: &str, force: bool) {
        if self.song().bank.is_empty() {
            self.status = "The bank is empty, so there's no kit to save".to_owned();
            return;
        }
        let Some(folder) = self.settings.kit_folders().into_iter().next() else {
            self.status = NO_KIT_FOLDER.to_owned();
            return;
        };
        if !is_preset_name(name) {
            self.status = format!(
                "{name:?} can't be a kit's name: it's letters, digits, spaces and - _ . ( ), \
                 with folders before it if you like"
            );
            return;
        }
        let path = folder.join(format!("{name}.ron"));
        if path.exists() && !force {
            self.status = format!("There's a kit {name} already: :kit! save {name} writes over it");
            return;
        }
        let kit_folder = path.parent().unwrap_or(&folder).to_path_buf();
        let project = self.folder.clone();
        let song = self.song();
        let sounds: Vec<SoundFile> = song
            .bank
            .iter()
            .map(|(number, entry)| {
                let choke = song
                    .tracks
                    .iter()
                    .find(|track| track.sample() == number)
                    .and_then(|track| track.choke);
                let file = |stored: &str| project::resolve_sample(project.as_deref(), stored);
                kit::sound_of_entry(entry, file, &kit_folder, choke)
            })
            .collect();
        let count = sounds.len();
        let kit = KitFile {
            format_version: KIT_FORMAT,
            sounds,
            ..KitFile::default()
        };
        self.status = match kit::save_kit(&path, &kit) {
            Ok(()) => {
                let samples = if count == 1 { "sample" } else { "samples" };
                format!(
                    "Saved the bank's {count} {samples} as kit {name}, in {}: :kit {name} uses it",
                    folder.display()
                )
            }
            Err(error) => error.to_string(),
        };
    }
}
