//! The phrase view's header: the phrase's own `Order` and `Speed` in the grid's title, each a
//! cursor stop (decision 487). `k` on the first row goes up into it, as `k` on a device's first
//! row on the track page goes up into the device's title, and `j` comes back down. On a stop the
//! keys are the track page's for a list: `=` and `-` move through it a choice at a time, `+` and
//! `_` sixteen, stopping at either end; `K` and `i` list the choices, as `:order` and `:speed` do;
//! and `x` puts back `Forward` or `--`. A key that edits the grid's rows is refused there, so it
//! never changes a row the cursor isn't seen on.

use ratatui::text::Span;
use vt_model::order::Order;
use vt_model::phrase::Phrase;
use vt_model::selection::Motion;
use vt_model::speed::Speed;

use crate::controls::{Control, view};
use crate::input::bindings::Cmd;
use crate::input::mode::View;
use crate::pages::phrase::{PHRASE_SPEED_OFF, PhraseView};
use crate::pages::{Ctx, Outcome};
use crate::services::{Services, walked_order};
use crate::widgets::setting::resting;
use crate::widgets::theme;

/// How many choices a large step, `+` or `_`, moves through, as on the track page's lists.
const LARGE: usize = 0x10;

/// What the status line says on the header while nothing else is said there.
const KEYS_HINT: &str =
    "= and - move through the list, K and i list it, x puts it back, j goes back to the rows";

/// What a key that edits the rows says on the header.
const NOT_HERE: &str = "That's a key for the rows: j goes back to them";

/// One of the header's cursor stops.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum HeaderStop {
    /// The phrase's own order, which `:order` sets.
    Order,
    /// The phrase's own speed, `--` to follow its track's, which `:speed` sets (decision 486).
    #[default]
    Speed,
}

impl HeaderStop {
    /// Its label in the header and its name on the status line.
    fn label(self) -> &'static str {
        match self {
            Self::Order => "Order",
            Self::Speed => "Speed",
        }
    }
}

/// The orders the header's `Order` goes through, as `:order` lists them: each of
/// [`Order::ALL`], with the phrase's own numbers in place of the one like it.
fn orders(playing: Order) -> [Order; Order::ALL.len()] {
    Order::ALL.map(|order| {
        if order.takes_numbers() && order.is_like(playing) {
            playing
        } else {
            order
        }
    })
}

/// A phrase's speed by its place in the header's list: `--` first, then each speed.
fn speed_at(index: usize) -> Option<Speed> {
    index.checked_sub(1).map(Speed::from_index)
}

/// Where a phrase's speed is in the header's list.
fn speed_index(speed: Option<Speed>) -> usize {
    speed.map_or(0, |speed| usize::from(speed.index()) + 1)
}

/// One place on from `from` in a list of `len`, or `by` places back, stopping at either end.
fn moved(from: usize, len: usize, up: bool, by: usize) -> usize {
    if up {
        from.saturating_add(by).min(len - 1)
    } else {
        from.saturating_sub(by)
    }
}

impl PhraseView {
    /// `k` on the first row: up into the header, on the stop it was last on.
    pub(crate) fn enter_header(&mut self, services: &mut Services) {
        if services.phrase_here().is_none() {
            return;
        }
        self.header = Some(self.last_header);
        services.status.clear();
    }

