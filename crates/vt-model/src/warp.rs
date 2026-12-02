//! Warp markers (#290): frames of a bank entry pinned to places on the song's grid, so under
//! `Play`'s `Tempo` the sound between two markers is stretched on its own and each marker lands on
//! its step, as Ableton's warp markers pin a clip's audio to its beats.
//!
//! A marker is a frame of the entry's file and a place in ticks from the entry's start, 240 to a
//! step. The entry's start and end are pinned too, to its first step and to as many steps on as
//! it lasts (`Steps`), so with no markers it plays as one even stretch, as before. The time map
//! runs straight between each pin and the next: in [`WarpMap`] it's the pool's frames against
//! "even" frames, where the entry would be at that moment played evenly, which is how the reader
//! keeps time.
//!
//! Markers come one at a time, `g w` at the cursor, or from the sounds the entry's `Sens` finds,
//! each pinned to its nearest step (`g W`, Ableton's Auto-Warp), or to its step as a groove moves
//! it (`:warp groove`); and a loop's markers give back its feel as a groove (`:warp take`).

use serde::{Deserialize, Serialize};

use crate::bank::{Points, Warp};
use crate::constants::TICKS_PER_STEP;
use crate::groove::{Groove, MAX_GROOVE_STEPS, MAX_PUSH};

/// How many ticks a step has, as a marker counts them.
pub const STEP_TICKS: u64 = TICKS_PER_STEP;

/// The most markers an entry can have: a sound for every step of 32 bars.
pub const MAX_WARPS: usize = 512;

/// How far from a step a sound can be for markers from the sounds to pin it there, in ticks: a
/// third of a step, so a sound played between two steps, a flam or a ghost note, is left to the
/// markers either side rather than pulled onto a step it isn't on.
pub const SNAP_REACH: u64 = STEP_TICKS / 3;

/// A frame of an entry pinned to a place on the grid, and how the stretch from it to the next
/// marker, or to the end, plays: by its own warp and tune, or by the sound's, as every marker
/// starts (#1200).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WarpMarker {
    /// The frame, at the file's own rate, as every point is.
    pub frame: u64,
    /// Where it lands, in ticks from the entry's start, [`STEP_TICKS`] to a step.
    pub tick: u64,
    /// The warp the stretch from it plays by, or none for the sound's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warp: Option<Warp>,
    /// The tune the stretch from it plays at, in semitones, in place of the sound's (its slice's,
    /// or the entry's), or none for the sound's own. The entry's cents stay on top.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tune: Option<i8>,
}

/// How the stretch from a marker plays, where it plays otherwise than the sound: its own warp and
/// tune, each none for the sound's.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StretchPlay {
    pub warp: Option<Warp>,
    pub tune: Option<i8>,
}

impl StretchPlay {
    /// Whether it plays as the sound does.
    pub fn is_sounds(self) -> bool {
        self == Self::default()
    }
}

impl WarpMarker {
    /// A marker pinning a frame to a tick, its stretch playing as the sound does.
    pub fn new(frame: u64, tick: u64) -> Self {
        Self {
            frame,
            tick,
            warp: None,
            tune: None,
        }
    }

    /// How the stretch from it plays.
    pub fn own(self) -> StretchPlay {
        StretchPlay {
            warp: self.warp,
            tune: self.tune,
        }
    }

    /// The step nearest where it lands, and how far from it, in ticks, as a groove's push says it.
    pub fn step_and_push(self) -> (u64, i64) {
        let step = (self.tick + STEP_TICKS / 2) / STEP_TICKS;
        (step, self.tick as i64 - (step * STEP_TICKS) as i64)
    }
}

/// A marker's place as a line says it: its step, counted from the entry's start, and how far off
/// it in ticks where it's off, as `16`, `16 +12` or `16 -30`.
pub fn tick_text(tick: u64) -> String {
    let (step, push) = WarpMarker::new(0, tick).step_and_push();
    match push {
        0 => step.to_string(),
        push => format!("{step} {push:+}"),
    }
}

