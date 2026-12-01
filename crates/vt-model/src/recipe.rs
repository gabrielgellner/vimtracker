//! A bank entry's recipe: the steps that render its sound into the cache, after its timeline, so
//! nothing ever writes over a file. The first is freeze, the entry or a region of it run through a
//! chain of slot effects, the same [`Insert`]s a track's slots hold, with a tail for them to ring
//! on. It's reversible: `:unfreeze` takes the step away, and the chain stays in it to edit.
//!
//! A render is known by its [`RenderKey`], a hash of everything that changes what it sounds like,
//! so a recipe undone and redone, or a song opened again, finds its render in memory or on disk
//! rather than rendering it again. Renders are never saved with the song.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use crate::bank::{ContentHash, SampleEdit, Segment, Source};
use crate::insert::Insert;
use crate::sample::SampleData;
use crate::samples::SampleId;

/// Bumped whenever a step's DSP changes what it renders, so a render made before is made again
/// rather than reused.
pub const RENDER_VERSION: u32 = 1;

/// How many frames a render works at once, fixed so a render repeats bit for bit whatever the
/// device's buffer is.
pub const RENDER_BLOCK: usize = 64;

/// How long a freeze's effects ring on after the sound, in ms, when `:freeze` isn't told.
pub const DEFAULT_TAIL_MS: u32 = 1000;

/// The longest tail a freeze can have, in ms.
pub const MAX_TAIL_MS: u32 = 60_000;

/// The steps rendered over an entry's timeline, in order. Empty for almost every entry.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recipe {
    pub steps: Vec<Step>,
}

impl Recipe {
    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }
}

/// One step of a recipe.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Step {
    /// The entry, or a region of it, run through a chain of slot effects, with a tail.
    Freeze {
        chain: Vec<Insert>,
        /// The frames run through it, at the first file's own rate, or none for all of it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        range: Option<FrameRange>,
        /// How long its effects ring on after the region, in ms.
        tail_ms: u32,
        /// What's turned round: nothing, the sound before the chain, or the effect, the sound
        /// turned round, through the chain and back. Left out of the file while it's off.
        #[serde(default, skip_serializing_if = "Reverse::is_off")]
        reverse: Reverse,
    },
}

/// What a freeze turns round (decision 497), as its strip's `Reverse` chooses.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reverse {
    /// Nothing: the region through the chain, the tail ringing on after it.
    #[default]
    Off,
    /// The sound: the region read back to front into the chain, which rings on after it, so the
    /// sound plays backwards and a reverb's tail follows it forwards.
    Sound,
    /// The effect: the region turned round, through the chain with its tail, and the whole turned
    /// back, so the sound plays forwards and a reverb's tail swells up into it from before the
    /// region, the classic reverse reverb.
    Effect,
}

impl Reverse {
    /// In the order the strip's `=` goes through them.
    pub const ALL: [Self; 3] = [Self::Off, Self::Sound, Self::Effect];

    pub fn is_off(&self) -> bool {
        *self == Self::Off
    }

    /// Its name, as the strip shows it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Sound => "Sound",
            Self::Effect => "Effect",
        }
    }
}

impl Recipe {
    /// The last step whose region holds a frame, by its place, as the sample page finds the
    /// freeze under its cursor: a later step is on top of an earlier one.
    pub fn frozen_at(&self, frame: u64) -> Option<usize> {
        self.steps.iter().rposition(|step| step.covers(frame))
    }
}

/// A stretch of an entry, from its first frame to one past its last, at its file's own rate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrameRange {
    pub start: u64,
    pub end: u64,
}

impl Step {
    /// The frames it runs through its chain, or none for the whole entry.
    pub fn range(&self) -> Option<FrameRange> {
        match self {
            Self::Freeze { range, .. } => *range,
        }
    }

