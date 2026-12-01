#!/usr/bin/env python3
"""Run the fixed-candidate Editor/Player Camera Follow 2D acceptance."""

import argparse
import csv
import hashlib
import json
import math
import os
from pathlib import Path
import re
import shutil
import struct
import subprocess
from datetime import datetime, timezone

from PIL import Image, ImageChops

PROOF = Path("tmp/docs-artifacts/testing-batches/camera-follow-2d")
PACK = Path("assets/camera-follow-2d")
LEGACY = Path("assets/sprite-atlas-pixel-perfect")
SIZES = ((1280, 720), (1024, 768))
EPSILON = 1e-5
CASES = {
    "Case01_DeadZoneDamping": (150, (30, 150)),
    "Case02_BoundsClampAndCenter": (50, (20,)),
    "Case02b_FractionalBounds": (50, (20, 50)),
    "Case03_SwitchSmooth": (30, (10,)),
    "Case03_SwitchSnap": (30, (10,)),
    "Case04_TargetLifecycle": (60, (20, 30, 31)),
    "Case04_DespawnUndo": (60, (20, 30, 31)),
    "Case05_LegacyOrtho": (60, (0, 60)),
    "Case05_StandardOrtho": (60, (0, 60)),
    "Case05_LegacyPerspective": (60, (0, 60)),
    "Case05_PerspectiveControl": (60, (0, 60)),
    "ExistingPixelPerfect": (60, (0, 60)),
}
# Numeric checkpoints transcribed from Camera Follow §6. The full CSV also includes closed-form rows.
CHECKPOINTS = {
    "Case01_DeadZoneDamping": {
        0: (0.0, -160), 10: (0.0, -160), 11: (0.01535183, -160), 12: (0.04369870, -159),
        15: (0.18824410, -154), 30: (1.46828197, -113), 60: (4.44874429, -18),
        70: (4.89588125, -3), 75: (4.95475018, -1), 81: (4.98335, -1), 82: (4.98591, 0), 150: (5.0, 0),
    },
    "Case02_BoundsClampAndCenter": {0: (0.0, -160), 10: (3.61777, -44), 15: (7.0, 64),
                                    20: (7.0, 64), 30: (7.0, 64), 31: (6.84648, 59), 46: (-3.0, -256)},
    "Case02b_FractionalBounds": {20: (15.02, 320), 50: (5.01, 1)},
    "Case03_SwitchSmooth": {0: (2.0, -96), 5: (7.0, 64), 10: (7.0, 64),
                            11: (5.15778, 5), 15: (0.21518, -153), 21: (-3.0, -256)},
    "Case03_SwitchSnap": {0: (2.0, -96), 5: (7.0, 64), 10: (-3.0, -256)},
    "Case04_TargetLifecycle": {20: (0.55276, -142), 30: (0.55276, -142), 31: (0.63677, -140),
                               40: (1.46828, -113), 60: (3.44931, -50)},
}
DECAY = math.exp(-1 / 6)
POSE_TAIL = (10.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0)


def require(condition, message):
    if not condition:
        raise ValueError(message)


def words(*values):
    return list(struct.unpack(f"<{len(values)}I", struct.pack(f"<{len(values)}f", *values)))


def texel_round(value):
    return math.floor(value + 0.5) if value >= 0 else math.ceil(value - 0.5)


def ramp(start, first_goal, stride, steps):
    """Convolution of an arithmetic progression with the exact exponential decay kernel."""
    if not steps:
        return start
    lag = DECAY * (1 - DECAY**steps) / (1 - DECAY)
    return first_goal + stride * (steps - 1 - lag) + (start - first_goal + stride) * DECAY**steps


def linear(frame):
    if frame <= 10:
        return 0.0
    at_60 = ramp(0.0, 0.1, 0.1, 50)
    return ramp(0.0, 0.1, 0.1, frame - 10) if frame <= 60 else 5 - (5 - at_60) * DECAY ** (frame - 60)


