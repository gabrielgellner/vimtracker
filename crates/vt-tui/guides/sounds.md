<!-- ANCHOR: top -->
# Sounds, samples and kits

A track makes one sound at a time, from its machine: a sample, or a synth. Everything
else about its sound is on the track page, `Space 5`: see **The Sound page, output and
groups**.

## The synths

`K` on the machine, in the title of the Sound page's Machine device, chooses `Sampler`, `Looper` or
one of the synths, by typing its name.

### Choosing a machine

| In the list | Is |
|---|---|
| `Sampler` | First, on its own at the top |
| `Looper` | Second, on its own at the top |
| The synths | By kind, each kind under a heading that opens and closes |

`Looper` records the audio input into a loop in layers: see **The Looper**.

The kinds are `Analog`, `FM`, `Digital`, `Wavetable`, `Physical`, `Voice`, `Noise` and `Drums`, as
below. Typing finds a synth under any of them.

`-` and `=` on the machine, and the Roto's machine knob, go through them in the same order.

### A synth's own settings

Most come from Mutable Instruments' Plaits, and each has its own settings, in the Machine device
under it.

A track keeps each synth's settings, so trying another and coming back finds the first as you left
it. One you haven't played on the track starts from its own defaults.

### From Braids

Others come from Mutable Instruments' Braids, an older macro-oscillator than Plaits, and the one the
M8's Macrosynth plays: the models Plaits left out, harsher and more digital. Each comes after the
others of its kind:

| Kind | From Braids |
|---|---|
| `Analog` | `CSaw`, `Morph`, `Saw Sq`, `Sync` and `Triple` |
| `FM` | `FB FM` and `Chaos FM` |
| `Digital` | `Ring`, `Saw Comb`, `Toy` and `Z Filter` |
| `Wavetable` | `Wave Map`, `Wave Line` and `Paraphonic` |
| `Physical` | `Bowed`, `Blown`, `Fluted`, `Bell` and `Drum` |
| `Voice` | `VOSIM` and `FOF` |
| `Noise` | `Twin Peaks`, `Clocked`, `Grain Cloud` and `Modem` |

Each has Braids' two knobs, Timbre and Color, named for what they do on it, and a few have a third.

Like Braids, they run at 96 kHz and come down to the program's rate, so their sharp edges alias
little.

### Locking a synth's setting

A step sets a synth's setting by its own short label, as the grid shows it:

| Label | Sets |
|---|---|
| `PNCH` | `Kick`'s `Punch` |
| `DTUN` | `VA`'s `Detune` |
| `PAT` | `6-op`'s `Patch` |

`K` on an FX slot lists them under the voice's name, and an LFO's or envelope's `Dest` lists them by
their names, like `Punch`.

Each belongs to its voice, so a lock does nothing while the track plays another.

### How long a note holds

A note on any synth but the drums, `String`, `Modal`, `Bell` and `Drum` holds until the next note,
`OFF` or `KIL`, shaped by the first envelope, so shorten its Sustain for plucks. Those seven die
away by themselves.

A track plays one note at a time.

### Analog

`VA` is a square and a saw, for bass and leads. Try a note around `C-1`, and bring
`Cut` down.

| Setting | Does |
|---|---|
| `Detune` | Detunes the saw, up to two octaves either way. `80` is in tune |
| `Square` | The square: none at `00`, then a pulse, a square and hard sync |
| `Saw` | The saw: a triangle at `00`, a plain saw at `80`, then a notch |
| `Drift` | How far each note strays, as on an analog synth. None at `00` |

**Drift.** `VA`, `VA VCF`, `Acid`, `Supersaw` and `Chip` have a `Drift`, for the life of an analog
synth, whose notes are never quite alike. At `00` every note sounds the same, as it always has.

Going up, each note is tuned a little off, each of its oscillators on its own, so they beat against
each other. Its pitch wanders slowly while it's held, which a long note shows. Its level, its
envelope's times and, on `VA VCF` and `Acid`, which have filters of their own, its cutoff move a
little.

| At `FF` | Can be out by |
|---|---|
| An oscillator | 10 cents |
| The cutoff | Three semitones |
| The level | 1.5 dB |
| The envelope's times | A fifth |

Above `00`, the oscillators also start anywhere in their cycles, so each note's attack is a little
different; `Supersaw` has its own `Phase` for that.

Each note's drift is chosen at random, but the same each time the song plays, so a render repeats.

`VA VCF` is a saw or a square, with a sub an octave down, through a resonant filter, for
acid lines and fat bass. Try a note around `C-1`. As an analog filter does, it has a little
noise under it, far too quiet to hear but for a ring at the very top of `Resonance`.

| Setting | Does |
|---|---|
| `Resonance` | Steep below `80`, gentle above, ringing more at either end |
| `Frequency` | The cutoff, from two octaves under the note to far above |
| `Wave` | Saw and sub, saw, square, pulse, then square and sub at `FF` |
| `Drift` | How far each note strays, as on an analog synth. None at `00` |

`Acid` is our own take on Roland's TB-303, rather than one of Plaits': a saw or a square through a
diode ladder filter, with the 303's accent and slide, for acid lines. It plays one note at a time,
and each note carries on from the last one's filter, as a 303 does. Try notes around `C-1`, with
`Resonance` well up.

**Accent** comes from velocity, and it's all velocity does here, as a 303 has no velocity. A note at
`70` or above is accented: louder, with more filter envelope and a shorter decay.

| Velocity | The note is |
|---|---|
| Below `70` | Plain: every note sounds the same, at `10` or `6F` |
| `70` to `7F` | Accented: every accent sounds the same |

Notes are written at `64`, so one step up the velocity ladder, to `74`, accents a note, and so does
`7F`.

`Accent` sets how much:

| `Accent` | An accented note is |
|---|---|
| `00` | Hardly any louder |
| Noon | About 4.5 dB louder |
| `FF` | About 10 dB louder |

It brightens mostly over its top half. Accents a sixteenth apart build up, swelling higher each
time, the more so with `Resonance` up, while accents with a rest between them hardly do.

**Retriggers.** `RET` repeats a note at its own level, plain or accented, as a 303 has no other: its
fade and swell, the first digit, do nothing here, and every hit of an accented note is accented.

**Slide** is the `HLD` gate, on the row that slides away, as a 303's slide is on the step it leaves.
A note held into the next row's glides to its pitch, with neither envelope starting again.

`Slide` sets how long it takes, unless the track's `Glide` is on, which then sets it, as on every
other voice.

**Gate.** Its notes are short and bouncy, as a 303's are: its `Gate` starts at `50%`, so each note's
gate closes halfway through its step and it falls silent about 16 ms later. A slide holds its gate
on into the note it slides to, and an `SGL2` is a note tied over two steps.

Turn `Gate` up to `100%`, on the track page, for notes that hold until the next, or give one note a
length of its own in its gate cell, like `SGL1 FF`.

**From the keyboard,** holding a second key slides to its note, and letting go of it slides back to
the first, rather than playing a chord. These take `Slide`'s time.

**Its oscillator runs free**, as a 303's does, so a note after a rest starts anywhere in its cycle,
whatever `Drift` is.

`Drift` moves each note's tuning, cutoff, level and `Decay`, and wanders its pitch, as on the other
voices; on the Roto it's on the `Acid` device's second page, one arrow on.

| Setting | Does |
|---|---|
| `Wave` | The saw, or the square a 303 makes from it |
| `Cutoff` | Where the filter sits, 170 Hz to 1.45 kHz, moving most up top |
| `Resonance` | How much the filter rings. It thins the bass as it rises |
| `Env mod` | How far each note's envelope sweeps the cutoff |
| `Decay` | How long that sweep takes to fall, from 40 ms to 600 ms |
| `Accent` | How much louder and brighter an accented note is |
| `Slide` | How long a slide takes: 60 ms at `00`, as on a 303, to 360 ms |
| `Drive` | How hard the saw drives the filter, up to 24 dB, for grit |
| `Drift` | How far each note strays, as on an analog synth. None at `00` |

The track's own filter comes after it, as for any voice. It's best left open, with `Cut`
at `FF`, so the diode ladder does the work.

`Supersaw` is up to eight saws played together, each a little out of tune with the others, as on
Roland's JP-8000: for trance leads, big pads and stabs. Try a chord around `C-3`, and bring `Cut`
down a little.

The saws spread across both sides, every other one to the other side, as far as `Width` says; at
`00` it's mono. Each note starts every saw somewhere new in its cycle, as `Phase` says, which is
what makes it shimmer from the first moment rather than sweep in.

`Stack` is its type, in the device's title, and a list, as `Acid`'s `Wave` is:

| `Stack` | Plays |
|---|---|
| `Unison` | Every saw at the note |
| `Fifths` | Every other one up a fifth |
| `Sub` | Every other one down an octave |

Adding or taking away saws while a note plays fades them in or out over about a millisecond, so it
doesn't click.

| Setting | Does |
|---|---|
| `Stack` | `Unison`, `Fifths` or `Sub`, as above |
| `Saws` | How many saws, from 1 to 8. Seven, as on the JP-8000, to start |
| `Detune` | How far apart: none at `00`, a whole tone either way at `FF` |
| `Warp` | Even at `80`; above, gathered by the note; below, pushed out |
| `Mix` | How loud the outer saws are, or in `Fifths` and `Sub` the moved ones |
| `Shape` | Saws at `00`, squares at `FF`, blending between |
| `Width` | How far the saws spread across the sides. Mono at `00` |
| `Phase` | Where saws start each note: the top at `00`, anywhere at `FF` |
| `Drift` | How far each note strays, each saw on its own. None at `00` |

On the Roto, `Drift` is on the `Supersaw` device's second page, one arrow on, as `Acid`'s is.

`Chip` is a chord of square waves, as on old game consoles. It plays the chord's notes
together, as the rows do the arpeggio.

