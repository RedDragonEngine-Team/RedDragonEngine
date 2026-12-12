# MANDATO 46 — WS01 & WS03: Ultimate Physical Light Transport & Cinematic Lighting

## 1. Conservazione energetica e BRDF/BSDF Unificati
- **Fragment PBR (`crates/engine_render/src/shaders.rs`):** Burley diffuse (`F_D90`), GGX Smith-Joint height-correlated masking-shadowing, Turquin multi-scattering compensation (`1 + F0 * (1/E_ss - 1)`), ClearCoat (`IOR 1.5`), Charlie Sheen, Anisotropia GGX, Subsurface Scattering, Cauchy RGB Dispersion su materiali dielettrici trasmissivi.
- **Tiled Compute Lighting (`crates/engine_render/src/vulkan/clustered_lighting_pass.rs`):** allineato in M46 con Burley diffuse e Turquin GGX multi-scattering, eliminando la perdita di energia sulle superfici ruvide/metalliche illuminate dalle fino a 1.024 luci compute.
- **RTX Hybrid (`crates/engine_render/src/vulkan/rtx_production.rs`):** conservazione energetica per rifrazione + riflessione Fresnel (`1 - F` trasmesso, `F` riflesso), assorbimento Beer-Lambert volumetrico e caustiche normalizzate sul flusso incidente.

## 2. Scalabilità Illuminazione Diretta (True 1,024 Lights)
- Rimozione del cap silenzioso `max_visible_lights = 256` in `render_frame.rs` (`MAX_CLUSTERED_LIGHTS + 32 = 1056`).
- Stress test `19_clustered_1024_lights_stress` (1080p, RTX 3060):
  - **512 luci logiche (`503` attive):** `8.210 ms` (`121.8 FPS`).
  - **1.024 luci logiche (`994` attive):** `9.193 ms` (`108.8 FPS`), VVL `[0, 0, 0]`.
- Supporto live per Directional, Point, Spot, Rectangular/Disk/Sphere/Tube Area Lights (LTC), profili fotometrici IES e unità fisiche (lux/lumen/candela/blackbody Kelvin).

## 3. Preset Cinematografici
Disponibili e verificati nei profili di illuminazione di produzione (`dragon_graphics_studio.rs` / `ultimate_lighting_m40.rs`): Architectural Daylight, Interior Cinematic, Golden Hour, Blue Hour, Night Urban, Film Noir, Portrait Studio, Product Photography, Automotive Studio, Anime Cinematic.
