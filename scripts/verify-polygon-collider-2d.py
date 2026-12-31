#!/usr/bin/env python3
"""Run a frozen Windows Release pair and report polygon acceptance coverage."""
import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import re
import struct
import subprocess
import sys
from uuid import uuid4

ROOT = Path(__file__).resolve().parents[1]
PROOF = ROOT / "tmp/docs-artifacts/polygon-collider-2d"
LEGACY = ROOT / "crates/me-scene/tests/fixtures"
EDITOR_CASES = {
    "PC-03": ["PC-03"],
    "PC-06": ["PC-06.transaction", "PC-06.cancel", "PC-06.handles", "PC-06.overlap"],
    "PC-07": ["PC-07"],
}
RUNTIME_CASES = ("PC-01", "PC-02", "PC-03", "PC-04", "PC-05", "PC-07", "PC-08")
FRAMES = {
    "PC-03": ("pc03-loaded", "pc03-repaired"),
    "PC-06.transaction": ("pc06-normal", "pc06-v5-hover", "pc06-v5-press", "pc06-v5-move-2",
                          "pc06-valid-release", "pc06-invalid-draft", "pc06-invalid-release"),
    "PC-06.handles": ("pc06-midpoint-insert", "pc06-delete", "pc06-minimum", "pc06-maximum",
                      "pc06-degenerate", "pc06-reversible"),
    "PC-06.overlap": ("pc06-overlap-distance", "pc06-overlap-kind", "pc06-overlap-index"),
    "PC-07": ("pc07-play", "pc07-pause", "pc07-stop"),
}
INPUTS = ("crates", "assets", ".cargo", "Cargo.toml", "Cargo.lock", "scripts/verify-physics-2d-joints.py")
EVIDENCE_ERRORS = (OSError, ValueError, KeyError, TypeError, IndexError, AttributeError, OverflowError, subprocess.SubprocessError)
EPS = 1e-4
U = [[0, 0], [4, 0], [4, 4], [3, 4], [3, 1], [1, 1], [1, 4], [0, 4]]


def need(condition, message):
    if not condition:
        raise ValueError(message)


def recorded_path(value, directory):
    if os.name == "nt":
        if value.startswith("\\\\?\\UNC\\"):
            value = "\\\\" + value[8:]
        elif value.startswith("\\\\?\\"):
            value = value[4:]
    path = (ROOT / value).resolve(strict=True)
    need(path.is_relative_to(directory.resolve()), f"Evidence path is outside {directory}: {path}")
    return path


def close(actual, expected):
    return type(actual) in (float, int) and math.isclose(actual, expected, abs_tol=EPS, rel_tol=0)


def vector(actual, expected):
    return len(actual) == len(expected) and all(close(a, e) for a, e in zip(actual, expected))


def read_json(path):
    def read_number(raw):
        number = float(raw)
        need(math.isfinite(number), f"Nonfinite number in {path}")
        return number

    return json.loads(path.read_text(encoding="utf-8-sig"), parse_float=read_number, parse_constant=read_number)


def fingerprint(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def png_size(path):
    with path.open("rb") as stream:
        header = stream.read(24)
    if header[:16] != b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR":
        raise ValueError(f"Invalid PNG {path}")
    return list(struct.unpack(">II", header[16:24]))


def run(name, argv, run_dir, jobs, timeout=180):
    log = run_dir / f"{name}.log"
    command = list(map(str, argv))
    status = None
    error = None
    with log.open("wb") as output:
        try:
            status = subprocess.run(
                command, cwd=ROOT, stdout=output, stderr=subprocess.STDOUT, timeout=timeout,
                env=dict(os.environ, RUST_LOG="info", NO_COLOR="1"),
                creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0),
            ).returncode
        except (OSError, subprocess.TimeoutExpired) as exc:
            error = str(exc)
    jobs[name] = {"argv": command, "exit": status, "error": error, "log": str(log.relative_to(run_dir))}
    return status == 0


def checked(check):
    try:
        return {"status": "passed", **(check() or {})}
    except EVIDENCE_ERRORS as exc:
        return {"status": "failed", "error": str(exc)}


