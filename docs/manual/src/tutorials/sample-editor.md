# The sample editor, from a break to a resampled loop

A drum break is where most sample editing starts: cut it into hits, play them back in a new
order, fix the cuts that land in the wrong place, move a sound, put an effect on one beat, then
record the result and cut that up in turn. This chapter does each of those to one break, in five
small songs, one step each, and says what to set in each and what to listen for.

The sample page, `Space 0`, is where all of it happens. What each key there does is in
[The sample editor](../guides/sample-editor.md); this chapter names each action once and links
to its section, and its recipes say which slice, which setting and which value, as the other
chapters' do. [Navigation](../guides/navigation.md#moving-between-things) says how to reach a
setting, and [Selecting and editing](../guides/editing.md#values-and-small-edits) how to change a
value.

| Song | The step | The trick |
|---|---|---|
| `break-sliced` | Slice a break and play it from a phrase | `:slice beat 1/16`, and a slice a row with `SLI` |
| `slices-fixed` | Fix the slices | Points moved onto their hits, `dd` and `p`, and `Reverse` on one slice |
| `region-edits` | Edit by frames, not slices | `y`, `d`, `p` and `P` from hit to hit |
| `freeze` | Put effects on part of the break | `!` over a slice and over a beat |
| `resampled` | Record the result and slice that | `:record 1`, then `:slice beat 1/16` on the recording |

Nothing here writes audio until the last step. Slicing, cutting, pasting, reversing and freezing
change how the sample plays, and the file stays as it is, so `u` takes any of them back.
Recording is the one step that writes a new file.

## The break

Every song plays one break from Ableton Live's Core Library, `Jazz Break 125 bpm.aif`, in
`Samples/Loops/Drums/Full`: two bars at 125 BPM, 3.84 s, stereo at 44.1 kHz. The repository
can't ship it, so the songs need Live installed, as the kits that
`vimtracker kits import-ableton` writes do (see **Kits from Ableton Live** in
[Sounds, samples and kits](../guides/sounds.md#kits-from-ableton-live)).

The songs name it by its place in Live's library,
`live:Samples/Loops/Drums/Full/Jazz Break 125 bpm.aif`, and find it in the newest Live in
`/Applications`, Suite or Standard, of any version that has it. Without Live, the song opens
with the sample missing: with the file somewhere else, `:sample locate` on a track playing it
chooses it, keeping the edits (see **Where its files are** in
[Sounds, samples and kits](../guides/sounds.md#where-its-files-are)). In `:sample`'s tree it's
under `library`, `Loops`, `Drums`, `Full`.

At 125 BPM a sixteenth is 0.120 s, so the break is 32 sixteenths, and each has a hit near its
start. A few are played a little late or early, as a drummer plays: those are what the second
song fixes.

## The songs

They're in `docs/manual/src/tutorials/songs`, a folder each, and open as the other chapters' do:
`just run docs/manual/src/tutorials/songs/break-sliced` from a checkout, or `:e` and the folder.
Each is read-only; `:w` and a folder saves a copy to change. `Space x` plays.

Each is in C minor at 125 BPM, the break's tempo. Track 1, `BR`, is a `Sampler` on bank entry
`01`, the break. The rows below are the phrase grid's note, velocity, gate and the gate's length,
then any FX; `····` is one pulse of `SGL` and `··` the track's `Gate`, as in **How a track
plays**.

## Slice a break and play it from a phrase

**How the song does it.** The break is cut into 32 slices with `:slice beat 1/16`, a slice each
sixteenth at the song's tempo, each starting where its sixteenth does
([Slices and marks](../guides/sample-editor.md#slices-and-marks)). The phrase plays a slice a
row, each locked with `SLI`. The first bar plays slices `00` to `0F` in order, which is the
break's first bar as it was played. The second bar is a chop: the first beat twice, a stuttered
hit, and the break's last two slices. [`song.ron`](songs/break-sliced/song.ron)

```text
00 C-3 64     ···· ··  SLI 00
01 C-3 64     ···· ··  SLI 01
…
0F C-3 64     ···· ··  SLI 0F
10 C-3 64     ···· ··  SLI 00        the first beat
…
13 C-3 64     ···· ··  SLI 03
14 C-3 64     ···· ··  SLI 00        and again
15 C-3 64     ···· ··  SLI 01
16 C-3 64     ···· ··  SLI 06
…
1B C-3 64     ···· ··  SLI 0B
1C C-3 64     ···· ··  SLI 0B        stuttered
1D C-3 64     ···· ··  SLI 0B
1E C-3 64     ···· ··  SLI 1E
1F C-3 64     ···· ··  SLI 1F
```

**Listen for** the first bar sounding exactly as the break does, and the second rearranged but
still in time, since every slice is a sixteenth long. The stutter on `1C` and `1D` repeats one hit
with its tail cut short each time, the next note cutting it.

**Build it.**

*   **Song:** 125 BPM.
*   **Track 1, `BR`:** `Sampler`, `Sample` `01`, the break, chosen as
    [Choosing a sample](../guides/sounds.md#choosing-a-sample) says.
*   **Sample page:** `:slice beat 1/16`, 32 slices.
*   **Phrase:** 32 rows of `C-3`, each with `SLI`: `00` to `0F`, then
    `00 01 02 03 00 01 06 07 08 09 0A 0B 0B 0B 1E 1F`.

**Try next.** `:slice transients` in place of `:slice beat 1/16`: a slice at each hit, as `w`
stops. At the break's `Sens` of 50 it finds the same 32, but each starts on its hit rather than
on the grid, which is the next song's fix done all at once.

## Fix the slices

**How the song does it.** `break-sliced`'s slices, edited three ways, all on the sample page:

*   **Points moved onto their hits.** Slices `05`, `06` and `15` start on the grid, ahead of hits
    played late: `05`'s hit is at 0.609 s, 9 ms after the slice starts, `06`'s at 0.739 s, 19 ms
    after, and `15`'s at 2.529 s. Each point is moved onto its hit, where `w` stops
    ([Editing points](../guides/sample-editor.md#editing-points)).
*   **Two slices swapped.** `dd` on slice `1B` cuts it, closing the gap, and `p` pastes it after
    the slice the cursor is left in, so `1B` and `1C` change places
    ([Cutting, copying and pasting](../guides/sample-editor.md#cutting-copying-and-pasting)).
*   **One slice reversed.** Slice `1F`, the last, has its own `Reverse` `On`
    ([The settings rows](../guides/sample-editor.md#the-settings-rows)).

The phrase plays the 32 slices in order, so what's heard is the sample as edited.
[`song.ron`](songs/slices-fixed/song.ron)

```text
00 C-3 64     ···· ··  SLI 00
01 C-3 64     ···· ··  SLI 01
…
1F C-3 64     ···· ··  SLI 1F
```

**Listen for** the three moved hits landing on the beat: a slice plays from its start, so a
point moved onto a late hit plays that hit on its row, straightened. The end of the second bar
has the hit that ends its third beat and the one that starts its fourth the other way round, and
the bar ends on a sixteenth played backwards, swelling into the loop's top.

The cut and the paste don't write audio: the sample is now the break's file in four pieces, up
to `1B`, then `1C`, `1B` and the rest. A step's `SLI` follows its sound through such edits, so
editing `break-sliced`'s slices in place keeps its chop playing the same hits; this song writes
its phrase after the edits to hear them in order.

**Build it.**

*   **Song and track 1:** as `break-sliced`.
*   **Sample page:** `:slice beat 1/16`; slice `05` starting at 0.609 s, `06` at 0.739 s and
    `15` at 2.529 s; slice `1B` cut and pasted after the next; slice `1F`'s `Reverse` `On`.
*   **Phrase:** 32 rows of `C-3`, `SLI` `00` to `1F` in order.

**Try next.** `Snap` `On` on the settings rows before moving the points: each goes to the
nearest zero crossing, so it doesn't click.

**Or straighten the whole break without slicing it**, with warp markers
([Warp markers](../guides/sample-editor.md#warp-markers)): on `break-sliced`'s sample, `Steps`
`32` and `g W`, a marker on each of the 31 hits after the first, each on its sixteenth; then
track 1's `Play` `Tempo`, and one `C-3` on row `00` of a 32-row phrase, with no `SLI`. Every hit
now lands on its sixteenth, at 125 BPM or any other: `Warp` `Re-pitch` changes its pitch with the
tempo, `Spectral` keeps it. The other way round, `:warp take 1` makes the break's own feel, as
it was played, the project's groove `Custom 1`: with `:warp clear` the break plays loose again,
and a track whose `Groove` is `Custom 1` plays with it.

**Then give one stretch a warp of its own.** With the markers in and `Warp` `Beats`, the song at
100 BPM: the marker on step 24, `Pin warp` `Spectral` and `Pin tune` `+12`, so the last bar's
second half plays an octave up, stretched, and the rest by `Beats`. Back on the start, `Fill`
`Gap`, `Bounce` or `Tail` says what plays where a hit ends before the next is due at the slower
tempo ([The settings rows](../guides/sample-editor.md#the-settings-rows)).

## Edit by frames, not slices

**How the song does it.** Edits that start and end on hits rather than on slices, so they don't
need the break sliced where they go. The break is cut in four, `:slice 4`, a half bar each,
named `a` to `d` ([Slices and marks](../guides/sample-editor.md#slices-and-marks)). Track 1's
`Play` is `Thru`, so a note plays on from its slice past the slice's end, and the phrase is four
notes of eight steps each, one on each half bar, locked to the quarters by name. A name follows
its slice as edits add slices around it, so the four rows play the break through whatever the
edits do. [`song.ron`](songs/region-edits/song.ron)

```text
00 C-3 64     SGL8 ··  SLI 'a
01 C-3 64     SGL8 ··  SLI 'b
02 C-3 64     SGL8 ··  SLI 'c
03 C-3 64     SGL8 ··  SLI 'd
```

Two edits, each from one hit to the next, as `w` moves
([Selecting](../guides/sample-editor.md#selecting) and
[Cutting, copying and pasting](../guides/sample-editor.md#cutting-copying-and-pasting)):

*   **A hit copied over another.** The hit at 2.281 s, a loud one, is copied from its start up to
    the next hit, at 2.403 s. A ghost note near the end, from 3.478 s up to the next hit at
    3.599 s, is selected, and `p` pastes the copy over it.
*   **A hit moved.** The ghost note at 3.125 s is cut from its start up to the next hit, at
    3.241 s, closing the gap, and pasted back with `P` before the hit after that one, so the two
    change places.

The break stays two bars long: the copy is two frames longer than the ghost it replaces, and the
moved hit takes the same room it left.

**Listen for** the end of the second bar: a loud hit near its end where a ghost note was, and,
before it, a hit coming a sixteenth early with the ghost note after it. Each join is a cut into
the middle of the file, and none clicks: the engine crossfades over 64 frames, about a
millisecond, at each, as it declicks every cut it makes.

**Build it.**

*   **Song and track 1:** as `break-sliced`, and on the Sound page's Machine, `Play` `Thru`.
*   **Sample page:** `:slice 4`, the slices named `a`, `b`, `c` and `d` in order; the two edits
    above.
*   **Phrase:** 4 rows of `C-3`, each with `SGL8`, `SLI` `'a`, `'b`, `'c` and `'d`.

**Try next.** `~` over a selection from one hit to the next turns that stretch round, as
`Reverse` turned a whole slice in `slices-fixed`.

## Put effects on part of the break

**How the song does it.** `region-edits`' four quarters and phrase, without its edits, and two
freezes ([Freezing a region through effects](../guides/sample-editor.md#freezing-a-region-through-effects)).
`!` runs part of the sample through effects and plays what comes out, rendered in the
background and kept as a recipe with the sample, so the file stays as it is.
[`song.ron`](songs/freeze/song.ron)

*   **The second quarter crushed.** `!!` on slice `b` freezes the slice, through `Distort` from
    the list of effects, `Type` `Crush`, `Bits` `4`.
*   **A beat turned round into a reverb.** The first beat of slice `d`, from 2.880 s to 3.360 s,
    selected and frozen with `!` through `Reverb`, `Decay` `A0`, with the strip's `Reverse`
    `Sound`. The beat plays backwards into the reverb, and the reverb's tail rings on over the
    last beat.

`Tail` stays at the 1000 ms it starts at for both: the crusher has nothing to ring on, and the
reverb's tail is heard over the beat after its region.

**Listen for** the second half of the first bar gritty and gated, its quiet tails dropping to
nothing at 4 bits. In the second bar, the third beat plays backwards, each hit swelling up into
its attack and the beat's first hit now at its end, and the beat after it plays as it was with
the reverb dying away under it.

A frozen region is marked in pale blue behind the ruler. The waveform still draws the sample
dry; `;` plays it frozen.

**Build it.**

*   **Song, track 1 and phrase:** as `region-edits`.
*   **Sample page:** `:slice 4`, named `a` to `d`; slice `b` frozen through `Distort`, `Type`
    `Crush`, `Bits` `4`; from 2.880 s to 3.360 s frozen through `Reverb`, `Decay` `A0`, `Reverse`
    `Sound`.

**Try next.** `g d` on the reversed beat opens it on the strip again: `Reverse` `Effect` is
the classic reverse reverb, the beat turned round through the reverb and turned back, so it plays
forwards and the reverb swells up into its first hit from the beat before it. `g x` takes a
freeze away.

## Record the result and slice that

**How the song does it.** `freeze`, with a second track set up to play a recording of the first.
Recording writes a new file, so the song comes ready to record rather than with the recording
in it. Track 2, `RS`, is a `Sampler` on `Sample` `02`, the bank's first free entry, where a
recording goes, and it plays nothing until there's one there. Its phrase is `break-sliced`'s
chop, twice. [`song.ron`](songs/resampled/song.ron)

```text
00 C-3 64     ···· ··  SLI 00
01 C-3 64     ···· ··  SLI 01
…
0C C-3 64     ···· ··  SLI 0B
0D C-3 64     ···· ··  SLI 0B
0E C-3 64     ···· ··  SLI 1E
0F C-3 64     ···· ··  SLI 1F
10 C-3 64     ···· ··  SLI 00        the chop again
…
```

To record it ([Recording](../guides/sample-editor.md#recording)):

1.  Save a copy with `:w` and a folder: a read-only song records nothing into its folder.
2.  `:record 1` chooses track 01, after its fader, and starts. It starts and stops on a bar, so
    start it while the second bar plays, for the recording to start at the break's top, and stop
    it, `Space R`, during the fourth, for two bars.
3.  The recording is entry `02`, its `Steps` 32, two bars, and its start a quarter of a second
    in, past the margin a recording keeps.
4.  On the sample page, on entry `02`, `:slice beat 1/16`: 32 slices of its two bars.
5.  Mute track 1.

**Listen for** track 2 playing `break-sliced`'s chop on the frozen, edited break: the crushed
quarter and the reversed beat come along as slices of one plain sample, with no recipe left to
render, so they can be cut up as freely as the break was.

`:resample` on the sample page makes a new sample from what a sample plays, its edits and
freezes, without the track's effects and fader: see
[Resampling, baking and exporting](../guides/sounds.md#resampling-baking-and-exporting).
Recording a track takes those too, and recording the master, `:record master`, takes every track
and the master's own.

**Build it.**

*   **Song and track 1:** as `freeze`.
*   **Track 2, `RS`:** `Sampler`, `Sample` `02`.
*   **Phrase on track 2:** 32 rows of `C-3` with `SLI`, `break-sliced`'s second bar twice:
    `00 01 02 03 00 01 06 07 08 09 0A 0B 0B 0B 1E 1F`.

**Try next.** Record the master instead, `:record master`, with track 2 playing too: the chop
of the chop, sliced again.
