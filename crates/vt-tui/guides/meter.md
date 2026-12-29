<!-- ANCHOR: top -->
# The meter

The column on the right of the screen shows the main output, going into the
limiter. It hides on a very narrow terminal, and while Gen's panel is beside the phrase
view's grid, which takes its room (see **Beside the grid** in the navigation guide).

```
/\/\/\          the scope
Main            the title
  +3  2         highest recent peak in dB, and the most recently limited
L  R  G         left, right, and how much the limiter is taking off
```

## The scope

The small picture at the top of the column is the main output's waveform,
the last 20 ms of it, with left and right mixed. Its height is full level,
`0` on the meter, so a quiet sound draws small, and silence is a flat line
across the middle.

It starts each picture where the sound last rose through zero, as a
hardware scope does, so a steady note stands still rather than scrolling.
A chord or a noisy sound has more than one such place in each cycle, so it
may jump between them. It draws what comes out, after the limiter, and it
hides on a screen too short for it and the meter both.

## The L and R bars

| Part | Means |
|---|---|
| Solid colour | The average level, close to how loud it sounds |
| Dimmer colour above it | The peak, which jumps with each hit |
| A line above that | The highest recent peak, held for a moment |

The numbers are dBFS: `0` is the loudest the output can carry. Inside the program a level can go
past it without harm, and the scale runs up to `+6` so you can see by how much. The number on top
keeps counting if the bar runs out of room.

| Colour | Level |
|---|---|
| Green | Below `-6` |
| Yellow | From `-6` |
| Orange | From `0` |
| Red | Over |

## The G bar

G shows the limiter working: how many dB it is taking off right now. It
hangs down from the top, and its full height is `12`. It has its own scale,
so the numbers beside L and R don't apply to it.

The limiter is a safety, not part of the sound. Up to `0` on L and R it does
nothing at all, so what you hear is exactly what went in. Above `0` it clips
hard, and that is meant to sound bad.

So G should stay empty. Any limiting at all turns the number above it red.
If that happens, the fix is the mix: bring tracks' `Level` down on the mixer, or
with `:tvol`, or lower velocities, until the bars stay under `0`.

## Protecting your ears

The limiter stops levels going past full, but full is still very loud, and a
clipped sound can seem louder than a clean one. Your system volume is what
protects your ears, so keep it at a safe level.

## Turning it off

Switch off `Limiter` on the master's Sound page, after its `Level`, for a
render to keep levels over `0` in its float WAV, so another program can turn
them down. `:set limiter=off` does the same, and `:set limiter=on` puts it
back. G then reads `--`. It is saved with the project.

It doesn't change what you hear while playing: the output clips at `0` either
way, so nothing over full reaches your gear.

## The audio page

The audio page is the project page's second page, `Space 9` then `L`, titled `Audio · this machine`,
as what it sets is kept for this machine, in `audio.ron`, `wheel.ron`, `roto.ron` and
`settings.ron`, not in the song.

It shows which device plays, its rate and its buffer, the input the recorder hears, the mouse wheel,
the Roto-Control and whether `Space d`'s line describing settings shows, then the latency and how
well it's keeping up.

| Keys | Does |
|---|---|
| `H` | Goes back to the project's Song page |
| `j` `k` | Choose a row |
| `gg` `G` | The first or last |
| `=` `-` | Step through its choices |
| Cmd with `l` and `h`, or `k` and `j` | Do the same |
| `K` | Lists them |
| `x` | Goes back to the system's own |

A change takes effect at once: the transport stops, and the song, undo, mutes and solos all stay.
This machine remembers the choice for next time, in `~/.config/vimtracker/audio.ron`.
<!-- ANCHOR_END: top -->
<!-- ANCHOR: rest -->

### The buffer and latency

The buffer is how much sound is worked out at a time. A smaller one answers keys sooner, but leaves
less room when the CPU is busy, so it drops out sooner. Lower it until `late` or `xruns` start to
count up, then go back a step.

`Latency` is the time from working the sound out to it leaving the device. On Bluetooth, most of it
is the headset's own.

