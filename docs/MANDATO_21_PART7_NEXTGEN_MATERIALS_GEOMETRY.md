# Mandato 21 Parte VII — DragonRender Next-Gen Materials, Lighting & Geometry

**Stato:** in corso; nessuna Definition of Done dichiarata  
**Baseline:** `66320b8` (`main` al momento dell'audit), commit di Parte VI  
**Riferimento:** [Parte VI](MANDATO_21_PART6_AAA_IMAGE_QUALITY.md)  
**Vincolo:** mantenere raster AMD/Intel, architettura modulare e contenuti già presenti; non usare Sponza.

## Sintesi iniziale

Il repository contiene sistemi sostanziali per mesh, world building, veicoli e rendering Vulkan, ma la Parte VII non è un semplice upgrade di configurazione. La precedente lacuna P0 è stata collegata e verificata a runtime sull'RTX 3060: il percorso RTX ora campiona mappe PBR reali. Restano da validare la corrispondenza visiva Raster/RTX, altre scene e le milestone successive. Il flag `SceneParityDiagnostics.parity_100_percent` verifica solo l'estrazione geometrica; i campi separati di diagnostica materiale non sostituiscono quella prova.

### Stato delle prove

| Area | Evidenza presente | Stato Parte VII |
|---|---|---|
| Estrazione mesh raster nel percorso RTX | Benchmark Parte VII: 2.600.020 triangoli, 55 entità raster/RTX e 35 mesh uniche risolte | Parità geometrica verificata nella scena Palermo del benchmark |
| Texture PBR nel ray tracing | Payload RT conserva UV/posizioni; shader campiona albedo, normal, ORM G/B ed emissive con ray-footprint LOD esplicito su primary e secondary hit | **Runtime RTX 3060 verificato; orientamento e parità visiva da completare** |
| Materiali Raster/RTX | RT crea una cache immagine propria dai percorsi dei materiali e usa descriptor indexing non-uniform quando supportato; diagnostica mappe mancanti/overflow | **Parziale: upload duplicato, mappe opacity/AO/height e altre non coperte** |
| Geometria/world/veicoli | Esistono kernel topologici, generatori architettonici, vegetazione parametrica e builder veicoli | Fondazioni presenti; integrazione e qualità runtime da verificare |
| Denoising/ricostruzione | DragonDenoise 2.0 e benchmark Parte VI | Base presente; sampling bias, moto oggetti e prove richieste dal mandato restano da validare |
| SDK upscaler/denoiser | Il report Parte VI dichiara gli SDK vendor non linkati | Non integrati/verificati |
| Vertical slice e benchmark | Screenshot/benchmark Parte VI | Non equivalgono alle prove gameplay, video e benchmark estesi richiesti qui |

## Milestone e tracciabilità

Gli stati si riferiscono a prove concrete nel repository, non alla presenza di enum, configurazioni o nomi di feature.

| Milestone | Requisiti | Stato | Criterio di uscita |
|---|---|---|---|
| M0 — Diagnostica e inventario | §§ 1, 4, 12, 36, 38, 51 | In corso | Diagnostiche distinguono geometria, materiali e mappe; baseline e limiti registrati |
| M1 — Texture RT P0 | §§ 2–5, 17, 22 | In corso | UV/attributi interpolati, texture e sampler realmente legati; primary e secondary hit corretti; mip selection; test di binding/fallback e confronto raster/RT |
| M2 — Materiali e DragonVault | §§ 6–9, 39, 41 | Aperto | Stessa definizione usata da entrambe le pipeline; modelli effettivi documentati; catalogo con licenze/provenienza e import/preview funzionanti |
| M3 — Geometria e validazione | §§ 10–12 | In corso | Operazioni e validatore eseguibili; errori e correzioni sicure riportati; streaming/LOD misurati |
| M4 — World e props | §§ 13–15, 42 | Aperto | Slice urbana integrata nel gioco con varietà, superfici e props posati correttamente |
| M5 — Vegetazione e veicoli | §§ 16–19 | Aperto | Asset/materiali dettagliati; alpha, vento e RT verificati; showroom e gameplay con mesh reali |
| M6 — Personaggi e illuminazione | §§ 20–28, 43–44 | Aperto | Skinning raster/RT dinamico, materiali dedicati e illuminazione/atmosfera validate in scene di riferimento |
| M7 — Denoising e ricostruzione | §§ 29–35 | Aperto | Segnali e sampling verificati, test statici/dinamici e confronto con reference; SDK opzionali solo se operativi |
| M8 — Render graph/editor/memoria | §§ 36–41 | Aperto | Compositing e diagnostica con dati reali, strumenti asset e misurazione completa delle risorse |
| M9 — Verifica e consegna | §§ 45–53 | Aperto | Gameplay avviato dal runtime, benchmark ripetibili, catture/report richiesti e matrice requisiti completa |

## Modifiche di questa milestone

In `crates/engine_render/src/vulkan/rtx_production.rs`, `SceneParityDiagnostics` conserva il campo legacy `parity_100_percent` (geometria) e distingue entità materiale, materiali non risolti, mappe assegnate e mappe residenti nel descriptor array. Riporta anche percorsi mancanti e overflow dei 127 slot utilizzabili. `RtxProductionFrameMetrics.gpu_texture_samples` misura i sample texture RT effettivi via contatore GPU. La parità materiale resta falsa in caso di fallback o mappe non risolte.

Il payload triangolare conserva UV, colori e posizioni per vertice. Il percorso RT interpola i colori e UV con le barycentriche, costruisce TBN da posizioni/UV e campiona albedo, normal, metallic-roughness (G=roughness, B=metallic) ed emissive. La selezione mip usa il footprint della superficie, dimensione texture e spread dei raggi primary/diffuse/reflection; il sampling esplicito usa `textureSampleLevel`.

Le immagini RT sono caricate dagli stessi percorsi sorgente dei materiali e possiedono mip Vulkan. Poiché il renderer raster mantiene ownership e descriptor separati, questa prima integrazione le carica nella cache RT dedicata. L'avvio abilita il percorso RT con un descriptor array fisso soltanto se Vulkan espone descriptor indexing/non-uniform e almeno 128 sampled-image descriptor; tutti gli slot sono inizializzati con un fallback valido. La risoluzione dei path prova la directory corrente e poi `projects/<nome progetto>/...`, rifiutando path ambigui.

## Verifica implementazione RT texture

- `cargo test -p engine_render --release`: 50 test superati, inclusi compile SPIR-V del production shader e del binding array sampled-image non-uniform.
- Esecuzione benchmark `--mandato21-part6` sul runtime Vulkan dell'RTX 3060: `gpu_texture_samples=8.959.260`, 63 mappe assegnate e risolte, zero path mancanti, zero overflow, 55 entità raster e 55 estratte nel percorso RTX, `parity_100_percent=true` e `material_parity_100_percent=true`. La cattura Balanced misura 11,89 ms GPU e 171.323.904 byte (163,4 MiB) di texture RT; il totale device-local misurato è 1.254.525.392 byte.
- Il report aggiornato è [rtx3060_part6_aaa_quality_benchmark.json](benchmarks/mandato21_part6/rtx3060_part6_aaa_quality_benchmark.json); le catture sono [Raster Palermo](benchmarks/mandato21_part6/mvt_01_palermo_full_world_raster.png) e [Hybrid RTX Palermo](benchmarks/mandato21_part6/mvt_02_palermo_full_world_hybrid_rtx.png). Il confronto conferma texture e sampling attivi, ma l'illuminazione, il TBN e la corrispondenza visiva non sono ancora validati come equivalenti.
- Le 10 mesh Zombie assenti nella prima esecuzione sono state registrate dal GLB già presente insieme ai relativi materiali; la nuova cattura riporta parità geometrica e materiale per la scena di benchmark. Questo risultato copre la scena Palermo e non certifica ancora le altre scene e milestone del mandato.
- Il payload per triangolo è cresciuto per includere dati geometrici e map indices; misurare il costo VRAM con una scena completa prima di dichiarare gli obiettivi prestazionali.

## Verifica alpha masking Raster/RTX

`Material` espone `alpha_cutoff` (default 0,5 per retrocompatibilità dei file serializzati). Il BLAS production separa le primitive opaque da quelle `Masked`; il ray query valuta alpha del materiale, colore vertex e alpha albedo per ogni candidato non opaque, confermando o rigettando l'intersezione. Il contatore `gpu_rejected_alpha_candidates` rende osservabile il test nel runtime.

Raster e RTX moltiplicano opacità del materiale, alpha del vertice e alpha della texture tramite la stessa funzione WGSL. Raster applica il cutoff del materiale sia con i draw tradizionali sia con le istanze GPU. Il caricamento PBR conserva in RGBA8 le sorgenti con pixel parzialmente o totalmente trasparenti. Le sorgenti opache restano idonee per BC1.

Su RTX 3060 la suite `--mandato21-alpha-cutout` ha distinto il piano rosso dal fondale blu in tutte e tre le catture. Il cutoff 0,65 scarta le celle con alpha 140/255, che supererebbero la soglia Raster legacy. Raster con istanze GPU ha emesso due draw. Production RTX ha scartato 153.051 candidati alpha nella cattura con il sampler glTF.

Il passaggio delle ombre Raster usa la stessa formula alpha e lo stesso albedo del passaggio colore per i materiali `Masked`. I materiali opachi mantengono il percorso con il solo vertex shader. La prova con luce radente confronta la luma sul fondale al centro di un'apertura e di una cella opaca rispetto a un controllo con cutoff zero.

Raster e RTX caricano ora la stessa catena mip RGBA8 per l'albedo mascherata. Ogni livello approssima la frazione di texel che supera il cutoff nel livello base, usando l'opacità del materiale e assumendo alpha vertice unitario. Il livello base rimane intatto. Il test CPU conserva 4 texel su 16 al primo mip di una trama sottile, contro zero con il solo ridimensionamento. Il filtraggio fra texel e il moto della vegetazione richiedono ancora una verifica a distanza. Una texture usata con cutoff effettivi differenti occupa una variante per cutoff.

[Report](benchmarks/mandato21_alpha_cutout/alpha_cutout_visibility_report.json) · [Raster](benchmarks/mandato21_alpha_cutout/alpha_cutout_raster.png) · [Raster con istanze GPU](benchmarks/mandato21_alpha_cutout/alpha_cutout_raster_instanced.png) · [Production RTX](benchmarks/mandato21_alpha_cutout/alpha_cutout_production_rtx.png).

[Ombra con maschera](benchmarks/mandato21_alpha_cutout/alpha_cutout_shadow_masked.png) · [Controllo con ombra piena](benchmarks/mandato21_alpha_cutout/alpha_cutout_shadow_solid_control.png).

`cargo test -p engine_render --release --lib` ha superato tutti i 56 test. La suite si ripete con `cargo run --release -p dragon_graphics_ultimate -- --mandato21-alpha-cutout`.

## Import dei materiali glTF e GLB

L'importatore assegna al materiale le mappe base color, normal, metallic/roughness ed emissive. Conserva `alphaMode`, `alphaCutoff`, opacità e il flag `doubleSided`. Usa il set UV del primo slot assegnato e segnala le altre mappe che richiedono un set diverso. La copia dell'editor in Content riscrive i riferimenti a immagini e buffer esterni verso file locali deduplicati per contenuto. L'editor carica subito le mappe nel renderer Raster e il runtime include metallic/roughness ed emissive nel batch di avvio.

Il test di import verifica glTF e GLB con dipendenze esterne dopo aver spostato la cartella sorgente. Verifica anche il riuso dello stesso PNG per più slot, l'alpha della texture, l'alpha per vertice e la selezione di UV1. La suite cutout usa ora un [materiale glTF](benchmarks/mandato21_alpha_cutout/alpha_cutout_material.gltf) come sorgente del cutoff e dell'albedo.

I materiali glTF indicano che i fattori RGB e i colori per vertice sono lineari. Raster e RTX moltiplicano questi valori per l'albedo decodificata dalla vista Vulkan sRGB. Anche la mappa emissive usa una vista sRGB. Normal e metallic/roughness restano UNORM. Il filtro dei mip mascherati lavora in lineare per RGB e tratta separatamente la copertura alpha. I materiali serializzati senza il campo di codifica mantengono il comportamento precedente.

Il test mip verifica che la media fra nero e bianco produca sRGB 188/255, con alpha invariato. Su RTX 3060, la vista Base Color Raster ha prodotto RGB (155, 18, 12) contro il riferimento (154,55 · 18,05 · 11,59), calcolato a partire dalla texture sRGB, dal fattore del materiale e dal colore per vertice. Restano da verificare la resa delle mesh reali con più set UV e la trasparenza `BLEND` in RTX. Il flag `doubleSided` è importato come dato del materiale.

Ogni slot glTF conserva wrap U/V, filtri min/mag e scelta del filtro mip. Raster usa questi stati anche nel passaggio ombre per l'albedo mascherata. RTX seleziona il sampler per slot durante l'intersezione e il calcolo del materiale. La palette RTX può contenere 15 stati distinti oltre al default. Se si esaurisce, il report conta i riferimenti che usano il default e la diagnostica di parità materiale fallisce. I materiali esistenti senza sampler espliciti mantengono il default del rispettivo backend.

La scena di prova usa U=1,5. ClampToEdge seleziona la colonna 6 della scacchiera, mentre Repeat selezionerebbe la colonna 3 e invertirebbe le due celle misurate. Su RTX 3060 passano Raster tradizionale, Raster con istanze GPU, ombre Raster e RTX production. Il report registra zero riferimenti RTX in fallback per capienza sampler.

## Validazione degli asset

`cargo run --release -p engine_cli -- validate-mesh <modello> [--project-root <progetto>]` importa e analizza una sorgente e stampa un report JSON. Il report include geometria base, normali, UV, telai tangenti ricostruibili, bounds, indici e soglie LOD, pesi skin, materiali e texture non risolti. Per glTF i joint attivi vengono verificati rispetto a ogni palette associata alla mesh. Il renderer e il validatore condividono la risoluzione dei percorsi texture.

L'import tramite editor registra le anomalie e rimuove automaticamente solo triangoli degeneri da un indice base altrimenti valido, conservando vertici, LOD e skinning. Il report distingue questi interventi dalle anomalie ancora aperte. Le tangenti esplicite restano fuori dal modello dati attuale. La verifica topologica usa gli indici esistenti, perciò le cuciture con vertici duplicati sono valutate separatamente.

Verifica eseguita con sei test Interchange. Il comando ha accettato un OBJ a un triangolo e ha restituito codice 1 dopo l'aggiunta di una mappa base color inesistente al suo MTL, riportando file e materiale nel JSON.

## Selezione LOD nei draw indiretti Vulkan

Il compute shader sceglie un intervallo di indici per ogni oggetto visibile usando distanza, FOV e soglie della mesh. Compatta ogni istanza in un solo comando indiretto. La telemetria legge istanze e triangoli dallo slot GPU completato e conta il risparmio rispetto al LOD base.

Nel [report RTX 3060](benchmarks/mandato21_gpu_lod/gpu_lod_report.json), alla stessa posizione della camera, due istanze passano da 256 triangoli nel controllo a 130 con LOD misti. Con la camera distante scendono a 4 e tornano a 130 riavvicinandosi. Le due istanze restano visibili in ogni fase. Le mediane GPU a camera fissa sono 0,133 e 0,127 ms su dieci campioni per caso. Il risultato misura la riduzione di triangoli della scena sintetica. Non stabilisce un guadagno generalizzabile sui tempi GPU.

La selezione GPU usa una soglia di distanza senza isteresi. Gli indici dei livelli restano residenti e la prova riguarda il passaggio colore Raster. Streaming, scelta del LOD nelle ombre e parità RTX rimangono aperti.

## Limiti noti e prossimi passi

Il benchmark carica ora i descriptor delle texture dei materiali di scena anche prima della cattura Raster. Il resolver condiviso cerca prima nella root del progetto quando è disponibile, poi nella directory di lavoro, poi in un solo progetto compatibile. Le mappe mancanti o ambigue sono riportate come fallback senza interrompere il caricamento delle altre.

Raster e RTX condividono le funzioni WGSL per Fresnel, GGX, Smith e decodifica sRGB dei colori dei materiali. Il lobo dielettrico ClearCoat esistente è usato dalla luce solare diretta in entrambi i percorsi, anche nei raggi secondari RTX. Sul percorso RTX, il dettaglio procedurale di fallback si applica al colore o alla roughness solo se manca la relativa mappa. Le trasformazioni RTX includono la gerarchia di scena, come in Raster. Per le normal map RTX, il verso della bitangente deriva dalla geometria trasformata e dalle UV. Il calcolo del mip usa anche l'angolo tra le tangenti.

Nella nuova esecuzione su RTX 3060, Raster ha caricato 17 descriptor di materiale con texture e ha riportato zero fallback di percorso. RTX ha risolto 63 riferimenti a mappe, estratto tutte le 55 entità e contato 9.081.744 campioni texture nel frame Balanced da 12,33 ms GPU. Facciate, pavimentazione e personaggi mostrano texture in entrambe le catture. Restano differenze visibili nelle ombre e nel rilievo della piazza. Le dimensioni delle immagini differiscono (1440×860 Raster e 1920×1080 RTX), quindi il confronto è qualitativo. [Report RTX 3060](benchmarks/mandato21_part7/rtx3060_part6_aaa_quality_benchmark.json) · [Raster](benchmarks/mandato21_part7/mvt_01_palermo_full_world_raster.png) · [Hybrid RTX](benchmarks/mandato21_part7/mvt_02_palermo_full_world_hybrid_rtx.png).

Per ripetere il benchmark dalla root del repository:

```powershell
cargo build --release -p dragon_graphics_ultimate
$env:DRAGON_RENDER_BENCHMARK_DIR = 'docs/benchmarks/mandato21_part7'
.\target\release\dragon_graphics_ultimate.exe --mandato21-part6
```

1. Correggere l'aspetto RT della cattura Palermo: controllare orientamento TBN/sRGB e contrasto/luce rispetto alla raster; ripetere il confronto per altre scene e camere.
2. Spostare la cache GPU texture e il resolver a ID stabili condivisi, così Raster e RT non duplicano upload/VRAM; integrare rimozioni/hot reload con deferred destruction.
3. Estendere la definizione materiale canonica e il percorso RT a AO, opacity/alpha-test, height, clear coat, transmission e gli altri slot richiesti; aggiungere tangenti o mantenere la generazione TBN con test UV degeneri.
4. Misurare e riportare VRAM di texture+payload triangoli, poi ridurre il payload o utilizzare BCn per scene grandi senza degradare la risoluzione.
5. Procedere per milestone; i sistemi elencati in M2–M9 non sono considerati consegnati.

## File interessati

- `crates/engine_render/src/vulkan/rtx_production.rs` — estrazione triangoli, shader RT e diagnostiche.
- `crates/engine_core/src/material.rs` — definizione del materiale e soglia alpha predefinita a 0,5 per la modalità Masked.
- `crates/engine_core/src/mesh.rs` — attributi vertex attuali (posizione, normale, UV, colore; senza tangente).
- `crates/engine_render/src/vulkan/textures.rs` — upload texture raster/Vulkan.
- `crates/engine_render/src/pbr_material_library.rs` — libreria PBR esistente da revisionare per provenienza, risoluzione e uso effettivo.
- `crates/engine_world/src/geometry_kernel.rs`, `building_arch.rs`, `biomes_vegetation.rs`, `vehicle_mesh_builder.rs` — sistemi geometrici e asset procedurali da validare nel runtime.

