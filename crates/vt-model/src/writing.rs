//! The only operations that write audio, and always as new files (#283): resampling an entry into
//! a new one, `:bake`, which points an entry at one file of what it plays, and `:export`, to a
//! path outside the project. `:clean` finds the files in `samples/` that nothing refers to, and
//! deletes them only when asked. Nothing is ever written over a file: a new file is named after
//! its entry with a short hash of its bytes, and the same bytes again find the file already there.
//!
//! What's written is what the entry plays, its timeline composed and its recipe rendered, as the
//! pool holds it, at the program's rate. A file for the program is 32-bit float, so it loads back
//! to the very frames it was written from; a file for the Octatrack is 24-bit at 44.1 kHz, as the
//! machine plays. The entry's points come along: through each step of its recipe, and from its
//! first file's rate to the program's.

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::bank::{ContentHash, Loop, Points, SampleEdit, Source, Timeline};
use crate::octatrack::{OtFile, OtLoop, OtSlice};
use crate::project::{ProjectError, SAMPLES_DIR, resolve_sample};
use crate::recipe::Recipe;
use crate::riff::{Cue, LoopKind, Markers, SampleLoop};
use crate::ron_file;
use crate::sample::is_sample_file;
use crate::samples::Rates;

/// The rate the Octatrack plays its samples at, which `:export ot` writes.
pub const OCTATRACK_RATE: u32 = 44_100;

/// How many hex digits of a file's content hash its name ends with.
const HASH_DIGITS: usize = 8;

/// The longest a new file's name is before its hash, in characters.
const STEM_CHARS: usize = 40;

/// How a WAV's samples are written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Depth {
    /// 32-bit float, which loads back to the very frames it was written from.
    Float,
    /// 24-bit integers, for hardware that takes no float, as the Octatrack.
    Pcm24,
}

/// Stereo frames as a WAV's bytes, at a rate and a depth.
pub fn wav_bytes(frames: &[[f32; 2]], rate: u32, depth: Depth) -> Result<Vec<u8>, String> {
    let (bits_per_sample, sample_format) = match depth {
        Depth::Float => (32, hound::SampleFormat::Float),
        Depth::Pcm24 => (24, hound::SampleFormat::Int),
    };
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: rate,
        bits_per_sample,
        sample_format,
    };
    let text = |error: hound::Error| error.to_string();
    let mut bytes = io::Cursor::new(Vec::with_capacity(frames.len() * 8 + 64));
    {
        let mut writer = hound::WavWriter::new(&mut bytes, spec).map_err(text)?;
        for sample in frames.iter().flatten() {
            match depth {
                Depth::Float => writer.write_sample(*sample).map_err(text)?,
                Depth::Pcm24 => {
                    let whole = (sample.clamp(-1.0, 1.0) * 8_388_607.0).round() as i32;
                    writer.write_sample(whole).map_err(text)?;
                }
            }
        }
        writer.finalize().map_err(text)?;
    }
    Ok(bytes.into_inner())
}

/// Stereo frames at one rate converted to another, by the same converter a file loaded at
/// another rate goes through.
pub fn convert_rate(frames: &[[f32; 2]], from: u32, to: u32) -> Result<Vec<[f32; 2]>, String> {
    if from == to {
        return Ok(frames.to_vec());
    }
    let interleaved: Vec<f32> = frames.iter().flatten().copied().collect();
    let converted = crate::sample::resample(&interleaved, from, to)?;
    Ok(converted.as_chunks::<2>().0.to_vec())
}

/// A name a file can have from an entry's: its letters, digits, `-` and `_`, anything else a `-`,
/// or `sample` if that leaves nothing.
pub fn file_stem_of(name: &str) -> String {
    let mut stem = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() || c == '_' {
            stem.push(c);
        } else if !stem.ends_with('-') {
            stem.push('-');
        }
    }
    let stem: String = stem.trim_matches('-').chars().take(STEM_CHARS).collect();
    match stem.trim_end_matches('-') {
        "" => "sample".to_owned(),
        stem => stem.to_owned(),
    }
}

