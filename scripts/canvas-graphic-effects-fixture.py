"""Generate deterministic Canvas Graphic Effects scene, sprite and input fixtures."""

import argparse
import json
import math
from pathlib import Path
from struct import pack
import uuid
from zlib import compress, crc32

ROOT = Path(__file__).resolve().parents[1]
PACK = "assets/canvas-graphic-effects"
PACK_PATH = ROOT / PACK
BLACK, WHITE, RED, CYAN, GREEN, YELLOW = ((0, 0, 0, 255), (255, 255, 255, 255), (255, 0, 0, 255),
    (0, 255, 255, 255), (0, 255, 0, 255), (255, 255, 0, 255))
TRANSPARENT = (0, 0, 0, 0)
SCALER = "scale_mode: ScaleWithScreenSize, reference_resolution: (320.0, 180.0), match_width_or_height: 0.5"
SPRITE = "textures/Coverage.png"
PREFAB = "prefabs/EffectsUnit.prefab.ron"
LEGACY_BIN = "scenes/Legacy.mscene.bin"


def ron_tuple(values):
    return "(" + ", ".join(("NaN" if isinstance(value, float) and math.isnan(value) else str(value) for value in values)) + ")"


def guid(path):
    return "(" + ron_tuple(uuid.uuid5(uuid.NAMESPACE_URL, "mengine/" + PACK + "/" + path).bytes) + ")"


def rgba(color):
    return ron_tuple(float(c) / 255 for c in color)


def rect(x, y, w, h, rotation=0.0):
    return ("rect_transform: Some((anchor_min: (0.0, 1.0), anchor_max: (0.0, 1.0), pivot: (0.0, 1.0), "
            f"anchored_position: ({x}, {-y}), size_delta: ({w}, {h}), rotation_degrees: {rotation}))")


def image(color=WHITE, *, slice_id=0, mode="Simple", extra="", missing=False, alpha=None, raycast=False):
    sprite = ""
    if missing:
        sprite = f', sprite_guid: Some({guid("missing/Absent.png")}), sprite_path: "{PACK}/missing/Absent.png"'
    elif slice_id:
        sprite = f', sprite_guid: Some({guid(SPRITE)}), sprite_path: "{PACK}/{SPRITE}", sprite_slice_id: {slice_id}'
    tint = rgba(color) if alpha is None else ron_tuple((*[x / 255 for x in color[:3]], alpha))
    return f"ui_image: Some((color: {tint}, draw_mode: {mode}, raycast_target: {str(raycast).lower()}{sprite}{extra}))"


def text(label="O", size=30.0, extra=""):
    return (f"ui_text: Some((text: {json.dumps(label)}, font_size: {size}, v_align: Middle, h_align: Center, "
            f"wrap: false, color: {rgba(WHITE)}{extra}))")


def shadow(offset=(8.0, 8.0), color=RED, enabled=True, alpha=None):
    c = rgba(color) if alpha is None else ron_tuple((*[x / 255 for x in color[:3]], alpha))
    return f"ui_shadow: Some((enabled: {str(enabled).lower()}, color: {c}, offset: {ron_tuple(offset)}))"


def outline(width=2.0, color=CYAN, enabled=True):
    return f"ui_outline: Some((enabled: {str(enabled).lower()}, color: {rgba(color)}, width: {width}))"


MASK = "ui_rect_mask_2d: Some(())"
BUTTON = ("ui_button: Some((normal_color: (1.0, 1.0, 1.0, 1.0), hovered_color: (1.0, 1.0, 1.0, 1.0), "
          "pressed_color: (1.0, 1.0, 1.0, 1.0), focused_color: (1.0, 1.0, 1.0, 1.0)))")


