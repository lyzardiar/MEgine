"""Run the SE-04/05 fixture matrix and optionally the Editor SE-06 session."""

import argparse
import json
import math
import subprocess
import sys
from pathlib import Path


FIXTURE = Path("assets/particles-2d-subemitters")
ARTIFACTS = Path("tmp/docs-artifacts")


def compare(actual, expected, path, tolerance, subset=False):
    if isinstance(expected, dict) and isinstance(actual, dict):
        if not subset and actual.keys() != expected.keys():
            raise ValueError(f"{path}: different fields")
        for key, value in expected.items():
            compare(actual[key], value, f"{path}/{key}", tolerance, subset)
    elif isinstance(expected, list) and isinstance(actual, list):
        for index, (a, b) in enumerate(zip(actual, expected, strict=True)):
            compare(a, b, f"{path}/{index}", tolerance, subset)
    elif type(expected) is float and type(actual) in (float, int):
        if not math.isclose(actual, expected, rel_tol=0, abs_tol=tolerance):
            raise ValueError(f"{path}: {actual} != {expected}")
    elif type(actual) is not type(expected) or actual != expected:
        raise ValueError(f"{path}: {actual!r} != {expected!r}")


def verify_frames(report, case, tolerance):
    frames = report["frames"]
    for actual, expected in zip(frames, case["frames"], strict=True):
        step = actual["subemitters"].copy()
        for key in ("drops", "rejections"):
            step[key] = {name: count for name, count in step[key].items() if count}
            compare(step[key], expected["subemitters"][key], key, tolerance)
        expected_step = expected["subemitters"]
        births = [{**birth, "world_xyz": list(map(float, birth["world_xyz"]))} for birth in expected_step["births"]]
        compare({**actual, "subemitters": step}, {**expected, "subemitters": {**expected_step, "births": births}},
                f"F{expected['frame']}", tolerance, subset=True)
    receipts = []
    warnings = []
    for frame in frames:
        for action in frame.get("actions", []):
            compare(action["after_frame"], frame["frame"], "action frame", tolerance)
            receipts.append(action)
        warnings.extend(frame["subemitters"]["warnings"])
    expected_receipts = []
    expected_warnings = []
    for checkpoint in case["checkpoints"]:
        if "after_frame" in checkpoint:
            action, entity = checkpoint["action"], checkpoint["id"]
            expected_receipts.append({**checkpoint, "record_id_before": None if action == "restore_entity" else entity,
                                      "record_id_after": None if action == "delete_entity" else entity})
            if action in ("stop_emitter", "disable_emitter"):
                for frame in frames[checkpoint["after_frame"] + 1:]:
                    compare(sum(e["alive"] for e in frame["emitters"] if e["id"] == entity), 0, "stopped parent pool", tolerance)
        elif "diagnostic" in checkpoint:
            target = 42 if checkpoint["diagnostic"] == "SubEmitterTargetMissing" else checkpoint["parent_id"]
            row = {"parent_id": checkpoint["parent_id"], "slot": checkpoint["slot"], "target_id": target,
                   "reason": checkpoint["diagnostic"]}
            expected_warnings.extend([row] * checkpoint["count"])
            first_rejection = next(f for f in frames if f["subemitters"]["rejections"][row["reason"]])
            compare(first_rejection["subemitters"]["warnings"], [row], "first rejection warning", tolerance)
        elif "particle_local_xyz" in checkpoint:
            births = frames[checkpoint["frame"]]["subemitters"]["births"]
            positions = [birth["local_xyz"] for birth in births if birth["target_id"] == checkpoint["emitter"]]
            compare(positions, [list(map(float, checkpoint["particle_local_xyz"]))], "Local pool", tolerance)
        elif "emitter" in checkpoint:
            steps = checkpoint.get("frames", [checkpoint.get("frame")])
            for step in steps:
                emitter = next(e for e in frames[step]["emitters"] if e["id"] == checkpoint["emitter"])
                evidence = {**emitter, **emitter["collision"]}
                expected = {key: val for key, val in checkpoint.items() if key not in ("frames", "frame", "emitter")}
                compare(evidence, expected, f"F{step}/emitter {emitter['id']}", tolerance, subset=True)
    if case["id"] == "SE-04-recovery":
        expected_warnings.append({"parent_id": 10, "slot": "Collision", "target_id": 42, "reason": "SubEmitterTargetMissing"})
        compare(frames[2]["subemitters"]["warnings"], expected_warnings, "F2/recovery warning", tolerance)
    compare(receipts, expected_receipts, "actions", tolerance)
    compare(warnings, expected_warnings, "warnings", tolerance)


