//! What the phrase view keeps of its own, and the keys that need nothing else: one track's steps,
//! with the grid's cursor moving over them.
//!
//! `PhraseView` is the view as a component: where it's scrolled to and how many lines fit, whether
//! it's laid out in time and shows the row inspector, and where a selection started and how far it
//! reaches. It's a [`Page`], with its rows of the binding table here beside it. Its own keys are
//! the moves, the keys over the view (`H` `M` `L`, `C-d` `C-u`, `C-e` `C-y`), reaching another
//! track from a selection, `zi` and `Space i`, run through the `Services`, and it's drawn by
//! `draw`, given a [`Ctx`]. The grammar's operators, registers, Visual modes and `.`, the edits and
//! Insert's typing, the tree's keys, the loop's and recording stay `App`'s, as they change the
//! modes or reach what spans the pages, and read the selection here. The lists `K` opens on a cell,
//! and `:order`'s, are built in `pickers`, and shown by `App`.

pub mod draw;
pub(crate) mod header;
pub(crate) mod inspector;
pub(crate) mod pickers;
pub(crate) mod timeline;

use ratatui::Frame;
use ratatui::layout::Rect;
use vt_model::constants::BEAT_STEPS;
use vt_model::selection::{
    Extent, FIRST_FX_ORDER, FX_GROUP, Field, Motion, Scope, StepRange, Target,
};
use vt_model::shape::ShapeColumn;
use vt_model::step::FxCommand;

use crate::app::{Selection, TrackSpan};
use crate::input::bindings::{Cmd, Op};
use crate::input::mode::{Mode, View};
use crate::pages::{Ctx, CtxMut, Outcome, Page};
use crate::services::Cursor;
use crate::services::Services;
use crate::widgets::value_bars::ValueBars;
pub use header::HeaderStop;

/// One beat, as a slide.
const BEAT: isize = BEAT_STEPS as isize;

/// A phrase's speed where it has none of its own and follows its track's (decision 486).
pub(crate) const PHRASE_SPEED_OFF: &str = "--";

/// The phrase view as a component: how it's scrolled and laid out, and the selection on it. Which
/// step and field the cursor is on is the program's cursor, which every page shares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PhraseView {
    /// The first step on screen, and how many lines fit.
    pub top: usize,
    pub height: usize,
    /// It's collapsed to a line a row, rather than laid out in time.
    pub(crate) rows_collapsed: bool,
    /// It shows the row inspector right of the overview, for this session.
    pub inspector: bool,
    /// Where a selection started: its step, and the columns the cursor was on.
    pub(crate) anchor: Option<(usize, Scope)>,
    /// How far a selection reaches across tracks from the cursor's.
    pub(crate) anchor_track: Option<usize>,
    /// The columns a selection keeps wherever the cursor goes, as a text object or `gv` sets them.
    pub(crate) scope: Option<Scope>,
    /// The selection `gv` brings back.
    pub(crate) last_selection: Option<Selection>,
    /// How many rows `C-d` and `C-u` go, once a count has set it, as Vim's `scroll` option: half
    /// a screen until then.
    pub(crate) half_page_rows: Option<usize>,
    /// Gen's panel shows beside the grid, the side form (decision 467): the grid is drawn alone,
    /// the phrase's own columns, without the overview, the row inspector or the timeline, which
    /// come back as they were when it closes.
    pub gen_beside: bool,
    /// The header's stop the cursor is on, `Order` or `Speed`, while it's up in the header
    /// rather than on the rows (decision 487).
    pub header: Option<HeaderStop>,
    /// The header's stop `k` goes back up to.
    pub(crate) last_header: HeaderStop,
}

impl Default for PhraseView {
    fn default() -> Self {
        Self {
            top: 0,
            height: 16,
            rows_collapsed: false,
            inspector: false,
            anchor: None,
            anchor_track: None,
            scope: None,
            last_selection: None,
            half_page_rows: None,
            gen_beside: false,
            header: None,
            last_header: HeaderStop::default(),
        }
    }
}

impl PhraseView {
    /// Whether the view is laid out in time rather than collapsed to a line a row: never while
    /// Gen's panel is beside the grid, which keeps `z i`'s choice for when it closes.
    pub fn timeline_on(&self) -> bool {
        !self.rows_collapsed && !self.gen_beside
    }

    /// Whether the row inspector shows, while there's room: `Space i`'s choice, kept while Gen's
    /// panel is beside the grid, which hides it.
    pub fn inspector_on(&self) -> bool {
        self.inspector && !self.gen_beside
    }

    /// What `z i` and `Space i` say beside what they did while Gen's panel hides what they show.
    fn while_beside(&self, said: &str) -> String {
        if self.gen_beside {
            format!("{said}, once Gen's panel closes: Ctrl-w c")
        } else {
            said.to_owned()
        }
    }

