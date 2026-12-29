//! How a sampler's voice reads its sample: a span of it, from its start to its end, round a loop
//! forward or back and forth, reversed, with fades, and a short declick wherever it cuts into the
//! sound, so no edge clicks.
//!
//! Places are counted in play order: frames from the file's first, or from its last when it plays
//! reversed. So reversing changes only how a place becomes a frame, and a loop, a fade and an end
//! work the same either way.
//!
//! Under `Play`'s `Tempo`, the song's tempo sets how fast it moves through its loop, so its entry
//! lasts as many steps as it says: the engine tells it the tempo before every run it renders, so
//! a tempo change is heard within a run and nothing adds up to drift. With the `Beats` warp, a
//! clock moves through the loop at that speed instead, and each sound starts as the clock reaches
//! it and plays at its own speed.
//!
//! With the `Stretch` warp, its pitch and its speed are apart: its place moves through the sample
//! at its own speed, or the tempo's under `Tempo`, and the live stretcher's two heads read around
//! that place at the note's pitch (#285).
//!
//! With the `Spectral` warp, they're apart too, and its place moves the same way, but a phase
//! vocoder from the engine's pool stretches the sound, fed by a copy of the reader running ahead
//! of it (#290). With none of the pool's to take, it stretches as `Stretch` does.
//!
//! With warp markers, under `Tempo`, its place, or the `Beats` clock, moves through "even" frames
//! at the tempo's speed rather than through the sound's frames, and the entry's time map turns
//! each even frame into the frame of the sound due then, so each stretch between two markers
//! plays at its own speed and each marker lands on its step, whichever the warp (#290). The map
//! is the entry's, given with each frame, as the percussiveness is, and a loop goes round in
//! even frames too, so nothing drifts.

mod spectral;
mod stretch;

use vt_model::bank::Fill;
use vt_model::constants::DECLICK_FRAMES;
use vt_model::playable::{PercMap, Span};
use vt_model::samples::Frames;
use vt_model::settings::PlayMode;
use vt_model::warp::WarpMap;

pub(crate) use spectral::{Presets, SpectralPool, Ticket};
use stretch::{Ground, Stretcher};

/// The shortest a fade at a cut can be, in frames, so a cut into the sound doesn't click.
const DECLICK: f64 = DECLICK_FRAMES as f64;

/// How long the end of a sound `Beats`' `Bounce` fill reads back and forth over, in seconds, at
/// most: Live's back-and-forth reads a short stretch of the end, as a sustain loop does (#1200).
const BOUNCE_SECONDS: f64 = 0.05;

/// How far into a sound `Beats`' `Tail` fill starts stretching it, as a share of the sound, and
/// at least how many seconds, so its attack plays as it was recorded.
const TAIL_SHARE: f64 = 0.5;
const TAIL_ATTACK_SECONDS: f64 = 0.02;

/// How long before its sound's onset `Beats` starts reading a slice, at most, in seconds, so its
/// attack plays whole and at its own level: on the loops measured for #1207 a hit starts rising
/// up to 2.1 ms before the onset found (0.4 to 0.7 ms at the 90th percentile), and Live's Beats
/// starts its slices 6 to 9 ms early. The slice fades in over the first half of it only, so the
/// last 2.5 ms before the onset, and the attack, play at unity (decision 525).
const PRE_ROLL_SECONDS: f64 = 0.005;
/// The most of the stretch from one onset to the next a pre-roll takes, so a short sound keeps
/// most of itself.
const PRE_ROLL_SHARE: f64 = 0.25;
/// How long a slice `Beats` plays fades out, at most, ending where the next one's pre-roll
/// starts, so it never plays into the next attack: Live's fades over 4 to 9 ms (decision 525).
const BEAT_FADE_SECONDS: f64 = 0.004;

/// What a track's settings make of a span as a note starts: how far into it the note starts and
/// how much of it plays, as shares of the whole, how it plays, and whether `SREV` turned it round
/// from the way its sample plays, so the span is already turned and the shares are counted the
/// way it would have played.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Cut {
    pub start: f64,
    pub length: f64,
    /// Where in what plays a looping note goes back to, as a share of it, the track's `SLP`: its
    /// loop runs from there to the end of what plays. At none, the sample's own loop is the one,
    /// or with none all that plays.
    pub loop_at: f64,
    pub mode: PlayMode,
    pub turned: bool,
    /// Whether the note has ended, so under `Sustain` it's out of its loop (#1246).
    pub let_go: bool,
}

impl Default for Cut {
    fn default() -> Self {
        Self {
            start: 0.0,
            length: 1.0,
            loop_at: 0.0,
            mode: PlayMode::OneShot,
            turned: false,
            let_go: false,
        }
    }
}

/// A loop as it's read, in play order.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Looping {
    start: f64,
    end: f64,
    /// Whether it goes back and forth rather than round.
    ping_pong: bool,
    /// How far the crossfade into its start runs, and whether it runs in from before the start, so
    /// it's over as the loop starts again, or, with no room there, on past the end.
    crossfade: f64,
    before: bool,
    /// Whether it's one cycle of a wave, which joins as it is: it goes round with no crossfade,
    /// and is read through four frames, its end's neighbours its start's (#1243).
    cycle: bool,
}

impl Looping {
    /// Where a forward loop goes back round.
    fn turn(&self) -> f64 {
        if self.before {
            self.end - self.crossfade
        } else {
            self.end
        }
    }
}

/// What a note reads, in play order.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Region {
    /// The whole sample's length, to turn a place in play order into a frame.
    frames: f64,
    reverse: bool,
    start: f64,
    /// One past the last place, after which a note with no loop ends.
    end: f64,
    looping: Option<Looping>,
    /// How far it fades in from the start and out to the end.
    fade_in: f64,
    fade_out: f64,
}

impl Region {
    /// The whole of a sample, as it is, however long it turns out to be.
    const WHOLE: Self = Self {
        frames: 0.0,
        reverse: false,
        start: 0.0,
        end: f64::INFINITY,
        looping: None,
        fade_in: 0.0,
        fade_out: 0.0,
    };

    /// What a cut makes of a span. `Start` and `Length` are shares of the span from where it starts
    /// in play order, so a reversed sample's start is its end. A span `SREV` turned round plays
    /// the part they'd have chosen unturned, from its other end (decision 412). The loop is the
    /// span's own, cut to what plays, or all that plays if it has none, or none is left of it.
    fn new(span: Span, cut: Cut) -> Self {
        let frames = span.frames as f64;
        let (first, last) = if span.reverse {
            (frames - span.end as f64, frames - span.start as f64)
        } else {
            (span.start as f64, span.end as f64)
        };
        let whole = last - first;
        let into = whole * cut.start.clamp(0.0, 1.0);
        let length = whole * cut.length.clamp(0.0, 1.0);
        let (start, end) = if cut.turned {
            let until = (into + length).min(whole);
            (first + (whole - until), first + (whole - into))
        } else {
            let start = first + into;
            (start, (start + length).min(last))
        };
        // An edge where the file has more sound is a cut into it.
        let fade_in = f64::from(span.fade_in);
        let fade_out = f64::from(span.fade_out);
        let looping = match cut.mode {
            // On through is once, over a span the entry has already carried on to its end.
            PlayMode::OneShot | PlayMode::Thru => None,
            // Loop to tempo goes round as a loop does, at the tempo's speed.
            mode => {
                let own = span.loop_.map(|found| {
                    let (start, end) = if span.reverse {
                        (frames - found.end as f64, frames - found.start as f64)
                    } else {
                        (found.start as f64, found.end as f64)
                    };
                    (start, end.min(last), f64::from(found.crossfade))
                });
                let (from, to, crossfade) = match own {
                    // The track's own loop, from its share of what plays to the end of it, in
                    // place of the sample's. `Tempo` keeps the sample's, whose length it's timed
                    // by, and a loop is always two frames at least, so a note goes round.
                    _ if cut.loop_at > 0.0 && mode != PlayMode::Tempo => {
                        let from = start + (end - start) * cut.loop_at.clamp(0.0, 1.0);
                        (from.min(end - 2.0).max(start), end, 0.0)
                    }
                    Some((from, to, crossfade)) if from < to && to > start => {
                        (from, to.min(end), crossfade)
                    }
                    _ => (start, end, 0.0),
                };
                // Stretched, a loop is the stretcher's to join.
                let cycle = span.cycle.filter(|_| plays_cycle(&span, cut));
                // A cycle from a file at another rate than the program's lasts a fraction of a
                // frame more or less than the whole frames its points land on, and goes round at
                // its own length, or each time round it would slip.
                let (from, to) = match cycle {
                    Some(length) if (to - from - length).abs() < 2.0 => {
                        if span.reverse {
                            ((to - length).max(0.0), to)
                        } else {
                            (from, (from + length).min(frames))
                        }
                    }
                    _ => (from, to),
                };
                // Let go under `Sustain`, it plays on out of the loop, if there's sound after
                // it: a loop that reaches the end of what plays goes on round, or the release
                // would have nothing to play.
                let left = mode == PlayMode::Sustain && cut.let_go && !span.stretch;
                if left && to + 1.0 < end {
                    None
                } else {
                    looping(
                        from,
                        to,
                        crossfade,
                        mode == PlayMode::PingPong,
                        cycle.is_some(),
                    )
                }
            }
        };
        Self {
            frames,
            reverse: span.reverse,
            start,
            end,
            looping,
            fade_in: if start > 0.0 {
                fade_in.max(DECLICK)
            } else {
                fade_in
            },
            fade_out: if end < frames {
                fade_out.max(DECLICK)
            } else {
                fade_out
            },
        }
    }

    /// The frame a place in play order is at, which is before the first if it's negative.
    fn frame(&self, place: f64) -> f64 {
        if self.reverse {
            self.frames - 1.0 - place
        } else {
            place
        }
    }
}

/// Whether a note plays a span as one cycle of a wave, an oscillator: the span is a cycle and the
/// note goes round it forwards, `Play` on `Loop`. Played once it's the sound as recorded, back
/// and forth it's twice the wave, stretched its loop is the stretcher's to join, and with a loop
/// of the track's own, `SLP`, it goes round that and not the cycle.
pub(crate) fn plays_cycle(span: &Span, cut: Cut) -> bool {
    let round = matches!(cut.mode, PlayMode::Loop | PlayMode::Sustain);
    span.cycle.is_some() && round && !span.stretch && cut.loop_at <= 0.0
}

/// How much faster than its note a note plays a span, at the program's rate: its tune, and played
/// as a cycle, what makes `C-3` a C.
pub(crate) fn speed_of(span: &Span, cut: Cut, rate: u32) -> f64 {
    if plays_cycle(span, cut) {
        span.speed_at(rate)
    } else {
        span.speed
    }
}

/// A loop from one place to another, with a crossfade of about so many frames, or none if it's
/// too short to loop. The crossfade is at least a declick, and at most half the loop and the room
/// before its start.
fn looping(start: f64, end: f64, crossfade: f64, ping_pong: bool, cycle: bool) -> Option<Looping> {
    if end - start < 2.0 {
        return None;
    }
    if cycle {
        return Some(Looping {
            start,
            end,
            ping_pong,
            crossfade: 0.0,
            before: false,
            cycle,
        });
    }
    let half = (end - start) / 2.0;
    let declick = DECLICK.min(half);
    let (crossfade, before) = if start >= declick {
        (crossfade.max(declick).min(half).min(start), true)
    } else {
        (declick, false)
    };
    Some(Looping {
        start,
        end,
        ping_pong,
        crossfade,
        before,
        cycle,
    })
}

