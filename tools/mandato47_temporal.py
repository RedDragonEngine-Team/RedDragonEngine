"""Evaluate settled and moving intervals separately in RDE_SEQUENCE captures."""
from pathlib import Path
import json
import sys
import numpy as np


def residual(a, b):
    # Estimate one integer translation per 16x16 tile on a sparse grid.
    # Measure only held-out samples. Exclude a full tile around the image.
    h, w = (np.array(a.shape[:2]) // 16 - 2) * 16
    yy, xx = np.mgrid[16:h+16:16, 16:w+16:16]
    def gather(img, dx, dy, start):
        sy, sx = np.mgrid[start:16:4, start:16:4].reshape(2, -1)
        return img[(yy + dy)[..., None]+sy, (xx + dx)[..., None]+sx]
    target = gather(b, 0, 0, 0)
    cost = np.full(xx.shape, np.inf)
    dx, dy = np.zeros_like(xx), np.zeros_like(yy)
    for step in (4, 2, 1):
        cx, cy = dx.copy(), dy.copy()
        for u in (0, -step, step):
            for v in (0, -step, step):
                error = np.abs(gather(a, cx+u, cy+v, 0)-target).sum(axis=(2, 3))
                better = error < cost
                dx[better], dy[better], cost[better] = cx[better]+u, cy[better]+v, error[better]
    return np.abs(gather(a, dx, dy, 2)-gather(b, 0, 0, 2)).mean()


def measure(directory):
    meta = json.loads(next(directory.glob("*.json")).read_text())
    w, h = meta["extent"]
    files = sorted(directory.glob("*.rgba"))
    assert len(files) == len(meta["frames"]) == 600
    def rgb(i):
        assert files[i].stem.endswith(f"_{i:04}")
        return np.fromfile(files[i], np.uint8).reshape(h,w,4)[:,:,:3].astype(np.int16)
    out = {"extent":[w,h], "frames":len(files)}
    for start, stop, label in [(12,60,"static"), (552,600,"recovered")]:
        prev = rgb(start-1)
        mad, above = [], []
        for i in range(start,stop):
            current = rgb(i)
            diff = np.abs(current-prev)
            mad.append(diff.mean())
            above.append((diff.max(axis=2)>8).mean())
            prev = current
        out[label] = dict(mad=float(np.mean(mad)), fraction_above8=float(np.mean(above)))
    for start, stop, label in [(66,240,"pan"),(246,360,"motion_and_sun"),(366,480,"fov")]:
        values = [residual(rgb(i-1),rgb(i)) for i in range(start,stop,6)]
        out[label] = dict(pairs=len(values),motion_compensated_mad=float(np.mean(values)))
    return out


if __name__ == "__main__":
    root = Path(sys.argv[1])
    data = {n:measure(root/n/"frame_sequences") for n in sys.argv[2:]}
    Path("docs/MANDATO_47_TEMPORAL_METRICS.json").write_text(json.dumps(data,indent=2)+"\n")

