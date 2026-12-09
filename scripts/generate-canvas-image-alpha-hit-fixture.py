"""Generate and check the shared Canvas Image Alpha acceptance project."""
import argparse
import hashlib
import json
from pathlib import Path
import struct
import subprocess
import zlib

ROOT = Path(__file__).resolve().parents[1]
PROJECT = ROOT / "assets/canvas-image-alpha-hit"
SIZE = (1024, 768)
ROW = (255, 0, 128, 255, 0)
FIVE = tuple((x, 25) for x in (5, 15, 25, 35, 45))
T = 128 / 255
T_HIGH = 129 / 255
ARCHIVE_COMMIT = "de8b4530cf4cec1f358026fee6923e2bf3e959f8"
ARCHIVE_ROOT = "crates/me-scene/src/format/fixtures"
ARCHIVE_HASHES = {
    "bin": "78a2819b360e7615af419744ab5d7c99ec389ddbee62f622701dda60fd8338fd",
    "ron": "89b481f76d75a08e2025b8913575ce46918b1baa78b9bb2106c06986d0bc875b",
}
ASSETS = {}
TEXTURES = ("PackedPoint", "PointNeighbor", "PackedBilinear", "BilinearNeighbor", "LoosePoint", "LooseBilinear")
IDS = {f"assets/textures/{name}.png": index for index, name in enumerate(TEXTURES, 1)}
BUTTON = "ui_button: Some((interactable: true))"


def json_file(data):
    return json.dumps(data, ensure_ascii=False, indent=2, allow_nan=False) + "\n"


def ron(values):
    return "(" + ", ".join(str(value) for value in values) + ")"


def guid(number):
    return "(" + ron((31, 65, 108, 112, 104, 97, 72, 105, 128, 116, 46, 155, 205, 186, 99, number)) + ")"


def asset(path, data, importer, settings="", number=None):
    if number is None:
        number = 16 + len(ASSETS) // 2
    ASSETS[path] = data if isinstance(data, bytes) else data.encode("utf-8")
    ASSETS[path + ".meta"] = f"(schema_version: 2, guid: {guid(number)}, importer: {importer}{settings})\n".encode()


def texture(name):
    return f"assets/textures/{name}.png"


def png(row, neighbor):
    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    rgb = (255, 32, 192) if neighbor else (255, 255, 255)
    line = b"\0" + b"".join(bytes((*rgb, alpha)) for alpha in row)
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", 5, 5, 8, 6, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(line * 5)) + chunk(b"IEND", b""))


def textures():
    for name in TEXTURES:
        path = texture(name)
        neighbor = name.endswith("Neighbor")
        mode = "Linear" if "Bilinear" in name else "Nearest"
        settings = (f", sprite: (filter_mode: {mode}, srgb: true, pixels_per_unit: 100.0, "
                    'mode: Multiple, next_slice_id: 3, slices: [(id: 1, name: "Probe", rect_px: (0,0,5,5), '
                    'border: Some((1.0,1.0,1.0,1.0))), (id: 2, name: "TransparentColumn", rect_px: (1,0,1,5))])')
        asset(path, png((255,) * 5 if neighbor else ROW, neighbor), "Sprite", settings, IDS[path])
    for suffix in ("Point", "Bilinear"):
        pair = [texture(f"Packed{suffix}"), texture(f"{suffix}Neighbor")]
        entries = ", ".join(f"Sprite(guid: {guid(IDS[path])}, path: \"{path}\", slice_id: 1)" for path in pair)
        asset(f"assets/atlases/{suffix}.spriteatlas.ron",
              f"(schema_version: 1, max_page_size: 2048, padding_px: 0, entries: [{entries}])\n", "SpriteAtlas")


def rect(box, root=None):
    x, y, width, height = box
    if root == "world":
        anchor_min = anchor_max = pivot = "(0.5,0.5)"
    else:
        anchor_min = "(0.0,0.0)" if root else "(0.0,1.0)"
        anchor_max = "(1.0,1.0)" if root else "(0.0,1.0)"
        pivot = "(0.0,1.0)"
    return (f"rect_transform: Some((anchor_min: {anchor_min}, anchor_max: {anchor_max}, pivot: {pivot}, "
            f"anchored_position: ({x},{-y}), size_delta: ({width},{height})))")


