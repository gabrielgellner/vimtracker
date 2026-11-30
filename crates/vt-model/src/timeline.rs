//! An entry's timeline: what it plays, as a list of segments over files that are never written,
//! which cutting, copying and pasting on the sample page edit (decision 489). Almost every entry
//! is one segment over one whole file, and plays that file as the pool holds it. Any other is
//! composed, a copy of each segment's frames one after another, with a short crossfade at each
//! join, made on the edit thread as the song's version is published, and held in the pool as
//! a sound of its own under a name made from the timeline, with an analysis of its own, so the
//! engine and the sample page see one sound and never a timeline.
//!
//! A timeline's frames are counted at the rate of the file its first segment plays, as an entry's
//! points are, and each segment's start and length are in its own file's frames.

use std::collections::HashSet;
use std::ops::Range;
use std::sync::Arc;

use crate::analysis::Analysis;
use crate::bank::{Bank, ContentHash, Segment, Source, Timeline};
use crate::sample::{Decoded, SampleData};
use crate::samples::{Rates, SamplePool};

/// How many frames, at the program's rate, the crossfade at each join lasts: half of them before
/// the join and half after, reading on past each side's end into its file where there's more, so
/// the timeline keeps its length and a join in the middle of a sound is the sound. 64 is the
/// engine's shortest fade, [`DECLICK_FRAMES`](crate::constants::DECLICK_FRAMES), 1.3 ms at 48 kHz.
pub const JOIN_FRAMES: usize = crate::constants::DECLICK_FRAMES as usize;

/// What starts the name a composed timeline is held under in the pool, which no file's path does.
pub const COMPOSED_PREFIX: &str = "timeline:";

/// A file's own rate and its length in its own frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileSize {
    pub rate: u32,
    pub frames: u64,
}

/// One segment and how many of the timeline's frames it lasts.
type Piece = (Segment, u64);

/// A length in frames at one rate as frames at another, to the nearest.
fn at_rate(frames: u64, from: u32, to: u32) -> u64 {
    if from == to || from == 0 {
        return frames;
    }
    ((u128::from(frames) * u128::from(to) + u128::from(from) / 2) / u128::from(from)) as u64
}

impl Timeline {
    /// One whole file.
    pub fn of(source: Source) -> Self {
        Self {
            segments: vec![Segment::whole(source)],
        }
    }

    /// Whether it's one whole file, forward and as it is, which plays as the pool holds the file.
    pub fn is_plain(&self) -> bool {
        matches!(self.segments.as_slice(), [only] if only.is_whole())
    }

    /// What it's known by as one sound: 128 bits of XXH3 over its segments.
    pub fn hash(&self) -> ContentHash {
        let text = ron::to_string(&self.segments).unwrap_or_default();
        ContentHash::of(format!("{COMPOSED_PREFIX}{text}").as_bytes())
    }

    /// What it plays as one sound: its file, if it's plain, or else its composition, by the name
    /// the pool holds it under.
    pub fn played(&self) -> Option<Source> {
        if self.is_plain() {
            return self.segments.first().map(|only| only.source.clone());
        }
        self.segments.first()?;
        let hash = self.hash();
        Some(Source {
            path: format!("{COMPOSED_PREFIX}{hash}"),
            hash,
        })
    }

    /// The rate its frames are counted at: its first file's.
    pub fn rate(&self, size: &impl Fn(&Source) -> Option<FileSize>) -> Option<u32> {
        Some(size(&self.segments.first()?.source)?.rate)
    }

    /// Each segment with its length worked out, and how many of the timeline's frames it lasts,
    /// at its first file's rate, which it gives too. None if a file's size isn't known.
    fn pieces(&self, size: &impl Fn(&Source) -> Option<FileSize>) -> Option<(u32, Vec<Piece>)> {
        let rate = self.rate(size)?;
        let pieces = self
            .segments
            .iter()
            .map(|segment| {
                let file = size(&segment.source)?;
                let most = file.frames.saturating_sub(segment.start);
                let len = segment.len.unwrap_or(most).min(most);
                let piece = Segment {
                    len: Some(len),
                    ..segment.clone()
                };
                Some((piece, at_rate(len, file.rate, rate)))
            })
            .collect::<Option<Vec<_>>>()?;
        Some((rate, pieces))
    }

    /// How many frames it lasts, at its first file's rate.
    pub fn length(&self, size: &impl Fn(&Source) -> Option<FileSize>) -> Option<u64> {
        let (_, pieces) = self.pieces(size)?;
        Some(pieces.iter().map(|(_, frames)| frames).sum())
    }

