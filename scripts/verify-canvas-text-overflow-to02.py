"""Check the original TO-02 replay probes and logical reports against the fixture truth."""

import argparse
import hashlib
import json
from pathlib import Path

from PIL import Image

WHITE = [255, 255, 255, 255]
BACKGROUND = [20, 24, 32, 255]
PROBES = {
    'clip': {'inside': ((64, 50), WHITE), 'outside': ((65, 50), BACKGROUND)},
    'ellipsis': {'marker-edge': ((51, 57), WHITE), 'marker-dot': ((51.5, 57), WHITE), 'clipped': ((64, 50), BACKGROUND)},
    'restore': {'restored': ((72, 50), BACKGROUND)},
}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def verify(report, baseline):
    data = report.read_bytes()
    frames = json.loads(data)['frames']
    originals = json.loads(baseline.read_bytes())['frames']
    require([frame['id'] for frame in frames] == list(PROBES), 'unexpected TO-02 replay frames')
    width, height = frames[0]['target_size']
    require((width, height) in ((320, 180), (640, 360)), 'unexpected resolution')
    scale = width // 320
    probes = []

    def measure(frame, name, pixel, rgba, expected):
        delta = max(abs(a - b) for a, b in zip(rgba, expected, strict=True))
        probes.append({'frame': frame, 'id': name, 'pixel': pixel, 'rgba': rgba, 'expected': expected, 'delta_lsb': delta})

    for frame, original in zip(frames, originals, strict=True):
        frame_id = frame['id']
        for key in ('id', 'target_size', 'texts', 'semantics', 'events'):
            require(frame[key] == original[key], f'{frame_id}: {key} changed')
        require(frame['semantics']['ProbeButton']['name'] == 'A中B', f'{frame_id}: wrong accessible name')
        require([p['id'] for p in frame['points']] == list(PROBES[frame_id]), f'{frame_id}: original probes changed')
        for point, old_point in zip(frame['points'], original['points'], strict=True):
            require(point['hit'] == old_point['hit'] and point['link_hit'] is None, f'{frame_id}: unexpected hit')
            logical, expected = PROBES[frame_id][point['id']]
            require(point['pixel'] == [int(x * scale) for x in logical], f'{frame_id}: fixed point moved')
            measure(frame_id, point['id'], point['pixel'], point['rgba'], expected)
        if frame_id == 'restore':
            with Image.open(report.parent / frame['png']) as image:
                pixel = [74 * scale, 49 * scale]
                measure(frame_id, 'restored-B-ink', pixel, list(image.convert('RGBA').getpixel(tuple(pixel))), WHITE)

    maximum = max(probe['delta_lsb'] for probe in probes)
    result = {'report_sha256': hashlib.sha256(data).hexdigest(), 'target_size': [width, height], 'probes': probes,
              'geometry_hits_and_semantics_match': True, 'maximum_channel_difference': maximum, 'gate_exit': int(maximum > 1)}
    print(json.dumps(result, ensure_ascii=False, indent=2))
    return result['gate_exit']


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--report', type=Path, required=True)
    parser.add_argument('--baseline', type=Path, required=True, help='same-host, same-size archived TO-02 report')
    args = parser.parse_args()
    raise SystemExit(verify(args.report, args.baseline))
