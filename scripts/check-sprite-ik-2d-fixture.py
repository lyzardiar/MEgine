#!/usr/bin/env python3
"""Rebuild or check the fixed IK fixtures without invoking either engine host."""

import argparse
import hashlib
import json
import math
from pathlib import Path
import re
import struct
import uuid
import zlib


ROOT = Path(__file__).resolve().parents[1]
ASSETS = Path("assets/sprite-ik-2d")
ASSET_PATH = ASSETS.as_posix()
LEGACY = ROOT / "assets/sprite-skinning-2d"
SCENE_VERSION = 62
TARGET_TRACK = "LocalTranslation"
ARM = "Sprites/TwoJointArm.png"
LIMB = "Sprites/ThreeJointLimb.png"
BEND = "Animations/ArmBend.anim2d.ron"
STEP = "Animations/TargetStepK2.anim2d.ron"
ARM_RIG = "Rigs/TwoJointArm.spriterig.ron"
LIMB_RIG = "Rigs/ThreeJointLimb.spriterig.ron"
FOLD_RIG = "Rigs/UnequalLimb.spriterig.ron"
POINTS = (
    (168, 94), (192, 95), (190, 78), (180, 76), (185, 76), (156, 76),
    (174, 65), (160, 58), (160, 36), (175, 90), (152, 94), (138, 75),
)
TIP_POINTS = ((168, 94), (180, 80), (180, 56), (194, 70))
RGB = {"R": [255, 0, 0], "C": [0, 255, 255], "Y": [255, 255, 0], "B": [0, 0, 0]}
CAPTURES = (
    ("K1_ReachCcw", 0, "K1-ReachCcw-f0.png", "RBBCCBBBBRBB"),
    ("K1_ReachCw", 0, "K1-ReachCw-f0.png", "BBB-BRCBBBBB"),
    ("K1_ThreeJointFree", 0, "K1-ThreeJointFree-f0.png", "RCYB"),
    ("K1_ThreeJointConstrained", 0, "K1-ThreeJointConstrained-f0.png", "RCBY"),
    ("K2_OverReach", 0, "K2-OverReach-Up-f0.png", "BBBBBRBCBBBB"),
    ("K2_OverReach", 15, "K2-OverReach-Horiz-f15.png", "RCBBBBBBBRBB"),
    ("K2_OverReach", 30, "K2-SharpFold-f30.png", None),
    ("K2_InnerFold", 0, "K2-InnerFold-f0.png", "RBBBBBBBBCBB"),
    ("K3_Weight00", 0, "K3-Weight00-f0.png", "RCBBBBBBBRBB"),
    ("K3_Weight05", 0, "K3-Weight05-f0.png", "RBC-CBBBBRBB"),
    ("K3_Weight05", 15, "K3-Weight05-Dynamic-f15.png", None),
    ("K3_Weight10", 0, "K3-Weight10-f0.png", "RBBCCBBBBRBB"),
    ("K4_MirrorFlipX", 0, "K4-MirrorFlipX-f0.png", "BBBBBBBBBBRC"),
    ("K4_MirrorNegScaleX", 0, "K4-MirrorNegScaleX-f0.png", "BBBBBBBBBBRC"),
    ("K5_TargetLifecycle", 15, "K5-TargetActive-f15.png", "BBBBBRBCBBBB"),
    ("K5_TargetMissing", 30, "K5-TargetFallback-f30.png", "RBBCCBBBBRBB"),
)
TARGET_KEYS = ((0, (0., 3.)), (15, (3., 0.)), (30, (.2, 0.)))


def configuration(scene):
    three = scene.startswith("K1_Three")
    unequal = scene == "K2_InnerFold"
    mirrored = scene.startswith("K4_")
    weight = {"K3_Weight00": 0., "K3_Weight05": .5}.get(scene, 1.)
    target = (-1., 1.) if mirrored else (1., 1.)
    if unequal:
        target = (.2, 0.)
    if scene == "K2_OverReach":
        target = TARGET_KEYS[0][1]
    if scene.startswith("K5_"):
        target = (0., 2.)
    return three, unequal, mirrored, weight, target


def guid(relative):
    return "((" + ", ".join(map(str, uuid.uuid5(uuid.NAMESPACE_URL, f"mengine/{ASSET_PATH}/{relative}").bytes)) + "))"


