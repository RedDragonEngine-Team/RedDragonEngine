use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

/// Only explicitly selected clips may cross the editor/runtime package boundary.
pub fn selected(content: &Path) -> Result<BTreeMap<String, PathBuf>, String> {
    let manifest = content.join("Data/player_clips.json");
    if !manifest.exists() {
        return Ok(BTreeMap::new());
    }
    let bytes = std::fs::read(&manifest).map_err(|e| e.to_string())?;
    let clips: BTreeMap<String, PathBuf> =
        serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", manifest.display()))?;
    let root = content
        .join("Animations")
        .canonicalize()
        .map_err(|e| e.to_string())?;
    for (tag, path) in &clips {
        if tag.trim().is_empty()
            || !path.components().all(|c| matches!(c, Component::Normal(_)))
            || !path
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("fbx"))
        {
            return Err(format!("Invalid animation entry {tag}: {}", path.display()));
        }
        let file = root
            .join(path)
            .canonicalize()
            .map_err(|e| format!("{}: {e}", path.display()))?;
        if !file.starts_with(&root) || !file.is_file() {
            return Err(format!("Invalid animation source {}", path.display()));
        }
    }
    Ok(clips)
}
