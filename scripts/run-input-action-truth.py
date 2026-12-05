#!/usr/bin/env python3
"""Run a frozen input-actions candidate headlessly, preserving F16 for reopen."""
import argparse
import hashlib
import importlib.util
from pathlib import Path
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
FIXTURE = Path('assets/input-action-bindings')
spec = importlib.util.spec_from_file_location('truth_check', ROOT / 'scripts/check-input-action-truth.py')
check = importlib.util.module_from_spec(spec)
spec.loader.exec_module(check)

def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()

def run(exe, args, log, cwd):
    command = [str(exe), *map(str, args)]
    result = subprocess.run(command, cwd=cwd, capture_output=True, text=True, encoding='utf-8', errors='replace')
    log.write_text(f'command: {subprocess.list2cmdline(command)}\nexit: {result.returncode}\n' + result.stdout + result.stderr, encoding='utf-8')
    if result.returncode:
        raise ValueError(f'{exe.name}: exit {result.returncode}; see {log}')

def verify_frames(log, count):
    lines = log.read_text(encoding='utf-8').splitlines()
    actual = [line for line in lines if line.startswith('Canvas checkpoint F') and line.endswith(' PASS')]
    expected = [f'Canvas checkpoint F{i:02} PASS' for i in range(1, count + 1)]
    if actual != expected or check.receipt_failed(lines[1:]):
        raise ValueError(f'missing, out-of-order or failed checkpoints in {log}')

def verify_runtime_baseline(config, expected, step):
    if not config.is_file() or digest(config) != expected:
        raise ValueError(f'{step} changed runtime project bindings: {config}')

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--player', type=Path, required=True)
    parser.add_argument('--editor', type=Path)
    parser.add_argument('--out', type=Path, required=True)
    parser.add_argument('--width', type=int, default=1280)
    parser.add_argument('--height', type=int, default=720)
    args = parser.parse_args()
    player = args.player.resolve(); editor = args.editor.resolve() if args.editor else None
    out = args.out.resolve(); out.mkdir(parents=True, exist_ok=True)
    try:
        if not player.is_file() or (editor is not None and not editor.is_file()): raise ValueError('candidate binary does not exist')
        check.verify_truth(check.TRUTH)
        source_config = ROOT / FIXTURE / 'ProjectSettings/InputActions.ron'
        before = digest(source_config)
        project = out / 'project'; project.mkdir(exist_ok=True)
        shutil.copytree(ROOT / FIXTURE, project / FIXTURE, dirs_exist_ok=True)
        texture = Path('assets/canvas-2d-mvp/Textures/hero_sentinel.png')
        (project / texture).parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(ROOT / texture, project / texture)
        sidecar = ROOT / (str(texture) + '.meta')
        if sidecar.exists(): shutil.copy2(sidecar, project / (str(texture) + '.meta'))
        (project / 'ProjectSettings').mkdir(exist_ok=True)
        project_config = project / 'ProjectSettings/InputActions.ron'
        shutil.copy2(source_config, project_config)
        lines = check.TRUTH.read_text(encoding='utf-8').splitlines()
        rows = [line for line in lines if 'id: "F' in line]
        partial = out / 'through-f16.ron'; partial.write_text('CanvasAcceptance(\n frames: [\n' + '\n'.join(rows[:16]) + '\n ],\n)\n', encoding='utf-8')
        reopen = out / 'reopen-k.ron'
        reopen.write_text('CanvasAcceptance(frames: [(input: "[Key(K)]", checks: [(id: "RB-REOPEN", action_events: [("Gameplay/Jump", "Started"), ("Gameplay/Jump", "Released")], pressed_actions: [], binding_labels: [("Gameplay/Jump", 0, "K")])])])\n', encoding='utf-8')
        scene = FIXTURE / 'scenes/ActionArena.mscene.ron'
        size = ['--width', args.width, '--height', args.height]
        common = ['--project', project, '--scene', scene, *size]
        override = out / 'f16-live.ron'; snapshot = out / 'f16-snapshot.ron'
        for path in (override, snapshot, out / 'full-overrides.ron'):
            if path.exists(): path.unlink()
        run(player, [*common, '--event-script', partial, '--input-overrides', override, '--headless-capture', out / 'f16.png'], out / 'f16.log', ROOT)
        verify_frames(out / 'f16.log', 16)
        verify_runtime_baseline(project_config, before, 'F16')
        if not override.is_file() or not override.stat().st_size: raise ValueError('F16 did not persist an override')
        shutil.copy2(override, snapshot); snapshot_hash = digest(snapshot)
        run(player, [*common, '--event-script', ROOT / FIXTURE / 'repros/action-truth.ron', '--input-overrides', out / 'full-overrides.ron', '--headless-capture', out / 'full.png'], out / 'full.log', ROOT)
        verify_frames(out / 'full.log', 18)
        verify_runtime_baseline(project_config, before, 'F18')
        run(player, [*common, '--event-script', reopen, '--input-overrides', snapshot, '--headless-capture', out / 'reopen.png'], out / 'reopen.log', ROOT)
        reopen_lines = (out / 'reopen.log').read_text(encoding='utf-8').splitlines()
        if reopen_lines.count('Canvas checkpoint RB-REOPEN PASS') != 1 or check.receipt_failed(reopen_lines[1:]): raise ValueError('missing or failed RB-REOPEN receipt')
        verify_runtime_baseline(project_config, before, 'RB-REOPEN')
        if digest(snapshot) != snapshot_hash: raise ValueError('reopen modified F16 snapshot')
        if digest(source_config) != before: raise ValueError('source project bindings changed')
        if editor:
            run(editor, ['--nographics', '--verify-input-actions', out / 'editor', *size], out / 'editor.log', ROOT)
            verify_frames(out / 'editor.log', 18)
        print(f'PASS: F16 snapshot {snapshot}; full replay and reopen; player sha256={digest(player)}')
        return 0
    except (OSError, ValueError) as error:
        print(f'FAIL: {error}', file=sys.stderr)
        return 1

if __name__ == '__main__': sys.exit(main())
