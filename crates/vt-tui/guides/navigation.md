<!-- ANCHOR: top -->
# Navigation

These work in Normal mode. If `j` is writing notes, you are in Insert, so
press `Esc` first. The status line shows your mode, and the column you are
on beside it.

## Moving around a phrase

| Keys | Does |
|---|---|
| `j` `k` | Next or previous step |
| `h` `l` | Previous or next field |
| `w` `b` | Next or previous part: the note, then each FX slot |
| `0` `$` | Start or end of the row: Note, or the last FX value |
| `}` `{` | Next or previous beat, which is 4 steps |
| `gg` `G` | First or last step of the loop |
| `H` `M` `L` | Top, middle or bottom of the screen |
| `Ctrl-d` `Ctrl-u` | Half a screen down or up |
| `Ctrl-e` `Ctrl-y` | Scroll the view without moving the cursor |
| `Up` `Down` | Previous or next step, as `k` and `j` |
| `Left` `Right` | Back or on by the grid, as in Insert |
| `Shift-Left` `Shift-Right` | To the previous or next row on the grid |

The arrows move as they do in Insert, so the same keys walk the grid whichever
mode you're in: `Right` from row `02` with the grid at a beat goes to `06`, and
`Shift-Right` to `04`. The grid is `Grid` on the status line, which `Option-1`
and `Option-2` narrow and widen. A count repeats them, `2 Right` two grid steps,
and in Visual they move the selection's end.

## Counts

A number before a motion repeats it, as in Vim.

| Keys | Does |
|---|---|
| `4j` | Down 4 steps |
| `2}` | Down 2 beats |
| `8G` | To the 8th step of the loop, counting in decimal |
| `5Ctrl-e` `5Ctrl-y` | Scroll the view 5 rows, rather than 3 |
| `5H` `3L` | To the 5th row on screen, or the 3rd from the bottom |
| `8Ctrl-d` `8Ctrl-u` | Down or up 8 rows, and 8 from then on, as in Vim |
| `2W` `2B` | In a selection, reach 2 tracks on or back |

A key with no use for a count, such as `M`, drops it, so it never goes on to the
key after.

Step numbers on screen are hex, so step `10` on screen is the 17th step.

The fainter number left of each step is how far it is from the cursor, as in
Neovim's relative line numbers. It is decimal, so it is the count to type:
if a row shows `10`, then `10j` or `10k` lands on it.

## Moving between things

| Keys | Does |
|---|---|
| `W` `B`, `]b` `[b` | Next or previous track |
| `]g` `[g` | Next or previous group, folded or open |
| `]p` `[p` | Next or previous phrase in the chain |
| `]P` `[P` | Last or first phrase in the chain |
| `Option-1` `Option-2` | Narrower or wider grid in Insert, as `l` `o` on notes |
| `Option-s` | Scale on or off. See **Note entry** |
| `Space 1` | Song view |
| `Space 2` | Chain view |
| `Space 3` | Phrase view |
| `Space 4` | Mixer |
| `Space 5` | Track page: Sound, the machine, filter and output |
| `Space 6` | Track page: Mod, the envelopes, LFOs and mod slots |
| `Space 7` | Track page: FX, the effects |
| `Space 8` | Gen, the phrase's live generators |
| `Space 9` | Project: song settings, and this machine's audio |
| `Space 0` | Sample page: this track's sample, big |
| `Space Space`, `Space ff` | Pick a view. `Enter` flips back to the last one |
| `Space fb` | Pick a track by number or name, like a buffer |
| `Space t` | Show or hide the macro panel, this track's macros |
| `Space T` | Into the macro panel, to turn them; `Esc` comes back |
| `Space d` | Describe the setting under the cursor, or stop |
| `Ctrl-o` `Ctrl-i` | Jump back or forward, as in Vim's jump list |

### Whole views

`Space 5` to `Space 7` open the track page on one of its first three pages, each where you left its
cursor, and `H` and `L` still go between them and on to the fourth, Macros, the track's macros.

