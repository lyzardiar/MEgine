#!/usr/bin/env python3
"""Verify lit particles and real cross-chunk Tilemap shadows in Editor Game and Player."""

import argparse
import itertools
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
from uuid import UUID, uuid4

from PIL import Image, ImageChops

sys.dont_write_bytecode = True
from verify import ADAPTER_LINE, ANSI, PACK, ROOT, particle_rows, require, sha256, write_json

EVIDENCE = ROOT / "tmp/docs-artifacts/testing-batches/task_6e002b77"
LIGHTING = Path("assets/lighting-2d-mvp")
SIZE = (320, 180)
TOLERANCE = 1
EMPTY = (0, 0, 0, 255)
RED = (255, 0, 0, 255)
AMBIENT = (137, 137, 137, 255)
WHITE = (255, 255, 255, 255)
TILE_SUBMISSION = re.compile(r"^Tilemap submission: visible=(\d+) culled=\d+ uploaded=\d+ quads=(\d+)\b", re.M)
NORMAL = ("Tilemap", "Alpha", "Sprite", "Additive")
SWAPPED = ("Sprite", "Tilemap", "Additive", "Alpha")
REOPENED = ("MixedLit", "SeamParticles", "TilemapSeamRemoved", "TilemapSeamRestored", "TilemapSeamShadowsOff")
EMITTER = dict(seed=7, requested=1, spawned=1, expired=0, dropped_capacity=0, alive=1, quads=1,
               first_ordinal=0, last_ordinal=0)


def srgb8(v):
    v = min(1.0, max(0.0, v))
    return round(255 * (12.92 * v if v <= 0.0031308 else 1.055 * v ** (1 / 2.4) - 0.055))


def composite(dst, src, light, additive=False):
    """Shade straight RGB in linear space, then execute the selected blend."""
    a = src[3]
    color = tuple(source * light * a + target * (1 if additive else 1 - a) for source, target in zip(src[:3], dst[:3]))
    return (*color, dst[3] if additive else a + dst[3] * (1 - a))


def display(linear):
    return (*map(srgb8, linear[:3]), round(255 * linear[3]))


def mixed(order, tile_alpha, particle_light):
    layers = {
        "Tilemap": ((1, 0, 0, tile_alpha), 1),
        "Alpha": ((0, 0, 1, 0.5), particle_light),
        "Sprite": ((0, 1, 0, 0.5), 1),
        "Additive": ((1, 0, 0, 0.25), particle_light),
    }
    dst = (0, 0, 0, 1)
    for layer in order:
        dst = composite(dst, *layers[layer], additive=layer == "Additive")
    return display(dst)


def probe(name, x, y, rgba, radius=1):
    return {"name": name, "at": (x, y), "box": (x - radius, y - radius, x + radius + 1, y + radius + 1), "rgba": rgba}