def read_cases(report, filename, run_dir, required):
    path = report.pop("path") / filename
    report["report"] = str(path.relative_to(run_dir))
    data = read_json(path)
    report["report_sha256"] = fingerprint(path)
    cases = {case["id"]: case for case in data["cases"]}
    need(data["schema_version"] == 1 and set(cases) == set(required) and len(data["cases"]) == len(cases),
         f"Unexpected report schema or cases in {path}")
    passed = sum(case["status"] == "passed" for case in cases.values())
    need((data["passed"], data["failed"]) == (passed, len(cases) - passed), f"Inconsistent case counts in {path}")
    return data, cases


def index_steps(case, key):
    need(case["status"] == "passed" and case["error"] is None, f"{case['id']}: {case['status']} {case['error']}")
    steps = {key(step): step for step in case["steps"]}
    need(steps and len(steps) == len(case["steps"]), f"{case['id']}: missing or repeated steps")
    return steps


def editor_case(case, directory, dimensions, run_dir):
    steps = index_steps(case, lambda step: step["id"])
    frames = {}
    for step in FRAMES.get(case["id"], ()):
        need("frame" in steps[step], f"Missing required frame for {step}")
    for step in steps.values():
        if "frame" in step:
            frame = recorded_path(str(directory / step["frame"]), directory)
            need(png_size(frame) == dimensions, f"Wrong capture dimensions for {frame}")
            frames[str(frame.relative_to(run_dir))] = fingerprint(frame)
    if case["id"] == "PC-03":
        invalid, repaired = (steps[name] for name in ("pc03-loaded", "pc03-repaired"))
        need(invalid["first_error"] == {"code": "intersecting_edges", "indices": {"edges": [0, 2]}}
             and invalid["invalid_shape_console_count"] == 1 and len(invalid["physics"]) >= 2
             and all(not probe["ray_hits"] and probe["point_hit"] is False for probe in invalid["physics"]),
             "PC-03 invalid author geometry or diagnostic differs")
        need(repaired["first_error"] is None and repaired["author"]["undo"] == 1
             and repaired["physics"][0]["ray_hits"] and repaired["physics"][0]["point_hit"] is True,
             "PC-03 author repair did not restore both queries")
    elif case["id"] == "PC-06.transaction":
        before = steps["pc06-normal"]["author"]
        restored = steps["pc06-redo"]["author"]
        need(all(steps[f"pc06-v5-move-{i}"]["author"] == before for i in (1, 2))
             and vector(steps["pc06-valid-release"]["author_points"][5], [1, 1.5])
             and restored["undo"] == before["undo"] + 1 and steps["pc06-undo"]["author_points"] == before["collider"]["shape"]["Polygon"]["vertices"],
             "PC-06 author transaction or Undo/Redo differs")
        need(steps["pc06-invalid-release"]["author"] == restored
             and steps["pc06-invalid-release"]["first_error"]["indices"] == {"edges": [1, 4]},
             "PC-06 rejected gesture mutated the author or lost conflict edges")
    elif case["id"] == "PC-06.cancel":
        for mode in ("escape", "blur", "selection", "scene", "view", "external"):
            for suffix in ("held", "change" if mode == "external" else "cancel", "late-release"):
                need(f"pc06-{mode}-{suffix}" in steps, f"Missing PC-06 {mode} {suffix} evidence")
    elif case["id"] == "PC-07":
        for name, toi in (("reopened", 3.75), ("play", 3.75), ("runtime-mutation", 4), ("repeated-play", 3.75)):
            sample, = steps[f"pc07-{name}"]["physics"]
            ray, = sample["ray_hits"]
            need(sample["fixed_step"] == 0 and sample["editor_play_steps"] == (None if name == "reopened" else 0)
                 and ray["stable_id"] == 1 and close(ray["toi"], toi), f"PC-07 Editor F0 check differs at {name}")
        before = steps["pc07-before-play"]["author"]
        need(steps["pc07-stop"]["author"] == before == steps["pc07-repeated-stop"]["author"],
             "PC-07 Stop did not restore author fields and history")
        saved = steps["pc07-saved"]["saved_scene"]
        path = recorded_path(saved["path"], directory / "project/assets")
        need(path == (directory / "project/assets/restore.mscene.ron").resolve()
             and re.fullmatch(r"[a-f0-9]{64}", saved["blake3"]), "Missing PC-07 Editor saved scene witness")
        return {"frames": frames, "saved_scene": str(path.relative_to(run_dir)), "saved_sha256": fingerprint(path),
                "saved_blake3": saved["blake3"], "saved_collider": steps["pc07-saved"]["author"]["collider"]}
    return {"frames": frames, "checkpoints": len(steps)}


