//! Motions, targets and what operators do to the steps they cover. No terminal is needed here.

use crate::accumulator::{MOST_DEGREES, amount, amount_value};
use crate::bank::MARK_LETTERS;
use crate::condition::Condition;
use crate::constants::BEAT_STEPS;
use crate::scale::Scale;
use crate::step::{
    FxCommand, FxSlot, Gate, MAX_NOTE, MAX_PULSES, MAX_VELOCITY, MIN_NOTE, Mark, Note, Step,
};

/// One editable part of a step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Note,
    Velocity,
    /// How far the row's note part lands off its place, in the velocity's column group, as both
    /// are how the note is played.
    Nudge,
    /// The gate cell: a gate type and the row's length in pulses.
    Gate,
    /// The gate cell's length: how much of its last pulse the row's note lasts.
    GateLength,
    FxCommand(usize),
    /// An FX value's coarse digits.
    FxValue(usize),
    /// An FX value's fine digits, which only a continuous setting's has.
    FxFine(usize),
}

/// The column group of the velocity and the nudge.
pub(crate) const VELOCITY_GROUP: usize = 1;
/// The column group of the gate cell.
pub(crate) const GATE_GROUP: usize = 2;
/// The column group of the first FX slot. Each slot after it is one more.
pub const FX_GROUP: usize = 3;
/// Where the first FX slot's command is in `h l` order, after the note, velocity, nudge and the
/// gate cell's two parts. Each slot takes three places: its command, value and fine digits.
pub const FIRST_FX_ORDER: usize = 5;

impl Field {
    /// The column group this field belongs to: note, velocity, gate, then each FX slot.
    pub fn group(self) -> usize {
        match self {
            Self::Note => 0,
            Self::Velocity | Self::Nudge => VELOCITY_GROUP,
            Self::Gate | Self::GateLength => GATE_GROUP,
            Self::FxCommand(slot) | Self::FxValue(slot) | Self::FxFine(slot) => FX_GROUP + slot,
        }
    }

    /// The first field in a column group.
    pub fn of_group(group: usize) -> Self {
        match group {
            0 => Self::Note,
            VELOCITY_GROUP => Self::Velocity,
            GATE_GROUP => Self::Gate,
            slot => Self::FxCommand(slot - FX_GROUP),
        }
    }

    /// This field's position in `h l` order.
    pub fn order(self) -> usize {
        match self {
            Self::Note => 0,
            Self::Velocity => 1,
            Self::Nudge => 2,
            Self::Gate => 3,
            Self::GateLength => 4,
            Self::FxCommand(slot) => FIRST_FX_ORDER + slot * 3,
            Self::FxValue(slot) => FIRST_FX_ORDER + 1 + slot * 3,
            Self::FxFine(slot) => FIRST_FX_ORDER + 2 + slot * 3,
        }
    }

    /// The field at a position in `h l` order.
    pub fn from_order(order: usize) -> Self {
        match order {
            0 => Self::Note,
            1 => Self::Velocity,
            2 => Self::Nudge,
            3 => Self::Gate,
            4 => Self::GateLength,
            n => {
                let (slot, part) = ((n - FIRST_FX_ORDER) / 3, (n - FIRST_FX_ORDER) % 3);
                match part {
                    0 => Self::FxCommand(slot),
                    1 => Self::FxValue(slot),
                    _ => Self::FxFine(slot),
                }
            }
        }
    }
}

/// An inclusive run of steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StepRange {
    pub first: usize,
    pub last: usize,
}

impl StepRange {
    /// A range covering two steps, in either order.
    pub fn between(a: usize, b: usize) -> Self {
        Self {
            first: a.min(b),
            last: a.max(b),
        }
    }

    /// How many steps it covers.
    pub fn len(self) -> usize {
        self.last - self.first + 1
    }

    /// Always false, since a range covers at least one step.
    pub fn is_empty(self) -> bool {
        false
    }
}

/// Which columns of a step an edit covers, as a run of cells in `h l` order. A cell is finer than
/// a column group: the velocity and the nudge are one each, a gate's length is one beside its
/// gate, and a value's fine digits are one beside its command and coarse digits. A gate's cell
/// takes its length with it, and a command's its fine digits, as neither is left without them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scope {
    first: usize,
    last: usize,
}

const NOTE_CELL: usize = 0;
const VELOCITY_CELL: usize = 1;
const NUDGE_CELL: usize = 2;
const GATE_CELL: usize = 3;
const LENGTH_CELL: usize = 4;
/// The first FX slot's command and coarse digits. Its fine digits are the next cell, and each
/// slot after it takes two more.
const FX_CELL: usize = 5;

/// The cell of an FX slot's command and coarse digits.
fn slot_cell(slot: usize) -> usize {
    FX_CELL + slot * 2
}

/// The cell of an FX slot's fine digits.
fn fine_cell(slot: usize) -> usize {
    slot_cell(slot) + 1
}

