"""Prepare the AOL replay project and check Editor Game / Player JSON traces."""

import argparse
from hashlib import file_digest
import json
from math import isclose
from pathlib import Path
import re
from shutil import copyfile, copytree
import subprocess
from tempfile import TemporaryDirectory
from uuid import NAMESPACE_URL, uuid5


ROOT = Path(__file__).resolve().parents[1]
SAMPLE = Path("assets/sprite-canvas-animation")
FIXTURE = Path("assets/animator-override-layer")
TEXTURE = FIXTURE / "Textures/Frames.png"
UPPER_TEXTURE = FIXTURE / "Textures/UpperFrames.png"
RECEIVER = FIXTURE / "Scripts/Events.js"
PASSIVE_RECEIVER = FIXTURE / "Scripts/PassiveEvents.js"
WEIGHTS = (0.0, 0.25, 0.5, 1.0)
BONE_FIXTURE = Path("assets/sprite-skinning-2d")
BONE_CASES = tuple(zip((0, 25, 50, 100), WEIGHTS, (170, 175, 180, -170), strict=True))
COMPATIBILITY = {
    "1d": ("animator-blend-tree-1d", "BlendTree", ("weights", "fractional", "exit")),
    "2d": ("animator-blend-tree-2d-directional", "BlendTree", ("weights", "partial-radius", "fractional", "near-boundary", "invalid-axes")),
    "ssm": ("animator-sub-state-machine-2d", "SubStateMachine", ("sub-state-machine",)),
}


def guid(path):
    return "((" + ", ".join(map(str, uuid5(NAMESPACE_URL, "MEgine/AOL/" + path.as_posix()).bytes)) + "))"


def asset_ref(path):
    return f'(guid: {guid(path)}, path: "{path.as_posix()}")'


def write(project, path, source, importer, settings=""):
    file = project / path
    file.parent.mkdir(parents=True, exist_ok=True)
    file.write_text(source, encoding="utf-8")
    file.with_name(file.name + ".meta").write_text(
        f"(schema_version: 2, guid: {guid(path)}, importer: {importer}, {settings})\n", encoding="utf-8"
    )


def clip_path(name):
    return FIXTURE / f"Animations/{name}.anim2d.ron"


def frame_fields(slice_id, texture=TEXTURE):
    return f'sprite_path: "{texture.as_posix()}", sprite_slice_id: {slice_id}'


def discrete(slot, property_name, slice_id, texture=TEXTURE):
    return f"(slot: {slot}, kind: {property_name}(keys: [(tick: 0, value: (sprite_guid: {guid(texture)}, {frame_fields(slice_id, texture)}))]))"


def continuous(slot, property_name, first, last=None):
    end = "" if last is None else f", (tick: 4, value: {last})"
    return f"(slot: {slot}, kind: {property_name}(interpolation: Linear, keys: [(tick: 0, value: {first}){end}]))"


def clip(project, name, tracks, event_ticks=(), wrap="Loop", head_events=()):
    events = [f'(tick: {tick}, slot: 0, function: "{name}{tick}", param: None)' for tick in event_ticks]
    events[:0] = [f'(tick: 0, slot: 0, function: "{event}", param: None)' for event in head_events]
    write(project, clip_path(name), f'(version: 1, name: "{name}", ticks_per_second: 60, duration_ticks: 4, wrap_mode: {wrap}, '
          f'tracks: [{", ".join(tracks)}], events: [{", ".join(events)}])\n', "Animation2DClip")


def state(name):
    motion = "" if name == "Empty" else f"motion_2d: Some({asset_ref(clip_path(name))}),"
    looping = "false" if name == "Rising" else "true"
    return (f'(name: "{name}", motion: "", {motion} speed: 1.0, duration: 0.06666667, looping: {looping}, '
            f'position: ({158.0 if name in ("A", "U", "Rising", "BasePose", "OverridePose", "Out") else 364.0}, 92.0), bob_amp: 0.0, spin_deg: 0.0)')


def edge(source, target, trigger="Go", exit_time=True, interruptible=True):
    return (f'(from_state: "{source}", to_state: "{target}", duration: 0.0625, '
            f'blend_2d: (duration_sec: 0.0625, curve: Linear, discrete_switch_weight: 0.5, interruptible: {str(interruptible).lower()}), '
            f'has_exit_time: {str(exit_time).lower()}, exit_time: 0.25, condition: Some((param: "{trigger}", op: IfTrue, threshold: 0.0)))')


