"""A blind listening test of Distort's `Hot` against Ableton Live's Pedal in its Overdrive mode,
which it's fitted to (#583, decision 527): the acid line `live-pedal-riff` plays, read from the
song, and a low synth line from Live's Core Library, each through `Hot` at `Amount` `40`, `80`
and `FF` and through Pedal at Drive 25, 50 and 100%, Pedal fully wet with its output at 0 dB and
its Bass, Mid and Treble at 0%, ours with `Tone`, `Bass` and `Mid` at `80`.

    uv run pedal_blind.py                    # needs Live open, or its renders cached
    uv run pedal_blind.py --out somewhere/

It writes `~/Music/vimtracker/listening/distort-hot/`: `blind.html`, `README.md` and
`cases/<case>/`, each with the dry source and the two driven under shuffled letters, all matched
to the dry source's integrated loudness (BS.1770), so louder doesn't win. Six cases, each heard
twice, the second time later, in another order and under other letters: 24 ratings, about 10
minutes. The page is `comp_blind.html`'s, with this test's names: a 1 to 5 rating and a note for
each letter, kept in the browser, Reveal, which names the letters and tables the means by drive
and by source, and Export, which copies the answers as JSON. Renders are kept in
`out/pedal-blind/`.
"""

import argparse
import base64
import hashlib
import json
import random
import subprocess
from pathlib import Path

import numpy as np

import render_reference
import run
import spec as specs
from stretch_compare import LIBRARY, RATE, loudness, read, to_rate, write

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
WORK = HERE / "out" / "pedal-blind"
DEFAULT_OUT = Path.home() / "Music" / "vimtracker" / "listening" / "distort-hot"
RIFF = HERE / "out" / "inputs" / "song-acid.wav"

SOURCES = {
    "riff": ("The song's acid line, as live-pedal-riff plays it", None, 12.0),
    "bass": ("Reptile F 130 bpm, a low synth line", "Samples/Loops/Tonal/Synth/Reptile F 130 bpm.wav", 10.0),
}
# `Amount` against Pedal's Drive at the same place.
DRIVES = {"25%": (0x40, "25 %"), "50%": (0x80, "50 %"), "100%": (0xFF, "100 %")}


def source(key: str) -> np.ndarray:
    path = WORK / "sources" / f"{key}.wav"
    if not path.exists():
        _, stored, seconds = SOURCES[key]
        if stored is None:
            if not RIFF.exists():
                # Rendered from the song, as live-pedal-riff's input is.
                run.make_input(specs.read(HERE / "specs" / "live-pedal-riff.toml"), None, ROOT / "target" / "release" / "vimtracker")
            audio, rate = read(RIFF)
        else:
            audio, rate = read(LIBRARY / stored)
        audio = to_rate(audio, rate)[:, : int(seconds * RATE)].copy()
        fade = int(0.01 * RATE)
        audio[:, -fade:] *= np.linspace(1.0, 0.0, fade, dtype=np.float32)
        write(path, audio)
    return read(path)[0]


def render_pair(key: str, drive: str) -> tuple[np.ndarray, np.ndarray]:
    """Ours and Pedal's, through the harness's own two paths from one spec."""
    folder = WORK / "specs"
    folder.mkdir(parents=True, exist_ok=True)
    wav = folder / f"{key}.wav"
    if not wav.exists():
        write(wav, source(key))
    amount, pedal_drive = DRIVES[drive]
    name = f"{key}-{amount:02x}"
    spec_path = folder / f"{name}.toml"
    spec_path.write_text("\n".join([
        "rate = 48000", "", "[input]", 'signal = "file"', f'path = "{wav.name}"', "",
        "[ours]", 'effects = ["distort"]', "", "[ours.settings]",
        '1.distort.type = "Hot"', f"1.distort.amount = {amount}", "1.distort.mix = 255", "",
        "[reference]", 'live = "Pedal"', "", "[reference.parameters]",
        'Type = "Overdrive"', f'Drive = "{pedal_drive}"', 'Output = "0 dB"', 'Bass = "0 %"', 'Mid = "0 %"',
        'Treble = "0 %"', '"Dry/Wet" = "100 %"', "",
    ]))
    ours_wav = WORK / "renders" / f"{name}-ours.wav"
    ours_wav.parent.mkdir(parents=True, exist_ok=True)
    binary = ROOT / "target" / "release" / "vimtracker"
    result = subprocess.run([str(binary), "probe", str(spec_path), str(ours_wav)], capture_output=True, text=True)
    if result.returncode != 0:
        raise SystemExit(result.stderr.strip() or "probe failed")
    theirs = render_reference.render(specs.read(spec_path), None)
    write(WORK / "renders" / f"{name}-pedal.wav", theirs)
    return read(ours_wav)[0], theirs


