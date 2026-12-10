# Mandato 22.02: DragonMaterials Ultimate

## Stato e perimetro

**Audit iniziale. M1 parziale, non chiusa.** Base `main` a `630516b`, che include `5cabfcc` (DragonLighting Ultimate). Gli interventi M1 non appartengono alla baseline. Nessun nuovo asset, nessuna modifica alle licenze; `Saved/DragonVault/`, non tracciata, resta fuori dalla consegna e non viene toccata.

L'audit distingue codice letto, prove di questo turno e prove storiche. La [Parte VII del Mandato 21](MANDATO_21_PART7_NEXTGEN_MATERIALS_GEOMETRY.md) e [DragonLighting Ultimate](MANDATO_22_01_FINAL_DRAGONLIGHTING_ULTIMATE.md) descrivono le fondazioni, non la chiusura del 22.02. Le catture GPU già presenti ([Parte VI](benchmarks/mandato21_part6/rtx3060_part6_aaa_quality_benchmark.json), [Parte VII / Palermo](benchmarks/mandato21_part7/rtx3060_part6_aaa_quality_benchmark.json), [22.01 finale](benchmarks/mandato22_01_final/rtx3060_mandato22_01_final_benchmark.json)) sono una baseline storica. Non esiste ancora una prova accoppiata prima/dopo sulla stessa scena per M1; anche il confronto storico Raster/RTX di Palermo usa risoluzioni diverse.

## M1: interventi e prove

- **GGX:** [`d_ggx`](../crates/engine_render/src/material_brdf.wgsl) usa `r = clamp(roughness, 0.045, 1.0)`, `alpha = r²`, `NH = clamp(N·H, 0, 1)` e `D = alpha² / (pi * [(1 - NH²) + alpha² * NH²]²)`. Il floor è sulla roughness, non sul denominatore: non tronca il picco a `NH = 1`. Il WGSL condiviso è incluso in [Raster](../crates/engine_render/src/shaders.rs), [RTX production](../crates/engine_render/src/vulkan/rtx_production.rs) e [RTX ray query legacy](../crates/engine_render/src/vulkan/rtx_pipeline.rs). Questo non uniforma i clamp a monte, il campionamento dei raggi o l'intera BRDF.
- **Normali Raster:** `vs_main` usa i cofattori della matrice lineare con il segno del determinante per ottenere la direzione dell'inversa trasposta, anche con scala non uniforme o specchiata. Vale anche per le istanze GPU, dopo la selezione di `model_mat`. Il ramo Niagara conserva l'attributo normale originale, usato per modalità, variante e fase.
- **Invalidazione RTX production:** `PersistentRtxEngine::compute_scene_signature` separa i quattro slot opzionali (albedo, normal, metallic/roughness, emissive): codifica assenza o lunghezza più uno, poi i byte del percorso. `scene_signature_distinguishes_texture_slots_and_presence` copre spostamento tra slot, assenza contro stringa vuota e confini tra percorsi. Non è un hash dei contenuti del file né una prova di hot reload.
- **Test unitari `engine_render` in Release:** **64 passati, 0 falliti, 1 ignorato**. Il test ignorato per default, [`shared_d_ggx_on_vulkan`](../crates/engine_render/src/shader_vulkan_tests.rs), è stato eseguito separatamente con successo su **Vulkan, NVIDIA RTX 3060**: 8 picchi a `NH = 1`, errore relativo massimo `1.846e-7`; integrali proiettati (atteso `1`) di `1.00083211`, `0.99999968`, `0.99999993` per `r = 0`, `0.25`, `1` rispettivamente. Il dispatch compute verifica numericamente `D`, non shading completo, resa in scena o tempi di frame. [Scheda GGX Vulkan](benchmarks/mandato22_02/ggx_vulkan.md).
- **Copertura hardware:** AMD e Intel non testati. Il loader Vulkan non ha trovato `VK_LAYER_KHRONOS_validation`; il successo del test non attesta una corsa con il layer attivo.

