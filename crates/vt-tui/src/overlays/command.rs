//! The `:` command line, a popup over the middle of the page: typing, with the matches for the
//! word listed under it as it's typed, none chosen (decision 538); `Tab` and `C-n`, `Shift-Tab`
//! and `C-p` completing the word and going through the matches, `C-y` taking one and `C-e`
//! closing the list (decision 477); `Up` and `Down` going back through what was run before, as
//! Vim's history does; and `C-r` rolling a new random name on a name line.

pub(crate) mod completion;
pub(crate) mod history;
pub mod parse;

use std::path::PathBuf;
use std::time::Instant;

use ratatui::Frame;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::app::App;
use crate::input::bindings::Cmd;
use crate::input::keys::Key;
use crate::input::mode::Mode;
use crate::overlays::Overlay;
use crate::overlays::command::completion::{CommandMenu, Completions, Places, complete, replaced};
use crate::overlays::command::history::CommandHistory;
use crate::overlays::picker::exploring::{rolled_line, taken_in};
use crate::pages::{Ctx, CtxMut, Outcome};
use crate::services::config::home_folder;
use crate::widgets::{popup, theme};

/// The `:` line as typed so far, the list of matches above it, and the lines run before.
#[derive(Default)]
pub struct CommandLine {
    /// What's typed after the `:`.
    pub line: String,
    /// The list of matches above the command line, while there's more than one.
    pub menu: Option<CommandMenu>,
    /// The command lines run before, which `Up` and `Down` go through.
    pub history: CommandHistory,
    /// The folder of the presets `:preset` lists here, for completion. `App` gives it before each
    /// key, as what `:preset` acts on is the track page's cursor.
    pub(crate) presets: Option<PathBuf>,
    /// Why the line just run couldn't be kept in the history, for `App` to say once the line has
    /// run, if it said nothing.
    pub(crate) unkept: Option<String>,
}

/// A key of the `:` line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandKey {
    /// Run the line, or with the list of matches open, put its match in the line.
    Run,
    /// Leave the line, or close the list of matches, keeping what's typed.
    Close,
    /// An older line run before, or up the list.
    Older,
    /// A newer line run before, or down the list.
    Newer,
    /// Down the list of matches, or with none open, complete the word: the only match, or what
    /// every match starts with and the list of them, the first highlighted.
    NextMatch,
    /// Up the list of matches, or with none open, complete the word, the last match highlighted.
    PreviousMatch,
    /// Put the highlighted match in the line and close the list, or with none open, complete the
    /// word.
    Accept,
    /// Close the list of matches, putting back what was typed.
    Dismiss,
    /// Erase a character, or leave the line once it's empty.
    Erase,
    /// Another random name, on a name line.
    RollName,
}

impl Overlay for CommandLine {
    const MODE: Mode = Mode::Command;

