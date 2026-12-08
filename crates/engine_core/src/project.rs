//! Real On-Disk Project System (UE5 `.uproject`-style `projects/<Name>/<Name>.eproj.json`).
//! Manages creating projects on disk, scanning existing projects, and managing real dynamic
//! `Content/` folders (no hardcoded folder lists).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub const PROJECTS_ROOT: &str = "projects";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectManifest {
    pub name: String,
    pub template: String,
    pub retro_ps1: bool,
    pub level_name: String,
    pub created_at: DateTime<Utc>,
    pub last_saved_at: DateTime<Utc>,
    /// Custom UE5 folder tint colors (`folder_name -> [r, g, b]`).
    #[serde(default)]
    pub folder_colors: HashMap<String, [u8; 3]>,
    /// Favorited Content Browser folders.
    #[serde(default)]
    pub favorite_folders: Vec<String>,
    /// Optional custom root directory when opened via "Browse..." outside `projects/<Name>`.
    #[serde(skip)]
    pub custom_root_dir: Option<PathBuf>,
}

impl ProjectManifest {
    pub fn new(name: impl Into<String>, template: impl Into<String>, retro_ps1: bool) -> Self {
        let name = sanitize_name(&name.into());
        let now = Utc::now();
        Self {
            level_name: format!("{}_Main", name),
            name,
            template: template.into(),
            retro_ps1,
            created_at: now,
            last_saved_at: now,
            folder_colors: HashMap::new(),
            favorite_folders: Vec::new(),
            custom_root_dir: None,
        }
    }

    pub fn project_dir(&self) -> PathBuf {
        if let Some(dir) = &self.custom_root_dir {
            dir.clone()
        } else {
            Path::new(PROJECTS_ROOT).join(&self.name)
        }
    }

    pub fn content_dir(&self) -> PathBuf {
        self.project_dir().join("Content")
    }

    pub fn saved_dir(&self) -> PathBuf {
        self.project_dir().join("Saved")
    }

    pub fn manifest_path(&self) -> PathBuf {
        self.project_dir().join(format!("{}.eproj.json", self.name))
    }

    pub fn scene_path(&self) -> PathBuf {
        self.saved_dir().join("main.scene.json")
    }

    pub fn classes_path(&self) -> PathBuf {
        self.saved_dir().join("classes.json")
    }

    /// Creates the project directory structure (`projects/<Name>/Content`, `Saved`, and manifest).
    pub fn init_on_disk(&mut self) -> anyhow::Result<()> {
        std::fs::create_dir_all(self.content_dir())?;
        std::fs::create_dir_all(self.saved_dir())?;
        self.save_manifest()
    }

    pub fn save_manifest(&mut self) -> anyhow::Result<()> {
        self.last_saved_at = Utc::now();
        std::fs::create_dir_all(self.project_dir())?;
        let json = serde_json::to_string_pretty(self)?;
        std::fs::write(self.manifest_path(), json)?;
        Ok(())
    }

    pub fn load_from_manifest_file(manifest_file: &Path) -> anyhow::Result<Self> {
        let text = std::fs::read_to_string(manifest_file)?;
        let mut m: Self = serde_json::from_str(&text)?;
        if let Some(parent) = manifest_file.parent() {
            m.custom_root_dir = Some(parent.to_path_buf());
        }
        Ok(m)
    }

    pub fn load_from_dir(dir: &Path) -> anyhow::Result<Self> {
        for entry in std::fs::read_dir(dir)? {
            let path = entry?.path();
            if let Some(fname) = path.file_name().and_then(|s| s.to_str()) {
                if fname.ends_with(".eproj.json") {
                    return Self::load_from_manifest_file(&path);
                }
            }
        }
        anyhow::bail!("No .eproj.json manifest found in {:?}", dir)
    }

