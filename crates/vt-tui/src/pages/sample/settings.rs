//! The sample page's settings, for the whole entry and for the slice under the cursor.
//!
//! They are whether points snap to zero crossings, how readily a sound counts as starting, how many
//! steps it lasts and how it keeps to the tempo, for the whole entry, and how the slice under the
//! cursor plays, its gain, pan, tune, direction and fades, or the entry's own with no slices. `K`
//! on the waveform chooses one to change, which puts the page's focus on it in the settings rows;
//! there `h` and `l` go along them, `=` `-` and `+` `_` change it by a small or a large step, `K`
//! lists its values, `x` puts it back, and `Esc` goes back to the waveform. `j` and `k` still go by
//! slice, so a setting can be set slice after slice. `>` and `<` move the slice's gain and `~`
//! reverses it from the waveform too. Each change is one undo step on the bank entry, which the
//! page makes through the [`Services`] it's given; the pickers it builds are opened by the program.

use vt_model::action::Action;
use vt_model::bank::{BankEntry, Fill, Hints, LiveQuality, MOST_PAN, MOST_STEPS, Warp};

use vt_model::constants::{BAR_STEPS, NUDGE_TICKS};
use vt_model::kit::MAX_TUNE;
use vt_model::onsets::MOST_SENS;
use vt_model::recipe::StretchSpec;
use vt_model::warp::{STEP_TICKS, tick_text};

use crate::input::wheel::Places;
use crate::overlays::command::parse::MOST_SAMPLE_DB;
use crate::overlays::picker::{Item, Pick, Picker};
use crate::pages::sample::draw::time;
use crate::pages::sample::slicing::pan_text;
use crate::pages::sample::stretching::{StretchField, StretchStrip};
use crate::pages::sample::{SamplePage, Shown, beat_frames};
use crate::screen::status::format_bpm;
use crate::services::Services;

/// A setting on the sample page's settings rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SampleSetting {
    /// Whether points placed go to the nearest zero crossing, for the whole entry.
    Snap,
    /// How readily a rise counts as a sound starting, for `w`, `b` and slicing by transients, for
    /// the whole entry.
    Sens,
    /// How many of the song's steps it lasts from its start to its end, for `Play`'s `Tempo` and
    /// `:slice beat`, or 0 if it doesn't say.
    Steps,
    /// How its pitch and speed go together, and how it keeps to the tempo under `Tempo`: a place
    /// in [`Warp::ALL`].
    Warp,
    /// How carefully the `Spectral` warp stretches it, a place in [`LiveQuality::ALL`], shown
    /// after `Warp` while that's `Spectral`.
    Quality,
    /// What `Beats` plays where a sound ends before the next is due, a place in [`Fill::ALL`],
    /// shown after `Warp` while it or a marker's is `Beats` (#1200).
    Fill,
    /// The rest are the slice's own, or the entry's with no slices.
    Gain,
    Pan,
    Tune,
    Reverse,
    FadeIn,
    FadeOut,
    /// The step the warp marker at or before the cursor pins its sound to, in ticks from the
    /// entry's start, shown at the end of the slice's row while the entry has markers (#290).
    Pin,
    /// The warp the stretch from that marker plays by, a place in [`Warp::ALL`], or the sound's
    /// (#1200).
    PinWarp,
    /// The tune the stretch from that marker plays at, in semitones, or the sound's.
    PinTune,
}