- **Fixture cutout superata:** `dragon_graphics_ultimate --mandato21-alpha-cutout` eseguita da una directory temporanea fuori repository per preservare gli artefatti storici. Catture RTX production a `1280x720` e Raster a `1440x860`; la sonda base color glTF ha osservato RGB `(155, 18, 12)` contro il riferimento analitico `(154.548, 18.046, 11.589)`. Il risultato verifica la fixture, non la parità visiva Raster/RTX. [Scheda di evidenza cutout](benchmarks/mandato22_02/cutout_regression.md).

Per ripetere i test di `engine_render` dalla root:

```powershell
cargo test -p engine_render --release --locked --lib
cargo test -p engine_render --release --locked --lib shared_d_ggx_on_vulkan -- --ignored --nocapture
```

## Audit tecnico

### Parità shader e materiali

| Area | Evidenza nel codice | Gap / prova da fare |
|---|---|---|
| UV, TBN, mip | [`mesh.rs`](../crates/engine_core/src/mesh.rs) ha uno stream UV e nessuna tangente esplicita. Raster usa `in.uv`, derivati schermo per TBN e LOD implicito. RTX production interpola UV/colori con le baricentriche, ricostruisce TBN dalla geometria e dalle UV (segno della bitangente, fallback per degeneri) e stima il mip dal footprint del raggio. | Fixture con checker e normal map direzionale su UV specchiate, cuciture e UV degeneri, scale negative/non uniformi, draw normali e istanziati. Confrontare primary, secondary e ombre; nessuna equivalenza implicita del mip. |
| Speculare e riflessi rough | `d_ggx` ora comune; Raster ha roughness materiale con floor `0.06`, specular AA e IBL/approssimazioni; `sample_rt_material` usa floor `0.03`, mentre RTX production decide se lanciare raggi anche per soglia roughness/metallic e ha sampling e denoise propri. | Sweep metallo/dielettrico da quasi specchio a rough, con luce e HDRI fisse. Separare lobo diretto, IBL, raggi rough, rumore e stabilità temporale. |
| Shading legacy | `shaders.rs` conserva split A/B legacy e rami di illuminazione legacy; [`rtx_pipeline.rs`](../crates/engine_render/src/vulkan/rtx_pipeline.rs) carica fattori del materiale, non il payload texture/UV di `rtx_production.rs`. Il lobo ClearCoat condiviso non dimostra parità dei modelli; il payload production usa un flag coat, non un dispatch generale per ogni `MaterialShadingModel`. | Tenere distinti legacy, Raster fisico e RTX production nei risultati. Verificare progetti vecchi e i default dei campi serializzati prima di cambiare fallback o ridurre i percorsi. |
| Alpha e colore | [`material_alpha.wgsl`](../crates/engine_render/src/material_alpha.wgsl) condivide il prodotto opacità × alpha vertice × alpha texture. Raster applica cutoff a `Masked` in colore e ombre; RTX production filtra i candidati masked nella ray query. [`texture_coverage.rs`](../crates/engine_render/src/texture_coverage.rs) costruisce mip per conservare la copertura. Gli helper BRDF distinguono fattori lineari glTF e legacy. | Il [report cutout del Mandato 21](benchmarks/mandato21_alpha_cutout/alpha_cutout_visibility_report.json) resta storico; la nuova esecuzione ha superato la fixture (colore, istanze e ombre Raster, visibilità RTX). Restano da provare due facce e distanza; `Translucent`/glTF `BLEND` non equivale al cutout e non ha prova end-to-end RTX. |

### Import e compatibilità asset

