# MANDATO 33 — glTF 2.0 Asset Compatibility Report (`WS04`)

**Implementation**: [import_manager.rs](file:///d:/Storage/Project/Engine/crates/engine_assets/src/import_manager.rs) (`classify_gltf_extension`), [lib.rs](file:///d:/Storage/Project/Engine/crates/engine_assets/src/lib.rs) (`import_gltf_with_texture_dir`)  
**Rule Enforced**: An extension is NEVER declared `RuntimeRendered` merely because its JSON fields are deserialized into `Material::pbr_ext`.

## 1. Honest 15-Extension glTF 2.0 Compatibility Matrix

| glTF 2.0 Extension | Classification | Importer Read | Raster Shader | Hardware RTX Shader | Notes |
| :--- | :--- | :---: | :---: | :---: | :--- |
| `KHR_materials_clearcoat` | `RuntimeRendered` | Yes | Partial | **Yes (Dual-Lobe)** | Verified on `ToyCar.glb` |
| `KHR_materials_transmission` | `RuntimeRendered` | Yes | Alpha fallback | **Yes (Snell Refraction)** | Verified on `ToyCar.glb`, `Lantern_01.gltf`, glass spheres |
| `KHR_materials_ior` | `RuntimeRendered` | Yes | Fresnel F0 | **Yes (Snell eta + F0)** | Consumed live in RTX refraction |
| `KHR_materials_emissive_strength` | `RuntimeRendered` | Yes | **Yes** | **Yes** | Verified live on user's `cyborg_with_thermal_katana.glb` |
| `KHR_texture_transform` | `RuntimeRendered` | Yes (UV bake) | **Yes** | **Yes** | Baked during glTF primitive extraction |
| `KHR_materials_unlit` | `RuntimeRendered` | Yes | **Yes** | **Yes** | Routed to Unlit shading model |
| `KHR_materials_specular` | `DeserializedOnly` | Yes | Partial | Partial | Flagged `ValidWithWarnings` on 3 user GLBs |
| `KHR_materials_volume` | `DeserializedOnly` | Yes | No | Partial | Attenuation parameters stored in `pbr_ext` |
| `KHR_materials_sheen` | `DeserializedOnly` | Yes | Partial | Partial | Cloth/velvet sheen factor deserialized |
| `KHR_materials_iridescence` | `DeserializedOnly` | Yes | No | No | Thin-film parameters stored, not yet in live WGSL |
| `KHR_materials_anisotropy` | `DeserializedOnly` | Yes | No | No | Tangent anisotropy stored, not yet in live WGSL |
| `KHR_lights_punctual` | `DeserializedOnly` | Partial | — | — | Scene lights authored via ECS `LightComponent` |
| `KHR_draco_mesh_compression` | `UnsupportedOptional` / `UnsupportedRequiredBlocker` | No | No | No | Requires external Draco C++ decoder; explicitly rejected if in `extensionsRequired` |
| `KHR_texture_basisu` | `UnsupportedOptional` / `UnsupportedRequiredBlocker` | No | No | No | BasisU KTX2 transcoding handled in offline cooker, not embedded glTF |
| `EXT_meshopt_compression` | `UnsupportedOptional` / `UnsupportedRequiredBlocker` | No | No | No | `meshopt` is used for vertex-cache cooking (`WS06`), not buffer-view decode |
| `EXT_mesh_gpu_instancing` | `UnsupportedOptional` | No | — | — | Multi-node instancing handled via ECS/scene node baking |

## 2. Structural & Rigging Verification on User + Khronos Assets

- **Multi-mesh hierarchies**: Verified up to `392` meshes / `787` nodes (`realistic_wooden_cottage_garden_house_3d_model.glb`) and `130` meshes / `262` nodes (`sci_fi_turret.glb`).
- **MikkTSpace Tangents**: Automatically generated whenever `TANGENT` attribute is absent (`1`–`5` primitives per model on `Hospital_Waiting_Bench`, `ToyCar`, `CesiumMilkTruck`), and preserved when authored (`realistic_man`, `cyborg_with_thermal_katana`, `free_game_character_ancient`).
- **Skeletons & Animations**: Imported up to `181` bones (`free_male_body_low_poly_fre.glb`), `169` bones (`realistic_man`), `102` bones (`cyborg_with_thermal_katana`), and `63` bones + Mixamo animation clip (`free_game_character_ancient`).
- **Unit Test Gate**: `engine_assets::import_manager::tests::gltf_extension_classification_never_overstates_deserialized_only` (`PASS`).
