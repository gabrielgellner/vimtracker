# The Looper: a loop recorded, layered and kept

A Looper track records what comes into the audio input into a loop and plays it back, an
overdub at a time, as the Octatrack's pickup machines and Ableton's Looper do. This chapter
has two songs: a loop of two layers that the sequencer plays and stops, and the same loop
kept as a sample, which a sampler track plays forwards and backwards. Along the way it says
how the loop was recorded, so you can record one of your own over them.

The recipes say which page, device and field, and what goes there, not the keys that get
there: [The Looper](../guides/looper.md) says how each part works,
[Navigation](../guides/navigation.md#moving-between-things) how to reach a setting, and
[Selecting and editing](../guides/editing.md#values-and-small-edits) how to change a value.

| Song | What it shows | The trick |
|---|---|---|
| `looper` | A loop of two layers, played and stopped from the sequencer | `Length` `2bar`, an overdub on the second bar, and `LPR 03` and `LPR 00` on the Looper's rows |
| `looper-kept` | The loop as a sample | `:looper keep`, then a sampler on `Play` `Tempo`, once forwards and once reversed |

## The songs

They're in `docs/manual/src/tutorials/songs`, a folder each, and open as the other chapters'
do: `just run docs/manual/src/tutorials/songs/looper` from a checkout, or `:e` and the folder.
Each is read-only; `:w` and a folder saves a copy to change. `Space x` plays.

**They need Ableton Live's Core Library.** A Looper records audio, and a song can't be
rendered from an input, so these start from a loop already recorded. Its material is two of
Live's drum loops, the break `Samples/Loops/Drums/Full/Break Funky 102 bpm.aif` and the
shaker `Samples/Loops/Drums/Percussion/Shaker 102 bpm.aif`. They're Live's, not
vimtracker's to ship, so the songs name them by their places in Live's library, as
`live:Samples/Loops/Drums/Full/Break Funky 102 bpm.aif`, and find them in the newest Live in
`/Applications`, whichever edition or version, the library `vimtracker kits import-ableton`
reads. Without Live the songs open, and the status line says how many files are missing and
that `:sample missing` finds them; the loop and the sample stay silent and the bass plays alone.

Both are in E minor at 102 BPM, the loops' own tempo, with an `Acid` bass, `BS`, on track 2.
The rows below are the phrase grid's note, velocity and gate, then the FX.

## A loop of two layers, from the sequencer

**How it was made.** Track 1, `LP`, is a Looper with `Length` at `2bar`. The break was played
into the input, `Space L` pressed once to record: the Looper waited for the next bar line,
recorded exactly 32 steps, and played them. `Space L` again at the second bar overdubbed the
shaker, and a press at the loop's end played on, keeping it as a layer of its own over that
bar. `Space L` records, overdubs and plays on, one press each, as
the guide's table says.

The song keeps both layers as the Looper wrote them, the first over the whole loop and the
second over its second bar. [`song.ron`](songs/looper/song.ron) names Live's two files where a
loop of yours would name the files the Looper wrote into the project's `samples/`.

**How the song plays it.** Starting the song plays the loop from its top, and the Looper's own
phrase keeps it to the bars. It's 64 rows, two passes of the loop:

```text
00 --- --     ···· ··  LPR 03        plays the loop from its top
…
20 --- --     ···· ··  LPR 03        from its top again, on the bar
…
38 --- --     ···· ··  LPR 00        stops: two beats of bass alone
…
3F --- --     ···· ··                round to 00, which plays it again
```

**Listen for** the break, its shaker joining in the second bar, then the same again, and two
beats of the bass alone before it comes back. `LPR 03` on row `20` plays the loop from its
top on the bar, so even a loop that ran a little long or short would never drift from the
phrase.

**Build it.**

*   **Song:** E minor, 102 BPM.
*   **Track 1, `LP`:** on the Sound page, machine `Looper`; on its Machine device, `Length`
    `2bar`.
*   **Audio page:** `Input` the interface or microphone you play into, `Monitor` on to hear it.
*   **Record:** `Space L` once, play two bars, and it plays them. `Space L` again on the
    second bar overdubs, and again at the loop's end plays on, keeping the layer.
*   **Phrase:** 64 rows on track 1, `LPR 03` on rows `00` and `20`, `LPR 00` on row `38`, each
    chosen with `K` on an empty FX column of a Looper's row.
*   **Track 2, `BS`:** `Acid`, `Cutoff` `50`, `Resonance` `90`, `Env mod` `80`, `Level` `B0`;
    16 rows, `E-1 --- --- E-1 --- --- G-1 --- E-1 --- D-2 E-2 --- B-1 --- D-2`, `7F` on rows
    `00` and `08`, `HLD1` on row `0A`.

**Try next.** `:w my-looper` first: a read-only song's Looper only plays.

*   **Undo a layer.** Overdub a pass of your own with `Space L`, and `u` takes it back, the last
    layer first, each an undo step; `Ctrl-r` puts it back. The Looper keeps 8 layers.
*   **`Length` `Free`.** Set `Length` to `Free` and record a new loop: it starts at once and
    closes on the next press, rounded to whole steps. A loop in steps or bars starts on the grid
    and stops on it, so it's the one for playing along a song; `Free` is for catching
    something as it comes. `Length` takes steps, `0x18`, as well as bars.
*   **Record from the sequencer.** `LPR 01` on a row records a new loop of the track's `Length`
    from there, and `LPR 02` overdubs: a song can record its own loop on cue, as a pattern does
    on the Octatrack.

## The loop, kept as a sample

**How it was made.** `:looper keep` on `looper`'s track 1 renders the loop once round, every
layer as it plays, into a new WAV in `samples/` and a new bank entry, its length the loop's 32
steps. A loop lives in the Looper until it's kept; kept, it's a sample like any other, so a
sampler plays it, the sample page slices, cuts and freezes it, and it keeps to the song's
tempo.

`:looper keep` writes Live's audio into a file of its own, which the repository can't ship.
So `looper-kept`'s entry `01` plays the first two bars of the break straight from Live's file,
the same frames a loop of the break alone keeps, without the shaker. Keep the loop in your
copy of `looper` and you get the same entry with the shaker in it. [`song.ron`](songs/looper-kept/song.ron)

**How the song does it.** Track 1, `LP`, is a sampler playing `01` with `Play` at `Tempo`, so
the entry lasts its 32 steps at any tempo. Its chain plays two phrases of 32 rows, each one
note:

```text
phrase 00
00 C-3 64     ···· ··                the loop, forwards
phrase 01
00 C-3 64     ···· ··  SREV 01       the loop, reversed
```

**Listen for** the two bars, then the same two bars backwards, the bass carrying on under both.

**Build it.**

*   **Song:** E minor, 102 BPM.
*   **Track 1, `LP`:** a sampler; on its Machine device, the sample `01`, the kept loop, and
    `Play` `Tempo`. Its chain `00 01`.
*   **Phrases:** `00` and `01`, 32 rows, a `C-3` on row `00`; on phrase `01`'s, `SREV 01`.
*   **Track 2, `BS`:** as in `looper`.

**Try next.**

*   `:bpm 90`: the loop slows with the song and still lasts two bars, where a Looper's loop
    keeps the length it was recorded at.
*   On the sample page, `:slice beat 1/4` cuts it into its beats, which `SLI` on each row
    plays in any order.
