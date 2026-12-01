"""A blind listening comparison of vimtracker's offline stretch and shift (#284, Signalsmith
Stretch at Normal and High) against Rubber Band 4 and Ableton Live 12's warp modes.

    uv run stretch_compare.py                 # renders what isn't cached, writes the set
    uv run stretch_compare.py --no-live       # leaves Live out (cached Live renders are still used)
    uv run stretch_compare.py --out ~/somewhere

The four sources are the listening set's (`stretch_listening`'s README), from Live's Core Library,
each read and resampled to 48 kHz first so every stretcher starts from the same samples. Ours is
rendered by `cargo run --release -p vt-engine --example stretch_listening`; Rubber Band by its CLI
(`rubberband`, R3 with `--fine`, R2 with crispness 6 and its percussive detector for drums,
`--formant` for every shift); Live by the bridge (`live_bridge.render_warped`), a warped clip whose
set tempo makes the stretch and whose `pitch_coarse` makes the shift. Complex Pro's Formants and
Envelope aren't in Live's Object Model, so they're Live's defaults (100 and 128).

Every candidate is lined up with the original by its envelope (the original's stretched to the
case's speed), searching the start and the overall speed together, trimmed to the expected
length with a 10 ms fade, and loudness-matched to the same integrated LUFS (BS.1770, gated) per
case, the original too. The set is written as `blind.html`, `README.md` and `cases/<case>/` with
`original.wav` and the candidates under shuffled letters. Renders are cached in
`out/stretch/`, Live's in `out/live-cache/`, so a rerun is quick and runs without Live.
"""

from __future__ import annotations

import argparse
import base64
import hashlib
import html
import json
import random
import shutil
import subprocess
import sys
from dataclasses import dataclass, field
from pathlib import Path

import numpy as np
from scipy import signal

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
WORK = HERE / "out" / "stretch"
DEFAULT_OUT = Path.home() / "Music" / "vimtracker" / "listening" / "stretch-compare"
RATE = 48_000
LIBRARY = Path("/Applications/Ableton Live 12 Suite.app/Contents/App-Resources/Core Library")
RUBBERBAND = shutil.which("rubberband") or "/opt/homebrew/bin/rubberband"

# The sources: key, label, `live:` path, whether it's drums, whether it's tonal.
SOURCES = {
    "drums": ("Jazz Break 125 bpm", "live:Samples/Loops/Drums/Full/Jazz Break 125 bpm.aif", False),
    "bass": ("Reptile F 130 bpm (low synth line)", "live:Samples/Loops/Tonal/Synth/Reptile F 130 bpm.wav", True),
    "vocal": ("Vocal Demo Make You Mine", "live:Samples/Loops/Tonal/Vocal/Vocal Demo Make You Mine.aif", True),
    "pad": ("Space Paddy C 140 bpm", "live:Samples/Loops/Tonal/Synth/Space Paddy C 140 bpm.wav", True),
}

SHORT = {"drums": "Drums", "bass": "Synth line", "vocal": "Vocal", "pad": "Pad"}

# The stretchers: key, the name revealed, how it renders.
STRETCHERS = {
    "ours-normal": "vimtracker Normal",
    "ours-high": "vimtracker High",
    "rb-r3": "Rubber Band R3 (--fine)",
    "rb-r2-perc": "Rubber Band R2 (crisp 6, percussive)",
    "live-complex-pro": "Live Complex Pro",
    "live-complex": "Live Complex",
    "live-beats": "Live Beats",
    "live-tones": "Live Tones",
    "live-texture": "Live Texture",
}
RB_ARGS = {"rb-r3": ["-3"], "rb-r2-perc": ["-2", "-c", "6", "--detector-perc"]}
LIVE_MODES = {
    "live-complex-pro": "Complex Pro",
    "live-complex": "Complex",
    "live-beats": "Beats",
    "live-tones": "Tones",
    "live-texture": "Texture",
}
SPEEDS = [0.8, 1.25, 0.5, 2.0]
MODERATE_SPEEDS = {0.8, 1.25}
SHIFTS = [-5, 7, -12]
MODERATE_SHIFTS = {-5, 7}


