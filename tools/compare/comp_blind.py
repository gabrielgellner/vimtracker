"""A blind listening test of Comp's analog types against the Arturia compressors each is fitted to
(#338): a drum loop, a low synth line and a vocal from Live's Core Library through `VCA` and Comp
VCA-65, `FET` and Comp FET-76, `Diode` and Comp DIODE-609, and `Tube` and Comp TUBE-STA, at the
same settings, set against each other as `comp_types_specs.py` sets them.

    uv run comp_blind.py                     # about 3 minutes; writes the set below
    uv run comp_blind.py --out somewhere/

It writes `~/Music/vimtracker/listening/comp-types/`: `blind.html`, `README.md` and
`cases/<case>/`, each with the dry source and the two compressed under shuffled letters, all
matched to the same integrated loudness (BS.1770), so louder doesn't win. Twelve cases, each source
through each type, each heard twice, the second time later, in another order and under other
letters: 48 ratings, about 20 minutes. The page is `stretch_blind.html`'s, written from
`comp_blind.html`: a 1 to 5 rating and a note for each letter, kept in the browser, with Reveal,
which names the letters and tables the means per compressor, by type and by source, and Export,
which copies the answers as JSON. Renders are kept in `out/comp-blind/`.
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
import spec as specs
from comp_types_specs import DIODE, FET, TUBE, VCA, attack_ms, both, threshold_db
from stretch_compare import LIBRARY, RATE, loudness, read, to_rate, write

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
WORK = HERE / "out" / "comp-blind"
DEFAULT_OUT = Path.home() / "Music" / "vimtracker" / "listening" / "comp-types"
PLUGINS = "/Library/Audio/Plug-Ins/VST3"

# The sources: key, label, `live:` path, and how many seconds of it to play.
SOURCES = {
    "drums": ("Jazz Break 125 bpm, a drum bus", "live:Samples/Loops/Drums/Full/Jazz Break 125 bpm.aif", 10.0),
    "bass": ("Reptile F 130 bpm, a low synth line", "live:Samples/Loops/Tonal/Synth/Reptile F 130 bpm.wav", 10.0),
    "vocal": ("Vocal Demo Make You Mine, a vocal", "live:Samples/Loops/Tonal/Vocal/Vocal Demo Make You Mine.aif", 10.0),
}
# How far under each source's peak the threshold sits, so each type works a few dB on it.
UNDER_PEAK_DB = 18.0


def source(key: str) -> np.ndarray:
    path = WORK / "sources" / f"{key}.wav"
    if not path.exists():
        _, stored, seconds = SOURCES[key]
        audio, rate = read(LIBRARY / stored.removeprefix("live:"))
        audio = to_rate(audio, rate)[:, : int(seconds * RATE)].copy()
        fade = int(0.01 * RATE)
        audio[:, -fade:] *= np.linspace(1.0, 0.0, fade, dtype=np.float32)
        write(path, audio)
    return read(path)[0]


def settings(kind: str, threshold: int) -> tuple[dict, str, dict]:
    """Our settings, the reference plugin and its parameters, for a type at a threshold."""
    thr = threshold_db(threshold)
    common = {"threshold": threshold, "mix": 0xFF, "auto": "Off"}
    if kind == "VCA":
        return ({**common, "type": "VCA", "ratio": 0x65, "vcaattack": 0x56, "vcarelease": 0x5B}, "Comp VCA-65",
                {**VCA, "threshold": thr, "compression": 0.5, "attack_time": 0.5, "release_time": 0.5})
    if kind == "FET":
        return ({**common, "type": "FET", "fetratio": "4:1", "fetattack": 3, "fetrelease": 3}, "Comp FET-76",
                {**FET, "ratio": "4", "attack": 4.0, "release": 4.0, "input_gain_db": -thr - 48.0, "output_gain_db": thr})
    if kind == "Diode":
        return ({**common, "type": "Diode", "dioderatio": "4:1", "attack": 0xA0, "dioderelease": "A1"}, "Comp DIODE-609",
                {**DIODE, **both(comp_threshold_db=thr, comp_ratio="4:1", comp_attack_ms=round(attack_ms(0xA0), 3), comp_recovery="a1")})
    return ({**common, "type": "Tube", "tuberecovery": "Single", "tubetime": 1}, "Comp TUBE-STA",
            {**TUBE, "recovery_mode": "Single", "recovery_time": 4.0, "input_gain_db": -thr, "output_gain_db": 48.0 + thr})


def toml_value(value) -> str:
    if isinstance(value, str):
        return f'"{value}"'
    if isinstance(value, bool):
        return "true" if value else "false"
    return repr(value)


def render_pair(key: str, kind: str, threshold: int) -> tuple[np.ndarray, np.ndarray]:
    """Ours and the reference, through the harness's own two paths: `vimtracker probe` and
    `render_reference.py`, from one spec."""
    folder = WORK / "specs"
    folder.mkdir(parents=True, exist_ok=True)
    wav = folder / f"{key}.wav"
    if not wav.exists():
        write(wav, source(key))
    ours, plugin, parameters = settings(kind, threshold)
    name = f"{key}-{kind.lower()}"
    lines = ["rate = 48000", "", "[input]", 'signal = "file"', f'path = "{wav.name}"', "", "[ours]",
             'effects = ["comp"]', "", "[ours.settings]"]
    lines += [f"1.comp.{k} = {toml_value(v)}" for k, v in ours.items()]
    lines += ["", "[reference]", f'plugin = "{PLUGINS}/{plugin}.vst3"', "buffer_size = 512", "", "[reference.parameters]"]
    lines += [f"{k} = {toml_value(v)}" for k, v in parameters.items()]
    spec_path = folder / f"{name}.toml"
    spec_path.write_text("\n".join(lines) + "\n")
    ours_wav, theirs_wav = WORK / "renders" / f"{name}-ours.wav", WORK / "renders" / f"{name}-ref.wav"
    ours_wav.parent.mkdir(parents=True, exist_ok=True)
    binary = ROOT / "target" / "release" / "vimtracker"
    result = subprocess.run([str(binary), "probe", str(spec_path), str(ours_wav)], capture_output=True, text=True)
    if result.returncode != 0:
        raise SystemExit(result.stderr.strip() or "probe failed")
    spec = specs.read(spec_path)
    theirs = render_reference.render(spec, None)
    write(theirs_wav, theirs)
    return read(ours_wav)[0], theirs


def build(out: Path) -> None:
    cases = []
    renders = {}
    for key in SOURCES:
        dry = source(key)
        peak = 20 * np.log10(np.abs(dry).max())
        threshold = int(round((peak - UNDER_PEAK_DB + 60.0) / 60.0 * 255.0))
        for kind in ["VCA", "FET", "Diode", "Tube"]:
            print(f"rendering {key} through {kind} at {threshold_db(threshold):.1f} dB")
            renders[(key, kind)] = render_pair(key, kind, threshold)
            for take in (1, 2):
                cases.append({"base": f"{key}-{kind.lower()}", "source": key, "kind": kind, "take": take,
                              "threshold": round(threshold_db(threshold), 1)})
    # The first hearings in one order, then the second in another.
    rng = random.Random("comp-types listening")
    firsts = [c for c in cases if c["take"] == 1]
    seconds = [c for c in cases if c["take"] == 2]
    rng.shuffle(firsts)
    rng.shuffle(seconds)
    ordered = firsts + seconds
    key = {}
    for number, case in enumerate(ordered, 1):
        case["id"] = f"{number:02d}-{case['base']}-{case['take']}"
        case["folder"] = case["id"]
        dry = source(case["source"])
        ours, theirs = renders[(case["source"], case["kind"])]
        frames = min(dry.shape[1], ours.shape[1], theirs.shape[1])
        sides = {"ours": ours[:, :frames], "reference": theirs[:, :frames]}
        target = loudness(dry[:, :frames])
        letters = ["ours", "reference"]
        random.Random(case["id"]).shuffle(letters)
        folder = out / "cases" / case["folder"]
        case["letters"] = []
        key[case["id"]] = {}
        case["levels"] = {}
        for index, who in enumerate(letters):
            letter = "AB"[index]
            audio = sides[who] * 10 ** ((target - loudness(sides[who])) / 20)
            write(folder / f"{letter}.wav", audio, bits=24)
            case["letters"].append(letter)
            key[case["id"]][letter] = f"{'vimtracker ' + case['kind'] if who == 'ours' else settings(case['kind'], 0)[1]}"
            case["levels"][who] = round(loudness(sides[who]) - loudness(dry[:, :frames]), 2)
        write(folder / "original.wav", dry[:, :frames], bits=24)
        case["title"] = f"{SOURCES[case['source']][0]}, {case['kind']}"
    write_html(out, ordered, key)
    write_readme(out, ordered)


def write_html(out: Path, cases: list[dict], key: dict) -> None:
    data = [{k: c[k] for k in ("id", "folder", "title", "source", "kind", "base", "take", "letters")} for c in cases]
    hidden = base64.b64encode(json.dumps(key).encode()).decode()
    set_id = hashlib.sha256(json.dumps([data, key], sort_keys=True).encode()).hexdigest()[:12]
    page = (HERE / "comp_blind.html").read_text()
    page = page.replace("__CASES__", json.dumps(data)).replace("__KEY__", hidden).replace("__SET__", set_id)
    (out / "blind.html").write_text(page)


def write_readme(out: Path, cases: list[dict]) -> None:
    firsts = [c for c in cases if c["take"] == 1]
    lines = [
        "# Comp's analog types, blind (#338)",
        "",
        "Made by `cd tools/compare && uv run comp_blind.py`. Open `blind.html` in a browser: each case is",
        "the dry source, then two compressed versions under letters, one ours and one the Arturia model",
        "ours is fitted to, at the same settings and matched to the dry source's integrated loudness",
        "(BS.1770), so neither wins by being louder. Rate each 1 to 5 as a compressed sound, add notes,",
        "then Reveal and Export. Twelve cases, each heard twice, the second time later and under other",
        "letters: about 20 minutes.",
        "",
        "Settings, ours against the reference's:",
        "",
        "- `VCA` at 4:1 with both knobs at their middles, about 17 dB/ms and 550 dB/s, against Comp",
        "  VCA-65's Compression, Attack and Release at 0.5.",
        "- `FET` at 4:1 with both knobs on 4, against Comp FET-76 at 4 with its input and output set so",
        "  its fixed threshold falls on ours.",
        "- `Diode` at 4:1, a 7.7 ms attack and `A1`, against Comp DIODE-609 the same, its limiter off.",
        "- `Tube` on `Single` and 3.3 s, against Comp TUBE-STA on Single and 4, input and output set",
        "  as the FET's.",
        "",
        f"Each threshold is {UNDER_PEAK_DB:.0f} dB under its source's peak. What each side took, in LU against the",
        "dry source, before matching:",
        "",
        "| Case | Threshold | Ours | Reference |",
        "|---|---|---|---|",
    ]
    for c in sorted(firsts, key=lambda c: c["base"]):
        lines.append(f"| {c['title']} | {c['threshold']} dB | {c['levels']['ours']:+.2f} | {c['levels']['reference']:+.2f} |")
    lines += ["", "Sources, from Live 12's Core Library: " + "; ".join(f"`{k}` {v[0]} ({v[1]}), its first {v[2]:.0f} s"
                                                                   for k, v in SOURCES.items()) + "."]
    (out / "README.md").write_text("\n".join(lines) + "\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--out", type=Path, default=DEFAULT_OUT)
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    build(args.out)
    print("wrote", args.out / "blind.html")