def editor_replay(editor, run_dir, jobs):
    results = {}
    for label, dimensions, flags in [
        ("main", [1280, 720], []),
        ("narrow", [880, 640], ["--polygon-collider-narrow"]),
    ]:
        directory = run_dir / label
        run(f"editor-{label}", [editor, "--nographics", "--verify-polygon-collider-2d",
            directory.relative_to(ROOT), "--polygon-collider-capture", *flags], run_dir, jobs)
        report = {"path": directory, "dimensions": dimensions, "cases": {}, "frames": {}, "fixtures": {}}
        results[label] = report
        try:
            names = [name for group in EDITOR_CASES.values() for name in group]
            data, cases = read_cases(report, "editor-scene-receipt.json", run_dir, names)
            need(data["setup_error"] is None and data["capture"] is True
                 and data["dimensions"] == dict.fromkeys(("logical", "output"), dimensions),
                 f"Editor capture configuration or setup failed: {data['setup_error']}")
            for name, case in cases.items():
                result = checked(lambda: editor_case(case, directory, dimensions, run_dir))
                report["cases"][name] = result
                report["frames"].update(result.get("frames", {}))
            fixture_ids = {"crossing", "u", "restore", "triangle", "max", "flat"}
            need(set(data["fixture_blake3"]) == fixture_ids
                 and all(re.fullmatch(r"[a-f0-9]{64}", digest) for digest in data["fixture_blake3"].values()),
                 "Missing Editor source fixture identities")
            for name in sorted(fixture_ids):
                if name == "restore":
                    save = report["cases"]["PC-07"]
                    if save["status"] == "passed":
                        report["fixtures"][save["saved_scene"]] = save["saved_sha256"]
                    continue
                path = directory / "project/assets" / f"{name}.mscene.ron"
                report["fixtures"][str(path.relative_to(run_dir))] = fingerprint(path)
            report["generated_fixture_blake3"] = data["fixture_blake3"]
        except EVIDENCE_ERRORS as exc:
            report["error"] = str(exc)
    return results


def samples(steps, label, numbers):
    rows = [steps[label, n] for n in numbers]
    need(all(close(row["fixed_dt"], 1 / 60) for row in rows), f"{label}: wrong fixed delta")
    return rows


def hit(ray, entity, toi, point, normal=None, sensor=False):
    answer, = ray["hits"]
    need(answer["stable_id"] == entity and close(answer["toi"], toi) and vector(answer["point"], point)
         and answer["is_sensor"] is sensor and (normal is None or vector(answer["normal"], normal)),
         f"Unexpected ray hit {answer}, expected entity {entity}, TOI {toi}, point {point}, normal {normal}")


def contour_queries(row, mirror):
    def point(x, y):
        return [10 - x if mirror else x, y]

    rays, points = row["rays"], row["points"]
    sign = -1 if mirror else 1
    need(len(rays) == 5 and rays[0]["hits"] == [] and close(rays[0]["max_toi"], 3.9)
         and [item["hits"] for item in points] == [[], [1], [1]]
         and all(vector(item["point"], xy) for item, xy in zip(points, [point(2, 2), point(0.5, 2), point(1, 2)])),
         "Unexpected notch, point or ray count")
    origins = [point(2, 5), point(2, 5), point(0.5, 5), point(0.5, 2), point(0.5, 2)]
    for i, ray in enumerate(rays):
        need(vector(ray["origin"], origins[i]) and vector(ray["direction"], [0, -1] if i < 3 else [sign, 0])
             and ray["solid"] is (i != 4) and (i == 0 or close(ray["max_toi"], 6)), "Unexpected ray probe")
    for ray, (toi, xy, normal) in zip(rays[1:], [
        (4, point(2, 1), [0, 1]), (1, point(0.5, 4), [0, 1]),
        (0, point(0.5, 2), [-sign, 0]), (0.5, point(1, 2), [sign, 0]),
    ]):
        hit(ray, 1, toi, xy, normal)


