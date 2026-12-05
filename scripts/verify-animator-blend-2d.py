#!/usr/bin/env python3
"""Capture and compare Animator 2D sections 5.2-5.4 on a fixed Editor/Player candidate."""

import argparse
from hashlib import file_digest
import json
import math
from pathlib import Path
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
PACK = Path("assets/animator-blend-2d")
OLD = Path("assets/sprite-canvas-animation")
OUTPUT = ROOT / "tmp/docs-artifacts/testing-batches/animator-blend-2d"
SIZE = (320, 180)
TOLERANCE = 1e-5
FRAMES = {
    "BlendDual": (0, 29, 30, 43, 44, 59, 60),
    "BlendInterrupt": (14, 15, 19, 29, 45, 52, 59, 65, 70),
    "Animator": (29, 30),
}
POSE_FIELDS = {
    "sprite": (1, "SpriteColor"), "image": (2, "ImageColor"),
    "pos": (2, "AnchoredPosition"), "sprite_slice": (1, "SpriteFrame"),
    "image_slice": (2, "ImageFrame"),
}
CAPTURE_LINE = re.compile(
    r'^Animation2D frame=(\d+) clip_tick=(\S+) state="([^"]+)" .*? slot=(\d+) .*? property=(\w+) (.*)$'
)


def require(condition, message):
    if not condition:
        raise ValueError(message)


def read_json(path):
    return decode_json(path.read_text(encoding="utf-8-sig"))


def decode_json(text):
    def number(token):
        value = float(token)
        require(math.isfinite(value), f"invalid JSON number {token}")
        return value

    return json.loads(text, parse_float=number, parse_constant=number)


def write_json(path, value):
    path.write_text(json.dumps(value, indent=2, allow_nan=False) + "\n", encoding="utf-8")


def fingerprint(path):
    with path.open("rb") as stream:
        return {"path": str(path), "sha256": file_digest(stream, "sha256").hexdigest()}


def samples_by_frame(samples):
    result = {}
    require(isinstance(samples, list), "samples must be an array")
    for sample in samples:
        require(isinstance(sample, dict), "sample must be an object")
        frame = sample["frame"]
        require(type(frame) is int and frame >= 0 and frame not in result, f"invalid or duplicate frame {frame!r}")
        result[frame] = sample
    return result


def load_truth(path):
    truth = read_json(path)
    for name, frames in FRAMES.items():
        spec = truth[name]
        samples = samples_by_frame(spec["samples"])
        require(set(frames) <= samples.keys(), f"{name} truth missing frames {sorted(set(frames) - samples.keys())}")
        for sample in samples.values():
            fields = {"state", "tick", "transition", "image", "pos"}
            fields |= {"image_slice", "queued"} if name == "BlendInterrupt" else {"sprite", "sprite_slice"}
            require(fields <= sample.keys(), f"{name} F{sample['frame']} truth missing {sorted(fields - sample.keys())}")
            for key, length in (("sprite", 4), ("image", 4), ("pos", 2)):
                if key in sample:
                    value = sample[key]
                    require(isinstance(value, list) and len(value) == length and all(is_number(item) for item in value),
                            f"{name} F{sample['frame']} truth has an invalid {key}")
            require(is_number(sample["tick"]), f"{name} F{sample['frame']} truth has an invalid tick")
            transition = sample["transition"]
            require(transition is None or (isinstance(transition, list) and len(transition) == 2 and
                    type(transition[0]) is int and is_number(transition[1])),
                    f"{name} F{sample['frame']} truth has an invalid transition")
        previous = 0
        for event in spec.get("events", []):
            frame = event["frame"]
            require(type(frame) is int and max(1, previous) <= frame <= max(samples), f"{name} invalid event frame {frame}")
            require(event.keys() <= {"frame", "owner", "parameter", "value"} and
                    all(isinstance(event[key], str) and event[key] for key in ("owner", "parameter")) and
                    ("value" not in event or type(event["value"]) is bool), f"{name} invalid event {event!r}")
            previous = frame
    return truth


def is_number(value):
    return type(value) in (int, float) and math.isfinite(value)


