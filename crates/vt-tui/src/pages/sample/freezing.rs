//! `!` on the sample page, Vim's filter through a program: a region of the sample through a chain
//! of slot effects, as a freeze step of its recipe (decision 490), rendered into the render cache
//! with nothing written over the file (decision 492).
//!
//! `!` over a selection, or then a motion, `!!` for the slice or `!'a` up to the slice `a` names,
//! lists the chains to run it through, as `K` lists a slot's effects: the cursor's track's slots
//! together, or any one effect as a slot starts it. A strip of the chain's settings follows, where
//! the settings rows are: `Reverse`, `Off`, `Sound`, the region turned round before the chain, or
//! `Effect`, turned round, through the chain and back, the classic reverse reverb (decision 497),
//! its `Tail`, and each effect's settings. `;` hears it, rendered on the render thread and
//! kept in the cache, so `Enter` keeps the step at once, the same render, as one undo step. `g d`
//! on a frozen region opens its step on the strip again, `g x` takes it away, and `.` freezes the
//! same stretch from the cursor through the same chain.

use std::ops::Range;

use vt_model::action::Action;
use vt_model::bank::BankEntry;
use vt_model::insert::{Insert, MAX_PARAMS};
use vt_model::playable::{Playable, Span};
use vt_model::recipe::{
    DEFAULT_TAIL_MS, FrameRange, MAX_TAIL_MS, RenderKey, Reverse, Step, tail_frames,
};

use crate::input::bindings::Cmd;
use crate::overlays::picker::{Item, Pick, Picker};
use crate::pages::Outcome;
use crate::pages::sample::cutting::{Reach, TimelineChange};
use crate::pages::sample::draw::time;
use crate::pages::sample::{SamplePage, Shown};
use crate::services::{Momentary, Services};
use vt_model::selection::Motion;

/// How much `=` and `-` change the tail by, and `+` and `_`, in ms.
const TAIL_STEP_MS: u32 = 50;
const TAIL_JUMP_MS: u32 = 500;

/// How much `+` and `_` change an effect's setting by, against `=` and `-`'s one: a sixteenth of
/// `00` to `FF`, one hex digit's step, as the FX page's do.
const PARAM_JUMP: u8 = 0x10;

/// A chain to freeze through, as `!`'s list offers them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChainChoice {
    /// The cursor's track's slots that hold an effect, in order, as they're set.
    TrackSlots,
    /// One effect, as a slot starts it, by its place in [`Insert::ALL`].
    Effect(usize),
    // Effect presets (#157) are listed after these once they come, as a third kind of choice.
}

/// What a freeze runs through and how, apart from its region: what `.` freezes again with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FreezeSpec {
    pub chain: Vec<Insert>,
    pub tail_ms: u32,
    pub reverse: Reverse,
}

impl FreezeSpec {
    /// The step it makes over a region.
    pub fn step(&self, range: Option<FrameRange>) -> Step {
        Step::Freeze {
            chain: self.chain.clone(),
            range,
            tail_ms: self.tail_ms,
            reverse: self.reverse,
        }
    }

    /// A step's, if it's a freeze, or an empty chain's if it isn't.
    fn of(step: &Step) -> Self {
        match step {
            Step::Freeze {
                chain,
                tail_ms,
                reverse,
                ..
            } => Self {
                chain: chain.clone(),
                tail_ms: *tail_ms,
                reverse: *reverse,
            },
            Step::Stretch { .. } | Step::Shift { .. } => Self {
                chain: Vec::new(),
                tail_ms: DEFAULT_TAIL_MS,
                reverse: Reverse::Off,
            },
        }
    }

    /// Its effects' names, joined as the sound goes through them.
    pub fn names(&self) -> String {
        let names: Vec<&str> = self
            .chain
            .iter()
            .filter(|insert| **insert != Insert::Empty)
            .map(|insert| insert.name())
            .collect();
        match names.is_empty() {
            true => "nothing".to_owned(),
            false => names.join(" › "),
        }
    }
}

/// One of the strip's settings, which the focus goes along.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StripField {
    /// What's turned round: nothing, the sound before the chain, or the effect (decision 497).
    Reverse,
    /// How long the chain rings on after it.
    Tail,
    /// One of an effect's settings, by its slot in the chain and its place among those it has.
    Param { slot: usize, param: usize },
}

