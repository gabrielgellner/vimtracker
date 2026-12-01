//! Bank entries' recipes rendered on a thread of their own, a sibling of the analyst: each render
//! read from the renders folder if it's there, or rendered with the engine's own DSP and kept
//! there. The newest request for an entry wins, the one before it cancelled on the way.
//!
//! Renders, and the compositions of timelines, are held in the pool within a memory budget, least
//! recently used going first and the song's never; the renders folder has a limit of its own, its
//! oldest files going first. Both limits are settings in `settings.ron`. Nothing here is saved
//! with the song.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use vt_engine::published::render_key;
use vt_engine::recipes::render_recipe;
use vt_model::action::Action;
use vt_model::bank::{BankEntry, ContentHash};
use vt_model::insert::Insert;
use vt_model::recipe::{
    Fit, MemoryTier, Recipe, Remade, RenderContext, RenderKey, Reverse, SAME_SPEED, Step,
    StretchSpec, StretchTo, read_render, sound_bytes, trim_renders, write_render,
};
use vt_model::sample::SampleData;
use vt_model::samples::{Rates, SamplePool};
use vt_model::song::Song;
use vt_model::timeline::COMPOSED_PREFIX;

use crate::services::Services;

/// The longest the bank's renders are waited for by a render of the song.
const WAIT: Duration = Duration::from_secs(120);

/// A megabyte, as the settings give the limits in.
const MB: u64 = 1024 * 1024;

/// Everything a render needs, sent to the thread.
#[derive(Debug)]
struct Job {
    key: RenderKey,
    entry: u8,
    dry: Arc<SampleData>,
    rates: Rates,
    recipe: Recipe,
    /// What a stretch to the tempo is fitted by.
    fit: Fit,
    context: RenderContext,
    rate: u32,
    cancel: Arc<AtomicBool>,
    /// Whether it's the sample page's preview of a freeze not yet made, rather than an entry's
    /// own render.
    preview: bool,
}

/// Where a render came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Made {
    Cached,
    Rendered,
}

/// One render, or none if it was cancelled or couldn't be made.
#[derive(Debug)]
pub(crate) struct Rendered {
    key: RenderKey,
    entry: u8,
    rates: Rates,
    /// How many times as long as its dry sound its recipe made it.
    scale: f64,
    result: Option<(Arc<SampleData>, Made)>,
    /// Whether a newer request took its place, so it's passed over: a request for the same key
    /// made again, as `=` and `-` going back to a setting make it, is a job of its own.
    cancelled: bool,
}

/// Where renders are kept on disk, and how much it may hold.
#[derive(Debug, Clone)]
struct Disk {
    folder: PathBuf,
    limit: u64,
}

/// Render one job: from the renders folder if it's there, or else with the engine's DSP, kept in
/// the folder and the folder brought within its limit.
fn run(job: &Job, disk: Option<&Disk>) -> Option<(Arc<SampleData>, Made)> {
    if let Some(disk) = disk
        && let Some(found) = read_render(&disk.folder, job.key, job.rate)
    {
        return Some((Arc::new(found), Made::Cached));
    }
    let frames = render_recipe(
        &job.dry.frames,
        &job.recipe,
        &job.fit,
        job.rates,
        job.rate,
        job.context,
        &job.cancel,
    )?;
    let data = SampleData { frames };
    if let Some(disk) = disk
        && write_render(&disk.folder, job.key, job.rate, &data).is_ok()
    {
        trim_renders(&disk.folder, disk.limit);
    }
    Some((Arc::new(data), Made::Rendered))
}