    /// Collapse the view to a line a row, or open it out into its timeline again.
    fn toggle_timeline(&mut self, services: &mut Services) {
        self.rows_collapsed = !self.rows_collapsed;
        services.status = self.while_beside(if self.rows_collapsed {
            "Rows: a line each, beside the other tracks' rows. z i lays them out in time"
        } else {
            "Timeline: a line for each pulse, beside the other tracks in time. z i collapses it"
        });
    }

    /// Show the row inspector, or hide it.
    fn toggle_inspector(&mut self, services: &mut Services) {
        self.inspector = !self.inspector;
        services.status = self.while_beside(if self.inspector {
            "Row inspector: the cursor's row in words, while there's room. Space i hides it"
        } else {
            "Row inspector hidden. Space i shows it"
        });
    }

    /// How many lines each stored row of the cursor's phrase takes on screen.
    pub(crate) fn row_line_counts(&self, services: &Services) -> Vec<usize> {
        let timeline = self.timeline_on();
        services.phrase_here().map_or_else(Vec::new, |phrase| {
            (0..phrase.steps().len())
                .map(|index| timeline::row_lines(phrase, index, timeline))
                .collect()
        })
    }

    /// The furthest the view can scroll: to the end of what is stored, or with the loop's start at
    /// the top, so a slide can keep row `00` still on a screen with room to spare. Rows taking
    /// several lines in the timeline count each of them.
    fn last_top(&self, services: &Services) -> usize {
        let counts = self.row_line_counts(services);
        timeline::row_lines_before(&counts, counts.len(), self.height).max(services.extent().start)
    }

    /// Keep the cursor's row on screen, moving the view rather than the cursor.
    pub(crate) fn follow_cursor(&mut self, height: usize, services: &Services) {
        self.height = height.max(1);
        let last_top = self.last_top(services);
        let counts = self.row_line_counts(services);
        let step = services.cursor.step;
        if step < self.top {
            self.top = step;
        } else {
            let end = step + 1;
            self.top = self
                .top
                .max(timeline::row_lines_before(&counts, end, self.height))
                .min(step);
        }
        self.top = self.top.min(last_top);
    }

    /// Beside Gen's panel with the keys in it, keep its device's rows in view rather than the
    /// cursor's, which stays where it is: where none of them is on screen, the first goes to the
    /// middle, as `zz` puts a row (decision 468).
    pub(crate) fn show_rows(&mut self, height: usize, rows: StepRange, services: &Services) {
        self.height = height.max(1);
        let counts = self.row_line_counts(services);
        let past = timeline::row_at_line(&counts, self.top, self.height);
        if rows.last < self.top || rows.first >= past {
            self.top = timeline::row_lines_before(&counts, rows.first, self.height / 2)
                .min(self.last_top(services));
        }
    }

    /// `H`, `M` and `L`: the cursor to the top, the middle or the bottom of the view. A count
    /// goes to that row from the top or the bottom, as `5H` and `3L` do in Vim, and stays on
    /// screen; `M` has none.
    fn view_cursor(&self, cmd: Cmd, count: Option<usize>, services: &mut Services, view: View) {
        let counts = self.row_line_counts(services);
        let all = timeline::lines_over(&counts, 0..services.extent().stored.max(1));
        let height = self.height.min(all);
        // The bottom is the last row whose lines all fit, so the view doesn't move to show it.
        let bottom = timeline::row_at_line(&counts, self.top, height)
            .saturating_sub(1)
            .max(self.top);
        let from_end = count.unwrap_or(1).max(1) - 1;
        services.cursor.step = match cmd {
            Cmd::ViewTop => (self.top + from_end).min(bottom),
            Cmd::ViewMiddle => timeline::row_at_line(&counts, self.top, height / 2),
            _ => bottom.saturating_sub(from_end).max(self.top),
        };
        services.clamp_cursor(view);
    }

    /// Half a screen down or up, with the cursor's row in the middle. A count sets how many rows
    /// it goes, then and after, as Vim's `scroll` option.
    fn half_page(&mut self, sign: isize, count: Option<usize>, services: &mut Services) {
        if let Some(rows) = count {
            self.half_page_rows = Some(rows.max(1));
        }
        let rows = self.half_page_rows.unwrap_or_else(|| {
            let counts = self.row_line_counts(services);
            let half = (self.height / 2).max(1);
            timeline::rows_over(&counts, services.cursor.step, half, sign > 0).max(1)
        });
        services.move_step(sign * rows as isize);
        let counts = self.row_line_counts(services);
        self.top = timeline::row_lines_before(&counts, services.cursor.step, self.height / 2);
    }

