#!/usr/bin/env python3
"""Build the Sprite Mask §5 fixture and prepare isolated atlas mutations."""

import argparse
from hashlib import file_digest
import json
from pathlib import Path
import re
import shutil
from uuid import UUID, NAMESPACE_URL, uuid5

from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
FIXTURE = ROOT / "assets/sprite-mask-2d"
EVIDENCE = ROOT / "tmp/docs-artifacts/sprite-mask-2d"
SHEET = Path("assets/Textures/MaskSheet.png")
NORMAL = Path("assets/Textures/FlatNormal.png")
ATLAS = Path("assets/Atlases/World.spriteatlas.ron")
FILLER = Path("assets/Textures/RepackPage.png")
GUID = UUID("398417ba-5867-5304-9d7d-4254a7d51f6c")
MARKER = ".sprite-mask-fixture"
SLICES = ("M1", "M2", "LeftHalf", "Threshold", "TopHalf", "Receiver")
ATLAS_PAGES = Path("Library/Cache/sprite-atlas/generations")
COLORS = {"K": [0, 0, 0, 255], "G": [0, 255, 0, 255], "R": [255, 0, 0, 255]}


def need(condition, message):
    if not condition:
        raise ValueError(message)


def q(value):
    return json.dumps(value, ensure_ascii=False)


def tup(*values):
    return "(" + ", ".join(map(str, values)) + ")"


def key(path):
    return uuid5(NAMESPACE_URL, "https://mengine.test/sprite-mask-2d/" + str(path).replace("\\", "/"))


def guid_ron(guid):
    return f"({tup(*guid.bytes)})"


def meta(path, importer, settings="", guid=None):
    return f"(\n    schema_version: 2,\n    guid: {guid_ron(guid or key(path))},\n    importer: {importer},\n{settings})\n"


def sprite_meta(path, guid=None, srgb=True, slices=False):
    fields = "pixels_per_unit: 32.0, pivot: (0.5, 0.5), filter_mode: Nearest, srgb: " + str(srgb).lower()
    if slices:
        fields += f", mode: Multiple, next_slice_id: {len(SLICES) + 1},"
        fields += f"\n        normal_map_guid: Some({guid_ron(key(NORMAL))}), normal_map_path: {q(NORMAL.as_posix())},"
        entries = [f'            (id: {i + 1}, name: {q(name)}, rect_px: {tup(i * 32, 0, 32, 32)}'
                   + (", border: Some((4.0, 4.0, 4.0, 4.0))" if i == 5 else "") + "),\n"
                   for i, name in enumerate(SLICES)]
        fields += "\n        slices: [\n" + "".join(entries) + "        ],"
    return meta(path, "Sprite", f"    sprite: ({fields}),\n", guid)


def png(image):
    from io import BytesIO
    data = BytesIO()
    image.save(data, format="PNG")
    return data.getvalue()


def mask_sheet():
    image = Image.new("RGBA", (32 * len(SLICES), 32), (255, 255, 255, 255))
    image.paste((255, 255, 255, 0), (12, 12, 20, 20))
    image.paste((255, 255, 255, 0), (41, 12, 45, 20))
    image.paste((255, 255, 255, 0), (80, 0, 96, 32))
    for i, alpha in enumerate((0, 127, 128, 255)):
        image.paste((255, 255, 255, alpha), (96 + i * 8, 0, 104 + i * 8, 32))
    image.paste((255, 255, 255, 0), (128, 16, 160, 32))
    return image


def atlas_text(include_filler=False):
    entries = [(GUID, SHEET, slice_id) for slice_id in range(1, 7)]
    if include_filler:
        entries.append((key(FILLER), FILLER, 0))
    items = "".join(f"        Sprite(guid: {guid_ron(guid)}, path: {q(path.as_posix())}, slice_id: {slice_id}),\n"
                    for guid, path, slice_id in entries)
    return f"(\n    schema_version: 1,\n    max_page_size: 2048,\n    padding_px: 0,\n    entries: [\n{items}    ],\n)\n"


