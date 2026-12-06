import importlib.util
import json
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location('export_bridge_replay', ROOT / 'export_bridge_replay.py')
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)

class BridgeReplayTest(unittest.TestCase):
    def setUp(self):
        data = json.loads((ROOT / 'scenarios.json').read_text(encoding='utf-8'))
        self.cases = {c['case']: c for c in data['cases']}
        self.points = data['scene']['points']

    def test_et08_atomic_layout_and_later_sync(self):
        result = module.convert(self.cases['ET-08'], self.points)
        self.assertTrue(result['start_in_play'])
        self.assertEqual(result['steps'][4], {'action': 'layout', 'edits': [
            {'edit': 'active', 'entity': 'A', 'active': False},
            {'edit': 'mask_left', 'entity': 'BMask', 'padding': 0.0}]})
        self.assertEqual(result['steps'][5:], [{'action': 'sync'}, {'action': 'sync'}])

    def test_unknown_input_rejected(self):
        case = {'case': 'bad', 'steps': [{'step': 0, 'action': 'FakeInput'}]}
        with self.assertRaises(ValueError):
            module.convert(case, self.points)

if __name__ == '__main__': unittest.main()