- [`import_gltf_with_texture_dir`](../crates/engine_assets/src/lib.rs) importa glTF/GLB con quattro mappe, fattori colore lineari, alpha mode/cutoff e `double_sided`. Il primo slot presente sceglie l'unico set UV del materiale: può essere `TEXCOORD_1`, ma gli slot con set diverso vengono saltati con warning; un set non zero mancante sulla primitiva viene segnalato, con UV di fallback a zero. Non si vede applicazione di `KHR_texture_transform`, tangenti importate, `normalTexture.scale` o mappa occlusion in questo percorso. Le euristiche per nome (skin, hair, fabric, ecc.) alterano alcuni fattori metallic/roughness: serve un test di fedeltà e una modalità di compatibilità esplicita prima di cambiarle.
- [`gltf_images.rs`](../crates/engine_assets/src/gltf_images.rs) gestisce estrazione immagini e wrap U/V, min/mag e filtro mip per slot. [`material_sampler.rs`](../crates/engine_render/src/vulkan/material_sampler.rs) traduce gli stati in Vulkan. Raster riusa i sampler anche per l'albedo masked; RTX production ha una palette di 16 stati incluso il default, con fallback diagnosticato. Verificare nearest/linear, repeat/mirror/clamp, overflow e vecchi materiali senza sampler; non supporre default identici tra backend.
- [`project_io.rs`](../crates/engine_editor/src/app/project_io.rs) richiama la copia glTF con dipendenze; [`texture_path.rs`](../crates/engine_assets/src/texture_path.rs) risolve i path. [`interchange.rs`](../crates/engine_assets/src/interchange.rs) riporta slot non risolti e texture mancanti. [`obj_loader.rs`](../crates/engine_assets/src/obj_loader.rs) usa MTL con conversione distinta; [`fbx_stl_loader.rs`](../crates/engine_assets/src/fbx_stl_loader.rs) ha percorsi che restituiscono mesh senza materiali. Non estendere le garanzie glTF a OBJ/FBX/STL. Restano da provare spostamento progetto, dipendenze mancanti e reimport sui formati supportati.
- L'import di texture singole nell'editor passa ancora dal loader legacy `load_material_texture` se c'è un materiale di destinazione, altrimenti da `load_pbr_albedo_texture`. L'import riuscito non dimostra il binding PBR per slot in entrambi i backend.

### Cache, pool e residenza

- Raster: [`textures.rs`](../crates/engine_render/src/vulkan/textures.rs) prepara batch PBR, riusa immagini per percorso/slot/cutoff, mantiene una cache di sampler per stato e alloca descriptor dal pool di scena (massimo **512 set** in [`vulkan_renderer.rs`](../crates/engine_render/src/vulkan_renderer.rs)); ha DDC `.etex`, percorsi BCn/RGBA8 e ritiro differito delle texture gestite. [`scene_cache.rs`](../crates/engine_render/src/vulkan/scene_cache.rs) assegna ID numerici stabili a mesh/materiali e conserva draw/batch: non è un pool di immagini condiviso.
- RTX production: `ensure_persistent_accel` riusa la scena via firma, mantiene una propria cache di immagini, rimuove quelle non più referenziate e aggiorna la tabella descriptor (**127 slot texture utilizzabili** su 128, indice 0 riservato al fallback); espone byte texture/device-local e diagnostica di overflow. Ci sono rami di rebuild con `device_wait_idle`. Raster e RTX possono allocare/uploadare separatamente la stessa sorgente; il fix di firma non elimina duplicazione, stalli o aliasing in-place.
- [`resource_manager.rs`](../crates/engine_render/src/vulkan/resource_manager.rs) traccia allocazioni e carica mip completi; [`virtual_texture.rs`](../crates/engine_render/src/virtual_texture.rs) contiene un cache manager di tile con budget/LRU, ma non è prova di feedback o streaming attivo nei percorsi PBR. Misurare cold/warm cache, occupazione e riciclo dei pool, residenza per mip e picchi VRAM durante import, reimport, cambio progetto e passaggio Raster/RTX; separare DDC a disco, risorse CPU e GPU.

### Graph, DragonVault e persistenza

