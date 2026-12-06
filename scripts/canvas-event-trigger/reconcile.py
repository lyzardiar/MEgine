#!/usr/bin/env python3
"""Compare EventTrigger JSONL records against independently authored expectations."""
import argparse
import collections
import json
import pathlib
import sys

FIELDS = ('case', 'step', 'order', 'kind', 'source', 'slotId', 'method', 'result', 'reason')
KINDS = {'PointerEnter', 'PointerExit', 'PointerClick', 'FocusGained', 'FocusLost', 'BuiltInAction', 'Cancel'}

def read_json(path):
    with open(path, encoding='utf-8') as f:
        return json.load(f)

def validate_fixture(fixture, truth):
    cases = fixture['cases']
    if len({c['case'] for c in cases}) != len(cases):
        raise ValueError('duplicate case')
    lookup = {c['case']: c for c in cases}
    steps = {}
    for case in cases:
        for i, step in enumerate(case['steps']):
            if step['step'] != i or step['scope'] not in ('shared', 'editor'):
                raise ValueError(f"invalid step or scope: {case['case']}:{i}")
            steps[(case['case'], i)] = step
    previous = None
    orders = collections.Counter()
    for row in truth:
        validate_row(row)
        key = (row['case'], row['step'])
        if key not in steps:
            raise ValueError(f'unknown truth step {key}')
        if row['order'] != orders[key]:
            raise ValueError(f'noncontiguous truth order {key}')
        orders[key] += 1
        position = (list(lookup).index(row['case']), row['step'], row['order'])
        if previous is not None and position <= previous:
            raise ValueError('truth rows out of order')
        previous = position
    return lookup, steps

def validate_row(row):
    if set(row) != set(FIELDS):
        raise ValueError(f'JSONL fields must be exactly {FIELDS}')
    if not isinstance(row['case'], str) or type(row['step']) is not int or type(row['order']) is not int or row['step'] < 0 or row['order'] < 0 or row['kind'] not in KINDS:
        raise ValueError(f'invalid record: {row}')
    if not isinstance(row['source'], str) or not isinstance(row['result'], str):
        raise ValueError('source and result must be strings')
    if row['slotId'] is not None and (type(row['slotId']) is not int or row['slotId'] < 0):
        raise ValueError('slotId must be a nonnegative integer or null')
    if any(row[k] is not None and not isinstance(row[k], str) for k in ('method', 'reason')):
        raise ValueError('method and reason must be strings or null')

def load_trace(path, steps, side):
    rows = []
    with open(path, encoding='utf-8') as f:
        for n, line in enumerate(f, 1):
            try:
                row = json.loads(line)
                validate_row(row)
                key = (row['case'], row['step'])
                if key not in steps or (side == 'player' and steps[key]['scope'] != 'shared'):
                    raise ValueError(f'unknown or unsupported step {key}')
                rows.append(row)
            except (ValueError, KeyError, TypeError) as e:
                raise ValueError(f'{path}:{n}: {e}') from e
    return rows

def compare(expected, actual, label):
    for i in range(max(len(expected), len(actual))):
        e = expected[i] if i < len(expected) else None
        a = actual[i] if i < len(actual) else None
        if e != a:
            print(f'{label}: mismatch at record {i}: expected={e!r} actual={a!r}', file=sys.stderr)
            return False
    print(f'{label}: {len(actual)} ordered records match')
    return True

def main():
    p = argparse.ArgumentParser()
    p.add_argument('--fixture', default=str(pathlib.Path(__file__).with_name('fixture.json')))
    p.add_argument('--truth', default=str(pathlib.Path(__file__).with_name('truth.json')))
    p.add_argument('--editor')
    p.add_argument('--player')
    args = p.parse_args()
    try:
        fixture, truth = read_json(args.fixture), read_json(args.truth)
        if pathlib.Path(args.fixture).resolve() == pathlib.Path(__file__).with_name('fixture.json').resolve():
            inventory = read_json(pathlib.Path(__file__).with_name('scenarios.json'))
            missing = sorted({case['case'] for case in inventory['cases']} - {case['case'] for case in fixture['cases']})
            if missing:
                raise ValueError(f'default fixture incomplete: {len(missing)} required cases missing')
        _, steps = validate_fixture(fixture, truth)
        print(f"fixture valid: {len(fixture['cases'])} cases, {len(steps)} steps, {len(truth)} truth records")
        ok = True
        editor = player = None
        if args.editor:
            editor = load_trace(args.editor, steps, 'editor')
            ok = compare(truth, editor, 'editor vs truth') and ok
        if args.player:
            player = load_trace(args.player, steps, 'player')
            shared = [r for r in truth if steps[(r['case'], r['step'])]['scope'] == 'shared']
            ok = compare(shared, player, 'player vs truth') and ok
        if editor is not None and player is not None:
            shared_editor = [r for r in editor if steps[(r['case'], r['step'])]['scope'] == 'shared']
            ok = compare(shared_editor, player, 'shared editor vs player') and ok
        return 0 if ok else 1
    except (OSError, ValueError, KeyError, TypeError) as e:
        print(f'error: {e}', file=sys.stderr)
        return 2

if __name__ == '__main__':
    sys.exit(main())
