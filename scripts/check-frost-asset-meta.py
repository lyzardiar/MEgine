#!/usr/bin/env python3
"""Author: MiYu. Verify Frostbound metadata and staged native asset pairs."""
import argparse
import json
import pathlib
import re
import subprocess
import uuid

ROOT = pathlib.Path(__file__).resolve().parents[1]
PREFIX = 'samples/frostbound-realms/Assets/'
NATIVE_PREFIX = 'assets/'
NATIVE_TYPES = {'tile': 'Tile', 'rule-tile': 'RuleTile', 'rule-tile-variant': 'RuleTileVariant', 'script': 'Script', 'sprite-rig': 'SpriteRig2D', 'sprite-skeleton': 'SpriteSkeleton2D', 'sprite-parts': 'SpriteParts2D', 'prefab': 'Prefab', 'font': 'Font', 'string-table': 'StringTable', 'render-texture': 'RenderTexture', 'navmesh-3d': 'NavMesh3D', 'physics-material-2d': 'PhysicsMaterial2D'}
IMPORTERS = {suffix: kind for kind, suffixes in {
    'scene': ['mscene'], 'script': ['ts', 'js', 'mjs'], 'sprite-atlas': ['matlas'],
    'animation': ['manim'], 'animator-controller': ['mcontroller'], 'avatar-mask': ['mavatar'], 'timeline': ['mtimeline'], 'particle': ['mparticle'],
    'audio': ['wav', 'ogg', 'mp3', 'flac'], 'material': ['mmat', 'mat', 'minst'], 'shader': ['mshader'],
    'prefab': ['prefab'], 'model': ['gltf', 'glb'], 'effekseer-effect': ['efkefc', 'efk'], 'effekseer-catalog': ['meffect'],
    'font': ['ttf', 'otf', 'ttc', 'otc'], 'texture': ['png', 'jpg', 'jpeg', 'webp', 'gif', 'bmp', 'tga', 'tif', 'tiff', 'hdr', 'exr'],
    'spine-atlas': ['atlas'], 'spine-binary': ['skel'], 'spine-json': ['json'],
}.items() for suffix in suffixes}

RT_FIXTURES = 'assets/camera-render-texture/'
RT_FIXTURE_TYPES = {
    '.mscene.ron': 'Scene', '.png': 'Sprite', '.rendertexture.ron': 'RenderTexture',
    '.js': 'Script', 'pixel-probes.json': 'Raw',
}
SPATIAL_AUDIO_FIXTURES = 'assets/spatial-audio-mvp/'
SPATIAL_AUDIO_FIXTURE_TYPES = {'.mscene.ron': 'Scene', '.wav': 'Audio', '.json': 'Raw'}
SPRITE_IK_FIXTURES = 'assets/sprite-ik-2d/'
SPRITE_IK_FIXTURE_TYPES = {
    '.mscene.ron': 'Scene', '.png': 'Sprite', '.spriteatlas.ron': 'SpriteAtlas',
    '.spriterig.ron': 'SpriteRig2D', '.anim2d.ron': 'Animation2DClip', 'truth.json': 'Raw',
}


def fixture_metadata(relative):
    for prefix, family, types in (
        (RT_FIXTURES, 'camera-render-texture', RT_FIXTURE_TYPES),
        (SPATIAL_AUDIO_FIXTURES, 'spatial-audio', SPATIAL_AUDIO_FIXTURE_TYPES),
        (SPRITE_IK_FIXTURES, 'sprite-ik-2d', SPRITE_IK_FIXTURE_TYPES),
    ):
        if relative.startswith(prefix):
            for suffix, importer in types.items():
                if relative.endswith(suffix):
                    return f'{family}-{importer.lower()}', importer
    return None, None


