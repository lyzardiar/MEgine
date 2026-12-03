"""Run fixed AspectRatioFitter acceptance through offscreen Editor Game and Player."""

import argparse
import hashlib
import json
import math
from pathlib import Path
import subprocess
from uuid import uuid4

from PIL import Image, ImageChops

from canvas_aspect_ratio_fitter_fixtures import (
    LEGACY_ENCODER, LEGACY_HASHES, LEGACY_ROOT, OVERLAY_SOURCE, fitter, floats, make_cases,
)

ROOT = Path(__file__).resolve().parents[1]
OUTPUT = ROOT / "tmp/docs-artifacts/canvas-aspect-ratio-fitter"
SIZE = (800, 600)
ERRORS = (AssertionError, OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError)


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def read_json(path):
    return json.loads(path.read_text(encoding="utf-8-sig"))


def write_json(path, document):
    path.write_text(json.dumps(document, indent=2, ensure_ascii=False, allow_nan=False) + "\n", encoding="utf-8")


def require(condition, message):
    if not condition:
        raise AssertionError(message)


def equal(actual, expected, label):
    require(actual == expected, f"{label}: got {actual!r}, expected {expected!r}")


def near(actual, expected, label, tolerance=0.001):
    require(isinstance(actual, (tuple, list)) and len(actual) == len(expected),
            f"{label}: invalid vector {actual!r}")
    for value, target in zip(actual, expected, strict=True):
        require(type(value) in (int, float) and math.isfinite(value),
                f"{label}: non-finite or nonnumeric value {value!r}")
        if target is not None:
            require(abs(value - target) <= tolerance, f"{label}: got {actual!r}, expected {expected!r} (±{tolerance})")


def case_script(case):
    frames = []
    for frame in case.frames:
        before = [command for edit in frame.edits for command in ron_edit(edit)]
        points = [f'(id: "p{index}", target: {floats(probe.point)})' for index, probe in enumerate(frame.probes)]
        inputs = []
        if frame.wheel:
            inputs.append(f"Wheel{floats(frame.wheel)}")
        # Dispatch through the hosts as well as taking an independent geometric hit sample.
        for probe in frame.probes:
            if not case.legacy:
                inputs.extend(f"{action}{floats(probe.point)}" for action in ("Press", "Release"))
        frames.append(f'(id: "{frame.id}", before: [{", ".join(before)}], input: {json.dumps("[" + ", ".join(inputs) + "]")}, '
                      f'nodes: {json.dumps(list(frame.nodes))}, points: [{", ".join(points)}], '
                      f'scroll: {json.dumps(["ScrollRect"] if frame.scroll else [])}, '
                      f'capture: {str(bool(frame.probes) or case.legacy).lower()})')
    return "AspectRatioProbe(frames: [\n    " + ",\n    ".join(frames) + ",\n])\n"


def ron_edit(edit):
    kind, entity, value = edit
    name = json.dumps(entity)
    if kind == "stretch_x":
        return [f"Anchors({name}, (0.0, 0.0), (1.0, 0.0))", f"SizeDelta({name}, {floats((value, 90))})"]
    if kind == "anchors":
        return [f"Anchors({name}, {floats(value[0])}, {floats(value[1])})"]
    if kind == "fitter":
        option = f"Some({fitter(*value)})" if any(value) else "None"
        return [f"ContentFit({name}, {option})"]
    if kind == "group":
        controls = ", ".join(str(axis).lower() for axis in value)
        return [f"GroupControlAxes({name}, ({controls}))"]
    if kind in ("size", "move"):
        command = {"size": "SizeDelta", "move": "AnchoredPosition"}[kind]
        return [f"{command}({name}, {floats(value)})"]
    command = {"clip": "RectClip", "ignore_layout": "IgnoreLayout", "mode": "AspectMode", "ratio": "AspectRatio"}[kind]
    argument = str(value).lower() if isinstance(value, bool) else value
    return [f"{command}({name}, {argument})"]


def host_command(role, exe, project, case, script, folder):
    shared = ["--project", project, "--scene", case.scene.as_posix(), "--canvas-event-script", script]
    if role == "editor":
        return [exe, "--nographics", "--verify-canvas-aspect-ratio-fitter", folder, *shared, "--no-gpu-timestamps"]
    return [exe, *shared, "--width", SIZE[0], "--height", SIZE[1], "--frames", 0,
            "--headless-capture", folder / "game.png", "--canvas-aspect-report", folder / "frames.json"]


