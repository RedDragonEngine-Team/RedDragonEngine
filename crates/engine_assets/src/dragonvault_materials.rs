use crate::dragonvault::ContentMetadata;
use anyhow::{bail, ensure, Context, Result};
use engine_core::material::Material;
use engine_core::project::ProjectManifest;
use std::fs;
use std::path::{Path, PathBuf};

/// Import the selected official material or standalone map into a project.
/// Paths in the saved material are relative to the project so the copy can be moved.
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
}
