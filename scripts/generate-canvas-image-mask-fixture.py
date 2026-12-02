#!/usr/bin/env python3
"""Generate the Canvas image mask acceptance inputs using only the standard library."""

import argparse
import hashlib
import json
import math
from collections import Counter
from pathlib import Path
from struct import pack
from uuid import NAMESPACE_URL, uuid5
from zlib import compress, crc32


PACK = Path("assets/canvas-image-mask")
SHEET = "Textures/mask_sheet.png"
ATLAS = "MaskUiAtlas.spriteatlas.ron"
MAIN = "scenes/Main.mscene.ron"
WORLD = "scenes/WorldTilt.mscene.ron"
REPLAY = "repros/mask_flow.ron"
SPEC = {
    "path": "docs/designs/canvas-image-mask.md",
    "section": "6",
    "base_commit": "ac3d1cd0af90fe87d5ab7f156e04e60bfb8f3d8f",
    "reviewed_sha256": "d1d95c79cc222fbcb5c64547bacf5febf9a4a6b214c9006b2d4a4723823c8179",
}
SLICES = (
    (1, "RingFrame", (0, 0, 128, 128)),
    (2, "BleedNeighbor", (128, 0, 64, 128)),
    (3, "DiamondMask", (192, 0, 64, 64)),
)
BG = (24, 28, 36, 255)
PINK = (255, 0, 128, 255)
GREEN = (0, 255, 102, 255)
AMBER = (255, 200, 0, 255)
ORANGE = (255, 102, 0, 255)
STEEL = (51, 68, 85, 255)
VIOLET = (153, 51, 255, 255)
CYAN = (0, 255, 255, 255)
SLATE = (68, 85, 102, 255)
YELLOW = (255, 238, 0, 255)
BLUE = (0, 128, 255, 255)
MINT = (51, 255, 204, 255)
CLEAR = (0, 0, 0, 0)


def identity(path):
    return uuid5(NAMESPACE_URL, (PACK / path).as_posix())


def ron_tuple(values):
    return "(" + ", ".join(map(str, values)) + ")"


def guid(path):
    return f"({ron_tuple(identity(path).bytes)})"


def color(rgba):
    return ron_tuple(round(channel / 255, 8) for channel in rgba)


def pixel(x, y):
    if x < 128:
        if 40 <= x < 88 and 40 <= y < 88:
            return CLEAR
        if 24 <= x < 104 and 24 <= y < 104:
            return (*AMBER[:3], 102)
        return AMBER
    if x < 192:
        return (255, 0, 255, 255)
    if y < 64 and abs(x - 223.5) + abs(y - 31.5) <= 30:
        return (0, 220, 255, 255)
    return CLEAR


def texture():
    def chunk(kind, data):
        return pack(">I", len(data)) + kind + data + pack(">I", crc32(kind + data))

    rows = b"".join(b"\0" + b"".join(bytes(pixel(x, y)) for x in range(256)) for y in range(128))
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", pack(">IIBBBBB", 256, 128, 8, 6, 0, 0, 0))
            + chunk(b"IDAT", compress(rows, 9)) + chunk(b"IEND", b""))


def sidecar(path, importer, settings=""):
    return f"(\n    schema_version: 2,\n    guid: {guid(path)},\n    importer: {importer},\n{settings})\n"


def sprite_settings():
    rows = "".join(f'            (id: {number}, name: "{name}", rect_px: {ron_tuple(rect)}),\n' for number, name, rect in SLICES)
    return ("    sprite: (filter_mode: Linear, srgb: true, mode: Multiple, next_slice_id: 4,\n"
            f"        slices: [\n{rows}        ],\n    ),\n")


def atlas():
    rows = "".join(f'        Sprite(guid: {guid(SHEET)}, path: "{(PACK / SHEET).as_posix()}", slice_id: {number}),\n' for number, _, _ in SLICES)
    return f"(\n    schema_version: 1,\n    max_page_size: 2048,\n    padding_px: 0,\n    entries: [\n{rows}    ],\n)\n"


