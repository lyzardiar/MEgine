#!/usr/bin/env python3
"""Check CanvasGroup fixtures, or run the fixed Editor/Player candidate serially."""

import argparse
import hashlib
import json
import math
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PACK = Path("assets/canvas-group")
REPROS = ROOT / PACK / "repros"
PROOF = ROOT / "tmp/docs-artifacts/testing-batches/canvas-group"
SIZES = {"720p": (1280, 720), "540p": (960, 540)}
SCROLLS = {"S2_UnderB_Scroll": 128, "S4_Interact_Scroll": 200, "S4_Raycast_Scroll": 200}
LEGACY = {"canvas-2d-mvp": ("", 2), "canvas-mask-scroll-input": ("controls_flow.ron", 10),
          "canvas-focus-navigation": ("main-focus-events.ron", 12)}
GROUP_PREFIX = ("Canvas focus: ", "Canvas click: ", "Canvas value-changed: ", "Canvas cancel: ")
EVENT = re.compile(r"(Press|Release|Move|Wheel)\((\d+(?:\.\d+)?), (\d+(?:\.\d+)?)")
ENTITY = re.compile(r'stable_id: (\d+), name: "([^"]+)", tag: "", parent_id: (?:Some\((\d+)\)|None), sibling_index: (\d+)')
RECT = re.compile(r'anchored_position: \(([-.\d]+), ([-.\d]+)\), size_delta: \(([-.\d]+), ([-.\d]+)\)')
STEP = re.compile(r'Canvas step: index=(\d+) entity=(None|"[^"]+") mode=(\w+) size=(\d+)x(\d+) bounds=.* clicks=(\d+) value_changes=(\d+) submits=(\d+) missing_diagnostics=(\d+)')
CLICK = re.compile(r'Canvas click: button="([^"]+)" count=(\d+)')
BUTTON = re.compile(r'Canvas button: step=(\d+) entity="([^"]+)" enabled=\w+ clicks=(\d+)')
INPUT = re.compile(r'Canvas input: step=(\d+) entity="S5_Name_Input" text=("[^"]*") caret=\S+ preedit=("[^"]*") submits=(\d+)')
SCROLL = re.compile(r'Canvas scroll: step=(\d+) entity="([^"]+)" normalized=\[([^,]+), ([^\]]+)\]')
CONTROL = re.compile(r'Canvas (?:slider|dropdown): entity="([^"]+)" value=([^ ]+).* count=(\d+)')
CONTROL_NAMES = ("Slider_Interact", "Slider_Raycast", "Dropdown_Interact", "Dropdown_Raycast")
INVALID = "Canvas cancel: reason=ReceiverInvalid"


def equal(actual, expected, context):
    if actual != expected:
        raise ValueError(f"{context}: expected {expected!r}, got {actual!r}")


def near(actual, expected, context):
    if not math.isclose(actual, expected, rel_tol=0.0, abs_tol=0.0001):
        raise ValueError(f"{context}: expected {expected}, got {actual}")


def json_file(path):
    return json.loads(path.read_text(encoding="utf-8"))


def steps(kind, label):
    prefix = "G" if kind == "events" else "C"
    pattern = re.compile(rf"\s+(.+), // {prefix}(\d+)")
    path = REPROS / f"{kind}-{label}.ron"
    rows = [(int(match[2]), match[1]) for line in path.read_text(encoding="utf-8").splitlines()
            if (match := pattern.fullmatch(line))]
    expected = 23 if prefix == "G" else 31
    equal([index for index, _ in rows], list(range(1, expected + 1)), path.name)
    return [events for _, events in rows]


def scene_records(path):
    source = path.read_text(encoding="utf-8")
    matches = list(ENTITY.finditer(source))
    equal(len({m[1] for m in matches}), len(matches), f"{path.name} distinct stable IDs")
    return {int(m[1]): (m[2], int(m[3]) if m[3] else None, int(m[4]),
                        source[m.end():matches[i + 1].start() if i + 1 < len(matches) else len(source)])
            for i, m in enumerate(matches)}