    /// The frames of a sound `frames` long, at `rate`, the sample page's ruler marks frozen: its
    /// region, or the whole sound, and with its effect turned round the tail before the region
    /// too, back to the sound's start at most, as that's where the swell is heard (decisions 497
    /// and 500). A tail after the region isn't marked, as it wasn't before.
    pub fn marked(&self, frames: u64, rate: u32) -> std::ops::Range<u64> {
        let Some(range) = self.range() else {
            return 0..frames;
        };
        match self {
            Self::Freeze {
                reverse: Reverse::Effect,
                tail_ms,
                ..
            } => range.start.saturating_sub(tail_frames(*tail_ms, rate))..range.end,
            Self::Freeze { .. } => range.start..range.end,
        }
    }

    /// Whether its region holds a frame: any frame, for one over the whole entry.
    pub fn covers(&self, frame: u64) -> bool {
        self.range()
            .is_none_or(|range| (range.start..range.end).contains(&frame))
    }

    /// The seed its effects draw random numbers from: the song's, its entry's number and its own
    /// place in the recipe, so the same step renders the same each time.
    pub fn seed(song_seed: u64, entry: u8, step: usize) -> u64 {
        song_seed ^ u64::from(entry) ^ step as u64
    }

    /// Where a point lands after the step, in frames: freeze keeps every point where it was, and
    /// only adds its tail after the end.
    pub fn map_point(&self, frame: u64) -> u64 {
        match self {
            Self::Freeze { .. } => frame,
        }
    }

    /// How many frames the sound has after the step, from how many it had, at `rate`: a freeze
    /// reaching the end adds its tail, unless its effect is turned round, when the tail is before
    /// the region.
    pub fn length_after(&self, frames: u64, rate: u32) -> u64 {
        match self {
            Self::Freeze {
                reverse: Reverse::Effect,
                ..
            } => frames,
            Self::Freeze { range, tail_ms, .. } => {
                let end = range.map_or(frames, |range| range.end.min(frames));
                frames.max(end + tail_frames(*tail_ms, rate))
            }
        }
    }
}

/// How many frames a tail of this many ms lasts at `rate`.
pub fn tail_frames(tail_ms: u32, rate: u32) -> u64 {
    u64::from(tail_ms) * u64::from(rate) / 1000
}

/// What a render is known by: 128 bits of XXH3 over its sources' content, its timeline, its
/// recipe, the song's seed and tempo, its entry's number and [`RENDER_VERSION`]. The engine's rate
/// is added for the file on disk ([`RenderKey::file_name`]), as the pool holds one rate's sounds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RenderKey(pub u128);

impl fmt::Display for RenderKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:032x}", self.0)
    }
}

/// What a render is made from, apart from its sources' audio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RenderContext {
    pub seed: u64,
    pub millibpm: u32,
    pub entry: u8,
}

impl RenderKey {
    /// The key of an edit's render, if it has a recipe.
    pub fn of(edit: &SampleEdit, context: RenderContext) -> Option<Self> {
        Self::versioned(edit, context, RENDER_VERSION)
    }

    /// The same, at a version of the steps' DSP, for showing a new version renders again.
    pub fn versioned(edit: &SampleEdit, context: RenderContext, version: u32) -> Option<Self> {
        if edit.recipe.is_empty() {
            return None;
        }
        // A file is known by its content, not where it is, so a moved file finds its render.
        let segments: Vec<Segment> = edit
            .timeline
            .segments
            .iter()
            .map(|segment| Segment {
                source: Source {
                    path: String::new(),
                    hash: segment.source.hash,
                },
                ..segment.clone()
            })
            .collect();
        let described = ron::to_string(&(segments, &edit.recipe)).ok()?;
        let mut bytes = Vec::with_capacity(described.len() + 32);
        bytes.extend_from_slice(b"VTRK");
        bytes.extend_from_slice(&version.to_le_bytes());
        bytes.extend_from_slice(&context.seed.to_le_bytes());
        bytes.extend_from_slice(&context.millibpm.to_le_bytes());
        bytes.push(context.entry);
        bytes.extend_from_slice(described.as_bytes());
        Some(Self(xxhash_rust::xxh3::xxh3_128(&bytes)))
    }

    /// Its file's name in the renders folder, at the engine's rate.
    pub fn file_name(self, rate: u32) -> String {
        format!("{self}-{rate}.wav")
    }
}

