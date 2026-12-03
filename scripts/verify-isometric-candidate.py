"""Run the available isometric candidate probes in a temporary evidence directory."""
import argparse
import hashlib
import json
import shutil
import subprocess
import sys
import uuid
from pathlib import Path
from PIL import Image
from isometric_truth import A1, B_CELLS, B_CHUNKS, C1

ROOT = Path(__file__).resolve().parents[1]
SCENE = 'assets/tilemap-topologies/scenes/Isometric.mscene.ron'


def checked(run, label, args):
    result = subprocess.run([str(arg) for arg in args], cwd=ROOT, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    (run / (label + '.log')).write_bytes(result.stdout)
    if result.returncode:
        raise ValueError(f'{label} exited {result.returncode}; see {run / (label + ".log")}')


def reconcile_report(path):
    report = json.loads(path.read_text(encoding='utf-8'))
    points = report['a1']
    if len(points) != len(A1):
        raise ValueError(f'A1 expected {len(A1)} results, got {len(points)}')
    for number, (actual, (point, cell, chunk, index)) in enumerate(zip(points, A1), 1):
        expected = {'point': list(point), 'cell': list(cell), 'chunk': list(chunk), 'index': index,
                    'world_point': [4 - 2 * point[1], -3 + 1.5 * point[0]],
                    'world_cell': list(cell), 'world_chunk': list(chunk), 'world_index': index}
        if any(actual.get(key) != value for key, value in expected.items()):
            raise ValueError(f'A1-{number:02}: expected {expected}, got {actual}')
    stroke = report['stroke']
    expected_chunks = [[list(key), value] for key, value in sorted(B_CHUNKS.items())]
    if stroke.get('cells') != [list(cell) for cell in B_CELLS] or sorted(stroke.get('chunks', [])) != expected_chunks:
        raise ValueError('B stroke cells or chunk distribution differ')
    for key, expected in {'patch_count': 1, 'undo_chunks': 0, 'redo_chunks': 4, 'redo_cells': 34,
                          'erased_chunks': 3, 'erased_cells': 33, 'saved_chunks': 3, 'saved_cells': 33,
                          'noop_history_delta': 0, 'cancel_history_delta': 0, 'noop_dirty': False,
                          'cancel_dirty': False, 'save_hash_equal': True}.items():
        if stroke.get(key) != expected:
            raise ValueError(f'B {key}: expected {expected}, got {stroke.get(key)}')
    for case in ('far', 'north', 'corner'):
        if report.get('uploaded_chunks', {}).get(case) != 0:
            raise ValueError(f'{case}: uploaded_chunks must be 0')


def reconcile_images(case, paths):
    images = []
    for path in paths:
        with Image.open(path) as source:
            if source.size != (320, 180):
                raise ValueError(f'{path}: expected 320x180, got {source.size}')
            images.append(source.convert('RGBA').copy())
    for path, image in zip(paths, images):
        for point, rgb in C1[case]:
            expected = tuple(bytes.fromhex(rgb)) + (255,)
            if image.getpixel(point) != expected:
                raise ValueError(f'{path}: {point}: expected {expected}, got {image.getpixel(point)}')
    reference = list(images[0].getdata())
    for path, image in zip(paths[1:], images[1:]):
        differences = sum(a != b for a, b in zip(reference, image.getdata()))
        print(f'{case} {path.name}: differing RGBA pixels={differences}')
        if differences:
            raise ValueError(f'{path}: {differences} differing pixels')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--fixture-only', action='store_true')
    for role in ('editor', 'player', 'cli'):
        parser.add_argument('--' + role, type=Path)
    parser.add_argument('--evidence-root', type=Path, default=ROOT / 'tmp/docs-artifacts/testing-batches/tilemap-topologies')
    args = parser.parse_args()
    fixture = subprocess.run([sys.executable, '-B', str(ROOT / 'scripts/verify-isometric-fixture.py')], cwd=ROOT)
    if fixture.returncode:
        return fixture.returncode
    if args.fixture_only:
        return 0
    if not all((args.editor, args.player, args.cli)):
        parser.error('provide --editor, --player and --cli, or use --fixture-only')
    binaries = {role: getattr(args, role).resolve() for role in ('editor', 'player', 'cli')}
    for role, binary in binaries.items():
        if not binary.is_file():
            print(f'{role} candidate missing: {binary}', file=sys.stderr)
            return 1
    run = args.evidence_root.resolve() / uuid.uuid4().hex
    run.mkdir(parents=True)
    hashes = {role: hashlib.sha256(path.read_bytes()).hexdigest() for role, path in binaries.items()}
    (run / 'hashes.txt').write_text(''.join(f'{role} {binaries[role]} {digest}\n' for role, digest in hashes.items()), encoding='utf-8')
    print(f'evidence={run}', flush=True)
    editor_dir = run / 'editor'
    checked(run, 'editor', [binaries['editor'], '--nographics', '--verify-tilemap-topologies', editor_dir])
    reconcile_report(editor_dir / 'isometric-report.json')
    for case in C1:
        original = editor_dir / ('project' if case == 'default' else f'cases/{case}/project')
        project = run / 'projects' / case
        shutil.copytree(original, project)
        if case == 'default':
            fixture = ROOT / 'assets/tilemap-topologies'
            for authored in fixture.rglob('*'):
                if authored.is_file():
                    copied = project / 'assets/tilemap-topologies' / authored.relative_to(fixture)
                    if not copied.is_file() or copied.read_bytes() != authored.read_bytes():
                        raise ValueError(f'default project fixture differs: {copied}')
        source = run / f'{case}-source.png'
        atlas = run / f'{case}-atlas.png'
        checked(run, f'{case}-source', [binaries['player'], '--project', project, '--scene', SCENE,
                                       '--width', '320', '--height', '180', '--headless-capture', source])
        checked(run, f'{case}-cook', [binaries['cli'], 'cook', project])
        checked(run, f'{case}-atlas', [binaries['player'], '--project', project, '--scene', SCENE,
                                      '--width', '320', '--height', '180', '--headless-capture', atlas])
        missing_original = editor_dir / ('missing-page/project' if case == 'default' else f'cases/{case}/missing-page/project')
        missing_project = run / 'projects' / f'{case}-missing-page'
        shutil.copytree(missing_original, missing_project)
        missing = run / f'{case}-missing-page.png'
        checked(run, f'{case}-missing-page', [binaries['player'], '--project', missing_project, '--scene', SCENE,
                                             '--width', '320', '--height', '180', '--headless-capture', missing])
        reconcile_images(case, [editor_dir / f'{case}.png', source, atlas, missing])
    if any(hashlib.sha256(path.read_bytes()).hexdigest() != hashes[role] for role, path in binaries.items()):
        raise ValueError('candidate binary changed during verification')
    print('A1, B and C1 passed; candidate SHA-256 values unchanged')
    return 0


if __name__ == '__main__':
    try:
        raise SystemExit(main())
    except (OSError, ValueError, KeyError, TypeError) as exc:
        print(str(exc), file=sys.stderr)
        raise SystemExit(1)
