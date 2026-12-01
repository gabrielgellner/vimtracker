//! The only commands that write audio, and always as new files (#283): `:resample` and `:bake`
//! into the project's `samples/` folder, and `:export` to a path outside the project. `:clean`
//! finds what in `samples/` nothing refers to, the undo history included, and deletes it only
//! when asked. Nothing is ever written over a source.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use vt_engine::printing::print_span;
use vt_engine::published::render_key;
use vt_model::action::Action;
use vt_model::bank::{BankEntry, ContentHash, PlayParams, Points, SampleEdit, Source, Timeline};
use vt_model::playable::{Playable, normalize_peak};
use vt_model::project::{self, SAMPLES_DIR};
use vt_model::recipe::Recipe;
use vt_model::riff::with_markers;
use vt_model::sample::SampleData;
use vt_model::samples::{Rates, SamplePool, Sound};
use vt_model::writing::{
    Depth, OCTATRACK_RATE, Unused, baked_edit, convert_rate, file_stem_of, mapped_points,
    markers_of, ot_of, printed_points, unused_samples, wav_bytes, write_new,
};

use crate::services::Services;
use crate::services::banking::FULL;

/// What `:export` writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportKind {
    /// One WAV with a cue at each slice, its loop and its root note, as the M8 reads one.
    Wav,
    /// A 24-bit WAV at 44.1 kHz and an `.ot` beside it, for the Octatrack.
    Ot,
    /// One WAV per slice, into a folder, as Renoise's Destructively Render Slices and the MPC's
    /// Convert make them.
    Slices,
}

/// `:export`'s words, before its path.
pub(crate) const EXPORT_WORDS: [&str; 2] = ["ot", "slices"];

/// Where a song not saved yet keeps the samples it makes, as it keeps its recordings, until `:w`
/// copies what it plays into its own `samples/`.
const UNSAVED_FOLDER: &str = "vimtracker-samples";

/// The sound a bank entry plays, its timeline composed and its recipe rendered, as the pool holds
/// it, with the rates its points are found at and how it plays.
struct Played {
    data: Arc<SampleData>,
    rates: Rates,
    playable: Playable,
}

/// A size in bytes as a person reads it, as `3.4 MB`.
pub(crate) fn size_said(bytes: u64) -> String {
    match bytes {
        0..1_000 => format!("{bytes} B"),
        1_000..1_000_000 => format!("{:.0} KB", bytes as f64 / 1e3),
        _ => format!("{:.1} MB", bytes as f64 / 1e6),
    }
}

impl Services {
    /// The sound an entry plays, waiting for its render if it's still on its way.
    fn played(&mut self, number: u8) -> Result<Played, String> {
        if self.render_pending(number) {
            self.finish_renders();
        }
        let song = Arc::clone(self.song());
        let entry = song
            .bank
            .get(number)
            .ok_or_else(|| format!("There's no sample {number:02X} in the bank"))?;
        let key = render_key(&song, number, entry);
        let playable = Playable::rendered(entry, &self.samples, key, None)
            .ok_or_else(|| format!("Sample {number:02X}'s sound isn't loaded"))?;
        if playable.pending {
            return Err(format!("Sample {number:02X}'s recipe couldn't be rendered"));
        }
        let Sound::Loaded(data) = &playable.sound else {
            return Err(format!("Sample {number:02X} is still recording"));
        };
        Ok(Played {
            data: Arc::clone(data),
            rates: self.samples.rates(playable.sample),
            playable,
        })
    }

    /// Write a sound into a new file in the project's `samples/`, at the program's rate in 32-bit
    /// float so it loads back to the same frames, with cue chunks for these points, and load it:
    /// the source an entry plays it by, and whether it was written rather than found there.
    pub(crate) fn write_sample(
        &mut self,
        name: &str,
        frames: &[[f32; 2]],
        points: &Points,
        root: Option<u8>,
    ) -> Result<(Source, bool), String> {
        if self.live.read_only {
            return Err(
                "This song is read-only, so nothing is written into its folder: :set rw lets it be"
                    .to_owned(),
            );
        }
        let folder = match &self.folder {
            Some(folder) => folder.join(SAMPLES_DIR),
            None => std::env::temp_dir().join(UNSAVED_FOLDER),
        };
        let bytes = wav_bytes(frames, self.rate, Depth::Float)?;
        let markers = markers_of(points, frames.len() as u64, root);
        let bytes = with_markers(&bytes, &markers).map_err(|error| error.to_string())?;
        let new = write_new(&folder, &file_stem_of(name), &bytes).map_err(|e| e.to_string())?;
        let path = match &self.folder {
            Some(_) => {
                let name = new.file.file_name().unwrap_or_default().to_string_lossy();
                format!("{SAMPLES_DIR}/{name}")
            }
            None => new.file.display().to_string(),
        };
        let mut pool = SamplePool::clone(&self.samples);
        pool.load(&path, &new.file, self.rate)
            .map_err(|error| error.to_string())?;
        self.samples = Arc::new(pool);
        Ok((
            Source {
                path,
                hash: new.hash,
            },
            new.written,
        ))
    }