| Setting | Does |
|---|---|
| `Chord` | The same chords as `Chord` |
| `Inversion` | Moves the lowest note up an octave at a time. At pitch at `66` |
| `Shape` | A thin pulse below `80`, a square at `80`, and hard sync above |
| `Drift` | How far each note strays, each square on its own. None at `00` |

`CSaw` is a saw that starts each cycle on a step, held a little while, as the CS-80's saw
does, for brass and buzzy leads.

| Setting | Does |
|---|---|
| `Notch` | How long each cycle holds its step: a plain saw at `00` |
| `Depth` | How low the step sits: deep at `00`, up near the saw's middle at `FF` |

`Morph` sweeps from a triangle to a saw, a square and a narrowing pulse, with a sine under the
pulse, through a filter that closes and overdrives, for leads with some bite.

| Setting | Does |
|---|---|
| `Shape` | Triangle at `00`, saw at `55`, square at `AA`, a thin pulse at `FF` |
| `Fuzz` | Closes the filter towards the note and overdrives it. Clean at `00` |

`Saw Sq` is a saw with a second saw behind it, blended into a square as wide, for bass and
leads.

| Setting | Does |
|---|---|
| `Width` | How far behind the second saw is, and how narrow the square |
| `Mix` | All saw at `00`, all square at `FF` |

`Sync` is two squares or two saws, the second hard synced to the first, so it tears as
`Interval` sweeps, for sync leads.

| Setting | Does |
|---|---|
| `Wave` | `Square` or `Saw`, for both. `K` lists them |
| `Interval` | How far above the note the synced wave is, up to 64 semitones |
| `Mix` | The first wave at `00`, the synced one at `FF` |

`Triple` is three oscillators of one wave, the second and third tuned against the first, for
chord stabs, organs and thick unisons. Each catches on a semitone for a while, then slides to
the next, so a chord is easy to find. Up close to `80` they're slightly out of tune, for a
chorus.

| Setting | Does |
|---|---|
| `Wave` | `Saw`, `Square`, `Triangle` or `Sine`, for all three. `K` lists them |
| `Second` | Two octaves either way of the note: in tune at `80`, a fifth at `A8` |
| `Third` | The same for the third. An octave up at `C0` |

### FM

`FM` is two sine waves, one bending the other, for bass, bells and keys.

| Setting | Does |
|---|---|
| `Ratio` | The second wave's pitch, in steps that catch: from 1/2 to 8 times |
| `Index` | How hard it bends: a pure sine at `00`, and brighter going up |
| `Feedback` | None at `80`, gritty above, and unstable pitch below |

`6-op` is six-operator FM playing 96 DX7 patches, from basses and electric pianos to
bells, organs, pads and brass. Each patch has envelopes of its own, which the track's
first envelope shapes again, so give it a long Release to hear a patch's tail. It starts
on `E.PIANO 1`, with `Bright` and `Time` at `80`, as each patch was made. A new patch
takes over on the next note.

| Setting | Does |
|---|---|
| `Patch` | Which patch, `00` to `5F`, named beside it. `K` lists them by name |
| `Bright` | How hard the modulators bend the sound: as the patch has it at `80` |
| `Time` | Attack and decay: as patched at `80`, faster below, slower above |

`4-op` is FM you build yourself: four sines, as on the Digitone, the TX81Z and the M8's FM synth,
for basses, bells, keys, brass and metal. Each operator either bends another's pitch, as a
modulator, or is heard, as a carrier.

`Algorithm`, the voice's type in the Machine device's title, says which, and `K` lists them:

| `Algorithm` | Is |
|---|---|
| `4>3>2>1` | A stack: 4 bends 3, 3 bends 2 and 2 bends 1, which is heard |
| `3>1 4>2` | Two pairs, both heard |
| `1 2 3 4` | Four carriers added, like an organ |

It starts as a plain tone with a little of operator 2 on 1: turn up `Level 2` for a brighter one.

| Setting | Does |
|---|---|
| `Algorithm` | Which operators bend which, and which are heard |
| `Feedback` | 4 bending itself: none at `80`, brighter above, rougher below |
| `Ring` | Each bent operator times what bends it, faded in: bells, clangs |
| `Beat` | Up to 10 Hz between modulators, one up and the next down |

Each operator has a device of its own under the Machine, `Op 1` to `Op 4`, as there are more
settings than one device holds. The page goes down by whole devices to keep the cursor's in view.

On the Roto, the `4-op` device's first page has the shared settings and each operator's `Level`,
then each operator has a page, and their envelopes are two to a page.

Each operator has these, `N` its number, so `Ratio 1` is operator 1's and `Ratio 4` operator 4's.

A modulator's `Level` is how hard it bends, and a carrier's how loud it is. Its envelope moves its
level through each note: a modulator's is the sound's brightness, a carrier's its loudness, under
the track's own envelope.

High notes bend less, so they don't turn to noise, and the whole voice runs at twice the rate.

| Setting | Does |
|---|---|
| `Ratio N` | Its pitch against the note's, from 1/4 to 16 |
| `Fine N` | Moves that up to six semitones either way, finely near `80` |
| `Level N` | How hard it bends, or how loud it is |
| `Wave N` | One of the TX81Z's eight waves, from `Sine` to `Bumps²` |
| `Warp N` | Bends its cycle: `Skew`, `Bias`, `Pulse`, `Sync`, `Fold`, `Steps`, `Formant` |
| `Amount N` | How far `Warp` bends, either way of `80`. Nothing when it's `Off` |
| `Attack N` | How long its level takes to rise, from half a ms to 20 s |
| `Decay N` | How long it takes to fall to `Sustain N` |
| `Sustain N` | Where it holds while the note does |
| `Release N` | How long it takes to fall once the note's let go |

The waves are a sine, `Sine²` a sine squared, `Half` its first half, `Half²` that
squared, `Twice` a sine at twice the pitch in the first half, `Twice²` that squared, and
`Bumps` and `Bumps²` those with their second halves turned up. `Formant` restarts the
cycle faster, under a window at the note's pitch, for a vocal formant.

`FB FM` is a sine bent by a second, which its own last output bends in turn, for growling
bass and harsh leads. It feeds back less on high notes, where it would turn to noise.

| Setting | Does |
|---|---|
| `Amount` | How hard it bends: a pure sine at `00`, and harsher going up |
| `Ratio` | The second sine's pitch, catching on ratios. 1:1 from `6C` to `6F` |

`Chaos FM` is a sine bent by a second, whose speed its own output moves, for unstable,
chaotic tones that never quite settle.

| Setting | Does |
|---|---|
| `Amount` | How hard it bends: a pure sine at `00`, chaotic going up |
| `Ratio` | The second sine's pitch, catching on ratios. 1:1 from `6C` to `6F` |

### Digital

`PD` is phase distortion, as on Casio's CZ synths: a sine whose phase is bent by a second
wave, for bass, keys and resonant sweeps.

| Setting | Does |
|---|---|
| `Ratio` | The bending wave's pitch, catching on ratios. An octave at `80` |
| `Amount` | How far it's bent: a pure sine at `00`, and brighter going up |
| `Skew` | Which way it's bent, for an edge like a saw or a pulse |

`Fold` is a wave folded back on itself into harmonics, for bass and leads with a
west-coast edge. Try a note around `C-1`.

| Setting | Does |
|---|---|
| `Shape` | The waveshaper before the fold, plain at `80` |
| `Fold` | How far it's folded: smooth at `00`, and rich going up |
| `Slope` | The wave's tilt, from a triangle at `00` to a ramp |

`Additive` is 24 harmonics, set in bumps along the spectrum, for organs and glassy, bright
tones.

| Setting | Does |
|---|---|
| `Bumps` | How many bumps: one at `00`, and more going up |
| `Peak` | Which harmonic is loudest, from the fundamental up |
| `Shape` | The bumps' shape, from wide and flat to narrow and peaked |

`Ring` is a sine ring modulated by two more, then lightly overdriven, for bells, clangs and
metal.

| Setting | Does |
|---|---|
| `First` | The first modulator, up to 32 semitones either way of the note |
| `Second` | The second, the same way |

`Saw Comb` is a saw through a comb filter, tuned around the note, for flanged and hollow tones.

| Setting | Does |
|---|---|
| `Tune` | The comb's pitch, five octaves either way of the note. At it at `80` |
| `Feedback` | How much it rings: hollow below `80`, none at `80`, ringing above |

`Toy` is a tone worked out at a low rate in a few bits, with its bits bent, as a cheap toy's
chip would, for lo-fi leads and noise.

| Setting | Does |
|---|---|
| `Clock` | How fast it's worked out: low and gritty at `00`, cleaner at `FF` |
| `Bend` | Which bits are bent: plain at `00`, more and more broken going up |

`Z Filter` is a resonant filter's sound faked as Casio's CZ synths did, with no filter at all:
a sine at the cutoff, started again each cycle of the note and shaped by a window, blended
with a square made the same way, for resonant sweeps and acid tones.

| Setting | Does |
|---|---|
| `Type` | `LP`, `Peak`, `BP` or `HP`, the filter it sounds like. `K` lists them |
| `Cutoff` | Where it rings, from just under the note to ten octaves over |
| `Shape` | A saw's window at `00`, the square at `80`, a triangle's at `FF` |

### Wavetable

`Waves` sweeps through a grid of 8 by 8 waves, in four banks: soft and organ-like, then
vocal, then the harsher waves of older digital synths, then all of them shuffled. Below
`80`, `Bank` blends between banks and waves; above it, it steps from one to the next.

| Setting | Does |
|---|---|
| `Bank` | Up through the banks, then down. Above `80`, it steps |
| `Wave` | Which wave along a row of the grid |
| `Row` | Which row of the grid |

`Terrain` traces a circle over a surface and plays the height it passes, for tones that
shift and evolve. The first five surfaces are worked out from formulas, and the last
three are made of the waves `Waves` uses.

| Setting | Does |
|---|---|
| `Terrain` | Which surface, blending from one to the next |
| `Size` | How wide the circle is: small and pure at `00`, rich at `FF` |
| `Offset` | Where the circle sits on the surface |

