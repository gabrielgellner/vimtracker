//! The sample page's timeline (#280, decision 489): `d`, `y`, `p` and `P` cut, copy and paste as
//! edits to the entry's list of segments over files that are never written, `~` turns a selection
//! round, `.` does it again, and `u` takes each back. The points follow as Vim's marks follow
//! text, the steps' `SLI` locks with them, and a register pasted into another entry plays the
//! first entry's file there.

use std::sync::Arc;
use std::time::Instant;

use ratatui::crossterm::event::KeyCode;
use vt_engine::engine::Engine;
use vt_engine::link::{Realtime, connect};
use vt_engine::published::Published;
use vt_model::action::Action;
use vt_model::analysis::Analysis;
use vt_model::bank::{BankEntry, ContentHash, Loop, Segment, Source};
use vt_model::file_defaults::file_count;
use vt_model::sample::{Decoded, SampleData};
use vt_model::samples::SamplePool;
use vt_model::selection::Field;
use vt_model::settings::SettingId;
use vt_model::song::{Machine, Song};
use vt_model::timeline::JOIN_FRAMES;
use vt_tui::app::App;
use vt_tui::input::keys::{Key, parse_sequence};
use vt_tui::input::mode::View;

const RATE: u32 = 48_000;
/// One second, in four slices of a quarter each once `:slice 4` cuts it.
const LENGTH: usize = 48_000;
const QUARTER: u64 = 12_000;
const ONE: ContentHash = ContentHash(0xA1);
const TWO: ContentHash = ContentHash(0xB2);

/// A file whose left channel rises from `from` by a 48 000th each frame, and whose right is its
/// opposite, so where each frame of a composition came from shows in its value.
fn ramp(from: f32) -> Decoded {
    let samples = (0..LENGTH)
        .flat_map(|at| {
            let value = from + at as f32 / LENGTH as f32;
            [value, -value]
        })
        .collect();
    Decoded {
        samples,
        channels: 2,
        rate: RATE,
    }
}

/// The value of a frame of `one.wav`, and of `two.wav`.
fn one(at: u64) -> f32 {
    at as f32 / LENGTH as f32
}

fn two(at: u64) -> f32 {
    2.0 + one(at)
}

/// An app whose first track plays `one.wav` and whose second `two.wav`, on the sample page with
/// the first cut into four slices.
fn on_page() -> (App, Realtime) {
    let mut song = Song::new(2);
    let mut pool = SamplePool::default();
    for (track, (name, hash, from)) in [("one.wav", ONE, 0.0), ("two.wav", TWO, 2.0)]
        .into_iter()
        .enumerate()
    {
        let decoded = ramp(from);
        pool.insert(
            name,
            SampleData {
                frames: decoded.samples.as_chunks::<2>().0.to_vec(),
            },
        );
        pool.insert_analysis(Arc::new(Analysis::of(hash, &decoded)));
        let number = song.bank.add(BankEntry::of_file(name, hash)).unwrap();
        song.tracks[track].machine = Machine::Sampler;
        song.tracks[track].set_setting(SettingId::SAMPLE, number);
    }
    let samples = Arc::new(pool);
    let version = Arc::new(Published::new(Arc::new(song.clone()), Arc::clone(&samples)));
    let (handle, realtime) = connect(Engine::new(RATE, version));
    let mut app = crate::common::new_app(song, None, samples, handle, RATE);
    keys(&mut app, "Space 0");
    assert_eq!(app.modes.view, View::Sample);
    command(&mut app, "slice 4");
    assert_eq!(starts(&app, 1), [0, QUARTER, 2 * QUARTER, 3 * QUARTER]);
    (app, realtime)
}

fn keys(app: &mut App, names: &str) {
    for key in parse_sequence(names).unwrap() {
        app.key(key, Instant::now());
        app.key_released(key, Instant::now());
    }
}

fn command(app: &mut App, line: &str) {
    keys(app, ":");
    for c in line.chars() {
        app.key(Key::new(KeyCode::Char(c)), Instant::now());
    }
    app.key(Key::new(KeyCode::Enter), Instant::now());
}

fn entry(app: &App, number: u8) -> BankEntry {
    app.song().bank.get(number).unwrap().clone()
}

