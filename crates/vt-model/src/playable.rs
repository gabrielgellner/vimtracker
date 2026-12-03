//! What the audio thread plays for one of the bank's entries: its sound at the program's rate and
//! the spans it can play, one for each slice in `SLI`'s order, each with its points, loop, gain,
//! pan, tune, reverse and fades worked out, a slice's own settings in place of the entry's. Its
//! gain takes in what normalising it needs, once its file's analysis is in.
//!
//! It's built from an entry's [`SampleEdit`](crate::bank::SampleEdit) on the edit thread, so the
//! engine never reads an edit: a new field there changes how a span is worked out here, and the
//! engine plays the span as it always has. A slice's settings so cost the voice nothing, and its
//! marks are each letter's slice number, so an `SLI 'a` is looked up rather than searched for.
//!
//! An entry with a recipe plays its render once it's in the pool. While it's on its way, it plays
//! its previous render, or its dry sound if it has none, and says it's pending.

use std::sync::Arc;

use crate::analysis::Analysis;
use crate::bank::{
    BankEntry, Fill, LiveQuality, MARK_COUNT, MARK_LETTERS, PlayParams, SliceParams, Warp,
    mark_index,
};
use crate::onsets::{ATTACK_RISE_DB, HELD_DB, rise_db, sounding_db};
use crate::recipe::RenderKey;
use crate::samples::{SampleId, SamplePool, Sound};
use crate::warp::{SNAP_REACH, STEP_TICKS, StretchPlay, WarpMap};

/// One entry, ready to play.
#[derive(Debug, Clone, PartialEq)]
pub struct Playable {
    /// Its place in the pool, which a voice keeps reading until its note ends.
    pub sample: SampleId,
    /// Its sound at the program's rate, loaded whole or still being recorded.
    pub sound: Sound,
    /// What it can play, by slice number: the whole entry alone, if it has no slices.
    pub spans: Box<[Span]>,
    /// The whole entry from its start to its end, as it plays with no slice's own settings, which
    /// the sample page plays from its cursor.
    pub whole: Span,
    /// Where the whole entry starts and ends, which a slice played on through, `Thru`, plays to.
    pub start: u64,
    pub end: u64,
    /// The number of the slice each letter names, `a` first, or none for a letter naming none.
    pub marks: [Option<u8>; MARK_COUNT],
    /// Where its sounds start, between its start and its end, for `Play`'s `Tempo` to start each
    /// at its own time when its warp is `Beats`: its slices' starts, or the sounds its `Sens`
    /// finds once its analysis is in if it has no slices. Empty for any other warp.
    pub beats: Box<[u64]>,
    /// The render it plays, if it plays one rather than its dry sound.
    pub render: Option<RenderKey>,
    /// Whether its recipe's render isn't in yet, so it plays its previous render or its dry sound.
    pub pending: bool,
    /// How many times as long as its dry sound what it plays is, as a recipe's stretch made it:
    /// its points are scaled by it, through its render's rates, and so is the tempo it says it
    /// was made at.
    pub scale: f64,
    /// How percussive its sound is, from its file's analysis, for the live stretcher to choose its
    /// grains by, when its warp is `Stretch`, it plays its file rather than a render and the
    /// analysis is in. Without it the stretcher's grains are of a middling length.
    pub perc: Option<PercMap>,
    /// Its time map under `Play`'s `Tempo`, through its warp markers, if it has any and says how
    /// many steps it lasts: the sound between two markers is played over the steps between them,
    /// so each lands on its step (#290).
    pub warp: Option<WarpMap>,
}

/// A file's percussiveness, as the live stretcher reads it in the pool's frames.
#[derive(Debug, Clone)]
pub struct PercMap {
    /// The analysis holding it, shared, so building a [`Playable`] copies none of it.
    pub analysis: Arc<crate::analysis::Analysis>,
    /// How many of the file's frames each of the pool's is.
    pub to_file: f64,
}

/// Two are the same if they share the analysis, which is never changed once made, so comparing
/// [`Playable`]s never reads through it.
impl PartialEq for PercMap {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.analysis, &other.analysis)
            && self.to_file.to_bits() == other.to_file.to_bits()
    }
}

impl PercMap {
    /// Its values, read forward or backward through the file.
    pub fn values(&self, reversed: bool) -> &[u8] {
        self.analysis.perc.way(reversed)
    }

    /// Whether its file has one channel, which the pool holds as two the same, so a stretcher
    /// can work on one.
    pub fn is_mono(&self) -> bool {
        self.analysis.channels() == 1
    }
}

