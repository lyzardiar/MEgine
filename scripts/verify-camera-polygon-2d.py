"""Compare Editor Game and native Player polygon confinement in headless replay."""

import argparse
from datetime import datetime, timezone
import importlib.util
import json
import math
from pathlib import Path
import re
import shutil
import subprocess
import sys

from PIL import Image, ImageChops


PACK = Path("assets/camera-follow-2d")
OUTPUT = Path("tmp/docs-artifacts/task_c3a0222b")
DIAMOND = [(-6.0, 0.0), (0.0, -6.0), (6.0, 0.0), (0.0, 6.0)]
CONTACT = [(-2.0, -4.0), (2.0, -4.0), (2.0, 4.0), (-2.0, 4.0)]
TRIANGLE = [(0.0, 0.0), (6.0, 0.0), (0.0, 6.0)]
CROSSED = [(0.0, 0.0), (4.0, 4.0), (0.0, 4.0), (4.0, 0.0)]
SIZE = (800, 400)
EPSILON = 1e-5


def require(condition, message):
    if not condition:
        raise ValueError(message)


def stage(label, size=SIZE, tick="DisplayOnly", capture=False, **fields):
    return {"label": label, "size": size, "tick": tick, "capture": capture, **fields}


def expected(center, *, fixed=None, status="Resolved", overflow=None, **extra):
    return {"center": center, "continuous_center": center if fixed is None else fixed,
            "status": status, "max_overflow": overflow if status != "Resolved" else 0.0, **extra}


