#!/usr/bin/env python3
"""Reproduce and verify Sprite Mask SM-07 Mixed Editor / Player input offscreen."""

import argparse
import hashlib
import json
import re
import shutil
import subprocess
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
FIXTURE = ROOT / "assets/sprite-mask-2d"
ARTIFACTS = ROOT / "tmp/docs-artifacts"
TARGET = "CanvasMaskEffects"
MISSING = "assets/Textures/SM07-intentionally-missing.png"
EXPECTED_STENCIL = [
    ("canvas_mask_push", 0, 255), ("canvas_mask_push", 1, 255),
    ("canvas_masked_draw", 2, 0), ("canvas_masked_draw", 2, 0),
    ("canvas_mask_pop", 2, 255), ("canvas_mask_pop", 1, 255),
]


def require(condition, message):
    if not condition:
        raise ValueError(message)


def sha(path):
    with Path(path).open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def edit_image(scene, entity, change):
    pattern = rf'(?sm)(name: "{entity}"(?:(?!stable_id: ).)*?)(ui_image: Some\(\()([^\r\n]*)(\)\),)(?=\r?$)'
    result, count = re.subn(pattern, change, scene)
    require(count == 1, f"expected one editable image on {entity}")
    return result


def prepare(out, source):
    project = out / "project"
    original = source["rows"]["mixed-editor-320"]["argv"] if source else None
    shutil.copytree(Path(original[3]) if original else FIXTURE, project, ignore=shutil.ignore_patterns("Library"))
    scenes = project / "assets/scenes"
    if original:
        scene = (project / original[4]).read_bytes().decode("utf-8")
    else:
        scene = edit_image((scenes / "Mixed.mscene.ron").read_text(encoding="utf-8"), TARGET,
                           lambda m: m[1] + "ui_button: Some(()), " + m[2] + m[3] + m[4])
    missing = edit_image(scene, "CanvasMaskInner", lambda m: m[1] + m[2] + f'sprite_path: "{MISSING}", sprite_slice_id: 2' + m[4])
    no_effects = re.sub(r'^ *ui_(?:shadow|outline): Some.*\n', '', scene, flags=re.M)
    require(not (project / MISSING).exists() and no_effects != scene, "Mixed controls could not be prepared")
    for name, content in (("mixed", scene), ("missing", missing), ("effects-off", no_effects)):
        (scenes / f"{name}.mscene.ron").write_text(content, encoding="utf-8", newline="\n")
    return project


