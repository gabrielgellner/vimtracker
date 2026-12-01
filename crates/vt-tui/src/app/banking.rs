//! Adding to the bank from the explorer, `:sample` and kits, which open lists and the kit
//! dialog and make tracks and groups, and `:bank`'s list. They're `App`'s, as they open
//! the picker and the explorer; what only changes the bank is the services' own, in
//! [`crate::services::banking`].

use std::fs;
use std::path::Path;
use std::sync::Arc;

use vt_model::action::{Action, FieldValue, KitSound};
use vt_model::bank::{Bank, BankEntry, ContentHash, SampleEdit, Source};
use vt_model::constants::{MAX_GROUPS, MAX_SOUND_TRACKS};
use vt_model::file_defaults;
use vt_model::kit::load_kit;
use vt_model::project;
use vt_model::samples::SamplePool;
use vt_model::seeding;
use vt_model::selection::Field;
use vt_model::settings::SettingId;
use vt_model::song::{Role, Song, TrackKind};
use vt_model::step::{FxCommand, FxSlot, Mark};
use vt_model::tag;

use crate::app::App;
use crate::overlays::command::parse::Line;
use crate::overlays::picker::{Item, KitChoice, Pick, Picker};
use crate::pages::sample::warping::auto_warped;

use crate::services::banking::{FULL, Seed, group_name, sample_text};

/// Words with their first letter a capital, to start a sentence.
fn capitalised(words: &str) -> String {
    let mut letters = words.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

/// A file put in the bank: its number, whether it's new, and, for a new one with a default in
/// the library or whose file says how it plays, the entry seeded from that, with what it is in
/// words, whether it's the default, and what in the file couldn't be read.
struct Banked {
    number: u8,
    new: bool,
    seeded: Option<(BankEntry, String)>,
    from_default: bool,
    problems: Vec<String>,
}

/// A kit's sounds put in a copy of the bank: the entry each plays, in order, the edits that add
/// the new ones, the edits that seed them from their defaults or what their files say, how many
/// of those are defaults, what in the files couldn't be read, and the pool with their files
/// loaded.
struct KitBanked {
    numbers: Vec<u8>,
    adds: Vec<Action>,
    seeds: Vec<Action>,
    defaults: usize,
    problems: Vec<String>,
    pool: SamplePool,
}

/// The first group with no tracks in it, by its number from 1, for a kit's new tracks.
fn free_group(song: &Song) -> Option<u8> {
    (1..=MAX_GROUPS as u8).find(|&number| {
        song.fixed_track(TrackKind::Group(number))
            .is_some_and(|group| song.group_members(group).next().is_none())
    })
}

/// What the status line says of a kit's sounds seeded from what their files say and from their
/// defaults, as `1 sound with points from its file and 2 with their defaults`.
fn kit_seeds_said(from_files: usize, from_defaults: usize) -> String {
    let files = match from_files {
        0 => None,
        1 => Some("1 sound with points from its file".to_owned()),
        count => Some(format!("{count} sounds with points from their files")),
    };
    let defaults = match (from_defaults, files.is_some()) {
        (0, _) => None,
        (1, false) => Some("1 sound with its default".to_owned()),
        (1, true) => Some("1 with its default".to_owned()),
        (count, false) => Some(format!("{count} sounds with their defaults")),
        (count, true) => Some(format!("{count} with their defaults")),
    };
    [files, defaults]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" and ")
}

/// Whether a file joining the bank is a loop to auto-warp: its folders or name say so, or its
/// name or chunks give a tempo or length, and no ACID chunk says it's a one-shot.
fn looks_like_a_loop(file: &Path, seed: &seeding::FileSeed) -> bool {
    !seed.one_shot
        && (tag::loop_by_name(file) == Some(true)
            || tag::tempo_by_name(file).is_some()
            || seed.millibpm.is_some()
            || seed.steps.is_some())
}