/// The place a forward loop left, read on as it fades out while the loop's start fades in.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Crossing {
    place: f64,
    /// How far it has left to fade, and how far it fades in all.
    left: f64,
    length: f64,
}

/// A note stretched spectrally: the stretcher it has taken from the pool, if it has, and the seed
/// it starts from.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Spectral {
    ticket: Option<Ticket>,
    seed: u64,
}

/// The last frame a note played before its way of reading changed, held as the new way fades in
/// over a declick, so nothing jumps.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Hold {
    frame: [f32; 2],
    left: f64,
}

/// How a note under `Tempo` keeps time.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Tempo {
    /// How many places it moves each frame at the song's tempo, which the engine sets before each
    /// run, or none until it first has.
    rate: Option<f64>,
    /// With the `Beats` warp, the clock its sounds start by.
    clock: Option<Clock>,
}

/// Where the clock `Beats` starts sounds by is in the loop, in play order, and the sound it's in:
/// the place that sound started, and the place the next one starts, where this one ends.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Clock {
    place: f64,
    from: f64,
    until: f64,
}

/// The slice `Beats` reads now, in play order: where it started reading, which is its pre-roll's
/// start when it has one, how far it fades in from there, and whether it started ahead of the
/// clock, in the pre-roll before the clock's next sound, whose onset it is.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Beat {
    start: f64,
    fade_in: f64,
    ahead: bool,
    onset: f64,
}

/// The sound a `Beats` slice plays while the clock is in it: where it starts, where its reading
/// ends, the next sound's pre-roll's start, how long it fades out to there, how many frames until
/// the next slice starts, and whether it reaches its end before then, at the speed it's read. One
/// that doesn't neither fades nor stops: the next slice crosses from it as it starts, or, at the
/// loop's own tempo, its place moving with the clock, reads on from it as it is.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Sound {
    from: f64,
    until: f64,
    fade_out: f64,
    left: f64,
    ends: bool,
}

impl Tempo {
    /// How a note keeps time under a cut, if it does: under `Tempo`, round a loop, for an entry
    /// that says how long it is.
    fn of(span: Span, cut: Cut, region: &Region) -> Option<Self> {
        let looping = region.looping?;
        if cut.mode != PlayMode::Tempo || !span.keeps_tempo() {
            return None;
        }
        Some(Self {
            rate: None,
            clock: span.beats.then_some(Clock {
                place: region.start,
                from: region.start,
                until: looping.end,
            }),
        })
    }
}

/// Where a voice is in its sample, and how it reads on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Reader {
    /// The span it was given, if it was given one, and the cut, to work out again as it changes.
    span: Option<Span>,
    cut: Cut,
    region: Region,
    place: f64,
    /// Whether a ping-pong loop has it going back.
    backwards: bool,
    crossing: Option<Crossing>,
    /// How far it has read since the note started, for its fade in.
    read: f64,
    /// What the fades multiply the sound by now, which never moves faster than a declick.
    edge: f32,
    /// How it keeps time under `Tempo`, if it does.
    tempo: Option<Tempo>,
    /// How far it moved last, and whether it has caught up with the frames of a recording still
    /// to be written, so it fades out before it reaches them.
    moved: f64,
    caught: bool,
    /// Whether, reading a file still decoding, it's at or about to reach frames not decoded yet,
    /// so it's silent until they are, and then comes in where it would be by then (#287).
    waiting: bool,
    /// The live stretcher, while its span's pitch and speed are apart, and the program's rate and
    /// the seed it starts from.
    stretch: Option<Stretcher>,
    rate: u32,
    seed: u64,
    /// The spectral stretcher, while its span asks for one and it hasn't fallen back on the live
    /// stretcher.
    spectral: Option<Spectral>,
    /// The last frame it gave before its fades, and the frame it fades from as its way of reading
    /// changes.
    last: [f32; 2],
    hold: Option<Hold>,
    /// The slice `Beats` reads now.
    beat: Beat,
}

impl Default for Reader {
    fn default() -> Self {
        Self::new(None, Cut::default())
    }
}

impl Reader {
    /// Start reading a span as a cut makes of it, or the whole sample as it is with none.
    pub(crate) fn new(span: Option<Span>, cut: Cut) -> Self {
        let region = span.map_or(Region::WHOLE, |span| Region::new(span, cut));
        let mut reader = Self {
            span,
            cut,
            region,
            place: region.start,
            backwards: false,
            crossing: None,
            read: 0.0,
            edge: 1.0,
            tempo: span.and_then(|span| Tempo::of(span, cut, &region)),
            moved: 0.0,
            caught: false,
            waiting: false,
            stretch: None,
            rate: 48_000,
            seed: 0,
            spectral: None,
            last: [0.0; 2],
            hold: None,
            beat: Beat {
                start: region.start,
                onset: region.start,
                ..Beat::default()
            },
        };
        reader.edge = reader.edge_target();
        reader
    }

    /// Start the live stretcher, if its span's pitch and speed are apart, at the program's rate,
    /// from a seed, so a render repeats.
    pub(crate) fn start_stretch(&mut self, rate: u32, seed: u64) {
        self.rate = rate;
        self.seed = seed;
        match self.span {
            Some(span) if span.spectral => {
                self.spectral = Some(Spectral { ticket: None, seed });
                self.edge = self.edge_target();
            }
            Some(span) if span.stretch => {
                self.stretch = Some(Stretcher::new(self.place, self.backwards, seed, rate));
            }
            _ => {}
        }
    }

    /// The spectral stretcher it holds, if it holds one.
    pub(crate) fn ticket(&self) -> Option<Ticket> {
        self.spectral.and_then(|spectral| spectral.ticket)
    }

    /// A copy of it reading the sound itself, its pitch and speed together and never keeping
    /// time, from where it is: what the spectral stretcher reads ahead through.
    fn feeding(&self) -> Self {
        let mut feed = *self;
        feed.span = self.span.map(|span| Span {
            stretch: false,
            spectral: false,
            ..span
        });
        feed.stretch = None;
        feed.spectral = None;
        feed.tempo = None;
        feed.hold = None;
        feed
    }

    /// Fall back on the live stretcher, from where it is.
    fn fall_back(&mut self) {
        let seed = self
            .spectral
            .take()
            .map_or(self.seed, |spectral| spectral.seed);
        self.stretch = Some(Stretcher::new(self.place, self.backwards, seed, self.rate));
    }

    /// Fade from the last frame it gave into whatever it reads now.
    fn hold_last(&mut self) {
        self.hold = Some(Hold {
            frame: self.last,
            left: DECLICK,
        });
    }

    /// The span it's reading.
    pub(crate) fn span(&self) -> Option<Span> {
        self.span
    }

    /// The frame of its sample it's at, for a playhead: counted from the first, whichever way it
    /// plays.
    pub(crate) fn frame(&self) -> u64 {
        self.region.frame(self.place).max(0.0) as u64
    }

    /// The frame of its sample it keeps time by, which says which stretch between two warp markers
    /// it's in: the `Beats` clock's, or its place's, as a frame, whichever way it plays.
    #[inline]
    pub(crate) fn timing_frame(&self) -> f64 {
        let place = self
            .tempo
            .and_then(|tempo| tempo.clock)
            .map_or(self.place, |clock| clock.place);
        self.region.frame(place)
    }

    /// The note has ended. Under `Sustain` it leaves its loop from where it is and plays on to
    /// the end of what plays, a crossfade under way carrying on; under any other `Play` nothing
    /// changes (#1246).
    pub(crate) fn let_go(&mut self) {
        if self.cut.mode != PlayMode::Sustain || self.cut.let_go || self.stretches() {
            return;
        }
        self.cut.let_go = true;
        if let Some(span) = self.span {
            self.region.looping = Region::new(span, self.cut).looping;
        }
    }

    /// What its track's `Start`, `Length` and `Play` make of its span.
    pub(crate) fn cut(&self) -> Cut {
        self.cut
    }

    /// Whether it plays on past its slice's end, so the span it follows is the one that does.
    pub(crate) fn thru(&self) -> bool {
        self.cut.mode == PlayMode::Thru
    }

    /// Whether `SREV` turned it round, so the span it follows is turned too.
    pub(crate) fn turned(&self) -> bool {
        self.cut.turned
    }

    /// Carry on with a span that's changed, as moving a point does, from the same frame. A note
    /// past its new end fades out, one past its loop goes round with a crossfade, and a reversed
    /// one reads on from where it is, the other way.
    pub(crate) fn respan(&mut self, span: Span) {
        if self.span == Some(span) {
            return;
        }
        let region = Region::new(span, self.cut);
        if region.reverse != self.region.reverse {
            self.place = self.region.frames - 1.0 - self.place;
            if let Some(crossing) = &mut self.crossing {
                crossing.place = self.region.frames - 1.0 - crossing.place;
            }
        }
        let was_spectral = self.span.is_some_and(|span| span.spectral);
        // Leaving `Beats`, as a warp marker's own warp can, the sound goes on from where the clock
        // is, which is where the time is, fading from where the sound it was playing had got to.
        if !span.beats
            && let Some(clock) = self.tempo.and_then(|tempo| tempo.clock)
        {
            if self.place < clock.until && self.edge > 0.0 {
                self.crossing = Some(Crossing {
                    place: self.place,
                    left: DECLICK,
                    length: DECLICK,
                });
            }
            self.place = clock.place;
        }
        // A slice `Beats` started ahead of its clock is only the sound's own once the clock is in
        // it; starting to keep a clock, or stopping, the sound reads on from here as it is.
        if !span.beats || self.tempo.and_then(|tempo| tempo.clock).is_none() {
            self.beat = Beat {
                start: self.place,
                onset: self.place,
                ..Beat::default()
            };
        }
        self.span = Some(span);
        self.region = region;
        // Stretched spectrally, it carries on as it is, through the pool's stretcher or the live
        // one it fell back on; starting to, or stopping, it fades from the last frame it gave.
        if span.spectral {
            if self.spectral.is_none() && !(was_spectral && self.stretch.is_some()) {
                self.seed = vt_model::random::splitmix64_nth(self.seed, 1);
                self.stretch = None;
                self.crossing = None;
                self.spectral = Some(Spectral {
                    ticket: None,
                    seed: self.seed,
                });
                self.hold_last();
            }
        } else if self.spectral.take().is_some() || (was_spectral && self.stretch.is_some()) {
            self.stretch = span
                .stretch
                .then(|| Stretcher::new(self.place, self.backwards, self.seed, self.rate));
            self.hold_last();
        }
        // Its pitch and speed coming apart, the stretcher starts here; coming together again, the
        // sound fades from where the stretcher's head was to where the note is.
        match (span.stretch && !span.spectral, self.stretch) {
            (true, None) => {
                self.seed = vt_model::random::splitmix64_nth(self.seed, 1);
                self.stretch = Some(Stretcher::new(
                    self.place,
                    self.backwards,
                    self.seed,
                    self.rate,
                ));
            }
            (false, Some(stretch)) => {
                self.stretch = None;
                self.crossing = Some(Crossing {
                    place: stretch.place(),
                    left: DECLICK,
                    length: DECLICK,
                });
            }
            _ => {}
        }
        // A new length or warp keeps time from here: a clock, if it now needs one, starts here.
        let rate = self.tempo.and_then(|tempo| tempo.rate);
        let clock = self.tempo.and_then(|tempo| tempo.clock);
        self.tempo = Tempo::of(span, self.cut, &region).map(|tempo| Tempo {
            rate,
            clock: tempo.clock.map(|fresh| {
                let place = clock.map_or(self.place, |clock| clock.place);
                Clock {
                    place,
                    from: clock.map_or(self.place, |clock| clock.from),
                    until: fresh.until,
                }
            }),
        });
    }

