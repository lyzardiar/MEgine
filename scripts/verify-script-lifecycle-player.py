#!/usr/bin/env python3
"""Materialize the script lifecycle project or verify it with a built me-player (Pillow required for capture)."""

import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
FIXTURE = Path("assets/script-lifecycle-mvp")
SCRIPT_SCENE = FIXTURE / "scenes/Main.mscene.ron"
ENTRY = FIXTURE / "Scripts/ProjectEntry.js"
MISSING_SLOT = FIXTURE / "Scripts/FaultyThrower.js"
LEGACY_FIXTURE = Path("assets/canvas-2d-mvp")
LEGACY_SCENE = LEGACY_FIXTURE / "scenes/Main.mscene.ron"
COMPONENT_CLICK = "440,650"
LEGACY_CLICK = "840,650"
SIZE = (1280, 720)
STATUS_ROI = (28, 48, 336, 88)
FAULT_ROI = (28, 320, 336, 360)
LEGACY_ROI = (28, 540, 336, 580)
INITIAL_TEXT = ("Edit:Idle", "Fault:Init", "Legacy:0")
ANSI = re.compile(r"\x1b\[[0-9;]*m")


def prepare_project(destination):
    source = ROOT / FIXTURE
    destination.mkdir(parents=True)
    for directory in ("Scripts", "scenes"):
        shutil.copytree(source / directory, destination / FIXTURE / directory)
    shutil.copy2(source / "meproject.ron", destination / "meproject.ron")


def png(path, expected_size=SIZE):
    from PIL import Image

    with Image.open(path) as image:
        if image.size != expected_size:
            raise ValueError(f"{path.name}: expected {expected_size}, got {image.size}")
        return image.convert("RGB")


def changed_pixels(a, b, roi):
    from PIL import ImageChops

    difference = ImageChops.difference(a.crop(roi), b.crop(roi))
    return sum(pixel != (0, 0, 0) for pixel in difference.getdata())


def is_green(pixel):
    r, g, b = pixel
    return r < 60 and g > 180 and 70 < b < 155


def sprite_span(image):
    return [x for x in range(SIZE[0]) if is_green(image.getpixel((x, 360)))]


