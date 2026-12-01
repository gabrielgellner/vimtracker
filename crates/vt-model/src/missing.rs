//! A song's missing files, as Live's File Manager lists them (decision 500): every file a bank
//! entry or a Looper's layer plays that isn't where the song says, each once with everything that
//! plays it, and a search of a folder and everything in it for them by their content.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use crate::bank::{ContentHash, Source};
use crate::project::resolve_sample;
use crate::sample::is_sample_file;
use crate::song::Song;

/// What plays a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Use {
    /// A bank entry, by its number: a sample, or a kit's sound loaded into the bank.
    Entry(u8),
    /// A Looper's layer, by its track and its place among the loop's layers, oldest first.
    Layer { track: usize, layer: usize },
}

/// A file that isn't where the song says, and what plays it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Missing {
    /// As the song names it, with the content it was made from.
    pub source: Source,
    /// Bank entries first, by number, then Loopers' layers, by track.
    pub uses: Vec<Use>,
}

/// Every file a song plays, in the bank then in its Loopers, each with what plays it.
fn every_file(song: &Song) -> Vec<(&Source, Use)> {
    let entries = song.bank.iter().flat_map(|(number, entry)| {
        entry
            .sources()
            .map(move |source| (source, Use::Entry(number)))
    });
    let layers = song.tracks.iter().enumerate().flat_map(|(track, own)| {
        own.looped.iter().flat_map(move |looped| {
            looped
                .layers
                .iter()
                .enumerate()
                .map(move |(layer, own)| (&own.source, Use::Layer { track, layer }))
        })
    });
    entries.chain(layers).collect()
}

/// The files a song plays that aren't there, each once, in the order the song first names them:
/// the bank's, then the Loopers'.
pub fn missing_files(folder: Option<&Path>, song: &Song) -> Vec<Missing> {
    let mut missing: Vec<Missing> = Vec::new();
    let mut there: HashSet<&str> = HashSet::new();
    for (source, used) in every_file(song) {
        if source.path.is_empty() || there.contains(source.path.as_str()) {
            continue;
        }
        if let Some(known) = missing
            .iter_mut()
            .find(|known| known.source.path == source.path)
        {
            if !known.uses.contains(&used) {
                known.uses.push(used);
            }
            continue;
        }
        if resolve_sample(folder, &source.path).is_file() {
            there.insert(&source.path);
        } else {
            missing.push(Missing {
                source: source.clone(),
                uses: vec![used],
            });
        }
    }
    missing
}

/// Point every bank entry and Looper's layer playing the file named `old` at `new`, keeping
/// everything else they have, and say what was pointed.
pub fn relink(song: &mut Song, old: &str, new: &Source) -> Vec<Use> {
    let mut pointed = Vec::new();
    for (number, entry) in song.bank.iter_mut() {
        let mut plays = false;
        for source in entry.sources_mut() {
            if source.path == old {
                source.clone_from(new);
                plays = true;
            }
        }
        if plays {
            pointed.push(Use::Entry(number));
        }
    }
    for (track, own) in song.tracks.iter_mut().enumerate() {
        for (layer, own) in own
            .looped
            .iter_mut()
            .flat_map(|looped| looped.layers.iter_mut().enumerate())
        {
            if own.source.path == old {
                own.source.clone_from(new);
                pointed.push(Use::Layer { track, layer });
            }
        }
    }
    pointed
}

/// Look through a folder and every folder in it, but hidden ones and links to folders, for sample
/// files with these contents, and say where each is: the first found, in name order. It stops as
/// soon as every one is found, and a file or folder that can't be read is passed over.
pub fn find_by_content(
    root: &Path,
    wanted: &HashSet<ContentHash>,
) -> HashMap<ContentHash, PathBuf> {
    let mut found = HashMap::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        if found.len() == wanted.len() {
            break;
        }
        let Ok(read) = fs::read_dir(&folder) else {
            continue;
        };
        let mut entries: Vec<_> = read.filter_map(Result::ok).collect();
        entries.sort_by_key(fs::DirEntry::file_name);
        let mut inner = Vec::new();
        for entry in entries {
            let path = entry.path();
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                inner.push(path);
                continue;
            }
            if !is_sample_file(&path) || !path.is_file() {
                continue;
            }
            if let Ok(hash) = ContentHash::of_file(&path)
                && wanted.contains(&hash)
            {
                found.entry(hash).or_insert(path);
            }
        }
        // Depth first, in name order.
        folders.extend(inner.into_iter().rev());
    }
    found
}
