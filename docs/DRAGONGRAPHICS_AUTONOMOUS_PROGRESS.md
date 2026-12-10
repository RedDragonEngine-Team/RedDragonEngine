# DragonGraphics Autonomous: registro di avanzamento

Il registro distingue il codice implementato dalle verifiche in runtime. Una milestone parziale resta aperta: le evidenze disponibili non attestano qualità AAA né equivalenza tra Raster e RTX.

| Milestone | Nome | Stato | Riferimento |
|---|---|---|---|
| 22.02 | DragonMaterials Ultimate | `PARTIAL_IMPLEMENTATION` | `e6777be`, su baseline `630516b` che include già `5cabfcc`. [Report 22.02](MANDATO_22_02_DRAGONMATERIALS_ULTIMATE.md) |
| 22.03 | DragonAtmosphere Ultimate | `PARTIAL_IMPLEMENTATION` | `9dd14c6` su `e6777be`. [Report 22.03](MANDATO_22_03_DRAGONATMOSPHERE.md) |
| 22.04 | DragonDenoise Ultimate | `NOT_STARTED` | §§10–18 |
| 22.05 | DragonGeometry Ultimate | `NOT_STARTED` | §§19–29 |
| 22.06 | DragonVegetation Ultimate | `NOT_STARTED` | §§30–39 |
| 22.07 | DragonCharacter Ultimate | `NOT_STARTED` | §§40–49 |
| 22.08 | DragonVehicle Ultimate | `NOT_STARTED` | §§50–57 |
| 22.09 | DragonHybrid Ultimate | `NOT_STARTED` | §§58–69 |
| 22.10 | DragonTemporal Ultimate | `NOT_STARTED` | §§70–79 |
| 22.11 | DragonWorld Ultimate | `NOT_STARTED` | §§80–92 |
| 22.12 | DragonFX Visual Integration | `NOT_STARTED` | §§93–100 |
| 22.13 | DragonPerformance Ultimate | `NOT_STARTED` | §§101–113 |
| 22.14 | DragonGraphics Final Validation | `NOT_STARTED` | §§114–128 |

## Ultima tranche: 22.03 §§7, 9

- **Codice:** `volumetric.rs`, `atmosphere_fog.wgsl` e `shaders.rs` integrano l'estinzione sul raggio Raster effettivo. `shader_vulkan_tests.rs` riusa lo stesso dispatch numerico per GGX e nebbia; `examples/dragon_graphics_ultimate/src/main.rs` aggiunge la fixture GPU.
- **Evidenze:** [misure e catture Raster](benchmarks/mandato22_03/fog_metrics.json), [confronto numerico Vulkan](MANDATO_22_03_DRAGONATMOSPHERE.md#evidenze-e-limiti). Non sono benchmark prestazionali.
- **Verifiche:** build/test Release workspace e check senza feature di default passati; due dispatch numerici e la fixture Raster passati su RTX 3060. `validate-render` e `validate-projects` (7 fixture indipendenti, non i giochi reali) passati nella tranche 22.02.
- **Decisione:** conservare profili, cap distanza e floor Raster; non cambiare implicitamente i preset RTX o introdurre una seconda pipeline.
- **Condizioni aperte:** LUT atmosferiche fisiche, cielo coerente con GI e riflessi, nuvole volumetriche, feed meteo e materiali, controlli, comparazioni gameplay, Vulkan Validation Layers non enumerati e nessuna prova su GPU AMD/Intel. Sul 22.02 restano aperti parità materiale visiva, residenza GPU e layering/wetness: il meteo non deve introdurre una seconda implementazione dei materiali.

## Punto di ripresa

1. **Prima la nebbia RTX production.** In [`rtx_production.rs`](../crates/engine_render/src/vulkan/rtx_production.rs), il pass primario produce già `gbuf_curr` (normale e distanza) e `pos_id_curr` (posizione e ID). `cs_prod_resolve` oggi legge HDR, albedo e parametri, ma non i buffer dell'hit e non riceve `fog_density`. Collegare i dati primari e la densità al resolve, riusare `atmosphere_fog.wgsl` e comporre la nebbia in HDR prima di esposizione, bloom e tone mapping. Definire esplicitamente il caso senza hit.
2. **Mantenere opt-in la nebbia RTX.** Lasciare invariato il default finché non sono verificati progetti e preset legacy, inclusi quelli con densità preesistente. Con l'opzione disattivata, verificare che l'immagine RTX resti invariata. Non cambiare il fallback Raster né il percorso ray query legacy per introdurre questa integrazione.
3. **Estendere lo showcase controllato `--mandato22-03-fog`.** Ripetere off/on e debug per backend a parità di scena, camera, risoluzione effettiva, luce ed esposizione. Aggiungere segmenti in pendenza, attraversamenti del piano `y = 0` e casi al limite dei 140 m; separare l'esito numerico dello shader dalle catture. Non usare lo smoke test Raster attuale come prova di accuratezza dell'integrale o di equivalenza tra backend.

Primo comando dopo il prossimo intervento: `cargo test -p engine_render --release --locked --lib test_production_rtx_device_local_shaders_compile_spirv`. Poi `cargo run -p dragon_graphics_ultimate --release --locked -- --mandato22-03-fog` per ripetere la fixture sul renderer effettivo.
