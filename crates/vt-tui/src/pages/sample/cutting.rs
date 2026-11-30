//! Cutting, copying and pasting on the sample page, as edits to the entry's timeline, its list of
//! segments over files that are never written (decision 489). `d` cuts and closes the gap, `y`
//! copies, and `p` and `P` paste after or before, each over a selection, a motion, `dd` and `yy`
//! for the slice, or `d'a` up to the slice `a` names. `~` over a selection turns it round, and `.`
//! does the last change again from the cursor.
//!
//! The registers hold the segments a copy covers, never their audio, so pasting into another
//! entry plays the first entry's file there, stitching the two. The points follow each edit as
//! Vim's marks follow the text: a cut moves later points back and takes slices wholly inside it
//! with their marks, and a paste moves later points on and puts a slice point at each join. Each
//! edit is one undo step, and what's kept for it is the entry, never audio.

use std::ops::Range;

use vt_model::action::Action;
use vt_model::bank::{Segment, SliceParams, Source};
use vt_model::timeline::{FileSize, file_size};

use crate::input::bindings::{Cmd, Op};
use crate::pages::Outcome;
use crate::pages::sample::draw::time;
use crate::pages::sample::{SampleKey, SamplePage, Shown};
use crate::services::Services;

/// The register a cut or copy goes to with none named, and `p` pastes from, as Vim's `""`.
pub(crate) const UNNAMED: char = '"';

/// The register that holds the last copy, which a cut leaves alone, as Vim's `"0`.
pub(crate) const YANKED: char = '0';

/// What a register holds on the sample page: the segments of files a cut or copy covered, never
/// their frames, and the slices that started inside it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clip {
    pub segments: Vec<Segment>,
    /// Where each slice starting inside it starts, by how far into it, with its own settings,
    /// so pasting it brings them back.
    pub slices: Vec<(u64, SliceParams)>,
    /// Whether it's whole slices, from `V`, `dd`, `yy` or `d'a`, so `p` puts it after the slice
    /// the cursor is in, as Vim puts lines after the line.
    pub linewise: bool,
    /// How long it is, at the rate its entry's frames were counted at, which is `rate`.
    pub len: u64,
    pub rate: u32,
}

/// `d` or `y`, waiting for what it acts on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SampleOp {
    Cut,
    Yank,
    /// `!`, which lists the chains to freeze through.
    Freeze,
}

impl SampleOp {
    pub(crate) fn key(self) -> char {
        match self {
            Self::Cut => 'd',
            Self::Yank => 'y',
            Self::Freeze => '!',
        }
    }
}

/// How far a change reaches from the cursor, for `.` to do it again there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    /// So many frames from the cursor.
    Frames(u64),
    /// So many slices from the one the cursor is in.
    Slices(usize),
}

/// The last change to a timeline, which `.` makes again from the cursor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimelineChange {
    Cut(Reach),
    Paste {
        before: bool,
        register: char,
        times: usize,
    },
    /// What `p` over a selection put in its place.
    Replace {
        reach: Reach,
        register: char,
    },
    Reverse(Reach),
    /// A freeze, through the chain the page keeps as its last.
    Freeze(Reach),
}

