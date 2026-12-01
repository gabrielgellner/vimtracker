//! Undo and redo, as a list of song versions that share unchanged data, and a version held aside
//! by `:snap` to swap with, after the Hapax's Snapshot (decision 502).

use std::sync::Arc;

use crate::constants::HISTORY_LIMIT;
use crate::song::Song;

/// The current song and the versions around it, and the one `:snap` holds aside, if any.
#[derive(Debug, Clone)]
pub struct History {
    current: Arc<Song>,
    past: Vec<Version>,
    future: Vec<Version>,
    limit: usize,
    /// The version `:snap` keeps aside to swap with. It's held for the session only, never saved.
    held: Option<Arc<Song>>,
}

/// A version to undo or redo to, and whether the step between it and the current side was a
/// `:snap` swap, which undoing or redoing swaps back, the held version with it.
#[derive(Debug, Clone)]
struct Version {
    song: Arc<Song>,
    swap: bool,
}

/// What `:snap` did to the song.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Snapped {
    /// Kept the current version aside, as there was none held.
    Kept,
    /// Swapped the current version with the one held, as an undo step.
    Swapped,
    /// Found the one held the same as the current version, so changed nothing.
    Same,
}

impl History {
    /// Start with a song and no undo steps.
    pub fn new(song: Arc<Song>) -> Self {
        Self::with_limit(song, HISTORY_LIMIT)
    }

    /// Start with a chosen number of undo steps kept.
    pub fn with_limit(song: Arc<Song>, limit: usize) -> Self {
        Self {
            current: song,
            past: Vec::new(),
            future: Vec::new(),
            limit,
            held: None,
        }
    }

    /// The current version.
    pub fn current(&self) -> &Arc<Song> {
        &self.current
    }

    /// Make a new version current, dropping the oldest past the limit, and clearing redo. One the
    /// same as the current version isn't a new one, as an edit that changed nothing makes: it
    /// leaves no undo step and redo as it was, and says so with false.
    pub fn commit(&mut self, song: Arc<Song>) -> bool {
        // `Arc`'s `==` checks the pointer first, so the tracks a version shares with the last
        // aren't compared, nor the chains and phrases of a track the edit copied, only what it
        // changed in that track: its own fields and settings, and the phrases it copied.
        if song == self.current {
            return false;
        }
        self.step_to(song, false);
        true
    }

    /// Make a version current as an undo step, a swap or not.
    fn step_to(&mut self, song: Arc<Song>, swap: bool) {
        let left = std::mem::replace(&mut self.current, song);
        self.past.push(Version { song: left, swap });
        if self.past.len() > self.limit {
            self.past.remove(0);
        }
        self.future.clear();
    }

    /// Go back one version, if there is one. Going back over a swap swaps the held version back
    /// too, so it's the one left.
    pub fn undo(&mut self) -> Option<&Arc<Song>> {
        let previous = self.past.pop()?;
        let left = std::mem::replace(&mut self.current, previous.song);
        if previous.swap {
            self.held = Some(Arc::clone(&left));
        }
        self.future.push(Version {
            song: left,
            swap: previous.swap,
        });
        Some(&self.current)
    }

    /// Go forward one version, if there is one, a swap swapping the held version too.
    pub fn redo(&mut self) -> Option<&Arc<Song>> {
        let next = self.future.pop()?;
        let left = std::mem::replace(&mut self.current, next.song);
        if next.swap {
            self.held = Some(Arc::clone(&left));
        }
        self.past.push(Version {
            song: left,
            swap: next.swap,
        });
        Some(&self.current)
    }

    /// Take back the last version as if it was never made, as for an edit that turns out not to
    /// have been meant: the one before becomes current and the one taken back is dropped, not kept
    /// to redo. What was already there to redo stays, so call it straight after the commit it
    /// takes back, when there's nothing to redo.
    pub fn take_back(&mut self) -> Option<&Arc<Song>> {
        let previous = self.past.pop()?;
        let left = std::mem::replace(&mut self.current, previous.song);
        if previous.swap {
            self.held = Some(left);
        }
        Some(&self.current)
    }

    /// `:snap`: keep the current version aside if none is held, or else swap it with the one
    /// held, as an undo step, so the one swapped away from is held in its place (decision 502).
    pub fn snap(&mut self) -> Snapped {
        let Some(held) = self.held.take() else {
            self.held = Some(Arc::clone(&self.current));
            return Snapped::Kept;
        };
        if held == self.current {
            self.held = Some(held);
            return Snapped::Same;
        }
        self.step_to(held, true);
        self.held = self.past.last().map(|version| Arc::clone(&version.song));
        Snapped::Swapped
    }

    /// `:snap take`: keep the current version aside in place of any held, which is dropped.
    pub fn keep_aside(&mut self) {
        self.held = Some(Arc::clone(&self.current));
    }

    /// `:snap drop`: let go of the version held, giving whether there was one.
    pub fn drop_held(&mut self) -> bool {
        self.held.take().is_some()
    }

    /// The version `:snap` holds aside to swap with, if any.
    pub fn held(&self) -> Option<&Arc<Song>> {
        self.held.as_ref()
    }