`Wave Map` wanders over a 16 by 16 map of Braids' waves, blending the four nearest, for
evolving digital tones.

| Setting | Does |
|---|---|
| `Across` | Where on the map, across it |
| `Down` | Where on the map, down it |

`Wave Line` scans along a line of 64 of Braids' waves, with rough or smooth steps between
them, for sweeps that stutter or glide.

| Setting | Does |
|---|---|
| `Scan` | Where along the line |
| `Steps` | Stepped jumps low, smooth sweeps in the middle, coarse steps at `FF` |

`Paraphonic` is a chord of four voices on a line of Braids' waves, for pads and stabs.

| Setting | Does |
|---|---|
| `Wave` | Which wave along the line, blending between them |
| `Chord` | A detuned unison at `00`, then fifths, minor, major and octaves |

### Physical

`String` is a plucked string: a burst of noise ringing in a modelled string, which dies
away by itself. Try a note around `C-2`.

| Setting | Does |
|---|---|
| `Material` | A sitar's buzz at `00`, plain at `40`, more metal going up |
| `Bright` | How bright the pluck is |
| `Decay` | How long it rings. Near `FF` it rings until the next note |

`Modal` is a struck resonator, for bells, bars, plates and woodblocks. It dies away by
itself.

| Setting | Does |
|---|---|
| `Material` | Partials bunched low, in tune at `40`, spread like a bell high |
| `Bright` | How bright the strike is, and how long the high partials last |
| `Decay` | How long it rings |

`Bowed` is a bowed string: a bow's friction against a string between a bridge and a nut, for
cellos, fiddles and drones. It's bowed for as long as the note is held.

| Setting | Does |
|---|---|
| `Pressure` | How hard the bow grips: airy at `00`, scratchy going up |
| `Position` | Where the bow sits, from near the bridge at `00` towards the middle |

`Blown` is a reed blown into a bore, as a clarinet's is, for woodwinds.

| Setting | Does |
|---|---|
| `Breath` | The breath's noise: breathy at `00`, pure at `FF` |
| `Tone` | The bore's tone: dark at `00`, and brighter going up |

`Fluted` is a jet of air across a flute's bore, for flutes and pipes.

| Setting | Does |
|---|---|
| `Breath` | The breath's noise: breathy at `00`, pure at `FF` |
| `Jet` | How long the jet is against the bore, which overblows it |

`Bell` is a bell of eleven partials, struck as the note starts, which dies away by itself.

| Setting | Does |
|---|---|
| `Decay` | How long it rings. Near `FF` it rings on without dying away |
| `Detune` | How far its pairs of partials are pulled apart, for a beating bell |

`Drum` is a drum of six partials and filtered noise, struck as the note starts, which dies
away by itself.

| Setting | Does |
|---|---|
| `Decay` | How long it rings. Near `FF` it rings on without dying away |
| `Tone` | From a dull thud at `00` through brighter partials to a noisy skin |

### Voice

`Formant` is two formants made of grains, like a voice's, for vowels and nasal leads.
Move `Formant` slowly for a talking sweep. Below `80`, `Interval` also brings in a bare
pulse.

| Setting | Does |
|---|---|
| `Interval` | The second formant, up to two octaves from the first |
| `Formant` | Where the formants sit, from low and muffled to bright |
| `Width` | How wide and soft the formants are |

`Speech` is Plaits' speech synth: a voice's formants, then the vowels and words of Texas
Instruments' speaking toys, for robots, chants and talking leads. `Model` goes from a bank of
formant filters through a SAM-like synth to the speech chips' vowels, then through five banks
of their words. On the words, each note says one word, chosen by `Word`, and then rests on its
last sound, so a short `Release` ends it cleanly.

| Setting | Does |
|---|---|
| `Model` | Formants at `00`, SAM, the chips' vowels, then words from `70` |
| `Species` | The voice's size: deep and slow below `80`, small and quick above |
| `Word` | Which vowel, or which word of the bank |
| `Prosody` | How much of a word's own pitch it keeps: none at `80` |
| `Speed` | How fast a word is said: as recorded at `80`, faster above |

`Chord` plays a chord from one note, on an organ or a string machine below `80` on
`Wave`, and on waves above it. `Chord` is a list: `=` steps through it, and `K` lists
them by name.

| Setting | Does |
|---|---|
| `Chord` | Octave, 5, sus4, m, m7, m9, m11, 6/9, M9, M7, then M at `0A` |
| `Inversion` | Moves the lowest note up an octave at a time. At pitch at `66` |
| `Wave` | Organ and string registrations below `80`, then waves above it |

A row's `CHRD` lock changes the chord for its note, `0A` major and `03` minor, so a
column of notes and locks is a progression. `S`'s `Tonnetz` writes one: see **Chords
on the Tonnetz**.

`VOSIM` is two sines at pitches of their own, in a bell-shaped window that starts again each
cycle of the note, for nasal, vocal and buzzy leads. The note sets how often it repeats; the
sines stay where they're set, as a voice's formants do.

| Setting | Does |
|---|---|
| `Formant` | The first sine's pitch, MIDI's lowest note at `00`, its highest at `FF` |
| `Second` | The second, quieter sine's, the same way |

`FOF` is a saw through five formant filters, from Braids' table of a singer's vowels, for
choirs, chants and singing pads.

| Setting | Does |
|---|---|
| `Vowel` | a at `00`, then e, i and o, to u at `FF`, blending between |
| `Voice` | A bass at `00`, tenor, countertenor and alto, a soprano at `FF` |

### Noise

`Dust` is random clicks through filters tuned around the note, for crackle, rain and
droplets. It sounds until the note ends, shaped by the first envelope.

| Setting | Does |
|---|---|
| `Spread` | How far each click's pitch strays from the note |
| `Density` | How many clicks: a few at `00`, a hiss at `FF` |
| `Filter` | Below `80`, more and more echoing; above, more and more ringing |

`Noise` is noise, held for a clock's cycle, through a resonant filter at the note. It
sounds until the note ends, shaped by the first envelope.

| Setting | Does |
|---|---|
| `Type` | The filter: low-pass at `00`, band-pass at `80`, high-pass at `FF` |
| `Clock` | How fast the noise changes: grainy steps low, a hiss high |
| `Ring` | How much the filter rings at the note |

`Swarm` is eight saws, each in grains that start and stop, for pads, drones and clouds.
Each note starts a fresh burst of grains.

| Setting | Does |
|---|---|
| `Spread` | How far the saws' pitches spread, up to four octaves |
| `Density` | How often grains start: sparse at `00`, a cloud at `FF` |
| `Overlap` | How long grains are. Near `FF`, held tones that glide |

`Twin Peaks` is noise through two resonant peaks, one at the note and one up to five octaves
either way, for whistles, wind and breathy tones.

| Setting | Does |
|---|---|
| `Sharpness` | How narrow the peaks are: wide at `00`, whistling at `FF` |
| `Spacing` | The second peak: five octaves under at `00`, at the note at `80` |

`Clocked` is noise held for each tick of a clock above the note, in a few steps, that loops
after a while, for 8-bit noise, bleeps and glitches.

| Setting | Does |
|---|---|
| `Loop` | How soon it repeats: hardly ever at `00`, every few ticks at `FF` |
| `Steps` | How many levels it takes: two at `00`, up to 32 at `FF` |

`Grain Cloud` is a cloud of sine grains around the note, each starting at random, for shimmer
and texture.

| Setting | Does |
|---|---|
| `Length` | How long each grain is: long at `00`, short and dense at `FF` |
| `Spread` | How far each grain strays from the note |

`Modem` is a carrier at the note keyed through four phases, as a modem sends data, for
data bursts and digital chatter. Each note starts with a preamble, then sends its byte over
and over.

| Setting | Does |
|---|---|
| `Baud` | How fast the symbols go: slow at `00`, an octave under the note |
| `Data` | The byte it sends |

### Drums

`Kick` is an 808-style bass drum. Its note tunes it, so try `C-1`, or lower.

| Setting | Does |
|---|---|
| `Punch` | The attack's pitch sweep, then its self-modulation and drive |
| `Tone` | How bright it is |
| `Decay` | How long it rings |

`Snare` is an 808-style snare drum. Try `G-2`, or wherever it sits best.

| Setting | Does |
|---|---|
| `Snappy` | The mix of drum and noise: all drum at `00` |
| `Tone` | The drum's overtones, with more of them near the top |
| `Decay` | How long it rings |

The Kick's `Tone` and the Snare's `Snappy`, turned or modulated while the drum rings,
glide there rather than step, so a sweep doesn't click. A lock on a note's own row lands
on that note at once.

`Hat` is an 808-style hi-hat, of six square waves and noise. Try `C-4` for a closed
hat, and raise `Decay` for an open one.

| Setting | Does |
|---|---|
| `Noise` | How much plain noise replaces the metal |
| `Tone` | How bright it is |
| `Decay` | How long it rings |

## Accent

`Accent`, the fourth setting of the voices that have it, is how hard a synth is struck, as Plaits
has it.

| On | A harder strike is |
|---|---|
| `Kick`, `Snare` and `Hat` | Punchier and louder |
| `String` and `Modal` | Brighter, and rings longer |
| `6-op` | The patch's own response to how hard a key is played |

The other voices don't have it.

It starts at `CC`, Plaits' own strength, and it's apart from velocity: velocity is only how loud a
note is, so a quiet note can still be struck hard.

`ACC` sets it from a step, and LFOs and envelopes can move it as `Accent`. Set it high on the track
page and every note on the track rings out, or lock it on a step for one hard hit.

## Choosing a sample

Type `:sample` to choose a WAV, AIFF or FLAC file from a tree of folders. It opens on the track's
own sample.

The tree has the last few you chose from, the project's folder, your kit folders, your sample
folders, Ableton Live's sample library if it's installed, where you ran the program from and your
home folder.

| Keys | Does |
|---|---|
| `l` | Open a folder |
| `h` | Close it |
| `l` or `Enter` on a file | Put it in the project's bank, on the current track |
| `A` | Stop a sample playing, or start it again |
| `T` | Give the one under the cursor tags of your own |

