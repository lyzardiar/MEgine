"""Rebuild the deterministic Camera Follow 2D scene and texture sources."""

import argparse
import json
from pathlib import Path
import struct
import uuid
import zlib

PACK = Path(__file__).resolve().parent
NAMESPACE = uuid.UUID("479ee5c4-262e-48ad-ac93-da15becfce29")
SCENE_VERSION = 24
MARKERS = "Textures/FollowMarkers.png"
SCRIPTS = ("LinearMover", "BoundsSweeper", "TeleportAndSwitchController", "LifecycleController")


def guid(path):
    return "((" + ", ".join(map(str, uuid.uuid5(NAMESPACE, path).bytes)) + "))"


def meta(path, importer, settings=""):
    return f"(\n    schema_version: 2,\n    guid: {guid(path)},\n    importer: {importer},\n{settings})\n"


def png():
    def color(x, y):
        if (x, y) == (63, 31):
            return (24, 104, 83, 255)  # Solid floor for the fractional-edge probe.
        if x < 32:
            if (x in (15, 16) and 4 <= y <= 27) or (y in (15, 16) and 4 <= x <= 27):
                return (63, 226, 210, 255)
            if 12 <= x <= 19 and 12 <= y <= 19:
                return (14, 72, 83, 255)
        elif 6 <= y <= 24 and 33 <= x <= 61 and (y == 24 or (x - 33) % 4 == 0 and y >= (6 if x % 8 == 1 else 16)):
            return (248, 174, 53, 255)
        return (0, 0, 0, 0)

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    rows = b"".join(b"\0" + bytes(channel for x in range(64) for channel in color(x, y)) for y in range(32))
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">2I5B", 64, 32, 8, 6, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(rows, 0)) + chunk(b"IEND", b""))


def entity(stable_id, name, position, *components, scale=(1.0, 1.0, 1.0), parent="None"):
    rows = [
        f'stable_id: {stable_id}, name: {json.dumps(name)}, tag: "", parent_id: {parent}, sibling_index: {stable_id}, active: true',
        f"translation: {position}, rotation: (0.0, 0.0, 0.0, 1.0), scale: {scale}",
        *components,
    ]
    return "        (\n" + "".join(f"            {row},\n" for row in rows) + "        ),\n"


def sprite(slice_id, order=0):
    return (f'sprite: Some((sprite_guid: Some({guid(MARKERS)}), sprite_path: "{MARKERS}", '
            f"sprite_slice_id: {slice_id}, order_in_layer: {order}))")


def script(name, field=None):
    path = f"Scripts/{name}.js"
    fields = f'[(name: "{field}", value: Bool(true))]' if field else "[]"
    return (f'scripts: [(slot_id: 1, enabled: true, script_path: "{path}", '
            f"script_guid: Some({guid(path)}), fields: {fields})]")


def camera(position, *, pixel=True, perspective=False, follow=True, damping=0.10,
           bounds=None, teleport=0.0, mode="Smooth", snap_on_start=True):
    projection = "Perspective" if perspective else "Orthographic"
    pixel_settings = "Some((reference_resolution: (320, 180), assets_pixels_per_unit: 32))" if pixel else "None"
    components = [f"camera: Some((projection: {projection}, orthographic_size: 2.8125, "
                  f"fov_y_degrees: 60.0, near: 0.1, far: 500.0, active: true, "
                  f"clear_flags: SolidColor, clear_color: (0.08, 0.02, 0.10, 1.0), pixel_perfect_2d: {pixel_settings}))"]
    if follow:
        bounds_fields = f", bounds_enabled: true, bounds_min: {bounds[0]}, bounds_max: {bounds[1]}" if bounds else ""
        snap = str(snap_on_start).lower()
        components.append(f"camera_follow_2d: Some((target: Entity(2), dead_zone: (2.0, 1.0), "
                          f"damping: ({damping}, {damping}), snap_on_start: {snap}, "
                          f"on_target_changed: {mode}, teleport_distance: {teleport}{bounds_fields}))")
    return entity(1, "Camera", position, *components)


def scene(name, entities, version=SCENE_VERSION):
    return f'(\n    schema_version: {version}, name: "{name}", entities: [\n' + "".join(entities) + "    ],\n)\n"


