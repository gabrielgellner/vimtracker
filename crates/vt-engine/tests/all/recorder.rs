//! The recorder: the master, a track or the input into a sample that grows as it's written, which
//! a pattern can play before it has stopped (#288).

use std::sync::Arc;

use vt_engine::engine::Engine;
use vt_engine::published::Published;
use vt_engine::recorder::{Ending, RecordQuantise, RecordSource, Recorded, RecorderEvent};
use vt_model::growing::Growing;
use vt_model::samples::SamplePool;
use vt_model::song::{Machine, Phrase, Song, SynthVoice};

const RATE: u32 = 48_000;
const BLOCK: usize = 256;
/// A step at 120 BPM, in frames.
const STEP: usize = 6000;

/// Two synth tracks, each playing its own notes, with the limiter off.
fn song() -> Song {
    song_of(2)
}

/// So many tracks, the first two synths playing their own notes, with the limiter off.
fn song_of(tracks: usize) -> Song {
    let mut song = Song::new(tracks);
    song.limiter = false;
    let notes = [
        [
            "C-3 7F --- --- ---",
            "--- -- --- --- ---",
            "E-3 60 --- --- ---",
        ],
        [
            "G-2 7F --- --- ---",
            "C-4 50 --- --- ---",
            "--- -- --- --- ---",
        ],
    ];
    for (track, notes) in notes.iter().enumerate() {
        song.tracks[track].machine = Machine::Plaits(SynthVoice::default());
        let steps = bar(notes);
        song.tracks[track]
            .phrases
            .insert(0, Arc::new(Phrase::from_steps(steps)));
    }
    song
}

fn engine_with(song: Song, pool: SamplePool) -> Engine {
    Engine::new(
        RATE,
        Arc::new(Published::new(Arc::new(song), Arc::new(pool))),
    )
}

/// A sample with room for so many frames, all of its chunks in place.
fn take(frames: u64) -> Arc<Growing> {
    let growing = Growing::new(frames);
    growing.make_room(frames);
    Arc::new(growing)
}

/// A bar of steps, these first and rests after.
fn bar(steps: &[&str]) -> Vec<vt_model::step::Step> {
    let mut steps: Vec<vt_model::step::Step> =
        steps.iter().map(|text| text.parse().unwrap()).collect();
    steps.resize(16, vt_model::step::Step::default());
    steps
}

/// So many blocks, in frames.
fn blocks(count: usize) -> usize {
    count * BLOCK
}

/// Run so many frames a block at a time, keeping every frame played and the recorder's end.
fn run(engine: &mut Engine, frames: usize, out: &mut Vec<f32>, ended: &mut Option<Recorded>) {
    assert_eq!(frames % BLOCK, 0, "whole blocks");
    let mut block = vec![0.0; BLOCK * 2];
    for _ in 0..frames / BLOCK {
        engine.process(&mut block);
        out.extend_from_slice(&block);
        while let Some(event) = engine.take_recorder_event() {
            if let RecorderEvent::Ended(recorded) = event {
                *ended = Some(recorded);
            }
        }
    }
}

/// Record a source of the song from the top, on the bar, for so many frames, and stop there.
fn record(source: RecordSource, frames: usize) -> (Recorded, Vec<f32>) {
    let mut engine = engine_with(song(), SamplePool::default());
    engine.record(take(RATE as u64 * 4), source, RecordQuantise::Bar, 0);
    engine.play_from(0);
    let (mut out, mut ended) = (Vec::new(), None);
    run(&mut engine, frames, &mut out, &mut ended);
    engine.stop_recording(RecordQuantise::Now, 0);
    run(&mut engine, blocks(200), &mut out, &mut ended);
    (ended.expect("it ended"), out)
}

/// The frames of a recording from its start to its end, interleaved.
fn proper(recorded: &Recorded) -> Vec<f32> {
    let frames = recorded.take.to_frames();
    frames[recorded.before as usize..recorded.end as usize]
        .iter()
        .flatten()
        .copied()
        .collect()
}

