"""A blind listening round on the reverbs' `Mod` (#1077, decision 528): snares, for flams, and pads
and held notes at a high `Mod`, for vibrato, each through our reverb as it was before #1077, as it
is now, ValhallaRoom and ValhallaVintageVerb, at the same tail.

    uv run reverb_mod_blind.py --before path/to/old/vimtracker     # about 2 minutes
    uv run reverb_mod_blind.py --before old --after new --out somewhere/

`--before` is a release build of vimtracker from before the change (`git worktree add` at the
commit before it, then `cargo build --release`); `--after` defaults to this tree's
`target/release/vimtracker`. It writes `~/Music/vimtracker/listening/reverb-mod/`: `blind.html`,
`README.md` and `cases/<case>/`, each with the dry source and the four takes under shuffled
letters. Every take is rendered all wet, its wet part set to the same loudness under the dry
source's and added to it, and the whole matched to the dry source's integrated loudness
(BS.1770), so neither a louder tail nor a louder take wins. Nine cases, three of them heard a
second time later under other letters as a check: 48 ratings, about 15 minutes. The page is
`stretch_blind.html`'s, written from `reverb_mod_blind.html`: a 1 to 5 rating and a note for each
letter, kept in the browser, with Reveal, which names the letters and tables the means per take,
by kind and by case, and Export, which copies the answers as JSON. Renders are kept in
`out/reverb-mod-blind/`.
"""

import argparse
import base64
import hashlib
import json
import random
import subprocess
from pathlib import Path

import numpy as np
import pedalboard

from stretch_compare import LIBRARY, RATE, loudness, read, to_rate, write

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
WORK = HERE / "out" / "reverb-mod-blind"
DEFAULT_OUT = Path.home() / "Music" / "vimtracker" / "listening" / "reverb-mod"
PLUGINS = "/Library/Audio/Plug-Ins/VST3"
SAMPLES = LIBRARY / "Samples"
# How far the wet part sits under the dry source, in LU, before the two are added.
WET_UNDER_DRY = 6.0
# How long each take rings on after its source ends, in seconds.
TAIL = 2.5

# The sources: key, label, file under Live's Core Library samples, and how to play it: `hits`
# plays a one-shot every second (a backbeat at 120 bpm) eight times; `held` plays the file's
# first seconds.
SOURCES = {
    "snare-909": ("909 snare, a backbeat", "One Shots/Drums/Snare/Snare 909 Hard 1.wav", "hits"),
    "snare-mpc": ("70s MPC snare, a backbeat", "One Shots/Drums/Snare/Snare 70s MPC 1.wav", "hits"),
    "snare-808": ("808 snare, a backbeat", "One Shots/Drums/Snare/Snare 808.wav", "hits"),
    "pad": ("Wavetable Pads, held chords", "Loops/Tonal/Synth/Wavetable Pads.wav", "held"),
    "epiano": ("E-Piano CMaj7, a held chord", "One Shots/Instrument/Piano & Keys/E-Piano CMaj7.wav", "held"),
    "vocal": ("Vocal Pad Avalon C4, a held note", "One Shots/Vocal/Vocal Pad Avalon C4.wav", "held"),
}
HELD_SECONDS = 7.0

# The references' settings beside each `Mod` of ours: their defaults beside our defaults, and
# deeper beside a high `Mod`. Every tail is 2 s, our `Decay` `60`, with no pre-delay.
ROOM = {"mix": 100.0, "decay": "2.00 s ", "predelay": 0.0}
VINTAGE = {"mix": 100.0, "reverbmode": "Hall1984", "decay": "2.01 s", "predelay": 0.0}
VINTAGE_PLATE = {"mix": 100.0, "reverbmode": "Plate", "decay": "2.01 s", "predelay": 0.0}
HIGH_ROOM = {**ROOM, "latemoddepth": 0.75}
HIGH_VINTAGE = {**VINTAGE, "moddepth": 70.0}
HIGH_VINTAGE_PLATE = {**VINTAGE_PLATE, "moddepth": 70.0}

