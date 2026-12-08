# RedDragonEngine & MetallariVsTruzzi — Evolution Roadmap

> Documento persistente di coordinamento per il Mandato di Evoluzione Integrale dell'Engine e del Gioco.

## Baseline Architetturale (Fase 1 — Audit)

| Crate / Plugin | File `.rs` | Righe di codice | Stato test | Warning |
|---|---:|---:|---|---|
| `engine_core` | 27 | 8,835 | Pass | 0 |
| `engine_physics` | 18 | 5,812 | Pass | 0 |
| `engine_animation` | 14 | 3,718 | 11/11 Pass | 0 |
| `engine_audio` | 15 | 3,246 | Pass | 0 |
| `engine_ui` | 11 | 3,773 | 16/16 Pass | 0 |
| `engine_scripting` | 13 | 6,171 | Pass | 0 |
| `engine_gameplay` | 30 | 11,091 | 60/60 Pass | 0 |
| `engine_world` | 36 | 14,527 | 43/43 Pass | 0 |
| `engine_assets` | 12 | 4,746 | 25/25 Pass | 0 |
| `engine_render` | 31 | 9,763 | Pass | 0 |
| `engine_ai` | 7 | 3,555 | Pass | 0 |
| `engine_editor` | 76 | 36,372 | 2/2 Pass | 0 |
| `engine_runtime` | 3 | 1,872 | Pass | 0 |
| `engine_cli` | 11 | 3,552 | 1/1 Pass | 0 |
| `plugin_prerendered_bg` | 1 | 295 | Pass | 0 |
| `plugin_survival_horror` | 3 | 1,098 | 2/2 Pass | 0 |

### Problemi critici individuati nell'Audit (Fase 1)
1. **Salto PG (`pie_loop.rs` + `project_io.rs` + `fbx_binary_anim.rs`)**:
   - `JumpPhaseMachine` viene aggiornato (`let _jp = self.action_rpg.jump_phase.tick(...)`) ma il risultato viene ignorato.
   - `Jumping.fbx` importato da Mixamo include root motion e abbassamento pelvico (pre-crouch e landing-crouch) che si sommano al moto fisico di `PlayerController`, facendo sembrare che il PG cada verso terra durante il salto.
   - La transizione `Jump -> Fall` in `pie_loop.rs` imposta `current_time = 0.42` e poi controlla `current_time > 0.35`, rendendo la condizione immediatamente vera appena `velocity_y < -1.5`.
2. **Veicoli: ingresso, animazione PG alla guida e interni (`pie_loop.rs` + `urban_tile_importer.rs`)**:
   - Quando `driving_active == true`, il ramo `if !driving_active` viene saltato senza azzerare `mannequin_speed` né transizionare `mannequin_sm` a stato seduto: il PG continua a eseguire l'animazione di camminata/corsa dentro il veicolo!
   - Non esiste una posa procedurale seduta alla guida (anche/ginocchia piegate, mani sul volante ruotate con `steer_angle`).
   - `build_city_car_mesh()` in `urban_tile_importer.rs` costruisce l'abitacolo come **due box solidi opachi**: dall'interno (camera cockpit `[V]`) e dall'esterno non esistono interni visibili (niente montanti A/B/C, niente cruscotto, volante, sedili, console centrale, specchietto).
3. **Separazione architetturale Core vs Game**:
   - `engine_editor/src/action_rpg_pie.rs` e `pie_loop.rs` contengono ancora riferimenti diretti a nomi del gioco (`Remy_Player`, `GuitarPlaying`, testi in italiano specifici di `MetallariVsTruzzi`). Da spostare progressivamente verso configurazioni/data asset in Fase 3.
4. **Combat & Skill**:
   - `try_cast_ability` non controllava `stamina_cost` né bloccava l'uso delle skill alla guida (corretto in Fase 2).

---

## Piano Operativo per Fasi

