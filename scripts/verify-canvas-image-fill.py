#!/usr/bin/env python3
"""Verify the Canvas Image Fill fixture with one Debug Editor/Player/CLI candidate."""
import argparse
from contextlib import contextmanager
import hashlib
from itertools import combinations
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
from uuid import UUID

from PIL import Image, ImageChops

import canvas_image_fill_matrix as matrix


ROOT = Path(__file__).resolve().parents[1]
PACK = Path("assets/canvas-image-fill")
GAUGE = PACK / "textures/quad_gauge.png"
NEIGHBOR = PACK / "textures/neighbor_magenta.png"
ATLAS = PACK / "fill_test.spriteatlas.ron"
SCENE = PACK / "scenes/canvas_image_fill_matrix.mscene.ron"
EVENTS = PACK / "repros/fill_click_events.ron"
MATRIX_EVENTS = PACK / matrix.MATRIX_REPLAY
OUTPUT = ROOT / "tmp/docs-artifacts/testing-batches/canvas-image-fill"
CACHE = Path("Library/Cache/sprite-atlas")
SIZE = (1280, 720)

BG = (17, 24, 39, 255)
RED, GREEN, BLUE, YELLOW = (239, 68, 68, 255), (34, 197, 94, 255), (59, 130, 246, 255), (234, 179, 8, 255)
MAGENTA, UNDER = (255, 0, 255, 255), (40, 55, 80, 255)
# The first 60 samples are the approved §4.3 points. Additional cases are kept distinct.
PROBES = {
    "CIFU-06": {
        (880, 56): GREEN, (880, 120): BLUE, (816, 56): BG, (584, 216): RED, (648, 216): BG,
        (968, 56): RED, (1032, 56): GREEN, (968, 120): BG, (736, 280): YELLOW, (736, 216): BG,
        (1096, 200): RED, (1116, 200): GREEN, (1132, 200): BG,
    },
    "CIFU-07": {
        (88, 88): BG, (56, 56): BG, (120, 56): BG,
        (272, 56): GREEN, (208, 56): BG, (272, 120): BG, (208, 120): BG,
        (424, 56): GREEN, (424, 120): BLUE, (360, 56): BG, (360, 120): BG,
        (512, 56): RED, (576, 56): GREEN, (576, 120): BLUE, (512, 120): YELLOW,
        (664, 56): RED, (728, 56): BG, (664, 120): BG, (888, 216): RED, (952, 216): BG,
        (256, 220): GREEN, (256, 228): BG, (256, 256): BG,
        (420, 222): GREEN, (396, 226): BG, (504, 252): BLUE, (480, 256): BG,
    },
    "CIFU-08": {
        (1215, 56): GREEN, (1215, 148): BLUE, (1186, 120): BLUE, (1180, 124): BG, (1120, 376): MAGENTA,
    },
    "CIFU-09": {
        (56, 376): RED, (120, 376): BG, (56, 440): BG, (120, 440): BG,
        (208, 440): YELLOW, (208, 376): BG, (272, 376): BG, (272, 440): BG,
        (392, 408): BG, (512, 376): UNDER, (576, 376): GREEN,
        (816, 376): RED, (880, 440): BLUE, (948, 360): RED, (1024, 360): GREEN,
    },
}
EXTRA = {
    "CIFU-06": {
        (240, 536): BG, (344, 536): RED, (344, 600): YELLOW, (376, 536): BG,
        (512, 536): RED, (576, 536): GREEN, (512, 600): YELLOW, (576, 600): BLUE,
    },
    "CIFU-08": {(1214, 82): GREEN, (1215, 110): BLUE, (1214, 142): BLUE},
    "CIFU-09": {
        (56, 536): RED, (120, 536): BG, (56, 600): BG, (120, 600): BG,
        (72, 686): YELLOW, (104, 656): GREEN, (40, 686): BG, (132, 656): BG, (104, 706): BG,
    },
}
TARGETS = (
    "Btn_ZeroFill_Cooldown", "Btn_Under_PassThrough", "Btn_Under_Blocked", "Btn_LegacySimple", "Btn_LegacySliced",
)
# F6 clicks the empty half, F7 the visible half, and F8 the Blocker's empty half.
CLICKS = ((392, 408), (330, 346), (454, 346), (330, 470), (454, 470),
          (512, 376), (576, 376), (664, 376), (816, 376), (1024, 360))
ASSETS = {
    GAUGE: "Sprite", NEIGHBOR: "Sprite", ATLAS: "SpriteAtlas", SCENE: "Scene", EVENTS: "Raw", MATRIX_EVENTS: "Raw",
}
IDS = {path: (16 * i, 65, 110, 118, 97, 115, 68, i, 128, 102, 105, 108, 108, 0, 0, i)
       for i, path in enumerate(ASSETS, 1)}
