//! Multi-Format Asset Importer & Texture Optimization Pipeline.
//! Supports:
//! - glTF 2.0 / GLB (Blender, Mixamo-converted rigs, PBR materials, skeletons)
//! - OBJ / MTL (Blender, SketchUp, generic 3D)
//! - FBX (Mixamo, Blender, SketchUp — ASCII mesh parser + Binary header & conversion bridge)
//! - STL (CAD / 3D scan meshes)
//! - Textures: PNG, JPEG, TGA, BMP, HDR (with automatic mipmap chain generation)

pub mod content_packs;
pub mod player_clips;
pub mod cooked;
pub mod ddc;
pub mod dependency_validator;
pub mod dragon_geometry;
pub mod dragon_material_pipeline;
pub mod dragonvault;
pub mod dragonvault_collections;
pub mod dragonvault_materials;
mod gltf_images;
mod gltf_spec_gloss;
pub use gltf_images::copy_gltf_with_dependencies;
pub mod import_manager;
pub mod interchange;
pub mod mesh_opt;
pub mod opt_analyzer;
pub mod procedural_textures;
pub mod semantic_classifier;
pub mod texture_bcn;
pub mod texture_path;

use anyhow::{Context, Result};
use engine_animation::{AnimationClip, Bone, BoneTransform, Keyframe, Skeleton};
use engine_core::material::{Material, MaterialBlendMode, PhysicalSurfaceType};
use engine_core::mesh::{MeshData, SkinWeight, Vertex};
use engine_core::EngineContext;
use glam::{Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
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
                v.normal = if n.length_squared() > 0.001 {
                    n.to_array()
                } else {
                    [0.0, 1.0, 0.0]
                };
            }
            for t in &mut mesh.tangents {
                let tv = (rot * Vec3::new(t[0], t[1], t[2])).normalize_or_zero();
                if tv.length_squared() > 1e-6 {
                    t[0] = tv.x;
                    t[1] = tv.y;
                    t[2] = tv.z;
                }
            }
            for morph in &mut mesh.morph_targets {
                for delta in &mut morph.position_deltas {
                    *delta = (rot * Vec3::from_array(*delta) * scale).to_array();
                }
                for delta in morph
                    .normal_deltas
                    .iter_mut()
                    .chain(&mut morph.tangent_deltas)
                {
                    *delta = (rot * Vec3::from_array(*delta)).to_array();
                }
            }
        }
        if opts.recalculate_normals {
            mesh.recalculate_normals();
        }
        mesh.recalculate_bounds();
    }
    if has_xform {
        let xf = Mat4::from_scale_rotation_translation(Vec3::splat(scale), rot, Vec3::ZERO);
        for inst in &mut bundle.node_instances {
            inst.world_matrix =
                (xf * Mat4::from_cols_array_2d(&inst.world_matrix)).to_cols_array_2d();
        }
        for l in &mut bundle.punctual_lights {
            let p = rot * (Vec3::from_array(l.world_position) * scale);
            let d = (rot * Vec3::from_array(l.world_direction)).normalize_or_zero();
            let q = (rot * Quat::from_array(l.world_rotation)).normalize();
            l.world_position = p.to_array();
            if d.length_squared() > 1e-6 {
                l.world_direction = d.to_array();
            }
            l.world_rotation = q.to_array();
            l.component.radius = (l.component.radius * scale).clamp(0.25, 10_000.0);
        }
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
            Ok(b) if !b.meshes.is_empty() || !b.animations.is_empty() => b,
            _ => {
                // Binary FBX or empty ASCII -> convert via local Blender CLI!
                let glb = convert_fbx_via_blender(path)?;
                let imported = import_gltf_model(&glb);
                crate::fbx_stl_loader::cleanup_converted_fbx(&glb);
                let mut b = imported?;
                b.source_path = path.display().to_string();
                b.warnings.push(
                    "Auto-converted Binary FBX via Blender; temporary intermediate cleaned after import"
                        .into(),
                );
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
    let requires_mesh_binding = bundle.gltf_diagnostics.is_some();
    for mesh in &mut bundle.meshes {
        let binding = bundle.mesh_skeleton_bindings.get(&mesh.name).copied();
        let mesh_bone_count = if requires_mesh_binding && binding.is_none() {
            None
        } else {
            interchange::validation_skeleton(&bundle.skeletons, binding)
                .map(|skeleton| skeleton.bones.len())
        };
        if !mesh.skin_weights.is_empty() && mesh_bone_count.is_none() {
            let diagnostic = match binding {
                Some(index) => format!("ERROR: mesh references missing skeleton {index}"),
                None => format!(
                    "skin joint indices cannot be validated without a mesh-to-skeleton binding ({} skeletons)",
                    bundle.skeletons.len()
                ),
            };
            bundle
                .warnings
                .push(format!("[{}] {diagnostic}", mesh.name));
        }
        let mut report = interchange::analyze_mesh_with_bone_count(mesh, mesh_bone_count);
        if report.is_valid() && report.degenerate_triangles > 0 {
            let removed = interchange::remove_degenerate_triangles(mesh);
            if removed > 0 {
                bundle.warnings.push(format!(
                    "[{}] Removed {removed} degenerate base triangles",
                    mesh.name
                ));
                report = interchange::analyze_mesh_with_bone_count(mesh, mesh_bone_count);
            }
        }
        for warning in report.warnings {
            bundle.warnings.push(format!("[{}] {warning}", mesh.name));
        }
        for error in report.errors {
            bundle
                .warnings
                .push(format!("[{}] ERROR: {error}", mesh.name));
        }
    }
    for skel in &bundle.skeletons {
        for sw in interchange::validate_skeleton(skel, 256) {
            bundle.warnings.push(sw);
        }
    }
    let (animation_warnings, animation_errors) = interchange::validate_animation_clips(
        &bundle.animations,
        &bundle.skeletons,
        &bundle.animation_skeleton_bindings,
    );
    for warning in animation_warnings {
        bundle.warnings.push(format!("[Animation] {warning}"));
    }
    for error in animation_errors {
        bundle.warnings.push(format!("[Animation] ERROR: {error}"));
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

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GltfImportDiagnostics {
    pub extensions_used: Vec<String>,
    pub extensions_supported: Vec<String>,
    pub extensions_unsupported: Vec<String>,
    pub baked_static_node_instances: usize,
    pub negative_scale_winding_flips: usize,
    pub tangents_imported: usize,
    pub tangents_generated_mikkt: usize,
    pub morph_target_count: usize,
    pub uv1_primitives: usize,
    /// Mandato 34 WS22: skinned primitives whose bind pose was evaluated into static vertices.
    #[serde(default)]
    pub skinned_rest_pose_baked: usize,
    /// Mandato 34 WS04/WS22: node instances kept as transforms instead of duplicated vertex data.
    #[serde(default)]
    pub preserved_node_instances: usize,
    /// Unique triangles stored vs. triangles after node instancing.
    #[serde(default)]
    pub unique_triangles: usize,
    #[serde(default)]
    pub instanced_triangles: usize,
    /// Mandato 35 WS13: count of `KHR_lights_punctual` node lights imported into [`ImportedAssetBundle::punctual_lights`].
    #[serde(default)]
    pub punctual_lights_imported: usize,
    /// Skinned meshes whose inconsistent inverse-bind matrices were rebuilt from node bind transforms.
    #[serde(default)]
    pub skin_bind_pose_meshes_repaired: usize,
}

/// Mandato 35 WS13: Explicit policy for `KHR_lights_punctual` glTF light import.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum GltfLightImportMode {
    /// Import all punctual lights using glTF physical photometric units (`Candela` for point/spot, `Lux` for directional).
    #[default]
    ImportAllPhysical,
    /// Import all punctual lights into the scene/bundle in disabled state (`enabled = false`, `Entity.active = false`).
    ImportDisabled,
    /// Ignore source punctual lights completely.
    IgnoreSourceLights,
    /// Convert/normalize extreme authoring intensities into balanced scene units (`[0.25 .. 12.0]`) while preserving ratios.
    ConvertNormalizedScene,
}

fn default_one_light_scale() -> f32 {
    1.0
}

/// Mandato 34 WS22 & Mandato 35 WS13: glTF import options.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct GltfImportOptions {
    /// Evaluate skinned meshes in their rest pose (`v' = Σ w·(JointWorld·InverseBind)·v`) into static
    /// vertices and drop the skin weights. Correct for any armature orientation/scale (unlike applying a
    /// single root transform), intended for static display / thumbnails / scene dressing.
    pub bake_skinned_rest_pose: bool,
    /// Emit every glTF mesh once in mesh space and record each referencing node as a
    /// [`GltfNodeInstance`] instead of baking a duplicated vertex copy per node. Instances with a
    /// mirrored or sheared transform are still baked (the TRS entity transform cannot express them).
    pub preserve_instancing: bool,
    /// Mandato 35 WS13: How to handle `KHR_lights_punctual` lights in the glTF document.
    #[serde(default)]
    pub light_import_mode: GltfLightImportMode,
    /// Optional multiplier applied to imported light intensities (default `1.0`).
    #[serde(default = "default_one_light_scale")]
    pub light_intensity_scale: f32,
}

impl Default for GltfImportOptions {
    fn default() -> Self {
        Self {
            bake_skinned_rest_pose: false,
            preserve_instancing: false,
            light_import_mode: GltfLightImportMode::ImportAllPhysical,
            light_intensity_scale: 1.0,
        }
    }
}

/// Mandato 35 WS13: One `KHR_lights_punctual` light instance resolved in glTF world space.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportedGltfLight {
    pub name: String,
    pub node_index: usize,
    pub light_index: usize,
    pub enabled: bool,
    pub world_position: [f32; 3],
    /// XYZW quaternion such that `rot * -Vec3::Z == world_direction` (matches Raster & RTX `Transform::forward()`).
    pub world_rotation: [f32; 4],
    pub world_direction: [f32; 3],
    pub component: engine_core::world::LightComponent,
}

/// Spawns imported `KHR_lights_punctual` lights into `world`, applying an optional root transform `root_xform`
/// (`Mat4::IDENTITY` when spawning in raw glTF coordinates). Returns the number of spawned light entities.
pub fn spawn_imported_gltf_lights(
    world: &mut engine_core::world::World,
    lights: &[ImportedGltfLight],
    name_prefix: &str,
    root_xform: Mat4,
) -> usize {
    let (_sc, rot, _tr) = root_xform.to_scale_rotation_translation();
    let max_scale = root_xform
        .x_axis
        .truncate()
        .length()
        .max(root_xform.y_axis.truncate().length())
        .max(root_xform.z_axis.truncate().length())
        .max(1e-4);
    let mut count = 0usize;
    for (idx, l) in lights.iter().enumerate() {
        let mut ent =
            engine_core::world::Entity::new(format!("{name_prefix}__light_{idx}_{}", l.name));
        ent.active = l.enabled;
        ent.transform.position = root_xform.transform_point3(Vec3::from_array(l.world_position));
        let emit_dir = root_xform
            .transform_vector3(Vec3::from_array(l.world_direction))
            .normalize_or_zero();
        ent.transform.rotation = if emit_dir.length_squared() > 1e-6 {
            Quat::from_rotation_arc(-Vec3::Z, emit_dir)
        } else {
            (rot * Quat::from_array(l.world_rotation)).normalize()
        };
        let mut comp = l.component.clone();
        comp.radius = (comp.radius * max_scale).clamp(0.5, 10_000.0);
        ent.light = Some(comp);
        world.spawn(ent);
        count += 1;
    }
    count
}

/// One glTF node referencing a mesh (all of its primitives), with its world matrix.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GltfNodeInstance {
    pub mesh_names: Vec<String>,
    pub world_matrix: [[f32; 4]; 4],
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
    #[serde(default)]
    pub gltf_diagnostics: Option<GltfImportDiagnostics>,
    /// Maps each retained dynamically skinned mesh to its index in `skeletons`.
    /// Empty for static meshes and imports that do not retain vertex skin weights.
    #[serde(default)]
    pub mesh_skeleton_bindings: HashMap<String, usize>,
    /// Skeleton index corresponding to each entry in `animations`; empty for formats that do not
    /// retain a clip-to-skeleton association.
    #[serde(default)]
    pub animation_skeleton_bindings: Vec<usize>,
    /// Mandato 34: populated only with [`GltfImportOptions::preserve_instancing`]; meshes listed here are
    /// stored in mesh space and must be placed by these transforms (other meshes are pre-baked).
    #[serde(default)]
    pub node_instances: Vec<GltfNodeInstance>,
    /// Mandato 35 WS13: Punctual lights parsed from `KHR_lights_punctual`.
    #[serde(default)]
    pub punctual_lights: Vec<ImportedGltfLight>,
    /// Morph channels are keyed by animation name and by imported primitive name,
    /// independent of skeleton membership.
    #[serde(default)]
    pub morph_animations: HashMap<String, MorphTracksByMesh>,
}

pub type MorphTracksByMesh = HashMap<String, engine_animation::morph::MorphWeightTrack>;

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
        other => anyhow::bail!(
            "Unsupported 3D asset format '.{}' (supported: gltf, glb, obj, fbx, stl)",
            other
        ),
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
    import_gltf_with_default_cache(path, false)
}

/// Load glTF/GLB for auditing without replacing the source inverse bind matrices.
pub fn import_gltf_preserving_inverse_bind_matrices(path: &Path) -> Result<ImportedAssetBundle> {
    import_gltf_with_default_cache(path, true)
}

fn import_gltf_with_default_cache(
    path: &Path,
    preserve_inverse_bind_matrices: bool,
) -> Result<ImportedAssetBundle> {
    let directory = cooked::DerivedDataCache::default_local()
        .root_dir
        .join("gltf_images");
    import_gltf_impl(
        path,
        &directory,
        GltfImportOptions::default(),
        preserve_inverse_bind_matrices,
    )
}

fn read_raw_gltf_json(path: &Path) -> Option<serde_json::Value> {
    use std::io::{BufReader, Read, Seek};
    let file = std::fs::File::open(path).ok()?;
    let file_length = file.metadata().ok()?.len();
    let mut reader = BufReader::new(file);
    let mut magic = [0; 4];
    reader.read_exact(&mut magic).ok()?;
    if &magic == b"glTF" {
        // The raw extensions are in GLB's JSON chunk. Never buffer the following
        // BIN chunk (the glTF importer has already loaded the mesh and images).
        let mut header = [0; 16];
        reader.read_exact(&mut header).ok()?;
        let chunk_length = u64::from(u32::from_le_bytes(header[8..12].try_into().ok()?));
        if &header[12..16] != b"JSON" || chunk_length > file_length.saturating_sub(20) {
            return None;
        }
        serde_json::from_reader(reader.take(chunk_length)).ok()
    } else {
        reader.rewind().ok()?;
        serde_json::from_reader(reader).ok()
    }
}

/// Import a glTF/GLB and place its decoded textures in the caller's asset directory.
pub fn import_gltf_with_texture_dir(
    path: &Path,
    texture_dir: &Path,
) -> Result<ImportedAssetBundle> {
    import_gltf_with_options(path, texture_dir, GltfImportOptions::default())
}