def identity(meta):
    return re.search(r"guid: (\(\([^\n]+\)\)),", meta)[1]


def sidecar(relative, importer, settings=""):
    return f"(\n    schema_version: 2,\n    guid: {guid(relative)},\n    importer: {importer},\n{settings})\n"


def tuple_ron(values):
    return "(" + ", ".join(map(str, values)) + ")"


def sprite_sheet():
    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    row = b"\0" + b"".join(bytes(RGB[color] + [255]) * 8 for color in "RCY")
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">2I5B", 24, 8, 8, 6, 0, 0, 0))
            + chunk(b"sRGB", b"\0") + chunk(b"IDAT", zlib.compress(row * 8, level=0)) + chunk(b"IEND", b""))


def mesh(three, unequal):
    right = 14.4 if unequal else 16.
    middle = 9.6 if unequal else 8.
    entries = [(0., 0.), (middle, 0.), (right, 0.), (0., 8.), (middle, 8.), (right, 8.)]
    influences = [[(1, 1.)], [(1, .5), (2, .5)], [(2, 1.)]] * 2
    indices = [0, 3, 4, 0, 4, 1, 1, 4, 5, 1, 5, 2]
    if three:
        entries.extend([(24., 0.), (24., 8.)])
        influences[2] = influences[5] = [(2, .5), (3, .5)]
        influences.extend([[(3, 1.)]] * 2)
        indices.extend([2, 5, 7, 2, 7, 6])
    width = 24 if three else 16
    u = [x / width for x, _ in entries] if not unequal else [0., .5, 1.] * 2
    return entries, influences, indices, u


def rig(three, unequal):
    sprite = LIMB if three else ARM
    names = ("Upper", "Lower", "Tip") if three else ("Root", "Forearm")
    joints = []
    for joint, (name, x) in enumerate(zip(names, (0., 1.2 if unequal else 1., 1.)), 1):
        parent = f"Some({joint - 1})" if joint > 1 else "None"
        joints.append(f'        (id: {joint}, name: "{name}", parent_id: {parent}, bind_pose: '
                      f'(translation: ({x}, 0.0), rotation_deg: 0.0, scale: (1.0, 1.0))),')
    vertices = []
    entries, influences, indices, u = mesh(three, unequal)
    for (x, y), weights, uv_x in zip(entries, influences, u):
        padded = weights + [(0, 0.)] * (4 - len(weights))
        items = ", ".join(f"(joint_id: {joint}, weight: {weight})" for joint, weight in padded)
        uv = f", uv_norm: Some(({uv_x}, {y / 8}))" if unequal else ""
        vertices.append(f"            (pos_px: ({x}, {y}), influences: [{items}]{uv}),")
    return f"""(
    schema_version: 1,
    skeleton: (next_joint_id: {len(names) + 1}, joints: [
{chr(10).join(joints)}
    ]),
    mesh: (
        source_sprite_guid: {guid(sprite)},
        source_sprite_path: "{ASSET_PATH}/{sprite}",
        source_sprite_slice_id: {1 if three else 5}, reference_size_px: ({24 if three else 16}, 8),
        vertices: [
{chr(10).join(vertices)}
        ],
        indices: {indices},
    ),
)
"""


def stepped_clip():
    keys = ",\n".join(f"            (tick: {tick}, value: {tuple_ron((*target, 0.))})" for tick, target in TARGET_KEYS)
    return f"""(
    version: 1,
    name: "TargetStepK2", ticks_per_second: 60, duration_ticks: 60, wrap_mode: Once,
    tracks: [
        (slot: 1, kind: {TARGET_TRACK}(interpolation: Stepped, keys: [
{keys},
        ])),
    ],
)
"""


def entity(stable_id, name, components="", position=(0., 0., 0.), scale=(1., 1., 1.), parent=None):
    parent_field = "None" if parent is None else f"Some({parent})"
    return f"""        (
            stable_id: {stable_id}, name: "{name}", tag: "", parent_id: {parent_field}, sibling_index: {stable_id}, active: true,
            translation: {tuple_ron(position)}, rotation: (0.0, 0.0, 0.0, 1.0), scale: {tuple_ron(scale)},
{components}        ),
"""


