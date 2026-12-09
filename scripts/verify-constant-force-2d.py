#!/usr/bin/env python3
"""Generate Constant Force 2D Cook inputs or compare two verified trajectories."""
import argparse
import json
import math
import re
from pathlib import Path


ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / 'tmp/docs-artifacts/constant-force-2d'
LEGACY = ROOT / 'crates/me-scene/src/format/fixtures/constant_force_2d_v69.mscene.ron'
WORLD = ((384, -192), (0, 0), 0)
MIXED = ((384, 0), (-192, 384), 0)
LINE = ((384, 0), (0, 0), 0)
TORQUE = ((0, 0), (0, 0), 256)
LINE_TORQUE = ((384, 0), (0, 0), 256)
ZERO = ((0, 0), (0, 0), 0)
MAX = 3.4028234663852886e38
ROTATION = (0, 0, math.sqrt(0.5), math.sqrt(0.5))
SCRIPT_GUID = (139, 78, 119, 12, 213, 197, 70, 129, 147, 73, 145, 81, 50, 72, 211, 70)
SCENE_GUID = (110, 187, 122, 82, 48, 66, 67, 91, 133, 132, 224, 62, 93, 223, 90, 45)


def point(stable_id):
    row, column = divmod(stable_id - 101, 5)
    return column * 8, row * 8, 0


def record(stable_id, name, position, *components, rotation=(0, 0, 0, 1), scale=(1, 1, 1), parent=None):
    parent = 'None' if parent is None else f'Some({parent})'
    return (f'(stable_id: {stable_id}, name: "{name}", tag: "", parent_id: {parent}, sibling_index: {stable_id}, '
            f'translation: {position}, rotation: {rotation}, scale: {scale}, ' + ', '.join(components) + ',)')


def actor(stable_id, name, force, *, kind='Dynamic', body_enabled=True, force_enabled=True, rotation=(0, 0, 0, 1),
          scale=(1, 1, 1), half_size=(1, 1), density=1.5, velocity=(0, 0), offset=(0, 0), parent=None,
          lock_rotation=False, can_sleep=False, script=False):
    boolean = lambda value: str(value).lower()
    fields = []
    if kind is not None:
        fields.append(f'rigid_body_2d: Some((enabled: {boolean(body_enabled)}, kind: {kind}, angular_damping: 0, '
                      f'gravity_scale: 0, linear_velocity: {velocity}, lock_rotation: {boolean(lock_rotation)}, can_sleep: {boolean(can_sleep)}))')
    fields.append(f'collider_2d: Some((shape: Cuboid(half_extents: {half_size}), density: {density}, offset: {offset}))')
    if force is not None:
        world, local, torque = force
        fields.append(f'constant_force_2d: Some((enabled: {boolean(force_enabled)}, world_force: {world}, local_force: {local}, torque: {torque}))')
    if script:
        fields.extend([f'scripts: [(slot_id: 1, enabled: true, script_guid: Some(({SCRIPT_GUID})), '
                       'script_path: "assets/scripts/SetFirstVelocity.js", fields: [])]', 'scripts_next_slot_id: Some(2)'])
    position = (0, 0, 0) if stable_id == 104 else point(stable_id)
    return record(stable_id, name, position, *fields, rotation=rotation, scale=scale, parent=parent)


def scene_document():
    format_source = (ROOT / 'crates/me-scene/src/format.rs').read_text(encoding='utf-8')
    schema = int(re.search(r'pub const SCENE_SCHEMA_VERSION: u32 = (\d+);', format_source)[1])
    actors = [
        actor(101, 'World force', WORLD),
        actor(102, 'World force rotated', WORLD, rotation=ROTATION),
        actor(103, 'Local axes', MIXED, rotation=ROTATION),
        actor(104, 'Parent rotated', MIXED, parent=9001),
        actor(105, 'Local axes mirror', MIXED, rotation=ROTATION, scale=(2, -0.5, 1), half_size=(0.5, 2)),
        actor(106, 'Spinning local axes', ((0, 0), (384, 0), -256)),
        actor(107, 'Positive torque', TORQUE),
        actor(108, 'Offset center of mass', LINE, offset=(0.375, -0.25)),
        actor(109, 'Disable and resume', LINE_TORQUE),
        actor(110, 'Remove and restore', LINE_TORQUE),
        actor(111, 'Sleep zero', ZERO, can_sleep=True),
        actor(112, 'Sleep disabled', LINE, force_enabled=False, can_sleep=True),
        actor(113, 'Sleep cancel', ((384, 0), (-384, 0), 0), can_sleep=True),
        actor(114, 'Sleep locked rotation', TORQUE, lock_rotation=True, can_sleep=True),
        actor(115, 'Torque wakes', ZERO, can_sleep=True),
        actor(116, 'Missing body', LINE_TORQUE, kind=None),
        actor(117, 'Disabled body', LINE_TORQUE, body_enabled=False),
        actor(118, 'Inactive parent', LINE_TORQUE, parent=9002),
        actor(119, 'Fixed body', LINE_TORQUE, kind='Fixed'),
        actor(120, 'Kinematic body', LINE_TORQUE, kind='KinematicPosition', velocity=(2, 0)),
        actor(121, 'Freeze and resume', LINE),
        actor(122, 'Invalid runtime scalars', ZERO),
        actor(123, 'Line channel overflow', ((MAX, 0), (MAX, 0), 0.125), density=1 / 2048),
        actor(124, 'Script and area force', LINE, script=True),
        actor(125, 'Script and area force control', None, script=True),
        actor(126, 'Restored body control', LINE_TORQUE),
        actor(127, 'Restored moving body control', LINE_TORQUE, velocity=(2, 0)),
        record(9001, 'Rotated parent', point(104), 'active: true', rotation=ROTATION),
        record(9002, 'Inactive parent', (0, 0, 0), 'active: false'),
    ]
    for id, target in [(9003, 124), (9004, 125)]:
        actors.append(record(id, f'Area for {target}', point(target),
                             'collider_2d: Some((shape: Cuboid(half_extents: (2, 2)), is_sensor: true))',
                             'area_directional_force_2d: Some((direction_degrees: 0, force_newtons: 192))'))
    return (f'(schema_version: {schema}, name: "Constant Force 2D", physics_2d: (gravity: (0, 0)), entities: [\n'
            '  ' + ',\n  '.join(actors) + ',\n])\n')


