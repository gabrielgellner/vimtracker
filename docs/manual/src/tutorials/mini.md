# Mini lines and kit lines

TidalCycles and Strudel write a part as one short line, `c2 ~ c2 [~ g2]`. In vimtracker the
same line fills a column of the phrase grid: `!` on a column opens a buffer, the line typed
there is written into the column as you type, and `Enter` leaves it as plain rows, as if
each had been typed a row at a time. Across a group of named drum tracks, the line's words are
the drums' names, and one line plays the whole kit. This chapter builds two short songs that
way, synths only, so there are no samples to find.

The notation is the [Mini-notation](../guides/mini-notation.md) guide's, and how `!` opens, writes and
keeps a line is **Entering a mini line** in [Selecting and editing](../guides/editing.md#entering-a-mini-line).
The recipes say which column a line goes on, its `Step`, and the line itself, which is text you
type, shown as typed; [Navigation](../guides/navigation.md#moving-between-things) says how to
reach a page or a setting.

| Song | What it shows | The trick |
|---|---|---|
| `mini-lines` | A bass entered as three lines, and a fill | `!` on the Note, Velocity and Length columns, and a phrase's own `Speed` |
| `kit-line` | A drum beat as one line | `!` on a named drum of a group: a kit line across `BD`, `SN` and `HH`, kept live |

## The songs

They're in `docs/manual/src/tutorials/songs`, a folder each, and open as the other chapters'
do: `just run docs/manual/src/tutorials/songs/mini-lines` from a checkout, or `:e` and the
folder. Each is read-only; `:w` and a folder saves a copy to change. `Space x` plays.

Both are in C minor at 120 BPM, and their rows below are the phrase grid's note, velocity and
gate, then the FX.

**How a line lands.** Each top-level token of a line is `Step` rows, and the line counts from
the phrase's row `00` and goes round down the whole phrase, wherever the cursor is. At `Step 2
rows`, `C-2 . C-2 [. G-2]` is `C-2` on row `00`, nothing on `02`, `C-2` on `04`, and the group
splits rows `06` and `07`, `G-2` on `07`. A token more makes the line longer, as a row more
does; it never squeezes the line to fit.

## A bass in three lines

**How the song does it.** Track 1, `BS`, is an `Acid`. Its phrase `00` is 16 rows, entered as
three mini lines, one on each column, each written with `Enter` as plain rows. `!` on a column
opens its buffer, typing; `Enter` writes it.

On the Note column, at `Step 2 rows`:

```text
C-2 . C-2 [. G-2] D#2 . C-3 [. A#2]
```

On the Velocity column, at `Step 4 rows`, a value a beat, written only where there's a note:

```text
7F 40 60 40
```

On the Length column, at `Step 2 rows`, `_` a tie, `HLD`, here on the `G-2`, which slides
into the `D#2` as a 303 slides:

```text
. . . [. _] . . . .
```

What's written, [`song.ron`](songs/mini-lines/song.ron):

```text
00 C-2 7F     ···· ··                accented
04 C-2 40     ···· ··
07 G-2 64     HLD1 ··                slides into D#2
08 D#2 60     ···· ··
0C C-3 40     ···· ··
0F A#2 64     ···· ··
```

**The fill.** Phrase `01` is the bass's fill, 16 rows from one line at `Step 8 rows`, each
group of four notes twice in its eight rows:

```text
[C-3 A#2 G-2 D#2]*2 [C-2 D#2 G-2 A#2]*2
```

Its header has `Speed` `1/32`, so it plays thirty-seconds on any track it's chained on, and
its 16 rows last half a bar. The chain is `00 00 00 01 01`: three bars of the bass, then the
fill twice, a bar of runs at double speed.

**Listen for** the accent on the first beat, the slide from `G-2` down into `D#2`, and on the
fourth bar the runs going by twice as fast, under the same kick and hats.

**Build it.**

*   **Song:** C minor, 120 BPM.
*   **Track 1, `BS`:** `Acid`, `Cutoff` `48`, `Resonance` `A0`, `Env mod` `90`, `Level` `B8`.
*   **Phrase `00`,** 16 rows: the three lines above, each on its column at its `Step`, written.
*   **Phrase `01`,** 16 rows: the fill's line on the Note column, `Step 8 rows`, written; in
    its header, `Speed` `1/32`.
*   **Chain `00`:** `00 00 00 01 01`.
*   **Tracks 2 and 3:** the kick and the hats, as the generators chapter has them: `BD`, a
    `Kick`, `Decay` `70`, `Level` `F0`, `C-1` on each beat; `HH`, a `Hat`, `Decay` `30`,
    `Level` `C8`, `C-4` on each off-beat.

`Step` starts at `4 rows`, a token a beat, and each mini line starts at the last `Step` used;
`[s` and `]s` halve and double it in the buffer.

**Try next.**

*   On phrase `00`'s Note column, the bass line again with `<C-3 D#3>` in place of `C-3`,
    kept live with `L` instead of written: the bar's high note takes turns from pass to pass.
*   A phrase's `Speed` replaces the track's, where a `Step` of `1 row` only packs the line
    tighter: on phrase `01`, `Speed` `--` plays the same 16 rows at the track's sixteenths, a
    whole bar each time.

## A kit line

**How the song does it.** Tracks 1 to 3 are `BD`, a `Kick`, `SN`, a `Snare`, and `HH`, a
`Hat`, all three in group `G1`. With nothing selected, `!` on the Note column of a named drum
of a group opens a kit line across all the group's named drums: one line whose words are
their names, matched without case. Each drum plays where its name is, at its own note, and
rests elsewhere.

On `BD`'s Note column, at `Step 2 rows`, kept live:

```text
bd . sn . . bd sn [. bd], hh hh hh hh? hh hh hh [hh hh]
```

The comma is a stack: the kick and snare are the first layer and the hat the second, each
layer eight tokens, a bar. `hh?` is a hat half the time, written as a `CHA 80` on its row, so
the track's `Chance` and `Thin` reach it. [`song.ron`](songs/kit-line/song.ron)

```text
row  00 01 02 03 04 05 06 07 08 09 0A 0B 0C 0D 0E 0F
BD   x  .  .  .  .  .  .  .  .  .  x  .  .  .  .  x
SN   .  .  .  .  x  .  .  .  .  .  .  .  x  .  .  .
HH   x  .  x  .  x  .  x? .  x  .  x  .  x  .  x  x
```

Kept live with `L`, rather than written with `Enter`, the line stays a `Mini` on each drum,
`Note kit G1` on its Gen page, so changing it on any drum changes it on all three, as one undo
step. Track 4 is `mini-lines`' bass.

**Listen for** the kick on the bar's last sixteenth, `[. bd]`, pushing into the next, and
the hat on the second beat's off-beat coming and going.

**Build it.**

*   **Song:** C minor, 120 BPM.
*   **Tracks 1 to 3:** `BD`, a `Kick`, `Decay` `70`, `Level` `F0`; `SN`, a `Snare`, `Level`
    `C8`, `Send B` `60`; `HH`, a `Hat`, `Decay` `30`, `Level` `B0`. On each, on the Sound page,
    `Group` `G1`, and one note on row `00` for it to play: `C-1`, `G-2` and `C-4`. A kit line
    plays each drum at the note it already has.
*   **Kit line,** from `!` on `BD`'s Note column: the line above, `Step 2 rows`, kept live.
*   **Track 4, `BS`:** `mini-lines`' bass, phrase `00`.

A track's name is two characters, a letter then a letter, a digit, `-` or `_`, as `:name`
sets it, and a kit line needs every drum named: a track with no name is passed over.

**Try next.**

*   On `HH`'s Gen page, the `Text` with `hh*2` in place of `hh?`: two hats on the second
    beat's off-beat, every time. The line changes on all three drums, and one `u` takes it back
    on all three.
*   In the song view, copy the section, and give the copy `BPM` `140`: the song plays a bar
    at 120 and a bar at 140, the kit line's rows where they were, only the tempo moving.