@dataclass
class Case:
    id: str
    source: str
    speed: float = 1.0
    shift: int = 0
    stretchers: list[str] = field(default_factory=list)

    @property
    def kind(self) -> str:
        return "shift" if self.shift else "speed"

    @property
    def moderate(self) -> bool:
        return self.speed in MODERATE_SPEEDS if self.kind == "speed" else self.shift in MODERATE_SHIFTS

    @property
    def title(self) -> str:
        what = f"{self.speed:.2f}x speed" if self.kind == "speed" else f"shift {self.shift:+d} semitones, formants kept"
        return f"{SHORT[self.source]}: {what}"


def cases() -> list[Case]:
    """About two dozen: each source at the four speeds, the vocal and the synth line shifted three
    ways, the pad an octave down."""
    found = []
    tonal_speed = {"bass": "live-tones", "vocal": "live-tones", "pad": "live-texture"}
    for source in SOURCES:
        for speed in SPEEDS:
            if source == "drums":
                who = ["ours-normal", "ours-high", "rb-r3", "rb-r2-perc", "live-beats", "live-complex-pro"]
            else:
                who = ["ours-normal", "ours-high", "rb-r3", "live-complex-pro", "live-complex", tonal_speed[source]]
            found.append(Case(f"{source}-{speed:.2f}x", source, speed=speed, stretchers=who))
    for source in ("vocal", "bass"):
        for shift in SHIFTS:
            found.append(Case(f"{source}-shift{shift:+d}", source, shift=shift,
                              stretchers=["ours-normal", "ours-high", "rb-r3", "live-complex-pro"]))
    found.append(Case("pad-shift-12", "pad", shift=-12,
                      stretchers=["ours-normal", "ours-high", "rb-r3", "live-complex-pro", "live-texture"]))
    order = {"drums": 0, "bass": 1, "vocal": 2, "pad": 3}
    found.sort(key=lambda c: (not c.moderate, c.kind == "shift", order[c.source], c.speed, c.shift))
    return found


# Audio files.


def read(path: Path) -> tuple[np.ndarray, int]:
    from pedalboard.io import AudioFile

    with AudioFile(str(path)) as file:
        rate = round(file.samplerate)
        audio = file.read(file.frames)
    if audio.shape[0] == 1:
        audio = np.vstack([audio, audio])
    return np.ascontiguousarray(audio[:2], dtype=np.float32), rate


def write(path: Path, audio: np.ndarray, rate: int = RATE, bits: int = 32) -> None:
    from pedalboard.io import AudioFile

    path.parent.mkdir(parents=True, exist_ok=True)
    with AudioFile(str(path), "w", samplerate=rate, num_channels=2, bit_depth=bits) as file:
        file.write(np.ascontiguousarray(audio, dtype=np.float32))


