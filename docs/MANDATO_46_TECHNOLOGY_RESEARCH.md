# MANDATO 46 — WS19: Modern Graphics Technology Research & Roadmap

| Tecnologia Studiata | Impatto Visivo | Costo RTX 3060 | Stato M46 | Azione / Roadmap |
|---|---|---|---|---|
| **Cauchy Wavelength-Dependent RGB Dispersion** | Molto Alto (vetri/cristalli) | Medio (3× ray su glass) | **`LIVE_INTEGRATED`** | Integrato in M46; aggiungere toggle profilo `Optical`/`Cinematic` in M47 |
| **Ray-Guided Fresnel Refractive Caustics** | Molto Alto | Basso-Medio (nel shadow query) | **`LIVE_INTEGRATED`** | Integrato in M46 (`rtx_production.rs`), verificato su 5 materiali |
| **Burley + Turquin Multi-Scattering Compute Parity** | Alto (metalli/tessuti) | Trascurabile | **`PRODUCTION_READY`** | Integrato in `TILED_CLUSTERED_LIGHTING_WGSL` |
| **Dual-Paraboloid Equatorial Seam Blending** | Medio-Alto (ombre point) | Trascurabile | **`PRODUCTION_READY`** | Integrato in `shaders.rs` |
| **NVIDIA NRD (ReBLUR / ReLAX)** | Molto Alto (RTX GI/Refl) | ~1.2–1.8 ms | **`BLOCKED`** | Installare MSVC C++ Build Tools + checkout NRD SDK in M47 |
| **Visibility Buffer + Mesh Shaders (`VK_EXT_mesh_shader`)** | Alto (geometria 50M+ tris) | Negativo (speedup) | **`PARTIAL`** | Evolvere DragonGeometry meshlet verso VisBuffer in M47 |
| **GPU DDGI Ray-Query Probe Update** | Molto Alto (GI dinamica) | ~1.5 ms | **`PARTIAL`** | Sostituire 64 AABB occluders con ray-query visibility in M47 |