impl Points {
    /// The pins the time map runs through, in a file this long lasting this many steps: the start
    /// at its first tick, each marker that's inside the entry and after the one before it in both
    /// its frame and its tick, and the end at its last tick. Frames are the file's, ticks from the
    /// entry's start.
    pub fn warp_pins(&self, length: u64, steps: u32) -> Vec<(u64, u64)> {
        let end = self.end_in(length);
        let start = self.start.min(end);
        let last = u64::from(steps) * STEP_TICKS;
        let mut pins = vec![(start, 0)];
        for marker in &self.warps {
            let (frame, tick) = pins[pins.len() - 1];
            if marker.frame > frame
                && marker.frame < end
                && marker.tick > tick
                && marker.tick < last
            {
                pins.push((marker.frame, marker.tick));
            }
        }
        pins.push((end.max(start + 1), last.max(1)));
        pins
    }

    /// Where a frame lands, in ticks from the entry's start, with its markers, as the pins say.
    /// Before the start and past the end it goes on at the first or last stretch's pace.
    pub fn tick_of(&self, frame: f64, length: u64, steps: u32) -> f64 {
        let pins: Vec<(f64, f64)> = self
            .warp_pins(length, steps)
            .into_iter()
            .map(|(frame, tick)| (frame as f64, tick as f64))
            .collect();
        along(&pins, frame)
    }

    /// The frame that lands on a tick, the other way round.
    pub fn frame_of_tick(&self, tick: f64, length: u64, steps: u32) -> f64 {
        let pins: Vec<(f64, f64)> = self
            .warp_pins(length, steps)
            .into_iter()
            .map(|(frame, tick)| (tick as f64, frame as f64))
            .collect();
        along(&pins, tick)
    }

    /// Whether a marker's own warp is this one.
    pub fn warps_play(&self, warp: Warp) -> bool {
        self.warps.iter().any(|marker| marker.warp == Some(warp))
    }

    /// The marker at a frame, by its place among them, if one is there.
    pub fn warp_at(&self, frame: u64) -> Option<usize> {
        self.warps.iter().position(|marker| marker.frame == frame)
    }

    /// The ticks a marker can be pinned to, by its place, between the one before it, or the
    /// start, and the one after, or the end, in an entry lasting this many steps.
    pub fn warp_ticks(&self, at: usize, steps: u32) -> std::ops::RangeInclusive<u64> {
        let low = at
            .checked_sub(1)
            .and_then(|before| self.warps.get(before))
            .map_or(0, |before| before.tick)
            + 1;
        let high = self
            .warps
            .get(at + 1)
            .map_or(u64::from(steps) * STEP_TICKS, |after| after.tick)
            .saturating_sub(1);
        low..=high.max(low)
    }

    /// Pin a frame to a tick, as a new marker or in place of the one at that frame, if it fits
    /// between its neighbours in both: after the one before and before the one after, inside the
    /// entry and its steps. Whether it went in, and where among them.
    pub fn put_warp(&mut self, marker: WarpMarker, length: u64, steps: u32) -> Option<usize> {
        let end = self.end_in(length);
        let last = u64::from(steps) * STEP_TICKS;
        let inside = marker.frame > self.start
            && marker.frame < end
            && marker.tick > 0
            && marker.tick < last;
        if !inside {
            return None;
        }
        let mut warps: Vec<WarpMarker> = self
            .warps
            .iter()
            .copied()
            .filter(|old| old.frame != marker.frame)
            .collect();
        let at = warps.partition_point(|old| old.frame < marker.frame);
        let fits = at
            .checked_sub(1)
            .is_none_or(|before| warps[before].tick < marker.tick)
            && warps.get(at).is_none_or(|after| after.tick > marker.tick);
        if !fits || warps.len() >= MAX_WARPS {
            return None;
        }
        warps.insert(at, marker);
        self.warps = warps;
        Some(at)
    }

