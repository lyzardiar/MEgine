"""Create isolated RuleTile-variant fault projects without changing the source project."""
import argparse, hashlib, json, re, shutil, sys
from pathlib import Path

SOURCE = Path(__file__).resolve().parents[1]
WORKSPACE = Path(__file__).resolve().parents[3]
EVIDENCE = WORKSPACE / 'tmp' / 'docs-artifacts' / 'tilemap-rule-tile-variant'
CASES = ('legal', 'missing-orange', 'missing-base', 'wrong-base-guid', 'missing-blue', 'dormant-invalid', 'atlas-repage', 'atlas-missing-page')

def io_path(path):
    """Keep long cooked generation paths usable on Windows."""
    if sys.platform != 'win32':
        return path
    name = str(path.absolute())
    if name.startswith('\\\\?\\'):
        return Path(name)
    if name.startswith('\\\\'):
        return Path('\\\\?\\UNC\\' + name[2:])
    return Path('\\\\?\\' + name)

def digest(path): return hashlib.sha256(path.read_bytes()).hexdigest()
def replace_one(path, old, new):
    data = path.read_text(encoding='utf-8-sig')
    if data.count(old) != 1: raise ValueError(f'{path}: expected exactly one {old!r}, got {data.count(old)}')
    path.write_text(data.replace(old, new), encoding='utf-8', newline='\n')
def remove_slice(project, number):
    meta = project / 'assets/Textures/VariantSwatches.png.meta'
    text = meta.read_text(encoding='utf-8-sig')
    pattern = rf'^[ \t]*\(id:[ \t]*{number}[ \t]*,[^\n]*\),?[ \t]*$'
    text, count = re.subn(pattern, '', text, flags=re.M)
    if count != 1: raise ValueError(f'{meta}: expected one full-line slice {number}, got {count}')
    meta.write_text(text, encoding='utf-8', newline='\n')
    atlas = project / 'assets/Atlases/VariantSwatches.spriteatlas.ron'
    text = atlas.read_text(encoding='utf-8-sig')
    text, count = re.subn(rf'^[ \t]*Sprite\([^\n]*slice_id:[ \t]*{number}[ \t]*\),?[ \t]*$', '', text, flags=re.M)
    if count != 1: raise ValueError(f'{atlas}: expected one full-line atlas entry {number}, got {count}')
    atlas.write_text(text, encoding='utf-8', newline='\n')
