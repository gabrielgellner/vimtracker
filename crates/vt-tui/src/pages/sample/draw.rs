//! The sample page: a header, a ruler with the points and the time, the waveform, an overview of
//! the whole sample with the view shown on it, the entry's settings, the slice's under the cursor,
//! and where the cursor is.
//!
//! It's laid out for the author's screen, kitty full screen on a MacBook, 163 characters by 42. A
//! wider window gives the waveform its width, and a smaller one shows part of the page, following
//! the cursor across, rather than squeezing it. It's drawn from the page's own state and what it
//! reads of the program through a [`Ctx`].

use std::time::Instant;

use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Widget};

use crate::graphics;
use crate::input::mode::{Mode, View};
use crate::pages::Ctx;
use crate::pages::sample::freezing::{FreezeStrip, StripField};
use crate::pages::sample::placing::{Edge, Point};
use crate::pages::sample::settings::SampleSetting;
use crate::pages::sample::stretching::{StretchField, StretchStrip};
use crate::pages::sample::wave::{
    END_COLOR, LOOP_COLOR, MARK_COLOR, POINT_PIXELS, SLICE_COLOR, SLICE_PIXELS, START_COLOR,
    WARP_COLOR,
};
use crate::pages::sample::{SamplePage, Shown};
use crate::services::rendering::stretch_said;
use crate::widgets::param::{Face, ParamCell, ParamState, Tone};
use crate::widgets::setting::{CellLook, Focus};
use crate::widgets::theme;
use vt_model::recipe::{Fit, StretchSpec};
use vt_model::warp::{STEP_TICKS, tick_text};

/// The waveform's rows: 14 for each channel of a stereo sample, left above right, or 28 for a
/// mono one.
pub const WAVE_ROWS: u16 = 28;
/// The rows above the waveform: the header, a gap and the ruler.
pub(crate) const WAVE_TOP: u16 = 3;
/// The page's size on the author's screen. A smaller window shows part of it.
pub(crate) const PAGE_WIDTH: u16 = 163;
pub(crate) const PAGE_HEIGHT: u16 = WAVE_TOP + WAVE_ROWS + 5;
/// The waveform's column either side of it.
const MARGIN: u16 = 1;
/// Where a point is shown in the ruler, above its line, when the terminal isn't placing its mark
/// at the line's pixel: in a render, or while something is drawn over the page.
const POINT_MARK: char = '▾';
/// The fewest columns from one time in the ruler to the next.
const TICK_SPACING: f64 = 12.0;

/// Where the waveform is on screen, for the cursor's line and the ruler's marks, which the
/// terminal places itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WaveOnScreen {
    /// The screen column of the waveform's first column, which is off the left when the page is
    /// scrolled.
    pub left: i32,
    pub top: u16,
    /// The screen columns of the waveform in view, and how many of its rows are.
    pub columns: std::ops::Range<i32>,
    pub rows: u16,
    /// The ruler's marks, in view or not, in the order they're drawn.
    pub marks: Vec<Mark>,
    /// The frames the playheads are at, in view or not.
    pub playheads: Vec<u64>,
}

/// What kind of point a mark in the ruler is for, which gives it its colour and its tip's width.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum MarkKind {
    Start,
    End,
    Loop,
    Slice,
    /// A warp marker, whose line is dashed in the waveform.
    Warp,
}

impl MarkKind {
    pub const ALL: [Self; 5] = [Self::Start, Self::End, Self::Loop, Self::Slice, Self::Warp];

    /// Its colour, its line's in the waveform.
    pub fn color(self) -> Color {
        match self {
            Self::Start => START_COLOR,
            Self::End => END_COLOR,
            Self::Loop => LOOP_COLOR,
            Self::Slice => SLICE_COLOR,
            Self::Warp => WARP_COLOR,
        }
    }

    /// How wide its line in the waveform is, in pixels, which is how wide the mark's tip is.
    pub(crate) fn line_pixels(self) -> usize {
        match self {
            Self::Slice | Self::Warp => SLICE_PIXELS,
            _ => POINT_PIXELS,
        }
    }

    /// Its place in [`Self::ALL`].
    pub fn index(self) -> usize {
        self as usize
    }
}

/// A point's mark in the ruler: a small triangle pointing down, its tip on its line's pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mark {
    pub kind: MarkKind,
    /// Its own number among its kind's marks, which the terminal places it by: 1 for the start,
    /// the end and the loop's start, 2 for the loop's end, and one more than a slice's id, so a
    /// slice's mark keeps its number as slices before it come and go.
    pub placement: u32,
    pub frame: u64,
}

impl Mark {
    /// The pixel across its line starts at, counted from the waveform's left, for characters
    /// this wide, as the waveform draws the line. It's off the left for a frame before the view.
    pub(crate) fn line_pixel(&self, state: &SamplePage, cell_width: usize) -> i64 {
        let across = cell_width.max(1) as i128;
        ((i128::from(self.frame) - i128::from(state.first_frame())) * across)
            .div_euclid(i128::from(state.zoom.max(1))) as i64
    }

    /// The pixels across it covers, counted from the waveform's left: its first, and how many.
    /// It reaches [`mark_reach`] either side of its line.
    pub fn pixels(&self, state: &SamplePage, cell_width: usize) -> (i64, usize) {
        let reach = mark_reach(cell_width);
        (
            self.line_pixel(state, cell_width) - reach as i64,
            self.kind.line_pixels() + 2 * reach,
        )
    }
}

