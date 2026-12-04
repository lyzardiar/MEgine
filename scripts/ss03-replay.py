"""SS-03 offscreen reference-fallback replay against a supplied Player executable."""
import argparse
import hashlib
import json
import re
import shutil
import subprocess
from pathlib import Path
from PIL import Image, ImageChops

root = Path(__file__).resolve().parent.parent
p = argparse.ArgumentParser()
p.add_argument('--player', type=Path, required=True)
p.add_argument('--output', type=Path, required=True)
a = p.parse_args()
player, out = a.player.resolve(), a.output.resolve()
project = out / 'project'
out.mkdir(parents=True, exist_ok=True)
for name in ('canvas-sprite-swap', 'canvas-standard-controls', 'canvas-2d-mvp', 'canvas-render-modes'):
    src = root / 'assets' / name
    if src.exists(): shutil.copytree(src, project / 'assets' / name, dirs_exist_ok=True)
scene = (root / 'assets/canvas-sprite-swap/States.mscene.ron').read_text(encoding='utf-8')
slot = 'normal: Some((guid: None, path: "assets/canvas-sprite-swap/states.png", slice_id: 1))'
assert scene.count(slot) == 1
cases = {
    'author': ('', 'author image'),
    'missing_path': ('normal: Some((guid: None, path: "assets/canvas-sprite-swap/ss03-missing.png", slice_id: 1))', 'author image'),
    'invalid_slice': ('normal: Some((guid: None, path: "assets/canvas-sprite-swap/states.png", slice_id: 999))', 'author image'),
    'available': (slot, 'states.png slice 1'),
}
box = (900, 190, 940, 210)
rows = []
for name, (replacement, expected) in cases.items():
    text = scene.replace(slot + ', ', replacement + (', ' if replacement else ''))
    rel = f'assets/canvas-sprite-swap/ss03-{name}.mscene.ron'
    (project / rel).write_text(text, encoding='utf-8')
    png = out / f'ss03-{name}.png'
    cmd = [str(player), '--project', str(project), '--scene', rel, '--width', '1280', '--height', '720', '--frames', '0', '--headless-capture', str(png)]
    result = subprocess.run(cmd, cwd=root, capture_output=True, text=True, encoding='utf-8', errors='replace')
    log = result.stdout + result.stderr
    (out / f'ss03-{name}.log').write_text(log, encoding='utf-8')
    row = {'case': name, 'command': cmd, 'expected_reference': expected, 'input': 'initial', 'events': [s for s in log.splitlines() if s.startswith(('Canvas click:', 'Canvas toggle:'))], 'exit': result.returncode, 'roi': list(box)}
    if result.returncode == 0 and png.exists():
        image = Image.open(png).convert('RGBA').crop(box)
        row['rgba_sha256'] = hashlib.sha256(image.tobytes()).hexdigest()
        row['rgba_center'] = list(image.getpixel((20, 10)))
    rows.append(row)
    if result.returncode: break
if len(rows) == len(cases) and all(row['exit'] == 0 for row in rows):
    baseline = Image.open(out / 'ss03-author.png').convert('RGBA').crop(box)
    for row in rows:
        image = Image.open(out / f"ss03-{row['case']}.png").convert('RGBA').crop(box)
        diff = list(ImageChops.difference(baseline, image).getdata())
        row['different_pixels_from_author'] = sum(pixel != (0, 0, 0, 0) for pixel in diff)
        row['pass'] = (row['different_pixels_from_author'] > 0) if row['case'] == 'available' else (row['different_pixels_from_author'] == 0)
if len(rows) == len(cases) and not rows[-1].get('pass', False):
    for row in rows[:-1]:
        row['pass'] = False
        row['inconclusive'] = 'positive control did not render the available slice'
report = {'player_sha256': hashlib.sha256(player.read_bytes()).hexdigest(), 'rows': rows}
(out / 'ss03-report.json').write_text(json.dumps(report, indent=2) + '\n', encoding='utf-8')
for row in rows: print(f"{row['case']}: exit={row['exit']} pass={row.get('pass', False)} expected={row['expected_reference']}")
raise SystemExit(0 if len(rows) == len(cases) and all(row.get('pass', False) for row in rows) else 1)