/// The folder renders are kept in: `vimtracker/renders` in the program's cache folder,
/// `~/Library/Caches` on macOS or `$XDG_CACHE_HOME` if it's set.
pub fn renders_folder() -> Option<PathBuf> {
    Some(crate::analysis::program_cache_folder()?.join("renders"))
}

/// A render read from the renders folder, if it's there and whole, marking it as just used so the
/// disk's limit takes it last.
pub fn read_render(folder: &Path, key: RenderKey, rate: u32) -> Option<SampleData> {
    let path = folder.join(key.file_name(rate));
    let mut reader = hound::WavReader::open(&path).ok()?;
    let spec = reader.spec();
    if spec.channels != 2
        || spec.sample_rate != rate
        || spec.sample_format != hound::SampleFormat::Float
        || spec.bits_per_sample != 32
    {
        return None;
    }
    let samples: Vec<f32> = reader.samples::<f32>().collect::<Result<_, _>>().ok()?;
    let frames = samples
        .as_chunks::<2>()
        .0
        .iter()
        .map(|frame| [frame[0], frame[1]])
        .collect();
    if let Ok(file) = fs::File::options().append(true).open(&path) {
        let _ = file.set_modified(SystemTime::now());
    }
    Some(SampleData { frames })
}

/// Keep a render in the renders folder, as 32-bit float stereo WAV at the engine's rate, written
/// whole through a temporary file so a reader never sees half of one.
pub fn write_render(
    folder: &Path,
    key: RenderKey,
    rate: u32,
    data: &SampleData,
) -> Result<(), String> {
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: rate,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut bytes = io::Cursor::new(Vec::with_capacity(data.frames.len() * 8 + 64));
    {
        let mut writer =
            hound::WavWriter::new(&mut bytes, spec).map_err(|error| error.to_string())?;
        for frame in &data.frames {
            for sample in frame {
                writer
                    .write_sample(*sample)
                    .map_err(|error| error.to_string())?;
            }
        }
        writer.finalize().map_err(|error| error.to_string())?;
    }
    let path = folder.join(key.file_name(rate));
    crate::ron_file::write_atomic(&path, bytes.into_inner()).map_err(|error| error.to_string())
}

/// Keep the renders folder within `limit` bytes, taking away the files used longest ago first.
/// Gives how many were taken away.
pub fn trim_renders(folder: &Path, limit: u64) -> usize {
    let Ok(read) = fs::read_dir(folder) else {
        return 0;
    };
    let mut files: Vec<(SystemTime, u64, PathBuf)> = read
        .flatten()
        .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "wav"))
        .filter_map(|entry| {
            let meta = entry.metadata().ok()?;
            Some((meta.modified().ok()?, meta.len(), entry.path()))
        })
        .collect();
    let mut total: u64 = files.iter().map(|(_, size, _)| size).sum();
    files.sort();
    let mut removed = 0;
    for (_, size, path) in files {
        if total <= limit {
            break;
        }
        if fs::remove_file(&path).is_ok() {
            total -= size;
            removed += 1;
        }
    }
    removed
}

/// What the pool holds that it can let go of and make again: a recipe's render, a timeline's
/// composition, by the hash its path in the pool is made from, or a file's decoded frames, by
/// their ID in the pool (#287).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Remade {
    Render(RenderKey),
    Composed(ContentHash),
    Decoded(SampleId),
}

/// What it costs to make a sound again, which is the order the memory budget lets go in, the
/// cheapest first, as the Deluge steals from its queues: another song's data before the current
/// song's, and its percussive cache, much work to make again, last (#287).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Cost {
    /// Nothing in the song or its undo history refers to it: another project's, or a sound the
    /// song has left behind.
    Unused,
    /// A cheap render: a timeline's composition, a copy of its files' frames with a crossfade at
    /// each join.
    Cheap,
    /// A file's frames, which can be decoded from it again.
    Decoded,
    /// An expensive render: a recipe's, which runs a chain of effects over the whole sound.
    Expensive,
}

impl Remade {
    /// What it costs to make again, if the song refers to it.
    pub fn cost(self) -> Cost {
        match self {
            Self::Composed(_) => Cost::Cheap,
            Self::Decoded(_) => Cost::Decoded,
            Self::Render(_) => Cost::Expensive,
        }
    }
}

