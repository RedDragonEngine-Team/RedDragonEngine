# MANDATO 49 — Dragon Editor Report (WS10–WS23, WS66, WS69)

Dragon Editor (crates/engine_editor, 108 file Rust) integra in un unico ambiente:
- **Project Hub & Templates**: project_browser.rs, 	emplates/ (FirstPerson, ThirdPerson, SurvivalHorror, ActionRPG_StylizedAnime).
- **Docking, Outliner, Inspector & Viewport 3D**: docking.rs, ue5_panels.rs, pp/viewport_ops.rs, gizmo.rs (Translate/Rotate/Scale, picking, camera director).
- **Universal Undo/Redo**: pp/universal_undo.rs (64 step transazionali su World, Blueprint, UI, VFX, Materiali, MetaSound, ABP, BT).
- **Content Browser & DragonVault**: ottom_drawer.rs, dragonvault_panel.rs, import_dialog.rs.
- **Play In Editor (PIE)**: pie_loop.rs, pie_combat.rs, ction_rpg_pie.rs (4.062 righe, auto-attivato su Content/Data/abilities.json).
- **Editor specialistici integrati**: Blueprint Editor, Material Editor, MetaSound Editor, UMG UI Designer, Behavior Tree Editor, Dragon Graphics Studio (dragon_graphics_studio.rs), Profiler & AI Console.
