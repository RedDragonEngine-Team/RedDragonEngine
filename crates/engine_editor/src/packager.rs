//! Standalone Windows Game Packager & Compiler Pipeline.
//! Exports a complete, self-contained game folder containing:
//! - `<GameName>.exe` (compiled Vulkan 1.3 `engine_runtime` executable)
//! - `game.config.json` (title, version, resolution, fullscreen, VSync, cursor lock, FPS badge)
//! - `game.scene.json` (World + Entities)
//! - `game.materials.json` (Custom PBR Materials & Material Instances)
//! - `game.blueprints.json` (Compiled Blueprints)
//! - `game.ui.json` (Active UMG HUD)
//! - `assets/` (Runtime character rigs, textures, audio, and models)

use engine_core::material::Material;
use engine_core::mesh::MeshData;
use engine_core::settings::{EngineSettings, GameplayCameraMode};
use engine_core::world::World;
use engine_core::EngineContext;
use engine_scripting::{BlueprintGraph, BlueprintLibrary};
use engine_ui::UiTree;
use parking_lot::Mutex;
use serde::Serialize;
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuildProfile {
    Release,
    Debug,
}

impl BuildProfile {
    pub fn label(self) -> &'static str {
        match self {
            Self::Release => "Release (Ottimizzato — Consigliato)",
            Self::Debug => "Debug (Compilazione veloce)",
        }
    }

    pub fn target_subdir(self) -> &'static str {
        match self {
            Self::Release => "release",
            Self::Debug => "debug",
        }
    }
}

/// User-configurable Game Export & Packaging Settings.
#[derive(Debug, Clone)]
pub struct ExportSettings {
    pub game_name: String,
    pub version: String,
    pub output_parent_dir: String,
    pub build_profile: BuildProfile,
    pub compile_runtime_exe: bool,
    pub window_width: u32,
    pub window_height: u32,
    pub fullscreen: bool,
    pub vsync: bool,
    pub lock_cursor: bool,
    pub show_fps_overlay: bool,
    pub include_blueprints: bool,
    pub include_all_assets: bool,
    pub open_folder_after_export: bool,
}

impl Default for ExportSettings {
    fn default() -> Self {
        let default_dir = resolve_workspace_root()
            .join("Exports")
            .to_string_lossy()
            .to_string();
        Self {
            game_name: "RedDragonGame".to_string(),
            version: "1.0.0".to_string(),
            output_parent_dir: default_dir,
            build_profile: BuildProfile::Release,
            compile_runtime_exe: true,
            window_width: 1920,
            window_height: 1080,
            fullscreen: false,
            vsync: true,
            lock_cursor: true,
            show_fps_overlay: false,
            include_blueprints: true,
            include_all_assets: true,
            open_folder_after_export: true,
        }
    }
}

impl ExportSettings {
    /// Sanitizes the game name into a safe Windows folder & executable stem.
    pub fn safe_stem(&self) -> String {
        let cleaned: String = self
            .game_name
            .trim()
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let trimmed = cleaned.trim_matches('_');
        if trimmed.is_empty() {
            "RedDragonGame".to_string()
        } else {
            trimmed.to_string()
        }
    }

    pub fn final_export_dir(&self) -> PathBuf {
        let base = if self.output_parent_dir.trim().is_empty() {
            PathBuf::from("Exports")
        } else {
            PathBuf::from(self.output_parent_dir.trim())
        };
        base.join(self.safe_stem())
    }

    pub fn final_exe_path(&self) -> PathBuf {
        self.final_export_dir()
            .join(format!("{}.exe", self.safe_stem()))
    }
}

#[derive(Debug, Clone, Serialize)]
struct ExportedRuntimeConfig {
    game_title: String,
    version: String,
    project_template: String,
    window_width: u32,
    window_height: u32,
    fullscreen: bool,
    vsync: bool,
    lock_cursor: bool,
    show_fps_overlay: bool,
    engine_settings: EngineSettings,
}

#[derive(Debug, Clone)]
pub enum ExportStatus {
    Idle,
    Running {
        progress: f32,
        stage: String,
    },
    Succeeded {
        export_dir: PathBuf,
        exe_path: PathBuf,
        total_bytes: u64,
        file_count: usize,
        blueprint_count: usize,
        material_count: usize,
    },
    Failed {
        error: String,
    },
}

