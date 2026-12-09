# INTEGRAZIONE MANDATO 21 — PARTE VII: DragonRender Architecture Consolidation & Visual Quality

**Data**: 2026-12-10  
**Workstation**: NVIDIA GeForce RTX 3060 (12 GB VRAM, Vulkan 1.3)  
**Baseline di partenza**: commit `86a53ee` (`main`)

---

## 1. Fix P0 Completati

1. **Rimozione del blocco UI su Hybrid/Full RTX (`crates/engine_render/src/vulkan/render_frame.rs`)**:
   - Rimossa la condizione `&& self.ui_scratch_draws.is_empty()` dal ramo `rtx_production_mode != Raster`. La presenza di UI, HUD o Gizmo non disabilita più il percorso Hardware Ray Query.
2. **Parità Visiva Basolato & Materiali Raster ↔ RTX (`crates/engine_render/src/vulkan/rtx_production.rs`)**:
   - Disabilitata la sovrapposizione procedurale `apply_procedural_pbr_detail` su tutte le superfici dotate di texture reali (`tex_indices.x != 0u || tex_indices.z != 0u`), eliminando il doppio pattern/rilievo sul basolato e sui materiali PBR di Palermo.

---

## 2. Verifica Completa su RTX 3060 (`MetallariVsTruzzi` Città Completa — `2.600.020` Triangoli)

- **Parità Scena & Materiali (`SceneParityDiagnostics`)**:
  - `parity_100_percent: true` (`55/55` entità mesh, `35` mesh uniche risolte da `AssetRegistry`)
  - `material_parity_100_percent: true` (`55/55` entità materiale, `63/63` texture map risolte, `0` fallback, `0` descriptor overflow)
- **Benchmark `MetallariVsTruzzi` (`Palermo_LaNoce_VerticalSlice`, 2.60M triangoli)**:
  - **Raster High (2.000 frame)**: `3.621 ms` avg (**276.2 FPS**, `1% low: 235.5 FPS`)
  - **Hybrid RTX 1080p Performance (100 frame)**: `9.311 ms` avg (**107.4 FPS**, `P99: 9.547 ms`)
  - **Hybrid RTX 1080p Balanced**: `14.210 ms` (`9.082.229` texture samples GPU)
- **Stress Test 100 Switch**: `zero_vram_leak: true` (`184.01 MB` → `82.94 MB`).
- **Validatori CLI**: `engine-cli validate-render` (`ALL_RENDER_VALIDATIONS_PASSED`), `engine-cli validate-projects` (`ALL_VERIFIED` su `MetallariVsTruzzi` e tutti i 7 progetti indipendenti).