/// A stretch of a sample and how it plays, in the pool's frames, at the program's rate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Span {
    /// The whole sample's length, so a place counted back from its end is a frame.
    pub frames: u64,
    /// Its first frame, and one past its last, as the file has them, whichever way it plays.
    pub start: u64,
    pub end: u64,
    /// Its loop, if it has one of its own, which a note loops round when its `Play` says to.
    pub loop_: Option<LoopSpan>,
    /// Whether it plays from its end back to its start.
    pub reverse: bool,
    /// How many frames it fades in from its start and out to its end.
    pub fade_in: u32,
    pub fade_out: u32,
    /// What its gain multiplies the sound by, and how much faster than its note it plays.
    pub gain: f32,
    pub speed: f64,
    /// What its pan multiplies the left and the right by: 1 for both in the middle.
    pub pan: [f32; 2],
    /// How many of its frames each of the song's steps plays, for `Play`'s `Tempo`, so the entry
    /// lasts as many steps as it says from its start to its end: none if it doesn't say.
    pub step_frames: Option<f64>,
    /// The tempo it was made at, in thousandths of a BPM, for `Tempo` to play it at the song's
    /// against, when it says that rather than how many steps it lasts, as an Octatrack file does.
    pub own_millibpm: Option<u32>,
    /// Whether `Tempo` starts each of its sounds at its own time, rather than changing its speed.
    pub beats: bool,
    /// Whether its pitch and its speed are apart, its warp `Stretch`, so a voice stretches it live:
    /// its note moves its pitch and keeps its length, and `Tempo` its speed and keeps its pitch.
    pub stretch: bool,
    /// Whether it's stretched spectrally, its warp `Spectral`, rather than in the time domain: its
    /// pitch and speed are apart as with `stretch`, which is set too.
    pub spectral: bool,
    /// How carefully it's stretched spectrally, by its stretcher's windows.
    pub quality: LiveQuality,
    /// The semitones of its tune, the slice's or the entry's, which its speed takes in with the
    /// cents, so a warp marker's own tune can take their place (#1200).
    pub tune: i8,
    /// What `Beats` plays where one of its sounds ends before the next is due.
    pub fill: Fill,
}

/// A loop in a span: its first frame, one past its last, and how many frames its crossfade lasts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoopSpan {
    pub start: u64,
    pub end: u64,
    pub crossfade: u32,
}

impl Span {
    /// All of a sample of this many frames, forward and as it is.
    pub fn whole(frames: u64) -> Self {
        Self {
            frames,
            start: 0,
            end: frames,
            loop_: None,
            reverse: false,
            fade_in: 0,
            fade_out: 0,
            gain: 1.0,
            speed: 1.0,
            pan: [1.0, 1.0],
            step_frames: None,
            own_millibpm: None,
            beats: false,
            stretch: false,
            spectral: false,
            quality: LiveQuality::Normal,
            tune: 0,
            fill: Fill::Gap,
        }
    }

    /// It played by a stretch's own warp and tune, where a warp marker has them (#1200): the warp
    /// in place of its own, and the tune in place of its semitones, its cents kept.
    pub fn played(self, own: StretchPlay) -> Self {
        let mut span = self;
        if let Some(warp) = own.warp {
            span.beats = warp == Warp::Beats;
            span.spectral = warp == Warp::Spectral;
            span.stretch = warp == Warp::Stretch || span.spectral;
        }
        if let Some(tune) = own.tune {
            span.speed *= 2_f64.powf(f64::from(i16::from(tune) - i16::from(span.tune)) / 12.0);
            span.tune = tune;
        }
        span
    }

    /// Whether `Play`'s `Tempo` can keep it to the tempo: it says how long it is, or its tempo.
    pub fn keeps_tempo(&self) -> bool {
        self.step_frames.is_some() || self.own_millibpm.is_some()
    }

    /// How many of its frames each of the song's steps plays under `Tempo`, at the program's
    /// rate: from how many steps it lasts, or else a step at its own tempo.
    pub fn step_frames_at(&self, rate: u32) -> Option<f64> {
        self.step_frames.or_else(|| {
            let millibpm = f64::from(self.own_millibpm?.max(1));
            // A step is a sixteenth, a quarter of a beat.
            Some(f64::from(rate) * 60.0 * 1000.0 / millibpm / 4.0)
        })
    }
}

impl Playable {
    /// Work out how an entry plays, if its file is in the pool. Points in the file's own frames
    /// become the pool's, and any past the end are brought back to it. A recording still being
    /// written is as long as it can grow, and a voice playing it stops at the last frame written.
    pub fn of(entry: &BankEntry, samples: &SamplePool) -> Option<Self> {
        Self::rendered(entry, samples, None, None)
    }

