#!/usr/bin/env python3
"""Run the background 2D joint checks and compare same-resolution, decoded RGBA frames."""

import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import subprocess
import sys
from uuid import uuid4

from PIL import Image, ImageChops


ROOT = Path(__file__).resolve().parents[1]
ARTIFACTS = ROOT / "tmp/docs-artifacts/testing-batches/physics-2d-joints"
PACK = "assets/physics-2d-joints/scenes"
CASES = [
    ("main-f0-720p", "Main", 0, 1280, 720),
    ("main-f90-720p", "Main", 90, 1280, 720),
    ("main-f90-768p", "Main", 90, 1024, 768),
    ("broken-f60-720p", "BrokenRef", 60, 1280, 720),
]
POSITION_TOLERANCE = 1e-5


def require(condition, message):
    if not condition:
        raise ValueError(message)


def read_json(path):
    return json.loads(path.read_text(encoding="utf-8"))


def write_json(path, value):
    path.write_text(json.dumps(value, indent=2, allow_nan=False) + "\n", encoding="utf-8")


def run(command, log):
    env = dict(os.environ, RUST_LOG="info", NO_COLOR="1")
    with log.open("w", encoding="utf-8") as output:
        try:
            return subprocess.run(command, cwd=ROOT, env=env, stdout=output, stderr=subprocess.STDOUT, timeout=180).returncode
        except (OSError, subprocess.TimeoutExpired) as error:
            output.write(f"\n{error}\n")
            return 1


def binary_hash(path):
    with path.open("rb") as binary:
        return hashlib.file_digest(binary, "sha256").hexdigest()


def compare_state(editor, player, scene, frames, size):
    ids = {"10", "11", "20", "21", "30", "31", "40", "41"}
    if scene == "BrokenRef":
        ids.remove("40")
    for domain, state in [("Editor", editor), ("Player", player)]:
        require(state["dimensions"] == list(size), f"{domain}: wrong capture size")
        require(state["fixed_steps"] == frames, f"{domain}: wrong fixed-step count")
        require(math.isclose(state["fixed_dt"], 1 / 60, abs_tol=1e-8), f"{domain}: wrong fixed timestep")
        require(state["joint_count"] == (4 if scene == "Main" else 2), f"{domain}: wrong joint count")
        require(state["bodies"].keys() == ids, f"{domain}: unexpected stable body IDs {set(state['bodies'])}")
        for stable_id, body in state["bodies"].items():
            require(len(body["position"]) == 3 and all(map(math.isfinite, body["position"])), f"{domain}: invalid {stable_id} position")
            require(math.isfinite(body["angle_deg"]), f"{domain}: invalid {stable_id} yaw")
            hinge_active = stable_id == "21" or (stable_id == "41" and scene == "Main")
            if hinge_active:
                require(math.isfinite(body["hinge_deg"]), f"{domain}: hinge {stable_id} lacks a finite angle")
            else:
                require(body["hinge_deg"] is None, f"{domain}: unexpected hinge on {stable_id}")
    max_position = max(math.dist(editor["bodies"][i]["position"], player["bodies"][i]["position"]) for i in ids)
    max_angle = max(abs(editor["bodies"][i]["angle_deg"] - player["bodies"][i]["angle_deg"]) for i in ids)
    max_hinge = max(abs(editor["bodies"][i]["hinge_deg"] - player["bodies"][i]["hinge_deg"])
                    for i in ids if editor["bodies"][i]["hinge_deg"] is not None)
    return {"max_world_position_delta": max_position, "max_body_yaw_delta_deg": max_angle, "max_hinge_delta_deg": max_hinge,
            "editor_bodies": editor["bodies"], "player_bodies": player["bodies"], "active_joints": editor["joint_count"]}


def compare_pixels(editor_png, player_png, size):
    with Image.open(editor_png) as a, Image.open(player_png) as b:
        require(a.size == b.size == size, f"PNG dimensions differ: {a.size}, {b.size}, expected {size}")
        a, b = a.convert("RGBA"), b.convert("RGBA")
        require(a.getpixel((0, 0)) == b.getpixel((0, 0)) == (16, 20, 28, 255), "fixture clear color differs")
        require(any(lo != hi for lo, hi in a.getextrema()) and any(lo != hi for lo, hi in b.getextrema()), "uniform capture")
        diff = ImageChops.difference(a, b)
        return {"different_rgba_pixels": sum(any(pixel) for pixel in diff.getdata()),
                "max_channel_delta": max(hi for _, hi in diff.getextrema())}