    /// Run a key on the header: a move between its stops or back down to the rows, a change to
    /// the stop's setting, or a refusal for a key that edits the rows. What means the same
    /// anywhere, such as undo, the views and the transport, goes back to the program.
    pub(crate) fn header_key(
        &mut self,
        stop: HeaderStop,
        cmd: Cmd,
        times: usize,
        services: &mut Services,
    ) -> Option<Outcome> {
        let up = matches!(cmd, Cmd::Increase | Cmd::IncreaseLarge);
        let large = matches!(cmd, Cmd::IncreaseLarge | Cmd::DecreaseLarge);
        let outcome = match cmd {
            Cmd::Move(Motion::Up) => Outcome::Done,
            // Along the header, the arrows as `h` and `l`, as they go along a row.
            Cmd::Move(Motion::Left | Motion::PreviousGroup | Motion::RowStart)
            | Cmd::GridMove { forward: false, .. } => self.go_to_stop(HeaderStop::Order),
            Cmd::Move(Motion::Right | Motion::NextGroup | Motion::RowEnd)
            | Cmd::GridMove { forward: true, .. } => self.go_to_stop(HeaderStop::Speed),
            // Down into the rows, on the first, or as many rows on as the count after it.
            Cmd::Move(Motion::Down) => {
                self.leave_header();
                services.cursor.step = 0;
                if times > 1 {
                    Self::move_cursor(Motion::Down, Some(times - 1), services);
                }
                Outcome::Done
            }
            Cmd::Increase | Cmd::Decrease | Cmd::IncreaseLarge | Cmd::DecreaseLarge => {
                let by = times.saturating_mul(if large { LARGE } else { 1 });
                step_stop(stop, up, by, services);
                Outcome::Done
            }
            Cmd::ClearField => {
                reset_stop(stop, services);
                Outcome::Done
            }
            Cmd::PickValue | Cmd::EnterInsert => match stop {
                HeaderStop::Order => Self::order_picker(services),
                HeaderStop::Speed => Self::speed_picker(services),
            },
            // The keys that edit the rows, or start to.
            Cmd::Operator(_)
            | Cmd::WholeStep
            | Cmd::On(_)
            | Cmd::ToNothing
            | Cmd::CycleMark
            | Cmd::Paste
            | Cmd::PasteAfter
            | Cmd::PasteMerge
            | Cmd::Repeat
            | Cmd::VisualField
            | Cmd::VisualStep
            | Cmd::Reselect
            | Cmd::Replace
            | Cmd::Substitute
            | Cmd::Append
            | Cmd::Retype
            | Cmd::Shape
            | Cmd::MiniLine
            | Cmd::ReopenGenerator
            | Cmd::OpenGenerator
            | Cmd::RollGenerator
            | Cmd::ApplyGenerator
            | Cmd::BakeMods
            | Cmd::OpenItem
            | Cmd::FieldJump
            | Cmd::IncreaseChromatic
            | Cmd::DecreaseChromatic
            | Cmd::StartLoopHere
            | Cmd::EndLoopHere
            | Cmd::MapMacro
            | Cmd::MacroMapping => Outcome::Refused(NOT_HERE),
            // A move that goes somewhere in the rows, or moves the view over them, leaves the
            // header for them.
            Cmd::Move(_)
            | Cmd::ViewTop
            | Cmd::ViewMiddle
            | Cmd::ViewBottom
            | Cmd::HalfPageDown
            | Cmd::HalfPageUp
            | Cmd::ScrollDown
            | Cmd::ScrollUp => {
                self.leave_header();
                return None;
            }
            _ => Outcome::Passed,
        };
        Some(outcome)
    }

    /// Onto one of the header's stops.
    fn go_to_stop(&mut self, stop: HeaderStop) -> Outcome {
        self.header = Some(stop);
        self.last_header = stop;
        Outcome::Done
    }

    /// Back down to the rows, keeping the stop for the next time.
    pub(crate) fn leave_header(&mut self) {
        if let Some(stop) = self.header.take() {
            self.last_header = stop;
        }
    }

    /// The name the status line gives the stop the cursor is on.
    pub(crate) fn header_column(stop: HeaderStop) -> String {
        format!("Phrase {}", stop.label().to_lowercase())
    }

    /// What the stop's setting does now, for the status line beside its name, as a track page
    /// setting's view says it.
    pub(crate) fn header_value(stop: HeaderStop, services: &Services) -> Option<String> {
        let phrase = services.phrase_here()?;
        let track = services.track_here()?;
        match stop {
            HeaderStop::Order => Some(order_text(phrase, services)),
            HeaderStop::Speed => {
                let id = services.phrase_id()?;
                view(Control::PhraseSpeed(id), track, services.song(), false)
                    .map(|shown| shown.text)
            }
        }
    }

