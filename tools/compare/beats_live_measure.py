"""Where each slice of a Beats render starts and how it ends, ours against Live's (#1207).

    uv run beats_live_measure.py                  # reads ~/Music/vimtracker/listening/beats-live
    uv run beats_live_measure.py --rows --json measured.json
    uv run beats_live_measure.py --ours ~/Music/vimtracker/listening/beats-fixed/renders/after

Beats plays each slice of a loop at its own speed, so inside a slice the render is the source moved
by a fixed number of frames. For every millisecond of a render this finds that offset by matching
5 ms of the render against the source near where it could have come from; a run of one offset is
a slice. Only the Loop Off and `Gap` takes are measured, whose slices end in silence. For each
slice:

- `pre`: how far before the sound it plays (the nearest of our onsets at `Sens` 50 within 20 ms
  after its start) it starts, in ms: how much lead-in a slice keeps (a slice that fades in
  reads as starting where the fade has finished, so a little after its sound);
- `attack`: the render's level over that sound's first 1.5 ms against the source's, in dB, which
  a fade-in over the attack takes down;
- `even`: where that sound lands against an even stretch (its source frame over the speed), in
  ms, late positive, which is where Live, warped with no marker inside, puts it; and for ours
  `map`, against where our warp markers put it (`renders/ours/<loop>/sounds.json`);
- `fade`: from where the render last plays the source at full level to where it's silent, in ms,
  and `cut`, the source's level where the fade starts, in dB under the loop's peak: how loud
  what's cut off is;
- `next`: from the last frame of the source the slice plays above silence to the next onset the
  take cuts at (the main hits' for `gap-main`; `sounds.json`'s `beats` where it lists them, as
  `Beats` passes over an onset inside a sound since decision 526), in ms, negative where it plays
  into the next attack;
- `frac`: the offset to a tenth of a frame, 5 to 35 ms into the slice, `exact`, whether it's the
  source's own frames there, scaled, to 1e-4 of its peak, and `hf`, the render's level above 8 kHz
  against the source's there, in dB: a slice read between frames is interpolated, which dulls it.
  The summary counts the slices that aren't exact as read between frames.

It prints a summary per render (`--rows` every slice too) and writes everything with `--json`.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path

import numpy as np
from scipy import signal

from beats_fill_compare import SOURCES, SPEEDS
from stretch_compare import RATE, read

DEFAULT_OUT = Path.home() / "Music" / "vimtracker" / "listening" / "beats-live"
TAKES = ("live-off", "gap", "gap-main")
HOP = 48  # 1 ms
WINDOW = 240  # 5 ms
# How much earlier and later in the source than an even stretch puts it a render's frame can be
# from: a slice plays at its own speed, so it runs ahead of the even place by up to its length
# times (1 - speed), and Live's starts a little before its sound.
BEFORE, AFTER = 0.05, 0.6
# A window follows the source if it matches this well; silence is this far under the loop's peak.
MATCH = 0.97
SILENT_DB = -60.0
BLOCK = 12  # 0.25 ms
ATTACK = 72  # 1.5 ms


def ms(frames: float) -> float:
    return frames / RATE * 1000


def offsets(render: np.ndarray, source: np.ndarray, speed: float) -> tuple[np.ndarray, np.ndarray]:
    """For each hop of the render, the source frame minus the render frame that matches it best,
    and how well (normalised correlation); NaN and 0 where the render is silent."""
    floor = np.abs(source).max() * 10 ** (SILENT_DB / 20)
    hops = (len(render) - WINDOW) // HOP
    found, quality = np.full(hops, np.nan), np.zeros(hops)
    for hop in range(hops):
        at = hop * HOP
        piece = render[at : at + WINDOW]
        if np.sqrt((piece**2).mean()) < floor:
            continue
        lo = max(int(at * speed - BEFORE * RATE), 0)
        hi = min(int(at * speed + AFTER * RATE) + WINDOW, len(source))
        if hi - lo <= WINDOW:
            continue
        region = source[lo:hi]
        corr = signal.correlate(region, piece, mode="valid", method="fft")
        energy = np.sqrt(np.convolve(region**2, np.ones(WINDOW), mode="valid")) * np.linalg.norm(piece) + 1e-12
        score = corr / energy
        best = int(np.argmax(score))
        found[hop], quality[hop] = lo + best - at, score[best]
    return found, quality


def runs_of(found: np.ndarray, quality: np.ndarray) -> list[tuple[int, int, int]]:
    """Runs of one offset, (first hop, last hop, offset): a run goes on over windows that don't
    match (a fade, silence) until one matches at another offset, the next slice."""
    good = quality >= MATCH
    runs, hop = [], 0
    while hop < len(found):
        if not good[hop]:
            hop += 1
            continue
        offset, end, look = found[hop], hop, hop + 1
        while look < len(found):
            if good[look]:
                if abs(found[look] - offset) > 2:
                    break
                end = look
            look += 1
        runs.append((hop, end, int(round(np.median(found[hop : end + 1][good[hop : end + 1]])))))
        hop = end + 1
    return runs


def slices(render: np.ndarray, source: np.ndarray, speed: float, onsets: list[int], place, cuts: list[int] | None = None) -> list[dict]:
    """Each slice of a render: where it starts, what it plays, where that lands and how it ends.
    `place(frame)` is where the render should put a source frame, or None, and `cuts` the onsets
    the take starts its slices at, for `next` (all of them if not given)."""
    found, quality = offsets(render, source, speed)
    runs = runs_of(found, quality)
    # The render's level against the source's, the median over every window that matches, as
    # Live's Simpler plays quieter than the file.
    gains = []
    for hop in np.flatnonzero(quality >= MATCH):
        at, offset = hop * HOP, int(found[hop])
        s = source[at + offset : at + offset + WINDOW]
        gains.append(np.dot(render[at : at + WINDOW], s) / (np.dot(s, s) + 1e-12))
    render = render / float(np.median(gains))
    peak = np.abs(source).max()
    silent_level = peak * 10 ** (SILENT_DB / 20)
    hf = signal.butter(8, 8000, "highpass", fs=RATE, output="sos")
    render_hf, source_hf = signal.sosfiltfilt(hf, render), signal.sosfiltfilt(hf, source)
    out = []
    for index, (first, last, offset) in enumerate(runs):
        start = first * HOP
        # Back from the first matching window to where the render starts following the source.
        while start > 0 and abs(render[start - 1]) > silent_level * 0.1 and 0 <= start - 1 + offset < len(source) and \
                abs(render[start - 1] - source[start - 1 + offset]) < 0.05 * peak:
            start -= 1
        until = runs[index + 1][0] * HOP if index + 1 < len(runs) else len(render)
        full = start
        silent = until
        for at in range(start, until - BLOCK, BLOCK):
            r = render[at : at + BLOCK]
            level = np.sqrt((r**2).mean())
            s = source[at + offset : at + offset + BLOCK] if 0 <= at + offset <= len(source) - BLOCK else None
            if s is not None and level > 0.9 * np.sqrt((s**2).mean()) and level > silent_level:
                full = at + BLOCK
            # Silence counts once the slice has been heard, not in a quiet lead-in.
            if level < silent_level and full > start and at > full:
                silent = at
                break
        before = source[max(full - 240 + offset, 0) : max(full + offset, 1)]
        cut = 20 * np.log10(np.sqrt((before**2).mean()) / peak + 1e-9)
        sound = next((f for f in onsets if start + offset - 96 <= f <= start + offset + 960), start + offset)
        landed = start + (sound - (start + offset))
        expected = place(sound)
        head = render[landed : landed + ATTACK]
        heard = silent + offset - 1
        following = next((f for f in (cuts or onsets) if f > sound + 96), None)
        attack = 20 * np.log10(np.sqrt((head**2).mean()) / (np.sqrt((source[sound : sound + ATTACK] ** 2).mean()) + 1e-12) + 1e-12)
        row = {
            "from": start + offset,
            "at": start,
            "pre": ms(sound - (start + offset)),
            "attack": float(attack),
            "even": ms(landed - sound / speed),
            "map": ms(landed - expected) if expected is not None else None,
            "fade": ms(silent - full),
            "cut": float(cut),
            "next": ms(following - heard) if following is not None else None,
            "length": ms(silent - start),
        }
        row.update(fraction(render, source, render_hf, source_hf, start, offset, silent))
        out.append(row)
    return out


def fraction(render, source, render_hf, source_hf, start, offset, end) -> dict:
    """The slice's offset to a tenth of a frame and its level above 8 kHz against the source's, from
    5 to 35 ms in, or nothing for a slice shorter than that."""
    a, n, up = start + 240, 1440, 10
    if a + n > end or a + offset - 20 < 0 or a + offset + n + 20 > len(source):
        return {"frac": None, "hf": None, "exact": None}
    r = render[a : a + n]
    s = source[a + offset - 20 : a + offset + n + 20]
    corr = signal.correlate(signal.resample_poly(s, up, 1), signal.resample_poly(r, up, 1), mode="valid")
    frac = int(np.argmax(corr)) / up - 20
    level = np.sqrt((render_hf[a : a + n] ** 2).mean()) / (np.sqrt((source_hf[a + offset : a + offset + n] ** 2).mean()) + 1e-12)
    # Whether it's the source's frames themselves, scaled: the best whole-frame offset near the
    # run's leaves next to nothing (interpolation leaves a percent or more).
    exact = False
    for shift in range(-3, 4):
        s = source[a + offset + shift : a + offset + shift + n]
        gain = np.dot(r, s) / (np.dot(s, s) + 1e-12)
        exact |= bool(np.abs(r - gain * s).max() <= 1e-4 * (np.abs(r).max() + 1e-12))
    return {"frac": float(frac), "hf": float(20 * np.log10(level + 1e-12)), "exact": exact}


def marker_map(sounds: dict, which: str, speed: float, bpm: float):
    """Where our markers put a source frame in the render: straight between the pins, the
    entry's start and end and each marker."""
    pins = [(0, 0)] + [tuple(m) for m in sounds[which]["markers"]] + [(sounds["frames"], sounds["steps"] * 240)]
    frames, ticks = np.array([p[0] for p in pins], float), np.array([p[1] for p in pins], float)
    step = 60.0 / (bpm * speed) / 4 * RATE
    return lambda frame: float(np.interp(frame, frames, ticks) / 240 * step)


