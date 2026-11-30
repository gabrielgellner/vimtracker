//! Samples read on threads of their own, so a long file never holds up the screen.
//!
//! - **The song's files** (#287) open lazily: their first second is decoded as the song opens, so
//!   it plays at once, and [`SongLoader`] decodes the rest in the background, a piece at a time,
//!   into the chunks the pool already plays from, choosing each piece by [`Priority`]: files
//!   voices are playing first, then the starts of files not started yet, then the rest of the
//!   song's in the order they were asked for. Whole, a file's sound takes its chunks' place under
//!   the same ID. A render of the song first finishes them all, here, so it never depends on how
//!   far the background had got.
//! - **Speculative work** comes after all of that: the explorer's previews here, and the
//!   analyst's pyramids and onsets, wait at the loader's [`Gate`] while it has the song's files to
//!   decode.
//! - **The explorer's preview** reads the file its cursor is on, for its waveform and for playing
//!   it. The newest file asked for is the one read, so moving quickly past a folder of them
//!   doesn't queue each one, and the last few read are kept, so moving back is instant.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use vt_model::decoding::{Pending, START_SECONDS, open_lazily};
use vt_model::growing::Growing;
use vt_model::project;
use vt_model::recipe::{MemoryTier, Remade, sound_bytes};
use vt_model::sample::{SampleData, SampleError, SampleInfo, load_sample_with_info};
use vt_model::samples::{SampleId, SamplePool, Sound};
use vt_model::song::Song;

use crate::graphics;
use crate::services::Services;

/// How many files read are kept. A long file can be large, so it's only a few.
pub(crate) const KEPT: usize = 4;

/// The longest the tests and the screenshots wait for a file to be read. One is read in well under
/// a second, but a heavily loaded machine has taken over ten, and a wait ends as soon as the file
/// is in, so a long limit costs nothing.
pub(crate) const WAIT: Duration = Duration::from_secs(60);

/// A file read: its sound at the program's rate, what the file held, and its waveform folded for
/// the preview.
#[derive(Debug)]
pub struct Loaded {
    pub sample: Arc<SampleData>,
    pub info: SampleInfo,
    pub wave: Vec<(usize, usize)>,
    /// A loop or a one-shot by how its sound ends, if that says.
    pub heard: Option<&'static str>,
}

/// A file read, or why it couldn't be.
pub(crate) type Read = Result<Arc<Loaded>, String>;

/// The thread that reads files, started when the first is asked for.
pub struct Loader {
    rate: u32,
    /// The waveform's size, in characters.
    wave: (usize, usize),
    /// What it waits at while the song's files are decoding, as a preview is speculative work.
    pub(crate) gate: Gate,
    requests: Option<Sender<PathBuf>>,
    results: Option<Receiver<(PathBuf, Read)>>,
    /// The file last asked for, until it's read.
    waiting: Option<PathBuf>,
    /// The files read, the newest last.
    kept: Vec<(PathBuf, Read)>,
}

impl Loader {
    /// Ready to read files at this rate, with waveforms this many characters across and down.
    pub fn new(rate: u32, wave: (usize, usize)) -> Self {
        Self {
            rate,
            wave,
            gate: Gate::default(),
            requests: None,
            results: None,
            waiting: None,
            kept: Vec::new(),
        }
    }

    /// A file already read.
    pub fn get(&self, path: &Path) -> Option<&Read> {
        self.kept
            .iter()
            .find(|(kept, _)| kept == path)
            .map(|(_, read)| read)
    }

    /// A file, if it's been read. If not, it's asked for, and [`Loader::poll`] says when it's in.
    pub fn want(&mut self, path: &Path) -> Option<Read> {
        if let Some(read) = self.get(path) {
            return Some(read.clone());
        }
        if self.waiting.as_deref() == Some(path) {
            return None;
        }
        let (rate, wave) = (self.rate, self.wave);
        let gate = self.gate.clone();
        let requests = self.requests.get_or_insert_with(|| {
            let (requests, asked) = mpsc::channel::<PathBuf>();
            let (send, results) = mpsc::channel();
            self.results = Some(results);
            std::thread::spawn(move || {
                while let Ok(mut path) = asked.recv() {
                    gate.wait_idle();
                    // Only the newest matters.
                    while let Ok(newer) = asked.try_recv() {
                        path = newer;
                    }
                    let read = read(&path, rate, wave);
                    if send.send((path, read)).is_err() {
                        return;
                    }
                }
            });
            requests
        });
        if requests.send(path.to_path_buf()).is_ok() {
            self.waiting = Some(path.to_path_buf());
        }
        None
    }