    /// The segments that play a stretch of its frames, cut at its ends, as a copy holds them.
    pub fn copy(
        &self,
        range: Range<u64>,
        size: &impl Fn(&Source) -> Option<FileSize>,
    ) -> Option<Vec<Segment>> {
        let (rate, mut pieces) = self.pieces(size)?;
        let within = split_range(&mut pieces, range, rate, size);
        Some(
            pieces[within]
                .iter()
                .map(|(segment, _)| segment.clone())
                .collect(),
        )
    }

    /// Take a stretch of its frames out, closing the gap, and give the segments that played it.
    pub fn cut(
        &mut self,
        range: Range<u64>,
        size: &impl Fn(&Source) -> Option<FileSize>,
    ) -> Option<Vec<Segment>> {
        let (rate, mut pieces) = self.pieces(size)?;
        let within = split_range(&mut pieces, range, rate, size);
        let cut = pieces.drain(within).map(|(segment, _)| segment).collect();
        self.set(pieces, size);
        Some(cut)
    }

    /// Put segments in at a frame, moving what's after it later, and give how many frames they
    /// last at its rate as it was. A segment of a file whose size isn't known is left out.
    pub fn insert(
        &mut self,
        at: u64,
        segments: &[Segment],
        size: &impl Fn(&Source) -> Option<FileSize>,
    ) -> Option<u64> {
        if self.segments.is_empty() {
            self.segments = segments.to_vec();
            return self.length(size);
        }
        let (rate, mut pieces) = self.pieces(size)?;
        let total: u64 = pieces.iter().map(|(_, frames)| frames).sum();
        let index = split(&mut pieces, at.min(total), rate, size);
        let added = Timeline {
            segments: segments.to_vec(),
        };
        let mut new: Vec<Piece> = Vec::new();
        for segment in &added.segments {
            let Some(file) = size(&segment.source) else {
                continue;
            };
            let most = file.frames.saturating_sub(segment.start);
            let len = segment.len.unwrap_or(most).min(most);
            new.push((
                Segment {
                    len: Some(len),
                    ..segment.clone()
                },
                at_rate(len, file.rate, rate),
            ));
        }
        let frames = new.iter().map(|(_, frames)| frames).sum();
        pieces.splice(index..index, new);
        self.set(pieces, size);
        Some(frames)
    }

    /// Turn a stretch of its frames round: its segments in the other order, each playing the other
    /// way.
    pub fn reverse(
        &mut self,
        range: Range<u64>,
        size: &impl Fn(&Source) -> Option<FileSize>,
    ) -> Option<()> {
        let (rate, mut pieces) = self.pieces(size)?;
        let within = split_range(&mut pieces, range, rate, size);
        pieces[within.clone()].reverse();
        for (segment, _) in &mut pieces[within] {
            segment.reverse = !segment.reverse;
        }
        self.set(pieces, size);
        Some(())
    }

    /// Take these pieces as its segments, each joined to the one before where it carries on
    /// from it in the same file, and as a whole file again if that's all that's left.
    fn set(&mut self, pieces: Vec<Piece>, size: &impl Fn(&Source) -> Option<FileSize>) {
        let mut segments: Vec<Segment> = Vec::with_capacity(pieces.len());
        for (segment, frames) in pieces {
            if frames == 0 {
                continue;
            }
            if let Some(last) = segments.last_mut()
                && let Some(joined) = carried_on(last, &segment)
            {
                *last = joined;
                continue;
            }
            segments.push(segment);
        }
        if let [only] = segments.as_mut_slice()
            && only.start == 0
            && !only.reverse
            && only.gain_db == 0.0
            && size(&only.source).is_some_and(|file| only.len == Some(file.frames))
        {
            only.len = None;
        }
        self.segments = segments;
    }
}

/// The two as one segment, if the second carries on from the first in the same file, the same
/// way and at the same gain.
fn carried_on(first: &Segment, next: &Segment) -> Option<Segment> {
    let same = first.source == next.source
        && first.reverse == next.reverse
        && first.gain_db.to_bits() == next.gain_db.to_bits();
    let (first_len, next_len) = (first.len?, next.len?);
    if !same {
        return None;
    }
    if !first.reverse && first.start + first_len == next.start {
        return Some(Segment {
            len: Some(first_len + next_len),
            ..first.clone()
        });
    }
    if first.reverse && next.start + next_len == first.start {
        return Some(Segment {
            start: next.start,
            len: Some(first_len + next_len),
            ..first.clone()
        });
    }
    None
}

