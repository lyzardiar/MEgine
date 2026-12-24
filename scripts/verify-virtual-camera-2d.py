"""Build deterministic VC-01–05 fixtures and verify a frozen Editor/Player pair."""
import argparse
import hashlib
import json
import math
import os
import re
import subprocess
import sys
from pathlib import Path
from uuid import uuid4

ROOT = Path(__file__).resolve().parents[1]
OUTPUT = ROOT / "tmp/docs-artifacts/task_ed7bd9d8"
SMALL, LARGE, ZERO = (320, 180), (400, 240), (0, 0)
BASE, A, B, TA, TB = 1, 10, 20, 11, 21
OA, OB = 30, 40
CENTER = (137, 188, 137, 255)
MAGENTA = (255, 0, 255, 255)
BACK = (-8, 0, 2)
START_A, START_B, MID = (0, 0, 4), (12, 6, 8), (6, 3, 6)
# Winner, elapsed, captured duration, published (X, Y, half-height), from §4.
TABLE = [
    (A, 0, 0, START_A),
    (B, 0, 4, START_A),
    (B, 1, 4, (3, 1.5, 5)),
    (B, 2, 4, MID),
    (A, 0, 4, MID),
    (A, 1, 4, (4.5, 2.25, 5.5)),
    (B, 0, 4, (4.5, 2.25, 5.5)),
    (B, 1, 4, (6.375, 3.1875, 6.125)),
    (None, 0, 4, (6.375, 3.1875, 6.125)),
    (None, 1, 4, (2.78125, 2.390625, 5.09375)),
    (A, 0, 4, (2.78125, 2.390625, 5.09375)),
    (A, 1, 4, (3.0859375, 2.29296875, 4.8203125)),
    (A, 2, 4, (5.390625, 3.1953125, 4.546875)),
    (A, 3, 4, (6.6953125, 3.59765625, 4.2734375)),
    (A, 4, 4, (8, 4, 4)),
]
ROTATION = (0, 0, 0, 1)
STACK = [
    {"kind": "world", "camera_id": BASE, "color_load": "clear"},
    {"kind": "world", "camera_id": OA, "color_load": "load"},
    {"kind": "world", "camera_id": OB, "color_load": "load"},
    {"kind": "global_canvas", "camera_id": None, "color_load": None},
]


def need(condition, message):
    if not condition:
        raise ValueError(message)


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def write(path, value):
    path.write_bytes((json.dumps(value, indent=2, ensure_ascii=False, allow_nan=False) + "\n").encode())


def action(kind, **args):
    return {"kind": kind, **args}


def frame(*actions, steps=1):
    return {"fixed_steps": steps, "actions": actions}


def pointer(kind, xy):
    return action("pointer", phase=kind, xy=xy)


def click(xy):
    return pointer("down", xy), pointer("up", xy)


def input_event(kind, control):
    return {"kind": kind, "target_id": control, "camera_id": {101: BASE, 103: OA, 105: OB, 111: BASE, 121: OA, 123: OB}.get(control)}


def table_input():
    return [
        frame(steps=0),
        frame(action("priority", id=B, value=11)),
        frame(),
        frame(action("priority", id=A, value=11), action("slots", id=BASE, ids=[B, A])),
        frame(action("priority", id=A, value=12)),
        frame(),
        frame(action("active", id=TA, value=False)),
        frame(),
        frame(action("delete", id=TB)),
        frame(),
        frame(action("active", id=TA, value=True), action("move", id=TA, xy=[4, 2]), steps=0),
        frame(),
        frame(action("move", id=TA, xy=[8, 4])),
        frame(),
        frame(),
    ]


def row(winner, pose, elapsed=0, duration=0):
    return winner, elapsed, duration, pose


