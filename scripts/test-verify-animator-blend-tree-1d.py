import copy
import importlib.util
import unittest
from pathlib import Path

spec=importlib.util.spec_from_file_location('reconcile',Path(__file__).with_name('verify-animator-blend-tree-1d.py'))
m=importlib.util.module_from_spec(spec); spec.loader.exec_module(m)

def fixture():
    result={}
    for case,truth in m.CASES.items():
        rows=[]
        for i,(p,weights,dominant,tick,x,opacity,frame,events,*outer) in enumerate(truth):
            step=4 if case=='missing' else i+9 if case=='interrupt' else i
            role='target' if case=='interrupt' else 'source' if case=='transition' and 8<=i<=10 else 'state'
            children=[]
            tree_tick=i if case=='interrupt' else 0 if case=='sample' or (case=='transition' and i==12) else step
            tree_dominant=('B','C','A')[i-8] if case=='transition' and 8<=i<=10 else dominant
            for j,w in enumerate(weights or []):
                children.append(dict(role=role,index=j,clip_guid='abc'[j],raw_tick=tree_tick,local_tick=tree_tick%(8,4,6)[j],weight=w,dominant=j=='ABC'.index(tree_dominant)))
            channels={s:dict(x=x,opacity=.75 if case=='missing' and s=='canvas' else opacity,slice=4 if case=='missing' and s=='canvas' else frame,frame_guid='atlas') for s in ('sprite','canvas')}
            state_tick=(i-8 if case=='transition' and 8<=i<=11 else 0 if case=='transition' and i==12 else i if case=='interrupt' else 0 if case=='sample' else step)
            row=dict(step=step,state='StopClip' if dominant=='D' else 'Move',state_time=state_tick/60,normalized_time=state_tick/(24 if dominant=='D' else 8),parameter_input=p,parameter_effective=0 if p=='NaN' else p,children=children,transition={'weight':outer[0]} if outer else {},channels=channels,events=[dict(state='StopClip' if e[0]=='D' else 'Move',clip_guid='clip',tick=int(e[1:]),function=e,slot=1,parameter=None) for e in events])
            rows.append(row)
        result[case]=rows
    return result

class Tests(unittest.TestCase):
    def test_truth(self):
        data=fixture()
        for case,rows in data.items():
            for i,row in enumerate(rows): m.validate_row(row,case,i,m.CASES[case][i])
        m.compare(data,copy.deepcopy(data))
    def test_mutations(self):
        data=fixture()
        for mutation in ('step','duplicate','missing_event','extra_event','frame','error'):
            row=copy.deepcopy(data['weights'][2])
            if mutation=='step': row['step']=3
            if mutation=='duplicate': row['step']=1
            if mutation=='missing_event': row['events']=[]
            if mutation=='extra_event': row['events'].append(copy.deepcopy(row['events'][0]))
            if mutation=='frame': row['channels']['sprite']['slice']=1
            if mutation=='error': row['channels']['sprite']['x']+=2e-5
            with self.subTest(mutation=mutation), self.assertRaises(m.Difference): m.validate_row(row,'weights',2,m.BASE[2])
    def test_pair_difference(self):
        a=fixture(); b=copy.deepcopy(a); b['weights'][0]['events'][0]['slot']=2
        with self.assertRaises(m.Difference): m.compare(a,b)

if __name__=='__main__': unittest.main()