`Space 8` opens Gen, the phrase view's second page, as the whole page, where `H` goes back to the
grid; `Ctrl-w v` puts it beside the grid as a panel (see **Beside the grid** below).

`Space 9` opens the project page on whichever of its two pages you saw last: Song, the song's own
settings, and Audio, this machine's device, rate and buffer, which are kept with the machine rather
than the song. `H` and `L` go between those too.

### The view picker

The view picker, `Space Space`, lists every view with the key that opens it, the track
page by its four pages and Gen as `phrase: gen`, so it teaches the keys as it's used.

### The phrase view's title

The phrase view's title names its two pages after the track, `Track 01  Grid  Gen`, the grid's bold,
as the track page's names its four.

It then shows the chain the phrase is in, `Chain 02  00 03 03 07`, its phrases in order with this
one in the cursor's colour, so `]p` and `[p` are seen moving along it.

A phrase that plays in more than one place has a link after its number, and a chain too long for the
title is cut with `…`.

After the chain comes the phrase's own header, `Order Forward  Speed --` (see **Speed** in the
editing guide):

| Keys | Does |
|---|---|
| `k` on row `00` | Goes up onto it |
| `h` `l` | Go between the two |
| `j` | Comes back down |

`k` goes up onto it as `k` goes up into a device's title on the track page.

### The row inspector

`Space i` shows the row inspector right of the other tracks' columns: the cursor's row spelled out,
its note's MIDI number, its velocity as a bar, what its gate does, its length, and each FX by the
setting's name, with its value in its units and its mark.

It follows the cursor, and `Space i` hides it again. With many tracks it gives way, so every track
keeps its column, and comes back when there's room.

### Beside the grid

Gen opens as a panel beside the grid, the side form: on the left the phrase's own columns, Note to
FX 3, 67 columns at 163x42, and on the right the panel, the other 95, under its own title,
`Gen   Phrase 00`.

While it shows, the main meter, the other tracks' columns, the row inspector and the timeline are
hidden, so the grid and its generators have the screen; `Space i` and `zi` still switch them, and
they come back as you left them when the panel closes.

The panel draws no previews: the column beside it is the preview. Vim's window keys go between the
two:

| Keys | Does |
|---|---|
| `Ctrl-w l` | The keys to Gen, opening its panel beside the grid if it isn't |
| `Ctrl-w h` | The keys to the grid, the panel staying |
| `Ctrl-w w` | The keys to the other one |
| `Esc` | In the panel, the keys back to the grid |
| `Ctrl-w o` | Gen as the whole page, with its previews and the meter |
| `Ctrl-w v` | Gen beside the grid again; from the grid, the keys stay |
| `Ctrl-w c` | Close Gen: the grid as it was, the meter back |
| `gl` | The panel to the live column's device, keys staying |
| `gL` | The panel open on the live column's device, keys in it |

With the keys in the grid, every grid key works as it does, and the panel stays in view; with them
in the panel, they're Gen's (see the Gen guide).

`gl` moves the panel rather than opening the shape panel, which shows nothing the device doesn't,
and `gL` opens the side form whichever you used last.

`S` still opens the shape panel on a selection, drawn at the top left of Gen's panel so the grid's
columns stay in view; `L` there lands in the new generator's device with the keys in the panel, and
`Enter` or `Esc` leaves them in the grid.

`Space 3` goes to the grid with the panel still beside it, and `Ctrl-w c` closes it. `Space 8` is
always Gen as the whole page, as every number key is a whole view, and closes the panel too.

### Which side has the keys

The side with the keys has its frame in blue, the focus colour: the grid's frame, or the frame of
the panel's device the cursor is in. The other side's cursor sits back, dimmed, so you still see
where it is.

The status line's mode, `NORMAL` or `GEN`, and the bold `Grid` or `Gen` in the title say the same.

