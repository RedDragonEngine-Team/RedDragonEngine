# MANDATO 34 — Shadow System Report (WS13)

**Status**: 2048² 2×2 Shadow Atlas (Texel-Snapped Sun + up to 3 Local Shadow Casters) + Rotated Poisson PCF + Static Caster Cache + Slope-Adaptive Normal-Offset Bias (M34) + Hardware RT Soft Shadows: **`VISUALLY_VERIFIED`** · Cascaded Shadow Maps (CSM) & Virtual Shadow Maps (VSM): **`SCAFFOLD_ONLY`**.

## 1. Verified implementation & M34 improvements

- **Raster Shadow Atlas** (`render_frame.rs:867–891`, `shaders.rs:sample_shadow_pcf`):
  - 2048×2048 `D32_SFLOAT` atlas partitioned into 4× 1024² tiles: Tile 0 = texel-snapped directional sun, Tiles 1–3 = top 3 local point/spot/rect shadow casters prioritized by `LightCullingSystem`.
  - Per-pixel Interleaved Gradient Noise (IGN) rotated 12-tap Poisson disk PCF (4/8/12 taps by shadow quality) + wide-tap macro AO.
  - Static shadow tile retention (`ShadowAtlasCache`, `shadow_retained_render_pass`).
  - **Mandato 34 fixes**:
    1. **Slope-adaptive normal-offset bias** (`shaders.rs:356`: `world_pos + normal * (0.010 + 0.028 * (1.0 - ndl))`): tightens contact shadows on flat surfaces (less peter panning) while eliminating shadow acne on grazing geometry.
    2. **Shading model shadow casting fix** (`render_frame.rs:1322`): extended shadow pass filter so newly wired PBR models `7..12` (Anisotropy, Sheen, Iridescence, Transmission, TwoSidedFoliage, Pearl) cast shadows properly.
    3. **Vulkan validation fix** (`render_frame.rs:1269–1279`): stopped passing `clear_values` to `shadow_retained_render_pass` (`loadOp == LOAD`), eliminating all 3 `VK_LAYER_KHRONOS_validation` warnings!
- **Hardware RTX Soft Shadows** (`rtx_production.rs:654–740`): stratified area-light and sun penumbra ray queries.

## 2. Known limits

- **No multi-cascade CSM** (single 60 m texel-snapped orthographic frustum for sun shadows).
- **VSM page table** in `shadow_cache.rs:134` and PCSS math are CPU scaffold only, not sampled in `SCENE_WGSL`.
