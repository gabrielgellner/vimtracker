# The Looper

`Looper` is a machine that records the audio input into a loop and plays it back,
overdubbing it a layer at a time, after the Octatrack's pickup machines and the
OP-1's tape.

Choose it with `K` on the machine, in the title of the Sound page's Machine device: it's second
in the list, after `Sampler`.

The input is the one the audio page's `Input` row chooses, `Space 9 L`; turn its `Monitor` on to
hear what you play as it records.

## Length

The Machine device has one setting, `Length`: how long a new loop records. Set it as `Reset`
takes its steps:

| Keys | Does |
|---|---|
| `i` | Takes steps, in hex after `0x`, bars such as `2bar`, or `free` |
| `=` `-` | Move it a step |
| `+` `_` | Move it to the next whole bar |
| `x` | Sets it to `Free` |

**A set length** starts on the grid and stops on it: the loop starts at the
next line of a grid as long as the loop, at most a bar, and records exactly
that many of the song's steps, then plays.

**Free** starts at once and runs until you press again, rounded to the nearest
whole step, at least one, as the Octatrack's pickups round theirs. Short of the
step it rounds to, it records on to it; past it, the loop plays on from as far
into itself.

## Recording, overdubbing and playing

`Space L` is the Looper's one key, on the cursor's track. Each press does what
comes next:

| State | `Space L` |
|---|---|
| No loop | Records a new loop |
| Recording, `Free` | Closes the loop and plays it |
| Recording, a set length | Overdubs once the loop has recorded |
| Playing | Overdubs |
| Overdubbing | Plays on, keeping the layer |
| Stopped | Plays from the loop's top |

`:looper` does the same, and takes an action of its own:

| Command | Does |
|---|---|
| `:looper rec` | Records a new loop |
| `:looper dub` | Overdubs |
| `:looper play` | Plays from the top or plays on from an overdub |
| `:looper stop` | Stops |

Recording a set length and playing from silence wait for the grid; everything else is at once.
With the song stopped, they wait for it to start, but a stop is at once.

### On the status line

The status line shows what the cursor's Looper is doing:

| Shows | With |
|---|---|
| `LPR Rec` | Its seconds, red while it records |
| `LPR Dub` | The layer it's writing, red too |
| `LPR Play`, `LPR Stop` | How many layers it has |
| The waiting glyph | While an action waits for the grid or the song |

## Layers

Every time round the loop an overdub records is a layer of its own, so `u` takes them back one
at a time, the last first, as an undo step each, and `Ctrl-r` puts them back.

A new loop replaces the one before as one step, so `u` brings the old loop back.

The Looper keeps 8 layers; past that, the two oldest are rendered into one, as they sounded, in
the same step.

### Declicked joins

The Looper declicks its own joins, as they're cuts it makes: an overdub punched in rises over 64
frames, about a millisecond and a half, and each pass records the same again past its end, its
tail, which falls away over as many frames, so the loop's end crossfades into its start.

A layer that carries on from the one before across the loop's end, as an overdub going round
does, is that layer's continuation, so nothing fades there.

## The song's transport

The Looper meets the song's transport. Starting the song plays the loop from its top on the
song's first step, and stopping it lets go of what records:

| When the song stops | What happens |
|---|---|
| A `Free` loop | Closes where it is |
| A set length's first pass | Is dropped |
| An overdub | Keeps its layer |
| The loop | Falls silent, to play again as the song starts |

A song you open with a loop plays it as it starts, as one you recorded does; a loop you or an
`LPR 00` stopped stays stopped until something plays it.

The loop belongs to the track rather than a phrase, so it plays on through chains, sections and
launches, and a step's `LPR` tells it what to do from the sequencer.

## LPR on steps

`LPR` is an FX event, listed with `K` on a Looper's rows and nowhere else. It
happens where the row's note would land, `DEL` and all, as `REC` does:

| `LPR` | Does |
|---|---|
| `00` | Stop: a `Free` loop recording closes, an overdub keeps its layer |
| `01` | Record a new loop of the track's `Length`, from the row |
| `02` | Overdub, or record a new loop if there's none |
| `03` | Play from the loop's top, or play on from an overdub |

`LPR 03` on a row restarts the loop there, so a loop of a bar played from row
`00` of each bar never drifts from the phrase. A `CND` or a `CHA` that holds
the row back holds the `LPR` back too.

## Keeping a loop

The loop lives in the Looper until you keep it.

| Command | Does |
|---|---|
| `:looper keep` | Renders it once round into a new bank entry |
| `:looper clear` | Takes the loop away, as an undo step |

`:looper keep` renders every layer as it plays. The entry's `Steps` are the loop's, so `Play`'s
`Tempo` keeps it to the song, and the sample page can slice, cut and freeze it.

A loop you haven't kept is still saved with the song: each layer is a file in the project's
`samples/` from the moment it's done, as a 32-bit float WAV, and the song names them.

Opened with the audio at another rate, the loop keeps its length and its pitch, as a sample
does.

A file written this session that the saved song doesn't play is removed on quitting, as a
recording is.