def scene_asset(scene):
    three, unequal, _, weight, target_xy = configuration(scene)
    missing = scene == "K5_TargetMissing"
    clip = STEP if scene == "K2_OverReach" else BEND if scene.startswith(("K3_", "K5_")) else None
    target = "Missing(4)" if missing else "Entity(4)"
    bend = "Clockwise" if scene == "K1_ReachCw" else "CounterClockwise"
    flip = str(scene == "K4_MirrorFlipX").lower()
    constrained = str(scene == "K1_ThreeJointConstrained").lower()
    effector = "Joint(tip_joint_id: 3)" if three else f"LocalOffset(offset: ({.6 if unequal else 1.}, 0.0))"
    rig_file = LIMB_RIG if three else FOLD_RIG if unequal else ARM_RIG
    sprite = LIMB if three else ARM
    arm_scale = (-1., 1., 1.) if scene == "K4_MirrorNegScaleX" else (1., 1., 1.)
    camera = entity(1, "Camera", """            camera: Some((projection: Orthographic, orthographic_size: 4.5, clear_flags: SolidColor,
                fov_y_degrees: 60.0, near: 0.1, far: 100.0, clear_color: (0.0, 0.0, 0.0, 1.0), active: true)),
""", position=(0., 0., 10.))
    arm = entity(3, "ThreeJointLimb" if three else "UnequalLimb" if unequal else "TwoJointArm", f"""            sprite: Some((sprite_guid: Some({guid(sprite)}), sprite_path: "{ASSET_PATH}/{sprite}", sprite_slice_id: {1 if three else 5},
                draw_mode: Simple, color: (1.0, 1.0, 1.0, 1.0), flip_x: {flip}, sorting_layer: "Gameplay", order_in_layer: 0, light_mode: Unlit)),
            sprite_skin_2d: Some((enabled: true, rig_guid: Some({guid(rig_file)}), rig_path: "{ASSET_PATH}/{rig_file}")),
            sprite_ik_2d: Some((enabled: true, weight: {weight}, next_solver_id: 2, solvers: [
                (id: 1, name: "Limb IK", enabled: true, root_joint_id: 1, mid_joint_id: 2, effector: {effector},
                    target: {target}, bend_direction: {bend}, mirror_mode: PreserveAnatomy, constrain_effector_rotation: {constrained}, weight: 1.0),
            ])),
""", scale=arm_scale, parent=5 if scene.startswith("K5_") else None)
    animation = entity(2, "Animation", f"""            animation_player_2d: Some((
                driver: Timeline((guid: {guid(clip)}, path: "{ASSET_PATH}/{clip}")),
                enabled: true, play_on_awake: true, speed: 1.0, bindings: [(slot: 1, target: Entity({4 if clip == STEP else 3}))],
            )),
""") if clip else ""
    target_entity = "" if missing else entity(
        4, "IkTarget", position=(*target_xy, 0.), parent=5 if scene.startswith("K5_") else None,
    )
    group = entity(5, "IK Fixture") if scene.startswith("K5_") else ""
    return f'(\n    schema_version: {SCENE_VERSION}, name: "{scene}", entities: [\n{camera}{animation}{group}{arm}{target_entity}    ],\n)\n'


def rotate(x, y, angle):
    return (x * math.cos(angle) - y * math.sin(angle), x * math.sin(angle) + y * math.cos(angle))