Blue frames work the same way wherever another area could take the keys: the macro panel's rule
while `Space T` has put the keys in it, the shape panel, and a buffer of tokens open over its page.
In each, the page's cursor behind sits back. Insert still turns the grid's frame green.

While the keys are in the grid the panel follows its cursor, onto the device of the column it's on,
and while they're in the panel its device lights its rows in the grid and shows its column's values
as bars (see the Gen guide).

## Lists

`K`, `Space Space`, `:sample` and the others open the same list, in a box over the page, with a
search line above it. It opens on what's chosen now, marked with a `•`.

Long lists, such as `Dest` and the FX commands, keep their items in categories: dim headings with a
count, which open and close. The one with what's chosen in it starts open, and the rest closed.

The title shows how many items match, out of how many there are.

| Keys | Does |
|---|---|
| `j` `k` | Down or up. A count goes further, as in `3j` |
| `gg` `G` | The first row or the last. `5G` goes to the fifth |
| `Ctrl-n` `Ctrl-p` | Down or up, in the search too |
| `Ctrl-d` `Ctrl-u` | Half the list down or up, in the search too |
| `zz` `zt` `zb` | Scroll the cursor's row to the middle, top or bottom |
| `l` `Enter` | Open a category and go into it, or choose |
| `h` | Close the category, from inside it or on it |
| `/` | Search |
| `?` | These keys, in `Space k`'s list, closing back to the list |
| `Esc` | Close, or leave the search for the list |

### Scrolling a list

A long list scrolls before the cursor reaches its edge, keeping three rows beyond it in
view, as Vim's `scrolloff` does, so you can see what's coming. It stays where it is as the
cursor turns round, and `zt` and `zb` keep those three rows too. `zz` and `zt` can scroll
past the end of the list, as in Vim, so the last rows can sit in the middle or at the top.

### Searching a list

Any other letter starts a search with itself: on Machine, `K` then `pl` finds `Plaits`. A name that
starts with one of the keys above, such as `ladder` or `zap`, needs `/` first.

A search looks through every category, ranks the best match first, shows each match's category
beside it, and picks out the letters it matched.

Each word of a search matches on its own, so `pi sc` finds `Pitch in scale`.

A search looks through what each item means as well as its name, but a name comes first: in a Steps
slot's modes, `note` finds `Note` before `Trig`, whose meaning says `note`.

Digits then `Enter` choose by number, as for a chain or a phrase.

The tracks and the FX commands open on their search instead, as they're usually found by name.

`Esc` goes from the search to the list, keeping what it found so `j`, `k` and `zz` move through it,
as `Esc` leaves Insert mode, and a second `Esc` closes the list. Typing a letter in the list starts
a new search.

## Files

Samples, kits and projects are chosen in the same list as a tree of folders: `:sample`, `:kit`,
`:e`, `:w`, `:new` and `:render` with nothing after them, and `Add a file` in the bank's list, which
`K` opens on the Sound page's `Sample`.

At the top are the places it starts from, each with why it's there: `recent` for the last few you
chose from, then the project, your sample or kit folders, `here` for where the program was run from,
and `home`.

It opens on the current file, with its folders open.

Only what fits is listed: samples and folders, kits and folders, or projects and folders, and hidden
files are left out.

A kit opens like a folder to its sounds, whether choosing a sample or a kit; in `:kit` they can be
marked and loaded as new tracks (see **Starting from a kit** in **Sounds, samples and kits**).
<!-- ANCHOR_END: top -->
<!-- ANCHOR: rest -->

Each row has an icon that says what it is. They are dim, the one already chosen is
green, and a warning is red.

| Icon | Is |
|---|---|
| 󰉋 󰝰 | A folder, closed or open |
| 󱍙 | A project |
| 󰕰 | A kit, as a grid of pads |
| 󱓻 | One of a kit's sounds, as a pad |
| 󰄶 | A kit's sound with variants or layers, which `l` opens |
| 󰄲 󰄷 | A kit's sound marked to load, in `:kit` |
| 󱑽 | A sample |
| 󰑖 | A loop: tagged `loop`, see **Tags** below |
| 󰀦 | A file that has gone, or won't read |