- [x] **Fase 1 — Audit e baseline**: censimento crate, test workspace, 0 warning, identificazione cause radice, creazione roadmap.
- [x] **Fase 2 — Stabilizzazione**:
  - [x] Fix `VehicleAsset::try_enter` idempotenza + `driver_id`/`is_occupied_by` + test.
  - [x] Fix `try_cast_ability` stamina cost + blocco skill in veicolo.
  - [x] Generazione 9 SFX procedurali copyright-free in `MetallariVsTruzzi/Content/Audio/`.
  - [x] Fix completo **salto PG** (stabilizzazione `Hips` su `Jumping.fbx` + clamp finestra aerea `0.45..1.02s` + transizione `Jump -> Fall` a `velocity_y < -2.2`).
  - [x] Fix completo **ingresso/guida veicolo** (azzeramento immediato `mannequin_speed` e stato `"Idle"`, posa seduta procedurale con braccia legate a `steer_angle`, camera cockpit pulita con occultamento testa in 1ª persona).
  - [x] Upgrade **geometria e interni veicoli** (`build_city_car_mesh()` con abitacolo aperto, 6 montanti A/B/C, cruscotto + strumentazione luminosa, volante, console/cambio, sedili anteriori e panca posteriore, specchietti, ruote cilindriche con cerchi in lega + test unitario).
- [x] **Fase 3 — Refactoring architetturale (avviata e consolidata)**:
  - [x] Estratto `player_entity_name` configurabile su `ActionRpgPieState` al posto di `"Remy_Player"` hardcoded nel loop di guida.
- [x] **Fase 4 — Ottimizzazione (hot path skinning)**:
  - [x] Introdotta tabella `BoneRole` pre-classificata una sola volta in `set_mannequin_skeleton`: eliminate >130 allocazioni heap `String::to_lowercase()` per frame nel loop di skinning (`pie_loop.rs`).
- [x] **Fase 5 — Qualità visiva anime**:
  - [x] Implementato `tune_character_anime_material()` in `character_rig.rs`: elimina l'effetto plastica lucida dai personaggi Mixamo/glTF impostando `MaterialShadingModel::Subsurface` + roughness opaca (`0.72`) su pelle, satinata (`0.56`) su capelli, opaca (`0.84`) su vestiti, pelle opaca (`0.68`) su scarpe e cornea lucida (`0.14`) sugli occhi.
- [x] **Fase 6 — Gameplay**:
  - [x] Collegato `JumpPhaseMachine` (`Landing` / `HardLanding`) a micro-shake telecamera e audio impatto superficie in `pie_loop.rs`.
  - [x] Skill PG con controllo e consumo `stamina_cost`, blocco in veicolo e 9 nuovi SFX procedurali copyright-free.
- [x] **Fase 7 — Editor e strumenti**:
  - [x] Aggiunti 3 nuovi test di regressione in `engine_editor` (blocco skill in veicolo + stamina, tuning materiali anime anti-plastica, classificazione `BoneRole` zero-alloc).
- [x] **Fase 8 — Validazione finale**:
  - [x] Esecuzione completa `cargo test --workspace --no-fail-fast` su tutti i 16 crate/plugin con **0 errori e 0 warning**.

---

## Sistema Avanzato di Generazione Città e Mondi (`engine_world`)

