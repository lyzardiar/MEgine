#!/usr/bin/env python3
"""Check each BT2D trace against independent truth, then compare runs.

Pass four directories of production schema 1 JSON, or four normalized sample
files used by the offline oracle tests. Use --upstream-samples for the five
BlendTree production cases when only one capture per host is available.
"""
import argparse
import json
import math
import sys
from pathlib import Path
import animator_blend_tree_2d_oracle as oracle

TOL = 1e-5
NAMES = 'CENWS'
COORDS = [None, [2, 0], [0, 1], [-1, 0], [0, -3]]
DURATIONS = list(oracle.DURATIONS.values())
TRUTH = [
    ([0,0],[1,0,0,0,0],'C',40,.5,1,['C0']),
    ([.5,0],[.5,.5,0,0,0],'C',21,.375,1,[]),
    ([1,1],[0,.5,.5,0,0],'E',12,.5,2,['E2']),
    ([0,1],[0,0,1,0,0],'N',23,.75,3,[]),
    ([-1,1],[0,0,.5,.5,0],'N',42,.875,3,['N4','N0']),
    ([0,-1],[0,0,0,0,1],'S',85,.5,5,[]),
    ([1,-1],[0,.5,0,0,.5],'E',46,.375,2,['E6']),
    ([1,0],[0,1,0,0,0],'E',7,.25,2,[]),
    (['NaN',0],[1,0,0,0,0],'C',42,.5,1,['C2']),
    (['+Inf',1],[0,0,1,0,0],'N',21,.75,3,[]),
]

class Difference(Exception): pass

def check(expected, actual, path, continuous=False):
    if continuous:
        ok = type(actual) in (int, float) and math.isfinite(actual) and abs(expected-actual) <= TOL
    else:
        ok = type(expected) is type(actual) and expected == actual
    if not ok: raise Difference(f'{path}: expected {expected!r}, got {actual!r}')

def require(obj, key, path):
    if not isinstance(obj, dict) or key not in obj: raise Difference(f'{path}: missing {key}')
    return obj[key]

def validate_main(data, ids, host):
    validate_case(data, ids, host, 'weights', main_truth())


def main_truth():
    return [oracle.moving(i, raw, weights, dominant, oracle.pose(x, opacity, frame), events)
            for i, (raw, weights, dominant, x, opacity, frame, events) in enumerate(TRUTH)]


def display_channels(sprite, canvas, slices):
    return {
        'sprite': {'slice': sprite[2], 'opacity': sprite[1], 'frame_guid': slices[str(sprite[2])]['guid']},
        'canvas': {'slice': canvas[2], 'opacity': canvas[1], 'frame_guid': slices[str(canvas[2])]['guid'], 'x': canvas[0]},
    }


def expected_row(step, truth, ids, case='weights'):
    clip_names = {'N': 'N-MissingTracks'} if case == 'missing_tracks' else {}
    children = []
    if truth['tree'] is not None:
        role, names, tick, weights, dominant = truth['tree']
        for name, weight in zip(names, weights, strict=True):
            j = NAMES.index(name)
            children.append({'role': role, 'kind': 'center' if j == 0 else 'direction',
                             'index': None if j == 0 else j - 1, 'coordinate': COORDS[j],
                             'clip_guid': ids['clips'][clip_names.get(name, name)], 'dominant': name == dominant,
                             'raw_tick': float(tick), 'local_tick': float(tick % DURATIONS[j]), 'weight': float(weight)})
    frozen = truth['frozen']
    primary = 'D' if truth['state'] == 'StopClip' else truth['tree'][-1]
    local_tick = truth['tick'] if primary == 'D' else truth['tick'] % oracle.DURATIONS[primary]
    events = []
    for name in truth['events']:
        clip = clip_names.get(name[0], name[0])
        marker = ids['events'][name]
        events.append({'state': 'StopClip' if clip == 'D' else 'Move', 'clip_guid': ids['clips'][clip],
                       'tick': marker['tick'], 'marker_index': ids['clip_events'][clip].index(name),
                       'function': name, 'slot': marker['slot'], 'parameter': marker['parameter']})
    return {
        'step': step, 'state': truth['state'], 'state_time': truth['tick'] / 60,
        'clip_guid': ids['clips'][clip_names.get(primary, primary)], 'local_tick': local_tick,
        'normalized_time': (truth['tick'] % truth['duration']) / truth['duration'],
        'parameter_input': truth['input'],
        'parameter_effective': [0.0 if isinstance(a, str) else oracle.f32(a) for a in truth['input']],
        'children': children, 'channels': display_channels(truth['pose'], truth['canvas'], ids['slices']),
        'events': events,
        'transition': {
            'edge': truth['edge'], 'started': truth['started'], 'completed': truth['completed'],
            'weight': truth['weight'], 'active': truth['active'], 'interrupted': truth['interrupted'],
            'frozen_source': None if frozen is None else display_channels(frozen, frozen, ids['slices']),
        },
    }