class Scene:
    def __init__(self):
        self.records = {}

    def add(self, name, *fields, parent=None, stable_id=None, pos=(0.0, 0.0, 0.0)):
        number = stable_id if stable_id is not None else max(self.records, default=0) + 1
        assert number not in self.records and (parent is None or parent in self.records)
        ancestry = "None" if parent is None else f"Some({parent})"
        fields = (f"stable_id: {number}, name: {json.dumps(name)}, tag: \"\", parent_id: {ancestry}, sibling_index: {number}",
            f"translation: {ron_tuple(pos)}, rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0)", *fields)
        self.records[number] = "        (\n" + "".join(f"            {field},\n" for field in fields) + "        ),"
        return number

    def camera(self, color=BLACK):
        return self.add("MainCamera", f"camera: Some((projection: Orthographic, orthographic_size: 0.9, fov_y_degrees: 60.0, clear_flags: SolidColor, "
            f"clear_color: {rgba(color)}, near: 0.01, far: 100.0, active: true))", pos=(0.0, 0.0, 10.0))

    def canvas(self, scaler=SCALER, mode="ScreenSpaceOverlay", extra="", *, name="Canvas", pos=(0.0, 0.0, 0.0)):
        # Screen roots use the game extent. The world root's pivot fixes its local upper-left corner.
        bounds = rect(0, 0, 320, 180) if mode == "WorldSpace" else (
            "rect_transform: Some((anchor_min: (0.0, 0.0), anchor_max: (1.0, 1.0), pivot: (0.0, 1.0), size_delta: (0.0, 0.0)))")
        return self.add(name, bounds, f"ui_canvas: Some((render_mode: {mode}, {scaler}{extra}))", pos=pos)

    def serialize(self, name, version=30):
        return f"(\n    schema_version: {version},\n    name: {json.dumps(name)},\n    entities: [\n" + "\n".join(self.records.values()) + "\n    ],\n)\n"


def overlay(background=BLACK):
    scene = Scene()
    scene.camera(background)
    return scene, scene.canvas()


def layers(case):
    scene, root = overlay()
    if case in ("RectClipped", "OutsideSource", "FullyClipped"):
        bounds = {"RectClipped": (0, 0, 84, 180), "OutsideSource": (84, 0, 42, 180), "FullyClipped": (92, 0, 42, 180)}
        clip = scene.add("Clip", rect(*bounds[case]), MASK, parent=root)
        offset = bounds[case][0]
    else:
        clip, offset = root, 0
    scene.add("ReferenceGraphic", rect(40 - offset, 40, 40, 24), image(), shadow(),
              outline(enabled=case != "OutlineOff"), parent=clip, stable_id=10)
    if case == "LaterSibling":
        scene.add("LaterGreen", rect(84, 66, 8, 8), image(GREEN), parent=root, stable_id=11)
    return scene


def alpha_scene(soft=False):
    scene, root = overlay(TRANSPARENT)
    if soft:
        scene.add("SoftEdge", rect(24, 12, 32, 32), image(slice_id=4), outline(), parent=root, stable_id=10)
        scene.add("Fractional", rect(110, 12, 32, 32), image(slice_id=4),
                  shadow((0.5, -7.5)), outline(1.5), parent=root, stable_id=11)
    else:
        group = scene.add("HalfGroup", rect(0, 0, 320, 180), "ui_canvas_group: Some((alpha: 0.625))", parent=root)
        group = scene.add("NestedGroup", rect(0, 0, 320, 180), "ui_canvas_group: Some((alpha: 0.8))", parent=group)
        scene.add("HalfTexel", rect(40, 40, 32, 32), image(slice_id=2, alpha=0.5),
                  shadow((32.0, 0.0), alpha=0.5), parent=group, stable_id=10)
        # Overlap at the left edge is absent at x=90. The reference alpha is independent of RGB transfer.
    return scene


def empty_scene():
    scene, root = overlay()
    scene.add("ZeroFill", rect(20, 20, 46, 24), image(slice_id=1, mode="Filled", raycast=True, extra=", fill: (method: Horizontal, amount: 0.0)"),
              shadow(), outline(), BUTTON, parent=root, stable_id=10)
    scene.add("EmptyText", rect(96, 20, 46, 24), text(""), shadow(), outline(), parent=root, stable_id=11)
    group = scene.add("ZeroGroup", rect(160, 20, 64, 56), "ui_canvas_group: Some((alpha: 0.0))", parent=root)
    scene.add("ZeroGroupImage", rect(0, 0, 46, 24), image(), shadow(), outline(), parent=group, stable_id=20)
    scene.add("ZeroParameters", rect(220, 20, 46, 24), image(), shadow((0.0, 0.0)), outline(0.0), parent=root, stable_id=21)
    return scene


