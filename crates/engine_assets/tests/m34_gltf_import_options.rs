//! Mandato 34 WS22: glTF import option tests on a synthetic, self-contained glTF (data-URI buffer).

use engine_assets::{import_gltf_with_options, import_gltf_with_texture_dir, GltfImportOptions};
use glam::{Mat4, Vec3};

fn b64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

/// One triangle mesh referenced by 3 nodes (2 rigid translations, 1 mirrored) + a skinned copy whose
/// single joint is in bind pose under an armature rotated 180 degrees about X (upside-down rig).
fn write_test_gltf(dir: &std::path::Path) -> std::path::PathBuf {
    let mut bin: Vec<u8> = Vec::new();
    for p in [[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
        for c in p {
            bin.extend_from_slice(&c.to_le_bytes());
        }
    }
    for i in [0u16, 1, 2, 0] {
        bin.extend_from_slice(&i.to_le_bytes()); // 3 indices + pad
    }
    // joints (u16 x4) for 3 verts
    for _ in 0..3 {
        for j in [0u16, 0, 0, 0] {
            bin.extend_from_slice(&j.to_le_bytes());
        }
    }
    // weights (f32 x4)
    for _ in 0..3 {
        for w in [1.0f32, 0.0, 0.0, 0.0] {
            bin.extend_from_slice(&w.to_le_bytes());
        }
    }
    // Inverse bind of the joint: the joint's world is Rx(180) (from the armature), so IBM = inverse.
    let rx = Mat4::from_rotation_x(std::f32::consts::PI);
    for v in rx.inverse().to_cols_array() {
        bin.extend_from_slice(&v.to_le_bytes());
    }
    let json = format!(
        r#"{{
  "asset": {{"version": "2.0"}},
  "scene": 0,
  "scenes": [{{"nodes": [0, 1, 2, 3, 4]}}],
  "nodes": [
    {{"mesh": 0, "translation": [5, 0, 0]}},
    {{"mesh": 0, "translation": [-5, 0, 0]}},
    {{"mesh": 0, "scale": [-1, 1, 1]}},
    {{"rotation": [1, 0, 0, 0], "children": [5]}},
    {{"mesh": 1, "skin": 0}},
    {{"name": "root_joint"}}
  ],
  "skins": [{{"joints": [5], "inverseBindMatrices": 4}}],
  "meshes": [
    {{"primitives": [{{"attributes": {{"POSITION": 0}}, "indices": 1}}]}},
    {{"primitives": [{{"attributes": {{"POSITION": 0, "JOINTS_0": 2, "WEIGHTS_0": 3}}, "indices": 1}}]}}
  ],
  "buffers": [{{"byteLength": {len}, "uri": "data:application/octet-stream;base64,{data}"}}],
  "bufferViews": [
    {{"buffer": 0, "byteOffset": 0, "byteLength": 36}},
    {{"buffer": 0, "byteOffset": 36, "byteLength": 6}},
    {{"buffer": 0, "byteOffset": 44, "byteLength": 24}},
    {{"buffer": 0, "byteOffset": 68, "byteLength": 48}},
    {{"buffer": 0, "byteOffset": 116, "byteLength": 64}}
  ],
  "accessors": [
    {{"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3", "min": [0,0,0], "max": [1,1,0]}},
    {{"bufferView": 1, "componentType": 5123, "count": 3, "type": "SCALAR"}},
    {{"bufferView": 2, "componentType": 5123, "count": 3, "type": "VEC4"}},
    {{"bufferView": 3, "componentType": 5126, "count": 3, "type": "VEC4"}},
    {{"bufferView": 4, "componentType": 5126, "count": 1, "type": "MAT4"}}
  ]
}}"#,
        len = bin.len(),
        data = b64(&bin)
    );
    let path = dir.join("m34_instancing_test.gltf");
    std::fs::write(&path, json).unwrap();
    path
}

