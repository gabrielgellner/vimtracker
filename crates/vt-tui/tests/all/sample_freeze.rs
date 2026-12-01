//! `!` on the sample page (#282, decision 492): a region through a chain, as a freeze step of the
//! entry's recipe, heard with `;` from a render made on the render thread, kept at once with
//! `Enter` from that same render, changed with `g d`, taken away with `g x` and `u`, and made
//! again from the cursor with `.`.

use std::sync::Arc;
use std::time::Instant;

use ratatui::crossterm::event::KeyCode;
use vt_engine::engine::Engine;
use vt_engine::link::{Realtime, connect};
use vt_engine::published::{Published, render_key};
use vt_model::analysis::Analysis;
use vt_model::bank::{BankEntry, ContentHash};
use vt_model::insert::{Distort, EffectKind, Insert};
use vt_model::recipe::{FrameRange, Reverse, Step};
use vt_model::sample::{Decoded, SampleData};
use vt_model::samples::SamplePool;
use vt_model::settings::SettingId;
use vt_model::song::{Machine, Song};
use vt_tui::app::App;
use vt_tui::input::keys::{Key, parse_sequence};
use vt_tui::input::mode::{Mode, View};
use vt_tui::overlays::picker::Pick;
use vt_tui::pages::sample::freezing::ChainChoice;

const RATE: u32 = 48_000;
/// One second, in four slices of a quarter each once `:slice 4` cuts it.
const LENGTH: usize = 48_000;
const QUARTER: u64 = 12_000;
const NOISE: ContentHash = ContentHash(0xF2);

/// A second of noise from a fixed seed, so a chain changes every frame of it.
fn noise() -> Decoded {
    let mut state: u32 = 0x1234_5678;
    let samples = (0..LENGTH)
        .flat_map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            let value = (state as f32 / u32::MAX as f32 - 0.5) * 0.8;
            [value, value * 0.5]
        })
        .collect();
    Decoded {
        samples,
        channels: 2,
        rate: RATE,
    }
}

fn crushed() -> Insert {
    Insert::Distort(Distort {
        amount: 0xD0,
        ..Distort::DEFAULT
    })
}

/// An app whose one sampler track plays `noise.wav` as entry `01`, with a distortion in its first
/// slot, on the sample page with the entry cut into four slices.
fn on_page() -> (App, Realtime) {
    let mut song = Song::new(1);
    song.limiter = false;
    let mut pool = SamplePool::default();
    let decoded = noise();
    pool.insert(
        "noise.wav",
        SampleData {
            frames: decoded.samples.as_chunks::<2>().0.to_vec(),
        },
    );
    pool.insert_analysis(Arc::new(Analysis::of(NOISE, &decoded)));
    let number = song
        .bank
        .add(BankEntry::of_file("noise.wav", NOISE))
        .unwrap();
    let track = &mut song.tracks[0];
    track.machine = Machine::Sampler;
    track.set_setting(SettingId::SAMPLE, number);
    track.inserts[0] = crushed();
    let samples = Arc::new(pool);
    let version = Arc::new(Published::new(Arc::new(song.clone()), Arc::clone(&samples)));
    let (handle, realtime) = connect(Engine::new(RATE, version));
    let mut app = crate::common::new_app(song, None, samples, handle, RATE);
    app.services.use_render_cache(None);
    keys(&mut app, "Space 0");
    assert_eq!(app.modes.view, View::Sample);
    command(&mut app, "slice 4");
    (app, realtime)
}

fn keys(app: &mut App, names: &str) {
    for key in parse_sequence(names).unwrap() {
        app.key(key, Instant::now());
        app.key_released(key, Instant::now());
    }
}

fn typed(app: &mut App, text: &str) {
    for c in text.chars() {
        app.key(Key::new(KeyCode::Char(c)), Instant::now());
    }
}

fn command(app: &mut App, line: &str) {
    keys(app, ":");
    typed(app, line);
    app.key(Key::new(KeyCode::Enter), Instant::now());
}

fn steps(app: &App) -> Vec<Step> {
    app.song().bank.get(1).unwrap().edit.recipe.steps.clone()
}

fn region(start: u64, end: u64) -> Option<FrameRange> {
    Some(FrameRange { start, end })
}

/// The render of what entry `01` would be with the strip's freeze, as the pool holds it, bit for
/// bit, if it's in.
fn strip_render(app: &mut App) -> Option<Vec<u32>> {
    let shown = app.sample_page_here().unwrap();
    let entry = app.sample_page.freeze.as_ref()?.entry(&shown);
    render_bits(app, &entry)
}

