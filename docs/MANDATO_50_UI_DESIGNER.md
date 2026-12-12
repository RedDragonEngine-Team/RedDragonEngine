# MANDATO 50 — DRAGON UI DESIGNER & ZERO-CODE UI AUTHORING (WS19–WS23)

## 1. Architettura del Dragon UI Designer (`crates/engine_editor/src/ui_designer/`)

Il **Dragon UI Designer** è integrato nativamente nel **Dragon Editor** (`EditorTab::WidgetBlueprint` e finestra OS sganciabile `DetachablePanel::UiDesigner`) e utilizza il **renderer UI reale** (`engine_ui::egui_backend::DragonUiEguiBackend::paint_command_slice`), eliminando ogni divergenza visiva tra canvas di authoring, Play In Editor e build Standalone.

### Componenti Principali dell'Ambiente Visuale (`WS19`)
1. **Widget Palette Ricercabile (`palette.rs`)**: 8 categorie complete (Common, Panels & Advanced Layouts, Inputs, Lists/Data, Game & Gauges `GaugeBar`/5-Segment/`CharacterPortrait`/`AbilitySlot`/`TargetPanel`/`EnemyNameplate`/`AbilityBanner`/`InteractionPrompt`/`QuestTracker`/`DialoguePanel`/`WorldMap`, Vector Shapes, UI Wizards & Presets).
2. **Hierarchy Tree (`widgets.rs`)**: Visibilità per nodo, indicatore lock `[L]`, badge tipizzato per tutti i 60+ `WidgetKind`, selezione, duplicazione, eliminazione e raggruppamento (`Group` su multi-selezione).
3. **Interactive WYSIWYG Canvas (`canvas.rs`)**:
   - **Righelli Pixel** (superiore e laterale con tacche ogni 100 px), **Pan** (`Middle-Mouse` o `Alt+Drag`) e **Zoom** (`Ctrl+Rotella` o preset `50%..100%` / `Auto Fit`).
   - **8 Maniglie di Ridimensionamento Attive** (`TopLeft`, `TopEdge`, `TopRight`, `LeftEdge`, `RightEdge`, `BottomLeft`, `BottomEdge`, `BottomRight`), **Multi-Selection** (`Shift+Click`), **Align** (`L/CH/R/T/CV/B/FillW/FillH`), **Grid Snap** (`Off/4/8/16 px`), **Smart Center Guides** e **Undo/Redo** a 32 livelli.
   - Salvataggio/caricamento diretto nel progetto attivo (`Content/UI/<WidgetName>.ui.json` + `Saved/ui/<WidgetName>.ui.json`) ed esportazione prefab riutilizzabili (`Content/UI/Prefabs/<WidgetName>.uiprefab.{json,ron}`).

---

## 2. Inspector Avanzato Categorizzato (`WS20`) e Widget Event Graph (`WS21`)

- **Filtro Ricerca Proprietà** in tempo reale (`Filter properties...`) + **CopyStyle / PasteStyle**.
- **Categorie complete (`mod.rs` + `inspector_ext.rs`)**:
  - *Slot & Layout*, *Transform & Padding*, *Appearance* (colori, **Chamfer `[TL,TR,BR,BL]`**, **Skew X trapezoidale**, **Multi-Stop Gradient** con angolo arbitrario, **Emissive Outer Glow**, **Independent Corner Radii** e **Importatore SVG Path Mask**), *Gauge & Multi-Layer Progress*, *Typography & Content*, *Material & Texture*, *Interaction & Focus* (`Enabled`, `Focusable`, `Clip Children`, `Tab Order`, `HitTestVisibility`), *MVVM Data Binding* (`PropertyBindingSpec` multi-proprietà), *Events & Visual Graph* (`+ Hover`, `+ Leave`, `+ Focus`, `+ Click`, `+ Drop` che generano direttamente il nodo evento nel `BlueprintGraph` embedded del widget!), *Accessibility, Responsive & Prefab Overrides*.

---

## 3. Timeline Animazioni, Theme Editor e UI Debugger (`WS22`)

Il dock inferiore del Designer (`draw_designer_bottom_dock`) offre tre ambienti integrati:
1. **🎬 Animation Timeline**: Creazione clip `UiAnimationClip`, aggiunta tracce (`TimelineProperty`), editing keyframe `(t, v)` e anteprima immediata.
2. **🎨 Theme & States**: Modifica live dei token globali (`DesignTokenStore`: `color.primary`, `color.accent`, `color.surface`, `color.border`) con propagazione istantanea ai widget collegati ed editor degli override per stato (`Hovered`, `Focused`, `Pressed`, `CriticalHealth`).
3. **🔍 Preview & UI Debugger**:
   - Multi-risoluzione (`1280x720`, `1920x1080`, `2560x1440`, `3840x2160`, `3440x1440 21:9 Ultrawide`).
   - 8 preset di simulazione dati (**chiaramente marcati dal watermark `SIMULATED DESIGNER PREVIEW`** per distinguerli dalla validazione runtime reale): *Salute Piena*, *Salute Critica*, *Nemico Selezionato*, *Abilità Cooldown*, *Inventario Vuoto*, *Inventario Pieno*, *Missione Completata*, *Dialogo Attivo*.
   - Overlay diagnostici `Hit-Test Bounds`, `Focus Graph`, `UiLayoutLinter`, contatori `UiPaintStats` (widget logici vs renderizzati, batch GPU, vertici, microsecondi) e `Event Propagation Trace` (`Capture -> Target -> Bubble`).

---

## 4. Cinque+ Interfacce Complete Create Senza Codice Rust Specifico (`WS23`)

Tutte le interfacce del progetto `MetallariVsTruzzi` sono salvate come puri file dati `.ui.json` in `projects/MetallariVsTruzzi/Content/UI/` (e sincronizzate in `Saved/ui/`), verificate con round-trip completo (salvataggio → chiusura → riapertura → modifica → compilazione draw list):
1. `WBP_MetallariActionHUD.ui.json` (HUD completo Metal Anime)
2. `WBP_MainMenu.ui.json` (Menu Principale)
3. `WBP_Inventory.ui.json` (Inventario & Equipaggiamento Drag & Drop)
4. `WBP_NpcDialogue.ui.json` (Dialogo NPC con ritratti, typewriter e scelte condizionali)
5. `WBP_QuestJournal.ui.json` (Quest Journal)
*(più `WBP_Shop.ui.json` e `WBP_WorldMap.ui.json`, e il tema `Content/UI/Themes/metal_anime.theme.json`)*.