    const KEYS: &'static [(&'static str, Cmd, &'static str)] = &[
        (
            "Enter",
            Cmd::InCommand(CommandKey::Run),
            "Run the line, or put in the highlighted match",
        ),
        (
            "Esc",
            Cmd::InCommand(CommandKey::Close),
            "Close, or close the list of matches",
        ),
        (
            "Tab",
            Cmd::InCommand(CommandKey::NextMatch),
            "Complete the word, or the next match",
        ),
        (
            "S-Tab",
            Cmd::InCommand(CommandKey::PreviousMatch),
            "Complete the word, or the match before",
        ),
        (
            "Up",
            Cmd::InCommand(CommandKey::Older),
            "An older line starting with what's typed, or the match before",
        ),
        (
            "Down",
            Cmd::InCommand(CommandKey::Newer),
            "A newer line, or the next match",
        ),
        (
            "C-n",
            Cmd::InCommand(CommandKey::NextMatch),
            "Complete the word, or the next match",
        ),
        (
            "C-p",
            Cmd::InCommand(CommandKey::PreviousMatch),
            "Complete the word, or the match before",
        ),
        (
            "C-y",
            Cmd::InCommand(CommandKey::Accept),
            "Put in the highlighted match, or complete the word",
        ),
        (
            "C-e",
            Cmd::InCommand(CommandKey::Dismiss),
            "Close the list of matches, putting back what was typed",
        ),
        (
            "Backspace",
            Cmd::InCommand(CommandKey::Erase),
            "Erase a character, or close once the line is empty",
        ),
        (
            "C-r",
            Cmd::InCommand(CommandKey::RollName),
            "On a name line: another random name",
        ),
    ];

    fn key(&mut self, cmd: Cmd, ctx: &mut CtxMut) -> Outcome {
        let Cmd::InCommand(key) = cmd else {
            return Outcome::Passed;
        };
        // A list shown as the line is typed takes no key but `C-e`: the rest mean what they do
        // with none open, so `Enter` runs what's typed and `Tab` completes it.
        let chosen_from = self.menu.as_ref().is_some_and(|menu| !menu.shown_typing);
        if self.menu_key(key) {
            return Outcome::Done;
        }
        let outcome = match key {
            CommandKey::Close => {
                self.leave();
                Outcome::Close
            }
            CommandKey::Run => self.run(ctx),
            CommandKey::NextMatch | CommandKey::Accept => {
                self.complete(false, ctx);
                Outcome::Done
            }
            CommandKey::PreviousMatch => {
                self.complete(true, ctx);
                Outcome::Done
            }
            // With no list, there's nothing to close.
            CommandKey::Dismiss => Outcome::Done,
            CommandKey::Older => {
                if let Some(line) = self.history.older(&self.line) {
                    self.line = line;
                }
                Outcome::Done
            }
            CommandKey::Newer => {
                if let Some(line) = self.history.newer() {
                    self.line = line;
                }
                Outcome::Done
            }
            CommandKey::Erase => {
                self.history.stop();
                if self.line.pop().is_none() {
                    self.leave();
                    Outcome::Enter(Mode::Normal)
                } else {
                    Outcome::Done
                }
            }
            CommandKey::RollName => {
                self.roll_name(ctx);
                Outcome::Done
            }
        };
        if matches!(
            key,
            CommandKey::Older | CommandKey::Newer | CommandKey::Erase
        ) && matches!(outcome, Outcome::Done)
        {
            self.list_matches(chosen_from, ctx);
        }
        outcome
    }

    /// Every key but `C-r`, `C-n`, `C-p`, `C-y` and `C-e` means what it does with nothing held,
    /// and those only with `Ctrl`.
    fn reads(&self, key: Key) -> Key {
        match key.code {
            KeyCode::Char(_) => Key {
                ctrl: key.ctrl,
                ..Key::new(key.code)
            },
            code => Key::new(code),
        }
    }

    /// A character is typed into the line, and any other key does nothing.
    fn text(&mut self, key: Key, ctx: &mut CtxMut) -> Outcome {
        let chosen_from = self.menu.as_ref().is_some_and(|menu| !menu.shown_typing);
        if let KeyCode::Char(c) = key.code
            && !key.ctrl
        {
            self.history.stop();
            self.line.push(c);
            self.list_matches(chosen_from, ctx);
        }
        Outcome::Done
    }

    /// The line in a box over the middle of the page, as wide as a guide's text, and the list of
    /// matches under it. With a short page the box stays whole and the list takes what's left.
    fn draw(&mut self, frame: &mut Frame, area: Rect, _ctx: &Ctx) {
        let width = LINE_WIDTH.min(area.width.saturating_sub(4)).max(20);
        let middle = popup::centred(area, width, 3);
        // A little above the middle, so the list under it has the room.
        let window = Rect {
            y: middle.y.saturating_sub(LIST_ROOM / 2).max(area.y),
            ..middle
        };
        let border = popup::border().title(Span::styled(
            " Command ",
            Style::new().add_modifier(Modifier::BOLD),
        ));
        let inside = popup::draw(frame, window, border);
        // The end of a line longer than the box stays in sight, with the cursor.
        let room = usize::from(inside.width).saturating_sub(3);
        let count = self.line.chars().count();
        let shown: String = self.line.chars().skip(count.saturating_sub(room)).collect();
        let line = Line::from(vec![
            Span::styled(":", Style::new().fg(theme::PEACH)),
            Span::raw(shown),
            Span::styled(" ", Style::new().add_modifier(Modifier::REVERSED)),
        ]);
        frame.render_widget(Paragraph::new(line), inside);
        if let Some(menu) = &mut self.menu {
            crate::overlays::picker::draw::draw_menu_under(
                frame,
                window.bottom().saturating_sub(1),
                // Its border under the box's.
                window.x + 3,
                &mut menu.picker,
                !menu.shown_typing,
            );
        }
    }
}

