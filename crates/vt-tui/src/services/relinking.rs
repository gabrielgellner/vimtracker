//! Pointing a song's files somewhere else, keeping everything that plays them as it is, as
//! Live's File Manager does: `:sample locate` for one file (decision 499), and `:sample missing`
//! listing every file that's missing and searching a folder for them all by their content
//! (decision 500). Both reach bank entries and Loopers' layers alike.

use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;

use vt_model::action::Action;
use vt_model::bank::{ContentHash, Source};
use vt_model::missing::{self, Missing, Use};
use vt_model::project;
use vt_model::samples::SamplePool;
use vt_model::song::Song;

use crate::services::Services;

/// What's said when nothing is missing.
pub(crate) const NOTHING_MISSING: &str = "No file the song plays is missing";

/// What's said once as a song opens with files that couldn't be found by their content.
pub(crate) fn missing_note(count: usize) -> String {
    match count {
        1 => "1 file the song plays is missing: :sample missing lists it and searches a folder \
              for it"
            .to_owned(),
        count => format!(
            "{count} files the song plays are missing: :sample missing lists them and searches \
             a folder for them"
        ),
    }
}

/// What plays a file, as a list's row or the status line says it: `Sample 01, 02 and track 04's
/// loop`.
pub(crate) fn uses_text(uses: &[Use]) -> String {
    let entries: Vec<String> = uses
        .iter()
        .filter_map(|used| match used {
            Use::Entry(number) => Some(format!("{number:02X}")),
            Use::Layer { .. } => None,
        })
        .collect();
    let mut tracks: Vec<usize> = uses
        .iter()
        .filter_map(|used| match used {
            Use::Layer { track, .. } => Some(*track),
            Use::Entry(_) => None,
        })
        .collect();
    tracks.dedup();
    let mut parts = Vec::new();
    if !entries.is_empty() {
        parts.push(format!("sample {}", entries.join(", ")));
    }
    parts.extend(
        tracks
            .iter()
            .map(|track| format!("track {:02}'s loop", track + 1)),
    );
    capitalised(&parts.join(" and "))
}

