"""Paired display measurements. Run with the evidence root as the only argument."""
import json
from pathlib import Path
import sys
import numpy as np
from PIL import Image

root = Path(sys.argv[1])
out = root / 'comparisons'
out.mkdir(exist_ok=True)
metrics = {}

def read(folder, scene):
    path, = (root / folder / 'screenshots').glob('*_' + scene + '_*.png')
    rgb = np.asarray(Image.open(path).convert('RGB'))
    assert rgb.shape == (1080, 1920, 3)
    y = (rgb @ np.array([.2126,.7152,.0722], dtype=np.float32))
    return rgb, y, dict(path=str(path.relative_to(root)), p01_50_99=np.percentile(y,[1,50,99]).tolist(),
        full_black=float((rgb.max(2)==0).mean()), any_255=float((rgb.max(2)==255).mean()),
        mean_horizontal_gradient=float(np.abs(np.diff(y,axis=1)).mean()))

def pair(first, second, scene):
    key = f'{scene}_{first}_{second}'
    a, ya, ma = read(first,scene)
    b, yb, mb = read(second,scene)
    delta = np.abs(ya-yb)
    metrics[key] = dict(before=ma,after=mb,display_luma_mad=float(delta.mean()),
                        fraction_delta_gt8=float((delta>8).mean()))
    Image.fromarray(np.hstack((a,b))).save(out / (key+'.png'))
    Image.fromarray(np.minimum(255,delta*4).astype('uint8')).save(out / (key+'_diff4.png'))
    if scene=='01':
        for name,x,y in [('fabric',90,610),('curtain',710,260),('wood',870,685),('window',1210,225)]:
            Image.fromarray(np.hstack([i[y:y+320,x:x+480] for i in (a,b)])).save(out/(key+'_'+name+'.png'))

for scene in ('01','03','05','06','07'):
    pair('controlled','full',scene)
    pair('controlled','finalLook',scene)
for variant in ('noSSR','noGI'):
    pair(variant,'matched','01')
pair('controlled','stable','01')
pair('stable','finalLook','01')
(out / 'metrics.json').write_text(json.dumps(metrics,indent=2))
