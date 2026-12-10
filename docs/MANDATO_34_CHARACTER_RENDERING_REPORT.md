# MANDATO 34 — Character Rendering Report (WS19)

**Status**: Realistic & Stylized Character Rendering (Skin Subsurface Wrap/Terminator, Skeletal Import + Rest-Pose Fix, Anime Cel-Shading + Rim + Ink Edge): **`VISUALLY_VERIFIED`** · Dedicated Multi-Layer Cornea/Iris Refraction & Strand/Anisotropic Hair Cards: **`PARTIAL`**.

## 1. Real user rigged characters verified (`D:\materiale-per-engine`)

1. **`fsb_operator.glb`** (114,266 tris, 41 meshes, 27 skins, 165 joint refs, 1 animation, 34 1K–4K maps, `KHR_materials_transmission`):
   - **Bug fixed in Mandato 34 (`WS22`)**: previously rendered upside-down and tiny because static display applied only the armature parent transform. Per-joint `JointWorld * InverseBind` rest-pose baking now renders the operator upright at true 1.82 m scale holding his AK-47.
2. **`base_mesh.glb`** (79,060 tris, 27 meshes, 27 skins, 465 joint refs, 12 2K–4K maps):
   - **Bug fixed in Mandato 34 (`WS22`)**: FBX→glTF export had stripped joint node TRS to identity while leaving large IBM translations (`~120 cm`). Adding the degenerate-rig guard (`max_ibm_t > 1.0 && max_joint_t < 1e-3`) preserves her upright authored bind-space pose cleanly.
3. **Stylized / Anime Showcase** (`09_anime_and_stylized`):
   - `base_mesh.glb` + Khronos `Fox.glb` rendered with live `MaterialShadingModel::StylizedAnime` (quantized shadow bands, cool-slate shadow tint, Kajiya-Kay hair/gloss highlight, view-dependent silhouette ink edge) + `ToneMapperKind::Artistic`.

## 2. Live shaders & remaining gaps

- **Live in Raster**: Skin Subsurface Scattering (`shading_model == 3`, dermis wrap + warm blood terminator + back-scatter), Cloth Sheen (`shading_model == 8`, Charlie NDF wired in M34), Anisotropy (`shading_model == 7`, wired in M34), Stylized Anime (`shading_model == 4`).
- **Remaining gaps**: Dedicated eye cornea/iris parallax shader (`character_shading.rs` is CPU/math reference, not yet a separate WGSL pass) and morph-target GPU vertex buffer blending remain **`PARTIAL`**.
