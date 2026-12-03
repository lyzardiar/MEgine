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

def validate_row(row, case, i, truth, identities):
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
    equal((state_tick if dominant == 'D' else state_tick % duration) / duration, row['normalized_time'], path+'.normalized_time', True)
    children=row['children']
    if not isinstance(children,list): raise Difference(path+'.children: expected list')
    for child in children:
        for key in ('role','index','clip_guid','raw_tick','local_tick','weight','dominant'):
            need(child,key,path+'.children')
        if child['index'] not in (0,1,2): raise Difference(path+'.children.index: invalid')
        equal(identities['clips']['C_missing' if case=='missing' and child['index']==2 else 'ABC'[child['index']]], child['clip_guid'], path+'.children.clip_guid')
    if weights is not None:
        role = 'target' if case == 'interrupt' else ('source' if case == 'transition' and 8 <= i <= 10 else 'state')
        tree=[c for c in children if c['role']==role]
        if len(tree)!=3 or len(children)!=3: fail(path+'.children '+role,'exactly three entries',len(children))
        for index, w in enumerate(weights):
            c=tree[index]; equal(index,c['index'],path+'.index'); equal(w,c['weight'],path+f'.weight[{index}]',True)
            tree_tick = i if case == 'interrupt' else 0 if case == 'sample' or (case == 'transition' and i == 12) else step
            equal(tree_tick,c['raw_tick'],path+f'.raw_tick[{index}]',True)
            equal(tree_tick % (8,4,6)[index],c['local_tick'],path+f'.local_tick[{index}]',True)
            tree_dominant = ('B','C','A')[i-8] if case == 'transition' and 8 <= i <= 10 else dominant
            equal(index == 'ABC'.index(tree_dominant),c['dominant'],path+f'.dominant[{index}]')
    elif children: fail(path+'.children',[],children)
    channels=row['channels']
    for slot in ('sprite','canvas'):
        ch=need(channels,slot,path+'.channels')
        if slot=='canvas': equal(x,need(ch,'x',path),path+'.canvas.x',True)
        equal(.75 if case=='missing' and slot=='canvas' else opacity,need(ch,'opacity',path),path+'.'+slot+'.opacity',True)
        equal(4 if case=='missing' and slot=='canvas' else frame,need(ch,'slice',path),path+'.'+slot+'.slice')
        equal(identities['frame_guid'],need(ch,'frame_guid',path),path+'.'+slot+'.frame_guid')
    actual_events=row['events']
    if not isinstance(actual_events,list): raise Difference(path+'.events: expected list')
    for event in actual_events:
        for key in ('state','clip_guid','tick','function','slot','parameter'): need(event,key,path+'.events')
    functions=[event['function'] for event in actual_events]
    for event_index in range(max(len(events),len(functions))):
        expected=events[event_index] if event_index < len(events) else '<no event>'
        actual=functions[event_index] if event_index < len(functions) else '<missing>'
        equal(expected,actual,f'{path}.events.functions[{event_index}]')
    for event, name in zip(actual_events, events):
        equal('StopClip' if name[0]=='D' else 'Move', event['state'], path+'.events.state')
        equal(int(name[1:]), event['tick'], path+'.events.tick')
        equal(identities['clips']['C_missing' if case=='missing' and name[0]=='C' else name[0]],event['clip_guid'],path+'.events.clip_guid')
        equal(identities['events'][name]['slot'],event['slot'],path+'.events.slot')
        compare(identities['events'][name]['parameter'],event['parameter'],path+'.events.parameter', exact=True)
    transition = row['transition']
    edge = 'Move->StopClip' if case=='transition' and 8 <= i <= 11 else 'StopClip->Move' if (case=='transition' and i==12) or case=='interrupt' else None
    started = (case=='transition' and i in (8,12)) or (case=='interrupt' and i==0)
    completed = case=='transition' and i in (11,12)
    for key, value in (('edge',edge),('started',started),('completed',completed)):
        equal(value,need(transition,key,path+'.transition'),path+'.transition.'+key)
    expected_weight = outer[0] if outer else None
    equal(expected_weight,need(transition,'weight',path+'.transition'),path+'.transition.weight',isinstance(expected_weight,(int,float)))
    frozen=need(transition,'frozen_source',path+'.transition')
    if case=='interrupt':
        for key, value in (('x',77.6),('opacity',33/40),('slice',4)):
            equal(value,need(frozen,key,path+'.frozen_source'),path+'.frozen_source.'+key,key!='slice')
        equal(identities['frame_guid'],need(frozen,'frame_guid',path+'.frozen_source'),path+'.frozen_source.frame_guid')
    else: equal(None,frozen,path+'.frozen_source')

