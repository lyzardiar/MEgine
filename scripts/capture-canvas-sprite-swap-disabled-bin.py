"""Generate legacy disabled BINs with the frozen Editor and compare Player ROIs."""
from pathlib import Path
from PIL import Image, ImageChops
import hashlib
import json
import os
import shutil
import subprocess

ROOT = Path.cwd()
OUT = ROOT / 'tmp/docs-artifacts/sprite-swap-legacy-disabled-bin'
BASE = ROOT / 'tmp/docs-artifacts/testing-batches/canvas-standard-controls/editor/project'
EDITOR = Path(os.environ['CARGO_TARGET_DIR']) / 'release/me-editor.exe'
PLAYER = Path(os.environ['CARGO_TARGET_DIR']) / 'release/me-player.exe'
ROIS = {'button': [600, 180, 960, 260], 'toggle_target': [84, 500, 108, 524], 'toggle_check': [89, 505, 103, 519]}


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


assert sha(EDITOR) == '0dd766d04bf054572b8f12bf3bf279f6d73f6463e8b904149699b3ac0d95d70c'
assert sha(PLAYER) == '1c0891af7f6b3ab77be89957c03933e0711d465fdec7ce6032bd229e7a30f313'
OUT.mkdir(parents=True, exist_ok=True)
rows = []
for on in (0, 1):
    work = OUT / f'case-{on}'
    for pack in ('canvas-standard-controls', 'canvas-2d-mvp', 'canvas-render-modes'):
        shutil.copytree(ROOT / 'assets' / pack, work / 'assets' / pack, dirs_exist_ok=True)
    scene = BASE / f'assets/canvas-standard-controls/scenes/LegacyDisabled-{on}.mscene.ron'
    assert scene.is_file(), 'run capture-canvas-sprite-swap-disabled-legacy.py first'
    shutil.copyfile(scene, work / 'assets/canvas-standard-controls/scenes/Main.mscene.ron')
    verify = work / 'verify'
    run = subprocess.run([str(EDITOR), '--nographics', '--verify-canvas-standard-controls', str(verify)], cwd=work, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, encoding='utf-8', errors='replace')
    (OUT / f'editor-{on}.log').write_text(run.stdout, encoding='utf-8')
    archive = verify / 'Main-roundtrip.mscene.bin'
    if not archive.is_file():
        raise RuntimeError(f'legacy Editor did not produce BIN, exit {run.returncode}; see editor-{on}.log')
    project = verify / 'project'
    relative = f'assets/canvas-standard-controls/scenes/LegacyDisabled-{on}.mscene.bin'
    shutil.copyfile(archive, project / relative)
    png = OUT / f'bin-{on}.png'
    capture = subprocess.run([str(PLAYER), '--project', str(project), '--scene', relative, '--width', '1280', '--height', '720', '--frames', '0', '--headless-capture', str(png)], cwd=ROOT, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, encoding='utf-8', errors='replace')
    (OUT / f'player-{on}.log').write_text(capture.stdout, encoding='utf-8')
    if capture.returncode:
        raise RuntimeError(f'legacy BIN Player exit {capture.returncode}; see player-{on}.log')
    a = Image.open(ROOT / f'tmp/docs-artifacts/sprite-swap-legacy-disabled/disabled-{on}.png').convert('RGBA')
    b = Image.open(png).convert('RGBA')
    roi = {}
    for name, box in ROIS.items():
        left, right = a.crop(box), b.crop(box)
        pixels = list(ImageChops.difference(left, right).getdata())
        roi[name] = {'box': box, 'different_pixels': sum(p != (0, 0, 0, 0) for p in pixels), 'max_channel_delta': max(map(max, pixels), default=0), 'bin_rgba_sha256': hashlib.sha256(right.tobytes()).hexdigest()}
    rows.append({'step': f'disabled-{on}-initial', 'editor_exit': run.returncode, 'bin_sha256': sha(archive), 'bin_path': str(archive.relative_to(ROOT)), 'roi': roi})
    if any(value['different_pixels'] for value in roi.values()):
        raise RuntimeError(f'disabled-{on} RON/BIN ROI mismatch: {roi}')
(OUT / 'comparison.json').write_text(json.dumps(rows, indent=2) + '\n', encoding='utf-8')
print('Legacy disabled RON/BIN: 2 states, 6 ROIs, 0 differing pixels; Editor full verification exits:', [row['editor_exit'] for row in rows])