    /// Whether the live stretcher reads it, or the spectral one, which falls back on it.
    pub(crate) fn stretches(&self) -> bool {
        self.stretch.is_some() || self.spectral.is_some()
    }

    /// Whether it keeps to the song's tempo, so the engine tells it the tempo before each run.
    pub(crate) fn keeps_time(&self) -> bool {
        self.tempo.is_some()
    }

    /// Keep to the song's tempo for the next run, at this many frames a step at the program's
    /// rate: it moves through its loop so its entry lasts as many steps as it says, or plays its
    /// own tempo at the song's. With `Beats`, `around` says where the clock's sound starts and
    /// where the next does, so this one ends.
    pub(crate) fn keep_time(
        &mut self,
        step: f64,
        rate: u32,
        around: impl FnOnce(&Span, f64) -> (f64, f64),
    ) {
        let (Some(tempo), Some(span)) = (&mut self.tempo, self.span) else {
            return;
        };
        let Some(step_frames) = span.step_frames_at(rate) else {
            return;
        };
        tempo.rate = Some(step_frames / step.max(f64::MIN_POSITIVE));
        let Some(clock) = &mut tempo.clock else {
            return;
        };
        let Some(looping) = self.region.looping else {
            return;
        };
        let (from, until) = around(&span, clock.place);
        // A sound that started since, as one does when the sounds change under the note, starts
        // now.
        if from > clock.from && from <= clock.place {
            let until = until.min(looping.end);
            self.start_beat(from, until);
            return;
        }
        if let Some(clock) = self.tempo.as_mut().and_then(|tempo| tempo.clock.as_mut()) {
            clock.until = until.min(looping.end).max(clock.from);
        }
    }

    /// Start the sound the clock has reached: carry on with it if its slice started ahead of the
    /// clock, in its pre-roll, or otherwise start it from its onset, or as far into it as the clock
    /// has gone, a whole frame, as a slice plays at its own speed; whatever's still sounding fades
    /// into it, as a loop's turn does.
    fn start_beat(&mut self, from: f64, until: f64) {
        let Some(clock) = self.tempo.as_mut().and_then(|tempo| tempo.clock.as_mut()) else {
            return;
        };
        let old = *clock;
        clock.from = from;
        clock.until = until;
        let ahead = std::mem::take(&mut self.beat.ahead);
        if ahead && (self.beat.onset - from).abs() < 0.5 {
            return;
        }
        let place = from + (old.place.max(from) - from).floor();
        let end = (old.until - self.pre_roll(old)).max(old.from);
        let mut fade_in = 0.0;
        // A fill sounding in the gap, or a stretched tail, fades into the new sound from the
        // last frame it gave.
        let bouncing = self.fill() == Fill::Bounce && self.place >= end;
        if bouncing || self.stretch.is_some() {
            self.stretch = None;
            self.crossing = None;
            self.hold_last();
        } else if self.place < old.until && self.edge > 0.0 {
            if (self.place - place).abs() < 0.5 {
                // Read on into it as it is.
                self.beat = Beat {
                    start: self.place,
                    onset: from,
                    ..Beat::default()
                };
                return;
            }
            let length = DECLICK.min((until - from) / 2.0).max(1.0);
            self.crossing = Some(Crossing {
                place: self.place,
                left: length,
                length,
            });
        } else if place <= self.region.start + 0.5 && self.region.fade_in <= 0.0 {
            // From where the note itself starts, it comes in as the note did.
            self.edge = 1.0;
        } else {
            fade_in = DECLICK;
        }
        self.place = place;
        self.beat = Beat {
            start: place,
            fade_in,
            onset: from,
            ahead: false,
        };
    }

    /// Start the clock's next sound ahead of it, in its pre-roll, so its onset is heard as the clock
    /// reaches it: from silence it fades in over the first half of the pre-roll, and over a sound
    /// still playing, as one does where the tempo is faster than the loop's, the two crossfade
    /// over it; one reading on into it as it is, at the loop's own tempo, carries on.
    fn lead_in(&mut self, clock: Clock, pre: f64) {
        let onset = clock.until;
        let start = onset - pre;
        let end = (onset - pre).max(clock.from);
        let mut fade_in = (pre / 2.0).max(1.0);
        let bouncing = self.fill() == Fill::Bounce && self.place >= end;
        if bouncing || self.stretch.is_some() {
            self.stretch = None;
            self.crossing = None;
            self.hold_last();
            fade_in = 0.0;
        } else if self.place < end + 0.5 && self.edge > 0.0 {
            if (self.place - start).abs() < 0.5 {
                self.beat = Beat {
                    start: self.place,
                    fade_in: 0.0,
                    ahead: true,
                    onset,
                };
                return;
            }
            let length = (pre / 2.0).max(1.0);
            self.crossing = Some(Crossing {
                place: self.place,
                left: length,
                length,
            });
            fade_in = 0.0;
        }
        self.place = start;
        self.beat = Beat {
            start,
            fade_in,
            ahead: true,
            onset,
        };
    }

    /// How far before the clock's next sound its slice starts: `PRE_ROLL_SECONDS`, or a share of
    /// the sound before it if that's short, a whole number of frames; none for the loop's start,
    /// which has nothing of the loop before it.
    fn pre_roll(&self, clock: Clock) -> f64 {
        let Some(looping) = self.region.looping else {
            return 0.0;
        };
        if clock.until >= looping.end || clock.until <= clock.from {
            return 0.0;
        }
        (PRE_ROLL_SECONDS * f64::from(self.rate))
            .min((clock.until - clock.from) * PRE_ROLL_SHARE)
            .floor()
            .max(0.0)
    }

    /// The sound the clock is in, as the slice playing it ends, if the slice is that sound's and
    /// not the next one's started ahead.
    fn sound(&self, warp: Option<&WarpMap>, pitch: f64) -> Option<Sound> {
        let clock = self.tempo?.clock?;
        if self.beat.ahead {
            return None;
        }
        let pre = self.pre_roll(clock);
        let until = (clock.until - pre).max(clock.from);
        let pitch = pitch.abs().max(f64::MIN_POSITIVE);
        let to_clock = self.clock_left(clock, warp);
        let left = to_clock.map_or(0.0, |left| (left - pre / pitch).max(0.0));
        let ends = (until - self.place) / pitch < left - 0.5;
        let fade_out = (BEAT_FADE_SECONDS * f64::from(self.rate))
            .min((until - clock.from) / 2.0)
            .max(1.0);
        Some(Sound {
            from: clock.from,
            until,
            fade_out,
            left,
            ends,
        })
    }

    /// What the slice `Beats` plays wants its sound multiplied by here: in over the first half of
    /// its pre-roll, and out to the next one's if it gets there first, unless `Bounce` fills on from
    /// there, which fades itself.
    fn beat_target(&self, sound: Option<Sound>) -> f32 {
        if self.tempo.and_then(|tempo| tempo.clock).is_none() {
            return 1.0;
        }
        let mut gain = 1.0;
        let into = self.place - self.beat.start;
        if self.beat.fade_in > 0.0 && into < self.beat.fade_in {
            gain = (into / self.beat.fade_in).clamp(0.0, 1.0);
        }
        if let Some(sound) = sound.filter(|sound| sound.ends && self.fill() != Fill::Bounce) {
            let left = sound.until - self.place;
            if left <= 0.0 {
                gain = 0.0;
            } else if left < sound.fade_out {
                gain *= left / sound.fade_out;
            }
        }
        gain as f32
    }

    /// Move the clock `Beats` keeps on to its next sound, round its loop, starting the next sound's
    /// slice ahead of it as the clock nears it, by its pre-roll at the pitch it's read at.
    fn follow_beats(&mut self, looping: Looping, warp: Option<&WarpMap>, pitch: f64) {
        let Some(clock) = self.tempo.and_then(|tempo| tempo.clock) else {
            return;
        };
        if clock.place >= looping.end {
            let mut place = self.round_loop(warp, looping, clock.place);
            if place >= looping.end || place < looping.start {
                place = looping.start;
            }
            if let Some(clock) = self.tempo.as_mut().and_then(|tempo| tempo.clock.as_mut()) {
                clock.place = place;
            }
            // Round again, the loop's start starts a sound, until the engine says where it ends.
            self.start_beat(looping.start, looping.end);
        } else if clock.place >= clock.until {
            self.start_beat(clock.until, looping.end);
        } else if !self.beat.ahead {
            let pre = self.pre_roll(clock);
            let due = self
                .clock_left(clock, warp)
                .is_some_and(|left| left * pitch.abs() <= pre);
            if pre >= 1.0 && due {
                self.lead_in(clock, pre);
            }
        }
    }

    /// The next frame, before it moves on, or none once it's past the sample. A loop's turn
    /// comes first, so the frame read is always in the loop.
    #[inline]
    pub(crate) fn next(&mut self, data: Frames<'_>) -> Option<[f32; 2]> {
        self.next_with(data, None, None, 1.0)
    }

    /// The same, with the percussiveness the live stretcher chooses its grains by, if it has it,
    /// the pool the spectral stretcher is taken from, and how fast the voice reads its sound at
    /// the note's pitch, which a stretcher plays at.
    #[inline]
    pub(crate) fn next_with(
        &mut self,
        data: Frames<'_>,
        perc: Option<&PercMap>,
        pool: Option<&mut SpectralPool>,
        pitch: f64,
    ) -> Option<[f32; 2]> {
        self.next_warped(data, perc, pool, pitch, None)
    }