WATERLINES = ("crates/me-editor/src/controls.rs", "crates/me-editor/src/scene_ops.rs",
              "crates/me-scene/src/transaction.rs", "crates/me-render/src/textures.rs", "crates/me-gpu/src/ordered_quad.wgsl")
ANSI = re.compile(r"\x1b\[[0-9;]*m")
FALLBACK = re.compile(r"(?:using source sprites?|SourceFallback)", re.IGNORECASE)
SOURCE_REGIONS = {(GAUGE, 1): (0, 0, 64, 64), (GAUGE, 2): (8, 8, 32, 32), (NEIGHBOR, 0): (0, 0, 64, 64)}
ATLAS_GUID = str(UUID(bytes=bytes(IDS[ATLAS])))


def require(condition, message):
    if not condition:
        raise ValueError(message)


def read(path):
    return path.read_text(encoding="utf-8-sig")


def long_path(path):
    path = path.resolve()
    value = str(path)
    if os.name != "nt" or value.startswith("\\\\?\\"):
        return path
    return Path("\\\\?\\UNC\\" + value[2:] if value.startswith("\\\\") else "\\\\?\\" + value)


def sidecar(path):
    return path.with_name(path.name + ".meta")


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def open_png(path, size):
    with Image.open(path) as image:
        require(image.format == "PNG" and image.mode == "RGBA" and image.size == size,
                f"{path.name}: expected {size} RGBA PNG, got {image.size} {image.mode} {image.format}")
        return image.copy()


def guid_token(guid):
    return r"\(\(\s*" + r"\s*,\s*".join(map(str, guid)) + r"\s*,?\s*\)\)"


def compact(text):
    return re.sub(r"\s+", "", text)


def without_offset_slice(text):
    result, count = re.subn(r'(?m)^[ \t]*\(id:\s*2,\s*name:\s*"Offset",[^\n]*\),[ \t]*(?:\r?\n|$)', "", text)
    require(count == 1, "slice injection expected exactly one Offset #2 entry")
    return result


def click_counts(frame):
    return (min(frame, 5), min(max(frame - 5, 0), 2), 0, int(frame >= 9), int(frame >= 10))


def validate_events(text):
    states = re.split(r'\bid:\s*"F(\d+)"', text)
    require(len(states) == 21 and states[1::2] == list(map(str, range(1, 11))), "expected exactly checkpoints F1..F10")
    inputs = re.findall(r'\binput:\s*"([^"]*)"', text)
    require(len(inputs) == len(CLICKS), "expected ten input frames")
    for i, (actions, (x, y)) in enumerate(zip(inputs, CLICKS), 1):
        require(compact(actions) == f"[Press({x},{y}),Release({x},{y})]", f"F{i} must click ({x},{y})")
    for i, assertions in enumerate(states[2::2], 1):
        observed = re.search(r"clicks:\s*\[([^\]]*)\]", assertions)
        require(observed is not None, f"F{i} needs a click-count checkpoint")
        pairs = re.findall(r'\(\s*"([^"]+)"\s*,\s*(\d+)\s*\)', observed[1])
        require(len(pairs) == 5 and {name: int(n) for name, n in pairs} == dict(zip(TARGETS, click_counts(i))),
                f"F{i} checkpoint doesn't assert the five approved cumulative counts")
    require('rects:[("Btn_ZeroFill_Cooldown",(328,344,128,128))]' in compact(states[2]),
            "F1 must also assert the zero-fill button's complete rectangle")


def fixture():
    expected = {ROOT / member for path in ASSETS for member in (path, sidecar(path))}
    require({file for file in (ROOT / PACK).rglob("*") if file.is_file()} == expected, "fixture must contain the six paired assets")
    for path, importer in ASSETS.items():
        meta = read(ROOT / sidecar(path))
        require(not (ROOT / path).is_symlink() and not (ROOT / sidecar(path)).is_symlink(), f"fixture must be local: {path}")
        require(re.search(r"\bschema_version:\s*2\b", meta) and re.search(rf"\bimporter:\s*{importer}\b", meta)
                and re.search(r"\bguid:\s*" + guid_token(IDS[path]), meta), f"incorrect sidecar identity: {path.name}")
    for path, pixels in (
        (GAUGE, ([RED] * 32 + [GREEN] * 32) * 32 + ([YELLOW] * 32 + [BLUE] * 32) * 32),
        (NEIGHBOR, [MAGENTA] * 4096),
    ):
        require(open_png(ROOT / path, (64, 64)).tobytes() == bytes(c for color in pixels for c in color), f"{path.name}: changed texels")
    meta = read(ROOT / sidecar(GAUGE))
    for value in ("mode:Multiple", "filter_mode:Linear", "srgb:true", "rect_px:(0,0,64,64)",
                  "rect_px:(8,8,32,32)", "border:Some((20.0,4.0,4.0,20.0))"):
        require(value in compact(meta), f"quad_gauge sidecar missing {value}")
    require("id:2" not in compact(without_offset_slice(meta)), "offset slice must be individually removable")
    atlas = read(ROOT / ATLAS)
    require("padding_px:2" in compact(atlas) and "max_page_size:2048" in compact(atlas)
            and atlas.count("Sprite(") == 3, "invalid authored atlas")
    validate_events(read(ROOT / EVENTS))
    require(read(ROOT / MATRIX_EVENTS) == matrix.replay(), "supplementary replay differs from its 112 expected cases")
    require(sum(map(len, PROBES.values())) == 60, "the approved 60 probe points changed")
    return {str(path.relative_to(ROOT)): digest(path) for path in sorted(expected)}


