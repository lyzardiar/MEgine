"""Run fixed Canvas content-fit acceptance against one built Editor/Player candidate."""

import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import sys
from uuid import uuid4

from PIL import Image, ImageChops

ROOT = Path(__file__).resolve().parents[1]
PACK = Path("assets/canvas-content-fit")
RESULTS = ROOT / "tmp/docs-artifacts/testing-batches/canvas-content-fit"


def run(log, *args):
    with log.open("w", encoding="utf-8") as stream:
        result = subprocess.run([str(arg) for arg in args], cwd=ROOT, stdout=stream,
                                stderr=subprocess.STDOUT, timeout=180, check=False)
    if result.returncode:
        raise AssertionError(f"exit {result.returncode}; see {log.name}")


def compare_pixels(editor, player):
    with Image.open(editor) as left, Image.open(player) as right:
        if left.size != right.size:
            raise AssertionError(f"{left.size} vs {right.size} for {editor.name}")
        diff = ImageChops.difference(left.convert("RGB"), right.convert("RGB"))
        changed = diff.getbbox()
        if changed is not None:
            count = sum(pixel != (0, 0, 0) for pixel in diff.getdata())
            raise AssertionError(f"{editor.name}: {count} RGB pixels differ within {changed}")
    return f"{editor.name}: 0 differing RGB pixels"


def sha256(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def same_ids(*ids):
    return tuple((case, case) for case in ids)


def verify(editor, player, output):
    output.mkdir(parents=True)
    editor_out = output / "editor"
    project = editor_out / "project"
    player_out = output / "player"
    player_out.mkdir()
    results = []

    def check(case, action):
        try:
            detail = action()
        except (AssertionError, OSError, ValueError, subprocess.SubprocessError) as error:
            results.append({"id": case, "status": "FAIL", "detail": str(error)})
            print(f"{case} FAIL {error}")
        else:
            results.append({"id": case, "status": "PASS", "detail": detail})
            print(f"{case} PASS")

    def run_editor(flag, directory, log):
        run(output / log, editor, "--nographics", flag, directory)

    def run_content_fit_editor():
        run_editor("--verify-canvas-content-fit", editor_out, "editor.log")
        report = json.loads((editor_out / "editor-report.json").read_text(encoding="utf-8"))
        expected = {f"F{i}" for i in range(1, 12)}
        cases = report["cases"]
        if len(cases) != 11 or {row["id"] for row in cases if row["status"] == "PASS"} != expected:
            raise AssertionError("Editor report did not pass F1–F11")
        sidecar = PACK / "scenes/Main.mscene.ron.meta"
        if (ROOT / sidecar).read_bytes() != (project / sidecar).read_bytes():
            raise AssertionError("Main scene sidecar changed during save/reopen")
        return {"cases": cases, "report": "editor/editor-report.json"}

    def replay(name, scene, script, width, checkpoints, compare=()):
        prefix = player_out / name
        log = prefix.with_suffix(".log")
        run(log, player, "--project", project, "--scene", PACK / f"scenes/{scene}.mscene.ron",
            "--width", width, "--height", 240, "--canvas-event-script", PACK / f"scripts/{script}.ron",
            "--headless-capture", prefix.with_suffix(".png"))
        lines = log.read_text(encoding="utf-8", errors="replace").splitlines()
        actual = [line.removeprefix("Canvas checkpoint ").removesuffix(" PASS") for line in lines
                  if line.startswith("Canvas checkpoint ") and line.endswith(" PASS")]
        if actual != list(checkpoints):
            raise AssertionError(f"checkpoints {actual!r}, expected {list(checkpoints)!r}")
        return {"checkpoints": list(checkpoints),
                "pixels": [compare_pixels(editor_out / f"{e}.png", player_out / f"{name}-{p}.png")
                           for e, p in compare]}

    check("Editor F1–F11", run_content_fit_editor)
    replays = [
        ("wide-partial", "Main", "wide_scroll_and_shorten", 320,
         ("F3-short", "F3-long", "F4-append", "F4-remove", "F5-bottom", "F5-partial"),
         same_ids("F3-short", "F3-long", "F5-bottom", "F5-partial")),
        ("wide-under", "Main", "wide_scroll_and_under", 320, ("F5-bottom", "F6-under"),
         (("F6-bottom", "F5-bottom"), ("F6-under", "F6-under"))),
        ("narrow", "Main", "narrow_long_text", 200, ("F3-narrow",), same_ids("F3-narrow")),
    ]
    variants = [
        ("Conflict", "conflict", "F7-conflict"),
        ("ConflictFixed", "conflict_fixed", "F7-fixed"),
        ("Cycle", "cycle", "F8-cycle"),
        ("CycleFixed", "cycle_fixed", "F8-fixed"),
        ("OverlayRoot", "overlay_root", "F9-overlay"),
        ("WorldRoot", "world_root", "F9-world"),
        ("Disabled", "authored_height", "F10-authored"),
        ("Removed", "authored_height", "F10-authored"),
        ("Baked", "baked_height", "F10-baked"),
        ("StretchBefore", "stretched_height", "F10-stretch"),
        ("StretchBaked", "stretched_height", "F10-stretch"),
    ]
    replays += [(scene, scene, script, 320, (checkpoint,), ()) for scene, script, checkpoint in variants]
    for replay_args in replays:
        check(f"Player {replay_args[0]}", lambda args=replay_args: replay(*args))

    for name, flag in [("legacy", "--verify-canvas-editor"), ("auto-layout", "--verify-canvas-auto-layout"),
                       ("mask-input", "--verify-canvas-controls")]:
        check(f"Regression Editor {name}", lambda name=name, flag=flag: run_editor(flag, output / name, f"{name}.log"))
    def regression_player_layout():
        capture = player_out / "legacy-auto-layout.png"
        log = player_out / "legacy-auto-layout.log"
        run(log, player, "--project", output / "auto-layout/project", "--scene",
            "assets/canvas-auto-layout/scenes/Main.mscene.ron", "--width", 640, "--height", 360,
            "--simulate-click", "88,50", "--headless-capture", capture)
        clicks = [line for line in log.read_text(encoding="utf-8", errors="replace").splitlines()
                  if line.startswith("Canvas click:")]
        if clicks != ['Canvas click: button="BtnA" count=1']:
            raise AssertionError(f"auto layout click log {clicks!r}")
        with Image.open(capture) as bitmap:
            actual = bitmap.convert("RGB").getpixel((196, 50))
        if actual != (124, 58, 237):
            raise AssertionError(f"reactivated layout item pixel at (196,50) is {actual}")
        return "640x360, BtnA once; (196,50) #7C3AED"

    check("Regression Player auto-layout", regression_player_layout)
    check("Regression Player mask-input", lambda: run(
        output / "player-mask-input.log", sys.executable, ROOT / "assets/canvas-mask-scroll-input/repros/verify_player.py",
        player, output / "player-mask-input"))

    failed = sum(case["status"] == "FAIL" for case in results)
    report = {
        "binaries": {role: sha256(path) for role, path in [("editor", editor), ("player", player)]},
        "passed": len(results) - failed,
        "failed": failed,
        "results": results,
    }
    (output / "report.json").write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(f"Canvas content fit: {report['passed']} passed, {failed} failed; {output / 'report.json'}")
    return int(failed != 0)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("editor", type=Path, help="Built me-editor candidate")
    parser.add_argument("player", type=Path, help="Built me-player candidate")
    args = parser.parse_args()
    raise SystemExit(verify(args.editor.resolve(strict=True), args.player.resolve(strict=True), RESULTS / uuid4().hex))
