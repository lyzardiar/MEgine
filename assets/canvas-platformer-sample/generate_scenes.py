"""Generate the two Cavern Lantern scene assets. Run with --check to verify them."""
from __future__ import annotations

from collections import defaultdict
from dataclasses import dataclass, field
import argparse
import json
from pathlib import Path
import shutil
import uuid

SAMPLE = "assets/canvas-platformer-sample"
ROOT = Path(__file__).resolve().parent
SCENES = ROOT / "scenes"
PROPS = "Textures/PropsAndUi.png"
HERO = "Textures/HeroSheet.png"
TERRAIN = "Textures/CavernTiles.png"

NEUTRAL = "FFFFFFFF"
WHITE = "F0F6FCFF"
MUTED = "94A3B8FF"
CRYSTAL = "C084FCFF"
GOLD = "FBBF24FF"
BACKDROP = "090C14B8"

BUTTON_COLORS = (
    ("normal_color", (1.0, 1.0, 1.0, 1.0)),
    ("hovered_color", (0.92, 0.96, 1.0, 1.0)),
    ("focused_color", (0.82, 0.94, 1.0, 1.0)),
    ("pressed_color", (0.68, 0.78, 0.92, 1.0)),
    ("disabled_color", (0.50, 0.52, 0.58, 0.60)),
)

FULL = (0, 0, 1, 1)
TOP = (0, 1, 1, 1)
TOP_LEFT = (0, 1, 0, 1)
CENTER = (0.5, 0.5, 0.5, 0.5)
LAYERS = 'Layers(["Background", "Gameplay"])'
PLATFORMS = ((-9.0, -3.0, -2.0), (-1.0, 3.5, -0.5), (5.0, 9.0, 0.5))
CELL_SCALE = 0.5
CHUNK_SIZE = 16


def quote(value: str) -> str:
    return json.dumps(value, ensure_ascii=False)


def number(value: float) -> str:
    return str(float(value))


def vec(*values: float) -> str:
    return "(" + ", ".join(map(number, values)) + ")"


def rgba(hex_color: str) -> str:
    return "(" + ", ".join(f"{int(hex_color[i:i+2], 16) / 255:.9f}" for i in range(0, 8, 2)) + ")"


def fields(**values: str) -> str:
    return "(" + ", ".join(f"{key}: {value}" for key, value in values.items()) + ")"


def guid(path: str) -> str:
    asset = uuid.uuid5(uuid.NAMESPACE_URL, f"https://mengine.local/{SAMPLE}/{path}")
    return "((" + ", ".join(map(str, asset.bytes)) + "))"


def asset(path: str) -> str:
    return quote(f"{SAMPLE}/{path}")


def ref(stable_id: int) -> str:
    return f"Entity({stable_id})"


def rect(anchors=FULL, pivot=(0.5, 0.5), pos=(0, 0), size=(0, 0)) -> str:
    return fields(anchor_min=vec(*anchors[:2]), anchor_max=vec(*anchors[2:]), pivot=vec(*pivot), anchored_position=vec(*pos), size_delta=vec(*size))


def image(color=NEUTRAL, slice_id=0, raycast=True) -> str:
    values = {}
    if slice_id:
        values.update(sprite_guid=f"Some({guid(PROPS)})", sprite_path=asset(PROPS), sprite_slice_id=str(slice_id), draw_mode="Sliced" if slice_id in (6, 7) else "Simple")
    return fields(**values, color=rgba(color), raycast_target=str(raycast).lower())


def text(value, size, color=WHITE, align="Left", wrap=False) -> str:
    return fields(text=quote(value), font_size=number(size), color=rgba(color), h_align=align, v_align="Middle",
                  wrap=str(wrap).lower(), raycast_target="false")


def layout(axis, spacing=0, pad=(0, 0, 0, 0), align="UpperLeft", expand_cross=False) -> str:
    linear = {"spacing": number(spacing)}
    if expand_cross:
        linear["child_force_expand_width" if axis == "Vertical" else "child_force_expand_height"] = "true"
    return fields(kind=f"{axis}({fields(**linear)})", padding=fields(**dict(zip(("left", "right", "top", "bottom"), map(number, pad)))), child_alignment=align)


