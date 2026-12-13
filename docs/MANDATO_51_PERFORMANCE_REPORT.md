# MANDATO 51 — Performance & Benchmark Report

## Ambiente di misura
- **CPU:** Intel Core i7-8700K
- **GPU:** NVIDIA GeForce RTX 3060 12 GB
- **RAM:** 32 GB
- **OS / API:** Windows 11, Vulkan (build Release `engine-runtime.exe`, nessuna compilazione in parallelo)
- **Scena:** Palermo — Piazza Noce completa (69 mesh cooked, 1.000 tile città indicizzate, 72 collider attivi per 2.725.078 triangoli, 8 NPC, HUD DragonUI + minimappa GIS 2.200 strade)

## Risultati benchmark puliti (15 secondi per preset, 1080p)

| Preset illuminazione | Frame misurati | Durata | FPS medi | GPU Frame Time | Draw Call | Triangoli | VRAM (`device_local_mib`) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| **Anime Daylight** | 1.106 | 15,09 s | **73,3 FPS** | 13,25 ms | 68 | 2.756.803 | 915,95 MiB |
| **Anime Urban Neon** | 1.078 | 15,09 s | **71,4 FPS** | 13,57 ms | 68 | 2.756.803 | 915,95 MiB |
| **Anime Concert** | 1.081 | 15,10 s | **71,6 FPS** | 13,18 ms | 68 | 2.756.803 | 915,95 MiB |
| **Anime Rain** | 1.081 | 15,09 s | **71,6 FPS** | 13,87 ms | 68 | 2.756.803 | 915,95 MiB |

## Telemetria di stabilità (soak parziale)
- **Sessione soak registrata (`D:\rde-m51-evidence\soak.log`)**: 360,03 secondi continui (6 minuti), **22.404 frame** (~62,2 FPS medi durante compilazione di background), VRAM stabile da `980,08 MiB` a `978,77 MiB` (**zero memory leak**, zero crash).
- **Benchmark scalabilità engine (`ws86_and_ws87_dragon_ui_and_npc_scalability_benchmarks`)**: superato in 2,25 s (DragonUI 10k widget + NPC scalability).

## Note oneste
- L'obiettivo indicativo di 60 FPS stabili a 1080p su RTX 3060 è ampiamente superato (**71–73 FPS** senza frame generation).
- Il soak test completo di 60 minuti (`soak_seconds: 3600` in `D:\rde-m51-evidence\soak-view.json`) e la raccolta telemetria Vulkan Validation Layers restano pronti da eseguire in sessione dedicata non interrotta.
