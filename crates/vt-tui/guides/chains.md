# Phrases and chains

A **phrase** is a run of steps. A **chain** is the list of phrases one track
plays in order, each with its own transpose. Tracks can loop at different
lengths.

Each track has its own chains and phrases, numbered from `00` to `FF`. Chain
`03` on one track has nothing to do with chain `03` on another. To use a
part on another track, copy its steps with `y` and `p`.

## Tracks of different lengths

Each track loops at its own length, for as long as the song plays. A 3-step
hat against a 4-step kick drifts, and lines up again every 12 steps. Playing
from the top lines everything up.

### The tracks beside yours

In the phrase view, the notes beside your track are every track's own phrase, in order, each
named over its column on the row of headings, and each with its own `>` in a cell of its own.
Your track is among them, with its number marked in green.

Row `00` is each track's loop start, and a column ends where its track ends. A note is dim and
an empty row's `---` faint, so where the other tracks play stands out.

### Laid out in time

The view is laid out in time. A line is one of your track's steps, so a row lasting several
pulses takes a line for each, the ones after its first dim, and each column beside it shows the
note its track starts in that line's time.

| Track beside | Shows |
|---|---|
| A slower one | Blank lines |
| A faster one, more than one note in a line | The first, with `⋮` before it |

`j`, `k` and counts still go by rows.

| Keys | Does |
|---|---|
| `z i` | Collapse the view to a line a row, or lay it out in time again |

Collapsed, the columns go by row number, so notes on one row don't always
sound together: follow the `>` marks to see how tracks line up.

### Resets

To bring them back together on a schedule, set a reset:

| Command | Does |
|---|---|
| `:reset 64` | Send every track to its start every 64 steps |
| `:reset 0x40` | The same, in hex like the row numbers |
| `:reset off` | Let them run, the default |

The status line shows `Reset 64` while one is on. A track longer than the reset never reaches
its end.

A single track can have a reset of its own: its `Reset`, in the Sound page's Play device.

You can change it while playing: the beat stays put, and if the tracks are already past the new
reset they go back on the next step. LFOs keep running through a reset.

## The chain view

Press `Space 2`. The row past the end, shown as `--`, adds a phrase.

| Keys | Does |
|---|---|
| `j` `k` | Next or previous row |
| `gg` `G` | The first row, or the empty one at the end |
| `h` `l` | Phrase or Transpose column. `0` and `$` do the same |
| `gd` | Open this phrase, or add one on the empty row |
| `i` | Type a phrase number in hex or a transpose, then `Enter` |
| `=` `-` | Next or previous phrase, or transpose by a semitone |
| `Ctrl-a` `Ctrl-x` | The same as `=` `-` |
| `+` `_` | Phrase number by `10` in hex, or transpose by an octave |
| `Cmd-l` `Cmd-h` | As `=` `-`, without moving |
| `Cmd-k` `Cmd-j` | As `+` `_`, without moving |
| `K` | Choose this row's phrase from a list |
| `x` | Transpose back to 0 |
| `dd` `yy` `p` | Remove a row, copy it, or add the copy below |

Typing a phrase number that doesn't exist creates that phrase. Transpose is
in semitones, up to 48 either way.

### Chain order

A chain plays its rows top to bottom unless its track's `Chain` and `Chain jump`, at the foot of
Gen's `Phrase` device, the second shown there as `Jump`, say otherwise.

| Setting | Is |
|---|---|
| `Chain` | The order its rows play in |
| `Chain jump` | The chance, `00` to `FF`, that a row plays any of its phrases |

`Chain` is from the same list as `:order` for a phrase's rows: `Forward` as written, then
`Reverse`, `Up-down`, `Shuffle` and the rest. So a chain of four phrases in `Up-down` plays
`1 2 3 4 3 2`, carrying on from where it was each time round.

`Chain jump` plays any of the chain's phrases instead, as the Play device's `Jump` does for a
phrase's rows.

Each row keeps its own length, so the chain keeps its time: a shorter phrase played in a longer
row's place starts again from its top, and a longer one is cut short. Each plays with its own
row's transpose.

Both are read as the chain moves on to its next row and held until it moves on again, whether
`Cue` is on or off, so a turn while a phrase plays is heard from the next.

