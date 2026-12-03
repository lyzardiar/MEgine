"""Verify RectMask2D Softness on the same frozen Editor and Player candidate."""

import argparse
import hashlib
import json
import math
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

from PIL import Image, ImageChops

ROOT = Path(__file__).resolve().parents[1]
OUTPUT = Path("tmp/docs-artifacts/canvas-rect-mask-softness")
FIXTURE_MANIFEST = ROOT / "assets/canvas-rect-mask-softness/manifest.json"
HOSTS = ("editor", "player")
TIMEOUT_SECONDS = 120
AUTHORING = {
    "task": "task_b65fc31b",
    "record": "docs/test-records/task_b65fc31b.md",
    "artifact": "tmp/docs-artifacts/canvas-rect-mask-softness/task_b65fc31b/authoring/editor-authoring-report.json",
    "commit": "f2cd35939187a5f3ebdb044aee2a1d31efe738dd",
    "sha256": "1f33f60e5a81201a2d28b3916750a623afb54e7a5667191aaf9b502219ae1f9c",
    "frame_checks": False,
}
PRE_FEATURE = "37385ac6bb6122096835b169f949cb6ac3a4d18c"
DEFAULT_RECT = [40, 32, 104, 80]
COUNTERS = {"child_clicks": 0, "under_clicks": 0, "cancels": 0, "wheels": 0}

# Values are independent of the fixture and of the host's probe report.
AXES = {
    "x": {(44, 56): (188, .5), (99, 56): (188, .5), (72, 32): (255, 1)},
    "y": {(72, 36): (188, .5), (72, 75): (188, .5), (40, 56): (255, 1)},
    "xy": {(44, 36): (137, .25), (49, 49): (255, 1), (39, 36): (0, 0)},
    "half-width": {(55, 56): (185, 15.5 / 32)},
    "padding": {(44, 56): (0, 0), (52, 56): (188, .5)},
}
SOFT_CLIPS = {"x": [9, 0], "y": [0, 9], "xy": [9, 9], "half-width": [32, 0], "padding": [9, 0]}
HARD = {(39, 56): (0, 0), (40, 56): (255, 1)}
SHA256 = re.compile("[0-9a-f]{64}")
COMMIT = re.compile("[0-9a-f]{40}")


def require(condition, label):
    if not condition:
        raise ValueError(label)


def compare(actual, expected, label, tolerance=1e-4):
    if isinstance(expected, dict):
        require(isinstance(actual, dict) and actual.keys() == expected.keys(), f"{label}: wrong fields")
        for key in expected:
            compare(actual[key], expected[key], f"{label}.{key}", tolerance)
    elif isinstance(expected, list):
        require(isinstance(actual, list) and len(actual) == len(expected), f"{label}: wrong list length")
        for index, (value, truth) in enumerate(zip(actual, expected)):
            compare(value, truth, f"{label}[{index}]", tolerance)
    else:
        same = type(actual) is type(expected) and actual == expected
        if type(expected) is float:
            same = type(actual) in (int, float) and math.isfinite(actual) and abs(actual - expected) <= tolerance
        require(same, f"{label}: expected {expected!r}, got {actual!r}")


def compare_measurements(actual, expected, label):
    """Allow integer JSON representations of geometry, while preserving counters and IDs."""
    if isinstance(expected, dict):
        require(isinstance(actual, dict) and actual.keys() == expected.keys(), f"{label}: wrong fields")
        for key in expected:
            compare_measurements(actual[key], expected[key], f"{label}.{key}")
    elif isinstance(expected, list):
        require(isinstance(actual, list) and len(actual) == len(expected), f"{label}: wrong list length")
        for index, (value, truth) in enumerate(zip(actual, expected)):
            compare_measurements(value, truth, f"{label}[{index}]")
    else:
        compare(actual, float(expected) if type(expected) is int else expected, label)


def unique_object(items):
    result = {}
    for key, value in items:
        require(key not in result, f"duplicate JSON key {key!r}")
        result[key] = value
    return result


def read_json(path):
    return json.loads(path.read_text(encoding="utf-8-sig"), object_pairs_hook=unique_object)


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def inside(root, relative):
    rel = Path(relative)
    require(not rel.is_absolute() and not rel.drive and ".." not in rel.parts, f"unsafe relative path: {relative}")
    path = (root / rel).resolve()
    require(path.is_relative_to(root.resolve()), f"path escapes {root}: {relative}")
    return path


def indexed(entries, key, label):
    result = {}
    require(isinstance(entries, list), f"{label}: expected a list")
    for entry in entries:
        name = key(entry)
        require(name not in result, f"{label}: duplicate {name!r}")
        result[name] = entry
    return result


def rgba_frame(path, size):
    with Image.open(path, formats=["PNG"]) as image:
        require(image.size == tuple(size) and image.n_frames == 1, f"{path}: wrong PNG size or frame count")
        return image.convert("RGBA")


