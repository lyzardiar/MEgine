#!/usr/bin/env python3
"""Replay animation_event_truth.CASES and compare the original host logs."""

import argparse
from datetime import datetime, timezone
import importlib
import json
import os
from pathlib import Path
import re
import shutil
import signal
import struct
import subprocess
import sys
import tempfile


ROOT = Path(__file__).resolve().parent.parent
PACK = Path("assets/animation-clip-events")
REPORTS = ROOT / "tmp/docs-artifacts/testing-batches/animation-clip-events"
WORKER = "--animation-event-probe-worker"
EDIT_ZERO = "Edit side effects: dispatch=0 play_vm=0 author_writes=0"
SUMMARY = re.compile(r"^AnimEventSummary2D steps=(\d+) dispatched=\d+ slot_commits=\d+ slot_rollbacks=\d+ skipped=\d+ warnings=\d+$")
WINDOWLESS = getattr(subprocess, "CREATE_NO_WINDOW", 0)


def require(condition, message):
    if not condition:
        raise ValueError(message)


def read_cases(oracle, only):
    require((oracle / "animation_event_truth.py").is_file(), f"missing animation_event_truth.py in {oracle}")
    sys.path.insert(0, str(oracle))
    sys.dont_write_bytecode = True
    try:
        cases = importlib.import_module("animation_event_truth").CASES
    finally:
        sys.path.pop(0)
    selected = set(only)
    found = set()
    rows = []
    for name, case in cases.items():
        require(re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9_.-]*", name), f"invalid case ID {name!r}")
        if selected and name not in selected:
            continue
        found.add(name)
        stem = case["scene"]
        require(re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9_-]*", stem), f"{name}: invalid scene stem {stem!r}")
        scene = PACK / "scenes" / f"{stem}.mscene.ron"
        steps = case["steps"]
        require(type(steps) is int and 0 <= steps <= 0xFFFF_FFFF, f"{name}: invalid fixed-step count {steps!r}")
        rows.append((name, scene, steps, case["g1"]))
    require(not selected - found, f"unknown case IDs: {', '.join(sorted(selected - found))}")
    require(rows, "anim_truth.CASES selected no checkpoints")
    return rows


def kill_tree(process):
    if process.poll() is not None:
        return
    try:
        if os.name == "nt":
            subprocess.run(["taskkill.exe", "/PID", str(process.pid), "/T", "/F"], timeout=10,
                           stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                           creationflags=WINDOWLESS, check=False)
        else:
            os.killpg(process.pid, signal.SIGKILL)
    except (OSError, subprocess.TimeoutExpired):
        pass
    if process.poll() is None:
        process.kill()
    process.wait()


