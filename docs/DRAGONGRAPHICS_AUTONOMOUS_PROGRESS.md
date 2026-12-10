# DragonGraphics Autonomous: registro di avanzamento

Il registro distingue il codice implementato dalle verifiche in runtime. Una milestone parziale resta aperta: le evidenze disponibili non attestano qualità AAA né equivalenza tra Raster e RTX.

| Milestone | Nome | Stato | Riferimento |
|---|---|---|---|
| 22.02 | DragonMaterials Ultimate | `PARTIAL_IMPLEMENTATION` | `e6777be`, su baseline `630516b` che include già `5cabfcc`. [Report 22.02](MANDATO_22_02_DRAGONMATERIALS_ULTIMATE.md) |
| 22.03 | DragonAtmosphere Ultimate | `PARTIAL_IMPLEMENTATION` | Raster `9dd14c6`, RTX `64dac6e`, anteprima editor `0a3ab76`. [Report 22.03](MANDATO_22_03_DRAGONATMOSPHERE.md) |
| 22.04 | DragonDenoise Ultimate | `PARTIAL_IMPLEMENTATION` | Riproiezione centro-centro e Cornell statica `41122d6`; rigetto profondità dall'occhio precedente e Cornell in movimento nella tranche di questo aggiornamento. [Report 22.04](MANDATO_22_04_DRAGONDENOISE.md) |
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

## Atmosphere: 22.03 §§7–9

