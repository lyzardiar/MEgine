#!/usr/bin/env python3
"""Check the Creator source fixture and optionally create its missing-reference variant."""

import argparse
import hashlib
import json
import shutil
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
FIXTURE = ROOT / 'fixtures/external-projects/Cocos385ReadOnlyDemo'
BASELINE_SHA256 = '1c9a60d24233c0477feaedf30cb9f83b48bd1ab45967f98bd64ca37abcad7784'
MISSING_FRAME = '00000000-0000-4000-8000-000000000001@f9941'


def read_json(path):
    return json.loads(path.read_text(encoding='utf-8'))


def require(condition, message):
    if not condition:
        raise ValueError(message)


def source_manifest(project):
    files = [project / name for name in ('.gitignore', 'package.json', 'tsconfig.json')]
    for directory in ('assets', 'settings', '.creator'):
        files.extend(path for path in (project / directory).rglob('*') if path.is_file())
    files.sort(key=lambda path: path.relative_to(project).as_posix())
    return ''.join(
        f'{hashlib.sha256(path.read_bytes()).hexdigest()}  {path.relative_to(project).as_posix()}\n'
        for path in files
    )


def inspect(project, missing=False):
    package = read_json(project / 'package.json')
    require(package['name'] == 'Cocos385ReadOnlyDemo', 'Unexpected fixture project name')
    require(package['creator']['version'] == '3.8.5', 'Expected Creator 3.8.5')
    resolution = read_json(project / 'settings/v2/packages/project.json')['general']['designResolution']
    require(resolution == {'width': 320, 'height': 240, 'fitWidth': False, 'fitHeight': True}, 'Unexpected design resolution')
    assets = project / 'assets'
    data = read_json(assets / 'Main.scene')
    scene_meta = read_json(assets / 'Main.scene.meta')
    script_meta = read_json(assets / 'DemoMarker.ts.meta')
    tile_meta = read_json(assets / 'Tile.png.meta')
    frame = tile_meta['subMetas']['f9941']['uuid']
    require(frame == tile_meta['uuid'] + '@f9941', 'Unexpected SpriteFrame subasset UUID')
    require((assets / 'Tile.png').is_file(), 'Missing source texture')
    require((assets / 'DemoMarker.ts').is_file(), 'Missing source script')

    def node(name):
        matches = [item for item in data if item.get('__type__') == 'cc.Node' and item.get('_name') == name]
        require(len(matches) == 1, f'Expected a unique node {name}')
        return matches[0]

    def components(owner):
        return {data[ref['__id__']]['__type__']: data[ref['__id__']] for ref in owner['_components']}

    canvas, camera, parent, child = (node(name) for name in ('Canvas', 'Camera', 'ParentSprite', 'ChildSprite'))
    require(data[child['_parent']['__id__']] is parent, 'ChildSprite parent is incorrect')
    require(data[parent['_parent']['__id__']] is canvas, 'ParentSprite parent is incorrect')
    require(data[camera['_parent']['__id__']] is canvas, 'Camera parent is incorrect')
    require('cc.Canvas' in components(canvas) and 'cc.Camera' in components(camera), 'Missing preview camera')
    require(components(camera)['cc.Camera']['_orthoHeight'] == 120, 'Unexpected preview camera height')
    for owner, position in ((canvas, (160, 120, 0)), (parent, (-64, 32, 0)), (child, (128, -64, 0))):
        require(tuple(owner['_lpos'][axis] for axis in 'xyz') == position, f'Incorrect position for {owner["_name"]}')
    parent_components = components(parent)
    require('cc.BlockInputEvents' in parent_components, 'Missing unsupported built-in component')
    marker_types = [key for key in parent_components if not key.startswith('cc.')]
    require(len(marker_types) == 1, 'Missing unique project script component')
    marker = parent_components[marker_types[0]]
    require(marker['note'] == 'Cocos385-read-only', 'Unexpected script field value')
    require(data[marker['target']['__id__']] is child, 'Broken script node reference')
    require(marker['reference']['__uuid__'] == frame, 'Broken script SpriteFrame reference')
    require(parent_components['cc.Sprite']['_spriteFrame']['__uuid__'] == frame, 'Broken parent SpriteFrame reference')
    child_ref = components(child)['cc.Sprite']['_spriteFrame']
    require(child_ref['__uuid__'] == (MISSING_FRAME if missing else frame), 'Unexpected child SpriteFrame reference')
    details = {
        'creator': package['creator']['version'], 'projectId': package['uuid'], 'sceneId': scene_meta['uuid'],
        'parentNodeId': parent['_id'], 'childNodeId': child['_id'], 'scriptId': script_meta['uuid'],
        'scriptType': marker_types[0], 'spriteFrame': frame, 'childSpriteFrame': child_ref['__uuid__'],
    }
    return data, child_ref, details


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--project', type=Path, default=FIXTURE)
    parser.add_argument('--missing', action='store_true', help='Check an existing missing-reference variant')
    parser.add_argument('--make-missing', type=Path, metavar='NEW_PROJECT')
    options = parser.parse_args()
    project = options.project.resolve()
    data, child_ref, details = inspect(project, options.missing)
    manifest = source_manifest(project)
    fingerprint = hashlib.sha256(manifest.encode('utf-8')).hexdigest()
    if project == FIXTURE.resolve():
        require(fingerprint == BASELINE_SHA256, 'Tracked fixture does not match the baseline source fingerprint')
    print(manifest, end='')
    print('sourceSha256=' + fingerprint)
    print(json.dumps(details, ensure_ascii=False, sort_keys=True))
    if options.make_missing:
        output = options.make_missing.resolve()
        require(not options.missing, 'The variant must be generated from the baseline')
        require(not output.exists() and not output.is_relative_to(project), 'Choose a new directory outside the source')
        scene_path = Path('assets/Main.scene')
        require(json.dumps(data, indent=2).encode('utf-8') == (project / scene_path).read_bytes(), 'Unexpected Creator scene formatting')
        output.mkdir(parents=True)
        for line in manifest.splitlines():
            name = line.split('  ', 1)[1]
            destination = output / name
            destination.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(project / name, destination)
        child_ref['__uuid__'] = MISSING_FRAME
        (output / scene_path).write_text(json.dumps(data, indent=2), encoding='utf-8', newline='\n')
        variant, _, _ = inspect(output, missing=True)
        require(variant == data and source_manifest(project) == manifest, 'Variant generation changed the baseline')
        print(f'missingVariant={output}')


if __name__ == '__main__':
    main()