def coverage_scene(missing_effects=True):
    scene, root = overlay()
    entries = [
        ("TextureHole", (20, 20, 32, 32), image(slice_id=3)),
        ("Rounded", (76, 20, 36, 32), image(extra=", corner_radius: 8.0")),
        ("Sliced", (132, 20, 48, 32), image(slice_id=1, mode="Sliced")),
        ("Tiled", (198, 20, 48, 32), image(slice_id=1, mode="Tiled")),
        ("Aspect", (260, 20, 28, 36), image(slice_id=6, extra=", preserve_aspect: true")),
        ("HalfFill", (20, 96, 36, 24), image(slice_id=1, mode="Filled", extra=", fill: (method: Horizontal, amount: 0.5)")),
        ("MissingSprite", (85, 96, 32, 32), image(missing=True)),
        ("GlyphHole", (140, 80, 56, 62), text("O", 40.0)),
    ]
    for i, (name, box, graphic) in enumerate(entries, 10):
        effects = () if name == "MissingSprite" and not missing_effects else (shadow((6.0, 6.0)), outline())
        scene.add(name, rect(*box), graphic, *effects, parent=root, stable_id=i)
    return scene


def mask_scene(show, effects=True):
    scene, root = overlay()
    clip = scene.add("OuterRectMask", rect(28, 26, 60, 54), MASK, parent=root)
    scroll = scene.add("ScrollRect", rect(0, 0, 60, 54), "ui_scroll_rect: Some((viewport: Entity(5), content: Entity(6)))", parent=clip)
    view = scene.add("ScrollViewport", rect(0, 0, 60, 54), MASK, parent=scroll)
    content = scene.add("ScrollContent", rect(0, 0, 60, 54), parent=view)
    extra = (shadow(), outline()) if effects else ()
    node = scene.add("MaskGraphic", rect(4, 4, 32, 32), image(slice_id=3),
        f"ui_mask: Some((enabled: true, show_mask_graphic: {str(show).lower()}, alpha_cutoff: 0.5))", *extra, parent=content, stable_id=10)
    scene.add("MaskedChild", rect(0, 0, 16, 32), image(GREEN), parent=node, stable_id=11)
    return scene


def input_scene(effects):
    scene, root = overlay()
    extra = (shadow(), outline()) if effects else ()
    scene.add("UnderButton", rect(36, 36, 60, 54), image(GREEN, raycast=True), BUTTON, parent=root, stable_id=10)
    scene.add("EffectButton", rect(40, 40, 40, 24), image(raycast=True), BUTTON, *extra, parent=root, stable_id=11)
    scene.add("GroupUnder", rect(100, 36, 54, 54), image(GREEN, raycast=True), BUTTON, parent=root, stable_id=12)
    group = scene.add("PassThroughGroup", rect(104, 40, 50, 44), "ui_canvas_group: Some((blocks_raycasts: false))", parent=root)
    scene.add("PassThroughEffect", rect(0, 0, 36, 24), image(raycast=True), BUTTON, *extra, parent=group, stable_id=20)
    scene.add("TextLink", rect(28, 110, 90, 28), text("<link=effect_link>Link</link>", 18.0, ", rich_text: true, raycast_target: true"),
              *extra, parent=root, stable_id=21)
    scene.add("ZeroFillButton", rect(182, 40, 36, 24), image(mode="Filled", raycast=True, extra=", fill: (method: Horizontal, amount: 0.0)"),
              BUTTON, *extra, parent=root, stable_id=22)
    return scene