def geometry(scene, tick, action=None):
    three, unequal, mirrored, weight, target = configuration(scene)
    if scene == "K2_OverReach":
        target = next(position for key, position in reversed(TARGET_KEYS) if key <= tick)
    missing = scene == "K5_TargetMissing" or action == "despawn_target"
    evaluated_animation = scene.startswith(("K3_", "K5_"))
    animated = math.radians(3 * min(tick % 60, 60 - tick % 60)) if evaluated_animation else 0.
    l1, l2 = (1.2, .6) if unequal else (1., 1.)
    sign_x = -1 if mirrored else 1
    tx, ty = target[0] * sign_x, target[1]
    distance = math.hypot(tx, ty)
    radius = min(max(distance, l1 - l2), l1 + l2)
    # Intersect circles centered on the root and projected effector. The
    # signed perpendicular selects which side contains the elbow.
    axial = (l1 * l1 - l2 * l2 + radius * radius) / (2 * radius)
    height = math.sqrt(max(0., l1 * l1 - axial * axial))
    ux, uy = tx / distance, ty / distance
    side = 1 if scene == "K1_ReachCw" else -1
    elbow_x, elbow_y = axial * ux - side * height * uy, axial * uy + side * height * ux
    wanted_root = math.atan2(elbow_y, elbow_x)
    wanted_mid = math.atan2(radius * uy - elbow_y, radius * ux - elbow_x) - wanted_root
    if missing:
        weight = 0.
    delta = math.remainder(wanted_mid - animated, math.tau)
    root, mid = weight * wanted_root, animated + weight * delta
    tip = -(root + mid) if scene == "K1_ThreeJointConstrained" else 0.
    p1 = rotate(l1, 0., root)
    lower = rotate(l2, 0., root + mid)
    p2 = (p1[0] + lower[0], p1[1] + lower[1])
    bones = [(0., 0.), p1, p2]
    orientations = [root, root + mid, root + mid + tip]
    bind_x = [0., l1, l1 + l2]
    entries, influences, indices, u = mesh(three, unequal)
    vertices = []
    for (x, y), weights in zip(entries, influences):
        vx, vy = 0., 0.
        for joint, influence in weights:
            i = joint - 1
            rx, ry = rotate(x / 8 - bind_x[i], .5 - y / 8, orientations[i])
            vx += influence * (rx + bones[i][0])
            vy += influence * (ry + bones[i][1])
        vertices.append((vx * sign_x, vy))
    return ([0., math.degrees(animated)] + ([0.] if three else []),
            list(map(math.degrees, [root, mid] + ([tip] if three else []))),
            [(x * sign_x, y) for x, y in bones], vertices, indices, u, target, missing)


def screen(points):
    return [(160 + 20 * x, 90 - 20 * y) for x, y in points]


def probe(point, vertices, indices, u, three):
    px, py = (value + .5 for value in point)
    color = "B"
    on_boundary = False
    for i, j, k in zip(indices[::3], indices[1::3], indices[2::3]):
        (ax, ay), (bx, by), (cx, cy) = (vertices[n] for n in (i, j, k))
        denominator = (by - cy) * (ax - cx) + (cx - bx) * (ay - cy)
        if abs(denominator) < 1e-12:
            continue
        a = ((by - cy) * (px - cx) + (cx - bx) * (py - cy)) / denominator
        b = ((cy - ay) * (px - cx) + (ax - cx) * (py - cy)) / denominator
        c = 1 - a - b
        if min(a, b, c) >= -1e-12:
            color_count = 3 if three else 2
            stripe = (a * u[i] + b * u[j] + c * u[k]) * color_count
            on_boundary = abs(stripe - round(stripe)) < 1e-10 or min(a, b, c) < 1e-10
            color = "RCY"[min(color_count - 1, max(0, math.floor(stripe)))]
    return color, on_boundary


def rounded(values):
    return [round(value, 9) or 0 for value in values]


def checkpoint(scene, tick, capture, spec, action=None):
    animated, solved, bones, vertices, indices, u, target, missing = geometry(scene, tick, action)
    pixels = screen(vertices)
    three = scene.startswith("K1_Three")
    probes = []
    for point, expected in zip(TIP_POINTS if three else POINTS, spec or "?" * len(POINTS), strict=True):
        color, boundary = probe(point, pixels, indices, u, three)
        ignored = expected == "-" or (expected == "?" and boundary)
        sample = {"xy": list(point), "rgb": None if ignored else RGB[color]}
        if ignored:
            sample["ignore"] = "seam"
        elif expected != "?" and color != expected:
            raise ValueError(f"{scene} F{tick} {point}: raster {color}, specification {expected}")
        probes.append(sample)
    result = {
        "scene": f"{ASSET_PATH}/scenes/{scene}.mscene.ron", "tick": tick, "capture": capture,
        "target_world": None if missing else list(target), "target_binding": "Missing" if missing else "Entity",
        "target_stable_id": 4, "diagnostic": "TargetMissing" if missing else None,
        "animated_local_deg": rounded(animated), "final_local_deg": rounded(solved),
        "bone_world": list(map(rounded, bones)), "bone_screen": list(map(rounded, screen(bones))),
        "vertex_world": list(map(rounded, vertices)), "vertex_screen": list(map(rounded, pixels)),
        "probes": probes,
    }
    if action:
        result["action"] = action
    return result


