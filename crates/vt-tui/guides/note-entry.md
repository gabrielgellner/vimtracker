<!-- ANCHOR: before-grid -->
# Note entry

Put the cursor on the Note column, as the status line shows, and press `i`.
The grid's frame and the cursor turn green, and the keyboard is now an octave
of a piano, laid out as in Ableton, with the keys past it for the octave, the
grid, accent and slide:

```
 w e   t y u   o        black keys; wider grid
a s d f g h j k l   '   white keys, C to B; octave up, narrower grid, accent
z x c v        ,   /    octave and velocity; octave down, slide
```

So in Insert, `j` is a note. **Each note plays and is written, and the cursor
stays on it**, so you can play another in over it, even while the song plays.
`;` turns on auto-jump: then each note moves on by the grid.

### Holding and rolling keys

Holding a note key writes the note once and keeps it sounding until you let go, or leave Insert. The
note written is still as long as its gate, not as long as you held it, unless you're recording: see
**Recording while it plays**.

`1` is written once too, however long it's held. Other keys, such as `Backspace`, the arrows and the
digits in other columns, repeat while held.

If the window loses focus while a note is held, it stops.

Each note key writes as it goes down, even while another is held, so keys
rolled one into the next are all written. Without auto-jump the last one down
wins the row; with it, each moves on. Every key held keeps sounding until you
let go, so a chord is heard, though a row holds one note.

### Keys in Insert

| Keys | Does |
|---|---|
| `z` `x` | Octave down or up, from now on. The status line shows `Oct` |
| `k` `,` | The last note an octave up or down, or held, the notes played |
| `c` `v` | Lower or raise the velocity written. The status line shows `Vel` |
| `1` | Note off |
| `'` | Accent the note just written, or held, the notes played |
| `/` | Slide from the note just written, or held, the notes played |
| `o` `l` | Wider or narrower grid, as `Option-2` and `Option-1` |
| `;` | Auto-jump on or off. The status line shows `Jump` |
| `Backspace` | Clear this note. With auto-jump, back a grid step first |
| `Space x` | Play or pause, and stay in Insert |
| `Space X` | Play from the start |
| `Space c` | Play from the cursor |
| `Space r` | Arm or disarm recording |
| `Esc` | Back to Normal mode |

### Note names

Notes are named as Live names them: `a` starts on `C-3`, middle C, which Live calls C3. Octaves go
from -1 to 8.

Below 0 a note is written with a small letter, `_` for a natural and `+` for a sharp, so it fits
three characters: `c_1` is the C an octave under `C-0`, which Live calls C-1.

Notes play the track's sample: see **Sounds, samples and kits**.

Rather than a row at a time, `!` enters a whole column from a mini line, `C-3 . [x 5] .`, a
token every `Step` rows from row 00, in which `x` is the last note typed: see **Entering a
mini line** in the editing guide.

## Accent and slide

As on a 303, `'` and `/` sit past the top of the keyboard, for accent and slide.
They work on every track, though `Acid` is made for them.

**After a note.** Tap `'` and the note just written is accented; tap it again and it isn't. With
auto-jump that's the row the cursor just left. If you've moved since, with the arrows, it's the
cursor's row.

**With a note.** Hold `'` and every note you play while it's down is written accented, a run of them
too. Letting go then changes nothing more.

**Slide** is the same on `/`, and both can be held at once.

### What they write

| Key | Writes |
|---|---|
| `'`, an accent | Velocity `7F` |
| `/`, a slide | `HLD` on the row's gate |

An accent is velocity `7F`. Taking one off writes `Vel`, or `64` if `Vel` is itself an accent, `70`
or above.

A slide is `HLD` on the row's gate, tying its note into the next row's, which `Acid` glides to: put
it on the note that slides away, as a 303 does. The gate keeps its pulses and length, and taking the
slide off makes it a `SGL` again.

The status line says `Accent on`, `Slide off` and so on, and `u` takes each back as it does a note.

While recording, hold them as you play: a tap has no row to go on, as a note
goes in only once its row starts.

## Octaves

