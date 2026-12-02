"""A blind listening set of `Beats` against Ableton Live's own Beats on the same loops (#1207): is
our slicing worse than Live's, or does Beats just sound like this at these speeds?

    uv run beats_live_compare.py                 # renders (Live open, with bridge 4), writes the set
    uv run beats_live_compare.py --out ~/somewhere --show

The loops of the Beats fill round (`beats_fill_compare.py`), two drum loops and a synth bass line
from Live's Core Library, two bars each, at 0.8x and 0.6x their tempo. Six takes a case:

- Live's Beats, Preserve Transients, Transient Loop Mode Off, and Back-and-Forth, its Transient
  Envelope at Live's 100, played by Simpler (`live_bridge.render_simpler`), as a clip's Beats
  settings aren't open to a script, warped as the loop's own tempo with no marker inside;
- Live's Complex Pro, as a clip (`live_bridge.render_warped`) given the loop's tempo, an anchor;
- ours, rendered by `vt-engine`'s `beats_live_listening` example: `Beats` with `Gap` and a marker
  on every sound `Sens` finds (as `g W` puts them); `Beats` with `Gap` cut only at the main hits,
  the entry's `Sens` at `MAIN_SENS`, so a sound counts, as a cut and as a marker, only if its
  onset is a quarter as strong as the loop's strongest or more (`sens_threshold`, against 3% at
  `g W`'s default 50); and the `Spectral` warp with `g W`'s markers, an anchor.

Every take is lined up with the original at its start, cut to the slowed loop's length with a 10
ms fade, and loudness-matched per case, then written under shuffled letters as
`cases/<case>/A.wav` and so on, with `blind.html` (the stretch rounds' page) and `README.md`.
Renders are kept in `<out>/renders/`; `beats_live_measure.py` reads them for where each slice
starts and how it ends.

Simpler's Beats is a clip's: a clip at Live's defaults and Simpler at Back-and-Forth, the loop on
the same beat of each file, match nearly window for window (`tools/compare/README.md`).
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

from beats_fill_compare import SOURCES, SPEEDS, source_file
from stretch_compare import HERE, RATE, ROOT, loudness, read, shifted, to_rate, write

DEFAULT_OUT = Path.home() / "Music" / "vimtracker" / "listening" / "beats-live"
# Our main hits: the `Sens` that keeps onsets a quarter as strong as the strongest, 10^(-3 * 0.2).
MAIN_SENS = 20
TAKES = {
    "live-off": "Live Beats, Preserve Transients, Loop Off, Envelope 100",
    "live-bnf": "Live Beats, Preserve Transients, Loop Back-and-Forth, Envelope 100",
    "live-cpro": "Live Complex Pro (anchor)",
    "gap": "Ours: Beats, Gap, a marker on every sound (g W, Sens 50)",
    "gap-main": f"Ours: Beats, Gap, cut and marked at main hits only (Sens {MAIN_SENS})",
    "spectral": "Ours: Spectral warp, g W's markers (anchor)",
}
LIVE_BEATS = {"live-off": "Off", "live-bnf": "Back-and-Forth"}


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


def render_ours(work: Path) -> Path:
    renders = work / "renders" / "ours"
    args = [f"{key}={source_file(work, key)}@{SOURCES[key][3]}" for key in SOURCES]
    subprocess.run(
        ["cargo", "run", "--release", "-q", "-p", "vt-engine", "--example", "beats_live_listening", "--",
         str(renders), str(MAIN_SENS), *args],
        cwd=ROOT, check=True,
    )
    return renders


def render_live(work: Path, case: Case, take: str) -> np.ndarray:
    """A take of Live's, the whole recording, lined up later."""
    import live_bridge

    given, _ = read(source_file(work, case.source))
    bpm = SOURCES[case.source][3]
    if take == "live-cpro":
        clip = {"warp_mode": "Complex Pro", "speed": case.speed, "transpose": 0, "bpm": bpm}
        received, rate, _ = live_bridge.render_warped(given, RATE, clip)
    else:
        clip = {"warp_mode": "Beats", "speed": case.speed,
                "beats_options": {"preserve": "Transients", "loop": LIVE_BEATS[take]}}
        received, rate, _ = live_bridge.render_simpler(given, RATE, bpm, clip)
    return to_rate(received, rate)


def lined_up(received: np.ndarray, dry: np.ndarray, speed: float) -> np.ndarray:
    """A Live take from the frame its loop starts, as long as the slowed loop: by where its first
    sound comes out of the silence before it, then to the frame by the first 20 ms of the
    original's first hit, which Beats and a stretch both play nearly as recorded. (An envelope
    match can lock onto the second bar of a loop whose bars repeat.)"""
    frames = round(dry.shape[1] / speed)
    mono, head = received.mean(axis=0), dry.mean(axis=0)
    first = int(np.argmax(np.abs(head) > 0.1 * np.abs(head).max()))
    coarse = int(np.argmax(np.abs(mono) > 0.1 * np.abs(mono).max())) - first
    piece = head[max(first - 48, 0) : first + 960]
    reach = 480
    lo = max(coarse + first - 48 - reach, 0)
    window = mono[lo : lo + len(piece) + 2 * reach]
    scores = np.correlate(window, piece, mode="valid")
    fine = lo + int(np.argmax(scores)) - max(first - 48, 0)
    return shifted(received, fine, frames)


