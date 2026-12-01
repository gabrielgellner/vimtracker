//! The session's sample pool.
//!
//! The pool only grows during a session and IDs stay stable, so a playing voice can keep its
//! sample until it ends. Replaced samples stay in memory until the project reloads.
//!
//! A sample being recorded is in the pool too, as frames that grow while they're played, until
//! it's finished and its sound takes their place under the same ID, so a voice playing it carries
//! on.
//!
//! A file opened lazily is in the pool from its start too, as chunks its decoder fills in the
//! background, until it's whole and its sound takes their place under the same ID (#287).
//!
//! It also keeps each file's analysis, by content, once it's read or worked out, and the renders
//! of bank entries' recipes, by their keys. To keep within its memory budget it lets go of what it
//! can make again, renders, compositions and decoded files the song doesn't play: the place is
//! emptied in the next pool and its ID never given again, while the versions before still hold the
//! sound for any voice that was playing it.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use crate::analysis::Analysis;
use crate::bank::ContentHash;
use crate::growing::Growing;
use crate::recipe::RenderKey;
use crate::sample::{SampleData, SampleError, load_sample_with_info};

/// A sample's stable place in the pool.
pub type SampleId = u32;

/// The rate a sample's file was recorded at and the rate it was converted to, so a point in the
/// file's own frames can be found in the pool's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rates {
    pub file: u32,
    pub loaded: u32,
}

impl Rates {
    /// The same rate on both sides, for a sample made at the program's rate.
    pub const SAME: Self = Self { file: 1, loaded: 1 };

    /// The file's own rate, for a sample loaded at a program's rate of `program`: [`Rates::SAME`]
    /// is a sample made at the program's rate.
    pub fn file_rate(self, program: u32) -> u32 {
        if self == Self::SAME {
            program
        } else {
            self.file
        }
    }

    /// The rates of a render made `scale` times as long as the sound at these rates, as a recipe's
    /// stretch makes it, so a point of the file lands on the same sound in the render: each side
    /// multiplied up as far as `u32` leaves room for, to keep the scale to a billionth or better.
    /// A scale of 1 leaves them as they are.
    #[allow(clippy::float_cmp, reason = "a scale of exactly 1 is no stretch")]
    pub fn stretched(self, scale: f64) -> Self {
        if scale == 1.0 || !scale.is_finite() || scale <= 0.0 {
            return self;
        }
        // Room for the loaded side at the longest stretch, four times as long, with some over.
        let widest = u64::from(self.file.max(self.loaded).max(1)) * 8;
        let by = (u64::from(u32::MAX) / widest).max(1);
        let loaded = (f64::from(self.loaded) * by as f64 * scale).round();
        Self {
            file: (u64::from(self.file) * by) as u32,
            loaded: loaded.clamp(1.0, f64::from(u32::MAX)) as u32,
        }
    }

    /// The pool's frame for a frame of the file, to the nearest, or the last there could be for
    /// one too far on to count.
    pub fn loaded_frame(self, frame: u64) -> u64 {
        let file = u128::from(self.file.max(1));
        let loaded = (u128::from(frame) * u128::from(self.loaded) + file / 2) / file;
        u64::try_from(loaded).unwrap_or(u64::MAX)
    }

    /// The file's frame for a frame of the pool's, to the nearest.
    pub fn file_frame(self, frame: u64) -> u64 {
        Rates {
            file: self.loaded,
            loaded: self.file,
        }
        .loaded_frame(frame)
    }
}

/// A sample's sound: loaded whole, still being written, or a file still being decoded, whose
/// length is known before its frames are (#287).
#[derive(Debug, Clone)]
pub enum Sound {
    Loaded(Arc<SampleData>),
    Growing(Arc<Growing>),
    Decoding(Arc<Growing>),
}

/// Loaded sounds are equal by their frames, and growing ones only if they're the same.
impl PartialEq for Sound {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Loaded(one), Self::Loaded(other)) => one == other,
            (Self::Growing(one), Self::Growing(other))
            | (Self::Decoding(one), Self::Decoding(other)) => Arc::ptr_eq(one, other),
            _ => false,
        }
    }
}

