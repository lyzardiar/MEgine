"""SS-02/03/05 fixed replay. Supply one frozen, SpriteSwap-enabled binary set."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import uuid

from PIL import Image


ROOT = Path(__file__).resolve().parent.parent
SIZE = (320, 180)
SCENE = Path("assets/Main.mscene.ron")
SPRITES = "assets/States.png"
GUID = "((178,41,95,22,90,203,79,213,150,64,81,212,23,159,83,70))"
BAD_GUID = "((9,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15))"
RECOVERY_GUID = "((23,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15))"
STATES = ("normal", "hovered", "focused", "pressed", "disabled")
# Slice colors carried forward from source-rgba.txt. Slice 16 is the authored mask.
COLORS = ((0, 0, 0), (255, 0, 0), (0, 255, 0), (0, 0, 255), (255, 255, 0),
          (255, 0, 255), (0, 255, 255), (255, 128, 0), (128, 0, 255), (0, 128, 255),
          (128, 255, 0), (255, 0, 128), (0, 255, 128), (128, 128, 255),
          (255, 128, 128), (128, 255, 255), (255, 255, 255))
CALLBACK = ("Canvas click:", "Canvas toggle:")


def ref(index, guid=GUID, path=SPRITES):
    return f'Some((guid: Some({guid}), path: "{path}", slice_id: {index}))'


def slots(first, **changes):
    return "(" + ", ".join(f"{state}: {changes.get(state, ref(first + offset))}" for offset, state in enumerate(STATES)) + ")"


def rect(x, y, w, h):
    return f"rect_transform: Some((anchor_min:(0,1),anchor_max:(0,1),pivot:(0,1),anchored_position:({x},{-y}),size_delta:({w},{h})))"


def entity(i, name, parent, body, z=0):
    parent = "None" if parent is None else f"Some({parent})"
    return (f'(stable_id:{i}, name:"{name}", tag:"", parent_id:{parent}, sibling_index:{i}, '
            f'translation:(0,0,{z}), rotation:(0,0,0,1), scale:(1,1,1), {body})')


def image(color="1,1,1,1", extra="", raycast=True):
    return f"ui_image: Some((color:({color}),raycast_target:{str(raycast).lower()}, {extra}))"


def button(sprites, extra=""):
    return f"ui_button: Some((transition:SpriteSwap, sprites:{sprites}, {extra}))"


def toggle(i, name, x, parent, *, on=False, group="Unassigned", same=False, shared=None, selected=None, target=None):
    graphic = i + 1 if same else i + 2
    target = f"Entity({i + 1})" if target is None else target
    return [
        entity(i, name, parent, f'{rect(x, 24, 52, 28)}, ui_toggle: Some((transition:SpriteSwap,'
               f'is_on:{str(on).lower()}, group:{group}, graphic:Entity({graphic}), target_graphic:{target},'
               f'sprites:{shared or slots(6)}, on_sprites:{selected or slots(11)}))'),
        entity(i + 1, name + "Target", i, f"{rect(0, 0, 52, 28)}, {image()}"),
        entity(i + 2, name + "Check", i + 1, f"{rect(14, 8, 24, 12)}, {image(raycast=False)}") if not same else
        entity(i + 2, name + "Hit", i, f"{rect(0, 0, 52, 28)}, {image('0,0,0,0')}"),
    ]


def fixture(project, mode, variant):
    assets = project / "assets"
    assets.mkdir(parents=True)
    tex = Image.new("RGBA", (16 * 16, 16))
    for i, rgb in enumerate(COLORS[1:]):
        tex.paste((*rgb, 255), (16 * i, 0, 16 * (i + 1), 16))
    tex.paste((255, 255, 255, 0), (248, 0, 256, 16))
    tex.save(project / SPRITES)
    slices = ", ".join(f'(id:{i},name:"State{i}",rect_px:({16 * (i - 1)},0,16,16))' for i in range(1, 17))
    (assets / "States.png.meta").write_text(f'(schema_version:2,guid:{GUID},importer:Sprite,sprite:'
                                           f'(filter_mode:Nearest,srgb:true,mode:Multiple,next_slice_id:17,slices:[{slices}]))')
    entries = ", ".join(f'Sprite(guid:{GUID},path:"{SPRITES}",slice_id:{i})' for i in range(1, 17))
    padding = 5 if variant == "repack" else 2
    (assets / "States.spriteatlas.ron").write_text(f"(schema_version:1,max_page_size:2048,padding_px:{padding},entries:[{entries}])")
    meta(assets / "States.spriteatlas.ron", "SpriteAtlas")
    modes = {"overlay": "ScreenSpaceOverlay", "camera": "ScreenSpaceCamera", "world": "WorldSpace"}
    root_rect = ("rect_transform: Some((anchor_min:(0.5,0.5),anchor_max:(0.5,0.5),pivot:(0.5,0.5),size_delta:(320,180)))"
                 if mode == "world" else
                 "rect_transform: Some((anchor_min:(0,0),anchor_max:(1,1),pivot:(0,1)))")
    entities = [
        entity(1, "Camera", None, "camera: Some((projection:Orthographic,orthographic_size:0.9,fov_y_degrees:60,"
               "near:0.1,far:100,clear_flags:SolidColor,clear_color:(0,0,0,1),active:true))", z=10),
        entity(2, "Canvas", None, f"{root_rect}, ui_canvas: Some((render_mode:{modes[mode]},camera_binding:Entity(1),"
               "plane_distance:1,world_pixels_per_unit:100,scale_mode:ConstantPixelSize,scale_factor:1))"),
        entity(3, "ControlGroup", 2, "rect_transform: Some((anchor_min:(0,0),anchor_max:(1,1),pivot:(0,1))), ui_canvas_group:Some(())"),
        entity(4, "Button", 3, f"{rect(20, 24, 52, 28)}, {image()}, " + button(slots(1, hovered="None") if mode != "overlay" else slots(1))),
    ]
    if variant in ("matrix", "repack"):
        entities += toggle(10, "Toggle", 92, 3)
        entities.append(entity(20, "RadioGroup", 2, "rect_transform: Some((anchor_min:(0,0),anchor_max:(1,1),pivot:(0,1))), ui_toggle_group:Some((allow_switch_off:false))"))
        entities += toggle(21, "RadioOld", 160, 20, on=True, group="Entity(20)", same=True)
        entities += toggle(24, "RadioNext", 220, 20, group="Entity(20)", same=True)
        for i, name, x, value in [(30, "Disable", 92, "false"), (31, "Enable", 152, "true")]:
            entities.append(entity(i, name, 2, f'{rect(x, 82, 52, 28)}, {image()}, ui_button: Some((on_click:'
                                   f'SetCanvasGroupState(target_name:"ControlGroup",alpha:None,interactable:Some({value}),'
                                   'blocks_raycasts:None,ignore_parent_groups:None)))'))
        author = f'sprite_guid:Some({GUID}),sprite_path:"{SPRITES}",sprite_slice_id:16,alpha_hit_threshold:Some(0.5)'
        entities.append(entity(40, "Mask", 2, f"{rect(20, 82, 52, 44)}, {image(extra=author)}, "
                               "ui_mask:Some((enabled:true,show_mask_graphic:true,alpha_cutoff:0.5)), "
                               + button("(hovered:" + ref(2) + ",pressed:" + ref(4) + ")")))
        entities.append(entity(41, "MaskedChild", 40, f"{rect(0, 24, 52, 12)}, {image('1,0,1,1', raycast=False)}"))
    elif variant == "fallback":
        author = f'sprite_guid:Some({GUID}),sprite_path:"{SPRITES}",sprite_slice_id:16'
        entities[3] = entity(4, "Button", 3, f"{rect(20, 24, 52, 28)}, {image(extra=author)}, "
                             + button(slots(1, normal=ref(1, BAD_GUID, "assets/Missing.png"), hovered=ref(999))))
        entities += toggle(10, "Toggle", 92, 3, on=True, shared=slots(6, focused="None"),
                           selected=slots(11, hovered="None", focused="None"))
        entities += toggle(21, "NoTarget", 160, 3, target="Unassigned")
    elif variant == "recovery":
        recovering_ref = f'Some((guid:Some({RECOVERY_GUID}),path:"assets/Recovery.png",slice_id:1))'
        entities[3] = entity(4, "Button", 3, f"{rect(20, 24, 52, 28)}, {image()}, "
                             + button(slots(1, normal=recovering_ref)))
    (project / SCENE).write_text('(schema_version:15,name:"SpriteSwap evidence",entities:[\n'
                                 + ",\n".join(entities) + "\n])", encoding="utf-8")
    meta(project / SCENE, "Scene")
    version = re.search(r'^version = "([^"]+)"', (ROOT / "Cargo.toml").read_text(), re.MULTILINE)[1]
    (project / "meproject.ron").write_text(f'(name:"SpriteSwap",engine_version:"{version}",startup_scene:"{SCENE.as_posix()}")')


def meta(path, importer):
    guid = ",".join(str(value) for value in uuid.uuid5(uuid.NAMESPACE_URL, "canvas-sprite-swap/" + path.name).bytes)
    Path(str(path) + ".meta").write_text(f"(schema_version:2,guid:(({guid})),importer:{importer})")


def sha(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def command(out, label, *args):
    cmd = [str(arg) for arg in args]
    log = out / f"{label}.log"
    with log.open("wb") as stream:
        result = subprocess.run(cmd, cwd=ROOT, stdout=stream, stderr=subprocess.STDOUT)
    receipt = {"command": cmd, "exit": result.returncode, "log": str(log)}
    (out / f"{label}-command.json").write_text(json.dumps(receipt, indent=2))
    return receipt


def track_steps():
    # Preserve the legacy hover/press/release/focus, confirmation and cancellation order.
    return [
        ("initial", None), ("button-hover", "Move(30,36)"), ("button-press", "Press(30,36)"),
        ("button-release", "Release(30,36)"), ("button-focus", "Move(8,10)"),
        ("off-hover", "Move(100,36)"), ("off-press", "Press(100,36)"),
        ("off-focus", "Release(78,36)"), ("turn-on-press", "Press(100,36)"),
        ("turn-on", "Release(100,36)"), ("on-focus-away", "Move(8,10)"),
        ("other-press", "Press(30,36)"), ("other-release", "Release(30,36)"),
        ("on-pointer-hover", "Move(100,36)"), ("on-press", "Press(100,36)"),
        ("on-focus", "Release(78,36)"), ("on-disable-press", "Press(100,94)"),
        ("on-disabled", "Release(100,94)"), ("enable-press", "Press(160,94)"),
        ("enabled", "Release(160,94)"), ("toggle-again", "Press(100,36)"),
        ("turn-off", "Release(100,36)"), ("keyboard", "KeyDown(Space)"),
        ("keyboard-up", "KeyUp(Space)"), ("pad", "GamepadButton(South,true)"),
        ("pad-up", "GamepadButton(South,false)"), ("off-disable-press", "Press(100,94)"),
        ("off-disabled", "Release(100,94)"), ("enable-again-press", "Press(160,94)"),
        ("enable-again", "Release(160,94)"), ("radio-press", "Press(230,36)"),
        ("radio-arbitration", "Release(230,36)"), ("mask-hole-hover", "Move(58,90)"),
        ("mask-hole-press", "Press(58,90)"), ("mask-hole-release", "Release(58,90)"),
        ("mask-solid-hover", "Move(30,90)"), ("mask-swap-to-hole", "Move(58,90)"),
        ("mask-solid-hover-again", "Move(30,90)"), ("mask-solid-press", "Press(30,90)"),
        ("mask-solid-release", "Release(30,90)"), ("cancel-press", "Press(30,36)"), ("cancel", "FocusLost"),
    ]


def truth():
    return {
        "initial": {"Button": ("Normal", 1), "Toggle": ("Normal", 6), "Mask": ("Normal", 16)},
        "button-hover": {"Button": ("Hovered", 2)},
        "button-press": {"Button": ("Pressed", 4)},
        "button-release": {"Button": ("Focused", 3)},
        "button-focus": {"Button": ("Focused", 3)},
        "off-hover": {"Toggle": ("Hovered", 7)},
        "off-press": {"Toggle": ("Pressed", 9)},
        "off-focus": {"Toggle": ("Focused", 8)},
        "turn-on-press": {"Toggle": ("Pressed", 9)},
        "turn-on": {"Toggle": ("Focused", 13)},
        "on-focus-away": {"Toggle": ("Focused", 13)},
        "other-press": {"Button": ("Pressed", 4), "Toggle": ("Focused", 13)},
        "other-release": {"Toggle": ("Normal", 11)},
        "on-pointer-hover": {"Toggle": ("Hovered", 12)},
        "on-press": {"Toggle": ("Pressed", 14)},
        "on-focus": {"Toggle": ("Focused", 13)},
        "on-disable-press": {"Toggle": ("Focused", 13)},
        "on-disabled": {"Button": ("Disabled", 5), "Toggle": ("Disabled", 15)},
        "enable-press": {"Button": ("Disabled", 5), "Toggle": ("Disabled", 15)},
        "enabled": {"Button": ("Normal", 1), "Toggle": ("Normal", 11)},
        "toggle-again": {"Toggle": ("Pressed", 14)},
        "turn-off": {"Toggle": ("Focused", 8)},
        "keyboard": {"Toggle": ("Pressed", 14)},
        "keyboard-up": {"Toggle": ("Focused", 13)},
        "pad": {"Toggle": ("Pressed", 9)},
        "pad-up": {"Toggle": ("Focused", 8)},
        "off-disable-press": {"Toggle": ("Focused", 8)},
        "off-disabled": {"Toggle": ("Disabled", 10)},
        "enable-again-press": {"Toggle": ("Disabled", 10)},
        "enable-again": {"Toggle": ("Normal", 6)},
        "radio-press": {"RadioOld": ("Normal", 11)},
        "radio-arbitration": {"RadioOld": ("Normal", 6), "RadioNext": ("Focused", 13)},
        "mask-hole-hover": {"Mask": ("Normal", 16)},
        "mask-hole-press": {"Mask": ("Normal", 16)},
        "mask-hole-release": {"Mask": ("Normal", 16)},
        "mask-solid-hover": {"Mask": ("Hovered", 2)},
        "mask-swap-to-hole": {"Mask": ("Normal", 16)},
        "mask-solid-hover-again": {"Mask": ("Hovered", 2)},
        "mask-solid-press": {"Mask": ("Pressed", 4)},
        "mask-solid-release": {"Mask": ("Focused", 16)},
        "cancel-press": {"Button": ("Pressed", 4)},
        "cancel": {"Button": ("Normal", 1)},
    }


def rois(variant):
    regions = {"Button": (26, 30, 34, 38)}
    if variant == "matrix":
        regions.update({"Toggle": (98, 30, 104, 38), "ToggleCheck": (110, 34, 124, 42),
                        "RadioOld": (168, 30, 176, 38), "RadioNext": (228, 30, 236, 38),
                        "Mask": (26, 86, 34, 94), "MaskChild": (26, 108, 34, 114),
                        "MaskHole": (58, 108, 66, 114)})
    elif variant == "fallback":
        regions.update({"Toggle": (98, 30, 104, 38), "NoTarget": (168, 30, 176, 38)})
    return regions


def measure(a, b):
    diffs = [tuple(abs(x - y) for x, y in zip(left, right)) for left, right in zip(a.getdata(), b.getdata())]
    return {"different_pixels": sum(any(pixel) for pixel in diffs), "max_channel_delta": max(map(max, diffs))}


def events(path):
    log = path.read_text(encoding="utf-8", errors="replace").splitlines()
    rows, calls = {}, []
    for line in log:
        if line.startswith(CALLBACK):
            calls.append(line)
        if line.startswith("SpriteSwap checkpoint: "):
            rows[int(line.split()[-1])] = calls.copy()
    return rows


def comparable_controls(controls):
    comparable = []
    for row in controls:
        selected = row.get("resolved")
        if selected and selected["source"] == "Authored":
            # The Editor can draw an authored mask from its dedicated source texture.
            # Each host must still match its own extracted draw and report its physical binding.
            row = {**row, "resolved": {key: value for key, value in selected.items() if key not in ("atlas", "uv")}}
        comparable.append(row)
    return comparable


def replay(output, label, editor, player, cli, mode, variant, steps, expectations, callbacks=None, *, reuse=None):
    out = output / label
    out.mkdir()
    project = reuse or out / "project"
    if reuse is None:
        fixture(project, mode, variant)
    script = out / "events.ron"
    script.write_text("[\n" + "".join(f"    {event}, // {step}\n" for step, event in steps[1:]) + "]\n")
    hosted, player_scene = project, SCENE
    commands = []
    if cli:
        hosted = out / "package"
        # A standalone CLI stages the cooked project without copying an adjacent executable.
        commands.append(command(out, "package", cli, "build", project, "--target", "windows", "--out", hosted))
        player_scene = SCENE.with_suffix(".bin")
        if commands[-1]["exit"] or not (hosted / player_scene).is_file():
            return {"commands": commands, "failures": ["Cook did not produce the scene"], "steps": []}
    commands.append(command(out, "editor", editor, "--nographics", "--verify-canvas-sprite-swap", project, SCENE, script, out / "editor"))
    commands.append(command(out, "player", player, "--project", hosted, "--scene", player_scene, "--width", SIZE[0], "--height", SIZE[1],
                            "--frames", 0, "--headless-capture", out / "final.png", "--canvas-event-script", script,
                            "--canvas-sprite-swap-report", out / "player"))
    failures, rows = [], []
    if any(item["exit"] for item in commands):
        return {"commands": commands, "failures": ["One or more hosts exited nonzero"], "steps": rows}
    player_events = events(out / "player.log")
    accumulated = []
    regions = rois(variant)
    expected_path, expected_guid = ("assets/Recovery.png", RECOVERY_GUID) if variant == "recovery" else (SPRITES, GUID)
    expected_guid = list(map(int, expected_guid[2:-2].split(",")))
    for index, (step, event) in enumerate(steps):
        key = f"step-{index:02}"
        observations = {host: json.loads((out / host / f"{key}.json").read_text()) for host in ("editor", "player")}
        observations["player"]["events"] = player_events.get(index)
        e, p = observations.values()
        if callbacks is not None:
            accumulated.extend(callbacks.get(step, []))
        if e["events"] != p["events"] or callbacks is not None and p["events"] != accumulated:
            failures.append(f"{step}: callbacks differ from host or fixed truth")
        if (e["backend"], e["adapter"]) != (p["backend"], p["adapter"]):
            failures.append(f"{step}: adapter mismatch")
        if comparable_controls(e["controls"]) != comparable_controls(p["controls"]):
            failures.append(f"{step}: control extraction mismatch")
        images = {host: Image.open(out / host / f"{key}.png").convert("RGBA") for host in observations}
        controls = {host: {row["owner"]: row for row in obs["controls"]} for host, obs in observations.items()}
        wanted = expectations.get(step, {})
        expected_pixels = {owner: COLORS[slice_id] for owner, (_, slice_id) in wanted.items() if owner in regions and slice_id}
        for host, sampled in controls.items():
            for owner, (state, slice_id) in wanted.items():
                row = sampled.get(owner, {})
                selected = row.get("resolved", {})
                actual = selected.get("slice", 0)
                if row.get("state") != state or actual != slice_id:
                    failures.append(f"{step}/{host}/{owner}: expected {state}/{slice_id}, observed {row.get('state')}/{actual}")
                if slice_id and (selected.get("path"), selected.get("guid")) != (expected_path, expected_guid):
                    failures.append(f"{step}/{host}/{owner}: asset path or GUID differs from fixed reference")
                if variant == "fallback":
                    wanted_sources = {("initial", "Button"): "Authored", ("invalid-slice", "Button"): "Authored",
                                      ("shared", "Toggle"): "Shared"}
                    wanted_source = wanted_sources.get((step, owner))
                    if wanted_source and selected.get("source") != wanted_source:
                        failures.append(f"{step}/{host}/{owner}: expected source {wanted_source}")
                    fallbacks = {
                        ("initial", "Button"): ["Shared:Unavailable"], ("invalid-slice", "Button"): ["Shared:Unavailable"],
                        ("shared", "Toggle"): ["On:Empty"], ("no-cross-state", "Toggle"): ["On:Empty", "Shared:Empty", "Authored:Empty"],
                    }
                    expected_fallbacks = fallbacks.get((step, owner))
                    if expected_fallbacks and row.get("failures") != expected_fallbacks:
                        failures.append(f"{step}/{host}/{owner}: expected reference failures {expected_fallbacks}")
                    if owner == "NoTarget" and "target" in row:
                        failures.append(f"{step}/{host}/{owner}: invalid target became a swap target")
                if variant == "recovery":
                    if step == "unavailable" and row.get("failures") != ["Shared:Unavailable", "Authored:Empty"]:
                        failures.append(f"{step}/{host}/{owner}: recovery reference was not reported unavailable")
            for owner, row in sampled.items():
                selected = row.get("resolved")
                if selected and row["drawn"] and not selected["matches_draw"]:
                    failures.append(f"{step}/{host}/{owner}: resolved reference differs from extracted draw")
                if cli and selected and selected["path"] == SPRITES and selected["source"] != "Authored" and not selected["atlas"]:
                    failures.append(f"{step}/{host}/{owner}: packed swap did not resolve an atlas page")
        if variant == "matrix":
            expected_pixels["MaskChild"] = (255, 0, 255)
            expected_pixels["MaskHole"] = {
                "mask-solid-hover": COLORS[2], "mask-solid-hover-again": COLORS[2], "mask-solid-press": COLORS[4],
            }.get(step, (0, 0, 0))
            if step in ("initial", "on-pointer-hover", "off-disabled"):
                expected_pixels["ToggleCheck"] = {"initial": COLORS[6], "on-pointer-hover": (255, 255, 255), "off-disabled": COLORS[10]}[step]
            if step in ("initial", "radio-arbitration"):
                expected_pixels["RadioNext" if step == "initial" else "RadioOld"] = (0, 0, 0)
            if step == "radio-arbitration":
                expected_pixels["RadioNext"] = COLORS[13]
        if step in ("fallback", "unavailable") or variant == "fallback":
            for owner, (_, slice_id) in wanted.items():
                if not slice_id:
                    expected_pixels[owner] = (255, 255, 255)
        regions_report = {}
        for name, box in regions.items():
            crops = {host: image.crop(box) for host, image in images.items()}
            diff = measure(crops["editor"], crops["player"])
            if diff["different_pixels"]:
                failures.append(f"{step}/{name}: host ROI mismatch")
            regions_report[name] = {"box": box, "hosts": diff, "rgba_sha256": {host: hashlib.sha256(crop.tobytes()).hexdigest() for host, crop in crops.items()}}
            if name in expected_pixels:
                rgba = (*expected_pixels[name], 255)
                fixed = Image.new("RGBA", crops["editor"].size, rgba)
                comparison = {host: measure(crop, fixed) for host, crop in crops.items()}
                regions_report[name].update({"expected_rgba": rgba, "truth": comparison,
                                             "sample_rgba": {host: crop.getpixel((1, 1)) for host, crop in crops.items()}})
                if any(item["different_pixels"] for item in comparison.values()):
                    failures.append(f"{step}/{name}: fixed ROI mismatch")
        rows.append({"step": step, "input": event, "expected_callbacks": accumulated.copy(), "expected_controls": wanted,
                     "hosts": observations, "roi": regions_report})
    return {"commands": commands, "failures": failures, "steps": rows,
            "scene_sha256": {"editor": sha(project / SCENE), "player": sha(hosted / player_scene)}}


def click(name, count=1):
    return f'Canvas click: button="{name}" count={count}'


def change(name, on, count=1):
    return f'Canvas toggle: entity="{name}" is_on={str(on).lower()} count={count}'


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for option in ("editor", "player", "cli", "output"):
        parser.add_argument(f"--{option}", required=True, type=Path)
    parser.add_argument("--case", choices=("matrix", "fallback", "recovery", "camera", "world", "repack"))
    args = parser.parse_args()
    out = args.output.resolve()
    out.mkdir(parents=True, exist_ok=False)
    editor, player, cli = (getattr(args, option).resolve() for option in ("editor", "player", "cli"))
    fingerprints = {str(path): sha(path) for path in (editor, player, cli)}
    package_cli = out / "packager" / cli.name
    package_cli.parent.mkdir()
    try:
        os.link(cli, package_cli)
    except OSError:
        shutil.copy2(cli, package_cli)
    if sha(package_cli) != fingerprints[str(cli)]:
        raise RuntimeError("Staged Cook binary differs from supplied candidate")
    report = {"input_head": subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip(),
              "binaries": fingerprints, "size": SIZE, "cases": {}}
    callbacks = {
        "button-release": [click("Button")], "turn-on": [change("Toggle", True)], "other-release": [click("Button", 2)],
        "on-disabled": [click("Disable")], "enabled": [click("Enable")], "turn-off": [change("Toggle", False, 2)],
        "keyboard": [change("Toggle", True, 3)], "pad": [change("Toggle", False, 4)], "off-disabled": [click("Disable", 2)],
        "enable-again": [click("Enable", 2)], "radio-arbitration": [change("RadioOld", False), change("RadioNext", True)],
        "mask-solid-release": [click("Mask")],
    }
    projection_steps = [("initial", None), ("fallback", "Move(30,36)")]
    projection = {"initial": {"Button": ("Normal", 1)}, "fallback": {"Button": ("Hovered", 0)}}
    cases = {
        "matrix": ("overlay", "matrix", track_steps(), truth(), callbacks, package_cli),
        "fallback": ("overlay", "fallback", [("initial", None), ("invalid-slice", "Move(30,36)"), ("shared", "Move(100,36)"),
            ("press", "Press(100,36)"), ("no-cross-state", "Release(78,36)")],
            {"initial": {"Button": ("Normal", 16), "Toggle": ("Normal", 11), "NoTarget": ("Normal", 0)},
             "invalid-slice": {"Button": ("Hovered", 16)}, "shared": {"Toggle": ("Hovered", 7)},
             "press": {"Toggle": ("Pressed", 14)},
             "no-cross-state": {"Toggle": ("Focused", 0)}}, {}, None),
        "camera": ("camera", "projection", projection_steps, projection, {}, package_cli),
        "world": ("world", "projection", projection_steps, projection, {}, package_cli),
        "repack": ("overlay", "repack", [("initial", None), ("button-hover", "Move(30,36)")],
                   {"initial": {"Button": ("Normal", 1)}, "button-hover": {"Button": ("Hovered", 2)}}, {}, package_cli),
    }
    for label, (mode, variant, steps, expected, expected_events, cook) in cases.items():
        if args.case == "repack" and label == "matrix":
            steps = steps[:2]
        elif args.case not in (None, label):
            continue
        try:
            result = replay(out, label, editor, player, cook, mode, variant, steps, expected, expected_events)
        except (OSError, ValueError) as err:
            result = {"failures": [str(err)], "steps": []}
        report["cases"][label] = result
        print(f"{label}: steps={len(result['steps'])} failures={len(result['failures'])}", flush=True)
    if args.case in (None, "recovery"):
        missing = replay(out, "recovery-missing", editor, player, None, "overlay", "recovery", [("unavailable", None)],
                         {"unavailable": {"Button": ("Normal", 0)}}, {})
        project = out / "recovery-restored-project"
        shutil.copytree(out / "recovery-missing/project/assets", project / "assets")
        shutil.copyfile(out / "recovery-missing/project/meproject.ron", project / "meproject.ron")
        recovery = project / "assets/Recovery.png"
        Image.new("RGBA", (16, 16), (*COLORS[1], 255)).save(recovery)
        (project / "assets/Recovery.png.meta").write_text(
            f'(schema_version:2,guid:{RECOVERY_GUID},importer:Sprite,sprite:'
            '(filter_mode:Nearest,srgb:true,mode:Multiple,next_slice_id:2,slices:[(id:1,name:"Ready",rect_px:(0,0,16,16))]))')
        ready = replay(out, "recovery-ready", editor, player, package_cli, "overlay", "recovery", [("available", None)],
                       {"available": {"Button": ("Normal", 1)}}, {}, reuse=project)
        if missing.get("scene_sha256", {}).get("editor") != ready.get("scene_sha256", {}).get("editor"):
            ready["failures"].append("The authored scene changed during resource recovery")
        report["cases"].update({"recovery-missing": missing, "recovery-ready": ready})
        print(f"recovery: steps={len(missing['steps']) + len(ready['steps'])} failures={len(missing['failures']) + len(ready['failures'])}", flush=True)
    if "matrix" in report["cases"] and "repack" in report["cases"]:
        try:
            for host in ("editor", "player"):
                refs = [next(row["resolved"] for row in report["cases"][label]["steps"][0]["hosts"][host]["controls"]
                             if row["owner"] == "Button") for label in ("matrix", "repack")]
                original, repacked = refs
                if (original["guid"] != repacked["guid"] or original["slice"] != repacked["slice"]
                        or original["atlas"]["guid"] != repacked["atlas"]["guid"]
                        or original["atlas"]["generation"] == repacked["atlas"]["generation"] or original["uv"] == repacked["uv"]):
                    report["cases"]["repack"]["failures"].append(f"{host}: repack did not move the original logical slice")
        except (IndexError, KeyError, StopIteration, TypeError):
            report["cases"]["repack"]["failures"].append("missing paired atlas evidence")
    report["binary_changes"] = [path for path, digest in fingerprints.items() if sha(Path(path)) != digest]
    rows = [step for case in report["cases"].values() for step in case["steps"]]
    regions = [region for step in rows for region in step["roi"].values()]
    fixed = [comparison for region in regions for comparison in region.get("truth", {}).values()]
    report["summary"] = {
        "steps": len(rows), "paired_rois": len(regions), "fixed_roi_comparisons": len(fixed),
        "host_different_pixels": sum(region["hosts"]["different_pixels"] for region in regions),
        "host_max_channel_delta": max((region["hosts"]["max_channel_delta"] for region in regions), default=None),
        "fixed_different_pixels": sum(item["different_pixels"] for item in fixed),
        "fixed_max_channel_delta": max((item["max_channel_delta"] for item in fixed), default=None),
    }
    (out / "report.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    return int(bool(report["binary_changes"] or any(case["failures"] for case in report["cases"].values())))


if __name__ == "__main__":
    raise SystemExit(main())
