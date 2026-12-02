"""Write the specs for Comp's analog types against the Arturia compressors they're fitted to
(#338): `specs/comp-{vca,fet,diode,tube}-{static,attack,release,harmonics}.toml`.

Each type's settings are set against its reference's knobs by what was measured, so a case
compares like with like:

- `VCA` against Comp VCA-65: its `Ratio` against `compression`, whose slope past the over-easy
  knee measures 1.38, 1.88, 2.52, 4.0, 7.8 and about 200 to 1 at 0.1, 0.2, 0.3, 0.5, 0.75 and 1;
  its attack and release rates in dB/ms and dB/s against `attack_time` and `release_time`, each
  place's rate as fitted to Comp VCA-65's bursts there.
- `FET` against Comp FET-76: its `Threshold` against `input_gain_db`, the threshold inside it
  falling on what comes in at minus the input less 48 dB, with `output_gain_db` bringing the
  level back by as much; its seven attacks and releases are the knobs' 7 to 1; `SC Time Warp`
  stays at the 0.5 it loads at, where the side-chain is neither ahead nor behind.
- `Diode` against Comp DIODE-609, both channels alike and its limiter off: thresholds and
  attacks in the same dB and ms, its ratios and recoveries by name.
- `Tube` against Comp TUBE-STA: `Threshold` against `input_gain_db`, the threshold inside it at
  0 dBFS, with `output_gain_db` at 48 dB less it, unity under it; its recovery switch and time knob
  by name and number.

    uv run comp_types_specs.py          # writes the 16 specs
    uv run run.py --suite comp-vca      # and so on for fet, diode and tube
"""

from pathlib import Path

SPECS = Path(__file__).parent / "specs"
HEADER = "# Written by comp_types_specs.py; change it there.\n"
PLUGINS = "/Library/Audio/Plug-Ins/VST3"


def threshold_db(value: int) -> float:
    return value / 255.0 * 60.0 - 60.0


def toml_value(value) -> str:
    if isinstance(value, bool):
        return "true" if value else "false"
    if isinstance(value, str):
        return f'"{value}"'
    if isinstance(value, float):
        return repr(round(value, 4))
    return str(value)


def inline(table: dict) -> str:
    return "{ " + ", ".join(f"{key} = {toml_value(value)}" for key, value in table.items()) + " }"


def ours_value(value) -> str:
    return f"0x{value:02X}" if isinstance(value, int) and not isinstance(value, bool) else toml_value(value)


def write(name: str, *, about: str, title: str, kind: str, input: dict, ours: dict, plugin: str,
          reference: dict, cases: list[dict]) -> None:
    lines = [HEADER, "rate = 48000", "", "[input]"]
    lines += [f"{key} = {toml_value(value)}" for key, value in input.items()]
    lines += ["", "[ours]", 'effects = ["comp"]', "", "[ours.settings]"]
    lines += [f"1.comp.{key} = {ours_value(value)}" for key, value in ours.items()]
    lines += ["", "[reference]", f'plugin = "{PLUGINS}/{plugin}.vst3"', "buffer_size = 512", "",
              "[reference.parameters]"]
    lines += [f"{key} = {toml_value(value)}" for key, value in reference.items()]
    lines += ["", "[report]", f'kind = "{kind}"', f'title = "{title}"', 'about = """', about.strip(), '"""']
    for case in cases:
        lines += ["", "[[cases]]", f'name = "{case["name"]}"']
        if case.get("ours"):
            lines.append("ours = { " + ", ".join(f"1.comp.{k} = {ours_value(v)}" for k, v in case["ours"].items()) + " }")
        if case.get("reference"):
            lines.append(f"reference = {inline(case['reference'])}")
        if case.get("input"):
            lines.append(f"input = {inline(case['input'])}")
    (SPECS / f"{name}.toml").write_text("\n".join(lines) + "\n")
    print("wrote", name)


def steps(frm=-60.0, to=6.0, step=1.0, hold=0.3, frequency=1000.0):
    return dict(signal="steps", frequency=frequency, **{"from": frm}, to=to, step=step, hold=hold)


def burst(rest, level, on=0.5, after=2.0, before=0.5):
    return dict(signal="burst", frequency=1000.0, rest=rest, level=level, before=before, on=on, after=after)


def harmonic_cases():
    return [{"name": "50Hz", "input": {"frequency": 50.0}}, {"name": "100Hz", "input": {"frequency": 100.0}},
            {"name": "1kHz", "input": {"frequency": 1000.0}}]


