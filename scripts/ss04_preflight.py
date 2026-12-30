"""Read-only SS-04 prerequisite audit; it does not run the acceptance replay."""
from pathlib import Path
import re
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
importer = (root / 'crates/me-scene-importer/src/format/binary.rs').read_text(encoding='utf-8')
schema_version = re.search(r'pub const SCENE_SCHEMA_VERSION: u32 = (\d+);', schema)
current_magic = re.search(r'const SCENE_BIN_MAGIC: &\[u8; 8\] = b"((?:MSCENE\d{2}|MSCEN\d{3}))";', binary)
version = int(schema_version[1]) if schema_version else 0
expected_magic = f'MSCENE{version:02d}' if version < 100 else f'MSCEN{version:03d}'
checks = {
    'baseline_168320e_ancestor': base,
    'current_schema_matches_binary_magic': bool(version >= 54 and current_magic and expected_magic == current_magic[1]),
    'binary_reads_54': 'b"MSCENE54"' in importer and 'bytes.strip_prefix(SCENE_BIN_MAGIC_V54)' in importer,
    'inspector_entry_tracked': tracked and entry.is_file(),
    'source_atlas_present': (root / 'assets/canvas-sprite-swap/states.spriteatlas.ron').is_file(),
    'source_texture_present': (root / 'assets/canvas-sprite-swap/states.png').is_file(),
}
print(f'HEAD {head}')
for key, ok in checks.items():
    print(f'{key}: {"PASS" if ok else "FAIL"}')
print('SS-04 replay: NOT RUN (prerequisite audit only)')
sys.exit(0 if all(checks.values()) else 1)