/// Cut the pieces where a frame of the timeline is, unless a piece starts there already, and give
/// the index of the piece starting there, or the number of pieces at the end.
fn split(
    pieces: &mut Vec<Piece>,
    at: u64,
    rate: u32,
    size: &impl Fn(&Source) -> Option<FileSize>,
) -> usize {
    let mut from = 0;
    for index in 0..pieces.len() {
        let frames = pieces[index].1;
        if at == from {
            return index;
        }
        if at < from + frames {
            let (segment, _) = pieces[index].clone();
            let len = segment.len.unwrap_or(0);
            let file_rate = size(&segment.source).map_or(rate, |file| file.rate);
            let into = at - from;
            // The file's frames for the timeline's, inside the segment, so neither part is empty.
            let file_into = at_rate(into, rate, file_rate).clamp(1, len.saturating_sub(1).max(1));
            let (first, second) = if segment.reverse {
                (
                    Segment {
                        start: segment.start + len - file_into,
                        len: Some(file_into),
                        ..segment.clone()
                    },
                    Segment {
                        len: Some(len - file_into),
                        ..segment
                    },
                )
            } else {
                (
                    Segment {
                        len: Some(file_into),
                        ..segment.clone()
                    },
                    Segment {
                        start: segment.start + file_into,
                        len: Some(len - file_into),
                        ..segment
                    },
                )
            };
            pieces[index] = (first, into);
            pieces.insert(index + 1, (second, frames - into));
            return index + 1;
        }
        from += frames;
    }
    pieces.len()
}

/// Cut the pieces at both ends of a stretch of the timeline, and give the indices of those
/// inside it.
fn split_range(
    pieces: &mut Vec<Piece>,
    range: Range<u64>,
    rate: u32,
    size: &impl Fn(&Source) -> Option<FileSize>,
) -> Range<usize> {
    let total: u64 = pieces.iter().map(|(_, frames)| frames).sum();
    let end = range.end.min(total);
    let start = range.start.min(end);
    let first = split(pieces, start, rate, size);
    let last = split(pieces, end, rate, size);
    first..last
}

/// A segment's frames as the pool holds its file, at the program's rate, and how to read them in
/// the order it plays, at its gain.
struct Laid {
    data: Arc<SampleData>,
    /// Its first frame in the pool's, and how many it plays.
    start: usize,
    len: usize,
    reverse: bool,
    gain: f32,
}

impl Laid {
    /// The frame this far into it in the order it plays, at its gain: on past either end it reads
    /// on into its file, and past the file's ends it's silence.
    fn at(&self, offset: i64) -> [f32; 2] {
        let index = if self.reverse {
            self.start as i64 + self.len as i64 - 1 - offset
        } else {
            self.start as i64 + offset
        };
        usize::try_from(index)
            .ok()
            .and_then(|index| self.data.frames.get(index))
            .map_or([0.0; 2], |[left, right]| {
                [left * self.gain, right * self.gain]
            })
    }
}

