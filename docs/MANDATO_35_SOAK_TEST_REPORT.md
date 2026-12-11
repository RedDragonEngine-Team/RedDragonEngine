# MANDATO 35 — Soak Test Report (`WS45`)

## 1. Sommario Esecutivo e Scope Reale

Il soak test sul binario finale post-revisione (`WS47`) è stato avviato come run continuo da 60 minuti (`dragon_graphics_ultimate.exe --mandato35 soak --tag soak_60m --minutes 60 --user-assets-dir "D:\materiale-per-engine"`) ed è stato **interrotto anticipatamente su richiesta esplicita dell'utente a `880,8 s` (~14,7 minuti)** per necessità di spegnimento della macchina.

- **Milestone completate in questa sessione**:
  - **5 minuti (`>= 300 s`)**: **COMPLETATA** (`0` errori applicativi, `0` errori Vulkan, `0` NaN/Inf).
  - **~14,7 minuti (`880,8 s`)**: **COMPLETATA** (`24.696` frame continui, `0` errori).
- **Milestone NON completate / interrotte**:
  - **15 minuti** (mancavano ~19 secondi al momento dell'interruzione), **30 minuti**, **60 minuti**, **2 ore**, **4 ore**: **NON COMPLETATE** in questa sessione (dichiarate apertamente come parziali/non eseguite).

---

## 2. Configurazione e Workload Eseguito

Durante gli **880,8 secondi** di esecuzione continua il test ha alternato automaticamente:
- **Scene reali e showcase**: `characters`, `village` (`Cozy Stone Village House.glb`), `industrial_product` (scansioni fotogrammetriche Quixel 1M-tri/8K), `interior` (`modernlivingroom.glb`).
- **Operazioni dinamiche**:
  - `21` cambi scena completi (`scene_switches`)
  - `48` caricamenti/switch HDRI (`hdri_loads`)
  - `126` resize viewport/swapchain (`resizes`)
  - `42` modifiche live ai materiali (`mat_edits`)
  - `85` operazioni dinamiche su istanze TLAS (`dyn_inst_ops`)

---

## 3. Risultati Misurati (`soak_soak_60m_timeline.csv`)

Evidenza: `docs/benchmarks/mandato35/Soak/soak_soak_60m_timeline.csv` (43 campioni registrati da `23,3 s` a `880,8 s`).

| Metrica | Valore Iniziale (`23,3 s`) | Valore Finale (`880,8 s`) | Esito |
| :--- | ---: | ---: | :--- |
| **Frame Totali** | 196 | **24.696** | PASS |
| **Cambi Scena** | 0 | **21** | PASS |
| **Errori Applicativi (`app_errors`)** | 0 | **0** (vs `17` nel Mandato 34) | **RISOLTO** |
| **Errori Vulkan (`vk_errors`)** | 0 | **0** | PASS |
| **Pixel NaN / Inf (`nan_inf`)** | 0 | **0** | PASS |
| **Device Lost** | 0 | **0** | PASS |
| **Deferred Destruction Pending** | 0 | **0** | PASS |
| **VRAM (`characters` / `village`)** | 3.415 MiB (`characters`) | 3.687 MiB (`characters`) / 3.274 MiB (`village`) | Stabile |
| **RAM Working Set** | 589 MiB (`characters`) | 1.154 MiB (`village`) | Stabile |

### Analisi Stabilità e Risoluzione Errori Mandato 34
1. **Zero Errori Applicativi (`0` vs `17` in M34)**: la nuova classificazione semantica degli asset (`crates/engine_assets/src/semantic_classifier.rs`) e il decoder OpenEXR flat-layer (`Y:HALF` / `RGB`) hanno eliminato completamente i 17 errori di caricamento EXR che si verificavano durante il soak test del Mandato 34.
2. **Stabilità Risorse GPU**: i contatori `deferred_pending` sono rimasti a `0` a ogni checkpoint e i live handles (`live_buffers`, `live_images`, `blas_unique`, `tlas_instances`) sono tornati ai valori attesi ad ogni ciclo di ritorno sulla stessa scena (`village`: `201` buffer, `109` immagini, `60` BLAS, `491` istanze).

---

## 4. Limiti Dichiarati

- Poiché il run è stato fermato a `880,8 s` (~14,7 minuti), questo report certifica la stabilità continua su **~14,7 minuti** (`> 5m`), ma **non** dichiara assenza assoluta di leak su durate di 30m, 60m, 2h o 4h.