/// How far a mark reaches either side of its line, in pixels, for characters this wide: a third
/// of a character, so it's about as wide as `▾`, 12 pixels on the author's screen.
pub(crate) fn mark_reach(cell_width: usize) -> usize {
    (cell_width / 3).max(1)
}

/// The ruler's marks: each warp marker, each slice's start, the loop's start and end, the end and
/// the start, in that order, so the start is drawn last, over the rest where they meet, as the
/// waveform draws their lines.
pub fn marks(shown: &Shown) -> Vec<Mark> {
    let points = &shown.entry.edit.points;
    let mark = |kind, placement, frame| Mark {
        kind,
        placement,
        frame,
    };
    let mut marks: Vec<Mark> = points
        .warps
        .iter()
        .enumerate()
        .map(|(at, marker)| mark(MarkKind::Warp, at as u32 + 1, marker.frame))
        .collect();
    marks.extend(
        points
            .slices
            .iter()
            .map(|slice| mark(MarkKind::Slice, slice.id.saturating_add(1), slice.start)),
    );
    if let Some(looped) = points.loop_ {
        marks.push(mark(MarkKind::Loop, 1, looped.start));
        marks.push(mark(MarkKind::Loop, 2, looped.end));
    }
    marks.push(mark(MarkKind::End, 1, shown.end()));
    marks.push(mark(MarkKind::Start, 1, points.start));
    marks
}

/// Whether the terminal places the ruler's marks at their lines' pixels, rather than the ruler
/// drawing each as `▾` over its column: when the pictures are drawn and nothing is drawn over the
/// page, which a placed image would show through.
pub(crate) fn marks_placed(page: &SamplePage, ctx: &Ctx, now: Instant) -> bool {
    ctx.view() == View::Sample
        && page.wave_images().is_some()
        && page.cell_width.is_some()
        && !ctx.overlaid(now)
}

/// Whether the terminal places the cursor and the playheads as thin lines at their frames' pixels,
/// rather than the page drawing their columns' backgrounds: when the marks are placed and the
/// cursor is a line, as `zc` has it, so the playheads follow the cursor's style.
pub(crate) fn lines_placed(page: &SamplePage, ctx: &Ctx, now: Instant) -> bool {
    marks_placed(page, ctx, now) && page.cursor_line
}

/// The page's size in this much room: at least the author's screen's.
pub(crate) fn page_size(area: Rect) -> (u16, u16) {
    (area.width.max(PAGE_WIDTH), area.height.max(PAGE_HEIGHT))
}

/// How many columns the waveform has on a page this wide.
pub(crate) fn wave_columns(page_width: u16) -> usize {
    usize::from(page_width.saturating_sub(2 * MARGIN))
}

/// A number of frames as a time: seconds to the thousandth, with minutes from a minute up.
pub fn time(frames: u64, rate: u32) -> String {
    clock(frames as f64 / f64::from(rate.max(1)), 3)
}

/// Seconds as a time with this many decimals, as `1.250 s` or `3:05.250`.
fn clock(seconds: f64, decimals: usize) -> String {
    if seconds < 60.0 {
        format!("{seconds:.decimals$} s")
    } else {
        let minutes = (seconds / 60.0).floor();
        let rest = seconds - minutes * 60.0;
        let width = if decimals == 0 { 2 } else { decimals + 3 };
        format!("{minutes:.0}:{rest:0width$.decimals$}")
    }
}

/// A rate as the header shows it, as `44.1 kHz`.
fn rate_text(rate: u32) -> String {
    let khz = f64::from(rate) / 1000.0;
    if rate.is_multiple_of(1000) {
        format!("{khz:.0} kHz")
    } else {
        format!("{khz:.1} kHz")
    }
}

/// A time step for the ruler that leaves at least [`TICK_SPACING`] columns between its times,
/// and how many decimals it needs: 1, 2 or 5 of a power of ten below 10 seconds, and steps that
/// minutes divide into from there, as a clock's are.
fn tick_step(seconds_a_column: f64) -> (f64, usize) {
    const CLOCK: [f64; 7] = [10.0, 15.0, 30.0, 60.0, 120.0, 300.0, 600.0];
    let wanted = seconds_a_column * TICK_SPACING;
    let mut scale = 1e-6;
    while scale < 10.0 {
        for step in [1.0, 2.0, 5.0] {
            let candidate = step * scale;
            if candidate >= wanted {
                let decimals = (-candidate.log10().floor()).max(0.0) as usize;
                return (candidate, decimals);
            }
        }
        scale *= 10.0;
    }
    let step = CLOCK
        .into_iter()
        .find(|step| *step >= wanted)
        .unwrap_or(CLOCK[CLOCK.len() - 1]);
    (step, 0)
}

