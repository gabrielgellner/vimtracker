//! `:resample`, `:bake`, `:export` and `:clean` from the command line (#283), on the sample the
//! sample page or the current track plays. What they write is the services' own, in
//! [`crate::services::writing`]; `:clean`'s list is a picker, which is the app's.

use std::path::PathBuf;

use crate::app::App;
use crate::overlays::command::parse::Line;
use crate::overlays::picker::{Item, Pick, Picker};
use crate::services::writing::{ExportKind, size_said};

impl App {
    /// Run `:resample`, `:bake`, `:export` or `:clean`.
    pub(crate) fn writing_line(&mut self, line: Line) {
        let number = self
            .sample_page
            .marked_entry(self.modes.view, &self.services);
        match line {
            Line::Resample { print } => {
                self.services.resample_sample(number, print);
                self.sample_page.pinned = None;
            }
            Line::Bake => self.services.bake_sample(number),
            Line::Export {
                kind,
                path: Some(path),
                force,
            } => self.services.export_sample(number, kind, &path, force),
            Line::Export {
                kind, path: None, ..
            } => {
                self.services.status = match kind {
                    ExportKind::Wav => ":export takes a path, as ~/Desktop/break.wav",
                    ExportKind::Ot => {
                        ":export ot takes a path, as ~/Desktop/break.wav, and writes break.ot \
                         beside it"
                    }
                    ExportKind::Slices => ":export slices takes a folder, as ~/Desktop/break",
                }
                .to_owned();
            }
            Line::Clean { delete: true, name } => {
                let keep = self.recording_file();
                self.services.clean_samples(name.as_deref(), &keep);
            }
            Line::Clean { delete: false, .. } => self.list_unused(),
            _ => {}
        }
    }

    /// The file a recording is being written to, which nothing refers to until it's done.
    fn recording_file(&self) -> Vec<PathBuf> {
        // A Looper's passes being written are files about to be (#289).
        let passes = self.looping.taken.iter().map(|taken| taken.file.clone());
        self.sampling
            .live
            .iter()
            .map(|live| live.file.clone())
            .chain(passes)
            .collect()
    }

    /// `:clean`: list the files in `samples/` nothing refers to, as Ableton's File Manager lists
    /// unused files, all of them first, each choosing `:clean!` with its name, for `Enter` to
    /// confirm.
    fn list_unused(&mut self) {
        let unused = match self.services.unused_samples(&self.recording_file()) {
            Ok(unused) => unused,
            Err(error) => {
                self.services.status = error;
                return;
            }
        };
        if unused.is_empty() {
            self.services.status =
                "Every file in samples/ is played, or can come back with u".to_owned();
            return;
        }
        let total: u64 = unused.iter().map(|file| file.bytes).sum();
        let count = unused.len();
        let noun = if count == 1 { "file" } else { "files" };
        let mut items = vec![
            Item::new(
                format!("Delete all {count} {noun}"),
                Pick::Prompt("clean!".to_owned()),
            )
            .meaning(format!(":clean!, {}", size_said(total))),
        ];
        items.extend(unused.into_iter().map(|file| {
            Item::new(
                file.name.clone(),
                Pick::Prompt(format!("clean! {}", file.name)),
            )
            .meaning(size_said(file.bytes))
        }));
        self.show_picker(Picker::new("Unused samples", items));
        self.services.status = format!(
            "{count} {noun} in samples/ nothing refers to, {}: Enter on one to delete it, which \
             can't be undone",
            size_said(total)
        );
    }
}
