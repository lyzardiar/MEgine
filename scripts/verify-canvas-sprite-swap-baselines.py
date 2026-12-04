"""Verify fixed pre-change ColorTint ROIs and the SS-04 Inspector receipt."""

import argparse
import hashlib
import json
from pathlib import Path
import runpy
import shutil

from PIL import Image


MATRIX = runpy.run_path(str(Path(__file__).with_name("verify-canvas-sprite-swap.py")))
ROOT, command, sha, measure = (MATRIX[key] for key in ("ROOT", "command", "sha", "measure"))
FIXTURE = Path("assets/canvas-sprite-swap")
STANDARD = Path("assets/canvas-standard-controls")
MAIN = STANDARD / "scenes/Main.mscene.ron"
SIZE = (1280, 720)
CALLBACKS = ("Canvas click:", "Canvas toggle:")


def disabled_scene(source, on):
    changes = (
        ('ui_button: Some((on_click: SetText(target_name: "Under_Echo"',
         'ui_button: Some((interactable: false, on_click: SetText(target_name: "Under_Echo"'),
        ("ui_toggle: Some((is_on: false, group: Unassigned, graphic: Entity(92)",
         f"ui_toggle: Some((interactable: false, is_on: {str(on).lower()}, group: Unassigned, graphic: Entity(92)"),
    )
    for original, replacement in changes:
        if source.count(original) != 1:
            raise ValueError("Legacy disabled fixture authoring anchor changed")
        source = source.replace(original, replacement)
    return source


def copy_inputs(project, truth):
    for folder in (STANDARD, Path("assets/canvas-2d-mvp"), Path("assets/canvas-render-modes")):
        shutil.copytree(ROOT / folder, project / folder)
    source = project / MAIN
    if sha(source) != truth["ron_sha256"]:
        raise ValueError("Legacy RON SHA-256 mismatch")
    directory = project / FIXTURE
    directory.mkdir()
    archives = [FIXTURE / f"{name}.mscene.bin" for name in ("Legacy", "LegacyDisabled-0", "LegacyDisabled-1")]
    for archive, digest in zip(archives, truth["bin_sha256"], strict=True):
        if sha(ROOT / archive) != digest:
            raise ValueError(f"Legacy BIN SHA-256 mismatch: {archive}")
        for path in (archive, Path(f"{archive}.meta")):
            shutil.copyfile(ROOT / path, project / path)
    disabled = []
    for on, (_, digest, _) in enumerate(truth["disabled"]):
        path = STANDARD / f"scenes/LegacyDisabled-{on}.mscene.ron"
        (project / path).write_text(disabled_scene(source.read_text(encoding="utf-8"), bool(on)), encoding="utf-8", newline="\n")
        if sha(project / path) != digest:
            raise ValueError(f"Derived legacy RON SHA-256 mismatch: {path}")
        disabled.append(path)
    return [(MAIN, archives[0]), *zip(disabled, archives[1:], strict=True)]


