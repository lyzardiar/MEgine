"""Regenerate the text and source texture inputs for the Image gradient replay."""
import json
import struct
import uuid
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1] / "assets/canvas-image-gradient"
ASSET = "assets/"
SCENE = "assets/scenes/"
SAMPLES = ASSET + "Samples.png"
# Keep the published sprite identity when regenerating its sidecar and references.
SAMPLES_GUID = "((11,118,228,242,212,148,80,163,174,239,231,211,77,234,39,235))"
SIZE = [192, 96]
CAMERA_HALF_HEIGHT = 0.48
SCENE_PREVIEW = SCENE + "opaque-scene-preview.mscene.ron"
SCENE_PREVIEW_TOP_LEFT = [-1, 0.5]
WHITE = "1,1,1,1"
RED_BLUE = ("1,0,0,1", "0,0,1,1")
ALPHA = ("1,0,0,0", "0,0,1,1")
WHITE_ALPHA = ("1,1,1,0", WHITE)
ZERO = ("1,0,0,0", "0,0,1,0")
CUTOFF = 128 / 255
MASK = f"ui_mask:Some((alpha_cutoff:{CUTOFF},show_mask_graphic:"
SHADOW = "ui_shadow:Some((enabled:true,color:(1,0,0,1),offset:(4,0)))"
OUTLINE = "ui_outline:Some((enabled:true,color:(0,1,1,1),width:1))"
BUTTON = "ui_button:Some((normal_color:(1,1,1,1),hovered_color:(1,1,1,1),pressed_color:(1,1,1,1),focused_color:(1,1,1,1)))"


def guid(name):
    if name == SAMPLES:
        return SAMPLES_GUID
    return "((" + ",".join(map(str, uuid.uuid5(uuid.NAMESPACE_URL, "me/canvas-image-gradient/" + name).bytes)) + "))"


def write(name, source):
    path = ROOT / name
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(source.encode("utf-8") if isinstance(source, str) else source)


def meta(name, importer, extra=""):
    write(name + ".meta", f"(schema_version:2,guid:{guid(name)},importer:{importer}{extra})\n")


def rgba_png(name):
    def chunk(tag, payload):
        return struct.pack("!I", len(payload)) + tag + payload + struct.pack("!I", zlib.crc32(tag + payload))

    row = bytes((255, 255, 255, 255)) * 4 + bytes((255, 255, 128, 255)) * 4
    row += bytes(channel for alpha in (255, 0, 128, 255) for channel in (255, 255, 255, alpha))
    write(name, b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack("!IIBBBBB", 12, 4, 8, 6, 0, 0, 0))
          + chunk(b"IDAT", zlib.compress((b"\0" + row) * 4)) + chunk(b"IEND", b""))
    meta(name, "Sprite", ",sprite:(mode:Multiple,filter_mode:Nearest,srgb:true,pixels_per_unit:1,next_slice_id:4,slices:["
         '(id:1,name:"White",rect_px:(0,0,4,4),border:Some((1,1,1,1))),'
         '(id:2,name:"Multiply",rect_px:(4,0,4,4)),(id:3,name:"Alpha",rect_px:(8,0,4,4))])')


def gradient(colors=RED_BLUE, direction="Horizontal", reverse=False):
    return f"linear_gradient:Some((direction:{direction},reverse:{str(reverse).lower()},start_color:({colors[0]}),end_color:({colors[1]})))"


def image(grad=None, sprite=0, tint=WHITE, **fields):
    source = f'sprite_guid:Some({guid(SAMPLES)}),sprite_path:"{SAMPLES}",sprite_slice_id:{sprite},' if sprite else ""
    props = [f"color:({tint})"] + ([grad] if grad else []) + [f"{key}:{value}" for key, value in fields.items()]
    return "ui_image:Some((" + source + ",".join(props) + "))"


def rect(x, y, w, h, rotate=0):
    return (f"rect_transform:Some((anchor_min:(0,1),anchor_max:(0,1),pivot:(0,1),anchored_position:({x},{-y}),"
            f"size_delta:({w},{h}),rotation_degrees:{rotate}))")


def entity(i, name, parent=None, *parts, position="0,0,0", scale="1,1,1"):
    parent = "None" if parent is None else f"Some({parent})"
    return (f'(stable_id:{i},name:"{name}",tag:"",parent_id:{parent},sibling_index:{i},translation:({position}),'
            f'rotation:(0,0,0,1),scale:({scale})' + "".join("," + value for value in parts) + ")")


