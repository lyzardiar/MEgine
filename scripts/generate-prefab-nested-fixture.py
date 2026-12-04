#!/usr/bin/env python3
"""Generate, check and isolate the fixed nested Prefab acceptance fixture."""
import argparse
import importlib.util
import json
import re
from pathlib import Path
from tempfile import mkdtemp

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location('variant_fixture', ROOT / 'scripts/generate-prefab-variants-fixture.py')
v = importlib.util.module_from_spec(spec)
spec.loader.exec_module(v)
v.PACK = Path('assets/prefab-nested-instances')
v.SOURCES = {n: f'Prefabs/{n}.prefab.ron' for n in ('P', 'C', 'D', 'V')}
SCENE = 'scenes/TwoInstances.mscene.ron'
TRUTH = 'repros/pn-truth.json'
COLOR = 'ui_image.color'


def unit(root, parent, x, source=None, outer=None, color='R', overridden=False):
    ids = [root, root + 1, root + 2]
    def link(member, keys=()):
        return (source, outer or root, member, list(keys)) if source else None
    return [
        v.entity(ids[0], 'NestedUnit', parent, 0 if x == 0 else 1, v.rect(x, 0, 40, 32), link=link(10)),
        v.entity(ids[1], 'Graphic', ids[0], 0, v.rect(0, 0, 40, 32), f'ui_image: Some((color: {v.ron_color(color)}, draw_mode: Simple, corner_radius: 0.0, raycast_target: false))', link=link(11, [COLOR] if overridden else [])),
        v.entity(ids[2], 'InternalControl', ids[0], 1, v.rect(0, 0, 40, 32), f'ui_slider: Some((target_graphic: Entity({ids[1]})))', 'ui_navigation: Some((mode: None))', link=link(12)),
    ]


def fixture():
    c = v.records('C', unit(10, None, 0))
    p = v.records('P', [v.entity(10, 'Parent', None, 0, v.rect(0, 0, 112, 32)), *unit(20, 10, 0, 'C', color='G', overridden=True), *unit(30, 10, 72, 'C')])
    camera = v.entity(1, 'MainCamera', None, 0, 'camera: Some((projection: Orthographic, orthographic_size: 5.0, fov_y_degrees: 60.0, near: 0.1, far: 100.0, clear_flags: SolidColor, clear_color: (0.0, 0.0, 0.0, 1.0), active: true))', z=10)
    canvas = v.entity(2, 'Canvas', None, 1, v.rect(0, 0, 0, 0, stretch=True), 'ui_canvas: Some((render_mode: ScreenSpaceOverlay, scale_mode: ConstantPixelSize, scale_factor: 1.0, send_navigation_events: false))')
    instances = []
    for i, base in enumerate((100, 200)):
        instances.append(v.entity(base, 'Parent', 2, i, v.rect(40 + i * 144, 60, 112, 32), link=('P', base, 10, [])))
        for pos, off, col in ((20, 0, 'Y' if i else 'G'), (30, 72, 'R')):
            start = base + pos
            for j, name in enumerate(('NestedUnit', 'Graphic', 'InternalControl')):
                components = [v.rect(off if j == 0 else 0, 0, 40, 32)]
                if j == 1: components.append(f'ui_image: Some((color: {v.ron_color(col)}, draw_mode: Simple, corner_radius: 0.0, raycast_target: false))')
                if j == 2: components.extend([f'ui_slider: Some((target_graphic: Entity({start + 1})))', 'ui_navigation: Some((mode: None))'])
                instances.append(v.entity(start + j, name, base if j == 0 else start, 0 if j != 2 and off == 0 else 1 if j == 0 or j == 2 else 0, *components, link=('P', base, pos + j, [COLOR] if i == 1 and pos == 20 and j == 1 else [])))
    scene = v.records('TwoInstances', [camera, canvas, *instances], v.SCENE_VERSION)
    slots = [dict(slot=f'P{i+1}.{label}', parent_root=base, position_id=pos, child_to_parent={'10': pos, '11': pos+1, '12': pos+2}, parent_to_scene={str(pos+j): base+pos+j for j in range(3)}, reference_target=base+pos+1, rect=[40+72*k, 60, 40, 32], sample=[60+72*k, 76]) for k, (i, base, label, pos) in enumerate(((0,100,'L',20),(0,100,'R',30),(1,200,'L',20),(1,200,'R',30)))]
    truth = dict(version=1, scene=(v.PACK / SCENE).as_posix(), sizes=[[1280,720],[1024,768]], assets={n: dict(path=(v.PACK / v.SOURCES[n]).as_posix(), guid=str(v.guid(v.SOURCES[n]))) for n in ('P','C')}, scene_guid=str(v.guid(SCENE)), slot_order=[s['slot'] for s in slots], slots=slots, palette_rgba={k:v.PALETTE[k] for k in 'RGBY'}, child_reference={'member':12,'field':'ui_slider.target_graphic','target':11}, checkpoints={'PN-01':['G','R','Y','R'],'PN-02-child-blue':['G','B','Y','B'],'PN-02-scene-revert':['G','B','G','B'],'PN-02-parent-revert':['B','B','Y','B'],'PN-03-apply':['Y','B','Y','B'],'PN-05':['Y','B','Y','B']})
    assets = {v.SOURCES['C']:(c,'Prefab'), v.SOURCES['P']:(p,'Prefab'), SCENE:(scene,'Scene'), TRUTH:(json.dumps(truth, indent=2)+'\n','Raw')}
    return {name: data.encode() for path,(content,importer) in assets.items() for name,data in ((path,content),(path+'.meta',v.meta(path,importer)))}


