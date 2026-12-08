//! Authentic Unreal Engine 5 Content Browser Context Menu (`+ Add` & Right-Click).
//! Matches the UE5 Content Browser menu structure:
//! - Search bar (`Start typing to search`)
//! - `GET` section (`Import to Current Folder`, `Add Feature or Content Pack...`, `Fab`)
//! - `CREATE` section (`New Folder`, 7 UE5 Basic Assets with color badges, and all 20 UE5 Category Submenus).

use crate::app::editor_tabs::EditorTab;
use crate::{theme, EditorApp};
use egui::{Color32, RichText, Rounding, Vec2};
use engine_core::material::PhysicalSurfaceType;
use engine_core::world::World;
use engine_scripting::{BlueprintGraph, BlueprintVariable, PinType};
use glam::Vec3;

#[derive(Clone)]
struct NewLevelDialogState {
    open: bool,
    name: String,
    target_folder: String,
    template: u8,
    open_after_create: bool,
    just_opened: bool,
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
        }
    }
}

const NEW_LEVEL_DLG_ID: &str = "ue5_new_level_dialog_state";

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

            // All 20 UE5 Category Submenus (exact order from UE5 screenshot)
            egui::ScrollArea::vertical()
                .id_salt("ue5_cb_ctx_cats_scroll")
                .max_height(310.0)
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
                        if draw_ue5_menu_row(ui, "EQS", Color32::from_rgb(138, 108, 214), "Environment Query (EQS)").clicked() {
                            chosen = Some(MenuAction::CreateDataAsset("AI", "EQS_Query"));
                        }
                        if draw_ue5_menu_row(ui, "AIC", theme::UE5_ASSET_BP, "AI Controller").clicked() {
                            chosen = Some(MenuAction::BlueprintClass("Actor"));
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
                        if draw_ue5_menu_row(ui, "MST", Color32::from_rgb(192, 58, 76), "Master Sequence").clicked() {
                            chosen = Some(MenuAction::LevelSequence);
                        }
                        if draw_ue5_menu_row(ui, "CAM", Color32::from_rgb(168, 98, 118), "Camera Rig Rail").clicked() {
                            chosen = Some(MenuAction::CreateDataAsset("Cinematics", "CR_CameraRail"));
                        }
                    });

                    ui.menu_button("Data", |ui| {
                        ui.set_min_width(210.0);
                        draw_section_header(ui, "DATA");
                        if draw_ue5_menu_row(ui, "DT", Color32::from_rgb(86, 168, 214), "Data Table").clicked() {
                            chosen = Some(MenuAction::CreateDataAsset("Data", "DT_DataTable"));
                        }
                        if draw_ue5_menu_row(ui, "DA", Color32::from_rgb(96, 148, 206), "Data Asset").clicked() {
                            chosen = Some(MenuAction::CreateDataAsset("Data", "DA_DataAsset"));
                        }
                        if draw_ue5_menu_row(ui, "CRV", Color32::from_rgb(186, 168, 62), "Curve Float").clicked() {
                            chosen = Some(MenuAction::CreateDataAsset("Data", "C_CurveFloat"));
                        }
                        if draw_ue5_menu_row(ui, "VEC", Color32::from_rgb(214, 174, 52), "Curve Vector").clicked() {
                            chosen = Some(MenuAction::CreateDataAsset("Data", "C_CurveVector"));
                        }
                    });

                    ui.menu_button("Foliage", |ui| {
                        ui.set_min_width(210.0);
                        draw_section_header(ui, "FOLIAGE");
                        if draw_ue5_menu_row(ui, "FOL", Color32::from_rgb(76, 176, 86), "Foliage Type").clicked() {
                            chosen = Some(MenuAction::CreateDataAsset("Foliage", "FT_FoliageType"));
                        }
                        if draw_ue5_menu_row(ui, "GRS", Color32::from_rgb(92, 192, 92), "Landscape Grass Type").clicked() {
                            chosen = Some(MenuAction::CreateDataAsset("Foliage", "LGT_Grass"));
                        }
                    });

                    ui.menu_button("FX", |ui| {
                        ui.set_min_width(210.0);
                        draw_section_header(ui, "NIAGARA & VFX");
                        if draw_ue5_menu_row(ui, "NS", theme::UE5_ASSET_VFX, "Niagara System").clicked() {
                            chosen = Some(MenuAction::NiagaraSystem);
                        }
                        if draw_ue5_menu_row(ui, "NE", Color32::from_rgb(66, 198, 218), "Niagara Emitter").clicked() {
                            chosen = Some(MenuAction::NiagaraSystem);
                        }
                        if draw_ue5_menu_row(ui, "PS", Color32::from_rgb(112, 186, 212), "Particle System").clicked() {
                            chosen = Some(MenuAction::NiagaraSystem);
                        }
                    });

                    ui.menu_button("Gameplay", |ui| {
                        ui.set_min_width(210.0);
                        draw_section_header(ui, "GAMEPLAY CLASSES");
                        if draw_ue5_menu_row(ui, "GM", theme::UE5_ASSET_BP, "Game Mode Base").clicked() {
                            chosen = Some(MenuAction::BlueprintClass("Actor"));
                        }
                        if draw_ue5_menu_row(ui, "CHR", theme::UE5_ASSET_BP, "Character Class").clicked() {
                            chosen = Some(MenuAction::BlueprintClass("Character"));
                        }
                        if draw_ue5_menu_row(ui, "CMP", Color32::from_rgb(72, 168, 214), "Actor Component").clicked() {
                            chosen = Some(MenuAction::BlueprintClass("ActorComponent"));
                        }
                        if draw_ue5_menu_row(ui, "CMB", Color32::from_rgb(206, 78, 78), "Combat Style").clicked() {
                            chosen = Some(MenuAction::CreateDataAsset("Gameplay", "CS_CombatStyle"));
                        }
                    });

                    ui.menu_button("Input", |ui| {
                        ui.set_min_width(210.0);
                        draw_section_header(ui, "ENHANCED INPUT");
                        if draw_ue5_menu_row(ui, "IA", Color32::from_rgb(82, 168, 232), "Input Action").clicked() {
                            chosen = Some(MenuAction::CreateDataAsset("Input", "IA_Action"));
                        }
                        if draw_ue5_menu_row(ui, "IMC", Color32::from_rgb(66, 148, 218), "Input Mapping Context").clicked() {
                            chosen = Some(MenuAction::CreateDataAsset("Input", "IMC_Default"));
                        }
                    });

                    ui.menu_button("Interchange", |ui| {
                        ui.set_min_width(210.0);
                        draw_section_header(ui, "INTERCHANGE");
                        if draw_ue5_menu_row(ui, "IMP", Color32::from_rgb(76, 156, 232), "Import FBX / GLB / OBJ...").clicked() {
                            chosen = Some(MenuAction::ImportToCurrentFolder);
                        }
                        if draw_ue5_menu_row(ui, "PIP", Color32::from_rgb(138, 152, 174), "Interchange Pipeline").clicked() {
                            chosen = Some(MenuAction::CreateDataAsset("Interchange", "IP_Pipeline"));
                        }
                    });

                    ui.menu_button("Material", |ui| {
                        ui.set_min_width(220.0);
                        draw_section_header(ui, "MATERIALS");
                        if draw_ue5_menu_row(ui, "MAT", Color32::from_rgb(56, 186, 86), "Material").clicked() {
                            chosen = Some(MenuAction::Material);
                        }
                        if draw_ue5_menu_row(ui, "MI", Color32::from_rgb(42, 206, 118), "Material Instance").clicked() {
                            chosen = Some(MenuAction::MaterialInstance);
                        }
                        if draw_ue5_menu_row(ui, "MF", Color32::from_rgb(62, 168, 138), "Material Function").clicked() {
                            chosen = Some(MenuAction::CreateDataAsset("Materials", "MF_Function"));
                        }
                        if draw_ue5_menu_row(ui, "MPC", Color32::from_rgb(86, 176, 98), "Material Parameter Collection").clicked() {
                            chosen = Some(MenuAction::CreateDataAsset("Materials", "MPC_Global"));
                        }
                    });

                    ui.menu_button("Media", |ui| {
                        ui.set_min_width(210.0);
                        draw_section_header(ui, "MEDIA");
                        if draw_ue5_menu_row(ui, "MP", Color32::from_rgb(186, 96, 198), "Media Player").clicked() {
                            chosen = Some(MenuAction::CreateDataAsset("Media", "MP_Player"));
                        }
                        if draw_ue5_menu_row(ui, "MT", Color32::from_rgb(168, 86, 186), "Media Texture").clicked() {
                            chosen = Some(MenuAction::CreateDataAsset("Media", "MT_MediaTex"));
                        }
                        if draw_ue5_menu_row(ui, "FMS", Color32::from_rgb(148, 108, 178), "File Media Source").clicked() {
                            chosen = Some(MenuAction::CreateDataAsset("Media", "FMS_Video"));
                        }
                    });

                    ui.menu_button("Miscellaneous", |ui| {
                        ui.set_min_width(210.0);
                        draw_section_header(ui, "MISCELLANEOUS");
                        if draw_ue5_menu_row(ui, "DLG", Color32::from_rgb(196, 152, 68), "Dialogue Graph").clicked() {
                            chosen = Some(MenuAction::CreateDataAsset("Data", "DLG_Dialogue"));
                        }
                        if draw_ue5_menu_row(ui, "STR", Color32::from_rgb(142, 162, 188), "String Table").clicked() {
                            chosen = Some(MenuAction::CreateDataAsset("Data", "ST_Localization"));
                        }
                        if draw_ue5_menu_row(ui, "CRV", Color32::from_rgb(186, 168, 62), "Curve").clicked() {
                            chosen = Some(MenuAction::CreateDataAsset("Data", "C_Curve"));
                        }
                    });

                    ui.menu_button("Mutable", |ui| {
                        ui.set_min_width(210.0);
                        draw_section_header(ui, "MUTABLE");
                        if draw_ue5_menu_row(ui, "CO", Color32::from_rgb(168, 128, 212), "Customizable Object").clicked() {
                            chosen = Some(MenuAction::CreateDataAsset("Mutable", "CO_Character"));
                        }
                        if draw_ue5_menu_row(ui, "COI", Color32::from_rgb(148, 108, 196), "Customizable Object Instance").clicked() {
                            chosen = Some(MenuAction::CreateDataAsset("Mutable", "COI_Variant"));
                        }
                    });

                    ui.menu_button("Paper2D", |ui| {
                        ui.set_min_width(210.0);
                        draw_section_header(ui, "PAPER 2D");
                        if draw_ue5_menu_row(ui, "SPR", Color32::from_rgb(82, 182, 214), "Paper Sprite").clicked() {
                            chosen = Some(MenuAction::CreateDataAsset("Paper2D", "SPR_Sprite"));
                        }
                        if draw_ue5_menu_row(ui, "FLB", Color32::from_rgb(96, 168, 214), "Paper Flipbook").clicked() {
                            chosen = Some(MenuAction::CreateDataAsset("Paper2D", "PFB_Flipbook"));
                        }
                        if draw_ue5_menu_row(ui, "TLS", Color32::from_rgb(76, 158, 198), "Tile Set").clicked() {
                            chosen = Some(MenuAction::CreateDataAsset("Paper2D", "TS_TileSet"));
                        }
                        if draw_ue5_menu_row(ui, "TLM", Color32::from_rgb(66, 148, 188), "Tile Map").clicked() {
                            chosen = Some(MenuAction::CreateDataAsset("Paper2D", "TM_TileMap"));
                        }
                    });

                    ui.menu_button("Physics", |ui| {
                        ui.set_min_width(210.0);
                        draw_section_header(ui, "PHYSICS");
                        if draw_ue5_menu_row(ui, "PM", Color32::from_rgb(206, 152, 68), "Physical Material").clicked() {
                            chosen = Some(MenuAction::CreateDataAsset("Physics", "PM_Surface"));
                        }
                        if draw_ue5_menu_row(ui, "PHA", Color32::from_rgb(218, 128, 56), "Physics Asset").clicked() {
                            chosen = Some(MenuAction::CreateDataAsset("Physics", "PA_Ragdoll"));
                        }
                    });

                    ui.menu_button("Procedural", |ui| {
                        ui.set_min_width(210.0);
                        draw_section_header(ui, "PROCEDURAL");
                        if draw_ue5_menu_row(ui, "PCG", Color32::from_rgb(86, 196, 152), "PCG Graph").clicked() {
                            chosen = Some(MenuAction::CreateDataAsset("Procedural", "PCG_Scatter"));
                        }
                        if draw_ue5_menu_row(ui, "LND", Color32::from_rgb(96, 176, 118), "Landscape Brush").clicked() {
                            chosen = Some(MenuAction::CreateDataAsset("Procedural", "LB_Terrain"));
                        }
                    });

                    ui.menu_button("Texture", |ui| {
                        ui.set_min_width(210.0);
                        draw_section_header(ui, "TEXTURES");
                        if draw_ue5_menu_row(ui, "RT", Color32::from_rgb(206, 72, 82), "Render Target").clicked() {
                            chosen = Some(MenuAction::CreateDataAsset("Textures", "RT_RenderTarget"));
                        }
                        if draw_ue5_menu_row(ui, "CUB", Color32::from_rgb(196, 86, 98), "Texture Cube").clicked() {
                            chosen = Some(MenuAction::CreateDataAsset("Textures", "TC_Cubemap"));
                        }
                        if draw_ue5_menu_row(ui, "CRT", Color32::from_rgb(186, 68, 86), "Canvas Render Target").clicked() {
                            chosen = Some(MenuAction::CreateDataAsset("Textures", "CRT_Canvas"));
                        }
                    });

                    ui.menu_button("User Interface", |ui| {
                        ui.set_min_width(210.0);
                        draw_section_header(ui, "USER INTERFACE (UMG)");
                        if draw_ue5_menu_row(ui, "WBP", Color32::from_rgb(208, 164, 48), "Widget Blueprint").clicked() {
                            chosen = Some(MenuAction::WidgetBlueprint);
                        }
                        if draw_ue5_menu_row(ui, "FNT", Color32::from_rgb(176, 182, 192), "Font").clicked() {
                            chosen = Some(MenuAction::CreateDataAsset("UI", "FNT_Typography"));
                        }
                        if draw_ue5_menu_row(ui, "SLT", Color32::from_rgb(156, 168, 188), "Slate Brush").clicked() {
                            chosen = Some(MenuAction::CreateDataAsset("UI", "SB_Brush"));
                        }
                    });
                });
        }

        if let Some(action) = chosen {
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
        let mut cancel = ui_ctx.input(|i| i.key_pressed(egui::Key::Escape));

        egui::Window::new("Create New Level")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .fixed_size(Vec2::new(380.0, 230.0))
            .show(ui_ctx, |ui| {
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
                        if ui.button("Cancel").clicked() {
                            cancel = true;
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
                        classes.instantiate_entity("Actor", "PlayerStart", Vec3::new(0.0, 1.0, 0.0))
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
                        self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
                        *self.ctx.world.write() = world;
                        self.selected_entity = None;
                        self.active_tab = EditorTab::Level;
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
        } else if cancel {
            dlg.open = false;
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
                let folder = if self.selected_folder == "All Content" {
                    "Animations".to_string()
                } else {
                    self.selected_folder.clone()
                };
                self.create_and_open_blend_space(ui_ctx, &folder);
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
                let name = format!("BFL_FunctionLibrary_{}", n);
                let mut g = BlueprintGraph::new(&name);
                g.parent_class = "BlueprintFunctionLibrary".into();
                g.add_function("UtilityFunction");
                self.blueprints.write().insert(g);
                self.open_editor_tab(EditorTab::Blueprint(name.clone()));
                self.show_toast(format!("✓ Creata {}", name));
            }
            MenuAction::BlueprintInterface => {
                let n = self.ctx.classes.read().interfaces.len() + 1;
                let name = format!("BPI_Interface_{}", n);
                self.ctx.classes.write().register_interface(
                    engine_core::actor_class::BlueprintInterfaceDef {
                        name: name.clone(),
                        description: "Interfaccia Blueprint disaccoppiata (UE5 BPI).".into(),
                        methods: vec![engine_core::actor_class::InterfaceMethodDef::new(
                            "OnInterfaceEvent",
                            "Messaggio interfaccia richiamabile senza dipendenze.",
                        )],
                    },
                );
                let mut g = BlueprintGraph::new(&name);
                g.parent_class = "Interface".into();
                g.implemented_interfaces.push(name.clone());
                g.add_function("OnInterfaceEvent");
                self.blueprints.write().insert(g);
                self.open_editor_tab(EditorTab::Blueprint(name.clone()));
                self.show_toast(format!("✓ Creata Interfaccia {}", name));
            }
            MenuAction::BlueprintMacroLibrary => {
                let n = self.blueprints.read().graphs.len() + 1;
                let name = format!("BML_MacroLibrary_{}", n);
                let mut g = BlueprintGraph::new(&name);
                g.parent_class = "Object".into();
                g.add_macro("CustomMacro");
                self.blueprints.write().insert(g);
                self.open_editor_tab(EditorTab::Blueprint(name.clone()));
                self.show_toast(format!("✓ Creata {}", name));
            }
            MenuAction::Enumeration => {
                let n = self.blueprints.read().graphs.len() + 1;
                let name = format!("E_CustomEnum_{}", n);
                let mut g = BlueprintGraph::new(&name);
                g.parent_class = "UserDefinedEnum".into();
                g.add_variable(BlueprintVariable::new("State_Idle", PinType::Int));
                g.add_variable(BlueprintVariable::new("State_Active", PinType::Int));
                g.add_variable(BlueprintVariable::new("State_Disabled", PinType::Int));
                self.blueprints.write().insert(g);
                self.open_editor_tab(EditorTab::Blueprint(name.clone()));
                self.show_toast(format!("✓ Creata Enumeration {}", name));
            }
            MenuAction::Structure => {
                let n = self.blueprints.read().graphs.len() + 1;
                let name = format!("F_CustomStruct_{}", n);
                let mut g = BlueprintGraph::new(&name);
                g.parent_class = "UserDefinedStruct".into();
                g.add_variable(BlueprintVariable::new("Id", PinType::String));
                g.add_variable(BlueprintVariable::new("Value", PinType::Float));
                g.add_variable(BlueprintVariable::new("bEnabled", PinType::Bool));
                self.blueprints.write().insert(g);
                self.open_editor_tab(EditorTab::Blueprint(name.clone()));
                self.show_toast(format!("✓ Creata Structure {}", name));
            }
            MenuAction::EditorUtilityBlueprint => {
                let n = self.blueprints.read().graphs.len() + 1;
                let name = format!("EUB_Utility_{}", n);
                let mut g = BlueprintGraph::new(&name);
                g.parent_class = "EditorUtilityBlueprint".into();
                g.add_function("RunUtility");
                self.blueprints.write().insert(g);
                self.open_editor_tab(EditorTab::Blueprint(name.clone()));
                self.show_toast(format!("✓ Creato {}", name));
            }
            MenuAction::EditorUtilityWidget | MenuAction::WidgetBlueprint => {
                self.create_and_open_widget();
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
                        },
                    );
                });
            }
            MenuAction::LevelSequence => {
                self.show_sequencer_window = true;
            }
            MenuAction::Material => {
                let idx = self.ctx.materials.read().list().len() + 1;
                let name = format!("M_Custom_{}", idx);
                let mat = engine_core::material::Material::preset(&name, PhysicalSurfaceType::Plastic);
                self.ctx.materials.write().insert(mat);
                self.show_material_editor = true;
                self.ctx.logger.info("Material", format!("Created Material '{}'", name));
                self.show_toast(format!("✓ Creato Material '{}'", name));
            }
            MenuAction::MaterialInstance => {
                let idx = self.ctx.materials.read().list().len() + 1;
                let name = format!("MI_Instance_{}", idx);
                let mat = engine_core::material::Material::preset(&name, PhysicalSurfaceType::Metal);
                self.ctx.materials.write().insert(mat);
                self.show_material_editor = true;
                self.ctx.logger.info("Material", format!("Created Material Instance '{}'", name));
                self.show_toast(format!("✓ Creato Material Instance '{}'", name));
            }
            MenuAction::NiagaraSystem => {
                self.open_editor_tab(EditorTab::NiagaraVfx);
            }
            MenuAction::MetaSoundSource => {
                let folder = if self.selected_folder == "All Content" { "Audio".to_string() } else { self.selected_folder.clone() };
                let dir = self.current_project.content_dir().join(&folder);
                let _ = std::fs::create_dir_all(&dir);
                let mut idx = 1usize;
                while dir.join(format!("MS_Source_{}.metasound.json", idx)).exists() {
                    idx += 1;
                }
                let name = format!("MS_Source_{}", idx);
                let mut patch = engine_audio::MetaSoundPatch::new(&name, engine_audio::AudioBus::Sfx, 2.0);
                patch.description = "UE5 MetaSound Source — mixa file audio WavePlayer, oscillatori e DSP FX.".into();
                let first_sample = self.audio_samples.keys().next().cloned().unwrap_or_else(|| "default".into());
                let wp = patch.add_node(
                    "Wave Player",
                    [30.0, 50.0],
                    engine_audio::DspNodeKind::WavePlayer { sample_name: first_sample, pitch_ratio: 1.0, looping: false, gain: 0.9 },
                );
                let mix = patch.add_node(
                    "4-Ch Audio Mixer",
                    [260.0, 80.0],
                    engine_audio::DspNodeKind::AudioMixer { gain_a: 1.0, gain_b: 0.5, gain_c: 0.5, gain_d: 0.5 },
                );
                let out = patch.add_node("Stereo Output", [500.0, 80.0], engine_audio::DspNodeKind::AudioOutput { master_gain: 0.9 });
                patch.connect(wp, "out", mix, "in_a");
                patch.connect(mix, "out", out, "in");
                if let Ok(json) = serde_json::to_string_pretty(&patch) {
                    let _ = std::fs::write(dir.join(format!("{}.metasound.json", name)), json);
                }
                self.metasound_state.graph.patches.push(patch);
                self.metasound_state.graph.active_idx = self.metasound_state.graph.patches.len() - 1;
                self.metasound_state.active_tab = crate::metasound::MetaSoundTab::DspGraph;
                self.content_folders = self.current_project.list_content_folders();
                self.open_editor_tab(EditorTab::MetaSound);
                self.show_toast(format!("✓ Creato MetaSound Source '{}' in Content/{}", name, folder));
            }
            MenuAction::MetaSoundPatch => {
                let folder = if self.selected_folder == "All Content" { "Audio".to_string() } else { self.selected_folder.clone() };
                let dir = self.current_project.content_dir().join(&folder);
                let _ = std::fs::create_dir_all(&dir);
                let mut idx = 1usize;
                while dir.join(format!("MSP_Patch_{}.mspatch.json", idx)).exists() {
                    idx += 1;
                }
                let name = format!("MSP_Patch_{}", idx);
                let mut patch = engine_audio::MetaSoundPatch::new(&name, engine_audio::AudioBus::Sfx, 1.5);
                patch.description = "Reusable UE5 MetaSound Patch (DSP FX subgraph).".into();
                let lpf = patch.add_node("4-Pole Ladder LP", [60.0, 80.0], engine_audio::DspNodeKind::LadderLowPass { cutoff_hz: 2400.0, resonance: 0.8, drive: 1.2 });
                let rev = patch.add_node("Schroeder Reverb", [300.0, 80.0], engine_audio::DspNodeKind::SchroederReverb { room_size: 0.65, damping: 0.4, wet: 0.35 });
                let out = patch.add_node("Stereo Output", [540.0, 80.0], engine_audio::DspNodeKind::AudioOutput { master_gain: 0.9 });
                patch.connect(lpf, "out", rev, "in");
                patch.connect(rev, "out", out, "in");
                if let Ok(json) = serde_json::to_string_pretty(&patch) {
                    let _ = std::fs::write(dir.join(format!("{}.mspatch.json", name)), json);
                }
                self.metasound_state.graph.patches.push(patch);
                self.metasound_state.graph.active_idx = self.metasound_state.graph.patches.len() - 1;
                self.metasound_state.active_tab = crate::metasound::MetaSoundTab::DspGraph;
                self.content_folders = self.current_project.list_content_folders();
                self.open_editor_tab(EditorTab::MetaSound);
                self.show_toast(format!("✓ Creato MetaSound Patch '{}' in Content/{}", name, folder));
            }
            MenuAction::SoundCue => {
                let folder = if self.selected_folder == "All Content" { "Audio".to_string() } else { self.selected_folder.clone() };
                let dir = self.current_project.content_dir().join(&folder);
                let _ = std::fs::create_dir_all(&dir);
                let mut idx = 1usize;
                while dir.join(format!("SC_Cue_{}.soundcue.json", idx)).exists() {
                    idx += 1;
                }
                let name = format!("SC_Cue_{}", idx);
                let payload = format!("{{\n  \"name\": \"{}\",\n  \"type\": \"SoundCue\",\n  \"volume\": 1.0,\n  \"pitch_min\": 0.92,\n  \"pitch_max\": 1.08,\n  \"variations\": []\n}}\n", name);
                let _ = std::fs::write(dir.join(format!("{}.soundcue.json", name)), payload);
                self.metasound_state.active_tab = crate::metasound::MetaSoundTab::Middleware;
                self.content_folders = self.current_project.list_content_folders();
                self.open_editor_tab(EditorTab::MetaSound);
                self.show_toast(format!("✓ Creato Sound Cue '{}' in Content/{}", name, folder));
            }
            MenuAction::SoundAttenuation => {
                let folder = if self.selected_folder == "All Content" { "Audio".to_string() } else { self.selected_folder.clone() };
                let dir = self.current_project.content_dir().join(&folder);
                let _ = std::fs::create_dir_all(&dir);
                let mut idx = 1usize;
                while dir.join(format!("ATT_Spatial_{}.attenuation.json", idx)).exists() {
                    idx += 1;
                }
                let name = format!("ATT_Spatial_{}", idx);
                let asset = crate::metasound::sound_wave_editor::SoundAttenuationAsset { name: name.clone(), ..Default::default() };
                let path = dir.join(format!("{}.attenuation.json", name));
                if let Ok(json) = serde_json::to_string_pretty(&asset) {
                    let _ = std::fs::write(&path, json);
                }
                self.metasound_state.attenuation.asset = asset;
                self.metasound_state.attenuation.file_path = Some(path);
                self.metasound_state.active_tab = crate::metasound::MetaSoundTab::Attenuation;
                self.content_folders = self.current_project.list_content_folders();
                self.open_editor_tab(EditorTab::MetaSound);
                self.show_toast(format!("✓ Creato Sound Attenuation '{}' in Content/{}", name, folder));
            }
            MenuAction::SoundMix => {
                let folder = if self.selected_folder == "All Content" { "Audio".to_string() } else { self.selected_folder.clone() };
                let dir = self.current_project.content_dir().join(&folder);
                let _ = std::fs::create_dir_all(&dir);
                let mut idx = 1usize;
                while dir.join(format!("SM_Mix_{}.soundmix.json", idx)).exists() {
                    idx += 1;
                }
                let name = format!("SM_Mix_{}", idx);
                let payload = format!("{{\n  \"name\": \"{}\",\n  \"type\": \"SoundMix\",\n  \"fade_in_s\": 0.5,\n  \"fade_out_s\": 0.5,\n  \"bus_overrides\": {{ \"Music\": 0.5, \"Sfx\": 1.0 }}\n}}\n", name);
                let _ = std::fs::write(dir.join(format!("{}.soundmix.json", name)), payload);
                self.metasound_state.active_tab = crate::metasound::MetaSoundTab::Middleware;
                self.content_folders = self.current_project.list_content_folders();
                self.open_editor_tab(EditorTab::MetaSound);
                self.show_toast(format!("✓ Creato Sound Mix '{}' in Content/{}", name, folder));
            }
            MenuAction::SoundSubmix => {
                let folder = if self.selected_folder == "All Content" { "Audio".to_string() } else { self.selected_folder.clone() };
                let dir = self.current_project.content_dir().join(&folder);
                let _ = std::fs::create_dir_all(&dir);
                let mut idx = 1usize;
                while dir.join(format!("SUB_Submix_{}.submix.json", idx)).exists() {
                    idx += 1;
                }
                let name = format!("SUB_Submix_{}", idx);
                let payload = format!("{{\n  \"name\": \"{}\",\n  \"type\": \"SoundSubmix\",\n  \"gain\": 1.0,\n  \"eq_low_db\": 0.0,\n  \"eq_mid_db\": 0.0,\n  \"eq_high_db\": 0.0\n}}\n", name);
                let _ = std::fs::write(dir.join(format!("{}.submix.json", name)), payload);
                self.metasound_state.active_tab = crate::metasound::MetaSoundTab::Middleware;
                self.content_folders = self.current_project.list_content_folders();
                self.open_editor_tab(EditorTab::MetaSound);
                self.show_toast(format!("✓ Creato Sound Submix '{}' in Content/{}", name, folder));
            }
            MenuAction::BehaviorTree => {
                self.show_bt_window = true;
            }
            MenuAction::CreateDataAsset(default_folder, prefix) => {
                let folder = if self.selected_folder == "All Content" {
                    default_folder.to_string()
                } else {
                    self.selected_folder.clone()
                };
                let dir = self.current_project.content_dir().join(&folder);
                let _ = std::fs::create_dir_all(&dir);
                let mut idx = 1usize;
                let mut path = dir.join(format!("{}_{}.json", prefix, idx));
                while path.exists() {
                    idx += 1;
                    path = dir.join(format!("{}_{}.json", prefix, idx));
                }
                let asset_name = format!("{}_{}", prefix, idx);
                let payload = format!(
                    "{{\n  \"name\": \"{}\",\n  \"category\": \"{}\",\n  \"engine\": \"RedDragonEngine\"\n}}\n",
                    asset_name, folder
                );
                let _ = std::fs::write(&path, payload);
                self.content_folders = self.current_project.list_content_folders();
                self.ctx.logger.info("Content", format!("Created asset Content/{}/{}.json", folder, asset_name));
                self.show_toast(format!("✓ Creato asset '{}.json' in Content/{}", asset_name, folder));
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
        MenuItem { label: "Data Table", category: "Data", badge: "DT", color: Color32::from_rgb(86, 168, 214), action: MenuAction::CreateDataAsset("Data", "DT_DataTable") },
        MenuItem { label: "Data Asset", category: "Data", badge: "DA", color: Color32::from_rgb(96, 148, 206), action: MenuAction::CreateDataAsset("Data", "DA_DataAsset") },
        MenuItem { label: "Foliage Type", category: "Foliage", badge: "FOL", color: Color32::from_rgb(76, 176, 86), action: MenuAction::CreateDataAsset("Foliage", "FT_FoliageType") },
        MenuItem { label: "Niagara System", category: "FX", badge: "NS", color: theme::UE5_ASSET_VFX, action: MenuAction::NiagaraSystem },
        MenuItem { label: "Input Action", category: "Input", badge: "IA", color: Color32::from_rgb(82, 168, 232), action: MenuAction::CreateDataAsset("Input", "IA_Action") },
        MenuItem { label: "Input Mapping Context", category: "Input", badge: "IMC", color: Color32::from_rgb(66, 148, 218), action: MenuAction::CreateDataAsset("Input", "IMC_Default") },
        MenuItem { label: "Material", category: "Material", badge: "MAT", color: Color32::from_rgb(56, 186, 86), action: MenuAction::Material },
        MenuItem { label: "Material Instance", category: "Material", badge: "MI", color: Color32::from_rgb(42, 206, 118), action: MenuAction::MaterialInstance },
        MenuItem { label: "Material Function", category: "Material", badge: "MF", color: Color32::from_rgb(62, 168, 138), action: MenuAction::CreateDataAsset("Materials", "MF_Function") },
        MenuItem { label: "Media Player", category: "Media", badge: "MP", color: Color32::from_rgb(186, 96, 198), action: MenuAction::CreateDataAsset("Media", "MP_Player") },
        MenuItem { label: "Dialogue Graph", category: "Miscellaneous", badge: "DLG", color: Color32::from_rgb(196, 152, 68), action: MenuAction::CreateDataAsset("Data", "DLG_Dialogue") },
        MenuItem { label: "Customizable Object", category: "Mutable", badge: "CO", color: Color32::from_rgb(168, 128, 212), action: MenuAction::CreateDataAsset("Mutable", "CO_Character") },
        MenuItem { label: "Paper Sprite", category: "Paper2D", badge: "SPR", color: Color32::from_rgb(82, 182, 214), action: MenuAction::CreateDataAsset("Paper2D", "SPR_Sprite") },
        MenuItem { label: "Physical Material", category: "Physics", badge: "PM", color: Color32::from_rgb(206, 152, 68), action: MenuAction::CreateDataAsset("Physics", "PM_Surface") },
        MenuItem { label: "PCG Graph", category: "Procedural", badge: "PCG", color: Color32::from_rgb(86, 196, 152), action: MenuAction::CreateDataAsset("Procedural", "PCG_Scatter") },
        MenuItem { label: "Render Target", category: "Texture", badge: "RT", color: Color32::from_rgb(206, 72, 82), action: MenuAction::CreateDataAsset("Textures", "RT_RenderTarget") },
        MenuItem { label: "Widget Blueprint", category: "User Interface", badge: "WBP", color: Color32::from_rgb(208, 164, 48), action: MenuAction::WidgetBlueprint },
    ]
}
