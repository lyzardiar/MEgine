"""Compare the renderable Canvas text overflow history within one native host."""

import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import sys

from PIL import Image, ImageChops

ROOT = Path(__file__).resolve().parents[1]
PROJECT = ROOT / 'assets/canvas-font-assets'
REPLAY = ROOT / 'scripts/canvas-text-overflow-v41-replay.ron'
SCENES = {
    'v41-ron': 'TextOverflowV41.mscene.ron',
    'v41-bin': 'TextOverflowV41.mscene.bin',
    'legacy': 'TextOverflowLegacy.mscene.ron',
}


def sha256(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def require(condition, detail):
    if not condition:
        raise ValueError(detail)


def compare(left, right, left_dir, right_dir):
    require(len(left) == len(right) == 3, 'expected three history replay frames')
    for a, b in zip(left, right, strict=True):
        for field in ('id', 'texts', 'points', 'semantics', 'events', 'target_size'):
            require(a[field] == b[field], f'{a["id"]}: history differs in {field}')
        with Image.open(left_dir / a['png']) as image_a, Image.open(right_dir / b['png']) as image_b:
            require(image_a.size == image_b.size == tuple(a['target_size']), f'{a["id"]}: PNG size differs')
            diff = ImageChops.difference(image_a.convert('RGBA'), image_b.convert('RGBA'))
            require(max(upper for _, upper in diff.getextrema()) == 0, f'{a["id"]}: RGBA differs')


def verify(args):
    output = args.output.resolve()
    require(output.is_relative_to(ROOT / 'tmp/docs-artifacts'), 'choose an output under tmp/docs-artifacts')
    output.mkdir(parents=True, exist_ok=True)
    executable = (args.player or args.editor).resolve()
    receipt = {'executable': str(executable), 'binary_sha256': sha256(executable), 'replay_sha256': sha256(REPLAY), 'runs': []}
    try:
        binary = PROJECT / 'assets/scenes' / SCENES['v41-bin']
        with binary.open('rb') as stream:
            require(stream.read(8) == b'MSCENE41', 'old BIN is missing MSCENE41 magic')
        reports = {}
        for label, name in SCENES.items():
            folder = output / label
            folder.mkdir(exist_ok=True)
            report = folder / 'frames.json'
            scene = 'assets/scenes/' + name
            argv = [str(executable), '--project', str(PROJECT), '--scene', scene, '--canvas-event-script', str(REPLAY),
                    '--width', str(args.width), '--height', str(args.width * 9 // 16)]
            argv += (['--nographics', '--verify-canvas-text-overflow', str(folder)] if args.editor else
                     ['--headless-capture', str(folder / 'final.png'), '--canvas-text-overflow-report', str(report)])
            row = {'scene': scene, 'scene_sha256': sha256(PROJECT / scene), 'argv': argv}
            receipt['runs'].append(row)
            with (folder / 'run.log').open('wb') as log:
                result = subprocess.run(argv, cwd=ROOT, stdout=log, stderr=subprocess.STDOUT, timeout=60,
                                        creationflags=getattr(subprocess, 'CREATE_NO_WINDOW', 0))
            row['exit_code'] = result.returncode
            require(result.returncode == 0, f'{label}: native exit {result.returncode}; see {folder / "run.log"}')
            reports[label] = json.loads(report.read_bytes())['frames']
            row['report_sha256'] = sha256(report)
        for label in ('v41-ron', 'v41-bin'):
            compare(reports['legacy'], reports[label], output / 'legacy', output / label)
        idle, link, literal = reports['legacy']
        require([idle['id'], link['id'], literal['id']] == ['legacy-idle', 'legacy-link', 'legacy-literal'], 'history replay frame IDs changed')
        require(idle['semantics']['LinkButton']['name'] == 'A中B', 'linked label name differs')
        require(idle['semantics']['LiteralButton']['name'] == '<link=literal>中文字</link>', 'plain label lost its literal markup')
        clicks = [event['link_click'] for event in link['events'] if event['link_click'] is not None]
        require(len(clicks) == 1 and clicks[0]['link_id'] == 'claim' and clicks[0]['count'] == 1, 'expected one native claim click')
        require(all(event['link_click'] is None for event in literal['events']), 'plain label dispatched a link')
        probes = {point['id']: point for point in idle['points']}
        require(probes['inside-link']['link_hit']['link_id'] == 'claim' and probes['inside-link']['rgba'] != [20, 24, 32, 255], 'linked glyph and hit probe must be visible')
        require(probes['literal']['link_hit'] is None and probes['literal']['rgba'] == [255, 255, 255, 255], 'literal markup must paint a glyph without a link')
        receipt.update(exit_code=0, maximum_channel_difference=0, equivalent_frames=6)
        print(f'TO-01 {args.width}px: six old RON/BIN frame comparisons, max channel delta 0, one claim click')
        return 0
    except (ValueError, OSError, subprocess.TimeoutExpired) as error:
        receipt.update(exit_code=1, error=str(error))
        print(error, file=sys.stderr)
        return 1
    finally:
        (output / 'receipt.json').write_text(json.dumps(receipt, ensure_ascii=False, indent=2) + '\n', encoding='utf-8')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    host = parser.add_mutually_exclusive_group(required=True)
    host.add_argument('--player', type=Path)
    host.add_argument('--editor', type=Path)
    parser.add_argument('--width', type=int, choices=(320, 640), required=True)
    parser.add_argument('--output', type=Path, required=True)
    sys.exit(verify(parser.parse_args()))
