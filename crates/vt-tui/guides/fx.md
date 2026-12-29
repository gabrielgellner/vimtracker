# FX commands

Each step has three FX slots, to the right of its gate. A slot is a command and a hex value.

| A slot holding | Shows |
|---|---|
| A setting that sweeps, like `CUT` | Four digits |
| One on the level scale, like `VOL` | Two digits |
| A list's value, like `1BITS` | Two digits |
| An event, like `DEL` | Two digits, in the events' colour |
| A lock the track doesn't have | Grey |
| Nothing | Faint dots |

A setting that sweeps, like `CUT`, shows four digits, `CUT   4080`: the bold pair is the value you
type, and the dim pair after it is a fine part, for dialling in between two values.

One on the level scale, like `VOL`, `LEV`, `SNA` and `SNB`, is two digits, as a quarter of a dB is
its step, and so are a list's value, like `1BITS`, and an event's, like `DEL`.

An empty slot is faint dots, `···   ··`, with no value.

### Choosing a command

`K` on a slot lists the commands this track has, in categories as an LFO's `Dest` is: the filter,
the output, the voice, each slot's effect, then the events.

| Keys | Does |
|---|---|
| `K` | List the track's commands, searching |
| `Enter` | Take the command found |
| `Esc` | Go to the list, to browse the categories |

It opens searching, so `send b` or `decay` finds its command. Type the value next, or choose it from
the list that follows a list setting, a `CND` or an `ACU`.

### Choosing from a list

A list's value is its choice's place in hex. So choosing a list, as a `THIN`, a `GRV` or a filter's
`FTYP`, on an empty slot goes on to its choices by name, each with its two digits and what it does
where the setting says.

`Enter` writes the command and the choice as one change. `Esc` there leaves the slot as it was.

Chosen over another command, it lists them too, whatever value the slot held; only the same command
chosen again keeps its value.

`K` on a list's value lists its choices again. The status line names the choice the value is.

### Typing a command

To type one instead, press `i` on the slot, type its label, such as `CUT` or `2FDBK`, and press
`Enter`, then type the value, such as `40`. A label that isn't on the track opens `K`, searching for
what you typed.

A slot only takes effect once its value is typed. The status line names what the cursor is on and
its value in real units, such as `Filter: Cut, 1.21 kHz`.

### The fine digits

The fine digits are a field of their own: `l` goes from the value onto them, and passes them by on a
list or an event, which have none. There:

| Keys | Does |
|---|---|
| `=` `-` | Move the fine part by one |
| `+` `_` | Move it by 16 |
| Two digits in Insert or after `r` | Set it |
| `x` | Set it back to `00` |

`=` and `-` carry into the value past `FF` or below `00`.

The value's own digits keep the fine part as they change, and stop at the top, where the fine part
is `00`. A new value starts with none.

A ramp from the shape panel fills the fine part too, so it moves evenly even between two values a
step apart.

A list's value can't glide, so `~` goes between lock and hold.

## Values and their marks

