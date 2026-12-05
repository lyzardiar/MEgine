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
import animator_blend_tree_2d_oracle as oracle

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

def validate_main(data, ids, host):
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

# BT2D-04 independently specified checkpoints. Full rows are retained for
# cross-host comparison; these values are never inferred from either host.
CHECKPOINTS = {
    'radial': (1, {0: {'weights':[.5, .5*(1-math.atan2(.4,.3)/(math.pi/2)), .5*math.atan2(.4,.3)/(math.pi/2), 0, 0], 'dominant':'C'}}),
    'angle': (1, {0: {'weights':[0,.75,.25,0,0], 'dominant':'E', 'x':5, 'opacity':.375, 'slice':2}}),
    'no_center_zero': (1, {0: {'weights':[1,0,0,0], 'dominant':'E', 'events':['E0']}}),
    'wide_sector': (1, {0: {'weights':[.5,.5], 'dominant':'E'}}),
    'missing_tracks': (4, {3: {'dominant':'N', 'sprite_slice':3, 'sprite_opacity':.75, 'slice':6, 'opacity':1, 'x':23, 'events':[]}}),
    'transition': (13, {6: {'events':['C6','C0']}, 8: {'weight':4/15, 'x':862/15, 'opacity':19/30, 'slice':1, 'events':['C2','D0']}, 9: {'weight':8/15, 'x':807/15, 'opacity':.65, 'slice':6, 'events':['D1']}, 11: {'state':'StopClip'}, 12: {'dominant':'E', 'events':['E0']}}),
    'exit_truncation': (7, {6: {'events':['C6','D0']}}),
    'interrupt': (11, {9: {'weight':4/15, 'x':8877/225, 'opacity':163/300, 'slice':6, 'events':['E0'], 'frozen_x':807/15, 'frozen_opacity':.65, 'frozen_slice':6}, 10: {'frozen_x':807/15, 'frozen_opacity':.65, 'frozen_slice':6}}),
}

def checkpoint_value(row, key, ids, path):
    if key == 'weights': return [require(c,'weight',path) for c in require(row,'children',path)]
    if key == 'dominant':
        children = require(row,'children',path)
        selected = [c for c in children if require(c,'dominant',path) is True]
        if len(selected) != 1: raise Difference(path+': expected exactly one dominant child')
        guid = require(selected[0],'clip_guid',path)
        matches = [name for name, clip in ids['clips'].items() if clip == guid]
        if len(matches) != 1: raise Difference(path+': unknown or ambiguous dominant clip')
        return matches[0]
    if key == 'events':
        events = require(row,'events',path)
        if not isinstance(events,list): raise Difference(path+'.events: expected list')
        names=[]
        for event in events:
            name=require(event,'function',path); identity=ids['events'][name]
            for field, value in [('state','StopClip' if name.startswith('D') else 'Move'), ('clip_guid',ids['clips'][name[0]]), ('tick',int(name[1:])), ('slot',identity['slot']), ('parameter',identity['parameter'])]:
                check(value,require(event,field,path),path+'.events.'+field)
            names.append(name)
        return names
    if key == 'weight': return require(require(row,'transition',path),'weight',path)
    if key.startswith('frozen_'):
        frozen=require(require(row,'transition',path),'frozen_source',path)
        check(ids['frame_guid'],require(frozen,'frame_guid',path),path+'.frozen_source.frame_guid')
        return require(frozen,key.removeprefix('frozen_'),path)
    if key in ('x','opacity','slice','sprite_opacity','sprite_slice'):
        sprite=key.startswith('sprite_'); field=key.removeprefix('sprite_')
        return require(require(require(row,'channels',path),'sprite' if sprite else 'canvas',path),field,path)
    return require(row,key,path)