#[derive(Debug, Clone)]
pub struct ExportProgress {
    pub status: ExportStatus,
    pub logs: Vec<String>,
}

impl Default for ExportProgress {
    fn default() -> Self {
        Self {
            status: ExportStatus::Idle,
            logs: Vec::new(),
        }
    }
}

impl ExportProgress {
    fn log(&mut self, msg: impl Into<String>) {
        self.logs.push(msg.into());
        if self.logs.len() > 250 {
            self.logs.remove(0);
        }
    }
}

pub type SharedExportProgress = Arc<Mutex<ExportProgress>>;

/// Opens a native Windows Folder Browser dialog to choose the export destination directory.
pub fn pick_export_folder_windows(initial_dir: &str) -> Option<String> {
    let escaped = initial_dir.replace('\'', "''");
    let script = format!(
        "Add-Type -AssemblyName System.Windows.Forms; \
         $d = New-Object System.Windows.Forms.FolderBrowserDialog; \
         $d.Description = 'Seleziona la cartella di destinazione per esportare il gioco'; \
         $d.ShowNewFolderButton = $true; \
         if (Test-Path '{escaped}') {{ $d.SelectedPath = '{escaped}' }}; \
         if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {{ Write-Output $d.SelectedPath }}"
    );
    let output = Command::new("powershell")
        .args(["-NoProfile", "-STA", "-WindowStyle", "Hidden", "-Command", &script])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if path.is_empty() { None } else { Some(path) }
}

/// Opens Windows Explorer directly on the exported game folder.
pub fn open_folder_in_explorer(dir: &Path) {
    let _ = Command::new("explorer.exe").arg(dir).spawn();
}

/// Launches the compiled standalone game executable directly from its folder.
pub fn launch_exported_exe(exe_path: &Path) -> Result<(), String> {
    let mut cmd = Command::new(exe_path);
    if let Some(parent) = exe_path.parent() {
        cmd.current_dir(parent);
    }
    cmd.spawn()
        .map(|_| ())
        .map_err(|e| format!("Impossibile avviare {}: {}", exe_path.display(), e))
}

/// Resolves the Cargo workspace root directory (walks up from `current_dir` and `current_exe`
/// so launching `target/release/engine-editor.exe` directly still finds `Cargo.toml`, `target/`, and `assets/`).
fn resolve_workspace_root() -> PathBuf {
    let mut seeds = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        seeds.push(cwd);
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            seeds.push(dir.to_path_buf());
        }
    }
    for start in seeds {
        for ancestor in start.ancestors() {
            if ancestor.join("Cargo.toml").exists() && ancestor.join("crates").is_dir() {
                return ancestor.to_path_buf();
            }
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

/// Resolves the `cargo` executable on Windows (checks PATH and `%USERPROFILE%\.cargo\bin\cargo.exe`).
fn resolve_cargo_exe() -> PathBuf {
    if let Ok(profile) = std::env::var("USERPROFILE") {
        let candidate = PathBuf::from(profile).join(".cargo").join("bin").join("cargo.exe");
        if candidate.exists() {
            return candidate;
        }
    }
    PathBuf::from("cargo")
}

/// Copies only the specific runtime files (`.glb`, `.png`, `.jpg`, `.wav`, `.ogg`) from a character asset folder.
fn copy_character_runtime_dir(src: &Path, dst: &Path) -> std::io::Result<(usize, u64)> {
    std::fs::create_dir_all(dst)?;
    let mut files = 0usize;
    let mut bytes = 0u64;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            continue;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();
        if matches!(ext.as_str(), "glb" | "gltf" | "png" | "jpg" | "jpeg" | "wav" | "ogg") {
            let to = dst.join(entry.file_name());
            if let Ok(copied) = std::fs::copy(&path, &to) {
                files += 1;
                bytes += copied;
            }
        }
    }
    Ok((files, bytes))
}

fn dir_stats(dir: &Path) -> (usize, u64) {
    let mut files = 0usize;
    let mut bytes = 0u64;
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                let (f, b) = dir_stats(&p);
                files += f;
                bytes += b;
            } else if let Ok(meta) = entry.metadata() {
                files += 1;
                bytes += meta.len();
            }
        }
    }
    (files, bytes)
}

