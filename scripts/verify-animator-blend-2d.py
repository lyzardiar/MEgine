#!/usr/bin/env python3
"""Run Animator 2D acceptance using a fixed Editor/Player candidate and real captures."""

import argparse
from hashlib import file_digest
import json
from pathlib import Path
import re
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
PACK = Path("assets/animator-blend-2d")
OLD = Path("assets/sprite-canvas-animation")
OUTPUT = Path("tmp/docs-artifacts/testing-batches/animator-blend-2d")
SIZE = (320, 180)
TOLERANCE = 1e-5
FIXTURE_BASE = "2a5156ad933966b383010cb563e72daadf914518"


def require(condition, message):
    if not condition:
        raise ValueError(message)


def git(*args):
    return subprocess.check_output(["git", *args], cwd=ROOT, text=True).strip()


def digest(path):
    with path.open("rb") as stream:
        return file_digest(stream, "sha256").hexdigest()


class Run:
    def __init__(self, args):
        self.out = args.out.resolve()
        require(self.out.is_relative_to((ROOT / OUTPUT).resolve()), f"output must be under {ROOT / OUTPUT}")
        require(not self.out.exists() or not any(self.out.iterdir()), f"output must be empty: {self.out}")
        self.editor = args.editor.resolve(strict=True)
        self.player = args.player.resolve(strict=True)
        candidate = git("rev-parse", "HEAD")
        require(candidate == args.candidate, f"requested {args.candidate}, checkout is {candidate}")
        require(not git("status", "--porcelain", "--untracked-files=no"), "candidate has modified tracked files")
        self.out.mkdir(parents=True, exist_ok=True)
        self.receipt = {
            "candidate": candidate, "cwd": str(ROOT), "commands": [], "results": {},
            "binaries": {kind: {"path": str(path), "sha256": digest(path)}
                         for kind, path in [("editor", self.editor), ("player", self.player)]},
            "comparison": {"numeric_abs_lt": TOLERANCE, "srgb_channel_delta_le": 1, "probe_size": [3, 3]},
        }

    @property
    def results(self):
        return self.receipt["results"]

    def command(self, name, *args):
        argv = list(map(str, args))
        log = self.out / f"{name}.log"
        entry = {"argv": argv, "log": log.name, "exit_code": None}
        self.receipt["commands"].append(entry)
        try:
            with log.open("wb") as stream:
                entry["exit_code"] = subprocess.run(argv, cwd=ROOT, stdout=stream, stderr=subprocess.STDOUT, timeout=240).returncode
        except (OSError, subprocess.TimeoutExpired) as error:
            entry["error"] = str(error)
        return entry["exit_code"], log

    def note(self, check, passed, evidence):
        result = self.results.setdefault(check, {"status": "pass", "evidence": []})
        result["evidence"].append({"status": "pass" if passed else "fail", "detail": evidence})
        if not passed:
            result["status"] = "fail"

    def finish(self):
        for kind, evidence in self.receipt["binaries"].items():
            self.note("AB-10", digest(Path(evidence["path"])) == evidence["sha256"], f"{kind} binary SHA-256 unchanged")
        self.note("AB-10", git("rev-parse", "HEAD") == self.receipt["candidate"]
                  and not git("status", "--porcelain", "--untracked-files=no"),
                  "candidate SHA and tracked worktree restored to their initial state")
        for index in range(1, 11):
            check = f"AB-{index:02}"
            self.results.setdefault(check, {"status": "not_run", "evidence": []})
            print(f"{check} {self.results[check]['status']}")
        path = self.out / "receipt.json"
        path.write_text(json.dumps(self.receipt, indent=2) + "\n", encoding="utf-8")
        print(f"Receipt: {path}")
        return all(result["status"] == "pass" for result in self.results.values())


