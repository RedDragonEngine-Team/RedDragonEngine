//! Shared resolution rules for paths stored in material texture fields.
//!
//! An explicit project root is authoritative when its candidate exists. Without one,
//! resolution preserves the runtime convention: current-working-directory paths win,
//! then a unique match under `projects/*` is accepted. Multiple project matches are
//! reported instead of depending on filesystem iteration order.

use std::fmt;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TexturePathResolutionError {
    NotFound {
        requested: PathBuf,
        searched: Vec<PathBuf>,
    },
    Ambiguous {
        requested: PathBuf,
        candidates: Vec<PathBuf>,
    },
}

impl fmt::Display for TexturePathResolutionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound {
                requested,
                searched,
            } => write!(
                f,
                "material texture '{}' was not found (searched: {})",
                requested.display(),
                searched
                    .iter()
                    .map(|path| path.display().to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Self::Ambiguous {
                requested,
                candidates,
            } => write!(
                f,
                "material texture '{}' is ambiguous across projects: {}",
                requested.display(),
                candidates
                    .iter()
                    .map(|path| path.display().to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        }
    }
}

impl std::error::Error for TexturePathResolutionError {}

/// Resolve one serialized material texture path to an existing canonical file path.
///
/// Absolute paths are used directly. For relative paths, an existing path below
/// `explicit_project_root` takes precedence, including legacy paths prefixed with
/// `projects/<project name>`. Otherwise a file relative to the process working directory
/// is preferred, followed by a unique match under its `projects` directory.
/// Ambiguous project matches return an error.
pub fn resolve_material_texture_path(
    raw: &str,
    explicit_project_root: Option<&Path>,
) -> Result<PathBuf, TexturePathResolutionError> {
    let requested = PathBuf::from(raw);
    if requested.is_absolute() {
        return canonical_file(&requested).ok_or_else(|| TexturePathResolutionError::NotFound {
            requested: requested.clone(),
            searched: vec![requested],
        });
    }

    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    resolve_relative_path(&requested, explicit_project_root, &cwd)
}

fn canonical_file(path: &Path) -> Option<PathBuf> {
    path.is_file().then(|| path.canonicalize().ok()).flatten()
}

fn resolve_relative_path(
    requested: &Path,
    explicit_project_root: Option<&Path>,
    cwd: &Path,
) -> Result<PathBuf, TexturePathResolutionError> {
    let mut searched = Vec::new();

    if let Some(project_root) = explicit_project_root {
        let candidate = project_root.join(requested);
        searched.push(candidate.clone());
        if let Some(path) = canonical_file(&candidate) {
            return Ok(path);
        }
        if let Some(project_name) = project_root.file_name() {
            if let Ok(relative) = requested.strip_prefix(Path::new("projects").join(project_name)) {
                let relocated = project_root.join(relative);
                searched.push(relocated.clone());
                if let Some(path) = canonical_file(&relocated) {
                    return Ok(path);
                }
            }
        }
    }

    let cwd_candidate = cwd.join(requested);
    searched.push(cwd_candidate.clone());
    if let Some(path) = canonical_file(&cwd_candidate) {
        return Ok(path);
    }

    let projects_dir = cwd.join("projects");
    searched.push(projects_dir.clone());
    let entries = match std::fs::read_dir(&projects_dir) {
        Ok(entries) => entries,
        Err(_) => {
            return Err(TexturePathResolutionError::NotFound {
                requested: requested.to_path_buf(),
                searched,
            })
        }
    };

    let mut candidates = Vec::new();
    for entry in entries.flatten() {
        let project_root = entry.path();
        if !project_root.is_dir() {
            continue;
        }
        let candidate = project_root.join(requested);
        searched.push(candidate.clone());
        if let Some(path) = canonical_file(&candidate) {
            if !candidates.contains(&path) {
                candidates.push(path);
            }
        }
    }

    match candidates.as_slice() {
        [only] => Ok(only.clone()),
        [] => Err(TexturePathResolutionError::NotFound {
            requested: requested.to_path_buf(),
            searched,
        }),
        _ => Err(TexturePathResolutionError::Ambiguous {
            requested: requested.to_path_buf(),
            candidates,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(1);

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            let id = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "dragon_texture_path_{}_{}",
                std::process::id(),
                id
            ));
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn write_file(path: &Path) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b"texture").unwrap();
    }

    #[test]
    fn explicit_project_root_wins_over_cwd_and_project_matches() {
        let temp = TempDir::new();
        let cwd = temp.path().join("cwd");
        let explicit = temp.path().join("selected_project");
        let other_project = cwd.join("projects/other");
        write_file(&cwd.join("Content/Textures/stone.png"));
        write_file(&explicit.join("Content/Textures/stone.png"));
        write_file(&other_project.join("Content/Textures/stone.png"));

        let resolved = resolve_relative_path(
            Path::new("Content/Textures/stone.png"),
            Some(&explicit),
            &cwd,
        )
        .unwrap();
        assert_eq!(
            resolved,
            explicit
                .join("Content/Textures/stone.png")
                .canonicalize()
                .unwrap()
        );
    }

    #[test]
    fn legacy_project_prefixed_path_resolves_from_a_relocated_checkout() {
        let temp = TempDir::new();
        let cwd = temp.path().join("workspace");
        let legacy = Path::new("projects/ExampleGame/Content/Textures/stone.png");
        let checked_out_project = temp.path().join("alternate/ExampleGame");
        let expected = checked_out_project.join("Content/Textures/stone.png");
        write_file(&expected);
        write_file(&cwd.join(legacy));

        assert_eq!(
            resolve_relative_path(legacy, Some(&checked_out_project), &cwd).unwrap(),
            expected.canonicalize().unwrap()
        );
    }

    #[test]
    fn cwd_file_keeps_precedence_when_no_project_root_is_given() {
        let temp = TempDir::new();
        let cwd = temp.path().join("cwd");
        let project = cwd.join("projects/one");
        write_file(&cwd.join("Content/Textures/stone.png"));
        write_file(&project.join("Content/Textures/stone.png"));

        let resolved =
            resolve_relative_path(Path::new("Content/Textures/stone.png"), None, &cwd).unwrap();
        assert_eq!(
            resolved,
            cwd.join("Content/Textures/stone.png")
                .canonicalize()
                .unwrap()
        );
    }

    #[test]
    fn duplicate_project_matches_are_reported_as_ambiguous() {
        let temp = TempDir::new();
        let cwd = temp.path().join("cwd");
        write_file(&cwd.join("projects/one/Content/Textures/stone.png"));
        write_file(&cwd.join("projects/two/Content/Textures/stone.png"));

        let error =
            resolve_relative_path(Path::new("Content/Textures/stone.png"), None, &cwd).unwrap_err();
        assert!(matches!(
            error,
            TexturePathResolutionError::Ambiguous { .. }
        ));
    }

    #[test]
    fn unique_project_match_is_resolved() {
        let temp = TempDir::new();
        let cwd = temp.path().join("cwd");
        let project_texture = cwd.join("projects/one/Content/Textures/stone.png");
        write_file(&project_texture);

        let resolved =
            resolve_relative_path(Path::new("Content/Textures/stone.png"), None, &cwd).unwrap();
        assert_eq!(resolved, project_texture.canonicalize().unwrap());
    }
}
