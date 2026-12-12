# MANDATO 45 — Remaining Limitations & Next Roadmap

1. **Intermittent Single-Frame Hi-Z Sphere Occlusion on Large Curved Furniture:** In one multi-scene warm-up capture (`m45_raster_full`), the previous-frame Hi-Z bounding-sphere test conservatively occluded the left curved sofa cushion when its center sat behind the foreground sofa (`alt_rep1_raster` and `m45a` rendered 100% intact). Expanding the Hi-Z sphere projection margin by 1–2 texels or disabling Hi-Z culling on large hero meshes (`world_radius > 1.2 m`) will eliminate this edge case completely.
2. **External Vendor SDKs (`BLOCKED` / `HARDWARE_UNSUPPORTED`):** NVIDIA NRD and DLSS-SR/RR require official SDK packages/AppID; DLSS FG requires RTX 40/50 hardware.
3. **Sparse Virtual Texturing & Continuous Meshlet DAG Streaming:** Classified honestly as `PARTIAL` pending hardware sparse-binding / GPU feedback readback passes.
4. **30-Minute Sustained Soak Test:** `NOT_TESTED` in this session.