def before_run(folder, argv, project, timeout):
    log = folder / "host.log"
    argv = list(map(str, argv))
    entry = {"argv": argv, "cwd": str(project), "log": str(log), "exit_code": None}
    try:
        with log.open("wb") as stream:
            result = subprocess.run(argv, cwd=project, stdout=stream, stderr=subprocess.STDOUT,
                                    creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0),
                                    timeout=timeout, check=False)
        entry["exit_code"] = result.returncode
    except (OSError, subprocess.SubprocessError) as error:
        entry["error"] = str(error)
    if log.is_file():
        entry["log_sha256"] = digest(log)
    return entry


def field_index(rows, field):
    names = [row[field]["name"] for row in rows]
    require(len(names) == len(set(names)), f"duplicate observed fixture names {names!r}")
    return dict(zip(names, rows, strict=True))


def verify_node(name, actual, expected):
    for key, field in (("rect", "unscrolled_rect"), ("effective_rect", "effective_rect"),
                       ("projected_rect", "target_rect"), ("clip_rect", "clipped_target_rect")):
        if key in expected:
            near(actual[field], expected[key], f"{name}.{field}")
    if "size_sources" in expected:
        sources = expected["size_sources"]
        equal(actual["size_sources"], list(sources), f"{name} size sources")
        positions = expected.get("position_sources")
        if positions:
            equal(actual["position_sources"], list(positions), f"{name} position sources")
    if "issue" in expected:
        issue = actual["issue"]
        equal(issue["kind"] if issue else None, expected["issue"], f"{name} fallback reason")
        if expected["issue"] == "AspectHeightDependency":
            equal(issue["node"]["name"], expected["dependency"], f"{name} upstream dependency")
            equal(issue["source"], "SelfFitter", f"{name} upstream driver")
        if expected["issue"] == "AspectAxisConflict":
            equal(issue["sources"], [None, expected["size_sources"][1]], f"{name} conflicting output")
        if expected["issue"] == "AspectSizeOutOfRange":
            equal(issue["axes"], [False, True], f"{name} unrepresentable output")
    if "author_size" in expected:
        near(actual["authored_rect"]["size_delta"], expected["author_size"], f"{name} author size")
    if "ratio_bits" in expected:
        equal(actual["aspect_ratio_bits"], expected["ratio_bits"], f"{name} raw author ratio bits")
    if "projected_size" in expected:
        near(actual["target_rect"][2:], expected["projected_size"], f"{name} projected size")
    if "angle" in expected:
        quad = actual["target_quad"]
        require(len(quad) == 4, f"{name} needs four projected corners")
        left, right, top = quad[:3]
        width, height = expected["rect"][2:]
        radians = math.radians(expected["angle"])
        scale = expected["scale"]
        near([right[0] - left[0], right[1] - left[1]],
             [width * scale * math.cos(radians), -width * scale * math.sin(radians)], f"{name} rotated bottom edge")
        near([top[0] - right[0], top[1] - right[1]],
             [-height * scale * math.sin(radians), -height * scale * math.cos(radians)], f"{name} rotated right edge")
    if expected.get("clipped"):
        visible = actual["clipped_target_rect"]
        require(isinstance(visible, list) and visible[2] > 0 and visible[3] > 0
                and visible[2] * visible[3] < actual["target_rect"][2] * actual["target_rect"][3] - 0.001,
                f"{name} expected a smaller nonempty clipped rectangle")
    if expected.get("text"):
        lines = actual["text_line_count"]
        require(type(lines) is int and lines > 0, f"{name} missing measured text lines")


def capture_path(folder, row):
    equal(row["capture"], True, "capture requested")
    capture = row["png"]
    require(Path(capture).name == capture and Path(capture).suffix.lower() == ".png",
            f"unexpected capture path {capture!r}")
    return folder / capture