/// A file written by [`write_new`], or found already there with the same bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewFile {
    pub file: PathBuf,
    pub hash: ContentHash,
    /// Whether it was written, rather than found.
    pub written: bool,
}

/// Write bytes as a new file in a folder, named `stem-1a2b3c4d.wav` from the start of their
/// content hash. A file of that name with the same bytes is the one, and is left as it is; one
/// with other bytes is never written over, the next name, `stem-1a2b3c4d-2.wav`, being tried.
pub fn write_new(folder: &Path, stem: &str, bytes: &[u8]) -> Result<NewFile, ProjectError> {
    let hash = ContentHash::of(bytes);
    let short = &hash.to_string()[..HASH_DIGITS];
    for attempt in 1_u32.. {
        let name = match attempt {
            1 => format!("{stem}-{short}.wav"),
            _ => format!("{stem}-{short}-{attempt}.wav"),
        };
        let file = folder.join(name);
        match fs::read(&file) {
            Ok(existing) if existing == bytes => {
                return Ok(NewFile {
                    file,
                    hash,
                    written: false,
                });
            }
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                ron_file::write_atomic(&file, bytes)?;
                return Ok(NewFile {
                    file,
                    hash,
                    written: true,
                });
            }
            Err(source) => {
                return Err(ProjectError::Io {
                    path: file.display().to_string(),
                    source,
                });
            }
        }
    }
    unreachable!("a name is always found")
}

/// Points with every place moved by `point` and every length, a loop's crossfade and each slice's
/// fades, by `length`.
pub fn mapped_points(
    points: &Points,
    point: impl Fn(u64) -> u64,
    length: impl Fn(u64) -> u64,
) -> Points {
    let fade = |frames: u32| length(u64::from(frames)).min(u64::from(u32::MAX)) as u32;
    let mut mapped = points.clone();
    mapped.start = point(points.start);
    mapped.end = points.end.map(&point);
    mapped.loop_ = points.loop_.map(|found| Loop {
        start: point(found.start),
        end: point(found.end),
        crossfade: fade(found.crossfade),
    });
    for slice in &mut mapped.slices {
        slice.start = point(slice.start);
        slice.over.fade_in = slice.over.fade_in.map(fade);
        slice.over.fade_out = slice.over.fade_out.map(fade);
    }
    mapped
}

/// An entry's edit as it plays from one file of the sound it played, at the program's rate, as
/// `:bake` and `:resample` leave it: the file alone, with no recipe, and every point and fade
/// moved from its first file's frames to the sound's, by the rates the pool holds that sound at,
/// `rates`, which take in a recipe's stretch, so it plays the same frames. A stretch `scale` times
/// as long leaves it at a tempo `scale` times slower than the one it says it was made at.
/// Normalising is from its file's peak, which isn't the render's, so a gain of `peak`'s in its
/// place keeps the level it had.
pub fn baked_edit(
    edit: &SampleEdit,
    rates: Rates,
    scale: f64,
    source: Source,
    normalize_peak: Option<f32>,
) -> SampleEdit {
    let point = |frame: u64| rates.loaded_frame(frame);
    let length = |frames: u64| rates.loaded_frame(frames);
    let mut hints = edit.hints;
    hints.millibpm = hints.millibpm.map(|own| {
        (f64::from(own) / scale)
            .round()
            .clamp(1.0, f64::from(u32::MAX)) as u32
    });
    let mut play = edit.play;
    play.fade_in = length(u64::from(play.fade_in)).min(u64::from(u32::MAX)) as u32;
    play.fade_out = length(u64::from(play.fade_out)).min(u64::from(u32::MAX)) as u32;
    if play.normalize.is_some() {
        play.gain_db += 20.0 * play.normalize_gain(normalize_peak).log10();
        play.normalize = None;
    }
    SampleEdit {
        timeline: Timeline::of(source),
        points: mapped_points(&edit.points, point, length),
        play,
        hints,
        recipe: Recipe::default(),
    }
}