/// Mandato 34 WS22: glTF/GLB import with explicit [`GltfImportOptions`].
pub fn import_gltf_with_options(
    path: &Path,
    texture_dir: &Path,
    opts: GltfImportOptions,
) -> Result<ImportedAssetBundle> {
    import_gltf_impl(path, texture_dir, opts, false)
}

fn import_gltf_impl(
    path: &Path,
    texture_dir: &Path,
    opts: GltfImportOptions,
    preserve_inverse_bind_matrices: bool,
) -> Result<ImportedAssetBundle> {
    let (doc, buffers, source_images) = gltf::import(path)
        .with_context(|| format!("Failed to import glTF/GLB '{}'", path.display()))?;
    let raw_json = read_raw_gltf_json(path);

    let mut images = gltf_images::GltfImages::new(&source_images, texture_dir.to_path_buf());
    let mut warnings = Vec::new();
    let mut diag = GltfImportDiagnostics::default();

    const KNOWN_SUPPORTED_EXTS: &[&str] = &[
        "KHR_materials_emissive_strength",
        "KHR_materials_clearcoat",
        "KHR_materials_transmission",
        "KHR_materials_volume",
        "KHR_materials_ior",
        "KHR_materials_sheen",
        "KHR_materials_iridescence",
        "KHR_materials_anisotropy",
        "KHR_materials_specular",
        "KHR_lights_punctual",
        "KHR_texture_transform",
        "KHR_materials_unlit",
        gltf_spec_gloss::EXTENSION,
    ];
    for ext in doc.extensions_used() {
        let s = ext.to_string();
        if KNOWN_SUPPORTED_EXTS.contains(&ext) {
            diag.extensions_supported.push(s.clone());
        } else {
            diag.extensions_unsupported.push(s.clone());
            warnings.push(format!(
                "glTF extension '{s}' is not natively supported by the runtime importer"
            ));
        }
        diag.extensions_used.push(s);
    }

    let raw_materials = raw_json
        .as_ref()
        .and_then(|j| j.get("materials"))
        .and_then(|v| v.as_array());

    let mut materials = Vec::new();
    let mut material_uv_sets = Vec::new();
    let spec_gloss_required = doc
        .extensions_required()
        .any(|ext| ext == gltf_spec_gloss::EXTENSION);
    for (i, mat) in doc.materials().enumerate() {
        let pbr = mat.pbr_metallic_roughness();
        let name = mat
            .name()
            .map(String::from)
            .unwrap_or_else(|| format!("gltf_mat_{}", i));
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
        m.emissive_strength = if m.emissive.iter().any(|&value| value > 0.0) {
            1.0
        } else {
            0.0
        };
        m.alpha_cutoff = mat.alpha_cutoff().unwrap_or(0.5).clamp(0.0, 1.0);
        m.double_sided = mat.double_sided();
        m.blend_mode = match mat.alpha_mode() {
            gltf::material::AlphaMode::Opaque => MaterialBlendMode::Opaque,
            gltf::material::AlphaMode::Mask => MaterialBlendMode::Masked,
            gltf::material::AlphaMode::Blend => MaterialBlendMode::Translucent,
        };
        m.opacity = if m.blend_mode == MaterialBlendMode::Opaque {
            1.0
        } else {
            m.base_color[3]
        };

        let raw_spec_gloss = raw_materials
            .and_then(|materials| materials.get(i))
            .and_then(|material| material.get("extensions"))
            .and_then(|extensions| extensions.get(gltf_spec_gloss::EXTENSION));
        let mut spec_gloss = mat.pbr_specular_glossiness();
        if spec_gloss.as_ref().is_some_and(|pbr| {
            !gltf_spec_gloss::compatible_mapping(
                pbr.diffuse_texture().as_ref(),
                pbr.specular_glossiness_texture().as_ref(),
                raw_spec_gloss,
            )
        }) {
            anyhow::ensure!(
                !spec_gloss_required,
                "Material '{}' has incompatible spec/gloss UVs, samplers or texture transforms",
                m.name
            );
            warnings.push(format!("Material '{}' uses the core fallback because its optional spec/gloss mapping cannot be converted.", m.name));
            spec_gloss = None;
        }
        let converted = spec_gloss.is_some();
        let mut selected_uv = if let Some(spec_gloss) = spec_gloss {
            let selected = gltf_spec_gloss::apply(&mut m, spec_gloss, &source_images, texture_dir)?;
            warnings.push(format!("Material '{}' converted from specular/glossiness to metallic/roughness (approximation).", m.name));
            selected
        } else {
            None
        };
        let mut bind = |texture: gltf::Texture<'_>, uv, semantic, force_opaque, slot: usize| {
            if let Some(selected) = selected_uv.filter(|&selected| uv != selected) {
                warnings.push(format!(
                    "Material '{}' {semantic} uses TEXCOORD_{uv}; primary UV stream is TEXCOORD_{selected}.",
                    m.name
                ));
                return Ok(None);
            }
            selected_uv = Some(uv);
            if slot < 4 {
                m.texture_samplers[slot] = Some(gltf_images::material_sampler(texture.sampler()));
            }
            images
                .texture_path(texture.source().index(), force_opaque)
                .map(Some)
        };
        if let Some(info) = pbr.base_color_texture().filter(|_| !converted) {
            let force_opaque = m.blend_mode == MaterialBlendMode::Opaque;
            m.albedo_texture = bind(
                info.texture(),
                info.tex_coord(),
                "base color",
                force_opaque,
                0,
            )?;
        }
        if let Some(info) = mat.normal_texture() {
            m.pbr_ext.normal_scale = info.scale();
            m.normal_texture = bind(info.texture(), info.tex_coord(), "normal", false, 1)?;
        }
        if let Some(info) = pbr.metallic_roughness_texture().filter(|_| !converted) {
            m.metallic_roughness_texture = bind(
                info.texture(),
                info.tex_coord(),
                "metallic/roughness",
                false,
                2,
            )?;
        }
        if let Some(info) = mat.emissive_texture() {
            m.emissive_texture = bind(info.texture(), info.tex_coord(), "emissive", false, 3)?;
        }
        if let Some(info) = mat.occlusion_texture() {
            m.pbr_ext.occlusion_strength = info.strength();
            m.pbr_ext.occlusion_texture = images
                .texture_path(info.texture().source().index(), false)
                .ok();
        }
        material_uv_sets.push(selected_uv.unwrap_or(0));

        // Parse glTF 2.0 KHR PBR & Texture Transform extensions from raw JSON (`WS03`)
        let mut is_unlit = false;
        if let Some(raw_mat) = raw_materials.and_then(|arr| arr.get(i)) {
            if let Some(exts) = raw_mat.get("extensions").and_then(|e| e.as_object()) {
                if exts.contains_key("KHR_materials_unlit") {
                    is_unlit = true;
                }
                if let Some(es) = exts
                    .get("KHR_materials_emissive_strength")
                    .and_then(|v| v.get("emissiveStrength"))
                    .and_then(|v| v.as_f64())
                {
                    m.emissive_strength = es as f32;
                }
                if let Some(cc) = exts.get("KHR_materials_clearcoat") {
                    m.pbr_ext.clearcoat = cc
                        .get("clearcoatFactor")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0) as f32;
                    m.pbr_ext.clearcoat_roughness = cc
                        .get("clearcoatRoughnessFactor")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.08) as f32;
                }
                if let Some(tr) = exts.get("KHR_materials_transmission") {
                    m.pbr_ext.transmission = tr
                        .get("transmissionFactor")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0) as f32;
                    if m.pbr_ext.transmission > 0.05 && m.blend_mode == MaterialBlendMode::Opaque {
                        m.blend_mode = MaterialBlendMode::Translucent;
                        m.opacity = (1.0 - m.pbr_ext.transmission * 0.72).clamp(0.15, 0.95);
                    }
                }
                if let Some(vol) = exts.get("KHR_materials_volume") {
                    m.pbr_ext.thickness = vol
                        .get("thicknessFactor")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0) as f32;
                    m.pbr_ext.attenuation_distance =
                        vol.get("attenuationDistance")
                            .and_then(|v| v.as_f64())
                            .unwrap_or(1_000_000.0) as f32;
                    if let Some(ac) = vol.get("attenuationColor").and_then(|v| v.as_array()) {
                        if ac.len() >= 3 {
                            m.pbr_ext.attenuation_color = [
                                ac[0].as_f64().unwrap_or(1.0) as f32,
                                ac[1].as_f64().unwrap_or(1.0) as f32,
                                ac[2].as_f64().unwrap_or(1.0) as f32,
                            ];
                        }
                    }
                }
                if let Some(ior) = exts
                    .get("KHR_materials_ior")
                    .and_then(|v| v.get("ior"))
                    .and_then(|v| v.as_f64())
                {
                    m.pbr_ext.ior = (ior as f32).clamp(1.0, 2.5);
                }
                if let Some(sh) = exts.get("KHR_materials_sheen") {
                    if let Some(sc) = sh.get("sheenColorFactor").and_then(|v| v.as_array()) {
                        if sc.len() >= 3 {
                            m.pbr_ext.sheen_color = [
                                sc[0].as_f64().unwrap_or(0.0) as f32,
                                sc[1].as_f64().unwrap_or(0.0) as f32,
                                sc[2].as_f64().unwrap_or(0.0) as f32,
                            ];
                        }
                    }
                    m.pbr_ext.sheen_roughness = sh
                        .get("sheenRoughnessFactor")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.5) as f32;
                }
                if let Some(ir) = exts.get("KHR_materials_iridescence") {
                    m.pbr_ext.iridescence = ir
                        .get("iridescenceFactor")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0) as f32;
                    m.pbr_ext.iridescence_ior = ir
                        .get("iridescenceIor")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(1.3) as f32;
                    m.pbr_ext.iridescence_thickness_nm =
                        ir.get("iridescenceThicknessMaximum")
                            .and_then(|v| v.as_f64())
                            .unwrap_or(400.0) as f32;
                }
                if let Some(an) = exts.get("KHR_materials_anisotropy") {
                    m.pbr_ext.anisotropy = an
                        .get("anisotropyStrength")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0) as f32;
                    m.pbr_ext.anisotropy_rotation = an
                        .get("anisotropyRotation")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0) as f32;
                }
                if let Some(sp) = exts.get("KHR_materials_specular") {
                    m.pbr_ext.specular_factor = (sp
                        .get("specularFactor")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(1.0) as f32)
                        .clamp(0.0, 1.0);
                    if let Some(sc) = sp.get("specularColorFactor").and_then(|v| v.as_array()) {
                        if sc.len() >= 3 {
                            m.pbr_ext.specular_color = [
                                (sc[0].as_f64().unwrap_or(1.0) as f32).clamp(0.0, 2.0),
                                (sc[1].as_f64().unwrap_or(1.0) as f32).clamp(0.0, 2.0),
                                (sc[2].as_f64().unwrap_or(1.0) as f32).clamp(0.0, 2.0),
                            ];
                        }
                    }
                }
            }
            // KHR_texture_transform on baseColorTexture
            if let Some(tt) = raw_mat
                .get("pbrMetallicRoughness")
                .and_then(|p| p.get("baseColorTexture"))
                .and_then(|t| t.get("extensions"))
                .and_then(|e| e.get("KHR_texture_transform"))
                .filter(|_| !converted)
            {
                if let Some(off) = tt.get("offset").and_then(|v| v.as_array()) {
                    if off.len() >= 2 {
                        m.pbr_ext.uv_offset = [
                            off[0].as_f64().unwrap_or(0.0) as f32,
                            off[1].as_f64().unwrap_or(0.0) as f32,
                        ];
                    }
                }
                if let Some(sc) = tt.get("scale").and_then(|v| v.as_array()) {
                    if sc.len() >= 2 {
                        m.pbr_ext.uv_scale = [
                            sc[0].as_f64().unwrap_or(1.0) as f32,
                            sc[1].as_f64().unwrap_or(1.0) as f32,
                        ];
                    }
                }
                m.pbr_ext.uv_rotation =
                    tt.get("rotation").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
            }
        }

        // Prevent glTF 2.0 default metallicFactor=1.0 / Phong-converted plastic sheen on character skin, hair & clothes!
        if !converted {
            if low.contains("skin")
                || low.contains("body")
                || low.contains("face")
                || low.contains("head")
            {
                m.metallic = 0.0;
                m.roughness = pbr.roughness_factor().clamp(0.58, 0.85);
                m.shading_model = engine_core::material::MaterialShadingModel::Subsurface;
            } else if low.contains("eye") && !low.contains("lash") && !low.contains("brow") {
                m.metallic = 0.0;
                m.roughness = 0.08;
            } else if low.contains("hair")
                || low.contains("lash")
                || low.contains("brow")
                || low.contains("beard")
            {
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
        }
        if is_unlit {
            m.shading_model = engine_core::material::MaterialShadingModel::Unlit;
        }
        materials.push(m);
    }

    // A glTF mesh may be instantiated with several skins. Its nonzero joint
    // references must fit every palette, so validate against the smallest one.
    let mut skin_palette_sizes: HashMap<usize, usize> = HashMap::new();
    for node in doc.nodes() {
        if let (Some(mesh), Some(skin)) = (node.mesh(), node.skin()) {
            let size = skin.joints().count();
            skin_palette_sizes
                .entry(mesh.index())
                .and_modify(|previous| *previous = (*previous).min(size))
                .or_insert(size);
        }
    }
    // Build glTF node -> parent node & local matrix lookup FIRST so static multi-node assemblies
    // (vehicles, furniture, helmets) bake exact scene-graph world transforms (`WS03` / `WS04`).
    let mut node_parent: HashMap<usize, usize> = HashMap::new();
    let mut node_local_mat: HashMap<usize, Mat4> = HashMap::new();
    let mut node_local_pose: HashMap<usize, BoneTransform> = HashMap::new();
    let mut node_names: HashMap<usize, String> = HashMap::new();
    for node in doc.nodes() {
        node_local_mat.insert(
            node.index(),
            Mat4::from_cols_array_2d(&node.transform().matrix()),
        );
        let (translation, rotation, scale) = node.transform().decomposed();
        node_local_pose.insert(
            node.index(),
            BoneTransform {
                translation: Vec3::from_array(translation),
                rotation: Quat::from_xyzw(rotation[0], rotation[1], rotation[2], rotation[3]),
                scale: Vec3::from_array(scale),
            },
        );
        node_names.insert(
            node.index(),
            node.name()
                .map(String::from)
                .unwrap_or_else(|| format!("Bone_{}", node.index())),
        );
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

    // Mandato 34 WS22: per-joint rest-pose skinning matrices `JointWorld * InverseBind`.
    // Guard against degenerate FBX->glTF conversions where `inverseBindMatrices` carry large
    // translations while the joint nodes themselves were stripped to identity (which would collapse
    // every vertex toward the origin). In that case we skip skinning and keep the authored bind-space
    // vertices untouched.
    let mut skin_rest_mats: HashMap<usize, Vec<Mat4>> = HashMap::new();
    if opts.bake_skinned_rest_pose {
        for skin in doc.skins() {
            let reader = skin.reader(|b| Some(&buffers[b.index()]));
            let ibms: Vec<Mat4> = reader
                .read_inverse_bind_matrices()
                .map(|it| it.map(|m| Mat4::from_cols_array_2d(&m)).collect())
                .unwrap_or_default();
            let joints: Vec<usize> = skin.joints().map(|n| n.index()).collect();
            let max_ibm_t = ibms
                .iter()
                .map(|m| m.w_axis.truncate().length())
                .fold(0.0f32, f32::max);
            let max_joint_t = joints
                .iter()
                .map(|&n| world_mat_of(n).w_axis.truncate().length())
                .fold(0.0f32, f32::max);
            let degenerate_collapsed_rig = max_ibm_t > 0.05 && max_joint_t < 1e-3;
            if degenerate_collapsed_rig {
                warnings.push(format!(
                    "Skin {} appears to have collapsed identity joint nodes with non-zero inverse bind matrices (max_ibm_t={:.3}); skipping rest-pose LBS bake",
                    skin.index(),
                    max_ibm_t
                ));
            } else if !joints.is_empty() {
                let mats = joints
                    .iter()
                    .enumerate()
                    .map(|(j, &n)| world_mat_of(n) * *ibms.get(j).unwrap_or(&Mat4::IDENTITY))
                    .collect();
                skin_rest_mats.insert(skin.index(), mats);
            }
        }
    }

    // Map each mesh index to its scene node instances `(node_world_mat, is_skinned, skin_index)`
    let mut mesh_instances = HashMap::<usize, Vec<_>>::new();
    let mut node_morph_defaults = HashMap::new();
    for node in doc.nodes() {
        if let Some(weights) = node.weights() {
            node_morph_defaults.insert(node.index(), weights.to_vec());
        }
        if let Some(mesh) = node.mesh() {
            let skinned = node.skin().is_some();
            let wm = if skinned {
                Mat4::IDENTITY
            } else {
                world_mat_of(node.index())
            };
            mesh_instances.entry(mesh.index()).or_default().push((
                wm,
                skinned,
                node.skin().map(|s| s.index()),
                Some(node.index()),
            ));
        }
    }
    let instanceable = |m: &Mat4| -> bool {
        // Positive finite determinant and no shear: exactly representable by an entity TRS transform.
        if !(m.determinant() > 0.0 && m.is_finite()) {
            return false;
        }
        let (s, r, t) = m.to_scale_rotation_translation();
        let back = Mat4::from_scale_rotation_translation(s, r, t);
        back.abs_diff_eq(
            *m,
            1e-3 * m.to_cols_array().iter().fold(1.0f32, |a, v| a.max(v.abs())),
        )
    };
    let mut node_instances: Vec<GltfNodeInstance> = Vec::new();

    let mut meshes = Vec::new();
    let mut mesh_names = HashSet::new();
    let mut mesh_skeleton_bindings = HashMap::new();
    let mut node_morph_primitives = HashMap::<usize, Vec<(String, usize)>>::new();
    for (mi, mesh) in doc.meshes().enumerate() {
        let base_name = mesh
            .name()
            .map(String::from)
            .unwrap_or_else(|| format!("gltf_mesh_{}", mi));
        let mut instances = mesh_instances
            .get(&mi)
            .cloned()
            .unwrap_or_else(|| vec![(Mat4::IDENTITY, false, None, None)]);
        // Mandato 34: emit a single mesh-space copy shared by all instanceable static nodes.
        let mut shared_instance_mats: Vec<Mat4> = Vec::new();
        if opts.preserve_instancing && !mesh.primitives().any(|p| p.morph_targets().len() != 0) {
            let (inst, baked): (Vec<_>, Vec<_>) = instances
                .iter()
                .cloned()
                .partition(|(m, skinned, _, _)| !*skinned && instanceable(m));
            if !inst.is_empty() {
                shared_instance_mats = inst.iter().map(|(m, _, _, _)| *m).collect();
                instances = std::iter::once((Mat4::IDENTITY, false, None, None))
                    .chain(baked)
                    .collect();
            }
        }
        let shared_slot = !shared_instance_mats.is_empty();
        let mut shared_names: Vec<String> = Vec::new();

        for (inst_i, (world_mat, is_skinned, skin_idx, node_idx)) in
            instances.into_iter().enumerate()
        {
            let is_shared_copy = shared_slot && inst_i == 0;
            let rest_mats = if is_skinned {
                skin_idx.and_then(|s| skin_rest_mats.get(&s))
            } else {
                None
            };
            let apply_xform = !is_skinned && world_mat != Mat4::IDENTITY;
            let det = world_mat.determinant();
            let flip_winding = apply_xform && det < 0.0;
            let normal_mat = if apply_xform {
                world_mat.inverse().transpose()
            } else {
                Mat4::IDENTITY
            };
            if apply_xform {
                diag.baked_static_node_instances += 1;
            }
            if flip_winding {
                diag.negative_scale_winding_flips += 1;
            }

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
                let uv_set = prim
                    .material()
                    .index()
                    .and_then(|i| material_uv_sets.get(i))
                    .copied()
                    .unwrap_or(0);
                let tex_coords = reader.read_tex_coords(uv_set);
                if tex_coords.is_none() && uv_set != 0 {
                    warnings.push(format!(
                        "Mesh '{base_name}' primitive {pi} is missing TEXCOORD_{uv_set}"
                    ));
                }
                let raw_uvs: Vec<[f32; 2]> = tex_coords
                    .map(|t| t.into_f32().collect())
                    .unwrap_or_else(|| vec![[0.0, 0.0]; positions.len()]);
                let uv1: Vec<[f32; 2]> = reader
                    .read_tex_coords(1)
                    .map(|t| t.into_f32().collect())
                    .unwrap_or_default();
                if !uv1.is_empty() {
                    diag.uv1_primitives += 1;
                }
                let colors: Option<Vec<[f32; 4]>> =
                    reader.read_colors(0).map(|c| c.into_rgba_f32().collect());

                // Apply KHR_texture_transform from assigned material if non-identity
                let (uv_off, uv_sc, uv_rot) = prim
                    .material()
                    .index()
                    .and_then(|idx| materials.get(idx))
                    .map(|m| {
                        (
                            m.pbr_ext.uv_offset,
                            m.pbr_ext.uv_scale,
                            m.pbr_ext.uv_rotation,
                        )
                    })
                    .unwrap_or(([0.0, 0.0], [1.0, 1.0], 0.0));
                let has_uv_xform =
                    uv_off != [0.0, 0.0] || uv_sc != [1.0, 1.0] || uv_rot.abs() > 1e-6;
                let (sin_r, cos_r) = uv_rot.sin_cos();

                let force_opaque =
                    prim.material().alpha_mode() == gltf::material::AlphaMode::Opaque;
                let secondary_weights = match (reader.read_joints(1), reader.read_weights(1)) {
                    (Some(joints), Some(weights)) => {
                        let result: Vec<_> = joints
                            .into_u16()
                            .zip(weights.into_f32())
                            .map(|(joints, weights)| SkinWeight { joints, weights })
                            .collect();
                        if result.len() == positions.len()
                            && result.iter().all(|set| {
                                set.weights
                                    .iter()
                                    .all(|weight| weight.is_finite() && *weight >= 0.0)
                            })
                        {
                            result
                        } else {
                            warnings.push(format!(
                                "{base_name} primitive {pi}: invalid secondary skin weight stream"
                            ));
                            Vec::new()
                        }
                    }
                    (None, None) => Vec::new(),
                    _ => {
                        warnings.push(format!("{base_name} primitive {pi}: JOINTS_1 and WEIGHTS_1 must appear together"));
                        Vec::new()
                    }
                };
                // Rest-pose skinning source data (joints/weights) when baking skinned meshes.
                let rest_skin: Option<(Vec<[u16; 4]>, Vec<[f32; 4]>)> =
                    rest_mats.and_then(|_| match (reader.read_joints(0), reader.read_weights(0)) {
                        (Some(j), Some(w)) => {
                            let jv: Vec<[u16; 4]> = j.into_u16().collect();
                            let wv: Vec<[f32; 4]> = w.into_f32().collect();
                            if !jv.is_empty() && !wv.is_empty() {
                                Some((jv, wv))
                            } else {
                                None
                            }
                        }
                        _ => None,
                    });
                let mut rest_skin_mats_per_vert: Vec<Mat4> = Vec::new();
                let mut rest_neg_det_count: usize = 0;
                if rest_skin.is_some() {
                    rest_skin_mats_per_vert.reserve(positions.len());
                }
                let vertices: Vec<Vertex> = (0..positions.len())
                    .map(|i| {
                        let mut color = colors
                            .as_ref()
                            .and_then(|c| c.get(i).copied())
                            .unwrap_or([1.0; 4]);
                        if force_opaque {
                            color[3] = 1.0;
                        }
                        let mut pos = Vec3::from_array(positions[i]);
                        let mut norm =
                            Vec3::from_array(*normals.get(i).unwrap_or(&[0.0, 1.0, 0.0]));
                        if let (Some(mats), Some((js, ws))) = (rest_mats, rest_skin.as_ref()) {
                            let (j, w) = (js[i.min(js.len() - 1)], ws[i.min(ws.len() - 1)]);
                            let secondary = secondary_weights.get(i);
                            let wsum = w
                                .iter()
                                .copied()
                                .chain(secondary.into_iter().flat_map(|set| set.weights))
                                .sum::<f32>()
                                .max(1e-6);
                            let mut m = Mat4::ZERO;
                            for k in 0..4 {
                                if w[k] > 0.0 {
                                    m += *mats.get(j[k] as usize).unwrap_or(&Mat4::IDENTITY)
                                        * (w[k] / wsum);
                                }
                            }
                            if let Some(extra) = secondary {
                                for (&joint, &weight) in extra.joints.iter().zip(&extra.weights) {
                                    if weight > 0.0 {
                                        m += *mats.get(joint as usize).unwrap_or(&Mat4::IDENTITY)
                                            * (weight / wsum);
                                    }
                                }
                            }
                            if m == Mat4::ZERO {
                                m = Mat4::IDENTITY;
                            }
                            if m.determinant() < 0.0 {
                                rest_neg_det_count += 1;
                            }
                            rest_skin_mats_per_vert.push(m);
                            pos = m.transform_point3(pos);
                            norm = m
                                .inverse()
                                .transpose()
                                .transform_vector3(norm)
                                .normalize_or_zero();
                            if norm.length_squared() < 1e-6 {
                                norm = Vec3::Y;
                            }
                        }
                        if apply_xform {
                            pos = world_mat.transform_point3(pos);
                            norm = normal_mat.transform_vector3(norm).normalize_or_zero();
                            if norm.length_squared() < 1e-6 {
                                norm = Vec3::Y;
                            }
                        }
                        let mut uv = *raw_uvs.get(i).unwrap_or(&[0.0, 0.0]);
                        if has_uv_xform {
                            let sx = uv[0] * uv_sc[0];
                            let sy = uv[1] * uv_sc[1];
                            uv = [
                                sx * cos_r - sy * sin_r + uv_off[0],
                                sx * sin_r + sy * cos_r + uv_off[1],
                            ];
                        }
                        Vertex {
                            position: pos.to_array(),
                            normal: norm.to_array(),
                            uv,
                            color,
                        }
                    })
                    .collect();

                let mut indices: Vec<u32> = reader
                    .read_indices()
                    .map(|idx| idx.into_u32().collect())
                    .unwrap_or_else(|| (0..vertices.len() as u32).collect());
                let rest_mirror = !rest_skin_mats_per_vert.is_empty()
                    && rest_neg_det_count * 2 > rest_skin_mats_per_vert.len();
                if flip_winding || rest_mirror {
                    for tri in indices.chunks_exact_mut(3) {
                        tri.swap(1, 2);
                    }
                }

                let mut skin_weights = Vec::new();
                if rest_skin.is_none() {
                    if let (Some(joints), Some(weights)) =
                        (reader.read_joints(0), reader.read_weights(0))
                    {
                        for (j, w) in joints.into_u16().zip(weights.into_f32()) {
                            skin_weights.push(SkinWeight {
                                joints: j,
                                weights: w,
                            });
                        }
                    }
                } else {
                    diag.skinned_rest_pose_baked += 1;
                }

                let preferred_name = if inst_i == 0 {
                    format!("{}_p{}", base_name, pi)
                } else {
                    format!("{}_n{}_p{}", base_name, inst_i, pi)
                };
                let mut mesh_label = preferred_name.clone();
                let mut suffix = meshes.len();
                while !mesh_names.insert(mesh_label.clone()) {
                    mesh_label = format!("{preferred_name}_mesh{suffix}");
                    suffix += 1;
                }
                if is_shared_copy {
                    shared_names.push(mesh_label.clone());
                }
                let tri_count = indices.len() / 3;
                diag.unique_triangles += tri_count;
                diag.instanced_triangles += if is_shared_copy {
                    tri_count * shared_instance_mats.len()
                } else {
                    tri_count
                };
                let mut md = MeshData::new(mesh_label, vertices, indices);
                md.skin_weights = skin_weights;
                if rest_skin.is_none() && md.skin_weights.len() == secondary_weights.len() {
                    md.secondary_skin_weights = secondary_weights;
                    for (first, second) in md
                        .skin_weights
                        .iter_mut()
                        .zip(&mut md.secondary_skin_weights)
                    {
                        let sum = first
                            .weights
                            .iter()
                            .chain(&second.weights)
                            .copied()
                            .sum::<f32>();
                        if sum.is_finite() && sum > 0.0 {
                            for value in first.weights.iter_mut().chain(&mut second.weights) {
                                *value /= sum;
                            }
                        }
                    }
                }
                if !md.skin_weights.is_empty() {
                    if let Some(skin_index) = skin_idx {
                        mesh_skeleton_bindings.insert(md.name.clone(), skin_index);
                    }
                }
                md.uv1 = uv1;

                // Import explicit glTF TANGENT attribute or generate MikkTSpace tangents (`WS04`)
                if let Some(tan_it) = reader.read_tangents() {
                    md.tangents = tan_it
                        .enumerate()
                        .map(|(i, t)| {
                            if let Some(sm) = rest_skin_mats_per_vert.get(i) {
                                let tv = sm
                                    .transform_vector3(Vec3::new(t[0], t[1], t[2]))
                                    .normalize_or_zero();
                                let w_sign = if sm.determinant() < 0.0 { -t[3] } else { t[3] };
                                [tv.x, tv.y, tv.z, w_sign]
                            } else if apply_xform {
                                let tv = world_mat
                                    .transform_vector3(Vec3::new(t[0], t[1], t[2]))
                                    .normalize_or_zero();
                                let w_sign = if flip_winding { -t[3] } else { t[3] };
                                [tv.x, tv.y, tv.z, w_sign]
                            } else {
                                t
                            }
                        })
                        .collect();
                    diag.tangents_imported += 1;
                } else {
                    md.compute_mikkt_tangents();
                    diag.tangents_generated_mikkt += 1;
                }

                // Import glTF Morph Targets (`WS03`)
                let morph_names = raw_json
                    .as_ref()
                    .and_then(|json| {
                        json.get("meshes")?
                            .get(mi)?
                            .get("extras")?
                            .get("targetNames")
                    })
                    .and_then(|names| names.as_array());
                for (ti, (pos_d, norm_d, tan_d)) in reader.read_morph_targets().enumerate() {
                    let mut position_deltas: Vec<[f32; 3]> =
                        pos_d.map(|it| it.collect()).unwrap_or_default();
                    let mut normal_deltas: Vec<[f32; 3]> =
                        norm_d.map(|it| it.collect()).unwrap_or_default();
                    let mut tangent_deltas: Vec<[f32; 3]> =
                        tan_d.map(|it| it.collect()).unwrap_or_default();
                    if apply_xform || !rest_skin_mats_per_vert.is_empty() {
                        let transform =
                            |i| rest_skin_mats_per_vert.get(i).copied().unwrap_or(world_mat);
                        for (i, delta) in position_deltas.iter_mut().enumerate() {
                            *delta = transform(i)
                                .transform_vector3(Vec3::from_array(*delta))
                                .to_array();
                        }
                        for (i, delta) in normal_deltas.iter_mut().enumerate() {
                            let matrix = transform(i).inverse().transpose();
                            let source = Vec3::from_array(
                                normals.get(i).copied().unwrap_or([0.0, 1.0, 0.0]),
                            );
                            let length = matrix.transform_vector3(source).length();
                            *delta = if length.is_finite() && length > 1e-6 {
                                (matrix.transform_vector3(Vec3::from_array(*delta)) / length)
                                    .to_array()
                            } else {
                                [0.0; 3]
                            };
                        }
                        if let Some(tangents) = reader.read_tangents() {
                            for (i, (delta, source)) in
                                tangent_deltas.iter_mut().zip(tangents).enumerate()
                            {
                                let matrix = transform(i);
                                let length = matrix
                                    .transform_vector3(Vec3::new(source[0], source[1], source[2]))
                                    .length();
                                if length > 1e-6 && length.is_finite() {
                                    *delta = (matrix.transform_vector3(Vec3::from_array(*delta))
                                        / length)
                                        .to_array();
                                }
                            }
                        }
                    }
                    md.morph_targets.push(engine_core::mesh::MorphTargetDelta {
                        name: morph_names
                            .and_then(|names| names.get(ti)?.as_str())
                            .filter(|name| !name.is_empty())
                            .map_or_else(|| format!("Morph_{ti}"), String::from),
                        position_deltas,
                        normal_deltas,
                        tangent_deltas,
                    });
                    diag.morph_target_count += 1;
                }
                if let Some(node) = node_idx.filter(|_| !md.morph_targets.is_empty()) {
                    node_morph_primitives
                        .entry(node)
                        .or_default()
                        .push((md.name.clone(), md.morph_targets.len()));
                }
                let defaults = node_idx
                    .and_then(|node| node_morph_defaults.get(&node).map(Vec::as_slice))
                    .or_else(|| mesh.weights());
                if let Some(defaults) = defaults {
                    if defaults.len() == md.morph_targets.len()
                        && defaults.iter().all(|weight| weight.is_finite())
                    {
                        md.default_morph_weights = defaults.to_vec();
                    } else {
                        warnings.push(format!("{}: invalid default morph weights", md.name));
                    }
                }

                if let Some(&size) = skin_palette_sizes.get(&mi).filter(|_| rest_skin.is_none()) {
                    if md.skin_weights.is_empty() {
                        warnings.push(format!(
                            "[{}] ERROR: skin is bound but JOINTS_0/WEIGHTS_0 is missing",
                            md.name
                        ));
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
        if shared_slot && !shared_names.is_empty() {
            diag.preserved_node_instances += shared_instance_mats.len();
            for m in &shared_instance_mats {
                node_instances.push(GltfNodeInstance {
                    mesh_names: shared_names.clone(),
                    world_matrix: m.to_cols_array_2d(),
                });
            }
        }
    }

    // Build skeletons with real parent bone indices & node->bone mapping
    let mut skeletons = Vec::new();
    let mut skeleton_node_to_bone = Vec::new();
    for (si, skin) in doc.skins().enumerate() {
        let reader = skin.reader(|b| Some(&buffers[b.index()]));
        let ibms: Vec<Mat4> = reader
            .read_inverse_bind_matrices()
            .map(|it| it.map(|m| Mat4::from_cols_array_2d(&m)).collect())
            .unwrap_or_default();

        let joint_nodes: Vec<gltf::Node<'_>> = skin.joints().collect();
        // Keep palette joints first so JOINTS_n indices stay unchanged. Add missing ancestors
        // afterward so partial skins retain animated transforms between weighted joints and root.
        let mut bone_node_indices: Vec<usize> =
            joint_nodes.iter().map(|node| node.index()).collect();
        let mut included_nodes: HashSet<usize> = bone_node_indices.iter().copied().collect();
        let mut pending_ancestors = bone_node_indices.clone();
        while let Some(node_index) = pending_ancestors.pop() {
            if let Some(&parent_index) = node_parent.get(&node_index) {
                if included_nodes.insert(parent_index) {
                    bone_node_indices.push(parent_index);
                    pending_ancestors.push(parent_index);
                }
            }
        }
        let local_map: HashMap<usize, usize> = bone_node_indices
            .iter()
            .enumerate()
            .map(|(bone_index, &node_index)| (node_index, bone_index))
            .collect();
        let inverse_bind_by_node: HashMap<usize, Mat4> = joint_nodes
            .iter()
            .enumerate()
            .map(|(joint_index, node)| {
                (
                    node.index(),
                    *ibms.get(joint_index).unwrap_or(&Mat4::IDENTITY),
                )
            })
            .collect();
        let bones: Vec<Bone> = bone_node_indices
            .iter()
            .map(|&node_index| Bone {
                name: node_names
                    .get(&node_index)
                    .cloned()
                    .unwrap_or_else(|| format!("Bone_{node_index}")),
                parent: node_parent
                    .get(&node_index)
                    .and_then(|parent| local_map.get(parent).copied()),
                local_bind_pose: node_local_pose
                    .get(&node_index)
                    .copied()
                    .unwrap_or_default(),
                inverse_bind_matrix: inverse_bind_by_node
                    .get(&node_index)
                    .copied()
                    .unwrap_or(Mat4::IDENTITY),
            })
            .collect();
        // Compute the Armature/parent world transform above the root joint (crucial for Mixamo 0.01 scale + 90° X!)
        let root_transform = bone_node_indices
            .iter()
            .find(|&&node_index| {
                node_parent
                    .get(&node_index)
                    .and_then(|p| local_map.get(p))
                    .is_none()
            })
            .and_then(|&root_node| node_parent.get(&root_node).copied())
            .map(&world_mat_of)
            .unwrap_or(Mat4::IDENTITY);

        let mut skeleton = Skeleton {
            name: skin
                .name()
                .map(String::from)
                .unwrap_or_else(|| format!("Skeleton_{}", si)),
            bones,
            root_transform,
        };

        let bound_meshes: Vec<_> = meshes
            .iter()
            .filter(|mesh| mesh_skeleton_bindings.get(&mesh.name) == Some(&si))
            .collect();
        let inconsistent_meshes: Vec<_> = bound_meshes
            .iter()
            .filter_map(|mesh| {
                interchange::measure_skin_bind_pose(mesh, &skeleton)
                    .filter(|m| m.p95_displacement_m > m.tolerance_m)
                    .map(|m| (mesh.name.as_str(), m))
            })
            .collect();
        if !inconsistent_meshes.is_empty() && preserve_inverse_bind_matrices {
            warnings.push(format!(
                "Skin {si} has inconsistent bind-pose deformation; source inverse bind matrices retained by import option"
            ));
        } else if !inconsistent_meshes.is_empty() {
            let bind_pose: Vec<_> = skeleton
                .bones
                .iter()
                .map(|bone| bone.local_bind_pose)
                .collect();
            let bind_globals = skeleton.compute_global_bone_matrices(&bind_pose);
            let mut repaired = skeleton.clone();
            let mut invertible = true;
            for (bone, global) in repaired
                .bones
                .iter_mut()
                .take(joint_nodes.len())
                .zip(bind_globals.iter())
            {
                if !global.is_finite() || global.determinant().abs() < 1e-10 {
                    invertible = false;
                    break;
                }
                let inverse = global.inverse();
                if !inverse.is_finite() {
                    invertible = false;
                    break;
                }
                bone.inverse_bind_matrix = inverse;
            }
            let repaired_meshes: Vec<_> = bound_meshes
                .iter()
                .filter_map(|mesh| {
                    interchange::measure_skin_bind_pose(mesh, &repaired)
                        .map(|m| (mesh.name.as_str(), m))
                })
                .collect();
            let repair_succeeded = invertible
                && repaired_meshes.len() == bound_meshes.len()
                && repaired_meshes
                    .iter()
                    .all(|(_, m)| m.p95_displacement_m <= m.tolerance_m);
            if repair_succeeded {
                let worst_original_p95 = inconsistent_meshes
                    .iter()
                    .map(|(_, m)| m.p95_displacement_m)
                    .fold(0.0, f32::max);
                diag.skin_bind_pose_meshes_repaired += repaired_meshes.len();
                warnings.push(format!(
                    "Skin {si} had inconsistent inverse bind matrices; rebuilt its {} palette matrices from the node bind hierarchy and restored {} weighted mesh(es) to their authored bind positions (worst original p95 displacement {:.4} m)",
                    joint_nodes.len(),
                    repaired_meshes.len(),
                    worst_original_p95
                ));
                skeleton = repaired;
            } else {
                warnings.push(format!(
                    "Skin {si} has inconsistent bind-pose deformation, but inverse bind repair was skipped because a bind matrix was singular or the rebuilt result still exceeds tolerance"
                ));
            }
        }

        skeletons.push(skeleton);
        skeleton_node_to_bone.push(local_map);
    }

    // Parse each animation against every skin palette independently. A glTF animation targets
    // nodes, and multiple skins in one asset may reference disjoint subsets of those nodes.
    let mut animations = Vec::new();
    let mut animation_skeleton_bindings = Vec::new();
    let mut morph_animations = HashMap::new();
    for (ai, anim) in doc.animations().enumerate() {
        let clip_name = anim
            .name()
            .map(String::from)
            .unwrap_or_else(|| format!("Anim_{}", ai));
        let mut morph_tracks = HashMap::new();
        for channel in anim.channels() {
            use engine_animation::morph::{MorphWeightTrack, WeightInterpolation};
            use gltf::animation::{Interpolation, Property};
            if channel.target().property() != Property::MorphTargetWeights {
                continue;
            }
            let node = channel.target().node().index();
            let Some(primitives) = node_morph_primitives.get(&node) else {
                continue;
            };
            let reader = channel.reader(|b| Some(&buffers[b.index()]));
            let (
                Some(times),
                Some(gltf::animation::util::ReadOutputs::MorphTargetWeights(weights)),
            ) = (reader.read_inputs(), reader.read_outputs())
            else {
                continue;
            };
            let mode = match channel.sampler().interpolation() {
                Interpolation::Step => WeightInterpolation::Step,
                Interpolation::Linear => WeightInterpolation::Linear,
                Interpolation::CubicSpline => WeightInterpolation::CubicSpline,
            };
            let Some(track) = MorphWeightTrack::new(
                times.collect(),
                weights.into_f32().collect(),
                primitives[0].1,
                mode,
            ) else {
                warnings.push(format!(
                    "Animation {clip_name}: invalid weights channel for node {node}"
                ));
                continue;
            };
            for (name, count) in primitives {
                if *count == primitives[0].1 {
                    morph_tracks.insert(name.clone(), track.clone());
                }
            }
        }
        for (skeleton_index, (base_skel, node_to_bone)) in
            skeletons.iter().zip(&skeleton_node_to_bone).enumerate()
        {
            let mut per_bone_t: HashMap<usize, Vec<(f32, Vec3)>> = HashMap::new();
            let mut per_bone_r: HashMap<usize, Vec<(f32, Quat)>> = HashMap::new();
            let mut per_bone_s: HashMap<usize, Vec<(f32, Vec3)>> = HashMap::new();
            let morph_duration = morph_tracks
                .iter()
                .filter(|(name, _)| mesh_skeleton_bindings.get(*name) == Some(&skeleton_index))
                .map(|(_, track)| track.duration())
                .fold(0.0, f32::max);
            let mut max_time = morph_duration;

            for ch in anim.channels() {
                let target_node = ch.target().node().index();
                let Some(&bone_idx) = node_to_bone.get(&target_node) else {
                    continue;
                };
                let reader = ch.reader(|b| Some(&buffers[b.index()]));
                let Some(times_iter) = reader.read_inputs() else {
                    continue;
                };
                let times: Vec<f32> = times_iter.collect();
                if let Some(&last_t) = times.last() {
                    max_time = max_time.max(last_t);
                }
                if let Some(outputs) = reader.read_outputs() {
                    match outputs {
                        gltf::animation::util::ReadOutputs::Translations(it) => {
                            let pairs: Vec<(f32, Vec3)> = times
                                .iter()
                                .copied()
                                .zip(it.map(Vec3::from_array))
                                .collect();
                            per_bone_t.insert(bone_idx, pairs);
                        }
                        gltf::animation::util::ReadOutputs::Rotations(rot) => {
                            let pairs: Vec<(f32, Quat)> =
                                times
                                    .iter()
                                    .copied()
                                    .zip(rot.into_f32().map(|q| {
                                        Quat::from_xyzw(q[0], q[1], q[2], q[3]).normalize()
                                    }))
                                    .collect();
                            per_bone_r.insert(bone_idx, pairs);
                        }
                        gltf::animation::util::ReadOutputs::Scales(it) => {
                            let pairs: Vec<(f32, Vec3)> = times
                                .iter()
                                .copied()
                                .zip(it.map(Vec3::from_array))
                                .collect();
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
                    .bones
                    .get(bi)
                    .map(|b| b.local_bind_pose)
                    .unwrap_or_default();
                let mut kfs = Vec::with_capacity(sample_count + 1);
                for si in 0..=sample_count {
                    let t = if sample_count > 0 {
                        (si as f32 / sample_count as f32) * max_time
                    } else {
                        0.0
                    };
                    let tr = sample_vec3(per_bone_t.get(&bi), t, bind.translation);
                    let rot = sample_quat(per_bone_r.get(&bi), t, bind.rotation);
                    let sc = sample_vec3(per_bone_s.get(&bi), t, bind.scale);
                    kfs.push(Keyframe {
                        time: t,
                        transform: BoneTransform {
                            translation: tr,
                            rotation: rot,
                            scale: sc,
                        },
                    });
                }
                tracks.insert(bi, kfs);
            }

            if (!tracks.is_empty() || morph_duration > 0.0) && max_time > 0.0 {
                animations.push(AnimationClip {
                    name: if skeleton_index == 0 {
                        clip_name.clone()
                    } else {
                        format!("{clip_name}@{}", base_skel.name)
                    },
                    duration: max_time,
                    looping: true,
                    tracks,
                    notifies: Vec::new(),
                });
                animation_skeleton_bindings.push(skeleton_index);
            }
        }
        if !morph_tracks.is_empty() {
            morph_animations.insert(clip_name, morph_tracks);
        }
    }

    // Mandato 35 WS13: Parse `KHR_lights_punctual` definitions & node attachments with explicit units & color-space conversion.
    let mut punctual_lights = Vec::new();
    if opts.light_import_mode != GltfLightImportMode::IgnoreSourceLights {
        if let Some(rj) = raw_json.as_ref() {
            let defs = rj
                .get("extensions")
                .and_then(|e| e.get("KHR_lights_punctual"))
                .and_then(|lp| lp.get("lights"))
                .and_then(|v| v.as_array());
            let raw_nodes = rj.get("nodes").and_then(|v| v.as_array());
            if let (Some(defs), Some(rnodes)) = (defs, raw_nodes) {
                let lin_to_srgb = |x: f32| -> f32 {
                    let c = x.clamp(0.0, 1.0);
                    if c <= 0.0031308 {
                        c * 12.92
                    } else {
                        1.055 * c.powf(1.0 / 2.4) - 0.055
                    }
                };
                let scale_mult = opts.light_intensity_scale.max(0.0);
                for (ni, rn) in rnodes.iter().enumerate() {
                    let Some(li_u64) = rn
                        .get("extensions")
                        .and_then(|e| e.get("KHR_lights_punctual"))
                        .and_then(|lp| lp.get("light"))
                        .and_then(|v| v.as_u64())
                    else {
                        continue;
                    };
                    let li = li_u64 as usize;
                    let Some(ldef) = defs.get(li) else {
                        warnings.push(format!(
                            "Node {ni} references out-of-bounds KHR_lights_punctual index {li}"
                        ));
                        continue;
                    };
                    let ltype = ldef.get("type").and_then(|v| v.as_str()).unwrap_or("point");
                    let kind = match ltype {
                        "directional" => engine_core::world::LightKind::Directional,
                        "point" => engine_core::world::LightKind::Point,
                        "spot" => engine_core::world::LightKind::Spot,
                        other => {
                            warnings.push(format!(
                                "Unsupported KHR_lights_punctual type '{other}' on light {li}"
                            ));
                            continue;
                        }
                    };
                    let mut lin_col = [1.0f32, 1.0, 1.0];
                    if let Some(ca) = ldef.get("color").and_then(|v| v.as_array()) {
                        if ca.len() >= 3 {
                            lin_col = [
                                (ca[0].as_f64().unwrap_or(1.0) as f32).max(0.0),
                                (ca[1].as_f64().unwrap_or(1.0) as f32).max(0.0),
                                (ca[2].as_f64().unwrap_or(1.0) as f32).max(0.0),
                            ];
                        }
                    }
                    let peak = lin_col[0].max(lin_col[1]).max(lin_col[2]).max(1.0);
                    let srgb_col = [
                        lin_to_srgb(lin_col[0] / peak),
                        lin_to_srgb(lin_col[1] / peak),
                        lin_to_srgb(lin_col[2] / peak),
                    ];
                    let raw_intensity = (ldef
                        .get("intensity")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(1.0) as f32)
                        .max(0.0)
                        * peak
                        * scale_mult;
                    let authored_range = ldef
                        .get("range")
                        .and_then(|v| v.as_f64())
                        .map(|r| r as f32)
                        .filter(|&r| r > 0.0 && r.is_finite());

                    let wm = world_mat_of(ni);
                    let world_pos = wm.w_axis.truncate();
                    let mut emit_dir = wm.transform_vector3(-Vec3::Z).normalize_or_zero();
                    if emit_dir.length_squared() < 1e-6 {
                        emit_dir = -Vec3::Y;
                    }
                    let world_rot = Quat::from_rotation_arc(-Vec3::Z, emit_dir);
                    let axis_scale = wm
                        .x_axis
                        .truncate()
                        .length()
                        .max(wm.y_axis.truncate().length())
                        .max(wm.z_axis.truncate().length())
                        .max(1e-4);

                    let mut inner_deg = 0.0f32;
                    let mut outer_deg = 45.0f32;
                    if kind == engine_core::world::LightKind::Spot {
                        if let Some(sp) = ldef.get("spot") {
                            let inner_rad = sp
                                .get("innerConeAngle")
                                .and_then(|v| v.as_f64())
                                .unwrap_or(0.0) as f32;
                            let outer_rad = sp
                                .get("outerConeAngle")
                                .and_then(|v| v.as_f64())
                                .unwrap_or(std::f64::consts::FRAC_PI_4)
                                as f32;
                            outer_deg = outer_rad.to_degrees().clamp(1.0, 89.5);
                            inner_deg = inner_rad
                                .to_degrees()
                                .clamp(0.0, (outer_deg - 0.5).max(0.0));
                        }
                    }

                    let mut comp = match kind {
                        engine_core::world::LightKind::Directional => {
                            engine_core::world::LightComponent::directional()
                        }
                        engine_core::world::LightKind::Point
                        | engine_core::world::LightKind::Spot => {
                            let mut c =
                                engine_core::world::LightComponent::point(srgb_col, 1.0, 12.0);
                            c.kind = kind;
                            c
                        }
                        _ => engine_core::world::LightComponent::default(),
                    };
                    comp.color = srgb_col;
                    comp.inner_cone_deg = inner_deg;
                    comp.outer_cone_deg = outer_deg;
                    comp.cast_shadows = kind == engine_core::world::LightKind::Directional;

                    match opts.light_import_mode {
                        GltfLightImportMode::ImportAllPhysical
                        | GltfLightImportMode::ImportDisabled => {
                            comp.physical_mode = true;
                            match kind {
                                engine_core::world::LightKind::Directional => {
                                    comp.photometric_unit =
                                        engine_core::world::LightPhotometricUnit::Lux;
                                    // If authored intensity is tiny Blender/glTF scene units (< 50), preserve sensible Lux floor;
                                    // per glTF 2.0 spec, directional `intensity` is in lux (lm/m^2).
                                    comp.intensity = raw_intensity;
                                    comp.radius = 500.0;
                                }
                                _ => {
                                    comp.photometric_unit =
                                        engine_core::world::LightPhotometricUnit::Candela;
                                    // Per glTF 2.0 spec, point/spot `intensity` is luminous intensity in candela (lm/sr).
                                    comp.intensity = raw_intensity;
                                    comp.radius = match authored_range {
                                        Some(r) => (r * axis_scale).clamp(0.5, 500.0),
                                        None => ((raw_intensity * 0.01 / 0.005).sqrt())
                                            .clamp(4.0, 150.0),
                                    };
                                }
                            }
                        }
                        GltfLightImportMode::ConvertNormalizedScene => {
                            comp.physical_mode = false;
                            comp.photometric_unit =
                                engine_core::world::LightPhotometricUnit::Unitless;
                            comp.intensity = match kind {
                                engine_core::world::LightKind::Directional => {
                                    (raw_intensity / 25_000.0).clamp(0.5, 6.0)
                                }
                                _ => (raw_intensity / 100.0).clamp(0.35, 12.0),
                            };
                            comp.radius = authored_range
                                .map(|r| (r * axis_scale).clamp(1.0, 120.0))
                                .unwrap_or_else(|| (comp.intensity * 3.5).clamp(4.0, 40.0));
                        }
                        GltfLightImportMode::IgnoreSourceLights => unreachable!(),
                    }

                    let lname = ldef
                        .get("name")
                        .and_then(|v| v.as_str())
                        .or_else(|| rn.get("name").and_then(|v| v.as_str()))
                        .map(String::from)
                        .unwrap_or_else(|| format!("gltf_light_{li}_n{ni}"));
                    punctual_lights.push(ImportedGltfLight {
                        name: lname,
                        node_index: ni,
                        light_index: li,
                        enabled: opts.light_import_mode != GltfLightImportMode::ImportDisabled,
                        world_position: world_pos.to_array(),
                        world_rotation: world_rot.to_array(),
                        world_direction: emit_dir.to_array(),
                        component: comp,
                    });
                }
            }
        }
    }
    diag.punctual_lights_imported = punctual_lights.len();

    Ok(ImportedAssetBundle {
        source_path: path.display().to_string(),
        meshes,
        materials,
        skeletons,
        animations,
        warnings,
        gltf_diagnostics: Some(diag),
        mesh_skeleton_bindings,
        animation_skeleton_bindings,
        node_instances,
        punctual_lights,
        morph_animations,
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
    stripped
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect()
}

/// Imports animation-only glTF/GLB clips (e.g. Mixamo `FastRun.glb`, `PistolIdle.glb`, `Shooting.glb`)
/// and retargets their channels by normalized bone name directly onto `target_skel`.
pub fn import_gltf_animations_for_skeleton(
    path: &Path,
    target_skel: &Skeleton,
) -> Result<Vec<AnimationClip>> {
    let (doc, buffers, _images) = gltf::import(path)
        .with_context(|| format!("Failed to import glTF animation '{}'", path.display()))?;

    let mut bone_by_norm: HashMap<String, usize> = HashMap::new();
    for (bi, b) in target_skel.bones.iter().enumerate() {
        bone_by_norm.insert(normalize_bone_name(&b.name), bi);
    }

    let mut node_to_bone: HashMap<usize, usize> = HashMap::new();
    let mut node_local_tr: HashMap<usize, (Vec3, Quat, Vec3)> = HashMap::new();
    let mut node_parent_map: HashMap<usize, usize> = HashMap::new();
    for node in doc.nodes() {
        let (t, r, s) = node.transform().decomposed();
        node_local_tr.insert(
            node.index(),
            (
                Vec3::from_array(t),
                Quat::from_xyzw(r[0], r[1], r[2], r[3]).normalize(),
                Vec3::from_array(s),
            ),
        );
        for ch in node.children() {
            node_parent_map.insert(ch.index(), node.index());
        }
        if let Some(n) = node.name() {
            if let Some(&bi) = bone_by_norm.get(&normalize_bone_name(n)) {
                node_to_bone.insert(node.index(), bi);
            }
        }
    }
    let src_global_rot_of = |mut node_idx: usize| -> Quat {
        let mut chain = Vec::new();
        loop {
            if let Some(&(_, r, _)) = node_local_tr.get(&node_idx) {
                chain.push(r);
            }
            if let Some(&p) = node_parent_map.get(&node_idx) {
                node_idx = p;
            } else {
                break;
            }
        }
        chain.into_iter().rev().fold(Quat::IDENTITY, |acc, q| (acc * q).normalize())
    };
    let src_parent_rot_of = |node_idx: usize| -> Quat {
        node_parent_map
            .get(&node_idx)
            .map(|&p| src_global_rot_of(p))
            .unwrap_or(Quat::IDENTITY)
    };
    let dst_bind_poses: Vec<BoneTransform> = target_skel
        .bones
        .iter()
        .map(|b| b.local_bind_pose)
        .collect();
    let dst_bind_globals = target_skel.compute_global_bone_matrices(&dst_bind_poses);
    let dst_global_rot_of = |bi: usize| -> Quat {
        dst_bind_globals
            .get(bi)
            .map(|m| m.to_scale_rotation_translation().1.normalize())
            .unwrap_or(Quat::IDENTITY)
    };
    let (_, dst_root_rot, _) = target_skel.root_transform.to_scale_rotation_translation();
    let dst_root_rot = dst_root_rot.normalize();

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
            let bone_parent = target_skel.bones.get(bone_idx).and_then(|b| b.parent);
            let is_root_bone = bone_parent.is_none();
            let (src_rest_t, src_rest_r, _) = node_local_tr
                .get(&target_node)
                .copied()
                .unwrap_or((Vec3::ZERO, Quat::IDENTITY, Vec3::ONE));
            let dst_bind = target_skel
                .bones
                .get(bone_idx)
                .map(|b| b.local_bind_pose)
                .unwrap_or_default();
            let src_parent_global_rot = src_parent_rot_of(target_node);
            let dst_parent_global_rot = bone_parent
                .map(&dst_global_rot_of)
                .unwrap_or(dst_root_rot);

            let reader = ch.reader(|b| Some(&buffers[b.index()]));
            let Some(times_iter) = reader.read_inputs() else {
                continue;
            };
            let times: Vec<f32> = times_iter.collect();
            if let Some(&last_t) = times.last() {
                max_time = max_time.max(last_t);
            }
            if let Some(outputs) = reader.read_outputs() {
                match outputs {
                    gltf::animation::util::ReadOutputs::Translations(it) => {
                        if is_root_bone {
                            let src_h = src_rest_t.length().max(1e-4);
                            let dst_h = dst_bind.translation.length().max(1e-4);
                            let height_ratio = (dst_h / src_h).clamp(0.25, 4.0);
                            let root_align = (dst_root_rot.inverse() * src_parent_global_rot).normalize();
                            per_bone_t.insert(
                                bone_idx,
                                times
                                    .iter()
                                    .copied()
                                    .zip(it.map(|arr| {
                                        let delta = Vec3::from_array(arr) - src_rest_t;
                                        dst_bind.translation + (root_align * delta) * height_ratio
                                    }))
                                    .collect(),
                            );
                        }
                    }
                    gltf::animation::util::ReadOutputs::Rotations(rot) => {
                        per_bone_r.insert(
                            bone_idx,
                            times
                                .iter()
                                .copied()
                                .zip(rot.into_f32().map(|q| {
                                    let q_src = Quat::from_xyzw(q[0], q[1], q[2], q[3]).normalize();
                                    // Express source bone delta in world space, then conjugate into target parent's rest frame.
                                    let world_delta = (src_parent_global_rot
                                        * q_src
                                        * src_rest_r.inverse()
                                        * src_parent_global_rot.inverse())
                                    .normalize();
                                    let q_ret = dst_parent_global_rot.inverse()
                                        * world_delta
                                        * dst_parent_global_rot
                                        * dst_bind.rotation;
                                    q_ret.normalize()
                                }))
                                .collect(),
                        );
                    }
                    gltf::animation::util::ReadOutputs::Scales(it) => {
                        per_bone_s.insert(
                            bone_idx,
                            times
                                .iter()
                                .copied()
                                .zip(it.map(Vec3::from_array))
                                .collect(),
                        );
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
                let t = if sample_count > 0 {
                    (si as f32 / sample_count as f32) * max_time
                } else {
                    0.0
                };
                let tr = sample_vec3(per_bone_t.get(&bi), t, bind.translation);
                let rot = sample_quat(per_bone_r.get(&bi), t, bind.rotation);
                let sc = sample_vec3(per_bone_s.get(&bi), t, bind.scale);
                kfs.push(Keyframe {
                    time: t,
                    transform: BoneTransform {
                        translation: tr,
                        rotation: rot,
                        scale: sc,
                    },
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
    if ks.is_empty() {
        return fallback;
    }
    if ks.len() == 1 || time <= ks[0].0 {
        return ks[0].1;
    }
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
    if ks.is_empty() {
        return fallback;
    }
    if ks.len() == 1 || time <= ks[0].0 {
        return ks[0].1;
    }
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
    convert_fbx_via_blender, find_blender_executable, import_fbx, import_stl,
    load_texture_with_mipmaps,
};
pub use obj_loader::{import_obj, merge_meshes_by_material};

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn test_remy_glb_skeleton_and_animations() {
        let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/characters/remy/Remy.glb");
        if !p.exists() {
            return;
        }
        let bundle = import_gltf(&p).expect("import Remy.glb");
        for skeleton in &bundle.skeletons {
            let scale_warnings: Vec<_> = interchange::validate_skeleton(skeleton, 256)
                .into_iter()
                .filter(|warning| warning.contains("bind scale"))
                .collect();
            assert!(
                scale_warnings.is_empty(),
                "{}: {scale_warnings:?}",
                skeleton.name
            );
        }
        println!(
            "REMY: meshes={} mats={} skels={} anims={:?}",
            bundle.meshes.len(),
            bundle.materials.len(),
            bundle.skeletons.len(),
            bundle
                .animations
                .iter()
                .map(|a| (&a.name, a.duration, a.tracks.len()))
                .collect::<Vec<_>>()
        );
        for m in &bundle.meshes {
            let mesh_report = interchange::analyze_mesh(m);
            assert!(
                !mesh_report.tangent_stream_mismatch,
                "{} tangent stream",
                m.name
            );
            assert_eq!(
                mesh_report.non_finite_tangents, 0,
                "{} tangent values",
                m.name
            );
            assert!(!mesh_report.uv1_stream_mismatch, "{} UV1 stream", m.name);
            assert_eq!(mesh_report.non_finite_uv1, 0, "{} UV1 values", m.name);
            assert_eq!(
                mesh_report.morph_target_stream_mismatches, 0,
                "{} morph streams",
                m.name
            );
            assert_eq!(
                mesh_report.non_finite_morph_deltas, 0,
                "{} morph deltas",
                m.name
            );
            let a = m.aabb();
            println!(
                "  mesh={} verts={} sw={} tangents={} mat={} aabb=({:?}..{:?})",
                m.name,
                m.vertices.len(),
                m.skin_weights.len(),
                m.tangents.len(),
                m.material_name,
                a.min,
                a.max
            );
        }
        let skinned_meshes: Vec<_> = bundle
            .meshes
            .iter()
            .filter(|mesh| !mesh.skin_weights.is_empty())
            .collect();
        assert!(
            !skinned_meshes.is_empty(),
            "Remy should retain skin weights"
        );
        for mesh in &skinned_meshes {
            let skeleton_index = bundle
                .mesh_skeleton_bindings
                .get(&mesh.name)
                .copied()
                .unwrap_or_else(|| panic!("{} has no skin-to-skeleton binding", mesh.name));
            let skeleton = bundle
                .skeletons
                .get(skeleton_index)
                .unwrap_or_else(|| panic!("{} points to absent skeleton", mesh.name));
            assert!(mesh.skin_weights.iter().all(|weight| {
                weight
                    .joints
                    .iter()
                    .zip(weight.weights)
                    .all(|(&joint, weight)| {
                        weight <= 0.0 || (joint as usize) < skeleton.bones.len()
                    })
            }));
        }
        let body = skinned_meshes
            .iter()
            .copied()
            .filter(|mesh| bundle.mesh_skeleton_bindings.get(&mesh.name) == Some(&0))
            .max_by_key(|mesh| mesh.vertices.len())
            .unwrap();
        let skel = &bundle.skeletons[0];
        println!("  skel={} bones={}", skel.name, skel.bones.len());
        let idle = bundle
            .animations
            .iter()
            .find(|a| a.name.to_lowercase().contains("idle"))
            .unwrap();
        let poses: Vec<BoneTransform> = skel
            .bones
            .iter()
            .enumerate()
            .map(|(i, b)| idle.sample_bone(i, 0.5, b.local_bind_pose))
            .collect();
        let mats = skel.compute_skin_matrices(&poses);
        let skinned = engine_animation::apply_cpu_skinning(body, &mats);
        let sa = skinned.aabb();
        println!(
            "  SKINNED {} with skeleton {} aabb=({:?}..{:?}) height={:.3}",
            body.name,
            skel.name,
            sa.min,
            sa.max,
            sa.max.y - sa.min.y
        );
        if let Some(shoes) = bundle.meshes.iter().find(|m| {
            m.name.to_lowercase().contains("shoe")
                && bundle.mesh_skeleton_bindings.get(&m.name) == Some(&0)
        }) {
            for clip in &bundle.animations {
                let p: Vec<BoneTransform> = skel
                    .bones
                    .iter()
                    .enumerate()
                    .map(|(i, b)| clip.sample_bone(i, clip.duration * 0.5, b.local_bind_pose))
                    .collect();
                let m = skel.compute_skin_matrices(&p);
                let sv = engine_animation::apply_cpu_skinning_vertices(shoes, &m);
                let my = sv
                    .iter()
                    .map(|v| v.position[1])
                    .fold(f32::INFINITY, f32::min);
                assert!(
                    my.abs() < 0.25,
                    "Remy shoes in '{}' should remain grounded, got min_y={:.4}",
                    clip.name,
                    my
                );
            }
        }
        assert!(!bundle.meshes.is_empty());
        assert!(!bundle.animations.is_empty());

        // Verify companion Mixamo animation-only GLB clips retarget onto Remy's skeleton
        let remy_dir = p.parent().unwrap();
        for fname in ["FastRun.glb", "PistolIdle.glb", "Shooting.glb"] {
            let cp = remy_dir.join(fname);
            if cp.exists() {
                let extra =
                    import_gltf_animations_for_skeleton(&cp, skel).expect("import companion clip");
                assert!(
                    !extra.is_empty(),
                    "{} should contain at least 1 animation clip",
                    fname
                );
                assert!(
                    extra[0].tracks.len() >= 40,
                    "{} should retarget >= 40 Remy bones, got {}",
                    fname,
                    extra[0].tracks.len()
                );
                assert!(
                    extra[0].duration > 0.1,
                    "{} duration should be > 0.1s",
                    fname
                );
            }
        }
    }

    #[test]
    fn selected_real_fbx_clip_retargets_and_deforms_remy_mesh() {
        let Ok(fbx_path) = std::env::var("RED_DRAGON_M36_FBX_FIXTURE") else {
            return;
        };
        let remy_path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/characters/remy/Remy.glb");
        let remy = import_gltf(&remy_path).expect("import Remy target character");
        let body = remy
            .meshes
            .iter()
            .filter(|mesh| !mesh.skin_weights.is_empty())
            .max_by_key(|mesh| mesh.vertices.len())
            .expect("Remy contains a weighted mesh");
        let target_index = *remy
            .mesh_skeleton_bindings
            .get(&body.name)
            .expect("Remy body has a bound skeleton");
        let target_skeleton = &remy.skeletons[target_index];

        let fbx_path = Path::new(&fbx_path);
        let source_hash = blake3::hash(&std::fs::read(fbx_path).expect("read FBX fixture"));
        let (source_skeleton, source_clip, _) =
            fbx_binary_anim::import_binary_fbx_animation(fbx_path, None, None)
                .expect("import source FBX skeleton for coordinate comparison");
        let (retargeted_skeleton, clip, report) =
            fbx_binary_anim::import_binary_fbx_animation(fbx_path, None, Some(target_skeleton))
                .expect("import and retarget source FBX clip onto Remy");
        assert_eq!(retargeted_skeleton.bones.len(), target_skeleton.bones.len());
        assert!(
            clip.tracks.len() >= 20,
            "too few retargeted tracks: output={}, mapped tracks={}, source tracks={}, source bones={}, target bones={}",
            clip.tracks.len(),
            report.retargeted_tracks,
            report.animated_tracks,
            report.bone_count,
            target_skeleton.bones.len()
        );
        assert_eq!(clip.tracks.len(), report.retargeted_tracks);
        let retarget_profile = engine_animation::retarget::RetargetProfile::build_auto(
            &source_skeleton,
            target_skeleton,
        );
        let planted_foot_pairs: Vec<_> = source_skeleton
            .bones
            .iter()
            .enumerate()
            .filter(|(_, bone)| {
                let name = bone.name.to_ascii_lowercase();
                name.contains("foot") || name.contains("ankle")
            })
            .filter_map(|(source_index, _)| {
                retarget_profile
                    .bone_map
                    .get(&source_index)
                    .copied()
                    .map(|target_index| (source_index, target_index))
            })
            .collect();
        assert!(
            planted_foot_pairs.len() >= 2,
            "FBX fixture needs both mapped feet"
        );
        for &(source_foot, target_foot) in &planted_foot_pairs {
            let source_shin = source_skeleton.bones[source_foot].parent;
            let source_thigh = source_shin.and_then(|shin| source_skeleton.bones[shin].parent);
            let target_shin = source_shin.and_then(|shin| retarget_profile.bone_map.get(&shin));
            let target_thigh = source_thigh.and_then(|thigh| retarget_profile.bone_map.get(&thigh));
            println!(
                "  IK chain source={:?} <- {:?} <- {:?}; target={:?} <- {:?} <- {:?}",
                source_skeleton.bones[source_foot].name,
                source_shin.map(|i| source_skeleton.bones[i].name.as_str()),
                source_thigh.map(|i| source_skeleton.bones[i].name.as_str()),
                target_skeleton.bones[target_foot].name,
                target_shin.map(|&i| target_skeleton.bones[i].name.as_str()),
                target_thigh.map(|&i| target_skeleton.bones[i].name.as_str()),
            );
        }

        let mut pose = Vec::new();
        let mut max_deformation_m = 0.0_f32;
        let mut max_extent_change_m = 0.0_f32;
        let mut max_planted_contact_error_m = 0.0_f32;
        let bind_bounds = body.aabb();
        let bind_pose: Vec<_> = target_skeleton
            .bones
            .iter()
            .map(|bone| bone.local_bind_pose)
            .collect();
        let target_bind_globals = target_skeleton.compute_global_bone_matrices(&bind_pose);
        let source_bind_pose: Vec<_> = source_skeleton
            .bones
            .iter()
            .map(|bone| bone.local_bind_pose)
            .collect();
        let source_bind_globals = source_skeleton.compute_global_bone_matrices(&source_bind_pose);
        let bind_vertices = engine_animation::apply_cpu_skinning_vertices(
            body,
            &target_skeleton.compute_skin_matrices(&bind_pose),
        );
        let bind_pose_max_delta = bind_vertices
            .iter()
            .zip(&body.vertices)
            .map(|(skinned, bind)| {
                glam::Vec3::from_array(skinned.position)
                    .distance(glam::Vec3::from_array(bind.position))
            })
            .fold(0.0_f32, f32::max);
        for sample in 0..=8 {
            let time = clip.duration * sample as f32 / 8.0;
            clip.sample_pose_into(time, target_skeleton, &mut pose);
            let skin_matrices = target_skeleton.compute_skin_matrices(&pose);
            let vertices = engine_animation::apply_cpu_skinning_vertices(body, &skin_matrices);
            let global_pose = target_skeleton.compute_global_bone_matrices(&pose);
            assert!(
                vertices
                    .iter()
                    .all(|vertex| { vertex.position.iter().all(|value| value.is_finite()) }),
                "retargeted Remy mesh contains non-finite vertices at {time:.3}s"
            );
            let (farthest_index, sample_max_delta) = vertices
                .iter()
                .zip(&body.vertices)
                .enumerate()
                .map(|(index, (animated, bind))| {
                    (
                        index,
                        glam::Vec3::from_array(animated.position)
                            .distance(glam::Vec3::from_array(bind.position)),
                    )
                })
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .unwrap_or_default();
            max_deformation_m = max_deformation_m.max(sample_max_delta);
            let (min, max) = vertices.iter().fold(
                (
                    glam::Vec3::splat(f32::INFINITY),
                    glam::Vec3::splat(f32::NEG_INFINITY),
                ),
                |(min, max), vertex| {
                    let position = glam::Vec3::from_array(vertex.position);
                    (min.min(position), max.max(position))
                },
            );
            let extent = max - min;
            let bind_extent = bind_bounds.max - bind_bounds.min;
            max_extent_change_m = max_extent_change_m.max((extent - bind_extent).length());
            let max_local_rotation_delta = pose
                .iter()
                .zip(&target_skeleton.bones)
                .map(|(current, bone)| {
                    current
                        .rotation
                        .angle_between(bone.local_bind_pose.rotation)
                })
                .fold(0.0_f32, f32::max);
            let pelvis_position = target_skeleton
                .bones
                .iter()
                .enumerate()
                .find(|(_, bone)| {
                    let name = bone.name.to_ascii_lowercase();
                    name.contains("hips") || name.contains("pelvis")
                })
                .map(|(index, _)| global_pose[index].w_axis.truncate());
            let foot_positions: Vec<_> = target_skeleton
                .bones
                .iter()
                .enumerate()
                .filter(|(_, bone)| {
                    let name = bone.name.to_ascii_lowercase();
                    name.contains("foot") || name.contains("ankle")
                })
                .map(|(index, bone)| (bone.name.as_str(), global_pose[index].w_axis.truncate()))
                .collect();
            let mut source_pose = Vec::new();
            source_clip.sample_pose_into(time, &source_skeleton, &mut source_pose);
            let source_globals = source_skeleton.compute_global_bone_matrices(&source_pose);
            let mut source_previous_pose = Vec::new();
            let mut source_next_pose = Vec::new();
            source_clip.sample_pose_into(
                (time - 0.05).max(0.0),
                &source_skeleton,
                &mut source_previous_pose,
            );
            source_clip.sample_pose_into(
                (time + 0.05).min(source_clip.duration),
                &source_skeleton,
                &mut source_next_pose,
            );
            let source_previous_globals =
                source_skeleton.compute_global_bone_matrices(&source_previous_pose);
            let source_next_globals =
                source_skeleton.compute_global_bone_matrices(&source_next_pose);
            for &(source_foot, target_foot) in &planted_foot_pairs {
                let source_current = source_globals[source_foot].w_axis.truncate();
                let source_bind = source_bind_globals[source_foot].w_axis.truncate();
                let source_previous = source_previous_globals[source_foot].w_axis.truncate();
                let source_next = source_next_globals[source_foot].w_axis.truncate();
                let sample_span =
                    ((time + 0.05).min(source_clip.duration) - (time - 0.05).max(0.0)).max(1e-4);
                let source_speed = source_previous.distance(source_next) / sample_span;
                if (source_current.y - source_bind.y).abs() <= 0.08 && source_speed <= 0.20 {
                    let desired = target_bind_globals[target_foot].w_axis.truncate()
                        + (source_current - source_bind) * retarget_profile.root_height_scale;
                    max_planted_contact_error_m = max_planted_contact_error_m
                        .max((global_pose[target_foot].w_axis.truncate() - desired).length());
                }
            }
            let source_feet: Vec<_> = source_skeleton
                .bones
                .iter()
                .enumerate()
                .filter(|(_, bone)| {
                    let name = bone.name.to_ascii_lowercase();
                    name.contains("foot") || name.contains("ankle")
                })
                .map(|(index, bone)| (bone.name.as_str(), source_globals[index].w_axis.truncate()))
                .collect();
            println!(
                "  sample={sample}/8 time={time:.3}s max_vertex_delta={sample_max_delta:.5}m vertex={farthest_index} extent=({:.3},{:.3},{:.3})m max_local_rotation_delta={max_local_rotation_delta:.3}rad pelvis={pelvis_position:?} feet={foot_positions:?} source_feet={source_feet:?}",
                extent.x, extent.y, extent.z,
            );
        }
        // The leg IK is baked at 30 Hz; measure contact at every baked time as
        // well as the coarser deformation samples above to catch interpolation
        // drift between the nine report points.
        let dense_samples = (clip.duration * 30.0).ceil() as usize;
        let mut dense_target_pose = Vec::new();
        let mut dense_source_pose = Vec::new();
        let mut dense_previous_pose = Vec::new();
        let mut dense_next_pose = Vec::new();
        for frame in 0..=dense_samples {
            let time = (frame as f32 / 30.0).min(clip.duration);
            clip.sample_pose_into(time, target_skeleton, &mut dense_target_pose);
            source_clip.sample_pose_into(time, &source_skeleton, &mut dense_source_pose);
            source_clip.sample_pose_into(
                (time - 0.05).max(0.0),
                &source_skeleton,
                &mut dense_previous_pose,
            );
            source_clip.sample_pose_into(
                (time + 0.05).min(source_clip.duration),
                &source_skeleton,
                &mut dense_next_pose,
            );
            let dense_target_globals =
                target_skeleton.compute_global_bone_matrices(&dense_target_pose);
            let dense_source_globals =
                source_skeleton.compute_global_bone_matrices(&dense_source_pose);
            let dense_previous_globals =
                source_skeleton.compute_global_bone_matrices(&dense_previous_pose);
            let dense_next_globals = source_skeleton.compute_global_bone_matrices(&dense_next_pose);
            for &(source_foot, target_foot) in &planted_foot_pairs {
                let source_current = dense_source_globals[source_foot].w_axis.truncate();
                let source_bind = source_bind_globals[source_foot].w_axis.truncate();
                let source_previous = dense_previous_globals[source_foot].w_axis.truncate();
                let source_next = dense_next_globals[source_foot].w_axis.truncate();
                let sample_span =
                    ((time + 0.05).min(source_clip.duration) - (time - 0.05).max(0.0)).max(1e-4);
                let source_speed = source_previous.distance(source_next) / sample_span;
                if (source_current.y - source_bind.y).abs() <= 0.08 && source_speed <= 0.20 {
                    let desired = target_bind_globals[target_foot].w_axis.truncate()
                        + (source_current - source_bind) * retarget_profile.root_height_scale;
                    max_planted_contact_error_m = max_planted_contact_error_m.max(
                        (dense_target_globals[target_foot].w_axis.truncate() - desired).length(),
                    );
                }
            }
        }
        assert!(
            max_deformation_m > 0.01,
            "retargeted clip did not visibly deform Remy: max displacement={max_deformation_m:.5}m"
        );
        assert!(
            max_planted_contact_error_m < 0.25,
            "retargeted planted feet drifted too far: {max_planted_contact_error_m:.4}m"
        );
        assert_eq!(
            blake3::hash(&std::fs::read(fbx_path).expect("reread FBX fixture")),
            source_hash,
            "retargeting modified the source FBX"
        );
        println!(
            "FBX-to-Remy CPU skinning: source bones={}, source tracks={}, mapped bones={}, retargeted tracks={}, duration={:.3}s, has_root_motion={}, mesh={}, bind-pose max delta={bind_pose_max_delta:.6}m, max planted-foot error={max_planted_contact_error_m:.5}m, max vertex displacement={max_deformation_m:.5}m, max AABB extent delta={max_extent_change_m:.5}m, source hash preserved",
            report.bone_count,
            report.animated_tracks,
            report.retargeted_tracks,
            clip.tracks.len(),
            clip.duration,
            report.has_root_motion,
            body.name
        );
    }

    #[test]
    fn selected_real_fbx_clip_retargets_to_zombie_rig() {
        let Ok(fbx_path) = std::env::var("RED_DRAGON_M36_FBX_FIXTURE") else {
            return;
        };
        let fbx_path = Path::new(&fbx_path);
        let gltf_path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/characters/zombie/Zombie.glb");
        let bundle = import_gltf(&gltf_path).expect("import repository Zombie target GLB");
        let (source, source_clip, _) =
            fbx_binary_anim::import_binary_fbx_animation(fbx_path, None, None)
                .expect("import source FBX animation");
        let find_chain = |skeleton: &engine_animation::Skeleton, foot_joint| {
            let mut candidates = skeleton.bones.iter().enumerate().filter(|(_, bone)| {
                engine_animation::retarget::classify_semantic_joint(&bone.name) == Some(foot_joint)
            });
            let (foot, _) = candidates.next()?;
            if candidates.next().is_some() {
                return None;
            }
            let shin = skeleton.bones[foot].parent?;
            let thigh = skeleton.bones[shin].parent?;
            Some((thigh, shin, foot))
        };
        let target_index = bundle
            .skeletons
            .iter()
            .enumerate()
            .filter(|(_, skeleton)| {
                find_chain(
                    skeleton,
                    engine_animation::retarget::SemanticJoint::LeftFoot,
                )
                .is_some()
                    && find_chain(
                        skeleton,
                        engine_animation::retarget::SemanticJoint::RightFoot,
                    )
                    .is_some()
            })
            .max_by_key(|(_, skeleton)| skeleton.bones.len())
            .map(|(index, _)| index)
            .expect("target GLB contains a complete humanoid leg rig");
        let target = &bundle.skeletons[target_index];
        let mesh = bundle
            .meshes
            .iter()
            .filter(|mesh| !mesh.skin_weights.is_empty())
            .filter(|mesh| bundle.mesh_skeleton_bindings.get(&mesh.name) == Some(&target_index))
            .max_by_key(|mesh| mesh.vertices.len())
            .expect("selected target skeleton has a weighted mesh");
        let profile = engine_animation::retarget::RetargetProfile::build_auto(&source, target);
        for foot_joint in [
            engine_animation::retarget::SemanticJoint::LeftFoot,
            engine_animation::retarget::SemanticJoint::RightFoot,
        ] {
            let (target_thigh, target_shin, target_foot) =
                find_chain(target, foot_joint).expect("target leg chain");
            let (source_thigh, source_shin, source_foot) =
                find_chain(&source, foot_joint).expect("source leg chain");
            assert_eq!(profile.bone_map.get(&source_thigh), Some(&target_thigh));
            assert_eq!(profile.bone_map.get(&source_shin), Some(&target_shin));
            assert_eq!(profile.bone_map.get(&source_foot), Some(&target_foot));
        }
        let (_, clip, report) =
            fbx_binary_anim::import_binary_fbx_animation(fbx_path, None, Some(target))
                .expect("retarget FBX onto additional real rig");
        assert!(report.retargeted_tracks >= 20);
        let bind_pose: Vec<_> = target
            .bones
            .iter()
            .map(|bone| bone.local_bind_pose)
            .collect();
        let target_bind_globals = target.compute_global_bone_matrices(&bind_pose);
        let target_bind_skin = target.compute_skin_matrices(&bind_pose);
        let bind_vertices = engine_animation::apply_cpu_skinning_vertices(mesh, &target_bind_skin);
        let source_bind_pose: Vec<_> = source
            .bones
            .iter()
            .map(|bone| bone.local_bind_pose)
            .collect();
        let source_bind_globals = source.compute_global_bone_matrices(&source_bind_pose);
        let mut max_contact_error_m = 0.0f32;
        let mut max_deformation_m = 0.0f32;
        let mut pose = Vec::new();
        let mut source_pose = Vec::new();
        let mut previous_pose = Vec::new();
        let mut next_pose = Vec::new();
        let sample_count = (clip.duration * 30.0).ceil() as usize;
        for frame in 0..=sample_count {
            let time = (frame as f32 / 30.0).min(clip.duration);
            clip.sample_pose_into(time, target, &mut pose);
            source_clip.sample_pose_into(time, &source, &mut source_pose);
            source_clip.sample_pose_into((time - 0.05).max(0.0), &source, &mut previous_pose);
            source_clip.sample_pose_into(
                (time + 0.05).min(source_clip.duration),
                &source,
                &mut next_pose,
            );
            let source_globals = source.compute_global_bone_matrices(&source_pose);
            let previous_globals = source.compute_global_bone_matrices(&previous_pose);
            let next_globals = source.compute_global_bone_matrices(&next_pose);
            let target_globals = target.compute_global_bone_matrices(&pose);
            let skin_matrices = target.compute_skin_matrices(&pose);
            let vertices = engine_animation::apply_cpu_skinning_vertices(mesh, &skin_matrices);
            for (bind, animated) in bind_vertices.iter().zip(&vertices) {
                let bind_position = Vec3::from_array(bind.position);
                let animated_position = Vec3::from_array(animated.position);
                assert!(animated_position.is_finite());
                max_deformation_m =
                    max_deformation_m.max(bind_position.distance(animated_position));
            }
            for foot_joint in [
                engine_animation::retarget::SemanticJoint::LeftFoot,
                engine_animation::retarget::SemanticJoint::RightFoot,
            ] {
                let (_, _, source_foot) = find_chain(&source, foot_joint).unwrap();
                let (_, _, target_foot) = find_chain(target, foot_joint).unwrap();
                let current = source_globals[source_foot].w_axis.truncate();
                let bind = source_bind_globals[source_foot].w_axis.truncate();
                let previous = previous_globals[source_foot].w_axis.truncate();
                let next = next_globals[source_foot].w_axis.truncate();
                let sample_span =
                    ((time + 0.05).min(source_clip.duration) - (time - 0.05).max(0.0)).max(1e-4);
                let speed = previous.distance(next) / sample_span;
                if (current.y - bind.y).abs() <= 0.08 && speed <= 0.20 {
                    let desired = target_bind_globals[target_foot].w_axis.truncate()
                        + (current - bind) * profile.root_height_scale;
                    max_contact_error_m = max_contact_error_m
                        .max((target_globals[target_foot].w_axis.truncate() - desired).length());
                }
            }
        }
        assert!(max_deformation_m > 0.01, "target mesh did not deform");
        assert!(
            max_contact_error_m < 0.25,
            "planted foot error {max_contact_error_m:.4}m"
        );
        println!(
            "Additional real-rig FBX retarget: asset={}, skeleton={} ({} bones), mesh={}, tracks={}, samples={}, max planted-foot error={max_contact_error_m:.5}m, max mesh deformation={max_deformation_m:.5}m",
            gltf_path.display(),
            target.name,
            target.bones.len(),
            mesh.name,
            clip.tracks.len(),
            sample_count + 1,
        );
    }

    #[test]
    fn test_import_options_and_asset_classification() {
        assert_eq!(
            classify_asset_path(Path::new("hero.fbx")),
            ImportedAssetKind::Model3D
        );
        assert_eq!(
            classify_asset_path(Path::new("albedo.png")),
            ImportedAssetKind::TexturePbr
        );
        assert_eq!(
            classify_asset_path(Path::new("footstep.wav")),
            ImportedAssetKind::Audio
        );
        assert_eq!(
            classify_asset_path(Path::new("palermo.geojson")),
            ImportedAssetKind::GeoLidar
        );
        assert_eq!(
            classify_asset_path(Path::new("survey.las")),
            ImportedAssetKind::GeoLidar
        );
        assert_eq!(
            classify_asset_path(Path::new("survey.laz")),
            ImportedAssetKind::GeoLidar
        );

        let mut bundle = ImportedAssetBundle {
            source_path: "test.obj".into(),
            meshes: vec![MeshData::cube(1.0)],
            materials: vec![],
            skeletons: vec![],
            animations: vec![],
            warnings: vec![],
            gltf_diagnostics: None,
            mesh_skeleton_bindings: HashMap::new(),
            animation_skeleton_bindings: Vec::new(),
            morph_animations: Default::default(),
            node_instances: Vec::new(),
            punctual_lights: Vec::new(),
        };
        bundle.meshes[0]
            .morph_targets
            .push(engine_core::mesh::MorphTargetDelta {
                name: "axis".into(),
                position_deltas: vec![Vec3::X.to_array(); 24],
                normal_deltas: vec![Vec3::X.to_array(); 24],
                tangent_deltas: vec![Vec3::X.to_array(); 24],
            });
        let opts = ImportOptions {
            uniform_scale: 2.0,
            rotation_deg: [0.0, 90.0, 0.0],
            recalculate_normals: true,
            ..Default::default()
        };
        apply_import_options(&mut bundle, &opts);
        let aabb = bundle.meshes[0].aabb();
        assert!(
            (aabb.max.x - 1.0).abs() < 1e-3,
            "Scaled cube half-extent should be 1.0"
        );
        let morph = &bundle.meshes[0].morph_targets[0];
        assert!(Vec3::from_array(morph.position_deltas[0]).abs_diff_eq(-2.0 * Vec3::Z, 1e-5));
        assert!(Vec3::from_array(morph.normal_deltas[0]).abs_diff_eq(-Vec3::Z, 1e-5));
        assert!(Vec3::from_array(morph.tangent_deltas[0]).abs_diff_eq(-Vec3::Z, 1e-5));
    }

    #[test]
    fn test_sponza_benchmark_obj_and_mtl_textures() {
        let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/sponza/sponza.obj");
        if !p.exists() {
            return;
        }
        let mut bundle = import_obj(&p).expect("import Sponza OBJ");
        apply_import_options(
            &mut bundle,
            &ImportOptions {
                uniform_scale: 0.01,
                ..Default::default()
            },
        );
        let merged = merge_meshes_by_material(bundle.meshes, "Sponza");
        let tex_count = bundle
            .materials
            .iter()
            .filter(|m| m.albedo_texture.is_some())
            .count();
        assert!(
            merged.len() >= 15 && merged.len() <= 40,
            "Expected ~25 batched Sponza material meshes, got {}",
            merged.len()
        );
        assert!(
            tex_count >= 15,
            "Expected Sponza diffuse TGA textures resolved, got {}",
            tex_count
        );
    }

    #[test]
    fn selected_real_gltf_skin_binding_and_animation_are_consistent() {
        let Some(path) = std::env::var_os("RED_DRAGON_M36_GLTF_SKIN_FIXTURE") else {
            return;
        };
        let path = PathBuf::from(path);
        let bundle = import_gltf(&path).expect("import selected real skinned GLB");
        let mut skinned_count = 0usize;
        for mesh in bundle
            .meshes
            .iter()
            .filter(|mesh| !mesh.skin_weights.is_empty())
        {
            skinned_count += 1;
            let mesh_report = interchange::analyze_mesh(mesh);
            assert!(
                !mesh_report.tangent_stream_mismatch,
                "{} tangent stream",
                mesh.name
            );
            assert_eq!(
                mesh_report.non_finite_tangents, 0,
                "{} tangent values",
                mesh.name
            );
            assert!(!mesh_report.uv1_stream_mismatch, "{} UV1 stream", mesh.name);
            assert_eq!(mesh_report.non_finite_uv1, 0, "{} UV1 values", mesh.name);
            assert_eq!(
                mesh_report.morph_target_stream_mismatches, 0,
                "{} morph streams",
                mesh.name
            );
            assert_eq!(
                mesh_report.non_finite_morph_deltas, 0,
                "{} morph deltas",
                mesh.name
            );
            let skeleton_index = bundle
                .mesh_skeleton_bindings
                .get(&mesh.name)
                .copied()
                .unwrap_or_else(|| {
                    panic!("{} has retained weights but no skeleton binding", mesh.name)
                });
            let skeleton = bundle.skeletons.get(skeleton_index).unwrap_or_else(|| {
                panic!("{} references absent skeleton {skeleton_index}", mesh.name)
            });
            let bounds = mesh.aabb();
            let clip_index = bundle
                .animation_skeleton_bindings
                .iter()
                .enumerate()
                .filter(|(_, &index)| index == skeleton_index)
                .max_by_key(|(index, _)| bundle.animations[*index].tracks.len())
                .map(|(index, _)| index);
            let bind_pose: Vec<_> = skeleton
                .bones
                .iter()
                .map(|bone| bone.local_bind_pose)
                .collect();
            let bind_matrices = skeleton.compute_skin_matrices(&bind_pose);
            let rest_vertices = engine_animation::apply_cpu_skinning_vertices(mesh, &bind_matrices);
            let mut rest_pose_offset = 0.0f32;
            let mut mesh_max_displacement = 0.0f32;
            if let Some(clip_index) = clip_index {
                let clip = &bundle.animations[clip_index];
                for sample in 0..=12 {
                    let mut pose = Vec::new();
                    clip.sample_pose_into(
                        clip.duration * sample as f32 / 12.0,
                        skeleton,
                        &mut pose,
                    );
                    let matrices = skeleton.compute_skin_matrices(&pose);
                    let animated_vertices =
                        engine_animation::apply_cpu_skinning_vertices(mesh, &matrices);
                    for ((bind, rest), animated) in mesh
                        .vertices
                        .iter()
                        .zip(&rest_vertices)
                        .zip(animated_vertices)
                    {
                        mesh_max_displacement = mesh_max_displacement.max(
                            (Vec3::from_array(bind.position) - Vec3::from_array(animated.position))
                                .length(),
                        );
                        rest_pose_offset = rest_pose_offset.max(
                            (Vec3::from_array(rest.position) - Vec3::from_array(bind.position))
                                .length(),
                        );
                    }
                }
            }
            println!(
                "  M36 part={} skeleton={} ({} bones) clip={} vertices={} bind_bounds=({:?}..{:?}) rest_pose_offset={rest_pose_offset:.4}m sampled_displacement={mesh_max_displacement:.4}m",
                mesh.name,
                skeleton.name,
                skeleton.bones.len(),
                clip_index.map(|index| bundle.animations[index].name.as_str()).unwrap_or("bind-pose"),
                mesh.vertices.len(),
                bounds.min,
                bounds.max,
            );
            assert!(
                rest_pose_offset < 1e-4,
                "{} bind pose offset: {rest_pose_offset:.5}m",
                mesh.name
            );
            if mesh.name == "Object_15_p0" {
                let shoulder = skeleton
                    .bones
                    .iter()
                    .position(|bone| bone.name == "mixamorig:LeftShoulder_26")
                    .expect("partial skin includes its weighted left shoulder joint");
                let spine2 = skeleton
                    .bones
                    .iter()
                    .position(|bone| bone.name == "mixamorig:Spine2_51")
                    .expect("partial skin hierarchy includes the omitted Spine2 ancestor");
                assert_eq!(skeleton.bones[shoulder].parent, Some(spine2));
                assert!(
                    rest_pose_offset < 0.05,
                    "Object_15 bind-pose offset {rest_pose_offset:.4}m indicates a missing ancestor transform"
                );
            }
            for weight in &mesh.skin_weights {
                for (&joint, &weight) in weight.joints.iter().zip(&weight.weights) {
                    assert!(
                        weight <= 0.0 || (joint as usize) < skeleton.bones.len(),
                        "{} joint {} is outside bound skeleton '{}' ({} bones)",
                        mesh.name,
                        joint,
                        skeleton.name,
                        skeleton.bones.len()
                    );
                }
            }
        }
        assert!(
            skinned_count > 0,
            "selected GLB contains no retained skinned meshes"
        );
        assert_eq!(
            bundle.animation_skeleton_bindings.len(),
            bundle.animations.len(),
            "every imported glTF animation clip must identify its skeleton"
        );
        for (clip, &skeleton_index) in bundle
            .animations
            .iter()
            .zip(&bundle.animation_skeleton_bindings)
        {
            let skeleton = bundle
                .skeletons
                .get(skeleton_index)
                .expect("animation clip references an imported skeleton");
            assert!(clip.tracks.keys().all(|&bone| bone < skeleton.bones.len()));
        }
        let validation = crate::interchange::validate_imported_bundle(&bundle, None);
        assert!(validation.skin_bind_pose_warnings.is_empty());
        assert_eq!(
            bundle
                .gltf_diagnostics
                .as_ref()
                .unwrap()
                .skin_bind_pose_meshes_repaired,
            skinned_count
        );
        assert!(
            validation.animation_errors.is_empty(),
            "{:?}",
            validation.animation_errors
        );
        assert!(!validation
            .animation_warnings
            .iter()
            .any(|warning| { warning.contains("clip-to-skeleton binding") }));
        let (clip, skeleton_index) = bundle
            .animations
            .iter()
            .zip(&bundle.animation_skeleton_bindings)
            .max_by_key(|(clip, _)| clip.tracks.len())
            .filter(|(clip, _)| !clip.tracks.is_empty())
            .expect("selected GLB contains a supported animation on a bound skeleton");
        let skeleton = &bundle.skeletons[*skeleton_index];
        let animated_mesh = bundle
            .meshes
            .iter()
            .filter(|mesh| !mesh.skin_weights.is_empty())
            .filter(|mesh| bundle.mesh_skeleton_bindings.get(&mesh.name) == Some(skeleton_index))
            .max_by_key(|mesh| mesh.vertices.len())
            .expect("the most animated skeleton has at least one bound skinned mesh");
        let mut max_displacement = 0.0f32;
        for sample in 0..=12 {
            let t = clip.duration * sample as f32 / 12.0;
            let mut pose = Vec::new();
            clip.sample_pose_into(t, skeleton, &mut pose);
            let matrices = skeleton.compute_skin_matrices(&pose);
            let vertices = engine_animation::apply_cpu_skinning_vertices(animated_mesh, &matrices);
            for (bind, animated) in animated_mesh.vertices.iter().zip(vertices) {
                max_displacement = max_displacement.max(
                    (Vec3::from_array(bind.position) - Vec3::from_array(animated.position))
                        .length(),
                );
            }
        }
        assert!(
            max_displacement > 0.001,
            "supported animation did not deform the bound mesh (max displacement={max_displacement:.6} m)"
        );
        println!(
            "M36 real GLB skin fixture: skins={}, meshes={}, bound_skinned_meshes={}, repaired_bind_meshes={}, clips={}, tested_skeleton={} ({} bones), tested_clip_tracks={}, max_deformation={max_displacement:.4} m",
            bundle.skeletons.len(),
            bundle.meshes.len(),
            skinned_count,
            bundle
                .gltf_diagnostics
                .as_ref()
                .unwrap()
                .skin_bind_pose_meshes_repaired,
            bundle.animations.len(),
            skeleton.name,
            skeleton.bones.len(),
            clip.tracks.len(),
        );
    }

    #[test]
    fn selected_real_gltf_bind_pose_repair_fixture_set_preserves_source() {
        let Some(fixtures) = std::env::var_os("RED_DRAGON_M36_GLTF_BIND_REPAIR_FIXTURES") else {
            return;
        };
        for fixture in fixtures
            .to_string_lossy()
            .split(';')
            .filter(|p| !p.is_empty())
        {
            let path = PathBuf::from(fixture);
            let source_hash = blake3::hash(&std::fs::read(&path).expect("read source fixture"));
            let bundle = import_gltf(&path).expect("import selected bind-repair fixture");
            let mut bound_meshes = 0usize;
            for mesh in bundle
                .meshes
                .iter()
                .filter(|mesh| !mesh.skin_weights.is_empty())
            {
                bound_meshes += 1;
                let skeleton_index = *bundle
                    .mesh_skeleton_bindings
                    .get(&mesh.name)
                    .unwrap_or_else(|| panic!("{} has no skeleton binding", mesh.name));
                let skeleton = bundle
                    .skeletons
                    .get(skeleton_index)
                    .expect("bound skeleton exists");
                let measurement = interchange::measure_skin_bind_pose(mesh, skeleton)
                    .expect("weighted mesh and skeleton bind pose can be measured");
                assert!(
                    measurement.p95_displacement_m <= measurement.tolerance_m,
                    "{} remains outside bind-pose tolerance: p95={:.5}m tolerance={:.5}m",
                    mesh.name,
                    measurement.p95_displacement_m,
                    measurement.tolerance_m
                );
            }
            assert!(
                bound_meshes > 0,
                "fixture contains no weighted meshes: {fixture}"
            );
            assert!(
                crate::interchange::validate_imported_bundle(&bundle, None)
                    .skin_bind_pose_warnings
                    .is_empty(),
                "fixture retains bind-pose warnings: {fixture}"
            );
            assert_eq!(
                blake3::hash(&std::fs::read(&path).expect("reread source fixture")),
                source_hash,
                "import modified the source fixture: {fixture}"
            );
            let repaired = bundle
                .gltf_diagnostics
                .as_ref()
                .map(|diagnostics| diagnostics.skin_bind_pose_meshes_repaired)
                .unwrap_or_default();
            println!(
                "M36 bind-repair fixture: {} weighted_meshes={bound_meshes}, repaired_meshes={repaired}, source_hash_preserved=true",
                path.display()
            );
        }
    }

    #[test]
    fn test_zombie_glb_and_animations() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/characters/zombie");
        let glb = dir.join("Zombie.glb");
        if !glb.exists() {
            return;
        }
        let bundle = import_gltf(&glb).expect("import Zombie.glb");
        assert!(
            !bundle.meshes.is_empty(),
            "Zombie.glb should contain skinned meshes"
        );
        assert!(
            !bundle.skeletons.is_empty(),
            "Zombie.glb should contain a Mixamo skeleton"
        );
        let skel = &bundle.skeletons[0];
        for fname in [
            "ZombieIdle.glb",
            "ZombieWalk.glb",
            "ZombieAttack.glb",
            "ZombieDeath.glb",
        ] {
            let cp = dir.join(fname);
            let extra =
                import_gltf_animations_for_skeleton(&cp, skel).expect("import Zombie animation");
            assert!(
                !extra.is_empty(),
                "{} should contain at least 1 clip",
                fname
            );
            assert!(
                extra[0].tracks.len() >= 40,
                "{} should retarget >= 40 Zombie bones",
                fname
            );
        }
    }

    #[test]
    fn gltf_character_import_preserves_pbr_channels_linear_factors_and_tpose_retarget() {
        // The game owns the fixture selection. Remy has seven mesh parts and
        // cannot exercise the single-mesh T-pose import contract.
        let projects = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../projects");
        let Some(manifest) = projects.read_dir().into_iter().flatten().flatten()
            .map(|entry| entry.path().join("Tests/m52bis_motion.json"))
            .find(|path| path.is_file()) else {
            return;
        };
        let config: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&manifest).unwrap()).unwrap();
        let glb = manifest.parent().unwrap().join(config["pbr_tpose_fixture"].as_str().unwrap());
        let bundle = import_gltf(&glb).expect("import project T-pose fixture");
        assert_eq!(bundle.meshes.len(), 1);
        assert_eq!(bundle.skeletons.len(), 1);
        assert_eq!(bundle.materials.len(), 1);
        assert!(bundle.animations.len() >= 2, "expected native Walk/Run clips");

        let mat = &bundle.materials[0];
        assert!(mat.linear_color_factors, "glTF PBR must use hardware sRGB albedo + linear factors");
        assert!(mat.albedo_texture.is_some(), "BaseColor texture must be preserved");
        assert!(mat.normal_texture.is_some(), "Normal texture must be preserved");
        assert!(mat.metallic_roughness_texture.is_some(), "MetallicRoughness texture must be preserved");
        assert!(mat.double_sided, "glTF doubleSided flag must be preserved");
        assert!((mat.metallic - 1.0).abs() < 1e-4, "glTF metallicFactor default 1.0 must not be clamped when MR map exists");
        assert!((mat.roughness - 1.0).abs() < 1e-4, "glTF roughnessFactor default 1.0 must not be clamped when MR map exists");

        let skel = &bundle.skeletons[0];
        let mixamo_joints = skel.bones.iter().filter(|b| b.name.contains("mixamorig")).count();
        assert_eq!(mixamo_joints, 23, "Expected 23 mixamorig:* joints (plus headfront & Armature, total={})", skel.bones.len());
        assert!(skel.bones.len() >= 24 && skel.bones.len() <= 25);
        assert!(engine_animation::skinning::validate_skeleton(skel).is_ok());

        // Verify T-pose arms are horizontal (world Y delta between LeftArm and LeftHand < 0.08m)
        let bind: Vec<_> = skel.bones.iter().map(|b| b.local_bind_pose).collect();
        let globals = skel.compute_global_bone_matrices(&bind);
        let l_arm = skel.find_socket_bone("LeftArm").expect("LeftArm");
        let l_hand = skel.find_socket_bone("LeftHand").expect("LeftHand");
        let dy = (globals[l_arm].w_axis.y - globals[l_hand].w_axis.y).abs();
        assert!(dy < 0.08, "T-pose LeftArm->LeftHand vertical drop must be < 8cm (got {dy:.3}m)");

        // Verify Mixamo T-pose FBX retargets cleanly with root_height_scale near 1.0 (no 4.0 cm/m clamp!)
        let mixamo_idle = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/animations/mixamo/Idle.fbx");
        if mixamo_idle.exists() {
            let (src_skel, _, _) = crate::fbx_binary_anim::import_binary_fbx_animation(&mixamo_idle, None, None).unwrap();
            let (_, clip, rep) =
                crate::fbx_binary_anim::import_binary_fbx_animation(&mixamo_idle, Some("Idle"), Some(skel))
                    .expect("retarget Mixamo Idle onto T-pose fixture");
            let prof = engine_animation::retarget::RetargetProfile::build_auto(&src_skel, skel);
            assert!(
                (prof.root_height_scale - 1.0).abs() < 0.25,
                "World-space root_height_scale should be ~1.0 (got {})",
                prof.root_height_scale
            );
            assert!(rep.retargeted_tracks >= 20);
            assert!(clip.duration > 1.0);
        }
    }
}