impl App {
    /// Put a file in a bank, loading it into a pool, unless the bank already plays it. A kit's
    /// sound comes with what the kit says of it, and is the same entry only if it plays the same
    /// file the same way, as a kit can tune one file twice for two toms.
    ///
    /// A new entry's edit is seeded once, from the first of these there is (#278): the kit's own
    /// edit of the sound, which the entry takes as it is; else the library's default for the
    /// file's content; else what its markers or an `.ot` beside it say; else nothing. A default
    /// or the file's markers come back separately, so they can be taken as an undo step of their
    /// own. After that the song's copy is the one that counts.
    fn bank_file(
        &self,
        file: &Path,
        seed: Option<&Seed>,
        bank: &mut Bank,
        pool: &mut SamplePool,
    ) -> Result<Banked, String> {
        let stored = self
            .services
            .store_sample(file)
            .map_err(|error| error.to_string())?;
        let resolved = project::resolve_sample(self.services.folder.as_deref(), &stored);
        let bytes =
            fs::read(&resolved).map_err(|error| format!("{}: {error}", resolved.display()))?;
        let hash = ContentHash::of(&bytes);
        let source = Source {
            path: stored.clone(),
            hash,
        };
        let kit_edit = match seed.and_then(|seed| seed.edit.as_ref()) {
            Some(edit) => Some(self.kit_edit(edit, file, &source, pool)?),
            None => None,
        };
        let found = match (seed, &kit_edit) {
            (_, Some(edit)) => bank
                .iter()
                .find(|(_, entry)| entry.plays(&source) && entry.edit == *edit)
                .map(|(number, _)| number),
            (Some(seed), None) => bank
                .iter()
                .find(|(_, entry)| entry.plays(&source) && entry.edit.play == seed.play)
                .map(|(number, _)| number),
            (None, None) => bank.find(&source),
        };
        if let Some(number) = found {
            return Ok(Banked {
                number,
                new: false,
                seeded: None,
                from_default: false,
                problems: Vec::new(),
            });
        }
        let id = pool
            .load(&stored, &resolved, self.services.rate)
            .map_err(|error| error.to_string())?;
        let mut entry = BankEntry::of_file(stored, hash);
        if let Some(seed) = seed {
            entry.label = seed.label.clone();
            if !seed.name.is_empty() {
                entry.name = seed.name.clone();
            }
            entry.edit.play = seed.play;
        }
        let number = bank.free().ok_or_else(|| FULL.to_owned())?;
        let mut banked = Banked {
            number,
            new: true,
            seeded: None,
            from_default: false,
            problems: Vec::new(),
        };
        if let Some(edit) = kit_edit {
            entry.edit = edit;
            bank.set(number, Some(entry));
            return Ok(banked);
        }
        let default = match self.services.settings.defaults_folder() {
            Some(folder) => {
                file_defaults::load_default(&folder, &source).unwrap_or_else(|problem| {
                    banked.problems.push(problem);
                    None
                })
            }
            None => None,
        };
        if let Some(mut edit) = default {
            if let Some(seed) = seed {
                // The kit's gain and tune are the sound's.
                edit.play.gain_db = seed.play.gain_db;
                edit.play.tune = seed.play.tune;
            }
            let mut seeded = entry.clone();
            seeded.edit = edit;
            let said = seeding::describe_edit(&seeded.edit, "its default");
            banked.seeded = Some((seeded, said));
            banked.from_default = true;
        } else {
            let loaded = pool.get(id).map_or(0, |sample| sample.frames.len() as u64);
            let mut from_file = seeding::seed(&resolved, &bytes, pool.rates(id).file_frame(loaded));
            if seed.is_some() {
                // The kit's gain is the sound's.
                from_file.gain_db = None;
            }
            banked.seeded = (!from_file.is_empty()).then(|| {
                let mut seeded = entry.clone();
                from_file.apply(&mut seeded.edit);
                (seeded, from_file.describe())
            });
            if self.services.settings.auto_warp && looks_like_a_loop(file, &from_file) {
                let seeded = banked.seeded.take();
                banked.seeded = self.auto_warp(seeded, &entry, &resolved, hash, pool);
            }
            banked.problems.extend(from_file.problems);
        }
        bank.set(number, Some(entry));
        Ok(banked)
    }

