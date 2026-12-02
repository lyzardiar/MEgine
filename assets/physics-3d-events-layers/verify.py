"""Run and compare fixed-candidate Editor and Player 3D physics evidence."""

import argparse
from copy import deepcopy
import hashlib
import json
import math
from pathlib import Path
import subprocess
import sys
import uuid

ROOT = Path(__file__).resolve().parents[2]
PACK = Path("assets/physics-3d-events-layers")
SCENE = PACK / "scenes/Main.mscene.ron"
SIDE = SCENE.with_name(SCENE.name + ".meta")
PROOF = ROOT / "tmp/docs-artifacts/testing-batches/physics-3d-events-layers"
FRAMES = (0, 30, 60)
MUTATED_FRAMES = (46, 90)
IDS = frozenset(map(str, (101, 102, 103, 201, 202, 203, 301, 302, 401, 402, 403)))
EPSILON = 1e-5
COUNTS = {"bodies": 9, "colliders": 11}
MUTATED_COUNTS = {"bodies": 8, "colliders": 10}
RAY_ACTORS = {102: "Mid_Sensor", 103: "Solid_Floor", 401: "Blocker_Wall", 403: "Back_Target"}
BASELINE_EVENTS = {("trigger", "enter", 102, 101), ("trigger", "exit", 102, 101), ("collision", "enter", 101, 103),
                   ("collision", "enter", 201, 203), ("collision", "enter", 301, 302), ("trigger", "enter", 402, 401)}
MUTATION_EXITS = [("collision", "exit", 301, 302), ("trigger", "exit", 402, 401)]


def require(condition, message):
    if not condition:
        raise ValueError(message)


def read(path):
    return json.loads(path.read_text(encoding="utf-8"))