| Command | Sets |
|---|---|
| `LEV` | The fader, the track's `Level`, on the level scale |
| `VOL` | Gain on top of the fader. `E0` is 0 dB, and starts there |
| `PAN` | Pan: `00` is left, `80` centre, `FF` right |
| `CUT` | Filter cutoff, from 20 Hz to 20 kHz |
| `RES` | Filter resonance |
| `MODE` | The filter's mode, by its place: see the Sound page's guide |
| `KTRK` | The filter's `Key track` for the row: `00` off, `01` on |
| `FTYP` | The filter's type, by its place: `00` LP, `01` HP, `04` Ladder, `09` OB-X |
| `FDRV` | The filter's `Drive` |
| `FPCH` | The filter's `Punch`, which the clean types hear |
| `SAFE` | The filter's `Safe`: `00` off, `01` on |
| `LCUT` | The utility high-pass after the filter: `00` off |
| `HCUT` | The utility low-pass after the filter: `FF` off |
| `SNA` | Send to return `A` |
| `SNB` | Send to return `B` |
| `PNCH` | A voice's setting, by its own label, like Punch on `Kick` |
| `ACC` | A voice's Accent, how hard it's struck |
| `SMP` | A sampler's sample, by its number in the bank. `00` is none |
| `SLI` | A sampler's slice. `STA`, `SLEN`, `PLY`, `SREV`, `SLP`, `SKEY` too |
| `2FDBK` | A slot's setting, by the slot's digit and its label, below |
| `PTCH` | Pitch: `80` as played, a semitone a step, cents in the fine part |
| `LEN` | Gate, for rows with no length of their own. `80` is half |
| `LDLT` | Gate up or down from a note's own: `80` none, `00` half off |
| `VDLT` | Velocity up or down from a note's own: `80` none, `90` adds `10` |
| `VRNG` | How far below `7F` velocity `01` plays: `00` 0 dB, `18` 24 dB, `30` 48 dB |
| `GRV` | The step's groove: `00` the project's, `01` Straight |
| `RATE` | The step's speed: `00` 1/32, `02` 1/16, `04` 1/8, `06` 1/4 |
| `QNT` | Nudges brought to the grid: `00` none, `80` half, `FF` all |
| `JMP` | The chance this step plays any row of the window: `00` none, `FF` every |
| `DLP` | Dice loop: `00` off, `01` to `10` steps, `11` 32, `12` 64 |
| `DMU` | Dice mutate: `00` a locked loop, `FF` fresh dice |
| `DJMP` | Dice jump: the chance of another step's dice in the loop |
| `ORD` | The order by name, in place of the phrase's own: `00` its own |
| `REV` | The walk the other way up, `01`, or as written, `00` |
| `ORDX` | The order's first number: `00` the phrase's own, `01` to `10` |
| `ORDY` | The order's second number: `00` the phrase's own, `01` to `10` |
| `PLEN` | Rows the order walks, up or down from the loop's: `80` is none |
| `PSTA` | The row the order's window starts on, rows on from the first |
| `CDLT` | Every row's chance up or down: `80` none, `40` half, `00` none play |
| `CTGT` | What a row's chance decides: `00` the whole row, `01` each pulse |
| `THIN` | How `CDLT` thins: `00` Random, `01` Chance, `02` Beats, `03` Spread |
| `CUE` | A new window or lane waits for its loop, `01`, or moves at once, `00` |
| `CORD` | The chain's order from the next phrase on: `00` forward, `01` reverse |
| `CJMP` | The chance each of the chain's next phrases is any of its phrases |
| `GLD` | How long a tie glides into the next note: `00` off, `80` about 60 ms |
| `OSC` | A synth's `Phase` for the row's note: `00` Free, `01` Reset |
| `VMOD` | The track's `Mode` for the row's note: `00` Mono, `01` Legato |
| `GMOD` | The track's `Glide mode` for the row's note: `00` Ties, `01` Always |
| `1BYP` | Switch slot 1 out, `01`, or back in, `00`. `2BYP` to `4BYP` the others |
| `1TYPE` | A `Distort`'s or `Chorus`'s type: `00` Soft or Chorus, by its place |
| `1MODE` | A mode: `Clouds`' `00` Granular to `03` Spectral, `Beads`' `01` Delay |
| `1QUAL` | `Clouds`' or `Beads`' quality: `00` the cleanest, `03` the longest |
| `1OVS` | `Reel`'s oversampling: `00` 4x, `01` 8x |
| `DEP4` | Mod 4's depth: `80` is none, as on the Mod page. `DEP5` `DEP6` too |
| `DEP2` | An envelope's depth. `DEP1` `DEP3` too, but not the notes' shape |
| `PHS4` | An LFO's phase, or its axis: `00` to `FF` is a turn. `PHS5` `PHS6` too |
| `DFM4` | An LFO's deform, or its chaos: `80` is none. `DFM5` `DFM6` too |
| `POL4` | Mod 4's polarity: `00` one way, `01` both. `POL5` `POL6` too |
| `POL2` | An envelope's polarity. `POL3` too, but not the notes' shape |
| `SHP4` | An LFO's shape: `00` Sine, `01` Tri, `04` Square. `SHP5` `SHP6` too |
| `LMOD4` | An LFO's mode: `00` Free, `01` Trig, `02` Hold. `LMOD5` `LMOD6` too |
| `FADE4` | An LFO's fade: `16` Off, below out, above in. `FADE5` `FADE6` too |
| `SMOD3` | A Steps slot's mode: `00` Trig, `01` Free, `02` Note |
| `LOOP3` | A Steps slot's loop: `00` Once, `01` Loop, `02` Bounce, `03` Shuffle |
| `FROM3` | The step a Steps slot loops from: `00` the first to `0F` the 16th |
| `CRV2` | An envelope's curve: `00` Exp, `01` Lin, `02` Snap. `CRV1` `CRV3` too |
| `HOLD2` | An AHD's hold: `00` none, up to 2 s at `FE`, and the note at `FF` |
| `PEAK2` | A drum envelope's peak, on its times' scale, as a macro turns it |
| `RTCH2` | A drum envelope's strikes: `00` one, `07` eight |
| `ALIM` | The accumulator's `Limit`: `00` Wrap, `02` Bounce, `04` Hold, `05` Random |
| `AADD` | When an `ACU` adds: `00` Row, `01` Pulse, `02` Retrig |
| `ARST` | The accumulator's `Reset`: `00` Chain, `01` Play, `02` 1 loop, `11` 16 |
| `AMOD` | The arpeggio's mode: `00` Up, `01` Down, `04` Random |
| `EATK2` | An envelope's attack: `00` none, `01` 1 ms to `FF` 8 s. `EATK1` `EATK3` too |
| `EDEC2` | An envelope's decay, on the same times. `EDEC1` the notes', `EDEC3` too |
| `ESUS2` | An envelope's sustain: `00` none, `64` all. `ESUS1` `ESUS3` too |
| `EREL2` | An envelope's release, on the same times. `EREL1` `EREL3` too |
| `BODY2` | A drum envelope's body: `00` none, `64` all |
| `CLR2` | A gate's colour, how far it closes the filter: `00` none |
| `RATE4` | An LFO's or Steps' rate, faster up the scale. `RATE5` `RATE6` too |
| `LEN3` | A Steps slot's length: `00` one step, `0F` sixteen |
| `MUT3` | A Steps slot's mutate: `00` none, `64` every value drawn again |
| `SMTH3` | A Steps slot's smooth: `80` steps, above glides, below plucks |
| `JMP3` | A Steps slot's jump: `00` none, `64` every step |
| `SPR3` | A Steps slot's spread: `32` even, `00` the bias, `64` the ends |
| `BIAS3` | A Steps slot's bias: `80` none, below low, above high |
| `MAC1` | Macro 1, and every setting it turns, each along its range |
| `MAC2` | Macro 2. `MAC3` `MAC4` `MAC5` `MAC6` `MAC7` `MAC8` the others |
| `LLEN1` | FX 1's lanes' length, rows up or down: `80` is none. `LLEN2` `LLEN3` too |
| `LRAT1` | FX 1's lanes' speed: `÷` slower, `×` faster. `LRAT2` `LRAT3` too |
| `LSTA1` | FX 1's lanes' first row, rows on from their own. `LSTA2` `LSTA3` too |
| `LJMP1` | FX 1's lanes' chance of any row they're heard for. `LJMP2` `LJMP3` too |
| `LHLD1` | FX 1's lanes' chance of the row before again. `LHLD2` `LHLD3` too |
| `LORD1` | FX 1's lanes' order, `00` Forward as `CORD`'s list. `LORD2` `LORD3` too |
| `LREV1` | FX 1's lanes' walk the other way up, `01` On. `LREV2` `LREV3` too |

### Locks for a voice or an effect that's away

Each voice has its own settings, and the track keeps every voice's values, so changing voice and
back loses nothing. A lock for a voice the track isn't playing, or an effect no longer in its slot,
is drawn faint and does nothing until its voice or effect is back.

### A mod slot's own settings

A mod slot's own settings, its times, levels and rates, its lists and its odd times, end in the
slot's number, as `EDEC1` is Mod 1's decay and `SHP4` Mod 4's shape. `K` lists each under its slot
while the slot's type has it.

A lock on another type, as `SHP4` once Mod 4 is an envelope, is drawn faint and does nothing.

Each is heard from its row to the track's next note, as any lock is, and one on a note's row is that
note's from its start, so `EDEC1` per step is an Elektron box's amp decay per trig.

A swapped wave or mode carries on from where the slot is: see the Mod page's guide.

### Length up or down

`LDLT` is for lanes. A note's length is its row's own, in its gate cell, or the track's `Gate`, and
`LDLT` adds to it as the note starts, as an LFO adds to what a step sets, from `1%` to `100%`.

In an FX column with a lane of its own, its values drift against the notes, so the same row plays
short on one pass and long on the next: an articulation that moves on its own. See **Note entry**.

### Velocity up or down

`VDLT` is its twin for velocity. It adds to each note's own velocity as the note starts, a step of
`VDLT` a step of velocity, kept from `00` to `7F`.

| `VDLT` | Does |
|---|---|
| `90` | Adds `10` |
| `70` | Takes `10` off |
| `00` | Plays every note silent |
| `FF` | Plays every note full |

The note keeps what's written, and a note that's sounding keeps the velocity it started with.

| Where | It is |
|---|---|
| On a step, `VDLT 90` | One note louder without rewriting it |
| In a lane of its own | An accent pattern that drifts against the notes |
| Glided | A crescendo |

Glided, `VDLT 40g` to `VDLT C0` many rows on, it's a crescendo, each note on the way getting its own
share. In a lane of its own, the accent pattern is a column of `VDLT`s.

A mod slot's `Dest` lists it too, for an LFO's swells. It starts from the track's `Velocity`, on the
Sound page's Play device, which the Roto has as a knob, for dynamics played live.

On `Acid`, velocity only says whether a note is accented, at `70` or above, so a `VDLT` that takes a
note across `70` switches its accent on or off, and does nothing else.

### Velocity range

`VRNG` is how far apart those velocities are in level: velocity `01` plays this many dB below `7F`,
evenly in dB between, a dB a step.

| `VRNG` | Velocity `01` plays |
|---|---|
| `00` | 0 dB below: velocity leaves the level alone |
| `18` | 24 dB below, where a track starts |
| `30` | 48 dB below |

It's read as a note starts, so `VRNG 30` on a row makes that note's velocity count for twice as much
as `18` does, and a lane of it or an LFO widens and narrows the dynamics as they play.