def rect(x, y, w, h, *, anchor=(0.0, 1.0), pivot=(0.0, 1.0), angle=0.0):
    return (f"rect_transform: Some((anchor_min: {ron_tuple(anchor)}, anchor_max: {ron_tuple(anchor)}, pivot: {ron_tuple(pivot)}, "
            f"anchored_position: ({x}, {-y}), size_delta: ({w}, {h}), rotation_degrees: {angle}))")


def image(rgba=(255, 255, 255, 255), *, raycast=False, slice_id=None):
    source = ""
    if slice_id is not None:
        source = f', sprite_guid: Some({guid(SHEET)}), sprite_path: "{(PACK / SHEET).as_posix()}", sprite_slice_id: {slice_id}, preserve_aspect: false'
    return f"ui_image: Some((color: {color(rgba)}, raycast_target: {str(raycast).lower()}{source}))"


def mask(slice_id=1, *, show=False, cutoff=0.05, raycast=False):
    return (image(raycast=raycast, slice_id=slice_id),
            f"ui_mask: Some((enabled: true, show_mask_graphic: {str(show).lower()}, alpha_cutoff: {cutoff:.2f}))")


def rect_mask(padding):
    return f"ui_rect_mask_2d: Some((enabled: true, padding: {ron_tuple(padding)}, softness: (0, 0)))"


class Scene:
    def __init__(self, name, *, perspective=False):
        self.name = name
        self.entities = []
        projection = "Perspective" if perspective else "Orthographic"
        self.camera = self.add("Main Camera", None,
            f"camera: Some((projection: {projection}, orthographic_size: 5.0, fov_y_degrees: 60.0, near: 0.1, far: 100.0, clear_flags: SolidColor, clear_color: {color(BG)}, active: true))",
            translation=(0.0, 0.0, 10.0))

    def add(self, name, parent, *components, translation=(0.0, 0.0, 0.0), rotation=(0.0, 0.0, 0.0, 1.0)):
        entity = len(self.entities) + 1
        binding = f"Some({parent})" if parent is not None else "None"
        fields = (f'stable_id: {entity}, name: "{name}", tag: "", parent_id: {binding}, sibling_index: {entity}',
                  f"translation: {ron_tuple(translation)}, rotation: {ron_tuple(rotation)}, scale: (1.0, 1.0, 1.0)", *components)
        self.entities.append("        (\n" + "".join(f"            {field},\n" for field in fields) + "        ),\n")
        return entity

    def button(self, name, parent, bounds, rgba):
        # Keep pixel probes stable across focus, hover and held states.
        tints = ", ".join(f"{state}_color: (1.0, 1.0, 1.0, 1.0)" for state in ("normal", "hovered", "focused", "pressed"))
        return self.add(name, parent, bounds, image(rgba, raycast=True), f"ui_button: Some((interactable: true, {tints}))")

    def ron(self):
        return ('// Authored against scene schema 30 and the additive UiMask RON contract in §1.2 and §5.\n'
                f'(\n    schema_version: 30,\n    name: "{self.name}",\n    entities: [\n{"".join(self.entities)}    ],\n)\n')