    /// Markers at these sounds' starts, each pinned to the step nearest where it lands now, as a
    /// tick from the entry's start, moved by `push` for that step, as a groove would move it: one
    /// a step, the sound nearest it, and none for a sound further than [`SNAP_REACH`] from every
    /// step, or on the entry's first or last step, which its start and end pin. What was there
    /// goes. The number of markers made.
    pub fn warps_from_sounds(
        &mut self,
        onsets: &[u64],
        length: u64,
        steps: u32,
        push: impl Fn(u64) -> i64,
    ) -> usize {
        let end = self.end_in(length);
        let start = self.start.min(end);
        let last = u64::from(steps) * STEP_TICKS;
        if end <= start || steps == 0 {
            return 0;
        }
        // Where each lands now, evenly, as the markers are put in place of the old.
        let even = |frame: u64| (frame - start) as f64 * last as f64 / (end - start) as f64;
        let mut nearest: std::collections::BTreeMap<u64, (f64, u64)> = Default::default();
        for &onset in onsets
            .iter()
            .filter(|onset| (start + 1..end).contains(*onset))
        {
            let tick = even(onset);
            let step = (tick / STEP_TICKS as f64).round().max(0.0) as u64;
            let off = (tick - (step * STEP_TICKS) as f64).abs();
            if step == 0 || step >= u64::from(steps) || off > SNAP_REACH as f64 {
                continue;
            }
            if nearest.get(&step).is_none_or(|(best, _)| off < *best) {
                nearest.insert(step, (off, onset));
            }
        }
        self.warps.clear();
        let mut made = 0;
        for (step, (_, frame)) in nearest {
            let tick = (step * STEP_TICKS) as i64
                + push(step).clamp(-i64::from(MAX_PUSH), i64::from(MAX_PUSH));
            let tick = tick.clamp(1, last as i64 - 1) as u64;
            if self
                .put_warp(WarpMarker::new(frame, tick), length, steps)
                .is_some()
            {
                made += 1;
            }
        }
        made
    }

    /// Every marker pinned to the step nearest it, as a quantise does, keeping those that would
    /// land on a step another already has, or on the first or last. The number moved.
    pub fn snap_warps(&mut self, length: u64, steps: u32) -> usize {
        let old = std::mem::take(&mut self.warps);
        let mut moved = 0;
        for marker in &old {
            let (step, push) = marker.step_and_push();
            let snapped = WarpMarker {
                tick: step * STEP_TICKS,
                ..*marker
            };
            if push != 0 && self.put_warp(snapped, length, steps).is_some() {
                moved += 1;
            } else {
                self.put_warp(*marker, length, steps);
            }
        }
        moved
    }

    /// The loop's own feel, as played, as a groove: how far each marked sound is from its step
    /// when the entry plays evenly, as it does without markers, in ticks, averaged over each of
    /// the groove's `length` steps in every bar, 16 for a bar, 2 for a swing, in a file this long
    /// lasting this many steps. As Ableton's Extract Groove takes a clip's timing. None without a
    /// sound off its step.
    pub fn warp_groove(&self, length: usize, file: u64, steps: u32) -> Option<Groove> {
        let length = length.clamp(1, MAX_GROOVE_STEPS);
        let end = self.end_in(file);
        let start = self.start.min(end);
        if end <= start {
            return None;
        }
        let last = f64::from(steps) * STEP_TICKS as f64;
        let even = |frame: u64| (frame.saturating_sub(start)) as f64 * last / (end - start) as f64;
        let mut sums = [(0_i64, 0_i64); MAX_GROOVE_STEPS];
        let mut off = false;
        for marker in &self.warps {
            let (step, _) = marker.step_and_push();
            let push = (even(marker.frame) - (step * STEP_TICKS) as f64).round() as i64;
            off |= push != 0;
            let (sum, count) = &mut sums[(step % length as u64) as usize];
            *sum += push;
            *count += 1;
        }
        if !off {
            return None;
        }
        let mut groove = Groove::default().with_steps(length);
        for (step, (sum, count)) in sums.iter().enumerate().take(length).skip(1) {
            if *count > 0 {
                let push = (*sum as f64 / *count as f64).round() as i64;
                groove = groove.with_push(
                    step,
                    push.clamp(-i64::from(MAX_PUSH), i64::from(MAX_PUSH)) as i16,
                );
            }
        }
        Some(groove)
    }

    /// Follow a cut of the frames in `range`, which closes the gap: markers inside it go, and
    /// those after move back by its length.
    pub(crate) fn cut_warps(&mut self, range: std::ops::Range<u64>) {
        let gone = range.end - range.start;
        self.warps.retain(|marker| !range.contains(&marker.frame));
        for marker in &mut self.warps {
            if marker.frame >= range.end {
                marker.frame -= gone;
            }
        }
    }