    /// Scans `projects/` and returns all existing saved projects sorted by most recently saved.
    pub fn list_existing_projects() -> Vec<ProjectManifest> {
        let root = Path::new(PROJECTS_ROOT);
        let Ok(entries) = std::fs::read_dir(root) else {
            return Vec::new();
        };
        let mut list = Vec::new();
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                if let Ok(m) = Self::load_from_dir(&p) {
                    list.push(m);
                }
            }
        }
        list.sort_by_key(|a| std::cmp::Reverse(a.last_saved_at));
        list
    }

    /// Lists ALL dynamic user-created folders recursively inside `projects/<Name>/Content/`
    /// as canonical `/`-separated relative paths (e.g. `"Characters"`, `"Characters/Enemies"`).
    pub fn list_content_folders(&self) -> Vec<String> {
        let root = self.content_dir();
        let mut folders = Vec::new();
        collect_folders_recursive(&root, "", &mut folders);
        folders.sort();
        folders
    }

    /// Lists ONLY the direct child subfolders of `parent_rel` (pass `""` or `"All Content"` for root).
    pub fn list_child_folders(&self, parent_rel: &str) -> Vec<String> {
        let parent_clean = if parent_rel.is_empty() || parent_rel == "All Content" {
            String::new()
        } else {
            sanitize_rel_folder_path(parent_rel)
        };
        let target_dir = if parent_clean.is_empty() {
            self.content_dir()
        } else {
            self.content_dir().join(&parent_clean)
        };
        let Ok(entries) = std::fs::read_dir(&target_dir) else {
            return Vec::new();
        };
        let mut children = Vec::new();
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                if let Some(name) = p.file_name().and_then(|s| s.to_str()) {
                    let rel = if parent_clean.is_empty() {
                        name.to_string()
                    } else {
                        format!("{}/{}", parent_clean, name)
                    };
                    children.push(rel);
                }
            }
        }
        children.sort();
        children
    }

    /// Creates a new folder (or deeply nested path like `"Characters/Enemies/Bosses"`) inside `Content/`.
    pub fn create_content_folder(&self, folder_path: &str) -> anyhow::Result<String> {
        let clean = sanitize_rel_folder_path(folder_path);
        if clean.is_empty() {
            anyhow::bail!("Folder name cannot be empty");
        }
        std::fs::create_dir_all(self.content_dir().join(&clean))?;
        Ok(clean)
    }

    /// Creates one or more folders inside `parent_rel` (supports comma-separated batch names and nested `A/B` paths!).
    pub fn create_subfolders_batch(&self, parent_rel: &str, raw_spec: &str) -> anyhow::Result<Vec<String>> {
        let parent_clean = if parent_rel.is_empty() || parent_rel == "All Content" {
            String::new()
        } else {
            sanitize_rel_folder_path(parent_rel)
        };
        let mut created = Vec::new();
        for part in raw_spec.split(',') {
            let sub = sanitize_rel_folder_path(part);
            if sub.is_empty() {
                continue;
            }
            let full_rel = if parent_clean.is_empty() {
                sub
            } else {
                format!("{}/{}", parent_clean, sub)
            };
            std::fs::create_dir_all(self.content_dir().join(&full_rel))?;
            created.push(full_rel);
        }
        if created.is_empty() {
            anyhow::bail!("Folder name cannot be empty");
        }
        Ok(created)
    }

    /// Renames a folder (or nested subfolder) inside `Content/` on disk and cascades color/favorite metadata
    /// to the folder and all of its nested descendants.
    pub fn rename_content_folder(&mut self, old_rel: &str, new_name_or_path: &str) -> anyhow::Result<String> {
        let old_clean = sanitize_rel_folder_path(old_rel);
        let new_input = sanitize_rel_folder_path(new_name_or_path);
        if old_clean.is_empty() || new_input.is_empty() {
            return Ok(old_clean);
        }
        // If new input has no '/', keep the same parent directory and rename only the leaf segment.
        let new_clean = if !new_input.contains('/') {
            if let Some((parent, _)) = old_clean.rsplit_once('/') {
                format!("{}/{}", parent, new_input)
            } else {
                new_input
            }
        } else {
            new_input
        };
        if old_clean == new_clean {
            return Ok(old_clean);
        }
        let src = self.content_dir().join(&old_clean);
        let dst = self.content_dir().join(&new_clean);
        if !src.exists() {
            anyhow::bail!("Folder '{}' does not exist", old_clean);
        }
        if dst.exists() {
            anyhow::bail!("Folder '{}' already exists", new_clean);
        }
        if let Some(parent) = dst.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::rename(&src, &dst)?;

        // Cascade folder_colors for self + descendants
        let old_prefix = format!("{}/", old_clean);
        let new_prefix = format!("{}/", new_clean);
        let keys: Vec<String> = self
            .folder_colors
            .keys()
            .filter(|k| *k == &old_clean || k.starts_with(&old_prefix))
            .cloned()
            .collect();
        for k in keys {
            if let Some(col) = self.folder_colors.remove(&k) {
                let updated = if k == old_clean {
                    new_clean.clone()
                } else {
                    format!("{}{}", new_prefix, &k[old_prefix.len()..])
                };
                self.folder_colors.insert(updated, col);
            }
        }
        for fav in &mut self.favorite_folders {
            if *fav == old_clean {
                *fav = new_clean.clone();
            } else if fav.starts_with(&old_prefix) {
                *fav = format!("{}{}", new_prefix, &fav[old_prefix.len()..]);
            }
        }
        Ok(new_clean)
    }

    /// Deletes a folder (and any nested subfolders) inside `Content/` and cleans color/favorite metadata.
    pub fn delete_content_folder(&mut self, folder_rel: &str) -> anyhow::Result<()> {
        let clean = sanitize_rel_folder_path(folder_rel);
        if clean.is_empty() {
            return Ok(());
        }
        let target = self.content_dir().join(&clean);
        if target.exists() && target.is_dir() {
            std::fs::remove_dir_all(target)?;
        }
        let prefix = format!("{}/", clean);
        self.folder_colors.retain(|k, _| k != &clean && !k.starts_with(&prefix));
        self.favorite_folders.retain(|f| f != &clean && !f.starts_with(&prefix));
        Ok(())
    }
}