def graph(states, transitions=None):
    if transitions is None:
        transitions = [edge(*states)] if len(states) == 2 else []
    return f'default_state: "{states[0]}", states: [{", ".join(map(state, states))}], transitions: [{", ".join(transitions)}]'


def write_controller(project, name, base, upper, weight, upper_edges=None):
    controller = FIXTURE / f"Animations/{name}.controller.ron"
    special = ', (name: "Cut", value: Trigger(false))' if upper_edges else ""
    write(project, controller, f'''(
    controller_name: "{name}", entry_pos: (12.0, 96.0), any_state_pos: (12.0, 224.0), exit_pos: (568.0, 224.0),
    {graph(base)}, parameters: [(name: "Go", value: Trigger(false)){special}],
    override_layer_2d: Some((weight: {weight}, {graph(upper, upper_edges)})),
    current_state: "{base[0]}", state_time: 0.0, normalized_time: 0.0, active_transition: None,
)\n''', "AnimatorController")
    return controller


def scene(project, template, name, base, upper, weight, upper_edges=None):
    controller = write_controller(project, name, base, upper, weight, upper_edges)
    path = FIXTURE / f"scenes/{name}.mscene.ron"
    source = re.sub(r'driver: Animator\(.*\),', f'driver: Animator({asset_ref(controller)}),', template)
    source = source.replace('name: "ExitCutoff"', f'name: "{name}"')
    source = source.replace('(slot: 2, target: Entity(520))', '(slot: 2, target: Entity(520)), (slot: 3, target: Entity(520))')
    source = re.sub(r'sprite_guid: Some\(.*?\), sprite_path: "[^"]+", sprite_slice_id: 6',
                    lambda match: f'sprite_guid: Some({guid(TEXTURE)}), {frame_fields(1 if match.start() < source.index("ui_image:") else 4)}', source)
    source = source.replace('draw_mode: Simple, light_mode: Unlit, color: (1.0, 1.0, 1.0, 1.0)',
                            'draw_mode: Simple, light_mode: Unlit, color: (1.0, 1.0, 1.0, 0.75)')
    source = source.replace('draw_mode: Simple, color:', 'draw_mode: Filled, fill: (method: Horizontal, amount: 1.0), color:')
    receiver = RECEIVER if name == "Transition" else PASSIVE_RECEIVER
    script = f'scripts: [(slot_id: 1, enabled: true, script_guid: Some({guid(receiver)}), script_path: "{receiver.as_posix()}", fields: [])],'
    source = re.sub(r'scripts: .*', script if name in {"Transition", "Interrupt", "Locked", "Budget"} else "", source)
    write(project, path, source, "Scene")


