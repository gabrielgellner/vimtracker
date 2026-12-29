# The Mod page, envelopes and LFOs

Each track has six mod slots, `Mod 1` to `Mod 6`, and each slot is a type you choose: an `ADSR`, an
`AHD` or a `Drum` envelope, an `LPG`, an `LFO`, `Steps` or `Track`, in any mix. A new track has
three ADSRs, then three LFOs.

The slots work out in order, so a slot can move only those after it, and never round again.

### The rack

The page is a rack of devices in two columns, as the FX page is a rack of slots:

| Where | Devices |
|---|---|
| Down the left | `Mod 1` to `Mod 3` |
| Down the right | `Mod 4` to `Mod 6` |
| Under them | The accumulator beside the arpeggio |

A return, a group and the master have no notes to move, so their page ends with the slots.

Where the screen has room for fewer than four rows of devices, the page moves by whole rows of them
to keep the cursor's in view.

### A slot's title

A slot's title says what it is and where it goes, so `Mod 4  LFO  Trig  Bi  → Cut` reads as what
it's for.

| In the title | Is |
|---|---|
| `Mod 4` | The slot |
| Its switch | Green while it's in |
| Its type | What the slot is |
| Its mode | A curve, how notes start it, or what it follows |
| Its polarity | `Uni` or `Bi` |
| `→` its `Dest` | Where it goes |

The mode is an envelope's curve, how notes start an LFO, or what Track follows. `---` as the `Dest`
is dim, as it goes nowhere.

Its settings are in two columns of three, and its shape or cycle is in a box on its right. The
device with the cursor has the brighter frame.

### Moving and changing

| Keys | Does |
|---|---|
| `h` `l` | Along a row or the title, and on into the device beside it |
| `j` `k` | Down and up the column, `k` from a first row to the title |
| `{` `}` | Up or down a device in the column, on the same setting |
| `0` `$` | The first or last setting on the row, in the device |
| `gg` `G` | The top or bottom of the column |
| `K` | On the type, choose another; on the mode, polarity or `Dest`, list them |
| `x` | Put back the slot's first type, or on the polarity, the type's |
| `dd` | A setting to nothing, as on the Sound page; not the type or `Rate` |
| `b` | Switch this slot out, to hear without it, or back in |

So `}` goes from `Mod 1` to `Mod 2`, and `3}` from `Mod 4` to the arpeggio.

### Changing a type

`K` on the type lists `ADSR`, `AHD`, `Drum`, `LPG`, `LFO`, `Steps` and `Track`, each with what it
does. Choosing one is one undo step, and the slot keeps its `Dest`, its `Depth` and its switch.

Each slot also keeps every type's own settings, so trying an LFO in `Mod 2` and going back finds its
envelope as it was.

What it moves glides from the old type's to the new one's over 5 ms, so it doesn't click.

`=` and `-` don't change a type, as a type changes what the device is: only `K` does, as only `K`
chooses an effect.

### Switching a slot out

`b` works from any row of a slot, as it does in an FX slot. Switched out, it goes faint, its switch
too, and what it moves glides back to where it would be without it over 5 ms, so it doesn't click.

Its settings stay as they are, and it keeps running underneath, so an LFO comes back in phase and an
envelope where the note has it. It's saved with the song.

A step can't switch one, as a step can an FX slot, but `DEP4 80` on a step takes `Mod 4` to no depth
for its note.

### Polarity

`Uni` moves what a slot reaches one way only, and `Bi` both ways around it. An envelope is `Uni` and
an LFO `Bi` unless you choose: `=` on the polarity flips it.

| Slot | Does |
|---|---|
| An LFO at `Uni` | Goes from nothing to its depth |
| An envelope at `Bi` | Is centred on the setting |

An LFO at `Uni` is for a tremolo that only dips `Vol`, a vibrato that only bends up, or a filter
that only opens.

An envelope at `Bi` is below the setting at rest and above it at full, so on `Pitch` a note can
start above itself and settle below.

A negative `Depth` still flips either. The picture's dotted line shows it: a baseline for `Uni`, a
centre line for `Bi`.

A chosen polarity stays through a type change, and `x` puts back the type's own. A step locks it
with `POL`, as `POL4 00` for one way.

## Envelopes

An `ADSR` slot starts with each note. It draws its shape in a box on its right.
Time is stretched in the drawing, so a short attack still shows, and a stage's
width depends only on its own time. The times are down the left, and the levels
and `Reset` down the right.

| Setting | Value |
|---|---|
| Curve | In the title: `Exp`, `Lin`, `Snap` or `Analog`, how its stages bend |
| Dest | In the title: what it moves, such as `Cut`, or `---` |
| Attack, Decay | Milliseconds, up to 8000 |
| Sustain | The percent it holds at while the note lasts |
| Release | Milliseconds, after the note ends |
| Depth | How far full moves it, in hex. Negative flips it |
| Reset | On, it starts from zero each note; off, it goes on |

### The notes' own shape

The notes' own shape is the first envelope on `Vol`, whichever slot that is, so it has no depth and
shows `--`. A new track's is `Mod 1`.

Make `Mod 1` an LFO and the next envelope on `Vol` shapes the notes instead, or with none, they have
the plain shape a new track's have.

### A new track's notes

A new track's notes rise over 1 ms, decay over 600 ms to a sustain of 100%, release over 50 ms, on
`Exp`, with `Reset` on, as Live's Meld starts.