def build(out: Path, show: bool) -> None:
    work = out
    ours = render_ours(work)
    if (out / "cases").exists():
        shutil.rmtree(out / "cases")
    cases = [Case(f"{key}-{int(speed * 100)}", key, speed) for speed in SPEEDS for key in SOURCES]
    for number, case in enumerate(cases, 1):
        case.folder = f"{number:02d}-{case.id}"
        dry = read(source_file(work, case.source))[0]
        frames = round(dry.shape[1] / case.speed)
        rendered = {}
        for take in TAKES:
            if take.startswith("live"):
                audio = lined_up(render_live(work, case, take), dry, case.speed)
                write(out / "renders" / "live" / case.source / f"{case.speed:.2f}x-{take}.wav", audio)
            else:
                audio = shifted(read(ours / case.source / f"{case.speed:.2f}x-{take}.wav")[0], 0, frames)
            rendered[take] = audio
        level = {key: loudness(audio) for key, audio in rendered.items()}
        level["original"] = loudness(dry)
        target = -16.0
        for key, audio in {**rendered, "original": dry}.items():
            peak_after = 20 * np.log10(np.abs(audio).max() + 1e-12) + target - level[key]
            if peak_after > -1.0:
                target -= peak_after + 1.0
        keys = list(TAKES)
        random.Random(f"beats-live {case.id}").shuffle(keys)
        folder = out / "cases" / case.folder
        for index, key in enumerate(keys):
            letter = "ABCDEFGH"[index]
            case.letters[letter] = key
            write(folder / f"{letter}.wav", rendered[key] * 10 ** ((target - level[key]) / 20), bits=24)
        write(folder / "original.wav", dry * 10 ** ((target - level["original"]) / 20), bits=24)
        print(f"{case.folder}: {', '.join(f'{letter}={k}' for letter, k in case.letters.items())}" if show else case.folder)
    write_html(out, cases)
    write_readme(out, cases)
    print(f"wrote {len(cases)} cases to {out}")


def write_html(out: Path, cases: list[Case], takes: dict | None = None,
               heading: str = "Beats against Live's Beats, blind", title: str = "Beats against Live") -> None:
    takes = takes or TAKES
    data = [
        {"id": c.id, "folder": c.folder, "title": c.title, "source": SOURCES[c.source][0],
         "group": "moderate" if c.speed >= 0.8 else "extreme", "kind": "speed", "letters": sorted(c.letters)}
        for c in cases
    ]
    key = {c.id: {letter: takes[k] for letter, k in c.letters.items()} for c in cases}
    hidden = base64.b64encode(json.dumps(key).encode()).decode()
    set_id = hashlib.sha256(json.dumps([data, key], sort_keys=True).encode()).hexdigest()[:12]
    page = (HERE / "stretch_blind.html").read_text()
    page = page.replace("__CASES__", json.dumps(data)).replace("__KEY__", hidden).replace("__SET__", set_id)
    page = page.replace("__HEADING__", heading)
    page = page.replace("<title>Stretch blind test</title>", f"<title>{title}</title>")
    (out / "blind.html").write_text(page)


def write_readme(out: Path, cases: list[Case]) -> None:
    lines = [
        "# Beats against Live's Beats, blind (#1207)",
        "",
        "Open `blind.html` in a browser (from this folder, so it finds `cases/`). Each case is a loop",
        "played slower than its own tempo. The six letters are Live's Beats twice, our `Beats` twice,",
        "and a spectral stretch from each side as anchors, in a different order in every case. Rate",
        "each 1-5; Reveal shows which is which and the mean per take, and Export JSON copies the",
        "ratings. About 15-20 minutes.",
        "",
        "The question: if Live's Beats rates as low as ours, Beats-style slicing just sounds like",
        "this at 0.8x and 0.6x; if Live's rates clearly higher, our slicing is the weaker one.",
        "",
        "The takes (hidden on the page until Reveal):",
        "",
        *[f"- {name}" for name in TAKES.values()],
        "",
        f"Our main hits: the entry's `Sens` at {MAIN_SENS} rather than 50, so a sound starts a slice",
        "and gets a marker only if its onset is at least a quarter as strong as the loop's strongest",
        "(3% at 50). Jazz Break goes from 32 sounds to 19, Wingman from 14 to 10, Reptile from 31 to 8.",
        "",
        "Live's Beats takes play through Simpler, warped as the loop's own tempo with no marker",
        "inside, as Live 12.4 gives a script a clip's warp mode but not its Beats settings; Simpler's",
        "sample has them. A clip at Live's defaults plays the same as Simpler at Back-and-Forth.",
        "Complex Pro is a clip, as in the stretch rounds. Ours are played by the engine as a song",
        "plays them, one note on a track at `Tempo`.",
        "",
        "The cases:",
        "",
        *[f"- {c.folder}: {c.title}" for c in cases],
        "",
        "Rate first. After: `measured.txt` (from `tools/compare/beats_live_measure.py`) has, per",
        "render, where each slice starts against the sound it plays, where that lands, how its end",
        "fades and how much of its attack comes through.",
        "",
        "Made by `tools/compare/beats_live_compare.py`; the renders are in `renders/`. The previous",
        "round, Beats' fills, is in `../beats-fill/`.",
    ]
    (out / "README.md").write_text("\n".join(lines) + "\n")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--out", type=Path, default=DEFAULT_OUT)
    parser.add_argument("--show", action="store_true", help="print each case's letters")
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    build(args.out, args.show)


if __name__ == "__main__":
    sys.exit(main())
