//! The kit dialog, `:kit`: marking a kit's sounds and loading them as new tracks after the last,
//! in a new group named after the kit and folded, with a beat from Grids offered after.

use std::path::{Path, PathBuf};

use ratatui::crossterm::event::KeyCode;
use vt_engine::link::Realtime;
use vt_model::constants::MAX_GROUPS;
use vt_model::song::{Role, TrackKind};
use vt_model::step::Note;
use vt_tui::app::App;
use vt_tui::input::mode::Mode;
use vt_tui::input::mode::View;
use vt_tui::overlays::shape::KIT_BEAT_PICKER;
use vt_tui::services::banking::group_name;
use vt_tui::services::config::Settings;

use crate::common::*;

/// A kit folder holding `909.ron`, of a kick, a snare, two hats sharing a choke group and a pad,
/// with the app's settings pointing at it. Returns the kit.
fn kit_in_folder(app: &mut App) -> PathBuf {
    let kit = kit_file();
    std::fs::write(
        &kit,
        r#"(format_version: 1, sounds: [
            (label: "BD", name: "Kick", path: "drums/kick.wav"),
            (label: "SD", name: "Snare", path: "drums/snare.wav", gain: -3.0),
            (label: "CH", name: "Closed", path: "drums/hat.wav", choke: Some(1)),
            (label: "OH", name: "Open", path: "drums/snare.wav", choke: Some(1), tune: 5),
            (label: "PD", name: "Pad", path: "drums/kick.wav", tune: -12),
        ])"#,
    )
    .unwrap();
    app.services.settings = Settings {
        kits: vec![kit.parent().unwrap().display().to_string()],
        samples: Vec::new(),
        presets: String::new(),
        defaults: String::new(),
        describe: false,
        ..Settings::none()
    };
    kit
}

/// Open the dialog and go into the kit, on its first sound.
fn open_kit(app: &mut App) {
    command(app, "kit");
    assert_eq!(app.modes.mode, Mode::Picker);
    assert_eq!(
        explorer_rows(app)[..3],
        ["v kits", "  > drums", "  > 909"],
        "a kit opens, as a folder does"
    );
    press(app, "jl");
    assert_eq!(
        app.overlays
            .picker
            .as_ref()
            .unwrap()
            .current()
            .unwrap()
            .label,
        "BD"
    );
}

/// The group the new tracks went in, by its number, and its name.
fn group_of(app: &App, track: usize) -> Option<(u8, String)> {
    let song = app.song();
    let number = song.tracks[track].group?;
    let at = song.fixed_track(TrackKind::Group(number))?;
    Some((number, song.tracks[at].name.clone()))
}

fn names(app: &App) -> Vec<String> {
    let song = app.song();
    (0..song.sound_tracks())
        .map(|track| song.tracks[track].name.clone())
        .collect()
}

fn has_notes(app: &App, track: usize) -> bool {
    app.song().tracks[track].phrases.values().any(|phrase| {
        phrase
            .steps()
            .iter()
            .any(|step| matches!(step.note, Note::On(_)))
    })
}

fn ends_with(app: &App, track: usize, file: &str) -> bool {
    sample_of(app, track).is_some_and(|path| Path::new(&path).ends_with(file))
}