It starts from the track's `Vel range`, in the Play device's title.

### An effect's settings from a step

A slot's settings can be set from a step, the same way as the rest, while the slot holds an effect.
Each is its slot's digit and a short label, like `1AMNT` or `2FDBK`, and `K` lists them under the
effect's group with the names they have in an LFO's `Dest`, like `1 Amount`.

`Bits` takes its place among the depths, from 2 bits at `00`, so `04` is 6 bits.

A step's setting belongs to that effect, and a mode's to that mode:

| Lock | Does |
|---|---|
| `2FDBK` | Nothing once slot 2 holds a Reverb |
| `1BITS` | Waits for `Crush` |
| `1TONE` | Waits for a pedal |

Some settings are set from a step too, though they're in the slot's title:

| Command | Sets |
|---|---|
| `1TYPE` | The `Type` of a `Distort` or `Chorus` |
| `1MODE` | The `Mode` of `Clouds` or `Beads` |
| `1QUAL` | The `Quality` of `Clouds` or `Beads` |
| `1OVS` | The `Oversampling` of a `Reel` |

A change while a sound plays fades through, so it doesn't click (see **The FX page and its
effects**).

The `Type` of a `Comp`, the `Mode` of an `LPG` or `Comb` and a `Source` aren't set from a step.

### Where the values start

`ACC`, `SMP`, `SLI`, `STA`, `SLEN`, `PLY`, `SREV`, `SLP` and `SKEY` are in **Sounds, samples and
kits**.
`LEV`, `VOL`, `SNA` and `SNB` are on the level scale in **Phrases and chains**.

The others start from the values on the track page, `Space 5`, each time playback starts from the
top. An LFO on that page keeps moving a value around wherever a step has put it. See **The Sound
page, output and groups** and **The Mod page, envelopes and LFOs**.

### Marks

Each value has a mark beside it, which says how long it lasts:

| Mark | Lasts |
|---|---|
| `󰌾` `.` lock | The default. Until the next note or that command's next value |
| `󰐃` `h` hold | Until playback next starts from the top. A lock returns to this |
| `󰸀` `g` glide | Slides to the next value of that command in the slot |

The grid draws each mark as its glyph, the lock dim and the others in the value's colour. The letter
is how a step's text and the command line write it.

A glide wraps through the phrase's loop to find its value.

Press `~` on a value to cycle its mark, or in Visual to give every value selected the mark after the
first one's, and `.` repeats it. A value typed into an empty slot copies the mark of the nearest
value above it.

A note that a failed `CHA` skips, an `OFF` and a `RET` don't end a lock, as the same note is still
sounding.

A note doesn't stop a glide, so a sweep can cross notes, and a glide's last row uses its own mark,
so ending on a lock jumps back at the next note. With no other value to slide to, a glide stays
where it is, as a lock would.

An edit on the track page changes what's underneath, so you hear it straight away unless a lock or
glide is on top.

## Fader automation and relative modulation

A phrase can move the mixer two ways, as an Ableton clip's envelopes can.

### Setting the faders

**Fader automation** sets the faders themselves:

| Command | Sets the track's |
|---|---|
| `LEV` | `Level` |
| `PAN` | `Pan` |
| `SNA` and `SNB` | Sends |

While a step drives one, the fader shows the step's value, on the mixer, on the Sound page's Output
device and on the Roto, whose motor follows it, gliding as a glide does.

To keep a value after the phrase stops, give it `h`: a hold lasts until playback starts from the top
again, through the transport stopping, the chain moving on to a phrase with nothing for it, and the
track being muted, as its steps still run underneath. A lock lasts until the next note.

### Moving up and down from the fader

**Relative modulation** moves what's heard up and down from the fader, wherever the fader is: `VOL`,
a stage on top of the fader, and a mod slot's `Dest` on `Vol`, `Pan`, `Send A` or `Send B`.

The fader stays where it is, and what's heard is a thin mark beside it: a line across the mixer's
fader, and the mark in the Output device's bars.

A mod slot can't move `LEV`, as `Vol` is where it moves the volume.

### Taking a fader over

Moving a fader by hand while the steps drive it, with `=` `-` `+` `_`, the wheel, `i`, `x` or a Roto
knob, takes it over: from then that fader of that track is yours, and the steps' values for it
aren't heard. It moves from where it was heard, so it doesn't jump. The others carry on following
their steps.

A taken fader has `󰝁` after its value on the mixer and after its name on the Sound page, and the
status line says `taken over from the steps`.

| Keys | Gives back to the steps |
|---|---|
| `Space e` | The cursor's track's faders |
| `Space E` | Every track's, as Live's Re-Enable Automation does |

Faders given back are heard at once where the steps have them now.

A takeover isn't an edit, so `u` doesn't give it back, it isn't saved, and opening a song gives
every fader back. Playing from the top leaves it.

## Things that happen once

These have no mark.

| Command | Does |
|---|---|
| `DEL` | Delay this step by `xx` units |
| `KIL` | Cut the note after `xx` units |
| `OFF` | Start the envelopes' release after `xx` units |
| `RET` | Retrigger every `y` units, `x` fading or swelling each: see below |
| `CHA` | Play the note and its locks with a chance of `xx` out of `FF` |
| `CND` | Play the row only when condition `xx` holds: see **Conditions** |
| `ACU` | Move the row's note on each time it plays: see **Accumulators** |
| `ARP` | Go round the note, `x` up and `y` up: see **Arpeggios** |
| `RND` | Vary the note, or the lock to its left, by chance: see **Variations** |
| `SED` | Reseed the track's dice with `xx` from this row: see **Reseeding** |
| `SLD` | Slide the row's locks to the next note's values: see **Slides** |
| `REC` | Record into the track's sample for `xx` steps: see **Recorder trigs** |

A unit is a sixth of a step, so `DEL03` delays by half a step. The step is the track's own, so on a
track at `1/8` it's half an eighth. They count from where the note starts, after the groove and the
row's nudge, and so does `CHA`, which goes with the note whichever column it's in.

### A retrig's fade or swell

A `RET` with `y` of `0` doesn't retrigger. Its `x` is its fade or swell:

| `x` | Each repeat |
|---|---|
| `0` | At the note's level |
| `1` to `7` | Fades, `0.9` down to `0.3` times as loud as the one before |
| `8` to `F` | Swells, `1.1` up to `1.8` times as loud, never past full |

So `x` builds on itself from hit to hit, an even step in dB. It moves the level of each hit, not its
velocity, and an `Acid` ignores it: its hits all play at the note's own level.

### Events go with their note

A `KIL`, `OFF` and `RET` go with their row's note, as a retrig goes with its trig on Elektron's
machines. When the note doesn't play, because a `CHA` or a `CND` failed or `CDLT` thinned it, its
cut, its release and its hits don't either, so the note before it carries on as if the row weren't
there.

On a row with no note they cut, release or strike again the note already sounding.

### The seed

Use `:seed 3A9F12C4` to choose which results `CHA` and `RND` give, or `:seed` alone for a new one at
random, as one undo step. The seed is hex, as the project page shows it, in either case, so
`:seed 42` is `0x42`.

## Slides

`SLD 01` makes its row's locks slide rather than jump, as the Analog Four's parameter slide does.
Each one starts at its value as the row plays and arrives at the value the next note will have just
as that note starts. So `CUT 40 SLD 01` on one note and `CUT C0` four rows on sweeps the filter up
over the four rows. `SLD 00` is off.

