"""Verify the fixed 2D lighting fixture and compare Editor/Player Release captures."""

import argparse
from collections import Counter
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
from uuid import NAMESPACE_URL, UUID, uuid4, uuid5

from PIL import Image


ROOT = Path(__file__).resolve().parents[1]
PACK = Path("assets/lighting-2d-mvp")
SHEET = PACK / "Textures/lighting_sheet.png"
ATLAS = PACK / "Atlases/LightingMvp.spriteatlas.ron"
SCENES = PACK / "scenes"
EVIDENCE = ROOT / "tmp/docs-artifacts/testing-batches/lighting-2d"
VARIANTS = ("Main", "TorchOff", "GlobalOff", "AllLightsOff", "OccluderMoved", "SelfShadowOn", "PixelPerfect", "DarkCanvas", "TilemapSeam")
WALL_TILE = PACK / "Tiles/Wall.tile.ron"
RGB_BLACK = (0, 0, 0)
RGBA_BLACK = (*RGB_BLACK, 255)
TRACE = "warn,me_gpu::device=info,me_render::sprite_assets=debug"
ANSI = re.compile(r"\x1b\[[0-9;]*m")


def require(ok, detail):
    if not ok:
        raise ValueError(detail)


def scene(name):
    return SCENES / f"{name}.mscene.ron"


def meta(path):
    return path.with_name(path.name + ".meta")


def read(path):
    return path.read_text(encoding="utf-8")


def guid(value, field):
    match = re.search(rf"\b{field}:\s*\(\(([\d, ]+)\)\)", value)
    require(match is not None, f"missing {field}")
    return UUID(bytes=bytes(int(part) for part in match[1].split(",")))


def image(path):
    with Image.open(path) as source:
        return source.convert("RGBA")


def fixture():
    assets = {SHEET: "Sprite", ATLAS: "SpriteAtlas", WALL_TILE: "Tile",
              **{scene(name): "Scene" for name in ("Main", "DarkCanvas", "TilemapSeam")}}
    for asset, kind in assets.items():
        require((ROOT / asset).is_file(), f"missing {asset}")
        sidecar = read(ROOT / meta(asset))
        require(f"importer: {kind}," in sidecar and guid(sidecar, "guid") ==
                uuid5(NAMESPACE_URL, "mengine/" + asset.as_posix()), f"wrong importer or unstable GUID: {asset}")
    sheet = image(ROOT / SHEET)
    require(sheet.size == (32, 16), f"sheet size {sheet.size}")
    for y in range(16):
        for x in range(32):
            expected = (255, 255, 255, 255) if x < 16 else (0, 255, 255, 255) if 20 <= x < 28 and 4 <= y < 12 else (0, 0, 0, 0)
            require(sheet.getpixel((x, y)) == expected, f"sheet texel ({x},{y})")
    sprite = read(ROOT / meta(SHEET))
    for token in ("pixels_per_unit: 16.0", "filter_mode: Nearest", "srgb: true", "mode: Multiple", "next_slice_id: 3",
                  'id: 1, name: "WhiteTile", rect_px: (0, 0, 16, 16)', 'id: 2, name: "CutoutCross", rect_px: (16, 0, 16, 16)',
                  "border: Some((4.0, 4.0, 4.0, 4.0))"):
        require(token in sprite, f"missing Sprite setting {token}")
    require(sprite.count("pivot: Some((0.5, 0.5))") == 2, "slice pivots changed")
    require(f'Folder(path: "{SHEET.parent.as_posix()}")' in read(ROOT / ATLAS), "atlas must include the fixture sheet")
    main = read(ROOT / scene("Main"))
    dark = read(ROOT / scene("DarkCanvas"))
    seam = read(ROOT / scene("TilemapSeam"))
    expected_guid = guid(sprite, "guid")
    for text, count in ((main, 6), (dark, 1), (seam, 1)):
        refs = re.findall(r"sprite_guid:\s*Some\(\(\(([\d, ]+)\)\)\)", text)
        require(len(refs) == count and all(UUID(bytes=bytes(int(part) for part in ref.split(","))) == expected_guid for ref in refs)
                and text.count(f'sprite_path: "{SHEET.as_posix()}"') == count, "scene used unknown Sprite reference")
        ids = re.findall(r"stable_id:\s*(\d+)", text)
        require(len(ids) == len(set(ids)), "duplicate stable entity IDs")
    require("intensity: 0.0" in dark and all(f"render_mode: {mode}" in dark for mode in
            ("WorldSpace", "ScreenSpaceCamera", "ScreenSpaceOverlay")), "dark scene Canvas modes")
    require(main.count("light_2d: Some") == 2 and main.count("shadow_caster_2d: Some") == 1 and "light_mode: Unlit" in main,
            "Main authoring light/caster counts")
    tile = read(ROOT / WALL_TILE)
    require(guid(tile, "sprite_guid") == expected_guid and "sprite_slice_id: 1" in tile and "collision: SolidCell" in tile,
            "wall tile binding or collision changed")
    require(guid(seam, "tile_guid") == guid(read(ROOT / meta(WALL_TILE)), "guid") and "shape: TilemapSolidCells" in seam
            and "coord: (-1, 0), cells: [(index: 15" in seam and "coord: (0, 0), cells: [(index: 0" in seam,
            "tilemap fixture no longer straddles the chunk seam")
    print("Lighting 2D fixture: 6 asset/sidecar pairs, 2 stable slices, 512 RGBA texels, 3 scene documents")


