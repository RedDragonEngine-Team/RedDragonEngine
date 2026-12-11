//! FBX (ASCII + Binary Blender CLI Bridge), Binary STL & Texture Mipmap Loader (`fbx_stl_loader.rs`).

use crate::{import_gltf, ImportedAssetBundle, TextureAsset};
use anyhow::{Context, Result};
use engine_core::mesh::{MeshData, Vertex};
use std::path::Path;

/// FBX Importer (supports ASCII FBX geometry extraction; for Binary FBX from Mixamo/Blender/SketchUp,
/// automatically invokes Blender CLI bridge if installed on Windows to convert FBX -> GLB with full rigs).
pub fn import_fbx(path: &Path) -> Result<ImportedAssetBundle> {
    let bytes = std::fs::read(path)?;
    let is_binary = bytes.starts_with(b"Kaydara FBX Binary");
    if is_binary {
        if let Ok(glb_path) = convert_fbx_via_blender(path) {
            let converted = import_gltf(&glb_path);
            cleanup_converted_fbx(&glb_path);
            if let Ok(mut bundle) = converted {
                bundle.warnings.push(
                    "Converted Binary FBX via Blender CLI; temporary intermediate cleaned after import"
                        .into(),
                );
                return Ok(bundle);
            }
        }
        // Animation-only Binary FBX files are common in the user's library. Use the native
        // skeleton/curve reader when the optional Blender geometry conversion is unavailable;
        // do not claim that this path imported meshes or materials.
        if let Ok(bundle) = import_binary_fbx_animation_only(path) {
            return Ok(bundle);
        }
        return Ok(ImportedAssetBundle {
            source_path: path.display().to_string(),
            meshes: Vec::new(),
            materials: Vec::new(),
            skeletons: Vec::new(),
            animations: Vec::new(),
            warnings: vec![
                "Detected Kaydara Binary FBX (Mixamo/Blender). Install Blender (in PATH or C:\\Program Files\\Blender Foundation) for automatic 1-click FBX->GLB rig conversion, or export GLB directly.".into(),
            ],
            gltf_diagnostics: None,
            mesh_skeleton_bindings: Default::default(),
            animation_skeleton_bindings: Default::default(),
            morph_animations: Default::default(),
            node_instances: Vec::new(),
            punctual_lights: Vec::new(),
        });
    }

    let text = String::from_utf8_lossy(&bytes);
    let mut positions = Vec::<[f32; 3]>::new();
    let mut indices = Vec::<u32>::new();

    if let Some(v_start) = text.find("Vertices:") {
        if let Some(brace) = text[v_start..].find('{') {
            let after = &text[v_start + brace..];
            if let Some(a_idx) = after.find("a:") {
                let nums_slice = &after[a_idx + 2..];
                let end = nums_slice.find('}').unwrap_or(nums_slice.len());
                let floats: Vec<f32> = nums_slice[..end]
                    .split(|c: char| c == ',' || c.is_whitespace())
                    .filter_map(|s| s.parse::<f32>().ok())
                    .collect();
                for chunk in floats.as_chunks::<3>().0 {
                    positions.push([chunk[0], chunk[1], chunk[2]]);
                }
            }
        }
    }

    if let Some(i_start) = text.find("PolygonVertexIndex:") {
        if let Some(brace) = text[i_start..].find('{') {
            let after = &text[i_start + brace..];
            if let Some(a_idx) = after.find("a:") {
                let nums_slice = &after[a_idx + 2..];
                let end = nums_slice.find('}').unwrap_or(nums_slice.len());
                let raw: Vec<i32> = nums_slice[..end]
                    .split(|c: char| c == ',' || c.is_whitespace())
                    .filter_map(|s| s.parse::<i32>().ok())
                    .collect();
                let mut poly = Vec::new();
                for val in raw {
                    if val < 0 {
                        poly.push((-val - 1) as u32);
                        if poly.len() >= 3 {
                            for k in 1..(poly.len() - 1) {
                                indices.extend_from_slice(&[poly[0], poly[k], poly[k + 1]]);
                            }
                        }
                        poly.clear();
                    } else {
                        poly.push(val as u32);
                    }
                }
            }
        }
    }

    let vertices: Vec<Vertex> = positions
        .into_iter()
        .map(|p| Vertex {
            position: p,
            ..Default::default()
        })
        .collect();
    let mut md = MeshData::new(
        path.file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("fbx_mesh"),
        vertices,
        indices,
    );
    md.recalculate_normals();

    Ok(ImportedAssetBundle {
        source_path: path.display().to_string(),
        meshes: if md.vertices.is_empty() {
            Vec::new()
        } else {
            vec![md]
        },
        materials: Vec::new(),
        skeletons: Vec::new(),
        animations: Vec::new(),
        warnings: Vec::new(),
        gltf_diagnostics: None,
        mesh_skeleton_bindings: Default::default(),
        animation_skeleton_bindings: Default::default(),
        morph_animations: Default::default(),
        node_instances: Vec::new(),
        punctual_lights: Vec::new(),
    })
}