def cases():
    boundary = expected((2.5, 0.5), corners=((0.5, -0.5), (4.5, -0.5), (4.5, 1.5), (0.5, 1.5)))
    for name, vertices in (("CPC01-oblique", DIAMOND), ("CPC01-reversed", list(reversed(DIAMOND[1:] + DIAMOND[:1])))):
        yield name, dict(vertices=vertices, target=(4.0, 2.0)), [
            (stage("on-edge", tick="Update", capture=True, target=(2.5, 0.5), snap=True), boundary),
        ], boundary
    yield "CPC02-vertex", dict(target=(6.0, 1.0)), [
        (stage("at-vertex", tick="Update", capture=True, target=(6.0, 0.0), snap=True), expected((3.0, 0.0))),
        (stage("inside", tick="Update", target=(2.0, 0.0), snap=True), expected((2.0, 0.0))),
    ], expected((3.0, 0.0))
    yield "CPC02-contact", dict(vertices=CONTACT, target=(2.0, 5.0)), [
        (stage("point", (400, 800), tick="Fixed", capture=True, half_height=4.0), expected((0.0, 0.0))),
    ], expected((0.0, 3.0))
    for suffix, interpolate in (("standard", False), ("interpolate", True)):
        seed = (2.5, 0.5)
        yield f"CPC03-{suffix}", dict(target=(4.0, 2.0), interpolate=interpolate), [
            (stage("wide", (1600, 400), tick="Update", capture=True), expected((1.0, 0.0), fixed=seed)),
            (stage("zero", (0, 400), tick="Update"), expected(None, fixed=seed, status=None)),
            (stage("square", (400, 400), tick="Update", capture=True), expected(seed)),
            (stage("paused-wide", (1600, 400), tick="Paused"), expected((1.0, 0.0), fixed=seed)),
            (stage("paused-zero", (0, 400), tick="Paused"), expected(None, fixed=seed, status=None)),
            (stage("paused-square", (400, 400), tick="Paused"), expected(seed)),
            (stage("tall-display", half_height=2.0, capture=True), expected((0.0, 0.0), fixed=seed)),
            (stage("tall-fixed", tick="Fixed"), expected((0.0, 0.0))),
        ], expected(seed)
    overflow = 6.0 / (2.0 + math.sqrt(2.0))
    oversized = expected((4.0 - overflow, 2.0 - overflow), status="ViewportTooLarge", overflow=overflow)
    yield "CPC04-minimax", dict(vertices=TRIANGLE, target=(0.0, 0.0), half_height=2.0), [
        (stage("retarget", tick="Update", capture=True, target=(10.0, 10.0), snap=True), oversized),
        (stage("fits", (400, 400), tick="Update", target=(2.0, 2.0), half_height=1.0, snap=True), expected((2.0, 2.0))),
    ], oversized
    held = expected((1.0, 1.0), status="InvalidPolygon")
    yield "CPC05-illegal", dict(vertices=CROSSED, target=(4.0, 2.0), camera_center=(1.0, 1.0)), [
        (stage("invalid-snap", tick="Update", snap=True), {**held, "snap_pending": True}),
        (stage("repair", tick="Update", vertices=DIAMOND, capture=True), {**boundary, "snap_pending": False}),
    ], held
    yield "CPC06-rectangle", dict(vertices=None, target=(20.0, -10.0), half_height=3.0, version=24, size=(400, 600)), [
        (stage("legacy", (400, 600), tick="Fixed", capture=True), expected((10.0, 1.0), status=None, shape="Rectangle")),
    ], expected((10.0, 1.0), status=None, shape="Rectangle")
    yield "CPC07-feedback", dict(target=(8.0, 6.0), damping=1.0 / (60.0 * math.log(2.0)), snap_on_start=False,
                                 dead_zone=(2.0, 2.0), offset=(1.0, -1.0)), [
        (stage("first-fixed", tick="Fixed"), boundary),
        (stage("second-fixed", tick="Fixed", target=(-1.0, 1.0)), expected((1.75, 0.5))),
        (stage("zero-snap", (0, 400), tick="Update", target=(8.0, 6.0), snap=True),
         expected(None, fixed=(1.75, 0.5), status=None, snap_pending=True)),
        (stage("post-update-snap", tick="Update", capture=True), expected((3.0, 0.0), snap_pending=False)),
    ], expected((0.0, 0.0))
    rotated = (3.0 - math.sqrt(2.0),) * 2
    yield "CPC08-rotation", dict(target=(5.0, 5.0), degrees=45.0), [
        (stage("rotated", tick="Update", capture=True), expected(rotated)),
    ], expected(rotated)
    yield "CPC08-pixel", dict(target=(4.0, 2.0), pixel=True), [
        (stage("continuous", capture=True), {**boundary, "pixel_perfect_suspended": True}),
        (stage("reference-grid", tick="Update", shape="Rectangle", snap=True, capture=True),
         expected((4.0, 1.0), status=None, shape="Rectangle", pixel_perfect_suspended=False,
                  projection_rect=(80, 20, 640, 360))),
    ], {**boundary, "pixel_perfect_suspended": True}
    own_base = {**boundary, "virtual_view": False, "stack_role": "Base"}
    yield "CPCU04-stack-base", dict(target=(4.0, 2.0), virtual=True), [
        (stage("virtual-takeover", tick="Update", virtual_enabled=True, capture=True),
         expected((10.0, 1.0), fixed=(2.5, 0.5), status=None, virtual_view=True, stack_role="Base")),
        (stage("own-view-restored", tick="Update", virtual_enabled=False, capture=True), own_base),
    ], own_base


def ron(value):
    if isinstance(value, bool):
        return str(value).lower()
    if isinstance(value, tuple):
        return "(" + ", ".join(map(ron, value)) + ")"
    if isinstance(value, list):
        return "[" + ", ".join(map(ron, value)) + "]"
    return json.dumps(value)


def write_plan(path, size, stages):
    rows = []
    for params, _ in stages:
        fields = []
        for key, value in params.items():
            text = value if key in ("shape", "tick") else ron(value)
            if key in ("half_height", "target", "vertices", "shape", "virtual_enabled"):
                text = f"Some({text})"
            fields.append(f"{key}: {text}")
        rows.append("(" + ", ".join(fields) + ")")
    path.write_text(f"(initial_size: {ron(size)}, stages: [\n" + ",\n".join(rows) + "\n])\n", encoding="utf-8")