# The cases: key, source, our effect, its `Mod`, the references' settings, and what's listened for.
CASES = [
    ("hall-snare-909", "snare-909", "hall", 0x40, ROOM, VINTAGE, "flams"),
    ("hall-snare-mpc", "snare-mpc", "hall", 0x40, ROOM, VINTAGE, "flams"),
    ("hall-snare-808-80", "snare-808", "hall", 0x80, ROOM, VINTAGE, "flams"),
    ("reverb-snare-909", "snare-909", "reverb", 0x20, ROOM, VINTAGE, "flams"),
    ("hall-pad-c0", "pad", "hall", 0xC0, HIGH_ROOM, HIGH_VINTAGE, "vibrato"),
    ("hall-epiano-c0", "epiano", "hall", 0xC0, HIGH_ROOM, HIGH_VINTAGE, "vibrato"),
    ("hall-vocal-c0", "vocal", "hall", 0xC0, HIGH_ROOM, HIGH_VINTAGE, "vibrato"),
    ("plate-epiano-c0", "epiano", "plate", 0xC0, HIGH_ROOM, HIGH_VINTAGE_PLATE, "vibrato"),
    ("reverb-pad-c0", "pad", "reverb", 0xC0, HIGH_ROOM, HIGH_VINTAGE, "vibrato"),
]
# Those heard a second time, later and under other letters, as a check on the first.
AGAIN = ["hall-snare-909", "hall-pad-c0", "reverb-snare-909"]
TAKES = ["before", "after", "room", "vintage"]
NAMES = {"before": "ours before #1077", "after": "ours after #1077", "room": "ValhallaRoom",
         "vintage": "ValhallaVintageVerb"}


def source(key: str) -> np.ndarray:
    path = WORK / "sources" / f"{key}.wav"
    if not path.exists():
        _, stored, kind = SOURCES[key]
        audio, rate = read(SAMPLES / stored)
        audio = to_rate(audio, rate)
        if kind == "hits":
            hit = audio / np.abs(audio).max() * 10 ** (-6 / 20)
            out = np.zeros((2, int((8 + TAIL) * RATE)), dtype=np.float32)
            for k in range(8):
                at = int((0.25 + k) * RATE)
                piece = hit[:, : out.shape[1] - at]
                out[:, at : at + piece.shape[1]] += piece
        else:
            held = audio[:, : int(HELD_SECONDS * RATE)].copy()
            fade = int(0.05 * RATE)
            held[:, -fade:] *= np.linspace(1.0, 0.0, fade, dtype=np.float32)
            held *= 10 ** (-6 / 20) / np.abs(held).max()
            out = np.zeros((2, held.shape[1] + int(TAIL * RATE)), dtype=np.float32)
            out[:, : held.shape[1]] = held
        write(path, out)
    return read(path)[0]


def ours(binary: Path, key: str, effect: str, mod: int, take: str) -> np.ndarray:
    """All wet through our effect, by `vimtracker probe`."""
    folder = WORK / "specs"
    folder.mkdir(parents=True, exist_ok=True)
    wav = WORK / "sources" / f"{key}.wav"
    source(key)
    settings = [f"1.{effect}.mix = 0xFF", f"1.{effect}.mod = {mod:#04x}", f"1.{effect}.pre = 0x00"]
    lines = ["rate = 48000", "", "[input]", 'signal = "file"', f'path = "{wav}"', "", "[ours]",
             f'effects = ["{effect}"]', "", "[ours.settings]", *settings]
    name = f"{key}-{effect}-{mod:02x}-{take}"
    spec = folder / f"{name}.toml"
    spec.write_text("\n".join(lines) + "\n")
    out = WORK / "renders" / f"{name}.wav"
    out.parent.mkdir(parents=True, exist_ok=True)
    result = subprocess.run([str(binary), "probe", str(spec), str(out)], capture_output=True, text=True)
    if result.returncode != 0:
        raise SystemExit(result.stderr.strip() or "probe failed")
    return read(out)[0]


def reference(plugin: str, parameters: dict, key: str) -> np.ndarray:
    """All wet through a Valhalla, by pedalboard, after a second of silence to settle."""
    loaded = pedalboard.load_plugin(f"{PLUGINS}/{plugin}.vst3")
    for name, value in parameters.items():
        setattr(loaded, name, value)
    dry = source(key)
    pre = 512 * 94
    padded = np.zeros((2, pre + dry.shape[1]), dtype=np.float32)
    padded[:, pre:] = dry
    out = np.asarray(loaded(padded, RATE, buffer_size=512, reset=True), dtype=np.float32)
    return out[:, pre:]


def mixed(dry: np.ndarray, wet: np.ndarray) -> np.ndarray:
    """The wet part at `WET_UNDER_DRY` under the dry, added to it."""
    frames = min(dry.shape[1], wet.shape[1])
    wet = wet[:, :frames] * 10 ** ((loudness(dry) - WET_UNDER_DRY - loudness(wet[:, :frames])) / 20)
    return dry[:, :frames] + wet


