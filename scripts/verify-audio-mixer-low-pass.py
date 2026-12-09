#!/usr/bin/env python3
"""Independent 48 kHz PCM oracle for audio-mixer-group-low-pass-round3 §4."""

import argparse
from dataclasses import dataclass
import hashlib
import json
import math
from pathlib import Path
import shutil
import struct
import sys


RATE = 48000
STEP = 800
RAMP = 240
DELAYS = (1423, 1789, 1999, 2221)
FORMAT = (3, 2, RATE, RATE * 8, 8, 32)
DEFAULT = Path("tmp/docs-artifacts/task_feb45d1e/fixtures")
GROUP = {name: f"00000000-0000-0000-0000-{i:012x}" for i, name in enumerate(("Sfx", "A", "B"), 101)}
ZERO = (0.0, 0.0)
MARKER = ((0.375, -0.125), (-0.25, 0.0625), (0.125, 0.25), (0.0, -0.375), (-0.0625, 0.0))


def event(frame, op, **params):
    return {"frame": frame, "action": {"op": op, **params}}


def low_pass(frame, cutoff, bypass=False):
    return event(frame, "set_low_pass", group_id=GROUP["A"], cutoff_hz=cutoff, bypass=bypass)


def snapshot(frame, key="quarter-a", duration=1600):
    return event(frame, "snapshot", key=key, duration_frames=duration)


SWEEP = (
    low_pass(1001, 4000), low_pass(1121, 2000), low_pass(1501, 2000, True),
    low_pass(1621, 2000), low_pass(1901, 2000, True), low_pass(2183, 5000, True),
    low_pass(2501, 5000),
)
PAUSE = SWEEP[:1] + (event(1050, "pause"), event(1050, "step")) + SWEEP[1:4] + (event(1850, "resume"),) + SWEEP[4:]


@dataclass(frozen=True)
class Case:
    frames: int
    source: str
    model: str
    setup: str
    events: tuple = ()
    # Half-open ranges with an exact Float32 bit requirement.
    exact: tuple = ()
    db: float | None = None
    hosts: tuple = ("editor", "player")


def mute(group):
    return tuple(event(n, "set_mute", group_id=GROUP[group], muted=value) for n, value in ((3200, True), (4800, False)))


