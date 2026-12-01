"""Author and verify the ten fixed §4.1 assets using deterministic source texels."""
from pathlib import Path

from PIL import Image

PACK = Path("assets/sprite-normal-lighting-2d")
SCENES = ("FlipRotation", "MixedOrder", "ScaleAndShadow", "AtlasFallbackCompat")
GEM = "Textures/BevelGem.png"
NORMAL = "Textures/BevelGem_n.png"
BADGE = "Textures/FlatBadge.png"
SCATTER = "Textures_Scatter/ScatterGem.png"
SCATTER_NORMAL = "Textures_Scatter/ScatterGem_n.png"
ATLAS = "Atlases/NormalLighting.spriteatlas.ron"
IDS = {
    GEM: (242, 210, 95, 76, 216, 251, 94, 9, 175, 78, 142, 221, 21, 124, 38, 217),
    NORMAL: (80, 182, 185, 87, 75, 177, 94, 49, 152, 180, 122, 39, 23, 239, 44, 102),
    BADGE: (41, 8, 62, 211, 157, 59, 93, 71, 160, 96, 76, 52, 57, 76, 41, 206),
    SCATTER: (23, 84, 13, 222, 74, 86, 91, 17, 146, 72, 254, 248, 223, 253, 28, 103),
    SCATTER_NORMAL: (87, 134, 57, 113, 156, 62, 80, 28, 147, 19, 4, 106, 103, 78, 190, 200),
    ATLAS: (82, 62, 2, 129, 162, 238, 90, 225, 162, 207, 176, 141, 68, 212, 40, 186),
    "scenes/FlipRotation.mscene.ron": (135, 38, 13, 100, 67, 25, 92, 202, 167, 10, 88, 107, 195, 173, 197, 194),
    "scenes/MixedOrder.mscene.ron": (0, 235, 224, 218, 64, 168, 92, 132, 137, 201, 56, 199, 172, 216, 21, 30),
    "scenes/ScaleAndShadow.mscene.ron": (253, 64, 144, 251, 41, 127, 92, 159, 151, 248, 173, 117, 129, 135, 50, 215),
    "scenes/AtlasFallbackCompat.mscene.ron": (9, 31, 188, 59, 84, 224, 84, 107, 182, 205, 65, 80, 39, 76, 204, 141),
}
SIZE = (640, 360)


def scene_path(name):
    return PACK / "scenes" / f"{name}.mscene.ron"


def sidecar(path):
    return path.with_name(path.name + ".meta")


def require(ok, detail):
    if not ok:
        raise ValueError(detail)


def ron_guid(asset):
    return f"({IDS[asset]})"


def texel(path, x, y):
    if path == BADGE:
        return (255,) * 4
    edge = min(x, y, 63 - x, 63 - y) < 4
    if path in (GEM, SCATTER):
        return (0 if edge else 255,) * 4
    if edge or (24 <= x < 40 and 24 <= y < 40):
        return (128, 128, 255, 255)
    dx, dy = x - 31.5, 31.5 - y
    if abs(dx) >= abs(dy):
        return (218 if dx > 0 else 38, 128, 218, 255)
    return (128, 218 if dy > 0 else 38, 218, 255)


def image(path):
    size = 32 if path == BADGE else 64
    result = Image.new("RGBA", (size, size))
    result.putdata([texel(path, x, y) for y in range(size) for x in range(size)])
    return result


def meta(asset):
    kind = "Scene" if asset.startswith("scenes/") else "SpriteAtlas" if asset == ATLAS else "Sprite"
    result = f"(\n    schema_version: 2,\n    guid: {ron_guid(asset)},\n    importer: {kind},\n"
    if asset == BADGE:
        return result + """    texture: (
        srgb: true,
        normal_map: false,
        generate_mips: true,
        max_size: 4096,
    ),
    sprite: (
        pixels_per_unit: 32.0,
        pivot: (0.5, 0.5),
        border: (4.0, 4.0, 4.0, 4.0),
        filter_mode: Nearest,
        srgb: true,
        mode: Single,
        next_slice_id: 1,
        slices: [],
    ),
)"""
    if kind == "Sprite":
        normal = {GEM: NORMAL, SCATTER: SCATTER_NORMAL}.get(asset)
        srgb = "false" if asset in (NORMAL, SCATTER_NORMAL) else "true"
        result += f"    sprite: (pixels_per_unit: 32.0, filter_mode: Nearest, srgb: {srgb},"
        if normal:
            result += f'\n        normal_map_guid: Some({ron_guid(normal)}), normal_map_path: "{(PACK / normal).as_posix()}",'
        result += "\n    ),\n"
    return result + ")\n"


