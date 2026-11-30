//! Decoding a sample file a piece at a time, into stereo `f32` at the rate it plays at, so its
//! start can play while the rest is still being read (#287). Whole or in pieces, a file gives the
//! very same frames: [`load_sample`](crate::sample::load_sample) is this decoder run to the end.
//!
//! The rate converter is `rubato`'s, run a chunk at a time as its `process_all_into_buffer` runs
//! it over a whole sound: the same chunks, the same partial last chunk and the same zeros pumped
//! through after it, its delay trimmed from the front and the whole cut to the length it gives.
//! Only the end needs the length, so nothing waits on it: the frames made before the file's end
//! is reached are given as they come, and none is given past the fewest the whole could have.

use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use std::sync::Arc;

use rubato::audioadapter_buffers::direct::InterleavedSlice;
use rubato::{Fft, FixedSync, Indexing, Resampler};
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

use crate::growing::Growing;
use crate::sample::{SampleData, SampleError, SampleInfo};
use crate::samples::{Rates, SampleId, SamplePool};

/// Input frames per resampler chunk.
pub(crate) const CHUNK: usize = 1024;

/// How a WAV's samples are read.
#[derive(Debug, Clone, Copy)]
enum WavKind {
    Int16,
    Int24,
    Float32,
}

/// The file being read, as it holds its samples.
enum Raw {
    Wav {
        reader: hound::WavReader<BufReader<File>>,
        kind: WavKind,
    },
    Other {
        format: Box<dyn FormatReader>,
        decoder: Box<dyn AudioDecoder>,
        track: u32,
        /// A packet's samples, interleaved, not yet taken.
        packet: Vec<f32>,
        taken: usize,
    },
}

/// The rate converter and what it has made but not given yet.
struct Convert {
    resampler: Fft<f32>,
    /// Its output for one chunk, interleaved.
    scratch: Vec<f32>,
    /// Frames still to drop from the front, the converter's delay.
    trim: usize,
    /// Frames made after the delay, given or not.
    made: u64,
    /// Whether the last, partial chunk has gone through.
    partial: bool,
}

/// A sample file being read a piece at a time.
pub struct Decoder {
    name: String,
    raw: Raw,
    channels: u16,
    file_rate: u32,
    rate: u32,
    /// The file's frames as its header says, if it says.
    header_frames: Option<u64>,
    /// File frames read so far.
    read: u64,
    /// Whether the file has no more.
    ended: bool,
    convert: Option<Convert>,
    /// Stereo at the file's rate, read and not yet converted, interleaved.
    input: Vec<f32>,
    /// Frames at the program's rate made and not yet given.
    held: Vec<[f32; 2]>,
    /// Frames given so far.
    given: u64,
}

impl std::fmt::Debug for Decoder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Decoder")
            .field("name", &self.name)
            .field("given", &self.given)
            .field("ended", &self.ended)
            .finish()
    }
}

impl Decoder {
    /// Open a WAV, AIFF or FLAC file to read at `rate`. AIFF and FLAC are told apart by their
    /// extension, and anything else is read as a WAV: by `hound`, or by `symphonia` if `hound`
    /// can't open it, as with a WAV whose odd chunk before its data has no pad byte.
    pub fn open(path: &Path, rate: u32) -> Result<Self, SampleError> {
        let extension = path
            .extension()
            .map(|extension| extension.to_string_lossy().to_ascii_lowercase());
        match extension.as_deref() {
            Some(other @ ("aif" | "aiff" | "flac")) => Self::open_other(path, other, rate),
            _ => Self::open_wav(path, rate).or_else(|error| match error {
                SampleError::Read { .. } => Self::open_other(path, "wav", rate).map_err(|_| error),
                error => Err(error),
            }),
        }
    }

    fn open_wav(path: &Path, rate: u32) -> Result<Self, SampleError> {
        let name = path.display().to_string();
        let reader = hound::WavReader::open(path).map_err(|source| SampleError::Read {
            path: name.clone(),
            source,
        })?;
        let spec = reader.spec();
        let channels = spec.channels;
        if channels != 1 && channels != 2 {
            return Err(SampleError::Channels {
                path: name,
                channels,
            });
        }
        let kind = match (spec.sample_format, spec.bits_per_sample) {
            (hound::SampleFormat::Int, 16) => WavKind::Int16,
            (hound::SampleFormat::Int, 24) => WavKind::Int24,
            (hound::SampleFormat::Float, 32) => WavKind::Float32,
            _ => return Err(SampleError::Format { path: name }),
        };
        let header_frames = Some(u64::from(reader.duration()));
        Self::new(
            name,
            Raw::Wav { reader, kind },
            channels,
            spec.sample_rate,
            rate,
            header_frames,
        )
    }