def truth_json(truth):
    # Keep each point and RGB sample on one line while retaining normal JSON.
    encoded = json.dumps(truth, indent=2)
    return re.sub(
        r"\[\n\s+-?\d[\d.\-e+,\s]*\n\s*\]",
        lambda match: json.dumps(json.loads(match[0])),
        encoded,
    ) + "\n"


def build():
    arm_meta = (LEGACY / (ARM + ".meta")).read_text(encoding="utf-8")
    arm_rig = (LEGACY / ARM_RIG).read_text(encoding="utf-8")
    settings = arm_meta[arm_meta.index("    sprite:"):arm_meta.rindex(")")]
    limb_settings = settings.replace("next_slice_id: 6", "next_slice_id: 2").replace('id: 5, name: "Arm"', 'id: 1, name: "Limb"').replace("16, 8", "24, 8")
    files = {}

    def add(path, content, importer, settings=""):
        files[path] = content
        files[path + ".meta"] = sidecar(path, importer, settings)

    add(ARM, (LEGACY / ARM).read_bytes(), "Sprite", settings)
    add(LIMB, sprite_sheet(), "Sprite", limb_settings)
    add(ARM_RIG, arm_rig.replace(identity(arm_meta), guid(ARM)).replace("assets/sprite-skinning-2d", ASSET_PATH), "SpriteRig2D")
    add(LIMB_RIG, rig(True, False), "SpriteRig2D")
    add(FOLD_RIG, rig(False, True), "SpriteRig2D")
    add(BEND, (LEGACY / BEND).read_bytes(), "Animation2DClip")
    add(STEP, stepped_clip(), "Animation2DClip")
    atlas = (LEGACY / "Skinning.spriteatlas.ron").read_text(encoding="utf-8")
    add("IkAtlas.spriteatlas.ron", atlas.replace("assets/sprite-skinning-2d", ASSET_PATH), "SpriteAtlas")
    for scene in dict.fromkeys(row[0] for row in CAPTURES):
        add(f"scenes/{scene}.mscene.ron", scene_asset(scene), "Scene")
    checks = [checkpoint(*row) for row in CAPTURES]
    editor = [
        checkpoint("K5_TargetLifecycle", 30, None, CAPTURES[-1][3], "despawn_target"),
        checkpoint("K5_TargetLifecycle", 30, None, CAPTURES[-2][3], "undo_despawn"),
    ]
    truth = {
        "schema_version": 1, "scene_schema_version": SCENE_VERSION,
        "fixed_step_seconds": {"numerator": 1, "denominator": 60},
        "capture": {"size_px": [320, 180], "format": "RGBA8 sRGB", "clear_rgba": [0, 0, 0, 255],
                    "camera_translation": [0, 0, 10], "orthographic_size": 4.5,
                    "world_origin_px": [160, 90], "pixels_per_unit": 20, "screen_y_down": True},
        "tolerance": {"angle_deg": 1e-4, "world_units": 1e-4, "rgb_channel": 1},
        "bone_order": ["root", "mid", "effector"], "vertex_order": "rig mesh order",
        "checkpoints": checks, "editor_lifecycle": editor,
    }
    add("truth.json", truth_json(truth), "Raw")
    return {name: content.encode() if isinstance(content, str) else content for name, content in files.items()}


def fingerprint(files):
    manifest = "".join(f"{hashlib.sha256(data).hexdigest()}  {name}\n" for name, data in sorted(files.items()))
    return hashlib.sha256(manifest.encode()).hexdigest()


def check_contract(root):
    archive = (root / "crates/me-scene/src/format.rs").read_text(encoding="utf-8")
    tracks = (root / "crates/me-anim/src/anim2d/track.rs").read_text(encoding="utf-8")
    errors = []
    schema = re.search(r"SCENE_SCHEMA_VERSION: u32 = (\d+);", archive)
    if not schema or int(schema[1]) < SCENE_VERSION or "pub sprite_ik_2d:" not in archive:
        errors.append(f"scene schema v{SCENE_VERSION} or later with sprite_ik_2d is missing")
    if not re.search(rf"(?m)^\s*{TARGET_TRACK}\s*\{{", tracks):
        errors.append(f"TrackKind2D::{TARGET_TRACK} is missing")
    if errors:
        raise SystemExit("Archive contract mismatch: " + ", ".join(errors))
    print(f"archive fields present: scene v{schema[1]}, sprite_ik_2d, {TARGET_TRACK}")


