import copy
import importlib.util
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

SCRIPT = Path(__file__).with_name('verify-particles-3d-audit.py')
spec = importlib.util.spec_from_file_location('audit', SCRIPT)
audit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(audit)


def example():
    frames = []
    for frame, counts in enumerate([(0,0,0,0,0),(2,2,0,0,2),(3,2,0,1,2),(4,2,0,2,2),(5,3,2,2,1),(5,3,2,2,1),(5,3,2,2,1),(5,3,3,2,0)]):
        frames.append(dict(frame=frame, invalid=0, **dict(zip(audit.KEYS, counts))))
    host = dict(frames=frames, birth_sequences=[0,1,4], loop_first_birth_frame=4)
    base = dict(adapter='synthetic', scene='scene', frame=7, width=1, height=1, format='RGBA8', config={'msaa':1}, commit='baseline', particle_2d_counts=[2], particle_2d_order=[1,2], draw_events=['opaque', 'particle_2d'], rgba_file='baseline.rgba')
    candidate = dict(base, commit='candidate', rgba_file='candidate.rgba')
    probes = [dict(mode=mode, source=[1,0,0,0.5], destination=[0,0.5,0,1], editor=out, player=out[:]) for mode, out in [('alpha',[128,64,0,255]), ('additive',[128,128,0,255])]]
    return {'p3d01':dict(seed=7, fixed_dt=1/60, editor=host, player=copy.deepcopy(host)), 'p3d03':dict(probes=probes), 'p3d06':dict(baseline=base, candidate=candidate)}


class AuditTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.root = Path(self.temp.name)
        (self.root/'baseline.rgba').write_bytes(bytes([0,1,2,255]))
        (self.root/'candidate.rgba').write_bytes(bytes([0,1,2,255]))
        self.data = example()

    def tearDown(self): self.temp.cleanup()
    def test_pass_and_cli(self):
        audit.verify(self.data, self.root)
        report = self.root/'report.json'
        report.write_text(json.dumps(self.data), encoding='utf-8')
        self.assertEqual(subprocess.run([sys.executable, str(SCRIPT), str(report)], capture_output=True).returncode, 0)
    def test_bad_counter(self):
        self.data['p3d01']['editor']['frames'][3]['requested'] += 1
        with self.assertRaises(ValueError): audit.verify(self.data, self.root)
    def test_bad_blend(self):
        self.data['p3d03']['probes'][1]['player'][1] = 64
        with self.assertRaises(ValueError): audit.verify(self.data, self.root)
    def test_pixel_diff(self):
        (self.root/'candidate.rgba').write_bytes(bytes([0,1,3,255]))
        with self.assertRaises(ValueError): audit.verify(self.data, self.root)
    def test_missing_and_mismatch(self):
        del self.data['p3d03']['probes'][0]
        with self.assertRaises(ValueError): audit.verify(self.data, self.root)
        self.data = example()
        self.data['p3d06']['candidate']['adapter'] = 'other'
        with self.assertRaises(ValueError): audit.verify(self.data, self.root)


if __name__ == '__main__': unittest.main()