    /// The same, with its entry's time map through its warp markers, if it has one, which it
    /// keeps time by under `Tempo`.
    #[inline]
    #[allow(
        clippy::float_cmp,
        reason = "the edge's ramp lands on its target exactly"
    )]
    pub(crate) fn next_warped(
        &mut self,
        data: Frames<'_>,
        perc: Option<&PercMap>,
        pool: Option<&mut SpectralPool>,
        pitch: f64,
        warp: Option<&WarpMap>,
    ) -> Option<[f32; 2]> {
        let warp = self.warp(warp);
        let clock = self.tempo.and_then(|tempo| tempo.clock);
        if let Some(looping) = self.region.looping {
            match clock {
                Some(_) => self.follow_beats(looping, warp, pitch),
                None if self.stretches() => self.follow_stretched(looping, warp),
                None => self.follow(looping, warp),
            }
        }
        // Between sounds, in the gap one leaves ending before the next is due, it's silent.
        let clock = self.tempo.and_then(|tempo| tempo.clock);
        let sound = self.sound(warp, pitch);
        let decoding = data.decoding();
        if let Some(sound) = sound {
            self.start_tail(sound, pitch);
        }
        let mut frame = match (clock, sound) {
            (Some(_), Some(sound)) if self.place >= sound.until && sound.ends => {
                match self.fill() {
                    Fill::Bounce => self.bounce(data, sound, pitch),
                    Fill::Gap | Fill::Tail => [0.0; 2],
                }
            }
            (Some(_), Some(sound)) if self.stretch.is_some() => self.tail(data, perc, sound),
            (Some(_), _) => self.at(data, self.place).unwrap_or([0.0; 2]),
            (None, _) => match self.at(data, self.place) {
                Some(_) if self.spectral.is_some() => self.spectral(data, perc, pool, pitch, warp),
                Some(_) if self.stretch.is_some() => self.stretched(data, perc),
                Some(frame) => frame,
                // A file still decoding hasn't got here yet: it's silent here, not at its end.
                None if decoding.is_some_and(|length| self.inside(self.place, length)) => [0.0; 2],
                None => return None,
            },
        };
        self.waiting = match decoding {
            Some(length) => self.waits(data, length),
            None => false,
        };
        if self.waiting && decoding.is_some_and(|length| self.missing(data, self.place, length)) {
            // Nothing here to fade from: it comes in with a declick once its frames are in.
            self.edge = 0.0;
        }
        if let Some(hold) = &mut self.hold {
            let left = (hold.left / DECLICK) as f32;
            frame = [
                frame[0] + (hold.frame[0] - frame[0]) * left,
                frame[1] + (hold.frame[1] - frame[1]) * left,
            ];
            hold.left -= 1.0;
            if hold.left <= 0.0 {
                self.hold = None;
            }
        }
        self.last = frame;
        if let Some(crossing) = &mut self.crossing {
            let left = (crossing.left / crossing.length) as f32;
            let old = at(data, &self.region, crossing.place).unwrap_or([0.0; 2]);
            frame = [
                frame[0] + (old[0] - frame[0]) * left,
                frame[1] + (old[1] - frame[1]) * left,
            ];
        }
        if !self.caught && matches!(data, Frames::Growing(_)) {
            self.caught = self.catching_up(data);
        }
        let target = self.edge_target() * self.beat_target(sound);
        if target != self.edge || self.edge != 1.0 {
            let most = (1.0 / DECLICK) as f32;
            self.edge = target.clamp(self.edge - most, self.edge + most);
            frame = [frame[0] * self.edge, frame[1] * self.edge];
        }
        Some(frame)
    }

    /// Move on by so many frames, and say whether there's more to read: a note with no loop ends
    /// once it's past its end and faded out. Keeping to the tempo, it moves at the tempo's speed
    /// instead, or with `Beats`, its clock does, and its sound at the speed it's given. Stretched,
    /// it moves at its own speed, or the tempo's, and the stretcher's heads at the speed given.
    #[inline]
    pub(crate) fn advance(&mut self, by: f64) -> bool {
        self.advance_warped(by, None)
    }

    /// The same, keeping time under `Tempo` through its entry's time map, if it has one: the
    /// place, or the `Beats` clock, moves the tempo's speed in even frames, and so through each
    /// stretch between two markers at that stretch's own speed.
    #[inline]
    pub(crate) fn advance_warped(&mut self, by: f64, warp: Option<&WarpMap>) -> bool {
        let warp = self.warp(warp);
        let pitch = by;
        let mut by = by;
        if self.stretches() {
            by = 1.0;
        }
        if let Some(rate) = self.tempo.and_then(|tempo| tempo.rate) {
            match self.tempo.and_then(|tempo| tempo.clock) {
                Some(clock) => {
                    // A stretched tail moves on so it ends as the next sound's slice starts.
                    if self.stretch.is_some()
                        && let Some(sound) = self.sound(warp, pitch)
                    {
                        by = ((sound.until - self.place) / sound.left.max(1.0))
                            .clamp(0.0, pitch.abs());
                    }
                    let place = match warp {
                        Some(warp) => self.warped_on(warp, clock.place, rate),
                        None => clock.place + rate,
                    };
                    if let Some(clock) = self.tempo.as_mut().and_then(|tempo| tempo.clock.as_mut())
                    {
                        clock.place = place;
                    }
                }
                None => {
                    by = match warp {
                        Some(warp) => {
                            (self.warped_on(warp, self.place, rate) - self.place).max(0.0)
                        }
                        None => rate,
                    };
                }
            }
        }
        if let Some(stretch) = &mut self.stretch {
            stretch.advance(pitch, by);
        }
        if self.backwards {
            self.place -= by;
        } else {
            self.place += by;
        }
        self.read += by;
        self.moved = by;
        if let Some(crossing) = &mut self.crossing {
            crossing.place += by;
            crossing.left -= by;
            if crossing.left <= 0.0 {
                self.crossing = None;
            }
        }
        if self.caught && self.edge <= 0.0 {
            return false;
        }
        self.region.looping.is_some() || self.place < self.region.end || self.edge > 0.0
    }

    /// The time map it keeps time by: its entry's, while it keeps to the tempo, and none otherwise,
    /// as markers only pin a sound to steps under `Tempo`.
    #[inline]
    fn warp<'a>(&self, warp: Option<&'a WarpMap>) -> Option<&'a WarpMap> {
        warp.filter(|_| self.tempo.is_some())
    }

    /// Where a place in play order lands in even frames, rising as the place does whichever way
    /// the sample plays.
    #[inline]
    fn even_of(&self, warp: &WarpMap, place: f64) -> f64 {
        if self.region.reverse {
            -warp.even(self.region.frame(place))
        } else {
            warp.even(place)
        }
    }

    /// The place in play order that lands on an even frame.
    #[inline]
    fn place_of(&self, warp: &WarpMap, even: f64) -> f64 {
        if self.region.reverse {
            self.region.frames - 1.0 - warp.frame(-even)
        } else {
            warp.frame(even)
        }
    }

    /// The place `by` even frames on from a place.
    #[inline]
    fn warped_on(&self, warp: &WarpMap, place: f64, by: f64) -> f64 {
        self.place_of(warp, self.even_of(warp, place) + by)
    }

    /// A place gone round a loop from its end to its start: as many even frames past the start as
    /// it was past the end with a time map, or as many frames without.
    #[inline]
    fn round_loop(&self, warp: Option<&WarpMap>, looping: Looping, place: f64) -> f64 {
        match warp {
            Some(warp) => {
                let length = self.even_of(warp, looping.end) - self.even_of(warp, looping.start);
                self.warped_on(warp, place, -length)
            }
            None => place - (looping.end - looping.start),
        }
    }

    /// How many of the sound's frames it moves for each even frame where it is now, with a time
    /// map: the pace of the stretch it's in, and 1 without one.
    #[inline]
    fn pace(&self, warp: Option<&WarpMap>) -> f64 {
        warp.map_or(1.0, |warp| {
            warp.pace(self.region.frame(self.place), !self.region.reverse)
        })
    }

    /// Whether, a sample still being recorded, it would reach the frames not yet written within a
    /// declick at the speed it's moving, were the writer to stop now. It's then caught, and fades
    /// out over that declick, as it would at a sample's end, so it never stops dead on a frame
    /// that isn't there (#735). Going forward only: played backwards, it reads away from them.
    fn catching_up(&self, data: Frames<'_>) -> bool {
        if self.backwards || self.region.reverse || self.moved <= 0.0 {
            return false;
        }
        let mut ahead = self.place + self.moved * DECLICK + 1.0;
        if let Some(looping) = self.region.looping {
            // Round a loop, it reads no further than the loop's end.
            ahead = ahead.min(looping.end - 1.0);
        }
        if ahead >= self.region.end {
            // The end's own fade has it, if it's written by then.
            ahead = self.region.end - 1.0;
        }
        ahead >= 0.0 && data.pair(ahead as usize).is_none()
    }

    /// Whether a place is a frame of a file this many frames long.
    fn inside(&self, place: f64, length: u64) -> bool {
        let frame = self.region.frame(place);
        frame >= 0.0 && frame < length as f64
    }

    /// Whether a place in a file still decoding is one whose frames aren't in yet.
    fn missing(&self, data: Frames<'_>, place: f64, length: u64) -> bool {
        self.inside(place, length) && data.pair(self.region.frame(place) as usize).is_none()
    }

    /// Whether, reading a file still decoding, it's at frames not decoded yet, or would reach
    /// them within a declick at the speed it's moving, as the Deluge's late start waits for the
    /// clusters it needs. It keeps moving all the while, counting the frames it misses, so it comes
    /// in where it would have been. Reading backwards, it reads towards frames already in.
    fn waits(&self, data: Frames<'_>, length: u64) -> bool {
        if self.missing(data, self.place, length) {
            return true;
        }
        if self.backwards || self.region.reverse {
            return false;
        }
        let mut ahead = self.place + self.moved.max(1.0) * DECLICK + 1.0;
        if let Some(looping) = self.region.looping {
            // Round a loop, it reads no further than the loop's end.
            ahead = ahead.min(looping.end - 1.0);
        }
        ahead = ahead.min(self.region.end - 1.0).min(length as f64 - 1.0);
        self.missing(data, ahead, length)
    }

    /// The frame at a place, or none past the sample.
    #[inline]
    fn at(&self, data: Frames<'_>, place: f64) -> Option<[f32; 2]> {
        at(data, &self.region, place)
    }

    /// The spectral stretcher's frame here, taking one from the pool and starting it here first
    /// if the note has none: falling back on the live stretcher if there's none to take, and
    /// holding its last frame if its stretcher has gone to a newer note, which takes only one
    /// fading out, whose fade takes the frame down.
    fn spectral(
        &mut self,
        data: Frames<'_>,
        perc: Option<&PercMap>,
        pool: Option<&mut SpectralPool>,
        pitch: f64,
        warp: Option<&WarpMap>,
    ) -> [f32; 2] {
        let Some(spectral) = self.spectral else {
            return [0.0; 2];
        };
        let Some(pool) = pool else {
            self.fall_back();
            return self.stretched(data, perc);
        };
        let rate = self.tempo.and_then(|tempo| tempo.rate).unwrap_or(1.0);
        let time = rate * self.pace(warp);
        let quality = self.span.map(|span| span.quality).unwrap_or_default();
        // With a time map, the stretcher is fed what the voice will reach by the time it's heard,
        // through the markers ahead, so each lands on its step.
        let lead = warp.map(|warp| {
            let frames = pool.lookahead(quality, pitch).max(1.0);
            (self.warped_on(warp, self.place, rate * frames) - self.place).max(0.0) / frames
        });
        // A sound from a mono file is stretched as one channel, its two being the same.
        let mono = perc.is_some_and(PercMap::is_mono);
        let ticket = match spectral.ticket {
            Some(ticket) => ticket,
            None => match pool.start(self, data, spectral.seed, pitch, time, lead, quality, mono) {
                Some(ticket) => {
                    self.spectral = Some(Spectral {
                        ticket: Some(ticket),
                        ..spectral
                    });
                    ticket
                }
                None => {
                    self.fall_back();
                    return self.stretched(data, perc);
                }
            },
        };
        pool.next(ticket, data, self.span, pitch, time, lead, self.read)
            .unwrap_or(self.last)
    }

    /// What `Beats` fills a gap with, as its span asks.
    #[inline]
    fn fill(&self) -> Fill {
        self.span.map_or(Fill::Gap, |span| span.fill)
    }

    /// How many frames until the `Beats` clock reaches the next sound, at the tempo, through the
    /// time map if it has one.
    fn clock_left(&self, clock: Clock, warp: Option<&WarpMap>) -> Option<f64> {
        let rate = self.tempo?.rate?;
        let evens = match warp {
            Some(warp) => self.even_of(warp, clock.until) - self.even_of(warp, clock.place),
            None => clock.until - clock.place,
        };
        Some((evens / rate.max(f64::MIN_POSITIVE)).max(0.0))
    }

    /// `Tail`: start stretching the sound `Beats` plays, past its attack, if played on at its own
    /// speed it would end before the next is due, so it ends as that one starts, as ReCycle's
    /// Stretch lengthens a slice's decay. The live stretcher reads it at its pitch from here,
    /// faded in from the last frame read.
    fn start_tail(&mut self, sound: Sound, pitch: f64) {
        if self.fill() != Fill::Tail || self.stretch.is_some() || self.place >= sound.until {
            return;
        }
        if self.place < self.tail_from(sound) {
            return;
        }
        if (sound.until - self.place) / pitch.abs().max(f64::MIN_POSITIVE) + 1.0 >= sound.left {
            return;
        }
        self.seed = vt_model::random::splitmix64_nth(self.seed, 1);
        self.stretch = Some(Stretcher::new(
            self.place,
            self.backwards,
            self.seed,
            self.rate,
        ));
        self.hold_last();
    }

    /// Where in the sound `Beats` plays the `Tail` fill starts stretching it: past its attack.
    fn tail_from(&self, sound: Sound) -> f64 {
        let length = sound.until - sound.from;
        sound.from + (length * TAIL_SHARE).max(TAIL_ATTACK_SECONDS * f64::from(self.rate))
    }

    /// The stretched tail's frame here: the live stretcher's, its grains kept within the tail, so
    /// they neither read its attack again nor on into the next sound.
    fn tail(&mut self, data: Frames<'_>, perc: Option<&PercMap>, sound: Sound) -> [f32; 2] {
        let region = Region {
            start: self.tail_from(sound).min(sound.until),
            end: sound.until.min(self.region.end),
            looping: None,
            ..self.region
        };
        let Some(stretch) = &mut self.stretch else {
            return [0.0; 2];
        };
        if stretch.wants_hop() {
            let ground = Ground {
                data,
                region: &region,
                perc,
                looping: None,
                rate: self.rate,
            };
            stretch.hop(&ground, self.place, self.backwards);
            stretch.keep_before(region.end);
        }
        stretch.read(data, &region)
    }

    /// `Bounce`: the gap after a sound `Beats` plays filled with its last few milliseconds read
    /// back and forth at its pitch, from its end, fading to nothing as the next is due, as Live's
    /// Loop Back-and-Forth with a Transient Envelope.
    fn bounce(&self, data: Frames<'_>, sound: Sound, pitch: f64) -> [f32; 2] {
        let length = ((sound.until - sound.from) / 2.0)
            .min(BOUNCE_SECONDS * f64::from(self.rate))
            .max(1.0);
        let over = self.place - sound.until;
        let round = over.rem_euclid(2.0 * length);
        let back = if round < length {
            round
        } else {
            2.0 * length - round
        };
        let place = (sound.until - back).max(sound.from);
        let frame = at(data, &self.region, place).unwrap_or([0.0; 2]);
        let left = sound.left;
        let gone = over / pitch.abs().max(f64::MIN_POSITIVE);
        let gain = (left / (left + gone).max(1.0)) as f32;
        [frame[0] * gain, frame[1] * gain]
    }

    /// The stretcher's frame here, starting a grain first if one is due.
    fn stretched(&mut self, data: Frames<'_>, perc: Option<&PercMap>) -> [f32; 2] {
        let Some(stretch) = &mut self.stretch else {
            return [0.0; 2];
        };
        if stretch.wants_hop() {
            let ground = Ground {
                data,
                region: &self.region,
                perc,
                looping: self
                    .region
                    .looping
                    .filter(|looping| !looping.ping_pong)
                    .map(|looping| (looping.start, looping.end)),
                rate: self.rate,
            };
            stretch.hop(&ground, self.place, self.backwards);
        }
        stretch.read(data, &self.region)
    }

    /// Go round or turn back at a loop's end, stretched: the place goes round at the loop's end
    /// itself, and the stretcher's grains cross the seam, a grain starting just before the loop's
    /// start to reach it as the place goes round, or a new grain at the start if there's no room
    /// before it.
    ///
    /// Stretched spectrally, only the place goes round: the stretcher's feed goes round on its
    /// own, ahead of it, with the loop's crossfade.
    fn follow_stretched(&mut self, looping: Looping, warp: Option<&WarpMap>) {
        if looping.ping_pong {
            let top = looping.end - 1.0;
            if !self.backwards && self.place > top {
                self.place = (2.0 * top - self.place).max(looping.start);
                self.backwards = true;
                if let Some(stretch) = &mut self.stretch {
                    stretch.went_round(true);
                }
            } else if self.backwards && self.place < looping.start {
                self.place = (2.0 * looping.start - self.place).min(top);
                self.backwards = false;
                if let Some(stretch) = &mut self.stretch {
                    stretch.went_round(true);
                }
            }
            return;
        }
        if self.place >= looping.end {
            self.place = self.round_loop(warp, looping, self.place);
            if self.place >= looping.end || self.place < looping.start {
                self.place = looping.start;
            }
            if let Some(stretch) = &mut self.stretch {
                stretch.went_round(false);
            }
        }
    }

    /// Go round or turn back at a loop's end.
    fn follow(&mut self, looping: Looping, warp: Option<&WarpMap>) {
        if looping.ping_pong {
            let top = looping.end - 1.0;
            if !self.backwards && self.place > top {
                self.place = (2.0 * top - self.place).max(looping.start);
                self.backwards = true;
            } else if self.backwards && self.place < looping.start {
                self.place = (2.0 * looping.start - self.place).min(top);
                self.backwards = false;
            }
            return;
        }
        self.backwards = false;
        if looping.cycle {
            // A cycle joins as it is: round with nothing faded, however many times a frame.
            if self.place >= looping.end {
                let length = looping.end - looping.start;
                self.place = looping.start + (self.place - looping.start) % length;
            }
            return;
        }
        let turn = looping.turn();
        if self.place >= turn {
            let length = if looping.before {
                looping.crossfade
            } else {
                DECLICK.min((looping.end - looping.start) / 2.0)
            };
            self.crossing = Some(Crossing {
                place: self.place,
                left: length,
                length,
            });
            self.place = self.round_loop(warp, looping, self.place);
            // Far past it, as a loop moved under the note leaves it, it starts the loop again.
            if self.place >= turn {
                self.place = looping.start - (looping.end - turn);
            }
        }
    }

    /// What the fades want to multiply the sound by here: in from the note's start, and out to
    /// its end if it has no loop, or none once it's past the end.
    fn edge_target(&self) -> f32 {
        if self.caught || self.waiting {
            return 0.0;
        }
        let region = &self.region;
        let mut edge = 1.0;
        // Stretched spectrally, the fades are in what the stretcher reads, so it fades out only
        // over a declick before the end, as a smear of the sound can reach past it.
        let spectral = self.spectral.is_some();
        let fade_in = if spectral { 0.0 } else { region.fade_in };
        let fade_out = if spectral { DECLICK } else { region.fade_out };
        if self.read < fade_in {
            edge = self.read / fade_in;
        }
        if region.looping.is_none() {
            let left = region.end - self.place;
            if left <= 0.0 {
                edge = 0.0;
            } else if left < fade_out {
                edge *= left / fade_out;
            }
        }
        // A sound `Beats` started fades by its slice, `beat_target`.
        edge as f32
    }
}