def prepare(project):
    copytree(ROOT / SAMPLE, project / SAMPLE, dirs_exist_ok=True)
    slices = [f'(id: {index + 1}, name: "Slice{index + 1}", rect_px: ({index * 6}, 0, 6, 8))' for index in range(6)]
    for texture in (TEXTURE, UPPER_TEXTURE):
        write(project, texture, "", "Sprite", f"sprite: (pixels_per_unit: 8.0, filter_mode: Nearest, mode: Multiple, next_slice_id: 7, slices: [{', '.join(slices)}])")
        copyfile(ROOT / SAMPLE / "Textures/AnimationFrames.png", project / texture)
    clip(project, "BasePose", [continuous(2, "AnchoredPosition", "(10.0, 0.0)"), continuous(2, "ImageOpacity", 0.25),
                              continuous(2, "ImageFillAmount", 0.25), discrete(1, "SpriteFrame", 1)])
    clip(project, "OverridePose", [continuous(3, "AnchoredPosition", "(30.0, 0.0)"), continuous(3, "ImageOpacity", 0.75),
                                  continuous(1, "SpriteOpacity", 0.25), discrete(1, "SpriteFrame", 3, UPPER_TEXTURE), discrete(3, "ImageFrame", 6, UPPER_TEXTURE)])
    for name, x, slice_id, ticks in (("A", 10, 1, (0, 1)), ("B", 30, 2, (0, 1, 4)), ("U", 50, 3, (0, 1)), ("V", 90, 4, (0, 1, 4))):
        clip(project, name, [continuous(2 if name in "AB" else 3, "AnchoredPosition", f"({x}.0, 0.0)"), discrete(1, "SpriteFrame", slice_id)], ticks)
    clip(project, "Rising", [continuous(2, "AnchoredPosition", "(10.0, 0.0)", "(50.0, 0.0)"), discrete(1, "SpriteFrame", 1)], wrap="Once")
    clip(project, "Out", [continuous(3, "AnchoredPosition", "(70.0, 0.0)"), discrete(1, "SpriteFrame", 3)])
    clip(project, "W", [continuous(3, "AnchoredPosition", "(110.0, 0.0)"), discrete(1, "SpriteFrame", 5)], [0])
    base_budget = [f"Head{index:02}" for index in range(63)]
    upper_budget = [f"Upper{index}" for index in range(3)]
    clip(project, "BaseBudget", [], [1], head_events=base_budget)
    clip(project, "UpperBudget", [], [1], head_events=upper_budget)
    functions = ["A0", "A1", "B0", "B1", "B4", "U0", "U1", "V0", "V1", "V4", "W0", "BaseBudget1", "UpperBudget1", *base_budget, *upper_budget]
    handlers = ", ".join(f'{name}() {{ this.lastEvent = "{name}"; }}' for name in functions)
    write(project, RECEIVER, f'''export default {{
  onStart() {{ this.step = 0; }},
  onFixedUpdate(ctx) {{
    const step = ++this.step;
    if (step === 5) ctx.setAnimatorOverrideWeight(ctx.entity, -1);
    if (step === 6) {{ ctx.setAnimatorOverrideWeight(ctx.entity, 0.5); ctx.setAnimatorOverrideWeight(ctx.entity, NaN); }}
  }},
  {handlers},
}};\n''', "Script")
    write(project, PASSIVE_RECEIVER, f"export default {{ {handlers} }};\n", "Script")
    template = (ROOT / "assets/animator-blend-tree-2d-directional/scenes/ExitCutoff.mscene.ron").read_text(encoding="utf-8")
    for percent, weight in zip((0, 25, 50, 100), WEIGHTS):
        scene(project, template, f"Weight{percent}", ("BasePose",), ("OverridePose",), weight)
    scene(project, template, "Transition", ("A", "B"), ("U", "V"), 0.5)
    scene(project, template, "MissingTracks", ("Rising",), ("Out", "Empty"), 0.5)
    for name, interruptible, weight in [("Interrupt", True, 0.5), ("Locked", False, 0.0)]:
        scene(project, template, name, ("A", "B"), ("U", "V", "W"), weight,
              [edge("U", "V", interruptible=interruptible), edge("V", "W", trigger="Cut", exit_time=False)])
    scene(project, template, "Budget", ("BaseBudget",), ("UpperBudget",), 0.5)
    controller = FIXTURE / "Animations/LegacyWithOverride.controller.ron"
    source = (ROOT / SAMPLE / "Animations/Animation.controller.ron").read_text(encoding="utf-8")
    write(project, controller, source.replace('    current_state:', f'    override_layer_2d: Some((weight: 0.0, {graph(("BasePose",))})),\n    current_state:'), "AnimatorController")
    source = (ROOT / SAMPLE / "scenes/Animator.mscene.ron").read_text(encoding="utf-8")
    write(project, FIXTURE / "scenes/LegacyWithOverride.mscene.ron",
          re.sub(r'driver: Animator\(.*\),', f'driver: Animator({asset_ref(controller)}),', source), "Scene")
    print(f"AOL replay project prepared at {project}")


def bone_track(joint, translation, rotation, scale):
    return (f"(slot: 1, kind: BonePose2D(joint_id: {joint}, interpolation: Linear, keys: ["
            f"(tick: 0, translation: {translation}, rotation_deg: {rotation}, scale: {scale})]))")


