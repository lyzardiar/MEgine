import copy
import importlib.util
import json
import unittest
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parent

def load(name):
    spec = importlib.util.spec_from_file_location(name, ROOT / (name + '.py'))
    module = importlib.util.module_from_spec(spec); spec.loader.exec_module(module)
    return module

v = load('validate_scenarios'); converter = load('player_input')

class ScenarioTests(unittest.TestCase):
    def setUp(self):
        self.fixture = json.loads((ROOT/'scenarios.json').read_text(encoding='utf-8'))
        self.truth = json.loads((ROOT/'scenario-truth.json').read_text(encoding='utf-8'))

    def test_inventory_and_counts(self):
        self.assertEqual(v.validate(self.fixture, self.truth)[0], 28)
        for case in self.truth['cases']:
            self.assertEqual(case['counts'], dict(Counter(case['sequence'])))
            self.assertEqual(case['unlistedCallbackCount'], 0)
        bad = copy.deepcopy(self.truth); bad['cases'].pop()
        with self.assertRaises(ValueError): v.validate(self.fixture, bad)
        bad = copy.deepcopy(self.fixture); bad['cases'][0]['steps'][0]['scope'] = 'unknown'
        with self.assertRaises(ValueError): v.validate(bad, self.truth)

    def test_player_conversion_rejects_unrepresentable_actions(self):
        cases = {c['case']: c for c in self.fixture['cases']}
        result = converter.render(cases['ET-01-main'], self.fixture['scene']['points'])
        self.assertIn('Move(90.0,40.0)', result)
        self.assertEqual(result.count('Press('), 4)
        with self.assertRaises(ValueError): converter.render(cases['ET-08'], self.fixture['scene']['points'])

    def test_step_symbols_inventory_and_zero_steps(self):
        symbols = json.loads((ROOT/'step-symbols.json').read_text(encoding='utf-8'))
        v.validate_step_symbols(self.fixture, self.truth, symbols)
        first = symbols['cases'][0]
        kinds = {'PointerEnter': 'E', 'PointerExit': 'X', 'PointerClick': 'K', 'FocusGained': 'G', 'FocusLost': 'L'}
        sample = json.loads((ROOT/'truth.json').read_text(encoding='utf-8'))
        events = [(row['step'], row['source'] + '.' + kinds[row['kind']]) for row in sample if row['result'] == 'success']
        self.assertEqual(events, [(step['step'], token) for step in first['steps'] for token in step['events']])
        et08 = next(case for case in symbols['cases'] if case['case'] == 'ET-08')
        self.assertEqual(et08['steps'][4]['events'], ['A.X', 'B.E', 'A.L'])
        self.assertEqual([step['events'] for step in et08['steps'][5:]], [[], []])
        bad = copy.deepcopy(symbols)
        bad['cases'][0]['steps'][0]['events'].append('A.K')
        with self.assertRaises(ValueError): v.validate_step_symbols(self.fixture, self.truth, bad)
        bad = copy.deepcopy(symbols)
        bad['cases'][0]['steps'].pop()
        with self.assertRaises(ValueError): v.validate_step_symbols(self.fixture, self.truth, bad)

if __name__ == '__main__': unittest.main()