def cases():
    table = {
        "LP-01-" + key: Case(1920, "dry", "dry", setup, exact=((0, 1920, (0, 1)),))
        for key, setup in (
            ("missing", "No Mixer file; exercise legacy bus routing"),
            ("implicit-v1", "Implicit v1; exercise legacy bus routing"),
            ("explicit-v1", "Explicit v1; exercise orphan-group fallback"),
            ("v2", "v2, no low pass"), ("v3", "v3, no low pass"),
            ("bypass", "v3, A low pass 1000 Hz initially bypassed"),
        )
    }
    table.update({
        "LP-01-reverb": Case(25600, "impulse", "reverb", "v2, A full-wet reverb RT60 0.5 s",
                             exact=((0, 1423, (0,)), (0, 25600, (1,)))),
        "LP-01-siblings": Case(1920, "sibling", "static", "A low pass; B dry",
                               exact=((0, 1920, (1,)),)),
        "LP-01-right": Case(1920, "right", "static", "A low pass; B silent",
                            exact=((0, 1920, (0,)),)),
    })
    for freq, db in ((200, -0.17056), (1000, -3.01030), (10000, -19.42681)):
        table[f"LP-02-{freq}"] = Case(4800, f"tone-{freq}", "static", "A low pass", exact=((0, 4800, (1,)),), db=db)
    table.update({
        "LP-03-sweep": Case(3200, "tone-10000", "sweep", "A low pass", SWEEP, ((2141, 2502, (0, 1)),)),
        "LP-04-snapshot": Case(6400, "tone-impulse", "snapshot", "A low pass; quarter-a sets A fader to 0.25", (snapshot(3200),)),
        "LP-04-snapshot-cutoff": Case(6400, "tone-impulse", "snapshot", "Same setup as LP-04-snapshot",
                                    (snapshot(3200), low_pass(3200, 4000))),
        "LP-04-mute-a": Case(6400, "tone-impulse", "mute", "A low pass", mute("A"), ((3200, 4800, (0, 1)),)),
        "LP-04-mute-sfx": Case(6400, "tone-impulse", "mute", "A low pass", mute("Sfx"), ((3200, 4800, (0, 1)),)),
        "LP-05-both": Case(3200, "impulse", "filtered-reverb", "A low pass and full-wet reverb RT60 0.5 s"),
        "LP-05-enable": Case(3200, "impulse", "reverb", "A low pass initially bypassed; A full-wet reverb RT60 0.5 s",
                             (low_pass(801, 1000),), ((1424, 1425, (0,)),)),
        "LP-05-enable-parent": Case(3200, "impulse", "reverb", "A low pass initially bypassed; Sfx full-wet reverb RT60 0.5 s",
                                    (low_pass(801, 1000),), ((1424, 1425, (0,)),)),
        "LP-05-enable-wet": Case(3200, "two-impulses", "half-wet", "Same setup as LP-05-enable",
                                 (low_pass(801, 1000), event(801, "set_reverb", group_id=GROUP["A"], bypass=False,
                                  wet=0.5, decay_seconds=0.5))),
        "LP-06-solo": Case(6400, "solo", "solo", "Sfx low pass",
                           tuple(event(n, "set_solo", group_id=GROUP["B"], solo=value)
                                 for n, value in ((3200, True), (3201, True), (4800, False)))),
        "LP-06-step": Case(3200, "tone-10000", "sweep", "A low pass; pause before 1050, step 800 frames",
                           PAUSE, ((2141, 2502, (0, 1)),), hosts=("editor",)),
        "LP-06-scene-keep": Case(8000, "last-pulse", "reset", "A low pass; keep snapshot on scene switch",
                                 (snapshot(0, "neutral-marker", 0), event(3200, "switch_scene", path="silent.mscene.ron")),
                                 ((3200, 8000, (0, 1)),)),
        "LP-06-scene-reset": Case(8000, "last-pulse", "reset", "A low pass; reset snapshot on scene switch",
                                  (snapshot(0, "neutral-marker", 0), event(3200, "switch_scene", path="silent.mscene.ron")),
                                  ((3200, 8000, (0, 1)),)),
        "LP-06-stop-play": Case(8000, "last-pulse", "reset", "A low pass; re-enter Play in a silent scene",
                                (event(3200, "stop"), event(3200, "play")), ((3200, 8000, (0, 1)),), hosts=("editor",)),
        "LP-06-player-before": Case(3200, "last-pulse", "static", "A low pass; stop Player after the last frame", hosts=("player",)),
        "LP-06-player-after": Case(4800, "silent", "dry", "Start a fresh Player process in a silent scene; A low pass",
                                   exact=((0, 4800, (0, 1)),), hosts=("player",)),
    })
    return table


CASES = cases()


def require(condition, message):
    if not condition:
        raise ValueError(message)


def encode(pcm):
    return b"".join(struct.pack("<ff", *pair) for pair in pcm)


def write_wav(path, data):
    with path.open("wb") as wav:
        wav.write(struct.pack("<4sI4s4sIHHIIHH4sI", b"RIFF", len(data) + 36, b"WAVE", b"fmt ", 16,
                              *FORMAT, b"data", len(data)))
        wav.write(data)


def read_wav(path, frames):
    raw = path.read_bytes()
    require(len(raw) >= 12 and raw[:4] == b"RIFF" and raw[8:12] == b"WAVE", f"{path}: expected RIFF/WAVE")
    require(struct.unpack_from("<I", raw, 4)[0] == len(raw) - 8, f"{path}: RIFF size mismatch")
    chunks = {}
    at = 12
    while at < len(raw):
        require(at + 8 <= len(raw), f"{path}: incomplete chunk header")
        tag, size = struct.unpack_from("<4sI", raw, at)
        start = at + 8
        end = start + size
        at = end + size % 2
        require(at <= len(raw), f"{path}: incomplete {tag!r} chunk")
        if tag in (b"fmt ", b"data"):
            require(tag not in chunks, f"{path}: duplicate {tag!r} chunk")
            chunks[tag] = raw[start:end]
    fmt = chunks.get(b"fmt ", b"")
    require(len(fmt) >= 16 and struct.unpack_from("<HHIIHH", fmt) == FORMAT, f"{path}: expected stereo 48 kHz IEEE Float32")
    data = chunks.get(b"data", b"")
    require(len(data) == frames * 8, f"{path}: expected {frames} frames, got {len(data)} PCM bytes")
    require(all(math.isfinite(x) and math.isfinite(y) for x, y in struct.iter_unpack("<ff", data)), f"{path}: nonfinite PCM")
    return data