/// The strip of a freeze's settings, open under the waveform from `!`'s pick or `g d` until
/// `Enter` keeps it or `Esc` leaves it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FreezeStrip {
    /// The bank entry it freezes.
    pub number: u8,
    /// The step it changes, by its place in the recipe, when `g d` opened one already made, or
    /// none for a new one.
    pub editing: Option<usize>,
    /// The frames it runs through the chain, at the file's own rate, or none for all of them.
    pub range: Option<FrameRange>,
    pub spec: FreezeSpec,
    /// How far the region reached, for `.`.
    pub reach: Reach,
    /// The setting the focus is on, by its place in [`FreezeStrip::fields`].
    pub focus: usize,
    /// Whether `;` is waiting for the render, to play it once it's in.
    pub hear_when_in: bool,
}

impl FreezeStrip {
    /// Its settings, in the order the focus goes along them: `Reverse`, `Tail`, then each
    /// effect's, slot by slot.
    pub fn fields(&self) -> Vec<StripField> {
        let mut fields = vec![StripField::Reverse, StripField::Tail];
        for (slot, insert) in self.spec.chain.iter().enumerate() {
            let count = insert.params().len().min(MAX_PARAMS);
            fields.extend((0..count).map(|param| StripField::Param { slot, param }));
        }
        fields
    }

    /// The setting the focus is on.
    pub fn focused(&self) -> StripField {
        let fields = self.fields();
        fields[self.focus.min(fields.len() - 1)]
    }

    /// The step it makes.
    pub fn step(&self) -> Step {
        self.spec.step(self.range)
    }

    /// The entry with its step, made or changed, as `Enter` keeps it and `;` hears it.
    pub fn entry(&self, shown: &Shown) -> BankEntry {
        let mut entry = shown.entry.clone();
        let steps = &mut entry.edit.recipe.steps;
        match self.editing.filter(|at| *at < steps.len()) {
            Some(at) => steps[at] = self.step(),
            None => steps.push(self.step()),
        }
        entry
    }

    /// A setting's name and its value as the strip shows it.
    pub fn field_text(&self, field: StripField) -> (String, String) {
        match field {
            StripField::Reverse => ("Reverse".to_owned(), self.spec.reverse.name().to_owned()),
            StripField::Tail => ("Tail".to_owned(), format!("{} ms", self.spec.tail_ms)),
            StripField::Param { slot, param } => {
                let insert = self.spec.chain[slot];
                let Some(entry) = insert.params().get(param) else {
                    return (String::new(), String::new());
                };
                let shown = entry
                    .described()
                    .shown(i32::from(insert.value(param)), None);
                let value = if shown.text.is_empty() {
                    shown.cell
                } else {
                    shown.text
                };
                (entry.name.to_owned(), value)
            }
        }
    }

    /// Change the setting the focus is on, a step or a jump up or down, `times` over.
    fn change(&mut self, up: bool, large: bool, times: u64) {
        match self.focused() {
            StripField::Reverse => {
                let at = Reverse::ALL
                    .iter()
                    .position(|reverse| *reverse == self.spec.reverse)
                    .unwrap_or(0);
                let by = times.min(Reverse::ALL.len() as u64) as usize;
                let to = if up {
                    (at + by).min(Reverse::ALL.len() - 1)
                } else {
                    at.saturating_sub(by)
                };
                self.spec.reverse = Reverse::ALL[to];
            }
            StripField::Tail => {
                let by = if large { TAIL_JUMP_MS } else { TAIL_STEP_MS };
                let by = by.saturating_mul(times.min(u64::from(u32::MAX)) as u32);
                self.spec.tail_ms = if up {
                    self.spec.tail_ms.saturating_add(by).min(MAX_TAIL_MS)
                } else {
                    self.spec.tail_ms.saturating_sub(by)
                };
            }
            StripField::Param { slot, param } => {
                let insert = self.spec.chain[slot];
                let Some(entry) = insert.params().get(param) else {
                    return;
                };
                let top = i64::from(entry.kind.top());
                let by = if large && !entry.is_toggle() && entry.choices().is_empty() {
                    i64::from(PARAM_JUMP)
                } else {
                    1
                } * times.min(256) as i64;
                let now = i64::from(insert.value(param));
                let to = if up { now + by } else { now - by }.clamp(0, top);
                self.spec.chain[slot] = insert.with_value(param, to as u8);
            }
        }
        // A type changed can leave fewer settings.
        self.focus = self.focus.min(self.fields().len() - 1);
    }