#[test]
fn preserve_instancing_shares_rigid_nodes_and_bakes_mirrored_ones() {
    let dir = std::env::temp_dir().join("rde_m34_gltf_opts");
    std::fs::create_dir_all(&dir).unwrap();
    let path = write_test_gltf(&dir);

    let legacy = import_gltf_with_texture_dir(&path, &dir).unwrap();
    // Legacy path: one baked copy per node (3 static) + skinned mesh.
    assert_eq!(legacy.meshes.len(), 4);
    assert!(legacy.node_instances.is_empty());

    let opts = GltfImportOptions { bake_skinned_rest_pose: true, preserve_instancing: true };
    let b = import_gltf_with_options(&path, &dir, opts).unwrap();
    let diag = b.gltf_diagnostics.clone().unwrap();
    // Shared mesh-space copy + baked mirrored copy + skinned mesh.
    assert_eq!(b.meshes.len(), 3, "meshes: {:?}", b.meshes.iter().map(|m| &m.name).collect::<Vec<_>>());
    assert_eq!(b.node_instances.len(), 2);
    assert_eq!(diag.preserved_node_instances, 2);
    assert_eq!(diag.unique_triangles, 3);
    assert_eq!(diag.instanced_triangles, 4);
    let xs: Vec<f32> = b
        .node_instances
        .iter()
        .map(|i| Mat4::from_cols_array_2d(&i.world_matrix).w_axis.x)
        .collect();
    assert!(xs.contains(&5.0) && xs.contains(&-5.0));
    // The shared copy is untransformed (mesh space).
    let shared = &b.meshes.iter().find(|m| b.node_instances[0].mesh_names.contains(&m.name)).unwrap();
    assert_eq!(shared.vertices[1].position, [1.0, 0.0, 0.0]);
    // The mirrored node was baked with flipped winding.
    let mirrored = b.meshes.iter().find(|m| m.name.contains("_n")).expect("baked mirrored copy");
    assert_eq!(mirrored.vertices[1].position, [-1.0, 0.0, 0.0]);
    assert_eq!(&mirrored.indices[..3], &[0, 2, 1]);
}

#[test]
fn skinned_rest_pose_applies_bind_consistent_armature_transform() {
    let dir = std::env::temp_dir().join("rde_m34_gltf_opts_skin");
    std::fs::create_dir_all(&dir).unwrap();
    let path = write_test_gltf(&dir);
    let opts = GltfImportOptions { bake_skinned_rest_pose: true, preserve_instancing: false };
    let b = import_gltf_with_options(&path, &dir, opts).unwrap();
    let skinned = b.meshes.iter().find(|m| m.name.starts_with("gltf_mesh_1")).expect("skinned mesh");
    // JointWorld(Rx180) * IBM(Rx180^-1) = identity -> bind-space vertices are already world-space.
    let v1 = Vec3::from_array(skinned.vertices[1].position);
    let v2 = Vec3::from_array(skinned.vertices[2].position);
    assert!((v1 - Vec3::X).length() < 1e-5, "{v1:?}");
    assert!((v2 - Vec3::Y).length() < 1e-5, "{v2:?}");
    assert!(skinned.skin_weights.is_empty(), "weights must be dropped after baking");
    assert_eq!(b.gltf_diagnostics.unwrap().skinned_rest_pose_baked, 1);
}

