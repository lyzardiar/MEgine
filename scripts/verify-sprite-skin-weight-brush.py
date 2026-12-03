#!/usr/bin/env python3
"""Verify the Sprite Skin 2D weight brush with one frozen candidate (Pillow and blake3)."""

import argparse
from copy import deepcopy
from decimal import Decimal
import json
import math
import os
from pathlib import Path
import re
import runpy
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory
from uuid import UUID

from blake3 import blake3
from PIL import Image


ROOT = Path(__file__).resolve().parents[1]
BASE = runpy.run_path(str(Path(__file__).with_name("verify-sprite-skinning-2d.py")))
RIG = BASE["RIG"]
SCENE = BASE["scene"]("Bend")
ARTIFACTS = ROOT / "tmp/docs-artifacts"
SIZE = (320, 180)
TICKS = (0, 30)
STATES = ("hover", "drag", "cancel", "invalid")
EPS = 1e-6
POSITIONS = ((0, 0), (8, 0), (16, 0), (0, 8), (8, 8), (16, 8))
INDICES = (0, 3, 4, 0, 4, 1, 1, 4, 5, 1, 5, 2)
UV = tuple((x / 16, y / 8) for x, y in POSITIONS)
ZERO = (0, 0.0)
ROOT_ONLY = ((1, 1.0), ZERO, ZERO, ZERO)
HALF = ((1, .5), (2, .5), ZERO, ZERO)
FOREARM_ONLY = ((2, 1.0), ZERO, ZERO, ZERO)
BEFORE = (ROOT_ONLY, HALF, FOREARM_ONLY, ROOT_ONLY, HALF, FOREARM_ONLY)
AFTER = (HALF, ((1, .25), (2, .75), ZERO, ZERO), *BEFORE[2:])
SCREEN_F0 = tuple((160 + 2.5 * x, 80 + 2.5 * y) for x, y in POSITIONS)
SCREEN_F30 = {
    "before": ((160, 80), (175, 85), (170, 70), (160, 100), (185, 95), (190, 70)),
    "after": ((165, 95), (172.5, 87.5), (170, 70), (160, 100), (185, 95), (190, 70)),
}
PROBES = {
    (168, 90): (BASE["RED"], BASE["GREEN"]),
    (173, 85): (BASE["RED"], BASE["CYAN"]),
    (180, 76): (BASE["CYAN"], BASE["CYAN"]),
    (164, 84): (BASE["BLUE"], BASE["BLUE"]),
}
FAULTS = {
    "nan": (1, "slot 0 must have a finite nonnegative weight"),
    "negative": (1, "slot 0 must have a finite nonnegative weight"),
    "unknown_joint": (99, "slot 0 references an unknown or repeated joint #99"),
    "duplicate_joint": (1, "slot 1 references an unknown or repeated joint #1"),
    "all_zero": (None, "weight sum is 0.000000"),
    "sum_1_6": (None, "weight sum is 1.600000"),
}
SKELETON = {"next_joint_id": 3, "joints": [
    {"id": joint, "name": name, "parent_id": parent,
     "bind_pose": {"translation": [x, 0.0], "rotation_deg": 0.0, "scale": [1.0, 1.0]}}
    for joint, name, parent, x in ((1, "Root", None, 0.0), (2, "Forearm", 1, 1.0))
]}
NUMBER = r"[-+]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][-+]?\d+)?"
INFLUENCES = re.compile(r"\binfluences\s*:\s*\[([^\[\]]*)\]")
SLOT = re.compile(rf"\(\s*joint_id\s*:\s*(\d+)\s*,\s*weight\s*:\s*({NUMBER})\s*,?\s*\)")
RON_TOKEN = re.compile(rf'(?P<comment>//[^\r\n]*|/\*.*?\*/)|(?P<string>"(?:\\.|[^"\\])*")|(?P<number>{NUMBER})|\w+|[^\s]', re.DOTALL)


class Difference(ValueError):
    """An evidence item differs from the fixed fixture or another capture."""


def require(condition, path, detail):
    if not condition:
        raise Difference(f"{path}: {detail}")


def field(data, name, path):
    require(isinstance(data, dict) and name in data, f"{path}.{name}", "missing field")
    return data[name]


def finite_number(value):
    return type(value) is int or (type(value) is float and math.isfinite(value))


