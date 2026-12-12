from PIL import Image
import numpy as np
import json
from pathlib import Path
import sys
e=Path(sys.argv[1])
folder=e/'frame_sequences'
meta=json.loads(next(folder.glob('*.json')).read_text())
w,h=meta['extent']
paths=sorted(folder.glob('*.rgba'))
assert len(paths)==len(meta['frames'])==600
diff=[]
orig=None
for i,p in enumerate(paths):
 assert p.stem.endswith(f'_{i:04d}')
 a=np.fromfile(p,dtype=np.uint8).reshape(h,w,4)
 if i in (0,59,180,359,360,479,480,539,540,599):
  Image.fromarray(a[:,:,:3]).save(folder.parent/f'{i}.png')
 f=a[::3,::3,:3].astype('float32')
 y=f[:,:,0]*0.2126+f[:,:,1]*0.7152+f[:,:,2]*0.0722
 if i==0: orig=y.copy();prev=y
 if i==59: orig=y.copy()
 d=np.abs(y-prev)
 diff.append(dict(frame=i,mean=float(y.mean()),mad=float(d.mean()),p99=float(np.percentile(d,99)),above8=float((d>8).mean()),from59=float(np.abs(y-orig).mean()),history=meta['frames'][i]['history']))
 prev=y
windows={}
for k,l,r in [('static',12,60),('slow',60,240),('fast',240,360),('fov',361,480),('dim',492,540),('return',552,600)]:
 windows[k]={metric:float(np.mean([d[metric] for d in diff[l:r]])) for metric in ('mean','mad','p99','above8','from59','history')}
print(windows)
(e/'temporal.json').write_text(json.dumps(dict(windows=windows,samples=diff),indent=2))