/// Draw the sample page, as its `Page::draw`, once it's laid out for the room and settled on what
/// it shows, giving back where its waveform is on screen, if it's drawn.
pub(crate) fn draw(
    frame: &mut Frame,
    area: Rect,
    state: &SamplePage,
    ctx: &Ctx,
) -> Option<WaveOnScreen> {
    let (width, height) = page_size(area);
    let shown = ctx.sample_shown(state);
    let page = Rect::new(0, 0, width, height);
    let mut buffer = Buffer::empty(page);
    buffer.set_style(page, theme::screen());
    match &shown {
        Ok(shown) => draw_whole(&mut buffer, page, state, ctx, shown),
        Err(why) => {
            let lines = vec![
                Line::styled("Sample", Style::new().add_modifier(Modifier::BOLD)),
                Line::raw(""),
                Line::styled(why.clone(), theme::dim()),
            ];
            Paragraph::new(lines).render(Rect::new(MARGIN, 0, width - MARGIN, 3), &mut buffer);
        }
    }
    // A window smaller than the page shows the part with the cursor's column in it.
    let cursor_column = state
        .cursor_on_screen()
        .map_or(0, |column| i32::from(MARGIN) + column as i32);
    let scroll_x = if width > area.width {
        (cursor_column - i32::from(area.width) / 2).clamp(0, i32::from(width - area.width))
    } else {
        0
    };
    let target = frame.buffer_mut();
    for y in 0..area.height.min(height) {
        for x in 0..area.width.min(width) {
            let from = Position::new(x + scroll_x as u16, y);
            if let Some(cell) = buffer.cell(from) {
                target[(area.x + x, area.y + y)] = cell.clone();
            }
        }
    }
    let shown = shown.ok()?;
    let left = i32::from(area.x) + i32::from(MARGIN) - scroll_x;
    let columns = state.columns as i32;
    let start = left.max(i32::from(area.x));
    let end = (left + columns).min(i32::from(area.right()));
    let rows = area.height.saturating_sub(WAVE_TOP).min(WAVE_ROWS);
    (rows > 0 && start < end).then(|| WaveOnScreen {
        left,
        top: area.y + WAVE_TOP,
        columns: start..end,
        rows,
        marks: marks(&shown),
        playheads: state.playheads(&shown, ctx.playheads(), ctx.playing_rates(shown.number)),
    })
}

/// The whole page, into a buffer of its size.
fn draw_whole(buffer: &mut Buffer, page: Rect, state: &SamplePage, ctx: &Ctx, shown: &Shown) {
    let rate = shown.rate();
    let bold = Style::new().add_modifier(Modifier::BOLD);
    let channels = match shown.analysis.channels() {
        1 => "mono",
        _ => "stereo",
    };
    let frames = match state.zoom {
        1 => "1 frame a column".to_owned(),
        zoom => format!("{zoom} frames a column"),
    };
    let zoom = if state.zoom == state.fit(shown.length()) {
        format!("zoom whole sample, {frames}")
    } else {
        format!("zoom {frames}")
    };
    // A recipe still rendering: the page shows, and the entry plays, what it did before.
    let pending = match ctx.render_pending(shown.number) {
        true => format!("  {} rendering", crate::widgets::glyphs::WAITING),
        false => String::new(),
    };
    let header = Line::from(vec![
        Span::styled(format!("Sample {:02X}  ", shown.number), bold),
        Span::styled(shown.entry.title(), bold),
        Span::styled(pending, theme::dim()),
        Span::styled(
            format!(
                "   {}  {}  {channels}  {zoom}",
                time(shown.length(), rate),
                rate_text(rate),
            ),
            theme::dim(),
        ),
    ]);
    let row = |y: u16| Rect::new(MARGIN, y, page.width - MARGIN, 1);
    header.render(row(0), buffer);
    // With warp markers, the bars and beats where they land, on the row above the ruler.
    if let Some(beats) = beat_row(state, shown) {
        beats.render(row(WAVE_TOP - 2), buffer);
    }
    ruler(state, ctx, shown).render(row(WAVE_TOP - 1), buffer);

    let columns = state.columns as u16;
    if let Some((wave, overview)) = state.wave_images() {
        let style = Style::new().fg(graphics::id_color(wave));
        let cursor = state.cursor_on_screen().filter(|_| !state.cursor_line);
        // The selection, as the selection's grey behind the columns it covers.
        let selected: Vec<u64> = state
            .selection()
            .map(|frames| {
                let first = state.column_of(frames.start).max(state.column);
                let last = state
                    .column_of(frames.end - 1)
                    .min(state.column + u64::from(columns.saturating_sub(1)));
                (first..=last).map(|column| column - state.column).collect()
            })
            .unwrap_or_default();
        // The playheads as their columns, where the terminal isn't placing them as lines.
        let playheads: Vec<usize> = if lines_placed(state, ctx, Instant::now()) {
            Vec::new()
        } else {
            state
                .playheads(shown, ctx.playheads(), ctx.playing_rates(shown.number))
                .into_iter()
                .filter_map(|frame| state.on_screen_column(frame))
                .collect()
        };
        for (y, line) in graphics::placeholder_lines(state.columns, usize::from(WAVE_ROWS))
            .iter()
            .enumerate()
        {
            let y = WAVE_TOP + y as u16;
            buffer.set_string(MARGIN, y, line, style);
            for column in &selected {
                buffer[(MARGIN + *column as u16, y)].set_bg(theme::SURFACE1);
            }
            for column in &playheads {
                buffer[(MARGIN + *column as u16, y)].set_bg(playhead_column());
            }
            if let Some(column) = cursor {
                let color = if state.setting.is_some() && ctx.mode() != Mode::Keys {
                    theme::dimmed(cursor_column())
                } else {
                    cursor_column()
                };
                buffer[(MARGIN + column as u16, y)].set_bg(color);
            }
        }
        let y = WAVE_TOP + WAVE_ROWS;
        let line = &graphics::placeholder_lines(state.columns, 1)[0];
        buffer.set_string(
            MARGIN,
            y,
            line,
            Style::new().fg(graphics::id_color(overview)),
        );
        // The part of the sample in view, as a band behind the overview.
        let fit = state.fit(shown.length());
        let first = state.first_frame() / fit;
        let last = (state.first_frame() + state.columns as u64 * state.zoom).div_ceil(fit);
        for column in first..last.min(u64::from(columns)) {
            buffer[(MARGIN + column as u16, y)].set_bg(theme::SURFACE0);
        }
    }
    // A freeze's strip, or the stretch's, while it's open, in place of the settings rows.
    match (&state.freeze, &state.stretch) {
        (Some(strip), _) => {
            let width = usize::from(page.width - 2 * MARGIN);
            strip_heading(strip, ctx, shown).render(row(WAVE_TOP + WAVE_ROWS + 2), buffer);
            strip_fields(strip, width).render(row(WAVE_TOP + WAVE_ROWS + 3), buffer);
        }
        (None, Some(strip)) => {
            stretch_heading(strip, ctx, shown).render(row(WAVE_TOP + WAVE_ROWS + 2), buffer);
            stretch_fields(strip, ctx, shown).render(row(WAVE_TOP + WAVE_ROWS + 3), buffer);
        }
        (None, None) => {
            settings(state, shown).render(row(WAVE_TOP + WAVE_ROWS + 2), buffer);
            slice_settings(state, shown).render(row(WAVE_TOP + WAVE_ROWS + 3), buffer);
        }
    }
    cursor_line(state, shown).render(row(WAVE_TOP + WAVE_ROWS + 4), buffer);
}

