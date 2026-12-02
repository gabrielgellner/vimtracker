//! What the app's test files share: an app to drive, keys to press, and ways to read the
//! screen. Each file uses some of them.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use ratatui::crossterm::event::KeyCode;
use ratatui::style::Color;
use vt_engine::engine::Engine;
use vt_engine::link::{Realtime, connect};
use vt_engine::published::Published;
use vt_model::samples::SamplePool;
use vt_model::song::{Phrase, Song};
use vt_model::step::{Note, Step};
use vt_tui::app::App;
use vt_tui::input::keys::{Key, parse_sequence};
use vt_tui::input::mode::View;

mod recording;
mod roto;
mod shape;
pub use recording::*;
pub use roto::*;
pub use shape::*;

/// The shape seed every test's app starts from. The app draws a new one each session, so a
/// test that reads a fill's contents would pass or fail with the draw (#1032).
pub const SHAPE_SEED: u64 = 0;

/// `App::new` with the session's shape seed pinned to `SHAPE_SEED`. Every test builds its app
/// through this, never `App::new` itself.
pub fn new_app(
    song: Song,
    folder: Option<PathBuf>,
    samples: Arc<SamplePool>,
    handle: vt_engine::link::Handle,
    rate: u32,
) -> App {
    let mut app = App::new(song, folder, samples, handle, rate);
    app.services.shape_seed = SHAPE_SEED;
    app
}

pub fn app() -> (App, Realtime) {
    app_for(Song::new(2))
}

/// An app on this song, with no samples, connected to an engine at 48 kHz.
pub fn app_for(song: Song) -> (App, Realtime) {
    let samples = Arc::new(SamplePool::default());
    let version = Arc::new(Published::new(Arc::new(song.clone()), Arc::clone(&samples)));
    let (handle, realtime) = connect(Engine::new(48_000, version));
    (new_app(song, None, samples, handle, 48_000), realtime)
}

/// One track, its phrase these steps.
pub fn app_with(steps: &[&str]) -> (App, Realtime) {
    let mut song = Song::new(1);
    let steps: Vec<Step> = steps.iter().map(|s| s.parse().unwrap()).collect();
    song.tracks[0]
        .phrases
        .insert(0, Arc::new(Phrase::from_steps(steps)));
    app_for(song)
}

/// The steps of the phrase under the cursor on the first track, as text.
pub fn steps(app: &App) -> Vec<String> {
    let id = app.services.phrase_id().unwrap();
    app.song().tracks[0].phrases[&id]
        .steps()
        .iter()
        .map(ToString::to_string)
        .collect()
}

/// Type keys. `<Esc>`, `<Enter>`, `<BS>` and `<Down>` are written out, and `^x` means control.
pub fn keys(app: &mut App, text: &str) {
    let now = Instant::now();
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if let Some(tail) = rest.strip_prefix("<Esc>") {
            app.key(Key::new(KeyCode::Esc), now);
            rest = tail;
        } else if let Some(tail) = rest.strip_prefix("<Enter>") {
            app.key(Key::new(KeyCode::Enter), now);
            rest = tail;
        } else if let Some(tail) = rest.strip_prefix("<BS>") {
            app.key(Key::new(KeyCode::Backspace), now);
            rest = tail;
        } else if let Some(tail) = rest.strip_prefix("<Down>") {
            app.key(Key::new(KeyCode::Down), now);
            rest = tail;
        } else if let Some(tail) = rest.strip_prefix('^') {
            let c = tail.chars().next().unwrap();
            app.key(
                Key {
                    ctrl: true,
                    ..Key::char(c)
                },
                now,
            );
            rest = &tail[c.len_utf8()..];
        } else {
            app.key(Key::char(c), now);
            rest = &rest[c.len_utf8()..];
        }
    }
}

pub fn press(app: &mut App, keys: &str) {
    let now = Instant::now();
    for c in keys.chars() {
        app.key(Key::char(c), now);
    }
}

/// Press and let go of each key in turn, as typing does, so a key typed twice isn't taken as
/// held. Each is let go the moment it's pressed, so a key that lasts while it's held, as `;` does,
/// is a tap however slowly the test runs. With `press` it's held until the next such key goes
/// down, a tap or a hold by how long the test took in between.
pub fn tap(app: &mut App, keys: &str) {
    let now = Instant::now();
    for c in keys.chars() {
        app.key(Key::char(c), now);
        app.key_released(Key::char(c), now);
    }
}

