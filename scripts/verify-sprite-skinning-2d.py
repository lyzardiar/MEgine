#!/usr/bin/env python3
"""Verify Sprite Skin 2D with the three binaries built for one Release candidate."""

import argparse
from collections import Counter
import hashlib
import json
import math
import os
from pathlib import Path
import re
import shutil
import subprocess
from uuid import uuid4

from PIL import Image


ROOT = Path(__file__).resolve().parents[1]
PACK = Path("assets/sprite-skinning-2d")
OUTPUT = ROOT / "tmp/docs-artifacts/testing-batches/sprite-skinning-2d"
SOURCE = PACK / "Sprites/TwoJointArm.png"
RIG = PACK / "Rigs/TwoJointArm.spriterig.ron"
CLIP = PACK / "Animations/ArmBend.anim2d.ron"
ATLAS = PACK / "Skinning.spriteatlas.ron"
FRAMES = (0, 15, 30)
WORLD = {
    0: ((0, .5), (1, .5), (2, .5), (0, -.5), (1, -.5), (2, -.5)),
    15: ((0, .5), (.8232, .4268), (1.3536, 1.0607), (0, -.5), (1.1768, -.4268), (2.0607, .3536)),
    30: ((0, .5), (.75, .25), (.5, 1), (0, -.5), (1.25, -.25), (1.5, 1)),
}
RED, CYAN, BLUE, GREEN, BLACK = ((255, 0, 0, 255), (0, 255, 255, 255), (0, 0, 255, 255), (0, 255, 0, 255), (0, 0, 0, 255))
PROBES = {
    (168, 90): (RED, RED, RED),
    (164, 84): (BLUE, BLUE, BLUE),
    (192, 95): (CYAN, BLACK, BLACK),
    (190, 78): (BLACK, CYAN, BLACK),
    (180, 76): (BLACK, BLACK, CYAN),
    (178, 86): (RED, None, CYAN),
    (158, 92): (GREEN, GREEN, GREEN),
    (88, 122): (BLUE, BLUE, BLUE),
    (84, 124): (GREEN, GREEN, GREEN),
}
UI = {
    "ui-01-rig-inspector-and-block-save-1600x900.png": (1600, 900),
    "ui-02-scene-bones-and-timeline-f15-1600x900.png": (1600, 900),
    "ui-03-editor-static-fallback-and-unknown-track-1024x720.png": (1024, 720),
    "ui-04-after-stop-restored-1024x720.png": (1024, 720),
    "ui-05-narrow-880x640-200px-inspector.png": (880, 640),
}
ANSI = re.compile(r"\x1b\[[0-9;]*m")


def require(condition, detail):
    if not condition:
        raise ValueError(detail)


def scene(name):
    return PACK / f"scenes/{name}.mscene.ron"


def read(path):
    return path.read_text(encoding="utf-8")


def meta(path):
    return path.with_name(path.name + ".meta")


def guid(text, name):
    match = re.search(rf"\b{name}:\s*(?:Some\()?\(\(([\d, ]+)\)\)", text)
    require(match is not None, f"missing {name}")
    value = bytes(int(byte) for byte in match[1].split(","))
    require(len(value) == 16 and any(value), f"invalid {name}")
    return value


def image(path):
    with Image.open(path) as source:
        require(source.format == "PNG", f"{path.name}: expected PNG")
        return source.convert("RGBA")


