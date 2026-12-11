# MANDATO 35 — Unified DragonMaterial Parity Report (`WS07`)

## 1. Stato di Classificazione
- **Unified DragonMaterial Architecture (`CanonicalMaterialSemantic`, Packing GPU, 1024-Slot RTX Descriptor Parity) (`WS07`)**: **`GPU_VERIFIED` / `VISUALLY_VERIFIED` / `PRODUCTION_VERIFIED`**
- **File principali**:
  - [`crates/engine_render/src/unified_scene.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_render/src/unified_scene.rs)
  - [`crates/engine_core/src/material.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_core/src/material.rs)
  - [`crates/engine_render/src/vulkan/render_frame.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_render/src/vulkan/render_frame.rs)
  - [`crates/engine_render/src/vulkan/rtx_production.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_render/src/vulkan/rtx_production.rs)
  - [`crates/engine_render/src/path_tracer.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_render/src/path_tracer.rs)
  - [`examples/dragon_graphics_ultimate/src/production_slices.rs`](file:///c:/Users/Marco/RedDragonEngine/examples/dragon_graphics_ultimate/src/production_slices.rs)

---

## 2. Semantica Canonica Condivisa (`CanonicalMaterialSemantic`)

Per eliminare tre interpretazioni indipendenti e divergenti di `Material` nei backend **Raster**, **Hardware RTX** e **CPU Path Tracer**, [`unified_scene.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_render/src/unified_scene.rs) introduce `CanonicalMaterialSemantic::from_material(mat)` come **singola fonte di verità** per:

- **Canali Base & Spazio Colore**: `base_color_linear` (con decode sRGB condizionato da `linear_color_factors`), `opacity`, `metallic`, `effective_roughness` (clamp numerico non distruttivo `[0.045, 1.0]` con modulazione bagnato `wetness`), `emissive_linear * emissive_strength`, `ambient_occlusion`, `alpha_cutoff`, `blend_mode`, `double_sided`, `unlit`.
- **Dielettrici, Speculare e Rifrazione**: `ior` (`[1.02, 2.50]`), `dielectric_f0` calcolato analiticamente da $\left(\frac{\text{IOR}-1}{\text{IOR}+1}\right)^2 \cdot \text{specular} \cdot \mathbf{c}_{\text{spec\_tint}}$ (`KHR_materials_ior` + `KHR_materials_specular`), `transmission`, `thickness` e coefficiente di assorbimento volumetrico di Beer-Lambert $\boldsymbol{\sigma}_a = -\ln(\max(\mathbf{c}_{\text{att}}, 10^{-4})) / \max(d_{\text{att}}, 10^{-3})$ (`KHR_materials_volume`).
- **Lobi Avanzati**: `clearcoat`, `clearcoat_roughness`, `sheen_color`, `sheen_roughness`, `anisotropy`, `anisotropy_rotation`, `iridescence`, `iridescence_ior`, `subsurface`, `two_sided_foliage`.
- **Packing, Stride, Allineamento e Flag Texture**:
  - `ProdMatGpu` (`112 byte`, 7 × `[f32/u32; 4]`, allineato `std430`/`std140` verificato con `bytemuck::Pod` e test di layout) trasporta i parametri già normalizzati da `CanonicalMaterialSemantic`, inclusi il bit `has_packed_orm` (canale `R = AO`, `G = Roughness`, `B = Metallic`) e `thin_walled`.
  - **Capacità Descriptor RTX innalzata da `128` a `1024` texture (`1..=1022` PBR + slot `0` fallback + slot `1023` HDRI)**: verificato `texture_descriptor_overflow = 0` e `material_parity_100_percent = true` su tutte le scene del Mandato 35, incluso `Cozy Stone Village House.glb` (`161 / 161` mappe risolte) e tutte le 29 inquadrature dello Showcase 2.0.

---

## 3. Riproduzione e Causa Generale dell'Asfalto Bianco/Riflettente del Mandato 34 (`WS07`, `WS36`)

L'indagine richiesta da `WS07` sull'anomalia dell'ambiente urbano del Mandato 34 (asfalto scuro in Raster ma quasi bianco e speculare in Ray Tracing) ha individuato **tre cause generali concorrenti**, tutte corrette alla radice:

1. **Moltiplicatore Grigio-Chiaro `base_color = [0.78, 0.78, 0.80]` + Doppia Modulazione `wetness` su `ph_asphalt_wet` (`production_slices.rs`)**:
   - Il materiale `ph_asphalt_wet` impostava sia un `base_color` moltiplicativo chiaro con `wetness = 0.35` e `clearcoat = 0.38`, sia una texture `_arm`/`_rough` esterna; quando la texture roughness non veniva letta come dato lineare o cadeva su fallback bianco `1.0` / roughness ridotta dalla wetness, la combinazione di `clearcoat` alto e roughness bassa trasformava la strada in una lastra speculare chiara sotto il cielo diurno.
2. **Mancata Trasformazione Object-to-World delle Derivate `dp1`/`dp2` nel Normal Mapping e Mip LOD RTX (`rtx_production.rs`)**:
   - Con un piano stradale fortemente scalato (`Vec3::new(36.0, 0.2, 24.0)`), calcolare la footprint mip o il frame tangente in spazio oggetto senza `hit.object_to_world` alterava il livello mip e appiattiva il micro-rilievo della normal map dell'asfalto ai grazing angles, esaltando la riflessione speculare Fresnel rasente del cielo luminoso.
3. **Saturazione a 128 Texture e Mancata Lettura del Canale AO Packed ORM in RTX**:
   - Nelle scene urbane ricche (con `Cozy Stone Village House.glb` che da solo usa `161` texture), il vecchio limite `RT_TEXTURE_DESCRIPTOR_COUNT = 128` faceva cadere le texture successive sul fallback bianco `vec4(1.0)`! Inoltre `PROD_RT_WGSL` leggeva `mr_tex.g` e `mr_tex.b` ma ignorava l'occlusione micro-cavità `mr_tex.r` delle mappe `_arm_4k` di Poly Haven (`asphalt_02_arm_4k.jpg`), privando l'asfalto dell'auto-ombreggiamento dei pori in RTX.

### Verifica Visiva Post-Correzione
Il contact sheet [`docs/benchmarks/mandato35/Showcase/contact_reg01_urban_asphalt_1920x1080.png`](file:///c:/Users/Marco/RedDragonEngine/docs/benchmarks/mandato35/Showcase/contact_reg01_urban_asphalt_1920x1080.png) dimostra che l'asfalto urbano in Hardware RTX ha ora **esattamente la stessa cromia scura, rugosità micro-porosa e rilievo tangente** del percorso Raster (`material_parity_100_percent = true`, `texture_descriptor_overflow = 0`).