### Where a slide goes

Where the next note has no lock of a setting, the slide goes back to the track's own value, where a
lock would return.

Where the next note locks a setting this row doesn't, it slides in from where it is now, so `SLD 01`
alone on a row glides into the next note's locks.

A row with no note on the way that locks the setting is where that setting's slide ends, as its lock
is the next change.

### What slides

Only settings that sweep slide: a list or a switch, like `FTYP` or `KTRK`, jumps as it would. A
value marked hold or glide keeps its own mark.

A row whose note a `CHA`, a `CND` or `CDLT` drops skips its locks, and its `SLD` with them.

A `MAC` lock slides too, and moves what its macro holds along with it.

### Reading ahead

The slide reads ahead through the phrase as it's playing, wrapping round its loop, and lands where
it was aimed if the next note is skipped or a window turns under it.

With `Cue` on, a turned window waits for the loop, so the rows it reads ahead are the rows that
play.

A column with a lane of its own isn't read ahead, and its value jumps as its row plays.

## Conditions

`CND` plays its row only some of the time, as Elektron's trig conditions do, so a loop can change
from pass to pass without each variation written out.

Choose `CND` with `K` and then its condition from the list that follows; `K` on its value lists them
again, and `=` and `-` step through them.

| Value | Name | Plays the row |
|---|---|---|
| `12` to `88` | `1:2` to `8:8` | On pass `x` of every `y` |
| `01` `02` | `FILL` `!FILL` | While fill is on, or off |
| `03` `04` | `PRE` `!PRE` | When this track's last condition passed, or not |
| `05` `06` | `NEI` `!NEI` | Likewise for the track to the left |
| `0B` `0C` | `GAP` `!GAP` | Where the track to the left starts no note, or one |
| `07` `08` | `1ST` `!1ST` | The first time round only, or every time after |
| `09` `0A` | `LST` `!LST` | The last time round before moving on, or not |
| `92` to `9F` | `>2` to `>15` | From pass `n` on, so a part joins and stays |
| `A2` to `AF` | `<2` to `<15` | Only before pass `n`, so a part drops out |
| `B0` to `BF` | `>16` to `>31` | From pass 16 to 31 on |
| `C0` to `CF` | `<16` to `<31` | Only before pass 16 to 31 |
| `D0` to `FF` | `1%` to `99%` | That many times in 100, its locks with it |

So `12` plays every other pass, and `44` the last of four.

### Builds

`>` and `<` are for builds: a hat with `95` joins on the fifth pass and stays, and an intro fill
with `A3` plays the first two passes and drops out. `>2` is `!1ST` and `<2` is `1ST`. Past 15, `B`
and `C` carry on where the second digit stops, so `B4` is `>20`.

They count the same passes as the rest, so a build starts again with its chain, a section's reset,
`:reset` and the track's `Reset`, and a section with `Rpt 8` builds across its repeats unless its
Start is `reset`.

`PRE` and `NEI` chain other rows to a built one. In the list, `K`, they're under **From** and
**Until**.

### The last pass

`LST` plays its row on the last pass of its phrase before the track moves on to another phrase or
chain, and `!LST` on every pass but that one, so a fill can lead into what comes next.

The track moves on when its chain's next place has another phrase, when the section ends and the
next gives the track another chain, and when something queued lands by the pass's end: a chain
launched on the track, or a stop, and a loop of sections waiting for its line.

What's queued counts as it's queued, as on Elektron's machines, so a launch in the middle of a pass
makes it the last.

A chain of one phrase that loops in its section, or a section looping on its own, has no last pass,
and `LST` stays quiet until something is queued.

A reset or a realign landing by the pass's end sends the chain back to its first phrase: the
section's Start on `reset`, its `:reset`, `Space A` or `Space a` waiting, and the track's `Reset`.
That's moving on only if the first phrase is another, as playing the same phrase again isn't a
change, so in a chain of `P` and `Q` reset before `Q` plays, `LST` on `P` stays quiet.

Launching the chain playing starts it again, which isn't moving on, and nor is a window waiting for
the next pass under `Cue`.

### A chance as a condition

`D0` to `FF` are chances, Elektron's `X%`, under **Chance** in the list, in finer steps toward
either end, where they're heard most:

| Value | Chance |
|---|---|
| `D0` | 1% |
| `DE` | 25% |
| `E8` | 50% |
| `F2` | 75% |
| `FF` | 99% |

A `%` that fails skips the row's locks, as any condition does, so `CND E8 VOL 00` silences the track
half the time and leaves it be otherwise, even on a row with no note, where a `CHA` has no note to
drop and leaves its locks running.

It rolls the track's dice, from the `:seed`, the track and how far it is into its chain, as `RND`
does, so a render repeats, the dice loop loops it, and `PRE` and `NEI` follow it as they follow a
`CHA`.

### What a pass is

A pass is each time the track plays the row since its chain started, counting its own steps at its
own speed, so a phrase played twice in its chain counts two passes each time round.

Passes start again wherever the chain starts: playing from the top, a section that brings the chain
in or resets, a launch, a realign, `:reset` and the track's own `Reset`. Playing from a step counts
the passes before it, as playing up to it would.

### When a condition fails

When a condition fails, the row's note, its events and its own locks are all skipped, as Elektron
skips a trig and its locks. A column with a lane of its own keeps to its loop, and a `CND` in a lane
counts the lane's passes. With two conditions on a row, both must hold. While playing, the row under
the playhead is faint when its `CND` or `CHA` skipped it.

### Following another row

`PRE` and `NEI` read what the last `CND` or `CHA` decided, and aren't counted themselves, so after a
`1:2`, a `PRE` row plays with it and a `!PRE` row plays instead of it.

`GAP` reads what the track to the left plays rather than what it decided: its row plays only on a
step where that track starts no note, so a part written on every row fills whatever the left track
leaves out, its rests, the notes its `CHA` and conditions drop, and the steps between a slower
track's.

`!GAP` plays only where it does start one, an answer or a doubling. It's a condition like the
others, so `PRE` and `NEI` read it.

The left track's note has to have started by the time this row's is decided: one nudged or grooved
later on the same step isn't seen yet, as `NEI` doesn't see a condition decided after it. The first
track has none to its left, so its `GAP` always plays.

Nothing has passed when playing starts. `CHA` is still rolled when a condition fails it, so its
results stay the same. A failed `CHA` drops its row's note with its events and locks, as a condition
does, but on a row with no note it has nothing to drop, and the row's events and locks run.

### Moving every chance

`CDLT`, `Chance up or down`, moves every row's chance to play at once, as the Metropolix's
Probability and Elektron's track `PROB` do, so it's a density fader for the whole track. It starts
from the track's `Chance`, in the title of the Sound page's Play device, at `80`, where everything
plays as written.

| `CDLT` | Does |
|---|---|
| `80` | Everything plays as written |
| Below `80` | Scales every chance down |
| `40` | Halves each, so a `CHA 80` plays a quarter of the time |
| `00` | Plays nothing |
| Above `80` | Closes the rest of the way to always |
| `C0` | Brings in about half of what each `CHA` was missing |
| `FF` | Plays every row, a `CHA 00` too |