/// An item as a list shows it: its name, and its meaning beside it.
pub fn listed(item: &vt_tui::overlays::picker::Item) -> String {
    if item.meaning.is_empty() {
        item.label.clone()
    } else {
        format!("{}  {}", item.label, item.meaning)
    }
}

pub fn special(app: &mut App, code: KeyCode) {
    app.key(Key::new(code), Instant::now());
}

pub fn command(app: &mut App, line: &str) {
    press(app, ":");
    press(app, line);
    special(app, KeyCode::Enter);
}

pub fn folder() -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let path = std::env::temp_dir().join(format!(
        "vt-tui-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&path);
    path
}

/// Run the audio side for a block.
pub fn block(realtime: &mut Realtime, app: &mut App) {
    let mut out = vec![0.0; 512];
    realtime.process(&mut out);
    app.tick();
}

/// A one-frame WAV, whose value comes from its name, so files of different names are different
/// files to the bank, which knows a file by its content.
pub fn wav(path: &std::path::Path) {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 48_000,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let name = path.file_name().unwrap().to_string_lossy();
    let value = name.bytes().fold(1000_i16, |value, byte| {
        value.wrapping_mul(31).wrapping_add(i16::from(byte))
    });
    let mut writer = hound::WavWriter::create(path, spec).unwrap();
    writer.write_sample(value).unwrap();
    writer.finalize().unwrap();
}

/// The phrase view, wide enough for the grid and a few of the overview's five-cell columns.
pub fn screen(app: &App) -> ratatui::buffer::Buffer {
    let backend = ratatui::backend::TestBackend::new(100, 24);
    let mut terminal = ratatui::Terminal::new(backend).unwrap();
    terminal
        .draw(|frame| vt_tui::run::draw_view(frame, frame.area(), app, View::Phrase))
        .unwrap();
    terminal.backend().buffer().clone()
}

/// A kit file beside its sounds, returning the kit's path.
pub fn kit_file() -> PathBuf {
    let root = folder();
    let sounds = root.join("drums");
    std::fs::create_dir_all(&sounds).unwrap();
    wav(&sounds.join("kick.wav"));
    wav(&sounds.join("snare.wav"));
    wav(&sounds.join("hat.wav"));
    let kit = root.join("909.ron");
    std::fs::write(
        &kit,
        r#"(format_version: 1, sounds: [
            (path: "drums/snare.wav"),
            (path: "drums/kick.wav"),
            (path: "drums/hat.wav"),
        ])"#,
    )
    .unwrap();
    kit
}

/// The file a track's sampler plays, through the bank.
pub fn file_of(song: &Song, track: usize) -> Option<String> {
    let number = song.tracks.get(track)?.sample();
    let entry = song.bank.get(number)?;
    Some(entry.source()?.path.clone())
}

pub fn sample_of(app: &App, track: usize) -> Option<String> {
    file_of(app.song(), track)
}

/// Choose a machine with `K` on the Sound page's Machine row, by typing its name.
pub fn choose_machine(app: &mut App, name: &str) {
    press(app, " 5gg");
    press(app, "K");
    press(app, name);
    special(app, KeyCode::Enter);
}

/// Run the audio side long enough to act on what was sent, and return the loudest sample.
pub fn loudest(realtime: &mut Realtime, frames: usize) -> f32 {
    let mut out = vec![0.0_f32; frames * 2];
    realtime.process(&mut out);
    out.iter().fold(0.0, |a, b| a.max(b.abs()))
}

pub fn with_a_sound(app: &mut App) {
    let dir = folder();
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("tone.wav");
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 48_000,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(&path, spec).unwrap();
    for _ in 0..48_000 {
        writer.write_sample(16_000_i16).unwrap();
    }
    writer.finalize().unwrap();
    command(app, &format!("sample {}", path.display()));
    // Its analysis sends a version of its own when it's done, which could otherwise come in
    // between a test's edit and the audio that hears it, on whichever frame the thread finishes.
    app.services.finish_analysis();
}