def make_cases():
    cases = {}

    def add(name, frames, truth, *, scene="main", size=SMALL, host=None, **checks):
        cases[name] = ({"case_id": name, "scene": f"{scene}.mscene.ron", "extent": size, "frames": frames},
                       truth, {"host": host, **checks})

    add("VC-01_02_03-small", table_input(), TABLE, scene="projection", marker=True)
    add("VC-01_02_03-large", table_input(), TABLE, scene="projection", size=LARGE, marker=True)
    add("VC-04-stack", table_input(), TABLE, stack=True)
    resized = table_input()
    resized[3]["actions"] += (action("resize", extent=LARGE),)
    add("VC-03-resize", resized[:5], TABLE[:5], scene="projection", marker=True)
    add("VC-01-tie-ab", [frame(steps=0)], TABLE[:1], scene="tie-ab")
    add("VC-01-tie-ba", [frame(steps=0)], TABLE[:1], scene="tie-ba")
    add("VC-01-slot-reuse", [frame(steps=0), frame(action("delete", id=TB), action("spawn_reusing_slot", removed_id=TB, id=22, xy=[40, 20])),
                             frame(action("undo_delete", id=TB))],
        [row(B, START_B), row(A, START_A), row(B, START_B)], scene="reuse", slot_reuse=1)
    add("VC-01-base-and-pixel-perfect", [frame(steps=0), frame(action("active", id=BASE, value=False)),
                                        frame(action("active", id=BASE, value=True)),
                                        frame(action("pixel_perfect", id=BASE, value=True, reference_resolution=SMALL, assets_pixels_per_unit=45)),
                                        frame(action("pixel_perfect", id=BASE, value=False))],
        [TABLE[0], row(None, None), TABLE[0], row(None, BACK), TABLE[0]], scene="plain", diagnostics={3: ["base_pixel_perfect"]})
    hard = [(A, START_A), (B, START_B), (B, START_B), (B, START_B), (A, START_A), (A, START_A), (B, START_B),
            (B, START_B), (None, BACK), (None, BACK), (A, (4, 2, 4)), (A, (4, 2, 4)), (A, (8, 4, 4)), (A, (8, 4, 4)), (A, (8, 4, 4))]
    add("VC-02-hard-cut", table_input(), [row(winner, pose) for winner, pose in hard], scene="hard")
    add("VC-02-zero-and-two-steps", table_input()[:2] + [frame(steps=0), frame(steps=2)], TABLE[:2] + [TABLE[1], TABLE[3]])
    add("VC-02-source-lost", table_input()[:3] + [frame(action("active", id=TA, value=False))], TABLE[:4])
    add("VC-02-pause-step-stop", table_input()[:3] + [frame(action("session", value="pause"), steps=0),
        frame(action("session", value="step")), frame(action("session", value="stop"), steps=0)],
        TABLE[:3] + [TABLE[2], TABLE[3], row(None, BACK)], scene="plain")

    for label, rig, size in (("control", False, SMALL), ("driven", True, SMALL), ("driven-large", True, LARGE)):
        q = size[0] // 2 - 80
        points = [(q + dx, size[1] // 2) for dx in (0, 15, 21, 28)]
        add(f"VC-04-canvas-{label}", [frame(*click(xy), steps=int(i != 0)) for i, xy in enumerate(points)],
            [row(A, START_A) if rig else row(None, (0, 0, 4.5))] * 4, scene="main" if rig else "control",
            size=size, stack=True, q=True, events={i: [input_event("click", target)] for i, target in enumerate((107, 105, 103, 101))})
    capture = table_input()[:5]
    capture[2]["actions"] += (pointer("down", [250, 63]),)
    capture[4]["actions"] += (pointer("up", [250, 63]), *click([190, 90]), pointer("down", [190, 90]))
    add("VC-04-world-capture", capture + [frame(action("active", id=BASE, value=False))],
        TABLE[:5] + [row(None, None)], scene="world", events={4: [input_event("click", 111)], 5: [input_event("cancel", 111)]})
    add("VC-04-control-resize-cancel", [frame(pointer("down", [95, 90]), steps=0), frame(action("resize", extent=ZERO)),
        frame(action("resize", extent=LARGE), pointer("up", [95, 90]), *click([135, 120]))],
        [row(None, (0, 0, 4.5))] * 3, scene="control", stack=True, q=True,
        events={1: [input_event("cancel", 105)], 2: [input_event("click", 105)]})
    add("VC-04-control-order-mask", [frame(steps=0), frame(action("overlay_order", id=BASE, ids=[OB, OA])),
        frame(action("overlay_order", id=BASE, ids=[OA, OB]), action("overlay_mask", id=OB, value=0)),
        frame(action("overlay_mask", id=OB, value=4))],
        [row(None, (0, 0, 4.5))] * 4, scene="control", stack=True, reference_pixels=True,
        centers={1: (188, 137, 137, 255), 2: (188, 0, 188, 255)}, pass_overrides={1: [STACK[0], STACK[2], STACK[1], STACK[3]]})
    add("VC-04-world-owners", [frame(*click([160, 90]), steps=0),
        frame(action("camera_target", id=OB, value="auxiliary_presented"), *click([160, 90])),
        frame(action("camera_target", id=OB, value="auxiliary_unavailable"), *click([160, 90]))],
        TABLE[:1] * 3, scene="owners", events={0: [input_event("click", 123)], 1: [input_event("click", 121)], 2: [input_event("click", 121)]},
        owners={0: {"122": OB, "124": BASE, "126": BASE, "130": OA},
                1: {"124": BASE, "126": BASE, "130": OA}, 2: {"124": BASE, "126": BASE, "130": OA}})
    names = ("select_base", "preview_0", "preview_2", "preview_4", "priority_commit", "duration_drag", "undo", "redo",
             "escape", "save_reopen", "play_stop", "delete_reference", "undo", "roundtrip", "legacy", "prefab_copy")
    add("VC-05-editor", [frame(action("inspector", operation=name), steps=0) for name in names],
        None, scene="author", host="editor", author=names)
    add("VC-05-player", [frame(steps=0)], [row(B, START_B)], scene="author-saved", host="player", saved=True)
    return cases


def scene_text(name):
    entities = []

    def entity(id, label, xy=(0, 0), z=0, extra="", scale=(1.0, 1.0)):
        x, y = map(float, xy)
        entities.append(f'(stable_id: {id}, name: "{label}", tag: "", sibling_index: {len(entities)}, '
                        f'translation: ({x},{y},{float(z)}), rotation: (0.0,0.0,0.0,1.0), scale: ({scale[0]},{scale[1]},1.0), {extra})')

    def camera(half, clear="0.0,0.0,0.0,1.0"):
        return (f'camera: Some((projection: Orthographic, orthographic_size: {half}, clear_flags: SolidColor, '
                f'fov_y_degrees: 60.0, near: 0.1, far: 500.0, clear_color: ({clear}), active: true)),')

    def sprite(id, layer, color, size, xy=(0, 0), order=0):
        entity(id, f"Sprite{id}", xy, scale=size, extra=f'layer: {layer}, sprite: Some((color: {color}, light_mode: Unlit, order_in_layer: {order})),')

    def button(id, owner, width, color, mode="ScreenSpaceCamera", xy=(0, 0), layer=0, offset=-80.0):
        binding = "Unassigned" if owner is None else f"Entity({owner})"
        is_world = mode == "WorldSpace"
        extent = f"({width},{width if is_world else 40.0})"
        entity(id - 1, f"Canvas{id}", xy, extra=f'layer: {layer}, rect_transform: Some((size_delta: {extent})), '
               f'ui_canvas: Some((render_mode: {mode}, pixel_perfect: false, camera_binding: {binding}, '
               'scale_mode: ConstantPixelSize, world_pixels_per_unit: 1.0)),')
        white = "(1.0,1.0,1.0,1.0)"
        rect = 'size_delta: (0.0,0.0), anchor_min: (0.0,0.0), anchor_max: (1.0,1.0)' if is_world else f'size_delta: {extent}, anchored_position: ({offset},0.0)'
        entity(id, f"Button{id}", extra=f'parent_id: Some({id - 1}), layer: {layer}, rect_transform: Some(({rect})), ui_image: Some((color: {color})), '
               f'ui_button: Some((normal_color: {white}, hovered_color: {white}, pressed_color: {white}, focused_color: {white}, disabled_color: {white})),')

    overlay = name in ("main", "control", "owners")
    slots = (B, A) if name == "tie-ba" else (A, B)
    duration = 0 if name in ("hard", "reuse") else 4
    priority_b = 10 if name.startswith("tie-") else 11 if name == "reuse" else 0
    config = camera(4.5 if name == "control" else 2.0)
    overlays = f'[(camera: Entity({OA}), layer_mask: 2), (camera: Entity({OB}), layer_mask: 4)]' if overlay else "[]"
    config += f' camera_stack_2d: Some((base_layer_mask: 1, overlays: {overlays})),'
    if name != "control":
        bindings = "Unassigned, Unassigned" if name == "inspector" else f"Entity({slots[0]}), Entity({slots[1]})"
        config += f' virtual_camera_rig_2d: Some((enabled: true, cameras: ({bindings}), blend_ticks: {duration})),'
    entity(BASE, "Base", (0, 0) if name == "control" else BACK[:2], 10, config)
    if name != "control":
        for id in slots:
            follow = TA if id == A else TB
            half, priority = (4.0, 10) if id == A else (8.0, priority_b)
            entity(id, f"Virtual{id}", extra=f'virtual_camera_2d: Some((enabled: true, priority: {priority}, orthographic_size: {half})), '
                   f'camera_follow_2d: Some((target: Entity({follow}), offset: (0.0,0.0), dead_zone: (0.0,0.0), '
                   'damping: (0.0,0.0), snap_on_start: true, on_target_changed: Snap)),')
        entity(TA, "TargetA")
        entity(TB, "TargetB", (12, 6))
    if overlay:
        entity(OA, "OverlayA", z=10, extra=camera(4.5))
        entity(OB, "OverlayB", z=10, extra=camera(4.5, "1.0,0.0,1.0,1.0"))
        sprite(201, 0, "(0.0,0.0,1.0,1.0)", (3.0, 3.0) if name == "control" else (128.0, 128.0))
        sprite(202, 1, "(1.0,0.0,0.0,0.5)", (3.0, 3.0))
        sprite(203, 2, "(0.0,1.0,0.0,0.5)", (3.0, 3.0))
        sprite(204, 1, "(1.0,1.0,1.0,1.0)", (0.3, 0.3), (3, 1.5), 1)
    if name in ("main", "control"):
        button(101, BASE, 64.0, "(1.0,0.0,0.0,1.0)")
        button(103, OA, 48.0, "(1.0,1.0,0.0,1.0)")
        button(105, OB, 36.0, "(0.0,1.0,1.0,1.0)")
        button(107, None, 24.0, "(1.0,1.0,1.0,1.0)", "ScreenSpaceOverlay")
        if name == "main":
            button(109, A, 64.0, "(1.0,0.0,1.0,1.0)")
    if name == "projection":
        sprite(205, 0, "(1.0,0.0,1.0,1.0)", (0.3, 0.3), (8, 3))
    if name in ("inspector", "inspector-baseline"):
        for index, (x, y, _) in enumerate((START_A, MID, START_B)):
            sprite(205 + index, 0, "(1.0,0.0,1.0,1.0)", (0.3, 0.3), (x, y))
    if name == "world":
        button(111, BASE, 0.5, "(1.0,1.0,1.0,1.0)", "WorldSpace", (8, 3))
    if name == "owners":
        button(121, OA, 40.0, "(1.0,1.0,0.0,1.0)", offset=0.0)
        button(123, OB, 1.0, "(0.0,1.0,1.0,1.0)", "WorldSpace", layer=2)
        button(125, BASE, 1.0, "(1.0,0.0,0.0,1.0)", "WorldSpace", (4, 2))
        button(127, None, 1.0, "(1.0,1.0,1.0,1.0)", "WorldSpace", (-4, 2))
        button(129, OA, 1.0, "(1.0,0.0,1.0,1.0)", "WorldSpace", layer=5)
        button(131, OA, 1.0, "(0.0,0.0,1.0,1.0)", "WorldSpace", layer=1)
    return f'(schema_version: 55, name: "Virtual Camera 2D {name}", entities: [\n    ' + ",\n    ".join(entities) + ",\n])\n"

AUTHOR = [
    {"selected_id": BASE, "slots": [A, B], "blend_ticks": 4, "priorities": [10, 0], "undo": 0, "dirty": False},
    {"preview": list(START_A), "undo": 0, "dirty": False},
    {"preview": list(MID), "undo": 0, "dirty": False},
    {"preview": list(START_B), "undo": 0, "dirty": False},
    {"priorities": [10, 11], "blend_ticks": 4, "undo": 1, "dirty": True},
    {"blend_ticks": 6, "undo": 2, "dirty": True},
    {"blend_ticks": 4, "preview_step": 4, "preview": list(START_B), "undo": 1, "redo": 1},
    {"blend_ticks": 6, "preview_step": 4, "preview": [8, 4, 20 / 3], "undo": 2, "redo": 0},
    {"blend_ticks": 6, "undo": 2, "redo": 0},
    {"slots": [A, B], "priorities": [10, 11], "blend_ticks": 6, "dirty": False},
    {"slots": [A, B], "priorities": [10, 11], "blend_ticks": 6, "playing": False, "preview_closed": True},
    {"bindings": [{"kind": "entity", "id": A}, {"kind": "missing", "id": B}]},
    {"bindings": [{"kind": "entity", "id": A}, {"kind": "entity", "id": B}], "priorities": [10, 11]},
    {"ron": {"slots": [A, B], "priorities": [10, 11], "blend_ticks": 6},
     "binary": {"slots": [A, B], "priorities": [10, 11], "blend_ticks": 6}, "session_fields_serialized": False},
    {"legacy_source_version": 52, "legacy_has_rig": False, "legacy_has_virtual_camera": False, "legacy_pose": list(BACK)},
    {},
]


def stage(root):
    cases = make_cases()
    root.mkdir()
    for name, (scenario, truth, checks) in cases.items():
        write(root / f"{name}.json", scenario)
        if not checks.get("saved"):
            scene = root / scenario["scene"]
            scene.write_bytes(scene_text(scene.name.split(".")[0]).encode())
        need(truth is None or len(truth) == len(scenario["frames"]), f"{name}: truth/replay lengths differ")
    return cases


def extent_at(scenario):
    extent = scenario["extent"]
    for sample in scenario["frames"]:
        for event in sample["actions"]:
            if event["kind"] == "resize":
                extent = event["extent"]
        yield extent


def vector(actual, expected, tolerance, label):
    need(isinstance(actual, list) and len(actual) == len(expected) and all(
        type(value) in (int, float) and math.isfinite(value) and abs(value - ref) <= tolerance for value, ref in zip(actual, expected)),
        f"{label}: got {actual!r}, expected {expected!r} ± {tolerance}")


def exact(actual, expected, label):
    need(type(actual) is type(expected) and actual == expected, f"{label}: got {actual!r}, expected {expected!r}")
    if isinstance(expected, dict):
        for key, value in expected.items():
            exact(actual[key], value, f"{label}.{key}")
    if isinstance(expected, (tuple, list)):
        for i, (value, ref) in enumerate(zip(actual, expected)):
            exact(value, ref, f"{label}[{i}]")


def projection(extent, pose):
    w, h = extent
    x, y, half = pose
    scale = h / (2 * half)
    return w / 2 + (8 - x) * scale, h / 2 - (3 - y) * scale


def pixel(image, xy, rgba, label, tolerance=0):
    actual = image.getpixel(xy)
    vector(list(actual[:3]), rgba[:3], tolerance, f"{label} pixel {xy}")
    exact(actual[3], rgba[3], f"{label} alpha {xy}")


def compare_author(actual, expected, label):
    for key, value in expected.items():
        field = f"{label}.{key}"
        if key in ("preview", "legacy_pose"):
            vector(actual[key], value, 1e-5, field)
        else:
            exact(actual[key], value, field)


def verify(case, host, scenario_file, directory):
    from PIL import Image

    scenario, truth, checks = case
    label = f'{host}/{scenario["case_id"]}'
    receipt = json.loads((directory / "frames.json").read_bytes())
    for key, expected in {"case_id": scenario["case_id"], "host": host, "scenario_sha256": digest(scenario_file),
                          "scene_sha256": digest(scenario_file.parent / scenario["scene"])}.items():
        exact(receipt[key], expected, f"{label}.{key}")
    samples = receipt["frames"]
    need(isinstance(samples, list), f"{label}: frames must be a JSON array")
    exact(len(samples), len(scenario["frames"]), f"{label} frame count")
    captures = {}
    initial_author = None
    for i, (sample, stimulus, extent) in enumerate(zip(samples, scenario["frames"], extent_at(scenario))):
        here = f"{label}/F{i}"
        exact(sample["frame"], i, f"{here} number")
        exact(sample["fixed_steps"], stimulus["fixed_steps"], f"{here} fixed steps")
        exact(sample["extent"], list(extent), f"{here} extent")
        if truth is None:
            author = sample["author"]
            exact(author["operation"], checks["author"][i], f"{here} Inspector operation")
            compare_author(author, AUTHOR[i], here)
            author_sha = author["author_scene_sha256"]
            need(re.fullmatch(r"[a-f0-9]{64}", author_sha), f"{here} invalid author scene digest")
            if i == 0:
                initial_author = author_sha
            if i <= 3:
                exact(author_sha, initial_author, f"{here} preview preserves scene")
            if i == 8:
                exact(author_sha, samples[7]["author"]["author_scene_sha256"], f"{here} Esc preserves scene")
            if i == 10:
                for key in ("author_scene_sha256", "undo"):
                    exact(author[key], samples[9]["author"][key], f"{here} Stop restores {key}")
            if checks["author"][i] == "prefab_copy":
                allocated = {BASE, A, B, TA, TB}
                for operation in ("prefab", "copy"):
                    remap = author[operation]
                    ids = remap["virtual_ids"] + remap["target_ids"]
                    need(len(ids) == len(set(ids)) == 4 and not allocated.intersection(ids) and
                         all(type(id) is int and id > 0 for id in ids), f"{here} {operation} must allocate four fresh stable IDs")
                    allocated.update(ids)
                    exact(remap["slots"], remap["virtual_ids"], f"{here} {operation} bound slots")
                    exact(remap["follow_targets"], remap["target_ids"], f"{here} {operation} bound targets")
        else:
            winner, elapsed, duration, pose = truth[i]
            for key, expected in {"base_id": BASE if pose else None, "winner_id": winner, "elapsed_ticks": elapsed,
                                  "duration_ticks": duration, "input_events": checks.get("events", {}).get(i, [])}.items():
                exact(sample[key], expected, f"{here}.{key}")
            if pose:
                vector(sample["world_xyz"], (*pose[:2], 10), 1e-5, f"{here} world XYZ")
                vector(sample["rotation"], ROTATION, 1e-5, f"{here} Base rotation")
                vector([sample["ortho_half_height"]], [pose[2]], 1e-5, f"{here} half height")
            else:
                for key in ("world_xyz", "rotation", "ortho_half_height"):
                    exact(sample[key], None, f"{here}.{key}")
                exact(sample["probes_px"], {"world_8_3": None}, f"{here} projection without a Base")
            if i in checks.get("owners", {}):
                exact(sample["canvas_owners"], checks["owners"][i], f"{here} WorldSpace Canvas owners")
            if i == checks.get("slot_reuse"):
                slot = sample["slot_reuse"]
                exact(slot["removed_id"], TB, f"{here} removed record")
                exact(slot["replacement_id"], 22, f"{here} replacement record")
                exact(slot["replacement_index"], slot["removed_index"], f"{here} ECS index")
                need(type(slot["removed_generation"]) is int and type(slot["replacement_generation"]) is int and
                     slot["replacement_generation"] != slot["removed_generation"], f"{here} ECS generation must change")
            if i in checks.get("diagnostics", {}):
                exact(sample["diagnostics"], checks["diagnostics"][i], f"{here} camera diagnostics")
            if checks.get("stack"):
                expected_passes = checks.get("pass_overrides", {}).get(i, STACK) if all(extent) else []
                exact(sample["passes"], expected_passes, f"{here} color passes")
        if not all(extent):
            exact(sample["capture"], None, f"{here} zero-extent capture")
            continue
        capture = directory / f"frame-{i:03d}.png"
        exact(sample["capture"], capture.name, f"{here} capture name")
        with Image.open(capture) as image:
            need(image.format == "PNG" and image.mode == "RGBA" and image.size == tuple(extent),
                 f"{here} expected PNG RGBA {tuple(extent)}, got {image.format} {image.mode} {image.size}")
            if checks.get("stack"):
                w, h = extent
                pixel(image, (w // 2, h // 2), checks.get("centers", {}).get(i, CENTER), here, 1)
            if checks.get("reference_pixels"):
                pixel(image, (4, 4), (0, 0, 0, 255), here)
                pixel(image, (220, 60), (255, 255, 255, 255), here)
            if checks.get("q"):
                q = w // 2 - 80
                for dx, color in zip((0, 15, 21, 28), ((255, 255, 255, 255), (0, 255, 255, 255), (255, 255, 0, 255), (255, 0, 0, 255))):
                    pixel(image, (q + dx, h // 2), color, here, 1)
            if checks.get("marker") and i in (3, 4):
                xy = projection(extent, pose)
                vector(sample["probes_px"]["world_8_3"], xy, 0.5, f"{here} projected marker")
                pixel(image, tuple(map(round, xy)), MAGENTA, here, 1)
                # The 0.3-world-unit square must actually be centered on the projected marker.
                cx, cy = map(round, xy)
                patch = image.crop((cx - 5, cy - 5, cx + 6, cy + 6))
                points = [(x + cx - 5, y + cy - 5) for y in range(11) for x in range(11)
                          if patch.getpixel((x, y)) == MAGENTA]
                need(bool(points), f"{here} no magenta world marker")
                center = [(min(axis) + max(axis) + 1) / 2 for axis in zip(*points)]
                vector(center, xy, 0.5, f"{here} rendered marker center")
        captures[i] = {"file": capture.name, "sha256": digest(capture)}
    return receipt, captures


def reconcile(editor, player, locations, case_name):
    from PIL import Image, ImageChops

    deltas = {}
    for i, (left, right) in enumerate(zip(editor["frames"], player["frames"])):
        label = f"{case_name}/F{i} Editor ↔ Player"
        for key in ("base_id", "winner_id", "elapsed_ticks", "duration_ticks", "extent", "passes", "input_events", "canvas_owners"):
            if key != "canvas_owners" or key in left or key in right:
                exact(left[key], right[key], f"{label}.{key}")
        if left["world_xyz"] is not None:
            for key in ("world_xyz", "rotation"):
                vector(left[key], right[key], 1e-5, f"{label}.{key}")
            vector([left["ortho_half_height"]], [right["ortho_half_height"]], 1e-5, f"{label} half height")
        exact(set(left["probes_px"]), set(right["probes_px"]), f"{label} probe IDs")
        for key in left["probes_px"]:
            a, b = left["probes_px"][key], right["probes_px"][key]
            if a is None or b is None:
                exact(a, b, f"{label}.{key}")
            else:
                vector(a, b, 0.5, f"{label}.{key}")
        if left["capture"] is not None:
            with Image.open(locations["editor"] / left["capture"]) as a, Image.open(locations["player"] / right["capture"]) as b:
                delta = ImageChops.difference(a, b)
                deltas[i] = {"max_rgb": max(high for _, high in delta.getextrema()[:3]), "max_alpha": delta.getextrema()[3][1]}
    return deltas


def candidate_identity(manifest, binaries):
    doc = json.loads(manifest.read_bytes())
    need(type(doc["build_exit"]) is int and doc["build_exit"] == 0 and doc["profile"] == "release"
         and doc["target"] == "x86_64-pc-windows-msvc" and doc["source"] == doc["source_after"], "candidate build/configuration/source differs")
    commit = doc["source"]["commit"]
    need(re.fullmatch(r"[a-f0-9]{40}", commit), "candidate source requires a full Git SHA")
    tracked = ("crates", "assets", ".cargo", "Cargo.toml", "Cargo.lock", "third_party", "scripts/verify-virtual-camera-2d.py")
    need(subprocess.run(["git", "diff", "--quiet", commit, "--", *tracked], cwd=ROOT, timeout=30).returncode == 0,
         "candidate source or fixture inputs differ from this worktree")
    need(not subprocess.check_output(["git", "ls-files", "--others", "--exclude-standard", "--", *tracked], cwd=ROOT, timeout=30),
         "candidate worktree has untracked build or fixture inputs")
    hashes = {host: digest(path) for host, path in binaries.items()}
    for host, sha in hashes.items():
        exact(sha, doc["artifacts"][f"me-{host}"]["sha256"], f"candidate {host} SHA-256")
    need(binaries["editor"] != binaries["player"] and hashes["editor"] != hashes["player"], "candidate must contain two distinct hosts")
    return {"commit": commit, "profile": doc["profile"], "target": doc["target"], "manifest_sha256": digest(manifest),
            "build_argv": doc.get("build_argv"), "binaries": {host: {"path": str(binaries[host]), "sha256": sha} for host, sha in hashes.items()}}


def fixture_digests(root):
    return {file.name: digest(file) for file in sorted(root.iterdir()) if file.is_file()}


def run_replay(args, root, cases, report):
    binaries = {host: getattr(args, host).resolve(strict=True) for host in ("editor", "player")}
    if args.local_replay:
        identity_key = "local_binaries"

        def identity():
            identities = {host: {"path": str(path), "sha256": digest(path)} for host, path in binaries.items()}
            need(identities["editor"]["sha256"] != identities["player"]["sha256"], "local replay requires two distinct hosts")
            return identities
    else:
        identity_key = "candidate"
        manifest = (args.candidate or binaries["editor"].with_name("candidate.json")).resolve(strict=True)

        def identity():
            return candidate_identity(manifest, binaries)

    report[identity_key] = identity()
    fixtures = root / "fixtures"
    for name, case in cases.items():
        if args.case and name not in args.case:
            continue
        checks = case[2]
        scenario = fixtures / f"{name}.json"
        entry = report["cases"][name] = {"hosts": {}}
        results, locations = {}, {}
        for host, binary in binaries.items():
            if checks["host"] is not None and checks["host"] != host:
                continue
            destination = root / name / host
            destination.mkdir(parents=True)
            locations[host] = destination
            argv = [str(binary)] + (["--nographics"] if host == "editor" else []) + ["--verify-virtual-camera-2d", str(scenario), str(destination)]
            result = entry["hosts"][host] = {"argv": argv, "cwd": str(ROOT), "exit_code": None}
            try:
                if checks.get("saved"):
                    exact(digest(fixtures / "author-saved.mscene.ron"), report["author_saved_sha256"], "Player author snapshot SHA-256")
                with (destination / "run.log").open("wb") as log:
                    result["exit_code"] = subprocess.run(argv, cwd=ROOT, stdout=log, stderr=subprocess.STDOUT, timeout=180,
                                                         creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0),
                                                         env=dict(os.environ, NO_COLOR="1")).returncode
                exact(result["exit_code"], 0, f"{name}/{host} subprocess exit")
                results[host], result["captures"] = verify(case, host, scenario, destination)
                result["frames_sha256"] = digest(destination / "frames.json")
                if checks.get("author"):
                    published = results[host]["saved_scene_sha256"]
                    saved = destination / "author-saved.mscene.ron"
                    exact(digest(saved), published, "Editor author snapshot SHA-256")
                    (fixtures / saved.name).write_bytes(saved.read_bytes())
                    report["author_saved_sha256"] = published
                result["status"] = "passed"
            except (OSError, ValueError, TypeError, KeyError, IndexError, subprocess.SubprocessError) as error:
                result.update(status="failed", error=str(error))
                report["failures"].append(f"{name}/{host}: {error}")
        if set(results) == {"editor", "player"}:
            try:
                entry["image_deltas"] = reconcile(results["editor"], results["player"], locations, name)
            except (OSError, ValueError, TypeError, KeyError, IndexError) as error:
                report["failures"].append(f"{name}/parity: {error}")
    exact(identity(), report[identity_key], "binary identity after replay")
    inputs = fixture_digests(fixtures)
    inputs.pop("author-saved.mscene.ron", None)
    exact(inputs, report["fixtures"], "fixture hashes after replay")


def preflight(root, cases):
    fixtures = root / "fixtures"
    repeated = stage(root / "repeat")
    exact(set(cases), set(repeated), "fixture cases")
    exact(fixture_digests(fixtures), fixture_digests(root / "repeat"), "fixture determinism")
    exact([i for i, sample in enumerate(table_input()) if not sample["fixed_steps"]], [0, 10], "§4 zero-step indices")
    for extent, expected in ((SMALL, [190, 90]), (LARGE, [240, 120])):
        for index in (3, 4):
            vector(list(projection(extent, TABLE[index][3])), expected, 0, f"F{index} projection checkpoint")
    for name, (scenario, truth, checks) in cases.items():
        on_disk = json.loads((fixtures / f"{name}.json").read_bytes())
        exact(on_disk, json.loads(json.dumps(scenario)), f"{name} serialized stimulus")
        need(all(type(sample["fixed_steps"]) is int and sample["fixed_steps"] >= 0 for sample in on_disk["frames"]), f"{name} invalid step counts")
        if not checks.get("saved"):
            ron = (fixtures / scenario["scene"]).read_text(encoding="utf-8")
            ids = re.findall(r"stable_id: ([0-9]+)", ron)
            need(len(ids) == len(set(ids)) and str(BASE) in ids, f"{name} invalid scene stable IDs")
            need(set(re.findall(r"Entity\(([0-9]+)\)", ron)) <= set(ids), f"{name} broken scene binding")
        if truth is None:
            exact(len(AUTHOR), len(scenario["frames"]), "Inspector checkpoint count")


def inspector_replay(editor, root, report):
    from PIL import Image

    name = "VC-05-inspector"
    scenario = {"case_id": name, "scene": "inspector.mscene.ron", "extent": SMALL, "frames": []}
    checks = []

    def add(operation, *, steps=0, events=(), **expected):
        scenario["frames"].append(frame(*events, action("inspector", operation=operation), steps=steps))
        checks.append(expected)

    def focused(control):
        return f"Virtual2D_{control}"

    fallback = "Base fallback · No eligible virtual camera"
    add("select_base", slots=[None, None], undo=0, status=fallback)
    # Camera and Camera Stack may place the rig below the initial Inspector clip.
    # Scroll through the real input path before requiring the entire diagnostic group.
    add("reveal:Issue1", slots=[None, None], undo=0, status=fallback,
        fallback_layout=(1, "Unassigned", "Unassigned"), same_scene=True)
    add("click:Fold", focus=focused("Fold"))
    add("key:enter", focus=focused("Fold"))
    add("key:tab", focus=focused("RigEnabled"))
    add("key:tab", focus=focused("Slot0"))
    add("key:tab", focus=focused("Slot1"))  # Empty Clear is skipped.
    add("key:backtab", focus=focused("Slot0"))
    add("key:enter", focus=focused("Search"))
    add("text:#10", focus=focused("Search"), search_result="Pick10")
    add("key:tab", focus=focused("Pick10"))
    add("key:enter", focus=focused("Slot0"), slots=[A, None], undo=1)
    add("click:Slot1", focus=focused("Search"))
    add("text:Virtual10", search_result="Pick10")
    add("click:Pick10", focus=focused("Slot1"), slots=[A, A], undo=2, issue="Duplicate · Counted once")
    add("click:Clear0", focus=focused("Slot0"), slots=[None, A], undo=3)
    add("click:Clear1", focus=focused("Slot1"), slots=[None, None], undo=4)
    add("click:Slot0", focus=focused("Search"))
    add("text:#20", search_result="Pick20")
    add("key:esc", focus=focused("Slot0"), slots=[None, None], undo=4, same_scene=True)
    for slot, stable_id in enumerate((A, B)):
        add(f"click:Slot{slot}", focus=focused("Search"))
        add(f"text:#{stable_id}", search_result=f"Pick{stable_id}")
        add(f"click:Pick{stable_id}", focus=focused(f"Slot{slot}"), undo=5 + slot)
    preview_entry = len(checks) - 1
    add("click:Preview", focus=focused("From"), preview=START_A, preview_step=0, full=True, same_scene=True)
    add("key:tab", focus=focused("To"))
    add("key:tab", focus=focused("Tick"))  # Step zero skips Previous.
    add("key:right", focus=focused("Tick"), preview_step=1)
    add("key:right", focus=focused("Tick"), preview=MID, preview_step=2, full=True)
    add("key:end", focus=focused("Tick"), preview=START_B, preview_step=4, full=True)
    add("key:home", focus=focused("Tick"), preview=START_A, preview_step=0, full=True)
    add("key:esc", focus=focused("Preview"), preview_closed=True, same_scene=True)
    preview_exit = len(checks) - 1
    add("select_b")
    add("click:Fold", focus=focused("Fold"))
    add("key:enter", focus=focused("Fold"))
    add("key:tab", focus=focused("CameraEnabled"))
    add("key:tab", focus=focused("Priority"))
    add("key:tab", focus=focused("Size"))
    add("key:backtab", focus=focused("Priority"))
    add("key:enter", focus=focused("Priority"))
    add("text:11", same_scene=True)
    add("key:enter", priorities=[10, 11], undo=7)
    add("select_rig", status="Edit destination · Virtual20 (#20)")
    add("click:Preview", focus=focused("From"), full=True)
    add("click:Tick", focus=focused("Tick"))
    add("key:right", preview_step=1)
    add("key:right", preview=MID, preview_step=2)
    add("undo", priorities=[10, 0], undo=6, redo=1, preview=MID, preview_step=2, status="Edit destination · Virtual10 (#10)")
    add("redo", priorities=[10, 11], undo=7, redo=0, preview=MID, preview_step=2, status="Edit destination · Virtual20 (#20)")
    add("drag_duration_8", focus=focused("Duration"), blend_ticks=8, undo=8, preview=(3, 1.5, 5), preview_step=2)
    add("undo", blend_ticks=4, undo=7, redo=1, preview=MID, preview_step=2)
    add("redo", blend_ticks=8, undo=8, redo=0, preview=(3, 1.5, 5), preview_step=2)
    add("undo", blend_ticks=4, undo=7, redo=1, preview=MID, preview_step=2)
    add("drag_duration_cancel", focus=focused("Duration"), blend_ticks=4, undo=7, redo=1, preview=MID, preview_step=2, same_scene=True)
    add("click:Tick", focus=focused("Tick"))
    add("delete_reference", focus=focused("To"), preview=None, preview_step=2, issue="Missing reference", undo=8)
    add("undo", focus=focused("To"), slots=[A, B], preview=MID, preview_step=2, undo=7)
    add("redo", preview=None, issue="Missing reference", undo=8)
    add("undo", preview=MID, preview_step=2, undo=7)
    add("click:Duration")
    add("text:100", focus=focused("Duration"), duration_label="100", same_scene=True)
    entry = len(checks) - 1
    add("play", steps=1, focus=focused("Fold"), readonly="Read only · Play", playing=True, paused=False, blend_ticks=4, undo=7, runtime_undo=0, preview_closed=True)
    add("observe", steps=1, events=(action("priority", id=A, value=12),), readonly="Read only · Play", status="Virtual10 (#10) · 0/4 ticks")
    add("disabled:Clear0", readonly="Read only · Play", slots=[A, B], undo=7, runtime_undo=0, same_scene=True)
    add("pause", readonly="Read only · Paused", paused=True, status="Virtual10 (#10) · 0/4 ticks")
    add("disabled:Duration", readonly="Read only · Paused", blend_ticks=4, undo=7, runtime_undo=0, same_scene=True)
    add("step", steps=1, readonly="Read only · Paused", paused=True, status="Virtual10 (#10) · 1/4 ticks")
    add("stop", playing=False, paused=False, preview_closed=True, restored=entry)
    add("narrow", narrow=True)
    add("click:Preview", focus=focused("From"), preview=START_A, preview_step=0, full=True, narrow=True)
    add("click:Duration")
    add("text:0")
    add("key:enter", blend_ticks=0, preview=START_B, preview_step=0, hard_cut=True)
    add("click:To")
    add("click:Endpoint10", focus=focused("To"), preview=BACK, preview_step=0, hard_cut=True)
    add("delete_reference", slots=[A, B], issue="Missing reference")
    add("spawn_same_name", slots=[A, B], replacement_id=220, issue="Missing reference")
    add("observe", events=(action("active", id=A, value=False),), slots=[A, B], status=fallback, preview=None,
        fallback_layout=(2, "Candidate or ancestor inactive", "Missing reference"))
    add("click:Clear0", focus=focused("Slot0"), slots=[None, B])
    add("click:Clear1", focus=focused("Slot1"), slots=[None, None], status=fallback,
        fallback_layout=(2, "Unassigned", "Unassigned"))

    stimulus = root / f"{name}.json"
    write(stimulus, scenario)
    fixture = root / scenario["scene"]
    fixture.write_bytes(scene_text("inspector").encode())
    output = root / "editor"
    editor = editor.resolve(strict=True)
    report.update(editor_sha256=digest(editor), scenario_sha256=digest(stimulus), fixture_sha256=digest(fixture))
    completed = subprocess.run([str(editor), "--nographics", "--verify-virtual-camera-2d", str(stimulus), str(output)],
                               stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    (root / "editor.log").write_bytes(completed.stdout)
    report["host_exit_code"] = completed.returncode
    exact(completed.returncode, 0, "VC-05 Inspector host exit")
    receipt = output / "frames.json"
    data = json.loads(receipt.read_bytes())
    exact(data["scenario_sha256"], report["scenario_sha256"], "Inspector scenario identity")
    exact(data["scene_sha256"], report["fixture_sha256"], "Inspector fixture identity")
    samples = data["frames"]
    report.update(frames=len(samples), frames_sha256=digest(receipt))
    exact(len(samples), len(checks), "Inspector checkpoint count")
    photos = {}

    def visible(inner, outer):
        x, y, w, h = inner
        bx, by, bw, bh = outer
        return bx - 0.01 <= x and by - 0.01 <= y and x + w <= bx + bw + 0.01 and y + h <= by + bh + 0.01

    def status_lines(controls):
        continuation = sorted((n for n in controls if n.startswith("Status::line_")), key=lambda n: int(n.rsplit("_", 1)[1]))
        return [controls[n] for n in ("Status", *continuation)]

    for i, (sample, expected) in enumerate(zip(samples, checks)):
        author = sample["author"]
        ui, op = author["ui"], author["operation"]
        controls = ui["controls"]
        here = f"F{i:02d} {op}"
        exact(op, scenario["frames"][i]["actions"][-1]["operation"], here)
        exact(sample["fixed_steps"], scenario["frames"][i]["fixed_steps"], f"{here} fixed steps")
        exact(sample["input_events"], [], f"{here} Game input events")
        if preview_entry < i <= preview_exit:
            before = samples[preview_entry]["author"]
            for field in ("author_scene_sha256", "undo", "redo", "dirty"):
                exact(author[field], before[field], f"{here} preview preserves {field}")
            exact(ui["game_input"], before["ui"]["game_input"], f"{here} preview preserves Game input state")
        for key, value in expected.items():
            if key == "preview" and value is not None:
                vector(author[key], value, 0.0001, f"{here} preview")
            elif key == "status":
                lines = status_lines(controls)
                exact(" ".join(line["text"] for line in lines), value, f"{here} status")
                if "readonly" in expected:
                    need(all(visible(line["rect"], ui["body"]) for line in lines), f"{here} clipped status")
            elif key == "fallback_layout":
                count, *issues = value
                lines = status_lines(controls)
                exact(len(lines), count, f"{here} fallback line count")
                x, y, width, height = ui["body"]
                if count > 1:
                    exact(width, 200.0, f"{here} Inspector width")
                else:
                    need(width > 200, f"{here} expected a wide Inspector")
                content = [x + 8, y, width - 16, height]
                bottom = y
                for line in lines:
                    rect = line["rect"]
                    need(visible(rect, content) and rect[1] >= bottom, f"{here} clipped or overlapping status line {line}")
                    need(line["text_width"] <= rect[2], f"{here} truncated status line {line}")
                    bottom = rect[1] + rect[3]
                for slot, issue in enumerate(issues):
                    control = controls[f"Issue{slot}"]
                    exact(control["text"], issue, f"{here} Slot {slot + 1} diagnosis")
                    need(visible(control["rect"], content), f"{here} clipped Slot {slot + 1} diagnosis")
            elif key in ("readonly", "issue", "duration_label"):
                control = controls[{"readonly": "ReadOnly", "issue": "Issue1", "duration_label": "Duration"}[key]]
                exact(control["text"], value, f"{here} {key}")
                if key == "duration_label":
                    caption = controls["Duration::Row::lbl"]
                    exact(caption["text"], "Blend Ticks", f"{here} duration caption")
                    x, _, width, _ = caption["rect"]
                    need(visible(caption["rect"], ui["body"]) and caption["text_width"] <= width and x + width <= control["rect"][0], f"{here} clipped or overlapping duration caption")
                if key == "readonly" or "readonly" in expected:
                    need(visible(control["rect"], ui["body"]), f"{here} clipped {key}")
            elif key == "focus":
                exact(ui["focus"], value, f"{here} focus")
                need(visible(controls[value.removeprefix("Virtual2D_")]["rect"], ui["body"]), f"{here} clipped focus")
            elif key == "search_result":
                exact(sorted(n for n in controls if re.fullmatch(r"Pick\d+", n)), [value], f"{here} search results")
            elif key in ("same_scene", "restored"):
                before = samples[i - 1 if key == "same_scene" else value]["author"]
                for field in ("author_scene_sha256", "undo", "redo", "dirty"):
                    exact(author[field], before[field], f"{here} {field}")
                exact(ui["game_input"], before["ui"]["game_input"], f"{here} Game input state")
            elif key == "narrow":
                need(abs(ui["body"][2] - 200) <= 1, f"{here} narrow Inspector width {ui['body'][2]}")
                for slot, stable_id in enumerate((A, B)):
                    exact(controls[f"StableId{slot}"]["text"], f"#{stable_id}", f"{here} narrow ID")
                    for control in (f"Slot{slot}", f"Clear{slot}"):
                        need(min(controls[control]["rect"][2:]) >= 24, f"{here} narrow action size {control}")
            elif key == "hard_cut":
                exact(controls["Tick"]["text"], "0/0 · Hard cut", f"{here} hard cut label")
                need(not any(controls[n]["enabled"] for n in ("Tick", "Previous", "Next")), f"{here} hard cut controls")
            elif key == "full":
                viewport = controls["PreviewView"]["rect"]
                readout = ("Readout", "ReadoutY", "ReadoutHalf") if expected.get("narrow") else ("Readout",)
                for control in ("From", *readout, "PreviewView"):
                    need(visible(controls[control]["rect"], ui["body"]), f"{here} clipped {control}")
                px, py, half = author["preview"]
                labels = (f"World X {px:.4f}", f"World Y {py:.4f}", f"Half Height {half:.4f}")
                expected_labels = list(labels) if len(readout) == 3 else [" / ".join(labels)]
                exact([controls[n]["text"] for n in readout], expected_labels, f"{here} readout")
                exact(ui["painted_preview"], viewport, f"{here} painted viewport")
                exact(ui["preview_clip"], None, f"{here} viewport clip")
                x, y, width, height = viewport
                need(abs(height - width * 9 / 16) <= 1, f"{here} viewport aspect")
                tick = author["preview_step"]
                exact(controls["Previous"]["enabled"], tick > 0, f"{here} Previous")
                exact(controls["Next"]["enabled"], tick < author["blend_ticks"], f"{here} Next")
                with Image.open(output / author["inspector_capture"]) as png:
                    if author["preview"] in (list(START_A), list(MID), list(START_B)):
                        cx, cy = round(x + width / 2), round(y + height / 2)
                        need(any(png.getpixel((px, py)) == MAGENTA for px in range(cx - 2, cx + 3) for py in range(cy - 2, cy + 3)),
                             f"{here} missing projected center marker")
            else:
                exact(author[key], value, f"{here} {key}")
        if "readonly" in expected:
            need(not any(controls[n]["enabled"] for n in ("RigEnabled", "Slot0", "Slot1", "Clear0", "Clear1", "Duration")), f"{here} author controls enabled")
            need("Preview" not in controls, f"{here} Preview visible during Play")
        if op.startswith("disabled:"):
            exact(author["attempted_hit"], focused(op.split(":", 1)[1]), f"{here} attempted click target")
        photos[author["inspector_capture"]] = digest(output / author["inspector_capture"])
    exact(digest(editor), report["editor_sha256"], "Inspector binary identity after replay")
    report["captures"] = photos


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--editor", type=Path)
    parser.add_argument("--player", type=Path)
    parser.add_argument("--candidate", type=Path, help="candidate.json, default beside Editor")
    parser.add_argument("--output", type=Path, default=OUTPUT)
    parser.add_argument("--case", action="append", choices=make_cases(), help="run a named case; repeat to select multiple cases")
    modes = parser.add_mutually_exclusive_group()
    modes.add_argument("--preflight", action="store_true", help="stage and validate fixtures without launching either host")
    modes.add_argument("--check-receipt", nargs=3, metavar=("HOST", "SCENARIO", "DIRECTORY"), help="check one recorded scenario offline")
    modes.add_argument("--local-replay", action="store_true", help="run local hosts and record hashes without frozen Release provenance")
    modes.add_argument("--inspector-only", action="store_true", help="run the VC-05 Inspector input and capture checkpoints with one Editor")
    args = parser.parse_args()
    if args.local_replay and args.candidate:
        parser.error("--local-replay cannot be combined with --candidate")
    if args.case and (args.preflight or args.check_receipt or args.inspector_only):
        parser.error("--case applies to the Editor/Player matrix")
    if args.case and "VC-05-player" in args.case and "VC-05-editor" not in args.case:
        args.case.append("VC-05-editor")  # Player consumes the snapshot produced by Editor in this run.
    if args.check_receipt:
        host, scenario_arg, directory = args.check_receipt
        scenario = Path(scenario_arg)
        try:
            need(host in ("editor", "player"), "expected editor or player host")
            case = make_cases()[scenario.stem]
            need(case[2]["host"] in (None, host), "scenario belongs to a different host")
            exact(json.loads(scenario.read_bytes()), json.loads(json.dumps(case[0])), "recorded scenario input")
            verify(case, host, scenario, Path(directory))
        except (OSError, ValueError, TypeError, KeyError, IndexError) as error:
            print(error, file=sys.stderr)
            return 1
        print(f"Offline receipt passed  {directory}")
        return 0
    if args.inspector_only and (not args.editor or args.candidate or args.player):
        parser.error("--inspector-only requires only --editor")
    if not args.preflight and not args.inspector_only and not (args.editor and args.player):
        parser.error("provide both --editor and --player or use --preflight")
    root = args.output.resolve() / f"run-{uuid4().hex[:12]}"
    root.mkdir(parents=True)
    mode = "inspector" if args.inspector_only else "preflight" if args.preflight else "local-replay" if args.local_replay else "candidate"
    report = {"mode": mode, "driver_sha256": digest(Path(__file__)), "cases": {}, "failures": []}
    try:
        if args.inspector_only:
            inspector_replay(args.editor, root, report)
        else:
            cases = stage(root / "fixtures")
            report["fixtures"] = fixture_digests(root / "fixtures")
            if args.preflight:
                preflight(root, cases)
                report.update(case_count=len(cases), frame_count=sum(len(case[0]["frames"]) for case in cases.values()))
            else:
                run_replay(args, root, cases, report)
    except (OSError, ValueError, TypeError, KeyError, IndexError, subprocess.SubprocessError) as error:
        report["failures"].append(str(error))
    report["exit_code"] = int(bool(report["failures"]))
    write(root / "receipt.json", report)
    for failure in report["failures"]:
        print(failure, file=sys.stderr)
    print(f"Virtual Camera 2D {report['mode']} exit={report['exit_code']}  {root / 'receipt.json'}")
    return report["exit_code"]


if __name__ == "__main__":
    sys.exit(main())
