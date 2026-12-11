# MANDATO 40 — Grand Graphics Audit (WS00)

Base Checkpoint: `263540a` (`feature/mandato-39-visual-fidelity`)
Active Branch: `feature/mandato-40-ultimate-rendering`
Target Hardware: **NVIDIA GeForce RTX 3060 12 GB** (Ampere GA106, Vulkan 1.3, 32 GB RAM, Intel Core i7-8700K, PCIe Gen 3)

## Complete Subsystem Audit

| Subsystem | Source Files / Shaders | Status | RTX 3060 Compatibility | Key Findings & Limitations |
|---|---|---|---|---|
| Vulkan Core & RenderGraph | `vulkan_renderer.rs`, `render_graph.rs`, `vulkan/render_frame.rs` | `PRODUCTION_READY` | Full | Clean barrier & pass ordering; transient aliasing can save VRAM on 12 GB |
| Linear HDR & Display Pipeline | `tonemap.wgsl`, `color_grading.rs`, `vulkan/raster_resolve.wgsl` | `IMPLEMENTED_LIVE` | Full | ACES, AgX, Neutral, Filmic, highlight roll-off live; needs strict FP16/NaN & single-exposure guard |
| Direct Lighting & Clustered Grid | `physical_lighting.rs`, `area_lights.rs`, `clustered_lighting.rs` | `IMPLEMENTED_LIVE` | Full | Needs blackbody Kelvin, smooth windowed inverse-square, LTC area lights, IES profiles |
| Global Illumination (IBL + Probe + DDGI) | `gi.rs`, `ddgi.rs`, `ibl.rs`, `probes.rs` | `PARTIAL` | Full | Linear probe cube live; DDGI Chebyshev visibility + spatial radiance cache needed to curb light leaking |
| Shadows (CSM / VSM / RT) | `shadow_cache.rs`, `vulkan/rtx_production.rs` | `IMPLEMENTED_LIVE` | Full | Needs PCSS contact hardening, normal-offset bias & cascade texel snapping |
| AO & Contact Depth | `material_brdf.wgsl` (Lagarde SpecAO), `post_process.rs` | `IMPLEMENTED_LIVE` | Full | Needs Jimenez Multi-Bounce GTAO & strict direct-vs-ambient AO separation |
| Reflections (SSR + Probes + RT) | `reflections.rs`, `vulkan/raster_resolve.wgsl`, `rtx_production.rs` | `PARTIAL` | Full | Needs unified energy-conserving fallback hierarchy (RT -> Hi-Z SSR -> Parallax Cubemap -> IBL) |
| Transparency & Glass | `oit.rs`, `material_brdf.wgsl` (`f_dielectric_exact`), `path_tracer.rs` | `IMPLEMENTED_LIVE` | Full | WBOIT + Beer-Lambert live; needs material-specific routing + dispersion/frosted glass |
| Caustics & Optical Transport | `water.rs`, `shader_vulkan_tests.rs` | `PARTIAL` | Full | Analytic/projected water caustics live; explicitly classified as physical approximation vs PT reference |
| PBR & Layered Materials | `material_brdf.wgsl`, `pbr_material_library.rs`, `visual_fidelity_m39.rs` | `PRODUCTION_READY` | Full | GGX, Turquin multiscatter, Aniso, Charlie sheen, Thin-film, Dual-lobe clearcoat, SSS wrap; add Burley diffuse + Toksvig roughness AA |
| Microgeometry & Decals | `material_brdf.wgsl` (POM, triplanar), `decals.rs`, `visual_fidelity_m39.rs` | `IMPLEMENTED_LIVE` | Full | OBB decals & POM self-shadow GPU-verified; add stochastic anti-tiling & Toksvig normal variance AA |
| Anti-Aliasing & Temporal | `vulkan/raster_motion.wgsl`, `raster_resolve.wgsl`, `visual_fidelity_m39.rs` | `IMPLEMENTED_LIVE` | Full | Halton jitter, motion vectors, reactive masks, DragonTSR live; velocity dilation & CAS tuning |
| Vendor Upscalers (DLSS SR / FSR / XeSS) | `graphics_profiles.rs`, `visual_fidelity_m39.rs` | `MISSING` | SR/FSR/XeSS capable (SDK unlinked) | **DLSS Frame Generation: `HARDWARE_UNSUPPORTED` on RTX 3060 Ampere** (requires Ada/Blackwell Optical Flow) |
| RTX Denoising (SVGF) | `vulkan/svgf_reprojection.wgsl`, `rtx_production.rs`, `visual_fidelity_m39.rs` | `IMPLEMENTED_LIVE` | Full | Depth/motion/surface reprojection GPU-verified; add diffuse/specular split & hit-distance guidance |
| Volumetrics & Atmosphere | `volumetric.rs`, `atmosphere_fog.wgsl` | `PRODUCTION_READY` | Full | Height fog, volumetric clouds, Rayleigh + Mie HG aerial perspective GPU-verified |
| Path Tracer Reference | `path_tracer.rs` | `PRODUCTION_READY` | Full (CPU+Rayon) | BVH + NEE + Beer-Lambert + firefly clamp; add Owen-scrambled Sobol + adaptive convergence check |
| Editor & Graphics Studio | `crates/engine_editor/src/dragon_graphics_studio.rs` | `IMPLEMENTED_LIVE` | Full | Live renderer controls preserved; zero interference with Marco's Gameplay Creation Suite |
