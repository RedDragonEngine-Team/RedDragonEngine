//! Unreal Engine 5-Style Asset Import Suite & Native Windows File Dialog.
//!
//! Supports batch importing:
//! - 3D Models: `.glb`, `.gltf`, `.fbx` (ASCII + auto-converted Binary via Blender), `.obj`, `.stl`
//! - PBR Textures: `.png`, `.jpg`, `.jpeg`, `.tga`, `.bmp`, `.hdr`, `.webp`
//! - Audio: `.wav`, `.ogg`, `.mp3`, `.flac`
//! - Geo / point data: `.geojson`, `.xyz` (text rows with XYZ or comma-separated values). LAS/LAZ are recognized but not parsed.

use crate::theme;
use egui::{Color32, Rounding};
use engine_assets::{classify_asset_path, ImportOptions, ImportedAssetKind};
use std::path::PathBuf;

pub struct ImportDialogState {
    pub open: bool,
    pub queued_files: Vec<PathBuf>,
    pub manual_path: String,
    pub target_folder: String,
    pub options: ImportOptions,
    pub geo_crs: engine_world::geo_lidar::GeoCoordinateReferenceSystem,
    pub history: Vec<String>,
}

impl Default for ImportDialogState {
    fn default() -> Self {
        Self {
            open: false,
            queued_files: Vec::new(),
            manual_path: String::new(),
            target_folder: "Meshes".into(),
            options: ImportOptions::default(),
            geo_crs: engine_world::geo_lidar::GeoCoordinateReferenceSystem::Wgs84Epsg4326,
            history: Vec::new(),
        }
    }
}

impl ImportDialogState {
    pub fn queue_path(&mut self, path: PathBuf) {
        if !self.queued_files.contains(&path) {
            // Auto-pick sensible target folder based on asset kind
            match classify_asset_path(&path) {
                ImportedAssetKind::Model3D => self.target_folder = "Meshes".into(),
                ImportedAssetKind::TexturePbr => self.target_folder = "Textures".into(),
                ImportedAssetKind::Audio => self.target_folder = "Audio".into(),
                ImportedAssetKind::GeoLidar => self.target_folder = "Levels".into(),
                ImportedAssetKind::Unknown => {}
            }
            self.queued_files.push(path);
        }
        self.open = true;
    }
}

/// Opens a native Windows Explorer multi-file picker dialog (zero external crate dependencies).
pub fn open_windows_file_picker() -> Vec<PathBuf> {
    let ps = concat!(
        "Add-Type -AssemblyName System.Windows.Forms; ",
        "$d = New-Object System.Windows.Forms.OpenFileDialog; ",
        "$d.Title = 'Import Assets into Engine'; ",
        "$d.Multiselect = $true; ",
        "$d.Filter = 'All Engine Assets|*.glb;*.gltf;*.fbx;*.obj;*.stl;*.png;*.jpg;*.jpeg;*.tga;*.bmp;*.hdr;*.wav;*.ogg;*.mp3;*.geojson;*.xyz",
        "|3D Models (*.glb, *.gltf, *.fbx, *.obj, *.stl)|*.glb;*.gltf;*.fbx;*.obj;*.stl",
        "|Textures (*.png, *.jpg, *.tga, *.bmp, *.hdr)|*.png;*.jpg;*.jpeg;*.tga;*.bmp;*.hdr",
        "|Audio (*.wav, *.ogg, *.mp3)|*.wav;*.ogg;*.mp3",
        "|Geo & LiDAR (*.geojson, *.xyz, *.las, *.laz)|*.geojson;*.xyz;*.las;*.laz",
        "|All Files (*.*)|*.*'; ",
        "if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) { ",
        "foreach ($f in $d.FileNames) { [Console]::WriteLine($f) } }"
    );
    let Ok(out) = std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-STA",
            "-WindowStyle",
            "Hidden",
            "-Command",
            ps,
        ])
        .output()
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.exists())
        .collect()
}

/// Action returned when the user clicks "Import All" in the UE5 Asset Import Modal.
pub struct ImportExecuteRequest {
    pub files: Vec<PathBuf>,
    pub target_folder: String,
    pub options: ImportOptions,
    pub geo_crs: engine_world::geo_lidar::GeoCoordinateReferenceSystem,
}

fn kind_badge(kind: ImportedAssetKind) -> (&'static str, Color32) {
    match kind {
        ImportedAssetKind::Model3D => ("3D MODEL", theme::UE5_ASSET_MESH),
        ImportedAssetKind::TexturePbr => ("TEXTURE", Color32::from_rgb(225, 118, 92)),
        ImportedAssetKind::Audio => ("AUDIO", Color32::from_rgb(180, 110, 235)),
        ImportedAssetKind::GeoLidar => ("GEO/LIDAR", theme::UE5_PLAY_GREEN),
        ImportedAssetKind::Unknown => ("FILE", Color32::from_rgb(160, 165, 175)),
    }
}

