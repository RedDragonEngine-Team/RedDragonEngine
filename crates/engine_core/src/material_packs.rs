//! Discover engine-supplied PBR materials and bind their authored texture maps.

use crate::material::{
    Material, MaterialBlendMode, MaterialLibrary, MaterialShadingModel, PhysicalSurfaceType,
};
use anyhow::{ensure, Context, Result};
use serde::Deserialize;
use std::path::{Path, PathBuf};

#[derive(Deserialize)]
struct Pack {
    namespace: String,
    materials: Vec<PackMaterial>,
}

#[derive(Deserialize)]
struct PackMaterial {
    id: String,
    surface: PhysicalSurfaceType,
    #[serde(default)]
    shading_model: MaterialShadingModel,
    #[serde(default)]
    blend_mode: MaterialBlendMode,
    alpha_cutoff: Option<f32>,
    #[serde(default)]
    double_sided: bool,
}

/// Discovers the root of the RedDragonEngine installation/checkout (honors `RDE_ENGINE_ROOT`).
pub fn engine_root_dir() -> Option<PathBuf> {
    if let Ok(env_root) = std::env::var("RDE_ENGINE_ROOT") {
        let p = PathBuf::from(env_root.trim());
        if p.join("assets/DragonVault/Materials").is_dir() || p.join("content/MaterialPacks").is_dir() {
            return Some(p);
        }
    }
    let exe = std::env::current_exe().ok();
    let cwd = std::env::current_dir().ok();
    let manifest_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .map(Path::to_path_buf);
    exe.as_deref()
        .into_iter()
        .flat_map(Path::ancestors)
        .map(Path::to_path_buf)
        .chain(cwd.into_iter().flat_map(|d| {
            d.ancestors().take(4).map(Path::to_path_buf).collect::<Vec<_>>()
        }))
        .chain(manifest_root)
        .find(|dir| {
            dir.join("assets/DragonVault/Materials").is_dir()
                || dir.join("content/MaterialPacks").is_dir()
        })
}

pub fn engine_dragonvault_materials_dir() -> Option<PathBuf> {
    let dir = engine_root_dir()?.join("assets/DragonVault/Materials");
    dir.is_dir().then_some(dir)
}

pub fn engine_pack_dir() -> Option<PathBuf> {
    if let Ok(env_root) = std::env::var("RDE_ENGINE_ROOT") {
        let cand = PathBuf::from(env_root.trim()).join("content/MaterialPacks");
        if cand.is_dir() {
            return Some(cand);
        }
    }
    let exe = std::env::current_exe().ok();
    exe.as_deref()
        .into_iter()
        .flat_map(Path::ancestors)
        .map(|dir| dir.join("content/MaterialPacks"))
        .chain(
            std::env::current_dir()
                .ok()
                .map(|dir| dir.join("content/MaterialPacks")),
        )
        .chain(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .ancestors()
                .nth(2)
                .map(|dir| dir.join("content/MaterialPacks")),
        )
        .find(|dir| dir.is_dir())
}

