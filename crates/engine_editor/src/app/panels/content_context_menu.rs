//! Authentic Unreal Engine 5 Content Browser Context Menu (`+ Add` & Right-Click).
//! Matches the UE5 Content Browser menu structure:
//! - Search bar (`Start typing to search`)
//! - `GET` section (`Import to Current Folder`, `Add Feature or Content Pack...`, `Fab`)
//! - `CREATE` section (`New Folder`, 7 UE5 Basic Assets with color badges, and all 20 UE5 Category Submenus).

use crate::app::editor_tabs::EditorTab;
use crate::{theme, EditorApp};
use egui::{Color32, RichText, Rounding, Vec2};
use engine_core::world::World;
use glam::Vec3;

#[derive(Clone)]
struct NewLevelDialogState {
    open: bool,
    name: String,
    target_folder: String,
    template: u8,
    open_after_create: bool,
    just_opened: bool,
    confirm_cancel: bool,
}

impl Default for NewLevelDialogState {
    fn default() -> Self {
        Self {
            open: false,
            name: "L_NewLevel".into(),
            target_folder: "Maps".into(),
            template: 0,
            open_after_create: true,
            just_opened: false,
            confirm_cancel: false,
        }
    }
}

const NEW_LEVEL_DLG_ID: &str = "ue5_new_level_dialog_state";

#[allow(dead_code)]
#[derive(Clone, Copy)]
enum MenuAction {
    ImportToCurrentFolder,
    OpenPlugins,
    NewFolder,
    AnimationBlueprint,
    AnimMontage,
    BlendSpace,
    SkeletalMesh,
    BlueprintClass(&'static str),
    BlueprintFunctionLibrary,
    BlueprintInterface,
    BlueprintMacroLibrary,
    Enumeration,
    Structure,
    EditorUtilityBlueprint,
    EditorUtilityWidget,
    Level,
    LevelSequence,
    Material,
    MaterialInstance,
    NiagaraSystem,
    MetaSoundSource,
    MetaSoundPatch,
    SoundCue,
    SoundAttenuation,
    SoundMix,
    SoundSubmix,
    BehaviorTree,
    WidgetBlueprint,
    CreateDataAsset(&'static str, &'static str),
}

struct MenuItem {
    label: &'static str,
    category: &'static str,
    badge: &'static str,
    color: Color32,
    action: MenuAction,
}

fn draw_section_header(ui: &mut egui::Ui, title: &str) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(title)
                .size(9.5)
                .strong()
                .color(Color32::from_rgb(138, 144, 156)),
        );
        let rect = ui.available_rect_before_wrap();
        if rect.width() > 16.0 {
            let y = rect.center().y;
            ui.painter().line_segment(
                [egui::pos2(rect.left() + 4.0, y), egui::pos2(rect.right() - 4.0, y)],
                egui::Stroke::new(1.0_f32, Color32::from_rgb(52, 56, 66)),
            );
        }
    });
}

