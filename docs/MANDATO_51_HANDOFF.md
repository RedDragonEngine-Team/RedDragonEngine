# MANDATO 51 — Handoff & Operational Guide

## Stato dei repository
- **Engine (`C:\Users\Marco\RedDragonEngine`)**: branch `feature/mandato-51-anime-production-polish`, tutti i fix e i test verdi.
- **Gioco (`C:\Users\Marco\RedDragonEngine\projects\MetallariVsTruzzi`)**: branch `feature/mandato-51-anime-production-polish`, allineato all'engine.
- **Asset originali (`D:\materiale-per-engine`)**: intatti e non modificati.

## Build Standalone pronta all'avvio
Percorso: `D:\rde-m51-evidence\STANDALONE\MetallariVsTruzzi\MetallariVsTruzzi.exe`
- Eseguibile Release aggiornato con tutti i fix M51 (contatto suolo, 11 preset illuminazione Anime, DragonUI proporzionato, dialoghi da tastiera, audio mappato, animazioni FBX, asfalto opaco Palermo, scooter 3D).
- Per testare un preset specifico all'avvio:
  ```powershell
  $env:RDE_LIGHTING_PRESET = 'Anime Urban Neon'   # oppure 'Anime Concert', 'Anime Sunset', 'Anime Daylight', ...
  .\MetallariVsTruzzi.exe
  ```
- Oppure salvare il nome del preset in `Content/Data/lighting_preset.json` (es. `"Anime Urban Neon"`).

## Comandi di riproduzione test & soak
- **Test automatici Release**:
  ```powershell
  $env:CARGO_TARGET_DIR = 'D:\rde-m42-target'
  cargo test --release -p engine_gameplay --test m50_certification_suite
  cargo test --release -p engine_gameplay --lib
  cargo test --release -p engine_ui --lib
  cargo test --release -p engine_animation --lib
  cargo test --release -p engine_audio --lib
  cargo test --release -p engine_render lighting_presets
  cargo test --release -p engine_runtime --bin engine-runtime
  ```
- **Soak test 60 minuti**:
  ```powershell
  $env:RDE_RUNTIME_CAPTURE = '1'
  $env:RDE_LIGHTING_PRESET = 'Anime Urban Neon'
  .\MetallariVsTruzzi.exe --capture D:\rde-m51-evidence\soak-view.json D:\rde-m51-evidence\soak-final.png
  ```

## Indice completo evidenze
Aprire nel browser: `D:\rde-m51-evidence\INDICE_M51.html`
