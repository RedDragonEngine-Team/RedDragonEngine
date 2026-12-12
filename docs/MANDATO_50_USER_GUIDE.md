# MANDATO 50 — GUIDA PRATICA UTENTE (ITALIANO) (`WS96`)
## Creare UI, NPC, Dialoghi, Interazioni, Missioni e Combattimento in Dragon Editor senza Codice Rust

---

## Avvio Rapido di Dragon Editor e MetallariVsTruzzi

### 1. Avviare Dragon Editor sul progetto `MetallariVsTruzzi` (PowerShell)
```powershell
cd C:\Users\Marco\RedDragonEngine
$env:CARGO_TARGET_DIR='D:\rde-m42-target'
cargo run --release -p engine_editor -- --project C:\Users\Marco\RedDragonEngine\projects\MetallariVsTruzzi\MetallariVsTruzzi.eproj.json
```

### 2. Avviare direttamente il Gioco Standalone
- Doppio click su `D:\rde-m50-evidence\STANDALONE\MetallariVsTruzzi\MetallariVsTruzzi.exe`
- Oppure da PowerShell:
```powershell
cd C:\Users\Marco\RedDragonEngine
$env:CARGO_TARGET_DIR='D:\rde-m42-target'
cargo run --release -p engine_runtime -- --project C:\Users\Marco\RedDragonEngine\projects\MetallariVsTruzzi\MetallariVsTruzzi.eproj.json
```

### Controlli in Gioco (Play In Editor & Standalone)
| Tasto / Input | Azione |
|---|---|
| `W A S D` + Mouse | Movimento personaggio & rotazione telecamera 3D |
| `Spazio` / `Ctrl` | Salto / Schivata direzionale (Dodge) |
| `Click Sinistro` o `J` / `K` | Attacco rapido combo / Attacco pesante (`Heavy Punch`) |
| `1` / `2` / `3` / `4` | Abilità speciali (`Montante`, `Guitar Strike`, `Onda Growl`, `Urlo dei Dannati`) |
| `Tab` / `Q` | Lock-On bersaglio (`[ ]` parentesi oro) / Cambio bersaglio |
| `E` / `F` | Interazione primaria (Parla, Raccogli, Tieni premuto `700ms` per sbloccare porte con chiave) / Esamina |
| `I` | Apri / Chiudi **Inventario & Equipaggiamento** |
| `L` | Apri / Chiudi **Diario Missioni (Quest Journal)** |
| `M` | Apri / Chiudi **World Map Cartografica di Palermo** (rotellina mouse per zoom) |
| `F5` / `F9` | **QuickSave** atomico / **QuickLoad** istantaneo |
| `Esc` (Standalone) / `Shift+F1` (PIE) | Menu Pausa / Rilascia cursore mouse in PIE |

---

## I 20 Flussi Passo-Passo in Dragon Editor (`WS96`)

### 1. Creare una UI (`Create UI Wizard` & `Dragon UI Designer`)
1. Nella barra superiore apri **Gameplay & Simulazione -> ✨ Dragon Creation Wizards (Zero-Rust)...** -> tab **🖼 Create UI / Custom HP**.
2. Inserisci il nome (es. `WBP_MiaFinestra`), scegli un preset (es. `Angular Modal Window` o `Interactive Window`) e clicca **✓ Genera DragonUI Screen (.ui.json)**.
3. Apri il tab **🖼 UI Designer** per trascinare widget dalla **Widget Palette** sul canvas WYSIWYG, configurarli nell'**Inspector** e salvarli in `Content/UI/`.

### 2. Creare una Barra HP Personalizzata (Trapezoidale / Poligonale con Damage Trail)
1. Nel **Dragon UI Designer** trascina un widget **`GaugeBar`** dalla categoria *Game HUD*, oppure usa il preset `Custom Trapezoidal HP Bar + Delayed Damage Trail` nel Wizard UI.
2. Nell'Inspector sezione **Gauge & Shape**:
   - Imposta `skew_x` (es. `-14.0` per inclinazione anime) e `chamfer` (`[6, 2, 8, 2]` per angoli tagliati metallici), oppure definisci una `mask_polygon` arbitraria.
   - Attiva `trail_value` (barra arancione/gialla ritardata del danno subito), `shield_value` e `critical_threshold` (`0.25` per pulsazione automatica a vita bassa).

### 3. Creare un HUD Completo
1. Apri **✨ Dragon Creation Wizards -> 🎯 Create HUD**.
2. Imposta il nome (`WBP_CustomActionHUD`) e il numero di segmenti energia (`5`) e clicca **✓ Genera Action HUD**.
3. L'HUD generato include `CharacterPortrait`, `GaugeBar` HP trapezoidale, barra energia segmentata blu/ciano, 4 `AbilitySlot`, `TargetPanel`, `AbilityBanner`, `ComboCounter`, `QuestTracker`, `InteractionPrompt`, `Minimap` GIS e barra prompt dinamica.