impl SampleSetting {
    pub const ALL: [Self; 15] = [
        Self::Snap,
        Self::Sens,
        Self::Steps,
        Self::Warp,
        Self::Quality,
        Self::Fill,
        Self::Gain,
        Self::Pan,
        Self::Tune,
        Self::Reverse,
        Self::FadeIn,
        Self::FadeOut,
        Self::Pin,
        Self::PinWarp,
        Self::PinTune,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Snap => "Snap",
            Self::Sens => "Sens",
            Self::Steps => "Steps",
            Self::Warp => "Warp",
            Self::Quality => "Quality",
            Self::Fill => "Fill",
            Self::Gain => "Gain",
            Self::Pan => "Pan",
            Self::Tune => "Tune",
            Self::Reverse => "Reverse",
            Self::FadeIn => "Fade in",
            Self::FadeOut => "Fade out",
            Self::Pin => "Pin",
            Self::PinWarp => "Pin warp",
            Self::PinTune => "Pin tune",
        }
    }

    /// What it means, for its picker.
    fn meaning(self) -> &'static str {
        match self {
            Self::Snap => "Put points placed on the nearest zero crossing",
            Self::Sens => "How readily a sound counts as starting, for w, b and :slice transients",
            Self::Steps => "How many steps it lasts, for Play's Tempo and :slice beat",
            Self::Warp => {
                "How pitch and speed go: linked (Re-pitch), each sound on Tempo (Beats), apart \
                 (Stretch, Spectral)"
            }
            Self::Quality => {
                "How finely Spectral stretches: Fast is cheaper, High twice Normal's work, half \
                 the voices"
            }
            Self::Fill => {
                "What Beats plays where a sound ends before the next: Gap, Bounce (its end back and \
                 forth, dying away), Tail (its end stretched)"
            }
            Self::Gain => "How loud the slice plays",
            Self::Pan => "Where the slice sits, left to right",
            Self::Tune => "How far the slice is tuned, in semitones",
            Self::Reverse => "Whether the slice plays backwards",
            Self::FadeIn => "How long the slice fades in from its start",
            Self::FadeOut => "How long the slice fades out to its end",
            Self::Pin => "The step the warp marker here pins its sound to, under Tempo",
            Self::PinWarp => "The warp from the marker here to the next, under Tempo",
            Self::PinTune => "The tune from the marker here to the next, in semitones, under Tempo",
        }
    }

    /// Whether the entry shown has it: pan is a slice's only, as the entry has the track's.
    pub fn exists_on(self, shown: &Shown) -> bool {
        let points = &shown.entry.edit.points;
        match self {
            Self::Pan => !points.slices.is_empty(),
            Self::Pin | Self::PinWarp | Self::PinTune => !points.warps.is_empty(),
            Self::Quality => shown.entry.edit.play.warp == Warp::Spectral,
            Self::Fill => shown.entry.plays_by(Warp::Beats),
            _ => true,
        }
    }

    /// Whether it's the whole entry's, rather than the slice's under the cursor.
    pub(crate) fn is_entrys(self) -> bool {
        matches!(
            self,
            Self::Snap
                | Self::Sens
                | Self::Steps
                | Self::Warp
                | Self::Quality
                | Self::Fill
                | Self::Pin
                | Self::PinWarp
                | Self::PinTune
        )
    }

    /// Whether it's a warp marker's, the one at or before the cursor, played as the sound unless
    /// it has its own.
    pub(crate) fn is_markers(self) -> bool {
        matches!(self, Self::PinWarp | Self::PinTune)
    }

    /// The small and the large step `=` and `+` move it by, in its own units: hundredths of a dB,
    /// pan, semitones, on or off, and frames at the file's rate for a fade, a millisecond and ten.
    fn steps(self, rate: u32) -> (i32, i32) {
        match self {
            Self::Gain => (100, 600),
            Self::Pan | Self::Sens => (1, 10),
            Self::Tune | Self::PinTune => (1, 12),
            Self::Steps => (1, BAR_STEPS as i32),
            Self::Snap
            | Self::Reverse
            | Self::Warp
            | Self::Quality
            | Self::Fill
            | Self::PinWarp => (1, 1),
            Self::Pin => (NUDGE_TICKS as i32, STEP_TICKS as i32),
            Self::FadeIn | Self::FadeOut => {
                let ms = (rate / 1000).max(1) as i32;
                (ms, 10 * ms)
            }
        }
    }

    /// The lowest and highest it goes, for a file this long.
    fn range(self, length: u64) -> (i32, i32) {
        match self {
            Self::Gain => {
                let most = (MOST_SAMPLE_DB * 100.0) as i32;
                (-most, most)
            }
            Self::Pan => (-i32::from(MOST_PAN), i32::from(MOST_PAN)),
            Self::Tune | Self::PinTune => (-i32::from(MAX_TUNE), i32::from(MAX_TUNE)),
            Self::Sens => (0, i32::from(MOST_SENS)),
            Self::Steps => (0, MOST_STEPS as i32),
            Self::Warp | Self::PinWarp => (0, Warp::ALL.len() as i32 - 1),
            Self::Fill => (0, Fill::ALL.len() as i32 - 1),
            Self::Quality => (0, LiveQuality::ALL.len() as i32 - 1),
            Self::Snap | Self::Reverse => (0, 1),
            // Between its neighbours, which [`Shown::setting_bounds`] says.
            Self::Pin => (0, i32::MAX),
            Self::FadeIn | Self::FadeOut => (0, length.min(i32::MAX as u64) as i32),
        }
    }

    /// A value as the row says it.
    pub fn text(self, value: i32, rate: u32) -> String {
        match self {
            Self::Snap | Self::Reverse => if value != 0 { "on" } else { "off" }.to_owned(),
            Self::Sens => format!("{value}%"),
            Self::Steps => steps_text(value),
            Self::Warp | Self::PinWarp => warp_of(value).name().to_owned(),
            Self::Fill => fill_of(value).name().to_owned(),
            Self::Quality => quality_of(value).name().to_owned(),
            Self::Gain => format!("{:+.1} dB", value as f32 / 100.0),
            Self::Pan => pan_text(value as i8),
            Self::Tune | Self::PinTune => format!("{value:+} st"),
            Self::FadeIn | Self::FadeOut => fade_text(value, rate),
            Self::Pin => tick_text(value.max(0) as u64),
        }
    }

    /// The values its picker lists, after the sample's own for a slice's setting.
    fn choices(self, rate: u32) -> Vec<i32> {
        match self {
            Self::Snap | Self::Reverse => vec![0, 1],
            Self::Sens => (0..=10).map(|at| at * 10).collect(),
            Self::Steps => vec![0, 1, 2, 4, 8, 12, 16, 24, 32, 48, 64, 128, 256],
            Self::Warp | Self::PinWarp => (0..Warp::ALL.len() as i32).collect(),
            Self::Fill => (0..Fill::ALL.len() as i32).collect(),
            Self::Quality => (0..LiveQuality::ALL.len() as i32).collect(),
            Self::Gain => (-8..=4).map(|at| at * 300).collect(),
            Self::Pan => (-5..=5).map(|at| at * 10).collect(),
            Self::Tune | Self::PinTune => (-24..=24).collect(),
            Self::FadeIn | Self::FadeOut => [0, 1, 2, 5, 10, 20, 50, 100, 200, 500]
                .into_iter()
                .map(|ms| (u64::from(rate) * ms / 1000) as i32)
                .collect(),
            // The steps around the marker's, which [`Shown::pin_choices`] lists.
            Self::Pin => Vec::new(),
        }
    }
}

