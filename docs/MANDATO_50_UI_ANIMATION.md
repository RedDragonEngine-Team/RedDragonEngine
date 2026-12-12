# MANDATO 50 — DRAGONUI ANIMATION FRAMEWORK (WS13)

## 1. Architettura Timeline, Keyframe e Spring Physics

Il sistema di animazione UI di `DragonUI` (`crates/engine_ui/src/animation.rs` + `crates/engine_ui/src/advanced_system.rs`) unifica tre livelli complementari valutati ad ogni frame da `DragonUiRuntime::tick(dt)`:

1. **Tween & Interruzioni Morbide (`UiAnimator` / `UiTween`)**:
   - Quando una nuova animazione viene avviata su una coppia `(WidgetId, AnimProperty)` già in corso, `UiAnimator::play` campiona il valore istantaneo `existing.current_value()` come nuovo punto di partenza `from`, garantendo transizioni prive di scatti visivi (`Interruptible animation`).
2. **Sequencer Multi-Track a Keyframe (`UiAnimationClip` / `UiAnimationTrack` / `UiKeyframe`)**:
   - Serializzato direttamente all'interno di `UiTree::animations: BTreeMap<String, UiAnimationClip>`.
   - Ogni traccia indirizza un widget per nome stabile (`widget_name`) e anima una delle 20 proprietà `TimelineProperty`:
     - Geometria e Trasformazione: `PosX`, `PosY`, `Width`, `Height`, `ScaleX`, `ScaleY`, `RotationDeg`.
     - Stile, Materiali e Indicatori: `Opacity`, `GlowRadius`, `GaugeValue`, `TypewriterProgress`, `UvOffsetX`, `UvOffsetY`, `BgColorR/G/B/A`, `BorderColorR/G/B`.
   - Ogni keyframe supporta sia preset analitici (`Easing::{Linear, EaseInQuad, EaseOutQuad, EaseInOutQuad, EaseOutCubic, EaseOutBack, EaseOutElastic, Spring}`) sia curve **Cubic Bézier** arbitrarie `CurveMode::CubicBezier([x1, y1, x2, y2])` risolte tramite bisezione/Newton, oltre a `notify_event: Option<String>` per sincronizzare audio o Blueprint su frame precisi.
   - Supporta `delay_s`, `looping`, `ping_pong`, reverse playback (`speed < 0.0`) e composizione parallela di più clip attivi in `UiTimelinePlayer::active_clips`.
3. **Fisica Elastica Smorzata (`SpringState`)**:
   - Oscillatore armonico reale $F = -k (x - x_{\text{target}}) - c \dot{x}$ (`stiffness`, `damping`) integrato con passo protetto `dt.clamp(0.0, 0.05)` per hover pop dei pulsanti, apertura finestre inventario, pulsazione lock-on e ritorno elastico.

---

## 2. Esempi Concreti Integrati nel Runtime e nel Progetto

- **Hover / Press su Pulsanti**: Transizione fluida di `scale` (`1.0 -> 1.03 -> 0.98`) e colore/bordo tramite `WidgetStateMachine` + `SpringState`.
- **Danno su Barra HP (`GaugeBar`)**: Decadimento temporale della barra ritardata (`trail_value`), flash sul bordo e pulsazione sinusoidale `critical_pulse_hz` quando la salute scende sotto `critical_threshold` (`25%`).
- **Energia Segmentata (5 segmenti)**: Riempimento progressivo per singolo segmento e pulsazione emissiva ciano/bianca quando tutti i 5 segmenti sono carichi (`frac >= 0.995`).
- **Ability Banner (`Heavy Punch`, `Guitar Strike`, `Guitar Shockwave`, `Scream of the Damned`)**: Entrata laterale rapida con scia (`slide_progress`), sosta leggibile e dissolvenza in uscita sincronizzata con l'evento reale dell'abilità.
- **Accessibilità (`reduced_motion`)**: Quando `ThemeTokens::reduced_motion` è attivo, tutti i clip e tween saltano immediatamente allo stato finale senza flash né movimenti rapidi.
