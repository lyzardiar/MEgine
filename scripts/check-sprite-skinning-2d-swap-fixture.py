#!/usr/bin/env python3
"""Check the authored Sprite swap fixture and its analytic pixel probes."""

import hashlib
import math
from pathlib import Path
import re

from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
PACK = Path("assets/sprite-skinning-2d-swap")
SCENE = PACK / "scenes/Swap.mscene.ron"
SKELETON = PACK / "Rigs/Swap.spriteskeleton.ron"
LIBRARY = PACK / "Rigs/Swap.spriteparts.ron"
CLIP = PACK / "Animations/SwapBend.anim2d.ron"
PARTS = (
    ("Green", 10, 101, 4, (0, 255, 0, 255), 0.5, 0.0, 1, (-0.5, 0.5, -0.25, 0.25)),
    ("Cyan", 20, 201, 4, (0, 255, 255, 255), 0.0, 1.0, 2, (1.0, 2.0, -0.25, 0.25)),
    ("Amber", 20, 202, 8, (255, 191, 0, 255), 0.0, 1.0, 2, (1.0, 2.0, -0.5, 0.5)),
)


def check(condition, message):
    if not condition:
        raise SystemExit(message)


def read(path):
    return (ROOT / path).read_text(encoding="utf-8")


def sidecar(path):
    return path.with_name(path.name + ".meta")


def contains(text, label, *tokens):
    for token in tokens:
        check(token in text, f"{label}: missing {token}")


def check_probes(bounds):
    def inside(point, part, tick):
        px, py = point
        x, y = (px + 0.5 - 160) / 20, (90 - py - 0.5) / 20
        if part != 101:
            angle = math.radians(3 * tick)
            c, s = math.cos(angle), math.sin(angle)
            x, y = 1 + c * (x - 1) + s * y, -s * (x - 1) + c * y
        xmin, xmax, ymin, ymax = bounds[part]
        return xmin < x < xmax and ymin < y < ymax

    probes = ((0, (190, 90)), (14, (187, 83)), (15, (187, 83)),
              (16, (187, 83)), (17, (187, 83)), (30, (180, 80)))
    for tick, center in probes:
        part = 201 if tick < 15 else 202
        check(inside((160, 90), 101, tick) and inside(center, part, tick)
              and inside((182, 77), part, tick) == (tick >= 15), f"F{tick}: probe geometry")