def image(source=None, threshold=T, *, mode="Simple", slice_id=1, raycast=True, aspect=False, tint=1):
    fields = [f"draw_mode: {mode}", f"raycast_target: {str(raycast).lower()}", f"preserve_aspect: {str(aspect).lower()}",
              f"color: (1.0,1.0,1.0,{tint})"]
    if threshold != "omitted":
        fields.append(f"alpha_hit_threshold: {'None' if threshold is None else f'Some({float(threshold)})'}")
    if mode == "Filled":
        fields.append("fill: (method: Horizontal, origin: 0, amount: 0.0, clockwise: true)")
    if source:
        path = texture(source)
        fields.extend((f"sprite_guid: Some({guid(IDS[path])})", f'sprite_path: "{path}"',
                       f"sprite_slice_id: {slice_id}"))
    return "ui_image: Some((" + ", ".join(fields) + "))"


class Scene:
    def __init__(self, name, mode="ScreenSpaceOverlay", *, mirror=False):
        self.name = name
        self.path = f"assets/scenes/{name}.mscene.ron"
        self.entities = []
        self.add("Camera", "camera: Some((projection: Orthographic, orthographic_size: 3.84, fov_y_degrees: 60.0, "
                 "near: 0.1, far: 100.0, clear_flags: SolidColor, clear_color: (0.04,0.05,0.08,1.0), active: true))", z=10)
        world = mode == "WorldSpace"
        self.canvas = self.add("Canvas", rect((0, 0, 100, 100), "world") if world else rect((0, 0, 0, 0), "screen"),
                               f"ui_canvas: Some((render_mode: {mode}, camera_binding: Entity(1), plane_distance: 1.0, "
                               "world_pixels_per_unit: 100.0, pixel_perfect: false, scale_mode: ScaleWithScreenSize, "
                               "reference_resolution: (1024,768)))",
                               rotation="(0.0,0.2588190451,0.0,0.9659258263)" if world and not mirror else "(0,0,0,1)",
                               scale="(-1,1,1)" if mirror else "(1,1,1)")

    def add(self, name, *components, parent=None, z=0, rotation="(0,0,0,1)", scale="(1,1,1)"):
        key = len(self.entities) + 1
        parent_id = "None" if parent is None else f"Some({parent})"
        self.entities.append(f'    (stable_id: {key}, name: "{name}", tag: "", parent_id: {parent_id}, sibling_index: {key}, '
                             f"translation: (0,0,{z}), rotation: {rotation}, scale: {scale},\n        " +
                             ",\n        ".join(components) + "),")
        return key

    def panel(self, name, box, top_image, extra=(), clip=None, button=True, independent=None, scroll=False):
        x, y, w, h = box
        ids = {"Under": self.add(f"Under_{name}", rect(box), image(threshold="omitted"), BUTTON, parent=self.canvas)}
        parent = self.canvas
        bx, by = x, y
        if scroll:
            next_id = len(self.entities) + 1
            ids["Scroll"] = self.add(f"Scroll_{name}", rect(box), f"ui_scroll_rect: Some((viewport: Entity({next_id+1}), "
                                     f"content: Entity({next_id+2}), horizontal: false, vertical: true, movement_type: Clamped, "
                                     "drag_threshold_px: 6.0, normalized_position: (0.0,1.0)))", parent=parent)
            viewport = self.add(f"Viewport_{name}", rect((0, 0, w, h)), "ui_rect_mask_2d: Some(())", parent=ids["Scroll"])
            parent = self.add(f"Content_{name}", rect((0, 0, w, h * 3)), parent=viewport)
            bx = by = 0
        if clip:
            clip_box, components = clip
            ids["Mask"] = self.add(f"Mask_{name}", rect((x + clip_box[0], y, clip_box[1], h)), *components, parent=parent)
            parent, bx, by = ids["Mask"], -clip_box[0], 0
        top_id = len(self.entities) + 1
        independent_fields = ()
        if independent == "input":
            independent_fields = (f"ui_input_field: Some((text: \"\", text_entity: Entity({top_id+1})))",)
        if independent == "link":
            independent_fields = ('ui_text: Some((text: "<link=alpha>MMMM</link>", font_size: 24.0, '
                                  'h_align: Left, v_align: Top, raycast_target: true, rich_text: true))',
                                  "ui_text_links: Some(())")
        ids["Top"] = self.add(f"Top_{name}", rect((bx, by, w, h)), top_image, *((BUTTON,) if button else ()), *extra,
                              *independent_fields, parent=parent)
        if independent == "input":
            self.add(f"Text_{name}", rect((0, 0, w, h)), 'ui_text: Some((text: "", raycast_target: false))', parent=top_id)
        if independent == "child":
            ids["Child"] = self.add(f"Child_{name}", rect((10, 10, 10, 30)), image(threshold="omitted"), BUTTON, parent=top_id)
        if independent == "mask-child":
            ids["Child"] = self.add(f"Child_{name}", rect((20, 10, 10, 30)), image(threshold="omitted"), BUTTON, parent=top_id)
        return ids

    def save(self):
        asset(self.path, f'(schema_version: 44, name: "{self.name}", entities: [\n' + "\n".join(self.entities) + "\n])\n", "Scene")