def camera(i=1, alpha=1, projection="Orthographic", position="0,0,10", color="0,0,0", extra=()):
    return entity(i, f"Camera{i}", None,
                  f"camera:Some((projection:{projection},orthographic_size:{CAMERA_HALF_HEIGHT},fov_y_degrees:60,near:0.01,far:100,"
                  f"clear_flags:SolidColor,clear_color:({color},{alpha}),active:true))",
                  *extra, position=position)


def canvas(i=2, mode="ScreenSpaceOverlay", factor=1, position="0,0,0", camera_id=1, perfect=True, ppu=100):
    return entity(i, f"Canvas{i}", None, rect(0, 0, *SIZE),
                  f"ui_canvas:Some((render_mode:{mode},scale_mode:ConstantPixelSize,scale_factor:{factor},pixel_perfect:{str(perfect).lower()},"
                  f"camera_binding:Entity({camera_id}),world_pixels_per_unit:{ppu}))", position=position)


def node(i, name, bounds, body, *extra, parent=2, rotate=0, scale="1,1,1"):
    return entity(i, name, parent, rect(*bounds, rotate), body, *extra, scale=scale)


def doc(name, entities, schema=66):
    return f'(schema_version:{schema},name:"{name}",entities:[\n    ' + ",\n    ".join(entities) + ",\n])\n"


