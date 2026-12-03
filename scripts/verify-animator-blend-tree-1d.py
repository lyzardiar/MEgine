#!/usr/bin/env python3
"""Reconcile BT1-04/05 normalized JSON traces; see companion documentation."""
import argparse
import json
import math
import sys
from pathlib import Path

TOL = 1e-5
# p, weights, dominant, tick, x, opacity, slice, dispatched functions
BASE = [(-4,[1,0,0],'A',0,0,.25,1,['A0']),(-2,[1,0,0],'A',1,1,.25,1,[]),(-1,[.5,.5,0],'B',2,12,.375,2,['B2']),(0,[0,1,0],'B',3,23,.5,2,[]),(3,[0,.5,.5],'C',4,52,.625,3,['C4']),(6,[0,0,1],'C',5,85,.75,3,[]),(9,[0,0,1],'C',0,80,.75,3,['C6','C0']),(0,[0,1,0],'B',3,23,.5,2,[]),(0,[0,1,0],'B',0,20,.5,2,['B4','B0']),('NaN',[0,1,0],'B',1,21,.5,2,[])]
TRANS = [(0,[0,1,0],'B',0,20,.5,2,['B0'],None),(0,[0,1,0],'B',1,21,.5,2,[],None),(0,[0,1,0],'B',2,22,.5,2,['B2'],None),(0,[0,1,0],'B',3,23,.5,2,[],None),(0,[0,1,0],'B',0,20,.5,2,['B4','B0'],None),(0,[0,1,0],'B',1,21,.5,2,[],None),(0,[0,1,0],'B',2,22,.5,2,['B2'],None),(0,[0,1,0],'B',3,23,.5,2,[],None),(0,[0,1,0],'D',0,124/3,19/30,2,['B4','D0'],4/15),(3,[0,.5,.5],'D',1,77.6,33/40,4,['D1'],8/15),(-2,[1,0,0],'D',2,80.4,.85,4,[],12/15),(-2,None,'D',3,100,1,4,[],1),(-2,[1,0,0],'A',0,0,.25,1,['A0'],'cut')]
EXTRA = {'sample': [(1,[0,5/6,1/6],'B',0,30,13/24,2,['B0'])], 'missing': [BASE[4]], 'interrupt': [(3,[0,.5,.5],'C',0,70.24,463/600,4,['C0'],4/15),(-2,[1,0,0],'A',1,2756/75,311/600,1,[],8/15)]}
CASES = {'weights':BASE, 'transition':TRANS, **EXTRA}

class Difference(Exception): pass

def fail(path, expected, actual):
    raise Difference(f'{path}: expected {expected!r}, got {actual!r}')

def equal(expected, actual, path, continuous=False):
    if continuous:
        if isinstance(actual, bool) or not isinstance(actual, (int,float)) or not math.isfinite(actual) or abs(expected-actual) > TOL: fail(path, expected, actual)
    elif type(expected) is not type(actual) or expected != actual: fail(path, expected, actual)

def need(obj, key, path):
    if not isinstance(obj, dict) or key not in obj: raise Difference(f'{path}: missing {key}')
    return obj[key]