def delta(actual, expected):
    return max(abs(a - b) for a, b in zip(actual, expected))


def probe(image, points, limit=2):
    errors = []
    maximum = 0
    for point, expected in points.items():
        actual = image.getpixel(point)
        difference = delta(actual, expected)
        maximum = max(maximum, difference)
        if difference > limit:
            errors.append((point, actual, expected))
    require(not errors, f"{len(errors)}/{len(points)} probes exceed {limit}; first {errors[:3]}")
    return maximum


def compare(first, second):
    ranges = ImageChops.difference(first, second).getextrema()
    maximum = max(hi for _, hi in ranges)
    if maximum > 1:
        changed = sum(delta(a, b) > 1 for a, b in zip(first.getdata(), second.getdata()))
        raise ValueError(f"{changed} pixels differ by >1; RGBA maxima {[hi for _, hi in ranges]}")
    return maximum


def no_bleed(image):
    # No reference magenta lies inside this panel. Sweep the whole panel as well as its rightmost texels.
    count = sum(r >= 180 and b >= 180 and g <= 45 for r, g, b, _ in image.crop((1088, 24, 1216, 152)).getdata())
    require(count == 0, f"P08 contains {count} near-magenta pixels")


def checkerboard(image, origin, size, visible):
    # Two same-parity anchors independently validate the light/dark colors before validating
    # the 8x8 phase in full-image coordinates. Avoid the deliberately dashed frame at the border.
    ox, oy = origin
    cell_x, cell_y = size[0] // 8, size[1] // 8
    marks = {0: [], 1: []}
    for row in range(8):
        for col in range(8):
            x = ox + col * cell_x + cell_x // 2 - 2
            y = oy + row * cell_y + cell_y // 2
            if visible(x, y):
                marks[(row + col) % 2].append(image.getpixel((x, y)))
            else:
                probe(image, {(x, y): BG})
    for index, pixels in marks.items():
        require(pixels, f"checkerboard at {origin} parity {index} has no visible cell")
        first = pixels[0]
        r, g, b, a = first
        require(g <= 26 and a >= 253 and (min(r, b) >= 210 if index == 0 else 30 <= min(r, b) <= 100)
                and abs(r - b) <= 10 and all(delta(color, first) <= 2 for color in pixels),
                f"checkerboard at {origin} parity {index}: bad phase or color {first}")
    return sum(map(len, marks.values()))


def validate_checkpoint_log(log, prefix="F", count=10):
    observed = re.findall(rf"^Canvas checkpoint ({prefix}\d+) PASS\s*$", log, re.MULTILINE)
    expected = [f"{prefix}{i}" for i in range(1, count + 1)]
    require(observed == expected, f"Player reported {len(observed)}/{count} {prefix} checkpoints in the required order")


def atlas_state(project, padding):
    catalog = read(project / CACHE / "catalog.ron")
    entries = re.findall(r'\bgeneration:\s*"([\w-]+)"', catalog)
    require(len(entries) == 1, f"pad={padding}: expected one published atlas generation")
    generation = entries[0]
    directory = project / CACHE / "generations" / generation
    manifest = read(directory / "manifest.ron")
    key = re.search(r'\bcontent_key:\s*"([0-9a-f]+)"', manifest)
    require(key and key[1] in generation, f"pad={padding}: invalid published content key")
    pages = re.findall(r"\bpage_index:\s*(\d+),\s*width:\s*(\d+),\s*height:\s*(\d+),\s*srgb:\s*(true|false)", manifest)
    regions = {}
    for path, slice_id in ((GAUGE, 1), (NEIGHBOR, 0), (GAUGE, 2)):
        match = re.search(r"\bkey:\s*\(guid:\s*" + guid_token(IDS[path]) +
                          rf",\s*slice_id:\s*{slice_id}\),\s*page_index:\s*0,\s*content_rect_px:\s*\((\d+),\s*(\d+),\s*(\d+),\s*(\d+)\)",
                          manifest)
        require(match, f"pad={padding}: missing {path.name} slice {slice_id} on page 0")
        regions[f"{path.name}:{slice_id}"] = tuple(map(int, match.groups()))
    require(len(pages) == 1 and pages[0][0] == "0" and pages[0][-1] == "true",
            f"pad={padding}: expected a single sRGB page, got {pages}")
    dimensions = tuple(map(int, pages[0][1:3]))
    gauge = regions[f"{GAUGE.name}:1"]
    neighbor = regions[f"{NEIGHBOR.name}:0"]
    offset = regions[f"{GAUGE.name}:2"]
    require(gauge[2:] == neighbor[2:] == (64, 64) and offset[2:] == (32, 32), f"pad={padding}: changed region sizes")
    # Etagere can place the offset slice on a different shelf. The visible P08 right edge
    # must face the contrasting neighbor at the first legal pixel after both extrusions.
    require(gauge[1] == neighbor[1] and neighbor[0] == gauge[0] + gauge[2] + 2 * padding,
            f"pad={padding}: gauge right edge lacks an adjacent magenta source: {regions}")
    require(all(padding <= x and padding <= y and x + w + padding <= dimensions[0]
                and y + h + padding <= dimensions[1] for x, y, w, h in regions.values()),
            f"pad={padding}: a region lacks full extrusion within the page: {regions}")
    page = directory / "page-00.mcook"
    require(page.is_file() and page.stat().st_size > 0, f"pad={padding}: missing or empty page 0")
    return page, dict(generation=generation, content_key=key[1], dimensions=dimensions, regions=regions, sha256=digest(page))


