#!/usr/bin/env python3
"""Check SFE trajectories against literal physical expectations and each other."""
import argparse
import json
import math
import sys

VARIANTS = {
    'SFE-01': ['stationary'],
    'SFE-02': ['positive', 'negative', 'positive_swapped', 'negative_swapped', 'positive_multistep'],
    'SFE-03': ['rotated', 'mirror_x', 'mirror_y', 'parent_mirror_x', 'scale_xy'],
    'SFE-04': ['separated'],
    'SFE-05': ['layer_blocked', 'layer_allowed', 'layer_31_blocked', 'layer_31_allowed', 'pair_blocked', 'sensor'],
    'SFE-06': ['disabled', 'disable_running', 'remove_running', 'disable_collider', 'wake_reverse'],
    'SFE-07': ['one_way_front', 'one_way_back', 'one_way_drop'],
}

class Failure(Exception):
    pass

def fail(case, step, expected, actual):
    raise Failure(f'{case} step {step}: expected {expected}; actual {actual}')

def near(case, step, label, actual, expected, tolerance):
    if not isinstance(actual, (int, float)) or isinstance(actual, bool) or not math.isfinite(actual) or abs(actual - expected) > tolerance:
        fail(case, step, f'{label} {expected} ± {tolerance}', f'{actual}')

def vec(case, step, label, actual, expected, tolerance):
    if not isinstance(actual, list) or len(actual) != len(expected):
        fail(case, step, f'{label} {expected}', actual)
    for i, value in enumerate(expected):
        near(case, step, f'{label}[{i}]', actual[i], value, tolerance)

def check_report(report, side):
    if not isinstance(report, dict) or report.get('schema') != 1:
        fail(side, 0, 'schema 1', report.get('schema') if isinstance(report, dict) else report)
    near(side, 0, 'fixed_dt', report.get('fixed_dt'), 1 / 60, 1e-8)
    cases = report.get('cases')
    expected = [(k, v) for k, vs in VARIANTS.items() for v in vs]
    if not isinstance(cases, list):
        fail(side, 0, 'cases array', cases)
    actual = [(c.get('id'), c.get('variant')) for c in cases if isinstance(c, dict)]
    if actual != expected:
        fail(side, 0, f'ordered cases {expected}', actual)
    result = {}
    for case in cases:
        key = (case['id'], case['variant'])
        name = side + ' ' + '/'.join(key)
        frames = case.get('frames')
        end = 180 if key[1] in ('disable_running', 'remove_running', 'wake_reverse') else 135 if key[1] in ('separated', 'one_way_drop') else 30 if key[1] in ('pair_blocked', 'sensor') else 20 if key[1] == 'one_way_back' else 120
        if not isinstance(frames, list) or len(frames) != end + 1:
            fail(name, 0, f'frames 0..{end}', len(frames) if isinstance(frames, list) else frames)
        for step, frame in enumerate(frames):
            if not isinstance(frame, dict) or type(frame.get('step')) is not int or frame['step'] != step:
                fail(name, step, f'step {step}', frame)
            actors = frame.get('actors')
            if not isinstance(actors, dict) or set(actors) != {'1', '2'}:
                fail(name, step, 'actor IDs 1 and 2', actors)
            for actor in actors.values():
                if not isinstance(actor, dict):
                    fail(name, step, 'actor object', actor)
                for field in ('position', 'velocity'):
                    value = actor.get(field)
                    if not isinstance(value, list) or len(value) != 2 or any(not isinstance(x, (int, float)) or isinstance(x, bool) or not math.isfinite(x) for x in value):
                        fail(name, step, f'finite {field} XY', value)
            if not isinstance(frame.get('events'), list):
                fail(name, step, 'events array', frame.get('events'))
        result[key] = frames
        check_truth(name, key, frames)
    compare_frames(side + ' SFE-02/positive_multistep', result[('SFE-02', 'positive')], result[('SFE-02', 'positive_multistep')])
    return result