/// The thread that renders recipes, started when the first is asked for.
pub struct Renderer {
    disk: Option<Disk>,
    requests: Option<Sender<Job>>,
    results: Option<Receiver<Rendered>>,
    /// The newest render asked for each entry and not in yet, with its cancel switch.
    waiting: HashMap<u8, (RenderKey, Arc<AtomicBool>)>,
    /// The sample page's preview of a freeze not yet made, and not in yet, with its cancel
    /// switch: one at a time, the newest winning, and apart from the entries' own, so an
    /// entry's publish doesn't cancel it.
    preview: Option<(RenderKey, Arc<AtomicBool>)>,
    /// Couldn't be made, so not asked for again.
    failed: HashSet<RenderKey>,
    /// The renders, compositions and decoded files the pool holds, by when each was last used:
    /// the one memory budget's (#287).
    pub tier: MemoryTier,
    /// What the undo history's versions refer to, and the history it was worked out for.
    pub(crate) referenced: Option<((usize, usize), HashSet<Remade>)>,
    /// How many were rendered, and how many read from the renders folder.
    pub rendered: usize,
    pub cached: usize,
}

impl Renderer {
    /// Ready to render, keeping renders in a folder of at most `disk_limit` bytes, or only in
    /// memory with no folder, as tests do.
    pub fn new(folder: Option<PathBuf>, disk_limit: u64) -> Self {
        Self {
            disk: folder.map(|folder| Disk {
                folder,
                limit: disk_limit,
            }),
            requests: None,
            results: None,
            waiting: HashMap::new(),
            preview: None,
            failed: HashSet::new(),
            tier: MemoryTier::default(),
            referenced: None,
            rendered: 0,
            cached: 0,
        }
    }

    /// Where renders are kept.
    pub fn folder(&self) -> Option<&Path> {
        self.disk.as_ref().map(|disk| disk.folder.as_path())
    }

    /// Whether any render asked for is still on its way.
    pub fn is_waiting(&self) -> bool {
        !self.waiting.is_empty() || self.preview.is_some()
    }

    /// Whether the preview of this render is on its way.
    pub fn is_previewing(&self, key: RenderKey) -> bool {
        self.preview
            .as_ref()
            .is_some_and(|(waited, _)| *waited == key)
    }

    /// Whether an entry's render is on its way.
    pub fn is_rendering(&self, entry: u8) -> bool {
        self.waiting.contains_key(&entry)
    }

    /// Ask for a render, unless it's on its way or couldn't be made. One asked for the same entry
    /// before, and not in yet, is cancelled: the newest wins.
    fn want(&mut self, job: Job) {
        if self.failed.contains(&job.key) {
            return;
        }
        if job.preview {
            if let Some((key, cancel)) = &self.preview {
                if *key == job.key {
                    return;
                }
                cancel.store(true, Ordering::Relaxed);
            }
            self.preview = None;
            if self
                .waiting
                .get(&job.entry)
                .is_some_and(|(key, _)| *key == job.key)
            {
                return;
            }
        } else if self.is_previewing(job.key) {
            // The freeze previewed is made: the preview on its way becomes the entry's render, so
            // it's rendered once.
            if let Some((_, cancel)) = self.waiting.get(&job.entry) {
                cancel.store(true, Ordering::Relaxed);
            }
            if let Some(preview) = self.preview.take() {
                self.waiting.insert(job.entry, preview);
            }
            return;
        }
        if let Some((key, cancel)) = self.waiting.get(&job.entry).filter(|_| !job.preview) {
            if *key == job.key {
                return;
            }
            cancel.store(true, Ordering::Relaxed);
        }
        let disk = self.disk.clone();
        let requests = self.requests.get_or_insert_with(|| {
            let (requests, asked) = mpsc::channel::<Job>();
            let (send, results) = mpsc::channel();
            self.results = Some(results);
            std::thread::Builder::new()
                .name("renderer".to_owned())
                .spawn(move || {
                    while let Ok(job) = asked.recv() {
                        let result = if job.cancel.load(Ordering::Relaxed) {
                            None
                        } else {
                            run(&job, disk.as_ref())
                        };
                        let rendered = Rendered {
                            key: job.key,
                            entry: job.entry,
                            rates: job.rates,
                            scale: job.recipe.scale(&job.fit),
                            result,
                            cancelled: job.cancel.load(Ordering::Relaxed),
                        };
                        if send.send(rendered).is_err() {
                            return;
                        }
                    }
                })
                .expect("the render thread starts");
            requests
        });
        let (key, entry, cancel) = (job.key, job.entry, Arc::clone(&job.cancel));
        let preview = job.preview;
        if requests.send(job).is_ok() {
            if preview {
                self.preview = Some((key, cancel));
            } else {
                self.waiting.insert(entry, (key, cancel));
            }
        }
    }

