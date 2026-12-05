"""Standard headless startup checks for the Single scene-list fixture."""
import hashlib
import json
import re
import subprocess
from pathlib import Path


def run_startup_checks(binary, role, fixture_dir, output):
    """Launch the existing manifest and legacy fixtures, preserving per-run evidence."""
    from PIL import Image

    fixture_dir, output = Path(fixture_dir), Path(output)
    output.mkdir(parents=True, exist_ok=True)
    results = []
    for case, layout, scene in (
        ("C1", "sandbox", "assets/scenes/Outpost.mscene.ron"),
        ("C2-legacy", "legacy", "scenes/Outpost.mscene.ron"),
    ):
        project = (fixture_dir / layout).resolve()
        manifest = project / "meproject.ron"
        receipt = (output / (layout + ".ron")).resolve()
        frame = (output / (layout + ".png")).resolve()
        receipt.unlink(missing_ok=True)
        frame.unlink(missing_ok=True)
        command = [str(Path(binary).resolve()), "--project", str(project)]
        if role == "editor":
            command += ["--nographics", "--hub-result", str(receipt)]
        else:
            command += ["--width", "320", "--height", "180", "--frames", "0", "--headless-capture", str(frame), "--hub-result", str(receipt)]
        row = {"case": case, "command": command, "receipt": str(receipt), "passed": False}
        results.append(row)
        try:
            before = hashlib.sha256(manifest.read_bytes()).hexdigest()
            if layout == "legacy":
                content = manifest.read_text(encoding="utf-8")
                if not re.search(r"\bscenes\s*:\s*None\b", content) and re.search(r"\bscenes\s*:", content):
                    raise ValueError("legacy manifest unexpectedly contains scenes")
            process = subprocess.run(command, capture_output=True, text=True, timeout=300)
            row["exitCode"] = process.returncode
            (output / (layout + ".stdout.log")).write_text(process.stdout, encoding="utf-8")
            (output / (layout + ".stderr.log")).write_text(process.stderr, encoding="utf-8")
            after = hashlib.sha256(manifest.read_bytes()).hexdigest()
            row["manifestBefore"], row["manifestAfter"] = before, after
            if process.returncode != 0: raise ValueError("startup process returned nonzero")
            if before != after: raise ValueError("startup modified manifest")
            text = receipt.read_text(encoding="utf-8")
            status = re.search(r"\bstatus\s*:\s*Ready\b", text)
            match = re.search(r'\bscene\s*:\s*("(?:\\.|[^"\\])*")', text)
            actual = json.loads(match.group(1)).replace("\\", "/") if match else None
            if not status or actual != scene: raise ValueError("incorrect Ready status or startup scene")
            row["scene"] = actual
            if role == "player":
                with Image.open(frame) as image:
                    image = image.convert("RGB")
                    if image.size != (320, 180): raise ValueError("wrong first-frame dimensions")
                    pixels = [image.getpixel(point) for point in ((0, 0), (160, 90))]
                    expected = [(15, 31, 61), (36, 127, 255)]
                    if any(abs(a-b) > 3 for pixel, target in zip(pixels, expected) for a, b in zip(pixel, target)):
                        raise ValueError("wrong first-frame background or badge")
                row["frame"] = str(frame)
                row["frameSha256"] = hashlib.sha256(frame.read_bytes()).hexdigest()
                row["framePixels"] = pixels
            row["passed"] = True
        except (OSError, ValueError, TypeError, subprocess.TimeoutExpired) as exc:
            row["reason"] = str(exc)
    return results