def pixel(frame, point, want):
    got = frame.getpixel(tuple(point))
    require(got[3] == 255 and all(abs(a - b) <= (b not in (0, 255)) for a, b in zip(got, want)),
            f"({point[0]},{point[1]}) got {got}, expected {tuple(want)}")


def sample_table(frame, samples, index):
    require(frame.size == (320, 180), f"expected 320x180, got {frame.size}")
    failures = []
    for point, colors in samples:
        try:
            pixel(frame, point, colors[index])
        except ValueError as error:
            failures.append(str(error))
    require(not failures, " | ".join(failures))


def pixel_camera(frame, reference, samples, size):
    require(frame.size == size, f"expected {size}, got {frame.size}")
    if size == (1280, 720):
        for (x, y), _ in samples[:-1]:
            require(frame.getpixel((4*x + 2, 4*y + 2)) == reference.getpixel((x, y)), f"4x center differs from Main at ({x},{y})")
        for y in range(62, 78):
            for x in range(144, 160):
                block = frame.crop((4*x, 4*y, 4*x + 4, 4*y + 4))
                corners = block.getextrema()
                require(all(lo == hi for lo, hi in corners), f"4x nonidentical RGBA block at ({x},{y})")
    else:
        for at, color in (((513, 385), (137, 137, 137)), ((40, 28), (0, 255, 0)), ((900, 20), RGB_BLACK)):
            pixel(frame, at, color)
        bands = ((0, 0, 1024, 16), (0, 16, 16, 40), (64, 16, 1024, 40), (0, 40, 1024, 114),
                 (0, 114, 32, 654), (992, 114, 1024, 654), (0, 654, 1024, 768))
        for band in bands:
            require(frame.crop(band).getextrema() == tuple((v, v) for v in RGBA_BLACK), f"nonblack letterbox in {band}")