#[test]
fn marked_sounds_load_as_new_tracks_after_the_last_in_a_folded_group_as_one_undo() {
    let (mut app, _realtime) = app();
    kit_in_folder(&mut app);
    open_kit(&mut app);
    let hint = app.overlays.picker.as_ref().unwrap().shown_hint();
    assert_eq!(hint, Some("Space mark  a all  Enter load"));

    // x marks the kick and goes on to the snare, j passes it, Space marks the closed hat.
    press(&mut app, "xj ");
    let picker = app.overlays.picker.as_ref().unwrap();
    assert_eq!(picker.marked_count(), 2);
    assert_eq!(picker.current().unwrap().label, "OH");
    let depth = app.services.history.undo_depth();
    special(&mut app, KeyCode::Enter);

    // Two tracks were added after the two there, each with one sound named by its label.
    assert_eq!(app.song().sound_tracks(), 4);
    assert_eq!(names(&app), ["", "", "BD", "CH"]);
    assert_eq!(sample_of(&app, 0), None, "nothing written over");
    assert!(ends_with(&app, 2, "kick.wav"));
    assert!(ends_with(&app, 3, "hat.wav"));
    assert_eq!(app.song().tracks[3].choke, Some(1));
    assert_eq!(app.song().tracks[2].choke, None);
    // A kit's sounds are drums, and the tracks there before are left as they were.
    assert_eq!(app.song().tracks[2].role, Role::Drums);
    assert_eq!(app.song().tracks[0].role, Role::Auto);
    assert_eq!(app.song().bank.get(1).unwrap().title(), "BD Kick");

    // In the first group, named after the kit, folded.
    assert_eq!(group_of(&app, 2), Some((1, "909".to_owned())));
    assert_eq!(group_of(&app, 3), Some((1, "909".to_owned())));
    assert!(app.services.folds.is_closed(app.song(), 1));
    assert_eq!(
        app.services.history.undo_depth(),
        depth + 1,
        "one undo step"
    );
    assert_eq!(app.services.status, "Kit 909: tracks 03-04 in G1, folded");

    // The beat is offered, and Esc leaves the tracks empty.
    assert_eq!(app.overlays.picker.as_ref().unwrap().title, KIT_BEAT_PICKER);
    special(&mut app, KeyCode::Esc);
    assert_eq!(app.modes.mode, Mode::Normal);
    assert!(!has_notes(&app, 2) && !has_notes(&app, 3));
    assert_eq!(app.services.history.undo_depth(), depth + 1);

    // u takes the tracks, the group's name and the bank entries off together.
    press(&mut app, "u");
    assert_eq!(app.song().sound_tracks(), 2);
    assert!(app.song().bank.is_empty());
    let group = app.song().fixed_track(TrackKind::Group(1)).unwrap();
    assert_eq!(app.song().tracks[group].name, "G1");
}

#[test]
fn moving_onto_a_kits_sound_plays_it_and_marking_plays_nothing_more() {
    let (mut app, mut realtime) = app();
    let kit = kit_in_folder(&mut app);
    // Sounds of 50 ms, long enough to be sounding after a short block.
    for file in ["kick.wav", "snare.wav", "hat.wav"] {
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 48_000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let path = kit.parent().unwrap().join("drums").join(file);
        let mut writer = hound::WavWriter::create(path, spec).unwrap();
        for _ in 0..2400 {
            writer.write_sample(8000_i16).unwrap();
        }
        writer.finalize().unwrap();
    }
    // Whether a preview is sounding after a short block, which a play just sent would be.
    let sounding = |realtime: &mut Realtime, app: &mut App| {
        let mut out = vec![0.0; 128];
        realtime.process(&mut out);
        app.tick();
        realtime.engine().previews_sounding()
    };
    // Let the one-sample sound play out.
    let play_out = |realtime: &mut Realtime, app: &mut App| {
        for _ in 0..200 {
            if sounding(realtime, app) == 0 {
                break;
            }
        }
        assert_eq!(realtime.engine().previews_sounding(), 0);
    };
    let playing = |app: &App| {
        app.overlays
            .explorer
            .file_playing
            .clone()
            .unwrap_or_default()
    };
    open_kit(&mut app);
    app.finish_loading();
    assert!(
        playing(&app).ends_with("drums/kick.wav"),
        "{:?}",
        playing(&app)
    );
    assert_eq!(
        sounding(&mut realtime, &mut app),
        1,
        "it plays as the cursor lands"
    );
    play_out(&mut realtime, &mut app);

    press(&mut app, "j");
    app.finish_loading();
    assert!(playing(&app).ends_with("drums/snare.wav"));
    assert_eq!(sounding(&mut realtime, &mut app), 1);
    play_out(&mut realtime, &mut app);

    // x marks the snare and moves on to the closed hat, which plays for the move alone.
    press(&mut app, "x");
    app.finish_loading();
    assert!(playing(&app).ends_with("drums/hat.wav"));
    assert_eq!(sounding(&mut realtime, &mut app), 1);
    play_out(&mut realtime, &mut app);

    // a marks them all, and takes the marks off, where the cursor is: nothing plays again.
    press(&mut app, "a");
    assert_eq!(app.overlays.picker.as_ref().unwrap().marked_count(), 5);
    assert_eq!(sounding(&mut realtime, &mut app), 0, "a plays nothing");
    press(&mut app, "a");
    assert_eq!(sounding(&mut realtime, &mut app), 0);
    assert!(playing(&app).ends_with("drums/hat.wav"));

    // The hint shows its switch, and with the preview off the box is wide enough for it all.
    let (on, off) = (
        vt_tui::widgets::glyphs::SWITCH_ON,
        vt_tui::widgets::glyphs::SWITCH_OFF,
    );
    press(&mut app, "P");
    let text = picker_text(&app, 163, 42);
    assert!(
        text.contains(&format!(
            "╰ Space mark  a all  Enter load  H {off}   hidden  P {off}   preview  A {on}   audition ─╯"
        )),
        "{text}"
    );
    // A turns it off, as in the sample explorer.
    press(&mut app, "A");
    assert_eq!(app.overlays.explorer.file_playing, None);
    press(&mut app, "j");
    assert_eq!(
        app.overlays.explorer.file_wanted, None,
        "nothing plays while it's off"
    );
    assert_eq!(sounding(&mut realtime, &mut app), 0);
}