A row with no `CHA` counts as one that always plays and thins too, so a plain hat line loses notes
as it turns down, about as many as the turn says: `40` keeps about half.

Rows keep their order either way, so a ghost note at `CHA 40` still thins before the hat beside it
that always plays. It moves an `RND`'s chance digit the same way, so the track's variations come
more or less often with it.

A row decides with the same roll however `CDLT` is turned, so turning it up only brings notes in and
turning it down only takes them out, and a render repeats. The rows that have no `CHA` are rolled
from the `:seed`, the track and how far it is into its chain, as `RND` is, so every `CHA` keeps the
results it had.

### Chance beside a condition

A row with a condition, `CND`, plays when its condition says, as Elektron's conditions override
`PROB`, though a `CHA` on it still moves, and so does a `%`, which is a chance like any other.

`PRE` and `NEI` read what a row's `CHA` came to with its chance moved, so a `PRE` row after a
thinned `CHA` row is thinned with it: a flam stays a flam.

A row with no `CHA` that `CDLT` thins isn't a condition, and leaves what `PRE` reads as it was, so
turning the fader never changes which row a `PRE` follows. Like a failed `CHA`, a thinned row drops
its note with its events and locks.

### A row's own chance up or down

`CDLT` on a row sets it for that row: `CDLT 00` drops the row's note whatever its chance, and
`CHA 00 CDLT FF` plays it. It's read before the row's locks run, as `QNT` is, and a note there ends
the last row's lock of it first.

A lane of it is a density pattern of its own, a mod slot or a macro can move it, and the Roto has it
on the Play device's second page.

### What a chance decides

The track's `Target`, after `Chance` in the title, `CTGT` on a step, is what a row's chance decides,
as the Metropolix's probability targets a stage or a pulse.

| `Target` | A chance decides |
|---|---|
| `Row` | The whole row, as a track starts |
| `Pulse` | Each pulse and each ratchet hit on its own |

On `Row`, as a track starts, it decides the whole row: a `MLT` row's pulses and a `RET`'s hits play
together or not at all.

On `Pulse`, each pulse of a `MLT` row and each hit of a ratchet after the note rolls on its own,
with the row's chance, its `CHA`s moved by `CDLT`, or with no `CHA` what `CDLT` keeps below `80`. So
a `MLT4` row at `CDLT 40` loses some of its four notes rather than all of them, and a `RET` stutters
with gaps.

The row's first pulse decides as on `Row`, and feeds `PRE` as it would; a condition still decides
the whole row.

A pulse whose note is dropped takes its `KIL`, `OFF` and `RET`'s hits with it, while the row's later
pulses still roll their own; the row's locks run, as on `Pulse` the chance drops pulses, never the
row.

The pulses and hits after the first are rolled from the `:seed`, so a render repeats and every `CHA`
keeps the results it had.

### Which notes thin first

The track's `Thin`, after `Target` in the title, `THIN` on a step, is how `CDLT` thins it: which
notes go first as `CDLT` falls, and come in first as it rises. A row plays where its draw is below
its chance as `CDLT` moves it, and `Thin` is where that draw comes from.

| Thin | As `CDLT` falls |
|---|---|
| `Random` | Notes drop at random, as they always have, a track's start |
| `Chance` | Notes drop in order of their `CHA`, the lowest first |
| `Beats` | Sixteenths first, then eighths, then beats, the bar's first last |
| `Spread` | Every other note goes, so those left stay evenly spaced |

`Chance` is the Cirklon's knob mask: every row draws the same, half, so at `80` a row plays if its
chance is past half and doesn't if it's below, every pass the same, and `CDLT` moves where that
falls.

Give the ghost notes `CHA 4D`, 30%, and the eighths `CHA B3`, 70%:

| `CDLT` | Plays |
|---|---|
| At `80` | The eighths play and the ghosts don't |
| Below `5C` | The eighths go too |
| Up at `C0` | The ghosts come in |

A mini line's `?` on the Note column writes the row's `CHA`, so `!` and `C-3 C-3?30 C-3?70 C-3`
write a mask in one line. Rows with no `CHA` are all at 100%, so they all go together, at `40`.

`Beats` goes by where the row falls in the bar, `Spread` by the row's place among the phrase's
notes, the van der Corput order, so at half every other note plays and at a quarter every fourth.
Above `80` the same orders bring in the rows a `CHA` keeps out.

Every way but `Random` decides the same every pass, and a row's pulses and ratchet hits follow its
note.

A row `Thin` drops is dropped as any row its chance drops is: its locks and timing go with it, and a
condition reads it as it would.

It's where held `THIN` starts, so a step's `THIN` gives that row its own way, and on the Roto it's
on the Play device's `Dice` page.

### Fill

`Space l` turns fill on or off, and held, it's on until you let go. The status line says `FILL`
while it's on.

A note entered on a row that had none while fill is on, typed in Insert or recorded while playing,
gets a `CND FILL` with it, as the Hapax marks notes added while fill is held: tap `Space l`, type or
record a fill in Insert, tap it again, and the fill plays only while fill is on.

It goes in the row's first empty FX column without a lane.

| The row | Gets |
|---|---|
| Has a `CND` already | Keeps its own |
| Has no column free | The note alone, and the status line says so |

A note typed over one that's there is that note changed, and stays as it was.

### Skipping steps in a pattern

4ms' Shuffling Clock Multiplier has a `Skip` knob that drops beats from a clock in a fixed pattern,
more of them as it turns, giving more of a pattern than a clock. `CHA 00`, a chance that never comes
up, drops a row's note, and a live column of them is that knob:

**1.** On an FX column with nothing in it, select the rows, `vG`, and `S`. Choose `CHA` from the
list.

**2.** Set `From` and `To` to `00`, `Where` to `Chance`, and its `Amount` to how many rows to drop,
then `L` to keep it live.

**3.** `Space 8`, and `M` on the device's `Amount` puts it on a macro: the track's `Skip`, reaching
that column in every phrase of the track that has one.

The rows it drops come from the generator's seed, so they're the same each pass, and turning the
amount up only drops more of them, keeping those already dropped. `r` draws another pattern.

| In place of `Chance` | Drops |
|---|---|
| `Euclid` | Evenly spread rows, with `Hits` the amount |
| `Clusters` | Rows in bunches |

With `Vary` on `Each pass` it drops a new pattern every pass instead, which is `CHA` with a die on
every row. A `CND` drops whole passes, where this drops steps within one.

## Accumulators

`ACU` moves its row's note on each time the row plays, as the Metropolix's accumulator does, so a
line climbs, falls or swings from pass to pass. It moves by scale degrees with the scale on,
`:set scale=on`, and by semitones with it off. A note outside the scale lands on the next one in.

The value is signed:

| Value | Goes |
|---|---|
| `01` to `1C` | Up 1 to 28 |
| `FF` to `E4` | Down 1 to 28, so `FE` is two down |

Choose `ACU` with `K` and then how far from the list that follows; `K` on its value lists them
again.

| Keys | Does |
|---|---|
| `=` `-` | Go up and down through `00` |
| `+` `_` | Move by 7 |

The first time the row plays it's as written, and each time after, its `ACU` adds first. With
`C D E F` and `ACU 01` on the `C`, it plays:

```text
C D E F | D D E F | E D E F | F D E F
```

### The track's accumulator settings

