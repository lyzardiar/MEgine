"""Verify RectMask2D Softness on the same frozen Editor and Player candidate."""

import argparse
import hashlib
import json
import math
from pathlib import Path
import re
import subprocess
import sys
import tempfile

from PIL import Image, ImageChops

ROOT = Path(__file__).resolve().parents[1]
OUTPUT = Path("tmp/docs-artifacts/canvas-rect-mask-softness")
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


def baseline_receipt(path, candidate):
    baseline = read_json(path)
    compare(baseline["schema_version"], 1, "baseline.schema_version")
    commit = baseline["commit"]
    require(type(commit) is str and COMMIT.fullmatch(commit) and commit != candidate, "invalid historical commit")
    # A receipt recorded after the feature landed cannot establish the old path.
    require(git("merge-base", commit, PRE_FEATURE) == commit, "baseline commit is outside pre-feature history")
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
    args.manifest = (args.manifest or args.output / "softness-fixtures/manifest.json").resolve()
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
