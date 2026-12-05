"""Compare four decoded RGBA captures from the localization headless replay."""

import argparse
from pathlib import Path

from PIL import Image, ImageChops


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("editor", type=Path, help="Editor --verify-localization output")
    parser.add_argument("player", type=Path, help="Player --localization-report output")
    args = parser.parse_args()
    failed = False
    for width, height in ((1280, 720), (1024, 768)):
        size = f"{width}x{height}"
        for locale, short in (("en-US", "en"), ("zh-CN", "zh")):
            editor_path = args.editor / f"editor_{short}_{size}.png"
            player_path = args.player / f"player-{locale}-{size}.png"
            with Image.open(editor_path) as editor, Image.open(player_path) as player:
                if editor.size != (width, height) or player.size != (width, height):
                    raise ValueError(f"{locale} {size}: Editor {editor.size}, Player {player.size}")
                ranges = ImageChops.difference(editor.convert("RGBA"), player.convert("RGBA")).getextrema()
                maximum = max(high for _, high in ranges)
            print(f"{locale} {size}: {width * height:,} pixels, max_abs_diff={maximum}")
            failed |= maximum != 0
    return int(failed)


if __name__ == "__main__":
    raise SystemExit(main())
