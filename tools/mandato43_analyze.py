"""Mandato 43 — Reproducible HDR, Radiometry, GI, Shadow, Glass, XeSS & Temporal Metric Analyzer."""
import json
import sys
from pathlib import Path
import numpy as np
from PIL import Image


def load_exr_rgb(path: Path) -> np.ndarray:
    """Load RGB float32 OpenEXR via OpenEXR/Imath, imageio, cv2, or Blender bpy fallback."""
    for loader in ("imageio", "cv2", "openexr"):
        try:
            if loader == "imageio":
                import imageio.v3 as iio
                arr = iio.imread(path)
                return np.asarray(arr[..., :3], dtype=np.float32)
            elif loader == "cv2":
                import os
                os.environ["OPENCV_IO_ENABLE_OPENEXR"] = "1"
                import cv2
                bgr = cv2.imread(str(path), cv2.IMREAD_ANYCOLOR | cv2.IMREAD_ANYDEPTH)
                if bgr is not None:
                    return np.asarray(bgr[..., ::-1], dtype=np.float32)
            elif loader == "openexr":
                import OpenEXR, Imath
                f = OpenEXR.InputFile(str(path))
                dw = f.header()["dataWindow"]
                w = dw.max.x - dw.min.x + 1
                h = dw.max.y - dw.min.y + 1
                pt = Imath.PixelType(Imath.PixelType.FLOAT)
                chans = [np.frombuffer(f.channel(c, pt), dtype=np.float32).reshape(h, w) for c in ("R", "G", "B")]
                return np.stack(chans, axis=-1)
        except Exception:
            continue
    # Pure-Python scanline / tiled float32/float16 OpenEXR fallback via bpy if available
    import bpy
    img = bpy.data.images.load(str(path), check_existing=False)
    w, h = img.size
    px = np.array(img.pixels[:], dtype=np.float32).reshape(h, w, 4)
    bpy.data.images.remove(img)
    # Blender bottom-to-top -> top-to-bottom
    return px[::-1, :, :3].copy()


def patch_medians(rgb: np.ndarray, rows=(0.5,), cols=6, win=3) -> list:
    h, w, _ = rgb.shape
    out = []
    for ry in rows:
        row_vals = []
        cy = int(round(ry * h))
        for i in range(cols):
            fx = 0.5 + (i - 2.5) * 0.15455
            cx = int(round(fx * w))
            y0, y1 = max(0, cy - win), min(h, cy + win + 1)
            x0, x1 = max(0, cx - win), min(w, cx + win + 1)
            patch = rgb[y0:y1, x0:x1, :]
            row_vals.append(round(float(np.median(patch)), 5))
        out.append(row_vals)
    return out


def exr_stats(path: Path) -> dict:
    rgb = load_exr_rgb(path)
    finite = np.isfinite(rgb)
    clean = np.where(finite, rgb, 0.0)
    return {
        "path": str(path),
        "shape": list(rgb.shape),
        "all_finite": bool(finite.all()),
        "nan_inf_count": int((~finite).sum()),
        "min_rgb": round(float(clean.min()), 6),
        "p50_rgb": round(float(np.percentile(clean, 50)), 6),
        "p99_rgb": round(float(np.percentile(clean, 99)), 6),
        "max_rgb": round(float(clean.max()), 4),
        "pct_gt_1_0": round(float((clean.max(axis=-1) > 1.0).mean() * 100.0), 3),
    }


def png_pair_metrics(path_a: Path, path_b: Path, out_side: Path = None, out_diff: Path = None) -> dict:
    a = np.asarray(Image.open(path_a).convert("RGB"), dtype=np.float32)
    b = np.asarray(Image.open(path_b).convert("RGB"), dtype=np.float32)
    ya = a @ np.array([0.2126, 0.7152, 0.0722], dtype=np.float32)
    yb = b @ np.array([0.2126, 0.7152, 0.0722], dtype=np.float32)
    diff = np.abs(ya - yb)
    mse = float(np.mean((a - b) ** 2))
    psnr = 99.0 if mse < 1e-6 else float(10.0 * np.log10((255.0 ** 2) / mse))
    if out_side is not None:
        Image.fromarray(np.hstack((a.astype(np.uint8), b.astype(np.uint8)))).save(out_side)
    if out_diff is not None:
        Image.fromarray(np.clip(diff * 4.0, 0, 255).astype(np.uint8)).save(out_diff)
    return {
        "a": str(path_a),
        "b": str(path_b),
        "mean_luma_a": round(float(ya.mean()), 3),
        "mean_luma_b": round(float(yb.mean()), 3),
        "luma_mad_0_255": round(float(diff.mean()), 4),
        "pct_delta_gt_4": round(float((diff > 4.0).mean() * 100.0), 3),
        "pct_delta_gt_8": round(float((diff > 8.0).mean() * 100.0), 3),
        "psnr_db": round(psnr, 3),
        "horiz_grad_a": round(float(np.abs(np.diff(ya, axis=1)).mean()), 4),
        "horiz_grad_b": round(float(np.abs(np.diff(yb, axis=1)).mean()), 4),
    }


if __name__ == "__main__":
    print("mandato43_analyze module ready")