    /// Take in the renders done since last asked, the newest for each entry. A cancelled one, or
    /// one a newer request has taken the place of, is passed over.
    pub(crate) fn poll(&mut self) -> Vec<Rendered> {
        let mut done = Vec::new();
        while let Some(Ok(rendered)) = self.results.as_ref().map(Receiver::try_recv) {
            self.count(rendered, &mut done);
        }
        done
    }

    /// Wait up to `limit` for every render asked for.
    pub(crate) fn wait(&mut self, limit: Duration) -> Vec<Rendered> {
        let until = Instant::now() + limit;
        let mut done = self.poll();
        while self.is_waiting() {
            let Some(results) = self.results.as_ref() else {
                break;
            };
            match results.recv_timeout(until.saturating_duration_since(Instant::now())) {
                Ok(rendered) => self.count(rendered, &mut done),
                Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => break,
            }
        }
        done
    }

    fn count(&mut self, rendered: Rendered, done: &mut Vec<Rendered>) {
        if rendered.cancelled {
            return;
        }
        let newest = self
            .waiting
            .get(&rendered.entry)
            .is_some_and(|(key, _)| *key == rendered.key);
        if newest {
            self.waiting.remove(&rendered.entry);
        } else if self.is_previewing(rendered.key) {
            self.preview = None;
        } else {
            return;
        }
        match &rendered.result {
            Some((_, Made::Cached)) => self.cached += 1,
            Some((_, Made::Rendered)) => self.rendered += 1,
            None => {
                self.failed.insert(rendered.key);
            }
        }
        done.push(rendered);
    }
}

/// What rendering an entry's recipe needs from the song and the pool: its dry sound, its file's
/// or its timeline's, and its rates, once they're in the pool.
fn job_for(
    song: &Song,
    number: u8,
    entry: &BankEntry,
    pool: &SamplePool,
    rate: u32,
) -> Option<Job> {
    let key = render_key(song, number, entry)?;
    let played = entry.played()?;
    let id = pool.id_of(&played.path)?;
    let dry = Arc::clone(pool.shared(id)?);
    let rates = pool.rates(id);
    let frames = rates.file_frame(dry.frames.len() as u64);
    Some(Job {
        key,
        entry: number,
        fit: Fit::of(&entry.edit, song.millibpm, rates.file_rate(rate), frames),
        dry,
        rates,
        recipe: entry.edit.recipe.clone(),
        context: RenderContext {
            seed: song.seed,
            millibpm: song.millibpm,
            entry: number,
        },
        rate,
        cancel: Arc::new(AtomicBool::new(false)),
        preview: false,
    })
}

/// Render every recipe in the song whose render isn't in the pool, here and now, reading the
/// renders folder first and keeping what's rendered there, as a render of the song must so it
/// never depends on how far work in the background had got. Gives what couldn't be rendered.
pub fn render_missing(
    song: &Song,
    pool: &mut SamplePool,
    rate: u32,
    folder: Option<&Path>,
    disk_limit: u64,
) -> Vec<String> {
    let disk = folder.map(|folder| Disk {
        folder: folder.to_path_buf(),
        limit: disk_limit,
    });
    let mut errors = Vec::new();
    for (number, entry) in song.bank.iter() {
        let Some(key) = render_key(song, number, entry) else {
            continue;
        };
        if pool.render(key).is_some() {
            continue;
        }
        let Some(job) = job_for(song, number, entry, pool, rate) else {
            errors.push(format!(
                "Sample {number:02X}'s recipe has no sound to render"
            ));
            continue;
        };
        match run(&job, disk.as_ref()) {
            Some((data, _)) => {
                pool.insert_render(key, data, job.rates, job.recipe.scale(&job.fit));
            }
            None => errors.push(format!("Sample {number:02X}'s recipe couldn't be rendered")),
        }
    }
    errors
}

