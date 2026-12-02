"""A short blind regression round for decision 526 (#1207): `Beats` with a marker on every sound
`g W` puts, before and after it stopped cutting a sound in two at an onset found inside it.

    uv run beats_markers_compare.py               # renders ours after, writes the set
    uv run beats_markers_compare.py --show

Four cases (Jazz Break, Wingman and Reptile at 0.8x, Wingman at 0.6x), four takes each: ours with a
marker on every sound (`g W`, `Sens` 50) before decision 526 and after it, ours cut and marked at
main hits only (`Sens` 20), both after decision 525, and Live's Beats, Preserve Transients, Loop
Off. The takes before and at main hits are read from the `beats-fixed` round's renders
(`beats_fixed_compare.py`), Live's from `beats-live`'s, the ones after rendered here by the same
example, so only decision 526 differs. Each is lined up, cut and loudness-matched per case as in
those rounds, under shuffled letters, with the same page.
"""

from __future__ import annotations

import argparse
import random
import shutil
import subprocess
import sys
from pathlib import Path

import numpy as np

from beats_fill_compare import SOURCES, source_file
from beats_live_compare import MAIN_SENS, Case, write_html
from stretch_compare import ROOT, loudness, read, shifted, write

LISTENING = Path.home() / "Music" / "vimtracker" / "listening"
LIVE = LISTENING / "beats-live"
FIXED = LISTENING / "beats-fixed"
DEFAULT_OUT = LISTENING / "beats-markers"
CASES = [("jazz", 0.8), ("wingman", 0.8), ("wingman", 0.6), ("bass", 0.8)]
TAKES = {
    "before-every": "Ours before decision 526: a marker on every sound (g W, Sens 50)",
    "after-every": "Ours after decision 526: a marker on every sound (g W, Sens 50)",
    "main": f"Ours after decision 525: cut and marked at main hits (Sens {MAIN_SENS})",
    "live-off": "Live Beats, Preserve Transients, Loop Off, Envelope 100",
}


def render_after(out: Path) -> Path:
    renders = out / "renders" / "after"
    args = [f"{key}={source_file(LIVE, key)}@{SOURCES[key][3]}" for key in SOURCES]
    subprocess.run(
        ["cargo", "run", "--release", "-q", "-p", "vt-engine", "--example", "beats_live_listening", "--",
         str(renders), str(MAIN_SENS), *args],
        cwd=ROOT, check=True,
    )
    return renders


def take_file(after: Path, key: str, speed: float, take: str) -> Path:
    prefix = f"{speed:.2f}x-"
    match take:
        case "before-every":
            return FIXED / "renders" / "after" / key / f"{prefix}gap.wav"
        case "after-every":
            return after / key / f"{prefix}gap.wav"
        case "main":
            return FIXED / "renders" / "after" / key / f"{prefix}gap-main.wav"
        case _:
            return LIVE / "renders" / "live" / key / f"{prefix}live-off.wav"


def build(out: Path, show: bool) -> None:
    after = render_after(out)
    if (out / "cases").exists():
        shutil.rmtree(out / "cases")
    cases = []
    for number, (key, speed) in enumerate(CASES, 1):
        case = Case(f"{key}-{int(speed * 100)}", key, speed, folder=f"{number:02d}-{key}-{int(speed * 100)}")
        dry = read(source_file(LIVE, key))[0]
        frames = round(dry.shape[1] / speed)
        # Live's renders were lined up when that round wrote them; ours start on the note.
        rendered = {take: shifted(read(take_file(after, key, speed, take))[0], 0, frames) for take in TAKES}
        level = {take: loudness(audio) for take, audio in rendered.items()}
        level["original"] = loudness(dry)
        target = -16.0
        for take, audio in {**rendered, "original": dry}.items():
            peak_after = 20 * np.log10(np.abs(audio).max() + 1e-12) + target - level[take]
            if peak_after > -1.0:
                target -= peak_after + 1.0
        keys = list(TAKES)
        random.Random(f"beats-markers {case.id}").shuffle(keys)
        folder = out / "cases" / case.folder
        for index, take in enumerate(keys):
            letter = "ABCDEFGH"[index]
            case.letters[letter] = take
            write(folder / f"{letter}.wav", rendered[take] * 10 ** ((target - level[take]) / 20), bits=24)
        write(folder / "original.wav", dry * 10 ** ((target - level["original"]) / 20), bits=24)
        print(f"{case.folder}: {', '.join(f'{letter}={k}' for letter, k in case.letters.items())}" if show else case.folder)
        cases.append(case)
    write_html(out, cases, TAKES, "Beats markers, blind", "Beats markers")
    lines = [
        "# Beats markers, blind (#1207, decision 526)",
        "",
        "Open `blind.html` in a browser from this folder. Four loops played slower than their tempo,",
        "four takes each under shuffled letters: our `Beats` with a marker on every sound before and",
        "after decision 526, ours cut at main hits only, and Live's Beats at Loop Off. Rate each 1-5;",
        "Reveal names them and averages each take; Export JSON copies the ratings. About 8 minutes.",
        "",
        "The takes (hidden until Reveal):",
        "",
        *[f"- {name}" for name in TAKES.values()],
        "",
        "The cases:",
        "",
        *[f"- {c.folder}: {c.title}" for c in cases],
        "",
        "Made by `tools/compare/beats_markers_compare.py`; the takes before and at main hits come from",
        "`../beats-fixed/renders/after/`, Live's from `../beats-live/renders/live/`, the ones after",
        "from `renders/after/`.",
    ]
    (out / "README.md").write_text("\n".join(lines) + "\n")
    print(f"wrote {len(cases)} cases to {out}")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--out", type=Path, default=DEFAULT_OUT)
    parser.add_argument("--show", action="store_true", help="print each case's letters")
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    build(args.out, args.show)


if __name__ == "__main__":
    sys.exit(main())