def prepare_bone(project):
    for relative in ("Rigs/TwoJointArm.spriterig.ron", "Sprites/TwoJointArm.png"):
        path = project / BONE_FIXTURE / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        for suffix in ("", ".meta"):
            copyfile(ROOT / BONE_FIXTURE / (relative + suffix), path.with_name(path.name + suffix))
    clip(project, "BaseBone", [bone_track(1, (3.0, -2.0), 170.0, (1.2, 0.8)), bone_track(2, (3.0, -2.0), 0.0, (1.2, 0.8))])
    clip(project, "OverrideBone", [bone_track(1, (3.0, -2.0), -170.0, (1.2, 0.8)), bone_track(2, (-1.0, 6.0), 0.0, (0.8, 1.6))])
    template = (ROOT / BONE_FIXTURE / "scenes/Bend.mscene.ron").read_text(encoding="utf-8")
    template, marker, _ = template.partition('        (\n            stable_id: 4, name: "Blue Front"')
    assert marker, "Bend template is missing the first reference sprite"
    template += "    ],\n)\n"
    for percent, weight, _ in BONE_CASES:
        name = f"BoneWeight{percent}"
        controller = write_controller(project, name, ("BaseBone",), ("OverrideBone",), weight)
        source, count = re.subn(r'driver: Timeline\(.*\),', f'driver: Animator({asset_ref(controller)}),', template)
        assert count == 1, "Bend template must contain exactly one Timeline player"
        write(project, FIXTURE / f"scenes/{name}.mscene.ron", source.replace('name: "Bend"', f'name: "{name}"', 1), "Scene")
    print(f"AOL bone replay project prepared at {project}")


def check(directory):
    def read(case):
        report = json.loads((directory / f"{case}.json").read_text(encoding="utf-8"))
        assert report["event_summary"]["slot_rollbacks"] == 0, case
        return report["steps"]

    def channel(step, slot, property_name):
        return next(item["value"] for item in step["channels"] if (item["slot"], item["property"]) == (slot, property_name))

    def close(actual, expected):
        assert isclose(actual, expected, rel_tol=0.0, abs_tol=1e-5), (actual, expected)

    for percent, weight in zip((0, 25, 50, 100), WEIGHTS):
        step, = read(f"weight-{percent}")
        assert step["override"]["weight"] == weight
        close(channel(step, 2, "AnchoredPosition")[0], 10 + 20 * weight)
        close(channel(step, 2, "ImageOpacity"), 0.25 + 0.5 * weight)
        close(channel(step, 2, "ImageFillAmount"), 0.25)
        close(channel(step, 1, "SpriteOpacity"), 0.75 - 0.5 * weight)
        assert channel(step, 1, "SpriteFrame")["slice"] == (1 if weight < 0.5 else 3)
        assert channel(step, 2, "ImageFrame")["slice"] == (4 if weight < 0.5 else 6)
        assert channel(step, 1, "SpriteRgb") == [1, 1, 1]

    events = [("A0", "U0"), ("A1", "B0", "U1", "V0"), ("B1", "V1"), (), (), ("B4", "B0"), ("B1", "V1")]
    steps = read("override-transition")
    assert len(steps) == len(events)
    local_ticks = (0, 0, 1, 2, 3, 0, 1)
    raw_ticks = (0, 0, 1, 2, 3, 4, 5)
    for step, x, sprite, names, local_tick, raw_tick in zip(steps, (30, 38, 46, 54, 60, 30, 60), (3, 3, 4, 4, 4, 2, 4), events, local_ticks, raw_ticks):
        close(channel(step, 2, "AnchoredPosition")[0], x)
        assert channel(step, 1, "SpriteFrame")["slice"] == sprite
        index = step["step"]
        overlay = step["override"]
        assert (step["state"], overlay["state"]) == (("A", "U") if index == 0 else ("B", "V"))
        assert step["local_tick"] == local_tick
        assert overlay["step"] == index
        close(overlay["local_tick"], local_tick)
        close(step["raw_tick"], raw_tick)
        close(overlay["raw_tick"], raw_tick)
        assert overlay["weight"] == (0.0 if index == 5 else 0.5)
        assert step["triggers_after"] == {"Go": False}
        for weight in (step["transition"]["weight"], overlay["transition_weight"]):
            if 1 <= index <= 4:
                close(weight, min(1.0, index * 4 / 15))
            else:
                assert weight is None
        assert [(item["function"], item["layer"]) for item in step["events"]] == [
            (name, "Base" if name[0] in "AB" else "Override") for name in names]
        assert all(item["script_slots"] == [1] for item in step["events"])

    steps = read("override-missing-tracks")
    close(channel(steps[1], 2, "AnchoredPosition")[0], 115 / 3)
    close(channel(steps[4], 2, "AnchoredPosition")[0], 50)
    assert channel(steps[2], 1, "SpriteFrame")["slice"] == 1

    legacy = read("legacy")
    for old, layered in zip(legacy, read("legacy-with-override"), strict=True):
        for key in ("state", "local_tick", "transition", "channels", "events"):
            assert old[key] == layered[key], (old["step"], key)
    assert legacy[29]["state"] == "Idle" and channel(legacy[29], 1, "SpriteFrame")["slice"] == 7
    cut = legacy[30]
    assert cut["state"] == "Alert" and cut["local_tick"] == 0 and cut["transition"]["active"] is None
    assert channel(cut, 1, "SpriteFrame")["slice"] == 19
    assert channel(cut, 2, "ImageRgb") == [1, 1, 1] and channel(cut, 2, "ImageOpacity") == 1.0
    assert channel(cut, 2, "AnchoredPosition") == [0, 0]
    print(f"AOL-05–07 passed for {directory}")


