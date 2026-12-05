"""Audit Overlay frames using authored replay state and source-pixel truth."""
import argparse
import importlib.util
import json
from pathlib import Path
from PIL import Image

# Each row: step, Button slice, Toggle slice, Toggle on, RadioOld on,
# RadioNext slice, RadioNext on, Mask slice. This table follows the fixed
# input sequence and expected state/callback transitions, never sampled frames.
ROWS = '''
initial 1 6 0 1 6 0 16
button-hover 2 6 0 1 6 0 16
button-press 4 6 0 1 6 0 16
button-release 3 6 0 1 6 0 16
button-focus 3 6 0 1 6 0 16
off-hover 3 7 0 1 6 0 16
off-press 1 9 0 1 6 0 16
off-focus 1 8 0 1 6 0 16
turn-on-press 1 9 0 1 6 0 16
turn-on 1 13 1 1 6 0 16
on-focus-away 1 13 1 1 6 0 16
other-press 4 13 1 1 6 0 16
other-release 3 11 1 1 6 0 16
on-pointer-hover 3 12 1 1 6 0 16
on-press 1 14 1 1 6 0 16
on-focus 1 13 1 1 6 0 16
on-disable-press 1 13 1 1 6 0 16
on-disabled 5 15 1 1 6 0 16
enable-press 5 15 1 1 6 0 16
enabled 1 11 1 1 6 0 16
toggle-again 1 14 1 1 6 0 16
turn-off 1 8 0 1 6 0 16
keyboard 1 14 1 1 6 0 16
keyboard-up 1 13 1 1 6 0 16
pad 1 9 0 1 6 0 16
pad-up 1 8 0 1 6 0 16
off-disable-press 1 8 0 1 6 0 16
off-disabled 5 10 0 1 6 0 16
enable-again-press 5 10 0 1 6 0 16
enable-again 1 6 0 1 6 0 16
radio-press 1 6 0 1 9 0 16
radio-arbitration 1 6 0 0 13 1 16
mask-hole-hover 1 6 0 0 13 1 16
mask-hole-press 1 6 0 0 11 1 16
mask-hole-release 1 6 0 0 11 1 16
mask-solid-hover 1 6 0 0 11 1 2
mask-swap-to-hole 1 6 0 0 11 1 16
mask-solid-hover-again 1 6 0 0 11 1 2
mask-solid-press 1 6 0 0 11 1 4
mask-solid-release 1 6 0 0 11 1 16
cancel-press 4 6 0 0 11 1 16
cancel 1 6 0 0 11 1 16
'''
COLORS = {1:(255,0,0), 2:(0,255,0), 3:(0,0,255), 4:(255,255,0), 5:(255,0,255),
          6:(0,255,255), 7:(255,128,0), 8:(128,0,255), 9:(0,128,255), 10:(128,255,0),
          11:(255,0,128), 12:(0,255,128), 13:(128,128,255), 14:(255,128,128),
          15:(128,255,255), 16:(255,255,255)}
BOXES = {'Button':(26,30,34,38), 'Toggle':(98,30,104,38), 'ToggleCheck':(110,34,124,42),
         'RadioOld':(168,30,176,38), 'RadioNext':(228,30,236,38), 'Mask':(26,86,34,94),
         'MaskChild':(26,108,34,114), 'MaskHole':(58,108,66,114)}
BLACK, WHITE, MAGENTA = (0,0,0,255), (255,255,255,255), (255,0,255,255)


def rgba(index):
    return (*COLORS[index], 255)


def disabled_check_truth():
    # ordered_quad.wgsl decodes tint and sprite to linear before straight-alpha
    # blending; the sRGB target encodes the white check over opaque slice 15.
    def decode(c):
        return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4
    def encode(c):
        return 12.92 * c if c <= 0.0031308 else 1.055 * c ** (1 / 2.4) - 0.055
    tint, alpha, background = (0.55, 0.55, 0.58), 0.65, COLORS[15]
    return tuple(round(255 * encode(decode(t) * alpha + decode(b / 255) * (1 - alpha)))
                 for t, b in zip(tint, background)) + (255,)