fn render_bits(app: &App, entry: &BankEntry) -> Option<Vec<u32>> {
    let key = render_key(app.song(), 1, entry)?;
    let id = app.services.samples.render(key)?;
    let data = app.services.samples.get(id)?;
    Some(
        data.frames
            .iter()
            .flatten()
            .map(|sample| sample.to_bits())
            .collect(),
    )
}

/// The chain the picker offers first and the rest, as `!` lists them.
fn listed_choices(app: &App) -> Vec<ChainChoice> {
    app.overlays
        .picker
        .as_ref()
        .unwrap()
        .items()
        .iter()
        .filter_map(|item| match item.pick {
            Pick::FreezeChain { choice, .. } => Some(choice),
            _ => None,
        })
        .collect()
}

#[test]
fn bang_over_a_region_adds_one_step_with_that_range_and_undo_takes_it_away() {
    let (mut app, _realtime) = on_page();
    // Slice 01, whole, then `!`.
    keys(&mut app, "j V !");
    assert_eq!(app.modes.mode, Mode::Picker);
    let choices = listed_choices(&app);
    assert_eq!(
        choices[0],
        ChainChoice::TrackSlots,
        "the track's slots first"
    );
    assert_eq!(
        choices.len(),
        1 + EffectKind::COUNT,
        "then every effect, as K lists a slot's"
    );
    keys(&mut app, "Enter");
    let strip = app.sample_page.freeze.clone().expect("the strip is open");
    assert_eq!(strip.spec.chain, vec![crushed()]);
    assert_eq!(strip.range, region(QUARTER, 2 * QUARTER));
    assert!(steps(&app).is_empty(), "nothing is kept before Enter");
    assert_eq!(
        app.sample_page.badge(View::Sample, Mode::Normal),
        Some("FREEZE")
    );
    keys(&mut app, "Enter");
    assert!(app.sample_page.freeze.is_none());
    assert_eq!(
        steps(&app),
        vec![Step::Freeze {
            chain: vec![crushed()],
            range: region(QUARTER, 2 * QUARTER),
            tail_ms: 1000,
            reverse: Reverse::Off,
        }],
        "one step, over the region"
    );
    keys(&mut app, "u");
    assert!(steps(&app).is_empty(), "u takes it back");
    keys(&mut app, "C-r");
    assert_eq!(steps(&app).len(), 1);
    // `!!` freezes the slice under the cursor, and `!` then a motion as far as it goes.
    keys(&mut app, "u g g ! ! Enter Enter");
    assert_eq!(steps(&app)[0].range(), region(0, QUARTER));
    keys(&mut app, "u g g ! j Enter Enter");
    assert_eq!(steps(&app)[0].range(), region(0, 2 * QUARTER));
    // Esc leaves the strip with nothing kept.
    keys(&mut app, "u g g ! ! Enter Esc");
    assert!(app.sample_page.freeze.is_none());
    assert!(steps(&app).is_empty());
}

#[test]
fn the_preview_and_the_kept_render_are_the_same_bytes() {
    let (mut app, _realtime) = on_page();
    keys(&mut app, "j V !");
    typed(&mut app, "reverb");
    keys(&mut app, "Enter");
    let strip = app.sample_page.freeze.clone().unwrap();
    assert_eq!(strip.spec.chain[0].kind(), Some(EffectKind::Reverb));
    // `;` asks for the render, which comes in on the render thread.
    keys(&mut app, ";");
    app.services.finish_renders();
    let heard = strip_render(&mut app).expect("the preview is rendered and kept");
    let made = app.services.renderer.rendered;
    keys(&mut app, "Enter");
    assert!(
        !app.services.render_pending(1),
        "kept at once, from the preview's render"
    );
    let entry = app.song().bank.get(1).unwrap().clone();
    let kept = render_bits(&app, &entry).expect("the entry plays its render");
    assert_eq!(heard, kept, "the same bytes");
    app.services.finish_renders();
    assert_eq!(app.services.renderer.rendered, made, "rendered once");
    // Its region went through the reverb, and before it is as it was.
    let dry: Vec<u32> = noise().samples.iter().map(|s| s.to_bits()).collect();
    let quarter = 2 * QUARTER as usize;
    assert_eq!(kept[..quarter], dry[..quarter]);
    assert_ne!(kept[quarter..2 * quarter], dry[quarter..2 * quarter]);
}

