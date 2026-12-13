# MANDATO 51-P — Performance & Stability Report

## Hardware & Build
- **CPU:** Intel Core i7-8700K | **GPU:** NVIDIA GeForce RTX 3060 12 GB | **RAM:** 32 GB | **OS/API:** Windows 11, Vulkan Release (`engine-runtime.exe`)

## Confronto prestazioni Remy (M51) vs Salvo Meshy (M51-P) a 1080p

| Configurazione / Preset | Frame (15s) | FPS Medi | GPU Frame Time | Draw Call | Triangoli scena | VRAM (`device_local_mib`) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| **Remy M51 — Anime Daylight** | 1.106 | 73,3 FPS | 13,25 ms | 68 | 2.756.803 | 915,95 MiB |
| **Salvo Meshy M51-P — Anime Daylight** | 1.092 | **72,4 FPS** | **12,94 ms** | **62 (-6)** | 2.731.607 | **879,43 MiB (-36,5 MiB)** |
| **Remy M51 — Anime Concert** | 1.081 | 71,6 FPS | 13,18 ms | 68 | 2.756.803 | 915,95 MiB |
| **Salvo Meshy M51-P — Anime Concert** | 1.100 | **72,9 FPS** | **12,82 ms** | **62 (-6)** | 2.731.607 | **880,74 MiB (-35,2 MiB)** |

## Stabilità & Regressioni
- **Obiettivo >= 60 FPS a 1080p:** ampiamente superato (**72,4–72,9 FPS** con ~12,8 ms GPU e 0 crescita VRAM).
- **Test automatici:** `engine_assets` **69/69 PASS**, `engine_runtime` **4/4 PASS**, `engine_editor` `cargo check --release` **OK (0 errori)**.
