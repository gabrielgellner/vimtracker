//! Ableton Live's Core Library, which songs and kits name files in by their place in it, as
//! `live:Samples/Loops/Drums/Full/Jazz Break 125 bpm.aif`, so a song made with one Live plays
//! with another edition, another version or another place (decision 498). Live's own sets do the
//! same: a `FileRef` into the library keeps its path relative to it.
//!
//! The library is the newest Live's in `/Applications`, as `vimtracker kits import-ableton`
//! finds it, looked for once and kept.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// What a stored path in Live's library starts with.
pub const PREFIX: &str = "live:";

/// Where macOS keeps its programs, where Live is looked for.
const APPLICATIONS: &str = "/Applications";

/// The library's folder within a Live's `.app`.
const IN_APP: &str = "Contents/App-Resources/Core Library";

/// The newest Live in a folder of programs, by its version and then Suite before Standard and the
/// rest, as its Core Library folder, with any links in its path followed.
pub fn newest_in(applications: &Path) -> Option<PathBuf> {
    let entries = fs::read_dir(applications).ok()?;
    let mut lives: Vec<(u32, u32, PathBuf)> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let rest = name.strip_prefix("Ableton Live ")?.strip_suffix(".app")?;
            let version: u32 = rest.split_whitespace().next()?.parse().ok()?;
            let edition = match rest.split_whitespace().nth(1) {
                Some("Suite") => 3,
                Some("Standard") => 2,
                Some(_) => 1,
                None => 0,
            };
            let library = entry.path().join(IN_APP).canonicalize().ok()?;
            library.is_dir().then_some((version, edition, library))
        })
        .collect();
    lives.sort();
    lives.pop().map(|(_, _, library)| library)
}

/// The Core Library of the newest Live in `/Applications`, if there's one, looked for the first
/// time it's asked for.
pub fn library() -> Option<&'static Path> {
    static LIBRARY: OnceLock<Option<PathBuf>> = OnceLock::new();
    LIBRARY
        .get_or_init(|| newest_in(Path::new(APPLICATIONS)))
        .as_deref()
}

/// A stored path's place in the library, if it names one: `Samples/...` from `live:Samples/...`.
pub fn in_library(stored: &str) -> Option<&str> {
    stored.strip_prefix(PREFIX)
}

/// Where a stored path in a library is, if it names one: in `library`, or where there's none, the
/// stored path as it is, which no file has, so loading it says what's missing.
pub fn resolve_in(library: Option<&Path>, stored: &str) -> Option<PathBuf> {
    let place = in_library(stored)?;
    Some(library.map_or_else(|| PathBuf::from(stored), |library| library.join(place)))
}

/// Where a stored path in Live's library is, if it names one.
pub fn resolve(stored: &str) -> Option<PathBuf> {
    resolve_in(library(), stored)
}

/// A file's stored path if it's in `library`, as `live:` and its place there. The file's path is
/// taken as it is and with its links followed, so either finds it.
pub fn store_in(library: Option<&Path>, file: &Path) -> Option<String> {
    let library = library?;
    let place = file
        .strip_prefix(library)
        .ok()
        .map(Path::to_path_buf)
        .or_else(|| {
            let real = file.canonicalize().ok()?;
            real.strip_prefix(library).ok().map(Path::to_path_buf)
        })?;
    let place = place.to_str()?;
    (!place.is_empty()).then(|| format!("{PREFIX}{place}"))
}

/// A file's stored path if it's in Live's library.
pub fn store(file: &Path) -> Option<String> {
    store_in(library(), file)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("vt-live-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn make_live(applications: &Path, app: &str) -> PathBuf {
        let library = applications.join(app).join(IN_APP);
        fs::create_dir_all(library.join("Samples/Loops")).unwrap();
        library.canonicalize().unwrap()
    }

    #[test]
    fn the_newest_live_is_found_by_version_then_edition() {
        let applications = scratch("newest");
        assert_eq!(newest_in(&applications), None);
        make_live(&applications, "Ableton Live 11 Suite.app");
        let standard = make_live(&applications, "Ableton Live 12 Standard.app");
        assert_eq!(newest_in(&applications), Some(standard));
        let suite = make_live(&applications, "Ableton Live 12 Suite.app");
        fs::create_dir_all(applications.join("Ableton Live 13 Suite.app")).unwrap();
        assert_eq!(newest_in(&applications), Some(suite), "13 has no library");
        let _ = fs::remove_dir_all(applications);
    }

    #[test]
    fn a_file_in_the_library_is_stored_by_its_place_and_found_in_another_live() {
        let applications = scratch("store");
        let suite = make_live(&applications, "Ableton Live 12 Suite.app");
        let file = suite.join("Samples/Loops/break.aif");
        fs::write(&file, b"break").unwrap();
        let stored = store_in(Some(&suite), &file).unwrap();
        assert_eq!(stored, "live:Samples/Loops/break.aif");
        assert_eq!(store_in(Some(&suite), Path::new("/samples/kick.wav")), None);
        assert_eq!(store_in(None, &file), None);

        let standard = make_live(&applications, "Ableton Live 12 Standard.app");
        assert_eq!(
            resolve_in(Some(&standard), &stored),
            Some(standard.join("Samples/Loops/break.aif"))
        );
        assert_eq!(
            resolve_in(None, &stored),
            Some(PathBuf::from(&stored)),
            "with no Live, the stored path, which isn't a file"
        );
        assert_eq!(resolve_in(Some(&standard), "samples/kick.wav"), None);
        let _ = fs::remove_dir_all(applications);
    }
}