At full sustain the decay does nothing. Lower `Sustain` and each note falls to it over the decay
rather than dropping there as its attack ends, which is a click: with `Decay` at 0 and `Sustain` at
50%, each note jumps to full for a millisecond and falls by half at once.

Shorten the decay for a pluck.

### The notes' shape switched out

**Switched out**, from the next note, the notes have no shape at all: the sound passes through at
full from its first frame and through its release, and a note ends as its machine settles. It
doesn't hand the job on to a later envelope.

That's for a machine with an envelope of its own, `4-op`, `6-op` or `Acid`, which then shapes its
notes alone and rings out its own release, where the notes' shape would cut it off with its own.

A machine with none, such as `CSaw` or `VA`, starts at full and stops dead as its gate closes, as an
oscillator with no amp would.

A new note, a choke, `KIL` and stopping still fade a sounding note out.

### Mod 2 and Mod 3

`Mod 2` starts on `Cut` with no depth, so raise its depth to open the filter on each note. `Mod 3`
starts on `---`, with `Mod 2`'s decay, ready to be given somewhere to go.

On `Pitch`, depth is in semitones and in hex, so `+0C` is an octave. An envelope's depth can be
locked on a step too: `DEP2` for `Mod 2`.

### A time of 0

A time of 0 is no time: a decay or release of 0 is a step, and so is any envelope's, on `Vol` or
anywhere else, so a pitch or a filter can snap.

What a note's level does is smoothed on its way to the sound, where it falls, over about half a
millisecond, as a VCA's gain is, so a step down to nothing doesn't click.

A rise isn't: an attack of 0 is as sudden as it's set, but for a note that starts under the last
one's fade, below.

### How long a note lasts

A note lasts until the next note on its track, an `OFF`, or its gate closing.

The next note doesn't run the last one's release: it takes over the synth sounding, below, or starts
a voice of its own as the last one fades out over 2.7 ms, as a choke, a `KIL` and stopping fade it.

| Attack | Plays |
|---|---|
| Shorter than that fade | A rise over the fade instead |
| Longer | As it's set, under the last note's fade |

With the shorter attack, the two notes keep their level between them.

So a drum is often a Decay with Sustain at `0%`, and at `Gate` 100% Release only runs on an `OFF`.

To make notes shorter, lower `Gate` in the Play device, give a row a length of its own, or put `OFF`
on a step.

### The curve

The curve is the envelope's mode, after its type in the title, and bends every stage at once:

| Curve | Attack | Decay and release |
|---|---|---|
| `Exp` | Starts slowly | Fast, then slow. The default |
| `Lin` | Straight | Straight |
| `Snap` | Starts slowly | Twice as fast at first, then a long tail |
| `Analog` | Starts fast | A capacitor's fall |

Halfway through a decay to nothing, `Lin` is 6 dB down, `Exp` 18, `Analog` 30 and `Snap` 35, so
`Snap` gives a drum or a pluck a sharper snap for the same time.

`Analog` is how a hardware envelope charges and discharges a capacitor: halfway through its attack
it's nearly two thirds of the way up, so a long one swells in rather than fading up from nothing,
and its falls are true RC curves.

The picture draws the curve it plays.

| Keys | Does |
|---|---|
| `=` `-` | Go through the four |
| `K` | Lists them |
| `x` | Puts back `Exp` |

A step locks it with `CRV`, as `CRV2 01` for `Lin`.

### Without a reset

Without a reset, a note starts the attack from where the envelope is, at the point its curve reaches
that level, so the attack keeps its shape and takes only what's left of its time, and the decay
comes that much sooner.

A fast run of notes or a legato line keeps its punch rather than crawling up from halfway each time.

### From note to note

From note to note, a synth that holds its notes, as `VA` and `CSaw` do, plays the next note on the
voice already sounding, as a mono synth does: its oscillators run on, the pitch moves to the new
note and the envelope starts again.

| The shape's `Reset` | The next note |
|---|---|
| On, as a new track has it | Falls to nothing over a short fade, then attacks |
| Off | Attacks at once from where the level is |

With `Reset` on, the level falls to nothing over a short fade first, two thirds of a millisecond on
a smooth curve, and the attack starts from there. So each note is struck, with a small gap before
it, without a click, and a long attack opens from nothing on every note.

The gap is the fade and the start of the attack: about 1.3 ms of sound a note on `Exp`, which starts
its attack slowly, and 1 ms on the `Analog` curve, whose attack starts fast, the tightest.

With `Reset` off, the attack starts at once from where the level is, as an analog envelope
retriggers, so a run of notes flows into one another with no gap, and a long attack goes on opening
across fast notes.

At full sustain the level is then already at the top, so the same note again sounds as one held
note, as it does on an analog mono synth, and only a new pitch or velocity is heard.

### What Reset acts on

`Reset` only ever acts on a note carried on like that.

A sample, the struck voices, `Kick`, `Snare`, `Hat`, `String`, `Modal`, `Bell` and `Drum`, and
`Bowed`, `Blown` and `Fluted`, whose strike starts their string or bore again from still, start each
note afresh, the last one fading under it, and a fresh note always attacks from nothing, whatever
`Reset` says.

So does a synth's note after the last one has died away, though at `Phase` `Free` its oscillators go
on from where they stopped.

`Acid` carries on as a 303 does, whatever `Reset` says.

The track's `Phase`, on the Sound page's Play device, says whether the oscillators run on through
the change or start again at the bottom of the dip.

### Mono and Legato

