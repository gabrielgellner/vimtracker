//! Warp markers on the sample page (#290): frames of the entry pinned to steps, so under `Play`'s
//! `Tempo` each lands on its step and the sound between two plays over the steps between them, as
//! Ableton's warp markers pin a clip's audio to its beats.
//!
//! `g w` pins the frame under the cursor to the step nearest where it lands now, or takes the
//! marker there away; `g W` puts one on every sound `Sens` finds, each on its nearest step, as
//! Ableton's Auto-Warp does, a sound further than a third of a step from every step left alone;
//! `]w` and `[w` go from marker to marker; `x` and the nudges act on a marker as on any point,
//! where no other point is nearer; and `Pin`, on the slice's row, is the step the marker at or
//! before the cursor is pinned to, moved by `=` `-` a 24th of a step, by `+` `_` a step, and
//! put back on its nearest step by `x`. `:warp` does the same from anywhere, with `groove`, `take`,
//! `snap` and `clear`. Each is one undo step on the bank entry.

use std::path::Path;

use vt_model::action::Action;
use vt_model::analysis::Analysis;
use vt_model::autowarp;
use vt_model::bank::{BankEntry, Warp};
use vt_model::groove::{CUSTOM_GROOVES, Groove, GrooveId, MAX_GROOVE_STEPS, swing_ticks};
use vt_model::seeding;
use vt_model::tag::tempo_by_name;
use vt_model::warp::{STEP_TICKS, WarpMarker, tick_text};

use crate::pages::Outcome;
use crate::pages::sample::{SamplePage, Shown};
use crate::screen::status::format_bpm;
use crate::services::Services;
use crate::services::banking::sample_text;

/// What `:warp` does to the markers of the sample the current track plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WarpChange {
    /// `:warp sounds`: a marker on every sound, each on its nearest step, as `g W`.
    Sounds,
    /// `:warp groove`: the same, each moved as the track's groove moves its step, so a loop played
    /// straight follows the groove.
    Groove,
    /// `:warp take 3`: the loop's own feel, how far its marked sounds were played off their steps,
    /// written as the project's own groove, counted from 1, over a bar.
    Take(usize),
    /// `:warp snap`: every marker on the step nearest it.
    Snap,
    /// `:warp clear`: every marker taken away.
    Clear,
    /// `:warp auto`: how many steps it lasts, where it doesn't say, and its warp, guessed from its
    /// sounds, as a loop joining the bank is auto-warped.
    Auto,
}

/// The words `:warp` takes.
pub const WARP_WORDS: [&str; 6] = ["sounds", "groove", "take", "snap", "clear", "auto"];

/// Auto-warp's guess made of an entry with its file's analysis, at the song's tempo: how many
/// steps it lasts where it doesn't say, from its own tempo, its file name's or its sounds, and,
/// with `warp` or while it's `Re-pitch`, its warp; with what it changed in words, as `2 bars at
/// 125 BPM and Beats`, or none if it changes nothing.
pub(crate) fn auto_warped(
    entry: &BankEntry,
    analysis: &Analysis,
    song_millibpm: u32,
    warp: bool,
) -> Option<(BankEntry, String)> {
    let mut warped = entry.clone();
    let edit = &mut warped.edit;
    let named = entry
        .source()
        .and_then(|source| tempo_by_name(Path::new(&source.path)));
    let own = edit.hints.millibpm.or(named);
    let frames = edit.points.start..edit.points.end_in(analysis.frames());
    let guess = autowarp::guess(
        analysis,
        frames,
        edit.hints.sens,
        edit.hints.length_steps(),
        own.map(|millibpm| f64::from(millibpm) / 1000.0),
        f64::from(song_millibpm) / 1000.0,
    );
    let mut said = Vec::new();
    if edit.hints.length_steps().is_none() {
        match guess.steps {
            Some(steps) => {
                edit.hints.set_length_steps(Some(steps));
                let bpm = guess.bpm.map_or(String::new(), |bpm| {
                    format!(" at {} BPM", format_bpm((bpm * 1000.0).round() as u32))
                });
                said.push(format!("{}{bpm}", seeding::steps_words(steps)));
            }
            // A tempo its name gives keeps it to the tempo, though its length isn't whole beats.
            None if edit.hints.millibpm.is_none() && named.is_some() => {
                edit.hints.millibpm = named;
                said.push(format!("{} BPM", format_bpm(named.unwrap_or(0))));
            }
            None => {}
        }
    }
    if (warp || edit.play.warp == Warp::Repitch) && edit.play.warp != guess.warp {
        edit.play.warp = guess.warp;
        said.push(guess.warp.name().to_owned());
    }
    (!said.is_empty()).then(|| (warped, said.join(" and ")))
}

impl Shown {
    /// How many steps it lasts, which its markers are pinned within, if it says.
    pub fn steps(&self) -> Option<u32> {
        self.entry.edit.hints.length_steps()
    }