    /// Whether a file asked for is still being read.
    pub fn is_waiting(&self) -> bool {
        self.waiting.is_some()
    }

    /// Take in the files read since last asked, and say which they were.
    pub(crate) fn poll(&mut self) -> Vec<PathBuf> {
        let mut done = Vec::new();
        while let Some(Ok((path, read))) = self.results.as_ref().map(Receiver::try_recv) {
            self.keep(path.clone(), read);
            done.push(path);
        }
        done
    }

    /// Wait up to `limit` for the file asked for, taking in any others on the way, for tests and
    /// the screenshots.
    pub(crate) fn wait(&mut self, limit: Duration) -> Vec<PathBuf> {
        let until = Instant::now() + limit;
        let mut done = self.poll();
        while self.waiting.is_some() {
            let Some(results) = self.results.as_ref() else {
                break;
            };
            match results.recv_timeout(until.saturating_duration_since(Instant::now())) {
                Ok((path, read)) => {
                    self.keep(path.clone(), read);
                    done.push(path);
                }
                Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => break,
            }
        }
        done
    }

    fn keep(&mut self, path: PathBuf, read: Read) {
        if self.waiting.as_ref() == Some(&path) {
            self.waiting = None;
        }
        self.kept.retain(|(kept, _)| *kept != path);
        self.kept.push((path, read));
        let over = self.kept.len().saturating_sub(KEPT);
        self.kept.drain(..over);
    }
}

/// Read a file and fold its waveform.
fn read(path: &Path, rate: u32, (columns, rows): (usize, usize)) -> Read {
    let (sample, info) = load_sample_with_info(path, rate).map_err(|error| error.to_string())?;
    let wave = graphics::waveform_spans(&sample.frames, columns, rows);
    let end = vt_model::tag::sound_end(&sample.frames);
    let heard = vt_model::tag::guess_heard(sample.frames.len() as u64, rate, end);
    Ok(Arc::new(Loaded {
        sample: Arc::new(sample),
        info,
        wave,
        heard,
    }))
}

/// How many frames of a file the song loader decodes before it looks again at what's wanted most:
/// about two thirds of a second at 48 kHz, a chunk of the pool's.
pub(crate) const PIECE_FRAMES: usize = 1 << 15;

/// What the song loader decodes first, most wanted first. Speculative work comes after all of
/// these, as it waits at the [`Gate`] until there are none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Priority {
    /// A file a voice is playing, which may be about to reach frames not in yet.
    Playing,
    /// The first second of a file that hasn't got that far, so it can start at once.
    Start,
    /// The rest of the song's files, in the order they were asked for.
    Rest,
}

/// How wanted a file is, with these playing and starts this many frames long.
pub(crate) fn priority(pending: &Pending, playing: &[SampleId], start: u64) -> Priority {
    if playing.contains(&pending.id) {
        Priority::Playing
    } else if pending.decoded() < start.min(pending.length()) {
        Priority::Start
    } else {
        Priority::Rest
    }
}

/// The file to decode a piece of next: the most wanted, and the first asked for among equals.
pub(crate) fn next_job(jobs: &[Pending], playing: &[SampleId], start: u64) -> Option<usize> {
    (0..jobs.len()).min_by_key(|at| (priority(&jobs[*at], playing, start), *at))
}

/// A file decoded to its end, or why it couldn't be: its ID, its path in the pool, the chunks it
/// filled, so its sound takes their place only if they're still there, and its whole sound.
#[derive(Debug)]
pub(crate) struct Decoded {
    pub id: SampleId,
    pub path: String,
    pub growing: Arc<Growing>,
    pub result: Result<SampleData, String>,
}