    /// A new loop's entry auto-warped, on top of what its file seeds, if anything, with what both
    /// give in words: its file analysed here if the pool hasn't its analysis yet, kept in the
    /// cache for the analyst to find. What its file seeds stands, and is all there is if its
    /// file can't be analysed.
    fn auto_warp(
        &self,
        seeded: Option<(BankEntry, String)>,
        entry: &BankEntry,
        resolved: &Path,
        hash: ContentHash,
        pool: &mut SamplePool,
    ) -> Option<(BankEntry, String)> {
        let analysis = match pool.analysis(hash) {
            Some(analysis) => Arc::clone(analysis),
            None => {
                let cache = self.services.analyst.cache();
                let Ok((analysis, _)) = vt_model::analysis::analyse(resolved, hash, cache) else {
                    return seeded;
                };
                let analysis = Arc::new(analysis);
                if analysis.hash == hash {
                    pool.insert_analysis(Arc::clone(&analysis));
                }
                analysis
            }
        };
        let base = seeded.as_ref().map_or(entry, |(seeded, _)| seeded);
        let millibpm = self.song().millibpm;
        let Some((warped, said)) = auto_warped(base, &analysis, millibpm, false) else {
            return seeded;
        };
        let said = match seeded {
            Some((_, from_file)) => format!("{from_file}, and {said} by auto-warp"),
            None => format!("{said}, by auto-warp"),
        };
        Some((warped, said))
    }

    /// A kit's edit of a sound made to play its files as the song keeps them: the sound's own
    /// file as `source`, and any other it plays kept, hashed and loaded as the sound's is.
    fn kit_edit(
        &self,
        edit: &SampleEdit,
        file: &Path,
        source: &Source,
        pool: &mut SamplePool,
    ) -> Result<SampleEdit, String> {
        let mut edit = edit.clone();
        let sound = file.canonicalize().ok();
        for segment in &mut edit.timeline.segments {
            let path = Path::new(&segment.source.path);
            if path == file || (sound.is_some() && path.canonicalize().ok() == sound) {
                segment.source = source.clone();
                continue;
            }
            let stored = self
                .services
                .store_sample(path)
                .map_err(|error| error.to_string())?;
            let resolved = project::resolve_sample(self.services.folder.as_deref(), &stored);
            let hash = ContentHash::of_file(&resolved)
                .map_err(|error| format!("{}: {error}", resolved.display()))?;
            pool.load(&stored, &resolved, self.services.rate)
                .map_err(|error| error.to_string())?;
            segment.source = Source { path: stored, hash };
        }
        Ok(edit)
    }

    /// Put a file in the bank and have the current track play it, with other changes to the
    /// track, as one undo step. A folder opens in the explorer instead. What the file says of how
    /// it plays, its slices, loop and the like, follows as a second undo step, so `u` leaves them
    /// out and keeps the file.
    pub(crate) fn sample_with(&mut self, file: &Path, seed: Option<&Seed>, more: Vec<Action>) {
        if file.is_dir() {
            self.open_sample_folder(file);
            return;
        }
        let mut bank = self.song().bank.clone();
        let mut pool = SamplePool::clone(&self.services.samples);
        let banked = match self.bank_file(file, seed, &mut bank, &mut pool) {
            Ok(found) => found,
            Err(error) => {
                self.services.status = error;
                return;
            }
        };
        let Banked {
            number,
            new,
            seeded,
            problems,
            ..
        } = banked;
        self.services.samples = Arc::new(pool);
        let track = self.services.cursor.track;
        let mut actions = Vec::new();
        if new {
            actions.push(Action::SetBankEntry {
                number,
                entry: bank.get(number).cloned(),
            });
        }
        actions.push(Action::SetTrackSample {
            track,
            sample: number,
        });
        actions.extend(more);
        self.services.apply(&Action::Batch(actions));
        let banked = self.song().bank.get(number).is_some();
        let seeded = seeded.filter(|_| banked);
        if let Some((entry, _)) = &seeded {
            self.services.apply(&Action::SetBankEntry {
                number,
                entry: Some(entry.clone()),
            });
        }
        if !self.services.status.is_empty() {
            return;
        }
        let added = if new {
            "loaded into the bank"
        } else {
            "from the bank"
        };
        let mut said = format!(
            "Track {:02} plays {}, {added}",
            track + 1,
            sample_text(self.song(), number)
        );
        if let Some((_, what)) = seeded {
            said = format!("{said} with {what}: u leaves them out");
        }
        for problem in problems {
            said = format!("{said}. {}", capitalised(&problem));
        }
        self.services.status = said;
    }