def truth():
    cases = {}
    for name, order, tile_alpha, light in (
        ("Mixed", NORMAL, 1, 1), ("MixedLegacyDefault", NORMAL, 1, 1),
        ("MixedLit", NORMAL, 0.75, 0.5), ("MixedLitSwapped", SWAPPED, 0.75, 0.5),
    ):
        rgba = mixed(order, tile_alpha, light)
        cases[name] = {
            "scene": (PACK / "scenes" / f"{name}.mscene.ron").as_posix(), "frame": 1,
            "emitters": ["BlueAlpha", "RedAdditive"], "order": order, "tile_chunks": 1,
            "linear_inputs": {"tile_alpha": tile_alpha, "particle_light": light},
            "probes": [probe("overlap", 170, 80, rgba, 5), probe("inner_edge", 161, 89, rgba, 0),
                       probe("clear", 155, 90, EMPTY)],
        }
    emitters, probes = [], []
    for name, x, alpha_y, additive_y, light in (
        ("Bright", 171, 114, 122, 1), ("Shadow", 171, 68, 60, 0.25),
        ("PointFiltered", 203, 114, 122, 0.25), ("AllFiltered", 117, 114, 122, 0),
        ("Unlit", 149, 68, 60, 1),
    ):
        for blend, y, src in (("Alpha", alpha_y, (0, 0, 1, 0.5)), ("Additive", additive_y, (1, 0, 0, 0.5))):
            label = name + blend
            emitters.append(label)
            probes.append({**probe(label, x, y, display(composite((0, 0, 0, 0.25), src, light, blend == "Additive"))),
                           "light": light, "source_linear": src, "destination_alpha": 0.25})
    cases["SeamParticles"] = {
        "scene": (PACK / "scenes/SeamParticles.mscene.ron").as_posix(), "frame": 1, "emitters": emitters, "tile_chunks": 2,
        "probes": probes + [probe("clear_alpha", 160, 60, (0, 0, 0, 64)),
                            probe("left_tile", 152, 82, RED), probe("right_tile", 168, 82, RED)],
    }
    for name, right, shadows in (
        ("TilemapSeam", True, True), ("TilemapSeamRemoved", False, True),
        ("TilemapSeamRestored", True, True), ("TilemapSeamShadowsOff", True, False),
    ):
        cases[name] = {
            "scene": (LIGHTING / "scenes" / f"{name}.mscene.ron").as_posix(), "frame": 0, "emitters": [], "tile_chunks": 2 if right else 1,
            "probes": [probe("left_tile", 152, 82, RED), probe("right_tile_or_floor", 168, 82, RED if right else WHITE),
                       probe("left_shadow", 152, 70, AMBIENT if shadows else WHITE),
                       probe("right_shadow", 168, 70, AMBIENT if right and shadows else WHITE),
                       probe("continuous_seam_left", 159, 70, AMBIENT if shadows else WHITE, 0),
                       probe("continuous_seam_right", 160, 70, AMBIENT if right and shadows else WHITE, 0),
                       probe("outside_shadow", 192, 70, WHITE)],
        }
    return cases


