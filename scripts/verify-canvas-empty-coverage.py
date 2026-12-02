#!/usr/bin/env python3
"""Attribute EmptyCoverage observations to the isolated fixture subjects."""
import argparse
import hashlib
import json
import re
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PACK = Path("assets/canvas-graphic-effects")
SCENE = PACK / "scenes/EmptyCoverage.mscene.ron"
SIZES = ("320x180", "1280x720")
SUBJECTS = {
    "zero_fill": ("ZeroFill", "zero_fill_layers", 0),
    "empty_text": ("EmptyText", "empty_text_layers", 0),
    "zero_group": ("ZeroGroupImage", "alpha_zero_layers", 0),
    "zero_parameters": ("ZeroParameters", None, 1),
}


def require(condition, detail):
    if not condition:
        raise ValueError(detail)


def read(path):
    return json.loads(path.read_bytes())


def write(path, data):
    path.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


def fingerprint(path):
    with path.open("rb") as stream:
        return {"path": str(path), "sha256": hashlib.file_digest(stream, "sha256").hexdigest()}


def git(*args):
    return subprocess.check_output(["git", *args], cwd=ROOT, text=True, encoding="utf-8")


def isolated_scene(source, subject):
    owner = None
    result = []
    for line in source.splitlines():
        if entity := re.search(r'stable_id: \d+, name: "([^"]+)"', line):
            owner = entity[1]
        if owner != subject and line.lstrip().startswith(("ui_shadow:", "ui_outline:")):
            continue
        result.append(line)
    return "\n".join(result) + "\n"


def verify_producer(candidate, producer, captures):
    sha = candidate["candidate"]
    require(candidate["status"] == [] and candidate["build_exit"] == 0, "candidate did not build from a clean source tree")
    require(git("rev-parse", f"{sha}^{{tree}}").strip() == candidate["tree"], "candidate source tree mismatch")
    require(candidate["profile"] == "release" and candidate["target"] == "x86_64-pc-windows-msvc", "expected Windows x64 Release")
    require(candidate["rustc"] and candidate["cargo"] and candidate["manifests"] and "locked" in candidate["flags"], "missing toolchain/configuration")
    require(producer["exit_code"] == 0 and producer["frozen_candidate"] == captures["candidate"] == sha, "capture candidate mismatch")
    for host, binary in (("editor_game", "me-editor"), ("player", "me-player")):
        artifact = candidate["artifacts"][binary]
        current = fingerprint(Path(artifact["path"]))
        require(current["sha256"] == artifact["sha256"] == captures["hosts"][host]["sha256"], f"{binary} digest mismatch")
    editor = candidate["artifacts"]["me-editor"]
    require(producer["editor_sha256"] == editor["sha256"], "producer Editor digest mismatch")
    command = producer["argv"]
    require(len(command) == 4 and Path(command[0]) == Path(editor["path"]) and command[1:3] == ["--nographics", "--capture-canvas-graphic-effects"],
            "unexpected producer command")
    directory = Path(command[3])
    report_file = directory / "editor-captures.json"
    report = read(report_file)
    require(report["profile"] == "release" and all(report[key] == captures["hosts"]["editor_game"][key] for key in ("adapter", "backend")),
            "producer host configuration mismatch")
    source = git("show", f"{sha}:{SCENE.as_posix()}")
    require((ROOT / SCENE).read_text(encoding="utf-8") == source, "checkout EmptyCoverage fixture differs from frozen source")
    project = directory / "project"
    texture = PACK / "textures/Coverage.png"
    frozen_texture = subprocess.check_output(["git", "show", f"{sha}:{texture.as_posix()}"], cwd=ROOT)
    require((project / texture).read_bytes() == frozen_texture, "captured source texture differs from frozen source")
    sidecar = texture.with_suffix(".png.meta")
    require((project / sidecar).read_text(encoding="utf-8") == git("show", f"{sha}:{sidecar.as_posix()}"),
            "captured source texture import settings differ")
    require((project / SCENE).read_text(encoding="utf-8") == source, "captured EmptyCoverage baseline differs")
    subject_rows, corrected = {}, {}
    for job, (subject, counter, expected) in SUBJECTS.items():
        scene_name = f"scenes/EmptyCoverage-{job}.mscene.ron"
        scene = project / PACK / scene_name
        require(scene.read_text(encoding="utf-8") == isolated_scene(source, subject), f"{subject}: isolation changed authored inputs")
        rows = {}
        for size in SIZES:
            key = f"{job}/{size}"
            raw = report["frames"][key]
            stats = raw["stats"]
            require(raw["scene"] == scene_name and raw["project"] == "project" and raw["frame"] == 0, f"{key}: unexpected scene or frame")
            require(stats["effect_layers"] == expected and stats["bypassed_hosts"] == 0, f"{key}: unexpected effect stats: {stats}")
            require(all(stats[k] == v for k, v in producer["frames"][key].items()), f"{key}: producer summary differs from raw capture")
            rows[size] = {"stats": stats, "image": fingerprint(directory / raw["editor_game"])}
        subject_rows[subject] = {"scene": fingerprint(scene), "frames": rows}
        if counter is not None:
            corrected[counter] = sum(row["stats"]["effect_layers"] for row in rows.values())
    for size in SIZES:
        key = f"empty_coverage/{size}"
        raw = report["frames"][key]
        require(raw["scene"] == "scenes/EmptyCoverage.mscene.ron" and raw["project"] == "project" and raw["frame"] == 0,
                f"{key}: unexpected baseline scene or frame")
        require(raw["stats"]["effect_layers"] == sum(rows["frames"][size]["stats"]["effect_layers"] for rows in subject_rows.values()),
                f"{key}: isolated layer sum differs from the mixed frame")
        require(all(raw["stats"][k] == v for k, v in producer["frames"][key].items()), f"{key}: mixed producer stats differ")
    return subject_rows, corrected, fingerprint(report_file)