    /// Follow `len` frames pasted at a frame: markers from there on move later by its length.
    pub(crate) fn open_warps(&mut self, at: u64, len: u64) {
        for marker in &mut self.warps {
            if marker.frame >= at {
                marker.frame += len;
            }
        }
    }

    /// Follow the frames in `range` being turned round: the markers inside it go, as the sound
    /// they pinned now runs the other way.
    pub(crate) fn reverse_warps(&mut self, range: std::ops::Range<u64>) {
        self.warps
            .retain(|marker| marker.frame <= range.start || marker.frame >= range.end);
    }
}

/// A value along a line through these points, each a place and a value, in order of place: between
/// the two either side of it, and before the first or past the last at the pace of the nearest
/// stretch.
fn along(points: &[(f64, f64)], at: f64) -> f64 {
    let Some(&(first, first_value)) = points.first() else {
        return at;
    };
    if points.len() == 1 {
        return first_value + at - first;
    }
    let segment = points
        .windows(2)
        .position(|pair| at < pair[1].0)
        .unwrap_or(points.len() - 2);
    let (from, from_value) = points[segment];
    let (to, to_value) = points[segment + 1];
    let span = to - from;
    if span <= 0.0 {
        return from_value;
    }
    from_value + (at - from) * (to_value - from_value) / span
}

/// An entry's time map as a voice reads it, in the pool's frames: the frames its pins are at and
/// the "even" frames each lands on, where the entry played evenly from its start to its end would
/// be at the moment the pin is due. The start and end are pins, so outside them, and with no
/// markers, it's the identity. Made on the edit thread with the entry's [`Playable`]
/// (crate::playable::Playable), and only read on the audio thread.
#[derive(Debug, Clone, PartialEq)]
pub struct WarpMap {
    frames: Box<[f64]>,
    evens: Box<[f64]>,
    /// How each stretch between two pins plays, the first's as the sound does, or empty while
    /// every one does, so a map with no marker of its own costs a voice nothing more (#1200).
    plays: Box<[StretchPlay]>,
}

impl WarpMap {
    /// The map for pins at these frames of the pool landing on these ticks, from the entry's start
    /// at `start` to its end at `end`, lasting `last` ticks. None with nothing between the ends.
    pub fn new(pins: &[(f64, u64)], start: f64, end: f64, last: u64) -> Option<Self> {
        if pins.len() <= 2 || end <= start || last == 0 {
            return None;
        }
        let per_tick = (end - start) / last as f64;
        let frames: Box<[f64]> = pins.iter().map(|(frame, _)| *frame).collect();
        let evens: Box<[f64]> = pins
            .iter()
            .map(|(_, tick)| start + *tick as f64 * per_tick)
            .collect();
        Some(Self {
            frames,
            evens,
            plays: Box::new([]),
        })
    }

    /// The same, with how the stretch from each pin plays, the last pin's left out: kept only if
    /// one plays otherwise than the sound.
    pub fn with_plays(mut self, plays: &[StretchPlay]) -> Self {
        if plays.iter().any(|play| !play.is_sounds()) {
            let stretches = self.frames.len() - 1;
            self.plays = (0..stretches)
                .map(|at| plays.get(at).copied().unwrap_or_default())
                .collect();
        }
        self
    }

    /// Whether a stretch of it plays otherwise than the sound, by a marker's own warp or tune.
    #[inline]
    pub fn has_own(&self) -> bool {
        !self.plays.is_empty()
    }

    /// Which stretch a frame is in, counted from the one the entry's start begins, and how it
    /// plays. Before the start it's the first, and from the end on the last.
    #[inline]
    pub fn stretch_at(&self, frame: f64) -> (usize, StretchPlay) {
        if self.plays.is_empty() {
            return (0, StretchPlay::default());
        }
        let at = self
            .frames
            .partition_point(|pin| *pin <= frame)
            .saturating_sub(1)
            .min(self.plays.len() - 1);
        (at, self.plays[at])
    }

    /// The even frame a frame lands on.
    pub fn even(&self, frame: f64) -> f64 {
        between(&self.frames, &self.evens, frame)
    }

