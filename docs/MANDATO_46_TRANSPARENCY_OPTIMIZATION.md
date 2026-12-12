# MANDATO 46 — WS08: Transparency & Translucent Rendering Optimization

## 1. Ottimizzazione Fragment Shader per Superfici Sheer-Translucent
- In `crates/engine_render/src/shaders.rs`, le superfici semi-trasparenti non alpha-masked (`alpha < 0.96 && !masked`, es. tende, veli, vetrate leggere) utilizzano un fast-path che evita l'iterazione completa sui 32 probe GI AABB-occluded e sullo specular cone tracing, preservando illuminazione diretta, Fresnel e tinta.
- **Risultato su `01_modern_living_room` (tende trasparenti davanti alla vetrata):**
  - Raster Full 1080p: **`9.385 ms` (`106.6 FPS`)** (`alt_rep2`: `9.011 ms` / `111.0 FPS`).
  - **DragonTemporal 600-frame `static.mad`:** **`0.1667`** (ulteriore miglioramento rispetto a `0.175` di M45, zero ghosting su vetro e tende).

## 2. Separazione Percorsi Trasparenza
- `Alpha Masking` (vegetazione, capelli): depth prepass + Early-Z compatibile.
- `Thin-Walled / Sheer Translucent`: fast-path GI + reactive temporal mask.
- `Thick Dielectric Transmission`: Snell refraction + Beer-Lambert + Cauchy RGB dispersion + Fresnel caustics.