    /// Put a kit's sounds, each as its file and what the kit says of it, in a copy of the bank,
    /// loading their files: the entry each plays, the edits that add the new ones, and the points
    /// their files say as edits of their own. Any that won't load stops it, with the file named.
    fn bank_kit_sounds<'a>(
        &self,
        sounds: impl IntoIterator<Item = (&'a Path, Seed)>,
    ) -> Result<KitBanked, String> {
        let mut bank = self.song().bank.clone();
        let mut pool = SamplePool::clone(&self.services.samples);
        let mut banked = KitBanked {
            numbers: Vec::new(),
            adds: Vec::new(),
            seeds: Vec::new(),
            defaults: 0,
            problems: Vec::new(),
            pool: SamplePool::default(),
        };
        for (path, seed) in sounds {
            let Banked {
                number,
                new,
                seeded,
                from_default,
                problems,
            } = self
                .bank_file(path, Some(&seed), &mut bank, &mut pool)
                .map_err(|error| format!("{}: {error}", path.display()))?;
            if let Some((entry, _)) = seeded {
                banked.defaults += usize::from(from_default);
                banked.seeds.push(Action::SetBankEntry {
                    number,
                    entry: Some(entry),
                });
            }
            let file = path.file_name().unwrap_or_default().to_string_lossy();
            banked
                .problems
                .extend(problems.iter().map(|problem| format!("{file}: {problem}")));
            if new {
                banked.adds.push(Action::SetBankEntry {
                    number,
                    entry: bank.get(number).cloned(),
                });
            }
            banked.numbers.push(number);
        }
        banked.pool = pool;
        Ok(banked)
    }

    /// After a kit's sounds are in: their defaults and the points their files say, `defaults`
    /// of them defaults, as an undo step of their own, and the status line saying so and what
    /// couldn't be read, after what it already says.
    fn finish_kit(&mut self, seeds: Vec<Action>, defaults: usize, problems: &[String]) {
        let seeded = seeds.len();
        if seeded > 0 {
            self.services.apply(&Action::Batch(seeds));
            let which = kit_seeds_said(seeded - defaults, defaults);
            self.services.status = format!("{}, {which}: u leaves them out", self.services.status);
        }
        for problem in problems {
            self.services.status = format!("{}. {problem}", self.services.status);
        }
    }

    /// Put a kit's sounds in the bank and on tracks from the first, keeping the tracks' other
    /// settings and adding tracks if needed. It is one undo step, and if any sound won't load,
    /// nothing changes. Replacing a track's other sample is reported.
    pub fn load_kit(&mut self, path: &Path) {
        let kit = match load_kit(path) {
            Ok(kit) if kit.sounds.is_empty() => {
                self.services.status = format!("{} has no sounds", path.display());
                return;
            }
            Ok(kit) => kit,
            Err(error) => {
                self.services.status = error.to_string();
                return;
            }
        };
        let seeds = kit.sounds.iter().map(|sound| {
            let seed = Seed {
                label: sound.label.clone(),
                name: sound.name.clone(),
                play: sound.play(),
                edit: sound.edit.clone(),
            };
            (sound.path.as_path(), seed)
        });
        let banked = match self.bank_kit_sounds(seeds) {
            Ok(banked) => banked,
            Err(error) => {
                self.services.status = error;
                return;
            }
        };
        let sounds: Vec<KitSound> = kit
            .sounds
            .iter()
            .zip(&banked.numbers)
            .map(|(sound, &sample)| KitSound {
                sample,
                name: sound.label.clone(),
                choke: sound.choke,
            })
            .collect();
        let replaced: Vec<String> = sounds
            .iter()
            .enumerate()
            .filter(|(track, sound)| {
                self.song()
                    .tracks
                    .get(*track)
                    .is_some_and(|old| old.sample() != 0 && old.sample() != sound.sample)
            })
            .map(|(track, _)| format!("{:02}", track + 1))
            .collect();
        let count = sounds.len();
        let KitBanked {
            mut adds,
            seeds,
            defaults,
            problems,
            pool,
            ..
        } = banked;
        let seeded = !seeds.is_empty();
        self.services.samples = Arc::new(pool);
        adds.push(Action::LoadKit(sounds));
        self.services.apply(&Action::Batch(adds));
        self.fit_levels();
        self.overlays.explorer.kit_file = Some(path.to_path_buf());
        self.services.status = format!("Kit {}: {count} tracks", kit.name);
        self.finish_kit(seeds, defaults, &[]);
        if !replaced.is_empty() {
            let undo = if seeded { "u again" } else { "u" };
            self.services.status = format!(
                "{}. Replaced {}: {undo} to undo",
                self.services.status,
                replaced.join(" ")
            );
        }
        self.finish_kit(Vec::new(), 0, &problems);
    }