fn import_binary_fbx_animation_only(path: &Path) -> Result<ImportedAssetBundle> {
    let (skeleton, clip, report) =
        crate::fbx_binary_anim::import_binary_fbx_animation(path, None, None)?;
    anyhow::ensure!(
        report.animated_tracks > 0 && !clip.tracks.is_empty(),
        "Binary FBX contains no supported animation tracks"
    );
    Ok(ImportedAssetBundle {
        source_path: path.display().to_string(),
        meshes: Vec::new(),
        materials: Vec::new(),
        skeletons: vec![skeleton],
        animations: vec![clip],
        warnings: vec![format!(
            "Imported Binary FBX animation natively ({} tracks, {} keyframes, {:.3}s); geometry and materials were not imported",
            report.animated_tracks, report.total_keyframes, report.duration_s
        )],
        gltf_diagnostics: None,
        mesh_skeleton_bindings: Default::default(),
            animation_skeleton_bindings: Default::default(),
            morph_animations: Default::default(),
        node_instances: Vec::new(),
        punctual_lights: Vec::new(),
    })
}

/// Binary STL importer (SketchUp / CAD / 3D Scans) with safe bounds-checked parsing.
pub fn import_stl(path: &Path) -> Result<ImportedAssetBundle> {
    let data = std::fs::read(path)?;
    if data.len() < 84 {
        anyhow::bail!("STL file too short");
    }
    let tri_bytes: [u8; 4] = data[80..84]
        .try_into()
        .context("Invalid STL triangle count header")?;
    let tri_count = u32::from_le_bytes(tri_bytes) as usize;
    let max_tris = (data.len().saturating_sub(84)) / 50;
    let safe_tris = tri_count.min(max_tris);
    let mut vertices = Vec::with_capacity(safe_tris * 3);
    let mut indices = Vec::with_capacity(safe_tris * 3);
    let mut offset = 84;
    for _ in 0..safe_tris {
        let read_f32 = |o: usize| -> f32 {
            data.get(o..o + 4)
                .and_then(|s| s.try_into().ok())
                .map(f32::from_le_bytes)
                .unwrap_or(0.0)
        };
        let normal = [read_f32(offset), read_f32(offset + 4), read_f32(offset + 8)];
        for v in 0..3 {
            let vo = offset + 12 + v * 12;
            let idx = vertices.len() as u32;
            vertices.push(Vertex {
                position: [read_f32(vo), read_f32(vo + 4), read_f32(vo + 8)],
                normal,
                uv: [0.0, 0.0],
                color: [1.0; 4],
            });
            indices.push(idx);
        }
        offset += 50;
    }
    let name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("stl_mesh");
    Ok(ImportedAssetBundle {
        source_path: path.display().to_string(),
        meshes: vec![MeshData::new(name, vertices, indices)],
        materials: Vec::new(),
        skeletons: Vec::new(),
        animations: Vec::new(),
        warnings: Vec::new(),
        gltf_diagnostics: None,
        mesh_skeleton_bindings: Default::default(),
        animation_skeleton_bindings: Default::default(),
        morph_animations: Default::default(),
        node_instances: Vec::new(),
        punctual_lights: Vec::new(),
    })
}

/// Load a texture image (PNG, JPG, TGA, BMP, HDR) and automatically generate a full RGBA8 mipmap chain.
pub fn load_texture_with_mipmaps(path: &Path, max_dim: u32) -> Result<TextureAsset> {
    let mut img = image::open(path)?;
    if img.width() > max_dim || img.height() > max_dim {
        img = img.resize(max_dim, max_dim, image::imageops::FilterType::Lanczos3);
    }
    let mut rgba = img.to_rgba8();
    let base_w = rgba.width();
    let base_h = rgba.height();
    let mut mip_levels = Vec::new();
    mip_levels.push((base_w, base_h, rgba.as_raw().clone()));

    let mut w = base_w;
    let mut h = base_h;
    while w > 1 || h > 1 {
        w = (w / 2).max(1);
        h = (h / 2).max(1);
        rgba = image::imageops::resize(&rgba, w, h, image::imageops::FilterType::Triangle);
        mip_levels.push((w, h, rgba.as_raw().clone()));
    }

    Ok(TextureAsset {
        name: path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("tex")
            .to_string(),
        width: base_w,
        height: base_h,
        mip_levels,
    })
}