/// A selected 4-step track beside a 2-step track and an 8-step track, whose steps are numbered by
/// their notes.
pub fn tracks_of_different_lengths() -> (App, Realtime) {
    let mut song = Song::new(3);
    for (id, length) in [(0, 4), (1, 2), (2, 8)] {
        let mut phrase = Phrase::new(length);
        for step in 0..length {
            *phrase.step_mut(step).unwrap() = Step {
                note: Note::On(60 + step as u8),
                ..Step::default()
            };
        }
        song.tracks[id].phrases.insert(0, Arc::new(phrase));
    }
    let samples = Arc::new(SamplePool::default());
    let version = Arc::new(Published::new(Arc::new(song.clone()), Arc::clone(&samples)));
    let (handle, realtime) = connect(Engine::new(48_000, version));
    (new_app(song, None, samples, handle, 48_000), realtime)
}

/// From anywhere in `Mod 1`'s title, at the top of the Mod page, to the type of one of the LFOs
/// a new track's last three slots are: to the end of `Mod 1`'s title, across to `Mod 4`'s on the
/// right, and down that column a device at a time.
pub fn to_lfo(lfo: usize) -> String {
    format!("$l{}", "}".repeat(lfo))
}

/// A device's title on the track page, by its name, from its frame's corner to the other, as
/// `╭─ Mod 4     LFO  Free  → Cut ───…╮` with its switch after its name, drawn as wide as the author's screen has room for.
pub fn device_title(app: &App, identity: &str) -> String {
    let (width, height) = (150, 40);
    let backend = ratatui::backend::TestBackend::new(width, height);
    let mut terminal = ratatui::Terminal::new(backend).unwrap();
    terminal
        .draw(|frame| vt_tui::run::draw_view(frame, frame.area(), app, View::Track))
        .unwrap();
    let buffer = terminal.backend().buffer().clone();
    let start = format!("╭─ {identity} ");
    (0..height)
        .map(|y| {
            (0..width)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
        })
        .find_map(|line| {
            let at = line.find(&start)?;
            let end = line[at..].find('╮')? + at;
            Some(line[at..end + '╮'.len_utf8()].to_owned())
        })
        .unwrap_or_else(|| panic!("{identity}'s title"))
}

/// Start typing a value, type it and enter it.
pub fn typed(app: &mut App, text: &str) {
    press(app, "i");
    press(app, text);
    special(app, KeyCode::Enter);
}

/// The rack the helpers draw: Gen while it shows, and the track page otherwise.
fn rack_view(app: &App) -> View {
    if app.modes.view == View::Gen {
        View::Gen
    } else {
        View::Track
    }
}

/// Everything the track page draws, or Gen while it shows, a line at a time.
pub fn track_page_text(app: &App) -> Vec<String> {
    let backend = ratatui::backend::TestBackend::new(80, 16);
    let mut terminal = ratatui::Terminal::new(backend).unwrap();
    terminal
        .draw(|frame| vt_tui::run::draw_view(frame, frame.area(), app, rack_view(app)))
        .unwrap();
    let buffer = terminal.backend().buffer().clone();
    (0..16)
        .map(|y| (0..80).map(|x| buffer[(x, y)].symbol()).collect())
        .collect()
}

pub fn alt(app: &mut App, name: &str) {
    app.key(parse_sequence(name).unwrap()[0], Instant::now());
}

/// A key with Cmd, pressed and let go as the terminal sends it, through the check that drops
/// unbound Cmd keys.
pub fn with_cmd(app: &mut App, name: &str) {
    use ratatui::crossterm::event::KeyEventKind;
    let key = parse_sequence(name).unwrap()[0];
    let now = Instant::now();
    app.key_event(key, KeyEventKind::Press, now);
    app.key_event(key, KeyEventKind::Release, now);
}

/// The track page's lines, or Gen's while it shows, drawn as wide and tall as the page is beside
/// the main meter at 163x42.
pub fn fx_page_text(app: &App) -> Vec<String> {
    let backend = ratatui::backend::TestBackend::new(150, 40);
    let mut terminal = ratatui::Terminal::new(backend).unwrap();
    terminal
        .draw(|frame| vt_tui::run::draw_view(frame, frame.area(), app, rack_view(app)))
        .unwrap();
    let buffer = terminal.backend().buffer().clone();
    (0..40)
        .map(|y| (0..150).map(|x| buffer[(x, y)].symbol()).collect())
        .collect()
}

