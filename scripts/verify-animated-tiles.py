#!/usr/bin/env python3
"""Verify a committed Editor/CLI/Player candidate against animated Tile fixtures."""

import argparse
from bisect import bisect_right
from collections import Counter
from copy import deepcopy
from hashlib import file_digest
from itertools import accumulate
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
from uuid import NAMESPACE_URL, UUID, uuid4, uuid5

from PIL import Image, ImageChops


PACK = Path("assets/tilemap-animated-tiles")
SCENE = PACK / "scenes/Main.mscene.ron"
SHEET = PACK / "Textures/AnimSwatches.png"
ATLAS = PACK / "Atlases/AnimTiles.spriteatlas.ron"
EVIDENCE = Path("tmp/docs-artifacts/testing-batches/tilemap-animated-tiles")
ATLAS_CACHE = Path("Library/Cache/sprite-atlas")
LEGACY = Path("assets/tilemap-grid")
SIZE = (320, 180)
LAYER_VISIBILITY = {"AnimLayer": (8, 1), "ConveyorLayer": (2, 0)}
INSTANCE_BYTES = 128
CHUNK_BUDGET = 16 * 16 * INSTANCE_BYTES
COLORS = [(0, 0, 0, 255), (255, 0, 0, 255), (0, 255, 0, 255), (0, 0, 255, 255),
          (255, 255, 0, 255), (0, 255, 255, 255)]
POINTS = [("WaveLoop", x, -1) for x in (-17, -16, -1, 0, 15, 16)] + [
    ("SparkHash", -18, 4), ("SparkHash", -17, 4), ("GateOnce", -4, 2),
    ("BeaconPingPong", 0, 2), ("LegacyStone", 18, 2),
] + [("ConveyorSolid", x, -6) for x in (-2, -1, 0, 1)]
DURATIONS = {"WaveLoop": [10] * 4, "SparkHash": [10] * 4, "GateOnce": [10] * 3,
             "BeaconPingPong": [10, 15, 5], "ConveyorSolid": [10, 10]}
MODES = {"WaveLoop": ("Loop", "SpatialLinear(step_ticks_x: 5, step_ticks_y: 10)"),
         "SparkHash": ("Loop", f"CellHash(seed: {0x2026A11E})"),
         "GateOnce": ("Once", "Synchronized"),
         "BeaconPingPong": ("PingPong", "Synchronized"),
         "ConveyorSolid": ("Loop", "Synchronized")}
CHECKPOINTS = [0, 10, 25, 30]
FAULT_STEPS = [0, 5, 25, 30]
MASK = (1 << 64) - 1
CASE_CHECKS = {
    "AT-01": ["fixture", "check-arch", "check-asset-meta", "editor-hit-and-style"],
    "AT-02": ["editor-creation"],
    "AT-03": ["editor-frame-table"],
    "AT-04": ["editor-inspector-preview"],
    "AT-05": ["editor-palette"],
    "AT-06": ["editor-playback", "legacy-static"],
    "AT-07": ["editor-brush"],
    "AT-08": ["editor-scene-roundtrip", "editor-asset-history"],
    "AT-09": ["editor-hot-frames", "player-continuous", "dual-source"],
    "AT-10": ["editor-missing-assets", "editor-rebind-apply", "dual-missing-frame", "player-missing-base"],
    "AT-11": ["atlas", "rebake", "fallback", "author-assets"],
    "AT-12": ["editor-layout-1600", "editor-layout-1024", "editor-layout-880"],
}


class VerificationError(Exception):
    pass


def check(condition, detail):
    if not condition:
        raise VerificationError(detail)


def sha256(path):
    with path.open("rb") as file:
        return file_digest(file, "sha256").hexdigest()


def text(path):
    return path.read_text(encoding="utf-8")


def sidecar(path):
    return path.with_name(path.name + ".meta")


def sprite_guid(source, field="guid"):
    match = re.search(rf"\b{field}:\s*\(\(([0-9,\s]+)\)\)", source)
    check(match, f"missing {field}")
    return UUID(bytes=bytes(map(int, re.findall(r"\d+", match[1]))))


def hash_phase(x, y, period):
    seed = (0x2026A11E * 0xD6E8FEB86659FD93) & MASK
    packed = ((x & 0xFFFFFFFF) << 32) | (y & 0xFFFFFFFF)
    value = ((packed ^ seed) + 0x9E3779B97F4A7C15) & MASK
    value = ((value ^ (value >> 30)) * 0xBF58476D1CE4E5B9) & MASK
    value = ((value ^ (value >> 27)) * 0x94D049BB133111EB) & MASK
    return (value ^ (value >> 31)) % period