/// Recover a saved engine texture (MaterialPacks or DragonVault Materials) when the editor or project has moved.
pub fn resolve_engine_texture(path: &Path) -> Option<PathBuf> {
    let normalized = path.to_string_lossy().replace('\\', "/");
    if let Some(idx) = normalized.find("DragonVault/Materials/") {
        if let Some(dv_root) = engine_dragonvault_materials_dir() {
            let suffix = &normalized[idx + "DragonVault/Materials/".len()..];
            let cand = dv_root.join(suffix);
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    if let Some(root) = engine_root_dir() {
        let cand = root.join(path);
        if cand.is_file() {
            return Some(cand);
        }
    }
    let mut parts = path.components();
    while let Some(part) = parts.next() {
        if part.as_os_str() == "MaterialPacks" {
            let result = engine_pack_dir()?.join(parts.as_path());
            return result.is_file().then_some(result);
        }
    }
    None
}

pub fn load_pack(dir: &Path) -> Result<Vec<Material>> {
    let manifest = std::fs::read(dir.join("materials.json"))?;
    let pack: Pack = serde_json::from_slice(&manifest)?;
    let valid_id =
        |id: &str| !id.is_empty() && id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_');
    ensure!(valid_id(&pack.namespace), "invalid material namespace");
    let mut materials = Vec::with_capacity(pack.materials.len());
    for spec in pack.materials {
        ensure!(valid_id(&spec.id), "invalid material ID {}", spec.id);
        let texture = |suffix: &str| -> Result<String> {
            let file = dir.join(format!("{}_{suffix}.png", spec.id));
            ensure!(file.is_file(), "missing {}", file.display());
            Ok(file.to_string_lossy().replace('\\', "/"))
        };
        let mut material =
            Material::preset(format!("{}_{}", pack.namespace, spec.id), spec.surface);
        material.base_color = [1.0; 4];
        material.opacity = 1.0;
        material.shading_model = spec.shading_model;
        material.blend_mode = spec.blend_mode;
        material.double_sided = spec.double_sided;
        if let Some(cutoff) = spec.alpha_cutoff {
            ensure!(
                (0.0..=1.0).contains(&cutoff),
                "invalid alpha cutoff for {}",
                spec.id
            );
            material.alpha_cutoff = cutoff;
        }
        material.linear_color_factors = true;
        material.metallic = 1.0;
        material.roughness = 1.0;
        material.albedo_texture = Some(texture("basecolor")?);
        material.normal_texture = Some(texture("normal")?);
        material.metallic_roughness_texture = Some(texture("mr")?);
        materials.push(material);
    }
    Ok(materials)
}

pub(crate) fn register_engine_packs(library: &mut MaterialLibrary) {
    let Some(root) = engine_pack_dir() else {
        return;
    };
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    let mut folders: Vec<_> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|dir| dir.join("materials.json").is_file())
        .collect();
    folders.sort();
    for dir in folders {
        match load_pack(&dir).with_context(|| format!("material pack {}", dir.display())) {
            Ok(materials) => materials.into_iter().for_each(|m| library.insert(m)),
            Err(error) => eprintln!("{error:#}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_packs_register_all_materials_and_relocate_saved_map_paths() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content/MaterialPacks");
        let library = MaterialLibrary::with_defaults();
        let mut count = 0;
        for dir in std::fs::read_dir(root)
            .unwrap()
            .flatten()
            .map(|entry| entry.path())
        {
            if !dir.join("materials.json").is_file() {
                continue;
            }
            for expected in load_pack(&dir).unwrap() {
                let material = library.get(&expected.name).unwrap();
                assert_eq!(
                    material.physical.surface_type,
                    expected.physical.surface_type
                );
                for map in [
                    &material.albedo_texture,
                    &material.normal_texture,
                    &material.metallic_roughness_texture,
                ] {
                    let path = Path::new(map.as_deref().unwrap());
                    let old_path = Path::new("PreviousInstall/content/MaterialPacks")
                        .join(dir.file_name().unwrap())
                        .join(path.file_name().unwrap());
                assert_eq!(resolve_engine_texture(&old_path).unwrap(), path);
            }
            count += 1;
        }
    }
    assert!(count > 0);
    }

    #[test]
    fn resolves_dragonvault_collection_relative_paths() {
        let Some(root) = engine_root_dir() else {
            return;
        };
        let manifest_rel = Path::new("assets/DragonVault/Materials/collections.json");
        if root.join(manifest_rel).is_file() {
            let resolved = resolve_engine_texture(manifest_rel).unwrap();
            assert!(resolved.is_file());
            let relocated = Path::new("C:/OtherPc/Engine/assets/DragonVault/Materials/collections.json");
            assert_eq!(resolve_engine_texture(relocated).unwrap(), resolved);
        }
    }
}
