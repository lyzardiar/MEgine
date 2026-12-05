"""Independent F0 reference cases for BT2D-04 (never read actual trace data)."""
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