/// The frame at a place in a region, between the two either side of it, or none past the sample,
/// or past what's written of one still being recorded. In a cycle's loop it's read through the
/// four round it instead, going round the loop for them.
#[inline]
fn at(data: Frames<'_>, region: &Region, place: f64) -> Option<[f32; 2]> {
    match region.looping {
        Some(looping) if looping.cycle && place >= looping.start && place < looping.end => {
            cycle_at(data, region, looping, place)
        }
        _ => between(data, region, place),
    }
}

/// The frame at a place, on the straight line between the two either side of it.
#[inline]
fn between(data: Frames<'_>, region: &Region, place: f64) -> Option<[f32; 2]> {
    let frame = region.frame(place);
    if frame < 0.0 {
        return None;
    }
    let index = frame as usize;
    let (first, second) = data.pair(index)?;
    let fraction = (frame - index as f64) as f32;
    Some([
        first[0] + (second[0] - first[0]) * fraction,
        first[1] + (second[1] - first[1]) * fraction,
    ])
}

/// The frame at a place in a cycle's loop, on the Catmull-Rom curve through the two frames either
/// side of it and the one beyond each, counted round the loop, so its last frame runs into its
/// first as every other runs into the next. A straight line between two frames dulls a wave played
/// up and leaves a corner at each frame; the curve keeps a cycle of a few hundred frames clean.
#[inline]
fn cycle_at(data: Frames<'_>, region: &Region, looping: Looping, place: f64) -> Option<[f32; 2]> {
    let length = looping.end - looping.start;
    let whole = place.floor();
    let t = (place - whole) as f32;
    let round = |place: f64| {
        let within = (place - looping.start).rem_euclid(length);
        between(data, region, looping.start + within)
    };
    let (a, b, c, d) = (
        round(whole - 1.0)?,
        round(whole)?,
        round(whole + 1.0)?,
        round(whole + 2.0)?,
    );
    let curve = |a: f32, b: f32, c: f32, d: f32| {
        b + 0.5 * t * (c - a + t * (2.0 * a - 5.0 * b + 4.0 * c - d + t * (3.0 * (b - c) + d - a)))
    };
    Some([curve(a[0], b[0], c[0], d[0]), curve(a[1], b[1], c[1], d[1])])
}

#[cfg(test)]
mod tests {
    use super::*;
    use vt_model::growing::Growing;
    use vt_model::playable::LoopSpan;
    use vt_model::sample::SampleData;

    /// A ramp, so each frame says where it is.
    fn ramp(frames: usize) -> SampleData {
        SampleData {
            frames: (0..frames).map(|at| [at as f32, at as f32]).collect(),
        }
    }

    /// Every frame a reader gives, at its own speed, up to a limit.
    fn read(mut reader: Reader, data: &SampleData, most: usize) -> Vec<f32> {
        let mut out = Vec::new();
        while out.len() < most {
            let Some(frame) = reader.next(data.into()) else {
                break;
            };
            out.push(frame[0]);
            if !reader.advance(1.0) {
                break;
            }
        }
        out
    }

    fn span(start: u64, end: u64) -> Span {
        Span {
            start,
            end,
            ..Span::whole(1000)
        }
    }