/// The column group a cell is in.
fn group_of(cell: usize) -> usize {
    match cell {
        NOTE_CELL => 0,
        VELOCITY_CELL | NUDGE_CELL => VELOCITY_GROUP,
        GATE_CELL | LENGTH_CELL => GATE_GROUP,
        cell => FX_GROUP + (cell - FX_CELL) / 2,
    }
}

impl Scope {
    /// Whole steps.
    pub const WHOLE: Self = Self {
        first: 0,
        last: usize::MAX,
    };

    /// One column group, with all its parts.
    pub fn column(group: usize) -> Self {
        match group {
            0 => Self::cells(NOTE_CELL, NOTE_CELL),
            VELOCITY_GROUP => Self::cells(VELOCITY_CELL, NUDGE_CELL),
            GATE_GROUP => Self::cells(GATE_CELL, LENGTH_CELL),
            group => Self::cells(slot_cell(group - FX_GROUP), fine_cell(group - FX_GROUP)),
        }
    }

    /// What the cursor on a field covers: a velocity, a nudge, a gate's length or a value's fine
    /// digits alone, and from a gate or an FX command or value, the whole cell.
    pub fn of(field: Field) -> Self {
        match field {
            Field::Note => Self::cells(NOTE_CELL, NOTE_CELL),
            Field::Velocity => Self::cells(VELOCITY_CELL, VELOCITY_CELL),
            Field::Nudge => Self::cells(NUDGE_CELL, NUDGE_CELL),
            Field::Gate => Self::column(GATE_GROUP),
            Field::GateLength => Self::cells(LENGTH_CELL, LENGTH_CELL),
            Field::FxCommand(slot) | Field::FxValue(slot) => Self::column(FX_GROUP + slot),
            Field::FxFine(slot) => Self::cells(fine_cell(slot), fine_cell(slot)),
        }
    }

    fn cells(first: usize, last: usize) -> Self {
        Self { first, last }
    }

    /// Everything from the start of one to the end of the other, whichever comes first.
    #[must_use]
    pub fn joined(self, other: Self) -> Self {
        Self {
            first: self.first.min(other.first),
            last: self.last.max(other.last),
        }
    }

    /// Whether this covers whole steps.
    pub fn is_whole(self) -> bool {
        self == Self::WHOLE
    }

    /// The column group it's in, if it's all in one.
    pub fn group(self) -> Option<usize> {
        let group = group_of(self.first);
        (!self.is_whole() && group_of(self.last) == group).then_some(group)
    }

    /// Whether it starts at the note, so a move of its first column is a note's.
    pub fn starts_at_note(self) -> bool {
        self.first == NOTE_CELL
    }

    /// The field its first cell is.
    pub fn first_field(self) -> Field {
        field_of(self.first)
    }

    /// The field its last cell is on a step with this many FX slots, or the step's last if it
    /// reaches past it.
    pub fn last_field(self, slots: usize) -> Field {
        let end = match slots {
            0 => LENGTH_CELL,
            slots => fine_cell(slots - 1),
        };
        field_of(self.last.min(end))
    }

    /// What `>` and `<` do to it where it's one part of a column group alone, which moves as
    /// `=` and `-` move it there.
    pub fn own_shift(self) -> Option<Shift> {
        if self.first != self.last {
            return None;
        }
        match self.first {
            NUDGE_CELL => Some(Shift::Nudge),
            LENGTH_CELL => Some(Shift::Length),
            cell if cell > FX_CELL && !(cell - FX_CELL).is_multiple_of(2) => Some(Shift::Fine),
            _ => None,
        }
    }

    fn covers(self, cell: usize) -> bool {
        (self.first..=self.last).contains(&cell)
    }

    /// Whether any part of an FX slot is covered.
    fn covers_slot(self, slot: usize) -> bool {
        self.covers(slot_cell(slot)) || self.covers(fine_cell(slot))
    }
}

/// The field a cell is, a slot's command for its command and coarse digits.
fn field_of(cell: usize) -> Field {
    match cell {
        NOTE_CELL => Field::Note,
        VELOCITY_CELL => Field::Velocity,
        NUDGE_CELL => Field::Nudge,
        GATE_CELL => Field::Gate,
        LENGTH_CELL => Field::GateLength,
        cell if (cell - FX_CELL).is_multiple_of(2) => Field::FxCommand((cell - FX_CELL) / 2),
        cell => Field::FxFine((cell - FX_CELL) / 2),
    }
}

/// A row's gate with this length: its own gate kept, or one pulse of `SGL` to hold a length on
/// a row with none, which is how it played. An empty cell stays empty without a length.
fn with_length(gate: Option<Gate>, length: Option<u8>) -> Option<Gate> {
    match gate {
        Some(gate) => Some(Gate { length, ..gate }),
        None if length.is_some() => Some(Gate {
            length,
            ..Gate::default()
        }),
        None => None,
    }
}

/// A slot with these fine digits, if its command has a fine part, and as it was if not.
fn with_fine(slot: FxSlot, fine: u8) -> FxSlot {
    match slot.command.filter(|command| command.has_fine()) {
        Some(command) => FxSlot {
            value: (slot.value & 0xFF00 | u16::from(fine)).min(command.highest_value()),
            ..slot
        },
        None => slot,
    }
}