    /// The frame that lands on an even frame.
    pub fn frame(&self, even: f64) -> f64 {
        between(&self.evens, &self.frames, even)
    }

    /// How many frames of the sound pass for each even frame at a frame: the pace of the stretch
    /// it's in, the one after it at a pin going forward, the one before going back.
    pub fn pace(&self, frame: f64, forward: bool) -> f64 {
        let count = self.frames.len();
        let after = self
            .frames
            .partition_point(|pin| if forward { *pin <= frame } else { *pin < frame });
        if after == 0 || after >= count {
            return 1.0;
        }
        let span = self.evens[after] - self.evens[after - 1];
        if span <= 0.0 {
            return 1.0;
        }
        (self.frames[after] - self.frames[after - 1]) / span
    }

    /// Where its pins are, in the pool's frames, and the even frames they land on.
    pub fn pins(&self) -> impl Iterator<Item = (f64, f64)> + '_ {
        self.frames.iter().copied().zip(self.evens.iter().copied())
    }
}

/// A value on the line through `from` and `to`'s pairs, in order, at a place among `from`: the
/// identity outside them, as the first and last pins are the entry's own ends, which land where
/// they are. A binary search, with no allocation, as the audio thread calls it.
#[inline]
fn between(from: &[f64], to: &[f64], at: f64) -> f64 {
    let count = from.len();
    if count < 2 || at <= from[0] {
        return at - from.first().copied().unwrap_or(0.0) + to.first().copied().unwrap_or(0.0);
    }
    if at >= from[count - 1] {
        return at - from[count - 1] + to[count - 1];
    }
    let after = from.partition_point(|pin| *pin <= at).clamp(1, count - 1);
    let (a, b) = (from[after - 1], from[after]);
    let span = b - a;
    if span <= 0.0 {
        return to[after - 1];
    }
    to[after - 1] + (at - a) * (to[after] - to[after - 1]) / span
}

#[cfg(test)]
mod tests {
    use super::*;

    fn points(warps: &[(u64, u64)]) -> Points {
        Points {
            warps: warps
                .iter()
                .map(|&(frame, tick)| WarpMarker::new(frame, tick))
                .collect(),
            ..Points::default()
        }
    }

    #[test]
    fn with_no_markers_a_frame_lands_evenly() {
        let points = Points::default();
        // 16 steps over 16 000 frames: a step each 1000.
        assert_eq!(points.tick_of(4000.0, 16_000, 16), 4.0 * 240.0);
        assert_eq!(points.frame_of_tick(240.0 * 3.0, 16_000, 16), 3000.0);
    }

    #[test]
    fn a_marker_pins_its_frame_to_its_tick_and_the_stretches_either_side_follow() {
        // The sound on frame 1200 pinned to step 1, so the first step is stretched and the rest
        // squeezed.
        let points = points(&[(1200, 240)]);
        assert_eq!(points.tick_of(1200.0, 16_000, 16), 240.0);
        assert_eq!(points.tick_of(600.0, 16_000, 16), 120.0);
        assert!((points.frame_of_tick(240.0 * 16.0, 16_000, 16) - 16_000.0).abs() < 1e-9);
    }

    #[test]
    fn markers_out_of_order_or_outside_the_entry_are_passed_over() {
        let points = points(&[(1000, 480), (2000, 240), (20_000, 960)]);
        let pins = points.warp_pins(16_000, 16);
        assert_eq!(pins, vec![(0, 0), (1000, 480), (16_000, 3840)]);
    }

    #[test]
    fn put_keeps_them_in_order_in_frame_and_tick() {
        let mut points = Points::default();
        assert_eq!(
            points.put_warp(WarpMarker::new(4000, 960), 16_000, 16),
            Some(0)
        );
        assert_eq!(
            points.put_warp(WarpMarker::new(2000, 1200), 16_000, 16),
            None
        );
        assert_eq!(
            points.put_warp(WarpMarker::new(2000, 480), 16_000, 16),
            Some(0)
        );
        assert_eq!(
            points.put_warp(WarpMarker::new(4000, 1000), 16_000, 16),
            Some(1),
            "the marker at a frame is replaced"
        );
        assert_eq!(points.warps.len(), 2);
        assert_eq!(points.put_warp(WarpMarker::new(0, 0), 16_000, 16), None);
    }

