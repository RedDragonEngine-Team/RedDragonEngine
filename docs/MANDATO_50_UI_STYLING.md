# MANDATO 50 — DRAGONUI STYLING, ANIMATION TIMELINE & MVVM DATA BINDING (WS06, WS09, WS13, WS14, WS15)

## 1. Personalizzazione Grafica Estrema e Temi (`WS06`, `WS09`)

- **Proprietà Visive Avanzate (`WidgetStyle`)**:
  - Colori RGBA, **gradienti multi-stop** (`Vec<GradientStop>`) lineari ad angolo arbitrario (`gradient_angle_deg`), radiali e angolari con interpolazione reale per-vertice su mesh poligonali triangolate via `earcutr`.
  - **Forme Non Rettangolari**: `chamfer: [f32; 4]` (tagli diagonali asimmetrici per cornici metalliche/anime), `skew_x: f32` (barre e banner trapezoidali/parallelogrammi), `corner_radii: Option<CornerRadii>` per singolo angolo, `nine_slice: Option<NineSlice>`, `ShapeKind` (cerchi, ellissi, archi, anelli, settori, poligoni, polilinee, curve di Bézier cubiche) e importatore sicuro di path vettoriali SVG (`parse_svg_polygon_path` per `M/L/H/V/Q/C/Z`) utilizzabile anche come maschera `custom_polygon` o `GaugeConfig::mask_polygon`.
  - **Effetti Superficiali**: `glow_color` + `glow_radius`, `inner_shadow`, `outer_shadow`, `background_texture` con `uv_offset` e `uv_scale`, `blend_mode`.
- **Design System & Token Centralizzati (`ThemeTokens`, `DesignTokenStore`, `ThemeRegistry`)**:
  - Supporta 11 temi built-in (inclusi `"Metal Anime"`, `"UE5 Dark"`, `"Fantasy"`, `"Sci-Fi"`, `"Horror"`, `"Minimal"`, `"High Contrast"`) più temi di progetto serializzati in `.theme.json`.
  - `DragonUiRuntime::update_global_token(token_name, value)` aggiorna istantaneamente tutti e soli i widget collegati tramite `token_bindings` preservando gli override locali per istanza.

---

## 2. UI Animation Framework (`WS13`)

Definito in `crates/engine_ui/src/animation.rs` e `crates/engine_ui/src/advanced_system.rs` (`UiAnimationClip`, `UiAnimationTrack`, `UiKeyframe`, `UiTimelinePlayer`):
- **Curve & Fisica**: `Easing` (`Linear`, `EaseInQuad`, `EaseOutQuad`, `EaseInOutQuad`, `EaseOutCubic`, `EaseOutBack`, `EaseOutElastic`, `Spring`), **Cubic Bézier** arbitraria `CurveMode::CubicBezier([x1, y1, x2, y2])` risolta numericamente, e oscillatore armonico smorzato reale `SpringState` (`stiffness`, `damping`).
- **Controllo Riproduzione**: `delay_s`, `looping`, `ping_pong`, velocità/reverse (`speed < 0`), interruzione morbida e rispetto automatico di `reduced_motion`.
- **Canali Animabili (`TimelineProperty`)**: `PosX`, `PosY`, `Width`, `Height`, `ScaleX`, `ScaleY`, `RotationDeg`, `Opacity`, `GlowRadius`, `GaugeValue`, `TypewriterProgress`, `UvOffsetX/Y`, `BgColorR/G/B/A`, `BorderColorR/G/B`.
- I clip sono serializzati direttamente dentro `UiTree::animations` e modificabili nella timeline dell'editor.

---

## 3. MVVM Data Binding Incrementale e UI Prefabs (`WS14`, `WS15`)

- **`MvvmViewModelStore` (`PropertyBindingSpec`)**:
  - Ogni widget può dichiarare binding multipli (`Widget::bindings: Vec<PropertyBindingSpec>`) verso qualsiasi `BindingTargetProperty` (`Value`, `MaxValue`, `TrailValue`, `ShieldValue`, `CooldownFrac`, `Text`, `Subtitle`, `Visible`, `Enabled`, `ImageAsset`, `TintColor`, `CustomState`, `CollectionItems`).
  - Modalità `OneWay`, `TwoWay` (con protezione anti-ciclo `in_flight` su `Checkbox`, `ToggleSwitch`, `Slider`, `TextInput`) e `OneTime`.
  - Converter e Formatter integrati: `DivideByPath("Player.MaxHealth")`, `GreaterThan`, `LessOrEqual`, `Not`, `MapRange`, `FormatTemplate("Lv.{0}")` e collezioni osservabili (`Inventory.Items`, `Quest.ActiveObjectives`).
  - **Zero Polling Inutile**: `MvvmViewModelStore` traccia esclusivamente i `dirty_paths` effettivamente mutati (con quantizzazione anti-jitter `< 1e-4` sui float); quando i dati gameplay non cambiano, `DragonUiRuntime::tick` esegue **0 push** (`mvvm_dirty_updates == 0`).
- **`UiPrefab` (`crates/engine_ui/src/prefab.rs`)**:
  - Serializzazione versionata in JSON e RON con validazione di sicurezza sugli hook, istanziazione nested (`instantiate_into_tree` con rimappatura UUID), tracciamento degli override espliciti per istanza (`Widget::prefab_overrides`), propagazione controllata dal prefab padre alle istanze (`propagate_updates_to_tree`) e ripristino singolo o totale degli override (`revert_override`).