/// The background of the cursor's column, when it's shown that way: the cursor's own colour,
/// set back so the waveform reads over it.
pub fn cursor_column() -> Color {
    theme::dimmed(theme::ROSEWATER)
}

/// The background of a playhead's column, where it isn't a line: the playhead's green, set back
/// as the cursor's column is.
pub fn playhead_column() -> Color {
    theme::dimmed(theme::GREEN)
}

/// What marks a frozen region, behind the ruler's columns over it and on the strip: the colour
/// of ice, which nothing else on the page has.
pub const FROZEN_COLOR: Color = theme::SKY;

/// The ruler's columns a stretch of frames covers, of those in view.
fn columns_over(state: &SamplePage, frames: std::ops::Range<u64>) -> std::ops::Range<usize> {
    if frames.is_empty() {
        return 0..0;
    }
    let first = state.column_of(frames.start).saturating_sub(state.column);
    let last = state.column_of(frames.end - 1).checked_sub(state.column);
    match last {
        Some(last) => (first as usize).min(state.columns)..(last as usize + 1).min(state.columns),
        None => 0..0,
    }
}

/// The background of each of the ruler's columns: frozen regions' set-back ice, and the region a
/// freeze's strip has open, not yet kept, as a selection's grey.
fn ruler_backgrounds(state: &SamplePage, shown: &Shown) -> Vec<Option<Color>> {
    let mut backgrounds = vec![None; state.columns];
    let whole = 0..shown.length();
    for step in shown
        .entry
        .edit
        .recipe
        .steps
        .iter()
        .filter(|step| step.is_freeze())
    {
        // An effect turned round has its tail before the region, over the frames it swells into.
        let frames = step.marked(shown.length(), shown.rate());
        for at in columns_over(state, frames) {
            backgrounds[at] = Some(theme::dimmed(FROZEN_COLOR));
        }
    }
    if let Some(strip) = state
        .freeze
        .as_ref()
        .filter(|strip| strip.editing.is_none())
    {
        let frames = strip.range.map_or(whole, |range| range.start..range.end);
        for at in columns_over(state, frames) {
            backgrounds[at] = Some(theme::SURFACE1);
        }
    }
    backgrounds
}

/// The strip's first row: the region, the chain it goes through, and whether its render is in.
fn strip_heading(strip: &FreezeStrip, ctx: &Ctx, shown: &Shown) -> Line<'static> {
    let rate = shown.rate();
    let region = match strip.range {
        Some(range) => format!(
            " {} from {}",
            time(range.end - range.start, rate),
            time(range.start, rate)
        ),
        None => " the whole sample".to_owned(),
    };
    let heading = if strip.editing.is_some() {
        "Frozen"
    } else {
        "Freeze"
    };
    let mut spans = vec![
        Span::styled(heading, Style::new().fg(FROZEN_COLOR)),
        Span::raw(region),
        Span::raw(format!("   through {}", strip.spec.names())),
    ];
    let state = match ctx.rendered(shown.number, &strip.entry(shown)) {
        Some(true) => "   rendered: ; hears it, Enter keeps it".to_owned(),
        _ => format!("   {} rendering", crate::widgets::glyphs::WAITING),
    };
    spans.push(Span::styled(state, theme::dim()));
    Line::from(spans)
}

/// The stretch's strip's first row: what it does, and whether its render is in.
fn stretch_heading(strip: &StretchStrip, ctx: &Ctx, shown: &Shown) -> Line<'static> {
    let fit = Fit::of(
        &shown.entry.edit,
        ctx.song().millibpm,
        shown.rate(),
        shown.length(),
    );
    let mut spans = vec![
        Span::styled("Stretch", Style::new().fg(STRETCH_COLOR)),
        Span::raw(format!(
            "   {}",
            stretch_said(&strip.spec, &fit, ctx.song().millibpm)
        )),
    ];
    let state = match ctx.rendered(shown.number, &strip.entry(shown)) {
        Some(false) => format!("   {} rendering", crate::widgets::glyphs::WAITING),
        _ => "   rendered: ; hears it, Enter keeps it".to_owned(),
    };
    spans.push(Span::styled(state, theme::dim()));
    Line::from(spans)
}

