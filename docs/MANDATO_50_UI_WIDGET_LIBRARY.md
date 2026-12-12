# MANDATO 50 — DRAGONUI COMPLETE WIDGET LIBRARY & GAUGE SYSTEM (WS05, WS07, WS08)

## 1. Libreria Completa dei Componenti Canonici (`WidgetKind`)

Tutti i widget risiedono in `crates/engine_ui/src/lib.rs` (`WidgetKind`), sono serializzabili in `.ui.json` / `.uiprefab.ron`, componibili gerarchicamente in `UiTree`, stilizzabili tramite `WidgetStyle` + `ThemeTokens` e renderizzati da `DragonUiEguiBackend` e `UiPaintCompiler`.

### A. Componenti Base
- `Text`, `RichText` (markup dichiarativo sicuro `[b]`, `[i]`, `[u]`, `[color=#HEX]`, `[size=...]`, `[icon:...]`, `[action:...]`)
- `Image`, `CircularThrobber` (animated indicator), `Shape` (`Rectangle`, `RoundedRect`, `Circle`, `Ellipse`, `Line`, `Polygon`, `Arc`, `Ring`, `Sector`, `Polyline`, `Bezier`)
- `Button`, `ToggleSwitch`, `Checkbox`, `KeybindButton`
- `Slider`, `RangeSlider`, `Knob`, `SpinBox` (numeric input)
- `ComboBox` (dropdown), `TextInput`
- `ColorPicker`, `Divider` (separator), `Spacer`

### B. Componenti Complessi
- `Panel`, `Window` (draggable, closable), `Modal` (con backdrop & focus trap)
- `Tooltip`, `ContextMenu`
- `TabBar` + `WidgetSwitcher`, `Accordion`, `TreeView`, `DataGrid`, `ListView`, `VirtualizedList`, `VirtualizedGrid`
- `NotificationToast`, `ScrollBox`, `BackgroundBlur`

### C. Componenti Specifici per Videogiochi (100% Componibili e Agnostici)
- **`GaugeBar { config: GaugeConfig }`** (`WS07` — sostituisce e generalizza Health Bar, Shield Bar, Stamina Bar, Mana Bar, Energy Bar, Segmented Bar, Experience Bar, Boss Health Bar):
  - Orientamenti: `Horizontal`, `Vertical`, `Radial`, `Bidirectional`, `AlongPath`.
  - Segmentazione: continua (`segments = 0`) oppure segmentata (`segments = 5` inclinati con `skew_x`, inclusi segmenti di larghezza variabile tramite `segment_weights: Vec<f32>`).
  - Geometria non rettangolare: `chamfer: [f32; 4]` (profilo trapezoidale/metallico), `skew_x: f32`, oppure qualsiasi maschera poligonale/vettoriale arbitraria tramite `mask_polygon: Vec<[f32; 2]>` / `parse_svg_polygon_path`.
  - Layer multipli: riempimento gradiente multi-stop (`fill_gradient`), **delayed damage trail** (`trail_value` / `trail_color` con decadimento fluido indipendente dagli FPS), **shield overlay** (`shield_value` / `shield_color`), **temporary bonus** (`bonus_value`), **regen/damage preview**, **critical low-HP pulse** (`critical_threshold`, `critical_pulse_hz`), **overflow**, **tick marks** (`tick_marks: Vec<f32>` per fasi boss) ed etichette (`None`, `Numeric`, `Fraction`, `Percent`, `Custom("{value} / {max} HP")`).
- **`CharacterPortrait`**: Silhouette/ritratto con `hair_overflow_px`, cornice metallica angolare personalizzabile, badge livello opzionale e varianti cromatiche/stato (`normal`, `damage`, `critical`).
- **`AbilitySlot`**: Icona texture, sweep di cooldown e timer numerico, costo energia, glow `AbilityReady` e badge dinamico del tasto/gamepad collegato a `DragonInput`.
- **`Slot` & `ActionHotbar`**: Slot inventario/equipaggiamento/hotbar con icona, stack counter `xN` e supporto nativo Drag & Drop validato (`TypedDragPayload`).
- **`TargetPanel`**: Pannello bersaglio angolare con ritratto, nome, livello, barra HP con damage trail e indicatore lock-on/boss.
- **`EnemyNameplate`**: Nameplate ancorata nello spazio mondo sopra i nemici con livello, nome, barra HP + damage trail, corona boss/elite, chevron lock-on e tag di stato.
- **`AbilityBanner`**: Banner dinamico inclinato con scia/pennellata, accento cromatico, titolo abilità dai dati di gioco e badge chord/input.
- **`InteractionPrompt`**: Prompt contestuale adattivo al dispositivo attivo con **progress ring** circolare per le interazioni `Hold` e lista di opzioni secondarie.
- **`QuestTracker`**: Titolo missione, categoria e lista obiettivi con stato di completamento e contatori `(progress/required)`.
- **`DialoguePanel`**: Doppio slot ritratto (protagonista + interlocutore), nome/titolo speaker, testo `RichText` con effetto **typewriter** progressivo (`visible_chars`), scelte multiple con evidenziazione selezione e motivazioni di blocco sulle scelte disabilitate.
- **`Minimap` & `WorldMap`**: Cartografia vettoriale reale basata su `CartographicViewData` (strade, impronte edifici, rotta GPS, freccia giocatore, nord, marker nemici/NPC/missioni/negozi/waypoint, maschera circolare con bordo speciale animato o mappa fullscreen con pan/zoom/legenda).
- **`ComboCounter`**, **`DamageNumber`**, **`CompassBar`**, **`Crosshair`**.

---

## 2. Tipografia, RichText e Localizzazione (`WS08`)

- `crates/engine_ui/src/typography.rs` + `crates/engine_ui/src/text_i18n.rs`:
  - Supporto completo UTF-8 / Unicode (italiano con caratteri accentati `àèéìòù`, inglese e set internazionali, riordino BiDi `reorder_bidi_visual`, wrapping per parola `wrap_text`).
  - `parse_rich_text` permette stili multipli nella stessa stringa (`[b]`, `[i]`, `[u]`, `[color=#FFD740]`, `[size=1.3]`), icone inline `[icon:star]` e glifi dinamici dei comandi `[action:Interact]` risolti live da `DragonInput`.
  - `reveal_rich_text(&spans, visible_chars)` alimenta l'effetto **typewriter** nei dialoghi preservando intatti i tag di formattazione senza mai mostrare parentesi quadre troncate.
  - `LocalizationTable` supporta bundle lingua (`it-IT`, `en-US`), sostituzione parametri `{name}` e regole di pluralizzazione.