def compare(a,b,path='root',exact=False):
    if isinstance(a,dict):
        if not isinstance(b,dict) or a.keys()!=b.keys(): fail(path+'.keys',list(a),list(b) if isinstance(b,dict) else b)
        for k in a: compare(a[k],b[k],path+'.'+k,exact or k=='parameter')
    elif isinstance(a,list):
        if not isinstance(b,list) or len(a)!=len(b): fail(path+'.length',len(a),len(b) if isinstance(b,list) else b)
        for i,(x,y) in enumerate(zip(a,b)): compare(x,y,f'{path}[{i}]',exact)
    elif not exact and isinstance(a,(int,float)) and not isinstance(a,bool) and path.rsplit('.',1)[-1] in ('state_time','normalized_time','parameter_input','parameter_effective','weight','raw_tick','local_tick','x','opacity'):
        equal(a,b,path,True)
    else: equal(a,b,path)

def load(path, identities):
    with Path(path).open(encoding='utf-8') as f: data=json.load(f,parse_constant=lambda s: (_ for _ in ()).throw(ValueError('non-standard JSON constant '+s)))
    if not isinstance(data,dict) or set(data)!=set(CASES): raise Difference(f'{path}: cases must be {list(CASES)}')
    for case,truth in CASES.items():
        rows=data[case]
        if not isinstance(rows,list): raise Difference(f'{path}: {case}: expected array')
        for i,expected in enumerate(truth):
            step=4 if case=='missing' else i+9 if case=='interrupt' else i
            if i >= len(rows): raise Difference(f'{path}: {case}.F{step}: missing step')
            validate_row(rows[i],case,i,expected,identities)
        if len(rows)>len(truth): raise Difference(f'{path}: {case}: unexpected extra step at index {len(truth)}: {rows[len(truth)].get("step", "<missing>") if isinstance(rows[len(truth)],dict) else rows[len(truth)]!r}')
    return data

def load_identities(path):
    with Path(path).open(encoding='utf-8') as f: data=json.load(f,parse_constant=lambda s: (_ for _ in ()).throw(ValueError('invalid JSON constant '+s)))
    clips=need(data,'clips','identities'); events=need(data,'events','identities')
    for name in ('A','B','C','D','C_missing'):
        value=need(clips,name,'identities.clips')
        if not isinstance(value,str) or not value: raise Difference('identities.clips.'+name+': expected nonempty string')
    frame=need(data,'frame_guid','identities')
    if not isinstance(frame,str) or not frame: raise Difference('identities.frame_guid: expected nonempty string')
    for name in ('A0','A2','A8','B0','B2','B4','C0','C4','C6','D0','D1'):
        event=need(events,name,'identities.events'); slot=need(event,'slot','identities.events.'+name)
        if isinstance(slot,bool) or not isinstance(slot,int) or slot < 0: raise Difference('identities.events.'+name+'.slot: expected nonnegative integer')
        need(event,'parameter','identities.events.'+name)
    return data

def main():
    parser=argparse.ArgumentParser(description=__doc__); parser.add_argument('editor'); parser.add_argument('player'); parser.add_argument('--identities',required=True); args=parser.parse_args()
    try:
        identities=load_identities(args.identities); editor=load(args.editor,identities); player=load(args.player,identities); compare(editor,player)
    except (OSError,ValueError,TypeError,KeyError,Difference) as e:
        print('FAIL:',e,file=sys.stderr); return 1
    print('PASS: checked fields match for 23 table rows and 4 extra samples; hosts match'); return 0
if __name__=='__main__': sys.exit(main())