    #[test]
    fn the_whole_sample_reads_as_it_is() {
        let data = ramp(100);
        let out = read(Reader::default(), &data, 1000);
        assert_eq!(out.len(), 100);
        assert_eq!(out[99], 99.0);
    }

    #[test]
    fn a_span_reads_from_its_start_to_its_end_with_declicks_at_the_cuts() {
        let data = ramp(1000);
        let out = read(
            Reader::new(Some(span(200, 600)), Cut::default()),
            &data,
            2000,
        );
        assert_eq!(out.len(), 401, "its frames, then one faded to nothing");
        assert_eq!(out[0], 0.0, "faded in from nothing");
        assert!((out[200] - 400.0).abs() < 1e-3);
        assert!(out[399] < 600.0 / DECLICK as f32 * 2.0, "faded out");
        assert_eq!(out[400], 0.0);
    }

    #[test]
    fn start_and_length_are_shares_of_the_span() {
        let data = ramp(1000);
        let cut = Cut {
            start: 0.25,
            length: 0.5,
            ..Cut::default()
        };
        let out = read(Reader::new(Some(span(200, 600)), cut), &data, 2000);
        assert_eq!(out.len(), 201, "from 300 to 500");
        assert!((out[100] - 400.0).abs() < 1e-3);
    }

    #[test]
    fn reversed_it_reads_from_its_end_back() {
        let data = ramp(1000);
        let reversed = Span {
            reverse: true,
            ..span(200, 600)
        };
        let out = read(Reader::new(Some(reversed), Cut::default()), &data, 2000);
        assert_eq!(out.len(), 401);
        assert!((out[100] - 499.0).abs() < 1e-3);
    }

    /// A span turned round by `SREV`, as [`Playable::span`](vt_model::playable::Playable::span)
    /// gives it, and a cut that says so.
    fn turned(span: Span, cut: Cut) -> Reader {
        let span = Span {
            reverse: !span.reverse,
            ..span
        };
        Reader::new(
            Some(span),
            Cut {
                turned: true,
                ..cut
            },
        )
    }

    #[test]
    fn turned_round_a_one_shot_is_its_mirror() {
        let data = SampleData {
            frames: wobble(1000),
        };
        // The whole sample cuts into nothing, so the mirror is exact, frame for frame.
        let whole = Span::whole(1000);
        let forward = read_both(
            Reader::new(Some(whole), Cut::default()),
            (&data).into(),
            1.0,
        );
        let mut back = read_both(turned(whole, Cut::default()), (&data).into(), 1.0);
        back.reverse();
        assert_eq!(forward.len(), 1000);
        assert_eq!(forward, back);
        // So is a sample its entry already reverses, turned forward again.
        let reversed = Span {
            reverse: true,
            ..whole
        };
        let mut again = read_both(turned(reversed, Cut::default()), (&data).into(), 1.0);
        again.reverse();
        assert_eq!(
            read_both(
                Reader::new(Some(reversed), Cut::default()),
                (&data).into(),
                1.0
            ),
            again
        );
    }

    #[test]
    fn turned_round_start_and_length_play_the_same_part_back() {
        let data = ramp(1000);
        let cut = Cut {
            start: 0.25,
            length: 0.5,
            ..Cut::default()
        };
        let forward = read(Reader::new(Some(span(200, 600)), cut), &data, 2000);
        let back = read(turned(span(200, 600), cut), &data, 2000);
        assert_eq!(back.len(), forward.len(), "from 499 back to 300");
        // Both cut into the sound at each end, so each fades in and out over a declick; between,
        // they're the same frames the other way round.
        let edge = DECLICK as usize + 1;
        for at in edge..forward.len() - edge {
            assert_eq!(back[at], forward[forward.len() - 2 - at], "{at}");
        }
        assert_eq!(
            back[0], 0.0,
            "the turned start is a cut too, so it fades in"
        );
        assert!((back[100] - 399.0).abs() < 1e-3);
    }

    #[test]
    fn turned_round_a_loop_goes_round_backwards_and_a_ping_pong_starts_down() {
        let data = ramp(1000);
        let looping = Cut {
            mode: PlayMode::Loop,
            ..Cut::default()
        };
        // With no loop of its own, it goes round all that plays, from its end down.
        let out = read(turned(span(200, 600), looping), &data, 2000);
        assert_eq!(out.len(), 2000);
        for at in [1000, 1100, 1300] {
            assert!((out[at] - out[at + 400]).abs() < 1e-3, "{at}");
            assert!(out[at + 1] < out[at], "it's going down at {at}");
        }
        // Its own loop is gone round backwards too, once the note has come down to it.
        let own = Span {
            loop_: Some(LoopSpan {
                start: 300,
                end: 400,
                crossfade: 0,
            }),
            ..span(200, 600)
        };
        let out = read(turned(own, looping), &data, 2000);
        assert!((out[100] - 499.0).abs() < 1e-3, "{}", out[100]);
        for at in [1000, 1020, 1040] {
            assert!((out[at] - out[at + 100]).abs() < 1e-3, "{at}");
            assert!((300.0..400.0).contains(&out[at]), "{}", out[at]);
            assert!(out[at + 1] < out[at], "it's going down at {at}");
        }
        // A ping-pong starts down from the end, turns at the start and comes back up.
        let ping_pong = Cut {
            mode: PlayMode::PingPong,
            ..Cut::default()
        };
        let out = read(turned(span(200, 300), ping_pong), &data, 400);
        assert_eq!(out.len(), 400);
        assert_eq!(out[0], 0.0, "its start cuts into the sound, so it fades in");
        assert!((out[80] - 219.0).abs() < 1e-3, "{}", out[80]);
        let bottom = out[80..]
            .iter()
            .fold(f32::MAX, |bottom, value| bottom.min(*value));
        assert!((bottom - 200.0).abs() < 1e-3, "{bottom}");
        assert!(
            out[150] > 240.0 && out[150] < 260.0,
            "and up again: {}",
            out[150]
        );
    }

    #[test]
    fn a_forward_loop_goes_round_its_own_loop() {
        let data = ramp(1000);
        let looped = Span {
            loop_: Some(LoopSpan {
                start: 300,
                end: 400,
                crossfade: 0,
            }),
            ..span(200, 600)
        };
        let cut = Cut {
            mode: PlayMode::Loop,
            ..Cut::default()
        };
        let out = read(Reader::new(Some(looped), cut), &data, 2000);
        assert_eq!(out.len(), 2000, "it doesn't end");
        // After the first pass, it's in the loop, a hundred frames apart.
        for at in [1000, 1050, 1099] {
            assert!((out[at] - out[at + 100]).abs() < 1e-3, "{at}");
            assert!(
                (300.0 - DECLICK as f32..400.0).contains(&out[at]),
                "{}",
                out[at]
            );
        }
    }

    #[test]
    fn the_tracks_own_loop_runs_from_its_share_of_what_plays_to_its_end() {
        let data = ramp(1000);
        let cut = |loop_at: f64, mode: PlayMode| Cut {
            mode,
            loop_at,
            ..Cut::default()
        };
        // Half way into frames 200 to 600: once through from 200, then round 400 to 600.
        let out = read(
            Reader::new(Some(span(200, 600)), cut(0.5, PlayMode::Loop)),
            &data,
            1500,
        );
        assert_eq!(out.len(), 1500, "it goes round, so it never ends");
        assert!((out[100] - 300.0).abs() < 1e-3, "{}", out[100]);
        let (low, high) = out[450..]
            .iter()
            .fold((f32::MAX, f32::MIN), |(low, high), v| {
                (low.min(*v), high.max(*v))
            });
        assert!(low >= 399.0 && high <= 600.0, "{low} to {high}");
        // It takes the place of the sample's own loop.
        let own = Span {
            loop_: Some(LoopSpan {
                start: 250,
                end: 300,
                crossfade: 0,
            }),
            ..span(200, 600)
        };
        let out = read(
            Reader::new(Some(own), cut(0.5, PlayMode::Loop)),
            &data,
            1500,
        );
        let low = out[450..].iter().fold(f32::MAX, |low, v| low.min(*v));
        assert!(low >= 399.0, "{low}");
        // At none, the sample's own is the one.
        let out = read(
            Reader::new(Some(own), cut(0.0, PlayMode::Loop)),
            &data,
            1500,
        );
        let high = out[450..].iter().fold(f32::MIN, |high, v| high.max(*v));
        assert!(high <= 300.0, "{high}");
        // At the very end it still goes round, a loop of two frames.
        let out = read(
            Reader::new(Some(span(200, 600)), cut(1.0, PlayMode::Loop)),
            &data,
            1500,
        );
        assert_eq!(out.len(), 1500);
        assert!(out[1000..].iter().all(|v| *v >= 597.0), "it holds the end");
        // Once through, it's ignored.
        let out = read(
            Reader::new(Some(span(200, 600)), cut(0.5, PlayMode::OneShot)),
            &data,
            1500,
        );
        assert!(out.len() <= 401, "{}", out.len());
    }

    #[test]
    fn a_ping_pong_goes_back_and_forth() {
        let data = ramp(1000);
        let cut = Cut {
            mode: PlayMode::PingPong,
            ..Cut::default()
        };
        let out = read(Reader::new(Some(span(200, 300)), cut), &data, 400);
        assert_eq!(out.len(), 400);
        let top = out.iter().fold(0.0_f32, |top, value| top.max(*value));
        assert!((top - 299.0).abs() < 1e-3);
        assert!((out[150] - 249.0).abs() < 2.0, "{}", out[150]);
        assert!(out[350] > 240.0 && out[350] < 260.0, "and up again");
    }

    #[test]
    fn an_end_moved_behind_the_note_fades_it_out() {
        let data = ramp(1000);
        let mut reader = Reader::new(Some(span(0, 1000)), Cut::default());
        for _ in 0..500 {
            reader.next((&data).into());
            reader.advance(1.0);
        }
        reader.respan(span(0, 400));
        let out = read(reader, &data, 2000);
        assert_eq!(out.len(), DECLICK as usize, "{out:?}");
        for pair in out.windows(2) {
            assert!(pair[1] <= pair[0] + 1.0, "it only fades");
        }
    }

    /// A sound that isn't a ramp, so interpolating between the wrong frames shows.
    fn wobble(frames: usize) -> Vec<[f32; 2]> {
        (0..frames)
            .map(|at| {
                let at = at as f32;
                [(at * 0.37).sin(), (at * 0.11).cos() * 0.5]
            })
            .collect()
    }

    /// Every frame a reader gives of some frames at a speed, both sides.
    fn read_both(mut reader: Reader, data: Frames<'_>, speed: f64) -> Vec<[f32; 2]> {
        let mut out = Vec::new();
        while let Some(frame) = reader.next(data) {
            out.push(frame);
            if !reader.advance(speed) {
                break;
            }
        }
        out
    }

