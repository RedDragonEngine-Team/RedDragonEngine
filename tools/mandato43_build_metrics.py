"""Mandato 43 — Aggregate all EXR, Cycles, GI, Door Occlusion, Glass, Shadow, XeSS & Temporal Metrics."""
import json
from pathlib import Path
import numpy as np
from PIL import Image
from mandato43_analyze import load_exr_rgb, patch_medians, exr_stats, png_pair_metrics

M42_ROOT = Path(r"D:\rde-m42-evidence")
M43_ROOT = Path(r"D:\rde-m43-evidence")
COMP_DIR = M43_ROOT / "comparisons"
COMP_DIR.mkdir(parents=True, exist_ok=True)


def run_batch1_analysis():
    report = {}

    # 1. HDR Radiance Chart [0.18, 1, 4, 16, 64, 256] across Cycles, PT (64..512), Raster Pre/Post, RTX Pre/Post
    hdr_sec = {}
    cyc_em = M42_ROOT / "cycles_emission.exr"
    if cyc_em.exists():
        hdr_sec["cycles_emission_patches"] = patch_medians(load_exr_rgb(cyc_em), rows=(0.5,))[0]

    ras_pre = M43_ROOT / "hdr_raster" / "screenshots" / "m43_prod_08_radiance_chart.exr"
    ras_post = M43_ROOT / "hdr_raster" / "screenshots" / "m43_prod_08_radiance_chart.post.exr"
    if ras_pre.exists():
        hdr_sec["raster_pre_resolve_patches"] = patch_medians(load_exr_rgb(ras_pre), rows=(0.5,))[0]
        hdr_sec["raster_pre_stats"] = exr_stats(ras_pre)
    if ras_post.exists():
        hdr_sec["raster_post_resolve_patches"] = patch_medians(load_exr_rgb(ras_post), rows=(0.5,))[0]
        hdr_sec["raster_post_stats"] = exr_stats(ras_post)

    rtx_pre = M43_ROOT / "hdr_rtx" / "screenshots" / "m43_prod_08_radiance_chart.exr"
    rtx_post = M43_ROOT / "hdr_rtx" / "screenshots" / "m43_prod_08_radiance_chart.post.exr"
    if rtx_pre.exists():
        hdr_sec["rtx_linear_patches"] = patch_medians(load_exr_rgb(rtx_pre), rows=(0.5,))[0]
        hdr_sec["rtx_linear_stats"] = exr_stats(rtx_pre)
    if rtx_post.exists():
        hdr_sec["rtx_post_resolve_patches"] = patch_medians(load_exr_rgb(rtx_post), rows=(0.5,))[0]
        hdr_sec["rtx_post_stats"] = exr_stats(rtx_post)

    for spp in (64, 128, 256, 512):
        pt_em = M43_ROOT / "hdr_raster" / f"pt_7_spp{spp}.exr"
        if pt_em.exists():
            hdr_sec[f"pt_emission_spp{spp}"] = patch_medians(load_exr_rgb(pt_em), rows=(0.5,))[0]

    # Living room pre/post EXR & RTX EXR stats
    lr_pre = M43_ROOT / "full_m43" / "screenshots" / "m43_prod_01_modern_living_room.exr"
    lr_post = M43_ROOT / "full_m43" / "screenshots" / "m43_prod_01_modern_living_room.post.exr"
    lr_rtx = M43_ROOT / "hdr_rtx" / "screenshots" / "m43_prod_01_modern_living_room.exr"
    if lr_pre.exists():
        hdr_sec["living_room_pre_exr"] = exr_stats(lr_pre)
    if lr_post.exists():
        hdr_sec["living_room_post_exr"] = exr_stats(lr_post)
    if lr_rtx.exists():
        hdr_sec["living_room_rtx_exr"] = exr_stats(lr_rtx)
    report["hdr_validation"] = hdr_sec

    # 2. White Furnace & Multi-SPP Path Tracer Convergence vs Cycles 4.3
    furn_sec = {}
    rows3 = (0.225, 0.5, 0.775)
    cyc_fu = M42_ROOT / "cycles_furnace.exr"
    if cyc_fu.exists():
        furn_sec["cycles_4_3_128spp"] = patch_medians(load_exr_rgb(cyc_fu), rows=rows3)
    ras_fu = M43_ROOT / "hdr_raster" / "screenshots" / "m43_prod_09_white_furnace.exr"
    ras_fu_post = M43_ROOT / "hdr_raster" / "screenshots" / "m43_prod_09_white_furnace.post.exr"
    if ras_fu.exists():
        furn_sec["raster_pre_resolve"] = patch_medians(load_exr_rgb(ras_fu), rows=rows3)
    if ras_fu_post.exists():
        furn_sec["raster_post_resolve"] = patch_medians(load_exr_rgb(ras_fu_post), rows=rows3)
    rtx_fu = M43_ROOT / "hdr_rtx" / "screenshots" / "m43_prod_09_white_furnace.exr"
    if rtx_fu.exists():
        furn_sec["rtx_hybrid"] = patch_medians(load_exr_rgb(rtx_fu), rows=rows3)
    for spp in (64, 128, 256, 512):
        pt_fu = M43_ROOT / "hdr_raster" / f"pt_8_spp{spp}.exr"
        if pt_fu.exists():
            furn_sec[f"pt_m43_spp{spp}"] = patch_medians(load_exr_rgb(pt_fu), rows=rows3)
    pt_fu_s314 = M43_ROOT / "hdr_raster" / "pt_8_seed314.exr"
    if pt_fu_s314.exists():
        furn_sec["pt_m43_spp128_seed314"] = patch_medians(load_exr_rgb(pt_fu_s314), rows=rows3)

    # Colored grazing convergence (Scene 14, 64 -> 512 SPP RMSE vs 512 SPP)
    pt14_512 = M43_ROOT / "hdr_raster" / "pt_14_spp512.exr"
    if pt14_512.exists():
        ref512 = load_exr_rgb(pt14_512)
        conv14 = {}
        for spp in (64, 128, 256, 512):
            p = M43_ROOT / "hdr_raster" / f"pt_14_spp{spp}.exr"
            if p.exists():
                cur = load_exr_rgb(p)
                conv14[f"spp{spp}_rmse_vs_512"] = round(float(np.sqrt(np.mean((cur - ref512) ** 2))), 5)
                conv14[f"spp{spp}_mean_rgb"] = [round(float(cur[..., c].mean()), 5) for c in range(3)]
        furn_sec["colored_grazing_pt_convergence"] = conv14
    report["furnace_and_reference"] = furn_sec

    # 3. Off-Screen GI & Door Closed vs Open Comparisons
    gi_sec = {}
    c_off = M43_ROOT / "gi_off" / "screenshots" / "m43_prod_10_cornell_offscreen_gi.png"
    c_on = M43_ROOT / "gi_on" / "screenshots" / "m43_prod_10_cornell_offscreen_gi.png"
    if c_off.exists() and c_on.exists():
        gi_sec["cornell_offscreen_gi_off_vs_on"] = png_pair_metrics(
            c_off, c_on, COMP_DIR / "cornell_gi_off_vs_on.png", COMP_DIR / "cornell_gi_diff4.png"
        )
        # Measure red/green color bleeding on left vs right side of white central region in EXR!
        c_exr = M43_ROOT / "gi_on" / "screenshots" / "m43_prod_10_cornell_offscreen_gi.post.exr"
        if c_exr.exists():
            arr = load_exr_rgb(c_exr)
            h, w, _ = arr.shape
            left_box_face = arr[int(h * 0.42):int(h * 0.62), int(w * 0.33):int(w * 0.41), :]
            right_box_face = arr[int(h * 0.52):int(h * 0.68), int(w * 0.56):int(w * 0.64), :]
            gi_sec["cornell_left_box_rgb_mean"] = [round(float(left_box_face[..., c].mean()), 5) for c in range(3)]
            gi_sec["cornell_right_box_rgb_mean"] = [round(float(right_box_face[..., c].mean()), 5) for c in range(3)]

    d_closed = M43_ROOT / "gi_on" / "screenshots" / "m43_prod_11_two_rooms_door_closed.png"
    d_open = M43_ROOT / "gi_on" / "screenshots" / "m43_prod_12_two_rooms_door_open.png"
    d_closed_off = M43_ROOT / "gi_off" / "screenshots" / "m43_prod_11_two_rooms_door_closed.png"
    if d_closed.exists() and d_open.exists():
        gi_sec["two_rooms_door_closed_vs_open"] = png_pair_metrics(
            d_closed, d_open, COMP_DIR / "two_rooms_closed_vs_open.png", COMP_DIR / "two_rooms_door_diff4.png"
        )
    if d_closed_off.exists() and d_closed.exists():
        gi_sec["two_rooms_leak_check_gi_off_vs_closed"] = png_pair_metrics(
            d_closed_off, d_closed, COMP_DIR / "two_rooms_leak_check.png", COMP_DIR / "two_rooms_leak_diff4.png"
        )

    lr_gi_off = M43_ROOT / "gi_off" / "screenshots" / "m43_prod_01_modern_living_room.png"
    lr_gi_on = M43_ROOT / "full_m43" / "screenshots" / "m43_prod_01_modern_living_room.png"
    if lr_gi_off.exists() and lr_gi_on.exists():
        gi_sec["living_room_gi_off_vs_on"] = png_pair_metrics(
            lr_gi_off, lr_gi_on, COMP_DIR / "living_room_gi_off_vs_on.png", COMP_DIR / "living_room_gi_diff4.png"
        )
    report["global_illumination"] = gi_sec

    # 4. SSR Reflections & M42 vs M43 Window Glass Readability
    refl_sec = {}
    for sname in ("01_modern_living_room", "05_reflective_glass_showroom", "06_night_wet_neon_urban"):
        p_off = M43_ROOT / "no_ssr" / "screenshots" / f"m43_prod_{sname}.png"
        p_on = M43_ROOT / "full_m43" / "screenshots" / f"m43_prod_{sname}.png"
        if p_off.exists() and p_on.exists():
            refl_sec[f"ssr_off_vs_on_{sname}"] = png_pair_metrics(
                p_off, p_on, COMP_DIR / f"ssr_off_vs_on_{sname}.png", COMP_DIR / f"ssr_diff4_{sname}.png"
            )

    # Compare M42 finalLook vs M43 full_m43 on Apartment & Window crop (x=1210..1690, y=225..545)
    m42_lr = M42_ROOT / "finalLook" / "screenshots" / "m42_prod_01_modern_living_room.png"
    if m42_lr.exists() and lr_gi_on.exists():
        refl_sec["m42_finalLook_vs_m43_living_room"] = png_pair_metrics(
            m42_lr, lr_gi_on, COMP_DIR / "m42_vs_m43_living_room.png", COMP_DIR / "m42_vs_m43_living_diff4.png"
        )
        im42 = np.asarray(Image.open(m42_lr).convert("RGB"), dtype=np.float32)
        im43 = np.asarray(Image.open(lr_gi_on).convert("RGB"), dtype=np.float32)
        for cname, x, y in [("window", 1210, 225), ("fabric", 90, 610), ("curtain", 710, 260), ("wood", 870, 685)]:
            c42 = im42[y:y + 320, x:x + 480]
            c43 = im43[y:y + 320, x:x + 480]
            Image.fromarray(np.hstack([c42.astype(np.uint8), c43.astype(np.uint8)])).save(
                COMP_DIR / f"crop_m42_vs_m43_{cname}.png"
            )
            y42 = c42 @ np.array([0.2126, 0.7152, 0.0722], dtype=np.float32)
            y43 = c43 @ np.array([0.2126, 0.7152, 0.0722], dtype=np.float32)
            refl_sec[f"crop_{cname}"] = {
                "m42_luma_p10_p50_p90": [round(float(v), 2) for v in np.percentile(y42, [10, 50, 90])],
                "m43_luma_p10_p50_p90": [round(float(v), 2) for v in np.percentile(y43, [10, 50, 90])],
                "m42_contrast_std": round(float(y42.std()), 3),
                "m43_contrast_std": round(float(y43.std()), 3),
                "m42_grad": round(float(np.abs(np.diff(y42, axis=1)).mean()), 4),
                "m43_grad": round(float(np.abs(np.diff(y43, axis=1)).mean()), 4),
            }
    report["reflections_and_glass"] = refl_sec

    out_path = M43_ROOT / "batch1_analysis.json"
    out_path.write_text(json.dumps(report, indent=2))
    print(f"Wrote {out_path}")


if __name__ == "__main__":
    run_batch1_analysis()
