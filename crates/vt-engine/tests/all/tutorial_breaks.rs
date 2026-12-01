//! The sample editor chapter's songs, in `docs/manual/src/tutorials/songs` with the others, which
//! [`tutorial_songs`](crate::tutorial_songs) lists, saves and checks. Each plays one break from
//! Ableton Live's Core Library, `Jazz Break 125 bpm.aif`, which the repository can't ship: the
//! songs point at it where Live 12 Suite keeps it, as the kits `vimtracker kits import-ableton`
//! writes point into the library where it is, and the builders never read it, so the songs on disk
//! are checked everywhere. What needs the audio, rendering them and the checks below, finds the
//! file in whichever Live is in `/Applications`, and says it's skipped where there's none.
//!
//! Every edit is the sample editor's own, through the model: slicing, moving a point, cutting and
//! pasting the timeline, reversing a slice, and freezing a region. None writes audio, so the songs
//! need no files of their own. Recording does, so `resampled` is the song set up to record into.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use vt_engine::published::render_key;
use vt_engine::recipes::render_recipe;
use vt_model::action::{Action, edit};
use vt_model::bank::{BankEntry, ContentHash, Segment, Source};
use vt_model::insert::{Distort, DistortType, Insert, Reverb};
use vt_model::recipe::{DEFAULT_TAIL_MS, FrameRange, RenderContext, Reverse, Step as RecipeStep};
use vt_model::samples::SamplePool;
use vt_model::scale::{Scale, ScaleKind};
use vt_model::settings::SettingId;
use vt_model::song::{Phrase, Song};
use vt_model::step::Step;
use vt_model::timeline::FileSize;

/// The break, where Live 12 Suite keeps it.
const BREAK_PATH: &str = "/Applications/Ableton Live 12 Suite.app/Contents/App-Resources/Core \
                          Library/Samples/Loops/Drums/Full/Jazz Break 125 bpm.aif";

/// The break's file within a Live's Core Library.
const IN_LIBRARY: &str = "Samples/Loops/Drums/Full/Jazz Break 125 bpm.aif";

/// What's in it: 24-bit stereo at 44.1 kHz, two bars at 125 BPM, 3.84 s.
const BREAK_HASH: ContentHash = ContentHash(0x5923_2e32_0ddf_e293_ffce_509b_9f7f_689e);
const BREAK_RATE: u32 = 44_100;
const BREAK_FRAMES: u64 = 169_344;

/// A sixteenth at 125 BPM, in the file's frames: the break is 32 of them.
const SIXTEENTH: u64 = 5_292;

/// Where each of its 32 hits starts, as `Sens` 50 finds them and `w` stops: each near a
/// sixteenth, a few played a little late or early.
const HITS: [u64; 32] = [
    0, 5171, 10631, 15768, 21256, 26861, 32582, 37047, 42354, 47587, 53160, 58258, 63346, 68687,
    74044, 79272, 84713, 90281, 95212, 100594, 105953, 111533, 116564, 121719, 127044, 132259,
    137830, 142930, 148200, 153359, 158716, 163944,
];

/// The rate the songs are rendered at.
const RATE: u32 = 48_000;

/// Every song of the chapter, by its folder's name, in its order.
pub fn songs() -> Vec<(&'static str, Song)> {
    vec![
        ("break-sliced", break_sliced()),
        ("slices-fixed", slices_fixed()),
        ("region-edits", region_edits()),
        ("freeze", freeze()),
        ("resampled", resampled()),
    ]
}

/// Whether a song is one of the chapter's, which play the break.
pub fn plays_the_break(name: &str) -> bool {
    songs().iter().any(|(own, _)| *own == name)
}

// Building blocks.

/// The size of the break's file, as the pool would say once it's loaded, so the builders edit its
/// timeline without reading it.
fn size(source: &Source) -> Option<FileSize> {
    (source.hash == BREAK_HASH).then_some(FileSize {
        rate: BREAK_RATE,
        frames: BREAK_FRAMES,
    })
}

/// Run an edit on the song, as a key in the program would.
fn apply(song: Song, action: &Action) -> Song {
    let next = edit(&Arc::new(song), action).expect("the edit applies");
    Arc::try_unwrap(next).unwrap_or_else(|shared| (*shared).clone())
}