    /// Scroll the view. The cursor only moves if it would leave the screen.
    fn scroll(&mut self, by: isize, services: &mut Services, view: View) {
        self.top = self
            .top
            .saturating_add_signed(by)
            .min(self.last_top(services));
        let counts = self.row_line_counts(services);
        // The last row whose lines all fit, or the top's own if it doesn't.
        let bottom = timeline::row_at_line(&counts, self.top, self.height)
            .saturating_sub(1)
            .max(self.top);
        services.cursor.step = services.cursor.step.clamp(self.top, bottom);
        services.clamp_cursor(view);
    }

    /// The selection in a Visual mode, from where it started to the cursor.
    pub fn selection(&self, mode: Mode, cursor: Cursor) -> Selection {
        let (start, start_scope) = self
            .anchor
            .unwrap_or((cursor.step, Scope::column(cursor.field.group())));
        let scope = match (mode, self.scope) {
            (_, Some(fixed)) => fixed,
            (Mode::VisualStep, _) => Scope::WHOLE,
            _ => {
                let here = cursor.field.group();
                Scope {
                    first: start_scope.first.min(here),
                    last: start_scope.last.max(here),
                }
            }
        };
        let anchor_track = self.anchor_track.unwrap_or(cursor.track);
        Selection {
            range: StepRange::between(start, cursor.step),
            scope,
            tracks: TrackSpan::between(anchor_track, cursor.track),
        }
    }

    /// Reach another track from a selection. The cursor stays where it is, so moving between
    /// tracks of different lengths doesn't change which rows are selected.
    fn reach_track(&mut self, by: isize, services: &Services) {
        let last = services.song().tracks.len() as isize - 1;
        let from = self.anchor_track.unwrap_or(services.cursor.track) as isize;
        self.anchor_track = Some((from + by).clamp(0, last) as usize);
    }

    /// What `gg` and `G` go by: the cursor's FX column's lane if it has one, and the phrase's loop
    /// otherwise. Beats always go by the phrase's loop.
    pub(crate) fn motion_extent(motion: Motion, services: &Services) -> Extent {
        let extent = services.extent();
        let lane = match (motion, services.cursor.field) {
            (
                Motion::First | Motion::Last,
                Field::FxCommand(slot) | Field::FxValue(slot) | Field::FxFine(slot),
            ) => services.phrase_here().and_then(|phrase| phrase.lane(slot)),
            _ => None,
        };
        lane.map_or(extent, |lane| Extent {
            start: lane.start,
            length: lane.length,
            ..extent
        })
    }

    /// Move the cursor by a motion: along the row as many times as the count, or down the steps
    /// with the count as the motion takes it, as `5j` moves 5 steps and `5G` goes to step 5.
    pub(crate) fn move_cursor(motion: Motion, count: Option<usize>, services: &mut Services) {
        if motion.is_horizontal() {
            for _ in 0..count.unwrap_or(1) {
                Self::move_horizontal(motion, services);
            }
        } else {
            services.cursor.step = motion.step(
                services.cursor.step,
                count,
                Self::motion_extent(motion, services),
            );
        }
    }

    /// Move between fields, or between the step's parts: the note with its velocity and gate,
    /// then each FX slot, as the headings over the grid name them.
    fn move_horizontal(motion: Motion, services: &mut Services) {
        let here = services
            .phrase_here()
            .and_then(|phrase| phrase.steps().get(services.cursor.step));
        let slots = here.map_or(0, |step| step.fx.len());
        let last = FIRST_FX_ORDER - 1 + slots * 3;
        let order = services.cursor.field.order();
        let group = services.cursor.field.group();
        // A value with no fine part has no fine digits to land on, so they're passed over.
        let landable = |field: Field| match field {
            Field::FxFine(slot) => here
                .and_then(|step| step.fx.get(slot))
                .and_then(|cell| cell.command)
                .is_some_and(FxCommand::has_fine),
            _ => true,
        };
        let step = |from: usize, forward: bool| {
            let next = if forward {
                (from + 1).min(last)
            } else {
                from.saturating_sub(1)
            };
            let field = Field::from_order(next);
            if landable(field) {
                field
            } else if forward && next < last {
                Field::from_order(next + 1)
            } else {
                Field::from_order(next.saturating_sub(1))
            }
        };
        services.cursor.field = match motion {
            Motion::Right => step(order, true),
            Motion::Left => step(order, false),
            Motion::NextGroup if slots == 0 => services.cursor.field,
            Motion::NextGroup => {
                Field::of_group(group.max(FX_GROUP - 1).saturating_add(1).min(2 + slots))
            }
            Motion::RowStart => Field::Note,
            Motion::RowEnd if landable(Field::from_order(last)) => Field::from_order(last),
            Motion::RowEnd => Field::from_order(last - 1),
            _ if group > FX_GROUP => Field::of_group(group - 1),
            _ => Field::Note,
        };
    }