#[test]
fn a_recording_of_a_track_matches_an_offline_render_of_it_frame_for_frame() {
    let length = blocks(70);
    let (recorded, _) = record(RecordSource::Track(1), length);
    assert_eq!(recorded.ending, Ending::Stopped);
    // Recorded on the bar from the top, with nothing to compensate for, it starts on the song's
    // first frame.
    let mut alone = engine_with(song(), SamplePool::default());
    alone.set_solo(1, true);
    alone.play_from(0);
    let mut offline = vec![0.0; length * 2];
    alone.process(&mut offline);
    let recording = proper(&recorded);
    assert_eq!(recording.len(), offline.len());
    assert!(offline.iter().any(|sample| sample.abs() > 0.05), "it plays");
    assert_eq!(recording, offline);
}

#[test]
fn a_recording_of_the_master_is_what_played() {
    let length = blocks(47);
    let (recorded, out) = record(RecordSource::Master, length);
    assert_eq!(proper(&recorded), out[..length * 2]);
    // The margin before the song's start is silence, and the one past the end what came next.
    let frames = recorded.take.to_frames();
    assert!(frames[..recorded.before as usize] == vec![[0.0; 2]; recorded.before as usize]);
    let after: Vec<f32> = frames[recorded.end as usize..]
        .iter()
        .flatten()
        .copied()
        .collect();
    let margin = recorded.before as usize;
    assert_eq!(after.len(), margin * 2);
    assert_eq!(after, out[length * 2..(length + margin) * 2]);
}

#[test]
fn the_input_recorded_with_its_latency_lines_up_with_what_played() {
    // The input hears the master again, as a cable from the outputs to the inputs would, this many
    // frames late: the time out through the speakers and back in.
    let latency = 300;
    let length = blocks(47);
    let (master, _) = record(RecordSource::Master, length);
    let mut engine = engine_with(song(), SamplePool::default());
    engine.record(
        take(RATE as u64 * 4),
        RecordSource::Input,
        RecordQuantise::Bar,
        latency as u64,
    );
    engine.play_from(0);
    let mut played: Vec<[f32; 2]> = Vec::new();
    let mut ended = None;
    let mut block = vec![0.0; BLOCK * 2];
    let mut stopped = false;
    while ended.is_none() {
        if !stopped && played.len() >= length {
            engine.stop_recording(RecordQuantise::Now, latency as u64);
            stopped = true;
        }
        let now = played.len();
        let room = engine.input_room(BLOCK);
        for (at, frame) in room.iter_mut().enumerate() {
            *frame = (now + at)
                .checked_sub(latency)
                .map_or([0.0; 2], |heard| played[heard]);
        }
        engine.process(&mut block);
        played.extend(block.as_chunks::<2>().0);
        while let Some(event) = engine.take_recorder_event() {
            if let RecorderEvent::Ended(recorded) = event {
                ended = Some(recorded);
            }
        }
    }
    let input = ended.unwrap();
    assert_eq!((input.before, input.end), (master.before, master.end));
    assert_eq!(input.take.to_frames(), master.take.to_frames());
}

#[test]
fn the_margin_before_a_start_holds_the_frames_before_it() {
    let mut engine = engine_with(song(), SamplePool::default());
    engine.play_from(0);
    let (mut out, mut ended) = (Vec::new(), None);
    run(&mut engine, blocks(70), &mut out, &mut ended);
    let start = out.len() / 2;
    engine.record(
        take(RATE as u64),
        RecordSource::Master,
        RecordQuantise::Now,
        0,
    );
    run(&mut engine, blocks(23), &mut out, &mut ended);
    engine.stop_recording(RecordQuantise::Now, 0);
    run(&mut engine, blocks(200), &mut out, &mut ended);
    let recorded = ended.unwrap();
    let margin = engine.recording_margin() as usize;
    assert_eq!(recorded.before as usize, margin);
    let frames: Vec<f32> = recorded
        .take
        .to_frames()
        .iter()
        .flatten()
        .copied()
        .collect();
    assert_eq!(frames[..margin * 2], out[(start - margin) * 2..start * 2]);
    assert!(
        frames[..margin * 2]
            .iter()
            .any(|sample| sample.abs() > 0.01)
    );
    assert_eq!(
        frames[margin * 2..margin * 2 + 20],
        out[start * 2..start * 2 + 20]
    );
}