def truth(case, frame):
    y, pixel, follow = 0.0, True, True
    if case == "Case01_DeadZoneDamping":
        x = linear(frame)
    elif case in ("Case02_BoundsClampAndCenter", "Case02b_FractionalBounds"):
        y = 1.0
        if frame <= 20:
            x = min(7.0, ramp(0.0, 0.6, 0.8, max(0, frame - 1)))
        elif frame <= 30:
            x = 7.0
        else:
            x = ramp(7.0, 6.0, -1.0, frame - 30)
        x = max(-3.0, x) if case == "Case02_BoundsClampAndCenter" else max(5.01, x + 8.02)
    elif case.startswith("Case03_"):
        x = 2.0 if frame < 5 else 7.0
        if frame >= 10:
            x = -3.0 if case.endswith("Snap") else max(-3.0, -5.0 + 12.0 * DECAY ** (frame - 10))
    elif case.startswith("Case04_"):
        x = linear(frame if frame <= 20 else max(20, frame - 10))
    elif case.startswith("Case05_"):
        x, y = -1.25, 0.75
        pixel = case.endswith("LegacyOrtho")
        follow = case.endswith("LegacyPerspective")
    elif case == "ExistingPixelPerfect":
        x, follow = 0.0, False
    else:
        raise ValueError(f"unknown case {case}")
    grid = [texel_round(32 * x - 160), texel_round(32 * y + 90)] if pixel else None
    if case == "Case02b_FractionalBounds":
        grid[0] = max(1, min(320, grid[0]))
    return (x, y), grid, follow


def check_checkpoints():
    for case, points in CHECKPOINTS.items():
        for frame, (x, left) in points.items():
            center, grid, _ = truth(case, frame)
            require(abs(center[0] - x) <= EPSILON and grid[0] == left,
                    f"independent oracle disagrees with specification at {case} F{frame}: {center[0]}, {grid[0]}")


def viewport(size, grid):
    if grid is None or size == (1280, 720):
        return [0, 0, *size]
    return [32, 114, 960, 540]


def check_trace(case, size, samples, end):
    require(len(samples) == end + 1, f"{case} expected {end + 1} samples, got {len(samples)}")
    max_error = 0.0
    for frame, sample in enumerate(samples):
        center, grid, has_follow = truth(case, frame)
        measured = sample["center"]
        require(sample["frame"] == frame and tuple(sample["size"]) == size, f"{case} invalid frame metadata at F{frame}")
        require(len(measured) == 2 and all(math.isfinite(value) for value in measured), f"{case} F{frame} non-finite center")
        error = max(abs(a - b) for a, b in zip(measured, center))
        require(error <= EPSILON, f"{case} F{frame} center {measured} expected {center}, error {error:.9g}")
        require(sample["grid"] == grid and sample["visible_rect"] == viewport(size, grid),
                f"{case} F{frame} grid/layout {sample['grid']}/{sample['visible_rect']} expected {grid}/{viewport(size, grid)}")
        require(sample["has_follow"] is has_follow, f"{case} F{frame} unexpected follow component")
        bits = sample["transform_bits"]
        require(len(bits) == 10 and bits[2:] == words(*POSE_TAIL), f"{case} F{frame} changed depth, rotation or scale")
        if case.startswith("Case05_") or case == "ExistingPixelPerfect":
            require(bits == samples[0]["transform_bits"], f"{case} F{frame} legacy transform changed bits")
        if case.startswith("Case04_") and 21 <= frame <= 30:
            require(bits == samples[20]["transform_bits"], f"{case} F{frame} missing/inactive target did not freeze")
        if case == "Case01_DeadZoneDamping" and frame == 150:
            require(bits[:2] == words(5.0, 0.0), f"{case} F150 did not reach exact f32 center")
        max_error = max(max_error, error)
    return max_error


def compare_traces(left, right):
    for a, b in zip(left, right, strict=True):
        fields = ("center", "transform_bits", "grid", "has_follow")
        require(all(a[field] == b[field] for field in fields), f"host/resolution trace divergence at F{a['frame']}")


def fingerprint(path):
    with path.open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