# --- VCA ---------------------------------------------------------------------------------------
VCA = dict(auto_att_rel=False, output_gain_db=0.0, mix=100.0, limit_level_db=12.0)
# Comp VCA-65's compression against our ratio, each by the slope it measures.
VCA_RATIOS = [(0.25, 0x3F, "2.1"), (0.5, 0x65, "4"), (0.75, 0x99, "7.8"), (1.0, 0xFF, "inf")]
# Its attack and release knobs against our rates, each place's fitted rate.
VCA_ATTACKS = [(0.0, 0x0D, "64 dB/ms"), (0.25, 0x26, "41 dB/ms"), (0.5, 0x56, "17 dB/ms"),
               (0.75, 0x82, "7.6 dB/ms"), (0.9, 0xA8, "3.8 dB/ms"), (1.0, 0xFA, "0.87 dB/ms")]
VCA_RELEASES = [(0.0, 0x1F, "2000 dB/s"), (0.2, 0x39, "1170 dB/s"), (0.4, 0x50, "710 dB/s"),
                (0.5, 0x5B, "550 dB/s"), (0.6, 0x67, "430 dB/s"), (0.8, 0x88, "210 dB/s"),
                (0.9, 0xA6, "110 dB/s"), (1.0, 0xFA, "18 dB/s")]


def vca():
    common = dict(type="VCA", mix=0xFF, auto="Off")
    write("comp-vca-static", kind="static", title="VCA compressor static curve against Comp VCA-65",
          about="""
Comp's VCA type in a track's first slot against Arturia's Comp VCA-65, a model of the dbx 165A, by \
its static curve: a 1 kHz sine stepped from -60 to +6 dBFS a decibel at a time, each level held \
0.3 s, both at a -40 dB threshold, so the whole over-easy knee shows. Our ratio is set to the \
slope Comp VCA-65's Compression knob measures past its knee at a quarter, a half, three quarters \
and all of its turn.
""", input=steps(), ours=dict(common, threshold=0x55, vcaattack=0x56, vcarelease=0x5B),
          plugin="Comp VCA-65", reference=dict(VCA, threshold=-40.0, attack_time=0.5, release_time=0.5),
          cases=[{"name": f"ratio-{label}", "ours": {"ratio": ours}, "reference": {"compression": c}}
                 for c, ours, label in VCA_RATIOS])
    write("comp-vca-attack", kind="timing", title="VCA compressor attack against Comp VCA-65", about="""
Comp's VCA type against Comp VCA-65 by a 1 kHz burst from -40 dBFS to 0 dBFS for half a second, \
at a -30 dB threshold and about 7.8:1, at six places on Comp VCA-65's attack knob, ours at the \
rate fitted there. A 165A's attack is a rate, so it takes longer to turn down further.
""", input=burst(-40.0, 0.0), ours=dict(common, threshold=0x80, ratio=0x99, vcarelease=0x5B),
          plugin="Comp VCA-65", reference=dict(VCA, threshold=-29.88, compression=0.75, release_time=0.5),
          cases=[{"name": f"attack-{k}", "ours": {"vcaattack": ours}, "reference": {"attack_time": k}}
                 for k, ours, _ in VCA_ATTACKS]
          + [{"name": f"attack-{k}-small", "ours": {"vcaattack": ours}, "reference": {"attack_time": k},
              "input": {"level": -20.0}} for k, ours, _ in VCA_ATTACKS[::2]])
    write("comp-vca-release", kind="timing", title="VCA compressor release against Comp VCA-65", about="""
Comp's VCA type against Comp VCA-65 by a 1 kHz burst from -40 dBFS to 0 dBFS, half a second and \
50 ms, at eight places on Comp VCA-65's release knob, ours at the rate fitted there: a straight \
line in dB, so 63% and 90% are as far apart as the dB between them.
""", input=burst(-40.0, 0.0, after=3.0), ours=dict(common, threshold=0x80, ratio=0x99, vcaattack=0x56),
          plugin="Comp VCA-65", reference=dict(VCA, threshold=-29.88, compression=0.75, attack_time=0.5),
          cases=[{"name": f"release-{k}", "ours": {"vcarelease": ours}, "reference": {"release_time": k}}
                 for k, ours, _ in VCA_RELEASES]
          + [{"name": f"release-{k}-short", "ours": {"vcarelease": ours}, "reference": {"release_time": k},
              "input": {"on": 0.05}} for k, ours, _ in VCA_RELEASES[::3]])
    write("comp-vca-harmonics", kind="distortion", title="VCA compressor harmonics against Comp VCA-65",
          about="""
Comp's VCA type against Comp VCA-65 by the harmonics on a sine stepped from -30 to 0 dBFS, 6 dB a \
step, at 50 Hz, 100 Hz and 1 kHz, at a -30 dB threshold and 4:1 with both knobs at their middles. \
Comp VCA-65 adds nothing under its threshold; turning down, its RMS detector's ripple puts a 3rd \
harmonic on the bass.
""", input=steps(-30.0, 0.0, 6.0, 0.5, 100.0), ours=dict(common, threshold=0x80, ratio=0x65, vcaattack=0x56, vcarelease=0x5B),
          plugin="Comp VCA-65", reference=dict(VCA, threshold=-29.88, compression=0.5, attack_time=0.5, release_time=0.5),
          cases=harmonic_cases())