def verify_frame(role, frame, row, history, folder, result, expected_clicks):
    equal(row["target_size"], list(SIZE), "target size")
    near([row["dpi_scale"]], [1], "DPI scale")
    observed = field_index(row["nodes"], "node")
    equal(set(observed), set(frame.nodes), "sampled nodes")
    for name, expected in frame.nodes.items():
        verify_node(name, observed[name], expected)
    if frame.text_matches:
        baseline = history[frame.text_matches]
        actual = observed["AspectChild"]
        equal(actual["text_line_count"], baseline["text_line_count"], f"wrapped line count relative to {frame.text_matches}")
        if frame.text_matches == "narrow":
            height = actual["unscrolled_rect"][3]
            near([height], [20 * baseline["text_line_count"]], "fitted height at 20 units per narrow text line")
            near([actual["unscrolled_rect"][1]], [150 - height * 0.75], "fitted height respects authored pivot")
            if "dependency_height" in history:
                near([height], [history["dependency_height"]], "repeated dependency height")
            history["dependency_height"] = height
    if "AspectChild" in observed and frame.nodes["AspectChild"].get("text"):
        history[frame.id] = observed["AspectChild"]
        if frame.id == "wide":
            require(history["narrow"]["text_line_count"] > history["wide"]["text_line_count"],
                    "160 px text must wrap into more lines than 320 px text")
    scroll = field_index(row["scroll"], "node")
    equal(set(scroll), {"ScrollRect"} if frame.scroll else set(), "sampled scroll nodes")
    if frame.scroll:
        state = scroll["ScrollRect"]["state"]
        for key, expected in frame.scroll.items():
            if isinstance(expected, tuple):
                near(state[key], expected, f"scroll {key}")
            else:
                equal(state[key], expected, f"scroll {key}")
        if frame.wheel:
            traces = row["wheel"]
            equal(len(traces), 1, "wheel trace count")
            trace = traces[0]
            near(trace["position_px"], frame.wheel[:2], "wheel target")
            for key in ("canvas_consumed", "layout_changed"):
                equal(trace[key], True, "wheel " + key)
            if role == "editor":
                equal(trace["game_hit"], True, "Editor Game wheel hit")
            near(trace["scroll_offset"], frame.scroll["offset"], "routed wheel offset")
    points = row["points"]
    equal(len(points), len(frame.probes), "point count")
    equal(len(row["pixels"]), len(frame.probes), "reported pixel count")
    if frame.probes or result["legacy"]:
        path = capture_path(folder, row)
        result["png"] = str(path)
        result["png_sha256"] = digest(path)
        with Image.open(path) as image:
            equal(image.size, SIZE, "PNG size")
            rgba = image.convert("RGBA")
            for ordinal, (probe, point) in enumerate(zip(frame.probes, points, strict=True)):
                equal(point["id"], f"p{ordinal}", "probe id")
                near(point["target"], probe.point, "probe coordinate")
                hit = point["hit"]
                actual_target = hit["node"]["name"] if hit else None
                pixel = row["pixels"][ordinal]
                equal(pixel["id"], point["id"], "pixel sample ID")
                near(pixel["target"], probe.point, "pixel sample coordinate")
                png_pixel = rgba.getpixel(probe.point)
                equal(pixel["rgba"], list(png_pixel), "reported pixel matches PNG")
                actual_rgb = png_pixel[:3]
                check = {"point": probe.point, "hit": actual_target, "rgb": actual_rgb,
                         "expected_hit": probe.target, "expected_rgb": probe.rgb}
                result["probes"].append(check)
                equal(actual_target, probe.target, f"hit at {probe.point}")
                near(actual_rgb, probe.rgb, f"pixel at {probe.point}", 1)
    if not result["legacy"]:
        equal([(click["button"]["name"], click["count"]) for click in row["clicks"]],
              expected_clicks, "dispatched buttons and session click counts")
        equal(len(row["pointer"]), 2 * len(frame.probes), "routed pointer edge count")
        for index, probe in enumerate(frame.probes):
            press, release = row["pointer"][index * 2:index * 2 + 2]
            for edge, action in zip((press, release), ("Press(Left)", "Release(Left)"), strict=True):
                equal(edge["action"], action, "routed pointer edge")
                equal(edge["routed"], True, "pointer delivered to Canvas")
                near(edge["position_px"], probe.point, "routed pointer coordinate")
                equal(edge["hit"]["name"] if edge["hit"] else None, probe.target, "routed pointer hit")


def verify_run(role, case, folder, entry):
    path = folder / "frames.json"
    document = read_json(path)
    entry["frames_report"] = {"path": str(path), "sha256": digest(path)}
    equal(document["schema_version"], 1, "frame protocol version")
    equal(document["host"], role, "frame protocol host")
    entry["adapter"] = document["adapter"]
    equal([row["id"] for row in document["frames"]], [frame.id for frame in case.frames], "ordered frame IDs")
    history = {}
    click_counts = {}
    for frame, row in zip(case.frames, document["frames"], strict=True):
        result = {"id": frame.id, "legacy": case.legacy, "expected_nodes": frame.nodes, "expected_scroll": frame.scroll,
                  "observed": row, "probes": [], "status": "PASS"}
        entry["frames"].append(result)
        expected_clicks = []
        for probe in frame.probes:
            if probe.target and not case.legacy:
                click_counts[probe.target] = click_counts.get(probe.target, 0) + 1
                expected_clicks.append((probe.target, click_counts[probe.target]))
        try:
            verify_frame(role, frame, row, history, folder, result, expected_clicks)
        except ERRORS as error:
            result.update(status="FAIL", detail=str(error))
    entry["status"] = "FAIL" if any(row["status"] == "FAIL" for row in entry["frames"]) else "PASS"