/// Where a phrase's loop sits among its stored steps. Rows count from the loop's start, so `0` is
/// always beat 1 and rows above it are negative.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Extent {
    pub start: usize,
    pub length: usize,
    pub stored: usize,
}

impl Extent {
    /// A loop over everything stored.
    pub fn whole(length: usize) -> Self {
        Self {
            start: 0,
            length,
            stored: length,
        }
    }

    /// The row a stored step shows as.
    pub fn row(self, step: usize) -> isize {
        step as isize - self.start as isize
    }

    /// Whether a stored step plays.
    pub fn plays(self, step: usize) -> bool {
        (self.start..self.start + self.length).contains(&step)
    }

    /// The stored step at a row, or the nearest one.
    pub fn step_of(self, row: isize) -> usize {
        (self.start as isize)
            .saturating_add(row)
            .clamp(0, self.last_stored() as isize) as usize
    }

    /// The last stored step.
    pub fn last_stored(self) -> usize {
        self.stored.saturating_sub(1)
    }

    /// The last step of the loop.
    fn last_played(self) -> usize {
        (self.start + self.length)
            .saturating_sub(1)
            .min(self.last_stored())
    }

    /// A number of beats, limited to what could matter here so that it can be multiplied.
    fn beats(self, count: usize) -> isize {
        count.min(self.stored + 1) as isize
    }
}

/// A cursor movement, which can also be an operator's range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    Left,
    Right,
    Down,
    Up,
    NextGroup,
    PreviousGroup,
    NextBeat,
    PreviousBeat,
    First,
    Last,
    RowStart,
    RowEnd,
}

impl Motion {
    /// Where a vertical motion lands, or the same step for a horizontal one. Motions stop at the
    /// edge of what is stored, with no wrapping. Beats and `gg` and `G` go by the loop.
    pub fn step(self, from: usize, count: Option<usize>, extent: Extent) -> usize {
        let times = count.unwrap_or(1);
        let beat = BEAT_STEPS as isize;
        let row = extent.row(from);
        match self {
            Self::Down => from.saturating_add(times).min(extent.last_stored()),
            Self::Up => from.saturating_sub(times),
            Self::NextBeat => extent.step_of((row.div_euclid(beat) + extent.beats(times)) * beat),
            Self::PreviousBeat => {
                let on_beat = row.rem_euclid(beat) == 0;
                let this = row.div_euclid(beat) + isize::from(!on_beat);
                extent.step_of((this - extent.beats(times)) * beat)
            }
            Self::First => count
                .map_or(extent.start, |n| {
                    extent.start.saturating_add(n.saturating_sub(1))
                })
                .min(extent.last_stored()),
            Self::Last => count
                .map_or(extent.last_played(), |n| {
                    extent.start.saturating_add(n.saturating_sub(1))
                })
                .min(extent.last_stored()),
            Self::Left
            | Self::Right
            | Self::NextGroup
            | Self::PreviousGroup
            | Self::RowStart
            | Self::RowEnd => from,
        }
    }

    /// Whether this moves between fields rather than steps.
    pub fn is_horizontal(self) -> bool {
        matches!(
            self,
            Self::Left
                | Self::Right
                | Self::NextGroup
                | Self::PreviousGroup
                | Self::RowStart
                | Self::RowEnd
        )
    }
}

/// A text-object-style target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// The whole loop, in the current column.
    Column,
    /// Whole steps in this beat, and `count - 1` beats after it.
    Beat,
    /// Every step in the loop.
    Phrase,
}

impl Target {
    /// The steps and columns a target covers.
    pub fn resolve(
        self,
        step: usize,
        column: Scope,
        count: Option<usize>,
        extent: Extent,
    ) -> (StepRange, Scope) {
        let whole = StepRange {
            first: extent.start.min(extent.last_stored()),
            last: extent.last_played(),
        };
        match self {
            Self::Column => (whole, column),
            Self::Phrase => (whole, Scope::WHOLE),
            Self::Beat => {
                let beat = BEAT_STEPS as isize;
                let first = extent.row(step).div_euclid(beat) * beat;
                let beats = extent.beats(count.unwrap_or(1).max(1));
                let range = StepRange {
                    first: extent.step_of(first),
                    last: extent.step_of(first + beats * beat - 1),
                };
                (range, Scope::WHOLE)
            }
        }
    }
}

/// Clear the covered fields of a step. Clearing a slot's command or coarse digits clears the
/// slot, and clearing a gate takes its length too; a length or fine digits alone go back to none.
pub(crate) fn clear_step(step: &mut Step, scope: Scope) {
    if scope.covers(NOTE_CELL) {
        step.note = Note::Empty;
    }
    if scope.covers(VELOCITY_CELL) {
        step.velocity = None;
    }
    if scope.covers(NUDGE_CELL) {
        step.nudge = 0;
    }
    if scope.covers(GATE_CELL) {
        step.gate = None;
    } else if scope.covers(LENGTH_CELL) {
        step.gate = with_length(step.gate, None);
    }
    for (index, slot) in step.fx.iter_mut().enumerate() {
        if scope.covers(slot_cell(index)) {
            *slot = FxSlot::default();
        } else if scope.covers(fine_cell(index)) {
            *slot = with_fine(*slot, 0);
        }
    }
}