def cosine(freq, n):
    phase = (freq * n) % RATE
    # Handle the exact quarter-cycle zeros before calling cos.
    return 0.0 if phase in (RATE // 4, RATE * 3 // 4) else 0.25 * math.cos(math.tau * phase / RATE)


def stimuli(case):
    source = case.source
    a = [ZERO] * case.frames
    b = [ZERO] * case.frames
    if source == "dry":
        a = [(0.25 if n % 2 == 0 else -0.25, -0.125) for n in range(case.frames)]
    elif source.startswith("tone"):
        freq = 1000 if source == "tone-impulse" else int(source.split("-")[1])
        a = [(cosine(freq, n), 0.0) for n in range(case.frames)]
        if source == "tone-impulse":
            a[3199] = (a[3199][0], 0.5)
    elif source in ("impulse", "sibling", "two-impulses"):
        a[0] = (0.5, 0.0)
        if source == "sibling":
            b = [(0.0, -0.25)] * case.frames
        if source == "two-impulses":
            a[1100] = (0.5, 0.0)
    elif source == "right":
        a[0] = (0.0, 0.5)
    elif source in ("last-pulse", "solo"):
        a[3199] = (0.5, 0.0)
        if source == "solo":
            b[3200] = (0.25, 0.0)
    else:
        require(source == "silent", f"unknown stimulus {source}")
    return encode(a), encode(b)


def alpha(hz):
    u = 2 * math.sin(math.pi * min(hz, 0.45 * RATE) / RATE) ** 2
    return math.sqrt(u * (u + 2)) - u


def impulse_response(frames):
    a = alpha(1000)
    return [a * (1 - a) ** n for n in range(frames)]


def convolution(signal, kernel):
    nonzero = [(n, x) for n, x in enumerate(signal) if x]
    # Only the nonzero inputs contribute; the sum still starts at the segment boundary.
    def terms(n):
        for k, x in nonzero:
            if k > n:
                break
            yield x * kernel[n - k]
    return [math.fsum(terms(n)) for n in range(len(signal))]


def ramp(start, target, elapsed):
    if elapsed >= RAMP:
        return target
    return start + (target - start) * elapsed / RAMP


def envelopes(frames, events):
    commands = {e["frame"]: e["action"] for e in events if e["action"]["op"] == "set_low_pass"}
    coefficient = alpha(1000)
    a_move = (coefficient, coefficient, -RAMP)
    e_move = (1.0, 1.0, -RAMP)
    a, e = [], []
    for n in range(frames):
        an = ramp(*a_move[:2], n - a_move[2])
        en = ramp(*e_move[:2], n - e_move[2])
        if n in commands:
            command = commands[n]
            new_a = alpha(command["cutoff_hz"])
            new_e = float(not command["bypass"])
            if new_a != a_move[1]:
                a_move = (an, new_a, n)
            if new_e != e_move[1]:
                e_move = (en, new_e, n)
        a.append(an)
        e.append(en)
    return a, e


def dynamic(signal, a, e):
    if not any(signal):
        yield from signal
        return
    start = 0
    for n, x in enumerate(signal):
        if e[n] == 0:
            start = n + 1
            yield x
            continue
        # Expand each term backwards with the product of the intervening poles.
        def terms():
            pole_product = 1.0
            for k in range(n, start - 1, -1):
                yield signal[k] * a[k] * pole_product
                pole_product *= 1 - a[k]
        filtered = math.fsum(terms())
        yield (1 - e[n]) * x + e[n] * filtered


def wet_impulse(frames, amplitude):
    return [
        math.fsum(amplitude / 4 * 10 ** (-3 * (n - d) / (RATE * 0.5)) for d in DELAYS if n > 0 and n % d == 0)
        for n in range(frames)
    ]


def reference(case, a_pcm, b_pcm):
    left, right = (list(channel) for channel in zip(*struct.iter_unpack("<ff", a_pcm)))
    b_left, b_right = (list(channel) for channel in zip(*struct.iter_unpack("<ff", b_pcm)))
    frames, model = case.frames, case.model
    h = impulse_response(frames)
    if model == "dry":
        return list(zip(left, right))
    if model in ("reverb", "filtered-reverb", "half-wet"):
        wet = wet_impulse(frames, left[0])
        if model == "filtered-reverb":
            wet = convolution(wet, h)
        if model == "half-wet":
            shifted_wet = convolution(wet_impulse(frames - 1100, left[1100]), h)
            wet = [y * 0.5 + (0.5 * shifted_wet[n - 1100] + 0.5 * left[1100] * h[n - 1100] if n >= 1100 else 0.0)
                   for n, y in enumerate(wet)]
        return list(zip(wet, right))
    if model == "solo":
        # The effective eligibility changes at 3200 and 4800; the repeated mask does not reset.
        audible = (left[:3200], b_left[3200:4800], left[4800:])
        return [(x, 0.0) for segment in audible for x in convolution(segment, h)]
    if model == "reset":
        return list(zip(convolution(left[:3200], h), right[:3200])) + [ZERO] * (frames - 3200)
    if any(action["action"]["op"] == "set_low_pass" for action in case.events):
        a, e = envelopes(frames, case.events)
        filtered = zip(dynamic(left, a, e), dynamic(right, a, e))
    else:
        filtered = zip(convolution(left, h), convolution(right, h))

    result = []
    for n, (x, y) in enumerate(filtered):
        if model == "snapshot":
            gain = 1 - 0.75 * min(1, max(0, (n - 3200) / 1600))
            x, y = x * gain, y * gain
        if model == "mute" and 3200 <= n < 4800:
            x, y = ZERO
        result.append((x + b_left[n] if b_left[n] else x, y + b_right[n] if b_right[n] else y))
    return result


def sha(data):
    return hashlib.sha256(data).hexdigest()


def json_bytes(value):
    return (json.dumps(value, indent=2, sort_keys=True, allow_nan=False) + "\n").encode("utf-8")


def write_json(path, value):
    path.write_bytes(json_bytes(value))


def origin_for(name, origin):
    origin = (550 if name == "LP-06-step" else 0) if origin is None else origin
    require(origin >= 0, "calibration origin must be nonnegative")
    if name == "LP-06-step":
        require((origin + 1050) % STEP == 0, "step at source frame 1050 must land on a fixed-step boundary")
    return origin


def absolute_actions(case, origin):
    return [dict(action, frame=origin + action["frame"]) for action in case.events]


def rounded_frames(end):
    return (end + STEP - 1) // STEP * STEP


def generate(root):
    root.mkdir(parents=True, exist_ok=True)
    marker = encode(MARKER)
    write_wav(root / "calibration.wav", marker)
    event_table = {"version": 1, "frame_coordinates": "source-relative", "group_ids": GROUP,
                   "cases": {name: case.events for name, case in CASES.items()}}
    write_json(root / "events.json", event_table)
    entries = {}
    input_digests, truth_digests = {}, {}
    for name, case in CASES.items():
        target = root / name
        target.mkdir(exist_ok=True)
        a, b = stimuli(case)
        truth = encode(reference(case, a, b))
        for leaf, payload in (("A.wav", a), ("B.wav", b), ("truth.wav", truth)):
            write_wav(target / leaf, payload)
        input_digests[name] = {"A": sha(a), "B": sha(b)}
        truth_digests[name] = sha(truth)
        entries[name] = {"frames": case.frames, "setup": case.setup, "hosts": case.hosts,
                         "exact_ranges": case.exact, "expected_db": case.db,
                         "origin_default": origin_for(name, None),
                         "input_pcm_sha256": input_digests[name], "truth_pcm_sha256": truth_digests[name]}
    manifest = {
        "version": 1, "sample_rate": RATE, "channels": 2, "format": "IEEE Float32 LE interleaved",
        "cases": entries, "calibration_pcm_sha256": sha(marker),
        "inputs_sha256": sha(json_bytes(input_digests)), "truth_sha256": sha(json_bytes(truth_digests)),
        "events_sha256": sha((root / "events.json").read_bytes()),
    }
    write_json(root / "manifest.json", manifest)
    print(f"generated {len(entries)} cases and calibration in {root}")
    for key in ("inputs_sha256", "truth_sha256", "events_sha256"):
        print(f"{key} {manifest[key]}")
    return manifest


def load_json(path):
    value = json.loads(path.read_bytes())
    require(isinstance(value, dict), f"{path}: expected JSON object")
    return value


def verify_receipt(report, host, actions, origin, frames, capture):
    for key, expected in (("version", 2), ("sample_rate", RATE), ("channels", 2), ("frames_per_step", STEP),
                          ("first_capture_frame", 0), ("calibration_origin_frame", origin),
                          ("frame_count", frames), ("sample_count", frames * 2)):
        actual = report.get(key)
        require(type(actual) is int and actual == expected, f"receipt {key}: expected {expected}, got {actual}")
    require(report.get("host", host) == host, "receipt host mismatch")
    actual = report.get("actions")
    require(isinstance(actual, list) and len(actual) == len(actions),
            f"receipt action count: expected {len(actions)}")
    for index, (applied, planned) in enumerate(zip(actual, actions), 1):
        n = planned["frame"]
        require(isinstance(applied, dict) and type(applied.get("frame")) is int
                and type(applied.get("actual_frame")) is int and applied["frame"] == applied["actual_frame"] == n,
                f"action {index}: expected scheduled and actual frame {n}, got {applied}")
        require(applied.get("action") == planned["action"], f"action {index} at {n}: command or parameters differ")
    pcm = tuple(struct.iter_unpack("<ff", capture))
    first = [next((i for i, pair in enumerate(pcm) if pair[channel] != 0), None) for channel in (0, 1)]
    require(report.get("first_nonzero_frame_by_channel") == first, "receipt first-nonzero frames disagree with WAV")
    return actual


def verify_lifecycle(name, applied):
    if name == "LP-06-step":
        states = {e["action"]["op"]: e.get("state") for e in applied}
        for op, paused in (("pause", True), ("step", True), ("resume", False)):
            state = states[op]
            require(isinstance(state, dict) and state.get("playing") is True and state.get("paused") is paused
                    and type(state.get("mock_frames")) is int and type(state.get("steps")) is int,
                    f"{op}: missing or incorrect lifecycle state")
        pause, step, resume = (states[op] for op in ("pause", "step", "resume"))
        require(step["mock_frames"] - pause["mock_frames"] == STEP and resume["mock_frames"] == step["mock_frames"]
                and step["steps"] == pause["steps"] + 1 and resume["steps"] == step["steps"],
                "Pause/Step/Resume must advance exactly one 800-frame audio step")
    if name in ("LP-06-scene-keep", "LP-06-scene-reset"):
        before, after = (e.get("state") for e in applied)
        wanted = "neutral-marker" if name.endswith("-keep") else "Default"
        require(isinstance(before, dict) and before.get("snapshot") == "neutral-marker",
                "scene switch: marker snapshot was not active before switching")
        require(isinstance(after, dict) and after.get("snapshot") == wanted and after.get("scene") == "silent.mscene.ron",
                f"scene switch: expected silent scene with {wanted} snapshot")
    if name == "LP-06-stop-play":
        for command, playing in zip(applied, (False, True)):
            state = command.get("state")
            require(isinstance(state, dict) and state.get("playing") is playing,
                    f"{command['action']['op']}: missing or incorrect Play state")


def check_pcm(name, case, source, output, expected):
    truth = encode(expected)
    exact = 0
    for start, end, channels in case.exact:
        for n in range(start, end):
            for channel in channels:
                offset = n * 8 + channel * 4
                require(output[offset:offset + 4] == truth[offset:offset + 4],
                        f"{name} frame {n} channel {channel}: Float32 bits differ "
                        f"(0x{int.from_bytes(output[offset:offset + 4], 'little'):08x} "
                        f"vs 0x{int.from_bytes(truth[offset:offset + 4], 'little'):08x})")
                exact += 1
    actual = tuple(struct.iter_unpack("<ff", output))
    tolerance = 1e-6 if name == "LP-01-reverb" else 3e-6
    max_error = 0
    for n, (pair, target) in enumerate(zip(actual, expected)):
        for channel, (sample, value) in enumerate(zip(pair, target)):
            error = abs(sample - value)
            require(error <= tolerance, f"{name} frame {n} channel {channel}: abs error {error:.8g} > {tolerance:.8g}")
            max_error = max(max_error, error)
    db = None
    if case.db is not None:
        input_left = (pair[0] for pair in struct.iter_unpack("<ff", source[2400 * 8:]))
        input_energy = math.fsum(x * x for x in input_left)
        output_energy = math.fsum(pair[0] ** 2 for pair in actual[2400:])
        require(input_energy > 0 and output_energy > 0, f"{name}: invalid RMS window")
        db = 10 * math.log10(output_energy / input_energy)
        require(abs(db - case.db) <= 0.02, f"{name}: gain {db:.5f} dB differs from {case.db:.5f} dB")
    return max_error, exact, db


def verify(root, capture_dir, name, host, origin):
    case = CASES[name]
    require(host in case.hosts, f"{name}: unsupported host {host}")
    manifest = load_json(root / "manifest.json")
    event_bytes = (root / "events.json").read_bytes()
    require(sha(event_bytes) == manifest["events_sha256"] and
            json.loads(event_bytes)["cases"][name] == list(case.events), f"{name}: event table mismatch")
    entry = manifest["cases"][name]
    inputs = []
    for group in ("A", "B"):
        payload = read_wav(root / name / f"{group}.wav", case.frames)
        require(sha(payload) == entry["input_pcm_sha256"][group], f"{name}: {group} fixture SHA-256 mismatch")
        inputs.append(payload)
    expected = reference(case, *inputs)
    truth = read_wav(root / name / "truth.wav", case.frames)
    require(truth == encode(expected) and sha(truth) == entry["truth_pcm_sha256"], f"{name}: truth SHA-256 or reference mismatch")

    calibration_frames = rounded_frames(origin + len(MARKER))
    calibration = read_wav(capture_dir / "calibration.wav", calibration_frames)
    verify_receipt(load_json(capture_dir / "calibration.json"), host, [], origin, calibration_frames, calibration)
    marker = encode(MARKER)
    require(calibration == bytes(origin * 8) + marker + bytes((calibration_frames - origin - len(MARKER)) * 8),
            f"dry calibration marker does not start at predetermined frame {origin}")

    frames = rounded_frames(origin + case.frames)
    capture = read_wav(capture_dir / "master.wav", frames)
    actions = absolute_actions(case, origin)
    applied = verify_receipt(load_json(capture_dir / "report.json"), host, actions, origin, frames, capture)
    verify_lifecycle(name, applied)
    error, exact, db = check_pcm(name, case, inputs[0], capture[origin * 8:(origin + case.frames) * 8], expected)
    metrics = f" origin={origin} frames={case.frames}/{frames} samples={case.frames * 2} max_error={error:.8g} exact_samples={exact}"
    if db is not None:
        metrics += f" gain_db={db:.5f}"
    print(f"{host} {name} PASS{metrics} action_frames={[action['actual_frame'] for action in applied]}")


def synthetic_receipt(host, data, origin, actions, states):
    frames = len(data) // 8
    pcm = tuple(struct.iter_unpack("<ff", data))
    first = [next((i for i, pair in enumerate(pcm) if pair[c] != 0), None) for c in (0, 1)]
    return {
        "version": 2, "host": host, "sample_rate": RATE, "channels": 2, "frames_per_step": STEP,
        "first_capture_frame": 0, "calibration_origin_frame": origin,
        "frame_count": frames, "sample_count": frames * 2, "first_nonzero_frame_by_channel": first,
        "actions": [dict(action, actual_frame=action["frame"], state=states.get(action["action"]["op"])) for action in actions],
    }


def synthetic_capture(root, target, name, host, origin):
    case = CASES[name]
    target.mkdir(parents=True, exist_ok=True)
    marker = encode(MARKER)
    dry = bytes(origin * 8) + marker + bytes((rounded_frames(origin + len(MARKER)) - origin - len(MARKER)) * 8)
    write_wav(target / "calibration.wav", dry)
    write_json(target / "calibration.json", synthetic_receipt(host, dry, origin, [], {}))
    truth = read_wav(root / name / "truth.wav", case.frames)
    total = rounded_frames(origin + case.frames)
    master = bytes(origin * 8) + truth + bytes((total - origin - case.frames) * 8)
    write_wav(target / "master.wav", master)
    if name == "LP-06-step":
        states = {
            "pause": {"playing": True, "paused": True, "mock_frames": origin + 1050, "steps": 0},
            "step": {"playing": True, "paused": True, "mock_frames": origin + 1850, "steps": 1},
            "resume": {"playing": True, "paused": False, "mock_frames": origin + 1850, "steps": 1},
        }
    elif name.startswith("LP-06-scene-"):
        states = {"snapshot": {"snapshot": "neutral-marker"}, "switch_scene": {
            "snapshot": "neutral-marker" if name.endswith("-keep") else "Default", "scene": "silent.mscene.ron"}}
    else:
        states = {"stop": {"playing": False}, "play": {"playing": True}}
    write_json(target / "report.json", synthetic_receipt(host, master, origin, absolute_actions(case, origin), states))


def check_spec_anchors(root):
    a, e = envelopes(3200, SWEEP)
    for actual, expected in ((a[1121], (alpha(1000) + alpha(4000)) / 2), (a[1361], alpha(2000)),
                             (e[1621], 0.5), (e[1861], 1), (e[2141], 0), (e[2501], 0), (e[2741], 1)):
        require(abs(actual - expected) <= 1e-14, "LP-03 envelope anchor mismatch")
    anchors = {
        "LP-01-reverb": (0, {1423: 0.125, 1789: 0.125, 1999: 0.125, 2221: 0.125, 2846: 0.08299176731}),
        "LP-04-snapshot": (1, {3199: 0.0612652939, 3200: 0.0537584214}),
        "LP-05-both": (0, {1423: 0.0153163235, 1424: 0.0134396053}),
        "LP-05-enable": (0, {1423: 0.125, 1424: 0}),
        "LP-05-enable-wet": (0, {1100: 0.0306326469, 1423: 0.0625, 2523: 0.0076581617}),
        "LP-06-solo": (0, {3200: 0.0306326469, 3201: 0.0268792107}),
    }
    for name, (channel, frames) in anchors.items():
        truth = read_wav(root / name / "truth.wav", CASES[name].frames)
        for n, expected in frames.items():
            actual = struct.unpack_from("<f", truth, n * 8 + channel * 4)[0]
            require(abs(actual - expected) <= 1e-8, f"{name} frame {n}: specification anchor mismatch")
    a = read_wav(root / "LP-03-sweep" / "A.wav", 3200)
    truth = read_wav(root / "LP-03-sweep" / "truth.wav", 3200)
    require(a[2141 * 8:2502 * 8] == truth[2141 * 8:2502 * 8], "LP-03 bypass is not bit-identical to A")
    require(abs(struct.unpack_from("<f", truth, 2502 * 8)[0] -
                (1 - (1 - alpha(5000)) / 240) * struct.unpack_from("<f", a, 2502 * 8)[0]) < 1e-8,
            "LP-03 frame 2502 did not start with empty history")


def self_test(root, target):
    check_spec_anchors(root)
    for name, case in CASES.items():
        host = case.hosts[0]
        origin = origin_for(name, None)
        path = target / name
        synthetic_capture(root, path, name, host, origin)
        verify(root, path, name, host, origin)
    negative = (
        ("missing-frame", "LP-01-missing", "expected 2400 frames"),
        ("wrong-frame", "LP-04-snapshot-cutoff", "expected scheduled and actual frame 3200"),
        ("missing-action", "LP-04-snapshot-cutoff", "receipt action count"),
        ("wrong-parameter", "LP-04-snapshot-cutoff", "command or parameters differ"),
        ("over-tolerance", "LP-04-mute-a", "abs error"),
        ("negative-zero", "LP-04-mute-a", "Float32 bits differ"),
        ("shifted-calibration", "LP-01-missing", "dry calibration marker"),
        ("bad-step", "LP-06-step", "exactly one 800-frame audio step"),
    )
    for mode, name, diagnostic in negative:
        path = target / mode
        shutil.copytree(target / name, path, dirs_exist_ok=True)
        origin = origin_for(name, None)
        if mode == "shifted-calibration":
            leaf = path / "calibration.wav"
            raw = read_wav(leaf, STEP)
            shifted = bytes(8) + raw[:-8]
            write_wav(leaf, shifted)
            write_json(path / "calibration.json", synthetic_receipt("editor", shifted, origin, [], {}))
        elif mode in ("missing-frame", "over-tolerance", "negative-zero"):
            leaf = path / "master.wav"
            data = bytearray(read_wav(leaf, rounded_frames(CASES[name].frames)))
            if mode == "missing-frame":
                del data[-8:]
            elif mode == "over-tolerance":
                struct.pack_into("<f", data, 0, struct.unpack_from("<f", data)[0] + 1e-4)
            else:
                struct.pack_into("<I", data, 3200 * 8, 0x80000000)
            write_wav(leaf, data)
        else:
            leaf = path / "report.json"
            report = load_json(leaf)
            if mode == "wrong-frame":
                report["actions"][1]["actual_frame"] += 1
            elif mode == "missing-action":
                report["actions"].pop()
            elif mode == "wrong-parameter":
                report["actions"][0]["action"]["duration_frames"] = 1599
            else:
                report["actions"][2]["state"]["mock_frames"] -= 1
            write_json(leaf, report)
        try:
            verify(root, path, name, "editor", origin)
        except ValueError as error:
            require(diagnostic in str(error), f"{mode}: unexpected rejection {error}")
            print(f"synthetic {mode} REJECTED ({diagnostic})")
        else:
            raise ValueError(f"{mode}: invalid evidence was accepted")
    print(f"self-test: {len(CASES)} synthetic cases passed, {len(negative)} corrupt captures rejected")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)
    generator = sub.add_parser("generate", help="generate Float32 inputs, truth and event fingerprints")
    generator.add_argument("--out", type=Path, default=DEFAULT)
    plan = sub.add_parser("plan", help="print an absolute-frame v2 action plan")
    verify_cmd = sub.add_parser("verify", help="verify an independently captured case")
    for command in (plan, verify_cmd):
        command.add_argument("--case", choices=CASES, required=True)
        command.add_argument("--origin", type=int, help="predetermined source origin in capture frames")
    plan.add_argument("--calibration", action="store_true", help="omit case commands for the separate dry run")
    plan.add_argument("--out", type=Path, help="write UTF-8 JSON to a file instead of stdout")
    verify_cmd.add_argument("--host", choices=("editor", "player"), required=True)
    verify_cmd.add_argument("--fixtures", type=Path, default=DEFAULT)
    verify_cmd.add_argument("--capture", type=Path, required=True)
    test = sub.add_parser("self-test", help="verify synthetic positives and injected failures")
    test.add_argument("--fixtures", type=Path, default=DEFAULT)
    test.add_argument("--out", type=Path, default=DEFAULT.parent / "synthetic")
    args = parser.parse_args()
    try:
        if args.command == "generate":
            generate(args.out)
        elif args.command == "self-test":
            self_test(args.fixtures, args.out)
        else:
            origin = origin_for(args.case, args.origin)
            if args.command == "plan":
                actions = [] if args.calibration else absolute_actions(CASES[args.case], origin)
                value = {"version": 2, "calibration_origin_frame": origin, "actions": actions}
                if args.out:
                    write_json(args.out, value)
                else:
                    print(json_bytes(value).decode(), end="")
            else:
                verify(args.fixtures, args.capture, args.case, args.host, origin)
    except (OSError, ValueError, KeyError, TypeError, struct.error) as error:
        print(f"FAIL: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