    fn open_other(path: &Path, extension: &str, rate: u32) -> Result<Self, SampleError> {
        let name = path.display().to_string();
        let failed = |detail: &dyn std::fmt::Display| SampleError::Decode {
            path: name.clone(),
            detail: detail.to_string(),
        };
        let file = File::open(path).map_err(|e| failed(&e))?;
        let stream = MediaSourceStream::new(Box::new(file), Default::default());
        let mut hint = Hint::new();
        hint.with_extension(extension);
        let format = symphonia::default::get_probe()
            .probe(
                &hint,
                stream,
                FormatOptions::default(),
                MetadataOptions::default(),
            )
            .map_err(|e| failed(&e))?;
        let track = format
            .default_track(TrackType::Audio)
            .ok_or_else(|| failed(&"no audio in the file"))?;
        let track_id = track.id;
        let header_frames = track.num_frames;
        let parameters = track
            .codec_params
            .as_ref()
            .and_then(|parameters| parameters.audio())
            .ok_or_else(|| failed(&"no audio in the file"))?;
        let decoder = symphonia::default::get_codecs()
            .make_audio_decoder(parameters, &AudioDecoderOptions::default())
            .map_err(|e| failed(&e))?;
        let mut raw = Raw::Other {
            format,
            decoder,
            track: track_id,
            packet: Vec::new(),
            taken: 0,
        };
        // The first packet says the channels and the rate.
        let (channels, file_rate) =
            next_packet(&mut raw, &name)?.ok_or_else(|| failed(&"no audio in the file"))?;
        Self::new(name, raw, channels, file_rate, rate, header_frames)
    }

    fn new(
        name: String,
        raw: Raw,
        channels: u16,
        file_rate: u32,
        rate: u32,
        header_frames: Option<u64>,
    ) -> Result<Self, SampleError> {
        let convert = if file_rate == rate {
            None
        } else {
            let resampler = Fft::<f32>::new(
                file_rate as usize,
                rate as usize,
                CHUNK,
                2,
                FixedSync::Input,
            )
            .map_err(|e| SampleError::Resample {
                path: name.clone(),
                detail: e.to_string(),
            })?;
            let scratch = vec![0.0; resampler.output_frames_max() * 2];
            let trim = resampler.output_delay();
            Some(Convert {
                resampler,
                scratch,
                trim,
                made: 0,
                partial: false,
            })
        };
        Ok(Self {
            name,
            raw,
            channels,
            file_rate,
            rate,
            header_frames,
            read: 0,
            ended: false,
            convert,
            input: Vec::new(),
            held: Vec::new(),
            given: 0,
        })
    }

    /// The rates it converts between.
    pub fn rates(&self) -> Rates {
        Rates {
            file: self.file_rate,
            loaded: self.rate,
        }
    }

    /// How many frames it will give at the program's rate, as the file's header says, if it says:
    /// a whole file, read to its end, gives the frames its header counts.
    pub fn length(&self) -> Option<u64> {
        let frames = self.header_frames?;
        Some(self.converted_length(frames))
    }

    /// How many frames so many of the file's make at the program's rate, as the converter counts.
    fn converted_length(&self, frames: u64) -> u64 {
        match &self.convert {
            None => frames,
            Some(convert) => (convert.resampler.resample_ratio() * frames as f64).ceil() as u64,
        }
    }

    /// How many frames it has given.
    pub fn given(&self) -> u64 {
        self.given
    }

    /// Whether it has given every frame.
    pub fn is_done(&self) -> bool {
        self.is_finished_making() && self.held.is_empty()
    }

    /// Whether everything has been made, given or not.
    fn is_finished_making(&self) -> bool {
        self.ended && self.input.is_empty() && self.finished_converting()
    }

    fn finished_converting(&self) -> bool {
        match &self.convert {
            None => true,
            Some(convert) => convert.partial && convert.made >= self.converted_length(self.read),
        }
    }

    /// What the file held, as far as it's been read: its rate, its channels and, once it's read to
    /// the end, its length.
    pub fn info(&self) -> SampleInfo {
        SampleInfo {
            rate: self.file_rate,
            channels: self.channels,
            frames: self.read as usize,
        }
    }

    /// Give up to `most` more frames, onto the end of `out`, and say whether that was the last:
    /// fewer than `most` only at the end.
    pub fn next(&mut self, out: &mut Vec<[f32; 2]>, most: usize) -> Result<bool, SampleError> {
        let mut wanted = most;
        while wanted > 0 {
            let count = wanted.min(self.held.len()).min(self.allowed());
            if count > 0 {
                out.extend(self.held.drain(..count));
                self.given += count as u64;
                wanted -= count;
                continue;
            }
            if self.is_done() {
                break;
            }
            self.make(wanted)?;
        }
        Ok(self.is_done())
    }

