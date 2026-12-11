# Mandato 35 — Unified Render Scene Architecture Report (WS05)

- **Classificazione**: `GPU_VERIFIED` / `LIVE_INTEGRATED`
- **Modulo principale**: `crates/engine_render/src/unified_scene.rs`
- **Integrazioni live**:
  - Rasterizer Vulkan (`crates/engine_render/src/vulkan/render_frame.rs`, `crates/engine_render/src/shaders.rs`)
  - Hardware RTX Production (`crates/engine_render/src/vulkan/rtx_production.rs`)
  - Reference BVH Path Tracer (`crates/engine_render/src/path_tracer.rs`)
  - Dragon Graphics Studio 2.0 (`crates/engine_editor/src/dragon_graphics_studio.rs`)

## 1. Divergenze Individuate nell'Audit del Mandato 34

L'audit incrociato dei tre renderer post-Mandato 34 (`30b19c2`) ha evidenziato cinque divergenze strutturali nella rappresentazione della scena:

1. **Camera & Proiezione**: `build_pt_scene_from_world` fissava `fov_deg: 45.0` ignorando `Camera::fov_degrees` (`60.0°` in Raster e RTX), causando uno zoom artificiale di `1.394×` e il taglio laterale delle sfere esterne.
2. **Semantica Materiali Triplicata**: decodifica `sRGB -> Linear`, riflettanza dielettrica a incidenza normale $F_0$, `effective_roughness()` (con wetness), `transmission` vs `Translucent` e assorbimento volumetrico seguivano tre logiche indipendenti.
3. **Luci Puntuali Divergenti**: una `LightKind::Point` denominata `"Key"` veniva valutata come punto isotropo nel Raster, convertita silenziosamente in una Rect area light `1.9 m × 1.9 m` orientata verso `-Y` in `rtx_production.rs:2487` (`ent.name.contains("Key")`), e approssimata da una sfera emissiva `10×` più debole nel Path Tracer.
4. **Overflow Texture RTX**: `RT_TEXTURE_DESCRIPTOR_COUNT = 128` (`126` slot utilizzabili) causava il fallback a `vec4(1.0)` bianco delle texture oltre lo slot 126 (`Road`, `Sidewalk`, `ToyCar` nella scena urbana con `Cozy Stone Village House.glb`, che richiede `161` mappe texture).
5. **Overlay Editor nel Confronto Scientifico**: `SCENE_WGSL` disegnava una griglia metrica procedurale sul pavimento non texturizzato a `y = 0` in modalità `Lit`, assente in RTX e Path Tracer.

## 2. Architettura Canonica Introdotta (`unified_scene.rs`)

### 2.1 `CanonicalCameraRig`
Unifica `position`, `target`, `up`, base ortonormale destrorsa `(forward, right, ortho_up)`, `vertical_fov_deg`, `tan_half_vfov`, `aspect`, `near`/`far`, `view_matrix()`, `projection_matrix_vulkan()` (clip-space Vulkan Y-flip, depth `[0, 1]`) e `primary_ray(px_x, px_y)` con convenzione pixel-center `(x + 0.5, y + 0.5)`.
- Verificato dal test unitario `canonical_camera_ray_projection_roundtrip_subpixel_exact` con errore di roundtrip proiezione ↔ raggio `< 1e-3 px`.

### 2.2 `CanonicalMaterialSemantic`
Singola funzione canonica `CanonicalMaterialSemantic::from_material(&Material)` consumata da Raster (`render_frame.rs`), Hardware RTX (`rtx_production.rs::build_material_table`) e Path Tracer (`PtMaterial::from_canonical`):
- Decodifica coerente `linear_base_color` e `linear_emissive` in funzione di `linear_color_factors`.
- Calcolo fisico di `dielectric_f0` a partire da `ior` (`((ior - 1)/(ior + 1))^2`) modulato da `KHR_materials_specular` (`specular_factor` e `specular_color`) e profilo `Subsurface` (`0.028`).
- Distinzione semantica unificata tra `Opaque`, `Masked` (`alpha_cutoff`), `Translucent` (alpha-blending) e `Transmission` dielettrica rifrattiva (`KHR_materials_transmission`), con coefficiente di estinzione di Beer-Lambert $\sigma_a = -\ln(\text{attenuation\_color}) / d_{\text{att}}$ (`m⁻¹`).
- Maschera compatta `raster_tex_skip_flags` (`bit0..bit4`) per evitare texture fetch superflui e abilitare `mr_tex.r` solo in presenza di ORM reale (`occlusionTexture` / suffisso `_orm`/`_arm`).

### 2.3 `CanonicalPunctualLight` & `extract_canonical_lights`
Estrae tutte le luci attive (`Directional`, `Point`, `Spot`, `Rect`, `Disk`, `Sphere`, `Tube`) tramite `physical_lighting::evaluate_light_component`, rimuovendo l'euristica `ent.name.contains("Key")` in RTX e le sfere emissive proxy nel Path Tracer. Hardware RTX supporta ora un buffer dedicato `@binding(12) var<storage, read> lights: array<RtxLight>` fino a **64 luci locali** per scena (incluse tutte le **14 luci `KHR_lights_punctual`** di `Cozy Stone Village House.glb`).

## 3. Evidenze di Parità Verificate su GPU

In `docs/benchmarks/mandato35/RTX/rtx_stress_report.json` (`Cozy Stone Village House.glb` + terreno):
- `raster_active_mesh_entities`: **491** | `rtx_extracted_entities`: **491** (`parity_100_percent: true`)
- `assigned_texture_maps`: **161** | `resolved_texture_maps`: **161** | `texture_descriptor_overflow`: **0** (`material_parity_100_percent: true`)
- `active_local_lights`: **14** luci `KHR_lights_punctual` attive simultaneamente in Raster, RTX e Path Tracer.