    /// Motions work in Normal mode, after an operator, and in Visual modes.
    pub(crate) const MOTIONS: &'static [(&'static str, Cmd, &'static str)] = &[
        ("h", Cmd::Move(Motion::Left), "Previous field"),
        ("l", Cmd::Move(Motion::Right), "Next field"),
        ("j", Cmd::Move(Motion::Down), "Next step"),
        ("k", Cmd::Move(Motion::Up), "Previous step"),
        ("Down", Cmd::Move(Motion::Down), "Next step"),
        ("Up", Cmd::Move(Motion::Up), "Previous step"),
        (
            "w",
            Cmd::Move(Motion::NextGroup),
            "Next part: the note, then each FX",
        ),
        (
            "b",
            Cmd::Move(Motion::PreviousGroup),
            "Previous part: an FX, or the note",
        ),
        ("0", Cmd::Move(Motion::RowStart), "Start of the row"),
        ("$", Cmd::Move(Motion::RowEnd), "End of the row"),
        ("}", Cmd::Move(Motion::NextBeat), "Next beat"),
        ("{", Cmd::Move(Motion::PreviousBeat), "Previous beat"),
        ("g g", Cmd::Move(Motion::First), "First step, or step n"),
        ("G", Cmd::Move(Motion::Last), "Last step, or step n"),
    ];

    /// The left and right arrows move by the grid, as they do in Insert, in Normal and the Visual
    /// modes; `Up` and `Down` are motions, a step.
    pub(crate) const ARROWS: &'static [(&'static str, Cmd, &'static str)] = &[
        (
            "Left",
            Cmd::GridMove {
                forward: false,
                snap: false,
            },
            "Back by the grid",
        ),
        (
            "Right",
            Cmd::GridMove {
                forward: true,
                snap: false,
            },
            "On by the grid",
        ),
        (
            "S-Left",
            Cmd::GridMove {
                forward: false,
                snap: true,
            },
            "The previous row on the grid",
        ),
        (
            "S-Right",
            Cmd::GridMove {
                forward: true,
                snap: true,
            },
            "The next row on the grid",
        ),
    ];

    /// Targets work after an operator and in Visual modes.
    pub(crate) const TARGETS: &'static [(&'static str, Cmd, &'static str)] = &[
        ("i b", Cmd::On(Target::Beat), "This beat, whole steps"),
        ("i c", Cmd::On(Target::Column), "This column, whole phrase"),
        ("i p", Cmd::On(Target::Phrase), "This phrase, whole steps"),
    ];

    /// Viewport keys work wherever the cursor can move on screen.
    pub(crate) const VIEWPORT: &'static [(&'static str, Cmd, &'static str)] = &[
        ("H", Cmd::ViewTop, "Cursor to the top of the view"),
        ("M", Cmd::ViewMiddle, "Cursor to the middle of the view"),
        ("L", Cmd::ViewBottom, "Cursor to the bottom of the view"),
        ("C-d", Cmd::HalfPageDown, "Half a screen down, centred"),
        ("C-u", Cmd::HalfPageUp, "Half a screen up, centred"),
        ("C-e", Cmd::ScrollDown, "Scroll the view down"),
        ("C-y", Cmd::ScrollUp, "Scroll the view up"),
    ];

    /// Keys that act on a selection.
    pub(crate) const VISUAL: &'static [(&'static str, Cmd, &'static str)] = &[
        ("W", Cmd::NextTrack, "Reach the next track"),
        ("B", Cmd::PreviousTrack, "Reach the previous track"),
        ("] b", Cmd::NextTrack, "Reach the next track"),
        ("[ b", Cmd::PreviousTrack, "Reach the previous track"),
        ("d", Cmd::Operator(Op::Clear), "Clear the selection"),
        ("y", Cmd::Operator(Op::Copy), "Copy the selection"),
        (">", Cmd::Operator(Op::ShiftUp), "Shift the selection up"),
        (
            "<",
            Cmd::Operator(Op::ShiftDown),
            "Shift the selection down",
        ),
        ("x", Cmd::Operator(Op::Clear), "Clear the selection"),
        (
            "r",
            Cmd::Replace,
            "Replace this column across the selection",
        ),
        (
            "S",
            Cmd::Shape,
            "Fill this column with a ramp or random values",
        ),
        (
            "!",
            Cmd::Pattern,
            "Fill this column from a pattern on the rows selected, counted from row 00",
        ),
        ("=", Cmd::Increase, "Increase the selection's values"),
        ("-", Cmd::Decrease, "Decrease the selection's values"),
        (
            "+",
            Cmd::IncreaseLarge,
            "Increase the selection's values, a large step",
        ),
        (
            "_",
            Cmd::DecreaseLarge,
            "Decrease the selection's values, a large step",
        ),
        (
            "C-a",
            Cmd::IncreaseChromatic,
            "Increase the selection's values, by a semitone in a scale",
        ),
        (
            "C-x",
            Cmd::DecreaseChromatic,
            "Decrease the selection's values, by a semitone in a scale",
        ),
        ("~", Cmd::CycleMark, "Cycle the selected values' marks"),
        (
            "Space g A",
            Cmd::BakeMods,
            "Write the pitch the mod slots played into the selected notes",
        ),
        (
            "Space o",
            Cmd::RotateSpeeds(false),
            "Rotate the speeds round the tracks selected",
        ),
        (".", Cmd::Repeat, "Repeat the last change on the selection"),
        (
            "u",
            Cmd::Undo,
            "Undo the last change, keeping the selection",
        ),
        ("C-r", Cmd::Redo, "Redo, keeping the selection"),
    ];

    /// Keys for Insert on the Note column, beside the note keys, which are its own and aren't
    /// listed here. As a 303 has its ACCENT and SLIDE keys past the top of its keyboard, these are
    /// past ours: `'` is a stress mark, and `/` a slide in guitar tab. `k` and `,` are its UP and
    /// DOWN, one above the other, and `o` above `l` widens the grid, as `Option-2` above
    /// `Option-1` does.
    pub(crate) const INSERT_NOTE: &'static [(&'static str, Cmd, &'static str)] = &[
        (
            "'",
            Cmd::Accent,
            "Note column: accent the note just written; held, the notes played",
        ),
        (
            "/",
            Cmd::Slide,
            "Note column: slide from the note just written; held, the notes played",
        ),
        (
            "k",
            Cmd::OctaveUp,
            "Note column: the note just written an octave up; held, the notes played",
        ),
        (
            ",",
            Cmd::OctaveDown,
            "Note column: the note just written an octave down; held, the notes played",
        ),
        ("o", Cmd::WidenGrid, "Note column: wider grid, as M-2"),
        ("l", Cmd::NarrowGrid, "Note column: narrower grid, as M-1"),
    ];

    /// A doubled operator key acts on the current step.
    pub(crate) const WHOLE_STEP: &'static [(&'static str, Cmd, &'static str)] = &[
        ("d", Cmd::WholeStep, "This step"),
        ("y", Cmd::WholeStep, "This step"),
        (">", Cmd::WholeStep, "This step"),
        ("<", Cmd::WholeStep, "This step"),
    ];
}

