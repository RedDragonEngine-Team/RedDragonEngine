# MANDATO 12 — REPORT FINALE: NEXT-GENERATION ENGINE ARCHITECTURE, DEVELOPER EXPERIENCE, COMPOSITION, CODE REDUCTION & RAPID GAME CREATION

**Data**: 2026-12-09  
**Branch**: `modifiche-marco` (base Mandato 11E `57efe09`)  
**Hardware di test**: Laptop 11th Gen Intel Core i5-1145G7 (4C/8T), 15.73 GB RAM, Intel(R) Iris(R) Xe Graphics (Driver `32.0.101.7088`, Vulkan 1.3), Windows 11, `rustc 1.100.1`.

---

## 1. Audit Architetturale & Inventario del Workspace (§3–§6)

| Crate | File `.rs` | LOC | Livello Architetturale | Plugin-Free Build |
|---|---:|---:|---|---|
| `engine_core` | 37 | ~15,050 | Level 1 — Core Kernel (0 dipendenze interne) | Sì (headless <1ms) |
| `engine_assets` | 12 | ~4,900 | Level 2 — Asset Import, DDC & Interchange | Sì |
| `engine_audio` | 20 | ~5,701 | Level 2 — Audio & MetaSound DSP | Sì |
| `engine_animation` | 20 | ~6,128 | Level 2 — Skeleton, IK, ABP, Compression | Sì |
| `engine_physics` | 23 | ~9,114 | Level 2 — Rapier3D, XPBD, SI Materials, Destruction | Sì |
| `engine_ui` | 11 | ~3,838 | Level 2 — CommonUI & Input Bridge | Sì |
| `engine_world` | 37 | ~18,841 | Level 2 — Terrain, PCG, Geospatial, Streaming | Sì |
| `engine_render` | 40 | ~18,360 | Level 2 — Vulkan 1.3 GPU-Driven MDI + Persistent Scene | Sì |
| `engine_gameplay` | 49 | ~25,520 | Level 3/4/7 — Unified `GameSession`, Gameplay, High-Level Builders & 10 Demos | Sì |
| `engine_scripting` | 16 | ~11,179 | Level 4 — Blueprint 2.0 Register VM & Graph | Sì |
| `engine_ai` | 10 | ~5,111 | Level 5/7 — MCP Server & AI Tooling | Sì |
| `engine_runtime` | 3 | ~2,169 | Level 3 — Standalone Runtime (**13.88 MB** `--release --no-default-features`) | **PASS** |
| `engine_cli` | 29 | ~9,567 | Level 11 — CLI, Benchmarks, Scaffolder | **PASS** |
| `engine_editor` | 101 | ~70,925 | Level 11 — UE5-Style Authoring Editor | **PASS** |
| `plugin_prerendered_bg` | 1 | 618 | Level 6 — Optional Plugin | Opzionale (`dep:`) |
| `plugin_survival_horror` | 9 | 3,051 | Level 6 — Optional Plugin | Opzionale (`dep:`) |

---

## 2. Correzioni di Correttezza `RenderChangeJournal` & Riduzione Codice Morto (§6, §44)

1. **Propagazione gerarchica parent → discendenti (`crates/engine_core/src/world.rs`)**:
   - `World::set_transform` e `World::get_mut` ora propagano automaticamente il flag dirty nel `RenderChangeJournal` a tutti i discendenti di un'entità parent spostata, eliminando qualsiasi rischio di figli stantii nella Persistent Render Scene (verificato da `render_change_journal_propagates_parent_transform_to_descendants`).
   - `World::split_entities_and_typed` ora marca `mark_full_rebuild()` sul journal così nessuna modifica bulk può mai aggirare il change tracking.
2. **Invalidazione automatica mesh & materiali (`asset_registry.rs`, `material.rs`, `render_frame.rs`)**:
   - Aggiunto `AssetRegistry::mesh_version()` (incrementato su ogni `register_mesh`, `register_mutable_mesh`, `with_mesh_mut`): quando una mesh viene modificata o ricaricata (hot reload), `RenderSceneCache` azzera automaticamente `cached_mesh_bounds` e aggiorna gli AABB.
   - `RenderSceneCache` controlla ora `MaterialLibrary::revision()` invece di `mats.len()`: modificare colore/roughness di un materiale esistente in Editor aggiorna immediatamente il frame successivo.
3. **Codice morto rimosso**:
   - Eliminata la vecchia struct `DrawItem` da `crates/engine_render/src/vulkan_renderer.rs` (sostituita integralmente da `PersistentDrawItem`).

---

## 3. Composizione, Capability System & High-Level Rapid Development API (§10–§20, §26, §33)