def static_fixture(cases):
    assets = [Path(case["scene"]) for name, case in cases.items()
              if case["frame"] == 1 or name == "TilemapSeam"]
    assets += [Path(asset) for asset in (
        "assets/tilemap-grid/Tiles/Red.tile.ron", "assets/tilemap-grid/Textures/Swatches.png",
        "assets/tilemap-grid/Textures/Green.png", "assets/lighting-2d-mvp/Tiles/Wall.tile.ron",
        "assets/lighting-2d-mvp/Textures/lighting_sheet.png",
    )]
    result, guids = {}, set()
    for asset in assets:
        meta = Path(str(asset) + ".meta")
        text = (ROOT / meta).read_text(encoding="utf-8")
        match = re.search(r"guid:\s*\(\(([\d,\s]+)\)\)", text)
        require(match is not None, f"{meta}: missing GUID")
        if asset.name.endswith(".mscene.ron"):
            require("importer: Scene," in text, f"{meta}: wrong importer")
        guid = UUID(bytes=bytes(map(int, re.findall(r"\d+", match[1]))))
        require(guid.int > 0 and guid not in guids, f"{meta}: zero or duplicate GUID")
        guids.add(guid)
        result[asset.as_posix()] = {"sha256": sha256(ROOT / asset), "meta_sha256": sha256(ROOT / meta), "guid": str(guid)}

    for relative, point, rgba in (
        ("assets/tilemap-grid/Textures/Swatches.png", (4, 4), RED),
        ("assets/tilemap-grid/Textures/Green.png", (4, 4), (0, 255, 0, 255)),
        ("assets/lighting-2d-mvp/Textures/lighting_sheet.png", (8, 8), WHITE),
    ):
        with Image.open(ROOT / relative) as texture:
            require(texture.convert("RGBA").getpixel(point) == rgba, f"{relative}: source texel changed")

    def read_case(name):
        return (ROOT / cases[name]["scene"]).read_text(encoding="utf-8")

    def particles(text):
        return re.findall(r"particle_system_2d: Some\(\((.*?)\)\),", text, flags=re.S)

    for name in ("Mixed", "MixedLegacyDefault", "MixedLit", "MixedLitSwapped"):
        source = read_case(name)
        require('tile_path: "assets/tilemap-grid/Tiles/Red.tile.ron"' in source and
                'sprite_path: "assets/tilemap-grid/Textures/Green.png"' in source, f"{name}: real drawables are missing")
        modes = [re.findall(r"light_mode:\s*(\w+)", row) for row in particles(source)]
        wanted = [["Lit"], ["Lit"]] if name in ("MixedLit", "MixedLitSwapped") else [[], []]
        require(modes == wanted, f"{name}: mismatched particle light modes {modes}")
    original = read_case("MixedLit")
    swapped = read_case("MixedLitSwapped").replace('name: "MixedLitSwapped"', 'name: "MixedLit"', 1)
    require(re.sub(r"order_in_layer: -?\d+", "", original) == re.sub(r"order_in_layer: -?\d+", "", swapped),
            "order controls must differ only in draw order")
    require([[int(value) for value in re.findall(r"order_in_layer: (-?\d+)", scene)] for scene in (original, swapped)]
            == [[-1, 0, 1, 2], [0, 2, -1, 1]], "authored mixed order differs from the oracle")

    for name in ("SeamParticles", "TilemapSeam"):
        source = read_case(name)
        for token in ("shape: TilemapSolidCells", 'tile_path: "assets/lighting-2d-mvp/Tiles/Wall.tile.ron"',
                      "coord: (-1, 0), cells: [(index: 15", "coord: (0, 0), cells: [(index: 0"):
            require(token in source, f"{name}: missing seam fixture token {token}")
    source = read_case("SeamParticles")
    modes = [re.findall(r"light_mode:\s*(\w+)", row) for row in particles(source)]
    require(modes == [["Lit"]] * 8 + [["Unlit"]] * 2, "seam matrix must author eight Lit and two Unlit emitters")
    require('target_sorting_layers: Layers(["Background", "Gameplay"])' in source and
            source.count('target_sorting_layers: Layers(["Gameplay"])') == 2 and
            "clear_color: (0.0, 0.0, 0.0, 0.25)" in source, "layer masks or transparent target changed")

    colors = {order: mixed(order, 0.75, 0.5) for order in itertools.permutations(NORMAL)}
    for order in (NORMAL, SWAPPED):
        require(all(max(abs(a - b) for a, b in zip(colors[order], rgba)) > 2 * TOLERANCE
                    for other, rgba in colors.items() if other != order),
                f"{order}: oracle cannot distinguish a different painter order")
    require(cases["Mixed"]["probes"][0]["rgba"] == (188, 188, 137, 255), "old Mixed reference changed")
    expected_alphas = [159, 64] * 5
    require([spot["rgba"][3] for spot in cases["SeamParticles"]["probes"][:10]] == expected_alphas, "blend alpha oracle changed")
    return result


def read_frame(path):
    with Image.open(path) as frame:
        require(frame.size == SIZE and frame.mode == "RGBA", f"{path.name}: got {frame.size} {frame.mode}")
        return frame.copy()


def delta(first, second):
    image = ImageChops.difference(first, second)
    return {"pixels": first.width * first.height, "different_pixels": sum(any(pixel) for pixel in image.getdata()),
            "max_channel_delta": max(high for _, high in image.getextrema())}


def sample(frame, spot):
    region = frame.crop(spot["box"])
    return {"at": spot["at"], "box": spot["box"], "actual": frame.getpixel(spot["at"]),
            "expected": spot["rgba"], **delta(region, Image.new("RGBA", region.size, spot["rgba"]))}


def git(*args):
    return subprocess.check_output(["git", *args], cwd=ROOT, text=True).strip()