def entity(eid, name, components=(), xy=(160, 90), *, parent=None, active=True, z=0.0, scale=(1.0, 1.0, 1.0)):
    x, y = xy
    return (
        f"        (\n            stable_id: {eid}, name: {q(name)}, tag: \"\", "
        f"parent_id: {'None' if parent is None else f'Some({parent})'}, sibling_index: {eid}, active: {str(active).lower()},\n"
        f"            translation: {tup((x - 160) / 32, (90 - y) / 32, z)}, rotation: (0.0, 0.0, 0.0, 1.0), scale: {tup(*scale)},\n"
        + "".join(f"            {component},\n" for component in components) + "        ),\n"
    )


def source(slice_id):
    return f"sprite_guid: Some({guid_ron(GUID)}), sprite_path: {q(SHEET.as_posix())}, sprite_slice_id: {slice_id}"


def mask(eid, name, x, slice_id, low=-2, high=2, y=48):
    # The candidate's scene schema and serialized names must be checked at integration.
    fields = f"{source(slice_id)}, range_enabled: true, lower_layer: \"Default\", lower_order: {low}, upper_layer: \"Default\", upper_order: {high}"
    return entity(eid, name, [f"sprite_mask_2d: Some(({fields}))"], (x, y))


def receiver(eid, name, *, tint="G", mode="VisibleInside", lit=False, xy=(56, 48), width=64, height=40, draw="Simple", active=True):
    rgba = tup(*(part / 255 for part in COLORS[tint]))
    interaction = f", mask_interaction: {mode}" if mode else ""
    size = f", size: Some({tup(width / 32, height / 32)})" if draw != "Simple" else ""
    scale = (width / 32, height / 32, 1.0) if draw == "Simple" else (1.0, 1.0, 1.0)
    fields = (f"{source(6)}, draw_mode: {draw}{size}, color: {rgba}, "
              f'light_mode: {"Lit" if lit else "Unlit"}, sorting_layer: "Default", order_in_layer: 0{interaction}')
    return entity(eid, name, [f"sprite: Some(({fields}))"], xy, active=active, scale=scale)


def rect(x, y, w, h):
    return ("rect_transform: Some((anchor_min: (0.0, 1.0), anchor_max: (0.0, 1.0), pivot: (0.0, 1.0), "
            f"anchored_position: {tup(float(x), -float(y))}, size_delta: {tup(float(w), float(h))}))")


def mixed():
    tile_path = Path("assets/Tiles/Replay.tile.ron")
    light = entity(41, "LitFill", ['light_2d: Some((enabled: true, kind: Global, intensity: 0.55, color: (1.0, 1.0, 1.0), target_sorting_layers: Layers(["Default"])))'])
    shadow_light = entity(42, "ShadowLight", ['light_2d: Some((kind: Point, intensity: 0.5, inner_radius: 1.0, outer_radius: 2.0, shadows_enabled: true, target_sorting_layers: Layers(["Default"])))'], (128, 80))
    caster = entity(43, "IndependentCaster", ['shadow_caster_2d: Some((enabled: true, target_sorting_layers: Layers(["Default"]), shape: Rect(size: (0.18, 0.25), offset: (0.0, 0.0))))'], (144, 80))
    grid = entity(51, "ReplayGrid", ["grid_2d: Some((layout: Rectangular, cell_size: (1.0, 1.0)))"], (112, 120))
    tiles = (f'tilemap: Some((sorting_layer: "Default", order_in_layer: -1, color: (1.0, 1.0, 1.0, 1.0), '
             f'tiles: [(tile_guid: {guid_ron(key(tile_path))}, tile_path: {q(tile_path.as_posix())})], '
             "chunks: [(coord: (0, 0), cells: [(index: 0, tile_index: 0)])]))")
    particle = ('particle_system_2d: Some((looping: false, rate_per_second: 0.0, bursts: [(time_seconds: 0.0, count: 1)], '
                'shape: Point, start_speed: (0.0, 0.0), start_size: (0.20, 0.20), lifetime: (5.0, 5.0), '
                'sorting_layer: "Default", order_in_layer: 1, seed: Fixed(7)))')
    canvas = entity(61, "ReplayCanvas", ["rect_transform: Some((anchor_min: (0.0, 0.0), anchor_max: (1.0, 1.0)))",
        "ui_canvas: Some((render_mode: ScreenSpaceOverlay, scale_mode: ScaleWithScreenSize, reference_resolution: (320.0, 180.0)))"])
    outer = entity(62, "CanvasMaskOuter", [rect(224, 32, 40, 40), f"ui_image: Some(({source(1)}))",
        "ui_mask: Some((enabled: true, show_mask_graphic: false, alpha_cutoff: 0.05))"], parent=61)
    inner = entity(63, "CanvasMaskInner", [rect(8, 0, 40, 40), f"ui_image: Some(({source(2)}))",
        "ui_mask: Some((enabled: true, show_mask_graphic: false, alpha_cutoff: 0.05))"], parent=62)
    child = entity(64, "CanvasMaskEffects", [rect(0, 0, 40, 40), "ui_image: Some((color: (0.0, 1.0, 1.0, 1.0)))",
        "ui_shadow: Some((enabled: true, color: (1.0, 0.0, 0.0, 1.0), offset: (2.0, 2.0)))",
        "ui_outline: Some((enabled: true, color: (1.0, 1.0, 0.0, 1.0), width: 1.0))"], parent=63)
    return [mask(11, "M1", 48, 1), mask(12, "M1Unlit", 48, 1, y=108),
            receiver(21, "Lit", lit=True), receiver(22, "LitControl", lit=True, mode=None, active=False),
            receiver(23, "Unlit", xy=(56, 108)), light, shadow_light, caster, grid,
            entity(52, "ReplayTiles", [tiles], parent=51), entity(53, "ReplayParticles", [particle], (162, 104)),
            canvas, outer, inner, child]


