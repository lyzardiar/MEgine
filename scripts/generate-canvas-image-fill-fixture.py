"""Generate the original Canvas Image Fill acceptance fixture without external assets."""

from argparse import ArgumentParser
from pathlib import Path
from struct import pack
from zlib import compress, crc32

import canvas_image_fill_matrix as matrix


PACK = "assets/canvas-image-fill"
GAUGE = "textures/quad_gauge.png"
NEIGHBOR = "textures/neighbor_magenta.png"
ATLAS = "fill_test.spriteatlas.ron"
SCENE = "scenes/canvas_image_fill_matrix.mscene.ron"
REPLAY = "repros/fill_click_events.ron"
BACKGROUND = (17, 24, 39)
BUTTON_COLOR = (40, 55, 80)
QUADRANTS = ((239, 68, 68), (34, 197, 94), (234, 179, 8), (59, 130, 246))
MAGENTA = (255, 0, 255)
BUTTONS = (
    "Btn_ZeroFill_Cooldown", "Btn_Under_PassThrough", "Btn_Under_Blocked",
    "Btn_LegacySimple", "Btn_LegacySliced",
)


def tuple_ron(values):
    return "(" + ", ".join(map(str, values)) + ")"


def guid(number):
    return "(" + tuple_ron((16 * number, 65, 110, 118, 97, 115, 68, number, 128, 102, 105, 108, 108, 0, 0, number)) + ")"


def rgba(rgb):
    return tuple_ron((*[round(value / 255, 8) for value in rgb], 1.0))


def png(pixel):
    def chunk(kind, data):
        return pack(">I", len(data)) + kind + data + pack(">I", crc32(kind + data))

    rows = (b"\0" + b"".join(bytes((*pixel(x, y), 255)) for x in range(64)) for y in range(64))
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", pack(">IIBBBBB", 64, 64, 8, 6, 0, 0, 0))
            + chunk(b"IDAT", compress(b"".join(rows), 9)) + chunk(b"IEND", b""))


def sidecar(number, importer, settings=""):
    return f"(\n    schema_version: 2,\n    guid: {guid(number)},\n    importer: {importer},\n{settings})\n"


def sprite_settings(multiple):
    mode = "Multiple" if multiple else "Single"
    slices = """
            (id: 1, name: "Full", rect_px: (0, 0, 64, 64)),
            (id: 2, name: "Offset", rect_px: (8, 8, 32, 32), border: Some((20.0, 4.0, 4.0, 20.0))),
        """ if multiple else ""
    return (f"    sprite: (filter_mode: Linear, srgb: true, mode: {mode}, next_slice_id: {3 if multiple else 1},\n"
            f"        slices: [{slices}],\n"
            "    ),\n")


def atlas():
    entries = ((1, GAUGE, 1), (2, NEIGHBOR, 0), (1, GAUGE, 2))
    records = [f'        Sprite(guid: {guid(number)}, path: "{PACK}/{path}", slice_id: {slice_id}),' for number, path, slice_id in entries]
    return "\n".join((
        "(", "    schema_version: 1,", "    max_page_size: 2048,", "    padding_px: 2,",
        "    entries: [", *records, "    ],", ")", "",
    ))


def image(draw_mode="Simple", fill=None, *, slice_id=1, texture=GAUGE, tint=None, raycast=False, clip=False):
    fields = [f"draw_mode: {draw_mode}", f"raycast_target: {str(raycast).lower()}"]
    if texture is not None:
        fields.extend((f"sprite_guid: Some({guid(1 if texture == GAUGE else 2)})", f'sprite_path: "{PACK}/{texture}"', f"sprite_slice_id: {slice_id}"))
    if tint is not None:
        fields.append(f"color: {tint}")
    if clip:
        fields.append("clip_children: true")
    if fill is not None:
        method, origin, amount, clockwise = fill
        fields.append(f"fill: (method: {method}, origin: {origin}, amount: {amount}, clockwise: {str(clockwise).lower()})")
    return "ui_image: Some((" + ", ".join(fields) + "))"


def filled(method, origin, amount, clockwise=True, **options):
    return image("Filled", (method, origin, amount, clockwise), **options)


def rect(x, y, w, h):
    return ("rect_transform: Some((anchor_min: (0.0, 1.0), anchor_max: (0.0, 1.0), pivot: (0.0, 1.0), "
            f"anchored_position: ({x}, {-y}), size_delta: ({w}, {h})))")