fn starts(app: &App, number: u8) -> Vec<u64> {
    let points = &app.song().bank.get(number).unwrap().edit.points;
    points.slices.iter().map(|slice| slice.start).collect()
}

/// What an entry plays, as the pool holds it: its file, or its timeline composed.
fn frames(app: &App, number: u8) -> Vec<[f32; 2]> {
    let played = entry(app, number).played().unwrap();
    let pool = &app.services.samples;
    let id = pool
        .id_of(&played.path)
        .expect("composed as the song was published");
    pool.get(id).unwrap().frames.clone()
}

/// Whether a frame holds this value, as the ramps have them.
fn is(frame: [f32; 2], value: f32) -> bool {
    (frame[0] - value).abs() < 1e-6 && (frame[1] + value).abs() < 1e-6
}

fn piece(path: &str, hash: ContentHash, start: u64, len: u64) -> Segment {
    Segment {
        start,
        len: Some(len),
        ..Segment::whole(Source {
            path: path.to_owned(),
            hash,
        })
    }
}

/// Far enough from a join that the crossfade doesn't reach.
const CLEAR: u64 = JOIN_FRAMES as u64;

#[test]
fn dd_cuts_the_slice_closing_the_gap_and_u_takes_it_back() {
    let (mut app, _realtime) = on_page();
    let before = entry(&app, 1);
    let depth = app.services.history.undo_depth();
    keys(&mut app, "j d d");
    assert!(
        app.services.status.starts_with("Cut"),
        "{}",
        app.services.status
    );
    assert_eq!(
        app.services.history.undo_depth(),
        depth + 1,
        "one undo step"
    );
    assert_eq!(
        entry(&app, 1).edit.timeline.segments,
        [
            piece("one.wav", ONE, 0, QUARTER),
            piece("one.wav", ONE, 2 * QUARTER, 2 * QUARTER)
        ]
    );
    assert_eq!(starts(&app, 1), [0, QUARTER, 2 * QUARTER]);
    assert_eq!(app.sample_page.cursor, QUARTER);
    let cut = frames(&app, 1);
    assert_eq!(cut.len() as u64, 3 * QUARTER);
    assert!(is(cut[100], one(100)));
    assert!(is(cut[(QUARTER - CLEAR) as usize], one(QUARTER - CLEAR)));
    assert!(is(
        cut[(QUARTER + CLEAR) as usize],
        one(2 * QUARTER + CLEAR)
    ));
    // The page shows what plays now.
    assert_eq!(app.sample_shown().unwrap().length(), 3 * QUARTER);
    keys(&mut app, "u");
    assert_eq!(entry(&app, 1), before);
    assert_eq!(frames(&app, 1).len(), LENGTH);
    keys(&mut app, "C-r");
    assert_eq!(frames(&app, 1), cut);
}

#[test]
fn the_join_a_cut_leaves_is_crossfaded_with_no_click() {
    let (mut app, _realtime) = on_page();
    keys(&mut app, "j d d");
    let cut = frames(&app, 1);
    let join = QUARTER as usize;
    let around = join - 2 * JOIN_FRAMES..join + 2 * JOIN_FRAMES;
    let step = |frames: &[[f32; 2]]| {
        frames
            .windows(2)
            .map(|pair| (pair[1][0] - pair[0][0]).abs())
            .fold(0.0, f32::max)
    };
    // Straight from the end of slice 00 to the start of slice 02 jumps a quarter of the ramp.
    let hard = one(2 * QUARTER) - one(QUARTER - 1);
    let faded = step(&cut[around]);
    assert!(hard > 0.24);
    assert!(faded < hard / 20.0, "{faded} against {hard}");
}

#[test]
fn slices_are_rearranged_with_dd_and_p() {
    let (mut app, _realtime) = on_page();
    // Slice 00 cut, and put back after what's now the first: 01, 00, 02, 03.
    keys(&mut app, "d d p");
    assert_eq!(starts(&app, 1), [0, QUARTER, 2 * QUARTER, 3 * QUARTER]);
    assert_eq!(app.sample_page.cursor, QUARTER, "on what was pasted");
    assert_eq!(
        entry(&app, 1).edit.timeline.segments,
        [
            piece("one.wav", ONE, QUARTER, QUARTER),
            piece("one.wav", ONE, 0, QUARTER),
            piece("one.wav", ONE, 2 * QUARTER, 2 * QUARTER)
        ]
    );
    let swapped = frames(&app, 1);
    assert!(is(swapped[100], one(QUARTER + 100)));
    assert!(is(swapped[(QUARTER + CLEAR) as usize], one(CLEAR)));
    assert!(is(swapped[(3 * QUARTER) as usize], one(3 * QUARTER)));
    // `P` puts it before the slice instead, and `yy` copies without cutting.
    keys(&mut app, "y y G P");
    assert_eq!(starts(&app, 1).len(), 5);
    assert_eq!(frames(&app, 1).len() as u64, 5 * QUARTER);
}