/// A slot's title as the FX page writes it on its frame's top: its digit, its bypass's toggle, on
/// or off, three cells with the plain spaces its picture covers, or on an empty slot the room for
/// one, then what's after it.
pub fn slot_title(slot: usize, switch: Option<bool>, controls: &str) -> String {
    use vt_tui::widgets::toggle;
    let switch = match switch {
        Some(on) => toggle::text(on),
        None => " ".repeat(toggle::WIDTH),
    };
    format!("╭─ {}  {switch} {controls}", slot + 1)
}

/// A mod slot's title, as `device_title` gives it: its name, its switch on or off, three cells
/// with the plain spaces its picture covers, then what follows, its type, mode and destination.
pub fn modulator_title(identity: &str, on: bool, controls: &str) -> String {
    let switch = vt_tui::widgets::toggle::text(on);
    format!("╭─ {identity}  {switch} {controls}")
}

/// The chain the FX page's design shows: Glue, EQ3, an Overdrive and a Delay, with the cursor back
/// on the first slot's effect.
pub fn four_devices(app: &mut App) {
    for (effect, kind) in [
        ("Comp", "=="),
        ("EQ3", ""),
        ("Distort", "---"),
        ("Delay", ""),
    ] {
        press(app, "K");
        press(app, effect);
        special(app, KeyCode::Enter);
        press(app, &format!("l{kind}h}}"));
    }
    press(app, "gg");
}

/// Run a block of audio and the frame after it, so the callback has the song as it is and the
/// latest report is of it, as it is a frame after an edit. A test can then put its own live values
/// in, which the bars draw against the song as it is.
pub fn catch_up(app: &mut App, realtime: &mut vt_engine::link::Realtime) {
    let mut out = vec![0.0; 256 * 2];
    realtime.process(&mut out);
    app.tick();
}

pub fn on_fx_page() -> (App, vt_engine::link::Realtime) {
    let (mut app, realtime) = app();
    press(&mut app, " 5LL");
    (app, realtime)
}

pub fn status_line(app: &App) -> String {
    let backend = ratatui::backend::TestBackend::new(160, 2);
    let mut terminal = ratatui::Terminal::new(backend).unwrap();
    terminal
        .draw(|frame| vt_tui::screen::status::draw(frame, frame.area(), app))
        .unwrap();
    let buffer = terminal.backend().buffer().clone();
    (0..160).map(|x| buffer[(x, 0)].symbol()).collect()
}

/// A PNG's chunk, by its name.
pub fn png_chunk(png: &[u8], name: &[u8; 4]) -> Vec<u8> {
    let mut at = 8;
    while at + 8 <= png.len() {
        let length = u32::from_be_bytes(png[at..at + 4].try_into().unwrap()) as usize;
        if &png[at + 4..at + 8] == name {
            return png[at + 8..at + 8 + length].to_vec();
        }
        at += 12 + length;
    }
    panic!("no {name:?} chunk")
}

/// A PNG's width and height in pixels.
pub fn png_size(png: &[u8]) -> (u32, u32) {
    let header = png_chunk(png, b"IHDR");
    let number = |at: usize| u32::from_be_bytes(header[at..at + 4].try_into().unwrap());
    (number(0), number(4))
}

/// The track page, or Gen while it shows, drawn as wide and tall as the page is beside the main
/// meter at 163x42.
pub fn track_page_buffer(app: &App) -> ratatui::buffer::Buffer {
    let backend = ratatui::backend::TestBackend::new(150, 40);
    let mut terminal = ratatui::Terminal::new(backend).unwrap();
    terminal
        .draw(|frame| vt_tui::run::draw_view(frame, frame.area(), app, rack_view(app)))
        .unwrap();
    terminal.backend().buffer().clone()
}