def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--source', type=Path, default=SOURCE, help='complete staged project containing supplied fixed texture and atlas')
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--case', choices=CASES, action='append', required=True)
    parser.add_argument('--page-relative', help='published page relative to isolated project; required for atlas-missing-page')
    args=parser.parse_args(); source=args.source.resolve(); out=args.output.resolve(); safe=EVIDENCE.resolve()
    if not out.is_relative_to(safe) or out == safe: raise ValueError(f'output must be a new subdirectory of {safe}')
    if out.exists(): raise ValueError(f'output already exists: {out}')
    required=['meproject.ron','assets/Textures/VariantSwatches.png','assets/Textures/VariantSwatches.png.meta','assets/Atlases/VariantSwatches.spriteatlas.ron','assets/Atlases/VariantSwatches.spriteatlas.ron.meta','assets/Tiles/A.ruletile.ron','assets/Tiles/V.ruletilevariant.ron']
    missing=[p for p in required if not (source/p).is_file()]
    if missing: raise FileNotFoundError('required staged assets missing: '+', '.join(missing))
    if 'atlas-missing-page' in args.case and not args.page_relative: raise ValueError('--page-relative required for atlas-missing-page')
    out.mkdir(parents=True); results=[]
    for name in dict.fromkeys(args.case):
        display_project = out/name/'project'
        project = io_path(display_project)
        shutil.copytree(io_path(source), project)
        baseline=WORKSPACE/'assets/tilemap-rule-tile'
        if not baseline.is_dir(): raise FileNotFoundError(f'original RuleTile fixture missing: {baseline}')
        shutil.copytree(baseline,project/'assets/tilemap-rule-tile',dirs_exist_ok=True)
        removed_page = None
        if name=='missing-orange': remove_slice(project,5)
        elif name=='missing-blue': remove_slice(project,2)
        elif name=='missing-base':
            for suffix in ('','.meta'): (project/('assets/Tiles/A.ruletile.ron'+suffix)).unlink()
        elif name=='wrong-base-guid':
            m=project/'assets/Tiles/A.ruletile.ron.meta'; text=m.read_text(encoding='utf-8-sig'); text,n=re.subn(r'guid:\s*\(\([^)]*\)\)', 'guid: ((1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16))',text,count=1)
            if n != 1: raise ValueError('base sidecar GUID not found')
            m.write_text(text,encoding='utf-8',newline='\n')
        elif name=='dormant-invalid':
            f=project/'assets/Tiles/V.ruletilevariant.ron'; text=f.read_text(encoding='utf-8-sig'); marker='rule_overrides: ['
            if text.count(marker)!=1: raise ValueError('variant overrides not found')
            text=text.replace(marker,marker+'(rule_id: 999, sprite: (guid: ((77, 142, 74, 53, 67, 35, 82, 176, 174, 100, 116, 32, 56, 191, 59, 1)), slice_id: 999, path: "assets/Textures/VariantSwatches.png")), ',1);f.write_text(text,encoding='utf-8',newline='\n')
        elif name=='atlas-repage':
            atlas=project/'assets/Atlases/VariantSwatches.spriteatlas.ron'
            text=atlas.read_text(encoding='utf-8-sig')
            pattern=r'^[ \t]*Sprite\([^\n]*slice_id:[ \t]*(\d+)[ \t]*\),?[ \t]*$'
            matches=list(re.finditer(pattern,text,re.M)); orange=[m for m in matches if int(m.group(1))==5]
            if len(matches)!=8 or len(orange)!=1: raise ValueError('expected eight atlas entries including one orange slice')
            original=re.sub(pattern,lambda m:'' if int(m.group(1))==5 else m.group(0),text,flags=re.M)
            separate=re.sub(pattern,lambda m:m.group(0) if int(m.group(1))==5 else '',text,flags=re.M)
            atlas.write_text(original,encoding='utf-8',newline='\n')
            extra=project/'assets/Atlases/VariantSwatchesOrange.spriteatlas.ron';extra.write_text(separate,encoding='utf-8',newline='\n')
            Path(str(extra)+'.meta').write_text('(schema_version: 2, guid: ((122, 60, 250, 95, 134, 91, 91, 20, 177, 58, 75, 62, 216, 55, 205, 62)), importer: SpriteAtlas)\n',encoding='utf-8',newline='\n')
        elif name=='atlas-missing-page':
            rel=Path(args.page_relative)
            if not rel.is_relative_to(Path('Library/Cache/sprite-atlas')) or '..' in rel.parts or not re.fullmatch(r'page-.*\.mcook', rel.name):
                raise ValueError('page path must be a project-relative cooked atlas page')
            page=(project/rel).resolve()
            catalog=project/'Library/Cache/sprite-atlas/catalog.ron'
            if not page.is_relative_to(project.resolve()) or not page.is_file() or not catalog.is_file():
                raise ValueError('published atlas catalog and page required inside isolated project')
            removed_page = {'path': rel.as_posix(), 'sha256': digest(page)}
            page.unlink()
        files={str(p.relative_to(project)).replace('\\','/'):digest(p) for p in sorted(project.rglob('*')) if p.is_file()}
        row = {'case':name,'project':str(display_project),'files_sha256':files}
        if removed_page is not None: row['removed_page'] = removed_page
        results.append(row)
    (out/'cases.json').write_text(json.dumps(results,indent=2)+'\n',encoding='utf-8'); print('isolated cases',len(results)); return 0
if __name__=='__main__':
    try: sys.exit(main())
    except (OSError,ValueError) as error: print(f'error: {error}',file=sys.stderr);sys.exit(1)