    /// The same for an entry whose recipe renders under `key`: its render if it's in the pool,
    /// and if not, the render it played before, `previous`, if that's still there, or else its
    /// dry sound, saying it's pending. Freeze and shift keep every point where it was, so they're
    /// found in a render as in the file, and a freeze's tail plays on past the file's end. A
    /// stretch scales them all, through the render's rates, so they land on the same sounds.
    pub fn rendered(
        entry: &BankEntry,
        samples: &SamplePool,
        key: Option<RenderKey>,
        previous: Option<RenderKey>,
    ) -> Option<Self> {
        let source = entry.played()?;
        let found = |key: Option<RenderKey>| {
            let key = key?;
            samples.render(key).map(|id| (id, Some(key)))
        };
        let (sample, render) = match found(key).or_else(|| found(previous)) {
            Some(found) => found,
            None => (samples.id_of(&source.path)?, None),
        };
        let pending = key.is_some() && render != key;
        let sound = samples.sound(sample)?.clone();
        let rates = samples.rates(sample);
        // A file still decoding is as long as it will be, so its points land where they will.
        let length = sound.length();
        let at = |frame: u64| rates.loaded_frame(frame).min(length);
        let points = &entry.edit.points;
        let play = entry.edit.play;
        let start = at(points.start);
        let end = points.end.map_or(length, at).max(start);
        // The crossfade runs into the loop from just before it, so it can't start before the
        // sample does, or be more than half the loop.
        let loop_ = points
            .loop_
            .map(|found| {
                (
                    at(found.start),
                    at(found.end),
                    at(u64::from(found.crossfade)),
                )
            })
            .filter(|(start, end, _)| start < end)
            .map(|(start, end, crossfade)| LoopSpan {
                start,
                end,
                crossfade: crossfade.min(start).min((end - start) / 2) as u32,
            });
        let gain = play.normalize_gain(normalize_peak(entry, samples));
        let step_frames = entry
            .edit
            .hints
            .length_steps()
            .filter(|_| end > start)
            .map(|steps| (end - start) as f64 / f64::from(steps.max(1)));
        let scale = samples.scale(sample);
        // A stretched render is at another tempo than the one its file was made at.
        let own_millibpm = entry
            .edit
            .hints
            .millibpm
            .filter(|_| step_frames.is_none())
            .map(|own| {
                (f64::from(own) / scale)
                    .round()
                    .clamp(1.0, f64::from(u32::MAX)) as u32
            });
        let beats = play.warp == Warp::Beats;
        let spectral = play.warp == Warp::Spectral;
        let stretch = play.warp == Warp::Stretch || spectral;
        let span = |from: u64, to: u64, over: &SliceParams, sliced: bool| {
            let play: PlayParams = over.over(play);
            Span {
                frames: length,
                start: from,
                end: to,
                // A slice keeps the entry's loop only if the loop is inside it, and otherwise
                // loops all of itself that plays, as an entry with no loop does.
                loop_: loop_.filter(|found| !sliced || (from <= found.start && found.end <= to)),
                reverse: play.reverse,
                fade_in: at(u64::from(play.fade_in)) as u32,
                fade_out: at(u64::from(play.fade_out)) as u32,
                gain: play.gain() * gain,
                speed: play.speed(),
                pan: over.pan_gains(),
                step_frames,
                own_millibpm,
                beats,
                stretch,
                spectral,
                quality: play.quality,
                tune: play.tune,
                fill: play.fill,
            }
        };
        let spans: Box<[Span]> = if points.slices.is_empty() {
            Box::new([span(start, end, &SliceParams::default(), false)])
        } else {
            // The pool's frames bring the end back to the file's.
            (0..points.slices.len())
                .map(|number| {
                    let frames = points.slice_frames(number, u64::MAX);
                    let from = at(frames.start).clamp(start, end);
                    let to = at(frames.end).clamp(from, end);
                    span(from, to, &points.slices[number].over, true)
                })
                .collect()
        };
        let mut marks = [None; MARK_COUNT];
        for (letter, slot) in MARK_LETTERS.zip(marks.iter_mut()) {
            *slot = points.marked(letter).map(|number| number as u8);
        }
        let warp = entry.edit.hints.length_steps().and_then(|steps| {
            // In the file's frames, as far as it goes, and then the pool's.
            let pins = points.warp_pins(u64::MAX, steps);
            let last = pins.last().map_or(0, |(_, tick)| *tick);
            let mut pool: Vec<(f64, u64)> = Vec::with_capacity(pins.len());
            // How the stretch from each pin plays: the start's as the sound does, and a marker's
            // by its own warp and tune, where it has them.
            let mut plays: Vec<StretchPlay> = Vec::with_capacity(pins.len());
            for (file_frame, tick) in pins {
                let frame = at(file_frame).clamp(start, end) as f64;
                if pool.last().is_none_or(|(before, _)| frame > *before) {
                    pool.push((frame, tick));
                    plays.push(
                        points
                            .warp_at(file_frame)
                            .map_or_else(StretchPlay::default, |marker| points.warps[marker].own()),
                    );
                }
            }
            if let Some(last_pin) = pool.last_mut() {
                *last_pin = (end as f64, last);
            }
            WarpMap::new(&pool, start as f64, end as f64, last).map(|map| map.with_plays(&plays))
        });
        // A marker's own warp can ask for `Beats` where the sound's isn't.
        let beats = beats || warp.is_some() && points.warps_play(Warp::Beats);
        let beats: Box<[u64]> = match beats {
            false => Box::new([]),
            true => {
                let analysis = onset_analysis(entry, samples);
                let mut starts: Vec<u64> = match points.slices.is_empty() {
                    false => points.slices.iter().map(|slice| slice.start).collect(),
                    true => analysis
                        .map(|analysis| beat_onsets(entry, analysis))
                        .unwrap_or_default(),
                };
                // Each marker starts a sound too, so the sound it pins starts on its step, but
                // not one `g W` put on an onset `Beats` plays on through, held loud (#1216).
                if warp.is_some() {
                    let passed: Vec<u64> = analysis.map_or_else(Vec::new, |analysis| {
                        analysis
                            .onsets(entry.edit.hints.sens)
                            .into_iter()
                            .filter(|frame| starts.binary_search(frame).is_err())
                            .collect()
                    });
                    starts.extend(
                        points
                            .warps
                            .iter()
                            .map(|marker| marker.frame)
                            .filter(|frame| passed.binary_search(frame).is_err()),
                    );
                    starts.sort_unstable();
                }
                let mut beats: Vec<u64> = starts
                    .into_iter()
                    .map(at)
                    .filter(|frame| (start + 1..end).contains(frame))
                    .collect();
                beats.dedup();
                beats.into()
            }
        };
        Some(Self {
            sample,
            sound,
            spans,
            whole: span(start, end, &SliceParams::default(), false),
            start,
            end,
            marks,
            beats,
            render,
            pending,
            scale,
            perc: stretch_analysis(entry, samples)
                .filter(|_| render.is_none())
                .map(|analysis| PercMap {
                    analysis: Arc::clone(analysis),
                    to_file: f64::from(rates.file.max(1)) / f64::from(rates.loaded.max(1)),
                }),
            warp,
        })
    }