def main():
    imports = {SCENE: "Scene", SKELETON: "SpriteSkeleton2D", LIBRARY: "SpriteParts2D", CLIP: "Animation2DClip"}
    imports.update({PACK / f"Sprites/{name}.png": "Sprite" for name, *_ in PARTS})
    expected = set(imports) | {sidecar(path) for path in imports}
    actual = {path.relative_to(ROOT) for path in (ROOT / PACK).rglob("*") if path.is_file()}
    check(actual == expected, "asset/sidecar set mismatch")
    guids = {}
    for path, importer in imports.items():
        meta = read(sidecar(path))
        contains(meta, path, "schema_version: 2,", f"importer: {importer},")
        match = re.search(r"guid: (\(\([\d, ]+\)\))", meta)
        check(match is not None, f"{path}: missing GUID")
        guid = bytes(int(value) for value in match[1][2:-2].split(","))
        check(len(guid) == 16 and any(guid), f"{path}: invalid GUID")
        guids[path] = match[1]
    check(len(set(guids.values())) == len(imports), "duplicate GUID")

    original = Path("assets/sprite-skinning-2d")
    original_skeleton = read(original / "Rigs/TwoJointArm.spriterig.ron").split("    mesh:", 1)[0]
    check(read(SKELETON) == original_skeleton.replace("schema_version", "version") + ")\n", "bone bind poses changed")
    original_clip = read(original / "Animations/ArmBend.anim2d.ron")
    check(read(CLIP) == original_clip.replace('name: "ArmBend"', 'name: "SwapBend"'), "bone curve or clock changed")
    library = read(LIBRARY)
    contains(library, LIBRARY, "version: 1,", f'skeleton_guid: {guids[SKELETON]},',
             f'skeleton_path: "{SKELETON.as_posix()}"', "next_category_id: 21,",
             'id: 10, name: "Badge", next_part_id: 102', 'id: 20, name: "Sleeve", next_part_id: 203')
    scene = read(SCENE)
    camera = read(original / "scenes/Bend.mscene.ron").split("entities: [", 1)[1].split("        (\n            stable_id: 2", 1)[0]
    check(scene.split("entities: [", 1)[1].startswith(camera), "orthographic camera or clear settings changed")
    root, badge, sleeve = re.split(r"(?=stable_id: [234],)", scene)[1:]
    contains(root, "group root", "stable_id: 2,", "parent_id: None", "shared_sprite_skeleton_2d: Some",
             f'library_guid: {guids[LIBRARY]}, library_path: "{LIBRARY.as_posix()}"',
             f'guid: {guids[CLIP]}, path: "{CLIP.as_posix()}"', "enabled: true, play_on_awake: true, speed: 1.0",
             "bindings: [(slot: 1, target: Entity(2))]")
    check(scene.count("animation_player_2d:") == 1 and root.count("animation_player_2d:") == 1, "multiple animation targets")
    check(scene.count("stable_id:") == 4 and scene.count("sprite: Some(") == 2, "unexpected scene entities")
    for entity in (root, badge, sleeve):
        contains(entity, "local pose", "translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0)")

    category_rows = re.split(r"(?=id: (?:10|20),)", library)[1:]
    check([re.findall(r"id: (101|201|202),", row) for row in category_rows] == [["101"], ["201", "202"]],
          "parts assigned to the wrong category")
    meshes = re.split(r"(?=id: (?:101|201|202),)", library)[1:]
    bounds = {}
    for spec, mesh in zip(PARTS, meshes, strict=True):
        name, category, part, height, rgba, pivot, origin, joint, expected_bounds = spec
        path = PACK / f"Sprites/{name}.png"
        with Image.open(ROOT / path) as image:
            check(image.format == "PNG" and image.mode == "RGBA" and "srgb" in image.info
                  and image.size == (8, height) and image.getcolors() == [(8 * height, rgba)], f"{name}: invalid PNG pixels")
        contains(read(sidecar(path)), path, f"pixels_per_unit: 8.0, pivot: ({pivot}, 0.5), filter_mode: Nearest, srgb: true",
                 "mode: Multiple, next_slice_id: 2", f'id: 1, name: "{name}", rect_px: (0, 0, 8, {height}), pivot: Some(({pivot}, 0.5))')
        contains(mesh, path, f'id: {part}, name: "{name}", skeleton_guid: {guids[SKELETON]}, bind_origin: ({origin}, 0.0)',
                 f'source_sprite_guid: {guids[path]},', f'source_sprite_path: "{path.as_posix()}"',
                 f'source_sprite_slice_id: 1, reference_size_px: (8, {height})', "indices: [0, 3, 2, 0, 2, 1]")
        vertices = re.findall(r"pos_px: \((\d+\.\d+, \d+\.\d+)\), influences: \[([^\]]+)\]", mesh)
        corners = [tuple(map(float, position.split(", "))) for position, _ in vertices]
        check(corners == [(0, 0), (8, 0), (8, height), (0, height)] and "uv_norm:" not in mesh, f"{name}: mesh corners or UV")
        weights = f"(joint_id: {joint}, weight: 1.0)" + ", (joint_id: 0, weight: 0.0)" * 3
        check(all(value == weights for _, value in vertices), f"{name}: weights")
        x = [(u - 8 * pivot) / 8 + origin for u, _ in corners]
        y = [(height * 0.5 - v) / 8 for _, v in corners]
        bounds[part] = (min(x), max(x), min(y), max(y))
        check(bounds[part] == expected_bounds, f"{name}: bind-space bounds")
        if part in (101, 201):
            entity = badge if part == 101 else sleeve
            contains(entity, name, "parent_id: Some(2)", f'sprite_guid: Some({guids[path]}), sprite_path: "{path.as_posix()}", sprite_slice_id: 1',
                     "draw_mode: Simple, light_mode: Unlit, color: (1.0, 1.0, 1.0, 1.0)",
                     f"group_root_id: 2, category_id: {category}, part_id: {part}")
            check("rig_guid:" not in entity and "rig_path:" not in entity, f"{name}: mixed binding modes")

    check_probes(bounds)
    digest = hashlib.sha256()
    for path in sorted(expected):
        digest.update(path.as_posix().encode() + b"\0")
        digest.update(hashlib.sha256((ROOT / path).read_bytes()).digest())
    print(f"OK: {len(imports)} asset pairs, {len(bounds)} meshes, 6 probe frames, SHA-256 {digest.hexdigest()}")


if __name__ == "__main__":
    main()