/// A song at 125 BPM, the break's tempo, of one sampler track, `BR`, on bank entry `01`, the
/// break as it comes.
fn break_song(name: &str) -> Song {
    let mut song = Song::new(1);
    song.name = name.to_owned();
    song.millibpm = 125_000;
    song.saved_scale = Scale {
        on: true,
        root: 0,
        kind: ScaleKind::Minor,
    };
    let mut entry = BankEntry::of_file(BREAK_PATH, BREAK_HASH);
    entry.name = "Jazz Break 125 bpm".to_owned();
    let mut song = apply(
        song,
        &Action::SetBankEntry {
            number: 1,
            entry: Some(entry),
        },
    );
    song.tracks[0].name = "BR".to_owned();
    song.tracks[0].set_setting(SettingId::SAMPLE, 1);
    song
}

/// The break's entry.
fn the_break(song: &Song) -> BankEntry {
    song.bank.get(1).expect("the break is in the bank").clone()
}

/// Put the break's entry back, edited, as the sample page does after a cut, a paste or a turn.
fn put(song: Song, entry: BankEntry) -> Song {
    apply(
        song,
        &Action::SetTimeline {
            number: 1,
            entry: Box::new(entry),
            renumbered: None,
        },
    )
}

/// The break cut into slices starting at these frames.
fn slice_at(song: Song, starts: Vec<u64>) -> Song {
    apply(song, &Action::SetSlices { number: 1, starts })
}

/// `:slice beat 1/16` on the break, at 125 BPM: 32 slices a sixteenth each.
fn sixteenths(song: Song) -> Song {
    let starts = (0..32).map(|at| at * SIXTEENTH).collect();
    slice_at(song, starts)
}

/// Give the track's phrase `00` these rows.
fn rows(song: &mut Song, track: usize, rows: &[String]) {
    let steps: Vec<Step> = rows.iter().map(|row| row.parse().unwrap()).collect();
    song.tracks[track]
        .phrases
        .insert(0, Arc::new(Phrase::from_steps(steps)));
}

/// A row playing a slice, by its number.
fn slice_row(slice: usize) -> String {
    format!("C-3 64 sampler.slice:{slice:02X}")
}

/// The break's length now, after its edits.
fn length(entry: &BankEntry) -> u64 {
    entry.edit.timeline.length(&size).unwrap()
}

/// `:slice 4` and `m` `a` to `d`: the break cut in four, a half bar each, named in order, and the
/// track on `Play` `Thru`, a note on each half bar playing on from its quarter, so the phrase plays
/// the break through, whatever the edits do to the slices between.
fn quarters(song: Song) -> Song {
    let starts = (0..4).map(|at| at * 8 * SIXTEENTH).collect();
    let song = slice_at(song, starts);
    let mut entry = the_break(&song);
    for (number, letter) in ['a', 'b', 'c', 'd'].into_iter().enumerate() {
        assert!(entry.edit.points.set_mark(letter, number));
    }
    let mut song = put(song, entry);
    song.tracks[0].set_setting(SettingId::from_key("sampler.play").unwrap(), 3);
    let played: Vec<String> = ['a', 'b', 'c', 'd']
        .into_iter()
        .map(|letter| format!("C-3 64 SGL8 sampler.slice:'{letter}"))
        .collect();
    rows(&mut song, 0, &played);
    song
}

// The songs.

/// The break sliced a sixteenth a slice, `:slice beat 1/16`, and played from a phrase a slice a
/// row: the first bar in order, as it was played, and the second chopped, slices played again and
/// out of order.
fn break_sliced() -> Song {
    let mut song = sixteenths(break_song("break-sliced"));
    let played: Vec<String> = (0..16).chain(CHOP).map(slice_row).collect();
    rows(&mut song, 0, &played);
    song
}

/// `break-sliced`'s second bar.
const CHOP: [usize; 16] = [
    0x00, 0x01, 0x02, 0x03, 0x00, 0x01, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x0B, 0x0B, 0x0B, 0x1E, 0x1F,
];

/// The slices whose points `slices-fixed` moves onto their hits: the three played latest.
const MOVED: [usize; 3] = [0x05, 0x06, 0x15];

/// `break-sliced`'s slices, fixed: three points moved onto their hits, slice `1B` cut with `dd`
/// and pasted after the next with `p`, which swaps them, and the last slice reversed. The phrase
/// plays the slices in order, so what's heard is the sample as edited.
fn slices_fixed() -> Song {
    let song = sixteenths(break_song("slices-fixed"));
    // Points moved onto their hits.
    let mut starts: Vec<u64> = (0..32).map(|at| at * SIXTEENTH).collect();
    for slice in MOVED {
        starts[slice] = HITS[slice];
    }
    let song = slice_at(song, starts);
    // `dd` on slice `1B`, then `p`: it goes after the slice the cursor is left in, `1C` as was.
    let mut entry = the_break(&song);
    let whole = length(&entry);
    let cut = entry.edit.points.slice_frames(0x1B, whole);
    let clip = entry.edit.timeline.copy(cut.clone(), &size).unwrap();
    let over = entry.edit.points.slices[0x1B].over;
    entry.edit.timeline.cut(cut.clone(), &size).unwrap();
    entry.edit.points.cut(cut, whole);
    let shorter = length(&entry);
    let after = entry.edit.points.slice_frames(0x1B, shorter).end;
    let pasted = entry.edit.timeline.insert(after, &clip, &size).unwrap();
    entry.edit.points.open(after, pasted, &[(0, over)], shorter);
    // `~` on the last slice.
    entry.edit.points.slices[0x1F].over.reverse = Some(true);
    let mut song = put(song, entry);
    let played: Vec<String> = (0..32).map(slice_row).collect();
    rows(&mut song, 0, &played);
    song
}

