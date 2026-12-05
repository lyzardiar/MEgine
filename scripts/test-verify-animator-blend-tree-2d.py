#!/usr/bin/env python3
"""Mutation tests for the BT2D main-sequence reconciler."""
import copy
import importlib.util
import unittest
from pathlib import Path

spec=importlib.util.spec_from_file_location('bt2d',Path(__file__).with_name('verify-animator-blend-tree-2d.py'))
m=importlib.util.module_from_spec(spec); spec.loader.exec_module(m)

def sample():
    ids={'clips':{n:'clip-'+n for n in m.NAMES+'D'},'frame_guid':'frame',
         'events':{n:{'slot':1,'parameter':None} for n in ('C0','C2','C6','E0','E2','E6','N4','N0','W0','S0','D0','D1')}}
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

def add_variants(data, ids):
    cases={name:(list(inputs),inputs) for name,inputs in m.oracle.INPUTS.items()}; cases.update(m.oracle.ABNORMAL)
    for name,(raw,inputs) in cases.items():
        truth=m.oracle.case(*inputs); row=copy.deepcopy(data['weights'][0])
        row['parameter_input']=raw; row['parameter_effective']=truth['input'][:]
        for j,child in enumerate(row['children']):
            child['weight']=truth['weights'][j]; child['dominant']=m.NAMES[j]==truth['dominant']
        for slot in ('sprite','canvas'):
            row['channels'][slot]['opacity']=truth['opacity']; row['channels'][slot]['slice']=truth['slice']
        row['channels']['canvas']['x']=truth['x']
        event=truth['events'][0]
        row['events']=[{'function':event,'state':'Move','clip_guid':ids['clips'][event[0]],'tick':0,'slot':1,'parameter':None}]
        data[name]=[row]
    for case,(length,checkpoints) in m.CHECKPOINTS.items():
        rows=[{'step':i} for i in range(length)]
        for step, values in checkpoints.items():
            row=rows[step]; children=[]
            if 'weights' in values:
                children=[{'weight':weight} for weight in values['weights']]
            if 'dominant' in values:
                children=children or [{}]
                for child in children: child['dominant']=False
                children[0].update(dominant=True,clip_guid=ids['clips'][values['dominant']])
            if children: row['children']=children
            for key in ('x','opacity','slice','sprite_opacity','sprite_slice'):
                if key in values:
                    slot='sprite' if key.startswith('sprite_') else 'canvas'
                    row.setdefault('channels',{}).setdefault(slot,{})[key.removeprefix('sprite_')]=values[key]
            if 'weight' in values: row['transition']={'weight':values['weight']}
            for key in ('frozen_x','frozen_opacity','frozen_slice'):
                if key in values:
                    frozen=row.setdefault('transition',{}).setdefault('frozen_source',{'frame_guid':ids['frame_guid']})
                    frozen[key.removeprefix('frozen_')]=values[key]
            if 'state' in values: row['state']=values['state']
            if 'events' in values:
                row['events']=[{'function':n,'state':'StopClip' if n.startswith('D') else 'Move','clip_guid':ids['clips'][n[0]],'tick':int(n[1:]),'slot':1,'parameter':None} for n in values['events']]
        data[case]=rows

class Tests(unittest.TestCase):
    def setUp(self): self.data,self.ids=sample()
    def reject(self):
        with self.assertRaises(m.Difference): m.validate_main(self.data,self.ids,'editor')
    def test_valid(self):
        m.validate_main(self.data,self.ids,'editor'); m.validate_main(copy.deepcopy(self.data),self.ids,'player'); m.compare(self.data,copy.deepcopy(self.data))
    def test_missing_variants_are_rejected(self):
        with self.assertRaisesRegex(m.Difference, 'missing seam_positive'): m.validate(self.data,self.ids,'editor')
    def test_variant_checkpoints_and_mutations(self):
        add_variants(self.data,self.ids)
        m.validate(self.data,self.ids,'editor')
        self.data['transition'][8]['channels']['canvas']['x'] += .00002
        with self.assertRaises(m.Difference): m.validate(self.data,self.ids,'editor')
    def test_both_hosts_same_wrong_value_rejected(self):
        add_variants(self.data,self.ids)
        self.data['weights'][2]['channels']['canvas']['x'] += .001
        editor=copy.deepcopy(self.data); player=copy.deepcopy(self.data)
        m.compare(editor,player)
        for host in (editor,player):
            with self.assertRaises(m.Difference): m.validate(host,self.ids,'host')
    def test_near_tie_dominant_is_exact(self):
        self.assertEqual('N',m.oracle.case(1,1+1e-6)['dominant'])
        self.assertEqual('E',m.oracle.case(1,1-1e-6)['dominant'])
        add_variants(self.data,self.ids)
        row=self.data['tie_north'][0]
        row['children'][2]['dominant']=False; row['children'][1]['dominant']=True
        with self.assertRaises(m.Difference): m.validate(self.data,self.ids,'editor')
    def test_repeat_difference_rejected(self):
        add_variants(self.data,self.ids)
        repeat=copy.deepcopy(self.data); repeat['seam_positive'][0]['events'].clear()
        with self.assertRaises(m.Difference): m.compare(self.data,repeat)
    def test_invalid_axis_preserves_other_axis(self):
        add_variants(self.data,self.ids)
        self.data['x_nan'][0]['parameter_effective'][1]=0
        with self.assertRaises(m.Difference): m.validate(self.data,self.ids,'editor')
    def test_frozen_source_change_rejected(self):
        add_variants(self.data,self.ids)
        self.data['interrupt'][10]['transition']['frozen_source']['x']+=.01
        with self.assertRaises(m.Difference): m.validate(self.data,self.ids,'editor')
    def test_missing_step(self): self.data['weights'].pop(2); self.reject()
    def test_duplicate_step(self): self.data['weights'][3]['step']=2; self.reject()
    def test_continuous_outside_tolerance(self): self.data['weights'][2]['channels']['canvas']['x']+=.00002; self.reject()
    def test_extra_event(self): self.data['weights'][2]['events'].append(copy.deepcopy(self.data['weights'][2]['events'][0])); self.reject()
    def test_missing_event(self): self.data['weights'][2]['events'].clear(); self.reject()
    def test_event_order(self): self.data['weights'][4]['events'].reverse(); self.reject()
    def test_wrong_identity(self): self.data['weights'][2]['children'][1]['clip_guid']='wrong'; self.reject()
    def test_nonfinite(self): self.data['weights'][1]['children'][0]['weight']=float('nan'); self.reject()
if __name__=='__main__': unittest.main()
