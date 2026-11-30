"""Run the Tilemap Editor/Player acceptance suite against one Release candidate."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tomllib
from uuid import UUID, uuid4

from PIL import Image


PACK = Path("assets/tilemap-grid")
MAIN = PACK / "scenes/Main.mscene.ron"
PIXEL = PACK / "scenes/Pixel.mscene.ron"
CANVAS = Path("assets/canvas-2d-mvp/scenes/Main.mscene.ron")
RED_TILE = PACK / "Tiles/Red.tile.ron"
SWATCH = PACK / "Textures/Swatches.png"
GREEN_SPRITE = PACK / "Textures/Green.png"
BLUE_TILE = PACK / "Tiles/Blue.tile.ron"
ATLAS = PACK / "Fixture.spriteatlas.ron"
EVIDENCE = Path("tmp/docs-artifacts/testing-batches/tilemap-grid")
RED_GUID = "3f2df26d-efe4-5a8c-90e3-a323dca29bc5"
BLUE_GUID = "e60d3a6e-af8c-5492-a17e-edea245bc299"
SPRITE_GUID = "d30e5ec9-8434-504b-9a81-b4167d613d1c"
RED, GREEN, BLUE, BLACK = (255, 0, 0), (0, 255, 0), (0, 0, 255), (0, 0, 0)
POINTS = {
    (28, 86): BLUE, (36, 86): RED, (156, 86): BLUE, (164, 86): GREEN,
    (284, 86): RED, (292, 86): RED, (28, 94): RED, (164, 94): RED,
    (284, 94): RED, (292, 94): BLACK,
}
LETTERBOX_POINTS = ((0, 384), (31, 384), (992, 384), (512, 113), (512, 654))
EDITOR_CASES = tuple(f"TP-{number:02}" for number in range(1, 13))
RUNTIME_CASES = ("BUILD", "EDITOR", *EDITOR_CASES, *(f"PL-{n:02}" for n in range(1, 8)), "REG-01", "ARC-01", "GPU-01", "PROVENANCE")


class VerificationError(Exception):
    pass


def check(condition, detail):
    if not condition:
        raise VerificationError(detail)


def sidecar(path):
    return path.with_name(path.name + ".meta")


def sha256(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def fixture_guid(text, field):
    match = re.search(rf"\b{field}:\s*\(\(([\d, ]+)\)\)", text)
    check(match is not None, f"missing fixture {field}")
    return str(UUID(bytes=bytes(int(byte) for byte in match[1].split(","))))


def verify_fixture(checkout):
    assets = {
        MAIN: "Scene", PIXEL: "Scene", RED_TILE: "Tile", BLUE_TILE: "Tile",
        SWATCH: "Sprite", GREEN_SPRITE: "Sprite", ATLAS: "SpriteAtlas",
    }
    tracked = subprocess.run(["git", "ls-files", "-z", "--", str(PACK.as_posix())],
                             cwd=checkout, check=True, capture_output=True, text=True)
    expected = {path.as_posix() for asset in assets for path in (asset, sidecar(asset))}
    check(set(tracked.stdout.rstrip("\0").split("\0")) == expected, "fixture index must contain seven asset/sidecar pairs")
    guids, metas = {}, {}
    for asset, importer in assets.items():
        check((checkout / asset).is_file(), f"missing fixture asset {asset}")
        meta = (checkout / sidecar(asset)).read_text(encoding="utf-8")
        check(re.search(rf"\bimporter:\s*{importer},", meta), f"{asset} importer differs from {importer}")
        metas[asset] = meta
        guids[asset] = fixture_guid(meta, "guid")
    check(len(set(guids.values())) == len(assets), "fixture sidecar GUID collision")
    check((guids[RED_TILE], guids[BLUE_TILE], guids[SWATCH]) == (RED_GUID, BLUE_GUID, SPRITE_GUID), "fixture GUID changed")
    for asset, slice_id in ((RED_TILE, 3), (BLUE_TILE, 7)):
        authored = (checkout / asset).read_text(encoding="utf-8")
        check(fixture_guid(authored, "sprite_guid") == SPRITE_GUID and f"sprite_slice_id: {slice_id}," in authored,
              f"{asset} SpriteKey mismatch")
    swatches = metas[SWATCH]
    check("filter_mode: Nearest" in swatches and re.findall(r"\(id: (\d+),", swatches) == ["3", "7"],
          "Swatches sampling or slice IDs changed")
    for asset, size, points in (
        (SWATCH, (16, 8), {(4, 4): RED, (12, 4): BLUE}),
        (GREEN_SPRITE, (8, 8), {(4, 4): GREEN}),
    ):
        with Image.open(checkout / asset) as image:
            pixels = image.convert("RGBA")
            check(pixels.size == size and all(pixels.getpixel(point) == (*color, 255) for point, color in points.items()),
                  f"{asset} fixed colors or size changed")


class Run:
    def __init__(self, checkout, output, binaries):
        self.checkout = checkout
        self.output = output
        self.binaries = binaries
        self.case = "setup"
        self.summary = []
        self.commands = []
        self.adapter = None
        temp = output / "temp"
        temp.mkdir()
        self.env = {**os.environ, "TEMP": str(temp), "TMP": str(temp), "TMPDIR": str(temp)}

    def begin(self, case):
        self.case = case

    def passed(self, detail):
        self.summary.append({"case": self.case, "result": "PASS", "detail": detail})
        print(f"{self.case} PASS {detail}", flush=True)

    def command(self, name, exe, *args, failure=False, timeout=300):
        log = self.output / f"{name}.log"
        argv = [str(exe), *map(str, args)]
        receipt = {"case": self.case, "argv": argv, "cwd": str(self.checkout), "log": log.name,
                   "expect_nonzero": failure, "exit_code": None}
        self.commands.append(receipt)
        with log.open("wb") as stream:
            completed = subprocess.run(argv, cwd=self.checkout, stdout=stream,
                                       stderr=subprocess.STDOUT, timeout=timeout, env=self.env, check=False)
        receipt["exit_code"] = completed.returncode
        text = log.read_text(encoding="utf-8", errors="replace")
        if name == "editor":
            for case, status, detail in re.findall(r"^(TP-\d\d) (PASS|FAIL)\b([^\r\n]*)", text, re.MULTILINE):
                self.summary.append({"case": case, "result": status, "detail": detail.strip()})
        if (completed.returncode != 0) != failure:
            marker = next((line for line in text.splitlines() if re.search(r"TP-\d\d FAIL", line)), "")
            check(False, f"{name} exit={completed.returncode} {marker.strip()} ({log.name})")
        return completed.returncode, text

    def capture(self, label, project, scene=MAIN, size=(320, 180), *, failure=False, extra=()):
        png = self.output / f"{label}.png"
        exit_code, text = self.command(
            label, self.binaries["me-player"], "--project", project, "--scene", scene,
            "--width", size[0], "--height", size[1], *extra, "--headless-capture", png,
            failure=failure,
        )
        check(not png.exists() if failure else png.is_file(), f"{label} exit={exit_code}, PNG exists={png.exists()}")
        if not failure:
            if scene != CANVAS:
                adapter = gpu_line(text, "Tilemap Player")
                check(adapter == self.adapter, f"GPU differs: Editor {self.adapter!r}, Player {adapter!r}")
            with Image.open(png) as image:
                check(image.size == size, f"{label} PNG dimensions {image.size} != {size}")
        return png, text

    def pixels(self, png, *, integer=False):
        expected = POINTS if not integer else {
            **{(32 + 3 * x, 114 + 3 * y): color for (x, y), color in POINTS.items()},
            **dict.fromkeys(LETTERBOX_POINTS, BLACK),
        }
        with Image.open(png) as image:
            rgba = image.convert("RGBA")
            for point, color in expected.items():
                actual = rgba.getpixel(point)
                check(actual == (*color, 255), f"{png.name} {point}: got {actual}, expected RGB {color}")
        return len(expected)


def gpu_line(log, label):
    match = re.search(rf"^{re.escape(label)} GPU (.+) / (\S+) \(", log, re.MULTILINE)
    check(match is not None, f"missing {label} GPU adapter/backend receipt")
    return match.group(1), match.group(2)


def verify_build(run, result, expected_build):
    run.begin("BUILD")
    build_ids = set()
    for name, role in (("me-editor", "Editor"), ("me-player", "Player"), ("me-cli", "Cli")):
        _, log = run.command(f"{name}-info", run.binaries[name], "--engine-info", timeout=30)
        info = re.search(r'\bengine_version:\s*"([^"]+)",\s*build_id:\s*"([^"]+)",\s*host_os:\s*"([^"]+)",'
                         r'\s*host_arch:\s*"([^"]+)",\s*role:\s*(\w+)', log)
        check(info is not None, f"{name} is missing its engine identity")
        version, build_id, host, arch, reported_role = info.groups()
        check(version == result["workspace_version"] and reported_role == role, f"{name} version or role differs")
        result["binaries"][name].update({"engine_version": version, "build_id": build_id, "host": host, "arch": arch})
        build_ids.add((build_id, host, arch))
    check(len(build_ids) == 1, "Editor, Player and CLI report different builds")
    result["build_number"] = next(iter(build_ids))[0]
    check(expected_build is None or result["build_number"] == expected_build, f"engine build differs from --build-number {expected_build}")
    run.passed(result["build_number"])


def verify_tile_stats(log, route):
    match = re.search(
        r"^Tilemap submission: visible=(\d+) culled=(\d+) uploaded=(\d+) quads=(\d+) batches=(\d+) world_quads=(\d+)\b",
        log, re.MULTILINE,
    )
    check(match is not None, "missing Tilemap Player GPU submission/asset receipt")
    visible, culled, uploaded, quads, segments, world_quads = map(int, match.groups())
    check((visible, culled, uploaded, quads, segments) == (8, 1, 8, 40, 8),
          f"GPU counts visible/culled/uploaded/quads/segments={match.groups()[:5]}")
    check(world_quads - quads == 2, f"expected two world Sprite quads in the mixed stream, got {world_quads - quads}")
    expected = {"source": (2, 0, 0), "atlas": (0, 2, 0), "fallback": (0, 0, 2)}
    assets = re.search(r"^Tilemap Player assets: source=(\d+) atlas=(\d+) fallback=(\d+)$", log, re.MULTILINE)
    check(assets is not None and tuple(map(int, assets.groups())) == expected[route], f"{route} resolved key counts")
    sprite_pattern = (
        r"^Tilemap Player sprite: guid=([0-9a-f-]+) slice=(\d+) mode=(\w+) "
        r"binding=(\d+)/(\d+) slot=(\d+) tile=([0-9a-f-]+)"
        r"(?: atlas=([0-9a-f-]+)/(\S+) digest=([0-9a-f]+) page=(\d+))?$"
    )
    mappings = re.findall(sprite_pattern, log, re.MULTILINE)
    resolved = {(guid, int(slice_id), mode, tile_guid) for guid, slice_id, mode, _, _, _, tile_guid, *_ in mappings}
    check(len(mappings) == 2 and resolved == {(SPRITE_GUID, 3, route, RED_GUID), (SPRITE_GUID, 7, route, BLUE_GUID)},
          f"{route} Tile → SpriteKey/mode mismatch")
    check(all(int(generation) > 0 for _, _, _, _, generation, *_ in mappings), "missing resident GPU binding generation")
    atlas_bindings = {tuple(record[7:]) for record in mappings}
    if route == "source":
        check(atlas_bindings == {("", "", "", "")}, "uncooked source associated with a published atlas")
    else:
        check(len(atlas_bindings) == 1 and all(next(iter(atlas_bindings))), f"{route} lacks one published atlas generation/page")
    if route == "atlas":
        check(len({tuple(record[3:6]) for record in mappings}) == 1, "atlas slices expected one resident GPU binding")
    elif route == "fallback":
        fallback = re.findall(r"^Tilemap Player fallback: tile=([0-9a-f-]+) reason=.*\bpage 0 missing:",
                              log, re.MULTILINE)
        check(sorted(fallback) == sorted((RED_GUID, BLUE_GUID)), "missing-page fallback reasons differ")
    return {(record[7], record[9], record[10]) for record in mappings}


def verify_fault(run, project, label, reason, identity):
    _, log = run.capture(label, project, failure=True)
    detail = log.lower()
    location_pattern = re.compile(r"\blayer\s+(.+),\s*cell\s*\((-?\d+),\s*(-?\d+)\)")
    locations = (location_pattern.search(line) for line in detail.splitlines()
                 if RED_GUID in line and identity in line and reason.search(line))
    location = next((match for match in locations if match is not None), None)
    check(location is not None, f"{label} lacks failure identity, reason or layer/cell in one diagnostic")
    x, y = map(int, location.groups()[1:])
    check((y == 0 and x in {-16, 0, 15, 16, 320}) or (y == -1 and -17 <= x <= 15),
          f"{label} references a cell without a red tile: ({x},{y})")
    run.passed("startup exit nonzero; referenced layer/cell; no PNG")


def move_pair(project, relative, name):
    old = project / relative
    new = old.with_name(name)
    old.rename(new)
    sidecar(old).rename(sidecar(new))


def frozen_archive_regression(run):
    run.begin("ARC-01")
    _, log = run.command("archive-tests", "cargo", "test", "--locked", "-p", "me-scene", "--lib",
                         "format::", "--", "--nocapture", timeout=600)
    match = re.search(r"test result: ok\. (\d+) passed; 0 failed", log)
    check(match is not None and int(match.group(1)) > 0, "scene archive tests did not run")
    tested = set(re.findall(r"^test (\S+) \.\.\. ok$", log, re.MULTILINE))
    for label in ("v6", "v7"):
        check(any(f"frozen_{label}_" in name for name in tested), f"frozen {label} compatibility test did not execute")
    check("format::tilemap_tests::tilemap_frozen_v2_through_v8_migrate_to_missing_components" in tested,
          "frozen v8 compatibility test did not execute")
    run.passed(f"{match.group(1)} scene format tests, including frozen v6 / v7 / MSCENE08")


def verify(run, run_targeted_tests):
    run.begin("EDITOR")
    editor_dir = run.output / "editor"
    _, editor_log = run.command("editor", run.binaries["me-editor"], "--nographics",
                                "--verify-tilemap-editor", editor_dir)
    completed = re.findall(r"^(TP-\d\d) PASS\b", editor_log, re.MULTILINE)
    check(sorted(completed) == list(EDITOR_CASES), f"incomplete Editor cases {completed!r}")
    run.adapter = gpu_line(editor_log, "Tilemap Editor")
    run.passed(f"12/12 cases; {run.adapter[0]} / {run.adapter[1]}")

    project = editor_dir / "project"
    run.begin("PL-01")
    png, source_log = run.capture("source", project)
    verify_tile_stats(source_log, "source")
    run.passed(f"{run.pixels(png)} source pixels; 8 visible / 1 culled / 40 quads / 8 segments")

    run.begin("PL-02")
    _, cook = run.command("cook", run.binaries["me-cli"], "cook", project, "--clean")
    check(re.search(r"Sprite Atlas catalog: 1 atlas\(es\), 1 page\(s\)", cook), "fixture cook did not yield one atlas page")
    png, atlas_log = run.capture("atlas", project)
    atlas_generation = verify_tile_stats(atlas_log, "atlas")
    run.passed(f"{run.pixels(png)} atlas pixels; 2 bound SpriteKeys")

    run.begin("PL-03")
    png, pixel_log = run.capture("integer-camera", project, PIXEL, (1024, 768))
    verify_tile_stats(pixel_log, "atlas")
    check("Tilemap Player pixel viewport: reference=320x180 rect=32,114,960,540 scale=3" in pixel_log,
          "missing actual integer-camera viewport receipt")
    run.passed(f"{run.pixels(png, integer=True)} pixels; scale 3, viewport (32,114,960,540)")

    run.begin("PL-04")
    verify_fault(run, editor_dir / "missing-tile/project", "missing-tile",
                 re.compile(r"missing (?:or non-regular )?tile (?:file|sidecar)"), "red.tile.ron")
    run.begin("PL-05")
    verify_fault(run, editor_dir / "missing-slice/project", "missing-slice",
                 re.compile(r"missing slice (?:id )?#?3\b"), f"{SPRITE_GUID} #3")
    run.begin("PL-06")
    png, fallback_log = run.capture("missing-page", editor_dir / "missing-page/project")
    fallback_generation = verify_tile_stats(fallback_log, "fallback")
    check(fallback_generation == atlas_generation, "missing-page fallback must identify the same atlas, content and page")
    run.passed(f"{run.pixels(png)} fallback pixels; 2 source fallbacks")

    run.begin("PL-07")
    relocated = run.output / "relocated" / "project"
    shutil.copytree(project / "assets", relocated / "assets")
    move_pair(relocated, RED_TILE, "Relocated.tile.ron")
    move_pair(relocated, SWATCH, "Relocated.png")
    png, relocated_log = run.capture("relocated", relocated)
    verify_tile_stats(relocated_log, "source")
    run.passed(f"{run.pixels(png)} pixels after moving both GUID pairs")

    run.begin("REG-01")
    _, overlay = run.command("overlay-regression", run.binaries["me-editor"], "--nographics",
                             "--verify-canvas-editor", run.output / "overlay-regression")
    check("Legacy 3D: PBR Showcase Calibration JSON scene entered Play and retained perspective rendering" in overlay,
          "legacy PBR scene did not retain perspective in Editor Play")
    canvas_project = run.output / "canvas-player" / "project"
    shutil.copytree(run.checkout / CANVAS.parts[0] / CANVAS.parts[1], canvas_project / CANVAS.parts[0] / CANVAS.parts[1])
    _, before = run.capture("canvas-before", canvas_project, CANVAS, (1280, 720))
    _, after = run.capture("canvas-after", canvas_project, CANVAS, (1280, 720), extra=("--simulate-click", "640,666"))
    check("capture OK" in before and "capture OK" in after, "missing Canvas Player completion")
    with Image.open(run.output / "canvas-before.png") as initial, Image.open(run.output / "canvas-after.png") as clicked:
        r0, g0, b0 = initial.convert("RGB").getpixel((625, 367))
        r1, g1, b1 = clicked.convert("RGB").getpixel((625, 367))
        check(b0 > r0 and g0 > r0 and r1 > b1 and g1 > b1, "Canvas click did not turn cyan sample to amber")
    run.passed("Editor Overlay/save/Play/Stop, legacy 3D, and Player Canvas click")

    if run_targeted_tests:
        frozen_archive_regression(run)
        run.begin("GPU-01")
        _, log = run.command("ordered-gpu-pages", "cargo", "test", "--locked", "-p", "me-gpu", "--test", "ordered_quad",
                             "cached_quads_keep_gpu_page_order_and_reuse_in_flight_uploads", "--", "--exact", "--nocapture", timeout=600)
        check("1 passed; 0 failed" in log, "ordered persistent GPU draw test did not complete")
        run.passed("persistent ordered GPU draw with A→B→A binding pages")
    else:
        for case in ("ARC-01", "GPU-01"):
            run.summary.append({"case": case, "result": "PENDING", "detail": "Targeted Cargo tests skipped explicitly"})


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo", type=Path, default=Path(__file__).resolve().parent.parent)
    parser.add_argument("--binary-dir", type=Path, help="Directory with all three fixed candidate binaries")
    for name in ("editor", "player", "cli"):
        parser.add_argument(f"--{name}", type=Path, help=f"Explicit fixed candidate me-{name} binary")
    parser.add_argument("--candidate", help="Expected candidate Git SHA (full or short)")
    parser.add_argument("--build-number", help="Expected MENGINE_BUILD_ID reported by all three binaries")
    parser.add_argument("--evidence-root", type=Path, help="Main checkout tmp/docs-artifacts/testing-batches/tilemap-grid")
    parser.add_argument("--fixture-only", action="store_true", help="Check fixed asset pairs and source samples without running binaries")
    parser.add_argument("--skip-targeted-tests", action="store_true", help="Skip supplemental scene archive and ordered GPU-page Cargo probes")
    args = parser.parse_args()
    checkout = args.repo.resolve()
    explicit = {"me-editor": args.editor, "me-player": args.player, "me-cli": args.cli}
    binaries = {}
    if not args.fixture_only:
        if not (args.binary_dir or all(explicit.values())):
            parser.error("runtime acceptance requires --binary-dir or all of --editor/--player/--cli")
        if args.binary_dir and any(explicit.values()):
            parser.error("use --binary-dir or explicit executable paths")
        suffix = ".exe" if os.name == "nt" else ""
        binaries = {name: (path or (args.binary_dir / (name + suffix))).resolve() for name, path in explicit.items()}
    evidence = (args.evidence_root or checkout / EVIDENCE).resolve()
    if not any(path.parts[-len(EVIDENCE.parts):] == EVIDENCE.parts for path in (evidence, *evidence.parents)):
        parser.error(f"--evidence-root must be under {EVIDENCE.as_posix()}")
    output = evidence / f"acceptance-{uuid4().hex}"
    if os.name == "nt" and not str(output).startswith("\\\\?\\"):
        # Combined acceptance runs may nest this output below their own evidence directory.
        absolute = str(output)
        output = Path("\\\\?\\UNC\\" + absolute[2:] if absolute.startswith("\\\\") else "\\\\?\\" + absolute)
    output.mkdir(parents=True)
    run = Run(checkout, output, binaries)
    result = {"mode": "fixture-only" if args.fixture_only else "headless Editor UI replay and native Player offscreen capture",
              "expected_build_number": args.build_number,
              "desktop_pending": ["cross-window mouse capture and release", "Alt+Tab", "physical splitter drag",
                                  "Chinese IME", "mixed DPI", "native presentation"]}
    try:
        revision = subprocess.run(["git", "rev-parse", "HEAD"], cwd=checkout, check=True, capture_output=True, text=True)
        tracked = subprocess.run(["git", "status", "--porcelain", "--untracked-files=no"], cwd=checkout,
                                 check=True, capture_output=True, text=True)
        result["candidate"] = revision.stdout.strip()
        result["tracked_changes"] = tracked.stdout.splitlines()
        result["workspace_version"] = tomllib.loads((checkout / "Cargo.toml").read_text(encoding="utf-8"))["workspace"]["package"]["version"]
        if args.candidate:
            check(re.fullmatch(r"[0-9a-fA-F]{7,40}", args.candidate) and result["candidate"].startswith(args.candidate.lower()),
                  f"checkout HEAD differs from --candidate {args.candidate}")
        check(not tracked.stdout.strip(), "acceptance requires the fixed, committed integration checkout")
        result["binaries"] = {name: {"path": str(path), "sha256": sha256(path)} for name, path in binaries.items()}
        fingerprints = " ".join(f"{name}={data['sha256'][:12]}" for name, data in result["binaries"].items())
        print(f"candidate {result['candidate'][:12]} {fingerprints}\nevidence {output}", flush=True)
        run.begin("FIXTURE")
        verify_fixture(checkout)
        run.passed("7 asset/sidecar pairs, fixed GUIDs, SpriteKeys, nearest textures and opaque samples")
        if not args.fixture_only:
            verify_build(run, result, args.build_number)
            verify(run, not args.skip_targeted_tests)
            run.begin("PROVENANCE")
            check(all(sha256(path) == result["binaries"][name]["sha256"] for name, path in binaries.items()),
                  "a fixed candidate executable changed during acceptance")
            current = subprocess.run(["git", "rev-parse", "HEAD"], cwd=checkout, check=True, capture_output=True, text=True)
            check(current.stdout.strip() == result["candidate"], "candidate checkout changed during acceptance")
            run.passed("candidate HEAD and executable SHA-256 values unchanged")
        return 0
    except (VerificationError, OSError, ValueError, subprocess.SubprocessError) as error:
        run.summary.append({"case": run.case, "result": "FAIL", "detail": str(error)})
        print(f"{run.case} FAIL {error}", file=sys.stderr)
        return 1
    finally:
        result["adapter"] = run.adapter
        recorded = {item["case"] for item in run.summary}
        for case in RUNTIME_CASES:
            if case not in recorded:
                run.summary.append({"case": case, "result": "PENDING", "detail": "Case did not execute"})
        result["cases"] = run.summary
        result["commands"] = run.commands
        (output / "summary.json").write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    sys.exit(main())