impl Services {
    /// Keep renders in a folder from now on, as the program does and tests needn't, within the
    /// disk limit `settings.ron` gives.
    pub fn use_render_cache(&mut self, folder: Option<PathBuf>) {
        let limit = u64::from(self.settings.render_disk_mb) * MB;
        let tier = std::mem::take(&mut self.renderer.tier);
        self.renderer = Renderer::new(folder, limit);
        self.renderer.tier = tier;
        self.render_bank();
    }

    /// Ask for the render of each of the bank's recipes not in the pool, and note that the song's
    /// renders and compositions are in use.
    pub(crate) fn render_bank(&mut self) {
        let song = Arc::clone(self.song());
        // A render on its way that the entry no longer asks for is cancelled.
        self.renderer.waiting.retain(|number, (key, cancel)| {
            let wanted = song
                .bank
                .get(*number)
                .and_then(|entry| render_key(&song, *number, entry));
            let keep = wanted == Some(*key);
            if !keep {
                cancel.store(true, Ordering::Relaxed);
            }
            keep
        });
        for (number, entry) in song.bank.iter() {
            // The files it plays, decoded, are in use too.
            for source in entry.sources() {
                if let Some(id) = self.samples.id_of(&source.path)
                    && let Some(sound) = self.samples.sound(id)
                {
                    self.renderer.tier.touch(Remade::Decoded(id), sound.bytes());
                }
            }
            if let Some(played) = entry.played()
                && played.path.starts_with(COMPOSED_PREFIX)
                && let Some(id) = self.samples.id_of(&played.path)
                && let Some(data) = self.samples.shared(id)
            {
                self.renderer
                    .tier
                    .touch(Remade::Composed(played.hash), sound_bytes(data));
            }
            let Some(key) = render_key(&song, number, entry) else {
                continue;
            };
            match self.samples.render(key) {
                Some(id) => {
                    let bytes = self.samples.shared(id).map_or(0, |data| sound_bytes(data));
                    self.renderer.tier.touch(Remade::Render(key), bytes);
                }
                None => {
                    if let Some(job) = job_for(&song, number, entry, &self.samples, self.rate) {
                        self.renderer.want(job);
                    }
                }
            }
        }
    }

    /// Ask for the render of an entry as it would be with a freeze the sample page hasn't made
    /// yet, to hear before it's kept: held in the pool and the renders folder as any render is,
    /// so keeping the freeze then plays it at once, the same bytes. Gives its key, or none if it
    /// has no sound to render.
    pub(crate) fn preview_render(&mut self, number: u8, entry: &BankEntry) -> Option<RenderKey> {
        let song = Arc::clone(self.song());
        let key = render_key(&song, number, entry)?;
        if self.samples.render(key).is_none() {
            let mut job = job_for(&song, number, entry, &self.samples, self.rate)?;
            job.preview = true;
            self.renderer.want(job);
        }
        Some(key)
    }

    /// Take in the renders done in the background, and play with them.
    pub(crate) fn take_renders(&mut self) {
        let done = self.renderer.poll();
        self.keep_renders(done);
    }

    /// Wait for every render asked for, then render any still missing here, as a render of the
    /// song must, so it's the same however far work in the background had got.
    pub fn finish_renders(&mut self) {
        // A render needs its dry sound whole.
        self.finish_loading();
        self.render_bank();
        let done = self.renderer.wait(WAIT);
        self.keep_renders(done);
        let mut pool = SamplePool::clone(&self.samples);
        let limit = u64::from(self.settings.render_disk_mb) * MB;
        let folder = self.renderer.folder().map(Path::to_path_buf);
        let errors = render_missing(self.song(), &mut pool, self.rate, folder.as_deref(), limit);
        if let Some(first) = errors.first() {
            self.status = first.clone();
        }
        if pool.renders().count() != self.samples.renders().count() {
            self.samples = Arc::new(pool);
            self.publish();
        }
    }