def runtime_queries(case_id, steps, directory):
    mirrored = case_id == "PC-02"
    labels = ("entity-ccw", "entity-cw", "parent-ccw", "parent-cw") if mirrored else ("static", "dynamic")
    roundtrips = {}
    for label in labels:
        for row in samples(steps, label, (0, 1)):
            contour_queries(row, mirrored)
            if label == "dynamic":
                body, = row["bodies"]
                need(body["stable_id"] == 1 and close(body["mass"], 10), "PC-01 dynamic mass differs")
        if mirrored:
            item = steps[label, None]
            expected = U[::-1] if label.endswith("-cw") else U
            need(item["author"] == item["saved"] and item["author"]["shape"]["Polygon"]["vertices"] == expected
                 and item["reversed"] is (expected != U) and item["parent_reflection"] is label.startswith("parent-"),
                 f"{label}: saved author vertices or mirror axes differ")
            path = recorded_path(item["roundtrip"], directory / "runtime-project")
            roundtrips[str(path.relative_to(directory))] = fingerprint(path)
    if mirrored:
        offset, = samples(steps, "offset-scale", (0,))
        hit(offset["rays"][0], 1, 5.75, [5, 2.25], [0, 1])
        return {"roundtrips": roundtrips}
    return {}


def runtime_validation(steps):
    rejected = {
        "crossing": "intersecting_edges", "two-vertices": "vertex_count", "65-vertices": "vertex_count",
        "nan": "non_finite_vertex", "closed-duplicate": "short_edge", "self-touch": "intersecting_edges",
        "backtrack": "intersecting_edges", "tiny-area": "area_too_small",
    }
    for count, (label, code) in enumerate(rejected.items(), 1):
        for phase in ("sync", "resync"):
            sample, = samples(steps, f"{label}-{phase}", (0,))
            diag, = sample["diagnostics"]
            need(sample["rays"][0]["hits"] == [] and sample["points"][0]["hits"] == []
                 and diag["stable_id"] == 1 and diag["occurrences"] == count and diag["issue"]["code"] == code
                 and (label != "crossing" or diag["issue"]["indices"] == {"edges": [0, 2]}),
                 f"PC-03 invalid shape diagnostic or query mismatch at {label}-{phase}")
    for label in ("triangle", "64-vertices", "rectangle", "rectangle-reversed", "collinear-midpoint"):
        sample, = samples(steps, label, (0,))
        need([h["stable_id"] for h in sample["rays"][0]["hits"]] == [1] and sample["points"][0]["hits"] == [1]
             and sample["diagnostics"] == [], f"PC-03 legal shape did not recover at {label}")


def runtime_seam(steps):
    zero, *frames = samples(steps, "seam", range(211))
    hit(zero["rays"][0], 1, 0.5, [2, 2], [0, 1])
    edges = [edge for edge in zero["internal_edges"] if any(vector(end, [2, 2]) for end in edge)]
    need(len(edges) == zero["edges_at_seam"] and len(edges) >= 2 and zero["bodies"][0]["position"][0] < 2,
         "PC-04 missing internal shared edge or starting position")
    for step, row in enumerate(frames, 1):
        body, = row["bodies"]
        collisions = [(e["kind"], e["a"], e["b"]) for e in row["events"]["collisions"]]
        need(body["stable_id"] == 2 and 2.12 <= body["position"][1] <= 2.18 and 0.95 <= body["linear_velocity"][0] <= 1.05
             and row["contacts"] and all((c["a"], c["b"]) == (1, 2) and c["normal_a_to_b"][1] >= 0.99 for c in row["contacts"])
             and collisions == ([("Enter", 1, 2)] if step == 1 else []) and row["events"]["triggers"] == [],
             f"PC-04 body, support or events differ at F{step}")
    final_x = frames[-1]["bodies"][0]["position"][0]
    need(3.65 <= final_x <= 3.85, f"PC-04 final X did not reach the far side of the seam: {final_x}")
    return {"final_x": final_x, "fixed_steps": len(frames)}


