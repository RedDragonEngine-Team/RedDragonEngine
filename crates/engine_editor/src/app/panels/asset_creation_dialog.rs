//! Unified UE5-Style Asset Creation Naming Dialog with Clear Cancel Confirmation (`asset_creation_dialog.rs`).
//! Whenever the user creates ANY asset (Blueprint Library/Interface/Struct/Enum, Material, Widget,
//! MetaSound/Audio asset, Niagara System, Blend Space, Data Asset, etc.) from the Content Browser:
//! 1. Opens a focused naming prompt showing the asset type, badge, and destination `Content/<folder>`.
//! 2. Confirming creates the real asset with the chosen name and immediately selects & displays it in the Content Browser.
//! 3. Clicking Cancel (or pressing Esc) displays a clear confirmation prompt asking whether to abort creation.

use crate::app::editor_tabs::EditorTab;
use crate::{theme, EditorApp};
use egui::{Color32, RichText, Rounding, Stroke};
use engine_core::material::{Material, PhysicalSurfaceType};
use engine_scripting::{BlueprintGraph, BlueprintVariable, PinType};
use engine_ui::UiTree;
use serde_json::json;
use std::io::{self, Write};
use std::path::Path;

#[derive(Debug, Clone)]
pub enum PendingAssetKind {
    BlendSpace,
    BlueprintFunctionLibrary,
    BlueprintInterface,
    Structure,
    Enumeration,
    Material,
    MaterialInstance,
    WidgetBlueprint,
    NiagaraSystem,
    MetaSoundSource,
    MetaSoundPatch,
    SoundCue,
    SoundAttenuation,
    SoundMix,
    SoundSubmix,
    InputAction,
    InputMappingContext,
    DataAsset { prefix: String },
}

#[derive(Debug, Clone)]
pub struct PendingAssetCreation {
    pub kind: PendingAssetKind,
    pub kind_label: String,
    pub badge: String,
    pub accent: Color32,
    pub folder: String,
    pub name: String,
    pub confirm_cancel: bool,
}

const PENDING_ASSET_ID: &str = "ue5_pending_asset_creation_dialog";

fn sanitize_asset_name(raw: &str, fallback: &str) -> String {
    let clean: String = raw
        .trim()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if clean.is_empty() {
        fallback.to_string()
    } else {
        clean
    }
}

fn create_input_asset_file<'a>(
    content_dir: &Path,
    destination: &Path,
    name: &str,
    extension: &str,
    mut registered_names: impl Iterator<Item = &'a str>,
    asset: &impl serde::Serialize,
) -> io::Result<()> {
    let folded_name = name.to_uppercase();
    if registered_names.any(|existing| existing.to_uppercase() == folded_name) {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "Nome già presente nel registro input",
        ));
    }

    let filename = format!("{name}.{extension}.json");
    let folded_filename = filename.to_uppercase();
    let mut pending = vec![content_dir.to_path_buf()];
    while let Some(folder) = pending.pop() {
        for entry in std::fs::read_dir(folder)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            if kind.is_dir() {
                pending.push(entry.path());
            } else if entry.file_name().to_string_lossy().to_uppercase() == folded_filename {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    format!("Esiste già {}", entry.path().display()),
                ));
            }
        }
    }

    let payload = serde_json::to_vec_pretty(asset).map_err(io::Error::other)?;
    let path = destination.join(filename);
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)?;
    if let Err(error) = file.write_all(&payload) {
        drop(file);
        let _ = std::fs::remove_file(path);
        return Err(error);
    }
    Ok(())
}

impl EditorApp {
    /// Queues a unified naming + cancel-confirmation dialog for creating any Content Browser asset.
    pub(crate) fn open_create_asset_dialog(
        &self,
        ui_ctx: &egui::Context,
        kind: PendingAssetKind,
        kind_label: &str,
        badge: &str,
        accent: Color32,
        default_folder: &str,
        suggested_name: String,
    ) {
        let folder = if self.selected_folder == "All Content" {
            default_folder.to_string()
        } else {
            self.selected_folder.clone()
        };
        let pending = PendingAssetCreation {
            kind,
            kind_label: kind_label.into(),
            badge: badge.into(),
            accent,
            folder,
            name: suggested_name,
            confirm_cancel: false,
        };
        ui_ctx.data_mut(|d| d.insert_temp(egui::Id::new(PENDING_ASSET_ID), Some(pending)));
    }