impl SamplePage {
    /// What `d`, `y`, `p`, `P`, `~` over a selection, `V` and `.` do on the page, or none for
    /// another key: with an operator waiting, the key after it says what it acts on.
    pub(crate) fn timeline_key(
        &mut self,
        cmd: Cmd,
        times: u64,
        shown: &Shown,
        services: &mut Services,
    ) -> Option<Outcome> {
        if let Some((op, count)) = self.operator {
            return Some(self.after_operator(op, count, cmd, times, shown, services));
        }
        let register = self.register.take();
        let outcome = match cmd {
            Cmd::Operator(op @ (Op::Clear | Op::Copy)) => {
                let op = if op == Op::Clear {
                    SampleOp::Cut
                } else {
                    SampleOp::Yank
                };
                match self.selection() {
                    Some(selected) => {
                        let linewise = self.linewise();
                        self.end_selection();
                        self.operate(op, selected, linewise, register, shown, services);
                    }
                    None => {
                        self.operator = Some((op, times as usize));
                        self.register = register;
                    }
                }
                Outcome::Done
            }
            Cmd::Paste | Cmd::Sample(SampleKey::PasteBefore) => {
                let before = cmd != Cmd::Paste;
                let register = register.unwrap_or(UNNAMED);
                match self.selection() {
                    Some(selected) => {
                        let reach = self.reach_of(&selected, shown);
                        let linewise = self.linewise();
                        self.end_selection();
                        self.replace(selected, register, !before, linewise, shown, services);
                        self.last_change = Some(TimelineChange::Replace { reach, register });
                    }
                    None => {
                        let times = times as usize;
                        self.paste(before, register, times, shown, services);
                        self.last_change = Some(TimelineChange::Paste {
                            before,
                            register,
                            times,
                        });
                    }
                }
                Outcome::Done
            }
            Cmd::Sample(SampleKey::Freeze) => match self.selection() {
                Some(selected) => {
                    let linewise = self.linewise();
                    self.end_selection();
                    self.freeze_picker(selected, linewise, shown, services)
                }
                None => {
                    self.operator = Some((SampleOp::Freeze, times as usize));
                    Outcome::Done
                }
            },
            Cmd::Sample(SampleKey::Reverse) => {
                let selected = self.selection()?;
                let reach = self.reach_of(&selected, shown);
                self.end_selection();
                self.reverse_frames(selected, shown, services);
                self.last_change = Some(TimelineChange::Reverse(reach));
                Outcome::Done
            }
            Cmd::VisualStep => {
                match (self.anchor, self.linewise()) {
                    (Some(_), true) => self.end_selection(),
                    (Some(_), false) => self.slice_edges = Some(shown.slice_edges()),
                    (None, _) => {
                        self.anchor = Some(self.cursor);
                        self.slice_edges = Some(shown.slice_edges());
                    }
                }
                Outcome::Done
            }
            Cmd::Repeat => {
                self.repeat(times, shown, services);
                Outcome::Done
            }
            _ => {
                self.register = register;
                return None;
            }
        };
        Some(outcome)
    }

    /// The key after `d` or `y`: the same again for so many slices, as `dd` and `yy`, or a motion,
    /// from the cursor to where it lands, as Vim's `dw` or `d$`. `'` is the program's, which waits
    /// for the letter and gives it to [`SamplePage::operate_to_mark`].
    fn after_operator(
        &mut self,
        op: SampleOp,
        count: usize,
        cmd: Cmd,
        times: u64,
        shown: &Shown,
        services: &mut Services,
    ) -> Outcome {
        let doubled = matches!(
            (op, cmd),
            (SampleOp::Cut, Cmd::Operator(Op::Clear))
                | (SampleOp::Yank, Cmd::Operator(Op::Copy))
                | (SampleOp::Freeze, Cmd::Sample(SampleKey::Freeze))
        );
        if cmd == Cmd::Sample(SampleKey::Mark) {
            return Outcome::Passed;
        }
        self.operator = None;
        let register = self.register.take();
        let count = count.max(1) * times.max(1) as usize;
        if doubled {
            let selected = self.slices_from_cursor(count, shown);
            return self.operate(op, selected, true, register, shown, services);
        }
        if !is_motion(cmd) {
            services.status = format!(
                "{} takes a motion: {0}{0} for the slice, {0}w to the next sound, {0}'a up to \
                 the slice a names",
                op.key()
            );
            return Outcome::Done;
        }
        // Where the motion lands, from a copy of the page, so the page itself doesn't move.
        let mut moved = self.clone();
        moved.key_on(cmd, count as u64, None, shown, services);
        let to = moved.cursor;
        // Up and down go by whole slices, as Vim's `j` and `k` go by lines.
        let linewise = matches!(
            cmd,
            Cmd::Move(vt_model::selection::Motion::Down | vt_model::selection::Motion::Up)
        );
        // Those that land on the last frame of what they go to take it in, as Vim's `$` and `e`
        // do the last character.
        let inclusive = matches!(
            cmd,
            Cmd::Move(vt_model::selection::Motion::RowEnd)
                | Cmd::Sample(SampleKey::SoundEnd | SampleKey::LastSound)
        );
        let selected = if linewise {
            let (first, _) = shown.slice_at(self.cursor.min(to));
            let (last, _) = shown.slice_at(self.cursor.max(to));
            shown.slice(first).start..shown.slice(last).end
        } else if to >= self.cursor {
            self.cursor..to + u64::from(inclusive)
        } else {
            to..self.cursor
        };
        if selected.is_empty() {
            services.status = "That motion doesn't go anywhere from here".to_owned();
            return Outcome::Done;
        }
        self.operate(op, selected, linewise, register, shown, services)
    }

