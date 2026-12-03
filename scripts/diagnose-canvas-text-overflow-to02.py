"""Reproduce TO-02 on the frozen Player and explain the first marker texel at 2x."""

import argparse
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import sys

from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
SOURCE_COMMIT = '11fda1b15cfa39df4366abddb22c2252583338e0'
PLAYER_SHA256 = '01da4278667a9dd13c962091703283054d0c85829d4e8042adbede295c740ffa'
REPLAY = '''CanvasTextOverflowReplay(frames: [
    (id: "ellipsis", before: [Mode("ProbeText", Ellipsis), Size("ProbeText", 25.0, 24.0)],
        texts: ["ProbeText"], semantics: ["ProbeButton"], capture: true,
        points: [(id: "marker-edge", at: Logical(51.0,57.0)),
                 (id: "marker-dot", at: Logical(51.5,57.0)), (id: "clipped", at: Logical(64.0,50.0))]),
])
'''


def sha256(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def require(condition, detail):
    if not condition:
        raise ValueError(detail)


def frame(report):
    return next(frame for frame in json.loads(report.read_bytes())['frames'] if frame['id'] == 'ellipsis')


def points(row):
    return {point['id']: point for point in row['points']}


def linear(srgb):
    return srgb / 12.92 if srgb <= .04045 else ((srgb + .055) / 1.055) ** 2.4


def srgb(linear_color):
    return 12.92 * linear_color if linear_color <= .0031308 else 1.055 * linear_color ** (1 / 2.4) - .055


def outline(font, character):
    glyph = font.getBestCmap()[ord(character)]
    coordinates, ends, _ = font['glyf'][glyph].getCoordinates(font['glyf'])
    units = font['head'].unitsPerEm
    corners = [[x * 20 / units, y * 20 / units] for x, y in coordinates]
    bounds = []
    start = 0
    for end in ends:
        contour = corners[start:end + 1]
        xs, ys = zip(*contour)
        bounds.append([min(xs), min(ys), max(xs), max(ys)])
        start = end + 1
    return bounds, font['hmtx'][glyph][0] * 20 / units


def diagnose(original, report):
    sys.path.insert(0, str(original / 'python-deps'))
    from fontTools.ttLib import TTFont

    archive = original / 'parent-matrix-r2'
    latin = archive / 'project/assets/Fonts/MeTestLatin.ttf'
    cjk = archive / 'project/assets/Fonts/MeTestCjk.ttf'
    with TTFont(latin) as font:
        boxes, advance = outline(font, '…')
    with TTFont(cjk) as font:
        cjk_boxes, cjk_advance = outline(font, '中')
    require((boxes, advance) == ([[1, 0, 3, 2], [4, 0, 6, 2], [7, 0, 9, 2]], 10), 'ellipsis fixture outline changed')
    require((cjk_boxes, cjk_advance) == ([[1, 1, 19, 14]], 20), 'corrected CJK fixture outline changed')
    low_report = archive / 'to02/player-320/frames.json'
    low = frame(low_report)
    live = frame(report)
    marker = live['texts'][0]['visible']['lines'][0]
    require(marker['marker']['box']['target_quad'][0] == [100, 80] and marker['baseline_target'][0][1] == 116,
            '2x marker placement or baseline changed')
    require(points(live)['marker-edge']['pixel'] == [102, 114], 'fixed TO-02 point moved')
    require(points(live)['marker-dot']['rgba'] == [255, 255, 255, 255], 'neighboring interior pixel changed')
    bg = points(live)['clipped']['rgba']
    require(bg == [20, 24, 32, 255], 'clipped control point is not background')
    require(points(low)['marker-edge']['rgba'] == [255, 255, 255, 255], '1x marker point is not solid white')
    # At 1x the atlas texels are sampled at their centers. Its first row is
    # opaque, opaque, transparent, opaque, opaque, transparent, opaque, opaque.
    mask = [[int(any(left <= x + .5 < right and bottom <= y + .5 < top for left, bottom, right, top in boxes))
             for x in range(1, 9)] for y in (1, 0)]
    with Image.open(low_report.parent / low['png']) as image:
        rgba = image.convert('RGBA')
        require(all(rgba.getpixel((51 + u, 56 + v)) == tuple([255] * 4 if a else bg)
                    for v, row in enumerate(mask) for u, a in enumerate(row)), '1x native raster mask differs from the fixture outline')

    def sample(px, py):
        u, v = (px + .5 - 102) / 2 - .5, (py + .5 - 112) / 2 - .5
        x0, y0 = int(u // 1), int(v // 1)
        rgb = alpha = 0.0
        for x in (x0, x0 + 1):
            for y in (y0, y0 + 1):
                if 0 <= x < 8 and 0 <= y < 2:
                    weight = (1 - abs(u - x)) * (1 - abs(v - y))
                    rgb += weight   # in-glyph texels carry white RGB even in transparent gaps
                    alpha += weight * mask[y][x]   # atlas gutter outside the bitmap is transparent black
        predicted = [round(255 * srgb(linear(rgb) * alpha + linear(channel / 255) * (1 - alpha))) for channel in bg[:3]] + [255]
        return {'pixel': [px, py], 'sample_rgb': rgb, 'sample_alpha': alpha, 'modeled_rgba': predicted}

    samples = []
    with Image.open(report.parent / live['png']) as image:
        rgba = image.convert('RGBA')
        for x, y in ((102, 114), (103, 114), (105, 114), (102, 112)):
            modeled = sample(x, y)
            modeled['native_rgba'] = list(rgba.getpixel((x, y)))
            require(max(abs(a - b) for a, b in zip(modeled['modeled_rgba'], modeled['native_rgba'], strict=True)) <= 1,
                    f'linear-filter model differs from native pixel {(x, y)}')
            samples.append(modeled)
    original_frames = {}
    for host in ('editor', 'player'):
        path = archive / f'to02/{host}-640/frames.json'
        value = points(frame(path))['marker-edge']
        require(value['pixel'] == [102, 114] and value['rgba'] == samples[0]['native_rgba'], f'{host} archival result differs')
        original_frames[host] = {'report_sha256': sha256(path), 'point': value['pixel'], 'rgba': value['rgba']}
    return {'font_sha256': {'latin': sha256(latin), 'cjk': sha256(cjk)}, 'ellipsis_outline_at_20px': boxes,
            'ellipsis_advance': advance, 'cjk_advance': cjk_advance, 'native_1x_mask': mask, 'original_2x': original_frames, 'samples': samples}


def run(original, output):
    require(output.is_relative_to(ROOT / 'tmp/docs-artifacts'), 'choose an output under tmp/docs-artifacts')
    candidate = json.loads((original / 'candidate.json').read_bytes())
    player = Path(candidate['artifacts']['me-player']['path'])
    require(candidate['source']['commit'] == SOURCE_COMMIT and sha256(player) == PLAYER_SHA256, 'use the unchanged 11fda1b Player')
    archived = original / 'parent-matrix-r2/project'
    project = output / 'project'
    project.mkdir(parents=True)
    shutil.copytree(archived / 'assets', project / 'assets')
    shutil.copytree(archived / 'ProjectSettings', project / 'ProjectSettings')
    shutil.copyfile(archived / 'meproject.ron', project / 'meproject.ron')
    replay = output / 'to02-fixed-point.ron'
    replay.write_text(REPLAY, encoding='utf-8')
    report = output / 'frames.json'
    argv = [str(player), '--headless-capture', str(output / 'final.png'), '--project', str(project), '--scene', 'assets/scenes/to02.mscene.ron',
            '--canvas-event-script', str(replay), '--canvas-text-overflow-report', str(report), '--width', '640', '--height', '360']
    with (output / 'player.log').open('wb') as log:
        result = subprocess.run(argv, cwd=ROOT, stdout=log, stderr=subprocess.STDOUT, timeout=60,
                                creationflags=getattr(subprocess, 'CREATE_NO_WINDOW', 0))
    require(result.returncode == 0, f'native Player exit {result.returncode}')
    receipt = diagnose(original, report)
    delta = max(255 - channel for channel in receipt['samples'][0]['native_rgba'])
    receipt.update(commit=SOURCE_COMMIT, binary_sha256=PLAYER_SHA256, argv=argv, report_sha256=sha256(report), native_exit=0,
                   threshold=1, maximum_channel_difference=delta, gate_exit=int(delta > 1))
    (output / 'diagnosis.json').write_text(json.dumps(receipt, ensure_ascii=False, indent=2) + '\n', encoding='utf-8')
    print(f'TO-02 (102,114): actual {receipt["samples"][0]["native_rgba"]}, model {receipt["samples"][0]["modeled_rgba"]}; {delta} LSB against limit 1')
    return receipt['gate_exit']


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--archive', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    options = parser.parse_args()
    try:
        sys.exit(run(options.archive.resolve(), options.output.resolve()))
    except (ValueError, OSError, subprocess.TimeoutExpired) as error:
        print(error, file=sys.stderr)
        sys.exit(2)