def runtime_triggers(steps):
    transitions = {}
    for label, expected in (("allowed", [(2, "Enter"), (38, "Exit")]), ("sensor-denies", []),
                            ("mover-denies", []), ("disable-at-f11", [(2, "Enter"), (11, "Exit")])):
        zero, *rows = samples(steps, label, range(39))
        default, allowed, wrong = zero["rays"]
        need(default["include_sensors"] is False and default["hits"] == [] and allowed["include_sensors"] is True
             and allowed["layer_mask"] == 8 and wrong["layer_mask"] == 16 and wrong["hits"] == [], f"PC-05 ray filter differs in {label}")
        hit(allowed, 1, 4, [2, 1], [0, 1], sensor=True)
        actual = []
        for row, x in zip(rows, [-1, *(0.25 + i * 0.1 for i in range(36)), 5]):
            body, = row["bodies"]
            need(body["stable_id"] == 2 and vector(body["position"], [x, 0.5]) and row["events"]["collisions"] == [],
                 f"PC-05 unexpected mover or collision at {label} F{row['fixed_step']}")
            for event in row["events"]["triggers"]:
                need((event["sensor"], event["other"]) == (1, 2), f"PC-05 wrong event owner in {label}")
                actual.append((row["fixed_step"], event["kind"]))
        need(actual == expected, f"PC-05 {label}: expected {expected}, got {actual}")
        transitions[label] = actual
    return {"transitions": transitions}


def runtime_restore(steps, directory, run_dir, author):
    need(author["status"] == "passed", "PC-07 requires the corresponding Editor author save")
    step, = samples(steps, "reopened", (0,))
    ray, = step["rays"]
    hit(ray, 1, 3.75, [2, 1.25])
    point, = step["points"]
    need(point["hits"] == [1] and vector(point["point"], [0.5, 2]), "PC-07 reopened point query differs")
    archive = step["archive"]
    saved = run_dir / author["saved_scene"]
    source = recorded_path(archive["editor_saved_scene"], run_dir)
    copy = recorded_path(archive["loaded_copy"], directory / "runtime-project")
    need(source == saved.resolve() and copy == (directory / "runtime-project/assets/pc07-editor-saved.mscene.ron").resolve(),
         "PC-07 host used a different saved scene or loaded copy")
    hashes = {"saved_before_player": author["saved_sha256"], "saved": fingerprint(source), "loaded_copy": fingerprint(copy)}
    need(len(set(hashes.values())) == 1, f"PC-07 saved bytes differ: {hashes}")
    need(archive["decoded"] == archive["runtime"] == author["saved_collider"], "PC-07 reopened author fields differ")
    return {"fixed_step": step["fixed_step"], "toi": ray["hits"][0]["toi"], "sha256": hashes,
            "saved_scene": author["saved_scene"], "loaded_copy": str(copy.relative_to(run_dir))}