    /// How many more frames may be given now: up to the whole's length once the file has ended,
    /// and before then up to the fewest it could have, as it has at least one more frame.
    fn allowed(&self) -> usize {
        let read = if self.ended { self.read } else { self.read + 1 };
        self.converted_length(read).saturating_sub(self.given) as usize
    }

    /// Make more frames into `held`: about `wanted`, or a chunk's worth through the converter.
    fn make(&mut self, wanted: usize) -> Result<(), SampleError> {
        let Some(chunk) = self
            .convert
            .as_ref()
            .map(|c| c.resampler.input_frames_next())
        else {
            if !self.ended {
                self.read_raw(wanted)?;
            }
            self.held.extend_from_slice(self.input.as_chunks::<2>().0);
            self.input.clear();
            return Ok(());
        };
        let buffered = self.input.len() / 2;
        // A whole chunk goes through only with more after it, as the last is a partial one.
        if !self.ended && buffered <= chunk {
            return self.read_raw(chunk + 1 - buffered);
        }
        let partial = self.convert.as_ref().is_some_and(|c| c.partial);
        if buffered > chunk {
            self.convert_chunk(chunk, None)?;
            self.input.drain(..chunk * 2);
        } else if !partial {
            if buffered > 0 {
                self.convert_chunk(buffered, Some(buffered))?;
                self.input.clear();
            }
            if let Some(convert) = &mut self.convert {
                convert.partial = true;
            }
        } else {
            // Zeros through, until it's made the whole length.
            self.convert_chunk(0, Some(0))?;
        }
        if self.is_finished_making() {
            // What's made past the whole's length was never going to be given.
            let most = self.allowed();
            self.held.truncate(most);
        }
        Ok(())
    }

    /// Run `frames` of `input` through the converter as one chunk, read as a partial chunk of
    /// `partial` frames if given.
    fn convert_chunk(&mut self, frames: usize, partial: Option<usize>) -> Result<(), SampleError> {
        let name = &self.name;
        let failed = |e: &dyn std::fmt::Display| SampleError::Resample {
            path: name.clone(),
            detail: e.to_string(),
        };
        let Some(convert) = &mut self.convert else {
            return Ok(());
        };
        let source =
            InterleavedSlice::new(&self.input[..frames * 2], 2, frames).map_err(|e| failed(&e))?;
        let room = convert.scratch.len() / 2;
        let mut target =
            InterleavedSlice::new_mut(&mut convert.scratch, 2, room).map_err(|e| failed(&e))?;
        let indexing = Indexing {
            input_offset: 0,
            output_offset: 0,
            active_channels_mask: None,
            partial_len: partial,
        };
        let (_, out) = convert
            .resampler
            .process_into_buffer(&source, &mut target, Some(&indexing))
            .map_err(|e| failed(&e))?;
        let made = convert.scratch[..out * 2].as_chunks::<2>().0;
        let skip = convert.trim.min(made.len());
        convert.trim -= skip;
        self.held.extend_from_slice(&made[skip..]);
        convert.made += (made.len() - skip) as u64;
        Ok(())
    }

    /// Read up to so many of the file's frames, made stereo, onto `input`, noting the end.
    fn read_raw(&mut self, frames: usize) -> Result<(), SampleError> {
        let frames = frames.max(1);
        let before = self.input.len();
        if matches!(self.raw, Raw::Wav { .. }) {
            self.read_wav(frames)?;
        } else {
            self.read_packets(frames)?;
        }
        self.read += ((self.input.len() - before) / 2) as u64;
        Ok(())
    }

    /// Read up to so many frames with `hound`, made stereo, onto `input`.
    fn read_wav(&mut self, frames: usize) -> Result<(), SampleError> {
        let channels = usize::from(self.channels);
        let Raw::Wav { reader, kind } = &mut self.raw else {
            return Ok(());
        };
        let samples = frames * channels;
        let name = &self.name;
        let read = |source| SampleError::Read {
            path: name.clone(),
            source,
        };
        let mut got = Vec::with_capacity(samples);
        match kind {
            WavKind::Int16 => {
                for s in reader.samples::<i16>().take(samples) {
                    got.push(f32::from(s.map_err(read)?) / 32_768.0);
                }
            }
            WavKind::Int24 => {
                for s in reader.samples::<i32>().take(samples) {
                    got.push(s.map_err(read)? as f32 / 8_388_608.0);
                }
            }
            WavKind::Float32 => {
                for s in reader.samples::<f32>().take(samples) {
                    got.push(s.map_err(read)?);
                }
            }
        }
        if got.len() < samples {
            self.ended = true;
        }
        push_stereo(&mut self.input, &got, channels);
        Ok(())
    }

