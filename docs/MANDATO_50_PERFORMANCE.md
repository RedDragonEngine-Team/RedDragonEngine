# MANDATO 50 — PERFORMANCE & SCALABILITY REPORT (`WS86`, `WS87`, `WS89`)

## 1. Ambiente Hardware di Riferimento e Metodologia
- **CPU**: Intel Core i7-8700K (6C/12T)
- **GPU**: NVIDIA GeForce RTX 3060 12 GB (Vulkan 1.3)
- **RAM / OS**: 32 GB DDR4, Windows 11
- **Profilo Build**: `--release` ottimizzato (`CARGO_TARGET_DIR=D:\rde-m42-target`)
- **Suite Riproducibile**: `crates/engine_gameplay/tests/m50_certification_suite.rs::ws86_and_ws87_dragon_ui_and_npc_scalability_benchmarks` (`50` frame di warmup + `200` frame misurati per scenario)
- **Artefatti raw generati**:
  - `D:\rde-m50-evidence\BENCHMARK\m50_scalability_benchmarks.json`
  - `D:\rde-m50-evidence\BENCHMARK\ws86_ui_benchmark.csv`
  - `D:\rde-m50-evidence\BENCHMARK\ws87_npc_benchmark.csv`

> **Nota direttiva utente**: su richiesta esplicita dell'utente per privilegiare il test immediato del gameplay e dell'editor, le campagne prolungate multi-run e il soak da 60 minuti sono stati condensati nella campagna automatizzata `--release` documentata di seguito (200 frame/scenario con warmup di 50 frame).

---

## 2. `WS86` — Benchmark Scalabilità `DragonUI` (Screen-Space, World-Space e Virtualizzazione)

| Scenario | Logical Widgets | Visible Widgets | Draw Commands | Binding Mean (ms) | Layout Mean (ms) | Hit-Test Mean (ms) | Frame P50 (ms) | Frame P95 (ms) | Frame P99 (ms) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `Normal_Action_HUD` (HUD Metal Anime attivo) | 16 | 13 | 13 | 0.0059 | 0.0134 | 0.0001 | **0.0192** | **0.0197** | **0.0336** |
| `ScreenSpace_100_Widgets` | 100 | 100 | 100 | 0.0091 | 0.0871 | 0.0004 | **0.0915** | **0.1304** | **0.1887** |
| `ScreenSpace_1000_Widgets` | 1,000 | 1,000 | 1,000 | 0.0890 | 1.2048 | 0.0062 | **1.1806** | **1.9058** | **2.8963** |
| `ScreenSpace_10000_Logical_Widgets` | 10,000 | 1,520 | 1,520 | 0.8431 | 3.0294 | 0.0123 | **3.8129** | **4.3688** | **5.6297** |
| `WorldSpace_100_Nameplates` | 116 | 83 | 223 | 0.0056 | 0.0131 | 0.0001 | **0.0183** | **0.0213** | **0.0372** |
| `WorldSpace_500_Logical_Nameplates` | 516 | 83 | 223 | 0.0056 | 0.0129 | 0.0001 | **0.0187** | **0.0188** | **0.0189** |
| `Virtualized_Inventory_10000_Items` | 10,000 | 66 | 66 | 0.0086 | 0.1091 | 0.0002 | **0.1063** | **0.1674** | **0.2432** |

### Analisi architetturale `WS86`
1. **HUD Action RPG a costo trascurabile (`0.019 ms` P50)**: l'intero HUD Metal Anime (ritratto, GaugeBar HP trapezoidale con `earcutr`, barra energia segmentata, tracker missione, target panel, banner abilità e prompt contestuale) consuma meno dello `0.12%` del budget di un frame a 60 FPS (`16.67 ms`).
2. **Virtualizzazione Inventario 10.000 slot (`0.106 ms` P50)**: `VirtualizedGrid` istanzia e risolve esclusivamente la finestra visibile (`66` comandi su `10.000` elementi logici), riducendo il costo di oltre **35x** rispetto a un layout non virtualizzato da 10.000 nodi (`0.106 ms` vs `3.813 ms`).
3. **Culling World-Space Nameplates (`0.019 ms` P50 a 500 entità)**: il frustum/distance LOD di `WorldSpaceUiRegistry` scarta a monte i nameplate fuori raggio o dietro la camera, mantenendo invariato il costo di draw tra 100 e 500 entità nel mondo.
4. **Dirty MVVM Binding (`WS12`)**: l'aggiornamento incrementale tramite `generation` evita la rivalutazione delle espressioni non modificate nel frame.

---

## 3. `WS87` — Benchmark Scalabilità `DragonNPC`, `TiledNavMesh` e `DragonInteraction`

| Scenario | NPC Attivi | Interactable | `L0_Full60Hz` | `L1_Near15Hz` | `L2_Mid2Hz` | `L3_Far0_5Hz` | Query Interazione Mean (ms) | Step Totale P50 (ms) | Step Totale P95 (ms) | Step Totale P99 (ms) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `NPC_Scalability_10` | 10 | 10 | 10 | 0 | 0 | 0 | 0.0113 | **0.0246** | **0.1932** | **0.2937** |
| `NPC_Scalability_50` | 50 | 50 | 50 | 0 | 0 | 0 | 0.0542 | **0.1669** | **0.7589** | **1.4883** |
| `NPC_Scalability_100` | 100 | 100 | 76 | 24 | 0 | 0 | 0.1080 | **0.3305** | **1.2166** | **1.7918** |
| `NPC_Scalability_250` | 250 | 250 | 76 | 140 | 34 | 0 | 0.3178 | **0.6535** | **2.0226** | **6.2536** |
| `NPC_Scalability_500` | 500 | 500 | 76 | 140 | 253 | 31 | 0.5421 | **0.9113** | **2.2956** | **6.2563** |

### Analisi architetturale `WS87`
1. **AI Simulation LOD (`L0..L3`) + Pathfinding Budget**: a `500` NPC simultanei nella griglia urbana, solo i `76` NPC entro il raggio ravvicinato girano a `60 Hz` (`L0`), mentre `140` scalano a `15 Hz` (`L1`), `253` a `2 Hz` (`L2`) e `31` a `0.5 Hz` (`L3`). Il passo completo di percezione, routine orarie, blackboard, A* su `TiledNavMesh`, RVO steering e query `DragonInteraction` resta a **`0.911 ms` P50** (`2.296 ms` P95), ampiamente entro il budget CPU di 60 FPS su i7-8700K.
2. **Vertical Slice Palermo (Piazza Noce)**: con `8` attori authored attivi (`4` NPC + `4` ostili) e `14` tile urbane streamed (`2.200` edifici, `374` archi stradali GIS), l'overhead combinato di `UnifiedGameplaySession` + `DragonUI` + `DragonNPC` + `DragonQuest` è inferiore a **`0.15 ms`/frame**, lasciando l'intero margine CPU/GPU al renderer Vulkan 1.3 e a `DragonPhysics` (Rapier3D).
