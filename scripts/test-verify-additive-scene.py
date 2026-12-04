import importlib.util, json, copy, tempfile, unittest
from pathlib import Path
from unittest.mock import patch
spec=importlib.util.spec_from_file_location('verify_additive', Path(__file__).with_name('verify-additive-scene.py'))
v=importlib.util.module_from_spec(spec); spec.loader.exec_module(v)

def entity(handle, record, generation):
    return dict(handle=handle, recordId=record, instanceGeneration=generation, localId=100)
def state(overlay=False):
    e={'Outpost':entity('main',100,1)}
    if overlay: e['Additive']=entity('add',200,2)
    return dict(entities=e, mainScriptCount=0, runtimeError=None, main={'name':'Outpost'}, additive={'name':'Additive'} if overlay else None)
def good():
    rows=[]; current=None; generation=2
    for case,names in v.STEPS.items():
        for name in names.split():
            before=copy.deepcopy(current); after=copy.deepcopy(current); events=[]
            if name=='startup': after=state(); events=v.INIT
            elif name.startswith('load-') and name!='load-main-as-additive' or name=='reload-by-path':
                after=state(True); after['entities']['Additive']=entity('add'+str(generation),200,generation); generation+=1; events=v.LOAD
            elif name in {'unload-and-reentry','unload-again','unload-third-cycle','unload-after-rejected-preflight'}: after=state(); events=v.UNLOAD
            elif name in v.ERRORS: after['runtimeError']={'code':v.ERRORS[name]}
            elif name=='single-success-with-additive': after=state(); after['main']['name']='Sanctum'; events=v.UNLOAD+v.DESTROY+['awake:Sanctum','enable:Sanctum','start:Sanctum','firstTick:Sanctum']
            elif name=='single-return': after=state(); events=['disable:Sanctum','destroy:Sanctum']+v.INIT
            elif name=='editor-stop': before={'runtime':current,'edit':{'document':'x'}}; after={'edit':{'document':'x'},'runtimeActive':False}; events=v.UNLOAD+v.DESTROY
            if name.startswith('load-') and name!='load-main-as-additive' or name=='reload-by-path': after['runtimeError']=None
            row={'case':case,'step':name,'ok':True,'before':before,'after':after,'events':[{'message':'additive-probe:'+e} for e in events]}
            if name=='editor-stop': row['applicable']=True
            rows.append(row); current=after
    return {'schemaVersion':1,'host':'editor','passed':True,'steps':rows}

class Tests(unittest.TestCase):
    def test_mutations(self):
        original=good(); v.reconcile(original,'editor')
        for mutation in ('order','identity','drift'):
            report=copy.deepcopy(original)
            row=next(x for x in report['steps'] if x['step']=='load-by-index')
            if mutation=='order': row['events'][0],row['events'][1]=row['events'][1],row['events'][0]
            elif mutation=='identity': row['after']['entities']['Additive']['recordId']=100
            else: row['after']['mainScriptCount']=99
            with self.subTest(mutation=mutation), self.assertRaises(ValueError): v.reconcile(report,'editor')
    def test_missing_and_nonzero(self):
        with tempfile.TemporaryDirectory() as d:
            root=Path(d); (root/'me-editor.exe').write_bytes(b'x'); (root/'me-player.exe').write_bytes(b'x')
            class Result: returncode=1; stdout=''; stderr='failure'
            with patch.object(v.sys,'platform','win32'), patch.object(v.subprocess,'run',return_value=Result()):
                self.assertEqual(v.run(root,root/'out'),1)
                self.assertTrue(all(x['additive']=='fail' for x in json.loads((root/'out/summary.json').read_text())['hosts']))
            Result.returncode=0
            with patch.object(v.sys,'platform','win32'), patch.object(v.subprocess,'run',return_value=Result()):
                self.assertEqual(v.run(root,root/'out'),1)
                self.assertTrue(all(x['additive']=='fail' for x in json.loads((root/'out/summary.json').read_text())['hosts']))
if __name__=='__main__': unittest.main()
