#!/usr/bin/env python3
"""Compare EventTrigger JSONL records against independently authored expectations."""
import argparse
import collections
import json
import pathlib
import sys

import evidence_assertions as assertions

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

def check_symbol_truth(truth, symbols, bindings):
    kinds = {'E': 'PointerEnter', 'X': 'PointerExit', 'K': 'PointerClick',
             'G': 'FocusGained', 'L': 'FocusLost', 'O': 'BuiltInAction'}
    groups = collections.defaultdict(list)
    for row in truth:
        if row['kind'] != 'Cancel' and row['result'] != 'skip':
            groups[(row['case'], row['step'])].append(row)
    for case in symbols['cases']:
        for step in case['steps']:
            key = (case['case'], step['step'])
            expected = []
            for token in step['events']:
                name = token.removesuffix('.attempt')
                binding = bindings[name]
                source, kind = ('A', 'PointerClick') if name.startswith('S') else (name[0], kinds[name[-1]])
                base = {'kind': kind, 'source': source, 'slotId': binding['slotId'], 'method': binding['method']}
                if kind == 'BuiltInAction':
                    base.update(slotId=None, method=None)
                    expected.append(dict(base, result='success', reason=None))
                elif token.endswith('.attempt'):
                    expected.append(dict(base, result='attempt', reason='CallbackFailed'))
                else:
                    expected.extend([dict(base, result='attempt', reason=None), dict(base, result='success', reason=None)])
            fields = ('kind', 'source', 'slotId', 'method', 'result', 'reason')
            actual = [{field: row[field] for field in fields} for row in groups.pop(key, [])]
            if actual != expected: raise ValueError(f'symbolic expectation mismatch at {key}')
    if groups: raise ValueError(f'unexpected truth steps: {list(groups)}')


def check_semantics(events, host=None, cases=None):
    selected = set(cases) if cases is not None else {r['case'] for r in events}
    for case, step, reason, end in [('ET-03-scroll', 4, 'ScrollCapture', 6), ('ET-03-disable', 4, 'ReceiverInvalid', 6),
            ('ET-03-destroy', 4, 'ReceiverInvalid', 6), ('ET-07-focus-loss', 6, 'Host', 11),
            ('ET-07-pause', 6, 'Host', 10), ('ET-07-freeze', 6, 'Host', 10)]:
        if case in selected: assertions.cancelled_press(events, case, step, reason, end)
    skips = {'ET-05-slot-deleted': (2, 1, 'SlotMissing'), 'ET-05-slot-disabled': (2, 1, 'SlotDisabled'),
             'ET-05-method-missing': (2, 1, 'MethodMissing'), 'ET-05-slot-faulted': (2, 1, 'SlotFaulted'),
             'ET-05-target-deleted': (2, 1, 'TargetMissing'), 'ET-06-missing': (3, 0, 'SlotMissing')}
    for case, (slot, row, reason) in skips.items():
        if case not in selected: continue
        actual = [(r['step'], r['slotId'], r['method'], r['reason']) for r in events if r['case'] == case and r['result'] == 'skip']
        expected_steps = (3, 6) if case == 'ET-06-missing' else (3, 5)
        if actual != [(step, slot, 'onPointerClick', reason) for step in expected_steps]:
            raise ValueError(f'{case}: skipped listener identity, count or reason mismatch')
    if 'ET-05-throw' in selected: assertions.later_slot_after_throw(events, 'ET-05-throw', 3, 2, 3)
    if 'ET-08' in selected: assertions.et08_sync(events, 'ET-08', 4, [5, 6])
    if host is not None:
        by_step = {(r['case'], r['step']): r for r in host}
        for case in ('ET-07-pause', 'ET-07-freeze'):
            if case in selected and by_step[(case, 8)]['focused'] != 'A':
                raise ValueError(f'{case}: focus was not preserved after resume')
        if 'ET-07-editor-session' in selected:
            if not by_step[('ET-07-editor-session', 5)]['state'].get('snapshotRestored'):
                raise ValueError('ET-07-editor-session: edit snapshot was not restored')
            if by_step[('ET-07-editor-session', 6)]['capture'] is not None:
                raise ValueError('ET-07-editor-session: capture persisted across Stop')
        if 'ET-08' in selected and any(by_step[('ET-08', step)]['focused'] is not None for step in (4, 5, 6)):
            raise ValueError('ET-08: focus remained after disabling A')
        reasons = {'slot-deleted': 'SlotMissing', 'slot-disabled': 'SlotDisabled', 'method-missing': 'MethodMissing',
                   'slot-faulted': 'SlotFaulted', 'target-deleted': 'TargetMissing'}
        for suffix, reason in reasons.items():
            case = 'ET-05-' + suffix
            if case in selected: assertions.diagnostic_once(host, case, 'A', 'PointerClick', 1, reason)
        if 'ET-06-missing' in selected: assertions.diagnostic_once(host, 'ET-06-missing', 'A', 'PointerClick', 0, 'SlotMissing')


