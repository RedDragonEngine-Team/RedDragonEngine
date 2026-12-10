//! Multi-Format Asset Importer & Texture Optimization Pipeline.
//! Supports:
//! - glTF 2.0 / GLB (Blender, Mixamo-converted rigs, PBR materials, skeletons)
//! - OBJ / MTL (Blender, SketchUp, generic 3D)
//! - FBX (Mixamo, Blender, SketchUp — ASCII mesh parser + Binary header & conversion bridge)
//! - STL (CAD / 3D scan meshes)
//! - Textures: PNG, JPEG, TGA, BMP, HDR (with automatic mipmap chain generation)

pub mod content_packs;
pub mod cooked;
pub mod ddc;
pub mod dragonvault;
pub mod dragonvault_materials;
mod gltf_images;
pub use gltf_images::copy_gltf_with_dependencies;
pub mod interchange;
pub mod mesh_opt;
pub mod opt_analyzer;
pub mod procedural_textures;
pub mod texture_bcn;
pub mod texture_path;

use anyhow::{Context, Result};
use engine_animation::{AnimationClip, Bone, BoneTransform, Keyframe, Skeleton};
use engine_core::material::{Material, MaterialBlendMode, PhysicalSurfaceType};
use engine_core::mesh::{MeshData, SkinWeight, Vertex};
use engine_core::EngineContext;
use glam::{Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ImportedAssetKind {
    Model3D,
    TexturePbr,
    Audio,
    GeoLidar,
    Unknown,
}

/// Classifies any file path into its Engine Asset category by extension.
pub fn classify_asset_path(path: &Path) -> ImportedAssetKind {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    match ext.as_str() {
        "glb" | "gltf" | "fbx" | "obj" | "stl" => ImportedAssetKind::Model3D,
        "png" | "jpg" | "jpeg" | "tga" | "bmp" | "hdr" | "webp" => ImportedAssetKind::TexturePbr,
        "wav" | "ogg" | "mp3" | "flac" => ImportedAssetKind::Audio,
        "geojson" | "xyz" | "las" | "laz" => ImportedAssetKind::GeoLidar,
        _ => ImportedAssetKind::Unknown,
    }
}

/// Unreal Engine 5-style Import Options for 3D Models, Textures, Audio & Geo Assets.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportOptions {
    pub uniform_scale: f32,
    pub rotation_deg: [f32; 3],
    pub recalculate_normals: bool,
    pub generate_collider: bool,
    pub combine_as_single_actor: bool,
    pub auto_convert_binary_fbx: bool,
    pub copy_to_project_content: bool,
    pub spawn_in_level: bool,
    pub create_material_for_texture: bool,
}

impl Default for ImportOptions {
    fn default() -> Self {
        Self {
            uniform_scale: 1.0,
            rotation_deg: [0.0, 0.0, 0.0],
            recalculate_normals: false,
            generate_collider: true,
            combine_as_single_actor: true,
            auto_convert_binary_fbx: true,
            copy_to_project_content: true,
            spawn_in_level: true,
            create_material_for_texture: true,
        }
    }
}

/// Applies scale, Euler rotation, and optional normal recalculation to an imported bundle.
pub fn apply_import_options(bundle: &mut ImportedAssetBundle, opts: &ImportOptions) {
    let scale = opts.uniform_scale.clamp(0.0001, 10000.0);
    let rot = Quat::from_euler(
        glam::EulerRot::XYZ,
        opts.rotation_deg[0].to_radians(),
        opts.rotation_deg[1].to_radians(),
        opts.rotation_deg[2].to_radians(),
    );
    let has_xform = (scale - 1.0).abs() > 1e-5
        || opts.rotation_deg[0].abs() > 1e-4
        || opts.rotation_deg[1].abs() > 1e-4
        || opts.rotation_deg[2].abs() > 1e-4;

    for mesh in &mut bundle.meshes {
        if has_xform {
            for v in &mut mesh.vertices {
                let p = rot * (Vec3::from_array(v.position) * scale);
                let n = (rot * Vec3::from_array(v.normal)).normalize_or_zero();
                v.position = p.to_array();
                v.normal = if n.length_squared() > 0.001 { n.to_array() } else { [0.0, 1.0, 0.0] };
            }
        }
        if opts.recalculate_normals {
            mesh.recalculate_normals();
        }
        mesh.recalculate_bounds();
    }
}

/// Full UE5-style model import with `ImportOptions` (supports automatic Binary FBX -> GLB via Blender!).
pub fn import_model_with_options(
    path: &Path,
    opts: &ImportOptions,
    ctx: &EngineContext,
) -> Result<ImportedAssetBundle> {
    import_model_with_texture_options(path, opts, ctx, None)
}