fn capitalised(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

/// The edits that give everything `relink` pointed elsewhere its new file: each entry, and each
/// Looper's loop once.
fn relink_actions(song: &Song, pointed: &[Use]) -> Vec<Action> {
    let mut actions = Vec::new();
    let mut tracks = Vec::new();
    for used in pointed {
        match *used {
            Use::Entry(number) => actions.push(Action::SetBankEntry {
                number,
                entry: song.bank.get(number).cloned(),
            }),
            Use::Layer { track, .. } if !tracks.contains(&track) => {
                tracks.push(track);
                actions.push(Action::SetLoop {
                    track,
                    looped: song.tracks.get(track).and_then(|own| own.looped.clone()),
                });
            }
            Use::Layer { .. } => {}
        }
    }
    actions
}

/// A file's name, for the status line.
fn name_of(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

impl Services {
    /// Every file the song plays that isn't there.
    pub(crate) fn missing_files(&self) -> Vec<Missing> {
        missing::missing_files(self.folder.as_deref(), self.song())
    }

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

    /// A file as the song keeps it, with its content, loaded into `pool`.
    fn take_file(&self, file: &Path, pool: &mut SamplePool) -> Result<Source, String> {
        let stored = self.store_sample(file).map_err(|error| error.to_string())?;
        let resolved = project::resolve_sample(self.folder.as_deref(), &stored);
        let hash = ContentHash::of_file(&resolved)
            .map_err(|error| format!("{}: {error}", resolved.display()))?;
        pool.load(&stored, &resolved, self.rate)
            .map_err(|error| error.to_string())?;
        Ok(Source { path: stored, hash })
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
        self.locate_file(&old, file, Some(number));
    }

    /// Have every bank entry and Looper's layer playing `old` play `file` in its place, keeping
    /// everything else they have, as one undo step; `number` is the entry it was asked for, which
    /// the status line names first.
    pub(crate) fn locate_file(&mut self, old: &Source, file: &Path, number: Option<u8>) {
        let mut pool = SamplePool::clone(&self.samples);
        let new = match self.take_file(file, &mut pool) {
            Ok(new) => new,
            Err(error) => {
                self.status = error;
                return;
            }
        };
        let mut song = Song::clone(self.song());
        let pointed = missing::relink(&mut song, &old.path, &new);
        if pointed.is_empty() {
            self.status = format!("Nothing plays {} now", old.path);
            return;
        }
        let actions = relink_actions(&song, &pointed);
        self.samples = Arc::new(pool);
        if !self.applied(&Action::Batch(actions)) {
            return;
        }
        let name = name_of(&project::resolve_sample(self.folder.as_deref(), &new.path));
        let same = !old.hash.is_known() || old.hash == new.hash;
        self.status = located_text(&pointed, number, &name, same);
    }

    /// `:sample missing` in a folder: look through it and every folder in it for each missing
    /// file by its content, and point everything playing one found at it, keeping what it has,
    /// all as one undo step. The status line says how many were found and how many are still
    /// missing.
    pub(crate) fn search_missing(&mut self, folder: &Path) {
        let missing = self.missing_files();
        if missing.is_empty() {
            self.status = NOTHING_MISSING.to_owned();
            return;
        }
        if !folder.is_dir() {
            self.status = format!("{} isn't a folder", folder.display());
            return;
        }
        let wanted: HashSet<ContentHash> = missing
            .iter()
            .map(|file| file.source.hash)
            .filter(|hash| hash.is_known())
            .collect();
        let found = missing::find_by_content(folder, &wanted);
        let mut pool = SamplePool::clone(&self.samples);
        let mut song = Song::clone(self.song());
        let mut pointed = Vec::new();
        let mut relinked = 0;
        for file in &missing {
            let Some(path) = found.get(&file.source.hash) else {
                continue;
            };
            let Ok(new) = self.take_file(path, &mut pool) else {
                continue;
            };
            pointed.extend(missing::relink(&mut song, &file.source.path, &new));
            relinked += 1;
        }
        let still = missing.len() - relinked;
        let place = name_of(folder);
        if relinked == 0 {
            self.status = match missing.len() {
                1 => format!("The missing file isn't in {place}"),
                count => format!("None of the {count} missing files is in {place}"),
            };
            return;
        }
        let actions = relink_actions(&song, &pointed);
        self.samples = Arc::new(pool);
        if !self.applied(&Action::Batch(actions)) {
            return;
        }
        let files = |count: usize| match count {
            1 => "1 missing file".to_owned(),
            count => format!("{count} missing files"),
        };
        self.status = match still {
            0 => format!(
                "Found {} in {place}, keeping their slices, points and edits",
                files(relinked)
            ),
            still => format!(
                "Found {} in {place}; {still} still missing, which :sample missing lists",
                files(relinked)
            ),
        };
    }
}

/// What the status line says once a file's been located: what plays it now, and whether it's the
/// file they were made from.
fn located_text(pointed: &[Use], number: Option<u8>, name: &str, same: bool) -> String {
    let entries: Vec<u8> = pointed
        .iter()
        .filter_map(|used| match used {
            Use::Entry(number) => Some(*number),
            Use::Layer { .. } => None,
        })
        .collect();
    let mut tracks: Vec<usize> = pointed
        .iter()
        .filter_map(|used| match used {
            Use::Layer { track, .. } => Some(*track),
            Use::Entry(_) => None,
        })
        .collect();
    tracks.dedup();
    let loops = tracks.len();
    if entries.is_empty() {
        let who = uses_text(pointed);
        let verb = if loops == 1 { "plays" } else { "play" };
        return if same {
            format!("{who} {verb} {name}, keeping its place in the loop")
        } else {
            format!(
                "{who} {verb} {name}, which isn't the file it was recorded as: it may not fit \
                 the loop, and u takes it back"
            )
        };
    }
    let first = number
        .filter(|number| entries.contains(number))
        .unwrap_or(entries[0]);
    let others = entries.len() - 1;
    let mut who = format!("Sample {first:02X}");
    match others {
        0 => {}
        1 => who.push_str(" and 1 other entry"),
        count => who.push_str(&format!(" and {count} other entries")),
    }
    if loops > 0 {
        who = format!(
            "{who} and {}",
            uses_text(&pointed[entries.len()..]).to_lowercase()
        );
    }
    let one = others == 0 && loops == 0;
    let (verb, its, was) = if one {
        ("plays", "its", "it was")
    } else {
        ("play", "their", "they were")
    };
    if same {
        format!("{who} {verb} {name}, keeping {its} slices, points and edits")
    } else {
        format!(
            "{who} {verb} {name}, which isn't the file {was} made from: {its} slices and points \
             may not fit it, and u takes it back"
        )
    }
}
