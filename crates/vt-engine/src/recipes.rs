//! Rendering a bank entry's recipe off the audio thread, with the engine's own DSP: freeze runs
//! the entry, or a region of it, through a chain of slot effects, the very [`InsertState`]s a
//! track's slots play through, with a tail for them to ring on. Stretch and shift run the whole
//! sound through Signalsmith Stretch (`vt_stretch`), longer or shorter at the same pitch, or
//! higher or lower at the same length, a shift by stretching it and resampling it back.
//!
//! A render repeats bit for bit: it works [`RENDER_BLOCK`] frames at a time whatever the device's
//! buffer, each slot and each stretcher draws its random numbers from the step's seed,
//! `song.seed ^ entry ^ step`, and it's 32-bit float stereo at the engine's rate, as the pool
//! holds every sound.

use std::sync::atomic::{AtomicBool, Ordering};

use vt_model::constants::{DECLICK_FRAMES, TICKS_PER_QUARTER};
use vt_model::insert::Insert;
use vt_model::recipe::{
    Fit, Quality, RENDER_BLOCK, Recipe, RenderContext, Reverse, Step, tail_frames,
};
use vt_model::samples::Rates;

use crate::dsp::blocks::smoother::coefficient;
use crate::dsp::effects::memory::{MemoryPool, SongPlace};
use crate::dsp::effects::slot::{InsertState, SidechainFrames};
use crate::rng::Pcg32;

/// Render a recipe over an entry's dry frames, at the engine's `rate`, the file's points found
/// through `rates`, a stretch to the tempo fitted by `fit`. None if `cancel` was set on the way,
/// as a newer request for the entry has taken its place.
pub fn render_recipe(
    dry: &[[f32; 2]],
    recipe: &Recipe,
    fit: &Fit,
    rates: Rates,
    rate: u32,
    context: RenderContext,
    cancel: &AtomicBool,
) -> Option<Vec<[f32; 2]>> {
    let mut frames = dry.to_vec();
    let ratios = recipe.length_ratios(fit);
    // How many times as long the steps so far have made it, so a freeze after a stretch finds its
    // region where the stretch moved it.
    let mut scale = 1.0;
    for (at, step) in recipe.steps.iter().enumerate() {
        let seed = Step::seed(context.seed, context.entry, at);
        let rates = rates.stretched(scale);
        frames = match step {
            Step::Freeze {
                chain,
                range,
                tail_ms,
                reverse,
            } => {
                let range = range.map(|range| {
                    let start = rates.loaded_frame(range.start) as usize;
                    let end = rates.loaded_frame(range.end) as usize;
                    start.min(frames.len())..end.clamp(start, frames.len())
                });
                let tail = tail_frames(*tail_ms, rate) as usize;
                let range = range.unwrap_or(0..frames.len());
                match reverse {
                    Reverse::Effect => swell(
                        &frames,
                        chain,
                        range,
                        tail,
                        rate,
                        seed,
                        context.millibpm,
                        cancel,
                    )?,
                    Reverse::Off | Reverse::Sound => freeze(
                        &frames,
                        chain,
                        range,
                        tail,
                        *reverse == Reverse::Sound,
                        rate,
                        seed,
                        context.millibpm,
                        cancel,
                    )?,
                }
            }
            Step::Stretch { quality, .. } => {
                let ratio = ratios[at];
                scale *= ratio;
                let length = (frames.len() as f64 * ratio).round() as usize;
                stretch(&frames, length, *quality, rate, seed, cancel)?
            }
            Step::Shift {
                semitones,
                cents,
                formant,
                quality,
            } => {
                let semitones = f64::from(*semitones) + f64::from(*cents) / 100.0;
                let transpose = 2_f64.powf(semitones / 12.0);
                shift(&frames, transpose, *formant, *quality, rate, seed, cancel)?
            }
        };
    }
    Some(frames)
}

/// The frames through Signalsmith Stretch to `length` frames at the same pitch. A stretch by 1 is
/// the frames as they were, not run through the stretcher's windows.
fn stretch(
    frames: &[[f32; 2]],
    length: usize,
    quality: Quality,
    rate: u32,
    seed: u64,
    cancel: &AtomicBool,
) -> Option<Vec<[f32; 2]>> {
    if length == frames.len() {
        return Some(frames.to_vec());
    }
    vt_stretch::stretch(frames, length, &options(quality, rate, seed), cancel)
}