def measure(out: Path, ours: Path | None = None) -> dict:
    results = {}
    for speed in SPEEDS:
        for key in SOURCES:
            bpm = SOURCES[key][3]
            source = read(out / "sources" / f"{key}.wav")[0].mean(axis=0)
            ours_dir = ours or out / "renders" / "ours"
            sounds = json.loads((ours_dir / key / "sounds.json").read_text())
            onsets = sounds["every"]["onsets"]
            case = f"{key}-{int(speed * 100)}"
            results[case] = {}
            for take in TAKES:
                folder = "live" if take.startswith("live") else "ours"
                where = out / "renders" / "live" if folder == "live" else ours_dir
                render = read(where / key / f"{speed:.2f}x-{take}.wav")[0].mean(axis=0)
                place = None if folder == "live" else marker_map(sounds, "main" if take == "gap-main" else "every", speed, bpm)
                # What `Beats` cuts at, where the example says (decision 526), else every onset.
                which = sounds["main"] if take == "gap-main" else sounds["every"]
                cuts = which.get("beats", which["onsets"])
                results[case][take] = slices(render, source, speed, onsets, place or (lambda frame: None), cuts)
    return results


def summary(rows: list[dict]) -> dict:
    """Medians and extremes over a render's slices but its first, which starts the loop, its last,
    which the render's end cuts, and any matched to the wrong bar of a loop whose bars repeat
    (landing more than 50 ms from where an even stretch would put it)."""
    inner = [r for r in rows[1:-1] if abs(r["even"]) <= 50] or rows

    def stat(name, rows=inner):
        values = np.array([r[name] for r in rows if r[name] is not None])
        return (float(np.median(values)), float(values.min()), float(values.max())) if len(values) else (None,) * 3

    fractional = [r for r in inner if r["frac"] is not None]
    return {
        "slices": len(rows),
        "pre": stat("pre"),
        "even": stat("even"),
        "abs even": stat("even", [{"even": abs(r["even"])} for r in inner]),
        "map": stat("map"),
        "fade": stat("fade"),
        "cut": stat("cut"),
        "next": stat("next"),
        "into next": sum(1 for r in inner if r["next"] is not None and r["next"] < 0),
        "attack": stat("attack"),
        "read between frames": sum(1 for r in fractional if not r["exact"]),
        "measured": len(fractional),
        "hf": stat("hf", fractional),
    }