impl Page for PhraseView {
    /// Keys for Normal mode only.
    const KEYS: &'static [(&'static str, Cmd, &'static str)] = &[
        ("d", Cmd::Operator(Op::Clear), "Clear"),
        ("y", Cmd::Operator(Op::Copy), "Copy"),
        (">", Cmd::Operator(Op::ShiftUp), "Shift up"),
        ("<", Cmd::Operator(Op::ShiftDown), "Shift down"),
        ("x", Cmd::ClearField, "Clear this field"),
        ("p", Cmd::Paste, "Paste over from the cursor"),
        ("g p", Cmd::PasteAfter, "Paste over, and land just after it"),
        (
            "g m",
            Cmd::PasteMerge,
            "Paste, keeping what the copy leaves empty",
        ),
        (";", Cmd::Audition, "Audition this row on every track"),
        ("r", Cmd::Replace, "Replace this field, and stay here"),
        ("s", Cmd::Substitute, "Clear this field and start Insert"),
        ("=", Cmd::Increase, "Increase the value"),
        ("-", Cmd::Decrease, "Decrease the value"),
        ("+", Cmd::IncreaseLarge, "Increase the value, a large step"),
        ("_", Cmd::DecreaseLarge, "Decrease the value, a large step"),
        (
            "C-a",
            Cmd::IncreaseChromatic,
            "Increase the value, by a semitone in a scale",
        ),
        (
            "C-x",
            Cmd::DecreaseChromatic,
            "Decrease the value, by a semitone in a scale",
        ),
        (
            "~",
            Cmd::CycleMark,
            "Cycle a value's mark: lock, hold, glide",
        ),
        (".", Cmd::Repeat, "Repeat the last change"),
        (
            "!",
            Cmd::Pattern,
            "Fill this column from a pattern, counted from row 00",
        ),
        ("v", Cmd::VisualField, "Select fields"),
        ("V", Cmd::VisualStep, "Select whole steps"),
        ("g v", Cmd::Reselect, "Reselect the last selection"),
        (
            "M-1",
            Cmd::NarrowGrid,
            "Narrower grid for the arrows in Insert",
        ),
        ("M-2", Cmd::WidenGrid, "Wider grid for the arrows in Insert"),
        ("M-s", Cmd::ToggleScale, "Scale on or off"),
        (
            "z i",
            Cmd::ToggleTimeline,
            "Collapse the timeline to a line a row, or open it again",
        ),
        (
            "Space i",
            Cmd::ToggleInspector,
            "Inspect the cursor's row beside the overview, or stop",
        ),
        ("Space p d", Cmd::Double, "Double this phrase"),
        (
            "g l",
            Cmd::ReopenGenerator,
            "Open the shape panel again on the live column here, or move Gen's panel to it",
        ),
        (
            "g L",
            Cmd::OpenGenerator,
            "Gen beside the grid on the live column here, the keys in it",
        ),
        (
            "Space g a",
            Cmd::ApplyGenerator,
            "Apply the live column here, leaving plain values",
        ),
        (
            "Space g A",
            Cmd::BakeMods,
            "Write the pitch the mod slots played into the notes",
        ),
        (
            "Space r",
            Cmd::ToggleRecord,
            "Record notes played in Insert, while playing",
        ),
        ("K", Cmd::PickValue, "Choose this field from a list"),
        (
            "g d",
            Cmd::OpenItem,
            "On an SLI's value, open the sample page on its slice",
        ),
        ("g r r", Cmd::ListUses, "List where this phrase plays"),
        ("g c", Cmd::ClonePhrase, "Copy this phrase here"),
        ("g C", Cmd::CloneChain, "Copy this chain and its phrases"),
        ("] p", Cmd::NextSlot, "Next phrase in the chain"),
        ("[ p", Cmd::PreviousSlot, "Previous phrase in the chain"),
        ("] P", Cmd::LastSlot, "Last phrase in the chain"),
        ("[ P", Cmd::FirstSlot, "First phrase in the chain"),
        ("] l", Cmd::SlideLoop(1), "Slide the loop a step later"),
        ("[ l", Cmd::SlideLoop(-1), "Slide the loop a step earlier"),
        ("] L", Cmd::SlideLoop(BEAT), "Slide the loop a beat later"),
        (
            "[ L",
            Cmd::SlideLoop(-BEAT),
            "Slide the loop a beat earlier",
        ),
        ("] r", Cmd::RotateLoop(1), "Rotate the loop's steps later"),
        (
            "[ r",
            Cmd::RotateLoop(-1),
            "Rotate the loop's steps earlier",
        ),
        ("g s", Cmd::StartLoopHere, "Start the loop on this step"),
        ("g e", Cmd::EndLoopHere, "End the loop on this step"),
    ];

    type Drawn = ();

    /// Run a key as the program gives it to the view: a move, a key over the view, reaching
    /// another track from a selection, `zi` and `Space i`, or `K`'s list for the cell, or pass it
    /// back. A move after an operator is what the operator covers, so it's the grammar's. The
    /// count is read as the motion takes it, as `5G` goes to step 5 where `5j` moves 5. Every key
    /// the view does takes the count, as Vim's do: `3C-e` scrolls 3 rows, `5H` goes to the 5th
    /// row on screen, `3W` reaches 3 tracks on, and `M`, `zi`, `Space i` and `K`, which have no
    /// use for it, drop it.
    fn key(&mut self, cmd: Cmd, times: usize, ctx: &mut CtxMut) -> Outcome {
        let mode = ctx.modes.mode;
        let view = ctx.modes.view;
        let services = &mut *ctx.services;
        // Up in the header, its stops have the keys (decision 487).
        if let Some(stop) = self.header
            && let Some(outcome) = self.header_key(stop, cmd, times, services)
        {
            return outcome;
        }
        match cmd {
            Cmd::Move(_) if mode == Mode::OperatorPending => return Outcome::Passed,
            // `k` on the first row goes up into the header, as on a device's first row on the
            // track page it goes up into its title.
            Cmd::Move(Motion::Up) if mode == Mode::Normal && services.cursor.step == 0 => {
                self.enter_header(services);
            }
            Cmd::Move(motion) => Self::move_cursor(motion, ctx.modes.count, services),
            Cmd::GridMove { forward, snap } => {
                let skip = services.song().skip as usize;
                for _ in 0..times {
                    let by = match (snap, forward) {
                        (true, _) => {
                            let row = services.extent().row(services.cursor.step);
                            crate::app::snap_by(row, skip, forward)
                        }
                        (false, true) => skip as isize,
                        (false, false) => -(skip as isize),
                    };
                    services.move_step(by);
                }
            }
            Cmd::ViewTop | Cmd::ViewMiddle | Cmd::ViewBottom => {
                self.view_cursor(cmd, ctx.modes.count, services, view);
            }
            Cmd::HalfPageDown => self.half_page(1, ctx.modes.count, services),
            Cmd::HalfPageUp => self.half_page(-1, ctx.modes.count, services),
            Cmd::ScrollDown => self.scroll(scroll_rows(ctx.modes.count), services, view),
            Cmd::ScrollUp => self.scroll(-scroll_rows(ctx.modes.count), services, view),
            Cmd::NextTrack if mode.is_visual() => self.reach_track(times as isize, services),
            Cmd::PreviousTrack if mode.is_visual() => {
                self.reach_track(-(times as isize), services);
            }
            Cmd::ToggleTimeline => self.toggle_timeline(services),
            Cmd::ToggleInspector => self.toggle_inspector(services),
            Cmd::PickValue => return Self::field_picker(services),
            _ => return Outcome::Passed,
        }
        Outcome::Done
    }

    /// Draw the view.
    fn draw(&self, frame: &mut Frame, area: Rect, ctx: &Ctx) {
        crate::pages::phrase::draw::draw(frame, area, self, ctx);
    }

    fn column(&self, ctx: &Ctx) -> String {
        if let Some(stop) = self.header {
            return Self::header_column(stop);
        }
        match ctx.cursor().field {
            Field::Note => "Note".to_owned(),
            Field::Velocity => "Velocity".to_owned(),
            Field::Nudge => "Nudge".to_owned(),
            Field::Gate => "Gate".to_owned(),
            Field::GateLength if ctx.gate_here().and_then(|gate| gate.length).is_some() => {
                "Gate length".to_owned()
            }
            Field::GateLength => "Gate length, the track's".to_owned(),
            Field::FxCommand(slot) | Field::FxValue(slot) | Field::FxFine(slot) => {
                fx_name(ctx, slot)
            }
        }
    }

    fn hint(&self, _ctx: &Ctx) -> Option<String> {
        self.header_hint()
    }
}