def static_checks():
    files = sorted(path for path in (ROOT / PACK).rglob("*") if path.is_file())
    payloads = {path for path in files if path.suffix != ".meta"}
    equal({path.with_suffix("") for path in files if path.suffix == ".meta"}, payloads, "sidecar set")
    guids = set()
    for path in payloads:
        meta = path.with_name(path.name + ".meta").read_text(encoding="utf-8")
        match = re.search(r"guid: \(\(([\d, ]+)\)\)", meta)
        if not match:
            raise ValueError(f"missing GUID in {path.name}")
        guid = bytes(map(int, match[1].split(",")))
        equal(len(guid), 16, path.name)
        if guid in guids:
            raise ValueError(f"duplicate GUID in {path.name}")
        guids.add(guid)
        importer = "Scene" if ".mscene." in path.name else "Script" if path.suffix == ".js" else "Raw"
        equal(f"importer: {importer}," in meta, True, path.name)
        equal(path.suffix in {".ron", ".js", ".json"}, True, f"fixture type {path.name}")

    main = scene_records(ROOT / PACK / "scenes/Main.mscene.ron")
    expected = {
        1: (None, 0), 10: (None, 1), 101: (10, 5), 102: (10, 6), 103: (102, 0),
        201: (10, 7), 202: (10, 8), 203: (202, 0), 210: (10, 9), 211: (210, 0),
        212: (211, 0), 213: (212, 0), 220: (10, 10), 221: (220, 0), 300: (10, 11),
        301: (10, 12), 310: (10, 13), 311: (310, 0), 320: (310, 1), 321: (320, 0),
        322: (320, 1), 330: (310, 2), 331: (330, 0), 332: (330, 1), 340: (330, 2),
        341: (340, 0), 342: (340, 1), 405: (10, 14), 400: (10, 15), 401: (400, 0),
        402: (401, 0), 403: (402, 0), 404: (403, 0), 420: (10, 16), 410: (10, 17),
        411: (410, 0), 412: (411, 0), 413: (412, 0), 414: (413, 0), 500: (10, 18),
        501: (500, 0), 504: (500, 1), 510: (500, 2), 530: (10, 19),
        **{i: (10, i - 11) for i in range(11, 16)}, **{i: (10, i - 580) for i in range(600, 605)},
    }
    equal({key: row[1:3] for key, row in main.items()}, expected, "Main stable IDs and parent/sibling order")
    bounds = {10: (0, 0, 1280, 720)}
    for key, (_, parent, _, record) in main.items():
        if key in (1, 10):
            continue
        rect = RECT.search(record)
        if not rect:
            raise ValueError(f"missing fixed rectangle on entity {key}")
        x, y, width, height = map(float, rect.groups())
        px, py, _, _ = bounds[parent]
        bounds[key] = (px + x, py - y, width, height)
        equal(all(v % 4 == 0 for v in bounds[key]), True, f"{key} logical snap")
    expected_bounds = {
        101: (48, 80, 304, 96), 103: (160, 80, 192, 96),
        201: (432, 80, 184, 96), 203: (432, 80, 184, 96),
        211: (640, 80, 184, 192), 212: (640, 80, 184, 320), 213: (656, 96, 152, 64),
        221: (640, 80, 184, 192), 311: (1064, 96, 160, 64), 321: (872, 96, 80, 64),
        322: (960, 96, 88, 64), 331: (872, 192, 80, 64), 332: (960, 192, 256, 64),
        341: (872, 268, 80, 64), 342: (960, 268, 256, 64), 403: (48, 384, 320, 312),
        404: (64, 400, 288, 64), 413: (48, 520, 320, 312), 414: (64, 536, 288, 64),
        501: (528, 408, 352, 56), 504: (528, 480, 352, 56), 510: (528, 552, 352, 56),
        530: (984, 552, 248, 56), 601: (48, 672, 88, 36), 604: (360, 672, 88, 36),
    }
    for key, expected_bound in expected_bounds.items():
        equal(bounds[key], expected_bound, f"{key} solved fixture coordinates")
    for key, a, i, b, ignore in ((102, 0., True, True, False), (202, .6, False, True, False), (220, .5, False, False, False),
                                 (310, .5, False, False, False), (320, .5, True, True, False), (330, .8, True, True, True),
                                 (340, .5, True, True, False), (510, 1., True, True, True)):
        expected_group = (f"alpha: {a}, interactable: {str(i).lower()}, blocks_raycasts: {str(b).lower()}, "
                          f"ignore_parent_groups: {str(ignore).lower()}")
        equal(expected_group in main[key][3], True, f"{key} authored CanvasGroup")
    for table in (main, scene_records(ROOT / PACK / "scenes/Controls.mscene.ron")):
        for key, (_, parent, _, record) in table.items():
            if parent is not None:
                equal(parent in table, True, f"{key} parent")
            if "sprite_guid:" in record or "sprite_path:" in record:
                raise ValueError(f"external image in fixture entity {key}")
            if script := re.search(r'script_guid: Some\((\(\([\d, ]+\)\))\), script_path: "([^"]+)"', record):
                equal(script[1] in (ROOT / (script[2] + ".meta")).read_text(encoding="utf-8"), True, f"{key} script binding")
    for key, field, frame in ((400, "false", 13), (410, "true", 17), (500, None, 21)):
        record = main[key][3]
        equal(f'name: "tripAtFrame", value: I32({frame})' in record, True, f"{key} engine frame")
        if field is not None:
            equal(f'name: "disableRaycastsOnly", value: Bool({field})' in record, True, f"{key} gate")

    for kind in ("events", "controls"):
        for index, (wide, small) in enumerate(zip(steps(kind, "720p"), steps(kind, "540p"), strict=True), 1):
            equal(EVENT.sub(lambda m: f"{m[1]}(x, y", wide), EVENT.sub(lambda m: f"{m[1]}(x, y", small), f"{kind} {index} events")
            for a, b in zip(EVENT.findall(wide), EVENT.findall(small), strict=True):
                for x, y in zip(a[1:], b[1:], strict=True):
                    equal(float(x) * 0.75, float(y), f"{kind} {index} coordinate scale")

    groups = json_file(REPROS / "group-truth.json")
    controls = json_file(REPROS / "controls-truth.json")
    equal([row["step"] for row in groups], list(range(24)), "G0–G23 truth")
    equal(sum(len(row["logs"]) for row in groups), 28, "G event count")
    equal([row["step"] for row in groups if INVALID in row["logs"]], [13, 17], "G invalidation steps")
    equal([row["step"] for row in controls if row.get("invalid")], [3, 10, 17, 24], "C invalidation steps")
    for row in groups + controls:
        equal(row["engine_frame"], row["step"], "engine frame mapping for explicit --frames 0")
    print(f"PASS static: {len(main)} Main entities, {len(payloads)} unique sidecar pairs, 23 G + 31 C steps per size, 28 G events")
    return groups, {row["step"]: row for row in controls}


