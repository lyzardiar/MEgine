#!/usr/bin/env python3
"""Offline structural check for the input action acceptance fixture and host receipts."""
import argparse
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parents[1]
TRUTH = ROOT / 'assets/input-action-bindings/repros/action-truth.ron'
EVENTS = {
    1: [('Jump', 'Started')], 3: [('Jump', 'Released')],
    4: [('SpecialInteract', 'Started')], 6: [('SpecialInteract', 'Released')],
    7: [('PrimaryFire', 'Started'), ('PrimaryFire', 'Released')],
    9: [('MoveRight', 'Started')], 10: [('MoveRight', 'Canceled')],
    12: [('Jump', 'Started')], 13: [('Jump', 'Canceled')],
    17: [('Jump', 'Started'), ('Jump', 'Released')],
    18: [('Jump', 'Started'), ('Jump', 'Released')],
}
HELD = {1: 'Jump', 2: 'Jump', 4: 'SpecialInteract', 5: 'SpecialInteract', 9: 'MoveRight', 12: 'Jump'}
FAILURE = re.compile(r'\b(?:FAIL|FAILED|ERROR)\b', re.IGNORECASE)
FONT_WARNING = re.compile(r"\S+\s+WARN fontdb: Failed to load a font face \d+ from '.+' cause malformed font\.")
LOADER_WARNING = 'windows_read_data_files_in_registry: Registry lookup failed to get layer manifest files.'

def verify_truth(path):
    source = path.read_text(encoding='utf-8')
    lines = [line for line in source.splitlines() if 'id: "F' in line]
    if len(lines) != 18:
        raise ValueError(f'expected 18 frame records, found {len(lines)}')
    for index, line in enumerate(lines, 1):
        event = ', '.join(f'("Gameplay/{action}", "{state}")' for action, state in EVENTS.get(index, []))
        pressed = f'"Gameplay/{HELD[index]}"' if index in HELD else ''
        label = 'K' if index in (16, 17) else 'Space'
        for expected in (f'id: "F{index:02}"', f'action_events: [{event}]', f'pressed_actions: [{pressed}]', f'binding_labels: [("Gameplay/Jump", 0, "{label}")]'):
            if expected not in line:
                raise ValueError(f'F{index:02}: missing or incorrect {expected}')
        if 'input: "[' not in line:
            raise ValueError(f'F{index:02}: missing input')

def receipt_failed(lines):
    return any(FAILURE.search(line) and not FONT_WARNING.fullmatch(line) and line.strip() != LOADER_WARNING for line in lines)


def verify_receipt(path):
    source = path.read_text(encoding='utf-8')
    ids = re.findall(r'^Canvas checkpoint (F\d\d) PASS\s*$', source, re.MULTILINE)
    expected = [f'F{i:02}' for i in range(1, 19)]
    if ids != expected or receipt_failed(source.splitlines()):
        raise ValueError(f'{path}: missing, out-of-order, duplicate or failed checkpoint receipt')

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--truth', type=Path, default=TRUTH)
    parser.add_argument('--receipt', type=Path, action='append', default=[])
    args = parser.parse_args()
    try:
        verify_truth(args.truth)
        for receipt in args.receipt:
            verify_receipt(receipt)
    except (OSError, ValueError) as error:
        print(f'FAIL: {error}', file=sys.stderr)
        return 1
    print(f'PASS: 18 ordered truth frames; {len(args.receipt)} receipts checked (offline only)')
    return 0

if __name__ == '__main__':
    sys.exit(main())
