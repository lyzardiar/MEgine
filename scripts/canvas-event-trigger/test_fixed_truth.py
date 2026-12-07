import copy
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

import reconcile as r

ROOT = Path(__file__).resolve().parent

class FixedTruthTests(unittest.TestCase):
    def setUp(self):
        self.fixture = r.read_json(ROOT / 'scenarios.json')
        self.truth = r.read_json(ROOT / 'expected-events.json')
        self.symbols = r.read_json(ROOT / 'step-symbols.json')
        self.bindings = r.read_json(ROOT / 'cook-fixture-map.json')['bindings']
        _, self.steps = r.validate_fixture(self.fixture, self.truth)

    def test_inventory_symbol_mapping_and_zero_steps(self):
        self.assertEqual(len(self.fixture['cases']), 28)
        r.check_symbol_truth(self.truth, self.symbols, self.bindings)
        r.check_semantics(self.truth, cases={c['case'] for c in self.fixture['cases']})
        bad = copy.deepcopy(self.truth)
        bad.pop(next(i for i, x in enumerate(bad) if x['case'] == 'ET-01-main'))
        with self.assertRaises(ValueError): r.check_symbol_truth(bad, self.symbols, self.bindings)

    def test_formal_truth_mutations(self):
        import contextlib
        import io
        rows = [x for x in self.truth if x['case'] == 'ET-08']
        mutations = []
        bad = copy.deepcopy(rows); bad.pop(1); mutations.append(bad)
        bad = copy.deepcopy(rows); bad.insert(1, bad[1].copy()); mutations.append(bad)
        bad = copy.deepcopy(rows); bad[0], bad[1] = bad[1], bad[0]; mutations.append(bad)
        bad = copy.deepcopy(rows); bad[0]['result'] = 'skip'; mutations.append(bad)
        bad = copy.deepcopy(rows); bad[0]['slotId'] = 999; mutations.append(bad)
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            for bad in mutations: self.assertFalse(r.compare(rows, bad, 'mutation'))
        cancelled = copy.deepcopy(self.truth)
        row = next(x for x in cancelled if x['case'] == 'ET-03-disable' and x['kind'] == 'Cancel')
        row['reason'] = 'Host'
        with self.assertRaises(ValueError): r.check_semantics(cancelled)
        cancelled = copy.deepcopy(self.truth)
        click = next(x for x in cancelled if x['case'] == 'ET-08' and x['kind'] == 'PointerClick' and x['result'] == 'success')
        cancelled.append(dict(click, case='ET-03-disable', step=5))
        with self.assertRaises(ValueError): r.check_semantics(cancelled)
        throwing = [x for x in self.truth if not (x['case'] == 'ET-05-throw' and x['slotId'] == 3)]
        with self.assertRaises(ValueError): r.check_semantics(throwing)

    def test_real_case_cli_and_diagnostic_dedup(self):
        case = 'ET-05-slot-disabled'
        events = [x for x in self.truth if x['case'] == case]
        diag = {'source': 'A', 'kind': 'PointerClick', 'row': 1, 'reason': 'SlotDisabled'}
        host = [dict(case=case, step=i, diagnostics=[diag] if i == 3 else []) for i in range(6)]
        with tempfile.TemporaryDirectory() as tmp:
            e, h = Path(tmp)/'events.jsonl', Path(tmp)/'host.jsonl'
            e.write_text(''.join(json.dumps(x)+'\n' for x in events), encoding='utf8')
            def run(rows):
                h.write_text(''.join(json.dumps(x)+'\n' for x in rows), encoding='utf8')
                return subprocess.run([sys.executable, str(ROOT/'reconcile.py'), '--case', case, '--editor', str(e), '--editor-host', str(h)], capture_output=True, text=True).returncode
            self.assertEqual(run(host), 0)
            bad = copy.deepcopy(host); bad[5]['diagnostics'].append(diag)
            self.assertNotEqual(run(bad), 0)
            self.assertNotEqual(run(host[:-1]), 0)

if __name__ == '__main__': unittest.main()