    /// Put renders in the pool and play with them.
    fn keep_renders(&mut self, done: Vec<Rendered>) {
        let mut pool = None;
        for rendered in done {
            if let Some((data, _)) = rendered.result {
                self.renderer
                    .tier
                    .touch(Remade::Render(rendered.key), sound_bytes(&data));
                pool.get_or_insert_with(|| SamplePool::clone(&self.samples))
                    .insert_render(rendered.key, data, rendered.rates, rendered.scale);
            }
        }
        if let Some(pool) = pool {
            self.samples = Arc::new(pool);
            self.publish();
        }
    }

    /// What the song plays that the memory budget mustn't let go of: each entry's render, or
    /// the render it plays while its new one is pending, each composed timeline, and the files
    /// its entries are made from, decoded.
    fn pinned(&self) -> HashSet<Remade> {
        let song = self.song();
        let mut pinned = HashSet::new();
        for (number, entry) in song.bank.iter() {
            if let Some(key) = render_key(song, number, entry) {
                pinned.insert(Remade::Render(key));
            }
            for source in entry.sources() {
                if let Some(id) = self.samples.id_of(&source.path) {
                    pinned.insert(Remade::Decoded(id));
                }
            }
            if let Some(played) = entry.played()
                && played.path.starts_with(COMPOSED_PREFIX)
            {
                pinned.insert(Remade::Composed(played.hash));
            }
        }
        if let Some(published) = &self.published {
            for playable in published.bank.iter().flatten() {
                if let Some(key) = playable.render {
                    pinned.insert(Remade::Render(key));
                }
                pinned.insert(Remade::Decoded(playable.sample));
            }
        }
        pinned
    }

    /// Everything any version the undo history holds refers to, which the memory budget lets go
    /// of after what nothing refers to: worked out again only when the history has changed.
    fn referenced(&mut self) -> &HashSet<Remade> {
        let mark = (
            Arc::as_ptr(self.song()) as usize,
            self.history.versions().count(),
        );
        if self.renderer.referenced.as_ref().map(|(at, _)| *at) != Some(mark) {
            let mut referenced = HashSet::new();
            for song in self.history.versions() {
                for (number, entry) in song.bank.iter() {
                    if let Some(key) = render_key(song, number, entry) {
                        referenced.insert(Remade::Render(key));
                    }
                    for source in entry.sources() {
                        if let Some(id) = self.samples.id_of(&source.path) {
                            referenced.insert(Remade::Decoded(id));
                        }
                    }
                    if let Some(played) = entry.played()
                        && played.path.starts_with(COMPOSED_PREFIX)
                    {
                        referenced.insert(Remade::Composed(played.hash));
                    }
                }
            }
            self.renderer.referenced = Some((mark, referenced));
        }
        &self
            .renderer
            .referenced
            .as_ref()
            .expect("just worked out")
            .1
    }