### CPU and power saving

`CPU` at the top right is how much of each block's time the sound took to work out, so how close it
comes to dropping out.

A dim `󰌪` before it means the system is running the audio thread slowly to save power: on an
efficiency core or a lower clock, which macOS chooses for a light load at a large buffer, in Low
Power Mode, or because the Mac is hot. The same work then takes longer, so the figure reads higher
than the song is heavy.

On the audio page, the line under the status line says by how much, and about what the figure would
be at full speed:

    󰌪 CPU slowed ×3.6 by power saving, about 8% at full speed

The system speeds the thread up as the work grows, so the leaf is nothing to worry
about while `late` and `xruns` stay at `0`.

### CPU while stopped

Stopped, a track with nothing sounding and nothing moving isn't worked out at all, and nor are the
groups, returns and master once nothing comes into them and their slots have settled, so the figure
is low; it rises for as long as a tail rings out or a note is previewed.

After a sound, a compressor on the master takes about a minute and a half to settle.

An EQ, a filter or a distortion can be left holding a value far too small to hear for good, and a
phaser, a vowel filter or `Down` moves by itself, so with one of those the master keeps working.

### Dropouts and a lost device

Once audio has dropped out, the right of the status line shows a red `󰀦` and how many
times, `late` and `xruns` together, until the device is opened again.

If the device changes or goes away while playing, audio stops and the status line says
so. Choose one on the audio page to play again.

### Input

The `Input` row chooses the input the recorder records, `Space R` with `:record input` (see
**Recording** in the sample editor guide).

It's `Off` to start with, so nothing is opened, and macOS never asks to let the program hear a
microphone, until one is chosen.

It has to run at the output's rate; a list item says so when it can't. Choosing one starts the audio
again, as choosing a device does.

### Monitor

The `Monitor` row, under it, plays the input through the output, as the Digitakt's and the
Octatrack's inputs are heard.

It's mixed in before the master, so the master's effects and limiter have it and a recording of the
master has it too; a recording of the input is the input alone, either way.

| Keys | Does |
|---|---|
| `=` | Turns it on |
| `-` or `x` | Off |
| `K` | Switches it |

It's off every time the program starts, so a microphone near the speakers never howls before you ask
for it.

You hear it later by the output's and the input's latency, the Latency row's and the device's, so
for playing along an interface's own monitoring is quicker.

## The mouse wheel

The audio page's `Wheel` row turns the mouse wheel and the trackpad into a knob on the setting under
the cursor. It's off until you turn it on:

| Keys | Does |
|---|---|
| `=` | Turns it on |
| `-` | Off |
| `K`, `i` or Enter | Switch it |
| `x` | Puts it back off |

This machine remembers it, in `~/.config/vimtracker/wheel.ron`.

### What the wheel does

While it's on, the fingers going up or right raise the setting under the cursor and down or left
lower it, as a level bar fills, wherever `=` and `-` change something, a selection included. Up and
down and sideways work the same.

Speed alone says how far a tick goes, so Shift does nothing, and a list or a toggle goes a choice at
a time and stops at its ends.

Where the pointer is doesn't matter, and clicks and drags do nothing. The guide to selecting and
editing says how far each tick goes.

### Direction

The row below, `Direction`, says which way: with the fingers, as it starts, or against them.
vimtracker asks macOS whether it scrolls naturally as it starts, so the value follows the fingers
either way.

`=`, `-`, `K`, `i` or Enter switch it, and `x` puts it back with the fingers; the wheel itself
leaves it alone. It's kept in `wheel.ron` too.

### Selecting text in the terminal

kitty and Ghostty send vimtracker the mouse while it's on, so a plain drag no longer
selects text. Hold Shift and drag to select, in either. Turning it off gives the terminal
its mouse back.

## The Roto-Control

The audio page's `Roto` row turns on Melbourne Instruments' Roto-Control. It's off until you turn it
on, so opening vimtracker with Ableton Live running never takes the Roto from Live. On that row:

| Keys | Does |
|---|---|
| `=` | Turns it on |
| `-` | Off |
| `K`, `i` or Enter | Switch it |
| `x` | Puts it back off |

This machine remembers it, in `~/.config/vimtracker/roto.ron`.

### Sharing the Roto with Live

While it's on, the Roto is vimtracker's, so set Live's control surface for it to None meanwhile. The
row says whether it's looking for the Roto, connecting, or connected, with its firmware.

Turning it off, or quitting, gives the Roto back: a running Live with the Roto's control surface
takes it again by itself. If it doesn't, choose the Roto in Live's control surface list again, or
unplug it and plug it back in.

Only one vimtracker can have the Roto. If another one has it, this one's `Roto` row says
so; turn it off in the other and this one takes it within a second.

### Beside the keyboard

The Roto works beside the keyboard, not through the screen: it has a track and a
device of its own, which the cursor never moves, so a knob can change an effect while the
keys edit an instrument on another track.

### PLUGIN mode

In its PLUGIN mode the Roto shows one track's devices:

| Order | Devices |
|---|---|
| First | `Macros`, the track's eight macros on knobs 1 to 8 |
| Then | The Sound page's (the machine, `Filter`, `Output` and `Play`) |
| Then | The FX slots |
| Then | The Mod page's (the six mod slots, then `Accumulator` and `Arpeggio`) |
| Then | The live columns of the phrase level with the cursor on that track |

Each of `Macros`' knobs is named by its macro and turned as `=` turns it on the Macros band.

The six mod slots are named by number and type as `M1 ADSR`, `M2 AHD`, `M3 Drum`, `M4 LFO` and
`M5 LPG`.

The live columns are as Gen has them, named by column and fill as `Note Ramp`.

### PLUGIN mode's buttons

Its buttons work as they do for Live and Bitwig.

**FUNC** shows the tracks on the buttons, eight at a time, with the arrows paging through them to
the groups, the returns and the master. A button chooses which track the Roto shows. When the Roto
first connects it shows the cursor's.

**Hold SEL** and press a button to choose a device. The arrows page through the devices eight at a
time.

**Tap SEL** to see the devices' on and off states, and press a button to switch one in or out: an FX
slot's bypass, or a mod slot's switch, as `b` does on the FX and Mod pages.

Only these can be switched off: the others are always on, and an empty slot always off. Pressing one
of those flips its light for a moment, which is the Roto's own doing; it's lit as it should be the
next time the list comes up.

A device chosen while the switches are up, by holding SEL, is only chosen, never switched too.

**The arrows**, with a device shown, turn its pages of knobs.

### How the knobs are laid out

Each knob has its setting's name and colour, and feels like the setting:

| Setting | Its knob |
|---|---|
| A list | Clicks through its choices |
| A centred value such as `Pan` | Has a notch at its middle |
| The rest | Turn smoothly |

The Roto is laid out for its row of eight knobs over eight buttons, not like the screen, the same
way for every device.

**What you play most comes first:** an envelope's `Attack`, `Decay`, `Sustain` and `Release`, a
filter's `Cut` and `Res`, a compressor's `Threshold` and `Ratio`.

**Fixed places.** An effect's `Mix` and `Gain` are always knobs 7 and 8, and every track's `Level`
is knob 1 and `Trim` knob 5.

**One page.** A device keeps to one page, its off/on settings on its buttons, unless it has more
than eight knobs. A mod slot's `Dest` is on the page after, one arrow on.

**The Roto plays and tweaks; the app builds:** choose a machine, an effect, an effect's type or a
mod slot's type with `K` in the app. Each would swap the device's whole layout under your hand, as a
mod slot's layout is its type's.

### A live column's knobs

A live column's knobs are its fill's settings in the order they shape the line, its rows' (`Hits`
and `Rotate`, or the amount of an `Every`, a `Chance` or one of Marbles' rhythms, or a named
rhythm's `Child`) on knobs 7 and 8.

Its fill, its rows' kind, a `Follow`'s source, `Complementary`'s `Side` and a named rhythm's
`Rhythm` and `Part` are chosen in the app, and a list's values are typed there.

