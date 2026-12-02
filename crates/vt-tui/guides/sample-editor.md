# The sample editor

The sample page shows the current track's sample as a big waveform, to hear it,
slice it and set its points. Editing writes no audio: every edit changes how
the sample plays, and `u` takes it back. Recording, `Space R`, and `:bake`,
`:resample` and `:export` are the only things that write a file, always a new one.

## Opening it

`Space 0` shows the current track's sample, or `g d` on the sample in the Sound
page's Machine title, or on a step's `SLI` to land on that slice. `Ctrl-o` goes back to
where you came from. `W` and `B` show the next or previous track's sample.

A track that plays no sample shows nothing here: `K` lists the bank, as `:bank`
does, to choose one for it, or opens the explorer to add a file while the bank is
empty.

The start is marked in teal, the end in red, the loop in blue, and each slice's
start in peach, with its number in the ruler above, and each warp marker in
yellow, dashed, with its step. The rows under the waveform
are the whole sample, its points, `Snap`, `Sens`, `Steps` and `Warp`, with `Quality`
at `Spectral` and `Fill` at `Beats`, the slice under the cursor with its settings and
any warp marker's, and the cursor's time, frame and slice.

## Moving and zooming

A sample is like a text: a column of the waveform is a character, a sound is
a word, and a slice is a line. Every motion takes a count.

| Keys | Move to |
|---|---|
| `h` `l` | A pixel earlier or later; faster as it's held |
| `0` `$` | The start or end of the slice |
| `^` `g_` | Its first or last sound, above -60 dBFS |
| `w` `b` | The next or previous sound's start: a hit, as `Sens` finds them |
| `e` | Where the sound decays, 30 dB below its peak, or the next one's |
| `gg` `G` | The start or end of the sample; with a count, a slice |
| `j` `k` | The next or previous slice |
| `}` `{` | The next or previous beat at the song's tempo |
| `]]` `[[` | The next or previous point: slice, start, end, loop, warp marker |
| `H` `M` `L` | The left, middle or right of the view |

| Keys | View |
|---|---|
| `zi` `zo` | Zoom in or out by 2 on the cursor, as `Option-1` `Option-2` do |
| `zO` `zv` | The whole sample, or the slice filling the view |
| `Ctrl-d` `Ctrl-u` | Half a screen later or earlier |
| `Ctrl-e` `Ctrl-y` | A column later or earlier |
| `zz` `zs` `ze` | The cursor in the middle, at the left or at the right |
| `zc` | The cursor as a thin line, or as its column |

## Sounds

Where each sound starts, its onset, is found once when the sample joins the bank,
and kept with its waveform in the program's cache folder, never beside the file.
`Sens` on the settings row says how readily a rise counts as a sound: at 0 only
the strongest hits do, at 100 nearly every ripple, and 50 to start with. Each
change says how many sounds it finds, and `u` takes it back. `w` and `b` go
from sound to sound, and `e` to where each one has died away, as Vim's go by
word.

## Slices and marks

`:slice 16` cuts the sample into 16 of the same length, `:slice transients`
at each sound's start, as `w` stops, `:slice beat 1/16` each sixteenth, and
`:slice silence` at each sound after silence. `:slice clear` plays it whole
again. `j` and `k` go from slice to slice, `3G` goes to slice
`03`, and `]]` stops at every point on the way. The **Sounds, samples and kits**
guide has the rest of `:slice`.

`m` then a letter names the slice under the cursor, as `:mark a` does, and `'`
then the letter goes to it, as a jump `Ctrl-o` comes back from. `]'` and `['` go
to the next or previous named slice. A step can play a named slice as `SLI 'a`.

`:sample default` keeps the slices, marks and the rest of the sample's edit as
its file's default, so the file comes in that way in your next project, and
`:kit save` keeps the whole bank's as a kit: see **A file's default** in the
**Sounds, samples and kits** guide.

## Hearing it

| Keys | Plays |
|---|---|
| `;` | The slice under the cursor as the song plays it, or the selection |
| `Space c` | From the cursor to the sample's end |
| `Esc` | Stops it |

Tapped, each plays to its end; held, only while the key is down. A green
playhead follows what's playing. They play through the track, so a muted track,
or another track soloed, plays them silently, and the status line says so.

