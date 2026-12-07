import importlib.util
import json
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location('export_bridge_replay', ROOT / 'export_bridge_replay.py')
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)
host_spec = importlib.util.spec_from_file_location('host_input', ROOT / 'host_input.py')
host = importlib.util.module_from_spec(host_spec)
host_spec.loader.exec_module(host)

class BridgeReplayTest(unittest.TestCase):
    def setUp(self):
        data = json.loads((ROOT / 'scenarios.json').read_text(encoding='utf-8'))
        self.data = data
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

    def test_host_entry_points_and_atomic_layout(self):
        et04 = host.convert(self.data, 'ET-04', 'BMask')
        self.assertIn({'action': 'key', 'key': 'Tab', 'down': True}, et04['steps'])
        editor = host.convert(self.data, 'ET-07-editor-session', 'BMask')
        self.assertFalse(editor['start_in_play'])
        self.assertEqual(sum(s['action'] == 'play' for s in editor['steps']), 2)
        player = host.convert(self.data, 'ET-07-player-first-frame', 'BMask')
        self.assertFalse(player['start_in_play'])
        self.assertEqual(player['steps'][0], {'action': 'play'})
        et08 = host.convert(self.data, 'ET-08', 'BMask')
        self.assertEqual(et08['steps'][4], {'action': 'layout', 'edits': [
            {'edit': 'active', 'entity': 'A', 'active': False},
            {'edit': 'mask_left', 'entity': 'BMask', 'padding': 0}]})
        self.assertEqual(et08['steps'][5:], [{'action': 'sync'}, {'action': 'sync'}])

    def test_host_rejects_unknown_input_and_missing_mask(self):
        with self.assertRaises(ValueError):
            host.translate('FakeInput', self.points, 'BMask')
        with self.assertRaises(ValueError):
            host.convert(self.data, 'ET-08', None)

if __name__ == '__main__': unittest.main()
