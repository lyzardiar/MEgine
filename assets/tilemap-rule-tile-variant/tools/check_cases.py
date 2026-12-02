"""Check isolated fixture mutations and sidecar pairing; does not claim runtime acceptance."""
import argparse,hashlib,json,re,sys
from pathlib import Path

def sha(p): return hashlib.sha256(p.read_bytes()).hexdigest()
def main():
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('output',type=Path);args=parser.parse_args();root=args.output.resolve();rows=json.loads((root/'cases.json').read_text(encoding='utf-8'));errors=[]
    for row in rows:
        name=row['case'];project=Path(row['project']).resolve()
        if not project.is_relative_to(root) or not project.is_dir(): errors.append(f'{name}: project outside output');continue
        for rel,expected in row['files_sha256'].items():
            path=(project/rel).resolve()
            if not path.is_relative_to(project) or not path.is_file() or sha(path)!=expected: errors.append(f'{name}: fingerprint mismatch {rel}')
        meta=(project/'assets/Textures/VariantSwatches.png.meta').read_text(encoding='utf-8-sig');atlas=(project/'assets/Atlases/VariantSwatches.spriteatlas.ron').read_text(encoding='utf-8-sig')
        ids={int(x) for x in re.findall(r'\(id:\s*(\d+)',meta)};entries={int(x) for x in re.findall(r'slice_id:\s*(\d+)',atlas)};expected=set(range(1,9))-({5} if name=='missing-orange' else {2} if name=='missing-blue' else set())
        if name=='atlas-repage':
            extra=project/'assets/Atlases/VariantSwatchesOrange.spriteatlas.ron'
            if not extra.is_file() or not Path(str(extra)+'.meta').is_file(): errors.append(f'{name}: separate atlas or sidecar missing')
            else:
                extra_ids={int(x) for x in re.findall(r'slice_id:\s*(\d+)',extra.read_text(encoding='utf-8-sig'))}
                if extra_ids!={5} or 5 in entries: errors.append(f'{name}: orange slice not exclusively moved')
                entries |= extra_ids
        if ids!=expected or entries!=expected: errors.append(f'{name}: sprite/atlas slice sets differ: {sorted(ids)} {sorted(entries)}')
        base=project/'assets/Tiles/A.ruletile.ron';side=Path(str(base)+'.meta');want=name!='missing-base'
        if base.exists()!=want or side.exists()!=want: errors.append(f'{name}: base asset/sidecar state differs')
        for path in (project/'assets').rglob('*'):
            if path.is_file() and path.name.endswith(('.tile.ron','.ruletile.ron','.ruletilevariant.ron','.mscene.ron')) and not Path(str(path)+'.meta').is_file(): errors.append(f'{name}: missing sidecar {path.relative_to(project)}')
        print(name,'FAIL' if any(x.startswith(name+':') for x in errors) else 'PASS')
    print('cases',len(rows),'errors',len(errors));[print('ERROR',x,file=sys.stderr) for x in errors];return int(bool(errors))
if __name__=='__main__': sys.exit(main())