`l` or `Enter` on a file puts it in the project's bank and has the current track play it.
**Navigation** has the rest of the keys.

### Kits in the tree

A kit opens like a folder, named by the kit, to list its sounds by label and name, so `kits`,
`Ableton`, `Drum Machines`, `909 Core Kit`, `BD` reaches a kick. Choosing one is the same as
choosing it from the kit in use, below.

A sound with variants or layers has stacked pads for its icon:

| Keys | Does |
|---|---|
| `Enter` | Choose the sound itself |
| `l` | Open it to list its own file, its variants and its velocity layers |

The velocity layers are softest first, and any of what it lists can be chosen in the sound's place.

A sound whose file has gone is still listed, with a warning for its icon, and its preview says why.

### Live's library

`library` is the `Samples` folder of the newest Live in `/Applications`, with its `Loops`,
`One Shots` and `Multisamples`, which the imported kits play from.

A file chosen from it joins the bank by its place in the library (see **Where its files are**).

### Hearing a sample in the list

Moving onto a sample plays it through the current track, as an Elektron's or the M8's browser does,
and `A` stops that or starts it again.

Beside the list is its waveform, how long it is, its rate and whether it's mono or stereo, and its
tags. A long file is read in the background, so the list doesn't wait for it, and the last few are
kept.

### Finding by tag

Tags find samples across folders: `#kick` lists every kick below the open folders, `#loop` every
loop, and `T` gives the one under the cursor tags of your own.

Most are guessed from names and folders, so they're there from the start (see **Tags** in
**Navigation**).

### How a sample plays

| Command | Does |
|---|---|
| `:sample start 0.25` | Start 0.25 s in, or alone, at the start |
| `:sample end 1.5` | End there, or alone, at the file's end |
| `:sample loop 0.5 1 20ms` | Loop 0.5 s to 1 s, crossfading 20 ms |
| `:sample loop off` | No loop of its own |
| `:sample reverse` | Backwards, or forwards again: or `on`, `off` |
| `:sample fade 10ms 0.2` | Fade in and out over these. `off` for none |
| `:sample gain -3` | Its gain in dB, up to 24 either way |
| `:sample tune 12 -20` | Its tune, in semitones and cents |
| `:sample bars 2` | Two bars long, for `Tempo` and `:slice beat` |
| `:sample steps 8` | Eight steps long; `off` for no length |

Wherever a start or an end cuts into the sound, it fades over a millisecond or so, so it never
clicks. A loop with no crossfade of its own gets one as short, unless it's one cycle of a wave: see
**A wave as an oscillator**.

### The sampler's settings

The track's own settings choose the sample and cut it further, in the Sound page's Machine, and a
step can lock any of them:

| Setting | Step | Does |
|---|---|---|
| `Sample` | `SMP` | Which of the bank's samples plays: see **The bank** |
| `Slice` | `SLI` | Which slice plays, once it's sliced: see **Slices** |
| `Start` | `STA` | Where a note starts: `80` is half way in |
| `Length` | `SLEN` | How much plays from there. `FF` is all of it |
| `Play` | `PLY` | `One-shot`, `Loop`, `Ping-pong`, `Thru`, `Tempo` or `Sustain` |
| `Reverse` | `SREV` | `On` plays the note the other way from the sample's own |
| `Loop` | `SLP` | Where a looping note goes back to: `00` the sample's own |
| `Keys` | `SKEY` | `Chromatic`, or `Slices`: each note plays its own slice |

`Play` chooses how a note goes through the sample:

| `Play` | A note |
|---|---|
| `Loop`, `Ping-pong` | Goes round the sample's own loop until it ends |
| `Thru` | Plays once from the slice on to the sample's end |
| `Tempo` | Loops in time with the song: see **Loop to tempo** |
| `Sustain` | Goes round the loop while held, then plays on to the end |

On a sample with no loop of its own, `Loop` and `Ping-pong` go round all that plays.

`Sustain` is for a sample with an attack, a stretch to hold and a tail: a held string or a pad
with its own decay. The note goes round the sample's loop while it's held, as `Loop` does. When
the note ends it leaves the loop from where it is and plays the rest of the sample under the
envelope's release, as an Akai's loop until release does. `Loop` stays in the loop through the
release instead.

| The sample's loop | `Sustain`, when the note ends |
|---|---|
| Ends before the sample does | Plays on to the sample's end |
| Reaches the end, or there's none | Goes on round, as `Loop` does |

The tail is heard for as long as the envelope's release lasts, so give the track's `Release` time
for it. A sample at the `Stretch` or `Spectral` warp stays in its loop.

`Loop` gives the track a loop of its own, as an Elektron's `LOOP` beside its `STRT` and `LEN`. It's
a share of what plays, as `Start` is: the note plays from `Start`, and on reaching the end of
`Length` goes back to `Loop`, round and round.

| `Loop` | With `Play` on `Loop`, `Ping-pong` or `Sustain` |
|---|---|
| `00` | The sample's own loop, or with none all that plays |
| `80` | The second half of what plays |
| `F0` | Its last sixteenth, a buzz on a short sound |

A step locks it with `SLP`, and an LFO or an envelope can move it, read as each note starts. Rising
over a bar of notes, the loop tightens on each one.

The track's loop takes the place of the sample's while it's above `00`, and joins over a
millisecond or so, never the sample's crossfade. It plays at the pitch it was recorded, however
short, so a tightening loop rises in pitch as it does on the hardware: only the sample's own loop is
ever **A wave as an oscillator**. `One-shot` and `Thru` don't loop, and `Tempo` keeps the sample's
loop, whose length it's timed by.

`Start` and `Length` are shares of the slice, or of the whole, counted from where the sample starts
playing, so on a reversed sample they count back from its end. An LFO or an envelope can move them,
read as each note starts, as an Elektron's sample start is.

`Reverse` turns a note round, whatever `Play` says. The part that `Start` and `Length` choose stays
the same, and the note plays it from its other end, so a chop locked `SREV 01` on one row is the
same hit backwards. The sample's own fades turn with it.

| With `Reverse` on | Plays |
|---|---|
| A loop | Round backwards |
| A `Ping-pong` | Starting going down |
| `Thru` | Back past the slice's start to the sample's |
| One already reversed | Forwards |

One already reversed is a sample or slice that's already reversed on the sample page: `On` plays it
forwards.

A lock turns only its row's note, and a macro or an LFO can turn it too, read as each note starts.

When a note's start cuts into the sound, it fades in over the same millisecond either way round. A
sample's fade out is for a one-shot, as a looping note never reaches its end.

The Machine's last column, `Tune` and `Cents`, is the sample's own: see **Tuning a sample**.

## A wave as an oscillator

A sample that's one cycle of a wave plays as an oscillator, as a single-cycle waveform does on a
Digitakt or an Octatrack. Put the track's `Play` on `Loop`, and each note holds the wave at the
note's own pitch.

It's a cycle when either of these is so, counted in the file's own frames:

| What | Is a cycle when |
|---|---|
| A file with no loop | The whole of it is 2048 frames or fewer |
| A loop | It's 2048 frames or fewer, with no crossfade |

Played with `Loop`, a cycle differs from any other loop in three ways:

| | A cycle | Any other loop |
|---|---|---|
| Its pitch | `C-3` is a C, whatever its length | As recorded |
| Where it joins | As it is, nothing faded | Over a short crossfade |
| Between frames | A curve through four | A line between two |

### In tune at any length

Wave files come in many lengths: 600 frames, 337, 1024, 2048. On most samplers only those made at
the right length for the machine play in tune, and the rest are tuned by ear. Here the cycle's
length is measured and the note decides the pitch, so every one plays a C on `C-3`, at whatever
rate its file was made.

`Tune` and `Cents` move it from there, as they move any sample: `Tune` `-12` is an octave down, and
two tracks a few cents apart beat against each other.

### A cycle cut from any sound

A cycle needn't be a file of its own. On the sample page, `g l` and `g L` put a loop round one
cycle of a held note, with `Snap` on so each end lands on a zero crossing. As a command,
`:sample loop 0.5 0.504` loops four thousandths of a second.

The note then plays the sound from its start and holds on that cycle, the whole sound tuned so the
cycle is a C.

A loop with a crossfade of its own is never a cycle, so `:sample loop 0.5 0.504 1ms` is an ordinary
short loop, at the pitch it was recorded.

### What isn't played as one

Only a note going round forwards is, on `Loop` or `Sustain`. On `One-shot`, `Ping-pong`, `Thru` and
`Tempo` the same sample plays as recorded, so a short click or hat stays a click or a hat.

A sliced sample's slices are sounds of their own and never cycles, and neither is a sample at the
`Stretch` or `Spectral` warp.

### Played high

A wave with many harmonics, a saw of 2048 frames, has more than fit under the top of hearing once
it's played up, and the rest fold back as a rough edge, as they do on the hardware. A wave made
short, or a filter closed a little, takes it off.

## Tuning a sample

A sample's pitch comes in three layers, each for its own job, as an MPC's pads,
the Digitakt's and the Octatrack's samples and Ableton's Simpler have them:

| Layer | Where | For |
|---|---|---|
| Its `Tune`, `Cents` | The Machine, the sample page | Tuning it once |
| The note | Each row | Playing it up and down |
| The track's `Pitch` | Play, `PTCH`, a mod slot | Transposing, moving it |

Tune a sample once, so `C-3` is in tune with the song: a kick tuned to the key, or a vocal chop a
few cents flat brought up.

The tune is kept with the sample in the bank, so it's in tune on whatever track plays it. Every note
plays relative to it, as an MPC plays a tuned pad up and down: at `Tune -2 st`, `C-3` plays two
semitones under the recording, and `D-3` as recorded.

The track's `Pitch` then moves everything the track plays together, and a step's `PTCH` or an LFO
moves it from there.

### Tune and Cents