def validate_row(row, case, i, truth):
    path = f'{case}.F{i if case not in ("missing", "interrupt") else (4 if case == "missing" else i+9)}'
    p, weights, dominant, tick, x, opacity, frame, events, *outer = truth
    step = i if case not in ('missing','interrupt') else (4 if case == 'missing' else i+9)
    equal(step, need(row,'step',path), path+'.step')
    for key in ('state','state_time','normalized_time','parameter_input','parameter_effective','children','transition','channels','events'):
        need(row,key,path)
    equal(p, row['parameter_input'], path+'.parameter_input', isinstance(p,(int,float)))
    equal(0 if p == 'NaN' else p, row['parameter_effective'], path+'.parameter_effective', True)
    expected_state = 'StopClip' if dominant == 'D' else 'Move'
    equal(expected_state,row['state'],path+'.state')
    state_tick = (i - 8 if case == 'transition' and 8 <= i <= 11 else 0 if case == 'transition' and i == 12 else i if case == 'interrupt' else 0 if case == 'sample' else step)
    duration = 24 if dominant == 'D' else 8
    equal(state_tick / 60, row['state_time'], path+'.state_time', True)
    equal(state_tick / duration, row['normalized_time'], path+'.normalized_time', True)
    children=row['children']
    if not isinstance(children,list): raise Difference(path+'.children: expected list')
    for child in children:
        for key in ('role','index','clip_guid','raw_tick','local_tick','weight','dominant'):
            need(child,key,path+'.children')
        if not isinstance(child['clip_guid'],str) or not child['clip_guid']: raise Difference(path+'.children.clip_guid: empty')
    if weights is not None:
        role = 'target' if case == 'interrupt' else ('source' if case == 'transition' and 8 <= i <= 10 else 'state')
        tree=[c for c in children if c['role']==role]
        if len(tree)!=3: fail(path+'.children '+role,3,len(tree))
        for index, w in enumerate(weights):
            c=tree[index]; equal(index,c['index'],path+'.index'); equal(w,c['weight'],path+f'.weight[{index}]',True)
            tree_tick = i if case == 'interrupt' else 0 if case == 'sample' or (case == 'transition' and i == 12) else step
            equal(tree_tick,c['raw_tick'],path+f'.raw_tick[{index}]',True)
            equal(tree_tick % (8,4,6)[index],c['local_tick'],path+f'.local_tick[{index}]',True)
            tree_dominant = ('B','C','A')[i-8] if case == 'transition' and 8 <= i <= 10 else dominant
            equal(index == 'ABC'.index(tree_dominant),c['dominant'],path+f'.dominant[{index}]')
    channels=row['channels']
    for slot in ('sprite','canvas'):
        ch=need(channels,slot,path+'.channels')
        equal(x,need(ch,'x',path),path+'.'+slot+'.x',True)
        equal(.75 if case=='missing' and slot=='canvas' else opacity,need(ch,'opacity',path),path+'.'+slot+'.opacity',True)
        equal(4 if case=='missing' and slot=='canvas' else frame,need(ch,'slice',path),path+'.'+slot+'.slice')
        if not isinstance(need(ch,'frame_guid',path),str) or not ch['frame_guid']: raise Difference(path+'.frame_guid: empty')
    actual_events=row['events']
    if not isinstance(actual_events,list): raise Difference(path+'.events: expected list')
    for event in actual_events:
        for key in ('state','clip_guid','tick','function','slot','parameter'): need(event,key,path+'.events')
    equal(events,[event['function'] for event in actual_events],path+'.events.functions')
    for event, name in zip(actual_events, events):
        equal('StopClip' if name[0]=='D' else 'Move', event['state'], path+'.events.state')
        equal(int(name[1:]), event['tick'], path+'.events.tick')
        if not isinstance(event['clip_guid'],str) or not event['clip_guid']: raise Difference(path+'.events.clip_guid: empty')
    if outer:
        equal(outer[0],need(row['transition'],'weight',path),path+'.transition.weight',isinstance(outer[0],(int,float)))

def compare(a,b,path='root'):
    if isinstance(a,dict):
        if not isinstance(b,dict) or a.keys()!=b.keys(): fail(path+'.keys',list(a),list(b) if isinstance(b,dict) else b)
        for k in a: compare(a[k],b[k],path+'.'+k)
    elif isinstance(a,list):
        if not isinstance(b,list) or len(a)!=len(b): fail(path+'.length',len(a),len(b) if isinstance(b,list) else b)
        for i,(x,y) in enumerate(zip(a,b)): compare(x,y,f'{path}[{i}]')
    elif isinstance(a,(int,float)) and not isinstance(a,bool) and any(k in path for k in ('state_time','normalized_time','parameter_input','parameter_effective','weight','raw_tick','local_tick','.x','.opacity')):
        equal(a,b,path,True)
    else: equal(a,b,path)

def load(path):
    with Path(path).open(encoding='utf-8') as f: data=json.load(f,parse_constant=lambda s: (_ for _ in ()).throw(ValueError('non-standard JSON constant '+s)))
    if not isinstance(data,dict) or set(data)!=set(CASES): raise Difference(f'{path}: cases must be {list(CASES)}')
    for case,truth in CASES.items():
        rows=data[case]
        if not isinstance(rows,list) or len(rows)!=len(truth): raise Difference(f'{path}: {case} expected {len(truth)} rows, got {len(rows) if isinstance(rows,list) else type(rows).__name__}')
        for i,(row,expected) in enumerate(zip(rows,truth)): validate_row(row,case,i,expected)
    return data

def main():
    parser=argparse.ArgumentParser(description=__doc__); parser.add_argument('editor'); parser.add_argument('player'); args=parser.parse_args()
    try:
        editor=load(args.editor); player=load(args.player); compare(editor,player)
    except (OSError,ValueError,TypeError,KeyError,Difference) as e:
        print('FAIL:',e,file=sys.stderr); return 1
    print('PASS: checked fields match for 23 table rows and 4 extra samples; hosts match'); return 0
if __name__=='__main__': sys.exit(main())