All of this is the track's `Mode` at `Mono`, as a track starts.

At `Legato`, on the same device, a note that arrives while the last one's gate is still open isn't
struck at all: it ties into the note sounding as a `HLD` does, so no envelope starts again and
`Reset` has nothing to act on. Only a note after the gate has closed is struck, by the rules above.
A `RET`'s ratchets are always struck.

At the full `Gate` a new track has, every note's gate is still open when the next comes, so a
`Legato` track ties them all; a lower `Gate`, a row's length or an `OFF` lets the next note strike.

The pitch of a struck note jumps to its own unless the track's `Glide mode` is `Always`, which
glides it there from the note before.

The whole model, with examples, is **How a note plays** in the manual's chapter **How a track
plays**.

### A pluck

A pluck, `Sustain` at `0%` with a short `Decay`, has died away before the next note, so each note
starts from silence.

A 1 ms attack with a short decay on a bright wave such as a saw is a click by its nature: the wave
arrives at nearly full at once. An `Attack` of 2 or 3 ms, a `Decay` of 40 ms or more, or the
`Analog` curve softens it.

## AHD envelopes

An `AHD` slot rises to full over its `Attack`, holds there, then falls to nothing over its `Decay`,
for a drum's punch or a pluck that doesn't care how long the note is.

It has the same curve, `Reset` and `Depth` as an ADSR, and its shape is drawn the same way, with the
hold a stage of its own between two dotted lines. Its times are down the left, and its depth and
reset down the right.

| Setting | Value |
|---|---|
| Curve | In the title: `Exp`, `Lin`, `Snap` or `Analog` |
| Attack, Decay | Milliseconds, up to 8000 |
| Hold | Milliseconds, up to 2000, or `Note` |
| Depth | How far full moves it, in hex. Negative flips it |
| Reset | On, it starts from zero each note; off, it goes on |

A new AHD holds for 30 ms, with a 1 ms attack and a 200 ms decay.

### A timed hold

A timed hold plays through whatever the note's length: it holds for its time, then decays, even if
the note ended first or goes on long after, as the M8's AHD does. On `Vol`, shaping the notes, it
ends each note when its decay ends.

### Holding for the note

`Note` lasts as long as the note does, then decays from its end, as the Digitakt's `HOLD NOTE` does.

It's below `0 ms`: `-` from `0 ms` goes to it, and `=` comes back. Typing `note` sets it too, and a
number sets a time.

## Drum envelopes

A `Drum` slot is the M8's drum envelope, for a kick's or a tom's pitch: each note strikes it at
full, it falls steeply to its `Body` over its `Peak`, the click's sweep, then decays from there to
nothing over its `Decay`, the note's drop.

It's a one-shot, whatever the note's length, and on `Vol`, shaping the notes, it ends each note when
its decay ends.

Its peak, body and decay are down the left, and its depth and ratchet down the right. It has no
`Reset`, as it always strikes from full.

| Setting | Value |
|---|---|
| Curve | In the title: how its body's decay bends |
| Peak | Milliseconds, the strike's fall from full to the body |
| Body | The percent the peak falls to, where the decay starts |
| Decay | Milliseconds, the body's fall to nothing |
| Depth | How far full moves it, in hex. Negative flips it |
| Ratchet | How many times the peak strikes before the body, 1 to 8 |

A new drum envelope has a 10 ms peak onto a body of 40% and a 300 ms decay, with one strike: on
`Pitch` with a `Depth` of about `+18`, a kick's drop.

The peak's fall is always steep, whatever the curve.

### Ratchet

Ratchet strikes the peak again: with `3`, it falls three times from full, a `Peak` apart, then the
body decays from the third.

A low `Body`, a `Peak` of about 10 ms and a long `Decay` make an 808's clap from noise; `2` makes a
flam.

## Low-pass gates

An `LPG` slot is a low-pass gate's vactrol, after Mutable Instruments' Plaits: each note pings it,
it rises over its `Attack`, then falls, fast at first and slower as it nears silence, over its
`Decay`.

As it falls it also closes the track's filter, by its `Colour`, so one slot both fades a note and
dulls it as it dies, for plucks, drums and the bongo sounds a West Coast synth makes.

It's a one-shot, and on `Vol`, shaping the notes, it ends each note when its fall lands. It has no
curve, as the vactrol's fall is the point of it, so its title has no mode: `LPG  Uni  → Vol`.

| Setting | Value |
|---|---|
| Attack | Milliseconds, a straight rise |
| Decay | Milliseconds, the time to fall 60 dB |
| Colour | How far it closes the filter at silence, in hex |
| Depth | How far full moves it, in hex. Negative flips it |
| Reset | On, it starts from zero each note; off, it goes on |

A new gate has a 1 ms attack, a 400 ms decay and a `Colour` of `C0`.

### Colour

Colour is in `Cut`'s own steps: with the track at `Cut 80`, `Colour 40` takes the filter down to
`40` as the note dies, and `00` leaves the filter alone.

The filter follows the vactrol's brightness, which falls much faster than its level, as Plaits'
does, so even a long decay darkens early.

It adds to the track's `Cut` and whatever else moves it, whatever the slot's `Dest` and `Depth`, and
works only while the slot goes somewhere: one on `---` does nothing.

## LFOs

An `LFO` slot moves around the current value, so `CUT40` on a step moves the centre and the LFO
carries on around it.