#[test]
fn a_marks_them_all_and_the_beat_plays_on_the_kick_snare_and_first_hat() {
    let (mut app, _realtime) = app();
    kit_in_folder(&mut app);
    command(&mut app, "kit");
    // a on the kit itself opens it and marks every sound; again takes the marks off.
    press(&mut app, "ja");
    assert_eq!(app.overlays.picker.as_ref().unwrap().marked_count(), 5);
    press(&mut app, "a");
    assert_eq!(app.overlays.picker.as_ref().unwrap().marked_count(), 0);
    press(&mut app, "a");
    let depth = app.services.history.undo_depth();
    special(&mut app, KeyCode::Enter);
    assert_eq!(names(&app), ["", "", "BD", "SD", "CH", "OH", "PD"]);
    assert_eq!(
        app.song().tracks[5].choke,
        Some(1),
        "the hats share a group"
    );
    assert!(ends_with(&app, 5, "snare.wav"));
    assert_eq!(
        app.song()
            .bank
            .get(app.song().tracks[5].sample())
            .unwrap()
            .edit
            .play
            .tune,
        5
    );
    for track in 2..7 {
        assert_eq!(group_of(&app, track).map(|(number, _)| number), Some(1));
    }

    // Enter takes the beat: the kick, the snare and the closed hat, each its own part.
    let picker = app.overlays.picker.as_ref().unwrap();
    assert_eq!(picker.title, KIT_BEAT_PICKER);
    assert_eq!(
        picker.current().unwrap().meaning,
        "A beat on BD SD CH from Grids' map"
    );
    special(&mut app, KeyCode::Enter);
    assert!(has_notes(&app, 2) && has_notes(&app, 3) && has_notes(&app, 4));
    assert!(!has_notes(&app, 5) && !has_notes(&app, 6));
    let kick: Vec<bool> = app.song().tracks[2].phrases[&0]
        .steps()
        .iter()
        .map(|step| matches!(step.note, Note::On(_)))
        .collect();
    assert!(kick[0], "the kick starts the bar");
    assert_ne!(
        app.song().tracks[2].phrases[&0].steps(),
        app.song().tracks[4].phrases[&0].steps(),
        "each plays its own part"
    );
    assert_eq!(
        app.services.history.undo_depth(),
        depth + 2,
        "the beat is a step of its own"
    );
    press(&mut app, "u");
    assert!(!has_notes(&app, 2));
    assert_eq!(app.song().sound_tracks(), 7, "u takes the beat off first");
    press(&mut app, "u");
    assert_eq!(app.song().sound_tracks(), 2);
}