/// The first value a scope covers on a step, with its slot's index.
pub fn first_value(step: &Step, scope: Scope) -> Option<FxSlot> {
    let mut slots = step.fx.iter().enumerate();
    slots
        .find(|(index, slot)| scope.covers_slot(*index) && slot.is_value())
        .map(|(_, slot)| *slot)
}

/// Set the mark on every value a scope covers on a step.
pub(crate) fn mark_step(step: &mut Step, scope: Scope, mark: Mark) {
    for (index, slot) in step.fx.iter_mut().enumerate() {
        if scope.covers_slot(index) && slot.is_value() {
            slot.mark = mark;
            *slot = slot.with_valid_mark();
        }
    }
}

/// What a value change does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shift {
    /// `>` and `<`. Whole steps move notes only. Empty fields, `OFF`, and FX names
    /// are skipped.
    Operator,
    /// `=` and `-`. The same.
    Increment,
    /// `C-a` and `C-x`. The same, but a note moves by a semitone whatever the scale.
    Chromatic,
    /// `+` and `_`. The same again in large steps: an octave, or the top hex digit.
    Large,
    /// `=` and `-` on a value's fine digits, which carry into its coarse ones past `FF` or below
    /// `00`. Only values with a fine part move.
    Fine,
    /// `+` and `_` on a value's fine digits, by 16.
    FineLarge,
    /// `=` and `-` on a gate's length, by one. Only lengths move, and an empty one starts from the
    /// track's `Gate`, on a row with a note.
    Length,
    /// `+` and `_` on a gate's length, by 16.
    LengthLarge,
    /// `=` and `-` on a nudge, by a 24th of a sixteenth. Only nudges move, and a row without one
    /// gets one only if it has a note.
    Nudge,
    /// `+` and `_` on a nudge, by a sixth of a sixteenth, `DEL`'s unit on a track at a sixteenth.
    NudgeLarge,
}

/// How many 24ths of a sixteenth one large step of a nudge is: a sixth of one, as `DEL` counts at
/// a sixteenth.
pub const LARGE_NUDGE: i32 = 4;

/// How much one large step is for a value in hex.
const LARGE_HEX: i32 = 0x10;
/// How much one large step is for a note.
const LARGE_NOTE: i32 = 12;

/// Move an FX value's coarse digits, within what its command takes, keeping its fine part. `RET`'s
/// two digits mean separate things, a fade and a rate, `ARP`'s are two notes and `RND`'s a chance
/// and a range, so each moves alone and never carries into the other, `CND`'s moves through its
/// conditions, and `ACU`'s is signed.
fn shift_fx(command: FxCommand, slot: FxSlot, by: i32, kind: Shift) -> u16 {
    let large = kind == Shift::Large;
    let coarse = slot.coarse();
    if matches!(command, FxCommand::Ret | FxCommand::Arp | FxCommand::Rnd) {
        // A large step moves the first digit, and a small one the second.
        let (first, second) = (i32::from(coarse >> 4), i32::from(coarse & 0x0F));
        let (first, second) = if large {
            ((first + by).clamp(0, 0x0F), second)
        } else {
            (first, (second + by).clamp(0, 0x0F))
        };
        return ((first << 4 | second) as u16) << 8;
    }
    // A condition moves through the list of them, so it never lands on a value that isn't one.
    if command == FxCommand::Cnd {
        let condition = Condition::from_value(coarse).unwrap_or(Condition::Fill(true));
        return u16::from(condition.moved(by, large).value()) << 8;
    }
    // An amount is signed, so it goes down through `00` to `FF`, and stops 28 either way. A large
    // step is 7, an octave of a seven-note scale.
    if command == FxCommand::Acu {
        let most = i32::from(MOST_DEGREES);
        let from = amount(coarse).map_or(0, i32::from);
        let moved = (from + by * if large { 7 } else { 1 }).clamp(-most, most);
        return u16::from(amount_value(moved as i8)) << 8;
    }
    // An `SLI` by a letter moves through the letters, as Vim's `CTRL-A` does on a letter with
    // `nrformats` taking `alpha`, and stops at `a` and `z`.
    if let Some(letter) = slot.slice_mark() {
        let first = *MARK_LETTERS.start() as i32;
        let last = *MARK_LETTERS.end() as i32;
        let moved = (letter as i32 + by).clamp(first, last);
        return u16::from(moved as u8);
    }
    let by = if large { by * LARGE_HEX } else { by };
    let moved = i32::from(coarse) + by;
    // A phase goes round, so past either end it comes back from the other.
    let wraps = command.setting().is_some_and(|id| id.entry().kind.wraps());
    let coarse = if wraps {
        moved.rem_euclid(i32::from(command.highest()) + 1)
    } else {
        moved.clamp(0, i32::from(command.highest()))
    } as u16;
    (coarse << 8 | u16::from(slot.fine())).min(command.highest_value())
}