def check_editor_samples(directory, truth):
    """Compare --verify-sprite-ik-2d output with the analytical fixture, including deletion and undo."""
    from PIL import Image

    samples = json.loads((directory / "geometry.json").read_text(encoding="utf-8"))["samples"]
    tolerance = truth["tolerance"]
    frames = truth["checkpoints"] + truth["editor_lifecycle"]
    probes = 0
    for frame in frames:
        scene = Path(frame["scene"]).name.removesuffix(".mscene.ron")
        suffix = "-undo" if frame.get("action") == "undo_despawn" else ""
        label = f'{scene}-f{frame["tick"]}{suffix}'
        sample = samples.pop(label)
        host, = sample["hosts"]
        diagnostics = [frame["diagnostic"]] if frame["diagnostic"] else []
        if sample["steps"] != frame["tick"] or host["target_ids"] != [frame["target_stable_id"]] or host["diagnostics"] != diagnostics:
            raise ValueError(f'{label}: unexpected tick, IK target or diagnostics')
        geometry = host["geometry"]
        joints = geometry["joints"]
        effector, = geometry["effectors"]
        if effector["chain_id"] != 1 or [j["id"] for j in joints] != list(range(1, len(frame["final_local_deg"]) + 1)):
            raise ValueError(f"{label}: unexpected chain or joint order")
        for joint, angle in zip(joints, frame["final_local_deg"], strict=True):
            error = abs((joint["rotation_deg"] - angle + 180) % 360 - 180)
            if not error <= tolerance["angle_deg"]:
                raise ValueError(f'{label}: joint {joint["id"]} differs by {error} degrees')
        bones = [joint["position"] for joint in joints[:2]] + [effector["position"]]
        for key, actual in [("bone_world", bones), ("vertex_world", geometry["vertices"])]:
            for i, (position, expected) in enumerate(zip(actual, frame[key], strict=True)):
                if not math.dist(position, [*expected, 0.0]) <= tolerance["world_units"]:
                    raise ValueError(f"{label}: {key}[{i}] = {position}, expected {expected}")
        with Image.open(directory / f"{label}.png") as image:
            if list(image.size) != truth["capture"]["size_px"] or image.mode != "RGBA":
                raise ValueError(f"{label}: unexpected image size or format")
            for probe in frame["probes"]:
                if probe["rgb"] is None:
                    continue
                color = image.getpixel(tuple(probe["xy"]))
                if any(abs(a - b) > tolerance["rgb_channel"] for a, b in zip(color[:3], probe["rgb"], strict=True)):
                    raise ValueError(f'{label}: {probe["xy"]} = {color}, expected {probe["rgb"]}')
                probes += 1
    if samples:
        raise ValueError(f"Unrecognized editor samples: {sorted(samples)}")
    print(f"verified {len(frames)} editor frames, including geometry, angles, bindings, diagnostics and {probes} RGB probes")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true", help="Regenerate the committed fixture files.")
    parser.add_argument("--contract-root", type=Path, help="Also check archive field names in the integrated source tree.")
    parser.add_argument("--editor-samples", type=Path, help="Check a --verify-sprite-ik-2d output directory (requires Pillow).")
    args = parser.parse_args()
    files = build()
    for name, content in files.items():
        path = ROOT / ASSETS / name
        if args.write:
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(content)
        elif (path.read_bytes() if path.exists() else None) != content:
            raise SystemExit(f"Fixture differs: {path.relative_to(ROOT)}")
    actual = {path.relative_to(ROOT / ASSETS).as_posix() for path in (ROOT / ASSETS).rglob("*") if path.is_file()}
    if actual != files.keys():
        raise SystemExit(f"Unexpected fixture inventory: {sorted(actual ^ files.keys())}")
    print(f"fixtures: {len(files)} files, {len(set(row[0] for row in CAPTURES))} scenes, {len(CAPTURES)} captures")
    print(f"fixture_sha256={fingerprint(files)}")
    old = {path.relative_to(LEGACY).as_posix(): path.read_bytes() for path in LEGACY.rglob("*") if path.is_file()}
    print(f"legacy_sha256={fingerprint(old)} ({len(old)} files)")
    if args.contract_root:
        check_contract(args.contract_root)
    if args.editor_samples:
        check_editor_samples(args.editor_samples, json.loads(files["truth.json"]))


if __name__ == "__main__":
    main()
