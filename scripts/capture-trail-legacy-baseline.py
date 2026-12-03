#!/usr/bin/env python3
"""Capture TR-08 with the frozen pre-trail Editor and Player, from the repository root."""

import argparse
import hashlib
import json
from pathlib import Path
import subprocess


SOURCE = "2b666cd50edcb3415fdb61a2ae74531ac65c7ecf"
FIRST_TRAIL = "f22027f"
SCENES = {
    "legacy_ron": ("assets/sprite-mask-2d", "assets/scenes/Legacy.mscene.ron"),
    "legacy_binary": ("assets/canvas-aspect-ratio-fitter-history", "scenes/Legacy40.mscene.bin"),
}


def sha256(path):
    with path.open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


def git(*args):
    return subprocess.check_output(["git", *args])


def capture(candidate, output):
    manifest = json.loads((candidate / "candidate.json").read_text(encoding="utf-8-sig"))
    source = manifest["source"]
    if source["commit"] != SOURCE or source["tree"] != git("rev-parse", f"{SOURCE}^{{tree}}").decode().strip():
        raise ValueError("frozen candidate does not identify the expected pre-trail source tree")
    git("merge-base", "--is-ancestor", SOURCE, f"{FIRST_TRAIL}^")
    git("merge-base", "--is-ancestor", SOURCE, "HEAD")
    if hashlib.sha256(git("show", f"{SOURCE}:Cargo.lock")).hexdigest() != source["lock_sha256"] or manifest["build"]["exit_code"] != 0:
        raise ValueError("frozen Cargo.lock fingerprint or build status differs")
    output.mkdir(parents=True, exist_ok=True)
    no_input = output / "no-input.ron"
    no_input.write_text("(frames:[])\n", encoding="ascii")
    failed = False
    for host in ("editor", "player"):
        exe = candidate / f"me-{host}.exe"
        executable_hash = sha256(exe)
        if executable_hash != manifest["artifacts"][f"me-{host}"]["sha256"]:
            raise ValueError(f"{exe}: frozen executable fingerprint differs")
        for name, (project, relative_scene) in SCENES.items():
            scene = f"{project}/{relative_scene}"
            frozen_blob = git("rev-parse", f"{SOURCE}:{scene}").decode().strip()
            if any(git(*args).decode().strip() != frozen_blob for args in
                   (("rev-parse", f"HEAD:{scene}"), ("hash-object", "--no-filters", scene))):
                raise ValueError(f"{scene}: HEAD or working copy differs from the frozen archive blob")
            scene_hash = sha256(Path(scene))
            dest = output / host / name
            dest.mkdir(parents=True, exist_ok=True)
            png = dest / "game.png"
            report = dest / "report.ron"
            for artifact in (png, report, dest / "preview.png", dest / "command.json"):
                artifact.unlink(missing_ok=True)
            if host == "editor":
                args = ["--nographics", "--canvas-stack-probe", project, relative_scene, "128", "96",
                        str(no_input), str(dest), "--frame-debug-capture", "--no-gpu-timestamps"]
            else:
                args = ["--project", project, "--scene", relative_scene, "--width", "128", "--height", "96",
                        "--frames", "0", "--headless-capture", str(png), "--frame-debug-capture", str(dest),
                        "--no-gpu-timestamps"]
            command = [str(exe), *args]
            with (dest / "capture.log").open("wb") as log:
                result = subprocess.run(command, stdout=log, stderr=subprocess.STDOUT)
            ok = result.returncode == 0 and report.is_file() and png.is_file() and sha256(Path(scene)) == scene_hash
            receipt = dict(source_commit=SOURCE, source_tree=source["tree"], scene=scene, scene_blob=frozen_blob,
                           scene_sha256=scene_hash, executable_sha256=executable_hash, command=command,
                           exit_code=result.returncode, report_sha256=sha256(report) if ok else None,
                           png_sha256=sha256(png) if ok else None)
            (dest / "command.json").write_text(json.dumps(receipt, indent=2) + "\n", encoding="utf-8")
            print(f"{host}/{name}: exit={result.returncode}, evidence={ok} -> {dest}")
            failed |= not ok
    return int(failed)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("candidate", type=Path, help="directory with candidate.json and both frozen EXEs")
    parser.add_argument("output", type=Path, help="temporary capture directory under tmp/docs-artifacts")
    args = parser.parse_args()
    try:
        return capture(args.candidate.resolve(), args.output.resolve())
    except (OSError, ValueError, KeyError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    raise SystemExit(main())