class Run:
    def __init__(self, args, out):
        self.args = args
        self.out = out
        self.commands = []
        self.results = []
        self.receipt = {
            "candidate": args.candidate, "cwd": str(args.fixture_root),
            "commands": self.commands, "results": self.results,
            "comparison": {"numeric_abs_lt": TOLERANCE, "srgb_channel_delta_le": 1, "probe_size": [3, 3]},
        }

    def command(self, name, argv, artifacts):
        log = self.out / f"{name}.log"
        entry = {
            "name": name, "cwd": str(self.args.fixture_root), "argv": list(map(str, argv)),
            "exit_code": None, "log": str(log), "artifacts": {},
        }
        self.commands.append(entry)
        try:
            with log.open("wb") as stream:
                entry["exit_code"] = subprocess.run(
                    entry["argv"], cwd=self.args.fixture_root, stdout=stream, stderr=subprocess.STDOUT,
                    timeout=self.args.timeout, creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0),
                ).returncode
        except (OSError, subprocess.TimeoutExpired) as error:
            entry["error"] = str(error)
        entry["artifacts"] = {str(path): path.exists() for path in artifacts}
        return entry

    def note(self, name, status, **evidence):
        self.results.append({"name": name, "status": status, **evidence})

    def check(self, name, read, compare, *paths):
        evidence = {"paths": list(map(str, paths))}
        try:
            actual = read()
        except (OSError, ValueError, TypeError, KeyError, ImportError) as error:
            self.note(name, "load_failure", error=str(error), **evidence)
            return None
        errors, details = compare(actual)
        self.note(name, "truth_failure" if errors else "pass", errors=errors, **details, **evidence)
        return actual

    def finish(self):
        counts = {key: sum(result["status"] == key for result in self.results)
                  for key in ("pass", "load_failure", "truth_failure", "host_failure", "blocked")}
        self.receipt["counts"] = counts
        path = self.out / "receipt.json"
        write_json(path, self.receipt)
        print("  ".join(f"{key}={value}" for key, value in counts.items()))
        print(f"Receipt: {path}")
        return int(any(count for key, count in counts.items() if key != "pass"))


def from_player(path, expected):
    log = path.read_text(encoding="utf-8", errors="replace").splitlines()
    traces = [decode_json(line.removeprefix("AnimatorStep ")) for line in log if line.startswith("AnimatorStep ")]
    traces = [item for item in traces if item["owner"] == "Animation"]
    require(len(traces) == 1, "missing or duplicate AnimatorStep for Animation")
    trace = traces[0]
    queued = any(param["name"] == "DoCancel" and param["value"] == {"Trigger": True} for param in trace["parameters"])
    sample = dict(frame=trace["frame"], transition=trace["transition"], queued=queued)
    properties, contexts = {}, set()
    for line in log:
        if 'player="Animation"' not in line or not (match := CAPTURE_LINE.match(line)):
            continue
        frame, tick, state, slot, name, data = match.groups()
        contexts.add((int(frame), float(tick), state))
        key = (int(slot), name)
        require(key not in properties, f"duplicate Player slot {slot} {name}")
        properties[key] = data
    require(len(contexts) == 1, "missing or inconsistent Animation2D sampling context")
    frame, sample["tick"], sample["state"] = contexts.pop()
    require(frame == sample["frame"], f"Animation2D F{frame} disagrees with AnimatorStep F{sample['frame']}")
    require(is_number(sample["tick"]), "nonfinite Animation2D tick")
    for field, key in POSE_FIELDS.items():
        if field not in expected:
            continue
        pattern = r"slice_id=(\d+)" if field.endswith("_slice") else r"value=(\[[^\]]+\])"
        raw = properties.get(key, "")
        match = re.search(pattern, raw)
        require(match, f"missing Player slot {key[0]} {key[1]}")
        sample[field] = decode_json(match[1])
        if field.endswith("_slice"):
            sampling = re.search(r"\bsampling=(\w+)", raw)
            sample[f"{field}_sampling"] = sampling[1] if sampling else None
    return sample