`i` turns the keys into pads, as on an MPC or tracker-ce's Beat Slice: `a s d f
g h j k` play slices `00` to `07`, and `q w e r t y u i` play `08` to `0F`.
Each moves the cursor to its slice as it plays. `<` and `>` go a page of 16
slices back or on. Every other key works as it does, so `;` still plays.

## Editing points

| Keys | Does |
|---|---|
| `Enter` | Split the slice at the cursor, or at the playhead as it plays |
| `J` | Join the slice with the next |
| `x` | Take the point under the cursor away |
| `=` `-` | Nudge the point under the cursor a pixel later or earlier |
| `+` `_` | Nudge it a column later or earlier |
| `Cmd-l` `Cmd-h` | Nudge it a frame later or earlier, finer than `=` `-` |
| `Cmd-k` `Cmd-j` | As `+` `_` |
| `g s` `g e` | Start or end the sample at the cursor |
| `g l` `g L` | Start or end the loop at the cursor |

To slice a break by ear, play it with `Space c` and tap `Enter` on each hit:
each tap splits where the playhead is. A nudge stops at the points either side.
With `Snap` on, a point placed or nudged goes to the nearest zero crossing, so
it doesn't click; a frame's nudge never snaps.

`>` and `<` turn the slice under the cursor up or down a dB, and `~` reverses
it.

## The settings rows

`K` lists the settings: `Snap`, `Sens`, `Steps`, `Warp` and, at `Spectral`, `Quality`, or at
`Beats`, `Fill`, for the whole sample, the slice's `Gain`, `Pan`, `Tune`, `Reverse`, `Fade in` and
`Fade out`, and with warp markers `Pin`, `Pin warp` and `Pin tune`. Choosing
one puts the focus on it. There `h` and `l` go along the settings, `0` and `$` to their ends, `=`
`-` change it a small step and `+` `_` a large one, Cmd with `l` `h` `k` `j` as
those four, `K` lists its values, and
`x` puts a slice's own back to the sample's. `j` and `k` still go from slice to
slice, so a setting can be set slice after slice. `Esc` goes back to the
waveform.

`Steps` says how many of the song's steps the sample lasts from its start to its
end, for `Play`'s `Tempo` and `:slice beat`, and `Warp` how `Tempo` keeps it to
the tempo, and at `Stretch` or `Spectral` keeps its pitch and speed apart,
stretched live:

| Warp | Use it for |
|---|---|
| `Re-pitch` | Pitch moving with speed, as a record |
| `Beats` | Sliced drums under `Tempo`, unstretched |
| `Stretch` | Drums sped up or shifted down, cheap |
| `Spectral` | Anything slower; lines, chords, pads |

At `Spectral`, `Quality` follows `Warp` on the row: `Normal` unless moved,
`Fast` for about two thirds of the work, and `High`, the render's finest hop,
for twice the work, so half as many voices stretch it at once.

At `Beats`, `Fill` follows `Warp`: what plays where a sound ends before the
next is due, as it does at a tempo slower than the loop's. Its fills are still
being compared by ear, so `Gap` stays the default until they're rated. Each
sound starts 5 ms before its onset, fading in over the first half of that, so
its attack plays whole and as loud as recorded, and ends with a 4 ms fade before
the next sound's 5 ms, so it never plays into the next hit. A sound starts at
each slice, marker and sound `Sens` finds, except a sound found off the grid
inside one still as loud, such as a snare's second burst: that plays on as part
of the sound before, so the snare isn't cut in two and heard twice.

| Fill | Plays in the gap |
|---|---|
| `Gap` | Nothing: the sound fades out over 4 ms |
| `Bounce` | Its last 50 ms back and forth, dying away to the next |
| `Tail` | Its second half stretched, so it ends as the next starts |

A sound that stays at one speed and pitch can be rendered instead, with the
`STRETCH` strip, `:stretch` and `:shift`, at its finest. See **Loop to tempo**
and **Pitch and speed apart** in the sounds guide. Each value `K` lists for
`Steps` says how fast the sample would play at the song's tempo, so the length
it was made at is the one nearest `1.000x`.

## Warp markers

A warp marker pins a sound of the sample to a step, so under `Play`'s `Tempo`
the sound lands on that step and the stretch between two markers plays over
the steps between them, faster or slower than the rest. A loop played loosely
then plays tight, every hit on its step, at any tempo. The sample's start and
end pin its first and last steps, so `Steps` has to say how long it is first.

Markers are yellow dashed lines, in the waveform and the overview under it,
with the step each pins in the ruler, as `16` or `16 +12`, twelve ticks late,
240 ticks to a step. While there are markers, the row above the ruler counts
bars and beats in dim yellow, `3` for bar 3 and `3.2` for its second beat,
where each lands through the markers: the waveform stays as recorded, and the
grid bends over it, crowding where the markers squeeze the sound and opening
out where they spread it.

| Keys | Does |
|---|---|
| `g W` | A marker on each sound `Sens` finds, on its nearest step |
| `g w` | Pin the sound here to its nearest step, or take its marker away |
| `]w` `[w` | The next or previous marker |
| `x` `=` `-` | Take a marker away or nudge it, as any point |

`g W` is Ableton's Auto-Warp: a sound further than a third of a step from every
step, a flam or a ghost note, gets no marker and follows the markers either side.
`Pin`, at the end of the slice's row, is the step the marker at or before the
cursor pins: `K` on it, then `=` `-` move it a 24th of a step, `+` `_` a step,
and `x` puts it back on its nearest step. Where a slice starts on the same
sound, `x` and the nudges act on the slice, and `g w` takes the marker away.

After `Pin` come the marker's `warp` and `tune`, as `Pin warp` and `Pin tune`
in `K`'s list: how the stretch from that marker to the next plays. Each plays
as the sound does, dim, until it's moved: `=` `-` or `K` give the stretch a
warp of its own, or a tune in semitones in place of the sound's, and `x` plays
it as the sound again. So a loop can play its drums by `Beats` and a held chord
after them by `Spectral`, or one fill an octave up.

Every warp follows the markers: `Re-pitch` changes speed, and so pitch, from
one stretch to the next, `Beats` starts each marked sound on its step, and
`Stretch` and `Spectral` keep the pitch. A marker's own warp or tune counts from
the moment its stretch starts. Outside `Tempo` they change nothing.

| Command | Does |
|---|---|
| `:warp sounds` | As `g W` |
| `:warp groove` | As `g W`, each step where the track's groove puts it |
| `:warp take 1` | The loop's feel as played, as the groove `Custom 1` |
| `:warp snap` | Every marker onto its nearest step |
| `:warp clear` | Every marker taken away |
| `:warp auto` | Its `Steps` and `Warp` guessed, as auto-warp |

So a loop locks to a groove either way: `:warp groove` bends the loop to the
track's groove, and `:warp take` gives the other tracks the loop's own feel,
averaged over as many steps as that groove has on the project page: a bar as it
starts, or set its `Steps` to 2 first to take a swing.

A note played from the keys on a track at `Tempo` follows the markers as the
track's own notes do. `;` plays a slice at its own speed rather than to the
tempo, so they change nothing there.

## Selecting

`v` starts selecting frames from the cursor, and `;` plays them. `V` selects
whole slices instead, from the one the cursor is in, and `v` and `V` switch
between the two. `o` goes to the
other end, and `v` or `Esc` ends it. While selecting, `is` selects the sound
the cursor is in, from its start to where it decays, and `ip` the slice, as
Vim's `iw` and `ip` select a word and a paragraph; with a count, so many.
`:` while selecting starts the line with `'<,'>`, so `:'<,'>slice transients`
slices only what's selected. `gv` selects it again, and `'<` and `'>`
go to its first and last frame. `''` goes back to where the last jump left.

## Cutting, copying and pasting

Cut, copy and paste rearrange what the sample plays without writing any audio:
the sample becomes a list of pieces of its file, played one after another, with
a crossfade of 64 frames, about a millisecond, at each join so it doesn't click.
The file itself never changes, and `u` takes each edit back.

| Keys | Does |
|---|---|
| `d` | Cut the selection, closing the gap |
| `y` | Copy the selection |
| `p` `P` | Paste after or before, or over the selection |
| `dd` `yy` | Cut or copy the slice here; with a count, so many |
| `d'a` `y'a` | Cut or copy from here up to the slice `a` names |
| `dw` `d$` `dj` | From the cursor to where the motion lands |
| `~` | With a selection, turn it round |
| `.` | Do the last cut, paste, turn or freeze again at the cursor |

What's cut or copied from whole slices, with `V`, `dd` or `d'a`, pastes after or
before the slice the cursor is in, as Vim pastes lines, and brings its slices
with it. Each paste puts a slice point at both its ends, so `dd` on slice `00`
then `p` swaps the first two slices. Points move with the sound as Vim's marks
move with the text: a cut moves later points back and takes away slices wholly
inside it, and their marks, and a paste moves later points on. A step's `SLI`
keeps playing the same sound.

`"a` before `d`, `y` or `p` uses register `a`, as in Vim. The registers keep
which piece of which file was copied, never the audio, so pasting into another
track's sample stitches the two files into one sample. `:bank dup` makes a copy
of the track's sample, over the same file, and the track plays the copy, to cut
up while the first stays as it was. A sample stitched from several files has no
`:sample default`; `:kit save` keeps it instead.

## Freezing a region through effects

`!` runs part of the sample through effects and plays what comes out, as Vim's
`!` filters text through a program: a bitcrushed hit, a reverbed tail, a
reversed swell. Nothing is written: the sample keeps the effects as they were
set, and the sound is rendered in the background into the render cache, as
`:freeze` does for the whole sample (see the **Sounds, samples and kits** guide).

| Keys | Freezes |
|---|---|
| `!` | The selection, from `v` or `V` |
| `!!` | The slice here; with a count, so many |
| `!'a` | From here up to the slice `a` names |
| `!w` `!$` `!j` | From the cursor to where the motion lands |

`!` lists what to run it through, as `K` lists a slot's effects: first the
track's own slots, all that hold an effect, in order, then every effect under
its group, as a slot starts it. Typing searches the list. Choosing one opens the
freeze's strip where the settings rows are, and the badge says `FREEZE`:

| Keys | On the strip |
|---|---|
| `h` `l` | The setting before or after; `0` `$` the first or last |
| `=` `-` `+` `_` | Change it a small or a large step |
| `x` | Put it back as it starts |
| `;` | Hear the region through the chain, with its tail |
| `Enter` | Keep the freeze |
| `K` | Another chain, keeping the rest |
| `Esc` | Leave, keeping nothing |

The strip's settings are `Reverse`, what's turned round, `Tail`, how long the
effects ring on, 1000 ms to start with, and then each effect's own. `Reverse`
is one of three:

| `Reverse` | The region plays | The tail |
|---|---|---|
| `Off` | Forwards | After it |
| `Sound` | Backwards, turned round first | After it |
| `Effect` | Forwards, turned round and back | Before it, swelling up |

`Effect` is the classic reverse reverb: through `Reverb` or `Delay`, the tail
rises out of nothing into the region's first hit. Its tail lays over what's
before the region, and the sample keeps its length, so a region at the very
start has no room for it: the tail is cut where the sample starts, and fades in
there. `;` on the strip plays the tail and the region together.

The render starts as the strip opens and again as each setting
changes, and the strip says `rendered` once it's in, so `;` plays at once.
`Enter` keeps the render `;` played, so the freeze plays straight away, and `u`
takes it back.

A frozen region is marked in pale blue behind the ruler, an `Effect` freeze's
tail before it too, back to the sample's start at most, and the region on an
open strip in grey, as a selection is.

| Keys | Does |
|---|---|
| `g d` | Open the freeze under the cursor on the strip, to change it |
| `g x` | Take the freeze under the cursor away |
| `.` | Freeze as far again from the cursor, through the same chain |

`g d` opens the freeze as it was kept; `Enter` keeps the changes, rendering it
again, and `Esc` leaves it as it was. `:unfreeze` on this page takes the freeze
under the cursor away, as `g x` does, or the last one if the cursor is on none.
Freezes can overlap: the newest is on top, and `g d` and `g x` find it first.
`;` and the pads play the frozen sound once it's rendered; the waveform still
draws the sample as it is.

## Stretching and shifting

`K` on the waveform lists `Stretch` and `Shift` after the settings, and choosing
either opens a strip of both where the settings rows are, as `:stretch` and
`:shift` with nothing after them do. The badge says `STRETCH`:

| Setting | Is |
|---|---|
| `Stretch` | Its speed, same pitch: `off`, 0.250x to 4.000x, `tempo` |
| `Shift` | Its pitch, same length, in semitones |
| `Cents` | And in cents |
| `Formant` | `kept` keeps a voice's formants as it shifts; off, they move with it |
| `Quality` | `Fast`, `Normal` or `High` (the default): how carefully |

`h` `l`, `=` `-` `+` `_`, `x` and `K` work as they do on the freeze's strip, `=`
and `-` moving a speed a hundredth and `+` `_` a tenth. `tempo` is chosen from
`K`'s list, which says the speed it plays at, and `=` or `-` from it start from
that speed. `;` hears it from the cursor once it's rendered, `Enter` keeps it as
one undo step, and `Esc` leaves it as it was. While the sample is stretched or
shifted, the settings row says so in lavender.

The waveform still draws the sample as it is, and every point stays where it is
on it: a stretch moves them with the sound when it plays, so the slices play the
same hits, and the green playhead follows the stretched sound across the
unstretched waveform. See **Stretching and shifting** in the sounds guide for
the commands and how `tempo` follows the song.

When the pieces are right, `:bake` writes what the sample plays into one new file
in `samples/`, with a cue at each slice, and the sample plays that, its points on
the same sounds; `u` brings the pieces back, and the file stays. `:resample` does
the same into a new sample, leaving this one as it was, and `:export` writes it
outside the project, for the M8 or the Octatrack, or one file per slice. They're
the only commands that write audio, always into a new file: see **Resampling,
baking and exporting** in the sounds guide.

| Command | Does |
|---|---|
| `:bake` | Write what it plays into one new file, and play that |
| `:resample` | The same into a new sample, the track playing it |
| `:export a.wav` | A WAV with a cue at each slice, outside the project |
| `:export slices a` | One WAV per slice |
| `:clean` | List what in `samples/` nothing refers to, to delete |

## Recording

`Space R` records the master into a new sample, from any view, and `Space R` again
stops it. It's resampling, as on an Octatrack, an M8 or a Digitakt: play a pattern, record
what comes out, and slice and play the result. The new sample goes in the bank's first free
place as it starts, so a step's `SMP` can play it while it's still recording. `R` on the
sample page does the same, and the page shows the recording once it stops.

It starts and stops on the next bar, so a loop comes out a whole number of bars long, and
its `Steps` says how many steps it lasts, ready for `Play`'s `Tempo`. Pressed with the song
stopped, it waits, armed, and starts as the song does. The status line shows a dim `󰔟 REC 01`
while it waits, and a red `󰑊 01 3.2s` while it records.

`:record` chooses what's recorded and when, then starts. Its words go in any order:

| Command | Records |
|---|---|
| `:record` | As chosen last: to start with, the master |
| `:record master` | The master, after its limiter |
| `:record track` | The cursor's track, after its fader |
| `:record 3` | Track 03 |
| `:record input` | The input the audio page chooses |
| `:record now` | Starting and stopping at once |
| `:record beat` | Starting and stopping on a beat |
| `:record bar` | Starting and stopping on a bar, to start with |
| `:record thr` | Starting once it passes -30 dBFS, stopping at once |
| `:record thr -18` | The same at -18 dBFS, any level from -60 to 0 |
| `:record stop` | Stop, as `Space R` does |
| `:record cancel` | Throw the recording away |

A track is recorded as it goes to the mix or its group, after its fader and mute.
What `:record` chooses stays for `Space R` until you quit, and isn't saved in the song.

`thr` is the Digitakt's threshold: armed, it waits for the first frame louder than the
level, on either side, and that frame is the recording's first, with the quarter second
before it kept as the margin, so the attack is never clipped. Set it over the input's
hiss and under what you play. A step's `REC` records from the sequencer, for a pattern
that resamples itself at the same place every loop: see **Recorder trigs** in the FX
guide.

A recording keeps a quarter of a second from before it started and after it stopped, so
the sample's start and end can be moved out into real sound, and a loop has some to fade in
from. The input is recorded late by the time sound takes out through the speakers and back
in, as the devices report it, so it lines up with the song.

When it stops, it's written to the project's `samples/` folder with a name of its own, in
mono if its right side is silent or the same as its left. It keeps the level it was
recorded at: `:normalize` brings it up, as a gain. `u` takes the whole recording back.
A recording thrown away is never written, and one the saved song doesn't play is deleted
when you quit. A song not saved yet records into the system's temporary folder, and `:w`
copies what it plays into its own `samples/`.

A recording lasts at most ten minutes. Changing the audio device throws away one going on.

A sample played while it's still recording, faster than it's written, catches up with the
frames not yet recorded. It fades out there over a declick, as a sample does at its end,
rather than stopping dead.

## Which mode you're in

The badge at the left of the status line names the page's mode, and the line
under it says what the keys do there until something else is said.

| Badge | Is | Leave with |
|---|---|---|
| `SAMPLE` | The waveform: `h` and `l` move the cursor | |
| `PADS` | `i`'s pads: `h` `j` `k` play slices, not move | `Esc` |
| `SETTINGS` | `K`'s focus: `h` `l` go along the settings | `Esc` |
| `FREEZE` | `!`'s strip: `h` `l` go along the freeze's settings | `Enter` or `Esc` |
| `STRETCH` | The stretch's strip: `h` `l` go along its settings | `Enter` or `Esc` |
| `VISUAL` | `v`'s selection | `v` or `Esc` |
| `V-SLICE` | `V`'s selection of whole slices | `V` or `Esc` |

With the focus on the settings, the cursor's line is set back, as it isn't
what `h` and `l` move.
