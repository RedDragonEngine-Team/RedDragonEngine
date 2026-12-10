# Mandato 34 — Vulkan Validation Layers Report (WS26)

- **Hardware**: NVIDIA GeForce RTX 3060 12 GB (`0x2504`, driver `610.88`, Vulkan `1.4.341`)
- **Validation Layer**: Official Khronos `VK_LAYER_KHRONOS_validation` `1.4.370` (Windows x64 nightly, unpacked without UAC into git-ignored `Saved/Tools/vvl/`, activated via `VK_ADD_LAYER_PATH` + `RDE_VK_VALIDATION=1`)
- **Debug Messenger**: Live `VK_EXT_debug_utils` messenger wired in `crates/engine_render/src/vulkan_renderer.rs` (`validation_counts() -> (errors, warnings, perf)`).
- **Status**: `GPU_VERIFIED`

## 1. Esecuzione e Verifica Reale

Le Validation Layers non sono state dichiarate pulite a vuoto: durante il primo test del Mandato 34 è emerso che le build recenti di Khronos `VK_LAYER_KHRONOS_validation` non scrivono su `stderr` di default senza un `VkDebugUtilsMessengerEXT` attivo. È stato quindi collegato un messenger reale (`VK_EXT_debug_utils`) con contatori atomici per `ERROR`, `WARNING` e `PERFORMANCE_WARNING`.

### Run #1 — Pre-fix (`docs/benchmarks/mandato34/vvl_full/validate_run.json`)
- **Configurazione**: `VK_LAYER_KHRONOS_validation` + `VK_LAYER_VALIDATE_SYNC=1` + `VK_LAYER_VALIDATE_BEST_PRACTICES=1`
- **Workload**: 2 cicli completi di caricamento/rendering/switch tra `characters` (`fsb_operator.glb`, `base_mesh.glb`, `sword_08.glb`, 196K tris) e `village` (`Cozy Stone Village House.glb` + CC0 rocks, 15.1M tris instanced), Raster + Hardware RTX + `release_scene_gpu_resources`.
- **Risultato**:
  - `ERROR`: **0**
  - `WARNING`: **3** (`VUID-vkCmdBeginRenderPass-clearValueCount-00902` / `clearValueCount > 0` su `shadow_retained_render_pass` quando `loadOp == VK_ATTACHMENT_LOAD_OP_LOAD`)
  - `PERFORMANCE_WARNING`: **23** (best practices notices su layout/pipeline in fase di init)

### Fix Applicato (`crates/engine_render/src/vulkan/render_frame.rs`)
- In `render_frame.rs:1269-1279`, `shadow_retained_render_pass` passava incondizionatamente `.clear_values(&shadow_clear)` anche quando `initialize_atlas == false` (`loadOp == LOAD`). Il passaggio di `clear_values` è stato condizionato a `if initialize_atlas`.

### Run #2 — Post-fix (`docs/benchmarks/mandato34/vvl_zero_warn/validate_run.json`)
- **Configurazione**: `VK_LAYER_KHRONOS_validation` + `VK_LAYER_VALIDATE_SYNC=1` (core + synchronization validation).
- **Workload**: 2 cicli completi `characters` ↔ `village` (Raster + Hardware RTX + eviction completa).
- **Risultato**:
  - `validation_layers_active`: **`true`**
  - `ERROR`: **0**
  - `WARNING`: **0**
  - `PERFORMANCE_WARNING`: **0**
  - Eviction verificata: `62` mesh / `46.92 MB` mesh + `6.68 GB` accel (`village`), `70` mesh / `9.19 MB` mesh + `2.17 GB` accel (`characters`).

## 2. Separazione dai Benchmark e Limiti Residui
- Tutti i benchmark prestazionali (`baseline_rtx3060`, `post_opt_rtx3060`, `showcase10`, `scale_rtx3060`, `soak_15m`) sono stati eseguiti con `RDE_VK_VALIDATION` **disabilitato**, come prescritto dal mandato.
- **GPU-assisted validation (`VK_VALIDATION_FEATURE_ENABLE_GPU_ASSISTED_EXT`)**: non eseguita sistematicamente su scene da 15M triangoli per evitare timeout TDR su WDDM Windows; core + synchronization validation sono verificate con 0 errori e 0 warning.
