import importlib.util
import sys
import tempfile
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

spec = importlib.util.spec_from_file_location('driver', 'scripts/run-input-action-truth.py')
driver = importlib.util.module_from_spec(spec)
spec.loader.exec_module(driver)
FONT_WARNING = "2026-12-05T04:45:18.077871Z  WARN fontdb: Failed to load a font face 0 from 'C:\\Windows\\Fonts\\mstmc.ttf' cause malformed font."
LOADER_WARNING = '\twindows_read_data_files_in_registry: Registry lookup failed to get layer manifest files.'

with tempfile.TemporaryDirectory() as temp:
    root = Path(temp); binary = root / 'candidate.exe'; binary.write_bytes(b'candidate')
    def fake_process(command, **kwargs):
        event = Path(command[command.index('--event-script') + 1]).name
        override = Path(command[command.index('--input-overrides') + 1])
        if event == 'through-f16.ron':
            override.write_text('K', encoding='utf-8')
            stdout = '\n'.join(f'Canvas checkpoint F{i:02} PASS' for i in range(1, 17))
        elif event == 'reopen-k.ron':
            assert override.read_text(encoding='utf-8') == 'K'
            stdout = 'Canvas checkpoint RB-REOPEN PASS'
        else:
            override.write_text('reset', encoding='utf-8')
            stdout = '\n'.join(f'Canvas checkpoint F{i:02} PASS' for i in range(1, 19))
        return SimpleNamespace(returncode=0, stdout=stdout + '\n', stderr=f'{FONT_WARNING}\n{LOADER_WARNING}\n')
    with patch.object(driver.subprocess, 'run', fake_process), patch.object(sys, 'argv', ['driver', '--player', str(binary), '--out', str(root / 'positive')]):
        assert driver.main() == 0
    assert (root / 'positive/f16-snapshot.ron').read_text(encoding='utf-8') == 'K'
    driver.check.verify_receipt(root / 'positive/full.log')
    def bad_process(command, **kwargs): return SimpleNamespace(returncode=0, stdout='Canvas checkpoint F01 PASS\n', stderr='')
    with patch.object(driver.subprocess, 'run', bad_process), patch.object(sys, 'argv', ['driver', '--player', str(binary), '--out', str(root / 'negative')]):
        assert driver.main() == 1
    def write_project_baseline(command, **kwargs):
        result = fake_process(command, **kwargs)
        project = Path(command[command.index('--project') + 1])
        (project / 'ProjectSettings/InputActions.ron').write_text('mutated', encoding='utf-8')
        return result
    with patch.object(driver.subprocess, 'run', side_effect=write_project_baseline) as process, patch.object(sys, 'argv', ['driver', '--player', str(binary), '--out', str(root / 'mutated-baseline')]):
        assert driver.main() == 1
        process.assert_called_once()
    receipt = root / 'error.log'
    receipt.write_text('\n'.join(f'Canvas checkpoint F{i:02} PASS' for i in range(1, 17)) + f'\n{FONT_WARNING}\nERROR: bad checkpoint\n', encoding='utf-8')
    try:
        driver.verify_frames(receipt, 16)
        raise AssertionError('error receipt accepted')
    except ValueError:
        pass
    print('PASS: mocked candidate preserved F16, reopened K, rejected missing and error receipts and runtime baseline writes')