/// The break in quarters, with two edits by frames rather than slices: the snare at `13` copied
/// from its hit to the next, `yw`, and pasted over the ghost note at `1D`, from its hit to the
/// next, with `p` over a selection; and the ghost at `1A` cut from its hit to the next, `dw`, and
/// pasted before the hit after it, `P`, so the snare that followed it comes a sixteenth early.
fn region_edits() -> Song {
    let song = quarters(break_song("region-edits"));
    let mut entry = the_break(&song);
    // `yw` on the snare, then `v` from the ghost note's hit to the next and `p`.
    let snare = HITS[0x13]..HITS[0x14];
    let clip = entry.edit.timeline.copy(snare, &size).unwrap();
    let ghost = HITS[0x1D]..HITS[0x1E];
    let whole = length(&entry);
    entry.edit.timeline.cut(ghost.clone(), &size).unwrap();
    entry.edit.points.cut(ghost.clone(), whole);
    let shorter = length(&entry);
    let pasted = entry
        .edit
        .timeline
        .insert(ghost.start, &clip, &size)
        .unwrap();
    entry.edit.points.open(ghost.start, pasted, &[], shorter);
    // `dw` on the ghost note at `1A`, then `w` to the next hit and `P`.
    let moved = HITS[0x1A]..HITS[0x1B];
    let whole = length(&entry);
    let clip = entry.edit.timeline.cut(moved.clone(), &size).unwrap();
    entry.edit.points.cut(moved.clone(), whole);
    let shorter = length(&entry);
    let next = HITS[0x1C] - (moved.end - moved.start);
    let pasted: Vec<Segment> = clip;
    let len = entry.edit.timeline.insert(next, &pasted, &size).unwrap();
    entry.edit.points.open(next, len, &[], shorter);
    put(song, entry)
}

/// The break in quarters, with two regions frozen: the second quarter, `!!` on slice `b`, through
/// a bitcrusher, and the third beat of the second bar, `!` over a selection, turned round into a
/// reverb, its tail ringing over the last.
fn freeze() -> Song {
    let song = quarters(break_song("freeze"));
    let mut entry = the_break(&song);
    let whole = length(&entry);
    let crushed = entry.edit.points.slice_frames(1, whole);
    entry.edit.recipe.steps.push(RecipeStep::Freeze {
        chain: vec![Insert::Distort(Distort {
            kind: DistortType::Crush,
            bits: 4,
            mix: 0xFF,
            ..Distort::DEFAULT
        })],
        range: Some(FrameRange {
            start: crushed.start,
            end: crushed.end,
        }),
        tail_ms: DEFAULT_TAIL_MS,
        reverse: Reverse::Off,
    });
    entry.edit.recipe.steps.push(RecipeStep::Freeze {
        chain: vec![Insert::Reverb(Reverb {
            decay: 0xA0,
            ..Reverb::DEFAULT
        })],
        range: Some(FrameRange {
            start: TURNED.start,
            end: TURNED.end,
        }),
        tail_ms: DEFAULT_TAIL_MS,
        reverse: Reverse::Sound,
    });
    put(song, entry)
}

/// The beat `freeze` turns round: the second bar's third, slices `18` to `1B` as `break-sliced` has
/// them, ending on its loudest hit.
const TURNED: std::ops::Range<u64> = 24 * SIXTEENTH..28 * SIXTEENTH;

/// `freeze`, set up to resample: a second track, `RS`, on bank entry `02`, the first free, where
/// a recording of track 1 goes, with `break-sliced`'s chop on its phrase for once it's sliced.
/// It's silent until something's recorded there.
fn resampled() -> Song {
    let mut song = freeze();
    song.name = "resampled".to_owned();
    let mut song = apply(song, &Action::AddTracks(1));
    song.tracks[1].name = "RS".to_owned();
    song.tracks[1].set_setting(SettingId::SAMPLE, 2);
    let played: Vec<String> = CHOP.into_iter().chain(CHOP).map(slice_row).collect();
    rows(&mut song, 1, &played);
    song
}

