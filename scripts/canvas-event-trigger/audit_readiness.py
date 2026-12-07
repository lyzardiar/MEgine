#!/usr/bin/env python3
"""Report EventTrigger fixture readiness without treating inventory as runtime evidence."""
import json
import pathlib
import sys

from host_input import convert
from validate_scenarios import validate

ROOT = pathlib.Path(__file__).resolve().parent


def main():
    scenarios = json.loads((ROOT / 'scenarios.json').read_text(encoding='utf-8'))
    expected = json.loads((ROOT / 'scenario-truth.json').read_text(encoding='utf-8'))
    count, steps, events = validate(scenarios, expected)
    print(f'inventory: {count} cases, {steps} steps, {events} symbolic events')
    mapping = json.loads((ROOT / 'cook-fixture-map.json').read_text(encoding='utf-8'))
    project = ROOT.parents[1] / mapping['project']
    failures = []
    ids = {case['case'] for case in scenarios['cases']}
    if set(mapping['cases']) != ids:
        failures.append(('mapping', 'case inventory mismatch'))
    for case in scenarios['cases']:
        case_id = case['case']
        entry = mapping['cases'].get(case_id, {})
        try:
            hosts = entry['hosts']
            if hosts == ['author']:
                if not mapping['entries'].get('author') or not entry.get('generates'):
                    raise ValueError('author entry or outputs missing')
            else:
                convert(scenarios, case_id, 'BMask')
            scene = entry['scene']
            if entry.get('generated'):
                if entry['generated'] not in mapping['generated']:
                    raise ValueError('unknown generated scene')
            elif not (project / scene).is_file():
                raise ValueError(f'source scene missing: {scene}')
        except (ValueError, KeyError) as error:
            failures.append((case_id, str(error)))
    print(f'entry mapping: {count - len(failures)}/{count} cases; source presence is not a load or runtime test')
    for case, error in failures:
        print(f'  {case}: {error}')
    fixture = json.loads((ROOT / 'fixture.json').read_text(encoding='utf-8'))
    missing = {c['case'] for c in scenarios['cases']} - {c['case'] for c in fixture['cases']}
    print(f'default JSONL truth: {len(missing)} inventory cases missing')
    return 1 if failures or missing else 0


if __name__ == '__main__':
    sys.exit(main())
