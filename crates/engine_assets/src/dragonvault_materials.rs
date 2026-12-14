use crate::dragonvault::ContentMetadata;
use anyhow::{bail, ensure, Context, Result};
use engine_core::material::Material;
use engine_core::project::ProjectManifest;
use std::fs;
use std::path::{Path, PathBuf};

/// Import the selected official material or standalone map into a project.
/// Paths in the saved material are portable (`Content/...` for MaterialPacks or `assets/DragonVault/...` for DragonVault Collections)
/// so the project never mutates the shared library and standalone packaging bundles only used dependencies.
pub fn import_into_project(
    meta: &ContentMetadata,
    project: &ProjectManifest,
) -> Result<Option<Material>> {
    ensure!(
        meta.source_provider == "official"
            && meta.tags.iter().any(|tag| tag == "pbr_material_pack"),
        "Not an official material pack item"
    );
    let payload = meta
        .payload_path
        .as_deref()
        .context("Missing material pack payload")?;

    // Branch A: Official DragonVault Collection material (`dragonvault_collection`)
    if meta.tags.iter().any(|tag| tag == "dragonvault_collection") {
        ensure!(
            payload.is_file(),
            "Missing DragonVault material payload: {}",
            payload.display()
        );
        let mut material: Material = serde_json::from_slice(&fs::read(payload)?)
            .with_context(|| format!("Parsing DragonVault material {}", payload.display()))?;
        let short_name = meta.id.rsplit('.').next().unwrap_or(&material.name).to_string();
        material.name = short_name.clone();
        material.parent_material = Some(meta.id.clone());

        // Verify texture payload availability in the installed DragonVault collection
        for slot in [
            &material.albedo_texture,
            &material.normal_texture,
            &material.metallic_roughness_texture,
        ] {
            if let Some(tex) = slot.as_deref() {
                let resolved = engine_core::material_packs::resolve_engine_texture(Path::new(tex))
                    .filter(|p| p.is_file());
                ensure!(
                    resolved.is_some(),
                    "DragonVault texture '{}' is not installed on disk. Run `engine-cli assets install <collection>` first.",
                    tex
                );
            }
        }

        let material_file = project
            .saved_dir()
            .join("materials")
            .join(format!("{short_name}.mat.json"));
        fs::create_dir_all(material_file.parent().unwrap())?;
        if material_file.is_file() {
            let mut existing: Material = serde_json::from_slice(&fs::read(&material_file)?)?;
            existing.parent_material = Some(meta.id.clone());
            if existing.albedo_texture.is_none() {
                existing.albedo_texture = material.albedo_texture.clone();
            }
            if existing.normal_texture.is_none() {
                existing.normal_texture = material.normal_texture.clone();
            }
            if existing.metallic_roughness_texture.is_none() {
                existing.metallic_roughness_texture = material.metallic_roughness_texture.clone();
            }
            material = existing;
        }
        fs::write(&material_file, serde_json::to_vec_pretty(&material)?)?;

        for slot in [
            &mut material.albedo_texture,
            &mut material.normal_texture,
            &mut material.metallic_roughness_texture,
        ] {
            if let Some(rel) = slot.clone() {
                if let Some(abs) = engine_core::material_packs::resolve_engine_texture(Path::new(&rel)) {
                    *slot = Some(abs.to_string_lossy().into_owned());
                }
            }
        }
        return Ok(Some(material));
    }

    let pack = payload
        .parent()
        .context("Missing material pack directory")?;
    let relative = Path::new("Content/MaterialPacks")
        .join(pack.file_name().context("Invalid pack directory")?);
    let project_root = project.project_dir();
    let copy_map = |source: &Path| -> Result<PathBuf> {
        let destination = relative.join(source.file_name().context("Invalid map name")?);
        let full = project_root.join(&destination);
        if full.is_file() {
            ensure!(
                fs::read(&full)? == fs::read(source)?,
                "Existing project map differs: {}",
                full.display()
            );
        } else {
            fs::create_dir_all(full.parent().unwrap())?;
            fs::copy(source, &full)?;
        }
        Ok(destination)
    };
    if meta.content_type == "texture" {
        copy_map(payload)?;
        return Ok(None);
    }
    ensure!(
        meta.content_type == "material",
        "Unsupported material pack content type"
    );
    let name = meta.id.rsplit('.').next().context("Missing material ID")?;
    let Some(mut material) = engine_core::material_packs::load_pack(pack)?
        .into_iter()
        .find(|m| m.name == name)
    else {
        bail!("Material {name} missing from {}", payload.display())
    };
    let material_file = project
        .saved_dir()
        .join("materials")
        .join(format!("{name}.mat.json"));
    for slot in [
        &mut material.albedo_texture,
        &mut material.normal_texture,
        &mut material.metallic_roughness_texture,
    ] {
        let source = slot.as_deref().context("Missing PBR map")?;
        *slot = Some(
            copy_map(Path::new(source))?
                .to_string_lossy()
                .replace('\\', "/"),
        );
    }
    if material_file.is_file() {
        // Keep project-authored physical properties and use the pack's rendering model.
        let mut existing: Material = serde_json::from_slice(&fs::read(&material_file)?)?;
        existing.shading_model = material.shading_model;
        existing.blend_mode = material.blend_mode;
        existing.alpha_cutoff = material.alpha_cutoff;
        existing.double_sided = material.double_sided;
        existing.albedo_texture = material.albedo_texture;
        existing.normal_texture = material.normal_texture;
        existing.metallic_roughness_texture = material.metallic_roughness_texture;
        material = existing;
    }
    fs::create_dir_all(material_file.parent().unwrap())?;
    fs::write(&material_file, serde_json::to_vec_pretty(&material)?)?;
    for slot in [
        &mut material.albedo_texture,
        &mut material.normal_texture,
        &mut material.metallic_roughness_texture,
    ] {
        *slot = slot
            .as_ref()
            .map(|p| project_root.join(p).to_string_lossy().into_owned());
    }
    Ok(Some(material))
}