#[test]
fn enter_with_nothing_marked_loads_the_sound_under_the_cursor() {
    let (mut app, _realtime) = app();
    kit_in_folder(&mut app);
    open_kit(&mut app);
    press(&mut app, "jjjj");
    assert_eq!(
        app.overlays
            .picker
            .as_ref()
            .unwrap()
            .current()
            .unwrap()
            .label,
        "PD"
    );
    special(&mut app, KeyCode::Enter);
    assert_eq!(names(&app), ["", "", "PD"]);
    assert_eq!(group_of(&app, 2), Some((1, "909".to_owned())));
    assert_eq!(app.services.status, "Kit 909: track 03 in G1, folded");
    // A pad isn't a drum, so no beat is offered.
    assert_eq!(app.modes.mode, Mode::Normal);

    // Loading again goes after it, in the next group, and never over a track. The dialog opens
    // on the kit last loaded from, open.
    command(&mut app, "kit");
    assert_eq!(
        app.overlays
            .picker
            .as_ref()
            .unwrap()
            .current()
            .unwrap()
            .label,
        "909"
    );
    press(&mut app, "l");
    special(&mut app, KeyCode::Enter);
    assert_eq!(names(&app), ["", "", "PD", "BD"]);
    assert_eq!(group_of(&app, 3), Some((2, "909".to_owned())));
    special(&mut app, KeyCode::Esc);
}

#[test]
fn marks_stay_in_one_kit_and_a_missing_sound_cant_be_marked() {
    let (mut app, _realtime) = app();
    let kit = kit_in_folder(&mut app);
    std::fs::write(
        kit.with_file_name("808.ron"),
        r#"(format_version: 1, sounds: [
            (label: "BD", path: "drums/kick.wav"),
            (label: "GH", path: "drums/gone.wav"),
        ])"#,
    )
    .unwrap();
    command(&mut app, "kit");
    assert_eq!(
        explorer_rows(&app)[..4],
        ["v kits", "  > drums", "  > 808", "  > 909"]
    );
    // Two of the 909's marked, then one of the 808's takes their place.
    press(&mut app, "jjl");
    assert_eq!(
        app.overlays
            .picker
            .as_ref()
            .unwrap()
            .current()
            .unwrap()
            .label,
        "BD"
    );
    press(&mut app, "  ");
    assert_eq!(app.overlays.picker.as_ref().unwrap().marked_count(), 2);
    press(&mut app, "kkkkl");
    assert_eq!(explorer_rows(&app)[3..5], ["      BD", "      GH"]);
    press(&mut app, "x");
    assert_eq!(app.overlays.picker.as_ref().unwrap().marked_count(), 1);
    // The missing one isn't marked, by Space or by a.
    press(&mut app, "x");
    assert_eq!(app.overlays.picker.as_ref().unwrap().marked_count(), 1);
    press(&mut app, "ka");
    assert_eq!(
        app.overlays.picker.as_ref().unwrap().marked_count(),
        0,
        "all there are marked already, so a takes them off"
    );
    press(&mut app, "a");
    assert_eq!(app.overlays.picker.as_ref().unwrap().marked_count(), 1);
    special(&mut app, KeyCode::Enter);
    assert_eq!(names(&app), ["", "", "BD"]);
    assert_eq!(group_of(&app, 2), Some((1, "808".to_owned())));
    special(&mut app, KeyCode::Esc);
}