It draws one cycle of its wave in a box on its right, starting from its `Phase`, upside down for a
negative `Depth`, with a dot riding it where the LFO is now. `Random` and `Smooth` draw only a
centre line, as their values aren't known ahead, and `Lorenz` and `Rössler` draw themselves, below.

| Setting | Value |
|---|---|
| Mode | In the title: how notes start it, below |
| Dest | In the title: what it moves, such as `Cut`, or `---` |
| Shape | `Sine` `Tri` `Saw` `Ramp` `Square` `Random` `Smooth` `Lorenz` `Rössler` |
| Rate | The length of one cycle. `=` and `+` are always faster |
| Depth | How far it swings each way, in hex. Negative flips it |
| Phase | Where in the cycle it starts, in degrees |
| Fade | `Off`, or how long it fades in (`+`) or out (`-`) after each note |
| Deform | How its wave bends, in hex from `-FF` to `+FF` |

An LFO's `Shape`, `Rate` and `Depth` are down its left, and its `Phase`, `Fade` and `Deform` down
its right.

With `Cut 80` and `Depth +40`, the filter moves between `40` and `C0`.

### Shapes

| Shape | Does |
|---|---|
| `Saw` | Falls |
| `Ramp` | Rises |
| `Random` | Picks a new value each cycle |
| `Smooth` | Glides through one after another, never stopping at any |

`Smooth` suits a slow drift on `Cut`.

### An LFO's mode

The mode is the Digitakt's five, in the title:

| Mode | Does |
|---|---|
| `Free` | Runs from the song's position, whatever the notes do |
| `Trig` | Each note starts it again at its `Phase` |
| `Hold` | Runs free, and each note holds where it is until the next |
| `One` | Each note plays one cycle, then it stays where it ended |
| `Half` | The same, for half a cycle |

`Hold` is a sample and hold of the wave. `One` is like an envelope, and `Half`
makes a rise and fall from `Tri`, or a single sweep from `Saw`.

`Random` in `Hold` gives each note a new value, and `One` or `Half` on `Cut` is a shaped sweep a
note long.

`Half` draws its half cycle, then a flat line where it stays, and the dot of a held or ended LFO
sits where it holds.

Before a track's first note, `Hold` holds where its wave starts, and `One` and `Half` are already at
their end.

### Fade

Fade fades the LFO in or out over a note division or bars after each note, from `1/64` to `16 bars`:
`+1 bar` brings it in from nothing over a bar, and `-1 bar` takes it out to nothing.

| Keys | Does |
|---|---|
| `=` | From the longest fade out, through `Off`, to the longest fade in |
| `+` `_` | Skip the dotted and triplet lengths |
| `K` | Lists them all |
| `i` | Types one, like `+1/4` or `-2 bars` |

It counts from the track's last note in every mode, so in `Free` only the fade starts again, not the
wave. Before a track's first note, a fade in is done and a fade out is over.

### Deform

Deform bends `Sine`, `Tri`, `Saw` and `Ramp` between their peaks, which stay where they are.

| `Deform` | The wave |
|---|---|
| Raised | Bulges up and spends longer high, as a log curve does |
| Lowered | Sags and spends longer low, as an exp curve |

On `Square` it's the width: `+80` is high for three quarters of the cycle, `-80` for a quarter. The
random shapes have nothing to bend.

The picture draws the bent wave. A step locks it with `DFM`, as `DFM4 C0`, where `80` is none.

### Lorenz and Rössler

Lorenz and Rössler are strange attractors: a point that goes round and round without ever retracing
its path, so the LFO moves smoothly but never quite repeats, a drift for `Cut` or `Pan`, or a
wandering tune on `Pitch in scale`.

A cycle of its `Rate` is about one turn: once round a wing of Lorenz's butterfly, which it circles a
few times before it flips to the other, or once round Rössler's loop, a wave that swells and
shrinks.

**Deform** on them is what makes them chaotic, Lorenz's ρ and Rössler's c.

At `00` each is the textbook attractor.

Lowered, Lorenz lingers a little longer on each wing, and Rössler calms through loops of four and
two turns to a plain loop at `-FF`. Raised, both get wilder, and Lorenz at the top settles into a
figure of eight.

**Phase** on an attractor is `Axis`, as it has no cycle to start part way through: it picks which of
its three axes you hear, and blends the two either side between them. `+` and `_` go from one axis
to the next.

| `Axis` | Hears |
|---|---|
| 0° | `x` |
| 120° | `y` |
| 240° | `z` |

Lorenz's `x` and `y` swing from side to side as it flips wings, and its `z` rises and falls once a
turn. Rössler's `x` and `y` are its loop, a quarter turn apart, and its `z` is a spike once a turn.

The picture is the attractor seen side on, the axis you hear up it and the next one round across it,
with the dot riding it where the LFO is.

**Where it starts.** Each starts from a point the song's seed picks, its own for each track and
slot, so a render repeats.

| Mode | An attractor |
|---|---|
| `Free` | Starts at the top of the song |
| `Trig`, `One` and `Half` | Starts from the same point at each note |
| `Hold` | Holds where it is at each note |

In `Free`, playing from anywhere else starts it from that point where you play from, rather than
where playing from the top would have taken it. In `Trig`, `One` and `Half`, each note plays the
same chaotic phrase.

A rate moved by a macro or another LFO speeds it up or slows it down from where it is.

### Typing a rate

| Type this as a rate | For |
|---|---|
| `1/4` `1/8d` `1/16t` | A note division, dotted or triplet |
| `2 bars` | Whole bars |
| `7st` | A number of steps, to slide against the bar |
| `2.5hz` | Free of the tempo, from `0.01hz` to `100hz` |