impl Decoded {
    fn of(pending: &Pending, result: Result<(), String>) -> Self {
        Self {
            id: pending.id,
            path: pending.path.clone(),
            growing: Arc::clone(pending.growing()),
            result: result.map(|()| pending.whole()),
        }
    }
}

/// What the song loader and the edit thread share.
#[derive(Default)]
struct State {
    /// The files still to decode, in the order they were asked for.
    jobs: Vec<Pending>,
    /// The files voices are playing, as the engine last said.
    playing: Vec<SampleId>,
    /// How many files the thread has taken out to decode a piece of.
    out: usize,
    /// Whether the thread is to take nothing, as while the edit thread finishes every file, or
    /// as a test holds it.
    held: bool,
    /// Whether the loader is gone, so the thread ends and nothing waits at the gate.
    gone: bool,
    /// Counted up each time the files are dropped, so one the thread had out isn't put back.
    generation: u64,
    /// How many frames a file's start is, at the program's rate.
    start: u64,
}

impl State {
    /// Whether there's nothing of the song's to decode.
    fn idle(&self) -> bool {
        self.gone || (self.jobs.is_empty() && self.out == 0)
    }
}

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    changed: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// Where speculative work waits while the song's files are decoding. One not tied to a loader
/// never waits.
#[derive(Clone, Default)]
pub struct Gate(Option<Arc<Shared>>);

impl Gate {
    /// Wait until the song loader has nothing to decode.
    pub fn wait_idle(&self) {
        let Some(shared) = &self.0 else {
            return;
        };
        let mut state = shared.lock();
        while !state.idle() {
            state = shared
                .changed
                .wait(state)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
        }
    }
}

/// The thread that decodes the song's files to their ends, started when the first is given it.
pub struct SongLoader {
    shared: Arc<Shared>,
    results: Option<Receiver<Decoded>>,
    /// The paths given it and not back yet.
    waiting: HashSet<String>,
    /// The paths the memory budget let go of the decoded sound of, to open again if the song
    /// plays them again, and those that then couldn't be, not to try again.
    pub(crate) evicted: HashSet<String>,
    pub(crate) failed: HashSet<String>,
}

impl Drop for SongLoader {
    fn drop(&mut self) {
        self.shared.lock().gone = true;
        self.shared.changed.notify_all();
    }
}

impl SongLoader {
    /// Ready to decode files at this rate, each one's first second counting as its start.
    pub fn new(rate: u32) -> Self {
        let loader = Self {
            shared: Arc::default(),
            results: None,
            waiting: HashSet::new(),
            evicted: HashSet::new(),
            failed: HashSet::new(),
        };
        loader.set_rate(rate);
        loader
    }

    /// Count a file's first second at this rate as its start, as the program plays at it now.
    pub fn set_rate(&self, rate: u32) {
        self.shared.lock().start = u64::from(START_SECONDS) * u64::from(rate);
    }

    /// Where speculative work waits for it.
    pub fn gate(&self) -> Gate {
        Gate(Some(Arc::clone(&self.shared)))
    }

    /// Decode these files to their ends in the background.
    pub fn add(&mut self, pending: Vec<Pending>) {
        if pending.is_empty() {
            return;
        }
        self.waiting
            .extend(pending.iter().map(|pending| pending.path.clone()));
        if self.results.is_none() {
            let (send, results) = mpsc::channel();
            self.results = Some(results);
            let shared = Arc::clone(&self.shared);
            std::thread::spawn(move || work(&shared, &send));
        }
        self.shared.lock().jobs.extend(pending);
        self.shared.changed.notify_all();
    }

    /// Whether a path is being decoded.
    pub fn is_loading(&self, path: &str) -> bool {
        self.waiting.contains(path)
    }

    /// Whether any file is still being decoded.
    pub fn is_waiting(&self) -> bool {
        !self.waiting.is_empty()
    }

    /// Note which files voices are playing, which it decodes first.
    pub fn set_playing(&self, playing: &[SampleId]) {
        let mut state = self.shared.lock();
        if state.playing != playing {
            state.playing = playing.to_vec();
        }
    }

    /// Take nothing more, or carry on, for a test to look while files are still decoding.
    pub fn hold(&self, held: bool) {
        self.shared.lock().held = held;
        self.shared.changed.notify_all();
    }