class Scenario:
    def __init__(self, case, name, scene, ids, box, *, size=SIZE, projection="overlay", setup=(), source_filter="Point"):
        self.case, self.name = case, name
        self.entry = dict(id=name, scene=scene.path, target_size=size, entities=ids, projection=projection,
                          box=box, setup=list(setup), source_filter=source_filter)
        self.events, self.steps = [], []
        self.clicks = {role: 0 for role in ids if role in ("Top", "Under", "Child")}
        self.cancel_count = 0

    def step(self, op, *, local=None, alpha=None, hit=None, capture=None, pressed=False, click=None,
             cancel=None, route=None, threshold=None, signals=(), **data):
        event = dict(step=len(self.events) + 1, op=op, **data)
        truth = dict(step=event["step"], hit=hit, capture=capture, pressed=pressed, alpha=alpha,
                     threshold=threshold, source_route=route)
        if route in ("atlas_page", "loose_source", "source_fallback"):
            truth["source_filter"] = self.entry["source_filter"]
            for operation in self.entry["setup"]:
                if operation["op"] == "set_atlas_draw_filter":
                    truth["atlas_draw_filter"] = operation["value"]
        if local is not None:
            x, y = local
            bx, by, _, _ = self.entry["box"]
            scale = self.entry["target_size"][0] / SIZE[0]
            if self.entry["projection"] == "world-yaw-30":
                xy = [SIZE[0] / 2 + (bx + x - 50) * (3 ** .5 / 2), SIZE[1] / 2 + by + y - 50]
            elif self.entry["projection"] == "world-mirror-x":
                xy = [SIZE[0] / 2 - (bx + x - 50), SIZE[1] / 2 + by + y - 50]
            else:
                xy = [(bx + x) * scale, (by + y) * scale]
            event["window_xy"] = truth["window_xy"] = xy
            truth["local_xy"] = list(local)
        expected_signals = list(signals)
        if cancel:
            self.cancel_count += 1
            expected_signals.append({"kind": "cancel", "receiver": "Top", "reason": cancel})
        if op in ("press", "release", "move"):
            receiver = capture if op != "release" else (self.steps[-1]["capture"] if self.steps else None)
            if receiver:
                expected_signals.append({"kind": op, "receiver": receiver})
        if click:
            self.clicks[click] += 1
            expected_signals.append({"kind": "click", "receiver": click})
        truth.update(signals=expected_signals, clicks=dict(self.clicks), cancels=self.cancel_count)
        self.events.append(event)
        self.steps.append(truth)
        return truth

    def click(self, local, alpha, hit, *, route=None, threshold=T):
        details = dict(local=local, alpha=alpha, hit=hit, route=route, threshold=threshold)
        self.step("press", capture=hit, pressed=hit == "Top", **details)
        button = hit if hit in self.clicks else None
        self.step("release", click=button, **details)

    def save_into(self, cases):
        cases.setdefault(self.case, []).append(self)


def plain(scenario, points=FIVE, values=ROW, *, route="loose_source", threshold=T, winners=None):
    for index, (point, raw) in enumerate(zip(points, values, strict=True)):
        alpha = raw / 255 if raw is not None else None
        hit = winners[index] if winners else ("Top" if alpha is not None and alpha > 0 and alpha >= threshold else "Under")
        scenario.click(point, alpha, hit, route=route, threshold=threshold)