def verify_binding_log(log, mode, manifest):
    packed = mode in ("S1", "S2")
    require(not packed or manifest, f"{mode}: atlas publication evidence is required")
    samples = {}
    for line in log.splitlines():
        match = re.search(r"Sprite (atlas|source) binding.*?source_guid=([0-9a-f-]+)\s+slice=(\d+).*?rect=\[([\d, ]+)\]", line)
        if match:
            kind, guid, slice_id, rectangle = match.groups()
            samples.setdefault((guid, int(slice_id)), []).append((kind, tuple(map(int, rectangle.split(","))), line))
    for (path, slice_id), source_rect in SOURCE_REGIONS.items():
        key = f"{path.name}:{slice_id}"
        observed = samples.get((str(UUID(bytes=bytes(IDS[path]))), slice_id), [])
        rect = manifest["regions"].get(key) if packed else source_rect
        sampling = "atlas" if packed else "source"
        require(observed and all(kind == sampling and region == rect for kind, region, _ in observed),
                f"{mode}: {key} must bind {sampling} {rect}, got {[(kind, region) for kind, region, _ in observed][:6]}")
        if packed:
            require(all(f"atlas={ATLAS_GUID} page=0" in line for _, _, line in observed),
                    f"{mode}: {key} must bind the fixture atlas page 0")
    if mode == "S3":
        generation = manifest.get("generation") if manifest else None
        require(generation and re.search(r"generation " + re.escape(generation) + r" page 0:.*Using source Sprite", log),
                "S3 must report source fallback for the S2 generation and page 0")
    else:
        require(not FALLBACK.search(log), f"{mode} unexpectedly reported atlas fallback")


