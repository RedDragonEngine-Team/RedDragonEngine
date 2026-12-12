# MANDATO 50 — HANDOFF & QUICKSTART OPERATIVO (`WS92`, `WS97`)

## 1. Stato Repository e Branch Git
In conformità ai vincoli di isolamento `WS92` (nessuna modifica a `main`, nessun `git push`, nessun `force push`):
- **Repository Engine (`C:\Users\Marco\RedDragonEngine`)**:
  - Branch attivo: `feature/mandato-50-interactive-creation-framework`
  - Catena checkpoint: `M50-A` (`700634d`) -> `M50-B` (`730d38b`) -> `M50-C` (`3138482`) -> `M50-D` (`a0fc58c`) -> `M50-E` (`ef36d73`) -> `M50-F` (`ee572a2`) -> `M50-G` (`24b33f3`) -> `M50-H` (`7cf542a`) -> `M50-I` (`59e90ea`) -> `M50-J` (HEAD).
- **Repository Gioco (`C:\Users\Marco\RedDragonEngine\projects\MetallariVsTruzzi`)**:
  - Branch attivo: `feature/mandato-50-interactive-creation-framework` (`ee53505`).

---

## 2. Come Avviare Subito Dragon Editor e il Gioco Standalone

### Opzione A — Avvio Rapido tramite Build Standalone Pacchettizzata (1-Click)
Eseguibile autonomo pronto all'uso in:
- `D:\rde-m50-evidence\STANDALONE\MetallariVsTruzzi\MetallariVsTruzzi.exe`
- Oppure doppio clic su `C:\Users\Marco\RedDragonEngine\Avvia_Gioco_Standalone_Metallari.bat` (o da PowerShell):
```powershell
Start-Process -FilePath "D:\rde-m50-evidence\STANDALONE\MetallariVsTruzzi\MetallariVsTruzzi.exe" -WorkingDirectory "D:\rde-m50-evidence\STANDALONE\MetallariVsTruzzi"
```

### Opzione B — Avvio Dragon Editor con il Progetto `MetallariVsTruzzi`
Doppio clic su `C:\Users\Marco\RedDragonEngine\Avvia_Dragon_Editor_Metallari.bat` oppure da PowerShell:
```powershell
cd C:\Users\Marco\RedDragonEngine
D:\rde-m42-target\release\engine-editor.exe --project C:\Users\Marco\RedDragonEngine\projects\MetallariVsTruzzi\MetallariVsTruzzi.eproj.json
```
*(Se preferisci usare `cargo run` in PowerShell, ricorda che in PowerShell le variabili d'ambiente si impostano con `$env:CARGO_TARGET_DIR = "D:\rde-m42-target"` e non con `set`.)*

---

## 3. Controlli Rapidi In-Game (PIE & Standalone)
- **Movimento & Sprint**: `W A S D` + `Shift` | **Salto**: `Spazio` | **Schivata**: `Ctrl` / `Alt`
- **Combattimento**: `Click Sinistro` (Combo leggera) | `Click Destro` (Heavy Punch) | `1` Guitar Strike | `2` Guitar Shockwave | `3` Scream of the Damned | `4` Iron Vein Overdrive
- **Lock-On & Cambio Bersaglio**: `Tab` / `Click Centrale` (Aggancia/Sgancia) | `Q` / `E` in lock-on (Cambia bersaglio)
- **Interazione (NPC, Oggetti, Porta Sala Prove con Hold)**: `E` / `F`
- **Schermate `DragonUI`**:
  - `I` — Inventario ed Equipaggiamento
  - `J` — Diario Missioni (`DragonQuest`)
  - `M` — Mappa di Palermo a Tutto Schermo (`DragonMap` GIS)
  - `Esc` — Chiude finestra attiva / Apre Menu Pausa
  - `F5` — Salvataggio Rapido Atomico | `F9` — Caricamento Rapido

---

## 4. Prossimi Passi Consigliati (Post-M50)
1. Provare la vertical slice a Piazza Noce in Standalone o PIE (parlare con Dario -> aprire la Sala Prove con `Hold` o combattere a mani nude -> sconfiggere il Capo Truzzo -> visitare il negozio di Vincenzo -> testare la seconda missione di Marco il Fonico).
2. Quando sarai soddisfatto della prova interattiva, potrai chiedermi di effettuare il merge di `feature/mandato-50-interactive-creation-framework` su `main` e il push sui rispettivi repository GitHub.
