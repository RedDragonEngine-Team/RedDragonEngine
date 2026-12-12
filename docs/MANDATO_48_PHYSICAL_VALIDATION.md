# MANDATO 48 — WS03 Unified Light Transport & WS04 Physical BSDF Validation

**Modules:**
- `crates/engine_render/src/light_transport.rs`
- `crates/engine_render/src/material_brdf.wgsl`
- `crates/engine_render/src/shaders.rs`
- `crates/engine_render/src/vulkan/raster_resolve.wgsl`
- `crates/engine_render/src/vulkan/clustered_lighting_pass.rs`
- `crates/engine_render/src/view_mode.rs`

---

## 1. WS03 — Unified Light Transport Architecture

### 1.1 Canonical 9-Channel Scene-Linear Decomposition
All rendering backends (Raster Forward+MRT, Clustered/ReSTIR Direct Lighting, DragonGI/Radiance Cache, RTX Production, and DragonPathTracer) share the explicit scene-linear HDR decomposition codified in `LightTransportChannels` (`light_transport.rs`):

$$L_{\text{out}}(\mathbf{x}, \boldsymbol{\omega}_o) = T_{\text{vol}}(d)\,\Big( L_{\text{dir,diff}} + L_{\text{dir,spec}} + L_{\text{ind,diff}} + L_{\text{ind,spec}} + L_{\text{emit}} + L_{\text{trans}} + L_{\text{sss}} + L_{\text{env}} \Big) + L_{\text{vol,scatter}}$$

| Channel | Physical Meaning | Live Debug `ViewportMode` |
|---|---|---|
| `direct_diffuse` | Unoccluded sun + punctual/area/emissive direct diffuse reflection | `ViewportMode::DirectDiffuse` (`21`) |
| `direct_specular` | Unoccluded direct microfacet GGX + Clearcoat + Sheen specular reflection | `ViewportMode::DirectSpecular` (`22`) |
| `indirect_diffuse` | Multi-bounce indirect diffuse irradiance (DDGI / world probes / near-field bounce) | `ViewportMode::IndirectDiffuse` (`13`) |
| `indirect_specular` | Local glossy reflections (SSR / RTX secondary specular / Radiance Cache cone) | `ViewportMode::IndirectSpecular` (`14`) |
| `emissive_radiance` | Primary self-emission (`never` attenuated by ambient occlusion) | `ViewportMode::EmissiveOnly` (`16`) |
| `transmission` | Dielectric Snell refraction + Beer-Lambert interior absorption + Cauchy dispersion | `ViewportMode::TransmissionOnly` (`23`) |
| `subsurface` | Dermis wrap/terminator scatter & two-sided foliage backlit transmission | `ViewportMode::SubsurfaceOnly` (`24`) |
| `volumetric_scattering` | Beer-Lambert transmittance + Rayleigh/Mie dual-lobe Henyey-Greenstein in-scatter | `ViewportMode::VolumetricLighting` (`17`) |
| `environment_lighting` | Distant HDRI SH9 / prefiltered specular IBL & analytic sky lighting | `ViewportMode::EnvironmentOnly` (`25`) |