# --- FET ---------------------------------------------------------------------------------------
FET = dict(mix=100.0, input_output_link=False)
FET_RATIOS = ["4:1", "8:1", "12:1", "20:1", "All"]


def fet_staging(threshold: int) -> dict:
    inside = threshold_db(threshold)
    return dict(input_gain_db=-inside - 48.0, output_gain_db=inside)


def fet():
    common = dict(type="FET", mix=0xFF, auto="Off")
    staging = fet_staging(0x99)
    write("comp-fet-static", kind="static", title="FET compressor static curve against Comp FET-76", about="""
Comp's FET type against Arturia's Comp FET-76, a model of the UREI 1176LN, by its static curve at \
each ratio button and all of them in: a 1 kHz sine stepped from -60 to +6 dBFS. Comp FET-76's input \
is at -24 dB, which puts its fixed threshold at -24 dBFS, and its output at -24 dB brings the level \
back, as our Threshold at -24 dB does. Both knobs at 4.
""", input=steps(), ours=dict(common, threshold=0x99, fetattack=3, fetrelease=3), plugin="Comp FET-76",
          reference=dict(FET, attack=4.0, release=4.0, **staging),
          cases=[{"name": f"ratio-{r.replace(':1', '')}", "ours": {"fetratio": r}, "reference": {"ratio": r.replace(":1", "")}}
                 for r in FET_RATIOS])
    write("comp-fet-attack", kind="timing", title="FET compressor attack against Comp FET-76", about="""
Comp's FET type against Comp FET-76 by a 1 kHz burst from -40 to -10 dBFS, 14 dB over a -24 dB \
threshold at 4:1, at each of the attack knob's seven numbers, ours at the place named by how long \
Comp FET-76 takes there. The release at 4.
""", input=burst(-40.0, -10.0), ours=dict(common, threshold=0x99, fetratio="4:1", fetrelease=3),
          plugin="Comp FET-76", reference=dict(FET, ratio="4", release=4.0, **staging),
          cases=[{"name": f"attack-{7 - i}", "ours": {"fetattack": i}, "reference": {"attack": float(7 - i)}} for i in range(7)])
    write("comp-fet-release", kind="timing", title="FET compressor release against Comp FET-76", about="""
Comp's FET type against Comp FET-76 by a 1 kHz burst from -40 to -10 dBFS, half a second and 50 ms, \
at each of the release knob's seven numbers, at 4:1 with the attack at 4. A short burst lets go \
sooner than a long one on both; Comp FET-76's short burst lets go of most of it at once and then \
turns down again for 100 ms, which ours doesn't.
""", input=burst(-40.0, -10.0, after=3.0), ours=dict(common, threshold=0x99, fetratio="4:1", fetattack=3),
          plugin="Comp FET-76", reference=dict(FET, ratio="4", attack=4.0, **staging),
          cases=[{"name": f"release-{7 - i}", "ours": {"fetrelease": i}, "reference": {"release": float(7 - i)}} for i in range(7)]
          + [{"name": f"release-{7 - i}-short", "ours": {"fetrelease": i}, "reference": {"release": float(7 - i)},
              "input": {"on": 0.05}} for i in range(7)])
    write("comp-fet-harmonics", kind="distortion", title="FET compressor harmonics against Comp FET-76", about="""
Comp's FET type against Comp FET-76 by the harmonics on a sine stepped from -36 to 0 dBFS, 6 dB a \
step, at 50 Hz, 100 Hz and 1 kHz, at a -24 dB threshold and 4:1, both knobs at 4. Under its \
threshold Comp FET-76 adds nothing; turning down, its full-wave detector's ripple puts odd \
harmonics on the bass.
""", input=steps(-36.0, 0.0, 6.0, 0.5, 100.0), ours=dict(common, threshold=0x99, fetratio="4:1", fetattack=3, fetrelease=3),
          plugin="Comp FET-76", reference=dict(FET, ratio="4", attack=4.0, release=4.0, **staging), cases=harmonic_cases())


