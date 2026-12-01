//! The live time-stretcher a sampler's voice reads through when its pitch and speed are apart, the
//! `Stretch` warp (#285): two play heads reading the sample at the note's pitch, a newer one
//! started every grain near where the note is in time, and the older crossfading out under it.
//! Each grain's length is chosen from the sample's percussiveness so a transient falls inside one
//! grain rather than across a splice, and each splice is moved to where the two heads' short
//! moving averages match best, so the waveforms meet in phase.
//!
//! Ported to Rust from the Synthstrom Audible Deluge firmware's `TimeStretcher`
//! (`src/deluge/dsp/timestretch/time_stretcher.cpp`), its `hopEnd`'s grain search, phase match,
//! tuning tables and pre-margin loop crossfade, and the crossfade between heads in
//! `VoiceSample::render`, in floating point over a sample in memory rather than in fixed point over
//! clusters loaded on demand: no buffer, no clusters, no cache. Its places are the reader's, in
//! play order. The tables are the Deluge's, tuned by Synthstrom Audible at 44.1 kHz, and their
//! lengths in frames are scaled to the program's rate.
//!
//! Copyright © 2014-2023 Synthstrom Audible Limited
//!
//! This file is part of The Synthstrom Audible Deluge Firmware.
//!
//! The Synthstrom Audible Deluge Firmware is free software: you can redistribute it and/or modify
//! it under the terms of the GNU General Public License as published by the Free Software
//! Foundation, either version 3 of the License, or (at your option) any later version.
//!
//! This program is distributed in the hope that it will be useful, but WITHOUT ANY WARRANTY;
//! without even the implied warranty of MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See
//! the GNU General Public License for more details.
//!
//! You should have received a copy of the GNU General Public License along with this program. If
//! not, see <https://www.gnu.org/licenses/>.

use vt_model::constants::DECLICK_FRAMES;
use vt_model::perc::PERC_FRAMES;
use vt_model::playable::PercMap;
use vt_model::random::SplitMix64;
use vt_model::samples::Frames;

use super::{Region, at};

/// The rate the Deluge's tables are tuned at, whose lengths are in frames.
const TUNED_RATE: f64 = 44_100.0;

/// The first grain's length, in frames at [`TUNED_RATE`], before a little at random: short, so a
/// drum hit played faster can sound shorter (`kDefaultFirstHopLength`).
const FIRST_HOP: f64 = 200.0;

/// How close to a loop's end, in frames at [`TUNED_RATE`], a grain starts in the audio before the
/// loop's start rather than near the end, so it reaches the start as the loop goes round
/// (`kAntiClickCrossfadeLength`).
const ANTI_CLICK: f64 = 100.0;

/// The shortest crossfade into the audio before a loop's start, in frames at [`TUNED_RATE`].
const LEAST_LOOP_CROSSFADE: f64 = 10.0;

/// How many moving averages a splice is matched by (`kNumMovingAverages`: "3 sounds way better
/// than 2"), and how many frames at [`TUNED_RATE`] each averages at the sound's own pitch
/// (`kMovingAverageLength`: "anywhere between 30 and 40 seemed ideal").
const AVERAGES: usize = 3;
const AVERAGE_FRAMES: f64 = 35.0;

/// How many times the match's running difference changes sign, both ways together, before the
/// match is taken as found: "this needs to be 4. Any less, and we start getting lots of bad
/// alignments".
const ENOUGH_FLIPS: u32 = 4;

/// The lowest pitch the matching tracks, in hertz: the search goes up to half its period each
/// way.
const LOWEST_TRACKED: f64 = 45.0;