def sha256(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def finite_vector(value, width, label):
    require(isinstance(value, list) and len(value) == width, f"{label} needs {width} coordinates")
    require(all(isinstance(axis, (int, float)) and math.isfinite(axis) for axis in value), f"{label} contains a non-finite coordinate")
    return value


def sequence(receipt, frame):
    events = receipt["events"]
    result = [(event["step"], event["stream"], event["kind"], event["first"], event["second"]) for event in events]
    steps = [event[0] for event in result]
    require(steps == sorted(steps) and all(1 <= step <= frame for step in steps), f"F{frame} has unordered or out-of-range event frames")
    require(len(set(result)) == len(result), f"F{frame} has duplicate events")
    for _, stream, kind, first, second in result:
        require(stream in ("collision", "trigger") and kind in ("enter", "exit"), "unknown event signature")
        require(str(first) in IDS and str(second) in IDS and first != second, "invalid event participants")
    return result


def compare(editor, player, frame):
    mutated = frame in MUTATED_FRAMES
    actor_ids = IDS - {"401"} if mutated else IDS
    counts = MUTATED_COUNTS if mutated else COUNTS
    for host, report in (("Editor", editor), ("Player", player)):
        require(report.get("schema") == 1 and report.get("frame") == frame and report.get("status") != "fail",
                f"{host} F{frame}: {report.get('error', 'unexpected report schema/frame')}")
        require(report["counts"] == counts and set(report["actors"]) == actor_ids, f"{host} F{frame}: handle counts or stable actor IDs differ")
        require(abs(report["fixed_dt"] - 1 / 60) <= 1e-8, f"{host} F{frame}: fixed tick is not 1/60")
    editor_events, player_events = sequence(editor, frame), sequence(player, frame)
    require(editor_events == player_events, f"F{frame}: Editor/Player event sequences differ at {first_difference(editor_events, player_events)}")
    for index, (a_event, b_event) in enumerate(zip(editor["events"], player["events"])):
        a_contact, b_contact = a_event["contact"], b_event["contact"]
        if a_event["stream"] == "trigger":
            require(a_contact is None and b_contact is None, f"F{frame} event {index}: trigger carried contact data")
            continue
        require(isinstance(a_contact, list) and isinstance(b_contact, list) and len(a_contact) == len(b_contact) == 2,
                f"F{frame} event {index}: collision contact payload is incomplete")
        for a_axis, b_axis in zip(a_contact, b_contact):
            require(finite_vector(a_axis, 3, "contact") == finite_vector(b_axis, 3, "contact"), f"F{frame} event {index}: contact payload differs")
    if mutated:
        exits = [event[1:] for event in editor_events if event[0] == 46 and event[2] == "exit" and {event[3], event[4]} & {301, 302, 401, 402}]
        require(exits == MUTATION_EXITS, f"F{frame}: expected the two F46 mutation exits in order, got {exits}")
    if frame in (60, 90):
        expected = BASELINE_EVENTS | set(MUTATION_EXITS) if mutated else BASELINE_EVENTS
        actual = {event[1:] for event in editor_events}
        require(actual == expected and len(editor_events) == len(expected), f"F{frame}: terminal track events differ from the fixture")
    maximum_position = maximum_rotation = 0.0
    for identifier in sorted(actor_ids):
        a, b = editor["actors"][identifier], player["actors"][identifier]
        position = math.dist(finite_vector(a["position"], 3, identifier), finite_vector(b["position"], 3, identifier))
        qa = finite_vector(a["rotation"], 4, identifier)
        qb = finite_vector(b["rotation"], 4, identifier)
        rotation = min(math.dist(qa, qb), math.dist(qa, [-axis for axis in qb]))
        require(position <= EPSILON and rotation <= EPSILON, f"F{frame} actor #{identifier}: position delta {position:.8g}, rotation delta {rotation:.8g}")
        maximum_position = max(maximum_position, position)
        maximum_rotation = max(maximum_rotation, rotation)
    ray_target, toi = (403, 6.6) if mutated else (401, 2.6)
    compare_hit(editor["track_d"], player["track_d"], ray_target, toi, False)
    if frame == 0:
        for key, identifier, toi, sensor in (("drop_solid", 103, 4.0, False), ("drop_sensor", 102, 1.6, True), ("track_d", 401, 2.6, False)):
            compare_hit(editor["rays_zero"][key], player["rays_zero"][key], identifier, toi, sensor)
    return {"events": len(editor_events), "counts": counts, "track_d": editor["track_d"], "maximum_position_error": maximum_position,
            "maximum_rotation_error": maximum_rotation, "maximum_contact_error": 0.0}


def first_difference(a, b):
    return next((index for index, (left, right) in enumerate(zip(a, b)) if left != right), min(len(a), len(b)))


def compare_hit(a, b, identifier, expected_toi, sensor):
    for hit in (a, b):
        require(hit["id"] == identifier and hit["name"] == RAY_ACTORS[identifier] and hit["sensor"] is sensor
                and abs(hit["toi"] - expected_toi) <= 0.01, f"ray hit #{identifier} at TOI {expected_toi} differs")
    require(abs(a["toi"] - b["toi"]) <= EPSILON, f"ray hit #{identifier} differs across hosts")


def compare_pixels(output, checkpoint, threshold):
    try:
        from PIL import Image, ImageChops
    except ImportError as error:
        raise ValueError("--capture requires Pillow for numeric PNG comparison") from error
    with Image.open(output / f"editor-{checkpoint}.png") as editor, Image.open(output / f"player-{checkpoint}.png") as player:
        require(editor.size == player.size == (1280, 720), f"{checkpoint}: image dimensions differ")
        difference = ImageChops.difference(editor.convert("RGBA"), player.convert("RGBA"))
        bands = difference.split()
        maximum = max(channel.getextrema()[1] for channel in bands)
        histogram = difference.histogram()
        channels = len(bands)
        mean = sum((index % 256) * count for index, count in enumerate(histogram)) / (1280 * 720 * channels)
        coverage = sum(any(pixel) for pixel in difference.getdata())
    return {"maximum_channel_delta": maximum, "mean_channel_delta": mean, "different_pixels": coverage, "threshold": threshold, "passed": maximum <= threshold}


def run(binary, args, log):
    with log.open("wb") as stream:
        try:
            completed = subprocess.run([str(binary), *map(str, args)], cwd=ROOT, stdout=stream, stderr=subprocess.STDOUT, check=False, timeout=180)
        except subprocess.TimeoutExpired:
            stream.write(b"\nVerification process timed out after 180 seconds.\n")
            return 124
    return completed.returncode


def replay(args):
    editor, player = args.editor.resolve(strict=True), args.player.resolve(strict=True)
    output = args.proof.resolve() if args.proof else PROOF / uuid.uuid4().hex
    require(output.is_relative_to(PROOF.resolve()) and output != PROOF.resolve(), "proof directory must be a new child of the approved artifact root")
    output.mkdir(parents=True)
    revision = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    receipt = {
        "schema": 1, "candidate": revision, "run": str(output), "checks": [],
        "sha256": {"editor": sha256(editor), "player": sha256(player), "scene": sha256(ROOT / SCENE), "sidecar": sha256(ROOT / SIDE), "runner": sha256(Path(__file__))},
    }
    editor_flags = ["--nographics", "--verify-physics-3d", output]
    if args.capture:
        editor_flags.append("--physics-3d-capture")
    code = run(editor, editor_flags, output / "editor.log")
    project = output / "project"
    editor_check = {"case": "Editor validation", "status": "fail", "exit": code, "log": "editor.log"}
    try:
        editor_receipt = read(output / "editor-receipt.json")
        editor_check["receipt"] = "editor-receipt.json"
        editor_check["assertions_passed"] = editor_receipt["passed"]
        editor_check["assertions_failed"] = editor_receipt["failed"]
        require(code == 0 and editor_receipt["schema"] == 1 and editor_receipt["failed"] == 0 and editor_receipt["passed"] > 0,
                f"Editor exited {code} or reported failed assertions")
        require(sha256(project / SCENE) == receipt["sha256"]["scene"] and sha256(project / SIDE) == receipt["sha256"]["sidecar"],
                "Editor changed its staged scene or sidecar")
        editor_check["status"] = "pass"
    except (OSError, ValueError, KeyError, TypeError) as error:
        editor_check["error"] = str(error)
    receipt["checks"].append(editor_check)
    for frame in (*FRAMES, *MUTATED_FRAMES):
        mutated = frame in MUTATED_FRAMES
        checkpoint = f"mutated-f{frame}" if mutated else f"f{frame}"
        check = {"case": f"Editor / Player {checkpoint}", "status": "fail"}
        try:
            flags = ["--nographics", "--verify-physics-3d", output, "--project", project, "--scene", SCENE, "--frames", frame]
            if mutated:
                flags.append("--physics-3d-mutate")
            if args.capture:
                flags.extend(["--width", 1280, "--height", 720, "--headless-capture", output / f"player-{checkpoint}.png"])
            log = output / f"player-{checkpoint}.log"
            code = run(player, flags, log)
            check["log"] = log.name
            check["exit"] = code
            require(code == 0, f"Player exited {code}")
            check.update(compare(read(output / f"editor-{checkpoint}.json"), read(output / f"player-{checkpoint}.json"), frame))
            if args.capture:
                check["pixels"] = compare_pixels(output, checkpoint, args.pixel_threshold)
                require(check["pixels"]["passed"], "pixel delta exceeded threshold")
            check["status"] = "pass"
        except (OSError, ValueError, KeyError, TypeError) as error:
            check["error"] = str(error)
        receipt["checks"].append(check)
    failed = [check["case"] for check in receipt["checks"] if check["status"] == "fail"]
    path = output / "comparison.json"
    path.write_text(json.dumps(receipt, indent=2) + "\n", encoding="utf-8")
    print(f"Physics 3D cross-host: {len(receipt['checks']) - len(failed)} passed, {len(failed)} failed; {path}")
    if failed:
        print("Failed: " + " | ".join(failed), file=sys.stderr)
    return int(bool(failed))


def self_test():
    rays = {
        "drop_solid": {"id": 103, "name": "Solid_Floor", "toi": 4.0, "sensor": False},
        "drop_sensor": {"id": 102, "name": "Mid_Sensor", "toi": 1.6, "sensor": True},
        "track_d": {"id": 401, "name": "Blocker_Wall", "toi": 2.6, "sensor": False},
    }
    base = {
        "schema": 1, "frame": 0, "fixed_dt": 1 / 60, "counts": COUNTS, "events": [],
        "actors": {key: {"position": [0, 0, 0], "rotation": [0, 0, 0, 1]} for key in IDS},
        "track_d": rays["track_d"], "rays_zero": rays,
    }
    opposite = deepcopy(base)
    opposite["actors"]["101"]["rotation"][-1] = -1
    assert compare(base, opposite, 0)["maximum_rotation_error"] == 0
    for field, value in (("position", [2e-5, 0, 0]), ("rotation", [0, 0, 0]), ("position", [float("nan"), 0, 0])):
        mismatch = deepcopy(base)
        mismatch["actors"]["101"][field] = value
        assert_rejected(base, mismatch, 0)
    observed = deepcopy(base)
    observed["frame"] = 30
    observed["events"] = [
        {"step": 1, "stream": "trigger", "kind": "enter", "first": 402, "second": 401, "contact": None},
        {"step": 18, "stream": "collision", "kind": "enter", "first": 301, "second": 302, "contact": [[0, 0, 0], [0, -1, 0]]},
        {"step": 18, "stream": "trigger", "kind": "enter", "first": 102, "second": 101, "contact": None},
    ]
    reordered = deepcopy(observed)
    reordered["events"][1:] = reversed(reordered["events"][1:])
    assert_rejected(observed, reordered, 30)
    duplicate = deepcopy(observed)
    duplicate["events"].append(duplicate["events"][-1])
    assert_rejected(observed, duplicate, 30)
    assert compare(observed, deepcopy(observed), 30)["maximum_contact_error"] == 0
    wrong_contact = deepcopy(observed)
    wrong_contact["events"][1]["contact"][0][0] = 1e-6
    assert_rejected(observed, wrong_contact, 30)

    changed = deepcopy(observed)
    changed.update(frame=46, counts=MUTATED_COUNTS, track_d={"id": 403, "name": "Back_Target", "toi": 6.6, "sensor": False})
    del changed["actors"]["401"]
    changed["events"].extend([
        {"step": 46, "stream": "collision", "kind": "exit", "first": 301, "second": 302, "contact": [[0, 0, 0], [0, 0, 0]]},
        {"step": 46, "stream": "trigger", "kind": "exit", "first": 402, "second": 401, "contact": None},
    ])
    assert compare(changed, deepcopy(changed), 46)["events"] == 5
    missing_exit = deepcopy(changed)
    missing_exit["events"].pop()
    assert_rejected(missing_exit, missing_exit, 46)
    early_exit = deepcopy(changed)
    early_exit["events"][-2]["step"] = 45
    assert_rejected(early_exit, early_exit, 46)
    for field, value in (("counts", COUNTS), ("track_d", rays["track_d"]), ("actors", base["actors"])):
        invalid = deepcopy(changed)
        invalid[field] = value
        assert_rejected(invalid, invalid, 46)
    terminal = deepcopy(changed)
    terminal["frame"] = 90
    for stream, kind, first, second in sorted(BASELINE_EVENTS - {event[1:] for event in sequence(changed, 46)}):
        contact = [[0, 0, 0], [0, -1, 0]] if stream == "collision" else None
        terminal["events"].append(dict(step=60, stream=stream, kind=kind, first=first, second=second, contact=contact))
    assert compare(terminal, deepcopy(terminal), 90)["events"] == 8
    unmutated = deepcopy(terminal)
    unmutated.update(frame=60, counts=COUNTS, track_d=rays["track_d"])
    unmutated["actors"]["401"] = base["actors"]["401"]
    unmutated["events"] = [event for event in unmutated["events"] if event["step"] != 46]
    assert compare(unmutated, deepcopy(unmutated), 60)["events"] == 6
    terminal["events"].pop()
    assert_rejected(terminal, terminal, 90)
    print("Physics 3D comparison self-test passed (F0/F30/F60/F46/F90, poses, exact ordered events, rays and handles)")
    return 0


def assert_rejected(a, b, frame):
    try:
        compare(a, b, frame)
    except ValueError:
        return
    raise AssertionError("invalid proof passed")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--editor", type=Path)
    parser.add_argument("--player", type=Path)
    parser.add_argument("--proof", type=Path)
    parser.add_argument("--capture", action="store_true")
    parser.add_argument("--pixel-threshold", type=int, default=2)
    parser.add_argument("--self-test", action="store_true")
    options = parser.parse_args()
    if not options.self_test and (not options.editor or not options.player):
        parser.error("--editor and --player are required")
    if not 0 <= options.pixel_threshold <= 255:
        parser.error("--pixel-threshold must be 0..255")
    try:
        sys.exit(self_test() if options.self_test else replay(options))
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        sys.exit(f"Physics 3D comparison: {error}")