    /// Where a frame lands, in ticks from the entry's start, with its markers, if it says how
    /// many steps it lasts.
    pub fn tick_at(&self, frame: u64) -> Option<f64> {
        let steps = self.steps()?;
        Some(
            self.entry
                .edit
                .points
                .tick_of(frame as f64, self.length(), steps),
        )
    }

    /// The marker the settings' `Pin` is of: the last at or before a frame, or the first.
    pub(crate) fn pin_marker(&self, frame: u64) -> Option<usize> {
        let warps = &self.entry.edit.points.warps;
        if warps.is_empty() {
            return None;
        }
        Some(
            warps
                .iter()
                .rposition(|marker| marker.frame <= frame)
                .unwrap_or(0),
        )
    }

    /// The marker nearest a frame, no further than `reach` frames from it.
    pub(crate) fn warp_near(&self, frame: u64, reach: u64) -> Option<usize> {
        self.entry
            .edit
            .points
            .warps
            .iter()
            .enumerate()
            .map(|(at, marker)| (marker.frame.abs_diff(frame), at))
            .filter(|(distance, _)| *distance <= reach)
            .min()
            .map(|(_, at)| at)
    }

    /// The entry with the marker at a place pinned to a tick, kept between its neighbours, or
    /// with `None`, on its nearest step.
    pub(crate) fn with_pin(&self, at: usize, tick: Option<u64>) -> BankEntry {
        let mut entry = self.entry.clone();
        let Some(steps) = self.steps() else {
            return entry;
        };
        let points = &mut entry.edit.points;
        let Some(marker) = points.warps.get(at).copied() else {
            return entry;
        };
        let bounds = points.warp_ticks(at, steps);
        let tick = tick.unwrap_or_else(|| marker.step_and_push().0 * STEP_TICKS);
        points.warps[at].tick = tick.clamp(*bounds.start(), *bounds.end());
        entry
    }

    /// Why the markers can't be pinned, for an entry that doesn't say how long it is.
    fn needs_steps(&self) -> String {
        format!(
            "{} doesn't say how many steps it lasts, so there's no step to pin to: K, Steps",
            self.entry.title()
        )
    }
}

/// `:warp auto`: the current track's sample auto-warped, its length where it doesn't say and its
/// warp, as one undo step, waiting for its analysis if it's on its way.
fn auto_warp_track(services: &mut Services) {
    let (number, entry) = match services.track_entry() {
        Ok(found) => found,
        Err(why) => {
            services.status = why;
            return;
        }
    };
    let name = sample_text(services.song(), number);
    let Some(analysis) = services.entry_analysis(&entry) else {
        services.status = format!("{name} can't be analysed, so there's nothing to guess from");
        return;
    };
    let millibpm = services.song().millibpm;
    match auto_warped(&entry, &analysis, millibpm, true) {
        Some((entry, said)) => {
            services.apply(&Action::SetBankEntry {
                number,
                entry: Some(entry),
            });
            services.status = format!("{name} auto-warped as {said}: u to undo");
        }
        None => {
            services.status =
                format!("{name} already says how long it is, and its warp is the one guessed");
        }
    }
}

impl SamplePage {
    /// `g w`: pin the frame under the cursor to the step nearest where it lands now, or take away
    /// the marker under the cursor.
    pub(crate) fn pin_warp(&self, shown: &Shown, services: &mut Services) {
        let Some(steps) = shown.steps() else {
            services.status = shown.needs_steps();
            return;
        };
        let length = shown.length();
        let mut entry = shown.entry.clone();
        let points = &mut entry.edit.points;
        if let Some(at) = shown.warp_near(self.cursor, self.zoom / 2) {
            let gone = points.warps.remove(at);
            services.apply(&Action::SetBankEntry {
                number: shown.number,
                entry: Some(entry),
            });
            services.status = format!(
                "Took away the warp marker on {}: u to undo",
                tick_text(gone.tick)
            );
            return;
        }
        let tick = points.tick_of(self.cursor as f64, length, steps);
        let step = (tick / STEP_TICKS as f64).round().max(0.0) as u64;
        let marker = WarpMarker {
            frame: self.cursor,
            tick: step * STEP_TICKS,
        };
        if points.put_warp(marker, length, steps).is_none() {
            services.status = if step == 0 || step >= u64::from(steps) {
                "The start and the end pin the first and last steps: a marker goes between".into()
            } else {
                format!(
                    "Step {step} is another marker's, or out of their order: g w on it takes it away"
                )
            };
            return;
        }
        services.apply(&Action::SetBankEntry {
            number: shown.number,
            entry: Some(entry),
        });
        services.status =
            format!("A warp marker here pins this sound to step {step} under Tempo: u to undo");
    }