def build(out: Path) -> None:
    cases, renders = [], {}
    for key in SOURCES:
        for drive in DRIVES:
            print(f"rendering {key} at {drive}")
            renders[(key, drive)] = render_pair(key, drive)
            for take in (1, 2):
                cases.append({"base": f"{key}-{drive}", "source": key, "kind": drive, "take": take})
    rng = random.Random("distort-hot listening")
    firsts = [c for c in cases if c["take"] == 1]
    seconds = [c for c in cases if c["take"] == 2]
    rng.shuffle(firsts)
    rng.shuffle(seconds)
    ordered = firsts + seconds
    key = {}
    for number, case in enumerate(ordered, 1):
        case["id"] = case["folder"] = f"{number:02d}-{case['base'].replace('%', '')}-{case['take']}"
        dry = source(case["source"])
        ours, theirs = renders[(case["source"], case["kind"])]
        frames = min(dry.shape[1], ours.shape[1], theirs.shape[1])
        sides = {"ours": ours[:, :frames], "reference": theirs[:, :frames]}
        target = loudness(dry[:, :frames])
        letters = ["ours", "reference"]
        random.Random(case["id"]).shuffle(letters)
        folder = out / "cases" / case["folder"]
        case["letters"], case["levels"], key[case["id"]] = [], {}, {}
        for index, who in enumerate(letters):
            letter = "AB"[index]
            write(folder / f"{letter}.wav", sides[who] * 10 ** ((target - loudness(sides[who])) / 20), bits=24)
            case["letters"].append(letter)
            amount, pedal_drive = DRIVES[case["kind"]]
            key[case["id"]][letter] = f"vimtracker Hot {amount:02X}" if who == "ours" else f"Pedal Overdrive {pedal_drive.replace(' ', '')}"
            case["levels"][who] = round(loudness(sides[who]) - loudness(dry[:, :frames]), 2)
        write(folder / "original.wav", dry[:, :frames], bits=24)
        case["title"] = f"{SOURCES[case['source']][0].split(',')[0]}, drive {case['kind']}"
    write_html(out, ordered, key)
    write_readme(out, ordered)


def write_html(out: Path, cases: list[dict], key: dict) -> None:
    data = [{k: c[k] for k in ("id", "folder", "title", "source", "kind", "base", "take", "letters")} for c in cases]
    hidden = base64.b64encode(json.dumps(key).encode()).decode()
    set_id = hashlib.sha256(json.dumps([data, key], sort_keys=True).encode()).hexdigest()[:12]
    page = (HERE / "comp_blind.html").read_text()
    for old, new in [
        ("<title>Compressor types blind</title>", "<title>Hot against Pedal</title>"),
        ("comp_blind.py from comp_blind.html", "pedal_blind.py from comp_blind.html"),
        ("<h1>Compressor types, blind</h1>", "<h1>Distort's Hot against Live's Pedal, blind</h1>"),
        ("then two compressors at the same settings", "then two overdrives at the same drive"),
        ("Rate each 1-5 as a compressed sound.", "Rate each 1-5 as a driven sound."),
        ("<b>2</b> off: pumping, dull or harsh", "<b>2</b> off: fizzy, dull, boomy or thin"),
        ('"vt-comp-types:"', '"vt-distort-hot:"'),
        ('{ drums: "Drums", bass: "Synth line", vocal: "Vocal" }', '{ riff: "Acid riff", bass: "Synth bass" }'),
        ('["VCA", "FET", "Diode", "Tube"]', '["25%", "50%", "100%"]'),
        ('"Arturia reference"', '"Live Pedal"'),
        ("Mean rating, ours and the references", "Mean rating, ours and Pedal"),
    ]:
        assert old in page, old
        page = page.replace(old, new)
    page = page.replace("__CASES__", json.dumps(data)).replace("__KEY__", hidden).replace("__SET__", set_id)
    (out / "blind.html").write_text(page)


def write_readme(out: Path, cases: list[dict]) -> None:
    firsts = sorted((c for c in cases if c["take"] == 1), key=lambda c: c["base"])
    lines = [
        "# Distort's Hot against Live's Pedal, blind (#583)",
        "",
        "Made by `cd tools/compare && uv run pedal_blind.py`. Open `blind.html` in a browser: each case is",
        "the dry source, then two driven versions under letters, one `Hot` and one Live's Pedal in its",
        "Overdrive mode, at the same drive and matched to the dry source's integrated loudness (BS.1770),",
        "so neither wins by being louder. Rate each 1 to 5, add notes, then Reveal and Export. Six cases,",
        "each heard twice, the second time later and under other letters: about 10 minutes.",
        "",
        "`Hot` at `Amount` `40`, `80` and `FF`, `Tone`, `Bass` and `Mid` at `80`, against Pedal at Drive",
        "25, 50 and 100%, Output 0 dB, Bass, Mid and Treble 0%, fully wet. What each side took, in LU",
        "against the dry source, before matching:",
        "",
        "| Case | Ours | Pedal |",
        "|---|---|---|",
    ]
    for c in firsts:
        lines.append(f"| {c['title']} | {c['levels']['ours']:+.2f} | {c['levels']['reference']:+.2f} |")
    lines += ["", "Sources: " + "; ".join(f"`{k}` {v[0]}, its first {v[2]:.0f} s" for k, v in SOURCES.items()) + "."]
    (out / "README.md").write_text("\n".join(lines) + "\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--out", type=Path, default=DEFAULT_OUT)
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    build(args.out)
    print("wrote", args.out / "blind.html")
