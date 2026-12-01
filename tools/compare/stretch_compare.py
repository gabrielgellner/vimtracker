"""A blind listening comparison of vimtracker's offline stretch and shift (#284, Signalsmith
Stretch at Normal and High) against Rubber Band 4 and Ableton Live 12's warp modes.

    uv run stretch_compare.py                 # renders what isn't cached, writes the set
    uv run stretch_compare.py --no-live       # leaves Live out (cached Live renders are still used)
    uv run stretch_compare.py --out ~/somewhere
    uv run stretch_compare.py --round 2       # the shift round: shifts only, each case heard twice
    uv run stretch_compare.py --round 3       # the live stretcher (#285), each case heard twice
    uv run stretch_compare.py --round 4       # the live stretcher lengthening (decision 510), twice each
    uv run stretch_compare.py --round 5       # the Spectral warp (#290) against Stretch and High, twice each
    uv run stretch_compare.py --round 6       # a shift keeping the formants (#1193), twice each

Round 2 (decision 508) compares the shift as it renders now, a stretch and a resample, with round
1's, Signalsmith's own transpose, as a regression anchor: round 1's files are read from
`<out>/renders/round1/<source>/`, as `stretch_listening` rendered them at commit 0f4a6eaa, the
last with that shift (`--round1` for another folder).

Round 3 (decision 509) puts the live stretcher, the Deluge's time-domain stretcher as the engine
plays the `Stretch` warp, rendered by `cargo run --release -p vt-engine --example
live_stretch_listening`, against the rendered stretch at High, Live's Beats for the drums and Complex
Pro for the synth line, and Rubber Band R2 percussive for the drums: the drums and the synth line
transposed with pitch and speed apart and played slower and faster at their own pitch.

Round 5 puts the `Spectral` warp, Signalsmith Stretch run per voice as the engine plays (#290),
rendered by the same example with `--spectral`, against the `Stretch` warp, the rendered stretch at
High, Rubber Band R2 percussive for the drums and Live's Complex Pro for the synth line.

Round 6 (decision 517) puts a shift that keeps the formants, the true envelope laid over the
stretch and resample, against decision 508's way, Signalsmith's formant factor inside the stretch,
as the anchor, Rubber Band R3 with `--formant` and Live's Complex Pro, on the vocal and a second,
lower voice shifted -5, +7, -12 and +12. The anchor's files are read from
`<out>/renders/anchor-508/<source>/`, as `stretch_listening` rendered them at commit 089b9f52 with
12 added to its shifts.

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
DEFAULT_OUT_SHIFT = Path.home() / "Music" / "vimtracker" / "listening" / "stretch-compare-shift"
DEFAULT_OUT_LIVE = Path.home() / "Music" / "vimtracker" / "listening" / "stretch-live-285"
DEFAULT_OUT_LIVE4 = Path.home() / "Music" / "vimtracker" / "listening" / "stretch-live-round4"
DEFAULT_OUT_LIVE5 = Path.home() / "Music" / "vimtracker" / "listening" / "stretch-live-round5"
DEFAULT_OUT_FORMANT = Path.home() / "Music" / "vimtracker" / "listening" / "stretch-compare-formant"
RATE = 48_000
LIBRARY = Path("/Applications/Ableton Live 12 Suite.app/Contents/App-Resources/Core Library")
RUBBERBAND = shutil.which("rubberband") or "/opt/homebrew/bin/rubberband"

# The sources: key, label, `live:` path, whether it's drums, whether it's tonal.
SOURCES = {
    "drums": ("Jazz Break 125 bpm", "live:Samples/Loops/Drums/Full/Jazz Break 125 bpm.aif", False),
    "bass": ("Reptile F 130 bpm (low synth line)", "live:Samples/Loops/Tonal/Synth/Reptile F 130 bpm.wav", True),
    "vocal": ("Vocal Demo Make You Mine", "live:Samples/Loops/Tonal/Vocal/Vocal Demo Make You Mine.aif", True),
    "pad": ("Space Paddy C 140 bpm", "live:Samples/Loops/Tonal/Synth/Space Paddy C 140 bpm.wav", True),
    "voice2": ("Vocal Patience Main, its first 10 s (a lower voice)",
               "live:Samples/Loops/Tonal/Vocal/Vocal Patience Main.wav", True),
}

# Sources cut to their first so many seconds, with a 10 ms fade, so a long take stays a short case.
TRIM = {"voice2": 10.0}

SHORT = {"drums": "Drums", "bass": "Synth line", "vocal": "Vocal", "pad": "Pad", "voice2": "Second voice"}

# The stretchers: key, the name revealed, how it renders.
STRETCHERS = {
    "ours-normal": "vimtracker Normal",
    "ours-high": "vimtracker High",
    "ours-shift-high": "vimtracker High (stretch and resample)",
    "ours-round1-high": "vimtracker High, round 1 (Signalsmith transpose)",
    "ours-formant-new": "vimtracker High, the true envelope over the shift (decision 517)",
    "ours-formant-508": "vimtracker High, decision 508 (Signalsmith's formant factor in the stretch)",
    "ours-live": "vimtracker live (the Deluge's stretcher, Stretch warp)",
    "ours-live-round3": "vimtracker live, round 3 (the Deluge's grains alone)",
    "ours-spectral": "vimtracker live, Spectral warp (Signalsmith Stretch per voice)",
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
    # Whether a shift keeps the formants: round 1's all did.
    formant: bool = True
    # Which hearing of the case this is, when a round has each twice: 1 or 2, 0 for once.
    take: int = 0
    # Whether it's round 3's, a transpose with pitch and speed apart rather than a shift.
    apart: bool = False

    @property
    def base(self) -> str:
        """The case without its hearing: both hearings of it have the same renders."""
        return self.id.rsplit("~", 1)[0]

    @property
    def kind(self) -> str:
        return "shift" if self.shift else "speed"

    @property
    def moderate(self) -> bool:
        return self.speed in MODERATE_SPEEDS if self.kind == "speed" else self.shift in MODERATE_SHIFTS

    @property
    def title(self) -> str:
        if self.apart:
            what = (f"{self.speed:.2f}x speed, same pitch" if self.kind == "speed"
                    else f"transposed {self.shift:+d}, same length")
            return f"{SHORT[self.source]}: {what}"
        formants = "formants kept" if self.formant else "formants moved"
        what = f"{self.speed:.2f}x speed" if self.kind == "speed" else f"shift {self.shift:+d} semitones, {formants}"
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


def shift_cases() -> list[Case]:
    """Round 2: shifts only, each with its formants moved, and the vocal's with them kept too, as
    eleven cases each heard twice, the second time in another order and under other letters. The
    candidates are ours as it renders now, round 1's, Rubber Band R3 and Live's Complex Pro, with
    Texture for the pad."""
    plan = [("vocal", s, f) for s in (-5, 7, -12) for f in (False, True)]
    plan += [("bass", s, False) for s in (-5, 7, -12)]
    plan += [("pad", s, False) for s in (-12, 7)]
    found = []
    for source, shift, formant in plan:
        who = ["ours-shift-high", "ours-round1-high", "rb-r3", "live-complex-pro"]
        if source == "pad":
            who.append("live-texture")
        base = f"{source}-shift{shift:+d}{'-formant' if formant else ''}"
        found.append(Case(base, source, shift=shift, stretchers=who, formant=formant))
    order = {"bass": 0, "vocal": 1, "pad": 2}
    found.sort(key=lambda c: (not c.moderate, order[c.source], c.shift, c.formant))
    first = [Case(f"{c.id}~1", c.source, shift=c.shift, stretchers=c.stretchers, formant=c.formant, take=1)
             for c in found]
    second = [Case(f"{c.id}~2", c.source, shift=c.shift, stretchers=c.stretchers, formant=c.formant, take=2)
              for c in found]
    random.Random("stretch-compare-shift second hearing").shuffle(second)
    return first + second


def formant_cases() -> list[Case]:
    """Round 6: the vocal and a second, lower voice shifted -5, +7, -12 and +12 with their formants
    kept, eight cases each heard twice, the second time in another order and under other letters.
    The candidates are ours as it renders now, decision 508's as the anchor, Rubber Band R3 with
    `--formant` and Live's Complex Pro."""
    found = []
    for source in ("vocal", "voice2"):
        for shift in (-5, 7, -12, 12):
            who = ["ours-formant-new", "ours-formant-508", "rb-r3", "live-complex-pro"]
            found.append(Case(f"{source}-shift{shift:+d}-formant", source, shift=shift, stretchers=who,
                              formant=True))
    order = {"vocal": 0, "voice2": 1}
    found.sort(key=lambda c: (abs(c.shift) == 12, order[c.source], c.shift))

    def take(c: Case, number: int) -> Case:
        return Case(f"{c.id}~{number}", c.source, shift=c.shift, stretchers=c.stretchers,
                    formant=True, take=number)

    second = [take(c, 2) for c in found]
    random.Random("stretch-compare-formant second hearing").shuffle(second)
    return [take(c, 1) for c in found] + second


