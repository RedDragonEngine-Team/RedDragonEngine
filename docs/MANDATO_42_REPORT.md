# Mandato 42 | Stato tecnico e consegna parziale

**12 dicembre 2026 · RTX 3060 · Vulkan · verifica aperta**

Il miglioramento più netto riguarda i valori che arrivano al compositore. Nel percorso Lit con resolve, una superficie emissiva a 256 arriva al buffer di scena a 256. In un ambiente bianco uniforme, il metallo più ruvido rifletteva appena il 45% del valore atteso. Dopo la correzione GGX restituisce circa il 100%. Questi due test isolano errori fisici specifici. La qualità fotografica di un intero appartamento resta da dimostrare.

## Dove si trova il lavoro

- Worktree dedicato `D:\RedDragonEngine-M42`, branch `feature/mandato-42-extreme-photorealism`, base M41 `138b8a468f2d5f62e3b4af99a4a936c4abc2649d`.
- Misure, EXR, PNG, sequenze, log e binari sotto `D:\rde-m42-evidence`. I percorsi delle prove in questi documenti sono relativi a quella cartella.
- Commit locali. Nessun merge, push o intervento sugli asset sorgenti. I materiali di prova vengono modificati in memoria.

## Registro delle modifiche

| Commit | Intervento | Prova da aprire |
|---|---|---|
| 751dedd | Inquadratura interna glTF, bounds trasformati, misure wall time | baseline e controlled |
| 5953b14 | Scena e storia floating point, trasformazione display finale, lettura EXR | hdr |
| e8d9240 | Dati materiali MRT, SSR con sostituzione IBL, rimbalzo vicino, blocker search, interruttori editor | matched, noSSR, noGI, full |
| 8e79468 | Compensazione GGX e miscela dei lobi anche nel path tracer | furnace.json |
| fdcb119 | Dispatch statico XeSS, inizializzazione HDRI RTX differita, acquisizioni continue e scene di calibrazione | xessRoom.log, sequence, reference |

## Prestazioni osservate

Soggiorno con camera interna, profilo High, build dev, 120 campioni per risoluzione. La mediana GPU copre l'intervallo delle query grafiche. Il frame rate deriva dal tempo delle chiamate di rendering. Le misure sono riferite al checkpoint di sviluppo registrato nei JSON.

| Risoluzione | GPU p50 ms | Frame/s wall |
|---|---:|---:|
| 1280 × 720 | 3,81 | 121,91 |
| 1920 × 1080 | 7,34 | 79,05 |
| 2560 × 1440 | 12,35 | 53,51 |
| 3840 × 2160 | 24,84 | 29,51 |

A 1080p la base controllata M41 ha prodotto 79,28 frame/s. Lo scarto è troppo piccolo per sostenere un guadagno. Il test Hybrid a 720p ha prodotto 43,20 frame/s, con submit separati fuori dall'intervallo GPU. Concorrenza, cache, compilazione, culling e carico della macchina variano tra esecuzioni. Servono ripetizioni isolate in release.

## Come leggere la consegna

La [matrice](MANDATO_42_LIVE_FEATURE_MATRIX.md) descrive i 36 ambiti. L'[audit](MANDATO_42_RENDERING_FORENSIC_AUDIT.md) distingue i percorsi effettivi. Le prove sono separate per [HDR](MANDATO_42_HDR_PIPELINE_VALIDATION.md), [luce](MANDATO_42_LIGHT_TRANSPORT_REPORT.md), [materiali](MANDATO_42_MATERIAL_VALIDATION.md), [reference](MANDATO_42_REFERENCE_COMPARISON.md), [SDK](MANDATO_42_SDK_INTEGRATION_REPORT.md), [immagini](MANDATO_42_VISUAL_COMPARISONS.md), [sequenze](MANDATO_42_TEMPORAL_QUALITY_REPORT.md) e [stabilità](MANDATO_42_STABILITY_REPORT.md). Le [limitazioni](MANDATO_42_REMAINING_LIMITATIONS.md) fissano le precedenze per la prossima iterazione.

**Decisione di integrazione** — Tenere il branch separato. Restano aperti la continuità HDR tra percorsi, il trasporto fuori schermo, la stabilità temporale e la copertura dei costi per pass. Nessuna equivalenza dimostrata con motori commerciali.