def compare_pose(actual, expected, check_atlas=False):
    errors = []
    max_error = 0.0

    def value(a, b, field):
        nonlocal max_error
        if isinstance(b, list) and isinstance(a, list) and len(a) == len(b):
            for index, (av, bv) in enumerate(zip(a, b)):
                value(av, bv, f"{field}[{index}]")
            return
        if field in {"tick", "transition[1]"} or field.startswith(("sprite[", "image[", "pos[")):
            if is_number(a) and is_number(b):
                delta = abs(a - b)
                if math.isfinite(delta):
                    max_error = max(max_error, delta)
                if delta < TOLERANCE:
                    return
        elif type(a) is type(b) and a == b:
            return
        errors.append(f"{field}: actual {a!r}, expected {b!r}")

    for field, expected_value in expected.items():
        if field not in actual:
            errors.append(f"{field}: missing")
        else:
            value(actual[field], expected_value, field)
        if check_atlas and field.endswith("_slice") and actual.get(f"{field}_sampling") != "atlas":
            errors.append(f"{field}: Player sampling was {actual.get(f'{field}_sampling')!r}, expected atlas")
    return errors, {"actual": actual, "expected": expected, "max_abs_error": max_error}


def read_pixels(first, second):
    from PIL import Image
    with Image.open(first) as a, Image.open(second) as b:
        require(a.size == b.size == SIZE, f"expected {SIZE}, got {a.size} and {b.size}")
        return a.convert("RGB"), b.convert("RGB")


def compare_pixels(images, name, sample):
    a, b = images
    x, y = sample["pos"]
    # BlendInterrupt uses the fixture's 0.40 vertical Canvas anchor.
    points = {"Canvas": (round(160 + x), round((108 if name == "BlendInterrupt" else 90) - y))}
    if sample.get("sprite_slice") is not None:
        points["Sprite"] = (100, 70)
    errors, evidence = [], {}
    for target, (cx, cy) in points.items():
        if not (1 <= cx < SIZE[0] - 1 and 1 <= cy < SIZE[1] - 1):
            errors.append(f"{target}: 3×3 probe outside capture at ({cx}, {cy})")
            continue
        pairs = [(a.getpixel((x, y)), b.getpixel((x, y))) for y in range(cy - 1, cy + 2) for x in range(cx - 1, cx + 2)]
        mid_a, mid_b = pairs[4]
        delta = max(abs(l - r) for left, right in pairs for l, r in zip(left, right))
        evidence[target] = {"xy": [cx, cy], "rgb": [mid_a, mid_b], "max_channel_delta": delta}
        if mid_a == a.getpixel((0, 0)) or mid_b == b.getpixel((0, 0)):
            errors.append(f"{target}: probe hit background")
        if any(left != mid_a or right != mid_b for left, right in pairs):
            errors.append(f"{target}: 3×3 probe was not flat")
        if delta > 1:
            errors.append(f"{target}: sRGB max channel delta {delta} > 1")
    return errors, {"probes": evidence}


def read_stop(path):
    data = read_json(path)
    for name in FRAMES:
        report = data[name]
        require(type(report["passed"]) is bool, f"{name}.passed must be a bool")
        for key in ("before_play", "before_stop", "after_stop"):
            snapshot = report[key]
            pose = snapshot["pose"]
            for field, length in (("sprite", 4), ("image", 4), ("pos", 2)):
                values = pose[field]
                if field == "sprite" and name == "BlendInterrupt":
                    require(values is None, f"{name}.{key}.pose.sprite must be null")
                    continue
                require(isinstance(values, list) and len(values) == length and all(is_number(item) for item in values),
                        f"{name}.{key}.pose.{field} must contain {length} finite numbers")
            for field in ("sprite_slice", "image_slice"):
                require(pose[field] is None or type(pose[field]) is int, f"{name}.{key}.pose.{field} must be an integer or null")
            for field in ("undo", "redo"):
                require(isinstance(snapshot[field], list) and all(isinstance(entry, list) and len(entry) == 2
                        and type(entry[0]) is int and isinstance(entry[1], str) for entry in snapshot[field]),
                        f"{name}.{key}.{field} must contain transaction IDs and labels")
            for field in ("scene_dirty", "playing"):
                require(type(snapshot[field]) is bool, f"{name}.{key}.{field} must be a bool")
    return data