/// The renders, compositions and decoded files held in memory, by how recently each was played or
/// asked for, for keeping them within one budget. Those the song plays are pinned, and never let
/// go of.
#[derive(Debug, Clone, Default)]
pub struct MemoryTier {
    held: HashMap<Remade, Held>,
    clock: u64,
}

#[derive(Debug, Clone, Copy)]
struct Held {
    bytes: u64,
    used: u64,
}

impl MemoryTier {
    /// Note a sound in memory, or note that it's been used again.
    pub fn touch(&mut self, key: Remade, bytes: u64) {
        self.clock += 1;
        let used = self.clock;
        self.held
            .entry(key)
            .and_modify(|held| held.used = used)
            .or_insert(Held { bytes, used });
    }

    /// Note that a sound's been let go of.
    pub fn forget(&mut self, key: Remade) {
        self.held.remove(&key);
    }

    /// How many bytes the sounds held take.
    pub fn bytes(&self) -> u64 {
        self.held.values().map(|held| held.bytes).sum()
    }

    pub fn holds(&self, key: Remade) -> bool {
        self.held.contains_key(&key)
    }

    /// Every sound held.
    pub fn keys(&self) -> impl Iterator<Item = Remade> + '_ {
        self.held.keys().copied()
    }

    /// The sounds to let go of to come within `limit` bytes: the cheapest to make again first,
    /// what `unused` says nothing refers to before all else, and in each class the one used
    /// longest ago first. Never one pinned, and never one `kept` says can't go yet, as a voice is
    /// still playing it. The pinned alone can be over the limit, and then they're all that's left.
    pub fn over(
        &self,
        limit: u64,
        pinned: &HashSet<Remade>,
        kept: impl Fn(Remade) -> bool,
        unused: impl Fn(Remade) -> bool,
    ) -> Vec<Remade> {
        let mut total = self.bytes();
        if total <= limit {
            return Vec::new();
        }
        let mut loose: Vec<(Cost, u64, Remade, u64)> = self
            .held
            .iter()
            .filter(|(key, _)| !pinned.contains(key) && !kept(**key))
            .map(|(key, held)| {
                let cost = if unused(*key) {
                    Cost::Unused
                } else {
                    key.cost()
                };
                (cost, held.used, *key, held.bytes)
            })
            .collect();
        loose.sort();
        let mut dropped = Vec::new();
        for (_, _, key, bytes) in loose {
            if total <= limit {
                break;
            }
            total -= bytes;
            dropped.push(key);
        }
        dropped
    }
}

