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
            if let Ok(mut bundle) = import_gltf(&glb_path) {
                bundle.warnings.push(format!(
                    "Converted Binary FBX via Blender CLI -> {}",
                    glb_path.display()
                ));
                return Ok(bundle);
            }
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
    let out_glb = fbx_path.with_extension("converted.glb");
    let py_expr = format!(
        "import bpy; bpy.ops.wm.read_factory_settings(use_empty=True); bpy.ops.import_scene.fbx(filepath=r'{}'); bpy.ops.export_scene.gltf(filepath=r'{}', export_format='GLB')",
        fbx_path.display(),
        out_glb.display()
    );
    let blender_exe =
        find_blender_executable().unwrap_or_else(|| std::path::PathBuf::from("blender"));
    let status = std::process::Command::new(&blender_exe)
        .args(["--background", "--python-expr", &py_expr])
        .status()
        .with_context(|| format!("Failed launching Blender at '{}'", blender_exe.display()))?;
    if !status.success() || !out_glb.exists() {
        anyhow::bail!("Blender CLI FBX->GLB conversion failed");
    }
    Ok(out_glb)
}