def to_rate(audio: np.ndarray, rate: int) -> np.ndarray:
    if rate == RATE:
        return audio
    g = np.gcd(rate, RATE)
    return signal.resample_poly(audio, RATE // g, rate // g, axis=1).astype(np.float32)


def source_file(key: str) -> Path:
    """The source at 48 kHz, as 32-bit float, made once."""
    path = WORK / "sources" / f"{key}.wav"
    if not path.exists():
        stored = SOURCES[key][1]
        audio, rate = read(LIBRARY / stored.removeprefix("live:"))
        write(path, to_rate(audio, rate))
    return path


# Rendering each stretcher.


def ours(case: Case, stretcher: str) -> np.ndarray:
    folder = WORK / "ours" / case.source
    if not (folder / "00-original.wav").exists():
        subprocess.run(
            ["cargo", "run", "--release", "-q", "-p", "vt-engine", "--example", "stretch_listening", "--",
             str(WORK / "ours"), f"{case.source}={source_file(case.source)}"],
            cwd=ROOT, check=True, stdout=subprocess.DEVNULL,
        )
    quality = {"ours-normal": 1, "ours-high": 2}[stretcher]
    if case.kind == "speed":
        prefix = f"{SPEEDS_IN_LISTENING.index(case.speed) + 1}{quality}-"
    else:
        prefix = f"{SHIFTS_IN_LISTENING.index(case.shift) + 5}{quality + 5}-"
    (path,) = folder.glob(prefix + "*.wav")
    audio, rate = read(path)
    assert rate == RATE, path
    return audio


# `stretch_listening`'s own order, which its file names number.
SPEEDS_IN_LISTENING = [0.5, 0.8, 1.25, 2.0]
SHIFTS_IN_LISTENING = [-12, -5, 7]


def rubberband(case: Case, stretcher: str) -> np.ndarray:
    args = list(RB_ARGS[stretcher])
    if case.kind == "speed":
        args += ["-t", f"{1.0 / case.speed:.6f}"]
    else:
        args += ["-t", "1", "-p", str(case.shift), "--formant"]
    tag = hashlib.sha256(json.dumps(args).encode()).hexdigest()[:10]
    path = WORK / "rubberband" / f"{case.source}-{stretcher}-{tag}.wav"
    if not path.exists():
        path.parent.mkdir(parents=True, exist_ok=True)
        subprocess.run([RUBBERBAND, "-q", *args, str(source_file(case.source)), str(path)], check=True)
    audio, rate = read(path)
    assert rate == RATE
    return audio


def live(case: Case, stretcher: str) -> np.ndarray:
    import live_bridge

    given, _ = read(source_file(case.source))
    clip = {"warp_mode": LIVE_MODES[stretcher], "speed": case.speed, "transpose": case.shift}
    received, rate, notes = live_bridge.render_warped(given, RATE, clip)
    return to_rate(received, rate)


def render(case: Case, stretcher: str) -> tuple[np.ndarray, bool]:
    """The candidate and whether it's Live's, which comes with lead silence and latency."""
    if stretcher.startswith("ours"):
        return ours(case, stretcher), False
    if stretcher.startswith("rb"):
        return rubberband(case, stretcher), False
    return live(case, stretcher), True


# Lining up and measuring.

HOP = 48  # 1 ms


def envelope(audio: np.ndarray, hop: int = HOP) -> np.ndarray:
    mono = audio.mean(axis=0) if audio.ndim == 2 else audio
    frames = len(mono) // hop
    power = (mono[: frames * hop].reshape(frames, hop) ** 2).mean(axis=1)
    return np.sqrt(np.sqrt(power))  # amplitude, compressed


def scaled(env: np.ndarray, factor: float) -> np.ndarray:
    """An envelope stretched `factor` times longer."""
    n = int(round(len(env) * factor))
    return np.interp(np.arange(n) / factor, np.arange(len(env)), env)


def best_fit(candidate: np.ndarray, original: np.ndarray, speed: float, lags: tuple[int, int],
             spread: float = 0.05, step: float = 0.002) -> tuple[float, int, float]:
    """The overall speed and start lag (in hops) that line the candidate's envelope up with the
    original's best: (speed found, lag, correlation)."""
    c = envelope(candidate)
    o = envelope(original)
    best = (speed, 0, -2.0)
    for e in np.arange(-spread, spread + step / 2, step):
        s = speed * (1.0 + e)
        r = scaled(o, 1.0 / s)
        r = r - r.mean()
        corr = signal.correlate(c - c.mean(), r, mode="full", method="fft")
        zero = len(r) - 1
        lo, hi = zero + lags[0], zero + lags[1]
        lo, hi = max(lo, 0), min(hi, len(corr) - 1)
        index = lo + int(np.argmax(corr[lo : hi + 1]))
        lag = index - zero
        a = c[max(lag, 0) : max(lag, 0) + len(r)]
        b = r[max(-lag, 0) : max(-lag, 0) + len(a)]
        n = min(len(a), len(b))
        a, b = a[:n] - a[:n].mean(), b[:n]
        value = float(np.dot(a, b) / (np.linalg.norm(a) * np.linalg.norm(b) + 1e-12))
        if value > best[2]:
            best = (s, lag, value)
    return best


def first_sound(audio: np.ndarray, db: float = -45.0) -> int:
    """The first hop whose level comes within `db` of the loudest."""
    level = envelope(audio) ** 2
    return int(np.argmax(level > 10 ** (db / 20) * level.max()))


def start_lag(candidate: np.ndarray, original: np.ndarray, speed: float, lags: tuple[int, int],
              head: float = 2.0) -> int:
    """Where the candidate starts, in hops: the lag that lines its envelope up with the first
    `head` seconds of the original's, stretched to the nominal speed."""
    c = envelope(candidate)
    r = scaled(envelope(original), 1.0 / speed)[: int(head * RATE / HOP)]
    r = r - r.mean()
    corr = signal.correlate(c - c.mean(), r, mode="full", method="fft")
    zero = len(r) - 1
    lo, hi = max(zero + lags[0], 0), min(zero + lags[1], len(corr) - 1)
    return lo + int(np.argmax(corr[lo : hi + 1])) - zero


def shifted(audio: np.ndarray, lag: int, frames: int) -> np.ndarray:
    """`frames` frames of `audio` from `lag`, padded with silence where it's short."""
    out = np.zeros((2, frames), dtype=np.float32)
    begin = max(lag, 0)
    piece = audio[:, begin : begin + frames + min(lag, 0)]
    out[:, max(-lag, 0) : max(-lag, 0) + piece.shape[1]] = piece
    fade = int(0.01 * RATE)
    out[:, -fade:] *= np.linspace(1.0, 0.0, fade, dtype=np.float32)
    return out


def loudness(audio: np.ndarray) -> float:
    """Integrated loudness in LUFS, ITU-R BS.1770-4 at 48 kHz, gated."""
    pre = ([1.53512485958697, -2.69169618940638, 1.19839281085285], [1.0, -1.69065929318241, 0.73248077421585])
    rlb = ([1.0, -2.0, 1.0], [1.0, -1.99004745483398, 0.99007225036621])
    x = signal.lfilter(*rlb, signal.lfilter(*pre, audio, axis=1), axis=1)
    block, step = int(0.4 * RATE), int(0.1 * RATE)
    powers = np.array([(x[:, i : i + block] ** 2).mean(axis=1).sum() for i in range(0, x.shape[1] - block + 1, step)])
    if len(powers) == 0:
        powers = np.array([(x**2).mean(axis=1).sum()])
    lufs = -0.691 + 10 * np.log10(powers + 1e-20)
    kept = powers[lufs > -70]
    relative = -0.691 + 10 * np.log10(kept.mean() + 1e-20) - 10
    kept = powers[(lufs > -70) & (lufs > relative)]
    return float(-0.691 + 10 * np.log10(kept.mean() + 1e-20))


def pitch_offset(candidate: np.ndarray, original: np.ndarray, expected: float, search: float = 200.0) -> float:
    """How far the candidate's harmonics sit from the original's, in cents, against `expected`:
    the shift that best lines up their whitened long-term spectra on a log-frequency grid."""
    def grid(audio):
        mono = audio.mean(axis=0)
        _, _, z = signal.stft(mono, RATE, nperseg=32768, noverlap=24576)
        power = (np.abs(z) ** 2).mean(axis=1)
        freqs = np.fft.rfftfreq(32768, 1 / RATE)
        cents = np.arange(0, 1200 * np.log2(5000 / 40), 5.0)
        values = np.log(np.interp(40 * 2 ** (cents / 1200), freqs, power) + 1e-20)
        smooth = np.convolve(values, np.ones(61) / 61, mode="same")
        return values - smooth

    c, o = grid(candidate), grid(original)
    best, at = -np.inf, 0.0
    for k in np.arange(expected - search, expected + search + 1, 5.0):
        bins = int(round(k / 5.0))
        if bins >= 0:
            a, b = c[bins:], o[: len(c) - bins]
        else:
            a, b = c[: len(c) + bins], o[-bins:]
        value = float(np.dot(a - a.mean(), b - b.mean()) / (np.linalg.norm(a - a.mean()) * np.linalg.norm(b - b.mean()) + 1e-12))
        if value > best:
            best, at = value, k
    return at - expected


def onsets(audio: np.ndarray) -> np.ndarray:
    """The original's hits, in seconds: peaks of the spectral flux."""
    flux, times = spectral_flux(audio)
    height = np.median(flux) + 4 * np.median(np.abs(flux - np.median(flux)))
    peaks, _ = signal.find_peaks(flux, height=height, distance=int(0.08 * RATE / 256))
    return times[peaks]


def spectral_flux(audio: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
    mono = audio.mean(axis=0)
    _, times, z = signal.stft(mono, RATE, nperseg=1024, noverlap=768)
    magnitude = np.log1p(1000 * np.abs(z))
    flux = np.maximum(np.diff(magnitude, axis=1), 0).sum(axis=0)
    return flux, times[1:]


def flux_crest(audio: np.ndarray, count: int) -> float:
    flux, _ = spectral_flux(audio)
    top = np.sort(flux)[-max(count, 1):]
    return float(top.mean() / (flux.mean() + 1e-12))


def rise_time(audio: np.ndarray, times: np.ndarray) -> float:
    """The median 10 to 90 % rise of the hits at `times`, in ms."""
    mono = np.abs(audio.mean(axis=0))
    smooth = np.convolve(mono, np.ones(24) / 24, mode="same")
    rises = []
    for t in times:
        a, b = int((t - 0.015) * RATE), int((t + 0.03) * RATE)
        if a < 0 or b > len(smooth):
            continue
        piece = smooth[a:b]
        peak = int(np.argmax(piece))
        top = piece[peak]
        if top <= 0:
            continue
        reach = int(np.argmax(piece >= 0.9 * top))
        below = np.where(piece[:reach] < 0.1 * top)[0]
        start = below[-1] if len(below) else 0
        rises.append((reach - start) / RATE * 1000)
    return float(np.median(rises)) if rises else float("nan")


# The set.


def build(out: Path, use_live: bool) -> None:
    all_cases = cases()
    original = {key: read(source_file(key))[0] for key in SOURCES}
    results = []
    missing = []
    for number, case in enumerate(all_cases, 1):
        folder_name = f"{number:02d}-{case.id}"
        folder = out / "cases" / folder_name
        if folder.exists():
            shutil.rmtree(folder)
        dry = original[case.source]
        frames = int(round(dry.shape[1] / case.speed))
        rendered = {}
        for stretcher in case.stretchers:
            if stretcher.startswith("live") and not use_live:
                continue
            try:
                audio, from_live = render(case, stretcher)
            except SystemExit as error:  # live_bridge.LiveError
                missing.append(f"{case.id} {stretcher}: {error}")
                print(f"skipped {case.id} {stretcher}: {str(error).splitlines()[0][:120]}", file=sys.stderr)
                continue
            # Live's comes after its lead silence and its latency: found by where sound first
            # comes, against the original's first sound, then refined by the envelope within
            # 30 ms, as the envelope alone can lock onto a later phrase of the vocal or the pad.
            if from_live:
                expected = first_sound(audio) - round(first_sound(dry) / case.speed)
                lags = (expected - 30, expected + 30)
            else:
                lags = (-150, 300)
            speed_found, lag, corr = best_fit(audio, dry, case.speed, lags)
            start = start_lag(audio, dry, case.speed, lags) * HOP
            aligned = shifted(audio, start, frames)
            rendered[stretcher] = aligned
            row = {
                "case": case.id, "stretcher": stretcher, "name": STRETCHERS[stretcher],
                "start ms": start / RATE * 1000,
                "length error %": (case.speed / speed_found - 1) * 100,
                "fit": corr,
            }
            if SOURCES[case.source][2]:
                row["pitch error cents"] = pitch_offset(aligned, dry, case.shift * 100.0)
            else:
                hits = onsets(dry)
                row["rise ms"] = rise_time(aligned, hits / case.speed)
                row["rise ms original"] = rise_time(dry, hits)
                row["flux crest vs original"] = flux_crest(aligned, len(hits)) / flux_crest(dry, len(hits))
            results.append(row)
            print(f"{case.id:16} {stretcher:18} start {row['start ms']:7.1f} ms  length {row['length error %']:+5.2f} %  fit {corr:.2f}")
        # Loudness-matched: the same LUFS for all, as loud as keeps every peak under -1 dBFS.
        level = {key: loudness(audio) for key, audio in rendered.items()}
        level["original"] = loudness(dry)
        everything = {**rendered, "original": dry}
        target = -16.0
        for key, audio in everything.items():
            peak_after = 20 * np.log10(np.abs(audio).max() + 1e-12) + target - level[key]
            if peak_after > -1.0:
                target -= peak_after + 1.0
        letters = list(rendered)
        random.Random(f"stretch-compare {case.id} {','.join(sorted(letters))}").shuffle(letters)
        key_of = {}
        for index, stretcher in enumerate(letters):
            letter = "ABCDEFGH"[index]
            key_of[letter] = stretcher
            write(folder / f"{letter}.wav", rendered[stretcher] * 10 ** ((target - level[stretcher]) / 20), bits=24)
        write(folder / "original.wav", dry * 10 ** ((target - level["original"]) / 20), bits=24)
        case.folder, case.letters, case.target = folder_name, key_of, target
    (WORK / "metrics.json").write_text(json.dumps(results, indent=1))
    write_html(out, all_cases)
    write_readme(out, all_cases, results, missing)
    print(f"wrote {len(all_cases)} cases to {out}")
    if missing:
        print(f"{len(missing)} renders missing; see README.md", file=sys.stderr)


def write_html(out: Path, all_cases: list[Case]) -> None:
    data = [
        {
            "id": c.id, "folder": c.folder, "title": c.title, "source": c.source,
            "group": "moderate" if c.moderate else "extreme", "kind": c.kind,
            "letters": sorted(c.letters),
        }
        for c in all_cases
    ]
    key = {c.id: {letter: STRETCHERS[s] for letter, s in c.letters.items()} for c in all_cases}
    hidden = base64.b64encode(json.dumps(key).encode()).decode()
    set_id = hashlib.sha256(json.dumps([data, key], sort_keys=True).encode()).hexdigest()[:12]
    page = (HERE / "stretch_blind.html").read_text()
    page = page.replace("__CASES__", json.dumps(data)).replace("__KEY__", hidden).replace("__SET__", set_id)
    (out / "blind.html").write_text(page)


def write_readme(out: Path, all_cases: list[Case], results: list[dict], missing: list[str]) -> None:
    lines = [
        "# Stretch and shift: a blind comparison (#284)",
        "",
        "Open `blind.html` in a browser and listen before reading further: the tables below name",
        "the stretchers. Each case has the original and its candidates under shuffled letters; rate",
        "each 1 to 5, note what you hear, then **Reveal** for the key and the means, and **Export**",
        "to copy the results as JSON. Answers stay in the browser's localStorage for this page.",
        "",
        "Made by `cd tools/compare && uv run stretch_compare.py` on the `tools/stretch-compare` branch.",
        "Every file is 48 kHz 24-bit, lined up with the original's start, cut to the expected length",
        "with a 10 ms fade, and matched to the same integrated loudness (BS.1770) per case, so",
        "louder doesn't win.",
        "",
        "## The cases",
        "",
        "| # | Case | Group | Loudness |",
        "|---|---|---|---|",
    ]
    for number, c in enumerate(all_cases, 1):
        lines.append(f"| {number:02d} | {c.title} | {'moderate' if c.moderate else 'extreme'} | {c.target:.1f} LUFS |")
    lines += [
        "",
        "Sources, from Live 12's Core Library: " + "; ".join(f"`{k}` {v[0]}" for k, v in SOURCES.items()) + ".",
        "",
        "## The stretchers (spoilers)",
        "",
        "- **vimtracker Normal / High**: Signalsmith Stretch 1.4 as `:stretch` and `:shift` render, formants kept for shifts.",
        "- **Rubber Band R3**: `rubberband -3` (`--fine`), `--formant` for shifts.",
        "- **Rubber Band R2 (crisp 6, percussive)**: `rubberband -2 -c 6 --detector-perc`, drums only.",
        "- **Live**: Ableton Live 12.4 warping the clip, through the comparison harness's bridge: the stretch",
        "  is the set's tempo against the clip's (its warp markers evened out), the shift `Transpose`.",
        "  Complex Pro's Formants and Envelope aren't reachable from Live's Object Model, so they're",
        "  Live's defaults (Formants 100 %, Envelope 128). Beats is at its default Preserve and",
        "  Transient Loop Mode, likewise.",
        "",
        "## Objective indicators (not verdicts)",
        "",
        "- **Length**: the overall speed that best lines the candidate's envelope up with the",
        "  original's, as an error in the output's length. Unreliable for the pad, whose envelope is",
        "  nearly flat (low **fit**).",
        "- **Pitch**: the shift that best lines up the whitened long-term spectra, against the one",
        "  asked for, in cents, 5-cent steps. Tonal sources only.",
        "- **Rise**: the median 10-90 % rise time of the original's hits, in ms (lower is sharper).",
        "  **Flux crest**: how peaky the spectral flux is against the original's (1.00 = as",
        "  peaky; lower = smeared). Drums only.",
        "",
    ]
    by_case = {}
    for row in results:
        by_case.setdefault(row["case"], []).append(row)
    for number, c in enumerate(all_cases, 1):
        rows = sorted(by_case.get(c.id, []), key=lambda r: {s: l for l, s in c.letters.items()}[r["stretcher"]])
        tonal = SOURCES[c.source][2]
        lines += [f"### {number:02d} {c.title}", ""]
        letter_of = {s: l for l, s in c.letters.items()}
        if tonal:
            lines += ["| Letter | Stretcher | Length error | Pitch error | Fit |", "|---|---|---|---|---|"]
            for row in rows:
                lines.append(f"| {letter_of[row['stretcher']]} | {row['name']} | {row['length error %']:+.2f} % | "
                             f"{row['pitch error cents']:+.0f} cents | {row['fit']:.2f} |")
        else:
            original = rows[0]["rise ms original"] if rows else float("nan")
            lines += [f"Original's median rise: {original:.2f} ms.", "",
                      "| Letter | Stretcher | Length error | Rise | Flux crest | Fit |", "|---|---|---|---|---|---|"]
            for row in rows:
                lines.append(f"| {letter_of[row['stretcher']]} | {row['name']} | {row['length error %']:+.2f} % | "
                             f"{row['rise ms']:.2f} ms | {row['flux crest vs original']:.2f} | {row['fit']:.2f} |")
        lines.append("")
    lines += ["## Summary of the indicators", "", "Means over every case each stretcher is in.", "",
              "| Stretcher | Cases | Mean abs length error | Mean abs pitch error | Mean rise (drums) | Mean flux crest (drums) |",
              "|---|---|---|---|---|---|"]
    for stretcher, name in STRETCHERS.items():
        rows = [r for r in results if r["stretcher"] == stretcher]
        if not rows:
            continue
        pitch = [abs(r["pitch error cents"]) for r in rows if "pitch error cents" in r]
        rise = [r["rise ms"] for r in rows if "rise ms" in r]
        crest = [r["flux crest vs original"] for r in rows if "flux crest vs original" in r]
        fmt = lambda v, f: f.format(np.mean(v)) if v else "-"  # noqa: E731
        lines.append(f"| {name} | {len(rows)} | {np.mean([abs(r['length error %']) for r in rows]):.2f} % | "
                     f"{fmt(pitch, '{:.0f} cents')} | {fmt(rise, '{:.2f} ms')} | {fmt(crest, '{:.2f}')} |")
    if missing:
        lines += ["", "## Missing renders", ""] + [f"- {m}" for m in missing]
    (out / "README.md").write_text("\n".join(lines) + "\n")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--out", type=Path, default=DEFAULT_OUT)
    parser.add_argument("--no-live", action="store_true", help="leave Live's warp modes out")
    args = parser.parse_args()
    sys.path.insert(0, str(HERE))
    args.out.mkdir(parents=True, exist_ok=True)
    build(args.out.expanduser(), not args.no_live)


if __name__ == "__main__":
    main()