#[test]
fn with_every_group_taken_the_tracks_go_in_none() {
    let (mut app, _realtime) = app();
    kit_in_folder(&mut app);
    command(&mut app, &format!("track add {}", MAX_GROUPS - 2));
    for group in 1..=MAX_GROUPS {
        command(&mut app, &format!("group {group} {group}-{group}"));
    }
    open_kit(&mut app);
    special(&mut app, KeyCode::Enter);
    let added = MAX_GROUPS;
    assert_eq!(app.song().tracks[added].name, "BD");
    assert_eq!(app.song().tracks[added].group, None);
    assert_eq!(
        app.services.status,
        format!("Kit 909: track 05 in no group, as all {MAX_GROUPS} have tracks")
    );
    special(&mut app, KeyCode::Esc);
}

#[test]
fn the_kit_in_the_dialog_still_puts_its_sounds_on_tracks_from_the_first_with_l() {
    let (mut app, _realtime) = app();
    kit_in_folder(&mut app);
    command(&mut app, "kit");
    press(&mut app, "jL");
    assert_eq!(names(&app), ["BD", "SD", "CH", "OH", "PD"]);
    assert_eq!(app.song().tracks[0].group, None);
    assert_eq!(app.services.status, "Kit 909: 5 tracks");
}

#[test]
fn a_group_is_named_by_the_first_word_of_its_kit() {
    assert_eq!(group_name("909", ""), "909");
    assert_eq!(group_name("909 Core Kit", "Drum Machines"), "909");
    assert_eq!(group_name("Rytm Analog", "Drum Machines"), "RYTM");
    assert_eq!(group_name("Perc Kitchen Kit", "Acoustic"), "PERC");
    assert_eq!(
        group_name("Percussion Core Kit", "Acoustic"),
        "PERCU",
        "a long word is cut to five"
    );
}

#[test]
fn a_generic_first_word_gives_way_to_the_kits_category() {
    assert_eq!(group_name("Kit-808", "Drum Machines"), "DRUMS");
    assert_eq!(
        group_name("Drum Machine Selector Kit", "Selector Kits"),
        "DRUMS"
    );
    assert_eq!(group_name("Core Kit", "Perc"), "PERC", "a short category");
    assert_eq!(
        group_name("Kit 3", "Electronic"),
        "DRUMS",
        "a category too long for a name"
    );
    assert_eq!(group_name("", ""), "DRUMS");
}

#[test]
fn the_dialog_shows_the_marks_and_counts_them() {
    let (mut app, _realtime) = app();
    kit_in_folder(&mut app);
    open_kit(&mut app);
    press(&mut app, "x");
    let lines = screen_cells(&mut app);
    let text = lines.join("\n");
    assert!(text.contains(" Kits 1 marked "), "{text}");
    assert!(text.contains("Space mark  a all  Enter load"), "{text}");
    let bd = lines.iter().find(|line| line.contains("BD  Kick")).unwrap();
    assert!(bd.contains('\u{f0132}'), "a ticked pad: {bd}");
    let sd = lines
        .iter()
        .find(|line| line.contains("SD  Snare"))
        .unwrap();
    assert!(!sd.contains('\u{f0132}'), "{sd}");
}

#[test]
fn a_group_named_after_its_kit_fits_its_column_folded_or_open() {
    let (mut app, _realtime) = app();
    kit_in_folder(&mut app);
    open_kit(&mut app);
    special(&mut app, KeyCode::Enter);
    special(&mut app, KeyCode::Esc);
    let text = |buffer: &ratatui::buffer::Buffer| -> String {
        let area = buffer.area;
        (0..area.height)
            .map(|y| {
                (0..area.width)
                    .map(|x| buffer[(x, y)].symbol())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    // Whole, with the fold mark beside it, in the song view's group column and on the mixer.
    let song = text(&drawn(&app, View::Song));
    assert!(song.contains("909\u{f084c}\u{a0}  A"), "{song}");
    let mixer = text(&drawn(&app, View::Mixer));
    assert!(mixer.contains("909\u{f084c}"), "{mixer}");
    app.fold_group(1, false);
    let song = text(&drawn(&app, View::Song));
    assert!(song.contains("BD  909    A"), "{song}");
}
