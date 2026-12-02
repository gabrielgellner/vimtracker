"""A blind listening set for `Beats`' fills (#1200): what plays where a marked sound ends before
the next is due, as a tempo slower than the loop's leaves it.

    uv run beats_fill_compare.py                 # renders, writes the set
    uv run beats_fill_compare.py --out ~/somewhere

Two drum loops and a synth bass line from Live's Core Library, each cut to two bars, played under
`Play`'s `Tempo` at 0.8x and 0.6x their own tempo, with a warp marker on every sound `Sens` finds
(as `g W` puts them), rendered by `cargo run --release -p vt-engine --example beats_fill_listening`:
`Beats` with the gap it leaves now, with `Bounce` (the sound's last 50 ms back and forth, dying
away over the gap, after Live's Loop Back-and-Forth with a Transient Envelope) and with `Tail` (its
second half stretched by the live stretcher so it ends as the next starts, after ReCycle's
Stretch), and the `Stretch` warp as an anchor, the whole loop stretched. Live's own Loop Forward was
rated 1.5 of 5 on drums at 0.8x in round 3 (decision 516), so it isn't here again.

Every candidate is loudness-matched to the same integrated LUFS per case, the original too, and
written under shuffled letters as `cases/<case>/A.wav` and so on, with `blind.html` (the stretch
rounds' page) and `README.md`. Renders are kept in `<out>/renders/`.
"""

from __future__ import annotations

import argparse
import base64
import hashlib
import json
import random
import shutil
import subprocess
import sys
from dataclasses import dataclass, field
from pathlib import Path

import numpy as np

from stretch_compare import HERE, LIBRARY, RATE, ROOT, loudness, read, to_rate, write

DEFAULT_OUT = Path.home() / "Music" / "vimtracker" / "listening" / "beats-fill"

# The loops: key, the page's source group, name, `live:` path, tempo, bars kept.
SOURCES = {
    "jazz": ("drums", "Jazz Break 125 bpm", "live:Samples/Loops/Drums/Full/Jazz Break 125 bpm.aif", 125.0, 2),
    "wingman": ("drums", "80s Drum Machine Wingman 120 bpm",
                "live:Samples/Loops/Drums/Full/80s Drum Machine Wingman 120 bpm.wav", 120.0, 2),
    "bass": ("bass", "Reptile F 130 bpm (synth bass line)",
             "live:Samples/Loops/Tonal/Synth/Reptile F 130 bpm.wav", 130.0, 2),
}
SPEEDS = [0.8, 0.6]
CANDIDATES = {
    "gap": "Gap (as now: a declick, then silence until the next sound)",
    "bounce": "Bounce (the last 50 ms back and forth, dying away)",
    "tail": "Tail (the second half stretched to the next sound)",
    "stretch": "Stretch warp (anchor: the whole loop stretched)",
}


@dataclass
class Case:
    id: str
    source: str
    speed: float
    folder: str = ""
    letters: dict = field(default_factory=dict)

    @property
    def title(self) -> str:
        return f"{SOURCES[self.source][1]} at {self.speed:.1f}x its tempo"


def source_file(work: Path, key: str) -> Path:
    """The loop at 48 kHz, cut to its bars, as 32-bit float, made once."""
    path = work / "sources" / f"{key}.wav"
    if not path.exists():
        _, _, stored, bpm, bars = SOURCES[key]
        audio, rate = read(LIBRARY / stored.removeprefix("live:"))
        audio = to_rate(audio, rate)
        frames = round(bars * 4 * 60.0 / bpm * RATE)
        audio = audio[:, :frames].copy()
        write(path, audio)
    return path


def render(work: Path) -> Path:
    renders = work / "renders"
    args = [f"{key}={source_file(work, key)}@{SOURCES[key][3]}" for key in SOURCES]
    subprocess.run(
        ["cargo", "run", "--release", "-q", "-p", "vt-engine", "--example", "beats_fill_listening", "--",
         str(renders), *args],
        cwd=ROOT, check=True,
    )
    return renders