def expect(actual, expected, path, tol=0):
    if isinstance(expected, dict):
        for key, value in expected.items():
            expect(field(actual, key, path), value, f"{path}.{key}", tol)
        return
    if isinstance(expected, (list, tuple)):
        require(isinstance(actual, (list, tuple)), path, "expected a sequence")
        require(len(actual) == len(expected), path, f"expected {len(expected)} items, got {len(actual)}")
        for index, (value, wanted) in enumerate(zip(actual, expected)):
            expect(value, wanted, f"{path}[{index}]", tol)
        return
    if isinstance(expected, float):
        matches = finite_number(actual) and expected - tol <= actual <= expected + tol
    else:
        matches = type(actual) is type(expected) and actual == expected
    require(matches, path, f"expected {expected!r}, got {actual!r}")


def load_json(path):
    try:
        return json.loads(BASE["read"](path))
    except (OSError, ValueError) as error:
        raise Difference(f"{path}: {error}") from error


def check_weights(actual, expected, path):
    require(isinstance(actual, list) and len(actual) == len(expected), path, "expected six rows of weights")
    for index, (slots, wanted) in enumerate(zip(actual, expected)):
        expect(slots, wanted, f"{path}[{index}]", 0 if wanted == BEFORE[index] else EPS)
        expect(sum(weight for _, weight in slots), 1.0, f"{path}[{index}].sum", EPS)


def check_vertices(vertices, hover=False):
    path = "report.json.hover.vertices" if hover else "report.json.vertices"
    require(isinstance(vertices, list) and len(vertices) == 6, path, "expected six indexed vertices")
    distances = (0, 8, 16, 8, math.sqrt(128), math.sqrt(320)) if hover else (0, 0, 8, 8, 8, math.sqrt(128))
    for index, (row, pos, distance, before, after) in enumerate(zip(vertices, POSITIONS, distances, BEFORE, AFTER)):
        changed = index == 0 or (not hover and index == 1)
        entry = f"{path}[{index}]"
        expect(row, {"index": index, "pos_px": tuple(map(float, pos)), "distance": float(distance),
                     "alpha": .5 if changed else 0.0, "before": before, "after": after if changed else before,
                     "changed": changed}, entry, EPS)
        if changed:
            expect(sum(weight for _, weight in row["after"]), 1.0, f"{entry}.after.sum", EPS)
        else:
            expect(row["after"], row["before"], f"{entry}.after")


def read_rig(path, expected):
    text = BASE["read"](path)
    matches = list(INFLUENCES.finditer(text))
    require(len(matches) == 6, path, f"expected six influence lists, got {len(matches)}")
    for index, match in enumerate(matches):
        slots_path = f"{path}:vertices[{index}].influences"
        body = match[1]
        slots = list(SLOT.finditer(body))
        require(len(slots) == 4 and not body[:slots[0].start()].strip() and body[slots[-1].end():].strip() in ("", ",")
                and all(body[left.end():right.start()].strip() == "," for left, right in zip(slots, slots[1:])),
                slots_path, "malformed four-slot RON list")
        slots = [(int(slot[1]), float(slot[2])) for slot in slots]
        expect(slots, expected[index], slots_path, EPS if BEFORE[index] != AFTER[index] else 0)
        expect(sum(weight for _, weight in slots), 1.0, f"{slots_path}.sum", EPS)
    # Canonicalize only serialization trivia in the rest of this fixed RON fixture.
    tokens = [Decimal(m[0]) if m.lastgroup == "number" else m[0]
              for m in RON_TOKEN.finditer(INFLUENCES.sub("influences: []", text)) if m.lastgroup != "comment"]
    return [token for i, token in enumerate(tokens) if token != "," or tokens[i + 1:i + 2] not in ([")"], ["]"])]


def check_projects(output):
    before = output / "before/project"
    after = output / "after/project"
    original = ROOT / RIG
    expected_rig = read_rig(original, BEFORE)
    fixture_files = [path.relative_to(ROOT) for path in (ROOT / BASE["PACK"]).rglob("*") if path.is_file() and path != original]
    for project, weights in ((before, BEFORE), (after, AFTER)):
        rig = project / RIG
        expect(read_rig(rig, weights), expected_rig, f"{rig}:non-weight RON tokens")
        for relative in fixture_files:
            path = project / relative
            require(path.read_bytes() == (ROOT / relative).read_bytes(), path, "asset bytes differ from the fixture")
    return before, after


