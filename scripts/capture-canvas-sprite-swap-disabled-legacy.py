"""Capture pre-SpriteSwap ColorTint disabled baselines from the frozen legacy player."""
from pathlib import Path
from PIL import Image
import hashlib
import json
import os
import subprocess

ROOT = Path.cwd()
OUT = ROOT / 'tmp/docs-artifacts/sprite-swap-legacy-disabled'
PROJECT = ROOT / 'tmp/docs-artifacts/testing-batches/canvas-standard-controls/editor/project'
PLAYER = Path(os.environ['CARGO_TARGET_DIR']) / 'release/me-player.exe'
EXPECTED_PLAYER = '1c0891af7f6b3ab77be89957c03933e0711d465fdec7ce6032bd229e7a30f313'
EXPECTED_SCENE = '5a1d6c1a1c83b64138d4d3f2ee887f69ad357d20fc502b8189ff9814b165f0cf'
ROIS = {'button': [600, 180, 960, 260], 'toggle_target': [84, 500, 108, 524], 'toggle_check': [89, 505, 103, 519]}


def digest(data):
    return hashlib.sha256(data).hexdigest()


assert digest(PLAYER.read_bytes()) == EXPECTED_PLAYER, 'legacy Player binary changed'
source = (ROOT / 'assets/canvas-standard-controls/scenes/Main.mscene.ron').read_bytes()
assert digest(source) == EXPECTED_SCENE, 'legacy scene changed'
assert PROJECT.is_dir(), 'prepare the standard controls editor project first'
OUT.mkdir(parents=True, exist_ok=True)
rows = []
for on in (False, True):
    scene = source.decode('utf-8')
    old_toggle = 'ui_toggle: Some((is_on: false, group: Unassigned, graphic: Entity(92)'
    new_toggle = f'ui_toggle: Some((interactable: false, is_on: {str(on).lower()}, group: Unassigned, graphic: Entity(92)'
    old_button = 'ui_button: Some((on_click: SetText(target_name: "Under_Echo"'
    new_button = 'ui_button: Some((interactable: false, on_click: SetText(target_name: "Under_Echo"'
    assert scene.count(old_toggle) == scene.count(old_button) == 1
    scene = scene.replace(old_toggle, new_toggle).replace(old_button, new_button)
    relative = f'assets/canvas-standard-controls/scenes/LegacyDisabled-{int(on)}.mscene.ron'
    path = PROJECT / relative
    path.write_text(scene, encoding='utf-8', newline='\n')
    png = OUT / f'disabled-{int(on)}.png'
    command = [str(PLAYER), '--project', str(PROJECT), '--scene', relative, '--width', '1280', '--height', '720', '--frames', '0', '--headless-capture', str(png)]
    result = subprocess.run(command, cwd=ROOT, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, encoding='utf-8', errors='replace')
    (OUT / f'disabled-{int(on)}.log').write_text(result.stdout, encoding='utf-8')
    if result.returncode:
        raise RuntimeError(f'disabled={on}: exit {result.returncode}; see {OUT}')
    image = Image.open(png).convert('RGBA')
    rows.append({'step': f'disabled-{int(on)}-initial', 'toggle_on': on, 'scene_sha256': digest(path.read_bytes()), 'roi': {name: {'box': box, 'rgba_sha256': digest(image.crop(box).tobytes())} for name, box in ROIS.items()}})
(OUT / 'disabled-truth.json').write_text(json.dumps({'player_sha256': EXPECTED_PLAYER, 'source_scene_sha256': EXPECTED_SCENE, 'size': [1280, 720], 'rows': rows}, indent=2) + '\n', encoding='utf-8')
print(f'Captured {len(rows)} legacy disabled frames; RGBA ROI hashes in {OUT / "disabled-truth.json"}')
