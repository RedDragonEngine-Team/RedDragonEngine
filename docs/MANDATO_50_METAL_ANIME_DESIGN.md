# MANDATO 50 — METAL ANIME VISUAL IDENTITY & UI DESIGN SYSTEM (`WS68–WS75`)

## 1. Riferimenti Artistici e Token System (`MetalAnime.theme.json`)
Il design system di `MetallariVsTruzzi` traduce le 5 tavole artistiche di riferimento dell'utente (indicate esplicitamente come reference artistiche e mai come output del motore) in token data-driven (`projects/MetallariVsTruzzi/Content/UI/Themes/MetalAnime.theme.json`):
- **Palette**: sfondo ossidiana `#0B0B12EB`, cremisi salute `#E11D38`, ciano/blu elettrico energia `#00D4FF`, viola abilità `#8B2CF5`, oro target/lock-on `#FFD60A`, contorni angolari ad alto contrasto `#FFFFFF` / `#2A2A3D`.
- **Separazione netta Engine / Gioco**: nessun colore, testo o layout specifico di `MetallariVsTruzzi` è cablato in `engine_ui` o `engine_runtime`; l'intera estetica proviene dai file `.theme.json` e `.ui.json` del progetto.

## 2. HUD Metal Anime & Widget Geometrici Non Rettangolari (`WBP_ActionHUD.ui.json`)
1. **Cluster Protagonista (Alto a Sinistra)**:
   - Ritratto anime incorniciato (`CharacterPortrait`), **Barra Salute Trapezoidale (`WidgetKind::GaugeBar` con `UiShapeSpec::Trapezoid` triangolata via `earcutr`, gradiente rosso cremisi, barra bianca/arancio di `delayed_damage` e pulsazione stato critico)**, e **Barra Energia Blu Elettrico Segmentata (5 celle inclinate)** alimentata da `player.hp.*` e `player.energy.*`.
2. **Target Panel & World-Space Lock-On (Alto a Destra + Spazio 3D)**:
   - Pannello bersaglio angolare con nome, livello (`Lv.28..30`), fazione e barra vita del bersaglio agganciato.
   - Nel viewport 3D (`WorldSpaceUiRegistry` + `DragonUiEguiBackend`): **parentesi gialle di Lock-On `[ ]` attorno al bersaglio attivo** (fedeli alla reference #5), frecce direzionali per bersagli fuori schermo, `EnemyNameplate` con barra HP sopra i Truzzi ostili, fumetti dialogo ambientale sopra gli NPC cittadini e numeri danno fluttuanti animati.
3. **Banner Abilità Speciali & Combo Counter (Alto a Destra / Centro-Destra)**:
   - Slash banner viola/nero animato per *Heavy Punch*, *Guitar Strike*, *Guitar Shockwave*, *Scream of the Damned* e *Iron Vein Overdrive*, più contatore combo dinamico e prompt contestuali adattivi Tastiera/Mouse/Gamepad in basso a destra.
4. **Minimappa Circolare GIS & Mappa a Tutto Schermo (`WBP_WorldMap.ui.json`)**:
   - Minimappa circolare in basso a sinistra alimentata dai dati GIS reali di Palermo (`Saved/gis_fused_navmesh.json`, ordinati radialmente attorno a Piazza Noce) con geometria stradale reale, footprint edifici, cono visuale giocatore, indicatori rossi nemici, pin oro missione e bussola `N`.

## 3. Suite Completa di Schermate `.ui.json` Data-Driven
Tutte le schermate sono progettate, ispezionabili e modificabili nel **Dragon UI Designer**:
- `WBP_MainMenu.ui.json`, `WBP_ActionHUD.ui.json`, `WBP_Dialogue.ui.json`, `WBP_Inventory.ui.json`, `WBP_QuestJournal.ui.json`, `WBP_WorldMap.ui.json`, `WBP_MerchantShop.ui.json`, `WBP_PauseMenu.ui.json`, `WBP_WS79_StageTacticalWindow.ui.json`.