def scene_box(index, width=50, height=50):
    return (28 + 120 * (index % 8), 32 + 105 * (index // 8), width, height)


def build_matrix(cases):
    scene = Scene("Overlay")
    index = 0

    def panel(case, name, source="LoosePoint", *, w=50, h=50, threshold=T, mode="Simple", aspect=False,
              raycast=True, slice_id=1, tint=1, size=SIZE, extra=(), clip=None, button=True, independent=None,
              setup=(), origin=None):
        nonlocal index
        box = (*origin, w, h) if origin else scene_box(index, w, h)
        index += 1
        ids = scene.panel(name, box, image(source, threshold, mode=mode, slice_id=slice_id, raycast=raycast, aspect=aspect,
                                          tint=tint), extra, clip, button, independent)
        source_filter = "Bilinear" if source and "Bilinear" in source else "Point"
        item = Scenario(case, name, scene, ids, box, size=size, setup=setup, source_filter=source_filter)
        item.save_into(cases)
        return item

    for name, threshold in (("Equal", T), ("Above", T_HIGH), ("Zero", 0), ("One", 1)):
        plain(panel("AH-01", name, threshold=threshold), threshold=threshold)
    for name, threshold, raycast in (("MissingFieldRon", "omitted", True), ("ExplicitNoneRon", None, True),
                                     ("DisabledRaycast", T, False)):
        plain(panel("AH-01", name, threshold=threshold, raycast=raycast, button=raycast),
              values=(None,) * 5, winners=("Top" if raycast else "Under",) * 5,
              route="rectangle" if raycast else "raycast_disabled", threshold=None if raycast else T)
    for extension in ARCHIVE_HASHES:
        setup = [dict(op="load_archive_image", witness=extension, stable_id=20,
                      bind=dict(source=texture("LoosePoint"), slice_id=1))]
        plain(panel("AH-01", f"FrozenV44_{extension}", threshold="omitted", setup=setup), values=(None,) * 5,
              winners=("Top",) * 5, route="rectangle", threshold=None)

    for name, source, route, setup in (
        ("LoosePointControl", "LoosePoint", "loose_source", []),
        ("CookedPoint", "PackedPoint", "atlas_page", []),
        ("MissingPointPage", "PackedPoint", "source_fallback", [dict(op="hide_atlas_page", atlas="Point")]),
        ("ReversePointDrawingFilter", "PackedPoint", "atlas_page", [dict(op="set_atlas_draw_filter", atlas="Point", value="Bilinear")]),
    ):
        item = panel("AH-02", name, source, setup=setup)
        for threshold in (T, T_HIGH, 0, 1, None):
            if threshold != T:
                item.step("set_threshold", entity="Top", value=threshold)
            if threshold is None:
                plain(item, values=(None,) * 5, winners=("Top",) * 5, route="rectangle", threshold=None)
            else:
                plain(item, route=route, threshold=threshold)
        item.step("set_raycast", entity="Top", value=False)
        plain(item, values=(None,) * 5, winners=("Under",) * 5, route="raycast_disabled", threshold=None)
    for name, source, route, setup in (
        ("LooseBilinear", "LooseBilinear", "loose_source", []),
        ("CookedBilinear", "PackedBilinear", "atlas_page", []),
        ("MissingBilinearPage", "PackedBilinear", "source_fallback", [dict(op="hide_atlas_page", atlas="Bilinear")]),
        ("ReverseBilinearDrawingFilter", "PackedBilinear", "atlas_page",
         [dict(op="set_atlas_draw_filter", atlas="Bilinear", value="Point")]),
    ):
        item = panel("AH-02", name, source, setup=setup)
        plain(item, ((20, 25), (30, 25), (49.75, 25)), (64, 191.5, 0), route=route)
    # Additional panels reuse the first rows of a separate scene to keep nonuniform rectangles disjoint.
    scene.save()
    scene = Scene("Geometry")
    index = 0
    for name, source, slice_id, setup, cause in (
        ("EmptyBinding", None, 1, [], "empty_binding"),
        ("BadSlice", "LoosePoint", 1, [dict(op="set_binding", entity="Top", source=texture("LoosePoint"), slice_id=999)], "invalid_slice"),
        ("NoPageOrSource", "PackedPoint", 1, [dict(op="hide_atlas_page", atlas="Point"),
                                             dict(op="hide_source", path=texture("PackedPoint"))], "source_unavailable"),
    ):
        item = panel("AH-02", name, source, slice_id=slice_id, setup=setup)
        for _ in range(2):
            item.click((25, 25), None, "Under", route=cause)
            item.steps[-1]["diagnostics_since_setup"] = {cause: 1}
        if name == "NoPageOrSource":
            item.step("restore_source", path=texture("PackedPoint"))
            item.click((25, 25), T, "Top", route="source_fallback")
        else:
            item.step("set_binding", entity="Top", source=texture("LoosePoint"), slice_id=1)
            item.click((25, 25), T, "Top", route="loose_source")
        item.steps[-1]["diagnostics_since_setup"] = {cause: 1}

    plain(panel("AH-03", "Aspect", h=70, aspect=True), ((25, 5), (25, 10), (25, 59.5), (25, 60)),
          (0, 128, 128, 0))
    plain(panel("AH-03", "Sliced", w=11, h=5, mode="Sliced"),
          tuple((x, 2.5) for x in (2.5, 5.5, 8.5, 10.5)), (0, 128, 255, 0))
    plain(panel("AH-03", "SlicedCollapsed", w=1.5, h=5, mode="Sliced"), ((.375, 2.5), (1.125, 2.5)), (255, 0))
    plain(panel("AH-04", "TiledPoint", w=9.5, h=5, mode="Tiled"),
          tuple((x, 2.5) for x in (1.5, 2.5, 3.5, 4, 5.5, 7.5, 8.25)), (0, 128, 255, 0, 128, 0, 128))
    plain(panel("AH-04", "TiledBilinear", "LooseBilinear", w=9.5, h=5, mode="Tiled"),
          ((3.875, 2.5), (8.375, 2.5)), (255, 112))
    tiled = panel("AH-04", "TiledOverflow", w=200, h=200, mode="Tiled", origin=(704, 504))
    plain(tiled, ((34, 100), (100, 100), (166, 100)), (0, 128, 255))
    tiled.entry["geometry"] = dict(requested_quads=4624, effective_draw_mode="Sliced")
    reference = panel("AH-05", "ReferenceOverlay")
    plain(reference)
    relative = Scenario("AH-05", "RelativeOverlay", scene, reference.entry["entities"], reference.entry["box"],
                        size=(768, 576))
    plain(relative)
    relative.save_into(cases)
    rect_clip = ((10, 40), ("ui_rect_mask_2d: Some(())",))
    template_mask = "ui_mask: Some((enabled: true, show_mask_graphic: false, alpha_cutoff: 0.5019608))"
    texture_clip = ((0, 50), (image("LoosePoint", "omitted", slice_id=2, raycast=False), template_mask))
    for name, clip, route in (("AncestorRect", rect_clip, "rect_clipped"), ("AncestorTemplate", texture_clip, "mask_clipped")):
        panel("AH-05", name, clip=clip).click((5, 25), None, "Under", route=route)
    panel("AH-05", "ChildContribution", independent="child").click((15, 25), 0, "Child", route="loose_source")
    for kind, role in (("input", "Input"), ("link", "Link")):
        item = panel("AH-05", f"SameEntity_{role}", button=False, independent=kind)
        item.entry["entities"][role] = item.entry["entities"]["Top"]
        point = (15, 12) if kind == "link" else (15, 25)
        item.click(point, 0, role, route="loose_source")
        item.steps[-1]["control_result"] = {"link_activated": "alpha"} if kind == "link" else {"focused": "Input"}
    own = panel("AH-05", "HostTemplate", threshold=T_HIGH, extra=(template_mask,), independent="mask-child")
    own.click((25, 25), T, "Child", route="loose_source", threshold=T_HIGH)
    own.step("move_entity_local", entity="Child", position=[0, 0])
    own.click((25, 25), T, "Under", route="loose_source", threshold=T_HIGH)
    panel("AH-05", "ZeroTint", tint=0).click((25, 25), T, "Top", route="loose_source")
    panel("AH-05", "BlockRaycastGroup", extra=("ui_canvas_group: Some((blocks_raycasts: false))",)).click(
        (25, 25), None, "Under", route="group_blocked")
    filled = panel("AH-05", "FilledRoundTrip", mode="Filled")
    filled.click((15, 25), None, "Top", route="filled_rectangle")
    filled.step("set_draw_mode", entity="Top", value="Simple")
    filled.click((15, 25), 0, "Under", route="loose_source")
    scene.save()

    for mode, projection, box in (
        ("ScreenSpaceCamera", "camera", (40, 40, 50, 50)),
        ("WorldSpace", "world-yaw-30", (25, 25, 50, 50)),
    ):
        space = Scene(mode, mode)
        ids = space.panel(projection, box, image("LoosePoint"))
        item = Scenario("AH-05", projection, space, ids, box, projection=projection)
        plain(item)
        item.save_into(cases)
        space.save()


def capture_cases(cases):
    scene = Scene("Capture")
    point = (25, 25)
    for index, (name, op, data, new, route, restore) in enumerate((
        ("ThresholdDuringPress", "set_threshold", dict(value=T_HIGH), T, "loose_source", False),
        ("TransparentDuringPress", "set_binding", dict(source=texture("LoosePoint"), slice_id=2), 0, "loose_source", False),
        ("InvalidDuringPress", "set_binding", dict(source=None, slice_id=0), None, "empty_binding", False),
        ("RestoreBeforeRelease", "set_threshold", dict(value=T_HIGH), T, "loose_source", True),
    )):
        box = scene_box(index)
        ids = scene.panel(name, box, image("LoosePoint"))
        item = Scenario("AH-06", name, scene, ids, box)
        item.step("press", local=point, hit="Top", capture="Top", pressed=True, alpha=T, threshold=T, route="loose_source")
        threshold = data.get("value", T)
        item.step(op, local=point, entity="Top", hit="Under", capture="Top", alpha=new, threshold=threshold, route=route, **data)
        if restore:
            item.step("set_threshold", local=point, entity="Top", value=T, hit="Top", capture="Top", pressed=True,
                      alpha=T, threshold=T, route="loose_source")
            item.step("release", local=point, hit="Top", click="Top", alpha=T, threshold=T, route="loose_source")
        else:
            item.step("release", local=point, hit="Under", alpha=new, threshold=threshold, route=route)
            item.click(point, new, "Under", route=route, threshold=threshold)
        item.save_into(cases)

    box = scene_box(4)
    ids = scene.panel("ScrollTakeover", box, image("LoosePoint"), scroll=True)
    scroll = Scenario("AH-06", "ScrollTakeover", scene, ids, box)
    scroll.step("press", local=(25, 35), hit="Top", capture="Top", pressed=True, alpha=T, threshold=T, route="loose_source")
    scroll.step("move", local=(15, 24), hit="Under", capture="Scroll", alpha=0, threshold=T, route="loose_source", cancel="ScrollCapture")
    scroll.step("set_threshold", local=(15, 24), entity="Top", value=T_HIGH, hit="Under", capture="Scroll", alpha=0,
                threshold=T_HIGH, route="loose_source")
    scroll.step("move", local=(15, 12), hit="Under", capture="Scroll", alpha=0, threshold=T_HIGH, route="loose_source")
    scroll.steps[-1]["scroll_result"] = {"content_moved_up": True}
    scroll.step("release", local=(15, 12), hit="Under", alpha=0, threshold=T_HIGH, route="loose_source")
    scroll.save_into(cases)

    box = scene_box(5)
    clip = ((0, 50), (image("LoosePoint", "omitted", raycast=False),
                      "ui_mask: Some((enabled: true, show_mask_graphic: false, alpha_cutoff: 0.5019608))"))
    ids = scene.panel("InvalidAncestor", box, image("LoosePoint"), clip=clip)
    item = Scenario("AH-06", "InvalidAncestor", scene, ids, box)
    item.step("press", local=point, hit="Top", capture="Top", pressed=True, alpha=T, threshold=T, route="loose_source")
    item.step("set_binding", local=point, entity="Mask", source=None, slice_id=0, hit="Under",
              cancel="ReceiverInvalid", route="mask_clipped", threshold=T)
    item.step("release", local=point, hit="Under", route="mask_clipped", threshold=T)
    item.save_into(cases)
    scene.save()


def authoring_cases(cases):
    scene = Scene("Authoring")
    box = (40, 40, 50, 50)
    ids = scene.panel("Authoring", box, image("LoosePoint", None))
    item = Scenario("AH-07", "InspectorAndArchives", scene, ids, box)
    item.entry["hosts"] = ["editor", "player"]
    item.entry["player_start_after"] = "cook_reopened_scene"
    item.entry["prefab"] = "assets/prefabs/AlphaBase.prefab.ron"

    def author(op, expected, **data):
        item.step(op, host="editor", entity="Top", **data)
        item.steps[-1]["authoring"] = expected

    author("set_inspector_width", {"width": 200, "threshold": None}, logical_px=200)
    author("keyboard_hit_shape", {"threshold": .05, "undo_delta": 1, "focus_visible": True}, value="Sprite Alpha")
    author("keyboard_commit_threshold", {"threshold": .05, "undo_delta": 0}, text="0.05")
    author("keyboard_escape_threshold", {"threshold": .05, "undo_delta": 0}, text="0.9")
    author("keyboard_commit_threshold", {"threshold": T, "undo_delta": 1}, text="0.5019608")
    author("undo", {"threshold": .05})
    author("redo", {"threshold": T})
    author("keyboard_commit_threshold", {"threshold": T, "undo_delta": 0, "validation_visible": True}, text="1.1")
    author("set_raycast", {"threshold": T, "locked": True, "lock_reason": "raycast_disabled"}, value=False)
    author("set_raycast", {"threshold": T, "locked": False}, value=True)
    author("set_draw_mode", {"threshold": T, "locked": True, "lock_reason": "filled"}, value="Filled")
    author("set_draw_mode", {"threshold": T, "locked": False}, value="Simple")
    author("hide_source", {"threshold": T, "missing_source_message": True}, path=texture("LoosePoint"))
    author("restore_source", {"threshold": T, "missing_source_message": False}, path=texture("LoosePoint"))
    author("prefab_apply_override", {"threshold": T, "override": True, "undo_delta": 1}, value=T)
    author("prefab_restore_override", {"threshold": None, "override": False, "undo_delta": 1})
    author("keyboard_commit_threshold", {"threshold": T, "override": True, "undo_delta": 1}, text="0.5019608")
    author("save_reopen_scene", {"threshold": T, "format": "ron"})
    author("cook_reopened_scene", {"threshold": T, "format": "MSCENE47"}, start_player=True)
    plain(item)
    item.save_into(cases)
    scene.save()
    # One-image prefab with the same dependency and no threshold override.
    member = ('(stable_id: 1, name: "AlphaBase", tag: "", parent_id: None, sibling_index: 0, translation: (0,0,0), rotation: (0,0,0,1), '
              'scale: (1,1,1), ' + rect((0, 0, 50, 50)) + ", " + image("LoosePoint", None) + ", " + BUTTON + ")")
    asset(item.entry["prefab"], f'(schema_version: 44, name: "AlphaBase", entities: [{member}])\n', "Prefab")


def compatibility_cases(cases):
    box = (25, 25, 50, 50)
    scene = Scene("WorldMirror", "WorldSpace", mirror=True)
    ids = scene.panel("Mirror", box, image("LoosePoint"))
    mirror = Scenario("AH-08", "WorldMirror", scene, ids, box, projection="world-mirror-x")
    plain(mirror, FIVE[::-1], ROW[::-1])
    mirror.save_into(cases)
    scene.save()

    scene = Scene("HitCompatibility")
    box = (40, 40, 50, 50)
    ids = scene.panel("SiblingOrder", box, image("LoosePoint"))
    order = Scenario("AH-09", "SiblingOrder", scene, ids, box)
    order.click((25, 25), T, "Top", route="loose_source")
    order.step("set_threshold", entity="Top", value=T_HIGH)
    order.click((25, 25), T, "Under", route="loose_source", threshold=T_HIGH)
    order.step("set_binding", entity="Top", source=None, slice_id=0)
    order.click((5, 25), None, "Under", route="empty_binding", threshold=T_HIGH)
    order.step("set_raycast", entity="Under", value=False)
    order.step("move", local=(5, 25), route="empty_binding", threshold=T_HIGH)
    order.step("set_binding", entity="Top", source=texture("LoosePoint"), slice_id=1)
    order.step("set_threshold", entity="Top", value=T)
    order.step("set_raycast", entity="Under", value=True)
    order.step("swap_siblings")
    order.click((5, 25), 1, "Under", route="loose_source")
    order.save_into(cases)

    box = (120, 40, 50, 50)
    ids = scene.panel("Filled", box, image("LoosePoint", mode="Filled"))
    filled = Scenario("AH-10", "FilledRectangle", scene, ids, box)
    for method in ("Horizontal", "Vertical", "Radial90", "Radial180", "Radial360"):
        filled.step("set_fill", entity="Top", value=dict(method=method, origin=0, amount=0))
        filled.click((15, 25), None, "Top", route="filled_rectangle")
    filled.step("set_fill", entity="Top", value=dict(method="Horizontal", origin=0, amount=0.25))
    filled.click((15, 25), None, "Top", route="filled_rectangle")
    filled.step("set_draw_mode", entity="Top", value="Simple")
    filled.click((15, 25), 0, "Under", route="loose_source")
    filled.save_into(cases)
    scene.save()


def step_file(key, scenarios):
    blocks = []
    for item in scenarios:
        rows = ",\n    ".join(json.dumps(row, ensure_ascii=False, allow_nan=False) for row in getattr(item, key))
        blocks.append(f"  {json.dumps(item.name)}: [\n    {rows}\n  ]")
    return "{\n" + ",\n".join(blocks) + "\n}\n"


def files():
    textures()
    cases = {}
    build_matrix(cases)
    capture_cases(cases)
    authoring_cases(cases)
    asset("meproject.ron", '(schema_version: 1, name: "Canvas Image Alpha Hit", engine_version: "2.0.0-alpha.0", '
          'startup_scene: "assets/scenes/Overlay.mscene.ron")\n', "Raw")
    manifest = dict(schema_version=1, project=".", alpha_tolerance=1e-6,
                    atlases={suffix: dict(path=f"assets/atlases/{suffix}.spriteatlas.ron",
                                          source=texture(f"Packed{suffix}"), neighbor=texture(f"{suffix}Neighbor"),
                                          slice_id=1, padding_px=0, neighbor_location="same_page_immediately_right")
                             for suffix in ("Point", "Bilinear")},
                    archive={extension: dict(path=f"{ARCHIVE_ROOT}/image_alpha_hit_v44.{extension}",
                                             commit=ARCHIVE_COMMIT, sha256=sha)
                             for extension, sha in ARCHIVE_HASHES.items()}, cases=[])
    def add_replays(group):
        for case, scenarios in group.items():
            event_path, truth_path = f"replays/{case}.events.json", f"replays/{case}.truth.json"
            asset(event_path, step_file("events", scenarios), "Raw")
            asset(truth_path, step_file("steps", scenarios), "Raw")
            manifest["cases"].append(dict(id=case, events=event_path, truth=truth_path, scenarios=[s.entry for s in scenarios]))

    add_replays(cases)
    # Allocate the existing manifest GUID before adding new fixture assets.
    asset("manifest.json", json_file(manifest), "Raw")
    added_cases = {}
    compatibility_cases(added_cases)
    add_replays(added_cases)
    ASSETS["manifest.json"] = json_file(manifest).encode("utf-8")
    return manifest


def check_archive(archive):
    for extension, reference in archive.items():
        path = ROOT / reference["path"]
        data = path.read_bytes() if path.is_file() else subprocess.check_output(
            ["git", "show", f"{reference['commit']}:{reference['path']}"], cwd=ROOT)
        if hashlib.sha256(data).hexdigest() != reference["sha256"]:
            raise ValueError(f"archive witness fingerprint changed: {extension}")
        if extension == "bin" and not data.startswith(b"MSCENE44"):
            raise ValueError("legacy binary must be native MSCENE44")


def check_links(manifest):
    guids = set()
    for name, data in ASSETS.items():
        if name.endswith(".meta"):
            key = data.split(b"guid: ", 1)[1].split(b", importer:", 1)[0]
            if key in guids or name[:-5] not in ASSETS:
                raise ValueError(f"duplicate GUID or orphan meta: {name}")
            guids.add(key)
        elif name + ".meta" not in ASSETS:
            raise ValueError(f"missing sidecar: {name}")
    layout = {}
    for case in manifest["cases"]:
        events = json.loads(ASSETS[case["events"]])
        truth = json.loads(ASSETS[case["truth"]])
        if list(events) != list(truth) or list(events) != [row["id"] for row in case["scenarios"]]:
            raise ValueError(f"{case['id']}: invalid scenario references")
        for row in case["scenarios"]:
            scene = ASSETS[row["scene"]].decode()
            panels = layout.setdefault(row["scene"], {})
            panels[row["entities"]["Top"]] = row["box"]
            for stable_id in row["entities"].values():
                if f"stable_id: {stable_id}," not in scene:
                    raise ValueError(f"{row['id']}: unknown stable ID {stable_id}")
            for event, step in zip(events[row["id"]], truth[row["id"]], strict=True):
                if event["step"] != step["step"] or event.get("window_xy") != step.get("window_xy"):
                    raise ValueError(f"{row['id']}: event/truth step mismatch")
                if event.get("source") and event["source"] not in ASSETS:
                    raise ValueError(f"{row['id']}: invalid binding asset")
                if "window_xy" in event and not all(0 <= v < bound for v, bound in zip(event["window_xy"], row["target_size"])):
                    raise ValueError(f"{row['id']}: event outside target")
                alpha = step["alpha"]
                if alpha is not None and not 0 <= alpha <= 1:
                    raise ValueError(f"{row['id']}: sample alpha outside [0,1]")
                roles = row["entities"]
                for role in (step["hit"], step["capture"], *(signal["receiver"] for signal in step["signals"])):
                    if role is not None and role not in roles:
                        raise ValueError(f"{row['id']}: unknown receiver role {role}")
    for scene, panels in layout.items():
        boxes = list(panels.values())
        for index, (x, y, w, h) in enumerate(boxes):
            if any(x < a + c and a < x + w and y < b + d and b < y + h for a, b, c, d in boxes[:index]):
                raise ValueError(f"{scene}: overlapping acceptance panels")
    check_archive(manifest["archive"])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    parser.add_argument("--stage-check", action="store_true")
    args = parser.parse_args()
    manifest = files()
    check_links(manifest)
    for name, data in ASSETS.items():
        dest = PROJECT / name
        if args.check or args.stage_check:
            observed = dest.read_bytes()
            if observed != data:
                raise SystemExit(f"fixture mismatch: {name}")
        else:
            dest.parent.mkdir(parents=True, exist_ok=True)
            dest.write_bytes(data)
    if args.stage_check:
        prefix = PROJECT.relative_to(ROOT).as_posix()
        index = subprocess.check_output(["git", "ls-files", "-z", "--", prefix], cwd=ROOT).decode().strip("\0")
        expected = {f"{prefix}/{name}" for name in ASSETS}
        observed = set(index.split("\0"))
        if observed != expected:
            raise SystemExit(f"fixture staging mismatch: missing {sorted(expected - observed)}, extra {sorted(observed - expected)}")
        for path in sorted(expected):
            staged = subprocess.check_output(["git", "show", f":{path}"], cwd=ROOT)
            if staged != ASSETS[path.removeprefix(prefix + "/")]:
                raise SystemExit(f"staged fixture mismatch: {path}")
    count = sum(len(case["scenarios"]) for case in manifest["cases"])
    steps = sum(len(rows) for case in manifest["cases"] for rows in json.loads(ASSETS[case["events"]]).values())
    print(f"Canvas Image Alpha: {len(manifest['cases'])} cases, {count} scenarios, {steps} steps, {len(ASSETS)//2} asset/sidecar pairs")


if __name__ == "__main__":
    main()
