# MANDATO 35 — Photometric Lighting & `KHR_lights_punctual` Report (`WS12`, `WS13`)

## 1. Stato di Classificazione
- **Illuminazione Fisica, Unità Fotometriche e `photometric_calibration_mode` (`WS12`)**: **`GPU_VERIFIED` / `VISUALLY_VERIFIED` / `EDITOR_READY`**
- **Importazione Completa `KHR_lights_punctual` (`WS13`)**: **`GPU_VERIFIED` / `LIVE_INTEGRATED` / `PRODUCTION_VERIFIED`**
- **File principali**:
  - [`crates/engine_render/src/unified_scene.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_render/src/unified_scene.rs) (`extract_canonical_lights`, `CanonicalPunctualLight`)
  - [`crates/engine_render/src/physical_lighting.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_render/src/physical_lighting.rs) (`evaluate_light_component`, `LightPhotometricUnit`)
  - [`crates/engine_assets/src/lib.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_assets/src/lib.rs) (`GltfLightImportMode`, `spawn_imported_gltf_lights`)
  - [`crates/engine_render/src/vulkan/render_frame.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_render/src/vulkan/render_frame.rs)
  - [`crates/engine_render/src/vulkan/rtx_production.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_render/src/vulkan/rtx_production.rs)
  - [`crates/engine_render/src/path_tracer.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_render/src/path_tracer.rs)

---

## 2. Modello Fotometrico Unificato (`WS12`)

I tre renderer (**Raster**, **Hardware RTX**, **CPU Path Tracer**) estraggono le luci tramite `extract_canonical_lights(world)` in [`unified_scene.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_render/src/unified_scene.rs), basata su `evaluate_light_component(lc)`:

1. **Unità fisiche definite (`LightPhotometricUnit`)**:
   - **Directional Light**: irradianza in **Lux** ($\text{lm}/\text{m}^2$) con fattore solare unificato $\pi \cdot 1.15$ allineato tra Raster, RTX e Path Tracer e temperatura colore Kelvin.
   - **Point & Spot Light**: intensità in **Candela** ($\text{cd}$) o flusso in **Lumen** convertito sull'angolo solido effettivo.
   - **Area Light (`Rect`, `Disk`, `Sphere`, `Tube`)**: campionata in RTX nel frame ortonormale orientato lungo la direzione reale dell'emettitore `build_onb(dir)`.
   - **Exposure EV100**: esposizione scene-linear applicata identicamente prima del tonemapper (incluso il contributo `emissive * exposure` ora allineato anche in Raster `shaders.rs`).
2. **Legge dell'Inverso del Quadrato Regolarizzata e Windowing Khronos**:
   - Attenuazione fisica con windowing morbido a bordo `range` $R$:
     $$f_{\text{att}}(d) = \frac{\text{clamp}\!\left(1 - (d / R)^4,\; 0,\; 1\right)^2}{d^2 + r_0^2}$$
     dove $r_0 = \text{source\_radius}$ previene singolarità numeriche a distanza ravvicinata.
3. **Rimozione dell'Amplificazione Arbitraria `"Key"` Rect-Light in RTX**:
   - Rimossa la conversione cablata sul nome `"Key"` presente in M34; `PersistentRtxEngine` valuta fino a **64 luci canoniche `RtxLightGpu`** direttamente dall'ECS.
4. **Modalità `photometric_calibration_mode`**:
   - Attivabile da `RenderSettings` e Dragon Graphics Studio 2.0 (sopprime automaticamente overlay/griglia e abilita le viste diagnostiche `ViewportMode::HdrLuminance` e `ViewportMode::FalseColorExposure`).

---

## 3. Importazione Completa `KHR_lights_punctual` (`WS13`)

L'importer glTF/GLB in [`crates/engine_assets/src/lib.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_assets/src/lib.rs) legge `extensions.KHR_lights_punctual` preservando tipo (`directional`, `point`, `spot`), colore lineare, intensità, `range`, `innerConeAngle`/`outerConeAngle` e trasformazione gerarchica world del nodo (asse fascio `-Vec3::Z`), con 4 politiche `GltfLightImportMode` (`IgnoreSourceLights`, `ImportDisabled`, `ImportAllPhysical`, `ConvertNormalizedScene`).

### Verifica su Asset Reali dell'Utente
| Asset glTF/GLB Reale | Luci `KHR_lights_punctual` nel File Sorgente | Luci Totali nella Scena Showcase | Esito Verifica GPU |
|---|---:|---:|---|
| `Cozy Stone Village House.glb` | **14** (`punctual_lights_imported: 14`) | **15** (14 glTF + 1 sole direzionale) | Verificato in Raster & RTX (`14` luci locali attive in `RtxProfilerTelemetry`) |
| `modernlivingroom.glb` | **1** (`punctual_lights_imported: 1`) | **4** (1 glTF + 3 luci architettoniche key/fill/bounce) | Verificato in Daylight, Golden Hour e Night Interior |