/// Auto-detects local `blender.exe` on Windows (`C:\Program Files\Blender Foundation\Blender *\blender.exe`) or `PATH`.
pub fn find_blender_executable() -> Option<std::path::PathBuf> {
    let base = Path::new(r"C:\Program Files\Blender Foundation");
    if let Ok(entries) = std::fs::read_dir(base) {
        let mut candidates: Vec<std::path::PathBuf> = entries
            .flatten()
            .map(|e| e.path().join("blender.exe"))
            .filter(|p| p.exists())
            .collect();
        candidates.sort();
        if let Some(newest) = candidates.pop() {
            return Some(newest);
        }
    }
    Some(std::path::PathBuf::from("blender"))
}

/// Automatically convert a Binary Mixamo/Blender/SketchUp `.fbx` file to `.glb` using local `blender.exe`.
pub fn convert_fbx_via_blender(fbx_path: &Path) -> Result<std::path::PathBuf> {
    static NEXT_CONVERSION_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let temp_dir = std::env::temp_dir()
        .join("RedDragonEngine")
        .join("FbxImports");
    std::fs::create_dir_all(&temp_dir)?;
    let conversion_id = NEXT_CONVERSION_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let stem = fbx_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("asset");
    let out_glb = temp_dir.join(format!(
        "{}-{conversion_id}-{stem}.converted.glb",
        std::process::id()
    ));
    let py_expr = format!(
        "import bpy; bpy.ops.wm.read_factory_settings(use_empty=True); bpy.ops.import_scene.fbx(filepath=r'{}'); bpy.ops.export_scene.gltf(filepath=r'{}', export_format='GLB')",
        fbx_path.display(),
        out_glb.display()
    );
    let blender_exe =
        find_blender_executable().unwrap_or_else(|| std::path::PathBuf::from("blender"));
    let status = std::process::Command::new(&blender_exe)
        .args(["--background", "--python-expr", &py_expr])
        .status();
    match status {
        Ok(status) if status.success() && out_glb.exists() => Ok(out_glb),
        Ok(_) => {
            cleanup_converted_fbx(&out_glb);
            anyhow::bail!("Blender CLI FBX->GLB conversion failed");
        }
        Err(error) => {
            cleanup_converted_fbx(&out_glb);
            Err(error)
                .with_context(|| format!("Failed launching Blender at '{}'", blender_exe.display()))
        }
    }
}

pub(crate) fn cleanup_converted_fbx(glb_path: &Path) {
    if glb_path
        .parent()
        .is_some_and(|parent| parent.ends_with(Path::new("RedDragonEngine").join("FbxImports")))
    {
        let _ = std::fs::remove_file(glb_path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selected_binary_fbx_animation_imports_a_real_clip_when_configured() {
        let Ok(path) = std::env::var("RED_DRAGON_M36_FBX_FIXTURE") else {
            return;
        };
        let bundle = import_binary_fbx_animation_only(Path::new(&path))
            .expect("import configured FBX fixture natively");
        assert!(
            !bundle.skeletons.is_empty(),
            "fixture should provide a skeleton"
        );
        assert!(
            !bundle.animations.is_empty(),
            "fixture should provide animation"
        );
        println!(
            "Native FBX fixture: bones={}, tracks={}, duration_s={:.3}",
            bundle.skeletons[0].bones.len(),
            bundle.animations[0].tracks.len(),
            bundle.animations[0].duration
        );
    }

    #[test]
    fn selected_binary_fbx_conversion_uses_temp_storage_when_configured() {
        let Ok(path) = std::env::var("RED_DRAGON_M36_FBX_CONVERSION_FIXTURE") else {
            return;
        };
        let source = Path::new(&path);
        let converted = convert_fbx_via_blender(source).expect("convert configured FBX fixture");
        assert!(converted.starts_with(std::env::temp_dir()));
        assert!(converted.exists());
        assert!(!source.with_extension("converted.glb").exists());
        cleanup_converted_fbx(&converted);
        assert!(
            !converted.exists(),
            "importer-owned conversion should be cleaned"
        );
    }
}