def check_truth(name, key, f):
    ident, variant = key
    def position(step): return f[step]['actors']['2']['position']
    def velocity(step): return f[step]['actors']['2']['velocity']
    def delta(a, b, expected, axes=(0, 1)):
        for axis in axes:
            near(name, b, f'displacement[{axis}] steps {a}..{b}', position(b)[axis] - position(a)[axis], expected[axis], .01)
    def vel(step, expected, axes=(0, 1)):
        for axis in axes: near(name, step, f'velocity[{axis}]', velocity(step)[axis], expected[axis], .03)
    horizontal = {'stationary': 0, 'positive': .6, 'negative': -.6, 'positive_swapped': .6, 'negative_swapped': -.6, 'positive_multistep': .6, 'layer_blocked': 0, 'layer_allowed': .6, 'layer_31_blocked': 0, 'layer_31_allowed': .6, 'disabled': 0, 'one_way_front': .6}
    if variant in horizontal:
        x = horizontal[variant]; delta(90, 120, (x, 0)); vel(120, (2*x, 0))
    if ident == 'SFE-03':
        sign = -1 if variant in ('mirror_x', 'parent_mirror_x') else 1
        d = (sign * .519615242, sign * .3); delta(90, 120, d); vel(120, (2*d[0], 2*d[1]))
    if variant in ('pair_blocked', 'sensor'):
        delta(0, 30, (0, -1.5))
    if variant == 'one_way_back': delta(0, 20, (0, 2))
    if variant in ('disable_running', 'remove_running'):
        delta(150, 180, (0, 0)); vel(180, (0, 0))
    if variant == 'disable_collider':
        delta(90, 120, (0, 0), (0,))
        if position(90)[1] >= -.25: fail(name, 90, 'target below platform bottom -0.25', position(90)[1])
    if variant == 'wake_reverse':
        delta(90, 120, (.6, 0)); delta(150, 180, (-.6, 0))
    if variant == 'separated':
        delta(120, 135, (.3, 0), (0,)); vel(135, (1.2, 0), (0,))
        if not .25 < position(135)[1] < position(120)[1] + 1.5: fail(name, 135, 'above platform and below lifted position', position(135)[1])
    if variant == 'one_way_drop':
        delta(120, 135, (.3, 0), (0,)); vel(135, (1.2, 0), (0,))
        if position(135)[1] >= position(120)[1]: fail(name, 135, 'below pre-drop height', position(135)[1])
    events = [(i, event) for i, frame in enumerate(f) for event in frame['events']]
    if variant in ('pair_blocked', 'one_way_back'): kinds = []
    elif variant == 'sensor': kinds = ['trigger_enter', 'trigger_exit']
    elif variant in ('separated', 'disable_collider', 'one_way_drop'): kinds = ['collision_enter', 'collision_exit']
    else: kinds = ['collision_enter']
    if [e.get('kind') if isinstance(e, dict) else None for _, e in events] != kinds:
        fail(name, events[0][0] if events else 0, f'event sequence {kinds}', events)
    for step, event in events:
        kind = event['kind']
        if (event.get('a'), event.get('b')) != (1, 2): fail(name, step, 'event IDs (1, 2)', (event.get('a'), event.get('b')))
        if kind.startswith('trigger'):
            if event.get('point', 'missing') is not None or event.get('normal', 'missing') is not None: fail(name, step, 'trigger point/normal null', event)
        elif kind == 'collision_exit':
            vec(name, step, 'exit point', event.get('point'), [0, 0], 1e-5); vec(name, step, 'exit normal', event.get('normal'), [0, 0], 1e-5)
            expected_step = 61 if variant == 'disable_collider' else 121
            if step != expected_step: fail(name, step, f'exit step {expected_step}', step)
        else:
            if not 1 <= step <= 60: fail(name, step, 'enter step 1..60', step)
            point = event.get('point'); normal = event.get('normal')
            if not isinstance(point, list) or len(point) != 2 or any(not isinstance(x, (int, float)) or not math.isfinite(x) for x in point): fail(name, step, 'finite collision point', point)
            n = [-.5, math.sqrt(3)/2] if ident == 'SFE-03' else [0, 1]
            if not isinstance(normal, list) or len(normal) != 2 or any(not isinstance(x, (int, float)) or not math.isfinite(x) for x in normal): fail(name, step, 'finite collision normal', normal)
            near(name, step, 'normal length', math.hypot(*normal), 1, 1e-4)
            if sum(a*b for a, b in zip(n, normal)) < math.cos(math.radians(2)): fail(name, step, f'normal within 2 degrees of {n}', normal)

def compare_frames(name, a, b):
    def compare(x, y, path, step):
        if isinstance(x, dict) and isinstance(y, dict):
            if set(x) != set(y): fail(name, step, f'{path} keys {sorted(x)}', sorted(y))
            for k in sorted(x): compare(x[k], y[k], path + '.' + k, step)
        elif isinstance(x, list) and isinstance(y, list):
            if len(x) != len(y): fail(name, step, f'{path} length {len(x)}', len(y))
            for i, (u, v) in enumerate(zip(x, y)): compare(u, v, f'{path}[{i}]', step)
        elif type(x) in (int, float) and type(y) in (int, float): near(name, step, path, y, x, 1e-5)
        elif x != y: fail(name, step, f'{path} {x}', y)
    if len(a) != len(b): fail(name, 0, f'{len(a)} frames', len(b))
    for step, (x, y) in enumerate(zip(a, b)): compare(x, y, 'frame', step)

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--editor', required=True); parser.add_argument('--player', required=True)
    args = parser.parse_args()
    try:
        with open(args.editor, encoding='utf-8-sig') as file: editor = check_report(json.load(file), 'Editor')
        with open(args.player, encoding='utf-8-sig') as file: player = check_report(json.load(file), 'Player')
        for key in editor: compare_frames('/'.join(key), editor[key], player[key])
    except (Failure, OSError, ValueError, TypeError, KeyError) as exc:
        print(f'FAIL: {exc}', file=sys.stderr); return 1
    print(f'PASS: {len(editor)} cases per endpoint, independent truth and per-step comparison'); return 0

if __name__ == '__main__': sys.exit(main())
