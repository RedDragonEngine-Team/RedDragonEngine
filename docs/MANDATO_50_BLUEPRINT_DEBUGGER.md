# MANDATO 50 — BLUEPRINT DEBUGGER & SANDBOX BUDGETS (`WS61`)

## 1. Breakpoint, Step, Call Stack, Watch & Loop Protection
`GraphDebuggerState` e `GraphRuntimeProfiler` (`crates/engine_scripting/src/sandbox.rs`, `m50_subsystem_nodes.rs`) integrati direttamente nel **Blueprint Editor** (`crates/engine_editor/src/blueprint_editor/mod.rs` & `toolbar.rs`) forniscono:
- **Controlli Esecuzione**: Breakpoint per nodo (`🔴 BP / F9`), `⏸ Pause`, `⏭ Step (F10)`, `▶ Continue / Resume (F5)` ed evidenziazione live dei nodi eseguiti + heatmap termica (`🔥 Heatmap`).
- **Ispezione Runtime**: `Watch Variables`, `Call Stack` live, `Execution Trace` degli ultimi 64 step ed `Error / Sandbox Violation Trace`.
- **Protezione Loop Infiniti (`ExecutionBudget`)**: limiti per frame configurabili per livello di trust (`max_exec_steps`, `max_data_depth`, `max_wall_time_us`) che interrompono immediatamente loop infiniti registrando `SandboxViolationKind::StepBudgetExceeded` senza bloccare l'editor o il gioco.
