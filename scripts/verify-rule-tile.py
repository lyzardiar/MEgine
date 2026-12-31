#!/usr/bin/env python3
"""Verify a fixed Editor, CLI and Player candidate against the original RuleTile fixture."""

import argparse
from hashlib import file_digest
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tomllib
from uuid import UUID, uuid4

from PIL import Image, ImageChops


PACK = Path("assets/tilemap-rule-tile")
SCENE = PACK / "scenes/Main.mscene.ron"
SWATCH = PACK / "Textures/RuleSwatches.png"
WALL = PACK / "Tiles/Wall.ruletile.ron"
GOLD = PACK / "Tiles/StaticGold.tile.ron"
ATLAS = PACK / "RuleAtlas.spriteatlas.ron"
EVIDENCE = Path("tmp/docs-artifacts/testing-batches/tilemap-rule-tile")
ATLAS_CACHE = Path("Library/Cache/sprite-atlas")
SIZE = (320, 180)
POINTS = {
    (156, 94): "#00FF00", (164, 86): "#FF8000", (156, 78): "#00FFFF",
    (156, 74): "#FFFF00", (172, 94): "#00FFFF", (175, 94): "#FFFF00",
    (148, 78): "#0000FF", (204, 86): "#FF0000", (228, 86): "#FFFFFF",
    (252, 86): "#FFD900",
}
SWATCHES = (
    ("Default_Isolated", "#FFFFFF"), ("Top_Edge", "#00FFFF"),
    ("Outer_Corner", "#0000FF"), ("Inner_Concave", "#FF8000"),
    ("Center_Full", "#00FF00"), ("Tie_Winner", "#FF0000"),
)
BIN_NAMES = ("me-editor", "me-cli", "me-player")


class VerificationError(Exception):
    pass


def check(condition, detail):
    if not condition:
        raise VerificationError(detail)


def read(path):
    return path.read_text(encoding="utf-8")


def sidecar(path):
    return path.with_name(path.name + ".meta")


def guid(source, field="guid"):
    match = re.search(rf"\b{field}:\s*\(\(([0-9,\s]+)\)\)", source)
    check(match, f"missing {field}")
    return str(UUID(bytes=bytes(map(int, re.findall(r"\d+", match[1])))))


def rgba(hex_color):
    return tuple(bytes.fromhex(hex_color[1:])) + (255,)


