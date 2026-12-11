# Mandato 36-B — Character validation

## Correzioni verificate

- L'importer generico e il validator usano il rig associato a ogni mesh e clip. Le associazioni esplicite fuori range non ricadono sul primo rig; l'inferenza è consentita per bundle legacy con un solo rig senza associazione. Per le mesh glTF con pesi il binding è richiesto anche nel controllo bind pose.
- Due mesh glTF con lo stesso nome non condividono più la stessa chiave nell'indice. I nomi senza conflitti restano quelli preesistenti. Un test di import sintetico usa due skin e due mesh omonime.
- `engine-cli validate-mesh --preserve-inverse-bind-matrices` permette di confrontare il sorgente con la riparazione automatica di default. Il comando emette il JSON prima di uscire con codice non zero se rileva anomalie.
- Lo scanner distingue un'estensione glTF obbligatoria non implementata da dati invalidi. La required extension compare anche nel manifest e nel riepilogo estensioni. Il supporto al materiale spec/gloss resta aperto.

## Prove locali a posa di riposo

| Sorgente | Struttura | Matrici originali | Riparazione automatica |
|---|---|---|---|
| `Personaggi/striker_eureka_yes_rigged_bone_pacific_rim.glb` | 1 skin, 115 joint dichiarati | 121 segnalazioni bind-pose; p95 peggiore 62,2964 m | 121 mesh pesate con palette riparata in memoria; nessuna segnalazione bind pose residua |
| `Veicoli/2024_kimera_evo_38.glb` | 1 skin, 45 joint dichiarati | Valido | Valido; nessuna riparazione riportata |
| `Personaggi/scifi_girl_v.01.glb` | GLB leggibile, `KHR_materials_pbrSpecularGlossiness` required | Import bloccato | Scanner `Incompatible`, dichiarazione required preservata; nessuna conversione implicita |

I due GLB riggati hanno lo stesso SHA-256 prima e dopo i comandi. I JSON sono in `%LOCALAPPDATA%\Temp\opencode\mandato36b`: `striker-{source,repaired}.json`, `kimera-{source,repaired}.json`, `scan-Personaggi-final.json`.

```powershell
cargo build --locked --release -p engine_cli
$asset = "$HOME/Desktop/Asset/Personaggi/striker_eureka_yes_rigged_bone_pacific_rim.glb"
& target/release/engine-cli.exe validate-mesh $asset --preserve-inverse-bind-matrices
& target/release/engine-cli.exe validate-mesh $asset
cargo test --locked -p engine_assets
```

Questo test dimostra il confronto delle interpretazioni bind. Striker e Kimera non includono clip: correttezza in posa animata, resa editor, morph, influenza a otto pesi e confronto numerico CPU/GPU sono ancora aperti.
