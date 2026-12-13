# MANDATO 51-P2 — DRAGON CHARACTER STUDIO & ZERO-CODE AUTHORING (`WS68`–`WS75`)

## 1. Integrazione Canonica nel Dragon Editor (`crates/engine_editor/src/character_debug.rs`)

In conformità al vincolo *"Non creare un editor separato inutilmente"*, la finestra canonica `[F8]` del Dragon Editor è stata evoluta in **Dragon Character Studio**, condividendo direttamente il renderer Vulkan 1.3 reale, lo `Skeleton`, le `MeshData`, l'`AnimStateMachine`, il `UnifiedAnimGraph` e i file JSON del progetto attivo:

1. **Tab `Studio: Mesh & Skin` (`WS68`, `WS69`, `WS28`)**:
   - Statistiche in tempo reale di mesh, vertici, triangoli, bounding box metriche e materiali associati.
   - Framing camera immediato (`Front`, `Rear`, `Left`, `Right`, `Turntable Auto-Rotate`) e toggle overlay scheletro 3D.
   - Ispezione interattiva di ogni osso dello scheletro con conteggio vertici influenzati (`>0,05`), pesi per singolo vertice e generazione buffer heatmap RGBA (`compute_skin_weight_heatmap_colors`).
2. **Tab `Materials, Face & Hair` (`WS70`, `WS60`, `WS27`)**:
   - Riepilogo delle 14 regioni semantiche anime (`Skin`, `Eyes`, `Eyebrows`, `Lips`, `Hair`, `Jacket`, `TShirt`, `Pants`, `Boots`, `Belt`, `Chain`, `Studs`, `Zippers`, `Accessories`).
   - Selettore live dei 9 preset espressivi (`CharacterExpressionPreset`) e slider in tempo reale per rigidezza/smorzamento delle molle `SecondaryMotionSolver` (capelli, tracolla arma, accessori).
3. **Tab `Weapons, Combos & Mixamo Lib` (`WS59`, `WS71`–`WS73`, `WS75`)**:
   - **Browser della Libreria Condivisa Engine Mixamo (`assets/animations/mixamo`)**: elenca tutte le **39 clip FBX v7700** categorizzate semanticamente con pulsante **`Assign to Project`** che aggiorna direttamente `Content/Data/player_clips.json`.
   - **Zero-Code Weapon Creator (`WS59`)**: creazione e salvataggio immediato di nuovi asset `Content/Data/weapons/<id>.weapon.json` completi di `back_socket`, `right_hand_socket`, `left_hand_grip_local_offset` (Two-Hand IK) e collider fisico.
   - **Combo Graph & IK/Socket Inspector**: ispezione live dei grafi `Content/Data/combos/*.json`, timeline animazioni, Foot IK, Hand IK e ragdoll/LOD.
4. **Tab `Validator` (`WS74`)**:
   - Esegue `validate_project_character_headless(project_dir)` segnalando in verde/giallo/rosso eventuali ossa mancanti, pesi non normalizzati, texture assenti, clip `player_clips.json` invalide, socket arma inesistenti o nodi combo incoerenti.

---

## 2. Esito Validatore (`WS74`) e Zero-Code Character Authoring Challenge (`WS75`)

Verificati automaticamente tramite il test di integrazione `character_debug::locomotion_bridge_tests::character_validator_and_zero_code_authoring_pass_on_real_and_authored_projects`:

- **Report `MetallariVsTruzzi`** (`D:\rde-m51p2-evidence\audit\ws74_character_validation_report.json`):
  - **`0` errori**, scheletro `25` nodi valido, `10.895` vertici con pesi 100% normalizzati, tutte le texture 4K/2K verificate su disco, **76+ clip** risolte tra progetto e `EngineMixamo/`, **2 armi** validate (`wpn_explorer_guitar`, `wpn_stage_mic_stand`), **2 grafi combo** schema-v1 validati (`combo_salvo_unarmed`, `combo_explorer_guitar`).
- **Zero-Code Authoring Challenge (`WS75`)** (`D:\rde-m51p2-evidence\audit\ws75_zerocode_challenge_report.json`):
  - Creato da zero un nuovo pacchetto personaggio (`ZeroCodeFighter`), una nuova arma a due mani (`wpn_zerocode_blade`), un set di 4 animazioni dalla libreria condivisa `EngineMixamo/` e un grafo combo ramificato (`combo_zerocode.json`) utilizzando **esclusivamente file dati JSON** e zero righe di codice Rust specifico: validazione superata al 100% (`errors = []`).