There are two ways to change the octave, and they differ in how long it lasts.

| Way | Keys | Moves |
|---|---|---|
| Sticky | `z` `x` | The whole keyboard, until you press them again |
| One-shot | `k` `,` | One note, or the notes played while one is held |

**Sticky:** `z` and `x` move the whole keyboard down or up an octave, and every note after goes in
there until you press them again. The status line shows it as `Oct`.

**One-shot:** `k` and `,` move one note, or the notes played while one is held, up or down an
octave, as a 303's UP and DOWN keys do. `Oct` stays as it is, so the next note goes in where it
would have.

### One note an octave up or down

`k` and `,` work as `'` and `/` do.

**After a note.** Tap `k` and the note just written goes up an octave; tap it again and it's back
where you played it. `,` is the same down. With auto-jump that's the row the cursor just left; if
you've moved since, it's the cursor's row.

**With a note.** Hold `k` and every note you play while it's down goes in an octave up, a run of
them too. Letting go then changes nothing more. `,` goes down, and with both held, neither.

They go with accent and slide, so `'` and `k` held write an accented note an octave up.

The status line says `Octave up`, `Octave down` or `Octave as played`, and `u` takes each back as it
does a note. A note already at the top or bottom of the range stays, and says so.

While recording, hold them as you play, as for an accent.

## Moving without writing a note

The arrows move and write nothing, and you stay in Insert. They move the same
way in Normal, so you can walk the grid before and after writing.

| Keys | Does |
|---|---|
| `Up` `Down` | One step |
| `Left` `Right` | Back or on by the grid |
| `Shift-Left` `Shift-Right` | To the previous or next beat on the grid |

A plain arrow keeps a note's place in the beat. For hats on the "and", start
on step 2 and press `a` then `Right` over and over: steps 2, 6, A and E.

### The grid

The distance is the grid, shown as `Grid` on the status line.

| Keys | Does |
|---|---|
| `Option-1` | Narrower, in Insert and Normal |
| `Option-2` | Wider, in Insert and Normal |
| `l` `o` | The same, on the Note column in Insert |
| `:set skip=8` | Sets it to any number of steps |

As in Ableton, `Option-1` makes it narrower and `Option-2` wider, halving or doubling it from `1/16`
up to a bar.

On the Note column in Insert, `l` and `o` do the same, past the keyboard's end: `o` is above `l`, so
up is wider.

Anything half typed in another column is dropped when you move.

### Dots in the gutter

In Insert, a faint green dot in the gutter, left of the frame, marks each row `Left` and `Right`
reach from the cursor, forward and back, so you see where the next hit goes before you move.

With the cursor on `02` and the grid at a beat, the dots are on `06`, `0A` and `0E`. The arrows stop
at the phrase's first and last rows rather than wrapping, so those are marked too.

The dots follow the cursor and the grid as they change. At `1/16` every row would have one, so none
does.
<!-- ANCHOR_END: before-grid -->
<!-- ANCHOR: after-grid -->

## Recording while it plays

While the song plays, `Space r` in Normal mode arms recording, and the status line shows a red
record dot, `󰑊`, beside play's `󰐊`.

Then press `i`, and each note you play on the Note column goes in where the track is playing, not at
the cursor, which stays put. Notes sound as you play them, chords too.

| Keys | Does |
|---|---|
| `Space r` | Arm or disarm recording, while playing in the phrase view |
| `Space x` | Pausing disarms it, and so does leaving the phrase view |

`Space R`, with a capital, records the sound rather than the notes: the master, a
track or the input into a new sample. **Recording** in the sample editor guide has it.

### Where a recorded note goes

**Where.** The note goes on the cursor's track, on the row that track is playing. Each track loops
at its own length, so a 4-row phrase against a 16-row one gets its own row.

A key pressed past halfway through a row goes on the next one. How early or late it was goes in the
row's nudge, to the nearest 24th of a sixteenth, so it plays back as you played it.

A track at another `Speed` is recorded on its own rows, as long as its speed makes them.

### How long a recorded note is