def fixture():
    assets = {SOURCE: "Sprite", PACK / "Sprites/SortingSwatch.png": "Sprite",
              RIG: "SpriteRig2D", PACK / "Rigs/InvalidWeights.spriterig.ron": "SpriteRig2D",
              CLIP: "Animation2DClip", PACK / "Animations/ArmBendBrokenTrack.anim2d.ron": "Animation2DClip",
              ATLAS: "SpriteAtlas", **{scene(name): "Scene" for name in ("Bend", "BrokenTrack", "InvalidWeights", "PixelPerfect")}}
    expected_files = {ROOT / name for asset in assets for name in (asset, meta(asset))}
    actual_files = {path for path in (ROOT / PACK).rglob("*") if path.is_file()}
    require(actual_files == expected_files, "fixture asset and sidecar set changed")
    guids = {}
    for path, kind in assets.items():
        sidecar = read(ROOT / meta(path))
        require(f"importer: {kind}," in sidecar, f"wrong importer: {path}")
        guids[path] = guid(sidecar, "guid")
    require(len(set(guids.values())) == len(assets), "fixture has duplicate GUIDs")
    arm = image(ROOT / SOURCE)
    with Image.open(ROOT / SOURCE) as source:
        require(source.mode == "RGBA" and "srgb" in source.info, "source must be RGBA8 sRGB")
    require(arm.size == (16, 8) and list(arm.getdata()) == ([RED] * 8 + [CYAN] * 8) * 8, "incorrect arm texels")
    settings = read(ROOT / meta(SOURCE))
    for token in ("pixels_per_unit: 8.0", "filter_mode: Nearest", "srgb: true", "mode: Multiple",
                  'id: 5, name: "Arm", rect_px: (0, 0, 16, 8), pivot: Some((0.0, 0.5))'):
        require(token in settings, f"missing Sprite import setting {token}")
    rig = read(ROOT / RIG)
    require(guid(rig, "source_sprite_guid") == guids[SOURCE] and "source_sprite_slice_id: 5" in rig, "rig source binding")
    require(rig.count("pos_px:") == 6 and "indices: [0, 3, 4, 0, 4, 1, 1, 4, 5, 1, 5, 2]" in rig, "rig mesh topology")
    require(rig.count("(joint_id: 1, weight: 0.5), (joint_id: 2, weight: 0.5)") == 2, "elbow weights")
    invalid = read(ROOT / PACK / "Rigs/InvalidWeights.spriterig.ron")
    require(invalid.count("(joint_id: 1, weight: 0.8), (joint_id: 2, weight: 0.8)") == 1, "invalid rig fault injection")
    clip = read(ROOT / CLIP)
    broken = read(ROOT / PACK / "Animations/ArmBendBrokenTrack.anim2d.ron")
    require("ticks_per_second: 60, duration_ticks: 60, wrap_mode: Loop" in clip and clip.count("tick:") == 6
            and "tick: 30, translation: (1.0, 0.0), rotation_deg: 90.0" in clip, "ArmBend keys or clock")
    require(broken.count("joint_id: 999") == 1 and all(row in broken for row in clip.splitlines() if "tick:" in row), "broken clip changed valid keys")
    for name, rig_asset, clip_asset in (
        ("Bend", RIG, CLIP), ("BrokenTrack", RIG, PACK / "Animations/ArmBendBrokenTrack.anim2d.ron"),
        ("InvalidWeights", PACK / "Rigs/InvalidWeights.spriterig.ron", CLIP), ("PixelPerfect", RIG, CLIP),
    ):
        value = read(ROOT / scene(name))
        require(guid(value, "sprite_guid") == guids[SOURCE] and guid(value, "rig_guid") == guids[rig_asset]
                and guid(value, "guid") == guids[clip_asset] and "bindings: [(slot: 1, target: Entity(3))]" in value,
                f"{name}: inconsistent source, rig or animation bindings")
    bending = read(ROOT / scene("Bend"))
    require(all(f"order_in_layer: {order}" in bending for order in (-1, 0, 1)), "missing sorting controls")
    require("reference_resolution: (320, 180), assets_pixels_per_unit: 32" in read(ROOT / scene("PixelPerfect")), "pixel camera settings")
    require("padding_px: 2" in read(ROOT / ATLAS), "unexpected baseline atlas padding")
    return {"pairs": len(assets), "arm_texels": 128, "scenes": 4}


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