def show(value) -> str:
    median, low, high = value
    return "-" if median is None else f"{median:5.1f} ({low:.1f} to {high:.1f})"


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--out", type=Path, default=DEFAULT_OUT)
    parser.add_argument("--ours", type=Path, help="our renders' folder (default <out>/renders/ours)")
    parser.add_argument("--json", type=Path)
    parser.add_argument("--rows", action="store_true", help="print every slice")
    args = parser.parse_args()
    results = measure(args.out, args.ours)
    for case, takes in results.items():
        print(f"\n{case}")
        for take, rows in takes.items():
            s = summary(rows)
            print(f"  {take:9} {s['slices']:3d} slices  pre {show(s['pre'])} ms  |even| {show(s['abs even'])} ms"
                  f"  map {show(s['map'])} ms  next {show(s['next'])} ms (into it {s['into next']})  fade {show(s['fade'])} ms  cut {show(s['cut'])} dB  attack {show(s['attack'])} dB"
                  f"  between frames {s['read between frames']}/{s['measured']}, over 8 kHz {show(s['hf'])} dB")
            if args.rows:
                for r in rows:
                    print("      " + "  ".join(
                        f"{k} {v:.1f}" if isinstance(v, float) else f"{k} {v}" for k, v in r.items()))
    if args.json:
        args.json.write_text(json.dumps(
            {c: {t: {"summary": summary(r), "slices": r} for t, r in ts.items()} for c, ts in results.items()}, indent=1))


if __name__ == "__main__":
    main()