/// The Deluge's tuning tables, by how much faster than its pitch the sound moves in time
/// (`timeStretchRatio`): the coarse ones every octave from two down to two up, and the fine ones
/// every eighth of an octave from one down to one up. Each grain's shortest and longest length,
/// in frames at [`TUNED_RATE`] at the sound's own pitch; how much of a grain its crossfade is, in
/// 256ths, and how many fours of frames more; and how far the shortest moves at random, in
/// 128ths either way. Tuned by ear by Synthstrom Audible.
const MIN_HOP_COARSE: [f64; 5] = [2500.0, 3000.0, 3000.0, 600.0, 300.0];
const MIN_HOP_FINE: [f64; 17] = [
    3000.0, 3000.0, 3000.0, 3000.0, 3000.0, 3000.0, 3000.0, 3000.0, // -12, ...
    3000.0, 2500.0, 2000.0, 1500.0, 1000.0, 900.0, 800.0, 700.0, // +0, ...
    600.0, // +12
];
const MAX_HOP_COARSE: [f64; 5] = [5000.0, 6500.0, 11000.0, 4000.0, 2500.0];
const MAX_HOP_FINE: [f64; 17] = [
    6500.0, 7000.0, 8000.0, 9000.0, 9500.0, 9750.0, 10000.0, 11000.0, // -12, ...
    11000.0, 7500.0, 8000.0, 6500.0, 5000.0, 4750.0, 4500.0, 4250.0, // +0, ...
    4000.0, // +12
];
const CROSSFADE_PROPORTIONAL_COARSE: [f64; 5] = [200.0, 160.0, 0.0, 9.0, 9.0];
const CROSSFADE_PROPORTIONAL_FINE: [f64; 17] = [
    160.0, 140.0, 125.0, 110.0, 90.0, 70.0, 50.0, 20.0, // -12, ...
    0.0, 20.0, 20.0, 20.0, 20.0, 17.0, 14.0, 11.0, // +0, ...
    9.0,  // +12
];
const CROSSFADE_ABSOLUTE_COARSE: [f64; 5] = [10.0, 10.0, 60.0, 40.0, 20.0];
const CROSSFADE_ABSOLUTE_FINE: [f64; 17] = [
    10.0, 10.0, 10.0, 10.0, 10.0, 10.0, 10.0, 170.0, // -12, ...
    60.0, 90.0, 20.0, 30.0, 40.0, 40.0, 40.0, 40.0, // +0, ...
    40.0, // +12
];
const RANDOM_COARSE: [f64; 5] = [85.0, 120.0, 0.0, 0.0, 0.0];
const RANDOM_FINE: [f64; 17] = [
    120.0, 95.0, 70.0, 45.0, 20.0, 15.0, 10.0, 10.0, // -12, ...
    0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, // +0, ...
    0.0, // +12
];

/// The slowest a head reads, so a grain's length in frames stays finite.
const SLOWEST: f64 = 1e-6;

/// What the tables give for one ratio of time to pitch.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Tuning {
    min_hop: f64,
    max_hop: f64,
    proportional: f64,
    absolute: f64,
    random: f64,
}

impl Tuning {
    /// The tables between their entries, as the Deluge's `interpolateTableSigned` reads them: the
    /// fine ones within an octave either way, and the coarse ones beyond, held at two octaves.
    fn at(ratio: f64) -> Self {
        let octaves = ratio.log2();
        let (place, tables) = if (-1.0..1.0).contains(&octaves) {
            (
                (octaves + 1.0) * 8.0,
                [
                    &MIN_HOP_FINE[..],
                    &MAX_HOP_FINE,
                    &CROSSFADE_PROPORTIONAL_FINE,
                    &CROSSFADE_ABSOLUTE_FINE,
                    &RANDOM_FINE,
                ],
            )
        } else {
            (
                octaves.clamp(-2.0, 2.0) + 2.0,
                [
                    &MIN_HOP_COARSE[..],
                    &MAX_HOP_COARSE,
                    &CROSSFADE_PROPORTIONAL_COARSE,
                    &CROSSFADE_ABSOLUTE_COARSE,
                    &RANDOM_COARSE,
                ],
            )
        };
        let read = |table: &[f64]| {
            let index = (place.floor().max(0.0) as usize).min(table.len() - 2);
            let share = (place - index as f64).clamp(0.0, 1.0);
            table[index] + (table[index + 1] - table[index]) * share
        };
        Self {
            min_hop: read(tables[0]),
            max_hop: read(tables[1]),
            proportional: read(tables[2]),
            absolute: read(tables[3]),
            random: read(tables[4]),
        }
    }
}

