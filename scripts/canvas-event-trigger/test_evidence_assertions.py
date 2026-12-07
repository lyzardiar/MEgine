import copy
import importlib.util
import unittest
from pathlib import Path

spec = importlib.util.spec_from_file_location('evidence', Path(__file__).with_name('evidence_assertions.py'))
a = importlib.util.module_from_spec(spec); spec.loader.exec_module(a)

def event(step, kind, source='A', result='success', reason=None, slot=None):
    return {'case':'case', 'step':step, 'order':0, 'kind':kind, 'source':source, 'slotId':slot, 'method':None, 'result':result, 'reason':reason}

class EvidenceTest(unittest.TestCase):
    def test_cancel_reason_and_late_click(self):
        rows = [event(2,'Cancel',reason='Host')]
        a.cancelled_press(rows,'case',2,'Host',5)
        with self.assertRaises(ValueError): a.cancelled_press(rows,'case',2,'ViewUnavailable',5)
        with self.assertRaises(ValueError): a.cancelled_press(rows+[event(3,'PointerClick')],'case',2,'Host',5)

    def test_diagnostic_dedup(self):
        d = {'source':'A','kind':'PointerClick','row':1,'reason':'SlotDisabled'}
        host = [{'case':'case','diagnostics':[d]}]
        a.diagnostic_once(host,'case','A','PointerClick',1,'SlotDisabled')
        with self.assertRaises(ValueError): a.diagnostic_once(host+copy.deepcopy(host),'case','A','PointerClick',1,'SlotDisabled')

    def test_throw_and_following_slot(self):
        rows=[event(4,'PointerClick',result='attempt',reason='CallbackFailed',slot=2),event(4,'PointerClick',slot=3)]
        a.later_slot_after_throw(rows,'case',4,2,3)
        with self.assertRaises(ValueError): a.later_slot_after_throw(rows[:1],'case',4,2,3)

    def test_et08_sync(self):
        rows=[event(4,'PointerExit'),event(4,'PointerEnter','B'),event(4,'FocusLost')]
        a.et08_sync(rows,'case',4,[5,6])
        with self.assertRaises(ValueError): a.et08_sync(rows+[event(5,'PointerEnter','B')],'case',4,[5,6])
        with self.assertRaises(ValueError): a.et08_sync([rows[1],rows[0],rows[2]],'case',4,[5,6])

if __name__ == '__main__': unittest.main()