/// The stretch's strip's second row: its settings, the focused one in the cursor's colours.
fn stretch_fields(strip: &StretchStrip, ctx: &Ctx, shown: &Shown) -> Line<'static> {
    let fit = Fit::of(
        &shown.entry.edit,
        ctx.song().millibpm,
        shown.rate(),
        shown.length(),
    );
    let focused = strip.focused();
    let mut spans = Vec::new();
    for field in StretchField::ALL {
        let (name, value) = strip.field_text(field, Some(&fit));
        spans.push(Span::raw(format!("{name} ")));
        let style = if field == focused {
            theme::cursor(Mode::Normal)
        } else {
            Style::new()
        };
        spans.push(Span::styled(value, style));
        spans.push(Span::raw("   "));
    }
    Line::from(spans)
}

/// What marks a stretch and a shift, on its strip and the settings row: a colour nothing else on
/// the page has, as freezing has ice's.
pub const STRETCH_COLOR: Color = theme::LAVENDER;

/// The strip's second row: `Reverse`, `Tail` and each effect's settings, the focused one in the
/// cursor's colours, as far along as the focus is.
fn strip_fields(strip: &FreezeStrip, width: usize) -> Line<'static> {
    let focused = strip.focus.min(strip.fields().len() - 1);
    // Each setting as its spans, with the effect's name before its first.
    let mut pieces: Vec<Vec<Span<'static>>> = Vec::new();
    let mut slot_shown = None;
    for (at, field) in strip.fields().into_iter().enumerate() {
        let mut spans = Vec::new();
        if let StripField::Param { slot, .. } = field
            && slot_shown != Some(slot)
        {
            slot_shown = Some(slot);
            spans.push(Span::styled(
                format!("│ {}  ", strip.spec.chain[slot].name()),
                Style::new().fg(FROZEN_COLOR),
            ));
        }
        let (name, value) = strip.field_text(field);
        spans.push(Span::raw(format!("{name} ")));
        let style = if at == focused {
            theme::cursor(Mode::Normal)
        } else {
            Style::new()
        };
        spans.push(Span::styled(value, style));
        spans.push(Span::raw("   "));
        pieces.push(spans);
    }
    let widths: Vec<usize> = pieces
        .iter()
        .map(|spans| spans.iter().map(|span| span.content.chars().count()).sum())
        .collect();
    // From the first setting that leaves the focused one in view.
    let mut first = 0;
    while first < focused && widths[first..=focused].iter().sum::<usize>() > width {
        first += 1;
    }
    let mut used = 0;
    let mut spans = Vec::new();
    for (piece, piece_width) in pieces.into_iter().zip(widths).skip(first) {
        if used + piece_width > width {
            break;
        }
        used += piece_width;
        spans.extend(piece);
    }
    Line::from(spans)
}

