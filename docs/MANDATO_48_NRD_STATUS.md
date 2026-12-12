# MANDATO 48 — NVIDIA NRD Status (`WS32`)

**Classificazione:** `BLOCKED`

## Verifica prerequisiti locali
- **NVIDIA NRD SDK**: non presente in ambiente locale.
- **MSVC C++ Build Tools / CMake**: non configurati per la compilazione nativa FFI delle librerie NRD C++.
- **Comportamento del renderer**: nessuna implementazione fittizia o wrapper simulato con nome NRD. Il renderer esegue il percorso nativo **SVGF temporale adattivo** con validazione geometrica (profondità, normali opposte, disocclusione, reset storia su camera cut / cambio FOV) e **DragonTemporal / TSR** per la ricostruzione spaziale-temporale.

## Input già pronti per futura integrazione NRD
- G-Buffer compatto (`normal`, `roughness`, `depth`, `entity_id`).
- Motion vectors screen-space (`RG16F`).
- Hit distance per raggi secondari e confidenza temporale.
- Segnali diretti/indiretti separati nei percorsi `eval_direct_split` e `ReSTIR DI`.

## Azione per sblocco futuro
Acquisire l'SDK ufficiale NVIDIA NRD (con relativa licenza), installare MSVC C++ Build Tools, collegare i binding FFI come feature Cargo opzionale (`--features nrd`) mantenendo SVGF nativo come fallback automatico.