def live_cases() -> list[Case]:
    """Round 3: the drums and the synth line, each transposed -5, +7 and -12 with pitch and speed
    apart and played at 0.8x, 1.25x and 0.5x at its own pitch, as twelve cases each heard twice, the
    second time in another order and under other letters. The candidates are the live stretcher,
    the rendered stretch at High, Live's Beats (drums) or Complex Pro (synth line), and Rubber Band
    R2 percussive for the drums."""
    found = []
    for source in ("drums", "bass"):
        who = ["ours-live", "ours-high"]
        who += ["live-beats", "rb-r2-perc"] if source == "drums" else ["live-complex-pro"]
        for speed in (0.8, 1.25, 0.5):
            found.append(Case(f"{source}-live-{speed:.2f}x", source, speed=speed, stretchers=who, apart=True))
        for shift in (-5, 7, -12):
            found.append(Case(f"{source}-live-shift{shift:+d}", source, shift=shift, stretchers=who,
                              formant=False, apart=True))
    order = {"drums": 0, "bass": 1}
    found.sort(key=lambda c: (not c.moderate, order[c.source], c.kind == "shift", c.speed, c.shift))

    def take(c: Case, number: int) -> Case:
        return Case(f"{c.id}~{number}", c.source, speed=c.speed, shift=c.shift, stretchers=c.stretchers,
                    formant=c.formant, take=number, apart=True)

    second = [take(c, 2) for c in found]
    random.Random("stretch-live-285 second hearing").shuffle(second)
    return [take(c, 1) for c in found] + second


def live_cases_round4() -> list[Case]:
    """Round 4: the live stretcher where it lengthens, its grains locked to the onsets (decision
    510): the drums and the synth line at 0.8x and 0.5x and transposed +7, and the drums at 1.25x
    as a check that shortening is as it was, each heard twice. The candidates are the live
    stretcher as it plays now, round 3's as the anchor, the rendered stretch at High, Live's Beats
    (drums) or Complex Pro (synth line), and Rubber Band R2 percussive for the drums."""
    found = []
    for source in ("drums", "bass"):
        who = ["ours-live", "ours-live-round3", "ours-high"]
        who += ["live-beats", "rb-r2-perc"] if source == "drums" else ["live-complex-pro"]
        speeds = (0.8, 0.5, 1.25) if source == "drums" else (0.8, 0.5)
        for speed in speeds:
            found.append(Case(f"{source}-live-{speed:.2f}x", source, speed=speed, stretchers=who, apart=True))
        found.append(Case(f"{source}-live-shift+7", source, shift=7, stretchers=who, formant=False, apart=True))
    order = {"drums": 0, "bass": 1}
    found.sort(key=lambda c: (c.speed > 1, order[c.source], c.kind == "shift", -c.speed))

    def take(c: Case, number: int) -> Case:
        return Case(f"{c.id}~{number}", c.source, speed=c.speed, shift=c.shift, stretchers=c.stretchers,
                    formant=c.formant, take=number, apart=True)

    second = [take(c, 2) for c in found]
    random.Random("stretch-live-round4 second hearing").shuffle(second)
    return [take(c, 1) for c in found] + second