def build(out: Path, before: Path, after: Path) -> None:
    renders = {}
    for key, src, effect, mod, room, vintage, _ in CASES:
        print(f"rendering {key}")
        dry = source(src)
        renders[key] = {
            "before": mixed(dry, ours(before, src, effect, mod, "before")),
            "after": mixed(dry, ours(after, src, effect, mod, "after")),
            "room": mixed(dry, reference("ValhallaRoom", room, src)),
            "vintage": mixed(dry, reference("ValhallaVintageVerb", vintage, src)),
        }
    rng = random.Random("reverb-mod listening")
    firsts = [{"base": c[0], "take": 1} for c in CASES]
    seconds = [{"base": b, "take": 2} for b in AGAIN]
    rng.shuffle(firsts)
    rng.shuffle(seconds)
    ordered = firsts + seconds
    by_key = {c[0]: c for c in CASES}
    key = {}
    for number, case in enumerate(ordered, 1):
        base, src, effect, mod, _, _, listen = by_key[case["base"]]
        case["id"] = f"{number:02d}-{base}-{case['take']}"
        case["folder"] = case["id"]
        case["source"] = src
        case["listen"] = listen
        case["effect"] = effect
        dry = source(src)
        target = loudness(dry)
        letters = list(TAKES)
        random.Random(case["id"]).shuffle(letters)
        folder = out / "cases" / case["folder"]
        case["letters"] = []
        key[case["id"]] = {}
        for index, who in enumerate(letters):
            letter = "ABCD"[index]
            audio = renders[base][who]
            audio = audio * 10 ** ((target - loudness(audio)) / 20)
            peak = np.abs(audio).max()
            if peak > 0.98:
                audio *= 0.98 / peak
            write(folder / f"{letter}.wav", audio, bits=24)
            case["letters"].append(letter)
            key[case["id"]][letter] = who
        write(folder / "original.wav", dry, bits=24)
        what = {"hall": "Hall", "plate": "Plate", "reverb": "Reverb"}[effect]
        case["title"] = f"{SOURCES[src][0]}, {what} at Mod {mod:02X}, listen for {listen}"
    write_html(out, ordered, key)
    write_readme(out)


def write_html(out: Path, cases: list[dict], key: dict) -> None:
    data = [{k: c[k] for k in ("id", "folder", "title", "source", "listen", "effect", "base", "take", "letters")}
            for c in cases]
    hidden = base64.b64encode(json.dumps({"key": key, "names": NAMES}).encode()).decode()
    set_id = hashlib.sha256(json.dumps([data, key], sort_keys=True).encode()).hexdigest()[:12]
    page = (HERE / "reverb_mod_blind.html").read_text()
    page = page.replace("__CASES__", json.dumps(data)).replace("__KEY__", hidden).replace("__SET__", set_id)
    (out / "blind.html").write_text(page)


def write_readme(out: Path) -> None:
    lines = [
        "# Reverb Mod, blind (#1077)",
        "",
        "Made by `cd tools/compare && uv run reverb_mod_blind.py --before <old vimtracker>`. Open",
        "`blind.html` in a browser: each case is the dry source, then four takes under letters: our",
        "reverb before #1077 and after it, ValhallaRoom and ValhallaVintageVerb. Each take's wet part",
        f"is set {WET_UNDER_DRY:.0f} LU under the dry source and added to it, and every take is matched to the",
        "dry source's integrated loudness (BS.1770). Rate each 1 to 5, add notes, then Reveal and",
        "Export. Nine cases, three heard again later under other letters: about 15 minutes.",
        "",
        "Listen on the snares for flams: a second attack, a stutter or a roll in the tail, or one hit",
        "sounding unlike the next. On the pads and held notes, at a high `Mod`, listen for vibrato:",
        "the pitch wavering audibly rather than the tail shimmering.",
        "",
        "Settings: every tail 2 s (our `Decay` `60`), no pre-delay, our other settings at their",
        "defaults. The snares go through our `Hall` at its default `Mod` `40` (and `80` on the 808)",
        "and our `Reverb` at its default `20`, against ValhallaRoom at its defaults (Large Room, late",
        "modulation 0.5 Hz at 0.5) and VintageVerb's `Hall1984` at its defaults. The held sounds go",
        "through `Hall`, `Plate` and `Reverb` at `Mod` `C0`, against ValhallaRoom's late depth at",
        "0.75 and VintageVerb's ModDepth at 70% (`Plate` mode for the plate).",
        "",
        "| Case | Source | Ours | Listen for |",
        "|---|---|---|---|",
    ]
    for key, src, effect, mod, _, _, listen in CASES:
        lines.append(f"| {key} | {SOURCES[src][0]} | {effect} at `{mod:02X}` | {listen} |")
    lines += ["", "Sources, from Live 12's Core Library: " + "; ".join(f"`{v[1]}`" for v in SOURCES.values()) + "."]
    (out / "README.md").write_text("\n".join(lines) + "\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--before", type=Path, required=True)
    parser.add_argument("--after", type=Path, default=ROOT / "target" / "release" / "vimtracker")
    parser.add_argument("--out", type=Path, default=DEFAULT_OUT)
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    build(args.out, args.before, args.after)
    print("wrote", args.out / "blind.html")