    /// The kit dialog's `Enter`: put these of a kit's sounds on new tracks after the last, never
    /// over one, each named by its label and in its choke group, and the tracks in the first
    /// group with none, named after the kit and folded. It is one undo step, and if any sound
    /// won't load, nothing changes. Where the tracks have a kick, a snare or a hat, a beat from
    /// Grids' map is offered after.
    pub(crate) fn load_kit_tracks(&mut self, path: &Path, chosen: &[KitChoice]) {
        if chosen.is_empty() {
            return;
        }
        let kit = match load_kit(path) {
            Ok(kit) => kit,
            Err(error) => {
                self.services.status = error.to_string();
                return;
            }
        };
        let first = self.song().sound_tracks();
        let count = chosen.len();
        if first + count > MAX_SOUND_TRACKS {
            self.services.status = format!(
                "{count} more tracks would be over the {MAX_SOUND_TRACKS} a project can have"
            );
            return;
        }
        let seeds = chosen.iter().map(|sound| {
            let seed = Seed {
                label: sound.label.clone(),
                name: sound.name.clone(),
                play: sound.play,
                edit: sound.edit.as_deref().cloned(),
            };
            (sound.path.as_path(), seed)
        });
        let banked = match self.bank_kit_sounds(seeds) {
            Ok(banked) => banked,
            Err(error) => {
                self.services.status = error;
                return;
            }
        };
        let KitBanked {
            numbers,
            mut adds,
            seeds,
            defaults,
            problems,
            pool,
        } = banked;
        adds.push(Action::AddTracks(count));
        for (at, (sound, &sample)) in chosen.iter().zip(&numbers).enumerate() {
            let track = first + at;
            adds.push(Action::SetTrackSample { track, sample });
            adds.push(Action::SetTrackChoke {
                track,
                choke: sound.choke,
            });
            // A kit's sounds are drums, which a sampler alone can't say.
            adds.push(Action::SetTrackRole {
                track,
                role: Role::Drums,
            });
            if !sound.label.is_empty() {
                adds.push(Action::SetTrackName {
                    track,
                    name: sound.label.clone(),
                });
            }
        }
        let group = free_group(self.song());
        if let Some(number) = group {
            adds.push(Action::SetTrackGroup {
                first,
                last: first + count - 1,
                group: Some(number),
            });
            // The group moves along with the fixed tracks, past the new ones.
            let name = group_name(&kit.name, &kit.category);
            if let Some(at) = self.song().fixed_track(TrackKind::Group(number))
                && !name.is_empty()
            {
                adds.push(Action::SetTrackName {
                    track: at + count,
                    name,
                });
            }
        }
        let depth = self.services.history.undo_depth();
        self.services.samples = Arc::new(pool);
        self.services.apply(&Action::Batch(adds));
        if self.services.history.undo_depth() == depth {
            return;
        }
        self.fit_levels();
        // A cursor on a fixed track stays on it.
        if self.services.cursor.track >= first {
            self.services.cursor.track += count;
        }
        if let Some(number) = group {
            self.fold_group(number, true);
        }
        self.overlays.explorer.kit_file = Some(path.to_path_buf());
        let tracks = match count {
            1 => format!("track {:02}", first + 1),
            _ => format!("tracks {:02}-{:02}", first + 1, first + count),
        };
        self.services.status = match group {
            Some(number) => format!("Kit {}: {tracks} in G{number}, folded", kit.name),
            None => format!(
                "Kit {}: {tracks} in no group, as all {MAX_GROUPS} have tracks",
                kit.name
            ),
        };
        self.finish_kit(seeds, defaults, &problems);
        let tracks: Vec<usize> = (first..first + count).collect();
        if let Some(picker) = self.services.kit_beat_picker(&tracks) {
            self.show_picker(picker);
        }
    }

