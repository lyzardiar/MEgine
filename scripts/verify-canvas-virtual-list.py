#!/usr/bin/env python3
"""Reconcile four frozen replay reports and probes against the fixed virtual-list truth.

Inputs: candidate.json; report/probe JSON for editor/player at 1280x720 and
1024x768. See --help and the task record for the exact interchange schema.
Does not execute binaries or derive expected values from replay output.
"""
import argparse
import hashlib
import json
import math
import sys
from pathlib import Path

TRUTH = Path(__file__).with_name('canvas-virtual-list-truth.json')
HOSTS = ('editor', 'player')
SIZES = ('1280x720', '1024x768')


def read(path):
    return json.loads(path.read_text(encoding='utf-8-sig'))


def digest(path):
    with path.open('rb') as stream:
        return hashlib.sha256(stream.read()).hexdigest()


def require(actual, expected, location):
    if type(actual) is not type(expected) or actual != expected:
        raise ValueError(f'{location}: expected {expected!r}, got {actual!r}')


def number(actual, expected, location, tolerance=0):
    if isinstance(actual, bool) or not isinstance(actual, (int, float)) or not math.isfinite(actual) or abs(actual - expected) > tolerance:
        raise ValueError(f'{location}: expected {expected!r} ± {tolerance}, got {actual!r}')


def reconcile(candidate_path, inputs):
    manifest = read(candidate_path)
    commit = manifest['source']['commit']
    if not isinstance(commit, str) or len(commit) != 40 or any(c not in '0123456789abcdef' for c in commit):
        raise ValueError('candidate.source.commit: expected a full lowercase Git SHA-1')
    require(manifest['build_exit'], 0, 'candidate.build_exit')
    require(manifest['profile'], 'release', 'candidate.profile')
    hashes = {}
    for host in HOSTS:
        artifact = manifest['artifacts']['me-' + host]
        binary = Path(artifact.get('path', f'me-{host}.exe'))
        if not binary.is_absolute(): binary = candidate_path.parent / binary
        hashes[host] = digest(binary)
        require(hashes[host], artifact['sha256'], f'candidate.me-{host}.sha256')
    truth = read(TRUTH)
    for host in HOSTS:
        for size in SIZES:
            report_path, probe_path = inputs[(host, size)]
            report, probe = read(report_path), read(probe_path)
            label = f'{host}/{size}'
            for name, data in (('report', report), ('probe', probe)):
                for key, expected in (('host', host), ('resolution', size), ('commit', commit), ('executable_sha256', hashes[host])):
                    require(data[key], expected, f'{label}/{name}.{key}')
            require(probe['report_sha256'], digest(report_path), f'{label}/probe.report_sha256')
            frames = report['frames']
            if not isinstance(frames, list): raise ValueError(f'{label}/frames: expected array')
            for index, expected in enumerate(truth['frames']):
                if index >= len(frames): raise ValueError(f'{label}/{expected["frame"]}: missing frame')
                actual = frames[index]
                require(actual['frame'], expected['frame'], f'{label}/frame[{index}]')
                for key, value in expected.items():
                    if key == 'frame': continue
                    loc = f'{label}/{expected["frame"]}.{key}'
                    if key not in actual: raise ValueError(f'{loc}: missing field')
                    if key in ('content_height', 'scroll_offset_y', 'normalized_y'):
                        number(actual[key], value, loc, 1e-6 if key == 'normalized_y' else 0)
                    else: require(actual[key], value, loc)
                if actual['active_count'] > 8 or actual['pooled_inactive_count'] > 4 or actual['total_row_instances'] > 12:
                    raise ValueError(f'{label}/{expected["frame"]}: instance limit exceeded')
            if len(frames) != len(truth['frames']): raise ValueError(f'{label}/frames: unexpected extra or duplicate frame at index 28')
            require(probe['frame'], 'F19', f'{label}/probe.frame')
            require(probe['pixels'], truth['pixels'][size], f'{label}/F19.pixels')
            require(probe['guard_hit'], 'Underlay_GuardBtn', f'{label}/F19.guard_hit')
            require(probe['f27_click'], {'key': 'row_0002', 'index': 0}, f'{label}/F27.click')
    return commit, hashes


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--candidate', required=True, type=Path)
    for host in HOSTS:
        for size in SIZES:
            for kind in ('report', 'probe'):
                parser.add_argument(f'--{host}-{size}-{kind}', required=True, type=Path)
    args = vars(parser.parse_args())
    inputs = {(host, size): (args[f'{host}_{size}_report'], args[f'{host}_{size}_probe']) for host in HOSTS for size in SIZES}
    try:
        commit, hashes = reconcile(args['candidate'], inputs)
    except (OSError, ValueError, KeyError, TypeError, IndexError) as error:
        print(f'FAIL: {error}', file=sys.stderr)
        return 1
    print(f'PASS: {commit}, 4 runs × 28 frames; editor={hashes["editor"]} player={hashes["player"]}')
    return 0

if __name__ == '__main__': sys.exit(main())