/// How many rows `C-e` and `C-y` scroll: the count, or 3 without one.
fn scroll_rows(count: Option<usize>) -> isize {
    count.map_or(3, |rows| rows.max(1)) as isize
}

/// An FX cell's name: what it locks, by its group and name, and whether it's on this track, or
/// which part of an empty cell the cursor is on.
fn fx_name(ctx: &Ctx, slot: usize) -> String {
    let command = ctx.slot_here(slot).and_then(|cell| cell.command);
    match (command, ctx.track_here()) {
        (Some(FxCommand::Set(id)), Some(track)) if id.exists_on(track) => {
            format!("{}: {}", id.group(), id.name())
        }
        (Some(FxCommand::Set(id)), _) => {
            format!("{}: {}, not on this track", id.group(), id.name())
        }
        (Some(event), _) => event.meaning(),
        (None, _) if matches!(ctx.cursor().field, Field::FxValue(_)) => {
            format!("FX{} value", slot + 1)
        }
        (None, _) => format!("FX{} command", slot + 1),
    }
}

impl crate::app::App {
    /// The bars of the column selected in a Visual mode on the phrase view, with what its values
    /// were when the selection started behind them: a note, a velocity, a nudge, a gate's length
    /// or an FX value that's an amount, one column on the cursor's track. None for anything else,
    /// such as a type of gate, an FX command's name or a selection across columns.
    pub(crate) fn selection_bars(&self) -> Option<ValueBars> {
        if self.modes.view != View::Phrase || !self.modes.mode.is_visual() {
            return None;
        }
        let selection = self.current_selection();
        let cursor = self.services.cursor;
        if selection.scope.first != selection.scope.last
            || selection.scope.first != cursor.field.group()
        {
            return None;
        }
        let song = self.services.song();
        let track = song.tracks.get(cursor.track)?;
        let phrase = self.services.phrase_id()?;
        let steps = track.phrases.get(&phrase)?.steps();
        let before = self
            .selected_from
            .as_ref()
            .and_then(|from| from.tracks.get(cursor.track)?.phrases.get(&phrase))
            .map_or(steps, |phrase| phrase.steps());
        let range = selection.range;
        let column = match cursor.field {
            Field::Note => ShapeColumn::Note {
                scale: self.services.live.scale,
                writes: None,
            },
            Field::Velocity => ShapeColumn::Velocity,
            Field::Nudge => ShapeColumn::Nudge {
                most: track.phrase_speed(phrase).most_nudge(),
            },
            Field::GateLength => ShapeColumn::Length,
            Field::FxValue(slot) | Field::FxFine(slot) => {
                let command = (range.first..=range.last)
                    .filter_map(|row| steps.get(row))
                    .find_map(|step| step.fx.get(slot).and_then(|fx| fx.command))?;
                ShapeColumn::Fx { slot, command }
            }
            Field::Gate | Field::FxCommand(_) => return None,
        };
        ValueBars::of_steps(column, range, before, steps)
    }
}

