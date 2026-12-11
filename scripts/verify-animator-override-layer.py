"""Prepare the AOL replay project and check Editor Game / Player JSON traces."""

import argparse
import json
from math import isclose
from pathlib import Path
import re
from shutil import copyfile, copytree
from uuid import NAMESPACE_URL, uuid5


ROOT = Path(__file__).resolve().parents[1]
SAMPLE = Path("assets/sprite-canvas-animation")
FIXTURE = Path("assets/animator-override-layer")
TEXTURE = FIXTURE / "Textures/Frames.png"
RECEIVER = FIXTURE / "Scripts/Events.js"
WEIGHTS = (0.0, 0.25, 0.5, 1.0)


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


def frame_fields(slice_id):
    return f'sprite_path: "{TEXTURE.as_posix()}", sprite_slice_id: {slice_id}'


def discrete(slot, property_name, slice_id):
    return f"(slot: {slot}, kind: {property_name}(keys: [(tick: 0, value: (sprite_guid: {guid(TEXTURE)}, {frame_fields(slice_id)}))]))"


def continuous(slot, property_name, first, last=None):
    end = "" if last is None else f", (tick: 4, value: {last})"
    return f"(slot: {slot}, kind: {property_name}(interpolation: Linear, keys: [(tick: 0, value: {first}){end}]))"


def clip(project, name, tracks, event_ticks=(), wrap="Loop"):
    events = [f'(tick: {tick}, slot: 0, function: "{name}{tick}", param: None)' for tick in event_ticks]
    write(project, clip_path(name), f'(version: 1, name: "{name}", ticks_per_second: 60, duration_ticks: 4, wrap_mode: {wrap}, '
          f'tracks: [{", ".join(tracks)}], events: [{", ".join(events)}])\n', "Animation2DClip")


def state(name):
    motion = "" if name == "Empty" else f"motion_2d: Some({asset_ref(clip_path(name))}),"
    looping = "false" if name == "Rising" else "true"
    return (f'(name: "{name}", motion: "", {motion} speed: 1.0, duration: 0.06666667, looping: {looping}, '
            f'position: ({158.0 if name in ("A", "U", "Rising", "BasePose", "OverridePose", "Out") else 364.0}, 92.0), bob_amp: 0.0, spin_deg: 0.0)')


def edge(source, target):
    return (f'(from_state: "{source}", to_state: "{target}", duration: 0.0625, '
            'blend_2d: (duration_sec: 0.0625, curve: Linear, discrete_switch_weight: 0.5, interruptible: true), '
            'has_exit_time: true, exit_time: 0.25, condition: Some((param: "Go", op: IfTrue, threshold: 0.0)))')


def graph(states, transition=False):
    return f'default_state: "{states[0]}", states: [{", ".join(map(state, states))}], transitions: [{edge(*states) if transition else ""}]'


def scene(project, template, name, base, upper, weight):
    controller = FIXTURE / f"Animations/{name}.controller.ron"
    path = FIXTURE / f"scenes/{name}.mscene.ron"
    write(project, controller, f'''(
    controller_name: "{name}", entry_pos: (12.0, 96.0), any_state_pos: (12.0, 224.0), exit_pos: (568.0, 224.0),
    {graph(base, len(base) == 2)}, parameters: [(name: "Go", value: Trigger(false))],
    override_layer_2d: Some((weight: {weight}, {graph(upper, len(upper) == 2)})),
    current_state: "{base[0]}", state_time: 0.0, normalized_time: 0.0, active_transition: None,
)\n''', "AnimatorController")
    source = re.sub(r'driver: Animator\(.*\),', f'driver: Animator({asset_ref(controller)}),', template)
    source = source.replace('name: "ExitCutoff"', f'name: "{name}"')
    source = source.replace('(slot: 2, target: Entity(520))', '(slot: 2, target: Entity(520)), (slot: 3, target: Entity(520))')
    source = re.sub(r'sprite_guid: Some\(.*?\), sprite_path: "[^"]+", sprite_slice_id: 6',
                    lambda match: f'sprite_guid: Some({guid(TEXTURE)}), {frame_fields(1 if match.start() < source.index("ui_image:") else 4)}', source)
    source = source.replace('draw_mode: Simple, light_mode: Unlit, color: (1.0, 1.0, 1.0, 1.0)',
                            'draw_mode: Simple, light_mode: Unlit, color: (1.0, 1.0, 1.0, 0.75)')
    source = source.replace('draw_mode: Simple, color:', 'draw_mode: Filled, fill: (method: Horizontal, amount: 1.0), color:')
    script = f'scripts: [(slot_id: 1, enabled: true, script_guid: Some({guid(RECEIVER)}), script_path: "{RECEIVER.as_posix()}", fields: [])],'
    source = re.sub(r'scripts: .*', script if name == "Transition" else "", source)
    write(project, path, source, "Scene")


