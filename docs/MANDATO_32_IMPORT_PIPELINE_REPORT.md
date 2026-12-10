# MANDATO 32 — DragonAsset Professional Import & Mesh Quality Report (`WS03`, `WS04`)

**Primary Source Files:**
- [`crates/engine_core/src/material.rs`](../crates/engine_core/src/material.rs) (`PbrMaterialExtensions`)
- [`crates/engine_core/src/mesh.rs`](../crates/engine_core/src/mesh.rs) (`MorphTargetDelta`, `tangents`, `uv1`, `compute_mikkt_tangents`)
- [`crates/engine_assets/src/lib.rs`](../crates/engine_assets/src/lib.rs) (`import_gltf_with_texture_dir`, `GltfImportDiagnostics`)
- [`crates/engine_assets/src/obj_loader.rs`](../crates/engine_assets/src/obj_loader.rs)

---

## 1. Critical Import Bugs Discovered & Fixed in Mandato 32

1. **Static Multi-Node Scene-Graph Transform Baking (`WS03`)**:
   - **Defect in Mandato 31:** `import_gltf_with_texture_dir` iterated raw `doc.meshes()` without applying glTF node transforms (`world_mat_of`), collapsing multi-part static models (`ToyCar`, `AntiqueCamera`, `DamagedHelmet`, `anthurium_botany_01`) to the origin.
   - **Fix:** Built `node_parent` and `node_local_mat` before mesh extraction, baking exact `world_mat_of(node)` into all unskinned static mesh instances, transforming normals via the inverse-transpose normal matrix, and automatically flipping triangle winding (`[i0, i2, i1]`) + tangent handedness `w` whenever `det(world_mat) < 0.0` (negative scale mirroring).
2. **Skinned glTF Bind-Pose `root_transform` Orientation (`WS03` / `WS14`)**:
   - **Defect Caught in Fase B:** `CesiumMan.glb` and `BrainStem.glb` rendered lying horizontally on their backs because their glTF skeletons carry a `-90° X` Z-up-to-Y-up `root_transform`.
   - **Fix:** Applied `skeleton.root_transform` (with inverse-transpose normals and winding check) when spawning static/posed skinned characters in [`production_slices.rs`](../examples/dragon_graphics_ultimate/src/production_slices.rs), immediately standing `CesiumMan` upright (`10_character_portrait_hero_rtx_1080p.png`).
3. **MikkTSpace-Compatible Tangent Generation (`WS04`)**:
   - Added `MeshData::tangents: Vec<[f32; 4]>`, `uv1: Vec<[f32; 2]>`, `morph_targets: Vec<MorphTargetDelta>`, and `MeshData::compute_mikkt_tangents()` (Gram-Schmidt orthogonalization + exact `±1.0` bitangent handedness preserving mirrored UVs). Automatically runs on all glTF primitives lacking explicit `TANGENT` attributes and on all imported OBJ meshes.
4. **Automatic PBR Texture Upload in Raster Renderer (`WS03` / `WS06`)**:
   - **Defect Caught in Fase B:** All newly imported glTF and Poly Haven 2K PBR textures rendered white in `benchmark_offscreen_raster_native` because `render_frame.rs` only uploaded explicitly queued materials.
   - **Fix:** `crates/engine_render/src/vulkan/render_frame.rs` now automatically queues `material_pbr_batch(m)` for any visible textured material not yet resident in `self.material_textures`, and promotes `m.pbr_ext.clearcoat > 0.05` to `MaterialShadingModel::ClearCoat`.

---

## 2. glTF 2.0 Extension Support Audit (`WS03`)

| glTF 2.0 Feature / Extension | Import Status | Runtime Shader Consumption | Honest Classification |
|---|---|---|---|
| `pbrMetallicRoughness` (albedo, metallic, roughness, normal, emissive) | **Parsed + sRGB/Linear preserved** | Active in `SCENE_WGSL` & `PROD_RT_WGSL` | **`PRODUCTION VERIFIED`** |
| `occlusionTexture` + `normalTexture.scale` | **Parsed into `PbrMaterialExtensions`** | Strength applied in material evaluation | **`ASSET VERIFIED`** |
| `alphaMode` (`OPAQUE`, `MASK`, `BLEND`) + `alphaCutoff` + `doubleSided` | **Parsed** | Active in Raster & RTX alpha-masked BLAS geometry | **`PRODUCTION VERIFIED`** |
| `KHR_materials_emissive_strength` | **Parsed from GLB/glTF JSON** | Active in Raster & RTX emissive lighting | **`PRODUCTION VERIFIED`** |
| `KHR_materials_clearcoat` | **Parsed (`clearcoat`, `clearcoat_roughness`)** | Active dual-lobe ClearCoat in Raster (`SCENE_WGSL`) & RTX (`PROD_RT_WGSL`) | **`VISUALLY VERIFIED`** |
| `KHR_materials_transmission` + `KHR_materials_ior` | **Parsed (`transmission`, `ior`)** | Active Snell ray-traced glass refraction + Fresnel in `PROD_RT_WGSL` (`DragonAttenuation`, `GlassHurricaneCandleHolder`) | **`VISUALLY VERIFIED`** |
| `KHR_materials_volume` (`thickness`, `attenuationColor`, `attenuationDistance`) | **Parsed into `PbrMaterialExtensions`** | Beer-Lambert tinting in RTX & `oit.rs` | **`RUNTIME INTEGRATED`** |
| `KHR_materials_sheen` / `KHR_materials_iridescence` / `KHR_materials_anisotropy` | **Parsed into `PbrMaterialExtensions`** | Math active in `material_brdf.wgsl` / `SCENE_WGSL`; per-material push-constant slot partial | **`PARTIAL`** |
| `KHR_texture_transform` (`offset`, `scale`, `rotation`) | **Parsed & baked into vertex UVs** | Active in Raster & RTX | **`ASSET VERIFIED`** |
| `TEXCOORD_1`, `TANGENT`, `JOINTS_0`/`WEIGHTS_0`, `morph_targets`, `animations` | **Parsed + `GltfImportDiagnostics`** | Skinning + tangents active; morph target GPU blend pending runtime bind | **`ASSET VERIFIED`** |
| `KHR_materials_specular`, `KHR_draco_mesh_compression`, `EXT_meshopt_compression` | **Explicitly flagged in `extensions_unsupported`** | Warning emitted in `GltfImportDiagnostics` | **`PARTIAL` / Unsupported** |