def max_channel_delta(first, second):
    return max(high for _, high in ImageChops.difference(first, second).getextrema())


def rgba_probe(value, label):
    require(type(value) is list and len(value) == 4 and all(type(ch) is int and 0 <= ch <= 255 for ch in value),
            f"{label}: expected four 8-bit channels")


def compare_pixel(actual, expected, label):
    rgba_probe(actual, label)
    rgba_probe(expected, label)
    # Edge interiors and clear backgrounds are exact. Allow 1 LSB on gradient RGB only.
    limits = [int(0 < value < 255) for value in expected[:3]] + [0]
    require(all(abs(a - b) <= limit for a, b, limit in zip(actual, expected, limits)),
            f"{label}: RGBA {actual}, expected {expected}, tolerances {limits}")


def pointer(kind, x, y, target, **fields):
    return dict(kind=kind, xy=[float(x), float(y)], target=target, **fields)


def clicks(*points):
    return [pointer(kind, x, y, target) for x, y, target in points for kind in ("press", "release")]


def clip(softness, rect=DEFAULT_RECT):
    return {"rect": rect, "softness": softness}


def matrix():
    """Mandatory frame IDs, independent truth, and per-frame accumulated event counts."""
    result = {}

    def add(name, case, samples, *, mode="overlay", size=(320, 180), chain=None, events=None,
            child=0, under=0, wheels=0, baseline=None, scroll=None, template=None, archive=None):
        result[name] = dict(case=case, size=list(size), samples=samples, mode=mode, clips=chain,
                            events=events or [], counts=dict(COUNTERS, child_clicks=child, under_clicks=under,
                                                             wheels=wheels),
                            baseline=baseline, scroll=scroll, template=template, archive=archive)

    boundary = clicks((40, 56, "child"), (39.99, 56, "under"))
    add("zero", "MS-01", HARD, chain=[clip([0, 0])], events=boundary, child=1, under=1, baseline="zero")
    for flavor in ("rotated", "template", "scroll"):
        add(f"zero-{flavor}", "MS-01", {}, baseline=f"zero-{flavor}")
    for mode in ("overlay", "camera", "world"):
        for axis, samples in AXES.items():
            rect = [48, 32, 104, 80] if axis == "padding" else DEFAULT_RECT
            add(f"{mode}-{axis}", "MS-02" if mode == "overlay" else "MS-04", samples, mode=mode,
                chain=[clip(SOFT_CLIPS[axis], rect)])
        add(f"{mode}-hit", "MS-04", AXES["x"], mode=mode, chain=[clip([9, 0])],
            events=clicks((44.5, 56.5, "child"), (39.99, 56, "under")), child=1, under=1)
    add("nested-rotated", "MS-03", {(61, 56): (137, .25), (60, 56): (0, 0), (72, 56): (255, 1)},
        chain=[clip([11, 0], [56, 32, 120, 80]), clip([1, 0], [61, 46, 83, 66])],
        events=clicks((61.5, 56.5, "child"), (60.5, 56.5, "under")), child=1, under=1)
    add("four-levels", "MS-03", {(44, 56): (71, 1 / 16)}, chain=[clip([9, 0])] * 4)
    add("overlay-2x", "MS-04", {(88, 112): (183, 8.5 / 18)}, size=(640, 360), chain=[clip([9, 0])])
    add("world-perspective", "MS-04", {(167, 89): (184, .48), (159, 89): (0, 0), (179, 89): (255, 1)},
        mode="world-perspective", chain=[clip([8, 0], [0, -12, 40, 12])],
        events=clicks((167.5, 89.5, "child"), (159.5, 89.5, "under"), (179.5, 89.5, "child")), child=2, under=1)
    scroll = dict(offset_y=0, normalized_y=0, viewport=DEFAULT_RECT)
    add("scroll-before", "MS-05", {(44, 56): (188, .5)}, chain=[clip([9, 0])], scroll=scroll)
    add("scroll-after", "MS-05", {(44, 56): (188, .5)}, chain=[clip([9, 0])],
        events=[pointer("wheel", 44.5, 56.5, "scroll", delta=[0, -1])], wheels=1,
        scroll=dict(scroll, offset_y=24, normalized_y=.5))
    mask = {(44, 56): {"alpha": .75, "cutoff": .5, "stencil_pass": True, "cpu_hit": True},
            (44, 60): {"alpha": 0, "cutoff": .5, "stencil_pass": False, "cpu_hit": False}}
    for name, width in (("template-hard", 0), ("template-soft", 9)):
        color, weight = (188, .5) if width else (255, 1)
        add(name, "MS-05", {(44, 56): (color, weight), (44, 60): (0, weight), (44, 64): (255, 1)},
            chain=[clip([width, 0])], events=clicks((44.5, 56.5, "child"), (44.5, 60.5, "under")),
            child=1, under=1, template=mask)
    add("edge-hit", "MS-06", {**AXES["x"], (40, 56): (67, .5 / 9)}, chain=[clip([9, 0])],
        events=clicks((40, 56, "child"), (40.25, 56, "child")), child=2)
    add("held-edit", "MS-06", AXES["x"], chain=[clip([9, 0])],
        events=[pointer("press", 44.5, 56.5, "child"),
                pointer("edit", 44.5, 56.5, "mask", previous_softness=[0, 0], softness=[9, 0]),
                pointer("release", 44.5, 56.5, "child")], child=1)
    for archive in ("ron", "binary"):
        add(f"legacy-{archive}-zero", "MS-06", HARD, chain=[clip([0, 0])], baseline=f"legacy-{archive}-zero",
            archive=dict(format=archive, authored_softness=[0, 0]))
        add(f"legacy-{archive}-nonzero", "MS-06", AXES["x"], chain=[clip([9, 0])],
            archive=dict(format=archive, authored_softness=[9, 0]))
    return result


