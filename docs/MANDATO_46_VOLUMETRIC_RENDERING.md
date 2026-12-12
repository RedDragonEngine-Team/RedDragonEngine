# MANDATO 46 — WS13: Atmospheric & Volumetric Rendering

## 1. Stato Consolidato
- Froxel volumetric fog con distribuzione esponenziale della profondità, scattering Henyey-Greenstein, atmosfera fisica Rayleigh/Mie e compositing lineare HDR integrati (`atmosphere_fog.wgsl`, `vulkan_renderer.rs`).
- Nessuna doppia applicazione di esposizione o clipping prematuro nel percorso HDR -> ToneMap.