/// How wide the `:` line's box is, where the page has the room.
const LINE_WIDTH: u16 = 76;
/// How many rows the list under the box can take: ten matches and its border.
const LIST_ROOM: u16 = 12;

impl CommandLine {
    /// Close the list and stop going through the history, as the line is left.
    fn leave(&mut self) {
        self.menu = None;
        self.history.stop();
    }

    /// `Enter`: leave the line and run it, keeping it in the history.
    fn run(&mut self, ctx: &mut CtxMut) -> Outcome {
        self.leave();
        let text = std::mem::take(&mut self.line);
        if let Err(error) = self.history.add(&text) {
            self.unkept = Some(format!("Couldn't keep the command history: {error}"));
        }
        match parse::parse(&text) {
            Ok(line) => Outcome::Run(line),
            Err(error) => {
                ctx.services.status = error.to_string();
                Outcome::Close
            }
        }
    }

    /// A key while the list of matches is open, which says whether the list took it. `C-n` `C-p`
    /// and the arrows move through it, `C-y` and `Enter` put the highlighted match in the line,
    /// `Esc` closes it, keeping what's typed, and `C-e` closes it, putting back what was typed
    /// before it opened.
    fn menu_key(&mut self, key: CommandKey) -> bool {
        let Some(menu) = self.menu.as_mut() else {
            return false;
        };
        if menu.shown_typing {
            if key == CommandKey::Dismiss {
                self.menu = None;
                return true;
            }
            return false;
        }
        match key {
            CommandKey::Newer | CommandKey::NextMatch => menu.step(1),
            CommandKey::Older | CommandKey::PreviousMatch => menu.step(-1),
            CommandKey::Run | CommandKey::Accept => {
                if let Some(text) = menu.highlighted() {
                    self.line = replaced(&self.line, menu.start, text);
                }
                self.menu = None;
            }
            CommandKey::Close => self.menu = None,
            CommandKey::Dismiss => {
                self.line = replaced(&self.line, menu.start, &menu.typed);
                self.menu = None;
            }
            CommandKey::Erase | CommandKey::RollName => return false,
        }
        true
    }

    /// Where completion looks: the settings' kit folders, the presets of what `:preset` acts on
    /// here, and the home folder for `~`.
    fn completions(&self, ctx: &CtxMut) -> Completions {
        let kit_folders = ctx.services.settings.kit_folders();
        let patches = ctx
            .services
            .settings
            .preset_folder()
            .map(|folder| folder.join(vt_model::preset::PresetKind::Patch.folder()));
        let home = home_folder();
        complete(
            &self.line,
            Places {
                kit_folders: &kit_folders,
                home: home.as_deref(),
                presets: self.presets.as_deref(),
                patches: patches.as_deref(),
            },
        )
    }

    /// `Tab`, `C-n`, `C-y`, `Shift-Tab` or `C-p` with no match chosen: put the only match in
    /// place, or fill in the part every match shares and list them, with the first highlighted,
    /// or the last for `Shift-Tab` and `C-p`.
    fn complete(&mut self, backwards: bool, ctx: &CtxMut) {
        self.history.stop();
        let found = self.completions(ctx);
        match found.candidates.as_slice() {
            [] => self.menu = None,
            [only] => {
                self.line = replaced(&self.line, found.start, &only.text);
                self.menu = None;
            }
            _ => {
                let typed = self.line[found.start.min(self.line.len())..].to_owned();
                self.line = replaced(&self.line, found.start, found.common());
                let mut menu = CommandMenu {
                    picker: found.picker(),
                    start: found.start,
                    typed,
                    shown_typing: false,
                };
                if backwards {
                    menu.step(-1);
                }
                self.menu = Some(menu);
            }
        }
    }

