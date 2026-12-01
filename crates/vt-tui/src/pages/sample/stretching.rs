//! The sample's stretch and shift, a strip of their settings under the waveform, where the
//! freeze's strip goes: `Stretch`, how fast it plays, at a speed or fitted to the song's tempo,
//! `Shift`, `Cents` and `Formant`, its pitch, and `Quality`, how carefully Signalsmith Stretch
//! works. Both are recipe steps rendered into the render cache (#284), with nothing written over
//! the file, a stretch scaling every point with the sound.
//!
//! `K` on the waveform lists `Stretch` and `Shift` after the sample's settings, and `:stretch`
//! and `:shift` with nothing after them open it too. On the strip `h` and `l` go along its
//! settings, `=` `-` `+` `_` change one, `K` lists its values, `x` puts it back, `;` hears it from
//! the cursor, rendered on the render thread and kept in the cache, `Enter` keeps it as one undo
//! step, and `Esc` leaves it as it was.

use vt_model::action::Action;
use vt_model::bank::BankEntry;
use vt_model::playable::{Playable, Span};
use vt_model::recipe::{
    FASTEST, Fit, MAX_CENTS, MAX_SHIFT, Quality, RenderKey, SAME_SPEED, SLOWEST, StretchSpec,
    StretchTo,
};

use crate::input::bindings::Cmd;
use crate::overlays::picker::{Item, Pick, Picker};
use crate::pages::Outcome;
use crate::pages::sample::settings::speed_text;
use crate::pages::sample::{SamplePage, Shown};
use crate::services::rendering::stretch_said;
use crate::services::{Momentary, Services};
use vt_model::selection::Motion;

/// The value `Stretch` takes for the song's tempo, below every speed.
pub const TEMPO: i32 = 0;

/// One of the strip's settings, which the focus goes along.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StretchField {
    /// How fast it plays, in thousandths of its own speed, or [`TEMPO`].
    Stretch,
    /// How far its pitch moves, in semitones.
    Shift,
    /// And in cents.
    Cents,
    /// Whether a shift keeps the formants where they were.
    Formant,
    /// How carefully it's stretched, a place in [`Quality::ALL`].
    Quality,
}

impl StretchField {
    pub const ALL: [Self; 5] = [
        Self::Stretch,
        Self::Shift,
        Self::Cents,
        Self::Formant,
        Self::Quality,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Stretch => "Stretch",
            Self::Shift => "Shift",
            Self::Cents => "Cents",
            Self::Formant => "Formant",
            Self::Quality => "Quality",
        }
    }

    /// What it means, for the lists.
    pub fn meaning(self) -> &'static str {
        match self {
            Self::Stretch => "How fast it plays at the same pitch: a speed, or fitted to the tempo",
            Self::Shift => "How far its pitch moves at the same length, in semitones",
            Self::Cents => "How far its pitch moves at the same length, in cents",
            Self::Formant => "Keep a voice's formants where they were as its pitch moves",
            Self::Quality => "How carefully it's stretched and shifted: Fast, Normal or High",
        }
    }

    /// The values its list offers.
    fn choices(self) -> Vec<i32> {
        match self {
            Self::Stretch => vec![
                i32::from(SAME_SPEED),
                TEMPO,
                250,
                333,
                500,
                667,
                750,
                800,
                900,
                1100,
                1250,
                1333,
                1500,
                2000,
                3000,
                4000,
            ],
            Self::Shift => (-24..=24).collect(),
            Self::Cents => (-10..=10).map(|at| at * 5).collect(),
            Self::Formant => vec![0, 1],
            Self::Quality => (0..Quality::ALL.len() as i32).collect(),
        }
    }
}

/// A speed in thousandths as the strip says it: `off` at its own speed.
fn speed_said(speed: i32) -> String {
    match speed {
        _ if speed == i32::from(SAME_SPEED) => "off".to_owned(),
        _ => speed_text(f64::from(speed) / f64::from(SAME_SPEED)),
    }
}

/// The strip of the sample's stretch and shift, open under the waveform until `Enter` keeps it
/// or `Esc` leaves it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StretchStrip {
    /// The bank entry it changes.
    pub number: u8,
    pub spec: StretchSpec,
    /// The setting the focus is on, by its place in [`StretchField::ALL`].
    pub focus: usize,
    /// Whether `;` is waiting for the render, to play it once it's in.
    pub hear_when_in: bool,
}

