# MANDATO 44 — Next-Generation Hybrid Reflections (WS07)

- **Roughness-Adaptive SSR (`crates/engine_render/src/reflections.rs`):** Replaced fixed 64-step / 6-bisection SSR marching with roughness-adaptive step counts (`eff_steps = mix(64, 20, roughness / max_rough)`, `bisect_steps = 4` for `rough_ratio > 0.45`). Mirrors (`roughness ~ 0.0`) retain all 64 crisp steps and 6 bisection iterations while rougher glossy surfaces run ~40% faster.
- **Reflection Hierarchy:** Combines Screen-Space Reflections (SSR) -> Off-Screen World-Space GI Specular Cone Fallback (`eval_world_specular_gi_cone`) -> Hardware RT Reflections (in `HybridRtxRealtime`, full-rate for mirrors/metals `roughness <= 0.25 || metallic >= 0.35`, checkerboard-adaptive for rough dielectrics) -> Prefiltered HDRI/IBL without double-counting energy.
- **Benchmarks (1080p):**
  - `05_reflective_glass_showroom`: `8.058 ms` (`124.1 FPS`) Raster Full / **`5.253 ms` (`190.4 FPS`)** RTX Hybrid / `5.416 ms` (`184.7 FPS`) Live XeSS UQ 104.
  - `06_night_wet_neon_urban`: `6.237 ms` (`160.3 FPS`) Raster Full / `5.513 ms` (`181.4 FPS`) Live XeSS UQ 104.