// The audio, where Live is installed.

/// The break's file in whichever Live in `/Applications` has it, with the content the songs
/// expect, or none.
pub fn find_break() -> Option<PathBuf> {
    let lives = std::fs::read_dir("/Applications").ok()?;
    lives
        .filter_map(Result::ok)
        .map(|app| {
            app.path()
                .join("Contents/App-Resources/Core Library")
                .join(IN_LIBRARY)
        })
        .find(|file| ContentHash::of_file(file).is_ok_and(|hash| hash == BREAK_HASH))
}

/// What a skipped check says.
pub fn skipped(what: &str) {
    eprintln!(
        "{what} skipped: Ableton Live's Core Library, with {IN_LIBRARY}, isn't in /Applications"
    );
}

/// The pool a chapter song plays from, as the program fills it: the break loaded from `file`, its
/// timeline composed and its freezes rendered.
pub fn pool_for(song: &Song, file: &Path) -> SamplePool {
    let mut pool = SamplePool::default();
    for (_, entry) in song.bank.iter() {
        for source in entry.sources() {
            assert_eq!(source.hash, BREAK_HASH, "every entry plays the break");
            pool.load(&source.path, file, RATE).unwrap();
        }
    }
    if let Some(composed) = vt_model::timeline::compose_bank(&song.bank, &pool, RATE) {
        pool = composed;
    }
    for (number, entry) in song.bank.iter() {
        let Some(key) = render_key(song, number, entry) else {
            continue;
        };
        let played = entry.played().unwrap();
        let id = pool.id_of(&played.path).unwrap();
        let rates = pool.rates(id);
        let dry = Arc::clone(pool.shared(id).unwrap());
        let context = RenderContext {
            seed: song.seed,
            millibpm: song.millibpm,
            entry: number,
        };
        let frames = render_recipe(
            &dry.frames,
            &entry.edit.recipe,
            rates,
            RATE,
            context,
            &AtomicBool::new(false),
        )
        .unwrap();
        pool.insert_render(
            key,
            Arc::new(vt_model::sample::SampleData { frames }),
            rates,
        );
    }
    pool
}

// The tests.

/// The constants the builders use are the file's: its length, its rate and the hits `w` finds.
#[test]
fn the_break_is_the_file_the_songs_were_built_from() {
    let Some(file) = find_break() else {
        skipped("Checking the break");
        return;
    };
    let decoded = vt_model::sample::decode_sample(&file).unwrap();
    let info = decoded.info();
    assert_eq!((info.rate, info.frames as u64), (BREAK_RATE, BREAK_FRAMES));
    let analysis = vt_model::analysis::Analysis::of(BREAK_HASH, &decoded);
    assert_eq!(analysis.onsets(vt_model::onsets::DEFAULT_SENS), HITS);
}

/// Each edit keeps the break two bars long, give or take the frames of a hit pasted over one of
/// another length, so the quarters stay on the half bars and the phrase stays in time.
#[test]
fn the_edits_keep_the_break_in_time() {
    for (name, song) in songs() {
        let entry = the_break(&song);
        let long = length(&entry);
        assert!(long.abs_diff(BREAK_FRAMES) < 10, "{name}: {long}");
        let points = &entry.edit.points;
        if points.marked('a').is_some() {
            for (at, letter) in ['a', 'b', 'c', 'd'].into_iter().enumerate() {
                let number = points.marked(letter).unwrap();
                let start = points.slices[number].start;
                assert_eq!(start, at as u64 * 8 * SIXTEENTH, "{name}: '{letter}");
            }
        }
    }
}

/// `slices-fixed` keeps 32 slices: the moved points start on their hits, `1B` and `1C` have
/// swapped, and the last plays backwards.
#[test]
fn slices_fixed_swaps_two_slices_and_reverses_the_last() {
    let entry = the_break(&slices_fixed());
    let points = &entry.edit.points;
    assert_eq!(points.slices.len(), 32);
    for slice in MOVED {
        assert_eq!(points.slices[slice].start, HITS[slice]);
    }
    let segments = &entry.edit.timeline.segments;
    let starts: Vec<u64> = segments.iter().map(|segment| segment.start).collect();
    assert_eq!(
        starts,
        [0, 0x1C * SIXTEENTH, 0x1B * SIXTEENTH, 0x1D * SIXTEENTH],
        "the file up to 1B, then 1C, 1B, and the rest"
    );
    assert_eq!(points.slices[0x1F].over.reverse, Some(true));
}
