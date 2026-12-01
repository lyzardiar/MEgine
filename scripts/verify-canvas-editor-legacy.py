#!/usr/bin/env python3
"""Compare independent full-composite --verify-canvas-editor captures."""

import argparse
from hashlib import file_digest
import json
from pathlib import Path
import sys

from PIL import Image, ImageChops


SIZE = (1600, 900)
FRAMES = (
    "00-play-initial.png", "01-edit.png", "02-play-after-click.png", "03-stop.png",
    "04-portrait.png", "05-legacy-3d-play.png", "06-sprite-importer.png", "07-active-camera.png",
    "08-no-active-camera.png", "09-camera-recovered.png", "10-sprite-valid.png", "11-sprite-missing-first.png",
    "12-sprite-missing-console.png", "13-sprite-empty.png", "14-sprite-missing-undo.png", "15-sprite-rebound.png",
)
COMPARISONS = {
    "baseline_repeat": ("baseline_a", "baseline_b"),
    "candidate_repeat": ("candidate_a", "candidate_b"),
    "cross_first": ("baseline_a", "candidate_a"),
    "cross_repeat": ("baseline_b", "candidate_b"),
}


def capture(path):
    with Image.open(path) as source:
        if source.format != "PNG" or source.mode != "RGBA" or source.size != SIZE:
            raise ValueError(f"{path}: expected {SIZE[0]}x{SIZE[1]} RGBA PNG, got {source.size} {source.mode} {source.format}")
        image = source.copy()
    with path.open("rb") as stream:
        return image, {"path": str(path), "sha256": file_digest(stream, "sha256").hexdigest()}


def compare(first, second):
    diff = ImageChops.difference(first, second)
    bands = diff.split()
    changed = bands[0]
    for band in bands[1:]:
        changed = ImageChops.lighter(changed, band)
    return {"max_channel_delta": max(hi for _, hi in diff.getextrema()),
            "differing_pixels": SIZE[0] * SIZE[1] - changed.histogram()[0],
            "bbox": changed.getbbox()}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--baseline", type=Path, nargs=2, required=True, metavar=("FIRST", "REPEAT"))
    parser.add_argument("--candidate", type=Path, nargs=2, required=True, metavar=("FIRST", "REPEAT"))
    parser.add_argument("--report", type=Path, required=True, help="Create a new JSON receipt")
    args = parser.parse_args()
    roots = dict(zip(("baseline_a", "baseline_b", "candidate_a", "candidate_b"),
                     (path.resolve() for path in (*args.baseline, *args.candidate)), strict=True))
    if len(set(roots.values())) != len(roots):
        parser.error("each run must supply an independent capture directory")

    rows = []
    for name in FRAMES:
        try:
            images, files = {}, {}
            for run, root in roots.items():
                images[run], files[run] = capture(root / name)
            comparisons = {key: compare(images[left], images[right]) for key, (left, right) in COMPARISONS.items()}
            rows.append({"frame": name, "files": files, "comparisons": comparisons,
                         "passed": all(item["max_channel_delta"] == 0 for item in comparisons.values())})
        except (OSError, ValueError) as error:
            rows.append({"frame": name, "passed": False, "error": str(error)})
    passed = sum(row["passed"] for row in rows)
    for row in rows:
        if not row["passed"]:
            details = row["error"] if "error" in row else ", ".join(
                f"{tag}={item['max_channel_delta']}" for tag, item in row["comparisons"].items() if item["max_channel_delta"])
            print(f"{row['frame']}: {details}", file=sys.stderr)
    receipt = {"size": SIZE, "mode": "RGBA", "threshold": 0, "passed_frames": passed, "rows": rows}
    args.report.parent.mkdir(parents=True, exist_ok=True)
    with args.report.open("x", encoding="utf-8", newline="\n") as stream:
        json.dump(receipt, stream, indent=2)
        stream.write("\n")
    print(f"{passed}/{len(rows)} full composites passed; {args.report}")
    return int(passed != len(rows))


if __name__ == "__main__":
    raise SystemExit(main())
