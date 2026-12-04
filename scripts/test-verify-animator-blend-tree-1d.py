import copy
import importlib.util
import unittest
import json
import subprocess
import sys
import tempfile
from pathlib import Path

spec=importlib.util.spec_from_file_location('reconcile',Path(__file__).with_name('verify-animator-blend-tree-1d.py'))
m=importlib.util.module_from_spec(spec); spec.loader.exec_module(m)
normalizer_spec=importlib.util.spec_from_file_location('normalize',Path(__file__).with_name('normalize-animator-blend-tree-1d.py'))
normalizer=importlib.util.module_from_spec(normalizer_spec); normalizer_spec.loader.exec_module(normalizer)

IDENTITIES={'clips':dict(A='a',B='b',C='c',D='d',C_missing='m'), 'frame_guid':'atlas', 'events':{name:dict(slot=1,parameter=None) for name in ('A0','A2','A8','B0','B2','B4','C0','C4','C6','D0','D1')}}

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
                children.append(dict(role=role,index=j,clip_guid='m' if case=='missing' and j==2 else 'abc'[j],raw_tick=tree_tick,local_tick=tree_tick%(8,4,6)[j],weight=w,dominant=j=='ABC'.index(tree_dominant)))
            channels={s:dict(x=x,opacity=.75 if case=='missing' and s=='canvas' else opacity,slice=4 if case=='missing' and s=='canvas' else frame,frame_guid='atlas') for s in ('sprite','canvas')}
            state_tick=(i-8 if case=='transition' and 8<=i<=11 else 0 if case=='transition' and i==12 else i if case=='interrupt' else 0 if case=='sample' else step)
            row=dict(step=step,state='StopClip' if dominant=='D' else 'Move',state_time=state_tick/60,normalized_time=state_tick/24 if dominant=='D' else (state_tick%8)/8,parameter_input=p,parameter_effective=0 if p=='NaN' else p,children=children,transition=dict(edge='Move->StopClip' if case=='transition' and 8<=i<=11 else 'StopClip->Move' if (case=='transition' and i==12) or case=='interrupt' else None,started=(case=='transition' and i in (8,12)) or (case=='interrupt' and i==0),completed=case=='transition' and i in (11,12),weight=outer[0] if outer else None,frozen_source=dict(x=77.6,opacity=33/40,slice=4,frame_guid='atlas') if case=='interrupt' else None),channels=channels,events=[dict(state='StopClip' if e[0]=='D' else 'Move',clip_guid='m' if case=='missing' and e[0]=='C' else e[0].lower(),tick=int(e[1:]),function=e,slot=1,parameter=None) for e in events])
            rows.append(row)
        result[case]=rows
    return result