def main_scene():
    scene = Scene("Canvas Image Mask")
    root = scene.add("Canvas", None,
        "rect_transform: Some((anchor_min: (0.0, 0.0), anchor_max: (1.0, 1.0), pivot: (0.0, 1.0), size_delta: (0.0, 0.0)))",
        "ui_canvas: Some((render_mode: ScreenSpaceOverlay, scale_mode: ScaleWithScreenSize, reference_resolution: (1280.0, 720.0)))")

    scene.button("Btn_UnderHole", root, rect(96, 96, 160, 160), PINK)
    a1 = scene.add("Mask_ShowGraphic", root, rect(48, 48, 256, 256), *mask(show=True, raycast=True))
    scene.button("Btn_MaskedA1", a1, rect(0, 0, 208, 256), GREEN)
    scene.button("Btn_UnderBandA2", root, rect(384, 96, 160, 160), ORANGE)
    a2 = scene.add("Mask_HideGraphic", root, rect(336, 48, 256, 256), *mask(cutoff=0.50, raycast=True))
    scene.button("Btn_MaskedA2", a2, rect(0, 0, 208, 256), GREEN)

    scene.button("Btn_UnderCornerB", root, rect(864, 88, 192, 192), STEEL)
    center = (0.5, 0.5)
    rotated = scene.add("Mask_Rot45", root, rect(960, 184, 192, 192, pivot=center, angle=45), *mask())
    scene.button("Btn_RotClippedSquare", rotated, rect(0, 0, 192, 192, anchor=center, pivot=center, angle=-45), VIOLET)
    scene.add("Band_Horizontal", rotated, rect(0, 0, 352, 24, anchor=center, pivot=center, angle=-45), image(CYAN))

    zone_c = rect(0, 0, 256, 256)
    scene.button("Btn_UnderNestC", root, rect(192, 408, 256, 256), SLATE)
    l1 = scene.add("Rect_L1", root, rect(192, 408, 256, 256), rect_mask((40, 0, 40, 0)))
    l2 = scene.add("Mask_L2_Ring", l1, zone_c, *mask())
    l3 = scene.add("Rect_L3", l2, zone_c, rect_mask((0, 28, 0, 28)))
    # A 240x256 diamond isolates the specified L4 point while passing the L1-, L2- and L3-only probes.
    l4 = scene.add("Mask_L4_Diamond", l3, rect(8, 0, 240, 256), *mask(3))
    scene.button("Btn_DeepTarget", l4, rect(-8, 0, 256, 256), YELLOW)

    scene.button("Btn_SafeUnderMissing", root, rect(688, 400, 224, 256), BLUE)
    missing = scene.add("Mask_MissingSlice", root, rect(688, 400, 224, 256), *mask(9999, raycast=True))
    scene.button("Btn_LeakedIfOpen", missing, rect(0, 0, 224, 256), (255, 0, 0, 255))

    # At 2x scale, 0.20 puts the bilinear crossing exactly between the 0 and 0.40 texels.
    cancel = scene.add("Mask_CancelBench", root, rect(960, 400, 256, 256), *mask(cutoff=0.20, raycast=True))
    viewport_id, content_id = len(scene.entities) + 2, len(scene.entities) + 3
    scroll = scene.add("Scroll_CancelBench", cancel, zone_c, image(CLEAR, raycast=True),
        f"ui_scroll_rect: Some((enabled: true, viewport: Entity({viewport_id}), content: Entity({content_id}), horizontal: false, vertical: true, movement_type: Clamped, scroll_sensitivity: 64.0, drag_threshold_px: 6.0, normalized_position: (0.0, 1.0)))")
    viewport = scene.add("Viewport_CancelBench", scroll, zone_c, rect_mask((0, 0, 0, 0)))
    content = scene.add("Content_CancelBench", viewport, rect(0, 0, 256, 384))
    scene.button("Btn_CancelTarget", content, rect(88, 176, 80, 64), MINT)
    # Dedicated visible target for the Editor's runtime-invalidation and IME probe.
    field = scene.add("Input_RuntimeInvalidation", cancel, rect(12, 208, 56, 32), image(STEEL, raycast=True),
        f'ui_input_field: Some((text: "", text_entity: Entity({len(scene.entities) + 2})))')
    scene.add("Input_RuntimeInvalidation_Text", field, rect(4, 4, 48, 24), 'ui_text: Some((text: "", raycast_target: false))')
    return scene.ron()


def world_scene():
    scene = Scene("Canvas Image Mask World Tilt", perspective=True)
    half_yaw = math.radians(15)
    canvas = scene.add("World_TiltCanvas", None, rect(0, 0, 256, 256, anchor=(0.5, 0.5), pivot=(0.5, 0.5)),
        f"ui_canvas: Some((render_mode: WorldSpace, camera_binding: Entity({scene.camera}), world_pixels_per_unit: 50.0))",
        rotation=(0.0, round(math.sin(half_yaw), 12), 0.0, round(math.cos(half_yaw), 12)))
    scene.button("Btn_TiltUnderHole", canvas, rect(80, 80, 96, 96), PINK)
    tilt = scene.add("Mask_Tilt", canvas, rect(0, 0, 256, 256), *mask(raycast=True))
    scene.button("Btn_TiltMasked", tilt, rect(0, 0, 256, 256), GREEN)
    return scene.ron()