#[cfg(test)]
mod tests {
    use ratatui::layout::Rect;

    use crate::widgets::pin::{app_on, assert_drawn, cut, keys, screen};

    /// A row of the screen as text.
    fn row(buffer: &ratatui::buffer::Buffer, y: u16) -> String {
        (0..buffer.area.width)
            .map(|x| buffer[(x, y)].symbol())
            .collect()
    }

    #[test]
    fn nudging_selected_velocities_shows_them_over_what_they_were_until_the_selection_ends() {
        let mut app = app_on(&["C-3 40 --- --- ---"; 8]);
        keys(&mut app, "lvjjj_");
        let shown = screen(&mut app, 163, 42);
        assert_drawn(
            &cut(&shown, Rect::new(15, 0, 24, 7)),
            &[
                " VEL 00 ─ 7F            ",
                "abbbccccccccaaaaaaaaaaaa",
                " 30─30 avg 30 4 changed ",
                "acccccccccccccccccccccca",
                " ████████▍██▏           ",
                "addddddddefffaaaaaaaaaaa",
                " ████████▍██▏           ",
                "addddddddefffaaaaaaaaaaa",
                " ████████▍██▏           ",
                "addddddddefffaaaaaaaaaaa",
                " ████████▍██▏           ",
                "addddddddefffaaaaaaaaaaa",
                "     ···· ·· ···   ··   ",
                "ggggghhhhghhgiiiiiiiiiii",
                "a fg TEXT bg MANTLE",
                "b fg TEXT bg MANTLE +BOLD",
                "c fg OVERLAY2 bg MANTLE",
                "d fg MAUVE bg MANTLE",
                "e fg MAUVE bg #75638e",
                "f fg #75638e bg MANTLE",
                "g fg TEXT bg BASE",
                "h fg OVERLAY0 bg BASE",
                "i fg OVERLAY0 bg MANTLE",
            ],
        );
        keys(&mut app, "<Esc>");
        let shown = screen(&mut app, 163, 42);
        assert!(
            row(&shown, 0).contains("Chain 00"),
            "gone with the selection"
        );
        assert!(!row(&shown, 2).contains('█'));
    }