A sample is shown as a loop when it's tagged `loop`. A file that won't read is found out
when the cursor reaches it.

| Keys | Does |
|---|---|
| `l` `Right` | Open a folder and go into it, or choose |
| `h` `Left` | Close the folder, from inside it or on it |
| `Backspace` | Go up: the folder at the top becomes its parent |
| `H` | Show hidden files, or hide them |
| `P` | Show the preview, or hide it |
| `A` | Stop playing samples as you move, or start |
| `/` | Search what's been opened |
| `#` | Search by tag, below the open folders |
| `T` | Change the tags of the sample, kit sound or preset |

The hint under the list shows `H`, `P` and `A` each with a switch, its knob right and
green while it's on, and left and faint while it's off.

The numbers down the left count from the cursor, so `12j` can be read off them. A
search matches names exactly, ignoring case, among the folders you've opened, and
shows each match under its folders.

### Tags

Samples, kits' sounds and presets have tags, such as `kick`, `snare`, `loop`, `one-shot`, `bass` or
`pad`, to find things across folders, as Ableton's browser, Elektron's sound pool and Splice do.

### Guessed tags

Most are guessed, so a sample library has them from the start.

**From the name,** or failing that the nearest folders: `Kick 909.wav` and anything in a `Kicks`
folder are `kick`, `BD01` too, and `Hihat Open` is `hat` and `open-hat`.

**Loop or one-shot,** from the folders, as Ableton's `Loops` and `One Shots`, then `loop` or a tempo
such as `120 bpm` in the name. A drum is a one-shot unless something says it's a loop.

Once a sample has been read, for its preview or to play it, one that fades to silence is a one-shot,
and one cut while still sounding is a loop, where nothing else said.

**From a kit's label:** a kit's `BD` is a `kick` and its `OH` an open hat.

**What a preset is:** `sound`, `effect` or `patch`, and a sound's machine, such as `synth`, `analog`
and `acid`, or `drum` and `kick`, or `sampler`.

### Searching by tag

Start a search with `#` for a tag: `#kick` lists every kick below the folders that are open, reading
the folders inside them as it goes, not only those you've opened, and shows each under its folders,
with how many it found at the top.

Each word after a `#` is another tag, and the other words search names as before, so
`#kick #one-shot 909` finds the 909 kick one-shots. A `#` alone lists everything below the open
folders.

While a tag is being typed, a row under the search shows the tags that could finish it, with how
many have each, and `Ctrl-y` takes the first.

### Changing tags

`T` changes the tags of what's under the cursor: they're typed after a `#` on the search line,
starting with the ones it has, so a wrong guess is taken off by deleting it.

| Keys | Does |
|---|---|
| `Enter` | Keeps them |
| `Ctrl-y` | Finishes a tag from those in use |
| `Esc` | Leaves them as they were |

A tag is lower case, letters, digits and dashes, up to 24 characters; a space or capital typed
becomes a dash or lower case.

A preset's kind and machine are always its tags, so `T` leaves them out.

### Where tags are kept

The tags you give a sample are kept in `tags.ron` in the config folder, by what's in the file, so
they follow it when it's moved or renamed, and nothing is written beside your samples. A preset's
are kept in its own file.

The tags you give show dim at the right of the row, and the preview shows them all, yours plain and
the guesses dim.

## The command line

`:` opens the command line, in a box over the middle of the page. What could finish the word you're
typing is listed under it as you type, with nothing chosen, so `Enter` still runs what you typed.
`Tab` completes it, as `Ctrl-n` does with Neovim's completion keys: command names, `:set` keys and
their values, each command's own words, such as `:launch 4bar` and `:track add`, kit names, and
paths for `:e`, `:w`, `:new`, `:sample`, `:render` and `:kit`.

Paths go one folder at a time, and `~` is your home folder.

