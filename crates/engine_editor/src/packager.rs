//! Standalone Windows Game Packager, Compiler & Distribution Suite.
//! Exports a complete, self-contained, portable game folder (and optional `.zip` release archive):
//! - `<GameName>.exe` (compiled Vulkan 1.3 `engine_runtime` executable)
//! - `game.config.json` (title, version, studio, display settings, frame pacing, splash, audio, EngineSettings)
//! - `game.icon.png` (optional custom window icon)
//! - `game.scene.json` (World + Entities)
//! - `Content/Cooked/Meshes` (verified custom/imported 3D meshes) and `game.meshes.json` (fallback)
//! - `game.materials.json` (Custom PBR Materials with portable relative texture paths)
//! - `game.material_interactions.json` (Project-authored physical material pair overrides)
//! - `game.blueprints.json` (Compiled Blueprints)
//! - `game.ui.json` + optional `game.inventory_ui.json` (Template-aware HUD & Inventory)
//! - `Content/` (User-imported project files) & `assets/` (Only scene-used character/texture assets)
//! - `manifest.json` (Build metadata & file inventory) + `LEGGIMI.txt`
//! - Optional `<GameName>_v<Version>_Win64.zip` distribution archive

use engine_core::material::Material;
use engine_core::mesh::MeshData;
use engine_core::settings::{EngineSettings, GameplayCameraMode};
use engine_core::world::World;
use engine_core::EngineContext;
use engine_physics::materials::MaterialInteractionMatrix;
use engine_scripting::{BlueprintGraph, BlueprintLibrary, CompileStatus};
use engine_ui::UiTree;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BuildProfile {
    Shipping,
    Development,
    Debug,
}

impl BuildProfile {
    pub fn label(self) -> &'static str {
        match self {
            Self::Shipping => "Shipping (Release Ottimizzato)",
            Self::Development => "Development (Release + FPS/Debug)",
            Self::Debug => "Debug (Compilazione Veloce)",
        }
    }

    pub fn is_release(self) -> bool {
        matches!(self, Self::Shipping | Self::Development)
    }

    pub fn target_subdir(self) -> &'static str {
        match self {
            Self::Shipping => "shipping",
            Self::Development => "release",
            Self::Debug => "debug",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WindowMode {
    Windowed,
    BorderlessFullscreen,
    ResizableWindow,
}

impl WindowMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Windowed => "Finestra Fissa",
            Self::BorderlessFullscreen => "Schermo Intero (Borderless)",
            Self::ResizableWindow => "Finestra Ridimensionabile",
        }
    }
}

/// Complete, serializable Game Export & Distribution Settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ExportSettings {
    // 1. Identity & Destination
    pub game_name: String,
    pub version: String,
    pub company_name: String,
    pub description: String,
    pub custom_icon_path: String,
    pub output_parent_dir: String,
    pub build_profile: BuildProfile,
    pub compile_runtime_exe: bool,

    // 2. Window, Graphics & Audio
    pub window_mode: WindowMode,
    pub window_width: u32,
    pub window_height: u32,
    #[serde(flatten)]
    pub frame_pacing: engine_core::perf_budget::FramePacingConfig,
    pub lock_cursor: bool,
    pub show_fps_overlay: bool,
    pub enable_splash_screen: bool,
    pub splash_duration_secs: f32,
    pub master_volume: f32, // 0.0..=1.0

    // 3. Content & Distribution
    pub include_blueprints: bool,
    pub include_custom_meshes: bool,
    pub include_all_assets: bool,
    pub include_metasounds: bool,
    pub generate_manifest: bool,
    pub clean_output_dir: bool,
    pub create_zip_archive: bool,
    pub open_folder_after_export: bool,
    pub launch_after_export: bool,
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
            company_name: "RedDragon Studio".to_string(),
            description: "Realizzato con RedDragonEngine (Rust + Vulkan 1.3)".to_string(),
            custom_icon_path: String::new(),
            output_parent_dir: default_dir,
            build_profile: BuildProfile::Shipping,
            compile_runtime_exe: true,
            window_mode: WindowMode::ResizableWindow,
            window_width: 1920,
            window_height: 1080,
            frame_pacing: engine_core::perf_budget::FramePacingConfig::default(),
            lock_cursor: true,
            show_fps_overlay: false,
            enable_splash_screen: true,
            splash_duration_secs: 1.8,
            master_volume: 0.85,
            include_blueprints: true,
            include_custom_meshes: true,
            include_all_assets: true,
            include_metasounds: true,
            generate_manifest: true,
            clean_output_dir: false,
            create_zip_archive: false,
            open_folder_after_export: true,
            launch_after_export: false,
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
            resolve_workspace_root().join("Exports")
        } else {
            PathBuf::from(self.output_parent_dir.trim())
        };
        base.join(self.safe_stem())
    }

    pub fn final_exe_path(&self) -> PathBuf {
        self.final_export_dir()
            .join(format!("{}.exe", self.safe_stem()))
    }

    pub fn final_zip_path(&self) -> PathBuf {
        let parent = self
            .final_export_dir()
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| resolve_workspace_root().join("Exports"));
        let safe_ver: String = self
            .version
            .trim()
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '.' || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let ver = if safe_ver.is_empty() {
            "1.0.0".to_string()
        } else {
            safe_ver
        };
        parent.join(format!("{}_v{}_Win64.zip", self.safe_stem(), ver))
    }

    /// Saves this export configuration as `export_preset.json` inside the given directory.
    pub fn save_preset_to(&self, dir: &Path) -> Result<PathBuf, String> {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let path = dir.join("export_preset.json");
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(&path, json).map_err(|e| e.to_string())?;
        Ok(path)
    }

    /// Loads `export_preset.json` from the given directory if it exists.
    pub fn load_preset_from(dir: &Path) -> Option<Self> {
        let path = dir.join("export_preset.json");
        let raw = std::fs::read_to_string(path).ok()?;
        serde_json::from_str(&raw).ok()
    }
}

