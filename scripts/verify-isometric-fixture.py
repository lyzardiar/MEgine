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
    guid_text = {}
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
        guid_text[str(asset).replace('\\', '/')] = match.group(0).split(':', 1)[1].strip()
        importer = ('Scene' if str(asset).endswith('.mscene.ron') else 'Tile' if str(asset).endswith('.tile.ron')
                    else 'SpriteAtlas' if str(asset).endswith('.spriteatlas.ron') else 'Sprite')
        require(re.search(r'\bimporter:\s*' + importer + r'\s*,', meta), f'wrong importer: {asset}')
    with Image.open(FIXTURE / 'Textures/IsoSwatches.png') as source:
        im = source.convert('RGBA')
        require(im.size == (256, 32), 'wrong swatch size')
        for i, color in enumerate(COLORS):
            rgba = tuple(bytes.fromhex(color)) + (255,)
            for y in range(32):
                for x in range(32):
                    covered = i >= 6 or (y < 16 and abs(2*x-31) + 2*abs(2*y-15) <= 32)
                    require(im.getpixel((i*32+x, y)) == (rgba if covered else (0, 0, 0, 0)), f'bad swatch pixel: {i+1}, {x}, {y}')
    with Image.open(FIXTURE / 'Textures/WhiteMarker.png') as source:
        white = source.convert('RGBA')
        require(white.size == (8, 8) and all(p == (255, 255, 255, 255) for p in white.getdata()), 'bad white marker')
    sprite_guid = guid_text['Textures/IsoSwatches.png']
    sprite_meta = (FIXTURE / 'Textures/IsoSwatches.png.meta').read_text(encoding='utf-8')
    require('pixels_per_unit: 16.0' in sprite_meta and 'filter_mode: Nearest' in sprite_meta and 'srgb: true' in sprite_meta, 'incorrect swatch import settings')
    atlas = (FIXTURE / 'Topologies.spriteatlas.ron').read_text(encoding='utf-8')
    require('max_page_size: 2048' in atlas and 'padding_px: 2' in atlas, 'incorrect atlas settings')
    for i, name in enumerate(NAMES, 1):
        tile = (FIXTURE / 'Tiles' / (name + '.tile.ron')).read_text(encoding='utf-8')
        require('sprite_guid: ' + sprite_guid in tile and f'sprite_slice_id: {i},' in tile, f'{name}: wrong sprite reference')
        require(f'id: {i}, name: "{name}", rect_px: ({(i-1)*32}, 0, 32, {32 if i > 6 else 16})' in sprite_meta, f'{name}: wrong slice')
        require('guid: ' + sprite_guid in atlas and f'slice_id: {i})' in atlas, f'{name}: absent from atlas')
    scene = (FIXTURE / assets[0]).read_text(encoding='utf-8-sig')
    for name in ('IsoGrid', 'StrokeLayer', 'Base', 'SlopeWalls', 'SpriteOverBase', 'SpriteUnderWall', 'SlopeBall'):
        require(f'name: "{name}"' in scene, f'missing scene entity {name}')
    require('layout: Isometric' in scene, 'missing Isometric layout')
    require('cell_size: (2.0, 1.0)' in scene and 'orthographic_size: 5.625' in scene, 'wrong grid or camera')
    require(re.search(r'\(coord: \(0, 0\), cells: \[([^\]]+)\]\)', scene) is not None, 'missing corner chunk')
    corner = re.search(r'\(coord: \(0, 0\), cells: \[([^\]]+)\]\)', scene).group(1)
    require('(index: 254, tile_index: 6)' in corner and '(index: 255, tile_index: 7)' in corner,
            'C1-16 foreground cells must be cyan (14,15) and amber (15,15)')
    require(re.search(r'\(coord: \(0, 1\), cells: \[([^\]]*\(index: 15, tile_index: 6\)[^\]]*)\]\)', scene),
            'C1-16 back cell (15,16) must be cyan')
    for name in NAMES:
        tile_path = f'Tiles/{name}.tile.ron'
        require('tile_guid: ' + guid_text[tile_path] in scene and 'assets/tilemap-topologies/' + tile_path in scene, f'{name}: scene reference missing')
    print(f'fixture: {len(assets)} asset/sidecar pairs, unique GUIDs, swatch pixels and entity names checked')
    return 0


if __name__ == '__main__':
    try:
        raise SystemExit(main())
    except (OSError, ValueError) as exc:
        print(f'fixture check failed: {exc}', file=sys.stderr)
        raise SystemExit(1)