def runtime_legacy(steps, directory, fixtures, run_dir):
    versions = set()
    artifacts = {}
    for family in ("query", "fields"):
        fixture = "pc08" if family == "query" else "fields"
        for old in ("ron", "bin"):
            prefix = f"pc08-{family}-{old}"
            probes = []
            if family == "query":
                probes.extend(samples(steps, f"{prefix}-old", (0, 1)))
            for new in ("ron", "bin"):
                row = steps[f"{prefix}-archive-{new}", None]
                source = LEGACY / f"polygon-collider-{fixture}-v33.mscene.{old}"
                key = source.relative_to(ROOT).as_posix()
                need(row["fixture"] == key, f"Wrong legacy fixture in {prefix}")
                project = directory / "runtime-project"
                input_path = recorded_path(row["input"], project)
                need(fingerprint(input_path) == fixtures[key], f"Legacy fixture input changed: {input_path}")
                output = recorded_path(row["output"], project)
                need(output.name == f"{prefix}-current.mscene.{new}", f"Missing actual resaved archive for {prefix}/{new}")
                fields = row["decoded"]
                need([entity for entity, _ in fields] == [1, 2, 3, 4]
                     and fields == row["captured"] == row["resaved"] == row["reopened"],
                     f"PC-08 collider fields changed in {prefix}/{new}")
                need(row["old_binary_magic"] == "MSCENE33", f"Wrong original binary magic in {prefix}/{new}")
                if new == "bin":
                    with output.open("rb") as stream:
                        actual_magic = stream.read(8).decode("ascii")
                    need(actual_magic == row["current_binary_magic"] and (re.fullmatch(r"MSCEN[1-9][0-9]{2}", actual_magic)
                         or re.fullmatch(r"MSCENE\d{2}", actual_magic) and int(actual_magic[6:]) > 33), f"Wrong resaved archive magic in {output}: {actual_magic}")
                need(type(row["schema_version"]) is int and row["schema_version"] > 33, f"Wrong schema version in {prefix}/{new}")
                versions.add((row["current_binary_magic"], row["schema_version"]))
                artifacts[str(output.relative_to(run_dir))] = fingerprint(output)
                if family == "query":
                    probes.extend(samples(steps, f"{prefix}-current-{new}", (0,)))
            for sample in probes:
                need(len(sample["rays"]) == 4 and sample["events"] == {"collisions": [], "triggers": []},
                     f"Wrong legacy ray or event count in {sample['id']}")
                for i, (ray, toi) in enumerate(zip(sample["rays"], (2.5, 2.5, 2.5, 2))):
                    hit(ray, i + 1, toi, [i * 4, 3 - toi], [0, 1])
    (magic, schema), = versions
    return {"old_magic": "MSCENE33", "current_magic": magic, "schema_version": schema, "archives": artifacts}


def runtime_case(case, directory, run_dir, fixtures, author):
    steps = index_steps(case, lambda step: (step["id"], step.get("fixed_step")))
    inputs = {}
    project = (directory / "runtime-project").resolve()
    for value in case["inputs"]:
        path = recorded_path(value, run_dir)
        if case["id"] == "PC-07" and path == (run_dir / author.get("saved_scene", "")).resolve():
            continue
        need(path.is_relative_to(project), f"Unexpected runtime input {path}")
        inputs[path.relative_to(project).as_posix()] = fingerprint(path)
    need(inputs, f"Missing runtime fixtures for {case['id']}")
    result = {"checkpoints": len(steps), "inputs": inputs}
    case_id = case["id"]
    if case_id in ("PC-01", "PC-02"):
        result.update(runtime_queries(case_id, steps, directory))
    elif case_id == "PC-03":
        runtime_validation(steps)
    elif case_id == "PC-04":
        result.update(runtime_seam(steps))
    elif case_id == "PC-05":
        result.update(runtime_triggers(steps))
    elif case_id == "PC-07":
        result.update(runtime_restore(steps, directory, run_dir, author))
    else:
        result.update(runtime_legacy(steps, directory, fixtures, run_dir))
    return result


def runtime_report(directory, mode, run_dir, fixtures, author, job):
    result = {"path": directory, "cases": {}}
    try:
        data, cases = read_cases(result, f"{mode}-runtime-receipt.json", run_dir, RUNTIME_CASES)
        need(data["host"] == mode and data["exit_code"] == int(data["failed"] != 0),
             f"Wrong {mode} host or runtime exit in receipt")
        if job["exit"] == 0:
            need(data["exit_code"] == 0, f"{mode} process succeeded despite failed runtime checks")
        for name, case in cases.items():
            result["cases"][name] = checked(lambda: runtime_case(case, directory, run_dir, fixtures, author))
    except EVIDENCE_ERRORS as exc:
        result["error"] = str(exc)
    return result


