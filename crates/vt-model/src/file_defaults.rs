//! The library of per-file defaults: one small file per sample, named by its content hash, in our
//! own folder (`~/Music/vimtracker/defaults` unless the settings say otherwise), holding the edit a
//! file comes into the bank with, as Ableton's Save Default Clip does but never beside the file
//! (#278). `:sample default` saves the current track's entry's edit there; when the same file, by
//! its content, joins another song's bank, it comes in with that edit, wherever the file has moved
//! and whatever it's called.
//!
//! A default is read once, as a file joins the bank, and the song's copy wins after that, so
//! saving a default changes no song that already plays the file.

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::bank::{BankEntry, ContentHash, SampleEdit, Source};
use crate::ron_file;

/// The format of a default's file this program reads and writes; one of any other is refused.
pub const DEFAULT_FORMAT: u32 = 1;

/// What a default's file holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileDefault {
    /// [`DEFAULT_FORMAT`], read before the rest.
    pub format_version: u32,
    /// The edit, its timeline naming the file as it was when the default was saved, which is
    /// only to read: the file it seeds is found by its hash, and takes the timeline's place.
    pub edit: SampleEdit,
}

/// Where the default of a file with this content is kept, in the defaults folder.
pub fn default_path(folder: &Path, hash: ContentHash) -> PathBuf {
    folder.join(format!("{hash}.ron"))
}

/// How many files an entry plays from, counting a file once however many times it plays.
pub fn file_count(entry: &BankEntry) -> usize {
    entry
        .sources()
        .map(|source| {
            if source.hash.is_known() {
                source.hash.to_string()
            } else {
                source.path.clone()
            }
        })
        .collect::<BTreeSet<_>>()
        .len()
}

/// Why `:sample default` saves nothing for an entry over several files: a default belongs to one.
pub fn several_files(count: usize) -> String {
    format!("It plays from {count} files, so it isn't one file's default: :kit save keeps it")
}

/// An edit made to play this file: every segment of its timeline over it. A default's edit is
/// of one file, so this only says which.
pub fn retarget(edit: &SampleEdit, source: &Source) -> SampleEdit {
    let mut edit = edit.clone();
    for segment in &mut edit.timeline.segments {
        segment.source = source.clone();
    }
    edit
}

/// Whether an edit says nothing a file doesn't already play with: the whole file, as it is.
pub fn is_plain(edit: &SampleEdit, source: &Source) -> bool {
    *edit == BankEntry::of_file(source.path.clone(), source.hash).edit
}

/// What saving an entry's default did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Saved {
    /// Written, and whether it replaced one before.
    Written { replaced: bool },
    /// The entry plays the file as it is, so it has no default now, and whether it had one.
    Cleared { had: bool },
}

/// Keep an entry's edit as its file's default in the defaults folder, the file known by `hash`,
/// its content's, or take the default away if the entry plays the file as it is. Nothing is
/// written anywhere but the defaults folder. An entry over several files is refused, saying why.
pub fn save_default(folder: &Path, entry: &BankEntry, hash: ContentHash) -> Result<Saved, String> {
    let count = file_count(entry);
    if count > 1 {
        return Err(several_files(count));
    }
    let Some(source) = entry.source() else {
        return Err("It plays no file".to_owned());
    };
    if !hash.is_known() {
        return Err("Its file's content isn't known, so it can't be found again".to_owned());
    }
    let path = default_path(folder, hash);
    let had = path.is_file();
    let source = Source {
        path: source.path.clone(),
        hash,
    };
    if is_plain(&entry.edit, &source) {
        if had {
            fs::remove_file(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        }
        return Ok(Saved::Cleared { had });
    }
    let file = FileDefault {
        format_version: DEFAULT_FORMAT,
        edit: retarget(&entry.edit, &source),
    };
    ron_file::write(&path, &file).map_err(|error| error.to_string())?;
    Ok(Saved::Written { replaced: had })
}

/// The default edit of a file with this content, made to play `source`, if the defaults folder
/// has one. One that won't read, or is of another format, says why, naming its file.
pub fn load_default(folder: &Path, source: &Source) -> Result<Option<SampleEdit>, String> {
    if !source.hash.is_known() {
        return Ok(None);
    }
    let path = default_path(folder, source.hash);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("{}: {error}", path.display())),
    };
    let name = path
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    match ron_file::probe_optional(&text, &path, "format_version") {
        Ok(Some(DEFAULT_FORMAT)) => {}
        Ok(Some(found)) => {
            return Err(format!(
                "its default, {name}, is of format {found}, and this vimtracker reads \
                 {DEFAULT_FORMAT}"
            ));
        }
        Ok(None) => return Err(format!("its default, {name}, has no format_version")),
        Err(error) => return Err(error.to_string()),
    }
    let file: FileDefault = ron_file::parse(&text, &path).map_err(|error| error.to_string())?;
    if file.edit.timeline.segments.is_empty() {
        return Err(format!("its default, {name}, plays no file"));
    }
    Ok(Some(retarget(&file.edit, source)))
}