def max_lsb(left, right):
    with Image.open(left) as lhs, Image.open(right) as rhs:
        equal(lhs.size, rhs.size, "full-frame comparison dimensions")
        diff = ImageChops.difference(lhs.convert("RGBA"), rhs.convert("RGBA"))
        return max(maximum for _, maximum in diff.getextrema())


def compare_legacy(runs):
    comparisons = []
    for role in ("editor", "player"):
        paired = [run for run in runs if run["host"] == role and run["case"].startswith("ar08-legacy-")]
        if len(paired) != 2:
            continue
        row = {"host": role, "formats": ["ron", "bin"], "status": "FAIL", "frames": []}
        comparisons.append(row)
        try:
            left, right = paired
            equal((left["status"], right["status"]), ("PASS", "PASS"), "legacy replay status")
            equal(left["adapter"], right["adapter"], "legacy adapter")
            for a, b in zip(left["frames"], right["frames"], strict=True):
                equal(a["id"], b["id"], "legacy frame ID")
                for key in ("nodes", "points", "scroll"):
                    equal(a["observed"][key], b["observed"][key], f"legacy {a['id']} {key}")
                difference = max_lsb(a["png"], b["png"])
                row["frames"].append({"id": a["id"], "max_lsb": difference})
                equal(difference, 0, f"legacy {a['id']} RON/MSCENE40 full-frame")
            row["wheel_pixel_change"] = max_lsb(left["frames"][0]["png"], left["frames"][1]["png"])
            require(row["wheel_pixel_change"] > 0, "wheel did not change any pixel")
            row["status"] = "PASS"
        except ERRORS as error:
            row["detail"] = str(error)
    return comparisons


def compare_legacy_reference(path, report):
    """Compare with task_52e180ed's native pre-AspectRatioFitter archive replays."""
    receipt = read_json(path)
    baseline = path.parent.parent / "historical-baseline.json"
    provenance = read_json(baseline)
    equal(provenance["encoder_commit"], LEGACY_ENCODER, "reference encoder commit")
    report["historical_reference"] = {
        "commit": provenance["source"]["commit"], "manifest_sha256": digest(baseline),
        "receipt_sha256": digest(path), "receipt": str(path),
    }
    references = {entry["label"]: entry for entry in receipt["rows"]}
    for run in report["runs"]:
        if not run["case"].startswith("ar08-legacy-"):
            continue
        host, extension = run["host"], run["case"].rsplit("-", 1)[-1]
        for frame in run["frames"]:
            label = f"legacy-{host}-{extension}-{frame['id']}"
            comparison = {"case": run["case"], "host": host, "reference": label, "status": "FAIL",
                          "argv": run["argv"], "cwd": run["cwd"]}
            report["comparisons"].append(comparison)
            try:
                reference = references[label]
                comparison["reference_argv"] = reference["argv"]
                comparison["reference_exit_code"] = reference["exit_code"]
                equal(reference["exit_code"], 0, "pre-AspectRatioFitter reference exit")
                equal(frame["status"], "PASS", "candidate legacy frame status")
                equal(reference["scene_sha256"], LEGACY_HASHES[extension], "reference archive SHA-256")
                equal(run["adapter"], f"{reference['backend']} · {reference['adapter']}", "same adapter and backend")
                pixels = Path(reference["frame"])
                equal(digest(pixels), reference["frame_sha256"], "reference PNG SHA-256")
                difference = max_lsb(frame["png"], pixels)
                comparison["max_lsb"] = difference
                equal(difference, 0, "same-host historical full-frame pixels")
                comparison["status"] = "PASS"
            except ERRORS as error:
                comparison["detail"] = str(error)


def candidate(args):
    revision = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    binaries = {}
    for role in ("editor", "player"):
        path = getattr(args, role)
        binaries[role] = {"path": str(path), "sha256": digest(path)}
    info = {"driver_commit": revision, "binaries": binaries, "source_commit": None}
    if args.candidate:
        document = read_json(args.candidate)
        commit = document["source"]["commit"]
        require(len(commit) == 40 and all(char in "0123456789abcdef" for char in commit), "invalid candidate source commit")
        for role, artifact in binaries.items():
            equal(artifact["sha256"], document["artifacts"][f"me-{role}"]["sha256"], f"candidate {role} SHA-256")
        info.update(source_commit=commit, manifest=str(args.candidate), manifest_sha256=digest(args.candidate))
    return info