The track's accumulator settings are the `Accumulator` device on the Mod page:

| Setting | Does |
|---|---|
| `Up` `Down` | How far from the note as written it goes, 1 to 28 |
| `Moves` | `Row` moves only its own row, `Track` every row |
| `Limit` | `Wrap`, `Bounce`, `Hold`, `Random`, or a `bi` one for both limits |
| `Adds` | `Row` once a row, `Pulse` each pulse, `Retrig` each hit |
| `Reset` | `Chain`, `Play`, or every 1 to 16 loops of the chain |

The limits are 7 unless changed.

With `Moves` at `Track`, every row on the track moves with the `ACU`s, rows without one too, so
`C D E F` plays `D E F G` the second time.

| `Limit` | At the limit |
|---|---|
| `Wrap` | Carries on from the note as written |
| `Bounce` | Turns back at the limit and again at the note |
| `Hold` | Stays at the limit |
| `Random` | Steps at random, mostly the `ACU`'s way |

`Random` steps at random, mostly the `ACU`'s way, by 1 to its amount, from the `:seed`. Each goes
between the note and the limit the `ACU` points to; the `bi` ones go between both limits, past the
note.

`Pulse` adds on every pulse of a `MLT` too, and `Retrig` on every hit of a `RET` as well.

`Reset` says when it goes back to the notes as written: `Chain`, wherever the chain starts, or
`Play`, only when playing starts.

### When an accumulator adds and starts again

A row that `CHA` or `CND` skips doesn't add, nor does a `RST`, and two `ACU`s on a row add up.

Playing from the top or from a step starts every accumulator from the notes as written, and so does
the chain starting, with `Reset` at `Chain`: a section that brings it in or resets, a launch, a
realign, `:reset` and the track's own `Reset`. A phrase played twice in its chain moves on each
time.

### Locking the accumulator's settings

`Limit`, `Adds` and `Reset` lock from a row, as `ALIM`, `AADD` and `ARST`, and a macro, a lane or a
mod slot can move them, a zone of its range for each choice.

A lock is heard from its row to the track's next note: `ALIM 04` on one row holds that row's walk at
the limit while the others wrap, and `AADD 01` adds on each pulse of that row's `MLT`.

`ARST` is read as its row plays, so a row locked to a `Reset` other than the track's starts the
accumulators again as it plays if they were counting another way.

### The note heard

The grid shows notes as written. While playing, the row under the playhead shows the note heard,
before the chain's transpose, and the status line says it on the Note column.

## Arpeggios

`ARP xy` goes round its row's note, the note `x` up and the note `y` up, as Renoise's `-Axy` and the
M8's `ARP` do, so `ARP 47` on a `C-3` plays C, E and G over and over.

With the scale on, `x` and `y` are scale degrees, as the keyboard's are, so `ARP 24` plays a triad
in any scale; with it off they're semitones. A `0` leaves that one out, for a two-note arpeggio:
`ARP 70` and `ARP 07` both go between the note and its fifth.

Type its two digits after choosing it with `K`; `=` and `-` move `y`, and `+` and `_` move `x`.

### The track's arpeggio settings

The track's arpeggio settings are the `Arpeggio` device on the Mod page:

| Setting | Does |
|---|---|
| `Rate` | How long each note is: `Tick`, a sixth of a step, or `1/128` to `1/8` |
| `Mode` | `Up`, `Down`, `Up-down`, `Up-down-inc` or `Random` |
| `Oct` | How many octaves it climbs before it starts again, 1 to 4 |
| `Retrig` | `off` only changes the pitch, `on` starts each note again |

`Tick` is the default, six notes to a step, the tracker feel. A division is as long against the
track's step as on a track at `1/16`, so on a track at `1/8` each note is twice as long, as
everything that's a share of a step is.

| `Mode` | Plays |
|---|---|
| `Up` | The note, `x` then `y`, then the same an octave up for each octave |
| `Down` | That backwards from the top |
| `Up-down` | Up and back without playing the ends twice |
| `Up-down-inc` | Up and back, playing the ends twice |
| `Random` | Any of them each time, the same in every render |

With `Oct` at 2, `ARP 00` goes between the note and its octave.

With `Retrig` off each note only changes the pitch, and on `Acid` it slides; on, each note starts
again with its envelopes, as a `RET` does.

`Mode` locks from a row as `AMOD`, and a macro, a lane or a mod slot can move it, a zone of its
range for each mode. The arpeggio takes its mode as its note starts, so `AMOD 01` on a row plays
that row's arpeggio down and the next note goes back to the track's own.

### How long an arpeggio lasts

It lasts as long as its note: through the row's pulses and any empty rows after, until the next
note, an `OFF`, a `KIL`, a rest or the note's gate closing.

A `HLD` carries it on into the note it ties into, going round from that note where it was, with that
row's own `ARP` if it has one. Any other note starts again with its own `ARP`, or none. Each pulse
of a `MLT` is a new note, so it starts again on each.

It starts where the note does, after the groove, the nudge and any `DEL`, and an `ACU` or the
chain's transpose moves it with the note. One voice plays it, a note at a time, so it isn't a chord.

## Variations

`RND xy` gives what's to its left on the row a chance of varying each time the row plays, as the
Eloquencer's controlled chance does, so a line wanders a little around what's written.

`x` is the chance, `0` never and `F` always, so `8` is a little over half; `y` is how far. Type its
two digits after choosing it with `K`; `=` and `-` move `y`, and `+` and `_` move `x`.

What it varies is what's in the column to its left, and in the first FX column, the note:

| To its left | It varies |
|---|---|
| Nothing, or an event | The note, by 1 to `y` scale degrees |
| A lock, such as `CUT 40` | The lock's value, by up to `y` tens |
| A `RET` | Whether it ratchets at all, and its units |

### What a variation moves

A note that varies always moves, by 1 to `y` up or down, each as likely, in semitones with the scale
off, and a note outside the scale lands on the next one in.

`CUT 40 RND 83` plays `CUT` from `10` to `70`, never `40`, a little over half the time.

Beside a `RET`, `x` is the chance the row ratchets at all, as the Eloquencer's ratchet probability,
and `y` how far its units may vary when it does.

A lock on a list, such as `PLY` or `SMP`, moves by `y` choices, and one in semitones, such as
`PTCH`, by `y` semitones, so `SMP 04 RND F2` plays samples `02` to `06` but never `04`.

For velocity, put it after a `VDLT 80`, which leaves the velocity as written, so `VDLT 80 RND 82`
moves it up to `20` either way.

Everything stays within its range. A `GRV` or `RATE` is read ahead of its row, so an `RND` beside
one does nothing. Two `RND`s on a note add up.

### How a variation rolls

Each roll is worked out from the `:seed`, the track, how far it is into its chain and the column,
rather than drawn in turn, so `CHA` rolls as it would without it, a render repeats, and playing from
a step hears what playing up to it would. The chain starting again plays the same variations again,
as a condition's passes start again. Each pulse of a `MLT` is a new note, so it rolls again on each.

It moves the note from where an `ACU` has it, without adding to the walk, and an `ARP` goes round
the note it moved to. A live generator's notes and values vary as written ones do.

### Keeping a pass you liked

While playing, the row under the playhead shows the note heard, and the status line says it on the
Note column.

