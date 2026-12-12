# MANDATO 41 — WS30 Temporal Quality Validation Report

Validate **3 sequenze temporali reali da 120 frame ciascuna** (`360` frame totali) a **1920×1080** sul renderer Vulkan realtime (`RasterAa::Taa`, YCoCg variance clipping, Karis weighting, closest-depth velocity dilation, FidelityFX-style CAS, SSR beauty attivo). Keyframe salvati in `D:\rde-m41-evidence\frame_sequences\`.

| Sequenza | Scena | Frame | Moto | GPU p50 (ms) | GPU p99 (ms) | Keyframes Salvati |
|---|---|---:|---|---:|---:|---:|
| `seq1_living_room_slow_orbit` | `modernlivingroom.glb` (2,44M tris) | 120 | Orbita lenta camera | **0.687** | 9.134 | 5 (`f000, f030, f060, f090, f119`) |
| `seq2_stone_house_fast_pan` | `Cozy Stone Village House.glb` (14,27M tris) | 120 | Pan rapido camera | **9.853** | 68.998 | 5 (`f000, f030, f060, f090, f119`) |
| `seq3_reflective_showroom_dynamic` | Reflective Showroom + luci dinamiche | 120 | Orbita + punto luce mobile | **7.251** | 61.115 | 5 (`f000, f030, f060, f090, f119`) |

## Osservazioni & Classificazione Artefatti
- **Zero crash, zero NaN/Inf, zero disocclusion blowout** nei 360 frame temporali.
- I picchi p99 in `seq2`/`seq3` corrispondono esclusivamente ai 5 frame in cui `flush_frame_captures()` sincronizza il readback PNG su disco (separato dai benchmark p50 senza cattura).
- L'aggiornamento a **CAS** in `raster_resolve.wgsl` riduce il ringing sui bordi ad alto contrasto rispetto al precedente unsharp mask lineare.