pub fn draw_import_dialog(
    ui_ctx: &egui::Context,
    state: &mut ImportDialogState,
    content_folders: &[String],
) -> Option<ImportExecuteRequest> {
    let (t, frame) =
        crate::ue5_panels::animate_window_open(ui_ctx, "asset_import_dialog", state.open);
    if !state.open {
        return None;
    }

    let mut exec_req: Option<ImportExecuteRequest> = None;
    let mut open_flag = state.open;
    let mut close_clicked = false;
    let slide_y = (1.0 - t) * 16.0;

    egui::Window::new("Import Assets (UE5 Asset Pipeline)")
        .frame(frame)
        .open(&mut open_flag)
        .default_size([620.0, 470.0])
        .min_size([500.0, 380.0])
        .collapsible(false)
        .resizable(true)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, slide_y])
        .show(ui_ctx, |ui| {
            ui.multiply_opacity(t);

            // Top Header + Native Windows Picker Button
            ui.horizontal(|ui| {
                ui.colored_label(
                    theme::UE5_ACCENT,
                    egui::RichText::new("◆ UE5 ASSET IMPORT SUITE").strong().size(14.5),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(egui::Button::new("📂 Sfoglia File Windows...").fill(theme::UE5_ACCENT))
                        .clicked()
                    {
                        for p in open_windows_file_picker() {
                            state.queue_path(p);
                        }
                    }
                });
            });
            ui.small("Formati supportati: .glb, .gltf, .fbx (auto-Blender), .obj, .stl, .png/.jpg/.hdr, .wav/.ogg/.mp3, .geojson, .xyz, .las e .laz.");
            ui.separator();

            // Manual Path Add Bar
            ui.horizontal(|ui| {
                ui.small("Percorso:");
                let resp = ui.add_sized(
                    [ui.available_width() - 88.0, 22.0],
                    egui::TextEdit::singleline(&mut state.manual_path)
                        .hint_text(r"Incolla percorso file (es. C:\Users\...\Model.fbx) o trascina sulla finestra..."),
                );
                if (ui.button("+ Aggiungi").clicked()
                    || (resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))))
                    && !state.manual_path.trim().is_empty()
                {
                    let cleaned = state.manual_path.trim().trim_matches('"');
                    let p = PathBuf::from(cleaned);
                    if p.exists() {
                        state.queue_path(p);
                        state.manual_path.clear();
                    }
                }
            });

            ui.add_space(6.0);

            // Queued Files Box
            ui.horizontal(|ui| {
                ui.strong(format!("File in Coda ({})", state.queued_files.len()));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if !state.queued_files.is_empty() && ui.small_button("Svuota Coda").clicked() {
                        state.queued_files.clear();
                    }
                    ui.small("Destinazione Content/:");
                    egui::ComboBox::from_id_salt("import_target_folder_combo")
                        .selected_text(&state.target_folder)
                        .width(120.0)
                        .show_ui(ui, |ui| {
                            for f in content_folders {
                                ui.selectable_value(&mut state.target_folder, f.clone(), f);
                            }
                            for def in ["Meshes", "Textures", "Audio", "Materials", "Levels"] {
                                if !content_folders.iter().any(|x| x == def) {
                                    ui.selectable_value(&mut state.target_folder, def.to_string(), def);
                                }
                            }
                        });
                });
            });

            egui::Frame::none()
                .fill(theme::UE5_BG_DARKEST)
                .inner_margin(6.0)
                .rounding(Rounding::same(4.0))
                .show(ui, |ui| {
                    egui::ScrollArea::vertical().id_salt("import_queue_scroll").max_height(115.0).show(ui, |ui| {
                        if state.queued_files.is_empty() {
                            ui.centered_and_justified(|ui| {
                                ui.small("Nessun file in coda. Clicca 'Sfoglia File Windows...' o trascina file sull'editor.");
                            });
                        } else {
                            let mut remove_idx = None;
                            for (i, p) in state.queued_files.iter().enumerate() {
                                let kind = classify_asset_path(p);
                                let (badge, bcol) = kind_badge(kind);
                                let fname = p.file_name().and_then(|s| s.to_str()).unwrap_or("file");
                                let sz_kb = std::fs::metadata(p).map(|m| m.len() / 1024).unwrap_or(0);
                                ui.horizontal(|ui| {
                                    ui.colored_label(bcol, format!("[{}]", badge));
                                    ui.label(fname);
                                    ui.small(format!("({} KB)", sz_kb));
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if ui.small_button("✕").clicked() {
                                            remove_idx = Some(i);
                                        }
                                    });
                                });
                            }
                            if let Some(ri) = remove_idx {
                                state.queued_files.remove(ri);
                            }
                        }
                    });
                });

            ui.add_space(6.0);

            // UE5 Import Options
            if state.queued_files.iter().any(|path| {
                path.extension()
                    .and_then(|extension| extension.to_str())
                    .is_some_and(|extension| {
                        ["geojson", "las", "laz"]
                            .iter()
                            .any(|supported| extension.eq_ignore_ascii_case(supported))
                    })
            }) {
                ui.horizontal(|ui| {
                    ui.label("CRS GeoJSON/LiDAR:");
                    egui::ComboBox::from_id_salt("import_geojson_crs")
                        .selected_text(state.geo_crs.label())
                        .show_ui(ui, |ui| {
                            for crs in [
                                engine_world::geo_lidar::GeoCoordinateReferenceSystem::Wgs84Epsg4326,
                                engine_world::geo_lidar::GeoCoordinateReferenceSystem::Etrs89Utm33nEpsg25833,
                            ] {
                                ui.selectable_value(&mut state.geo_crs, crs, crs.label());
                            }
                        });
                    ui.small("Coordinate [X,Y] dell'origine devono usare il CRS selezionato.");
                });
            }

            egui::CollapsingHeader::new("Opzioni Importazione (3D / PBR / Fisica)")
                .default_open(true)
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.small("Scala:");
                        ui.add(egui::DragValue::new(&mut state.options.uniform_scale).speed(0.01).range(0.001..=100.0));
                        if ui.small_button("1x").clicked() { state.options.uniform_scale = 1.0; }
                        if ui.small_button("0.01x (cm→m)").clicked() { state.options.uniform_scale = 0.01; }
                        if ui.small_button("0.1x").clicked() { state.options.uniform_scale = 0.1; }
                        ui.separator();
                        ui.small("Rot°:");
                        ui.add(egui::DragValue::new(&mut state.options.rotation_deg[0]).speed(1.0).prefix("X:"));
                        ui.add(egui::DragValue::new(&mut state.options.rotation_deg[1]).speed(1.0).prefix("Y:"));
                        ui.add(egui::DragValue::new(&mut state.options.rotation_deg[2]).speed(1.0).prefix("Z:"));
                        if ui.small_button("Z-Up→Y-Up").clicked() { state.options.rotation_deg = [-90.0, 0.0, 0.0]; }
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.checkbox(&mut state.options.combine_as_single_actor, "Unifica come Singolo Attore");
                        ui.checkbox(&mut state.options.generate_collider, "Genera Collider Rapier3D");
                        ui.checkbox(&mut state.options.recalculate_normals, "Ricalcola Normali");
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.checkbox(&mut state.options.auto_convert_binary_fbx, "Auto-Converti FBX Binari (Blender)");
                        ui.checkbox(&mut state.options.copy_to_project_content, "Copia in Content/");
                        ui.checkbox(&mut state.options.spawn_in_level, "Spawna subito in Scena");
                        ui.checkbox(&mut state.options.create_material_for_texture, "Crea Materiale per Texture");
                    });
                });

            if !state.history.is_empty() {
                ui.add_space(4.0);
                egui::CollapsingHeader::new(format!("Storico Import ({})", state.history.len()))
                    .default_open(false)
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical().id_salt("import_hist_scroll").max_height(65.0).show(ui, |ui| {
                            for h in state.history.iter().rev().take(12) {
                                ui.small(h);
                            }
                        });
                    });
            }

            ui.separator();
            ui.horizontal(|ui| {
                let can_import = !state.queued_files.is_empty();
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add_enabled(
                            can_import,
                            egui::Button::new(
                                egui::RichText::new(format!("Import All ({})", state.queued_files.len()))
                                    .color(Color32::WHITE)
                                    .strong(),
                            )
                            .fill(theme::UE5_ADD_GREEN),
                        )
                        .clicked()
                    {
                        exec_req = Some(ImportExecuteRequest {
                            files: std::mem::take(&mut state.queued_files),
                            target_folder: state.target_folder.clone(),
                            options: state.options.clone(),
                            geo_crs: state.geo_crs,
                        });
                    }
                    if ui.button("Chiudi").clicked() {
                        close_clicked = true;
                    }
                });
            });
        });

    state.open = open_flag && !close_clicked;
    exec_req
}