def copy_captures(captures, source, output):
    roles = ("editor_game", "player", "editor_scene", "selected", "gizmos_off")
    for row in captures["frames"].values():
        for role in roles:
            if role not in row:
                continue
            path = (source / row[role]).resolve()
            require(path.is_relative_to(source), f"capture escapes input directory: {path}")
            dest = output / path.relative_to(source)
            dest.parent.mkdir(parents=True, exist_ok=True)
            if not dest.exists():
                shutil.copyfile(path, dest)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("candidate", "producer", "captures", "previous-compare", "out"):
        parser.add_argument(f"--{name}", type=Path, required=True)
    args = parser.parse_args()
    comparator = ROOT / "scripts/verify-canvas-graphic-effects.py"
    require(comparator.read_text(encoding="utf-8") == git("show", "42cfd2c:scripts/verify-canvas-graphic-effects.py"),
            "original comparator was changed")
    candidate, producer, captures, old = map(read, (args.candidate, args.producer, args.captures, args.previous_compare))
    require(old["status"] == "failed" and old["candidate"] == candidate["candidate"] and
            old["cases"]["CGE-UE-06"] == {"status":"failed", "detail":"zero_fill_layers: expected 0, got 2"}, "unexpected prior compare result")
    subjects, corrected, raw_producer = verify_producer(candidate, producer, captures)
    effects = captures["observations"]["effects"]
    before = {key: effects[key] for key in corrected}
    require(all(value == 2 for value in before.values()), f"unexpected original aggregate counts: {before}")
    effects.update(corrected)

    output = args.out.resolve()
    output.mkdir(parents=True, exist_ok=False)
    copy_captures(captures, args.captures.resolve().parent, output)
    capture_index = output / "captures.json"
    write(capture_index, captures)
    compare_out = output / "original-compare"
    command = [sys.executable, "-B", str(comparator), "--compare", str(capture_index),
               "--candidate", candidate["candidate"], "--out", str(compare_out)]
    compare_log = output / "compare.log"
    with compare_log.open("wb") as log:
        result = subprocess.run(command, cwd=ROOT, stdout=log, stderr=subprocess.STDOUT)
    report_file = compare_out / "receipt.json"
    cases = read(report_file)["cases"]
    passed = cases.get("CGE-UE-06", {}).get("status") == "passed"
    write(output / "receipt.json", {
        "status": "passed" if passed else "failed", "candidate": fingerprint(args.candidate.resolve()),
        "producer": fingerprint(args.producer.resolve()), "producer_capture": raw_producer, "producer_command": producer["argv"],
        "previous_compare": {"receipt": fingerprint(args.previous_compare.resolve()), "exit_code": 1, "CGE-UE-06": old["cases"]["CGE-UE-06"]},
        "subjects": subjects, "changed_counts": {"before": before, "after": corrected},
        "original_compare": {"argv": command, "exit_code": result.returncode, "cases": cases,
                             "log": fingerprint(compare_log), "receipt": fingerprint(report_file), "index": fingerprint(capture_index)},
    })
    print(f"CGE-UE-06: {cases['CGE-UE-06']['status']}; original compare exit {result.returncode}")
    return 0 if passed else 1


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (ValueError, OSError, KeyError, subprocess.CalledProcessError) as error:
        sys.exit(str(error))