class Candidate:
    def __init__(self):
        PROOF.mkdir(parents=True, exist_ok=True)
        self.calls = []

    def run(self, label, args):
        command = list(map(str, args))
        path = PROOF / f"{label}.log"
        with path.open("wb") as output:
            process = subprocess.run(command, cwd=ROOT, stdout=output, stderr=subprocess.STDOUT, check=False)
        self.calls.append({"name": label, "args": command, "exit": process.returncode})
        (PROOF / "exit-codes.json").write_text(json.dumps(self.calls, indent=2) + "\n", encoding="utf-8")
        if process.returncode:
            raise ValueError(f"{label} exited {process.returncode}; {path.relative_to(ROOT)}")
        return path.read_text(encoding="utf-8", errors="replace").splitlines()


def trace(lines):
    frames, controls = [], {}
    events, callbacks = [], [0] * 4
    log_start = 0
    for line in lines:
        if line.startswith(GROUP_PREFIX):
            events.append(line)
        if match := CONTROL.fullmatch(line):
            key = CONTROL_NAMES.index(match[1])
            callbacks[key] += 1
            equal(int(match[3]), callbacks[key], f"{match[1]} callback ordinal")
        elif match := STEP.fullmatch(line):
            step, focus, mode, w, h, clicks, values, submits, _ = match.groups()
            equal(int(step), len(frames), "Player script step")
            frames.append({"step": int(step), "focus": None if focus == "None" else json.loads(focus), "mode": mode,
                           "size": (int(w), int(h)), "clicks": int(clicks), "value_changes": int(values), "submits": int(submits),
                           "input": None, "scroll": {}, "buttons": {}, "logs": events[log_start:],
                           "callbacks": callbacks[:], "invalid": events[log_start:].count(INVALID)})
            log_start = len(events)
        elif match := SCROLL.fullmatch(line):
            frames[int(match[1])]["scroll"][match[2]] = float(match[4])
        elif match := INPUT.fullmatch(line):
            frames[int(match[1])]["input"] = (json.loads(match[2]), json.loads(match[3]), int(match[4]))
        elif match := BUTTON.fullmatch(line):
            frames[int(match[1])]["buttons"][match[2]] = int(match[3])
        elif line.startswith("Canvas standard state: "):
            row = json.loads(line.removeprefix("Canvas standard state: "))
            controls[row["frame"]] = row
    equal(log_start, len(events), "unassigned Player events")
    return frames, controls, events