### 1.2 Eliminated Light-Transport Defects from M47
1. **Eliminated fake `1.35×` `rt_enabled` raster IBL boost (`shaders.rs:1564`):** Removed `rt_refl_mult = 1.35` which artificially amplified specular IBL when `rt_enabled` was checked in Raster profiles and violated White Furnace energy conservation (`R > 1.0`).
2. **Eliminated near-field GI double-counting (`shaders.rs:707` & `raster_resolve.wgsl:99`):** Partitioned screen-space `local_bounce` (`w_near = 1 - smoothstep(0.45, 1.60, d)`) and 3D world/DDGI probes (`w_far = smoothstep(0.45, 1.55, d)`) so `w_near(d) + w_far(d) ≈ 1.0` across all distances.
3. **Eliminated Light #31 → #32 Color-Space & Attenuation Jump (`clustered_lighting_pass.rs:310–355`):** Unified sRGB-to-linear decoding, `is_physical` (`ltype >= 10`) Karis windowed inverse-square attenuation `win^2 / max(d^2, sr^2)`, legacy falloff, area emitter cosine, and pre-multiplied `kd_ibl * albedo` decoding between UBO slots `0..31` and clustered SSBO slots `32..8191`.
4. **Preserved pre-temporal composition across `render_scale < 1.0` & single-evaluation XeSS (`raster_resolve.wgsl:360–390`):** Fixed `render_scale < 1.0` discarding `pre_extra_hdr` (GTAO, contact shadows, SSR, `local_bounce`, clustered lights) and removed duplicate `compose_pre_temporal` execution in XeSS mode.
5. **Single linear-HDR display transform:** Tone mapping (`AgX`, `ACES`, `Neutral`, `Filmic`, `Reinhard`, `Artistic`) and `linear_to_srgb` execute **once** at final resolve output (`display_transform_once` / `display_rgb`).

---

## 2. WS04 — Physical Lighting & BSDF Validation

### 2.1 Microfacet & Diffuse Formulations
- **Normal Distribution (`d_ggx`, `d_ggx_aniso`):** Exact Trowbridge-Reitz GGX with roughness floor `0.045` preventing FP16/FP32 singularity without clipping smooth highlight peaks.
- **Height-Correlated Smith Masking-Shadowing (`v_smith_ggx_correlated`, `v_smith_ggx_aniso`):** Replaced separable Disney direct-light `k = (r+1)^2 / 8` in `SCENE_WGSL` with exact height-correlated Smith visibility:
  $$V(\mathbf{v}, \mathbf{l}) = \frac{0.5}{(\mathbf{n}\cdot\mathbf{l})\sqrt{(\mathbf{n}\cdot\mathbf{v})^2(1-\alpha^2)+\alpha^2} + (\mathbf{n}\cdot\mathbf{v})\sqrt{(\mathbf{n}\cdot\mathbf{l})^2(1-\alpha^2)+\alpha^2}}$$
  which matches `v_smith_ggx_aniso` identically at `anisotropy = 0` (`|V_iso - V_aniso(0)| < 10^-5`).