| Keys | Does |
|---|---|
| `Tab` `Shift-Tab` | Fill in what the matches share and go into the list |
| `Tab` `Shift-Tab` | In the list, the next match and the one before |
| `Ctrl-n` `Ctrl-p` | The same as `Tab` and `Shift-Tab`. Typing narrows the list |
| `Ctrl-y` | Take the match from the list, or complete as `Ctrl-n` does |
| `Ctrl-e` | Close the list and put back what was typed |
| `Enter` | Take the chosen match, or with none chosen run the line |
| `Esc` | Close a list you went into, or leave the line |
| `Up` `Down` | Earlier commands, those starting with what is typed |
| `Ctrl-r` | A new random name, on a `:w`, `:new` or `:render` line |

The commands you run are kept for next time in `history.ron`, beside `settings.ron`,
the last 100, with one run again moved to the end.

## When you forget

Press `Space` or another prefix and wait: a popup lists what can come next.

### What a setting does

`Space d` puts a line above the status line, and above the macro panel if it shows, that says what
the setting under the cursor does and what its value means now, as
`Res 38 %: how much the filter rings at its cutoff`.

On a list it says what the setting does and then what its choice does:
`Filter: which filter the sound goes through`, then `LP: Low-pass, clean, 12 or 24 dB`.

It follows the cursor on the Track page's four pages, in the shape panel and in the macro panel, the
same key in each, and stays on until `Space d` again. Elsewhere it takes no room.

This machine remembers it, so it's as you left it the next time vimtracker starts, in every project:
the project page's Audio page (`Space 9`, then `L`) has it as its last row, `Describe`, the same
setting, kept in `settings.ron`.

### Keys and guides

| Keys | Does |
|---|---|
| `Space k` | Lists every key |
| `?` | Opens the guide for what the cursor is on, at its section |
| `Space ?` | Opens these guides, on the one for the page you're on |
| `?` in a guide | Goes back to the list, on the guide you were reading |
| `?` in a list | Opens `Space k`'s list at the list's own keys |

For `Space ?`, the mixer's guide is the Sound page's, and the phrase view's this one. Closing
`Space k`'s list opened from a list goes back to the list as it was.

### What ? opens

`?` goes by the view, and on the track page and the phrase view by what the cursor is on. `q`
closes the guide, back where you were.

| Where | Cursor on | Opens |
|---|---|---|
| Phrase view | Note or velocity | Navigation |
| | Nudge | Note entry, at nudging |
| | Gate | Note entry, at **Gates** |
| | An FX column | FX commands |
| Chain view | | Phrases and chains, at the chain view |
| Song view | | Phrases and chains, at **Songs** |
| Mixer | | The Sound page's guide, at **The mixer** |
| Sound page | A sampler | Sounds, at the sampler's settings |
| | A synth | Sounds, at **The synths** |
| | A Looper | The Looper |
| | The sample, `Tune`, `Cents` | Sounds, at choosing or tuning |
| | The filter | The Sound page's guide, at the filter |
| | Output or Play | The Sound page's guide, there |
| Mod page | A slot | The Mod page's guide, at its type |
| | Accumulator, arpeggio | The Mod page's guide, at each |
| FX page | A slot | The FX page's guide, at its effect |
| Macros, Gen | | Gen's guide, at each |
| Project page | | Saving and rendering, at the page |
| Audio page | | The meter, at the audio page |
| Sample page | | The sample editor |
| Shape panel | | Generators in depth, at the fill |

### Searching the guides

`Space /` searches the text of every guide, as `grep` would: each word you type is found exactly,
whatever its case, in any order, so `velocity range` finds every sentence with both words in it.

Each sentence, table row and heading is a row of the list, under its guide, with the heading it's in
beside it.

| Keys | Does |
|---|---|
| `Enter` | Opens the guide there with the words marked |
| `n` `N` | The next and the last place in that guide that has them |
| `/` in a guide | Starts a new search |

`n` and `N` go round at either end.
<!-- ANCHOR_END: rest -->
