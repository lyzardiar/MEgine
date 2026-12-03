"""Validate the authored isometric fixture without importing or cooking it."""
import re
import sys
from pathlib import Path
from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
FIXTURE = ROOT / 'assets/tilemap-topologies'
NAMES = ('IsoRed', 'IsoBlue', 'IsoGreen', 'IsoYellow', 'IsoCyan', 'IsoSolidGreen', 'IsoTallCyan', 'IsoTallAmber')
COLORS = ('ff0000', '0000ff', '00ff00', 'ffff00', '00ffff', '00ff00', '00ffff', 'ff8800')


def require(condition, message):
    if not condition:
        raise ValueError(message)


def main():
    assets = [Path('scenes/Isometric.mscene.ron'), Path('Textures/IsoSwatches.png'),
              Path('Textures/WhiteMarker.png'), Path('Topologies.spriteatlas.ron')]
    assets += [Path('Tiles') / (name + '.tile.ron') for name in NAMES]
    guids = set()
    for asset in assets:
        path = FIXTURE / asset
        require(path.is_file() and Path(str(path) + '.meta').is_file(), f'missing asset or sidecar: {asset}')
        meta = Path(str(path) + '.meta').read_text(encoding='utf-8')
        match = re.search(r'guid:\s*\(\(([^)]+)\)\)', meta)
        require(match is not None, f'missing GUID: {asset}')
        guid = tuple(int(part.strip()) for part in match.group(1).split(','))
        require(len(guid) == 16 and all(0 <= part <= 255 for part in guid) and any(guid), f'invalid GUID: {asset}')
        require(guid not in guids, f'duplicate GUID: {asset}')
        guids.add(guid)
    with Image.open(FIXTURE / 'Textures/IsoSwatches.png') as source:
        im = source.convert('RGBA')
        require(im.size == (256, 32), 'wrong swatch size')
        for i, color in enumerate(COLORS):
            rgba = tuple(bytes.fromhex(color)) + (255,)
            for y in range(32):
                for x in range(32):
                    covered = i >= 6 or (y < 16 and abs(2*x-31) + 2*abs(2*y-15) <= 32)
                    require(im.getpixel((i*32+x, y)) == (rgba if covered else (0, 0, 0, 0)), f'bad swatch pixel: {i+1}, {x}, {y}')
    scene = (FIXTURE / assets[0]).read_text(encoding='utf-8-sig')
    for name in ('IsoGrid', 'StrokeLayer', 'Base', 'SlopeWalls', 'SpriteOverBase', 'SpriteUnderWall', 'SlopeBall'):
        require(f'name: "{name}"' in scene, f'missing scene entity {name}')
    require('layout: Isometric' in scene, 'missing Isometric layout')
    print(f'fixture: {len(assets)} asset/sidecar pairs, unique GUIDs, swatch pixels and entity names checked')
    return 0


if __name__ == '__main__':
    try:
        raise SystemExit(main())
    except (OSError, ValueError) as exc:
        print(f'fixture check failed: {exc}', file=sys.stderr)
        raise SystemExit(1)
