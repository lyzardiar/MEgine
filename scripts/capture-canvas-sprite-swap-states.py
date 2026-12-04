"""Capture each prefix of the fixed SpriteSwap input for candidate inspection."""
from pathlib import Path
from PIL import Image
import argparse
import hashlib
import json
import re
import shutil
import subprocess

ROOT = Path.cwd()
SOURCE = ROOT / 'assets/canvas-sprite-swap'
ROIS = {'button': [600, 180, 960, 260], 'toggle_target': [84, 500, 108, 524], 'toggle_check': [89, 505, 103, 519]}
parser = argparse.ArgumentParser()
parser.add_argument('--player', type=Path, required=True)
parser.add_argument('--project', type=Path, required=True)
parser.add_argument('--output', type=Path, required=True)
args = parser.parse_args()
player, project, output = args.player.resolve(), args.project.resolve(), args.output.resolve()
output.mkdir(parents=True, exist_ok=True)
dest = project / 'assets/canvas-sprite-swap'
dest.mkdir(parents=True, exist_ok=True)
for name in ('States.mscene.ron', 'States.mscene.ron.meta', 'states.png', 'states.png.meta', 'states.spriteatlas.ron', 'states.spriteatlas.ron.meta'):
    shutil.copyfile(SOURCE / name, dest / name)
events = [re.sub(r'\s*//.*', '', line).strip().rstrip(',') for line in (SOURCE / 'legacy-events.ron').read_text(encoding='utf-8').splitlines() if re.match(r'\s*(Move|Press|Release|KeyDown|KeyUp|FocusLost)', line)]
assert len(events) == 13
rows = []
for step in range(len(events) + 1):
    replay = output / f'prefix-{step:02}.ron'
    replay.write_text('[\n' + ''.join(f'    {event},\n' for event in events[:step]) + ']\n', encoding='utf-8')
    png = output / f'step-{step:02}.png'
    cmd = [str(player), '--project', str(project), '--scene', 'assets/canvas-sprite-swap/States.mscene.ron', '--width', '1280', '--height', '720', '--headless-capture', str(png)]
    cmd += ['--canvas-event-script', str(replay)] if step else ['--frames', '0']
    result = subprocess.run(cmd, cwd=ROOT, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, encoding='utf-8', errors='replace')
    (output / f'step-{step:02}.log').write_text(result.stdout, encoding='utf-8')
    if result.returncode:
        raise RuntimeError(f'step {step}: player exit {result.returncode}; see log')
    image = Image.open(png).convert('RGBA')
    rows.append({'step': step, 'event': events[step - 1] if step else 'initial', 'events': [line for line in result.stdout.splitlines() if line.startswith(('Canvas click:', 'Canvas toggle:'))], 'roi': {name: {'box': box, 'rgba_sha256': hashlib.sha256(image.crop(box).tobytes()).hexdigest()} for name, box in ROIS.items()}})
(output / 'observations.json').write_text(json.dumps({'player_sha256': hashlib.sha256(player.read_bytes()).hexdigest(), 'scene_sha256': hashlib.sha256((SOURCE / 'States.mscene.ron').read_bytes()).hexdigest(), 'rows': rows}, indent=2) + '\n', encoding='utf-8')
print(f'Captured {len(rows)} SpriteSwap steps; observations require independent truth comparison')
