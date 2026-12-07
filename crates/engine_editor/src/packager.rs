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
    window_width: u32,
    window_height: u32,
    fullscreen: bool,
    vsync: bool,
    lock_cursor: bool,
    show_fps_overlay: bool,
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

/// Copies a directory recursively while skipping oversized raw `.fbx` source files not used at runtime.
fn copy_runtime_assets_dir(src: &Path, dst: &Path) -> std::io::Result<(usize, u64)> {
    std::fs::create_dir_all(dst)?;
    let mut files = 0usize;
    let mut bytes = 0u64;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let path = entry.path();
        let ty = entry.file_type()?;
        let to = dst.join(entry.file_name());
        if ty.is_dir() {
            let (f, b) = copy_runtime_assets_dir(&path, &to)?;
            files += f;
            bytes += b;
        } else {
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_ascii_lowercase())
                .unwrap_or_default();
            // Skip raw FBX editor source files (runtime uses optimized .glb + .png/.wav/.json)
            if ext == "fbx" {
                continue;
            }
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

/// Snapshots the active editor project and launches a non-blocking background thread that
/// exports all game data, compiles `engine_runtime` into `<GameName>.exe`, and bundles assets.
pub fn start_async_export(
    settings: ExportSettings,
    ctx: &EngineContext,
    blueprints: &BlueprintLibrary,
    ui_widgets: &BTreeMap<String, UiTree>,
    active_widget_name: &str,
    remy_dir: Option<PathBuf>,
) -> SharedExportProgress {
    let progress = Arc::new(Mutex::new(ExportProgress {
        status: ExportStatus::Running {
            progress: 0.05,
            stage: "Preparazione snapshot del progetto...".to_string(),
        },
        logs: vec![format!(
            "Avvio esportazione '{}' v{} ({})",
            settings.game_name,
            settings.version,
            settings.build_profile.label()
        )],
    }));

    // Snapshot data on the UI thread before spawning the worker
    let world_snap: World = ctx.world.read().clone();
    let materials_snap: Vec<Material> = ctx.materials.read().list().into_iter().cloned().collect();
    let blueprints_snap: BTreeMap<String, BlueprintGraph> = blueprints.graphs.clone();
    let hud_snap: Option<UiTree> = ui_widgets
        .get(active_widget_name)
        .or_else(|| ui_widgets.values().next())
        .cloned();
    let workspace_root = resolve_workspace_root();

    let progress_bg = Arc::clone(&progress);
    std::thread::spawn(move || {
        let res = run_export_worker(
            &settings,
            &workspace_root,
            &world_snap,
            &materials_snap,
            blueprints_snap,
            hud_snap.as_ref(),
            remy_dir.as_deref(),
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
    workspace_root: &Path,
    world: &World,
    materials: &[Material],
    mut blueprints: BTreeMap<String, BlueprintGraph>,
    hud: Option<&UiTree>,
    remy_dir: Option<&Path>,
    progress: &SharedExportProgress,
) -> Result<(), String> {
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

    let mats_json = serde_json::to_string_pretty(materials)
        .map_err(|e| format!("Errore serializzazione materiali: {}", e))?;
    std::fs::write(export_dir.join("game.materials.json"), mats_json)
        .map_err(|e| format!("Errore scrittura game.materials.json: {}", e))?;
    progress
        .lock()
        .log(format!("✓ Materiali esportati ({})", materials.len()));

    let runtime_cfg = ExportedRuntimeConfig {
        game_title: settings.game_name.clone(),
        version: settings.version.clone(),
        window_width: settings.window_width.max(640),
        window_height: settings.window_height.max(360),
        fullscreen: settings.fullscreen,
        vsync: settings.vsync,
        lock_cursor: settings.lock_cursor,
        show_fps_overlay: settings.show_fps_overlay,
    };
    let cfg_json = serde_json::to_string_pretty(&runtime_cfg)
        .map_err(|e| format!("Errore serializzazione config: {}", e))?;
    std::fs::write(export_dir.join("game.config.json"), cfg_json)
        .map_err(|e| format!("Errore scrittura game.config.json: {}", e))?;
    progress.lock().log(format!(
        "✓ Configurazione runtime scritta ({}x{}, fullscreen={})",
        runtime_cfg.window_width, runtime_cfg.window_height, runtime_cfg.fullscreen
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

    // Export MetaSound patches if present in workspace
    let ms_src = workspace_root.join("metasound_patches.json");
    if ms_src.exists() {
        let _ = std::fs::copy(&ms_src, export_dir.join("metasound_patches.json"));
        progress.lock().log("✓ MetaSound patches copiati");
    }

    // Step 3: Copy Runtime Assets
    if settings.include_all_assets {
        {
            let mut p = progress.lock();
            p.status = ExportStatus::Running {
                progress: 0.42,
                stage: "Copia asset di gioco (personaggi, texture, audio)...".to_string(),
            };
        }
        let assets_src = workspace_root.join("assets");
        if assets_src.exists() {
            match copy_runtime_assets_dir(&assets_src, &export_dir.join("assets")) {
                Ok((f, b)) => {
                    progress.lock().log(format!(
                        "✓ Asset copiati: {} file ({:.1} MB)",
                        f,
                        b as f64 / (1024.0 * 1024.0)
                    ));
                }
                Err(e) => {
                    progress.lock().log(format!("⚠ Avviso copia assets/: {}", e));
                }
            }
        } else if let Some(rdir) = remy_dir {
            if rdir.exists() {
                let _ = copy_runtime_assets_dir(rdir, &export_dir.join("assets/characters/remy"));
                progress.lock().log("✓ Asset personaggio Remy copiati");
            }
        }
    }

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

    let readme = format!(
        "{title} v{ver}\r\n\
         ========================================\r\n\
         Esportato con RedDragonEngine (Rust + Vulkan 1.3)\r\n\r\n\
         Avvio: fai doppio clic su {exe}\r\n\
         Comandi:\r\n\
         - WASD: Movimento\r\n\
         - Mouse: Visuale\r\n\
         - Shift: Corsa | Spazio: Salto\r\n\
         - F11: Schermo intero / Finestra\r\n\
         - ESC: Esci dal gioco\r\n",
        title = settings.game_name,
        ver = settings.version,
        exe = exe_path.file_name().unwrap_or_default().to_string_lossy(),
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