#[test]
fn a_start_and_stop_on_the_beat_land_on_its_frames_and_count_its_steps() {
    let mut engine = engine_with(song(), SamplePool::default());
    engine.play_from(0);
    let (mut out, mut ended) = (Vec::new(), None);
    // Part way into the first beat, the next is step 4.
    run(&mut engine, blocks(23), &mut out, &mut ended);
    engine.record(
        take(RATE as u64 * 4),
        RecordSource::Master,
        RecordQuantise::Beat,
        0,
    );
    // Part way into step 5, the next beat is step 8.
    run(&mut engine, blocks(117), &mut out, &mut ended);
    engine.stop_recording(RecordQuantise::Beat, 0);
    run(&mut engine, blocks(140), &mut out, &mut ended);
    let recorded = ended.unwrap();
    assert_eq!(recorded.steps, Some(4), "from step 4 to step 8");
    assert_eq!(recorded.end - recorded.before, (STEP * 4) as u64);
    assert_eq!(proper(&recorded), out[STEP * 4 * 2..STEP * 8 * 2]);
}

#[test]
fn armed_while_stopped_it_starts_with_the_song() {
    let mut engine = engine_with(song(), SamplePool::default());
    engine.record(
        take(RATE as u64 * 4),
        RecordSource::Master,
        RecordQuantise::Bar,
        0,
    );
    let (mut out, mut ended) = (Vec::new(), None);
    run(&mut engine, blocks(23), &mut out, &mut ended);
    assert!(engine.is_recording(), "armed");
    out.clear();
    engine.play_from(0);
    run(&mut engine, blocks(46), &mut out, &mut ended);
    engine.stop_recording(RecordQuantise::Now, 0);
    run(&mut engine, blocks(200), &mut out, &mut ended);
    let recorded = ended.unwrap();
    assert_eq!(proper(&recorded), out[..blocks(46) * 2]);
}

#[test]
fn a_sample_played_while_it_records_reads_only_frames_already_written() {
    // Track 3 plays the recording an octave up from step 1, twice as fast as it's written, so it
    // catches up with the frames being written: it plays up to them, and stops there.
    let mut song = song_of(3);
    song.sample_on(2, "recording").unwrap();
    let steps = bar(&["--- -- --- --- ---", "C-4 7F --- --- ---"]);
    song.tracks[2]
        .phrases
        .insert(0, Arc::new(Phrase::from_steps(steps)));
    let recording = take(RATE as u64 * 4);
    let mut pool = SamplePool::default();
    pool.insert_growing("recording", Arc::clone(&recording));
    let mut engine = engine_with(song, pool);
    engine.record(
        Arc::clone(&recording),
        RecordSource::Track(0),
        RecordQuantise::Bar,
        0,
    );
    engine.play_from(0);
    let mut block = vec![0.0; BLOCK * 2];
    let mut played = 0;
    let mut stopped_playing = false;
    for _ in 0..(STEP * 6) / BLOCK {
        engine.process(&mut block);
        let written = recording.written();
        let heads: Vec<u64> = engine
            .playheads(2)
            .iter()
            .flatten()
            .map(|h| h.frame)
            .collect();
        for head in &heads {
            assert!(*head < written, "{head} read with {written} written");
        }
        if !heads.is_empty() {
            played += 1;
        } else if played > 0 {
            stopped_playing = true;
        }
    }
    assert!(played > 10, "it played the recording while it was written");
    assert!(
        stopped_playing,
        "and stopped as it reached the frames not yet written"
    );
    assert!(engine.is_recording());
}

