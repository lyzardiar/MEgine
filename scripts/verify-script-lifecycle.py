#!/usr/bin/env python3
"""Run the Editor and Player script lifecycle acceptance against one candidate (Pillow required)."""

import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from importlib.util import find_spec
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
OUTPUT = ROOT / "tmp/docs-artifacts/testing-batches/script-lifecycle"
PACK = Path("assets/script-lifecycle-mvp")
SCENE = PACK / "scenes/Main.mscene.ron"
LEGACY_BIN = PACK / "scenes/LegacyCanvasV8.mscene.bin"
LEGACY_RON = Path("assets/canvas-2d-mvp/scenes/Main.mscene.ron")
FAULT = PACK / "Scripts/FaultyThrower.js"
MISSING = FAULT.with_name("MissingAcceptanceScript.js")
SIZE = (1280, 720)
HUD = (
    ("Edit:Idle", (32, 48, 332, 88)),
    ("Fault:Init", (32, 320, 332, 360)),
    ("Legacy:0", (32, 540, 332, 580)),
)
ANSI = re.compile(r"\x1b\[[0-9;]*m")


def sha256(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def require(condition, message):
    if not condition:
        raise ValueError(message)


def pixels(path, size):
    from PIL import Image

    with Image.open(path) as image:
        require(image.size == size, f"{path.name}: expected {size}, got {image.size}")
        return image.convert("RGB")


def changed(a, b, box):
    return sum(first != second for first, second in zip(a.crop(box).getdata(), b.crop(box).getdata()))


def green(pixel):
    r, g, b = pixel
    return r < 60 and g > 180 and 70 < b < 155


class Acceptance:
    def __init__(self, editor, player, output, candidate):
        self.editor = editor
        self.player = player
        self.output = output
        self.project = output / "editor/project"
        self.receipt = {
            "candidate_sha": candidate,
            "binaries": {name: {"path": str(path), "sha256": sha256(path)} for name, path in (("editor", editor), ("player", player))},
            "project": str(self.project),
            "runs": [],
            "observations": [],
        }

    def note(self, message):
        self.receipt["observations"].append(message)
        print(message, flush=True)

    def run(self, label, exe, args, *, expect_failure=False):
        log_path = self.output / f"{label}.log"
        command = [str(exe), *map(str, args)]
        with log_path.open("wb") as log:
            try:
                result = subprocess.run(command, cwd=ROOT, stdout=log, stderr=subprocess.STDOUT, check=False,
                                        env={**os.environ, "RUST_LOG": "info", "NO_COLOR": "1"}, timeout=120)
                code = result.returncode
            except subprocess.TimeoutExpired:
                code = "timeout"
        self.receipt["runs"].append({"case": label, "exit_code": code, "command": command, "log": str(log_path)})
        self.note(f"{label}: exit={code}")
        log = ANSI.sub("", log_path.read_text(encoding="utf-8", errors="replace"))
        require(isinstance(code, int) and (code != 0) == expect_failure, f"{label}: unexpected exit {code}; see {log_path}")
        return log

    def capture(self, name, frames, *clicks, scene=SCENE, project=None, size=SIZE, expect_failure=False):
        image = self.output / f"{name}.png"
        args = ["--project", project or self.project, "--scene", scene.as_posix(), "--width", size[0], "--height", size[1],
                "--frames", frames, "--headless-capture", image]
        for click in clicks:
            args.extend(("--simulate-click", click))
        log = self.run(name, self.player, args, expect_failure=expect_failure)
        require(image.is_file() != expect_failure, f"{name}: unexpected capture file state")
        return (None if expect_failure else pixels(image, size)), log

    def editor_lifecycle(self):
        log = self.run("editor-lifecycle", self.editor, ("--nographics", "--verify-script-lifecycle", self.output / "editor"))
        require("Script lifecycle Editor PASS project=" in log and (self.project / SCENE).is_file(), "Editor did not finish lifecycle acceptance")
        self.note("Editor lifecycle: saved/reopened fields and refs, isolated faults, repeated Stop, legacy Canvas")

    def editor_ui(self):
        log = self.run("editor-ui", self.editor, ("--verify-script-ui", self.output / "ui"))
        expected = {
            "01_edit_multislot_1600x900.png": (1600, 900),
            "02_drift_missing_orphan_type_1024x720.png": (1024, 720),
            "03_play_fault_and_console_stack_1600x900.png": (1600, 900),
            "04_after_stop_restored_1024x720.png": (1024, 720),
            "05_narrow_200px_inspector_880x640.png": (880, 640),
        }
        require("Script lifecycle UI PASS" in log, "Editor did not finish Inspector layout acceptance")
        for name, size in expected.items():
            pixels(self.output / "ui" / name, size)
        for line in log.splitlines():
            if line.startswith("Script UI "):
                self.note(line)

    def text_reference(self, label, source, expected, image):
        # Use the same Player text rasterizer and layout at frame zero with literal HUD values.
        for (initial, _), value in zip(HUD, expected):
            needle = f'text: "{initial}"'
            require(source.count(needle) == 1, f"Expected one {needle} in the saved scene")
            source = source.replace(needle, f'text: "{value}"', 1)
        scene = SCENE.with_name(f"Reference-{label}.mscene.ron")
        (self.project / scene).write_text(source, encoding="utf-8")
        reference, _ = self.capture(f"reference-{label}", 0, scene=scene)
        differences = [changed(image, reference, box) for _, box in HUD]
        require(differences == [0, 0, 0], f"{label}: HUD differs from {expected}: {differences} pixels")
        self.note(f"{label}: HUD={','.join(expected)}")

    def runtime_checks(self):
        self.editor_lifecycle()
        meta = Path(str(SCENE) + ".meta")
        require((ROOT / meta).read_bytes() == (self.project / meta).read_bytes(), "Editor scene sidecar bytes changed")
        source = (self.project / SCENE).read_text(encoding="utf-8")
        cases = (
            ("f00", 0, (), 424.0, ("Edit:Idle", "Fault:Init", "Legacy:0"), 0),
            ("f01", 1, (), 431.2, ("Live:AES:F1:C0", "Fault:F1_OK", "Legacy:0"), 0),
            ("f02", 2, (), 438.4, ("Live:AES:F2:C0", "Fault:F1_OK", "Legacy:0"), 1),
            ("f30", 30, (), 640.0, ("Live:AES:F30:C0", "Fault:F1_OK", "Legacy:0"), 1),
            # Player advances a fixed step on every press and release, two per click.
            ("f30-clicked", 30, ("440,650", "840,650"), 668.8, ("Live:AES:F34:C1", "Fault:F1_OK", "Legacy:1"), 1),
        )
        images = {}
        for name, frames, clicks, x, strings, expected_faults in cases:
            image, log = self.capture(name, frames, *clicks)
            images[name] = image
            span = [i for i in range(SIZE[0]) if green(image.getpixel((i, 360)))]
            require(85 <= len(span) <= 88 and span == list(range(span[0], span[-1] + 1)), f"{name}: expected a single ~86px green span, got {len(span)} pixels")
            center = (span[0] + span[-1] + 1) / 2
            require(abs(center - x) <= 0.6 and green(image.getpixel((round(x), 360))), f"{name}: green center {center}, expected {x}")
            if name in ("f00", "f30", "f30-clicked"):
                background = image.getpixel((640 if name == "f00" else 424, 360))
                require(max(background) < 40, f"{name}: background pixel is {background}")
            faults = [line for line in log.splitlines() if "BoomFrame2" in line]
            require(len(faults) == expected_faults and all("FaultyThrower.js" in line for line in faults),
                    f"{name}: expected {expected_faults} FaultyThrower errors, got {len(faults)}")
            require("MissingEntryPoint" not in log and "onBatchUpdate" not in log, f"{name}: optional legacy hook emitted a diagnostic")
            expected_clicks = [("Comp_ClickBtn", "1"), ("Legacy_ClickBtn", "1")] if clicks else []
            actual_clicks = re.findall(r'Canvas click: button="([^"]+)" count=(\d+)', log)
            require(actual_clicks == expected_clicks, f"{name}: Canvas click events {actual_clicks}")
            self.note(f"{name}: green x={center:.1f} span={len(span)} BoomFrame2={len(faults)} clicks={len(actual_clicks)}")
            self.text_reference(name, source, strings, image)

        require(changed(images["f01"], images["f02"], HUD[1][1]) == 0, "fault label changed after a rolled-back write")
        for index in (0, 2):
            require(changed(images["f30"], images["f30-clicked"], HUD[index][1]) > 0, f"clicked HUD region {index} stayed unchanged")
        self.legacy_checks()
        self.missing_check(source)
        self.project_entry_checks(source)

    def legacy_checks(self):
        initial, _ = self.capture("legacy-ron-initial", 0, scene=LEGACY_RON)
        for label, scene in (("legacy-ron-clicked", LEGACY_RON), ("legacy-v8-bin-clicked", LEGACY_BIN)):
            image, log = self.capture(label, 0, "640,666", scene=scene)
            require('Canvas click: button="BottomCenter_SwapBtn" count=1' in log, f"{label}: original Canvas click missing")
            before, after = (capture.getpixel((625, 367)) for capture in (initial, image))
            require(before[0] < min(before[1:]) and after[0] > after[1] > after[2], f"{label}: expected cyan to amber, got {before} to {after}")
            require(changed(initial, image, (20, 20, 326, 104)) > 0, f"{label}: old HUD counter did not change")
            self.note(f"{label}: Canvas count=1, overlap={before}→{after}")

    def project_entry_checks(self, source):
        project = self.output / "entry-project"
        shutil.copytree(self.project / PACK / "Scripts", project / PACK / "Scripts")
        scene = project / SCENE
        scene.parent.mkdir(parents=True)
        scene.write_text(source.replace("onLegacyHudClick", "onManifestClick"), encoding="utf-8")
        entry = project / "scripts/main.js"
        entry.parent.mkdir()
        entry.write_text('globalThis.onManifestClick = (lo, hi, count) => ME.log.info("ManifestClick:" + count);\n', encoding="utf-8")
        manifest = project / "meproject.ron"
        contents = (self.project / manifest.name).read_text(encoding="utf-8")
        manifest.write_text(contents.replace("startup_scene:", 'script_entry: "scripts/main.js",\n    startup_scene:', 1), encoding="utf-8")
        for label in ("manifest-entry", "conventional-entry"):
            _, log = self.capture(label, 0, "840,650", project=project)
            require("ManifestClick:1" in log and "scripts/main.js" in log, f"{label}: global entry callback was not invoked")
            if manifest.exists():
                manifest.unlink()
        self.note("Project entry: both manifest path and manifest-free scripts/main.js dispatched the global Canvas callback")

    def missing_check(self, source):
        # In an isolated project, remove the GUID source as well as changing the serialized fallback path.
        target = self.output / "missing-project"
        shutil.copytree(self.project / PACK / "Scripts", target / PACK / "Scripts")
        (target / FAULT).unlink()
        (target / Path(str(FAULT) + ".meta")).unlink()
        scene = SCENE.with_name("BrokenMissingScript.mscene.ron")
        path = target / scene
        path.parent.mkdir(parents=True)
        require(source.count(FAULT.as_posix()) == 1, "Missing asset substitution needs exactly one authored path")
        path.write_text(source.replace(FAULT.as_posix(), MISSING.as_posix()), encoding="utf-8")
        _, log = self.capture("missing-script", 0, scene=scene, project=target, size=(320, 180), expect_failure=True)
        require(MISSING.as_posix() in log.replace("\\", "/") and "Mover_Actor" in log, "Missing slot did not identify its script path and owner")
        self.note(f"missing-script: standalone preflight diagnosed {MISSING.as_posix()}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--build-dir", type=Path, default=ROOT / "target/release", help="fixed candidate executable directory")
    parser.add_argument("--editor", type=Path, help="override Editor executable")
    parser.add_argument("--player", type=Path, help="override Player executable")
    parser.add_argument("--candidate", default="HEAD", help="Git revision used to produce the supplied candidate")
    parser.add_argument("--output", type=Path, default=OUTPUT, help="directory for local acceptance evidence")
    args = parser.parse_args()
    verifier = None
    try:
        require(find_spec("PIL") is not None, "Pillow is required for the Player pixel assertions")
        candidate = subprocess.check_output(["git", "rev-parse", "--verify", f"{args.candidate}^{{commit}}"], cwd=ROOT, text=True).strip()
        suffix = ".exe" if os.name == "nt" else ""
        editor = (args.editor or args.build_dir / f"me-editor{suffix}").resolve(strict=True)
        player = (args.player or args.build_dir / f"me-player{suffix}").resolve(strict=True)
        evidence = args.output.resolve()
        evidence.mkdir(parents=True, exist_ok=True)
        output = Path(tempfile.mkdtemp(prefix="run-", dir=evidence))
        verifier = Acceptance(editor, player, output, candidate)
        verifier.note(f"candidate={candidate} project={verifier.project}")
        for role, identity in verifier.receipt["binaries"].items():
            verifier.note(f"{role} sha256={identity['sha256']} executable={identity['path']}")
        failures = []
        for check in (verifier.runtime_checks, verifier.editor_ui):
            try:
                check()
            except (OSError, ValueError) as error:
                failures.append(str(error))
                print(f"Script lifecycle acceptance FAIL {error}", file=sys.stderr)
        verifier.receipt.update(status="failed" if failures else "passed", failures=failures)
        if not failures:
            print("Script lifecycle acceptance PASS", flush=True)
        return int(bool(failures))
    except (ImportError, OSError, ValueError, subprocess.CalledProcessError) as error:
        if verifier:
            verifier.receipt.update(status="failed", error=str(error))
        print(f"Script lifecycle acceptance FAIL {error}", file=sys.stderr)
        return 1
    finally:
        if verifier:
            report = verifier.output / "result.json"
            report.write_text(json.dumps(verifier.receipt, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
            print(f"Evidence {report}")


if __name__ == "__main__":
    sys.exit(main())
