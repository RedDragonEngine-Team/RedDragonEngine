# MANDATO 49 — Unificazione UI (WS03, WS52)

- **API Canonica**: engine_ui::dragon_ui::DragonUiRuntime unifica UiTree (40+ widget UMG), RetainedUiEngine (virtualizzazione fino a 10.000 widget) e UiLayerStack (Hud, Menu, Popup, Modal, Notification, Tooltip, Debug).
- **Focus & Input Consumption**: DragonUiRuntime::blocks_gameplay_input() segnala automaticamente a DragonInput quando un menu, inventario o dialogo è aperto, bloccando movimento e attacchi del personaggio.
- **Test verificati**: 4/4 test dragon_ui e dragon_ui_suite verdi (incluso stress test 10.000 widget).