def prepare(project):
    copytree(ROOT / SAMPLE, project / SAMPLE, dirs_exist_ok=True)
    slices = [f'(id: {index + 1}, name: "Slice{index + 1}", rect_px: ({index * 6}, 0, 6, 8))' for index in range(6)]
    write(project, TEXTURE, "", "Sprite", f"sprite: (pixels_per_unit: 8.0, filter_mode: Nearest, mode: Multiple, next_slice_id: 7, slices: [{', '.join(slices)}])")
    copyfile(ROOT / SAMPLE / "Textures/AnimationFrames.png", project / TEXTURE)
    clip(project, "BasePose", [continuous(2, "AnchoredPosition", "(10.0, 0.0)"), continuous(2, "ImageOpacity", 0.25),
                              continuous(2, "ImageFillAmount", 0.25), discrete(1, "SpriteFrame", 1)])
    clip(project, "OverridePose", [continuous(3, "AnchoredPosition", "(30.0, 0.0)"), continuous(3, "ImageOpacity", 0.75),
                                  continuous(1, "SpriteOpacity", 0.25), discrete(1, "SpriteFrame", 3), discrete(3, "ImageFrame", 6)])
    for name, x, slice_id, ticks in (("A", 10, 1, (0, 1)), ("B", 30, 2, (0, 1, 4)), ("U", 50, 3, (0, 1)), ("V", 90, 4, (0, 1, 4))):
        clip(project, name, [continuous(2 if name in "AB" else 3, "AnchoredPosition", f"({x}.0, 0.0)"), discrete(1, "SpriteFrame", slice_id)], ticks)
    clip(project, "Rising", [continuous(2, "AnchoredPosition", "(10.0, 0.0)", "(50.0, 0.0)"), discrete(1, "SpriteFrame", 1)], wrap="Once")
    clip(project, "Out", [continuous(3, "AnchoredPosition", "(70.0, 0.0)"), discrete(1, "SpriteFrame", 3)])
    handlers = ", ".join(f'{name}() {{ this.lastEvent = "{name}"; }}' for name in ("A0", "A1", "B0", "B1", "B4", "U0", "U1", "V0", "V1", "V4"))
    write(project, RECEIVER, f'''export default {{
  onStart() {{ this.step = 0; }},
  onFixedUpdate(ctx) {{
    const step = ++this.step;
    if (step === 5) ctx.setAnimatorOverrideWeight(ctx.entity, -1);
    if (step === 6) {{ ctx.setAnimatorOverrideWeight(ctx.entity, 0.5); ctx.setAnimatorOverrideWeight(ctx.entity, NaN); }}
  }},
  {handlers},
}};\n''', "Script")
    template = (ROOT / "assets/animator-blend-tree-2d-directional/scenes/ExitCutoff.mscene.ron").read_text(encoding="utf-8")
    for percent, weight in zip((0, 25, 50, 100), WEIGHTS):
        scene(project, template, f"Weight{percent}", ("BasePose",), ("OverridePose",), weight)
    scene(project, template, "Transition", ("A", "B"), ("U", "V"), 0.5)
    scene(project, template, "MissingTracks", ("Rising",), ("Out", "Empty"), 0.5)
    controller = FIXTURE / "Animations/LegacyWithOverride.controller.ron"
    source = (ROOT / SAMPLE / "Animations/Animation.controller.ron").read_text(encoding="utf-8")
    write(project, controller, source.replace('    current_state:', f'    override_layer_2d: Some((weight: 0.0, {graph(("BasePose",))})),\n    current_state:'), "AnimatorController")
    source = (ROOT / SAMPLE / "scenes/Animator.mscene.ron").read_text(encoding="utf-8")
    write(project, FIXTURE / "scenes/LegacyWithOverride.mscene.ron",
          re.sub(r'driver: Animator\(.*\),', f'driver: Animator({asset_ref(controller)}),', source), "Scene")
    print(f"AOL replay project prepared at {project}")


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


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    actions = parser.add_mutually_exclusive_group(required=True)
    actions.add_argument("--prepare", type=Path, help="Generate an isolated replay project under tmp/docs-artifacts")
    actions.add_argument("--check", type=Path, nargs="+", help="Check one or more directories of fixed-step traces")
    args = parser.parse_args()
    if args.prepare:
        prepare(args.prepare)
    else:
        for directory in args.check:
            check(directory)