def scene():
    entities = []

    def add(name, *parts, parent=None, z=0):
        stable_id = len(entities) + 1
        fields = [
            f'stable_id: {stable_id}, name: "{name}", tag: "", parent_id: {"None" if parent is None else f"Some({parent})"}, sibling_index: {stable_id}',
            f"translation: (0.0, 0.0, {z}), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0)",
            *parts,
        ]
        entities.append("        (\n" + "\n".join(f"            {field}," for field in fields) + "\n        ),")
        return stable_id

    add("Main Camera 2D", f"camera: Some((projection: Orthographic, orthographic_size: 5.0, fov_y_degrees: 60.0, near: 0.1, far: 100.0, "
        f"clear_flags: SolidColor, clear_color: {rgba(BACKGROUND)}, active: true))", z=10.0)
    canvas = add("Canvas", "rect_transform: Some((anchor_min: (0.0, 0.0), anchor_max: (1.0, 1.0), pivot: (0.0, 1.0), size_delta: (0.0, 0.0)))",
                 "ui_canvas: Some((render_mode: ScreenSpaceOverlay, pixel_perfect: true, scale_mode: ScaleWithScreenSize, reference_resolution: (1280.0, 720.0)))")

    panels = (
        ("P01_Rad360_000", (24, 24, 128, 128), filled("Radial360", 2, 0.0)),
        ("P02_Rad360_025_CW", (176, 24, 128, 128), filled("Radial360", 2, 0.25)),
        ("P03_Rad360_050_CW", (328, 24, 128, 128), filled("Radial360", 2, 0.5)),
        ("P04_Rad360_100_CW", (480, 24, 128, 128), filled("Radial360", 2, 1.0)),
        ("P05_Rad360_025_CCW", (632, 24, 128, 128), filled("Radial360", 2, 0.25, False)),
        ("P06_Horiz_Right_050", (784, 24, 128, 128), filled("Horizontal", 1, 0.5)),
        ("P07_Vert_Top_050", (936, 24, 128, 128), filled("Vertical", 1, 0.5)),
        ("P08_AtlasDiag_Bleed", (1088, 24, 128, 128), filled("Radial360", 2, 0.375)),
        ("P09_NonSq_Rad360_025", (24, 184, 240, 80), filled("Radial360", 2, 0.25)),
        ("P10_NonSq_Rad90_050", (288, 184, 240, 80), filled("Radial90", 1, 0.5)),
        ("P11_Horiz_Left_050", (552, 184, 128, 128), filled("Horizontal", 0, 0.5)),
        ("P12_Vert_Bottom_050", (704, 184, 128, 128), filled("Vertical", 0, 0.5)),
        ("P13_Rad180_Bottom_050", (856, 184, 128, 128), filled("Radial180", 0, 0.5)),
        ("P14_SliceBorder_Filled", (1008, 184, 128, 64), filled("Horizontal", 0, 0.9375, slice_id=2)),
        ("P15_NeighborMagenta_Ref", (1088, 344, 64, 64), image(texture=NEIGHBOR, slice_id=0)),
        ("P16_Horiz_Left_000", (176, 504, 128, 128), filled("Horizontal", 0, 0.0)),
        ("P17_Horiz_Left_025", (328, 504, 128, 128), filled("Horizontal", 0, 0.25)),
        ("P18_Vert_Bottom_100", (480, 504, 128, 128), filled("Vertical", 0, 1.0)),
    )
    for name, box, layer in panels:
        add(name, rect(*box), layer, parent=canvas)

    mask = add("M01_RectMask_TopHalf", rect(24, 344, 128, 64), "ui_rect_mask_2d: Some(())", parent=canvas)
    add("M01_Fill", rect(0, 0, 128, 128), filled("Radial360", 2, 0.75, False), parent=mask)
    clipped = add("M02_ClipChildren_LeftHalf", rect(176, 344, 64, 128), filled("Horizontal", 0, 0.0, texture=None, clip=True), parent=canvas)
    add("M02_Fill", rect(0, 0, 128, 128), filled("Radial360", 2, 0.75), parent=clipped)
    scroll_id = len(entities) + 1
    scroll = add("M03_ScrollRect_TopHalf", rect(24, 504, 128, 64),
                 f"ui_scroll_rect: Some((viewport: Entity({scroll_id + 1}), content: Entity({scroll_id + 2})))", parent=canvas)
    viewport = add("M03_Viewport", rect(0, 0, 128, 64), "ui_rect_mask_2d: Some(())", parent=scroll)
    add("M03_Fill", rect(0, 0, 128, 128), filled("Radial360", 2, 0.75, False), parent=viewport)
    outer = add("M04_NestedRectMask", rect(24, 646, 128, 48), "ui_rect_mask_2d: Some(())", parent=canvas)
    inner = add("M04_NestedClipChildren", rect(32, 0, 64, 64), filled("Horizontal", 0, 0.0, texture=None, clip=True), parent=outer)
    add("M04_Fill", rect(-32, 0, 128, 64), filled("Radial360", 2, 0.75), parent=inner)

    tint = "(1.0, 1.0, 1.0, 1.0)"
    button = ("ui_button: Some((" + ", ".join(f"{state}_color: {tint}" for state in ("normal", "hovered", "focused", "pressed")) + "))")
    for name, box, config in matrix.cases():
        add(name, rect(*box), filled(*config, raycast=True), button, parent=canvas)

    add(BUTTONS[0], rect(328, 344, 128, 128), filled("Radial360", 2, 0.0, raycast=True), button, parent=canvas)
    for index, overlay, x in ((1, "Overlay_Mask_NoRaycast", 480), (2, "Overlay_Mask_Blocker", 632)):
        add(BUTTONS[index], rect(x, 344, 128, 128), image(texture=None, tint=rgba(BUTTON_COLOR), raycast=True), button, parent=canvas)
        add(overlay, rect(x, 344, 128, 128), filled("Radial360", 2, 0.25, raycast=index == 2), parent=canvas)
    add(BUTTONS[3], rect(784, 344, 128, 128), image(raycast=True), button, parent=canvas)
    add(BUTTONS[4], rect(936, 344, 128, 128), image("Sliced", slice_id=2, raycast=True), button, parent=canvas)

    return "\n".join((
        "// RectTransform offsets are Y-up. Pixel probes and replay inputs are Y-down.",
        "(", "    schema_version: 22,", '    name: "Canvas Image Fill Matrix",', "    entities: [",
        *entities, "    ],", ")", "",
    ))