def entity(identifier, name, *components, pos=(0, 0), z=0, rotation=0, parent=None):
    qz, qw = (0.70710677, 0.70710677) if rotation else (0.0, 1.0)
    parent_id = "None" if parent is None else f"Some({parent})"
    return (
        f'        (\n            stable_id: {identifier}, name: "{name}", tag: "", parent_id: {parent_id}, sibling_index: {identifier}, active: true,\n'
        f"            translation: ({float(pos[0])}, {float(pos[1])}, {float(z)}), rotation: (0.0, 0.0, {qz}, {qw}), scale: (1.0, 1.0, 1.0),\n"
        + "".join(f"            {item},\n" for item in components) + "        ),\n"
    )


def sprite(asset=GEM, *, size=None, color=(1.0, 1.0, 1.0, 1.0), layer="Gameplay",
           order=0, light="Lit", flip_x=False, flip_y=False, normal_scale=None, sliced=False):
    fields = [
        f'sprite_guid: Some({ron_guid(asset)})', f'sprite_path: "{(PACK / asset).as_posix()}"', "sprite_slice_id: 0",
        f'draw_mode: {"Sliced" if sliced else "Simple"}', f'color: {color}', f'sorting_layer: "{layer}"',
        f'order_in_layer: {order}', f'light_mode: {light}',
    ]
    if size is not None:
        fields.append(f"size: Some({size})")
    if flip_x:
        fields.append("flip_x: true")
    if flip_y:
        fields.append("flip_y: true")
    if normal_scale is not None:
        fields.append(f"normal_scale: {normal_scale}")
    return "sprite: Some((" + ", ".join(fields) + "))"