/// A length in steps as the row says it, with its bars where it's a whole number of them.
fn steps_text(steps: i32) -> String {
    let bar = BAR_STEPS as i32;
    match steps {
        0 => "off".to_owned(),
        _ if steps == bar => format!("{steps}, a bar"),
        _ if steps % bar == 0 => format!("{steps}, {} bars", steps / bar),
        _ => steps.to_string(),
    }
}

/// The warp at a place in the list, or the first.
fn warp_of(value: i32) -> Warp {
    usize::try_from(value)
        .ok()
        .and_then(|at| Warp::ALL.get(at).copied())
        .unwrap_or_default()
}

/// The fill at a place in the list, or the gap.
fn fill_of(value: i32) -> Fill {
    usize::try_from(value)
        .ok()
        .and_then(|at| Fill::ALL.get(at).copied())
        .unwrap_or_default()
}

/// The spectral preset at a place in the list, or the default.
fn quality_of(value: i32) -> LiveQuality {
    usize::try_from(value)
        .ok()
        .and_then(|at| LiveQuality::ALL.get(at).copied())
        .unwrap_or_default()
}

impl Shown {
    /// How much faster than it was recorded the entry plays under `Play`'s `Tempo`, lasting so
    /// many steps at a tempo: its length over theirs.
    pub(crate) fn tempo_speed(&self, steps: u32, millibpm: u32) -> f64 {
        let rate = self.rate();
        let start = self.entry.edit.points.start.min(self.end());
        let own = (self.end() - start) as f64;
        let lasts = beat_frames(rate, millibpm) * f64::from(steps) / 4.0;
        own / lasts.max(1.0)
    }
}