A step's `CORD` or `CJMP` sets them the same way: a lock still holding as the next row starts,
on a row at or after the phrase's last note, sets that row alone. A macro or a mod slot can go
to them too.

The dealt orders and the jumps are drawn from the project's seed, so a render plays the same
chain.

Sections and launches still choose which chain plays, and `LST` foresees the phrase the next row
will play, jumps and all, unless `Chain` or `Chain jump` changes before it starts.

A chain of one phrase plays it whatever they say. The Roto has them on the `Phrase` device's
second page.

## Sharing and copying

A link, `󰌷`, after a phrase's or chain's number means it plays in more than
one place on this track, so an edit changes all of them. A `*` at the end of the
status line means only that there are unsaved changes.

| Keys | Does |
|---|---|
| `gc` | Copy this phrase, and use the copy here |
| `gC` | Copy this chain and all its phrases |
| `grr` | List where this track plays this phrase |
| `:bloom` | Grow branches from this phrase, each a mutation of the one before |

`:bloom` puts the path through the phrase and its new branches in this row's
place, so a chain of one phrase becomes a few bars that wander from it and come
back: see **Selecting and editing** for the paths and what a branch changes.

## Tracks

| Keys | Does |
|---|---|
| `W` `B`, `]b` `[b` | Next or previous track |
| `:chain 2` | Choose which of its chains this track plays |
| `:track add 4` | Add 4 tracks |
| `:track del` | Remove the last track, with its chains and phrases |
| `:tvol C0` | Set this track's level in hex, shown as `TVol` |
| `Space 5` to `Space 7` | The track page: sound, modulation, effects; `L` macros |
| `Space 8` | Gen: the phrase's live generators |
| `Space m`, `:mute` | Mute or unmute this track |
| `Space s`, `:solo` | Solo or unsolo this track |
| `Space g m`, `Space g s` | The same, at the next line of the launch grid |
| `Space M` | Clear all mutes and solos |
| `Space e` | Give this track's faders back to its steps |
| `Space E` | The same for every track |

A tap of `m` or `s` switches the mute or solo and leaves it. Hold the key down
for longer than about a third of a second and it switches back when you let go,
for a drop while jamming. A save while the key is down keeps it as it was. A
muted track shows `󰝟` after its name, and a soloed one `󰋋`.

## The level scale

Levels work like Ableton's faders: even steps in dB, with room above 0. Track
level, `Trim`'s steps, the sends, `LEV`, `VOL`, `SNA` and `SNB` all use this scale,
and all are two hex digits, as a quarter of a dB is the scale's step: there's no
fine part, and a glide still sweeps smoothly between two values.

| Value | Level |
|---|---|
| `F8` | +6 dB, the top. Anything higher snaps to it |
| `F0` | +4 dB |
| `E0` | 0 dB, where tracks start |
| `D0` | -4 dB |
| `C0` | -8 dB |
| `80` | -24 dB |
| `40` | -40 dB |
| `00` | Silent |

Every `10` in hex is 4 dB, so `+` is 4 dB louder, and `4=` is 1 dB.

## Velocity and level

Velocity belongs to each note in a phrase. A track's level is separate, so you
can rebalance a track without touching a note. A phrase can still move it, as
an Ableton clip can: `LEV` sets the fader and `VOL` moves the sound up and down
from it; see **Fader automation and relative modulation** in **FX commands**.
The level also turns down what the track sends to the delay and reverb.

## Songs

A song is a list of sections, each choosing one of every track's chains.
Press `Space 1` for the song view, with a row per section. The other views edit
the section the cursor is on, and `Sec 2/4` on the status line says which.