    /// `:bake`: write what an entry plays, its timeline and recipe, into one new file in
    /// `samples/`, with a cue at each slice, and point the entry at it with no recipe, its points
    /// moved through the recipe, as one undo step. `u` brings the recipe back, and the file stays.
    pub(crate) fn bake_sample(&mut self, number: u8) {
        self.status = self.bake(number).unwrap_or_else(|error| error);
    }

    fn bake(&mut self, number: u8) -> Result<String, String> {
        let entry = self.entry_numbered(number)?;
        if entry.edit.timeline.is_plain() && entry.edit.recipe.is_empty() {
            return Err(format!(
                "Sample {number:02X} plays its file as it is, so there's nothing to bake"
            ));
        }
        let played = self.played(number)?;
        let peak = normalize_peak(&entry, &self.samples);
        let mut edit = baked_edit(
            &entry.edit,
            played.rates,
            played.playable.scale,
            unwritten(),
            peak,
        );
        let (source, written) = self.write_sample(
            &entry.name,
            &played.data.frames,
            &edit.points,
            edit.hints.root,
        )?;
        edit.timeline = Timeline::of(source.clone());
        let baked = BankEntry { edit, ..entry };
        if !self.applied(&Action::SetBankEntry {
            number,
            entry: Some(baked),
        }) {
            return Err(self.status.clone());
        }
        let found = if written { "" } else { ", already there" };
        Ok(format!(
            "Sample {number:02X} baked into {}{found}: u brings its recipe back, and the file stays",
            source.path
        ))
    }

    /// `:resample`: what an entry plays, its timeline and recipe, as a new entry at the bank's
    /// first free number, over a new file in `samples/`, with its points and settings, so it
    /// plays the same; or with `print`, `:resample play`, with its settings printed in, each slice
    /// as a note at its root plays it, one after another. The track plays the new entry, and the
    /// first is left as it was. One undo step.
    pub(crate) fn resample_sample(&mut self, number: u8, print: bool) {
        self.status = self.resample(number, print).unwrap_or_else(|error| error);
    }

    fn resample(&mut self, number: u8, print: bool) -> Result<String, String> {
        let entry = self.entry_numbered(number)?;
        let free = self.song().bank.free().ok_or_else(|| FULL.to_owned())?;
        let played = self.played(number)?;
        let mut printed = Vec::new();
        let edit = if print {
            let spans = &played.playable.spans;
            let mut starts = Vec::with_capacity(spans.len());
            for span in spans {
                starts.push(printed.len() as u64);
                printed.extend(print_span(&played.data.frames, *span));
            }
            let mut hints = entry.edit.hints;
            // A tuned sample printed is another length, so says nothing of its bars or tempo.
            let play = entry.edit.play;
            let tuned = |over: &vt_model::bank::SliceParams| over.over(play).tune != 0;
            let slices = &entry.edit.points.slices;
            if play.tune != 0 || play.cents != 0 || slices.iter().any(|slice| tuned(&slice.over)) {
                hints.set_length_steps(None);
                hints.millibpm = None;
            }
            SampleEdit {
                timeline: Timeline::of(unwritten()),
                points: printed_points(&entry.edit.points, &starts),
                play: PlayParams {
                    warp: entry.edit.play.warp,
                    snap_zero: entry.edit.play.snap_zero,
                    ..PlayParams::default()
                },
                hints,
                recipe: Recipe::default(),
            }
        } else {
            let peak = normalize_peak(&entry, &self.samples);
            baked_edit(
                &entry.edit,
                played.rates,
                played.playable.scale,
                unwritten(),
                peak,
            )
        };
        let frames = if print { &printed } else { &played.data.frames };
        let name = format!("{} resample", entry.name);
        let (source, _) = self.write_sample(&name, frames, &edit.points, edit.hints.root)?;
        let new = BankEntry {
            label: entry.label,
            name,
            edit: SampleEdit {
                timeline: Timeline::of(source.clone()),
                ..edit
            },
        };
        let track = self.cursor.track;
        if !self.applied(&Action::Batch(vec![
            Action::SetBankEntry {
                number: free,
                entry: Some(new),
            },
            Action::SetTrackSample {
                track,
                sample: free,
            },
        ])) {
            return Err(self.status.clone());
        }
        let how = if print {
            "with its settings printed in"
        } else {
            "playing as it did"
        };
        Ok(format!(
            "Sample {free:02X} is {number:02X} resampled {how}, in {}, and track {:02} plays it: \
             u to undo",
            source.path,
            track + 1
        ))
    }

