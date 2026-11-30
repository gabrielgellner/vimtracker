//! The Looper machine as the app sees it (#289): the buffers it keeps the engine's Loopers
//! supplied with, and what's said of them on the screen.
//!
//! - **Buffers.** Each Looper track is kept two buffers ahead, each in the pool under the file it
//!   will be written to, with room made here for the loop and some seconds more, so the audio
//!   thread never allocates. A pass that takes one is followed by another.
//! - **Layers.** A pass done comes back with its tail, is written to the project's `samples/` as a
//!   32-bit float WAV, in stereo so it reads back as it played, and goes into the track's loop as
//!   an undo step of its own; a new loop replaces the one before as one step. Past
//!   [`MOST_LAYERS`](vt_model::looper::MOST_LAYERS), the two oldest are rendered into one, as they
//!   sounded, in the same step.
//! - **Unkept loops are saved** with the song, as their layers are files in `samples/` from the
//!   moment they're done; `:looper keep` renders the loop once round into a new bank entry, so the
//!   sample page can slice, cut and freeze it. Files written this session that the saved song
//!   doesn't play are removed on quitting, as recordings are.

use std::path::PathBuf;

use vt_engine::looper::{Blank, LoopMode, LooperShown};
use vt_model::looper::LoopAction;

/// A buffer given to a Looper, and where it will be written.
#[derive(Debug)]
pub struct Supplied {
    pub track: usize,
    pub blank: Blank,
    /// The path its layer will play, its file, and the project it's in, if the song is saved.
    pub path: String,
    pub(crate) file: PathBuf,
    pub(crate) folder: Option<PathBuf>,
}

/// The Loopers' buffers.
#[derive(Debug, Default)]
pub struct Looping {
    /// Given to a Looper, not yet taken by a pass.
    pub supplied: Vec<Supplied>,
    /// Taken by a pass, being written.
    pub taken: Vec<Supplied>,
    /// Whether the audio refused a buffer, so another isn't made each frame until the audio
    /// changes.
    pub(crate) refused: bool,
}

/// What `:looper` asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LooperLine {
    /// What `Space L` does next.
    Next,
    Do(LoopAction),
    /// Take the loop away, as an undo step.
    Clear,
    /// Keep the loop as a new bank entry.
    Keep,
}

/// A Looper's state as the status line shows it: what it does, and its layers or seconds.
pub(crate) fn shown(looper: &LooperShown, rate: u32) -> String {
    let rate = f64::from(rate.max(1));
    match looper.mode {
        LoopMode::Recording => format!("LPR Rec {:.1}s", looper.recorded as f64 / rate),
        LoopMode::Overdubbing => format!("LPR Dub {}", looper.layers + 1),
        LoopMode::Playing => format!("LPR Play {}", looper.layers),
        LoopMode::Stopped => format!("LPR Stop {}", looper.layers),
    }
}
