//! Wavefront OBJ + MTL PBR Material Loader & Draw-Call Batcher (`obj_loader.rs`).

use crate::ImportedAssetBundle;
use anyhow::Result;
use engine_core::material::{Material, PhysicalSurfaceType};
use engine_core::mesh::{MeshData, Vertex};
use std::path::Path;

pub fn import_obj(path: &Path) -> Result<ImportedAssetBundle> {
    let (models, mtls_res) = tobj::load_obj(
        path,
        &tobj::LoadOptions {
            triangulate: true,
            single_index: true,
            ..Default::default()
        },
    )?;

    let base_dir = path.parent().unwrap_or_else(|| Path::new("."));
    let mut materials = Vec::new();
    let mut warnings = Vec::new();
    match mtls_res {
        Ok(mtls) => {
            for m in mtls {
                let mut mat = Material::preset(m.name.clone(), PhysicalSurfaceType::Rock);
                if let Some(d) = m.diffuse {
                    let sum = d[0] + d[1] + d[2];
                    mat.base_color = if sum > 0.05 {
                        [d[0], d[1], d[2], 1.0]
                    } else {
                        [0.85, 0.85, 0.85, 1.0]
                    };
                }
                if let Some(tex) = m
                    .diffuse_texture
                    .as_deref()
                    .filter(|s| !s.trim().is_empty())
                {
                    let clean = tex.trim().replace('\\', "/");
                    let full = base_dir.join(&clean);
                    mat.albedo_texture = Some(full.display().to_string());
                    if full.exists() {
                        mat.base_color = [1.0, 1.0, 1.0, 1.0];
                    }
                }
                if let Some(ntex) = m.normal_texture.as_deref().filter(|s| !s.trim().is_empty()) {
                    let clean = ntex.trim().replace('\\', "/");
                    let full = base_dir.join(&clean);
                    mat.normal_texture = Some(full.display().to_string());
                } else if let Some(ref alb) = mat.albedo_texture {
                    for (from, to) in [
                        ("_diff.", "_ddn."),
                        ("_albedo.", "_normal."),
                        ("_basecolor.", "_normal."),
                    ] {
                        if alb.contains(from) {
                            let cand = alb.replace(from, to);
                            if Path::new(&cand).exists() {
                                mat.normal_texture = Some(cand);
                                break;
                            }
                        }
                    }
                }
                let lower = m.name.to_lowercase();
                if lower.contains("chain") || lower.contains("metal") || lower.contains("vase") {
                    mat.metallic = 0.78;
                    mat.roughness = 0.28;
                } else if lower.contains("fabric")
                    || lower.contains("flag")
                    || lower.contains("curtain")
                {
                    mat.metallic = 0.0;
                    mat.roughness = 0.82;
                } else if lower.contains("leaf") || lower.contains("thorn") {
                    mat.shading_model =
                        engine_core::material::MaterialShadingModel::TwoSidedFoliage;
                    mat.double_sided = true;
                }
                materials.push(mat);
            }
        }
        Err(e) => warnings.push(format!("[OBJ] ERROR: MTL load failed: {e:?}")),
    }

    let mut meshes = Vec::new();
    for model in models {
        let m = model.mesh;
        let count = m.positions.len() / 3;
        let mut vertices = Vec::with_capacity(count);
        for i in 0..count {
            let pos = [
                m.positions[i * 3],
                m.positions[i * 3 + 1],
                m.positions[i * 3 + 2],
            ];
            let norm = if m.normals.len() >= (i + 1) * 3 {
                [m.normals[i * 3], m.normals[i * 3 + 1], m.normals[i * 3 + 2]]
            } else {
                [0.0, 1.0, 0.0]
            };
            let uv = if m.texcoords.len() >= (i + 1) * 2 {
                [m.texcoords[i * 2], 1.0 - m.texcoords[i * 2 + 1]]
            } else {
                [0.0, 0.0]
            };
            vertices.push(Vertex {
                position: pos,
                normal: norm,
                uv,
                color: [1.0; 4],
            });
        }
        let mut md = MeshData::new(model.name, vertices, m.indices);
        if m.normals.is_empty() {
            md.recalculate_normals();
        }
        md.compute_mikkt_tangents();
        if let Some(mid) = m.material_id {
            if let Some(mat) = materials.get(mid) {
                md.material_name = mat.name.clone();
            }
        }
        meshes.push(md);
    }

    Ok(ImportedAssetBundle {
        source_path: path.display().to_string(),
        meshes,
        materials,
        skeletons: Vec::new(),
        animations: Vec::new(),
        warnings,
        gltf_diagnostics: None,
        mesh_skeleton_bindings: Default::default(),
        animation_skeleton_bindings: Default::default(),
        morph_animations: Default::default(),
        node_instances: Vec::new(),
        punctual_lights: Vec::new(),
    })
}

/// Batches sub-meshes sharing the same material into single merged GPU meshes (cuts draw calls on scenes like Sponza).
pub fn merge_meshes_by_material(meshes: Vec<MeshData>, prefix: &str) -> Vec<MeshData> {
    let mut grouped: std::collections::BTreeMap<String, (Vec<Vertex>, Vec<u32>)> =
        std::collections::BTreeMap::new();
    for m in meshes {
        let entry = grouped.entry(m.material_name.clone()).or_default();
        let base_v = entry.0.len() as u32;
        entry.0.extend(m.vertices);
        entry
            .1
            .extend(m.indices.into_iter().map(|idx| idx + base_v));
    }
    grouped
        .into_iter()
        .map(|(mat_name, (verts, inds))| {
            let mut md = MeshData::new(format!("{}_{}", prefix, mat_name), verts, inds);
            md.material_name = mat_name;
            md
        })
        .collect()
}