    /// After typing with the list open: list what still matches, keeping the highlight on the
    /// same match if it's still there, or close it once nothing does or a new word starts.
    fn narrow_menu(&mut self, ctx: &CtxMut) {
        let Some(menu) = &self.menu else {
            return;
        };
        let kept = menu.highlighted().map(str::to_owned);
        let found = self.completions(ctx);
        if found.start != menu.start || found.candidates.is_empty() {
            self.menu = None;
            return;
        }
        let mut picker = found.picker();
        if let Some(at) = found
            .candidates
            .iter()
            .position(|candidate| Some(&candidate.text) == kept.as_ref())
        {
            picker.selected = at;
        }
        self.menu = Some(CommandMenu {
            picker,
            start: found.start,
            typed: self.line[found.start.min(self.line.len())..].to_owned(),
            shown_typing: false,
        });
    }

    /// After the line changes: a list a match was being chosen from narrows to what still
    /// matches, and otherwise the matches for the word are listed with none chosen, or nothing
    /// once there are none or the word is the only match already.
    pub(crate) fn list_matches(&mut self, chosen_from: bool, ctx: &CtxMut) {
        if chosen_from {
            self.narrow_menu(ctx);
            if self.menu.is_some() {
                return;
            }
        }
        let found = self.completions(ctx);
        let typed = self.line[found.start.min(self.line.len())..].to_owned();
        let said = match found.candidates.as_slice() {
            [] => true,
            [only] => only.text == typed,
            _ => false,
        };
        self.menu = (!said).then(|| CommandMenu {
            picker: found.picker(),
            start: found.start,
            typed,
            shown_typing: true,
        });
    }

    /// `C-r` on a name line: put a new random name in place of the one there, keeping the folder,
    /// the extension and any flags, and not one already in that folder.
    fn roll_name(&mut self, ctx: &mut CtxMut) {
        let names = &mut ctx.services.names;
        let rolled = rolled_line(&self.line, |folder| {
            let folder = if folder.is_empty() {
                PathBuf::from(".")
            } else {
                crate::services::config::expand_home(folder)
            };
            let taken = taken_in(&folder);
            names.fresh(|name| taken.contains(name))
        });
        if let Some(line) = rolled {
            self.line = line;
            self.menu = None;
            self.history.stop();
        }
    }
}

impl App {
    /// List the matches for the `:` line as it is, with none chosen, as when it's just opened.
    pub(crate) fn list_command_matches(&mut self) {
        self.overlays.command.presets = self
            .track_page
            .presets_here(self.modes.view, &self.services);
        let ctx = CtxMut {
            services: &mut self.services,
            modes: &self.modes,
            wheel: &mut self.wheel,
        };
        self.overlays.command.list_matches(false, &ctx);
    }

    /// Give the `:` line a key. Once it's left by `Esc` or run, the sections selected for it are
    /// done with, as Vim's `:'<,'>` ends Visual, and a line the history couldn't keep says so if
    /// what it ran said nothing.
    pub(crate) fn command_line_key(&mut self, key: Key, now: Instant) {
        self.overlays.command.presets = self
            .track_page
            .presets_here(self.modes.view, &self.services);
        let outcome = crate::overlays::give(
            &mut self.overlays.command,
            &self.table,
            &mut self.grammar,
            CtxMut {
                services: &mut self.services,
                modes: &self.modes,
                wheel: &mut self.wheel,
            },
            key,
            now,
        );
        let left = matches!(outcome, Outcome::Close | Outcome::Run(_));
        if let Outcome::Run(_) = outcome {
            // The line is left before it runs, so what it opens is what's open after.
            self.modes.mode = Mode::Normal;
        }
        self.settled(outcome, false);
        if left {
            self.song_view.anchor = None;
            if let Some(unkept) = self.overlays.command.unkept.take()
                && self.services.status.is_empty()
            {
                self.services.status = unkept;
            }
        }
    }
}