def playback(editor_out, player, proof, case, keep_frames):
    tag, scene, frames, width, height = case
    player_state = proof / f"player-{tag}.json"
    player_png = proof / f"player-{tag}.png"
    log = proof / f"player-{tag}.log"
    editor_png = editor_out / f"{tag}.png"
    evidence = {"tag": tag, "fixed_steps": frames, "dimensions": [width, height]}
    status = run([player, "--project", editor_out / "project", "--scene", f"{PACK}/{scene}.mscene.ron",
                  "--frames", str(frames), "--width", str(width), "--height", str(height),
                  "--headless-capture", player_png, "--physics-2d-joints-state", player_state], log)
    evidence["player_exit"] = status
    try:
        require(status == 0, f"Player exited {status}, see {log.name}")
        if scene == "BrokenRef":
            warnings = log.read_text(encoding="utf-8", errors="replace").count("JointConnectedBodyMissing")
            evidence["missing_binding_diagnostics"] = warnings
            require(warnings == 1, f"expected one Missing binding diagnostic, got {warnings}")
        evidence.update(compare_state(read_json(editor_out / f"{tag}.json"), read_json(player_state), scene, frames, (width, height)))
        evidence.update(compare_pixels(editor_png, player_png, (width, height)))
        limit = 0.0 if frames == 0 else POSITION_TOLERANCE
        require(evidence["max_world_position_delta"] <= limit, "world positions differ")
        require(max(evidence["max_body_yaw_delta_deg"], evidence["max_hinge_delta_deg"]) <= POSITION_TOLERANCE, "rotation differs")
        require(evidence["different_rgba_pixels"] == 0, "PNG pixels differ")
    except (OSError, KeyError, TypeError, ValueError) as error:
        evidence.update(status="fail", error=str(error))
    else:
        evidence["status"] = "pass"
    finally:
        if not keep_frames:
            for path in (editor_png, player_png):
                path.unlink(missing_ok=True)
    return evidence


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--editor", type=Path, required=True)
    parser.add_argument("--player", type=Path, required=True)
    parser.add_argument("--keep-frames", action="store_true", help="retain the four Editor/Player capture pairs")
    args = parser.parse_args()
    editor, player = (path.resolve(strict=True) for path in (args.editor, args.player))
    proof = ARTIFACTS / uuid4().hex
    proof.mkdir(parents=True)
    editor_out = proof / "editor"
    arch_exit = run([sys.executable, ROOT / "scripts/check-arch.py"], proof / "architecture.log")
    editor_exit = run([editor, "--nographics", "--verify-physics-2d-joints", editor_out], proof / "editor.log")
    report = {"hashes_sha256": {"editor": binary_hash(editor), "player": binary_hash(player)},
              "architecture_exit": arch_exit, "editor_exit": editor_exit, "editor": [], "cross_host": []}
    if (editor_out / "editor-ju.json").is_file():
        report["editor"] = read_json(editor_out / "editor-ju.json")
    if (editor_out / "project").is_dir():
        report["cross_host"] = [playback(editor_out, player, proof, case, args.keep_frames) for case in CASES]
    if not args.keep_frames:
        for archive in editor_out.glob("*-round-trip.mscene.bin"):
            archive.unlink()
    editor_log = (proof / "editor.log").read_text(encoding="utf-8", errors="replace")
    _, marker, dynamic = editor_log.partition("JU-09 dynamic begin")
    dynamic, end, _ = dynamic.partition("JU-09 dynamic end")
    missing_warnings = dynamic.count("JointConnectedBodyMissing") if marker and end else None
    report["editor_dynamic_missing_diagnostics"] = missing_warnings
    rows = {row["id"]: row for row in report["editor"]}
    cross_ok = len(report["cross_host"]) == len(CASES) and all(row["status"] == "pass" for row in report["cross_host"])
    report["ju"] = []
    for n in range(1, 13):
        ident = f"JU-{n:02}"
        row = rows.get(ident, {})
        background = row.get("status", "not-run")
        if n == 1 and arch_exit != 0:
            background = "fail"
        if n == 9 and background == "pass" and missing_warnings != 1:
            background = "fail"
            row["error"] = f"expected one Editor dynamic Missing diagnostic, got {missing_warnings}"
        if n == 12 and background == "pass" and not cross_ok:
            background = "fail"
        report["ju"].append({"id": ident, "background": background, "native": "pending" if n in (6, 7) else None,
                             "error": row.get("error")})
        print(f"{ident} {background}" + (" | native pending" if n in (6, 7) else ""))
    for case in report["cross_host"]:
        print(f"{case['tag']} {case['status']} | world_delta={case.get('max_world_position_delta')} | differing_rgba_pixels={case.get('different_rgba_pixels')}")
    write_json(proof / "report.json", report)
    print(f"Evidence: {proof / 'report.json'}")
    return int(arch_exit != 0 or editor_exit != 0 or not cross_ok or any(row["background"] != "pass" for row in report["ju"]))


if __name__ == "__main__":
    raise SystemExit(main())