/// The input as the fake source gives it: a frame for each frame from the run's first.
type Source = fn(usize) -> [f32; 2];

/// Run so many frames a block at a time with an input that gives a frame for each, keeping
/// every frame played, every input frame given, and the recorder's events.
fn run_with_input(
    engine: &mut Engine,
    frames: usize,
    input: Source,
    played: &mut Vec<[f32; 2]>,
    events: &mut Vec<RecorderEvent>,
) {
    assert_eq!(frames % BLOCK, 0, "whole blocks");
    let mut block = vec![0.0; BLOCK * 2];
    for _ in 0..frames / BLOCK {
        let now = played.len();
        let room = engine.input_room(BLOCK);
        for (at, frame) in room.iter_mut().enumerate() {
            *frame = input(now + at);
        }
        engine.process(&mut block);
        played.extend(block.as_chunks::<2>().0);
        while let Some(event) = engine.take_recorder_event() {
            events.push(event);
        }
    }
}

/// The recordings that ended among some events, in order.
fn endings(events: Vec<RecorderEvent>) -> Vec<Recorded> {
    events
        .into_iter()
        .filter_map(|event| match event {
            RecorderEvent::Ended(recorded) => Some(recorded),
            RecorderEvent::Started { .. } => None,
        })
        .collect()
}

/// The largest jump from one frame to the next, either side.
fn largest_jump(frames: &[[f32; 2]]) -> f32 {
    frames
        .windows(2)
        .map(|pair| {
            (pair[1][0] - pair[0][0])
                .abs()
                .max((pair[1][1] - pair[0][1]).abs())
        })
        .fold(0.0, f32::max)
}

#[test]
fn a_monitored_input_is_heard_through_the_output() {
    fn input(at: usize) -> [f32; 2] {
        let phase = at as f32 * 440.0 / RATE as f32 * std::f32::consts::TAU;
        [phase.sin() * 0.5, phase.cos() * 0.25]
    }
    // Nothing plays, so all that's heard is the input.
    let mut song = Song::new(1);
    song.limiter = false;
    let mut engine = engine_with(song, SamplePool::default());
    let (mut played, mut events) = (Vec::new(), Vec::new());
    run_with_input(&mut engine, blocks(20), input, &mut played, &mut events);
    assert!(
        played
            .iter()
            .all(|frame| frame.iter().all(|sample| sample.abs() < f32::MIN_POSITIVE)),
        "unmonitored, it's not heard"
    );
    engine.set_monitor(true);
    let from = played.len();
    run_with_input(&mut engine, blocks(20), input, &mut played, &mut events);
    let heard = &played[from..];
    let given: Vec<[f32; 2]> = (from..played.len()).map(input).collect();
    let most = heard
        .iter()
        .zip(&given)
        .map(|(heard, given)| (heard[0] - given[0]).abs().max((heard[1] - given[1]).abs()))
        .fold(0.0, f32::max);
    assert!(
        most < 1e-6,
        "the input comes out as it went in, {most} apart"
    );
    // Turned off again, it's silent.
    engine.set_monitor(false);
    let from = played.len();
    run_with_input(&mut engine, blocks(4), input, &mut played, &mut events);
    assert!(
        played[from..]
            .iter()
            .all(|frame| frame.iter().all(|sample| sample.abs() < f32::MIN_POSITIVE))
    );
}

