# MANDATO 51 — UI, HUD & DragonUI Report

## Analisi delle deformazioni HUD (WS25)
In baseline (`pie.png`), `DragonUiEguiBackend` applicava due fattori di scala indipendenti su X e Y quando il viewport non era 16:9, schiacciando il ritratto di Salvo, deformando gli slot abilità in rettangoli stretti e ovalizzando gli elementi circolari.

## Correzioni strutturali in DragonUI (`e5c396e`, `9888ce9`)
- **Scala uniforme del canvas logico**: il backend estende ora il canvas logico sull'asse libero mantenendo un singolo fattore di scala uniforme per rendering e hit-testing del puntatore. Validato dal test automatico `fitted_canvas` su 8 formati/risoluzioni e verificato visivamente in `m51-pie.png`.
- **Separazione delle targhette nemiche (WS31)**: il proiettore world-to-screen riserva per primo lo spazio del bersaglio agganciato, poi dispone le altre nameplate su fino a 4 livelli verticali evitando sovrapposizioni (`baseline-full.png` -> `m51-hud.png`, test `overlapping_nameplates`).
- **Allineamento slot abilità e prompt (`8b20655`, `a68a3e2`)**: i 4 slot numerici (`1..4`), le icone, i cooldown, i banner e i suggerimenti in basso a destra corrispondono ora esattamente alle 4 abilità di Salvo dopo gli attacchi base (`LMB` Attacco, `RMB` Pesante, `TAB` Mira).
- **Diario missioni e Inventario (`9888ce9`, `b7bfaa9`)**: corretto il rendering delle righe selezionabili nel `QuestJournal` (titolo e descrizione visibili prima dell'accettazione, `m51-journal.png` -> `journal-after.png`) e rispettati i ritorni a capo nel rich text dell'inventario (`m51-inventory.png` -> `inventory-after.png`).
- **Navigazione dialoghi da tastiera (`199cf5f`)**: aggiunte le azioni `ChoiceUp`, `ChoiceDown`, `ChoiceConfirm` e `Choice1..4` sia in PIE sia in Standalone (`dario-choices.png`, `dario-answer.png`).

## Test automatici DragonUI
`cargo test --release -p engine_ui --lib`: **43/43 test superati** (inclusi layout 10.000 widget, virtual table, prefab roundtrip, `fitted_canvas`, `overlapping_nameplates`).