def input_replay(scale):
    total = {"UnderButton": 0, "EffectButton": 0, "GroupUnder": 0, "PassThroughEffect": 0, "ZeroFillButton": 0}
    rows = []
    for name, (x, y), clicked in (("Host", (60, 55), "EffectButton"), ("EffectOnly", (86, 69), "UnderButton"),
            ("GroupPassThrough", (114, 50), "GroupUnder"), ("ZeroFillRect", (190, 50), "ZeroFillButton")):
        total[clicked] += 1
        px, py = x * scale + scale // 2, y * scale + scale // 2
        counts = ", ".join(f'("{label}", {count})' for label, count in total.items())
        boxes = ((40, 40, 40, 24), (182, 40, 36, 24))
        rects = ", ".join(f'("{label}", {ron_tuple(x * scale for x in box)})'
                          for label, box in zip(("EffectButton", "ZeroFillButton"), boxes))
        rows.append(f'        (input: "[Press({px}, {py}), Release({px}, {py})]", checks: [(id: "CGE-04-{name}", clicks: [{counts}], rects: [{rects}])]),')
    return "CanvasAcceptance(\n    frames: [\n" + "\n".join(rows) + "\n    ],\n)\n"


def inspector():
    scene, root = overlay()
    scene.add("ImageHost", rect(20, 20, 30, 20), image(), parent=root, stable_id=10)
    scene.add("TextHost", rect(80, 20, 30, 20), text(), parent=root, stable_id=11)
    scene.add("NoGraphic", rect(140, 20, 30, 20), parent=root, stable_id=12)
    scene.add("DualGraphic", rect(200, 20, 30, 20), image(), text(), parent=root, stable_id=13)
    scene.add("OutsideCanvas", rect(260, 20, 30, 20), image(), stable_id=14)
    scene.add("InvalidStored", rect(20, 80, 40, 24), image(), shadow((33.0, float("nan"))), outline(), parent=root, stable_id=15)
    scene.add("ZeroOffset", rect(90, 80, 40, 24), image(), shadow((0.0, 0.0)), outline(), parent=root, stable_id=16)
    return scene


def projections(mode, scale):
    scene = Scene()
    scene.camera()
    extra = ", camera_binding: Entity(1)" if mode != "ScreenSpaceOverlay" else ""
    pos = (-1.6, 0.9, 0.0) if mode == "WorldSpace" else (0.0, 0.0, 0.0)
    if mode == "WorldSpace":
        extra += ", world_pixels_per_unit: 100.0"
    if mode == "ScreenSpaceCamera":
        extra += ", plane_distance: 1.0"
    root = scene.canvas(f"scale_mode: ConstantPixelSize, scale_factor: {scale}", mode, extra, pos=pos)
    scene.add("ProjectionHost", rect(40, 40, 40, 24, 30.0 if mode == "WorldSpace" else 0.0), image(), shadow(), outline(), parent=root, stable_id=10)
    return scene


def link(root, source, keys):
    overrides = f", overridden_fields: {json.dumps(keys)}" if keys else ""
    return (f'prefab_link: Some((source: (guid: Some({guid(PREFAB)}), path: "{PACK}/{PREFAB}"), '
            f"instance_root_id: {root}, source_entity_id: {source}{overrides}))")


def prefab_pair():
    source = Scene()
    source.add("EffectsUnit", rect(0, 0, 44, 32), stable_id=10)
    source.add("EffectGraphic", rect(0, 0, 44, 32), image(), shadow(), outline(), parent=10, stable_id=11)
    scene, canvas = overlay()
    for root, x, variant in ((100, 40, "offset"), (200, 164, "width")):
        scene.add("EffectsUnit", rect(x, 60, 44, 32), link(root, 10, ["rect_transform.anchored_position"]), parent=canvas, stable_id=root)
        s, o, key = (shadow((-6.0, -4.0)), outline(), "ui_shadow.offset") if variant == "offset" else (shadow(), outline(3.0), "ui_outline.width")
        scene.add("EffectGraphic", rect(0, 0, 44, 32), image(), s, o, link(root, 11, [key]), parent=root, stable_id=root + 1)
    return source, scene


