# MANDATO 50 — DRAGONUI TYPED EVENT SYSTEM, PROPAGATION & STATE MACHINE (WS10, WS11, WS12, WS16)

## 1. Modello Canonico Tipizzato a 60+ Eventi (`CanonicalUiEventType`)

Definito in `crates/engine_ui/src/advanced_system.rs`, unifica tutte le famiglie di eventi UI sotto un singolo payload tipizzato (`UiEventPayload`):

- **Pointer & Mouse**: `OnPointerEnter`, `OnPointerLeave`, `OnPointerMove`, `OnPointerDown`, `OnPointerUp`, `OnPointerCancel`, `OnClick`, `OnDoubleClick`, `OnRightClick`, `OnMiddleClick`, `OnHover`, `OnHoverStart`, `OnHoverEnd`, `OnLongPress`, `OnWheel`.
- **Drag & Drop**: `OnDragStart`, `OnDragMove`, `OnDragEnter`, `OnDragOver`, `OnDragLeave`, `OnDrop`, `OnDragEnd`, `OnDragCancel`.
- **Focus & Navigazione**: `OnFocus`, `OnFocusLost`, `OnFocusWithin`, `OnFocusWithinLost`, `OnNavigationEnter`, `OnNavigationExit`, `OnNavigateUp`, `OnNavigateDown`, `OnNavigateLeft`, `OnNavigateRight`, `OnSubmit`, `OnCancel`.
- **Tastiera & Gamepad**: `OnKeyDown`, `OnKeyUp`, `OnKeyRepeat`, `OnTextInput`, `OnGamepadButtonDown`, `OnGamepadButtonUp`, `OnAnalogInput`, `OnActionPressed`, `OnActionReleased`.
- **Valori & Stato**: `OnValueChanged`, `OnValueCommitted`, `OnSelectionChanged`, `OnChecked`, `OnUnchecked`, `OnEnabled`, `OnDisabled`, `OnVisibilityChanged`, `OnExpanded`, `OnCollapsed`, `OnOpen`, `OnClose`.
- **Lifecycle & Layout**: `OnCreated`, `OnMounted`, `OnUnmounted`, `OnDestroyed`, `OnLayoutChanged`, `OnResize`, `OnAnimationStarted`, `OnAnimationFinished`, `OnAnimationInterrupted`, `OnTransitionStarted`, `OnTransitionFinished`, `OnDataChanged`.

Ogni `WidgetEventRule` su un widget può eseguire una catena di `UiEventBindingAction`:
1. `BlueprintGraphEvent { event_node }` (collegamento diretto al Visual Scripting / Widget Event Graph)
2. `GameplayCommand { command, argument }` (apertura/chiusura finestre, attivazione abilità, scelta dialogo, distruzione sicura)
3. `PlayUiAnimation { clip_name }`
4. `PlayAudioCue { cue_id }`
5. `SetWidgetProperty { target_widget_name, property, value }`
6. `EmitCustomEvent { topic, payload }` (pubblicato su `EventBus` e `HookRegistry`)
7. `StopPropagation` e `PreventDefault`.

---

## 2. Propagazione Capture → Target → Bubble e Sicurezza (`WS11`)

Implementata in `DragonUiRuntime::dispatch_canonical_event` (`crates/engine_ui/src/dragon_ui.rs`):
1. **Capture Phase**: Dalla radice della `UiTree` fino al genitore diretto del widget target (`rule.capture_phase == true`).
2. **Target Phase**: Sul widget colpito dall'hit-test geometrico o detentore del focus.
3. **Bubble Phase**: Dal genitore diretto fino alla radice (`rule.capture_phase == false`).

### Casi Limite e Protezione del Mondo 3D
- **Hit-Test Geometrico & Visibilità**: `DragonUiRuntime::hit_test_interactive` rispetta `HitTestVisibility::{Visible, SelfHitTestInvisible, HitTestInvisible}`, lo scissor `clip_rect`, lo stato `enabled`, le forme analitiche (`ShapeKind::hit_test_point`, poligoni custom `custom_polygon`) e il focus-trap `min_z` del layer modale attivo.
- **Zero Click Accidentali sul Mondo 3D**: Quando il puntatore interagisce con un widget o un layer modale/dialogo è aperto, `DragonUiEguiBackend` imposta `DragonInput::pointer_consumed_by_ui = true` e sincronizza `InputContextKind::{Ui, Dialogue, Pause}`, bloccando istantaneamente attacchi e movimento 3D.
- **Coda di Mutazione Differita (`DeferredTreeMutation`)**: Distruggere un widget (`destroy_widget`) o aprire/chiudere finestre durante una callback evento non muta la `UiTree` a metà iterazione, prevenendo qualsiasi panic o riferimento invalido (verificato dal test unitario `capture_target_bubble_propagation_and_safe_destroy_during_callback`).

---

## 3. UI State Machine (`WS12`) e Drag & Drop Validato (`WS16`)

- **`WidgetStateMachine`**: Combina i 30 flag standard (`WidgetStateFlags`: `HOVERED`, `PRESSED`, `FOCUSED`, `SELECTED`, `DISABLED`, `CHECKED`, `DRAGGING`, `COOLDOWN`, ecc.) con stati semantici arbitrari (`custom_states: BTreeSet<String>`, es. `"LowHealth"`, `"CriticalHealth"`, `"AbilityReady"`, `"TargetLocked"`, `"QuestCompleted"`, `"ItemLegendary"`, `"DialogueSpeaking"`), calcolando pesi di blend temporali `state_weights` e risolvendo gli override visivi in ordine deterministico.
- **Command-Driven Drag & Drop**: Trascinare uno `Slot` inventario o `AbilitySlot` visualizza il drag ghost e, al rilascio (`OnDrop`), non modifica mai direttamente l'inventario: emette un comando tipizzato `UiGameplayCommand` (`MoveOrSwapInventorySlot`, `MergeInventoryStack`, `SplitInventoryStack`, `EquipFromInventory`, `AssignHotbarAbility`) validato ed eseguito dal Gameplay Framework.
