#!/usr/bin/env python3
"""Run a frozen Windows Release pair and report polygon acceptance coverage."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import struct
import subprocess
from uuid import uuid4

ROOT = Path(__file__).resolve().parents[1]
PROOF = ROOT / "tmp/docs-artifacts/polygon-collider-2d"
LEGACY = ROOT / "crates/me-scene/tests/fixtures"
EDITOR_CASES = {
    "PC-03": ["PC-03"],
    "PC-06": ["PC-06.transaction", "PC-06.cancel", "PC-06.handles", "PC-06.overlap"],
    "PC-07": ["PC-07"],
}


def read_json(path):
    return json.loads(path.read_text(encoding="utf-8-sig"))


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


def editor_replay(editor, run_dir, jobs):
    results = {}
    for label, dimensions, flags in [
        ("main", [1280, 720], []),
        ("narrow", [880, 640], ["--polygon-collider-narrow"]),
    ]:
        directory = run_dir / label
        run(f"editor-{label}", [editor, "--nographics", "--verify-polygon-collider-2d",
            directory.relative_to(ROOT), "--polygon-collider-capture", *flags], run_dir, jobs)
        report_path = directory / "editor-scene-receipt.json"
        report = {
            "report": str(report_path.relative_to(run_dir)), "dimensions": dimensions,
            "cases": {}, "frames": {}, "fixtures": {},
        }
        results[label] = report
        try:
            data = read_json(report_path)
            if data["setup_error"] or not data["capture"] or set(map(tuple, data["dimensions"].values())) != {tuple(dimensions)}:
                raise ValueError(data["setup_error"] or "Wrong capture configuration")
            report["cases"] = {case["id"]: case["status"] for case in data["cases"]}
            for case in data["cases"]:
                for step in case["steps"]:
                    if "frame" in step:
                        frame = directory / step["frame"]
                        if png_size(frame) != dimensions:
                            raise ValueError(f"Wrong frame size {frame}")
                        report["frames"][str(frame.relative_to(run_dir))] = fingerprint(frame)
            report["fixtures"] = {
                str(path.relative_to(run_dir)): fingerprint(path)
                for path in sorted((directory / "project/assets").glob("*.mscene.ron"))
            }
            report["generated_fixture_blake3"] = data["fixture_blake3"]
        except (OSError, ValueError, KeyError) as exc:
            report["error"] = str(exc)
    return results


def player_capture(player, run_dir, jobs, name, project, scene, steps=0):
    frame = run_dir / f"{name}.png"
    report = run_dir / f"{name}.json"
    if not run(name, [player, "--project", project, "--scene", scene,
        "--headless-capture", frame, "--physics-2d-joints-state", report,
        "--frames", steps, "--width", "320", "--height", "180"], run_dir, jobs):
        return False
    try:
        data = read_json(report)
        if png_size(frame) != [320, 180] or data["fixed_steps"] != steps or data["dimensions"] != [320, 180]:
            raise ValueError("Wrong fixed-step count or frame size")
        jobs[name]["frame_sha256"] = fingerprint(frame)
        jobs[name]["report_sha256"] = fingerprint(report)
        return True
    except (OSError, ValueError, KeyError) as exc:
        jobs[name]["error"] = str(exc)
        return False


def player_seam(player, run_dir, jobs):
    project = run_dir / "seam-project"
    project.mkdir()
    scene = project / "seam.mscene.ron"
    schema = re.search(r"SCENE_SCHEMA_VERSION: u32 = (\d+)", (ROOT / "crates/me-scene/src/format.rs").read_text(encoding="utf-8"))[1]
    scene.write_text(f"""(
        schema_version: {schema}, name: "PC-04", entities: [
          (stable_id: 1, name: "Seam", tag: "", translation: (4.0,2.0,0.0),
           rotation: (0.0,0.0,1.0,0.0), scale: (1.0,1.0,1.0),
           collider_2d: Some((shape: Polygon(vertices: [(0.0,0.0),(2.0,0.0),(4.0,0.0),(4.0,2.0),(3.0,2.0),(3.0,1.0),(1.0,1.0),(1.0,2.0),(0.0,2.0)]),
             friction: 0.0, restitution: 0.0))),
          (stable_id: 2, name: "Probe", tag: "", translation: (0.25,2.15,0.0),
           rotation: (0.0,0.0,0.0,1.0), scale: (1.0,1.0,1.0),
           collider_2d: Some((shape: Ball(radius: 0.15), friction: 0.0, restitution: 0.0)),
           rigid_body_2d: Some((kind: Dynamic, lock_rotation: true, linear_velocity: (1.0,0.0)))),
        ])""", encoding="utf-8")
    observations = {}
    for step in (0, 1, 105, 106, 210):
        name = f"player-seam-f{step}"
        if player_capture(player, run_dir, jobs, name, project, scene.name, step):
            data = read_json(run_dir / f"{name}.json")
            probe = data["bodies"].get("2", {})
            position = probe.get("position")
            passed = bool(position) and 2.12 <= position[1] <= 2.18
            if step == 210:
                passed = passed and 3.65 <= position[0] <= 3.85
            observations[str(step)] = {"position": position, "fixed_dt": data["fixed_dt"], "passed": passed}
        else:
            observations[str(step)] = {"passed": False}
    before = observations["105"].get("position")
    after = observations["106"].get("position")
    return {"fixture_sha256": fingerprint(scene), "samples": observations,
        "crossed_seam_by_f106": bool(before and after and before[0] <= 2.0001 < after[0])}


def regression(editor, player, run_dir, jobs):
    shared = run("shared-physics", ["cargo", "test", "--locked", "--offline", "--release",
        "-p", "me-physics", "-p", "me-scene", "--lib", "--", "--nocapture"], run_dir, jobs, 1800)
    old = run("old-physics-2d", [editor, "--nographics", "--verify-physics-2d",
        run_dir / "old-physics-2d"], run_dir, jobs)
    joints = run("old-joints-2d", ["python", "-B", ROOT / "scripts/verify-physics-2d-joints.py",
        "--editor", editor, "--player", player], run_dir, jobs, 720)
    output = (run_dir / jobs["shared-physics"]["log"]).read_text(encoding="utf-8", errors="replace")
    return {
        "status": "passed" if shared and old and joints else "failed",
        "shared_test_summary": re.findall(r"test result:.*", output),
        "polygon_tests_passed": re.findall(r"test ([\w:]*polygon[\w:]*) \.\.\. ok", output),
        "seam": next((line.strip() for line in output.splitlines() if line.startswith("PC-04 F210")), None),
        "old_physics_2d": old, "old_joints_2d": joints,
    }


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
    candidate = read_json(candidate_path)
    binaries = {name: getattr(args, name).resolve() for name in ("editor", "player")}
    hashes = {name: fingerprint(path) for name, path in binaries.items()}
    if (
        candidate["build_exit"] != 0 or candidate["source"] != candidate["source_after"]
        or candidate["profile"] != "release" or candidate["target"] != "x86_64-pc-windows-msvc"
        or any(hashes[name] != candidate["artifacts"][f"me-{name}"]["sha256"] for name in binaries)
    ):
        parser.error("binary identity or candidate configuration mismatch")
    revision = candidate["source"]["commit"]
    inputs = ("crates", "assets", ".cargo", "Cargo.toml", "Cargo.lock", "scripts/verify-physics-2d-joints.py")
    if subprocess.run(["git", "diff", "--quiet", revision, "--", *inputs], cwd=ROOT).returncode:
        parser.error("tracked build or fixture inputs differ from the candidate")
    if subprocess.check_output(["git", "ls-files", "--others", "--exclude-standard", "--", *inputs], cwd=ROOT):
        parser.error("untracked build or fixture inputs present")
    fingerprint_initial = fingerprint(candidate_path)
    run_dir = base / f"run-{uuid4().hex[:8]}"
    run_dir.mkdir(parents=True, exist_ok=False)

    jobs = {}
    run("player-polygon-entry", [binaries["player"], "--nographics",
        "--verify-polygon-collider-2d", run_dir / "player-polygon"], run_dir, jobs)
    editor = editor_replay(binaries["editor"], run_dir, jobs)
    saved_project = run_dir / "main/project"
    restored = saved_project / "assets/restore.mscene.ron"
    saved_case = editor["main"]["cases"].get("PC-07") == "passed"
    restore_smoke = saved_case and player_capture(
        binaries["player"], run_dir, jobs, "player-restore-f0", saved_project, restored.relative_to(saved_project),
    )
    legacy_project = run_dir / "legacy-project"
    legacy_assets = legacy_project / "assets"
    legacy_assets.mkdir(parents=True)
    fixtures = {path.relative_to(ROOT).as_posix(): fingerprint(path) for path in sorted(LEGACY.glob("polygon-collider-*.mscene.*"))}
    seam_samples = player_seam(binaries["player"], run_dir, jobs)
    legacy_smoke = {}
    for kind in ("ron", "bin"):
        source = LEGACY / f"polygon-collider-pc08-v33.mscene.{kind}"
        scene = legacy_assets / source.name
        shutil.copyfile(source, scene)
        if fingerprint(scene) != fixtures[source.relative_to(ROOT).as_posix()]:
            raise ValueError(f"Legacy fixture copy changed bytes: {scene}")
        legacy_smoke[kind] = player_capture(binaries["player"], run_dir, jobs,
            f"player-legacy-{kind}-f0", legacy_project, scene.relative_to(legacy_project))
    regression_result = regression(binaries["editor"], binaries["player"], run_dir, jobs)
    cases = {}
    for number in range(1, 9):
        case_id = f"PC-{number:02}"
        required = EDITOR_CASES.get(case_id, [])
        editor_result = {
            label: {
                key: report["cases"].get(key, "not_run") for key in required
            } for label, report in editor.items()
        } if required else {}
        editor_errors = {label: report["error"] for label, report in editor.items() if "error" in report}
        complete_editor = required and not editor_errors and all(
            states == dict.fromkeys(required, "passed") for states in editor_result.values()
        )
        shared_tag = f"::polygon_pc{number:02}_" if number != 8 else "::polygon_collider_legacy_"
        shared_tests = [test for test in regression_result["polygon_tests_passed"] if shared_tag in test]
        gaps = {
            1: "Native hosts lack polygon F0/F1 ray, point and mass telemetry.",
            2: "Native hosts lack the mirror/winding and offset telemetry.",
            3: "The Player has no invalid-shape diagnostic and repair/query replay.",
            4: "Native hosts lack the 210-step seam, contact normal and event telemetry.",
            5: "Native hosts lack per-step trigger, filtering and disable-event telemetry.",
            7: "The Player F0 capture does not report the restored polygon ray TOI.",
            8: "The native hosts do not report legacy fields, F0 ray TOI or the migrated round trip.",
        }
        gap = gaps.get(number)
        cases[case_id] = {
            "status": "passed" if complete_editor and not gap else "failed",
            "editor": editor_result, "editor_errors": editor_errors if required else {},
            "shared_tests_passed": shared_tests, "missing_native_gate": gap,
        }
    cases["PC-04"]["player_position_samples"] = seam_samples
    cases["PC-07"]["player_f0_load"] = bool(restore_smoke)
    cases["PC-08"]["player_legacy_f0_load"] = legacy_smoke
    verified_after = hashes == {name: fingerprint(path) for name, path in binaries.items()}
    verified_after = verified_after and fingerprint_initial == fingerprint(candidate_path)
    report = {
        "frozen_identity_verified_after_run": verified_after,
        "status": "passed" if all(item["status"] == "passed" for item in cases.values())
        and regression_result["status"] == "passed" and verified_after else "failed",
        "build_configuration": candidate["configuration"], "build_argv": candidate["build_argv"],
        "candidate": str(candidate_path), "candidate_sha256": fingerprint(candidate_path),
        "revision": revision, "cwd": str(ROOT), "binaries": hashes, "fixtures": fixtures,
        "cases": cases, "editor_capture": editor, "regression": regression_result, "jobs": jobs,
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