    /// Renders the unified Asset Creation Naming & Cancel Confirmation Dialog (called once per frame).
    pub(crate) fn draw_pending_asset_creation_dialog(&mut self, ui_ctx: &egui::Context) {
        let id = egui::Id::new(PENDING_ASSET_ID);
        let Some(mut pending) = ui_ctx
            .data(|d| d.get_temp::<Option<PendingAssetCreation>>(id))
            .flatten()
        else {
            return;
        };

        let mut confirm_create = false;
        let mut abort_now = false;

        egui::Window::new(format!(
            "✨ Crea {} ({})",
            pending.kind_label, pending.badge
        ))
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .default_width(430.0)
        .show(ui_ctx, |ui| {
            ui.horizontal(|ui| {
                egui::Frame::none()
                    .fill(pending.accent)
                    .rounding(Rounding::same(3.0))
                    .inner_margin(egui::Margin::symmetric(6.0, 2.0))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(&pending.badge)
                                .strong()
                                .color(Color32::WHITE)
                                .size(11.0),
                        );
                    });
                ui.strong(&pending.kind_label);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.small(format!("📁 Content/{}", pending.folder));
                });
            });
            ui.separator();

            if pending.confirm_cancel {
                egui::Frame::none()
                    .fill(Color32::from_rgb(56, 32, 32))
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(220, 92, 92)))
                    .rounding(Rounding::same(4.0))
                    .inner_margin(egui::Margin::same(10.0))
                    .show(ui, |ui| {
                        ui.colored_label(
                            Color32::from_rgb(245, 196, 112),
                            format!(
                                "⚠ Vuoi annullare la creazione di {} ('{}')?",
                                pending.kind_label, pending.name
                            ),
                        );
                        ui.small(format!(
                            "Nessun file verrà creato in Content/{}.",
                            pending.folder
                        ));
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if ui
                                .add(
                                    egui::Button::new("✓ Sì, annulla creazione")
                                        .fill(Color32::from_rgb(178, 52, 52)),
                                )
                                .clicked()
                            {
                                abort_now = true;
                            }
                            if ui.button("← No, continua creazione").clicked() {
                                pending.confirm_cancel = false;
                            }
                        });
                    });
            } else {
                ui.small("Scegli il nome con cui apparirà nel Content Browser:");
                let te = ui.add(
                    egui::TextEdit::singleline(&mut pending.name)
                        .desired_width(400.0)
                        .hint_text("Nome asset..."),
                );
                te.request_focus();
                if te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    confirm_create = true;
                }
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    pending.confirm_cancel = true;
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Button::new(format!("✓ Crea {}", pending.kind_label))
                                .fill(theme::UE5_ACCENT),
                        )
                        .clicked()
                    {
                        confirm_create = true;
                    }
                    if ui.button("✕ Annulla").clicked() {
                        pending.confirm_cancel = true;
                    }
                });
            }
        });

        if abort_now {
            let lbl = pending.kind_label.clone();
            ui_ctx.data_mut(|d| d.insert_temp::<Option<PendingAssetCreation>>(id, None));
            self.show_toast(format!("✕ Creazione {} annullata", lbl));
        } else if confirm_create {
            ui_ctx.data_mut(|d| d.insert_temp::<Option<PendingAssetCreation>>(id, None));
            self.finalize_pending_asset_creation(ui_ctx, pending);
        } else {
            ui_ctx.data_mut(|d| d.insert_temp(id, Some(pending)));
        }
    }

    fn finalize_pending_asset_creation(
        &mut self,
        ui_ctx: &egui::Context,
        pending: PendingAssetCreation,
    ) {
        let name = sanitize_asset_name(&pending.name, "NewAsset");
        let folder = pending.folder.clone();
        let content_dir = self.current_project.content_dir();
        let dir = content_dir.join(&folder);
        let _ = std::fs::create_dir_all(&dir);

        match pending.kind {
            PendingAssetKind::BlendSpace => {
                let path = dir.join(format!("{}.blendspace.json", name));
                let bs = crate::app::panels::animation::blend_space_editor::BlendSpaceAsset {
                    name: name.clone(),
                    ..Default::default()
                };
                if let Ok(json) = serde_json::to_string_pretty(&bs) {
                    let _ = std::fs::write(&path, json);
                }
                let st_id = egui::Id::new(crate::app::panels::animation::ANIM_SUITE_STATE_ID);
                let mut st: crate::app::panels::animation::AnimSuiteState =
                    ui_ctx.data(|d| d.get_temp(st_id).unwrap_or_default());
                st.mode = crate::app::panels::animation::AnimEditorMode::BlendSpace;
                st.blend_space = bs;
                st.blend_space_path = Some(path);
                st.selected_bs_sample = Some(0);
                ui_ctx.data_mut(|d| d.insert_temp(st_id, st));
                self.open_editor_tab(EditorTab::AnimBlueprint);
            }
            PendingAssetKind::BlueprintFunctionLibrary => {
                let mut g = BlueprintGraph::new(&name);
                g.parent_class = "BlueprintFunctionLibrary".into();
                g.add_function("UtilityFunction");
                g.compile();
                self.blueprints.write().insert(g);
                self.active_blueprint_name = name.clone();
                self.open_editor_tab(EditorTab::Blueprint(name.clone()));
            }
            PendingAssetKind::BlueprintInterface => {
                let mut g = BlueprintGraph::new(&name);
                g.parent_class = "Interface".into();
                g.add_function("NewFunction_0");
                g.compile();
                self.ctx.classes.write().register_interface(
                    engine_core::actor_class::BlueprintInterfaceDef {
                        name: name.clone(),
                        description: format!("Blueprint Interface {}", name),
                        methods: vec![engine_core::actor_class::InterfaceMethodDef::new(
                            "NewFunction_0",
                            "Funzione interfaccia BPI",
                        )],
                    },
                );
                self.blueprints.write().insert(g);
                self.active_blueprint_name = name.clone();
                self.open_editor_tab(EditorTab::Blueprint(name.clone()));
            }
            PendingAssetKind::Structure => {
                let mut g = BlueprintGraph::new(&name);
                g.parent_class = "UserDefinedStruct".into();
                let mut v = BlueprintVariable::new("DisplayName", PinType::String);
                v.default_value = json!("Item");
                v.category = "Struct Fields".into();
                g.add_variable(v);
                g.compile();
                self.blueprints.write().insert(g);
                self.active_blueprint_name = name.clone();
                self.open_editor_tab(EditorTab::Blueprint(name.clone()));
            }
            PendingAssetKind::Enumeration => {
                let mut g = BlueprintGraph::new(&name);
                g.parent_class = "UserDefinedEnum".into();
                for (i, state) in ["None", "Idle", "Active"].iter().enumerate() {
                    let mut v = BlueprintVariable::new(*state, PinType::Int);
                    v.default_value = json!(i);
                    v.category = "Enum Values".into();
                    g.add_variable(v);
                }
                g.compile();
                self.blueprints.write().insert(g);
                self.active_blueprint_name = name.clone();
                self.open_editor_tab(EditorTab::Blueprint(name.clone()));
            }
            PendingAssetKind::Material | PendingAssetKind::MaterialInstance => {
                let is_inst = matches!(pending.kind, PendingAssetKind::MaterialInstance);
                let m = Material::preset(
                    &name,
                    if is_inst {
                        PhysicalSurfaceType::Metal
                    } else {
                        PhysicalSurfaceType::Plastic
                    },
                );
                self.ctx.materials.write().insert(m.clone());
                if let Ok(json) = serde_json::to_string_pretty(&m) {
                    let _ = std::fs::write(dir.join(format!("{}.json", name)), json);
                }
                self.show_material_editor = true;
                self.open_editor_tab(EditorTab::MaterialEditor);
            }
            PendingAssetKind::WidgetBlueprint => {
                let mut tree = UiTree::new();
                tree.create_default_hud();
                self.ui_widgets.insert(name.clone(), tree);
                self.widget_graphs
                    .insert(name.clone(), Self::make_default_widget_graph(&name));
                self.active_widget_name = name.clone();
                self.open_editor_tab(EditorTab::WidgetBlueprint(name.clone()));
            }
            PendingAssetKind::NiagaraSystem => {
                self.active_niagara_system = name.clone();
                let payload = json!({ "name": name, "type": "NiagaraSystem", "emitters": 1 });
                let _ = std::fs::write(
                    dir.join(format!("{}.niagara.json", name)),
                    serde_json::to_string_pretty(&payload).unwrap_or_default(),
                );
                self.open_editor_tab(EditorTab::NiagaraVfx);
            }
            PendingAssetKind::MetaSoundSource => {
                let mut patch =
                    engine_audio::MetaSoundPatch::new(&name, engine_audio::AudioBus::Sfx, 2.5);
                let first_sample = self
                    .audio_samples
                    .keys()
                    .next()
                    .cloned()
                    .unwrap_or_else(|| "default".into());
                let wp = patch.add_node(
                    format!("Wave: {}", first_sample),
                    [40.0, 80.0],
                    engine_audio::DspNodeKind::WavePlayer {
                        sample_name: first_sample,
                        pitch_ratio: 1.0,
                        looping: false,
                        gain: 0.9,
                    },
                );
                let mix = patch.add_node(
                    "Audio Mixer",
                    [280.0, 80.0],
                    engine_audio::DspNodeKind::AudioMixer {
                        gain_a: 1.0,
                        gain_b: 0.5,
                        gain_c: 0.5,
                        gain_d: 0.5,
                    },
                );
                let out = patch.add_node(
                    "Stereo Output",
                    [520.0, 80.0],
                    engine_audio::DspNodeKind::AudioOutput { master_gain: 0.9 },
                );
                patch.connect(wp, "out", mix, "in_a");
                patch.connect(mix, "out", out, "in");
                if let Ok(json) = serde_json::to_string_pretty(&patch) {
                    let _ = std::fs::write(dir.join(format!("{}.metasound.json", name)), json);
                }
                self.metasound_state.graph.patches.push(patch);
                self.metasound_state.graph.active_idx =
                    self.metasound_state.graph.patches.len() - 1;
                self.metasound_state.active_tab = crate::metasound::MetaSoundTab::DspGraph;
                self.open_editor_tab(EditorTab::MetaSound);
            }
            PendingAssetKind::MetaSoundPatch => {
                let mut patch =
                    engine_audio::MetaSoundPatch::new(&name, engine_audio::AudioBus::Sfx, 2.0);
                let lpf = patch.add_node(
                    "4-Pole Ladder LP",
                    [60.0, 80.0],
                    engine_audio::DspNodeKind::LadderLowPass {
                        cutoff_hz: 2400.0,
                        resonance: 0.8,
                        drive: 1.2,
                    },
                );
                let rev = patch.add_node(
                    "Schroeder Reverb",
                    [300.0, 80.0],
                    engine_audio::DspNodeKind::SchroederReverb {
                        room_size: 0.65,
                        damping: 0.4,
                        wet: 0.35,
                    },
                );
                let out = patch.add_node(
                    "Stereo Output",
                    [540.0, 80.0],
                    engine_audio::DspNodeKind::AudioOutput { master_gain: 0.9 },
                );
                patch.connect(lpf, "out", rev, "in");
                patch.connect(rev, "out", out, "in");
                if let Ok(json) = serde_json::to_string_pretty(&patch) {
                    let _ = std::fs::write(dir.join(format!("{}.mspatch.json", name)), json);
                }
                self.metasound_state.graph.patches.push(patch);
                self.metasound_state.graph.active_idx =
                    self.metasound_state.graph.patches.len() - 1;
                self.metasound_state.active_tab = crate::metasound::MetaSoundTab::DspGraph;
                self.open_editor_tab(EditorTab::MetaSound);
            }
            PendingAssetKind::SoundCue => {
                let payload = json!({ "name": name, "type": "SoundCue", "volume": 1.0, "pitch_min": 0.92, "pitch_max": 1.08, "variations": [] });
                let _ = std::fs::write(
                    dir.join(format!("{}.soundcue.json", name)),
                    serde_json::to_string_pretty(&payload).unwrap_or_default(),
                );
                self.metasound_state.active_tab = crate::metasound::MetaSoundTab::Middleware;
                self.open_editor_tab(EditorTab::MetaSound);
            }
            PendingAssetKind::SoundAttenuation => {
                let asset = crate::metasound::sound_wave_editor::SoundAttenuationAsset {
                    name: name.clone(),
                    ..Default::default()
                };
                let path = dir.join(format!("{}.attenuation.json", name));
                if let Ok(json) = serde_json::to_string_pretty(&asset) {
                    let _ = std::fs::write(&path, json);
                }
                self.metasound_state.attenuation.asset = asset;
                self.metasound_state.attenuation.file_path = Some(path);
                self.metasound_state.active_tab = crate::metasound::MetaSoundTab::Attenuation;
                self.open_editor_tab(EditorTab::MetaSound);
            }
            PendingAssetKind::SoundMix => {
                let payload = json!({ "name": name, "type": "SoundMix", "fade_in_s": 0.5, "fade_out_s": 0.5, "bus_overrides": { "Music": 0.5, "Sfx": 1.0 } });
                let _ = std::fs::write(
                    dir.join(format!("{}.soundmix.json", name)),
                    serde_json::to_string_pretty(&payload).unwrap_or_default(),
                );
                self.metasound_state.active_tab = crate::metasound::MetaSoundTab::Middleware;
                self.open_editor_tab(EditorTab::MetaSound);
            }
            PendingAssetKind::SoundSubmix => {
                let payload = json!({ "name": name, "type": "SoundSubmix", "gain": 1.0, "eq_low_db": 0.0, "eq_mid_db": 0.0, "eq_high_db": 0.0 });
                let _ = std::fs::write(
                    dir.join(format!("{}.submix.json", name)),
                    serde_json::to_string_pretty(&payload).unwrap_or_default(),
                );
                self.metasound_state.active_tab = crate::metasound::MetaSoundTab::Middleware;
                self.open_editor_tab(EditorTab::MetaSound);
            }
            PendingAssetKind::InputAction => {
                let mut ia = engine_core::enhanced_input::InputAction::new(
                    name.clone(),
                    engine_core::enhanced_input::InputValueType::Bool,
                );
                ia.description = format!("Enhanced Input Action ({})", name);
                let created = {
                    let mut input = self.ctx.enhanced_input.write();
                    create_input_asset_file(
                        &content_dir,
                        &dir,
                        &name,
                        "ia",
                        input.actions.keys().map(String::as_str),
                        &ia,
                    )
                    .map(|()| input.register_action(ia))
                };
                if let Err(error) = created {
                    self.show_toast(format!("Impossibile creare Input Action '{name}': {error}"));
                    return;
                }
                self.open_editor_tab(EditorTab::InputActionEditor(name.clone()));
            }
            PendingAssetKind::InputMappingContext => {
                let mut imc = engine_core::enhanced_input::InputMappingContext::new(name.clone());
                imc.description = format!("Enhanced Input Mapping Context ({})", name);
                let created = {
                    let mut input = self.ctx.enhanced_input.write();
                    create_input_asset_file(
                        &content_dir,
                        &dir,
                        &name,
                        "imc",
                        input.contexts.keys().map(String::as_str),
                        &imc,
                    )
                    .map(|()| input.register_context(imc))
                };
                if let Err(error) = created {
                    self.show_toast(format!(
                        "Impossibile creare Input Mapping Context '{name}': {error}"
                    ));
                    return;
                }
                self.open_editor_tab(EditorTab::InputMappingContextEditor(name.clone()));
            }
            PendingAssetKind::DataAsset { prefix } => {
                let payload = json!({ "name": name, "type": prefix, "created_in": folder });
                let _ = std::fs::write(
                    dir.join(format!("{}.json", name)),
                    serde_json::to_string_pretty(&payload).unwrap_or_default(),
                );
            }
        }

        self.selected_asset_name = Some(name.clone());
        self.content_folders = self.current_project.list_content_folders();
        self.show_toast(format!(
            "✓ Creato {} '{}' in Content/{}",
            pending.kind_label, name, folder
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_asset_creation_rejects_case_insensitive_collisions_per_kind() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root =
            std::env::temp_dir().join(format!("red-dragon-input-{}-{nonce}", std::process::id()));
        let old_folder = root.join("Old");
        let destination = root.join("Input");
        std::fs::create_dir_all(&old_folder).unwrap();
        std::fs::create_dir(&destination).unwrap();
        let old_action = old_folder.join("IA_Jump.ia.json");
        std::fs::write(&old_action, "original action").unwrap();
        let payload = json!({"name": "ia_jump"});

        let collision = create_input_asset_file(
            &root,
            &destination,
            "ia_jump",
            "ia",
            std::iter::empty(),
            &payload,
        );
        assert_eq!(collision.unwrap_err().kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(
            std::fs::read_to_string(&old_action).unwrap(),
            "original action"
        );
        assert!(!destination.join("ia_jump.ia.json").exists());

        let collision = create_input_asset_file(
            &root,
            &destination,
            "ia_stop",
            "ia",
            ["IA_Stop"].into_iter(),
            &payload,
        );
        assert_eq!(collision.unwrap_err().kind(), io::ErrorKind::AlreadyExists);
        assert!(!destination.join("ia_stop.ia.json").exists());

        create_input_asset_file(
            &root,
            &destination,
            "ia_jump",
            "imc",
            std::iter::empty(),
            &payload,
        )
        .unwrap();
        let mapping = destination.join("ia_jump.imc.json");
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&std::fs::read(&mapping).unwrap()).unwrap(),
            payload
        );

        std::fs::remove_file(mapping).unwrap();
        std::fs::remove_file(old_action).unwrap();
        std::fs::remove_dir(destination).unwrap();
        std::fs::remove_dir(old_folder).unwrap();
        std::fs::remove_dir(root).unwrap();
    }
}