impl StretchStrip {
    /// The setting the focus is on.
    pub fn focused(&self) -> StretchField {
        StretchField::ALL[self.focus.min(StretchField::ALL.len() - 1)]
    }

    /// The entry with its stretch and shift as the strip has them, as `Enter` keeps it and `;`
    /// hears it.
    pub fn entry(&self, shown: &Shown) -> BankEntry {
        let mut entry = shown.entry.clone();
        entry.edit.recipe = self.spec.applied(&entry.edit.recipe);
        entry
    }

    /// A setting's value, as its list and `=` and `-` go through them.
    pub fn value(&self, field: StretchField) -> i32 {
        let spec = &self.spec;
        match field {
            StretchField::Stretch => match spec.to {
                None => i32::from(SAME_SPEED),
                Some(StretchTo::Tempo) => TEMPO,
                Some(StretchTo::Speed(speed)) => i32::from(speed),
            },
            StretchField::Shift => i32::from(spec.semitones),
            StretchField::Cents => i32::from(spec.cents),
            StretchField::Formant => i32::from(spec.formant),
            StretchField::Quality => Quality::ALL
                .iter()
                .position(|quality| *quality == spec.quality)
                .unwrap_or(1) as i32,
        }
    }

    /// Put a setting's value in, kept within its range.
    pub fn set(&mut self, field: StretchField, value: i32) {
        let spec = &mut self.spec;
        match field {
            StretchField::Stretch => {
                spec.to = match value {
                    TEMPO => Some(StretchTo::Tempo),
                    speed => {
                        let speed = speed.clamp(i32::from(SLOWEST), i32::from(FASTEST)) as u16;
                        (speed != SAME_SPEED).then_some(StretchTo::Speed(speed))
                    }
                }
            }
            StretchField::Shift => {
                spec.semitones = value.clamp(-i32::from(MAX_SHIFT), i32::from(MAX_SHIFT)) as i8;
            }
            StretchField::Cents => {
                spec.cents = value.clamp(-i32::from(MAX_CENTS), i32::from(MAX_CENTS)) as i8;
            }
            StretchField::Formant => spec.formant = value != 0,
            StretchField::Quality => {
                let at = value.clamp(0, Quality::ALL.len() as i32 - 1) as usize;
                spec.quality = Quality::ALL[at];
            }
        }
    }

    /// A value of a setting as the strip says it, a stretch to the tempo with the speed that
    /// fits it at `fit`'s tempo.
    pub fn text(field: StretchField, value: i32, fit: Option<&Fit>) -> String {
        match field {
            StretchField::Stretch if value == TEMPO => {
                let speed = fit
                    .map(|fit| {
                        let to = StretchSpec {
                            to: Some(StretchTo::Tempo),
                            ..StretchSpec::default()
                        };
                        1.0 / to.applied(&Default::default()).scale(fit)
                    })
                    .map(|speed| format!(", {}", speed_text(speed)))
                    .unwrap_or_default();
                format!("tempo{speed}")
            }
            StretchField::Stretch => speed_said(value),
            StretchField::Shift if value == 0 => "off".to_owned(),
            StretchField::Shift => format!("{value:+} st"),
            StretchField::Cents => format!("{value:+} c"),
            StretchField::Formant => if value != 0 { "kept" } else { "off" }.to_owned(),
            StretchField::Quality => {
                let at = value.clamp(0, Quality::ALL.len() as i32 - 1) as usize;
                Quality::ALL[at].name().to_owned()
            }
        }
    }

    /// The setting the focus is on, its name and its value as the strip shows it.
    pub fn field_text(&self, field: StretchField, fit: Option<&Fit>) -> (String, String) {
        (
            field.name().to_owned(),
            Self::text(field, self.value(field), fit),
        )
    }