    /// `:export`: what an entry plays, written outside the project, never over one of the bank's
    /// files, and over another file only if forced: a WAV with a cue at each slice, its loop and
    /// root note; with `ot`, a 24-bit WAV at 44.1 kHz and an `.ot` beside it; with `slices`, one
    /// WAV per slice into a folder.
    pub(crate) fn export_sample(&mut self, number: u8, kind: ExportKind, path: &Path, force: bool) {
        self.status = self
            .export(number, kind, path, force)
            .unwrap_or_else(|error| error);
    }

    fn export(
        &mut self,
        number: u8,
        kind: ExportKind,
        path: &Path,
        force: bool,
    ) -> Result<String, String> {
        let entry = self.entry_numbered(number)?;
        let played = self.played(number)?;
        let peak = normalize_peak(&entry, &self.samples);
        let edit = baked_edit(
            &entry.edit,
            played.rates,
            played.playable.scale,
            unwritten(),
            peak,
        );
        let frames = &played.data.frames;
        let length = frames.len() as u64;
        let write = |file: &Path, bytes: Vec<u8>| {
            vt_model::ron_file::write_atomic(file, bytes).map_err(|error| error.to_string())
        };
        match kind {
            ExportKind::Wav => {
                let file = with_wav_extension(path);
                self.may_write(&file, force)?;
                let bytes = wav_bytes(frames, self.rate, Depth::Float)?;
                let markers = markers_of(&edit.points, length, edit.hints.root);
                write(
                    &file,
                    with_markers(&bytes, &markers).map_err(|e| e.to_string())?,
                )?;
                Ok(format!(
                    "Exported sample {number:02X} to {}, with {}",
                    file.display(),
                    cues_said(markers.cues.len())
                ))
            }
            ExportKind::Ot => {
                let file = with_wav_extension(path);
                let ot_file = file.with_extension("ot");
                self.may_write(&file, force)?;
                self.may_write(&ot_file, force)?;
                let converted = convert_rate(frames, self.rate, OCTATRACK_RATE)?;
                let rates = Rates {
                    file: self.rate,
                    loaded: OCTATRACK_RATE,
                };
                let at = |frame: u64| rates.loaded_frame(frame);
                let points = mapped_points(&edit.points, at, at);
                let length = converted.len() as u64;
                let bytes = wav_bytes(&converted, OCTATRACK_RATE, Depth::Pcm24)?;
                let markers = markers_of(&points, length, edit.hints.root);
                let tempo = edit.hints.millibpm.unwrap_or(self.song().millibpm);
                let ot = ot_of(&points, length, tempo, edit.play.gain_db);
                write(
                    &file,
                    with_markers(&bytes, &markers).map_err(|e| e.to_string())?,
                )?;
                write(&ot_file, ot.to_bytes())?;
                Ok(format!(
                    "Exported sample {number:02X} for the Octatrack to {} and its .ot, with {}",
                    file.display(),
                    slices_said(ot.slices.len())
                ))
            }
            ExportKind::Slices => {
                if entry.edit.points.slices.is_empty() {
                    return Err(format!(
                        "Sample {number:02X} has no slices: :export path writes it whole"
                    ));
                }
                let stem = file_stem_of(&entry.name);
                let files: Vec<PathBuf> = (1..=played.playable.spans.len())
                    .map(|at| path.join(format!("{stem}-{at:02}.wav")))
                    .collect();
                for file in &files {
                    self.may_write(file, force)?;
                }
                for (span, file) in played.playable.spans.iter().zip(&files) {
                    let from = (span.start as usize).min(frames.len());
                    let to = (span.end as usize).clamp(from, frames.len());
                    write(file, wav_bytes(&frames[from..to], self.rate, Depth::Float)?)?;
                }
                Ok(format!(
                    "Exported sample {number:02X}'s {} into {}, {stem}-01.wav on",
                    slices_said(files.len()),
                    path.display()
                ))
            }
        }
    }

