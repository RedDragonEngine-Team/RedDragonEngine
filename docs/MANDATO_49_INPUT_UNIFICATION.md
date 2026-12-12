# MANDATO 49 — Unificazione Input (WS04)

- **API Canonica**: engine_core::dragon_input::DragonInput.
- **Contesti con priorità**: Gameplay (10) < Vehicle (20) < Editor (30) < Dialogue (40) < Ui (50) < Pause (60) < Debug (70).
- **Funzionalità verificate**: deadzone, sensitivity, inversione assi, input buffering (	ick_buffers / consume_buffered), blocco automatico di Gameplay e Vehicle quando Ui, Dialogue o Pause sono attivi.
- **Test verificati**: ui_and_dialogue_contexts_consume_gameplay_movement_and_attacks e xis_deadzone_and_buffer_expiration_behave_deterministically verdi.
