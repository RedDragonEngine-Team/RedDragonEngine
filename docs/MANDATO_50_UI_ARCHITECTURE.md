# MANDATO 50 — DRAGONUI ADVANCED ARCHITECTURE (WS03, WS04, WS17, WS18)

## 1. Architettura Retained-Mode Canonica (`DragonUiRuntime`)

`DragonUI` (`crates/engine_ui`) è il singolo framework UI autorevole di RedDragonEngine, 100% agnostico rispetto ai progetti gioco (`test_mandato_13_ui_layer_isolation_and_zero_game_hardcoding` garantisce zero dipendenze da `engine_gameplay`, `engine_render`, `engine_editor` o stringhe specifiche di gioco).

### Responsabilità Unificate in `DragonUiRuntime` (`crates/engine_ui/src/dragon_ui.rs`)
- **`tree: UiTree` + `screens: BTreeMap<String, UiTree>` + `layers: UiLayerStack`**: Gestisce simultaneamente HUD persistente, menu principali, modali, inventari, dialoghi, journal missioni, negozi, mappe e popup con ordinamento Z deterministico (`layer_idx * 500 + widget.style.z_index`) e focus trap automatico sui layer modali.
- **Screen-Space, World-Space, Entity-Anchored & Bone-Anchored UI (`WS03`)**:
  - **Screen-Space & Viewport Overlay**: Risolto tramite `UiTree::build_draw_list_with_profile(ViewportProfile)`.
  - **Entity & Bone Anchors**: `Widget::world_anchor_entity` + `Widget::world_anchor_bone` proiettati tramite `world_space::FloatingAnchorManager::project` con distance scaling, alpha fade e offscreen clamping per frecce ai bordi dello schermo (`WS46`).
  - **3D Interactive Surfaces**: `world_space::WorldSpaceUiSurface::raycast_widget` interseca un raggio 3D `(origin, dir)` con il quad diegetico nello spazio mondo, calcola le coordinate UV/pixel locali ed esegue l'hit-test analitico sui widget della `UiTree` associata.
- **Singolo Backend Condiviso (`crates/engine_ui/src/egui_backend.rs` + `crates/engine_ui/src/paint.rs`)**:
  - `DragonUiEguiBackend` renderizza la slice `&[UiDrawCommand]` con la stessa pipeline sia nel **Dragon UI Designer**, sia in **Play In Editor (PIE)**, sia nello **Standalone (`engine_runtime`)**, mantenendo la UI nitida a risoluzione nativa anche quando il mondo 3D usa risoluzione interna ridotta / upscaling XeSS/TSR e senza applicare TAA, motion blur o tone mapping 3D alla UI finale (`WS17`).
  - `UiPaintCompiler` compila la medesima slice `&[UiDrawCommand]` in batch GPU coalescenti (`UiPaintBatch` per `(clip_rect, texture_id)`) con riuso zero-alloc dei buffer vertici/indici e triangolazione poligonale `earcutr`.

---

## 2. Motore di Layout Avanzato e Responsive (`WS04`)

Ogni `Widget` (`crates/engine_ui/src/lib.rs`) espone:
- `Anchor` (10 preset: `TopLeft..BottomRight`, `Stretch`), `UiRect` (posizione assoluta/relativa), `LayoutConstraints` (`SizeSpec::{Fixed, Percent, Fill(weight), FitContent}`, `min/max width/height`, `aspect_ratio`, `EdgeInsets` margin, `pivot`), `padding: [f32; 4]`, `scale: [f32; 2]`, `rotation_deg: f32`, `z_index: i32`, `clip_children: bool`.
- **Contenitori di Layout Canonici**:
  1. `Canvas` / `HudLayer` (Absolute & Anchored layout)
  2. `HorizontalBox` / `VerticalBox` (Stack panels)
  3. `Overlay` & `Border`
  4. `FlexBox { config: FlexConfig }` (`Row`/`Column`, `JustifyContent::{Start, Center, End, SpaceBetween, SpaceAround}`, `AlignItems::{Start, Center, End, Stretch}`, `wrap`, `gap`, `Fill` weights via `layout::solve_flex_layout`)
  5. `GridPanel` & `UniformGrid`
  6. `WrapBox`
  7. `DockPanel` (`DockEdge::{Top, Bottom, Left, Right, Fill}`)
  8. `ConstraintPanel` (`ConstraintAnchor { left_pct, top_pct, right_pct, bottom_pct, bias_x, bias_y }`)
  9. `ScrollBox` (con propagazione gerarchica di `clip_rect` tramite `intersect_ui_rect` e culling automatico dei figli fuori dallo scissor)
  10. `VirtualizedList` & `VirtualizedGrid` (istanziano/emettono `UiDrawCommand` esclusivamente per la finestra visibile `first..first+max_vis`, scalando a 10.000+ elementi con costo O(visibili))
  11. `SafeAreaBox` & `AspectRatioBox`
  12. `ResponsiveRules` (`BreakpointKind::{Portrait, Compact, Medium, Expanded, Ultrawide}` per 720p, 1080p, 1440p, 4K e 21:9/32:9).

---

## 3. Accessibilità e Navigazione Multi-Dispositivo (`WS18`)

- **Navigazione senza mouse**: `DragonUiRuntime::route_navigation` supporta `Up`, `Down`, `Left`, `Right`, `Next` (`Tab`), `Previous` (`Shift+Tab`), `Confirm` (`Enter` / Gamepad `A`) e `Cancel` (`Esc` / Gamepad `B`) con focus ring ad alta visibilità e ripristino garantito del focus alla chiusura dei layer modali (`previous_focus`).
- **Prompt Dinamici**: `DragonInput::resolve_action_prompt` aggiorna istantaneamente i badge dei tasti (`AbilitySlot`, `InteractionPrompt`, `[action:...]` in `RichText`) in base a `ActiveInputDevice::{KeyboardMouse, Gamepad, Touch}` e alle rimappature utente (`InputRebindingProfile`).
- **Opzioni Accessibilità**: `ThemeTokens::high_contrast()`, `reduced_motion` (salto istantaneo dei tween/timeline senza flash o oscillazioni), `ui_scale` e `ViewportProfile::text_scale`.