def live_cases_round5() -> list[Case]:
    """Round 5: the `Spectral` warp (#290), the drums and the synth line at 0.8x, 0.5x and 1.25x and
    transposed +7, each heard twice. The candidates are the `Spectral` warp, the `Stretch` warp as
    it plays now, the rendered stretch at High, and Rubber Band R2 percussive (drums) or Live's
    Complex Pro (synth line)."""
    found = []
    for source in ("drums", "bass"):
        who = ["ours-spectral", "ours-live", "ours-high"]
        who += ["rb-r2-perc"] if source == "drums" else ["live-complex-pro"]
        for speed in (0.8, 0.5, 1.25):
            found.append(Case(f"{source}-live-{speed:.2f}x", source, speed=speed, stretchers=who, apart=True))
        found.append(Case(f"{source}-live-shift+7", source, shift=7, stretchers=who, formant=False, apart=True))
    order = {"drums": 0, "bass": 1}
    found.sort(key=lambda c: (c.speed > 1, order[c.source], c.kind == "shift", -c.speed))

    def take(c: Case, number: int) -> Case:
        return Case(f"{c.id}~{number}", c.source, speed=c.speed, shift=c.shift, stretchers=c.stretchers,
                    formant=c.formant, take=number, apart=True)

    second = [take(c, 2) for c in found]
    random.Random("stretch-live-round5 second hearing").shuffle(second)
    return [take(c, 1) for c in found] + second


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
        audio = to_rate(audio, rate)
        if key in TRIM:
            audio = audio[:, : int(TRIM[key] * RATE)].copy()
            fade = int(0.01 * RATE)
            audio[:, -fade:] *= np.linspace(1.0, 0.0, fade, dtype=np.float32)
        write(path, audio)
    return path


# Rendering each stretcher.


# Round 1's renders of a shift, Signalsmith's own transpose, for round 2's anchor: set by `main`.
ROUND1 = DEFAULT_OUT_SHIFT / "renders" / "round1"


def listening_prefix(case: Case, quality: int) -> str:
    """The start of `stretch_listening`'s file name for a case: its speed or shift and its quality,
    0 to 2 for Fast to High, a shift's formants kept adding 5."""
    if case.kind == "speed":
        return f"{SPEEDS_IN_LISTENING.index(case.speed) + 1}{quality}-"
    return f"{SHIFTS_IN_LISTENING.index(case.shift) + 5}{quality + (5 if case.formant else 0)}-"


def ours_round1(case: Case) -> np.ndarray:
    folder = ROUND1 / case.source
    found = list(folder.glob(listening_prefix(case, 2) + "*.wav"))
    if not found:
        sys.exit(f"round 1's renders aren't in {folder}: check out commit 0f4a6eaa and run\n"
                 f"  cargo run --release -p vt-engine --example stretch_listening -- {ROUND1} "
                 f"{case.source}={source_file(case.source)}")
    audio, rate = read(found[0])
    assert rate == RATE, found[0]
    return audio


# Decision 508's renders of a shift keeping the formants, for round 6's anchor, and where ours go:
# set by `main`.
ANCHOR_508 = DEFAULT_OUT_FORMANT / "renders" / "anchor-508"
OURS_RENDERS = WORK / "ours"


def ours_anchor_508(case: Case) -> np.ndarray:
    folder = ANCHOR_508 / case.source
    found = list(folder.glob(listening_prefix(case, 2) + "*.wav"))
    if not found:
        sys.exit(f"decision 508's renders aren't in {folder}: check out commit 089b9f52, add 12 to\n"
                 f"`SHIFTS` in stretch_listening, and run\n"
                 f"  cargo run --release -p vt-engine --example stretch_listening -- {ANCHOR_508} "
                 f"{case.source}={source_file(case.source)}")
    audio, rate = read(found[0])
    assert rate == RATE, found[0]
    return audio


# Where the live stretchers' renders go, and round 3's for round 4's anchor: set by `main`.
LIVE_RENDERS = WORK / "live"
SPECTRAL_RENDERS = WORK / "spectral"
ROUND3_LIVE = DEFAULT_OUT_LIVE4 / "renders" / "round3-live"


def ours_live(case: Case, round3: bool = False, spectral: bool = False) -> np.ndarray:
    """The live stretcher's render of a case, played by the engine (`live_stretch_listening`), under
    the `Stretch` warp or, if `spectral`, the `Spectral` one, or round 3's, rendered by it at commit
    50f142ff, for round 4's anchor."""
    root = ROUND3_LIVE if round3 else SPECTRAL_RENDERS if spectral else LIVE_RENDERS
    folder = root / case.source
    if round3 and not (folder / "00-original.wav").exists():
        sys.exit(f"round 3's live renders aren't in {folder}: check out commit 50f142ff and run\n"
                 f"  cargo run --release -p vt-engine --example live_stretch_listening -- {root} "
                 f"{case.source}={source_file(case.source)}")
    if not (folder / "00-original.wav").exists():
        subprocess.run(
            ["cargo", "run", "--release", "-q", "-p", "vt-engine", "--example", "live_stretch_listening", "--",
             *(["--spectral"] if spectral else []), str(root), f"{case.source}={source_file(case.source)}"],
            cwd=ROOT, check=True, stdout=subprocess.DEVNULL,
        )
    if case.kind == "speed":
        prefix = f"2{[0.5, 0.8, 1.25].index(case.speed)}-"
    else:
        prefix = f"1{[-12, -5, 7].index(case.shift)}-"
    (path,) = folder.glob(prefix + "*.wav")
    audio, rate = read(path)
    assert rate == RATE, path
    return audio


