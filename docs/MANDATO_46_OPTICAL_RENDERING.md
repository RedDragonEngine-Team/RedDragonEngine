# MANDATO 46 — WS06: Physical Glass, Transmission, Refraction & Cauchy RGB Dispersion

## 1. Architettura Ottica Implementata in M46
- **RTX Hybrid (`crates/engine_render/src/vulkan/rtx_production.rs` — `trace_glass_transmission`):**
  - **Cauchy Wavelength-Dependent RGB Chromatic Dispersion:** tracciamento spettrale su 3 lunghezze d'onda per vetro trasmissivo a bassa roughness (`ior_r = ior - 0.024`, `ior_g = ior`, `ior_b = ior + 0.028`), con legge di Snell esatta, Total Internal Reflection (TIR), riflessione interna e assorbimento Beer-Lambert (`exp(-sigma * thickness)`).
  - Conservazione energetica Fresnel Schlick tra raggio riflesso e raggio rifratto.
- **Raster Full (`crates/engine_render/src/shaders.rs`):**
  - Dispersione cromatica Cauchy RGB screen-space/IBL per materiali dielettrici trasmissivi (`is_transmissive && eff_roughness < 0.25`) con Fresnel fisico e Beer-Lambert tint.

## 2. Scena di Validazione Dedicata: `20_optical_glass_caustics_lab`
- 5 sfere ottiche su pavimento in pietra calcarea con 5 colonne verticali retrostanti per testare inversione ottica di Snell e separazione spettrale:
  1. Vetro smeraldo (tinted dielectric, `IOR 1.52`)
  2. Cristallo trasparente Crown (`IOR 1.54`)
  3. Cristallo ambra ad alta dispersione (`IOR 1.62`)
  4. Vetro cobalto (`IOR 1.52`)
  5. Vetro satinato/frosted (`roughness 0.38`)
- **Performance misurata 1080p (RTX 3060):**
  - Raster Full: **`5.332 ms` (`187.6 FPS`)**, VVL `[0, 0, 0]`.
  - RTX Hybrid Optical: **`14.868 ms` (`67.3 FPS`)**, VVL `[0, 0, 0]`.

## 3. Compromesso Prestazionale Documentato
- Su `01_modern_living_room` (ampia vetrata panoramica che copre gran parte del viewport), il tracciamento 3-ray Cauchy RGB porta RTX Hybrid da `11.73 ms` (`85.2 FPS` in M45) a **`18.500 ms` (`54.1 FPS`)**.
- **Raccomandazione M47:** vincolare il 3-ray Cauchy RGB ai profili `Cinematic`/`Optical` o a materiali con `dispersion > 0.0`, mantenendo 1-ray veloce sulle vetrate architettoniche piane nei profili `Performance`/`High`.