#[test]
fn a_selection_of_frames_or_of_slices_is_cut_copied_pasted_over_and_reselected() {
    let (mut app, _realtime) = on_page();
    // `V` and `j` select slices 00 and 01 whole, from wherever the cursor is in them.
    app.sample_page.cursor = 500;
    keys(&mut app, "V j");
    assert_eq!(app.sample_page.selection(), Some(0..2 * QUARTER));
    keys(&mut app, "y");
    assert_eq!(app.sample_page.anchor, None, "y ends the selection");
    // `gv` brings it back, whole slices still, and `v` goes on selecting its frames.
    keys(&mut app, "g v");
    assert_eq!(app.sample_page.selection(), Some(0..2 * QUARTER));
    keys(&mut app, "v");
    assert_eq!(app.sample_page.selection(), Some(0..2 * QUARTER));
    assert!(!app.sample_page.linewise());
    keys(&mut app, "Esc");
    // Slice 03, a quarter, replaced by the two copied: five quarters long, the last two the
    // first two again.
    keys(&mut app, "G V p");
    assert_eq!(frames(&app, 1).len() as u64, 5 * QUARTER);
    assert_eq!(
        starts(&app, 1),
        [0, QUARTER, 2 * QUARTER, 3 * QUARTER, 4 * QUARTER]
    );
    assert!(is(
        frames(&app, 1)[(4 * QUARTER + CLEAR) as usize],
        one(QUARTER + CLEAR)
    ));
    // What `p` replaced is in the unnamed register, as Vim keeps it.
    let unnamed = &app.sample_page.clips[&'"'];
    assert_eq!(
        unnamed.segments,
        [piece("one.wav", ONE, 3 * QUARTER, QUARTER)]
    );
}

#[test]
fn d_with_a_motion_goes_to_where_it_lands() {
    let (mut app, _realtime) = on_page();
    // `d$` from the start of slice 01 to its last frame takes it all, as `dd` would.
    keys(&mut app, "j d $");
    assert_eq!(starts(&app, 1), [0, QUARTER, 2 * QUARTER]);
    assert_eq!(frames(&app, 1).len() as u64, 3 * QUARTER);
    // `dj` takes the slice the cursor is in and the next, whole.
    keys(&mut app, "d j");
    assert_eq!(starts(&app, 1), [0]);
    assert_eq!(frames(&app, 1).len() as u64, QUARTER);
    // A key that isn't a motion says what `d` takes, and changes nothing.
    keys(&mut app, "d z z");
    assert!(
        app.services.status.contains("takes a motion"),
        "{}",
        app.services.status
    );
}

#[test]
fn d_quote_a_cuts_up_to_the_slice_a_names() {
    let (mut app, _realtime) = on_page();
    keys(&mut app, "2 g g m a g g");
    assert_eq!(app.sample_page.cursor, 0);
    keys(&mut app, "d ' a");
    // Slices 00 to 02 went, with the mark, and 03 is all that's left.
    assert_eq!(frames(&app, 1).len() as u64, QUARTER);
    assert_eq!(entry(&app, 1).edit.points.marked('a'), None);
    assert!(is(frames(&app, 1)[100], one(3 * QUARTER + 100)));
}

