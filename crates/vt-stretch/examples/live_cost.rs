//! What Signalsmith Stretch costs streaming, as a voice would run it live (#290): each preset's
//! window and hop at 48 kHz, one channel and two, at a few speeds and pitches, fed and read a
//! chunk of 32 frames at a time. A pitch is played as the `Spectral` warp plays it, stretched at
//! its own pitch by the speed over the pitch and resampled by the pitch, so the stretcher makes
//! `pitch` frames for each one heard (decision 508's shift, live); `lib` rows move it with the
//! library's own transpose instead, for comparison. Prints nanoseconds a frame heard, the share of
//! a core that is at 48 kHz, the most one 512-frame block took, with the work split over each hop
//! and not, against that block's budget, and what starting a note, the library's `outputSeek`,
//! took. Times are the thread's own, so other work on a busy machine isn't counted.
//!
//! `cargo run --release -p vt-stretch --example live_cost`

/// The time this thread has run, in seconds, so other work on a busy machine isn't counted.
fn cpu_now() -> f64 {
    #[repr(C)]
    struct Timespec {
        sec: i64,
        nsec: i64,
    }
    unsafe extern "C" {
        fn clock_gettime(clock: i32, time: *mut Timespec) -> i32;
    }
    #[cfg(target_os = "macos")]
    const THREAD_CPUTIME: i32 = 16;
    #[cfg(not(target_os = "macos"))]
    const THREAD_CPUTIME: i32 = 3;
    let mut time = Timespec { sec: 0, nsec: 0 };
    // SAFETY: a call that writes one timespec.
    unsafe { clock_gettime(THREAD_CPUTIME, &mut time) };
    time.sec as f64 + time.nsec as f64 * 1e-9
}

use vt_stretch::Live;

const RATE: f64 = 48_000.0;
const CHUNK: usize = 32;
const BLOCK: usize = 512;
const SECONDS: f64 = 6.0;

/// A held chord with a little noise, so the stretcher never takes its silent path.
fn source(frames: usize) -> [Vec<f32>; 2] {
    let mut seed = 1_u64;
    let mut noise = || {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (seed >> 40) as f32 / (1 << 24) as f32 - 0.5
    };
    let mut left = Vec::with_capacity(frames);
    let mut right = Vec::with_capacity(frames);
    for at in 0..frames {
        let t = at as f64 / RATE;
        let tone: f64 = [220.0, 277.18, 329.63, 440.0]
            .iter()
            .enumerate()
            .map(|(n, hz)| (t * hz * std::f64::consts::TAU).sin() / (n as f64 + 2.0))
            .sum();
        // A hit every quarter second, so there are transients too.
        let hit = (-((at % 12_000) as f64) / 400.0).exp();
        left.push((tone * 0.3) as f32 + noise() * 0.05 + noise() * hit as f32 * 0.6);
        right.push((tone * 0.28) as f32 + noise() * 0.05 + noise() * hit as f32 * 0.6);
    }
    [left, right]
}

struct Measured {
    ns_frame: f64,
    worst_block_us: f64,
    start_us: f64,
}

/// One stretcher run for `SECONDS` heard at `speed` and `pitch`, through the resample or the
/// library's transpose.
fn measure(
    channels: usize,
    (block, interval): (usize, usize),
    split: bool,
    speed: f64,
    pitch: f64,
    library: bool,
) -> Measured {
    let (rate, transpose, made_per_heard) = if library {
        (speed, pitch as f32, 1.0)
    } else {
        (speed / pitch, 1.0, pitch)
    };
    let heard = (SECONDS * RATE) as usize;
    let made = (heard as f64 * made_per_heard) as usize;
    let input = source((made as f64 * rate) as usize + 80_000);
    let mut live = Live::with_split(channels, block, interval, split).unwrap();
    live.set_transpose(transpose);
    let seek = live.seek_length(rate as f32);
    let ins: Vec<&[f32]> = input[..channels].iter().map(|c| &c[..seek]).collect();
    let begun = cpu_now();
    assert!(live.start(7, &ins));
    let start_us = (cpu_now() - begun) * 1e6;
    let mut fed = seek;
    let mut owed = 0.0;
    let mut out = [vec![0.0_f32; CHUNK], vec![0.0_f32; CHUNK]];
    let mut worst_block = 0.0_f64;
    let mut block_time = 0.0_f64;
    let mut block_made = 0.0;
    let started = cpu_now();
    for _ in 0..made / CHUNK {
        let t = cpu_now();
        owed += rate * CHUNK as f64;
        let take = owed.floor() as usize;
        owed -= take as f64;
        let ins: Vec<&[f32]> = input[..channels]
            .iter()
            .map(|c| &c[fed..fed + take])
            .collect();
        let (left, right) = out.split_at_mut(1);
        let mut outs: Vec<&mut [f32]> = vec![&mut left[0][..], &mut right[0][..]];
        outs.truncate(channels);
        assert!(live.process(&ins, &mut outs));
        fed += take;
        block_time += cpu_now() - t;
        block_made += CHUNK as f64;
        if block_made >= BLOCK as f64 * made_per_heard {
            worst_block = worst_block.max(block_time);
            block_time = 0.0;
            block_made = 0.0;
        }
    }
    let total = cpu_now() - started;
    Measured {
        ns_frame: total * 1e9 / heard as f64,
        worst_block_us: worst_block * 1e6,
        start_us,
    }
}

fn main() {
    let presets = [
        ("Fast", (4800, 1920)),
        ("Normal", (5760, 1440)),
        ("High", (5760, 720)),
    ];
    let fifth = 2_f64.powf(7.0 / 12.0);
    let cases = [
        ("0.5x", 0.5, 1.0, false),
        ("0.8x", 0.8, 1.0, false),
        ("1.25x", 1.25, 1.0, false),
        ("+7", 1.0, fifth, false),
        ("-5", 1.0, 2_f64.powf(-5.0 / 12.0), false),
        ("+12", 1.0, 2.0, false),
        ("+7 lib", 1.0, fifth, true),
    ];
    let budget_us = BLOCK as f64 / RATE * 1e6;
    let one_core_ns = 1e9 / RATE;
    println!(
        "Signalsmith Stretch live, {CHUNK}-frame chunks, 48 kHz; a {BLOCK}-frame block's budget \
         is {budget_us:.0} us"
    );
    println!(
        "{:<7} {:<3} {:<7} {:>9} {:>7} {:>12} {:>12} {:>9}",
        "preset", "ch", "case", "ns/frame", "% core", "worst split", "worst whole", "start"
    );
    for (name, preset) in presets {
        for channels in [1, 2] {
            for (case, speed, pitch, library) in cases {
                let best = |split| {
                    (0..3)
                        .map(|_| measure(channels, preset, split, speed, pitch, library))
                        .min_by(|a: &Measured, b| a.ns_frame.total_cmp(&b.ns_frame))
                        .unwrap()
                };
                let (split, whole) = (best(true), best(false));
                println!(
                    "{:<7} {:<3} {:<7} {:>9.0} {:>6.2}% {:>9.0} us {:>9.0} us {:>6.0} us",
                    name,
                    channels,
                    case,
                    split.ns_frame,
                    split.ns_frame / one_core_ns * 100.0,
                    split.worst_block_us,
                    whole.worst_block_us,
                    split.start_us.min(whole.start_us),
                );
            }
        }
    }
}
