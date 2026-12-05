#!/usr/bin/env python3
"""Mutation tests for the BT2D main-sequence reconciler."""
import copy
import importlib.util
import unittest
from pathlib import Path

spec=importlib.util.spec_from_file_location('bt2d',Path(__file__).with_name('verify-animator-blend-tree-2d.py'))
m=importlib.util.module_from_spec(spec); spec.loader.exec_module(m)

def sample():
    ids={'clips':{n:'clip-'+n for n in m.NAMES},'frame_guid':'frame',
         'events':{n:{'slot':1,'parameter':None} for n in ('C0','C2','E2','E6','N4','N0')}}
    rows=[]
    for i,(p,weights,dominant,x,opacity,frame,events) in enumerate(m.TRUTH):
        children=[{'role':'state','kind':'center' if j==0 else 'direction','index':None if j==0 else j-1,
                   'coordinate':m.COORDS[j],'clip_guid':ids['clips'][n], 'raw_tick':i,'local_tick':i%m.DURATIONS[j],
                   'weight':weights[j], 'dominant':n==dominant} for j,n in enumerate(m.NAMES)]
        channels={'sprite':{'slice':frame,'frame_guid':'frame','opacity':opacity},
                  'canvas':{'slice':frame,'frame_guid':'frame','opacity':opacity,'x':x}}
        sent=[{'state':'Move','clip_guid':ids['clips'][n[0]],'tick':int(n[1:]),'function':n,'slot':1,'parameter':None} for n in events]
        rows.append({'step':i,'state':'Move','state_time':i/60,'normalized_time':(i%8)/8,
                     'parameter_input':p,'parameter_effective':[0 if isinstance(v,str) else v for v in p],
                     'children':children,'channels':channels,'events':sent,
                     'transition':{'edge':None,'started':False,'completed':False,'weight':None,'frozen_source':None}})
    return {'weights':rows},ids

class Tests(unittest.TestCase):
    def setUp(self): self.data,self.ids=sample()
    def reject(self):
        with self.assertRaises(m.Difference): m.validate(self.data,self.ids,'editor')
    def test_valid(self):
        m.validate(self.data,self.ids,'editor'); m.validate(copy.deepcopy(self.data),self.ids,'player'); m.compare(self.data,copy.deepcopy(self.data))
    def test_missing_step(self): self.data['weights'].pop(2); self.reject()
    def test_duplicate_step(self): self.data['weights'][3]['step']=2; self.reject()
    def test_continuous_outside_tolerance(self): self.data['weights'][2]['channels']['canvas']['x']+=.00002; self.reject()
    def test_extra_event(self): self.data['weights'][2]['events'].append(copy.deepcopy(self.data['weights'][2]['events'][0])); self.reject()
    def test_missing_event(self): self.data['weights'][2]['events'].clear(); self.reject()
    def test_event_order(self): self.data['weights'][4]['events'].reverse(); self.reject()
    def test_wrong_identity(self): self.data['weights'][2]['children'][1]['clip_guid']='wrong'; self.reject()
    def test_nonfinite(self): self.data['weights'][1]['children'][0]['weight']=float('nan'); self.reject()
if __name__=='__main__': unittest.main()
