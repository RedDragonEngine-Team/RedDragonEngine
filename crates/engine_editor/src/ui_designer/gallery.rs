//! Widget Gallery (10 Real Presets), Live Design-Token Theme Switcher & Declarative Prefab Exporter.

use super::UiDesignerState;
use engine_core::EngineContext;
use engine_ui::prefab::{apply_theme_to_tree, gallery_presets, UiPrefab, UI_PREFAB_VERSION};
use engine_ui::style::ThemeTokens;
use engine_ui::UiTree;
use std::collections::BTreeMap;

pub(super) fn draw_gallery_and_theme_toolbar(
    ui: &mut egui::Ui,
    tree: &mut UiTree,
    state: &mut UiDesignerState,
    ctx: &EngineContext,
) {
    ui.separator();
    egui::ComboBox::from_id_salt("umg_gallery_presets")
        .selected_text("🎨 Gallery (10)")
        .width(118.0)
        .show_ui(ui, |ui| {
            for preset in gallery_presets() {
                if ui.selectable_label(false, &preset.name).clicked() {
                    state.push_undo(tree);
                    *tree = preset.instantiate(&BTreeMap::new());
                    state.selected_widget = tree.roots.first().copied();
                    ctx.logger.info(
                        "UMG",
                        format!("Loaded Widget Gallery preset '{}'", preset.name),
                    );
                }
            }
        });

    egui::ComboBox::from_id_salt("umg_theme_tokens")
        .selected_text("🌗 Theme")
        .width(92.0)
        .show_ui(ui, |ui| {
            let themes = [
                ThemeTokens::ue5_dark(),
                ThemeTokens::high_contrast(),
                ThemeTokens::studio_light(),
                ThemeTokens::low_resolution_horror(),
            ];
            for th in themes {
                if ui.selectable_label(false, &th.name).clicked() {
                    state.push_undo(tree);
                    apply_theme_to_tree(tree, &th);
                    ctx.logger
                        .info("UMG", format!("Applied Design Token Theme '{}'", th.name));
                }
            }
        });

    if ui
        .small_button("📦 .ron")
        .on_hover_text("Export current UI Tree as declarative UiPrefab (.ron)")
        .clicked()
    {
        let prefab = UiPrefab {
            version: UI_PREFAB_VERSION,
            name: "Exported_UI_Prefab".into(),
            category: "Custom".into(),
            theme_name: "UE5 Dark".into(),
            tree: tree.clone(),
            default_overrides: BTreeMap::new(),
        };
        if let Ok(ron_txt) = prefab.to_ron() {
            let _ = std::fs::create_dir_all("Saved/UI");
            let path = "Saved/UI/exported_prefab.ui.ron";
            if std::fs::write(path, ron_txt).is_ok() {
                ctx.logger
                    .info("UMG", format!("Exported declarative UiPrefab -> {}", path));
            }
        }
    }
}