def load_host(path, steps, allowed):
    rows = []
    with open(path, encoding='utf-8') as f:
        for line in f:
            row = json.loads(line)
            key = (row['case'], row['step'])
            if key not in steps or row['case'] not in allowed or not isinstance(row['diagnostics'], list):
                raise ValueError(f'invalid host step {key}')
            rows.append(row)
    keys = [(r['case'], r['step']) for r in rows]
    expected = [key for key in steps if key[0] in allowed]
    if keys != expected: raise ValueError('host report steps missing, duplicated or out of order')
    return rows


def main():
    p = argparse.ArgumentParser()
    p.add_argument('--fixture', default=str(pathlib.Path(__file__).with_name('scenarios.json')))
    p.add_argument('--truth', default=str(pathlib.Path(__file__).with_name('expected-events.json')))
    p.add_argument('--case', help='validate one mapped runtime case')
    p.add_argument('--author', help='ET-06 authoring JSON report')
    p.add_argument('--editor-host', help='Editor host JSONL diagnostics')
    p.add_argument('--player-host', help='Player host JSONL diagnostics')
    p.add_argument('--editor')
    p.add_argument('--player')
    args = p.parse_args()
    try:
        fixture, truth = read_json(args.fixture), read_json(args.truth)
        mapping = read_json(pathlib.Path(__file__).with_name('cook-fixture-map.json'))['cases']
        inventory = {case['case'] for case in fixture['cases']}
        if inventory != set(mapping): raise ValueError('fixture and mapped case inventory differ')
        _, steps = validate_fixture(fixture, truth)
        check_symbol_truth(truth, read_json(pathlib.Path(__file__).with_name('step-symbols.json')), read_json(pathlib.Path(__file__).with_name('cook-fixture-map.json'))['bindings'])
        check_semantics(truth, cases=inventory)
        if args.case and args.case not in inventory: raise ValueError(f'unknown case {args.case}')
        print(f"fixture valid: {len(fixture['cases'])} cases, {len(steps)} steps, {len(truth)} truth records")
        ok = True
        if args.author:
            author = read_json(args.author)
            expected_author = {'case': 'ET-06', 'moveUndo': [1, 3], 'moveRedo': [3, 1], 'deleteUndo': [3, 1],
                               'slotRestored': 3, 'editCallbacks': 0, 'reopenedOrder': [3, 1]}
            if any(author.get(k) != v for k, v in expected_author.items()): raise ValueError('author report mismatch')
            if author.get('originalBinding', {}).get('slotId') != 3 or author.get('replacementSlot', {}).get('slotId') != 46 or author.get('replacementSlot', {}).get('oldBindingStatus') != 'Missing slot':
                raise ValueError('author missing-slot replacement mismatch')
            expected_rebind = {'slotId': 46, 'transactions': 1, 'method': 'onPointerClick', 'beforeStatus': 'Missing slot',
                               'status': 'Available', 'order': [46, 1], 'undoStatus': 'Missing slot', 'undoOrder': [3, 1],
                               'redoStatus': 'Available', 'redoOrder': [46, 1]}
            if author.get('missingSlotRebind') != expected_rebind:
                raise ValueError('author missing-slot rebind mismatch')
            captures = author.get('captures', [])
            if len(captures) != 4 or {(round(frame['contentWidth']), frame['status']) for frame in captures} != {(width, state) for width in (200, 640) for state in ('available', 'missing')}:
                raise ValueError('author Inspector capture inventory mismatch')
            if any(frame.get('focusedMethod') != 'onPointerClick' or not frame.get('focusedPath') or frame.get('focusOverlap') is not False or frame.get('actionsHit') is not True for frame in captures):
                raise ValueError('author Inspector focus or action mismatch')
            print('author report matches')
        actual = {}
        for side in ('editor', 'player'):
            path = getattr(args, side)
            host_path = getattr(args, side + '_host')
            if bool(path) != bool(host_path): raise ValueError(f'{side} event and host reports are both required')
            if not path: continue
            allowed = {case for case in inventory if side in mapping[case]['hosts'] and (not args.case or case == args.case)}
            if args.case and not allowed: raise ValueError(f'{side} does not run {args.case}')
            subset_steps = {key: value for key, value in steps.items() if key[0] in allowed}
            expected = [r for r in truth if r['case'] in allowed]
            rows = load_trace(path, subset_steps, side)
            host = load_host(host_path, subset_steps, allowed)
            check_semantics(rows, host, allowed)
            actual[side] = rows
            ok = compare(expected, rows, side + ' vs truth') and ok
        if len(actual) == 2:
            common = {case for case in inventory if 'editor' in mapping[case]['hosts'] and 'player' in mapping[case]['hosts']}
            editor_shared = [r for r in actual['editor'] if r['case'] in common and steps[(r['case'], r['step'])]['scope'] == 'shared']
            player_shared = [r for r in actual['player'] if r['case'] in common and steps[(r['case'], r['step'])]['scope'] == 'shared']
            ok = compare(editor_shared, player_shared, 'shared editor vs player') and ok
        return 0 if ok else 1
    except (OSError, ValueError, KeyError, TypeError) as e:
        print(f'error: {e}', file=sys.stderr)
        return 2

if __name__ == '__main__':
    sys.exit(main())