def ours(case: Case, stretcher: str) -> np.ndarray:
    if stretcher == "ours-round1-high":
        return ours_round1(case)
    if stretcher == "ours-live":
        return ours_live(case)
    if stretcher == "ours-live-round3":
        return ours_live(case, round3=True)
    if stretcher == "ours-spectral":
        return ours_live(case, spectral=True)
    if stretcher == "ours-formant-508":
        return ours_anchor_508(case)
    folder = OURS_RENDERS / case.source
    if not (folder / "00-original.wav").exists():
        subprocess.run(
            ["cargo", "run", "--release", "-q", "-p", "vt-engine", "--example", "stretch_listening", "--",
             str(OURS_RENDERS), f"{case.source}={source_file(case.source)}"],
            cwd=ROOT, check=True, stdout=subprocess.DEVNULL,
        )
    quality = {"ours-normal": 1, "ours-high": 2, "ours-shift-high": 2, "ours-formant-new": 2}[stretcher]
    (path,) = folder.glob(listening_prefix(case, quality) + "*.wav")
    audio, rate = read(path)
    assert rate == RATE, path
    return audio


# `stretch_listening`'s own order, which its file names number.
SPEEDS_IN_LISTENING = [0.5, 0.8, 1.25, 2.0]
SHIFTS_IN_LISTENING = [-12, -5, 7, 12]


def rubberband(case: Case, stretcher: str) -> np.ndarray:
    args = list(RB_ARGS[stretcher])
    if case.kind == "speed":
        args += ["-t", f"{1.0 / case.speed:.6f}"]
    else:
        args += ["-t", "1", "-p", str(case.shift)] + (["--formant"] if case.formant else [])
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


def varispeed(audio: np.ndarray, shift: int) -> np.ndarray:
    """The sound played faster or slower by a shift's ratio, as a tape does: what a shift with the
    formants moved should sound like at each moment, only longer or shorter."""
    frames = int(round(audio.shape[1] / 2 ** (shift / 12)))
    return signal.resample(audio.astype(np.float64), frames, axis=1)