def main():
    cases = {}

    def scene(group, label, rows, rois, *, roots=None, replay="idle", routes=None, clear=(0, 0, 0, 255)):
        name = label + ".mscene.ron"
        write(SCENE + name, doc(label, (roots or [camera(), canvas()]) + rows, 65 if label == "legacy-ron" else 66))
        meta(SCENE + name, "Scene")
        cases[label] = dict(id=group, scene=SCENE + name, size=SIZE, replay=f"replays/{replay}.ron",
                            frame=1, clear_rgba8=clear, rois=rois, **({"routes": routes} if routes else {}))

    rgba_png(SAMPLES)
    atlas = ASSET + "Samples.spriteatlas.ron"
    entries = ",".join(f'Sprite(guid:{guid(SAMPLES)},path:"{SAMPLES}",slice_id:{index})' for index in (1, 2, 3))
    write(atlas, f"(schema_version:1,max_page_size:2048,padding_px:2,entries:[{entries}])\n")
    meta(atlas, "SpriteAtlas")
    write("replays/idle.ron", "CameraStackProbe(frames:[()])\n")
    for alpha, label in ((False, "opaque"), (True, "alpha")):
        nodes, rois = [], {}
        for source, sprite in (("solid", 0), ("white", 1)):
            for axis in ("Horizontal", "Vertical"):
                for reverse in (False, True):
                    index = len(nodes)
                    key = f"{source}-{axis.lower()}-{'reverse' if reverse else 'forward'}"
                    bounds = [8 + index * 12, 8, 4, 4]
                    nodes.append(node(index + 3, key, bounds, image(gradient(ALPHA if alpha else RED_BLUE, axis, reverse), sprite)))
                    rois[key] = bounds
        scene("CIG-01", label, nodes, rois)
        if not alpha:
            # The Scene camera clamps its requested 0.48 half-height to 0.5.
            # At 96 px per world unit, the 192×96 target spans [-1,1] × [-0.5,0.5].
            x, y = SCENE_PREVIEW_TOP_LEFT
            preview_canvas = canvas(mode="WorldSpace", position=f"{x},{y},0", ppu=SIZE[1])
            write(SCENE_PREVIEW, doc("opaque-scene-preview", [camera(), preview_canvas, *nodes]))
            meta(SCENE_PREVIEW, "Scene")

    scene("CIG-01", "alpha-transparent", [node(3, "alpha", (8, 8, 4, 4), image(gradient(ALPHA)))], {"alpha": [8, 8, 4, 4]},
          roots=[camera(alpha=0), canvas()], clear=(0, 0, 0, 0))
    scene("CIG-01", "multiply", [
        node(3, "MultiplyGroup", (8, 8, 4, 4), "ui_canvas_group:Some((alpha:0.5))"),
        node(4, "Multiply", (0, 0, 4, 4), image(gradient(), 2, f"{CUTOFF},1,{CUTOFF},0.5"), parent=3),
        node(5, "WhiteGradient", (24, 8, 4, 4), image(gradient((WHITE, WHITE)), 1)),
        node(6, "WhiteDisabled", (36, 8, 4, 4), image(None, 1)),
    ], {"multiply": [8, 8, 4, 4], "white-gradient": [24, 8, 4, 4], "white-disabled": [36, 8, 4, 4]})

    coordinates = {
        "aspect": (8, 4, image(gradient(), 1, preserve_aspect="true")),
        "fill-half": (4, 4, image(gradient(), draw_mode="Filled", fill="(method:Horizontal,origin:0,amount:0.5)")),
        "fill-empty": (4, 4, image(gradient(), draw_mode="Filled", fill="(method:Horizontal,origin:0,amount:0)")),
        "sliced": (9, 7, image(gradient(), 1, draw_mode="Sliced")),
        "tiled": (9, 7, image(gradient(), 1, draw_mode="Tiled")),
        "broken": (9, 7, image(gradient(), sprite_path='"assets/Missing.png"')),
        "rounded": (8, 8, image(gradient(), corner_radius="3")),
    }
    for control in (False, True):
        bounds = {key: [8 + index * 22, 8, width, height] for index, (key, (width, height, _)) in enumerate(coordinates.items())}
        nodes = [node(index + 3, key, bounds[key], body.replace("," + gradient(), "") if control else body)
                 for index, (key, (_, _, body)) in enumerate(coordinates.items())]
        scene("CIG-02", "coordinates-control" if control else "coordinates", nodes, bounds)
    for label, mode, factor, perfect, rotation, scale, projection in (
        ("scaler-half", "ScreenSpaceOverlay", 0.5, True, 0, "1,1,1", "Orthographic"),
        ("scaler-double", "ScreenSpaceOverlay", 2, True, 0, "1,1,1", "Orthographic"),
        ("rotation-mirror", "ScreenSpaceOverlay", 1, False, 30, "-1,1,1", "Orthographic"),
        ("project-camera", "ScreenSpaceCamera", 1, True, 0, "1,1,1", "Orthographic"),
        ("project-world", "WorldSpace", 1, False, 0, "1,1,1", "Orthographic"),
        ("project-perspective", "WorldSpace", 1, False, 12, "1,1,1", "Perspective"),
    ):
        placement = "-0.96,0.48,0" if mode == "WorldSpace" else "0,0,0"
        bounds = [32, 24, 16, 12]
        scene("CIG-02", label, [node(3, "Projected", bounds, image(gradient()), rotate=rotation, scale=scale)],
              {"viewport": [0, 0, *SIZE]}, roots=[camera(projection=projection), canvas(mode=mode, factor=factor, position=placement, perfect=perfect)])

    texture = ASSET + "CameraSample.rendertexture.ron"
    write(texture, '(schema_version:1,name:"CameraSample",width:32,height:32,filter_mode:Nearest,has_depth:true)\n')
    meta(texture, "RenderTexture")
    texture_ref = f'target_guid:Some({guid(texture)}),target_path:"{texture}"'
    consumer = image(gradient(), render_texture_guid=f"Some({guid(texture)})", render_texture_path=f'"{texture}"')
    scene("CIG-02", "render-texture", [node(3, "Consumer", (8, 8, 4, 4), consumer)], {"consumer": [8, 8, 4, 4]},
          roots=[camera(), canvas(), camera(20, position="100,0,10", color="1,1,1", extra=(f"camera_target_texture:Some(({texture_ref}))",))])

    for label, softness in (("hard-clip", 0), ("soft-clip", 2), ("soft-coverage-alpha", 2), ("unmasked-control", None)):
        body = "ui_rect_mask_2d:Some((softness:(2,0)))" if softness else "ui_rect_mask_2d:Some(())" if softness == 0 else "ui_canvas_group:Some(())"
        clip_width = 2 if softness == 0 else 4
        grad = gradient() if softness == 0 else None if label == "soft-coverage-alpha" else gradient(WHITE_ALPHA)
        alpha = 0 if label == "soft-coverage-alpha" else 1
        scene("CIG-03", label, [node(3, "Clip", (8, 8, clip_width, 4), body),
                              node(4, "Target", (0, 0, 4, 4), image(grad), parent=3)], {"target": [8, 8, 4, 4]},
              roots=[camera(alpha=alpha), canvas()], clear=(0, 0, 0, alpha * 255))
    for label, grad, shown, valid in (
        ("mask-hidden", gradient(ZERO), False, True), ("mask-hidden-control", None, False, True),
        ("mask-shown", gradient(ZERO), True, True), ("mask-shown-control", None, True, True),
        ("mask-invalid", gradient(ZERO), False, False),
    ):
        body = image(grad, 3) if valid else image(grad, sprite_path='"assets/Missing.png"')
        scene("CIG-03", label, [
            node(3, "Mask", (8, 8, 4, 4), body, MASK + str(shown).lower() + "))"),
            node(4, "Masked", (0, 0, 4, 4), image(gradient()), parent=3),
        ], {"masked": [8, 8, 4, 4]})
    for label, effects, alpha, clipped in (
        ("shadow", (SHADOW,), 1, False), ("shadow-transparent", (SHADOW,), 0, False),
        ("outline", (OUTLINE,), 1, False), ("effects", (SHADOW, OUTLINE), 1, False),
        ("effects-clipped", (SHADOW, OUTLINE), 1, True),
    ):
        rows = [node(3, "Clip", (8, 8, 6, 4), "ui_rect_mask_2d:Some(())")] if clipped else []
        rows.append(node(4, "Effects", (0, 0, 4, 4) if clipped else (8, 8, 4, 4), image(gradient(WHITE_ALPHA)), *effects, parent=3 if clipped else 2))
        scene("CIG-03", label, rows, {"effects": [7, 7, 10, 6], "shadow": [12, 9, 4, 1], "outline": [12, 9, 1, 1]},
              roots=[camera(alpha=alpha), canvas()], clear=(0, 0, 0, 255 * alpha))

    points = [8.5, 9.5, 10.5, 11.5, 12.5]
    write("replays/pointer.ron", "CameraStackProbe(frames:[(input:\"[" +
          ",".join(f"Press({x},9.5),Release({x},9.5)" for x in points) + "]\")])\n")
    for label, grad, alpha_hit, tint, effects, clipping in (
        ("hit-disabled", None, True, WHITE, (), None),
        ("hit-zero", gradient(ZERO), True, WHITE, (), None),
        ("hit-reverse", gradient(ALPHA, reverse=True), True, WHITE, (), None),
        ("hit-tint-effects", gradient(ZERO), True, "0,1,0,0", (SHADOW, OUTLINE), None),
        ("hit-rectangle", gradient(ZERO), False, WHITE, (), None),
        ("hit-mask", gradient(ZERO), True, WHITE, (), "mask"),
        ("hit-clip", gradient(ZERO), True, WHITE, (), "clip"),
    ):
        rows = [node(3, "Under", (8, 8, 8, 4), image(), BUTTON)]
        if clipping == "mask":
            rows.append(node(4, "Ancestor", (8, 8, 4, 4), image(None, 3), MASK + "false))"))
        elif clipping == "clip":
            rows.append(node(4, "Ancestor", (8, 8, 2, 4), "ui_rect_mask_2d:Some(())"))
        mode = {"alpha_hit_threshold": f"Some({CUTOFF})"} if alpha_hit else {}
        rows.append(node(5, "Top", (0, 0, 4, 4) if clipping else (8, 8, 4, 4),
                         image(grad, 3, tint, **mode), BUTTON, *effects, parent=4 if clipping else 2))
        scene("CIG-04", label, rows, {"hit": [8, 8, 8, 4]}, replay="pointer")
        cases[label]["pointer_points"] = [[x, 9.5] for x in points]
        cases[label]["click_receivers"] = {
            "hit-rectangle": ["Top", "Top", "Top", "Top", "Under"],
            "hit-clip": ["Top", "Under", "Under", "Under", "Under"],
        }.get(label, ["Top", "Under", "Top", "Top", "Under"])

    write("replays/capture-edit.ron", 'CameraStackProbe(frames:[(input:"[Press(8.5,9.5)]"),'
          '(before:[ImageFrom("Top","AfterEdit")],input:"[Release(8.5,9.5)]")])\n')
    alpha_hit = {"alpha_hit_threshold": f"Some({CUTOFF})"}
    scene("CIG-04", "hit-capture-edit", [
        node(3, "Under", (8, 8, 8, 4), image(), BUTTON),
        node(4, "Top", (8, 8, 4, 4), image(gradient(), 3, **alpha_hit), BUTTON),
        node(5, "AfterEdit", (250, 8, 4, 4), image(gradient(ZERO, reverse=True), 3, **alpha_hit)),
    ], {"hit": [8, 8, 8, 4]}, replay="capture-edit")
    cases["hit-capture-edit"]["frame"] = 2
    cases["hit-capture-edit"]["pointer_points"] = [[8.5, 9.5]]
    cases["hit-capture-edit"]["click_receivers"] = ["Top"]

    prefab = ASSET + "Gradient.prefab.ron"
    variant = ASSET + "GradientVariant.prefab.ron"
    write(prefab, doc("GradientPrefab", [node(10, "Gradient Image", (8, 8, 24, 24), image(gradient()), parent=None)]))
    meta(prefab, "Prefab")
    variant_gradient = gradient(ALPHA, "Vertical").partition(":")[2]
    write(variant, f'(schema_version:66,name:"Gradient Variant",base:(guid:Some({guid(prefab)}),path:"{prefab}"),'
          'patches:[(source_entity_id:10,fields:[(key:"ui_image.color",op:Set((1,1,1,0.75))),'
          f'(key:"ui_image.linear_gradient",op:Set({variant_gradient}))])])\n')
    meta(variant, "Prefab")

    def link(i, overridden, source=prefab):
        fields = ",".join(json.dumps(field) for field in overridden)
        return (f'prefab_link:Some((source:(guid:Some({guid(source)}),path:"{source}"),instance_root_id:{i},'
                f'source_entity_id:10,overridden_fields:[{fields}]))')

    scene("CIG-05", "prefab", [
        node(3, "Covered", (8, 8, 24, 24), image(gradient(ALPHA, "Vertical", True), tint="0.5,1,1,1"),
             link(3, ["name", "ui_image.color", "ui_image.linear_gradient"])),
        node(4, "Inherited", (44, 8, 24, 24), image(gradient()), link(4, ["name", "rect_transform.anchored_position"])),
    ], {"covered": [8, 8, 24, 24], "inherited": [44, 8, 24, 24]})
    scene("CIG-05", "prefab-variant", [
        node(3, "Variant", (8, 8, 24, 24), image(gradient(ALPHA, "Vertical"), tint="1,1,1,0.75"), link(3, ["name"], variant)),
        node(4, "Missing Source", (44, 8, 24, 24), image(gradient(ALPHA, "Vertical", True)),
             link(4, ["name", "rect_transform.anchored_position", "ui_image.linear_gradient"], ASSET + "Removed.prefab.ron")),
    ], {"variant": [8, 8, 24, 24], "missing-source": [44, 8, 24, 24]})
    scene("CIG-05", "legacy-ron", [node(3, "LegacyImage", (8, 8, 4, 4), image())], {"legacy": [8, 8, 4, 4]})
    cases["legacy-bin"] = {**cases["legacy-ron"], "scene": ASSET + "Legacy65.mscene.bin", "archive_magic": "MSCENE65", "cook_scene": SCENE + "legacy-ron.mscene.bin"}
    meta(ASSET + "Legacy65.mscene.bin", "Scene")
    scenes = ",\n    ".join(f'(guid:{guid(case["scene"])},path:"{case["scene"]}",enabled:true)' for case in cases.values())
    write("meproject.ron", '(schema_version:1,name:"Canvas Image Gradient",engine_version:"2.0.0-alpha.0",'
          'startup_scene:"assets/scenes/opaque.mscene.ron",scenes:Some([\n    ' + scenes + "\n]))\n")
    write("manifest.json", json.dumps({
        "schema_version": 1, "coordinate_space": "target-pixels-top-left", "roi_encoding": "x,y,width,height",
        "render_routes": ["editor-game", "player-source", "player-cook"],
        "scene_route": {"case": "opaque", "scene": SCENE_PREVIEW, "frame": 0, "game_camera_half_height": CAMERA_HALF_HEIGHT,
                        "canvas_top_left_world": SCENE_PREVIEW_TOP_LEFT, "canvas_pixels_per_world_unit": SIZE[1]},
        "inspector": {"ids": ["CIG-UE-01", "CIG-UE-02"], "window": [880, 640], "widths": [320, 200], "case": "prefab"},
        "cases": cases,
    }, indent=2) + "\n")


if __name__ == "__main__":
    main()