/// A speed as the status line says it, as a ratio.
pub(crate) fn speed_text(speed: f64) -> String {
    format!("{speed:.3}x")
}

/// A fade as the row says it: in milliseconds below a second, and as a time from there.
fn fade_text(frames: i32, rate: u32) -> String {
    let frames = frames.max(0) as u64;
    let ms = frames as f64 * 1000.0 / f64::from(rate.max(1));
    if ms < 1000.0 {
        format!("{ms:.0} ms")
    } else {
        time(frames, rate)
    }
}

impl Shown {
    /// The slice the cursor's settings are of: the one a frame is in, or none for an entry with no
    /// slices, whose settings are its own.
    pub(crate) fn settings_slice(&self, frame: u64) -> Option<usize> {
        (!self.entry.edit.points.slices.is_empty()).then(|| self.slice_at(frame).0)
    }

    /// A setting's value as it plays, for the slice a frame is in, and whether it's the slice's
    /// own rather than the entry's.
    pub(crate) fn setting_value(&self, setting: SampleSetting, frame: u64) -> (i32, bool) {
        let play = self.entry.edit.play;
        let entry = match setting {
            SampleSetting::Snap => i32::from(play.snap_zero),
            SampleSetting::Sens => i32::from(self.entry.edit.hints.sens),
            SampleSetting::Steps => self.entry.edit.hints.length_steps().unwrap_or(0) as i32,
            SampleSetting::Warp => play.warp as i32,
            SampleSetting::Quality => play.quality.index() as i32,
            SampleSetting::Fill => play.fill.index() as i32,
            SampleSetting::Gain => (play.gain_db * 100.0).round() as i32,
            SampleSetting::Pan => 0,
            SampleSetting::Tune => i32::from(play.tune),
            SampleSetting::Reverse => i32::from(play.reverse),
            SampleSetting::FadeIn => play.fade_in.min(i32::MAX as u32) as i32,
            SampleSetting::FadeOut => play.fade_out.min(i32::MAX as u32) as i32,
            SampleSetting::Pin => self
                .pin_marker(frame)
                .map_or(0, |at| self.entry.edit.points.warps[at].tick)
                .min(i32::MAX as u64) as i32,
            SampleSetting::PinWarp | SampleSetting::PinTune => {
                return self.marker_value(setting, frame);
            }
        };
        let slice = self
            .settings_slice(frame)
            .filter(|_| !setting.is_entrys())
            .map(|number| self.entry.edit.points.slices[number].over);
        let own = slice.and_then(|over| match setting {
            SampleSetting::Snap
            | SampleSetting::Sens
            | SampleSetting::Steps
            | SampleSetting::Warp
            | SampleSetting::Quality
            | SampleSetting::Fill
            | SampleSetting::Pin
            | SampleSetting::PinWarp
            | SampleSetting::PinTune => None,
            SampleSetting::Gain => over.gain_db.map(|db| (db * 100.0).round() as i32),
            SampleSetting::Pan => over.pan.map(i32::from),
            SampleSetting::Tune => over.tune.map(i32::from),
            SampleSetting::Reverse => over.reverse.map(i32::from),
            SampleSetting::FadeIn => over.fade_in.map(|frames| frames as i32),
            SampleSetting::FadeOut => over.fade_out.map(|frames| frames as i32),
        });
        match own {
            Some(value) => (value, true),
            // With no slices, every setting is the entry's own.
            None => (entry, slice.is_none()),
        }
    }

