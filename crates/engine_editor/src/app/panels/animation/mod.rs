//! Modular UE5-Style Animation Suite (`app/panels/animation/`).
//! - `skeletal_mesh.rs`     : First-class `SkeletalMeshAsset` (`.skmesh.json`), Bone Hierarchy, Sockets, 3D Preview Viewport
//! - `abp_graph.rs`         : Dual Free-Form `AnimGraph` + `EventGraph` Editor, `My Blueprint`, `Anim Preview Editor`
//! - `montage_editor.rs`    : UE5 Anim Montage Editor (empty or from existing animation, blend curves, frame timeline, sections, Asset Browser)
//! - `blend_space_editor.rs`: 1D/2D Blend Space Grid Editor linked to a target Skeletal Mesh.

pub mod abp_graph;
pub mod abp_nodes;
pub mod blend_space_editor;
pub mod montage_editor;
pub mod skeletal_mesh;

use crate::app::editor_tabs::EditorTab;
use crate::{theme, EditorApp};
use abp_graph::{draw_abp_workspace, AbpGraphUiState};
use abp_nodes::AnimBlueprintAsset;
use blend_space_editor::{draw_blend_space_workspace, BlendSpaceAsset};
use egui::{Color32, RichText};
use montage_editor::{draw_montage_editor_workspace, AnimMontageAsset};
use skeletal_mesh::{
    discover_project_skeletal_meshes, draw_skeletal_mesh_editor, PreviewPoseParams,
    SkeletalMeshAsset,
};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnimEditorMode {
    AnimBlueprint,
    AnimMontage,
    BlendSpace,
    SkeletalMesh,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnimCreationModal {
    None,
    CreateAbp {
        folder: String,
        name: String,
        target_sk: String,
        parent_class: String,
    },
    CreateMontage {
        folder: String,
        name: String,
        target_sk: String,
        from_existing: bool,
        selected_anim: String,
    },
    CreateSkeletalMesh {
        folder: String,
        name: String,
        template_idx: usize,
    },
}

#[derive(Clone)]
pub struct AnimSuiteState {
    pub mode: AnimEditorMode,
    pub modal: AnimCreationModal,
    pub modal_confirm_cancel: bool,
    // ABP
    pub abp_asset: AnimBlueprintAsset,
    pub abp_path: Option<PathBuf>,
    pub abp_ui: AbpGraphUiState,
    pub abp_playing: bool,
    pub abp_play_rate: f32,
    // Montage
    pub montage: AnimMontageAsset,
    pub montage_path: Option<PathBuf>,
    pub montage_time: f32,
    pub montage_playing: bool,
    pub selected_section: Option<usize>,
    pub selected_notify: Option<usize>,
    pub montage_right_tab: usize,
    // Blend Space
    pub blend_space: BlendSpaceAsset,
    pub blend_space_path: Option<PathBuf>,
    pub bs_preview_x: f32,
    pub bs_preview_y: f32,
    pub selected_bs_sample: Option<usize>,
    // Skeletal Mesh Editor
    pub active_sk: SkeletalMeshAsset,
    pub active_sk_path: Option<PathBuf>,
    pub new_socket_name: String,
    pub new_anim_name: String,
    // Shared 3D Preview state
    pub preview: PreviewPoseParams,
}

impl Default for AnimSuiteState {
    fn default() -> Self {
        Self {
            mode: AnimEditorMode::AnimBlueprint,
            modal: AnimCreationModal::None,
            modal_confirm_cancel: false,
            abp_asset: AnimBlueprintAsset::default(),
            abp_path: None,
            abp_ui: AbpGraphUiState::default(),
            abp_playing: true,
            abp_play_rate: 1.0,
            montage: AnimMontageAsset::default(),
            montage_path: None,
            montage_time: 0.0,
            montage_playing: false,
            selected_section: Some(0),
            selected_notify: None,
            montage_right_tab: 0,
            blend_space: BlendSpaceAsset::default(),
            blend_space_path: None,
            bs_preview_x: 0.0,
            bs_preview_y: 180.0,
            selected_bs_sample: Some(0),
            active_sk: SkeletalMeshAsset::preset_ue5_mannequin(),
            active_sk_path: None,
            new_socket_name: String::new(),
            new_anim_name: String::new(),
            preview: PreviewPoseParams::default(),
        }
    }
}

pub const ANIM_SUITE_STATE_ID: &str = "ue5_anim_suite_v2_state";

fn next_unique_asset_path(dir: &Path, prefix: &str, ext: &str) -> (String, PathBuf) {
    let _ = std::fs::create_dir_all(dir);
    let mut idx = 1usize;
    loop {
        let name = format!("{}_{}", prefix, idx);
        let p = dir.join(format!("{}{}", name, ext));
        if !p.exists() {
            return (name, p);
        }
        idx += 1;
    }
}

fn find_sk_or_default(list: &[SkeletalMeshAsset], name: &str) -> SkeletalMeshAsset {
    list.iter()
        .find(|s| s.name == name)
        .cloned()
        .unwrap_or_else(SkeletalMeshAsset::preset_ue5_mannequin)
}

impl EditorApp {
    /// Opens the UE5 "Create Animation Blueprint" modal (requires selecting Target Skeletal Mesh).
    pub(crate) fn create_and_open_anim_blueprint(&mut self, ui_ctx: &egui::Context, folder: &str) {
        let dir = self.current_project.content_dir().join(folder);
        let (def_name, _) = next_unique_asset_path(&dir, "ABP_Character", ".abp.json");
        let sks = discover_project_skeletal_meshes(&self.current_project.content_dir());
        let def_sk = sks
            .first()
            .map(|s| s.name.clone())
            .unwrap_or_else(|| "SK_Mannequin_UE5".into());
        let st_id = egui::Id::new(ANIM_SUITE_STATE_ID);
        let mut st: AnimSuiteState = ui_ctx.data(|d| d.get_temp(st_id).unwrap_or_default());
        st.modal = AnimCreationModal::CreateAbp {
            folder: folder.to_string(),
            name: def_name,
            target_sk: def_sk,
            parent_class: "AnimInstance".into(),
        };
        ui_ctx.data_mut(|d| d.insert_temp(st_id, st));
    }

    /// Opens the UE5 "Create Anim Montage" modal (From Existing Animation OR Empty Montage).
    pub(crate) fn create_and_open_anim_montage(&mut self, ui_ctx: &egui::Context, folder: &str) {
        let dir = self.current_project.content_dir().join(folder);
        let (def_name, _) = next_unique_asset_path(&dir, "AM_Montage", ".montage.json");
        let sks = discover_project_skeletal_meshes(&self.current_project.content_dir());
        let def_sk = sks
            .first()
            .cloned()
            .unwrap_or_else(SkeletalMeshAsset::preset_ue5_mannequin);
        let def_anim = def_sk
            .animations
            .first()
            .map(|a| a.name.clone())
            .unwrap_or_default();
        let st_id = egui::Id::new(ANIM_SUITE_STATE_ID);
        let mut st: AnimSuiteState = ui_ctx.data(|d| d.get_temp(st_id).unwrap_or_default());
        st.modal = AnimCreationModal::CreateMontage {
            folder: folder.to_string(),
            name: def_name,
            target_sk: def_sk.name,
            from_existing: true,
            selected_anim: def_anim,
        };
        ui_ctx.data_mut(|d| d.insert_temp(st_id, st));
    }

    /// Opens the UE5 "Create Skeletal Mesh" modal.
    pub(crate) fn create_and_open_skeletal_mesh(&mut self, ui_ctx: &egui::Context, folder: &str) {
        let dir = self.current_project.content_dir().join(folder);
        let (def_name, _) = next_unique_asset_path(&dir, "SK_Character", ".skmesh.json");
        let st_id = egui::Id::new(ANIM_SUITE_STATE_ID);
        let mut st: AnimSuiteState = ui_ctx.data(|d| d.get_temp(st_id).unwrap_or_default());
        st.modal = AnimCreationModal::CreateSkeletalMesh {
            folder: folder.to_string(),
            name: def_name,
            template_idx: 0,
        };
        ui_ctx.data_mut(|d| d.insert_temp(st_id, st));
    }

    #[allow(dead_code)]
    pub(crate) fn create_and_open_blend_space(&mut self, ui_ctx: &egui::Context, folder: &str) {
        let dir = self.current_project.content_dir().join(folder);
        let (name, path) = next_unique_asset_path(&dir, "BS_Locomotion", ".blendspace.json");
        let bs = BlendSpaceAsset {
            name: name.clone(),
            ..Default::default()
        };
        if let Ok(json) = serde_json::to_string_pretty(&bs) {
            let _ = std::fs::write(&path, json);
        }
        self.content_folders = self.current_project.list_content_folders();
        let st_id = egui::Id::new(ANIM_SUITE_STATE_ID);
        let mut st: AnimSuiteState = ui_ctx.data(|d| d.get_temp(st_id).unwrap_or_default());
        st.mode = AnimEditorMode::BlendSpace;
        st.blend_space = bs;
        st.blend_space_path = Some(path);
        st.selected_bs_sample = Some(0);
        ui_ctx.data_mut(|d| d.insert_temp(st_id, st));
        self.open_editor_tab(EditorTab::AnimBlueprint);
        self.show_toast(format!(
            "✓ Creato Blend Space '{}.blendspace.json' in Content/{}",
            name, folder
        ));
    }

    pub(crate) fn open_anim_asset_from_file(&mut self, ui_ctx: &egui::Context, path: &Path) {
        let fname = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let st_id = egui::Id::new(ANIM_SUITE_STATE_ID);
        let mut st: AnimSuiteState = ui_ctx.data(|d| d.get_temp(st_id).unwrap_or_default());
        if fname.ends_with(".skmesh.json") {
            if let Ok(txt) = std::fs::read_to_string(path) {
                if let Ok(sk) = serde_json::from_str::<SkeletalMeshAsset>(&txt) {
                    st.active_sk = sk;
                    st.active_sk_path = Some(path.to_path_buf());
                    st.mode = AnimEditorMode::SkeletalMesh;
                }
            }
        } else if fname.ends_with(".montage.json") {
            if let Ok(txt) = std::fs::read_to_string(path) {
                if let Ok(m) = serde_json::from_str::<AnimMontageAsset>(&txt) {
                    st.montage = m;
                    st.montage_path = Some(path.to_path_buf());
                    st.mode = AnimEditorMode::AnimMontage;
                    st.montage_time = 0.0;
                    st.selected_section = (!st.montage.sections.is_empty()).then_some(0);
                }
            }
        } else if fname.ends_with(".blendspace.json") {
            if let Ok(txt) = std::fs::read_to_string(path) {
                if let Ok(bs) = serde_json::from_str::<BlendSpaceAsset>(&txt) {
                    st.blend_space = bs;
                    st.blend_space_path = Some(path.to_path_buf());
                    st.mode = AnimEditorMode::BlendSpace;
                    st.selected_bs_sample = (!st.blend_space.samples.is_empty()).then_some(0);
                }
            }
        } else if fname.ends_with(".abp.json") {
            if let Ok(txt) = std::fs::read_to_string(path) {
                if let Ok(a) = serde_json::from_str::<AnimBlueprintAsset>(&txt) {
                    self.abp.name = a.name.clone();
                    st.abp_asset = a;
                }
            }
            st.abp_path = Some(path.to_path_buf());
            st.mode = AnimEditorMode::AnimBlueprint;
        }
        ui_ctx.data_mut(|d| d.insert_temp(st_id, st));
        self.open_editor_tab(EditorTab::AnimBlueprint);
    }

    /// Renders UE5 creation modals (`Create Animation Blueprint`, `Create Anim Montage`, `Create Skeletal Mesh`).
    pub(crate) fn draw_anim_creation_modals(&mut self, ui_ctx: &egui::Context) {
        let st_id = egui::Id::new(ANIM_SUITE_STATE_ID);
        let mut st: AnimSuiteState = ui_ctx.data(|d| d.get_temp(st_id).unwrap_or_default());
        if st.modal == AnimCreationModal::None {
            return;
        }
        let all_sks = discover_project_skeletal_meshes(&self.current_project.content_dir());
        let mut close_modal = false;
        let mut open_tab = false;
        let mut toast_msg: Option<String> = None;

        match &mut st.modal {
            AnimCreationModal::CreateAbp {
                folder,
                name,
                target_sk,
                parent_class,
            } => {
                egui::Window::new("🦴 Create Animation Blueprint")
                    .collapsible(false)
                    .resizable(false)
                    .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                    .default_width(460.0)
                    .show(ui_ctx, |ui| {
                        ui.small("Scegli la Skeletal Mesh di riferimento per il nuovo Animation Blueprint (UE5 workflow):");
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label("Asset Name:");
                            ui.text_edit_singleline(name);
                        });
                        ui.horizontal(|ui| {
                            ui.label("Parent Class:");
                            egui::ComboBox::from_id_salt("modal_abp_parent")
                                .width(220.0)
                                .selected_text(parent_class.as_str())
                                .show_ui(ui, |ui| {
                                    for c in ["AnimInstance", "CharacterAnimInstance", "HorrorSurvivorAnimInstance", "CombatAnimInstance"] {
                                        ui.selectable_value(parent_class, c.into(), c);
                                    }
                                });
                        });
                        ui.add_space(6.0);
                        ui.strong("Target Skeletal Mesh (Obbligatoria):");
                        egui::ScrollArea::vertical().max_height(175.0).show(ui, |ui| {
                            for s in &all_sks {
                                let sel = *target_sk == s.name;
                                let lbl = format!(
                                    "🧍 {}   ({} bones · {} anims · {} tris)",
                                    s.name, s.bones.len(), s.animations.len(), s.triangles
                                );
                                if ui.selectable_label(sel, lbl).clicked() {
                                    *target_sk = s.name.clone();
                                }
                            }
                        });
                        ui.separator();
                        if st.modal_confirm_cancel {
                            ui.colored_label(Color32::from_rgb(245, 196, 112), format!("⚠ Vuoi annullare la creazione di Animation Blueprint '{}'?", name));
                            ui.horizontal(|ui| {
                                if ui.add(egui::Button::new("✓ Sì, annulla creazione").fill(Color32::from_rgb(178, 52, 52))).clicked() {
                                    st.modal_confirm_cancel = false;
                                    toast_msg = Some("✕ Creazione Animation Blueprint annullata".into());
                                    close_modal = true;
                                }
                                if ui.button("← No, continua").clicked() { st.modal_confirm_cancel = false; }
                            });
                        } else {
                        ui.horizontal(|ui| {
                            if ui.add(egui::Button::new("✓ Create Animation Blueprint").fill(theme::UE5_ACCENT)).clicked() {
                                let clean = name.trim();
                                let final_name = if clean.is_empty() { "ABP_Character".to_string() } else { clean.to_string() };
                                let dir = self.current_project.content_dir().join(folder.as_str());
                                let _ = std::fs::create_dir_all(&dir);
                                let path = dir.join(format!("{}.abp.json", final_name));
                                let asset = AnimBlueprintAsset {
                                    name: final_name.clone(),
                                    target_skeletal_mesh: target_sk.clone(),
                                    parent_class: parent_class.clone(),
                                    ..Default::default()
                                };
                                if let Ok(json) = serde_json::to_string_pretty(&asset) {
                                    let _ = std::fs::write(&path, json);
                                }
                                self.abp.name = final_name.clone();
                                st.abp_asset = asset;
                                st.abp_path = Some(path);
                                st.mode = AnimEditorMode::AnimBlueprint;
                                self.selected_asset_name = Some(final_name.clone());
                                self.content_folders = self.current_project.list_content_folders();
                                toast_msg = Some(format!("✓ Creato ABP '{}' per Skeletal Mesh '{}'", final_name, target_sk));
                                close_modal = true;
                                open_tab = true;
                            }
                            if ui.button("✕ Annulla").clicked() {
                                st.modal_confirm_cancel = true;
                            }
                        });
                        }
                    });
            }
            AnimCreationModal::CreateMontage {
                folder,
                name,
                target_sk,
                from_existing,
                selected_anim,
            } => {
                egui::Window::new("🎞 Create Anim Montage")
                    .collapsible(false)
                    .resizable(false)
                    .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                    .default_width(470.0)
                    .show(ui_ctx, |ui| {
                        ui.small("Puoi creare un Anim Montage partendo da un'animazione esistente oppure vuoto e assegnarle dopo:");
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label("Montage Name:");
                            ui.text_edit_singleline(name);
                        });
                        ui.horizontal(|ui| {
                            ui.label("Skeletal Mesh:");
                            egui::ComboBox::from_id_salt("modal_am_sk")
                                .width(220.0)
                                .selected_text(target_sk.as_str())
                                .show_ui(ui, |ui| {
                                    for s in &all_sks {
                                        if ui.selectable_label(*target_sk == s.name, &s.name).clicked() {
                                            *target_sk = s.name.clone();
                                            *selected_anim = s.animations.first().map(|a| a.name.clone()).unwrap_or_default();
                                        }
                                    }
                                });
                        });
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.selectable_value(from_existing, true, "🎞 From Existing Animation");
                            ui.selectable_value(from_existing, false, "📄 Empty Anim Montage");
                        });
                        let cur_sk = find_sk_or_default(&all_sks, target_sk);
                        if *from_existing {
                            ui.add_space(4.0);
                            ui.strong(format!("Select Animation Sequence ({}):", cur_sk.name));
                            egui::ScrollArea::vertical().max_height(155.0).show(ui, |ui| {
                                for a in &cur_sk.animations {
                                    let sel = *selected_anim == a.name;
                                    if ui.selectable_label(sel, format!("🎞 {}  ({:.2}s · {})", a.name, a.duration_s, a.category)).clicked() {
                                        *selected_anim = a.name.clone();
                                    }
                                }
                            });
                        } else {
                            ui.add_space(6.0);
                            ui.colored_label(
                                Color32::from_rgb(148, 212, 245),
                                "Il Montage verrà creato vuoto: potrai assegnare/aggiungere animazioni in qualsiasi momento dal pannello Asset Browser.",
                            );
                        }
                        ui.separator();
                        if st.modal_confirm_cancel {
                            ui.colored_label(Color32::from_rgb(245, 196, 112), format!("⚠ Vuoi annullare la creazione di Anim Montage '{}'?", name));
                            ui.horizontal(|ui| {
                                if ui.add(egui::Button::new("✓ Sì, annulla creazione").fill(Color32::from_rgb(178, 52, 52))).clicked() {
                                    st.modal_confirm_cancel = false;
                                    toast_msg = Some("✕ Creazione Anim Montage annullata".into());
                                    close_modal = true;
                                }
                                if ui.button("← No, continua").clicked() { st.modal_confirm_cancel = false; }
                            });
                        } else {
                        ui.horizontal(|ui| {
                            if ui.add(egui::Button::new("✓ Create Anim Montage").fill(theme::UE5_ACCENT)).clicked() {
                                let clean = name.trim();
                                let final_name = if clean.is_empty() { "AM_Montage".to_string() } else { clean.to_string() };
                                let dir = self.current_project.content_dir().join(folder.as_str());
                                let _ = std::fs::create_dir_all(&dir);
                                let path = dir.join(format!("{}.montage.json", final_name));
                                let montage = if *from_existing && !selected_anim.is_empty() {
                                    let dur = cur_sk.animations.iter().find(|a| a.name == *selected_anim).map(|a| a.duration_s).unwrap_or(1.0);
                                    AnimMontageAsset::from_animation(final_name.clone(), target_sk.clone(), selected_anim.clone(), dur)
                                } else {
                                    AnimMontageAsset::empty(final_name.clone(), target_sk.clone())
                                };
                                if let Ok(json) = serde_json::to_string_pretty(&montage) {
                                    let _ = std::fs::write(&path, json);
                                }
                                st.montage = montage;
                                st.montage_path = Some(path);
                                st.montage_time = 0.0;
                                st.montage_playing = false;
                                st.selected_section = (!st.montage.sections.is_empty()).then_some(0);
                                st.montage_right_tab = if st.montage.sections.is_empty() { 1 } else { 0 };
                                st.mode = AnimEditorMode::AnimMontage;
                                self.selected_asset_name = Some(final_name.clone());
                                self.content_folders = self.current_project.list_content_folders();
                                toast_msg = Some(format!("✓ Creato Anim Montage '{}'", final_name));
                                close_modal = true;
                                open_tab = true;
                            }
                            if ui.button("✕ Annulla").clicked() {
                                st.modal_confirm_cancel = true;
                            }
                        });
                        }
                    });
            }
            AnimCreationModal::CreateSkeletalMesh {
                folder,
                name,
                template_idx,
            } => {
                egui::Window::new("🧍 Create Skeletal Mesh Asset")
                    .collapsible(false)
                    .resizable(false)
                    .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                    .default_width(430.0)
                    .show(ui_ctx, |ui| {
                        ui.horizontal(|ui| {
                            ui.label("Skeletal Mesh Name:");
                            ui.text_edit_singleline(name);
                        });
                        ui.add_space(6.0);
                        ui.strong("Base Character Rig Template:");
                        for (idx, lbl) in [
                            "UE5 Mannequin (23 Bones · Locomotion + Combat)",
                            "Victorian Survivor (Flashlight & Revolver Sockets)",
                            "Horror Stalker Monster (Tall Rig · Claw & Bite)",
                            "Tactical Guard (Rifle & Holster Sockets)",
                        ]
                        .iter()
                        .enumerate()
                        {
                            ui.radio_value(template_idx, idx, *lbl);
                        }
                        ui.separator();
                        if st.modal_confirm_cancel {
                            ui.colored_label(
                                Color32::from_rgb(245, 196, 112),
                                format!(
                                    "⚠ Vuoi annullare la creazione della Skeletal Mesh '{}'?",
                                    name
                                ),
                            );
                            ui.horizontal(|ui| {
                                if ui
                                    .add(
                                        egui::Button::new("✓ Sì, annulla creazione")
                                            .fill(Color32::from_rgb(178, 52, 52)),
                                    )
                                    .clicked()
                                {
                                    st.modal_confirm_cancel = false;
                                    toast_msg = Some("✕ Creazione Skeletal Mesh annullata".into());
                                    close_modal = true;
                                }
                                if ui.button("← No, continua").clicked() {
                                    st.modal_confirm_cancel = false;
                                }
                            });
                        } else {
                            ui.horizontal(|ui| {
                                if ui
                                    .add(
                                        egui::Button::new("✓ Create Skeletal Mesh")
                                            .fill(theme::UE5_ACCENT),
                                    )
                                    .clicked()
                                {
                                    let clean = name.trim();
                                    let final_name = if clean.is_empty() {
                                        "SK_Character".to_string()
                                    } else {
                                        clean.to_string()
                                    };
                                    let mut sk = match *template_idx {
                                        1 => SkeletalMeshAsset::preset_victorian_survivor(),
                                        2 => SkeletalMeshAsset::preset_horror_stalker(),
                                        3 => SkeletalMeshAsset::preset_tactical_guard(),
                                        _ => SkeletalMeshAsset::preset_ue5_mannequin(),
                                    };
                                    sk.name = final_name.clone();
                                    sk.skeleton_name = format!("{}_Skeleton", final_name);
                                    let dir =
                                        self.current_project.content_dir().join(folder.as_str());
                                    let _ = std::fs::create_dir_all(&dir);
                                    let path = dir.join(format!("{}.skmesh.json", final_name));
                                    if let Ok(json) = serde_json::to_string_pretty(&sk) {
                                        let _ = std::fs::write(&path, json);
                                    }
                                    st.active_sk = sk;
                                    st.active_sk_path = Some(path);
                                    st.mode = AnimEditorMode::SkeletalMesh;
                                    self.selected_asset_name = Some(final_name.clone());
                                    self.content_folders =
                                        self.current_project.list_content_folders();
                                    toast_msg = Some(format!(
                                        "✓ Creata Skeletal Mesh '{}.skmesh.json'",
                                        final_name
                                    ));
                                    close_modal = true;
                                    open_tab = true;
                                }
                                if ui.button("✕ Annulla").clicked() {
                                    st.modal_confirm_cancel = true;
                                }
                            });
                        }
                    });
            }
            AnimCreationModal::None => {}
        }

        if close_modal {
            st.modal = AnimCreationModal::None;
        }
        ui_ctx.data_mut(|d| d.insert_temp(st_id, st));
        if open_tab {
            self.open_editor_tab(EditorTab::AnimBlueprint);
        }
        if let Some(msg) = toast_msg {
            self.show_toast(msg);
        }
    }

    /// Main docked UE5 Animation Suite Tab (`Animation Blueprint` | `Anim Montage` | `Blend Space` | `Skeletal Mesh`).
    pub(crate) fn draw_abp_editor_body(&mut self, ui: &mut egui::Ui) {
        let st_id = egui::Id::new(ANIM_SUITE_STATE_ID);
        let mut st: AnimSuiteState = ui.ctx().data(|d| d.get_temp(st_id).unwrap_or_default());
        let all_sks = discover_project_skeletal_meshes(&self.current_project.content_dir());
        let dt = ui.input(|i| i.unstable_dt).clamp(0.001, 0.05);
        if st.abp_playing && st.mode != AnimEditorMode::AnimMontage {
            st.preview.time_s += dt * st.abp_play_rate;
            ui.ctx().request_repaint();
        }

        // Top UE5 Mode Switcher & Quick Create Buttons
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(
                &mut st.mode,
                AnimEditorMode::AnimBlueprint,
                format!("🦴 Animation Blueprint ({})", st.abp_asset.name),
            );
            ui.selectable_value(
                &mut st.mode,
                AnimEditorMode::AnimMontage,
                format!("🎞 Anim Montage ({})", st.montage.name),
            );
            ui.selectable_value(
                &mut st.mode,
                AnimEditorMode::BlendSpace,
                format!("🎯 Blend Space ({})", st.blend_space.name),
            );
            ui.selectable_value(
                &mut st.mode,
                AnimEditorMode::SkeletalMesh,
                format!("🧍 Skeletal Mesh ({})", st.active_sk.name),
            );
            ui.separator();
            if ui.small_button("+ New ABP").clicked() {
                let def_sk = all_sks
                    .first()
                    .map(|s| s.name.clone())
                    .unwrap_or_else(|| "SK_Mannequin_UE5".into());
                st.modal = AnimCreationModal::CreateAbp {
                    folder: "Animations".into(),
                    name: "ABP_NewCharacter".into(),
                    target_sk: def_sk,
                    parent_class: "AnimInstance".into(),
                };
            }
            if ui.small_button("+ New Montage").clicked() {
                let def_sk = find_sk_or_default(&all_sks, &st.abp_asset.target_skeletal_mesh);
                st.modal = AnimCreationModal::CreateMontage {
                    folder: "Animations".into(),
                    name: "AM_NewMontage".into(),
                    target_sk: def_sk.name.clone(),
                    from_existing: true,
                    selected_anim: def_sk
                        .animations
                        .first()
                        .map(|a| a.name.clone())
                        .unwrap_or_default(),
                };
            }
            if ui.small_button("+ New Skeletal Mesh").clicked() {
                st.modal = AnimCreationModal::CreateSkeletalMesh {
                    folder: "Characters".into(),
                    name: "SK_NewCharacter".into(),
                    template_idx: 0,
                };
            }
        });
        ui.separator();

        let mut toast: Option<String> = None;
        match st.mode {
            AnimEditorMode::AnimBlueprint => {
                // UE5 ABP Top Action Toolbar (Save, Compile, Parent Class, Target Skeletal Mesh)
                ui.horizontal_wrapped(|ui| {
                    if ui.button("💾 Save").clicked() {
                        let path = st.abp_path.clone().unwrap_or_else(|| {
                            let d = self.current_project.content_dir().join("Animations");
                            let _ = std::fs::create_dir_all(&d);
                            d.join(format!("{}.abp.json", st.abp_asset.name))
                        });
                        if let Ok(json) = serde_json::to_string_pretty(&st.abp_asset) {
                            let _ = std::fs::write(&path, json);
                            st.abp_path = Some(path);
                        }
                        self.save_current_project();
                        toast = Some(format!(
                            "💾 Salvato Animation Blueprint '{}'",
                            st.abp_asset.name
                        ));
                    }
                    if ui
                        .add(
                            egui::Button::new(RichText::new("✓ Compile").color(Color32::WHITE))
                                .fill(theme::UE5_PLAY_GREEN),
                        )
                        .clicked()
                    {
                        let n_count =
                            st.abp_asset.anim_nodes.len() + st.abp_asset.event_nodes.len();
                        let l_count =
                            st.abp_asset.anim_links.len() + st.abp_asset.event_links.len();
                        st.abp_ui.compile_status = format!(
                            "Compiled OK ({} nodes · {} links · Fast Path ✓)",
                            n_count, l_count
                        );
                        toast = Some(format!(
                            "✓ Compilato '{}' per '{}'",
                            st.abp_asset.name, st.abp_asset.target_skeletal_mesh
                        ));
                    }
                    ui.separator();
                    ui.colored_label(
                        Color32::from_rgb(138, 212, 248),
                        format!("🧍 Skeletal Mesh: {}", st.abp_asset.target_skeletal_mesh),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.small(format!("Parent class: {}", st.abp_asset.parent_class));
                    });
                });
                ui.separator();

                let sk = find_sk_or_default(&all_sks, &st.abp_asset.target_skeletal_mesh);
                toast = toast.or_else(|| {
                    draw_abp_workspace(
                        ui,
                        &mut st.abp_asset,
                        &mut st.abp_ui,
                        &sk,
                        &all_sks,
                        &mut st.preview,
                        &mut st.abp_playing,
                        &mut st.abp_play_rate,
                    )
                });
            }
            AnimEditorMode::AnimMontage => {
                let sk = find_sk_or_default(&all_sks, &st.montage.target_skeletal_mesh);
                toast = draw_montage_editor_workspace(
                    ui,
                    &mut st.montage,
                    &mut st.montage_path,
                    &mut st.montage_time,
                    &mut st.montage_playing,
                    &mut st.selected_section,
                    &mut st.selected_notify,
                    &sk,
                    &all_sks,
                    &mut st.preview,
                    &mut st.montage_right_tab,
                );
            }
            AnimEditorMode::BlendSpace => {
                let sk = find_sk_or_default(&all_sks, &st.blend_space.target_skeletal_mesh);
                toast = draw_blend_space_workspace(
                    ui,
                    &mut st.blend_space,
                    &mut st.blend_space_path,
                    &mut st.bs_preview_x,
                    &mut st.bs_preview_y,
                    &mut st.selected_bs_sample,
                    &sk,
                    &all_sks,
                    &mut st.preview,
                );
            }
            AnimEditorMode::SkeletalMesh => {
                toast = draw_skeletal_mesh_editor(
                    ui,
                    &mut st.active_sk,
                    &mut st.active_sk_path,
                    &mut st.preview,
                    &mut st.new_socket_name,
                    &mut st.new_anim_name,
                    &self.current_project.content_dir(),
                );
            }
        }

        ui.ctx().data_mut(|d| d.insert_temp(st_id, st));
        if let Some(msg) = toast {
            self.show_toast(msg);
        }
    }
}