/// The frames a timeline plays, at the program's rate: each segment's copied one after another,
/// and at each join a raised-cosine crossfade over [`JOIN_FRAMES`], from the first side read on
/// past its end to the second read on from before its start, so it's no longer than its parts.
/// Each side gives at most half its length to a join, so two joins never meet. None if one of its
/// files isn't in the pool whole.
pub fn compose(
    timeline: &Timeline,
    sound: impl Fn(&Source) -> Option<(Arc<SampleData>, Rates)>,
) -> Option<SampleData> {
    let laid = timeline
        .segments
        .iter()
        .map(|segment| {
            let (data, rates) = sound(&segment.source)?;
            let frames = data.frames.len() as u64;
            let start = rates.loaded_frame(segment.start).min(frames);
            let end = segment
                .len
                .map_or(frames, |len| rates.loaded_frame(segment.start + len))
                .clamp(start, frames);
            Some(Laid {
                data,
                start: start as usize,
                len: (end - start) as usize,
                reverse: segment.reverse,
                gain: 10_f32.powf(segment.gain_db / 20.0),
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let total: usize = laid.iter().map(|laid| laid.len).sum();
    let mut frames = Vec::with_capacity(total);
    for piece in &laid {
        let span = &piece.data.frames[piece.start..piece.start + piece.len];
        match (piece.reverse, piece.gain.to_bits() == 1_f32.to_bits()) {
            (false, true) => frames.extend_from_slice(span),
            _ => frames.extend((0..piece.len as i64).map(|offset| piece.at(offset))),
        }
    }
    let mut join = 0;
    for pair in laid.windows(2) {
        let [before, after] = pair else { continue };
        join += before.len;
        let half = (JOIN_FRAMES / 2).min(before.len / 2).min(after.len / 2);
        for step in 0..2 * half {
            let at = join - half + step;
            // From 0 to 1 over the crossfade, never quite at either end.
            let rise =
                0.5 - 0.5 * (std::f32::consts::PI * (step as f32 + 0.5) / (2 * half) as f32).cos();
            let out = before.at((at + before.len - join) as i64);
            let into = after.at(at as i64 - join as i64);
            frames[at] = [
                out[0] * (1.0 - rise) + into[0] * rise,
                out[1] * (1.0 - rise) + into[1] * rise,
            ];
        }
    }
    Some(SampleData { frames })
}

/// A file's rate and length as the pool holds it: from its analysis if it's in, or else from its
/// frames, at its own rate. A recording, made at the program's rate, is at `rate`.
pub fn file_size(pool: &SamplePool, source: &Source, rate: u32) -> Option<FileSize> {
    let id = pool.id_of(&source.path)?;
    let rates = pool.rates(id);
    let file_rate = if rates == Rates::SAME {
        rate
    } else {
        rates.file
    };
    if let Some(analysis) = pool
        .analysis(source.hash)
        .filter(|_| source.hash.is_known())
    {
        return Some(FileSize {
            rate: analysis.rate,
            frames: analysis.frames(),
        });
    }
    let loaded = pool.get(id)?.frames.len() as u64;
    Some(FileSize {
        rate: file_rate,
        frames: rates.file_frame(loaded),
    })
}

/// A composed timeline's analysis, as a file's is worked out, of its frames at its first file's
/// rate: mono if every frame is the same in both channels.
fn analyse_composed(hash: ContentHash, data: &SampleData, file_rate: u32, rate: u32) -> Analysis {
    let mono = data
        .frames
        .iter()
        .all(|[left, right]| left.to_bits() == right.to_bits());
    let stereo: Vec<f32> = data.frames.iter().flatten().copied().collect();
    let at_file = if file_rate == rate {
        stereo
    } else {
        crate::sample::resample(&stereo, rate, file_rate).unwrap_or(stereo)
    };
    let samples = if mono {
        at_file
            .as_chunks::<2>()
            .0
            .iter()
            .map(|[left, _]| *left)
            .collect()
    } else {
        at_file
    };
    let decoded = Decoded {
        samples,
        channels: if mono { 1 } else { 2 },
        rate: file_rate,
    };
    Analysis::of(hash, &decoded)
}

/// Compose each of the bank's timelines that isn't one whole file and isn't in the pool yet, from
/// files that are, and give the pool with them added, each under its own name, with its analysis
/// and its first file's rate, or none if nothing was added. `rate` is the program's.
pub fn compose_bank(bank: &Bank, pool: &SamplePool, rate: u32) -> Option<SamplePool> {
    let mut added: Option<SamplePool> = None;
    let mut made: HashSet<String> = HashSet::new();
    for (_, entry) in bank.iter() {
        let timeline = &entry.edit.timeline;
        if timeline.is_plain() {
            continue;
        }
        let Some(played) = timeline.played() else {
            continue;
        };
        if pool.id_of(&played.path).is_some() || made.contains(&played.path) {
            continue;
        }
        let sound = |source: &Source| {
            let id = pool.id_of(&source.path)?;
            Some((Arc::clone(pool.shared(id)?), pool.rates(id)))
        };
        let Some(data) = compose(timeline, sound) else {
            continue;
        };
        let Some(first) = timeline.segments.first() else {
            continue;
        };
        let Some(file_rate) = file_size(pool, &first.source, rate).map(|file| file.rate) else {
            continue;
        };
        let analysis = analyse_composed(played.hash, &data, file_rate, rate);
        let rates = Rates {
            file: file_rate,
            loaded: rate,
        };
        let into = added.get_or_insert_with(|| pool.clone());
        into.insert_converted(&played.path, data, rates);
        into.insert_analysis(Arc::new(analysis));
        made.insert(played.path);
    }
    added
}

#[cfg(test)]
mod tests;