A large step is `10` in hex, or 90° of phase. On a rate it skips
dotted and triplet divisions, moves 4 steps, or doubles or halves the hertz.

| Keys | Does |
|---|---|
| `i` on the mode, Dest or Shape | Opens the list too |
| `K` on Rate | Lists the note divisions and bars |
| `i` on Rate | Is for anything else, like `7st` or `2.5hz` |
| `K` on Fade | Lists every fade, out, `Off` and in |

### Reaching other slots

A slot's `Dest` lists the depth, phase and deform of every slot after it, as `M5 Depth`, `M5 Phase`
and `M5 Deform`, so `Mod 4` can bring in `Mod 5`'s depth, and an envelope in `Mod 2` can bring in an
LFO's depth, or a later envelope's, with each note.

It only goes one way, so `Mod 6` can't reach any other.

### Moving the rate

A later slot's `Dest` lists an LFO's `Rate` too, as `M5 Rate`, and `M` on it puts it on a macro, so
an LFO can speed another up and slow it down, or a macro can.

The LFO speeds up or slows down from where it is in its wave, with no jump, as Vital's and Surge's
do.

Up the macro or the modulation is faster, in the rate's own kind:

| The rate is | It moves |
|---|---|
| A note division | Through the divisions and bars `=` goes through |
| Steps | From `4096st` to `1st`, evenly |
| Hertz | From `0.01hz` to `100hz`, evenly |

A note division steps from `64 bars` to `1/64`.

It counts by the song's ticks, so a synced LFO never drifts against the bar, however long the song.

An LFO counts where it is from where it was at each change of its rate. Playing from the top, and
each note that starts it, start it again where the song's position puts it at the rate it has then,
so an LFO whose rate never moves is always exactly there, from anywhere in the song.

Once its rate has moved, playing from the middle of the song puts it close to, but not exactly,
where playing up to there would: a render from the top is exact.

## When an LFO restarts

Playing from the top restarts every LFO. A `:reset` doesn't, since that is about where the tracks
are.

To follow the steps, set its mode to `Trig`, `One` or `Half`, or `Hold` to take one value from it at
each note.

While stopped, a track sits at its held values, so `;` hears those. Pausing freezes the LFO.

### Swings in dB

`Vol`, `Send A` and `Send B` swing in dB, on the level scale in **Phrases and
chains**, so `Depth +40` on `Vol` is 16 dB each way. They stop at `F8`, which
is 6 dB above where `VOL` starts, so a deep swing stays even if you lower `VOL`
on a step.

## Steps

A `Steps` slot plays up to 16 values in turn, a short sequence for any setting it reaches, as the
M8's tables and Bitwig's Steps do.

Its values are a row of thin bars in the box on its right, up from the middle for a value above `00`
and down for one below, with the step playing lit.

A new Steps slot has 8 steps of `00` at a `1/16`, started by each note, and choosing `Steps` for a
slot with no depth gives it `+FF`, so its values are heard as written.

| Setting | Value |
|---|---|
| Mode | In the title: `Trig`, `Free` or `Note`, below |
| Loop | In the title: what it does at its end, below |
| From | In the title, the loop's number: the step it loops from, below |
| Jump | In the title: the chance each step is any step, `0%` to `100%` |
| Spread | In the title: how far `Mutate`'s draws stray, `0%` to `100%`, below |
| Bias | In the title: which way they lean, `-100` to `+100` |
| Dest | In the title: what it moves, such as `Pitch`, or `---` |
| Rate | How long each step lasts: `Tick`, `1/64` to `1 bar`, or `Pass` |
| Length | How many steps it plays, from 1 to 16 |
| Depth | How far, in hex: at `+FF` the values are heard as written |
| Start | The step each note starts it at |
| Mutate | The chance each value is drawn again as it comes round, `0%` to `100%` |
| Smooth | How it goes from step to step, in hex from `-FF` to `+FF` |

`K` on the mode, the loop or the rate lists them.

### Steps' mode

| Mode | Does |
|---|---|
| `Trig` | Starts it at its `Start` with each note, and waits for the first |
| `Free` | Runs from the song's position, as an LFO in `Free` does |
| `Note` | Moves on one step with each note, so its `Rate` shows `--` |

A negative `Depth` turns the values over.

### Its values

Its values are in its units at a depth of `+FF`, so `+07` on `Pitch` is seven semitones up and `+10`
on `Cut` is `10` above the track's cutoff.

`l` from the grid goes into the box, on the first step, and the cursor is a `▲` under it:

| Keys | Does |
|---|---|
| `h` `l` | Across the steps, with counts. `h` from the first goes back to the grid |
| `0` `$` | The first or last step |
| `=` `-` | Up or down by one |
| `+` `_` | Up or down an octave, `0C` |
| `i` | Type a value, signed hex such as `-0C`, or a list, `0C 00 -07` |
| `x` | Back to `00` |

A list typed with `i` fills a step each from the cursor's, as one undo step, so a figure goes in
at once, and takes `Length` out to the last value typed where it stopped short of it. Steps past
the `Length` keep their values and aren't drawn, so shortening and lengthening it finds them
again.

### Mutate

Mutate is the Turing Machine's knob: each time a step comes round, it's drawn again with that
chance, anywhere within the slot's `Depth`, and keeps what it drew until it's drawn again. `100%`
draws a new one each time, and below that the loop drifts.

