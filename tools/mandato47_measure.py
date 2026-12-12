"""Summarize M47 showcase captures. Run from repository root with Pillow and NumPy."""
import json
import sys
from pathlib import Path
import numpy as np
from PIL import Image

root = Path(sys.argv[1])
docs = Path("docs")
gpu, cpu, memory, passes, pictures = [], [], [], [], {}
for run in sys.argv[2:]:
    result = json.loads((root / run / "results.json").read_text())
    for row, timing in zip(result["scenes"], result["measured_pass_timings"], strict=True):
        assert row["scene"] == timing["scene"]
        key = dict(run=run, scene=row["scene"])
        sig = row["frame_signature"]
        gpu.append(dict(**key, gpu=result["gpu"], samples=len(row["gpu_samples_ms"]),
                        build="release" if run in ("baseline","stress46","rt46","atlas","raster47","full47","rt47","ddgi","control","validated_rt","validated_raster") or run.startswith("final_") else "debug",
                        resolution=row["resolution"], validation=row["validation"],
                        logical_lights=row["light_count"],
                        tile_candidates_selected_overflows_peak=row.get("cluster_candidates_selected_overflows_peak"),
                        updated_probes=(row.get("rtx_last_frame") or {}).get("updated_probe_count"),
                        **{k: row[k] for k in ("gpu_frame_p50_ms","gpu_frame_p95_ms","gpu_frame_p99_ms")},
                        **{k: sig[k] for k in ("rays_traced","active_lights","draw_calls","executed_passes")}))
        cpu.append(dict(**key, **{k: row[k] for k in row if k.startswith("wall_") and "samples" not in k}))
        memory.append(dict(**key, tracked_local_bytes=row["tracked_local_bytes"]))
        if "shadow_status_counts" in timing:
            assert sum(timing["shadow_status_counts"].values()) == len(row["wall_samples_ms"])
            assert timing["shadow_status_counts"].get("EXECUTED", 0) == len(timing["shadow_executed_ms"])
            assert (timing["shadow_atlas_ms"] is None) == (not timing["shadow_executed_ms"])
            for k in ("xess_execute_and_velocity_ms","rtx_hybrid_rayquery_ms","live_compute_hiz_ssr_and_taa_resolve_ms"):
                if not timing[k]:
                    timing[k] = None
            if sig["features"]["rt_rayquery_pass"]:
                for k in ("opaque_pbr_lighting_ms","translucent_and_particles_ms"):
                    timing[k] = None
            passes.append(dict(run=run, **timing))
        pictures[run, row["scene"]] = root/run/"screenshots"/Path(row["screenshot_png"]).name

for name, data in zip(("GPU_BENCHMARKS","CPU_PROFILING","VRAM_REPORT","PASS_TIMINGS"), (gpu,cpu,memory,passes)):
    (docs/f"MANDATO_47_{name}.json").write_text(json.dumps(data, indent=2)+"\n", encoding="utf8")

lines = ["# Differenze fra catture RGB a 8 bit", "",
         "Un fotogramma dopo la finestra di misura. La differenza misura la variazione, senza riferimento fisico o giudizio di qualita.",
         "", "| Coppia | Scena | MAD | Pixel con almeno un canale oltre 8 (%) |", "|---|---|---:|---:|"]
for a,b in [("baseline","raster47"),("stress46","raster47"),("full47","rt47"),("control","ddgi"),("fixed","vsm"),("legacy","abbe56"),("rtx_before","rtx_compact"),("compact_ctrl","progressive"),("hybrid_control","hybrid"),("final_full","final_rt"),("baseline","final_raster"),("stress46","final_raster")]:
    for run,scene in pictures:
        if run != a or (b,scene) not in pictures or (a=="baseline" and scene.startswith("19")):
            continue
        x,y = [np.asarray(Image.open(pictures[r,scene]).convert("RGB"),dtype=np.int16) for r in (a,b)]
        diff = np.abs(x-y)
        lines.append(f"| {a} / {b} | {scene} | {diff.mean():.5f} | {100*(diff.max(axis=2)>8).mean():.4f} |")
(docs/"MANDATO_47_VISUAL_COMPARISONS.md").write_text("\n".join(lines)+"\n", encoding="utf8")