    #[test]
    fn chunk_boundaries_read_as_one_buffer_with_interpolation_across_them() {
        let frames = wobble(1000);
        let growing = Growing::with_chunks(16, 1000);
        growing.make_room(1000);
        for frame in &frames {
            assert!(growing.push(*frame));
        }
        let whole = SampleData { frames };
        for speed in [1.0, 0.37, 1.73, 0.5] {
            let span = Span::whole(1000);
            let cut = Cut::default();
            let from_one = read_both(Reader::new(Some(span), cut), (&whole).into(), speed);
            let from_chunks = read_both(
                Reader::new(Some(span), cut),
                Frames::Growing(&growing),
                speed,
            );
            assert!(from_one.len() > 500, "at {speed}");
            assert_eq!(from_one, from_chunks, "at {speed}");
        }
        // A file decoded into chunks reads the same, once it's in.
        let decoded = Growing::decoding_in_chunks(16, 1000);
        decoded.extend(&whole.frames);
        for speed in [1.0, 0.37, 1.73] {
            let span = Span::whole(1000);
            let cut = Cut::default();
            let from_one = read_both(Reader::new(Some(span), cut), (&whole).into(), speed);
            let from_chunks = read_both(
                Reader::new(Some(span), cut),
                Frames::Decoding(&decoded),
                speed,
            );
            assert_eq!(from_one, from_chunks, "decoded, at {speed}");
        }
        // Reversed and looped too, which cross the boundaries backwards and round.
        let span = Span {
            reverse: true,
            loop_: Some(LoopSpan {
                start: 100,
                end: 300,
                crossfade: 20,
            }),
            ..Span::whole(1000)
        };
        let cut = Cut {
            mode: PlayMode::PingPong,
            ..Cut::default()
        };
        let mut one = Reader::new(Some(span), cut);
        let mut chunks = Reader::new(Some(span), cut);
        let mut decoding = Reader::new(Some(span), cut);
        for _ in 0..3000 {
            let expected = one.next((&whole).into());
            assert_eq!(expected, chunks.next(Frames::Growing(&growing)));
            assert_eq!(expected, decoding.next(Frames::Decoding(&decoded)));
            one.advance(0.81);
            chunks.advance(0.81);
            decoding.advance(0.81);
        }
    }

