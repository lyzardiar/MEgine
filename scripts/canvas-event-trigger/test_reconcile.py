import copy
import importlib.util
import json
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location('reconcile', HERE / 'reconcile.py')
r = importlib.util.module_from_spec(spec)
spec.loader.exec_module(r)

class ReconcileTests(unittest.TestCase):
    def setUp(self):
        self.fixture = r.read_json(HERE / 'fixture.json')
        self.truth = r.read_json(HERE / 'truth.json')
        _, self.steps = r.validate_fixture(self.fixture, self.truth)

    def test_mutations_rejected(self):
        mutations = []
        missing = copy.deepcopy(self.truth); missing.pop(2); mutations.append(missing)
        duplicate = copy.deepcopy(self.truth); duplicate.insert(2, duplicate[2]); mutations.append(duplicate)
        swapped = copy.deepcopy(self.truth); swapped[1], swapped[2] = swapped[2], swapped[1]; mutations.append(swapped)
        bad_result = copy.deepcopy(self.truth); bad_result[2]['result'] = 'skip'; mutations.append(bad_result)
        cancelled_click = copy.deepcopy(self.truth); click = next(r for r in self.truth if r['kind'] == 'PointerClick' and r['result'] == 'success'); cancelled_click.append(dict(click, step=12, order=0)); mutations.append(cancelled_click)
        self.assertTrue(r.compare(self.truth, self.truth, 'baseline'))
        for rows in mutations:
            self.assertFalse(r.compare(self.truth, rows, 'mutation'))

    def test_editor_scope_rejected_by_player(self):
        fixture = copy.deepcopy(self.fixture)
        fixture['cases'][0]['steps'][0]['scope'] = 'editor'
        _, steps = r.validate_fixture(fixture, self.truth)
        row = dict(self.truth[0], step=0)
        with tempfile.TemporaryDirectory() as d:
            path = Path(d) / 'trace.jsonl'
            path.write_text(json.dumps(row) + '\n', encoding='utf-8')
            self.assertEqual(r.load_trace(path, steps, 'editor'), [row])
            with self.assertRaises(ValueError):
                r.load_trace(path, steps, 'player')

if __name__ == '__main__':
    unittest.main()