#[test]
fn a_preview_asked_for_before_its_render_is_in_plays_once_it_is() {
    let (mut app, _realtime) = on_page();
    keys(&mut app, "j V ! Enter");
    keys(&mut app, ";");
    let waiting = app.sample_page.freeze.as_ref().unwrap().hear_when_in;
    app.services.finish_renders();
    app.tick();
    assert!(
        !app.sample_page.freeze.as_ref().unwrap().hear_when_in,
        "it played once in, having waited: {waiting}"
    );
    assert!(app.sample_page.heard.is_some());
}

#[test]
fn dot_repeats_the_last_freeze_on_a_new_region_with_the_same_chain() {
    let (mut app, _realtime) = on_page();
    keys(&mut app, "j V !");
    typed(&mut app, "reverb");
    keys(&mut app, "Enter");
    // `Reverse` `Sound`, and the tail half a second longer.
    keys(&mut app, "= l +");
    let strip = app.sample_page.freeze.clone().unwrap();
    assert_eq!(strip.spec.reverse, Reverse::Sound);
    assert_eq!(strip.spec.tail_ms, 1500);
    keys(&mut app, "Enter");
    let first = steps(&app)[0].clone();
    // The next slice, from its start.
    keys(&mut app, "j .");
    let made = steps(&app);
    assert_eq!(made.len(), 2, "a second step");
    let Step::Freeze {
        chain,
        range,
        tail_ms,
        reverse,
    } = &made[1]
    else {
        unreachable!("a freeze")
    };
    let Step::Freeze {
        chain: first_chain, ..
    } = &first
    else {
        unreachable!("a freeze")
    };
    assert_eq!(chain, first_chain, "the same chain");
    assert_eq!((*tail_ms, *reverse), (1500, Reverse::Sound));
    assert_eq!(
        *range,
        region(2 * QUARTER, 3 * QUARTER),
        "on the new region"
    );
    keys(&mut app, "u");
    assert_eq!(steps(&app), vec![first], "u takes the repeat back alone");
}

#[test]
fn reverse_effect_swells_the_tail_into_the_region_from_before_it() {
    let (mut app, _realtime) = on_page();
    keys(&mut app, "j V !");
    typed(&mut app, "reverb");
    keys(&mut app, "Enter");
    let reverse = |app: &App| app.sample_page.freeze.as_ref().unwrap().spec.reverse;
    // `=` goes Off, Sound, Effect and stops there, `-` back, and `x` puts it Off.
    keys(&mut app, "=");
    assert_eq!(reverse(&app), Reverse::Sound);
    keys(&mut app, "= =");
    assert_eq!(reverse(&app), Reverse::Effect);
    keys(&mut app, "-");
    assert_eq!(reverse(&app), Reverse::Sound);
    keys(&mut app, "x");
    assert_eq!(reverse(&app), Reverse::Off);
    keys(&mut app, "2 =");
    assert_eq!(reverse(&app), Reverse::Effect);
    let strip = app.sample_page.freeze.as_ref().unwrap();
    assert_eq!(
        strip.field_text(strip.fields()[0]),
        ("Reverse".to_owned(), "Effect".to_owned())
    );
    keys(&mut app, ";");
    app.services.finish_renders();
    // Effect was asked for twice on the way, its first render cancelled when `-` went back:
    // the second is in all the same.
    let heard = strip_render(&mut app).expect("rendered");
    keys(&mut app, "Enter");
    let Step::Freeze { reverse, .. } = &steps(&app)[0] else {
        unreachable!("a freeze")
    };
    assert_eq!(*reverse, Reverse::Effect, "kept with the step");
    let entry = app.song().bank.get(1).unwrap().clone();
    let kept = render_bits(&app, &entry).expect("the entry plays its render");
    assert_eq!(heard, kept, "the same bytes as the preview");
    // The sound keeps its length: the tail, a second, is before the region, over the first
    // slice, cut at the sound's start where it fades in from nothing.
    let dry: Vec<u32> = noise().samples.iter().map(|s| s.to_bits()).collect();
    assert_eq!(kept.len(), dry.len(), "no longer");
    let (start, end) = (2 * QUARTER as usize, 4 * QUARTER as usize);
    assert_eq!(kept[..2], dry[..2], "faded in from nothing");
    assert_ne!(kept[..start], dry[..start], "the swell before the region");
    assert_ne!(
        kept[start..end],
        dry[start..end],
        "the region through the reverb"
    );
    assert_eq!(kept[end..], dry[end..], "after it, as it was");
}

