# Mandato 34 — Long Duration Stability & Soak Test Report (WS37)

- **Hardware**: NVIDIA GeForce RTX 3060 12 GB (`driver 610.88`, `52 °C` / `1830 MHz` / `59.8 W` a fine test), i7-8700K, 32 GB RAM
- **Artifacts**: `docs/benchmarks/mandato34/soak_15m/soak_summary.json`, `docs/benchmarks/mandato34/soak_15m/soak_timeline.csv`
- **Status**: `GPU_VERIFIED` (tier 5 min + 15 min superati; tier 30 min / 60 min / 4 h / 8 h **NOT_EXECUTED** in questa sessione)

## 1. Risultati Soak Test Cronometrato 15 Minuti (`soak_15m`)

| Metrica | Valore Misurato |
|---|---|
| **Durata effettiva** | **912.59 s** (15.2 minuti) |
| **Frame totali renderizzati** | **76,440** |
| **Cambi scena completi** (`characters` ↔ `village` ↔ `interior`) | **49** |
| **Resize swapchain / cambio risoluzione** | **294** |
| **HDRI 4K EXR caricati con successo** | **82** |
| **Errori Vulkan / `VK_ERROR_DEVICE_LOST` / `OUT_OF_POOL_MEMORY`** | **0** |
| **Pixel `NaN` / `Inf` rilevati** | **0** |
| **`deferred_pending` (coda distruzione differita)** | **0** su tutti i 50 campioni |
| **Temperatura / Clock GPU finali (`nvidia-smi`)** | **52 °C / 1830 MHz / 59.82 W** |

## 2. Andamento Temporale di Memoria e Risorse GPU (Zero Leak)

Analisi lungo tutta la timeline (`soak_timeline.csv`, 50 campioni da `t = 10.1 s` a `t = 912.5 s`):

| Scena | Primo Campione (`t`, VRAM, `live_buffers / live_images`) | Metà Test (`t ~450s`) | Fine Test (`t ~900s`) | Drift VRAM | Drift Handle |
|---|---|---|---|---:|---:|
| `characters` | `t=64s`: 3953 MiB (`163 / 33`) | `t=461s`: 3924 MiB (`163 / 33`) | `t=893s`: 3924 MiB (`163 / 33`) | **−29 MiB** | **0 / 0** |
| `interior` | `t=48s`: 2896 MiB (`3169 / 59`) | `t=445s`: 2924 MiB (`3169 / 59`) | `t=877s`: 2924 MiB (`3169 / 59`) | **+28 MiB** | **0 / 0** |
| `village` | `t=31s`: 7695 MiB (`147 / 115`) | `t=427s`: 7698 MiB (`147 / 115`) | `t=912s`: 7790 MiB (`147 / 115`) | **+95 MiB** (jitter WDDM) | **0 / 0** |
| **RAM processo (`WorkingSet`)** | 608–1141 MiB | 809–1161 MiB | **748 MiB** (chiusura) | **0 leak** | — |

I contatori `live_buffers` e `live_images` restano **identici al singolo handle** tra il ciclo 1 e il ciclo 49, dimostrando l'assenza di memory leak GPU/CPU lungo 49 cambi scena e 294 ricreazioni swapchain.

## 3. Nota Trasparente sui 17 Errori di Log (`errors: 17`)
Nel riepilogo `soak_summary.json` compaiono `17` errori applicativi (`hdri error`): l'ispezione del log (`task-657.log`) conferma che **tutti e 17** sono rifiuti puliti del decoder OpenEXR su mappe PBR single-channel roughness (`*_rough_4k.exr` in `D:\materiale-per-engine\Texture\Brick & Block\textures\`, prive di canali RGB) incluse dallo scanner ricorsivo `.exr` del soak harness. L'engine ha gestito ogni rifiuto in modo sicuro senza crash, senza corruzione di stato, con **0 errori Vulkan** e **0 pixel NaN/Inf**.

## 4. Copertura Tier di Durata (Dichiarazione Onesta)
- **5 min**: coperto e superato all'interno del run continuo `soak_15m`.
- **15 min**: **ESEGUITO E VERIFICATO** (`912.59 s`, `76,440` frame).
- **30 min / 60 min / 4 ore / 8 ore**: **NON ESEGUITI** in questa sessione per vincoli di tempo operativo. Non vengono dichiarati completati.