CONTINUOUS = {'state_time', 'normalized_time', 'raw_tick', 'local_tick', 'source_tick',
              'target_tick', 'weight', 'opacity', 'x', 'parameter_effective', 'coordinates', 'value', 'progress'}


def against_truth(expected, actual, path, field='', exact=False):
    if isinstance(expected, dict):
        if not isinstance(actual, dict) or exact and expected.keys() != actual.keys():
            raise Difference(f'{path}: expected fields {list(expected)}')
        for key, value in expected.items():
            against_truth(value, require(actual, key, path), path + '.' + key, key,
                          exact or key in ('events', 'parameter_input') and isinstance(value, dict))
    elif isinstance(expected, list):
        if not isinstance(actual, list) or len(expected) != len(actual):
            raise Difference(f'{path}: expected {len(expected)} entries')
        for i, (a, b) in enumerate(zip(expected, actual)):
            against_truth(a, b, f'{path}[{i}]', field, exact)
    elif field == 'parameter_input' and type(expected) in (int, float):
        # An absolute tolerance cannot distinguish input subnormals or signed zero.
        try:
            actual_hex = oracle.f32(actual).hex() if type(actual) in (int, float) else None
        except (OverflowError, ValueError):
            actual_hex = None
        check(oracle.f32(expected).hex(), actual_hex, path)
    else:
        check(expected, actual, path, not exact and field in CONTINUOUS and type(expected) in (int, float))


def validate_case(data, ids, host, case, truth):
    rows = require(data, case, host)
    if not isinstance(rows, list) or len(rows) != len(truth):
        raise Difference(f'{host}.{case}: expected {len(truth)} steps')
    for i, (actual, expected) in enumerate(zip(rows, truth)):
        against_truth(expected_row(i, expected, ids, case), actual, f'{host}.{case}.F{i}')


def validate(data, ids, host):
    validate_main(data, ids, host)
    for case, truth in oracle.variant_cases().items():
        validate_case(data, ids, host, case, truth)
    return data


UPSTREAM_CASES = ('weights', 'partial-radius', 'fractional', 'near-boundary', 'invalid-axes')
NATIVE_SENTINELS = {'Missing': None, 'WrongType': {'bool': True}, '+Inf': 'Infinity', '-Inf': '-Infinity'}