/// How many bytes a sound takes in memory.
pub fn sound_bytes(data: &SampleData) -> u64 {
    (data.frames.len() * std::mem::size_of::<[f32; 2]>()) as u64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bank::BankEntry;

    fn frozen(tail_ms: u32) -> SampleEdit {
        let mut edit = BankEntry::of_file("a.wav", ContentHash(7)).edit;
        edit.recipe.steps.push(Step::Freeze {
            chain: vec![Insert::Empty],
            range: None,
            tail_ms,
            reverse: Reverse::Off,
        });
        edit
    }

    const CONTEXT: RenderContext = RenderContext {
        seed: 1,
        millibpm: 120_000,
        entry: 1,
    };

    #[test]
    fn a_key_follows_what_changes_the_sound_and_not_where_the_file_is() {
        let edit = frozen(100);
        let key = RenderKey::of(&edit, CONTEXT).unwrap();
        assert_eq!(
            RenderKey::of(&edit, CONTEXT),
            Some(key),
            "the same each time"
        );
        let mut moved = edit.clone();
        moved.timeline.segments[0].source.path = "elsewhere/a.wav".to_owned();
        assert_eq!(RenderKey::of(&moved, CONTEXT), Some(key));
        let mut changed = edit.clone();
        changed.timeline.segments[0].source.hash = ContentHash(8);
        assert_ne!(RenderKey::of(&changed, CONTEXT), Some(key));
        assert_ne!(RenderKey::of(&frozen(200), CONTEXT), Some(key));
        let other = RenderContext { seed: 2, ..CONTEXT };
        assert_ne!(RenderKey::of(&edit, other), Some(key));
        assert_ne!(
            RenderKey::versioned(&edit, CONTEXT, RENDER_VERSION + 1),
            Some(key),
            "a new version of the DSP renders again"
        );
        assert_eq!(
            RenderKey::of(&BankEntry::of_file("a", ContentHash(7)).edit, CONTEXT),
            None
        );
        assert_ne!(key.file_name(44_100), key.file_name(48_000));
    }

    #[test]
    fn a_freeze_keeps_its_points_and_adds_its_tail() {
        let step = &frozen(500).recipe.steps[0];
        assert_eq!(step.map_point(1234), 1234);
        assert_eq!(step.length_after(48_000, 48_000), 72_000);
        let inside = Step::Freeze {
            chain: Vec::new(),
            range: Some(FrameRange { start: 0, end: 100 }),
            tail_ms: 1,
            reverse: Reverse::Off,
        };
        assert_eq!(
            inside.length_after(48_000, 48_000),
            48_000,
            "the tail is inside"
        );
        let mut swelled = step.clone();
        let Step::Freeze { reverse, .. } = &mut swelled;
        *reverse = Reverse::Effect;
        assert_eq!(
            swelled.length_after(48_000, 48_000),
            48_000,
            "the effect turned round puts its tail before the region"
        );
    }

    #[test]
    fn an_effect_turned_round_marks_its_tail_before_the_region() {
        let region = |start, reverse| Step::Freeze {
            chain: Vec::new(),
            range: Some(FrameRange {
                start,
                end: start + 1000,
            }),
            tail_ms: 500,
            reverse,
        };
        assert_eq!(
            region(48_000, Reverse::Off).marked(96_000, 48_000),
            48_000..49_000
        );
        assert_eq!(
            region(48_000, Reverse::Sound).marked(96_000, 48_000),
            48_000..49_000
        );
        assert_eq!(
            region(48_000, Reverse::Effect).marked(96_000, 48_000),
            24_000..49_000,
            "half a second before it"
        );
        assert_eq!(
            region(10_000, Reverse::Effect).marked(96_000, 48_000),
            0..11_000,
            "back to the start at most"
        );
        assert_eq!(
            frozen(500).recipe.steps[0].marked(96_000, 48_000),
            0..96_000
        );
    }

    #[test]
    fn the_freeze_under_a_frame_is_the_last_whose_region_holds_it() {
        let region = |start, end| Step::Freeze {
            chain: Vec::new(),
            range: Some(FrameRange { start, end }),
            tail_ms: 0,
            reverse: Reverse::Off,
        };
        let recipe = Recipe {
            steps: vec![region(0, 100), region(50, 150)],
        };
        assert_eq!(recipe.frozen_at(10), Some(0));
        assert_eq!(recipe.frozen_at(60), Some(1), "the later is on top");
        assert_eq!(recipe.frozen_at(149), Some(1));
        assert_eq!(recipe.frozen_at(150), None);
        assert_eq!(frozen(0).recipe.frozen_at(1_000_000), Some(0));
    }

    #[test]
    fn reverse_is_left_out_of_the_file_while_its_off_and_each_other_renders_again() {
        let edit = frozen(10);
        let written = ron::to_string(&edit.recipe).unwrap();
        assert!(!written.contains("reverse"), "{written}");
        assert_eq!(ron::from_str::<Recipe>(&written).unwrap(), edit.recipe);
        let mut keys = vec![RenderKey::of(&edit, CONTEXT)];
        for (turned, text) in [
            (Reverse::Sound, "reverse:Sound"),
            (Reverse::Effect, "reverse:Effect"),
        ] {
            let mut reversed = edit.clone();
            let Step::Freeze { reverse, .. } = &mut reversed.recipe.steps[0];
            *reverse = turned;
            let written = ron::to_string(&reversed.recipe).unwrap();
            assert!(written.contains(text), "{written}");
            assert_eq!(ron::from_str::<Recipe>(&written).unwrap(), reversed.recipe);
            keys.push(RenderKey::of(&reversed, CONTEXT));
        }
        assert_ne!(keys[0], keys[1]);
        assert_ne!(keys[1], keys[2]);
        assert_ne!(keys[0], keys[2]);
    }

    #[test]
    fn the_memory_budget_lets_go_of_the_oldest_and_never_the_songs() {
        let key = |at: u128| Remade::Render(RenderKey(at));
        let mut tier = MemoryTier::default();
        for at in 1..=3 {
            tier.touch(key(at), 100);
        }
        tier.touch(Remade::Composed(ContentHash(4)), 100);
        tier.touch(key(1), 100);
        let pinned: HashSet<Remade> = [key(2)].into();
        // 400 bytes held, 250 allowed: 2 is the song's, so 3 and then the composition go, 1 being
        // newer.
        let used = |_| false;
        assert_eq!(
            tier.over(250, &pinned, |_| false, used),
            [Remade::Composed(ContentHash(4)), key(3)],
            "the cheap composition first"
        );
        assert_eq!(
            tier.over(
                250,
                &pinned,
                |held| held == Remade::Composed(ContentHash(4)),
                used
            ),
            [key(3), key(1)],
            "one still playing stays"
        );
        let all: HashSet<Remade> = tier.keys().collect();
        assert!(
            tier.over(0, &all, |_| false, used).is_empty(),
            "the song's alone stay"
        );
    }

    /// The budget lets go of what's cheapest to make again first: what nothing refers to, then
    /// compositions, then decoded files, then recipes' renders, the oldest first in each, and
    /// never what's pinned (#287).
    #[test]
    fn the_memory_budget_lets_go_by_the_cost_to_make_again() {
        let render = |at: u128| Remade::Render(RenderKey(at));
        let composed = |at: u128| Remade::Composed(ContentHash(at));
        let decoded = Remade::Decoded;
        let mut tier = MemoryTier::default();
        // Touched in this order, so within a class the oldest shows going first.
        let held = [
            render(1),
            decoded(2),
            composed(3),
            render(4),
            decoded(5),
            composed(6),
            decoded(7),
            render(8),
        ];
        for key in held {
            tier.touch(key, 10);
        }
        let pinned: HashSet<Remade> = [decoded(5), render(8)].into();
        let unused = |key: Remade| key == render(4) || key == decoded(7);
        assert_eq!(
            tier.over(0, &pinned, |_| false, unused),
            [
                render(4),
                decoded(7),
                composed(3),
                composed(6),
                decoded(2),
                render(1)
            ]
        );
        // Only as many go as bring it within the limit: 80 bytes held, 50 allowed.
        assert_eq!(
            tier.over(50, &pinned, |_| false, unused),
            [render(4), decoded(7), composed(3)]
        );
        assert!(tier.over(80, &pinned, |_| false, unused).is_empty());
    }

    #[test]
    fn the_disk_limit_takes_away_the_oldest_files_and_a_read_keeps_one() {
        let folder = std::env::temp_dir().join(format!("vt-renders-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        let data = SampleData {
            frames: vec![[0.25, -0.25]; 100],
        };
        let now = SystemTime::now();
        for at in 1..=3_u128 {
            write_render(&folder, RenderKey(at), 48_000, &data).unwrap();
            let path = folder.join(RenderKey(at).file_name(48_000));
            let file = fs::File::options().append(true).open(path).unwrap();
            let age = std::time::Duration::from_secs(1000 - at as u64 * 100);
            file.set_modified(now - age).unwrap();
        }
        // Reading the oldest makes it the newest.
        assert_eq!(read_render(&folder, RenderKey(1), 48_000), Some(data));
        assert_eq!(
            read_render(&folder, RenderKey(1), 44_100),
            None,
            "another rate"
        );
        let size = fs::metadata(folder.join(RenderKey(1).file_name(48_000)))
            .unwrap()
            .len();
        assert_eq!(trim_renders(&folder, size * 2), 1);
        assert!(
            read_render(&folder, RenderKey(2), 48_000).is_none(),
            "the oldest went"
        );
        assert!(read_render(&folder, RenderKey(3), 48_000).is_some());
        assert!(read_render(&folder, RenderKey(1), 48_000).is_some());
        fs::remove_dir_all(&folder).unwrap();
    }
}
