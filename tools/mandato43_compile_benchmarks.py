"""Mandato 43 — Aggregate 5x Alternating Release Benchmarks, Pass Timings & 600-Frame Temporal Results."""
import json
from pathlib import Path
import numpy as np
from mandato43_analyze import png_pair_metrics

M43_ROOT = Path(r"D:\rde-m43-evidence")
DOCS_ROOT = Path(r"D:\RedDragonEngine-M42\docs")


def summarize_reps(tag: str) -> dict:
    gpu_p50s, gpu_p99s, wall_p50s, wall_fpss = [], [], [], []
    resolve_ms, xess_ms, rtx_ms, shadow_ms, opaque_ms, trans_ms = [], [], [], [], [], []
    vram_bytes = []
    internal_res = None
    out_res = None
    shadow_pass_flags = []
    for rep in range(1, 6):
        f = M43_ROOT / "benchmarks" / f"rep{rep}_{tag}" / "results.json"
        if not f.exists():
            continue
        d = json.loads(f.read_text())
        s = d["scenes"][0]
        p = d["measured_pass_timings"][0]
        internal_res = s.get("internal_resolution", s["resolution"])
        out_res = s["resolution"]
        gpu_p50s.append(s["gpu_frame_p50_ms"])
        gpu_p99s.append(s["gpu_frame_p99_ms"])
        wall_p50s.append(s["wall_frame_p50_ms"])
        wall_fpss.append(s["wall_fps"])
        vram_bytes.append(s["tracked_local_bytes"])
        shadow_pass_flags.append(bool(s["frame_signature"]["features"]["shadow_pass"]))
        resolve_ms.append(p["live_compute_hiz_ssr_and_taa_resolve_ms"])
        xess_ms.append(p.get("xess_execute_and_velocity_ms", 0.0))
        rtx_ms.append(p.get("rtx_hybrid_rayquery_ms", 0.0))
        shadow_ms.append(p["shadow_atlas_ms"])
        opaque_ms.append(p["opaque_pbr_lighting_ms"])
        trans_ms.append(p["translucent_and_particles_ms"])

    if not gpu_p50s:
        return {}
    med_gpu = float(np.median(gpu_p50s))
    return {
        "variant": tag,
        "repetitions": len(gpu_p50s),
        "output_resolution": out_res,
        "internal_resolution": internal_res,
        "rep_gpu_p50_ms": [round(x, 4) for x in gpu_p50s],
        "gpu_p50_median_ms": round(med_gpu, 4),
        "gpu_p50_mean_ms": round(float(np.mean(gpu_p50s)), 4),
        "gpu_p50_std_ms": round(float(np.std(gpu_p50s)), 4),
        "gpu_p99_median_ms": round(float(np.median(gpu_p99s)), 4),
        "gpu_reciprocal_fps_median": round(1000.0 / med_gpu, 2) if med_gpu > 0 else 0.0,
        "wall_p50_median_ms": round(float(np.median(wall_p50s)), 4),
        "wall_fps_median": round(float(np.median(wall_fpss)), 2),
        "vram_device_local_mib": round(float(np.median(vram_bytes)) / (1024.0 * 1024.0), 2),
        "shadow_pass_active_all_reps": all(shadow_pass_flags),
        "passes_median_ms": {
            "shadow_atlas_ms": round(float(np.median(shadow_ms)), 4),
            "opaque_pbr_lighting_ms": round(float(np.median(opaque_ms)), 4),
            "translucent_and_particles_ms": round(float(np.median(trans_ms)), 4),
            "hiz_ssr_gi_and_taa_resolve_ms": round(float(np.median(resolve_ms)), 4),
            "xess_execute_and_velocity_ms": round(float(np.median(xess_ms)), 4),
            "rtx_hybrid_rayquery_ms": round(float(np.median(rtx_ms)), 4),
        },
    }