The box shows what's heard: a step drawn is drawn at its drawn value, in the colour of a fader the
steps drive, and on it the status line reads, say, `+3A drawn; +10 written`.

It draws from the project's seed, so a render repeats.

In `Trig` each note starts the steps again, so each note draws again, even one shorter than a step;
a `Legato` tie doesn't start them, so it draws nothing.

### Locking

At `0%` the loop is locked, as the module's knob fully right locks it: nothing is drawn again, and
what was drawn plays on, every time round.

From the top, nothing is drawn, so `0%` from a stop plays the values as written, and with `Mutate`
up a play from the top draws the same drift again.

`x` on `Mutate` is `0%`, so it locks too.

### An edit wins

Changing a drawn step's value with `=`, `-`, `+`, `_`, `i` or `x` is heard at once as written, and
it drifts again only if `Mutate` draws it again.

### Keeping a drift

A lock lasts until the song plays from the top. To keep the loop in the song, `Space g a` on the
slot writes the values it drew in as its values, in one undo step, so it plays the same in a render;
nothing's drawn after it.

Mutate up, listen, Mutate down to lock, `Space g a` to keep.

`u` gives back the values as they were, though not the lock: the draws aren't in the song, so you
hear the values as written until `Mutate` draws again.

Steps it hasn't drawn keep their own, and so do those past the `Length`.

### Jump

Jump is the other half of Marbles' Déjà vu knob, past noon: each time it moves on, it goes to any of
its `Length` steps with that chance, rather than the next one its `Loop` walks to, and then walks on
from where it would have been.

| `Jump` | Plays |
|---|---|
| `0%` | Walks as the loop says |
| `100%` | A step at random every time, in any mode |

A jump plays the step as it's heard, so with `Mutate` locked at `0%` it replays the drawn values out
of order. The step it jumps to is lit in the box.

It's rolled from the project's seed, so a render repeats, and like `Mutate` a macro or a patch holds
it.

### Spread and Bias

**Spread** and **Bias** shape what `Mutate` draws, as Marbles' X section's knobs shape its random
voltages.

| `Spread` | The draws |
|---|---|
| `50%` | Every value as likely, as `Mutate` always has |
| Below it | Gather in a bell round the middle |
| `0%` | The middle alone |
| Above it | Spread out to the ends |
| `100%` | Only `-FF` and `+FF` |

`50%` is where a new slot starts. Below it the bell is narrower as it goes down, until `0%` draws
the middle alone; above it they spread out until `100%`.

`Bias` leans them: `+50` puts the bell's middle three quarters of the way up, and at `100%` the high
end comes up three times in four.

They're a `Random` fill's `Spread` and `Bias`, the same curve.

With `Mutate` locked, the drawn loop keeps the shape it was drawn with, so drift a loop narrow, lock
it, and it stays narrow. Like `Mutate`, a macro or a patch holds them.

### Smooth

| `Smooth` | Each step |
|---|---|
| `00` | Steps |
| Up to `+80` | Glides in from the one before over its first part |
| On to `+FF` | The glide becomes a curve through the steps |
| Down to `-80` | Falls to nothing over its last part, a pluck a step |
| Past it | The fall is sharper |

At `+80` the glide is all of the step.

It follows time, so in `Note` mode or at `Pass` the steps are as they are.

### Steps' rate

| `Rate` | Each step lasts |
|---|---|
| `Tick` | A sixth of the track's step, as `DEL` counts |
| `Pass` | Once round the track's chain, counted as `CND` counts passes |

At `Tick` six go by in each step, for a fast burst.

`Pass` moves on once each time round the track's chain, so `00 10 20 30` on `Cut` opens the filter
over four times round and starts again with the chain.

`=` is faster, as an LFO's is.

A later slot's `Dest` lists Steps' `Rate` as `M5 Rate`, and a macro can hold it, as an LFO's: up is
faster, through the divisions from `1 bar` to `1/64`, then `Tick`.

Moved, Steps go on from the step they're on, faster or slower, rather than jumping to another.
`Pass` isn't a speed, so a slot at `Pass` has no `Rate` to move.

### The loop and From

**The loop**, after the mode in the title, and **From**, its number, the step it goes
round from, so `Loop 1` loops all its steps and `Bounce 5` bounces down to the fifth.
`l` from the loop goes on to its number, a stop of its own, which `Space d` calls `From`:

| Loop | Does |
|---|---|
| `Once` | Plays to the end and holds the last |
| `Loop` | Plays once, then loops from `From`, as the M8's `HOP` |
| `Bounce` | Plays once, then back and forth between the end and `From` |
| `Shuffle` | Plays up to `From`, then the rest in a new order each time round |

The steps before `From` are an intro, played once. `Loop` with `From 3` on four steps plays an
attack of two, then holds a shape of the last two; at `From 1`, where a new slot starts, each loops
all its steps.

`Once` has no use for `From`, so its number is dimmed. A `From` past the `Length` goes round from
the last step.

`Shuffle` deals its orders from the project's seed, so a render repeats.

### Moving From

A step locks `From` with `FROM` and the slot's number, `FROM3`, and a macro, a lane or another slot
can move it.

A change waits for the next time round, so a sweep never cuts a lap short:

| Loop | Takes the change |
|---|---|
| `Loop` | Back at `From` |
| `Bounce` | Back at the end |
| `Shuffle` | At its next deal |