def verify(args, output, report):
    report["candidate"] = candidate(args)
    report["legacy_encoder_commit"] = LEGACY_ENCODER
    report["overlay_receipt_commit"] = OVERLAY_SOURCE
    for extension, expected in LEGACY_HASHES.items():
        path = ROOT / LEGACY_ROOT / f"Legacy40.mscene.{extension}"
        equal(digest(path), expected, f"frozen MSCENE40 witness {extension}")
    project = output / "project"
    cases = make_cases(ROOT, project)
    selected = set(args.case or [case.id for case in cases])
    require(selected <= {case.id for case in cases}, f"unknown cases {sorted(selected - {case.id for case in cases})}")
    scripts = output / "inputs"
    scripts.mkdir()
    for case in cases:
        if case.id in selected:
            (scripts / f"{case.id}.ron").write_text(case_script(case), encoding="utf-8")
    paths = sorted([path for path in (project / "assets").rglob("*") if path.is_file()] + list(scripts.glob("*.ron")))
    report["fixture_sha256"] = {path.relative_to(output).as_posix(): digest(path) for path in paths}
    report["driver_sha256"] = {path.name: digest(path) for path in (Path(__file__), Path(__file__).with_name("canvas_aspect_ratio_fitter_fixtures.py"))}
    for case in cases:
        if case.id not in selected:
            continue
        script = scripts / f"{case.id}.ron"
        for role in ("editor", "player"):
            folder = output / role / case.id
            folder.mkdir(parents=True)
            argv = host_command(role, getattr(args, role), project, case, script, folder)
            entry = before_run(folder, argv, project, args.timeout)
            entry.update(case=case.id, host=role, mode=case.mode, frames=[], status="FAIL")
            report["runs"].append(entry)
            try:
                equal(entry["exit_code"], 0, "host exit code")
                verify_run(role, case, folder, entry)
            except ERRORS as error:
                entry["detail"] = str(error)
            passed = sum(row["status"] == "PASS" for row in entry["frames"])
            print(f"{role} {case.id}: {entry['status']} ({passed}/{len(case.frames)} frames)", flush=True)
    report["comparisons"] = compare_legacy(report["runs"])
    if args.legacy_reference:
        compare_legacy_reference(args.legacy_reference, report)
    else:
        report["historical_reference"] = {"status": "NOT_RUN", "option": "--legacy-reference"}
    failures = [run for run in report["runs"] if run["status"] == "FAIL"]
    failed_comparisons = [row for row in report["comparisons"] if row["status"] == "FAIL"]
    retry_cases = {row["case"] for row in failures}
    for row in failed_comparisons:
        retry_cases.update([row["case"]] if "case" in row else ("ar08-legacy-ron", "ar08-legacy-bin"))
    report["failed_replays"] = [
        {"argv": run["argv"], "cwd": run["cwd"], "exit_code": run["exit_code"]}
        for run in report["runs"] if run["case"] in retry_cases
    ]
    return int(bool(failures or failed_comparisons))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--editor", required=True, type=lambda value: Path(value).resolve())
    parser.add_argument("--player", required=True, type=lambda value: Path(value).resolve())
    parser.add_argument("--candidate", type=Path, help="Optional build manifest with source.commit and artifacts SHA-256")
    parser.add_argument("--legacy-reference", type=Path, help="Historical legacy/receipt.json for zero-LSB same-host comparison")
    parser.add_argument("--output", type=Path, default=OUTPUT, help="Evidence directory for uniquely named runs")
    parser.add_argument("--case", action="append", help="Run only the named case; repeat for multiple cases")
    parser.add_argument("--timeout", type=int, default=120, help="Per-host timeout in seconds")
    args = parser.parse_args()
    if args.timeout <= 0:
        parser.error("--timeout must be positive")
    output = args.output.resolve() / uuid4().hex
    output.mkdir(parents=True)
    report = {"schema_version": 1, "runs": [], "comparisons": [], "exit_code": 1}
    try:
        report["exit_code"] = verify(args, output, report)
    except ERRORS as error:
        report["error"] = str(error)
    path = output / "report.json"
    write_json(path, report)
    print(f"AspectRatioFitter exit={report['exit_code']} {path}")
    return report["exit_code"]


if __name__ == "__main__":
    raise SystemExit(main())