`Acid`'s `Pitches` is a knob of two steps, `Roll` and `Keep`, and its range, the `Spread` and `Bias`
of its riff's notes and `Vary` are on its second page.

A `Follow` has its canon's moves on the first page and its `Mutation`, its kinds and `Vary` on the
second.

### Off/on settings

Off/on settings are on the buttons, under the knob they go with, such as Glue's `Auto` under
`Makeup`, a filter's `Safe` under `Res` and a mod slot's polarity under `Depth`, lit for `Bi`: a
press switches it, `u` undoes it, and its light is on while it is.

The Roto shows buttons only for devices stored on it, so vimtracker stores the ones that have off/on
settings there, 11 setups named `vt ...`, beside Live's, when it first connects and again only when
one changes. It never touches another program's setups.

`vimtracker roto-probe --clear-own` removes vimtracker's, asking first.

Until they're written, or if the Roto-Setup app has the Roto's serial port, those devices are shown
with their off/on settings on knobs of two steps.

### Colours

A knob's or a button's colour says what kind of setting it is:

| Colour | What has it |
|---|---|
| Green | Levels, sends, trims, mixes, gains, and a compressor's dynamics |
| Blue | A filter's cutoff, resonance, type and cuts, and an EQ's bands |
| Teal | Pan |
| Yellow | Times, rates, lengths, glides and pitches |
| Violet | What a mod slot, the accumulator or the arpeggio does |
| Orange | Drive, and a machine's or an effect's own character |
| White | Choices: a machine, an effect, a sample, a type, off and on |

### Turning a knob

Turning a knob edits the song as keys do, and `u` undoes it: everything from touching a knob to
letting it go is one undo step. A smooth knob sets the fine digits too.

Its screen shows the value as the app writes it, such as `-14.8 dB`, `1/16` or `Overdrive`, as it
turns or when it's touched.

When the keys, an undo or another song change a setting the Roto shows, its knob turns to it by
itself and shows the new value; a knob being touched is never moved under your hand.

### MIX mode

In its MIX mode the Roto is the mixer, as it is for Live, and again it doesn't follow the cursor.

**The knobs** are eight tracks' levels at first, and **the buttons** their mutes, lit while a track
is muted. The sound tracks come first, then the four groups, each in its group's colour, and the
arrows page through them eight at a time. Touching a knob chooses its track.

**Level's knob has a notch at 0 dB**, the Roto's own; fully down is silent and fully up +6 dB.

**Hold SEL** to change what they do: the knobs to Level, Pan or a send, and the buttons to mutes or
solos. To choose a send, press the SEND button again while holding SEL: each press steps on, Send A
to Send B. Let go of SEL and the knobs move it.

**FUNC** shows the track you last touched alone: its Level, Pan, Send A and Send B on the first four
knobs.

**Both arrows together** show the returns and the master, the arrows blinking green; both again go
back. The master can't be muted or soloed, so its button does nothing.

**The meters** show each track's level as the mixer page does, turning yellow at -6 dB and red at 0
dB.

Its knobs edit the song as the keys do, one undo step from touch to let-go, and its mutes and solos
are the keys' `Space m` and `Space s`.

### The transport button

In either mode the Roto's transport button puts PLAY, STOP and RECORD on its buttons:

| Button | Does |
|---|---|
| PLAY | Plays from where it stopped. Lit while it plays |
| STOP | Pauses and, pressed again, goes back to the start |
| RECORD | Arms recording as the keys do |

## Describing settings

The audio page's last row, `Describe`, shows the line that says what the setting under the cursor
does, as `Space d` does anywhere: they're the same setting, so either turns it on or off.

| Keys | Does |
|---|---|
| `=` | Turns it on |
| `-` | Off |
| `K`, `i` or Enter | Switch it |
| `x` | Puts it back off, as it starts |

It stays as you left it the next time vimtracker starts, in every project, kept for this machine as
`describe` in `~/.config/vimtracker/settings.ron`.
<!-- ANCHOR_END: rest -->