`Tune` and `Cents` on the sampler's Machine, after `Start` and `Length`, are the same values as the
sample page's `Tune` and `:sample tune 12 -20`.

| Keys | On `Tune` | On `Cents` |
|---|---|---|
| `=` `-` | A semitone | A cent |
| `+` `_` | An octave | Ten |
| `i` | Type it, as `-5` or `+20` | The same |
| `K` | List them | The same |
| `x` | Back to none | The same |

`Tune` goes up to 48 semitones either way, and `Cents` up to 99 either way. Each change is one `u`.

They're dim at none, and dim `--` on a track with no sample.

### A slice's tune

On a sliced sample, `Tune` is the slice's own where the slice the track's `Slice` is on has one,
from `:slice tune` or the sample page. Otherwise it's the sample's, which every slice without its
own plays with.

| `Tune` is | It says, after its value |
|---|---|
| The slice's own | `slice 03`, in the slices' colour |
| The sample's | `sample` |

`x` on a slice's own gives the slice the sample's tune again. A slice has no cents of its own, so
`Cents` is always the sample's.

Neither is the track's, so a step can't lock them: `PTCH` is the transpose a step locks.

## Loop to tempo

`Play`'s `Tempo` goes round the loop as `Loop` does, at whatever speed has the sample last as many
steps as it says, from its start to its end. So a one-bar loop stays a bar long at any tempo, as the
Deluge's audio clips and the Octatrack's synced loops do.

Say how long it is with `:sample bars 1`, `:sample steps 8`, or `Steps` on the sample page's
settings row.

| The sample | Under `Tempo` |
|---|---|
| Says how long it is | Lasts that many steps |
| Doesn't, but brings its tempo | Plays at the song's tempo against its own |
| Says neither | Loops at its own speed |

One that brings its tempo, as an Octatrack file does, plays twice as fast at twice its tempo.

Moving its start or end changes its speed, as the length in steps stays.

| Command | Does |
|---|---|
| `:sample steps 16` | It lasts 16 steps, a bar |
| `:bpm sample` | The tempo the track's sample plays at as recorded |

`:bpm sample` grabs the tempo from the track's sample, as the Deluge's grab tempo does: the tempo at
which it lasts its steps at the speed it was recorded.

One that doesn't say how long it is but brings its tempo sets the song to that.

One that says neither is taken to be the power of two of steps, 1, 2, 4 and on, whose tempo is
nearest the song's now, and says so from then on.

`u` takes back the tempo and the length together.

### How it keeps to the tempo

`Warp`, on the sample page's settings row, says how `Tempo` keeps it to the tempo:

| Warp | Does |
|---|---|
| `Re-pitch` | Faster or slower, its pitch moving with it, as a record |
| `Beats` | Each slice starts at its own time and plays at its own speed |
| `Stretch` | Faster or slower at its own pitch, stretched live by grains |
| `Spectral` | Faster or slower at its own pitch, stretched live spectrally |

With `Re-pitch`, the note and the sample's tune don't change its speed, which the tempo has, as
Ableton's Re-Pitch takes no transpose.

With `Beats`, each slice, or each sound its `Sens` finds if it has no slices, starts when its time
comes at the tempo and plays as recorded, its note and tune moving its pitch.

A slice the next one's start comes before is cut short with a fade, and one that ends first leaves a
gap, as Ableton's Beats does, unless the sample page's `Fill` fills it. It's the cleanest for drums.

With `Stretch` and `Spectral`, the tempo sets its speed and the note and tune its pitch, apart: see
**Pitch and speed apart** below, which says which to use.

To render the stretch once instead of working it out as it plays, stretch the sample to the tempo:
see **Stretching and shifting** below.

### Pinning a loose loop

A loop played loosely can be pinned to the grid with warp markers, each holding a sound to its step,
so under `Tempo` every hit lands on its step whatever the warp, or to a groove: see **Warp markers**
in the sample editor guide.

### Where a loop starts

A note on `Tempo` starts its loop from the top as it starts, as any note does: playing from the
middle of the song, or unmuting the track, it comes in on its next note rather than part way
through.

### Auto-warp

A loop joining the bank that doesn't say how long it is is auto-warped, as Ableton's Auto-Warp does:
its `Steps` and `Warp` are guessed. They come in as an undo step of their own after the file, so `u`
straight after leaves them out.

A file is a loop if any of these says so:

| Says it's a loop | As |
|---|---|
| A folder of its is named for loops | |
| Its name has `loop` or a tempo | `Break 125 bpm.wav` |
| Its chunks give a tempo or a length | |

An ACID chunk saying it's a one-shot leaves it alone, as does a file nothing says is a loop.

| From | Guesses |
|---|---|
| A tempo in its name, `.ot` or ACID chunk | `Steps` at it, if whole beats |
| Its sounds | `Steps`, a power of two of beats |
| How its sounds fall away | `Beats`, or `Spectral` if held |

From its sounds alone, the length is the one whose tempo, between 60 and 200
BPM, puts its sounds on its steps and is nearest the song's.

`auto_warp: false` in `settings.ron` turns it off.

`:warp auto` does it on asking, to the track's sample whenever it's in the bank: its `Steps` if it
doesn't say them, and its warp whatever it is.

An entry already in the bank is never changed by itself. Auto-warp puts no markers; `g W` does, on
the sample page.

## The bank

The samples a project plays are its bank, numbered `01` to `FF`. A file joins it when
it's first chosen, from `:sample` or a kit, and a sampler's `Sample`, in its
Machine device's title, says which entry it plays, `00` for none. A step's `SMP` plays
another entry for its note, so one track can play a whole kit.

| Keys | Does |
|---|---|
| `K` on `Sample` | List the bank to choose from, with a way to add a file |
| `K` on a step's `SMP` | List the bank, for that step's lock |
| `:bank` | List the bank, to choose what this track plays |
| `:bank clean` | Take out every entry nothing plays, as one undo |

Each entry keeps how it plays, its start, end, loop, gain, tune, slices and marks,
whatever track plays it.

### Where its files are

An entry names its file by where the file is:

| The file is | Named |
|---|---|
| Inside the project's folder | Relative to the project's folder |
| In Ableton Live's Core Library | By its place in it |
| Anywhere else | By its full path |

One in the Core Library is as `live:Samples/Loops/Drums/Full/Jazz Break 125 bpm.aif`.

A file in Live's library is found in the newest Live in `/Applications`, whichever edition or
version that is, so a song made with one Live plays with another, as Live's own sets do.

`:w` to a new folder copies every file into its `samples` folder.

### A missing file

A file that's gone when the song opens is looked for by what's in it in the project's `samples`
folder, and found there if it's been moved or renamed.

Otherwise the entry stays silent, the sample page says the file can't be found, and `:sample locate`
points it at the file, as Live's File Manager's Locate does:

| Command | Does |
|---|---|
| `:sample locate` | Choose the file this track's sample plays |
| `:sample locate a.wav` | The same, typed |

The explorer opens on the folder the file was in, with `Enter locate` in its hint.

The entry keeps its name, slices, marks, points and everything else it had, and so does every other
entry playing the same file, such as a kit's sound tuned twice, as one undo step.

A file with other content than the one the entry was made from is taken too, as it may be the same
sound saved again, and the status line warns that its slices and points may not fit it; `u` takes it
back.

### Every missing file

A song that opens with files still missing says how many on the status line. To see them all, and
find them all at once, as Live's File Manager does:

| Command | Does |
|---|---|
| `:sample missing` | List every missing file, with what plays it |
| `:sample missing ~/old drive` | Search that folder for them all |

The list has every file a bank entry, a kit's sound or a Looper's layer plays that isn't there, each
once with the entries and loops playing it.

| `Enter` on | Opens the explorer |
|---|---|
| Its first row, `Search a folder` | On folders, with `Enter search` in its hint |
| A file | Where it is, as `:sample locate` does |

The folder chosen, and every folder in it, is looked through for each missing file by what's in it,
whatever it's called now. Everything playing one found plays it, keeping its slices, points, edits
and place in its loop, as one undo step.

The status line says how many were found and how many are still missing.

`Enter` on a file is how a Looper's layer is pointed at a file by hand.

### Long samples and memory

A project opens as soon as the first second of each of its samples is read, so a song of long
samples plays at once. The rest of each is read in the background while you play, the spinner on the
status line saying `Loading`.

The samples the song is playing are read first, then the start of any sample not started, then the
rest.

A note that reaches a part not read yet is silent until it is, and then comes in where it would be
by then, as the Deluge's late notes do.

`:render`, the stems and `vimtracker render` wait for every sample, so a render is always the same.

Samples, renders and cut and pasted timelines are held in memory up to `memory_mb` in
`settings.ron`, 2048 MB unless it says. What the song plays is always held.

Past the limit, what's quickest to make again goes first:

| Goes | What |
|---|---|
| First | What nothing in the song or its undo history plays |
| Then | Cut and pasted timelines |
| Then | Samples, which are read again from their files |
| Last | Renders |

Undo that brings a sample back reads it again.

### Points from the file

A file can bring the points other tools left in it or beside it when it joins the bank:

| In or beside the file | Gives |
|---|---|
| A WAV's cue points | Its slices |
| A WAV's sampler loop | Its loop |
| An Octatrack file beside it | Its trim, loop, gain and slices |
| An `.ot`'s tempo | Kept for `Tempo` and `:bpm sample` |
| An ACID chunk | Its length in beats, and its tempo |
| A WAV's root note | Kept for later |

**A WAV's cue points,** as the M8 and Digichain write for a sliced chain, become its slices, and one
with a one-letter label is named by that letter, as a mark. If none is at the start, a slice starts
there too, so the slices cover the sample.

**A WAV's sampler loop** becomes its loop. A loop at least as long as what follows it ends the
sample there as well, as the Deluge reads one.

**An Octatrack file** beside it, as `break.ot` beside `break.wav`, gives its trim, loop, gain and
slices in place of the WAV's. Slices with ends of their own play to the next one's start.

**The tempo** an `.ot` gives is kept for `Tempo` and `:bpm sample`: see **Loop to tempo**.