def matrix_truth():
    result = {}
    for line in ROWS.strip().splitlines():
        step, *values = line.split()
        button, toggle, on, old_on, next_slice, next_on, mask = map(int, values)
        # Same-image radio targets disappear when off; separate ToggleCheck is
        # white when on and otherwise reveals the target underneath.
        # Separate disabled graphic uses the authored default disabled tint
        # (0.55, 0.55, 0.58, 0.65), alpha-composited over slice 15.
        disabled_check = disabled_check_truth()
        result[step] = {'Button':rgba(button), 'Toggle':rgba(toggle),
                        'ToggleCheck':disabled_check if on and toggle == 15 else WHITE if on else rgba(toggle),
                        'RadioOld':rgba(11) if old_on else BLACK,
                        'RadioNext':rgba(next_slice) if next_on else BLACK,
                        'Mask':rgba(mask), 'MaskChild':MAGENTA,
                        'MaskHole':rgba(mask) if mask in (2,4) else BLACK}
    return result


def audit(root, missing_path):
    truth = matrix_truth()
    failures, checked = [], []
    missing = json.loads(missing_path.read_text(encoding='utf-8-sig'))['fixed_truth_missing']
    spec = importlib.util.spec_from_file_location('fallback_audit', Path(__file__).with_name('audit-canvas-sprite-swap-fallback.py'))
    fallback = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(fallback)
    lookup = {'matrix': truth, 'fallback': fallback.TRUTH}
    boxes = {'matrix': BOXES, 'fallback': fallback.BOXES}
    steps = {'matrix': list(truth), 'fallback': list(fallback.STEPS)}
    expected_keys = {(case, step, roi) for case, entries in lookup.items() for step, rois in entries.items() for roi in rois}
    targets = [(row['case'], row['step'], roi) for row in missing for roi in row['rois']]
    report = json.loads((root / 'report.json').read_text(encoding='utf-8-sig'))
    reported_missing = {(case, row['step'], name) for case, data in report['cases'].items()
                        for row in data['steps'] for name, region in row['roi'].items() if 'truth' not in region}
    if set(targets) != reported_missing:
        failures.append('missing list does not match the replay report')
    if len(targets) != 207 or len(set(targets)) != 207:
        failures.append('missing list must contain exactly 207 distinct groups')
    for target in targets:
        if target not in expected_keys:
            failures.append(f'{target[0]}/{target[1]}/{target[2]}: no independent truth')
    # Audit every matrix ROI as well: notably keyboard/Toggle already had a
    # fixed comparison and must remain a real failure in the resulting report.
    matrix_targets = [('matrix', step, roi) for step, rois in truth.items() for roi in rois]
    work = matrix_targets + [target for target in targets if target[0] != 'matrix']
    for case, step, roi in work:
        if (case, step, roi) not in expected_keys:
            failures.append(f'{case}/{step}/{roi}: no independent truth')
            continue
        index = steps[case].index(step)
        expected, box = lookup[case][step][roi], boxes[case][roi]
        for host in ('editor', 'player'):
            path = root / case / host / f'step-{index:02}.png'
            try:
                with Image.open(path) as image:
                    if image.size != (320, 180):
                        raise ValueError(f'wrong frame size {image.size}')
                    crop = image.convert('RGBA').crop(box)
                    diffs = [max(abs(a-b) for a,b in zip(pixel, expected)) for pixel in crop.getdata()]
                count, delta = sum(value != 0 for value in diffs), max(diffs)
                if count:
                    failures.append(f'{case}/{step}/{roi}/{host}: {count} pixels differ, max delta {delta}')
                checked.append({'case':case, 'step':step, 'roi':roi, 'box':box, 'host':host,
                                'expected_rgba':expected, 'different_pixels':count, 'max_channel_delta':delta,
                                'source': ('scripts/verify-canvas-sprite-swap.py fixture and replay; scripts/audit-canvas-sprite-swap-overlay.py ROWS/COLORS/BOXES; crates/me-gpu/src/ordered_quad.wgsl linear blend' if case == 'matrix' else 'scripts/audit-canvas-sprite-swap-fallback.py TRUTH/BOXES')})
            except (OSError, ValueError) as error:
                failures.append(f'{case}/{step}/{roi}/{host}: {error}')
    return {'missing_groups':len(targets), 'truth_groups':len(set(targets) & expected_keys),
            'comparisons':len(checked), 'failures':failures, 'checks':checked}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('matrix_dir', type=Path)
    parser.add_argument('release_audit', type=Path)
    parser.add_argument('--output', type=Path)
    args = parser.parse_args()
    result = audit(args.matrix_dir, args.release_audit)
    if args.output:
        args.output.parent.mkdir(parents=True, exist_ok=True)
        args.output.write_text(json.dumps(result, indent=2) + '\n', encoding='utf-8')
    print(json.dumps({k:v for k,v in result.items() if k != 'checks'}))
    raise SystemExit(bool(result['failures']))