In the intro, which doesn't play it, a change is taken at once, and so it is when `Loop` changes, or
a note starts `Trig` steps again.

### Some uses

| Steps | Gives |
|---|---|
| `+0C +07 00` on `Pitch` at `1/32`, `Once` | A flourish on each note |
| Eight cutoffs in `Note` mode | Each note gets the next |
| `+10 -10` on `Pan` in `Free` at `1/16` | A stepped LFO |

### Start

Start is the slot's phase, so a step locks it with `PHS`: its value times the `Length` over 256
picks the step, so `PHS3 80` starts an eight-step run on step 5.

`DEP` locks its depth, as for any slot. A later slot's `Dest` lists it as `M3 Start`.

Steps have no polarity, as their values say which way.

## Track

A `Track` slot follows each note: its pitch, for key tracking, how hard it's played, or a value
rolled for it.

What it follows is its mode, in the title, so `Track  Note  Bi  → Cut` opens the filter for the high
notes and closes it for the low ones.

It takes its value as each note starts and holds it to the next, and before the first note it moves
nothing.

| Setting | Value |
|---|---|
| Source | In the title: `Note`, `Velocity` or `Random`, below |
| Dest | In the title: what it moves, such as `Cut`, or `---` |
| Low | Where its map starts: a note such as `C-1`, or hex |
| High | Where its map ends |
| Depth | How far `High` moves it, in hex. Negative flips it |

### The map

The map is none of the `Depth` at `Low` and all of it at `High`, a straight line between and flat
either side.

Its picture in the box on its right goes across all of the source's values, with a faint line down
at `Low` and at `High`, and a dot where the last note fell.

`Low` above `High` turns it round, so the low notes or the soft ones move it most. The same in both
is a switch: nothing below it, all of it from there up.

### What it follows

| Source | Follows |
|---|---|
| `Note` | The note as it plays, `c_1` to `G-8` |
| `Velocity` | The velocity as it's heard, `00` to `7F` |
| `Random` | A value rolled at each note, `00` to `FF` |

`Note` is after `ACU`, `ARP` and the chain's transpose, and a new slot maps `C-1`
to `C-5`. `Velocity`, the default, is after `VDLT` and the groove. `Random` rolls
from the project's seed.

Each source keeps its own `Low` and `High`, so trying another and coming back finds
them as they were. `Random`'s rolls are the slot's own, so a render repeats and
`CHA` rolls as it did without it.

### Key tracking

`Note` at `Bi` is centred half way between `Low` and `High`: with `C-1` to `C-5`, `C-3` leaves the
setting where it is, and at a `Depth` of `+30` each octave moves `Cut` by `18`, up above `C-3` and
down below it.

At `Uni`, the polarity's own, it rises from the setting: velocity from `00` to `7F` on `Vol` or
`Cut` adds up to the `Depth` for the hardest notes.

### Low and High

| Keys | Does |
|---|---|
| `=` `-` | Move `Low` and `High` by a note or `01` |
| `+` `_` | Move them by an octave or `10` |
| `i` | Types a note, such as `C-3`, or hex |
| `x` | Puts back the source's own |

On the Roto, `Low`, `High`, `Depth` and `Source` are the first four knobs, with the polarity on the
button under `Depth`, and `Dest` on the next page.

## Locking a slot's settings

A step locks a slot's own settings, its times, levels and rates as well as its lists,
as an Elektron box locks its amp envelope's `DEC` or its LFO's `WAVE` on a trig. Each
label ends in the slot's number, and `K` lists each under its slot while the slot's
type has it:

| Lock | Sets | Values |
|---|---|---|
| `EATK2` | An envelope's attack | `00` none, `01` 1 ms to `FF` 8 s |
| `EDEC2` | An envelope's decay, or a drum's | the same times |
| `ESUS2` | An envelope's sustain | `00` none to `64` all |
| `EREL2` | An envelope's release | the same times |
| `BODY2` | A drum's body | `00` none to `64` all |
| `CLR2` | A gate's colour | `00` none to `FF`, in `Cut`'s steps |
| `RATE4` | An LFO's or Steps' rate | faster up the scale |
| `LEN3` | Steps' length | `00` one step to `0F` sixteen |
| `MUT3` | Steps' mutate | `00` none to `64` every value |
| `SMTH3` | Steps' smooth | `80` steps, up glides |
| `JMP3` | Steps' jump | `00` none to `64` every step |
| `SPR3` | Steps' spread | `32` even, `64` the ends |
| `BIAS3` | Steps' bias | `80` none, up high |

An envelope's are `E` before Elektron's names, as `4-op`'s operators have `ATK1` to `REL4` of their
own.

A lock on a note's row is that note's from its first frame: `EDEC1 20` on one row and none on the
next gives a short note then the slot's own, as a Digitakt's per-trig decay does, and the slot
shaping the notes takes it too.

A rate locked on a note's row runs from there. A `MAC` lock on a macro holding one of them is as
exact.

### The lists and the odd times