/// One of the two play heads.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Head {
    /// Where it reads, in play order.
    place: f64,
    /// Whether it reads towards the start, as a ping-pong loop on its way back does.
    back: bool,
    /// Whether it sounds: a head started past the end of the sound doesn't.
    active: bool,
}

impl Head {
    /// Which way it reads, as a sign.
    fn way(self) -> f64 {
        if self.back { -1.0 } else { 1.0 }
    }

    /// The frame it would start reading at in whole frames, the Deluge's byte position, and how far
    /// past it towards the next it is, its `oscPos`.
    fn whole(self) -> (i64, f64) {
        if self.back {
            let whole = self.place.ceil();
            (whole as i64, whole - self.place)
        } else {
            let whole = self.place.floor();
            (whole as i64, self.place - whole)
        }
    }
}

/// What a grain is placed in: the sound, how its places are frames, what the heads may read of
/// it, and the loop, which a grain near its end crosses into from before its start.
pub(super) struct Ground<'a> {
    pub data: Frames<'a>,
    pub region: &'a Region,
    pub perc: Option<&'a PercMap>,
    /// The forward loop the note goes round, from its start to its end, if it has one.
    pub looping: Option<(f64, f64)>,
    pub rate: u32,
}

impl Ground<'_> {
    /// The sound at a whole place, its channels summed, as the Deluge's matching reads it, or none
    /// outside the sample.
    fn mono(&self, place: i64) -> Option<f64> {
        let frame = self.region.frame(place as f64);
        if frame < 0.0 || frame >= self.region.frames {
            return None;
        }
        let (first, _) = self.data.pair(frame as usize)?;
        Some(f64::from(first[0]) + f64::from(first[1]))
    }

    /// The three moving averages the Deluge's `getAveragesForCrossfade` takes around where a head
    /// will be halfway through a crossfade of `span` frames of the sound, each `each` frames, read
    /// the way the head reads, or none if any of them is outside the sample.
    fn averages(&self, from: i64, way: i64, span: f64, each: i64) -> Option<[f64; AVERAGES]> {
        let first = from + ((span as i64) >> 1) * way - ((each * AVERAGES as i64) >> 1) * way;
        let mut totals = [0.0; AVERAGES];
        for (index, total) in totals.iter_mut().enumerate() {
            for step in 0..each {
                *total += self.mono(first + (index as i64 * each + step) * way)?;
            }
        }
        Some(totals)
    }
}

/// The stretcher's state, all of it in the voice, so nothing is allocated.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Stretcher {
    older: Head,
    newer: Head,
    /// How far through the crossfade from the older head to the newer it is, from 0 to 1, and how
    /// far it goes a frame.
    fade: f64,
    fade_step: f64,
    /// Frames until the next grain starts.
    until_hop: f64,
    /// Whether the newer grain started before the loop's start, to reach it as the loop goes round,
    /// so going round needs no grain of its own.
    pre_margin: bool,
    /// How fast the heads read the sound, its pitch, and how fast the note moves through it in
    /// time, each frame, as last moved.
    pitch: f64,
    time: f64,
    rng: SplitMix64,
}