    /// Where a place in play order is among the sounds `Beats` starts in a span: the place the
    /// sound it's in starts, and the place the next one does, or the span's end. A reversed span
    /// plays each from its end back, so its sounds start where the forward ones end.
    pub fn beat_around(&self, span: &Span, place: f64) -> (f64, f64) {
        let frames = span.frames as f64;
        let (first, last) = if span.reverse {
            (frames - span.end as f64, frames - span.start as f64)
        } else {
            (span.start as f64, span.end as f64)
        };
        let mut from = first;
        let mut until = last;
        let cuts = self.beats.iter().map(|frame| match span.reverse {
            false => *frame as f64,
            true => frames - *frame as f64,
        });
        for cut in cuts.filter(|cut| (first..last).contains(cut)) {
            if cut <= place {
                from = from.max(cut);
            } else {
                until = until.min(cut);
            }
        }
        (from, until)
    }

    /// The number of the slice a letter names, if it names one.
    pub fn marked(&self, letter: char) -> Option<u8> {
        self.marks[mark_index(letter)?]
    }

    /// The span a note plays: its slice's, by number, clamped to the last, turned round if
    /// `turned`, as the track's `SREV` turns it (decision 412), or with `Thru`, on past the
    /// slice's end to the entry's, the way it then plays, so a reversed one carries on back to
    /// the entry's start. It's only looked up, as the callback asks for it.
    pub fn span(&self, slice: u8, thru: bool, turned: bool) -> Span {
        let mut span = self.spans[usize::from(slice).min(self.spans.len() - 1)];
        // Turned round, its fades go with the sound they shape, so it plays the mirror of itself.
        if turned {
            span.reverse = !span.reverse;
            std::mem::swap(&mut span.fade_in, &mut span.fade_out);
        }
        match (thru, span.reverse) {
            (false, _) => span,
            (true, false) => Span {
                end: self.end,
                loop_: None,
                ..span
            },
            (true, true) => Span {
                start: self.start,
                loop_: None,
                ..span
            },
        }
    }
}