def validate(data, ids, host):
    validate_main(data,ids,host)
    cases={name:(list(inputs),inputs) for name,inputs in oracle.INPUTS.items()}
    cases.update(oracle.ABNORMAL)
    for case, (raw,inputs) in cases.items():
        rows=require(data,case,host); path=f'{host}.{case}.F0'
        if not isinstance(rows,list) or len(rows)!=1: raise Difference(path+': expected one independent F0')
        row=rows[0]; truth=oracle.case(*inputs)
        check(0,require(row,'step',path),path+'.step')
        check('Move',require(row,'state',path),path+'.state')
        for key in ('state_time','normalized_time'): check(0,require(row,key,path),path+'.'+key,True)
        sequence(raw,require(row,'parameter_input',path),path+'.parameter_input',True)
        sequence(truth['input'],require(row,'parameter_effective',path),path+'.parameter_effective',True)
        children=require(row,'children',path)
        if not isinstance(children,list) or len(children)!=5: raise Difference(path+'.children: expected five children')
        for j,c in enumerate(children):
            cp=f'{path}.children[{j}]'
            for key,value in [('role','state'),('kind','center' if j==0 else 'direction'),('index',None if j==0 else j-1),('coordinate',COORDS[j]),('clip_guid',ids['clips'][NAMES[j]]),('dominant',NAMES[j]==truth['dominant'])]: check(value,require(c,key,cp),cp+'.'+key)
            for key,value in [('raw_tick',0),('local_tick',0),('weight',truth['weights'][j])]: check(value,require(c,key,cp),cp+'.'+key,True)
        for slot in ('sprite','canvas'):
            channel=require(require(row,'channels',path),slot,path)
            for key,value in [('slice',truth['slice']),('frame_guid',ids['frame_guid'])]: check(value,require(channel,key,path),path+'.'+slot+'.'+key)
            check(truth['opacity'],require(channel,'opacity',path),path+'.'+slot+'.opacity',True)
            if slot=='canvas': check(truth['x'],require(channel,'x',path),path+'.canvas.x',True)
        check(truth['events'],checkpoint_value(row,'events',ids,path),path+'.events')
        transition=require(row,'transition',path)
        for key,value in [('edge',None),('started',False),('completed',False),('weight',None),('frozen_source',None)]: check(value,require(transition,key,path),path+'.transition.'+key)
    for case,(length,checkpoints) in CHECKPOINTS.items():
        rows=require(data,case,host)
        if not isinstance(rows,list) or len(rows)!=length: raise Difference(f'{host}.{case}: expected {length} steps')
        for i,row in enumerate(rows):
            path=f'{host}.{case}.F{i}'
            check(i,require(row,'step',path),path+'.step')
        for i,values in checkpoints.items():
            path=f'{host}.{case}.F{i}'
            for key,expected in values.items():
                actual=checkpoint_value(rows[i],key,ids,path)
                if key=='weights': sequence(expected,actual,path+'.weights',True)
                else: check(expected,actual,path+'.'+key,type(expected) is float)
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
        numeric = type(a) in (int,float) and type(b) in (int,float) and '.events' not in path and (type(a) is float or type(b) is float)
        check(a,b,path,numeric)

def load(path):
    return json.loads(Path(path).read_text(encoding='utf-8'),parse_constant=lambda v: (_ for _ in ()).throw(ValueError('invalid JSON constant '+v)))

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('editor'); parser.add_argument('player'); parser.add_argument('--identities',required=True)
    parser.add_argument('--editor-repeat',required=True); parser.add_argument('--player-repeat',required=True)
    args=parser.parse_args()
    try:
        ids=load(args.identities)
        for name in NAMES+'D':
            if not isinstance(ids['clips'][name],str) or not ids['clips'][name]: raise Difference('invalid clip identity '+name)
        if not isinstance(ids['frame_guid'],str) or not ids['frame_guid']: raise Difference('invalid frame identity')
        for name in ('C0','C2','C6','E0','E2','E6','N4','N0','W0','S0','D0','D1'):
            event=ids['events'][name]
            if type(event['slot']) is not int or event['slot']<0 or 'parameter' not in event: raise Difference('invalid event identity '+name)
        editor=validate(load(args.editor),ids,'editor'); player=validate(load(args.player),ids,'player'); compare(editor,player)
        for host,repeat in ((editor,args.editor_repeat),(player,args.player_repeat)):
            if repeat: compare(host,validate(load(repeat),ids,'repeat'))
    except (OSError,ValueError,TypeError,KeyError,Difference) as error:
        print('FAIL:',error,file=sys.stderr); return 1
    print('PASS: main sequence and specified variant checkpoints match both hosts; full variant rows match between hosts'); return 0
if __name__=='__main__': sys.exit(main())
