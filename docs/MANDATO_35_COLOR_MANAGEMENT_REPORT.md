# Mandato 35 — Professional Color Management Report (WS09)

- **Classificazione**: `GPU_VERIFIED` / `EDITOR_READY`
- **Moduli coinvolti**:
  - `crates/engine_render/src/color_grading.rs`
  - `crates/engine_render/src/tonemap.wgsl`
  - `crates/engine_render/src/shaders.rs`
  - `crates/engine_render/src/vulkan/rtx_production.rs`
  - `crates/engine_render/src/vulkan/textures.rs`
  - `crates/engine_assets/src/semantic_classifier.rs`

## 1. Pipeline Colore Scene-Linear HDR Unificata

1. **Decodifica Texture e Protezione Mappe Dati**:
   - Le mappe cromatiche (`albedo_texture`, slot 0; `emissive_texture`, slot 3) con `linear_color_factors = true` sono caricate in GPU come `VK_FORMAT_R8G8B8A8_SRGB` (decodifica hardware IEC 61966-2-1 prima del filtraggio bilineare/anisotropo).
   - Le mappe dati (`normal_texture`, slot 1; `metallic_roughness_texture` / ORM, slot 2) sono **sempre** caricate come `VK_FORMAT_R8G8B8A8_UNORM` lineare sia nel Rasterizer (`textures.rs`) che in Hardware RTX (`rtx_production.rs:2530-2536`), impedendo qualsiasi distorsione gamma su normali, roughness, metallic e AO.
   - Il classificatore semantico (`semantic_classifier.rs`) impedisce inoltre che file `.exr` dati (`*_nor_gl_4k.exr`, `*_rough_4k.exr`) vengano interpretati come HDRI ambientali.
2. **Allineamento Display Transform & Tone Mapping tra Raster, RTX e Path Tracer**:
   - Nel Mandato 34 `PROD_HDR_RESOLVE_WGSL` in `rtx_production.rs` codificava staticamente `agx_complete(col)` ignorando `RenderSettings::tone_mapper` e `RenderSettings::saturation`.
   - Nel Mandato 35 `PROD_HDR_RESOLVE_WGSL` include direttamente `tonemap.wgsl` (`apply_tonemap(col, tm_id)`), supportando in tempo reale tutti e 6 gli operatori (`ACES Filmic`, `AgX`, `Filmic`, `Reinhard`, `Khronos Neutral`, `Artistic`), oltre a `White Balance`, `Lift/Gamma/Gain`, `Contrast`, `Saturation` e `Vibrance`, in parità con `SCENE_WGSL` e `color_grading::tonemap_rgb`.
3. **Esportazione e Confronto Radiometrico Scene-Linear Pre-Tonemap**:
   - **Hardware RTX**: `VulkanRenderer::readback_rtx_hdr_linear_image()` legge e rimodula i buffer `DEVICE_LOCAL` FP16 (`denoised_fp16 * albedo_fp16`) prima di esposizione, bloom e tonemapping, verificando contestualmente il conteggio di eventuali `NaN`/`Inf`.
   - **Path Tracer**: `PtScene::render_hdr_linear_with_seed()` restituisce direttamente la radianza scene-linear RGB `[f32; 3]` pre-tonemap insieme a `PtRenderDiagnostics`.
   - **Diagnostica Viewport & Editor**: `ViewportMode::HdrLuminance` (`mode 18`), `ViewportMode::FalseColor` (`mode 19`, mappa esposizione EV su 8 stop intorno al grigio medio `0.18`), e `RenderSettings::photometric_calibration_mode` sono esposti live in Dragon Graphics Studio 2.0.