def native_cases():
    variants = oracle.variant_cases()
    cases = dict(zip(UPSTREAM_CASES[:3], (main_truth(), variants['radial_f0'], variants['angle_f0'])))
    boundary = [oracle.INPUTS[name] for name in ('seam_positive', 'seam_negative', 'tie_east', 'tie_north')]
    cases['near-boundary'] = [weighted_step(i, xy, xy, events)
                              for i, (xy, events) in enumerate(zip(boundary, (['E0'], [], ['E2'], [])))]
    raw = ([.5, 1], ['Missing', 1], [.5, 'WrongType'], [.5, '-Inf'])
    effective = ((.5, 1), (0, 1), (.5, 0), (.5, 0))
    cases['invalid-axes'] = [weighted_step(i, inp, xy, events) for i, (inp, xy, events)
                             in enumerate(zip(raw, effective, (['N0'], [], ['C2'], [])))]
    cases.update({'no-center': variants['no_center_zero'], 'two-directions': variants['wide_sector'],
                  'missing-tracks': variants['missing_tracks'] + [
                      oracle.moving(4, [-1, 1], [0, 0, .5, .5, 0], 'N',
                                    oracle.pose(42, .875, 3), ['N4', 'N0'], canvas=oracle.pose(42, 1, 6))],
                  'transition': variants['transition'], 'exit-cutoff': variants['exit_truncation'],
                  'interrupt': variants['interrupt']})
    return cases


def weighted_step(step, raw, effective, events):
    sample = oracle.case(*effective)
    names = 'CENWS'
    offsets = [step % oracle.DURATIONS[name] for name in names]
    x = sample['x'] + sum(weight * offset for weight, offset in zip(sample['weights'], offsets))
    return oracle.moving(step, list(raw), sample['weights'], sample['dominant'],
                         oracle.pose(x, sample['opacity'], sample['slice']), events)


def native_channels(display, ids, frozen=False):
    sprite, canvas = display['sprite'], display['canvas']
    sprite_slot = ids['display_slots']['sprite']['slot']
    image_slot = ids['display_slots']['image']['slot']
    properties = {
        'SpriteFrame': (sprite_slot, {'guid': sprite['frame_guid'], 'slice': sprite['slice']}),
        'SpriteOpacity': (sprite_slot, sprite['opacity']),
        'ImageFrame': (image_slot, {'guid': canvas['frame_guid'], 'slice': canvas['slice']}),
        'ImageOpacity': (image_slot, canvas['opacity']),
        'AnchoredPosition': (image_slot, [canvas['x'], 0]),
    }
    if not frozen:
        properties.update(SpriteRgb=(sprite_slot, [1, 1, 1]), ImageRgb=(image_slot, [1, 1, 1]),
                          ImageFillAmount=(image_slot, 1))
    return properties


def native_blend(clock, edge, state, frozen):
    return None if clock is None else dict(clock, edge=edge, source_state_index=state, source_is_frozen=frozen,
                                           progress=clock['weight'])


def native_row(step, truth, ids, case, sequence):
    row = expected_row(step, truth, ids, case.replace('-', '_'))
    raw = row['parameter_input']
    row['parameter_input'] = [NATIVE_SENTINELS.get(axis, axis) for axis in raw]
    row['parameter_effective'] = [0 if isinstance(axis, str) else oracle.f32(axis) for axis in raw]
    children = row['children']
    row['trees'] = []
    if children:
        role, _, tick, _, _ = truth['tree']
        role = 'target' if role == 'state' else role
        row['trees'].append({'role': role, 'state': 'Move', 'state_time': tick / 60,
                             'parameters': ['MoveX', 'MoveY'], 'parameter_input': row['parameter_input'],
                             'parameter_effective': row['parameter_effective'],
                             'parameter_fallback': [isinstance(axis, str) for axis in raw]})
        for child in children:
            child.update(role=role, state='Move', center=child.pop('kind') == 'center',
                         direction_index=child.pop('index'), coordinates=child.pop('coordinate'))
    else:
        row['parameter_effective'] = None
    for i, event in enumerate(row['events'], sequence + 1):
        event['sequence'] = i
    transition = row['transition']
    edge = {'Move->StopClip': 0, 'StopClip->Move': 1, None: None}[transition['edge']]
    transition['started'] = edge if transition['started'] else None
    transition['completed'] = edge if transition['completed'] else None
    if transition['completed'] is not None:
        transition['weight'] = 1.0
    frozen = transition.pop('frozen_source')
    transition['frozen_channels'] = None if frozen is None else native_channels(frozen, ids, frozen=True)
    transition['active'] = native_blend(transition['active'], edge, edge, frozen is not None)
    transition['interrupted'] = native_blend(transition['interrupted'], 0, 0, False)
    row['channels'] = native_channels(row['channels'], ids)
    return row


