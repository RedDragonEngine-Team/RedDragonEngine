# Mandato 25 — Scalabilità di DragonGraphics

## Fase A in corso

Il riferimento è il commit `4739c80`. Nel [dossier del Mandato 24](MANDATO_24_DRAGONGRAPHICS_PRODUCTION_RENDERING.md) il confronto alternato finale aveva dato 178,28 FPS medi, 47,25 FPS nei 1% low e 11,26 ms al P99 nello showcase Raster a 960 × 540. A Palermo La Noce il tempo GPU era di 59–67 ms. Le due scene richiedono misure indipendenti.

Il profiler dell'editor permette di attivare i timestamp delle fasi Raster e ordina gli intervalli per durata. Il renderer legge i dati dello slot dopo la fence già usata per riutilizzare i buffer. La lettura non richiede il flag Vulkan `WAIT`. La raccolta dettagliata è disattivata per default. Per acquisirla nello showcase si imposta `RDE_PROFILE_GPU_PASSES=1`.

Nel caricamento reale di Palermo, `CityStreamingManager::stream_around` seleziona fino a 16 tile, legge in modo sincrono i JSON vicini e li passa insieme a `import_urban_lidar_tiles_at`. L'editor registra una mesh per il terreno, una per i tetti, una per le strade, una per i dettagli architettonici e gruppi di edifici per materiale. Il culling della scena e delle ombre usa il volume dell'istanza. I triangoli fuori camera che appartengono a un gruppo parzialmente visibile possono quindi arrivare alla GPU. L'entità dello spreco richiede misure con partizionamento spaziale a parità di triangoli sorgente.

Il pass ombre riusa le tessere valide. Per ogni tessera invalidata, percorre gli elementi della scena, verifica il volume contro il frustum della luce e registra una draw indicizzata per ogni caster ammesso al LOD più dettagliato. Questo spiega come 254 aggiornamenti di tessera abbiano prodotto 111.506 draw nel Mandato 24, circa 439 per aggiornamento.

### Prima cattura GPU

Showcase Palermo, Iris Xe, piano energetico Bilanciato, 960 × 540, 180 frame di warm-up e 2.000 campioni. Durate medie misurate tra timestamp consecutivi sul command buffer grafico.

| Intervallo | Tempo GPU medio |
|---|---:|
| Preparazione e culling | 0,020 ms |
| Atlante ombre | 0,018 ms |
| Avvio del render pass principale e cielo | 0,160 ms |
| Geometria della scena | 4,367 ms |
| Particelle | < 0,001 ms |
| Frame GPU complessivo | 4,564 ms |

La geometria occupa circa il 96% del tempo GPU in questa cattura. L'intervallo include il lavoro degli shader di superficie. Distinguere il costo dei triangoli da quello dello shading richiede ulteriori prove. Gli intervalli con poco lavoro includono l'overhead delle marcature.

La cattura conserva i tempi cronologici dei frame, i campioni GPU, la versione del driver, le risoluzioni, la modalità di presentazione, i frame in volo, l'hash del binario e la durata del processo. [Dati grezzi della cattura](benchmarks/mandato25/showcase-profile.json)

### Confronto della strumentazione disattivata

Cinque coppie alternate sullo stesso percorso, con un nuovo processo per esecuzione e 2.000 frame misurati dopo il warm-up. Mediane per binario.

| Misura | Baseline Mandato 24 | Diagnostica Mandato 25 disattivata |
|---|---:|---:|
| FPS medi | 180,40 | 179,97 |
| FPS nei 1% low | 35,08 | 44,63 |
| P99 | 11,86 ms | 10,80 ms |
| GPU media | 4,566 ms | 4,579 ms |

Il tempo GPU medio è vicino tra le due serie. Questo confronto precede le ottimizzazioni geometriche. Le mediane del candidato restano fuori dai tre obiettivi iniziali. [Baseline](benchmarks/mandato25/before.json) · [Candidato](benchmarks/mandato25/after.json)

### Baseline Palermo La Noce

Il commit locale `b8a8d6c` introduce la diagnostica. Il flight recorder della build Release ha acquisito i timestamp dal progetto reale sul portatile. È stata eseguita una cattura per modalità.

| Modalità | Frame | GPU media | Ombre | Geometria | Triangoli medi della scena |
|---|---:|---:|---:|---:|---:|
| Editor idle | 81 | 59,95 ms | 40,77 ms | 18,77 ms | 2.658.720 |
| Camera in movimento | 82 | 61,91 ms | 40,63 ms | 20,89 ms | 2.478.026 |
| Play In Editor | 68 | 71,33 ms | 38,90 ms | 31,62 ms | 2.496.059 |

Le ombre occupano il 68% del frame GPU in idle. Il numero di triangoli della tabella si riferisce ai disegni di scena e non comprende le ripetizioni per luce. [Cattura idle](benchmarks/mandato25/palermo-before/idle.json) · [Camera](benchmarks/mandato25/palermo-before/camera.json) · [Play In Editor](benchmarks/mandato25/palermo-before/pie.json) · [Immagine](benchmarks/mandato25/palermo-before/pie.png)