impl Sound {
    /// Whether it's the very same sound as another, not only the same frames.
    pub fn same(&self, other: &Sound) -> bool {
        match (self, other) {
            (Self::Loaded(one), Self::Loaded(other)) => Arc::ptr_eq(one, other),
            (Self::Growing(one), Self::Growing(other))
            | (Self::Decoding(one), Self::Decoding(other)) => Arc::ptr_eq(one, other),
            _ => false,
        }
    }

    /// Its frames, to read.
    #[inline]
    pub(crate) fn frames(&self) -> Frames<'_> {
        match self {
            Self::Loaded(data) => Frames::Loaded(&data.frames),
            Self::Growing(growing) => Frames::Growing(growing),
            Self::Decoding(growing) => Frames::Decoding(growing),
        }
    }

    /// The whole sound, once it's loaded.
    pub fn loaded(&self) -> Option<&Arc<SampleData>> {
        match self {
            Self::Loaded(data) => Some(data),
            Self::Growing(_) | Self::Decoding(_) => None,
        }
    }

    /// How many frames it has: all of them loaded, as many as a recording can grow to, or as many
    /// as a file still decoding will have.
    pub fn length(&self) -> u64 {
        match self {
            Self::Loaded(data) => data.frames.len() as u64,
            Self::Growing(growing) => growing.capacity(),
            Self::Decoding(growing) => growing.length().unwrap_or(0),
        }
    }

    /// Whether it's a file still being decoded.
    pub fn is_decoding(&self) -> bool {
        matches!(self, Self::Decoding(_))
    }

    /// How many bytes it takes in memory: a recording's as far as it's written, and a file still
    /// decoding as it will once it's whole.
    pub fn bytes(&self) -> u64 {
        let frames = match self {
            Self::Growing(growing) => growing.written(),
            _ => self.length(),
        };
        frames * std::mem::size_of::<[f32; 2]>() as u64
    }
}

/// A sample's frames as a voice reads them, loaded, growing or decoding.
#[derive(Debug, Clone, Copy)]
pub enum Frames<'a> {
    Loaded(&'a [[f32; 2]]),
    Growing(&'a Growing),
    /// A file still being decoded, whose frames come in from its start.
    Decoding(&'a Growing),
}

impl<'a> From<&'a SampleData> for Frames<'a> {
    fn from(data: &'a SampleData) -> Self {
        Self::Loaded(&data.frames)
    }
}

impl Frames<'_> {
    /// A frame and the one after it, for interpolating between them, if the first is there: the
    /// first again for the second at the end. A growing sample has only what's written, and one
    /// decoding only what's written with the frame after it.
    #[inline]
    pub fn pair(self, index: usize) -> Option<([f32; 2], [f32; 2])> {
        match self {
            Self::Loaded(frames) => {
                let first = *frames.get(index)?;
                Some((first, frames.get(index + 1).copied().unwrap_or(first)))
            }
            Self::Growing(growing) | Self::Decoding(growing) => growing.pair(index),
        }
    }

    /// For a file still decoding, how many frames it will have: a frame before that a voice can't
    /// read yet is one it waits for, not the end.
    #[inline]
    pub fn decoding(self) -> Option<u64> {
        match self {
            Self::Decoding(growing) => growing.length(),
            Self::Loaded(_) | Self::Growing(_) => None,
        }
    }
}

/// Every sample loaded this session.
#[derive(Debug, Clone, Default)]
pub struct SamplePool {
    /// Each sample's sound, or none for a render let go of.
    samples: Vec<Option<Sound>>,
    /// Each sample's rates, in the same order.
    rates: Vec<Rates>,
    by_path: HashMap<String, SampleId>,
    analyses: HashMap<ContentHash, Arc<Analysis>>,
    /// The renders of recipes held, by their keys.
    renders: HashMap<RenderKey, SampleId>,
    /// How many times as long as its dry sound each render a stretch made is, by its ID: 1 for
    /// any other.
    scales: HashMap<SampleId, f64>,
}

impl SamplePool {
    /// The analysis of a file's content, once it's in.
    pub fn analysis(&self, hash: ContentHash) -> Option<&Arc<Analysis>> {
        self.analyses.get(&hash)
    }