**An ACID chunk,** as ACID, Live and most sample packs write into a loop, gives its length in beats,
kept as its `Steps`, and its tempo where no `.ot` does.

**The root note** of a WAV's sampler or instrument chunk is kept for later.

They come in as an undo step of their own, and the status line names them, so `u` straight after
leaves them out and keeps the file. They're read once: what you change after that is the project's.

A chunk or an `.ot` that can't be read is skipped, the status line says so, and the audio still
loads. Nothing is ever written to or beside your files.

### A file's default

Once a break is sliced, named and set up the way you like, `:sample default` keeps the current
track's sample's edit as that file's default, as Ableton's Save Default Clip does.

The edit is its slices and marks, each slice's own gain, pan, tune, reverse and fades, its start,
end and loop, and how it plays.

When the same file joins another project's bank, it comes in that way, even if it's been moved or
renamed, as a default is found by what's in the file rather than where it is.

| Command | Does |
|---|---|
| `:sample default` | Keep this track's sample's edit as its file's default |

Defaults are kept in their own folder, `~/Music/vimtracker/defaults`, one small file for each, never
beside your files (see **Kit and sample folders**).

A sample played as its file is, with nothing set, takes its file's default away. A sample cut from
several files has no one file to be the default of, so it's kept with `:kit save` instead.

### What sets a file up

When a file joins the bank, it's set up once, from the first of these it has:

| Order | From |
|---|---|
| 1 | The kit's own edit of it |
| 2 | Its default |
| 3 | Its markers or an `.ot` beside it |
| 4 | Nothing: the whole file, as it is |

The kit's own edit is there if it came from a kit that carries one, as part of the kit's sound. Its
markers or an `.ot` are as **Points from the file** says.

A default or the file's points come in as an undo step of their own, so `u` leaves them out.

After that, the project's copy is the one that counts: saving a default changes no project that
already plays the file.



## Normalising and trimming

Neither writes audio: each changes how the track's sample plays, and `u` takes it back.

Both read the sample's analysis, which is worked out in the background when a file joins the bank.
It's kept in `~/Library/Caches/vimtracker` (`$XDG_CACHE_HOME/vimtracker` if that's set), never
beside your files and never in the project, so a project opened again finds it there.

While a long file is being analysed, the right of the status line shows a spinner and `Analysing`.

| Command | Does |
|---|---|
| `:normalize -0.3` | Bring the sample's peak to -0.3 dBFS, as a gain |
| `:normalize` | The same, to 0 dBFS |
| `:normalize off` | Play it at its own level again |
| `:trim` | Start and end it where its sound does, past any silence |

Normalising scales both channels by the same gain, set by the louder, so a stereo sample keeps its
balance. The sample's own gain comes on top.

`:trim` keeps from the first frame above -60 dBFS to the last, setting the start and end that
`:sample start` and `:sample end` set, and leaves its loop where it is. The track's `Start` and
`Length` then count from what it kept.

## Freezing

Freezing runs the track's sample through effects and plays what comes out, as Ableton's Freeze does,
so a bitcrushed or reverbed sample plays that way on any track, with its slots free for other
things.

The file is never written: the sample keeps a recipe, the effects as they were set, and the sound is
rendered in the background into the render cache, beside the analyses. `u` and `:unfreeze` take it
back.

| Command | Does |
|---|---|
| `:freeze` | Through every slot with an effect, with a 1000 ms tail |
| `:freeze 2` | Through slot 2 only; `:freeze 13` through 1 and 3 |
| `:freeze 2 250ms` | With a 250 ms tail, up to 60000 ms |
| `:unfreeze` | Take the last freeze away |

On the sample page, `!` freezes part of the sample, a selection or a slice,
through the track's slots or any one effect, reversed first if you like, and
`;` hears it before `Enter` keeps it: see **Freezing a region through effects**
in the sample editor guide.

A sample can be frozen more than once, each freeze on top of the last. The
track's own slots still play on top of the frozen sound, so switch off or clear
the ones it was frozen through. Its points stay where they were, and the tail
plays on past its end.

While a render is on its way, the sample plays as it did before, its previous
render or its own sound, and an hourglass marks it on the sample page, the
Sound page's `File` row and the bank's list. `:render` and `vimtracker render`
wait for every render, so a rendered song never depends on how far they got.

