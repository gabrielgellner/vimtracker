//! How percussive a sample is, moment by moment: one value for each 128 of its frames, read
//! through its file once in each direction, which the live time-stretcher reads to choose grain
//! lengths that keep a transient inside one grain rather than splitting it across a splice
//! (#285). It's kept with the rest of a file's analysis in the cache folder, so it's worked out
//! once per file, off the audio thread, and never again on reopening.
//!
//! Ported to Rust from the Synthstrom Audible Deluge firmware's `Sample::fillPercCache`
//! (`src/deluge/model/sample/sample.cpp`), in floating point over a whole file in memory rather
//! than in fixed point over clusters loaded on demand: the measure is the same, worked out for the
//! whole file at once.
//!
//! Copyright © 2014-2023 Synthstrom Audible Limited
//!
//! This file is part of The Synthstrom Audible Deluge Firmware.
//!
//! The Synthstrom Audible Deluge Firmware is free software: you can redistribute it and/or modify
//! it under the terms of the GNU General Public License as published by the Free Software
//! Foundation, either version 3 of the License, or (at your option) any later version.
//!
//! This program is distributed in the hope that it will be useful, but WITHOUT ANY WARRANTY;
//! without even the implied warranty of MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See
//! the GNU General Public License for more details.
//!
//! You should have received a copy of the GNU General Public License along with this program. If
//! not, see <https://www.gnu.org/licenses/>.

/// Each value covers `2^PERC_SHIFT` frames, 128, the Deluge's `kPercBufferReductionMagnitude`.
pub const PERC_SHIFT: u32 = 7;

/// The frames each value covers.
pub const PERC_FRAMES: u64 = 1 << PERC_SHIFT;

/// The most a value can be: the Deluge's `getTanH<23>` gives 0 to 63.
pub const PERC_MOST: u8 = 63;

/// How many one-poles the slope is smoothed through, the Deluge's `kDifferenceLPFPoles`.
const POLES: usize = 2;

/// How much of the way each pole goes a frame: the Deluge's `>> 9`.
const POLE_SHARE: f64 = 1.0 / 512.0;

/// How percussive a file is, each 128 frames, read forward and read backward: a sound's attack is
/// where it is reading forward, and where it ends reading backward, so a reversed note has its
/// own.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Perc {
    /// Value `k` is how percussive the file is about frame `128 k + 64`, read forward, from 0 to
    /// [`PERC_MOST`].
    pub forward: Box<[u8]>,
    /// The same, read from the file's end back to its start.
    pub reverse: Box<[u8]>,
}

impl Perc {
    /// The measure of interleaved samples in this many channels: of the first two, summed, as the
    /// Deluge reads a mono or stereo file.
    pub fn measure(samples: &[f32], channels: usize) -> Self {
        let channels = channels.max(1);
        let frames = samples.len() / channels;
        let used = channels.min(2);
        let mono = |frame: usize| -> f64 {
            samples[frame * channels..frame * channels + used]
                .iter()
                .map(|sample| f64::from(*sample))
                .sum()
        };
        let pixels = if frames == 0 {
            0
        } else {
            ((frames - 1) >> PERC_SHIFT) + 1
        };
        let mut forward = vec![0; pixels];
        let mut reverse = vec![0; pixels];
        let half = PERC_FRAMES as usize / 2;
        let mut slope = Slope::default();
        for frame in 0..frames {
            let (angle, last) = slope.next(mono(frame));
            // Read forward, value `k` is taken once frame `128 k + 63` is in, as the next to read
            // is `128 k + 64`.
            if (frame + 1) % PERC_FRAMES as usize == half {
                forward[frame >> PERC_SHIFT] = percussiveness(angle, last);
            }
        }
        let mut slope = Slope::default();
        for frame in (0..frames).rev() {
            let (angle, last) = slope.next(mono(frame));
            // Read backward, once frame `128 k + 64` is in, as the next to read is `128 k + 63`.
            if frame >= 1 && (frame - 1) % PERC_FRAMES as usize == half - 1 {
                reverse[(frame - 1) >> PERC_SHIFT] = percussiveness(angle, last);
            }
        }
        Self {
            forward: forward.into(),
            reverse: reverse.into(),
        }
    }