    /// Keep an analysis, by the content it's of.
    pub fn insert_analysis(&mut self, analysis: Arc<Analysis>) {
        self.analyses.insert(analysis.hash, analysis);
    }

    /// Keep every analysis another pool has, as one loaded again at another rate can, since an
    /// analysis is of the file at its own rate.
    pub fn keep_analyses(&mut self, other: &SamplePool) {
        for analysis in other.analyses.values() {
            self.analyses
                .entry(analysis.hash)
                .or_insert_with(|| Arc::clone(analysis));
        }
    }
}

impl SamplePool {
    /// Add a sample made at the program's rate, or return its ID if this path is already loaded.
    pub fn insert(&mut self, path: &str, data: SampleData) -> SampleId {
        self.insert_converted(path, data, Rates::SAME)
    }

    /// Add a sample converted from its file's rate, or return its ID if this path is already
    /// loaded.
    pub fn insert_converted(&mut self, path: &str, data: SampleData, rates: Rates) -> SampleId {
        if let Some(id) = self.by_path.get(path) {
            return *id;
        }
        self.insert_sound(path, Sound::Loaded(Arc::new(data)), rates)
    }

    /// Add a sample that's still being written, at the program's rate, or return the ID of what's
    /// already loaded at this path.
    pub fn insert_growing(&mut self, path: &str, growing: Arc<Growing>) -> SampleId {
        self.insert_sound(path, Sound::Growing(growing), Rates::SAME)
    }

    fn insert_sound(&mut self, path: &str, sound: Sound, rates: Rates) -> SampleId {
        if let Some(id) = self.by_path.get(path) {
            return *id;
        }
        let id = self.push(sound, rates);
        self.by_path.insert(path.to_owned(), id);
        id
    }

    fn push(&mut self, sound: Sound, rates: Rates) -> SampleId {
        let id = self.samples.len() as SampleId;
        self.samples.push(Some(sound));
        self.rates.push(rates);
        id
    }

    /// Add a recipe's render, at the program's rate, with the rates of the file it was rendered
    /// from and how many times as long as its dry sound the recipe made it, so the entry's points
    /// land on the same sounds, or give the ID it's already under.
    #[allow(clippy::float_cmp, reason = "a scale of exactly 1 is no stretch")]
    pub fn insert_render(
        &mut self,
        key: RenderKey,
        data: Arc<SampleData>,
        rates: Rates,
        scale: f64,
    ) -> SampleId {
        if let Some(id) = self.renders.get(&key) {
            return *id;
        }
        let id = self.push(Sound::Loaded(data), rates.stretched(scale));
        self.renders.insert(key, id);
        if scale != 1.0 {
            self.scales.insert(id, scale);
        }
        id
    }

    /// How many times as long as its dry sound a sound is: a stretched render's scale, or 1.
    pub fn scale(&self, id: SampleId) -> f64 {
        self.scales.get(&id).copied().unwrap_or(1.0)
    }

    /// The ID a recipe's render is under, if it's held.
    pub fn render(&self, key: RenderKey) -> Option<SampleId> {
        self.renders.get(&key).copied()
    }