def scenes():
    camera = entity(1, "Camera", [
        "camera: Some((projection: Orthographic, orthographic_size: 2.8125, fov_y_degrees: 60.0, clear_flags: SolidColor, clear_color: (0.0, 0.0, 0.0, 1.0), near: 0.1, far: 100.0, active: true))"
    ], z=10.0)
    return {
        name: f'(\n    schema_version: 33, name: {q(name)}, entities: [\n{camera}{"".join(entities)}    ],\n)\n'
        for name, entities in {
            "Range": [mask(11, "M1", 48, 1), receiver(21, "Green")],
            "Ties": [mask(11, "M1", 48, 1), mask(12, "M2", 64, 2), receiver(21, "Green"), receiver(22, "Red", tint="R")],
            "Overlap": [mask(11, "M1", 48, 1), mask(12, "M2", 64, 2), receiver(21, "Green")],
            "Mirror": [mask(11, "Mirror", 48, 3), receiver(21, "Green"), receiver(22, "Sliced", draw="Sliced", active=False),
                       receiver(23, "Tiled", draw="Tiled", active=False)],
            "Threshold": [mask(11, "Threshold", 48, 4), receiver(21, "Green")],
            "Mixed": mixed(),
            "Legacy": [receiver(21, "LegacyGreen", mode=None)],
        }.items()
    }


def step(name, actions=(), *, points=(), colors="", **checks):
    need(len(points) == len(colors), f"invalid pixel vector: {name}")
    return {"checkpoint": name, "actions": actions,
            "pixels": [{"xy": xy, "rgba": COLORS[color]} for xy, color in zip(points, colors)], **checks}