### 4. Collegare Dati Gameplay (MVVM Data Binding)
1. Seleziona un widget nel **Dragon UI Designer** e apri la sezione **Data Binding (MVVM)**.
2. Aggiungi un `PropertyBindingSpec` scegliendo la proprietà target (`Value`, `MaxValue`, `TrailValue`, `Text`, `Visible`) e il `PropertyPath` osservabile (es. `Player.Health`, `Player.MaxHealth`, `Player.Energy`, `Target.Name`, `Quest.ActiveTitle`).
3. Il runtime aggiorna solo i widget con path sporchi (*dirty push*), senza polling ridondante.

### 5. Gestire Hover, Focus, Click e Leave
1. Seleziona un pulsante o slot nell'Inspector del **Dragon UI Designer**.
2. Nella sezione **Visual States**, configura gli override per `Hovered` (es. scala `1.03`, bordo viola `#A32CFF`), `Focused` (bordo oro `#FFD740`) e `Pressed` (scala `0.97`).
3. Nella sezione **UI Events (`Capture -> Target -> Bubble`)**, aggiungi regole `WidgetEventRule` per `OnHoverStart` (`PlayAudioCue: ui.hover`), `OnFocus`, `OnClick` (`EmitCustomEvent` o `GameplayCommand`) e `OnPointerLeave`.

### 6. Creare Animazioni UI
1. Apri il pannello inferiore **Animation Timeline** nel **Dragon UI Designer**.
2. Crea una clip (es. `BannerSlideIn`, durata `0.35s`), aggiungi tracce su `PosX`, `Opacity` o `ScaleX` con keyframe ed easing (`EaseOutCubic`, `BackOut`) oppure configura una molla smorzata (`Spring`).

### 7. Creare un NPC
1. Apri **✨ Dragon Creation Wizards -> 🧑 Create NPC**.
2. Compila `Persistent NPC ID` (es. `npc.fabbro_noce`), `Display Name`, `Faction ID` (`Metallari della Noce`), `Role` (`QuestGiver`, `Merchant`, `Friendly`, `Ambient`) e `Dialogue Asset ID`.
3. Spunta **Spawna anche Actor in Scena** e clicca **✓ Genera NPC (.npc.json)**. Puoi rifinire statistiche, relazioni a 5 assi e routine nel tab **🧑 NPC & Targeting Studio**.

### 8. Creare un Dialogo Visuale
1. Apri **Gameplay & Simulazione -> Dialoghi & Visual Graph Editor** (oppure **✨ Creation Wizards -> 💬 Create Dialogue**).
2. Aggiungi nodi `Line`, `PlayerChoice` (3 o più scelte), `GiveItem`, `StartQuest`, `OpenShop`, `ModifyRelationship` e collegali sui pin.
3. Premi **Validate Graph** per verificare l'assenza di nodi irraggiungibili o riferimenti mancanti e **Save (.dlg.json)**.

### 9. Creare Scelte Condizionali nei Dialoghi
1. Nel **Dialogue Editor**, seleziona un nodo `PlayerChoice` e scegli un ramo di risposta.
2. Imposta `compound_condition` su `FactionReputation` (es. `Metallari della Noce >= 35`), `InventoryItem`, `QuestState` o `NarrativeFlag`.
3. Configura `disabled_reason` per mostrare al giocatore perché l'opzione è bloccata, oppure `hide_when_unavailable: true` per nasconderla.

