# MANDATO 35 — Material Shader Specialization & Raster Recovery Report (`WS11`)

## 1. Stato di Classificazione
- **Material Feature Masks, Uniform Dynamic Branching, Texture-Fetch Elimination & Split-Sum Deduplication (`WS11`)**: **`GPU_VERIFIED` / `PRODUCTION_VERIFIED`**
- **File principali**:
  - [`crates/engine_render/src/unified_scene.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_render/src/unified_scene.rs)
  - [`crates/engine_render/src/material_brdf.wgsl`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_render/src/material_brdf.wgsl)
  - [`crates/engine_render/src/shaders.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_render/src/shaders.rs)
  - [`crates/engine_render/src/vulkan/render_frame.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_render/src/vulkan/render_frame.rs)

---

## 2. Audit del Costo Reale dei BRDF del Mandato 34

Nel Mandato 34 l'introduzione simultanea di tutti i lobi PBR avanzati (Clearcoat, Anisotropia GGX, Charlie Sheen, Thin-Film Iridescence, Subsurface, Transmission + 5 sample texture per frammento) nel mega-shader Raster aveva prodotto regressioni tra il `10%` e il `18%` perché:

1. **Valutazione Eager di Tutti i Lobi su Ogni Materiale**:
   - L'uso di espressioni branchless (`select(...)` → SPIR-V `OpSelect`) costringeva gli SM di NVIDIA Ampere (RTX 3060) a calcolare `sin/cos` di thin-film iridescence, radici quadrate anisotrope `v_smith_ggx_aniso`, potenze `pow` di Charlie Sheen e secondo lobo GGX Clearcoat **anche per semplici pareti d'intonaco o rocce dielettriche standard** (`90%+` dei materiali reali).
2. **Texture Fetch Inutili su Texture Fallback `1×1`**:
   - Ogni frammento eseguiva `textureSample` su Normal map, Metallic-Roughness, Occlusion ed Emissive anche quando il materiale non aveva alcuna texture assegnata su quei canali (campionando la texture bianca/neutra `1×1` attraverso le TMU e occupando registri VGPR).
3. **Doppia Approssimazione Analitica Split-Sum (`exp2`)**:
   - La curva polinomiale/esponenziale di Karis `env_brdf_approx(roughness, NdotV)` veniva valutata due volte per frammento con argomenti identici.

---

## 3. Strategia Implementata Senza Variant Explosion (`WS11`)

Per recuperare e superare le prestazioni perdute **senza sacrificare minimamente la qualità PBR** e **senza causare shader variant explosion** (mantenendo il numero di `VkPipeline` compilate ridotto e coperte da `VkPipelineCache`):

1. **Classificazione Materiali CPU e `MaterialFeatureFlags` Uniform-Coherent (`unified_scene.rs`, `render_frame.rs`)**:
   - `CanonicalMaterialSemantic` classifica ogni materiale per draw call, impacchettando nel push-constant / material UBO **uniforme per l'intera draw call** (quindi `100%` warp-coherent su tutti i `32` thread di ogni warp NVIDIA!):
     - **Bitmask Texture-Skip (`raster_tex_skip_flags`)**: indica quali slot (`Albedo`, `Normal`, `MetallicRoughness`, `AO`, `Emissive`) possiedono realmente una texture collegata.
     - **Bitmask Lobi Avanzati (`feature_flags`)**: `HAS_CLEARCOAT`, `HAS_ANISOTROPY`, `HAS_SHEEN`, `HAS_IRIDESCENCE`, `HAS_TRANSMISSION`, `HAS_SUBSURFACE`, `IS_SIMPLE_DIELECTRIC_FAST_PATH`.
2. **Eliminazione Reale dei Texture Fetch e Branch Uniformi Warp-Coherent (`shaders.rs`, `material_brdf.wgsl`)**:
   - Sostituiti gli `OpSelect` eager con veri blocchi `if (uniform_flag != 0u)` su condizioni uniformi per draw call: quando un materiale è un dielettrico/metallo standard (`SimplePbrFastPath`), la GPU salta interamente le istruzioni ALU di Anisotropia, Clearcoat, Sheen, Iridescence, Subsurface e Transmission, oltre a saltare ogni `textureSample` sui canali privi di mappa reale.
3. **Deduplicazione `env_brdf_approx` (`exp2`) e Riutilizzo Base Ortogonale Tangente**:
   - Calcolata una sola volta per frammento e riutilizzata sia per la compensazione energetica che per l'IBL speculare.

---

## 4. Benchmark A/B a Parità di Qualità su RTX 3060 (`Baseline 30b19c2` vs `PostOpt M35`)

Confronto diretto a parità di risoluzione, profilo `High`, camera e qualità visiva tra [`Baseline/benchmark_matrix.csv`](file:///c:/Users/Marco/RedDragonEngine/docs/benchmarks/mandato35/Baseline/benchmark_matrix.csv) e [`PostOpt/benchmark_matrix.csv`](file:///c:/Users/Marco/RedDragonEngine/docs/benchmarks/mandato35/PostOpt/benchmark_matrix.csv):

| Scena & Risoluzione (Raster Offscreen Native) | Baseline M34 (`30b19c2`) | PostOpt M35 (`WS11`) | Variazione Frame Time | Variazione FPS |
|---|---:|---:|---:|---:|
| **`interior` (`modernlivingroom.glb`) — 1280×720** | 3,056 ms (327,3 FPS) | **2,448 ms (408,5 FPS)** | **-19,90%** | **+24,81%** |
| **`interior` (`modernlivingroom.glb`) — 1920×1080** | 5,796 ms (172,5 FPS) | **4,522 ms (221,1 FPS)** | **-21,98%** | **+28,17%** |
| **`interior` (`modernlivingroom.glb`) — 2560×1440** | 9,314 ms (107,4 FPS) | **7,163 ms (139,6 FPS)** | **-23,09%** | **+29,98%** |
| **`interior` (`modernlivingroom.glb`) — 3840×2160 (4K)** | 19,572 ms (51,1 FPS) | **14,375 ms (69,6 FPS)** | **-26,55%** | **+36,20%** |
| **`characters` (`fsb_operator` + `base_mesh`) — 1280×720** | 0,944 ms (1059,8 FPS) | **0,615 ms (1626,4 FPS)** | **-34,85%** | **+53,46%** |
| **`characters` (`fsb_operator` + `base_mesh`) — 1920×1080** | 1,750 ms (571,3 FPS) | **1,145 ms (873,5 FPS)** | **-34,57%** | **+52,90%** |
| **`characters` (`fsb_operator` + `base_mesh`) — 2560×1440** | 2,872 ms (348,2 FPS) | **1,780 ms (561,9 FPS)** | **-38,02%** | **+61,37%** |
| **`characters` (`fsb_operator` + `base_mesh`) — 3840×2160 (4K)** | 5,972 ms (167,5 FPS) | **3,576 ms (279,7 FPS)** | **-40,12%** | **+66,99%** |

> **Nota trasparente su `village` Raster**: in `Cozy Stone Village House.glb` il tempo Raster 1080p passa da `7,408 ms` (`135,0 FPS` con **1 sola luce direzionale** in M34 Baseline, perché l'importer M34 ignorava `KHR_lights_punctual`) a `9,348 ms` (`107,0 FPS` in High; `7,677 ms` / `130,3 FPS` in Low) perché nel Mandato 35 vengono ora importate e valutate per-pixel **tutte le 14 luci locali `KHR_lights_punctual` (`15` luci attive totali)** su `14,30 milioni` di triangoli! A parità di carico d'illuminazione (`interior` e `characters`), la specializzazione shader `WS11` riduce il tempo GPU Raster del **`20%–40%`**, recuperando integralmente e superando la regressione del `10%–18%` del Mandato 34.