    /// Read up to so many frames from `symphonia`'s packets, made stereo, onto `input`.
    fn read_packets(&mut self, frames: usize) -> Result<(), SampleError> {
        let channels = usize::from(self.channels);
        let mut left = frames;
        while left > 0 {
            let Raw::Other { packet, taken, .. } = &mut self.raw else {
                return Ok(());
            };
            let available = (packet.len() - *taken) / channels;
            if available > 0 {
                let count = available.min(left);
                let end = *taken + count * channels;
                push_stereo(&mut self.input, &packet[*taken..end], channels);
                *taken = end;
                left -= count;
                continue;
            }
            match next_packet(&mut self.raw, &self.name)? {
                Some((own, _)) if own != self.channels => {
                    return Err(SampleError::Channels {
                        path: self.name.clone(),
                        channels: own,
                    });
                }
                Some(_) => {}
                None => {
                    self.ended = true;
                    return Ok(());
                }
            }
        }
        Ok(())
    }
}

/// Interleaved samples of one or two channels onto the end of stereo.
fn push_stereo(stereo: &mut Vec<f32>, samples: &[f32], channels: usize) {
    if channels == 1 {
        stereo.extend(samples.iter().flat_map(|s| [*s, *s]));
    } else {
        let whole = samples.len() / 2 * 2;
        stereo.extend_from_slice(&samples[..whole]);
    }
}

/// Decode the next packet of a `symphonia` file into its buffer, and give its channels and rate,
/// or none at the end.
fn next_packet(raw: &mut Raw, name: &str) -> Result<Option<(u16, u32)>, SampleError> {
    let Raw::Other {
        format,
        decoder,
        track,
        packet,
        taken,
    } = raw
    else {
        return Ok(None);
    };
    let failed = |detail: &dyn std::fmt::Display| SampleError::Decode {
        path: name.to_owned(),
        detail: detail.to_string(),
    };
    while let Some(next) = format.next_packet().map_err(|e| failed(&e))? {
        if next.track_id != *track {
            continue;
        }
        let buffer = decoder.decode(&next).map_err(|e| failed(&e))?;
        let spec = buffer.spec();
        let channels = u16::try_from(spec.channels().count()).unwrap_or(u16::MAX);
        if channels != 1 && channels != 2 {
            return Err(SampleError::Channels {
                path: name.to_owned(),
                channels,
            });
        }
        buffer.copy_to_vec_interleaved(packet);
        *taken = 0;
        return Ok(Some((channels, spec.rate())));
    }
    Ok(None)
}

/// How much of a file is decoded before it's ready to play, in seconds: its start, as the
/// Deluge keeps the first clusters of every sample in the song loaded so it can start at once.
pub const START_SECONDS: u32 = 1;

/// A file opened lazily: its decoder and the chunks it fills, which the pool holds under its ID
/// until it's whole.
pub struct Pending {
    pub id: SampleId,
    pub path: String,
    decoder: Decoder,
    growing: Arc<Growing>,
    /// Frames past the length its header gave, if it was wrong, kept for the whole sound.
    extra: Vec<[f32; 2]>,
    scratch: Vec<[f32; 2]>,
}

impl std::fmt::Debug for Pending {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pending")
            .field("id", &self.id)
            .field("path", &self.path)
            .field("decoded", &self.decoded())
            .field("length", &self.length())
            .finish()
    }
}

impl Pending {
    /// How many frames it has decoded, at the program's rate.
    pub fn decoded(&self) -> u64 {
        self.decoder.given()
    }

    /// How many it will have.
    pub fn length(&self) -> u64 {
        self.growing.length().unwrap_or(0)
    }

    /// The chunks it fills, as the pool holds them.
    pub fn growing(&self) -> &Arc<Growing> {
        &self.growing
    }

    /// Decode up to so many more frames into its chunks, and say whether it's whole.
    pub fn step(&mut self, frames: usize) -> Result<bool, SampleError> {
        self.scratch.clear();
        let done = self.decoder.next(&mut self.scratch, frames)?;
        let written = self.growing.extend(&self.scratch);
        self.extra.extend_from_slice(&self.scratch[written..]);
        Ok(done)
    }

    /// Decode it to its end, here and now.
    pub fn finish(&mut self) -> Result<(), SampleError> {
        while !self.step(1 << 16)? {}
        Ok(())
    }

