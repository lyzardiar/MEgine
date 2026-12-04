"""Read-only SS-04 prerequisite audit; it does not run the acceptance replay."""
from pathlib import Path
import subprocess
import sys

root = Path(__file__).resolve().parent.parent

def git(*args):
    return subprocess.run(['git', '-C', str(root), *args], capture_output=True, text=True)

head = git('rev-parse', 'HEAD').stdout.strip()
base = git('merge-base', '--is-ancestor', '168320e', 'HEAD').returncode == 0
entry = root / 'crates/me-editor/src/inspector_canvas_sprite_swap.rs'
tracked = git('ls-files', '--error-unmatch', str(entry.relative_to(root))).returncode == 0
schema = (root / 'crates/me-scene/src/format.rs').read_text(encoding='utf-8')
binary = (root / 'crates/me-scene/src/format/binary.rs').read_text(encoding='utf-8')
checks = {
    'baseline_168320e_ancestor': base,
    'schema_54': 'pub const SCENE_SCHEMA_VERSION: u32 = 54;' in schema,
    'binary_magic_54': 'b"MSCENE54"' in binary,
    'inspector_entry_tracked': tracked and entry.is_file(),
    'source_atlas_present': (root / 'assets/canvas-sprite-swap/states.spriteatlas.ron').is_file(),
    'source_texture_present': (root / 'assets/canvas-sprite-swap/states.png').is_file(),
}
print(f'HEAD {head}')
for key, ok in checks.items():
    print(f'{key}: {"PASS" if ok else "FAIL"}')
print('SS-04 replay: NOT RUN (prerequisite audit only)')
sys.exit(0 if all(checks.values()) else 1)