#[test]
fn a_monitored_input_is_in_a_recording_of_the_master() {
    fn input(at: usize) -> [f32; 2] {
        [(at as f32 * 0.01).sin() * 0.3; 2]
    }
    let mut engine = engine_with(song(), SamplePool::default());
    engine.set_monitor(true);
    engine.record(
        take(RATE as u64 * 4),
        RecordSource::Master,
        RecordQuantise::Bar,
        0,
    );
    engine.play_from(0);
    let (mut played, mut events) = (Vec::new(), Vec::new());
    run_with_input(&mut engine, blocks(40), input, &mut played, &mut events);
    engine.stop_recording(RecordQuantise::Now, 0);
    run_with_input(&mut engine, blocks(100), input, &mut played, &mut events);
    let recorded = endings(events).pop().expect("it ended");
    let frames = recorded.take.to_frames();
    assert_eq!(
        frames[recorded.before as usize..recorded.end as usize],
        played[..blocks(40)]
    );
}

#[test]
fn armed_on_a_threshold_it_starts_on_the_first_frame_past_it_with_the_margin_before() {
    // Hiss under -30 dBFS, then a hit over it at frame 30,001.
    const HIT: usize = 30_001;
    fn input(at: usize) -> [f32; 2] {
        let hiss = (at as f32 * 1.7).sin() * 0.02;
        if at < HIT {
            [hiss, -hiss]
        } else {
            [0.6 * (1.0 - (at - HIT) as f32 / 40_000.0).max(0.0); 2]
        }
    }
    let mut engine = engine_with(Song::new(1), SamplePool::default());
    engine.record(
        take(RATE as u64 * 4),
        RecordSource::Input,
        RecordQuantise::Threshold(-30),
        0,
    );
    let (mut played, mut events) = (Vec::new(), Vec::new());
    run_with_input(&mut engine, blocks(150), input, &mut played, &mut events);
    let started = events
        .iter()
        .any(|event| matches!(event, RecorderEvent::Started { trig: None, .. }));
    assert!(started, "it started on its own");
    engine.stop_recording(RecordQuantise::Now, 0);
    run_with_input(&mut engine, blocks(100), input, &mut played, &mut events);
    let recorded = endings(events).pop().expect("it ended");
    let margin = engine.recording_margin() as usize;
    assert_eq!(recorded.before as usize, margin);
    let frames = recorded.take.to_frames();
    // Its first frame is the hit, and the margin before it the hiss that came just before.
    assert_eq!(frames[margin], input(HIT));
    let before: Vec<[f32; 2]> = (HIT - margin..HIT).map(input).collect();
    assert_eq!(frames[..margin], before[..]);
    assert_eq!(recorded.end as usize, margin + blocks(150) - HIT);
    assert_eq!(recorded.steps, None);
}

#[test]
fn a_step_s_rec_records_the_same_place_every_loop() {
    // A bar of two synths, and a sampler on track 3 with `REC 04` on its fifth row, recording
    // the master from step 4 to step 8 of each bar into its own entry.
    let mut song = song_of(3);
    let number = song.sample_on(2, "taken").unwrap();
    let steps = bar(&["--- --", "--- --", "--- --", "--- --", "--- -- rec:04"]);
    song.tracks[2]
        .phrases
        .insert(0, Arc::new(Phrase::from_steps(steps)));
    let mut engine = engine_with(song, SamplePool::default());
    let prime = |engine: &mut Engine| {
        engine.record(
            take(RATE as u64 * 4),
            RecordSource::Master,
            RecordQuantise::Trig,
            0,
        );
    };
    prime(&mut engine);
    engine.play_from(0);
    let mut played = Vec::new();
    let mut takes = Vec::new();
    let mut block = vec![0.0; BLOCK * 2];
    let bar_frames = STEP * 16;
    while played.len() < bar_frames * 3 {
        engine.process(&mut block);
        played.extend_from_slice(block.as_chunks::<2>().0);
        while let Some(event) = engine.take_recorder_event() {
            match event {
                RecorderEvent::Started { trig, .. } => {
                    assert_eq!(
                        trig,
                        Some(vt_engine::recorder::Trigged { track: 2, number })
                    );
                }
                // The app primes the recorder again once a take is back, as it does here.
                RecorderEvent::Ended(recorded) => {
                    takes.push(recorded);
                    prime(&mut engine);
                }
            }
        }
    }
    assert_eq!(takes.len(), 3, "one take each bar");
    for (bar, recorded) in takes.iter().enumerate() {
        assert_eq!(recorded.ending, Ending::Stopped);
        assert_eq!(recorded.steps, Some(4));
        assert_eq!(recorded.end - recorded.before, (STEP * 4) as u64);
        let from = bar * bar_frames + STEP * 4;
        let frames = recorded.take.to_frames();
        assert_eq!(
            frames[recorded.before as usize..recorded.end as usize],
            played[from..from + STEP * 4],
            "bar {bar}"
        );
    }
    // Primed again, it waits for the next bar's.
    assert!(engine.is_recording());
}

