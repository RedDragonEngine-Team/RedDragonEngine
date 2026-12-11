# MANDATO 40 — Technical Research Sources & Adoption Decisions (WS00)

| Reference / Paper / Project | License | Key Technique Studied | M40 Adoption Decision |
|---|---|---|---|
| **Google Filament** (`google/filament`) | Apache-2.0 | Multi-scatter GGX, Lagarde SpecAO, Burley diffuse, clear coat energy attenuation, cloth Charlie sheen, Froxel clustering, EV100 physical camera | **Adopted (Pure WGSL/Rust)** — clean mathematical parity with zero external binary bloat |
| **Jimenez et al., SIGGRAPH 2016** (*Practical Real-Time Strategies for Accurate Indirect Occlusion*) | Academic | Multi-bounce GTAO cubic polynomial `gtao_multi_bounce(ao, albedo)` | **Adopted (Live WGSL + RTX 3060 GPU verified)** |
| **Toksvig, JGT 2005 / Kaplanyan & Hill** (*Mipmapping Normal Maps / Specular AA*) | Academic | Normal length variance -> effective roughness `r_eff = sqrt(r^2 + sigma^2)` | **Adopted (Live WGSL + RTX 3060 GPU verified)** |
| **Heitz et al., SIGGRAPH 2016** (*Real-Time Polygonal-Light Shading with Linearly Transformed Cosines*) | Academic | LTC rectangular area light integration & horizon clipping | **Adopted (Analytical LTC approximation in `ultimate_lighting_m40.rs`)** |
| **Fernando, SIGGRAPH 2005** (*Percentage-Closer Soft Shadows — PCSS*) | Academic | Blocker search -> physically plausible contact-hardening penumbra | **Adopted (Live WGSL + RTX 3060 GPU verified)** |
| **Majercik et al., JCGT 2019** (*Dynamic Diffuse Global Illumination with Ray-Traced Irradiance Fields*) | Academic | Chebyshev variance visibility test & probe relocation to prevent light leaking | **Adopted (`ultimate_lighting_m40.rs` DDGI visibility & SHRC)** |
| **OpenPBR Surface & MaterialX** (ASWF) | Apache-2.0 | Canonical layered material model (base, metallic, coat, fuzz/sheen, subsurface, thin-film, transmission) | **Adopted as architectural schema mapping** (`OpenPbrMaterialMapping`) |
| **ACES 2.0 / Troy Sobotka AgX / Khronos PBR Neutral** | BSD / MIT / Apache-2.0 | Hue-preserving highlight roll-off, neutral e-commerce/product transform, AgX inset/outset | **Adopted (Live in `tonemap.wgsl`, RTX 3060 GPU verified)** |
| **NVIDIA RTXDI / NRD / RTXGI / Streamline / Falcor** | NVIDIA Proprietary / BSD-3 (Falcor) | ReSTIR DI/GI, REBLUR/RELAX/SIGMA hit-distance denoising, SHARC radiance cache | **Algorithmic concepts adopted natively** (hit-distance specular filter, SHRC, ReSTIR-Lite); binary SDKs deferred to `INTEGRATION_PENDING.md` |
| **AMD FidelityFX (FSR/CAS) & Intel XeSS** | MIT (FFX) / Proprietary (XeSS) | Contrast Adaptive Sharpening (CAS), reactive masks, temporal upscaling | **CAS & reactive masks adopted natively**; vendor SDK DLLs deferred |
| **Blender Cycles / Eevee & Godot RenderingDevice** | GPL / Apache-2.0 / MIT | Reference path tracing (MIS/NEE/Sobol), Vulkan RenderGraph transient aliasing | **Architectural concepts adopted** (zero GPL code copied) |
| **Khronos Vulkan Samples** | Apache-2.0 | Synchronization2 barriers, pipeline cache, staging ring buffers | **Already aligned with `engine_render::vulkan`** |