def write_scene(project, generator, name, *, vertices=DIAMOND, target, half_height=1.0, camera_center=(0.0, 0.0),
                interpolate=False, damping=0.0, snap_on_start=True, dead_zone=(0.0, 0.0), offset=(0.0, 0.0),
                degrees=0.0, pixel=False, virtual=False, version=73, size=SIZE):
    shape = f", bounds_shape: ConvexPolygon, bounds_vertices: {ron(vertices)}" if vertices is not None else ""
    pixel_settings = "Some((reference_resolution: (320, 180), assets_pixels_per_unit: 32))" if pixel else "None"
    rig = ["camera_stack_2d: Some((enabled: true))",
           "virtual_camera_rig_2d: Some((enabled: false, cameras: (Entity(7), Unassigned), blend_ticks: 0))"] if virtual else []
    camera = generator.entity(1, "Camera", (*camera_center, 10.0),
        f"camera: Some((projection: Orthographic, orthographic_size: {half_height}, fov_y_degrees: 60.0, near: 0.1, far: 100.0, active: true, "
        f"clear_flags: SolidColor, clear_color: (0.08, 0.02, 0.10, 1.0), pixel_perfect_2d: {pixel_settings}))",
        f"camera_follow_2d: Some((target: Entity(2), offset: {offset}, dead_zone: {dead_zone}, damping: {(damping, damping)}, "
        f"snap_on_start: {ron(snap_on_start)}, bounds_enabled: true, bounds_min: (-8.0, -1.0), bounds_max: (12.0, 3.0){shape}))", *rig)
    half_angle = math.radians(degrees) / 2.0
    rotation = (0.0, 0.0, math.sin(half_angle), math.cos(half_angle))
    camera = camera.replace("rotation: (0.0, 0.0, 0.0, 1.0)", f"rotation: {rotation}", 1)
    physics = ["rigid_body_2d: Some((gravity_scale: 0.0, interpolation: Interpolate))"] if interpolate else []
    entities = [camera, generator.entity(2, "Target_A", (*target, 0.0), generator.sprite(1), *physics)]
    for stable_id, position in enumerate(((0.0, 0.0), (2.5, 0.5), (4.0, 1.0), (10.0, 1.0)), 3):
        entities.append(generator.entity(stable_id, f"Marker{stable_id}", (*position, 0.0), generator.sprite(2)))
    if virtual:
        entities.append(generator.entity(7, "Virtual Camera", (10.0, 1.0, 0.0),
            "virtual_camera_2d: Some((orthographic_size: 1.0))", "camera_follow_2d: Some((target: Entity(6)))"))
    for path, contents in generator.scene_asset(name, entities, version):
        (project / path).write_text(contents, encoding="utf-8")
    return size


def same(actual, intended, context):
    if isinstance(intended, (list, tuple)):
        require(isinstance(actual, (list, tuple)) and len(actual) == len(intended), f"{context}: expected {intended}, got {actual}")
        for index, (left, right) in enumerate(zip(actual, intended, strict=True)):
            same(left, right, f"{context}[{index}]")
    elif isinstance(intended, (int, float)) and not isinstance(intended, bool):
        require(isinstance(actual, (int, float)) and math.isfinite(actual) and abs(actual - intended) <= EPSILON,
                f"{context}: expected {intended}, got {actual}")
    else:
        require(actual == intended, f"{context}: expected {intended}, got {actual}")


def worst_corner(corners, vertices):
    edges = list(zip(vertices, vertices[1:] + vertices[:1], strict=True))
    area = sum(ax * by - bx * ay for (ax, ay), (bx, by) in edges)
    sign = 1.0 if area > 0.0 else -1.0
    return max(0.0, max(sign * ((by - ay) * (x - ax) - (bx - ax) * (y - ay)) / math.hypot(bx - ax, by - ay)
                        for (ax, ay), (bx, by) in edges for x, y in corners))


def run(command, log):
    with log.open("w", encoding="utf-8") as stream:
        result = subprocess.run(command, stdout=stream, stderr=subprocess.STDOUT, check=False)
    return result.returncode, log.read_text(encoding="utf-8", errors="replace")