| Keys | Does |
|---|---|
| `j` `k` | Next or previous section |
| `gg` `G` | The first or last section |
| `h` `l` | Previous or next column |
| `0` `$` | The length column, or the last track's |
| `=` `-` `+` `_` | Change the value. `Ctrl-a` and `Ctrl-x` are `=` `-` |
| `Cmd-l` `Cmd-h` | As `=` `-`, without moving |
| `Cmd-k` `Cmd-j` | As `+` `_`, without moving |
| `i` | Type a length, repeat or BPM, or a chain's two hex digits |
| `x` | Back to Rpt 1, new, the song's tempo or scale, or no chain |
| `K` | Start: new or reset. BPM: type one. Scale or a track: choose |
| `gd` | Open this chain's phrase, its rows if several, or add a chain |
| `gC` | Copy this chain and its phrases, for this cell alone |
| `a` | Add an empty section after this one |
| `gc` | Copy this section after itself, using the same chains |
| `dd` | Remove this section |
| `Enter` | While playing, play this chain next on its track, or stop on `--` |
| `C` | While playing, add a section of what's playing, and stay on it |
| `;` | Hear its first row |
| `V` | Select sections, for `:loop`. `V` again or `Esc` ends it |

`z a` folds a group's tracks into its column, `z M` folds every group and `z R`
opens them: see **Folding a group** in **The Sound page, output and groups**.

### Sections

Sections play in order, and the song goes round to the first at the end.

A section lasts as long as its longest chain unless you set its length, which cuts its chains
short or lets them loop on.

An empty section is skipped until it has a chain or a length, and one with only a length is a
rest. A `:reset` belongs to one section.

### Rpt

**Rpt** is how many times a section plays before the song moves on. Its chains keep
going across repeats unless Start is `reset`. A hold or `:loop` keeps it going
after its last repeat.

### Start

**Start** says what a section does to the tracks.

| Start | Does |
|---|---|
| `new` | A track given a different chain starts it from its top |
| `reset` | Every track goes back to its start |

With `new`, a track given the same chain keeps going, so a part can run across sections. Give
the same chain to two sections of 32 steps and a 64-step chain plays through once.

`reset` sends every track back to its start each time the section's length comes round, so each
repeat is the same.

At the end of the song, every chain starts from its top, and a section looping on itself leaves
its chains running.

### BPM

**BPM** gives a section a tempo of its own, as a scene's tempo in Ableton's Session View or a
pattern's on an Elektron: a half-time break, or a faster last chorus. `--` plays at the song's
tempo, the one the project page and `:bpm` set.

| Keys | Does, on the BPM column |
|---|---|
| `=` `-` | Move it a BPM, starting from the song's |
| `+` `_` | Ten |
| `i` | Takes a tempo as `:bpm` does, such as `140` or `137.5` |
| `x` | Goes back to the song's |

The tempo jumps at the section's first step, and the next section plays at its own or the song's
again; there are no ramps between them.

Every track keeps its speed, so its steps are as many of the song's sixteenths as before, each
at the section's tempo, and so do a step's groove, nudge and gate, the LFOs and the delays and
other effects that keep time with the song.

A launched chain plays at the tempo of the section the song is on, and each section `:loop`
keeps playing has its own.

While a section with its own plays, the status line's BPM shows it, and the project page's `BPM`
stays the song's, with what's playing beside it.

A `:render` and its `--stems` play each section at its tempo. It's saved with the song.

### Scale

**Scale** gives a section a scale of its own, so a bridge can go to the relative minor or a last
chorus up a tone. `--` plays in the song's scale, the one the project page and `:scale` set.

| Keys | Does, on the Scale column |
|---|---|
| `=` `-` | Move the root a semitone, starting from the song's scale |
| `+` `_` | Step through the kinds |
| `K` | Lists the kinds on the section's root |
| `x` | Goes back to the song's |

From the section's first step to its last, everything that reads the scale reads its own: an
`RND`, an `ACU` and an `ARP` on its rows, a mod slot in scale on `Pitch`, and a live generator's
notes, which play through it while the phrase keeps them as written in the song's.

Notes you wrote yourself play as written, as a scale never changes those. A launched chain plays
in the scale of the section the song is on.

The phrase view enters notes in the scale of the section under the cursor, and the status line's
`Scale` says which; see **Scales** in **Note entry**. It's saved with the song.

### Playing the song

| Keys | Plays |
|---|---|
| `Shift-Tab` | The song from the top |
| `Space c` in the song view | From the section |
| `Space c` in a phrase or chain | From that step of this track's chain |

From the section, each track is where the song would have it. From a phrase or chain, the other
tracks stand as they would at that step of the section.

