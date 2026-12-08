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

    /// Lists all dynamic user-created folders inside `projects/<Name>/Content/` (sorted alphabetically).
    pub fn list_content_folders(&self) -> Vec<String> {
        let Ok(entries) = std::fs::read_dir(self.content_dir()) else {
            return Vec::new();
        };
        let mut folders = Vec::new();
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                if let Some(name) = p.file_name().and_then(|s| s.to_str()) {
                    folders.push(name.to_string());
                }
            }
        }
        folders.sort();
        folders
    }

    /// Creates a new folder inside `projects/<Name>/Content/<folder_name>`.
    pub fn create_content_folder(&self, folder_name: &str) -> anyhow::Result<String> {
        let clean = sanitize_name(folder_name);
        if clean.is_empty() {
            anyhow::bail!("Folder name cannot be empty");
        }
        std::fs::create_dir_all(self.content_dir().join(&clean))?;
        Ok(clean)
    }

    /// Renames a folder inside `projects/<Name>/Content/` on disk and updates color/favorite metadata.
    pub fn rename_content_folder(&mut self, old_name: &str, new_name: &str) -> anyhow::Result<String> {
        let old_clean = sanitize_name(old_name);
        let new_clean = sanitize_name(new_name);
        if new_clean.is_empty() || old_clean == new_clean {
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
        std::fs::rename(&src, &dst)?;
        if let Some(col) = self.folder_colors.remove(&old_clean) {
            self.folder_colors.insert(new_clean.clone(), col);
        }
        for fav in &mut self.favorite_folders {
            if *fav == old_clean {
                *fav = new_clean.clone();
            }
        }
        Ok(new_clean)
    }

    /// Deletes a folder inside `projects/<Name>/Content/<folder_name>`.
    pub fn delete_content_folder(&mut self, folder_name: &str) -> anyhow::Result<()> {
        let clean = sanitize_name(folder_name);
        let target = self.content_dir().join(&clean);
        if target.exists() && target.is_dir() {
            std::fs::remove_dir_all(target)?;
        }
        self.folder_colors.remove(&clean);
        self.favorite_folders.retain(|f| f != &clean);
        Ok(())
    }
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
        proj.folder_colors.insert("MyCharacters".into(), [40, 140, 235]);
        proj.favorite_folders.push("MyCharacters".into());
        let renamed = proj.rename_content_folder("MyCharacters", "Heroes").unwrap();
        assert_eq!(renamed, "Heroes");
        assert!(proj.folder_colors.contains_key("Heroes"));
        assert!(proj.favorite_folders.contains(&"Heroes".to_string()));
        let folders = proj.list_content_folders();
        assert_eq!(folders, vec!["Heroes", "MyBlueprints"]);

        let reloaded = ProjectManifest::load_from_dir(&dir).unwrap();
        assert_eq!(reloaded.name, "TestUnitProj_Tmp");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