def regression(editor, player, run_dir, jobs):
    old = run("old-physics-2d", [editor, "--nographics", "--verify-physics-2d",
        run_dir / "old-physics-2d"], run_dir, jobs)
    joints = run("old-joints-2d", [sys.executable, "-B", ROOT / "scripts/verify-physics-2d-joints.py",
        "--editor", editor, "--player", player], run_dir, jobs, 720)
    return {"status": "passed" if old and joints else "failed", "old_physics_2d": old, "old_joints_2d": joints}


def evaluate(binaries, run_dir, fixtures, jobs):
    editor = editor_replay(binaries["editor"], run_dir, jobs)
    authors = {label: data["cases"].get("PC-07", {"status": "not_run"}) for label, data in editor.items()}
    runtime = {
        label: runtime_report(run_dir / label, "editor", run_dir, fixtures, author, jobs[f"editor-{label}"])
        for label, author in authors.items()
    }
    main = authors["main"]
    if jobs["editor-main"]["exit"] == 0 and main["status"] == "passed" and "error" not in editor["main"]:
        saved = run_dir / main["saved_scene"]
        player_dir = run_dir / "player-polygon"
        run("player-polygon-entry", [binaries["player"], "--nographics", "--verify-polygon-collider-2d",
            player_dir.relative_to(ROOT), "--polygon-collider-scene", saved.relative_to(ROOT)], run_dir, jobs)
        runtime["player"] = runtime_report(player_dir, "player", run_dir, fixtures, main, jobs["player-polygon-entry"])
    else:
        reason = "Player skipped because the main Editor PC-07 save was not verified"
        runtime["player"] = {"cases": {}, "error": reason}
        jobs["player-polygon-entry"] = {"argv": None, "exit": None, "error": reason, "log": None}
    regression_result = regression(binaries["editor"], binaries["player"], run_dir, jobs)
    cases = {}
    for number in range(1, 9):
        case_id = f"PC-{number:02}"
        author_results = {
            label: {key: data["cases"].get(key, {"status": "not_run"}) for key in EDITOR_CASES[case_id]}
            for label, data in editor.items()
        } if case_id in EDITOR_CASES else {}
        runtime_results = {
            label: data["cases"].get(case_id, {"status": "not_run", "error": data.get("error")})
            for label, data in runtime.items()
        } if case_id in RUNTIME_CASES else {}
        errors = []
        for label, checks in author_results.items():
            if jobs[f"editor-{label}"]["exit"] != 0 or "error" in editor[label] or any(c["status"] != "passed" for c in checks.values()):
                errors.append(f"{label} Editor author gate failed")
        for label, check in runtime_results.items():
            job = "player-polygon-entry" if label == "player" else f"editor-{label}"
            if jobs[job]["exit"] != 0 or "error" in runtime[label] or check["status"] != "passed":
                errors.append(f"{label} runtime gate failed")
        if not errors and case_id in RUNTIME_CASES and case_id not in ("PC-07", "PC-08"):
            match_inputs = all(check["inputs"] == runtime_results["main"]["inputs"] for check in runtime_results.values())
            if not match_inputs:
                errors.append("Runtime fixture fingerprints differ between hosts")
        if not errors and case_id == "PC-08":
            versions = {(check["current_magic"], check["schema_version"]) for check in runtime_results.values()}
            if len(versions) != 1:
                errors.append(f"Hosts disagree on the current archive version: {sorted(versions)}")
            if regression_result["status"] != "passed":
                errors.append("Native legacy 2D regression failed")
        cases[case_id] = {"status": "failed" if errors else "passed", "author": author_results,
                          "runtime": runtime_results, "errors": errors}
    return cases, editor, runtime, regression_result


def check_source(revision):
    need(re.fullmatch(r"[a-f0-9]{40}", revision)
         and subprocess.run(["git", "diff", "--quiet", revision, "--", *INPUTS], cwd=ROOT).returncode == 0,
         "Tracked build or fixture inputs differ from the candidate")
    need(not subprocess.check_output(["git", "ls-files", "--others", "--exclude-standard", "--", *INPUTS], cwd=ROOT),
         "Untracked build or fixture inputs present")