def coordinate(value):
    require(type(value) is list and len(value) == 2 and all(type(v) is int for v in value),
            f"invalid integer sample position: {value!r}")
    return tuple(value)


def projected_point(xy, size, mode):
    x, y = (value + .5 for value in xy)
    width, height = size
    if mode == "world-perspective":
        q = 2 * x / width - 1
        u = 80 * q / (1 - q / 2)
        v = (1 - 2 * y / height) * (80 + u / 2) * 9 / 16
        return [u, v]
    return [x * 320 / width, y * 180 / height]


def numeric_vector(value, length, label):
    require(type(value) is list and len(value) == length
            and all(type(item) in (float, int) and math.isfinite(item) for item in value), f"{label}: invalid vector")


def fixture_frame(frame, truth, root):
    label = frame["id"]
    for field in ("case", "size", "events", "counts"):
        compare(frame[field], truth[field], f"{label}.{field}")
    compare(frame.get("baseline"), truth["baseline"], f"{label}.baseline")
    for field, comparator in (("scroll", compare_measurements), ("archive", compare)):
        if truth[field] is not None:
            comparator(frame[field], truth[field], f"{label}.{field}")
        else:
            require(field not in frame, f"{label}: unexpected {field}")
    clips = frame["clips"]
    require(type(clips) is list and clips, f"{label}: absent clip chain")
    if truth["clips"] is not None:
        compare_measurements(clips, truth["clips"], f"{label}.clips")
    else:
        for item in clips:
            numeric_vector(item["rect"], 4, f"{label}.clips.rect")
            x0, y0, x1, y1 = item["rect"]
            require(x0 < x1 and y0 < y1, f"{label}: empty historical rectangle")
            compare_measurements(item["softness"], [0, 0], f"{label}.clips.softness")
    points = indexed(frame["samples"], lambda sample: coordinate(sample["xy"]), f"{label}.samples")
    require(points and truth["samples"].keys() <= points.keys(), f"{label}: absent required sample(s)")
    width, height = frame["size"]
    for xy, entry in points.items():
        require(0 <= xy[0] < width and 0 <= xy[1] < height, f"{label}: probe outside frame {xy}")
        rgba_probe(entry["rgba"], f"{label} {xy}")
        coverage = entry["coverage"]
        require(type(coverage) in (int, float) and 0 <= coverage <= 1, f"{label} {xy}: invalid coverage")
        if xy in truth["samples"]:
            color, weight = truth["samples"][xy]
            compare(entry["rgba"], [color] * 3 + [255], f"{label} {xy}.rgba")
            compare_measurements(coverage, weight, f"{label} {xy}.coverage")
        template = (truth["template"] or {}).get(xy)
        if template is not None:
            compare_measurements(entry["template"], template, f"{label} {xy}.template")
        else:
            require("template" not in entry, f"{label} {xy}: unexpected template probe")
    projection = frame["projection"]
    compare(projection["mode"], truth["mode"], f"{label}.projection.mode")
    expected = [projected_point(xy, frame["size"], truth["mode"]) for xy in points]
    # Zero-variant test scenes can have independent Canvas transforms.
    if truth["clips"] is not None:
        compare_measurements(projection["canvas_points"], expected, f"{label}.projection.canvas_points")
    else:
        require(len(projection["canvas_points"]) == len(points), f"{label}: absent historical projection points")
        for point in projection["canvas_points"]:
            numeric_vector(point, 2, f"{label}.projection.canvas_points")

    project = inside(root, frame["project"])
    scene = inside(project, frame["scene"])
    replay = inside(root, frame["replay"])
    if truth["archive"] is not None:
        with scene.open("rb") as stream:
            is_binary = stream.read(8) == b"MSCENE44"
        require(is_binary == (truth["archive"]["format"] == "binary"),
                f"{label}: wrong legacy archive format (expected RON or MSCENE44)")
    paths = {scene, replay}
    for item in frame["inputs"]:
        path = inside(root, item)
        require(path not in paths, f"{label}: duplicate fixture input {item}")
        paths.add(path)
    require(len(paths) >= 2, f"{label}: scene/replay alias")
    return {path.relative_to(root).as_posix(): digest(path) for path in sorted(paths)}


