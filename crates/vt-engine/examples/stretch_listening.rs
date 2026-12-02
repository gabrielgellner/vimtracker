//! A listening set for the recipes' stretch and shift (#284): each file given, as it is, then
//! stretched to 0.5x, 0.8x, 1.25x and 2x speed and shifted -12, -5, +7 and +12 semitones with and
//! without its formants kept, at each quality, rendered through `render_recipe` as the program
//! renders them, at the file's own rate, as 32-bit float WAVs in a folder of its own per file.
//!
//! `cargo run --release -p vt-engine --example stretch_listening -- <folder> <name>=<file> ...`,
//! where a file can be `live:Samples/...` in Ableton Live's Core Library.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use vt_engine::recipes::render_recipe;
use vt_model::recipe::{Fit, Quality, Recipe, RenderContext, Step, StretchTo};
use vt_model::sample::decode_sample;
use vt_model::samples::Rates;

/// The speeds, in thousandths, and the shifts, in semitones.
const SPEEDS: [u16; 4] = [500, 800, 1250, 2000];
const SHIFTS: [i8; 4] = [-12, -5, 7, 12];

fn main() {
    let mut args = std::env::args().skip(1);
    let Some(folder) = args.next().map(PathBuf::from) else {
        eprintln!("stretch_listening <folder> <name>=<file> ...");
        std::process::exit(2);
    };
    for given in args {
        let Some((name, file)) = given.split_once('=') else {
            eprintln!("{given}: give it as name=file");
            std::process::exit(2);
        };
        let path = vt_model::live::resolve(file).unwrap_or_else(|| PathBuf::from(file));
        let into = folder.join(name);
        std::fs::create_dir_all(&into).expect("the folder is made");
        listen(&path, &into);
    }
}

/// Every render of one file into its folder.
fn listen(path: &Path, into: &Path) {
    let decoded = decode_sample(path).unwrap_or_else(|error| panic!("{error}"));
    let rate = decoded.rate;
    let dry: Vec<[f32; 2]> = match decoded.channels {
        1 => decoded
            .samples
            .iter()
            .map(|value| [*value, *value])
            .collect(),
        _ => decoded.samples.as_chunks::<2>().0.to_vec(),
    };
    write(&into.join("00-original.wav"), &dry, rate);
    for (at, speed) in SPEEDS.into_iter().enumerate() {
        for (place, quality) in Quality::ALL.into_iter().enumerate() {
            let step = Step::Stretch {
                to: StretchTo::Speed(speed),
                quality,
            };
            let name = format!(
                "{}{place}-speed-{:.2}x-{}.wav",
                at + 1,
                f64::from(speed) / 1000.0,
                quality.name().to_lowercase()
            );
            render(&dry, step, rate, &into.join(name));
        }
    }
    for (at, semitones) in SHIFTS.into_iter().enumerate() {
        for formant in [false, true] {
            for (place, quality) in Quality::ALL.into_iter().enumerate() {
                let step = Step::Shift {
                    semitones,
                    cents: 0,
                    formant,
                    quality,
                };
                let direction = if semitones < 0 { "down" } else { "up" };
                let name = format!(
                    "{}{}-shift-{direction}{:02}{}-{}.wav",
                    at + 5,
                    place + if formant { 5 } else { 0 },
                    semitones.abs(),
                    if formant { "-formant" } else { "" },
                    quality.name().to_lowercase()
                );
                render(&dry, step, rate, &into.join(name));
            }
        }
    }
}

/// One step rendered over the dry frames, as the program renders a recipe, into a file.
fn render(dry: &[[f32; 2]], step: Step, rate: u32, file: &Path) {
    let recipe = Recipe { steps: vec![step] };
    let context = RenderContext {
        seed: 0,
        millibpm: 120_000,
        entry: 1,
    };
    let never = AtomicBool::new(false);
    let frames = render_recipe(dry, &recipe, &Fit::NONE, Rates::SAME, rate, context, &never)
        .expect("it renders");
    write(file, &frames, rate);
    println!("{}", file.display());
}

/// Frames as a 32-bit float stereo WAV, as the program keeps a render, so a peak a stretch
/// pushes past full scale isn't clipped.
fn write(file: &Path, frames: &[[f32; 2]], rate: u32) {
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: rate,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut writer = hound::WavWriter::create(file, spec).expect("the file is made");
    for value in frames.iter().flatten() {
        writer.write_sample(*value).expect("it's written");
    }
    writer.finalize().expect("it's finished");
}
