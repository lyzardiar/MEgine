#!/usr/bin/env python3
"""Check each normalized BT2D trace against independent truth, then compare runs.

Inputs are JSON objects with one ordered row array per case. Each
child has role, kind (center/direction), index (null for center), coordinate,
clip_guid, raw_tick, local_tick, weight and dominant. Use the fixture's
animator-blend-tree-2d-directional-identities.json for Clip, slice texture and
event marker identities. Active/interrupted edges carry sample clocks. A frozen pose contains
both display slots. This normalized interface awaits a production adapter.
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
    truth = [oracle.moving(i, raw, weights, dominant, oracle.pose(x, opacity, frame), events)
             for i, (raw, weights, dominant, x, opacity, frame, events) in enumerate(TRUTH)]
    validate_case(data, ids, host, 'weights', truth)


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
              'target_tick', 'weight', 'opacity', 'x', 'parameter_effective'}


def against_truth(expected, actual, path, field='', exact=False):
    if isinstance(expected, dict):
        if not isinstance(actual, dict) or exact and expected.keys() != actual.keys():
            raise Difference(f'{path}: expected fields {list(expected)}')
        for key, value in expected.items():
            against_truth(value, require(actual, key, path), path + '.' + key, key, exact or key == 'events')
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
    parser.add_argument('--editor-repeat',required=True); parser.add_argument('--player-repeat',required=True)
    args=parser.parse_args()
    try:
        ids=load(args.identities)
        validate_identities(ids)
        editor = validate(load(args.editor), ids, 'editor')
        player = validate(load(args.player), ids, 'player')
        editor_repeat = validate(load(args.editor_repeat), ids, 'editor_repeat')
        player_repeat = validate(load(args.player_repeat), ids, 'player_repeat')
        compare(editor, player, 'editor_vs_player')
        compare(editor, editor_repeat, 'editor_vs_editor_repeat')
        compare(player, player_repeat, 'player_vs_player_repeat')
        compare(editor_repeat, player_repeat, 'editor_repeat_vs_player_repeat')
    except (OSError,ValueError,TypeError,KeyError,OverflowError,Difference) as error:
        print('FAIL:',error,file=sys.stderr); return 1
    print('PASS: all required steps match independent truth on both hosts and in both repeat runs'); return 0
if __name__=='__main__': sys.exit(main())
