#!/usr/bin/env python3
"""Generate the PT2 Cook project and compare offscreen Editor and Player reports."""

import argparse
import hashlib
import json
import math
from pathlib import Path
import re
import shutil
import subprocess
import uuid


DT = 1 / 60
ASSETS = Path("assets/scenes")
LEGACY = Path("crates/me-scene/src/format/fixtures/particle-trails-v72.bin")
SCRIPT = Path("assets/particles-2d-noise/assets/scripts/MoveWall.js")
CASES = {
    "Track": 9, "RandomSpeed": 4, "Static": 8, "Threshold": 4, "Local": 4, "World": 4,
    "Death": 4, "Replace": 4, "ReplaceTwice": 4, "Freeze": 5, "Collision": 4,
    "Budget": 4, "BudgetReverse": 4, "BudgetOne": 4, "Prewarm": 4, "Disable": 9,
}
BASIC = "PT2.mscene.ron"


def require(condition, message):
    if not condition:
        raise RuntimeError(message)


def write_json(path, value):
    path.write_text(json.dumps(value, indent=2) + "\n", encoding="utf-8")


def sha(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def sidecar(scene):
    guid = uuid.uuid5(uuid.NAMESPACE_URL, f"MEgine/PT2/{scene.name}")
    value = "((" + ", ".join(str(octet) for octet in guid.bytes) + "))"
    Path(f"{scene}.meta").write_text(f"(schema_version: 2, guid: {value}, importer: Scene)\n", encoding="utf-8")
    return value


def project_manifest(root, startup, scenes=()):
    rows = ", ".join(f'(guid: {guid}, path: "{path.as_posix()}", enabled: true)' for path, guid in scenes)
    catalog = f", scenes: Some([{rows}])" if rows else ""
    (root / "meproject.ron").write_text(
        f'(schema_version: 1, name: "PT2", engine_version: "2.0.0-alpha.0", startup_scene: "{startup.as_posix()}"{catalog})\n',
        encoding="utf-8",
    )


def entity(record, name, position=(0.0, 0.0, 0.0), fields="", parent=None):
    parent = "None" if parent is None else f"Some({parent})"
    return (f'(stable_id: {record}, name: "{name}", tag: "", active: true, parent_id: {parent}, sibling_index: {record}, '
            f'translation: {position}, rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0), {fields}),')


def emitter(record=2, position=(0.0, 0.0, 0.0), parent=None, *, speed=(60.0, 60.0), life=8,
            space="World", bursts=((0, 1),), distance=0.0, points=3, capacity=32, duration=16,
            looping=False, prewarm=False, extra=""):
    births = ", ".join(f"(time_seconds: {tick * DT}, count: {count})" for tick, count in bursts)
    return entity(record, f"Emitter{record}", position, f"""particle_system_2d: Some((
        seed: Fixed(7), shape: Point, simulation_space: {space}, direction_degrees: (0.0, 0.0),
        duration: {duration * DT}, looping: {str(looping).lower()}, prewarm: {str(prewarm).lower()},
        rate_per_second: 0.0, bursts: [{births}], max_particles: {capacity},
        start_speed: {speed}, lifetime: ({life * DT}, {life * DT}),
        start_size: (0.25, 0.25), start_color: (1.0, 1.0, 1.0, 1.0), light_mode: Unlit, {extra}
        trails: Some((max_points_per_particle: {points}, min_vertex_distance: {distance}, width: 0.5,
            color_gradient: [(t: 0.0, value: (0.0, 0.0, 1.0, 0.0)), (t: 1.0, value: (0.0, 0.0, 1.0, 0.5))])),
    )),""", parent)


def prepare(root):
    source = root / "source"
    (source / ASSETS).mkdir(parents=True)
    camera = entity(1, "MainCamera", (0.0, 0.0, 10.0), """camera: Some((projection: Orthographic,
        orthographic_size: 4.5, fov_y_degrees: 60.0, near: 0.1, far: 100.0, clear_flags: SolidColor,
        clear_color: (0.0, 0.0, 0.0, 1.0), active: true)),""")
    wall = entity(4, "LethalWall", (1.625, 0.0, 0.0),
                  "collider_2d: Some((shape: Cuboid(half_extents: (0.125, 2.0)), is_sensor: false)),")
    ring = "ring_buffer: PauseUntilReplaced,"
    lethal = "collision: (enabled: true, radius_scale: 0.0, lifetime_loss: 1.0),"
    parent = entity(3, "EmitterParent")
    budget = lambda a, b: [emitter(points=2, life=3, extra=f"order_in_layer: {a},"),
                           emitter(3, (0.0, 2.0, 0.0), points=2, extra=f"order_in_layer: {b},")]
    rows = {
        "Track": [emitter()], "RandomSpeed": [emitter(speed=(30.0, 90.0))],
        "Static": [emitter(speed=(0.0, 0.0))], "Threshold": [emitter(distance=2.0)],
        "Local": [parent, emitter(parent=3, space="Local")], "World": [parent, emitter(parent=3)],
        "Death": [parent, emitter(parent=3, life=2, capacity=1, bursts=((0, 1), (2, 1)))],
        "Replace": [parent, emitter(parent=3, capacity=1, bursts=((0, 1), (2, 1)), extra=ring)],
        "ReplaceTwice": [parent, emitter(parent=3, capacity=1, bursts=((0, 1), (2, 2)), extra=ring)],
        "Freeze": [emitter(life=2, capacity=1, extra=ring)],
        "Collision": [parent, emitter(parent=3, capacity=1, bursts=((0, 1), (2, 1)), extra=lethal), wall],
        "Budget": budget(1, 0), "BudgetReverse": budget(0, 1),
        "Prewarm": [emitter(duration=3, life=12, looping=True, prewarm=True)], "Disable": [emitter()],
    }
    catalog = []
    for name, entities in rows.items():
        relative = ASSETS / case_path(name)
        scene = source / relative
        scene.write_text(f'(schema_version: 79, name: "{name}", entities: [\n' + "\n".join([camera, *entities]) + "\n])\n",
                         encoding="utf-8")
        catalog.append((relative, sidecar(scene)))
    project_manifest(source, ASSETS / BASIC, catalog)
    actions = {
        "move3": [{"after_frame": 2, "action": "move_x", "id": 3, "x": 3}],
        "move8": [{"after_frame": 2, "action": "move_x", "id": 3, "x": 8}],
        "disable": [{"after_frame": 3, "action": "disable_trails", "id": 2}],
    }
    for name, value in actions.items():
        write_json(root / f"{name}.json", value)
    return source


def case_path(name):
    if name == "Track":
        return BASIC
    return f"{'Budget' if name == 'BudgetOne' else name}.mscene.ron"


def compare(left, right, path):
    if type(left) is float or type(right) is float:
        require(type(left) in (int, float) and type(right) in (int, float)
                and math.isclose(left, right, rel_tol=0, abs_tol=1e-4), f"{path}: {left} != {right}")
    elif isinstance(left, dict) and isinstance(right, dict):
        require(left.keys() == right.keys(), f"{path}: different keys {left.keys() ^ right.keys()}")
        for key in left:
            compare(left[key], right[key], f"{path}.{key}")
    elif isinstance(left, (list, tuple)) and isinstance(right, (list, tuple)):
        require(len(left) == len(right), f"{path}: {len(left)} != {len(right)} entries")
        for index, (a, b) in enumerate(zip(left, right)):
            compare(a, b, f"{path}[{index}]")
    else:
        require(type(left) is type(right) and left == right, f"{path}: {left!r} != {right!r}")


def trail(frame, emitter=0, space="world"):
    return [(history["ordinal"], [(point["step"], point[space][0]) for point in history["points"]])
            for history in frame["emitters"][emitter]["histories"]]


def check_closed(frames, name, start=0):
    for step, row in enumerate(frames[start:], start):
        require(row["retained"] == row["dropped"] == row["segments"] == row["ribbon_upload_instances"] == 0
                and all(not emitter["histories"] for emitter in row["emitters"])
                and all(draw["kind"] != "Trail" for draw in row["draws"]), f"{name} F{step}: closed path retained or drew trails")


def check_case(name, report):
    frames = [frame["trails"] for frame in report["frames"]]
    require([frame["frame"] for frame in report["frames"]] == list(range(CASES[name] + 1)), f"{name}: missing fixed steps")
    for index, frame in enumerate(frames):
        require(frame["emitters"] and all(e["seed"] == 7 for e in frame["emitters"]), f"{name} F{index}: incorrect seed")
    if name == "Track":
        compare([frame["segments"] for frame in frames], [0, 0, 1, 2, 2, 2, 2, 2, 2, 0], name)
        compare([frame["quads"] for frame in frames], [0] + [1] * 8 + [0], name)
        for step in range(1, 4):
            compare(trail(frames[step]), [(0, [(point, float(point - 1)) for point in range(1, step + 1)])], f"{name} F{step}")
        compare(trail(frames[4]), [(0, [(2, 1.0), (3, 2.0), (4, 3.0)])], name)
        require(frames[9]["retained"] == 0, f"{name} F9: expired history remains")
        for actual, expected in zip(frames[3]["probes"], [[0, 0, 97], [0, 0, 135], [255, 255, 255], [0, 0, 0]], strict=True):
            require(all(abs(a - b) <= (0 if b == 0 else 1) for a, b in zip(actual[:3], expected)), f"{name} F3: {actual} != {expected}")
        require(frames[4]["probes"][0][:3] == [0, 0, 0], f"{name} F4: old tail remains visible")
    if name == "RandomSpeed":
        compare(trail(frames[4]), [(0, [(2, 1.1130261), (3, 2.2260522), (4, 3.3390782)])], name)
    if name == "Static":
        for row in frames[1:]:
            require(row["retained"] == row["quads"] == 1 and row["segments"] == 0 and row["probes"][0][:3] == [0, 0, 0], name)
            compare(trail(row), [(0, [(1, 0.0)])], name)
    if name == "Threshold":
        compare([row["segments"] for row in frames], [0, 0, 0, 1, 1], name)
        compare(trail(frames[4]), [(0, [(1, 0.0), (3, 2.0)])], name)
    if name in {"Local", "World"}:
        x = 3.0 if name == "Local" else 0.0
        compare(trail(frames[3]), [(0, [(1, x), (2, x + 1), (3, x + 2)])], name)
        require(frames[3]["segments"] == 2 and frames[3]["quads"] == 1, name)
    if name in {"Death", "Replace", "ReplaceTwice", "Collision"}:
        ordinal = 2 if name == "ReplaceTwice" else 1
        compare(trail(frames[3]), [(ordinal, [(3, 8.0)])], name)
        require(frames[2]["segments"] == 1 and frames[3]["quads"] == 1 and frames[3]["segments"] == 0
                and frames[3]["probes"][0][:3] == [0, 0, 0] and frames[4]["segments"] == 1, name)
        if name == "Collision":
            emitter = next(row for row in report["frames"][3]["emitters"] if row["id"] == 2)
            require(emitter["collision"]["step_killed"] == 1, "Collision: replacement was not caused by a lethal hit")
    if name == "Freeze":
        for row in frames[3:]:
            compare(trail(row), trail(frames[2]), name)
            require(row["quads"] == row["segments"] == 1, name)
    if name in {"Budget", "BudgetReverse"}:
        for key, expected in {"retained": [0, 2, 3, 3, 2], "dropped": [0, 0, 1, 2, 2],
                              "quads": [0, 2, 2, 2, 1], "segments": [0, 0, 1, 1, 1]}.items():
            compare([row[key] for row in frames], expected, f"{name}.{key}")
        compare(trail(frames[3]), [(0, [(2, 1.0), (3, 2.0)])], name)
        compare(trail(frames[4], 1), [(0, [(1, 0.0), (4, 3.0)])], name)
    if name == "BudgetOne":
        compare([row["retained"] for row in frames], [0, 1, 1, 1, 1], name)
        for row in frames[:4]:
            require(not trail(row, 1) and row["segments"] == 0, name)
        compare(trail(frames[4], 1), [(0, [(4, 3.0)])], name)
    if name == "Prewarm":
        require(frames[0]["emitters"][0]["prewarm_steps"] == 3 and frames[0]["retained"] == 3 and frames[0]["segments"] == 2, name)
    if name == "Disable":
        require(frames[3]["segments"] == 2 and any(row["quads"] for row in frames[4:]), name)
        check_closed(frames, name, start=4)


def verify(root, source, binaries, receipt):
    editor, player, cli = [binaries / f"me-{name}.exe" for name in ("editor", "player", "cli")]
    receipt["binaries_sha256"] = {exe.name: sha(exe) for exe in (editor, player, cli)}

    def run(label, executable, *args):
        log_path = root / f"{label}.log"
        command = list(map(str, (executable, *args)))
        with log_path.open("w", encoding="utf-8") as log:
            print(subprocess.list2cmdline(command), file=log, flush=True)
            result = subprocess.run(command, stdout=log, stderr=subprocess.STDOUT, check=False)
        receipt["runs"][label] = result.returncode
        require(result.returncode == 0, f"{label} exited {result.returncode}. See {log_path}")

    def replay(label, executable, project, scene, steps, *flags):
        output = root / f"{label}.json"
        mode = "--verify-particles-2d-subemitters" if executable == editor else "--particle-2d-subemitters-report"
        viewport = [] if executable == editor else ["--width", "320", "--height", "180"]
        run(label, executable, "--nographics", mode, output, "--project", project, "--scene", scene, "--frames", steps,
            "--particle-2d-trail-evidence", *viewport, *flags)
        return json.loads(output.read_text(encoding="utf-8"))

    run("editor-ui", editor, "--nographics", "--verify-particles-2d", root / "editor-ui", "--pt2")
    cooked = root / "cooked"
    run("cook", cli, "build", source, "--target", "windows", "--out", cooked)
    packaged = cooked / player.name
    require(sha(packaged) == receipt["binaries_sha256"][player.name], "Cook packaged an unexpected Player executable")
    track_f3 = None
    for name, steps in CASES.items():
        scene = (ASSETS / case_path(name)).with_suffix(".bin")
        with (cooked / scene).open("rb") as stream:
            magic = stream.read(8)
        require(re.fullmatch(rb"MSCEN(?:E[0-9]{2}|[1-9][0-9]{2})", magic), f"{name}: Cook did not produce a scene BIN")
        flags = []
        if name in {"Local", "World", "Death", "Replace", "ReplaceTwice", "Collision", "Disable"}:
            action = "disable" if name == "Disable" else "move3" if name in {"Local", "World"} else "move8"
            flags += ["--particle-2d-subemitter-actions", root / f"{action}.json"]
        if name.startswith("Budget"):
            flags += ["--particle-2d-trail-point-budget", "1" if name == "BudgetOne" else "3"]
        left = replay(f"{name}-editor", editor, cooked, scene, steps, *flags)
        right = replay(f"{name}-player", packaged, cooked, scene, steps, *flags)
        compare(left, right, name)
        check_case(name, left)
        if name == "Track":
            track_f3 = trail(left["frames"][3]["trails"])
        if name == "Prewarm":
            compare(trail(left["frames"][0]["trails"]), track_f3, "prewarm versus stepped F3")
        receipt["compared"][name] = steps + 1

    legacy = root / "legacy"
    original = ASSETS / "ParticlePrewarmReplay.mscene.bin"
    (legacy / ASSETS).mkdir(parents=True)
    project_manifest(legacy, original)
    (legacy / "assets/scripts").mkdir(parents=True)
    shutil.copy2(SCRIPT, legacy / "assets/scripts" / SCRIPT.name)
    shutil.copy2(f"{SCRIPT}.meta", legacy / "assets/scripts" / f"{SCRIPT.name}.meta")
    shutil.copy2(LEGACY, legacy / original)
    sidecar(legacy / original)
    def scene_hashes(scene):
        path = legacy / scene
        return sha(path), sha(Path(f"{path}.meta"))

    original_hashes = scene_hashes(original)
    reference = replay("Legacy-bin-editor", editor, legacy, original, 9)
    compare(reference, replay("Legacy-bin-player", player, legacy, original, 9), "legacy BIN")
    require(scene_hashes(original) == original_hashes and original_hashes[0] == sha(LEGACY), "read-only replay changed original BIN or sidecar")
    reopened = replay("Legacy-bin-reopen", editor, legacy, original, 9, "--particle-2d-trail-save-reopen")
    archive = reopened.pop("archive")
    compare(reference, reopened, "saved legacy BIN")
    compare(reference, replay("Legacy-bin-saved-player", player, legacy, original, 9), "saved BIN Player")
    exported = legacy / ASSETS / archive["exported_ron"]
    canonical = exported.read_text(encoding="utf-8")
    emitter_tag = "particle_system_2d: Some(("
    require("trails:" not in canonical and canonical.count(emitter_tag) == archive["emitters"], "unexpected migrated legacy RON")
    missing, versions = re.subn(r"schema_version: \d+", "schema_version: 72", canonical, count=1)
    require(versions == 1 and missing != canonical, "missing-field control needs the legacy schema")
    explicit = canonical.replace(emitter_tag, f"{emitter_tag}trails: None,")
    for name, content in [("Missing", missing), ("Explicit", explicit)]:
        scene = ASSETS / f"{name}.mscene.ron"
        (legacy / scene).write_text(content, encoding="utf-8")
        sidecar(legacy / scene)
        source_hashes = scene_hashes(scene)
        for exe, end in [(editor, "editor"), (player, "player")]:
            compare(reference, replay(f"Legacy-{name}-{end}", exe, legacy, scene, 9), name)
        require(scene_hashes(scene) == source_hashes, f"read-only replay changed {scene} or sidecar")
        if name == "Missing":
            reopened = replay("Legacy-ron-reopen", editor, legacy, scene, 9, "--particle-2d-trail-save-reopen")
            reopened.pop("archive")
            compare(reference, reopened, "saved legacy RON")
            compare(reference, replay("Legacy-ron-saved-player", player, legacy, scene, 9), "saved RON Player")
    check_closed([frame["trails"] for frame in reference["frames"]], "legacy")
    receipt["compared"]["Legacy"] = 10


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, required=True, help="new directory under tmp/docs-artifacts")
    parser.add_argument("--bin-dir", type=Path, help="directory containing adjacent Editor, Player and CLI executables")
    args = parser.parse_args()
    root = args.out.resolve().relative_to(Path.cwd().resolve())
    require(root.is_relative_to("tmp/docs-artifacts") and len(root.parts) > 2, "--out must be under tmp/docs-artifacts")
    root.mkdir(parents=True, exist_ok=False)
    receipt = {"status": "failed", "runs": {}, "compared": {}}
    try:
        project = prepare(root)
        if args.bin_dir:
            verify(root, project, args.bin_dir.resolve(), receipt)
        receipt["status"] = "passed" if args.bin_dir else "fixture-only"
        print(f"PT2 {receipt['status']}: {sum(receipt['compared'].values())} compared steps. See {root / 'receipt.json'}")
    except Exception as error:
        receipt["error"] = str(error)
        raise
    finally:
        write_json(root / "receipt.json", receipt)


if __name__ == "__main__":
    main()
