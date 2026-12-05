"""Audit eight previously missing fallback ROIs against authored fixture truth."""
import argparse
import json
from pathlib import Path
from PIL import Image

# Fixture: NoTarget has an unbound white target; Button falls back to the
# opaque left half of authored slice 16; Toggle starts on slice 11.
TRUTH = {
    "invalid-slice": {"Toggle": (255, 0, 128, 255), "NoTarget": (255, 255, 255, 255)},
    "shared": {"Button": (255, 255, 255, 255), "NoTarget": (255, 255, 255, 255)},
    "press": {"Button": (255, 255, 255, 255), "NoTarget": (255, 255, 255, 255)},
    "no-cross-state": {"Button": (255, 255, 255, 255), "NoTarget": (255, 255, 255, 255)},
}
BOXES = {"Button": (26, 30, 34, 38), "Toggle": (98, 30, 104, 38), "NoTarget": (168, 30, 176, 38)}
STEPS = ("initial", "invalid-slice", "shared", "press", "no-cross-state")


def audit(root):
    failures = []
    for index, step in enumerate(STEPS):
        for owner, expected in TRUTH.get(step, {}).items():
            for host in ("editor", "player"):
                path = root / "fallback" / host / f"step-{index:02}.png"
                try:
                    with Image.open(path) as image:
                        crop = image.convert("RGBA").crop(BOXES[owner])
                        different = sum(pixel != expected for pixel in crop.getdata())
                    if different:
                        failures.append(f"{step}/{owner}/{host}: {different} pixels differ")
                except (OSError, ValueError) as error:
                    failures.append(f"{step}/{owner}/{host}: {error}")
    return failures


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("matrix_dir", type=Path)
    args = parser.parse_args()
    failures = audit(args.matrix_dir)
    print(json.dumps({"groups": sum(map(len, TRUTH.values())), "comparisons": 16,
                      "failures": failures}, ensure_ascii=False))
    raise SystemExit(bool(failures))