def sample(tile, x, y, step, route="source"):
    if tile == "LegacyStone":
        return None, None, COLORS[5]
    durations = list(accumulate(DURATIONS[tile]))
    period = durations[-1]
    phase = ((x * 5 + y * 10) % period if tile == "WaveLoop" else
             hash_phase(x, y, period) if tile == "SparkHash" else 0)
    if tile == "GateOnce":
        tick = min(max(step - phase, 0), period - 1)
    elif tile == "BeaconPingPong":
        tick = (step + phase) % (2 * period)
        tick = min(tick, 2 * period - 1 - tick)
    else:
        tick = (step + phase) % period
    frame = bisect_right(durations, tick)
    if route == "missing-base":
        return phase, frame, (255, 0, 255, 255)
    return phase, frame, COLORS[1 if route == "missing-frame" and frame == 2 else frame + 1]


def missing_frame_tiles(step):
    return {tile for tile, x, y in POINTS if sample(tile, x, y, step)[1] == 2}


def layer_name(tile):
    return "ConveyorLayer" if tile == "ConveyorSolid" else "AnimLayer"


def oracle():
    previous = None
    frames = []
    occupied = Counter((layer_name(tile), (x // 16, y // 16)) for tile, x, y in POINTS)
    for step in range(61):
        points = []
        layers = {name: set() for name in LAYER_VISIBILITY}
        for index, (tile, x, y) in enumerate(POINTS):
            phase, frame, rgba = sample(tile, x, y, step)
            point = {"cell": [x, y], "phase": phase, "frame": frame, "rgba": list(rgba)}
            points.append(point)
            if previous is None or previous[index]["rgba"] != point["rgba"]:
                layers[layer_name(tile)].add((x // 16, y // 16))
        frames.append({"step": step, "points": points, "layers": {
            name: {chunk: occupied[name, chunk] * INSTANCE_BYTES for chunk in sorted(chunks)}
            for name, chunks in layers.items()
        }})
        previous = points
    check([hash_phase(x, 4, 40) for x in (-18, -17)] == [34, 0], "SplitMix64 phase")
    anim = [frame["layers"]["AnimLayer"] for frame in frames]
    check([len(anim[i]) for i in (0, 5, 10, 30)] == [8, 3, 6, 4], "AnimLayer upload checkpoints")
    check(not any(anim[i] for i in (1, 2, 3, 4, 7, 8, 9, 21, 22, 23, 24, 59)), "AnimLayer steady steps")
    check(all((1, 0) not in chunks and (20, 0) not in chunks for chunks in anim[1:]), "static and culled chunks")
    conveyor = {(-1, -1), (0, -1)}
    check(all(set(frame["layers"]["ConveyorLayer"]) == (set() if step % 10 else conveyor)
              for step, frame in enumerate(frames)), "ConveyorLayer upload checkpoints")
    return frames


def verify_fixture(repo):
    root = repo / PACK
    files = {p.relative_to(root).as_posix() for p in root.rglob("*") if p.is_file() and not p.name.endswith(".meta")}
    expected = {p.relative_to(PACK).as_posix() for p in [SCENE, SHEET, ATLAS]}
    expected |= {f"Tiles/{name}.tile.ron" for name in (*DURATIONS, "LegacyStone")}
    check(files == expected, f"fixture author paths differ: {files ^ expected}")
    metas = {p.relative_to(root).as_posix().removesuffix(".meta") for p in root.rglob("*.meta")}
    check(metas == files, "fixture asset/sidecar pairing")
    for path in sorted(files):
        check(sprite_guid(text(sidecar(root / path))) == uuid5(NAMESPACE_URL, f"MEgine/animated-tiles/{path}"),
              f"stable asset GUID: {path}")
    sheet_meta = text(sidecar(repo / SHEET))
    check(all(field in sheet_meta for field in ("pixels_per_unit: 8.0", "filter_mode: Nearest", "mode: Multiple")), "sprite import settings")
    check(re.findall(r"id: (\d+), name: \"[^\"]+\", rect_px: \((\d+), 0, 8, 8\)", sheet_meta)
          == [(str(i), str((i - 1) * 8)) for i in range(1, 6)], "sprite slice layout")
    with Image.open(repo / SHEET) as sheet:
        check(sheet.mode == "RGBA" and sheet.size == (40, 8), "source swatch format")
        check(list(sheet.getdata()) == [COLORS[x // 8 + 1] for _ in range(8) for x in range(40)], "source swatch colors")
    atlas = text(repo / ATLAS)
    check("padding_px: 2" in atlas and "max_page_size: 2048" in atlas, "atlas settings")
    check(re.findall(r"slice_id: (\d+)", atlas) == list("12345"), "atlas sprite keys")
    for name, durations in DURATIONS.items():
        tile = text(root / f"Tiles/{name}.tile.ron")
        check(re.findall(r"sprite_slice_id: (\d+), duration_ticks: (\d+)", tile)
              == [(str(i + 1), str(ticks)) for i, ticks in enumerate(durations)], f"{name} durations/slices")
        check(sprite_guid(tile, "sprite_guid") == sprite_guid(sheet_meta), f"{name} source sprite")
        loop, phase = MODES[name]
        collision = "SolidCell" if name == "ConveyorSolid" else "None"
        check(all(field in tile for field in ("enabled: true", "ticks_per_second: 60", "speed: 1.0",
              f"loop_mode: {loop}", f"phase_mode: {phase}", f"collision: {collision}")), f"{name} animation settings")
    static = text(root / "Tiles/LegacyStone.tile.ron")
    check("animation:" not in static and "collision: SolidCell" in static and "sprite_slice_id: 5" in static, "legacy static tile")
    scene = text(repo / SCENE)
    for marker in ("orthographic_size: 11.25", "reference_resolution: (320, 180)", "cell_size: (1.0, 1.0)",
                   'name: "ConveyorLayer"', "geometry_mode: MergedRects", "shape: TilemapSolidCells",
                   'name: "CrateBox"', "translation: (0.0, -4.6, 0.0)"):
        check(marker in scene, f"scene marker {marker}")
    authored_chunks = re.findall(r"\(coord: \((-?\d+), (-?\d+)\), cells: \[([^\]]+)\]\)", scene)
    layer_tiles = ["WaveLoop", "SparkHash", "GateOnce", "BeaconPingPong", "LegacyStone"]
    expected_cells = [(x, y, layer_tiles.index(tile)) for tile, x, y in POINTS if tile in layer_tiles] + [(320, 0, 0)]
    expected_conveyor = [(x, y, 0) for tile, x, y in POINTS if tile == "ConveyorSolid"]
    actual = []
    for cx, cy, cells in authored_chunks:
        actual.append([(int(cx) * 16 + int(slot) % 16, int(cy) * 16 + int(slot) // 16, int(tile))
                       for slot, tile in re.findall(r"index: (\d+), tile_index: (\d+)", cells)])
    check(len(actual) == 11 and sorted(sum(actual[:9], [])) == sorted(expected_cells)
          and sorted(sum(actual[9:], [])) == sorted(expected_conveyor), "exact authored cell slots and layers")
    scene_paths = re.findall(r'tile_path: "([^"]+)"', scene)
    check(scene_paths == [(PACK / f"Tiles/{name}.tile.ron").as_posix() for name in [*layer_tiles, "ConveyorSolid"]],
          "scene tile table order and relative paths")
    check((repo / "assets/tilemap-rule-tile/Tiles/Wall.ruletile.ron.meta").is_file(), "shared RuleTile sidecar")
    return oracle()


def check_image(path, step, route="source", tolerance=0):
    with Image.open(path) as source:
        check(source.size == SIZE, f"{path.name}: expected {SIZE}")
        image = source.convert("RGBA")
    for tile, x, y in POINTS:
        expected = sample(tile, x, y, step, route)[2]
        actual = image.getpixel((164 + 8 * x, 86 - 8 * y))
        check(max(abs(a - b) for a, b in zip(actual, expected)) <= tolerance,
              f"{path.name} {tile} ({x},{y}): {actual} expected {expected}")
    check(image.getpixel((8, 8)) == COLORS[0], f"{path.name} black background")
    return image


def equal_image(actual, expected, tolerance, name):
    delta = max(channel[1] for channel in ImageChops.difference(actual, expected).getextrema())
    check(delta <= tolerance, f"{name}: maximum channel delta {delta} > {tolerance}")
    return delta


def report_frame(truth):
    layers = {}
    for name, uploads in truth["layers"].items():
        visible, culled = LAYER_VISIBILITY[name]
        layers[name] = {"visible_chunks": visible, "culled_chunks": culled,
                        "uploaded_chunks": len(uploads), "uploaded_bytes": sum(uploads.values()),
                        "uploads": [{"chunk": list(chunk), "bytes": size} for chunk, size in uploads.items()]}
    return {"step": truth["step"], "layers": layers}


def unique_object(pairs):
    result = {}
    for key, value in pairs:
        check(key not in result, f"duplicate JSON key {key!r}")
        result[key] = value
    return result


def check_report_count(record, field, expected, label):
    measured = record.get(field)
    check(type(measured) is int and measured == expected, f"{label}: {field} {measured!r} expected {expected}")


def check_uploads(uploads, known, expected, label, coord_field):
    check(isinstance(uploads, list), f"{label}: missing uploads array")
    actual = {}
    for upload in uploads:
        coord = upload.get(coord_field) if isinstance(upload, dict) else None
        check(isinstance(coord, list) and len(coord) == 2 and all(type(value) is int for value in coord),
              f"{label}: invalid chunk coordinate {coord!r}")
        chunk = tuple(coord)
        check(chunk in known, f"{label}: unknown or culled chunk {chunk}")
        check(chunk not in actual, f"{label}: duplicate upload {chunk}")
        size = upload.get("bytes")
        check(type(size) is int and 0 < size <= CHUNK_BUDGET, f"{label} {chunk}: invalid upload byte budget ({size!r})")
        actual[chunk] = size
    check(actual.keys() == expected.keys(), f"{label}: upload chunks {sorted(actual)} expected {sorted(expected)}")
    check(actual == expected, f"{label}: upload bytes {actual} expected {expected}")
    return actual


def check_flat_frame(record, known, expected, label):
    visible, culled = map(sum, zip(*LAYER_VISIBILITY.values()))
    check_report_count(record, "visible_chunks", visible, label)
    check_report_count(record, "culled_chunks", culled, label)
    uploads = record.get("uploads")
    check(isinstance(uploads, list), f"{label}: missing uploads array")
    by_layer = {name: [] for name in LAYER_VISIBILITY}
    for upload in uploads:
        name = upload.get("layer") if isinstance(upload, dict) else None
        check(isinstance(name, str) and name in by_layer, f"{label}: missing or unknown layer {name!r}")
        by_layer[name].append(upload)
    for name, entries in by_layer.items():
        check_uploads(entries, known[name], expected[name], f"{label}/{name}", "coord")


def check_layered_frame(record, known, expected, label):
    layers = record.get("layers")
    check(isinstance(layers, dict) and layers.keys() == LAYER_VISIBILITY.keys(), f"{label}: missing or unknown layer")
    for name, (visible, culled) in LAYER_VISIBILITY.items():
        where = f"{label}/{name}"
        layer = layers[name]
        check(isinstance(layer, dict), f"{where}: invalid layer record")
        actual = check_uploads(layer.get("uploads"), known[name], expected[name], where, "chunk")
        for field, value in (("visible_chunks", visible), ("culled_chunks", culled),
                             ("uploaded_chunks", len(actual)), ("uploaded_bytes", sum(actual.values()))):
            check_report_count(layer, field, value, where)


def read_report(path, host, frames):
    observed = json.loads(text(path), object_pairs_hook=unique_object)
    check(isinstance(observed, dict), f"{host}: expected report object")
    # Frozen hosts emit a flat frames array. The per-step upload oracle verifies continuity for both layouts.
    flat = observed.keys() == {"frames"}
    if not flat:
        check(observed.get("mode") == "continuous", f"{host}: expected continuous report")
        check(observed.get("host") == host, f"{host}: report host mismatch")
    actual_frames = observed.get("frames")
    check(isinstance(actual_frames, list), f"{host}: missing frames array")
    by_step = {}
    for record in actual_frames:
        step = record.get("step") if isinstance(record, dict) else None
        check(type(step) is int and 0 <= step < len(frames), f"{host}: invalid step {step!r}")
        check(step not in by_step, f"{host}: duplicate step F{step:02}")
        by_step[step] = record
    missing = sorted(set(range(len(frames))) - by_step.keys())
    check(not missing, f"{host}: missing steps {missing}")
    check(list(by_step) == list(range(len(frames))), f"{host}: steps out of order")
    pngs = []
    known = frames[0]["layers"]
    for truth in frames:
        step = truth["step"]
        where = f"{host} F{step:02}"
        record = by_step[step]
        png = f"frames/F{step:02}.png"
        expected = truth["layers"]
        if flat:
            check(record.get("png") == png, f"{where}: png {record.get('png')!r} expected {png!r}")
            check_flat_frame(record, known, expected, where)
        else:
            check_layered_frame(record, known, expected, where)
        pngs.append(path.parent / png)
    return pngs


def compare_reports(editor, player, frames):
    editor_pngs = read_report(editor, "editor", frames)
    player_pngs = read_report(player, "tile_player", frames)
    source = {}
    for step, (editor_png, player_png) in enumerate(zip(editor_pngs, player_pngs)):
        editor_image = check_image(editor_png, step)
        player_image = check_image(player_png, step)
        equal_image(editor_image, player_image, 0, f"Editor/Player F{step:02}")
        if step in CHECKPOINTS:
            source[step] = player_image
    return source


def self_test(output, frames):
    check([missing_frame_tiles(step) for step in FAULT_STEPS] == [
        {"WaveLoop"}, set(), {"BeaconPingPong", "GateOnce", "SparkHash"},
        {"BeaconPingPong", "GateOnce", "SparkHash", "WaveLoop"},
    ], "cold captures should warn only for the broken frames sampled at their requested step")

    def make_host(host):
        directory = output / host
        captures = directory / "frames"
        captures.mkdir(parents=True)
        for truth in frames:
            # Exercise the same PNG decoding and RGBA checks used with captured reports.
            image = Image.new("RGBA", SIZE, COLORS[0])
            for (_, x, y), point in zip(POINTS, truth["points"]):
                image.putpixel((164 + 8 * x, 86 - 8 * y), tuple(point["rgba"]))
            image.save(captures / f"F{truth['step']:02}.png")
        path = directory / "frames.json"
        report = {"host": host, "mode": "continuous", "frames": [report_frame(truth) for truth in frames]}
        path.write_text(json.dumps(report), encoding="utf-8")
        return path, report

    editor, _ = make_host("editor")
    player, valid = make_host("tile_player")
    compare_reports(editor, player, frames)

    def reject(name, expected):
        try:
            compare_reports(editor, player, frames)
        except VerificationError as error:
            check(expected in str(error), f"{name}: unexpected failure: {error}")
        else:
            raise VerificationError(f"{name}: invalid evidence accepted")
        return name

    mutations = [
        ("missing-step", lambda report, layer: report["frames"].pop(12), "missing steps [12]"),
        ("duplicate-step", lambda report, layer: report["frames"].insert(12, report["frames"][12]), "duplicate step F12"),
        ("unknown-layer", lambda report, layer: report["frames"][0]["layers"].update(Unknown=layer), "unknown layer"),
        ("unknown-chunk", lambda report, layer: layer["uploads"][0].update(chunk=[99, 99]), "unknown or culled chunk"),
        ("culled-chunk", lambda report, layer: layer["uploads"][0].update(chunk=[20, 0]), "unknown or culled chunk"),
        ("duplicate-chunk", lambda report, layer: layer["uploads"].append(layer["uploads"][0]), "duplicate upload"),
        ("over-budget", lambda report, layer: layer["uploads"][0].update(bytes=CHUNK_BUDGET + 1), "upload byte budget"),
        ("cold-mode", lambda report, layer: report.update(mode="cold"), "expected continuous report"),
        ("count-only", lambda report, layer: layer.pop("uploads"), "missing uploads array"),
        ("cold-mislabeled", lambda report, layer: report["frames"][1].update(layers=report["frames"][0]["layers"]), "upload chunks"),
        ("wrong-count", lambda report, layer: layer.update(uploaded_chunks=7), "uploaded_chunks 7 expected 8"),
        ("wrong-byte-total", lambda report, layer: layer.update(uploaded_bytes=1), "uploaded_bytes 1 expected"),
    ]
    passed = []
    for name, mutate, expected in mutations:
        bad = deepcopy(valid)
        mutate(bad, bad["frames"][0]["layers"]["AnimLayer"])
        player.write_text(json.dumps(bad), encoding="utf-8")
        passed.append(reject(name, expected))

    player.write_text(json.dumps(valid), encoding="utf-8")
    image_path = player.parent / "frames/F25.png"
    with Image.open(image_path) as original:
        image = original.copy()
    image.putpixel((164, 70), (0, 0, 254, 255))
    image.save(image_path)
    passed.append(reject("pixel-over-tolerance", "BeaconPingPong (0,2)"))
    image.putpixel((164, 70), COLORS[3])
    image.putpixel((0, 0), (0, 0, 0, 254))
    image.save(image_path)
    passed.append(reject("off-probe-rgba", "maximum channel delta 1 > 0"))
    # Leave a clean pair for independent command-line replay.
    image.putpixel((0, 0), COLORS[0])
    image.save(image_path)
    return f"61 paired steps passed; {len(passed)} rejections: {', '.join(passed)}"


class Run:
    def __init__(self, repo, output, binaries, candidate, timeout):
        self.repo, self.output, self.bins, self.timeout = repo, output, binaries, timeout
        self.checks = {}
        self.receipt = {"candidate": candidate, "binaries": {}, "commands": [],
                        "desktop": {f"DESK-AT-{i:02}": "not-run" for i in range(1, 5)}}

    def note(self, name, status, detail=""):
        self.checks[name] = {"check": name, "status": status, "detail": detail}

    def attempt(self, name, body):
        try:
            detail = body()
            self.note(name, "passed", detail if isinstance(detail, str) else "")
        except (VerificationError, OSError, ValueError, subprocess.SubprocessError) as error:
            self.note(name, "failed", str(error))

    def command(self, name, args, png=None):
        log = self.output / f"{name}.log"
        log.parent.mkdir(parents=True, exist_ok=True)
        with log.open("wb") as stream:
            try:
                result = subprocess.run([str(arg) for arg in args], cwd=self.repo, stdout=stream,
                                        stderr=subprocess.STDOUT, timeout=self.timeout)
                code = result.returncode
            except subprocess.TimeoutExpired:
                code = None
        entry = {"name": name, "returncode": code, "log": log.relative_to(self.output).as_posix()}
        if png is not None:
            entry.update(output=png.relative_to(self.output).as_posix(), output_exists=png.is_file())
            if png.is_file():
                entry["output_sha256"] = sha256(png)
        self.receipt["commands"].append(entry)
        return code, log.read_text(encoding="utf-8", errors="replace")

    def success(self, name, args):
        code, log = self.command(name, args)
        check(code == 0, f"{name}: exit {code}, see {name}.log")
        return log

    def editor(self, directory, project=None, route=None):
        args = [self.bins["me-editor"], "--nographics", "--verify-animated-tiles", directory]
        if project:
            args += ["--animated-tiles-project", project, route]
        code, _ = self.command(f"editor-{directory.name}", args)
        report = directory / "editor-cases.json"
        if report.is_file():
            for case in json.loads(text(report))["cases"]:
                if not project:
                    self.note(case["check"], case["status"], case["detail"])
        else:
            self.receipt.setdefault("blockers", []).append(f"Editor {directory.name} produced no case report (exit {code})")
        if code != 0 and report.is_file():
            self.receipt.setdefault("blockers", []).append(f"Editor {directory.name} exited {code}; see editor-{directory.name}.log")
        return code == 0 and report.is_file()

    def player(self, name, project, step, *, scene=SCENE, expect_output=True):
        output = self.output / f"{name}.png"
        args = [self.bins["me-player"], "--project", project, "--scene", scene, "--width", 320,
                "--height", 180, "--frames", step, "--headless-capture", output]
        code, log = self.command(name, args, output)
        check(code is not None and (code == 0) == expect_output and output.is_file() == expect_output,
              f"{name}: Player exit {code}, output={output.is_file()} (expected {expect_output})")
        if expect_output:
            match = re.search(r"Tilemap submission: visible=(\d+) culled=(\d+) uploaded=(\d+)", log)
            check(match, f"{name}: missing cold submission statistics")
            self.receipt["commands"][-1]["cold_chunks"] = dict(zip(("visible", "culled", "uploaded"), map(int, match.groups())))
        return output, log

    def finish(self, forced_failure=False):
        cases = {}
        for case, required in CASE_CHECKS.items():
            items = [self.checks.get(name, {"check": name, "status": "not-run", "detail": ""}) for name in required]
            status = "failed" if any(item["status"] == "failed" for item in items) else (
                "passed" if all(item["status"] == "passed" for item in items) else "not-run")
            cases[case] = {"status": status, "checks": items}
        mode = self.receipt.get("mode", "acceptance")
        required = {"fixture-only": ["fixture"], "self-test": ["fixture", "reconciliation-self-test"],
                    "reports-only": ["fixture", "dual-source"]}.get(mode)
        results = {name: self.checks.get(name, {"status": "not-run"}) for name in required} if required else cases
        ok = not forced_failure and all(item["status"] == "passed" for item in results.values())
        self.receipt.update(result="passed" if ok else "failed", cases=cases, checks=self.checks)
        (self.output / "summary.json").write_text(json.dumps(self.receipt, ensure_ascii=False, separators=(",", ":")) + "\n", encoding="utf-8")
        print(" ".join(f"{name}={item['status']}" for name, item in results.items()))
        for detail in self.receipt.get("blockers", []):
            print(detail, file=sys.stderr)
        for item in self.checks.values():
            if item["status"] == "failed":
                print(f"{item['check']}: {item['detail']}", file=sys.stderr)
        print(f"Evidence {self.output / 'summary.json'}")
        return 0 if ok else 1


def baseline_checks(run, frames):
    def legacy_static():
        editor = run.output / "legacy-editor"
        run.success("legacy-editor", [run.bins["me-editor"], "--nographics", "--verify-tilemap-editor", editor])
        project = editor / "project"
        points = {(28, 86): (0, 0, 255), (36, 86): (255, 0, 0), (156, 86): (0, 0, 255),
                  (164, 86): (0, 255, 0), (284, 86): (255, 0, 0), (292, 86): (255, 0, 0),
                  (28, 94): (255, 0, 0), (164, 94): (255, 0, 0), (284, 94): (255, 0, 0), (292, 94): (0, 0, 0)}
        before, _ = run.player("legacy-player-f00", project, 0, scene=LEGACY / "scenes/Main.mscene.ron")
        after, _ = run.player("legacy-player-f60", project, 60, scene=LEGACY / "scenes/Main.mscene.ron")
        with Image.open(before) as first, Image.open(after) as last:
            check(first.size == SIZE and last.size == SIZE, "legacy capture dimensions")
            check(all(first.getpixel(point)[:3] == color for point, color in points.items()), "legacy static sample regression")
            equal_image(first.convert("RGBA"), last.convert("RGBA"), 0, "legacy F00 / F60")
        return "existing Editor rectangular suite and 10 static pixel checks at F00/F60"

    run.attempt("legacy-static", legacy_static)
    editor = run.output / "editor"
    project = editor / "project"
    if not project.is_dir():
        run.receipt.setdefault("blockers", []).append("Editor did not create the source project")
        return

    player = run.output / "tile_player"
    player_report = player / "frames.json"

    def player_continuous():
        run.success("player-continuous", [run.bins["me-player"], "--project", project, "--scene", SCENE,
                    "--width", 320, "--height", 180, "--frames", 60,
                    "--nographics", "--out", player, "--animated-tiles-report", player])
        check(player_report.is_file(), "tile_player did not produce frames.json")
        return "single headless process from F00 through F60"

    run.attempt("player-continuous", player_continuous)
    source = {}
    if run.checks["player-continuous"]["status"] == "passed":
        run.attempt("dual-source", lambda: reconcile(run, editor / "frames.json", player_report, frames, source))
    fault_checks(run, editor)
    if source:
        atlas_checks(run, project, source)


def reconcile(run, editor, player, frames, source):
    source.update(compare_reports(editor, player, frames))
    run.receipt["continuous_reports"] = {host: {"path": str(path), "sha256": sha256(path)}
                                         for host, path in [("editor", editor), ("tile_player", player)]}
    return "61 frames per host; exact two-layer upload sets and bytes; maximum full RGBA delta 0"


def fault_checks(run, editor):
    def missing_frame():
        project = editor / "missing-frame/project"
        for step in FAULT_STEPS:
            path, log = run.player(f"player-missing-frame-F{step:02}", project, step)
            warnings = [line for line in log.splitlines() if "TileAnimationFrameFallback" in line]
            expected = missing_frame_tiles(step)
            check(len(warnings) == len(expected) and all(
                sum(f"/Tiles/{tile}.tile.ron " in line and " frame #2 " in line for line in warnings) == 1
                for tile in expected
            ), f"F{step:02}: expected one warning for each sampled broken frame in {sorted(expected)}")
            actual = check_image(path, step, "missing-frame")
            equal_image(actual, check_image(editor / f"missing-frame-F{step:02}.png", step, "missing-frame"), 0, f"missing-frame F{step:02}")
        return "four fallback captures; one warning per affected tile/frame in each Player process"

    def missing_base():
        _, log = run.player("player-missing-base-F00", editor / "missing-base/project", 0, expect_output=False)
        check(re.search(r"Tilemap preflight failed", log, re.IGNORECASE) and re.search(r"cell\s*\(-?\d+,\s*-?\d+\)", log),
              "expected Tilemap preflight cause and first cell coordinate")
        check(re.search(r"[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}", log, re.IGNORECASE)
              and re.search(r"slice[^\n]*\b1\b", log, re.IGNORECASE), "expected Tile GUID and missing base slice diagnostic")
        return "Player nonzero exit, no output; preflight identifies Tile, slice and cell"

    for name, path, body in [
        ("dual-missing-frame", "missing-frame/project", missing_frame),
        ("player-missing-base", "missing-base/project", missing_base),
    ]:
        if (editor / path).is_dir():
            run.attempt(name, body)


def atlas_checks(run, project, source):
    asset_root = project / PACK
    initial = {p.relative_to(project): sha256(p) for p in asset_root.rglob("*") if p.is_file()}
    cache = project / ATLAS_CACHE

    def route(name, route_project):
        directory = run.output / name
        check(run.editor(directory, route_project, name), f"Editor {name} route failed")
        maximum = 0
        for step in CHECKPOINTS:
            path, log = run.player(f"player-{name}-F{step:02}", route_project, step)
            mode = "fallback" if name == "fallback" else "atlas"
            check(re.search(rf"Tilemap Player sprite:.*\bmode={mode}\b", log), f"Player sampling mode {mode} at F{step:02}")
            for capture in [path, directory / f"{name}-F{step:02}.png"]:
                actual = check_image(capture, step, tolerance=1)
                maximum = max(maximum, equal_image(actual, source[step], 1, f"{capture.name} vs source"))
        return f"four both-host checkpoints; maximum RGBA delta {maximum}"

    run.attempt("atlas", lambda: bake_initial(run, project, cache, route))
    catalog = cache / "catalog.ron"
    pages = sorted(cache.rglob("page-*.mcook"))
    if catalog.is_file() and len(pages) == 1:
        original_page = pages[0]
        run.receipt["first_page_sha256"] = sha256(original_page)
        def rebake():
            atlas = project / ATLAS
            original = atlas.read_bytes()
            check(original.count(b"padding_px: 2,") == 1, "initial padding field")
            atlas.write_bytes(original.replace(b"padding_px: 2,", b"padding_px: 8,"))
            try:
                run.success("cook-padding-8", [run.bins["me-cli"], "cook", project])
                new_pages = set(cache.rglob("page-*.mcook")) - {original_page}
                check(len(new_pages) == 1, "rebake did not publish exactly one new page")
                new = new_pages.pop()
                run.receipt["rebaked_page_sha256"] = sha256(new)
                check(run.receipt["rebaked_page_sha256"] != run.receipt["first_page_sha256"], "padding did not change atlas page bytes")
                return route("rebake", project)
            finally:
                atlas.write_bytes(original)

        def fallback():
            isolated = run.output / "missing-page" / "project"
            shutil.copytree(project / "assets", isolated / "assets")
            shutil.copytree(cache, isolated / ATLAS_CACHE)
            dead_pages = list((isolated / ATLAS_CACHE).rglob("page-*.mcook"))
            check(dead_pages, "missing published pages to remove")
            for page in dead_pages:
                page.unlink()
            check((isolated / ATLAS_CACHE / "catalog.ron").is_file(), "fallback lost catalog")
            return route("fallback", isolated)

        # Preserve the descriptor/cooked-catalog match for the missing-page experiment.
        run.attempt("fallback", fallback)
        run.attempt("rebake", rebake)

    def unchanged():
        actual = {p.relative_to(project): sha256(p) for p in asset_root.rglob("*") if p.is_file()}
        check(actual == initial, "baking or capturing modified authored assets or sidecars")
        return f"{len(actual)} byte-identical author files"
    run.attempt("author-assets", unchanged)


def bake_initial(run, project, cache, route):
    run.success("cook-padding-2", [run.bins["me-cli"], "cook", project])
    check((cache / "catalog.ron").is_file() and len(list(cache.rglob("page-*.mcook"))) == 1, "expected one cooked atlas page")
    return route("atlas", project)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo", type=Path, default=Path(__file__).resolve().parents[1])
    parser.add_argument("--binary-dir", type=Path, help="Directory containing fixed Editor, CLI and Player executables")
    parser.add_argument("--candidate", help="Expected integration checkout Git SHA or prefix")
    parser.add_argument("--evidence-root", type=Path, help=f"Directory under {EVIDENCE.as_posix()}")
    modes = parser.add_mutually_exclusive_group()
    modes.add_argument("--fixture-only", action="store_true", help="Validate authored assets and calculate the independent oracle")
    modes.add_argument("--self-test", action="store_true", help="Exercise positive and negative reconciliation examples")
    modes.add_argument("--editor-report", type=Path, help="Reconcile existing Editor frames.json with --player-report")
    parser.add_argument("--player-report", type=Path, help="Existing tile_player frames.json")
    parser.add_argument("--timeout", type=int, default=240, help="Per-process timeout in seconds")
    args = parser.parse_args()
    if bool(args.editor_report) != bool(args.player_report):
        parser.error("--editor-report and --player-report must be supplied together")
    if not (args.fixture_only or args.self_test or args.editor_report or args.binary_dir):
        parser.error("runtime verification requires --binary-dir")
    repo = args.repo.resolve()
    evidence = (args.evidence_root or repo / EVIDENCE).resolve()
    if not any(path.parts[-len(EVIDENCE.parts):] == EVIDENCE.parts for path in (evidence, *evidence.parents)):
        parser.error(f"--evidence-root must be under {EVIDENCE.as_posix()}")
    if os.name == "nt" and not str(evidence).startswith("\\\\?\\"):
        path = str(evidence)
        evidence = Path("\\\\?\\UNC\\" + path[2:] if path.startswith("\\\\") else "\\\\?\\" + path)
    output = evidence / f"acceptance-{uuid4().hex[:12]}"
    output.mkdir(parents=True)
    run = Run(repo, output, {}, None, args.timeout)
    try:
        frames = verify_fixture(repo)
        run.note("fixture", "passed", "nine fixed asset/sidecar pairs, 61 steps, hash phases 34/0, F05/F10/F30 uploads 3/6/4")
        oracle_frames = [dict(report_frame(truth), points=truth["points"]) for truth in frames]
        (output / "oracle.json").write_text(json.dumps(oracle_frames, separators=(",", ":")) + "\n", encoding="utf-8")
        if args.fixture_only:
            run.receipt["mode"] = "fixture-only"
            return run.finish()
        if args.self_test:
            run.receipt["mode"] = "self-test"
            run.attempt("reconciliation-self-test", lambda: self_test(output, frames))
            return run.finish()
        if args.editor_report:
            run.receipt["mode"] = "reports-only"
            run.attempt("dual-source", lambda: reconcile(run, args.editor_report.resolve(), args.player_report.resolve(), frames, {}))
            return run.finish()
        candidate = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=repo, text=True).strip()
        run.receipt["candidate"] = candidate
        check(not args.candidate or (re.fullmatch(r"[0-9A-Fa-f]{7,40}", args.candidate)
              and candidate.startswith(args.candidate.lower())), "candidate checkout SHA differs")
        changes = subprocess.check_output(["git", "status", "--porcelain", "--untracked-files=no"], cwd=repo, text=True)
        check(not changes.strip(), "runtime evidence requires a committed integration checkout")
        suffix = ".exe" if os.name == "nt" else ""
        run.bins = {name: args.binary_dir.resolve() / (name + suffix) for name in ("me-editor", "me-cli", "me-player")}
        for name, path in run.bins.items():
            run.receipt["binaries"][name] = {"path": str(path), "sha256": sha256(path)}
        run.attempt("check-arch", lambda: run.success("check-arch", [sys.executable, repo / "scripts/check-arch.py"]) and "")
        npm = shutil.which("npm.cmd" if os.name == "nt" else "npm")
        if npm:
            run.attempt("check-asset-meta", lambda: run.success("check-asset-meta", [npm, "run", "check:asset-meta"]) and "")
        editor_ok = run.editor(output / "editor")
        baseline_checks(run, frames)
        check(all(sha256(path) == run.receipt["binaries"][name]["sha256"] for name, path in run.bins.items()),
              "fixed candidate executable changed during acceptance")
        check(subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=repo, text=True).strip() == candidate,
              "candidate checkout changed during acceptance")
        return run.finish(forced_failure=not editor_ok)
    except (VerificationError, OSError, ValueError, subprocess.SubprocessError) as error:
        if "fixture" not in run.checks:
            run.note("fixture", "failed", str(error))
        run.receipt.setdefault("blockers", []).append(str(error))
        return run.finish(forced_failure=True)


if __name__ == "__main__":
    sys.exit(main())