- **Codice:** `volumetric.rs`, `atmosphere_fog.wgsl` e `shaders.rs` integrano l'estinzione sul raggio Raster effettivo. `shader_vulkan_tests.rs` riusa lo stesso dispatch numerico per GGX e nebbia; `examples/dragon_graphics_ultimate/src/main.rs` aggiunge la fixture GPU.
- **Evidenze:** [misure Raster](benchmarks/mandato22_03/fog_metrics.json), [misure RTX](benchmarks/mandato22_03/rtx/rtx_fog_metrics.json), [confronto numerico Vulkan](MANDATO_22_03_DRAGONATMOSPHERE.md#evidenze-e-limiti). Non sono benchmark prestazionali. Per l'editor, test di precedenza e ripristino con PIE passato; manca la prova interattiva.
- **Verifiche:** build/test Release workspace e check senza feature di default passati; due dispatch numerici e la fixture Raster passati su RTX 3060. `validate-render` e `validate-projects` (7 fixture indipendenti, non i giochi reali) passati nella tranche 22.02.
- **Decisione:** conservare profili, cap distanza e floor Raster; non cambiare implicitamente i preset RTX o introdurre una seconda pipeline.
- **Condizioni aperte:** LUT atmosferiche fisiche, cielo coerente con GI e riflessi, nuvole volumetriche, feed meteo e materiali, controlli, comparazioni gameplay, Vulkan Validation Layers non enumerati e nessuna prova su GPU AMD/Intel. Sul 22.02 restano aperti parità materiale visiva, residenza GPU e layering/wetness: il meteo non deve introdurre una seconda implementazione dei materiali.

## Punto di ripresa

1. **Atmosphere:** integrare un modello di cielo verificabile, partendo da una baseline con disco solare e trasmittanza a parametri fissi; mantenere la nebbia RTX opt-in finché non passano i progetti legacy. Verificare dal pannello il flusso preview, PIE, salvataggio e riapertura.
2. **Fixture:** estendere `--mandato22-03-rtx-fog` a pendenze e al cap a 140 m, poi misurare il resolve live con UI, bloom e temporale. Non dedurre parità dal solo smoke test.
3. **Denoise:** `--mandato22-04-denoise-motion` ora verifica il playback e il reset esplicito. In `rtx_production.rs` esporre diagnostica di motivo di rigetto e lunghezza della storia. Poi provare movimento oggetti/disocclusioni e produrre baseline solo spaziale e ad alto campionamento.

## Roadmap operativa: 22.02–22.14

Le dipendenze indicano quali contratti o prove servono per l'uscita, non impongono di attendere la chiusura di intere milestone per avviare lavoro indipendente. Le evidenze in tabella sono da produrre; nessuno stato del registro cambia per effetto della roadmap.

| Milestone | Prossimo lavoro | Dipendenze | Evidenza di uscita |
|---|---|---|---|
| 22.02 | Estendere la fixture PBR a UV specchiate, normali, sweep roughness e alpha blend; misurare la residenza texture e collegare layering e wetness al materiale runtime. | Baseline 22.01, fixture GGX e cutout; contratto wetness condiviso con 22.03. | Catture Raster/RTX allineate, contatori di memoria a cache fredda/calda e round-trip di materiale stratificato da editor a runtime. |
| 22.03 | Estendere le prove della nebbia RTX e integrare LUT atmosferiche, cielo per GI/riflessi, ombre delle nuvole e un feed meteo unico per renderer e materiali. | Integrale WGSL condiviso, hit primario RTX, contratto wetness 22.02. | A/B off/on e debug con miss, attraversamento di `y = 0` e cap a 140 m; verifica progetti legacy; prove separate per LUT, transizioni meteo e costo GPU. |
| 22.04 | Isolare i segnali RTX rumorosi, verificare riproiezione e rigetto della storia su disocclusioni prima di tarare il filtro spaziale. | Buffer primari e motion vector validati, fixture con riferimento ad alto campionamento. | Sequenze statiche e in movimento raw/filtrate/riferimento, con errore, ghosting e tempi GPU per pass. |
| 22.05 | Verificare selezione LOD e culling per mesh istanziate; allineare geometria visibile, ombre e aggiornamenti BLAS/TLAS. | Import e ID stabili 22.02, scena di stress ripetibile. | Percorso camera su soglie LOD, confronto con culling disattivato e contatori di triangoli, memoria e costo di aggiornamento. |
| 22.06 | Integrare istanze di fogliame masked a due facce, vento e transizioni LOD; verificare ombre e visibilità RTX. | Cutout e mip 22.02, istanze/LOD 22.05, vento 22.03. | Percorso vicino/lontano con vento off/on; catture di copertura e ombre, più densità istanze e tempi GPU. |
| 22.07 | Verificare skinning e morph in movimento, poi pelle, capelli e tessuti con fallback espliciti. | Materiali 22.02, aggiornamento geometria dinamica 22.05. | Sequenza animata ripetibile con pose, silhouette, ombre e riflessi controllati; catture dei fallback e costo GPU. |
| 22.08 | Collegare vernice clear coat, vetri, ruote animate e wetness a una scena di guida diurna/notturna. | Layering 22.02, meteo 22.03 e geometria dinamica 22.05. | Replay asciutto/bagnato con catture di riflessi, trasparenze e ombre delle ruote nei due backend e tempi per preset. |
| 22.09 | Definire il passaggio tra Raster e RTX per ombre, riflessi e GI, con fallback dichiarati quando RTX non è disponibile. | Contratti materiale/atmosfera 22.02–22.03, segnali 22.04 e geometria 22.05. | Matrice di preset, catture e tempi per pass con RTX attivo, disattivato e non disponibile; verificare luce e nebbia non duplicate. |
| 22.10 | Allineare jitter, motion vector e reset della storia fra TAA/upscaling e denoise. | Storia e disocclusioni 22.04, composizione 22.09, oggetti animati 22.06–22.08. | Replay con panoramiche, disocclusioni, tagli camera e cambio risoluzione; misure di stabilità e ghosting. |
| 22.11 | Integrare terreno, acqua, streaming e stato atmosferico lungo un percorso di mondo con attraversamento delle celle. | Meteo 22.03, LOD 22.05, vegetazione 22.06 e stabilità 22.10. | Replay anche dopo salvataggio/riapertura, con catture ai confini delle celle e log di residency, upload e picchi di frame time. |
| 22.12 | Verificare particelle, fumo ed emissivi DragonFX rispetto a profondità, illuminazione, nebbia e trasparenze. | Alpha 22.02, composizione atmosferica 22.03, percorsi 22.09–22.10. | Replay a seed fisso con effetti off/on, occlusioni e sovrapposizioni nei due backend, più costo e limiti dei fallback. |
| 22.13 | Raccogliere baseline per preset e ottimizzare i colli misurati, senza cambiare qualità o risoluzione fra prima e dopo. | Replay e fixture 22.02–22.12, budget CPU/GPU/VRAM dichiarati prima delle misure. | Report riproducibile con p50/p95/p99, tempi per pass, picchi VRAM, cache fredda/calda e diff delle catture; distinguere GPU testate da quelle mancanti. |
| 22.14 | Eseguire la regressione finale delle fixture e dei due giochi reali, inclusi progetti legacy e fallback; raccogliere gli esiti in una matrice di rilascio. | Evidenze 22.02–22.13, accesso ai giochi, alle GPU e ai Vulkan Validation Layers. | Log di build/test Release, check senza default feature, validazioni e replay dei giochi, catture e benchmark per configurazione; lacune e blocker espliciti, senza dedurre parità o qualità AAA da prove parziali. |

**Consegna per tranche.** Per ogni tranche verificata, registrare comandi, risultati e artefatti, quindi fare commit e push su `main`. Se i permessi bloccano commit o push, annotare comando, errore e azione ancora in sospeso; proseguire con il lavoro e le verifiche consentiti senza dichiarare riuscita l'operazione bloccata. Push confermati almeno fino a `41122d6`, senza blocchi di permessi. La cronologia delle tranche Denoise è consultabile con `git log --oneline -- docs/MANDATO_22_04_DRAGONDENOISE.md`.