/// Move the covered values of a step, clamping to each field's range. With a scale, a note moves
/// through it, except by a large step, as an octave stays in key, or a chromatic one. `gate` is the
/// track's `Gate`, where a length that's empty starts, and `most` the furthest its nudges go.
pub fn shift_step(
    step: &mut Step,
    scope: Scope,
    by: i32,
    kind: Shift,
    scale: Option<Scale>,
    gate: u8,
    most: i8,
) {
    let by = by.clamp(-0xFFFF, 0xFFFF);
    if matches!(kind, Shift::Nudge | Shift::NudgeLarge) {
        let by = if kind == Shift::NudgeLarge {
            by * LARGE_NUDGE
        } else {
            by
        };
        let has_note = matches!(step.note, Note::On(_));
        if scope.covers(NUDGE_CELL) && (step.nudge != 0 || has_note) {
            let most = i32::from(most);
            step.nudge = (i32::from(step.nudge) + by).clamp(-most, most) as i8;
        }
        return;
    }
    if matches!(kind, Shift::Length | Shift::LengthLarge) {
        if !scope.covers(LENGTH_CELL) {
            return;
        }
        let by = if kind == Shift::LengthLarge {
            by * LARGE_HEX
        } else {
            by
        };
        // A length belongs to a note, so a row without one gets none, though one it has moves.
        let cell = step.gate.unwrap_or_default();
        let from = match cell.length {
            Some(length) => length,
            None if matches!(step.note, Note::On(_)) => gate,
            None => return,
        };
        step.gate = Some(Gate {
            length: Some((i32::from(from) + by).clamp(0, 0xFF) as u8),
            ..cell
        });
        return;
    }
    if matches!(kind, Shift::Fine | Shift::FineLarge) {
        let by = if kind == Shift::FineLarge {
            by * LARGE_HEX
        } else {
            by
        };
        for (index, slot) in step.fx.iter_mut().enumerate() {
            if scope.covers(fine_cell(index))
                && let Some(command) = slot.command.filter(|command| command.has_fine())
            {
                let moved = i32::from(slot.value) + by;
                slot.value = moved.clamp(0, i32::from(command.highest_value())) as u16;
            }
        }
        return;
    }
    let large = kind == Shift::Large;
    if scope.covers(NOTE_CELL)
        && let Note::On(midi) = step.note
    {
        step.note = Note::On(match scale.filter(|_| !large && kind != Shift::Chromatic) {
            Some(scale) => scale.moved(midi, by),
            None => {
                let by = if large { by * LARGE_NOTE } else { by };
                (i32::from(midi) + by).clamp(i32::from(MIN_NOTE), i32::from(MAX_NOTE)) as u8
            }
        });
    }
    if scope.is_whole() {
        return;
    }
    let hex_by = if large { by * LARGE_HEX } else { by };
    if scope.covers(VELOCITY_CELL) {
        let current = i32::from(step.velocity.unwrap_or(MAX_VELOCITY));
        let moved = (current + hex_by).clamp(0, i32::from(MAX_VELOCITY));
        if step.velocity.is_some() || hex_by < 0 {
            step.velocity = Some(moved as u8);
        }
    }
    // A gate's pulses move one at a time, as there are only 8. An empty cell is one pulse.
    if scope.covers(GATE_CELL) {
        let gate = step.gate.unwrap_or_default();
        let pulses = (i32::from(gate.pulses) + by).clamp(0, i32::from(MAX_PULSES)) as u8;
        if step.gate.is_some() || pulses != gate.pulses {
            step.gate = Some(Gate { pulses, ..gate });
        }
    }
    for (index, slot) in step.fx.iter_mut().enumerate() {
        if scope.covers(slot_cell(index))
            && let Some(command) = slot.command
        {
            slot.value = shift_fx(command, *slot, by, kind);
        }
    }
}

/// Copied steps, and which columns of them count.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub scope: Scope,
    pub steps: Vec<Step>,
    /// What came from the tracks after the first, if it covered several.
    pub other_tracks: Vec<Vec<Step>>,
}

/// Why a paste was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ColumnMismatch;