# --- Diode -------------------------------------------------------------------------------------
DIODE_RATIOS = ["1.1:1", "1.2:1", "1.5:1", "2:1", "3:1", "4:1", "6:1"]
DIODE_RECOVERIES = [("100 ms", "100ms"), ("400 ms", "400ms"), ("800 ms", "800ms"), ("1.5 s", "1500ms"), ("A1", "a1"), ("A2", "a2")]


def attack_ms(value: int) -> float:
    return 0.1 * 1000 ** (value / 255)


def both(**settings) -> dict:
    return {f"ch{channel}_{key}": value for key, value in settings.items() for channel in (1, 2)}


DIODE = dict(both(enable_limiter=False, comp_make_up_gain_db=0.0), dry_wet_mix=100.0, input_drive_db=0.0,
             stereo_mode="Stereo", look_ahead_on_off=False)


def diode():
    common = dict(type="Diode", mix=0xFF, auto="Off")
    thr = threshold_db(0x80)
    write("comp-diode-static", kind="static", title="Diode compressor static curve against Comp DIODE-609", about="""
Comp's Diode type against Arturia's Comp DIODE-609, a model of the Neve 33609, its limiter off, by \
its static curve at each of its seven ratios: a 1 kHz sine stepped from -60 to +6 dBFS, both at a \
-30 dB threshold with a 1 ms attack and the 100 ms recovery.
""", input=steps(), ours=dict(common, threshold=0x80, attack=0x55, dioderelease="100 ms"), plugin="Comp DIODE-609",
          reference=dict(DIODE, **both(comp_threshold_db=thr, comp_attack_ms=attack_ms(0x55), comp_recovery="100ms")),
          cases=[{"name": f"ratio-{r.replace(':1', '')}", "ours": {"dioderatio": r}, "reference": both(comp_ratio=r)}
                 for r in DIODE_RATIOS])
    write("comp-diode-attack", kind="timing", title="Diode compressor attack against Comp DIODE-609", about="""
Comp's Diode type against Comp DIODE-609 by a 1 kHz burst from -40 to -10 dBFS, 20 dB over a \
-30 dB threshold at 4:1, at attacks from 1 to 75 ms, the same ms on both, with the 100 ms recovery.
""", input=burst(-40.0, -10.0, after=1.0), ours=dict(common, threshold=0x80, dioderatio="4:1", dioderelease="100 ms"),
          plugin="Comp DIODE-609", reference=dict(DIODE, **both(comp_threshold_db=thr, comp_ratio="4:1", comp_recovery="100ms")),
          cases=[{"name": f"attack-{round(attack_ms(v))}ms", "ours": {"attack": v}, "reference": both(comp_attack_ms=round(attack_ms(v), 3))}
                 for v in [0x55, 0xA0, 0xC4, 0xE4, 0xF4]])
    write("comp-diode-release", kind="timing", title="Diode compressor recovery against Comp DIODE-609", about="""
Comp's Diode type against Comp DIODE-609 by a 1 kHz burst from -40 to -10 dBFS, half a second and \
50 ms, at each recovery, 4:1 and the fastest attack. The set ones let go the same after either; \
A1 and A2 let go of the short burst sooner.
""", input=burst(-40.0, -10.0, after=5.0), ours=dict(common, threshold=0x80, dioderatio="4:1", attack=0x55),
          plugin="Comp DIODE-609", reference=dict(DIODE, **both(comp_threshold_db=thr, comp_ratio="4:1", comp_attack_ms=attack_ms(0x55))),
          cases=[{"name": f"recovery-{ours.replace(' ', '')}", "ours": {"dioderelease": ours}, "reference": both(comp_recovery=theirs)}
                 for ours, theirs in DIODE_RECOVERIES]
          + [{"name": f"recovery-{ours.replace(' ', '')}-short", "ours": {"dioderelease": ours}, "reference": both(comp_recovery=theirs),
              "input": {"on": 0.05}} for ours, theirs in DIODE_RECOVERIES])
    write("comp-diode-harmonics", kind="distortion", title="Diode compressor harmonics against Comp DIODE-609", about="""
Comp's Diode type against Comp DIODE-609 by the harmonics on a sine stepped from -36 to 0 dBFS, \
6 dB a step, at 50 Hz, 100 Hz and 1 kHz, at a -30 dB threshold and 4:1, the fastest attack and the \
100 ms recovery: its half-wave detector puts a 2nd harmonic on the bass as it turns down.
""", input=steps(-36.0, 0.0, 6.0, 0.5, 100.0), ours=dict(common, threshold=0x80, dioderatio="4:1", attack=0x55, dioderelease="100 ms"),
          plugin="Comp DIODE-609", reference=dict(DIODE, **both(comp_threshold_db=thr, comp_ratio="4:1", comp_attack_ms=attack_ms(0x55), comp_recovery="100ms")),
          cases=harmonic_cases())