    /// Put the setting the focus is on back as it starts.
    fn reset(&mut self) {
        match self.focused() {
            StripField::Reverse => self.spec.reverse = Reverse::Off,
            StripField::Tail => self.spec.tail_ms = DEFAULT_TAIL_MS,
            StripField::Param { slot, param } => {
                let insert = self.spec.chain[slot];
                if let Some(entry) = insert.params().get(param) {
                    self.spec.chain[slot] = insert.with_value(param, entry.default);
                }
            }
        }
        self.focus = self.focus.min(self.fields().len() - 1);
    }
}

/// How far a region reaches, for `.`: so many slices if it's whole slices, and frames if not.
fn reach_of(range: &Range<u64>, linewise: bool, shown: &Shown) -> Reach {
    if linewise {
        let (first, _) = shown.slice_at(range.start);
        let (last, _) = shown.slice_at(range.end.saturating_sub(1));
        Reach::Slices(last - first + 1)
    } else {
        Reach::Frames(range.end - range.start)
    }
}

impl SamplePage {
    /// `!` over a stretch: the chains to run it through, as a picker for the program to open.
    pub(crate) fn freeze_picker(
        &mut self,
        selected: Range<u64>,
        linewise: bool,
        shown: &Shown,
        services: &mut Services,
    ) -> Outcome {
        let selected = selected.start.min(shown.length())..selected.end.min(shown.length());
        if selected.is_empty() {
            services.status = "Nothing to freeze there".to_owned();
            return Outcome::Done;
        }
        let reach = reach_of(&selected, linewise, shown);
        // A strip still open is left as it was, for this region's own.
        self.freeze = None;
        Outcome::Open(Box::new(chain_picker(
            (selected.start, selected.end),
            reach,
            services,
        )))
    }

    /// A chain chosen from `!`'s list: the strip of its settings opens, its render asked for
    /// at once so `;` can play it soon. From the strip's own `K`, the chain changes and the rest
    /// stays.
    pub(crate) fn pick_chain(
        &mut self,
        region: (u64, u64),
        reach: Reach,
        choice: ChainChoice,
        shown: &Shown,
        services: &mut Services,
    ) {
        let chain = match choice {
            ChainChoice::TrackSlots => track_slots(services),
            ChainChoice::Effect(at) => Insert::ALL.get(at).copied().into_iter().collect(),
        };
        if chain.is_empty() {
            services.status = format!(
                "Track {:02} has no effect in its slots to freeze through",
                services.cursor.track + 1
            );
            return;
        }
        let range = Some(FrameRange {
            start: region.0,
            end: region.1,
        });
        let strip = match self.freeze.take() {
            Some(mut open) if open.number == shown.number => {
                open.spec.chain = chain;
                open.focus = 0;
                open
            }
            _ => FreezeStrip {
                number: shown.number,
                editing: None,
                range,
                spec: FreezeSpec {
                    chain,
                    tail_ms: DEFAULT_TAIL_MS,
                    reverse: Reverse::Off,
                },
                reach,
                focus: 0,
                hear_when_in: false,
            },
        };
        self.freeze = Some(strip);
        self.render_preview(shown, services);
        services.status.clear();
    }