    #[test]
    fn a_selected_fx_value_has_bars_and_its_command_or_a_gates_type_has_none() {
        let mut app = app_on(&["C-3 40 cut:40 --- ---"; 8]);
        keys(&mut app, "llllllvjjj");
        assert!(app.selection_bars().is_some(), "on CUT's value");
        keys(&mut app, "<Esc>hvjjj");
        assert!(app.selection_bars().is_none(), "on CUT's name");
        keys(&mut app, "<Esc>hhvjjj");
        assert!(app.selection_bars().is_none(), "on the gate's type");
    }

    #[test]
    fn a_selection_across_columns_has_no_bars() {
        let mut app = app_on(&["C-3 40 --- --- ---"; 8]);
        keys(&mut app, "vjjjl");
        assert!(app.selection_bars().is_none());
    }

    #[test]
    fn transposing_selected_notes_shows_the_contour_moving() {
        let mut app = app_on(&[
            "C-3 40 --- --- ---",
            "E-3 40 --- --- ---",
            "G-3 40 --- --- ---",
        ]);
        keys(&mut app, "vjj==");
        let shown = screen(&mut app, 163, 42);
        assert_drawn(
            &cut(&shown, Rect::new(12, 0, 24, 5)),
            &[
                " NOTE B-2 ─ B-3         ",
                "abbbbccccccccccaaaaaaaaa",
                " D-3─A-3 ~F#3 3 changed ",
                "acccccccccccccccccccccca",
                "      ● ●               ",
                "aaaaaadaeaaaaaaaaaaaaaaa",
                "      ┊   ● ●           ",
                "aaaaaafaaadaeaaaaaaaaaaa",
                "      ┊      ● ●        ",
                "aaaaaafaaaaaadaeaaaaaaaa",
                "a fg TEXT bg MANTLE",
                "b fg TEXT bg MANTLE +BOLD",
                "c fg OVERLAY2 bg MANTLE",
                "d fg #75638e bg MANTLE",
                "e fg MAUVE bg MANTLE",
                "f fg OVERLAY0 bg MANTLE",
            ],
        );
    }
}