def click(x, y, target):
    return (("Press", x, y), ("Release", x, y)), {"click": target}


STEPS = (
    click(176, 176, "Btn_UnderHole"), click(112, 176, "Btn_MaskedA1"),
    click(400, 176, "Btn_UnderBandA2"), click(360, 176, "Btn_MaskedA2"),
    ((("Press", 360, 176), ("Move", 464, 176), ("Release", 464, 176)), {}),
    click(876, 100, "Btn_UnderCornerB"), click(960, 184, "Btn_UnderCornerB"), click(960, 96, "Btn_RotClippedSquare"),
    click(216, 536, "Btn_UnderNestC"), click(320, 536, "Btn_UnderNestC"), click(320, 424, "Btn_UnderNestC"),
    click(256, 456, "Btn_UnderNestC"), click(256, 536, "Btn_DeepTarget"), click(800, 528, "Btn_SafeUnderMissing"),
    ((("Press", 1088, 620), ("Wheel", 1088, 620, 0, -1), ("Release", 1088, 544)),
     {"cancel": {"target": "Btn_CancelTarget", "reason": "Wheel"}}),
    ((("Press", 256, 536), ("FocusLost",), ("Release", 256, 536)),
     {"cancel": {"target": "Btn_DeepTarget", "reason": "Host"}}),
    ((("Resize", 960, 540),), {}),
    click(132, 132, "Btn_UnderHole"), click(720, 72, "Btn_RotClippedSquare"),
    click(192, 402, "Btn_DeepTarget"), click(600, 396, "Btn_SafeUnderMissing"),
)


def replay():
    rows = []
    for step, (events, _) in enumerate(STEPS, 1):
        actions = [kind + (ron_tuple(args if kind == "Resize" else map(float, args)) if args else "") for kind, *args in events]
        frame = f"Frame([{', '.join(actions)}])" if len(actions) > 1 else actions[0]
        rows.append(f"    {frame}, // Step {step:02}\n")
    return "// Start at 1280 x 720. Each top-level item is one replay frame.\n[\n" + "".join(rows) + "]\n"


MAIN_PIXELS = (
    ("A1.Hole", 176, 176, PINK), ("A1.Band", 112, 176, GREEN), ("A1.Graphic", 280, 176, AMBER), ("A1.Rightmost", 303, 176, AMBER),
    ("A2.Band", 400, 176, ORANGE), ("A2.Outer", 360, 176, GREEN), ("A2.HiddenGraphic", 568, 176, BG),
    ("B.Wing", 800, 184, BG), ("B.Tip", 856, 184, CYAN), ("B.Corner", 876, 100, STEEL), ("B.Hole", 960, 184, STEEL), ("B.Top", 960, 96, VIOLET),
    ("C.L1", 216, 536, SLATE), ("C.L2", 320, 536, SLATE), ("C.L3", 320, 424, SLATE), ("C.L4", 256, 456, SLATE), ("C.Intersection", 256, 536, YELLOW),
    ("D1.Closed", 800, 528, BLUE),
)
WORLD_PROBES = (
    ("Hole", 640, PINK, "Btn_TiltUnderHole"), ("Near", 520, GREEN, "Btn_TiltMasked"),
    ("NearEdge", 500, GREEN, "Btn_TiltMasked"), ("Far", 736, GREEN, "Btn_TiltMasked"), ("FarOutside", 780, BG, None),
)


