"""Verify the Canvas controls fixture against the real headless Player."""

import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess
import tempfile

from PIL import Image, ImageChops

ROOT = Path(__file__).resolve().parents[3]
PACK = Path("assets/canvas-mask-scroll-input")
SCENE = PACK / "scenes/Main.mscene.ron"
FIXTURE = PACK / "repros/controls_flow.ron"
CLICKS = [
    ("Underlay_StripBtn", 1), ("ItemBtn_0", 1), ("Outside_LegacyBtn", 1),
    ("ItemBtn_2", 1), ("ItemBtn_3", 1), ("Confirm_Btn", 1), ("ItemBtn_3", 2),
]


def require(condition, message):
    if not condition:
        raise AssertionError(message)


def click_log(log):
    return [(name, int(count)) for name, count in re.findall(r'^Canvas click: button="([^"]+)" count=(\d+)$', log, re.MULTILINE)]


def capture(player, temporary, name, script=None):
    out = temporary / name
    command = [str(player), "--project", str(ROOT), "--scene", SCENE.as_posix(),
               "--width", "1280", "--height", "720", "--nographics", "--out", str(out)]
    if script is not None:
        command += ["--canvas-event-script", str(script)]
    result = subprocess.run(command, cwd=ROOT, capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=120, check=False)
    require(result.returncode == 0, f"{name} exit {result.returncode}: " + " | ".join(result.stderr.splitlines()[-4:]))
    with Image.open(out / "player.png") as image:
        return image.convert("RGB"), result.stdout


def check_image(image, size, samples):
    require(image.size == size, f"size {image.size}, expected {size}")
    for point, expected in samples.items():
        actual = image.getpixel(point)
        require(actual == expected, f"pixel {point}: {actual}, expected {expected}")


def same_crop(actual, expected, bounds):
    return ImageChops.difference(actual.crop(bounds), expected.crop(bounds)).getbbox() is None


def write_events(directory, name, source):
    path = directory / f"{name}.ron"
    path.write_text(source, encoding="utf-8")
    return path


