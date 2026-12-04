"""Check fixed SS-02 source/slot truth; this does not verify rendered pixels."""
from pathlib import Path
import re
from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
ASSETS = ROOT / 'assets/canvas-sprite-swap'
STATES = ('normal', 'hovered', 'focused', 'pressed', 'disabled')
RGBA = ((255, 0, 0, 255), (0, 255, 0, 255), (0, 0, 255, 255), (255, 255, 0, 255), (255, 0, 255, 255),
        (0, 255, 255, 255), (255, 128, 0, 255), (128, 0, 255, 255), (0, 128, 255, 255), (128, 255, 0, 255),
        (255, 0, 128, 255), (0, 255, 128, 255), (128, 128, 255, 255), (255, 128, 128, 255), (128, 255, 255, 255))

scene = (ASSETS / 'States.mscene.ron').read_text(encoding='utf-8')
atlas = (ASSETS / 'states.spriteatlas.ron').read_text(encoding='utf-8')
meta = (ASSETS / 'states.png.meta').read_text(encoding='utf-8')
image = Image.open(ASSETS / 'states.png').convert('RGBA')
assert image.size == (240, 16), f'unexpected image size: {image.size}'
button = next(line for line in scene.splitlines() if 'ui_button: Some((transition: SpriteSwap' in line)
toggle = next(line for line in scene.splitlines() if 'ui_toggle: Some((transition: SpriteSwap' in line)
toggle_shared, toggle_on = toggle.split('on_sprites:', 1)
groups = {'Button': button, 'Toggle Off': toggle_shared, 'Toggle On': toggle_on}
for group, offset in (('Button', 1), ('Toggle Off', 6), ('Toggle On', 11)):
    for index, state in enumerate(STATES):
        slice_id = offset + index
        slot = rf'{state}: Some\(\(guid: None, path: "assets/canvas-sprite-swap/states\.png", slice_id: {slice_id}\)\)'
        assert len(re.findall(slot, groups[group])) == 1, f'{group} {state}: missing or duplicated scene slot'
        assert len(re.findall(rf'slice_id: {slice_id}\)', atlas)) == 1, f'{group} {state}: atlas entry'
        assert re.search(rf'id: {slice_id}, name: "[^"]+", rect_px: \({index * 16 + (offset - 1) * 16}, 0, 16, 16\)', meta), f'{group} {state}: slice rectangle'
        pixels = set(image.crop(((slice_id - 1) * 16, 0, slice_id * 16, 16)).getdata())
        assert pixels == {RGBA[slice_id - 1]}, f'{group} {state}: source RGBA {pixels}'
print('PASS: 15 state slots, atlas entries, slice rectangles and source RGBA; rendered ROI and replay NOT checked')