    /// Let go of what's cheapest to make again until the pool is within its memory budget (#287):
    /// what nothing in the song or its undo history refers to, then compositions, then decoded
    /// files, then renders, the least recently used first in each. Never the song's, never a file
    /// still being written or decoded, and never one a voice may still be playing: the engine
    /// says which it's playing, and until it's taken the newest version, nothing goes. A decoded
    /// file let go of is opened again if the song plays it again.
    pub(crate) fn trim_memory(&mut self) {
        let limit = u64::from(self.settings.memory_mb) * MB;
        if self.renderer.tier.bytes() <= limit {
            return;
        }
        let pinned = self.pinned();
        let referenced = self.referenced().clone();
        let newest = self.published.as_ref().map_or(0, |version| version.id);
        let sounding = self
            .reported
            .sounding
            .filter(|(version, _)| *version >= newest)
            .map(|(_, sounding)| sounding);
        let samples = &self.samples;
        let id_of = |held: Remade| match held {
            Remade::Render(key) => samples.render(key),
            Remade::Composed(hash) => samples.id_of(&composed_path(hash)),
            Remade::Decoded(id) => samples.sound(id).map(|_| id),
        };
        let kept = |held: Remade| match (&sounding, id_of(held)) {
            (_, None) => false,
            (_, Some(id))
                if samples
                    .sound(id)
                    .is_some_and(|sound| sound.loaded().is_none()) =>
            {
                true
            }
            (None, Some(_)) => true,
            (Some(sounding), Some(id)) => sounding.may_play(id),
        };
        let unused = |held: Remade| !referenced.contains(&held);
        let over = self.renderer.tier.over(limit, &pinned, kept, unused);
        if over.is_empty() {
            return;
        }
        let mut pool = SamplePool::clone(&self.samples);
        for held in over {
            match held {
                Remade::Render(key) => pool.drop_render(key),
                Remade::Composed(hash) => pool.let_go(&composed_path(hash)),
                Remade::Decoded(id) => {
                    let paths: Vec<String> = pool
                        .paths()
                        .filter(|(_, own)| *own == id)
                        .map(|(path, _)| path.to_owned())
                        .collect();
                    self.song_loader.evicted.extend(paths);
                    pool.let_go_id(id)
                }
            };
            self.renderer.tier.forget(held);
        }
        self.renderer.referenced = None;
        self.samples = Arc::new(pool);
        self.publish();
    }

    /// Whether a bank entry's recipe is waiting for its render, so it plays its previous render
    /// or its dry sound for now, as the sample page, the Sound page's `File` row and the bank's
    /// picker say.
    pub fn render_pending(&self, number: u8) -> bool {
        self.render_pending_of(number)
    }

    /// The rates of the sound a bank entry plays in the song, its render's if it plays one,
    /// which take in a stretch, so a playhead is found in its file's frames.
    pub(crate) fn playing_rates(&self, number: u8) -> Option<Rates> {
        let playable = self
            .published
            .as_ref()?
            .bank
            .get(usize::from(number))?
            .as_ref()?;
        Some(self.samples.rates(playable.sample))
    }

    fn render_pending_of(&self, number: u8) -> bool {
        let Some(entry) = self.song().bank.get(number) else {
            return false;
        };
        render_key(self.song(), number, entry).is_some_and(|key| self.samples.render(key).is_none())
    }

    /// Freeze the current track's sample through some of its slots, by number from 1, or all of
    /// them that hold an effect, with a tail in ms, as one undo step: a recipe step, rendered into
    /// the cache, which `:unfreeze` takes away.
    pub(crate) fn freeze_sample(&mut self, slots: Option<Vec<usize>>, tail_ms: u32) {
        let (number, mut entry) = match self.track_entry() {
            Ok(found) => found,
            Err(error) => {
                self.status = error;
                return;
            }
        };
        let track = &self.song().tracks[self.cursor.track];
        let chosen: Vec<usize> = slots.unwrap_or_else(|| (0..track.inserts.len()).collect());
        let chain: Vec<Insert> = chosen
            .iter()
            .filter_map(|slot| track.inserts.get(*slot).copied())
            .filter(|insert| *insert != Insert::Empty)
            .collect();
        if chain.is_empty() {
            self.status = format!(
                "Track {:02} has no effect in those slots to freeze through",
                self.cursor.track + 1
            );
            return;
        }
        let names: Vec<&str> = chain
            .iter()
            .filter_map(|insert| insert.kind().map(|kind| kind.spec().name))
            .collect();
        entry.edit.recipe.steps.push(Step::Freeze {
            chain,
            range: None,
            tail_ms,
            reverse: Reverse::Off,
        });
        self.apply(&Action::SetBankEntry {
            number,
            entry: Some(entry),
        });
        self.status = format!(
            "Sample {number:02X} frozen through {} with a {tail_ms} ms tail: :unfreeze or u to undo",
            names.join(", ")
        );
    }

