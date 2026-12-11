# Evidenze Mandato 37

Radice locale, esterna a Git: `D:/Storage/RedDragonEngine-Evidence/mandato37/`.

| Artefatti | Contenuto |
|---|---|
| `inventory-before.json`, `inventory-post-cook.json` | SHA-256 prima e dopo il cooking e metadata della libreria. |
| `skinning.csv`, `skinning/` | Repliche full quality del riuso input 36-F; non sono benchmark DragonGeometry. |
| `skinning-kernels.csv`, `skinning-kernels/` | Tre repliche alternate dei tre binari storici per localizzare la regressione compute. |
| `skinning-reuse.csv`, `skinning-reuse/`, `renderer-opt-in-after-skin.log` | A/B della sola lettura dei pesi e replica dei test GPU. |
| `spatial-rock-*`, `heritage/`, `district/`, `interior/` | Pacchetti privati standalone, report cooking, scene e camera. |
| `rock-enabled.*`, `rock-traditional.*`, `rock-image-difference.json` | Catture comparate e log Vulkan. |
| `rock-raster.csv`, `rock-sample-*` | 12 avvii per confronto legacy e foglie 32/64/128, validation spenta. |
| `heritage-rtx-fallback.*` | Fallback RTX Balanced live sul castello. |
| `stress-64-*`, `stress-64-image-difference.json` | Stress camera fissa con 64 istanze, asset unico e collisioni disabilitate. |
| `runtime-soak-smoke.*`, `runtime-soak.log`, `runtime-soak-summary.json` | Timer verificato con lo smoke test; stress Raster terminato a 24 min senza marker o PNG finale. |
| `runtime-soak-diagnostics-ok.*`, `runtime-soak-diagnostics-abort.*` | Cattura breve dopo il miglioramento diagnostico e log della prova di chiusura da console, inconcludente. |
| `workspace.log`, `renderer-opt-in.log`, `dragonvault-external.log` | Verifica automatizzata. |
| `continuity/`, `rtx36-continuity.log`, `motion36-continuity.log` | Prove 36-F sul renderer del 37: motion Raster e RTX dinamico. |

[CSV catture Raster](rock-raster.csv) · [CSV A/B skinning](skinning-reuse.csv).
