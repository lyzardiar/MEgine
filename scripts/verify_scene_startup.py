"""Standard headless startup checks for the Single scene-list fixture."""
import hashlib
import json
import re
import subprocess
from pathlib import Path


def file_sha256(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def execute(command, log, row):
    row["command"] = command
    with log.with_suffix(".stdout.log").open("wb") as stdout, log.with_suffix(".stderr.log").open("wb") as stderr:
        try:
            process = subprocess.run(command, stdout=stdout, stderr=stderr, timeout=300)
        except subprocess.TimeoutExpired as exc:
            raise ValueError("subprocess timed out after 300 seconds") from exc
    row["exitCode"] = process.returncode
    if process.returncode != 0:
        raise ValueError(f"subprocess returned nonzero ({process.returncode})")


def run_startup_checks(binary, role, fixture_dir, output, fixture_ready=None):
    binary, fixture_dir, output = Path(binary), Path(fixture_dir), Path(output)
    output.mkdir(parents=True, exist_ok=True)
    results = []
    cases = (
        ("C1", "sandbox", "assets/scenes/Outpost.mscene.ron", [(15, 31, 61), (36, 127, 255)]),
        ("C2-legacy", "legacy-catalog/sandbox", "assets/scenes/Outpost.mscene.ron", [(15, 31, 61), (36, 127, 255)]),
        ("C2-reorder", "reordered/sandbox", "assets/scenes/Sanctum.mscene.ron", [(66, 20, 36), (233, 41, 85)]),
    )
    standalone = fixture_ready is None
    if standalone:
        cases = (cases[0], ("C2-legacy", "legacy", "scenes/Outpost.mscene.ron", cases[0][3]))
    for case, layout, scene, colors in cases:
        project = (fixture_dir / layout).resolve()
        manifest = project / "meproject.ron"
        artifact = layout if standalone else case
        receipt = (output / (artifact + ".ron")).resolve()
        frame = (output / (artifact + ".png")).resolve()
        command = [str(binary.resolve()), "--project", str(project)]
        if role == "editor":
            command += ["--nographics", "--hub-result", str(receipt)]
        else:
            command += ["--width", "320", "--height", "180", "--frames", "0", "--headless-capture", str(frame), "--hub-result", str(receipt)]
        row = {"case": case, "command": command, "receipt": str(receipt), "passed": False}
        results.append(row)
        try:
            receipt.unlink(missing_ok=True)
            if role == "player":
                frame.unlink(missing_ok=True)
                row["frame"] = str(frame)
            if fixture_ready is False:
                raise ValueError("Editor Single fixture generation failed")
            before = file_sha256(manifest)
            content = manifest.read_text(encoding="utf-8")
            if case == "C2-legacy" and re.search(r"(?m)^\s*scenes\s*:", content) and not (standalone and re.search(r"\bscenes\s*:\s*None\b", content)):
                raise ValueError("legacy manifest unexpectedly contains scenes")
            if case == "C2-reorder" and not re.search(r'\bstartup_scene\s*:\s*"' + re.escape(scene) + '"', content):
                raise ValueError("saved reorder did not synchronize startup_scene")
            row["manifestBefore"] = before
            execute(command, output / artifact, row)
            row["manifestAfter"] = file_sha256(manifest)
            if row["manifestAfter"] != before:
                raise ValueError("startup modified manifest")
            receipt_text = receipt.read_text(encoding="utf-8")
            status = re.search(r"\bstatus\s*:\s*Ready\b", receipt_text)
            match = re.search(r'\bscene\s*:\s*("(?:\\.|[^"\\])*")', receipt_text)
            actual = json.loads(match.group(1)).replace("\\", "/") if match else None
            if not status or actual != scene:
                raise ValueError(f"incorrect Ready status or startup scene ({actual!r}, expected {scene!r})")
            row["scene"] = actual
            if role == "player":
                from PIL import Image

                with Image.open(frame) as image:
                    image = image.convert("RGB")
                    if image.size != (320, 180):
                        raise ValueError("wrong first-frame dimensions")
                    pixels = [image.getpixel(point) for point in ((0, 0), (160, 90))]
                row["frameSha256"] = file_sha256(frame)
                row["framePixels"] = pixels
                if any(abs(a - b) > 3 for pixel, target in zip(pixels, colors) for a, b in zip(pixel, target)):
                    raise ValueError(f"wrong first-frame background or badge ({pixels!r}, expected {colors!r})")
            row["passed"] = True
        except (OSError, ValueError, TypeError, ImportError) as exc:
            row["reason"] = str(exc)
    return results
