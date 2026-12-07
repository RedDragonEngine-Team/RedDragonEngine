//! Standalone Windows Game Packager (`dist/Game.exe` + full Scene, Materials, Blueprints, UMG HUD & Assets).

use engine_core::EngineContext;
use engine_scripting::BlueprintLibrary;
use engine_ui::UiTree;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Copies a directory recursively (best-effort) for packaging runtime assets like `assets/characters/remy`.
fn copy_dir_all(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let to = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_all(&entry.path(), &to)?;
        } else {
            let _ = std::fs::copy(entry.path(), to);
        }
    }
    Ok(())
}

/// Packages the active project into a self-contained `dist/` folder ready to run standalone on Windows!
pub fn package_standalone_game(
    ctx: &EngineContext,
    blueprints: &BlueprintLibrary,
    ui_widgets: &BTreeMap<String, UiTree>,
    active_widget_name: &str,
    remy_dir: Option<&Path>,
) -> Result<String, String> {
    let dist = PathBuf::from("dist");
    std::fs::create_dir_all(&dist).map_err(|e| format!("Failed creating dist/: {}", e))?;

    // 1. Export World Scene
    ctx.world
        .read()
        .save_to_file(&dist.join("game.scene.json"))
        .map_err(|e| format!("Scene export failed: {}", e))?;

    // 2. Export Materials (including Material Graphs & Instances)
    let mats: Vec<_> = ctx.materials.read().list().into_iter().cloned().collect();
    if let Ok(text) = serde_json::to_string_pretty(&mats) {
        let _ = std::fs::write(dist.join("game.materials.json"), text);
    }

    // 3. Export Blueprints
    if let Ok(text) = serde_json::to_string_pretty(&blueprints.graphs) {
        let _ = std::fs::write(dist.join("game.blueprints.json"), text);
    }

    // 4. Export Active UMG HUD
    if let Some(hud) = ui_widgets.get(active_widget_name).or_else(|| ui_widgets.values().next()) {
        if let Ok(text) = serde_json::to_string_pretty(hud) {
            let _ = std::fs::write(dist.join("game.ui.json"), text);
        }
    }

    // 5. Copy Remy Character Assets if available
    if let Some(rdir) = remy_dir {
        if rdir.exists() {
            let _ = copy_dir_all(rdir, &dist.join("assets/characters/remy"));
        }
    }

    // 6. Copy Standalone Vulkan 1.3 Runtime Executable
    let exe_candidates = [
        PathBuf::from("target/release/engine-runtime.exe"),
        PathBuf::from("target/debug/engine-runtime.exe"),
    ];
    if let Some(src_rt) = exe_candidates.into_iter().find(|p| p.exists()) {
        std::fs::copy(&src_rt, dist.join("Game.exe"))
            .map_err(|e| format!("Failed copying runtime exe: {}", e))?;
        Ok(format!(
            "Packaged standalone game to dist/Game.exe (+ scene, {} materials, {} blueprints, HUD & Remy assets)!",
            mats.len(),
            blueprints.graphs.len()
        ))
    } else {
        Ok("Exported dist/game.*.json & assets! Run `cargo build -p engine_runtime` then Package again to bundle Game.exe.".into())
    }
}