def size_element(**sizes) -> str:
    return fields(**{key: f"Some({number(value)})" for key, value in sizes.items()})


def nav(mode, wrap=False, **neighbors) -> str:
    return fields(mode=mode, wrap_around=str(wrap).lower(), **{f"select_on_{key}": ref(value) for key, value in neighbors.items()})


def script(name, **properties) -> str:
    path = f"Scripts/{name}.js"
    exported = ", ".join(fields(name=quote(key), value=value) for key, value in properties.items())
    return "[" + fields(slot_id="1", enabled="true", script_guid=f"Some({guid(path)})", script_path=asset(path), fields=f"[{exported}]") + "]"


def sprite(path, slice_id, order, color=WHITE, dimensions=None) -> str:
    draw = {"draw_mode": "Simple"} if dimensions is None else {"draw_mode": "Sliced", "size": f"Some({vec(*dimensions)})"}
    return fields(sprite_guid=f"Some({guid(path)})", sprite_path=asset(path), sprite_slice_id=str(slice_id),
                  **draw, color=rgba(color), sorting_layer=quote("Gameplay"), order_in_layer=str(order), light_mode="Lit")


def animator(driver, path, target) -> str:
    reference = fields(guid=guid(path), path=asset(path))
    return fields(driver=f"{driver}({reference})", enabled="true", play_on_awake="true", speed="1.0",
                  bindings=f"[(slot: 1, target: {ref(target)})]")


def light(kind, color, intensity, **values) -> str:
    return fields(enabled="true", kind=kind, color=vec(*color), intensity=number(intensity), target_sorting_layers=LAYERS, **values)


def point(color, intensity, inner, outer, shadows=False) -> str:
    return light("Point", color, intensity, inner_radius=number(inner), outer_radius=number(outer),
                 falloff_exponent="1.0", shadows_enabled=str(shadows).lower(), shadow_strength="1.0")


def tilemap(path, layer, cells, tint) -> str:
    chunks = defaultdict(list)
    for x, y in sorted(cells):
        cx, lx = divmod(x, CHUNK_SIZE)
        cy, ly = divmod(y, CHUNK_SIZE)
        chunks[cx, cy].append(lx + ly * CHUNK_SIZE)
    groups = []
    for (cx, cy), indices in sorted(chunks.items()):
        serialized = [f"(index: {index}, tile_index: 0)" for index in sorted(indices)]
        rows = [", ".join(serialized[i:i + 6]) for i in range(0, len(serialized), 6)]
        groups.append(f"(\n                coord: ({cx}, {cy}), cells: [\n                    " +
                      ",\n                    ".join(rows) + ",\n                ],\n            )")
    return (f'(enabled: true, sorting_layer: "{layer}", order_in_layer: 0, color: {rgba(tint)}, light_mode: Lit,\n'
            f"            tiles: [(tile_guid: {guid(path)}, tile_path: {asset(path)})],\n"
            f"            chunks: [\n            " + ",\n            ".join(groups) + ",\n            ],\n        )")


@dataclass
class Entity:
    stable_id: int
    name: str
    parent: int | None
    sibling: int
    position: tuple = (0, 0, 0)
    scale: tuple = (1, 1, 1)
    active: bool = True
    tag: str = ""
    layer: int = 0
    components: dict[str, str] = field(default_factory=dict)

    def ron(self) -> str:
        parent = "None" if self.parent is None else f"Some({self.parent})"
        overrides = ("" if self.active else ", active: false") + (f", layer: {self.layer}" if self.layer else "")
        rows = [
            f"stable_id: {self.stable_id}, name: {quote(self.name)}, tag: {quote(self.tag)}, parent_id: {parent}, sibling_index: {self.sibling}{overrides},",
            f"translation: {vec(*self.position)}, rotation: (0.0, 0.0, 0.0, 1.0), scale: {vec(*self.scale)},",
        ]
        for key, value in self.components.items():
            serialized = value if key == "scripts" else f"Some({value})"
            rows.append(f"{key}: {serialized},")
        return "        (\n            " + "\n            ".join(rows) + "\n        ),"