/// Write a copied step's covered cells on a step, with the cursor in a column group. What's
/// empty in the copy overwrites too, unless merging, which leaves what is there alone.
fn write_step(
    target: &mut Step,
    source: &Step,
    scope: Scope,
    at_group: usize,
    merge: bool,
) -> Result<(), ColumnMismatch> {
    let from = group_of(scope.first);
    // An FX column goes on any FX column, and any other only on its own.
    let fx = from >= FX_GROUP && at_group >= FX_GROUP;
    if !fx && from != at_group {
        return Err(ColumnMismatch);
    }
    let slot_to = |slot: usize| {
        if fx {
            (slot + at_group).checked_sub(from)
        } else {
            Some(slot)
        }
    };
    let end = match source.fx.len() {
        0 => LENGTH_CELL,
        slots => fine_cell(slots - 1),
    };
    for cell in scope.first..=scope.last.min(end) {
        match cell {
            NOTE_CELL => {
                if !merge || source.note != Note::Empty {
                    target.note = source.note;
                }
            }
            VELOCITY_CELL => {
                if !merge || source.velocity.is_some() {
                    target.velocity = source.velocity;
                }
            }
            NUDGE_CELL => {
                if !merge || source.nudge != 0 {
                    target.nudge = source.nudge;
                }
            }
            GATE_CELL => {
                if !merge || source.gate.is_some() {
                    target.gate = source.gate;
                }
            }
            // With its gate, the length came with it.
            LENGTH_CELL if scope.covers(GATE_CELL) => {}
            LENGTH_CELL => {
                if !merge || source.length().is_some() {
                    target.gate = with_length(target.gate, source.length());
                }
            }
            cell => {
                let slot = (cell - FX_CELL) / 2;
                let value = source.fx[slot];
                let to = slot_to(slot)
                    .and_then(|to| target.fx.get_mut(to))
                    .ok_or(ColumnMismatch)?;
                if cell == slot_cell(slot) {
                    if !merge || value.command.is_some() {
                        *to = value;
                    }
                } else if !scope.covers(slot_cell(slot)) && (!merge || value.command.is_some()) {
                    *to = with_fine(*to, value.fine());
                }
            }
        }
    }
    Ok(())
}

/// Overwrite one step from a copied step, with the cursor in a column group. Whole-step blocks
/// replace the whole step.
pub(crate) fn paste_step(
    target: &mut Step,
    source: &Step,
    scope: Scope,
    at_group: usize,
) -> Result<(), ColumnMismatch> {
    if scope.is_whole() {
        *target = source.clone();
        return Ok(());
    }
    write_step(target, source, scope, at_group, false)
}

