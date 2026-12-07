#!/usr/bin/env python3
"""Convert supported QA scenario actions into the in-progress EventTrigger replay schema."""
import argparse
import json
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent


def convert(case, points):
    steps = []
    for step in case['steps']:
        action = step['action']
        match = re.fullmatch(r'(Move|Down|Up)\(([^)]+)\)', action)
        if match:
            operation, label = match.groups()
            if label in points:
                position = points[label]
            elif re.fullmatch(r'-?\d+,-?\d+', label):
                position = [int(x) for x in label.split(',')]
            else:
                raise ValueError(f'unsupported point at step {step["step"]}: {label}')
            steps.append({'action': operation.lower(), 'position': position})
        elif action in ('EnterDown', 'EnterUp', 'Tab'):
            if action == 'Tab':
                # The existing replay bridge accepts key edges; a complete Tab press takes two steps.
                raise ValueError(f'Tab requires explicit down/up steps: {step["step"]}')
            steps.append({'action': 'key', 'key': 'Enter', 'down': action == 'EnterDown'})
        elif action in ('Focused(true)', 'Focused(false)'):
            steps.append({'action': 'focused', 'focused': action == 'Focused(true)'})
        elif action in ('Pause', 'Freeze', 'Resume', 'Sync'):
            steps.append({'action': action.lower()})
        elif action == 'Disable(A)+SetBClipLeft(80)+Sync':
            steps.append({'action': 'layout', 'edits': [
                {'edit': 'active', 'entity': 'A', 'active': False},
                {'edit': 'mask_left', 'entity': 'BMask', 'padding': 0.0}]})
        elif action == 'Disable(A)+Sync':
            steps.append({'action': 'layout', 'edits': [{'edit': 'active', 'entity': 'A', 'active': False}]})
        elif action == 'Destroy(A)+Sync':
            steps.append({'action': 'layout', 'edits': [{'edit': 'despawn', 'entity': 'A'}]})
        else:
            raise ValueError(f'unsupported action at step {step["step"]}: {action}')
    return {'case': case['case'], 'start_in_play': True, 'steps': steps}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('case')
    args = parser.parse_args()
    data = json.loads((ROOT / 'scenarios.json').read_text(encoding='utf-8'))
    case = next((x for x in data['cases'] if x['case'] == args.case), None)
    if case is None:
        print(f'unknown case: {args.case}', file=sys.stderr)
        return 2
    try:
        print(json.dumps(convert(case, data['scene']['points']), indent=2))
        return 0
    except ValueError as error:
        print(error, file=sys.stderr)
        return 2


if __name__ == '__main__':
    sys.exit(main())