/// Use a project-local destination for decoded textures when the editor copies the source.
pub fn import_model_with_texture_options(
    path: &Path,
    opts: &ImportOptions,
    ctx: &EngineContext,
    texture_dir: Option<&Path>,
) -> Result<ImportedAssetBundle> {
    let import_gltf_model = |source| match texture_dir {
        Some(directory) => import_gltf_with_texture_dir(source, directory),
        None => import_gltf(source),
    };
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();

    let mut bundle = if ext == "fbx" && opts.auto_convert_binary_fbx {
        match import_fbx(path) {
            Ok(b) if !b.meshes.is_empty() => b,
            _ => {
                // Binary FBX or empty ASCII -> convert via local Blender CLI!
                let glb = convert_fbx_via_blender(path)?;
                let mut b = import_gltf_model(&glb)?;
                b.source_path = path.display().to_string();
                b.warnings.push(format!("Auto-converted Binary FBX via Blender -> {}", glb.display()));
                b
            }
        }
    } else if matches!(ext.as_str(), "gltf" | "glb") {
        import_gltf_model(path)?
    } else {
        import_model(path)?
    };

    apply_import_options(&mut bundle, opts);

    // Run Interchange validation, optional auto-repair & skeleton validation on every import (§2)
    for mesh in &mut bundle.meshes {
        let mut report = interchange::analyze_mesh(mesh);
        if report.is_valid() && report.degenerate_triangles > 0 {
            let removed = interchange::remove_degenerate_triangles(mesh);
            if removed > 0 {
                bundle.warnings.push(format!("[{}] Removed {removed} degenerate base triangles", mesh.name));
                report = interchange::analyze_mesh(mesh);
            }
        }
        for warning in report.warnings {
            bundle.warnings.push(format!("[{}] {warning}", mesh.name));
        }
        for error in report.errors {
            bundle.warnings.push(format!("[{}] ERROR: {error}", mesh.name));
        }
    }
    for skel in &bundle.skeletons {
        for sw in interchange::validate_skeleton(skel, 256) {
            bundle.warnings.push(sw);
        }
    }

    {
        let mut mats = ctx.materials.write();
        for m in &bundle.materials {
            mats.insert(m.clone());
        }
    }
    {
        let mut reg = ctx.asset_registry.write();
        for mesh in &bundle.meshes {
            reg.register_mesh(mesh.name.clone(), mesh.clone(), false);
        }
    }
    ctx.logger.info(
        "AssetImporter",
        format!(
            "Imported '{}' ({} meshes, {} materials, {} skeletons, {} anims)",
            path.display(),
            bundle.meshes.len(),
            bundle.materials.len(),
            bundle.skeletons.len(),
            bundle.animations.len()
        ),
    );
    Ok(bundle)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportedAssetBundle {
    pub source_path: String,
    pub meshes: Vec<MeshData>,
    pub materials: Vec<Material>,
    pub skeletons: Vec<Skeleton>,
    #[serde(default)]
    pub animations: Vec<AnimationClip>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct TextureAsset {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub mip_levels: Vec<(u32, u32, Vec<u8>)>, // RGBA8 mipmap chain
}

/// Auto-detect format by extension and import into `ImportedAssetBundle`.
pub fn import_model(path: &Path) -> Result<ImportedAssetBundle> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();

    match ext.as_str() {
        "gltf" | "glb" => import_gltf(path),
        "obj" => import_obj(path),
        "fbx" => import_fbx(path),
        "stl" => import_stl(path),
        other => anyhow::bail!("Unsupported 3D asset format '.{}' (supported: gltf, glb, obj, fbx, stl)", other),
    }
}

/// Import a model and register all meshes & materials directly into `EngineContext`.
pub fn import_model_into_context(path: &Path, ctx: &EngineContext) -> Result<ImportedAssetBundle> {
    let bundle = import_model(path)?;
    {
        let mut mats = ctx.materials.write();
        for m in &bundle.materials {
            mats.insert(m.clone());
        }
    }
    {
        let mut reg = ctx.asset_registry.write();
        for mesh in &bundle.meshes {
            reg.register_mesh(mesh.name.clone(), mesh.clone(), false);
        }
    }
    ctx.logger.info(
        "AssetImporter",
        format!(
            "Imported '{}' ({} meshes, {} materials, {} skeletons)",
            path.display(),
            bundle.meshes.len(),
            bundle.materials.len(),
            bundle.skeletons.len()
        ),
    );
    Ok(bundle)
}

pub fn import_gltf(path: &Path) -> Result<ImportedAssetBundle> {
    let directory = cooked::DerivedDataCache::default_local().root_dir.join("gltf_images");
    import_gltf_with_texture_dir(path, &directory)
}

/// Import a glTF/GLB and place its decoded textures in the caller's asset directory.
pub fn import_gltf_with_texture_dir(path: &Path, texture_dir: &Path) -> Result<ImportedAssetBundle> {
    let (doc, buffers, images) = gltf::import(path)
        .with_context(|| format!("Failed to import glTF/GLB '{}'", path.display()))?;

    let mut images = gltf_images::GltfImages::new(&images, texture_dir.to_path_buf());
    let mut warnings = Vec::new();
    let mut materials = Vec::new();
    let mut material_uv_sets = Vec::new();
    for (i, mat) in doc.materials().enumerate() {
        let pbr = mat.pbr_metallic_roughness();
        let name = mat.name().map(String::from).unwrap_or_else(|| format!("gltf_mat_{}", i));
        let low = name.to_lowercase();
        let has_mr_tex = pbr.metallic_roughness_texture().is_some();
        let is_metal_named = low.contains("metal")
            || low.contains("chrome")
            || low.contains("steel")
            || low.contains("iron")
            || low.contains("gold")
            || low.contains("brass");

        let mut m = Material::preset(name, PhysicalSurfaceType::Custom);
        m.base_color = pbr.base_color_factor();
        m.linear_color_factors = true;
        m.emissive = mat.emissive_factor();
        m.emissive_strength = if m.emissive.iter().any(|&value| value > 0.0) { 1.0 } else { 0.0 };
        m.alpha_cutoff = mat.alpha_cutoff().unwrap_or(0.5).clamp(0.0, 1.0);
        m.double_sided = mat.double_sided();
        m.blend_mode = match mat.alpha_mode() {
            gltf::material::AlphaMode::Opaque => MaterialBlendMode::Opaque,
            gltf::material::AlphaMode::Mask => MaterialBlendMode::Masked,
            gltf::material::AlphaMode::Blend => MaterialBlendMode::Translucent,
        };
        m.opacity = if m.blend_mode == MaterialBlendMode::Opaque { 1.0 } else { m.base_color[3] };

        let mut selected_uv = None;
        let mut bind = |texture: gltf::Texture<'_>, uv, semantic, force_opaque, slot: usize| {
            if let Some(selected) = selected_uv.filter(|&selected| uv != selected) {
                warnings.push(format!(
                    "Material '{}' {semantic} uses TEXCOORD_{uv}; the single UV stream uses TEXCOORD_{selected}. The map was skipped.",
                    m.name
                ));
                return Ok(None);
            }
            selected_uv = Some(uv);
            m.texture_samplers[slot] = Some(gltf_images::material_sampler(texture.sampler()));
            images.texture_path(texture.source().index(), force_opaque).map(Some)
        };
        if let Some(info) = pbr.base_color_texture() {
            let force_opaque = m.blend_mode == MaterialBlendMode::Opaque;
            m.albedo_texture = bind(info.texture(), info.tex_coord(), "base color", force_opaque, 0)?;
        }
        if let Some(info) = mat.normal_texture() {
            m.normal_texture = bind(info.texture(), info.tex_coord(), "normal", false, 1)?;
        }
        if let Some(info) = pbr.metallic_roughness_texture() {
            m.metallic_roughness_texture = bind(info.texture(), info.tex_coord(), "metallic/roughness", false, 2)?;
        }
        if let Some(info) = mat.emissive_texture() {
            m.emissive_texture = bind(info.texture(), info.tex_coord(), "emissive", false, 3)?;
        }
        material_uv_sets.push(selected_uv.unwrap_or(0));


        // Prevent glTF 2.0 default metallicFactor=1.0 / Phong-converted plastic sheen on character skin, hair & clothes!
        if low.contains("skin") || low.contains("body") || low.contains("face") || low.contains("head") {
            m.metallic = 0.0;
            m.roughness = pbr.roughness_factor().clamp(0.58, 0.85);
            m.shading_model = engine_core::material::MaterialShadingModel::Subsurface;
        } else if low.contains("eye") && !low.contains("lash") && !low.contains("brow") {
            m.metallic = 0.0;
            m.roughness = 0.08;
        } else if low.contains("hair") || low.contains("lash") || low.contains("brow") || low.contains("beard") {
            m.metallic = 0.0;
            m.roughness = pbr.roughness_factor().clamp(0.64, 0.88);
        } else if low.contains("shirt")
            || low.contains("top")
            || low.contains("pants")
            || low.contains("bottom")
            || low.contains("cloth")
            || low.contains("fabric")
            || low.contains("jeans")
        {
            m.metallic = 0.0;
            m.roughness = pbr.roughness_factor().clamp(0.76, 0.94);
        } else if low.contains("shoe") || low.contains("boot") || low.contains("leather") {
            m.metallic = 0.0;
            m.roughness = pbr.roughness_factor().clamp(0.44, 0.72);
        } else {
            m.metallic = if !has_mr_tex && !is_metal_named && pbr.metallic_factor() >= 0.99 {
                0.0
            } else {
                pbr.metallic_factor()
            };
            m.roughness = pbr.roughness_factor();
        }
        materials.push(m);
    }

    // A glTF mesh may be instantiated with several skins. Its nonzero joint
    // references must fit every palette, so validate against the smallest one.
    let mut skin_palette_sizes: HashMap<usize, usize> = HashMap::new();
    for node in doc.nodes() {
        if let (Some(mesh), Some(skin)) = (node.mesh(), node.skin()) {
            let size = skin.joints().count();
            skin_palette_sizes.entry(mesh.index())
                .and_modify(|previous| *previous = (*previous).min(size))
                .or_insert(size);
        }
    }
    let mut meshes = Vec::new();
    for (mi, mesh) in doc.meshes().enumerate() {
        let base_name = mesh.name().map(String::from).unwrap_or_else(|| format!("gltf_mesh_{}", mi));
        for (pi, prim) in mesh.primitives().enumerate() {
            let reader = prim.reader(|b| Some(&buffers[b.index()]));
            let positions: Vec<[f32; 3]> = match reader.read_positions() {
                Some(it) => it.collect(),
                None => continue,
            };
            let normals: Vec<[f32; 3]> = reader
                .read_normals()
                .map(|it| it.collect())
                .unwrap_or_else(|| vec![[0.0, 1.0, 0.0]; positions.len()]);
            let uv_set = prim.material().index().and_then(|i| material_uv_sets.get(i)).copied().unwrap_or(0);
            let tex_coords = reader.read_tex_coords(uv_set);
            if tex_coords.is_none() && uv_set != 0 {
                warnings.push(format!("Mesh '{base_name}' primitive {pi} is missing TEXCOORD_{uv_set}"));
            }
            let uvs: Vec<[f32; 2]> = tex_coords
                .map(|t| t.into_f32().collect())
                .unwrap_or_else(|| vec![[0.0, 0.0]; positions.len()]);
            let colors: Option<Vec<[f32; 4]>> = reader
                .read_colors(0)
                .map(|c| c.into_rgba_f32().collect());

            let force_opaque = prim.material().alpha_mode() == gltf::material::AlphaMode::Opaque;
            let vertices: Vec<Vertex> = (0..positions.len())
                .map(|i| {
                    let mut color = colors.as_ref().and_then(|c| c.get(i).copied()).unwrap_or([1.0; 4]);
                    if force_opaque {
                        color[3] = 1.0;
                    }
                    Vertex {
                        position: positions[i],
                        normal: *normals.get(i).unwrap_or(&[0.0, 1.0, 0.0]),
                        uv: *uvs.get(i).unwrap_or(&[0.0, 0.0]),
                        color,
                    }
                })
                .collect();

            let indices: Vec<u32> = reader
                .read_indices()
                .map(|idx| idx.into_u32().collect())
                .unwrap_or_else(|| (0..vertices.len() as u32).collect());

            let mut skin_weights = Vec::new();
            if let (Some(joints), Some(weights)) = (reader.read_joints(0), reader.read_weights(0)) {
                for (j, w) in joints.into_u16().zip(weights.into_f32()) {
                    skin_weights.push(SkinWeight { joints: j, weights: w });
                }
            }

            let mut md = MeshData::new(format!("{}_p{}", base_name, pi), vertices, indices);
            md.skin_weights = skin_weights;
            if let Some(&size) = skin_palette_sizes.get(&mi) {
                if md.skin_weights.is_empty() {
                    warnings.push(format!("[{}] ERROR: skin is bound but JOINTS_0/WEIGHTS_0 is missing", md.name));
                } else {
                    let invalid = interchange::count_invalid_bone_influences(&md, size);
                    if invalid > 0 {
                        warnings.push(format!(
                            "[{}] ERROR: {} active influences exceed the bound skin palette of {size} joints",
                            md.name, invalid,
                        ));
                    }
                }
            }

            if let Some(mat_idx) = prim.material().index() {
                if let Some(m) = materials.get(mat_idx) {
                    md.material_name = m.name.clone();
                }
            }
            meshes.push(md);
        }
    }

    // Build glTF node -> parent node & local matrix lookup across the entire document
    let mut node_parent: HashMap<usize, usize> = HashMap::new();
    let mut node_local_mat: HashMap<usize, Mat4> = HashMap::new();
    for node in doc.nodes() {
        node_local_mat.insert(node.index(), Mat4::from_cols_array_2d(&node.transform().matrix()));
        for child in node.children() {
            node_parent.insert(child.index(), node.index());
        }
    }
    let world_mat_of = |mut idx: usize| -> Mat4 {
        let mut m = Mat4::IDENTITY;
        let mut guard = 0;
        while guard < 64 {
            if let Some(&lm) = node_local_mat.get(&idx) {
                m = lm * m;
            }
            if let Some(&p) = node_parent.get(&idx) {
                idx = p;
            } else {
                break;
            }
            guard += 1;
        }
        m
    };

    // Build skeletons with real parent bone indices & node->bone mapping
    let mut skeletons = Vec::new();
    let mut node_to_bone: HashMap<usize, usize> = HashMap::new();
    for (si, skin) in doc.skins().enumerate() {
        let reader = skin.reader(|b| Some(&buffers[b.index()]));
        let ibms: Vec<Mat4> = reader
            .read_inverse_bind_matrices()
            .map(|it| it.map(|m| Mat4::from_cols_array_2d(&m)).collect())
            .unwrap_or_default();

        let joint_nodes: Vec<gltf::Node<'_>> = skin.joints().collect();
        let mut local_map: HashMap<usize, usize> = HashMap::new();
        for (bi, node) in joint_nodes.iter().enumerate() {
            local_map.insert(node.index(), bi);
            if si == 0 {
                node_to_bone.insert(node.index(), bi);
            }
        }

        let bones: Vec<Bone> = joint_nodes
            .iter()
            .enumerate()
            .map(|(bi, node)| {
                let (t, r, s) = node.transform().decomposed();
                let parent_bone = node_parent
                    .get(&node.index())
                    .and_then(|p_node| local_map.get(p_node).copied());
                Bone {
                    name: node.name().map(String::from).unwrap_or_else(|| format!("Bone_{}", bi)),
                    parent: parent_bone,
                    local_bind_pose: BoneTransform {
                        translation: Vec3::from_array(t),
                        rotation: Quat::from_xyzw(r[0], r[1], r[2], r[3]),
                        scale: Vec3::from_array(s),
                    },
                    inverse_bind_matrix: *ibms.get(bi).unwrap_or(&Mat4::IDENTITY),
                }
            })
            .collect();
        // Compute the Armature/parent world transform above the root joint (crucial for Mixamo 0.01 scale + 90° X!)
        let root_transform = joint_nodes
            .iter()
            .find(|n| {
                node_parent
                    .get(&n.index())
                    .and_then(|p| local_map.get(p))
                    .is_none()
            })
            .and_then(|root_joint| node_parent.get(&root_joint.index()).copied())
            .map(&world_mat_of)
            .unwrap_or(Mat4::IDENTITY);

        skeletons.push(Skeleton {
            name: skin.name().map(String::from).unwrap_or_else(|| format!("Skeleton_{}", si)),
            bones,
            root_transform,
        });
    }

    // Parse glTF 2.0 Skeletal Animations into `AnimationClip`s (Idle, Walking, etc.)
    let mut animations = Vec::new();
    let base_skel = skeletons.first();
    for (ai, anim) in doc.animations().enumerate() {
        let clip_name = anim.name().map(String::from).unwrap_or_else(|| format!("Anim_{}", ai));
        let mut per_bone_t: HashMap<usize, Vec<(f32, Vec3)>> = HashMap::new();
        let mut per_bone_r: HashMap<usize, Vec<(f32, Quat)>> = HashMap::new();
        let mut per_bone_s: HashMap<usize, Vec<(f32, Vec3)>> = HashMap::new();
        let mut max_time: f32 = 0.0;

        for ch in anim.channels() {
            let target_node = ch.target().node().index();
            let Some(&bone_idx) = node_to_bone.get(&target_node) else {
                continue;
            };
            let reader = ch.reader(|b| Some(&buffers[b.index()]));
            let Some(times_iter) = reader.read_inputs() else { continue };
            let times: Vec<f32> = times_iter.collect();
            if let Some(&last_t) = times.last() {
                max_time = max_time.max(last_t);
            }
            if let Some(outputs) = reader.read_outputs() {
                match outputs {
                    gltf::animation::util::ReadOutputs::Translations(it) => {
                        let pairs: Vec<(f32, Vec3)> = times.iter().copied().zip(it.map(Vec3::from_array)).collect();
                        per_bone_t.insert(bone_idx, pairs);
                    }
                    gltf::animation::util::ReadOutputs::Rotations(rot) => {
                        let pairs: Vec<(f32, Quat)> = times
                            .iter()
                            .copied()
                            .zip(rot.into_f32().map(|q| Quat::from_xyzw(q[0], q[1], q[2], q[3]).normalize()))
                            .collect();
                        per_bone_r.insert(bone_idx, pairs);
                    }
                    gltf::animation::util::ReadOutputs::Scales(it) => {
                        let pairs: Vec<(f32, Vec3)> = times.iter().copied().zip(it.map(Vec3::from_array)).collect();
                        per_bone_s.insert(bone_idx, pairs);
                    }
                    _ => {}
                }
            }
        }

        // Resample each animated bone at clean 24 FPS keyframes so T/R/S stay perfectly synchronized
        let mut tracks: HashMap<usize, Vec<Keyframe>> = HashMap::new();
        let mut animated_bones: Vec<usize> = per_bone_t
            .keys()
            .chain(per_bone_r.keys())
            .chain(per_bone_s.keys())
            .copied()
            .collect();
        animated_bones.sort_unstable();
        animated_bones.dedup();

        let sample_count = ((max_time * 24.0).ceil() as usize).clamp(2, 180);
        for bi in animated_bones {
            let bind = base_skel
                .and_then(|s| s.bones.get(bi))
                .map(|b| b.local_bind_pose)
                .unwrap_or_default();
            let mut kfs = Vec::with_capacity(sample_count + 1);
            for si in 0..=sample_count {
                let t = if sample_count > 0 { (si as f32 / sample_count as f32) * max_time } else { 0.0 };
                let tr = sample_vec3(per_bone_t.get(&bi), t, bind.translation);
                let rot = sample_quat(per_bone_r.get(&bi), t, bind.rotation);
                let sc = sample_vec3(per_bone_s.get(&bi), t, bind.scale);
                kfs.push(Keyframe {
                    time: t,
                    transform: BoneTransform { translation: tr, rotation: rot, scale: sc },
                });
            }
            tracks.insert(bi, kfs);
        }

        if !tracks.is_empty() && max_time > 0.0 {
            animations.push(AnimationClip {
                name: clip_name,
                duration: max_time,
                looping: true,
                tracks,
                notifies: Vec::new(),
            });
        }
    }

    Ok(ImportedAssetBundle {
        source_path: path.display().to_string(),
        meshes,
        materials,
        skeletons,
        animations,
        warnings,
    })
}