def budget(mode):
    scene = Scene()
    scene.camera()
    root = scene.canvas("scale_mode: ConstantPixelSize, scale_factor: 1.0")
    if mode.startswith("Pressure"):
        for i in range(15):
            effects = () if mode.endswith("Off") else (shadow((-32.0, 32.0)), outline(16.0))
            scene.add(f"Pressure_{i:02}", rect(8 + i * 12, 24, 640, 640), image(slice_id=1), *effects, parent=root)
        scene.add("BudgetSentinel", rect(640, 24, 640, 660), image(YELLOW, slice_id=1), *effects, parent=root, stable_id=1000)
    else:
        for i in range(200):
            x, y = (i % 20) * 64, (i // 20) * 32
            graphic = image(slice_id=1) if i % 2 == 0 else text("OOOOOOOOOO", 8.0)
            effects = {"Off": (), "Default": ("ui_shadow: Some(())", "ui_outline: Some(())"),
                       "Max": ("ui_shadow: Some((offset: (-32.0, -32.0)))", "ui_outline: Some((width: 16.0))")}[mode]
            scene.add(f"{'BudgetImage' if i % 2 == 0 else 'BudgetText'}_{i:03}", rect(x, y, 64, 32), graphic, *effects, parent=root)
    return scene


def texture_png():
    width, height = 192, 32
    def rgba_at(x, y):
        index, x = divmod(x, 32)
        if index == 1 or index == 3 and x < 16:
            return 255, 255, 255, 128
        if index == 2 and 8 <= x < 24 and 8 <= y < 24:
            return TRANSPARENT
        if index == 4:
            return 255, 0, 255, 255
        return WHITE
    def chunk(tag, content):
        return pack(">I", len(content)) + tag + content + pack(">I", crc32(tag + content))
    rows = b"".join(b"\0" + b"".join(bytes(rgba_at(x, y)) for x in range(width)) for y in range(height))
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)) + chunk(b"IDAT", compress(rows, 9)) + chunk(b"IEND", b"")



def probes(*rows, channel="rgba", tolerance=0):
    return [{"point": [x, y], channel: value, "tolerance": tolerance} for x, y, value in rows]


