use super::*;
use crate::bank::{BankEntry, Points, SliceParams};

const RATE: u32 = 48_000;

fn source(path: &str) -> Source {
    Source {
        path: path.to_owned(),
        hash: ContentHash::of(path.as_bytes()),
    }
}

fn piece(path: &str, start: u64, len: u64) -> Segment {
    Segment {
        start,
        len: Some(len),
        ..Segment::whole(source(path))
    }
}

/// Every file in these tests is 1000 frames at the program's rate.
fn size(_: &Source) -> Option<FileSize> {
    Some(FileSize {
        rate: RATE,
        frames: 1000,
    })
}

/// A file whose frame `n` is `n` in the left channel and `-n` in the right, so where each frame
/// came from shows.
fn ramp(frames: usize) -> Arc<SampleData> {
    Arc::new(SampleData {
        frames: (0..frames).map(|n| [n as f32, -(n as f32)]).collect(),
    })
}

fn sine(frames: usize, hz: f32, phase: f32) -> Arc<SampleData> {
    Arc::new(SampleData {
        frames: (0..frames)
            .map(|n| {
                let value =
                    0.8 * (std::f32::consts::TAU * hz * n as f32 / RATE as f32 + phase).sin();
                [value, value]
            })
            .collect(),
    })
}

/// The largest step from one frame to the next, in the left channel, over a stretch.
fn largest_step(frames: &[[f32; 2]], within: Range<usize>) -> f32 {
    frames[within.start..within.end]
        .windows(2)
        .map(|pair| (pair[1][0] - pair[0][0]).abs())
        .fold(0.0, f32::max)
}

#[test]
fn a_whole_file_is_plain_and_plays_as_the_file() {
    let timeline = Timeline::of(source("a.wav"));
    assert!(timeline.is_plain());
    assert_eq!(timeline.played(), Some(source("a.wav")));
    let cut = Timeline {
        segments: vec![piece("a.wav", 0, 500)],
    };
    assert!(!cut.is_plain());
    let played = cut.played().unwrap();
    assert!(played.path.starts_with(COMPOSED_PREFIX));
    assert_eq!(played.hash, cut.hash());
    assert_ne!(cut.hash(), Timeline::of(source("a.wav")).hash());
}