    /// Every render held, by its key.
    pub fn renders(&self) -> impl Iterator<Item = (RenderKey, SampleId)> + '_ {
        self.renders.iter().map(|(key, id)| (*key, *id))
    }

    /// Let go of a sound held under a path, as a timeline's composition is, which can be made
    /// again: its place is emptied and its ID never given again. Whether it was held.
    pub fn let_go(&mut self, path: &str) -> bool {
        let Some(id) = self.by_path.remove(path) else {
            return false;
        };
        if let Some(slot) = self.samples.get_mut(id as usize) {
            *slot = None;
        }
        true
    }

    /// Let go of a render: its place is emptied and its ID never given again. A voice still
    /// reading it must be playing from a version before this pool, which keeps it. Whether it was
    /// held.
    pub fn drop_render(&mut self, key: RenderKey) -> bool {
        let Some(id) = self.renders.remove(&key) else {
            return false;
        };
        if let Some(slot) = self.samples.get_mut(id as usize) {
            *slot = None;
        }
        true
    }

    /// Add a file still being decoded, at the program's rate, converted from its own, or return
    /// the ID of what's already loaded at this path.
    pub fn insert_decoding(&mut self, path: &str, growing: Arc<Growing>, rates: Rates) -> SampleId {
        self.insert_sound(path, Sound::Decoding(growing), rates)
    }

    /// Put a decoded file's whole sound in place of its chunks, under the same ID, so a voice
    /// playing it carries on reading the very frames it was. Returns false if the ID isn't a file
    /// decoding.
    pub fn finish_decoding(&mut self, id: SampleId, data: SampleData) -> bool {
        match self.samples.get_mut(id as usize) {
            Some(Some(sound @ Sound::Decoding(_))) => {
                *sound = Sound::Loaded(Arc::new(data));
                true
            }
            _ => false,
        }
    }

    /// Let go of a file's sound by its ID, as the memory budget does, to decode again when it's
    /// wanted: its place is emptied, every path to it forgotten, and the ID never given again.
    /// Whether it was held.
    pub fn let_go_id(&mut self, id: SampleId) -> bool {
        let held = matches!(self.samples.get(id as usize), Some(Some(_)));
        self.by_path.retain(|_, own| *own != id);
        self.renders.retain(|_, own| *own != id);
        if let Some(slot) = self.samples.get_mut(id as usize) {
            *slot = None;
        }
        held
    }

    /// Every path held and the ID it's under.
    pub fn paths(&self) -> impl Iterator<Item = (&str, SampleId)> + '_ {
        self.by_path.iter().map(|(path, id)| (path.as_str(), *id))
    }

    /// Put a growing sample's finished sound in its place, under the same ID, so a voice playing
    /// it carries on. Returns false if the ID isn't a growing sample.
    pub fn finish_growing(&mut self, id: SampleId, data: SampleData) -> bool {
        match self.samples.get_mut(id as usize) {
            Some(Some(sound @ Sound::Growing(_))) => {
                *sound = Sound::Loaded(Arc::new(data));
                true
            }
            _ => false,
        }
    }

    /// Forget a path, as for a recording dropped, so nothing new finds it. Its sound stays under
    /// its ID, as a replaced sample's does, until the pool is made again.
    pub fn forget(&mut self, path: &str) {
        self.by_path.remove(path);
    }

    /// Read a file at the program's rate and add it under a path, keeping its own rate, unless the
    /// path is already loaded.
    pub fn load(&mut self, path: &str, file: &Path, rate: u32) -> Result<SampleId, SampleError> {
        if let Some(id) = self.id_of(path) {
            return Ok(id);
        }
        let (data, info) = load_sample_with_info(file, rate)?;
        let rates = Rates {
            file: info.rate,
            loaded: rate,
        };
        Ok(self.insert_converted(path, data, rates))
    }

    /// The rates a sample was converted between, or the same rate on both sides for one not
    /// loaded.
    pub fn rates(&self, id: SampleId) -> Rates {
        self.rates.get(id as usize).copied().unwrap_or(Rates::SAME)
    }

    /// The ID for a path, if loaded.
    pub fn id_of(&self, path: &str) -> Option<SampleId> {
        self.by_path.get(path).copied()
    }

    /// A sample by ID, once it's loaded whole.
    pub fn get(&self, id: SampleId) -> Option<&SampleData> {
        self.shared(id).map(Arc::as_ref)
    }

    /// A sample by ID, shared, so whoever holds it can tell it from another later given the same
    /// ID, once it's loaded whole.
    pub fn shared(&self, id: SampleId) -> Option<&Arc<SampleData>> {
        self.samples.get(id as usize)?.as_ref()?.loaded()
    }

    /// A sample's sound by ID, loaded or growing.
    pub fn sound(&self, id: SampleId) -> Option<&Sound> {
        self.samples.get(id as usize)?.as_ref()
    }

    /// A sample's frames by ID, loaded or growing, as a voice reads them.
    #[inline]
    pub fn frames(&self, id: SampleId) -> Option<Frames<'_>> {
        self.samples.get(id as usize)?.as_ref().map(Sound::frames)
    }

    /// The number of samples loaded.
    pub fn len(&self) -> usize {
        self.samples.len()
    }

    /// Whether no samples are loaded.
    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }
}
