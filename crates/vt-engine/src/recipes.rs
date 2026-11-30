//! Rendering a bank entry's recipe off the audio thread, with the engine's own DSP: freeze runs
//! the entry, or a region of it, through a chain of slot effects, the very [`InsertState`]s a
//! track's slots play through, with a tail for them to ring on.
//!
//! A render repeats bit for bit: it works [`RENDER_BLOCK`] frames at a time whatever the device's
//! buffer, each slot draws its random numbers from the step's seed, `song.seed ^ entry ^ step`,
//! and it's 32-bit float stereo at the engine's rate, as the pool holds every sound.

use std::sync::atomic::{AtomicBool, Ordering};

use vt_model::constants::TICKS_PER_QUARTER;
use vt_model::insert::Insert;
use vt_model::recipe::{RENDER_BLOCK, Recipe, RenderContext, Step, tail_frames};
use vt_model::samples::Rates;

use crate::dsp::blocks::smoother::coefficient;
use crate::dsp::effects::memory::{MemoryPool, SongPlace};
use crate::dsp::effects::slot::{InsertState, SidechainFrames};
use crate::rng::Pcg32;

/// Render a recipe over an entry's dry frames, at the engine's `rate`, the file's points found
/// through `rates`. None if `cancel` was set on the way, as a newer request for the entry has
/// taken its place.
pub fn render_recipe(
    dry: &[[f32; 2]],
    recipe: &Recipe,
    rates: Rates,
    rate: u32,
    context: RenderContext,
    cancel: &AtomicBool,
) -> Option<Vec<[f32; 2]>> {
    let mut frames = dry.to_vec();
    for (at, step) in recipe.steps.iter().enumerate() {
        let seed = Step::seed(context.seed, context.entry, at);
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
                freeze(
                    &frames,
                    chain,
                    range.unwrap_or(0..frames.len()),
                    tail,
                    *reverse,
                    rate,
                    seed,
                    context.millibpm,
                    cancel,
                )?
            }
        };
    }
    Some(frames)
}

/// The frames with those in `range` run through a chain, and its effects ringing on for `tail`
/// frames after it, over whatever follows, the sound growing if the tail runs past its end. With
/// `reverse`, the region is read back to front into the chain, as a reverse reverb is made.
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

#[cfg(test)]
mod tests {
    use vt_model::bank::{BankEntry, ContentHash};
    use vt_model::insert::{Distort, Echo};
    use vt_model::recipe::FrameRange;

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
        reversed(chain, range, tail_ms, false)
    }

    fn reversed(
        chain: Vec<Insert>,
        range: Option<FrameRange>,
        tail_ms: u32,
        reverse: bool,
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
        let once = render_recipe(&dry, &recipe, Rates::SAME, RATE, CONTEXT, &never).unwrap();
        let again = render_recipe(&dry, &recipe, Rates::SAME, RATE, CONTEXT, &never).unwrap();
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
        let render = |chain: Vec<Insert>, reverse: bool| {
            render_recipe(
                &dry,
                &reversed(chain, Some(range), 0, reverse),
                Rates::SAME,
                RATE,
                CONTEXT,
                &never,
            )
            .unwrap()
        };
        // Through nothing, it's the region turned round, and the rest as it was.
        let out = render(vec![Insert::Empty], true);
        let mut turned = dry[1000..2000].to_vec();
        turned.reverse();
        assert_eq!(&out[..1000], &dry[..1000]);
        assert_eq!(&out[1000..2000], &turned[..]);
        assert_eq!(&out[2000..], &dry[2000..]);
        // Through a chain, reversed first and then crushed, not crushed and then reversed.
        let both = render(vec![crushed()], true);
        assert_ne!(both, render(vec![crushed()], false));
        assert_ne!(&both[1000..2000], &turned[..]);
    }

    #[test]
    fn a_cancelled_render_gives_nothing() {
        let cancel = AtomicBool::new(true);
        let dry = noise(1000);
        let recipe = recipe(vec![crushed()], None, 0);
        assert!(render_recipe(&dry, &recipe, Rates::SAME, RATE, CONTEXT, &cancel).is_none());
    }
}
