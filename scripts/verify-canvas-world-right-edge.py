"""Replay the orthographic WorldSpace RectMask2D boundary on both native hosts."""

import argparse
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import tempfile


ROOT = Path(__file__).resolve().parents[1]
FIXTURE = ROOT / "assets/canvas-rect-mask-softness"
SCENE = Path("assets/scenes/world-x.mscene.ron")
RIGHT_EDGE = "[Frame([Press(104.0,56.0),Release(104.0,56.0)])]"


def digest(path):
    with path.open("rb") as source:
        return hashlib.file_digest(source, "sha256").hexdigest()


def click_steps(mode):
    for label, x, receiver in (("left", 40.0, "Child"), ("inside", 103.99, "Child"), ("edge", 104.0, "Underlay"),
                               ("outside", 104.5, "Underlay"), ("left-outside", 39.99, "Underlay")):
        yield (f"{mode}-{label}", x, ("Press", "Release"), receiver, None)


def verify_frames(host, rows, steps):
    if len(rows) != len(steps):
        raise ValueError(f"{host}: expected {len(steps)} frames, got {len(rows)}")
    totals = {"Child": 0, "Underlay": 0}
    softness = 9
    for row, (name, x, actions, receiver, edit) in zip(rows, steps, strict=True):
        if edit is not None:
            softness = edit
        click = [receiver] if "Release" in actions else []
        if click:
            totals[receiver] += 1
        label = f"{host}/{name}"
        expected_counts = dict(child_clicks=totals["Child"], under_clicks=totals["Underlay"], cancels=0, wheels=0)
        if (row["id"], row["host"], row["size"], row["projection"]["mode"], row["click_targets"], row["counts"]) != (
                name, host, [320, 180], "world", click, expected_counts):
            raise ValueError(f"{label}: expected {click} and {expected_counts}, got {row['click_targets']} and {row['counts']}")
        if row["clips"] != [{"rect": [40, 32, 104, 80], "softness": [softness, 0]}]:
            raise ValueError(f"{label}: unexpected effective clip {row['clips']}")
        for event, action in zip(row["routed_input"], actions, strict=True):
            if event["action"] != f"{action}(Left)" or (event["hit"] or {}).get("name") != receiver:
                raise ValueError(f"{label}: expected {action} on {receiver}, got {event['action']} on {event['hit']}")
            if any(abs(got - wanted) > 0.0001 for got, wanted in zip(event["target_px"], (x, 56.0), strict=True)):
                raise ValueError(f"{label}: unexpected pointer position {event['target_px']}")
            if action == "Press" and (event["capture"] or {}).get("name") != receiver:
                raise ValueError(f"{label}: expected {receiver} to capture the pointer")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--editor", type=Path, required=True)
    parser.add_argument("--player", type=Path, required=True)
    parser.add_argument("--baseline", type=Path, help="Upstream world-right-baseline directory")
    parser.add_argument("--output", type=Path, default=ROOT / "tmp/docs-artifacts/task_37535244")
    args = parser.parse_args()
    scene = FIXTURE / SCENE
    right_edge = RIGHT_EDGE
    if args.baseline:
        baseline_scene = args.baseline / "project" / SCENE
        right_edge = (args.baseline / "right-edge.ron").read_text(encoding="utf-8-sig").strip()
        if digest(baseline_scene) != digest(scene) or right_edge != RIGHT_EDGE:
            parser.error("the upstream scene or exact-edge replay differs from the tracked fixture")
        scene = baseline_scene

    args.output.mkdir(parents=True, exist_ok=True)
    out = Path(tempfile.mkdtemp(prefix="world-right-", dir=args.output.resolve()))
    (out / SCENE.parent).mkdir(parents=True)
    shutil.copyfile(scene, out / SCENE)
    shutil.copyfile((FIXTURE / SCENE).with_suffix(".ron.meta"), (out / SCENE).with_suffix(".ron.meta"))
    shutil.copyfile(FIXTURE / "meproject.ron", out / "meproject.ron")
    steps = [("zero-start", None, (), None, 0), *click_steps("zero"),
             ("held-press", 103.99, ("Press",), "Child", None), ("held-edit", None, (), None, 9),
             ("held-release", 103.99, ("Release",), "Child", None), *click_steps("soft")]
    frames = []
    for name, x, actions, _, edit in steps:
        input_ = ""
        if actions:
            input_ = right_edge if x == 104.0 else "[Frame([" + ",".join(f"{action}({x},56.0)" for action in actions) + "])]"
        change = "None" if edit is None else f'Some(("RectMask", ({edit}, 0)))'
        frames.append(f'(id: "{name}", input: {json.dumps(input_)}, softness: {change}, samples: [(99, 56), (104, 56)])')
    replay = out / "world-right-edge.ron"
    replay.write_text('RectMaskSoftnessProbe(child: "Child", under: Some("Underlay"), frames: [\n' + ',\n'.join(frames) + '\n])\n', encoding="utf-8")
    manifest = out / "editor-manifest.json"
    manifest.write_text(json.dumps({"schema_version": 1, "frames": [{"id": steps[-1][0], "project": ".",
        "scene": SCENE.as_posix(), "replay": replay.name, "size": [320, 180]}]}), encoding="utf-8")

    editor, player = args.editor.resolve(strict=True), args.player.resolve(strict=True)
    editor_out, player_out = out / "editor", out / "player"
    commands = {
        "editor": [editor, "--nographics", "--verify-canvas-rect-mask-softness", manifest, editor_out],
        "player": [player, "--project", out, "--scene", SCENE, "--width", "320", "--height", "180", "--frames", "0",
                   "--canvas-event-script", replay, "--headless-capture", player_out / "frame.png",
                   "--canvas-rect-mask-softness-report", player_out / "frame.json"],
    }
    candidate = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    report = {"candidate_commit": candidate, "scene_sha256": digest(scene), "replay_sha256": digest(replay), "hosts": {}}
    for host, paths in commands.items():
        folder = out / host
        folder.mkdir()
        command = list(map(str, paths))
        receipt = {"command": command, "binary_sha256": digest(paths[0]), "log": f"{host}/host.log"}
        report["hosts"][host] = receipt
        try:
            with (out / receipt["log"]).open("wb") as log:
                receipt["exit_code"] = subprocess.run(command, cwd=ROOT, stdout=log, stderr=subprocess.STDOUT, timeout=120).returncode
            if receipt["exit_code"] != 0:
                raise ValueError(f"host exited {receipt['exit_code']}")
            frame_path = folder / "frames.json"
            receipt.update(frames=f"{host}/frames.json", frames_sha256=digest(frame_path))
            rows = json.loads(frame_path.read_text(encoding="utf-8"))["frames"]
            verify_frames(host, rows, steps)
            receipt["passed"] = len(rows)
            print(f"{host}: {len(rows)} frames passed")
        except (OSError, KeyError, TypeError, ValueError, subprocess.TimeoutExpired) as error:
            receipt["error"] = str(error)
            print(f"{host}: {error}")
    path = out / "report.json"
    path.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(f"{path} SHA-256 {digest(path)}")
    return int(any("error" in receipt for receipt in report["hosts"].values()))


if __name__ == "__main__":
    raise SystemExit(main())