    /// `d'a`, `y'a` and `!'a`: from the slice the cursor is in to the slice `a` names, both
    /// whole, as Vim's `d'a` takes the lines from the cursor's to the mark's.
    pub(crate) fn operate_to_mark(
        &mut self,
        letter: char,
        shown: &Shown,
        services: &mut Services,
    ) -> Outcome {
        let Some((op, _)) = self.operator.take() else {
            return Outcome::Done;
        };
        let register = self.register.take();
        let points = &shown.entry.edit.points;
        let Some(marked) = points.marked(letter) else {
            services.status = format!("No slice is named {letter}: :marks lists them");
            return Outcome::Done;
        };
        let (here, _) = shown.slice_at(self.cursor);
        let (first, last) = (here.min(marked), here.max(marked));
        let selected = shown.slice(first).start..shown.slice(last).end;
        self.operate(op, selected, true, register, shown, services)
    }

    /// Whether `d` or `y` waits for what it acts on.
    pub fn operator_pending(&self) -> Option<SampleOp> {
        self.operator.map(|(op, _)| op)
    }

    /// The frames of so many slices from the one the cursor is in.
    fn slices_from_cursor(&self, count: usize, shown: &Shown) -> Range<u64> {
        let (number, here) = shown.slice_at(self.cursor);
        let last = shown.slice(number + count.max(1) - 1);
        here.start..last.end.max(here.start)
    }

    /// How far a stretch reaches, for `.`: whole slices if it's `V`'s, and frames if not.
    fn reach_of(&self, selected: &Range<u64>, shown: &Shown) -> Reach {
        if self.linewise() {
            let (first, _) = shown.slice_at(selected.start);
            let (last, _) = shown.slice_at(selected.end.saturating_sub(1));
            Reach::Slices(last - first + 1)
        } else {
            Reach::Frames(selected.end - selected.start)
        }
    }

    /// The frames a reach covers from the cursor.
    fn reach_frames(&self, reach: Reach, shown: &Shown) -> Range<u64> {
        match reach {
            Reach::Frames(frames) => self.cursor..self.cursor.saturating_add(frames),
            Reach::Slices(count) => self.slices_from_cursor(count, shown),
        }
    }

    /// `.`: the last change again from the cursor, so many times.
    fn repeat(&mut self, times: u64, shown: &Shown, services: &mut Services) {
        let Some(change) = self.last_change else {
            services.status = "No change to repeat yet".to_owned();
            return;
        };
        match change {
            TimelineChange::Cut(reach) => {
                let selected = self.reach_frames(reach, shown);
                let linewise = matches!(reach, Reach::Slices(_));
                self.cut_or_copy(SampleOp::Cut, selected, linewise, None, shown, services);
            }
            TimelineChange::Paste {
                before,
                register,
                times: was,
            } => {
                let times = if times > 1 { times as usize } else { was };
                self.paste(before, register, times, shown, services);
            }
            TimelineChange::Replace { reach, register } => {
                let selected = self.reach_frames(reach, shown);
                self.replace(
                    selected,
                    register,
                    false,
                    matches!(reach, Reach::Slices(_)),
                    shown,
                    services,
                );
            }
            TimelineChange::Reverse(reach) => {
                let selected = self.reach_frames(reach, shown);
                self.reverse_frames(selected, shown, services);
            }
            TimelineChange::Freeze(reach) => {
                let selected = self.reach_frames(reach, shown);
                self.freeze_again(selected, shown, services);
            }
        }
    }

