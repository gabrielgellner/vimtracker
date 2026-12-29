# A mod or a generator: the Turing Machine, twice

Two things in vimtracker can make a line that drifts and locks: a **mod slot**, on the Mod page,
and a **live generator**, on Gen. Both have a `Mutate`, both lock at `0%`, and `Space g a` keeps
what either drew. They aren't the same thing, and which one you reach for decides what you can do
next. This chapter builds [Music Thing's Turing Machine](https://www.musicthing.co.uk/Turing-Machine/)
both ways in one song, side by side, and then changes the same things on each to hear where they
part.

The short version:

| | The mod | The generator |
|---|---|---|
| It is | A slot on the track's Mod page | A column of one phrase, kept live |
| It makes | An offset added to a setting, here the note's pitch | Rows in the grid: the notes themselves |
| The phrase holds | The rhythm, on one note | The line it wrote |
| The rhythm is | Yours, as written | Its own, from its `Where` |
| Its loop is | Its own `Length`, in notes or in time | The phrase's rows |
| In another phrase | It carries on | It isn't there |

**A generator writes the score. A mod plays with the performance.**

The first half of [Generative sequencers, recreated](generators.md) builds the mod's Turing
Machine at length, with its three macros and its patch; this chapter takes that track as it is and
puts a generator beside it. The recipes say what goes in each field:
[Navigation](../guides/navigation.md) says how to reach a page, a device and a setting,
[The Mod page, envelopes and LFOs](../guides/track-mod.md) has the `Steps` slot, and
[Gen, the Macros page and presets](../guides/track-gen.md) has Gen.

## The song

`just run docs/manual/src/tutorials/songs/turing-two-ways` from a checkout, or `:e` and the
folder. It's read-only; `:w` and a folder saves a copy to change.
[`song.ron`](songs/turing-two-ways/song.ron)

| Track | Is | Plays |
|---|---|---|
| 1, `MOD` | An `Acid` | A written rhythm, every note a `C-2`, moved by `Mod 4` |
| 2, `GEN` | The same `Acid` | An empty phrase with a `Random` live on its Note column |
| 3, `BD` | A `Kick` | Every beat |
| 4, `HH` | A `Hat` | The off-beats |

Track 2 starts muted, so `Space x` plays the mod alone. `Space m` on a track mutes or unmutes it:
swap the two to hear the other, or unmute both to hear them together.

Each track's first macro is `Change`, on its own `Mutate`, at `20%`: one knob that means the same
on both.

## The mod's way

**How the song does it.** The phrase is a rhythm and nothing else, ten notes, all `C-2`:

```text
00  C-2 7F          08  C-2 7F
01  ---             09  ---
02  C-2 64          0A  C-2 64
03  C-2 64          0B  C-2 64
04  ---             0C  ---
05  C-2 64          0D  C-2 64
06  ---             0E  C-2 64
07  C-2 64          0F  ---
```

`Mod 4` is a `Steps` slot in `Note` mode, so it moves on one step with each note, and its `Dest`
is `Pitch in scale`. Its eight values are the register: each note is moved by the step it lands
on, by up to an octave either way, into C minor. `Mutate` is the chance a step is drawn again as
it comes round.

Nothing in the phrase changes. The grid reads `C-2` on every note for as long as you leave it,
and what you hear is `C-2` plus whatever the slot is on.

**Build it.**

*   **Song:** C minor, 118 BPM.
*   **Track 1, `MOD`:** `Acid`, `Cutoff` `58`, `Resonance` `B0`, `Env mod` `A0`, `Decay` `60`;
    `Level` `C4`, `Send A` `A0`. Phrase `00`: the rhythm above, a `C-2` on each written row,
    accented on `00` and `08`.
*   **Mod 4:** `Steps`, mode `Note`, `Dest` `Pitch in scale`, `Length` `8`, `Depth` `0C`,
    `Mutate` `20%`.
*   **Macro 1, `Change`:** on `Mod 4`'s `Mutate`, `Min` `0%`, `Max` `100%`.

## The generator's way

**How the song does it.** Track 2's phrase starts empty. A `Random` fill is kept live on its Note
column, over all 16 rows: it chooses ten rows by `Euclid` and writes a note on each, between
`C-1` and `C-3` in C minor, the same two octaves the mod reaches from `C-2`.

```text
00  D-2 64          08  F-2 64
01  ---             09  ---
02  D-2 64          0A  A#1 64
03  C-3 64          0B  G-1 64
04  ---             0C  ---
05  D-1 64          0D  D#1 64
06  ---             0E  ---
07  C-1 64          0F  D-1 64
```

Those notes are in the phrase: the grid shows them, in the shape panel's colour, and the phrase's
title names the column after a wand. `Vary` is `Each pass`, so each time the phrase comes round
the generator makes a new variation, and `Mutate` at `20%` has each variation draw about a fifth
of the rows again and keep the rest as they were last heard. The grid goes on showing the first
pass, which is what's written; the row playing shows what's heard, and the title marks the column
`Note~` once the two differ.

**Build it.**

*   **Track 2, `GEN`:** the same `Acid` as track 1, with its `Level` and `Send A`. Phrase `00`:
    16 empty rows.
*   **Shape** on the empty Note column, all 16 rows, kept live: `Fill` `Random`, `From` `C-1`,
    `To` `C-3`, `Where` `Euclid`, `Hits` `10`.
*   **On Gen,** on the Note column's device: `Vary` `Each pass`, `Mutate` `20%`.
*   **Macro 1, `Change`:** on that device's `Mutate`, from `0` to `100`.

## The same knob on both

On each track's Macros page, `Change` is the Turing Machine's big knob.

| `Change` | The mod | The generator |
|---|---|---|
| Up | Each step is drawn again more often as it comes round | Each pass draws more of its rows again |
| `00` | Locked: the loop it has drifted to plays on | Locked: the line as last heard plays on |

They differ in when they draw. The mod draws a step at a time, as each comes round, so a change
can come in the middle of a bar. The generator draws once a pass, so a bar is always whole and
the changes come at the top of the phrase.

## Where they part

Each of these changes the same thing on both tracks. Play each track alone for it.

**Thin the rhythm.**

*   **The mod:** clear the note on row `05`. There's one note fewer, so the register is a note
    behind from there on: in `Note` mode the written rhythm is its clock, and every later note
    takes the step the one before it had.
*   **The generator:** turn `Hits` on Gen down from `10`. Its rhythm is its `Where`, so it
    writes the bar again with fewer notes, spread as evenly as they go.

**Change one note by hand.** Type a `G-2` on row `05` of each.

*   **The mod:** that note alone is a fifth higher, still moved by its step. The phrase is
    yours to write, and the slot works on whatever's there.
*   **The generator:** the Note column is yours now. Typing over a live column applies it: its
    notes stay as plain ones, and the status line says so. `u` makes it live again.

**Move the whole line up.** A fifth higher:

*   **The mod:** write the rhythm on `G-2` in place of `C-2`. The slot's steps are offsets, so
    the same shape plays from the new note.
*   **The generator:** raise `From` and `To`. There's no note underneath to move, as the line is
    the notes it wrote.

**Give it a loop that isn't the bar.**

*   **The mod:** `Length` `7` on `Mod 4`. Seven steps against ten notes a bar, so the loop
    starts on a different note each bar and takes seven bars to line up again.
*   **The generator:** its loop is the rows it fills, the phrase's 16. A longer phrase gives it
    a longer line, and it never drifts against its own phrase.

**Play another phrase.** On both tracks, phrase `01`: 16 rows with a `C-2` on `00`, `04`, `08`
and `0C`, and chain `00` as `00 01`.

*   **The mod:** phrase `01`'s four notes are moved too, by the next four steps of the register.
    The slot is the track's, and plays under whatever phrase is there.
*   **The generator:** phrase `01` plays four plain `C-2`s. The generator is phrase `00`'s
    column; another phrase has it only if you shape that phrase's column too.

**Keep what you heard.**

*   **The mod:** `Space g a` on the slot, on the Mod page, writes the values it drew in as its
    own steps, so it's still a slot and still turns. `Space g A` in the phrase view goes further:
    each note becomes the one it was last heard as, and the slot is switched out.
*   **The generator:** `Space g a` on its device applies it as last heard, as plain notes in
    the phrase.

Either way you can end with ordinary notes to edit by hand. The mod gets there in two steps, and
the generator was never anywhere else.

## Which to reach for

| You want | Use |
|---|---|
| A line written for you, to see and then edit | The generator |
| The rhythm generated as well as the pitches | The generator |
| A rhythm of your own, with the pitches wandering | The mod |
| A loop of 5 or 7 against a bar of 16 | The mod |
| The same wandering under every phrase of the chain | The mod |
| A different line in each phrase | The generator |
| A filter, a level or a send moving in a loop, not notes | The mod |

Ask where you'd expect to find the result. If it's in the grid, it's a generator. If it's on a
knob, it's a mod.

## Try next

*   **Both at once.** They're two layers, so they stack. On track 2, `:patch load Turing Machine`
    adds the shipped patch: a `Steps` slot on `Pitch in scale` in a free mod slot, and its
    `Change`, `Length` and `Range` on the next three free macros. Now the generator writes the
    line and the slot moves it, and the generator's rhythm is the slot's clock.
*   **A generator that is the register.** `Fill` `Ring` on a Note column is a shift register
    itself, with `Change`, `Chance` and `Length`, writing rhythm and pitch from one loop and
    running on from pass to pass. **Noise Ring** in [Generative sequencers, recreated](generators.md)
    builds one.
*   **The mod on something that isn't pitch.** `Dest` `Cut` on a second `Steps` slot, in `Free`
    mode at `1/16`, for a filter line that drifts the same way. A generator would need an FX
    column of `Acid`'s `FREQ` to do it, written into each phrase.
*   **A slower drift.** `Vary` `Every 4 passes` on the generator, so each variation plays four
    bars before the next. The mod has no such setting: its drift is by the step.