def frame_evidence(path, host, frame):
    label = f"{host}/{frame['id']}"
    got = read_json(path)
    for key, value in (("host", host), ("id", frame["id"]), ("size", frame["size"])):
        compare(got[key], value, f"{label}.{key}")
    for field in ("clips", "projection", "scroll"):
        if field in frame:
            compare_measurements(got[field], frame[field], f"{label}.{field}")
        else:
            require(field not in got, f"{label}: unexpected {field}")
    compare(got.get("archive"), frame.get("archive"), f"{label}.archive")
    for field in ("events", "counts"):
        compare(got[field], frame[field], f"{label}.{field}")
    source = inside(path.parent, got["png"])
    if host == "player":
        compare(source, path.parent / "frame.png", f"{label}: production capture path")
    image = rgba_frame(source, frame["size"])
    actual = indexed(got["samples"], lambda sample: coordinate(sample["xy"]), f"{label}.samples")
    expected = {tuple(sample["xy"]): sample for sample in frame["samples"]}
    require(list(actual) == list(expected), f"{label}: sample coordinates or projection order differ")
    for xy, truth in expected.items():
        sample = actual[xy]
        pixel = list(image.getpixel(xy))
        where = f"{label} at {xy}"
        compare(sample["rgba"], pixel, f"{where}: declared/decoded RGBA")
        compare_pixel(pixel, truth["rgba"], where)
        compare_measurements(sample["coverage"], truth["coverage"], f"{where}.coverage")
        if "template" in truth:
            compare_measurements(sample["template"], truth["template"], f"{where}.template")
        else:
            require("template" not in sample, f"{where}: unexpected template result")
    record = {"receipt": str(path), "receipt_sha256": digest(path), "png": str(source), "png_sha256": digest(source),
              "samples": got["samples"], "clips": got["clips"], "projection": got["projection"],
              "events": got["events"], "counts": got["counts"]}
    if "scroll" in frame:
        record["scroll"] = got["scroll"]
    if "archive" in frame:
        record["archive"] = got["archive"]
    stencil = None
    if frame["id"] in ("template-hard", "template-soft"):
        planes = {}
        for key in ("stencil", "cpu"):
            plane_path = inside(path.parent, got["template_planes"][key])
            plane = rgba_frame(plane_path, frame["size"])
            colors = plane.getcolors(2)
            require(colors is not None and all(color in ((0, 0, 0, 255), (255, 255, 255, 255)) for _, color in colors),
                    f"{label}: {key} plane is not binary")
            for xy, truth in expected.items():
                if "template" in truth:
                    hit = truth["template"]["stencil_pass" if key == "stencil" else "cpu_hit"]
                    compare(list(plane.getpixel(xy)), [255 * hit] * 3 + [255], f"{label}.{key} at {xy}")
            planes[key] = (plane_path, plane)
        require(planes["stencil"][0] != planes["cpu"][0], f"{label}: stencil/CPU plane path alias")
        require(max_channel_delta(planes["stencil"][1], planes["cpu"][1]) == 0, f"{label}: stencil/CPU region differs")
        record["template_planes"] = {key: {"path": str(source), "sha256": digest(source)}
                                     for key, (source, _) in planes.items()}
        stencil = planes["stencil"][1]
    return image, record, stencil


def git(*args):
    return subprocess.check_output(["git", *args], cwd=ROOT, text=True, stderr=subprocess.STDOUT).strip()


def baseline_receipt(path, candidate, pre_feature=PRE_FEATURE):
    baseline = read_json(path)
    compare(baseline["schema_version"], 1, "baseline.schema_version")
    commit = baseline["commit"]
    require(type(commit) is str and COMMIT.fullmatch(commit) and commit != candidate, "invalid historical commit")
    # A receipt recorded after the feature landed cannot establish the old path.
    require(git("merge-base", commit, pre_feature) == commit, "baseline commit is outside pre-feature history")
    require(git("merge-base", commit, candidate) == commit, "baseline is not in candidate history")
    require(set(baseline["hosts"]) == set(HOSTS), "baseline must cover both hosts")
    return baseline


def historical_delta(baseline, path, host, frame, inputs, image, binary_sha):
    history = baseline["hosts"][host]
    label = f"{host}/{frame['id']} historical baseline"
    binary = history["binary_sha256"]
    require(type(binary) is str and SHA256.fullmatch(binary) and binary != binary_sha, f"{label}: invalid binary provenance")
    old = history["frames"][frame["baseline"]]
    compare(old["exit_code"], 0, f"{label}.exit_code")
    require(type(old["command"]) is list and old["command"] and all(type(arg) is str and arg for arg in old["command"]),
            f"{label}: missing historical command")
    compare(old["inputs_sha256"], inputs, f"{label}.inputs_sha256")
    png = inside(path.parent, old["png"])
    compare(digest(png), old["sha256"], f"{label}.sha256")
    return {"max_channel_delta": max_channel_delta(image, rgba_frame(png, frame["size"])),
            "binary_sha256": binary, "png": str(png), "png_sha256": old["sha256"], "command": old["command"],
            "exit_code": old["exit_code"], "inputs_sha256": old["inputs_sha256"]}