impl Stretcher {
    /// Start at a place, reading one way, its first grain short and a little early or late at
    /// random, so many voices starting together don't all splice on the same frame.
    pub(super) fn new(place: f64, back: bool, seed: u64, rate: u32) -> Self {
        let mut rng = SplitMix64::new(seed);
        // The Deluge's `(int8_t)getRandom255() >> 2`: -32 to 31.
        let jitter = f64::from(((rng.next_u64() >> 56) as u8 as i8) >> 2);
        let head = Head {
            place,
            back,
            active: true,
        };
        Self {
            older: Head {
                active: false,
                ..head
            },
            newer: head,
            fade: 1.0,
            fade_step: 0.0,
            until_hop: (FIRST_HOP + jitter) * f64::from(rate) / TUNED_RATE,
            pre_margin: false,
            pitch: 1.0,
            time: 1.0,
            rng,
        }
    }

    /// The place the newer head is at, for a voice leaving the stretch to fade from.
    pub(super) fn place(&self) -> f64 {
        self.newer.place
    }

    /// Whether a new grain is due.
    pub(super) fn wants_hop(&self) -> bool {
        self.until_hop <= 0.0 && self.newer.active
    }

    /// Start a new grain at the next frame, as the note goes round its loop or turns back, unless
    /// the grain sounding already started before the loop's start to reach it now.
    pub(super) fn went_round(&mut self, turned: bool) {
        if turned || !self.pre_margin {
            self.until_hop = 0.0;
            self.newer.active = true;
        }
        self.pre_margin = false;
    }

    /// The frame both heads give together, through their crossfade: linear, as the Deluge's,
    /// which "sound less jarring when doing short hops".
    pub(super) fn read(&self, data: Frames<'_>, region: &Region) -> [f32; 2] {
        let newer = self.head(data, region, self.newer);
        if !self.older.active || self.fade >= 1.0 {
            return newer;
        }
        let older = self.head(data, region, self.older);
        let fade = self.fade as f32;
        [
            older[0] + (newer[0] - older[0]) * fade,
            older[1] + (newer[1] - older[1]) * fade,
        ]
    }

    /// What one head reads, silent if it isn't sounding, faded over a declick before it reads past
    /// where the note's sound ends, where that cuts into the sample, as the reader fades an end.
    fn head(&self, data: Frames<'_>, region: &Region, head: Head) -> [f32; 2] {
        if !head.active {
            return [0.0; 2];
        }
        let Some(frame) = at(data, region, head.place) else {
            return [0.0; 2];
        };
        let width = f64::from(DECLICK_FRAMES) * self.pitch.abs().max(SLOWEST);
        let left = if head.back {
            (region.start > 0.0).then_some(head.place - region.start)
        } else {
            (region.end < region.frames).then_some(region.end - head.place)
        };
        match left {
            Some(left) if left < width => {
                let gain = (left / width).max(0.0) as f32;
                frame.map(|sample| sample * gain)
            }
            _ => frame,
        }
    }

    /// Move on a frame: both heads at the pitch, the crossfade, and the count to the next grain.
    pub(super) fn advance(&mut self, pitch: f64, time: f64) {
        self.pitch = pitch;
        self.time = time;
        for head in [&mut self.older, &mut self.newer] {
            head.place += pitch * head.way();
        }
        if self.fade < 1.0 {
            self.fade = (self.fade + self.fade_step).min(1.0);
            if self.fade >= 1.0 {
                self.older.active = false;
            }
        }
        self.until_hop -= 1.0;
    }