    /// What a stretch of the timeline holds, as a register keeps it.
    fn clip(
        shown: &Shown,
        selected: &Range<u64>,
        linewise: bool,
        services: &Services,
    ) -> Option<Clip> {
        let size = sizes(services);
        let timeline = &shown.entry.edit.timeline;
        let segments = timeline.copy(selected.clone(), &size)?;
        let slices = shown
            .entry
            .edit
            .points
            .slices
            .iter()
            .filter(|slice| selected.contains(&slice.start))
            .map(|slice| (slice.start - selected.start, slice.over))
            .collect();
        Some(Clip {
            segments,
            slices,
            linewise,
            len: selected.end - selected.start,
            rate: timeline.rate(&size)?,
        })
    }

    /// Keep a clip in the register named, or else the unnamed one, and a copy in `"0` too.
    fn keep_clip(&mut self, clip: Clip, register: Option<char>, yank: bool) {
        if yank && register.is_none() {
            self.clips.insert(YANKED, clip.clone());
        }
        self.clips.insert(UNNAMED, clip.clone());
        if let Some(register) = register.filter(|register| *register != UNNAMED) {
            self.clips.insert(register, clip);
        }
    }

    /// `d`, `y` or `!` over a stretch of the timeline: `!` lists the chains to freeze it
    /// through, as a picker for the program to open.
    fn operate(
        &mut self,
        op: SampleOp,
        selected: Range<u64>,
        linewise: bool,
        register: Option<char>,
        shown: &Shown,
        services: &mut Services,
    ) -> Outcome {
        if op == SampleOp::Freeze {
            return self.freeze_picker(selected, linewise, shown, services);
        }
        self.cut_or_copy(op, selected, linewise, register, shown, services);
        Outcome::Done
    }

    /// `d` or `y` over a stretch of the timeline.
    fn cut_or_copy(
        &mut self,
        op: SampleOp,
        selected: Range<u64>,
        linewise: bool,
        register: Option<char>,
        shown: &Shown,
        services: &mut Services,
    ) {
        let selected = selected.start.min(shown.length())..selected.end.min(shown.length());
        if selected.is_empty() {
            services.status = "Nothing to take there".to_owned();
            return;
        }
        let Some(clip) = Self::clip(shown, &selected, linewise, services) else {
            services.status = not_loaded(shown);
            return;
        };
        let said = what(&clip, register, shown.rate());
        match op {
            SampleOp::Yank => {
                self.keep_clip(clip, register, true);
                self.go(selected.start, shown.length());
                services.status = format!("Copied {said}: p pastes it");
            }
            SampleOp::Freeze => {}
            SampleOp::Cut => {
                if selected.end - selected.start >= shown.length() {
                    services.status =
                        "That's all of it: a sample keeps something to play".to_owned();
                    return;
                }
                let mut entry = shown.entry.clone();
                let size = sizes(services);
                let Some(rate) = entry.edit.timeline.rate(&size) else {
                    services.status = not_loaded(shown);
                    return;
                };
                if entry.edit.timeline.cut(selected.clone(), &size).is_none() {
                    services.status = not_loaded(shown);
                    return;
                }
                let renumbered = entry.edit.points.cut(selected.clone(), shown.length());
                self.keep_clip(clip, register, false);
                follow_rate(&mut entry, rate, &size);
                put(shown.number, entry, renumbered, services);
                self.cursor = selected.start;
                let reach = if linewise {
                    let (first, _) = shown.slice_at(selected.start);
                    let (last, _) = shown.slice_at(selected.end.saturating_sub(1));
                    Reach::Slices(last - first + 1)
                } else {
                    Reach::Frames(selected.end - selected.start)
                };
                self.last_change = Some(TimelineChange::Cut(reach));
                services.status = format!("Cut {said}: p pastes it, u takes it back");
            }
        }
    }

    /// Where a paste goes: after or before the cursor, or for whole slices, after or before the
    /// slice it's in.
    fn paste_at(&self, clip: &Clip, before: bool, shown: &Shown) -> u64 {
        let at = if clip.linewise {
            let (_, slice) = shown.slice_at(self.cursor);
            if before { slice.start } else { slice.end }
        } else if before {
            self.cursor
        } else {
            self.cursor + 1
        };
        at.min(shown.length())
    }