- **`CapabilitySet` (`crates/engine_core/src/capabilities.rs`)**: bitmask compatta da **4 byte** (`u32`, zero allocazioni heap) attaccata a `Entity` (`#[serde(default)]`, retrocompatibile con tutti i JSON esistenti) con 17 contratti funzionali (`DAMAGEABLE`, `HEALABLE`, `INTERACTABLE`, `EQUIPABLE`, `COLLECTIBLE`, `USABLE`, `DRIVABLE`, `CONTROLLABLE`, `DESTRUCTIBLE`, `CARRYABLE`, `OPENABLE`, `LOCKABLE`, `CLIMBABLE`, `TALKABLE`, `ANIMATABLE`, `SAVEABLE`, `OFFENSIVE`).
- **`UnifiedApiRegistry` (`crates/engine_core/src/capabilities.rs`)**: catalogo autorevole delle operazioni ad alto livello (id, parametri, capability richieste, undo, disponibilità runtime/editor) che alimenta Editor, CLI, MCP e documentazione.
- **High-Level Builders (`crates/engine_gameplay/src/builders.rs`)** — zero codice runtime duplicato, zero overhead per-frame:
  - `GameAppBuilder` (Level 1 `.minimal(name).build()` → Level 2 `.with_mode().with_pacing().with_plugin()`)
  - `ObjectBuilder` (`.from_preset()`, `.mesh()`, `.at()`, `.scale()`, `.dynamic_body()`, `.static_collider()`, `.capability()`, `.component()`)
  - `CharacterBuilder` (`.third_person_player()`, `.npc()`, `.enemy()`, species-agnostic)
  - `VehicleBuilder` (`.new(name, VehicleKind::Sedan).at(pos).spawn(&mut app)`)
  - `PresetLibrary` (8 preset dichiarativi ispezionabili: personaggi, veicoli, prop distruttibili, porte, armi)
  - `GameplayApi` (singola risoluzione autorevole basata su `CapabilitySet`: `apply_damage`, `interact`, `enter_vehicle`, `exit_vehicle`, `save_world_json`, `load_world_json`)

---

## 4. 10 Progetti Dimostrativi di Sviluppo Rapido & Benchmark di Produttività (§41–§42)

Tutti e **10 i giochi dimostrativi obbligatori** in `crates/engine_gameplay/src/rapid_game_demos.rs` compilano e passano (**10/10 in 0.04s**) usando esclusivamente le API generiche di Mandato 12:

| # | Genere Dimostrativo | Test Automatico | Righe (Prima — Manuale) | **Righe (Dopo — Mandato 12)** | Riduzione |
|---:|---|---|---:|---:|---:|
| 1 | Movimento minimale & collisioni | `demo_01_minimal_movement_and_collision` | ~45 | **7** | **-84%** |
| 2 | Third-person action game | `demo_02_third_person_action_game` | ~65 | **6** | **-91%** |
| 3 | Picchiaduro (punch & kick distinti) | `demo_03_fighting_game_punch_and_kick` | ~80 | **10** | **-88%** |
| 4 | Gioco di guida (mount/exit veicolo) | `demo_04_driving_game` | ~60 | **7** | **-88%** |
| 5 | Survival horror (inventario, porta, save) | `demo_05_survival_horror` | ~75 | **8** | **-89%** |
| 6 | Città generata proceduralmente (25 edifici) | `demo_06_procedural_city` | ~55 | **13** | **-76%** |
| 7 | Abilità energetiche (capability offensiva) | `demo_07_energy_abilities` | ~60 | **6** | **-90%** |
| 8 | Simulazione NPC & traffico (10 NPC + 4 auto) | `demo_08_npc_and_traffic` | ~70 | **9** | **-87%** |
| 9 | Ambiente distruttibile (vetro a 0 HP) | `demo_09_destructible_environment` | ~50 | **4** | **-92%** |
| 10 | Menu, dialoghi & persistenza save/load | `demo_10_menu_dialogue_and_persistence` | ~65 | **8** | **-88%** |

---

## 5. Build Minimale, Performance & Limitazioni Dichiarate (§34, §45, §48, §51)

- **Build Minimale Plugin-Free (`engine_runtime --release --no-default-features`)**: **`13.88 MB`**, zero warning.
- **`engine_editor --no-default-features`** & **`engine_cli --no-default-features`**: **PASS**.
- **Performance 11E preservate integralmente**: tutte le ottimizzazioni 11–11E (`31.11 FPS` su 100k entità statiche, `139.54 FPS` su scena urbana sintetica, `9` draw call, `culling_parity_delta = 0`, `649 MiB/s` staging ring) sono intatte e ulteriormente protette dalle correzioni §44.
- **Limitazioni dichiarate onestamente**:
  1. **Vulkan Validation Layers (`RDE_VK_VALIDATION=1`)**: LunarG Vulkan SDK non installato su questo portatile (`validation_layers_active: false`) — validazione layer **non verificata** localmente.
  2. **`Metallari vs Truzzi` (§48)**: progetto non presente su questo laptop — validato tramite le 10 demo indipendenti + scena urbana sintetica rappresentativa.
  3. **Multi-character GPU Skinning live in `SCENE_WGSL` & `vkCmdDrawIndexedIndirectCount`**: restano come estensioni incrementali successive mentre `MultiCharacterBonePalette` (250 scheletri) e `vkCmdDrawIndexedIndirect` Multi-Draw sono operativi.