pub fn normalize_bone_name(name: &str) -> String {
    let lower = name.to_lowercase();
    // Strip any armature/namespace prefix before `:` or `|` (handles `mixamorig:`, `mixamorig5:`, `Armature|`, etc.)
    let after_ns = lower
        .rsplit_once(':')
        .map(|(_, tail)| tail)
        .or_else(|| lower.rsplit_once('|').map(|(_, tail)| tail))
        .unwrap_or(&lower);
    let stripped = after_ns
        .strip_prefix("mixamorig_")
        .or_else(|| after_ns.strip_prefix("mixamorig"))
        .or_else(|| after_ns.strip_prefix("bip01_"))
        .or_else(|| after_ns.strip_prefix("valvebiped.bip01_"))
        .unwrap_or(after_ns);
    stripped.chars().filter(|c| c.is_ascii_alphanumeric()).collect()
}

/// Imports animation-only glTF/GLB clips (e.g. Mixamo `FastRun.glb`, `PistolIdle.glb`, `Shooting.glb`)
/// and retargets their channels by normalized bone name directly onto `target_skel`.
pub fn import_gltf_animations_for_skeleton(path: &Path, target_skel: &Skeleton) -> Result<Vec<AnimationClip>> {
    let (doc, buffers, _images) = gltf::import(path)
        .with_context(|| format!("Failed to import glTF animation '{}'", path.display()))?;

    let mut bone_by_norm: HashMap<String, usize> = HashMap::new();
    for (bi, b) in target_skel.bones.iter().enumerate() {
        bone_by_norm.insert(normalize_bone_name(&b.name), bi);
    }

    let mut node_to_bone: HashMap<usize, usize> = HashMap::new();
    for node in doc.nodes() {
        if let Some(n) = node.name() {
            if let Some(&bi) = bone_by_norm.get(&normalize_bone_name(n)) {
                node_to_bone.insert(node.index(), bi);
            }
        }
    }

    let mut animations = Vec::new();
    for (ai, anim) in doc.animations().enumerate() {
        let clip_name = anim
            .name()
            .map(String::from)
            .unwrap_or_else(|| format!("Anim_{}", ai));
        let mut per_bone_t: HashMap<usize, Vec<(f32, Vec3)>> = HashMap::new();
        let mut per_bone_r: HashMap<usize, Vec<(f32, Quat)>> = HashMap::new();
        let mut per_bone_s: HashMap<usize, Vec<(f32, Vec3)>> = HashMap::new();
        let mut max_time: f32 = 0.0;

        for ch in anim.channels() {
            let target_node = ch.target().node().index();
            let Some(&bone_idx) = node_to_bone.get(&target_node) else {
                continue;
            };
            let reader = ch.reader(|b| Some(&buffers[b.index()]));
            let Some(times_iter) = reader.read_inputs() else { continue };
            let times: Vec<f32> = times_iter.collect();
            if let Some(&last_t) = times.last() {
                max_time = max_time.max(last_t);
            }
            if let Some(outputs) = reader.read_outputs() {
                match outputs {
                    gltf::animation::util::ReadOutputs::Translations(it) => {
                        per_bone_t.insert(bone_idx, times.iter().copied().zip(it.map(Vec3::from_array)).collect());
                    }
                    gltf::animation::util::ReadOutputs::Rotations(rot) => {
                        per_bone_r.insert(
                            bone_idx,
                            times
                                .iter()
                                .copied()
                                .zip(rot.into_f32().map(|q| Quat::from_xyzw(q[0], q[1], q[2], q[3]).normalize()))
                                .collect(),
                        );
                    }
                    gltf::animation::util::ReadOutputs::Scales(it) => {
                        per_bone_s.insert(bone_idx, times.iter().copied().zip(it.map(Vec3::from_array)).collect());
                    }
                    _ => {}
                }
            }
        }

        let mut tracks: HashMap<usize, Vec<Keyframe>> = HashMap::new();
        let mut animated_bones: Vec<usize> = per_bone_t
            .keys()
            .chain(per_bone_r.keys())
            .chain(per_bone_s.keys())
            .copied()
            .collect();
        animated_bones.sort_unstable();
        animated_bones.dedup();

        let sample_count = ((max_time * 30.0).ceil() as usize).clamp(2, 240);
        for bi in animated_bones {
            let bind = target_skel
                .bones
                .get(bi)
                .map(|b| b.local_bind_pose)
                .unwrap_or_default();
            let mut kfs = Vec::with_capacity(sample_count + 1);
            for si in 0..=sample_count {
                let t = if sample_count > 0 { (si as f32 / sample_count as f32) * max_time } else { 0.0 };
                let tr = sample_vec3(per_bone_t.get(&bi), t, bind.translation);
                let rot = sample_quat(per_bone_r.get(&bi), t, bind.rotation);
                let sc = sample_vec3(per_bone_s.get(&bi), t, bind.scale);
                kfs.push(Keyframe {
                    time: t,
                    transform: BoneTransform { translation: tr, rotation: rot, scale: sc },
                });
            }
            tracks.insert(bi, kfs);
        }

        if !tracks.is_empty() && max_time > 0.0 {
            animations.push(AnimationClip {
                name: clip_name,
                duration: max_time,
                looping: true,
                tracks,
                notifies: Vec::new(),
            });
        }
    }
    Ok(animations)
}

