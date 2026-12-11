# MANDATO 40 — Technology Opportunity Matrix (WS00)

Ranked by **Visual Impact per GPU ms on RTX 3060 12 GB**:

| Priority | Technology | Visual Impact | RTX 3060 GPU Cost | Complexity | M40 Action |
|---:|---|---|---|---|---|
| 1 | **Jimenez Multi-Bounce GTAO + Lagarde SpecAO** | Very High | Very Low (~0.4 ms) | Low | Implement in WGSL + GPU verify (WS05) |
| 2 | **Toksvig Normal-Variance Specular AA** | Very High | Negligible (ALU) | Low | Implement in WGSL + GPU verify (WS11) |
| 3 | **PCSS Contact-Hardening Soft Shadows + Normal-Offset Bias** | Very High | Low (~0.6 ms) | Medium | Implement in WGSL + Rust + GPU verify (WS04) |
| 4 | **Blackbody Kelvin + Windowed Inverse-Square + LTC Area Lights** | High | Low (~0.3 ms) | Medium | Implement in WGSL + Rust + GPU verify (WS02) |
| 5 | **Unified Reflection Fallback Hierarchy (RT -> Hi-Z SSR -> Parallax Box Cubemap -> IBL)** | Very High | Medium (~1.2 ms) | Medium | Implement energy-conserving router + GPU verify (WS06) |
| 6 | **Burley Diffuse Roughness + OpenPBR/MaterialX Interop Mapping** | High | Negligible (ALU) | Low | Implement in WGSL + Rust + GPU verify (WS09) |
| 7 | **Chromatic Dispersion + Thin/Thick Glass Routing (WBOIT vs Ray-Refract)** | High | Low–Medium | Medium | Implement optical glass/dispersion router + GPU verify (WS07/WS08) |
| 8 | **DDGI Chebyshev Visibility + Spatial Hashed Radiance Cache** | Very High | Medium (~1.5 ms) | High | Implement anti-leak probe visibility & hash cache (WS03) |
| 9 | **Hit-Distance Guided Specular Denoise + Diffuse/Specular Demodulation** | High | Medium (~1.0 ms) | Medium | Implement in `ultimate_image_m40.rs` + GPU verify (WS13) |
| 10 | **Velocity Dilation + Adaptive CAS Sharpening + Responsive AA** | High | Low (~0.5 ms) | Low | Implement & test temporal stability (WS12) |
| 11 | **Owen-Scrambled Sobol + Adaptive Convergence in Path Tracer** | High (Reference) | CPU/Reference | Medium | Implement in `ultimate_image_m40.rs` + verify convergence (WS17) |
| 12 | **RTX 3060 12 GB Adaptive Quality Controller & 9 Consolidated Profiles** | High (Smoothness) | Negligible | Low | Implement with hysteresis & VRAM cap <= 10.8 GB (WS19/WS20) |
| - | **NVIDIA DLSS SR / NRD / RTXDI / Streamline / FSR3 / XeSS Binary SDKs** | High | External SDK | High | Document license/integration path in `INTEGRATION_PENDING.md`; never fake unlinked SDKs |
| - | **NVIDIA DLSS Frame Generation** | N/A | Unsupported | N/A | Explicitly marked `HARDWARE_UNSUPPORTED` on RTX 3060 Ampere |
