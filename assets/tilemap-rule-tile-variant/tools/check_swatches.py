"""Verify the authored swatches, atlas entries, and screen-space sample points."""

import hashlib
import json
from pathlib import Path
import re
from uuid import UUID

from PIL import Image


ROOT = Path(__file__).resolve().parents[1]
PALETTE = ("FFFFFF", "0000FF", "00FF00", "8000FF", "FF8000", "00FFFF", "FF0000", "FFFF00")
GUID = UUID("4d8e4a35-4323-52b0-ae64-742038bf3b01")


def require(condition, message):
    if not condition:
        raise SystemExit(message)


def rgba(rgb):
    return (*bytes.fromhex(rgb.lstrip("#")), 255)


def main():
    truth = json.loads((ROOT / "truth.json").read_text(encoding="utf-8"))
    texture = truth["texture"]
    source = ROOT / texture["path"]
    meta = source.with_suffix(".png.meta").read_text(encoding="utf-8")
    atlas = (ROOT / texture["atlas"]).read_text(encoding="utf-8")
    guid = ", ".join(map(str, GUID.bytes))
    sampling = ("pixels_per_unit: 16.0", "filter_mode: Nearest", "srgb: true", "next_slice_id: 9")
    require(texture["guid"] == str(GUID) and f"guid: (({guid}))" in meta and all(field in meta for field in sampling), "Sprite metadata mismatch")
    entries = re.findall(r'Sprite\(guid: \(\(([^)]*)\)\), path: "([^"]*)", slice_id: (\d+)\)', atlas)
    require(entries == [(guid, texture["path"], str(i)) for i in range(1, 9)], "Atlas entries mismatch")
    slices = list(re.finditer(r"\(id: (\d+), name: .+?, rect_px: \((\d+), (\d+), (\d+), (\d+)\)\)", meta))
    require([tuple(map(int, m.groups())) for m in slices] == [(i, 16*(i-1), 0, 16, 16) for i in range(1, 9)], "Slice rectangles mismatch")
    with Image.open(source) as image:
        require(image.mode == "RGBA" and image.size == (128, 16), "Expected 128×16 RGBA")
        tiles = [image.crop((16*i, 0, 16*i+16, 16)) for i in range(8)]
    for i, (tile, color) in enumerate(zip(tiles, PALETTE, strict=True), 1):
        for y in range(16):
            for x in range(16):
                mark = i in (2, 5) and 6 <= x <= 9 and 1 <= y <= 2
                require(tile.getpixel((x, y)) == rgba("FFFF00" if mark else color), f"Slice {i} pixel ({x},{y}) differs")

    rotations = {90: Image.Transpose.ROTATE_270, 270: Image.Transpose.ROTATE_90}
    for row in truth["sample_points"]["centers"]:
        x, y = row["cell"]
        require(row["pixel"] == [160 + 16*x, 96 - 16*y], f"Unexpected center for cell {x,y}")
        tile = tiles[row["sprite_slice"] - 1]
        if row["output_pose"] in rotations:
            tile = tile.transpose(rotations[row["output_pose"]])
        require(tile.getpixel((8, 8)) == rgba(row["color"]), f"Center color differs at cell {x,y}")
    for slice_id, (cx, cy), sample, rotate in (
        (2, (144, 96), (150, 96), 90), (5, (160, 96), (154, 96), 270),
        (2, (144, 96), (144, 90), 0), (5, (160, 96), (160, 90), 0),
    ):
        tile = tiles[slice_id - 1]
        if rotate:
            tile = tile.transpose(rotations[rotate])
        require(tile.getpixel((sample[0] - cx + 8, sample[1] - cy + 8)) == rgba("FFFF00"), f"Orientation mark differs at {sample}")

    pairs = json.loads((ROOT / "assets_manifest.json").read_text(encoding="utf-8"))["asset_pairs"]
    declared = set()
    for pair in pairs:
        require(pair["sidecar"] == pair["asset"] + ".meta", f"Mismatched sidecar for {pair['asset']}")
        for key in ("asset", "sidecar"):
            path = ROOT / pair[key]
            require(hashlib.sha256(path.read_bytes()).hexdigest() == pair[key + "_sha256"], f"Fingerprint mismatch: {pair[key]}")
            declared.add(path)
    require(declared == {p for p in (ROOT / "assets").rglob("*") if p.is_file()}, "Fixture files and asset manifest differ")
    print(f"PASS 8 slices, 2048 RGBA pixels, 5 cell centers, 4 orientation marks, {len(pairs)} asset pairs")


if __name__ == "__main__":
    main()