def resolution_truth(width, height):
    scaled = width == 960
    count = Counter({"Btn_LeakedIfOpen": 0, "Btn_CancelTarget": 0})
    clicks, cancels = [], []
    steps = []
    for step, (events, expected) in enumerate(STEPS, 1):
        target = expected.get("click")
        cancel = expected.get("cancel")
        if target:
            count[target] += 1
            clicks.append({"step": step, "target": target, "target_count": count[target]})
        if cancel:
            cancels.append({"step": step, "ordinal": len(cancels) + 1, **cancel})
        if (step >= 17) == scaled:
            steps.append({"step": step, "events": events, "clicks": clicks[-1:] if target else [], "cancels": cancels[-1:] if cancel else []})
        if not scaled and step == 16:
            break

    def point(x, y):
        return [x * width // 1280, y * height // 720]

    pixels = [{"id": name, "at": point(x, y), "rgba": rgba} for name, x, y, rgba in MAIN_PIXELS]
    pixels.append({"id": "D2.BeforeWheel" if not scaled else "D2.OldTargetAfterWheel", "at": point(1088, 620), "rgba": BG if scaled else MINT})
    if scaled:
        pixels.append({"id": "D2.HoleAfterWheel", "at": [816, 408], "rgba": BG})
    drag = [("Press", *point(1088, 620)), ("Move", *point(1088, 608)), ("Move", *point(1088, 552)), ("Release", *point(1088, 552))]
    return {
        "schema_version": 1, "spec": SPEC, "resolution": [width, height],
        "pixel_format": "Rgba8UnormSrgb", "channel_error": {"endpoints": 0, "intermediate": 1, "editor_vs_player_same_adapter": 1},
        "main": {"scene": MAIN, "pixel_phase": "after_step_21" if scaled else "initial", "pixels": pixels},
        "world_tilt": {"scene": WORLD, "pixel_phase": "initial", "probes": [
            {"id": name, "at": point(x, 360), "rgba": rgba, "hit": target} for name, x, rgba, target in WORLD_PROBES]},
        "replay": {"path": REPLAY, "steps": steps, "through_step": 21 if scaled else 16,
                   "cumulative": {"clicks": len(clicks), "cancels": len(cancels), "button_clicks": count}},
        "separate_drag_probe": {"phase": "fresh_scene", "events": drag, "clicks": 0,
            "cancels": [{"target": "Btn_CancelTarget", "reason": "ScrollCapture"}]},
        "separate_editor_probe": {"id": "IM-RuntimeInvalidationCancel", "mask": "Mask_CancelBench",
            "button": "Btn_CancelTarget", "input_field": "Input_RuntimeInvalidation", "preedit": "遮罩",
            "mutations": [{"sprite_slice_id": 9999}, {"size_delta": [0, 0]}],
            "expect": {"cancel_reason": "ReceiverInvalid", "ime_preedit": "", "release_clicks": 0}},
    }


def fixture():
    assets = (
        (SHEET, "Sprite", texture(), sprite_settings()), (ATLAS, "SpriteAtlas", atlas(), ""),
        (MAIN, "Scene", main_scene(), ""), (WORLD, "Scene", world_scene(), ""), (REPLAY, "Raw", replay(), ""),
        *((f"repros/truth-{w}x{h}.json", "Raw", json.dumps(resolution_truth(w, h), ensure_ascii=False, indent=2) + "\n", "")
          for w, h in ((1280, 720), (960, 540))),
    )
    files = {}
    for path, importer, content, settings in assets:
        files[path] = content if isinstance(content, bytes) else content.encode("utf-8")
        files[path + ".meta"] = sidecar(path, importer, settings).encode("utf-8")
    return files


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, default=Path(__file__).resolve().parents[1] / PACK, help="Fixture root")
    parser.add_argument("--check", action="store_true", help="Verify all expected files against fresh generation")
    args = parser.parse_args()
    files = fixture()
    fingerprint = hashlib.sha256()
    for relative, data in sorted(files.items()):
        target = args.out / relative
        if args.check:
            if not target.is_file() or target.read_bytes() != data:
                parser.exit(1, f"Missing or different: {target}\n")
        else:
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(data)
        fingerprint.update(relative.encode("utf-8") + b"\0" + hashlib.sha256(target.read_bytes()).digest())
    print(f"{len(files)} files, {len(files) // 2} asset pairs; SHA-256 {fingerprint.hexdigest()}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