def compare_stop(data):
    errors = []
    for name in FRAMES:
        report = data[name]
        before, playing, after = (report[key] for key in ("before_play", "before_stop", "after_stop"))
        if not (report["passed"] and before["undo"] and before["redo"] and before["scene_dirty"]
                and not before["playing"] and playing["playing"] and playing["pose"] != before["pose"]):
            errors.append(f"{name}: missing a successful Stop from a modified playing pose and populated history")
        for field in ("pose", "undo", "redo", "scene_dirty", "playing"):
            if before[field] != after[field]:
                errors.append(f"{name}: Stop changed {field}")
    return errors, {"stop": data}


def verify(run, truth):
    editor_out = run.out / "editor"
    project = editor_out / "project"
    stop = editor_out / "stop.json"
    preview_report = editor_out / "preview.json"
    samples = {name: samples_by_frame(truth[name]["samples"]) for name in FRAMES}
    scene_reports = {name: editor_out / f"{name}.json" for name in FRAMES}
    editor_pngs = {(name, frame): editor_out / f"{name}-f{frame}.png" for name, frames in samples.items() for frame in frames}
    previews = {(name, frame): (editor_out if name == "BlendDual" else editor_out / "preview" / name) / f"preview-f{frame}.png"
                for name, frames in samples.items() for frame in frames}
    entry = run.command("editor", [run.args.editor, "--nographics", "--verify-animator-blend-2d", editor_out],
                        [project, stop, preview_report, *previews.values(), *scene_reports.values(), *editor_pngs.values()])
    checks = editor_out / "checks.json"
    if checks.is_file():
        entry["artifacts"][str(checks)] = True
    if entry["exit_code"] != 0:
        # The historical host can exit nonzero after recording a failed assertion.
        status = "host_failure" if checks.is_file() or project.is_dir() else "load_failure"
        run.note("Editor exit", status, log=entry["log"], exit_code=entry["exit_code"], error=entry.get("error"))
    run.check("Editor Stop", lambda: read_stop(stop), compare_stop, stop)
    try:
        preview_data = read_json(preview_report)
    except (OSError, ValueError) as error:
        run.note("Editor Preview samples", "load_failure", path=str(preview_report), error=str(error))
        preview_data = {}

    player_out = run.out / "player"
    player_out.mkdir()
    for name, frames in samples.items():
        data_path = scene_reports[name]
        try:
            actual = samples_by_frame(read_json(data_path))
        except (OSError, ValueError, TypeError, KeyError) as error:
            run.note(f"{name} Editor samples", "load_failure", path=str(data_path), error=str(error))
            actual = {}
        try:
            preview_samples = samples_by_frame(preview_data[name])
        except (ValueError, TypeError, KeyError) as error:
            run.note(f"{name} Editor Preview samples", "load_failure", path=str(preview_report), error=str(error))
            preview_samples = {}
        scene = (OLD if name == "Animator" else PACK) / "scenes" / f"{name}.mscene.ron"
        for frame, expected in sorted(frames.items()):
            label = f"{name}-f{frame}"
            editor_png = editor_pngs[name, frame]
            editor_sample = actual.get(frame)
            if editor_sample is None:
                run.note(f"{label} Editor pose", "load_failure", path=str(data_path), error="missing Editor sample")
            else:
                errors, details = compare_pose(editor_sample, expected)
                run.note(f"{label} Editor pose", "truth_failure" if errors else "pass", errors=errors, **details)

            preview = previews[name, frame]
            preview_sample = preview_samples.get(frame)
            if preview_sample is None:
                run.note(f"{label} Editor Preview pose", "load_failure", path=str(preview_report), error="missing Preview sample")
            else:
                errors, details = compare_pose(preview_sample, expected)
                run.note(f"{label} Editor Preview pose", "truth_failure" if errors else "pass", errors=errors, **details)
            pixel_check = lambda images: compare_pixels(images, name, editor_sample or expected)
            run.check(f"{label} Preview vs Play pixels", lambda: read_pixels(preview, editor_png), pixel_check, preview, editor_png)

            if not project.is_dir():
                run.note(f"{label} Player capture", "blocked", project=str(project), error="Editor did not stage project")
                continue
            events = player_out / f"{label}-events.json"
            write_json(events, [event for event in truth[name].get("events", []) if event["frame"] <= frame])
            player_png = player_out / f"{label}.png"
            command = run.command(f"player-{label}", [
                run.args.player, "--project", project, "--scene", scene, "--width", SIZE[0], "--height", SIZE[1],
                "--frames", frame, "--animator-step-events", events, "--headless-capture", player_png,
            ], [project / scene, events, player_png])
            log = Path(command["log"])
            if command["exit_code"] != 0:
                run.note(f"{label} Player exit", "load_failure", log=str(log),
                         exit_code=command["exit_code"], error=command.get("error"))
            player_sample = run.check(f"{label} Player pose", lambda: from_player(log, expected),
                                      lambda sample: compare_pose(sample, expected, check_atlas=True), log)
            if player_sample is not None and editor_sample is not None:
                comparable = {key: editor_sample[key] for key in expected if key in editor_sample}
                errors, details = compare_pose(player_sample, comparable)
                run.note(f"{label} Player vs Editor pose", "truth_failure" if errors else "pass", errors=errors, **details)
            run.check(f"{label} Player vs Play pixels", lambda: read_pixels(editor_png, player_png), pixel_check, editor_png, player_png)
            run.check(f"{label} Player vs Preview pixels", lambda: read_pixels(preview, player_png), pixel_check, preview, player_png)


