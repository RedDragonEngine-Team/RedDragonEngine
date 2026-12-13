# MANDATO 51 — Regression & Automated Tests Report

## Risultati delle suite automatiche Release (post-fix M51)

Comando eseguito con `CARGO_TARGET_DIR=D:\rde-m42-target` in profilo `--release`:

| Suite / Crate | Comando | Risultato | Note |
| --- | --- | --- | --- |
| **M50 Certification Suite** | `cargo test --release -p engine_gameplay --test m50_certification_suite` | **2 / 2 PASS** (2,25 s) | Copre tutti i 29 scenari WS88 + benchmark scalabilità WS86/WS87 |
| **Engine Gameplay** | `cargo test --release -p engine_gameplay --lib` | **162 / 162 PASS** | Combat, targeting, quest, dialoghi, NPC, save/load, `m50_unified_session` |
| **Engine UI (DragonUI)** | `cargo test --release -p engine_ui --lib` | **43 / 43 PASS** (0,14 s) | Include `fitted_canvas` (8 aspect ratio), `overlapping_nameplates`, 10k widget |
| **Engine Animation** | `cargo test --release -p engine_animation --lib` | **27 / 27 PASS** (0,02 s) | Retargeting, IK, root motion, compression, ABP, socket lookup |
| **Engine Audio** | `cargo test --release -p engine_audio --lib` | **PASS** | Mixer, MetaSound, spatial audio |
| **Engine Render (Lighting)** | `cargo test --release -p engine_render lighting_presets` | **2 / 2 PASS** (0,00 s) | Tutti i 22 `DirectionalLightingPreset` (inclusi gli 11 Anime) + 7 mood |
| **Engine Runtime** | `cargo test --release -p engine_runtime --bin engine-runtime` | **4 / 4 PASS** (0,02 s) | Physics colliders, video settings, VFX sockets & BeginPlay ordering |

## Note su doc-test workspace
In una precedente esecuzione parallela (`workspace-retry.log`), `-p engine_ai --doc` e `-p engine_scripting --doc` hanno fallito per `extern location for engine_gameplay does not exist` dovuto a concorrenza sul target dir condiviso. Tutti gli unit test e integration test dei crate core sono verdi (0 fallimenti).
