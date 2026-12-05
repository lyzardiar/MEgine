"""Independent fixed-step reference cases for BT2D-04 (never read actual trace data)."""
import math
import struct

def f32(value):
    return struct.unpack('<f', struct.pack('<f', value))[0]

def case(x, y):
    x,y=f32(x),f32(y)
    r=min(math.hypot(x,y),1.0)
    weights=[1-r,0.,0.,0.,0.]
    if r:
        theta=math.atan2(y,x) % (2*math.pi)
        sector=int(theta/(math.pi/2)) % 4
        portion=(theta-sector*(math.pi/2))/(math.pi/2)
        weights[sector+1] += r*(1-portion)
        weights[(sector+1)%4+1] += r*portion
    winner=max(range(5),key=lambda i:weights[i])
    return {'input':[x,y], 'weights':weights, 'dominant':'CENWS'[winner],
            'x':sum(a*b for a,b in zip(weights,[40,0,20,60,80])),
            'opacity':sum(a*b for a,b in zip(weights,[.5,.25,.75,1,.5])),
            'slice':winner+1,'events':['CENWS'[winner]+'0']}

# Each case is an independent F0 execution, so no historical event is scanned.
INPUTS={
    'seam_positive':(1,1e-6), 'seam_negative':(1,-1e-6),
    'tie_north':(1,1+1e-6), 'tie_east':(1,1-1e-6),
    'reverse_ray':(-1,0), 'negative_zero':(-0.0,-0.0),
    'radial_f0':(.3,.4), 'angle_f0':(1,math.tan(math.pi/8)),
    'f32_max':(3.4028234663852886e38,0), 'subnormal':(1.401298464324817e-45,0),
}

# Sentinel spellings are the temporary normalized interface, not raw JSON NaN.
ABNORMAL={
    'x_missing': (['Missing',1], (0,1)),
    'x_wrong_type': (['WrongType',1], (0,1)),
    'x_nan': (['NaN',1], (0,1)),
    'x_infinite': (['+Inf',1], (0,1)),
    'y_missing': ([1,'Missing'], (1,0)),
    'y_wrong_type': ([1,'WrongType'], (1,0)),
    'y_nan': ([1,'NaN'], (1,0)),
    'y_infinite': ([1,'+Inf'], (1,0)),
}

DURATIONS = {'C': 6, 'E': 8, 'N': 4, 'W': 6, 'S': 10}
BLEND_STEP = 4 / 15  # (1/60 s) / 0.0625 s


def pose(x, opacity, slice_id):
    return (x, opacity, slice_id)


def moving(step, raw, weights, dominant, sampled, events, *, names='CENWS', canvas=None):
    return {
        'input': raw, 'state': 'Move', 'tick': step, 'duration': 8,
        'tree': ('state', names, step, weights, dominant),
        'pose': sampled, 'canvas': canvas or sampled, 'events': events,
        'edge': None, 'started': False, 'completed': False, 'weight': None,
        'active': None, 'interrupted': None, 'frozen': None,
    }


def clock_pose(frames, source_tick, target_tick):
    return {'steps': frames, 'source_tick': source_tick, 'target_tick': target_tick,
            'weight': min(frames * BLEND_STEP, 1)}


def blend_pose(source, target, weight):
    sx, sa, sf = source
    tx, ta, tf = target
    return pose((1 - weight) * sx + weight * tx, (1 - weight) * sa + weight * ta,
                sf if weight < .5 else tf)