/// The analysis an entry starts its sounds by under `Beats`, when it has no slices to start them,
/// if it's in. A [`Playable`] worked out before it came in is out of date once it has.
pub fn onset_analysis<'a>(
    entry: &BankEntry,
    samples: &'a SamplePool,
) -> Option<&'a Arc<crate::analysis::Analysis>> {
    if !entry.plays_by(Warp::Beats) || !entry.edit.points.slices.is_empty() {
        return None;
    }
    samples.analysis(entry.played()?.hash)
}

/// The onsets `Beats` starts a sound at, in the file's frames, where the entry has no slices: the
/// ones its `Sens` keeps, less any whose attack rises less than [`ATTACK_RISE_DB`] over what's
/// sounding where cutting there would leave a gap in a sound still held: one found inside a sound,
/// a change of its colour rather than a hit, which would cut the sound in two and, played slower
/// than its tempo, start its second half late after a gap, a double (#1207); or one where what's
/// sounding is held loud, a legato bass note going to the next, which would chop the line into
/// notes with gaps between them (#1216). The first lands off the grid, further than
/// [`SNAP_REACH`] from every step where the markers put it, as `g W` leaves it unmarked; the
/// second is [`held_through`] wherever it lands. An onset on the grid otherwise always cuts, a
/// ghost note under a ride as much as a hit, and every one off the grid does too while the entry
/// doesn't say its `Steps`, there being no grid to be off.
pub fn beat_onsets(entry: &BankEntry, analysis: &Analysis) -> Vec<u64> {
    let onsets = analysis.onsets(entry.edit.hints.sens);
    let rises = |frame: u64| rise_db(&analysis.pyramid, frame, analysis.rate) >= ATTACK_RISE_DB;
    let onsets = onsets
        .into_iter()
        .filter(|frame| !held_through(analysis, *frame));
    let Some(steps) = entry.edit.hints.length_steps() else {
        return onsets.collect();
    };
    let points = &entry.edit.points;
    let length = analysis.frames();
    onsets
        .filter(|frame| {
            let tick = points.tick_of(*frame as f64, length, steps);
            let off = (tick - (tick / STEP_TICKS as f64).round() * STEP_TICKS as f64).abs();
            off <= SNAP_REACH as f64 || rises(*frame)
        })
        .collect()
}

/// Whether `Beats` plays a sound on through an onset rather than cutting it there, and through a
/// marker `g W` put on it: what's sounding before it is held within [`HELD_DB`] of the file's
/// peak and nothing rises [`ATTACK_RISE_DB`] over it, so a cut would fade a loud sound out and,
/// played slower than its tempo, leave a gap before the next comes in no louder (#1216).
pub fn held_through(analysis: &Analysis, frame: u64) -> bool {
    let pyramid = &analysis.pyramid;
    rise_db(pyramid, frame, analysis.rate) < ATTACK_RISE_DB
        && sounding_db(pyramid, frame, analysis.rate, analysis.peak) >= HELD_DB
}

/// The analysis an entry's live stretch chooses its grains by, under the `Stretch` warp, or under
/// `Spectral`, which falls back on it, the entry's own or a marker's, or under `Beats` filling
/// with a stretched `Tail`, if it's in. A [`Playable`] worked out before it came in is
/// out of date once it has.
pub fn stretch_analysis<'a>(
    entry: &BankEntry,
    samples: &'a SamplePool,
) -> Option<&'a Arc<crate::analysis::Analysis>> {
    let fills = entry.plays_by(Warp::Beats) && entry.edit.play.fill == Fill::Tail;
    if !entry.plays_by(Warp::Stretch) && !entry.plays_by(Warp::Spectral) && !fills {
        return None;
    }
    samples.analysis(entry.played()?.hash)
}