def failure(report, item, error, command=None):
    detail = {"item": item, "error": str(error), "retry": report["retry"]}
    if command is not None:
        detail["host_command"] = command["argv"]
        detail["host_exit_code"] = command["exit_code"]
        detail["host_log"] = command["log"]
    report["failures"].append(detail)


EVIDENCE_ERRORS = (OSError, ValueError, TypeError, KeyError, IndexError, OverflowError, subprocess.SubprocessError)


def run_host(argv, folder, report, item):
    log = folder / "host.log"
    command = {"argv": [str(arg) for arg in argv], "cwd": str(ROOT), "exit_code": None, "log": str(log)}
    report["commands"].append(command)
    try:
        with log.open("wb") as stream:
            result = subprocess.run(command["argv"], cwd=ROOT, stdout=stream, stderr=subprocess.STDOUT,
                                    timeout=TIMEOUT_SECONDS, creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
        command["exit_code"] = result.returncode
        require(result.returncode == 0, f"host exited {result.returncode}")
    except EVIDENCE_ERRORS as error:
        failure(report, item, error, command)
    return command


def verify_host(host, binary, out, manifest, frames, baseline_path, baseline, report):
    folder = out / host
    folder.mkdir()
    evidence = report["hosts"][host]["frames"]
    stencil_planes = {}
    if host == "editor":
        editor_command = run_host([binary, "--nographics", "--verify-canvas-rect-mask-softness", manifest, folder],
                                  folder, report, host)
        if editor_command["exit_code"] != 0:
            return
        unexpected = {path.parent.name for path in folder.glob("*/frame.json")} - frames.keys()
        if unexpected:
            failure(report, host, f"unexpected frame IDs: {sorted(unexpected)}", editor_command)
    for frame_id, frame in frames.items():
        capture = folder / frame_id
        label = f"{host}/{frame_id}"
        command = editor_command if host == "editor" else None
        if host == "player":
            capture.mkdir()
            width, height = frame["size"]
            project = inside(manifest.parent, frame["project"])
            replay = inside(manifest.parent, frame["replay"])
            command = run_host([binary, "--project", project, "--scene", frame["scene"], "--canvas-event-script", replay,
                                "--width", width, "--height", height, "--headless-capture", capture / "frame.png",
                                "--canvas-rect-mask-softness-report", capture / "frame.json"], capture, report, label)
            if command["exit_code"] != 0:
                continue
        try:
            image, record, stencil = frame_evidence(capture / "frame.json", host, frame)
            evidence[frame_id] = record
            if stencil is not None:
                stencil_planes[frame_id] = stencil
            if frame.get("baseline") is not None:
                history = historical_delta(baseline, baseline_path, host, frame, report["fixture"]["inputs"][frame_id],
                                           image, report["hosts"][host]["binary_sha256"])
                record["historical"] = history
                delta = history["max_channel_delta"]
                require(delta == 0, f"historical max RGBA channel delta {delta}, expected 0")
        except EVIDENCE_ERRORS as error:
            failure(report, label, error, command)
    if stencil_planes.keys() == {"template-hard", "template-soft"}:
        delta = max_channel_delta(stencil_planes["template-hard"], stencil_planes["template-soft"])
        report["hosts"][host]["template_max_channel_delta"] = delta
        if delta:
            failure(report, f"{host}/template-hard,template-soft", f"stencil/CPU region changed with softness (delta {delta})")


def native_frames(path, host):
    data = read_json(path)
    compare(data["schema_version"], 1, f"{host}.schema_version")
    compare(data["host"], host, f"{host}.host")
    return indexed(data["frames"], lambda row: (row["case_id"], row["frame"]), f"{host}.frames")


def native_geometry(row, case, clips, points, label):
    size = case["viewport"]
    projection = case.get("projection", {})
    mode = {"ScreenSpaceOverlay": "overlay", "ScreenSpaceCamera": "camera", "WorldSpace": "world"}[projection.get("mode", "ScreenSpaceOverlay")]
    if projection.get("camera") == "Perspective":
        mode = "world-perspective"
        plane_points = [projected_point(xy, size, mode) for xy in points]
    else:
        scale = projection.get("target_px_per_logical_px", 1)
        plane_points = [[(x + .5) / scale, (y + .5) / scale] for x, y in points]
        compare(row["target_clips"], [[float(coord * scale) for coord in clip["rect"]] for clip in clips],
                f"{label}.target_clips", tolerance=5e-4)
    compare(row["projection"]["mode"], mode, f"{label}.projection.mode")
    compare(row["projection"]["canvas_points"], plane_points, f"{label}.projection.canvas_points", tolerance=5e-4)
    numeric_vector(row["plane_to_clip"], 16, f"{label}.plane_to_clip")
    expected = [{"rect": [float(coord) for coord in clip["rect"]], "softness": clip["effective_softness"]} for clip in clips]
    compare(row["clips"], [{"rect": clip["rect"], "softness": list(map(float, clip["softness"]))} for clip in expected],
            f"{label}.clips", tolerance=5e-4)


def native_input(row, step, events, counts, previous_softness, label):
    compare(row["click_targets"], step["click_targets"], f"{label}.click_targets")
    counts["child_clicks"] += step["click_targets"].count("Child")
    counts["under_clicks"] += step["click_targets"].count("Underlay")
    delta = []
    if "wheel_lines" in step:
        counts["wheels"] += 1
        delta.append(dict(kind="wheel", xy=step["pointer"], target="scroll" if step["wheel_consumed"] else None, delta=step["wheel_lines"]))
    elif "softness_edit" in step:
        delta.append(dict(kind="edit", xy=events[-1]["xy"], target="mask", previous_softness=previous_softness, softness=step["softness_edit"][1]))
    elif "pointer" in step:
        targets = step["click_targets"]
        target = {"Child": "child", "Underlay": "under"}.get(targets[0] if targets else None)
        actions = step.get("pointer_actions", ["press", "release"])
        delta.extend(dict(kind=kind, xy=step["pointer"], target="child" if actions == ["press"] else target) for kind in actions)
    events.extend(delta)
    compare_measurements(row["events"], events, f"{label}.events")
    compare(row["counts"], counts, f"{label}.counts")
    if "scroll" in step:
        scroll = step["scroll"]
        compare_measurements(row["scroll"], dict(offset_y=-scroll["content_offset_top_left"][1], normalized_y=scroll["normalized"][1],
                                                viewport=scroll["viewport_rect"]), f"{label}.scroll")


def native_pixels(row, source, case, step, label):
    size = case["viewport"]
    image_path = inside(source, row["png"])
    image = rgba_frame(image_path, size)
    expected = indexed(case["pixel_sets"][step["pixel_set"]], lambda sample: coordinate(sample["xy"]), f"{label}.truth")
    samples = indexed(row["samples"], lambda sample: coordinate(sample["xy"]), f"{label}.samples")
    compare(list(map(list, samples)), list(map(list, expected)), f"{label}.sample coordinates")
    for xy, truth in expected.items():
        actual = samples[xy]
        pixel = list(image.getpixel(xy))
        compare(actual["rgba"], pixel, f"{label}/{xy}.decoded RGBA")
        limit = truth["max_channel_delta"]
        require(limit in (0, 1) and all(abs(a - b) <= limit for a, b in zip(pixel[:3], truth["rgba"][:3])) and pixel[3] == truth["rgba"][3],
                f"{label}/{xy}: RGBA {pixel}, expected {truth['rgba']}, RGB tolerance {limit}")
        compare_measurements(actual.get("effective_coverage", actual["coverage"]), truth["coverage"], f"{label}/{xy}.coverage")
        if "template" in truth:
            template = truth["template"]
            compare(actual["template_texel"], dict(xy=template["texel"], alpha_u8=template["alpha_u8"]), f"{label}/{xy}.template texel")
            compare_measurements(actual["template"], dict(alpha=template["alpha_u8"] / 255, cutoff=case["template_comparison"]["alpha_cutoff"],
                                      stencil_pass=template["stencil_pass"], cpu_hit=template["cpu_hit"]), f"{label}/{xy}.template")
    planes = None
    if "template_comparison" in case:
        plane_paths = {name: inside(source, row["template_planes"][name]) for name in ("stencil", "cpu")}
        require(plane_paths["stencil"] != plane_paths["cpu"], f"{label}: aliased stencil and CPU evidence")
        stencil, cpu = (rgba_frame(path, size) for path in plane_paths.values())
        colors = stencil.getcolors(2)
        require(colors is not None and all(value in ((0, 0, 0, 255), (255, 255, 255, 255)) for _, value in colors), f"{label}: stencil is not binary")
        require(max_channel_delta(stencil, cpu) == 0, f"{label}: stencil and CPU coverage differ")
        planes = (stencil, {kind: digest(path) for kind, path in plane_paths.items()})
    return image, image_path, list(expected), planes


def verify_native_cases(args, out, report, manifest, candidate):
    source = args.manifest.parent
    require(args.manifest.name == "manifest.json", "native Player fixture manifest must be named manifest.json")
    cases = indexed(manifest["cases"], lambda row: row["id"], "manifest.cases")
    reference = read_json(FIXTURE_MANIFEST)
    compare(sorted(cases), sorted(case["id"] for case in reference["cases"]), "fixture case IDs")
    pre_feature, = {case["same_host_baseline"]["commit"] for case in cases.values() if "same_host_baseline" in case}
    baseline = None
    try:
        baseline = baseline_receipt(args.baseline, candidate, pre_feature)
        report["baseline"].update(commit=baseline["commit"], sha256=digest(args.baseline))
    except EVIDENCE_ERRORS as error:
        failure(report, "baseline", error)

    fixture = report["fixture"]
    for id_, case in cases.items():
        paths = [manifest["project"], case["scene"], case["replay"]]
        if "template_comparison" in case:
            paths.append(case["template_comparison"]["sprite"])
        sidecars = [name + ".meta" for name in paths if inside(source, name + ".meta").is_file()]
        fixture["inputs"][id_] = {name: digest(inside(source, name)) for name in paths + sidecars}
    root = out / "project"
    root.mkdir()
    staged_manifest = root / args.manifest.name
    shutil.copy2(args.manifest, staged_manifest)
    staged_inputs = {name: sha for paths in fixture["inputs"].values() for name, sha in paths.items()}
    for name in staged_inputs:
        target = root / name
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(inside(source, name), target)

    for host in HOSTS:
        folder = out / host
        folder.mkdir()
        binary = getattr(args, host)
        planes = {}
        if host == "editor":
            command = run_host([binary, "--nographics", "--verify-canvas-rect-mask-softness", folder, "--manifest", staged_manifest], folder, report, host)
            if command["exit_code"] != 0:
                continue
            rows = native_frames(folder / "frames.json", host)
            compare(set(rows), {(id_, step["frame"]) for id_, case in cases.items() for step in case["frames"]}, "Editor case/frame keys")
        for id_, case in cases.items():
            try:
                if host == "player":
                    capture = folder / id_
                    capture.mkdir()
                    width, height = case["viewport"]
                    command = run_host([binary, "--project", root, "--scene", case["scene"], "--width", width, "--height", height, "--frames", "0",
                                        "--canvas-event-script", inside(root, case["replay"]), "--headless-capture", capture / "frame.png",
                                        "--canvas-rect-mask-softness-report", capture / "frame.json"], capture, report, f"{host}/{id_}")
                    if command["exit_code"] != 0:
                        continue
                    rows = native_frames(capture / "frames.json", host)
                    compare(set(rows), {(id_, step["frame"]) for step in case["frames"]}, f"{host}/{id_} case/frame keys")
                else:
                    capture = folder
                counts, events = dict(COUNTERS), []
                clips = [dict(clip) for clip in case["clips"]]
                for step in case["frames"]:
                    number = step["frame"]
                    row = rows[(id_, number)]
                    label = f"{host}/{id_}/F{number}"
                    try:
                        compare(row["size"], case["viewport"], f"{label}.size")
                        compare_measurements(row["viewport"]["dpi_scale"], manifest["defaults"]["dpi"], f"{label}.dpi")
                        previous = None
                        if "softness_edit" in step:
                            name, new = step["softness_edit"]
                            clip, = (clip for clip in clips if clip["entity"] == name)
                            previous, clip["effective_softness"] = clip["effective_softness"], new
                        native_input(row, step, events, counts, previous, label)
                        image, png, points, template = native_pixels(row, capture, case, step, label)
                        native_geometry(row, case, clips, points, label)
                        if "archive" in case or "legacy_ron" in case:
                            compare(row["archive"], dict(format="binary" if "archive" in case else "ron",
                                                         authored_softness=clips[0]["authored_softness"]), f"{label}.archive")
                        record = dict(png=str(png), png_sha256=digest(png), samples=row["samples"], clips=row["clips"], projection=row["projection"],
                                      click_targets=row["click_targets"], counts=row["counts"], events=row["events"])
                        for key in ("scroll", "archive"):
                            if key in row:
                                record[key] = row[key]
                        if template is not None:
                            stencil, record["template_planes"] = template
                            planes[(id_, number)] = stencil
                            other = case["template_comparison"]["same_binary_coverage_as"]
                            if other is not None:
                                require(max_channel_delta(stencil, planes[(other, number)]) == 0, f"{label}: stencil changed with softness")
                        report["hosts"][host]["frames"][f"{id_}/F{number}"] = record
                        if baseline is not None and "same_host_baseline" in case:
                            frame = dict(id=label, baseline=f"{id_}/F{number}", size=case["viewport"])
                            record["historical"] = historical_delta(baseline, args.baseline, host, frame, fixture["inputs"][id_], image,
                                                                    report["hosts"][host]["binary_sha256"])
                            compare(record["historical"]["max_channel_delta"], 0, f"{label}.historical maximum channel difference")
                    except EVIDENCE_ERRORS as error:
                        failure(report, label, error, command)
            except EVIDENCE_ERRORS as error:
                failure(report, f"{host}/{id_}", error, command)
        compare(digest(binary), report["hosts"][host]["binary_sha256"], f"{host}: binary changed during capture")
    if baseline is not None:
        compare(digest(args.baseline), report["baseline"]["sha256"], "baseline receipt changed during capture")
    compare(digest(staged_manifest), fixture["manifest_sha256"], "staged manifest changed during capture")
    for name, sha in staged_inputs.items():
        compare(digest(inside(root, name)), sha, f"{name}: staged fixture changed during capture")


def verify(args, out, report):
    candidate = git("rev-parse", "--verify", f"{args.candidate}^{{commit}}")
    report["candidate_commit"] = candidate
    for host in HOSTS:
        binary = getattr(args, host)
        report["hosts"][host] = {"path": str(binary), "binary_sha256": digest(binary), "frames": {}}
    manifest = read_json(args.manifest)
    compare(manifest["schema_version"], 1, "manifest.schema_version")
    fixture = report["fixture"]
    fixture["manifest_sha256"] = digest(args.manifest)
    if "cases" in manifest:
        verify_native_cases(args, out, report, manifest, candidate)
        compare(digest(args.manifest), fixture["manifest_sha256"], "manifest changed during capture")
        for relative, sha in {key: sha for inputs in fixture["inputs"].values() for key, sha in inputs.items()}.items():
            compare(digest(inside(args.manifest.parent, relative)), sha, f"{relative}: input changed during capture")
        return
    frames = indexed(manifest["frames"], lambda row: row["id"], "manifest.frames")
    truth = matrix()
    require(frames.keys() == truth.keys(),
            f"frame IDs: missing {sorted(truth.keys() - frames.keys())}, unexpected {sorted(frames.keys() - truth.keys())}")
    for frame_id, frame in frames.items():
        try:
            fixture["inputs"][frame_id] = fixture_frame(frame, truth[frame_id], args.manifest.parent)
        except EVIDENCE_ERRORS as error:
            failure(report, f"fixture/{frame_id}", error)
    if report["failures"]:
        return

    baseline = baseline_receipt(args.baseline, candidate)
    report["baseline"].update(commit=baseline["commit"], sha256=digest(args.baseline))
    for host in HOSTS:
        verify_host(host, getattr(args, host), out, args.manifest, frames, args.baseline, baseline, report)
        compare(digest(getattr(args, host)), report["hosts"][host]["binary_sha256"], f"{host}: binary changed during capture")
    compare(digest(args.manifest), fixture["manifest_sha256"], "manifest changed during capture")
    compare(digest(args.baseline), report["baseline"]["sha256"], "baseline receipt changed during capture")
    for relative, sha in {key: sha for inputs in fixture["inputs"].values() for key, sha in inputs.items()}.items():
        compare(digest(inside(args.manifest.parent, relative)), sha, f"{relative}: input changed during capture")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--editor", type=Path, required=True)
    parser.add_argument("--player", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=OUTPUT)
    parser.add_argument("--manifest", type=Path)
    parser.add_argument("--baseline", type=Path)
    parser.add_argument("--candidate", default="HEAD")
    args = parser.parse_args()
    args.output = args.output.resolve()
    args.manifest = (args.manifest or FIXTURE_MANIFEST).resolve()
    args.baseline = (args.baseline or args.output / "softness-baseline/baseline.json").resolve()
    args.editor = args.editor.resolve()
    args.player = args.player.resolve()
    runs = args.output / "softness-hosts"
    runs.mkdir(parents=True, exist_ok=True)
    out = Path(tempfile.mkdtemp(prefix="run-", dir=runs))
    args_for_retry = ["--editor", args.editor, "--player", args.player, "--output", args.output, "--manifest",
                      args.manifest, "--baseline", args.baseline, "--candidate", args.candidate]
    report = {"schema_version": 1, "verification": "RectMask2D Softness", "cwd": str(ROOT),
              "retry": ["crew-build", "--", "python", str(Path(__file__).resolve()), *map(str, args_for_retry)],
              "hosts": {}, "commands": [], "failures": [],
              "fixture": {"path": str(args.manifest), "inputs": {}}, "baseline": {"path": str(args.baseline)},
              "ms06_authoring": AUTHORING}
    try:
        verify(args, out, report)
    except EVIDENCE_ERRORS as error:
        failure(report, "verification", error)
    if "candidate_commit" in report:
        report["retry"][-1] = report["candidate_commit"]
    report["exit_code"] = int(bool(report["failures"]))
    path = out / "report.json"
    path.write_text(json.dumps(report, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    for entry in report["failures"][:8]:
        print(f"{entry['item']}: {entry['error']}", file=sys.stderr)
    print(f"RectMask2D Softness exit={report['exit_code']} failures={len(report['failures'])} report={path}")
    return report["exit_code"]


if __name__ == "__main__":
    raise SystemExit(main())