def sources():
    yield "meproject.ron", (
        '(\n    name: "Camera Follow 2D",\n    engine_version: "2.0.0-alpha.0",\n'
        '    template: Some(Canvas2D),\n    startup_scene: "scenes/Case01_DeadZoneDamping.mscene.ron",\n)\n'
    )
    yield MARKERS, png()
    yield MARKERS + ".meta", meta(MARKERS, "Sprite", """    sprite: (pixels_per_unit: 32.0, filter_mode: Nearest, srgb: true,
        mode: Multiple, next_slice_id: 4, slices: [
            (id: 1, name: "Reticle", rect_px: (0, 0, 32, 32)),
            (id: 2, name: "Ruler", rect_px: (32, 0, 32, 31)),
            (id: 3, name: "Floor", rect_px: (63, 31, 1, 1), pivot: Some((0.0, 0.5))),
        ],
    ),
""")
    for name in SCRIPTS:
        path = f"Scripts/{name}.js"
        yield path + ".meta", meta(path, "Script")

    origin = (0.0, 0.0, 10.0)
    runner = entity(2, "Target_A", (0.0, 0.0, 0.0), sprite(1), script("LinearMover"))
    ruler = entity(3, "Ruler", (1.0, -0.75, 0.0), sprite(2))
    yield from scene_asset("Case01_DeadZoneDamping", [camera(origin), runner, ruler])

    regular = ((-8.0, -1.0), (12.0, 3.0))
    sweep = entity(2, "Target_A", (0.0, -5.0, 0.0), sprite(1), script("BoundsSweeper"))
    yield from scene_asset("Case02_BoundsClampAndCenter", [camera(origin, bounds=regular), sweep, ruler])

    fractional = ((0.01, -1.0), (20.02, 3.0))
    sweep = entity(2, "Target_A", (8.02, -5.0, 0.0), sprite(1), script("BoundsSweeper", "fractional"))
    # A solid span covers exactly the legal texels [1, 640). One texel outside exposes the purple clear color.
    floor = entity(4, "LegalTexels", (0.03125, 1.0, 0.0), sprite(3, -10), scale=(639.0, 512.0, 1.0))
    yield from scene_asset("Case02b_FractionalBounds", [camera(origin, bounds=fractional), sweep, ruler, floor])

    switch_bounds = ((-8.0, -4.0), (12.0, 4.0))
    alternate = entity(3, "Target_B", (-6.0, 0.0, 0.0), sprite(2))
    for mode in ("Smooth", "Snap"):
        switch = script("TeleportAndSwitchController", "snap" if mode == "Snap" else None)
        target = entity(2, "Target_A", (2.0, 0.0, 0.0), sprite(1), switch)
        yield from scene_asset(f"Case03_Switch{mode}", [camera(origin, bounds=switch_bounds, teleport=8.0, mode=mode), target, alternate])

    target = entity(2, "Target_A", (0.0, 0.0, 0.0), sprite(1))
    controller = entity(4, "Controller", (0.0, 0.0, 0.0), script("LifecycleController"))
    child = entity(5, "CameraChild", (0.0, 0.0, 0.0), parent="Some(1)")
    yield from scene_asset("Case04_TargetLifecycle", [camera(origin, teleport=8.0), target, ruler, controller, child])

    # Invisible motion still detects bad follow writes in the old/perspective paths.
    runner_hidden = entity(2, "Target_A", (0.0, 0.0, 0.0), script("LinearMover"))
    legacy = (-1.25, 0.75, 10.0)
    yield from scene_asset("Case05_LegacyOrtho", [camera(legacy, follow=False), runner_hidden, ruler], version=4)
    yield from scene_asset("Case05_StandardOrtho", [camera(legacy, follow=False, pixel=False), runner_hidden, ruler], version=4)
    yield from scene_asset("Case05_LegacyPerspective", [camera(legacy, perspective=True, pixel=False), runner_hidden, ruler])
    yield from scene_asset("Case05_PerspectiveControl", [camera(legacy, follow=False, perspective=True, pixel=False), runner_hidden, ruler], version=4)
    resize = entity(2, "Target_A", (15.0, 0.0, 0.0), sprite(1))
    yield from scene_asset("StandardBoundsResize", [camera(origin, pixel=False, damping=0.0, bounds=switch_bounds), resize, ruler])
    yield from scene_asset("Case06_EditorLifecycle", [camera((-2.0, 1.5, 10.0), damping=0.15), runner, ruler])


def scene_asset(name, entities, version=SCENE_VERSION):
    path = f"scenes/{name}.mscene.ron"
    yield path, scene(name, entities, version)
    yield path + ".meta", meta(path, "Scene")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="verify checked-in fixture bytes")
    args = parser.parse_args()
    mismatches = []
    for relative, data in sources():
        path = PACK / relative
        if isinstance(data, str):
            data = data.encode()
        if args.check:
            actual = path.read_bytes() if path.is_file() else None
            if actual is not None and path.suffix != ".png":
                actual = actual.replace(b"\r\n", b"\n")
            if actual != data:
                mismatches.append(relative)
        else:
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(data)
    if mismatches:
        raise SystemExit("Fixture byte mismatch: " + ", ".join(mismatches))


if __name__ == "__main__":
    main()