# --- Tube --------------------------------------------------------------------------------------
TUBE = dict(mix=100.0, input_output_link=False)
TUBE_RECOVERIES = ["Single", "Double", "Triple"]


def tube_staging(threshold: int) -> dict:
    inside = -threshold_db(threshold)
    return dict(input_gain_db=inside, output_gain_db=48.0 - inside)


def tube():
    common = dict(type="Tube", mix=0xFF, auto="Off")
    write("comp-tube-static", kind="static", title="Tube compressor static curve against Comp TUBE-STA", about="""
Comp's Tube type against Arturia's Comp TUBE-STA, a model of the Gates Sta-Level, by its static \
curve: a 1 kHz sine stepped from -60 to +6 dBFS, held 0.6 s, as its recovery is slow. Its input at \
30 dB puts its threshold at -30 dBFS, and its output at 18 dB brings the level back, as our \
Threshold at -30 dB does; at 18 dB and -18 dBFS too.
""", input=steps(hold=0.6), ours=dict(common, tuberecovery="Single", tubetime=1), plugin="Comp TUBE-STA",
          reference=dict(TUBE, recovery_mode="Single", recovery_time=4.0),
          cases=[{"name": "threshold-30", "ours": {"threshold": 0x80}, "reference": tube_staging(0x80)},
                 {"name": "threshold-18", "ours": {"threshold": 0xB3}, "reference": tube_staging(0xB3)}])
    write("comp-tube-release", kind="timing", title="Tube compressor recovery against Comp TUBE-STA", about="""
Comp's Tube type against Comp TUBE-STA by a 1 kHz burst from -60 to -10 dBFS, 20 dB over a \
-30 dB threshold, half a second and 50 ms, at each recovery and three places on its time knob.
""", input=burst(-60.0, -10.0, after=8.0), ours=dict(common, threshold=0x80), plugin="Comp TUBE-STA",
          reference=dict(TUBE, **tube_staging(0x80)),
          cases=[{"name": f"{mode.lower()}-{2 + t}" + ("-short" if on < 0.1 else ""),
                  "ours": {"tuberecovery": mode, "tubetime": t // 2},
                  "reference": {"recovery_mode": mode, "recovery_time": float(2 + t)},
                  "input": {"on": on} if on < 0.1 else None}
                 for mode in TUBE_RECOVERIES for t in (0, 2, 6) for on in (0.5, 0.05)])
    write("comp-tube-harmonics", kind="distortion", title="Tube compressor harmonics against Comp TUBE-STA", about="""
Comp's Tube type against Comp TUBE-STA by the harmonics on a sine stepped from -36 to +6 dBFS, \
6 dB a step, at 50 Hz, 100 Hz and 1 kHz, at a -24 dB threshold: the tube's own odd harmonics as \
it turns down, and its input transformer saturating on loud bass.
""", input=steps(-36.0, 6.0, 6.0, 0.6, 100.0), ours=dict(common, threshold=0x99, tuberecovery="Single", tubetime=1),
          plugin="Comp TUBE-STA", reference=dict(TUBE, recovery_mode="Single", recovery_time=4.0, **tube_staging(0x99)),
          cases=harmonic_cases())


if __name__ == "__main__":
    vca()
    fet()
    diode()
    tube()