def truth():
    spot = ((40, 40),)
    overlap = ((46, 48), (50, 48), (58, 48), (70, 48), (82, 48))
    across = ((40, 40), (56, 40))
    down = ((40, 40), (40, 56))
    cases = {}
    range_steps = []
    for mode, vector in (("VisibleInside", "KGGGK"), ("VisibleOutside", "GKKKG"), ("None", "GGGGG")):
        for order, color in zip((-3, -2, 0, 2, 3), vector):
            range_steps.append(step(f"{mode}-{order:+}", [("mode", 21, mode), ("order", 21, "Default", order)], points=spot, colors=color))
    for layer, order, color in (("Background", 1, "K"), ("Background", 2, "G"), ("Default", 3, "G"), ("Gameplay", -2, "G"), ("Gameplay", -1, "K")):
        range_steps.append(step(f"cross-{layer}-{order:+}", [("range", 11, ("Background", 2), ("Gameplay", -2)),
            ("mode", 21, "VisibleInside"), ("order", 21, layer, order)], points=spot, colors=color))
    cases["SM-01"] = {"scene": "Range", "steps": range_steps}
    cases["SM-02"] = {"scene": "Ties", "steps": [
        step("red-later", points=((40, 40), (46, 48), (54, 48)), colors="RKR", winner={"xy": [54, 48], "entity": 12}),
        step("green-later", [("siblings", 22, 21)], points=((40, 40), (46, 48), (54, 48)), colors="GKG"),
        step("m1-later", [("siblings", 12, 11)], points=((40, 40), (46, 48), (54, 48)), colors="GKG",
             winner={"xy": [54, 48], "entity": 11}, same_full_frame_as="green-later"),
    ]}
    cases["SM-03"] = {"scene": "Overlap", "steps": [
        step("inside", points=overlap, colors="KGGGK"),
        step("outside", [("mode", 21, "VisibleOutside")], points=overlap, colors="GKKKG"),
        step("disable-m2", [("mode", 21, "VisibleInside"), ("enabled", 12, False)], points=overlap, colors="KKGKK"),
        step("cutoff-zero", [("cutoff", 11, 0.0)], points=((46, 48),), colors="K"),
        step("cutoff-128", [("open", "Threshold"), ("cutoff", 11, 128 / 255)],
             points=((36, 40), (44, 40), (52, 40), (60, 40)), colors="KKGG"),
    ]}
    cases["SM-04"] = {"scene": "Mirror", "steps": [
        step("left", points=across, colors="GK"),
        step("flip-x", [("flip", 11, True, False)], points=across, colors="KG"),
        step("double-x", [("scale", 11, (-1.0, 1.0, 1.0))], points=across, colors="GK"),
        step("top", [("open", "Mirror"), ("slice", 11, 5)], points=down, colors="GK"),
        step("flip-y", [("flip", 11, False, True)], points=down, colors="KG"),
        step("rotate-ccw", [("open", "Mirror"), ("rotation_z", 11, 90.0)], points=down, colors="KG"),
        step("sliced", [("open", "Mirror"), ("active", 21, False), ("active", 22, True)], points=across, colors="GK", receiver_stencil_writes=0),
        step("tiled", [("active", 22, False), ("active", 23, True)], points=across, colors="GK", receiver_stencil_writes=0),
        step("skinned", [("adapt_existing_receiver", "assets/sprite-skinning-2d/scenes/Bend.mscene.ron")],
             require_color_clipping=True, receiver_stencil_writes=0),
    ]}
    cases["SM-05"] = {"scene": "Overlap", "steps": [
        step("freeze", [("freeze_capture",)], points=overlap, colors="KGGGK", page=0, slice_ids=[1, 2]),
        step("repacked", [("mutate", "repack"), ("bake",)], points=overlap, colors="KGGGK", page=1,
             same_full_frame_as="freeze", frozen_replay_same_as="freeze", required_resource_fields=["guid", "slice_id", "page", "generation", "sha256"]),
        step("source-fallback", [("mutate", "atlas-page"), ("refresh",)], points=overlap, colors="KGGGK", same_full_frame_as="freeze", resource_state="SourceFallback"),
        step("missing-m2", [("mutate", "remove-m2"), ("refresh",), ("refresh",)], points=overlap, colors="KKGKK",
             invalid_mask=12, matching_diagnostic_count=1),
        step("restore-m2", [("mutate", "restore"), ("refresh",)], points=overlap, colors="KGGGK", same_full_frame_as="freeze", restored_identity=[str(GUID), 2]),
    ]}
    cases["SM-06"] = {"scene": "Mixed", "steps": [
        step("masked-lit-and-replay", [("fixed_tick", 2), ("freeze_capture",), ("replay_final",)], points=((46, 48), (40, 100), (46, 108)), colors="KGK",
             replay_full_frame_max_lsb=0, required_streams=["WorldSpriteMask", "Sprite", "Tilemap", "Particle", "Canvas"],
             lit_receiver=21, control_receiver=22, control_xy=[40, 40], control_nonzero=True, control_max_lsb=1,
             same_tick_control_actions=[["active", 21, False], ["active", 22, True]],
             unchanged_control_fields=["light_sorting_layer_rank", "normal_binding", "hard_shadow_count"], require_normal=True, minimum_shadow_count=1),
    ]}
    cases["SM-07"] = {"scene": "Legacy", "steps": [
        step("legacy", points=spot, colors="G", old_schema=33, world_mask_events=0, world_mask_attachments=0,
             unchanged_against_baseline=True),
        step("mixed-canvas", [("open", "Mixed"), ("fixed_tick", 2), ("freeze_capture",)], points=((40, 100), (46, 108)), colors="GK",
             canvas_replay_reference=["IM-06", "IM-12", "CGE-UE-06/task_b6c4a67f"],
             canvas_pixels=[{"xy": [236, 40], "rgba": [0, 255, 255, 255]},
                            {"xy": [226, 40], "rgba": COLORS["K"]}, {"xy": [244, 50], "rgba": COLORS["K"]}],
             canvas_stencil_depth=[0, 1, 2, 1, 0], canvas_effect_stencil_writes=0, require_distinct_stencil_lifetimes=True),
    ]}
    return {"schema_version": 1, "source_guid": str(GUID), "resolutions": [[320, 180], [640, 360]], "pixel_mapping_640": "2 * p + 1",
            "max_cross_runtime_lsb": 1, "cases": cases}


