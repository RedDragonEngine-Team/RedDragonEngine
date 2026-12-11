# Mandato 36-B — Execution tracker

Data: 2026-12-11. Branch: `mandato-36b`. Base: `2e6e03d76516b5935debcb001058e67f72b4bd40`.

| Milestone / workstream | Stato | Evidenza o lavoro residuo |
|---|---|---|
| M0 — WS00–03, 05–07 | `IMPLEMENTED_AND_TESTED` per audit, branch e continuità; `PARTIAL` per feature probe SDK | [Audit workstation](MANDATO_36B_INITIAL_AUDIT.md) e [matrice M36](MANDATO_36B_M36_CONTINUITY_REPORT.md). Validation layer Khronos non rilevata. |
| M0 — WS04, 08 | `PARTIAL` | DDC core/runtime configurabile e scritture atomiche; baseline AA/Remy, skinning CPU sintetico, Raster/RTX su scene locali sostitutive e Path Tracer. Mancano startup, streaming a budget e misure cold/warm per l'intero caricamento scene; eviction non centralizzata. |
| M0 — WS09 | `IMPLEMENTED_AND_TESTED` | `305548a`: tre failure comuni risolte. 13 test DragonVault passano fuori repo, suite `engine_assets` verde. |
| M0 — WS10–15 | `PARTIAL` | Quattro root, 15 GLB in sola lettura. Manifest locale e report CLI disponibili. Il tool non è l'Asset Source Manager integrato; scansione incrementale, mapping locale usabile dall'editor, coverage visiva e licenze aperti. |
| M1 — WS16–26, 39–45 | `PARTIAL`, compute WS39/43 `EXPERIMENTAL` | [Binding e audit personaggi](MANDATO_36B_CHARACTER_VALIDATION.md), [parità numerica LBS compute vs CPU](MANDATO_36B_GPU_SKINNING_REPORT.md). Import `KHR_materials_pbrSpecularGlossiness`, verifica animata su più rig, morph e integrazione GPU/motion vector restano da chiudere. Il corpus locale non include clip o morph. |
| M2 — WS46–54 | `PARTIAL` | Baseline locale AA con immagini e metriche; nessun miglioramento del renderer attribuito a 36-B in questa fase. Mancano motion compensation, riferimenti e integrazione SDK/upscaler verificata. |
| M3 — WS27–38, 82–85 | `PARTIAL` — continuità M35/M36 | Sistemi ereditati da verificare tramite demo interattive, test realistici, fisica e integrazione editor. |
| M4 — WS55–63 | `PARTIAL` — continuità M35/M36 | Shader e modelli ereditati; validazione visiva e RTX dinamico non dimostrati su questa workstation. |
| M5 — WS64–81 | `PARTIAL` — continuità M35/M36 | Audit del percorso ereditato; visibilità, streaming sparso, parità e benchmark su scene reali ancora aperti. |
| M6 — WS86–94, 100–106 | `PARTIAL` | DragonVault discovery corretta; workflow di authoring, demo e test di persistenza ancora aperti. |
| M7 — WS95–99, 107–119 | `PARTIAL`; WS108 `BLOCKED_BY_DEPENDENCY` per validation layer | Workspace debug: 740 passati, 26 ignorati; 26 renderer opt-in passati separatamente. Soak, regression gate, percorso end-to-end, benchmark comparativi e report finale da completare. |

Dettagli tecnici e stato di ripresa: [agent handoff](MANDATO_36B_AGENT_HANDOFF.md).