def check_special(directory, case=None):
    def load(case):
        report = json.loads((directory / f"override-{case}.json").read_text(encoding="utf-8"))
        assert report["event_summary"]["slot_rollbacks"] == 0, case
        return report["steps"]

    def events(step):
        return [(item["layer"], item["function"], item["script_slots"]) for item in step["events"]]

    if case in (None, "interrupt"):
        frame = load("interrupt")[2]
        x = next(channel["value"][0] for channel in frame["channels"] if channel["slot"] == 2 and channel["property"] == "AnchoredPosition")
        sprite = next(channel["value"]["slice"] for channel in frame["channels"] if channel["slot"] == 1 and channel["property"] == "SpriteFrame")
        assert isclose(x, 2302 / 45, abs_tol=1e-5) and sprite == 4, (x, sprite)
        assert frame["override"]["state"] == "W" and frame["override"]["transition"]["active"]["source_is_frozen"]
        assert frame["triggers_after"]["Cut"] is False and events(frame) == [("Base", "B1", [1]), ("Override", "W0", [1])]
    if case in (None, "locked"):
        locked = load("locked")
        assert all(frame["override"]["state"] == "V" and frame["triggers_after"]["Cut"] is True for frame in locked[2:5])
        assert locked[4]["override"]["transition"]["completed"] == 0
        assert locked[5]["override"]["state"] == "W" and locked[5]["triggers_after"]["Cut"] is False
        assert [name for _, name, _ in events(locked[1])] == ["A1", "B0"]
    if case in (None, "budget"):
        initial, following = load("budget")
        assert events(initial) == [("Base", f"Head{index:02}", [1]) for index in range(63)] + [("Override", "Upper0", [1])]
        assert events(following) == [("Base", "BaseBudget1", [1]), ("Override", "UpperBudget1", [1])]
    print(f"AOL {case or 'interruption, lock and event budget'} passed for {directory}")


def invoke(command, cwd, log, expected=0):
    with log.open("wb") as output:
        result = subprocess.run([str(arg) for arg in command], cwd=cwd, stdout=output, stderr=subprocess.STDOUT, check=False)
    print(f"{log.name}: exit {result.returncode}")
    if expected is not None:
        assert result.returncode == expected, f"expected exit {expected}, got {result.returncode}: {log}"
    return result.returncode


def check_bone_pose(actual, expected):
    angle_error = (actual["rotation_deg"] - expected["rotation_deg"] + 180) % 360 - 180
    assert isclose(angle_error, 0.0, rel_tol=0.0, abs_tol=1e-5), (actual, expected)
    for field in ("translation", "scale"):
        assert all(isclose(a, b, rel_tol=0.0, abs_tol=1e-5) for a, b in zip(actual[field], expected[field], strict=True)), (actual, expected)


