# MANDATO 43 — Integration Pending & Marco Collaboration Boundaries

**Branch:** `feature/mandato-43-advanced-light-transport`  
**Worktree:** `D:\RedDragonEngine-M42`  
**Base Commit (M42 Tip):** `e940c38`

---

## 1. Perimetro Rigorosamente Invariato (Marco's Gameplay & Creation Suite)

Nessuna modifica è stata apportata ai sistemi gameplay, audio, UI, scripting o progetti gioco:
- `crates/engine_ui/**` — Invariato (`0` diff)
- `crates/engine_audio/**` — Invariato (`0` diff)
- `crates/engine_scripting/**` — Invariato (`0` diff)
- `crates/engine_gameplay/**` — Invariato (`0` diff)
- `crates/engine_ai/**` — Invariato (`0` diff)
- `projects/MetallariVsTruzzi/**` — Invariato (`0` diff)
- Working directory principale `C:\Users\Marco\RedDragonEngine` (`main`) — Invariata
- Asset originali in `D:\materiale-per-engine` — Sola lettura, invariati

L'unico file toccato fuori da `engine_render` e `engine_cli/examples` è il pannello strettamente grafico e isolato `crates/engine_editor/src/dragon_graphics_studio.rs` (collegamento live non distruttivo dei controlli `Dynamic GI Bounce` e `Intel XeSS-SR Quality`).

---

## 2. Attività di Coordinamento Futuro Prima del Merge verso `main`

1. **Distribuzione Opzionale Runtime Esterno Intel XeSS (`libxess.dll`)**:
   - `engine_render::vulkan::xess_probe::XessProductionUpscaler` carica `libxess.dll` dinamicamente a runtime tramite `libloading` senza includere binari proprietari Intel nel repository Git.
   - Per abilitare XeSS nei pacchetti distribuiti occorre allegare `libxess.dll` (v2.0.2 / SDK v3.0.2) nel rispetto della licenza ufficiale Intel XeSS SDK (`LICENSE.txt`); in assenza della DLL il motore effettua automaticamente fallback trasparente a `DragonTemporal`.
2. **Acquisizione Ufficiale SDK Sviluppatore NVIDIA NGX (DLSS-SR / DLSS-RR) e NVIDIA NRD**:
   - I binding e i segnali GBuffer/motion/hit-distance sono predisposti (`24 B/px` 5-MRT, dilated high-res velocity `RG16F`, hit-distance SVGF), ma l'integrazione FFI reale di DLSS-SR, DLSS-RR e NRD richiede gli header/librerie ufficiali NVIDIA Developer + `NGX AppID` registrato.
3. **Allineamento con `DragonSettings` (`engine_gameplay`)**:
   - Quando `feature/mandato-43-advanced-light-transport` verrà integrato in `main`, il selettore upscaler di `DragonSettingsManager` potrà esporre direttamente `VulkanRenderer::enable_xess_production` / `disable_xess_production` tramite un adapter opzionale senza accoppiamento diretto tra crate.
4. **Certificazione Soak Test Esteso (>= 30 minuti)**:
   - Su richiesta esplicita dell'utente in questa sessione, il soak test prolungato da 30 minuti è stato omesso a favore della validazione immediata VVL e pubblicazione su GitHub del branch `feature/mandato-43-advanced-light-transport`; l'harness `RDE_SOAK_SECONDS=1805` in `dragon_graphics_production_showcase.rs` è pronto per l'esecuzione notturna prima del merge finale su `main`.

## MANDATO 44 (`feature/mandato-44-advanced-rtx-visual-fidelity`)
- **Gameplay Creation Suite / `main` Isolation:** Zero edits to `engine_ui`, `engine_audio`, `engine_scripting`, `engine_gameplay`, `engine_ai`, `MetallariVsTruzzi`, or original assets.
- **Modified Graphics Files Only:** `crates/engine_render/src/{scene_uniforms.wgsl, vulkan_renderer.rs, shaders.rs, reflections.rs}`, `crates/engine_render/src/vulkan/{render_frame.rs, rtx_production.rs, raster_resolve.wgsl}`, `crates/engine_cli/examples/dragon_graphics_production_showcase.rs`.
- **Merge Strategy:** Clean fast-forward / additive merge onto `main` when authorized; no conflicts with Marco's gameplay crates.

## MANDATO 45 (`feature/mandato-45-next-generation-rendering`)
- **Gameplay Creation Suite / `main` Isolation:** Zero edits to `engine_ui`, `engine_audio`, `engine_scripting`, `engine_gameplay`, `engine_ai`, `MetallariVsTruzzi`, or original assets.
- **Modified Graphics Files Only:** `crates/engine_render/src/{shaders.rs, vulkan_renderer.rs}`, `crates/engine_render/src/vulkan_helpers/mod.rs`, `crates/engine_render/src/vulkan/{clustered_lighting_pass.rs, raster_resolve.rs, raster_resolve.wgsl, render_frame.rs, scene_cache.rs}`, `crates/engine_cli/examples/dragon_graphics_production_showcase.rs`.
- **Merge Strategy:** Additive graphics-only evolution; ready for clean fast-forward merge onto `main` upon user authorization.