class Acceptance:
    def __init__(self, scratch, cases):
        self.scratch, self.cases = scratch, cases
        self.report = {
            "task": "task_6e002b77", "checkout": git("rev-parse", "HEAD"), "status": "started",
            "size": SIZE, "format": "Rgba8UnormSrgb", "tolerance_rgba": TOLERANCE, "truth": cases,
            "boundary": {"background": "production Editor Game offscreen and Player offscreen on the same adapter",
                         "native": "not run: desktop input, window lifecycle, other GPU backends and human visual review"},
            "commands": {}, "results": {},
        }
        self.frames = {}

    def invoke(self, tag, executable, *args):
        command = [str(executable), *map(str, args)]
        entry = {"argv": command, "cwd": str(ROOT), "exit_code": None}
        self.report["commands"][tag] = entry
        log = self.scratch / f"{tag}.log"
        env = dict(os.environ, RUST_LOG="warn,me_gpu::device=info", NO_COLOR="1")
        try:
            with log.open("wb") as stream:
                process = subprocess.run(command, cwd=ROOT, env=env, stdout=stream, stderr=subprocess.STDOUT, timeout=180, check=False)
            entry["exit_code"] = process.returncode
        except (OSError, subprocess.TimeoutExpired) as error:
            entry["error"] = str(error)
            raise
        text = ANSI.sub("", log.read_text(encoding="utf-8", errors="replace"))
        if process.returncode != 0:
            entry["output_tail"] = text[-2400:]
        return process.returncode, text

    def run(self, editor, player, expected_build):
        require(not git("status", "--porcelain", "--untracked-files=all"), "run the GPU matrix from a clean candidate checkout")
        self.report["binaries"] = binaries = {}
        for role, exe in (("editor", editor), ("player", player)):
            code, info = self.invoke(f"{role}-version", exe, "--engine-info")
            binaries[role] = {"path": str(exe), "sha256": sha256(exe), "engine_info": info.strip()}
            require(code == 0 and f'build_id:"{expected_build}"' in info, f"{role} does not report requested build {expected_build}")
        self.report["expected_build_id"] = expected_build

        editor_output = self.scratch / "editor"
        code, _ = self.invoke("editor-capture", editor, "--nographics", "--verify-particle-lighting-2d", editor_output)
        summary = editor_output / "summary.json"
        require(summary.is_file(), f"Editor exited {code} without a capture receipt")
        editor_receipt = json.loads(summary.read_text(encoding="utf-8"))
        self.report["editor"] = editor_receipt
        adapter = editor_receipt["adapter"]
        require(editor_receipt["size"] == list(SIZE) and editor_receipt["format"] == self.report["format"], "unexpected Editor target")
        for bin_info in binaries.values():
            require(f'engine_version:"{editor_receipt["engine_version"]}"' in bin_info["engine_info"]
                    and f'build_id:"{editor_receipt["build_id"]}"' in bin_info["engine_info"], "hosts report different engine identities")

        project = editor_output / "project"
        captures = editor_receipt["captures"]
        for name, case in self.cases.items():
            self.check(name, lambda entry: self.replay(entry, name, case, captures, adapter, player, project, editor_output))
        for name in REOPENED:
            self.check(f"{name}-reopened", lambda entry: self.reopened(entry, name, captures, editor_output))
        self.check("Editor transactions and contour publication", lambda entry: self.contours(entry, code, editor_receipt))
        self.compare_variants()
        for bin_info in binaries.values():
            require(sha256(Path(bin_info["path"])) == bin_info["sha256"], "binary changed during matrix")
        require(git("rev-parse", "HEAD") == self.report["checkout"] and
                not git("status", "--porcelain", "--untracked-files=all"), "candidate changed during matrix")

    def check(self, name, action):
        entry = self.report["results"][name] = {}
        try:
            action(entry)
            entry["status"] = "passed"
        except (AssertionError, OSError, ValueError, KeyError, subprocess.SubprocessError) as error:
            entry.update(status="failed", error=str(error))
        print(f"{name}: {entry['status']}" + (f" ({entry['error']})" if "error" in entry else ""))

    def replay(self, entry, name, case, captures, adapter, player, project, editor_output):
        scene = project / case["scene"]
        entry["scene_sha256"] = sha256(scene)
        entry["sidecar_sha256"] = sha256(Path(str(scene) + ".meta"))
        player_png = self.scratch / f"{name}-player.png"
        width, height = SIZE
        code, log = self.invoke(f"player-{name}", player, "--project", project, "--scene", case["scene"],
                                "--width", width, "--height", height, "--frames", case["frame"], "--headless-capture", player_png)
        entry["command"] = f"player-{name}"
        require(code == 0, f"Player exited {code}")
        match = ADAPTER_LINE.search(log)
        require(match is not None, "Player did not identify the capture adapter")
        entry["player_adapter"] = {"name": match[1].strip('"'), "backend": match[2]}
        require(entry["player_adapter"] == {key: adapter[key] for key in entry["player_adapter"]}, "Editor/Player adapter mismatch")
        submission = TILE_SUBMISSION.search(log)
        tile_chunks = case["tile_chunks"]
        tiles = tuple(map(int, submission.groups())) if submission else None
        entry["player_tilemap"] = {"fields": ("visible_chunks", "quads"), "actual": tiles, "expected": (tile_chunks, tile_chunks)}

        receipt = captures[name]
        wanted = {emitter: EMITTER for emitter in case["emitters"]}
        entry["emitters"] = {"expected": wanted, "editor": receipt["emitters"], "player": particle_rows(log, case["frame"])}
        require((receipt["scene"], receipt["frame"]) == (case["scene"], case["frame"]), "wrong Editor scene or frame")
        editor_frame = read_frame(editor_output / f"{name}.png")
        player_frame = read_frame(player_png)
        self.frames[name] = {"editor": editor_frame, "player": player_frame}
        entry["editor"] = {spot["name"]: sample(editor_frame, spot) for spot in case["probes"]}
        entry["player"] = {spot["name"]: sample(player_frame, spot) for spot in case["probes"]}
        entry["host_comparison"] = {"full_frame": delta(editor_frame, player_frame), "probes": {
            spot["name"]: delta(editor_frame.crop(spot["box"]), player_frame.crop(spot["box"])) for spot in case["probes"]
        }}
        require(tiles == (tile_chunks, tile_chunks), "Player did not submit the expected TileAsset chunks and quads")
        require(receipt["emitters"] == entry["emitters"]["player"] == wanted, "production particle receipts differ from truth")
        for host, spots in (("editor", entry["editor"]), ("player", entry["player"]), ("between hosts", entry["host_comparison"]["probes"])):
            mismatches = [key for key, value in spots.items() if value["max_channel_delta"] > TOLERANCE]
            require(not mismatches, f"{host} region mismatch at {', '.join(mismatches)}")

    def reopened(self, entry, name, captures, editor_output):
        label = f"{name}-reopened"
        entry["editor_command"] = "editor-capture"
        require(captures[label] == captures[name], "reopened Editor scene, tick or emitter counts changed")
        frame = read_frame(editor_output / f"{label}.png")
        entry["editor_full_frame"] = delta(read_frame(editor_output / f"{name}.png"), frame)
        entry["player_replay"] = name
        require(entry["editor_full_frame"]["different_pixels"] == 0, "reopened Editor Game differs from its in-process capture")

    def contours(self, entry, code, receipt):
        entry["command"] = "editor-capture"
        entry["cases"] = receipt["cases"]
        require(code == 0 and receipt["failed"] == 0 and receipt["passed"] == 6, f"Editor exited {code} or reported failed checks")
        variants = ("TilemapSeam", "TilemapSeamRemoved", "TilemapSeamRestored", "TilemapSeamShadowsOff")
        entry["stages"] = stages = [receipt["contours"][name] for name in variants]
        require(len({stage["entity"] for stage in stages}) == 1, "live seam wall entity changed")
        revisions = [stage["actual"]["revisions"][0][1] for stage in stages]
        require(revisions[0] < revisions[1] < revisions[2] == revisions[3], f"unexpected owner outline revisions {revisions}")

    def compare_variants(self):
        def compare(entry, first, second, box=None, equal=True):
            entry.update(first=first, second=second, box=box, expected=("equal" if equal else "max channel delta >= 50"))
            for host in ("editor", "player"):
                a, b = self.frames[first][host], self.frames[second][host]
                entry[host] = delta(a.crop(box), b.crop(box)) if box else delta(a, b)
            for host in ("editor", "player"):
                value = entry[host]
                require(value["different_pixels"] == 0 if equal else value["max_channel_delta"] >= 50, f"{host}: unexpected control delta")
        variants = [
            ("same legacy pixels with active light", "Mixed", "MixedLegacyDefault", None, True),
            ("swapped painter overlap", "MixedLit", "MixedLitSwapped", (165, 75, 176, 86), False),
            ("erase clears the right shadow", "TilemapSeam", "TilemapSeamRemoved", (166, 69, 171, 72), False),
            ("erase preserves the left shadow", "TilemapSeam", "TilemapSeamRemoved", (150, 69, 155, 72), True),
            ("undo restores the full seam frame", "TilemapSeam", "TilemapSeamRestored", None, True),
            ("shadow switch brightens the remaining occlusion", "TilemapSeamRestored", "TilemapSeamShadowsOff", (156, 69, 164, 72), False),
        ]
        for label, *args in variants:
            self.check(label, lambda entry: compare(entry, *args))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--editor", type=Path)
    parser.add_argument("--player", type=Path)
    parser.add_argument("--build-id", help="Expected compiled-in identity (defaults to checkout SHA)")
    parser.add_argument("--output", type=Path, default=EVIDENCE / uuid4().hex)
    parser.add_argument("--fixture-only", action="store_true", help="Check the authored fixture and independent truth without starting either host")
    parser.add_argument("--keep-captures", action="store_true", help="Keep PNGs, logs and the disposable fixture project for diagnosis")
    args = parser.parse_args()
    if not args.fixture_only and (args.editor is None or args.player is None):
        parser.error("provide --editor and --player, or use --fixture-only")
    output = args.output.resolve()
    require(output.is_relative_to(EVIDENCE.resolve()) and output != EVIDENCE.resolve(), f"output must be a new subdirectory of {EVIDENCE}")
    output.mkdir(parents=True, exist_ok=False)
    scratch = output / "captures"
    scratch.mkdir()
    run = Acceptance(scratch, truth())
    try:
        run.report["fixtures"] = static_fixture(run.cases)
        if args.fixture_only:
            run.report.update(status="fixture checks passed", native="not run", gpu="not run")
        else:
            run.run(args.editor.resolve(strict=True), args.player.resolve(strict=True), args.build_id or run.report["checkout"])
            results = run.report["results"]
            run.report["passed"] = sum(entry["status"] == "passed" for entry in results.values())
            run.report["failed"] = len(results) - run.report["passed"]
            require(run.report["failed"] == 0, f"{run.report['failed']} matrix checks failed")
            run.report["status"] = "passed"
    except (AssertionError, OSError, ValueError, KeyError, subprocess.SubprocessError) as error:
        run.report.update(status="failed", error=str(error))
        raise
    finally:
        write_json(output / "summary.json", run.report)
        if not args.keep_captures:
            shutil.rmtree(scratch)
        print(f"{run.report['status']}; receipt {output / 'summary.json'}")


if __name__ == "__main__":
    try:
        main()
    except (AssertionError, OSError, ValueError, KeyError, subprocess.SubprocessError) as error:
        sys.exit(f"Particle lighting acceptance failed: {error}")