def read_bone_trace(path, case, weight, angle):
    report = json.loads(path.read_text(encoding="utf-8"))
    assert (report["schema_version"], report["case"]) == (1, case)
    assert report["event_summary"] == dict(dispatched=0, slot_commits=0, slot_rollbacks=0, skipped=0, warnings=0), report["event_summary"]
    first, = report["steps"]
    layer = first["override"]
    assert (first["step"], first["state"], first["raw_tick"], first["local_tick"]) == (0, "BaseBone", 0, 0)
    assert (layer["step"], layer["state"], layer["raw_tick"], layer["local_tick"], layer["weight"]) == (0, "OverrideBone", 0, 0, weight)
    assert first["events"] == first["diagnostics"] == []
    assert first["bone_overrides"] == [1, 2], first["bone_overrides"]
    stopped = report["stop"]
    assert (stopped["step"], stopped["bone_overrides"], stopped["base_state_present"], stopped["override_state_present"]) == (0, [], False, False), stopped
    poses = []
    for frame, expected in (
        (first, ((angle, [3.0, -2.0], [1.2, 0.8]), (0, [3 - 4 * weight, -2 + 8 * weight], [1.2 - 0.4 * weight, 0.8 + 0.8 * weight]))),
        (stopped, ((0, [0.0, 0.0], [1.0, 1.0]), (0, [1.0, 0.0], [1.0, 1.0]))),
    ):
        bones = [item for item in frame["channels"] if item["property"].startswith("BonePose2D(")]
        assert [(item["slot"], item["property"]) for item in bones] == [(1, "BonePose2D(1)"), (1, "BonePose2D(2)")], bones
        for item, (rotation, translation, scale) in zip(bones, expected, strict=True):
            # Compare the same pose fields with tolerance across the two hosts below.
            actual = item.pop("value")
            try:
                check_bone_pose(actual, dict(rotation_deg=rotation, translation=translation, scale=scale))
            except AssertionError as error:
                stage = "F0" if frame is first else "Stop"
                raise AssertionError(f"{path}: {stage} {item['property']} {error}") from error
            poses.append(actual)
    return report, poses


def check_bone(output, runs=None, candidates=None):
    cases = {}
    for percent, weight, angle in BONE_CASES:
        case = f"bone-weight-{percent}"
        paths = {host: output / host / f"{case}.json" for host in ("editor", "player")}
        verdict = {"weight": weight, "rotation_deg": angle, "traces": {host: path.relative_to(output).as_posix() for host, path in paths.items()}}
        if runs is not None:
            verdict["runs"] = runs[case]
        try:
            assert runs is None or all(run["exit_code"] == 0 for run in runs[case].values()), "host command failed"
            editor, editor_poses = read_bone_trace(paths["editor"], case, weight, angle)
            player, player_poses = read_bone_trace(paths["player"], case, weight, angle)
            assert editor == player, "Editor and Player trace metadata differ"
            for left, right in zip(editor_poses, player_poses, strict=True):
                check_bone_pose(left, right)
            verdict["result"] = "passed"
        except (AssertionError, OSError, ValueError, KeyError, TypeError) as error:
            verdict.update(result="failed", error=str(error) or "trace assertion failed")
        cases[case] = verdict
    receipt = output / ("bone-comparison.json" if runs is not None else "bone-recheck.json")
    receipt.write_text(json.dumps({"candidates": candidates, "cases": cases}, indent=2) + "\n", encoding="utf-8")
    passed = sum(case["result"] == "passed" for case in cases.values())
    print(f"AOL bone {passed}/{len(cases)} cases passed: {receipt}")
    if passed != len(cases):
        raise SystemExit(1)


def verify_bone(editor, player, output):
    output.mkdir(parents=True, exist_ok=False)
    project = output / "project"
    prepare_bone(project)
    hosts = {"editor": (editor, "--verify-animator-override-layer"), "player": (player, "--animator-override-layer-trace")}
    candidates = {}
    for host, (binary, _) in hosts.items():
        with binary.open("rb") as file:
            candidates[host] = {"path": str(binary), "sha256": file_digest(file, "sha256").hexdigest()}
        (output / host).mkdir()
    runs = {}
    for percent, _, _ in BONE_CASES:
        case = f"bone-weight-{percent}"
        scene_path = FIXTURE / f"scenes/BoneWeight{percent}.mscene.ron"
        runs[case] = {}
        for host, (binary, flag) in hosts.items():
            directory = output / host
            log = directory / f"{case}.log"
            command = [binary, "--nographics", flag, directory, "--project", project, "--scene", scene_path]
            try:
                exit_code = invoke(command, project, log, expected=None)
            except OSError as error:
                exit_code = None
                log.write_text(f"{error}\n", encoding="utf-8")
            runs[case][host] = {"log": log.relative_to(output).as_posix(), "exit_code": exit_code}
    check_bone(output, runs, candidates)