    /// `p` or `P`: a register's clip after or before the cursor, so many times.
    fn paste(
        &mut self,
        before: bool,
        register: char,
        times: usize,
        shown: &Shown,
        services: &mut Services,
    ) {
        let Some(clip) = self.clips.get(&register).cloned() else {
            services.status = format!("Nothing in \"{register} yet: y or d puts something there");
            return;
        };
        let at = self.paste_at(&clip, before, shown);
        let mut entry = shown.entry.clone();
        let Some(renumbered) = open_with(&mut entry, at, &clip, times, shown, services) else {
            services.status = not_loaded(shown);
            return;
        };
        put(shown.number, entry, renumbered, services);
        self.cursor = at;
        let said = what(
            &clip,
            Some(register).filter(|r| *r != UNNAMED),
            shown.rate(),
        );
        let many = if times > 1 {
            format!(" {times} times")
        } else {
            String::new()
        };
        services.status = format!("Pasted {said}{many}: u takes it back");
    }

    /// `p` over a selection: the register's clip in its place, as one undo step. With `keep`, as
    /// `p` rather than `P`, what it replaced goes in the unnamed register, as Vim's does.
    fn replace(
        &mut self,
        selected: Range<u64>,
        register: char,
        keep: bool,
        linewise: bool,
        shown: &Shown,
        services: &mut Services,
    ) {
        let Some(clip) = self.clips.get(&register).cloned() else {
            services.status = format!("Nothing in \"{register} yet: y or d puts something there");
            return;
        };
        let selected = selected.start.min(shown.length())..selected.end.min(shown.length());
        let replaced = Self::clip(shown, &selected, linewise, services);
        let mut entry = shown.entry.clone();
        let size = sizes(services);
        let Some(was) = entry.edit.timeline.rate(&size) else {
            services.status = not_loaded(shown);
            return;
        };
        if entry.edit.timeline.cut(selected.clone(), &size).is_none() {
            services.status = not_loaded(shown);
            return;
        }
        let cut = entry.edit.points.cut(selected.clone(), shown.length());
        follow_rate(&mut entry, was, &size);
        let length = entry.edit.timeline.length(&size).unwrap_or(0);
        let Some(opened) = open_in(&mut entry, selected.start, &clip, 1, length, services) else {
            services.status = not_loaded(shown);
            return;
        };
        put(shown.number, entry, then(cut, opened), services);
        if keep && let Some(replaced) = replaced {
            self.clips.insert(UNNAMED, replaced);
        }
        self.cursor = selected.start;
        services.status = format!(
            "Replaced {} with {}: u takes it back",
            time(selected.end - selected.start, shown.rate()),
            what(
                &clip,
                Some(register).filter(|r| *r != UNNAMED),
                shown.rate()
            )
        );
    }

    /// `~` over a selection: its frames turned round, each segment flagged to play the other way.
    fn reverse_frames(&mut self, selected: Range<u64>, shown: &Shown, services: &mut Services) {
        let selected = selected.start.min(shown.length())..selected.end.min(shown.length());
        if selected.end - selected.start < 2 {
            services.status = "Too little to turn round".to_owned();
            return;
        }
        let mut entry = shown.entry.clone();
        let size = sizes(services);
        if entry
            .edit
            .timeline
            .reverse(selected.clone(), &size)
            .is_none()
        {
            services.status = not_loaded(shown);
            return;
        }
        let renumbered = entry.edit.points.reverse(selected.clone(), shown.length());
        put(shown.number, entry, renumbered, services);
        self.cursor = selected.start;
        services.status = format!(
            "Reversed {}: u takes it back",
            time(selected.end - selected.start, shown.rate())
        );
    }
}

/// The size of each file as the pool holds it.
fn sizes(services: &Services) -> impl Fn(&Source) -> Option<FileSize> + use<> {
    let (samples, rate) = (std::sync::Arc::clone(&services.samples), services.rate);
    move |source| file_size(&samples, source, rate)
}