Renders are kept in memory within `memory_mb` in `settings.ron`, the one budget
for every sample (see **Long samples and memory** below), and on disk up to
`render_disk_mb`, 4096 MB, in `~/Library/Caches/vimtracker/renders`
(`$XDG_CACHE_HOME/vimtracker/renders` if that's set). The song's own are always
kept in memory, so undo, redo and opening the song again find them without
rendering. They're never saved with the song.

## Pitch and speed apart

A sample's pitch and speed go together, as a record's do: a note an octave up plays it twice as fast
and half as long.

`Warp` at `Stretch` or `Spectral`, on the sample page's settings row, takes them apart, as the
Deluge's `Pitch/speed`, the Octatrack's timestretch and Ableton's warp modes do.

The note, the sample's tune, a step's `PTCH`, a glide and an LFO on pitch move its pitch and keep
its length.

Under `Play`'s `Tempo` the tempo moves its speed and keeps its pitch, following every tempo change
at once.

The two differ in how they stretch:

| | `Stretch` | `Spectral` | `:stretch` `:shift` |
|---|---|---|---|
| How | Grains, live | Spectral, live | Spectral, rendered |
| Follows | Notes, LFOs, tempo | Notes, LFOs, tempo | Its own settings |
| Best on | Drums sped up | Slower; tones, pads | As `Spectral`, finer |
| Weak on | Slower; held tones | Softer hit edges | One length and pitch |
| Costs | A little a voice | 1.6% of a core a voice | Nothing as it plays |

### Which stretch to use

| Use | For |
|---|---|
| `Stretch` | Drums and percussive loops played faster, or shifted down |
| `Spectral` | Drums played slower |
| `Spectral` | A synth line, chords, a pad or a voice at any speed or pitch |

For a sound that stays at one speed and pitch, where the finest stretch is worth a render, use
`:stretch` and `:shift`, whose `Quality`'s `High` takes twice the work `Spectral` does.

`Beats` keeps drums cleanest of all under `Tempo` when they can be cut into slices, as it doesn't
stretch at all.

### How Stretch works

`Stretch` is stretched live, by each voice as it plays, with the Deluge's time-domain stretcher. Two
play heads read the sample at the note's pitch, a new one started every grain, from under 10 ms to a
quarter of a second, near where the note is in time, crossfading from the old one where the two
waveforms line up.

Each grain's length is chosen so a hit falls inside one grain rather than across a splice, from how
percussive the sample is every 128 frames, worked out with the rest of its analysis when it's first
loaded and kept.

Played slower than its pitch, longer than its own length, a new grain starts on each of the sample's
onsets as the note reaches it, so each hit is played once, whole and on time, and the grains between
repeat only the sound after a hit's attack to fill out the time.

It's best on drums and percussive loops played faster, as the Deluge's is. Played slower, a hit's
tail is repeated to fill the time, which can be heard, and a sustained chord or a pad can warble.

### How Spectral works

`Spectral` is stretched live by each voice too, with Signalsmith Stretch, the spectral stretcher
`:stretch` and `:shift` render with, at its `Normal` windows, 120 ms long and 30 ms apart.

It reads the sound a little ahead of the note, so the note's first frame is the sound's and each hit
lands on time.

A pitch moves as a shift does: the sound is stretched at its own pitch, then read back faster or
slower, so every frequency, its formants too, moves by just what the note asks, as with `Re-pitch`.

Its stretcher's own transpose, which can keep the formants, was a few cents out an octave down; to
keep a voice's formants, shift it with `:shift` and `Formant` instead.

Reversed, it stretches the sound backwards, as a reversed sample reads.

### What Spectral costs

It costs about 1.6% of a core a voice at the sample's own pitch, on the author's Mac, more as the
note goes up, as there's that much more to stretch:

| The note | A voice costs |
|---|---|
| At the sample's own pitch | About 1.6% of a core |
| A fifth up | 2.4% |
| An octave up | 3.3% |

A sample from a mono file is stretched as one channel, about 30% less work.

Eight voices can stretch spectrally at once, and four can start at the same moment, each start
working out its first windows, about a millisecond.

A note past either plays through `Stretch` instead, its pitch and speed still apart; a note fading
out gives its stretcher up to a newer one.

### Spectral's Quality

`Quality`, after `Warp` on the sample page's settings row at `Spectral`, chooses the stretcher's
windows, as the render's `Quality` does:

| Quality | Windows | Work | Voices at once |
|---|---|---|---|
| `Fast` | 100 ms, 40 ms apart | About two thirds | Eight |
| `Normal` | 120 ms, 30 ms apart | As above | Eight |
| `High` | 120 ms, 15 ms apart | About twice | Four |

The eight voices are a budget of work: a `High` voice counts as two, a mono
one as less than one, so the most `Spectral` can cost stays the same whichever
is chosen. A note keeps the preset it started with.

### Warps and renders together

The warps and the renders go together: a sample stretched by `:stretch 0.8` plays its render, and
`Warp` at `Stretch` or `Spectral` then keeps that render's pitch apart from its speed.

A render's own percussiveness isn't worked out, so `Stretch`'s grains on it are a middling length.

## Stretching and shifting

A stretch plays the sample faster or slower at the same pitch, and a shift moves its pitch at the
same length, both with Signalsmith Stretch, a spectral stretcher good on chords, pads and voices, as
Ableton's Complex is.

A shift stretches the sound at its own pitch, then plays it back faster or slower to its own length,
as a tape at another speed would, so it lands exactly on the pitch asked, and its formants, a
voice's character, move with it as a tape's do.

`formant` keeps them where they were, a voice shifted down still sounding like the same voice rather
than a bigger one: after the shift, each moment of it is reshaped to the original's spectral
envelope at the same moment, read without any guess at the voice's pitch.

Shifted far, a voice still loses its top an octave down, as there was nothing above the original's
to bring down.

Like a freeze, nothing is written: the sample keeps the stretch and shift as settings, and the sound
is rendered in the background into the render cache. While it renders, the sample plays as it did
before.

| Command | Does |
|---|---|
| `:stretch 0.8` | 0.8 of its speed, longer, at the same pitch |
| `:stretch 1.25x` | Faster and shorter, at the same pitch |
| `:stretch tempo` | Fit it to the song's tempo, by its `Steps` |
| `:stretch off` | Play at its own speed again |
| `:shift -5` | Five semitones down, at the same length |
| `:shift +7 10c` | Seven up and 10 cents |
| `:shift -5 formant` | Down, keeping a voice's formants (off unless asked) |
| `:shift off` | At its own pitch again |

### How carefully, and how far

Either takes `fast`, `normal` or `high` too, alone to change only that, how carefully it's
stretched: `high` to start with, twice as many windows over the sound as `normal` and twice the time
to render, and `fast` for fewer.

Speeds go from 0.25 to 4, and shifts two octaves either way and 50 cents.

On the sample page, `:stretch` and `:shift` with nothing after them open the strip of both: see
**Stretching and shifting** in the sample editor guide.

### What moves with a stretch

A stretch moves every point with the sound: the start, the end, the loop, every slice and so every
mark land on the same sounds, so a step's `SLI` still plays the same hit. A shift moves none.

The page still draws and edits the sample as it was, and the points are where they were on it.

### Stretching to the tempo

`:stretch tempo` needs the sample to say how long it is, `:sample bars 1` or `Steps` on the sample
page, or to bring its tempo, as an Octatrack file does.

It renders again whenever the tempo changes, playing the last render meanwhile, so a loop drifts
only until its new render lands. `u` back to the tempo before finds that render at once.

A stretch by a speed, or a shift, keeps its render through a tempo change. With `Play`'s `Tempo` as
well, a loop fitted to the tempo already lasts its steps and plays at its own speed.

### With a freeze or a bake

A stretch is the first step of the sample's recipe and a shift the second, before any freeze, so a
freeze's region is found where the stretch moved it, and `:unfreeze` leaves the stretch and shift.

`:bake` writes the stretched sound into a file, its points moved with it.

## Resampling, baking and exporting

These are the only commands that write audio, and each writes a new file: nothing
is ever written over one of your files. What they write is what the sample plays,
its cuts and pastes and its freezes, at the program's rate.

| Command | Does |
|---|---|
| `:resample` | A new sample of what this one plays, as it plays |
| `:resample play` | The same, with its settings printed in |
| `:bake` | Write what it plays into one new file, and play that |
| `:export a.wav` | A WAV with a cue at each slice, as the M8 reads |
| `:export ot a.wav` | A 44.1 kHz WAV and `a.ot` for the Octatrack |
| `:export slices a` | One WAV per slice into folder `a` |
| `:export!` | Any of these, over a file already there |
| `:clean` | List the files in `samples/` nothing refers to |
| `:clean!` | Delete them, or `:clean! b.wav` that one |

### Resampling

`:resample` puts the new sample at the bank's first free number, and the track plays it; the first
stays as it was. Its points and settings come along, so it plays the same, and a slice's `SLI` plays
the same slice.

`:resample play` prints each slice as a note at its root plays it, one after another, with a slice
point at each, so the new sample plays plainly what the old one played dressed up.

### Baking

`:bake` keeps the sample's number: it plays the new file, with no freezes and no cuts left to work
out, and its points stay on the same sounds. `u` brings back the freezes and the cuts, and the file
stays.

### Where the new files go

Both write into the project's `samples/` folder, named after the sample with a short code from
what's in the file, as `amen-1a2b3c4d.wav`, and the same sound written again finds its file there.

A song not saved yet keeps them in the system's temporary folder until `:w` copies them in, as it
does its recordings. A read-only song writes nothing.

### Exporting

`:export` writes outside the project, never inside it and never over a file the bank plays.

| In the export | Holds |
|---|---|
| The WAV's cue points | Its slices, labelled with their marks |
| The WAV's sampler chunk | Its loop and root note |
| An `.ot` | The Octatrack's trim, loop, gain, tempo and slices |

The cue points and the sampler chunk are there so another tool, or this one, finds them.

Slices exported one per file are the sound from each slice's start to its end, as it is;
`:resample play` first prints their settings in.

### Cleaning up

`:clean` lists what in `samples/` nothing refers to, old bakes and resamples undone, with their
sizes, as Ableton's File Manager does, and `Enter` on one asks to delete it.

A file the undo history still plays, the saved song plays, or a recording is being written to is
never listed, so nothing `u` could bring back is lost. Deleting can't be undone.

## Slices

A sample can be cut into slices, numbered from `00` by where they start, as Vim numbers lines. Each
plays from its start to the next one's, and the last to the sample's end.

The track's `Slice`, in the Sound page's Machine, and `SLI` on a step, chooses which one a note
plays. So `SLI 00` to `0F` down a phrase plays a loop cut in 16 back in order, and a lock plays
another slice for one note.

Past the last slice it plays the last, and a sample with no slices plays whole. An LFO or an
envelope can sweep through them, a slice for each step of depth.

### A slice on each note

The track's `Keys`, under the sample's `Tune` and `Cents`, says what a note's pitch does. On
`Chromatic`, as a track starts, a note plays the slice higher or lower. On `Slices` the note
chooses the slice, as Simpler's Slice mode and tracker-ce's Beat Slice put a slice on each key:

| Note | Plays |
|---|---|
| `C-3` | The slice the track's `Slice` is on, `00` as a track starts |
| `C#3` | The next slice |
| `D-3` | The one after, and so on up |
| Below `C-3` | The slices before it, and no lower than the first |

Each slice plays as recorded, whatever the note: the sample's `Tune` and `Cents`, a slice's own
`:slice tune` and the track's `Pitch` still move it.

So a break cut in 16 plays back in order from `C-3` up to `D#4`, and a phrase of notes is a chop:

| Row | Plays |
|---|---|
| `C-3` | The first hit |
| `D#3` | The fourth |
| `C-3` | The first again |
| `F-3` | The sixth |

Anything that writes or moves notes now moves the chops: a note generator, a chain's transpose, an
`ARP` with `Retrig` on, and notes played from the keys.

The track's `Slice` and an `SLI` on a row are where the notes count from, so `SLI 08` on a row has
`C-3` play the ninth slice there. A step can turn it on and off with `SKEY`.

| Command | Does |
|---|---|
| `:slice 16` | Cut it into 16 of the same length |
| `:slice transients` | A slice at each hit, as its `Sens` finds them |
| `:slice beat 1/16` | A slice each sixteenth, at the tempo or its bars |
| `:slice silence` | A slice at each sound after silence |
| `:slice clear` | Play it whole again |
| `:slice gain -3` | This slice's own gain, in dB |
| `:slice pan -25` | Its own pan, from -50 at the left to 50 at the right |
| `:slice tune 7` | Its own tune, in semitones |
| `:slice reverse on` | Play it backwards, or `off` forwards |
| `:slice fade 10ms 0.2` | Its own fades in and out |

### A slice's own settings

Each of a slice's own settings on its own, as `:slice gain`, plays it as the sample does again; one
it doesn't have is the sample's.

They change the slice the sample page's cursor is in, or, elsewhere, the one the track's `Slice` is
on.

### Slicing again

Slicing again moves each step's `SLI` to the new slice holding the sound it played, so a phrase
keeps its chops, and `u` takes back the slices and the steps together.

`Play`'s `Thru` plays from the slice on past its end to the sample's, as tracker-ce's Play Thru
does.

### Where the slices fall

| Command | A slice starts |
|---|---|
| `:slice transients` | Where each sound does, as the sample page's `w` stops |
| `:slice beat` | By note lengths, from `1/1`, a bar, to `1/128` |
| `:slice silence` | At each sound after 50 ms of silence |

With `:slice transients`, silence before the first hit isn't a slice of its own. `Sens`, on the
sample page's settings row, says how many it finds.

`:slice beat` cuts at the song's tempo, or by the sample's own length if `:sample bars` says how
many bars it is; with no length it cuts sixteenths.

For `:slice silence`, silence is 48 dB under the sample's peak or quieter. It's for one-shots
recorded one after another.

### Slicing a range

A range before `:slice`, as Vim's ranges of lines, re-slices only the slices inside it, and leaves
the rest as they were.

`:'a,'b slice 8` cuts the slices from the one `a` names to the one `b` names into 8.

`:'<,'>slice transients` slices the last selection on the sample page, which `:` there starts the
line with. `%` is the whole sample.

A slice's own setting with a range changes every slice starting in it, as `:'a,'b slice gain -3`.

### Finding a slice

`K` on `Slice`, or on a step's `SLI`, lists the slices with where each starts, and `g d` on a step's
`SLI` shows that slice on the sample page; `Ctrl-o` comes back.

## Marks

A letter, `a` to `z`, can name a slice, as Vim's marks name lines, and a step can lock a slice by
its letter, `SLI 'a`, rather than its number.

The letter stays with its slice as slices before it come and go and its number changes, so the step
keeps playing the same chop. One letter names one slice, and a slice can have several.

The slice here is the one the sample page's cursor is in, or elsewhere the one the track's `Slice`
is on.

| Command | Does |
|---|---|
| `:mark a` | Name the slice here `a` |
| `:mark a 03` | Name slice `03` `a`, its number in hex as `SLI` shows it |
| `:marks` | List the letters in the order of their slices, to go to one |
| `:delmarks a-c` | Take letters off, as `a b`, `abc` or `a-c` |
| `:delmarks!` | Take every letter off |

Slicing again moves each letter to the new slice holding its slice's start, and
`:slice clear` takes them all off. Splitting a slice leaves its letters on the
part before, and joining two gives the one left the other's letters. Each is
one undo step with the slicing.

### Locking a slice by its letter

`K` on a step's `SLI` lists the letters first, as `'a  03  0.214 s`, to lock by, and then the slices
by number, each with its letters.

A step's `SLI 'a` shows as `'a`, and `=` and `-` move it to the next or previous letter. Two hex
digits typed over it lock by number again.

If no slice is named `a`, the step keeps the letter and plays the track's own `Slice`, as if it had
no `SLI`; the status line says so.

## The sample page

`Space 0` shows the current track's sample as a big waveform, to hear it, slice
it, name its slices and set its points by eye and by ear; `Ctrl-o` comes back.
**The sample editor** has its keys.

## Names

`:name BD` names the current track, in place of its number. `:name` on its own clears it.

A name is two characters, a letter then a letter, a digit, `-` or `_`, as `BD`, `S2` or `H-`, so
it's always one token of a kit line (**A kit line**, in the editing guide). Anything else is
refused, saying why, wherever a name comes from, a kit's file included.

Two tracks of one group can't have names that differ only by case.

On a group's own track it takes up to five letters or digits, as `:group name` does, so
`:name drums` names the group `DRUMS`.

## Kits

A kit fills tracks in one go. It is a file in a kit folder, such as
`~/Music/vimtracker/kits/909.ron`:

```
(
    format_version: 1,
    name: "909",
    source: "Ableton Core Library",
    category: "Drum Machines",
    sounds: [
        (label: "BD", name: "Kick 909", path: "../drums/kick.wav",
         variants: ["../drums/kick 2.wav"]),
        (label: "CH", name: "Closed Hat", path: "../drums/hat.wav",
         choke: Some(1)),
        (label: "OH", name: "Open Hat", path: "../drums/open.wav",
         choke: Some(1)),
        (path: "../drums/fx.wav", gain: -3.0, tune: 12),
    ],
)
```

A kit is a list of sounds to choose from, so it adds no tracks of its own. Use one with `:kit 909`,
or choose it from `:kit`, then `:sample` on a track lists its sounds first, by label and name, under
the kit's name.

Choosing one puts it in the bank and on this track, and its label becomes the track's name.

### A kit's fields

Paths are relative to the kit file, or absolute, or start with `~/`, or name a place in Ableton
Live's Core Library, as `live:Samples/One Shots/Drums/Kick/Kick 909.wav`, found in the newest Live
in `/Applications`.

Only `format_version`, `sounds`, and each sound's `path`, are needed.

A kit's `name` is its file's name if it doesn't say, and a sound's is its file's. `source` and
`category` say where it came from and what kind it is.

`format_version` is `1`: a kit without it, from before kits carried edits, or of another format, is
refused, saying so, and is made again with `:kit save` or the Ableton import.

For each sound:

| Field | Is |
|---|---|
| `label` | The track's name, two characters, such as `BD` |
| `variants` | Other tones of the sound |
| `layers` | Velocity layers, soft to hard |
| `choke` | A choke group, `Some(1)` to `Some(16)`, as open and closed hats share |
| `gain` | In dB |
| `tune` | In semitones, up to 48 either way |
| `edit` | Its whole edit, as `:kit save` writes it, gain and tune in it |

### A kit's sounds in the bank

A sound joins the bank with its label, its name, its gain and its tune, which it keeps on whatever
track plays it, and its track takes its choke group, whether `:kit 909 all` puts it there or
`:sample` chooses it.

A sound already in the bank, the same file played the same way, isn't added twice, while one file
tuned two ways, as a kit's toms can be, is two samples.

A variant or a layer can be chosen in its sound's place from `:sample`, opening the kit's file
there; otherwise they don't yet change what you hear.

### Kit commands

| Command | Does |
|---|---|
| `:kit` | Choose a kit, or load its sounds as tracks |
| `:kit 909` | Choose sounds from that kit |
| `:kit path/drums.ron` | Choose sounds from a kit file anywhere |
| `:kit 909 all` | Put every sound on tracks from the first, in order |
| `:kit save breaks` | Save the bank as a kit, `breaks.ron` |
| `:kit! save breaks` | The same, writing over a kit of that name |

`:kit save` keeps every sample in the bank, in order, with its label, its name and the choke group
of the first track playing it.

A sample with more than a gain and a tune, sliced, marked, looped or trimmed, keeps its whole edit,
so a sliced break saved as a kit comes in sliced in any project, with its marks and each slice's own
settings.

Its files' paths are relative to the kit where they're inside its folder, and absolute otherwise. A
kit's own edit of a sound comes before the file's default or its markers (see **A file's default**).

`all` puts each sound in the bank, keeps a track's other settings, leaves later tracks alone, and
adds tracks if it has more sounds than you have. If it replaces a different sample, the status line
says which, and `u` undoes the whole load.

### Starting from a kit

`:kit` is also the quick way to start a project from a kit, as Ableton's Extract Chains turns a drum
rack's pads into tracks. `l` opens a kit to its sounds, and you mark the ones you want.

`Space` or `x` marks the sound under the cursor, or takes its mark off, and goes on to the next, so
`4x` marks four. `a` marks every sound in the kit, or takes the marks off if they're all marked.

A marked sound's pad has a tick, and the title says how many are marked. Marks stay in one kit, so
marking a sound in another starts again there, and a sound whose file has gone can't be marked.

Moving onto a sound plays it, as in `:sample`, and `A` stops that or starts it again in both;
marking plays only the sound the cursor moves on to.
<!-- ANCHOR_END: top -->
<!-- ANCHOR: rest -->

`Enter` loads the marked sounds, or the one under the cursor if none are, as new tracks after the
last, so nothing is written over. One `u` undoes the whole load.

Each track plays one sound and is named by its label, such as `BD`, with its choke group, and the
sound joins the bank with its gain and tune, as choosing it from `:sample` gives.

The new tracks go in the first group with no tracks, named after the kit by its first word, up to
five characters:

| Kit | Group's name |
|---|---|
| `909 Core Kit` | `909` |
| `Rytm Analog` | `RYTM` |
| `Kit-808` | The kit's category, or `DRUMS` |

A first word that only says it's a kit, such as `Kit` in `Kit-808`, gives way to the kit's category,
or `DRUMS`.

The group is folded (see **Folding a group** in **The Sound page, output and groups**), and
`:group name` renames it. If every group already has tracks, they go in none, and the status line
says so.

If the new tracks have a kick, a snare or a hat, by their labels as `S` with `Grids` reads them, a
list offers to start a beat.

`Enter` on `Grids` writes a beat from Grids' map on the first kick, snare and hat, each its own
part, as `S` with `Grids` across them would, and `Esc` or `None` leaves the tracks empty.

The beat is a `u` of its own, and `S` on its notes changes it.

| Keys | Does |
|---|---|
| `l` on a kit | Open it to its sounds |
| `Space` `x` | Mark this sound, or take the mark off, and go to the next |
| `a` | Mark every sound in this kit, or take the marks off |
| `A` | Stop or start playing each sound the cursor moves onto |
| `Enter` | Load the marked sounds, or this one, as new tracks |
| `Enter` on a kit | Use it, for `:sample` to list first |
| `L` on a kit | Put every sound on tracks from the first, as `all` does |

## Kit and sample folders

Where kits, samples, presets and files' defaults are found, and the few settings
below, are set for this machine in `~/.config/vimtracker/settings.ron`, made the
first time the program runs:

```
(
    kits: ["~/Music/vimtracker/kits"],
    samples: ["~/Music/vimtracker/samples"],
    presets: "~/Music/vimtracker/presets",
    defaults: "~/Music/vimtracker/defaults",
    memory_mb: 2048,
    render_disk_mb: 4096,
    describe: false,
    auto_warp: true,
)
```

| Setting | Is |
|---|---|
| `kits`, `samples` | Lists of folders, looked through in order |
| `presets` | One folder, made the first time a preset is saved |
| `defaults` | Another, made the first time `:sample default` keeps one |
| `memory_mb` | How much memory samples may take |
| `render_disk_mb` | How much disk renders may |
| `describe` | Whether `Space d`'s line shows |
| `auto_warp` | Whether a loop joining the bank is auto-warped |

Changes are read the next time the program starts.

In `kits` and `samples`, a folder that isn't there is passed over. `:kit 909` opens the first
`909.ron` found, and `:kit save` saves in the first folder.

For `presets`, see **Presets** in **Gen, the Macros page and presets**, and for `defaults`, **A
file's default**. A file without either keeps its default.

For `memory_mb`, see **Long samples and memory**, for `render_disk_mb`, **Freezing**, and for
`auto_warp`, **Auto-warp**.

`Space d` and the Audio page's `Describe` row write `describe` back here, changing that one line and
leaving the rest as you wrote it.

### The kit list

`:kit` opens the kit folders as a tree, with the first one open, and opens on the kit in use. Beside
the list are the sounds of the kit under the cursor, each with its label, its name and its waveform.

`Enter` uses the kit, as `:kit 909` does, and `L` puts its sounds on tracks, as `:kit 909 all` does.

`:kit` takes a kit's path in its folder, such as `:kit Ableton/Drum Machines/909 Core Kit`.

## Kits from Ableton Live

If you have Ableton Live, run this in a terminal to make a kit of each of its
drum racks:

```
vimtracker kits import-ableton
```

It reads the newest Live in `/Applications` and writes into the first kit folder, under `Ableton`, a
folder for each kind of rack.

The kits name Live's samples by their places in its library, as `live:Samples/...`, so nothing is
copied and the kits play with whichever Live is installed, Suite or Standard, this version or the
next.

Each pad becomes a sound, named and labelled from its name and its sample, with its choke group, its
level and tune, and the other tones and velocity layers it has. Pads that play a synth are left out.

Run it again after Live updates: it replaces the kits it made, and leaves anything else alone. To
change one of its kits, copy it out of the `Ableton` folder first.

A library and a folder to write to can be given:

```
vimtracker kits import-ableton "/path/to/Core Library" ~/kits/Live
```

A library other than the newest Live's in `/Applications` is named by its full
paths, as songs couldn't find it by its place.
<!-- ANCHOR_END: rest -->