    /// `g W`, `:warp sounds` and `:warp groove`: a marker on every sound, each on its nearest
    /// step, moved as a groove moves it if there's one.
    pub(crate) fn warp_sounds(
        &self,
        shown: &Shown,
        groove: Option<(String, Groove)>,
        services: &mut Services,
    ) {
        let Some(steps) = shown.steps() else {
            services.status = shown.needs_steps();
            return;
        };
        let onsets = shown.onsets();
        let mut entry = shown.entry.clone();
        let push = |step: u64| {
            groove
                .as_ref()
                .map_or(0, |(_, groove)| i64::from(groove.push(step as usize)))
        };
        let made = entry
            .edit
            .points
            .warps_from_sounds(&onsets, shown.length(), steps, push);
        if made == 0 && shown.entry.edit.points.warps.is_empty() {
            services.status = format!(
                "No sound of {} is near a step: Sens finds {} sounds",
                shown.entry.title(),
                onsets.len()
            );
            return;
        }
        services.apply(&Action::SetBankEntry {
            number: shown.number,
            entry: Some(entry),
        });
        let markers = if made == 1 { "marker" } else { "markers" };
        let feel = groove.map_or(String::new(), |(name, _)| format!(", following {name}"));
        services.status =
            format!("{made} warp {markers}, each sound on its nearest step{feel}: u to undo");
    }

    /// `]w` and `[w`: the cursor to the next or previous marker, `times` over.
    pub(crate) fn next_warp(&mut self, shown: &Shown, later: bool, times: u64) -> Outcome {
        let warps: Vec<u64> = shown
            .entry
            .edit
            .points
            .warps
            .iter()
            .map(|marker| marker.frame)
            .collect();
        let mut to = self.cursor;
        for _ in 0..times {
            let next = if later {
                warps.iter().find(|frame| **frame > to)
            } else {
                warps.iter().rev().find(|frame| **frame < to)
            };
            match next {
                Some(frame) => to = *frame,
                None => break,
            }
        }
        if to == self.cursor {
            return Outcome::Refused(if warps.is_empty() {
                "No warp markers: g w pins one, g W one on every sound"
            } else {
                "No warp marker further that way"
            });
        }
        self.go(to, shown.length());
        Outcome::Done
    }

    /// `:warp` and a word, on the sample the page shows for the current track, from any view.
    pub(crate) fn change_warps(&self, change: WarpChange, services: &mut Services) {
        if change == WarpChange::Auto {
            return auto_warp_track(services);
        }
        let shown = match self.shown(services) {
            Ok(shown) => shown,
            Err(why) => {
                services.status = why;
                return;
            }
        };
        let Some(steps) = shown.steps() else {
            services.status = shown.needs_steps();
            return;
        };
        let name = sample_text(services.song(), shown.number);
        let mut entry = shown.entry.clone();
        let points = &mut entry.edit.points;
        let said = match change {
            WarpChange::Sounds => return self.warp_sounds(&shown, None, services),
            WarpChange::Groove => {
                let song = services.song();
                let track = services.cursor.track;
                let id = song.track_groove(track);
                let swing = song.tracks.get(track).map_or(0, |track| track.swing);
                let groove = song.groove(id).swung(swing_ticks(swing));
                return self.warp_sounds(&shown, Some((id.name().to_owned(), groove)), services);
            }
            WarpChange::Take(number) => {
                let Some(custom) = number.checked_sub(1).filter(|at| *at < CUSTOM_GROOVES) else {
                    services.status = format!(
                        ":warp take takes a groove of the project's own, 1 to {CUSTOM_GROOVES}"
                    );
                    return;
                };
                // Over as many steps as the groove has now, its `Steps` on the project page: a
                // bar as it starts, or two for a swing.
                let own = GrooveId::custom(custom)
                    .map_or(MAX_GROOVE_STEPS, |id| services.song().groove(id).steps());
                let Some(groove) = points.warp_groove(own, shown.length(), steps) else {
                    services.status = if points.warps.is_empty() {
                        format!("{name} has no warp markers to take its feel from: g W puts them")
                    } else {
                        format!("{name} plays every marked sound on its step: no feel to take")
                    };
                    return;
                };
                services.apply(&Action::SetCustomGroove { custom, groove });
                let over = match own {
                    1 => "a step".to_owned(),
                    MAX_GROOVE_STEPS => "a bar".to_owned(),
                    steps => format!("{steps} steps"),
                };
                services.status = format!(
                    "Custom {number} is {name}'s feel over {over}, from its markers: GRV or :groove \
                     plays it: u to undo"
                );
                return;
            }
            WarpChange::Snap => {
                let moved = points.snap_warps(shown.length(), steps);
                if moved == 0 {
                    services.status = format!("{name}'s markers are already on their steps");
                    return;
                }
                format!("has {moved} warp markers moved onto their steps")
            }
            WarpChange::Auto => return,
            WarpChange::Clear => {
                if points.warps.is_empty() {
                    services.status = format!("{name} has no warp markers");
                    return;
                }
                points.warps.clear();
                "has no warp markers, and plays evenly".to_owned()
            }
        };
        services.apply(&Action::SetBankEntry {
            number: shown.number,
            entry: Some(entry),
        });
        services.status = format!("{name} {said}: u to undo");
    }
}