    /// A voice that reaches frames still decoding is silent until they're in, keeps counting the
    /// frames it misses, and then comes in with a declick where it would be by then: from there on
    /// it gives the very frames, at the very times, it does with the file whole (#287).
    #[test]
    #[allow(
        clippy::float_cmp,
        reason = "the frames are the very same, bit for bit"
    )]
    fn a_late_voice_comes_in_where_it_would_be_once_its_frames_are_decoded() {
        let frames = wobble(4000);
        let whole = SampleData {
            frames: frames.clone(),
        };
        for (speed, looped) in [(1.0, false), (0.61, false), (1.37, false), (1.0, true)] {
            let span = Span {
                loop_: looped.then_some(LoopSpan {
                    start: 500,
                    end: 3000,
                    crossfade: 64,
                }),
                ..Span::whole(4000)
            };
            let cut = Cut {
                mode: if looped {
                    PlayMode::Loop
                } else {
                    PlayMode::OneShot
                },
                ..Cut::default()
            };
            // Only the start is in as the note starts, and 400 frames come in every 200 heard.
            let decoding = Growing::decoding_in_chunks(16, 4000);
            decoding.extend(&frames[..100]);
            let mut early = Reader::new(Some(span), cut);
            let mut late = Reader::new(Some(span), cut);
            let (mut waited, mut back, mut same) = (0, 0, 0);
            let mut decoded = 100;
            for at in 0..6000 {
                if at % 200 == 199 && decoded < 4000 {
                    let more = (decoded + 400).min(4000);
                    decoding.extend(&frames[decoded..more]);
                    decoded = more;
                }
                let expected = early.next((&whole).into());
                let heard = late.next(Frames::Decoding(&decoding));
                assert_eq!(expected.is_some(), heard.is_some(), "at {at}, {speed}");
                let (Some(expected), Some(heard)) = (expected, heard) else {
                    break;
                };
                if late.edge == early.edge {
                    // In, or both fading at the end: the very frame.
                    assert_eq!(heard, expected, "at {at}, {speed}");
                    same += 1;
                    back += usize::from(waited > 0);
                } else {
                    // Fading out before frames not in yet, silent while it waits, or coming back
                    // in over a declick: the same frame, faded, and silence where it's nothing.
                    assert_eq!(early.edge, 1.0, "at {at}, {speed}");
                    let faded = [expected[0] * late.edge, expected[1] * late.edge];
                    assert_eq!(heard, faded, "at {at}, {speed}");
                    waited += usize::from(late.waiting);
                }
                assert_eq!(early.frame(), late.frame(), "the same place, at {at}");
                early.advance(speed);
                late.advance(speed);
            }
            assert!(
                waited > 0 && back > 1000 && same > back,
                "{waited} {back} at {speed}"
            );
        }
    }

    #[test]
    fn a_sample_still_being_written_reads_only_what_is_written() {
        let frames = wobble(1000);
        let growing = Growing::with_chunks(16, 4000);
        growing.make_room(4000);
        for frame in &frames[..300] {
            growing.push(*frame);
        }
        // Played as long as it can grow, the voice reads up to the last frame written, fading out
        // over the declick before it rather than stopping dead there.
        let reader = Reader::new(Some(Span::whole(growing.capacity())), Cut::default());
        let out = read_both(reader, Frames::Growing(&growing), 1.0);
        let fade = DECLICK as usize + 1;
        assert!(out.len() <= 300 && out.len() >= 300 - fade, "{}", out.len());
        assert_eq!(out[..300 - fade], frames[..300 - fade]);
        let last = out.last().unwrap();
        assert!(last[0].abs() < 0.05 && last[1].abs() < 0.05, "{last:?}");
        // A note playing behind the writer hears each frame once it's written, and never one after.
        let mut reader = Reader::new(Some(Span::whole(growing.capacity())), Cut::default());
        let mut heard = Vec::new();
        for frame in &frames[300..] {
            growing.push(*frame);
            heard.push(reader.next(Frames::Growing(&growing)).unwrap());
            reader.advance(1.0);
        }
        assert_eq!(heard[..], frames[..700]);
    }

    /// A stretched reader over a sound, with its percussiveness, round a loop or once through.
    fn stretched(data: &SampleData, mode: PlayMode) -> (Reader, vt_model::playable::PercMap) {
        let samples: Vec<f32> = data.frames.iter().flatten().copied().collect();
        let decoded = vt_model::sample::Decoded {
            samples,
            channels: 2,
            rate: 48_000,
        };
        let analysis = vt_model::analysis::Analysis::of(vt_model::bank::ContentHash(1), &decoded);
        let span = Span {
            stretch: true,
            ..Span::whole(data.frames.len() as u64)
        };
        let cut = Cut {
            mode,
            ..Cut::default()
        };
        let mut reader = Reader::new(Some(span), cut);
        reader.start_stretch(48_000, 7);
        let perc = vt_model::playable::PercMap {
            analysis: std::sync::Arc::new(analysis),
            to_file: 1.0,
        };
        (reader, perc)
    }

    /// Full-scale noise with clicks, as loud as a sound can be.
    fn harsh(frames: usize) -> SampleData {
        let mut rng = vt_model::random::SplitMix64::new(5);
        SampleData {
            frames: (0..frames)
                .map(|at| {
                    if at % 3001 == 0 {
                        return [1.0, -1.0];
                    }
                    let value = (rng.next_u64() >> 40) as f32 / (1 << 24) as f32 * 2.0 - 1.0;
                    [value, -value]
                })
                .collect(),
        }
    }

    #[test]
    fn stretched_it_never_reads_louder_than_the_sound_and_never_allocates() {
        let data = harsh(48_000);
        for mode in [PlayMode::Loop, PlayMode::PingPong, PlayMode::OneShot] {
            for pitch in [0.5, 0.749, 1.0, 1.498, 2.0, 3.7] {
                let (mut reader, perc) = stretched(&data, mode);
                let (most, count) = crate::rt_guard::forbidden(|| {
                    let mut most = 0.0_f32;
                    for _ in 0..96_000 {
                        let Some(frame) = reader.next_with((&data).into(), Some(&perc), None, 1.0)
                        else {
                            break;
                        };
                        most = most.max(frame[0].abs()).max(frame[1].abs());
                        if !reader.advance(pitch) {
                            break;
                        }
                    }
                    most
                });
                assert_eq!(count, 0, "{mode:?} at {pitch}: allocated");
                assert!(most <= 1.0, "{mode:?} at {pitch}: {most}");
            }
        }
    }

    /// Where a sound's level rises from quiet past half its peak, as frames.
    fn rises(frames: &[[f32; 2]]) -> Vec<usize> {
        let mut found = Vec::new();
        let mut quiet = true;
        let mut level = 0.0_f32;
        for (at, frame) in frames.iter().enumerate() {
            // A peak follower falling by half every 100 frames.
            level = (level * 0.993).max(frame[0].abs());
            if quiet && level > 0.5 {
                found.push(at);
                quiet = false;
            } else if level < 0.1 {
                quiet = true;
            }
        }
        found
    }

    #[test]
    fn stretched_longer_each_hit_is_played_once_and_on_time() {
        // A hit every 6000 frames, each a ringing tone dying away well before the next: played
        // an octave up at its own speed, the stretcher lengthens it to twice its pitch's length.
        const HITS: usize = 8;
        let data = SampleData {
            frames: (0..HITS * 6_000)
                .map(|at| {
                    let since = (at % 6_000) as f32;
                    let value = (-since / 400.0).exp() * (since * 0.2).sin();
                    [value, value]
                })
                .collect(),
        };
        for pitch in [2.0, 1.25, 1.498] {
            let (mut reader, perc) = stretched(&data, PlayMode::OneShot);
            let mut out = Vec::new();
            while let Some(frame) = reader.next_with((&data).into(), Some(&perc), None, 1.0) {
                out.push(frame);
                if !reader.advance(pitch) {
                    break;
                }
            }
            let found = rises(&out);
            assert_eq!(found.len(), HITS, "{pitch}: {found:?}");
            for (hit, at) in found.iter().enumerate() {
                // On time to within a millisecond, as the hit's own rise is.
                let due = hit * 6_000;
                assert!(at.abs_diff(due) < 48, "{pitch}: hit {hit} at {at}");
            }
        }
    }

    #[test]
    fn stretched_silence_stays_silent() {
        let data = SampleData {
            frames: vec![[0.0; 2]; 20_000],
        };
        let (mut reader, perc) = stretched(&data, PlayMode::Loop);
        for _ in 0..60_000 {
            let frame = reader
                .next_with((&data).into(), Some(&perc), None, 1.0)
                .unwrap();
            assert_eq!(frame, [0.0; 2]);
            reader.advance(1.7);
        }
    }

    #[test]
    fn stretched_once_through_it_lasts_its_own_length_at_any_pitch() {
        let data = harsh(30_000);
        for pitch in [0.5, 1.0, 2.0] {
            let (mut reader, perc) = stretched(&data, PlayMode::OneShot);
            let mut frames = 0;
            while reader
                .next_with((&data).into(), Some(&perc), None, 1.0)
                .is_some()
            {
                frames += 1;
                if !reader.advance(pitch) {
                    break;
                }
            }
            assert!((30_000..30_000 + 70).contains(&frames), "{pitch}: {frames}");
        }
    }

    /// A reader stretching a sound spectrally, round a loop or once through.
    fn spectral(data: &SampleData, mode: PlayMode) -> Reader {
        let span = Span {
            stretch: true,
            spectral: true,
            ..Span::whole(data.frames.len() as u64)
        };
        let cut = Cut {
            mode,
            ..Cut::default()
        };
        let mut reader = Reader::new(Some(span), cut);
        reader.start_stretch(48_000, 7);
        reader
    }

    #[test]
    fn spectrally_it_stays_bounded_and_never_allocates() {
        let data = harsh(48_000);
        let mut pool = SpectralPool::new(48_000).unwrap();
        let samples: Vec<f32> = data.frames.iter().map(|frame| frame[0]).collect();
        let one = perc_of(&samples, 1);
        for (mode, perc) in [PlayMode::Loop, PlayMode::PingPong, PlayMode::OneShot]
            .into_iter()
            .flat_map(|mode| [(mode, None), (mode, Some(&one))])
        {
            for pitch in [0.5, 1.0, 1.498, 3.7] {
                pool.keep([]);
                let mut reader = spectral(&data, mode);
                let (most, count) = crate::rt_guard::forbidden(|| {
                    let mut most = 0.0_f32;
                    for _ in 0..96_000 {
                        let Some(frame) =
                            reader.next_with((&data).into(), perc, Some(&mut pool), pitch)
                        else {
                            break;
                        };
                        most = most.max(frame[0].abs()).max(frame[1].abs());
                        if !reader.advance(pitch) {
                            break;
                        }
                    }
                    most
                });
                assert!(reader.ticket().is_some(), "{mode:?} at {pitch}: took one");
                assert_eq!(count, 0, "{mode:?} at {pitch}: allocated");
                assert!(
                    most.is_finite() && most < 4.0,
                    "{mode:?} at {pitch}: {most}"
                );
            }
        }
    }

    /// A file's percussiveness and channels as a voice has them, from a sound of one channel or
    /// two.
    fn perc_of(samples: &[f32], channels: u16) -> PercMap {
        let decoded = vt_model::sample::Decoded {
            samples: samples.to_vec(),
            channels,
            rate: 48_000,
        };
        PercMap {
            analysis: std::sync::Arc::new(vt_model::analysis::Analysis::of(
                vt_model::bank::ContentHash(1),
                &decoded,
            )),
            to_file: 1.0,
        }
    }

    #[test]
    fn a_mono_file_stretches_spectrally_through_one_channel_as_two_would() {
        // A ringing tone with a hit in it, the same in both channels, as a mono file loads.
        let mono: Vec<f32> = (0..30_000)
            .map(|at| {
                let t = at as f32 / 48_000.0;
                let hit = if at % 12_000 < 200 { 0.5 } else { 0.0 };
                0.3 * (t * 2.0 * std::f32::consts::PI * 330.0).sin() + hit
            })
            .collect();
        let data = SampleData {
            frames: mono.iter().map(|value| [*value; 2]).collect(),
        };
        let one = perc_of(&mono, 1);
        let two = perc_of(&data.frames.concat(), 2);
        assert!(one.is_mono() && !two.is_mono());
        let play = |perc: &PercMap| {
            let mut pool = SpectralPool::new(48_000).unwrap();
            let mut reader = spectral(&data, PlayMode::OneShot);
            let mut frames = Vec::new();
            while let Some(frame) =
                reader.next_with((&data).into(), Some(perc), Some(&mut pool), 1.25)
            {
                frames.push(frame);
                if !reader.advance(1.25) || frames.len() > 60_000 {
                    break;
                }
            }
            assert!(reader.ticket().is_some(), "it took a stretcher");
            frames
        };
        let (mono_out, stereo_out) = (play(&one), play(&two));
        assert_eq!(mono_out.len(), stereo_out.len());
        assert!(
            mono_out
                .iter()
                .all(|[left, right]| left.to_bits() == right.to_bits())
        );
        // The library spreads the channels' phases together, so they're near, not the same bits.
        let power =
            |frames: &[[f32; 2]]| frames.iter().map(|f| f64::from(f[0]).powi(2)).sum::<f64>();
        let diff: f64 = mono_out
            .iter()
            .zip(&stereo_out)
            .map(|(a, b)| f64::from(a[0] - b[0]).powi(2))
            .sum();
        let ratio = power(&mono_out) / power(&stereo_out);
        assert!((0.9..1.1).contains(&ratio), "{ratio}");
        assert!(diff < 0.05 * power(&stereo_out), "{diff}");
    }

    #[test]
    fn mono_and_stereo_stretchers_share_the_pools_work() {
        let data = harsh(30_000);
        let samples: Vec<f32> = data.frames.iter().map(|frame| frame[0]).collect();
        let one = perc_of(&samples, 1);
        let mut pool = SpectralPool::new(48_000).unwrap();
        let keep = |pool: &mut SpectralPool, held: &[Reader]| {
            pool.keep(
                held.iter()
                    .filter_map(|reader| Some((reader.ticket()?, false))),
            );
        };
        let start = |pool: &mut SpectralPool, perc: Option<&PercMap>| {
            let mut reader = spectral(&data, PlayMode::Loop);
            reader.next_with((&data).into(), perc, Some(pool), 1.0);
            reader
        };
        // Eight in stereo fill it, and then not even a mono one fits.
        let mut held: Vec<Reader> = Vec::new();
        while held.len() < spectral::VOICES {
            keep(&mut pool, &held);
            held.push(start(&mut pool, None));
            assert!(held.last().unwrap().ticket().is_some());
        }
        keep(&mut pool, &held);
        assert_eq!(pool.taken(), spectral::VOICES);
        assert!(start(&mut pool, Some(&one)).ticket().is_none());
        assert!(start(&mut pool, None).ticket().is_none());
        // Seven in stereo leave room for one mono, as it's less work, but not two.
        held.pop();
        keep(&mut pool, &held);
        let mono = start(&mut pool, Some(&one));
        assert!(mono.ticket().is_some());
        held.push(mono);
        keep(&mut pool, &held);
        assert!(start(&mut pool, Some(&one)).ticket().is_none());
        // Mono alone, as many play as the pool keeps of them.
        held.clear();
        while held.len() < spectral::VOICES {
            keep(&mut pool, &held);
            held.push(start(&mut pool, Some(&one)));
            assert!(held.last().unwrap().ticket().is_some());
        }
    }

    #[test]
    fn spectral_silence_stays_silent() {
        let data = SampleData {
            frames: vec![[0.0; 2]; 20_000],
        };
        let mut pool = SpectralPool::new(48_000).unwrap();
        let mut reader = spectral(&data, PlayMode::Loop);
        for _ in 0..60_000 {
            let frame = reader
                .next_with((&data).into(), None, Some(&mut pool), 1.7)
                .unwrap();
            assert_eq!(frame, [0.0; 2]);
            reader.advance(1.7);
        }
    }

    #[test]
    fn with_no_pool_a_spectral_note_falls_back_on_the_live_stretcher() {
        let data = harsh(30_000);
        let mut reader = spectral(&data, PlayMode::OneShot);
        let mut frames = 0;
        while reader.next_with((&data).into(), None, None, 2.0).is_some() {
            frames += 1;
            if !reader.advance(2.0) {
                break;
            }
        }
        assert!(reader.stretch.is_some() && reader.spectral.is_none());
        assert!((30_000..30_000 + 70).contains(&frames), "{frames}");
    }

    #[test]
    fn a_dearer_preset_lets_fewer_voices_play_and_start_and_one_not_in_the_pool_falls_back() {
        use vt_model::bank::LiveQuality;
        let data = harsh(30_000);
        let at = |quality: LiveQuality| {
            let mut reader = spectral(&data, PlayMode::Loop);
            if let Some(span) = &mut reader.span {
                span.quality = quality;
            }
            reader
        };
        let mut pool = SpectralPool::with_presets(48_000, [true, false, true]).unwrap();
        // `Normal` isn't in this pool, so its note plays through the live stretcher.
        let mut normal = at(LiveQuality::Normal);
        normal.next_with((&data).into(), None, Some(&mut pool), 1.0);
        assert!(normal.ticket().is_none() && normal.stretch.is_some());
        // `High` is twice the work: two start in a run, and four play at once.
        let mut held: Vec<Reader> = Vec::new();
        for run in 0..3 {
            pool.keep(
                held.iter()
                    .filter_map(|reader| Some((reader.ticket()?, false))),
            );
            for _ in 0..3 {
                let mut reader = at(LiveQuality::High);
                reader.next_with((&data).into(), None, Some(&mut pool), 1.0);
                if reader.ticket().is_some() {
                    held.push(reader);
                }
            }
            assert_eq!(held.len(), (2 * (run + 1)).min(4), "run {run}");
        }
        // With four `High` playing, a `Fast` doesn't fit, though `Fast` has stretchers free.
        pool.keep(
            held.iter()
                .filter_map(|reader| Some((reader.ticket()?, false))),
        );
        let mut fast = at(LiveQuality::Fast);
        fast.next_with((&data).into(), None, Some(&mut pool), 1.0);
        assert!(fast.ticket().is_none());
        // With two, it does.
        held.truncate(2);
        pool.keep(
            held.iter()
                .filter_map(|reader| Some((reader.ticket()?, false))),
        );
        let mut fast = at(LiveQuality::Fast);
        fast.next_with((&data).into(), None, Some(&mut pool), 1.0);
        assert!(fast.ticket().is_some());
    }

    #[test]
    fn past_the_pool_or_the_starts_a_run_a_note_falls_back_and_a_fading_one_gives_way() {
        let data = harsh(30_000);
        let mut pool = SpectralPool::new(48_000).unwrap();
        let start = |pool: &mut SpectralPool| {
            let mut reader = spectral(&data, PlayMode::Loop);
            reader.next_with((&data).into(), None, Some(pool), 1.0);
            reader
        };
        // Only so many start in one run.
        let first: Vec<Reader> = (0..spectral::STARTS_A_RUN)
            .map(|_| start(&mut pool))
            .collect();
        assert!(first.iter().all(|reader| reader.ticket().is_some()));
        let late = start(&mut pool);
        assert!(late.ticket().is_none() && late.stretch.is_some());
        // Over runs, the pool fills, and then a note gets one only from a voice fading out.
        let mut held: Vec<Reader> = first;
        while held.len() < spectral::VOICES {
            pool.keep(
                held.iter()
                    .filter_map(|reader| Some((reader.ticket()?, false))),
            );
            held.push(start(&mut pool));
            assert!(held.last().unwrap().ticket().is_some());
        }
        pool.keep(
            held.iter()
                .filter_map(|reader| Some((reader.ticket()?, false))),
        );
        assert!(start(&mut pool).ticket().is_none(), "the pool is full");
        let tickets: Vec<_> = held.iter().filter_map(Reader::ticket).collect();
        pool.keep(
            tickets
                .iter()
                .enumerate()
                .map(|(at, ticket)| (*ticket, at == 3)),
        );
        let newer = start(&mut pool);
        assert!(newer.ticket().is_some(), "it took the fading one's");
        // The fading one holds its last frame for its fade, no longer stretching.
        let mut fading = held[3];
        let last = fading.last;
        assert_eq!(
            fading.next_with((&data).into(), None, Some(&mut pool), 1.0),
            Some(last)
        );
    }
}