    #[test]
    fn markers_from_sounds_pin_each_to_its_nearest_step_and_leave_ghosts_alone() {
        let mut points = Points::default();
        // A step each 1000 frames: hits 30 frames late on 1, early on 2, a ghost between 2 and 3,
        // two hits near 4 of which the nearer wins, and one on the start.
        let onsets = [0, 1030, 1980, 2500, 3900, 4010];
        let made = points.warps_from_sounds(&onsets, 16_000, 16, |_| 0);
        assert_eq!(made, 3);
        let pinned: Vec<(u64, u64)> = points
            .warps
            .iter()
            .map(|marker| (marker.frame, marker.tick))
            .collect();
        assert_eq!(pinned, vec![(1030, 240), (1980, 480), (4010, 960)]);
    }

    #[test]
    fn markers_from_sounds_can_follow_a_groove() {
        let mut points = Points::default();
        let onsets = [1000, 2000, 3000];
        points.warps_from_sounds(
            &onsets,
            16_000,
            16,
            |step| if step % 2 == 1 { 40 } else { 0 },
        );
        let ticks: Vec<u64> = points.warps.iter().map(|marker| marker.tick).collect();
        assert_eq!(ticks, vec![280, 480, 760]);
    }

    #[test]
    fn a_loops_feel_comes_back_as_a_groove() {
        // A step each 1000 frames: the hits on odd steps played 1/6 of a step late, 40 ticks,
        // and pinned straight.
        let mut points = Points::default();
        let onsets = [1167, 2000, 3167, 4000, 5167];
        points.warps_from_sounds(&onsets, 16_000, 16, |_| 0);
        let groove = points.warp_groove(2, 16_000, 16).expect("off the grid");
        assert_eq!(groove.pushes(), &[0, 40]);
        assert!(
            Points::default().warp_groove(16, 16_000, 16).is_none(),
            "nothing off"
        );
    }

    #[test]
    fn snapping_puts_each_on_its_step() {
        let mut points = points(&[(1000, 250), (2000, 470)]);
        assert_eq!(points.snap_warps(16_000, 16), 2);
        let ticks: Vec<u64> = points.warps.iter().map(|marker| marker.tick).collect();
        assert_eq!(ticks, vec![240, 480]);
    }

    #[test]
    fn a_marker_says_its_step_and_how_far_off() {
        assert_eq!(tick_text(240 * 16), "16");
        assert_eq!(tick_text(240 * 16 + 12), "16 +12");
        assert_eq!(tick_text(240 * 16 - 30), "16 -30");
    }

    #[test]
    fn the_map_goes_both_ways_and_is_the_identity_outside_the_ends() {
        let map = WarpMap::new(
            &[(0.0, 0), (1200.0, 240), (16_000.0, 3840)],
            0.0,
            16_000.0,
            3840,
        )
        .expect("a marker");
        assert!((map.even(1200.0) - 1000.0).abs() < 1e-9);
        assert!((map.frame(1000.0) - 1200.0).abs() < 1e-9);
        assert!((map.frame(map.even(7777.0)) - 7777.0).abs() < 1e-9);
        assert_eq!(map.even(17_000.0), 17_000.0);
        assert!((map.pace(600.0, true) - 1.2).abs() < 1e-9);
        assert!((map.pace(1200.0, true) - 14_800.0 / 15_000.0).abs() < 1e-9);
        assert!((map.pace(1200.0, false) - 1.2).abs() < 1e-9);
        assert!(WarpMap::new(&[(0.0, 0), (16_000.0, 3840)], 0.0, 16_000.0, 3840).is_none());
    }

    #[test]
    fn edits_of_the_timeline_carry_the_markers() {
        let mut points = points(&[(1000, 240), (5000, 960), (9000, 1920)]);
        points.cut_warps(4000..6000);
        assert_eq!(points.warps.len(), 2);
        assert_eq!(points.warps[1].frame, 7000);
        points.open_warps(2000, 500);
        assert_eq!(points.warps[1].frame, 7500);
        points.reverse_warps(7000..8000);
        assert_eq!(points.warps.len(), 1);
    }
}