def manifest():
    draws = {
        "layer_order": ("LayerOrder", probes((60, 55, WHITE), (80, 60, CYAN), (86, 69, RED), (37, 50, BLACK))),
        "outline_off": ("OutlineOff", probes((80, 60, RED))),
        "rect_clipped": ("RectClipped", probes((60, 55, WHITE), (86, 69, BLACK))),
        "later_sibling": ("LaterSibling", probes((86, 69, GREEN))),
        "half_alpha": ("HalfAlpha", probes((90, 50, 16), channel="alpha", tolerance=1)),
        "outside_source": ("OutsideSource", probes((60, 55, BLACK), (86, 69, RED), (90, 69, BLACK))),
        "fully_clipped": ("FullyClipped", probes((86, 69, BLACK), (94, 69, BLACK))),
        "soft_coverage": ("SoftCoverage", probes((30, 20, 128), (39, 20, 191), (44, 20, 255), channel="alpha", tolerance=1)),
        "empty_coverage": ("EmptyCoverage", probes((23, 24, BLACK), (70, 48, BLACK), (118, 33, BLACK), (168, 30, BLACK),
                                                  (230, 30, WHITE), (269, 30, BLACK))),
        "coverage": ("Coverage", probes((36, 36, BLACK), (28, 36, CYAN), (92, 36, WHITE), (150, 36, WHITE),
             (214, 36, WHITE), (270, 23, BLACK), (270, 38, WHITE), (24, 103, WHITE), (53, 103, BLACK))),
        "coverage_baked": ("Coverage", probes((36, 36, BLACK), (28, 36, CYAN), (150, 36, WHITE), (214, 36, WHITE))),
        "missing_control": ("MissingControl", []),
        "mask_shown": ("MaskShown", probes((34, 38, GREEN), (44, 46, BLACK), (69, 58, RED))),
        "mask_hidden": ("MaskHidden", probes((34, 38, GREEN), (44, 46, BLACK), (69, 58, BLACK))),
        "mask_control": ("MaskControl", probes((34, 38, GREEN), (44, 46, BLACK), (69, 58, BLACK))),
        "hit_effects": ("HitEffects", []),
        "hit_control": ("HitControl", []),
        "prefab_linked": ("DualInstances", probes((52, 72, WHITE), (176, 72, WHITE))),
        "prefab_materialized": ("DualInstances", probes((52, 72, WHITE), (176, 72, WHITE))),
        "legacy_ron": ("Legacy", probes((60, 55, WHITE), (80, 60, BLACK), (86, 69, BLACK))),
        "legacy_bin": ("Legacy", probes((60, 55, WHITE), (80, 60, BLACK), (86, 69, BLACK))),
    }
    common_sizes = [[320, 180], [1280, 720]]
    jobs = {key: {"scene": f"scenes/{scene}.mscene.ron", "sizes": common_sizes, "probes": samples}
            for key, (scene, samples) in draws.items()}
    # The 4x center sample is at p + 0.125 logical units relative to the 1x sample.
    # At the outline's outer edge this introduces 1/8 cyan coverage in linear RGB.
    edge_cyan = round(255 * (1.055 * 0.125 ** (1 / 2.4) - 0.055))
    jobs["layer_order"]["probes"][-1]["expected_by_size"] = {"1280x720": [0, edge_cyan, edge_cyan, 255]}
    # The soft strip is 128/255. The residual outline falls from 127/255 to zero over one sample.
    soft_alpha = round(128 + (1 - 128 / 255) * 0.875 * 127)
    jobs["soft_coverage"]["probes"][1]["expected_by_size"] = {"1280x720": soft_alpha}
    jobs["legacy_bin"]["scene"] = LEGACY_BIN
    jobs["coverage_baked"]["atlas"] = "Coverage.spriteatlas.ron"
    for case in ("coverage", "coverage_baked"):
        jobs[case]["no_magenta_roi"] = [12, 12, 48, 48]
    jobs["prefab_materialized"]["without"] = [PREFAB, PREFAB + ".meta"]
    jobs["layer_order"]["scene_roi"] = [32, 32, 64, 48]
    jobs["layer_order"]["game_controls"] = ["selected", "gizmos_off"]
    for case in ("hit_effects", "hit_control"):
        jobs[case]["input_replays"] = {"320x180": "replays/Hit320.ron", "1280x720": "replays/Hit1280.ron"}
    for case, point in (("OverlayHalf", (30, 27)), ("OverlayDouble", (120, 110)),
                        ("CameraDouble", (120, 110)), ("WorldRotated", (63, 40))):
        jobs[case] = {"scene": f"scenes/{case}.mscene.ron", "sizes": [[320, 180]], "probes": probes((*point, WHITE))}
    for case in ("Off", "Default", "Max", "Pressure", "PressureOff"):
        checks = probes((1000, 300, YELLOW), (1000, 700, BLACK)) if case.startswith("Pressure") else []
        jobs["budget_" + case.lower()] = {"scene": f"scenes/Budget{case}.mscene.ron", "sizes": [[1280, 720]], "probes": checks, "native_px": True}
    equality = [
        {"left": "coverage", "right": "missing_control", "roi": [82, 93, 45, 44], "tolerance": 0},
        {"left": "coverage", "right": "coverage_baked", "tolerance": 1},
        {"left": "mask_hidden", "right": "mask_control", "tolerance": 0},
        {"left": "prefab_linked", "right": "prefab_materialized", "tolerance": 0},
        {"left": "legacy_ron", "right": "legacy_bin", "tolerance": 0},
        {"left": "budget_pressure", "right": "budget_pressureoff", "roi": [960, 20, 320, 700], "tolerance": 0, "native_px": True},
    ]
    return {"version": 1, "frame": 0, "reference_size": [320, 180], "jobs": jobs, "equality": equality,
            "inspector": {"scene": "scenes/Inspector.mscene.ron", "window": [880, 640], "width": 200, "net_width": 184,
                "min_hotspot": [20, 20], "entities": [10, 11, 12, 13, 14, 15, 16]},
            "prefab": {"source": PREFAB, "source_host": 11, "instances": {"101": ["ui_shadow.offset"], "201": ["ui_outline.width"]}},
            "budget": {"target": [1280, 720], "image_hosts": 100, "text_hosts": 100, "visible_glyphs": 1000,
                "warmup_frames": 120, "measured_frames": 300, "samples_max": 4194304, "temporary_bytes_max": 16777216,
                "cpu_delta_p95_ms": 1.0, "gpu_delta_p95_ms": 2.0}}