class Verification:
    def __init__(self, args, output):
        self.args = args
        self.output = output
        self.commands = []
        self.failures = []

    def run(self, label, argv, cwd):
        command = list(map(str, argv))
        log = self.output / f"{label}.log"
        entry = {"id": label, "argv": command, "cwd": str(cwd), "log": log.name, "exit_code": None}
        self.commands.append(entry)
        try:
            with log.open("xb") as stream:
                process = subprocess.Popen(command, cwd=cwd, stdin=subprocess.DEVNULL, stdout=stream, stderr=subprocess.STDOUT,
                                           creationflags=WINDOWLESS, start_new_session=os.name != "nt")
                try:
                    entry["exit_code"] = process.wait(timeout=self.args.timeout)
                finally:
                    kill_tree(process)
        except subprocess.TimeoutExpired as exc:
            entry["error"] = "timeout"
            raise ValueError(f"{label}: timed out after {self.args.timeout:g}s; see {log.name}") from exc
        except OSError as exc:
            entry["error"] = str(exc)
            raise ValueError(f"{label}: {exc}; see {log.name}") from exc
        require(entry["exit_code"] == 0, f"{label}: exit {entry['exit_code']}; see {log.name}")
        return log

    def stage(self, project):
        shutil.copytree(self.args.fixture_root, project / PACK)

    def replay(self, name, scene, steps, g1):
        with tempfile.TemporaryDirectory(prefix=".replay-", dir=self.output) as scratch:
            project = Path(scratch)
            self.stage(project)
            require((project / scene).is_file(), f"{name}: missing fixture {scene.as_posix()}")
            editor = [self.args.editor, "--nographics", WORKER, project]
            if g1:
                (project / ".prepare-animation-event-g1").touch(exist_ok=False)
                self.run(f"{name}-prepare-g1", [*editor, "prepare-g1", scene.as_posix()], project)
            editor_log = self.run(f"{name}-editor", [*editor, "replay", scene.as_posix(), steps], project)
            image = project / "capture.png"
            player_log = self.run(f"{name}-player", [self.args.player, "--project", project, "--scene", scene.as_posix(),
                                  "--width", 320, "--height", 180, "--frames", steps, "--headless-capture", image], project)
            require(image.is_file(), f"{name}: Player did not write capture.png")
            with image.open("rb") as png:
                require(png.read(24) == b"\x89PNG\r\n\x1a\n" + struct.pack(">I4sII", 13, b"IHDR", 320, 180),
                        f"{name}: Player capture is not a 320x180 PNG")
            for log in (editor_log, player_log):
                summaries = [line for line in log.read_text(encoding="utf-8", errors="replace").splitlines()
                             if line.startswith("AnimEventSummary2D ")]
                summary = SUMMARY.fullmatch(summaries[0]) if len(summaries) == 1 else None
                require(summary and int(summary[1]) == steps, f"{log.name}: missing or incorrect F{steps} summary")
            compare = self.args.oracle_dir / "verify-animation-events.py"
            self.run(f"{name}-compare", [sys.executable, "-B", compare, "--case", name,
                                        "--editor-log", editor_log, "--player-log", player_log], project)
        print(f"{name} F{steps} PASS", flush=True)

    def edit(self):
        with tempfile.TemporaryDirectory(prefix=".edit-", dir=self.output) as scratch:
            project = Path(scratch)
            self.stage(project)
            log = self.run("edit", [self.args.editor, "--nographics", "--verify-animation-events", project / "proof", "--edit-only"], project)
            lines = log.read_text(encoding="utf-8", errors="replace").splitlines()
            require(lines.count(EDIT_ZERO) == 1, f"{log.name}: missing Edit zero-side-effect evidence")
            compare = self.args.oracle_dir / "verify-animation-events.py"
            self.run("edit-compare", [sys.executable, "-B", compare, "--case", "edit", "--editor-log", log], project)
        print("Edit PASS dispatch=0 play_vm=0 author_writes=0", flush=True)

    def check(self, label, call, *args):
        try:
            call(*args)
        except (OSError, AttributeError, ImportError, KeyError, SyntaxError, TypeError, ValueError) as exc:
            self.failures.append({"id": label, "error": str(exc)})
            print(f"{label} FAIL {exc}", file=sys.stderr, flush=True)

    def write_receipt(self):
        report = {"status": "fail" if self.failures else "pass", "fixture_root": str(self.args.fixture_root),
                  "oracle_dir": str(self.args.oracle_dir), "commands": self.commands, "failures": self.failures}
        receipt = self.output / "verification.json"
        receipt.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        print(f"Receipt: {receipt}", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--editor", required=True, type=Path, help="Fixed me-editor executable")
    parser.add_argument("--player", required=True, type=Path, help="Fixed me-player executable")
    parser.add_argument("--fixture-root", type=Path, default=ROOT / PACK, help="task_3876ccdb asset directory")
    parser.add_argument("--oracle-dir", type=Path, default=Path(__file__).resolve().parent,
                        help="Directory with animation_event_truth.py and verify-animation-events.py")
    parser.add_argument("--out-dir", type=Path, default=REPORTS / datetime.now(timezone.utc).strftime("replay-%Y%m%dT%H%M%S%fZ"))
    parser.add_argument("--timeout", type=float, default=120, help="Timeout in seconds per process")
    parser.add_argument("--case", action="append", default=[], help="Run only this checkpoint ID (repeatable)")
    args = parser.parse_args()
    require(0 < args.timeout < float("inf"), "--timeout must be positive and finite")
    for key in ("editor", "player", "fixture_root", "oracle_dir", "out_dir"):
        setattr(args, key, getattr(args, key).resolve())
    output = args.out_dir
    require(not output.is_relative_to(args.fixture_root), "output directory must be outside the fixture source")
    output.mkdir(parents=True, exist_ok=True)
    require(not any(output.iterdir()), f"output directory must be empty: {output}")
    verification = Verification(args, output)
    try:
        def replay_cases():
            require((args.oracle_dir / "verify-animation-events.py").is_file(), f"missing verify-animation-events.py in {args.oracle_dir}")
            for case in read_cases(args.oracle_dir, args.case):
                verification.check(case[0], verification.replay, *case)

        verification.check("runtime", replay_cases)
        verification.check("edit", verification.edit)
    except KeyboardInterrupt:
        verification.failures.append({"id": "run", "error": "interrupted"})
    finally:
        verification.write_receipt()
    return int(bool(verification.failures))


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except (OSError, ValueError) as error:
        print(f"Animation event verification failed: {error}", file=sys.stderr)
        raise SystemExit(1)