- **Energy-Normalized Frostbite/Disney Burley Diffuse + Reciprocal Kulla-Conty Coupling (`frostbite_burley_diffuse_brdf`, `directional_specular_reflectance`, `hemispherical_average_specular_reflectance`):** Applied Lagarde & de Rousiers energy renormalization (`energy_bias = 0.5 r`, `energy_factor = mix(1.0, 1/1.51, r)`) coupled with reciprocal Kulla & Conty (SIGGRAPH 2017) specular-diffuse conservation:
  $$k_d(\mathbf{v}, \mathbf{l}) = \frac{(1 - E_{\text{spec}}(\mathbf{n}\cdot\mathbf{v}))(1 - E_{\text{spec}}(\mathbf{n}\cdot\mathbf{l}))}{1 - E_{\text{avg}}} (1 - \text{metallic})$$
  where $E_{\text{spec}}(\mu, r, F_0)$ uses exact Height-Correlated Smith GGX single-scatter loss $E_{ss}(\mu, r) = 1 - r^{2.35 + 0.65\mu}\,\mu\ln(1 + 1/\mu)$ and horizon-clipped visible-microfacet effective cosine $\mu_{\text{eff}} = \sqrt{\mu^2 + 0.45 r^2 (1 - \mu)}$ (eliminating Karis's mobile `exp2(-9.28 * ndv)` underprediction at grazing angles), and $E_{\text{avg}} = 2 \int_0^1 E_{\text{spec}}(\mu)\,\mu\,d\mu$ is evaluated via exact 2-point Gauss-Legendre quadrature on $u = \mu^2 \in [0, 1]$ ($\mu_1 = 0.45970084, \mu_2 = 0.88807383$). This eliminates the previous `+3.5%` White Furnace grazing energy excess down to **`<= +1.5%`** across all roughnesses, view angles, metallic blends, and Clearcoat combinations.
- **Multiple-Scattering Compensation (`turquin_multiscatter_comp`):** Turquin (2019) energy compensation `1 + F0 * (1 / E_ss - 1)` prevents rough metals and dielectrics from losing up to 40% energy at `roughness > 0.6`.
- **Geometric Specular Anti-Aliasing (`kaplanyan_specular_aa` + `toksvig_roughness_aa`):** Screen-space normal derivatives `dpdx(n), dpdy(n)` widen subpixel NDF variance `r' = sqrt(r^2 + min(0.25(|dn/dx|^2 + |dn/dy|^2), 0.16))`.
- **Fresnel (`f_schlick`, `f_dielectric_exact`, `f_conductor_exact`):** Exact unpolarized Snell/Fresnel equations for dielectrics (`IOR -> F0 = ((n-1)/(n+1))^2`, exact Total Internal Reflection `R = 1.0` beyond critical angle `arcsin(1/n)`) and complex refractive index `(eta, k)` for conductors, plus Airy thin-film iridescence, dual-lobe Clearcoat (`base_atten = 1 - w * F_coat`), and Charlie cloth sheen.
- **Photometric & Physical Camera Units:** Luminous flux (`lm`) to isotropic/cone candela (`cd = lm / \Omega`), radiant power (`W`), non-singular windowed inverse-square falloff `win^2 / max(d^2, r_source^2)`, and ISO 2720 `EV100 = log2(N^2 / t * 100 / S)` linear exposure `1 / (1.2 * 2^EV100)`.

### 2.2 Controlled Verification Test Suite (`light_transport::tests`)
All controlled physical tests execute automatically in `cargo test -p engine_render --lib light_transport`:
1. `ws04_white_furnace_energy_conservation_across_roughness_and_angles`: MIS (cosine hemisphere + GGX half-vector) spherical quadrature across `metallic in {0, 0.5, 1}`, `roughness in {0.06..1.0}`, `ndv in {0.12..1.0}`, with and without Clearcoat -> **`0.80 <= R <= 1.015`** everywhere (eliminating the `+3.5%` excess energy noted in early M48-A calibration).
2. `ws04_inverse_square_falloff_exactness_and_near_field_nonsingularity`: Verifies exact `1 : 1/4 : 1/16 : 1/64` ratios at `1, 2, 4, 8 m`, finite `1/r_s^2` near-field cap at `d = 0`, and smooth `0.0` at cutoff radius.
3. `ws04_metallic_and_roughness_sweep_monotonicity`: Verifies monotonic GGX peak broadening with roughness and monotonic diffuse extinction to `0.0` at `metallic = 1.0`.
4. `ws04_angular_fresnel_and_ior_sweep_physical_accuracy`: Verifies `IOR in {1.0, 1.333, 1.50, 1.80, 2.417}`, monotonic `0°..90°` grazing convergence to `1.0`, exact glass→air TIR at `50° > 41.81°`, and conductor Silver reflectance `> 0.94`.
5. `ws04_isotropic_and_anisotropic_smith_continuity_and_photometry`: Verifies `|V_iso - V_aniso(0)| < 1e-5`, Sunny-16 `EV100 = 14.644`, and lumen-to-candela conservation (`cd_iso * 4pi == lumens`).
6. `ws03_transport_channels_partition_and_single_tonemap_invariants`: Verifies `w_screen + w_world == 1.0` partition, channel extraction for all WS03 debug views, and single display transform.

### 2.3 Documented Approximations
- In Raster mode (`SCENE_WGSL`), dielectric glass transmission (`shading_model == 10`) refracts the prefiltered environment / probe field with Cauchy RGB dispersion rather than ray-tracing multi-interface background geometry (full 2-interface solid refraction + TIR + Beer-Lambert + Cauchy Abbe dispersion runs in RTX Production and DragonPathTracer).
- Raster local area lights (`Rect`, `Disk`, `Sphere`, `Tube`) use Most-Representative-Point / reflection-plane intersection with solid-angle normalization, whereas RTX Production and DragonPathTracer perform Monte Carlo surface integration over the emitter geometry.