#[test]
fn a_rec_waits_while_something_else_records() {
    let mut song = song_of(3);
    song.sample_on(2, "taken").unwrap();
    let steps = bar(&["--- -- rec:02"]);
    song.tracks[2]
        .phrases
        .insert(0, Arc::new(Phrase::from_steps(steps)));
    let mut engine = engine_with(song, SamplePool::default());
    engine.record(
        take(RATE as u64 * 4),
        RecordSource::Master,
        RecordQuantise::Now,
        0,
    );
    engine.play_from(0);
    let (mut out, mut ended) = (Vec::new(), None);
    run(&mut engine, blocks(141), &mut out, &mut ended);
    assert!(
        ended.is_none(),
        "a recording by hand goes on past the `REC`"
    );
    assert!(engine.is_recording());
}

#[test]
fn a_voice_that_catches_up_with_the_writer_fades_out() {
    // The input is a steady tone, recorded from the song's start; track 1 plays it an octave
    // up from step 1, twice as fast as it's written, so it catches up with the frames not yet
    // written. It fades out there, as a voice does at a sample's end, rather than stopping dead.
    fn input(at: usize) -> [f32; 2] {
        let phase = at as f32 * 100.5 / RATE as f32 * std::f32::consts::TAU;
        [phase.sin() * 0.5; 2]
    }
    let mut song = Song::new(1);
    song.limiter = false;
    song.sample_on(0, "recording").unwrap();
    let steps = bar(&["--- --", "C-4 7F"]);
    song.tracks[0]
        .phrases
        .insert(0, Arc::new(Phrase::from_steps(steps)));
    let recording = take(RATE as u64 * 4);
    let mut pool = SamplePool::default();
    pool.insert_growing("recording", Arc::clone(&recording));
    let mut engine = engine_with(song, pool);
    engine.record(
        Arc::clone(&recording),
        RecordSource::Input,
        RecordQuantise::Bar,
        0,
    );
    engine.play_from(0);
    let (mut played, mut events) = (Vec::new(), Vec::new());
    run_with_input(&mut engine, blocks(188), input, &mut played, &mut events);
    let loudest = played
        .iter()
        .map(|frame| frame[0].abs())
        .fold(0.0, f32::max);
    assert!(loudest > 0.1, "it played the recording, at {loudest}");
    // The voice stopped part way, while the recording went on.
    let last = played
        .iter()
        .rposition(|frame| frame[0].abs() > 1e-4)
        .unwrap();
    assert!(last < STEP * 7, "it stopped at the writer, at {last}");
    // A tone at this level moves at most this much a frame, an octave up.
    let tone = 0.5 * std::f32::consts::TAU * 201.0 / RATE as f32;
    // Stopping dead, it jumped by 0.9997 of the level; faded, by 0.0263, the tone's own 0.0263.
    let jump = largest_jump(&played) / loudest;
    assert!(
        jump < 0.06,
        "the largest jump is {jump} of the level, where the tone's own is {}",
        tone / 0.5
    );
}