---

## MANDATO 46 — Ultimate Optical Rendering (`feature/mandato-46-ultimate-optical-rendering`)

- **Base cumulativa:** `cd0dcb7` (`feature/mandato-45-next-generation-rendering`) — **NON** ancora fuso su `main` (`6af34cf`).
- **Modifiche additive al solo comparto grafico (`engine_render` + `engine_cli/examples/dragon_graphics_production_showcase.rs`):**
  1. `crates/engine_render/src/vulkan/render_frame.rs`: `max_visible_lights = 1056` + Hi-Z hero-mesh guard (`world_radius > 1.25`).
  2. `crates/engine_render/src/vulkan/clustered_lighting_pass.rs`: Burley diffuse + Turquin GGX multi-scattering in `TILED_CLUSTERED_LIGHTING_WGSL`.
  3. `crates/engine_render/src/shaders.rs`: Dual-Paraboloid seam blending, Raster Cauchy RGB dispersion, sheer-translucent GI fast-path.
  4. `crates/engine_render/src/vulkan/rtx_production.rs`: RTX Hybrid 3-ray Cauchy RGB dispersion + Ray-Guided Fresnel Colored Caustics.
- **Zero conflitti con Gameplay Creation Suite:** nessun file toccato in `engine_ui`, `engine_audio`, `engine_scripting`, `engine_gameplay`, `engine_ai`, `MetallariVsTruzzi`.
- **Follow-up M47 consigliati prima/dopo il merge:**
  - Aggiungere toggle materiale/profilo per 3-ray Cauchy dispersion su grandi vetrate architettoniche in RTX Hybrid.
  - Installare MSVC C++ Build Tools + checkout NVIDIA NRD SDK per sbloccare denoising hardware RTX.


## M47 · checkpoint parziale
Il lavoro grafico isolato parte da 77d87de sul branch feature/mandato-47-unified-light-transport. Consultare MANDATO_47_HANDOFF.md e MANDATO_47_FINAL_TECHNOLOGY_MATRIX.md prima di integrare. Riesaminare insieme ABI SceneUniforms, layout shader, firma RenderGraph, nuovi campi delle metriche RTX e del pannello Studio. Nessun aggiornamento gameplay o modifica agli asset originali è richiesto. Evitare merge automatici.

---

## MANDATO 48 — Global Illumination, ReSTIR, Unified Light Transport & Physical Rendering (`main`)

- **Stato integrazione**: Allineato su `main` su esplicita direttiva utente, con zero modifiche a `engine_ui`, `engine_audio`, `engine_scripting`, `engine_gameplay`, `engine_ai`, `projects/MetallariVsTruzzi` e agli asset originali in `D:\materiale-per-engine`.
- **Sistemi consolidati e live su Vulkan 1.3 (RTX 3060)**:
  - **DragonGI**: DDGI con probe relocation, classificazione 6 stati, 3 livelli toroidal clipmap, multi-volume OBB, scheduler adattivo, Shared Radiance Cache 65.536 celle, light leaking ridotto da 20,5% a 0,0008%.
  - **ReSTIR DI**: 2-pass temporal/spatial reuse (`restir_di.wgsl`) con CSR `LightGrid` + Vose `AliasTable`, visibilità hardware `rayQuery`, composizione post-SVGF, proxy emissivi planari con offset sulla superficie esposta verso il ricevitore e filtro NEE anti double-count.
  - **Clustered Lighting Overflow**: budget adattivo per tile (`128..512`) + modalità `RDE_TILE_CAP=reference` zero-drop.
  - **DragonPathTracer & Confronti HDR**: AOV separati (`total`, `emission`, `direct`, `indirect`), `image_metrics::compare_hdr_linear`, White Furnace `<= +1,5%`, sweep 64–4.096 SPP.
  - **RTX Internal Scaling / TSR**: `PersistentRtxEngine` collegato a `render_scale < 0.995` tramite `render_production_rtx_tsr_reconstructed_frame` → `tsr_output_buffer()`.
  - **Dragon Graphics Studio**: pannello Trasporto luce collegato ai parametri Vulkan reali, preset e serializzazione.
- **Elementi opzionali / bloccati documentati**:
  - **NVIDIA NRD**: `BLOCKED` (SDK locale e C++ Build Tools non presenti; fallback attivo su SVGF nativo).
  - **ReSTIR GI**: `CPU_REFERENCE_ONLY` / sperimentale (non sostituito al percorso DragonGI stabile).
  - **Intel XeSS 2.0**: caricamento dinamico opzionale di `libxess.dll` (fallback automatico a `DragonTemporal` / TSR).
- **Documenti di riferimento**: [MANDATO_48_HANDOFF.md](MANDATO_48_HANDOFF.md), [MANDATO_48_FEATURE_MATRIX.md](MANDATO_48_FEATURE_MATRIX.md), [MANDATO_48_VALIDATION.md](MANDATO_48_VALIDATION.md).