fn collect_folders_recursive(dir: &Path, prefix: &str, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut subdirs: Vec<(String, PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            if let Some(name) = p.file_name().and_then(|s| s.to_str()) {
                subdirs.push((name.to_string(), p));
            }
        }
    }
    subdirs.sort_by(|a, b| a.0.cmp(&b.0));
    for (name, path) in subdirs {
        let rel = if prefix.is_empty() {
            name
        } else {
            format!("{}/{}", prefix, name)
        };
        out.push(rel.clone());
        collect_folders_recursive(&path, &rel, out);
    }
}

/// Sanitizes a relative nested folder path (e.g. `"Characters/Enemies\\Bosses"` -> `"Characters/Enemies/Bosses"`).
/// Blocks path traversal (`..`, `.`) and invalid filesystem characters.
pub fn sanitize_rel_folder_path(raw: &str) -> String {
    let mut segs = Vec::new();
    for seg in raw.split(['/', '\\']) {
        let trimmed = seg.trim();
        if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
            continue;
        }
        let clean_seg: String = trimmed
            .chars()
            .map(|c| if c.is_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
            .collect();
        if !clean_seg.is_empty() {
            segs.push(clean_seg);
        }
    }
    segs.join("/")
}

pub fn sanitize_name(raw: &str) -> String {
    let s: String = raw
        .trim()
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
        .collect();
    if s.is_empty() {
        "MyProject".into()
    } else {
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_project_manifest_and_dynamic_folders() {
        let mut proj = ProjectManifest::new("TestUnitProj_Tmp", "Blank", false);
        let dir = proj.project_dir();
        let _ = std::fs::remove_dir_all(&dir);

        proj.init_on_disk().unwrap();
        assert!(proj.list_content_folders().is_empty(), "Blank project Content/ must start completely empty");

        proj.create_content_folder("MyCharacters").unwrap();
        proj.create_content_folder("MyBlueprints").unwrap();
        // Nested subfolders + batch creation
        let batch = proj.create_subfolders_batch("MyCharacters", "Enemies/Zombies, Heroes").unwrap();
        assert_eq!(batch, vec!["MyCharacters/Enemies/Zombies", "MyCharacters/Heroes"]);
        assert_eq!(proj.list_child_folders("MyCharacters"), vec!["MyCharacters/Enemies", "MyCharacters/Heroes"]);

        proj.folder_colors.insert("MyCharacters".into(), [40, 140, 235]);
        proj.folder_colors.insert("MyCharacters/Enemies/Zombies".into(), [220, 68, 68]);
        proj.favorite_folders.push("MyCharacters".into());
        proj.favorite_folders.push("MyCharacters/Heroes".into());

        let renamed = proj.rename_content_folder("MyCharacters", "Actors").unwrap();
        assert_eq!(renamed, "Actors");
        assert!(proj.folder_colors.contains_key("Actors"));
        assert!(proj.folder_colors.contains_key("Actors/Enemies/Zombies"));
        assert!(proj.favorite_folders.contains(&"Actors".to_string()));
        assert!(proj.favorite_folders.contains(&"Actors/Heroes".to_string()));

        let folders = proj.list_content_folders();
        assert!(folders.contains(&"Actors".to_string()));
        assert!(folders.contains(&"Actors/Enemies".to_string()));
        assert!(folders.contains(&"Actors/Enemies/Zombies".to_string()));
        assert!(folders.contains(&"Actors/Heroes".to_string()));
        assert!(folders.contains(&"MyBlueprints".to_string()));

        proj.delete_content_folder("Actors/Enemies").unwrap();
        assert!(!proj.folder_colors.contains_key("Actors/Enemies/Zombies"));

        let reloaded = ProjectManifest::load_from_dir(&dir).unwrap();
        assert_eq!(reloaded.name, "TestUnitProj_Tmp");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