def fixtures():
    files = set(git("ls-files", "--", PACK.as_posix()).splitlines())
    assets = {file for file in files if not file.endswith(".meta")}
    sidecars = {file[:-5] for file in files if file.endswith(".meta")}
    require(len(assets) == 13 and assets == sidecars, f"fixture asset/meta mismatch: {sorted(assets ^ sidecars)} ({len(assets)} assets)")
    guids = set()
    for file in sorted(assets):
        original = ROOT / file
        meta = ROOT / (file + ".meta")
        require(original.is_file() and meta.is_file(), f"missing fixture pair {file}")
        match = re.search(r"guid:\s*\(\(([\d, ]+)\)\)", meta.read_text(encoding="utf-8"))
        require(match, f"missing GUID in {meta.name}")
        guid = bytes(int(n) for n in match[1].split(","))
        require(len(guid) == 16 and any(guid) and guid not in guids, f"invalid or duplicate GUID in {meta.name}")
        guids.add(guid)
    from PIL import Image
    with Image.open(ROOT / PACK / "BlendSheet.png") as image:
        require(image.size == (32, 8), "BlendSheet must be 32×8")
        want = [(255, 0, 0), (255, 255, 0), (0, 255, 255), (0, 0, 255)]
        rgb = image.convert("RGB")
        require(all(rgb.getpixel((x, y)) == want[x // 8] for x in range(32) for y in range(8)), "BlendSheet colors or cell edges changed")
    return len(assets)


def architecture(run):
    for name, command in [
        ("architecture", [sys.executable, "scripts/check-arch.py"]),
        ("asset-meta", [shutil.which("npm") or "npm", "run", "check:asset-meta"]),
    ]:
        code, log = run.command(name, *command)
        run.note("AB-10", code == 0, f"{name} exited {code} ({log.name})")
    run.note("AB-10", True, f"{fixtures()} tracked asset/meta pairs, unique GUIDs and verified 32×8 sheet")
    lines = len((ROOT / "crates/me-editor/src/headless_anim2d_blend.rs").read_text(encoding="utf-8").splitlines())
    run.note("AB-10", lines <= 450, f"Editor entry {lines}/450 lines")
    run.note("AB-10", not git("diff", "--name-only", "HEAD", "--", "docs"), "no tracked docs artifacts changed")
    run.note("AB-10", not git("diff", "--name-only", FIXTURE_BASE, "--", OLD.as_posix()), "legacy fixture tree is byte-identical to baseline")


def from_player(log, expected):
    trace = [json.loads(line.removeprefix("AnimatorStep ")) for line in log.splitlines() if line.startswith("AnimatorStep ")]
    trace = [item for item in trace if item["owner"] == "Animation"]
    require(len(trace) == 1, "missing or duplicate live AnimatorStep trace")
    queued = any(param["name"] == "DoCancel" and param["value"] == {"Trigger": True} for param in trace[0]["parameters"])
    sample = dict(frame=trace[0]["frame"], transition=trace[0]["transition"], queued=queued)
    properties = {}
    for line in log.splitlines():
        if not line.startswith("Animation2D ") or 'player="Animation"' not in line:
            continue
        context = re.search(r'^Animation2D frame=(\d+) clip_tick=([^ ]+) state="([^"]+)" .*? slot=(\d+) .*? property=(\w+) (.*)$', line)
        if not context:
            continue
        frame, tick, state, slot, name, data = context.groups()
        require(int(frame) == sample["frame"], "Player sampling frame differs from animator trace")
        sample.update(state=state, tick=float(tick))
        key = int(slot), name
        require(key not in properties, f"duplicate Player sample {key}")
        properties[key] = data

    for key, slot, name in [("sprite", 1, "SpriteColor"), ("image", 2, "ImageColor"), ("pos", 2, "AnchoredPosition"),
                            ("sprite_slice", 1, "SpriteFrame"), ("image_slice", 2, "ImageFrame")]:
        if key not in expected:
            continue
        raw = properties.get((slot, name), "")
        pattern = r"slice_id=(\d+)" if key.endswith("_slice") else r"value=(\[[^\]]+\])"
        match = re.search(pattern, raw)
        require(match, f"missing Player slot {slot} {name}")
        if key.endswith("_slice"):
            require("sampling=atlas" in raw, f"Player slot {slot} {name} was not atlas bound: {raw}")
        sample[key] = json.loads(match[1])
    return sample


def compare(actual, expected, where):
    max_error = 0.0
    def compare_value(a, b, field):
        nonlocal max_error
        if isinstance(b, list):
            require(isinstance(a, list) and len(a) == len(b), f"{where} {field}: actual {a!r}, expected {b!r}")
            for index, (av, bv) in enumerate(zip(a, b)):
                compare_value(av, bv, f"{field}[{index}]")
        elif type(b) is float or field in {"tick", "transition[1]"} or field.startswith(("sprite[", "image[", "pos[")):
            require(type(a) in (int, float) and abs(a - b) < TOLERANCE, f"{where} {field}: actual {a!r}, expected {b!r}")
            max_error = max(max_error, abs(a - b))
        else:
            require(a == b, f"{where} {field}: actual {a!r}, expected {b!r}")

    for field, value in expected.items():
        compare_value(actual.get(field), value, field)
    return max_error


def pixels(name, sample, first, second):
    from PIL import Image
    pos = sample["pos"]
    points = {"HudCard": (round(160 + pos[0]), round((108 if name in {"BlendInterrupt", "Locked"} else 90) - pos[1]))}
    if "sprite_slice" in sample:
        points["WorldSprite"] = (100, 70)
    with Image.open(first) as a, Image.open(second) as b:
        require(a.size == b.size == SIZE, f"unexpected capture sizes {a.size}, {b.size}")
        a, b = a.convert("RGB"), b.convert("RGB")
        evidence = []
        for target, (cx, cy) in points.items():
            pairs = [(a.getpixel((x, y)), b.getpixel((x, y))) for y in range(cy - 1, cy + 2) for x in range(cx - 1, cx + 2)]
            mid_a, mid_b = pairs[4]
            require(mid_a != a.getpixel((0, 0)) and mid_b != b.getpixel((0, 0)), f"{target} ({cx},{cy}) equals background, probe missed rendered object")
            require(all(left == mid_a and right == mid_b for left, right in pairs),
                    f"{target} ({cx},{cy}) 3×3 probe crossed an edge or used a non-flat sample")
            delta = max(abs(l - r) for left, right in pairs for l, r in zip(left, right))
            require(delta <= 1, f"{target} ({cx},{cy}) sRGB {mid_a} versus {mid_b}, max delta {delta}")
            evidence.append({"target": target, "xy": [cx, cy], "editor_rgb": mid_a, "comparison_rgb": mid_b, "max_delta": delta})
    return evidence


def verify_frame(run, editor_out, output, name, spec, expected, actual):
    frame = expected["frame"]
    label = f"{name}-f{frame}"
    # Events are replayed before the numbered fixed step and receive the real scene controller.
    events = [event for event in spec.get("events", []) if event["frame"] <= frame]
    event_path = output / f"{label}-events.json"
    event_path.write_text(json.dumps(events), encoding="utf-8")
    project = editor_out / ("locked-project" if name == "Locked" else "project")
    source = "BlendInterrupt" if name == "Locked" else name
    scene = (OLD if name == "Animator" else PACK) / "scenes" / f"{source}.mscene.ron"
    player_png = output / f"{label}.png"
    code, path = run.command(f"player-{label}", run.player, "--project", project, "--scene", scene,
                             "--width", SIZE[0], "--height", SIZE[1], "--frames", frame,
                             "--animator-step-events", event_path, "--headless-capture", player_png)
    require(code == 0, f"Player exit {code}, see {path.name}")
    player = from_player(path.read_text(encoding="utf-8", errors="replace"), expected)
    require(actual is not None, f"missing Editor sample {label}")
    editor_error = compare(actual, expected, f"Editor {label}")
    player_error = compare(player, expected, f"Player {label}")
    parity = compare(player, {key: actual.get(key) for key in expected}, f"Player vs Editor {label}")
    points = pixels(name, expected, editor_out / f"{label}.png", player_png)
    return {"case": label, "editor": actual, "player": player, "max_abs_error": [editor_error, player_error, parity], "pixels": points}


def verify(run):
    truth = json.loads((ROOT / PACK / "truth.json").read_text(encoding="utf-8"))
    try:
        architecture(run)
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        run.note("AB-10", False, str(error))

    editor_out = run.out / "editor"
    code, editor_log = run.command("editor", run.editor, "--nographics", "--verify-animator-blend-2d", editor_out)
    checks = editor_out / "checks.json"
    status = json.loads(checks.read_text(encoding="utf-8")) if checks.is_file() else {}
    for check in ("AB-01", "AB-02", "AB-03", "AB-07", "AB-08", "AB-09"):
        key = "AB-08-ui" if check == "AB-08" else check
        run.note(check, status.get(key) is True, f"Editor {key}: {status.get(key)} (exit {code}, {editor_log.name})")
    require((editor_out / "project").is_dir(), f"Editor did not stage the acceptance project (see {editor_log.name})")
    output = run.out / "player"
    output.mkdir()
    for name, spec in truth.items():
        data = editor_out / f"{name}.json"
        samples = json.loads(data.read_text(encoding="utf-8")) if data.is_file() else []
        actual = {sample["frame"]: sample for sample in samples}
        for expected in spec["samples"]:
            frame = expected["frame"]
            check = "AB-06" if name == "BlendInterrupt" and frame >= 65 else spec["checks"][0]
            try:
                evidence = verify_frame(run, editor_out, output, name, spec, expected, actual.get(frame))
                run.note(check, True, evidence)
            except (OSError, ValueError, KeyError) as error:
                run.note(check, False, f"{name} F{frame}: {error}")
    for frame in (30, 44):
        expected = next(sample for sample in truth["BlendDual"]["samples"] if sample["frame"] == frame)
        try:
            points = pixels("BlendDual", expected, editor_out / f"Preview-f{frame}.png", editor_out / f"BlendDual-f{frame}.png")
            run.note("AB-03", True, {"preview_vs_play": frame, "pixels": points})
        except (OSError, ValueError) as error:
            run.note("AB-03", False, str(error))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--editor", required=True, type=Path)
    parser.add_argument("--player", required=True, type=Path)
    parser.add_argument("--candidate", required=True, help="full SHA of the checkout used to build both executables")
    parser.add_argument("--out", type=Path, default=ROOT / OUTPUT / "candidate")
    args = parser.parse_args()
    try:
        run = Run(args)
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        sys.exit(str(error))
    try:
        verify(run)
    except (OSError, ValueError, KeyError) as error:
        run.receipt["error"] = str(error)
        print(error, file=sys.stderr)
    return 0 if run.finish() and "error" not in run.receipt else 1


if __name__ == "__main__":
    sys.exit(main())
