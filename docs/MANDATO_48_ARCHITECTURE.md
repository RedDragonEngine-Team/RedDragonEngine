# MANDATO 48 — Architettura Unified Light Transport & Rendering

## Pipeline di Trasporto Luminoso (crates/engine_render/src/)
- **Canali separati (light_transport.rs)**: direct_diffuse, direct_specular, indirect_diffuse, indirect_specular, emissive, 	ransmission, subsurface, olumetric, environment.
- **BSDF canonico (material_brdf.wgsl, path_tracer.rs, tx_production.rs)**: GGX, Smith correlated masking-shadowing, Fresnel Schlick, Kulla-Conty multiple scattering, clearcoat, sheen, anisotropia, trasmissione.
- **DragonGI (dragon_gi.rs, tx_production.rs)**: 3-level toroidal clipmap, probe relocation GPU, classificazione 6 stati, multi-volume OBB, scheduler adattivo, Shared Radiance Cache 65.536 celle.
- **ReSTIR DI (estir_di.rs, ulkan/restir_di.wgsl)**: CSR LightGrid + Vose AliasTable, 2-pass temporal/spatial reuse con hardware ayQuery visibility e composizione post-SVGF.
- **Ricostruzione e Denoising (ulkan/render_frame.rs, ulkan/raster_resolve.rs)**: SVGF temporale adattivo con rifiuto normali opposte e reset su camera cut/FOV, PersistentRtxEngine collegato a ender_scale < 0.995 tramite 	sr_out_target, Intel XeSS 2.0 opzionale via libxess.dll.

Vedi anche [MANDATO_48_ENERGY_TRANSPORT.md](MANDATO_48_ENERGY_TRANSPORT.md) e [MANDATO_48_RENDERGRAPH_REPORT.md](MANDATO_48_RENDERGRAPH_REPORT.md).
