#!/usr/bin/env python3
import copy
import hashlib
import importlib.util
import json
import tempfile
import subprocess
import sys
import unittest
from pathlib import Path

spec = importlib.util.spec_from_file_location('audit', Path(__file__).with_name('verify-canvas-virtual-list.py'))
audit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(audit)

def write(path, value): path.write_text(json.dumps(value), encoding='utf-8')

class Reconciliation(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.base = Path(self.tmp.name)
        self.commit = 'a' * 40
        artifacts = {}
        self.inputs = {}
        truth = audit.read(audit.TRUTH)
        for host in audit.HOSTS:
            binary = self.base / f'me-{host}.exe'
            binary.write_bytes(host.encode())
            sha = hashlib.sha256(host.encode()).hexdigest()
            artifacts['me-' + host] = {'sha256': sha}
            for size in audit.SIZES:
                report = self.base / f'{host}-{size}-report.json'
                probe = self.base / f'{host}-{size}-probe.json'
                identity = {'host': host, 'resolution': size, 'commit': self.commit, 'executable_sha256': sha}
                write(report, dict(identity, frames=copy.deepcopy(truth['frames'])))
                write(probe, dict(identity, report_sha256=audit.digest(report), frame='F19', pixels=truth['pixels'][size], guard_hit='Underlay_GuardBtn', f27_click={'key': 'row_0002', 'index': 0}))
                self.inputs[host, size] = (report, probe)
        self.candidate = self.base / 'candidate.json'
        write(self.candidate, {'source': {'commit': self.commit}, 'profile': 'release', 'build_exit': 0, 'artifacts': artifacts})
    def tearDown(self): self.tmp.cleanup()
    def change(self, fn):
        report, probe = self.inputs['editor', '1280x720']
        data = audit.read(report)
        fn(data['frames'])
        write(report, data)
        evidence = audit.read(probe)
        evidence['report_sha256'] = audit.digest(report)
        write(probe, evidence)
    def verify_failure(self, pattern):
        with self.assertRaisesRegex(ValueError, pattern): audit.reconcile(self.candidate, self.inputs)
        command = [sys.executable, str(Path(audit.__file__)), '--candidate', str(self.candidate)]
        for (host, size), (report, probe) in self.inputs.items():
            command += [f'--{host}-{size}-report', str(report), f'--{host}-{size}-probe', str(probe)]
        result = subprocess.run(command, capture_output=True, text=True)
        self.assertNotEqual(result.returncode, 0)
        self.assertRegex(result.stderr, pattern)
    def test_valid(self): audit.reconcile(self.candidate, self.inputs)
    def test_cli_exit_codes(self):
        command = [sys.executable, str(Path(audit.__file__)), '--candidate', str(self.candidate)]
        for (host, size), (report, probe) in self.inputs.items():
            command += [f'--{host}-{size}-report', str(report), f'--{host}-{size}-probe', str(probe)]
        result = subprocess.run(command, capture_output=True, text=True)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.change(lambda f: f.pop(0))
        result = subprocess.run(command, capture_output=True, text=True)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('frame[0]', result.stderr)
    def test_missing_initial(self):
        self.change(lambda f: f.pop(0)); self.verify_failure('frame\\[0\\]')
    def test_duplicate(self):
        self.change(lambda f: f.insert(1, copy.deepcopy(f[0]))); self.verify_failure('frame\\[1\\]')
    def test_wrong_key(self):
        self.change(lambda f: f[2]['visible_keys'].reverse()); self.verify_failure('F02.visible_keys')
    def test_stale_click(self):
        self.change(lambda f: f[7].update(click_count=2)); self.verify_failure('F07.click_count')
    def test_instance_limit(self):
        self.change(lambda f: f[12].update(total_row_instances=13)); self.verify_failure('F12.total_row_instances')
    def test_pixel(self):
        _, path = self.inputs['player', '1024x768']; probe = audit.read(path); probe['pixels'][0][2][1] = 0; write(path, probe); self.verify_failure('F19.pixels')
    def test_callback(self):
        _, path = self.inputs['player', '1024x768']; probe = audit.read(path); probe['f27_click']['index'] = 2; write(path, probe); self.verify_failure('F27.click')
    def test_tolerance(self):
        self.change(lambda f: f[9].update(normalized_y=.999952)); self.verify_failure('F09.normalized_y')
    def test_report_binding(self):
        report, _ = self.inputs['editor', '1280x720']; report.write_text(report.read_text() + ' ', encoding='utf-8'); self.verify_failure('report.sha256')

if __name__ == '__main__': unittest.main()