    /// Change the setting the focus is on, a step or a jump up or down, `times` over. From the
    /// tempo, `Stretch` changes from the speed that fits it.
    fn change(&mut self, up: bool, large: bool, times: u64, fit: &Fit) {
        let field = self.focused();
        let (small, big) = match field {
            StretchField::Stretch => (10, 100),
            StretchField::Shift => (1, 12),
            StretchField::Cents => (1, 10),
            StretchField::Formant | StretchField::Quality => (1, 1),
        };
        let mut now = i64::from(self.value(field));
        if field == StretchField::Stretch && now == i64::from(TEMPO) {
            let speed = 1.0 / self.spec.applied(&Default::default()).scale(fit);
            now = (speed * f64::from(SAME_SPEED)).round() as i64;
        }
        let by = i64::from(if large { big } else { small }) * times.min(1000) as i64;
        let to = if up { now + by } else { now - by };
        let to = match field {
            // Never down to the tempo: that's chosen from the list.
            StretchField::Stretch => to.clamp(i64::from(SLOWEST), i64::from(FASTEST)),
            _ => to.clamp(i64::from(i32::MIN), i64::from(i32::MAX)),
        };
        self.set(field, to as i32);
    }

    /// Put the setting the focus is on back as it starts.
    fn reset(&mut self) {
        let field = self.focused();
        let start = match field {
            StretchField::Stretch => i32::from(SAME_SPEED),
            StretchField::Quality => 1,
            StretchField::Shift | StretchField::Cents | StretchField::Formant => 0,
        };
        self.set(field, start);
    }
}

/// What a stretch of the entry shown to the song's tempo is fitted by.
pub(crate) fn fit_of(shown: &Shown, services: &Services) -> Fit {
    Fit::of(
        &shown.entry.edit,
        services.song().millibpm,
        shown.rate(),
        shown.length(),
    )
}

impl SamplePage {
    /// Open the strip of the sample's stretch and shift as they are, the focus on one of them,
    /// its render asked for at once.
    pub(crate) fn open_stretch(
        &mut self,
        field: StretchField,
        shown: &Shown,
        services: &mut Services,
    ) {
        self.end_selection();
        self.setting = None;
        self.freeze = None;
        let focus = StretchField::ALL
            .iter()
            .position(|has| *has == field)
            .unwrap_or(0);
        self.stretch = Some(StretchStrip {
            number: shown.number,
            spec: StretchSpec::of(&shown.entry.edit.recipe),
            focus,
            hear_when_in: false,
        });
        self.render_stretch(shown, services);
        services.status.clear();
    }

    /// The strip's keys, while it's open, or none for a key it leaves to the page.
    pub(crate) fn stretch_key(
        &mut self,
        cmd: Cmd,
        times: u64,
        shown: &Shown,
        services: &mut Services,
    ) -> Option<Outcome> {
        let fit = fit_of(shown, services);
        let strip = self.stretch.as_mut()?;
        let last = StretchField::ALL.len() - 1;
        match cmd {
            Cmd::Move(Motion::Left) => strip.focus = strip.focus.saturating_sub(times as usize),
            Cmd::Move(Motion::Right) => {
                strip.focus = strip.focus.saturating_add(times as usize).min(last);
            }
            Cmd::Move(Motion::RowStart) => strip.focus = 0,
            Cmd::Move(Motion::RowEnd) => strip.focus = last,
            Cmd::Increase | Cmd::Decrease | Cmd::IncreaseLarge | Cmd::DecreaseLarge => {
                let up = matches!(cmd, Cmd::Increase | Cmd::IncreaseLarge);
                let large = matches!(cmd, Cmd::IncreaseLarge | Cmd::DecreaseLarge);
                strip.change(up, large, times, &fit);
                self.render_stretch(shown, services);
            }
            Cmd::ClearField => {
                strip.reset();
                self.render_stretch(shown, services);
            }
            Cmd::Sample(super::SampleKey::Split) => self.keep_stretch(shown, services),
            Cmd::PickValue => {
                return Some(Outcome::Open(Box::new(stretch_values(strip, &fit))));
            }
            // `;` plays it, which the page's key does as it holds what it starts.
            Cmd::Audition => return Some(Outcome::Passed),
            _ => return None,
        }
        Some(Outcome::Done)
    }

    /// A value chosen from the strip's `K`.
    pub(crate) fn pick_stretch_value(
        &mut self,
        field: StretchField,
        value: i32,
        shown: &Shown,
        services: &mut Services,
    ) {
        if self.stretch.is_none() {
            self.open_stretch(field, shown, services);
        }
        if let Some(strip) = self.stretch.as_mut() {
            strip.set(field, value);
        }
        self.render_stretch(shown, services);
    }