`Space g A` in the phrase view writes the notes as last heard into the phrase, or the selection, and
takes their `RND`s out, so the pass you liked stays.

### Looping the dice

A track's dice can go round in a loop, as Marbles' Déjà vu does: with its `Dice loop` on, in the
title of the Sound page's Play device, each step's `CHA`s, `RND`s and `CND` chances, and the rows
`CDLT` thins, roll the dice of a place in a loop of that many steps rather than fresh ones, so a run
of chances you like comes round again.

It's `Off`, as every track starts, then 1 to 16 steps, as Marbles' `Length` goes, then 32 and 64 for
two and four bars of sixteenths.

The places keep to the track's own count of steps, so a loop of 16 keeps to the bar, and the loop is
the track's, kept across its notes, phrases and chains.

`Dice mutate` is the chance a place rolls afresh as it comes round:

| `Dice mutate` | The loop |
|---|---|
| `00` | Locked |
| Between | Slowly changes |
| `FF` | Fresh dice every step, as with no loop |

`00` locks the loop, so the same steps play and the same notes vary the same way every time round.

`Dice jump` is the chance a step takes the dice of any place of the loop instead of its own, so a
locked loop plays the same dice out of order, as Marbles' knob does past noon.

A Steps slot's `Mutate` and `Jump` do the same for its values, so one macro over both, zoned, is the
whole of Déjà vu for a track's events and values. See **Steps** in **The Mod page**.

The loop fills from the steps that play once playing starts, so playing from the top again, or from
any step, fills it afresh. Everything it rolls comes from the `:seed`, the track and the step, so a
render repeats.

`DLP`, `DMU` and `DJMP` on a row set them for the step that plays it, read before it lands, as `JMP`
is, and a lane, a mod slot or a macro moves them too. With `Dice mutate` at `FF` an `RND` or a `CND`
chance rolls just as it does with the loop off.

### Reseeding

`SED` reseeds the track's dice from its row on, as the M8's `SED` does: its value is a seed of its
own, so whatever is rolled after it is rolled the same way each time the row plays.

Put `SED 2A` on a phrase's first row and its `CHA`s, `RND`s and `CND` chances play the same every
pass, while the same phrase without it plays a new run each time. Another value rolls another run,
so try a few until one sounds right, then keep it.

The seed is the value's alone, so the passage plays the same in any song, whatever its `:seed`; two
tracks with the same `SED` still roll apart, as two tracks of one song do.

From the row on, everything is counted from it:

| `SED` | What |
|---|---|
| Counts from it | Each `CHA`, `RND`, `CND` chance and row `CDLT` thins |
| | The phrase's `Jump` and each lane's `Jump` |
| | The dice loop |
| | The groove's random timing and velocity |
| | An arpeggio's or an accumulator's `Random` |
| Doesn't touch | A Steps slot's `Mutate` and `Jump` |
| | An LFO's random shapes |
| | A synth's drift |
| | The generators' own seeds |

The dice loop empties and fills again from the reseeded steps.

It holds until the next `SED` on the track, or until playing starts again, so playing from a row
after it rolls from the `:seed` until an `SED` plays.

It's read before the row plays, as `JMP` is, from the row the walk reaches, so the row's own `Jump`
is rolled from the new seed, and a failed `CND` doesn't hold it back. In a lane, it reseeds as each
of its rows with one starts.

### Recorder trigs

`REC` records from the sequencer, as the Octatrack's recorder trigs do, so a phrase can resample
itself at the same place every loop.

On a sampler's row, `REC 04` records what `:record` set up, the master unless it says otherwise, for
four steps from where the row's note would land, `DEL` and all, into the bank entry the track's
`SMP` names, a lock of `SMP` on the same row included. `REC 00` stops a recording a `REC` started,
there and then.

It's listed with `K` on a sampler track, and only there.

Each loop records over the last take, in the same entry and the same file, so a song resampling
itself every bar keeps one entry and one file, and `u` takes the whole run back as one step, to what
the entry held before. The first take replaces what the entry held, a sample or nothing. Its margins
are kept as a recording by hand keeps them, and its `Steps` is the `REC`'s length, ready for
`Play`'s `Tempo`.

A `REC` only records while nothing else does: a recording started with `Space R` goes on past it. A
`CND` or a `CHA` that holds the row back holds the `REC` back too, so `REC 04` with `CND 1:4`
resamples every fourth loop.

### Looper events

`LPR` tells a Looper what to do where its row lands, `DEL` and all, as `REC` does:

| Value | Does |
|---|---|
| `LPR 00` | Stops |
| `LPR 01` | Records a new loop of the track's `Length` from the row |
| `LPR 02` | Overdubs, a layer a time round |
| `LPR 03` | Plays from the loop's top, or plays on from an overdub |

It's listed with `K` on a Looper's rows, and only there. A `CND` or a `CHA` that holds the row back
holds the `LPR` back too. See **The Looper**.

## Groove

A groove is a track's feel: a short pattern of pushes, how late or early each step lands, with a
velocity for each and a little random timing and velocity if you like, `Humanise` and `Vel rand` on
the project page.

It moves steps about the grid and never the grid itself, so the tempo and every loop's length stay
as they are, and the pattern's first step is always on the grid. Swing is a groove of two steps.

| Command | Does |
|---|---|
| `:groove swing-66` | The project's groove, for tracks without their own |
| `:groove` | Choose the project's groove from a list |
| `:swing 66` | The same as `:groove swing-66`, for 50 to 70 |
| `:tgroove mpc-58` | The cursor's track's own, or `:tgroove` to choose |
| `:tgroove off` | That track follows the project's again |

The grooves that come with vimtracker:

| Groove | Feel |
|---|---|
| Straight | Every step on the grid |
| Swing 52 to Swing 70 | Every other step late, as swing was |
| MPC 54 to MPC 71 | An MPC 60's sixteenth swing, on its own clock |
| Late last | A bar's last step a sixth of a step late |
| Push | Ahead of the beat: the off-beat eighths early |
| Pull | Laid back: the backbeats late |
| Custom 1 to 8 | The project's own, from the project page |

### What a groove counts

A groove counts each track's own steps from the song's start or the last reset, not each track's own
loop, so tracks of different lengths swing together and stay on the beat, and a track with an odd
length swings different rows each time round.

A track at `1/8` counts its eighths, so it swings its eighths, and its pushes are shares of its own
step, twice as long as a sixteenth's.

Every pulse of a row is a step, so `MLT4` is grooved on each pulse, and lanes play on the grooved
steps too. `DEL` adds to where the groove lands a step.

A note's `Gate` is a share of its last pulse as the groove makes it, so the long first step of a
swung pair holds its note longer.

A row's nudge goes on top: grid, then groove, then nudge. It moves the row's note and its own FX
columns, while a column with a lane of its own stays where the groove lands the step, so a lane's
value on a step comes in on time however the note there is nudged. See **Note entry**.

### A step's groove

`GRV` on a step chooses the groove that step and the rest of its note play with, worked out before
the step lands, so `GRV 01`, Straight, on a fill's rows plays them straight. Held with `h`, it stays
until another `GRV` changes it, and `00` is the project's. `K` lists them by name.

### A track's swing

`SWG` is the track's swing, on top of its groove: the second step of every pair lands later, a tenth
of a percent a step, as an Elektron's swing is in whole percents.

