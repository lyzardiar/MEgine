#!/usr/bin/env python3
"""Run the same Release Editor, Cook and Player candidate and compare the live results."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
from uuid import uuid4

from PIL import Image, ImageChops


PACK = "assets/canvas-platformer-sample/scenes"
FRAMES = (0, 75, 115, 210)
POSITION_TOLERANCE = 1e-5
PIXEL_TOLERANCE = 1


def main_events(device):
    """One event frame advances one fixed step through the normal Canvas input route."""
    keys = {
        1: "KeyDown(ArrowRight)", 56: "Key(Space)", 125: "KeyUp(ArrowRight)", 126: "Key(I)",
        135: "Key(Space)", 140: "Key(P)", 145: "Key(Space)", 150: "Key(Escape)",
        151: "KeyDown(ArrowRight)", 167: "Key(Space)", 211: "KeyUp(ArrowRight)",
    }
    pads = {
        "KeyDown(ArrowRight)": "GamepadButton(DPadRight, true)",
        "KeyUp(ArrowRight)": "GamepadButton(DPadRight, false)",
        "Key(Space)": "GamepadButton(South, true), GamepadButton(South, false)",
        "Key(I)": "GamepadButton(North, true), GamepadButton(North, false)",
        "Key(P)": "GamepadButton(Start, true), GamepadButton(Start, false)",
        "Key(Escape)": "GamepadButton(East, true), GamepadButton(East, false)",
    }
    events = [f"Frame([{pads[event] if device == 'gamepad' else event}])" if (event := keys.get(frame))
              else "StepMs(16)" for frame in range(1, 212)]
    return "[\n    " + ",\n    ".join(events) + "\n]\n"


def compare(editor, player, frame):
    tag = f"720p-f{frame}"
    a = read(editor / f"editor-{tag}.json")
    b = read(player / f"player-{tag}.json")
    keys = ("frame", "auto_replay", "crystal_1_active", "crystal_2_active", "crystals_collected", "goal_portal_active", "lights", "stage_cleared")
    hero_keys = ("animation_state", "animation_tick", "sprite_slice_id")
    hud_keys = ("crystal_text", "lantern_text", "banner_text", "focused_entity", "inventory_active", "settings_active", "backdrop_active", "overlay_unlit", "colors")
    different = [key for key in keys if a[key] != b[key]]
    for group, fields in (("hero", hero_keys), ("hud", hud_keys)):
        different.extend(f"{group}.{key}" for key in fields if a[group][key] != b[group][key])
    for state in (a, b):
        if state["faulted_script_slots"] or state["script_exceptions"]:
            different.append("script health")
    position_delta = max(abs(x - y) for x, y in zip(a["hero"]["position"], b["hero"]["position"], strict=True))
    with Image.open(editor / f"editor-{tag}.png") as left, Image.open(player / f"player-{tag}.png") as right:
        if left.size != (1280, 720) or right.size != left.size:
            raise ValueError(f"F{frame} image sizes {left.size}, {right.size}")
        diff = ImageChops.difference(left.convert("RGB"), right.convert("RGB"))
        max_pixel_delta = max(high for _, high in diff.getextrema())
        different_pixels = sum(any(pixel) for pixel in diff.getdata())
    return {"frame": frame, "state_differences": different, "position_delta_max": position_delta,
            "different_rgb_pixels": different_pixels, "rgb_channel_delta_max": max_pixel_delta,
            "passed": not different and position_delta <= POSITION_TOLERANCE and max_pixel_delta <= PIXEL_TOLERANCE}


def read(path):
    return json.loads(path.read_text(encoding="utf-8"))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary-dir", type=Path, default=Path("target/release"))
    parser.add_argument("--output", type=Path, default=Path("tmp/docs-artifacts/testing-batches/canvas-platformer-sample") / uuid4().hex)
    parser.add_argument("--skip-benchmark", action="store_true")
    args = parser.parse_args()
    output = args.output.resolve()
    pack = Path(PACK).parent
    if output.is_relative_to(pack.resolve()):
        parser.error("--output must be outside the authored asset pack")
    binary_dir = args.binary_dir.resolve()
    binaries = {host: binary_dir / f"me-{host}.exe" for host in ("cli", "editor", "player")}
    output.mkdir(parents=True, exist_ok=False)
    editor, player = output / "editor", output / "player"
    player.mkdir()
    commands = []

    def run(name, host, *arguments):
        command = [str(binaries[host]), *map(str, arguments)]
        log = output / f"{name}.log"
        with log.open("wb") as stream:
            result = subprocess.run(command, stdout=stream, stderr=subprocess.STDOUT, check=False)
        commands.append({"name": name, "command": command, "exit": result.returncode, "log": log.name})
        print(f"{name}: exit {result.returncode}", flush=True)
        return result.returncode

    def git(*args):
        return subprocess.check_output(["git", *args], text=True).strip()

    hashes = {}
    for host, path in binaries.items():
        with path.open("rb") as binary:
            hashes[host] = hashlib.file_digest(binary, "sha256").hexdigest()
    candidate = git("rev-parse", "HEAD")
    clean = not git("status", "--porcelain")
    run("editor", "editor", "--nographics", "--verify-platformer-sample", editor, *([] if args.skip_benchmark else ["--bench-1440p"]))
    # Keep the cooked replay independent of the Editor's scene-save probes.
    project = player / "project"
    copy_target = project
    if os.name == "nt":
        # Sidecar paths can exceed MAX_PATH inside a managed worktree.
        path = str(project)
        copy_target = Path("\\\\?\\UNC\\" + path[2:] if path.startswith("\\\\") else "\\\\?\\" + path)
    shutil.copytree(pack, copy_target / pack, ignore=shutil.ignore_patterns("*.py", "README.md", "meproject.ron"))
    shutil.copyfile(pack / "meproject.ron", copy_target / "meproject.ron")
    run("cook", "cli", "cook", project)
    for frame in FRAMES:
        stem = player / f"player-720p-f{frame}"
        run(f"player-f{frame}", "player", "--project", project, "--scene", f"{PACK}/BenchmarkRun.mscene.ron", "--frames", frame,
            "--width", 1280, "--height", 720, "--headless-capture", stem.with_suffix(".png"), "--platformer-state-report", stem.with_suffix(".json"))
    for device in ("keyboard", "gamepad"):
        events = player / f"main-{device}.ron"
        events.write_text(main_events(device), encoding="utf-8")
        run(f"main-{device}", "player", "--project", project, "--scene", f"{PACK}/Main.mscene.ron", "--frames", 0,
            "--canvas-event-script", events, "--platformer-state-report", events.with_suffix(".json"))
    if not args.skip_benchmark:
        run("player-benchmark", "player", "--project", project, "--scene", f"{PACK}/BenchmarkRun.mscene.ron", "--width", 2560, "--height", 1440,
            "--warmup-frames", 120, "--bench-frames", 600, "--headless-capture", player / "player-1440p-final.png")
    parity = []
    for frame in FRAMES:
        try:
            parity.append(compare(editor, player, frame))
        except (OSError, ValueError, KeyError) as error:
            parity.append({"frame": frame, "error": str(error), "passed": False})
    main_checks = {}
    for device in ("keyboard", "gamepad"):
        path = player / f"main-{device}.json"
        state = read(path) if path.is_file() else {}
        hud = state.get("hud", {})
        level = state.get("lights", {}).get("GlobalLight2D", {}).get("intensity", 0)
        passed = (state.get("auto_replay") is False and state.get("stage_cleared") is True and state.get("crystals_collected") == 2
                  and hud.get("lantern_text") == "Lantern: Charged" and hud.get("focused_entity") is None
                  and hud.get("inventory_active") is False and hud.get("settings_active") is False
                  and abs(level - 0.28) <= 1e-5 and state.get("faulted_script_slots") == 0 and state.get("script_exceptions") == [])
        main_checks[device] = {"passed": passed, "terminal_report": str(path.relative_to(output))}
    benchmark_identity = {}
    if not args.skip_benchmark:
        for side, directory in (("editor", editor), ("player", player)):
            path = directory / "bench-1440p.txt"
            metadata = read(path).get("candidate", {}) if path.is_file() else {}
            details = metadata.get("host_and_binary_details") or {}
            reported = details.get("sha256", {})
            benchmark_identity[side] = metadata.get("working_directory_git_commit") == candidate and all(
                str(reported.get(f"me-{host}.exe", "")).lower() == digest for host, digest in hashes.items())
    passed = (all(row["exit"] == 0 for row in commands) and all(row["passed"] for row in parity)
              and all(row["passed"] for row in main_checks.values()) and all(benchmark_identity.values()))
    summary = {"candidate": candidate, "checkout_clean": clean, "sha256": hashes, "commands": commands,
               "parity": parity, "player_main": main_checks, "benchmark_identity": benchmark_identity, "passed": passed}
    path = output / "summary.json"
    path.write_text(json.dumps(summary, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(f"Platformer {'PASS' if passed else 'FAIL'}: {sum(row['passed'] for row in parity)}/{len(FRAMES)} paired frames -> {path}")
    return 0 if passed else 1


if __name__ == "__main__":
    raise SystemExit(main())