def contents():
    files = {}

    def add(path, kind, value, extra=""):
        if value is not None:
            files[path] = value.encode("utf-8") if isinstance(value, str) else value
        files[path + ".meta"] = f"(\n    schema_version: 2,\n    guid: {guid(path)},\n    importer: {kind},\n{extra})\n".encode()

    def scene(name, fixture, version=30):
        add(f"scenes/{name}.mscene.ron", "Scene", fixture.serialize(name, version))

    for case in ("LayerOrder", "OutlineOff", "RectClipped", "LaterSibling", "OutsideSource", "FullyClipped"):
        scene(case, layers(case))
    scene("HalfAlpha", alpha_scene())
    scene("SoftCoverage", alpha_scene(True))
    scene("EmptyCoverage", empty_scene())
    scene("Coverage", coverage_scene())
    scene("MissingControl", coverage_scene(False))
    for name, show, effects in (("MaskShown", True, True), ("MaskHidden", False, True), ("MaskControl", False, False)):
        scene(name, mask_scene(show, effects))
    scene("Inspector", inspector())
    scene("HitEffects", input_scene(True))
    scene("HitControl", input_scene(False))
    for size, scale in ((320, 1), (1280, 4)):
        add(f"replays/Hit{size}.ron", "Raw", input_replay(scale))
    for label, mode, scale in (("OverlayHalf", "ScreenSpaceOverlay", 0.5), ("OverlayDouble", "ScreenSpaceOverlay", 2.0),
            ("CameraDouble", "ScreenSpaceCamera", 2.0), ("WorldRotated", "WorldSpace", 1.0)):
        scene(label, projections(mode, scale))
    source, instances = prefab_pair()
    add(PREFAB, "Prefab", source.serialize("EffectsUnit"))
    scene("DualInstances", instances)
    old, root = overlay()
    old.add("ReferenceGraphic", rect(40, 40, 40, 24), image(), parent=root, stable_id=10)
    scene("Legacy", old)
    add(LEGACY_BIN, "Scene", None)  # The pinned pre-effect Rust writer produces the binary.
    for case in ("Off", "Default", "Max", "Pressure", "PressureOff"):
        scene("Budget" + case, budget(case))

    slices = []
    for i, name in enumerate(("Opaque", "Half", "Hole", "SoftEdge", "NeighborMagenta", "Wide"), 1):
        border = ", border: Some((4.0, 4.0, 4.0, 4.0))" if i == 1 else ""
        slices.append(f'            (id: {i}, name: "{name}", rect_px: ({(i-1)*32}, 0, 32, {16 if i == 6 else 32}){border}),')
    add(SPRITE, "Sprite", texture_png(), "    sprite: (mode: Multiple, filter_mode: Nearest, pixels_per_unit: 1.0,\n"
        "        next_slice_id: 7, slices: [\n" + "\n".join(slices) + "\n        ]),\n")
    entries = "\n".join(f'        Sprite(guid: {guid(SPRITE)}, path: "{PACK}/{SPRITE}", slice_id: {i}),' for i in (1, 5, 3, 2, 4, 6))
    add("Coverage.spriteatlas.ron", "SpriteAtlas", "(\n    schema_version: 1,\n    max_page_size: 2048,\n    padding_px: 2,\n    entries: [\n" + entries + "\n    ],\n)\n")
    add("manifest.json", "Raw", json.dumps(manifest(), indent=2) + "\n")
    return files


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true", help="Regenerate authored assets. Preserve the pre-effect .bin")
    args = parser.parse_args()
    files = contents()
    if args.write:
        for name, value in files.items():
            path = PACK_PATH / name
            path.parent.mkdir(parents=True, exist_ok=True)
            previous = path.read_bytes() if path.is_file() else None
            if previous != value:
                path.write_bytes(value)
    else:
        mismatches = [name for name, value in files.items() if not (PACK_PATH / name).is_file() or (PACK_PATH / name).read_bytes() != value]
        if mismatches:
            parser.exit(1, f"Fixture differs from generator: {', '.join(mismatches)}\n")
    print(f"CGE fixture {'generated' if args.write else 'verified'} {len(files)} files")


if __name__ == "__main__":
    main()