    /// Change the current track's sample's stretch and shift, as `:stretch` and `:shift` do, as one
    /// undo step: recipe steps rendered into the cache in the background.
    pub(crate) fn stretch_sample(&mut self, change: impl FnOnce(&mut StretchSpec)) {
        let (number, mut entry) = match self.track_entry() {
            Ok(found) => found,
            Err(error) => {
                self.status = error;
                return;
            }
        };
        let mut spec = StretchSpec::of(&entry.edit.recipe);
        change(&mut spec);
        let recipe = spec.applied(&entry.edit.recipe);
        if recipe == entry.edit.recipe {
            self.status = format!("Sample {number:02X}'s stretch and shift are already that");
            return;
        }
        entry.edit.recipe = recipe;
        let fit = self.fit_of(&entry);
        self.apply(&Action::SetBankEntry {
            number,
            entry: Some(entry),
        });
        let millibpm = self.song().millibpm;
        self.status = format!(
            "Sample {number:02X} {}: u to undo",
            stretch_said(&spec, &fit, millibpm)
        );
    }

    /// What a stretch of an entry to the song's tempo is fitted by, from its file as the pool
    /// holds it.
    pub(crate) fn fit_of(&self, entry: &BankEntry) -> Fit {
        let millibpm = self.song().millibpm;
        let found = entry.played().and_then(|played| {
            let id = self.samples.id_of(&played.path)?;
            let rates = self.samples.rates(id);
            let frames = self.samples.sound(id)?.length();
            Some((rates.file_rate(self.rate), rates.file_frame(frames)))
        });
        match found {
            Some((rate, frames)) => Fit::of(&entry.edit, millibpm, rate, frames),
            None => Fit {
                millibpm,
                ..Fit::NONE
            },
        }
    }

    /// Take the current track's sample's last freeze away, as one undo step, so it plays as it
    /// did before it. A stretch or a shift stays.
    pub(crate) fn unfreeze_sample(&mut self) {
        let (number, mut entry) = match self.track_entry() {
            Ok(found) => found,
            Err(error) => {
                self.status = error;
                return;
            }
        };
        let Some(last) = entry.edit.recipe.steps.iter().rposition(Step::is_freeze) else {
            self.status = format!("Sample {number:02X} isn't frozen");
            return;
        };
        entry.edit.recipe.steps.remove(last);
        self.apply(&Action::SetBankEntry {
            number,
            entry: Some(entry),
        });
        self.status = format!("Sample {number:02X} unfrozen: u to undo");
    }
}

/// The path a composed timeline is held under in the pool.
fn composed_path(hash: ContentHash) -> String {
    format!("{COMPOSED_PREFIX}{hash}")
}

/// What a stretch and shift do, as the status line and the strip's heading say it.
pub(crate) fn stretch_said(spec: &StretchSpec, fit: &Fit, millibpm: u32) -> String {
    let speed = |speed: f64| format!("{speed:.3}x");
    let mut said = Vec::new();
    match spec.to.filter(|_| spec.stretches()) {
        Some(StretchTo::Tempo) => said.push(format!(
            "fits {} BPM, at {}",
            format!("{:.3}", f64::from(millibpm) / 1000.0)
                .trim_end_matches('0')
                .trim_end_matches('.'),
            speed(1.0 / spec.applied(&Recipe::default()).scale(fit))
        )),
        Some(StretchTo::Speed(thousandths)) => said.push(format!(
            "plays at {}",
            speed(f64::from(thousandths) / f64::from(SAME_SPEED))
        )),
        None => said.push("plays at its own speed".to_owned()),
    }
    if spec.shifts() {
        let shift = match spec.semitones {
            0 => "0 st".to_owned(),
            semitones => format!("{semitones:+} st"),
        };
        let cents = match spec.cents {
            0 => String::new(),
            cents => format!(" {cents:+} c"),
        };
        let formant = if spec.formant {
            ", its formants kept"
        } else {
            ""
        };
        said.push(format!("shifted {shift}{cents}{formant}"));
    } else {
        said.push("at its own pitch".to_owned());
    }
    if spec.stretches() || spec.shifts() {
        said.push(format!("{} quality", spec.quality.name()));
    }
    said.join(", ")
}