`:loop` keeps playing the section being edited while you work on it, and `:loop` again goes back
to the song.

A `:render` of a song covers it once through, and `--stems` does too.

### Looping sections

To loop several sections, press `V` on the first, move to the last, and `:loop`. They play in
turn, each from its start, and round again, so a verse and a chorus can alternate for as long as
you like.

A bar down the left of the song view marks the sections looping, and the status line says
`Sec 2/4 loop 2-3`.

`:loop` alone, on one of them, goes back to the song: the section playing plays to its end, and
the song moves on from there.

While playing a section outside the new loop, the loop's first section starts on the next line
of the launch grid, as a launch does. Until then the bar is dim and the status line shows
`󰔟 LOOP`.

So `V` over the chorus and `:loop` jumps to it on the next bar, and `V` back over the verse and
chorus and `:loop` takes the song back round both.

## Jamming

While the song plays, `Enter` on any chain, on any row, plays it on that track at the next line
of the launch grid. The song stays on the section it's on.

| Mark | A chain |
|---|---|
| `~` | Waiting to start |
| `>` | That's been launched |

While one waits, the status line shows `󰔟 LAUNCH`, as a realign waiting shows `󰔟 REALIGN`.

A launch doesn't change the song, and it ends when the song moves on or plays again. A chain
still waiting when the song moves on starts with the new section.

### The launch grid

`:launch` sets the grid for the whole song, counted from the start of the section:

| Command | A launch starts |
|---|---|
| `:launch step` | On the next step |
| `:launch 1/4`, `1/2` | On the next beat, or half bar |
| `:launch 1bar`, `2bar`, `4bar`, `8bar` | On a bar, or so many |
| `:launch 12` | Every so many steps |
| `:launch chain` | When the track's own chain ends |
| `:launch` | Show which it is |

`1bar` is the default. A longer chain is cut at the line, and a shorter one loops
until it. Launching the chain already playing starts it again.

### Realigning

Tracks that have drifted apart can be brought back together on the same grid,
once, as a `:reset` would, without changing what they play:

| Keys | Does, while playing |
|---|---|
| `Space A` | Send every track back to its start at the next line |
| `Space a` | Start this track's chain again at the next line |

Press either again before the line to take it back. While one waits, the status
line shows `󰔟 REALIGN`. With `:launch chain` they wait for the next bar.

### Passing speeds round

Tracks' clocks can be passed round, too, as on 4ms' Shuffling Clock Multiplier:

| Keys | Does |
|---|---|
| `Space o` | Each track of this group takes the next one's `Speed` |
| `Space O` | The same round every track |

In Visual, `Space o` goes round the tracks selected.

It's heard from each track's next step, and as many presses as tracks bring the
speeds back. While recording, it writes held `RATE`s on the next rows instead:
see **Rotating speeds** in **FX commands**.

### Mutes and solos on the grid

Mutes and solos can land on the grid too, for a drop or an entry on the bar:

| Keys | Does, while playing |
|---|---|
| `Space g m` | Mute or unmute this track at the next line |
| `Space g s` | Solo or unsolo this track at the next line |

Arm several, on as many tracks as you like, and they all switch together on the same line.

Press one again before the line to take it back, and `Space m`, `Space s` or `Space M` switch at
once, taking back any waiting.

While one waits, the status line shows `󰔟 MUTE` or `󰔟 SOLO`, and the track shows `󰔟` in place of
its mute or solo, in the phrase view's overview and on the mixer.

With `:launch chain` they wait for the next bar. Stopped, nothing is coming round to wait for,
so they switch at once.

### Labels

`:label verse bass` names the chain under the cursor, in the song and chain views,
and `:label` alone clears it. Its number stays what rows refer to. The status line
shows the label of the chain under the cursor, and `K` searches labels as well as
numbers. Each chain's label stays with it wherever it's used.

### Keeping what you hear

When you like what you hear, `C` adds a section below with what each track is playing, and
carries on in it without a break. It keeps the length, Start, BPM, scale and `:reset` of the
section it came from. A stopped track becomes `--`.

Keep going to build up an arrangement a row at a time. Tracks launched at different times can be
out of step, so a row can sound different played from its start.