/// Where two drawings of the same page differ, which should be only toggles flipped: every other
/// cell's character is the same, so nothing has moved, and every toggle in either is its glyph
/// then two plain spaces in its colours, three cells, which its picture covers. Gives the cells
/// that flipped.
pub fn toggles_flipped(
    before: &ratatui::buffer::Buffer,
    after: &ratatui::buffer::Buffer,
) -> Vec<(u16, u16)> {
    use vt_tui::widgets::glyphs::{SWITCH_OFF, SWITCH_ON};
    let switch = |symbol: &str| {
        [SWITCH_ON, SWITCH_OFF]
            .iter()
            .any(|glyph| symbol == glyph.to_string())
    };
    assert_eq!(before.area, after.area);
    let area = before.area;
    let mut flipped = Vec::new();
    for y in 0..area.height {
        for x in 0..area.width {
            for buffer in [before, after] {
                if switch(buffer[(x, y)].symbol()) {
                    for after in 1..vt_tui::widgets::toggle::WIDTH as u16 {
                        let space = &buffer[(x + after, y)];
                        assert_eq!(
                            space.symbol(),
                            " ",
                            "cell {after} after the toggle at {x}, {y}"
                        );
                        assert_eq!(space.fg, buffer[(x, y)].fg, "at {x}, {y}");
                        assert_eq!(space.bg, buffer[(x, y)].bg, "at {x}, {y}");
                    }
                }
            }
            let (was, now) = (before[(x, y)].symbol(), after[(x, y)].symbol());
            if was != now {
                assert!(
                    switch(was) && switch(now),
                    "{was:?} became {now:?} at {x}, {y}, which isn't a toggle flipping"
                );
                flipped.push((x, y));
            }
        }
    }
    flipped
}

/// A cell's glyph and colours.
pub fn glyph_at(buffer: &ratatui::buffer::Buffer, at: (u16, u16)) -> (char, Color, Color) {
    let cell = &buffer[at];
    (cell.symbol().chars().next().unwrap(), cell.fg, cell.bg)
}

/// A view drawn 160 columns wide and 24 high.
pub fn drawn(app: &App, view: View) -> ratatui::buffer::Buffer {
    let backend = ratatui::backend::TestBackend::new(160, 24);
    let mut terminal = ratatui::Terminal::new(backend).unwrap();
    terminal
        .draw(|frame| vt_tui::run::draw_view(frame, frame.area(), app, view))
        .unwrap();
    terminal.backend().buffer().clone()
}

/// The whole screen at the author's size, a line at a time with a character for each cell, an
/// image's placeholder being `▒`, so a column is a count of characters.
pub fn screen_cells(app: &mut App) -> Vec<String> {
    let (width, height) = (163, 42);
    let mut terminal =
        ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, height)).unwrap();
    terminal
        .draw(|frame| vt_tui::run::draw_screen(frame, app, None, Instant::now()))
        .unwrap();
    let buffer = terminal.backend().buffer().clone();
    (0..height)
        .map(|y| {
            (0..width)
                .map(|x| {
                    let symbol = buffer[(x, y)].symbol();
                    match symbol.starts_with('\u{10EEEE}') {
                        true => "▒".to_owned(),
                        false => symbol.to_owned(),
                    }
                })
                .collect()
        })
        .collect()
}

/// Where a device is on the screen, by its name: the row of its title, and the column of its
/// frame's left edge.
pub fn device_at(lines: &[String], identity: &str) -> (usize, usize) {
    let title = format!("╭─ {identity} ");
    for (row, line) in lines.iter().enumerate() {
        if let Some(at) = line.find(&title) {
            return (row, line[..at].chars().count());
        }
    }
    panic!("{identity} in\n{}", lines.join("\n"));
}

/// A line from a column on, counted in characters.
pub fn from_column(line: &str, column: usize) -> String {
    line.chars().skip(column).collect()
}

/// The explorer's rows as they're shown: each indented by its depth, a folder with its arrow, and
/// a folder at the top by why it's there.
pub fn explorer_rows(app: &App) -> Vec<String> {
    use vt_tui::overlays::picker::Row;
    let picker = app.overlays.picker.as_ref().expect("the explorer is open");
    picker
        .rows()
        .iter()
        .map(|row| {
            let Row::Item(item) = row else {
                return String::new();
            };
            let arrow = match picker.folder_open(*item) {
                Some(true) => "v ",
                Some(false) => "> ",
                None => "  ",
            };
            let depth = picker.depth(*item);
            let shown = picker.item(*item);
            let label = if depth == 0 && !shown.meaning.is_empty() {
                &shown.meaning
            } else {
                &shown.label
            };
            format!("{}{arrow}{label}", "  ".repeat(depth))
        })
        .collect()
}