| Lock | Sets | Values |
|---|---|---|
| `SHP4` | An LFO's shape | `00` Sine, `01` Tri ... `07` Lorenz, `08` Rössler |
| `LMOD4` | An LFO's mode | `00` Free, `01` Trig, `02` Hold, `03` One, `04` Half |
| `FADE4` | An LFO's fade | `16` Off, `00` out over 16 bars, `2C` in over 16 |
| `SMOD3` | Steps' mode | `00` Trig, `01` Free, `02` Note |
| `LOOP3` | Steps' loop | `00` Once, `01` Loop, `02` Bounce, `03` Shuffle |
| `FROM3` | Steps' from | `00` from the first step to `0F` the sixteenth |
| `CRV2` | An envelope's curve | `00` Exp, `01` Lin, `02` Snap, `03` Analog |
| `HOLD2` | An AHD's hold | `00` none, `01` 1 ms to `FE` 2 s, `FF` the note |
| `PEAK2` | A drum's peak | `00` none, `01` 1 ms to `FF` 8 s, as a time |
| `RTCH2` | A drum's strikes | `00` one up to `07` eight |

A lock is heard from its row to the track's next note, as any lock is, so one on a
note's row is that note's, and on an empty row it changes the slot from there.

### What a swap keeps

The slot carries on from where it is, and only what it plays changes.

**A shape** swaps the wave at the place in its cycle the LFO has reached, as its phase runs on
whatever its wave, so `SHP4 04` halfway through a bar of `Ramp` is a square from its second half.

**An LFO's mode** changes how the next note starts it: `Trig` on a note's row starts the cycle
there, and `Free` after it runs on from where that left it. `Hold` holds where it was at the last
note, and `One` and `Half` stop at their end if it's past it.

**Steps' mode** is the same: `Trig` on a note's row starts them at `Start`, `Free` runs on from the
step they're on rather than jumping to where the song is, and `Note` goes to the step its count of
notes gives.

**A loop** takes the count where it is on through its new end, so `Bounce` locked at the tenth step
of eight turns back from the fifth.

`From` waits for the next time round, as above, so `FROM3` mid-lap is heard as the loop comes back.

**A curve, a hold, a peak and a ratchet** reshape the envelope from where it is in its note. On the
slot shaping the notes, they're each note's own from its start.

Whatever jumps, what the slot adds glides there over 5 ms, as a change of type
does, so a swap doesn't click.

### Macros and other slots

`M` on any of them puts it on a macro, which turns through the list from end to end, and a later
slot's `Dest` lists them, as `M4 Shape`, so `Mod 2` can move `Mod 3`'s loop or `Mod 4`'s wave.

On a list the depth is in places: `+02` moves `Loop` up two to `Shuffle`.

## Pitch in scale

Any slot's `Dest` lists `Pitch` twice: as it is, and `Pitch in scale`, which moves the note along
the song's scale (`:scale`) to the nearest of its notes, the lower of two as near: `+03` from `C-3`
in C major plays `D-3`.

So a random LFO, or Steps with `Mutate`, on pitch play in key; a `Depth` of `+0C` keeps them within
an octave.

Only what the slot adds moves: the notes as written never do, and with the scale off it's plain
`Pitch`.

## Writing a slot into the notes

When a Steps or LFO slot on `Pitch` or `Pitch in scale` plays a melody you like, `Space g A` in the
phrase view writes it into the Note column: each note becomes the one it was moved to the last time
it was heard, and the slot is switched out, so the phrase sounds the same and its notes can be
edited.

With the scale on, they land on the scale's notes, as you heard them; off, they move by semitones.

It's one undo step, so `u` brings back the notes and the slot.

### What it writes

It writes the phrase's notes, or only the selected rows' with `V` first. A note not heard yet stays
as written, and the status line says how many.

The Note column has whole notes only, so a move of part of a semitone goes to the nearest, and a
slot that never moved a note half a semitone, such as a gentle vibrato, is left playing.

Envelopes and Track slots on `Pitch` stay too, as they shape each note rather than choose it.

With `Mutate` up, it's the time round just heard that's written, so play, listen, and press
`Space g A` on a pass you like. A `Lorenz` or `Rössler` LFO never plays the same pass twice, so the
same goes for it.

It writes in the phrase's live columns a macro or `Vary` moved too, each applied as it was last
heard and its rows not heard yet as written, so it's the one key for making the phrase what you
just heard.

## The accumulator

The `Accumulator` device, under the envelopes, says how the track's `ACU`s move its notes from pass
to pass:

| Setting | Says |
|---|---|
| `Up` and `Down` | How far from the note as written |
| `Moves` | `Row` for only the row with the `ACU` or `Track` for every row |
| `Limit` | `Wrap`, `Bounce`, `Hold` or `Random`, or one of the `bi` ones |
| `Adds` | Once a row, on each `MLT` pulse or on each `RET` hit |
| `Reset` | When it goes back to the notes as written |

`Up` and `Down` are in scale degrees with the scale on and semitones with it off. The `bi` ones of
`Limit` are between both limits.

| Keys | Does |
|---|---|
| `=` `-` | Move each |
| `+` `_` | Move a limit by 7 |
| `i` | Types a limit |
| `K` | Lists the others |

See **FX commands**.

## The arpeggio

The `Arpeggio` device, beside the accumulator, says how the track's `ARP`s play:

| Setting | Says |
|---|---|
| `Rate` | How long each note is, `Tick` or a note division from `1/128` to `1/8` |
| `Mode` | `Up` `Down` `Up-down` `Up-down-inc` or `Random` |
| `Oct` | How many octaves it climbs, 1 to 4 |
| `Retrig` | `off` to only change the pitch, or `on` to start each note again |

`Rate` is as a share of the track's step. With `Retrig` `off`, the pitch change is sliding on
`Acid`.

| Keys | Does |
|---|---|
| `=` `-` | Move each |
| `i` | Types the octaves |
| `K` | Lists the others |

See **FX commands**.
