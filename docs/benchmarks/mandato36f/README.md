# Evidenze Mandato 36-F

Radice persistente fuori Git: `D:/Storage/RedDragonEngine-Evidence/mandato36f/`.

| File o directory | Contenuto |
|---|---|
| `baseline-d553eb8.exe`, `baseline/`, `baseline.csv` | Binario 36-E, tre repliche 36-D/E a 250, 36-E a 500, e tre coppie RTX refit/rebuild. |
| `captures/rtx-normal-fallback/`, `captures/rtx-reflection/` | JSON di confronto analitico, PNG di fallback CPU, riflessione A/B/A di mesh fuori camera. |
| `captures/rtx-final/`, `captures/gpu-assisted-final/` | Sequenze A/B/A e confronti regionali per riflesso, ombra e GI; Core/Sync e GPU-assisted in run separati. |
| `captures/remy-rtx-timings/` | 24 frame Balanced, dati GPU disaggregati; relativa validation in `remy-rtx-timings.log`. |
| `captures/gltf-morph-raster/`, `captures/gltf-morph-rtx/`, `fixture/` | Sequenze, pesi campionati frame per frame e glTF generato senza asset terzi. |
| `captures/motion/` | 16 casi di motion Raster con dump `.rgba16f` e PNG. |
| `captures/motion-resize/`, `captures/motion-source-final/` | 19 casi Raster con riuso posa, trasformazioni indipendenti e resize fisico. |
| `captures/motion-camera-reference/`, `motion-camera-only.log` | 20º caso camera-only nel resolve; il log della prima replica fallita conserva l'errore di indice del riferimento. |
| `captures/rtx-normal-maps/`, `captures/rtx-secondary/` | Normal map reale confrontata con reference CPU e contributo del secondo set sul joint 270. |
| `captures/source-sharing-validated/`, `captures/gltf-tangent-source/` | Riuso input immutabili e delta tangent preservate dall'importatore. |
| `arena-{raster,rtx}.{png,log}`, `sandbox-{raster,rtx}-final.{png,log}` | Standalone Combat & Crowd Sandbox a 50/100 e 10/50 NPC. |
| `morph-standalone.{png,log}`, `fixture-final/runtime/` | Progetto synthetic standalone con tre primitive guidate da track morph. |
| `editor-direct.log` | Apertura del progetto Combat & Crowd nell'editor con Vulkan; non qualifica PIE. |
| `rtx-gpu-assisted.log` | Prova GPU-assisted: nessun errore, warning della layer conservati (impostazioni e costo strumentazione). |
| `workspace-complete.log`, `renderer-opt-in-complete.log`, `dragonvault-external-complete.log`, `assets-final.json` | Suite, Vulkan validation e inventario verificato dei 15 originali. |
| `captures/gltf-morph-defaults/`, `morph-defaults-standalone.{png,log}`, `import-transforms.log` | Default by-node, replay nello standalone e trasformazione dei delta nel test di import. |
| `captures/raster-soak/soak.ndjson`, `raster-soak-summary.json`, `raster-soak.log` | Soak Raster troncato a 28:55, non qualificato come 30 min. |

[CSV baseline compatto](baseline.csv) · [Rapporto](../../MANDATO_36F_TECHNICAL_REPORT.md) · [Handoff](../../MANDATO_36F_HANDOFF.md).
