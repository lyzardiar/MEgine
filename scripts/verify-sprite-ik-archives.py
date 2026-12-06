"""Run read-only Sprite IK archive inspection and independent Player rendering."""

import argparse
import hashlib
import json
from pathlib import Path
import re
import shutil
import subprocess


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def write_json(path, value):
    path.write_text(json.dumps(value, indent=2, ensure_ascii=False), encoding="utf-8")


def run(command, log, timeout=120):
    process = subprocess.run([str(arg) for arg in command], capture_output=True, timeout=timeout)
    log.write_bytes(process.stdout + process.stderr)
    return process.returncode


def scene_path(project, scene):
    return scene.relative_to(project) if scene.is_relative_to(project) else scene


def inspect_project(options, project, samples, out, allow_resource_failures=False):
    out.mkdir(exist_ok=True)
    manifest = out / "manifest.json"
    write_json(manifest, [str(scene_path(project, scene)) for _, scene in samples])
    load_report = out / "editor-load.json"
    editor_exit = None
    editor_ok = True
    if options.phase != "player":
        command = [options.editor, "--nographics", "--verify-sprite-ik-archives", load_report, project, manifest]
        load_report.unlink(missing_ok=True)
        editor_exit = run(command, out / "editor-load.log", timeout=300)
        report = json.loads(load_report.read_text(encoding="utf-8")) if load_report.is_file() else {}
        observed = len(report.get("samples", []))
        editor_ok = editor_exit == 0 and observed == len(samples) and report.get("failed") == 0
        print(f"{out.name}: Editor={editor_exit}, {observed}/{len(samples)} samples, accepted={editor_ok}", flush=True)
    if options.phase == "editor":
        return not editor_ok
    results = []
    for source, scene in samples:
        name = scene.name.split(".", 1)[0]
        png = out / f"{name}.png"
        log = out / f"{name}.log"
        before = digest(scene)
        command = [options.player, "--project", project, "--scene", scene_path(project, scene),
                   "--width", "320", "--height", "180", "--frames", "0", "--headless-capture", png]
        png.unlink(missing_ok=True)
        code = run(command, log)
        message = log.read_text(encoding="utf-8", errors="replace")
        failure = message.split("me-player:", 1)[-1].strip() if code else ""
        resource_failure = re.search(r"CaptureFailed:|Tilemap preflight failed|ModelMissing:", failure)
        missing = resource_failure and re.search(r"missing|not found|cannot find|os error (2|3)\b", failure, re.I)
        if code == 0 and png.exists():
            status = "rendered"
        elif code != 0 and missing:
            status = "missing_resources"
        elif code != 0 and resource_failure and "path must be relative to the project assets directory" in failure:
            status = "invalid_resource_reference"
        else:
            status = "render_failed"
        results.append({"source": str(source), "scene": str(scene), "exit": code, "status": status,
                        "command": [str(arg) for arg in command], "log": log.name, "log_sha256": digest(log),
                        "error": failure,
                        "frame": png.name if png.exists() else None, "frame_sha256": digest(png) if png.exists() else None,
                        "scene_sha256_before_render": before, "scene_sha256_after_render": digest(scene)})
    write_json(out / "player-render.json", results)
    acceptable = ("rendered", "missing_resources", "invalid_resource_reference") if allow_resource_failures else ("rendered",)
    unexpected = sum(row["status"] not in acceptable or row["scene_sha256_before_render"] != row["scene_sha256_after_render"] for row in results)
    counts = {status: sum(row["status"] == status for row in results) for status in (*acceptable, "render_failed")}
    print(f"{out.name}: {len(results)} Player samples, {counts}", flush=True)
    return not editor_ok or bool(unexpected)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("editor", "player", "binary-sources", "out"):
        parser.add_argument(f"--{name}", required=name in ("binary-sources", "out"), type=lambda path: Path(path).resolve())
    parser.add_argument("--phase", choices=("both", "editor", "player"), default="both")
    parser.add_argument("--encoding", choices=("both", "ron", "bin"), default="both")
    options = parser.parse_args()
    if (options.phase != "player" and not options.editor) or (options.phase != "editor" and not options.player):
        parser.error("provide --editor and/or --player for the selected phase")
    root = Path(__file__).resolve().parent.parent
    options.out.mkdir(parents=True, exist_ok=True)

    ron_project = options.out / "ron-project"
    fixture = Path("assets/sprite-ik-2d")
    shutil.copytree(root / fixture, ron_project / fixture, dirs_exist_ok=True)
    relative = fixture / "scenes/K5_TargetLifecycle.mscene.ron"
    source = root / relative
    original = source.read_bytes().decode("utf-8")
    old, removed = re.subn(r"^[ \t]*sprite_ik_2d: Some\(\(.*?\]\)\),\r?\n", "", original, flags=re.M | re.S)
    if removed != 1 or "sprite_ik_2d:" in old:
        raise ValueError("the RON fixture must contain exactly one IK component")
    ron_samples = []
    for version in range(2, 63):
        scene = (ron_project / relative).with_name(f"v{version}.mscene.ron")
        text, changed = re.subn(r"schema_version: \d+", f"schema_version: {version}", old, count=1)
        if changed != 1:
            raise ValueError("the RON fixture has no schema version")
        scene.write_bytes(text.encode("utf-8"))
        ron_samples.append((relative, scene))
    bend = Path("assets/sprite-skinning-2d/scenes/Bend.mscene.ron")
    if (root / bend).is_file():
        shutil.copytree(root / bend.parent.parent, ron_project / bend.parent.parent, dirs_exist_ok=True)
        ron_samples.append((bend, ron_project / bend))

    bin_project = options.out / "bin-project"
    bin_project.mkdir(exist_ok=True)
    bin_samples = []
    versions = set()
    # Accept the QA archive report or a list of {version, source, scene_sha256?} records.
    for row in json.loads(options.binary_sources.read_text(encoding="utf-8-sig")):
        source = root / row["source"]
        version = int(row["version"])
        scene = bin_project / f"v{version}.mscene.bin"
        if version in versions:
            raise ValueError(f"duplicate archive version: {scene.name}")
        versions.add(version)
        shutil.copyfile(source, scene)
        if row.get("scene_sha256") and digest(scene) != row["scene_sha256"]:
            raise ValueError(f"archive fingerprint changed: {source}")
        bin_samples.append((row["source"], scene))
    bad_ron = options.encoding != "bin" and inspect_project(options, ron_project, ron_samples, options.out / "ron")
    bad_bin = options.encoding != "ron" and inspect_project(options, root, bin_samples, options.out / "bin", allow_resource_failures=True)
    return int(bad_ron or bad_bin)


if __name__ == "__main__":
    raise SystemExit(main())