/// Paste a clip so many times into an entry at a frame of what the page shows, its points
/// following, and give the numbering its slices follow.
fn open_with(
    entry: &mut vt_model::bank::BankEntry,
    at: u64,
    clip: &Clip,
    times: usize,
    shown: &Shown,
    services: &Services,
) -> Option<Option<Vec<u8>>> {
    open_in(entry, at, clip, times, shown.length(), services)
}

/// Paste a clip so many times into an entry, whose timeline is `length` frames long, at a frame,
/// its points following, and give the numbering its slices follow.
fn open_in(
    entry: &mut vt_model::bank::BankEntry,
    at: u64,
    clip: &Clip,
    times: usize,
    length: u64,
    services: &Services,
) -> Option<Option<Vec<u8>>> {
    let size = sizes(services);
    // Into nothing, as when a paste replaces all of it, it's counted at the clip's rate.
    let rate = entry.edit.timeline.rate(&size).unwrap_or(clip.rate);
    let times = times.max(1);
    let segments: Vec<Segment> = (0..times).flat_map(|_| clip.segments.clone()).collect();
    let inserted = entry.edit.timeline.insert(at, &segments, &size)?;
    let each = inserted / times as u64;
    // Where its slices start, at this entry's rate, in each copy.
    let inner: Vec<(u64, SliceParams)> = (0..times as u64)
        .flat_map(|copy| {
            clip.slices.iter().map(move |(offset, over)| {
                let offset = offset * u64::from(rate) / u64::from(clip.rate.max(1));
                (copy * each + offset, *over)
            })
        })
        .collect();
    let renumbered = entry.edit.points.open(at, inserted, &inner, length);
    follow_rate(entry, rate, &size);
    Some(renumbered)
}

/// The points at the timeline's new rate, if what it starts with now is a file at another rate.
fn follow_rate(
    entry: &mut vt_model::bank::BankEntry,
    was: u32,
    size: &impl Fn(&Source) -> Option<FileSize>,
) {
    if let Some(now) = entry.edit.timeline.rate(size)
        && now != was
    {
        entry.edit.points.rescale(was, now);
    }
}

/// The numbering slices follow through one edit and then another.
fn then(first: Option<Vec<u8>>, second: Option<Vec<u8>>) -> Option<Vec<u8>> {
    let (first, second) = (first?, second?);
    let last = second.len().checked_sub(1)?;
    Some(
        first
            .into_iter()
            .map(|at| second[usize::from(at).min(last)])
            .collect(),
    )
}

/// Put an edited entry in its place, the steps' `SLI` locks following, as one undo step.
fn put(
    number: u8,
    entry: vt_model::bank::BankEntry,
    renumbered: Option<Vec<u8>>,
    services: &mut Services,
) {
    services.apply(&Action::SetTimeline {
        number,
        entry: Box::new(entry),
        renumbered,
    });
}

/// What a clip is, as the status line says it: how long, how many slices, and where it's kept.
fn what(clip: &Clip, register: Option<char>, rate: u32) -> String {
    let long = time(
        clip.len * u64::from(rate) / u64::from(clip.rate.max(1)),
        rate,
    );
    let slices = match (clip.linewise, clip.slices.len()) {
        (true, 1) => ", a slice".to_owned(),
        (true, count) => format!(", {count} slices"),
        _ => String::new(),
    };
    let into = register.map_or(String::new(), |register| format!(" in \"{register}"));
    format!("{long}{slices}{into}")
}

/// Why an entry's timeline can't be edited: one of its files isn't loaded.
fn not_loaded(shown: &Shown) -> String {
    format!(
        "Sample {:02X}'s files aren't all loaded, so it can't be cut",
        shown.number
    )
}

/// Whether a key moves the cursor, so it can follow `d` or `y`.
fn is_motion(cmd: Cmd) -> bool {
    matches!(
        cmd,
        Cmd::Move(_)
            | Cmd::ViewTop
            | Cmd::ViewMiddle
            | Cmd::ViewBottom
            | Cmd::Sample(
                SampleKey::FirstSound
                    | SampleKey::LastSound
                    | SampleKey::NextPoint
                    | SampleKey::PreviousPoint
                    | SampleKey::NextSound
                    | SampleKey::PreviousSound
                    | SampleKey::SoundEnd
            )
    )
}