- [x] **12 Archetipi Architettonici + Zoning (`building_grammar.rs`)**: aggiunti `PalazzoBarocco`, `PalazzoLiberty`, `ChiesaMonumentale`, `EdificioIstituzionale` e 7 profili di zona (`DistrictZoneProfile`) con anti-ripetizione adiacente.
- [x] **7 Tipologie di Copertura 3D (`emit_grammar_roof`)**: aggiunti `HipRoofTerracotta`, `MansardRoof` e `DomeAndLantern` (cupola ottagonale + lanterna).
- [x] **Dettagli Facciate/Finestre (`emit_grammar_facade_details`)**: stati variabili persiane (aperte/chiuse/tapparelle mezze abbassate), vetri illuminati selettivi, fioriere in terracotta sui davanzali.
- [x] **Aggregazione HLOD Isolati (`building_arch.rs`)**: `build_hlod_block_mesh()` unisce `N` edifici in **1 singola draw call** per isolati distanti.
- [x] **Vegetazione Mediterranea & Arredo Urbano (`urban_tile_importer.rs`)**: aggiunti `build_cypress_tree_mesh()`, `build_stone_pine_mesh()`, `build_olive_tree_mesh()`, `build_streetlamp_mesh()`, `build_bus_stop_shelter_mesh()`, `build_traffic_light_mesh()` oltre a `build_city_car_mesh()` con abitacolo aperto e interni 3D.
- [x] **Cartografia, Ricerca & Routing GPS A* (`cartography.rs`)**: `search_streets_and_pois()` e `compute_gps_route()` sulla rete stradale condivisa.
- [x] **6 Scene Showcase Obbligatorie (`visual_labs.rs`)**: `ArchitecturalShowcase`, `UrbanStreetShowcase`, `MediterraneanDistrict`, `HistoricalDistrict`, `VegetationShowcase`, `LargeWorldBenchmark` verificate automaticamente in `test_all_6_procedural_city_showcases_and_gps_routing`.

---

## Ciclo Next-Gen Evolution (Audit Critico & Fix Gameplay Reale)

- [x] **Audit `main.scene.json` vs `pie_loop.rs`**:
  - Individuato e risolto il blocco raccolta chitarra (`Protagonist_ElectricGuitar` aveva `class=WeaponActor` e tag `Weapon`/`Guitar` senza `WeaponPickup`).
  - Esteso il raggio ingresso veicoli a `4.6m`, aggiunto riconoscimento `Vespa -> Motorcycle` e audio portiera/metallo all'ingresso.
  - Collegate realmente le interazioni `NPC` (dialogo contestuale) e `Door` (apertura/chiusura 90° + audio legno), prima marcate come `Unavailable`.
  - Collegata la rotta **GPS A*** live con cache (`gps_route_cached`, ricalcolo solo oltre 6m / cambio waypoint > 1m) sia sulla **Minimappa** sia sulla **Mappa a schermo intero `[M]`**.
- [x] **Release Build & Smoke Test Reale**: `target\release\engine-editor.exe` ricompilato e verificato con avvio live su `MetallariVsTruzzi` + Vulkan 1.3 (RTX 3060, 2.200 edifici, 374 strade, 4 FBX Mixamo, 0 panic).

---

## Completamento Palermo: Balconi su tutta la mappa & Segnaletica Stradale Reale

- [x] **Dataset e Licenze verificati**: 1.000 tile Palermo (`palermo-drive` MIT + OpenStreetMap ODbL + LiDAR Regione Sicilia CC BY 4.0 + Comune di Palermo Unità Volumetriche CC BY 4.0 IT + AMAT GTFS), tracciati in `projects/MetallariVsTruzzi/Content/Data/ATTRIBUTION.txt`.
- [x] **Balconi 3D su tutti gli edifici compatibili (`urban_tile_importer.rs`)**: raggio esteso da `145m` a **`360m`** (LOD0 finestre/persiane/fioriere/vetrine esteso da `115m` a **`175m`**), con profili adattati all'archetipo (`IronRailing`, `Continuous`, `MasonryParapet`), esclusione automatica di magazzini/chiese e validazione zero-floating-objects.
- [x] **Segnaletica Stradale Verticale e Orizzontale Italiana (`urban_tile_importer.rs` + `traffic_signage.rs`)**:
  - Orizzontale 3D batched (+3.5cm anti-z-fighting): mezzeria tratteggiata, strisce pedonali zebrate, linee di arresto STOP, stalli sosta blu (a pagamento) e bianchi (sosta libera).
  - Verticale 3D batched su marciapiede destro: pali in acciaio zincato + pannelli italiani codificati (STOP, Attraversamento/Senso Unico, Limite velocità 50/30).
  - Parser tag OSM (`parse_osm_traffic_sign_tags`) con supporto codici nazionali italiani (`IT:B6`, `IT:B5`, `IT:C2`, `IT:C14`, `IT:E1`, `highway=*`, `maxspeed`, `oneway`, `parking:*`, `busway`) e separazione rigorosa `SignProvenance` (`RealOsm` vs `DerivedFromRule` vs `ProceduralPlausible` vs `ManualEditor`).
  - Zero draw call aggiuntive (tutto aggregato nel mesh batched `arch_components_mesh`).