    /// The strip's keys, while it's open, or none for a key it leaves to the page.
    pub(crate) fn strip_key(
        &mut self,
        cmd: Cmd,
        times: u64,
        shown: &Shown,
        services: &mut Services,
    ) -> Option<Outcome> {
        let strip = self.freeze.as_mut()?;
        let last = strip.fields().len() - 1;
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
                strip.change(up, large, times);
                self.render_preview(shown, services);
            }
            Cmd::ClearField => {
                strip.reset();
                self.render_preview(shown, services);
            }
            Cmd::Sample(super::SampleKey::Split) => self.keep_freeze(shown, services),
            // Another chain, keeping the region, the tail and `Reverse`.
            Cmd::PickValue => {
                let range = strip
                    .range
                    .map_or((0, shown.length()), |range| (range.start, range.end));
                let reach = strip.reach;
                return Some(Outcome::Open(Box::new(chain_picker(
                    range, reach, services,
                ))));
            }
            // `;` plays it, which the page's key does as it holds what it starts.
            Cmd::Audition => return Some(Outcome::Passed),
            _ => return None,
        }
        Some(Outcome::Done)
    }

    /// Ask for the strip's render, which `;` plays and `Enter` keeps, so it's on its way before
    /// it's wanted.
    fn render_preview(&mut self, shown: &Shown, services: &mut Services) -> Option<RenderKey> {
        let entry = self.freeze.as_ref()?.entry(shown);
        services.preview_render(shown.number, &entry)
    }

    /// `;` on the strip: the region through the chain and its tail, from the render, or once
    /// it's in if it's still on its way.
    pub(crate) fn hear_freeze(
        &mut self,
        shown: &Shown,
        services: &mut Services,
    ) -> Option<Momentary> {
        let Some(key) = self.render_preview(shown, services) else {
            services.status = format!(
                "{} isn't loaded, so it can't be frozen",
                shown.entry.title()
            );
            return None;
        };
        if services.samples.render(key).is_some() {
            return self.play_freeze(shown, key, services);
        }
        if let Some(strip) = self.freeze.as_mut() {
            strip.hear_when_in = true;
        }
        services.status = "Rendering it to hear…".to_owned();
        None
    }

    /// Play the strip's render once it's in, if `;` asked for it before it was: each frame, as
    /// the program takes in renders.
    pub(crate) fn hear_freeze_when_in(&mut self, shown: &Shown, services: &mut Services) {
        let Some(strip) = self.freeze.as_mut().filter(|strip| strip.hear_when_in) else {
            return;
        };
        let entry = strip.entry(shown);
        let Some(key) = vt_engine::published::render_key(services.song(), shown.number, &entry)
        else {
            return;
        };
        if services.samples.render(key).is_some() {
            strip.hear_when_in = false;
            services.status.clear();
            self.play_freeze(shown, key, services);
        }
    }

    /// Play the region of a render and its tail, at the entry's gain and tune.
    fn play_freeze(
        &mut self,
        shown: &Shown,
        key: RenderKey,
        services: &mut Services,
    ) -> Option<Momentary> {
        let strip = self.freeze.as_ref()?;
        let entry = strip.entry(shown);
        let playable = Playable::rendered(&entry, &services.samples, Some(key), None)?;
        // The render's rates, which take in a stretch before the freeze.
        let rates = services.samples.rates(playable.sample);
        let whole = playable.whole;
        let (start, end) = match strip.range {
            Some(range) => {
                let tail = tail_frames(strip.spec.tail_ms, services.rate);
                let (start, end) = (
                    rates.loaded_frame(range.start),
                    rates.loaded_frame(range.end),
                );
                // The effect turned round rings before the region, and swells into it.
                match strip.spec.reverse {
                    Reverse::Effect => (start.saturating_sub(tail), end),
                    Reverse::Off | Reverse::Sound => (start, end + tail),
                }
            }
            None => (0, whole.frames),
        };
        let start = start.min(whole.frames);
        let span = Span {
            start,
            end: end.clamp(start, whole.frames),
            loop_: None,
            reverse: false,
            fade_in: 0,
            fade_out: 0,
            pan: [1.0, 1.0],
            ..whole
        };
        self.hear(shown, &playable, span, services)
    }

    /// `Enter` on the strip: the step made, or the one `g d` opened changed, as one undo step. Its
    /// render is the one `;` played, if it's in, so it plays at once.
    fn keep_freeze(&mut self, shown: &Shown, services: &mut Services) {
        let Some(strip) = self.freeze.take() else {
            return;
        };
        let entry = strip.entry(shown);
        if entry == shown.entry {
            services.status = "The freeze is as it was".to_owned();
            return;
        }
        let names = strip.spec.names();
        let long = strip.range.map_or_else(
            || "the whole sample".to_owned(),
            |range| time(range.end - range.start, shown.rate()),
        );
        services.apply(&Action::SetBankEntry {
            number: shown.number,
            entry: Some(entry),
        });
        let made = if strip.editing.is_some() {
            "Changed the freeze of"
        } else {
            "Froze"
        };
        services.status = format!(
            "{made} {long} through {names}: u takes it back, g d changes it, g x unfreezes"
        );
        if strip.editing.is_none() {
            self.last_freeze = Some(strip.spec);
            self.last_change = Some(TimelineChange::Freeze(strip.reach));
        }
    }

    /// `.` after a freeze: the same stretch from the cursor through the same chain, kept at once.
    pub(crate) fn freeze_again(
        &mut self,
        selected: Range<u64>,
        shown: &Shown,
        services: &mut Services,
    ) {
        let Some(spec) = self.last_freeze.clone() else {
            return;
        };
        let selected = selected.start.min(shown.length())..selected.end.min(shown.length());
        if selected.is_empty() {
            services.status = "Nothing to freeze there".to_owned();
            return;
        }
        let mut entry = shown.entry.clone();
        entry.edit.recipe.steps.push(spec.step(Some(FrameRange {
            start: selected.start,
            end: selected.end,
        })));
        services.apply(&Action::SetBankEntry {
            number: shown.number,
            entry: Some(entry),
        });
        services.status = format!(
            "Froze {} through {}: u takes it back",
            time(selected.end - selected.start, shown.rate()),
            spec.names()
        );
    }

    /// `g d` on a frozen region: its step on the strip, to change and keep again.
    pub(crate) fn open_freeze(&mut self, shown: &Shown, services: &mut Services) -> Outcome {
        let recipe = &shown.entry.edit.recipe;
        let Some(at) = recipe.frozen_at(self.cursor) else {
            return Outcome::Refused("Nothing is frozen here: ! over a selection freezes it");
        };
        let step = &recipe.steps[at];
        let range = step.range();
        let reach = match range {
            Some(range) => Reach::Frames(range.end - range.start),
            None => Reach::Frames(shown.length()),
        };
        self.end_selection();
        self.setting = None;
        self.freeze = Some(FreezeStrip {
            number: shown.number,
            editing: Some(at),
            range,
            spec: FreezeSpec::of(step),
            reach,
            focus: 0,
            hear_when_in: false,
        });
        services.status.clear();
        Outcome::Done
    }

    /// `g x` on a frozen region, and `:unfreeze` on the page: its step taken away, as one undo
    /// step, or the last freeze if the cursor's on none.
    pub(crate) fn unfreeze_here(&mut self, shown: &Shown, services: &mut Services) {
        let recipe = &shown.entry.edit.recipe;
        let Some(at) = recipe
            .frozen_at(self.cursor)
            .or_else(|| recipe.steps.iter().rposition(Step::is_freeze))
        else {
            services.status = format!("Sample {:02X} isn't frozen", shown.number);
            return;
        };
        let names = FreezeSpec::of(&recipe.steps[at]).names();
        let mut entry = shown.entry.clone();
        entry.edit.recipe.steps.remove(at);
        services.apply(&Action::SetBankEntry {
            number: shown.number,
            entry: Some(entry),
        });
        self.freeze = None;
        services.status = format!("Unfroze {names}: u takes it back");
    }
}