    /// Whether a file can be exported to: outside the project, never one of the bank's files, and
    /// over another file only if forced.
    fn may_write(&self, file: &Path, force: bool) -> Result<(), String> {
        let shown = file.display();
        let canonical = |path: &Path| {
            // The nearest folder that's there, with the rest after it, for a file not written yet.
            let mut rest = Vec::new();
            let mut at = path;
            loop {
                if let Ok(found) = at.canonicalize() {
                    return rest.iter().rev().fold(found, |path, part| path.join(part));
                }
                match (at.parent(), at.file_name()) {
                    (Some(parent), Some(name)) => {
                        rest.push(name.to_owned());
                        at = if parent.as_os_str().is_empty() {
                            Path::new(".")
                        } else {
                            parent
                        };
                    }
                    _ => return path.to_path_buf(),
                }
            }
        };
        let target = canonical(file);
        if let Some(folder) = self.folder.as_deref().and_then(|f| f.canonicalize().ok())
            && target.starts_with(&folder)
        {
            return Err(format!(
                "{shown} is inside the project: :export writes outside it, and :resample and \
                 :bake into its samples/"
            ));
        }
        let folder = self.folder.as_deref();
        let source = self
            .song()
            .bank
            .iter()
            .flat_map(|(_, entry)| entry.sources())
            .any(|source| canonical(&project::resolve_sample(folder, &source.path)) == target);
        if source {
            return Err(format!(
                "{shown} is one of the bank's files, and a source is never written over"
            ));
        }
        if file.exists() && !force {
            return Err(format!("{shown} is there already: :export! writes over it"));
        }
        Ok(())
    }

    /// The bank entry with a number, or what's said if there's none.
    fn entry_numbered(&self, number: u8) -> Result<BankEntry, String> {
        self.song().bank.get(number).cloned().ok_or_else(|| {
            format!(
                "Track {:02} plays no sample: K on Sample chooses one",
                self.cursor.track + 1
            )
        })
    }

    /// The files in the project's `samples/` that nothing refers to: no version the undo history
    /// holds, nor the song or its autosave as saved, nor `keep`, a recording being written.
    pub(crate) fn unused_samples(&self, keep: &[PathBuf]) -> Result<Vec<Unused>, String> {
        let Some(folder) = self.folder.as_deref() else {
            return Err("Only a saved song has a samples/ folder to clean".to_owned());
        };
        let saved = [project::load_song(folder), project::load_autosave(folder)];
        let saved: Vec<_> = saved.into_iter().flatten().collect();
        let held = self.history.versions().map(AsRef::as_ref);
        // A Looper's layers are the song's files too, kept as a bank entry or not (#289).
        let sources = held.chain(&saved).flat_map(|song| {
            song.bank
                .iter()
                .flat_map(|(_, entry)| entry.sources())
                .chain(vt_model::looper::loop_sources(song))
        });
        Ok(unused_samples(folder, sources, keep))
    }

    /// `:clean!`: delete the files in `samples/` nothing refers to, or the one named, if nothing
    /// does. It can't be undone, but nothing `u` could bring back refers to them.
    pub(crate) fn clean_samples(&mut self, name: Option<&str>, keep: &[PathBuf]) {
        let unused = match self.unused_samples(keep) {
            Ok(unused) => unused,
            Err(error) => {
                self.status = error;
                return;
            }
        };
        let chosen: Vec<&Unused> = match name {
            Some(name) => unused.iter().filter(|file| file.name == name).collect(),
            None => unused.iter().collect(),
        };
        if chosen.is_empty() {
            self.status = match name {
                Some(name) => format!("{name} is in use, or isn't in samples/, so it stays"),
                None => "Nothing in samples/ is unused".to_owned(),
            };
            return;
        }
        let mut deleted = 0;
        let mut bytes = 0;
        let mut failed = None;
        for file in chosen {
            match fs::remove_file(&file.file) {
                Ok(()) => {
                    deleted += 1;
                    bytes += file.bytes;
                }
                Err(error) => failed = Some(format!("{}: {error}", file.name)),
            }
        }
        let noun = if deleted == 1 { "file" } else { "files" };
        self.status = match failed {
            Some(failed) => format!("Deleted {deleted} {noun}, but not {failed}"),
            None => format!(
                "Deleted {deleted} {noun} nothing refers to from samples/, {}",
                size_said(bytes)
            ),
        };
    }
}

/// The source an edit has before its file is written, which is put in its place after.
fn unwritten() -> Source {
    Source {
        path: String::new(),
        hash: ContentHash::UNKNOWN,
    }
}

/// A path with `.wav` on the end if it has no extension.
fn with_wav_extension(path: &Path) -> PathBuf {
    match path.extension() {
        Some(_) => path.to_path_buf(),
        None => path.with_extension("wav"),
    }
}

fn cues_said(count: usize) -> String {
    match count {
        0 => "no cues".to_owned(),
        1 => "1 cue".to_owned(),
        count => format!("{count} cues"),
    }
}

fn slices_said(count: usize) -> String {
    match count {
        0 => "no slices".to_owned(),
        1 => "1 slice".to_owned(),
        count => format!("{count} slices"),
    }
}
