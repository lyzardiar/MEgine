from pathlib import Path
from PIL import Image, ImageChops
import subprocess, json, re, hashlib, os, shutil, sys
root=Path.cwd(); out=root/'tmp/docs-artifacts/sprite-swap-legacy'; out.mkdir(parents=True,exist_ok=True)
project=root/'tmp/docs-artifacts/testing-batches/canvas-standard-controls/editor/project'
legacy=project/'assets/canvas-sprite-swap/Legacy.mscene.bin'; legacy.parent.mkdir(parents=True,exist_ok=True)
shutil.copyfile(root/'assets/canvas-sprite-swap/Legacy.mscene.bin', legacy)
shutil.copyfile(root/'assets/canvas-sprite-swap/Legacy.mscene.bin.meta', Path(str(legacy)+'.meta'))
player=Path(os.environ['CARGO_TARGET_DIR'])/'release/me-player.exe'
source=(root/'assets/canvas-sprite-swap/legacy-events.ron').read_text().splitlines()
events=[re.sub(r'\s*//.*','',x).strip().rstrip(',') for x in source if re.match(r'\s*(Move|Press|Release|KeyDown|KeyUp|FocusLost)',x)]
assert len(events)==13
rois={'button':[600,180,960,260],'toggle_target':[84,500,108,524],'toggle_check':[89,505,103,519]}
rows=[]
for step in range(len(events)+1):
    script=out/f'prefix-{step:02}.ron'; script.write_text('[\n'+''.join('    '+e+',\n' for e in events[:step])+']\n')
    result={}
    for kind,scene in [('ron','assets/canvas-standard-controls/scenes/Main.mscene.ron'),('bin','assets/canvas-sprite-swap/Legacy.mscene.bin')]:
        png=out/f'{kind}-{step:02}.png'; cmd=[str(player),'--project',str(project),'--scene',scene,'--width','1280','--height','720','--headless-capture',str(png)]
        cmd += ['--canvas-event-script',str(script)] if step else ['--frames','0']
        proc=subprocess.run(cmd, cwd=root, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, encoding='utf-8',errors='replace')
        (out/f'{kind}-{step:02}.log').write_text(proc.stdout,encoding='utf8')
        if proc.returncode: raise RuntimeError(f'{kind} step {step} exit {proc.returncode}: {proc.stdout[-1000:]}')
        result[kind]=Image.open(png).convert('RGBA')
    logs=[]
    for kind in ('ron','bin'):
        logs.append([line for line in (out/f'{kind}-{step:02}.log').read_text(encoding='utf8').splitlines() if line.startswith(('Canvas click:','Canvas toggle:'))])
    if logs[0] != logs[1]: raise RuntimeError(f'event mismatch at step {step}')
    values={}
    for name,box in rois.items():
        a=result['ron'].crop(box); b=result['bin'].crop(box)
        diff=ImageChops.difference(a,b); n=sum(x!=(0,0,0,0) for x in diff.getdata()); maxdiff=max((max(x) for x in diff.getdata()),default=0)
        values[name]={'box':box,'difference_pixels':n,'max_channel_delta':maxdiff,'ron_rgba_sha256':hashlib.sha256(a.tobytes()).hexdigest()}
    rows.append({'step':step,'event':events[step-1] if step else 'initial','logs':logs[0],'roi':values})
(out/'legacy-comparison.json').write_text(json.dumps(rows,indent=2)+'\n')
failures=sum(v['difference_pixels']>0 for r in rows for v in r['roi'].values())
print(f'Capture complete: {len(rows)} steps x 2 archives; differing ROI checkpoints: {failures}')
if failures: sys.exit(1)
