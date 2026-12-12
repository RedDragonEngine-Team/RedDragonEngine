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
        .width(114.0)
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
        .selected_text(
            tree.theme_name
                .as_deref()
                .map(|s| format!("🌗 {}", s))
                .unwrap_or_else(|| "🌗 Theme".into()),
        )
        .width(118.0)
        .show_ui(ui, |ui| {
            let themes = [
                ThemeTokens::metal_anime(),
                ThemeTokens::ue5_dark(),
                ThemeTokens::anime_vibrant(),
                ThemeTokens::fantasy_parchment(),
                ThemeTokens::scifi_holo(),
                ThemeTokens::horror_minimal(),
                ThemeTokens::minimal_clean(),
                ThemeTokens::high_contrast(),
                ThemeTokens::studio_light(),
            ];
            for th in themes {
                if ui.selectable_label(false, &th.name).clicked() {
                    state.push_undo(tree);
                    tree.theme_name = Some(th.name.clone());
                    apply_theme_to_tree(tree, &th);
                    state.preview_runtime.switch_theme(&th.name);
                    ctx.logger
                        .info("UMG", format!("Applied Design Token Theme '{}'", th.name));
                }
            }
        });

    if ui
        .small_button("📦 Prefab")
        .on_hover_text("Export current UI Tree as reusable UiPrefab (.uiprefab.json & .ron)")
        .clicked()
    {
        let wname = if state.active_widget_name.is_empty() {
            "Exported_UI_Prefab".to_string()
        } else {
            state.active_widget_name.clone()
        };
        let prefab = UiPrefab {
            version: UI_PREFAB_VERSION,
            name: wname.clone(),
            category: "ProjectUI".into(),
            theme_name: tree
                .theme_name
                .clone()
                .unwrap_or_else(|| "Metal Anime".into()),
            tree: tree.clone(),
            default_overrides: BTreeMap::new(),
        };
        let base_dir = state
            .project_root
            .clone()
            .unwrap_or_else(|| std::path::PathBuf::from("."));
        let dir = base_dir.join("Content/UI/Prefabs");
        let _ = std::fs::create_dir_all(&dir);
        if let Ok(ron_txt) = prefab.to_ron() {
            let _ = std::fs::write(dir.join(format!("{}.uiprefab.ron", wname)), ron_txt);
        }
        if let Ok(json_txt) = prefab.to_json() {
            let p = dir.join(format!("{}.uiprefab.json", wname));
            if std::fs::write(&p, json_txt).is_ok() {
                ctx.logger
                    .info("UMG", format!("Exported UiPrefab -> {}", p.display()));
            }
        }
    }
}