fn draw_ue5_menu_row(
    ui: &mut egui::Ui,
    badge: &str,
    accent: Color32,
    label: &str,
) -> egui::Response {
    let w = ui.available_width().max(210.0);
    let (row_rect, resp) = ui.allocate_exact_size(Vec2::new(w, 22.0), egui::Sense::click());
    let hovered = resp.hovered();
    let p = ui.painter();

    if hovered {
        p.rect_filled(row_rect, Rounding::same(3.0), Color32::from_rgb(0, 112, 224));
    }

    let icon_rect = egui::Rect::from_min_size(
        egui::pos2(row_rect.left() + 4.0, row_rect.center().y - 9.0),
        Vec2::new(22.0, 18.0),
    );
    p.rect_filled(icon_rect, Rounding::same(2.0), Color32::from_rgb(20, 22, 27));
    let bar = egui::Rect::from_min_max(
        egui::pos2(icon_rect.left(), icon_rect.bottom() - 3.0),
        icon_rect.right_bottom(),
    );
    p.rect_filled(bar, Rounding::ZERO, accent);
    p.text(
        icon_rect.center() - Vec2::new(0.0, 1.0),
        egui::Align2::CENTER_CENTER,
        badge,
        egui::FontId::proportional(8.5),
        Color32::from_rgb(232, 236, 244),
    );

    p.text(
        egui::pos2(icon_rect.right() + 8.0, row_rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(12.0),
        if hovered {
            Color32::WHITE
        } else {
            Color32::from_rgb(224, 228, 236)
        },
    );

    resp
}

impl EditorApp {
    /// Renders the complete UE5 Content Browser Context Menu (used by both `+ Add` and Right-Click).
    pub(crate) fn draw_ue5_content_context_menu(&mut self, ui: &mut egui::Ui) {
        ui.set_min_width(248.0);
        ui.set_max_width(270.0);
        // UE5 Blue hover/open highlight for all category submenus (`Animation >`, `Blueprint >`, etc.)
        let ue5_blue = Color32::from_rgb(0, 112, 224);
        ui.visuals_mut().widgets.hovered.weak_bg_fill = ue5_blue;
        ui.visuals_mut().widgets.hovered.bg_fill = ue5_blue;
        ui.visuals_mut().widgets.hovered.fg_stroke.color = Color32::WHITE;
        ui.visuals_mut().widgets.open.weak_bg_fill = ue5_blue;
        ui.visuals_mut().widgets.open.bg_fill = ue5_blue;
        ui.visuals_mut().widgets.open.fg_stroke.color = Color32::WHITE;

        let search_id = egui::Id::new("ue5_cb_ctx_menu_search");
        let mut search: String = ui.ctx().data(|d| d.get_temp::<String>(search_id).unwrap_or_default());

        // Top Search Bar (UE5: "Start typing to search")
        ui.horizontal(|ui| {
            let te = ui.add_sized(
                [ui.available_width() - 22.0, 22.0],
                egui::TextEdit::singleline(&mut search).hint_text("🔍 Start typing to search"),
            );
            let _ = te;
            if !search.is_empty() && ui.small_button("×").clicked() {
                search.clear();
            }
        });
        ui.ctx().data_mut(|d| d.insert_temp(search_id, search.clone()));
        ui.add_space(4.0);

        let q = search.trim().to_lowercase();
        let mut chosen: Option<MenuAction> = None;

        if !q.is_empty() {
            // Live flat search across all UE5 categories
            egui::ScrollArea::vertical()
                .id_salt("ue5_cb_ctx_search_scroll")
                .max_height(380.0)
                .show(ui, |ui| {
                    let all_items = build_searchable_catalog();
                    let mut count = 0usize;
                    for item in &all_items {
                        if item.label.to_lowercase().contains(&q)
                            || item.category.to_lowercase().contains(&q)
                        {
                            count += 1;
                            if draw_ue5_menu_row(ui, item.badge, item.color, item.label)
                                .on_hover_text(item.category)
                                .clicked()
                            {
                                chosen = Some(item.action);
                            }
                        }
                    }
                    if count == 0 {
                        ui.small(RichText::new("Nessun asset trovato.").color(theme::UE5_TEXT_MUTED));
                    }
                });
        } else {
            // Standard UE5 Content Browser Context Menu layout
            // --- GET ---
            draw_section_header(ui, "GET");
            if draw_ue5_menu_row(ui, "IMP", Color32::from_rgb(76, 156, 232), "Import to Current Folder").clicked() {
                chosen = Some(MenuAction::ImportToCurrentFolder);
            }
            if draw_ue5_menu_row(ui, "PLG", Color32::from_rgb(138, 146, 162), "Plugins").clicked() {
                chosen = Some(MenuAction::OpenPlugins);
            }

            ui.add_space(3.0);

            // --- CREATE ---
            draw_section_header(ui, "CREATE");
            if draw_ue5_menu_row(ui, "DIR", theme::UE5_FOLDER_GOLD, "New Folder").clicked() {
                chosen = Some(MenuAction::NewFolder);
            }
            ui.separator();

            // 7 UE5 Basic Assets with iconic color underlines
            if draw_ue5_menu_row(ui, "ABP", Color32::from_rgb(232, 142, 42), "Animation Blueprint").clicked() {
                chosen = Some(MenuAction::AnimationBlueprint);
            }
            if draw_ue5_menu_row(ui, "BP", theme::UE5_ASSET_BP, "Blueprint Class").clicked() {
                chosen = Some(MenuAction::BlueprintClass("Actor"));
            }
            if draw_ue5_menu_row(ui, "MAP", theme::UE5_ASSET_MAP, "Level").clicked() {
                chosen = Some(MenuAction::Level);
            }
            if draw_ue5_menu_row(ui, "SEQ", Color32::from_rgb(212, 68, 86), "Level Sequence").clicked() {
                chosen = Some(MenuAction::LevelSequence);
            }
            if draw_ue5_menu_row(ui, "MAT", Color32::from_rgb(56, 186, 86), "Material").clicked() {
                chosen = Some(MenuAction::Material);
            }
            if draw_ue5_menu_row(ui, "MI", Color32::from_rgb(42, 206, 118), "Material Instance").clicked() {
                chosen = Some(MenuAction::MaterialInstance);
            }
            if draw_ue5_menu_row(ui, "FX", theme::UE5_ASSET_VFX, "Niagara System").clicked() {
                chosen = Some(MenuAction::NiagaraSystem);
            }

            ui.separator();

            // Implemented Engine Categories ONLY (zero unimplemented placeholder entries!)
            let cats_max_h = (ui.ctx().screen_rect().height() - 360.0).clamp(240.0, 460.0);
            egui::ScrollArea::vertical()
                .id_salt("ue5_cb_ctx_cats_scroll")
                .max_height(cats_max_h)
                .show(ui, |ui| {
                    ui.menu_button("Animation", |ui| {
                        ui.set_min_width(210.0);
                        draw_section_header(ui, "ANIMATION");
                        if draw_ue5_menu_row(ui, "ABP", Color32::from_rgb(232, 142, 42), "Animation Blueprint").clicked() {
                            chosen = Some(MenuAction::AnimationBlueprint);
                        }
                        if draw_ue5_menu_row(ui, "AM", Color32::from_rgb(216, 128, 48), "Anim Montage").clicked() {
                            chosen = Some(MenuAction::AnimMontage);
                        }
                        if draw_ue5_menu_row(ui, "BS", Color32::from_rgb(198, 148, 52), "Blend Space").clicked() {
                            chosen = Some(MenuAction::BlendSpace);
                        }
                        if draw_ue5_menu_row(ui, "SKM", Color32::from_rgb(226, 98, 168), "Skeletal Mesh").clicked() {
                            chosen = Some(MenuAction::SkeletalMesh);
                        }
                    });

                    ui.menu_button("Artificial Intelligence", |ui| {
                        ui.set_min_width(210.0);
                        draw_section_header(ui, "ARTIFICIAL INTELLIGENCE");
                        if draw_ue5_menu_row(ui, "BT", Color32::from_rgb(168, 92, 224), "Behavior Tree").clicked() {
                            chosen = Some(MenuAction::BehaviorTree);
                        }
                        if draw_ue5_menu_row(ui, "BB", Color32::from_rgb(112, 118, 134), "Blackboard").clicked() {
                            chosen = Some(MenuAction::BehaviorTree);
                        }
                        if draw_ue5_menu_row(ui, "AIC", theme::UE5_ASSET_BP, "AI Controller").clicked() {
                            chosen = Some(MenuAction::BlueprintClass("AIController"));
                        }
                    });

                    ui.menu_button("Audio", |ui| {
                        ui.set_min_width(210.0);
                        draw_section_header(ui, "METASOUND & AUDIO");
                        if draw_ue5_menu_row(ui, "MS", theme::UE5_ASSET_AUDIO, "MetaSound Source").clicked() {
                            chosen = Some(MenuAction::MetaSoundSource);
                        }
                        if draw_ue5_menu_row(ui, "MSP", Color32::from_rgb(122, 212, 178), "MetaSound Patch").clicked() {
                            chosen = Some(MenuAction::MetaSoundPatch);
                        }
                        if draw_ue5_menu_row(ui, "CUE", Color32::from_rgb(76, 188, 214), "Sound Cue").clicked() {
                            chosen = Some(MenuAction::SoundCue);
                        }
                        if draw_ue5_menu_row(ui, "ATT", Color32::from_rgb(96, 168, 206), "Sound Attenuation").clicked() {
                            chosen = Some(MenuAction::SoundAttenuation);
                        }
                        if draw_ue5_menu_row(ui, "MIX", Color32::from_rgb(86, 172, 162), "Sound Mix").clicked() {
                            chosen = Some(MenuAction::SoundMix);
                        }
                        if draw_ue5_menu_row(ui, "SUB", Color32::from_rgb(72, 152, 198), "Sound Submix").clicked() {
                            chosen = Some(MenuAction::SoundSubmix);
                        }
                    });

                    ui.menu_button("Blueprint", |ui| {
                        ui.set_min_width(220.0);
                        draw_section_header(ui, "BASIC");
                        if draw_ue5_menu_row(ui, "BP", theme::UE5_ASSET_BP, "Blueprint Class").clicked() {
                            chosen = Some(MenuAction::BlueprintClass("Actor"));
                        }
                        if draw_ue5_menu_row(ui, "BFL", Color32::from_rgb(72, 152, 185), "Blueprint Function Library").clicked() {
                            chosen = Some(MenuAction::BlueprintFunctionLibrary);
                        }
                        if draw_ue5_menu_row(ui, "BPI", Color32::from_rgb(56, 198, 214), "Blueprint Interface").clicked() {
                            chosen = Some(MenuAction::BlueprintInterface);
                        }
                        if draw_ue5_menu_row(ui, "BML", Color32::from_rgb(138, 148, 164), "Blueprint Macro Library").clicked() {
                            chosen = Some(MenuAction::BlueprintMacroLibrary);
                        }
                        ui.separator();
                        draw_section_header(ui, "COMPOSITE VARIABLES");
                        if draw_ue5_menu_row(ui, "ENU", Color32::from_rgb(76, 178, 92), "Enumeration").clicked() {
                            chosen = Some(MenuAction::Enumeration);
                        }
                        if draw_ue5_menu_row(ui, "STR", Color32::from_rgb(52, 138, 224), "Structure").clicked() {
                            chosen = Some(MenuAction::Structure);
                        }
                        ui.separator();
                        draw_section_header(ui, "EDITOR UTILITIES");
                        if draw_ue5_menu_row(ui, "EUB", Color32::from_rgb(104, 154, 214), "Editor Utility Blueprint").clicked() {
                            chosen = Some(MenuAction::EditorUtilityBlueprint);
                        }
                        if draw_ue5_menu_row(ui, "EUW", Color32::from_rgb(176, 148, 72), "Editor Utility Widget").clicked() {
                            chosen = Some(MenuAction::EditorUtilityWidget);
                        }
                    });

                    ui.menu_button("Cinematics", |ui| {
                        ui.set_min_width(210.0);
                        draw_section_header(ui, "CINEMATICS");
                        if draw_ue5_menu_row(ui, "SEQ", Color32::from_rgb(212, 68, 86), "Level Sequence").clicked() {
                            chosen = Some(MenuAction::LevelSequence);
                        }
                    });

                    ui.menu_button("FX", |ui| {
                        ui.set_min_width(210.0);
                        draw_section_header(ui, "NIAGARA & VFX");
                        if draw_ue5_menu_row(ui, "NS", theme::UE5_ASSET_VFX, "Niagara System").clicked() {
                            chosen = Some(MenuAction::NiagaraSystem);
                        }
                    });

                    ui.menu_button("Gameplay", |ui| {
                        ui.set_min_width(220.0);
                        draw_section_header(ui, "GAMEPLAY CLASSES");
                        if draw_ue5_menu_row(ui, "GM", Color32::from_rgb(210, 78, 78), "Game Mode Base").clicked() {
                            chosen = Some(MenuAction::BlueprintClass("GameModeBase"));
                        }
                        if draw_ue5_menu_row(ui, "GI", Color32::from_rgb(46, 184, 168), "Game Instance (Global)").clicked() {
                            chosen = Some(MenuAction::BlueprintClass("GameInstance"));
                        }
                        if draw_ue5_menu_row(ui, "GIS", Color32::from_rgb(72, 162, 224), "Game Instance Subsystem").clicked() {
                            chosen = Some(MenuAction::BlueprintClass("GameInstanceSubsystem"));
                        }
                        if draw_ue5_menu_row(ui, "PC", theme::UE5_ASSET_BP, "Player Controller").clicked() {
                            chosen = Some(MenuAction::BlueprintClass("PlayerController"));
                        }
                        if draw_ue5_menu_row(ui, "CHR", theme::UE5_ASSET_BP, "Character Class").clicked() {
                            chosen = Some(MenuAction::BlueprintClass("Character"));
                        }
                        if draw_ue5_menu_row(ui, "CMP", Color32::from_rgb(72, 168, 214), "Actor Component").clicked() {
                            chosen = Some(MenuAction::BlueprintClass("ActorComponent"));
                        }
                    });

                    ui.menu_button("Material", |ui| {
                        ui.set_min_width(210.0);
                        draw_section_header(ui, "MATERIALS");
                        if draw_ue5_menu_row(ui, "MAT", Color32::from_rgb(56, 186, 86), "Material").clicked() {
                            chosen = Some(MenuAction::Material);
                        }
                        if draw_ue5_menu_row(ui, "MI", Color32::from_rgb(42, 206, 118), "Material Instance").clicked() {
                            chosen = Some(MenuAction::MaterialInstance);
                        }
                    });

                    ui.menu_button("User Interface", |ui| {
                        ui.set_min_width(210.0);
                        draw_section_header(ui, "USER INTERFACE (UMG)");
                        if draw_ue5_menu_row(ui, "WBP", Color32::from_rgb(208, 164, 48), "Widget Blueprint").clicked() {
                            chosen = Some(MenuAction::WidgetBlueprint);
                        }
                    });
                });
        }

        if let Some(action) = chosen {
            ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("ue5_cb_add_menu_open"), false));
            self.execute_content_menu_action(ui.ctx(), action);
            ui.ctx().data_mut(|d| d.insert_temp(search_id, String::new()));
            ui.close_menu();
        }
    }

    /// Renders the UE5 "Create New Level" modal dialog when triggered from `+ Add` or Right-Click -> `Level`.
    pub(crate) fn draw_new_level_dialog(&mut self, ui_ctx: &egui::Context) {
        let dlg_id = egui::Id::new(NEW_LEVEL_DLG_ID);
        let mut dlg: NewLevelDialogState =
            ui_ctx.data(|d| d.get_temp::<NewLevelDialogState>(dlg_id).unwrap_or_default());
        if !dlg.open {
            return;
        }

        let mut confirm = false;
        let mut abort_now = false;
        if ui_ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            dlg.confirm_cancel = true;
        }

        egui::Window::new("Create New Level")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .fixed_size(Vec2::new(390.0, 255.0))
            .show(ui_ctx, |ui| {
                if dlg.confirm_cancel {
                    ui.colored_label(
                        Color32::from_rgb(245, 196, 112),
                        format!("⚠ Vuoi annullare la creazione del livello '{}'?", dlg.name),
                    );
                    ui.small("Nessun file .scene.json verrà creato.");
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui.add(egui::Button::new("✓ Sì, annulla creazione").fill(Color32::from_rgb(178, 52, 52))).clicked() {
                            abort_now = true;
                        }
                        if ui.button("← No, continua").clicked() {
                            dlg.confirm_cancel = false;
                        }
                    });
                    return;
                }
                ui.label(
                    RichText::new("Inserisci il nome del nuovo livello (.scene.json):")
                        .size(12.0)
                        .color(Color32::from_rgb(218, 224, 234)),
                );
                ui.add_space(4.0);
                let te = ui.add_sized(
                    [ui.available_width(), 24.0],
                    egui::TextEdit::singleline(&mut dlg.name).hint_text("Es: L_MansionFloor2"),
                );
                if dlg.just_opened {
                    te.request_focus();
                    dlg.just_opened = false;
                }
                if te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    confirm = true;
                }

                let preview_name = sanitize_asset_name(&dlg.name);
                ui.add_space(4.0);
                ui.small(
                    RichText::new(format!(
                        "Percorso: Content/{}/{}.scene.json",
                        dlg.target_folder, preview_name
                    ))
                    .color(theme::UE5_TEXT_MUTED),
                );

                ui.add_space(8.0);
                ui.label(RichText::new("Template Livello").strong().size(11.5));
                ui.radio_value(&mut dlg.template, 0, "Basic Level (Pavimento + Luce + PlayerStart)");
                ui.radio_value(&mut dlg.template, 1, "Empty Level (Livello vuoto)");
                ui.radio_value(&mut dlg.template, 2, "Copy Current Level (Duplica livello attivo)");

                ui.add_space(6.0);
                ui.checkbox(&mut dlg.open_after_create, "Apri subito il nuovo livello nella Viewport");

                ui.add_space(10.0);
                ui.separator();
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("✕ Annulla").clicked() {
                            dlg.confirm_cancel = true;
                        }
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Create Level").strong().color(Color32::WHITE),
                                )
                                .fill(Color32::from_rgb(0, 112, 224)),
                            )
                            .clicked()
                        {
                            confirm = true;
                        }
                    });
                });
            });

        if confirm {
            let safe_name = sanitize_asset_name(&dlg.name);
            let mut world = match dlg.template {
                1 => World::new(&safe_name),
                2 => {
                    let mut cloned = self.ctx.world.read().clone();
                    cloned.level_name = safe_name.clone();
                    cloned
                }
                _ => {
                    let mut w = World::new(&safe_name);
                    let classes = self.ctx.classes.read();
                    if let Ok(mut floor) =
                        classes.instantiate_entity("StaticMeshActor", "Floor", Vec3::new(0.0, -0.25, 0.0))
                    {
                        floor.transform.scale = Vec3::new(20.0, 0.5, 20.0);
                        w.spawn(floor);
                    }
                    if let Ok(light) =
                        classes.instantiate_entity("PointLightActor", "SunLight", Vec3::new(0.0, 6.0, 0.0))
                    {
                        w.spawn(light);
                    }
                    if let Ok(mut start) =
                        classes.instantiate_entity("PlayerStart", "PlayerStart", Vec3::new(0.0, 1.0, 0.0))
                    {
                        start.tags.insert("PlayerStart".into());
                        w.spawn(start);
                    }
                    w
                }
            };
            world.level_name = safe_name.clone();

            let dir = self.current_project.content_dir().join(&dlg.target_folder);
            let _ = std::fs::create_dir_all(&dir);
            let out_path = dir.join(format!("{}.scene.json", safe_name));
            match world.save_to_file(&out_path) {
                Ok(()) => {
                    self.content_folders = self.current_project.list_content_folders();
                    if dlg.open_after_create {
                        // Save edits to the previous level before opening the newly created level!
                        self.save_active_level_file();
                        self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
                        *self.ctx.world.write() = world;
                        self.active_level_path = Some(out_path.clone());
                        self.current_project.level_name = safe_name.clone();
                        self.selected_entity = None;
                        self.active_tab = EditorTab::Level;
                        self.save_current_project();
                        self.show_toast(format!(
                            "✓ Creato e aperto livello '{}' in Content/{}/",
                            safe_name, dlg.target_folder
                        ));
                    } else {
                        self.show_toast(format!(
                            "✓ Creato livello '{}.scene.json' in Content/{}/",
                            safe_name, dlg.target_folder
                        ));
                    }
                    self.ctx.logger.info(
                        "Scene",
                        format!("Created new level Content/{}/{}.scene.json", dlg.target_folder, safe_name),
                    );
                }
                Err(e) => {
                    self.show_toast(format!("✗ Errore creazione livello: {}", e));
                }
            }
            dlg.open = false;
        } else if abort_now {
            dlg.open = false;
            dlg.confirm_cancel = false;
            self.show_toast("✕ Creazione livello annullata");
        }

        ui_ctx.data_mut(|d| d.insert_temp(dlg_id, dlg));
    }

    fn execute_content_menu_action(&mut self, ui_ctx: &egui::Context, action: MenuAction) {
        match action {
            MenuAction::ImportToCurrentFolder => {
                self.import_dialog.open = true;
            }
            MenuAction::OpenPlugins => {
                self.show_plugins_window = true;
            }
            MenuAction::NewFolder => {
                self.show_new_folder_input = true;
            }
            MenuAction::AnimationBlueprint => {
                let folder = if self.selected_folder == "All Content" {
                    "Animations".to_string()
                } else {
                    self.selected_folder.clone()
                };
                self.create_and_open_anim_blueprint(ui_ctx, &folder);
            }
            MenuAction::AnimMontage => {
                let folder = if self.selected_folder == "All Content" {
                    "Animations".to_string()
                } else {
                    self.selected_folder.clone()
                };
                self.create_and_open_anim_montage(ui_ctx, &folder);
            }
            MenuAction::BlendSpace => {
                self.open_create_asset_dialog(
                    ui_ctx,
                    super::asset_creation_dialog::PendingAssetKind::BlendSpace,
                    "Blend Space",
                    "BS",
                    Color32::from_rgb(198, 148, 52),
                    "Animations",
                    "BS_Locomotion".into(),
                );
            }
            MenuAction::SkeletalMesh => {
                let folder = if self.selected_folder == "All Content" {
                    "Characters".to_string()
                } else {
                    self.selected_folder.clone()
                };
                self.create_and_open_skeletal_mesh(ui_ctx, &folder);
            }
            MenuAction::BlueprintClass(parent) => {
                let count = self.ctx.classes.read().classes.len();
                self.class_picker.open_with_parent(parent, count);
            }
            MenuAction::BlueprintFunctionLibrary => {
                let n = self.blueprints.read().graphs.len() + 1;
                self.open_create_asset_dialog(
                    ui_ctx,
                    super::asset_creation_dialog::PendingAssetKind::BlueprintFunctionLibrary,
                    "Blueprint Function Library",
                    "BFL",
                    theme::UE5_ASSET_BP,
                    "Blueprints",
                    format!("BFL_FunctionLibrary_{}", n),
                );
            }
            MenuAction::BlueprintInterface => {
                let n = self.ctx.classes.read().interfaces.len() + 1;
                self.open_create_asset_dialog(
                    ui_ctx,
                    super::asset_creation_dialog::PendingAssetKind::BlueprintInterface,
                    "Blueprint Interface",
                    "BPI",
                    Color32::from_rgb(82, 168, 224),
                    "Blueprints",
                    format!("BPI_Interface_{}", n),
                );
            }
            MenuAction::BlueprintMacroLibrary => {
                let n = self.blueprints.read().graphs.len() + 1;
                self.open_create_asset_dialog(
                    ui_ctx,
                    super::asset_creation_dialog::PendingAssetKind::BlueprintFunctionLibrary,
                    "Blueprint Macro Library",
                    "BML",
                    theme::UE5_ASSET_BP,
                    "Blueprints",
                    format!("BML_MacroLibrary_{}", n),
                );
            }
            MenuAction::Enumeration => {
                let n = self.blueprints.read().graphs.len() + 1;
                self.open_create_asset_dialog(
                    ui_ctx,
                    super::asset_creation_dialog::PendingAssetKind::Enumeration,
                    "Enumeration",
                    "E",
                    Color32::from_rgb(92, 178, 132),
                    "Blueprints",
                    format!("E_CustomEnum_{}", n),
                );
            }
            MenuAction::Structure => {
                let n = self.blueprints.read().graphs.len() + 1;
                self.open_create_asset_dialog(
                    ui_ctx,
                    super::asset_creation_dialog::PendingAssetKind::Structure,
                    "Structure",
                    "S",
                    Color32::from_rgb(76, 138, 212),
                    "Blueprints",
                    format!("F_CustomStruct_{}", n),
                );
            }
            MenuAction::EditorUtilityBlueprint => {
                let n = self.blueprints.read().graphs.len() + 1;
                self.open_create_asset_dialog(
                    ui_ctx,
                    super::asset_creation_dialog::PendingAssetKind::BlueprintFunctionLibrary,
                    "Editor Utility Blueprint",
                    "EUB",
                    theme::UE5_ASSET_BP,
                    "Blueprints",
                    format!("EUB_Utility_{}", n),
                );
            }
            MenuAction::EditorUtilityWidget | MenuAction::WidgetBlueprint => {
                let n = self.ui_widgets.len() + 1;
                self.open_create_asset_dialog(
                    ui_ctx,
                    super::asset_creation_dialog::PendingAssetKind::WidgetBlueprint,
                    "Widget Blueprint",
                    "WBP",
                    Color32::from_rgb(92, 186, 232),
                    "UI",
                    format!("WBP_Widget_{}", n),
                );
            }
            MenuAction::Level => {
                let target_folder = if self.selected_folder == "All Content" {
                    "Maps".to_string()
                } else {
                    self.selected_folder.clone()
                };
                let dlg_id = egui::Id::new(NEW_LEVEL_DLG_ID);
                ui_ctx.data_mut(|d| {
                    d.insert_temp(
                        dlg_id,
                        NewLevelDialogState {
                            open: true,
                            name: "L_NewLevel".into(),
                            target_folder,
                            template: 0,
                            open_after_create: true,
                            just_opened: true,
                            confirm_cancel: false,
                        },
                    );
                });
            }
            MenuAction::LevelSequence => {
                self.show_sequencer_window = true;
            }
            MenuAction::Material => {
                let idx = self.ctx.materials.read().list().len() + 1;
                self.open_create_asset_dialog(
                    ui_ctx,
                    super::asset_creation_dialog::PendingAssetKind::Material,
                    "Material",
                    "MAT",
                    theme::UE5_ASSET_MAT,
                    "Materials",
                    format!("M_Custom_{}", idx),
                );
            }
            MenuAction::MaterialInstance => {
                let idx = self.ctx.materials.read().list().len() + 1;
                self.open_create_asset_dialog(
                    ui_ctx,
                    super::asset_creation_dialog::PendingAssetKind::MaterialInstance,
                    "Material Instance",
                    "MI",
                    theme::UE5_ASSET_MAT,
                    "Materials",
                    format!("MI_Instance_{}", idx),
                );
            }
            MenuAction::NiagaraSystem => {
                self.open_create_asset_dialog(
                    ui_ctx,
                    super::asset_creation_dialog::PendingAssetKind::NiagaraSystem,
                    "Niagara System",
                    "NS",
                    Color32::from_rgb(235, 132, 54),
                    "Particles",
                    "NS_NewEffect".into(),
                );
            }
            MenuAction::MetaSoundSource => {
                self.open_create_asset_dialog(
                    ui_ctx,
                    super::asset_creation_dialog::PendingAssetKind::MetaSoundSource,
                    "MetaSound Source",
                    "MS",
                    Color32::from_rgb(174, 114, 242),
                    "Audio",
                    "MS_NewSource".into(),
                );
            }
            MenuAction::MetaSoundPatch => {
                self.open_create_asset_dialog(
                    ui_ctx,
                    super::asset_creation_dialog::PendingAssetKind::MetaSoundPatch,
                    "MetaSound Patch",
                    "MSP",
                    Color32::from_rgb(98, 206, 152),
                    "Audio",
                    "MSP_NewPatch".into(),
                );
            }
            MenuAction::SoundCue => {
                self.open_create_asset_dialog(
                    ui_ctx,
                    super::asset_creation_dialog::PendingAssetKind::SoundCue,
                    "Sound Cue",
                    "CUE",
                    Color32::from_rgb(86, 198, 232),
                    "Audio",
                    "SC_NewCue".into(),
                );
            }
            MenuAction::SoundAttenuation => {
                self.open_create_asset_dialog(
                    ui_ctx,
                    super::asset_creation_dialog::PendingAssetKind::SoundAttenuation,
                    "Sound Attenuation",
                    "ATT",
                    Color32::from_rgb(106, 184, 224),
                    "Audio",
                    "ATT_NewSpatial".into(),
                );
            }
            MenuAction::SoundMix => {
                self.open_create_asset_dialog(
                    ui_ctx,
                    super::asset_creation_dialog::PendingAssetKind::SoundMix,
                    "Sound Mix",
                    "MIX",
                    Color32::from_rgb(84, 188, 174),
                    "Audio",
                    "SM_NewMix".into(),
                );
            }
            MenuAction::SoundSubmix => {
                self.open_create_asset_dialog(
                    ui_ctx,
                    super::asset_creation_dialog::PendingAssetKind::SoundSubmix,
                    "Sound Submix",
                    "SUB",
                    Color32::from_rgb(96, 166, 214),
                    "Audio",
                    "SUB_NewSubmix".into(),
                );
            }
            MenuAction::BehaviorTree => {
                self.show_bt_window = true;
            }
            MenuAction::CreateDataAsset(default_folder, prefix) => {
                self.open_create_asset_dialog(
                    ui_ctx,
                    super::asset_creation_dialog::PendingAssetKind::DataAsset { prefix: prefix.into() },
                    prefix,
                    "DATA",
                    Color32::from_rgb(92, 168, 214),
                    default_folder,
                    format!("{}_1", prefix),
                );
            }
        }
    }
}