    /// Start a new grain, as the Deluge's `hopEnd` does: the newer head becomes the older, and a new
    /// one starts at `time`, the note's place, reading the way `back` says. Its length comes from
    /// the tables at the ratio of time to pitch, longer or shorter to keep the most percussive
    /// stretch it can inside it, and it's centred on where the note will be halfway through it;
    /// then it moves to where its waveform best matches the older head's halfway through the
    /// crossfade.
    pub(super) fn hop(&mut self, ground: &Ground<'_>, time: f64, back: bool) {
        let scale = f64::from(ground.rate) / TUNED_RATE;
        let pitch = self.pitch.abs().max(SLOWEST);
        let speed = self.time.abs();
        // The Deluge's `timeStretchRatio`: how far the note moves in time for each frame of the
        // sound a head reads.
        let ratio = (speed / pitch).max(SLOWEST);
        self.older = self.newer;
        self.newer = Head {
            place: time,
            back,
            active: true,
        };
        self.pre_margin = false;
        let way = self.newer.way();
        let region = ground.region;
        let tuning = Tuning::at(ratio);
        // The Deluge's noise is a signed 32-bit number, here a share of its range either way.
        let noise = f64::from((self.rng.next_u64() >> 32) as u32 as i32) / 2_147_483_648.0;
        let min_width = tuning.min_hop * scale * (1.0 + noise * tuning.random / 128.0);
        let max_width = tuning.max_hop * scale;
        let anti_click = ANTI_CLICK * scale;
        let mut longest = f64::INFINITY;
        let mut placed = None;
        // Near a forward loop's end, the grain starts in the audio before the loop's start, so it
        // reaches the start as the loop goes round, with a crossfade as long as is left.
        if let Some((start, end)) = ground.looping.filter(|_| !back)
            && start > region.start
            && speed > 0.0
            && end >= time
        {
            let frames_left = ((end - time) / speed).round();
            if frames_left < anti_click {
                let place = start - frames_left * pitch;
                if place >= region.start {
                    let crossfade = frames_left.max(LEAST_LOOP_CROSSFADE * scale);
                    self.until_hop = (min_width / 4.0).max(crossfade);
                    self.pre_margin = true;
                    placed = Some((place, crossfade));
                }
            } else {
                // Come back just in time to do that.
                longest = frames_left - anti_click + 32.0 * scale;
            }
        }
        let (place, crossfade) = match placed {
            Some(placed) => placed,
            None => {
                let shortest = min_width * pitch;
                let longest_width = max_width * pitch;
                let width = ground
                    .perc
                    .and_then(|perc| {
                        most_percussive(ground, perc, time, back, ratio, shortest, longest_width)
                    })
                    .unwrap_or((shortest + longest_width) / 2.0);
                let mut start = time + way * width * (ratio - 1.0) / 2.0;
                // Never before the sound starts, the way it reads.
                if back {
                    start = start.min(region.end - 1.0);
                } else {
                    start = start.max(region.start);
                }
                let mut hop = (width / pitch).max(1.0);
                let mut crossfade =
                    hop * tuning.proportional / 256.0 + tuning.absolute * 4.0 * scale;
                if crossfade >= hop / 2.0 {
                    crossfade = hop / 2.0;
                }
                hop = (hop - crossfade).min(longest);
                crossfade = crossfade.min(hop);
                self.until_hop = hop;
                // Started past the end, it doesn't sound, and the older head fades out.
                let past = if back {
                    start < region.start
                } else {
                    start >= region.end
                };
                if past {
                    self.newer.place = start;
                    self.newer.active = false;
                    self.start_fade(crossfade);
                    return;
                }
                (start, crossfade)
            }
        };
        self.start_fade(crossfade);
        let mut place = place;
        if self.older.active
            && let Some(matched) = self.match_phase(ground, place, crossfade, pitch)
        {
            place = matched;
        }
        self.newer.place = if back {
            place.min(region.end - 1.0)
        } else {
            place.max(region.start)
        };
    }

    fn start_fade(&mut self, crossfade: f64) {
        self.fade = 0.0;
        self.fade_step = 1.0 / crossfade.max(1.0);
    }