def stage(mode):
    files = fixture()
    p, c, d, variant = (v.SOURCES[n] for n in ('P','C','D','V'))
    def replace(path, old, new):
        text = files[path].decode()
        assert old in text
        files[path] = text.replace(old, new).encode()
    if mode == 'missing':
        del files[c], files[c+'.meta']
    elif mode == 'foreign-guid': files[c+'.meta'] = v.meta(c,'Prefab',v.guid('foreign')).encode()
    elif mode in ('self-cycle','two-cycle','depth','variant-source','illegal-path'):
        target = {'self-cycle':'P','two-cycle':'C','depth':'C','variant-source':'V','illegal-path':'C'}[mode]
        if mode in ('self-cycle','variant-source','illegal-path'):
            ref = v.source_ref(target) if mode != 'illegal-path' else '(guid: None, path: "../../outside.prefab.ron")'
            replace(p, v.source_ref('C'), ref)
        if mode in ('two-cycle','depth'):
            target = 'P' if mode == 'two-cycle' else 'D'
            files[c] = v.records('C', [v.entity(10,'C',None,0,v.rect(0,0,40,32)), *unit(20,10,0,target)]).encode()
            if mode == 'depth':
                files[d] = v.records('D',unit(10,None,0)).encode()
                files[d+'.meta'] = v.meta(d,'Prefab').encode()
        if mode == 'variant-source':
            files[variant] = f'(schema_version: 33, name: "V", base: {v.source_ref("C")}, patches: [])\n'.encode()
            files[variant+'.meta'] = v.meta(variant,'Prefab').encode()
    elif mode == 'topology': replace(c, 'parent_id: Some(10), sibling_index: 1', 'parent_id: Some(11), sibling_index: 1')
    parent = ROOT / 'tmp/docs-artifacts/task_78976bee'
    parent.mkdir(parents=True, exist_ok=True)
    project = Path(mkdtemp(prefix=mode+'-', dir=parent))
    v.write_files(project / v.PACK, files)
    (project / 'meproject.ron').write_text(f'(name: "Nested Fixture", engine_version: "2.0.0", startup_scene: "{(v.PACK / SCENE).as_posix()}")\n', encoding='utf-8')
    print(project)


def main():
    ap = argparse.ArgumentParser()
    g = ap.add_mutually_exclusive_group(required=True)
    g.add_argument('--write', action='store_true')
    g.add_argument('--check', action='store_true')
    g.add_argument('--stage', choices=['healthy','missing','foreign-guid','self-cycle','two-cycle','depth','variant-source','illegal-path','topology'])
    args = ap.parse_args()
    if args.stage: return stage(args.stage)
    files = fixture()
    if args.write: return v.write_files(ROOT / v.PACK, files)
    bad = [name for name, data in files.items() if not (ROOT / v.PACK / name).is_file() or (ROOT / v.PACK / name).read_bytes() != data]
    if bad: raise SystemExit('fixture mismatch: ' + ', '.join(bad))
    truth = json.loads(files[TRUTH])
    assert truth['checkpoints']['PN-01'] == list('GRYR')
    assert [s['sample'] for s in truth['slots']] == [[60+72*i,76] for i in range(4)]
    assert len({n for s in truth['slots'] for n in s['parent_to_scene'].values()}) == 12
    def entities(path):
        text = (ROOT / v.PACK / path).read_text(encoding='utf-8')
        return {int(m.group(1)): m.group(0) for m in re.finditer(r'stable_id: (\d+),.*?(?=\n        \),)', text, re.S)}
    child, parent, scene = (entities(path) for path in (v.SOURCES['C'], v.SOURCES['P'], SCENE))
    assert set(child) == {10, 11, 12} and set(parent) == {10, 20, 21, 22, 30, 31, 32}
    assert 'target_graphic: Entity(11)' in child[12]
    for pos in (20, 30):
        for j in range(3):
            assert f'instance_root_id: {pos}, source_entity_id: {10+j}' in parent[pos+j]
        assert f'target_graphic: Entity({pos+1})' in parent[pos+2]
    for i, slot in enumerate(truth['slots']):
        base, pos = slot['parent_root'], slot['position_id']
        for j in range(3):
            assert f'instance_root_id: {base}, source_entity_id: {pos+j}' in scene[base+pos+j]
        assert f'target_graphic: Entity({slot["reference_target"]})' in scene[base+pos+2]
        assert f'color: {v.ron_color("GRYR"[i])}' in scene[base+pos+1]
        assert f'anchored_position: ({40 + (i//2)*144:.1f}, -60.0)' in scene[base]
        assert f'anchored_position: ({(i%2)*72:.1f}, 0.0)' in scene[base+pos]
    assert 'overridden_fields: ["ui_image.color"]' in parent[21] and 'overridden_fields: []' in parent[31]
    assert 'overridden_fields: ["ui_image.color"]' in scene[221]
    assert all('overridden_fields: []' in scene[i] for i in (121, 131, 231))
    print('PASS: 4 assets and sidecars; G/R/Y/R, coordinates, member IDs, overrides and references')

if __name__ == '__main__': main()