def legacy_fixtures():
    paths = [LEGACY / f"polygon-collider-{family}-v33.mscene.{format}"
             for family in ("pc08", "fields") for format in ("ron", "bin")]
    return {path.relative_to(ROOT).as_posix(): fingerprint(path) for path in paths}


def verify_frozen(hashes, binaries, candidate_path, candidate_hash, revision, fixtures):
    need(hashes == {name: fingerprint(path) for name, path in binaries.items()}, "Candidate binary changed during replay")
    need(candidate_hash == fingerprint(candidate_path), "Candidate manifest changed during replay")
    need(fixtures == legacy_fixtures(), "Legacy input fixture changed during replay")
    check_source(revision)


def main():
    parser = argparse.ArgumentParser()
    for arg in ("editor", "player"):
        parser.add_argument(f"--{arg}", type=Path, required=True)
    parser.add_argument("--candidate", type=Path, help="defaults to candidate.json next to Editor")
    parser.add_argument("--output", type=Path, default=PROOF)
    args = parser.parse_args()
    base = args.output.resolve()
    if not base.is_relative_to(PROOF.resolve()):
        parser.error(f"output must be inside {PROOF}")
    candidate_path = (args.candidate or args.editor.parent / "candidate.json").resolve()
    try:
        fingerprint_initial = fingerprint(candidate_path)
        candidate = read_json(candidate_path)
        binaries = {name: getattr(args, name).resolve(strict=True) for name in ("editor", "player")}
        hashes = {name: fingerprint(path) for name, path in binaries.items()}
        need(candidate["build_exit"] == 0 and candidate["source"] == candidate["source_after"]
             and candidate["profile"] == "release" and candidate["target"] == "x86_64-pc-windows-msvc"
             and all(hashes[name] == candidate["artifacts"][f"me-{name}"]["sha256"] for name in binaries),
             "Binary identity or candidate configuration mismatch")
        revision = candidate["source"]["commit"]
        configuration, build_argv = candidate["configuration"], candidate["build_argv"]
        check_source(revision)
        fixtures = legacy_fixtures()
    except EVIDENCE_ERRORS as exc:
        parser.error(str(exc))
    run_dir = base / f"run-{uuid4().hex[:8]}"
    run_dir.mkdir(parents=True, exist_ok=False)

    jobs = {}
    cases, editor, runtime, regression_result = evaluate(binaries, run_dir, fixtures, jobs)
    frozen = checked(lambda: verify_frozen(hashes, binaries, candidate_path, fingerprint_initial, revision, fixtures))
    verified_after = frozen["status"] == "passed"
    report = {
        "frozen_identity_verified_after_run": verified_after, "frozen_identity": frozen,
        "status": "passed" if verified_after and all(case["status"] == "passed" for case in cases.values())
        and all(job["exit"] == 0 for job in jobs.values()) else "failed",
        "build_configuration": configuration, "build_argv": build_argv,
        "candidate": str(candidate_path), "candidate_sha256": fingerprint_initial,
        "revision": revision, "cwd": str(ROOT), "binaries": hashes, "fixtures": fixtures,
        "cases": cases, "editor_capture": editor, "runtime": runtime, "regression": regression_result, "jobs": jobs,
        "repro": ["crew-build", "--", "python", "scripts/verify-polygon-collider-2d.py",
            "--editor", str(binaries["editor"]), "--player", str(binaries["player"]),
            "--candidate", str(candidate_path), "--output", str(base)],
    }
    receipt = run_dir / "receipt.json"
    receipt.write_text(json.dumps(report, indent=2, ensure_ascii=False, allow_nan=False) + "\n", encoding="utf-8")
    for case_id, result in cases.items():
        print(f"{case_id}: {result['status']}")
    print(f"Regression: {regression_result['status']}. Receipt: {receipt}")
    return int(report["status"] != "passed")


if __name__ == "__main__":
    raise SystemExit(main())