**How long.** The note's length goes in its gate cell, and its row keeps its pulses, so recording
never changes how long a row or the loop is. The length is how much of the row's last pulse you held
it for:

| Held | Its length |
|---|---|
| Half a step on a one-pulse row | `SGL1 80` |
| Past the row's end | `FF` |
| A tap on a row of several pulses | `00` |

`FF` rings on until the next note, as a held note does. `00` lasts just into the last pulse.

A note still held when its row comes round again ends there.

### What a take replaces

**What's replaced.** Only the note, its velocity, its nudge and its gate cell, which becomes a `SGL`
with the pulses it had. Other columns and rows stay. The velocity is `Vel`, and auto-jump doesn't
move the cursor.

**Undo.** `u` takes back everything recorded since it was armed, at once.

## Auto-jump

With auto-jump on, each note moves on by the grid by itself, which suits
drums: with the grid at a beat, `a a a a` puts one on every beat. Narrow the
grid to `1/16` with `Option-1` to write every step. It's kept with the song,
and isn't undone.

## Scales

Set a scale and the keyboard is no longer a piano but a layout of the scale's
degrees, so every key is in key. As in Push's In Key Sequential layout, the
home row counts up the scale from the root, and the row above goes on counting
where it stops:

```
q w e r t y u      degrees 8 to 14
a s d f g h j      degrees 1 to 7, the root first
```

In a seven-note scale the row above is the home row an octave up. A scale with fewer notes, such as
a pentatonic, runs past the octave on the home row, and the row above takes it on from there.

The octave keys, the grid keys, accent and slide are as they are without a scale, and the other keys
are silent. The grid still shows real note names.

### Setting a scale

| Keys | Does |
|---|---|
| `:set scale=dorian` | Choose the kind, and turn it on |
| `:set root=d` | Choose the root, like `F#` or `Bb`, and turn it on |
| `:scale` | Choose the kind from a list |
| `Option-s` | Off and on, in Normal and Insert, keeping both |
| `:set scale=off`, `on` | The same as a command |
| `:scale fit` | Move this phrase's notes to the nearest in the scale |

A kind with two words takes a dash, as in `:set scale=harmonic-minor`. If two notes
are as near, `:scale fit` takes the lower.

### Moving notes in a scale

| Keys | With a scale on |
|---|---|
| `=` `-` `>` `<` | Move a note through the scale |
| `+` `_` | Still an octave |
| `Ctrl-a` `Ctrl-x` | Still a semitone, for a note outside the scale on purpose |

A count moves that many notes along the scale. From a note outside the scale, a step lands on the
next one in.

### What a scale changes

A scale is only for entering and moving notes. It changes nothing you've written,
so it can't change how a song sounds, unless you run `:scale fit`. Notes outside it
show in a different colour, and the status line shows `Scale D Dor`. It's saved with
the song, and `u` doesn't undo it.

A chain's `Transpose` plays a phrase higher or lower whatever the scale, so the grid
judges the notes as written.

### A section's scale

A section can have a scale of its own, set in the song view's Scale column; see **Songs** in
**Phrases and chains**.

The keyboard, the moves, `:scale fit`, the colours and the status line then follow the scale of the
section under the cursor, the one the phrase view is editing, whatever is playing.

`Option-s` and `:scale` still set the song's, which the other sections play in.

## Velocity while you play

Every note you write gets the velocity on the status line, as `Vel`, and you hear it as you type.
Velocity runs from `00` to `7F`, the same range as MIDI. It starts at `64`, which leaves room above
it for louder hits.

Press `c` and `v` to go down or up by the top digit: `54`, `44` and so on to `04`, or `74` then
`7F`, which is full. Like the octave, the setting isn't saved with the project.

`Backspace` clears a note with the velocity it was written with. An empty velocity, `··`, plays at
full.

### How loud a velocity is

Velocity sets how loud the note plays, evenly in dB, so each step down is as much quieter as the
last.

| Velocity | Plays |
|---|---|
| `7F` | At the sound's own level |
| `01` | The track's `Vel range` below it |
| `00` | Silent |

