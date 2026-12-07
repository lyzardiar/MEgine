#!/usr/bin/env python3
"""Report EventTrigger fixture readiness without treating inventory as runtime evidence."""
import json
import pathlib
import sys

from host_input import convert
from validate_scenarios import validate, validate_step_symbols
from reconcile import validate_fixture, check_semantics, check_symbol_truth

ROOT = pathlib.Path(__file__).resolve().parent


def main():
    scenarios = json.loads((ROOT / 'scenarios.json').read_text(encoding='utf-8'))
    expected = json.loads((ROOT / 'scenario-truth.json').read_text(encoding='utf-8'))
    count, steps, events = validate(scenarios, expected)
    validate_step_symbols(scenarios, expected, json.loads((ROOT / 'step-symbols.json').read_text(encoding='utf-8')))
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
            else:
                if not (project / scene).is_file(): raise ValueError(f'source scene missing: {scene}')
                if not (project / (scene + '.meta')).is_file(): raise ValueError(f'scene metadata missing: {scene}.meta')
        except (ValueError, KeyError) as error:
            failures.append((case_id, str(error)))
    for script in (project / 'assets' / 'scripts').glob('*.js'):
        if not script.with_name(script.name + '.meta').is_file(): failures.append((script.name, 'script metadata missing'))
    print(f'entry mapping: {count - len(failures)}/{count} cases; source presence is not a load or runtime test')
    for case, error in failures:
        print(f'  {case}: {error}')
    fixture = scenarios
    truth = json.loads((ROOT / 'expected-events.json').read_text(encoding='utf-8'))
    validate_fixture(fixture, truth)
    check_symbol_truth(truth, json.loads((ROOT / 'step-symbols.json').read_text(encoding='utf-8')), mapping['bindings'])
    check_semantics(truth, cases=ids)
    missing = {c['case'] for c in scenarios['cases']} - {c['case'] for c in fixture['cases']}
    print(f'default JSONL truth: {len(missing)} inventory cases missing')
    return 1 if failures or missing else 0


if __name__ == '__main__':
    sys.exit(main())