def asset_kind(relative):
    path = pathlib.PurePosixPath(relative)
    if any(part.startswith('.') for part in path.parts) or path.name.lower().endswith(('.sprite.json', '.d.ts')):
        return None
    if relative.startswith(NATIVE_PREFIX) and path.name.endswith('.navmesh.bin'):
        return 'navmesh-3d'
    fixture_kind, _ = fixture_metadata(relative)
    if fixture_kind:
        return fixture_kind
    if path.name.endswith('.rendertexture.ron'):
        return 'render-texture'
    if relative.startswith(NATIVE_PREFIX):
        name = path.name.lower()
        if name.endswith('.pmat2d.ron'):
            return 'physics-material-2d'
        if name.endswith('.spriterig.ron'):
            return 'sprite-rig'
        if name.endswith('.spriteskeleton.ron'):
            return 'sprite-skeleton'
        if name.endswith('.spriteparts.ron'):
            return 'sprite-parts'
        if name.endswith('.ruletile.ron'):
            return 'rule-tile'
        if name.endswith('.ruletilevariant.ron'):
            return 'rule-tile-variant'
        if name.endswith('.tile.ron'):
            return 'tile'
        if name.endswith('.prefab.ron'):
            return 'prefab'
        if name.endswith('.loctable.ron'):
            return 'string-table'
        kind = IMPORTERS.get(path.suffix.lower().lstrip('.'))
        return kind if kind in {'script', 'font'} else None
    return IMPORTERS.get(path.suffix.lower().lstrip('.'))


def validate_metadata(raw):
    if len(raw) > 1024 * 1024:
        raise ValueError('metadata exceeds 1 MiB')
    data = json.loads(raw)
    if not isinstance(data, dict):
        raise ValueError('metadata must be a JSON object')
    if 'guid' in data:
        guid = data['guid']
    elif 'uuid' in data:
        guid = data['uuid']
    else:
        guid = data['mengine'].get('guid') if isinstance(data.get('mengine'), dict) else None
    if uuid.UUID(guid).int == 0 or type(data.get('schemaVersion', 1)) is not int or data.get('schemaVersion', 1) != 1:
        raise ValueError('invalid GUID or schema version')


def validate_fixture_metadata(raw, fixture_importer):
    source = raw.decode('utf-8-sig')
    schema = re.search(r'(?:^|[(,])\s*schema_version\s*:\s*2\s*(?=[,)])', source)
    importer = re.search(r'(?:^|[(,])\s*importer\s*:\s*([A-Za-z_]\w*)\s*(?=[,)])', source)
    guid = re.search(r'(?:^|[(,])\s*guid\s*:\s*\(\s*\(\s*([\d,\s]+)\)\s*\)', source)
    if not schema or not importer or importer[1] != fixture_importer or not guid:
        raise ValueError(f'expected schema_version 2, GUID and {fixture_importer} importer')
    parts = [int(part.strip()) for part in guid[1].strip().rstrip(',').split(',')]
    if len(parts) != 16 or not all(0 <= part <= 255 for part in parts) or not any(parts):
        raise ValueError('invalid fixture GUID')


def staged_blob(git, relative, prefix_size=None):
    git.stdin.write((':' + relative + '\n').encode('utf-8'))
    git.stdin.flush()
    header = git.stdout.readline().decode('utf-8').split()
    if len(header) != 3 or header[1] != 'blob':
        raise ValueError('no staged blob; resolve its Git index entries')
    size = int(header[2])
    raw = git.stdout.read(size if prefix_size is None else min(size, prefix_size))
    remaining = size - len(raw)
    while remaining:
        chunk = git.stdout.read(min(remaining, 65536))
        if not chunk:
            raise ValueError('truncated staged blob')
        remaining -= len(chunk)
    git.stdout.read(1)
    return raw


def validate_navmesh_sidecar(raw):
    if not raw.strip():
        raise ValueError('empty NavMesh3D sidecar')
    text = raw.decode('utf-8-sig')
    text = re.sub(r'/\*.*?\*/|//[^\n]*', '', text, flags=re.DOTALL)
    for field, value in [('schema_version', '2'), ('importer', 'NavMesh3D')]:
        if not re.search(rf'(?:^|[(,])\s*{field}\s*:\s*{value}\s*(?=[,)])', text):
            raise ValueError(f'expected NavMesh3D sidecar {field}: {value}')
    guid = re.search(r'(?:^|[(,])\s*guid\s*:\s*\(\s*[(\[]([\d,\s]+)[)\]]\s*\)', text)
    values = [int(value) for value in re.findall(r'\d+', guid[1])] if guid else []
    if len(values) != 16 or max(values) > 255 or not any(values):
        raise ValueError('expected nonzero NavMesh3D AssetGuid')


