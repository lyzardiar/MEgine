"""Run the available isometric candidate probes in a temporary evidence directory."""
import argparse
import hashlib
import subprocess
import sys
import uuid
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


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
    cmd = [str(binaries['editor']), '--nographics', '--verify-tilemap-topologies', str(run / 'editor')]
    result = subprocess.run(cmd, cwd=ROOT, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    (run / 'editor.log').write_bytes(result.stdout)
    print(f'editor exit={result.returncode}; evidence={run}')
    if result.returncode:
        return 1
    print('Candidate reconciliation is incomplete: A1/B reports and Player/Cook captures are not yet checked.', file=sys.stderr)
    return 1


if __name__ == '__main__':
    try:
        raise SystemExit(main())
    except OSError as exc:
        print(str(exc), file=sys.stderr)
        raise SystemExit(1)