class Scene:
    def __init__(self):
        self.entities = []
        self.siblings = defaultdict(int)

    def add(self, stable_id, name, parent=None, *, position=(0, 0, 0), scale=(1, 1, 1), active=True, tag="", layer=0, **components):
        self.entities.append(Entity(stable_id, name, parent, self.siblings[parent], position, scale, active, tag, layer, components))
        self.siblings[parent] += 1

    def ui(self, stable_id, name, parent, transform, **components):
        self.add(stable_id, name, parent, rect_transform=transform, **components)

    def label(self, stable_id, name, parent, value, size, *, transform=None, color=WHITE, align="Left", wrap=False, **components):
        self.ui(stable_id, name, parent, transform or rect(), ui_text=text(value, size, color, align, wrap), **components)

    def icon(self, stable_id, name, parent, slice_id, transform):
        self.ui(stable_id, name, parent, transform, ui_image=image(slice_id=slice_id, raycast=False))

    def button(self, stable_id, name, parent, transform, callback, *, interactable=True, navigation=None, **components):
        colors = {key: vec(*value) for key, value in BUTTON_COLORS}
        button = fields(interactable=str(interactable).lower(), **colors, on_click=f"ScriptCallback(fn_name: {quote(callback)})")
        self.ui(stable_id, name, parent, transform, ui_image=image(slice_id=7), ui_button=button,
                ui_navigation=navigation or nav("Automatic"), **components)

    def ron(self) -> str:
        rows = "\n".join(entity.ron() for entity in self.entities)
        return ("// Generated by generate_scenes.py.\n(\n    schema_version: 17,\n    name: \"Cavern Lantern\",\n"
                "    physics_2d: (gravity: (0.0, -9.81)),\n    entities: [\n" + rows + "\n    ],\n)\n")