/// The points of a sound printed slice by slice, each starting where `starts` says, with the
/// marks the slices had: none if the entry had no slices, as it was printed whole.
pub fn printed_points(old: &Points, starts: &[u64]) -> Points {
    let mut points = Points::default();
    if old.slices.is_empty() {
        return points;
    }
    points.reslice(starts);
    for (letter, number) in old.marks_in_order() {
        points.set_mark(letter, number);
    }
    points
}

/// The marker chunks a file of a sound this long carries for its points: a cue at each slice's
/// start, labelled with the slice's first mark, as `wav_points` reads it back, its loop as a
/// `smpl` loop, and its root note.
pub fn markers_of(points: &Points, length: u64, root: Option<u8>) -> Markers {
    let cues = points
        .slices
        .iter()
        .enumerate()
        .filter(|(_, slice)| slice.start < length)
        .map(|(number, slice)| Cue {
            id: number as u32 + 1,
            frame: slice.start,
            label: points.marks_of(number).first().map(char::to_string),
        })
        .collect();
    let loops = points
        .loop_
        .filter(|found| found.start < found.end && found.end <= length)
        .map(|found| SampleLoop {
            start: found.start,
            end: found.end,
            kind: LoopKind::Forward,
        })
        .into_iter()
        .collect();
    Markers { cues, loops, root }
}

/// An Octatrack `.ot` for a sound this long with these points: its trim the entry's start and
/// end, its loop from the loop's start, its gain the entry's within the machine's ±24 dB, its
/// tempo, and a slice for each of the entry's, up to the 64 the machine holds.
pub fn ot_of(points: &Points, length: u64, millibpm: u32, gain_db: f32) -> OtFile {
    let frame = |frame: u64| frame.min(u64::from(u32::MAX)) as u32;
    let end = points.end_in(length);
    let mut ot = OtFile::new(frame(length), 120);
    ot.tempo = (u64::from(millibpm) * 24 / 1000).clamp(720, 7200) as u32;
    ot.trim_start = frame(points.start.min(end));
    ot.trim_end = frame(end);
    if let Some(found) = points.loop_.filter(|found| found.start < end) {
        ot.loop_mode = OtLoop::On;
        ot.loop_start = frame(found.start);
    }
    ot.gain = (48.0 + (gain_db * 2.0).round()).clamp(0.0, 96.0) as u16;
    ot.slices = (0..points.slices.len().min(64))
        .map(|number| {
            let frames = points.slice_frames(number, length);
            OtSlice {
                start: frame(frames.start),
                end: frame(frames.end),
                loop_start: None,
            }
        })
        .collect();
    ot
}

/// A file in a project's `samples/` folder nothing refers to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unused {
    /// Its name in `samples/`.
    pub name: String,
    pub file: PathBuf,
    pub bytes: u64,
}