def main():
    parser = argparse.ArgumentParser(
        description=__doc__,
        epilog="Stop evidence: stop.json contains three snapshots per scene with pose and Undo/Redo transaction IDs and labels. "
               "Pixel checks require Pillow.",
    )
    parser.add_argument("--editor", required=True, type=Path, help="Editor executable from the candidate")
    parser.add_argument("--player", required=True, type=Path, help="Player executable from the same candidate")
    parser.add_argument("--candidate", required=True, help="full Git SHA identifying the supplied executable pair")
    parser.add_argument("--truth", type=Path, help=f"comparison JSON (default: FIXTURE_ROOT/{PACK / 'truth.json'})")
    parser.add_argument("--fixture-root", type=Path, default=ROOT, help="candidate checkout used as the Editor working directory")
    parser.add_argument("--out", type=Path, help="empty artifact directory (default: <repository>/"
                        "tmp/docs-artifacts/testing-batches/animator-blend-2d/<candidate-prefix>)")
    parser.add_argument("--timeout", type=int, default=240, help="per-host timeout in seconds (default: %(default)s)")
    args = parser.parse_args()
    if not re.fullmatch(r"[0-9a-fA-F]{40}", args.candidate) or args.timeout <= 0:
        parser.error("provide a full candidate SHA and a positive timeout")
    args.editor, args.player, args.fixture_root = (path.resolve() for path in (args.editor, args.player, args.fixture_root))
    args.truth = args.truth.resolve() if args.truth else args.fixture_root / PACK / "truth.json"
    out = args.out.resolve() if args.out else OUTPUT / args.candidate[:12].lower()
    if out.is_relative_to((ROOT / "docs").resolve()) or (out.exists() and (not out.is_dir() or any(out.iterdir()))):
        parser.error(f"output must be an empty directory outside docs: {out}")
    out.mkdir(parents=True, exist_ok=True)
    run = Run(args, out)
    run.receipt["inputs"] = {}
    try:
        paths = {"editor": args.editor, "player": args.player, "truth": args.truth}
        for name, path in paths.items():
            run.receipt["inputs"][name] = {"path": str(path)}
            run.receipt["inputs"][name] = fingerprint(path)
        truth = load_truth(args.truth)
    except (OSError, ValueError, TypeError, KeyError) as error:
        run.note("inputs", "load_failure", error=str(error))
    else:
        verify(run, truth)
    return run.finish()


if __name__ == "__main__":
    sys.exit(main())