def compatibility(editor, output, selected_kind=None):
    results = {}
    for kind in COMPATIBILITY if selected_kind is None else (selected_kind,):
        pack, name, cases = COMPATIBILITY[kind]
        directory = output / kind
        directory.mkdir(parents=True, exist_ok=True)
        pack = Path("assets") / pack
        scene_path = pack / f"scenes/{name}.mscene.ron"
        variants = (("base", None), ("muted", 0.0), ("weighted", 0.5))
        with TemporaryDirectory(dir=directory) as temporary:
            project = Path(temporary)
            copytree(ROOT / pack, project / pack)
            clip(project, "CompatibilityOverlay", [continuous(2, "AnchoredPosition", "(99.0, 0.0)")])
            path = project / pack / f"Animations/{name}.controller.ron"
            original = path.read_text(encoding="utf-8")
            for variant, weight in variants:
                if weight is not None:
                    graph_source = graph(("CompatibilityOverlay",))
                    source, count = re.subn(r'(?m)^( +)current_state:', rf'\1override_layer_2d: Some((weight: {weight}, {graph_source})),\n\1current_state:', original, count=1)
                    assert count == 1
                    path.write_text(source, encoding="utf-8")
                invoke([editor, "--nographics", "--verify-animator-override-layer", directory / variant,
                        "--project", project, "--scene", scene_path], project, directory / f"{variant}.log")
        for case in cases:
            baseline = json.loads((directory / "base" / f"{case}.json").read_text(encoding="utf-8"))
            for variant, weight in variants[1:]:
                report = json.loads((directory / variant / f"{case}.json").read_text(encoding="utf-8"))
                assert report["event_summary"] == baseline["event_summary"], (case, variant)
                for base, layered in zip(baseline["steps"], report["steps"], strict=True):
                    context = kind, case, variant, base["step"]
                    assert (layered["override"]["weight"], layered["override"]["state"]) == (weight, "CompatibilityOverlay"), context
                    for event in layered["events"]:
                        assert event.pop("layer") == "Base", context
                    assert all(base[key] == layered[key] for key in base if key != "channels"), context
                    for lower, mixed in zip(base["channels"], layered["channels"], strict=True):
                        if weight != 0.0 and (lower["slot"], lower["property"]) == (2, "AnchoredPosition"):
                            assert (mixed["slot"], mixed["property"]) == (2, "AnchoredPosition"), context
                            expected = [(x + target) * 0.5 for x, target in zip(lower["value"], [99.0, 0.0], strict=True)]
                            assert all(isclose(actual, target, rel_tol=0.0, abs_tol=1e-5) for actual, target in zip(mixed["value"], expected, strict=True)), context
                        else:
                            assert lower == mixed, context
        results[kind] = {"cases": list(cases), "weights": [0.0, 0.5], "result": "passed"}
    receipt = f"compatibility-{selected_kind}.json" if selected_kind else "compatibility.json"
    (output / receipt).write_text(json.dumps(results, indent=2), encoding="utf-8")