def check(root, write=False):
    root = pathlib.Path(root).resolve()
    tracked = set(subprocess.check_output(['git', 'ls-files', '-z', '--', PREFIX, NATIVE_PREFIX], cwd=root).decode('utf-8').split('\0'))
    assets = sorted(path for path in tracked if path and asset_kind(path))
    report = dict(assets=len(assets), created=[], missing=[], untracked=[], errors=[], byImporter={})
    for relative in sorted(tracked):
        if relative.endswith('.meta') and relative[:-5] not in tracked:
            native_type = fixture_metadata(relative[:-5])[1] or NATIVE_TYPES.get(asset_kind(relative[:-5]))
            if native_type:
                report['errors'].append(dict(path=relative, error=f'{native_type} sidecar has no staged asset'))
    with subprocess.Popen(['git', 'cat-file', '--batch'], cwd=root, stdin=subprocess.PIPE, stdout=subprocess.PIPE) as git:
        try:
            for asset in assets:
                kind = asset_kind(asset)
                _, fixture_importer = fixture_metadata(asset)
                native_type = None if kind == 'font' and asset.startswith(PREFIX) else NATIVE_TYPES.get(kind)
                report['byImporter'][kind] = report['byImporter'].get(kind, 0) + 1
                relative = asset + '.meta'
                try:
                    if kind == 'navmesh-3d':
                        if relative not in tracked:
                            report['missing'].append(relative)
                            continue
                        validate_navmesh_sidecar(staged_blob(git, relative))
                        header = staged_blob(git, asset, 40)
                        if len(header) != 40 or not header.startswith(b'MENAVM01'):
                            report['errors'].append(dict(path=asset, error='invalid MENAVM01 header'))
                        continue
                    if relative in tracked:
                        raw = staged_blob(git, relative)
                    else:
                        if fixture_importer or kind == 'physics-material-2d':
                            report['missing'].append(relative)
                            continue
                        target = root / relative
                        if target.is_symlink() or any(parent.is_symlink() for parent in target.parents if parent != root):
                            raise ValueError('metadata path must not traverse symlinks')
                        if not target.exists() and write and not native_type:
                            target.parent.mkdir(parents=True, exist_ok=True)
                            identity = 'mengine/frostbound-realms/' + asset[len('samples/frostbound-realms/'):]
                            data = dict(schemaVersion=1, guid=str(uuid.uuid5(uuid.NAMESPACE_URL, identity)), importer=kind)
                            with target.open('x', encoding='utf-8', newline='\n') as output:
                                output.write(json.dumps(data, separators=(',', ':')) + '\n')
                            report['created'].append(relative)
                        if not target.exists():
                            report['missing'].append(relative)
                            continue
                        raw = target.read_bytes()
                        report['untracked'].append(relative)
                    if fixture_importer:
                        validate_fixture_metadata(raw, fixture_importer)
                    elif kind == 'physics-material-2d':
                        if len(raw) > 64 * 1024:
                            raise ValueError('PhysicsMaterial2D sidecar exceeds 64 KiB')
                        validate_fixture_metadata(raw, native_type)
                    elif not native_type:
                        validate_metadata(raw)
                    elif not raw.strip():
                        raise ValueError(f'empty {native_type} sidecar')
                    elif native_type in {'RuleTileVariant', 'StringTable', 'RenderTexture'}:
                        importer = re.search(r'(?:^|[(,])\s*importer\s*:\s*([A-Za-z_]\w*)\s*(?=[,)])', raw.decode('utf-8-sig'), re.MULTILINE)
                        if not importer or importer[1] != native_type:
                            raise ValueError(f'expected {native_type} sidecar importer')
                        if native_type == 'RenderTexture':
                            schema = re.search(r'(?:^|[(,])\s*schema_version\s*:\s*2\s*(?=[,)])', raw.decode('utf-8-sig'), re.MULTILINE)
                            if not schema or len(raw) > 64 * 1024:
                                raise ValueError('expected RenderTexture sidecar schema version 2 and at most 64 KiB')
                except (OSError, ValueError, KeyError, TypeError, AttributeError) as error:
                    report['errors'].append(dict(path=relative, error=str(error)))
        finally:
            git.stdin.close()
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--write', action='store_true', help='Fill absent sidecars; retain all existing GUIDs and importer settings. Stage created files before checking again.')
    args = parser.parse_args()
    report = check(ROOT, args.write)
    summary = {key: len(value) if isinstance(value, list) else value for key, value in report.items()}
    for key in ('missing', 'untracked', 'errors'):
        summary[key + 'Examples'] = report[key][:8]
    print(json.dumps(summary, ensure_ascii=False))
    return int(bool(report['missing'] or report['errors'] or (report['untracked'] and not args.write)))


if __name__ == '__main__':
    raise SystemExit(main())