def check_native_channels(expected, actual, path):
    if expected is None:
        check(None, actual, path)
        return
    if not isinstance(actual, list) or len(actual) != len(expected):
        raise Difference(f'{path}: expected {len(expected)} channels')
    properties = set()
    for channel in actual:
        prop = require(channel, 'property', path)
        if prop not in expected or prop in properties:
            raise Difference(f'{path}: unexpected or duplicate channel {prop!r}')
        properties.add(prop)
        slot, value = expected[prop]
        against_truth({'slot': slot, 'value': value}, channel, f'{path}.{prop}')


def validate_native(path, ids, host, upstream_only=False):
    cases = native_cases()
    names = UPSTREAM_CASES if upstream_only else tuple(cases)
    reports = {}
    for name in names:
        location = f'{host}.{name}'
        report = load(path / f'{name}.json')
        truth = cases[name]
        count = sum(len(row['events']) for row in truth)
        against_truth({'schema_version': 1, 'case': name,
                       'event_summary': {'dispatched': count, 'slot_commits': count,
                                         'slot_rollbacks': 0, 'skipped': 0, 'warnings': 0}}, report, location)
        rows = require(report, 'steps', location)
        if not isinstance(rows, list) or len(rows) != len(truth):
            raise Difference(f'{location}: expected {len(truth)} steps')
        sequence = 0
        invalid_axes = None
        for step, (actual, expected) in enumerate(zip(rows, truth)):
            where = f'{location}.F{step}'
            row = native_row(step, expected, ids, name, sequence)
            sequence += len(row['events'])
            check_native_channels(row.pop('channels'), require(actual, 'channels', where), where + '.channels')
            transition = require(actual, 'transition', where)
            check_native_channels(row['transition'].pop('frozen_channels'),
                                  require(transition, 'frozen_channels', where), where + '.transition.frozen_channels')
            against_truth(row, actual, where)
            if name == 'near-boundary':
                for index, (child, observed) in enumerate(zip(row['children'], actual['children'])):
                    check(child['weight'] > 0, observed['weight'] > 0, f'{where}.children[{index}].weight support')
            fallback = [axis for axis, value in zip('XY', expected['input']) if isinstance(value, str)]
            invalid_axes = invalid_axes or fallback
            diagnostics = require(actual, 'diagnostics', where)
            if not isinstance(diagnostics, list) or len(diagnostics) != bool(invalid_axes):
                raise Difference(f'{where}.diagnostics: expected {int(bool(invalid_axes))} entries')
            if invalid_axes:
                diagnostic = diagnostics[0]
                against_truth({'state': 'Move', 'kind': 'InvalidRuntimeParameter'}, diagnostic, where + '.diagnostics[0]')
                detail = require(diagnostic, 'detail', where + '.diagnostics[0]')
                if not isinstance(detail, str) or f'invalid runtime axis {invalid_axes[0]};' not in detail:
                    raise Difference(f'{where}.diagnostics[0].detail: expected first invalid axis {invalid_axes[0]}')
        reports[name] = report
    return reports