def replay():
    points = ((392, 408), (330, 346), (454, 346), (330, 470), (454, 470),
              (512, 376), (576, 376), (664, 376), (816, 376), (1024, 360))
    targets = (0, 0, 0, 0, 0, 1, 1, None, 3, 4)
    counts = [0] * len(BUTTONS)
    frames = []
    for step, ((x, y), target) in enumerate(zip(points, targets, strict=True), 1):
        if target is not None:
            counts[target] += 1
        checks = [f'id: "F{step}"', "clicks: [" + ", ".join(f'("{name}", {count})' for name, count in zip(BUTTONS, counts, strict=True)) + "]"]
        if step == 1:
            checks.append('rects: [("Btn_ZeroFill_Cooldown", (328, 344, 128, 128))]')
        frames.append(f'        (input: "[Press({x}, {y}), Release({x}, {y})]", checks: [({", ".join(checks)})]),')
    return "\n".join(("CanvasAcceptance(", "    frames: [", *frames, "    ],", ")", ""))


def files():
    return {
        GAUGE: png(lambda x, y: QUADRANTS[(y >= 32) * 2 + (x >= 32)]),
        GAUGE + ".meta": sidecar(1, "Sprite", sprite_settings(True)),
        NEIGHBOR: png(lambda _x, _y: MAGENTA),
        NEIGHBOR + ".meta": sidecar(2, "Sprite", sprite_settings(False)),
        ATLAS: atlas(), ATLAS + ".meta": sidecar(3, "SpriteAtlas"),
        SCENE: scene(), SCENE + ".meta": sidecar(4, "Scene"),
        REPLAY: replay(), REPLAY + ".meta": sidecar(5, "Raw"),
        matrix.MATRIX_REPLAY: matrix.replay(), matrix.MATRIX_REPLAY + ".meta": sidecar(6, "Raw"),
    }


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="compare generated data with the committed fixture")
    args = parser.parse_args()
    fixture = Path(__file__).resolve().parents[1] / PACK
    generated = files()
    for name, data in generated.items():
        destination = fixture / name
        expected = data.encode("utf-8") if isinstance(data, str) else data
        if args.check:
            actual = destination.read_text(encoding="utf-8").encode("utf-8") if isinstance(data, str) else destination.read_bytes()
            if actual != expected:
                parser.exit(1, f"Fixture differs: {name}\n")
        else:
            destination.parent.mkdir(parents=True, exist_ok=True)
            destination.write_bytes(expected)
    print(f"Canvas Image Fill fixture: {len(generated)} {'checked' if args.check else 'generated'} files")


if __name__ == "__main__":
    main()
