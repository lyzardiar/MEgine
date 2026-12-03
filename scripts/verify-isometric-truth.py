"""Check isometric captures against independent samples and each other."""
import argparse
import sys
from pathlib import Path

from PIL import Image
from isometric_truth import C1


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--case', choices=C1, required=True)
    parser.add_argument('images', nargs='+', type=Path, help='RGBA captures of the same case')
    args = parser.parse_args()
    try:
        images = []
        for path in args.images:
            with Image.open(path) as image:
                if image.size != (320, 180):
                    raise ValueError(f'{path}: expected 320x180, got {image.size}')
                images.append((path, image.convert('RGBA').copy()))
        failures = []
        for path, image in images:
            for point, rgb in C1[args.case]:
                expected = tuple(bytes.fromhex(rgb)) + (255,)
                actual = image.getpixel(point)
                if actual != expected:
                    failures.append(f'{path}: {point}: expected {expected}, got {actual}')
        reference = list(images[0][1].getdata())
        for path, image in images[1:]:
            difference = sum(a != b for a, b in zip(reference, image.getdata()))
            print(f'{path}: differing RGBA pixels = {difference}')
            if difference:
                failures.append(f'{path}: {difference} differing pixels')
        if failures:
            print('\n'.join(failures), file=sys.stderr)
            return 1
        print(f'{args.case}: {len(images)} image(s), {len(C1[args.case])} samples each: pass')
        return 0
    except (OSError, ValueError) as exc:
        print(str(exc), file=sys.stderr)
        return 1


if __name__ == '__main__':
    raise SystemExit(main())
