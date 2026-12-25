#!/usr/bin/env python3
"""Verify moving 3D billboards and RenderTexture depth in an exported WebGPU Player."""

import argparse
import base64
from importlib.util import module_from_spec, spec_from_file_location
import math
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
from urllib.parse import urlencode
from uuid import uuid4


ANIMATION_SPEC = spec_from_file_location("animation_webgpu_checks", Path(__file__).with_name("verify-webgpu-animation-events.py"))
ANIMATION = module_from_spec(ANIMATION_SPEC)
ANIMATION_SPEC.loader.exec_module(ANIMATION)
WEB = ANIMATION.WEB
ROOT = ANIMATION.ROOT
FIXTURE = ROOT / "assets/particles-3d"
RENDER_TEXTURE = "assets/CameraSample.rendertexture.ron"
SIZE = [384, 256]
SCENES = {"billboard": "assets/scenes/BillboardOrthographic.mscene.ron", "depth": "assets/scenes/DepthBlend.mscene.ron"}
# Display RGB from crates/me-render/src/shaders/tonemap_agx.wgsl (AgX Punchy).
# The occluder is unlit linear blue at 0.5. The texture quadrants are full intensity.
COLORS = {"black": (0, 0, 0), "red": (239, 34, 34), "green": (40, 211, 40),
          "blue": (58, 58, 229), "yellow": (198, 198, 53), "occluder_blue": (34, 34, 194)}
QUADRANTS = ((-16, -16, "red"), (16, -16, "green"), (-16, 16, "blue"), (16, 16, "yellow"))


def guid(path):
    match = re.search(r"\bguid:\s*(\(\([\d,\s]+\)\))", path.read_text(encoding="utf-8"))
    WEB.require(match is not None, f"Missing GUID in {path}")
    return match[1]


def entity(scene, stable_id):
    match = re.search(rf"(?ms)^ {{8}}\(\n {{12}}stable_id: {stable_id},.*?^ {{8}}\),$", scene)
    WEB.require(match is not None, f"Missing scene entity {stable_id}")
    return match[0]


def stage_project(project):
    shutil.copytree(FIXTURE, project)
    replace = ANIMATION.replace_once
    main_path = project / SCENES["billboard"]
    main = main_path.read_text(encoding="utf-8")
    billboard = entity(main, 3010)
    moving = replace(billboard, "start_speed: (0.0, 0.0)", "direction: (1.0, 0.0, 0.0), start_speed: (30.0, 30.0)")
    main_path.write_text(replace(main, billboard, moving), encoding="utf-8")

    width, height = SIZE
    target = project / RENDER_TEXTURE
    source = ROOT / "assets/canvas-image-gradient" / RENDER_TEXTURE
    render_texture = source.read_text(encoding="utf-8")
    WEB.require("has_depth:true" in render_texture, "CameraSample fixture must enable depth")
    target.write_text(replace(render_texture, "width:32,height:32", f"width:{width},height:{height}"), encoding="utf-8")
    shutil.copyfile(source.with_suffix(".ron.meta"), target.with_suffix(".ron.meta"))
    target_guid = guid(target.with_suffix(".ron.meta"))

    depth_path = project / SCENES["depth"]
    depth = depth_path.read_text(encoding="utf-8")
    main_camera = replace(entity(main, 3000), "translation: (0.0, 0.0, 8.0)", "translation: (100.0, 0.0, 8.0)")
    occluder = replace(entity(depth, 4030), "translation: (1.0, 2.5, 0.875)", "translation: (0.5, 0.5, 1.0)")
    occluder = replace(occluder, 'name: "HalfAlphaOccluder"', 'name: "RenderTextureOccluder"')
    depth_path.write_text(f'''(schema_version: 66, name: "DepthBlend", entities: [
{main_camera}
{billboard}
{occluder}
    (stable_id: 4200, name: "TargetCamera", tag: "", parent_id: None, sibling_index: 3,
     translation: (0.0, 0.0, 8.0), rotation: (0,0,0,1), scale: (1,1,1),
     camera: Some((projection: Orthographic, orthographic_size: 4.0, fov_y_degrees: 53.130102354, near: 0.1, far: 32.0,
         clear_flags: SolidColor, clear_color: (0.0, 0.0, 0.0, 1.0), active: true)),
     camera_target_texture: Some((target_guid: Some({target_guid}), target_path: "{RENDER_TEXTURE}"))),
    (stable_id: 4201, name: "Overlay", tag: "", parent_id: None, sibling_index: 4,
     translation: (0,0,0), rotation: (0,0,0,1), scale: (1,1,1),
     rect_transform: Some((anchor_min: (0,1), anchor_max: (0,1), pivot: (0,1), size_delta: ({width},{height}))),
     ui_canvas: Some((render_mode: ScreenSpaceOverlay, scale_mode: ConstantPixelSize, scale_factor: 1,
         pixel_perfect: true, camera_binding: Entity(3000), world_pixels_per_unit: 100))),
    (stable_id: 4202, name: "TargetImage", tag: "", parent_id: Some(4201), sibling_index: 0,
     translation: (0,0,0), rotation: (0,0,0,1), scale: (1,1,1),
     rect_transform: Some((anchor_min: (0,1), anchor_max: (0,1), pivot: (0,1), size_delta: ({width},{height}))),
     ui_image: Some((color: (1,1,1,1), render_texture_guid: Some({target_guid}), render_texture_path: "{RENDER_TEXTURE}"))),
])
''', encoding="utf-8")

    scenes = [f'(guid: {guid(project / (path + ".meta"))}, path: "{path}", enabled: true)' for path in SCENES.values()]
    (project / "meproject.ron").write_text(
        f'(schema_version: 1, name: "WebGPU 3D Particle QA", engine_version: "2.0.0-alpha.0",\n'
        f' startup_scene: "{SCENES["billboard"]}", scenes: Some([{", ".join(scenes)}]))\n', encoding="utf-8")