    /// Its whole sound, once it's decoded, to take the chunks' place.
    pub fn whole(&self) -> SampleData {
        let mut frames = self.growing.to_frames();
        frames.extend_from_slice(&self.extra);
        SampleData { frames }
    }
}

/// Open a file into the pool under `path`, decoding its first `start` frames at the program's
/// rate now: whole, if that's all of it, or as chunks a [`Pending`] fills with the rest. A file
/// whose header doesn't say its length is decoded whole. A path already held gives its ID alone.
pub fn open_lazily(
    pool: &mut SamplePool,
    path: &str,
    file: &Path,
    rate: u32,
    start: u64,
) -> Result<(SampleId, Option<Pending>), SampleError> {
    if let Some(id) = pool.id_of(path) {
        return Ok((id, None));
    }
    let mut decoder = Decoder::open(file, rate)?;
    let rates = decoder.rates();
    let Some(length) = decoder.length().filter(|length| *length > start) else {
        let mut frames = Vec::new();
        while !decoder.next(&mut frames, 1 << 16)? {}
        return Ok((
            pool.insert_converted(path, SampleData { frames }, rates),
            None,
        ));
    };
    let growing = Arc::new(Growing::decoding(length));
    let id = pool.insert_decoding(path, Arc::clone(&growing), rates);
    let mut pending = Pending {
        id,
        path: path.to_owned(),
        decoder,
        growing,
        extra: Vec::new(),
        scratch: Vec::new(),
    };
    pending.step(start as usize)?;
    Ok((id, Some(pending)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sound that differs on each side and from frame to frame.
    fn sound(frames: usize) -> Vec<f32> {
        (0..frames)
            .flat_map(|at| {
                let t = at as f32;
                [(t * 0.031).sin() * 0.7, (t * 0.017).cos() * 0.5]
            })
            .collect()
    }

    fn wav(path: &Path, rate: u32, samples: &[f32]) {
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: rate,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        };
        let mut writer = hound::WavWriter::create(path, spec).unwrap();
        for s in samples {
            writer.write_sample(*s).unwrap();
        }
        writer.finalize().unwrap();
    }

    /// `rubato`'s own conversion of a whole sound, as the loader did it before (#287).
    fn whole(input: &[f32], from: u32, to: u32) -> Vec<[f32; 2]> {
        let frames = input.len() / 2;
        let mut resampler =
            Fft::<f32>::new(from as usize, to as usize, CHUNK, 2, FixedSync::Input).unwrap();
        let needed = resampler.process_all_needed_output_len(frames);
        let mut output = vec![0.0; needed * 2];
        let source = InterleavedSlice::new(input, 2, frames).unwrap();
        let mut target = InterleavedSlice::new_mut(&mut output, 2, needed).unwrap();
        let (_, written) = resampler
            .process_all_into_buffer(&source, &mut target, frames, None)
            .unwrap();
        output.truncate(written * 2);
        output.as_chunks::<2>().0.to_vec()
    }

    #[test]
    fn read_a_piece_at_a_time_it_converts_to_the_same_frames_as_all_at_once() {
        let folder = std::env::temp_dir().join(format!("vt-decoding-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("sound.wav");
        for (from, to) in [(44_100, 48_000), (48_000, 44_100), (96_000, 48_000)] {
            for frames in [0, 1, 700, CHUNK, CHUNK + 1, 3 * CHUNK - 5, 9_001] {
                let input = sound(frames);
                wav(&path, from, &input);
                let expected = whole(&input, from, to);
                for piece in [1, 333, 4096] {
                    let mut decoder = Decoder::open(&path, to).unwrap();
                    assert_eq!(decoder.length(), Some(expected.len() as u64));
                    let mut out = Vec::new();
                    while !decoder.next(&mut out, piece).unwrap() {}
                    assert_eq!(out, expected, "{from} to {to}, {frames} frames by {piece}");
                    assert_eq!(decoder.info().frames, frames);
                }
            }
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn at_the_programs_rate_it_gives_the_files_frames() {
        let folder = std::env::temp_dir().join(format!("vt-decoding-same-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("sound.wav");
        let input = sound(5_000);
        wav(&path, 48_000, &input);
        let mut decoder = Decoder::open(&path, 48_000).unwrap();
        assert_eq!(decoder.length(), Some(5_000));
        let mut out = Vec::new();
        assert!(!decoder.next(&mut out, 4_000).unwrap());
        assert_eq!(out.len(), 4_000);
        assert!(decoder.next(&mut out, 4_000).unwrap());
        assert_eq!(out, input.as_chunks::<2>().0);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
