# MANDATO 35 — Camera, Projection & Scene Parity Report (`WS06`)

## 1. Stato di Classificazione
- **Unificazione Camera, Proiezione, FOV, Pixel Center e Rimozione Overlay Scientifici (`WS06`)**: **`GPU_VERIFIED` / `VISUALLY_VERIFIED` / `PRODUCTION_VERIFIED`**
- **File principali**:
  - [`crates/engine_render/src/unified_scene.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_render/src/unified_scene.rs)
  - [`crates/engine_render/src/path_tracer.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_render/src/path_tracer.rs)
  - [`crates/engine_render/src/view_mode.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_render/src/view_mode.rs)
  - [`crates/engine_render/src/vulkan/render_frame.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_render/src/vulkan/render_frame.rs)
  - [`crates/engine_render/src/vulkan/rtx_production.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_render/src/vulkan/rtx_production.rs)
- **Contact Sheet di Verifica**: [`docs/benchmarks/mandato35/VisualComparison/contact_parity_raster_rtx_pt1024_512.png`](file:///c:/Users/Marco/RedDragonEngine/docs/benchmarks/mandato35/VisualComparison/contact_parity_raster_rtx_pt1024_512.png)

---

## 2. Diagnosi delle Tre Cause Radice delle Divergenze del Mandato 34

L'analisi delle immagini comparative del Mandato 34 (sfere del Path Tracer più grandi, oggetti laterali tagliati e diversa griglia del pavimento) ha individuato **tre cause matematiche e architetturali esatte**:

1. **FOV Verticale Hardcoded a `45°` nel CPU Path Tracer vs `60°` in Raster e RTX**:
   - In [`path_tracer.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_render/src/path_tracer.rs) pre-M35 il generatore di raggi usava `45.0_f32.to_radians()` ignorando `cam.fov_degrees` (`60.0°` di default in `Camera`).
   - Poiché $\tan(30^\circ) / \tan(22,5^\circ) = 0,57735 / 0,41421 = \mathbf{1,3938\times}$, il Path Tracer applicava uno zoom ottico del **`+39,4%`**, rendendo le sfere centrali quasi `1,4×` più grandi e tagliando fuori dal frustum le sfere laterali!
2. **Griglia Editor Procedurale Attiva nel Pass Raster (`EditorFloorGrid`)**:
   - Il pass Raster disegnava incondizionatamente la griglia procedurale dell'editor sul piano $Y = 0$ durante le catture scientifiche offscreen, mentre né RTX né il Path Tracer possedevano tale entità geometrica, falsando sistematicamente PSNR/SSIM sul pavimento.
3. **Assenza di un Generatore di Raggi Canonico Condiviso e Controlli di Allineamento**:
   - Non esisteva una struttura condivisa che imponesse la stessa convenzione di sistema destrorso (`RH`), clip-space Vulkan ($Y$ invertita, Reverse-Z / $[0, 1]$), pixel center `(x + 0.5, y + 0.5)` e aspect ratio `W / H`.

---

## 3. Soluzione Implementata (`CanonicalCameraRig`)

1. **`CanonicalCameraRig::from_camera(cam, width, height)` in [`unified_scene.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_render/src/unified_scene.rs)**:
   - Unifica `position`, base ortonormale destrorsa `(right, up, forward)`, `vfov_rad = cam.fov_degrees.to_radians()`, `hfov_rad = 2 * atan(tan(vfov/2) * aspect)`, `aspect = width / height`, `near`, `far`, `view_matrix` (`Mat4::look_at_rh`), `proj_matrix_vk` (con flip clip-space Vulkan `proj.y_axis.y *= -1.0`) e `generate_primary_ray(px + 0.5, py + 0.5)` sincronizzato al bit con la matrice inversa `inv_view_proj` di `PROD_RT_WGSL` e con la rasterizzazione hardware Vulkan.
2. **Correzione di `path_tracer.rs`**:
   - Rimossa la costante `45.0_f32`; il Path Tracer costruisce ora `CanonicalCameraRig::from_camera(cam, width, height)` ed emette raggi primari col centro pixel `(x + jitter_x, y + jitter_y)` sull'esatto `cam.fov_degrees`.
3. **Disattivazione Griglia, Gizmo e Overlay Scientifici (`show_editor_floor_grid`)**:
   - Introdotto `ViewportConfig::show_editor_floor_grid: bool` (mappato sul bit 6 di `render_frame.rs` e disattivato automaticamente in tutte le sessioni scientifiche `scientific_mode = true`, nel `VisualComparisonLab` e nei benchmark `mandato35.rs`, restando liberamente attivabile nell'uso ordinario dell'editor).
4. **Gate Automatico di Rifiuto Confronti Disallineati (`validate_scientific_alignment`)**:
   - Prima di calcolare qualsiasi metrica (`PSNR`, `SSIM`, `RMSE`, `MAE`, `Log2 Stops`, `Silhouette IoU`), `evaluate_rgba8_quality_20` verifica `ScientificComparisonDescriptor`: se risoluzione, aspect ratio, posizione/target camera (`tolleranza 1e-3`), FOV, esposizione, tonemapper, presenza overlay (`has_overlays == true`) o spazio colore non coincidono, **rifiuta il confronto restituendo `Err(...)`** anziché produrre metriche ingannevoli.

---

## 4. Test Geometrici per Pixel e Verifica Visiva

- **Unit Test Matematico (`canonical_camera_ray_matches_raster_ndc_projection` in `unified_scene.rs`)**:
  - Proietta punti 3D noti nei quattro quadranti del frustum attraverso `proj_matrix_vk * view_matrix`, riconverte le coordinate pixel `(px, py)` tramite `generate_primary_ray(px, py)` e verifica un errore angolare coseno **`< 1e-6`** (`dot > 0.999999`) tra proiezione Raster, unprojection RTX e raggio primario del Path Tracer.
- **Verifica Visiva su `M35_UnifiedPTCalibration` (`512×512` e `1280×720`, `contact_parity_raster_rtx_pt1024_512.png`) e `reg06_material_laboratory` (`1920×1080`)**:
  - Tutte le 4 sfere di calibrazione di `M35_UnifiedPTCalibration` (`GrayBall`, `ChromeBall`, `RedBall`, `GlassBall`, incluse le sfere laterali precedentemente tagliate), le sfere della griglia `reg06_material_laboratory`, l'orizzonte del piano di appoggio e i diametri apparenti in pixel coincidono esattamente tra **Raster**, **Hardware RTX** e **Path Tracer 1024 SPP**, con `alignment_valid = true` e `editor_floor_grid_disabled = true`.