/// Like [`paste_step`], but what is empty in the copy leaves what is on the step alone.
pub(crate) fn merge_step(
    target: &mut Step,
    source: &Step,
    scope: Scope,
    at_group: usize,
) -> Result<(), ColumnMismatch> {
    if scope.is_whole() {
        // As far as both have FX columns, each on its own.
        let shared = source.fx.len().min(target.fx.len());
        let all = match shared {
            0 => Scope::cells(NOTE_CELL, LENGTH_CELL),
            slots => Scope::cells(NOTE_CELL, fine_cell(slots - 1)),
        };
        return write_step(target, source, all, 0, true);
    }
    write_step(target, source, scope, at_group, true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::speed::Speed;

    #[test]
    fn beat_motions_land_on_beats_and_stop_at_edges() {
        assert_eq!(Motion::NextBeat.step(1, None, Extent::whole(16)), 4);
        assert_eq!(Motion::NextBeat.step(4, Some(2), Extent::whole(16)), 12);
        assert_eq!(Motion::NextBeat.step(13, None, Extent::whole(16)), 15);
        assert_eq!(Motion::PreviousBeat.step(5, None, Extent::whole(16)), 4);
        assert_eq!(Motion::PreviousBeat.step(4, None, Extent::whole(16)), 0);
        assert_eq!(Motion::PreviousBeat.step(1, Some(9), Extent::whole(16)), 0);
        assert_eq!(Motion::Down.step(15, Some(4), Extent::whole(16)), 15);
        assert_eq!(Motion::Up.step(1, Some(4), Extent::whole(16)), 0);
    }

    #[test]
    fn a_count_on_first_and_last_goes_to_that_step() {
        assert_eq!(Motion::Last.step(0, None, Extent::whole(16)), 15);
        assert_eq!(Motion::Last.step(0, Some(5), Extent::whole(16)), 4);
        assert_eq!(Motion::First.step(9, None, Extent::whole(16)), 0);
        assert_eq!(Motion::First.step(9, Some(99), Extent::whole(16)), 15);
    }

    #[test]
    fn targets_resolve() {
        let (range, scope) = Target::Beat.resolve(5, Scope::column(1), None, Extent::whole(16));
        assert_eq!((range.first, range.last), (4, 7));
        assert!(scope.is_whole());
        let (range, _) = Target::Beat.resolve(5, Scope::column(1), Some(3), Extent::whole(16));
        assert_eq!((range.first, range.last), (4, 15));
        let (range, scope) = Target::Column.resolve(5, Scope::column(3), None, Extent::whole(16));
        assert_eq!((range.first, range.last), (0, 15));
        assert_eq!(scope, Scope::column(3));
    }

    /// Sixteen steps looping from stored step 6, in 32 stored.
    const SLID: Extent = Extent {
        start: 6,
        length: 16,
        stored: 32,
    };

    #[test]
    fn beats_count_from_the_loop_start() {
        assert_eq!(SLID.row(6), 0);
        assert_eq!(SLID.row(4), -2);
        assert_eq!(Motion::NextBeat.step(6, None, SLID), 10);
        assert_eq!(Motion::NextBeat.step(7, None, SLID), 10);
        assert_eq!(Motion::PreviousBeat.step(9, None, SLID), 6);
        assert_eq!(
            Motion::PreviousBeat.step(6, None, SLID),
            2,
            "above the loop"
        );
        assert_eq!(Motion::NextBeat.step(3, None, SLID), 6, "up to the loop");
        assert_eq!(
            Motion::PreviousBeat.step(1, None, SLID),
            0,
            "stops at the top"
        );
        assert_eq!(Motion::NextBeat.step(30, Some(usize::MAX), SLID), 31);
    }

    #[test]
    fn first_and_last_go_by_the_loop_and_their_count_by_row() {
        assert_eq!(Motion::First.step(20, None, SLID), 6);
        assert_eq!(Motion::Last.step(0, None, SLID), 21);
        assert_eq!(Motion::First.step(0, Some(3), SLID), 8);
        assert_eq!(Motion::Last.step(0, Some(usize::MAX), SLID), 31);
    }

    fn shifted(text: &str, by: i32, kind: Shift) -> String {
        let mut step: Step = text.parse().unwrap();
        shift_step(&mut step, Scope::column(FX_GROUP), by, kind, None, 0xFF, 11);
        step.to_string()
    }

    fn nudged(text: &str, by: i32, kind: Shift) -> String {
        nudged_at(text, by, kind, Speed::Sixteenth)
    }

    fn nudged_at(text: &str, by: i32, kind: Shift, speed: Speed) -> String {
        let mut step: Step = text.parse().unwrap();
        let scope = Scope::column(VELOCITY_GROUP);
        shift_step(&mut step, scope, by, kind, None, 0xFF, speed.most_nudge());
        step.to_string()
    }

    #[test]
    fn a_nudge_moves_alone_within_just_under_half_a_step() {
        assert_eq!(nudged("C-3 64", 1, Shift::Nudge), "C-3 64 +1");
        assert_eq!(nudged("C-3 64 +1", -2, Shift::Nudge), "C-3 64 -1");
        assert_eq!(
            nudged("C-3 64 -1", 1, Shift::Nudge),
            "C-3 64",
            "0 is on the grid"
        );
        assert_eq!(nudged("C-3 64", 1, Shift::NudgeLarge), "C-3 64 +4");
        assert_eq!(nudged("C-3 64 +9", 1, Shift::NudgeLarge), "C-3 64 +B");
        assert_eq!(nudged("C-3 64", -9, Shift::NudgeLarge), "C-3 64 -B");
        assert_eq!(
            nudged("--- -- cut:40", 1, Shift::Nudge),
            "--- -- cut:40",
            "a row with no note gets no nudge"
        );
        assert_eq!(
            nudged("--- -- +2 cut:40", 1, Shift::Nudge),
            "--- -- +3 cut:40",
            "but one it has moves"
        );
        // The velocity moves on its own part, and keeps the nudge.
        assert_eq!(nudged("C-3 60 +2", 1, Shift::Increment), "C-3 61 +2");
    }

    #[test]
    fn a_nudge_moves_as_far_as_its_tracks_speed_lets_it() {
        let quarter = |text, by, kind| nudged_at(text, by, kind, Speed::Quarter);
        assert_eq!(quarter("C-3 64 +B", 1, Shift::Nudge), "C-3 64 +C");
        assert_eq!(quarter("C-3 64", 20, Shift::NudgeLarge), "C-3 64 +2F");
        assert_eq!(quarter("C-3 64", -20, Shift::NudgeLarge), "C-3 64 -2F");
        let fast = |text, by, kind| nudged_at(text, by, kind, Speed::ThirtySecond);
        assert_eq!(fast("C-3 64", 9, Shift::Nudge), "C-3 64 +5");
        assert_eq!(
            fast("C-3 64 -B", 1, Shift::Nudge),
            "C-3 64 -5",
            "kept to its range"
        );
    }

    #[test]
    fn the_velocity_group_copies_and_clears_the_nudge_with_it() {
        let mut step: Step = "C-3 60 -3 SGL2".parse().unwrap();
        let source: Step = "D-3 70 +5".parse().unwrap();
        let velocity = Scope::column(VELOCITY_GROUP);
        merge_step(&mut step, &"D-3 -- +5".parse().unwrap(), velocity, 1).unwrap();
        assert_eq!(
            step.to_string(),
            "C-3 60 +5 SGL2",
            "a merge keeps what's empty"
        );
        paste_step(&mut step, &source, velocity, 1).unwrap();
        assert_eq!(step.to_string(), "C-3 70 +5 SGL2");
        clear_step(&mut step, velocity);
        assert_eq!(step.to_string(), "C-3 -- SGL2");
    }

    fn lengthened(text: &str, by: i32, kind: Shift, gate: u8) -> String {
        let mut step: Step = text.parse().unwrap();
        shift_step(
            &mut step,
            Scope::column(GATE_GROUP),
            by,
            kind,
            None,
            gate,
            11,
        );
        step.to_string()
    }

    #[test]
    fn a_length_moves_alone_and_an_empty_one_starts_from_the_tracks_gate() {
        assert_eq!(
            lengthened("C-3 -- SGL2 80", 1, Shift::Length, 0xFF),
            "C-3 -- SGL2 81"
        );
        assert_eq!(
            lengthened("C-3 -- SGL2 80", -1, Shift::LengthLarge, 0xFF),
            "C-3 -- SGL2 70"
        );
        assert_eq!(
            lengthened("C-3 --", -1, Shift::Length, 0x80),
            "C-3 -- SGL1 7F"
        );
        assert_eq!(
            lengthened("C-3 -- SGL1 FF", 1, Shift::LengthLarge, 0x80),
            "C-3 -- SGL1 FF"
        );
        assert_eq!(
            lengthened("C-3 -- SGL1 05", -1, Shift::LengthLarge, 0x80),
            "C-3 -- SGL1 00"
        );
        assert_eq!(
            lengthened("--- -- RST4", 1, Shift::Length, 0x80),
            "--- -- RST4",
            "a row with no note gets no length"
        );
        // The pulses move on the gate's own part, and keep the length.
        assert_eq!(
            lengthened("C-3 -- SGL2 80", 1, Shift::Increment, 0xFF),
            "C-3 -- SGL3 80"
        );
    }

    #[test]
    fn a_fine_nudge_carries_into_the_coarse_digits_and_a_coarse_one_keeps_the_fine() {
        assert_eq!(shifted("--- -- cut:40FF", 1, Shift::Fine), "--- -- cut:41");
        assert_eq!(
            shifted("--- -- cut:4100", -1, Shift::Fine),
            "--- -- cut:40FF"
        );
        assert_eq!(
            shifted("--- -- cut:4012", 1, Shift::Increment),
            "--- -- cut:4112"
        );
        assert_eq!(
            shifted("--- -- cut:4012", 1, Shift::FineLarge),
            "--- -- cut:4022"
        );
        // At the top the fine part is 00, and at the bottom nothing goes below.
        assert_eq!(shifted("--- -- cut:FF", 1, Shift::Fine), "--- -- cut:FF");
        assert_eq!(
            shifted("--- -- cut:FE80", 1, Shift::Increment),
            "--- -- cut:FF"
        );
        assert_eq!(shifted("--- -- cut:00", -1, Shift::Fine), "--- -- cut:00");
        // A phase goes round.
        assert_eq!(
            shifted("--- -- mod4.phase:FF", 1, Shift::Increment),
            "--- -- mod4.phase:00"
        );
        assert_eq!(
            shifted("--- -- mod4.phase:00", -1, Shift::Increment),
            "--- -- mod4.phase:FF"
        );
        // An event or a list has no fine part, so a fine nudge leaves it.
        assert_eq!(shifted("--- -- del:10", 1, Shift::Fine), "--- -- del:10");
    }

    #[test]
    fn a_list_can_hold_but_not_glide() {
        let mut step: Step = "--- -- 1.distort.bits:03".parse().unwrap();
        mark_step(&mut step, Scope::column(FX_GROUP), Mark::Glide);
        assert_eq!(step.fx[0].mark, Mark::Lock);
        mark_step(&mut step, Scope::column(FX_GROUP), Mark::Hold);
        assert_eq!(step.fx[0].mark, Mark::Hold);
    }

    #[test]
    fn line_motions_cross_the_loop_edges() {
        assert_eq!(Motion::Down.step(21, None, SLID), 22);
        assert_eq!(Motion::Up.step(6, None, SLID), 5);
        assert_eq!(Motion::Down.step(31, Some(4), SLID), 31);
    }

    #[test]
    fn targets_cover_the_loop_and_beats_from_its_start() {
        let (range, _) = Target::Phrase.resolve(0, Scope::column(0), None, SLID);
        assert_eq!((range.first, range.last), (6, 21));
        let (range, scope) = Target::Column.resolve(25, Scope::column(1), None, SLID);
        assert_eq!((range.first, range.last), (6, 21));
        assert_eq!(scope, Scope::column(1));
        let (range, _) = Target::Beat.resolve(7, Scope::column(0), None, SLID);
        assert_eq!((range.first, range.last), (6, 9));
        let (range, _) = Target::Beat.resolve(4, Scope::column(0), None, SLID);
        assert_eq!((range.first, range.last), (2, 5), "a beat above the loop");
    }

    #[test]
    fn field_order_and_groups_round_trip() {
        for order in 0..12 {
            assert_eq!(Field::from_order(order).order(), order);
        }
        assert_eq!(Field::from_order(2), Field::Nudge);
        assert_eq!(Field::Nudge.group(), VELOCITY_GROUP);
        assert_eq!(Field::from_order(4), Field::GateLength);
        assert_eq!(Field::GateLength.group(), GATE_GROUP);
        assert_eq!(Field::from_order(7), Field::FxFine(0));
        assert_eq!(Field::from_order(8), Field::FxCommand(1));
        assert_eq!(Field::FxFine(1).group(), 4);
        assert_eq!(Field::FxValue(1).group(), 4);
        assert_eq!(Field::of_group(4), Field::FxCommand(1));
        assert_eq!(Field::of_group(GATE_GROUP), Field::Gate);
        assert_eq!(Field::from_order(3), Field::Gate);
    }
}