class Report:
    def __init__(self):
        self.commands = []
        self.evidence = {}
        self.failures = []
        self.binaries = {}
        self.cases = {f"CIFU-{i:02}": dict(checks=[], pending=[]) for i in range(1, 13)}

    def result(self, case, status, summary, commands=()):
        message = dict(summary=summary, commands=list(commands))
        if status == "PENDING":
            self.cases[case]["pending"].append(message)
        else:
            self.cases[case]["checks"].append(dict(status=status, **message))
            if status == "FAIL":
                self.failures.append(f"{case} {summary}")

    @contextmanager
    def check(self, case, summary, commands=()):
        try:
            yield
        except (OSError, ValueError, subprocess.SubprocessError) as error:
            self.result(case, "FAIL", f"{summary}: {error}", commands)
        else:
            self.result(case, "PASS", summary, commands)

    def command(self, label, *argv):
        argv = [str(item) for item in argv]
        entry = dict(id=label, argv=argv, exit_code=None)
        self.commands.append(entry)
        result = subprocess.run(argv, cwd=ROOT, env={**os.environ, "RUST_LOG": "warn,me_render::sprite_assets=debug"}, stdout=subprocess.PIPE,
                                stderr=subprocess.STDOUT, encoding="utf-8", errors="replace", timeout=180, check=False)
        entry["exit_code"] = result.returncode
        log = ANSI.sub("", result.stdout)
        if result.returncode:
            entry["tail"] = [line[:350] for line in log.splitlines()[-5:]]
        return result.returncode, log

    def run(self, label, *argv):
        code, log = self.command(label, *argv)
        require(code == 0, f"{label} exited {code}: {' | '.join(log.splitlines()[-3:])[-500:]}")
        return log

    def editor_results(self, log):
        passed = set()
        for case, status, summary in re.findall(r"^(CIFU-\d{2}) (PASS|FAIL|PENDING) (.+)$", log, re.MULTILINE):
            require(case in self.cases, f"Editor emitted unknown case {case}")
            if status == "PASS":
                passed.add(case)
            self.result(case, status, summary, ("editor-authoring",))
        for n in (2, 3, 4, 5, 7, 9, 10, 11, 12):
            case = f"CIFU-{n:02}"
            if case not in passed:
                self.result(case, "FAIL", "Editor did not report the required PASS receipt", ("editor-authoring",))

    def finish(self, output):
        exits = {item["id"]: item["exit_code"] for item in self.commands}
        for case, row in self.cases.items():
            checks, pending = row["checks"], row["pending"]
            if not checks and not pending:
                pending.append(dict(summary="Full Debug candidate run is outstanding", commands=[]))
            row["status"] = ("FAIL" if any(item["status"] == "FAIL" for item in checks) else
                             "PARTIAL" if checks and pending else "PASS" if checks else "PENDING")
            refs = dict.fromkeys(command for item in [*checks, *pending] for command in item["commands"])
            commands = ", ".join(f"{name}={exits.get(name, 'unrun')}" for name in refs)
            detail = next((item["summary"] for item in checks if item["status"] == "FAIL"), "")
            if not detail and pending:
                detail = pending[0]["summary"]
            if not detail and checks:
                detail = checks[0]["summary"]
            print(f"{case} {row['status']} ({len(checks)} checks, {len(pending)} pending) {detail}" +
                  (f" [{commands}]" if commands else ""))
        if output:
            output.parent.mkdir(parents=True, exist_ok=True)
            output.write_text(json.dumps(dict(cases=self.cases, commands=self.commands, evidence=self.evidence,
                                              binaries=self.binaries, failures=self.failures), ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        return int(bool(self.failures))


def waterline_stats(report, baseline, feature):
    if feature is None:
        return report.run("waterlines", "git", "diff", "--numstat", baseline, "--", *WATERLINES)

    def commit(label, ref):
        return report.run(label, "git", "rev-parse", "--verify", "--end-of-options", f"{ref}^{{commit}}").strip()

    base_commit = commit("waterlines-baseline", baseline)
    feature_commit = commit("waterlines-feature", feature)
    candidate_commit = commit("waterlines-candidate", "HEAD")
    report.evidence["waterlines_range"] = dict(baseline=base_commit, feature=feature_commit, candidate=candidate_commit)
    code, _ = report.command("waterlines-feature-in-candidate", "git", "merge-base", "--is-ancestor", feature_commit, candidate_commit)
    require(code == 0, f"feature ref {feature!r} is not an ancestor of candidate HEAD")
    code, _ = report.command("waterlines-baseline-in-feature", "git", "merge-base", "--is-ancestor", base_commit, feature_commit)
    require(code == 0, f"baseline ref {baseline!r} is not an ancestor of feature ref {feature!r}")
    return report.run("waterlines", "git", "diff", "--no-renames", "--numstat", base_commit, feature_commit, "--", *WATERLINES)


def gates(report, baseline, feature):
    with report.check("CIFU-01", "Architecture gate", ("arch",)):
        report.run("arch", sys.executable, "scripts/check-arch.py")
    with report.check("CIFU-01", "Staged asset metadata gate", ("asset-meta",)):
        report.run("asset-meta", sys.executable, "scripts/check-frost-asset-meta.py")
    with report.check("CIFU-01", "Five high-water files have zero net growth", ("waterlines",)):
        stats = waterline_stats(report, baseline, feature)
        for row in stats.splitlines():
            added, removed, path = row.split("\t")
            require(added == removed and added.isdigit(), f"high-water file changed line count: {path} +{added}/-{removed}")
    with report.check("CIFU-01", "Editor module line limits"):
        editor = ROOT / "crates/me-editor/src"
        limits = {"inspector_image_fill.rs": 180, "inspector_image_fill_actions.rs": 220, "headless_canvas/image_fill.rs": 380}
        for path in (editor / "headless_canvas/image_fill").rglob("*.rs"):
            limits[path.relative_to(editor).as_posix()] = 220
        for name, limit in limits.items():
            line_count = len(read(editor / name).splitlines())
            require(line_count <= limit, f"{name} is {line_count} lines, limit {limit}")


def player_capture(report, stage, project, label, replay=None):
    path = stage / f"{label}.png"
    args = ["--project", project, "--scene", SCENE, "--width", SIZE[0], "--height", SIZE[1],
            "--frames", 0, "--headless-capture", path]
    if replay:
        args.extend(("--canvas-event-script", project / replay))
    log = report.run(label, report.binaries["me-player"]["path"], *args)
    return open_png(path, SIZE), log


def editor_capture(report, stage, project, state=None):
    name = f"{state}-editor" if state else "editor-authoring"
    out = stage / name
    args = ["--nographics", "--verify-canvas-image-fill", out, "--project", project]
    if state:
        args.append("--canvas-image-fill-capture-only")
        log = report.run(name, report.binaries["me-editor"]["path"], *args)
    else:
        code, log = report.command(name, report.binaries["me-editor"]["path"], *args)
        report.editor_results(log)
        require(code == 0, f"Editor authoring exit {code}: {' | '.join(log.splitlines()[-3:])[-500:]}")
    return open_png(out / "s0-editor.png", SIZE), log


def pixels(report, image, label):
    maxima = report.evidence.setdefault("pixel_probe_maxima", {}).setdefault(label, {})
    for case, expected in PROBES.items():
        points = {**expected, **EXTRA.get(case, {})}
        with report.check(case, f"{label}: {len(points)} RGBA probes within 2", (label,)):
            maxima[case] = probe(image, points)
    with report.check("CIFU-08", f"{label}: P08 has no near-magenta pixels", (label,)):
        no_bleed(image)
    quadrants = (RED, GREEN, YELLOW, BLUE)
    for case, methods in (("CIFU-06", matrix.METHODS[:2]), ("CIFU-07", matrix.METHODS[2:])):
        with report.check(case, f"{label}: exhaustive {', '.join(methods)} origin/amount RGBA matrix", (label,)):
            point_count = 0
            maximum = 0
            for name, box, config in matrix.cases():
                if config[0] not in methods:
                    continue
                points = {pos: BG if quadrant is None else quadrants[quadrant] for pos, quadrant in matrix.samples(box, config)}
                expected_regions = 1 if config[2] in (0.0, 1.0) else 2
                require(len({color == BG for color in points.values()}) == expected_regions, f"{name}: insufficient matrix coverage")
                try:
                    maximum = max(maximum, probe(image, points))
                except ValueError as error:
                    raise ValueError(f"{name}: {error}") from error
                point_count += len(points)
            report.evidence.setdefault("matrix_probe_counts", {}).setdefault(label, {})[case] = point_count
            maxima[f"{case} matrix"] = maximum


def missing(report, stage, project, source, editor_baseline, player_baseline):
    # A separate scatter project isolates source failures from atlas invalidation and cache state.
    source_path = project / GAUGE
    meta = sidecar(source_path)
    saved = meta.read_bytes()
    damaged = stage / "quad_gauge.disabled"
    label = "missing-source" if source else "missing-slice"
    commands = (f"{label}-player", f"{label}-restored-player", "editor-authoring")
    details = report.evidence.setdefault("missing", {})
    with report.check("CIFU-10", f"{label}: fixed 8x8 phase, untouched references, and exact geometry after recovery", commands):
        try:
            if source:
                source_path.rename(damaged)
            else:
                meta.write_text(without_offset_slice(read(meta)), encoding="utf-8")
            image, _ = player_capture(report, stage, project, f"{label}-player")
            if source:
                cells = checkerboard(image, (328, 24), (128, 128), lambda x, y: x >= 392)
            else:
                cells = 0
                probe(image, {(424, 56): GREEN, (424, 120): BLUE, (360, 56): BG})
            cells += checkerboard(image, (1008, 184), (128, 64), lambda x, y: x < 1128)
            probe(image, {(1132, 200): BG})
            editor = open_png(stage / "editor-authoring" / f"{label}-editor.png", SIZE)
            detail = dict(cells=cells, editor_player_max=compare(editor, image))
            details[label] = detail
        finally:
            if source and damaged.exists():
                damaged.rename(source_path)
            if not source:
                meta.write_bytes(saved)
        restored, _ = player_capture(report, stage, project, f"{label}-restored-player")
        details[label]["restored_max"] = compare(player_baseline, restored)
        recovered_editor = open_png(stage / "editor-authoring" / "recovered-editor.png", SIZE)
        details[label]["editor_restored_max"] = compare(editor_baseline, recovered_editor)


def suites(report, stage):
    project = stage / "project"
    shutil.copytree(ROOT / PACK, project / PACK)
    baseline = {path: digest(project / path) for path in (GAUGE, NEIGHBOR, SCENE, EVENTS, MATRIX_EVENTS, sidecar(GAUGE))}
    editor, player = {}, {}
    with report.check("CIFU-12", "Editor authoring and reference-size Game capture", ("editor-authoring",)):
        editor["S0"], log = editor_capture(report, stage, project)
        pixels(report, editor["S0"], "editor-authoring")
    if "S0" in editor:
        with report.check("CIFU-08", "S0: Editor bound original source regions", ("editor-authoring",)):
            verify_binding_log(log, "S0", None)
    atlas_path = project / ATLAS
    manifests = {}
    for mode in ("S0", "S1", "S2", "S3"):
        label = mode.lower()
        if mode == "S0":
            with report.check("CIFU-08", "S0 has no published atlas", ("s0-player",)):
                require(not (project / CACHE / "catalog.ron").exists(), "S0 requires a fresh scatter project")
        if mode in ("S1", "S2"):
            pad = 2 if mode == "S1" else 8
            with report.check("CIFU-08", f"{mode}: page 0 published with pad={pad} and adjacent magenta", (f"{label}-cook",)):
                if mode == "S2":
                    updated, padding_edits = re.subn(r"\bpadding_px:\s*2\b", "padding_px: 8", read(atlas_path))
                    updated, page_edits = re.subn(r"\bmax_page_size:\s*2048\b", "max_page_size: 4096", updated)
                    require(padding_edits == page_edits == 1, "expected one atlas padding and page-size field")
                    atlas_path.write_text(updated, encoding="utf-8")
                report.run(f"{label}-cook", report.binaries["me-cli"]["path"], "cook", project, "--clean")
                page, manifest = atlas_state(project, pad)
                manifests[mode] = manifest
                if mode == "S2" and "S1" in manifests:
                    old = manifests["S1"]
                    require(all(old[key] != manifest[key] for key in ("generation", "content_key", "dimensions", "regions", "sha256")),
                            "S2 did not change generation, regions and page bytes")
        if mode == "S3":
            with report.check("CIFU-08", "S3 deletes only the currently published pad=8 page"):
                require("S2" in manifests and page.resolve().is_relative_to(stage), "S3 requires the isolated S2 page")
                page.unlink()
                require(not page.exists() and (project / CACHE / "catalog.ron").exists(), "S3 must retain the catalog and drop the page only")
        with report.check("CIFU-08", f"{mode}: Player headless capture sampled the expected atlas state", (f"{label}-player",)):
            player[mode], log = player_capture(report, stage, project, f"{label}-player")
            verify_binding_log(log, mode, manifests.get("S2" if mode == "S3" else mode))
        if mode in player:
            pixels(report, player[mode], f"{label}-player")
        if mode == "S1":
            with report.check("CIFU-09", "F1..F10 Player click checkpoints assert counts 5/2/0/1/1", ("s1-clicks",)):
                require("S1" in manifests, "click replay requires a real pad=2 atlas")
                _, log = player_capture(report, stage, project, "s1-clicks", replay=EVENTS)
                validate_checkpoint_log(log)
                report.evidence["clicks"] = dict(zip(TARGETS, click_counts(10)))
            with report.check("CIFU-09", "112 Player matrix clicks over filled and empty regions", ("s1-matrix-clicks",)):
                _, log = player_capture(report, stage, project, "s1-matrix-clicks", replay=MATRIX_EVENTS)
                validate_checkpoint_log(log, "M", 112)
                report.evidence["player_matrix_clicks"] = 112
        if mode != "S0":
            with report.check("CIFU-08", f"{mode}: Editor captured and bound expected regions", (f"{label}-editor",)):
                editor[mode], log = editor_capture(report, stage, project, label)
                verify_binding_log(log, mode, manifests.get("S2" if mode == "S3" else mode))
            if mode in editor:
                pixels(report, editor[mode], f"{label}-editor")

    report.evidence["atlas"] = manifests
    maxima = report.evidence["max_channel_diffs"] = {}
    for mode in ("S0", "S1", "S2", "S3"):
        label = mode.lower()
        with report.check("CIFU-12", f"{mode}: full-screen Editor/Player RGBA diff <=1", ("editor-authoring" if mode == "S0" else f"{label}-editor", f"{label}-player")):
            require(mode in editor and mode in player, "missing captures")
            maxima[f"{mode} Editor vs Player"] = compare(editor[mode], player[mode])
    for label, captures in (("Editor", editor), ("Player", player)):
        for first, second in combinations(("S0", "S1", "S2", "S3"), 2):
            commands = tuple("editor-authoring" if label == "Editor" and mode == "S0" else f"{mode.lower()}-{label.lower()}"
                             for mode in (first, second))
            with report.check("CIFU-08", f"{label}: {first} vs {second} full-screen RGBA diff <=1", commands):
                require(first in captures and second in captures, "missing captures")
                maxima[f"{label} {first} vs {second}"] = compare(captures[first], captures[second])
    with report.check("CIFU-10", "Missing-reference replay prerequisites and authored binding bytes"):
        require("S0" in editor and "S0" in player, "missing reference captures")
        require(all(digest(project / path) == original for path, original in baseline.items()), "canonical scene or asset binding changed")
        missing_project = stage / "missing-project"
        shutil.copytree(ROOT / PACK, missing_project / PACK)
        for source in (True, False):
            missing(report, stage, missing_project, source, editor["S0"], player["S0"])


def run_candidate(report, binary_dir):
    suffix = ".exe" if os.name == "nt" else ""
    require("release" not in {part.lower() for part in binary_dir.parts}, "Supply Debug binaries")
    for name in ("me-editor", "me-player", "me-cli"):
        path = (binary_dir / (name + suffix)).resolve(strict=True)
        require(path.is_file(), f"missing candidate binary: {path}")
        report.binaries[name] = dict(path=str(path), sha256=digest(path))
    parent = long_path(OUTPUT)
    parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="run-", dir=parent) as temp:
        stage = Path(temp).resolve(strict=True)
        require(stage.parent == parent, "unexpected sandbox path")
        suites(report, stage)
    with report.check("CIFU-12", "Temporary project, atlas pages and captures removed"):
        require(not stage.exists(), "temporary sandbox remains")
    with report.check("CIFU-01", "Candidate binary SHA-256 remained fixed"):
        require(all(digest(Path(record["path"])) == record["sha256"] for record in report.binaries.values()), "candidate binary changed during the run")


def self_test():
    def rejected(action):
        try:
            action()
        except ValueError:
            return
        raise ValueError("negative control was accepted")

    a, b = Image.new("RGBA", (2, 1), BG), Image.new("RGBA", (2, 1), BG)
    b.putpixel((1, 0), (17, 24, 39, 254))
    require(compare(a, b) == 1, "one-channel delta 1 should pass")
    b.putpixel((1, 0), (17, 24, 39, 253))
    probe(b, {(1, 0): BG})
    rejected(lambda: compare(a, b))
    b.putpixel((1, 0), (17, 24, 39, 252))
    rejected(lambda: probe(b, {(1, 0): BG}))
    rejected(lambda: validate_checkpoint_log("Canvas checkpoint F10 PASS"))
    validate_checkpoint_log("\n".join(f"Canvas checkpoint F{i} PASS" for i in range(1, 11)))
    chart = Image.new("RGBA", SIZE, BG)
    for row in range(8):
        for col in range(4, 8):
            chart.paste((235, 8, 235, 255) if (col + row) % 2 == 0 else (52, 8, 53, 255),
                        (328 + col * 16, 24 + row * 16, 344 + col * 16, 40 + row * 16))
    pattern = lambda: checkerboard(chart, (328, 24), (128, 128), lambda x, y: x >= 392)
    require(pattern() == 32, "right half should expose 32 checkerboard cells")
    chart.putpixel((398, 32), BG)
    rejected(pattern)
    no_bleed(chart)
    chart.putpixel((1215, 56), MAGENTA)
    rejected(lambda: no_bleed(chart))
    traces = []
    for (path, slice_id), rect in SOURCE_REGIONS.items():
        guid = UUID(bytes=bytes(IDS[path]))
        traces.append(f"DEBUG me_render::sprite_assets: Sprite source binding source_guid={guid} slice={slice_id} source={path} slot=1 rect={list(rect)}")
    verify_binding_log("\n".join(traces), "S0", None)
    rejected(lambda: verify_binding_log("\n".join(traces[:-1]), "S0", None))
    rejected(lambda: verify_binding_log("\n".join(traces), "S1", {"regions": {}}))
    require(len(PROBES["CIFU-08"]) == 5, "atlas probe controls")
    print("Self-check PASS: RGBA +1/+2/+3 limits, missing receipts, checkerboard phase and magenta injection")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary-dir", type=Path, help="directory containing the three prebuilt Debug binaries")
    parser.add_argument("--baseline-ref", default="af8b921", help="pre-feature Git ref for the zero-net-growth gate")
    parser.add_argument("--feature-ref", help="end of the Canvas feature range for batch acceptance, must be in HEAD history")
    parser.add_argument("--report", type=Path, help="optional compact JSON report under tmp/docs-artifacts")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--fixture-only", action="store_true", help="validate committed assets and their acceptance script without running binaries")
    mode.add_argument("--gates-only", action="store_true", help="run CIFU-01 source gates without fixtures or binaries")
    mode.add_argument("--self-test", action="store_true", help="test positive/negative assertions without running binaries")
    args = parser.parse_args()
    if args.self_test:
        self_test()
        return 0
    report = Report()
    output = args.report.resolve() if args.report else None
    if output and not output.is_relative_to((ROOT / "tmp/docs-artifacts").resolve()):
        parser.error("--report must be inside tmp/docs-artifacts")
    if args.gates_only:
        gates(report, args.baseline_ref, args.feature_ref)
        return report.finish(output)
    if not args.fixture_only and args.binary_dir is None:
        parser.error("--binary-dir is required for the dual-end acceptance")
    with report.check("CIFU-01", "Fixture pairs, fixed GUIDs, original texels, and 10 + 112 checkpoints"):
        report.evidence["fixture_sha256"] = fixture()
    if not args.fixture_only:
        gates(report, args.baseline_ref, args.feature_ref)
        if "fixture_sha256" in report.evidence:
            with report.check("CIFU-01", "Debug candidate orchestration completed"):
                run_candidate(report, args.binary_dir.resolve())
    return report.finish(output)


if __name__ == "__main__":
    raise SystemExit(main())