def build_world(scene, auto_replay):
    scene.add(1, "MainCamera2D", position=(0, 0, 10), tag="MainCamera", camera=fields(
        projection="Orthographic", orthographic_size="5.625", fov_y_degrees="60.0", near="0.1", far="100.0",
        clear_flags="SolidColor", clear_color=vec(0, 0, 0, 1), active="true",
        pixel_perfect_2d="Some((reference_resolution: (320, 180), assets_pixels_per_unit: 16))"))

    # A unit local grid at half scale preserves all three authored world-space edges.
    floor = -6
    grid = "(layout: Rectangular, cell_size: (1.0, 1.0))"
    scene.add(2, "Grid", position=(0, floor, 0), scale=(CELL_SCALE, CELL_SCALE, 1), grid_2d=grid)
    scene.add(5, "BackGrid", position=(0, floor, 0), grid_2d=grid)
    background = {(x, y) for x in range(-10, 10) for y in range(12)}
    ground = {(x, y) for left, right, top in PLATFORMS
              for x in range(round(left / CELL_SCALE), round(right / CELL_SCALE))
              for y in range(round((top - floor) / CELL_SCALE))}
    # Recesses below the playable surface exercise concave RuleTile variants.
    ground.difference_update({(-18, 4), (-18, 5), (6, 5), (6, 6), (10, 6), (10, 7)})
    scene.add(3, "BackWall", 5, tilemap=tilemap("Tiles/BackBrick.tile.ron", "Background", background, "FFFFFFFF"))
    scene.add(4, "SolidGround", 2, layer=1,
              tilemap=tilemap("Tiles/CavernStone.ruletile.ron", "Gameplay", ground, "FFFFFFFF"),
              rigid_body_2d="(kind: Fixed)",
              tilemap_collider_2d="(geometry_mode: OutlinePolylines, friction: 0.0, collision_mask: 1)",
              shadow_caster_2d=fields(enabled="true", shape="TilemapSolidCells", self_shadows="false", target_sorting_layers=LAYERS))

    scene.add(10, "Hero", position=(-7.5, -1.45, 0), sprite=sprite(HERO, 1, 4, "FFFFFFFF"),
              rigid_body_2d="(kind: Dynamic, gravity_scale: 2.0, lock_rotation: true, ccd_enabled: true, can_sleep: false)",
              collider_2d="(shape: CapsuleY(half_height: 0.33, radius: 0.22), friction: 0.0, restitution: 0.0, collision_mask: 6)",
              animation_player_2d=animator("Animator", "Animations/Hero.controller.ron", 10),
              scripts=script("PlayerController", auto_replay=f"Bool({str(auto_replay).lower()})"))
    scene.add(11, "Hero_Lantern", 10, position=(0.1875, 0.1875, 0), light_2d=point((1.0, 0.77, 0.36), 0.95, 0.5, 2.5))
    for stable_id, x, y in ((12, -4.5, -1.2), (13, 1.5, 0.2)):
        scene.add(stable_id, f"Crystal_{stable_id - 11}", position=(x, y, 0), layer=2,
                  sprite=sprite(PROPS, 1, 3, "FFFFFFFF"), rigid_body_2d="(kind: Fixed)",
                  collider_2d="(shape: Cuboid(half_extents: (0.30, 0.35)), is_sensor: true, collision_mask: 1)")
    scene.add(14, "Goal_Portal", position=(6.8, 1.2, 0), layer=2, active=False,
              sprite=sprite(PROPS, 4, 3, "FFFFFFFF"), rigid_body_2d="(kind: Fixed)",
              collider_2d="(shape: Cuboid(half_extents: (0.38, 0.55)), is_sensor: true, collision_mask: 1)",
              animation_player_2d=animator("Timeline", "Animations/Portal_Spin.anim2d.ron", 14))
    scene.add(15, "Portal_Light", 14, light_2d=point((0.19, 1.0, 0.74), 1.0, 0.7, 3.0))
    scene.add(16, "GlobalLight2D", light_2d=light("Global", (1.0, 1.0, 1.0), 0.12))
    scene.add(17, "Cave_Torch", position=(0.5, 1.2, 0), sprite=sprite(PROPS, 2, 1, "FFFFFFFF"),
              light_2d=point((1.0, 0.57, 0.24), 2.0, 1.65, 5.0, shadows=True))
    scene.add(18, "Shadow_Pillar", position=(2.0, 0.4, 0), sprite=sprite(TERRAIN, 4, 2, "B2BED1FF", (0.625, 1.8)),
              shadow_caster_2d=fields(enabled="true", shape="Rect(size: (0.625, 1.8), offset: (0.0, 0.0))",
                                     self_shadows="false", target_sorting_layers=LAYERS))
    scene.add(19, "StageManager", scripts=script("StageManager"))