    /// Change the current version without adding an undo step, while something is being previewed.
    pub fn replace_current(&mut self, song: Arc<Song>) {
        self.current = song;
    }

    /// Change every version, past, current and to come, and the one held aside, that a change
    /// says it changes, without adding an undo step: for what's learned about something after the
    /// edit that made it, as a recording's length is once it stops, so going back and forth never
    /// finds it half made.
    pub fn amend(&mut self, mut change: impl FnMut(&Song) -> Option<Song>) {
        let versions = self
            .past
            .iter_mut()
            .map(|version| &mut version.song)
            .chain(std::iter::once(&mut self.current))
            .chain(self.future.iter_mut().map(|version| &mut version.song))
            .chain(self.held.as_mut());
        for version in versions {
            if let Some(changed) = change(version) {
                *version = Arc::new(changed);
            }
        }
    }

    /// Make everything since an earlier undo depth a single undo step, keeping the current version.
    pub fn squash_to(&mut self, depth: usize) {
        self.past.truncate(depth + 1);
    }

    /// Every version held, to undo to, current, to redo and aside, as `:clean` looks through them
    /// for the files any of them plays.
    pub fn versions(&self) -> impl Iterator<Item = &Arc<Song>> {
        self.past
            .iter()
            .map(|version| &version.song)
            .chain(std::iter::once(&self.current))
            .chain(self.future.iter().map(|version| &version.song))
            .chain(self.held.as_ref())
    }

    /// How many undo steps are held.
    pub fn undo_depth(&self) -> usize {
        self.past.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amending_changes_every_version_it_says_without_an_undo_step() {
        let mut song = Song::new(1);
        song.millibpm = 90_000;
        let mut history = History::new(Arc::new(song.clone()));
        for millibpm in [100_000, 110_000, 120_000] {
            song.millibpm = millibpm;
            history.commit(Arc::new(song.clone()));
        }
        history.undo();
        let depth = history.undo_depth();
        // Every version faster than 100 BPM goes 5 faster.
        history.amend(|song| {
            (song.millibpm > 100_000).then(|| {
                let mut faster = song.clone();
                faster.millibpm += 5000;
                faster
            })
        });
        assert_eq!(history.undo_depth(), depth);
        assert_eq!(history.current().millibpm, 115_000);
        assert_eq!(history.redo().unwrap().millibpm, 125_000);
        history.undo();
        history.undo();
        assert_eq!(history.current().millibpm, 100_000);
    }

    fn at(millibpm: u32) -> Arc<Song> {
        let mut song = Song::new(1);
        song.millibpm = millibpm;
        Arc::new(song)
    }

    #[test]
    fn snap_keeps_the_version_aside_then_swaps_with_it_as_an_undo_step() {
        let mut history = History::new(at(100_000));
        assert_eq!(history.snap(), Snapped::Kept);
        assert_eq!(history.undo_depth(), 0, "keeping one aside isn't an edit");
        history.commit(at(110_000));
        history.commit(at(120_000));
        assert_eq!(history.snap(), Snapped::Swapped);
        assert_eq!(history.current().millibpm, 100_000);
        assert_eq!(history.held().unwrap().millibpm, 120_000);
        assert_eq!(history.undo_depth(), 3, "a swap is an undo step");
        assert_eq!(history.snap(), Snapped::Swapped);
        assert_eq!(history.current().millibpm, 120_000);
        assert_eq!(history.held().unwrap().millibpm, 100_000);
        // Undoing a swap swaps back, the version held with it, and redoing swaps again.
        history.undo();
        assert_eq!(history.current().millibpm, 100_000);
        assert_eq!(history.held().unwrap().millibpm, 120_000);
        history.undo();
        assert_eq!(history.current().millibpm, 120_000);
        assert_eq!(history.held().unwrap().millibpm, 100_000);
        // An edit's undo leaves the version held alone.
        history.undo();
        assert_eq!(history.current().millibpm, 110_000);
        assert_eq!(history.held().unwrap().millibpm, 100_000);
        history.redo();
        history.redo();
        assert_eq!(history.current().millibpm, 100_000);
        assert_eq!(history.held().unwrap().millibpm, 120_000);
    }

    #[test]
    fn snap_with_the_same_version_held_changes_nothing() {
        let mut history = History::new(at(100_000));
        history.snap();
        assert_eq!(history.snap(), Snapped::Same);
        assert_eq!(history.undo_depth(), 0);
        history.commit(at(110_000));
        history.keep_aside();
        assert_eq!(history.held().unwrap().millibpm, 110_000, "taken again");
        assert!(history.drop_held());
        assert!(history.held().is_none());
        assert!(!history.drop_held());
        assert_eq!(history.snap(), Snapped::Kept);
    }

    #[test]
    fn the_version_held_is_amended_and_counted_among_the_versions() {
        let mut history = History::new(at(100_000));
        history.snap();
        history.commit(at(110_000));
        assert_eq!(history.versions().count(), 3);
        history.amend(|song| {
            (song.millibpm == 100_000).then(|| {
                let mut faster = song.clone();
                faster.millibpm = 105_000;
                faster
            })
        });
        assert_eq!(history.held().unwrap().millibpm, 105_000);
    }
}
