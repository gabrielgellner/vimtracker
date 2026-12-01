//! Auto-warp (#290) on real loops from Ableton Live's Core Library, where it's installed: the
//! length and warp it guesses for a drum loop and a synth line, from their sounds alone and from
//! the tempo their names give.

use vt_model::analysis::Analysis;
use vt_model::autowarp::guess;
use vt_model::bank::{ContentHash, Warp};
use vt_model::onsets::DEFAULT_SENS;

use crate::tutorial_breaks::{find_break, skipped};

#[test]
fn a_real_break_is_two_bars_of_beats_with_or_without_its_tempo() {
    let Some(file) = find_break() else {
        skipped("Auto-warping the break");
        return;
    };
    let decoded = vt_model::sample::decode_sample(&file).unwrap();
    let analysis = Analysis::of(ContentHash(1), &decoded);
    let whole = 0..analysis.frames();
    // From its sounds, at a song of 120 or 100 BPM: 125 is nearer either than 62.5.
    for song in [120.0, 100.0] {
        let found = guess(&analysis, whole.clone(), DEFAULT_SENS, None, None, song);
        assert_eq!(found.steps, Some(32), "at {song}");
        assert!((found.bpm.unwrap() - 125.0).abs() < 0.5, "{:?}", found.bpm);
        assert_eq!(found.warp, Warp::Beats);
    }
    // From its name's 125 bpm.
    let named = vt_model::tag::tempo_by_name(&file).unwrap();
    assert_eq!(named, 125_000);
    let found = guess(&analysis, whole, DEFAULT_SENS, None, Some(125.0), 90.0);
    assert_eq!(found.steps, Some(32));
}