- [`material.rs`](../crates/engine_core/src/material.rs) definisce `Material`, `MaterialSerde`, `MaterialGraph` e `evaluate_into_material`: il graph viene valutato verso valori del materiale e può sincronizzare il path albedo da un `TextureSample` collegato direttamente. Il [Material Editor](../crates/engine_editor/src/material_editor/mod.rs) ha canvas, proprietà, anteprima e salvataggio JSON; non è prova di compilazione di graph arbitrari, calcolo per pixel o anteprima identica al runtime. [`material_library.rs`](../crates/engine_core/src/material_library.rs) offre istanze/override e layer valutabili; [`surface_material.rs`](../crates/engine_core/src/surface_material.rs) definisce anche `UnifiedMaterialAsset` con proprietà fisiche/acustiche. Non è dimostrato che questi modelli convergano su un unico asset runtime.
- DragonVault registra `.mat.json` come PBR Material in [`dragonvault.rs`](../crates/engine_assets/src/dragonvault.rs). Le azioni del [pannello](../crates/engine_editor/src/app/panels/dragonvault_panel.rs) operano solo sui metadati: `Add to Scene` crea un'entità con tag, senza assegnare il materiale; `Create Variant` aggiunge una voce derivata al catalogo, senza creare un nuovo materiale. La [CLI](../crates/engine_cli/src/vault_cmd.rs) espone indicizzazione/validazione e chiusura delle dipendenze; il [manuale](DRAGONVAULT_USER_GUIDE.md) descrive il flusso. Restano da dimostrare anteprima, assegnazione a mesh, variante persistente e riapertura nel runtime dopo packaging. Fonti e licenze: [inventario terze parti](THIRD_PARTY_ASSETS.md) e [`pbr_material_library.rs`](../crates/engine_render/src/pbr_material_library.rs); nessuna nuova attestazione di provenienza.
- [`ProjectManifest`](../crates/engine_core/src/project.rs) distingue `Content` e `Saved`; `project_io.rs` serializza la scena e scrive i materiali in `Saved/materials/<nome>.mat.json`, ricreando la cartella. In riapertura rilegge quella cartella e, se un path texture manca, prova `Content/Textures/<nomefile>`. Il pulsante Save del Material Editor usa invece `materials/<nome>.mat.json` come percorso relativo; il [dialog di creazione asset](../crates/engine_editor/src/app/panels/asset_creation_dialog.rs) ha un altro punto di scrittura. Verificare precedenza e round-trip tra questi punti di ingresso, collisioni sui nomi, compatibilità dei campi omessi, `Save As`, spostamento di root e riapertura fuori dall'editor. Il salvataggio dei singoli file non garantisce un aggiornamento atomico del set.

## Milestone del mandato

| Milestone | Requisiti | Stato | Criterio di uscita |
|---|---|---|---|
| M0: Audit | §2 | Bozza | Inventario e baseline riproducibili; distinguere evidenza storica e prove nuove. |
| M1: Parità PBR | §§3–5 | **Parziale** | Confrontare BRDF, colore e shading Raster/RTX nella stessa scena con camera, risoluzione, luce ed esposizione allineate; verificare percorsi legacy, TBN e Niagara. |
| M2: Texture | §§6–12 | Aperta | Verificare slot, import/reimport, compressione, mip, sampling RTX, risorse e streaming. |
| M3: Fisica avanzata | §§13–18 | Aperta | Verificare separatamente i modelli fisici e i fallback dei backend. |
| M4: Microgeometria e layer | §§19–27 | Aperta | Verificare dettaglio di superficie, composizione dei layer e stati dinamici. |
| M5: Materiali specializzati | §§28–33 | Aperta | Dimostrare i materiali specializzati nelle rispettive scene d'uso. |
| M6: Trasparenza | §§34–35 | Parziale: fixture cutout | Estendere la copertura ad alpha blend e OIT; il cutout non dimostra la trasparenza ordinata. |
| M7: DragonVault | §§36–39 | Aperta | Inventariare 80 materiali, copertura del set obbligatorio, licenze e thumbnail. |
| M8: Editor | §§40–43 | Aperta | Verificare inspector, graph, istanze e workflow fino al runtime. |
| M9: Validazione | §§44–58 | Parziale: prime prove completate | Completare misure, confronti, scene di validazione e artefatti di consegna. |