def observe(argv, destination, cwd, scene, script):
    log = destination.with_suffix(".log")
    destination.mkdir()
    with log.open("wb") as stream:
        run = subprocess.run(argv, cwd=cwd, stdout=stream, stderr=subprocess.STDOUT, timeout=90,
                             creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
    snapshots = [json.loads(line.removeprefix("Canvas stack: ")) for line in log.read_text(encoding="utf-8", errors="replace").splitlines()
                 if line.startswith("Canvas stack: ")]
    clicks = [row["clicks"] for frame in snapshots for row in frame["controls"] if row["name"] == TARGET]
    missing = [sum(issue["reason"] == "MissingMaskSprite" for issue in frame["issues"]) for frame in snapshots]
    report = destination / "report.ron"
    row = {"argv": argv, "cwd": str(cwd), "exit_code": run.returncode, "clicks": clicks, "missing_mask_sprite": missing,
           "scene_sha256": sha(scene), "script_sha256": sha(script), "log_sha256": sha(log)}
    if report.exists():
        text = report.read_text(encoding="utf-8")
        row.update(report_sha256=sha(report), world_mask='stage_tag: "world_sprite_mask_establish"' in text, stencil=stencil_rows(text))
    mixed = destination / "mixed-mask.json"
    if mixed.exists():
        row.update(mixed_evidence=json.loads(mixed.read_text(encoding="utf-8")), mixed_evidence_sha256=sha(mixed))
    print(f"{destination.name} exit={run.returncode} clicks={clicks} MissingMaskSprite={missing}", flush=True)
    return row


def stencil_rows(report):
    rows = []
    for event in re.split(r'(?=event_id: \d+)', report):
        stage = re.search(r'stage_tag: "(canvas_mask[^"]*)"', event)
        if stage:
            reference = re.search(r'stencil_reference: Some\((\d+)\)', event)
            write = re.search(r'stencil_write_mask: Some\((\d+)\)', event)
            topology = re.search(r'topology: Some\("([^"]+)"\)', event)
            rows.append((stage[1], int(reference[1]), int(write[1]), topology[1]))
    return rows


def baseline(source, width, out):
    name = f"mixed-editor-{width}"
    original = source["rows"][name]
    argv = original["argv"].copy()
    project, relative, script = Path(argv[3]), argv[4], Path(argv[7])
    require(sha(project / relative) == original["scene_sha256"] and sha(script) == original["script_sha256"], f"baseline inputs drifted for {name}")
    destination = out / f"baseline-{name}"
    argv[8] = str(destination)
    return observe(argv, destination, Path(original["cwd"]), project / relative, script)


def replay(role, exe, size, variant, project, out):
    width, height = size
    name = f"{variant}-{role}-{width}"
    script = out / f"{name}.ron"
    points = [(236, 40), (244, 50)] if width == 320 else [(473, 81), (489, 101)]
    inputs = ["[]", *(f"[Press({x}.0,{y}.0),Release({x}.0,{y}.0)]" for x, y in points)]
    frames = ",".join(f"(input:{json.dumps(actions)})" for actions in inputs)
    script.write_text(("CameraStackProbe" if role == "player" else "") + f"(frames:[{frames}])", encoding="utf-8")
    scene = f"assets/scenes/{variant}.mscene.ron"
    destination = out / name
    if role == "editor":
        args = [exe, "--nographics", "--canvas-stack-probe", project, scene, width, height, script, destination, "--frame-debug-capture"]
        if variant == "mixed":
            args.append("--verify-mixed-canvas-mask")
    else:
        args = [exe, "--project", project, "--scene", scene, "--width", width, "--height", height, "--canvas-event-script", script,
                "--headless-capture", destination / "game.png", "--frame-debug-capture", destination]
    return observe([*map(str, args), "--no-gpu-timestamps"], destination, out, project / scene, script)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--editor", type=Path, required=True)
    parser.add_argument("--player", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--baseline-receipt", type=Path, help="Optional task_301fc746 canvas-mixed/receipt.json to re-run")
    args = parser.parse_args()
    out = args.out.resolve()
    require(out.is_relative_to(ARTIFACTS), f"output must be under {ARTIFACTS}")
    binaries = {role: getattr(args, role).resolve(strict=True) for role in ("editor", "player")}
    out.mkdir(parents=True)
    source = json.loads(args.baseline_receipt.read_text(encoding="utf-8")) if args.baseline_receipt else None
    project = prepare(out, source)
    rows = {}
    failures = []
    if source:
        for width in (320, 640):
            key = f"baseline-mixed-editor-{width}"
            row = rows[key] = baseline(source, width, out)
            if not (row["exit_code"] == 0 and row["clicks"] == [0, 0, 0] and row["missing_mask_sprite"] == [1, 1, 1]
                    and [step[:3] for step in row.get("stencil", [])] == EXPECTED_STENCIL and row.get("world_mask")):
                failures.append(f"{key}: frozen Editor did not reproduce the input/compose discrepancy")

    for size in ((320, 180), (640, 360)):
        for role, exe in binaries.items():
            for variant in ("mixed", "missing", "effects-off") if role == "player" else ("mixed", "missing"):
                key = f"{variant}-{role}-{size[0]}"
                row = rows[key] = replay(role, exe, size, variant, project, out)
                missing = variant == "missing"
                if row["exit_code"] or not row.get("world_mask") or row["clicks"] != ([0, 0, 0] if missing else [0, 1, 1]) or row["missing_mask_sprite"] != ([1, 1, 1] if missing else [0, 0, 0]):
                    failures.append(f"{key}: unexpected exit, click history, mask diagnostic or absent world pass")
                if missing and [step[:3] for step in row.get("stencil", [])] != [("canvas_mask_push", 0, 255), ("canvas_mask_pop", 1, 255)]:
                    failures.append(f"{key}: missing inner mask did not leave only the outer Push/Pop")
                if variant == "mixed":
                    if source:
                        frozen = source["rows"][key]
                        if any(row[field] != frozen[field] for field in ("scene_sha256", "script_sha256")):
                            failures.append(f"{key}: scene or input script differs from the frozen receipt")
                    if [step[:3] for step in row.get("stencil", [])] != EXPECTED_STENCIL:
                        failures.append(f"{key}: unexpected Canvas stencil events")
                    if role == "editor" and "mixed_evidence" not in row:
                        failures.append(f"{key}: missing IM-06/IM-12 readback and effects-off evidence")
        mixed = rows[f"mixed-player-{size[0]}"].get("stencil", [])
        off = rows[f"effects-off-player-{size[0]}"].get("stencil", [])
        if len(mixed) != 6 or mixed[2] != ("canvas_masked_draw", 2, 0, "TriangleList") or off != mixed[:2] + mixed[3:]:
            failures.append(f"player-{size[0]}: effects-off did not isolate the zero-write effects draw")

    receipt = out / "receipt.json"
    data = {"binaries": {role: {"path": str(path), "sha256": sha(path)} for role, path in binaries.items()}, "rows": rows, "failures": failures}
    if args.baseline_receipt:
        data["baseline_receipt_sha256"] = sha(args.baseline_receipt)
    receipt.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
    for failure in failures:
        print(failure)
    print(f"{len(rows)} headless runs, {len(failures)} failures, receipt sha256={sha(receipt)}")
    return int(bool(failures))


if __name__ == "__main__":
    raise SystemExit(main())