/// The ruler: each point's mark in its colour, over the column it's in, each slice's number in
/// hex before its mark where there's room, as Vim numbers lines, the letters naming it after its
/// mark, as `03▾a`, and the time at round steps
/// where there's room after that, faint. With the pictures drawn, the terminal places each mark
/// at its line's pixels, so the ruler leaves the columns the mark covers for it, and draws it as
/// `▾` itself only while something is drawn over the page.
fn ruler(state: &SamplePage, ctx: &Ctx, shown: &Shown) -> Line<'static> {
    let columns = state.columns;
    let placed = marks_placed(state, ctx, Instant::now());
    let mut cells: Vec<(char, Style)> = vec![(' ', Style::new()); columns];
    let mut taken = vec![false; columns];
    let on_screen = |frame: u64| {
        let column = state.column_of(frame).checked_sub(state.column)? as usize;
        (column < columns).then_some(column)
    };
    // The columns a mark covers, from its first to its last: with the pictures drawn, those its
    // pixels are in, which can be the column either side of its line's, and otherwise its line's.
    let covers = |mark: &Mark, column: usize| match state.cell_width {
        Some(across) => {
            let (first, width) = mark.pixels(state, across);
            let across = across as i64;
            let last = first + width as i64 - 1;
            (
                first.div_euclid(across).max(0) as usize,
                (last.div_euclid(across).max(0) as usize).min(columns - 1),
            )
        }
        None => (column, column),
    };
    let marks = marks(shown);
    for mark in &marks {
        if let Some(column) = on_screen(mark.frame) {
            let (first, last) = covers(mark, column);
            taken[first..=last].fill(true);
            if !placed {
                cells[column] = (POINT_MARK, Style::new().fg(mark.kind.color()));
            }
        }
    }
    // Each slice's number, in the two columns before its mark, or after it at the ruler's left
    // edge, if they're free.
    let slices: Vec<&Mark> = marks
        .iter()
        .filter(|mark| mark.kind == MarkKind::Slice)
        .collect();
    // Where the letters naming each slice can start, after its mark or a number after it.
    let mut after = vec![None; slices.len()];
    for (number, mark) in slices.iter().enumerate() {
        let Some(column) = on_screen(mark.frame) else {
            continue;
        };
        let (first, last) = covers(mark, column);
        after[number] = Some(last + 1);
        let from = first.checked_sub(2).unwrap_or(last + 1);
        if from + 2 > columns || taken[from..from + 2].iter().any(|taken| *taken) {
            continue;
        }
        let style = Style::new().fg(SLICE_COLOR);
        for (at, c) in (from..from + 2).zip(format!("{number:02X}").chars()) {
            cells[at] = (c, style);
            taken[at] = true;
        }
        if from > last {
            after[number] = Some(from + 2);
        }
    }
    // The letters naming each slice, whole after its mark if they're free, once every number is
    // in, so a slice's number before its mark wins over the letters of the slice before.
    let points = &shown.entry.edit.points;
    for (number, from) in after.into_iter().enumerate() {
        let letters = points.marks_of(number);
        let Some(from) = from.filter(|_| !letters.is_empty()) else {
            continue;
        };
        let span = from..from + letters.len();
        if span.end > columns || span.clone().any(|at| taken[at]) {
            continue;
        }
        let style = Style::new().fg(MARK_COLOR);
        for (at, letter) in span.zip(letters) {
            cells[at] = (letter, style);
            taken[at] = true;
        }
    }
    // The step each warp marker pins its sound to, after its mark, where it's free, once the
    // slices' numbers and letters are in.
    for mark in marks.iter().filter(|mark| mark.kind == MarkKind::Warp) {
        let Some(column) = on_screen(mark.frame) else {
            continue;
        };
        let Some(marker) = points.warps.get(mark.placement as usize - 1) else {
            continue;
        };
        let (_, last) = covers(mark, column);
        let label = tick_text(marker.tick);
        let span = last + 1..last + 1 + label.chars().count();
        if span.end > columns || span.clone().any(|at| taken[at]) {
            continue;
        }
        let style = Style::new().fg(WARP_COLOR);
        for (at, c) in span.zip(label.chars()) {
            cells[at] = (c, style);
            taken[at] = true;
        }
    }
    let rate = f64::from(shown.rate().max(1));
    let (step, decimals) = tick_step(state.zoom as f64 / rate);
    let first = state.first_frame() as f64 / rate;
    let mut tick = (first / step).ceil();
    loop {
        let seconds = tick * step;
        let frame = (seconds * rate).round() as u64;
        let Some(column) = state.column_of(frame).checked_sub(state.column) else {
            tick += 1.0;
            continue;
        };
        let column = column as usize;
        if column >= columns || frame >= shown.length() {
            break;
        }
        let label = format!("╵{}", clock(seconds, decimals).trim_end_matches(" s"));
        // With a column free after it, and whole, or not at all.
        let span = column..column + label.chars().count() + 1;
        if span.end <= columns && !span.clone().any(|at| taken[at]) {
            for (at, c) in span.clone().zip(label.chars()) {
                cells[at] = (c, theme::faint());
            }
            span.for_each(|at| taken[at] = true);
        }
        tick += 1.0;
    }
    let backgrounds = ruler_backgrounds(state, shown);
    Line::from(
        cells
            .into_iter()
            .zip(backgrounds)
            .map(|((c, style), background)| {
                let style = match background {
                    Some(color) => style.bg(color),
                    None => style,
                };
                Span::styled(c.to_string(), style)
            })
            .collect::<Vec<_>>(),
    )
}

/// How many columns apart the warped grid's beats are at the least, each with room for its label.
const BEAT_SPACING: f64 = 6.0;

/// The bars and beats of an entry with warp markers, each where it lands through them and its
/// label, `3` for a bar's first beat and `3.2` for its second, counted from 1 as Ableton's beat
/// ruler counts them: every beat where they're [`BEAT_SPACING`] columns apart or more, else every
/// bar, else every second, fourth or more bar, so they don't crowd. None without markers or a
/// length in steps.
pub(crate) fn warped_beats(state: &SamplePage, shown: &Shown) -> Option<Vec<(u64, String)>> {
    let points = &shown.entry.edit.points;
    let steps = shown.steps().filter(|_| !points.warps.is_empty())?;
    let length = shown.length();
    let start = points.start.min(length);
    let end = points.end_in(length);
    let beats = steps.div_ceil(4).max(1);
    let beat_ticks = 4.0 * STEP_TICKS as f64;
    let columns_a_beat = (end - start) as f64 / f64::from(beats) / state.zoom.max(1) as f64;
    let mut every = 1;
    if columns_a_beat < BEAT_SPACING {
        every = 4;
        while f64::from(every) * columns_a_beat < BEAT_SPACING && every < beats {
            every *= 2;
        }
    }
    Some(
        (0..beats)
            .step_by(every as usize)
            .map(|beat| {
                let frame = points.frame_of_tick(f64::from(beat) * beat_ticks, length, steps);
                let (bar, within) = (beat / 4 + 1, beat % 4);
                let label = if within == 0 {
                    bar.to_string()
                } else {
                    format!("{bar}.{}", within + 1)
                };
                (frame.round().max(0.0) as u64, label)
            })
            .collect(),
    )
}

/// The row above the ruler while the entry has warp markers: its bars and beats where each lands
/// through them, in the warp's yellow set back, so the grid bends over the waveform, drawn as
/// recorded, where the markers stretch the sound. Each label is whole, with a column free after
/// it, or left out.
fn beat_row(state: &SamplePage, shown: &Shown) -> Option<Line<'static>> {
    let beats = warped_beats(state, shown)?;
    let columns = state.columns;
    let mut cells: Vec<char> = vec![' '; columns];
    let mut free = 0;
    for (frame, label) in beats {
        let Some(column) = state.column_of(frame).checked_sub(state.column) else {
            continue;
        };
        let column = column as usize;
        let label = format!("╵{label}");
        let width = label.chars().count();
        if column < free || column + width > columns {
            continue;
        }
        for (at, c) in (column..).zip(label.chars()) {
            cells[at] = c;
        }
        free = column + width + 1;
    }
    let text: String = cells.into_iter().collect();
    Some(Line::from(Span::styled(
        text,
        Style::new().fg(theme::dimmed(WARP_COLOR)),
    )))
}

