# INTEGRAZIONE MANDATO 21 — PARTE VII: DragonRender Architecture Consolidation & Visual Quality

**Data**: 2026-12-10  
**Workstation**: NVIDIA GeForce RTX 3060 (12 GB VRAM, Vulkan 1.3)  
**Baseline di partenza**: commit `8bf5cc1` (`main`)

---

## 1. Fix Architetturali Completati

1. **UI Overlay Render Pass sopra RTX (`crates/engine_render/src/vulkan_helpers/mod.rs`, `vulkan_renderer.rs`, `render_frame.rs`)**:
   - Aggiunto `create_ui_overlay_render_pass` (`LOAD_OP_LOAD`, `initial_layout: COLOR_ATTACHMENT_OPTIMAL`, `final_layout: PRESENT_SRC_KHR`).
   - Dopo la copia GPU `vkCmdCopyBufferToImage` dell'output RTX sulla swapchain, UI, HUD e Gizmo vengono composti direttamente **sopra** il frame RTX senza sovrascrittura e senza disabilitare il ray tracing in presenza di UI.
2. **Parità Visiva Basolato & Materiali Raster ↔ RTX (`crates/engine_render/src/vulkan/rtx_production.rs`)**:
   - Disabilitata la sovrapposizione procedurale `apply_procedural_pbr_detail` sulle superfici dotate di texture reali (`tex_indices.x != 0u || tex_indices.z != 0u`), eliminando il doppio rilievo sul basolato.

---

## 2. Matrice Onesta delle Milestone (M0–M9 / A–G)

| Area / Requisito | Stato | Evidenza / Motivazione |
|---|---|---|
| **Rimozione blocco UI su RTX + UI Overlay `LOAD_OP_LOAD`** | **Completato e verificato** | `ui_overlay_render_pass` attivo in `render_frame.rs`, 53/53 test `engine_render` passati |
| **Parità Basolato & Materiali Raster ↔ RTX** | **Completato e verificato** | `parity_100_percent: true` (`55/55` entità, `63/63` texture map, `0` overflow) |
| **Benchmark `MetallariVsTruzzi` 2.60M triangoli** | **Completato e verificato** | Raster 2000f: `276.2 FPS`; Hybrid RTX 1080p Perf: `107.4 FPS` (`9.31 ms`) |
| **Stress Test 100 Switch** | **Completato e verificato** | `zero_vram_leak: true` (`184.01 MB` → `82.94 MB`) |
| **Validatori CLI (`validate-render`, `validate-projects`)** | **Completato e verificato** | `ALL_RENDER_VALIDATIONS_PASSED`, `ALL_VERIFIED` |
| **G-buffer condiviso + Ray Tracing solo secondario (senza primary rays in Hybrid)** | **Parzialmente implementato** | Attualmente Hybrid RTX usa ancora `PersistentRtxEngine` con primary rays + UI overlay; la separazione completa con rasterizzazione primaria → G-buffer condiviso resta aperta |
| **Descriptor Indexing oltre 128 slot & Texture Streaming KTX2/BCn unificato** | **Parzialmente implementato** | Limite corrente 128 slot `pbr_textures` (`binding_array`), `0` overflow su Palermo; scaling a 512–1024+ texture da completare |
| **NVIDIA NRD / DLSS / FSR 3 / XeSS SDK esterni** | **Non implementato** | Nessun SDK binario proprietario linkato nel repository; denoising nativo attivo (`DragonDenoise 2.0`) |