    /// A warp marker's own warp or tune, of the one at or before a frame, and whether it's its
    /// own: if not, the sound's there, the entry's warp, and the tune of the slice the marker is in.
    fn marker_value(&self, setting: SampleSetting, frame: u64) -> (i32, bool) {
        let marker = self
            .pin_marker(frame)
            .map(|at| self.entry.edit.points.warps[at]);
        let at = marker.map_or(frame, |marker| marker.frame);
        let own = match setting {
            SampleSetting::PinWarp => marker
                .and_then(|marker| marker.warp)
                .map(|warp| warp as i32),
            _ => marker.and_then(|marker| marker.tune).map(i32::from),
        };
        let sounds = match setting {
            SampleSetting::PinWarp => self.entry.edit.play.warp as i32,
            _ => self.setting_value(SampleSetting::Tune, at).0,
        };
        own.map_or((sounds, false), |value| (value, true))
    }

    /// Whether a setting at a frame can play as the sample does, a slice's or a marker's, so its
    /// picker offers that and `x` puts it back to it.
    pub(crate) fn inherits(&self, setting: SampleSetting, frame: u64) -> bool {
        if setting.is_markers() {
            return self.pin_marker(frame).is_some();
        }
        !setting.is_entrys() && self.settings_slice(frame).is_some()
    }

    /// The entry with a setting changed for the slice a frame is in, or the entry's own with no
    /// slices. None puts a slice's back as the entry's, and an entry's to its default.
    fn with_setting(&self, setting: SampleSetting, frame: u64, value: Option<i32>) -> BankEntry {
        // A marker's own warp or tune: none plays it as the sound.
        if setting.is_markers() {
            let mut entry = self.entry.clone();
            if let Some(at) = self.pin_marker(frame) {
                let marker = &mut entry.edit.points.warps[at];
                match setting {
                    SampleSetting::PinWarp => marker.warp = value.map(warp_of),
                    _ => {
                        marker.tune = value.map(|tune| {
                            tune.clamp(-i32::from(MAX_TUNE), i32::from(MAX_TUNE)) as i8
                        });
                    }
                }
            }
            return entry;
        }
        // A marker's step: none puts it back on its nearest step.
        if setting == SampleSetting::Pin {
            return match self.pin_marker(frame) {
                Some(at) => self.with_pin(at, value.map(|tick| tick.max(0) as u64)),
                None => self.entry.clone(),
            };
        }
        let mut entry = self.entry.clone();
        let slice = self.settings_slice(frame);
        let play = &mut entry.edit.play;
        match (setting, slice) {
            (SampleSetting::Snap, _) => play.snap_zero = value.unwrap_or(0) != 0,
            (SampleSetting::Sens, _) => {
                let sens = value.map_or(Hints::default().sens, |sens| sens as u8);
                entry.edit.hints.sens = sens.min(MOST_SENS);
            }
            (SampleSetting::Steps, _) => {
                let steps = value.filter(|steps| *steps > 0).map(|steps| steps as u32);
                entry.edit.hints.set_length_steps(steps);
            }
            (SampleSetting::Warp, _) => play.warp = value.map_or_else(Warp::default, warp_of),
            (SampleSetting::Quality, _) => {
                play.quality = value.map_or_else(LiveQuality::default, quality_of);
            }
            (SampleSetting::Fill, _) => play.fill = value.map_or_else(Fill::default, fill_of),
            (_, Some(number)) => {
                let over = &mut entry.edit.points.slices[number].over;
                match setting {
                    SampleSetting::Snap
                    | SampleSetting::Sens
                    | SampleSetting::Steps
                    | SampleSetting::Warp
                    | SampleSetting::Quality
                    | SampleSetting::Fill
                    | SampleSetting::Pin
                    | SampleSetting::PinWarp
                    | SampleSetting::PinTune => {}
                    SampleSetting::Gain => over.gain_db = value.map(|at| at as f32 / 100.0),
                    SampleSetting::Pan => over.pan = value.map(|pan| pan as i8),
                    SampleSetting::Tune => over.tune = value.map(|tune| tune as i8),
                    SampleSetting::Reverse => over.reverse = value.map(|on| on != 0),
                    SampleSetting::FadeIn => over.fade_in = value.map(|frames| frames as u32),
                    SampleSetting::FadeOut => over.fade_out = value.map(|frames| frames as u32),
                }
            }
            (_, None) => {
                let value = value.unwrap_or(0);
                match setting {
                    SampleSetting::Snap
                    | SampleSetting::Sens
                    | SampleSetting::Steps
                    | SampleSetting::Warp
                    | SampleSetting::Quality
                    | SampleSetting::Fill
                    | SampleSetting::Pin
                    | SampleSetting::PinWarp
                    | SampleSetting::PinTune
                    | SampleSetting::Pan => {}
                    SampleSetting::Gain => play.gain_db = value as f32 / 100.0,
                    SampleSetting::Tune => play.tune = value as i8,
                    SampleSetting::Reverse => play.reverse = value != 0,
                    SampleSetting::FadeIn => play.fade_in = value as u32,
                    SampleSetting::FadeOut => play.fade_out = value as u32,
                }
            }
        }
        entry
    }