At the range's `24 dB`, where a track starts, `40` is 12 dB down and `01` 24 dB down. A wider range
spreads the steps further apart, up to `48 dB`, and `0 dB` has velocity leave the level alone.

Velocity never makes a note louder than `7F` does. On `Acid` it only says whether a note is
accented. See the Play device in **The Sound page**.

### A whole track's level

For how loud a whole track is, use its `Level`, on the mixer or the Sound page's Output, or `:tvol`.
See **Phrases and chains**.

To move the notes' velocities as they play, leaving what's written, use `VDLT` on a step, in a lane
or from a mod slot, or the track's `Velocity` on the Sound page. See **FX commands**.

## The other columns

Press `l` in Normal mode to move to another column, then `i`:

| Column | In Insert |
|---|---|
| Velocity | Two hex digits up to `7F`, such as `40`. Auto-jump moves on |
| Nudge | A digit to `B`, after `-` if early, such as `-3`, or two on a slow track |
| Gate | A gate and its pulses, such as `HLD3`, or a digit alone |
| Length | The gate's length, two hex digits: `80` is half the last pulse |
| FX | A label, `Enter`, then a value, like `CUT` `Enter` `40`. See **FX commands** |

## Gates

The gate column, after velocity, says how long a row lasts and what its note does over that time.
Its argument is always the row's length in pulses, which are steps, from `0` to `8`.

An empty cell, `···· ··`, is one pulse of `SGL`, as every row used to be. The dim pair after it is
how long the note lasts: see **How long a note lasts**.

| Gate | Its pulses |
|---|---|
| `SGL` | One note, on the first |
| `MLT` | A note on each |
| `HLD` | One note, tied into the next row's with no new attack, by `Glide` |
| `RST` | No note, and it ends one that's sounding |

Any gate with `0` pulses skips the row: it takes no time and plays nothing. A gate on a row with no
note still sets how long the row lasts, so `RST4` there is four steps of nothing.

| Keys | Does |
|---|---|
| `K` | Chooses the gate |
| `=` `-` | Change the pulses |
| `x` | Empties it, length and all |

The row's FX run on its first pulse, though a `MLT` runs its `DEL`, `KIL`, `OFF` and `RET` on each,
and lanes keep running on every step.

A beat row is one that starts on a beat, however long the rows before it.

## Nudging a note off the grid

A row's nudge moves its note a little early or late, in 24ths of a sixteenth, 96 to a quarter note
as the MPC's sequencer counts, and Elektron's micro-timing.

A 24th is the same time on every track, whatever its `Speed`, and a nudge goes up to just under half
the track's step either way, so a note can't pass the next row's. At `1/1` it stops at `7F`, a third
of the step, as far as a nudge goes:

| `Speed` | 24ths a step | A nudge goes to |
|---|---|---|
| `1/32` | 12 | `5` |
| `1/16T` | 16 | `7` |
| `1/16` | 24 | `B` |
| `1/8T` | 32 | `F` |
| `1/16D` | 36 | `11` |
| `1/8` | 48 | `17` |
| `1/4T` | 64 | `1F` |
| `1/8D` | 72 | `23` |
| `1/4` | 96 | `2F` |
| `1/4D` | 144 | `47` |
| `1/2` | 192 | `5F` |
| `1/1` | 384 | `7F` |

It sits between the velocity and the gate, drawn dim, and is blank on a row
that's on the grid: `C-3 40 -3 SGL1` plays three 24ths early. A track whose
nudges go past `F` shows two digits, so `-03` there is the same `-3`.

| Keys | Does |
|---|---|
| `=` `-` | Nudge it a 24th later or earlier |
| `+` `_` | Four 24ths, a sixth of a sixteenth |
| `i` | `-` for early, then the 24ths in as many digits as the column shows |
| `x` | Back on the grid |

### A nudge under another speed

A `RATE` lock that changes a step's speed keeps its nudge's time, as the nudge
doesn't count the track's steps, but a step faster than the track's plays it no
further than its own range: `+8` under a lock to `1/32` plays as `+5`. Changing
the track's `Speed` on the Sound page does the same as it plays, and leaves the
nudges written as they were.