def compare(a,b,path='root'):
    if isinstance(a,dict):
        if not isinstance(b,dict) or a.keys()!=b.keys(): raise Difference(path+': keys differ')
        for k in a: compare(a[k],b[k],path+'.'+k)
    elif isinstance(a,list):
        if not isinstance(b,list) or len(a)!=len(b): raise Difference(path+': list lengths differ')
        for i,(x,y) in enumerate(zip(a,b)): compare(x,y,f'{path}[{i}]')
    else:
        # Each host already passed independent truth. Compare float values with tolerance,
        # but retain exact event payloads and discrete identities.
        numeric = type(a) in (int,float) and type(b) in (int,float) and '.events' not in path and (type(a) is float or type(b) is float)
        check(a,b,path,numeric)

def load(path):
    return json.loads(Path(path).read_text(encoding='utf-8'),parse_constant=lambda v: (_ for _ in ()).throw(ValueError('invalid JSON constant '+v)))

def validate_identities(ids):
    clip_names = (*NAMES, 'D', 'N-MissingTracks')
    clips = [ids['clips'][name] for name in clip_names]
    if any(not isinstance(guid, str) or not guid for guid in clips) or len(set(clips)) != len(clips):
        raise Difference('fixture clips must have distinct GUIDs')
    for slice_id in range(1, 7):
        guid = ids['slices'][str(slice_id)]['guid']
        if not isinstance(guid, str) or not guid:
            raise Difference(f'invalid texture GUID for slice {slice_id}')
    slot = ids['event_receiver']['slot']
    if type(slot) is not int or slot < 0:
        raise Difference('invalid fixture event receiver slot')
    for clip in clip_names:
        markers = ids['clip_events'][clip]
        if not isinstance(markers, list) or len(set(markers)) != len(markers):
            raise Difference(f'invalid ordered marker list for {clip}')
        for name in markers:
            marker = ids['events'][name]
            if type(marker['slot']) is not int or marker['slot'] != slot or 'parameter' not in marker:
                raise Difference(f'invalid event identity {clip}.{name}')
            check(int(name[1:]), marker['tick'], f'identities.events.{name}.tick')


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('editor'); parser.add_argument('player'); parser.add_argument('--identities',required=True)
    parser.add_argument('--editor-repeat'); parser.add_argument('--player-repeat')
    parser.add_argument('--upstream-samples', action='store_true', help='check the five original production cases without reruns')
    args=parser.parse_args()
    inputs = {'editor': args.editor, 'player': args.player}
    if args.upstream_samples:
        if args.editor_repeat or args.player_repeat:
            parser.error('--upstream-samples takes one native capture per host')
    else:
        if not args.editor_repeat or not args.player_repeat:
            parser.error('full validation requires --editor-repeat and --player-repeat')
        inputs.update(editor_repeat=args.editor_repeat, player_repeat=args.player_repeat)
    try:
        ids=load(args.identities)
        validate_identities(ids)
        paths = {host: Path(path) for host, path in inputs.items()}
        native = all(path.is_dir() for path in paths.values())
        if not native and (args.upstream_samples or any(path.is_dir() for path in paths.values())):
            raise Difference('expected a directory of native traces for every host')
        runs = {host: validate_native(path, ids, host, args.upstream_samples) if native
                else validate(load(path), ids, host) for host, path in paths.items()}
        compare(runs['editor'], runs['player'], 'editor_vs_player')
        if not args.upstream_samples:
            compare(runs['editor'], runs['editor_repeat'], 'editor_vs_editor_repeat')
            compare(runs['player'], runs['player_repeat'], 'player_vs_player_repeat')
            compare(runs['editor_repeat'], runs['player_repeat'], 'editor_repeat_vs_player_repeat')
    except (OSError,ValueError,TypeError,KeyError,OverflowError,Difference) as error:
        print('FAIL:',error,file=sys.stderr); return 1
    if args.upstream_samples:
        steps = sum(len(report['steps']) for report in runs['editor'].values())
        print(f'PASS: {len(UPSTREAM_CASES)} upstream cases, {steps} steps per host match independent truth and each other')
    else:
        print('PASS: all required steps match independent truth on both hosts and in both repeat runs')
    return 0
if __name__=='__main__': sys.exit(main())