/// A setting's value on the rows, as a setting's cell draws it: in the cursor's colours while the
/// focus is on it, the text's if it's the slice's own, and dimmer if it's the entry's, which the
/// slice plays as. `Snap` and `Reverse`, which are off or on, are a toggle, in its own colour
/// where it's the slice's own. Its name is the row's, in the text's colour rather than a cell's
/// dim, so only the value is the cell's.
fn setting_value(state: &SamplePage, shown: &Shown, setting: SampleSetting) -> Line<'static> {
    let (value, own) = shown.setting_value(setting, state.cursor);
    let face = match setting {
        SampleSetting::Snap | SampleSetting::Reverse => Face::Toggle { on: value != 0 },
        _ => Face::Word,
    };
    let tone = if own { Tone::Plain } else { Tone::Default };
    let cell = ParamCell {
        name: setting.name().into(),
        face,
        text: setting.text(value, shown.rate()),
        place: None,
        state: ParamState::new(tone),
        // The cursor's colours are Normal's whatever the mode, as the pads leave the focus where
        // it was, and nothing is typed or jumped to here.
        look: CellLook {
            focus: Focus::at(state.setting == Some(setting), false),
            mode: Mode::Normal,
            away: false,
            typed: None,
            query: None,
            name_labels: "",
            value_label: None,
        },
    };
    cell.value()
}

/// The entry's points, each named in its colour, so the row is the waveform's key too, whether
/// points placed snap to zero crossings, how readily a sound counts as starting, how many steps it
/// lasts and how it keeps to the tempo.
fn settings(state: &SamplePage, shown: &Shown) -> Line<'static> {
    let rate = shown.rate();
    let points = &shown.entry.edit.points;
    let named = |name: &str, color: Color| Span::styled(format!("{name} "), Style::new().fg(color));
    let mut spans = vec![
        named("Start", START_COLOR),
        Span::raw(time(points.start, rate)),
        Span::raw("   "),
        named("End", END_COLOR),
        Span::raw(time(shown.end(), rate)),
        Span::raw("   "),
        named("Loop", LOOP_COLOR),
    ];
    match points.loop_ {
        Some(looped) => {
            spans.push(Span::raw(format!(
                "{} to {}",
                time(looped.start, rate),
                time(looped.end, rate)
            )));
            if looped.crossfade > 0 {
                spans.push(Span::styled(
                    format!(", crossfading {}", time(u64::from(looped.crossfade), rate)),
                    theme::dim(),
                ));
            }
        }
        None => spans.push(Span::raw("off")),
    }
    spans.push(Span::raw("   "));
    spans.push(named("Slices", SLICE_COLOR));
    spans.push(Span::raw(match points.slices.len() {
        0 => "none".to_owned(),
        count => count.to_string(),
    }));
    let marks = points.marks_in_order();
    if !marks.is_empty() {
        spans.push(Span::raw("   "));
        spans.push(named("Marks", MARK_COLOR));
        let letters: String = marks.iter().map(|(letter, _)| *letter).collect();
        spans.push(Span::raw(letters));
    }
    spans.push(Span::raw("   "));
    spans.push(Span::raw("Snap "));
    spans.extend(setting_value(state, shown, SampleSetting::Snap));
    spans.push(Span::raw("   Sens "));
    spans.extend(setting_value(state, shown, SampleSetting::Sens));
    spans.push(Span::raw("   Steps "));
    spans.extend(setting_value(state, shown, SampleSetting::Steps));
    spans.push(Span::raw("   Warp "));
    spans.extend(setting_value(state, shown, SampleSetting::Warp));
    // How finely `Spectral` stretches, while it's the warp.
    if SampleSetting::Quality.exists_on(shown) {
        spans.push(Span::raw("   Quality "));
        spans.extend(setting_value(state, shown, SampleSetting::Quality));
    }
    // What `Beats` fills a sound that ends early with, while it or a marker's warp is `Beats`.
    if SampleSetting::Fill.exists_on(shown) {
        spans.push(Span::raw("   Fill "));
        spans.extend(setting_value(state, shown, SampleSetting::Fill));
    }
    // The stretch and shift, where the sample has them, as `K` lists them.
    let strip = StretchStrip {
        number: shown.number,
        spec: StretchSpec::of(&shown.entry.edit.recipe),
        focus: 0,
        hear_when_in: false,
    };
    let shown_fields = [
        (StretchField::Stretch, strip.spec.stretches()),
        (StretchField::Shift, strip.spec.shifts()),
    ];
    for (field, has) in shown_fields {
        if has {
            let (name, value) = strip.field_text(field, None);
            spans.push(Span::styled(
                format!("   {name} "),
                Style::new().fg(STRETCH_COLOR),
            ));
            spans.push(Span::raw(value));
        }
    }
    Line::from(spans)
}