def write_player_checks(label, rows, inputs):
    """Keep the input frames from the authored replay. Add pre-tick checkpoints where inputs already committed."""
    width, _ = SIZES[label]
    checks = {7: 0, 13: 1, 14: 1, 15: 1, 17: 2, 18: 2, 19: 2}
    lines = ["CanvasAcceptance(frames: ["]
    for index, input_frame in enumerate(inputs, 1):
        check = ""
        if index in checks:
            scroll_index = checks[index]
            name, overflow = list(SCROLLS.items())[scroll_index]
            offset = rows[index]["offsets"][scroll_index]
            physical = offset * width / 1280
            normalized = 1 - offset / overflow
            check = f'(id: "G{index}", scroll: Some(("{name}", {overflow}.0, {physical}, {normalized})))'
        lines.append(f"    (input: {json.dumps('[' + input_frame + ']')}, checks: [{check}]),")
    path = PROOF / f"player-{label}-checkpoints.ron"
    path.write_text("\n".join(lines + ["])", ""]), encoding="utf-8")
    return path


def check_groups(lines, groups, size):
    frames, _, sequence = trace(lines)
    equal(len(frames), len(groups), "Player G frames")
    equal(sequence, [line for row in groups for line in row["logs"]], "Player exact 28-line G sequence")
    expected_buttons = {entry[0]: 0 for entry in scene_records(ROOT / PACK / "scenes/Main.mscene.ron").values() if "ui_button:" in entry[3]}
    for actual, expected in zip(frames, groups, strict=True):
        step = expected["step"]
        for key in ("step", "focus", "mode", "logs"):
            equal(actual[key], expected[key], f"Player G{step} {key}")
        equal(actual["size"], size, f"Player G{step} viewport")
        equal(actual["input"], (expected["text"], expected["preedit"], 0), f"Player G{step} IME preedit/commit")
        equal(actual["value_changes"], int(step >= 20), f"Player G{step} input callback total")
        for line in expected["logs"]:
            if match := CLICK.fullmatch(line):
                expected_buttons[match[1]] = int(match[2])
        equal(actual["buttons"], expected_buttons, f"Player G{step} all button counters")
        for (name, overflow), offset in zip(SCROLLS.items(), expected["offsets"], strict=True):
            near(actual["scroll"][name], 1 - offset / overflow, f"Player G{step} {name} normalized")
    equal(sum(line.startswith("Canvas checkpoint G") and line.endswith(" PASS") for line in lines), 7, "Player G logical/physical offsets")
    return sequence


def check_controls(lines, expected, size):
    frames, states, _ = trace(lines)
    equal(len(frames), 32, "Player C0–C31 frames")
    for actual in frames:
        step = actual["step"]
        row = expected.get(step, {})
        equal(actual["size"], size, f"Player C{step} viewport")
        equal(actual["invalid"], row.get("invalid", 0), f"Player C{step} cancel count")
        state = states[step]
        popup = state["popup"]
        actual.update(popup=None if popup is None else CONTROL_NAMES[2 + popup[0]],
                      highlight=None if popup is None else popup[3], values=state["sliders"] + state["dropdowns"],
                      under=[actual["buttons"][name] for name in ("Under_Interact", "Under_Raycast")])
        for key, value in row.items():
            if key == "engine_frame":
                continue  # Player trace identifies replay steps; --frames 0 advances one engine frame per entry.
            if key == "lost_focus":
                equal(actual["focus"] == value, False, f"Player C{step} retained disabled focus")
            else:
                equal(actual[key], value, f"Player C{step} {key}")


def capture_pixels(path, size):
    from PIL import Image
    with Image.open(path) as source:
        equal(source.size, size, path.name)
        return source.convert("RGBA")