    /// Drop every file still to decode, as another project opens or the rate changes: what the
    /// thread is decoding now comes back, and isn't taken in, as its chunks are gone from the pool.
    pub fn clear(&mut self) {
        {
            let mut state = self.shared.lock();
            state.jobs.clear();
            state.generation += 1;
        }
        self.shared.changed.notify_all();
        self.waiting.clear();
        self.evicted.clear();
        self.failed.clear();
    }

    /// Take in the files decoded since last asked.
    pub(crate) fn poll(&mut self) -> Vec<Decoded> {
        let mut done = Vec::new();
        while let Some(Ok(decoded)) = self.results.as_ref().map(Receiver::try_recv) {
            self.waiting.remove(&decoded.path);
            done.push(decoded);
        }
        done
    }

    /// Decode every file still to come to its end, here and now, as a render must so it's the
    /// same however far the background had got, and take in those the thread finished.
    pub(crate) fn finish(&mut self) -> Vec<Decoded> {
        let jobs = {
            let mut state = self.shared.lock();
            state.held = true;
            while state.out > 0 {
                state = self
                    .shared
                    .changed
                    .wait(state)
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
            }
            let jobs = std::mem::take(&mut state.jobs);
            state.held = false;
            jobs
        };
        self.shared.changed.notify_all();
        let mut done = self.poll();
        for mut pending in jobs {
            let result = pending.finish().map_err(|error| error.to_string());
            self.waiting.remove(&pending.path);
            done.push(Decoded::of(&pending, result));
        }
        done
    }
}

/// The song loader's thread: a piece of the most wanted file at a time, until the loader's gone.
fn work(shared: &Shared, send: &Sender<Decoded>) {
    loop {
        let (at, mut pending, generation, start) = {
            let mut state = shared.lock();
            loop {
                if state.gone {
                    return;
                }
                if !state.held
                    && let Some(at) = next_job(&state.jobs, &state.playing, state.start)
                {
                    state.out += 1;
                    let pending = state.jobs.remove(at);
                    break (at, pending, state.generation, state.start);
                }
                state = shared
                    .changed
                    .wait(state)
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
            }
        };
        // A start is decoded as far as it goes, and anything else a piece at a time.
        let wanted = match pending.decoded() < start {
            true => (start - pending.decoded()) as usize,
            false => PIECE_FRAMES,
        };
        let result = pending.step(wanted.max(1));
        let finished = match result {
            Ok(false) => None,
            Ok(true) => Some(Ok(())),
            Err(error) => Some(Err(error.to_string())),
        };
        let more = finished.is_none();
        if let Some(result) = finished {
            // Sent before it's counted back in, so whoever waits for the thread finds it.
            let _ = send.send(Decoded::of(&pending, result));
        }
        let mut state = shared.lock();
        state.out -= 1;
        // Back where it was, unless the files were dropped meanwhile.
        if more && state.generation == generation {
            let at = at.min(state.jobs.len());
            state.jobs.insert(at, pending);
        }
        drop(state);
        shared.changed.notify_all();
    }
}

impl Services {
    /// Open the song's files that aren't in the pool lazily, their starts decoded now and the rest
    /// left to the song loader, as a project opens. Gives what couldn't be read.
    pub(crate) fn open_samples(&mut self, song: &Song, folder: Option<&Path>) -> Vec<SampleError> {
        let mut pool = SamplePool::clone(&self.samples);
        let (pending, errors) = project::open_samples(folder, song, self.rate, &mut pool);
        self.samples = Arc::new(pool);
        self.song_loader.add(pending);
        errors
    }

    /// Start again with an empty pool, as another project opens: what's still decoding for the
    /// last is dropped, and the memory budget forgets what it held.
    pub(crate) fn fresh_pool(&mut self) {
        self.song_loader.clear();
        self.renderer.tier = MemoryTier::default();
        self.samples = Arc::new(SamplePool::default());
    }

    /// Tell the song loader which files voices are playing, and take in the files it has decoded
    /// since, playing with their whole sounds.
    pub(crate) fn take_loads(&mut self) {
        if let Some((_, sounding)) = &self.reported.sounding {
            self.song_loader.set_playing(sounding.ids());
        }
        let done = self.song_loader.poll();
        self.keep_loads(done);
    }