/// The frames with every frequency multiplied by `transpose` at the same length, stretched and
/// resampled (`vt_stretch::shift`), keeping the formants where they were if `keep_formants`. A
/// shift of nothing is the frames as they were, formants or not.
#[allow(clippy::float_cmp, reason = "a transpose of exactly 1 is no shift")]
fn shift(
    frames: &[[f32; 2]],
    transpose: f64,
    keep_formants: bool,
    quality: Quality,
    rate: u32,
    seed: u64,
    cancel: &AtomicBool,
) -> Option<Vec<[f32; 2]>> {
    if transpose == 1.0 {
        return Some(frames.to_vec());
    }
    let options = options(quality, rate, seed);
    vt_stretch::shift(frames, transpose, keep_formants, &options, cancel)
}

/// The stretcher's windows for `quality` at `rate`, seeded.
fn options(quality: Quality, rate: u32, seed: u64) -> vt_stretch::Options {
    let (block, interval) = quality.windows(rate);
    vt_stretch::Options {
        block,
        interval,
        seed,
        rate,
    }
}

/// The frames with those in `range` run through a chain, and its effects ringing on for `tail`
/// frames after it, over whatever follows, the sound growing if the tail runs past its end. With
/// `reverse`, `Reverse` `Sound`, the region is read back to front into the chain, so the sound
/// plays backwards with the tail after it; [`swell`] turns the effect round instead.
#[allow(clippy::too_many_arguments)]
fn freeze(
    frames: &[[f32; 2]],
    chain: &[Insert],
    range: std::ops::Range<usize>,
    tail: usize,
    reverse: bool,
    rate: u32,
    seed: u64,
    millibpm: u32,
    cancel: &AtomicBool,
) -> Option<Vec<[f32; 2]>> {
    let mut pool = MemoryPool::for_inserts(chain, rate);
    let mut slots: Vec<InsertState> = chain.iter().map(|_| InsertState::default()).collect();
    let frames_per_tick =
        60.0 * 1000.0 * f64::from(rate) / (f64::from(millibpm.max(1)) * TICKS_PER_QUARTER as f64);
    let place = |done: usize| SongPlace {
        tick: done as f64 / frames_per_tick,
        playing: true,
        frames_per_tick,
    };
    for (at, (slot, insert)) in slots.iter_mut().zip(chain).enumerate() {
        slot.reseed(Pcg32::new(seed, at as u64));
        slot.hold(*insert, &mut pool, place(0), 0);
        slot.settle();
    }
    let smoothing = coefficient(rate);
    let sidechains = SidechainFrames::default();
    let end = range.end + tail;
    let mut out = frames.to_vec();
    out.resize(out.len().max(end), [0.0; 2]);
    let mut done = 0;
    for start in (range.start..end).step_by(RENDER_BLOCK) {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        if done > 0 {
            for (slot, insert) in slots.iter_mut().zip(chain) {
                slot.hold(*insert, &mut pool, place(done), done as u64);
            }
        }
        let stop = (start + RENDER_BLOCK).min(end);
        for (at, written) in out.iter_mut().enumerate().take(stop).skip(start) {
            let inside = at < range.end;
            // Reversed first, the region is read back to front into the chain.
            let read = if reverse {
                range.start + range.end - 1 - at
            } else {
                at
            };
            let mut sound = if inside { frames[read] } else { [0.0; 2] };
            for slot in &mut slots {
                sound = slot.process(sound, smoothing, rate, &sidechains);
            }
            *written = match (inside, frames.get(at)) {
                (true, _) | (false, None) => sound,
                // The tail rings on over what follows the region.
                (false, Some(after)) => [after[0] + sound[0], after[1] + sound[1]],
            };
        }
        done += stop - start;
    }
    Some(out)
}