## Matrice dei requisiti §§2–58

La numerazione segue le sezioni originali del mandato. I riscontri indicano evidenza circoscritta, non chiusura del requisito. «Base» indica codice o documentazione esistenti, non un collaudo in questo turno.

| Rif. | Area | Stato, evidenza o prova mancante |
|---|---|---|
| 2 | Audit | Baseline `630516b` con `5cabfcc`, inventario tecnico sopra e catture storiche distinte dalle nuove prove. |
| 3 | BRDF | `d_ggx` condiviso, picchi e integrali Vulkan verificati; non è una verifica dell'intera BRDF. |
| 4 | Colori | Sonda base color glTF superata; restano confronto degli spazi colore per slot e copertura legacy. |
| 5 | Raster/RTX | Normali Raster corrette e fixture cutout superata; parità visiva, TBN, riflessi rough e Niagara ancora da verificare. |
| 6 | Slot texture | Base: albedo, normal, metallic/roughness ed emissive; l'import glTF non collega occlusion in questo percorso. |
| 7 | Import texture | Base: glTF/GLB e loader legacy per texture singole; verificare UV, dipendenze, reimport e portabilità. |
| 8 | Compressione | Base: DDC `.etex`, BCn e RGBA8 Raster; misurare qualità, hit/miss e invalidazione. |
| 9 | Mip | Base: mip a copertura preservata per cutout; verificare LOD e copertura a distanza. |
| 10 | Sampling RTX | Base: UV baricentriche, mip dal footprint e palette sampler; fixture cutout passata, restano sweep di filtri e hit secondari. |
| 11 | Risorse GPU | Raster: pool da 512 set; RTX: 127 slot texture utilizzabili e firma per slot. Restano stress, riciclo e misura delle duplicazioni. |
| 12 | Streaming | Base: `VirtualTextureCache` e caricamento di mip completi; feedback e paging runtime non dimostrati. |
| 13 | Clear coat | Lobo condiviso e flag RTX production; da dimostrare la resa del materiale stratificato. |
| 14 | Anisotropia | Aperto: verificare direzione tangente, orientamento del lobo e fallback. |
| 15 | Sheen | Aperto: verificare risposta radente e confronto su tessuti. |
| 16 | SSS | Aperto: verificare diffusione sottosuperficiale e risposta allo spessore. |
| 17 | Trasmissione | Aperto: verificare trasmissione, rifrazione e assorbimento separatamente dall'alpha blend. |
| 18 | Iridescenza | Aperto: verificare variazione cromatica con angolo e spessore. |
| 19 | Detail | Aperto: verificare mappe di dettaglio, scala e stabilità a distanza. |
| 20 | POM | Aperto: verificare parallasse a diversi angoli e costo nei backend. |
| 21 | Displacement | Aperto: verificare silhouette e ombre, oltre alla resa della superficie. |
| 22 | Triplanar | Aperto: verificare transizioni fra proiezioni e orientamento delle normali. |
| 23 | Antitiling | Aperto: verificare riduzione della ripetizione e stabilità temporale. |
| 24 | Layer | Base: `MaterialLayerStack`; collegamento al runtime e persistenza da provare. |
| 25 | Blending | Aperto: verificare maschere, ordine e composizione dei canali dei layer. |
| 26 | Imperfezioni | Aperto: verificare usura e sporco con maschere riproducibili. |
| 27 | Wetness | Base: `SurfaceDynamicState`; risposta al bagnato nel runtime da verificare. |
| 28 | Automotive | Aperto: dimostrare vernice e finiture auto nella scena d'uso. |
| 29 | Character | Aperto: dimostrare pelle, capelli e tessuti su un personaggio. |
| 30 | Anime | Aperto: dimostrare il modello stilizzato e la risposta alla luce. |
| 31 | Vegetazione | Aperto: verificare foglie, due facce, distanza e ombre; il cutout isolato non basta. |
| 32 | Acqua | Aperto: dimostrare riflessi, rifrazione e resa in scena. |
| 33 | Emissivi | Base: fattori e mappa emissive glTF; verificare intensità e contributo nella scena. |
| 34 | Alpha | Fixture masked superata; restano `BLEND`/`Translucent`, sorting e due facce. |
| 35 | OIT | Aperto: verificare trasparenze sovrapposte indipendentemente dall'ordine di draw. |
| 36 | Libreria di 80 materiali | Base: libreria esistente; conteggio e copertura dell'obiettivo di 80 non attestati. |
| 37 | Materiali obbligatori | Aperto: confrontare l'inventario con il set richiesto dal mandato. |
| 38 | CC0 e altre licenze | Base: inventario terze parti e metadati; verificare provenienza e licenza di asset e dipendenze. |
| 39 | Thumbnail | Aperto: verificare generazione e corrispondenza delle thumbnail ai materiali Vault. |
| 40 | Inspector | Base: proprietà e anteprima nel Material Editor; verificare parametri e riscontro nel runtime. |
| 41 | Graph | Base: `MaterialGraph` e valutazione verso `Material`; verificare collegamenti e limiti di esecuzione. |
| 42 | Istanze | Base: `MaterialInstance::resolve`; verificare override, modifiche al parent e persistenza. |
| 43 | Workflow | Aperto: import, assegnazione, variante, undo/redo, salvataggio, packaging e riapertura. |
| 44 | Specializzazione | Aperto: verificare selezione dei percorsi shader per modello e costo delle varianti. |
| 45 | Risorse | Aperto: misurare memoria, descriptor, upload e rilascio a cache fredda/calda. |
| 46 | Benchmark 20–1000 | Aperto: misurare la scalabilità da 20 a 1000 materiali con configurazione e metriche dichiarate. |
| 47 | Prima/dopo | Aperto: confronto accoppiato con stessa scena e impostazioni; le catture storiche non bastano. |
| 48 | Showcase | Aperto: produrre catture e configurazioni riproducibili delle scene dimostrative. |
| 49 | A/B | Aperto: confronti controllati Raster/RTX e legacy/fisico, senza confondere percorsi o risoluzioni. |
| 50 | Giochi | Aperto: validare materiali e prestazioni nelle scene di gioco richieste. |
| 51 | Arti | Aperto: validare la resa nei casi artistici richiesti. |
| 52 | Verifiche numeriche | Parziale: GGX isolata verificata via Vulkan e sonda glTF entro tolleranza. |
| 53 | Riferimenti | Parziale: riferimenti analitici per GGX e sonda glTF; mancano confronti di riferimento in scena. |
| 54 | Gameplay | Aperto: regressioni in sessione di gioco oltre alle fixture isolate. |
| 55 | Benchmark finale | Aperto: report riproducibile con qualità, tempi e memoria; AMD/Intel non testati. |
| 56–58 | Consegna | Aperta: documentazione, log, catture e revisione finale; escludere `Saved/DragonVault/` e non cambiare asset o licenze. |

## Verifica

- Build workspace Release con lockfile: **passata** (`cargo build --workspace --release --locked`).
- Test workspace Release con lockfile: **passati** (`cargo test --workspace --release --locked`).
- Test numerico Vulkan opt-in `shared_d_ggx_on_vulkan`: **passato**. Fixture cutout: **passata**, con risoluzioni diverse tra backend; non sostituisce catture GPU accoppiate o la verifica del workflow editor.
- `cargo check --workspace --release --locked --no-default-features`: **passato**.
- `engine-cli validate-render`: **passato** (11 shader SPIR-V, 112 eviction sintetiche; eseguito fuori dal repository, nessun progetto rilevato in quella directory).
- `engine-cli validate-projects`: **passato** per 7 progetti indipendenti generati in una directory temporanea, non per i due giochi reali.
- `Saved/DragonVault/` e i progetti esistenti non fanno parte della tranche. Le verifiche gameplay dei due giochi e i confronti GPU accoppiati restano aperti.
