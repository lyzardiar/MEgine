#!/usr/bin/env python3
"""Check normalized BT2D main sequence against BT2D-04, then compare hosts.

Inputs are JSON objects with a `weights` array in BT1 normalized form. Each
child has role, kind (center/direction), index (null for center), coordinate,
clip_guid, raw_tick, local_tick, weight and dominant. The identity manifest has
clips C/E/N/W/S, frame_guid, and events mapping each event name to slot and
parameter. Run the self-test file for a complete example of this interface.
"""
import argparse
import json
import math
import sys
from pathlib import Path

TOL = 1e-5
NAMES = 'CENWS'
COORDS = [None, [2, 0], [0, 1], [-1, 0], [0, -3]]
DURATIONS = [6, 8, 4, 6, 10]
TRUTH = [
    ([0,0],[1,0,0,0,0],'C',40,.5,1,['C0']),
    ([.5,0],[.5,.5,0,0,0],'C',21,.375,1,[]),
    ([1,1],[0,.5,.5,0,0],'E',12,.5,2,['E2']),
    ([0,1],[0,0,1,0,0],'N',23,.75,3,[]),
    ([-1,1],[0,0,.5,.5,0],'N',42,.875,3,['N4','N0']),
    ([0,-1],[0,0,0,0,1],'S',85,.5,5,[]),
    ([1,-1],[0,.5,0,0,.5],'E',46,.375,2,['E6']),
    ([1,0],[0,1,0,0,0],'E',7,.25,2,[]),
    (['NaN',0],[1,0,0,0,0],'C',42,.5,1,['C2']),
    (['+Inf',1],[0,0,1,0,0],'N',21,.75,3,[]),
]

class Difference(Exception): pass

def check(expected, actual, path, continuous=False):
    if continuous:
        ok = type(actual) in (int, float) and math.isfinite(actual) and abs(expected-actual) <= TOL
    else:
        ok = type(expected) is type(actual) and expected == actual
    if not ok: raise Difference(f'{path}: expected {expected!r}, got {actual!r}')

def require(obj, key, path):
    if not isinstance(obj, dict) or key not in obj: raise Difference(f'{path}: missing {key}')
    return obj[key]

def sequence(expected, actual, path, continuous=False):
    if not isinstance(actual,list) or len(actual)!=len(expected): raise Difference(f'{path}: expected {len(expected)} entries')
    for i, (a,b) in enumerate(zip(expected,actual)): check(a,b,f'{path}[{i}]',continuous and type(a) in (int,float))

def validate(data, ids, host):
    rows = require(data,'weights',host)
    if not isinstance(rows,list) or len(rows)!=len(TRUTH): raise Difference(f'{host}.weights: expected exactly 10 steps')
    for i,(p,weights,dominant,x,opacity,frame,events) in enumerate(TRUTH):
        path=f'{host}.weights.F{i}'; row=rows[i]
        check(i,require(row,'step',path),path+'.step')
        check('Move',require(row,'state',path),path+'.state')
        check(i/60,require(row,'state_time',path),path+'.state_time',True)
        check((i%8)/8,require(row,'normalized_time',path),path+'.normalized_time',True)
        sequence(p,require(row,'parameter_input',path),path+'.parameter_input',True)
        sequence([0 if isinstance(v,str) else v for v in p],require(row,'parameter_effective',path),path+'.parameter_effective',True)
        children=require(row,'children',path)
        if not isinstance(children,list) or len(children)!=5: raise Difference(path+'.children: expected five children')
        for j,child in enumerate(children):
            cp=f'{path}.children[{j}]'
            for key,val in [('role','state'),('kind','center' if j==0 else 'direction'),('index',None if j==0 else j-1),('coordinate',COORDS[j]),('clip_guid',ids['clips'][NAMES[j]]),('dominant',NAMES[j]==dominant)]:
                check(val,require(child,key,cp),cp+'.'+key)
            for key,val in [('raw_tick',i),('local_tick',i%DURATIONS[j]),('weight',weights[j])]: check(val,require(child,key,cp),cp+'.'+key,True)
        channels=require(row,'channels',path)
        for slot in ('sprite','canvas'):
            channel=require(channels,slot,path)
            for key,val in [('slice',frame),('frame_guid',ids['frame_guid'])]: check(val,require(channel,key,path),path+'.'+slot+'.'+key)
            check(opacity,require(channel,'opacity',path),path+'.'+slot+'.opacity',True)
            if slot=='canvas': check(x,require(channel,'x',path),path+'.canvas.x',True)
        actual=require(row,'events',path)
        if not isinstance(actual,list) or len(actual)!=len(events): raise Difference(path+'.events: event count differs')
        for event,name in zip(actual,events):
            for key,val in [('state','Move'),('clip_guid',ids['clips'][name[0]]),('tick',int(name[1:])),('function',name),('slot',ids['events'][name]['slot']),('parameter',ids['events'][name]['parameter'])]: check(val,require(event,key,path+'.events'),path+'.events.'+key)
        transition=require(row,'transition',path)
        for key,val in [('edge',None),('started',False),('completed',False),('weight',None),('frozen_source',None)]: check(val,require(transition,key,path),path+'.transition.'+key)
    return data

def compare(a,b,path='root'):
    if isinstance(a,dict):
        if not isinstance(b,dict) or a.keys()!=b.keys(): raise Difference(path+': keys differ')
        for k in a: compare(a[k],b[k],path+'.'+k)
    elif isinstance(a,list):
        if not isinstance(b,list) or len(a)!=len(b): raise Difference(path+': list lengths differ')
        for i,(x,y) in enumerate(zip(a,b)): compare(x,y,f'{path}[{i}]')
    else:
        # Each host already passed independent truth. Compare float values with tolerance,
        # but retain exact event payloads and discrete identities.
        numeric = type(a) is float and '.events' not in path
        check(a,b,path,numeric)

def load(path):
    return json.loads(Path(path).read_text(encoding='utf-8'),parse_constant=lambda v: (_ for _ in ()).throw(ValueError('invalid JSON constant '+v)))

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('editor'); parser.add_argument('player'); parser.add_argument('--identities',required=True)
    args=parser.parse_args()
    try:
        ids=load(args.identities)
        for name in NAMES:
            if not isinstance(ids['clips'][name],str) or not ids['clips'][name]: raise Difference('invalid clip identity '+name)
        if not isinstance(ids['frame_guid'],str) or not ids['frame_guid']: raise Difference('invalid frame identity')
        for name in ('C0','C2','E2','E6','N4','N0'):
            event=ids['events'][name]
            if type(event['slot']) is not int or event['slot']<0 or 'parameter' not in event: raise Difference('invalid event identity '+name)
        editor=validate(load(args.editor),ids,'editor'); player=validate(load(args.player),ids,'player'); compare(editor,player)
    except (OSError,ValueError,TypeError,KeyError,Difference) as error:
        print('FAIL:',error,file=sys.stderr); return 1
    print('PASS: BT2D main F0-F9, both hosts against independent truth and each other'); return 0
if __name__=='__main__': sys.exit(main())