def stop_row(step, entered, events):
    target_tick = step - entered
    frames = target_tick + 1
    weight = min(frames * BLEND_STEP, 1)
    source = pose(40 + step % 6, .5, 1) if step < 9 else pose(step % 8, .25, 2)
    target = pose(100, 1, 6)
    sampled = blend_pose(source, target, weight)
    complete = weight == 1
    return {
        'input': [0, 0] if step < 9 else [1, 0],
        'state': 'StopClip', 'tick': target_tick, 'duration': 24,
        'tree': None if complete else ('source', 'CENWS', step,
                                       [1, 0, 0, 0, 0] if step < 9 else [0, 1, 0, 0, 0],
                                       'C' if step < 9 else 'E'),
        'pose': sampled, 'canvas': sampled, 'events': events,
        'edge': 'Move->StopClip', 'started': frames == 1, 'completed': complete, 'weight': weight,
        'active': None if complete else clock_pose(frames, step % 8, target_tick),
        'interrupted': None, 'frozen': None,
    }


def transition_cases():
    # Go is true from F1. Exit uses E's eight-tick period regardless of C's
    # six-tick loop. Events below are authored sequences, independent of math.
    center_events = {0: ['C0'], 2: ['C2'], 6: ['C6', 'C0']}
    stable = [moving(i, [0, 0], [1, 0, 0, 0, 0], 'C', pose(40 + i % 6, .5, 1),
                     center_events.get(i, [])) for i in range(8)]
    entering = [stop_row(i, 8, events) for i, events in enumerate((['C2', 'D0'], ['D1'], [], []), 8)]
    hard_cut = moving(0, [1, 0], [0, 1, 0, 0, 0], 'E', pose(0, .25, 2), ['E0'])
    hard_cut.update(edge='StopClip->Move', started=True, completed=True, weight='cut')

    # At F9 the previous edge is evaluated before it becomes the frozen source.
    frozen = pose(807 / 15, .65, 6)
    returning = []
    for tick in (0, 1):
        weight = (tick + 1) * BLEND_STEP
        target = pose(tick, .25, 2)
        row = moving(tick, [1, 0], [0, 1, 0, 0, 0], 'E', blend_pose(frozen, target, weight),
                     ['E0'] if tick == 0 else [])
        row.update(tree=('target', 'CENWS', tick, [0, 1, 0, 0, 0], 'E'),
                   edge='StopClip->Move', started=tick == 0, weight=weight, frozen=frozen,
                   active=clock_pose(tick + 1, None, tick),
                   interrupted=clock_pose(2, 1, 1) if tick == 0 else None)
        returning.append(row)
    return {
        'transition': stable + entering + [hard_cut],
        'exit_truncation': stable[:6] + [stop_row(6, 6, ['C6', 'D0'])],
        'interrupt': stable + entering[:1] + returning,
    }


def variant_cases():
    cases = {}
    inputs = {name: (list(value), value) for name, value in INPUTS.items()}
    inputs.update(ABNORMAL)
    inputs.update(radial=inputs['radial_f0'], angle=inputs['angle_f0'])
    for name, (raw, effective) in inputs.items():
        truth = case(*effective)
        cases[name] = [moving(0, raw, truth['weights'], truth['dominant'],
                              pose(truth['x'], truth['opacity'], truth['slice']), truth['events'])]
    cases['no_center_zero'] = [
        moving(0, [0, -0.0], [1, 0, 0, 0], 'E', pose(0, .25, 2), ['E0'], names='ENWS')]
    cases['wide_sector'] = [
        moving(0, [-1, -1], [.5, .5], 'E', pose(10, .5, 2), ['E0'], names='EN')]
    cases['missing_tracks'] = [
        moving(0, [0, 0], [1, 0, 0, 0, 0], 'C', pose(40, .5, 1), ['C0']),
        moving(1, [.5, 0], [.5, .5, 0, 0, 0], 'C', pose(21, .375, 1), []),
        moving(2, [1, 1], [0, .5, .5, 0, 0], 'E', pose(12, .5, 2), ['E2'], canvas=pose(12, .625, 2)),
        moving(3, [0, 1], [0, 0, 1, 0, 0], 'N', pose(23, .75, 3), [], canvas=pose(23, 1, 6)),
    ]
    cases.update(transition_cases())
    return cases
