#!/usr/bin/env python3
"""Validate the separately authored scenario inventory before an engine build."""
import json
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent
REQUIRED = {'ET-01-main','ET-01-blocked','ET-01-unblocked','ET-02-return','ET-02-outside',
    'ET-03-scroll','ET-03-disable','ET-03-destroy','ET-04',
    *(f'ET-05-{x}' for x in ('slot-deleted','slot-disabled','method-missing','slot-faulted','target-deleted','valid','throw')),
    *(f'ET-06-{x}' for x in ('authoring','saved','cooked','missing','legacy-ron','legacy-binary')),
    *(f'ET-07-{x}' for x in ('focus-loss','pause','freeze','editor-session','player-first-frame')),'ET-08'}
TOKEN = re.compile(r'^(?:[ABCD]\.[EXKGLO]|S[123](?:\.attempt)?)$')

def validate(scenarios, truth):
    fixtures = scenarios['cases']; expected = truth['cases']
    for label, items in [('fixture',fixtures), ('truth',expected)]:
        ids = [item['case'] for item in items]
        if len(ids) != len(set(ids)) or set(ids) != REQUIRED:
            raise ValueError(f'{label} inventory mismatch: missing={sorted(REQUIRED-set(ids))}, extra={sorted(set(ids)-REQUIRED)}')
    for case in fixtures:
        if case['reset'] is not True or not case['steps']:
            raise ValueError(f"missing reset/steps: {case['case']}")
        for i, step in enumerate(case['steps']):
            if step['step'] != i or step['scope'] not in ('editor','shared') or not step['action']:
                raise ValueError(f"invalid step: {case['case']}:{i}")
    for case in expected:
        for token in case['sequence']:
            if not TOKEN.fullmatch(token):
                raise ValueError(f"invalid event token {case['case']}: {token}")
        if not isinstance(case['assertions'],list) or any(not isinstance(x,str) or not x for x in case['assertions']):
            raise ValueError(f"invalid assertions: {case['case']}")
    return len(fixtures), sum(len(c['steps']) for c in fixtures), sum(len(c['sequence']) for c in expected)

def main():
    try:
        data = [json.loads((ROOT / name).read_text(encoding='utf-8')) for name in ('scenarios.json','scenario-truth.json')]
        cases, steps, events = validate(*data)
        print(f'scenario inventory valid: {cases} cases, {steps} steps, {events} ordered expected events')
        return 0
    except (OSError, ValueError, KeyError, TypeError) as error:
        print(f'error: {error}',file=sys.stderr)
        return 1

if __name__ == '__main__':
    sys.exit(main())