fn sanitize_asset_name(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
        .collect();
    if cleaned.is_empty() {
        "L_NewLevel".into()
    } else {
        cleaned
    }
}

fn build_searchable_catalog() -> Vec<MenuItem> {
    vec![
        MenuItem { label: "Import to Current Folder", category: "GET", badge: "IMP", color: Color32::from_rgb(76, 156, 232), action: MenuAction::ImportToCurrentFolder },
        MenuItem { label: "Plugins", category: "GET", badge: "PLG", color: Color32::from_rgb(138, 146, 162), action: MenuAction::OpenPlugins },
        MenuItem { label: "New Folder", category: "CREATE", badge: "DIR", color: theme::UE5_FOLDER_GOLD, action: MenuAction::NewFolder },
        MenuItem { label: "Animation Blueprint", category: "Animation", badge: "ABP", color: Color32::from_rgb(232, 142, 42), action: MenuAction::AnimationBlueprint },
        MenuItem { label: "Anim Montage", category: "Animation", badge: "AM", color: Color32::from_rgb(216, 128, 48), action: MenuAction::AnimMontage },
        MenuItem { label: "Blend Space", category: "Animation", badge: "BS", color: Color32::from_rgb(198, 148, 52), action: MenuAction::BlendSpace },
        MenuItem { label: "Skeletal Mesh", category: "Animation", badge: "SKM", color: Color32::from_rgb(226, 98, 168), action: MenuAction::SkeletalMesh },
        MenuItem { label: "Behavior Tree", category: "Artificial Intelligence", badge: "BT", color: Color32::from_rgb(168, 92, 224), action: MenuAction::BehaviorTree },
        MenuItem { label: "Blackboard", category: "Artificial Intelligence", badge: "BB", color: Color32::from_rgb(112, 118, 134), action: MenuAction::BehaviorTree },
        MenuItem { label: "MetaSound Source", category: "Audio", badge: "MS", color: theme::UE5_ASSET_AUDIO, action: MenuAction::MetaSoundSource },
        MenuItem { label: "MetaSound Patch", category: "Audio", badge: "MSP", color: Color32::from_rgb(122, 212, 178), action: MenuAction::MetaSoundPatch },
        MenuItem { label: "Sound Cue", category: "Audio", badge: "CUE", color: Color32::from_rgb(76, 188, 214), action: MenuAction::SoundCue },
        MenuItem { label: "Sound Attenuation", category: "Audio", badge: "ATT", color: Color32::from_rgb(96, 168, 206), action: MenuAction::SoundAttenuation },
        MenuItem { label: "Sound Mix", category: "Audio", badge: "MIX", color: Color32::from_rgb(86, 172, 162), action: MenuAction::SoundMix },
        MenuItem { label: "Sound Submix", category: "Audio", badge: "SUB", color: Color32::from_rgb(72, 152, 198), action: MenuAction::SoundSubmix },
        MenuItem { label: "Blueprint Class", category: "Blueprint", badge: "BP", color: theme::UE5_ASSET_BP, action: MenuAction::BlueprintClass("Actor") },
        MenuItem { label: "Blueprint Function Library", category: "Blueprint", badge: "BFL", color: Color32::from_rgb(72, 152, 185), action: MenuAction::BlueprintFunctionLibrary },
        MenuItem { label: "Blueprint Interface", category: "Blueprint", badge: "BPI", color: Color32::from_rgb(56, 198, 214), action: MenuAction::BlueprintInterface },
        MenuItem { label: "Blueprint Macro Library", category: "Blueprint", badge: "BML", color: Color32::from_rgb(138, 148, 164), action: MenuAction::BlueprintMacroLibrary },
        MenuItem { label: "Enumeration", category: "Blueprint", badge: "ENU", color: Color32::from_rgb(76, 178, 92), action: MenuAction::Enumeration },
        MenuItem { label: "Structure", category: "Blueprint", badge: "STR", color: Color32::from_rgb(52, 138, 224), action: MenuAction::Structure },
        MenuItem { label: "Editor Utility Blueprint", category: "Blueprint", badge: "EUB", color: Color32::from_rgb(104, 154, 214), action: MenuAction::EditorUtilityBlueprint },
        MenuItem { label: "Editor Utility Widget", category: "Blueprint", badge: "EUW", color: Color32::from_rgb(176, 148, 72), action: MenuAction::EditorUtilityWidget },
        MenuItem { label: "Level", category: "CREATE", badge: "MAP", color: theme::UE5_ASSET_MAP, action: MenuAction::Level },
        MenuItem { label: "Level Sequence", category: "Cinematics", badge: "SEQ", color: Color32::from_rgb(212, 68, 86), action: MenuAction::LevelSequence },
        MenuItem { label: "Niagara System", category: "FX", badge: "NS", color: theme::UE5_ASSET_VFX, action: MenuAction::NiagaraSystem },
        MenuItem { label: "Game Mode Base", category: "Gameplay", badge: "GM", color: Color32::from_rgb(210, 78, 78), action: MenuAction::BlueprintClass("GameModeBase") },
        MenuItem { label: "Game Instance (Global)", category: "Gameplay", badge: "GI", color: Color32::from_rgb(46, 184, 168), action: MenuAction::BlueprintClass("GameInstance") },
        MenuItem { label: "Game Instance Subsystem", category: "Gameplay", badge: "GIS", color: Color32::from_rgb(72, 162, 224), action: MenuAction::BlueprintClass("GameInstanceSubsystem") },
        MenuItem { label: "Player Controller", category: "Gameplay", badge: "PC", color: theme::UE5_ASSET_BP, action: MenuAction::BlueprintClass("PlayerController") },
        MenuItem { label: "AI Controller", category: "Artificial Intelligence", badge: "AIC", color: theme::UE5_ASSET_BP, action: MenuAction::BlueprintClass("AIController") },
        MenuItem { label: "Material", category: "Material", badge: "MAT", color: Color32::from_rgb(56, 186, 86), action: MenuAction::Material },
        MenuItem { label: "Material Instance", category: "Material", badge: "MI", color: Color32::from_rgb(42, 206, 118), action: MenuAction::MaterialInstance },
        MenuItem { label: "Widget Blueprint", category: "User Interface", badge: "WBP", color: Color32::from_rgb(208, 164, 48), action: MenuAction::WidgetBlueprint },
    ]
}