/// Copies all user-imported files inside a project's `Content/` folder into `<export_dir>/Content/`.
fn copy_project_content_dir(src: &Path, dst: &Path) -> std::io::Result<(usize, u64)> {
    let mut files = 0usize;
    let mut bytes = 0u64;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let path = entry.path();
        let to = dst.join(entry.file_name());
        if path.is_dir() {
            let (f, b) = copy_project_content_dir(&path, &to)?;
            files += f;
            bytes += b;
        } else {
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_ascii_lowercase())
                .unwrap_or_default();
            if ext == "fbx" {
                continue;
            }
            if let Some(parent) = to.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Ok(copied) = std::fs::copy(&path, &to) {
                files += 1;
                bytes += copied;
            }
        }
    }
    Ok((files, bytes))
}

/// Project-specific metadata passed into the exporter so every template and user-imported asset is preserved.
pub struct ExportProjectContext {
    pub project_template: String,
    pub project_content_dir: Option<PathBuf>,
    pub engine_settings: EngineSettings,
    pub active_widget_name: String,
    pub remy_dir: Option<PathBuf>,
}

/// Snapshots the active editor project and launches a non-blocking background thread that
/// exports all game data, compiles `engine_runtime` into `<GameName>.exe`, and bundles assets.
pub fn start_async_export(
    settings: ExportSettings,
    proj: ExportProjectContext,
    ctx: &EngineContext,
    blueprints: &BlueprintLibrary,
    ui_widgets: &BTreeMap<String, UiTree>,
) -> SharedExportProgress {
    let progress = Arc::new(Mutex::new(ExportProgress {
        status: ExportStatus::Running {
            progress: 0.05,
            stage: "Preparazione snapshot del progetto...".to_string(),
        },
        logs: vec![format!(
            "Avvio esportazione '{}' v{} [Template: {}] ({})",
            settings.game_name,
            settings.version,
            proj.project_template,
            settings.build_profile.label()
        )],
    }));

    // Snapshot data on the UI thread before spawning the worker
    let world_snap: World = ctx.world.read().clone();
    let materials_snap: Vec<Material> = ctx.materials.read().list().into_iter().cloned().collect();
    let blueprints_snap: BTreeMap<String, BlueprintGraph> = blueprints.graphs.clone();

    // Snapshot all non-builtin, non-character custom meshes actually referenced by entities in the scene
    // (covers user-imported .glb/.obj models, Sponza benchmark, sculpted terrain, procedural buildings, etc.)
    let custom_meshes_snap: BTreeMap<String, MeshData> = {
        let builtin = ["cube", "sphere", "plane", "cylinder", "cone", "stairs"];
        let meshes_ro = ctx.meshes.read();
        let mut out = BTreeMap::new();
        for e in world_snap.entities.values() {
            if let Some(ref mname) = e.mesh {
                if builtin.contains(&mname.as_str())
                    || mname.starts_with("Remy_")
                    || mname.starts_with("Zombie_")
                    || out.contains_key(mname)
                {
                    continue;
                }
                if let Some(md) = meshes_ro.get(mname) {
                    out.insert(mname.clone(), md.clone());
                }
            }
        }
        out
    };

    // Always export Gameplay HUD (`WBP_MainHUD`) as `game.ui.json`, and separately export
    // `WBP_RE_Inventory` as `game.inventory_ui.json` ONLY if present in this project/template!
    let is_modal_menu = |name: &str| {
        let low = name.to_lowercase();
        low.contains("inventory") || low.contains("menu") || low.contains("pause")
    };
    let hud_snap: Option<UiTree> = ui_widgets
        .get("WBP_MainHUD")
        .or_else(|| {
            if !is_modal_menu(&proj.active_widget_name) {
                ui_widgets.get(&proj.active_widget_name)
            } else {
                None
            }
        })
        .or_else(|| {
            ui_widgets
                .iter()
                .find(|(k, _)| !is_modal_menu(k))
                .map(|(_, v)| v)
        })
        .cloned();
    let inventory_hud_snap: Option<UiTree> = ui_widgets
        .get("WBP_RE_Inventory")
        .or_else(|| {
            ui_widgets
                .iter()
                .find(|(k, _)| k.to_lowercase().contains("inventory"))
                .map(|(_, v)| v)
        })
        .cloned();
    let workspace_root = resolve_workspace_root();

    let progress_bg = Arc::clone(&progress);
    std::thread::spawn(move || {
        let res = run_export_worker(
            &settings,
            &proj,
            &workspace_root,
            &world_snap,
            materials_snap,
            custom_meshes_snap,
            blueprints_snap,
            hud_snap.as_ref(),
            inventory_hud_snap.as_ref(),
            &progress_bg,
        );
        if let Err(err) = res {
            let mut p = progress_bg.lock();
            p.log(format!("[ERRORE] {}", err));
            p.status = ExportStatus::Failed { error: err };
        }
    });

    progress
}