#[test]
fn points_marks_and_sli_locks_follow_a_cut_a_paste_and_a_replace() {
    let (mut app, _realtime) = on_page();
    let mut edited = entry(&app, 1);
    edited.edit.points.end = Some(45_000);
    edited.edit.points.loop_ = Some(Loop {
        start: 40_000,
        end: 44_000,
        crossfade: 0,
    });
    assert!(edited.edit.points.set_mark('b', 3));
    app.services.apply(&Action::SetBankEntry {
        number: 1,
        entry: Some(edited),
    });
    // A step on the first track plays slice 03 by number.
    app.services.apply(&Action::SetStep {
        track: 0,
        phrase: 0,
        step: 0,
        value: "C-3 -- --- sampler.slice:03 ---".parse().unwrap(),
    });
    app.services.cursor.field = Field::FxValue(1);
    let lock = |app: &App| app.services.phrase_here().unwrap().steps()[0].fx[1].coarse();
    assert_eq!(lock(&app), 3);
    // Cut slice 01: later points come back a quarter, and the lock follows its sound to 02.
    keys(&mut app, "j d d");
    let points = entry(&app, 1).edit.points;
    assert_eq!(points.end, Some(45_000 - QUARTER));
    assert_eq!(
        points.loop_.map(|looped| (looped.start, looped.end)),
        Some((40_000 - QUARTER, 44_000 - QUARTER))
    );
    assert_eq!(points.marked('b'), Some(2));
    assert_eq!(lock(&app), 2);
    // Pasted back before what's now 01, the points and lock go back on.
    keys(&mut app, "P");
    let points = entry(&app, 1).edit.points;
    assert_eq!(points.end, Some(45_000));
    assert_eq!(points.marked('b'), Some(3));
    assert_eq!(lock(&app), 3);
    assert!(entry(&app, 1).edit.timeline.is_plain(), "whole again");
    // Slice 00 replaced by a copy of slice 01: the same length, so everything else stays.
    keys(&mut app, "y y g g V p");
    let points = entry(&app, 1).edit.points;
    assert_eq!(starts(&app, 1), [0, QUARTER, 2 * QUARTER, 3 * QUARTER]);
    assert_eq!(points.end, Some(45_000));
    assert_eq!(points.marked('b'), Some(3));
    assert!(is(frames(&app, 1)[100], one(QUARTER + 100)));
}

#[test]
fn tilde_on_a_selection_turns_it_round_and_again_gives_it_back() {
    let (mut app, _realtime) = on_page();
    keys(&mut app, "j V ~");
    assert_eq!(
        entry(&app, 1).edit.timeline.segments[1],
        Segment {
            reverse: true,
            ..piece("one.wav", ONE, QUARTER, QUARTER)
        }
    );
    let turned = frames(&app, 1);
    assert!(is(
        turned[(QUARTER + CLEAR) as usize],
        one(2 * QUARTER - 1 - CLEAR)
    ));
    assert_eq!(starts(&app, 1), [0, QUARTER, 2 * QUARTER, 3 * QUARTER]);
    // Without a selection, `~` still reverses how the slice plays.
    keys(&mut app, "V ~");
    assert!(entry(&app, 1).edit.timeline.is_plain());
    keys(&mut app, "~");
    assert_eq!(
        entry(&app, 1).edit.points.slices[1].over.reverse,
        Some(true)
    );
}

#[test]
fn dot_cuts_again_from_the_cursor() {
    let (mut app, _realtime) = on_page();
    keys(&mut app, "d d .");
    assert_eq!(starts(&app, 1), [0, QUARTER]);
    assert!(is(frames(&app, 1)[100], one(2 * QUARTER + 100)));
    keys(&mut app, "u");
    assert_eq!(starts(&app, 1).len(), 3);
}

#[test]
fn a_register_pasted_into_another_entry_plays_the_first_entrys_file() {
    let (mut app, _realtime) = on_page();
    keys(&mut app, "\" a y y");
    // The second track's sample, `two.wav`, with slice 00 of `one.wav` pasted at its end.
    keys(&mut app, "W");
    assert_eq!(app.sample_shown().unwrap().number, 2);
    keys(&mut app, "G \" a p");
    let stitched = entry(&app, 2);
    assert_eq!(
        stitched.edit.timeline.segments,
        [
            piece("two.wav", TWO, 0, LENGTH as u64),
            piece("one.wav", ONE, 0, QUARTER)
        ]
    );
    assert_eq!(file_count(&stitched), 2);
    assert_eq!(file_count(&entry(&app, 1)), 1, "the first is as it was");
    let frames = frames(&app, 2);
    assert_eq!(frames.len(), LENGTH + QUARTER as usize);
    assert!(is(frames[100], two(100)));
    assert!(is(frames[LENGTH + 1000], one(1000)));
    // Adding `one.wav` to the bank again finds its whole entry, not the stitched one.
    assert_eq!(
        app.song()
            .bank
            .find(&stitched.edit.timeline.segments[1].source),
        Some(1)
    );
}