def authored_scene(name):
    point, height, radius = {
        "FlipRotation": ((2, 0), 1.5, 3.5),
        "MixedOrder": ((2, 0), 1.5, 4.0),
        "ScaleAndShadow": ((2, 0), 1.5, 6.5),
        "AtlasFallbackCompat": ((0, 0), 0.5, 5.0),
    }[name]
    shadows = "true" if name == "ScaleAndShadow" else "false"
    result = f'(\n    schema_version: 19, name: "{name}", entities: [\n'
    result += entity(1, "MainCamera", "camera: Some((projection: Orthographic, orthographic_size: 5.625, fov_y_degrees: 60.0, "
                     "clear_flags: SolidColor, near: 0.1, far: 100.0, clear_color: (0.0, 0.0, 0.0, 1.0), active: true))", z=10)
    result += entity(2, "GlobalAmbient", 'light_2d: Some((enabled: true, kind: Global, color: (1.0, 1.0, 1.0), '
                     'intensity: 0.08, target_sorting_layers: Layers(["Gameplay"])))')
    result += entity(3, "PointLight", 'light_2d: Some((enabled: true, kind: Point, color: (1.0, 1.0, 1.0), intensity: 0.8, '
                     f'target_sorting_layers: Layers(["Gameplay"]), height: {height}, inner_radius: {radius}, outer_radius: {radius + 1.0}, '
                     f'falloff_exponent: 1.0, shadows_enabled: {shadows}, shadow_strength: 1.0))', pos=point)
    if name == "FlipRotation":
        result += entity(4, "GemWest_FlipX", sprite(flip_x=True))
        result += entity(5, "GemEast_Identity", sprite(), pos=(4, 0))
        result += entity(6, "GemNorth_FlipY", sprite(flip_y=True), pos=(2, 2))
        result += entity(7, "GemSouth_Rot90", sprite(), pos=(2, -2), rotation=90)
    elif name == "MixedOrder":
        result += entity(4, "BottomNormalGem", sprite())
        result += entity(5, "MidTranslucentFlat", sprite(BADGE, size=(2.25, 1.5), color=(0.0, 1.0, 0.0, 0.5), order=1, sliced=True), pos=(0.75, 0))
        result += entity(6, "TopNormalGem", sprite(color=(1.0, 0.0, 0.0, 1.0), order=2), pos=(1.5, -0.5))
        result += entity(7, "TopUnlitBadge", sprite(BADGE, size=(0.75, 0.75), color=(1.0, 0.0, 1.0, 1.0), layer="Foreground", light="Unlit", sliced=True), pos=(2, -0.5))
        result += entity(8, "HudCanvas", "rect_transform: Some((anchor_min: (0.0, 0.0), anchor_max: (1.0, 1.0), size_delta: (0.0, 0.0)))",
                         "ui_canvas: Some((render_mode: ScreenSpaceOverlay, scale_mode: ConstantPixelSize, scale_factor: 1.0))")
        result += entity(9, "HudTitleText", "rect_transform: Some((anchor_min: (0.0, 1.0), anchor_max: (0.0, 1.0), "
                         "pivot: (0.0, 1.0), anchored_position: (16.0, -16.0), size_delta: (200.0, 32.0)))",
                         'ui_text: Some((text: "NORMAL 2D", font_size: 24.0, color: (0.0, 1.0, 1.0, 1.0), h_align: Left, v_align: Middle, raycast_target: false))', parent=8)
    elif name == "ScaleAndShadow":
        result += entity(4, "GemScaleZero", sprite(normal_scale=0.0), pos=(2, 2.5))
        result += entity(5, "GemScaleHalf", sprite(normal_scale=0.5), pos=(4.5, 0))
        result += entity(6, "GemScaleDouble", sprite(normal_scale=2.0), pos=(2, -2.5))
        result += entity(7, "ShadowWall", sprite(BADGE, size=(1.0, 2.0), color=(0.0, 0.0, 1.0, 1.0), sliced=True),
                         'shadow_caster_2d: Some((enabled: true, shape: Rect(size: (1.0, 2.0), offset: (0.0, 0.0)), self_shadows: false, target_sorting_layers: Layers(["Gameplay"])))')
        result += entity(8, "ShadowedGem", sprite(), pos=(-3, 0))
    else:
        result += entity(4, "AtlasGem", sprite(), pos=(-2, 0))
        result += entity(5, "ScatterGem", sprite(SCATTER), pos=(2, 0))
        result += entity(6, "LegacyFlatFloor", sprite(BADGE), pos=(0, -2.5))
    return result + "    ],\n)\n"


def normal_atlas(padding=2):
    return f'(\n    schema_version: 1,\n    max_page_size: 2048,\n    padding_px: {padding},\n    entries: [Folder(path: "{PACK.as_posix()}/Textures")],\n)\n'


def validate(root, write=False):
    pack = root / PACK
    for asset in IDS:
        path = pack / asset
        if write:
            path.parent.mkdir(parents=True, exist_ok=True)
            sidecar(path).write_text(meta(asset), encoding="utf-8", newline="\n")
        require(sidecar(path).read_text(encoding="utf-8") == meta(asset), f"{asset}: fixed sidecar differs")
        if path.suffix == ".png":
            expected = image(asset)
            if write:
                expected.save(path)
            with Image.open(path) as actual:
                require(actual.mode == "RGBA" and actual.size == expected.size and actual.tobytes() == expected.tobytes(),
                        f"{asset}: a source texel differs")
        else:
            expected = normal_atlas() if asset == ATLAS else authored_scene(path.name.split(".", 1)[0])
            if write:
                path.write_text(expected, encoding="utf-8", newline="\n")
            require(path.read_text(encoding="utf-8") == expected, f"{asset}: authored RON differs")
    require({p.relative_to(pack).as_posix() for p in pack.rglob("*") if p.is_file()}
            == set(IDS) | {name + ".meta" for name in IDS}, "fixture must contain exactly ten asset/sidecar pairs")