| `SWG` | Swing |
|---|---|
| `00` | 50.0 %, straight |
| `64` | `Swing 60` |
| `A0` | 66.0 %, which plays just as `Swing 66` does |
| `C8` | `Swing 70` |
| `FA` | 75.0 %, half a step late |

Each swing groove is on the scale. With a groove of its own, the track's swing adds to its pushes,
up to half a step.

It's read once a pair, as the pair's first step is worked out, so the pair's two steps agree on
where the second lands: a lock on the pair's first row swings that pair, and one on its second row
comes too late for it, though held with `h` it swings the pairs after, and the status line says so
on that row.

For one late note, nudge it instead: a nudge moves its row alone, as an Elektron's micro-timing
does.

A lane of it, a macro or a mod slot moves it too, so an LFO can sway the swing from bar to bar. It
starts from the track's `Swing`, in the Play device's title, which the Roto has as a knob. `:swing`
still sets the project's groove.

### Nudges toward the grid

`QNT` brings the rows' nudges toward the grid as they play, leaving them written as they are, so a
take recorded loose can be tightened, or loosened again, without losing what was played.

| `QNT` | Plays |
|---|---|
| `00` | The nudges as written |
| `80` | Each nudge halved |
| `FF` | Every row on the grid |

Like `GRV`, it's read before the row lands, so a lock on a row moves that row's own note, and a lane
of it can tighten every other step. A mod slot's `Dest` lists it too.

It starts from the track's `Quantise`, on the Sound page's Play device, which the Roto has as a
knob.

### Jumping in the window

`JMP` is the chance the step plays any row of the window the order walks, `PLEN` rows from `PSTA`,
instead of the row its order walks to, from `00`, never, to `FF`, every step.

It's read before the row lands, as `QNT` is: a lock on a row sets the chance for the step that walks
to that row, and the row jumped to then plays with all of its own FX.

It starts from the track's `Jump`, in the Play device's title. See **Order** in **Editing**.

### The order and its window from a step

`ORD`, `REV`, `ORDX` and `ORDY` move the walk of the phrase's rows as the Gen page's `Phrase` device
does, read before the row lands, as `JMP` is: a lock on a row moves the step that walks to that row.

| Command | Does |
|---|---|
| `ORD` | Names the order, `00` the phrase's own |
| `REV` | Turns the walk the other way up |
| `ORDX` and `ORDY` | The order's numbers, `00` its own |
| `PLEN` | Rows more or fewer than the loop's, `80` as written |
| `PSTA` | The row the window starts on |
| `CUE` `01` | Has a new window wait for its loop |

`ORD` names an order from the list, chosen with `K`: `01` is `Forward` and `02` `Reverse`.

`PLEN` and `PSTA` are the window of rows the order walks, read the same way.

`CUE` `01` has a new window, and a lane's new length, rate or start, wait for their loop to come
round. See **Order** in **Editing**.

### The chain's walk from a step

`CORD` and `CJMP` move the chain's walk, as the `Phrase` device's `Chain` and `Chain jump` do:
`CORD` the order its phrases play in, `00` forward as written, then the list of orders, and `CJMP`
the chance a phrase of the chain plays any of its phrases instead.

They're read as the chain moves on to its next phrase and held for it, so a lock still holding then,
from a row at or after the last note of the phrase before, sets the next phrase alone. See **Chain
order** in **Chains**.

## Speed

A track's `Speed`, in its Sound page's Play device, is how long each of its steps is: `1/32`,
`1/16T`, `1/16`, `1/8T`, `1/16D`, `1/8`, `1/4T`, `1/8D`, `1/4`, `1/4D`, `1/2` or `1/1`, the song's
`1/16` unless changed.

`D` is dotted, half as long again, as an LFO's `1/8d` is, so `1/8D` is three sixteenths; `RATE`'s
values count through the list in that order, `05` being `1/8`.

A track at `1/8` plays its rows half as fast, and everything on it follows its step: its pulses, its
lanes, `DEL`, `KIL`, `OFF` and `RET`, its groove's pushes and its notes' `Gate`.

A nudge is the same time on every track, in 24ths of a sixteenth, and goes further on a slower one:
see **Note entry**.

Sections, `:reset`, launches and renders count the song's sixteenths, so a section lasts its longest
chain at that chain's speed: 16 rows at `1/8` are 32 sixteenths.

### A step's speed

`RATE` on a step sets the speed of that step and the rest of its note, worked out before the step
plays, as `GRV` is, and held with `h` it stays.

A step at a new speed lasts until the next of that speed's steps, counted from where the track last
lined up, so the track keeps to its new speed's grid: an eighth on the second sixteenth lasts one
sixteenth, and the track then plays on the eighths.

A track lines up again wherever its chain starts: at the song's start, a reset, a section that gives
it a new chain, or a launch. LFOs keep to the song's time whatever the speed.

### A phrase's own speed

A phrase can have a speed of its own, `--` unless it's given one, which replaces its track's
wherever it's chained: a fill written at `1/8` plays eighths on a `1/16` track and on a `1/4` one
alike, and a `RATE` held with `h` gives way to it too once its note ends.

| Command | Does |
|---|---|
| `:speed 1/8` | Sets it |
| `:speed` | Lists them |
| `:speed off` | Follows the track's again |

On the Gen page it's `Speed` on the `Phrase` device, edited as the track's is: `=` and `-` through
the list, `K` and `i` to choose, `x` back to `--`.

The phrase view's header shows it after the phrase's order, `Speed --` while it follows the track's,
and it's a cursor stop there with the same keys: `k` on row `00` goes up onto it.

`RATE` on a step goes over it from that step for the rest of its note, as over a track's speed, and
a lock lasts its note into the next phrase too, until a note there ends it.

The phrase's steps keep to their speed's grid counted from where the chain started, so a `1/8`
phrase after three sixteenths starts with a step cut short to the next eighth.

A section lasts its longest chain with each phrase at its own speed: four sixteenths and then four
eighths are 12.

### Rotating speeds

`Space o` rotates the speeds round the tracks of the cursor's group, as the Rotate jack of 4ms'
Shuffling Clock Multiplier passes its outputs' multiplications along: each track takes the next
one's `Speed`, and the last the first's.

| Keys | Rotates |
|---|---|
| `Space o` | The tracks of the cursor's group |
| `Space o` in Visual | The tracks `W` has reached |
| `Space O` | Every track that plays sounds |
| `2 Space o` | That many turns at once |

On a track in no group it says so; in Visual, after `W` has reached the tracks you want, it rotates
those, and `Space O` rotates every track that plays sounds.

| Before | `Space o` | Again | Again |
|---|---|---|---|
| `1/16` `1/8` `1/8T` | `1/8` `1/8T` `1/16` | `1/8T` `1/16` `1/8` | `1/16` `1/8` `1/8T` |

So as many presses as tracks bring them back, and a count, `2 Space o`, turns that many at once.
Each press is one undo step, heard from each track's next step, as a change on the track page is.

While recording, `Space r`, a press writes the rotation into the phrases rather than the tracks:
each track's next row gets a held `RATE` of the speed it takes, in the FX column holding a `RATE`
already, or else the first empty one, so the pass plays it back where you pressed, from the tracks'
own speeds at its start.

A track whose next row has no FX column free is left as it is, and the status line names it. The
`RATE`s go into the pass's one undo step.