def pixels(image, point):
    return image.getpixel(tuple(axis * image.width // 1280 for axis in point))


def group_pixels(editor_output, label):
    size = SIZES[label]
    probes = [((1144, 128), (300, 690)), ((912, 128), (92, 690)), ((912, 224), (404, 690)), ((912, 300), (196, 690))]
    receipt = []
    for step in ("G0", "G23"):
        editor = capture_pixels(editor_output / f"editor-{label}-{step}.png", size)
        player = capture_pixels(PROOF / f"player-{label}-{step}.png", size)
        for host, image in (("editor", editor), ("player", player)):
            equal(pixels(image, (256, 128)), (32, 160, 240, 255), f"{host} {label} {step} invisible hot zone")
            equal(pixels(image, (104, 128)), pixels(image, (256, 128)), f"{host} {label} {step} base")
            for scene, calibration in probes:
                a, b = pixels(image, scene), pixels(image, calibration)
                if max(abs(x - y) for x, y in zip(a, b, strict=True)) > 1:
                    raise ValueError(f"{host} {label} {step} alpha at {scene}: {a} vs {b}")
                receipt.append({"host": host, "step": step, "point": scene, "rgba": a, "reference": b})
        for scene, calibration in probes:
            for point in (scene, calibration):
                equal(pixels(editor, point), pixels(player, point), f"{label} {step} Editor/Player pixel {point}")
    (PROOF / f"pixels-{label}.json").write_text(json.dumps(receipt, indent=2) + "\n", encoding="utf-8")


def prefix(path, inputs, count):
    path.write_text("[\n" + "".join(f"    {event},\n" for event in inputs[:count]) + "]\n", encoding="utf-8")
    return path


def controls_pixels(candidate, command, editor_output, label):
    size = SIZES[label]
    inputs = steps("controls", label)
    points = {"Interact": (1016, 196), "Raycast": (1016, 428)}
    samples = {}
    for step in (0, 14, 17, 20, 24, 30, 31):
        label_step = f"player-{label}-C{step}"
        replay = prefix(PROOF / f"{label_step}.ron", inputs, step)
        candidate.run(label_step, [*command, "--canvas-event-script", replay, "--headless-capture", PROOF / f"{label_step}.png"])
        for host, path in (("editor", editor_output / f"editor-{label}-C{step}.png"), ("player", PROOF / f"{label_step}.png")):
            image = capture_pixels(path, size)
            samples[host, step] = {name: pixels(image, point) for name, point in points.items()}
    (PROOF / f"controls-pixels-{label}.json").write_text(
        json.dumps([{"host": host, "step": step, **rgba} for (host, step), rgba in samples.items()], indent=2) + "\n", encoding="utf-8")
    for host in ("editor", "player"):
        initial = samples[host, 0]
        equal(samples[host, 17]["Interact"], initial["Interact"], f"{host} {label} C17 closed popup pixels")
        for name, steps_open in (("Interact", (14,)), ("Raycast", (20, 24, 30))):
            for step in steps_open:
                if max(abs(a - b) for a, b in zip(samples[host, step][name], initial[name], strict=True)) < 8:
                    raise ValueError(f"{host} {label} C{step} {name} popup pixels unchanged")


def player_command(binary, project, scene, size):
    return [binary, "--project", project, "--scene", scene, "--width", size[0], "--height", size[1], "--frames", 0]


def legacy_checks(candidate, player, baseline, editor_output):
    project = editor_output / "project"
    for name, (repro, count) in LEGACY.items():
        scene = Path("assets") / name / "scenes/Main.mscene.ron"
        if repro:
            source = ROOT / scene.parent.parent / "repros" / repro
            lines = source.read_text(encoding="utf-8-sig").splitlines()
            events = [line.split("//", 1)[0].strip() for line in lines]
            events = [line.removesuffix(",") for line in events if line and line not in {"[", "]"}]
            if name == "canvas-mask-scroll-input":
                events = [match[0] for line in events for match in re.finditer(r"(?:Press|Move|Release)\([^)]*\)", line)]
        else:
            events = ["Press(640.0, 665.0)", "Release(640.0, 665.0)"]
        event_script = prefix(PROOF / f"legacy-{name}.ron", events, count)
        expected = None
        variants = [("original", player, project, scene), ("reopened", player, project, scene.with_name("RoundTrip.mscene.ron"))]
        if baseline:
            variants.append(("baseline", baseline, ROOT, scene))
        for label, binary, root, source in variants:
            command = player_command(binary, root, source, SIZES["720p"])
            label = f"legacy-{name}-{label}"
            initial, final = (PROOF / f"{label}-{phase}.png" for phase in ("initial", "final"))
            candidate.run(label + "-initial", [*command, "--headless-capture", initial])
            final_lines = candidate.run(label + "-final", [*command, "--canvas-event-script", event_script, "--headless-capture", final])
            state = ([line for line in final_lines if line.startswith((*GROUP_PREFIX, "Canvas step: ", "Canvas scroll: "))],
                     capture_pixels(initial, SIZES["720p"]), capture_pixels(final, SIZES["720p"]))
            if expected is None:
                if state[1] == state[2] or not any(line.startswith("Canvas click: ") for line in state[0]):
                    raise ValueError(f"{name} legacy replay did not change pixels and dispatch a click")
                expected = state
            else:
                equal(state[0], expected[0], f"{label} focus and input trace")
                equal(state[1] == expected[1] and state[2] == expected[2], True, f"{label} first and final pixels")


def sha(path):
    with path.open("rb") as source:
        return hashlib.file_digest(source, "sha256").hexdigest()


def verify(editor, player, baseline, groups, controls):
    candidate = Candidate()
    editor_output = PROOF / "editor"
    discovery = {"commit": subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip(),
                 "editor": [str(editor), sha(editor)], "player": [str(player), sha(player)],
                 "baseline_player": None if baseline is None else [str(baseline), sha(baseline)]}
    (PROOF / "candidate.json").write_text(json.dumps(discovery, indent=2) + "\n", encoding="utf-8")
    (PROOF / "pending-desktop.txt").write_text(
        "CG-02 physical mouse release outside the Editor window; one undo.\n"
        "CG-10 Windows native IME candidate dismissal on the invalidating frame.\n"
        "Physical gamepad navigation and confirm under B=false; compare with C12–C31.\n", encoding="utf-8")
    editor_log = candidate.run("editor", [editor, "--nographics", "--verify-canvas-group", editor_output])
    coverage = {int(case) for line in editor_log if line.startswith("CanvasGroup Editor") and " PASS:" in line
                for case in re.findall(r"CG-(\d+)", line)}
    equal(coverage, set(range(1, 13)), "Editor CG-01–CG-12 coverage")
    streams = {}
    project = editor_output / "project"
    for label, size in SIZES.items():
        command = player_command(player, project, PACK / "scenes/Main.mscene.ron", size)
        empty = prefix(PROOF / f"player-{label}-G0.ron", [], 0)
        candidate.run(f"player-{label}-G0", [*command, "--canvas-event-script", empty, "--headless-capture", PROOF / f"player-{label}-G0.png"])
        replay = write_player_checks(label, groups, steps("events", label))
        logs = candidate.run(f"player-{label}-G23", [*command, "--canvas-event-script", replay, "--headless-capture", PROOF / f"player-{label}-G23.png"])
        streams[label] = check_groups(logs, groups, size)
        observed = json_file(editor_output / f"editor-{label}-group.json")
        equal([line for row in observed for line in row["logs"]], streams[label], f"Editor/Player {label} event sequence")
        group_pixels(editor_output, label)
        command = player_command(player, project, PACK / "scenes/Controls.mscene.ron", size)
        logs = candidate.run(f"player-{label}-controls", [*command, "--canvas-event-script", REPROS / f"controls-{label}.ron",
                                                        "--headless-capture", PROOF / f"player-{label}-controls.png"])
        check_controls(logs, controls, size)
        controls_pixels(candidate, command, editor_output, label)
        print(f"PASS {label}: Editor/Player G0–G23, 28 events, 7 scroll checkpoints, C0–C31, calibrated pixels")
    equal(streams["720p"], streams["540p"], "identical 720p and 540p G event order")
    legacy_checks(candidate, player, baseline, editor_output)
    description = "and pre-CanvasGroup Player" if baseline else "(pre-CanvasGroup Player comparison pending)"
    print(f"PASS CG-12: three legacy samples before and after Editor round trip {description}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--verify", action="store_true", help="run the GPU candidate serially")
    parser.add_argument("--editor", type=Path, default=ROOT / "target/release/me-editor.exe")
    parser.add_argument("--player", type=Path, default=ROOT / "target/release/me-player.exe")
    parser.add_argument("--baseline-player", type=Path, help="optional pre-CanvasGroup candidate for legacy comparison")
    options = parser.parse_args()
    groups, controls = static_checks()
    if options.verify:
        verify(options.editor.resolve(strict=True), options.player.resolve(strict=True),
               options.baseline_player.resolve(strict=True) if options.baseline_player else None, groups, controls)


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, KeyError, IndexError) as error:
        sys.exit(f"CanvasGroup FAIL: {error}")
