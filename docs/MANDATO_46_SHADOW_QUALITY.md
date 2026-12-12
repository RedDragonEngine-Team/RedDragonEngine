# MANDATO 46 — WS04: Film-Quality Shadow Rendering

## 1. Miglioramenti M46: Dual-Paraboloid Seam Blending
- **Problema precedente:** le ombre omnidirezionali Dual-Paraboloid (`17_omnidirectional_point_shadows`) potevano mostrare micro-discontinuità lungo il piano equatoriale `z = 0` quando un oggetto attraversava il confine tra emisfero `+Z` e `-Z`.
- **Fix M46 (`crates/engine_render/src/shaders.rs`):** introdotto blending continuo nella fascia equatoriale `abs(d.z) < 0.08` che campiona entrambi gli emisferi con `smoothstep(-0.08, 0.08, d.z)` eliminando il seam.
- **Performance misurata (`17_omnidirectional_point_shadows`, 1080p):** **`4.835 ms` (`206.8 FPS`)**.

## 2. Stack Ombre Completo
- Cascaded Shadow Maps (CSM) con PCSS Vogel disk + contact hardening.
- Virtual Shadow Maps (VSM) con shadow atlas e caching.
- Screen-Space Contact Shadows & Micro-shadowing.
- **RTX Hybrid Ray-Traced Colored Transmission & Caustic Shadows** (`rtx_production.rs`), con attenuazione Beer-Lambert e focalizzazione Fresnel (vedi `MANDATO_46_CAUSTICS.md`).
