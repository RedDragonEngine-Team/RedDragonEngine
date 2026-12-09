# Mandato 21 Parte VII — DragonRender Next-Gen Materials, Lighting & Geometry

**Stato:** in corso; nessuna Definition of Done dichiarata  
**Baseline:** `66320b8` (`main` al momento dell'audit), commit di Parte VI  
**Riferimento:** [Parte VI](MANDATO_21_PART6_AAA_IMAGE_QUALITY.md)  
**Vincolo:** mantenere raster AMD/Intel, architettura modulare e contenuti già presenti; non usare Sponza.

## Sintesi iniziale

Il repository contiene sistemi sostanziali per mesh, world building, veicoli e rendering Vulkan, ma la Parte VII non è un semplice upgrade di configurazione. Il P0 dichiarato dal report di Parte VI è tuttora aperto: il percorso RTX non campiona le texture PBR. Il payload per triangolo contiene normali interpolate e parametri costanti, ma non UV, vertex color interpolato, tangenti o indici di texture. Il flag `SceneParityDiagnostics.parity_100_percent` verificava solo l'estrazione geometrica; è stato mantenuto per compatibilità e affiancato da campi separati di diagnostica materiale.

### Stato delle prove

| Area | Evidenza presente | Stato Parte VII |
|---|---|---|
| Estrazione mesh raster nel percorso RTX | Parte VI riporta 2.352.055 triangoli e diagnostica mesh | Parità geometrica riportata; non prova la parità dei materiali |
| Texture PBR nel ray tracing | Il WGSL usa costanti per triangolo e dettagli procedurali; nessun binding texture nel payload RTX | **Aperto P0** |
| Materiali Raster/RTX | Le immagini raster sono possedute da `VulkanRenderer`, con descriptor/layout distinti; RT non riceve view o sampler | **Aperto** |
| Geometria/world/veicoli | Esistono kernel topologici, generatori architettonici, vegetazione parametrica e builder veicoli | Fondazioni presenti; integrazione e qualità runtime da verificare |
| Denoising/ricostruzione | DragonDenoise 2.0 e benchmark Parte VI | Base presente; sampling bias, moto oggetti e prove richieste dal mandato restano da validare |
| SDK upscaler/denoiser | Il report Parte VI dichiara gli SDK vendor non linkati | Non integrati/verificati |
| Vertical slice e benchmark | Screenshot/benchmark Parte VI | Non equivalgono alle prove gameplay, video e benchmark estesi richiesti qui |

## Milestone e tracciabilità

Gli stati si riferiscono a prove concrete nel repository, non alla presenza di enum, configurazioni o nomi di feature.

| Milestone | Requisiti | Stato | Criterio di uscita |
|---|---|---|---|
| M0 — Diagnostica e inventario | §§ 1, 4, 12, 36, 38, 51 | In corso | Diagnostiche distinguono geometria, materiali e mappe; baseline e limiti registrati |
| M1 — Texture RT P0 | §§ 2–5, 17, 22 | Aperto | UV/attributi interpolati, texture e sampler realmente legati; primary e secondary hit corretti; mip selection; test di binding/fallback e confronto raster/RT |
| M2 — Materiali e DragonVault | §§ 6–9, 39, 41 | Aperto | Stessa definizione usata da entrambe le pipeline; modelli effettivi documentati; catalogo con licenze/provenienza e import/preview funzionanti |
| M3 — Geometria e validazione | §§ 10–12 | Aperto | Operazioni e validatore eseguibili; errori e correzioni sicure riportati; streaming/LOD misurati |
| M4 — World e props | §§ 13–15, 42 | Aperto | Slice urbana integrata nel gioco con varietà, superfici e props posati correttamente |
| M5 — Vegetazione e veicoli | §§ 16–19 | Aperto | Asset/materiali dettagliati; alpha, vento e RT verificati; showroom e gameplay con mesh reali |
| M6 — Personaggi e illuminazione | §§ 20–28, 43–44 | Aperto | Skinning raster/RT dinamico, materiali dedicati e illuminazione/atmosfera validate in scene di riferimento |
| M7 — Denoising e ricostruzione | §§ 29–35 | Aperto | Segnali e sampling verificati, test statici/dinamici e confronto con reference; SDK opzionali solo se operativi |
| M8 — Render graph/editor/memoria | §§ 36–41 | Aperto | Compositing e diagnostica con dati reali, strumenti asset e misurazione completa delle risorse |
| M9 — Verifica e consegna | §§ 45–53 | Aperto | Gameplay avviato dal runtime, benchmark ripetibili, catture/report richiesti e matrice requisiti completa |

## Modifiche di questa milestone

In `crates/engine_render/src/vulkan/rtx_production.rs`, `SceneParityDiagnostics` ora conserva il campo legacy `parity_100_percent` (geometria) e aggiunge contatori di entità materiale, entità senza assegnazione, riferimenti non risolti e mappe assegnate/campionate. `sampled_texture_maps` rimane zero finché non esistono binding e sampling nel percorso RT. `material_parity_100_percent` è falso quando ci sono mappe assegnate non campionate, materiali non risolti o entità che ricadono sul materiale di fallback.

La struttura GPU per triangolo ora conserva UV e colori dei tre vertici, e il percorso RT interpola i colori con le barycentriche sia per i primary hit sia per i secondary hit. Questo rimuove la media CPU del vertex color che cancellava le variazioni all'interno di un triangolo. L'helper UV usa la stessa convenzione barycentrica, ma non è ancora collegato a texture descriptor o sampling: il P0 resta aperto.

L'audit Vulkan ha verificato che il renderer raster possiede separatamente immagini e descriptor set; il `PersistentRtxEngine` non riceve tali image view/sampler e il layout RT contiene soltanto acceleration structure e storage buffer. Le feature Vulkan descriptor indexing/non-uniform non risultano abilitate. Il percorso raster crea le mip per le mappe PBR, ma quelle risorse non sono ancora riusabili in modo sicuro da RT. Evitare di aggiungere bindless indexing prima di query/enable e fallback per capability.

## Limiti noti e prossimi passi

1. Centralizzare cache/risoluzione texture con ID stabili e proprietà semantiche, poi fornire al RT immagini residenti e sampler tramite ownership/lifetime espliciti.
2. Scegliere tra descriptor indexing con capability query e fallback oppure una soluzione texture-array che non ecceda la VRAM; il renderer RT attuale non ha ancora il percorso texture descriptor.
3. I dati UV e il vertex color per triangolo sono stati aggiunti e i colori vengono interpolati in entrambi i percorsi hit. Tangenti/TBN richiedono un dato sorgente affidabile o generazione per triangolo con guardia per UV degeneri.
4. Implementare mip/footprint per primary e raggi secondari e verificare normal orientation, canali ORM, sRGB/lineare e fallback visibile.
5. Estendere la diagnostica a mappe non risolte/residenti quando il resolver texture espone esiti verificabili; il numero di mappe assegnate da solo non certifica che il file esista o sia caricato.
6. Procedere per milestone; i sistemi elencati in M2–M9 non sono considerati consegnati dal solo audit.

## File interessati

- `crates/engine_render/src/vulkan/rtx_production.rs` — estrazione triangoli, shader RT e diagnostiche.
- `crates/engine_core/src/material.rs` — definizione materiale canonica attuale.
- `crates/engine_core/src/mesh.rs` — attributi vertex attuali (posizione, normale, UV, colore; senza tangente).
- `crates/engine_render/src/vulkan/textures.rs` — upload texture raster/Vulkan.
- `crates/engine_render/src/pbr_material_library.rs` — libreria PBR esistente da revisionare per provenienza, risoluzione e uso effettivo.
- `crates/engine_world/src/geometry_kernel.rs`, `building_arch.rs`, `biomes_vegetation.rs`, `vehicle_mesh_builder.rs` — sistemi geometrici e asset procedurali da validare nel runtime.

