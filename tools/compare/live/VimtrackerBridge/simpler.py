"""Live's warp modes played through Simpler, for the settings a clip doesn't give a script (#1207).

Live 12.4's `Clip` has no `sample`, so a script can't reach a clip's Beats settings, Preserve,
Transient Loop Mode and Transient Envelope; Simpler's `sample` (a `Live.Sample.Sample`) has them,
and Simpler in Classic mode with Warp on plays its sample by the same warp engine as a clip, in
time with the set. So `render simpler`, with `path`, `seconds`, `beats` (how many beats the file
lasts at its own tempo), `speed`, `warp_mode`, and for Beats `preserve`, `loop` and `envelope`:

1. keeps a MIDI track, `vt bridge simpler`, its fader at the bottom, with Simpler alone on it;
2. loads the file into Simpler (`SimplerDevice.replace_sample`), in Classic mode, warped, and warps
   it as `beats` beats (`SimplerDevice.warp_as`), so its tempo is even from start to end, as `warp`
   makes a clip's;
3. sets the warp mode and Beats' settings on the sample, and Simpler's parameters given in
   `parameters` by the names Live shows (its envelope, loop and so on, which a clip hasn't);
4. sets the set's tempo to the file's own times `speed`, puts one note at Simpler's root, C3, as
   long as the file, in a clip in the track's first slot, and records the track after its devices
   as `take`'s renders do (`takes.record`), putting the tempo back after.

The answer has the recording's path, what each setting shows, and the sample's warp markers.
`remove` deletes the track with the bridge's other two.
"""

from . import bridge as bridges
from . import takes

TRACK = "vt bridge simpler"
# How long Simpler may take to load a sample, in seconds.
LOAD_SECONDS = 20.0
# Simpler's root note, at which it plays a sample at its own pitch.
ROOT = 60
# `SimplerDevice.playback_mode`'s Classic.
CLASSIC = 0
COMMANDS = ("render simpler",)
# Simpler as it plays every file unless `parameters` says otherwise: its filter, on at 22 kHz as it
# loads, off, so what comes back is the warp alone.
PARAMETERS = {"F On": False}


def track(bridge):
    """The bridge's MIDI track, made if it isn't there."""
    song = bridge.song()
    for candidate in song.tracks:
        if candidate.name == TRACK:
            if getattr(candidate, "has_midi_input", True) is False:
                raise bridges.Refused(f"the track called {TRACK} isn't a MIDI track; rename or delete it")
            return candidate
    song.create_midi_track(len(song.tracks))
    made = song.tracks[-1]
    made.name = TRACK
    bridge.log(f"vimtracker bridge: made the track {TRACK}")
    return made


def handle(bridge, command, request):
    if bridge.rendering:
        raise bridges.Refused("a render is already running")
    job = render(bridge, request)
    bridge.rendering = True
    return job


def render(bridge, request):
    import os

    path = request["path"]
    if not os.path.isabs(path) or not os.path.isfile(path):
        raise bridges.Refused(f"there's no file at {path}")
    seconds, beats = float(request["seconds"]), float(request["beats"])
    speed = float(request.get("speed", 1.0))
    mode = request.get("warp_mode", "Beats")
    if mode not in bridges.WARP_MODES:
        raise bridges.Refused(f"no warp mode called {mode}; there are {', '.join(bridges.WARP_MODES)}")
    song = bridge.song()
    if song.is_playing:
        song.stop_playing()
        yield
    # The sink back on the source track first, so taking Simpler off this one doesn't leave the
    # sink with No Input; `takes.record` routes it here again once Simpler is on.
    bridge.tracks()
    played = track(bridge)
    bridges.silence(played)
    slot = played.clip_slots[0]
    if slot.has_clip:
        slot.delete_clip()
    bridges.clear(played)
    try:
        played.insert_device("Simpler")
    except Exception as error:
        raise bridges.Refused(f"Live couldn't put Simpler on {TRACK} ({error})")
    simpler = bridges.chain(played)[0]
    simpler.replace_sample(path)
    deadline = bridge.clock() + LOAD_SECONDS
    while getattr(simpler, "sample", None) is None or not simpler.sample.file_path:
        if bridge.clock() > deadline:
            raise bridges.Refused("Simpler didn't load the file")
        yield
    sample = simpler.sample
    simpler.playback_mode = CLASSIC
    sample.warping = True
    yield
    simpler.warp_as(beats)
    yield
    sample.warp_mode = bridges.WARP_MODES[mode]
    beats_shown = bridges.beats_options(sample, request.get("beats_options")) if mode == "Beats" else None
    shown = bridge_set(simpler, PARAMETERS | (request.get("parameters") or {}))
    markers = [(m.beat_time, m.sample_time) for m in sample.warp_markers]
    (b0, s0), (b1, s1) = markers[0], markers[-1]
    own = (b1 - b0) / (s1 - s0) * 60.0 if s1 > s0 else None
    tempo = song.tempo
    song.tempo = own * speed
    slot.create_clip(beats)
    clip = slot.clip
    try:
        clip.name = "vt bridge simpler"
        clip.looping = False
        note = {"pitch": ROOT, "start": 0.0, "duration": beats, "velocity": 127.0}
        make_note = getattr(bridge, "make_note", None)
        if make_note is not None:
            clip.add_new_notes((make_note(note),))
        else:
            clip.set_notes(((ROOT, 0.0, beats, 127.0, False),))
        answer = yield from takes.record(bridge, played, slot, seconds)
    finally:
        song.tempo = tempo
        if slot.has_clip:
            slot.delete_clip()
    return answer | {
        "warp": {
            "mode": mode,
            "warp_mode": int(sample.warp_mode),
            "beats": beats_shown,
            "markers": markers[:16],
            "markers kept": len(markers),
            "clip tempo": own,
            "set tempo": own * speed if own else None,
            "parameters": shown,
        }
    }


def bridge_set(device, wanted):
    """Set a device's parameters by the names and values Live shows, as the bridge's `set` does, and
    give every parameter as it shows now."""
    from . import values

    parameters = list(device.parameters)
    by_name = {parameter.name: parameter for parameter in parameters}
    for name, value in wanted.items():
        parameter = by_name.get(name)
        if parameter is None:
            raise bridges.Refused(f"Simpler has no parameter called {name}; it has {', '.join(by_name)}")
        try:
            parameter.value = values.value_for(parameter, value)
        except values.Unsettable as error:
            raise bridges.Refused(str(error))
    return {parameter.name: str(parameter) for parameter in parameters}