#[derive(Debug, Clone, Serialize)]
struct ExportedRuntimeConfig {
    game_title: String,
    version: String,
    company_name: String,
    description: String,
    project_template: String,
    window_width: u32,
    window_height: u32,
    fullscreen: bool,
    resizable: bool,
    #[serde(flatten)]
    frame_pacing: engine_core::perf_budget::FramePacingConfig,
    lock_cursor: bool,
    show_fps_overlay: bool,
    enable_splash_screen: bool,
    splash_duration_secs: f32,
    master_volume: f32,
    icon_file: Option<String>,
    engine_settings: EngineSettings,
    #[serde(flatten)]
    crowd: ExportedCrowdConfig,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct ExportedCrowdConfig {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    crowd_density_steps: Vec<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    animation_lod_strides: Option<[u32; 4]>,
}

#[derive(Debug, Clone, Serialize)]
struct BuildManifestEntry {
    path: String,
    bytes: u64,
    blake3: String,
}

#[derive(Debug, Clone, Serialize)]
struct BuildManifest {
    game_name: String,
    version: String,
    company_name: String,
    description: String,
    project_template: String,
    build_profile: String,
    executable: String,
    total_files: usize,
    total_bytes: u64,
    category_breakdown: BTreeMap<String, u64>,
    files: Vec<BuildManifestEntry>,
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
        zip_path: Option<PathBuf>,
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
        if self.logs.len() > 300 {
            self.logs.remove(0);
        }
    }
}

pub type SharedExportProgress = Arc<Mutex<ExportProgress>>;

/// Returns the current Windows user's Desktop path if available.
pub fn user_desktop_dir() -> Option<String> {
    std::env::var("USERPROFILE").ok().map(|p| {
        PathBuf::from(p)
            .join("Desktop")
            .to_string_lossy()
            .to_string()
    })
}

/// Returns the default workspace `Exports/` folder path.
pub fn default_exports_dir() -> String {
    resolve_workspace_root()
        .join("Exports")
        .to_string_lossy()
        .to_string()
}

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
        .args([
            "-NoProfile",
            "-STA",
            "-WindowStyle",
            "Hidden",
            "-Command",
            &script,
        ])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if path.is_empty() {
        None
    } else {
        Some(path)
    }
}

/// Opens a native Windows File Dialog to pick a `.png` / `.ico` game window icon.
pub fn pick_icon_file_windows() -> Option<String> {
    let script = "Add-Type -AssemblyName System.Windows.Forms; \
         $d = New-Object System.Windows.Forms.OpenFileDialog; \
         $d.Title = 'Seleziona icona del gioco (PNG o ICO)'; \
         $d.Filter = 'Immagini Icona (*.png;*.ico;*.jpg)|*.png;*.ico;*.jpg|Tutti i file (*.*)|*.*'; \
         if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) { Write-Output $d.FileName }";
    let output = Command::new("powershell")
        .args([
            "-NoProfile",
            "-STA",
            "-WindowStyle",
            "Hidden",
            "-Command",
            script,
        ])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if path.is_empty() {
        None
    } else {
        Some(path)
    }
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
pub fn resolve_workspace_root() -> PathBuf {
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
        let candidate = PathBuf::from(profile)
            .join(".cargo")
            .join("bin")
            .join("cargo.exe");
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
        if matches!(
            ext.as_str(),
            "glb" | "gltf" | "png" | "jpg" | "jpeg" | "wav" | "ogg"
        ) {
            let to = dst.join(entry.file_name());
            if let Ok(copied) = std::fs::copy(&path, &to) {
                files += 1;
                bytes += copied;
            }
        }
    }
    Ok((files, bytes))
}