def verify_fixture(repo):
    imports = {SWATCH: "Sprite", WALL: "RuleTile", GOLD: "Tile", ATLAS: "SpriteAtlas", SCENE: "Scene"}
    files = {path for path in (repo / PACK).rglob("*") if path.is_file()}
    expected = {repo / file for asset in imports for file in (asset, sidecar(asset))}
    check(files == expected, "fixture must contain exactly the five asset/sidecar pairs")
    identities = {}
    for asset, importer in imports.items():
        meta = read(repo / sidecar(asset))
        identities[asset] = guid(meta)
        check(re.search(rf"\bimporter:\s*{importer},", meta), f"{asset} importer must be {importer}")
    check(len(set(identities.values())) == 5, "fixture GUID collision")
    with Image.open(repo / SWATCH) as source:
        check(source.mode == "RGBA" and source.size == (48, 8), "fixture sheet must be 48×8 RGBA")
        for i, (_, color) in enumerate(SWATCHES):
            for y in range(8):
                expected = rgba("#FFFF00" if i == 1 and y < 2 else color)
                for x in range(i * 8, (i + 1) * 8):
                    check(source.getpixel((x, y)) == expected, f"swatch {i + 1} at ({x},{y})")
    sprite_meta = read(repo / sidecar(SWATCH))
    for setting in ("filter_mode: Nearest", "srgb: true", "mode: Multiple", "next_slice_id: 7", "pixels_per_unit: 8.0"):
        check(setting in sprite_meta, f"missing Sprite import setting {setting}")
    for i, (name, _) in enumerate(SWATCHES, start=1):
        check(f'(id: {i}, name: "{name}", rect_px: ({8 * (i - 1)}, 0, 8, 8))' in sprite_meta, f"wrong slice metadata for {name}")

    wall = read(repo / WALL)
    check(guid(wall, "default_sprite_guid") == identities[SWATCH], "Wall default sprite GUID")
    check(f'default_sprite_path: "{SWATCH.as_posix()}"' in wall and "default_sprite_slice_id: 1" in wall, "Wall default SpriteKey")
    found = re.findall(r"\bid: (\d+), enabled: true,\s+neighbors: \(([^)]+)\),\s+symmetry: (\w+),.+?sprite_slice_id: (\d+),", wall, re.S)
    masks = ("* ! * ! ! * ! *", "* ! * ! ! * ! *", "* ! * ! T * T *", "* ! * T T * T *", "* T ! T T * T *", "T T T T T T T T")
    labels = {"*": "DontCare", "!": "NotThis", "T": "This"}
    expected = [(str(i), ", ".join(labels[c] for c in mask.split()), "Fixed" if i <= 2 else "Rotate90", str(sprite))
                for i, (mask, sprite) in enumerate(zip(masks, (6, 5, 3, 2, 4, 5)), start=1)]
    check(found == expected, "Wall rules differ from §4.1 ordering, masks or output")
    gold = read(repo / GOLD)
    check(guid(gold, "sprite_guid") == identities[SWATCH] and "sprite_slice_id: 1" in gold
          and "tint: (1.0, 0.69387174, 0.0, 1.0)" in gold, "StaticGold SpriteKey/linear tint")
    atlas_lines = [line for line in read(repo / ATLAS).splitlines() if "Sprite(" in line]
    check(len(atlas_lines) == 6, "atlas must explicitly include six keys")
    for i, line in enumerate(atlas_lines, start=1):
        check(guid(line) == identities[SWATCH] and f'slice_id: {i}' in line
              and f'"{SWATCH.as_posix()}"' in line, f"atlas key {i}")

    scene = read(repo / SCENE)
    tile_lines = [line for line in scene.splitlines() if "tile_guid:" in line]
    check(len(tile_lines) == 2, "expected two logical tile refs")
    for line, file in zip(tile_lines, (WALL, GOLD)):
        check(guid(line, "tile_guid") == identities[file] and f'"{file.as_posix()}"' in line, f"scene reference {file}")
    chunks = re.findall(r"coord: \((-?\d+), (-?\d+)\), cells: \[(.*?)\]", scene, re.S)
    check({(int(x), int(y)) for x, y, _ in chunks} == {(-1, -1), (0, -1), (-1, 0), (0, 0)}, "expected four signed chunks")
    cells = [(16 * int(x) + int(i) % 16, 16 * int(y) + int(i) // 16, int(tile))
             for x, y, records in chunks for i, tile in re.findall(r"index: (\d+), tile_index: (\d+)", records)]
    expected = {(x, y, 0) for x in range(-2, 2) for y in range(-2, 2)} - {(1, 1, 0)}
    expected.update(((5, 0, 0), (8, -1, 0), (8, 0, 0), (8, 1, 0), (11, 0, 1)))
    check(len(cells) == len(expected) and set(cells) == expected, "logical scene cells differ from §4.1")
    for setting in ("orthographic_size: 11.25", "reference_resolution: (320, 180)", "assets_pixels_per_unit: 8",
                    "clear_color: (0.0, 0.0, 0.0, 1.0)", "layout: Rectangular, cell_size: (1.0, 1.0)"):
        check(setting in scene, f"missing scene setting {setting}")
    print("Fixture PASS 5 pairs, 6 stable slices and rules, 384 source pixels, 20 logical cells across 4 chunks", flush=True)
    return identities


def fingerprint(path):
    with path.open("rb") as stream:
        return file_digest(stream, "sha256").hexdigest()


class Run:
    def __init__(self, repo, output, bins, candidate):
        self.repo = repo
        self.out = output
        self.bins = bins
        self.receipt = {"candidate": candidate, "commands": [], "results": {},
                        "desktop_pending": ["native mouse capture", "Chinese TSF/IMM32", "mixed DPI", "windowed backend presentation"]}
        temp = output / "temp"
        temp.mkdir()
        self.env = {**os.environ, "TEMP": str(temp), "TMP": str(temp), "TMPDIR": str(temp)}
        self.adapter = None

    def command(self, label, executable, *args, expect_failure=False, timeout=240):
        log = self.out / f"{label}.log"
        argv = list(map(str, (executable, *args)))
        entry = {"argv": argv, "log": log.name, "exit_code": None, "expect_nonzero": expect_failure}
        self.receipt["commands"].append(entry)
        with log.open("wb") as stream:
            process = subprocess.run(argv, cwd=self.repo, env=self.env, stdout=stream, stderr=subprocess.STDOUT, timeout=timeout)
        entry["exit_code"] = process.returncode
        check((process.returncode != 0) == expect_failure, f"{label} exited {process.returncode} (see {log.name})")
        return log.read_text(encoding="utf-8", errors="replace")

    def note(self, case, detail):
        self.receipt["results"][case] = detail
        print(f"{case} {detail}", flush=True)

    def capture(self, route, project, expect_failure=False, *, player=None, scene=SCENE):
        output = self.out / f"player-{route}.png"
        selection = ("--scene", scene.as_posix()) if scene is not None else ()
        log = self.command(f"player-{route}", player or self.bins["me-player"], "--project", project,
                           *selection, "--width", SIZE[0], "--height", SIZE[1],
                           "--headless-capture", output, expect_failure=expect_failure)
        if expect_failure:
            check(not output.exists(), f"{route} emitted a PNG on startup failure")
        else:
            check(output.is_file(), f"{route} did not produce PNG")
            adapter = re.search(r"^Tilemap Player GPU (.+) / (\S+) \(", log, re.M)
            check(adapter and adapter.groups() == self.adapter, f"{route} used a different GPU or backend")
            check(re.search(r"^Tilemap submission: visible=4 culled=0 uploaded=\d+ quads=20\b", log, re.M),
                  f"{route} did not submit the fixed 20 Tilemap quads")
        return output, log


def load_image(path):
    with Image.open(path) as image:
        check(image.size == SIZE, f"{path.name} dimensions {image.size} differ from {SIZE}")
        return image.convert("RGBA")


def check_pixels(image, label):
    for point, expected in POINTS.items():
        actual = image.getpixel(point)
        check(actual == rgba(expected), f"{label} {point}: expected {expected}, got {actual}")
    check(image.getpixel((172, 78)) == rgba("#000000"), f"{label}: original gap must remain empty")


def equal_image(actual, expected, label):
    # Compare all channels, including RGB changes where alpha stays at 255 (Pillow RGBA getbbox defaults to alpha only).
    boxes = [channel.getbbox() for channel in ImageChops.difference(actual, expected).split()]
    check(not any(boxes), f"{label}: pixel mismatch, channel bounds {boxes}")


def verify_runtime(run, ids, expected_build):
    version = tomllib.loads(read(run.repo / "Cargo.toml"))["workspace"]["package"]["version"]
    build = set()
    fingerprints = {}
    for name, role in zip(BIN_NAMES, ("Editor", "Cli", "Player")):
        path = run.bins[name]
        fingerprints[name] = {"path": str(path), "sha256": fingerprint(path)}
        log = run.command(f"{name}-info", path, "--engine-info", timeout=30)
        info = re.search(r'engine_version:\s*"([^"]+)",\s*build_id:\s*"([^"]+)",\s*host_os:\s*"([^"]+)",'
                         r'\s*host_arch:\s*"([^"]+)",\s*role:\s*(\w+)', log)
        check(info and info[1] == version and info[5] == role, f"{name} identity differs from candidate")
        build.add(info.groups()[1:4])
    check(len(build) == 1, "candidate binaries have different build or host identities")
    build_id = next(iter(build))[0]
    check(expected_build is None or expected_build == build_id, f"candidate build is {build_id}, expected {expected_build}")
    run.receipt.update(build_id=build_id, binaries=fingerprints)
    run.note("BUILD", f"PASS {build_id}, SHA256 recorded for three binaries")

    run.command("architecture", sys.executable, run.repo / "scripts/check-arch.py", timeout=60)
    editor = run.out / "editor"
    log = run.command("editor", run.bins["me-editor"], "--nographics", "--verify-rule-tile", editor)
    adapter = re.search(r"^RuleTile Editor GPU (.+) / (\S+);", log, re.M)
    check(adapter, "missing Editor GPU/backend receipt")
    run.adapter = adapter.groups()
    run.receipt["gpu"] = run.adapter
    for marker in ("RT-01/11", "RT-02", "RT-03", "RT-04", "RT-05/06", "RT-06/12", "RT-07", "RT-08", "RT-10"):
        check(re.search(rf"^{marker} Editor", log, re.M), f"missing Editor receipt {marker}")
    run.note("EDITOR", "PASS RT-01–08, RT-10 slice isolation, RT-11, RT-12 Play/Stop")
    project = editor / "project"
    baseline = load_image(editor / "source.png")
    check_pixels(baseline, "Editor source")
    author_hashes = {path: fingerprint(project / path) for asset in (WALL, GOLD, SWATCH, SCENE, ATLAS) for path in (asset, sidecar(asset))}
    check(not (project / ATLAS_CACHE / "catalog.ron").is_file(), "source project already has a published atlas")
    source_path, source_log = run.capture("source", project)
    source = load_image(source_path)
    check_pixels(source, "Player source")
    equal_image(source, baseline, "Editor/Player source")
    check_player_route(source_log, ids, "source")

    log = run.command("cook", run.bins["me-cli"], "cook", project)
    check(re.search(r"Sprite Atlas catalog: 1 atlas\(es\), 1 page\(s\)", log), "cook did not publish a one-page RuleAtlas")
    cache = project / ATLAS_CACHE
    pages = list(cache.rglob("page-*.mcook"))
    check(len(pages) == 1 and (cache / "catalog.ron").is_file(), "expected a published one-page RuleAtlas")
    run.receipt["atlas_page"] = {"relative": pages[0].relative_to(project).as_posix(), "sha256": fingerprint(pages[0])}

    fallback = run.out / "missing-page" / "project"
    shutil.copytree(project / "assets", fallback / "assets")
    shutil.copytree(cache, fallback / ATLAS_CACHE)
    dead_page = fallback / pages[0].relative_to(project)
    dead_page.unlink()
    check((fallback / ATLAS_CACHE / "catalog.ron").is_file() and (fallback / SWATCH).is_file(), "fallback must keep catalog and source")

    def verify_route(label, route_project, route):
        output = run.out / f"editor-{label}"
        run.command(f"editor-{label}", run.bins["me-editor"], "--nographics", "--verify-rule-tile", output,
                    "--rule-tile-project", route_project, route)
        player, log = run.capture(label, route_project)
        check_player_route(log, ids, route)
        for role, path in (("Editor", output / f"{route}.png"), ("Player", player)):
            candidate = load_image(path)
            check_pixels(candidate, f"{role} {label}")
            equal_image(candidate, baseline, f"{role} {label} vs Editor source")

    verify_route("atlas", project, "atlas")
    verify_route("fallback", fallback, "fallback")
    atlas_path = project / ATLAS
    original_atlas = atlas_path.read_bytes()
    check(original_atlas.count(b"padding_px: 2,") == 1, "unexpected original atlas padding")
    atlas_path.write_bytes(original_atlas.replace(b"padding_px: 2,", b"padding_px: 4,"))
    try:
        run.command("rebake", run.bins["me-cli"], "cook", project)
        rebaked_pages = sorted(set(cache.rglob("page-*.mcook")) - set(pages))
        check(len(rebaked_pages) == 1 and fingerprint(rebaked_pages[0]) != run.receipt["atlas_page"]["sha256"],
              "padding change did not publish a different atlas page")
        run.receipt["rebaked_page"] = {"relative": rebaked_pages[0].relative_to(project).as_posix(), "sha256": fingerprint(rebaked_pages[0])}
        verify_route("rebaked", project, "atlas")
        check(all(fingerprint(project / path) == digest for path, digest in author_hashes.items() if path != ATLAS),
              "atlas rebake rewrote a Tile, Sprite, scene or sidecar")
    finally:
        atlas_path.write_bytes(original_atlas)
    check(all(fingerprint(project / path) == digest for path, digest in author_hashes.items()), "cook or capture changed author files")
    run.note("RT-09", "PASS 10 RGBA points and full 320×180 equality for source, atlas and changed-padding rebake on both hosts")
    run.note("RT-10-page", "PASS both hosts used missing-page source fallback, full RGBA equality")

    broken = editor / "missing-rule-slice" / "project"
    run.command("cook-missing-slice", run.bins["me-cli"], "cook", broken, expect_failure=True)
    _, log = run.capture("missing-slice", broken, expect_failure=True)
    diagnostic = [line for line in log.lower().splitlines() if "slice" in line and
                  (ids[WALL] in line or "wall.ruletile.ron" in line)]
    check(any(re.search(r"\bslice(?:\s+id)?[\s:=#]+4\b", line) and
              (ids[SWATCH] in line or "ruleswatches.png" in line) for line in diagnostic),
          "Player startup failure did not identify the broken Wall slice 4 and source sprite")
    run.note("RT-10-slice", "PASS Editor isolated 64 pixels; Cook and Player rejected slice 4; Player reported the broken key and emitted no PNG")

    if os.name == "nt":
        manifest = project / "meproject.ron"
        manifest.write_text(f'(name: "RuleTile Acceptance", engine_version: "{version}", startup_scene: "{SCENE.as_posix()}")\n', encoding="utf-8")
        package = run.out / "temp" / "windows-package"
        run.command("package", run.bins["me-cli"], "build", project, "--target", "windows", "--out", package)
        packaged_player = package / run.bins["me-player"].name
        check(fingerprint(packaged_player) == fingerprints["me-player"]["sha256"], "package has a different Player")
        archive = package / SCENE.with_suffix(".bin")
        with archive.open("rb") as stream:
            magic = stream.read(8)
        check(re.fullmatch(rb"MSCEN(?:E[0-9]{2}|[1-9][0-9]{2})", magic), "package is missing its binary scene archive")
        for path in (WALL, GOLD, SWATCH):
            check(all(fingerprint(package / item) == author_hashes[item] for item in (path, sidecar(path))), f"package lost {path} or its sidecar")
        png, log = run.capture("packaged", package, player=packaged_player, scene=None)
        check_player_route(log, ids, "atlas")
        equal_image(load_image(png), baseline, "standalone packaged Player vs Editor source")
        check(package.resolve().parent == (run.out / "temp").resolve(), "package escaped the verification temp directory")
        shutil.rmtree(package)
        run.note("PACKAGE", f"PASS standalone Player, RuleTile dependencies and startup archive {magic.decode('ascii')}")

    # Reuse the existing static cases and keep all generated material inside this RuleTile run.
    static_output = run.out / "static-regression/tmp/docs-artifacts/testing-batches/tilemap-grid"
    run.command("static-regression", sys.executable, run.repo / "scripts/verify-tilemap.py",
                "--repo", run.repo, "--editor", run.bins["me-editor"], "--player", run.bins["me-player"],
                "--cli", run.bins["me-cli"], "--candidate", run.receipt["candidate"], "--build-number", build_id,
                "--evidence-root", static_output, "--skip-targeted-tests", timeout=600)
    run.note("RT-12-static", "PASS existing TP-01–12 and PL-01–07")
    check(all(fingerprint(run.bins[name]) == entry["sha256"] for name, entry in fingerprints.items()), "fixed binaries changed during validation")

    run.receipt["gold"] = {"point": [252, 86], "expected": "#FFD900", "observed": "#" + bytes(baseline.getpixel((252, 86))[:3]).hex().upper()}


def check_player_route(log, ids, route):
    mappings = re.findall(r"^Tilemap Player sprite: guid=([\w-]+) slice=(\d+) mode=(\w+) .*? tile=([\w-]+)", log, re.M)
    gold = (ids[SWATCH], "1", route, ids[GOLD])
    check(gold in mappings, f"{route}: static probe lacks a matching Player SpriteKey sampling receipt")
    rule_keys = {(sprite, int(slice_id), mode) for sprite, slice_id, mode, tile in mappings if tile == ids[WALL]}
    check(rule_keys == {(ids[SWATCH], i, route) for i in range(1, 7)}, f"{route}: Player RuleTile SpriteKey sampling mismatch")
    if route == "fallback":
        check(re.search(r"^Tilemap Player fallback: .*\bpage 0 missing:", log, re.M), "missing fallback reason identifying atlas page 0")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo", type=Path, default=Path(__file__).resolve().parent.parent)
    parser.add_argument("--binary-dir", type=Path, help="Directory containing the three fixed candidate binaries")
    parser.add_argument("--candidate", help="Expected Git SHA (full or prefix)")
    parser.add_argument("--build-number", help="Expected shared --engine-info build id")
    parser.add_argument("--evidence-root", type=Path, help="Output under tmp/docs-artifacts/testing-batches/tilemap-rule-tile")
    parser.add_argument("--fixture-only", action="store_true", help="Verify author assets without starting any engine binary")
    args = parser.parse_args()
    repo = args.repo.resolve()
    if not args.fixture_only and not args.binary_dir:
        parser.error("runtime verification requires --binary-dir")
    run = None
    try:
        identities = verify_fixture(repo)
        if args.fixture_only:
            return 0
        candidate = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=repo, text=True).strip()
        changes = subprocess.check_output(["git", "status", "--porcelain", "--untracked-files=no"], cwd=repo, text=True)
        check(not changes, "runtime verification requires a committed integration checkout")
        check(args.candidate is None or (re.fullmatch(r"[0-9a-fA-F]{7,40}", args.candidate) and
              candidate.startswith(args.candidate.lower())), "checkout HEAD differs from --candidate")
        suffix = ".exe" if os.name == "nt" else ""
        bins = {name: args.binary_dir.resolve() / (name + suffix) for name in BIN_NAMES}
        check(all(path.is_file() for path in bins.values()), "missing candidate executable")
        evidence = (args.evidence_root or repo / EVIDENCE).resolve()
        check(any(path.parts[-len(EVIDENCE.parts):] == EVIDENCE.parts for path in (evidence, *evidence.parents)),
              f"evidence root must be under {EVIDENCE.as_posix()}")
        out = evidence / f"acceptance-{uuid4().hex}"
        if os.name == "nt" and not str(out).startswith("\\\\?\\"):
            # Immutable atlas generations can put a page past the legacy Win32 path limit.
            absolute = str(out)
            out = Path("\\\\?\\UNC\\" + absolute[2:] if absolute.startswith("\\\\") else "\\\\?\\" + absolute)
        out.mkdir(parents=True)
        run = Run(repo, out, bins, candidate)
        verify_runtime(run, identities, args.build_number)
        run.receipt["result"] = "PASS"
        return 0
    except (VerificationError, OSError, ValueError, subprocess.SubprocessError) as error:
        if run:
            run.receipt.update(result="FAIL", error=str(error))
        print(f"RuleTile FAIL {error}", file=sys.stderr)
        return 1
    finally:
        if run:
            (run.out / "summary.json").write_text(json.dumps(run.receipt, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
            print(f"Evidence {run.out}", flush=True)


if __name__ == "__main__":
    sys.exit(main())
