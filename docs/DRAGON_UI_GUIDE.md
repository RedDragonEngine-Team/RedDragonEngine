# DragonUI Professional Guide (WS06–WS10)

## Architecture
- **Retained Incremental Engine** (`crates/engine_ui/src/dragon_ui_suite.rs`): `RetainedUiEngine` tracks per-widget dirty bitflags (`DIRTY_LAYOUT`, `DIRTY_STYLE`, `DIRTY_BINDING`, `DIRTY_PAINT`), caches anchored `UiRect` results, culls off-screen widgets, and avoids rebuilding clean subtrees.
- **Virtualization**: `VirtualizedList` and `VirtualizedGrid` materialize only the visible viewport window (+ overscan) over 10,000+ inventory or log rows.
- **Live Data Binding**: `apply_gameplay_bindings` binds `UiDataContext` values (progress bars, formatted labels, conditional visibility) and marks only changed widgets dirty.
- **12 Original Themes**: `ModernDark`, `MinimalLight`, `Anime`, `Fantasy`, `DarkFantasy`, `Cyberpunk`, `SciFi`, `Military`, `Racing`, `Horror`, `Cartoon`, `ElegantCinematic`.
- **6 Genre Preset Families**: RPG/MMO, Fighting, Open World, Racing, FPS, Universal (`DragonUiPresetLibrary`).
- **UI Designer Document**: `UiDesignerDocument` provides undo/redo, responsive/mobile/gamepad viewport presets, and JSON save/reopen round-trips.
- **Localization & Accessibility**: `DragonLocalizationSuite` (IT, EN, JA non-Latin, AR RTL, fallback, pluralization) and `DragonAccessibilityProfile` (high contrast, Okabe-Ito colorblind palettes, text scale, reduced motion, subtitles).

## Renderer Boundary
Zero direct modifications to `engine_render`. All rendering continues through existing `UiDrawCommand` contracts.

## Verification
```powershell
$env:CARGO_TARGET_DIR = "D:\rde-p01-target"
cargo test -p engine_ui
```