def run_legacy(out, editor, player):
    truth = json.loads(Path(__file__).with_name("canvas-sprite-swap-legacy-truth.json").read_text(encoding="utf-8"))
    project = out / "project"
    inputs = copy_inputs(project, truth)
    events = [line.split("//")[0].strip().rstrip(",") for line in (ROOT / FIXTURE / "legacy-events.ron").read_text().splitlines()
              if line.strip() and not line.strip().startswith(("//", "[", "]"))]
    if events != [row[1] for row in truth["legacy"][1:]]:
        raise ValueError("Legacy replay differs from fixed steps")
    receipt = {"baseline_commit": truth["commit"], "truth_sha256": sha(Path(__file__).with_name("canvas-sprite-swap-legacy-truth.json")),
               "commands": [], "steps": [], "failures": []}
    for case, (ron, bin_scene) in enumerate(inputs):
        rows = [(step, logs, digests) for step, _, logs, digests in truth["legacy"]] if case == 0 else [
            (truth["disabled"][case - 1][0], [], truth["disabled"][case - 1][2])]
        for scene in (ron, bin_scene):
            work = out / f"case-{case}-{scene.suffix[1:]}"
            work.mkdir()
            script = work / "events.ron"
            script.write_text("[\n" + "".join(f"    {event},\n" for event in (events if case == 0 else [])) + "]\n", encoding="utf-8")
            commands = {"player": (player, "--project", project, "--scene", scene, "--width", SIZE[0], "--height", SIZE[1],
                                    "--frames", 0, "--headless-capture", work / "final.png", "--canvas-event-script", script,
                                    "--canvas-sprite-swap-report", work / "player")}
            if editor:
                commands["editor"] = (editor, "--nographics", "--verify-canvas-sprite-swap", project, scene, script, work / "editor",
                                      "--canvas-sprite-swap-size", *SIZE)
            for host, args in commands.items():
                result = command(work, host, *args)
                receipt["commands"].append(result)
                if result["exit"]:
                    receipt["failures"].append(f"{scene}/{host}: exit {result['exit']}")
            player_events = MATRIX["events"](work / "player.log")
            for index, (step, logs, digests) in enumerate(rows):
                record = {"scene": str(scene), "step": step, "expected_events": logs, "hosts": {}, "host_roi_diff": {}}
                crops = {}
                for host in commands:
                    key = f"step-{index:02}"
                    frame = work / host / f"{key}.png"
                    evidence = frame.with_suffix(".json")
                    if not frame.is_file() or not evidence.is_file():
                        receipt["failures"].append(f"{scene}/{step}/{host}: missing checkpoint")
                        continue
                    observed = json.loads(evidence.read_text(encoding="utf-8"))
                    if observed["backend"] != "Vulkan":
                        receipt["failures"].append(f"{scene}/{step}/{host}: backend differs from the Vulkan baseline")
                    actual = player_events.get(index) if host == "player" else [line for line in observed["events"] if line.startswith(CALLBACKS)]
                    if actual != logs:
                        receipt["failures"].append(f"{scene}/{step}/{host}: callback sequence mismatch")
                    stats = {}
                    with Image.open(frame) as image:
                        rgba = image.convert("RGBA")
                        crops[host] = {}
                        for (name, box), digest in zip(truth["rois"].items(), digests, strict=True):
                            crop = rgba.crop(box)
                            actual_digest = hashlib.sha256(crop.tobytes()).hexdigest()
                            stats[name] = {"box": box, "expected": digest, "actual": actual_digest}
                            if image.size != SIZE or actual_digest != digest:
                                receipt["failures"].append(f"{scene}/{step}/{host}/{name}: baseline RGBA mismatch")
                            crops[host][name] = crop
                    record["hosts"][host] = {"adapter": observed["adapter"], "backend": observed["backend"], "events": actual, "rois": stats}
                if "editor" in crops and "player" in crops:
                    info = record["hosts"]
                    if any(info["editor"][key] != info["player"][key] for key in ("adapter", "backend")):
                        receipt["failures"].append(f"{scene}/{step}: adapter or backend mismatch")
                    record["host_roi_diff"] = {name: measure(crops["editor"][name], crops["player"][name]) for name in truth["rois"]}
                receipt["steps"].append(record)
    return receipt


def run_inspector(out, editor):
    result = command(out, "inspector", editor, "--nographics", "--verify-canvas-sprite-swap-inspector", out / "inspector")
    path = out / "inspector/ss-04.json"
    receipt = json.loads(path.read_text(encoding="utf-8")) if path.is_file() else {}
    expected = {"check": "SS-04", "status": "pass", "button_states": 5, "toggle_combinations": 10}
    passed = result["exit"] == 0 and all(receipt.get(key) == value for key, value in expected.items()) and 200 <= receipt.get("inspector_width", 0) <= 201
    return {"commands": [result], "receipt": receipt, "failures": [] if passed else ["SS-04 replay did not produce a passing Inspector receipt"]}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--editor", type=Path)
    parser.add_argument("--player", type=Path)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--case", choices=("all", "legacy", "legacy-player", "inspector"), default="all")
    args = parser.parse_args()
    if (args.case != "legacy-player" and not args.editor) or (args.case != "inspector" and not args.player):
        parser.error("provide the binaries required by the selected case")
    out = args.output.resolve()
    out.mkdir(parents=True)
    editor, player = (path.resolve() if path else None for path in (args.editor, args.player))
    binaries = {str(path): sha(path) for path in (editor, player) if path}
    cases = {}
    if args.case != "inspector":
        cases["legacy"] = run_legacy(out, None if args.case == "legacy-player" else editor, player)
    if args.case in ("all", "inspector"):
        cases["inspector"] = run_inspector(out, editor)
    binary_changes = [name for name, digest in binaries.items() if sha(Path(name)) != digest]
    (out / "report.json").write_text(json.dumps({"binaries": binaries, "binary_changes": binary_changes, "cases": cases}, indent=2) + "\n", encoding="utf-8")
    for name, result in cases.items():
        if name == "inspector":
            print(f"{name}: {result['receipt'].get('status', 'missing receipt')}, {len(result['failures'])} failures")
        else:
            print(f"{name}: {len(result['steps'])} checkpoints, {len(result['failures'])} failures")
    return int(bool(binary_changes or any(result["failures"] for result in cases.values())))


if __name__ == "__main__":
    raise SystemExit(main())
