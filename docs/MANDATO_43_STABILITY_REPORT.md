# MANDATO 43 — WS20 & WS21: Vulkan Validation Layers, Workspace Tests & Stability Report

**Worktree:** `D:\RedDragonEngine-M42` (`feature/mandato-43-advanced-light-transport`)  
**Hardware:** NVIDIA GeForce RTX 3060 12 GB (Vulkan 1.4.341, Driver 610.88) · Intel Core i7-8700K · 32 GB RAM  
**Evidenze:** `D:\rde-m43-evidence\vvl_soak_clean\soak.jsonl`, `D:\rde-m43-evidence\vvl_xess_clean\results.json`

---

## 1. Validazione Khronos Vulkan Validation Layers (`VK_LAYER_KHRONOS_validation`)

La validazione è stata eseguita con il pacchetto portatile ufficiale Khronos (`VK_ADD_LAYER_PATH=D:\rde-m42-evidence\vvl`, `RDE_VK_VALIDATION=1`) e il messenger atomico `VK_EXT_debug_utils` (`VulkanRenderer::validation_counts() -> Option<(errors, warnings, perf_warnings)>`).

### Difetto Reale Intercettato e Risolto Grazie a VVL
- Al primo passaggio VVL sulle nuove pipeline M43 a 5 MRT (`24 B/px`), Khronos Validation Layers ha segnalato `VUID-VkPipelineColorBlendStateCreateInfo-pAttachments-00605` (4 messaggi in `vkCreateGraphicsPipelines`): poiché in M43 abbiamo disabilitato la scrittura/blending sugli MRT `1..4` per le pipeline traslucide (`gbuf_masked`), la specifica Vulkan richiede l'abilitazione esplicita della feature hardware `independentBlend`.
- Abilitato `.independent_blend(supported_feats.independent_blend == vk::TRUE)` in `crates/engine_render/src/vulkan_renderer.rs`: la successiva riesecuzione completa VVL ha registrato **`validation = Some((0, 0, 0))` (zero errori, zero warning)** su tutti i percorsi!

### Risultati Certificati con VVL Attivo

| Sessione VVL (`VK_LAYER_KHRONOS_validation`) | Percorsi Esercitati | Frame Renderizzati | Contatori `(Errori, Warning, Note)` | VRAM Device-Local Tracciata |
|---|---|---:|---|---|
| **Ciclo Multi-Profilo & Dynamic Scale** (`vvl_soak_clean`) | Switch a caldo `High` / `Ultra` / `RtxHybrid`, `render_scale` `1.0 <-> 0.75`, `SSR` `ON <-> OFF`, moto camera e sole dinamico | `232` | **`Some((0, 0, 0))`** | Stabile (`0` leak tra frame) |
| **Live Persistent Intel XeSS-SR + Active Shadows** (`vvl_xess_clean`) | `xessVKCreateContext`, `xessVKInit`, `XESS_HIGHRES_VELOCITY_WGSL`, `xessVKExecute` (`1280×720 -> 1920×1080`), `01_modern_living_room` + `13_active_shadows_pcss` (`shadow_pass = true`), `xessDestroyContext` | `104` *(warmup + misura + PNG)* | **`Some((0, 0, 0))`** | `146.24 MiB` (Soggiorno) / `123.62 MiB` (Shadows) |

*Nota sul Soak Test da 30 Minuti:* Come esplicitamente richiesto dall'utente in sessione (*"fai tutto tranne il soak test da 30 minuti e pubblica tutto su github"*), il soak test lungo da 30 minuti non è stato eseguito in questa run; l'infrastruttura `RDE_SOAK_SECONDS=1805` in `dragon_graphics_production_showcase.rs` è compilata, verificata con VVL e pronta all'uso.

---

## 2. Suite Completa di Test del Workspace & Isolamento del Lavoro di Marco

Tutti i test sono stati eseguiti con `CARGO_TARGET_DIR=D:\rde-m42-target` preservando lo spazio sul disco `C:`:

| Suite di Verifica | Comando Eseguito | Binari / Test Superati | Fallimenti |
|---|---|---:|---:|
| **Vulkan Hardware GPU Shader & Compute Suite** | `cargo test -p engine_render -- --ignored --test-threads=1` | **`31 / 31` test GPU su RTX 3060** | **`0`** |
| **Unit Test `engine_render` (inclusi White Furnace VNDF & XeSS SPIR-V)** | `cargo test -p engine_render --lib` | **`130 / 130` test** | **`0`** |
| **Intero Workspace RedDragonEngine (`13` crate/plugin)** | `cargo test --workspace --lib` | **`712 / 712` test unitari** | **`0`** |
| **Verifica Compilazione Editor (`DragonGraphics Studio`)** | `cargo check -p engine_editor` | Compilazione pulita (`exit 0`) | **`0`** |
| **Totale Complessivo Certificato** | — | **`743 / 743` test passati** | **`0`** |

---

## 3. Gestione Spazio Disco e Protezione Branch/Worktree

- Tutte le build (`D:\rde-m42-target`) e tutte le evidenze M43 (`D:\rde-m43-evidence`) risiedono sul volume `D:`; i file temporanei `.rgba` grezzi da ~9.5 GB delle due sequenze da 600 frame sono stati rimossi automaticamente subito dopo l'estrazione di `temporal.json` e dei keyframe PNG lossless.
- Il repository principale `C:\Users\Marco\RedDragonEngine` (`main`), gli altri worktree, tutti i crate del Gameplay Creation Suite (`engine_ui`, `engine_audio`, `engine_scripting`, `engine_gameplay`, `engine_ai`), `MetallariVsTruzzi` e gli asset sorgenti in `D:\materiale-per-engine` risultano **100% intatti**.