class Run:
    def __init__(self, output, binaries):
        self.output = output
        self.binaries = binaries
        self.project = output / "editor/project"
        self.results = {}
        self.gpu = {}
        self.passes = {}
        self.versions = {}
        self.env = dict(os.environ, RUST_LOG=TRACE)

    def case(self, name, action):
        try:
            action()
            self.results[name] = {"status": "passed"}
            print(f"{name}: passed")
        except (OSError, ValueError, KeyError, IndexError) as error:
            self.results[name] = {"status": "failed", "point": str(error)}
            print(f"{name}: failed: {error}")

    def skip(self, name, reason):
        self.results[name] = {"status": "skipped", "point": reason}
        print(f"{name}: skipped: {reason}")

    def invoke(self, tag, role, *arguments):
        exe = self.binaries[role]
        with (self.output / f"{tag}.log").open("w", encoding="utf-8") as log:
            process = subprocess.run([str(exe), *map(str, arguments)], cwd=ROOT, env=self.env,
                                     stdout=log, stderr=subprocess.STDOUT, check=False)
        require(process.returncode == 0, f"{tag} exit {process.returncode}, see {tag}.log")
        return ANSI.sub("", read(self.output / f"{tag}.log"))

    def provenance(self):
        for role, exe in self.binaries.items():
            with exe.open("rb") as stream:
                digest = hashlib.file_digest(stream, "sha256").hexdigest()
            self.versions[role] = {"path": str(exe), "sha256": digest,
                                   "engine_info": self.invoke(f"version-{role}", role, "--engine-info").strip()}

    def capture(self, tag, path=None, size=(320, 180), *, project=None, role="player", debug=False):
        args = ["--project", project or self.project, "--frames", "0", "--width", size[0], "--height", size[1],
                "--headless-capture", self.output / f"{tag}.png"]
        if path is not None:
            args.extend(("--scene", path))
        if debug:
            args.extend(("--frame-debug-capture", self.output / f"{tag}-debug"))
        log = self.invoke(tag, role, *args)
        device = next((line.split("initialized single GpuDevice", 1)[1].strip() for line in log.splitlines()
                       if "initialized single GpuDevice" in line), "")
        require("backend=" in device, f"{tag}: missing real GPU backend in capture log")
        self.gpu[tag] = device
        frame = image(self.output / f"{tag}.png")
        require(frame.size == size, f"{tag} output is {frame.size}, expected {size}")
        return frame, log

    def bindings(self, log, mode):
        sheet_guid = str(guid(read(ROOT / meta(SHEET)), "guid"))
        atlas_guid = str(guid(read(ROOT / meta(ATLAS)), "guid"))
        for slice_id in ("1", "2"):
            bound = [line for line in log.splitlines() if "Sprite " in line and f"source_guid={sheet_guid}" in line
                     and re.search(rf"\bslice={slice_id}\b", line)]
            require(any(f"Sprite {mode} binding" in line and (mode != "atlas" or f"atlas={atlas_guid}" in line) for line in bound)
                    and not any(f"Sprite {'source' if mode == 'atlas' else 'atlas'} binding" in line for line in bound),
                    f"slice {slice_id} did not use the expected {mode} binding")

    def saved_guid(self):
        ids = [guid(read(self.project / meta(scene(name))), "guid") for name in VARIANTS]
        require(len(set(ids)) == len(ids), "scene sidecars reused a GUID")
        require(ids[0] == guid(read(ROOT / meta(scene("Main"))), "guid"), "Main save changed its fixed GUID")

    def frame_debug(self):
        for tag, active in (("source-Main", True), ("source-AllLightsOff", False)):
            report = read(self.output / f"{tag}-debug/report.ron")
            groups = re.split(r"\n\s*pass_label:\s*", report)[1:]
            lightmaps = [group.split("depth_target:", 1)[0] for group in groups if group.startswith('"lightmap_2d",')]
            counts = Counter(re.findall(r'\bpipeline_label:\s*"(light_2d_shadow_stencil|light_2d_accumulate)"', report))
            counts["lightmap_2d"] = len(lightmaps)
            self.passes[tag] = dict(counts)
            for name in ("lightmap_2d", "light_2d_shadow_stencil", "light_2d_accumulate"):
                require(bool(counts[name]) == active, f"{tag}: got {counts[name]} Frame Debugger entries for {name}")
            for target in lightmaps:
                require('format: "Rgba16Float"' in target and "inspectable: true" in target,
                        f"{tag}: lightmap color attachment was not inspectable Rgba16Float")

    def legacy(self):
        self.case("Legacy Canvas Editor", lambda: self.invoke(
            "legacy-editor-canvas", "editor", "--nographics", "--verify-canvas-editor", self.output / "legacy-editor"))
        comparisons = {
            "legacy-canvas": Path("assets/canvas-2d-mvp/scenes/Main.mscene.ron"),
            "legacy-atlas": Path("assets/sprite-atlas-pixel-perfect/scenes/Main.mscene.ron"),
            "legacy-v11": Path("assets/script-lifecycle-mvp/scenes/LegacyV11.mscene.bin"),
            "legacy-3d": None,
        }
        if "baseline" not in self.binaries:
            for name in comparisons:
                self.skip(name, "--baseline-player is required for byte-for-byte regression comparison")
            return
        project = self.output / "legacy-project"
        for pack in ("canvas-2d-mvp", "sprite-atlas-pixel-perfect", "script-lifecycle-mvp"):
            shutil.copytree(ROOT / "assets" / pack, project / "assets" / pack)
        v11_input = project / comparisons["legacy-v11"]
        v11_bytes = (ROOT / "crates/me-scene/tests/fixtures/legacy-v11.bin").read_bytes()
        require(v11_bytes.startswith(b"MSCENE11"), "script migration fixture is not MSCENE11")
        v11_input.write_bytes(v11_bytes)
        self.case("Legacy atlas bake", lambda: self.invoke("legacy-cook", "cli", "cook", project))

        def compare(name, path):
            v11 = name == "legacy-v11"
            size = (320, 180) if v11 else (1280, 720)
            a, _ = self.capture(f"{name}-baseline", path, size, project=project, role="baseline")
            b, _ = self.capture(f"{name}-candidate", path, size, project=project, debug=v11)
            if v11:
                require(v11_input.read_bytes() == v11_bytes, "opening the v11 scene changed the input archive")
                require("lightmap_2d" not in read(self.output / f"{name}-candidate-debug/report.ron"),
                        "v11 zero-light scene ran a lightmap pass")
            require(self.gpu[f"{name}-baseline"] == self.gpu[f"{name}-candidate"], f"{name}: GPU adapter or backend changed")
            require(a.tobytes() == b.tobytes(), f"{name}: output differs from baseline")
        for name, path in comparisons.items():
            self.case(name, lambda: compare(name, path))