def geometry(path, snapshot, tick, adapter):
    data = load_json(path)
    expect(field(data, "adapter", path), adapter, f"{path}.adapter")
    expect(field(data, "steps", path), tick, f"{path}.steps")
    targets = field(data, "targets", path)
    require(isinstance(targets, list), f"{path}.targets", "expected target list")
    arm = [t for t in targets if isinstance(t, dict) and t.get("name") == "TwoJointArm" and t.get("slot") == 1]
    require(len(arm) == 1, f"{path}.targets", f"expected one TwoJointArm at slot 1, got {len(arm)}")
    target_path = f"{path}.targets[TwoJointArm]"
    expect(arm[0]["slot"], 1, f"{target_path}.slot")
    actual_tick = field(arm[0], "tick", target_path)
    require(finite_number(actual_tick) and actual_tick == tick, f"{target_path}.tick", f"expected {tick!r}, got {actual_tick!r}")
    vertices = field(arm[0], "vertices", target_path)
    require(isinstance(vertices, list) and len(vertices) == 6, f"{target_path}.vertices", "expected six vertices")
    expected = SCREEN_F0 if tick == 0 else SCREEN_F30[snapshot]
    max_error = 0.0
    for i, (vertex, (x, y)) in enumerate(zip(vertices, expected)):
        loc = f"{target_path}.vertices[{i}]"
        require(isinstance(vertex, list) and len(vertex) == 3 and all(finite_number(axis) for axis in vertex),
                loc, "expected three finite world coordinates")
        screen = (160 + 20 * vertex[0], 90 - 20 * vertex[1])
        expect(screen, (float(x), float(y)), f"{loc}.screen_px", .001)
        expect(vertex[2], 0.0, f"{loc}.world_z", .001)
        max_error = max(max_error, abs(screen[0] - x), abs(screen[1] - y))
    return max_error


def verify_pixels(output, adapter):
    frames, errors = {}, {}
    for snapshot in ("before", "after"):
        for tick in TICKS:
            captures = []
            for endpoint in ("editor", "player"):
                stem = output / snapshot / f"{endpoint}-f{tick}"
                errors[f"{snapshot}/{stem.name}"] = geometry(stem.with_suffix(".json"), snapshot, tick, adapter)
                png = stem.with_suffix(".png")
                frame = BASE["image"](png)
                expect(frame.size, SIZE, f"{png}.size")
                captures.append(frame)
            difference = rgba_delta(*captures)
            require(difference["pixels"] == 0, f"{snapshot}/F{tick} Editor vs Player", pixel_detail(difference))
            frames[snapshot, tick] = captures[0]
    for tick in TICKS:
        difference = rgba_delta(frames["before", tick], frames["after", tick])
        if tick == 0:
            require(difference["pixels"] == 0, "before vs after F0", pixel_detail(difference))
        else:
            require(difference["pixels"] > 0, "before vs after F30", "expected an edit-dependent RGBA difference")
    for i, snapshot in enumerate(("before", "after")):
        frame = frames[snapshot, 30]
        for point, samples in PROBES.items():
            pixel = frame.getpixel(point)
            loc = f"{snapshot}/F30 pixel {point}"
            expect(pixel[:3], tuple(map(float, samples[i][:3])), f"{loc}.rgb", 1)
            expect(pixel[3], 255, f"{loc}.alpha")
    return {"max_screen_error_px": errors, "changed_f30_pixels": difference["pixels"],
            "first_f30_change": difference["first"]}