/// The folders at the top of the explorer: each one's name and why it's there.
pub fn explorer_roots(app: &App) -> Vec<(String, String)> {
    let picker = app.overlays.picker.as_ref().expect("the explorer is open");
    picker
        .items()
        .iter()
        .enumerate()
        .filter(|(at, _)| picker.depth(*at) == 0)
        .map(|(_, item)| (item.label.clone(), item.meaning.clone()))
        .collect()
}

pub fn notes(app: &App) -> Vec<Note> {
    let id = app.services.phrase_id().unwrap();
    app.song().tracks[app.services.cursor.track].phrases[&id]
        .steps()
        .iter()
        .map(|s| s.note)
        .collect()
}

/// Turn auto-jump on with a grid of one row, so entries go down the rows one by one.
pub fn entering_steps_down(app: &mut App) {
    command(app, "set skip=1");
    app.services.live.auto_jump = true;
}

/// Press a key now, and let it go after this many milliseconds.
pub fn hold_for(app: &mut App, c: char, milliseconds: u64) {
    let now = Instant::now();
    app.key(Key::char(c), now);
    app.key_released(Key::char(c), now + Duration::from_millis(milliseconds));
}

pub fn labelled_kit() -> PathBuf {
    let kit = kit_file();
    std::fs::write(
        &kit,
        r#"(format_version: 1, sounds: [
            (label: "BD", path: "drums/kick.wav"),
            (label: "CH", path: "drums/hat.wav"),
            (path: "drums/snare.wav"),
        ])"#,
    )
    .unwrap();
    kit
}

/// A row of the phrase view as text, up to the end of its number.
pub fn row_number_at(buffer: &ratatui::buffer::Buffer, y: u16) -> String {
    (3..6).map(|x| buffer[(x, y)].symbol()).collect()
}

/// Another track's column on one row of steps: its marker and note, and its colour.
/// A column of the overview past the track being edited, which is the overview's first here.
pub fn beside(buffer: &ratatui::buffer::Buffer, column: u16, row: u16) -> (String, Color) {
    let x = 73 + column * 5;
    let text = (x..x + 4).map(|x| buffer[(x, row + 2)].symbol()).collect();
    (text, buffer[(x + 1, row + 2)].fg)
}

/// The mixer's text, drawn this many columns wide.
pub fn mixer_text_at(app: &App, width: u16) -> Vec<String> {
    let backend = ratatui::backend::TestBackend::new(width, 17);
    let mut terminal = ratatui::Terminal::new(backend).unwrap();
    terminal
        .draw(|frame| vt_tui::run::draw_view(frame, frame.area(), app, View::Mixer))
        .unwrap();
    let buffer = terminal.backend().buffer().clone();
    (0..17)
        .map(|y| {
            (0..width)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
        })
        .collect()
}

pub fn song_text(app: &App) -> Vec<String> {
    // The target terminal's width, so a song of many tracks fits beside the section's columns.
    let backend = ratatui::backend::TestBackend::new(163, 12);
    let mut terminal = ratatui::Terminal::new(backend).unwrap();
    terminal
        .draw(|frame| vt_tui::run::draw_view(frame, frame.area(), app, View::Song))
        .unwrap();
    let buffer = terminal.backend().buffer().clone();
    (0..12)
        .map(|y| {
            (0..163)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
        })
        .collect()
}

/// Run enough audio for reports and a step or more to arrive.
/// Have each track report the chain of the row being edited, for setting a playhead by hand.
pub fn on_the_row_being_edited(app: &mut App) {
    let chains = app.services.section_here().unwrap().chains.clone();
    for (jam, chain) in app.services.reported.jam.iter_mut().zip(chains) {
        jam.chain = chain;
    }
}

pub fn written_notes(app: &App) -> Vec<Note> {
    app.services
        .phrase_here()
        .unwrap()
        .steps()
        .iter()
        .map(|step| step.note)
        .filter(|note| *note != Note::Empty)
        .collect()
}

/// The colour of the rule under a row of the phrase view's grid, at its first column, if it has one.
pub fn rule_under(buffer: &ratatui::buffer::Buffer, y: u16) -> Option<ratatui::style::Color> {
    let cell = &buffer[(9, y)];
    cell.modifier
        .contains(ratatui::style::Modifier::UNDERLINED)
        .then_some(cell.underline_color)
}