#[test]
fn bank_dup_makes_a_second_entry_over_the_same_file_to_cut_on_its_own() {
    let (mut app, _realtime) = on_page();
    command(&mut app, "bank dup");
    assert!(
        app.services.status.contains("copy of 01"),
        "{}",
        app.services.status
    );
    let track = app.song().tracks[0].sample();
    assert_eq!(track, 3);
    assert_eq!(entry(&app, 3), entry(&app, 1));
    keys(&mut app, "d d");
    assert_eq!(frames(&app, 3).len() as u64, 3 * QUARTER);
    assert!(
        entry(&app, 1).edit.timeline.is_plain(),
        "the first plays as it did"
    );
    keys(&mut app, "u u");
    assert!(app.song().bank.get(3).is_none());
    assert_eq!(app.song().tracks[0].sample(), 1);
}

#[test]
fn undo_and_redo_over_a_run_of_edits_give_the_same_frames() {
    let (mut app, _realtime) = on_page();
    let mut seen = vec![frames(&app, 1)];
    for edit in ["j d d", "p", "g g V j ~", "G y y P", "2 g g v l l d"] {
        keys(&mut app, edit);
        seen.push(frames(&app, 1));
    }
    for at in (0..seen.len() - 1).rev() {
        keys(&mut app, "u");
        assert_eq!(frames(&app, 1), seen[at], "undone to {at}");
    }
    for (at, was) in seen.iter().enumerate().skip(1) {
        keys(&mut app, "C-r");
        assert_eq!(&frames(&app, 1), was, "redone to {at}");
    }
}

#[test]
fn an_entry_stitched_from_two_files_has_no_file_default_and_says_to_save_a_kit() {
    let defaults = std::env::temp_dir().join(format!("vt-stitched-{}", std::process::id()));
    let (mut app, _realtime) = on_page();
    app.services.settings.defaults = defaults.display().to_string();
    keys(&mut app, "y y W G p");
    assert_eq!(file_count(&entry(&app, 2)), 2);
    command(&mut app, "sample default");
    let said = app.services.status.clone();
    let files = std::fs::read_dir(&defaults).map_or(0, |files| files.count());
    let _ = std::fs::remove_dir_all(&defaults);
    assert!(said.contains(":kit save"), "{said}");
    assert_eq!(files, 0, "nothing saved");
}

#[test]
fn nothing_is_written_and_an_undo_step_keeps_the_entry_not_its_audio() {
    let folder = std::env::temp_dir().join(format!("vt-timeline-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let (mut app, _realtime) = on_page();
    app.services.folder = Some(folder.clone());
    keys(&mut app, "j d d p g g V ~ G y y P");
    let written: Vec<_> = std::fs::read_dir(&folder).unwrap().collect();
    std::fs::remove_dir_all(&folder).unwrap();
    assert!(written.is_empty(), "{written:?}");
    // The song each undo step keeps holds the entry, a few hundred bytes, never the frames.
    let kept = ron::to_string(&entry(&app, 1)).unwrap();
    let audio = frames(&app, 1).len() * std::mem::size_of::<[f32; 2]>();
    assert!(kept.len() < 2000, "{}", kept.len());
    assert!(kept.len() * 100 < audio);
}

#[test]
fn every_key_of_the_timeline_is_listed() {
    let (app, _realtime) = on_page();
    let rows = app.help_rows().join("\n");
    for (keys, says) in [
        ("V ", "whole slices"),
        ("d ", "dd the slice"),
        ("y ", "yy the slice"),
        ("p ", "Paste after"),
        ("P ", "Paste before"),
        (". ", "cut, paste, reverse or freeze"),
        ("! ", "!! the slice"),
        ("g d ", "Open the freeze here"),
        ("g x ", "Unfreeze here"),
        ("~ ", "turn the selection round"),
    ] {
        assert!(
            rows.lines()
                .any(|row| row.trim_start().starts_with(keys) && row.contains(says)),
            "{keys}"
        );
    }
}
