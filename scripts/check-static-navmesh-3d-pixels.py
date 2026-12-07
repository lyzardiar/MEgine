"""Check the static navigation Game/Player captures against the fixture probes."""

import argparse
import json
from pathlib import Path

from PIL import Image, ImageChops


PROBES = Path(__file__).resolve().parents[1] / "assets/static-navmesh-3d/pixel-probes.json"
FRAMES = (0, 90, 150, 190)
SIZES = ("1280x720", "1024x768")


def rgb(image, center):
    x, y = center
    totals = [sum(channel) for channel in zip(*image.crop((x - 1, y - 1, x + 2, y + 2)).getdata())]
    return tuple((total + 4) // 9 for total in totals)


def matches(predicate, color):
    r, g, b = color
    checks = {
        "red_wall": r >= b + 80 and r >= g + 70,
        "green_agent": g >= r + 55 and g >= b + 45,
        "!green_agent": g < r + 55 or g < b + 45,
        "slate_ground": abs(r - g) <= 15 and abs(b - r) <= 12,
        "blue_overlay": b >= r + 35 and b >= 95,
        "no_blue_overlay": abs(b - r) <= 12,
    }
    return checks[predicate]


def applies(selector, frame):
    if ".." in selector:
        first, last = (int(value[1:]) for value in selector.split(".."))
        return first <= frame <= last
    return f"F{frame}" in selector.split(",")


def read(path, size):
    with Image.open(path) as source:
        if source.size != tuple(int(axis) for axis in size.split("x")):
            raise ValueError(f"{path.name}: expected {size}, got {source.size}")
        return source.convert("RGB")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("editor", type=Path, help="Editor verification output directory")
    parser.add_argument("player", type=Path, help="Directory containing player_WIDTHxHEIGHT_fFRAME.png")
    args = parser.parse_args()
    spec = json.loads(PROBES.read_text(encoding="utf-8"))
    errors = []
    checks = 0
    for size in SIZES:
        for frame in FRAMES:
            game = read(args.editor / f"play_{size}_f{frame}.png", size)
            player = read(args.player / f"player_{size}_f{frame}.png", size)
            histogram = ImageChops.difference(game, player).histogram()
            mae = sum((index % 256) * count for index, count in enumerate(histogram)) / (255 * 3 * game.width * game.height)
            if mae > spec["game_player_mae_max"]:
                errors.append(f"{size} F{frame}: Game/Player RGB MAE {mae:.6f}")
            for probe in spec["probes"]:
                for selector, expected in probe["game_and_player"].items():
                    if not applies(selector, frame):
                        continue
                    for view, image in (("Game", game), ("Player", player)):
                        color = rgb(image, probe["pixels"][size])
                        checks += 1
                        if not matches(expected, color):
                            errors.append(f"{view} {size} F{frame} {probe['id']}: expected {expected}, got {color}")
            print(f"{size} F{frame} RGB MAE {mae:.6f}")
    for error in errors:
        print(error)
    print(f"{checks} pixel assertions, {len(errors)} failures including MAE")
    return int(bool(errors))


if __name__ == "__main__":
    raise SystemExit(main())