def pixel(data, x, y):
    offset = (y * SIZE[0] + x) * 4
    return tuple(data[offset:offset + 4])


def expect_pixel(data, x, y, color, samples):
    rgba = pixel(data, x, y)
    samples[f"{x},{y}"] = {"rgba": rgba, "expected": color}
    rgb = COLORS[color]
    tolerance = 0 if color == "black" else 2
    matches = rgba[3] == 255 and all(abs(actual - expected) <= tolerance for actual, expected in zip(rgba[:3], rgb))
    WEB.require(matches, f"Pixel ({x},{y}) expected {color}, got {rgba}")


def compare_region(before, after, x, y, width, height, dx=0):
    for row in range(y, y + height):
        start = (row * SIZE[0] + x) * 4
        offset = start + dx * 4
        left = before[start:start + width * 4]
        right = after[offset:offset + width * 4]
        if left == right:
            continue
        for i, (a, b) in enumerate(zip(left, right, strict=True)):
            WEB.require(abs(a - b) <= (0 if i % 4 == 3 else 2),
                        f"Unexpected change at ({x + dx + i // 4},{row}) channel {i % 4}: {a} -> {b}")


def check_billboard(images, samples):
    zero, one, three = (images[step] for step in (0, 1, 3))
    WEB.require(zero == bytes((0, 0, 0, 255)) * (SIZE[0] * SIZE[1]),
                "F0 expected opaque black before the first fixed step")
    for dx, dy, color in QUADRANTS:
        expect_pixel(one, 224 + dx, 112 + dy, color, samples[1])
        expect_pixel(three, 256 + dx, 112 + dy, color, samples[3])
        expect_pixel(one, 128 + dx // 2, 128 + dy // 2, color, samples[1])
        expect_pixel(three, 128 + dx // 2, 128 + dy // 2, color, samples[3])
    for y in (96, 128):
        expect_pixel(one, 272, y, "black", samples[1])
        expect_pixel(three, 208, y, "black", samples[3])
    compare_region(one, three, 192, 80, 64, 64, dx=32)
    compare_region(one, three, 112, 112, 32, 32)


def check_depth(images, samples):
    for step in (0, 1, 3):
        expect_pixel(images[step], 208, 96, "occluder_blue", samples[step])
        expect_pixel(images[step], 240, 96, "black" if step == 0 else "green", samples[step])
    compare_region(images[0], images[1], 196, 82, 24, 60)
    compare_region(images[1], images[3], 0, 0, *SIZE)


def check_browser(cdp, state, evidence, row, check_pixels):
    ready = state["report"]
    WEB.require(ready["adapter_info"] and ready["session_id"], "Missing WebGPU adapter or session identity")
    baseline = {"status": "Ready", "role": "Player", "platform": "webgpu", "backend": "BrowserWebGpu",
                "build_id": row["build_id"], "startup_scene": row["scene"], "session_id": ready["session_id"],
                "target_size": SIZE, "dpr": 1, "error_code": None, "gpu_errors": []}
    images, samples, step_report = {}, {}, ready
    row["frames"] = []
    for step, advance in ((0, 0), (1, 1), (3, 2)):
        if advance:
            step_report = cdp.evaluate(f"window.__MENGINE_ADVANCE_FRAMES__({advance})")
        label = f"F{step}"
        expected = {**baseline, "fixed_steps": step, "rendered_frames": step + 1}
        WEB.save(evidence / f"{label}.json", step_report)
        for key, value in expected.items():
            WEB.exact(step_report[key], value, f"{label} {key}")
        png = base64.b64decode(cdp.evaluate("window.__MENGINE_CAPTURE_PNG__()"), validate=True)
        png_path = evidence / f"{label}.png"
        png_path.write_bytes(png)
        images[step] = WEB.decode_png(png, SIZE)
        samples[step] = {}
        row["frames"].append({"step": step, "png_sha256": WEB.sha(png_path), "samples": samples[step]})
        after = cdp.evaluate("window.__MENGINE_ADVANCE_FRAMES__(0)")
        WEB.save(evidence / f"{label}-after-capture.json", after)
        for key, value in expected.items():
            WEB.exact(after[key], value, f"{label} after capture {key}")
    check_pixels(images, samples)


def run(args, out, receipt):
    executable = "me-cli.exe" if os.name == "nt" else "me-cli"
    cli = (args.binary_dir / executable).resolve(strict=True)
    browser = WEB.browser_path(args.browser)
    receipt["cli_sha256"] = WEB.sha(cli)
    with ANIMATION.isolated_directory("work-", out) as work:
        project, bundle = work / "project", work / "site"
        stage_project(project)
        argv = [str(cli), "build", str(project), "--target", "web-wasm", "--debug", "--out", str(bundle)]
        receipt["build_argv"] = argv
        with (out / "build.log").open("wb") as log:
            process = subprocess.run(argv, cwd=ROOT, env={**os.environ, "ME_ENGINE_ROOT": str(ROOT)}, stdin=subprocess.DEVNULL,
                                     stdout=log, stderr=subprocess.STDOUT, timeout=args.build_timeout, creationflags=ANIMATION.WINDOWLESS)
        receipt["build_exit"] = process.returncode
        WEB.exact(process.returncode, 0, "WebGPU export exit code")
        manifest_path = bundle / WEB.MANIFEST
        shutil.copyfile(manifest_path, out / WEB.MANIFEST)
        manifest = WEB.load(manifest_path)
        WEB.exact(manifest["target"], "web-wasm", "manifest target")
        WEB.exact(manifest["graphics_api"], "webgpu", "manifest graphics API")
        WEB.exact([item["source_path"] for item in manifest["scenes"]], list(SCENES.values()), "manifest scenes")
        cases = {"billboard": check_billboard, "depth": check_depth}
        for (name, check), scene in zip(cases.items(), manifest["scenes"], strict=True):
            evidence = out / name
            evidence.mkdir()
            row = {"id": name, "scene": scene["bundle_path"], "build_id": manifest["build_id"], "status": "failed"}
            receipt["cases"].append(row)

            def navigate(_cdp, _url):
                row["url"] += "&" + urlencode({"scene": row["scene"], "strict_gpu": 1})

            try:
                state = WEB.visit(browser, work / (name + "-profile"), bundle, SIZE, args.timeout, evidence, row, False,
                                  before_navigate=navigate, after_ready=lambda cdp, state: check_browser(cdp, state, evidence, row, check))
                WEB.exact(state["report"]["status"], "Ready", f"{name} browser launch")
                row["status"] = "passed"
            except (OSError, ValueError, TypeError, KeyError, IndexError, subprocess.SubprocessError) as error:
                row["error"] = f"{type(error).__name__}: {error}"
            print(f"{name}: {row['status']}" + (f" ({row['error']})" if "error" in row else ""), flush=True)
    return all(row["status"] == "passed" for row in receipt["cases"])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary-dir", type=Path, default=ROOT / "target/debug", help="Directory containing the Debug me-cli executable")
    parser.add_argument("--output", type=Path, default=WEB.ARTIFACTS / "webgpu-particles-3d" / uuid4().hex)
    parser.add_argument("--browser", help="Chromium, Chrome or Edge executable")
    parser.add_argument("--timeout", type=float, default=120, help="Browser deadline per scene, in seconds")
    parser.add_argument("--build-timeout", type=float, default=1800, help="WebGPU export deadline, in seconds")
    args = parser.parse_args()
    out = args.output.resolve()
    if WEB.ARTIFACTS.resolve() not in out.parents:
        parser.error("--output must be below tmp/docs-artifacts")
    if not all(math.isfinite(value) and value > 0 for value in (args.timeout, args.build_timeout)):
        parser.error("Expected positive finite deadlines")
    out.mkdir(parents=True, exist_ok=False)
    receipt = {"schema_version": 1, "argv": [sys.executable, *sys.argv], "driver_sha256": WEB.sha(Path(__file__)), "cases": [], "exit": 1}
    try:
        receipt["exit"] = int(not run(args, out, receipt))
    except (OSError, ValueError, TypeError, KeyError, IndexError, subprocess.SubprocessError) as error:
        receipt["error"] = f"{type(error).__name__}: {error}"
        print(receipt["error"], file=sys.stderr)
    finally:
        WEB.save(out / "receipt.json", receipt)
    print(f"Receipt: {out / 'receipt.json'}")
    return receipt["exit"]


if __name__ == "__main__":
    raise SystemExit(main())