def main():
    variants = [
        "full_taa",
        "xess_uq104",
        "xess_q103",
        "base_taa",
        "active_shadows",
        "rtx_hybrid",
    ]
    alternating_summary = {v: summarize_reps(v) for v in variants}

    # Multi-res summary (720p, 1080p, 1440p, 4K)
    multires = {}
    for label, folder in [
        ("720p", "res_720p"),
        ("1080p", "full_m43"),
        ("1440p", "res_1440p"),
        ("4K", "res_4k"),
    ]:
        rf = M43_ROOT / folder / "results.json"
        if rf.exists():
            d = json.loads(rf.read_text())
            s = d["scenes"][0]
            p = d["measured_pass_timings"][0]
            multires[label] = {
                "resolution": s["resolution"],
                "internal_resolution": s.get("internal_resolution", s["resolution"]),
                "gpu_frame_p50_ms": round(s["gpu_frame_p50_ms"], 4),
                "gpu_frame_p95_ms": round(s["gpu_frame_p95_ms"], 4),
                "gpu_frame_p99_ms": round(s["gpu_frame_p99_ms"], 4),
                "gpu_reciprocal_fps": round(s["gpu_reciprocal_p50"], 2),
                "wall_frame_p50_ms": round(s["wall_frame_p50_ms"], 4),
                "wall_fps": round(s["wall_fps"], 2),
                "vram_device_local_mib": round(s["tracked_local_bytes"] / (1024.0 * 1024.0), 2),
                "passes_ms": p,
            }

    # All scenes 1080p from full_m43 + gi_on
    all_scenes = []
    all_passes = []
    for folder in ("full_m43", "gi_on"):
        rf = M43_ROOT / folder / "results.json"
        if rf.exists():
            d = json.loads(rf.read_text())
            for s in d["scenes"]:
                all_scenes.append({
                    "scene": s["scene"],
                    "resolution": s["resolution"],
                    "triangle_count": s["triangle_count"],
                    "entity_count": s["entity_count"],
                    "gpu_frame_p50_ms": round(s["gpu_frame_p50_ms"], 4),
                    "gpu_frame_p99_ms": round(s["gpu_frame_p99_ms"], 4),
                    "gpu_reciprocal_fps": round(s["gpu_reciprocal_p50"], 2),
                    "wall_frame_p50_ms": round(s["wall_frame_p50_ms"], 4),
                    "wall_fps": round(s["wall_fps"], 2),
                    "shadow_pass": s["frame_signature"]["features"]["shadow_pass"],
                    "ssr_pass": s["frame_signature"]["features"]["ssr_pass"],
                    "vram_device_local_mib": round(s["tracked_local_bytes"] / (1024.0 * 1024.0), 2),
                    "screenshot_png": s["screenshot_png"],
                })
            for p in d["measured_pass_timings"]:
                all_passes.append(p)

    # Temporal 600-frame results (DragonTemporal M43 vs Live XeSS-SR Ultra Quality 104)
    temporal = {}
    for key, folder in [("dragon_temporal_m43", "seq_m43_taa"), ("xess_live_uq104", "seq_m43_xess")]:
        tf = M43_ROOT / folder / "temporal.json"
        if tf.exists():
            td = json.loads(tf.read_text())
            samples = td["samples"]
            temporal[key] = {
                "windows": td["windows"],
                "frame_359": samples[359],
                "frame_360_camera_cut": samples[360],
                "frame_361": samples[361],
                "frame_480_exposure_cut": samples[480],
                "frame_540_exposure_restore": samples[540],
            }

    # XeSS live PNG vs Native DragonTemporal PNG comparison
    xess_vs_taa = {}
    p_taa = M43_ROOT / "benchmarks" / "rep1_full_taa" / "screenshots" / "m43_prod_01_modern_living_room.png"
    p_xess104 = M43_ROOT / "benchmarks" / "rep1_xess_uq104" / "screenshots" / "m43_prod_01_modern_living_room.png"
    p_xess103 = M43_ROOT / "benchmarks" / "rep1_xess_q103" / "screenshots" / "m43_prod_01_modern_living_room.png"
    if p_taa.exists() and p_xess104.exists():
        xess_vs_taa["taa_vs_xess_uq104"] = png_pair_metrics(
            p_taa, p_xess104,
            M43_ROOT / "comparisons" / "taa_vs_xess_uq104.png",
            M43_ROOT / "comparisons" / "taa_vs_xess_uq104_diff4.png",
        )
    if p_taa.exists() and p_xess103.exists():
        xess_vs_taa["taa_vs_xess_q103"] = png_pair_metrics(
            p_taa, p_xess103,
            M43_ROOT / "comparisons" / "taa_vs_xess_q103.png",
            M43_ROOT / "comparisons" / "taa_vs_xess_q103_diff4.png",
        )

    bench_doc = {
        "mandato": "MANDATO_43_GPU_BENCHMARKS",
        "branch": "feature/mandato-43-advanced-light-transport",
        "base_m42_commit": "e940c38",
        "gpu": "NVIDIA GeForce RTX 3060 (12 GB VRAM, Vulkan 1.4.341, driver 610.88)",
        "cpu": "Intel Core i7-8700K (6C/12T), 32 GB DDR4",
        "build_profile": "cargo --release (optimized)",
        "gbuffer_mrt_footprint": "24 bytes/pixel (5 MRTs: RGBA16F + RGB10A2 + RG11B10F + RGBA8 + RGBA8; -25% vs M42 32 B/px)",
        "alternating_5x_repetitions_1080p": alternating_summary,
        "multires_native_living_room": multires,
        "scenes_1080p": all_scenes,
        "xess_vs_native_taa_image_metrics": xess_vs_taa,
        "temporal_600_frame_summary": temporal,
    }
    pass_doc = {
        "mandato": "MANDATO_43_PASS_TIMINGS",
        "gpu": "NVIDIA GeForce RTX 3060",
        "timestamp_period_ns": 1.0,
        "measurement_method": "Hardware vk::QueryType::TIMESTAMP across Vulkan main graphics command buffer, dedicated XeSS query pool, and RTX Hybrid compute submit",
        "alternating_5x_pass_medians_1080p": {
            k: v.get("passes_median_ms", {}) for k, v in alternating_summary.items()
        },
        "multires_passes_living_room": {
            k: v.get("passes_ms", {}) for k, v in multires.items()
        },
        "per_scene_pass_timings_1080p": all_passes,
    }

    (DOCS_ROOT / "MANDATO_43_GPU_BENCHMARKS.json").write_text(json.dumps(bench_doc, indent=2))
    (DOCS_ROOT / "MANDATO_43_PASS_TIMINGS.json").write_text(json.dumps(pass_doc, indent=2))
    (M43_ROOT / "temporal_and_bench_summary.json").write_text(json.dumps(bench_doc, indent=2))
    print("Wrote MANDATO_43_GPU_BENCHMARKS.json and MANDATO_43_PASS_TIMINGS.json")


if __name__ == "__main__":
    main()