/// Copies runtime user-imported files inside `Content/` into `<export_dir>/Content/`,
/// excluding editor-only raw sources (`.fbx`, `.blend`, `.psd`, `.kra`, `.xcf`) and editor caches.
fn copy_project_content_dir(src: &Path, dst: &Path) -> std::io::Result<(usize, u64)> {
    let mut files = 0usize;
    let mut bytes = 0u64;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        let to = dst.join(entry.file_name());
        if path.is_dir() {
            if matches!(
                name.as_str(),
                "Autosave" | "Backups" | ".git" | "DerivedDataCache"
            ) {
                continue;
            }
            let (f, b) = copy_project_content_dir(&path, &to)?;
            files += f;
            bytes += b;
        } else {
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_ascii_lowercase())
                .unwrap_or_default();
            if name == "export_preset.json"
                || matches!(
                    ext.as_str(),
                    "fbx" | "blend" | "psd" | "kra" | "xcf" | "tmp" | "bak"
                )
            {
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

/// Keep streamed tile and catalog references relative to the exported game, including
/// project catalogs stored outside Content and sources imported from another disk.
fn package_urban_streaming(content: &Path, output: &Path) -> Result<(), String> {
    let source = content.join("Data/urban_lidar_config.json");
    if !source.is_file() {
        return Ok(());
    }
    let project = content.parent().ok_or("Missing project root")?;
    let mut config: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&source).map_err(|e| e.to_string())?)
            .map_err(|e| format!("{}: {e}", source.display()))?;
    let Some(tiles) = config["tiles_dir"].as_str() else {
        return Ok(());
    };
    let tiles = project.join(tiles);
    let common = |path: &Path| {
        path.strip_prefix(project)
            .ok()
            .filter(|relative| {
                relative
                    .components()
                    .all(|c| matches!(c, std::path::Component::Normal(_)))
            })
            .map(Path::to_path_buf)
    };
    let relative = common(&tiles).unwrap_or_else(|| PathBuf::from("Content/Data/UrbanTiles"));
    let destination = output.join(&relative);
    std::fs::create_dir_all(&destination).map_err(|e| e.to_string())?;
    for entry in std::fs::read_dir(&tiles).map_err(|e| format!("{}: {e}", tiles.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        if path.extension().is_some_and(|ext| ext == "json") && path.is_file() {
            let target = destination.join(entry.file_name());
            if !target.is_file() || !tiles.starts_with(content) {
                std::fs::copy(&path, &target).map_err(|e| format!("{}: {e}", path.display()))?;
            }
        }
    }
    config["tiles_dir"] = relative.to_string_lossy().replace('\\', "/").into();
    config.as_object_mut().unwrap().remove("tile_file");
    for key in ["business_catalog", "traffic_signage_catalog"] {
        let Some(file) = config["surface_materials"][key].as_str() else {
            continue;
        };
        let path = project.join(file);
        let relative =
            common(&path).unwrap_or_else(|| PathBuf::from(format!("Content/Data/{key}.json")));
        let target = output.join(&relative);
        std::fs::create_dir_all(target.parent().unwrap()).map_err(|e| e.to_string())?;
        std::fs::copy(&path, target).map_err(|e| format!("{}: {e}", path.display()))?;
        config["surface_materials"][key] = relative.to_string_lossy().replace('\\', "/").into();
    }
    let json = serde_json::to_vec_pretty(&config).map_err(|e| e.to_string())?;
    std::fs::write(output.join("game.urban.json"), json).map_err(|e| e.to_string())?;
    Ok(())
}

fn relocated_project_texture(path: &Path, content: Option<&Path>) -> Option<PathBuf> {
    let mut parts = path.components();
    while let Some(part) = parts.next() {
        if part.as_os_str().eq_ignore_ascii_case("Content") {
            let suffix = parts.as_path();
            if suffix
                .components()
                .all(|c| matches!(c, std::path::Component::Normal(_)))
            {
                let restored = content?.join(suffix);
                if restored.is_file() {
                    return Some(restored);
                }
            }
        }
    }
    None
}

fn collect_manifest_entries(root: &Path, dir: &Path, out: &mut Vec<BuildManifestEntry>) {
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                collect_manifest_entries(root, &p, out);
            } else if let Ok(meta) = entry.metadata() {
                let rel = p
                    .strip_prefix(root)
                    .unwrap_or(&p)
                    .to_string_lossy()
                    .replace('\\', "/");
                let hash = std::fs::read(&p)
                    .map(|b| engine_core::asset_governance::blake3_hex(&b))
                    .unwrap_or_default();
                out.push(BuildManifestEntry {
                    path: rel,
                    bytes: meta.len(),
                    blake3: hash,
                });
            }
        }
    }
}

/// Project-specific metadata passed into the exporter so every template and user-imported asset is preserved.
pub struct ExportProjectContext {
    pub project_template: String,
    pub project_content_dir: Option<PathBuf>,
    pub engine_settings: EngineSettings,
    pub material_interactions: MaterialInteractionMatrix,
    pub active_widget_name: String,
    pub remy_dir: Option<PathBuf>,
    #[cfg(feature = "plugin_prerendered_bg")]
    pub prerendered_bg: Option<plugin_prerendered_bg::PreRenderedBgPlugin>,
}