/// How the slice under the cursor plays, its own settings in the text's colour and those it plays
/// as the entry does dimmer, or the entry's own with no slices.
fn slice_settings(state: &SamplePage, shown: &Shown) -> Line<'static> {
    let mut spans = match shown.settings_slice(state.cursor) {
        Some(slice) => {
            let mut spans = vec![Span::styled(
                format!("Slice {slice:02X}"),
                Style::new().fg(SLICE_COLOR),
            )];
            let letters: Vec<String> = shown
                .entry
                .edit
                .points
                .marks_of(slice)
                .into_iter()
                .map(|letter| format!("'{letter}"))
                .collect();
            if !letters.is_empty() {
                spans.push(Span::styled(
                    format!(" {}", letters.join(" ")),
                    Style::new().fg(MARK_COLOR),
                ));
            }
            spans
        }
        None => vec![Span::styled("Whole sample", Style::new().fg(SLICE_COLOR))],
    };
    for setting in shown.settings() {
        if setting.is_entrys() {
            continue;
        }
        spans.push(Span::raw(format!("   {} ", setting.name())));
        spans.extend(setting_value(state, shown, setting));
    }
    // The step the warp marker at or before the cursor pins its sound to, where it has markers.
    if SampleSetting::Pin.exists_on(shown) {
        spans.push(Span::raw("   "));
        spans.push(Span::styled("Pin ", Style::new().fg(WARP_COLOR)));
        spans.extend(setting_value(state, shown, SampleSetting::Pin));
        // How the stretch from that marker plays: its own warp and tune, or the sound's, dimmer.
        for setting in [SampleSetting::PinWarp, SampleSetting::PinTune] {
            let name = match setting {
                SampleSetting::PinWarp => "  warp ",
                _ => "  tune ",
            };
            spans.push(Span::styled(name, Style::new().fg(WARP_COLOR)));
            spans.extend(setting_value(state, shown, setting));
        }
    }
    Line::from(spans)
}

/// Where the cursor is: its time, its frame and its slice, the point under it, which the nudges
/// and `x` act on, and the selection while there's one.
fn cursor_line(state: &SamplePage, shown: &Shown) -> Line<'static> {
    let rate = shown.rate();
    let (slice, _) = shown.slice_at(state.cursor);
    let style = if state.cursor_line {
        "a line"
    } else {
        "its column"
    };
    let mut spans = vec![
        Span::styled("Cursor ", Style::new().fg(theme::ROSEWATER)),
        Span::raw(format!(
            "{}  frame {}  ",
            time(state.cursor, rate),
            state.cursor
        )),
        Span::styled(format!("slice {slice:02X}"), Style::new().fg(SLICE_COLOR)),
    ];
    // Where it lands on the grid under `Tempo`, through the warp markers, where it has some.
    let warped = !shown.entry.edit.points.warps.is_empty();
    if let Some(tick) = shown
        .tick_at(state.cursor)
        .filter(|tick| warped && *tick >= 0.0)
    {
        spans.push(Span::raw("  "));
        spans.push(Span::styled(
            format!("step {}", tick_text(tick.round() as u64)),
            Style::new().fg(WARP_COLOR),
        ));
    }
    if let Some(point) = state.point_here(shown) {
        let (name, color) = match point {
            Point::Slice(number) => (format!("slice {number:02X}'s start"), SLICE_COLOR),
            Point::Edge(Edge::Start) => ("the start".to_owned(), START_COLOR),
            Point::Edge(Edge::End) => ("the end".to_owned(), END_COLOR),
            Point::Edge(Edge::LoopStart) => ("the loop's start".to_owned(), LOOP_COLOR),
            Point::Edge(Edge::LoopEnd) => ("the loop's end".to_owned(), LOOP_COLOR),
            Point::Warp(at) => {
                let tick = shown.entry.edit.points.warps[at].tick;
                (
                    format!("the warp marker on step {}", tick_text(tick)),
                    WARP_COLOR,
                )
            }
        };
        spans.push(Span::raw("  on "));
        spans.push(Span::styled(name, Style::new().fg(color)));
    }
    if let Some(selected) = state.selection() {
        spans.push(Span::raw(format!(
            "   Selection {} to {}, {}",
            time(selected.start, rate),
            time(selected.end, rate),
            time(selected.end - selected.start, rate)
        )));
    }
    spans.push(Span::styled(
        format!("   drawn as {style}, zc to switch"),
        theme::faint(),
    ));
    Line::from(spans)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_read_in_seconds_and_from_a_minute_in_minutes() {
        assert_eq!(time(48_000, 48_000), "1.000 s");
        assert_eq!(time(441, 44_100), "0.010 s");
        assert_eq!(time(48_000 * 185 + 12_000, 48_000), "3:05.250");
        assert_eq!(clock(65.0, 0), "1:05");
        assert_eq!(rate_text(44_100), "44.1 kHz");
        assert_eq!(rate_text(48_000), "48 kHz");
    }

    #[test]
    fn the_rulers_times_are_round_and_far_enough_apart() {
        // A column of 2048 frames at 48 kHz is about 43 ms, so 12 columns are about half a second.
        assert_eq!(tick_step(2048.0 / 48_000.0), (1.0, 0));
        let (step, decimals) = tick_step(1.0 / 48_000.0);
        assert!((step - 0.0005).abs() < 1e-12);
        assert_eq!(decimals, 4);
        // Five minutes across 161 columns: a time each half minute, as a clock has them.
        assert_eq!(tick_step(300.0 / 161.0), (30.0, 0));
        assert_eq!(tick_step(0.7), (10.0, 0));
    }
}