#[allow(clippy::too_many_arguments)]
fn run_export_worker(
    settings: &ExportSettings,
    proj: &ExportProjectContext,
    workspace_root: &Path,
    world: &World,
    mut materials: Vec<Material>,
    custom_meshes: BTreeMap<String, MeshData>,
    mut blueprints: BTreeMap<String, BlueprintGraph>,
    hud: Option<&UiTree>,
    inventory_hud: Option<&UiTree>,
    progress: &SharedExportProgress,
) -> Result<(), String> {
    let project_template = proj.project_template.as_str();
    let engine_settings = &proj.engine_settings;
    let remy_dir = proj.remy_dir.as_deref();
    let export_dir = settings.final_export_dir();
    let exe_path = settings.final_exe_path();

    // Step 1: Create destination folder
    {
        let mut p = progress.lock();
        p.status = ExportStatus::Running {
            progress: 0.12,
            stage: "Creazione cartella di esportazione...".to_string(),
        };
        p.log(format!("Cartella di destinazione: {}", export_dir.display()));
    }
    std::fs::create_dir_all(&export_dir)
        .map_err(|e| format!("Impossibile creare la cartella {}: {}", export_dir.display(), e))?;

    // Step 2: Export Scene, Materials, Config, Blueprints, UMG HUD
    {
        let mut p = progress.lock();
        p.status = ExportStatus::Running {
            progress: 0.25,
            stage: "Esportazione Scena, Materiali, Blueprint e HUD...".to_string(),
        };
    }

    world
        .save_to_file(&export_dir.join("game.scene.json"))
        .map_err(|e| format!("Errore esportazione scena: {}", e))?;
    progress
        .lock()
        .log(format!("✓ Scena esportata ({} entità)", world.entities.len()));

    // Export custom/imported 3D meshes referenced by entities in this scene (GLB/OBJ/Sponza/Terrain)
    if !custom_meshes.is_empty() {
        let meshes_json = serde_json::to_string(&custom_meshes)
            .map_err(|e| format!("Errore serializzazione mesh personalizzate: {}", e))?;
        std::fs::write(export_dir.join("game.meshes.json"), meshes_json)
            .map_err(|e| format!("Errore scrittura game.meshes.json: {}", e))?;
        progress.lock().log(format!(
            "✓ Mesh personalizzate/importate esportate ({})",
            custom_meshes.len()
        ));
    }

    let runtime_cfg = ExportedRuntimeConfig {
        game_title: settings.game_name.clone(),
        version: settings.version.clone(),
        project_template: project_template.to_string(),
        window_width: settings.window_width.max(640),
        window_height: settings.window_height.max(360),
        fullscreen: settings.fullscreen,
        vsync: settings.vsync,
        lock_cursor: settings.lock_cursor,
        show_fps_overlay: settings.show_fps_overlay,
        engine_settings: engine_settings.clone(),
    };
    let cfg_json = serde_json::to_string_pretty(&runtime_cfg)
        .map_err(|e| format!("Errore serializzazione config: {}", e))?;
    std::fs::write(export_dir.join("game.config.json"), cfg_json)
        .map_err(|e| format!("Errore scrittura game.config.json: {}", e))?;
    progress.lock().log(format!(
        "✓ Configurazione runtime scritta ({}x{}, camera={:?}, fullscreen={})",
        runtime_cfg.window_width,
        runtime_cfg.window_height,
        runtime_cfg.engine_settings.camera_mode,
        runtime_cfg.fullscreen
    ));

    let bp_count = if settings.include_blueprints {
        for (name, g) in &mut blueprints {
            let rep = g.compile();
            if !rep.messages.is_empty() {
                progress.lock().log(format!(
                    "  [BP {}] {}",
                    name,
                    rep.messages.first().cloned().unwrap_or_default()
                ));
            }
        }
        let bp_json = serde_json::to_string_pretty(&blueprints)
            .map_err(|e| format!("Errore serializzazione Blueprints: {}", e))?;
        std::fs::write(export_dir.join("game.blueprints.json"), bp_json)
            .map_err(|e| format!("Errore scrittura game.blueprints.json: {}", e))?;
        progress
            .lock()
            .log(format!("✓ Blueprint compilati ed esportati ({})", blueprints.len()));
        blueprints.len()
    } else {
        0
    };

    if let Some(tree) = hud {
        let ui_json = serde_json::to_string_pretty(tree)
            .map_err(|e| format!("Errore serializzazione UMG HUD: {}", e))?;
        std::fs::write(export_dir.join("game.ui.json"), ui_json)
            .map_err(|e| format!("Errore scrittura game.ui.json: {}", e))?;
        progress
            .lock()
            .log(format!("✓ HUD UMG esportato ({} widget)", tree.widgets.len()));
    }

    if let Some(inv_tree) = inventory_hud {
        let inv_json = serde_json::to_string_pretty(inv_tree)
            .map_err(|e| format!("Errore serializzazione Inventario UMG: {}", e))?;
        std::fs::write(export_dir.join("game.inventory_ui.json"), inv_json)
            .map_err(|e| format!("Errore scrittura game.inventory_ui.json: {}", e))?;
        progress.lock().log(format!(
            "✓ Inventario del template esportato ({} widget — apri in gioco con Tab o I)",
            inv_tree.widgets.len()
        ));
    }

    // Export MetaSound patches if present in workspace
    let ms_src = workspace_root.join("metasound_patches.json");
    if ms_src.exists() {
        let _ = std::fs::copy(&ms_src, export_dir.join("metasound_patches.json"));
        progress.lock().log("✓ MetaSound patches copiati");
    }

    // Step 3: Copy ONLY Runtime Assets Actually Used by This Project's Scene & Materials
    if settings.include_all_assets {
        {
            let mut p = progress.lock();
            p.status = ExportStatus::Running {
                progress: 0.42,
                stage: "Copia selettiva degli asset usati nella scena...".to_string(),
            };
        }
        let mut total_files = 0usize;
        let mut total_bytes = 0u64;

        // 3a. Remy character rig — ONLY if Remy_Player exists in the scene and not FirstPerson
        let uses_remy = world.find_by_name("Remy_Player").is_some()
            && engine_settings.camera_mode != GameplayCameraMode::FirstPerson;
        if uses_remy {
            let src = workspace_root.join("assets/characters/remy");
            let remy_src = if src.exists() {
                Some(src)
            } else {
                remy_dir.filter(|p| p.exists()).map(Path::to_path_buf)
            };
            if let Some(rsrc) = remy_src {
                if let Ok((f, b)) = copy_character_runtime_dir(&rsrc, &export_dir.join("assets/characters/remy")) {
                    total_files += f;
                    total_bytes += b;
                    progress.lock().log(format!("✓ Asset Remy inclusi ({} file)", f));
                }
            }
        }

        // 3b. Zombie enemy rig — ONLY if at least one BP_ZombieEnemy is in the scene
        let uses_zombie = world
            .entities
            .values()
            .any(|e| e.class_name == "BP_ZombieEnemy" || e.name.starts_with("BP_ZombieEnemy"));
        if uses_zombie {
            let zsrc = workspace_root.join("assets/characters/zombie");
            if zsrc.exists() {
                if let Ok((f, b)) = copy_character_runtime_dir(&zsrc, &export_dir.join("assets/characters/zombie")) {
                    total_files += f;
                    total_bytes += b;
                    progress.lock().log(format!("✓ Asset Zombie inclusi ({} file)", f));
                }
            }
        }

        // 3c. Copy user-imported project Content/ folder (models, textures, audio, custom files)
        if let Some(ref content_src) = proj.project_content_dir {
            if content_src.exists() {
                if let Ok((f, b)) = copy_project_content_dir(content_src, &export_dir.join("Content")) {
                    if f > 0 {
                        total_files += f;
                        total_bytes += b;
                        progress.lock().log(format!(
                            "✓ Asset importati nel progetto (Content/) copiati ({} file)",
                            f
                        ));
                    }
                }
            }
        }

        // 3d. Copy custom textures referenced by materials used in this scene & rewrite to portable relative paths
        let used_mat_names: std::collections::HashSet<&str> = world
            .entities
            .values()
            .filter_map(|e| e.material.as_deref())
            .collect();
        let mut custom_tex_count = 0usize;
        for m in &mut materials {
            if !used_mat_names.contains(m.name.as_str()) {
                continue;
            }
            for tex_slot in [&mut m.albedo_texture, &mut m.normal_texture] {
                if let Some(tex_str) = tex_slot.clone() {
                    let src_path = Path::new(&tex_str);
                    if src_path.exists() {
                        let rel_dst = if let Some(ref cdir) = proj.project_content_dir {
                            if let Ok(rel) = src_path.strip_prefix(cdir) {
                                PathBuf::from("Content").join(rel)
                            } else if let Ok(rel) = src_path.strip_prefix(workspace_root) {
                                rel.to_path_buf()
                            } else if let Some(fname) = src_path.file_name() {
                                PathBuf::from("assets/textures").join(fname)
                            } else {
                                continue;
                            }
                        } else if let Ok(rel) = src_path.strip_prefix(workspace_root) {
                            rel.to_path_buf()
                        } else if let Some(fname) = src_path.file_name() {
                            PathBuf::from("assets/textures").join(fname)
                        } else {
                            continue;
                        };
                        let dst_path = export_dir.join(&rel_dst);
                        if !dst_path.exists() {
                            if let Some(parent) = dst_path.parent() {
                                let _ = std::fs::create_dir_all(parent);
                            }
                            if let Ok(copied) = std::fs::copy(src_path, &dst_path) {
                                total_files += 1;
                                total_bytes += copied;
                                custom_tex_count += 1;
                            }
                        }
                        // Store portable relative path so the exported folder works on any drive/PC
                        *tex_slot = Some(rel_dst.to_string_lossy().replace('\\', "/"));
                    }
                }
            }
        }
        if custom_tex_count > 0 {
            progress
                .lock()
                .log(format!("✓ Texture della scena copiate e rese portabili ({})", custom_tex_count));
        }

        progress.lock().log(format!(
            "✓ Asset del progetto impacchettati: {} file ({:.1} MB) — nessun asset inutilizzato",
            total_files,
            total_bytes as f64 / (1024.0 * 1024.0)
        ));
    }

    // Write game.materials.json AFTER texture paths have been rewritten to portable relative paths!
    let mats_json = serde_json::to_string_pretty(&materials)
        .map_err(|e| format!("Errore serializzazione materiali: {}", e))?;
    std::fs::write(export_dir.join("game.materials.json"), mats_json)
        .map_err(|e| format!("Errore scrittura game.materials.json: {}", e))?;
    progress
        .lock()
        .log(format!("✓ Materiali esportati ({})", materials.len()));

    // Step 4: Compile Standalone Vulkan 1.3 Runtime Executable (`engine-runtime.exe`)
    let target_exe = workspace_root
        .join("target")
        .join(settings.build_profile.target_subdir())
        .join("engine-runtime.exe");

    let needs_compile = settings.compile_runtime_exe || !target_exe.exists();
    if needs_compile {
        {
            let mut p = progress.lock();
            p.status = ExportStatus::Running {
                progress: 0.55,
                stage: format!(
                    "Compilazione eseguibile Rust ({})...",
                    settings.build_profile.target_subdir()
                ),
            };
            p.log(format!(
                "Avvio `cargo build {} -p engine_runtime`...",
                if settings.build_profile == BuildProfile::Release {
                    "--release"
                } else {
                    ""
                }
            ));
        }

        let cargo_bin = resolve_cargo_exe();
        let mut cmd = Command::new(&cargo_bin);
        cmd.current_dir(workspace_root).arg("build");
        if settings.build_profile == BuildProfile::Release {
            cmd.arg("--release");
        }
        cmd.args(["-p", "engine_runtime"])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let mut child = cmd.spawn().map_err(|e| {
            format!(
                "Impossibile avviare cargo ({}): {}. Verifica che Rust sia installato.",
                cargo_bin.display(),
                e
            )
        })?;

        if let Some(stderr) = child.stderr.take() {
            let reader = BufReader::new(stderr);
            let mut step_p: f32 = 0.58;
            for line in reader.lines().map_while(Result::ok) {
                let trimmed = line.trim();
                if !trimmed.is_empty() {
                    step_p = (step_p + 0.015).min(0.88);
                    let mut p = progress.lock();
                    p.status = ExportStatus::Running {
                        progress: step_p,
                        stage: "Compilazione engine_runtime.exe...".to_string(),
                    };
                    p.log(format!("  {}", trimmed));
                }
            }
        }

        let status = child
            .wait()
            .map_err(|e| format!("Errore attesa processo cargo: {}", e))?;
        if !status.success() {
            return Err(format!(
                "Compilazione di engine_runtime fallita (codice {:?}). Controlla il log sopra.",
                status.code()
            ));
        }
        progress.lock().log("✓ Compilazione Rust completata con successo!");
    }

    // Step 5: Bundle compiled .exe + README into the export folder
    {
        let mut p = progress.lock();
        p.status = ExportStatus::Running {
            progress: 0.92,
            stage: format!("Creazione {}...", exe_path.file_name().unwrap_or_default().to_string_lossy()),
        };
    }

    if !target_exe.exists() {
        return Err(format!(
            "Eseguibile compilato non trovato in {}. Abilita 'Compila eseguibile (.exe)' e riprova.",
            target_exe.display()
        ));
    }

    std::fs::copy(&target_exe, &exe_path).map_err(|e| {
        format!(
            "Impossibile copiare {} in {}: {}",
            target_exe.display(),
            exe_path.display(),
            e
        )
    })?;

    let inv_line = if inventory_hud.is_some() {
        "- Tab / I: Apri/Chiudi Inventario\r\n"
    } else {
        ""
    };
    let readme = format!(
        "{title} v{ver}\r\n\
         ========================================\r\n\
         Esportato con RedDragonEngine (Rust + Vulkan 1.3)\r\n\
         Template: {tpl}\r\n\r\n\
         Avvio: fai doppio clic su {exe}\r\n\
         Comandi:\r\n\
         - WASD: Movimento\r\n\
         - Mouse: Visuale\r\n\
         - Shift: Corsa | Spazio: Salto\r\n\
         {inv}\
         - F11: Schermo intero / Finestra\r\n\
         - ESC: Esci dal gioco\r\n",
        title = settings.game_name,
        ver = settings.version,
        tpl = project_template,
        exe = exe_path.file_name().unwrap_or_default().to_string_lossy(),
        inv = inv_line,
    );
    let _ = std::fs::write(export_dir.join("LEGGIMI.txt"), readme);

    let (file_count, total_bytes) = dir_stats(&export_dir);
    if settings.open_folder_after_export {
        open_folder_in_explorer(&export_dir);
    }

    let mut p = progress.lock();
    p.log(format!(
        "✓ PACCHETTO PRONTO: {} ({} file, {:.1} MB)",
        exe_path.display(),
        file_count,
        total_bytes as f64 / (1024.0 * 1024.0)
    ));
    p.status = ExportStatus::Succeeded {
        export_dir,
        exe_path,
        total_bytes,
        file_count,
        blueprint_count: bp_count,
        material_count: materials.len(),
    };
    Ok(())
}