/// Snapshots the active editor project and launches a non-blocking background thread that
/// exports all game data, compiles `engine_runtime` into `<GameName>.exe`, bundles assets,
/// and optionally creates a distributable `.zip` archive.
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
            "Avvio esportazione '{}' v{} [Template: {} | {}]",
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
    let custom_meshes_snap: BTreeMap<String, MeshData> = if settings.include_custom_meshes {
        let builtin = ["cube", "sphere", "plane", "cylinder", "cone", "stairs"];
        let reg_ro = ctx.asset_registry.read();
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
                if let Some(md) = reg_ro.peek_mesh_by_name(mname) {
                    out.insert(mname.clone(), (*md).clone());
                }
            }
        }
        out
    } else {
        BTreeMap::new()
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
    let license_notices_snap = {
        let audit = ctx
            .asset_catalog
            .read()
            .audit_licenses(engine_core::asset_governance::LicensePolicy::PrototypePermissive);
        if audit.attribution_entries.is_empty() {
            String::new()
        } else {
            format!(
                "THIRD-PARTY ASSET NOTICES ({} compliant / {} total)\n{}\n",
                audit.compliant_assets,
                audit.total_assets,
                audit.attribution_entries.join("\n")
            )
        }
    };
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
            &license_notices_snap,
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
    license_notices: &str,
    progress: &SharedExportProgress,
) -> Result<(), String> {
    let project_template = proj.project_template.as_str();
    let engine_settings = &proj.engine_settings;
    let remy_dir = proj.remy_dir.as_deref();
    let export_dir = settings.final_export_dir();
    let exe_path = settings.final_exe_path();

    if settings.include_blueprints {
        let mut valid = true;
        for (name, graph) in &mut blueprints {
            for entry in graph.compile_hierarchy() {
                let path = entry
                    .path
                    .iter()
                    .map(|(kind, name)| format!("{kind} {name}"))
                    .collect::<Vec<_>>()
                    .join(" / ");
                let label = if path.is_empty() {
                    name.clone()
                } else {
                    format!("{name} / {path}")
                };
                let mut progress = progress.lock();
                for message in entry.report.messages {
                    progress.log(format!("  [BP {label}] {message}"));
                }
                valid &= entry.report.status != CompileStatus::Error;
            }
        }
        if !valid {
            return Err("Esportazione annullata per errori di compilazione Blueprint".into());
        }
    }

    // Step 1: Optional clean + create destination folder
    {
        let mut p = progress.lock();
        p.status = ExportStatus::Running {
            progress: 0.10,
            stage: "Preparazione cartella di esportazione...".to_string(),
        };
        p.log(format!(
            "Cartella di destinazione: {}",
            export_dir.display()
        ));
    }
    if settings.clean_output_dir && export_dir.exists() {
        let _ = std::fs::remove_dir_all(&export_dir);
        progress.lock().log("✓ Vecchia cartella di build ripulita");
    }
    std::fs::create_dir_all(&export_dir).map_err(|e| {
        format!(
            "Impossibile creare la cartella {}: {}",
            export_dir.display(),
            e
        )
    })?;

    // Step 2: Export Scene, Custom Meshes, Custom Icon, Config, Blueprints, UMG HUD
    {
        let mut p = progress.lock();
        p.status = ExportStatus::Running {
            progress: 0.22,
            stage: "Esportazione Scena, Mesh, Blueprint e HUD...".to_string(),
        };
    }

    world
        .save_to_file(&export_dir.join("game.scene.json"))
        .map_err(|e| format!("Errore esportazione scena: {}", e))?;
    progress.lock().log(format!(
        "✓ Scena esportata ({} entità)",
        world.entities.len()
    ));

    if !custom_meshes.is_empty() {
        let meshes_json = serde_json::to_string(&custom_meshes)
            .map_err(|e| format!("Errore serializzazione mesh personalizzate: {}", e))?;
        std::fs::write(export_dir.join("game.meshes.json"), meshes_json)
            .map_err(|e| format!("Errore scrittura game.meshes.json: {}", e))?;
        engine_assets::cooked::write_packaged_meshes(&export_dir, &custom_meshes)
            .map_err(|e| format!("Errore compilazione mesh personalizzate: {e:#}"))?;
        progress.lock().log(format!(
            "✓ Mesh personalizzate/importate esportate ({})",
            custom_meshes.len()
        ));
    }

    // Copy optional custom window icon (`game.icon.png`)
    let mut exported_icon_name: Option<String> = None;
    let icon_src_str = settings.custom_icon_path.trim();
    if !icon_src_str.is_empty() {
        let src_ico = Path::new(icon_src_str);
        if src_ico.exists() {
            let ext = src_ico
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("png")
                .to_ascii_lowercase();
            let fname = format!("game.icon.{}", ext);
            if std::fs::copy(src_ico, export_dir.join(&fname)).is_ok() {
                exported_icon_name = Some(fname.clone());
                progress
                    .lock()
                    .log(format!("✓ Icona personalizzata inclusa ({})", fname));
            }
        }
    }

    let show_fps = settings.show_fps_overlay || settings.build_profile == BuildProfile::Development;
    let frame_pacing = engine_core::perf_budget::FramePacingConfig {
        frames_in_flight: settings.frame_pacing.clamped_frames_in_flight() as u32,
        ..settings.frame_pacing.clone()
    };
    let mut exported_engine_settings = engine_settings.clone();
    exported_engine_settings.frame_pacing = frame_pacing.clone();
    let mut crowd = ExportedCrowdConfig::default();
    if let Some(root) = proj.project_content_dir.as_deref().and_then(Path::parent) {
        let path = root.join("Saved/game.config.json");
        if let Ok(raw) = std::fs::read_to_string(&path) {
            match serde_json::from_str(&raw) {
                Ok(settings) => crowd = settings,
                Err(error) => progress.lock().log(format!(
                    "Ignored crowd settings in {}: {error}",
                    path.display()
                )),
            }
        }
    }
    let runtime_cfg = ExportedRuntimeConfig {
        game_title: settings.game_name.clone(),
        version: settings.version.clone(),
        company_name: settings.company_name.clone(),
        description: settings.description.clone(),
        project_template: project_template.to_string(),
        window_width: settings.window_width.max(1),
        window_height: settings.window_height.max(1),
        fullscreen: settings.window_mode == WindowMode::BorderlessFullscreen,
        resizable: settings.window_mode == WindowMode::ResizableWindow,
        frame_pacing,
        lock_cursor: settings.lock_cursor,
        show_fps_overlay: show_fps,
        enable_splash_screen: settings.enable_splash_screen,
        splash_duration_secs: settings.splash_duration_secs.clamp(0.5, 5.0),
        master_volume: settings.master_volume.clamp(0.0, 1.0),
        icon_file: exported_icon_name,
        engine_settings: exported_engine_settings,
        crowd,
    };
    let cfg_json = serde_json::to_string_pretty(&runtime_cfg)
        .map_err(|e| format!("Errore serializzazione config: {}", e))?;
    std::fs::write(export_dir.join("game.config.json"), cfg_json)
        .map_err(|e| format!("Errore scrittura game.config.json: {}", e))?;
    progress.lock().log(format!(
        "✓ Configurazione runtime scritta ({}x{}, {:?}, limite FPS {})",
        runtime_cfg.window_width,
        runtime_cfg.window_height,
        settings.window_mode,
        if runtime_cfg.frame_pacing.fps_cap == 0 {
            "Illimitati".to_string()
        } else {
            runtime_cfg.frame_pacing.fps_cap.to_string()
        }
    ));

    let bp_count = if settings.include_blueprints {
        let bp_json = serde_json::to_string_pretty(&blueprints)
            .map_err(|e| format!("Errore serializzazione Blueprints: {}", e))?;
        std::fs::write(export_dir.join("game.blueprints.json"), bp_json)
            .map_err(|e| format!("Errore scrittura game.blueprints.json: {}", e))?;
        progress.lock().log(format!(
            "✓ Blueprint compilati ed esportati ({})",
            blueprints.len()
        ));
        blueprints.len()
    } else {
        0
    };

    if let Some(tree) = hud {
        let ui_json = serde_json::to_string_pretty(tree)
            .map_err(|e| format!("Errore serializzazione UMG HUD: {}", e))?;
        std::fs::write(export_dir.join("game.ui.json"), ui_json)
            .map_err(|e| format!("Errore scrittura game.ui.json: {}", e))?;
        progress.lock().log(format!(
            "✓ HUD UMG esportato ({} widget)",
            tree.widgets.len()
        ));
    }

    if let Some(inv_tree) = inventory_hud {
        let inv_json = serde_json::to_string_pretty(inv_tree)
            .map_err(|e| format!("Errore serializzazione Inventario UMG: {}", e))?;
        std::fs::write(export_dir.join("game.inventory_ui.json"), inv_json)
            .map_err(|e| format!("Errore scrittura game.inventory_ui.json: {}", e))?;
        progress.lock().log(format!(
            "✓ Inventario del template esportato ({} widget — Tab / I)",
            inv_tree.widgets.len()
        ));
    }

    // Export Pre-Rendered Background Camera Zones & Plates if active in this level!
    #[cfg(feature = "plugin_prerendered_bg")]
    if let Some(ref pre) = proj.prerendered_bg {
        if pre.enabled && !pre.zones.is_empty() {
            pre.save_to_file(&export_dir.join("game.prerendered_zones.json"))
                .map_err(|e| format!("Errore esportazione zone pre-renderizzate: {}", e))?;
            let mut copied_plates = 0usize;
            for z in &pre.zones {
                for rel_opt in [
                    Some(z.background_plate_path.as_str()),
                    z.depth_mask_path.as_deref(),
                ]
                .into_iter()
                .flatten()
                {
                    let src = workspace_root.join(rel_opt);
                    if src.exists() {
                        let dst = export_dir.join(rel_opt);
                        if let Some(parent) = dst.parent() {
                            let _ = std::fs::create_dir_all(parent);
                        }
                        if std::fs::copy(&src, &dst).is_ok() {
                            copied_plates += 1;
                        }
                    }
                }
            }
            progress.lock().log(format!(
                "✓ Fondali Pre-Renderizzati GC esportati ({} inquadrature, {} tavole)",
                pre.zones.len(),
                copied_plates
            ));
        }
    }

    if settings.include_metasounds {
        let proj_ms = proj
            .project_content_dir
            .as_ref()
            .and_then(|c| c.parent())
            .map(|root| root.join("Saved/metasound_patches.json"))
            .filter(|p| p.exists());
        let ms_src = proj_ms.unwrap_or_else(|| workspace_root.join("metasound_patches.json"));
        if ms_src.exists() {
            let _ = std::fs::copy(&ms_src, export_dir.join("metasound_patches.json"));
            progress.lock().log("✓ MetaSound patches inclusi");
        }
    }

    // Step 3: Copy ONLY Runtime Assets Actually Used by This Project's Scene & Materials
    if settings.include_all_assets {
        {
            let mut p = progress.lock();
            p.status = ExportStatus::Running {
                progress: 0.38,
                stage: "Copia selettiva degli asset usati nella scena...".to_string(),
            };
        }
        let mut total_files = 0usize;
        let mut total_bytes = 0u64;

        let uses_remy = (world.find_by_name("Remy_Player").is_some()
            && engine_settings.camera_mode != GameplayCameraMode::FirstPerson)
            || world.entities.values().any(|e| {
                matches!(
                    e.class_name.as_str(),
                    "EnemyActor" | "NpcActor" | "CharacterActor"
                )
            });
        if uses_remy {
            let src = workspace_root.join("assets/characters/remy");
            let remy_src = if src.exists() {
                Some(src)
            } else {
                remy_dir.filter(|p| p.exists()).map(Path::to_path_buf)
            };
            if let Some(rsrc) = remy_src {
                if let Ok((f, b)) =
                    copy_character_runtime_dir(&rsrc, &export_dir.join("assets/characters/remy"))
                {
                    total_files += f;
                    total_bytes += b;
                    progress
                        .lock()
                        .log(format!("✓ Asset Remy inclusi ({} file)", f));
                }
            }
        }

        let uses_zombie = world
            .entities
            .values()
            .any(|e| e.class_name == "BP_ZombieEnemy" || e.name.starts_with("BP_ZombieEnemy"));
        if uses_zombie {
            let zsrc = workspace_root.join("assets/characters/zombie");
            if zsrc.exists() {
                if let Ok((f, b)) =
                    copy_character_runtime_dir(&zsrc, &export_dir.join("assets/characters/zombie"))
                {
                    total_files += f;
                    total_bytes += b;
                    progress
                        .lock()
                        .log(format!("✓ Asset Zombie inclusi ({} file)", f));
                }
            }
        }

        if let Some(ref content_src) = proj.project_content_dir {
            if content_src.exists() {
                if let Ok((f, b)) =
                    copy_project_content_dir(content_src, &export_dir.join("Content"))
                {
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

        if let Some(content) = proj.project_content_dir.as_deref() {
            package_urban_streaming(content, &export_dir)?;
            let clips = engine_assets::player_clips::selected(content)?;
            for rel in clips.values().collect::<std::collections::BTreeSet<_>>() {
                let src = engine_assets::player_clips::resolve_clip_source(content, rel)?;
                let dst = export_dir.join("Content/Animations").join(rel);
                std::fs::create_dir_all(dst.parent().ok_or("Invalid clip destination")?)
                    .map_err(|e| e.to_string())?;
                total_bytes += std::fs::copy(&src, dst).map_err(|e| e.to_string())?;
                total_files += 1;
            }
            // Copy GIS fused cartography/NavMesh & Saved/ui screens so Standalone has identical M50 data!
            if let Some(proj_root) = content.parent() {
                let saved_src = proj_root.join("Saved");
                let saved_dst = export_dir.join("Saved");
                for gis_file in ["gis_fused_navmesh.json", "gis_fused_pois.json"] {
                    let src = saved_src.join(gis_file);
                    if src.is_file() {
                        let _ = std::fs::create_dir_all(&saved_dst);
                        let _ = std::fs::copy(&src, saved_dst.join(gis_file));
                    }
                }
                let saved_ui_src = saved_src.join("ui");
                if saved_ui_src.is_dir() {
                    let _ = copy_project_content_dir(&saved_ui_src, &saved_dst.join("ui"));
                }
            }
        }
        // Every material serialized in the runtime library may be assigned later by a Blueprint
        // or a streamed district, including materials absent from the startup scene.
        let mut custom_tex_count = 0usize;
        for m in &mut materials {
            for tex_slot in [
                &mut m.albedo_texture,
                &mut m.normal_texture,
                &mut m.metallic_roughness_texture,
                &mut m.emissive_texture,
            ] {
                if let Some(tex_str) = tex_slot.clone() {
                    let requested = Path::new(&tex_str);
                    let project_path = proj
                        .project_content_dir
                        .as_deref()
                        .and_then(Path::parent)
                        .filter(|_| requested.is_relative())
                        .map(|dir| dir.join(requested));
                    let src_path = project_path
                        .filter(|p| p.is_file())
                        .or_else(|| {
                            relocated_project_texture(
                                requested,
                                proj.project_content_dir.as_deref(),
                            )
                        })
                        .or_else(|| requested.is_file().then(|| requested.to_path_buf()))
                        .or_else(|| engine_core::material_packs::resolve_engine_texture(requested));
                    if let Some(src_path) = src_path {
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
                            let copied = std::fs::copy(&src_path, &dst_path).map_err(|error| {
                                format!("{} -> {}: {error}", src_path.display(), dst_path.display())
                            })?;
                            total_files += 1;
                            total_bytes += copied;
                            custom_tex_count += 1;
                        }
                        *tex_slot = Some(rel_dst.to_string_lossy().replace('\\', "/"));
                    } else {
                        progress.lock().log(format!(
                            "Missing texture in material {}: {}",
                            m.name,
                            requested.display()
                        ));
                        *tex_slot = None;
                    }
                }
            }
        }
        if custom_tex_count > 0 {
            progress.lock().log(format!(
                "✓ Texture della scena copiate e rese portabili ({})",
                custom_tex_count
            ));
        }
        if !license_notices.is_empty() {
            let _ = std::fs::write(export_dir.join("THIRD_PARTY_NOTICES.txt"), license_notices);
            progress.lock().log("✓ THIRD_PARTY_NOTICES.txt generato.");
        }

        progress.lock().log(format!(
            "✓ Asset del progetto impacchettati: {} file ({:.1} MB)",
            total_files,
            total_bytes as f64 / (1024.0 * 1024.0)
        ));
    }

    // Write game.materials.json AFTER texture paths have been rewritten to portable relative paths
    let mats_json = serde_json::to_string_pretty(&materials)
        .map_err(|e| format!("Errore serializzazione materiali: {}", e))?;
    std::fs::write(export_dir.join("game.materials.json"), mats_json)
        .map_err(|e| format!("Errore scrittura game.materials.json: {}", e))?;
    progress
        .lock()
        .log(format!("✓ Materiali esportati ({})", materials.len()));

    let interactions_json = proj
        .material_interactions
        .to_json()
        .map_err(|e| format!("Errore serializzazione interazioni materiali: {}", e))?;
    std::fs::write(
        export_dir.join("game.material_interactions.json"),
        interactions_json,
    )
    .map_err(|e| format!("Errore scrittura game.material_interactions.json: {}", e))?;
    progress
        .lock()
        .log("✓ Matrice interazioni materiali esportata");

    // Step 4: Compile Standalone Vulkan 1.3 Runtime Executable (`engine-runtime.exe`)
    let target_root = std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .filter(|p| p.exists())
        .unwrap_or_else(|| workspace_root.join("target"));
    let target_exe = target_root
        .join(settings.build_profile.target_subdir())
        .join("engine-runtime.exe");

    let needs_compile = settings.compile_runtime_exe || !target_exe.exists();
    if needs_compile {
        {
            let mut p = progress.lock();
            p.status = ExportStatus::Running {
                progress: 0.52,
                stage: format!(
                    "Compilazione eseguibile Rust ({})...",
                    settings.build_profile.target_subdir()
                ),
            };
            p.log(format!(
                "Avvio `cargo build {} -p engine_runtime`...",
                if settings.build_profile.is_release() {
                    "--release"
                } else {
                    ""
                }
            ));
        }

        let cargo_bin = resolve_cargo_exe();
        let mut cmd = Command::new(&cargo_bin);
        cmd.current_dir(workspace_root).arg("build");
        match settings.build_profile {
            BuildProfile::Shipping => {
                cmd.args(["--profile", "shipping"]);
            }
            BuildProfile::Development => {
                cmd.arg("--release");
            }
            BuildProfile::Debug => {}
        }
        cmd.args(["-p", "engine_runtime"]);
        // Compile-time & package-level plugin isolation (Mandato 11 P6):
        // only include optional plugin crates when the packaged project actually uses them.
        let mut enabled_features: Vec<&str> = Vec::new();
        if project_template == "SurvivalHorror" {
            enabled_features.push("plugin_survival_horror");
        }
        if export_dir.join("game.prerendered_zones.json").exists() {
            enabled_features.push("plugin_prerendered_bg");
        }
        cmd.arg("--no-default-features");
        if !enabled_features.is_empty() {
            cmd.args(["--features", &enabled_features.join(",")]);
        }
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());

        let mut child = cmd.spawn().map_err(|e| {
            format!(
                "Impossibile avviare cargo ({}): {}. Verifica che Rust sia installato.",
                cargo_bin.display(),
                e
            )
        })?;

        if let Some(stderr) = child.stderr.take() {
            let reader = BufReader::new(stderr);
            let mut step_p: f32 = 0.55;
            for line in reader.lines().map_while(Result::ok) {
                let trimmed = line.trim();
                if !trimmed.is_empty() {
                    step_p = (step_p + 0.015).min(0.84);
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
        progress
            .lock()
            .log("✓ Compilazione Rust completata con successo!");
    }

    // Step 5: Bundle compiled .exe + LEGGIMI.txt + optional manifest.json
    {
        let mut p = progress.lock();
        p.status = ExportStatus::Running {
            progress: 0.88,
            stage: format!(
                "Creazione {}...",
                exe_path.file_name().unwrap_or_default().to_string_lossy()
            ),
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
         Autore: {studio}\r\n\
         {desc}\r\n\
         ========================================\r\n\
         Esportato con RedDragonEngine (Rust + Vulkan 1.3)\r\n\
         Template: {tpl} | Profilo: {prof}\r\n\r\n\
         Avvio: fai doppio clic su {exe}\r\n\
         Comandi:\r\n\
         - WASD: Movimento\r\n\
         - Mouse: Visuale\r\n\
         - Shift: Corsa | Spazio: Salto\r\n\
         {inv}\
         - F11: Schermo intero / Finestra\r\n\
         - ESC: Chiudi menu / Esci dal gioco\r\n",
        title = settings.game_name,
        ver = settings.version,
        studio = settings.company_name,
        desc = settings.description,
        tpl = project_template,
        prof = settings.build_profile.label(),
        exe = exe_path.file_name().unwrap_or_default().to_string_lossy(),
        inv = inv_line,
    );
    let _ = std::fs::write(export_dir.join("LEGGIMI.txt"), readme);

    let mut entries = Vec::new();
    collect_manifest_entries(&export_dir, &export_dir, &mut entries);
    entries.sort_by(|a, b| a.path.cmp(&b.path));
    let file_count = entries.len();
    let total_bytes: u64 = entries.iter().map(|e| e.bytes).sum();

    if settings.generate_manifest {
        let mut category_breakdown: BTreeMap<String, u64> = BTreeMap::new();
        for entry in &entries {
            let cat = if entry.path.ends_with(".exe") {
                "executable"
            } else if entry.path.contains("/Cooked/")
                || entry.path.ends_with(".emesh")
                || entry.path.ends_with(".etex")
            {
                "cooked_assets"
            } else if entry.path.starts_with("Content/") || entry.path.starts_with("assets/") {
                "content"
            } else if entry.path.ends_with(".json") {
                "metadata_and_scenes"
            } else {
                "other"
            };
            *category_breakdown.entry(cat.to_string()).or_insert(0) += entry.bytes;
        }
        let manifest = BuildManifest {
            game_name: settings.game_name.clone(),
            version: settings.version.clone(),
            company_name: settings.company_name.clone(),
            description: settings.description.clone(),
            project_template: project_template.to_string(),
            build_profile: format!("{:?}", settings.build_profile),
            executable: exe_path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string(),
            total_files: file_count,
            total_bytes,
            category_breakdown,
            files: entries,
        };
        if let Ok(json) = serde_json::to_string_pretty(&manifest) {
            let _ = std::fs::write(export_dir.join("manifest.json"), json);
            progress.lock().log("✓ Build manifest.json generato");
        }
    }

    // Step 6: Optional Distributable `.zip` Archive via PowerShell Compress-Archive
    let mut zip_created: Option<PathBuf> = None;
    if settings.create_zip_archive {
        let zip_path = settings.final_zip_path();
        {
            let mut p = progress.lock();
            p.status = ExportStatus::Running {
                progress: 0.94,
                stage: format!(
                    "Creazione archivio {}...",
                    zip_path.file_name().unwrap_or_default().to_string_lossy()
                ),
            };
        }
        let src_esc = export_dir.to_string_lossy().replace('\'', "''");
        let dst_esc = zip_path.to_string_lossy().replace('\'', "''");
        let script =
            format!("Compress-Archive -Path '{src_esc}' -DestinationPath '{dst_esc}' -Force");
        match Command::new("powershell")
            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &script])
            .status()
        {
            Ok(st) if st.success() && zip_path.exists() => {
                let zmb = std::fs::metadata(&zip_path)
                    .map(|m| m.len() as f64 / (1024.0 * 1024.0))
                    .unwrap_or(0.0);
                progress.lock().log(format!(
                    "✓ Archivio ZIP pronto: {} ({:.1} MB)",
                    zip_path.display(),
                    zmb
                ));
                zip_created = Some(zip_path);
            }
            _ => {
                progress
                    .lock()
                    .log("⚠ Creazione archivio ZIP non riuscita (la cartella del gioco è comunque pronta).");
            }
        }
    }

    if settings.open_folder_after_export {
        open_folder_in_explorer(&export_dir);
    }
    if settings.launch_after_export {
        let _ = launch_exported_exe(&exe_path);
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
        zip_path: zip_created,
        total_bytes,
        file_count,
        blueprint_count: bp_count,
        material_count: materials.len(),
    };
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_scripting::{BlueprintEventGraph, BlueprintNodeKind};

    #[test]
    fn dragonvault_import_and_export_recovers_moved_pack_maps_in_another_project() {
        use engine_assets::dragonvault::{open_default_dragonvault, VaultQuery};
        use engine_core::project::ProjectManifest;
        use engine_core::world::{Entity, EntityId};
        let parent = std::env::temp_dir().join(format!("rde-vault-export-{}", EntityId::new_v4()));
        let mut project = ProjectManifest::new("SeparateProject", "Empty");
        project.custom_root_dir = Some(parent.join("project"));
        project.init_on_disk().unwrap();
        let index = open_default_dragonvault(Some(&project.content_dir())).unwrap();
        let matches = index.search(&VaultQuery {
            tags: vec!["pbr_material_pack".into()],
            content_type: Some("material".into()),
            limit: 1,
            ..Default::default()
        });
        let meta = matches.items.first().unwrap();
        assert_eq!(meta.dependencies.len(), 3);
        let material = engine_assets::dragonvault_materials::import_into_project(meta, &project)
            .unwrap()
            .unwrap();
        let file = project
            .saved_dir()
            .join("materials")
            .join(format!("{}.mat.json", material.name));
        let mut saved: Material = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
        let packed = saved.metallic_roughness_texture.as_ref().unwrap();
        assert!(Path::new(packed).is_relative() && project.project_dir().join(packed).is_file());
        saved.albedo_texture = Some(format!("PreviousEngine/{}", saved.albedo_texture.unwrap()));
        let mut world = World::new("Test");
        world.spawn(Entity::new("TestMesh").with_mesh("cube", &material.name));
        let settings = ExportSettings {
            output_parent_dir: parent.join("exports").to_string_lossy().into_owned(),
            compile_runtime_exe: false,
            open_folder_after_export: false,
            ..Default::default()
        };
        // Supply a local executable to exercise the normal bundling step without compiling or launching a second process.
        let runtime_dir = parent
            .join("target")
            .join(settings.build_profile.target_subdir());
        std::fs::create_dir_all(&runtime_dir).unwrap();
        std::fs::write(runtime_dir.join("engine-runtime.exe"), b"fixture").unwrap();
        let context = ExportProjectContext {
            project_template: "Empty".into(),
            project_content_dir: Some(project.content_dir()),
            engine_settings: Default::default(),
            material_interactions: Default::default(),
            active_widget_name: String::new(),
            remy_dir: None,
            #[cfg(feature = "plugin_prerendered_bg")]
            prerendered_bg: None,
        };
        run_export_worker(
            &settings,
            &context,
            &parent,
            &world,
            vec![saved],
            Default::default(),
            Default::default(),
            None,
            None,
            "",
            &Arc::new(Mutex::new(ExportProgress::default())),
        )
        .unwrap();
        let output = settings.final_export_dir();
        let bundled: Vec<Material> =
            serde_json::from_slice(&std::fs::read(output.join("game.materials.json")).unwrap())
                .unwrap();
        let exported = &bundled[0];
        for (src, dest) in [
            (&material.albedo_texture, &exported.albedo_texture),
            (&material.normal_texture, &exported.normal_texture),
            (
                &material.metallic_roughness_texture,
                &exported.metallic_roughness_texture,
            ),
        ] {
            let dest = Path::new(dest.as_deref().unwrap());
            assert!(dest.is_relative());
            assert_eq!(
                std::fs::read(src.as_deref().unwrap()).unwrap(),
                std::fs::read(output.join(dest)).unwrap()
            );
        }
        std::fs::remove_dir_all(parent).unwrap();
    }

    #[test]
    fn invalid_nested_blueprint_preserves_existing_export() {
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let parent =
            std::env::temp_dir().join(format!("rde-export-{}-{timestamp}", std::process::id()));
        let settings = ExportSettings {
            output_parent_dir: parent.to_string_lossy().into_owned(),
            clean_output_dir: true,
            ..ExportSettings::default()
        };
        let output = settings.final_export_dir();
        std::fs::create_dir_all(&output).unwrap();
        let previous = output.join("previous-build");
        std::fs::write(&previous, "previous build").unwrap();

        let project = ExportProjectContext {
            project_template: String::new(),
            project_content_dir: None,
            engine_settings: EngineSettings::default(),
            material_interactions: MaterialInteractionMatrix::default(),
            active_widget_name: String::new(),
            remy_dir: None,
            #[cfg(feature = "plugin_prerendered_bg")]
            prerendered_bg: None,
        };
        let mut graph = BlueprintGraph::new("Main");
        let mut nested = BlueprintGraph::new("Nested");
        nested.add_node(
            "Missing",
            [0.0; 2],
            BlueprintNodeKind::CallFunction {
                function_name: "Missing".into(),
            },
        );
        graph.extra_graphs.push(BlueprintEventGraph {
            name: "Nested".into(),
            graph: Box::new(nested),
        });
        let progress = Arc::new(Mutex::new(ExportProgress::default()));

        let result = run_export_worker(
            &settings,
            &project,
            &parent,
            &World::new("Test"),
            Vec::new(),
            BTreeMap::new(),
            BTreeMap::from([(graph.name.clone(), graph)]),
            None,
            None,
            "",
            &progress,
        );
        let preserved = std::fs::read_to_string(previous);
        std::fs::remove_dir_all(parent).unwrap();

        assert!(result.unwrap_err().contains("compilazione Blueprint"));
        assert_eq!(preserved.unwrap(), "previous build");
        assert!(progress
            .lock()
            .logs
            .iter()
            .any(|log| log.contains("Main / event_graph Nested") && log.contains("Missing")));
    }
}