/// The cursor's track's slots that hold an effect, in order.
fn track_slots(services: &Services) -> Vec<Insert> {
    services
        .song()
        .tracks
        .get(services.cursor.track)
        .map(|track| {
            track
                .inserts
                .iter()
                .copied()
                .filter(|insert| *insert != Insert::Empty)
                .collect()
        })
        .unwrap_or_default()
}

/// `!`'s list: the cursor's track's slots together, if it has any, then every effect under its
/// group, as `K` lists a slot's, each as a slot starts it.
fn chain_picker(region: (u64, u64), reach: Reach, services: &Services) -> Picker {
    let pick = |choice| Pick::FreezeChain {
        region,
        reach,
        choice,
    };
    let mut items = Vec::new();
    let slots = track_slots(services);
    if !slots.is_empty() {
        let spec = FreezeSpec {
            chain: slots,
            tail_ms: 0,
            reverse: Reverse::Off,
        };
        items.push(
            Item::new(
                format!("Track {:02}'s slots", services.cursor.track + 1),
                pick(ChainChoice::TrackSlots),
            )
            .meaning(spec.names()),
        );
    }
    for at in Insert::listed_order() {
        let insert = Insert::ALL[at];
        let Some(kind) = insert.kind() else {
            continue;
        };
        items.push(
            Item::new(kind.name(), pick(ChainChoice::Effect(at)))
                .meaning(kind.spec().meaning)
                .category(kind.category()),
        );
    }
    Picker::new("Freeze through", items).opened_on(Some(0))
}
