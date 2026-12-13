# MANDATO 51 — Engine Changes Report

Tutte le modifiche all'engine sul branch `feature/mandato-51-anime-production-polish` sono generiche, riutilizzabili, data-driven e prive di hardcoding specifico di `MetallariVsTruzzi`.

## Elenco commit e modifiche nei crate dell'engine

| Commit | Crate coinvolti | Modifica generica |
| --- | --- | --- |
| `44ece40`, `8c3d498`, `952d1ac` | `tools/m51/`, `engine_assets` | Strumenti non distruttivi di audit asset/audio/FBX/GLB, ripristino fixture prefab CLI e catalogo ricercabile |
| `8b20655`, `1a38520` | `engine_gameplay`, `engine_runtime` | Indice abilità `first_skill` coerente con `dedicated_heavy_attack`, gating input modali/dialoghi, reset tasti su focus loss, ritenzione tocchi brevi |
| `e5c396e` | `engine_ui` | Scala uniforme del canvas logico in `DragonUiEguiBackend` (`fitted_canvas`) e separazione verticale targhette proiettate (`overlapping_nameplates`) |
| `9888ce9` | `engine_ui`, `engine_gameplay` | Selezione righe visibili `ListView` nel diario e rispetto dei `\n` nel rich text |
| `0da41a2` | `engine_assets`, `engine_runtime` | Esportazione selettiva clip FBX del progetto (`player_clips.json`) e retargeting runtime sugli stati di attacco/salto |
| `0ac0fb3` | `engine_runtime`, `engine_assets` | Preservazione dei materiali authorati durante import GLB, playback suoni mappati (`action_sounds.json`) e validazione riferimenti pacchetto |
| `199cf5f` | `engine_render`, `engine_gameplay`, `engine_editor`, `engine_runtime` | 11 preset `DirectionalLightingPreset` Anime, caricamento preset runtime (`lighting_preset.json` / `RDE_LIGHTING_PRESET`), navigazione scelte dialogo da tastiera in PIE e Standalone |
| `d1bea84` | `engine_gameplay`, `engine_runtime` | Snap raycast statico al suolo (`snap_position_to_ground`) per giocatore, NPC e interattivi; supporto data-driven `WeaponSocketConfig` (`weapon_socket.json`) |

## Consolidamento architetturale (WS61)
Nessun renderer parallelo, nessun secondo framework UI e nessun controller duplicato introdotto. Tutti i sistemi canonici M48–M50 sono preservati.