def cooked(cli, project, output, compare):
    results = {}
    for name, case in (("Weight0", "weight-0"), ("Transition", "override-transition")):
        directory = output / case
        directory.mkdir(parents=True)
        with TemporaryDirectory(dir=directory) as temporary:
            scratch = Path(temporary)
            package = scratch / "package"
            scene_path = FIXTURE / f"scenes/{name}.mscene.ron"
            with TemporaryDirectory(dir=scratch) as source_dir:
                source = Path(source_dir)
                copytree(project / FIXTURE, source / FIXTURE)
                (source / "meproject.ron").write_text(f'(name: "AOL {name}", engine_version: "2.0.0-alpha.0", startup_scene: "{scene_path.as_posix()}")', encoding="utf-8")
                build_exit = invoke([cli, "build", source, "--target", "windows", "--out", package], scratch, directory / "cook.log")
                if name == "Weight0":
                    (source / UPPER_TEXTURE).unlink()
                    bad_cook = invoke([cli, "build", source, "--target", "windows", "--out", scratch / "missing-package"], scratch,
                                      directory / "missing-cook.log", expected=3)
                    assert "Override Layer" in (directory / "missing-cook.log").read_text(encoding="utf-8", errors="replace")
            player = package / "me-player.exe"
            assert player.is_file(), "place the candidate Player next to CLI before Cook"
            # The temporary source is gone. Remove the optional RON scene from the package too.
            (package / scene_path).unlink(missing_ok=True)
            player_command = [player, "--nographics", "--animator-override-layer-trace", directory]
            player_exit = invoke(player_command, package, directory / "player.log")
            report = json.loads((directory / "package-vfs.json").read_text(encoding="utf-8"))
            assert report["loader"] == "package-vfs" and report["scene"] == scene_path.with_suffix(".bin").as_posix(), report
            assert json.loads((directory / f"{case}.json").read_text(encoding="utf-8")) == json.loads((compare / f"{case}.json").read_text(encoding="utf-8")), case
            results[case] = {"cook_exit": build_exit, "player_exit": player_exit, "equal_to": str(compare / f"{case}.json")}
            if name == "Weight0":
                assert clip_path("OverridePose").as_posix() in report["animation_assets"], report
                assert UPPER_TEXTURE.as_posix() in report["sprites"], report
                (package / UPPER_TEXTURE).unlink()
                negative_exit = invoke([*player_command[:-1], directory / "missing-sprite"], package, directory / "missing-sprite.log", expected=1)
                assert "Override Layer" in (directory / "missing-sprite.log").read_text(encoding="utf-8", errors="replace")
                results[case].update(missing_sprite_exit=negative_exit, missing_cook_exit=bad_cook)
    (output / "cooked-comparison.json").write_text(json.dumps(results, indent=2), encoding="utf-8")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    actions = parser.add_mutually_exclusive_group(required=True)
    actions.add_argument("--prepare", type=Path, help="Generate an isolated replay project under tmp/docs-artifacts")
    actions.add_argument("--prepare-bone", type=Path, help="Generate just the isolated bone replay project")
    actions.add_argument("--bone", type=Path, nargs=3, metavar=("EDITOR", "PLAYER", "OUT"), help="Generate and run both headless hosts and compare the bone traces in a new output directory")
    actions.add_argument("--check-bone", type=Path, help="Compare existing bone traces in OUT/editor and OUT/player")
    actions.add_argument("--check", type=Path, nargs="+", help="Check one or more directories of fixed-step traces")
    actions.add_argument("--check-special", type=Path, help="Check interruption, locking and event-budget traces")
    actions.add_argument("--compatibility", type=Path, nargs=2, metavar=("EDITOR", "OUT"), help="Compare base motion fixtures at override weights 0 and 0.5")
    actions.add_argument("--cooked", type=Path, nargs=4, metavar=("CLI", "PROJECT", "OUT", "EDITOR_TRACES"), help="Cook and compare isolated Windows Player traces")
    parser.add_argument("--case", choices=("interrupt", "locked", "budget"), help="Check a single --check-special trace")
    parser.add_argument("--kind", choices=tuple(COMPATIBILITY), help="Replay a single --compatibility graph kind")
    args = parser.parse_args()
    if args.case and not args.check_special:
        parser.error("--case requires --check-special")
    if args.kind and not args.compatibility:
        parser.error("--kind requires --compatibility")
    if args.prepare:
        prepare(args.prepare)
    elif args.prepare_bone:
        prepare_bone(args.prepare_bone)
    elif args.bone:
        verify_bone(*(path.resolve() for path in args.bone))
    elif args.check_bone:
        check_bone(args.check_bone)
    elif args.check:
        for directory in args.check:
            check(directory)
    elif args.check_special:
        check_special(args.check_special, args.case)
    elif args.compatibility:
        compatibility(*(path.resolve() for path in args.compatibility), selected_kind=args.kind)
    else:
        cooked(*(path.resolve() for path in args.cooked))