    /// Where the stop's setting is in its list, and how long the list is, for the wheel.
    pub(crate) fn header_places(stop: HeaderStop, services: &Services) -> Option<(usize, usize)> {
        let phrase = services.phrase_here()?;
        Some(match stop {
            HeaderStop::Order => {
                let playing = phrase.order();
                let list = orders(playing);
                let at = list.iter().position(|order| *order == playing).unwrap_or(0);
                (at, list.len())
            }
            HeaderStop::Speed => (speed_index(phrase.speed()), Speed::ALL.len() + 1),
        })
    }

    /// What the status line says under the header's stops while nothing else is said there.
    pub(crate) fn header_hint(&self) -> Option<String> {
        self.header.map(|_| KEYS_HINT.to_owned())
    }
}

/// What a phrase's order does, as `:order` says it, and how the track's walk plays it if it
/// moves it.
fn order_text(phrase: &Phrase, services: &Services) -> String {
    let order = phrase.order();
    match walked_order(phrase, services.walk(services.cursor.track)) {
        Some(heard) => format!("its own is {order}, and the track's Phrase settings play {heard}"),
        None => format!(
            "this phrase plays {order}: {}",
            order.describe(phrase.len())
        ),
    }
}

/// `=` `-` `+` `_` on a stop: its setting `by` choices along its list, stopping at the ends.
fn step_stop(stop: HeaderStop, up: bool, by: usize, services: &mut Services) {
    let Some(phrase) = services.phrase_here() else {
        services.status = "This track has no phrase here".to_owned();
        return;
    };
    match stop {
        HeaderStop::Order => {
            let playing = phrase.order();
            let list = orders(playing);
            let from = list.iter().position(|order| *order == playing).unwrap_or(0);
            let to = moved(from, list.len(), up, by);
            if to != from {
                services.set_order(list[to]);
            }
        }
        HeaderStop::Speed => {
            let from = speed_index(phrase.speed());
            let to = moved(from, Speed::ALL.len() + 1, up, by);
            if to != from {
                services.set_phrase_speed(speed_at(to));
            }
        }
    }
}

/// `x` on a stop: its setting back to `Forward`, or to `--` to follow the track's speed.
fn reset_stop(stop: HeaderStop, services: &mut Services) {
    let Some(phrase) = services.phrase_here() else {
        services.status = "This track has no phrase here".to_owned();
        return;
    };
    match stop {
        HeaderStop::Order if !phrase.order().is_forward() => services.set_order(Order::Forward),
        HeaderStop::Speed if phrase.speed().is_some() => services.set_phrase_speed(None),
        _ => {}
    }
}

/// The header's stops as the title shows them, two spaces apart: each a dim label and its value,
/// the value dim while it's the default, `Forward` or `--`, and in the cursor's colour while the
/// cursor's on it. A track's walk that moves the order is said after it, dim, in brackets.
pub(crate) fn header_spans(
    ctx: &Ctx,
    phrase: &Phrase,
    here: Option<HeaderStop>,
) -> Vec<Span<'static>> {
    let cursor = ctx.cursor_on(View::Phrase);
    let stop = |stop: HeaderStop, text: String, default: bool| {
        let style = if here == Some(stop) {
            cursor
        } else {
            resting(default)
        };
        [
            Span::styled(format!("  {} ", stop.label()), theme::dim()),
            Span::styled(text, style),
        ]
    };
    let order = phrase.order();
    let mut spans = Vec::from(stop(
        HeaderStop::Order,
        order.to_string(),
        order.is_forward(),
    ));
    if let Some(heard) = walked_order(phrase, ctx.walk(ctx.cursor().track)) {
        spans.push(Span::styled(format!(" (plays {heard})"), theme::dim()));
    }
    let speed = phrase
        .speed()
        .map_or(PHRASE_SPEED_OFF, |speed| speed.name())
        .to_owned();
    spans.extend(stop(HeaderStop::Speed, speed, phrase.speed().is_none()));
    spans
}
