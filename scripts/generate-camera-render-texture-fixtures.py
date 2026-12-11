#!/usr/bin/env python3
"""Generate authored RT fixtures or prepare a fresh temporary project for QA."""

import argparse
import json
import struct
import tempfile
import uuid
import zlib
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
ASSETS = Path("assets/camera-render-texture")
TEMP = ROOT / "tmp/docs-artifacts/testing-batches/camera-render-texture"
ISOLATION = "IsolationAndResize.mscene.ron"
FEEDBACK = "FeedbackLoopAndRecovery.mscene.ron"
RESIZE = "Scripts/ResizeMiniMap512x256.js"
MINIMAP = "MiniMap256.rendertexture.ron"
MIRROR = "Mirror128.rendertexture.ron"
MISSING = "MissingRT.rendertexture.ron"
ORIGINAL = "OriginalSliced.png"
TRUTH = "pixel-probes.json"
STATES = ("S1-A", "S1-B", "S1-Stop", "S2-1", "S2-2", "S2-3", "S2-4", "S2-5", "Sprite-Restore")

BLUE, GREEN = (15, 25, 45), (10, 60, 30)
RED, YELLOW, CORAL = (220, 40, 40), (250, 210, 20), (240, 110, 30)
MAGENTA, CYAN, WHITE = (255, 0, 255), (0, 255, 255), (255, 255, 255)
PATCHES = (
    ((236, 88, 136), (101, 64, 230), (120, 228, 108)),
    ((255, 185, 50), (69, 147, 217), (204, 127, 63)),
    ((180, 223, 63), (43, 81, 173), (237, 155, 219)),
)


def identity(name):
    return uuid.uuid5(uuid.NAMESPACE_URL, f"mengine/{(ASSETS / name).as_posix()}")


def ron_guid(name):
    return f"(({', '.join(map(str, identity(name).bytes))}))"


def ron_path(name):
    return json.dumps((ASSETS / name).as_posix())


def xy(*values):
    return f"({', '.join(str(float(value)) for value in values)})"


def color(rgb):
    return xy(*(channel / 255 for channel in rgb), 1)


def entity(number, name, sibling, *components, parent=None, position=(0, 0, 0), scale=(1, 1, 1)):
    parent_id = "None" if parent is None else f"Some({parent})"
    return (
        f'        (\n            stable_id: {number}, name: "{name}", tag: "", parent_id: {parent_id}, sibling_index: {sibling},\n'
        f'            translation: {xy(*position)}, rotation: (0.0, 0.0, 0.0, 1.0), scale: {xy(*scale)},\n'
        + "".join(f"            {component},\n" for component in components)
        + "        ),\n"
    )


def camera(number, name, x, size, rgb, *, target=None, active=True, resize=False):
    components = [
        f"camera: Some((projection: Orthographic, orthographic_size: {size}, fov_y_degrees: 60.0, near: 0.1, far: 100.0, "
        f"clear_flags: SolidColor, clear_color: {color(rgb)}, active: {str(active).lower()}))"
    ]
    if target:
        components.append(f"camera_target_texture: Some((target_guid: Some({ron_guid(target)}), target_path: {ron_path(target)}))")
    if resize:
        components.append(f"scripts: [(slot_id: 1, enabled: true, script_guid: Some({ron_guid(RESIZE)}), script_path: {ron_path(RESIZE)}, fields: [])]")
    return entity(number, name, number - 1, *components, position=(x, 0, 10))


def sprite(number, name, asset, x, sibling, width=1, height=1):
    sprite_ref = f"sprite_guid: Some({ron_guid(asset)}), sprite_path: {ron_path(asset)}"
    return entity(number, name, sibling, f"sprite: Some(({sprite_ref}, light_mode: Unlit))", position=(x, 0, 0), scale=(width, height, 1))


def rect(anchors, pivot, position, size):
    return (f"rect_transform: Some((anchor_min: {xy(*anchors[:2])}, anchor_max: {xy(*anchors[2:])}, "
            f"pivot: {xy(*pivot)}, anchored_position: {xy(*position)}, size_delta: {xy(*size)}))")