class PlayerVerifier:
    def __init__(self, player, output):
        self.player = player
        self.output = output
        self.checks = []
        self.runs = []

    def expect(self, name, passed, actual):
        self.checks.append({"name": name, "passed": passed, "actual": actual})

    def capture(self, name, project, frames, *clicks, scene=None, exit_code=0):
        target = self.output / f"{name}.png"
        command = [
            str(self.player), "--project", str(project),
            "--width", str(SIZE[0]), "--height", str(SIZE[1]),
            "--frames", str(frames), "--headless-capture", str(target),
        ]
        if scene is not None:
            command += ["--scene", scene.as_posix()]
        for click in clicks:
            command += ["--simulate-click", click]
        log_path = target.with_suffix(".log")
        env = {**os.environ, "RUST_LOG": "info", "NO_COLOR": "1"}
        with log_path.open("wb") as log:
            result = subprocess.run(command, stdout=log, stderr=subprocess.STDOUT, env=env, timeout=90, check=False)
        self.runs.append({"name": name, "exit_code": result.returncode, "command": command})
        self.expect(f"{name}.exit", result.returncode == exit_code, result.returncode)
        self.expect(f"{name}.capture_file", target.is_file() == (exit_code == 0), target.is_file())
        if result.returncode != exit_code or target.is_file() != (exit_code == 0):
            raise ValueError(f"{name} returned {result.returncode}, expected {exit_code}; see {log_path}")
        log = ANSI.sub("", log_path.read_text(encoding="utf-8", errors="replace"))
        return (png(target) if exit_code == 0 else None), log

    def position(self, name, image, expected):
        span = sprite_span(image)
        center = (span[0] + span[-1] + 1) / 2 if span else None
        self.expect(
            f"{name}.sprite_span",
            85 <= len(span) <= 88 and span == list(range(span[0], span[-1] + 1))
            and abs(center - expected) <= 0.6,
            {"center_x": center, "expected_x": expected, "covered_pixels": len(span)},
        )

    def text_reference(self, name, project, source, expected):
        # The 0-step reference uses the same renderer, layout and fonts with literal HUD strings.
        reference_scene = SCRIPT_SCENE.with_name(f"{name}.mscene.ron")
        for initial, text in zip(INITIAL_TEXT, expected):
            marker = f'text: "{initial}",'
            if source.count(marker) != 1:
                raise ValueError(f"expected one fixture text marker {marker}")
            source = source.replace(marker, f'text: "{text}",', 1)
        (project / reference_scene).write_text(source, encoding="utf-8")
        image, _ = self.capture(name, project, 0, scene=reference_scene)
        return image

    def text_matches(self, name, actual, reference):
        for label, roi in (("status", STATUS_ROI), ("fault", FAULT_ROI), ("legacy", LEGACY_ROI)):
            diff = changed_pixels(actual, reference, roi)
            self.expect(f"{name}.{label}_pixels", diff == 0, diff)

    def exception(self, name, log, expected_count):
        lines = [line for line in log.splitlines() if "BoomFrame2" in line]
        self.expect(f"{name}.BoomFrame2", len(lines) == expected_count
                    and all("FaultyThrower.js" in line for line in lines), len(lines))
        self.expect(f"{name}.optional_batch_entry", "MissingEntryPoint" not in log and "onBatchUpdate" not in log, "quiet" if "onBatchUpdate" not in log else "diagnostic")

    def verify(self):
        project = self.output / "project"
        prepare_project(project)
        scene_source = (project / SCRIPT_SCENE).read_text(encoding="utf-8")
        f00, log00 = self.capture("f00", project, 0)
        f01, log01 = self.capture("f01", project, 1)
        f02, log02 = self.capture("f02", project, 2)
        f30, log30 = self.capture("f30", project, 30)
        clicked, click_log = self.capture("f30-clicked", project, 30, COMPONENT_CLICK, LEGACY_CLICK)
        for name, image, x in (("f00", f00, 424), ("f01", f01, 431.2), ("f02", f02, 438.4),
                               ("f30", f30, 640), ("f30-clicked", clicked, 640)):
            self.position(name, image, x)
        for name, image, x in (("f00", f00, 640), ("f30", f30, 424), ("f30-clicked", clicked, 424)):
            color = image.getpixel((x, 360))
            self.expect(f"{name}.background", max(color) < 40, color)
        for name, log, count in (("f00", log00, 0), ("f01", log01, 0), ("f02", log02, 1),
                                 ("f30", log30, 1), ("f30-clicked", click_log, 1)):
            self.exception(name, log, count)

        for name, actual, expected in (
            ("f01", f01, ("Live:AES:F1:C0", "Fault:F1_OK", "Legacy:0")),
            ("f02", f02, ("Live:AES:F2:C0", "Fault:F1_OK", "Legacy:0")),
            ("f30", f30, ("Live:AES:F30:C0", "Fault:F1_OK", "Legacy:0")),
            ("f30-clicked", clicked, ("Live:AES:F30:C1", "Fault:F1_OK", "Legacy:1")),
        ):
            self.text_matches(name, actual, self.text_reference(f"reference-{name}", project, scene_source, expected))
        for label, a, b, roi in (("first_step_text", f00, f01, STATUS_ROI),
                                 ("first_step_fault", f00, f01, FAULT_ROI),
                                 ("component_click", f30, clicked, STATUS_ROI),
                                 ("legacy_click", f30, clicked, LEGACY_ROI)):
            diff = changed_pixels(a, b, roi)
            self.expect(f"{label}.visible_change", diff > 0, diff)

        clicks = re.findall(r'Canvas click: button="([^"]+)" count=(\d+)', click_log)
        self.expect("clicks.order_and_count", clicks == [("Comp_ClickBtn", "1"), ("Legacy_ClickBtn", "1")], clicks)
        self.expect("manifest.script_entry_ran", click_log.count("ScriptLifecycleProjectEntry") == 1,
                    click_log.count("ScriptLifecycleProjectEntry"))

        standalone = self.output / "standalone"
        shutil.copytree(project / "assets", standalone / "assets", ignore=shutil.ignore_patterns("reference-*.mscene.ron"))
        no_manifest, no_manifest_log = self.capture("without-manifest", standalone, 30, COMPONENT_CLICK, LEGACY_CLICK,
                                                    scene=SCRIPT_SCENE)
        self.expect("without-manifest.script_entry_skipped", "ScriptLifecycleProjectEntry" not in no_manifest_log,
                    no_manifest_log.count("ScriptLifecycleProjectEntry"))
        self.exception("without-manifest", no_manifest_log, 1)
        self.position("without-manifest", no_manifest, 640)
        self.text_matches("without-manifest", no_manifest, clicked)

        shutil.copytree(ROOT / LEGACY_FIXTURE, standalone / LEGACY_FIXTURE)
        old_idle, _ = self.capture("legacy-v3-idle", standalone, 0, scene=LEGACY_SCENE)
        old_click, old_log = self.capture("legacy-v3-clicked", standalone, 1, "640,665", scene=LEGACY_SCENE)
        old_delta = changed_pixels(old_idle, old_click, (285, 290, 775, 455))
        self.expect("legacy-v3.canvas_callback", 'Canvas click: button="BottomCenter_SwapBtn" count=1' in old_log, old_delta)
        self.expect("legacy-v3.sprite_order_pixels", old_delta > 0, old_delta)

        # Remove the module and sidecar together so no authoritative GUID can resolve it.
        missing_slot = self.output / "missing-slot"
        prepare_project(missing_slot)
        (missing_slot / MISSING_SLOT).unlink()
        (missing_slot / f"{MISSING_SLOT.as_posix()}.meta").unlink()
        _, missing_log = self.capture("missing-slot", missing_slot, 0, exit_code=1)
        self.expect("missing-slot.path_diagnostic", MISSING_SLOT.as_posix() in missing_log.replace("\\", "/"),
                    MISSING_SLOT.as_posix())
        self.expect("missing-slot.entity_diagnostic", "Mover_Actor" in missing_log, "Mover_Actor")

        missing_entry = self.output / "missing-entry"
        prepare_project(missing_entry)
        (missing_entry / ENTRY).unlink()
        (missing_entry / f"{ENTRY.as_posix()}.meta").unlink()
        _, missing_entry_log = self.capture("missing-entry", missing_entry, 0, exit_code=1)
        self.expect("missing-entry.path_diagnostic", ENTRY.as_posix() in missing_entry_log.replace("\\", "/"),
                    ENTRY.as_posix())

    def report(self, error=None):
        with self.player.open("rb") as binary:
            digest = hashlib.file_digest(binary, "sha256").hexdigest()
        passed = sum(check["passed"] for check in self.checks)
        report = {"player": str(self.player), "sha256": digest, "passed": passed,
                  "failed": len(self.checks) - passed, "error": error, "checks": self.checks, "runs": self.runs}
        path = self.output / "report.json"
        path.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
        print(f"Player {passed} passed, {report['failed']} failed. Report {path}")
        for check in self.checks:
            if not check["passed"]:
                print(f"FAIL {check['name']}: {check['actual']}")
        if error:
            print(f"ERROR {error}")
        return int(bool(error or report["failed"]))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--prepare", type=Path, metavar="PROJECT", help="create a new project for Editor or Player")
    mode.add_argument("--player", type=Path, metavar="EXE", help="verify using the script-lifecycle-enabled Player")
    parser.add_argument("--out", type=Path, default=ROOT / "tmp/docs-artifacts/script-lifecycle-player",
                        help="parent directory for capture logs and images")
    args = parser.parse_args()
    try:
        if args.prepare is not None:
            prepare_project(args.prepare.resolve())
            print(f"Script lifecycle project {args.prepare.resolve()}")
            return 0

        player = args.player.resolve(strict=True)
        if not player.is_file():
            parser.error("--player must be a file")
        args.out.mkdir(parents=True, exist_ok=True)
        output = Path(tempfile.mkdtemp(prefix="run-", dir=args.out.resolve()))
        verify = PlayerVerifier(player, output)
        try:
            verify.verify()
        except (ImportError, OSError, ValueError, subprocess.TimeoutExpired) as error:
            return verify.report(str(error))
        return verify.report()
    except OSError as error:
        print(error, file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