    /// The lowest and highest a setting goes at a frame: for `Pin`, between the markers either
    /// side of the one at or before it, and for the rest their own range in a file this long.
    pub(crate) fn setting_bounds(&self, setting: SampleSetting, frame: u64) -> (i32, i32) {
        match (setting, self.pin_marker(frame), self.steps()) {
            (SampleSetting::Pin, Some(at), Some(steps)) => {
                let ticks = self.entry.edit.points.warp_ticks(at, steps);
                let clamp = |tick: u64| tick.min(i32::MAX as u64) as i32;
                (clamp(*ticks.start()), clamp(*ticks.end()))
            }
            _ => setting.range(self.length()),
        }
    }

    /// The steps `Pin`'s picker lists for the marker at or before a frame: those within four
    /// either side of its own nearest, that it can go to.
    fn pin_choices(&self, frame: u64) -> Vec<i32> {
        let (low, high) = self.setting_bounds(SampleSetting::Pin, frame);
        let (value, _) = self.setting_value(SampleSetting::Pin, frame);
        let step = STEP_TICKS as i32;
        let nearest = (value + step / 2) / step;
        (nearest - 4..=nearest + 4)
            .map(|at| at * step)
            .filter(|tick| (low..=high).contains(tick))
            .collect()
    }

    /// The settings the rows have for the slice a frame is in.
    pub fn settings(&self) -> Vec<SampleSetting> {
        SampleSetting::ALL
            .into_iter()
            .filter(|setting| setting.exists_on(self))
            .collect()
    }
}

impl SamplePage {
    /// Put a setting's value in, for the slice under the cursor, as one undo step, and say what it
    /// is now.
    pub(crate) fn put_setting(
        &self,
        shown: &Shown,
        setting: SampleSetting,
        value: Option<i32>,
        services: &mut Services,
    ) {
        let cursor = self.cursor;
        let entry = shown.with_setting(setting, cursor, value);
        if entry == shown.entry {
            let inherits = value.is_none() && shown.inherits(setting, cursor);
            services.status = if inherits {
                format!("{} already plays as the sample's", setting.name())
            } else {
                format!("{} is already that", setting.name())
            };
            return;
        }
        let number = shown.number;
        services.apply(&Action::SetBankEntry {
            number,
            entry: Some(entry),
        });
        let Ok(now) = self.shown(services) else {
            return;
        };
        let (value, own) = now.setting_value(setting, cursor);
        let text = setting.text(value, now.rate());
        let whose = match now.settings_slice(cursor) {
            _ if setting.is_markers() => match now.pin_marker(cursor) {
                Some(at) => format!(
                    "The marker on {}'s ",
                    tick_text(now.entry.edit.points.warps[at].tick)
                ),
                None => String::new(),
            },
            _ if setting.is_entrys() => String::new(),
            Some(slice) => format!("Slice {slice:02X} "),
            None => format!("{} ", now.entry.title()),
        };
        let name = setting.name();
        let name = match setting {
            SampleSetting::PinWarp => "warp",
            SampleSetting::PinTune => "tune",
            _ => name,
        };
        let name = if whose.is_empty() {
            name.to_owned()
        } else {
            name.to_lowercase()
        };
        let inherited = if own { "" } else { ", as the sample" };
        let found = match setting {
            SampleSetting::Sens => {
                let count = now.onsets().len();
                let sounds = if count == 1 { "sound" } else { "sounds" };
                format!(", finding {count} {sounds}")
            }
            SampleSetting::Steps if value > 0 => {
                let millibpm = services.song().millibpm;
                let speed = now.tempo_speed(value as u32, millibpm);
                format!(
                    ", playing at {} on Play's Tempo at {} BPM",
                    speed_text(speed),
                    format_bpm(millibpm)
                )
            }
            _ => String::new(),
        };
        services.status = format!("{whose}{name} {text}{inherited}{found}: u to undo");
    }

