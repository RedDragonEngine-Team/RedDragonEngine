# MANDATO 50 — METAL ANIME DESIGN SYSTEM (`WS68–WS75`)

## 1. Direzione Artistica e Token Globali (`WS09`, `WS68`)
Il Design System **Metal Anime** è interamente definito come asset dati (`Content/UI/Themes/metal_anime.theme.json`) sul progetto `MetallariVsTruzzi` ed eseguito dal motore canonico `DragonUiRuntime` + `DragonUiEguiBackend` senza alcun colore o testo cablato nei crate dell'engine (`crates/engine_*`).

| Token | Hex | Ruolo Visivo |
|---|---|---|
| `Carbon Black` (`background`) | `#101018` | Sfondi dei pannelli angolari, HUD, dialoghi, modali |
| `Steel` (`border`) | `#A8B4C4` | Cornici metalliche smussate (`chamfer` + `skew_x`) |
| `Health Red` (`primary`) | `#F32145` | Barra HP trapezoidale protagonista, nameplate nemici e Target Panel |
| `Energy Blue` | `#008DFF` | Gradiente base dei 5 segmenti energia inclinati |
| `Energy Cyan` (`success`) | `#36DFFF` | Highlight ciano dei segmenti energia, prompt contestuali e focus ring |
| `Special Purple` (`accent`) | `#A32CFF` | Cornice ritratto protagonista, Ability Banner, bordo Ultimate minimappa |
| `Target Gold` (`warning`) | `#FFD740` | Target Panel, parentesi Lock-On `[ ]` a 4 angoli, corona Boss e pin missione |
| `Text White` (`text_primary`) | `#F4F4F8` | Tipografia primaria ad alta leggibilità con drop-shadow |

## 2. Allineamento alle 5 Immagini di Riferimento (`WS69–WS75`)
1. **HUD Protagonista in Alto a Sinistra (`WS69`)**:
   - `WidgetKind::CharacterPortrait` (`Hero_Portrait`): ritratto anime ritagliato con cornice angolare viola (`#A32CFF`), `hair_overflow_px = 12.0` e stato dinamico (`normal`, `combat`, `critical`, `ultimate`).
   - `WidgetKind::GaugeBar` (`Hero_HP_Bar`): barra HP lunga trapezoidale (`skew_x = -14.0`, `chamfer = [4, 2, 6, 2]`), gradiente multi-stop rosso (`#A80F28 -> #F32145 -> #FF576B`), linea speculare interna superiore, *delayed damage trail* arancio-oro e pulsazione critica a `< 25%` HP.
   - `WidgetKind::GaugeBar` (`Hero_Energy_Segments`): 5 segmenti inclinati separati (`segments = 5`, `segment_gap = 5.0`, `skew_x = -11.0`), gradiente `#008DFF -> #36DFFF` e glow animato a carica piena.
   - 4 `WidgetKind::AbilitySlot` data-driven con icone reali dal progetto, costo energia, cooldown radiale e badge input dinamico.
2. **Nameplate Nemici, Reticolo Lock-On e Target Panel (`WS70`)**:
   - Proiezione world-to-screen condivisa (`DragonUiEguiBackend::paint_world_space_projections`): header angolare `Lv.28 Truzzo` / `👑 Lv.30 Capo Truzzo`, barra salute inclinata rossa e **reticolo giallo a 4 angoli `[ ]` con chevron dorato** attorno al bersaglio agganciato (`ref_05.jpg`).
   - `WidgetKind::TargetPanel` in alto a destra con sfondo `#101018`, cornice `#FFD740`, livello, nome, barra HP e visibilità reattiva a `Targeting.HasTarget`.
3. **Banner Abilità Speciali e Combat Feedback (`WS71`)**:
   - `WidgetKind::AbilityBanner` (`Special_Ability_Banner`) alimentato dai nomi reali in `Content/Data/abilities.json`, con clip timeline `AbilityBannerEnter` (`PosX: +140 -> 0` in `0.28s`), contatore combo `ComboCounter` con rank `C..SSS` e numeri danno fluttuanti animati (`DamageNumber`).
4. **Minimappa Circolare e World Map GIS di Palermo (`WS72`)**:
   - `WidgetKind::Minimap` in basso a sinistra (`200x200 px`) e `WidgetKind::WorldMap` a schermo intero (`[M]`), alimentati da `DragonMapService` con le vere geometrie stradali e impronte edifici di `Saved/gis_fused_navmesh.json`, freccia direzionale bianca centrale, badge `N`, punti rossi ostili, marker NPC/negozi, pin missione dorati e bordo viola pulsante durante le abilità speciali.
5. **Dialoghi, Inventario, Diario Missioni, Negozio, Menu Principale e Pausa (`WS73–WS75`)**:
   - Tutte le 8 schermate (`WBP_MetallariActionHUD`, `WBP_MainMenu`, `WBP_Pause`, `WBP_NpcDialogue`, `WBP_Inventory`, `WBP_QuestJournal`, `WBP_Shop`, `WBP_WorldMap`) sono normali alberi `UiTree` (`.ui.json`) modificabili nel **Dragon UI Designer**, con prompt contestuali adattivi Tastiera/Mouse vs Gamepad (`[action:Attack]`, `[action:HeavyAttack]`, `[action:Dodge]`, `[action:LockOn]`, `[action:SwitchTarget]`).