def write_asset(path, text, importer, guid):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding='utf-8')
    path.with_name(path.name + '.meta').write_text(f'(schema_version: 2, guid: ({guid}), importer: {importer},)\n', encoding='utf-8')


def fixture(root, legacy):
    entry = 'assets/scenes/ConstantForce.mscene.ron'
    write_asset(root / entry, LEGACY.read_text(encoding='utf-8') if legacy else scene_document(), 'Scene', SCENE_GUID)
    if not legacy:
        write_asset(root / 'assets/scripts/SetFirstVelocity.js', '''export default {
    onStart() { this.step = 0; },
    onFixedUpdate(ctx) {
        if (++this.step === 1) ctx.setBodyVelocity2D([2, 0]);
    },
};
''', 'Script', SCRIPT_GUID)
    (root / 'meproject.ron').write_text(f'''(
    name: "Constant Force 2D",
    engine_version: "2.0.0-alpha.0",
    template: Some(Canvas2D),
    startup_scene: "{entry}",
)
''', encoding='utf-8')
    print(f'Authored fixture: {root / entry}')


def compare(editor_path, player_path):
    editor = json.loads(editor_path.read_text(encoding='utf-8'))
    player = json.loads(player_path.read_text(encoding='utf-8'))
    if (editor.get('host'), player.get('host')) != ('editor', 'player') or not player['startup_scene'].endswith('.mscene.bin'):
        raise ValueError('Expected authored Editor and production binary Player reports')
    for field in ('schema', 'fixed_dt', 'candidate'):
        if editor[field] != player[field]:
            raise ValueError(f'{field}: Editor {editor[field]}, Player {player[field]}')
    count = 0
    for first, second in zip(editor['cases'], player['cases'], strict=True):
        key = (first['id'], first['variant'])
        if key != (second['id'], second['variant']):
            raise ValueError(f'Case order differs at {key}')
        for a, b in zip(first['frames'], second['frames'], strict=True):
            for field in ('step', 'stable_id', 'fixed_dt', 'sleeping', 'frozen', 'force'):
                if a[field] != b[field]:
                    raise ValueError(f'{key} F{a["step"]} {field}: Editor {a[field]}, Player {b[field]}')
            for field, tol in [('center', 2e-5), ('velocity', 2e-5), ('angle', 2e-5), ('angular_velocity', 2e-5), ('mass', 1e-5), ('inertia', 1e-5)]:
                left, right = a[field], b[field]
                if left is None and right is None:
                    continue
                xs = left if isinstance(left, list) else [left]
                ys = right if isinstance(right, list) else [right]
                for x, y in zip(xs, ys, strict=True):
                    if x is None or y is None or not (math.isfinite(x) and math.isfinite(y)):
                        raise ValueError(f'{key} F{a["step"]} {field}: non-finite or absent sample')
                    difference = math.remainder(x - y, math.tau) if field == 'angle' else x - y
                    if abs(difference) > tol:
                        raise ValueError(f'{key} F{a["step"]} {field}: Editor {x}, Player {y}, limit {tol}')
            count += 1
    if count == 0:
        raise ValueError('No samples to compare')
    print(f'Editor / Player match: {len(editor["cases"])} variants, {count} fixed-step samples')
    print(f'Player archive {player["archive_version"]}: {player["startup_scene"]} SHA-256 {player["scene_sha256"]}')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    actions = parser.add_subparsers(required=True, dest='action')
    generate = actions.add_parser('fixture')
    generate.add_argument('--out', type=Path)
    generate.add_argument('--legacy', action='store_true')
    verify = actions.add_parser('compare')
    verify.add_argument('editor', type=Path)
    verify.add_argument('player', type=Path)
    args = parser.parse_args()
    try:
        if args.action == 'fixture':
            fixture(args.out or OUT / ('legacy-authored' if args.legacy else 'authored'), args.legacy)
        else:
            compare(args.editor, args.player)
    except (OSError, ValueError, KeyError) as error:
        parser.exit(1, f'{error}\n')


if __name__ == '__main__':
    main()
