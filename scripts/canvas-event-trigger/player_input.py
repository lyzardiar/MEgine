#!/usr/bin/env python3
"""Convert a completely supported scenario to the existing Player RON input format."""
import argparse
import json
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent

def render(case, points):
    output = []
    for step in case['steps']:
        action = step['action']
        match = re.fullmatch(r'(Move|Down|Up)\(([^)]+)\)', action)
        if match:
            name, point = match.groups()
            if point in points:
                x, y = points[point]
            elif re.fullmatch(r'-?\d+,-?\d+', point):
                x, y = map(int, point.split(','))
            else:
                raise ValueError(f'unsupported point at step {step["step"]}: {point}')
            output.append(f'{dict(Move="Move", Down="Press", Up="Release")[name]}({x}.0,{y}.0)')
        elif action in {'EnterDown', 'EnterUp', 'Tab', 'Focused(false)', 'Focused(true)'}:
            output.append({'EnterDown':'KeyDown(Enter)', 'EnterUp':'KeyUp(Enter)', 'Tab':'Key(Tab)', 'Focused(false)':'FocusLost', 'Focused(true)':'FocusGained'}[action])
        else:
            raise ValueError(f'unsupported action at step {step["step"]}: {action}')
    return '[\n    ' + ',\n    '.join(output) + ',\n]\n'

def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('case')
    args = parser.parse_args()
    fixture = json.loads((ROOT / 'scenarios.json').read_text(encoding='utf-8'))
    case = next((c for c in fixture['cases'] if c['case'] == args.case), None)
    if case is None:
        print(f'unknown case: {args.case}', file=sys.stderr); return 2
    try:
        sys.stdout.write(render(case, fixture['scene']['points']))
        return 0
    except ValueError as error:
        print(error, file=sys.stderr); return 2

if __name__ == '__main__':
    sys.exit(main())