    /// Ask for the strip's render, which `;` plays and `Enter` keeps, so it's on its way before
    /// it's wanted. None if it renders nothing, the sample at its own speed and pitch.
    fn render_stretch(&mut self, shown: &Shown, services: &mut Services) -> Option<RenderKey> {
        let entry = self.stretch.as_ref()?.entry(shown);
        services.preview_render(shown.number, &entry)
    }

    /// `;` on the strip: the sample stretched and shifted from the cursor, from the render, or
    /// once it's in if it's still on its way. With nothing to render, the sample as it is.
    pub(crate) fn hear_stretch(
        &mut self,
        shown: &Shown,
        services: &mut Services,
    ) -> Option<Momentary> {
        let entry = self.stretch.as_ref()?.entry(shown);
        let Some(key) = self.render_stretch(shown, services) else {
            return self.play_stretch(shown, &entry, None, services);
        };
        if services.samples.render(key).is_some() {
            return self.play_stretch(shown, &entry, Some(key), services);
        }
        if let Some(strip) = self.stretch.as_mut() {
            strip.hear_when_in = true;
        }
        services.status = "Rendering it to hear…".to_owned();
        None
    }

    /// Play the strip's render once it's in, if `;` asked for it before it was: each frame, as
    /// the program takes in renders.
    pub(crate) fn hear_stretch_when_in(&mut self, shown: &Shown, services: &mut Services) {
        let Some(strip) = self.stretch.as_mut().filter(|strip| strip.hear_when_in) else {
            return;
        };
        let entry = strip.entry(shown);
        let Some(key) = vt_engine::published::render_key(services.song(), shown.number, &entry)
        else {
            strip.hear_when_in = false;
            return;
        };
        if services.samples.render(key).is_some() {
            strip.hear_when_in = false;
            services.status.clear();
            self.play_stretch(shown, &entry, Some(key), services);
        }
    }

    /// Play an entry as the strip would have it, from the cursor to its end, at its gain and tune.
    fn play_stretch(
        &mut self,
        shown: &Shown,
        entry: &BankEntry,
        key: Option<RenderKey>,
        services: &mut Services,
    ) -> Option<Momentary> {
        let playable = Playable::rendered(entry, &services.samples, key, None)?;
        let rates = services.samples.rates(playable.sample);
        let whole = playable.whole;
        let from = rates.loaded_frame(self.cursor).min(whole.frames);
        let span = Span {
            start: from,
            end: if from < whole.end {
                whole.end
            } else {
                whole.frames
            },
            loop_: None,
            reverse: false,
            fade_in: 0,
            pan: [1.0, 1.0],
            ..whole
        };
        self.hear(shown, &playable, span, services)
    }

    /// `Enter` on the strip: the stretch and shift kept, as one undo step. Its render is the one
    /// `;` played, if it's in, so it plays at once.
    fn keep_stretch(&mut self, shown: &Shown, services: &mut Services) {
        let Some(strip) = self.stretch.take() else {
            return;
        };
        let entry = strip.entry(shown);
        if entry == shown.entry {
            services.status = "The stretch and shift are as they were".to_owned();
            return;
        }
        services.apply(&Action::SetBankEntry {
            number: shown.number,
            entry: Some(entry),
        });
        let fit = fit_of(shown, services);
        services.status = format!(
            "Sample {:02X} {}: u takes it back",
            shown.number,
            stretch_said(&strip.spec, &fit, services.song().millibpm)
        );
    }
}

/// The strip's `K`: the focused setting's values, the one it has first in view.
fn stretch_values(strip: &StretchStrip, fit: &Fit) -> Picker {
    let field = strip.focused();
    let now = strip.value(field);
    let choices = field.choices();
    let items = choices
        .iter()
        .map(|value| {
            Item::new(
                StretchStrip::text(field, *value, Some(fit)),
                Pick::StretchValue {
                    field,
                    value: *value,
                },
            )
        })
        .collect();
    let at = choices.iter().position(|value| *value == now);
    Picker::new(field.name(), items).opened_on(at.or(Some(0)))
}