### 10. Creare un'Interazione Condizionale (Porte con Chiave, Hold & Rollback, Pickup, Esamina)
1. Apri **✨ Dragon Creation Wizards -> 🖐 Create Interaction** (oppure aggiungi il componente riflesso **`DragonInteractable`** a qualunque attore nell'Inspector **Details**!).
2. Scegli l'archetipo (`Door`, `Pickup`, `Examine`), l'eventuale chiave richiesta (`required_key_id`), la durata di pressione (`hold_ms: 700`) e l'obiettivo missione collegato.
3. Se il giocatore rilascia `E` prima del completamento, `DragonInteractionController` esegue automaticamente il rollback LIFO senza consumare la chiave.

### 11. Creare una Missione Visuale (`QuestGraph` & Percorsi Alternativi `Race`)
1. Apri **Gameplay & Simulazione -> Missioni & Obiettivi (Quests)** (oppure **✨ Creation Wizards -> 📜 Create Quest**).
2. Collega `Start -> Race` per creare scelte alternative (es. Ramo A `CollectItem` chitarra OPPURE Ramo B `Interact` porta Sala Prove) che convergono automaticamente sull'obiettivo finale `DefeatEnemy` -> `Reward` -> `Success`.
3. Ogni nodo `Reward` possiede un `transaction_id` persistente che impedisce qualsiasi duplicazione di XP/oggetti al caricamento partita.

### 12. Creare un Nemico e Pattuglie su `TiledNavMesh`
1. Apri **✨ Dragon Creation Wizards -> ⚔ Create Enemy** oppure il tab **🧑 NPC & Targeting Studio**.
2. Imposta `Level`, `Max HP`, `Base Damage`, `Sight Range`, `Patrol Radius` e spunta `Classifica come Boss` se deve mostrare la corona oro e il frame Boss (`Lv.30 Capo Truzzo`).

### 13. Configurare il Targeting e il Lock-On
1. Apri **🧑 NPC & Targeting Studio -> Targeting Profiles**.
2. Configura la modalità (`HardLockOn`, `SoftTarget`, `MultiTarget`), l'algoritmo di scoring (`ClosestToScreenCenter`, `Nearest`, `HighestThreat`), la distanza massima e il timeout di occlusione dietro gli edifici.

### 14. Creare un'Abilità di Combattimento
1. Apri **✨ Dragon Creation Wizards -> ⚡ Create Ability**.
2. Imposta `Ability ID`, nome per l'`AbilityBanner`, danno, costo energia, cooldown e forma swept (`ArcSweep` frontale o `RadialShockwave` 360°), poi clicca **✓ Aggiungi Abilità a abilities.json**.

### 15. Creare un Oggetto e Configurare l'Inventario
1. Apri **✨ Dragon Creation Wizards -> 🎒 Create Pickup Item**.
2. Scegli categoria (`Weapon`, `Consumable`, `KeyItem`, `Accessory`), peso e spunta **Spawna Pickup nel Mondo**.
3. In gioco premi `I` per aprire `WBP_Inventory`, selezionare gli slot, equipaggiare armi/accessori o usare consumabili.

### 16. Creare un Negozio (`MerchantShop`)
1. Definisci il listino in `Content/Data/shops.json` (`ShopDefinition`: prezzi, valuta `"credits"`, stock, reputazione minima richiesta e rapporto di rivendita).
2. Collega `shop_id` all'NPC mercante e inserisci un nodo `OpenShop` nel suo dialogo (vedi `dlg_vincenzo_shop.dlg.json`).

### 17. Configurare Minimappa e World Map Cartografica
1. `DragonMapService` carica automaticamente le strade (`road_graph`) e le impronte degli edifici da `Saved/gis_fused_navmesh.json` centrandole sul quartiere attivo.
2. Personalizza raggio zoom, colori e filtri dei marker nel widget `Minimap` dell'HUD o nella schermata `WBP_WorldMap` (tasto `M`).

### 18. Utilizzare Visual Scripting (Blueprint) e Live Debugger
1. Apri il tab **📘 Blueprint Editor** su qualunque asset `.bp.json`.
2. Usa i nodi tipizzati dei 18 sottosistemi (`DragonUI.OpenScreen`, `DragonQuest.StartQuest`, `DragonDialogue.StartDialogue`, `DragonNPC.SetBehavior`, `DragonTargeting.LockTarget`, ecc.).
3. Imposta **Breakpoint** sui nodi per ispezionare valori dei pin, call stack e budget anti-loop nel **Blueprint Live Debugger**.

### 19. Testare in Play In Editor (PIE), Single-Step e Live Hot-Reload
1. Premi il triangolo verde **▶ Play** nella barra superiore per avviare PIE.
2. Usa **⏸ Pause** e **⏭ Single Step** per avanzare di `1/60s` alla volta, oppure regola **⏱ Time Scale** (`0.1x..2.0x`) dal menu `▾` accanto a Stop.
3. **Live Hot-Reload (`WS83`)**: mentre PIE è attivo, modifica e salva qualunque file `.ui.json`, `.dlg.json`, `.quest.json`, `.npc.json` o `abilities.json` — l'editor lo ricarica istantaneamente in partita con rollback automatico in caso di errore JSON!
4. Premi **■ Stop** per ripristinare la scena originale (oppure clicca esplicitamente **💾 Keep Simulation Changes** nel menu `▾` se vuoi conservare le modifiche fatte durante la simulazione).

### 20. Esportare la Build Standalone (`.exe`)
1. Clicca l'icona **Platforms / Export Standalone (.exe)** nella barra superiore (accanto ai controlli Play/Stop).
2. Scegli la cartella di destinazione (es. `D:\rde-m50-evidence\STANDALONE\MetallariVsTruzzi`) ed esporta: il packager copia automaticamente eseguibile, `Content/`, scene, UI e dati cartografici GIS (`Saved/gis_fused_navmesh.json`).