/// The frames with those in `range` turned round, run through a chain with its tail, and turned
/// back, the classic reverse reverb (decision 497): the region plays forwards, and the tail, now
/// before it, swells up into its start over whatever precedes it. The sound keeps its length:
/// a tail longer than what's before the region is cut at the sound's start, where it fades in
/// over [`DECLICK_FRAMES`], as that cut is the engine's, not the tail's.
#[allow(clippy::too_many_arguments)]
fn swell(
    frames: &[[f32; 2]],
    chain: &[Insert],
    range: std::ops::Range<usize>,
    tail: usize,
    rate: u32,
    seed: u64,
    millibpm: u32,
    cancel: &AtomicBool,
) -> Option<Vec<[f32; 2]>> {
    let turned: Vec<[f32; 2]> = frames[range.clone()].iter().rev().copied().collect();
    let wet = freeze(
        &turned,
        chain,
        0..turned.len(),
        tail,
        false,
        rate,
        seed,
        millibpm,
        cancel,
    )?;
    let mut out = frames.to_vec();
    // How many of the tail's frames fit before the region, and so whether it's cut.
    let before = wet.len() - turned.len();
    let fits = before.min(range.start);
    let fade = if fits < before {
        fits.min(DECLICK_FRAMES as usize)
    } else {
        0
    };
    let first = range.start - fits;
    let turned_back = wet.iter().rev().skip(before - fits);
    for ((at, written), sound) in out
        .iter_mut()
        .enumerate()
        .take(range.end)
        .skip(first)
        .zip(turned_back)
    {
        *written = if at < range.start {
            let gain = if at < fade {
                at as f32 / fade as f32
            } else {
                1.0
            };
            [written[0] + sound[0] * gain, written[1] + sound[1] * gain]
        } else {
            *sound
        };
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use vt_model::bank::{BankEntry, ContentHash};
    use vt_model::insert::{Distort, Echo, Reverb};
    use vt_model::recipe::{FrameRange, StretchTo};

    use super::*;

    const RATE: u32 = 48_000;
    const CONTEXT: RenderContext = RenderContext {
        seed: 9,
        millibpm: 120_000,
        entry: 1,
    };

    fn noise(frames: usize) -> Vec<[f32; 2]> {
        let mut rng = Pcg32::new(3, 0);
        (0..frames)
            .map(|_| {
                let value = rng.next_u32() as f32 / u32::MAX as f32 - 0.5;
                [value, -value]
            })
            .collect()
    }

    fn recipe(chain: Vec<Insert>, range: Option<FrameRange>, tail_ms: u32) -> Recipe {
        reversed(chain, range, tail_ms, Reverse::Off)
    }

    fn reversed(
        chain: Vec<Insert>,
        range: Option<FrameRange>,
        tail_ms: u32,
        reverse: Reverse,
    ) -> Recipe {
        let mut edit = BankEntry::of_file("a", ContentHash(1)).edit;
        edit.recipe.steps.push(Step::Freeze {
            chain,
            range,
            tail_ms,
            reverse,
        });
        edit.recipe
    }

    fn crushed() -> Insert {
        Insert::Distort(Distort {
            amount: 0xC0,
            ..Distort::DEFAULT
        })
    }

    #[test]
    fn the_same_recipe_renders_the_same_bytes_twice() {
        let dry = noise(20_000);
        let recipe = recipe(vec![crushed(), Insert::Echo(Echo::DEFAULT)], None, 250);
        let never = AtomicBool::new(false);
        let once = render_recipe(
            &dry,
            &recipe,
            &Fit::NONE,
            Rates::SAME,
            RATE,
            CONTEXT,
            &never,
        )
        .unwrap();
        let again = render_recipe(
            &dry,
            &recipe,
            &Fit::NONE,
            Rates::SAME,
            RATE,
            CONTEXT,
            &never,
        )
        .unwrap();
        assert_eq!(once.len(), 20_000 + 12_000, "the tail adds 250 ms");
        let bits = |frames: &[[f32; 2]]| -> Vec<u32> {
            frames
                .iter()
                .flatten()
                .map(|sample| sample.to_bits())
                .collect()
        };
        assert_eq!(bits(&once), bits(&again));
        assert_ne!(bits(&once[..20_000]), bits(&dry), "the chain was heard");
    }

    #[test]
    fn an_empty_chain_is_the_dry_sound_and_its_tail_is_silence() {
        let dry = noise(1000);
        let never = AtomicBool::new(false);
        let out = render_recipe(
            &dry,
            &recipe(vec![Insert::Empty], None, 10),
            &Fit::NONE,
            Rates::SAME,
            RATE,
            CONTEXT,
            &never,
        )
        .unwrap();
        assert_eq!(&out[..1000], &dry[..]);
        assert!(
            out[1000..]
                .iter()
                .flatten()
                .all(|sample| sample.to_bits() == 0)
        );
    }

    #[test]
    fn a_region_changes_only_itself_and_what_its_tail_reaches() {
        let dry = noise(4000);
        let never = AtomicBool::new(false);
        let range = FrameRange {
            start: 1000,
            end: 2000,
        };
        let out = render_recipe(
            &dry,
            &recipe(vec![crushed()], Some(range), 0),
            &Fit::NONE,
            Rates::SAME,
            RATE,
            CONTEXT,
            &never,
        )
        .unwrap();
        assert_eq!(out.len(), 4000);
        assert_eq!(&out[..1000], &dry[..1000]);
        assert_eq!(&out[2000..], &dry[2000..]);
        assert_ne!(&out[1000..2000], &dry[1000..2000]);
    }

    #[test]
    fn reversed_first_the_region_goes_through_the_chain_back_to_front() {
        let dry = noise(4000);
        let never = AtomicBool::new(false);
        let range = FrameRange {
            start: 1000,
            end: 2000,
        };
        let render = |chain: Vec<Insert>, reverse: Reverse| {
            render_recipe(
                &dry,
                &reversed(chain, Some(range), 0, reverse),
                &Fit::NONE,
                Rates::SAME,
                RATE,
                CONTEXT,
                &never,
            )
            .unwrap()
        };
        // Through nothing, it's the region turned round, and the rest as it was.
        let out = render(vec![Insert::Empty], Reverse::Sound);
        let mut turned = dry[1000..2000].to_vec();
        turned.reverse();
        assert_eq!(&out[..1000], &dry[..1000]);
        assert_eq!(&out[1000..2000], &turned[..]);
        assert_eq!(&out[2000..], &dry[2000..]);
        // Through a chain, reversed first and then crushed, not crushed and then reversed.
        let both = render(vec![crushed()], Reverse::Sound);
        assert_ne!(both, render(vec![crushed()], Reverse::Off));
        assert_ne!(&both[1000..2000], &turned[..]);
    }

    fn reverb() -> Insert {
        Insert::Reverb(Reverb {
            decay: 0xA0,
            ..Reverb::DEFAULT
        })
    }

    /// The tail the reverse reverb tests ring on for, in ms, and in frames.
    const SWELL_MS: u32 = 500;
    const SWELL: usize = 24_000;

    /// The region turned round, through a reverb with its tail, as a recipe over it alone renders
    /// it, and turned back: what `Reverse` `Effect` lays in, tail first.
    fn turned_through(dry: &[[f32; 2]], range: std::ops::Range<usize>) -> Vec<[f32; 2]> {
        let mut turned = dry[range].to_vec();
        turned.reverse();
        let never = AtomicBool::new(false);
        let mut wet = render_recipe(
            &turned,
            &recipe(vec![reverb()], None, SWELL_MS),
            &Fit::NONE,
            Rates::SAME,
            RATE,
            CONTEXT,
            &never,
        )
        .unwrap();
        wet.reverse();
        wet
    }

    /// The dry frames with the region frozen through the reverb, its effect turned round.
    fn effect_turned(dry: &[[f32; 2]], start: u64, end: u64) -> Vec<[f32; 2]> {
        let never = AtomicBool::new(false);
        render_recipe(
            dry,
            &reversed(
                vec![reverb()],
                Some(FrameRange { start, end }),
                SWELL_MS,
                Reverse::Effect,
            ),
            &Fit::NONE,
            Rates::SAME,
            RATE,
            CONTEXT,
            &never,
        )
        .unwrap()
    }

    /// Noise with something in the middle for a reverb to take, which [`noise`], its sides
    /// opposed, hasn't.
    fn centred(frames: usize) -> Vec<[f32; 2]> {
        noise(frames)
            .into_iter()
            .map(|[left, _]| [left, left * 0.5])
            .collect()
    }

    /// How loud a stretch is, its left side's magnitudes summed.
    fn level(frames: &[[f32; 2]]) -> f32 {
        frames.iter().map(|frame| frame[0].abs()).sum()
    }

    #[test]
    fn the_effect_turned_round_through_nothing_is_the_sound_as_it_was() {
        let dry = noise(4000);
        let never = AtomicBool::new(false);
        let range = FrameRange {
            start: 1000,
            end: 2000,
        };
        let out = render_recipe(
            &dry,
            &reversed(vec![Insert::Empty], Some(range), 20, Reverse::Effect),
            &Fit::NONE,
            Rates::SAME,
            RATE,
            CONTEXT,
            &never,
        )
        .unwrap();
        assert_eq!(
            out, dry,
            "turned round twice, its tail silent, and no longer"
        );
    }

    #[test]
    fn the_effect_turned_round_swells_into_the_region_from_before_it() {
        let dry = centred(40_000);
        let (start, end) = (30_000, 32_000);
        let out = effect_turned(&dry, start as u64, end as u64);
        assert_eq!(out.len(), 40_000, "it keeps its length");
        let wet = turned_through(&dry, start..end);
        assert_eq!(wet.len(), end - start + SWELL);
        let first = start - SWELL;
        // Before the tail and after the region, as it was.
        assert_eq!(&out[..first], &dry[..first]);
        assert_eq!(&out[end..], &dry[end..]);
        // The tail, turned back, over what's before the region, swelling up to its start.
        for at in first..start {
            let swell = wet[at - first];
            let mixed = [dry[at][0] + swell[0], dry[at][1] + swell[1]];
            assert_eq!(out[at], mixed, "frame {at}");
        }
        assert_eq!(&out[start..end], &wet[SWELL..]);
        let (early, late) = (level(&wet[..4000]), level(&wet[SWELL - 4000..SWELL]));
        assert!(late > 2.0 * early, "it swells: {early} then {late}");
        assert_eq!(
            out,
            effect_turned(&dry, start as u64, end as u64),
            "the recipe renders the same again"
        );
    }

    #[test]
    fn a_swell_longer_than_whats_before_it_is_cut_at_the_start_and_faded_in() {
        let dry = centred(40_000);
        let (start, end) = (4000, 6000);
        let out = effect_turned(&dry, start as u64, end as u64);
        assert_eq!(out.len(), 40_000);
        let wet = turned_through(&dry, start..end);
        // Only the tail's last 4000 frames fit before the region.
        let cut = SWELL - start;
        let fade = DECLICK_FRAMES as usize;
        assert_eq!(out[0], dry[0], "the cut tail starts from nothing");
        for at in 0..start {
            let gain = if at < fade {
                at as f32 / fade as f32
            } else {
                1.0
            };
            let swell = wet[cut + at];
            let mixed = [dry[at][0] + swell[0] * gain, dry[at][1] + swell[1] * gain];
            assert_eq!(out[at], mixed, "frame {at}");
        }
        assert_ne!(&out[..start], &dry[..start], "what fits is heard");
        assert_eq!(&out[start..end], &wet[SWELL..]);
        assert_eq!(&out[end..], &dry[end..]);
    }

    #[test]
    fn a_cancelled_render_gives_nothing() {
        let cancel = AtomicBool::new(true);
        let dry = noise(1000);
        let recipe = recipe(vec![crushed()], None, 0);
        assert!(
            render_recipe(
                &dry,
                &recipe,
                &Fit::NONE,
                Rates::SAME,
                RATE,
                CONTEXT,
                &cancel
            )
            .is_none()
        );
    }

    fn stretched(to: StretchTo, then: Option<Step>) -> Recipe {
        let mut recipe = Recipe::default();
        recipe.steps.push(Step::Stretch {
            to,
            quality: Quality::Normal,
        });
        recipe.steps.extend(then);
        recipe
    }

    fn shifted(semitones: i8, formant: bool) -> Recipe {
        Recipe {
            steps: vec![Step::Shift {
                semitones,
                cents: 0,
                formant,
                quality: Quality::Normal,
            }],
        }
    }

    fn render(dry: &[[f32; 2]], recipe: &Recipe) -> Vec<[f32; 2]> {
        let never = AtomicBool::new(false);
        render_recipe(dry, recipe, &Fit::NONE, Rates::SAME, RATE, CONTEXT, &never).unwrap()
    }

    fn bits(frames: &[[f32; 2]]) -> Vec<u32> {
        frames
            .iter()
            .flatten()
            .map(|value| value.to_bits())
            .collect()
    }

    #[test]
    fn a_stretch_is_as_long_as_its_speed_says_and_renders_the_same_twice() {
        let dry = centred(30_001);
        for (speed, frames) in [(500, 60_002), (800, 37_501), (1250, 24_001), (2000, 15_001)] {
            let recipe = stretched(StretchTo::Speed(speed), None);
            let out = render(&dry, &recipe);
            assert!(
                out.len().abs_diff(frames) <= 1,
                "{speed}: {} frames",
                out.len()
            );
            assert_eq!(bits(&out), bits(&render(&dry, &recipe)), "{speed}");
            assert!(level(&out) > 0.2 * level(&dry), "{speed} is heard");
        }
    }

    #[test]
    fn a_shift_keeps_the_length_and_renders_the_same_twice() {
        let dry = centred(20_000);
        for (semitones, formant) in [(-12, false), (-5, true), (7, false), (7, true)] {
            let recipe = shifted(semitones, formant);
            let out = render(&dry, &recipe);
            assert_eq!(out.len(), 20_000);
            assert_eq!(bits(&out), bits(&render(&dry, &recipe)));
            assert_ne!(bits(&out), bits(&dry));
        }
    }

    #[test]
    fn a_stretch_by_nothing_and_a_shift_of_nothing_are_the_sound_as_it_was() {
        let dry = noise(5000);
        assert_eq!(render(&dry, &stretched(StretchTo::Speed(1000), None)), dry);
        assert_eq!(
            render(&dry, &stretched(StretchTo::Tempo, None)),
            dry,
            "nothing to fit by"
        );
        assert_eq!(render(&dry, &shifted(0, true)), dry);
    }

    #[test]
    fn a_shift_moves_a_tones_pitch_by_its_semitones_and_cents() {
        let dry: Vec<[f32; 2]> = (0..48_000)
            .map(|at| {
                let value = (at as f32 * 440.0 * std::f32::consts::TAU / RATE as f32).sin() * 0.5;
                [value, value]
            })
            .collect();
        // The middle half's rising zero crossings, each placed between its frames by a line.
        let pitch = |frames: &[[f32; 2]]| {
            let crossings: Vec<f64> = frames[12_000..36_000]
                .windows(2)
                .enumerate()
                .filter(|(_, pair)| pair[0][0] <= 0.0 && pair[1][0] > 0.0)
                .map(|(at, pair)| at as f64 + f64::from(pair[0][0] / (pair[0][0] - pair[1][0])))
                .collect();
            let span = crossings[crossings.len() - 1] - crossings[0];
            (crossings.len() - 1) as f64 * f64::from(RATE) / span
        };
        for (semitones, cents) in [(-5, 0), (7, 10), (-12, -25)] {
            let recipe = Recipe {
                steps: vec![Step::Shift {
                    semitones,
                    cents,
                    formant: false,
                    quality: Quality::High,
                }],
            };
            let asked = f64::from(semitones) * 100.0 + f64::from(cents);
            let got = 1200.0 * (pitch(&render(&dry, &recipe)) / 440.0).log2();
            assert!(
                (got - asked).abs() < 0.5,
                "{asked} cents asked, {got:.2} given"
            );
        }
    }

    #[test]
    fn a_freeze_after_a_stretch_finds_its_region_where_the_stretch_moved_it() {
        let dry = noise(20_000);
        let range = FrameRange {
            start: 5000,
            end: 6000,
        };
        let freeze = Step::Freeze {
            chain: vec![crushed()],
            range: Some(range),
            tail_ms: 0,
            reverse: Reverse::Off,
        };
        let stretch = render(&dry, &stretched(StretchTo::Speed(500), None));
        let both = render(&dry, &stretched(StretchTo::Speed(500), Some(freeze)));
        assert_eq!(both.len(), stretch.len());
        // Twice as long, the region's twice as far in and twice as long.
        assert_eq!(&both[..10_000], &stretch[..10_000]);
        assert_ne!(&both[10_000..12_000], &stretch[10_000..12_000]);
        assert_eq!(&both[12_000..], &stretch[12_000..]);
    }
}
