# MANDATO 45 — Next-Generation Hybrid Rendering Architecture (WS01–WS04)

### Live Production Frame Graph (M45)
1. **Shadow Atlas Pass** (Sun PCSS + Dual-Paraboloid 360° Point Light + Spot/Rect PCSS; skipped when `render_rtx == true`).
2. **Adaptive Vertex-Only Depth Prepass (`hdr_depth_prepass`)** — Triggered when `gpu_driven_active && cached_gpu_objects.len() >= 128` (`01_modern_living_room`, `02_cozy_stone_house`); zero fragment shader, zero color writes, fills hardware Hi-Z depth buffer.
3. **Hardware Early-Z Opaque PBR + 5-MRT Compact GBuffer Pass (`hdr_fill_early_z`)** — Zero `discard;` in SPIR-V -> 100% NVIDIA Ampere Hardware Early-Z + Hi-Z (`LESS_OR_EQUAL`), ROP blend disabled; masked batches cleanly switch to `hdr_fill`.
4. **Live Compute Passes (`LiveFrameComputePasses`):** Hi-Z Depth Pyramid & Occlusion Cull -> Roughness-Adaptive SSR (`64 -> 20` steps) -> **GPU Compute Tiled/Clustered Lighting & Scalable GI (`ClusteredLightingPass`, 16×16 tiles, up to 1,024 lights + 256 GI probes / 64 occluders)** when overflow lights/probes exist.
5. **Pre-Temporal HDR Composition + DragonTemporal M45 (`0.175` static MAD) / Live Intel XeSS-SR v2.0.2 + Single AgX Display Transform**.