fn sample_vec3(keys: Option<&Vec<(f32, Vec3)>>, time: f32, fallback: Vec3) -> Vec3 {
    let Some(ks) = keys else { return fallback };
    if ks.is_empty() { return fallback; }
    if ks.len() == 1 || time <= ks[0].0 { return ks[0].1; }
    for w in ks.windows(2) {
        if time >= w[0].0 && time <= w[1].0 {
            let a = (time - w[0].0) / (w[1].0 - w[0].0).max(1e-5);
            return w[0].1.lerp(w[1].1, a);
        }
    }
    ks.last().unwrap().1
}

fn sample_quat(keys: Option<&Vec<(f32, Quat)>>, time: f32, fallback: Quat) -> Quat {
    let Some(ks) = keys else { return fallback };
    if ks.is_empty() { return fallback; }
    if ks.len() == 1 || time <= ks[0].0 { return ks[0].1; }
    for w in ks.windows(2) {
        if time >= w[0].0 && time <= w[1].0 {
            let a = (time - w[0].0) / (w[1].0 - w[0].0).max(1e-5);
            return w[0].1.slerp(w[1].1, a);
        }
    }
    ks.last().unwrap().1
}

pub mod fbx_binary_anim;
pub mod fbx_stl_loader;
pub mod obj_loader;