### What moves with the note

The whole row's note part moves: the note, its velocity and length, its own FX columns, and its
envelopes. `DEL`, `KIL`, `OFF` and `RET` count from where the note now starts, and each pulse of a
`MLT` moves together.

What stays on the grid is what keeps time apart from the note: an FX column with a lane of its own,
the LFOs and the groove.

A note nudged early on a step where a lane changes a value starts with the value before, and the
lane's change comes in on the grid.

### Nudges and the groove

The nudge adds to where the groove lands the step, so a swung step nudged `-2`
plays a little before its swing. A track's notes always play in order: one
nudged early never starts before the row before it, which in a groove that
pushes that row late can mean it waits for it.

### Nudges in a selection

It's in the velocity's column group, so a selection of velocities copies, pastes
and clears their nudges too, while `x` on either clears only that one. `=` and
`-` on a selection give a nudge only to rows with a note.

### Bringing nudges to the grid

The track's `Quantise`, on the Sound page's Play device, brings every nudge toward
the grid as it plays, from none to all, without changing what's written, so a
recorded take can be tightened live, or loosened again. `QNT` on a step does it for
that row. `d` on a selection of nudges puts them on the grid for good.

## How long a note lasts

A note lasts so much of its row's last pulse before its gate closes, from `1%` to
`100%`. Closing the gate starts the release, as `OFF` does, so the release shapes
the gap before the next note.

### A row's own length

A row can say how long in its gate cell, after the gate and its pulses: `SGL1 80` lasts half its
step, and `SGL3 40` two steps and a quarter. It's on the `00` to `FF` scale, with `FF` all of it,
and drawn dim.

| Keys | Does |
|---|---|
| `l` | Goes from the gate onto it |
| Two hex digits | Set it, in Insert or after `r` |
| `=` `-` | Move it by one |
| `+` `_` | Move it by 16 |
| `x` | Takes it away |

It's copied and pasted with the gate.

An empty one, `··`, is the track's `Gate`, in the Sound page's Play device under `Glide`, and `=` or
`-` on it start from there.

`K` on it chooses a length from a list, as `K` on the gate chooses a gate:

| Length | Of the last pulse |
|---|---|
| `--` | The track's `Gate` |
| `08` | 3%, a click, for ticks and plucks |
| `20` | 13%, very short, a stab |
| `40` | 25%, short, staccato |
| `80` | 50%, half, as a 303's gate closes |
| `C0` | 75%, long, with a gap before the next |
| `E6` | 90%, nearly legato, a breath before the next |
| `FF` | 100%, the whole pulse, held until something ends it |

Typing filters the list, so `K 8 0 Enter` gives a row a 303's length.

### The track's Gate

| Gate | At `Gate` 50% |
|---|---|
| `SGL` | Held to halfway through its last pulse, so `SGL3` is 2.5 steps |
| `MLT` | Each pulse's note lasts half the pulse, for a staccato run |
| `HLD` | Ignores it, tying into the next row's note, which closes its own |
| `RST` | No note, as before |

At `100%`, every voice's default but `Acid`'s, a note holds until something ends
it. A delayed or nudged note's length counts from where it starts, so a nudge
moves its end with it, and a `RET` repeats only while the gate is open.

### Moving a note's length

What moves `Gate` moves a note's length up or down from where it is, a row's own too, as an LFO
moves any setting around where a step put it, and it stays from `1%` to `100%`.

`LEN` on a step sets `Gate` for its row's notes, if the row has no length of its own.

`LDLT` on a step moves the note's length: `80` leaves it, `40` takes a quarter of the pulse off, and
`C0` adds a quarter.

An LFO or envelope on `Gate` moves every note's length as it starts, a row's own too.

`HLD` ignores all of them. `LDLT` is made for lanes: in an FX column with a lane of
its own, it drifts against the notes, so a row plays short one pass and long the
next. See **FX commands**.
<!-- ANCHOR_END: after-grid -->