def compare_frames(editor, player, size):
    with Image.open(editor) as image_a, Image.open(player) as image_b:
        require(image_a.mode == image_b.mode == "RGBA" and image_a.size == image_b.size == tuple(size), "unexpected capture format or size")
        maximum = max(high for _, high in ImageChops.difference(image_a, image_b).getextrema())
        require(maximum == 0, f"{editor.name}: Editor / Player max RGBA8 channel difference {maximum}")
        require(any(low != high for low, high in image_a.getextrema()), f"{editor.name}: missing rendered markers")
        return maximum


def prepare_fixtures(output):
    sys.dont_write_bytecode = True
    definition = importlib.util.spec_from_file_location("camera_follow_test_assets", PACK / "generate_fixtures.py")
    generator = importlib.util.module_from_spec(definition)
    definition.loader.exec_module(generator)
    editor_dir = output / "editor"
    scenarios = editor_dir / "scenarios"
    scenarios.mkdir(parents=True)
    project = editor_dir / "project"
    (project / "scenes").mkdir(parents=True)
    catalog = list(cases())
    manifest = (PACK / "meproject.ron").read_text(encoding="utf-8")
    manifest = manifest.replace("scenes/Case01_DeadZoneDamping.mscene.ron", f"scenes/{catalog[0][0]}.mscene.ron")
    (project / "meproject.ron").write_text(manifest, encoding="utf-8")
    shutil.copytree(PACK / "Textures", project / "Textures")
    shutil.copytree(PACK / "Scripts", project / "Scripts")
    shutil.copy2(PACK / "scenes/Case05_LegacyOrtho.mscene.ron", project / "scenes")
    for name, fixture, stages, _ in catalog:
        size = write_scene(project, generator, name, **fixture)
        write_plan(scenarios / f"{name}.ron", size, stages)
    player_project = output / "player-project"
    shutil.copytree(project, player_project)
    return editor_dir, scenarios, player_project, catalog