def rgba_delta(actual, expected):
    left, right = actual.tobytes(), expected.tobytes()
    first = None
    count = 0
    if left != right:
        for offset in range(0, len(left), 4):
            a, b = left[offset:offset + 4], right[offset:offset + 4]
            if a != b:
                if first is None:
                    index = offset // 4
                    first = {"xy": [index % actual.width, index // actual.width], "rgba": [list(a), list(b)]}
                count += 1
    return {"pixels": count, "first": first}


def pixel_detail(delta):
    first = delta["first"]
    if first is None:
        return "identical RGBA"
    return f"{delta['pixels']} differing RGBA pixels; first at {tuple(first['xy'])}: {first['rgba'][0]} vs {first['rgba'][1]}"


def check_state(state, weights, undo, redo, dirty, path):
    expect(state, {"undo": undo, "redo": redo, "dirty": dirty, "scene_undo": 0, "scene_redo": 0,
                   "scene_dirty": False}, path)
    check_weights(field(state, "weights", path), weights, f"{path}.weights")


def check_projection(observation, viewport, end, radius, guid, path):
    expect(observation, {"radius_px": 8.0, "captured": True, "status": "drag", "joint_id": 2, "rig_guid": guid}, path, EPS)
    mapping = field(observation, "source_to_device", path)
    loc = f"{path}.source_to_device"
    origin = (viewport[0] + 160.0, viewport[1] + 80.0)
    expect(mapping, {"origin": origin, "x_axis": ((end - 160.0) / 8, 0.0), "y_axis": (0.0, radius / 8)}, loc, .001)
    projected = [observation["radius_px"] * math.hypot(*mapping[key]) for key in ("x_axis", "y_axis")]
    expect(projected, (float(radius), float(radius)), f"{loc}.device_radius", .001)


def check_scene(output, scene):
    observations = {}
    for name in STATES:
        path = f"report.json.scene.{name}"
        entry = field(scene, name, "report.json.scene")
        relative = f"scene/{name}.png"
        expect(entry, {"path": relative, "state": name}, path)
        device = field(entry, "device_size", path)
        require(isinstance(device, list) and len(device) == 2 and all(type(axis) is int and axis > 0 for axis in device),
                f"{path}.device_size", "expected two positive integers")
        png = output / relative
        expect(BASE["image"](png).size, tuple(device), f"{relative}.size")
        width = field(entry, "inspector_width", path)
        require(type(width) in (int, float) and 0 < width <= device[0], f"{path}.inspector_width", f"invalid width {width!r}")
        viewport = field(entry, "viewport", path)
        require(isinstance(viewport, list) and len(viewport) == 4 and all(finite_number(axis) for axis in viewport),
                f"{path}.viewport", "expected a finite device rectangle")
        x, y, w, h = viewport
        require(x >= 0 and y >= 0 and w > 0 and h > 0 and x + w <= device[0] + .01 and y + h <= device[1] + .01,
                f"{path}.viewport", f"rectangle {viewport!r} exceeds {device!r}")
        observations[name] = field(entry, "observation", path)
    return observations


def blake3_file(path):
    return blake3(path.read_bytes()).hexdigest()


def rig_guid(rig):
    return str(UUID(bytes=BASE["guid"](BASE["read"](BASE["meta"](rig)), "guid")))


def check_assets(assets, projects):
    for name, project, weights in zip(("before", "after"), projects, (BEFORE, AFTER)):
        scene_hash = f"scene_{name}_hash"
        expect(field(assets, scene_hash, "report.json.assets"), blake3_file(project / SCENE), f"report.json.assets.{scene_hash}")
        path = f"report.json.assets.{name}"
        evidence = field(assets, name, "report.json.assets")
        rig = project / RIG
        meta = BASE["meta"](rig)
        expect(evidence, {"hash_algorithm": "blake3", "rig_hash": blake3_file(rig), "meta_hash": blake3_file(meta),
                          "guid": rig_guid(rig),
                          "skeleton": SKELETON, "indices": INDICES, "positions": tuple(tuple(map(float, p)) for p in POSITIONS),
                          "uv": UV}, path, EPS)
        check_weights(field(evidence, "weights", path), weights, f"{path}.weights")


def diagnostic(message, fragments, path):
    require(isinstance(message, str) and all(fragment.lower() in message.lower() for fragment in fragments),
            path, f"expected {', '.join(fragments)} in {message!r}")


def hex_digest(value, path):
    require(isinstance(value, str) and re.fullmatch(r"[0-9a-f]{64}", value), path, "expected a lowercase 256-bit hex digest")
    return value


def check_faults(output, report, invalid):
    path = "report.json.faults"
    faults = field(report, "faults", "report.json")
    baseline = output / "before/project" / RIG
    clean_hash = blake3_file(baseline)
    meta_hash = blake3_file(BASE["meta"](baseline))
    seen = {clean_hash}
    for name, (joint, reason) in FAULTS.items():
        loc = f"{path}.{name}"
        evidence = field(faults, name, path)
        expected_hash = hex_digest(field(evidence, "before_hash", loc), f"{loc}.before_hash")
        require(expected_hash not in seen, f"{loc}.before_hash", "the invalid fixture duplicates another disk state")
        seen.add(expected_hash)
        expect(evidence, {"scene_save_hash": expected_hash, "after_hash": expected_hash, "meta_hash": meta_hash,
                          "scene": {"captured": False, "undo_len": 0, "redo_len": 0, "dirty": False, "status": "disabled"}}, loc)
        parts = ("InvalidWeights", "vertex 0", "joint None" if joint is None else f"joint Some({joint})", reason)
        diagnostic(field(evidence, "inspector_diagnostic", loc), parts, f"{loc}.inspector_diagnostic")
        diagnostic(field(evidence["scene"], "diagnostic", f"{loc}.scene"), parts, f"{loc}.scene.diagnostic")
        if name == "negative":
            scene_path = "report.json.scene.invalid.observation"
            expect(invalid, {"captured": False, "status": "disabled"}, scene_path)
            diagnostic(field(invalid, "diagnostic", scene_path), parts, f"{scene_path}.diagnostic")

    play_path = f"{path}.play"
    play = field(faults, "play", path)
    expect(play, {"disk_hash": clean_hash, "playing": {"captured": False}}, play_path)
    for name in ("before", "stopped"):
        check_state(field(play, name, play_path), AFTER, 1, 0, True, f"{play_path}.{name}")

    conflict_path = f"{path}.external_disk"
    conflict = field(faults, "external_disk", path)
    changed = hex_digest(field(conflict, "external_hash", conflict_path), f"{conflict_path}.external_hash")
    require(changed not in seen, f"{conflict_path}.external_hash", "the external change did not create a distinct disk state")
    expect(field(conflict, "after_hash", conflict_path), changed, f"{conflict_path}.after_hash")
    for key in ("stroke_diagnostic", "save_diagnostic"):
        diagnostic(field(conflict, key, conflict_path), ("reload",), f"{conflict_path}.{key}")
    for name in ("before", "after_stroke", "after_save"):
        check_state(field(conflict, name, conflict_path), AFTER, 1, 0, True, f"{conflict_path}.{name}")


def check_editor(output, projects):
    report = load_json(output / "report.json")
    path = "report.json"
    expect(report, {"schema_version": 1, "passed": True, "failures": [], "game_size": SIZE,
                    "checks": {case: {"passed": True} for case in ("WB-01", "WB-02", "WB-03")}}, path)
    adapter = field(report, "adapter", path)
    for key, kind in (("name", str), ("backend", str), ("vendor", int), ("device", int)):
        value = field(adapter, key, f"{path}.adapter")
        require(type(value) is kind and (bool(value.strip()) if kind is str else value >= 0), f"{path}.adapter.{key}", f"invalid identity {value!r}")

    scene = field(report, "scene", path)
    observation = check_scene(output, scene)
    guid = rig_guid(projects[0] / RIG)
    expect(observation["hover"], {"captured": False, "status": "hover", "joint_id": 2, "rig_guid": guid}, "report.json.scene.hover.observation")
    check_vertices(field(observation["hover"], "vertices", "report.json.scene.hover.observation"), hover=True)
    vertices = field(report, "vertices", path)
    check_vertices(vertices)
    expect(field(observation["drag"], "vertices", "report.json.scene.drag.observation"), vertices, "report.json.scene.drag.observation.vertices")
    viewport = scene["drag"]["viewport"]
    check_projection(observation["drag"], viewport, 180, 20, guid, "report.json.scene.drag.observation")
    expect(observation["cancel"], {"captured": False, "status": "cancelled"}, "report.json.scene.cancel.observation")

    math_path = "report.json.math"
    evidence = field(report, "math", path)
    reduced = (BEFORE[0], ((1, .75), (2, .25), ZERO, ZERO), *BEFORE[2:])
    evicted = (((1, 4 / 17), (2, 3 / 17), (3, 1.5 / 17), (5, .5)), *BEFORE[1:])
    for name, expected in (("direct", AFTER), ("resampled", AFTER), ("reduce", reduced), ("eviction", evicted)):
        check_state(field(evidence, name, math_path), expected, 1, 0, True, f"{math_path}.{name}")
    flipped = field(evidence, "zoom_flip", math_path)
    check_projection(flipped, viewport, 120, 40, guid, f"{math_path}.zoom_flip")
    expect(field(flipped, "vertices", f"{math_path}.zoom_flip"), vertices, f"{math_path}.zoom_flip.vertices", EPS)

    history_path = "report.json.history"
    history = field(report, "history", path)
    for names, weights, undo, redo, dirty in (
        (("initial", "transient", "cancel"), BEFORE, 0, 0, False),
        (("commit", "shared_redo"), AFTER, 1, 0, True),
        (("undo", "redo_after_cancel", "redo_after_empty", "shared_undo"), BEFORE, 0, 1, False),
        (("saved",), AFTER, 1, 0, False), (("reopened",), AFTER, 0, 0, False),
    ):
        for name in names:
            check_state(field(history, name, history_path), weights, undo, redo, dirty, f"{history_path}.{name}")
    check_assets(field(report, "assets", path), projects)
    check_faults(output, report, observation["invalid"])
    return adapter


class Candidate:
    def __init__(self, binary_dir, output):
        self.output = output
        self.binaries = {}
        self.commands = []
        for name in ("me-editor", "me-cli", "me-player"):
            path = binary_dir / (name + (".exe" if os.name == "nt" else ""))
            require(path.is_file(), path, "missing frozen candidate program")
            self.binaries[name] = {"path": str(path), "sha256": BASE["digest"](path)}

    def invoke(self, program, label, *args):
        argv = [self.binaries[program]["path"], *map(str, args)]
        log = self.output / f"{label}.log"
        with log.open("wb") as stream:
            result = subprocess.run(argv, cwd=ROOT, stdout=stream, stderr=subprocess.STDOUT, check=False,
                                    creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
        self.commands.append({"argv": argv, "log": str(log.relative_to(self.output)), "exit_code": result.returncode})
        if result.returncode:
            detail = f"exit {result.returncode}, see {log}"
            editor_report = self.output / "report.json"
            if program == "me-editor" and editor_report.is_file():
                report = load_json(editor_report)
                if isinstance(report, dict):
                    detail += f", {editor_report}.failures={report.get('failures')!r}"
            raise Difference(f"{label}: {detail}")


def verify_candidate(binary_dir, output):
    output.mkdir(parents=True, exist_ok=True)
    for name in ("report.json", "verification.json", "editor.log", "before", "after", "scene", "input", "faults"):
        path = output / name
        require(not path.exists() and not path.is_symlink(), path, "evidence already exists for this output location")
    summary = {"passed": False, "checks": {}}
    try:
        summary["checks"]["fixture"] = BASE["fixture"]()
        candidate = Candidate(binary_dir, output)
        summary.update(binaries=candidate.binaries, commands=candidate.commands)
        candidate.invoke("me-editor", "editor", "--nographics", "--verify-sprite-skin-weight-brush", output)
        projects = check_projects(output)
        adapter = check_editor(output, projects)
        summary["adapter"] = adapter
        summary["checks"].update({case: "passed" for case in ("WB-01", "WB-02", "WB-03")})
        for snapshot, project in zip(("before", "after"), projects):
            candidate.invoke("me-cli", f"{snapshot}-cook", "cook", project)
            for tick in TICKS:
                stem = output / snapshot / f"player-f{tick}"
                candidate.invoke("me-player", f"{snapshot}/{stem.name}", "--project", project, "--scene", SCENE.as_posix(),
                                 "--width", SIZE[0], "--height", SIZE[1], "--frames", tick,
                                 "--headless-capture", stem.with_suffix(".png"), "--sprite-skin-report", stem.with_suffix(".json"))
        summary["checks"]["WB-04"] = verify_pixels(output, adapter)
        for binary in candidate.binaries.values():
            expect(BASE["digest"](Path(binary["path"])), binary["sha256"], f"{binary['path']}.sha256")
        summary["passed"] = True
    except (OSError, ValueError) as error:
        summary["error"] = str(error)
        print(f"FAIL {error}", file=sys.stderr)
    path = output / "verification.json"
    write_json(path, summary)
    if summary["passed"]:
        print(f"PASS WB-01–04, {summary['checks']['WB-04']['changed_f30_pixels']} changed F30 pixels. {path}")
    return int(not summary["passed"])


def write_json(path, value):
    path.write_text(json.dumps(value, indent=2, allow_nan=False) + "\n", encoding="utf-8")


def mock_evidence(output):
    """Generate the smallest disk evidence that exercises the candidate parsers."""
    adapter = {"name": "Synthetic Adapter", "backend": "Fixture", "vendor": 0, "device": 0}
    rig_sources = []
    for snapshot in ("before", "after"):
        project = output / snapshot / "project"
        pack = BASE["PACK"]
        shutil.copytree(ROOT / pack, project / pack)
        rig = project / RIG
        if snapshot == "after":
            weights = iter(AFTER)
            text = INFLUENCES.sub(lambda _: "influences: [\n" + ",\n".join(
                f"(joint_id: {joint}, weight: {weight},)" for joint, weight in next(weights)) + ",\n]", BASE["read"](rig))
            rig.write_text(text, encoding="utf-8")
        rig_sources.append(rig)
        for tick in TICKS:
            points = SCREEN_F0 if tick == 0 else SCREEN_F30[snapshot]
            vertices = [[(x - 160) / 20, (90 - y) / 20, 0] for x, y in points]
            with Image.new("RGBA", SIZE, BASE["BLACK"]) as frame:
                if tick == 30:
                    for point, samples in PROBES.items():
                        frame.putpixel(point, samples[snapshot == "after"])
                for endpoint in ("editor", "player"):
                    stem = output / snapshot / f"{endpoint}-f{tick}"
                    actual_tick = float(tick) if endpoint == "editor" else tick
                    data = {"adapter": adapter, "steps": tick, "targets": [{"name": "TwoJointArm", "slot": 1, "tick": actual_tick, "vertices": vertices}]}
                    write_json(stem.with_suffix(".json"), data)
                    frame.save(stem.with_suffix(".png"))

    def preview(distances, changed):
        return [{"index": index, "pos_px": pos, "distance": distances[index], "alpha": .5 if index in changed else 0,
                 "changed": index in changed, "before": BEFORE[index], "after": AFTER[index] if index in changed else BEFORE[index]}
                for index, pos in enumerate(POSITIONS)]

    def state(weights, undo=1, redo=0, dirty=True):
        return {"weights": weights, "undo": undo, "redo": redo, "dirty": dirty, "scene_undo": 0, "scene_redo": 0, "scene_dirty": False}

    vertices = preview((0, 0, 8, 8, 8, math.sqrt(128)), (0, 1))
    hover = preview((0, 8, 16, 8, math.sqrt(128), math.sqrt(320)), (0,))
    committed = state(AFTER)
    undone = state(BEFORE, 0, 1, False)
    initial = state(BEFORE, 0, 0, False)
    history = {**dict.fromkeys(("initial", "transient", "cancel"), initial), **dict.fromkeys(("commit", "shared_redo"), committed),
               **dict.fromkeys(("undo", "redo_after_cancel", "redo_after_empty", "shared_undo"), undone),
               "saved": state(AFTER, dirty=False), "reopened": state(AFTER, 0, 0, False)}
    binding = {"joint_id": 2, "rig_guid": rig_guid(rig_sources[0])}
    drag = {**binding, "status": "drag", "captured": True, "radius_px": 8, "vertices": vertices,
            "source_to_device": {"origin": [160, 80], "x_axis": [2.5, 0], "y_axis": [0, 2.5]}}
    math_evidence = {"direct": committed, "resampled": committed,
                     "zoom_flip": {**drag, "source_to_device": {"origin": [160, 80], "x_axis": [-5, 0], "y_axis": [0, 5]}},
                     "reduce": state((BEFORE[0], ((1, .75), (2, .25), ZERO, ZERO), *BEFORE[2:])),
                     "eviction": state((((1, 4 / 17), (2, 3 / 17), (3, 1.5 / 17), (5, .5)), *BEFORE[1:]))}
    faults, assets = {}, {}
    for snapshot, rig, weights in zip(("before", "after"), rig_sources, (BEFORE, AFTER)):
        meta = BASE["meta"](rig)
        assets[f"scene_{snapshot}_hash"] = blake3_file(output / snapshot / "project" / SCENE)
        assets[snapshot] = {"hash_algorithm": "blake3", "rig_hash": blake3_file(rig), "meta_hash": blake3_file(meta),
                            "guid": rig_guid(rig), "skeleton": SKELETON,
                            "indices": INDICES, "positions": POSITIONS, "uv": UV, "weights": weights}
    clean = assets["before"]
    for name, (joint, reason) in FAULTS.items():
        digest = blake3(name.encode()).hexdigest()
        text = f"InvalidWeights at vertex 0 (joint {'None' if joint is None else f'Some({joint})'}): {reason}"
        faults[name] = {"before_hash": digest, "after_hash": digest, "scene_save_hash": digest, "meta_hash": clean["meta_hash"],
                        "inspector_diagnostic": text, "scene": {"captured": False, "undo_len": 0, "redo_len": 0, "dirty": False,
                                                               "status": "disabled", "diagnostic": text}}
    external = blake3(b"external").hexdigest()
    faults.update(play={"before": committed, "stopped": committed, "playing": {"captured": False}, "disk_hash": clean["rig_hash"]},
                  external_disk={"before": committed, "after_stroke": committed, "after_save": committed, "external_hash": external,
                                 "after_hash": external, "stroke_diagnostic": "Reload the Rig", "save_diagnostic": "Reload the Rig"})

    scene = {}
    (output / "scene").mkdir()
    states = ({**binding, "captured": False, "status": "hover", "vertices": hover}, drag,
              {"captured": False, "status": "cancelled"}, faults["negative"]["scene"])
    for name, observation in zip(STATES, states):
        path = f"scene/{name}.png"
        scene[name] = {"path": path, "state": name, "device_size": [880, 640], "inspector_width": 230,
                       "viewport": [0, 0, 640, 480], "observation": observation}
        with Image.new("RGBA", (880, 640)) as frame:
            frame.save(output / path)
    write_json(output / "report.json", {"schema_version": 1, "passed": True, "failures": [], "game_size": SIZE, "adapter": adapter,
                                        "checks": {name: {"passed": True} for name in ("WB-01", "WB-02", "WB-03")}, "vertices": vertices,
                                        "assets": assets, "history": history, "math": math_evidence, "faults": faults, "scene": scene})


def reject(action, location):
    try:
        action()
    except Difference as error:
        require(location in str(error), "fixture-only", f"expected error at {location}, got {error}")
    else:
        raise Difference(f"fixture-only: corruption at {location} was accepted")


def tamper_json(path, keys, value, action, location):
    original = load_json(path)
    mutated = deepcopy(original)
    node = mutated
    for key in keys[:-1]:
        node = node[key]
    node[keys[-1]] = value
    write_json(path, mutated)
    try:
        reject(action, location)
    finally:
        write_json(path, original)


def fixture_only():
    stats = BASE["fixture"]()
    ARTIFACTS.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="weight-brush-fixture-", dir=ARTIFACTS) as folder:
        output = Path(folder)
        mock_evidence(output)
        projects = check_projects(output)
        adapter = check_editor(output, projects)
        metrics = verify_pixels(output, adapter)
        cases = (
            (("vertices", 2, "changed"), True, "vertices[2].changed"),
            (("vertices", 1, "after", 0, 1), .26, "vertices[1].after[0][1]"),
            (("history", "redo_after_empty", "redo"), 0, "history.redo_after_empty.redo"),
            (("assets", "after", "rig_hash"), "0" * 64, "assets.after.rig_hash"),
            (("checks", "WB-03", "passed"), False, "checks.WB-03.passed"),
            (("faults", "nan", "after_hash"), "0" * 64, "faults.nan.after_hash"),
            (("faults", "duplicate_joint", "inspector_diagnostic"), "InvalidWeights", "faults.duplicate_joint.inspector_diagnostic"),
            (("faults", "external_disk", "after_save", "dirty"), False, "faults.external_disk.after_save.dirty"),
            (("scene", "drag", "device_size", 0), 881, "scene/drag.png"),
            (("scene", "hover", "observation", "joint_id"), 1, "scene.hover.observation.joint_id"),
            (("math", "zoom_flip", "source_to_device", "x_axis", 0), 5, "math.zoom_flip.source_to_device.x_axis[0]"),
        )
        for keys, value, location in cases:
            tamper_json(output / "report.json", keys, value, lambda: check_editor(output, projects), location)

        rig = projects[1] / RIG
        original = rig.read_bytes()
        rig.write_bytes(original.replace(b"weight: 0.25", b"weight: 0.26", 1))
        reject(lambda: check_projects(output), "vertices[1].influences[0][1]")
        rig.write_bytes(original.replace(b"next_joint_id: 3", b"next_joint_id: 4", 1))
        reject(lambda: check_projects(output), "non-weight RON tokens[")
        rig.write_bytes(original)

        report = output / "after/player-f30.json"
        recheck_frames = lambda: verify_pixels(output, adapter)
        tamper_json(report, ("targets", 0, "tick"), 30.0000001, recheck_frames, "targets[TwoJointArm].tick")
        tamper_json(output / "before/editor-f0.json", ("targets", 0, "tick"), False, recheck_frames, "targets[TwoJointArm].tick")
        tamper_json(report, ("steps",), 30.0, recheck_frames, ".steps")
        tamper_json(report, ("targets", 0, "vertices", 1, 0), .75, recheck_frames, "vertices[1].screen_px[0]")
        tamper_json(report, ("adapter", "device"), 1, recheck_frames, "adapter.device")
        pngs = [report.with_suffix(".png"), output / "after/editor-f30.png"]
        originals = [png.read_bytes() for png in pngs]
        for count, point, color, location in (
            (1, (7, 9), BASE["RED"], "first at (7, 9)"),
            (2, (168, 90), (0, 255, 0, 254), "pixel (168, 90).alpha"),
            (2, (173, 85), BASE["RED"], "pixel (173, 85).rgb"),
        ):
            for png in pngs[:count]:
                with BASE["image"](png) as frame:
                    frame.putpixel(point, color)
                    frame.save(png)
            reject(recheck_frames, location)
            for png, original in zip(pngs, originals):
                png.write_bytes(original)

        for endpoint in ("editor", "player"):
            shutil.copyfile(output / f"before/{endpoint}-f30.png", output / f"after/{endpoint}-f30.png")
        reject(recheck_frames, "before vs after F30")
        for endpoint in ("editor", "player"):
            shutil.copyfile(output / f"before/{endpoint}-f30.png", output / f"after/{endpoint}-f0.png")
        reject(recheck_frames, "before vs after F0")
    print(json.dumps({"status": "passed", "fixture": stats, "simulated_f30_changed_pixels": metrics["changed_f30_pixels"],
                      "rejected_corruptions": len(cases) + 12}))
    return 0


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary-dir", type=Path, help="directory of the frozen me-editor, me-cli and me-player binaries")
    parser.add_argument("--out", type=Path, help="output directory for candidate and reconciliation evidence")
    parser.add_argument("--fixture-only", action="store_true", help="verify the fixture and simulated failure detection without running binaries")
    args = parser.parse_args()
    if not args.fixture_only and (args.binary_dir is None or args.out is None):
        parser.error("--binary-dir and --out are required for candidate verification")
    try:
        if args.fixture_only:
            return fixture_only()
        return verify_candidate(args.binary_dir.resolve(), args.out.resolve())
    except (OSError, ValueError) as error:
        print(f"FAIL {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