/// The peak normalising an entry works from, if it asks to be normalised and its file's analysis
/// is in. A [`Playable`] worked out before its analysis came in is out of date once it has.
pub fn normalize_peak(entry: &BankEntry, samples: &SamplePool) -> Option<f32> {
    entry.edit.play.normalize?;
    let source = entry.played()?;
    samples.analysis(source.hash).map(|analysis| analysis.peak)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bank::{ContentHash, Loop, MOST_PAN};
    use crate::sample::SampleData;
    use crate::samples::Rates;

    fn pool(rates: Rates) -> SamplePool {
        let mut pool = SamplePool::default();
        let frames = vec![[0.0; 2]; 48_000];
        pool.insert_converted("file", SampleData { frames }, rates);
        pool
    }

    #[test]
    fn a_recording_still_growing_plays_as_far_as_it_can_grow() {
        let mut pool = SamplePool::default();
        let growing = Arc::new(crate::growing::Growing::with_chunks(64, 1000));
        pool.insert_growing("recording", Arc::clone(&growing));
        let mut entry = BankEntry::of_file("recording", ContentHash::UNKNOWN);
        entry.edit.points.start = 100;
        let playable = Playable::of(&entry, &pool).unwrap();
        let span = playable.span(0, false, false);
        assert_eq!((span.frames, span.start, span.end), (1024, 100, 1024));
        assert!(playable.sound.same(&Sound::Growing(growing)));
    }

    #[test]
    fn a_file_alone_plays_whole() {
        let entry = BankEntry::of_file("file", ContentHash::UNKNOWN);
        let playable = Playable::of(&entry, &pool(Rates::SAME)).unwrap();
        assert_eq!(playable.span(0, false, false), Span::whole(48_000));
        let elsewhere = BankEntry::of_file("missing", ContentHash::UNKNOWN);
        assert!(Playable::of(&elsewhere, &pool(Rates::SAME)).is_none());
    }

    #[test]
    fn points_at_the_files_rate_are_found_at_the_programs() {
        let mut entry = BankEntry::of_file("file", ContentHash::UNKNOWN);
        entry.edit.points.start = 4410;
        entry.edit.points.end = Some(22_050);
        entry.edit.points.loop_ = Some(Loop {
            start: 11_025,
            end: 22_050,
            crossfade: 441,
        });
        entry.edit.play = PlayParams {
            reverse: true,
            fade_in: 441,
            ..PlayParams::default()
        };
        let rates = Rates {
            file: 44_100,
            loaded: 48_000,
        };
        let span = Playable::of(&entry, &pool(rates))
            .unwrap()
            .span(0, false, false);
        assert_eq!((span.start, span.end), (4800, 24_000));
        assert_eq!(
            span.loop_,
            Some(LoopSpan {
                start: 12_000,
                end: 24_000,
                crossfade: 480,
            })
        );
        assert!(span.reverse);
        assert_eq!(span.fade_in, 480);
    }

    #[test]
    fn points_past_the_end_come_back_to_it_and_a_crossfade_fits_its_loop() {
        let mut entry = BankEntry::of_file("file", ContentHash::UNKNOWN);
        entry.edit.points.start = 60_000;
        entry.edit.points.loop_ = Some(Loop {
            start: 100,
            end: 1100,
            crossfade: 5000,
        });
        let span = Playable::of(&entry, &pool(Rates::SAME))
            .unwrap()
            .span(0, false, false);
        assert_eq!((span.start, span.end), (48_000, 48_000));
        assert_eq!(span.loop_.map(|found| found.crossfade), Some(100));
    }

    /// An entry from 0.1 s to 0.9 s of the second, in four slices.
    fn sliced() -> BankEntry {
        let mut entry = BankEntry::of_file("file", ContentHash::UNKNOWN);
        entry.edit.points.start = 4800;
        entry.edit.points.end = Some(43_200);
        let starts = entry.edit.points.even_starts(4, 48_000);
        assert_eq!(starts, [4800, 14_400, 24_000, 33_600]);
        assert_eq!(entry.edit.points.reslice(&starts), None, "none before");
        entry
    }

    #[test]
    fn each_slice_plays_from_its_start_to_the_next_and_past_the_last_is_the_last() {
        let playable = Playable::of(&sliced(), &pool(Rates::SAME)).unwrap();
        assert_eq!(playable.spans.len(), 4);
        let ends = |slice| {
            let span = playable.span(slice, false, false);
            (span.start, span.end)
        };
        assert_eq!(ends(0), (4800, 14_400));
        assert_eq!(
            ends(3),
            (33_600, 43_200),
            "the last ends at the entry's end"
        );
        assert_eq!(ends(9), ends(3), "one past the last plays the last");
        let thru = playable.span(1, true, false);
        assert_eq!((thru.start, thru.end), (14_400, 43_200));
        // Turned round, a slice keeps its frames and plays them back, and on through it carries
        // on back to the entry's start.
        let turned = playable.span(1, false, true);
        assert_eq!(
            (turned.start, turned.end, turned.reverse),
            (14_400, 24_000, true)
        );
        let back = playable.span(1, true, true);
        assert_eq!((back.start, back.end, back.reverse), (4800, 24_000, true));
    }

    #[test]
    fn a_slices_own_settings_are_in_its_span_and_the_rest_play_as_the_entry() {
        let mut entry = sliced();
        entry.edit.play = PlayParams {
            gain_db: -6.0,
            tune: 2,
            cents: 10,
            fade_in: 48,
            ..PlayParams::default()
        };
        entry.edit.points.slices[2].over = SliceParams {
            gain_db: Some(0.0),
            pan: Some(-MOST_PAN),
            tune: Some(-12),
            reverse: Some(true),
            fade_in: Some(0),
            fade_out: Some(480),
        };
        let playable = Playable::of(&entry, &pool(Rates::SAME)).unwrap();
        let own = playable.span(2, false, false);
        assert_eq!(own.gain, 1.0);
        assert_eq!(
            own.speed,
            PlayParams {
                tune: -12,
                cents: 10,
                ..PlayParams::default()
            }
            .speed()
        );
        assert!(own.reverse);
        assert_eq!((own.fade_in, own.fade_out), (0, 480));
        assert!((own.pan[0] - std::f32::consts::SQRT_2).abs() < 1e-6 && own.pan[1].abs() < 1e-6);
        let other = playable.span(1, false, false);
        assert!((other.gain - entry.edit.play.gain()).abs() < 1e-6);
        assert_eq!(other.speed, entry.edit.play.speed());
        assert!(!other.reverse);
        assert_eq!((other.fade_in, other.fade_out), (48, 0));
        assert_eq!(other.pan, [1.0, 1.0]);
        // Reversed, on through plays back to the entry's start.
        let thru = playable.span(2, true, false);
        assert_eq!((thru.start, thru.end), (4800, 33_600));
    }

    #[test]
    fn a_slice_keeps_the_entrys_loop_only_if_the_loop_is_inside_it() {
        let mut entry = sliced();
        entry.edit.points.loop_ = Some(Loop {
            start: 16_000,
            end: 20_000,
            crossfade: 0,
        });
        let playable = Playable::of(&entry, &pool(Rates::SAME)).unwrap();
        assert!(playable.span(1, false, false).loop_.is_some());
        assert!(playable.span(0, false, false).loop_.is_none());
        assert!(
            playable.span(1, true, false).loop_.is_none(),
            "on through never loops"
        );
    }

    #[test]
    fn a_length_in_steps_gives_each_span_the_frames_a_step_plays_at_the_programs_rate() {
        let mut entry = sliced();
        assert_eq!(
            Playable::of(&entry, &pool(Rates::SAME))
                .unwrap()
                .whole
                .step_frames,
            None
        );
        entry.edit.hints.set_length_steps(Some(16));
        let rates = Rates {
            file: 44_100,
            loaded: 48_000,
        };
        let playable = Playable::of(&entry, &pool(rates)).unwrap();
        // From 0.1 s to 0.9 s of the second, at the program's rate.
        let step = (43_200.0 * 48.0 / 44.1 - 4800.0 * 48.0 / 44.1) / 16.0;
        let close = |found: Option<f64>| found.is_some_and(|found| (found - step).abs() < 1.0);
        assert!(close(playable.whole.step_frames));
        assert!(
            close(playable.span(2, false, false).step_frames),
            "every slice keeps the entry's"
        );
    }

    #[test]
    fn beats_start_at_the_slices_and_a_reversed_span_starts_them_from_their_ends() {
        let mut entry = sliced();
        assert!(
            Playable::of(&entry, &pool(Rates::SAME))
                .unwrap()
                .beats
                .is_empty()
        );
        entry.edit.play.warp = Warp::Beats;
        let playable = Playable::of(&entry, &pool(Rates::SAME)).unwrap();
        assert_eq!(&*playable.beats, &[14_400, 24_000, 33_600]);
        let whole = playable.whole;
        assert!(whole.beats);
        assert_eq!(playable.beat_around(&whole, 20_000.0), (14_400.0, 24_000.0));
        assert_eq!(playable.beat_around(&whole, 5000.0), (4800.0, 14_400.0));
        assert_eq!(playable.beat_around(&whole, 40_000.0), (33_600.0, 43_200.0));
        // In play order, reversed: the last slice's end, 43 200, is place 4800.
        let reversed = Span {
            reverse: true,
            ..whole
        };
        assert_eq!(playable.beat_around(&reversed, 5000.0), (4800.0, 14_400.0));
        assert_eq!(
            playable.beat_around(&reversed, 20_000.0),
            (14_400.0, 24_000.0)
        );
        // Within a slice's span, only its own.
        let slice = playable.span(1, false, false);
        assert_eq!(playable.beat_around(&slice, 20_000.0), (14_400.0, 24_000.0));
    }

    #[test]
    fn beats_passes_over_an_onset_inside_a_sound_off_the_grid_and_keeps_every_other() {
        use crate::onsets::Onset;
        use crate::sample::Decoded;
        use crate::warp::WarpMarker;
        // 16 steps of 3000 frames: a hum, a hit at step 2 held at its level, 13 dB under the
        // louder hit half a step past step 7.
        let samples: Vec<f32> = (0..48_000)
            .map(|frame| {
                let level = match frame {
                    ..6000 => 0.05,
                    6000..22_500 => 0.2,
                    _ => 0.9,
                };
                if frame % 2 == 0 { level } else { -level }
            })
            .collect();
        let decoded = Decoded {
            samples,
            channels: 1,
            rate: 48_000,
        };
        let mut analysis = Analysis::of(ContentHash(9), &decoded);
        // The hit, a change of colour half a step into it, one on step 4 inside it, a ghost note
        // under a ride as it were, and the louder hit.
        analysis.onsets = [6000, 7500, 12_000, 22_500]
            .map(|frame| Onset {
                frame,
                strength: 1.0,
            })
            .to_vec();
        let mut entry = BankEntry::of_file("file", ContentHash(9));
        entry.edit.play.warp = Warp::Beats;
        assert_eq!(
            beat_onsets(&entry, &analysis),
            [6000, 7500, 12_000, 22_500],
            "with no steps there's no grid to be off"
        );
        entry.edit.hints.set_length_steps(Some(16));
        assert_eq!(beat_onsets(&entry, &analysis), [6000, 12_000, 22_500]);
        // Where markers put it on a step, it's on the grid.
        for (frame, step) in [(7500, 3), (12_000, 4)] {
            let marker = WarpMarker::new(frame, step * STEP_TICKS);
            assert!(entry.edit.points.put_warp(marker, 48_000, 16).is_some());
        }
        assert_eq!(beat_onsets(&entry, &analysis), [6000, 7500, 12_000, 22_500]);
    }

    #[test]
    fn beats_plays_on_through_an_onset_in_a_sound_held_loud_wherever_it_lands() {
        use crate::onsets::Onset;
        use crate::sample::Decoded;
        // 16 steps of 3000 frames: a bass note from step 2 held at 0.8 into the next on step 4,
        // no louder, then a hum 15 dB under the peak with a ghost note on step 8 that doesn't
        // rise out of it, and a hit out of the hum on step 12.
        let samples: Vec<f32> = (0..48_000)
            .map(|frame| {
                let level = match frame {
                    ..6000 => 0.0,
                    6000..18_000 => 0.8,
                    18_000..36_000 => 0.16,
                    _ => 0.9,
                };
                if frame % 2 == 0 { level } else { -level }
            })
            .collect();
        let decoded = Decoded {
            samples,
            channels: 1,
            rate: 48_000,
        };
        let mut analysis = Analysis::of(ContentHash(9), &decoded);
        analysis.onsets = [6000, 12_000, 24_000, 36_000]
            .map(|frame| Onset {
                frame,
                strength: 1.0,
            })
            .to_vec();
        assert!(!held_through(&analysis, 6000), "it rises out of silence");
        assert!(
            held_through(&analysis, 12_000),
            "the note before is held loud"
        );
        assert!(!held_through(&analysis, 24_000), "the hum is quiet");
        assert!(!held_through(&analysis, 36_000), "the hit rises");
        let mut entry = BankEntry::of_file("file", ContentHash(9));
        entry.edit.play.warp = Warp::Beats;
        let cuts = [6000, 24_000, 36_000];
        assert_eq!(beat_onsets(&entry, &analysis), cuts, "with no steps");
        entry.edit.hints.set_length_steps(Some(16));
        assert_eq!(beat_onsets(&entry, &analysis), cuts, "on the grid");
    }

    #[test]
    fn the_stretch_warp_stretches_every_span_by_its_files_percussiveness_once_its_in() {
        let hash = ContentHash(3);
        let rates = Rates {
            file: 44_100,
            loaded: 48_000,
        };
        let mut pool = pool(rates);
        let mut entry = sliced();
        let linked = Playable::of(&entry, &pool).unwrap();
        assert!(!linked.whole.stretch && linked.perc.is_none());
        entry.edit.play.warp = Warp::Stretch;
        let waiting = Playable::of(&entry, &pool).unwrap();
        assert!(waiting.whole.stretch && waiting.span(2, false, false).stretch);
        assert!(waiting.perc.is_none(), "not till the analysis is in");
        let decoded = crate::sample::Decoded {
            samples: vec![0.0; 2 * 44_100],
            channels: 2,
            rate: 44_100,
        };
        pool.insert_analysis(Arc::new(crate::analysis::Analysis::of(hash, &decoded)));
        let mut known = entry;
        known.edit.timeline.segments[0].source.hash = hash;
        let perc = Playable::of(&known, &pool).unwrap().perc.unwrap();
        assert!((perc.to_file - 44_100.0 / 48_000.0).abs() < 1e-12);
        assert_eq!(perc.values(false).len(), 44_100_usize.div_ceil(128));
    }
}