def compare_png(a_path, b_path, size, grid, edge_probe=False, legacy_overlay=False):
    with Image.open(a_path) as a, Image.open(b_path) as b:
        require(a.mode == b.mode == "RGBA" and a.size == b.size == size, "expected equal-sized RGBA8 captures")
        delta = ImageChops.difference(a, b)
        max_diff = max(high for _, high in delta.getextrema())
        nonzero = delta.convert("RGB").getbbox()
        alpha_diff = delta.getchannel("A").getbbox()
        require(max_diff == 0, f"RGBA8 max_diff={max_diff}, RGB bounds={nonzero}, alpha bounds={alpha_diff}")
        x, y, width, height = viewport(size, grid)
        if legacy_overlay:
            toggle = (4, 4, 28, 24)
            require(a.crop(toggle).getextrema() == ((230, 230), (166, 166), (26, 26), (255, 255)), "legacy Overlay toggle changed")
            if (x, y) != (0, 0):
                a.paste((0, 0, 0, 255), toggle)
        if (x, y) != (0, 0):
            for box in ((0, 0, size[0], y), (0, y + height, size[0], size[1]), (0, y, x, y + height), (x + width, y, size[0], y + height)):
                require(a.crop(box).getextrema() == ((0, 0), (0, 0), (0, 0), (255, 255)), f"non-black letterbox {box}")
        if edge_probe:
            # Target crosses this floor at different Y values. The center row never intersects it.
            row = y + height // 2
            interior = a.getpixel((x + width // 2, row))
            require(interior[1] > interior[0] and interior[1] > interior[2], f"floor reference color missing: {interior}")
            for edge in (x, x + width - (4 if size[0] == 1280 else 3)):
                scale = 4 if size[0] == 1280 else 3
                require(all(a.getpixel((edge + i, row)) == interior for i in range(scale)), f"floor exposed outside edge texel at x={edge}")
    return {"max_diff": max_diff, "rgb_diff_bounds": nonzero, "alpha_diff_bounds": alpha_diff}


class Run:
    def __init__(self, args):
        self.candidate = args.candidate.resolve(strict=True)
        self.editor = args.editor.resolve(strict=True)
        self.player = args.player.resolve(strict=True)
        require(self.git("rev-parse", "--show-toplevel").replace("\\", "/").lower() ==
                self.candidate.as_posix().lower(), "--candidate must be the fixed worktree root")
        require(self.clean_inputs(), "candidate has modified tracked inputs")
        require(re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9_.-]*", args.run_id), "invalid run ID")
        parent = self.candidate / PROOF
        parent.mkdir(parents=True, exist_ok=True)
        require(parent.resolve() == parent, "evidence path must resolve inside the candidate")
        self.output = parent / args.run_id
        self.output.mkdir()
        self.report = {
            "candidate": str(self.candidate), "commit": self.git("rev-parse", "HEAD"),
            "binaries": {role: {"path": str(path), "sha256": fingerprint(path)}
                         for role, path in (("editor", self.editor), ("player", self.player))},
            "commands": [], "results": [], "failures": [],
        }

    def git(self, *args):
        return subprocess.check_output(["git", *args], cwd=self.candidate, text=True).strip()

    def clean_inputs(self):
        return not self.git("status", "--porcelain", "--untracked-files=no", "--", ".", ":(exclude)docs/testing-batches.md")

    def step(self, label, command):
        command = list(map(str, command))
        log = self.output / f"{label}.log"
        entry = {"label": label, "argv": command, "cwd": str(self.candidate), "log": log.name}
        self.report["commands"].append(entry)
        env = dict(os.environ, NO_COLOR="1", RUST_LOG="info")
        try:
            with log.open("wb") as out:
                entry["exit_code"] = subprocess.run(command, cwd=self.candidate, stdout=out, stderr=subprocess.STDOUT, env=env,
                                                    timeout=300, check=False).returncode
        except (OSError, subprocess.TimeoutExpired) as error:
            entry["exit_code"] = None
            self.report["failures"].append(f"{label}: {error}")
        if entry["exit_code"] != 0:
            self.report["failures"].append(f"{label}: exit {entry['exit_code']}; see .log files")
        return log.read_text(encoding="utf-8", errors="replace")

    def report_check(self, label, check):
        try:
            result = check()
            self.report["results"].append({"label": label, "passed": True, "metrics": result})
        except (ValueError, TypeError, OSError, KeyError, IndexError) as error:
            self.report["failures"].append(f"{label}: {error}")
            self.report["results"].append({"label": label, "passed": False, "error": str(error)})

    def save(self):
        (self.output / "summary.json").write_text(json.dumps(self.report, indent=2) + "\n", encoding="utf-8")

    def player_trace(self, project, scene, size, end, label, capture=None, events=None, despawn=False):
        output = self.output / f"{label}.json"
        command = [self.player, "--project", project, "--scene", scene, "--width", size[0], "--height", size[1],
                   "--frames", end, "--camera-follow-report", output]
        if capture:
            command.extend(("--headless-capture", capture))
        if events:
            command.extend(("--canvas-event-script", events))
        if despawn:
            command.append("--camera-follow-lifecycle-check")
        logs = self.step(label, command)
        return json.loads(output.read_text(encoding="utf-8"))["samples"], logs


def warning_count(logs, diagnostic):
    return sum(diagnostic in line for line in logs.splitlines())


def warning_section(logs, label):
    start = f"Camera Follow Editor trace begin {label}"
    end = f"Camera Follow Editor trace end {label}"
    require(start in logs and end in logs, f"Editor did not finish trace {label}")
    return logs.split(start, 1)[1].split(end, 1)[0]


def fixtures(run):
    project = run.output / "player-project"
    shutil.copytree(run.candidate / PACK, project, ignore=shutil.ignore_patterns("Library", "__pycache__"))
    legacy_project = run.output / "player-legacy"
    shutil.copytree(run.candidate / LEGACY, legacy_project / LEGACY)
    return project, legacy_project


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--candidate", type=Path, required=True)
    parser.add_argument("--editor", type=Path, required=True)
    parser.add_argument("--player", type=Path, required=True)
    parser.add_argument("--run-id", default=datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%S%fZ"))
    args = parser.parse_args()
    check_checkpoints()
    run = Run(args)
    try:
        verify(run)
        for info in run.report["binaries"].values():
            require(fingerprint(Path(info["path"])) == info["sha256"], f"binary changed during acceptance: {info['path']}")
        require(run.git("rev-parse", "HEAD") == run.report["commit"] and
                run.clean_inputs(), "candidate changed during acceptance")
    except (ValueError, OSError, subprocess.CalledProcessError) as error:
        run.report["failures"].append(str(error))
    finally:
        run.save()
    print(f"Camera Follow 2D: {len(run.report['results'])} check records, {len(run.report['failures'])} failures")
    print(run.output / "summary.json")
    return int(bool(run.report["failures"]))


def verify(run):
    project, legacy_project = fixtures(run)
    editor_proof = run.output / "editor"
    editor_logs = run.step("editor", [run.editor, "--nographics", "--verify-camera-follow-2d", editor_proof])
    editor_summary = json.loads((editor_proof / "summary.json").read_text(encoding="utf-8"))
    checks = {row["name"]: row for row in editor_summary["checks"]}
    for number in (1, 2, 3, 4, 5, 6, 7, 8, 10):
        code = f"CF-UE-{number:02}"
        run.report_check(code, lambda code=code: require(checks[code]["passed"] is True, checks[code]["error"]))
    editor_runs = {(row["scene"], tuple(row["size"])): row for row in editor_summary["runs"]}
    trace_by_resolution = {}
    with (run.output / "samples.csv").open("w", newline="", encoding="utf-8") as file:
        writer = csv.writer(file)
        writer.writerow(("host", "scene", "width", "height", "frame", "cx", "cy", "expected_cx", "expected_cy",
                         "left", "top", "expected_left", "expected_top", "abs_error_x", "abs_error_y"))
        for size in SIZES:
            for case, (end, captures) in CASES.items():
                resolution = f"{size[0]}x{size[1]}"
                label = f"{case}_{resolution}"
                run.report_check(label, lambda: compare_case(run, editor_proof, editor_runs[(case, size)], editor_logs,
                                                              project, legacy_project, case, size, end, captures, writer,
                                                              trace_by_resolution))
    run.report_check("Player standard bounds first snap and resize", lambda: resize_test(run, project))
    run.report_check("CF-UE-09", lambda: require(
        all(trace_by_resolution.get((case, host, size)) is not None
            for case in ("Case01_DeadZoneDamping", "Case02_BoundsClampAndCenter", "Case02b_FractionalBounds")
            for host in ("editor", "player") for size in SIZES), "missing successful dual-resolution coordinate and pixel comparisons"))


def record_samples(writer, host, case, size, samples):
    for sample in samples:
        frame = sample["frame"]
        center = sample["center"]
        expected, grid, _ = truth(case, frame)
        writer.writerow((host, case, *size, frame, *center, *expected, *(sample["grid"] or ("", "")),
                         *(grid or ("", "")), *(abs(a - b) for a, b in zip(center, expected))))


def compare_case(run, editor_proof, editor, editor_logs, project, legacy_project, case, size, end, captures, writer, by_resolution):
    resolution = f"{size[0]}x{size[1]}"
    require(editor["passed"] is True, editor.get("error", "Editor failed"))
    es = editor["samples"]
    max_editor = check_trace(case, size, es, end)
    record_samples(writer, "editor", case, size, es)
    logs = warning_section(editor_logs, f"{case} {resolution}")
    require(warning_count(logs, "NonOrthographicCameraFollow") == int(case.endswith("LegacyPerspective")), "Editor perspective diagnostic count")
    despawn = case == "Case04_DespawnUndo"
    require(warning_count(logs, "CameraFollowTargetMissing") == int(despawn), "Editor missing-target diagnostic count")
    if despawn:
        compare_traces(es, by_resolution[("Case04_TargetLifecycle", "editor", size)])
    scene = f"scenes/{'Case04_TargetLifecycle' if despawn else case}.mscene.ron"
    if case == "ExistingPixelPerfect":
        project, scene = legacy_project, LEGACY / "scenes/Main.mscene.ron"
    last_capture = end if end in captures else None
    player_label = f"player_{case}_{resolution}_f{end}"
    player_png = run.output / f"{player_label}.png" if last_capture is not None else None
    ps, logs = run.player_trace(project, scene, size, end, player_label, player_png, despawn=despawn)
    require(warning_count(logs, "NonOrthographicCameraFollow") == int(case.endswith("LegacyPerspective")), "Player perspective diagnostic count")
    require(warning_count(logs, "CameraFollowTargetMissing") == int(despawn), "Player missing-target diagnostic count")
    max_player = check_trace(case, size, ps, end)
    record_samples(writer, "player", case, size, ps)
    compare_traces(es, ps)
    if despawn:
        compare_traces(ps, by_resolution[("Case04_TargetLifecycle", "player", size)])

    pixels = {}
    paths = {}
    for frame in captures:
        a = editor_proof / f"{case}_{resolution}_f{frame}.png"
        b = run.output / f"player_{case}_{resolution}_f{frame}.png"
        if frame != last_capture:
            prefix, _ = run.player_trace(project, scene, size, frame, b.stem, b, despawn=despawn)
            require(prefix == ps[:frame + 1], f"Player capture replay changed trace at F{frame}")
        paths[frame] = b
        pixels[f"F{frame}"] = compare_png(a, b, size, ps[frame]["grid"],
                                          edge_probe=case == "Case02b_FractionalBounds", legacy_overlay=case == "ExistingPixelPerfect")
        if despawn:
            inactive = editor_proof / f"Case04_TargetLifecycle_{resolution}_f{frame}.png"
            pixels[f"F{frame}_against_inactive"] = compare_png(a, inactive, size, es[frame]["grid"])
    if case.startswith("Case05_") or case == "ExistingPixelPerfect":
        pixels["F0_vs_F60"] = compare_png(paths[0], paths[end], size, ps[0]["grid"], legacy_overlay=case == "ExistingPixelPerfect")
        if case.endswith("PerspectiveControl"):
            prior = run.output / f"player_Case05_LegacyPerspective_{resolution}_f{end}.png"
            pixels["perspective_with_vs_without_follow"] = compare_png(prior, paths[end], size, None)
    for host, samples in (("editor", es), ("player", ps)):
        if size != SIZES[0]:
            compare_traces(by_resolution[(case, host, SIZES[0])], samples)
        by_resolution[(case, host, size)] = samples
    return {"max_editor_position_error": max_editor, "max_player_position_error": max_player, "rgba8": pixels}


def resize_test(run, project):
    events = run.output / "resize.ron"
    events.write_text("[Resize(0, 0), Resize(1024, 768), Resize(1280, 720)]\n", encoding="utf-8")
    samples, _ = run.player_trace(project, "scenes/StandardBoundsResize.mscene.ron", SIZES[0], 0, "player_resize", events=events)
    expected = [(0, [1280, 720], 7.0), (0, [0, 0], 7.0), (1, [1024, 768], 8.25), (2, [1280, 720], 7.0)]
    for sample, (frame, size, x) in zip(samples, expected, strict=True):
        require(sample["frame"] == frame and sample["size"] == size and sample["grid"] is None
                and sample["center"] == [x, 0.0], f"bad first snap or resize sample: {sample}")
    return {"samples": samples}


if __name__ == "__main__":
    raise SystemExit(main())