def build_hud(scene):
    scene.ui(100, "HUD_Canvas", None, rect(), ui_canvas=fields(
        render_mode="ScreenSpaceOverlay", sorting_order="10", pixel_perfect="true", send_navigation_events="true",
        first_selected="Unassigned", scale_mode="ScaleWithScreenSize", reference_resolution=vec(1280, 720),
        match_width_or_height="0.5"), layout_group=layout("Vertical", pad=(16, 16, 0, 0), align="MiddleCenter"),
        scripts=script("UiPanels"))

    # Draw the full-screen blocker beneath header controls so a modal can be switched from the header.
    ignore_layout = fields(ignore_layout="true")
    scene.ui(101, "Modal_Backdrop", 100, rect(), active=False, ui_image=image(BACKDROP), layout_element=ignore_layout)
    # The companion slice bakes #161C2AE6 into the plate. Neutral tint preserves it.
    scene.ui(102, "TopBar_Root", 100, rect(TOP, (0.5, 1), size=(0, 56)),
             ui_image=image(slice_id=6), layout_group=layout("Horizontal", 12, (16, 16, 8, 8), "MiddleLeft"),
             layout_element=ignore_layout)
    scene.ui(103, "Status_Group", 102, rect(size=(298, 40)), layout_group=layout("Horizontal", 14, align="MiddleLeft"),
             layout_element=size_element(preferred_width=298, preferred_height=40))
    for chip, label, icon, name, value, slice_id, color, width in (
        (104, 106, 105, "Crystal", "Crystals: 0/2", 1, WHITE, 130),
        (107, 109, 108, "Lantern", "Lantern: Dim", 2, MUTED, 154),
    ):
        scene.ui(chip, f"{name}_Chip", 103, rect(size=(width, 36)), layout_group=layout("Horizontal", 6, align="MiddleLeft"),
                 layout_element=size_element(preferred_width=width, preferred_height=36))
        scene.icon(icon, f"{name}_Icon", chip, slice_id, rect(size=(20, 20)))
        scene.label(label, f"{name}_Text", chip, value, 16, transform=rect(size=(width - 26, 36)), color=color,
                    layout_element=size_element(preferred_width=width - 26, preferred_height=36))
    scene.ui(110, "Banner_Slot", 102, rect(size=(0, 40)), layout_element=size_element(preferred_height=40, flexible_width=1),
             ui_rect_mask_2d=fields(enabled="true"))
    scene.label(111, "Banner_Text", 110, "CAVERN LANTERN · COLLECT 2 LUMITE", 16, align="Center", wrap=True)
    scene.ui(112, "TopActions_Group", 102, rect(size=(286, 40)), layout_group=layout("Horizontal", 8, align="MiddleRight"),
             layout_element=size_element(min_width=208, preferred_width=286, preferred_height=40))
    for button, label, name, value, callback, width in (
        (113, 114, "Bag", "Bag [I]", "toggleInventory", 86),
        (116, 117, "Settings", "Settings", "openSettings", 96),
        (118, 119, "Pause", "Pause", "togglePause", 88),
    ):
        scene.button(button, f"{name}_Btn", 112, rect(size=(width, 36)), callback,
                     navigation=nav("Horizontal", wrap=True), layout_element=size_element(min_width=64, min_height=36, preferred_width=width))
        scene.label(label, f"{name}_Label", button, value, 16, align="Center")
    scene.ui(115, "Bag_ReadyDot", 113, rect((1, 1, 1, 1), (1, 1), (-5, -5), (8, 8)),
             active=False, ui_image=image(GOLD, raycast=False))