    /// How many values each way.
    pub fn len(&self) -> usize {
        self.forward.len()
    }

    pub fn is_empty(&self) -> bool {
        self.forward.is_empty()
    }

    /// The values read one way.
    pub fn way(&self, reversed: bool) -> &[u8] {
        if reversed {
            &self.reverse
        } else {
            &self.forward
        }
    }
}

/// The steepness of the sound, smoothed: each frame's step from the one before, through two slow
/// one-poles, as the Deluge's "angle".
#[derive(Debug, Default)]
struct Slope {
    last_sample: f64,
    poles: [f64; POLES],
    angle: f64,
}

impl Slope {
    /// Take a frame, and give the smoothed steepness after it and before it.
    fn next(&mut self, sample: f64) -> (f64, f64) {
        let mut angle = (sample - self.last_sample).abs();
        self.last_sample = sample;
        for pole in &mut self.poles {
            *pole += (angle - *pole) * POLE_SHARE;
            angle = *pole;
        }
        let last = self.angle;
        self.angle = angle;
        (angle, last)
    }
}

/// How percussive a frame is, from the smoothed steepness there and a frame before: how fast it's
/// changing, against how steep it is, through a `tanh`, as the Deluge's
/// `((difference * 262144 / angle) >> 1)` through `getTanH<23>`, which saturates its input at 256
/// and gives 64 times `tanh` of a 64th of it.
fn percussiveness(angle: f64, last: f64) -> u8 {
    // Silence has no steepness to change, where the Deluge's division by nothing gives nothing.
    if angle <= 0.0 {
        return 0;
    }
    let input = ((angle - last).abs() * 131_072.0 / angle).min(256.0);
    ((64.0 * (input / 64.0).tanh()) as u8).min(PERC_MOST)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A quiet hum with a click partway, in stereo.
    fn clicked(frames: usize, at: usize) -> Vec<f32> {
        (0..frames)
            .flat_map(|frame| {
                let hum = 0.01 * (frame as f32 * 0.05).sin();
                let hit = if (at..at + 200).contains(&frame) {
                    0.9 * (-((frame - at) as f32) / 40.0).exp() * (frame as f32 * 0.9).sin()
                } else {
                    0.0
                };
                [hum + hit, hum + hit * 0.5]
            })
            .collect()
    }

    #[test]
    fn a_click_stands_out_from_a_steady_hum() {
        let perc = Perc::measure(&clicked(20_000, 10_000), 2);
        assert_eq!(perc.len(), 20_000_usize.div_ceil(128));
        let at = 10_000 / 128;
        let near = *perc.forward[at..at + 3].iter().max().unwrap();
        let steady = *perc.forward[at - 20..at - 4].iter().max().unwrap();
        assert!(near > steady * 4 && near > 20, "{near} against {steady}");
        assert!(perc.forward.iter().all(|value| *value <= PERC_MOST));
    }

    #[test]
    fn read_backward_the_click_is_where_its_tail_ends() {
        let perc = Perc::measure(&clicked(20_000, 10_000), 2);
        // Backward, the sound starts at its tail, about 200 frames on, and is smaller.
        let tail = (10_000 + 200) / 128;
        let near = *perc.reverse[tail - 2..tail + 2].iter().max().unwrap();
        let steady = *perc.reverse[tail + 10..tail + 30].iter().max().unwrap();
        assert!(near > steady, "{near} against {steady}");
    }

    #[test]
    fn silence_and_nothing_measure_nothing() {
        let perc = Perc::measure(&[0.0; 4000], 2);
        assert_eq!(perc.len(), 16);
        assert!(
            perc.forward
                .iter()
                .chain(perc.reverse.iter())
                .all(|value| *value == 0)
        );
        assert!(Perc::measure(&[], 2).is_empty());
    }
}
