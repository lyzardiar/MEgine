#!/usr/bin/env python3
"""Independent P3D arithmetic auditor. Input schema and scope: --help."""
import argparse
import json
import math
from pathlib import Path

EXPECTED = {0: (0, 0, 0, 0, 0), 1: (2, 2, 0, 0, 2), 2: (3, 2, 0, 1, 2), 3: (4, 2, 0, 2, 2), 4: (5, 3, 2, 2, 1), 7: (5, 3, 3, 2, 0)}
KEYS = ('requested', 'spawned', 'expired', 'dropped_capacity', 'alive')


def require(condition, message):
    if not condition:
        raise ValueError(message)


def rgba(value, label):
    require(isinstance(value, list) and len(value) == 4 and all(type(x) in (int, float) and math.isfinite(x) and 0 <= x <= 1 for x in value), label + ': expected four finite normalized channels')
    return value


def verify(data, root):
    # Normalized reports are explicit: no invented defaults or missing-case passes.
    p = data['p3d01']
    require(p['seed'] == 7 and abs(p['fixed_dt'] - 1/60) < 1e-12, 'P3D-01 seed/dt')
    for host in ('editor', 'player'):
        frames = p[host]['frames']
        require(len(frames) == 8 and [f['frame'] for f in frames] == list(range(8)), host + ': require F0..F7')
        for f in frames:
            values = tuple(f[k] for k in KEYS)
            require(all(type(v) is int and v >= 0 for v in values) and type(f['invalid']) is int and f['invalid'] >= 0, host + ': invalid counter')
            require(f['requested'] == f['spawned'] + f['dropped_capacity'] and f['alive'] == f['spawned'] - f['expired'] - f['invalid'], host + ': counter conservation')
            if f['frame'] in EXPECTED:
                require(values == EXPECTED[f['frame']] and f['invalid'] == 0, host + ': incorrect F' + str(f['frame']))
        require(p[host]['birth_sequences'] == [0, 1, 4], host + ': birth sequence')
        require(p[host]['loop_first_birth_frame'] == 4, host + ': looping first birth')
    require(p['editor']['frames'] == p['player']['frames'], 'P3D-01 host mismatch')
    probes = data['p3d03']['probes']
    require({x['mode'] for x in probes} == {'alpha', 'additive'}, 'P3D-03 requires both blend modes')
    for probe in probes:
        src, dst = rgba(probe['source'], 'source'), rgba(probe['destination'], 'destination')
        expected = [src[i] * src[3] + dst[i] * (1 - src[3] if probe['mode'] == 'alpha' else 1) for i in range(3)]
        expected.append(src[3] + dst[3] * (1-src[3]) if probe['mode'] == 'alpha' else dst[3])
        # Measured RGBA8 is in the same linear space, before any tone mapping.
        for host in ('editor', 'player'):
            actual = probe[host]
            require(isinstance(actual, list) and len(actual) == 4 and all(type(v) is int and 0 <= v <= 255 for v in actual), 'P3D-03 invalid RGBA8')
            require(all(abs(actual[i]/255 - expected[i]) <= 2/255 + 1e-12 for i in range(4)), 'P3D-03 incorrect ' + probe['mode'] + ' blend ' + host)
        require(all(abs(a-b) <= 2 for a, b in zip(probe['editor'], probe['player'])), 'P3D-03 host mismatch')
    baseline = data['p3d06']['baseline']; candidate = data['p3d06']['candidate']
    for key in ('adapter', 'scene', 'frame', 'width', 'height', 'format', 'config'):
        require(key in baseline and baseline[key] == candidate[key], 'P3D-06 mismatched or missing ' + key)
    require(baseline['format'] == 'RGBA8' and type(baseline['width']) is int and baseline['width'] > 0 and type(baseline['height']) is int and baseline['height'] > 0, 'P3D-06 format/dimensions')
    require(baseline['commit'] and candidate['commit'], 'P3D-06 missing commits')
    for key in ('particle_2d_counts', 'particle_2d_order', 'draw_events'):
        require(key in baseline and baseline[key] == candidate[key], 'P3D-06 mismatch ' + key)
    for event in candidate['draw_events']:
        require('particle_3d' not in event.lower(), 'P3D-06 unexpected 3D particle draw')
    a = (root / baseline['rgba_file']).read_bytes(); b = (root / candidate['rgba_file']).read_bytes()
    require(len(a) == len(b) == baseline['width'] * baseline['height'] * 4, 'P3D-06 invalid RGBA8 byte length')
    require(a == b, 'P3D-06 nonzero pixel difference')


def main():
    parser = argparse.ArgumentParser(description='Audit normalized P3D-01 counters, P3D-03 linear RGBA8 blend probes and P3D-06 raw RGBA8 baseline. See task record for schema and scope.')
    parser.add_argument('report', type=Path)
    args = parser.parse_args()
    try:
        verify(json.loads(args.report.read_text(encoding='utf-8')), args.report.parent)
    except (ValueError, KeyError, TypeError, OSError, IndexError) as exc:
        print('FAIL:', exc)
        return 1
    print('PASS: P3D-01 counters, P3D-03 blend probes, P3D-06 empty-path comparison')
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
