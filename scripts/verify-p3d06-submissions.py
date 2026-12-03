#!/usr/bin/env python3
"""Capture and compare P3D-06 draw events and submitted 2D particles (Python 3.11+)."""

import argparse
import hashlib
import json
import re
import subprocess
from pathlib import Path


CASES = (
    ('main', 'assets/particles-2d/scenes/Main.mscene.ron', {0: 0, 1: 3, 3: 4}),
    ('blend', 'assets/particles-2d/scenes/Blend.mscene.ron', {1: 4}),
    ('sort', 'assets/particles-2d/scenes/Sort.mscene.ron', {0: 0, 2: 4}),
    ('flipbook', 'assets/particles-2d-flipbook/scenes/CapacityPhase.mscene.ron', {2: 8}),
    ('physics', 'assets/physics-3d-events-layers/scenes/Main.mscene.ron', {0: 0, 60: 0}),
)


def require(condition, message):
    if not condition:
        raise ValueError(message)


def digest(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def field(body, name, indent):
    match = re.search(rf'(?m)^ {{{indent}}}{name}: (.*),$', body)
    require(match is not None, f'missing {name}')
    return match[1]


def rows(body, name):
    if re.search(rf'(?m)^    {name}: \[\],$', body):
        return []
    match = re.search(rf'(?ms)^    {name}: \[\n(.*?)^    \],$', body)
    require(match is not None, f'missing {name} list')
    items = re.findall(r'(?ms)^        \(\n(.*?)^        \),\n', match[1])
    require(len(items) > 0 and sum(len(item) + len('        (\n        ),\n') for item in items) == len(match[1]), f'invalid {name} entries')
    return items


def numbers(value):
    return tuple(int(item) for item in re.findall(r'-?\d+', value))


def read_report(path, expected_count, case):
    body = path.read_text(encoding='utf-8')
    get = lambda name: field(body, name, 4)
    config = [get(name) for name in ('adapter_name', 'backend', 'bindless_slots_per_page', 'target_viewport', 'target_size', 'target_format')]
    require(config[-3:] == ['GameView', '(320, 180)', '"Rgba8UnormSrgb"'], 'unexpected Game target')
    passes = [json.loads(field(row, 'pass_label', 12)) for row in rows(body, 'passes')]
    events = []
    draw_instances = {}
    for index, row in enumerate(rows(body, 'events')):
        get = lambda name: field(row, name, 12)
        require(int(get('event_id')) == index, 'non-contiguous event_id')
        stage, pipeline = json.loads(get('stage_tag')), json.loads(get('pipeline_label'))
        kind = re.search(r'(?m)^            kind: (\w+)', row)
        require(kind is not None, 'missing event kind')
        range_fields = re.findall(r'(?m)^                (vertices|indices|base_vertex|instances): (.*),$', row)
        events.append([int(get('submit_index')), int(get('pass_index')), kind[1], stage, pipeline, [list(pair) for pair in range_fields]])
        if kind[1] in ('Draw', 'DrawIndexed'):
            draw_instances[index] = numbers(dict(range_fields)['instances'])
    require(passes and events, 'empty Game event stream')
    require(not any(re.search(r'particle[_ -]?3d', name, re.I) for name in passes + [label for event in events for label in event[3:5]]), 'unexpected 3D particle stage')

    particles = []
    emitters = {}
    previous = (-1, -1)
    for row in rows(body, 'particle_2d_order'):
        get = lambda name: field(row, name, 12)
        event, emitter, ordinal = (int(get(name)) for name in ('event_id', 'emitter_entity_bits', 'ordinal'))
        start, end = numbers(get('instances'))
        sort_key = numbers(get('sort_key'))
        frame = get('frame_index')
        draw_start, draw_end = draw_instances[event]
        require((event, start) > previous and draw_start <= start < end <= draw_end and end == start + 1, 'particle outside actual instance order')
        require(len(sort_key) == 4 and emitters.setdefault(sort_key[3], emitter) == emitter, 'inconsistent emitter identity')
        particles.append(dict(event=event, instance=start, emitter=emitter, ordinal=ordinal, sort_key=list(sort_key), frame_index=None if frame == 'None' else numbers(frame)[0]))
        previous = (event, start)
    require(len(particles) == expected_count, f'expected {expected_count} particle submissions, got {len(particles)}')
    if case == 'sort' and expected_count:
        keys = [item['sort_key'] for item in particles]
        ids = [item['emitter'] for item in particles]
        require(keys == [[0, 0, 0, 1]] * 2 + [[0, 0, 0, 2]] * 2 and ids[0] == ids[1] != ids[2] == ids[3], 'Sort emitter/tie order changed')
        require([item['ordinal'] for item in particles] == [0, 1, 1, 0], 'Sort Oldest/Youngest order changed')
    if case == 'flipbook':
        slots = [[item['frame_index'] for item in particles if item['sort_key'][3] == index] for index in range(1, 5)]
        require(slots == [[0, 1], [1, 1], [1, 0], [0, 1]], 'CapacityPhase Flipbook slot order changed')
    return dict(path=str(path), sha256=digest(path), config=config, passes=passes, events=events, particles=particles)


def order(report):
    # The fixture's hierarchy index is stable across the two process-local ECS allocations.
    return [[row[key] for key in ('sort_key', 'ordinal', 'frame_index')] for row in report['particles']]


def run(command, log, result):
    with log.open('wb') as stream:
        exit_code = subprocess.run(command, stdout=stream, stderr=subprocess.STDOUT, check=False).returncode
    result['runs'].append(dict(command=command, exit_code=exit_code, log=str(log), sha256=digest(log)))
    require(exit_code == 0, f'exit {exit_code}: {log}')


def capture_pair(label, binaries, project, output, result):
    editor, player = [str(path.resolve(strict=True)) for path in binaries]
    result['binaries'][label] = {path: digest(Path(path)) for path in (editor, player)}
    result['reports'][label] = reports = {}
    for case, scene, frames in CASES:
        dest = output / label / case
        dest.mkdir(parents=True)
        scene_path = project / scene
        scene_hash = result['scenes'].setdefault(scene, digest(scene_path))
        run([editor, '--nographics', '--capture-game-frame-events', str(project), scene, ','.join(map(str, frames)), str(dest / 'editor')], dest / 'editor.log', result)
        for frame, count in frames.items():
            key = f'{case}-F{frame}'
            player_dest = dest / f'player-F{frame}'
            run([player, '--project', str(project), '--scene', scene, '--width', '320', '--height', '180', '--frames', str(frame),
                 '--frame-debug-capture', str(player_dest), '--no-gpu-timestamps'], dest / f'player-F{frame}.log', result)
            reports[key] = pair = {}
            for host, path in [('editor', dest / 'editor' / f'F{frame}' / 'report.ron'), ('player', player_dest / 'report.ron')]:
                pair[host] = read_report(path, count, case)
            require(pair['editor']['config'] == pair['player']['config'] and order(pair['editor']) == order(pair['player']), f'{label} {key}: Editor/Player mismatch')
        require(digest(scene_path) == scene_hash, f'{label} {case}: scene bytes changed')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--project', required=True, type=Path)
    parser.add_argument('--output', required=True, type=Path, help='new directory under tmp/docs-artifacts/')
    parser.add_argument('--candidate', required=True, nargs=2, type=Path, metavar=('EDITOR', 'PLAYER'))
    parser.add_argument('--baseline', nargs=2, type=Path, metavar=('EDITOR', 'PLAYER'))
    args = parser.parse_args()
    output = args.output.resolve()
    output.mkdir(parents=True, exist_ok=False)
    result = dict(runs=[], binaries={}, scenes={}, reports={}, exit_code=1)
    try:
        for label, binaries in [('candidate', args.candidate), ('baseline', args.baseline)]:
            if binaries:
                capture_pair(label, binaries, args.project.resolve(strict=True), output, result)
        if args.baseline:
            for key, hosts in result['reports']['candidate'].items():
                for host, candidate in hosts.items():
                    baseline = result['reports']['baseline'][key][host]
                    require(all(candidate[field] == baseline[field] for field in ('config', 'passes', 'events')) and order(candidate) == order(baseline), f'{key} {host}: baseline mismatch')
        result['exit_code'] = 0
        print(f"PASS: {len(result['reports']['candidate'])} frame cases per host, {len(result['reports'])} binary pair(s)")
    except (OSError, ValueError, KeyError, IndexError) as error:
        result['error'] = str(error)
        print(f'FAIL: {error}')
    finally:
        (output / 'summary.json').write_text(json.dumps(result, indent=2) + '\n', encoding='utf-8')
    return result['exit_code']


if __name__ == '__main__':
    raise SystemExit(main())