def verify(player, output):
    output.mkdir(parents=True, exist_ok=True)
    results = []

    def check(case, probe):
        try:
            detail = probe()
        except (AssertionError, OSError, subprocess.SubprocessError, ValueError) as error:
            results.append({"id": case, "status": "FAIL", "detail": str(error)})
        else:
            results.append({"id": case, "status": "PASS", "detail": detail})

    with tempfile.TemporaryDirectory(prefix="canvas-player-", dir=output) as workspace:
        temporary = Path(workspace)

        def initial_clip():
            image, log = capture(player, temporary, "initial")
            check_image(image, (1280, 720), {(60, 160): (255, 0, 255), (280, 500): (0, 255, 255)})
            require(not click_log(log), f"unexpected initial clicks: {click_log(log)}")
            return "1280x720, exact magenta and cyan pixels; no startup click"

        def threshold():
            script = write_events(temporary, "threshold-events", """[
                Resize(960, 540),
                Press(210.0, 285.0), Move(210.0, 280.0), Release(210.0, 280.0),
                Press(210.0, 285.0), Move(210.0, 279.0), Move(210.0, 285.0), Release(210.0, 285.0)
            ]""")
            image, log = capture(player, temporary, "threshold", script)
            check_image(image, (960, 540), {})
            require(click_log(log) == [("ItemBtn_2", 1)], f"threshold clicks: {click_log(log)}")
            require(log.count("Canvas cancel: reason=ScrollCapture") == 1, "6 physical px did not cancel once")
            return "0.75x: 5 physical px clicks; 6 px cancels once, including release at origin"

        def replay():
            image, log = capture(player, temporary, "flow", ROOT / FIXTURE)
            check_image(image, (960, 540), {(45, 120): (255, 0, 255), (210, 375): (0, 255, 255), (210, 135): (0, 255, 0)})
            require(image.getpixel((210, 119)) != (0, 255, 0) and image.getpixel((210, 120)) == (0, 255, 0),
                    "wheel did not clamp ItemBtn_3 to the expected top edge")
            require(click_log(log) == CLICKS, f"ordered flow clicks: {click_log(log)}")
            require("Canvas cancel: reason=ScrollCapture" in log, "drag did not cancel child")
            require("Canvas resize: 1280x720 -> 960x540" in log, "script resize missing")
            reference = write_events(temporary, "reference-events", """[
                Press(700.0, 168.0), Release(700.0, 168.0), Text("Hero张三丰李"), Key(Enter),
                Press(700.0, 168.0), Release(700.0, 168.0), Key(Home), Key(Delete), Key(Delete), Key(Delete), Key(Delete),
                Key(Delete), Key(Delete), Key(Delete), Key(Delete), Text("Hero张三甲"),
                Press(710.0, 258.0), Release(710.0, 258.0), Resize(960, 540)
            ]""")
            expected, _ = capture(player, temporary, "reference", reference)
            check_image(expected, (960, 540), {})
            for name, bounds in {
                "input": (460, 110, 720, 139),
                "Val:Hero张三甲": (450, 237, 810, 261),
                "Sub:Hero张三丰李": (450, 267, 810, 291),
                "Confirm:1": (450, 297, 810, 321),
            }.items():
                require(same_crop(image, expected, bounds), f"rendered {name} region differs from literal-input reference")
            return "7 ordered clicks; wheel-clamped green item; final input, live, submit and confirm pixels match literal input"

        def preedit():
            focus = "Press(700.0, 168.0), Release(700.0, 168.0), "
            active = 'ImePreedit("ce\'shi", Some((0, 6))), Key(Backspace), '
            cancelled = 'ImePreedit("", None), '
            compose = write_events(temporary, "compose-events", f"[{focus}{active}]")
            cancel = write_events(temporary, "cancel-events", f'[{focus}{active}{cancelled}Text("Hero"), FocusLost]')
            literal = write_events(temporary, "literal-events", f'[{focus}Text("Hero"), FocusLost]')
            composition, _ = capture(player, temporary, "compose", compose)
            original, _ = capture(player, temporary, "original")
            after, _ = capture(player, temporary, "cancel", cancel)
            expected, _ = capture(player, temporary, "literal", literal)
            echo, field = (600, 316, 1080, 348), (610, 150, 1060, 190)
            require(same_crop(composition, original, echo), "preedit or guarded Backspace changed committed echo")
            require(not same_crop(composition, original, field), "active composition did not change the field rendering")
            require(same_crop(after, expected, echo) and same_crop(after, expected, field), "cancel did not retain focus for input or left composition behind")
            require(not same_crop(after, original, echo), "committed Hero did not change the echo")
            return "composition changes field pixels only; empty preedit retains focus; later text matches literal input"

        check("C5/Legacy", initial_clip)
        check("C7", threshold)
        check("C5/C6/C7/C9/C10/C11/Resize", replay)
        check("C8/C11", preedit)

    failed = sum(result["status"] == "FAIL" for result in results)
    report = output / "player_controls_report.json"
    with player.open("rb") as file:
        digest = hashlib.file_digest(file, "sha256").hexdigest()
    report.write_text(json.dumps({
        "player_sha256": digest,
        "passed": len(results) - failed,
        "failed": failed,
        "assertions": results,
        "pending": {f"IME-{index:02}": "Requires native Windows desktop input" for index in range(1, 6)},
    }, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(f"Canvas controls Player: {len(results) - failed} passed, {failed} failed; {report}")
    return int(failed > 0)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("player", type=Path, help="Built me-player executable")
    parser.add_argument("output", type=Path, help="Report directory under tmp/docs-artifacts")
    args = parser.parse_args()
    raise SystemExit(verify(args.player.resolve(strict=True), args.output.resolve()))