def image(number, name, sibling, geometry, *, parent=20, rgb=WHITE, target=None, original=False, contain=False):
    fields = [f"color: {color(rgb)}", "raycast_target: false"]
    if contain:
        fields.append("preserve_aspect: true")
    if original:
        fields.extend((f"sprite_guid: Some({ron_guid(ORIGINAL)})", f"sprite_path: {ron_path(ORIGINAL)}", "sprite_slice_id: 2", "draw_mode: Sliced"))
    if target:
        if target != MISSING:
            fields.append(f"render_texture_guid: Some({ron_guid(target)})")
        fields.append(f"render_texture_path: {ron_path(target)}")
    return entity(number, name, sibling, geometry, f"ui_image: Some(({', '.join(fields)}))", parent=parent)


def overlay_rect(x, y, width, height, right=False):
    anchor_x = int(right)
    return rect((anchor_x, 1, anchor_x, 1), (anchor_x, 1), (x, -y), (width, height))


def scene(name, *entities):
    return f'(\n    schema_version: 58,\n    name: "{name}",\n    entities: [\n{"".join(entities)}    ],\n)\n'


def isolation(resize=False):
    return scene(
        "IsolationAndResize",
        camera(1, "MainCam", 0, 3.6, BLUE),
        camera(2, "AuxCam", 100, 4.0, GREEN, target=MINIMAP, resize=resize),
        sprite(3, "MainWorldRed", "MainRed.png", -3, 2),
        sprite(4, "RemoteTarget", "RemoteYellow.png", 100, 3, 3, 3),
        sprite(5, "RemoteEastMarker", "EastCoral.png", 106, 4, 2, 4),
        overlay(5),
        image(21, "HudMagenta", 0, overlay_rect(20, 20, 80, 80), rgb=MAGENTA),
        image(22, "HudCyan", 1, overlay_rect(100, 20, 80, 80), rgb=CYAN),
        image(23, "UiImage_MiniMap", 2, overlay_rect(-20, 20, 200, 200, right=True), target=MINIMAP, contain=True),
        image(24, "UiImage_OriginalSprite", 3, overlay_rect(20, 120, 96, 64), original=True),
    )


def overlay(sibling):
    return entity(20, "MainHUD", sibling, "ui_canvas: Some((render_mode: ScreenSpaceOverlay, scale_mode: ConstantPixelSize, scale_factor: 1.0, pixel_perfect: true))")


def feedback(state):
    return scene(
        "FeedbackLoopAndRecovery",
        camera(1, "MainCam", 0, 3.6, BLUE),
        camera(2, "AuxCam", 100, 4.0, GREEN, target=MIRROR, active=state != "S2-3"),
        sprite(4, "RemoteTarget", "RemoteYellow.png", 100, 2, 3, 3),
        entity(10, "RemoteWorldCanvas", 3, "rect_transform: Some((pivot: (0.5, 0.5), size_delta: (100.0, 100.0)))",
               "ui_canvas: Some((render_mode: WorldSpace, camera_binding: Entity(2), world_pixels_per_unit: 100.0))", position=(102.5, 0, 0)),
        image(11, "UiImage_Self", 0, rect((0, 0, 1, 1), (0.5, 0.5), (0, 0), (0, 0)), parent=10,
              target=MIRROR if state == "S2-1" else None),
        overlay(4),
        image(25, "UiImage_Monitor", 0, overlay_rect(-20, 20, 200, 200, right=True), target=MISSING if state == "S2-5" else MIRROR),
    )


def png(width, height, pixel):
    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    # Stored DEFLATE block keeps bytes identical across zlib versions (all images fit in one block).
    rows = b"".join(b"\0" + b"".join(bytes((*pixel(x, y), 255)) for x in range(width)) for y in range(height))
    block = b"\x78\x01\x01" + struct.pack("<HH", len(rows), 65535 ^ len(rows)) + rows + struct.pack(">I", zlib.adler32(rows))
    header = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", block) + chunk(b"IEND", b"")


def patch_color(x, y):
    if x < 16:
        return MAGENTA  # Slice 1 deliberately differs from every patch of slice 2.
    row = (y >= 4) + (y >= 12)
    column = (x >= 20) + (x >= 28)
    return PATCHES[row][column]