#[test]
fn a_whole_segment_is_saved_as_its_file_alone() {
    let entry = BankEntry::of_file("a.wav", ContentHash::UNKNOWN);
    let text = ron::to_string(&entry.edit.timeline).unwrap();
    assert_eq!(text, r#"(segments:[(source:(path:"a.wav"))])"#);
    let edited = Timeline {
        segments: vec![Segment {
            reverse: true,
            gain_db: -3.0,
            ..entry.edit.timeline.segments[0].clone()
        }],
    };
    let edited = Timeline {
        segments: vec![Segment {
            start: 10,
            len: Some(20),
            ..edited.segments[0].clone()
        }],
    };
    let text = ron::to_string(&edited).unwrap();
    assert_eq!(
        text,
        r#"(segments:[(source:(path:"a.wav"),start:10,len:Some(20),reverse:true,gain_db:-3.0)])"#
    );
    assert_eq!(ron::from_str::<Timeline>(&text).unwrap(), edited);
}

#[test]
fn several_segments_compose_to_their_frames_in_order_with_a_crossfade_at_each_join() {
    let timeline = Timeline {
        segments: vec![
            piece("a.wav", 100, 200),
            Segment {
                reverse: true,
                ..piece("a.wav", 500, 100)
            },
            Segment {
                gain_db: -6.0,
                ..piece("a.wav", 800, 100)
            },
        ],
    };
    let data = ramp(1000);
    let composed = compose(&timeline, |_| Some((Arc::clone(&data), Rates::SAME))).unwrap();
    assert_eq!(composed.frames.len(), 400);
    let half = JOIN_FRAMES / 2;
    // Away from the joins, each segment's frames as they are, back to front or quieter.
    assert_eq!(composed.frames[0], [100.0, -100.0]);
    assert_eq!(
        composed.frames[200 - half - 1],
        [(299 - half) as f32, -((299 - half) as f32)]
    );
    assert_eq!(
        composed.frames[200 + half],
        [(599 - half) as f32, -((599 - half) as f32)]
    );
    let gain = 10_f32.powf(-6.0 / 20.0);
    assert!((composed.frames[399][0] - 899.0 * gain).abs() < 1e-3);
    // Inside a join, part of each side: between where the first would have gone on and where
    // the second would have come from.
    let middle = composed.frames[200][0];
    assert!(middle > 300.0 && middle < 600.0, "{middle}");
}

#[test]
fn a_crossfaded_join_has_no_click_where_a_hard_cut_has_one() {
    // The first plays a 220 Hz sine up to a peak, and the second starts a 330 Hz one at its
    // trough: a cut straight from one to the other jumps by nearly twice the level.
    let first = sine(48_000, 220.0, 0.0);
    let second = sine(48_000, 330.0, 0.0);
    let peak = (RATE as f32 / 220.0 / 4.0).round() as u64;
    let trough = (RATE as f32 / 330.0 * 0.75).round() as u64;
    let timeline = Timeline {
        segments: vec![
            piece("first", 0, 10 * 218 + peak),
            piece("second", trough, 4000),
        ],
    };
    let sound = |source: &Source| {
        let data = if source.path == "first" {
            &first
        } else {
            &second
        };
        Some((Arc::clone(data), Rates::SAME))
    };
    let composed = compose(&timeline, sound).unwrap();
    let join = (10 * 218 + peak) as usize;
    let around = join - 2 * JOIN_FRAMES..join + 2 * JOIN_FRAMES;
    let hard: Vec<[f32; 2]> = first.frames[..join]
        .iter()
        .chain(&second.frames[trough as usize..trough as usize + 4000])
        .copied()
        .collect();
    let hard_step = largest_step(&hard, around.clone());
    let faded_step = largest_step(&composed.frames, around);
    // The steepest a 330 Hz sine at 0.8 goes from one frame to the next.
    let sine_step = 0.8 * std::f32::consts::TAU * 330.0 / RATE as f32;
    eprintln!(
        "hard cut: {hard_step:.4}, crossfaded over {JOIN_FRAMES} frames: {faded_step:.4}, the \
         sine's own: {sine_step:.4}"
    );
    assert!(hard_step > 1.5, "{hard_step}");
    assert!(
        faded_step < 3.0 * sine_step,
        "{faded_step} against {sine_step}"
    );
    assert!(faded_step * 20.0 < hard_step);
}

#[test]
fn a_join_in_the_middle_of_a_sound_is_the_sound() {
    // Two pieces of the same file, one carrying on from the other: the crossfade reads on past
    // each side, so the join is the file itself.
    let data = sine(2000, 440.0, 0.3);
    let timeline = Timeline {
        segments: vec![
            piece("a", 0, 700),
            Segment {
                gain_db: 0.0,
                ..piece("a", 700, 600)
            },
        ],
    };
    let composed = compose(&timeline, |_| Some((Arc::clone(&data), Rates::SAME))).unwrap();
    for (at, frame) in composed.frames.iter().enumerate() {
        assert!((frame[0] - data.frames[at][0]).abs() < 1e-5, "frame {at}");
    }
}

#[test]
fn a_composition_needs_every_file_whole() {
    let timeline = Timeline {
        segments: vec![piece("a", 0, 10), piece("missing", 0, 10)],
    };
    let data = ramp(100);
    let found = |source: &Source| (source.path == "a").then(|| (Arc::clone(&data), Rates::SAME));
    assert!(compose(&timeline, found).is_none());
}

#[test]
fn cutting_and_pasting_back_gives_the_whole_file_again() {
    let mut timeline = Timeline::of(source("a.wav"));
    assert_eq!(timeline.length(&size), Some(1000));
    let cut = timeline.cut(200..300, &size).unwrap();
    assert_eq!(cut, vec![piece("a.wav", 200, 100)]);
    assert_eq!(
        timeline.segments,
        vec![piece("a.wav", 0, 200), piece("a.wav", 300, 700)]
    );
    assert_eq!(timeline.length(&size), Some(900));
    assert_eq!(timeline.insert(200, &cut, &size), Some(100));
    assert!(timeline.is_plain(), "{timeline:?}");
}

#[test]
fn copying_takes_the_pieces_cut_at_its_ends() {
    let timeline = Timeline {
        segments: vec![
            piece("a", 0, 100),
            Segment {
                reverse: true,
                ..piece("b", 0, 100)
            },
        ],
    };
    // From 50 frames into a to 50 into b, played back to front: its last 50 frames.
    assert_eq!(
        timeline.copy(50..150, &size).unwrap(),
        vec![
            piece("a", 50, 50),
            Segment {
                reverse: true,
                ..piece("b", 50, 50)
            }
        ]
    );
}

#[test]
fn reversing_a_stretch_turns_its_pieces_round_and_twice_gives_it_back() {
    let mut timeline = Timeline {
        segments: vec![piece("a", 0, 100), piece("b", 0, 100)],
    };
    let was = timeline.clone();
    timeline.reverse(50..150, &size).unwrap();
    assert_eq!(
        timeline.segments,
        vec![
            piece("a", 0, 50),
            Segment {
                reverse: true,
                ..piece("b", 0, 50)
            },
            Segment {
                reverse: true,
                ..piece("a", 50, 50)
            },
            piece("b", 50, 50),
        ]
    );
    timeline.reverse(50..150, &size).unwrap();
    assert_eq!(timeline, was);
}

#[test]
fn pasting_from_another_file_stitches_them() {
    let mut timeline = Timeline::of(source("a.wav"));
    timeline
        .insert(1000, &[piece("b.wav", 0, 250)], &size)
        .unwrap();
    assert_eq!(timeline.length(&size), Some(1250));
    let mut sources: Vec<&str> = timeline
        .segments
        .iter()
        .map(|segment| segment.source.path.as_str())
        .collect();
    sources.dedup();
    assert_eq!(sources, ["a.wav", "b.wav"]);
}

#[test]
fn a_file_at_another_rate_is_counted_at_the_first_files() {
    let sizes = |source: &Source| {
        Some(if source.path == "slow" {
            FileSize {
                rate: 24_000,
                frames: 500,
            }
        } else {
            FileSize {
                rate: RATE,
                frames: 1000,
            }
        })
    };
    let mut timeline = Timeline::of(source("fast"));
    assert_eq!(
        timeline.insert(0, &[Segment::whole(source("slow"))], &sizes),
        Some(1000)
    );
    // Now it starts with the slow file, it's counted at that file's rate.
    assert_eq!(timeline.rate(&sizes), Some(24_000));
    assert_eq!(timeline.length(&sizes), Some(1000));
    let copied = timeline.copy(250..750, &sizes).unwrap();
    assert_eq!(copied, vec![piece("slow", 250, 250), piece("fast", 0, 500)]);
}

/// Points over a timeline 1000 frames long: slices at 0, 200, 400 and 600, `a` naming the one at
/// 200 and `b` the one at 400, and a loop from 650 to 700.
fn sliced() -> Points {
    let mut points = Points::default();
    points.reslice(&[0, 200, 400, 600]);
    assert!(points.set_mark('a', 1));
    assert!(points.set_mark('b', 2));
    points.loop_ = Some(crate::bank::Loop {
        start: 650,
        end: 700,
        crossfade: 0,
    });
    points.end = Some(900);
    points
}

fn starts(points: &Points) -> Vec<u64> {
    points.slices.iter().map(|slice| slice.start).collect()
}

#[test]
fn a_cut_moves_later_points_back_and_takes_slices_wholly_inside_with_their_marks() {
    let mut points = sliced();
    // From 150 to 450: slice 01 is wholly inside, and 02 starts inside and carries on.
    let renumbered = points.cut(150..450, 1000);
    assert_eq!(starts(&points), [0, 150, 300]);
    assert_eq!(points.marked('a'), None, "its slice went");
    assert_eq!(
        points.marked('b'),
        Some(1),
        "its slice starts where the cut was"
    );
    assert_eq!(points.end, Some(600));
    assert_eq!(
        points.loop_.map(|looped| (looped.start, looped.end)),
        Some((350, 400))
    );
    // 01 went, so a step playing it plays what's at the cut now, 01.
    assert_eq!(renumbered, Some(vec![0, 1, 1, 2]));
}

#[test]
fn a_cut_wholly_around_the_loop_takes_it_away() {
    let mut points = sliced();
    points.cut(640..710, 1000);
    assert_eq!(points.loop_, None);
    assert_eq!(starts(&points), [0, 200, 400, 600]);
}

#[test]
fn a_paste_moves_later_points_on_and_puts_a_slice_at_each_join() {
    let mut points = sliced();
    let gain = SliceParams {
        gain_db: Some(-3.0),
        ..SliceParams::default()
    };
    // 100 frames, which held a slice of its own 40 frames in, pasted 50 frames into slice 01.
    let renumbered = points.open(250, 100, &[(40, gain)], 1000);
    assert_eq!(starts(&points), [0, 200, 250, 290, 350, 500, 700]);
    assert_eq!(points.slices[3].over, gain);
    assert_eq!(points.marked('a'), Some(1), "marks stay on their slices");
    assert_eq!(points.marked('b'), Some(5));
    assert_eq!(points.end, Some(1000));
    assert_eq!(
        points.loop_.map(|looped| (looped.start, looped.end)),
        Some((750, 800))
    );
    assert_eq!(renumbered, Some(vec![0, 1, 5, 6]));
}

#[test]
fn a_paste_at_a_slices_start_goes_before_it_and_into_an_unsliced_entry_slices_it() {
    let mut points = sliced();
    points.open(400, 50, &[], 1000);
    assert_eq!(starts(&points), [0, 200, 400, 450, 650]);
    assert_eq!(
        points.marked('b'),
        Some(3),
        "the slice moves on, with its mark"
    );
    let mut whole = Points::default();
    assert_eq!(
        whole.open(300, 100, &[], 1000),
        None,
        "no numbering to follow"
    );
    assert_eq!(starts(&whole), [0, 300, 400]);
    let mut at_start = Points::default();
    at_start.open(0, 100, &[], 1000);
    assert_eq!(starts(&at_start), [0, 100]);
    assert_eq!(
        at_start.start, 0,
        "the start stays, so what's pasted at it plays"
    );
}

#[test]
fn a_replace_is_a_cut_then_a_paste() {
    let mut points = sliced();
    // Slice 01 replaced by 50 frames.
    points.cut(200..400, 1000);
    points.open(200, 50, &[], 800);
    assert_eq!(starts(&points), [0, 200, 250, 450]);
    assert_eq!(points.marked('a'), None);
    assert_eq!(points.marked('b'), Some(2));
    assert_eq!(points.end, Some(750));
}

#[test]
fn reversing_a_stretch_mirrors_the_slices_inside_with_their_marks() {
    let mut points = sliced();
    // Slices 01 and 02, from 200 to 600, turned round: 02 now starts at 200 and 01 at 400.
    let renumbered = points.reverse(200..600, 1000);
    assert_eq!(starts(&points), [0, 200, 400, 600]);
    assert_eq!(points.marked('a'), Some(2));
    assert_eq!(points.marked('b'), Some(1));
    assert_eq!(renumbered, Some(vec![0, 2, 1, 3]));
    // A stretch inside one slice gains a slice point at each end, where it joins.
    let mut points = sliced();
    points.reverse(250..300, 1000);
    assert_eq!(starts(&points), [0, 200, 250, 300, 400, 600]);
}