def build(out: Path) -> None:
    work = out
    renders = render(work)
    if (out / "cases").exists():
        shutil.rmtree(out / "cases")
    cases = [Case(f"{key}-{int(speed * 100)}", key, speed) for speed in SPEEDS for key in SOURCES]
    for number, case in enumerate(cases, 1):
        case.folder = f"{number:02d}-{case.id}"
        dry = read(source_file(work, case.source))[0]
        rendered = {key: read(renders / case.source / f"{case.speed:.2f}x-{key}.wav")[0] for key in CANDIDATES}
        level = {key: loudness(audio) for key, audio in rendered.items()}
        level["original"] = loudness(dry)
        target = -16.0
        for key, audio in {**rendered, "original": dry}.items():
            peak_after = 20 * np.log10(np.abs(audio).max() + 1e-12) + target - level[key]
            if peak_after > -1.0:
                target -= peak_after + 1.0
        keys = list(CANDIDATES)
        random.Random(f"beats-fill {case.id}").shuffle(keys)
        folder = out / "cases" / case.folder
        for index, key in enumerate(keys):
            letter = "ABCDEFGH"[index]
            case.letters[letter] = key
            write(folder / f"{letter}.wav", rendered[key] * 10 ** ((target - level[key]) / 20), bits=24)
        write(folder / "original.wav", dry * 10 ** ((target - level["original"]) / 20), bits=24)
        print(f"{case.folder}: {', '.join(f'{l}={k}' for l, k in case.letters.items())}" if "--show" in sys.argv
              else case.folder)
    write_html(out, cases)
    write_readme(out, cases)
    print(f"wrote {len(cases)} cases to {out}")


def write_html(out: Path, cases: list[Case]) -> None:
    data = [
        {"id": c.id, "folder": c.folder, "title": c.title, "source": SOURCES[c.source][0],
         "group": "moderate" if c.speed >= 0.8 else "extreme", "kind": "speed", "letters": sorted(c.letters)}
        for c in cases
    ]
    key = {c.id: {letter: CANDIDATES[k] for letter, k in c.letters.items()} for c in cases}
    hidden = base64.b64encode(json.dumps(key).encode()).decode()
    set_id = hashlib.sha256(json.dumps([data, key], sort_keys=True).encode()).hexdigest()[:12]
    page = (HERE / "stretch_blind.html").read_text()
    page = page.replace("__CASES__", json.dumps(data)).replace("__KEY__", hidden).replace("__SET__", set_id)
    page = page.replace("__HEADING__", "Beats fill, blind")
    page = page.replace("<title>Stretch blind test</title>", "<title>Beats fill blind test</title>")
    (out / "blind.html").write_text(page)


def write_readme(out: Path, cases: list[Case]) -> None:
    lines = [
        "# Beats fill, blind (#1200)",
        "",
        "Open `blind.html` in a browser (from this folder, so it finds `cases/`). Each case is a loop",
        "played under `Tempo` slower than its own tempo by `Beats` with a marker on every sound, so each",
        "sound ends before the next is due. The letters are four ways of playing it: three fills of that",
        "gap and the `Stretch` warp as an anchor. Rate each 1-5; Reveal shows which is which, and",
        "Export JSON copies the ratings. About 15 minutes.",
        "",
        "The candidates (hidden on the page until Reveal):",
        "",
        *[f"- {name}" for name in CANDIDATES.values()],
        "",
        "The cases:",
        "",
        *[f"- {c.folder}: {c.title}" for c in cases],
        "",
        "Made by `tools/compare/beats_fill_compare.py`; the renders are in `renders/`.",
    ]
    (out / "README.md").write_text("\n".join(lines) + "\n")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--out", type=Path, default=DEFAULT_OUT)
    parser.add_argument("--show", action="store_true", help="print each case's letters")
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    build(args.out)


if __name__ == "__main__":
    main()