#[test]
fn khr_materials_unlit_and_non_identity_skin_tangent_transform() {
    let dir = std::env::temp_dir().join("rde_m34_gltf_opts_unlit_skin");
    std::fs::create_dir_all(&dir).unwrap();
    let mut bin: Vec<u8> = Vec::new();
    for p in [[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
        for c in p {
            bin.extend_from_slice(&c.to_le_bytes());
        }
    }
    for t in [[1.0f32, 0.0, 0.0, 1.0]; 3] {
        for c in t {
            bin.extend_from_slice(&c.to_le_bytes());
        }
    }
    for i in [0u16, 1, 2, 0] {
        bin.extend_from_slice(&i.to_le_bytes());
    }
    for _ in 0..3 {
        for j in [0u16, 0, 0, 0] {
            bin.extend_from_slice(&j.to_le_bytes());
        }
    }
    for _ in 0..3 {
        for w in [1.0f32, 0.0, 0.0, 0.0] {
            bin.extend_from_slice(&w.to_le_bytes());
        }
    }
    // IBM = Identity, JointWorld = Rz(90 deg) + translate(0, 2, 0) -> non-identity skin matrix!
    for v in Mat4::IDENTITY.to_cols_array() {
        bin.extend_from_slice(&v.to_le_bytes());
    }
    let s = std::f32::consts::FRAC_1_SQRT_2;
    let json = format!(
        r#"{{
  "asset": {{"version": "2.0"}},
  "extensionsUsed": ["KHR_materials_unlit"],
  "materials": [{{
    "name": "SurfaceEmissiveSign",
    "pbrMetallicRoughness": {{"baseColorFactor": [1, 1, 1, 1]}},
    "extensions": {{"KHR_materials_unlit": {{}}}}
  }}],
  "scene": 0,
  "scenes": [{{"nodes": [0, 1]}}],
  "nodes": [
    {{"mesh": 0, "skin": 0}},
    {{"name": "joint0", "translation": [0, 2, 0], "rotation": [0, 0, {s}, {s}]}}
  ],
  "skins": [{{"joints": [1], "inverseBindMatrices": 5}}],
  "meshes": [{{
    "primitives": [{{
      "attributes": {{"POSITION": 0, "TANGENT": 1, "JOINTS_0": 3, "WEIGHTS_0": 4}},
      "indices": 2,
      "material": 0
    }}]
  }}],
  "buffers": [{{"byteLength": {len}, "uri": "data:application/octet-stream;base64,{data}"}}],
  "bufferViews": [
    {{"buffer": 0, "byteOffset": 0, "byteLength": 36}},
    {{"buffer": 0, "byteOffset": 36, "byteLength": 48}},
    {{"buffer": 0, "byteOffset": 84, "byteLength": 6}},
    {{"buffer": 0, "byteOffset": 92, "byteLength": 24}},
    {{"buffer": 0, "byteOffset": 116, "byteLength": 48}},
    {{"buffer": 0, "byteOffset": 164, "byteLength": 64}}
  ],
  "accessors": [
    {{"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3", "min": [0,0,0], "max": [1,1,0]}},
    {{"bufferView": 1, "componentType": 5126, "count": 3, "type": "VEC4"}},
    {{"bufferView": 2, "componentType": 5123, "count": 3, "type": "SCALAR"}},
    {{"bufferView": 3, "componentType": 5123, "count": 3, "type": "VEC4"}},
    {{"bufferView": 4, "componentType": 5126, "count": 3, "type": "VEC4"}},
    {{"bufferView": 5, "componentType": 5126, "count": 1, "type": "MAT4"}}
  ]
}}"#,
        s = s,
        len = bin.len(),
        data = b64(&bin)
    );
    let path = dir.join("m34_unlit_skin.gltf");
    std::fs::write(&path, json).unwrap();
    let opts = GltfImportOptions { bake_skinned_rest_pose: true, preserve_instancing: false };
    let b = import_gltf_with_options(&path, &dir, opts).unwrap();
    assert_eq!(b.materials[0].shading_model, engine_core::material::MaterialShadingModel::Unlit);
    let m = &b.meshes[0];
    // Vertex 1 (1,0,0) rotated +90 deg around Z -> (0,1,0), then translated (0,2,0) -> (0,3,0)
    let v1 = Vec3::from_array(m.vertices[1].position);
    assert!((v1 - Vec3::new(0.0, 3.0, 0.0)).length() < 1e-4, "v1={v1:?}");
    // Explicit tangent (1,0,0,1) must also be rotated +90 deg around Z -> (0,1,0,1)
    let t1 = Vec3::new(m.tangents[1][0], m.tangents[1][1], m.tangents[1][2]);
    assert!((t1 - Vec3::Y).length() < 1e-4, "t1={t1:?}");
}