    /// Where near `place` the newer head's waveform best matches the older head's, halfway through
    /// the crossfade, by three short moving averages of each: the Deluge's search, out each way
    /// from `place` up to half the period of [`LOWEST_TRACKED`] and a share of the grain, until the
    /// difference between them has changed sign [`ENOUGH_FLIPS`] times, between frames where the
    /// pitch isn't the sound's own. None if the averages can't be taken.
    #[allow(
        clippy::float_cmp,
        reason = "only the sound's own pitch reads on whole frames"
    )]
    fn match_phase(
        &self,
        ground: &Ground<'_>,
        place: f64,
        crossfade: f64,
        pitch: f64,
    ) -> Option<f64> {
        let scale = f64::from(ground.rate) / TUNED_RATE;
        let each = (pitch * AVERAGE_FRAMES * scale)
            .round()
            .clamp(1.0, 2.0 * AVERAGE_FRAMES * scale) as i64;
        let span = crossfade * pitch;
        let (old_from, old_share) = self.older.whole();
        let old = ground.averages(old_from, self.older.way() as i64, span, each)?;
        let newer = Head {
            place,
            ..self.newer
        };
        let (from, _) = newer.whole();
        let way = newer.way() as i64;
        let fresh = ground.averages(from, way, span, each)?;
        let difference = |totals: &[f64; AVERAGES]| -> f64 {
            old.iter()
                .zip(totals)
                .map(|(old, new)| (new - old).abs())
                .sum()
        };
        let change = |totals: &[f64; AVERAGES]| -> f64 {
            totals.iter().sum::<f64>() - old.iter().sum::<f64>()
        };
        let mut best_difference = difference(&fresh);
        let mut best = 0_i64;
        let mut share = 0.0;
        let first_change = change(&fresh);
        let search = ((self.until_hop * 40.0 / 256.0 * pitch) as i64)
            .min((f64::from(ground.rate) / LOWEST_TRACKED) as i64 >> 1);
        let first = from + ((span as i64) >> 1) * way - ((each * AVERAGES as i64) >> 1) * way;
        // The sound at a place counted from the first average's start, the way the head reads.
        let read = |offset: i64| ground.mono(first + offset * way);
        let own_pitch = pitch == 1.0;
        let mut flips = 0;
        let mut directions = 0;
        let mut toward = 1_i64;
        'directions: loop {
            let mut totals = fresh;
            let mut offset = 0_i64;
            let mut last_change = first_change;
            'search: for _ in 0..search.max(0) {
                // The four edges of the three averages, each moved a frame the way it searches.
                let mut edges = [0.0; AVERAGES + 1];
                for (index, edge) in edges.iter_mut().enumerate() {
                    let at = index as i64 * each + offset - i64::from(toward < 0);
                    match read(at) {
                        Some(value) => *edge = value,
                        None => break 'search,
                    }
                }
                for (index, total) in totals.iter_mut().enumerate() {
                    *total += toward as f64 * (edges[index + 1] - edges[index]);
                }
                let found = difference(&totals);
                // A first step that's worse says to search the other way first.
                if offset == 0 && toward == 1 && directions == 0 && found > best_difference {
                    toward = -1;
                    continue 'directions;
                }
                offset += toward;
                let is_best = found < best_difference;
                if is_best {
                    best_difference = found;
                    best = offset;
                }
                let now = change(&totals);
                if (now < 0.0) != (last_change < 0.0) {
                    // Between the frames either side of where the sign changed, for the best line-up.
                    if !own_pitch && (is_best || best == offset - toward) {
                        let (last, this) = (last_change.abs(), now.abs());
                        share = if last + this > 0.0 {
                            last / (last + this)
                        } else {
                            0.0
                        };
                        if toward < 0 {
                            share = 1.0 - share;
                        }
                        if is_best != (toward < 0) {
                            best -= 1;
                        }
                    }
                    flips += 1;
                    if flips >= ENOUGH_FLIPS {
                        break 'directions;
                    }
                }
                last_change = now;
            }
            directions += 1;
            if directions >= 2 {
                break;
            }
            toward = -toward;
        }
        if !own_pitch {
            // The newer head reads between frames where the older one did.
            share += old_share;
            if share >= 1.0 {
                share -= 1.0;
                best += 1;
            }
        }
        Some(from as f64 + (best as f64 + share) * way as f64)
    }
}

