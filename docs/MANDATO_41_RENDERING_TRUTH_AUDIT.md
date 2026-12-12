# MANDATO 41 — WS00 Rendering Truth Audit

**Hardware verificato**: NVIDIA GeForce RTX 3060 12 GB (Driver `610.88`, Vulkan `1.4.341`, `timestampPeriod = 1 ns`, `subgroupSize = 32`, `VK_KHR_ray_query`, `VK_KHR_ray_tracing_pipeline`, `VK_KHR_acceleration_structure`, `VK_EXT_memory_budget`, `VK_KHR_synchronization2`, `VK_KHR_timeline_semaphore`, `VK_EXT_descriptor_indexing`).

## 1. Verità del Percorso di Rendering Reale (Pre-M41 vs Post-M41)

Analisi end-to-end su `vulkan_renderer.rs`, `vulkan/render_frame.rs`, `vulkan/live_passes.rs`, `vulkan/raster_resolve.wgsl`, `reflections.rs`, `shaders.rs`, `material_brdf.wgsl`, `tonemap.wgsl`, `atmosphere_fog.wgsl`, `vulkan/rtx_production.rs`, `dragon_graphics_studio.rs`.

| Tecnologia | Stato M40 (Verità Pre-M41) | Call Site Produzione | Stato M41 (Target / Verificato) |
|---|---|---|---|
| **SSR Beauty Compositing** | `GPU_KERNEL_VERIFIED` (solo `ssr_diagnostic`, output `hit_uv`, NON compositato in `compose_live_outputs`) | `live_passes.rs` -> `reflections.rs::SSR_HIERARCHICAL_WGSL` -> `raster_resolve.wgsl` | `FRAME_PASS_CONNECTED`, `BEAUTY_OUTPUT_VERIFIED`, `EDITOR_CONTROLLABLE` |
| **Burley / Disney Diffuse BRDF** | `SHADER_COMPILED`, `GPU_KERNEL_VERIFIED` (non chiamato in `shaders.rs`) | `shaders.rs` fragment shader (`burley_diffuse_brdf`) | `FRAME_PASS_CONNECTED`, `BEAUTY_OUTPUT_VERIFIED` |
| **Toksvig Specular AA** | `SHADER_COMPILED`, `GPU_KERNEL_VERIFIED` (non chiamato in `shaders.rs`) | `shaders.rs` fragment shader (`toksvig_roughness_aa`) | `FRAME_PASS_CONNECTED`, `BEAUTY_OUTPUT_VERIFIED` |
| **PCSS Contact-Hardening Penumbra** | `SHADER_COMPILED`, `GPU_KERNEL_VERIFIED` (non chiamato in `sample_shadow_pcf`) | `shaders.rs::sample_shadow_pcf` (`pcss_penumbra_radius`) | `FRAME_PASS_CONNECTED`, `BEAUTY_OUTPUT_VERIFIED` |
| **Chromatic Dispersion (Glass)** | `SHADER_COMPILED`, `GPU_KERNEL_VERIFIED` (non chiamato per `shading_model == 10u`) | `shaders.rs` transmissive branch (`chromatic_dispersion_ior`) | `FRAME_PASS_CONNECTED`, `BEAUTY_OUTPUT_VERIFIED` |
| **Filmic Highlight Roll-Off** | `SHADER_COMPILED` (in `tonemap.wgsl`, non chiamato prima di `apply_tonemap`) | `shaders.rs` post-exposure pre-tonemap (`filmic_highlight_rolloff`) | `FRAME_PASS_CONNECTED`, `BEAUTY_OUTPUT_VERIFIED` |
| **Anime Multi-Band Cel Ramp** | `SHADER_COMPILED` (in `tonemap.wgsl`, non chiamato in `shading_model == 4u`) | `shaders.rs` toon branch (`eval_anime_cel_ramp`) | `FRAME_PASS_CONNECTED`, `BEAUTY_OUTPUT_VERIFIED` |
| **Rayleigh + Mie Aerial Perspective** | `SHADER_COMPILED` (in `atmosphere_fog.wgsl`, volumetric block usava solo HG semplice) | `shaders.rs` volumetric fog/atmosphere (`rayleigh_mie_atmosphere`) | `FRAME_PASS_CONNECTED`, `BEAUTY_OUTPUT_VERIFIED` |
| **Contrast Adaptive Sharpening (CAS)** | `CPU_MATH_ONLY` (`raster_resolve.wgsl` usava unsharp mask semplice) | `raster_resolve.wgsl` post-TAA (`cas_sharpen`) | `FRAME_PASS_CONNECTED`, `BEAUTY_OUTPUT_VERIFIED`, `TEMPORALLY_VALIDATED` |
| **Multi-Bounce GTAO** | `FRAME_PASS_CONNECTED`, `BEAUTY_OUTPUT_VERIFIED` | `shaders.rs:1180` (`gtao_multi_bounce`) | `PRODUCTION_READY` |
| **GGX + Turquin Multi-Scatter + Aniso + Sheen + ClearCoat + Iridescence + SSS + Foliage** | `FRAME_PASS_CONNECTED`, `BEAUTY_OUTPUT_VERIFIED` | `shaders.rs:864-970` | `PRODUCTION_READY` |
| **TAA YCoCg Variance Clipping + Karis + Depth Dilation** | `FRAME_PASS_CONNECTED`, `BEAUTY_OUTPUT_VERIFIED` | `raster_resolve.wgsl:99-208` | `TEMPORALLY_VALIDATED`, `PRODUCTION_READY` |
| **Hardware GPU Per-Pass Timestamps** | `FRAME_PASS_CONNECTED` (`FRAME_TIMESTAMP_COUNT = 10`, ma M40 aveva usato budget teorici nel JSON) | `render_frame.rs:780-860` (`vk::QueryType::TIMESTAMP`) | `PRODUCTION_READY` (misure reali in `MANDATO_41_MEASURED_PASS_TIMINGS.json`) |
| **Rtx3060AdaptiveController** | `CPU_MATH_ONLY` (cap hardcoded `10_800 MB`) | `ultimate_image_m40.rs` + `dragon_graphics_studio.rs` | `EDITOR_CONTROLLABLE` (margin-aware rispetto a VRAM libera reale) |
| **DLSS SR / DLSS RR / NRD / FSR3 / XeSS** | `MISSING` | Nessun SDK C/C++ presente su host | `BLOCKED` / `MISSING` (fallback nativo Vulkan attivo) |
| **DLSS Frame Generation** | `HARDWARE_UNSUPPORTED` | N/A su RTX 3060 Ampere | `HARDWARE_UNSUPPORTED` |