def integration(run):
    run.case("Binary provenance", run.provenance)
    summary_path = run.output / "editor/summary.json"

    def editor_verification():
        run.invoke("editor", "editor", "--nographics", "--verify-lighting-2d", run.output / "editor")
        require(summary_path.is_file(), "Editor exited without writing its lighting verification report")
    run.case("Editor authoring and viewport verification", editor_verification)
    run.case("Saved scene GUIDs", run.saved_guid)
    try:
        editor = json.loads(read(summary_path))
        cases, samples = editor["sample_cases"], editor["samples"]
        require(cases == list(VARIANTS[:6]) and len(samples) == 10, "invalid Editor sample table")
    except (OSError, ValueError, KeyError) as error:
        run.case("Editor sample table", lambda: require(False, str(error)))
        return
    run.gpu["editor"] = editor["gpu"]
    for case in editor["cases"]:
        run.results[f"Editor {case['name']}"] = {"status": "passed" if case["passed"] else "failed", "point": case["error"]}

    def source(name, index):
        frame, log = run.capture(f"source-{name}", scene(name), debug=name in ("Main", "AllLightsOff"))
        sample_table(frame, samples, index)
        run.bindings(log, "source")
    for index, name in enumerate(cases):
        run.case(f"Player {name} source", lambda: source(name, index))
    run.case("Player lighting pass and zero-light bypass", run.frame_debug)

    def dark():
        frame, _ = run.capture("dark-canvas", scene("DarkCanvas"))
        for at, rgb in editor["dark_canvas_samples"]:
            pixel(frame, at, rgb)
        require(frame.tobytes() == image(run.output / "editor/DarkCanvas.png").tobytes(), "dark Canvas host images differ")
    run.case("Player Canvas modes under zero intensity", dark)

    def seam():
        frame, _ = run.capture("tilemap-seam", scene("TilemapSeam"))
        for at, rgb in editor["tilemap_seam_samples"]:
            pixel(frame, at, rgb)
    run.case("Player Tilemap solid-cell shadow across chunks", seam)

    def cook():
        log = run.invoke("cook", "cli", "cook", run.project)
        require("Sprite Atlas catalog: 1 atlas(es), 1 page(s)" in log, "cook did not publish the single fixture page")
    run.case("Cook fixture atlas", cook)

    def atlas():
        frame, log = run.capture("atlas-Main", scene("Main"))
        sample_table(frame, samples, 0)
        run.bindings(log, "atlas")
        source_frame = image(run.output / "source-Main.png")
        for at, _ in samples:
            a, b = source_frame.getpixel(tuple(at)), frame.getpixel(tuple(at))
            require(all(abs(x - y) <= 1 for x, y in zip(a, b)), f"bake changed pixel {at}: {a} to {b}")
        pixel(frame, (90, 124), RGB_BLACK)
    run.case("Player baked atlas bindings and transparency", atlas)

    def camera(size):
        frame, _ = run.capture(f"pixel-{size[0]}x{size[1]}", scene("PixelPerfect"), size)
        reference = image(run.output / "atlas-Main.png")
        pixel_camera(frame, reference, samples, size)
    run.case("Player integer 4x blocks", lambda: camera((1280, 720)))
    run.case("Player integer 3x letterbox and Overlay", lambda: camera((1024, 768)))
    run.legacy()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--fixture-only", action="store_true", help="check fixed asset/sidecar structure and pixels without engine binaries")
    parser.add_argument("--bin-dir", type=Path, default=ROOT / "target/release", help="directory containing the integrated candidate binaries")
    parser.add_argument("--baseline-player", type=Path, help="Player binary from before the 2D lighting change")
    args = parser.parse_args()
    if args.fixture_only:
        fixture()
        return 0
    suffix = ".exe" if os.name == "nt" else ""
    binaries = {role: (args.bin_dir / f"me-{role}{suffix}").resolve() for role in ("editor", "player", "cli")}
    if args.baseline_player:
        binaries["baseline"] = args.baseline_player.resolve()
    output = EVIDENCE / f"run-{uuid4().hex}"
    output.mkdir(parents=True)
    run = Run(output, binaries)
    run.case("Fixture structure", fixture)
    try:
        integration(run)
    except (OSError, ValueError, KeyError) as error:
        run.case("Integration", lambda: require(False, str(error)))
    counts = Counter(result["status"] for result in run.results.values())
    summary = {key: counts[key] for key in ("passed", "failed", "skipped")}
    (output / "summary.json").write_text(json.dumps(dict(summary, results=run.results, gpu=run.gpu, passes=run.passes, versions=run.versions),
                                                        indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(f"Lighting 2D: {counts['passed']} passed, {counts['failed']} failed, {counts['skipped']} skipped. {output.relative_to(ROOT)}/summary.json")
    return int(counts["failed"] > 0 or counts["skipped"] > 0)


if __name__ == "__main__":
    raise SystemExit(main())