    /// Remove the bank's entries nothing names, as one undo step: no track's `Sample` and no
    /// step's `SMP`. The numbers of the rest stay as they are.
    pub(crate) fn clean_bank(&mut self) {
        let used = self.song().samples_in_use();
        let unused: Vec<u8> = self
            .song()
            .bank
            .iter()
            .map(|(number, _)| number)
            .filter(|number| !used.contains(number))
            .collect();
        if unused.is_empty() {
            self.services.status = "Every sample in the bank is played".to_owned();
            return;
        }
        let count = unused.len();
        let actions = unused
            .into_iter()
            .map(|number| Action::SetBankEntry {
                number,
                entry: None,
            })
            .collect();
        self.services.apply(&Action::Batch(actions));
        let noun = if count == 1 { "sample" } else { "samples" };
        self.services.status = format!("Removed {count} {noun} nothing plays: u to undo");
    }

    /// `:bank dup`: a second entry over the same files as the one the sample page or the current
    /// track plays, at the bank's first free number, with its points, settings and timeline, and
    /// the track playing it, as one undo step, so it can be cut and pasted on its own while the
    /// first plays as it did. Nothing is copied but the entry.
    pub(crate) fn dup_bank(&mut self) {
        let number = self
            .sample_page
            .marked_entry(self.modes.view, &self.services);
        let Some(entry) = self.song().bank.get(number).cloned() else {
            self.services.status = format!(
                "Track {:02} plays no sample to copy: K on Sample chooses one",
                self.services.cursor.track + 1
            );
            return;
        };
        let Some(free) = self.song().bank.free() else {
            self.services.status = "The bank is full: :bank clean makes room".to_owned();
            return;
        };
        let track = self.services.cursor.track;
        let copied = sample_text(self.song(), number);
        self.services.apply(&Action::Batch(vec![
            Action::SetBankEntry {
                number: free,
                entry: Some(entry),
            },
            Action::SetTrackSample {
                track,
                sample: free,
            },
        ]));
        self.sample_page.pinned = None;
        self.services.status = format!(
            "Sample {free:02X} is a copy of {copied}, over the same files, and track {:02} \
             plays it: u to undo",
            track + 1
        );
    }

    /// Choose what the current track's sampler plays, from the bank. With nothing in the bank yet,
    /// the explorer opens to add a file.
    pub(crate) fn open_bank_picker(&mut self) {
        self.modes.count = None;
        if self.song().bank.is_empty() {
            self.open_default_sample_picker();
            return;
        }
        let track = self.services.cursor.track;
        let current = self
            .song()
            .tracks
            .get(track)
            .map_or(0, |track| track.sample());
        let mut items = self
            .services
            .bank_items(|number| Pick::BankSample { track, number });
        items.push(
            Item::new("Add a file", Pick::Line(Line::Sample(None)))
                .meaning(":sample, from the kit and your folders"),
        );
        let at = self.services.bank_place(current);
        self.show_picker(Picker::new("Bank", items).opened_on(Some(at)));
    }

    /// Put a chosen bank entry in a slot as an `SMP`, keeping its mark.
    pub(crate) fn pick_sample_lock(&mut self, slot: usize, number: u8) {
        let mark = self
            .services
            .current_slot(slot)
            .filter(|cell| cell.command == Some(FxCommand::Set(SettingId::SAMPLE)))
            .map_or(Mark::default(), |cell| cell.mark);
        self.services.cursor.field = Field::FxValue(slot);
        self.set_field(FieldValue::Slot(
            slot,
            FxSlot {
                command: Some(FxCommand::Set(SettingId::SAMPLE)),
                value: u16::from(number) << 8,
                mark,
            },
        ));
    }
}