class Tests(unittest.TestCase):
    def test_normalizer_reads_frozen_writes(self):
        def canvas(x, opacity, slice_id, guid):
            return [dict(slot=2,property=prop,value=value) for prop,value in (
                ('AnchoredPosition',[x,0]), ('ImageOpacity',opacity), ('ImageFrame',dict(slice=slice_id,guid=guid)))]

        output = canvas(70.24, 463/600, 4, 'output') + [
            dict(slot=1,property='SpriteOpacity',value=463/600),
            dict(slot=1,property='SpriteFrame',value=dict(slice=4,guid='output'))]
        transition = dict(active=dict(source_is_frozen=True), started=1, completed=None,
                          weight=4/15, frozen_channels=canvas(77.6, 33/40, 4, 'frozen'))
        raw = dict(transition=transition, channels=output, children=[], parameter_input=3, parameter_effective=3)
        row = normalizer.normalize_row(raw)
        self.assertEqual(row['transition']['frozen_source'], dict(x=77.6,opacity=33/40,slice=4,frame_guid='frozen'))
        self.assertEqual(row['channels']['canvas']['frame_guid'], 'output')
        self.assertEqual(row['raw_channels'], output)
        transition['frozen_channels'] = None
        with self.assertRaises(ValueError):
            normalizer.normalize_row(raw)

    def test_truth(self):
        data=fixture()
        for case,rows in data.items():
            for i,row in enumerate(rows): m.validate_row(row,case,i,m.CASES[case][i],IDENTITIES)
        m.compare(data,copy.deepcopy(data))
    def test_loop_normalized_time_boundaries(self):
        data=fixture()
        self.assertEqual(data['weights'][8]['normalized_time'],0)
        self.assertEqual(data['weights'][9]['normalized_time'],0.125)
        for i in (8,9):
            row=copy.deepcopy(data['weights'][i]); row['normalized_time']+=1
            with self.subTest(step=i), self.assertRaises(m.Difference): m.validate_row(row,'weights',i,m.BASE[i],IDENTITIES)
    def test_mutations(self):
        data=fixture()
        for mutation in ('step','duplicate','missing_event','extra_event','frame','error'):
            row=copy.deepcopy(data['weights'][2])
            if mutation=='step': row['step']=3
            if mutation=='duplicate': row['step']=1
            if mutation=='missing_event': row['events']=[]
            if mutation=='extra_event': row['events'].append(copy.deepcopy(row['events'][0]))
            if mutation=='frame': row['channels']['sprite']['slice']=1
            if mutation=='error': row['channels']['canvas']['x']+=2e-5
            with self.subTest(mutation=mutation), self.assertRaises(m.Difference): m.validate_row(row,'weights',2,m.BASE[2],IDENTITIES)
    def test_independent_metadata_and_boundaries(self):
        data=fixture()
        for case,i,field,value in (('weights',0,'clip_guid','wrong'),('weights',0,'slot',2),('weights',0,'parameter','wrong')):
            row=copy.deepcopy(data[case][i]); row['events'][0][field]=value
            with self.subTest(field=field), self.assertRaises(m.Difference): m.validate_row(row,case,i,m.CASES[case][i],IDENTITIES)
        for case,i,field,value in (('interrupt',0,'slice',3),('interrupt',1,'x',0)):
            row=copy.deepcopy(data[case][i]); row['transition']['frozen_source'][field]=value
            with self.subTest(field=field), self.assertRaises(m.Difference): m.validate_row(row,case,i,m.CASES[case][i],IDENTITIES)
        for case,i,field,value in (('transition',8,'started',False),('transition',11,'completed',False),('transition',12,'edge','wrong')):
            row=copy.deepcopy(data[case][i]); row['transition'][field]=value
            with self.subTest(field=field), self.assertRaises(m.Difference): m.validate_row(row,case,i,m.CASES[case][i],IDENTITIES)
    def test_cli(self):
        with tempfile.TemporaryDirectory() as directory:
            root=Path(directory); ref=root/'identities.json'; editor=root/'editor.json'; player=root/'player.json'
            ref.write_text(json.dumps(IDENTITIES),encoding='utf-8')
            data=fixture(); editor.write_text(json.dumps(data),encoding='utf-8'); player.write_text(json.dumps(data),encoding='utf-8')
            command=[sys.executable,str(Path(__file__).with_name('verify-animator-blend-tree-1d.py')),str(editor),str(player),'--identities',str(ref)]
            passed=subprocess.run(command,capture_output=True,text=True)
            self.assertEqual(passed.returncode,0,passed.stderr)
            data['weights'][0]['events'][0]['slot']=2
            editor.write_text(json.dumps(data),encoding='utf-8'); player.write_text(json.dumps(data),encoding='utf-8')
            failed=subprocess.run(command,capture_output=True,text=True)
            self.assertNotEqual(failed.returncode,0); self.assertIn('weights.F0.events.slot',failed.stderr)
    def test_cli_first_difference(self):
        with tempfile.TemporaryDirectory() as directory:
            root=Path(directory); ref=root/'identities.json'; editor=root/'editor.json'; player=root/'player.json'
            ref.write_text(json.dumps(IDENTITIES),encoding='utf-8'); original=fixture()
            command=[sys.executable,str(Path(__file__).with_name('verify-animator-blend-tree-1d.py')),str(editor),str(player),'--identities',str(ref)]
            player.write_text(json.dumps(original),encoding='utf-8')
            for name,mutate,diagnostic in (('missing',lambda d:d['weights'].pop(4),'weights.F4.step'),('duplicate',lambda d:d['weights'].__setitem__(4,copy.deepcopy(d['weights'][3])),'weights.F4.step'),('extra_event',lambda d:d['weights'][2]['events'].append(copy.deepcopy(d['weights'][2]['events'][0])),'weights.F2.events.functions[1]'),('missing_event',lambda d:d['weights'][2]['events'].clear(),'weights.F2.events.functions[0]')):
                data=copy.deepcopy(original); mutate(data); editor.write_text(json.dumps(data),encoding='utf-8')
                result=subprocess.run(command,capture_output=True,text=True)
                with self.subTest(name=name):
                    self.assertNotEqual(result.returncode,0); self.assertIn(diagnostic,result.stderr)
    def test_pair_difference(self):
        a=fixture(); b=copy.deepcopy(a); b['weights'][0]['events'][0]['slot']=2
        with self.assertRaises(m.Difference): m.compare(a,b)

if __name__=='__main__': unittest.main()