    /// `=` `-` `+` `_` on the settings rows, `>` `<` for the gain: a setting up or down a small or
    /// a large step, `times` over, from what it plays as.
    pub(crate) fn change_setting(
        &self,
        shown: &Shown,
        setting: SampleSetting,
        up: bool,
        large: bool,
        times: u64,
        services: &mut Services,
    ) {
        if !setting.exists_on(shown) {
            services.status = format!("{} is a slice's: slice the sample first", setting.name());
            return;
        }
        let (value, _) = shown.setting_value(setting, self.cursor);
        let (small, big) = setting.steps(shown.rate());
        let step = if large { big } else { small };
        let by = i64::from(step) * times.min(1000) as i64;
        let (low, high) = shown.setting_bounds(setting, self.cursor);
        let to = if up {
            i64::from(value) + by
        } else {
            i64::from(value) - by
        };
        let to = to.clamp(i64::from(low), i64::from(high)) as i32;
        self.put_setting(shown, setting, Some(to), services);
    }

    /// The places of the settings row's setting for the mouse wheel, where it's off and on or
    /// `Warp`'s list.
    pub(crate) fn wheel_places(&self, services: &Services) -> Option<Places> {
        let setting = self.setting?;
        if !matches!(
            setting,
            SampleSetting::Snap
                | SampleSetting::Reverse
                | SampleSetting::Warp
                | SampleSetting::Quality
                | SampleSetting::Fill
                | SampleSetting::PinWarp
        ) {
            return None;
        }
        let shown = self.shown(services).ok()?;
        let (value, _) = shown.setting_value(setting, self.cursor);
        let (low, high) = shown.setting_bounds(setting, self.cursor);
        Some(Places {
            up: value < high,
            down: value > low,
        })
    }

    /// `x` on the settings rows: a slice's setting back to the entry's, or the entry's to its
    /// default.
    pub(crate) fn reset_setting(
        &self,
        shown: &Shown,
        setting: SampleSetting,
        services: &mut Services,
    ) {
        self.put_setting(shown, setting, None, services);
    }

    /// `~`: the slice under the cursor, or the entry with no slices, played the other way.
    pub(crate) fn reverse_here(&self, shown: &Shown, services: &mut Services) {
        let (value, _) = shown.setting_value(SampleSetting::Reverse, self.cursor);
        let reversed = Some(1 - value.clamp(0, 1));
        self.put_setting(shown, SampleSetting::Reverse, reversed, services);
    }

    /// `K` on the waveform: the settings, each with its value, to choose one to change on the
    /// rows, and the stretch and shift after them, which open their strip, as a picker for the
    /// program to open.
    pub(crate) fn settings_picker(&self, shown: &Shown) -> Picker {
        let cursor = self.cursor;
        let items = shown
            .settings()
            .into_iter()
            .map(|setting| {
                let (value, own) = shown.setting_value(setting, cursor);
                let inherited = if own { "" } else { ", as the sample" };
                Item::new(
                    format!(
                        "{:<9}{}{inherited}",
                        setting.name(),
                        setting.text(value, shown.rate())
                    ),
                    Pick::SampleSetting(setting),
                )
                .meaning(setting.meaning())
            })
            .chain(stretch_items(shown))
            .collect();
        let at = self
            .setting
            .and_then(|setting| shown.settings().iter().position(|has| *has == setting));
        Picker::new("Sample settings", items).opened_on(at.or(Some(0)))
    }