def build_inventory(scene):
    scene.ui(200, "Inventory_Panel", 100, rect(CENTER, size=(520, 360)), active=False, ui_image=image(slice_id=6),
             layout_group=layout("Vertical", 10, (20, 20, 16, 16), expand_cross=True),
             layout_element=size_element(min_width=0, preferred_width=520, preferred_height=360, flexible_width=0))
    scene.ui(201, "Inv_Header", 200, rect(size=(0, 42)), layout_group=layout("Horizontal", 10, align="MiddleLeft"),
             layout_element=size_element(preferred_height=42))
    scene.label(202, "Inv_Title", 201, "Miner Satchel", 24, transform=rect(size=(188, 40)),
                layout_element=size_element(min_width=92, preferred_width=188, flexible_width=1))
    scene.label(203, "Inv_CountText", 201, "0/2", 16, transform=rect(size=(46, 36)), color=CRYSTAL, align="Center")
    scene.button(204, "Inv_Close_Btn", 201, rect(size=(64, 36)), "closeInventory")
    scene.label(205, "Inv_Close_Label", 204, "Close", 15, align="Center")
    scene.ui(210, "Inv_Scroll", 200, rect(size=(0, 184)), layout_element=size_element(min_height=184),
             ui_scroll_rect=fields(enabled="true", viewport=ref(211), content=ref(212), horizontal="false", vertical="true",
                                   movement_type="Clamped", drag_threshold_px="6.0", normalized_position=vec(0, 1)))
    scene.ui(211, "Inv_Viewport", 210, rect(), ui_image=image("00000000"), ui_rect_mask_2d=fields(enabled="true", padding=vec(4, 4, 4, 4)))
    scene.ui(212, "Inv_GridContent", 211, rect(TOP, (0.5, 1), (0, -4), (-8, 0)),
             layout_group=fields(kind="Grid((cell_size: (104.0, 84.0), spacing: (10.0, 10.0), constraint: Flexible))",
                                 child_alignment="UpperCenter"),
             content_size_fitter=fields(vertical_fit="PreferredSize"))
    for index, title, slice_id, label, color, callback in (
        (0, "Lumite", 1, "Lumite x0", CRYSTAL, "selectLumite"),
        (1, "Lantern", 2, "Lantern R:2.5m", GOLD, "selectLantern"),
        (2, "Ore", 0, "Empty Slot", MUTED, "selectOre"),
        (3, "Rune", 0, "Empty Slot", MUTED, "selectRune"),
    ):
        slot = 220 + index * 4
        scene.button(slot, f"Inv_Slot_{index}", 212, rect(CENTER, size=(104, 84)), callback)
        if slice_id:
            scene.icon(slot + 1, f"Inv_Slot_{index}_Icon", slot, slice_id,
                       rect((0.5, 1, 0.5, 1), (0.5, 1), (0, -7), (26, 26)))
        else:
            scene.label(slot + 1, f"Inv_Slot_{index}_Type", slot, title, 17, color=MUTED, align="Center",
                        transform=rect((0.5, 1, 0.5, 1), (0.5, 1), (0, -7), (96, 30)))
        name = f"Inv_Slot_{index}_Count" if index == 0 else f"Inv_Slot_{index}_Label"
        scene.label(slot + 2, name, slot, label, 13, color=color, align="Center",
                    transform=rect((0, 0, 1, 0), (0.5, 0), (0, 7), (-8, 34)))
    scene.label(240, "Inv_DetailText", 200, "Need 2/2 Lumite to infuse.", 15,
                transform=rect(size=(0, 36)), color=MUTED, wrap=True, layout_element=size_element(preferred_height=36))
    scene.ui(241, "Inv_Footer", 200, rect(size=(0, 36)), layout_group=layout("Horizontal", 10, align="MiddleLeft"),
             layout_element=size_element(preferred_height=36))
    scene.button(242, "Infuse_Btn", 241, rect(size=(232, 36)), "infuseLantern", interactable=False,
                 layout_element=size_element(min_width=120, flexible_width=1))
    scene.label(243, "Infuse_Label", 242, "Infuse Lantern", 16, color=GOLD, align="Center")
    scene.button(244, "Inv_Done_Btn", 241, rect(size=(88, 36)), "closeInventory",
                 layout_element=size_element(min_width=64))
    scene.label(245, "Inv_Done_Label", 244, "Close", 16, align="Center")


