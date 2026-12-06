#!/usr/bin/env python3
"""Report EventTrigger fixture readiness without treating inventory as runtime evidence."""
import json
import pathlib
import sys

from export_bridge_replay import convert
from validate_scenarios import validate

ROOT = pathlib.Path(__file__).resolve().parent


def main():
    scenarios = json.loads((ROOT / 'scenarios.json').read_text(encoding='utf-8'))
    expected = json.loads((ROOT / 'scenario-truth.json').read_text(encoding='utf-8'))
    count, steps, events = validate(scenarios, expected)
    print(f'inventory: {count} cases, {steps} steps, {events} symbolic events')
    failures = []
    for case in scenarios['cases']:
        try:
            convert(case, scenarios['scene']['points'])
        except ValueError as error:
            failures.append((case['case'], str(error)))
    print(f'bridge conversion: {count - len(failures)}/{count} cases; conversion does not validate scene setup')
    for case, error in failures:
        print(f'  {case}: {error}')
    fixture = json.loads((ROOT / 'fixture.json').read_text(encoding='utf-8'))
    missing = {c['case'] for c in scenarios['cases']} - {c['case'] for c in fixture['cases']}
    print(f'default JSONL truth: {len(missing)} inventory cases missing')
    return 1 if failures or missing else 0


if __name__ == '__main__':
    sys.exit(main())