    /// A setting chosen from `K` on the waveform: the focus goes to it on the rows.
    /// The status line says `SETTINGS` while it's there, and how to change it under that.
    pub(crate) fn pick_setting(&mut self, setting: SampleSetting, services: &mut Services) {
        self.setting = Some(setting);
        services.status.clear();
    }

    /// `K` on the settings rows: the setting's values, and the sample's own first for a slice's,
    /// as a picker for the program to open. Each length says how fast it plays at a tempo, in
    /// thousandths of a beat a minute.
    pub(crate) fn values_picker(
        &self,
        shown: &Shown,
        setting: SampleSetting,
        millibpm: u32,
    ) -> Picker {
        let cursor = self.cursor;
        let rate = shown.rate();
        let (current, own) = shown.setting_value(setting, cursor);
        let inherits = shown.inherits(setting, cursor);
        let mut items = Vec::new();
        if inherits {
            let (entry, _) = Shown {
                entry: shown.with_setting(setting, cursor, None),
                ..shown.clone()
            }
            .setting_value(setting, cursor);
            items.push(
                Item::new(
                    format!("As the sample, {}", setting.text(entry, rate)),
                    Pick::SampleValue {
                        setting,
                        value: None,
                    },
                )
                .meaning("Play as the sample does"),
            );
        }
        let first = items.len();
        let choices = match setting {
            SampleSetting::Pin => shown.pin_choices(cursor),
            _ => setting.choices(rate),
        };
        items.extend(choices.iter().map(|value| {
            // Each length says how fast it would play at the song's tempo, so the one nearest its
            // own speed can be seen.
            let text = match setting {
                SampleSetting::Steps if *value > 0 => format!(
                    "{:<14}{}",
                    setting.text(*value, rate),
                    speed_text(shown.tempo_speed(*value as u32, millibpm))
                ),
                _ => setting.text(*value, rate),
            };
            Item::new(
                text,
                Pick::SampleValue {
                    setting,
                    value: Some(*value),
                },
            )
        }));
        let at = if own || !inherits {
            choices
                .iter()
                .position(|value| *value == current)
                .map(|at| first + at)
        } else {
            Some(0)
        };
        Picker::new("Sample setting", items).opened_on(at)
    }

    /// `h` and `l` on the rows: the setting before or after, stopping at either end.
    pub(crate) fn move_setting(
        &mut self,
        shown: &Shown,
        later: bool,
        times: usize,
        services: &mut Services,
    ) {
        let settings = shown.settings();
        let Some(here) = self
            .setting
            .and_then(|setting| settings.iter().position(|has| *has == setting))
        else {
            self.setting = settings.first().copied();
            return;
        };
        let to = if later {
            here.saturating_add(times).min(settings.len() - 1)
        } else {
            here.saturating_sub(times)
        };
        // At either end it says so, so `h` and `l` there don't seem to do nothing.
        if to == here {
            let end = if later { "last" } else { "first" };
            services.status = format!(
                "{} is the {end} setting. Esc goes back to the waveform, where h and l move",
                settings[here].name()
            );
        }
        self.setting = Some(settings[to]);
    }
}

/// The stretch and shift, as `K` on the waveform lists them after the settings: each opens the
/// strip of both on itself.
fn stretch_items(shown: &Shown) -> Vec<Item> {
    let strip = StretchStrip {
        number: shown.number,
        spec: StretchSpec::of(&shown.entry.edit.recipe),
        focus: 0,
        hear_when_in: false,
    };
    [StretchField::Stretch, StretchField::Shift]
        .into_iter()
        .map(|field| {
            let (name, value) = strip.field_text(field, None);
            Item::new(format!("{name:<9}{value}"), Pick::StretchStrip(field))
                .meaning(field.meaning())
        })
        .collect()
}