/// The grain length, in frames of the sound, between `shortest` and `longest`, whose stretch of the
/// sound is most percussive on average, so a transient sits inside one grain: the Deluge's search,
/// a 128-frame step at a time, in the file's frames, where its percussiveness is. None outside the
/// file.
fn most_percussive(
    ground: &Ground<'_>,
    perc: &PercMap,
    time: f64,
    back: bool,
    ratio: f64,
    shortest: f64,
    longest: f64,
) -> Option<f64> {
    let region = ground.region;
    // Forward through the file, or back: reversed play order and reading back cancel out.
    let reversed = region.reverse != back;
    let way: i64 = if reversed { -1 } else { 1 };
    let values = perc.values(reversed);
    let pixels = values.len() as i64;
    if pixels == 0 {
        return None;
    }
    let frame = region.frame(time) * perc.to_file;
    let top = (frame.max(0.0) as i64) >> vt_model::perc::PERC_SHIFT;
    if !(0..pixels).contains(&top) {
        return None;
    }
    let half = PERC_FRAMES as i64 / 2;
    let file_frames = perc.analysis.frames() as i64;
    // The first and last values measured, the way it reads.
    let (earliest, latest) = if reversed {
        (
            (file_frames - 1 - half) >> vt_model::perc::PERC_SHIFT,
            (half - 1) >> vt_model::perc::PERC_SHIFT,
        )
    } else {
        (0, (file_frames - half) >> vt_model::perc::PERC_SHIFT)
    };
    let pixel = |frames: f64| (frames / PERC_FRAMES as f64).floor() as i64;
    let step = PERC_FRAMES as f64 / perc.to_file;
    let (mut ahead, mut behind) = (top, top);
    let mut total = 0_i64;
    let mut best_total = 0_i64;
    let mut best_pixels = 1_i64;
    let mut best = None;
    let mut width = shortest;
    while width < longest {
        let file_width = width * perc.to_file;
        let back_edge = top + pixel(file_width * (ratio - 1.0) / 2.0) * way;
        let front_edge = top + pixel(file_width * (ratio + 1.0) / 2.0) * way;
        let wide = (front_edge - back_edge) * way;
        if wide != 0 {
            if (front_edge - latest) * way > 0 || (back_edge - earliest) * way < 0 {
                break;
            }
            while (front_edge - ahead) * way > 0 {
                total += i64::from(*values.get(ahead as usize)?);
                ahead += way;
            }
            while (back_edge - behind) * way > 0 {
                total -= i64::from(*values.get(behind as usize)?);
                behind += way;
            }
            while (back_edge - behind) * way < 0 {
                behind -= way;
                total += i64::from(*values.get(behind as usize)?);
            }
            // At least as percussive on average as the best so far, worked out without dividing.
            if total * best_pixels >= best_total * wide {
                best_total = total;
                best = Some(width);
                best_pixels = wide;
            }
        }
        width += step;
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tables_read_the_deluges_values_at_their_entries() {
        let at = Tuning::at(1.0);
        assert_eq!(
            (
                at.min_hop,
                at.max_hop,
                at.proportional,
                at.absolute,
                at.random
            ),
            (3000.0, 11000.0, 0.0, 60.0, 0.0)
        );
        // An octave down in time against pitch is the fine tables' first entry, the coarse ones'
        // second just below it.
        let down = Tuning::at(0.5);
        assert_eq!((down.min_hop, down.max_hop), (3000.0, 6500.0));
        let up = Tuning::at(2.0);
        assert_eq!((up.min_hop, up.max_hop, up.random), (600.0, 4000.0, 0.0));
        let far = Tuning::at(16.0);
        assert_eq!((far.min_hop, far.max_hop), (300.0, 2500.0));
        // Between entries, between their values.
        let between = Tuning::at(2_f64.powf(1.0 / 16.0));
        assert!((between.min_hop - 2750.0).abs() < 1e-9);
    }
}