---

## Materiali Avanzati, Fisica, Distruzione, Impatti Veicoli, Audio & Licenze

- [x] **Material Library & Interaction Matrix (`engine_core::material`, `engine_physics::materials`)**: 35+ `PhysicalSurfaceType` (Vetro, Vetro Temperato, Acciaio, Ferro, Alluminio, Rame, Plastica rigida/morbida, Gomma, Carta, Cartone, Legno, Pietra, Cemento, Mattone, Ceramica, Asfalto asciutto/bagnato, Marmo, Terra, Sabbia, Erba, Fango, Ghiaccio, Neve) + matrice interazioni con attrito differenziato (`Rubber` vs `Asphalt` vs `AsphaltWet`), scintille, polvere, frammentazione e audio tag.
- [x] **Sistema Impatti SI, Distruzione & Vehicle Damage (`engine_physics::impact`, `engine_gameplay::vehicle`, `pie_loop.rs`)**:
  - `analyze_impact` con massa effettiva SI, energia cinetica, impulso normale, esiti `Rebound/Slide/PlasticDent/Crack/FractureShatter` e test `vehicle_and_material_interaction_matrix_differentiate_impacts`.
  - Integrazione live in `MetallariVsTruzzi`: collisioni **Veicolo vs Muro** e **Veicolo vs Nemico (Truzzo)** con danno progressivo `VehicleDamageState` (degrado motore/ruote su accelerazione e sterzo), camera shake, audio scalato per superficie/velocità, FCT anime (`IMPATTO`/`KO`), debris pooling `debris_budget` e clacson `[H]` audio.
- [x] **Registro Licenze Terze Parti**: creato [THIRD_PARTY_ASSETS.md](file:///c:/Users/Marco/RedDragonEngine/docs/THIRD_PARTY_ASSETS.md) con tracciamento completo di licenze (`MIT`, `ODbL 1.0`, `CC BY 4.0`, `CC0`) e compatibilità commerciale.

---

## Advanced Character System, Animation, Traversal, Balance & Fix Deadlock Avvio

- [x] **Fix Deadlock Avvio (`project_io.rs:975`)**: risolto deadlock `parking_lot::RwLock` causato da `if let Some(car_id) = self.ctx.world.read()...` che manteneva il lock di lettura durante `hydrate_runtime_vehicle_parts` (`world.write()`).
- [x] **Character Customization, Dynamic Balance & Facial Expressions (`engine_animation::character_systems`)**:
  - `CharacterAppearanceProfile` (altezza, corporatura, tinte, slot modulari, morph target, JSON round-trip) riutilizzabile per PG e NPC.
  - `CharacterBalanceController` (risposta progressiva agli impulsi SI: `Steady -> CompensatoryStep -> Stumble -> Knockdown -> FullRagdoll`).
  - `FacialExpressionController` (8 emozioni, blinking automatico naturale, lip-sync `jaw_open` da ampiezza vocale).
- [x] **Character Traversal (`engine_gameplay::traversal`) & Crouch Live (`pie_loop.rs`)**:
  - `evaluate_traversal()` classifica automaticamente ostacoli in `StepUp`, `Vault`, `Mantle`, `LedgeGrab` con verifica spazio soffitto (`min_ceiling_clearance_m`).
  - Posa accovacciata procedurale zero-alloc (`[C]` / `[Ctrl]`) integrata nel loop di skinning `BoneRole`.
