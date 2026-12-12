# MANDATO 50 — DRAGONUI MVVM DATA BINDING & REUSABLE UI PREFABS (WS14, WS15)

## 1. Modello MVVM Osservabile ed Esecuzione Incrementale (`MvvmViewModelStore`)

`DragonUI` disaccoppia completamente i widget dai dettagli interni dei sistemi gameplay tramite `MvvmViewModelStore` (`crates/engine_ui/src/advanced_system.rs`) e `ReactiveBindingStore` (`crates/engine_ui/src/binding.rs`).

### Funzionalità Principali
- **Binding Multi-Proprietà per Singolo Widget**: `Widget::bindings: Vec<PropertyBindingSpec>` consente di collegare contemporaneamente su uno stesso widget proprietà indipendenti:
  - `HeroHP.Value` → `Player.Health`
  - `HeroHP.MaxValue` → `Player.MaxHealth`
  - `HeroHP.TrailValue` → `Player.HealthTrail`
  - `HeroHP.ShieldValue` → `Player.Shield`
  - `TargetPanel.Visible` → `Targeting.HasTarget`
  - `TargetPanel.Text` → `Target.DisplayName`
  - `AbilitySlot_0.CooldownFrac` → `Abilities.0.RemainingCooldown`
  - `QuestTracker.CollectionItems` → `Quest.ActiveObjectives`
  - `InteractionPrompt.Text` → `Interaction.CurrentActionLabel`
- **Modalità di Binding (`BindingMode`)**:
  - `OneWay`: Dal ViewModel gameplay verso la UI.
  - `TwoWay`: Bidirezionale (es. `Slider` volume, `Checkbox` sottotitoli/opzioni, `ToggleSwitch`, `TextInput`) con guardia anti-ciclo `in_flight` che impedisce loop infiniti di notifica.
  - `OneTime`: Valutato una sola volta al mount/inizializzazione e poi rimosso automaticamente dalle sottoscrizioni attive.
- **Converter, Formatter e Null/Default Handling (`BindingConverter`)**:
  - `Identity`
  - `DivideByPath(String)` (rapporti calcolati come `Player.Health / Player.MaxHealth`)
  - `Not`, `GreaterThan(f32)`, `LessOrEqual(f32)` (visibilità e stati condizionali)
  - `MapRange { in_min, in_max, out_min, out_max }`
  - `FormatTemplate(String)` (es. `"Lv.{0}"`, `"{value}%"`)
  - Valori di fallback espliciti (`fallback_text`, `fallback_float`) in assenza del dato.
- **Aggiornamento Incrementale (Zero Polling Indiscriminato)**:
  - `MvvmViewModelStore::set_f32` quantizza il rumore numerico sub-pixel (`1e-4`) e salta la marcatura `dirty_paths` se il valore non è cambiato (`skipped_equal`).
  - `DragonUiRuntime::tick` ispeziona `viewmodel.has_dirty()`: nei frame in cui nessuna proprietà osservata cambia, il costo di data binding è **O(1) con 0 widget attraversati** (verificato dal test `mvvm_incremental_binding_timeline_and_validated_drag_drop_commands`).

---

## 2. Componenti Riutilizzabili e UI Prefabs (`WS15`)

`UiPrefab` (`crates/engine_ui/src/prefab.rs`) permette di salvare sotto-alberi complessi (`PlayerStatusPanel`, `EnemyNameplate`, `AbilitySlot`, `InventoryItem`, `DialogueChoice`, `QuestEntry`, `ShopItem`, `NotificationCard`) come asset riutilizzabili versionati (`UI_PREFAB_VERSION`) sia in JSON sia in RON:
- **Nested Prefabs**: `UiPrefab::instantiate_into_tree` rimappa tutti gli UUID interni e innesta il prefab sotto qualsiasi contenitore padre.
- **Override per Istanza & Propagazione**: Ogni modifica locale su un'istanza registra il nome della proprietà in `Widget::prefab_overrides: BTreeSet<String>`. Quando il prefab principale viene aggiornato, `UiPrefab::propagate_updates_to_tree` aggiorna tutte le proprietà ereditate delle istanze collegate preservando intatti gli override espliciti, mentre `UiPrefab::revert_override` consente il ripristino selettivo o completo ai valori del prefab sorgente.