def expected_files():
    truth_path = Path("repros/sm-truth.json")
    tile_path = Path("assets/Tiles/Replay.tile.ron")
    assets = {
        SHEET: png(mask_sheet()),
        NORMAL: png(Image.new("RGBA", (32 * len(SLICES), 32), (128, 128, 255, 255))),
        ATLAS: atlas_text(),
        Path("meproject.ron"): '(\n    schema_version: 1, name: "Sprite Mask 2D QA", engine_version: "2.0.0-alpha.0",\n'
                               '    template: Some(Canvas2D), startup_scene: "assets/scenes/Overlap.mscene.ron",\n)\n',
        tile_path: f'(\n    version: 1, sprite_guid: {guid_ron(GUID)}, sprite_slice_id: 6,\n'
                   f'    sprite_path: {q(SHEET.as_posix())}, tint: (1.0, 0.0, 1.0, 1.0),\n)\n',
        truth_path: json.dumps(truth(), ensure_ascii=False, indent=2) + "\n",
    }
    sidecars = {SHEET: sprite_meta(SHEET, GUID, slices=True), NORMAL: sprite_meta(NORMAL, srgb=False),
                ATLAS: meta(ATLAS, "SpriteAtlas"), tile_path: meta(tile_path, "Tile"), truth_path: meta(truth_path, "Raw")}
    for name, scene in scenes().items():
        path = Path(f"assets/scenes/{name}.mscene.ron")
        assets[path] = scene
        sidecars[path] = meta(path, "Scene")
    assets.update({path.with_name(path.name + ".meta"): data for path, data in sidecars.items()})
    return {path: value.encode("utf-8") if isinstance(value, str) else value for path, value in assets.items()}


def digest(path):
    with path.open("rb") as source_file:
        return file_digest(source_file, "sha256").hexdigest()


def write(path, data):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data.encode("utf-8") if isinstance(data, str) else data)


def evidence_path(path):
    path = path.resolve()
    evidence = EVIDENCE.resolve()
    need(evidence.is_relative_to(ROOT.resolve()) and path.is_relative_to(evidence) and path != evidence,
         f"replica must be under {EVIDENCE}")
    return path


def inside(project, relative):
    path = project / relative
    need(not relative.is_absolute() and ".." not in relative.parts and path.resolve() == path and path.is_relative_to(project),
         f"invalid replica path: {relative}")
    return path