class Run:
    def __init__(self, output, binary_dir):
        self.output = output
        self.binaries = {}
        self.commands = []
        self.checks = []
        self.adapter = None
        for name in ("me-cli", "me-editor", "me-player"):
            path = binary_dir / (name + (".exe" if os.name == "nt" else ""))
            require(path.is_file(), f"missing candidate program: {path}")
            path = path.resolve(strict=True)
            self.binaries[name] = {"path": str(path), "sha256": digest(path)}

    def command(self, label, *argv, expected=0):
        if argv[0] in self.binaries:
            argv = (self.binaries[argv[0]]["path"], *argv[1:])
        argv = [str(arg) for arg in argv]
        path = self.output / f"{label}.log"
        with path.open("wb") as log:
            code = subprocess.run(argv, cwd=ROOT, stdout=log, stderr=subprocess.STDOUT,
                                  env={**os.environ, "RUST_LOG": "warn"}, check=False).returncode
        self.commands.append({"label": label, "argv": argv, "exit_code": code, "log": path.name})
        require((code != 0) if expected == "nonzero" else code == expected, f"{label}: exit {code}, see {path.name}")
        return ANSI.sub("", path.read_text(encoding="utf-8", errors="replace"))

    def check(self, name, fn):
        try:
            detail = fn()
        except (AssertionError, OSError, ValueError, KeyError, TypeError, IndexError) as error:
            print(f"FAIL {name} {error}", flush=True)
            self.checks.append({"name": name, "status": "failed", "detail": str(error)})
            return None
        print(f"PASS {name}", flush=True)
        self.checks.append({"name": name, "status": "passed", "detail": detail})
        return detail

    def player(self, label, project, name, tick, size=(320, 180)):
        png = self.output / f"{label}.png"
        report = self.output / f"{label}.json"
        log = self.command(label, "me-player", "--project", project, "--scene", scene(name).as_posix(), "--width",
                           size[0], "--height", size[1], "--frames", tick, "--headless-capture", png, "--sprite-skin-report", report)
        frame = image(png)
        require(frame.size == size, f"{label}: output size {frame.size}")
        data = json.loads(read(report))
        matches = [target for target in data["targets"] if target["name"] == "TwoJointArm" and target["slot"] == 1]
        require(len(matches) == 1 and data["steps"] == tick and matches[0]["tick"] == tick, f"{label}: invalid clip tick or arm target")
        if self.adapter is None:
            self.adapter = data["adapter"]
        require(data["adapter"] == self.adapter, f"{label}: Player adapter changed")
        return frame, matches[0], data["adapter"], log

    def finish(self):
        counts = Counter(entry["status"] for entry in self.checks)
        report = {"binaries": self.binaries, "commands": self.commands, "checks": self.checks,
                  "passed": counts["passed"], "failed": counts["failed"]}
        (self.output / "report.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
        print(f"{counts['passed']} passed, {counts['failed']} failed. {self.output / 'report.json'}")
        return int(counts["failed"] != 0)


def vertices(actual, tick):
    require(len(actual) == 6, f"F{tick}: expected six production vertices")
    require(all(len(vertex) == 3 and all(math.isfinite(axis) for axis in vertex) for vertex in actual), f"F{tick}: invalid vertex")
    error = max(abs(got - want) for actual_vertex, expected in zip(actual, WORLD[tick])
                for got, want in zip(actual_vertex, (*expected, 0)))
    require(error <= .001, f"F{tick}: maximum world error {error}")
    return error


def pixel(frame, point, expected):
    actual = frame.getpixel(point)
    require(all(abs(got - want) <= 1 for got, want in zip(actual, expected)), f"pixel {point}: {actual} != {expected}")


def pixel_probes(frame, tick):
    column = FRAMES.index(tick)
    for point, values in PROBES.items():
        if values[column] is not None:
            pixel(frame, point, values[column])


def same_rgba(actual, expected, label):
    require(actual.size == expected.size and actual.tobytes() == expected.tobytes(), f"{label}: RGBA mismatch")


def editor_replay(run):
    run.command("editor", "me-editor", "--nographics", "--verify-sprite-skinning-2d", run.output / "editor")


def editor_assertion(run, case):
    lines = re.findall(rf"^SpriteSkin2D {case} PASS (.+)$", ANSI.sub("", read(run.output / "editor.log")), flags=re.MULTILINE)
    require(len(lines) == 1, f"Editor {case}: expected one pass assertion")
    return lines[0]


def paired_frame(run, project, tick):
    frame, sample, adapter, _ = run.player(f"Bend-f{tick}", project, "Bend", tick)
    edir = run.output / "editor"
    editor = json.loads(read(edir / "geometry.json"))
    require(adapter == editor["adapter"], f"Editor/Player adapter mismatch: {editor['adapter']} != {adapter}")
    require(sample["atlas"] is not None, "fixture must sample a cooked atlas")
    errors = {"player": vertices(sample["vertices"], tick)}
    for mode in ("edit", "play"):
        errors[f"editor_{mode}"] = vertices(editor["samples"][f"{mode}-f{tick}"], tick)
    rendered = image(edir / f"Bend-f{tick}.png")
    pixel_probes(frame, tick)
    pixel_probes(rendered, tick)
    same_rgba(rendered, frame, f"Bend F{tick}")
    return {"world_max_error": errors, "atlas": sample["atlas"], "rect_px": sample["rect_px"], "adapter": adapter}


def unknown_track(run, project):
    frame, sample, _, log = run.player("BrokenTrack-f30", project, "BrokenTrack", 30)
    faults = [line for line in log.splitlines() if "UnknownJointTrack" in line and "999" in line]
    require(len(faults) == 1, f"expected one Player UnknownJointTrack #999, got {len(faults)}")
    edir = run.output / "editor"
    data = json.loads(read(edir / "geometry.json"))
    before = image(run.output / "Bend-f30.png")
    same_rgba(frame, before, "Player BrokenTrack F30")
    same_rgba(image(edir / "BrokenTrack-f30.png"), before, "Editor BrokenTrack F30")
    return {"player_log_count": len(faults), "player_world_error": vertices(sample["vertices"], 30),
            "editor_world_error": vertices(data["samples"]["broken-f30"], 30)}


def invalid_weights(run, project):
    png = run.output / "InvalidWeights.png"
    log = run.command("InvalidWeights", "me-player", "--project", project, "--scene", scene("InvalidWeights").as_posix(),
                      "--width", 320, "--height", 180, "--frames", 0, "--headless-capture", png, expected="nonzero")
    require("InvalidWeights" in log and not png.exists(), "Player invalid-weight rejection must leave no PNG")
    fallback = image(run.output / "editor/InvalidWeights-fallback.png")
    same_rgba(fallback, image(run.output / "Bend-f0.png"), "Editor static rectangle")
    return {"player_exit": run.commands[-1]["exit_code"], "png_created": False, "editor_matches_static_f0": True}


def pixel_reference(run, project):
    reference, sample, adapter, _ = run.player("PixelPerfect-320x180-f30", project, "PixelPerfect", 30)
    vertices(sample["vertices"], 30)
    require(set(reference.getdata()) == {RED, CYAN, BLACK}, "pixel-perfect reference must contain both sprite colors and black")
    pixel(reference, (192, 65), CYAN)
    pixel(reference, (220, 96), BLACK)
    same_rgba(image(run.output / "editor/PixelPerfect-320x180-f30.png"), reference, "pixel camera reference")
    editor = json.loads(read(run.output / "editor/geometry.json"))
    require(editor["adapter"] == adapter, "reference captures used different adapters")
    return {"size": reference.size, "adapter": adapter}


def pixel_perfect(run, project, size, scale, offset):
    label = f"PixelPerfect-{size[0]}x{size[1]}-f30"
    actual, pose, _, _ = run.player(label, project, "PixelPerfect", 30, size)
    error = vertices(pose["vertices"], 30)
    reference = image(run.output / "PixelPerfect-320x180-f30.png")
    expected = Image.new("RGBA", size, BLACK)
    expected.paste(reference.resize((320 * scale, 180 * scale), Image.Resampling.NEAREST), offset)
    same_rgba(actual, expected, label)
    same_rgba(image(run.output / "editor" / f"{label}.png"), expected, f"Editor {label}")
    return {"size": size, "integer_scale": scale, "offset": offset, "world_max_error": error}


def repack(run, project):
    authored = [RIG, CLIP, scene("Bend")]
    before = {file.as_posix(): digest(project / file) for file in authored}
    baseline = image(run.output / "Bend-f30.png")
    old = json.loads(read(run.output / "Bend-f30.json"))["targets"][0]
    atlas = project / ATLAS
    updated, changes = re.subn(r"\bpadding_px:\s*2\b", "padding_px: 8", read(atlas))
    require(changes == 1, "expected exactly one padding setting")
    atlas.write_text(updated, encoding="utf-8")
    run.command("cook-padding-8", "me-cli", "cook", project)
    image_after, new, _, _ = run.player("Bend-f30-repacked", project, "Bend", 30)
    require(old["atlas"] and new["atlas"] and old["atlas"]["guid"] == new["atlas"]["guid"], "atlas identity changed")
    require(old["atlas"]["generation"] != new["atlas"]["generation"] and old["rect_px"][:2] != new["rect_px"][:2]
            and old["rect_px"][2:] == new["rect_px"][2:], "rebake must change the generation and page position")
    same_rgba(image_after, baseline, "padding 2 -> 8")
    require(before == {file.as_posix(): digest(project / file) for file in authored}, "rebake changed authoring bytes")
    return {"authored_sha256": before, "before_atlas": old["atlas"], "after_atlas": new["atlas"],
            "before_rect": old["rect_px"], "after_rect": new["rect_px"]}


def missing_page(run, project):
    packed = json.loads(read(run.output / "Bend-f30-repacked.json"))["targets"][0]["atlas"]
    content_key = packed["generation"]
    cache = project / "Library/Cache/sprite-atlas"
    records = re.findall(r'content_key:\s*"([^"]+)"\s*,\s*generation:\s*"([^"]+)"', read(cache / "catalog.ron"))
    prefix = f"{packed['guid']}-{content_key}-"
    generations = [name for key, name in records if key == content_key and name.startswith(prefix)]
    require(len(generations) == 1 and re.fullmatch(r"[\w-]+", generations[0], flags=re.ASCII), "missing or invalid published atlas generation")
    page = cache / "generations" / generations[0] / f"page-{packed['page']:02}.mcook"
    authored = (RIG, CLIP, scene("Bend"))
    before = {file.as_posix(): digest(project / file) for file in authored}
    delete_path = page
    if os.name == "nt" and not str(page).startswith("\\\\?\\"):
        absolute = str(page.absolute())
        delete_path = Path("\\\\?\\UNC\\" + absolute[2:] if absolute.startswith("\\\\") else "\\\\?\\" + absolute)
    delete_path.unlink()
    frame, sample, _, _ = run.player("Bend-f30-source-fallback", project, "Bend", 30)
    require(sample["atlas"] is None and sample["rect_px"] == [0, 0, 16, 8], "deleted atlas page must resolve the source slice")
    same_rgba(frame, image(run.output / "Bend-f30.png"), "missing page source fallback")
    require(before == {file.as_posix(): digest(project / file) for file in authored}, "source fallback changed authoring bytes")
    return {"gone": page.relative_to(project).as_posix(), "source_rect": sample["rect_px"], "authored_sha256": before}


def ui_evidence(run):
    for filename, size in UI.items():
        require(image(run.output / "editor" / filename).size == size, f"{filename}: wrong evidence size")
    return {"png": list(UI)}


def anim_regression(run):
    log = run.command("regression-me-anim", "cargo", "test", "-q", "--locked", "-p", "me-anim")
    results = re.findall(r"(\d+) passed; (\d+) failed; (\d+) ignored", log)
    require(results, "me-anim output has no test results")
    passed, failed, ignored = map(sum, zip(*(map(int, result) for result in results)))
    require(passed and failed == 0, "me-anim test results did not pass")
    return {"passed": passed, "failed": failed, "ignored": ignored}


def verify(args):
    OUTPUT.mkdir(parents=True, exist_ok=True)
    output = OUTPUT / f"run-{uuid4().hex[:10]}"
    output.mkdir()
    run = Run(output, args.binary_dir)
    run.check("fixture", fixture)
    project = output / "project"
    shutil.copytree(ROOT / PACK, project / PACK)
    run.check("cook-padding-2", lambda: run.command("cook-padding-2", "me-cli", "cook", project) and None)
    run.check("editor-replay", lambda: editor_replay(run))
    for case in ("SK-01", "SK-02", "SK-03", "SK-04", "SK-05", "SK-06", "SK-07", "SK-08", "SK-09", "SK-10", "SK-12", "RIG-UNDO"):
        run.check(f"editor-{case}", lambda case=case: editor_assertion(run, case))
    run.check("five-offscreen-ui-evidence", lambda: ui_evidence(run))
    for tick in FRAMES:
        run.check(f"paired-f{tick}", lambda tick=tick: paired_frame(run, project, tick))
    run.check("invalid-weights", lambda: invalid_weights(run, project))
    run.check("unknown-joint-track", lambda: unknown_track(run, project))
    run.check("pixel-perfect-reference", lambda: pixel_reference(run, project))
    run.check("pixel-perfect-1280x720", lambda: pixel_perfect(run, project, (1280, 720), 4, (0, 0)))
    run.check("pixel-perfect-1025x769", lambda: pixel_perfect(run, project, (1025, 769), 3, (32, 114)))
    run.check("atlas-padding-repack", lambda: repack(run, project))
    run.check("atlas-missing-page", lambda: missing_page(run, project))
    for flag in ("animation-2d-editor", "canvas-editor", "sprite-atlas-editor"):
        run.check(f"regression-{flag}", lambda flag=flag:
                  run.command(f"regression-{flag}", "me-editor", "--nographics", f"--verify-{flag}", output / flag) and None)
    run.check("regression-me-anim", lambda: anim_regression(run))
    run.check("candidate-sha256-stable", lambda: require(all(digest(Path(binary["path"])) == binary["sha256"]
              for binary in run.binaries.values()), "candidate binary changed during the run"))
    return run.finish()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary-dir", type=Path, help="directory of the three supervisor-built Release executables")
    parser.add_argument("--fixture-only", action="store_true", help="validate the checked-in fixture without launching a candidate")
    args = parser.parse_args()
    if args.fixture_only:
        print(json.dumps(fixture(), ensure_ascii=False))
        return 0
    if args.binary_dir is None:
        parser.error("--binary-dir is required for candidate verification")
    return verify(args)


if __name__ == "__main__":
    raise SystemExit(main())