/// An app on the audio page, playing through the first of two devices.
pub fn on_the_audio_page() -> (App, Realtime) {
    use vt_tui::services::audio::DeviceInfo;
    let (mut app, realtime) = app();
    app.audio_page.audio.devices = vec![
        DeviceInfo {
            id: "coreaudio:speakers".to_owned(),
            name: "Speakers".to_owned(),
            rates: vec![44_100, 48_000],
            buffers: vec![64, 128, 256, 512],
            default: true,
        },
        DeviceInfo {
            id: "coreaudio:headset".to_owned(),
            name: "Headset".to_owned(),
            rates: vec![44_100],
            buffers: vec![512, 1024],
            default: false,
        },
    ];
    app.audio_page.audio.device = "Speakers".to_owned();
    app.audio_page.audio.buffer = Some(512);
    app.audio_page.audio.running = true;
    press(&mut app, " 9L");
    assert_eq!(app.modes.view, View::Audio);
    assert!(app.audio_page.audio.refresh, "it lists the devices afresh");
    (app, realtime)
}

/// The screen's rows as text, at the author's 163 by 42.
pub fn screen_rows(app: &mut App) -> Vec<String> {
    let backend = ratatui::backend::TestBackend::new(163, 42);
    let mut terminal = ratatui::Terminal::new(backend).unwrap();
    terminal
        .draw(|frame| vt_tui::run::draw_screen(frame, app, None, Instant::now()))
        .unwrap();
    let buffer = terminal.backend().buffer().clone();
    (0..42)
        .map(|y| (0..163).map(|x| buffer[(x, y)].symbol()).collect())
        .collect()
}

/// The picker as text, drawn on a screen this big.
pub fn picker_text(app: &App, width: u16, height: u16) -> String {
    let backend = ratatui::backend::TestBackend::new(width, height);
    let mut terminal = ratatui::Terminal::new(backend).unwrap();
    let mut picker = app.overlays.picker.clone().unwrap();
    terminal
        .draw(|frame| vt_tui::overlays::picker::draw::draw(frame, frame.area(), &mut picker))
        .unwrap();
    let buffer = terminal.backend().buffer().clone();
    (0..height)
        .map(|y| {
            (0..width)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
                + "\n"
        })
        .collect()
}

/// Put the project page's cursor on a setting.
pub fn project_cursor_on(app: &mut App, control: vt_tui::pages::project::ProjectControl) {
    use vt_tui::pages::project::PROJECT_ROWS;
    let (row, field) = PROJECT_ROWS
        .iter()
        .enumerate()
        .find_map(|(row, controls)| {
            let field = controls.iter().position(|found| *found == control)?;
            Some((row, field))
        })
        .expect("the page has it");
    tap(app, "gg");
    tap(app, "0");
    for _ in 0..row {
        tap(app, "j");
    }
    for _ in 0..field {
        tap(app, "l");
    }
    // The tempo's fine part is a stop of its own.
    if field > 0 && app.project_page.fine {
        tap(app, "l");
    }
    assert_eq!(app.project_page.control(app.song()), control);
}

/// The ids of the track page's images of the Mod page's slots, by slot, none as 0, as a Steps
/// slot has no picture.
pub fn mod_images(app: &App) -> [u32; vt_model::modulation::MOD_SLOTS] {
    std::array::from_fn(|slot| {
        app.track_page
            .images
            .get(vt_tui::graphics::PanelKey::Mod(slot))
            .unwrap_or(0)
    })
}

/// The ids of the track page's images of the FX page's slots, by slot, for those that have one.
pub fn slot_images(app: &App) -> [Option<u32>; vt_model::insert::INSERTS] {
    std::array::from_fn(|slot| {
        app.track_page
            .images
            .get(vt_tui::graphics::PanelKey::Slot(slot))
    })
}

/// What's drawn, a line at a time.
pub fn drawn_lines(buffer: &ratatui::buffer::Buffer) -> Vec<String> {
    (0..buffer.area.height)
        .map(|y| {
            (0..buffer.area.width)
                .map(|x| buffer[(x, y)].symbol())
                .collect()
        })
        .collect()
}
