"""Check NL3-U04/U05 arrow wings in the 880×640 offline Editor replay."""

import argparse
from pathlib import Path

from PIL import Image


def author_color(r, g, b):
    return min(r, g, b) >= 155 and max(r, g, b) - min(r, g, b) <= 40


def query_color(r, g, b):
    return g >= 145 and g - max(r, b) >= 32


def wing_pixels(frame, columns, matches):
    # Omit the span's center rows. Both sides of the line must have wing pixels.
    left, right = columns
    bands = [(390, 394), (399, 403)]
    return tuple(sum(matches(*pixel) for pixel in frame.crop((left, top, right, bottom)).getdata())
                 for top, bottom in bands)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("stage", type=Path, help="Editor verification output directory")
    args = parser.parse_args()
    # The L30 author arrows have tips near x=478 (reverse) and x=508 (forward).
    # Sample the tail side of each tip. Both spans cross rows 395 and 396 in this view.
    reverse, forward = (479, 488), (498, 508)
    cases = [
        ("nl3-u04-one-way.png", author_color, False, True),
        ("nl3-u04-both-ways.png", author_color, True, True),
        ("nl3-u04-reverse-query.png", query_color, True, False),
        ("nl3-u05.png", author_color, True, True),
        ("nl3-u05-invalid-end.png", author_color, False, False),
    ]
    failed = False
    for name, color, expect_reverse, expect_forward in cases:
        with Image.open(args.stage / name) as source:
            if source.size != (880, 640):
                print(f"{name}: FAIL expected 880x640, got {source.size}")
                failed = True
                continue
            frame = source.convert("RGB")
        counts = [wing_pixels(frame, bounds, color) for bounds in (reverse, forward)]
        passed = all(min(pair) >= 2 if expected else max(pair) == 0
                     for pair, expected in zip(counts, (expect_reverse, expect_forward)))
        print(f"{name}: {'PASS' if passed else 'FAIL'} reverse={counts[0]} forward={counts[1]} (above, below)")
        failed |= not passed
    return int(failed)


if __name__ == "__main__":
    raise SystemExit(main())