/// Creates a locally editable Material Instance / Variant inside `project/Saved/materials/`
/// referencing a DragonVault parent material without modifying the shared engine library.
pub fn create_variant_in_project(
    meta: &ContentMetadata,
    project: &ProjectManifest,
    variant_name: &str,
) -> Result<Material> {
    let base = import_into_project(meta, project)?
        .context("Selected DragonVault entry has no Material payload")?;
    let clean_name: String = variant_name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
        .collect();
    let variant_id = if clean_name.is_empty() {
        format!("{}_variant", base.name)
    } else {
        clean_name
    };
    let disk_file = project
        .saved_dir()
        .join("materials")
        .join(format!("{variant_id}.mat.json"));
    let payload = meta
        .payload_path
        .as_deref()
        .context("Missing DragonVault material payload")?;
    let mut persisted: Material = serde_json::from_slice(&fs::read(payload)?)?;
    persisted.id = engine_core::world::EntityId::new_v4();
    persisted.name = variant_id.clone();
    persisted.parent_material = Some(meta.id.clone());
    fs::create_dir_all(disk_file.parent().unwrap())?;
    fs::write(&disk_file, serde_json::to_vec_pretty(&persisted)?)?;

    let mut runtime_mat = base;
    runtime_mat.id = persisted.id;
    runtime_mat.name = variant_id;
    runtime_mat.parent_material = Some(meta.id.clone());
    Ok(runtime_mat)
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_core::material::{MaterialBlendMode, MaterialLibrary};

    #[test]
    fn masked_pack_material_keeps_coverage_on_project_import() {
        let index = crate::dragonvault::open_default_dragonvault(None).unwrap();
        let library = MaterialLibrary::with_defaults();
        let root = std::env::temp_dir().join(format!(
            "rde-masked-import-{}",
            engine_core::world::EntityId::new_v4()
        ));
        let mut project = ProjectManifest::new("MaskedImport", "Empty");
        project.custom_root_dir = Some(root.clone());
        let mut tested = 0;
        for meta in index
            .all_records()
            .iter()
            .filter(|m| m.content_type == "material")
        {
            let Some(name) = meta.id.rsplit('.').next() else {
                continue;
            };
            let Some(expected) = library
                .get(name)
                .filter(|m| m.blend_mode == MaterialBlendMode::Masked)
            else {
                continue;
            };
            let imported = import_into_project(meta, &project).unwrap().unwrap();
            assert_eq!(imported.blend_mode, expected.blend_mode);
            assert_eq!(imported.shading_model, expected.shading_model);
            assert_eq!(imported.alpha_cutoff, expected.alpha_cutoff);
            assert_eq!(imported.double_sided, expected.double_sided);
            let persisted: Material = serde_json::from_slice(
                &fs::read(
                    project
                        .saved_dir()
                        .join("materials")
                        .join(format!("{name}.mat.json")),
                )
                .unwrap(),
            )
            .unwrap();
            assert_eq!(persisted.blend_mode, MaterialBlendMode::Masked);
            tested += 1;
        }
        assert!(tested > 0);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn dragonvault_collection_import_and_variant_keep_master_isolated() {
        let index = crate::dragonvault::open_default_dragonvault(None).unwrap();
        let dv_items: Vec<_> = index
            .all_records()
            .iter()
            .filter(|m| {
                m.content_type == "material"
                    && m.tags.iter().any(|t| t == "dragonvault_collection")
            })
            .collect();
        if dv_items.is_empty() {
            return;
        }
        assert_eq!(dv_items.len(), 65, "Expected all 65 MediterraneanAnime collection materials");
        let sample = dv_items
            .iter()
            .find(|m| m.id.contains("sicilian_ochre_plaster"))
            .copied()
            .unwrap_or(dv_items[0]);

        let root = std::env::temp_dir().join(format!(
            "rde-dv-coll-import-{}",
            engine_core::world::EntityId::new_v4()
        ));
        let mut project = ProjectManifest::new("CleanVaultUser", "Empty");
        project.custom_root_dir = Some(root.clone());

        let imported = import_into_project(sample, &project).unwrap().unwrap();
        assert_eq!(imported.parent_material.as_deref(), Some(sample.id.as_str()));
        assert!(imported
            .albedo_texture
            .as_deref()
            .is_some_and(|p| Path::new(p).is_file()));

        let variant = create_variant_in_project(sample, &project, "custom_ochre_variant").unwrap();
        assert_eq!(variant.name, "custom_ochre_variant");
        assert_eq!(variant.parent_material.as_deref(), Some(sample.id.as_str()));
        let saved_var = project
            .saved_dir()
            .join("materials/custom_ochre_variant.mat.json");
        assert!(saved_var.is_file());
        let saved_json = fs::read_to_string(&saved_var).unwrap();
        assert!(!saved_json.contains("D:\\") && !saved_json.contains("Metallari"));

        fs::remove_dir_all(root).unwrap();
    }
}