def authored_assets():
    files = {}

    def add(name, data, importer, sprite_settings=""):
        files[name] = data.encode("utf-8") if isinstance(data, str) else data
        files[f"{name}.meta"] = f"(schema_version: 2, guid: {ron_guid(name)}, importer: {importer}{sprite_settings})\n".encode()

    for name, size, mode, depth in ((MINIMAP, 256, "Nearest", "false"), (MIRROR, 128, "Linear", "true")):
        add(name, f'(schema_version: 1, name: "{name.split(".")[0]}", width: {size}, height: {size}, filter_mode: {mode}, has_depth: {depth})\n', "RenderTexture")
    for name, rgb in (("MainRed.png", RED), ("RemoteYellow.png", YELLOW), ("EastCoral.png", CORAL)):
        add(name, png(16, 16, lambda x, y: rgb), "Sprite", ", sprite: (pixels_per_unit: 16.0, filter_mode: Nearest, srgb: true)")
    add(ORIGINAL, png(32, 16, patch_color), "Sprite", ", sprite: (pixels_per_unit: 100.0, filter_mode: Nearest, srgb: true, mode: Multiple, next_slice_id: 3,\n"
        '    slices: [(id: 1, name: "WrongSliceControl", rect_px: (0, 0, 16, 16)),\n'
        '             (id: 2, name: "OriginalNineSlice", rect_px: (16, 0, 16, 16), border: Some((4.0, 4.0, 4.0, 4.0)))])')
    add(ISOLATION, isolation(), "Scene")
    add(FEEDBACK, feedback("S2-1"), "Scene")
    add(RESIZE, 'export default {\n  onStart(ctx) {\n    ctx.resizeRenderTexture("MiniMap256", 512, 256);\n  },\n};\n', "Script")
    add(TRUTH, (ROOT / ASSETS / TRUTH).read_bytes(), "Raw")
    return files


def put(root, name, data):
    path = root / name
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data)


def prepare_project(project, files, state):
    project = project.resolve()
    if not project.is_relative_to(TEMP.resolve()) or project == TEMP.resolve():
        raise ValueError(f"project must be a fresh directory under {TEMP}")
    project.mkdir(parents=True, exist_ok=False)
    scenes = {ISOLATION: isolation(resize=state in ("S1-B", "S1-Stop")), FEEDBACK: feedback(state)}
    for name, data in files.items():
        put(project / ASSETS, name, scenes[name].encode() if name in scenes else data)
    active = FEEDBACK if state.startswith("S2-") else ISOLATION
    put(project, "meproject.ron", f'(schema_version: 1, name: "Camera Render Texture Fixtures", engine_version: "2.0.0-alpha.0", template: Some(Canvas2D), startup_scene: {ron_path(active)})\n'.encode())
    return project / ASSETS / active


def check(files):
    mismatches = [name for name, data in files.items() if not (ROOT / ASSETS / name).is_file() or (ROOT / ASSETS / name).read_bytes() != data]
    if mismatches:
        raise ValueError(f"fixtures differ from generator: {', '.join(mismatches)}")
    truth = json.loads(files[TRUTH])
    for section in ("isolation", "feedback", "sprite_restore"):
        group = truth[section]
        for name, probe in group["probes"].items():
            if len(probe["expected"]) != len(group["state_order"]) or any(color not in truth["colors"] for color in probe["expected"]):
                raise ValueError(f"invalid probe matrix for {name}")
    # Run the temporary project writer twice per state and compare every path and byte.
    TEMP.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=TEMP) as sandbox:
        def snapshot(project):
            return {file.relative_to(project): file.read_bytes() for file in project.rglob("*") if file.is_file()}

        for state in STATES:
            a, b = (Path(sandbox) / f"{state}-{suffix}" for suffix in ("a", "b"))
            prepare_project(a, files, state)
            prepare_project(b, files, state)
            if snapshot(a) != snapshot(b):
                raise ValueError(f"temporary projects differ for {state}")
    print(f"{len(files)} authored files match, {len(STATES)} temporary project variants reproducible")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--write", action="store_true", help="regenerate tracked authored fixtures")
    mode.add_argument("--check", action="store_true", help="compare authored fixtures and regenerated temporary projects")
    mode.add_argument("--project", type=Path, help="write a fresh temporary project under tmp/docs-artifacts/testing-batches/camera-render-texture/")
    parser.add_argument("--state", choices=STATES)
    args = parser.parse_args()
    if bool(args.project) != bool(args.state):
        parser.error("--project and --state must be specified together")
    try:
        files = authored_assets()
        if args.write:
            for name, data in files.items():
                put(ROOT / ASSETS, name, data)
        elif args.check:
            check(files)
        else:
            print(prepare_project(args.project, files, args.state))
    except (OSError, ValueError) as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()
