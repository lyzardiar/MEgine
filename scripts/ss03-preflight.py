"""SS-03 input and implementation preflight; never substitutes for runtime replay."""
import hashlib
import json
import re
import subprocess
from pathlib import Path
from PIL import Image

root = Path(__file__).resolve().parent.parent
assets = root / 'assets/canvas-sprite-swap'
checks = []

def check(name, passed, detail):
    checks.append({'name': name, 'passed': passed, 'detail': detail})
    print(f"{'PASS' if passed else 'FAIL'} {name}: {detail}")

for commit in ('466d32b', '168320e'):
    result = subprocess.run(['git', 'merge-base', '--is-ancestor', commit, 'HEAD'], cwd=root)
    check(f'candidate includes {commit}', result.returncode == 0, f'git exit {result.returncode}')

for name in ('States.mscene.ron', 'legacy-events.ron', 'Legacy.mscene.bin', 'LegacyDisabled-0.mscene.bin', 'LegacyDisabled-1.mscene.bin'):
    path = f'assets/canvas-sprite-swap/{name}'
    old = subprocess.run(['git', 'show', f'74311f3:{path}'], cwd=root, capture_output=True, check=True).stdout
    current = (root / path).read_bytes()
    check(f'74311f3 {name}', current == old, f'sha256={hashlib.sha256(current).hexdigest()}')

truth = (assets / 'source-rgba.txt').read_text(encoding='utf-8')
image = Image.open(assets / 'states.png').convert('RGBA')
rows = re.findall(r'slice_id=(\d+) name=\w+ rect=\[(\d+),(\d+),(\d+),(\d+)\] rgba=\[([\d,]+)\]', truth)
check('slice truth count', len(rows) == 15, f'{len(rows)} slices')
meta = (assets / 'states.png.meta').read_text(encoding='utf-8')
atlas = (assets / 'states.spriteatlas.ron').read_text(encoding='utf-8')
for sid, x, y, w, h, rgba in rows:
    x, y, w, h = map(int, (x, y, w, h))
    expected = tuple(map(int, rgba.split(',')))
    crop = image.crop((x, y, x + w, y + h))
    pixels = set(crop.getdata())
    metadata = f'(id: {sid},' in meta and f'slice_id: {sid})' in atlas
    check(f'slice {sid}', pixels == {expected} and metadata, f'rgba={expected}; metadata={metadata}')

out = root / 'tmp/docs-artifacts/ss03-preflight.json'
out.parent.mkdir(parents=True, exist_ok=True)
out.write_text(json.dumps({'head': subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=root, text=True).strip(), 'checks': checks, 'runtime_replay': 'not executed'}, indent=2) + '\n', encoding='utf-8')
print(f'report: {out.relative_to(root)}; runtime replay not executed')
raise SystemExit(0 if all(c['passed'] for c in checks) else 1)