def mutate(project, operation, page):
    project = evidence_path(project)
    need(inside(project, Path(MARKER)).read_bytes() == GUID.bytes, "unrecognized replica")
    sidecar = inside(project, SHEET.with_suffix(".png.meta"))
    atlas = inside(project, ATLAS)
    if operation == "repack":
        write(inside(project, FILLER), png(Image.new("RGBA", (2048, 2048), (255, 255, 255, 255))))
        write(inside(project, FILLER.with_suffix(".png.meta")), sprite_meta(FILLER))
        write(atlas, atlas_text(include_filler=True))
        touched = atlas
    elif operation == "remove-m2":
        original = sidecar.read_text(encoding="utf-8")
        damaged, count = re.subn(r'^ +\(id: 2, name: "M2".*\n', "", original, flags=re.M)
        need(count == 1, "replica must contain source slice 2")
        damaged_sidecar = damaged
        # Keep strict atlas rebuild valid if it is triggered by the sampler.
        original = atlas.read_text(encoding="utf-8")
        damaged, count = re.subn(r"^ +Sprite\(.*slice_id: 2\),\n", "", original, flags=re.M)
        need(count == 1, "replica atlas must reference source slice 2")
        write(sidecar, damaged_sidecar)
        write(atlas, damaged)
        touched = sidecar
    else:
        need(operation == "restore" or page is not None, "missing published page path")
        touched = sidecar
        if page is not None:
            need(page.is_relative_to(ATLAS_PAGES) and re.fullmatch(r"page-\d+\.mcook", page.name), "invalid published page path")
            original = inside(project, page)
            disabled = inside(project, page.with_suffix(".mcook.disabled"))
            if operation == "atlas-page":
                need(not disabled.exists(), f"page already quarantined: {page}")
                original.rename(disabled)
                touched = disabled
            else:
                need(not original.exists() or digest(original) == digest(disabled), f"published page changed: {page}")
                disabled.replace(original)
                print(f"restored {page.as_posix()} sha256={digest(original)}")
        if operation == "restore":
            write(sidecar, sprite_meta(SHEET, GUID, slices=True))
            write(atlas, atlas_text(include_filler=inside(project, FILLER).is_file()))
    print(f"{operation} {touched.relative_to(project).as_posix()} sha256={digest(touched)}")


def check():
    files = expected_files()
    for path, data in files.items():
        need((FIXTURE / path).read_bytes() == data, f"generated fixture drift: {path}")
    with Image.open(FIXTURE / SHEET) as texture:
        for y in range(32):
            for slice_index in range(6):
                for x in range(32):
                    hole = ((slice_index == 0 and 12 <= x < 20 and 12 <= y < 20)
                            or (slice_index == 1 and 9 <= x < 13 and 12 <= y < 20)
                            or (slice_index == 2 and x >= 16) or (slice_index == 4 and y >= 16))
                    alpha = (0, 127, 128, 255)[x // 8] if slice_index == 3 else (0 if hole else 255)
                    need(texture.getpixel((32 * slice_index + x, y)) == (255, 255, 255, alpha),
                         f"texture mismatch at slice {slice_index + 1}, {x}, {y}")
    cases = truth()["cases"]
    probes = [pixel["xy"] for case in cases.values() for check in case["steps"]
              for pixel in [*check["pixels"], *check.get("canvas_pixels", [])]]
    for x, y in probes:
        need(0 <= 2 * x + 1 < 640 and 0 <= 2 * y + 1 < 360, "probe outside both capture sizes")
    print(f"{len(files)} byte-identical generated files, {len(cases)} cases, {len(probes)} probes per size, 6144 texels")
    print(f"truth sha256={digest(FIXTURE / 'repros/sm-truth.json')}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)
    sub.add_parser("generate")
    sub.add_parser("check")
    sub.add_parser("prepare").add_argument("replica", type=Path)
    mutation = sub.add_parser("mutate")
    mutation.add_argument("replica", type=Path)
    mutation.add_argument("operation", choices=("repack", "atlas-page", "remove-m2", "restore"))
    mutation.add_argument("--page", type=Path)
    args = parser.parse_args()
    try:
        if args.command == "check":
            check()
        elif args.command == "mutate":
            mutate(args.replica, args.operation, args.page)
        else:
            project = FIXTURE if args.command == "generate" else evidence_path(args.replica)
            if args.command == "prepare":
                project.mkdir(parents=True)
            for path, data in expected_files().items():
                write(project / path, data)
            if args.command == "prepare":
                write(project / MARKER, GUID.bytes)
    except (OSError, ValueError) as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()