    /// Decode every file still to come, here and now, and play with them, as a render of the song
    /// must, so it's the same however far the background had got.
    pub fn finish_loading(&mut self) {
        let done = self.song_loader.finish();
        self.keep_loads(done);
    }

    /// Put decoded files' whole sounds in place of their chunks, under the same IDs. One whose
    /// chunks the pool no longer holds, as after another project opened, is let be.
    fn keep_loads(&mut self, done: Vec<Decoded>) {
        let mut pool = None;
        for decoded in done {
            let same = match self.samples.sound(decoded.id) {
                Some(Sound::Decoding(growing)) => Arc::ptr_eq(growing, &decoded.growing),
                _ => false,
            };
            if !same {
                continue;
            }
            match decoded.result {
                Ok(data) => {
                    self.renderer
                        .tier
                        .touch(Remade::Decoded(decoded.id), sound_bytes(&data));
                    pool.get_or_insert_with(|| SamplePool::clone(&self.samples))
                        .finish_decoding(decoded.id, data);
                }
                Err(error) => self.status = error,
            }
        }
        if let Some(pool) = pool {
            self.samples = Arc::new(pool);
            self.publish();
        }
    }

    /// Open again, lazily, each file the song plays whose decoded sound the memory budget let go
    /// of, as undo can bring back an entry that played one. Its start comes first in the loader.
    pub(crate) fn load_evicted(&mut self) {
        if self.song_loader.evicted.is_empty() {
            return;
        }
        let song = Arc::clone(self.song());
        let mut pool = None;
        let mut pending = Vec::new();
        for source in song.bank.iter().flat_map(|(_, entry)| entry.sources()) {
            if !self.song_loader.evicted.remove(&source.path)
                || self.samples.id_of(&source.path).is_some()
            {
                continue;
            }
            let file = project::resolve_sample(self.folder.as_deref(), &source.path);
            let into = pool.get_or_insert_with(|| SamplePool::clone(&self.samples));
            match open_lazily(into, &source.path, &file, self.rate, 0) {
                Ok((_, more)) => pending.extend(more),
                Err(error) => {
                    self.song_loader.failed.insert(source.path.clone());
                    self.status = error.to_string();
                }
            }
        }
        if let Some(pool) = pool {
            self.samples = Arc::new(pool);
        }
        self.song_loader.add(pending);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(path: &Path, frames: usize) {
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 44_100,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut writer = hound::WavWriter::create(path, spec).unwrap();
        for _ in 0..frames {
            writer.write_sample(1000_i16).unwrap();
        }
        writer.finalize().unwrap();
    }

    fn folder(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("vt-loading-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn a_file_is_read_in_the_background_and_kept() {
        let folder = folder("kept");
        let files: Vec<PathBuf> = (0..=KEPT)
            .map(|at| {
                let path = folder.join(format!("{at}.wav"));
                wav(&path, 44_100);
                path
            })
            .collect();
        let mut loader = Loader::new(48_000, (8, 1));
        assert!(loader.want(&files[0]).is_none(), "not read yet");
        assert!(loader.is_waiting());
        assert!(loader.want(&files[0]).is_none(), "and not asked for twice");
        assert_eq!(loader.wait(WAIT), [files[0].clone()]);
        let read = loader.want(&files[0]).unwrap().unwrap();
        assert_eq!(
            read.info,
            SampleInfo {
                rate: 44_100,
                channels: 1,
                frames: 44_100
            }
        );
        assert!(
            read.sample.frames.len().abs_diff(48_000) <= 2,
            "at the program's rate"
        );
        assert_eq!(read.wave.len(), 8 * 6, "six columns of dots to a character");
        // Only a few are kept.
        for file in &files[1..] {
            loader.want(file);
            assert_eq!(loader.wait(WAIT), std::slice::from_ref(file));
        }
        assert!(loader.get(&files[0]).is_none(), "the oldest has gone");
        assert!(loader.get(&files[KEPT]).is_some());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_file_that_wont_read_says_why() {
        let folder = folder("bad");
        let path = folder.join("bad.wav");
        std::fs::write(&path, "not audio").unwrap();
        let mut loader = Loader::new(48_000, (8, 1));
        loader.want(&path);
        assert_eq!(loader.wait(WAIT), std::slice::from_ref(&path));
        let error = loader.want(&path).unwrap().unwrap_err();
        assert!(error.contains("bad.wav"), "{error}");
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// Files opened lazily, at 8 kHz so they're small: so many seconds each, and so many of each
    /// one's first frames decoded.
    fn opened(folder: &Path, files: &[(usize, u64)]) -> (SamplePool, Vec<Pending>) {
        use vt_model::decoding::open_lazily;
        let mut pool = SamplePool::default();
        let pending = files
            .iter()
            .enumerate()
            .map(|(at, (seconds, start))| {
                let start = *start;
                let path = folder.join(format!("{at}.wav"));
                wav8k(&path, seconds * 8_000);
                let name = format!("{at}.wav");
                open_lazily(&mut pool, &name, &path, 8_000, start)
                    .unwrap()
                    .1
                    .unwrap()
            })
            .collect();
        (pool, pending)
    }

    fn wav8k(path: &Path, frames: usize) {
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 8_000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut writer = hound::WavWriter::create(path, spec).unwrap();
        for at in 0..frames {
            writer.write_sample(((at * 37) % 2000) as i16).unwrap();
        }
        writer.finalize().unwrap();
    }

    use vt_model::samples::SamplePool;

    /// Files voices are playing come first, then the starts of files not started, then the rest
    /// in the order they were asked for (#287).
    #[test]
    fn the_loader_decodes_what_plays_then_starts_then_the_rest() {
        let folder = folder("priority");
        let start = 8_000;
        // The first two have their starts in, the last two don't.
        let (_pool, jobs) = opened(&folder, &[(3, start), (3, start), (3, 0), (3, 0)]);
        let ids: Vec<SampleId> = jobs.iter().map(|job| job.id).collect();
        assert_eq!(priority(&jobs[0], &[], start), Priority::Rest);
        assert_eq!(priority(&jobs[2], &[], start), Priority::Start);
        assert_eq!(priority(&jobs[1], &[ids[1]], start), Priority::Playing);
        assert_eq!(next_job(&jobs, &[], start), Some(2), "a start first");
        assert_eq!(
            next_job(&jobs, &[ids[1]], start),
            Some(1),
            "what plays first"
        );
        assert_eq!(
            next_job(&jobs[..2], &[], start),
            Some(0),
            "in the order asked for"
        );
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// The thread decodes every file to its end, and a render's finish takes what's left here
    /// while the thread is held, the same frames either way.
    #[test]
    fn files_decode_to_their_ends_in_the_background_or_at_once() {
        let folder = folder("songs");
        let start = 8_000;
        let (_pool, pending) = opened(&folder, &[(2, start), (3, start)]);
        let whole: Vec<SampleData> = pending
            .iter()
            .enumerate()
            .map(|(at, _)| {
                vt_model::sample::load_sample(&folder.join(format!("{at}.wav")), 8_000).unwrap()
            })
            .collect();
        let mut loader = SongLoader::new(8_000);
        loader.hold(true);
        loader.add(pending);
        assert!(loader.is_waiting());
        let gate = loader.gate();
        let mut done = loader.finish();
        done.sort_by_key(|decoded| decoded.id);
        assert!(!loader.is_waiting());
        gate.wait_idle();
        let frames: Vec<SampleData> = done.into_iter().map(|d| d.result.unwrap()).collect();
        assert_eq!(frames, whole, "held, finished here");
        let (_pool, pending) = opened(&folder, &[(2, start), (3, start)]);
        let mut loader = SongLoader::new(8_000);
        loader.add(pending);
        let until = Instant::now() + WAIT;
        let mut done = Vec::new();
        while done.len() < 2 && Instant::now() < until {
            done.extend(loader.poll());
            std::thread::yield_now();
        }
        loader.gate().wait_idle();
        done.sort_by_key(|decoded| decoded.id);
        let frames: Vec<SampleData> = done.into_iter().map(|d| d.result.unwrap()).collect();
        assert_eq!(frames, whole, "in the background");
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