/// The sample files in a project's `samples/` folder that none of these sources refers to, nor
/// is one of `keep`, by name: a source refers to the file where it points, or, if nothing is
/// there, to a file with its content, as opening the song would find it. The sources are every
/// version's the undo history holds, so a file `u` could bring back is in use.
pub fn unused_samples<'a>(
    folder: &Path,
    sources: impl IntoIterator<Item = &'a Source>,
    keep: &[PathBuf],
) -> Vec<Unused> {
    let mut seen: HashSet<&str> = HashSet::new();
    let mut used: HashSet<PathBuf> = keep
        .iter()
        .filter_map(|file| file.canonicalize().ok())
        .collect();
    let mut missing: HashSet<ContentHash> = HashSet::new();
    for source in sources {
        if !seen.insert(source.path.as_str()) {
            continue;
        }
        match resolve_sample(Some(folder), &source.path).canonicalize() {
            Ok(file) => {
                used.insert(file);
            }
            Err(_) if source.hash.is_known() => {
                missing.insert(source.hash);
            }
            Err(_) => {}
        }
    }
    let Ok(read) = fs::read_dir(folder.join(SAMPLES_DIR)) else {
        return Vec::new();
    };
    let mut unused: Vec<Unused> = read
        .flatten()
        .map(|entry| entry.path())
        .filter(|file| file.is_file() && is_sample_file(file))
        .filter(|file| {
            file.canonicalize()
                .is_ok_and(|canonical| !used.contains(&canonical))
        })
        .filter(|file| {
            missing.is_empty()
                || ContentHash::of_file(file).map_or(true, |hash| !missing.contains(&hash))
        })
        .filter_map(|file| {
            let name = file.file_name()?.to_string_lossy().into_owned();
            let bytes = fs::metadata(&file).map_or(0, |meta| meta.len());
            Some(Unused { name, file, bytes })
        })
        .collect();
    unused.sort_by(|a, b| a.name.cmp(&b.name));
    unused
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bank::{BankEntry, PlayParams, SliceParams};
    use crate::insert::Insert;
    use crate::recipe::Step;
    use crate::riff;
    use crate::sample::load_sample;
    use crate::seeding;

    fn temporary(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("vt-writing-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn noise(frames: usize) -> Vec<[f32; 2]> {
        let mut state: u32 = 0x9E37_79B9;
        (0..frames)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                let value = state as f32 / u32::MAX as f32 - 0.5;
                [value, -value * 0.25]
            })
            .collect()
    }

    /// Four slices of a 1000-frame sound, the second named `a`, with a loop.
    fn sliced() -> Points {
        let mut points = Points::default();
        points.reslice(&[0, 250, 500, 750]);
        points.set_mark('a', 1);
        points.loop_ = Some(Loop {
            start: 500,
            end: 1000,
            crossfade: 10,
        });
        points
    }

    #[test]
    fn a_float_wav_loads_back_to_the_frames_it_was_written_from() {
        let folder = temporary("float");
        let frames = noise(3000);
        let bytes = wav_bytes(&frames, 48_000, Depth::Float).unwrap();
        let file = folder.join("a.wav");
        fs::write(&file, &bytes).unwrap();
        assert_eq!(load_sample(&file, 48_000).unwrap().frames, frames);
        // With cue chunks after its audio, too.
        let marked = riff::with_markers(&bytes, &markers_of(&sliced(), 3000, Some(60))).unwrap();
        fs::write(&file, &marked).unwrap();
        assert_eq!(load_sample(&file, 48_000).unwrap().frames, frames);
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_new_file_never_writes_over_another_and_the_same_bytes_find_theirs() {
        let folder = temporary("new");
        let first = write_new(&folder, "amen", b"one").unwrap();
        assert!(first.written);
        let name = first
            .file
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        assert_eq!(
            name,
            format!("amen-{}.wav", &ContentHash::of(b"one").to_string()[..8])
        );
        let again = write_new(&folder, "amen", b"one").unwrap();
        assert_eq!(
            (again.file.clone(), again.written),
            (first.file.clone(), false)
        );
        // Another file already has the name: it's left alone.
        fs::write(folder.join(&name), b"someone else's").unwrap();
        let beside = write_new(&folder, "amen", b"one").unwrap();
        assert_ne!(beside.file, first.file);
        assert_eq!(fs::read(&first.file).unwrap(), b"someone else's");
        assert_eq!(fs::read(&beside.file).unwrap(), b"one");
        assert_eq!(file_stem_of("Amen break: 2 (fast)"), "Amen-break-2-fast");
        assert_eq!(file_stem_of("!!!"), "sample");
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn baking_moves_points_through_the_recipe_and_to_the_programs_rate() {
        let mut entry = BankEntry::of_file("a.wav", ContentHash(1));
        entry.edit.points = sliced();
        entry.edit.points.start = 100;
        entry.edit.points.slices[2].over = SliceParams {
            fade_in: Some(441),
            ..SliceParams::default()
        };
        entry.edit.play = PlayParams {
            fade_out: 4410,
            normalize: Some(-6.0),
            gain_db: 1.0,
            ..PlayParams::default()
        };
        entry.edit.recipe.steps.push(Step::Freeze {
            chain: vec![Insert::Empty],
            range: None,
            tail_ms: 100,
            reverse: crate::recipe::Reverse::Off,
        });
        let rates = Rates {
            file: 44_100,
            loaded: 48_000,
        };
        let source = Source {
            path: "samples/a-1.wav".to_owned(),
            hash: ContentHash(2),
        };
        let baked = baked_edit(&entry.edit, rates, 1.0, source.clone(), Some(0.5));
        assert_eq!(baked.timeline, Timeline::of(source));
        assert!(baked.recipe.is_empty());
        let starts: Vec<u64> = baked
            .points
            .slices
            .iter()
            .map(|slice| slice.start)
            .collect();
        assert_eq!(starts, [0, 272, 544, 816]);
        assert_eq!(baked.points.start, 109);
        assert_eq!(baked.points.marked('a'), Some(1));
        assert_eq!(baked.points.loop_.map(|found| found.crossfade), Some(11));
        assert_eq!(baked.points.slices[2].over.fade_in, Some(480));
        assert_eq!(baked.play.fade_out, 4800);
        assert_eq!(baked.play.normalize, None);
        // -6 dBFS from a peak of 0.5 is about 0 dB more, on top of its own 1 dB.
        assert!((baked.play.gain_db - (1.0 - 6.0 + 6.0206)).abs() < 1e-3);
        assert_eq!(baked.hints, entry.edit.hints);
    }

    #[test]
    fn a_wavs_cues_and_an_ot_read_back_through_seeding_with_their_slices() {
        let folder = temporary("seed");
        let points = sliced();
        let frames = noise(1000);
        let bytes = riff::with_markers(
            &wav_bytes(&frames, 48_000, Depth::Float).unwrap(),
            &markers_of(&points, 1000, None),
        )
        .unwrap();
        let file = folder.join("break.wav");
        fs::write(&file, &bytes).unwrap();
        let seed = seeding::seed(&file, &bytes, 1000);
        assert_eq!(seed.points.slices.len(), 4);
        let starts: Vec<u64> = seed.points.slices.iter().map(|slice| slice.start).collect();
        assert_eq!(starts, [0, 250, 500, 750]);
        assert_eq!(seed.points.marked('a'), Some(1));
        assert_eq!(
            seed.points.loop_.map(|found| (found.start, found.end)),
            Some((500, 1000))
        );
        let ot = ot_of(&points, 1000, 120_000, -3.0);
        fs::write(folder.join("break.ot"), ot.to_bytes()).unwrap();
        let seed = seeding::seed(&file, &bytes, 1000);
        assert_eq!(seed.from, ["break.ot"]);
        let starts: Vec<u64> = seed.points.slices.iter().map(|slice| slice.start).collect();
        assert_eq!(starts, [0, 250, 500, 750]);
        assert_eq!(seed.gain_db, Some(-3.0));
        assert_eq!(seed.millibpm, Some(120_000));
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn printed_slices_keep_their_marks() {
        let points = printed_points(&sliced(), &[0, 300, 650, 900]);
        let starts: Vec<u64> = points.slices.iter().map(|slice| slice.start).collect();
        assert_eq!(starts, [0, 300, 650, 900]);
        assert_eq!(points.marked('a'), Some(1));
        assert!(printed_points(&Points::default(), &[0]).is_whole());
    }

    #[test]
    fn clean_finds_only_files_nothing_refers_to() {
        let folder = temporary("clean");
        let samples = folder.join(SAMPLES_DIR);
        fs::create_dir_all(&samples).unwrap();
        for name in [
            "kept.wav",
            "old.wav",
            "moved.wav",
            "recording.wav",
            "notes.txt",
        ] {
            fs::write(samples.join(name), name).unwrap();
        }
        let kept = Source {
            path: "samples/kept.wav".to_owned(),
            hash: ContentHash::of(b"kept.wav"),
        };
        // A source whose file has gone refers to a file with its content, as opening finds it.
        let gone = Source {
            path: "samples/gone.wav".to_owned(),
            hash: ContentHash::of(b"moved.wav"),
        };
        let unused = unused_samples(&folder, [&kept, &gone], &[samples.join("recording.wav")]);
        let names: Vec<&str> = unused.iter().map(|file| file.name.as_str()).collect();
        assert_eq!(names, ["old.wav"]);
        assert_eq!(unused[0].bytes, 7);
        fs::remove_dir_all(&folder).unwrap();
    }
}