def build_settings(scene):
    scene.ui(300, "Settings_Panel", 100, rect(CENTER, size=(440, 340)), active=False, ui_image=image(slice_id=6),
             layout_group=layout("Vertical", 12, (20, 20, 20, 20), expand_cross=True),
             layout_element=size_element(min_width=0, preferred_width=440, preferred_height=340, flexible_width=0))
    scene.ui(301, "Set_Header", 300, rect(size=(0, 42)), layout_group=layout("Horizontal", 10, align="MiddleLeft"),
             layout_element=size_element(preferred_height=42))
    scene.label(302, "Set_Title", 301, "Settings", 24, transform=rect(size=(180, 40)),
                layout_element=size_element(min_width=100, flexible_width=1))
    scene.button(303, "Set_Close_Btn", 301, rect(size=(64, 36)), "closeSettings", navigation=nav("Explicit", up=312, down=305))
    scene.label(304, "Set_Close_Label", 303, "Close", 15, align="Center")
    scene.button(305, "Toggle_CaveVis_Btn", 300, rect(size=(0, 44)), "toggleCaveVisibility",
                 navigation=nav("Explicit", up=303, down=307))
    scene.label(306, "Toggle_CaveVis_Label", 305, "High Cave Visibility: OFF (0.12)", 16, align="Center")
    scene.button(307, "Toggle_Shadows_Btn", 300, rect(size=(0, 44)), "toggleShadows",
                 navigation=nav("Explicit", up=305, down=312))
    scene.label(308, "Toggle_Shadows_Label", 307, "Torch Hard Shadows: ON", 16, align="Center")
    scene.ui(309, "Set_ControlsCard", 300, rect(size=(0, 80)), ui_image=image(slice_id=7, raycast=False))
    scene.label(310, "Set_ControlsText", 309, "Move: A / D, ← / →, D-pad or stick  ·  Jump: W / Space / South\n"
                "Bag: I / B / North  ·  Pause: P / Start  ·  Back: Esc / East\n"
                "Focus: Tab / D-pad  ·  Confirm: Enter / Space / South", 13,
                transform=rect(size=(-20, -12)), color=MUTED, wrap=True)
    scene.ui(311, "Set_Footer", 300, rect(size=(0, 42)), layout_group=layout("Horizontal", 10, align="MiddleLeft"),
             layout_element=size_element(preferred_height=42))
    footer_element = size_element(min_width=64, min_height=36, preferred_width=120, flexible_width=1)
    scene.button(312, "Resume_Btn", 311, rect(size=(0, 36)), "resume",
                 navigation=nav("Explicit", up=307, down=303, right=314), layout_element=footer_element)
    scene.label(313, "Resume_Label", 312, "Resume", 16, align="Center")
    scene.button(314, "Restart_Run_Btn", 311, rect(size=(0, 36)), "restartStage",
                 navigation=nav("Explicit", up=307, down=303, left=312), layout_element=footer_element)
    scene.label(315, "Restart_Label", 314, "Restart Stage", 16, align="Center")


def build_scene(auto_replay):
    scene = Scene()
    build_world(scene, auto_replay)
    build_hud(scene)
    build_inventory(scene)
    build_settings(scene)
    return scene


def outputs():
    for name, auto_replay in (("Main", False), ("BenchmarkRun", True)):
        file = f"{name}.mscene.ron"
        yield SCENES / file, build_scene(auto_replay).ron()
        yield SCENES / f"{file}.meta", f"(\n    schema_version: 2,\n    guid: {guid(f'scenes/{file}')},\n    importer: Scene,\n)\n"


def stage_project(destination: Path):
    """Copy the integrated sample into the native project asset mount."""
    source_dirs = ("Animations", "Atlases", "Scripts", "Textures", "Tiles", "scenes")
    missing = [name for name in source_dirs if not (ROOT / name).is_dir()]
    if missing:
        raise SystemExit("Merge the sample dependencies before staging: " + ", ".join(missing))
    destination.mkdir(parents=True, exist_ok=True)
    if any(destination.iterdir()):
        raise SystemExit(f"Staging requires an empty directory: {destination}")
    target = destination / SAMPLE
    for name in source_dirs:
        shutil.copytree(ROOT / name, target / name, ignore=shutil.ignore_patterns("*.py", "__pycache__"))
    shutil.copy2(ROOT / "meproject.ron", destination)
    print(f"Staged Cavern Lantern project at {destination}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    command = parser.add_mutually_exclusive_group()
    command.add_argument("--check", action="store_true")
    command.add_argument("--stage-project", type=Path, metavar="DIR")
    args = parser.parse_args()
    if args.stage_project is not None:
        stage_project(args.stage_project.resolve())
        return
    if args.check:
        drift = [file.name for file, expected in outputs() if not file.is_file() or file.read_text(encoding="utf-8") != expected]
        if drift:
            parser.exit(1, "Regenerate scene assets: " + ", ".join(drift) + "\n")
        print("2 scene assets and 2 deterministic Scene sidecars match")
        return
    SCENES.mkdir(exist_ok=True)
    for file, contents in outputs():
        file.write_text(contents, encoding="utf-8", newline="\n")


if __name__ == "__main__":
    main()