def compare_old(baseline, candidate, tolerance):
    for frame, (old, new) in enumerate(zip(baseline["frames"], candidate["frames"], strict=True)):
        compare(new["frame"], frame, "candidate frame", tolerance)
        compare({"frame": new["frame"], "emitters": new["emitters"]}, old, f"F{frame}/old replay", tolerance)
        zero = dict.fromkeys(("requested", "born", "dropped", "rejected", "alive"), 0)
        zero.update({key: [] for key in ("requests", "births", "warnings")})
        step = new["subemitters"]
        zero.update({key: dict.fromkeys(step[key], 0) for key in ("drops", "rejections")})
        compare(step, zero, f"F{frame}/empty subemitters", tolerance)
        compare(new.get("actions", []), [], f"F{frame}/empty actions", tolerance)
    compare(len(candidate["frames"]), 6, "old replay frame count", tolerance)


def read(path):
    return json.loads(path.read_text(encoding="utf-8-sig"))


def run(args, output, name):
    with (output / f"{name}.log").open("wb") as log:
        result = subprocess.run(args, stdout=log, stderr=subprocess.STDOUT, check=False)
    (output / f"{name}.exit").write_text(f"{result.returncode}\n", encoding="ascii")
    if result.returncode:
        raise ValueError(f"{name} exited {result.returncode}; see {output / (name + '.log')}")


def run_matrix(executable, host, output, truth, variants):
    flag = "--verify-particles-2d-subemitters" if host == "editor" else "--particle-2d-subemitters-report"
    for case in truth["cases"]:
        case_id = case["id"]
        if not case_id.startswith(("SE-04", "SE-05")) and (host != "editor" or case_id != "SE-06-session"):
            continue
        name = f"{case_id}-{host}"
        report = output / f"{name}.json"
        scene = Path("scenes") / f"{case['scene']}.mscene.ron"
        project = variants / case["scene_variant"] if case["scene_variant"] else FIXTURE
        args = [executable, "--nographics", flag, report, "--project", project, "--scene", scene,
                "--frames", str(case["frames"][-1]["frame"]), *case["flags"]]
        actions = [row for row in case["checkpoints"] if "after_frame" in row]
        if actions:
            action_file = output / f"{case_id}-actions.json"
            action_file.write_text(json.dumps(actions), encoding="utf-8")
            args.extend(("--particle-2d-subemitter-actions", action_file))
        if case_id == "SE-06-session":
            args.append("--particle-2d-subemitter-preview-session")
        run(args, output, name)
        result = read(report)
        verify_frames(result, case, truth["world_abs_tolerance"])
        session = result.get("preview_session") if case_id == "SE-06-session" else None
        if case_id == "SE-06-session":
            if not session or not session["passed"] or not session["checks"] or not all(session["checks"].values()):
                raise ValueError("SE-06 session checks are missing or failed")
            compare([row["frame"] for row in session["scrub"]], case["checkpoints"][-1]["frames"], "Scrub order", 0)
        checks = f", {len(session['checks'])} session checks" if session else ""
        print(f"{name}: {len(result['frames'])} frames{checks} OK", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path)
    parser.add_argument("--editor", type=Path)
    parser.add_argument("--player", type=Path)
    parser.add_argument("--compare-old", nargs=2, type=Path, metavar=("BASELINE", "CANDIDATE"))
    args = parser.parse_args()
    truth = read(FIXTURE / "truth.json")
    if args.compare_old:
        compare_old(*(read(path) for path in args.compare_old), truth["world_abs_tolerance"])
        print("old replay: F0..F5 OK")
    if args.editor or args.player:
        if not args.output or not args.output.resolve().is_relative_to(ARTIFACTS.resolve()):
            parser.error("--output must be under tmp/docs-artifacts")
        args.output.mkdir(parents=True, exist_ok=False)
        variants = args.output / "variants"
        run([sys.executable, "-B", FIXTURE / "fixture.py", "--stage", variants], args.output, "fixture")
        for host, exe in (("editor", args.editor), ("player", args.player)):
            if exe:
                run_matrix(exe.resolve(strict=True), host, args.output, truth, variants)
    elif not args.compare_old:
        parser.error("supply --editor, --player or --compare-old")


if __name__ == "__main__":
    try:
        main()
    except (KeyError, StopIteration, ValueError) as error:
        raise SystemExit(str(error)) from error
