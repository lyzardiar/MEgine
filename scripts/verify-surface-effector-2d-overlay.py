"""Run SFE-10 against a QA Editor and its matching production CLI/Player."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess

from PIL import Image, ImageChops


STATES = {
    "positive", "negative", "zero", "narrow", "one-way", "mirrored-parent",
    "mirrored-child", "deselected", "disabled", "empty-mask", "missing-collider",
}
SIZE = (640, 360)


def require(condition, message):
    if not condition:
        raise ValueError(message)


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def run(out, commands, name, argv):
    log = out / f"{name}.log"
    command = [str(arg) for arg in argv]
    receipt = {"argv": command, "log": log.name}
    commands[name] = receipt
    with log.open("wb") as stream:
        try:
            receipt["exit_code"] = subprocess.run(command, stdout=stream, stderr=subprocess.STDOUT).returncode
        except OSError as error:
            receipt["launch_error"] = str(error)
            raise
    require(receipt["exit_code"] == 0, f"{name} exited {receipt['exit_code']}. See {log}")
    return log.read_text(encoding="utf-8", errors="replace")


def rgba(path):
    with Image.open(path) as image:
        return image.convert("RGBA")


def diff(before, after):
    require(before.size == after.size, "RGBA image sizes differ")
    delta = ImageChops.difference(before, after)
    return {
        "different_pixels": sum(pixel != (0, 0, 0, 0) for pixel in delta.getdata()),
        "max_channel_delta": max(high for _, high in delta.getextrema()),
    }


def non_background(image):
    width, height = image.size
    corners = {image.getpixel(point) for point in [(0, 0), (width - 1, 0), (0, height - 1), (width - 1, height - 1)]}
    require(len(corners) == 1, "camera frame has inconsistent background corners")
    background = corners.pop()
    return sum(pixel != background for pixel in image.getdata())


def compare_game(out, prefix, evidence, report):
    paths = [out / f"{prefix}-overlay-{label}.png" for label in ("on", "off")]
    images = [rgba(path) for path in paths]
    require(all(image.size == SIZE for image in images), f"{prefix}: unexpected capture size")
    pixel_counts = [non_background(image) for image in images]
    result = {**diff(*images), "non_background_pixels": pixel_counts, "samples": evidence,
              "sha256": {path.name: digest(path) for path in paths}}
    report[prefix] = result
    for pixels, row in zip(pixel_counts, evidence, strict=True):
        require(pixels > 0 and row["world_batches"] > 0 and row["world_quads"] > 0, f"{prefix}: frame has no visible 2D draws")
        require(row["fixed_step"] == row["new_collisions"] == row["new_triggers"] == 0, f"{prefix}: unexpected fixed step or physics events")
    for field in ("world_batches", "world_quads"):
        require(evidence[0][field] == evidence[1][field], f"{prefix}: {field} changed between samples")
    require(result["different_pixels"] == result["max_channel_delta"] == 0, f"{prefix}: Scene overlay changed RGBA pixels")


def verify(args, out, report):
    commands = report["commands"]
    authored = args.project.resolve()
    source = authored / "assets/scenes/Main.mscene.ron"
    report["authored_sha256"] = digest(source)
    report["editor_sha256"] = digest(args.editor)
    report["cli_sha256"] = digest(args.cli)
    cooked = out / "cooked"
    run(out, commands, "cook", [args.cli.resolve(), "build", authored, "--target", "windows", "--out", cooked])
    scenes = list(cooked.rglob("*.mscene.bin"))
    require(len(scenes) == 1, f"expected one production scene BIN, found {len(scenes)}")
    scene = scenes[0]
    report["cooked_scene"] = scene.relative_to(out).as_posix()
    report["cooked_scene_sha256"] = digest(scene)
    player = cooked / ("me-player.exe" if os.name == "nt" else "me-player")
    report["packaged_player_sha256"] = digest(player)
    errors = []
    for name, check in [("Editor", lambda: verify_editor(args.editor.resolve(), authored, out, report)),
                        ("Player", lambda: verify_player(player, cooked, scene, out, report))]:
        try:
            check()
        except (OSError, ValueError, KeyError) as error:
            errors.append(f"{name}: {error}")
    require(digest(source) == report["authored_sha256"] and digest(scene) == report["cooked_scene_sha256"], "capture modified the authored or cooked scene")
    require(not errors, "\n".join(errors))


def verify_editor(editor_path, authored, out, report):
    run(out, report["commands"], "editor", [editor_path, "--nographics", "--capture-surface-effector-2d", out, "--surface-effector-project", authored])
    editor = json.loads((out / "editor.json").read_text(encoding="utf-8"))
    pair = editor["pair"]
    require([row["overlay"] for row in pair] == [True, False], "expected Editor overlay on/off evidence")
    require(pair[0]["scene"]["arrow_nodes"] > 0 and pair[1]["scene"]["arrow_nodes"] == 0, "Scene arrow did not switch")
    require(pair[0]["scene"]["viewport"] == pair[1]["scene"]["viewport"], "Scene viewport changed between overlay samples")
    x, y, width, height = pair[0]["scene"]["viewport"]
    cx, cy = round(x + width / 2), round(y + height / 2)
    marker = (cx - 9, cy - 4, cx + 9, cy + 4)
    paths = [out / f"scene-overlay-{label}.png" for label in ("on", "off")]
    report["scene_marker"] = {**diff(*(rgba(path).crop(marker) for path in paths)), "sha256": {path.name: digest(path) for path in paths}}
    require(report["scene_marker"]["different_pixels"] > 0, "Scene marker did not change raster pixels")
    require({state["name"] for state in editor["states"]} == STATES, "Editor direction state report is incomplete")
    report["direction_frames"] = {name: digest(out / f"{name}.png") for name in sorted(STATES)}
    compare_game(out, "game", pair, report)


def verify_player(player, cooked, scene, out, report):
    # The production Player receives the same cooked scene and command options for both Editor overlay states.
    player_rows = []
    for label in ("on", "off"):
        log = run(out, report["commands"], f"player-{label}", [player, "--project", cooked, "--scene", scene.relative_to(cooked),
            "--headless-capture", out / f"player-overlay-{label}.png", "--frames", "0", "--width", SIZE[0], "--height", SIZE[1]])
        values = re.findall(r"Player frame evidence: fixed_steps=(\d+) world_batches=(\d+) world_quads=(\d+) collisions=(\d+) triggers=(\d+)", log)
        require(len(values) == 1, f"player-{label}: missing or ambiguous 2D frame evidence")
        fields = ("fixed_step", "world_batches", "world_quads", "new_collisions", "new_triggers")
        player_rows.append(dict(zip(fields, map(int, values[0]), strict=True)))
    compare_game(out, "player", player_rows, report)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--editor", type=Path, required=True)
    parser.add_argument("--cli", type=Path, required=True, help="production CLI with the matching Player beside it")
    parser.add_argument("--project", type=Path, default=Path("assets/physics-2d-surface-effector"))
    parser.add_argument("--out", type=Path, required=True, help="empty directory for raw PNGs, logs and report.json")
    args = parser.parse_args()
    out = args.out.resolve()
    out.mkdir(parents=True, exist_ok=True)
    if any(out.iterdir()):
        parser.error(f"output directory must be empty: {out}")
    report = {"schema": 1, "commands": {}}
    try:
        verify(args, out, report)
    except (OSError, ValueError, KeyError) as error:
        report.update(passed=False, error=str(error))
    else:
        report["passed"] = True
    (out / "report.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(f"SFE-10 {'PASS' if report['passed'] else 'FAIL'} — {out / 'report.json'}")
    if not report["passed"]:
        print(report["error"])
    return 0 if report["passed"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