def verify(args, output, report):
    editor_dir, scenarios, player_project, catalog = prepare_fixtures(output)
    editor_log_path = output / "editor.log"
    editor_exit, editor_log = run([args.editor, "--nographics", "--verify-camera-polygon-2d", editor_dir], editor_log_path)
    editor_summary = json.loads((editor_dir / "summary.json").read_text(encoding="utf-8"))
    editor_runs = {entry["scene"]: entry for entry in editor_summary["runs"]}
    report["editor_exit"] = editor_exit
    report["authoring_checks"] = editor_summary["checks"]
    for check in report["authoring_checks"]:
        if not check["passed"]:
            report["failures"].append(f"{check['name']}: {check.get('error', 'no diagnostic reported')}")
    if editor_exit != 0 and editor_summary["failed"] == 0:
        report["failures"].append(f"{args.editor.name} returned {editor_exit}. See {editor_log_path}")
    player_dir = output / "player"
    player_dir.mkdir()
    compare_fields = ("frame", "fixed_steps", "size", "target", "effective_target", "snap_pending", "projection", "projection_rect", "visible_rect",
                      "corners", "error", "vertices", "shape", "legacy_min", "legacy_max", "pixel_perfect_authored", "pixel_perfect_suspended", "virtual_view", "stack_role")
    diagnostics = {"CPC04-minimax": "ViewportTooLarge", "CPC05-illegal": "InvalidPolygon", "CPC08-pixel": "PixelPerfectSuspendedByPolygon"}
    for name, fixture, stages, initial in catalog:
        try:
            width, height = fixture.get("size", SIZE)
            player_report = player_dir / f"{name}.json"
            player_log_path = player_dir / f"{name}.log"
            player_exit, player_log = run([args.player, "--nographics", "--out", player_dir, "--project", player_project, "--scene", f"scenes/{name}.mscene.ron", "--width", str(width), "--height", str(height),
                                           "--camera-follow-report", player_report, "--camera-polygon-replay", scenarios / f"{name}.ron"], player_log_path)
            require(player_exit == 0, f"{args.player.name} returned {player_exit}. See {player_log_path}")
            player_samples = json.loads(player_report.read_text(encoding="utf-8"))["samples"]
            editor_run = editor_runs[name]
            require(editor_run["passed"], f"Editor: {editor_run.get('error', 'no diagnostic reported')}")
            rows = []
            for editor, player, (params, truth) in zip(editor_run["samples"], player_samples, [({"label": "initial"}, initial), *stages], strict=True):
                context = f"{name}/{params['label']}"
                same(editor["stage"], params["label"], context)
                same(player["stage"], params["label"], context)
                if name not in ("CPC05-illegal", "CPC06-rectangle"):
                    guides = editor["scene_guides"]
                    require(guides["passed"], f"{context}/Scene: {guides.get('error')}")
                for field, value in truth.items():
                    same(editor[field], value, f"{context}/Editor/{field}")
                    same(player[field], value, f"{context}/Player/{field}")
                for field in compare_fields:
                    same(editor[field], player[field], f"{context}/parity/{field}")
                measured = None
                if editor["status"] in ("Resolved", "ViewportTooLarge"):
                    measured = {host: worst_corner(sample["corners"], sample["vertices"])
                                for host, sample in (("editor", editor), ("player", player))}
                    for host, overflow in measured.items():
                        same(overflow, truth["max_overflow"], f"{context}/{host}/measured overflow")
                difference = None
                if params.get("capture"):
                    difference = compare_frames(editor_dir / editor["capture"], player_dir / player["capture"], player["size"])
                rows.append({"stage": params["label"], "measured_overflow": measured, "max_rgba8_diff": difference})
            warning_counts = None
            if diagnostic := diagnostics.get(name):
                start, end = f"Camera Polygon Editor begin {name}", f"Camera Polygon Editor end {name}"
                section = editor_log.split(start, 1)[1].split(end, 1)[0]
                warning_counts = {host: sum(diagnostic in line for line in log.splitlines())
                                  for host, log in (("editor", section), ("player", player_log))}
                same(warning_counts, {"editor": 1, "player": 1}, f"{name}/diagnostic count")
            report["runs"].append({"scene": name, "stages": rows, "warnings": warning_counts})
        except (ValueError, OSError, KeyError, IndexError, TypeError) as error:
            report["failures"].append(f"{name}: {error}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--editor", type=Path)
    parser.add_argument("--player", type=Path)
    parser.add_argument("--fixtures-only", action="store_true", help="generate both replay projects without running either executable")
    parser.add_argument("--run-id", default=datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%S%fZ"))
    args = parser.parse_args()
    if not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9_-]*", args.run_id):
        parser.error("--run-id must contain letters, numbers, underscores or hyphens")
    if not args.fixtures_only:
        if args.editor is None or args.player is None:
            parser.error("replay requires --editor and --player")
        args.editor = args.editor.resolve(strict=True)
        args.player = args.player.resolve(strict=True)
    output = OUTPUT / args.run_id
    output.mkdir(parents=True, exist_ok=False)
    report = {"runs": [], "failures": []}
    try:
        if args.fixtures_only:
            _, _, _, catalog = prepare_fixtures(output)
            report["fixtures"] = {"scenes_per_host": len(catalog), "samples_per_host": sum(len(stages) + 1 for _, _, stages, _ in catalog)}
        else:
            verify(args, output, report)
    except (ValueError, OSError, KeyError) as error:
        report["failures"].append(str(error))
    (output / "summary.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    result = report.get("fixtures")
    if result is not None:
        print(f"Polygon Confiner: {result['scenes_per_host']} scenes and {result['samples_per_host']} replay samples per host. {output / 'summary.json'}")
    else:
        print(f"Polygon Confiner: {len(report['runs'])} dual-end runs, {len(report['failures'])} failures. {output / 'summary.json'}")
    return int(bool(report["failures"]))


if __name__ == "__main__":
    raise SystemExit(main())