#[test]
fn a_frozen_regions_chain_can_be_changed_later_and_it_unfreezes() {
    let (mut app, _realtime) = on_page();
    keys(&mut app, "j V ! Enter Enter");
    let kept = steps(&app)[0].clone();
    // Off the region, there's nothing to open.
    keys(&mut app, "g g g d");
    assert!(app.sample_page.freeze.is_none());
    assert!(
        app.services.status.contains("Nothing is frozen here"),
        "{}",
        app.services.status
    );
    // On it, its chain opens to change, and Enter keeps the change as one undo step.
    keys(&mut app, "j g d");
    let strip = app.sample_page.freeze.clone().expect("its strip opens");
    assert_eq!(strip.editing, Some(0));
    assert_eq!(strip.step(), kept);
    // Distort's `Amount`, its second setting after `Reverse` and `Tail`, down a jump.
    keys(&mut app, "l l l _");
    keys(&mut app, ";");
    app.services.finish_renders();
    let heard = strip_render(&mut app).unwrap();
    keys(&mut app, "Enter");
    let changed = steps(&app);
    assert_eq!(changed.len(), 1, "changed in its place");
    assert_ne!(changed[0], kept);
    assert_eq!(changed[0].range(), kept.range());
    assert!(!app.services.render_pending(1), "re-rendered for ;");
    let entry = app.song().bank.get(1).unwrap().clone();
    assert_eq!(render_bits(&app, &entry).unwrap(), heard);
    keys(&mut app, "u");
    assert_eq!(steps(&app), vec![kept.clone()], "u takes the change back");
    // `g x` takes it away, and `:unfreeze` on the page the one under the cursor.
    keys(&mut app, "g x");
    assert!(steps(&app).is_empty());
    keys(&mut app, "u");
    assert_eq!(steps(&app), vec![kept]);
    command(&mut app, "unfreeze");
    assert!(steps(&app).is_empty());
}

#[test]
fn the_ruler_shows_frozen_regions_and_the_strip_its_settings() {
    let (mut app, _realtime) = on_page();
    let draw = |app: &App| {
        let backend = ratatui::backend::TestBackend::new(163, 42);
        let mut terminal = ratatui::Terminal::new(backend).unwrap();
        terminal
            .draw(|frame| vt_tui::run::draw_view(frame, frame.area(), app, View::Sample))
            .unwrap();
        terminal.backend().buffer().clone()
    };
    // The ruler is the page's third row, and slice 01 its columns 40 to 80 at the whole
    // sample's zoom, the screen's 41 to 81.
    let ruler_background = |buffer: &ratatui::buffer::Buffer, x: u16| buffer[(x, 2)].bg;
    let before = draw(&app);
    keys(&mut app, "j V ! Enter");
    let open = draw(&app);
    let text: Vec<String> = (0..42)
        .map(|y| (0..163).map(|x| open[(x, y)].symbol()).collect())
        .collect();
    let strip = text
        .iter()
        .find(|line| line.contains("Reverse Off"))
        .expect("the strip's settings");
    assert!(strip.contains("Tail 1000 ms"), "{strip}");
    assert!(strip.contains("Distort"), "{strip}");
    assert!(
        text.iter()
            .any(|line| line.contains("Freeze") && line.contains("through Distort")),
        "the strip's heading"
    );
    keys(&mut app, "Enter");
    let frozen = draw(&app);
    assert_ne!(
        ruler_background(&frozen, 60),
        ruler_background(&before, 60),
        "the frozen region is marked"
    );
    assert_eq!(
        ruler_background(&frozen, 10),
        ruler_background(&before, 10),
        "and nothing else"
    );
    keys(&mut app, "u");
    assert_eq!(
        ruler_background(&draw(&app), 60),
        ruler_background(&before, 60)
    );

    // The effect turned round marks its tail before the region too, where the swell is: a
    // second of it reaches back past the sound's start from slice 01, so to the ruler's first
    // column, and nothing after the region.
    keys(&mut app, "V ! Enter = = Enter");
    let Step::Freeze { reverse, .. } = &steps(&app)[0] else {
        unreachable!("a freeze")
    };
    assert_eq!(*reverse, Reverse::Effect);
    let swelled = draw(&app);
    for x in [1, 10, 60] {
        assert_eq!(
            ruler_background(&swelled, x),
            ruler_background(&frozen, 60),
            "column {x} is marked"
        );
    }
    assert_eq!(
        ruler_background(&swelled, 100),
        ruler_background(&before, 100),
        "after the region it isn't"
    );
}