def varispeed_distance(candidate: np.ndarray, original: np.ndarray, shift: int, top: float = 10_000.0) -> float:
    """How far a shift's spectrum is from varispeed's at the same moment of the source, in dB: the
    mean absolute difference of their 4096-point log spectra below `top`, each frame matched in
    level, over the bins within 40 dB of the frame's peak, varispeed's frames 10 ms apart and the
    candidate's as far apart as the ratio makes them, so each pair hears the same moment. Lower is
    closer; flanging, warble and smearing raise it. Formants kept raise it too, by design."""
    n, ratio = 4096, 2 ** (shift / 12)

    def frames(audio, hop):
        mono = audio.mean(axis=0)
        starts = (np.arange(int((len(mono) - n) // hop)) * hop).astype(int)
        window = np.hanning(n)
        return np.array([np.abs(np.fft.rfft(mono[at : at + n] * window)) ** 2 for at in starts])

    o = frames(varispeed(original, shift), 480.0)
    c = frames(candidate, 480.0 * ratio)
    m = min(len(o), len(c))
    band = slice(1, int(top / RATE * n))
    o, c = o[:m, band], c[:m, band]
    lo, lc = 10 * np.log10(o + 1e-12), 10 * np.log10(c + 1e-12)
    peak = lo.max(axis=1, keepdims=True)
    keep = (lo > peak - 40) & (peak > lo.max() - 40)
    gain = 10 * np.log10(o.sum(axis=1, keepdims=True) / (c.sum(axis=1, keepdims=True) + 1e-12) + 1e-12)
    return float(np.abs(lc + gain - lo)[keep].mean())


# Bands for the formant indicators: Gaussian, a third of an octave or 400 Hz wide, whichever is
# wider, from 150 Hz to 8 kHz, so each holds a few harmonics of a voice.
def formant_bands(n: int = 4096) -> np.ndarray:
    freqs = np.fft.rfftfreq(n, 1 / RATE)
    centres, f = [], 150.0
    while f < 8000:
        centres.append(f)
        f += max(200.0, f / 6)
    return np.array([np.exp(-0.5 * ((freqs - c) / (max(400.0, c / 3) / 2.355)) ** 2) for c in centres])


def band_levels(audio: np.ndarray, hop: int, n: int = 4096) -> np.ndarray:
    mono = audio.mean(axis=0) if audio.ndim == 2 else audio
    window = np.hanning(n)
    power = np.array([np.abs(np.fft.rfft(mono[at : at + n] * window)) ** 2
                      for at in range(0, len(mono) - n, hop)])
    return 10 * np.log10(power @ formant_bands(n).T + 1e-20)


def formant_distance(candidate: np.ndarray, original: np.ndarray) -> float:
    """How far a shift's band levels are from the original's at the same moment, in dB: the
    formants kept, they should match. Each frame's bands level-matched by their median difference,
    on frames within 30 dB of the loudest; lower is closer."""
    c, o = band_levels(candidate, 1024), band_levels(original, 1024)
    m = min(len(c), len(o))
    c, o = c[:m], o[:m]
    loud = o.max(axis=1) > o.max() - 30
    d = c - o
    d -= np.median(d, axis=1, keepdims=True)
    return float(np.abs(d[loud]).mean())


def flutter(candidate: np.ndarray, original: np.ndarray) -> float:
    """How much a shift's band levels flutter against the original's from one 5 ms frame to the
    next, in dB: their difference less its own 100 ms moving average, on loud bands of loud frames.
    A gain that jumps between windows, as a pitch guess flipping makes it, raises it."""
    c, o = band_levels(candidate, 256), band_levels(original, 256)
    m = min(len(c), len(o))
    c, o = c[:m], o[:m]
    d = c - o
    k = 19
    smooth = np.array([np.convolve(d[:, b], np.ones(k) / k, mode="same") for b in range(d.shape[1])]).T
    loud = (o > o.max() - 50) & (o > o.max(axis=1, keepdims=True) - 35)
    loud[:k], loud[-k:] = False, False
    return float(np.abs(d - smooth)[loud].mean())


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


def build(out: Path, use_live: bool, round_number: int = 1) -> None:
    shift_round = round_number == 2
    formant_round = round_number == 6
    all_cases = {1: cases, 2: shift_cases, 3: live_cases, 4: live_cases_round4,
                 5: live_cases_round5, 6: formant_cases}[round_number]()
    original = {key: read(source_file(key))[0] for key in SOURCES}
    results = []
    missing = []
    # A case heard twice is rendered and matched once, its renders written under each hearing's
    # letters.
    made = {}
    if (out / "cases").exists():
        shutil.rmtree(out / "cases")
    for number, case in enumerate(all_cases, 1):
        folder_name = f"{number:02d}-{case.id.replace('~', '-take')}"
        folder = out / "cases" / folder_name
        dry = original[case.source]
        if case.base in made:
            rendered, level, target = made[case.base]
            write_case(folder, case, dry, rendered, level, target)
            case.folder, case.target = folder_name, target
            continue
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
                "case": case.base, "stretcher": stretcher, "name": STRETCHERS[stretcher],
                "start ms": start / RATE * 1000,
                "length error %": (case.speed / speed_found - 1) * 100,
                "fit": corr,
            }
            if SOURCES[case.source][2]:
                row["pitch error cents"] = pitch_offset(aligned, dry, case.shift * 100.0)
                if shift_round:
                    row["varispeed distance dB"] = varispeed_distance(aligned, dry, case.shift)
                if formant_round:
                    row["formant distance dB"] = formant_distance(aligned, dry)
                    row["flutter dB"] = flutter(aligned, dry)
            else:
                hits = onsets(dry)
                row["rise ms"] = rise_time(aligned, hits / case.speed)
                row["rise ms original"] = rise_time(dry, hits)
                row["flux crest vs original"] = flux_crest(aligned, len(hits)) / flux_crest(dry, len(hits))
            results.append(row)
            print(f"{case.base:16} {stretcher:18} start {row['start ms']:7.1f} ms  length {row['length error %']:+5.2f} %  fit {corr:.2f}")
        # Loudness-matched: the same LUFS for all, as loud as keeps every peak under -1 dBFS.
        level = {key: loudness(audio) for key, audio in rendered.items()}
        level["original"] = loudness(dry)
        everything = {**rendered, "original": dry}
        target = -16.0
        for key, audio in everything.items():
            peak_after = 20 * np.log10(np.abs(audio).max() + 1e-12) + target - level[key]
            if peak_after > -1.0:
                target -= peak_after + 1.0
        made[case.base] = (rendered, level, target)
        write_case(folder, case, dry, rendered, level, target)
        case.folder, case.target = folder_name, target
    metrics = {1: "metrics.json", 2: "metrics-shift.json", 3: "metrics-live.json",
               4: "metrics-live-round4.json", 5: "metrics-live-round5.json", 6: "metrics-formant.json"}[round_number]
    (WORK / metrics).write_text(json.dumps(results, indent=1))
    if round_number in (5, 6):
        (out / "metrics.json").write_text(json.dumps(results, indent=1))
    write_html(out, all_cases, round_number)
    if round_number in (3, 4, 5):
        write_readme_live(out, all_cases, results, missing, round_number)
    elif formant_round:
        write_readme_formant(out, all_cases, results, missing)
    else:
        write_readme(out, all_cases, results, missing, shift_round)
    print(f"wrote {len(all_cases)} cases to {out}")
    if missing:
        print(f"{len(missing)} renders missing; see README.md", file=sys.stderr)


def write_case(folder: Path, case: Case, dry: np.ndarray, rendered: dict, level: dict, target: float) -> None:
    """One hearing of a case: its candidates under letters shuffled by the hearing, at the
    loudness matched for the case, and the original."""
    letters = list(rendered)
    random.Random(f"stretch-compare {case.id} {','.join(sorted(letters))}").shuffle(letters)
    key_of = {}
    for index, stretcher in enumerate(letters):
        letter = "ABCDEFGH"[index]
        key_of[letter] = stretcher
        write(folder / f"{letter}.wav", rendered[stretcher] * 10 ** ((target - level[stretcher]) / 20), bits=24)
    write(folder / "original.wav", dry * 10 ** ((target - level["original"]) / 20), bits=24)
    case.letters = key_of


def write_html(out: Path, all_cases: list[Case], round_number: int = 1) -> None:
    twice = round_number in (2, 3, 4, 5, 6)
    data = [
        {
            "id": c.id, "folder": c.folder, "title": c.title, "source": c.source,
            "group": "moderate" if c.moderate else "extreme", "kind": c.kind,
            "letters": sorted(c.letters),
            **({"base": c.base, "take": c.take, "formant": c.formant} if twice else {}),
        }
        for c in all_cases
    ]
    key = {c.id: {letter: STRETCHERS[s] for letter, s in c.letters.items()} for c in all_cases}
    hidden = base64.b64encode(json.dumps(key).encode()).decode()
    set_id = hashlib.sha256(json.dumps([data, key], sort_keys=True).encode()).hexdigest()[:12]
    page = (HERE / "stretch_blind.html").read_text()
    heading = {1: "Stretch and shift, blind", 2: "Shift, blind: round 2",
               3: "Live stretch, blind: round 3", 4: "Live stretch, longer: round 4",
               5: "Live spectral stretch: round 5", 6: "Shift, formants kept: round 6"}[round_number]
    page = page.replace("__CASES__", json.dumps(data)).replace("__KEY__", hidden).replace("__SET__", set_id)
    page = page.replace("__HEADING__", heading)
    (out / "blind.html").write_text(page)


def write_readme(out: Path, all_cases: list[Case], results: list[dict], missing: list[str],
                 shift_round: bool = False) -> None:
    if shift_round:
        write_readme_shift(out, all_cases, results, missing)
        return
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


def write_readme_shift(out: Path, all_cases: list[Case], results: list[dict], missing: list[str]) -> None:
    lines = [
        "# Shift: a blind comparison, round 2 (#284, decision 508)",
        "",
        "Open `blind.html` in a browser and listen before reading further: the tables below name",
        "the shifters. Each case has the original and its candidates under shuffled letters, and each",
        "case comes twice, the second time later, in another order and under other letters, so each",
        "candidate gets two ratings. Rate each 1 to 5 on the scale the page gives, note what you",
        "hear, then **Reveal** for the key and the means, and **Export** to copy the results as JSON.",
        "Answers stay in the browser's localStorage for this page. About 30 minutes.",
        "",
        "Made by `cd tools/compare && uv run stretch_compare.py --round 2`. Every file is 48 kHz",
        "24-bit, lined up with the original's start, cut to its length with a 10 ms fade, and matched",
        "to the same integrated loudness (BS.1770) per case, so louder doesn't win.",
        "",
        "## The hearings",
        "",
        "| # | Case | Hearing | Loudness |",
        "|---|---|---|---|",
    ]
    for number, c in enumerate(all_cases, 1):
        lines.append(f"| {number:02d} | {c.title} | {c.take} | {c.target:.1f} LUFS |")
    lines += [
        "",
        "Sources, from Live 12's Core Library: " + "; ".join(f"`{k}` {v[0]}" for k, v in SOURCES.items()
                                                            if k != "drums") + ".",
        "",
        "## The shifters (spoilers)",
        "",
        "- **vimtracker High (stretch and resample)**: `:shift` as it renders now (decision 508): the",
        "  sound stretched at its pitch by Signalsmith Stretch to as many times as long as the shift",
        "  multiplies its pitch, at High (120 ms windows 15 ms apart), then resampled back to its",
        "  length by rubato's 256-tap sinc. Formants kept by moving them the other way in the stretch.",
        "- **vimtracker High, round 1 (Signalsmith transpose)**: `:shift` as round 1 rated it, the",
        "  regression anchor: Signalsmith's own transpose, with its formant compensation when kept.",
        "- **Rubber Band R3**: `rubberband -3 -t 1 -p <semitones>`, `--formant` where formants are kept.",
        "- **Live Complex Pro** (and **Texture** for the pad): Ableton Live 12 warping the clip,",
        "  `Transpose` set, through the harness's bridge. Complex Pro's Formants and Envelope aren't",
        "  reachable from Live's Object Model, so they're Live's defaults (Formants 100 %, Envelope",
        "  128) in every case: it keeps the formants whether the case does or not.",
        "",
        "## Objective indicators (not verdicts)",
        "",
        "- **Pitch**: the shift that best lines up the whitened long-term spectra, against the one",
        "  asked for, in cents, 5-cent steps.",
        "- **Varispeed distance**: the mean absolute difference, in dB, between the candidate's",
        "  4096-point log spectrum and the original played faster or slower by the shift's ratio, at",
        "  the same moment of the source, each frame level-matched, over the bins within 40 dB of the",
        "  frame's peak, below 10 kHz. A shift with its formants moved should sound like varispeed",
        "  moment by moment, so lower is closer; flanging, warble and smearing raise it. A shift",
        "  that keeps the formants is further by design, so compare those only with each other.",
        "",
        "| Case | Shifter | Length error | Pitch error | Varispeed distance | Fit |",
        "|---|---|---|---|---|---|",
    ]
    seen = []
    for c in all_cases:
        if c.base in seen:
            continue
        seen.append(c.base)
        for row in [r for r in results if r["case"] == c.base]:
            lines.append(f"| {c.title} | {row['name']} | {row['length error %']:+.2f} % | "
                         f"{row['pitch error cents']:+.0f} cents | {row['varispeed distance dB']:.2f} dB | {row['fit']:.2f} |")
    lines += ["", "## Summary of the indicators", "",
              "Means over the cases each shifter is in, formants moved and kept apart.", "",
              "| Shifter | Formants | Cases | Mean abs pitch error | Mean varispeed distance |", "|---|---|---|---|---|"]
    formant_of = {c.base: c.formant for c in all_cases}
    for stretcher, name in STRETCHERS.items():
        for formant in (False, True):
            rows = [r for r in results if r["stretcher"] == stretcher and formant_of[r["case"]] == formant]
            if rows:
                lines.append(f"| {name} | {'kept' if formant else 'moved'} | {len(rows)} | "
                             f"{np.mean([abs(r['pitch error cents']) for r in rows]):.0f} cents | "
                             f"{np.mean([r['varispeed distance dB'] for r in rows]):.2f} dB |")
    if missing:
        lines += ["", "## Missing renders", ""] + [f"- {m}" for m in missing]
    (out / "README.md").write_text("\n".join(lines) + "\n")


def write_readme_formant(out: Path, all_cases: list[Case], results: list[dict], missing: list[str]) -> None:
    lines = [
        "# Shift with formants kept: a blind comparison, round 6 (#1193, decision 517)",
        "",
        "Open `blind.html` in a browser and listen before reading further: the tables below name",
        "the shifters. Each case has the original and its candidates under shuffled letters, and each",
        "case comes twice, the second time later, in another order and under other letters, so each",
        "candidate gets two ratings. Rate each 1 to 5 on the scale the page gives, note what you",
        "hear, then **Reveal** for the key and the means, and **Export** to copy the results as JSON.",
        "Answers stay in the browser's localStorage for this page. About 15 minutes.",
        "",
        "Made by `cd tools/compare && uv run stretch_compare.py --round 6`. Every file is 48 kHz",
        "24-bit, lined up with the original's start, cut to its length with a 10 ms fade, and matched",
        "to the same integrated loudness (BS.1770) per case, so louder doesn't win.",
        "",
        "## The hearings",
        "",
        "| # | Case | Hearing | Loudness |",
        "|---|---|---|---|",
    ]
    for number, c in enumerate(all_cases, 1):
        lines.append(f"| {number:02d} | {c.title} | {c.take} | {c.target:.1f} LUFS |")
    lines += [
        "",
        "Sources, from Live 12's Core Library: " + "; ".join(f"`{k}` {SOURCES[k][0]}" for k in ("vocal", "voice2")) + ".",
        "",
        "## The shifters (spoilers)",
        "",
        "- **vimtracker High, the true envelope over the shift (decision 517)**: `:shift <n> formant`",
        "  as it renders now: stretched at its pitch and resampled, as with the formants moved",
        "  (decision 508), then an STFT stage (2048-point windows, 512 apart) multiplies each bin by",
        "  the original's true envelope (cepstrum cut at 1 ms) at the bin over the envelope where its",
        "  content came from, within 24 dB.",
        "- **vimtracker High, decision 508**: the anchor, `:shift <n> formant` before this round:",
        "  Signalsmith's formant factor, the reciprocal of the shift, inside the stretch, its envelope",
        "  a peak hold sized by its own pitch guess.",
        "- **Rubber Band R3**: `rubberband -3 -t 1 -p <semitones> --formant`.",
        "- **Live Complex Pro**: Ableton Live 12 warping the clip, `Transpose` set, through the",
        "  harness's bridge; Formants 100 % and Envelope 128, Live's defaults.",
        "",
        "## Objective indicators (not verdicts)",
        "",
        "- **Pitch**: the shift that best lines up the whitened long-term spectra, against the one",
        "  asked for, in cents, 5-cent steps.",
        "- **Formant distance**: the mean absolute difference, in dB, between the candidate's band",
        "  levels and the original's at the same moment, bands a third of an octave or 400 Hz wide",
        "  from 150 Hz to 8 kHz, each frame level-matched: the formants kept, lower is closer.",
        "- **Flutter**: how much that difference jumps from one 5 ms frame to the next against its",
        "  own 100 ms average, in dB: a gain that changes between windows raises it.",
        "",
        "| Case | Shifter | Length error | Pitch error | Formant distance | Flutter | Fit |",
        "|---|---|---|---|---|---|---|",
    ]
    seen = []
    for c in all_cases:
        if c.base in seen:
            continue
        seen.append(c.base)
        for row in [r for r in results if r["case"] == c.base]:
            lines.append(f"| {c.title} | {row['name']} | {row['length error %']:+.2f} % | "
                         f"{row['pitch error cents']:+.0f} cents | {row['formant distance dB']:.2f} dB | "
                         f"{row['flutter dB']:.2f} dB | {row['fit']:.2f} |")
    lines += ["", "## Summary of the indicators", "",
              "| Shifter | Cases | Mean abs pitch error | Mean formant distance | Mean flutter |",
              "|---|---|---|---|---|"]
    for stretcher, name in STRETCHERS.items():
        rows = [r for r in results if r["stretcher"] == stretcher]
        if rows:
            lines.append(f"| {name} | {len(rows)} | {np.mean([abs(r['pitch error cents']) for r in rows]):.0f} cents | "
                         f"{np.mean([r['formant distance dB'] for r in rows]):.2f} dB | "
                         f"{np.mean([r['flutter dB'] for r in rows]):.2f} dB |")
    if missing:
        lines += ["", "## Missing renders", ""] + [f"- {m}" for m in missing]
    (out / "README.md").write_text("\n".join(lines) + "\n")


def write_readme_live(out: Path, all_cases: list[Case], results: list[dict], missing: list[str],
                      round_number: int = 3) -> None:
    fourth = round_number == 4
    fifth = round_number == 5
    title = {3: "# The live stretcher: a blind comparison, round 3 (#285, decision 509)",
             4: "# The live stretcher lengthening: a blind comparison, round 4 (decision 510)",
             5: "# The Spectral warp: a blind comparison, round 5 (#290)"}[round_number]
    lines = [
        title,
        "",
        "Open `blind.html` in a browser and listen before reading further: the tables below name",
        "the stretchers. Each case has the original and its candidates under shuffled letters, and each",
        "case comes twice, the second time later, in another order and under other letters, so each",
        "candidate gets two ratings. Rate each 1 to 5 on the scale the page gives, note what you",
        "hear, then **Reveal** for the key and the means, and **Export** to copy the results as JSON.",
        f"Answers stay in the browser's localStorage for this page. About {30 if round_number == 3 else 20 if fourth else 25} minutes.",
        "",
        f"Made by `cd tools/compare && uv run stretch_compare.py --round {round_number}`. Every file is 48 kHz",
        "24-bit, lined up with the original's start, cut to its length with a 10 ms fade, and matched",
        "to the same integrated loudness (BS.1770) per case, so louder doesn't win.",
        "",
        "## The hearings",
        "",
        "| # | Case | Hearing | Loudness |",
        "|---|---|---|---|",
    ]
    for number, c in enumerate(all_cases, 1):
        lines.append(f"| {number:02d} | {c.title} | {c.take} | {c.target:.1f} LUFS |")
    lines += [
        "",
        "Sources, from Live 12's Core Library: `drums` Jazz Break 125 bpm; `bass` Reptile F 130 bpm (low synth line).",
        "",
        "## The stretchers (spoilers)",
        "",
        *(["- **vimtracker live, Spectral warp**: Signalsmith Stretch run per voice as the engine plays",
           "  (#290), at the library's default windows (120 ms, 30 ms apart), its pitch moved by",
           "  stretching at the sound's own pitch and reading the result back at the note's, as a",
           "  shift renders (decision 508); a transpose is the note on a one-shot, a speed is `Play`'s",
           "  `Tempo`, as for the `Stretch` warp. Rendered into `renders/spectral/`."] if fifth else []),
        "- **vimtracker live**: the `Stretch` warp as the engine plays it, the Deluge's time-domain",
        "  stretcher per voice (decision 509): a transpose is the note on a one-shot, a speed is",
        "  `Play`'s `Tempo` at a song tempo that much faster or slower than the sample's."
        + (" Lengthening, its grains are locked to the sample's onsets (decision 510)." if round_number >= 4 else ""),
        *(["- **vimtracker live, round 3**: the same as round 3 rated it, the Deluge's grains alone,",
           "  rendered at commit 50f142ff into `renders/round3-live/`, as the anchor."] if fourth else []),
        "- **vimtracker High**: the rendered stretch and shift at High (decisions 507 and 508),",
        "  formants moved, as `:stretch` and `:shift` render.",
        *(["- **Live Complex Pro** (synth line): Ableton Live 12 warping the clip through the harness's",
            "  bridge, at its defaults; it keeps the formants."] if fifth else
          ["- **Live Beats** (drums) and **Complex Pro** (synth line): Ableton Live 12 warping the clip",
           "  through the harness's bridge, at their defaults; Complex Pro keeps the formants."]),
        "- **Rubber Band R2 (crisp 6, percussive)**: `rubberband -2 -c 6 --detector-perc`, drums only.",
        "",
        "## Objective indicators (not verdicts)",
        "",
        "Length error, pitch error (synth line) and, for the drums, the median rise of the hits and",
        "the flux crest against the original's, as round 1's README explains them.",
        "",
        "| Case | Stretcher | Length error | Pitch error | Rise (original's) | Flux crest | Fit |",
        "|---|---|---|---|---|---|---|",
    ]
    seen = []
    for c in all_cases:
        if c.base in seen:
            continue
        seen.append(c.base)
        for row in [r for r in results if r["case"] == c.base]:
            pitch = f"{row['pitch error cents']:+.0f} cents" if "pitch error cents" in row else "-"
            rise = f"{row['rise ms']:.2f} ms ({row['rise ms original']:.2f})" if "rise ms" in row else "-"
            crest = f"{row['flux crest vs original']:.2f}" if "flux crest vs original" in row else "-"
            lines.append(f"| {c.title} | {row['name']} | {row['length error %']:+.2f} % | {pitch} | {rise} | "
                         f"{crest} | {row['fit']:.2f} |")
    if missing:
        lines += ["", "## Missing renders", ""] + [f"- {m}" for m in missing]
    (out / "README.md").write_text("\n".join(lines) + "\n")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--out", type=Path, help="where the set goes (default by round)")
    parser.add_argument("--no-live", action="store_true", help="leave Live's warp modes out")
    parser.add_argument("--round", type=int, choices=(1, 2, 3, 4, 5, 6), default=1,
                        help="1: stretches and shifts against the references; 2: shifts, each heard twice; "
                             "3: the live stretcher, each heard twice; 4: the live stretcher lengthening, "
                             "against round 3's; 5: the Spectral warp against Stretch and High; "
                             "6: shifts keeping the formants, against decision 508's")
    parser.add_argument("--round1", type=Path, help="round 1's shift renders, for round 2's anchor")
    parser.add_argument("--anchor-508", type=Path, help="decision 508's renders, for round 6's anchor")
    args = parser.parse_args()
    sys.path.insert(0, str(HERE))
    default = {1: DEFAULT_OUT, 2: DEFAULT_OUT_SHIFT, 3: DEFAULT_OUT_LIVE, 4: DEFAULT_OUT_LIVE4,
               5: DEFAULT_OUT_LIVE5, 6: DEFAULT_OUT_FORMANT}[args.round]
    out = (args.out or default).expanduser()
    global LIVE_RENDERS, ROUND3_LIVE, SPECTRAL_RENDERS
    if args.round in (4, 5):
        # Kept with the set, so the renders rated stay beside the ratings.
        LIVE_RENDERS = out / "renders" / "live"
        SPECTRAL_RENDERS = out / "renders" / "spectral"
        STRETCHERS["ours-live"] = "vimtracker live, grains locked to onsets (decision 510)"
    ROUND3_LIVE = out / "renders" / "round3-live"
    global ROUND1, ANCHOR_508, OURS_RENDERS
    ROUND1 = (args.round1 or out / "renders" / "round1").expanduser()
    ANCHOR_508 = (args.anchor_508 or out / "renders" / "anchor-508").expanduser()
    if args.round == 6:
        # Kept with the set, so the renders rated stay beside the ratings.
        OURS_RENDERS = out / "renders" / "ours"
    out.mkdir(parents=True, exist_ok=True)
    build(out, not args.no_live, args.round)


if __name__ == "__main__":
    main()
