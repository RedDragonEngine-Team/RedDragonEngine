# MANDATO 35 — Editor Integration & Dragon Graphics Studio 2.0 Report (`WS37`–`WS40`)

## 1. Stato di Classificazione
- **Dragon Graphics Studio 2.0 (13 Tab Integrati) (`WS37`)**: **`EDITOR_READY` / `LIVE_INTEGRATED` / `TEST_VERIFIED`**
- **Material Inspector Avanzato & Auto-Import PBR (`WS38`)**: **`EDITOR_READY` / `LIVE_INTEGRATED`**
- **RTX Profiler & Memory Inspector (`WS39`)**: **`EDITOR_READY` / `GPU_VERIFIED`**
- **Integrated Visual Comparison Laboratory 2.0 (`WS40`)**: **`EDITOR_READY` / `LIVE_INTEGRATED`**
- **File principali**:
  - [`crates/engine_editor/src/dragon_graphics_studio.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_editor/src/dragon_graphics_studio.rs)
  - [`crates/engine_editor/src/app/windows.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_editor/src/app/windows.rs)
  - [`examples/dragon_graphics_ultimate/src/main.rs`](file:///c:/Users/Marco/RedDragonEngine/examples/dragon_graphics_ultimate/src/main.rs)

---

## 2. Architettura Reale dei 13 Tab (`StudioTab` in `dragon_graphics_studio.rs`)

La finestra `"🐉 DragonGraphics Studio 2.0 (Mandato 35 — 13 Studios)"` espone **13 tab** nell'enum `StudioTab` (`dragon_graphics_studio.rs:126–175`), preservando i 10 workspace specializzati esistenti e inserendo ai **tab 2, 3 e 4** i tre nuovi strumenti live del Mandato 35:

1. **`1. Material Graph` (`MaterialGraph`)**: editor nodale procedurale con compilazione WGSL→SPIR-V live e undo/redo (`graph_undo`/`graph_redo`).
2. **`2. Material Inspector & PBR Lib` (`MaterialInspector2` — Nuovo M35 `WS38`, `WS18`, `WS32`)**:
   - Ispeziona e modifica in tempo reale i componenti `Material` vivi delle entità ECS (`base_color`, `metallic`, `roughness`, `ior`, `transmission`, `thickness`, `attenuation_color/distance`, `clearcoat`, `clearcoat_roughness`, `anisotropy`, `sheen`, `subsurface`, `iridescence`), lo spazio colore delle texture (`sRGB` vs `LinearData`), i flag shader (`CanonicalMaterialSemantic`), le texture mancanti e la stima memoria, invocando `mark_rtx_scene_dirty()` ad ogni modifica.
   - Permette il salvataggio in `material_backups: HashMap<String, Material>` e il **ripristino non distruttivo** del materiale originale.
   - Applica con 1 clic tutti i **27 `ProfessionalMaterialPreset`** (`WS18`) e importa in sola lettura intere cartelle PBR tramite `discover_pbr_material_sets` (`WS32`, con cooking derivato ORM / `Y:HALF` EXR / normal DX→GL in `Saved/DDC/mandato35_pbr_cooked/`).
   - Consente di isolare nel viewport i canali `ViewportMode` reali (`Lit`, `BaseColor`, `Normals`, `Roughness`, `Metallic`, `AmbientOcclusion`, `HdrLuminance`, `FalseColorExposure`).
3. **`3. RTX Profiler & BLAS/TLAS` (`RtxProfiler2` — Nuovo M35 `WS39`)**:
   - Legge i contatori hardware reali `RtxProfilerTelemetry` prodotti da `PersistentRtxEngine` (`blas_unique_count`, `tlas_count`, `tlas_instance_count`, `shared_mesh_count`, `unique_mesh_triangles`, `instanced_scene_triangles`, `geometry_duplication_ratio`, `blas_uncompacted_bytes`, `blas_compacted_bytes`, `blas_compaction_ratio`, `tlas_bytes`, `scratch_pool_bytes`, `mesh_tri_arena_bytes`, `texture_vram_bytes`, `render_target_vram_bytes`, `blas_cache_hits`/`misses`, `update_tier`, `cpu_prepare_ms`, `last_blas_build_cpu_ms`, `gpu_tlas_build_ms`, `gpu_rayquery_ms`, `gpu_temporal_denoise_ms`, `gpu_hdr_resolve_ms`, `gpu_total_ms`) e pilota live `rtx_production_mode` e `rtx_ray_budget`.
4. **`4. Visual Comparison Lab 2.0` (`VisualCompareLab2` — Nuovo M35 `WS30`, `WS40`)**:
   - **Live Viewport Split / Wipe** (`ab_comparison.enabled`, `divider_01`) e **Scientific Validation Mode** (forza `settings.show_editor_floor_grid = false` in `sync_to_render_settings`).
   - **Camera Lock reale**: collegato in [`app/windows.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_editor/src/app/windows.rs) a `EditorApp::camera` tramite `locked_camera_pose` (congela `position`, `target` e `fov_degrees`).
   - **Exposure & Tonemapper Lock reale**: congela `settings.exposure` e `settings.tone_mapper` su `locked_exposure_tm` in `sync_to_render_settings`.
   - **Pre-Flight Alignment Guard con snapshot indipendenti Slot A / Slot B**: registra pose camera, FOV, esposizione e tonemapper separati in `compare_slot_a_desc` e `compare_slot_b_desc`, rifiutando confronti scientifici non allineati tramite `validate_scientific_alignment(&desc_a, &desc_b)` e calcolando `PSNR`, `SSIM`, `RMSE`, `MAE`, `HDR Log2 Stops RMSE`, `Silhouette IoU` ed export PNG della heatmap `4×`.
5. **Tab `5`–`13` (`VFX Studio`, `GI & Shadow Studio`, `Atmosphere & Weather`, `Water & Reflections`, `Terrain & Foliage`, `Character & Hair`, `Decals & Destruction`, `PostFX & Color`, `Frame Debugger & VRAM`)**:
   - `sync_to_render_settings` sincronizza sul renderer principale tutti i parametri live M35 (`view_mode`, `exposure`, `tone_mapper`, `saturation`, `contrast`, `photometric_calibration_mode`, `hdri_rotation_deg`, `hdri_intensity`, `hdri_background/specular/diffuse_intensity`, `apply_hdri_professional_preset` con gli 8 `HdriProfessionalPreset`, `rtx_production_mode`, `rtx_ray_budget`, `rtx_half_res_gi`, `show_editor_floor_grid`, `adaptive_target_fps`, oltre a `gi`, `sky`, `fog`, `water`, `ssr`, `bloom` e telemetria live `VK_EXT_memory_budget` nel tab 13).
   - **Trasparenza su controlli preview legacy M31**: alcuni controlli di simulazione/preview introdotti nel Mandato 31 nei tab specializzati 5 e 9–12 (es. temperatura termica VFX, nuvole volumetriche/ReSTIR/VSM pianificati per M37–M38, decal pool preview) aggiornano i simulatori analitici di preview del rispettivo studio in attesa dell'integrazione GPU prevista nei Mandati 37–38.