pub use fbx_stl_loader::{
    convert_fbx_via_blender, find_blender_executable, import_fbx, import_stl, load_texture_with_mipmaps,
};
pub use obj_loader::{import_obj, merge_meshes_by_material};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_remy_glb_skeleton_and_animations() {
        let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/characters/remy/Remy.glb");
        if !p.exists() {
            return;
        }
        let bundle = import_gltf(&p).expect("import Remy.glb");
        println!(
            "REMY: meshes={} mats={} skels={} anims={:?}",
            bundle.meshes.len(),
            bundle.materials.len(),
            bundle.skeletons.len(),
            bundle.animations.iter().map(|a| (&a.name, a.duration, a.tracks.len())).collect::<Vec<_>>()
        );
        for m in &bundle.meshes {
            let a = m.aabb();
            println!("  mesh={} verts={} sw={} mat={} aabb=({:?}..{:?})", m.name, m.vertices.len(), m.skin_weights.len(), m.material_name, a.min, a.max);
        }
        let skel = &bundle.skeletons[0];
        println!("  skel={} bones={}", skel.name, skel.bones.len());
        let idle = bundle.animations.iter().find(|a| a.name.to_lowercase().contains("idle")).unwrap();
        let poses: Vec<BoneTransform> = skel.bones.iter().enumerate().map(|(i, b)| idle.sample_bone(i, 0.5, b.local_bind_pose)).collect();
        let mats = skel.compute_skin_matrices(&poses);
        let skinned = engine_animation::apply_cpu_skinning(&bundle.meshes[0], &mats);
        let sa = skinned.aabb();
        println!("  SKINNED Body aabb=({:?}..{:?}) height={:.3}", sa.min, sa.max, sa.max.y - sa.min.y);
        if let Some(shoes) = bundle.meshes.iter().find(|m| m.name.to_lowercase().contains("shoe")) {
            for clip in &bundle.animations {
                let p: Vec<BoneTransform> = skel.bones.iter().enumerate().map(|(i, b)| clip.sample_bone(i, clip.duration * 0.5, b.local_bind_pose)).collect();
                let m = skel.compute_skin_matrices(&p);
                let sv = engine_animation::apply_cpu_skinning_vertices(shoes, &m);
                let my = sv.iter().map(|v| v.position[1]).fold(f32::INFINITY, f32::min);
                assert!(my.abs() < 0.25, "Remy shoes in '{}' should remain grounded, got min_y={:.4}", clip.name, my);
            }
        }
        assert!(!bundle.meshes.is_empty());
        assert!(!bundle.animations.is_empty());

        // Verify companion Mixamo animation-only GLB clips retarget onto Remy's skeleton
        let remy_dir = p.parent().unwrap();
        for fname in ["FastRun.glb", "PistolIdle.glb", "Shooting.glb"] {
            let cp = remy_dir.join(fname);
            if cp.exists() {
                let extra = import_gltf_animations_for_skeleton(&cp, skel).expect("import companion clip");
                assert!(!extra.is_empty(), "{} should contain at least 1 animation clip", fname);
                assert!(extra[0].tracks.len() >= 40, "{} should retarget >= 40 Remy bones, got {}", fname, extra[0].tracks.len());
                assert!(extra[0].duration > 0.1, "{} duration should be > 0.1s", fname);
            }
        }
    }

    #[test]
    fn test_import_options_and_asset_classification() {
        assert_eq!(classify_asset_path(Path::new("hero.fbx")), ImportedAssetKind::Model3D);
        assert_eq!(classify_asset_path(Path::new("albedo.png")), ImportedAssetKind::TexturePbr);
        assert_eq!(classify_asset_path(Path::new("footstep.wav")), ImportedAssetKind::Audio);
        assert_eq!(classify_asset_path(Path::new("palermo.geojson")), ImportedAssetKind::GeoLidar);
        assert_eq!(classify_asset_path(Path::new("survey.las")), ImportedAssetKind::GeoLidar);
        assert_eq!(classify_asset_path(Path::new("survey.laz")), ImportedAssetKind::GeoLidar);

        let mut bundle = ImportedAssetBundle {
            source_path: "test.obj".into(),
            meshes: vec![MeshData::cube(1.0)],
            materials: vec![],
            skeletons: vec![],
            animations: vec![],
            warnings: vec![],
        };
        let opts = ImportOptions {
            uniform_scale: 2.0,
            rotation_deg: [0.0, 90.0, 0.0],
            recalculate_normals: true,
            ..Default::default()
        };
        apply_import_options(&mut bundle, &opts);
        let aabb = bundle.meshes[0].aabb();
        assert!((aabb.max.x - 1.0).abs() < 1e-3, "Scaled cube half-extent should be 1.0");
    }

    #[test]
    fn test_sponza_benchmark_obj_and_mtl_textures() {
        let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/sponza/sponza.obj");
        if !p.exists() {
            return;
        }
        let mut bundle = import_obj(&p).expect("import Sponza OBJ");
        apply_import_options(&mut bundle, &ImportOptions { uniform_scale: 0.01, ..Default::default() });
        let merged = merge_meshes_by_material(bundle.meshes, "Sponza");
        let tex_count = bundle.materials.iter().filter(|m| m.albedo_texture.is_some()).count();
        assert!(merged.len() >= 15 && merged.len() <= 40, "Expected ~25 batched Sponza material meshes, got {}", merged.len());
        assert!(tex_count >= 15, "Expected Sponza diffuse TGA textures resolved, got {}", tex_count);
    }

    #[test]
    fn test_zombie_glb_and_animations() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/characters/zombie");
        let glb = dir.join("Zombie.glb");
        if !glb.exists() {
            return;
        }
        let bundle = import_gltf(&glb).expect("import Zombie.glb");
        assert!(!bundle.meshes.is_empty(), "Zombie.glb should contain skinned meshes");
        assert!(!bundle.skeletons.is_empty(), "Zombie.glb should contain a Mixamo skeleton");
        let skel = &bundle.skeletons[0];
        for fname in ["ZombieIdle.glb", "ZombieWalk.glb", "ZombieAttack.glb", "ZombieDeath.glb"] {
            let cp = dir.join(fname);
            let extra = import_gltf_animations_for_skeleton(&cp, skel).expect("import Zombie animation");
            assert!(!extra.is_empty(), "{} should contain at least 1 clip", fname);
            assert!(extra[0].tracks.len() >= 40, "{} should retarget >= 40 Zombie bones", fname);
        }
    }
}
