use anyhow::{ensure, Context, Result};
use engine_assets::{import_gltf_with_options, GltfImportOptions};
use engine_core::dragon_geometry::{ClusterHierarchy, GeometrySettings};
use engine_core::world::{Entity, World};
use glam::{Mat4, Vec3, Vec4};
use serde_json::json;
use std::collections::BTreeMap;
use std::path::Path;
use std::time::Instant;

pub fn cook(source: &Path, output: &Path, leaf_triangles: u32) -> Result<()> {
    let settings = GeometrySettings { leaf_triangles };
    ensure!(
        settings.is_supported(),
        "Use 32, 64 or 128 triangles per leaf"
    );
    let source = source.canonicalize().context("Resolve glTF source")?;
    let parent = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let output = parent.canonicalize()?.join(
        output
            .file_name()
            .context("Missing output directory name")?,
    );
    ensure!(
        !output.starts_with(source.parent().unwrap()),
        "Place output outside the source directory"
    );
    std::fs::create_dir(&output).context("Create a new export directory")?;
    let started = Instant::now();
    let imported = import_gltf_with_options(
        &source,
        &output.join("textures"),
        GltfImportOptions {
            preserve_instancing: true,
            ..Default::default()
        },
    )?;
    let import_ms = started.elapsed().as_secs_f64() * 1000.0;
    let mut meshes = BTreeMap::new();
    let mut world = World::default();
    let mut report = Vec::new();
    let mut source_triangles = 0usize;
    let mut instanced_triangles = 0usize;
    let mut bounds = engine_core::mesh::Aabb::empty();
    for mut mesh in imported.meshes {
        if mesh.vertices.is_empty() || mesh.indices.is_empty() {
            continue;
        }
        let count = mesh.indices.len() / 3;
        source_triangles += count;
        let material = imported
            .materials
            .iter()
            .find(|m| m.name == mesh.material_name);
        let reason = engine_assets::dragon_geometry::fallback_reason(&mesh, material, settings);
        let build = Instant::now();
        if reason.is_none() {
            engine_assets::dragon_geometry::order_triangles(&mut mesh)?;
            let hierarchy = ClusterHierarchy::build(settings, &mesh.vertices, &mesh.indices)
                .context("Invalid index stream or position in static primitive")?;
            let whole = hierarchy.select(&[Vec4::W; 6], Mat4::IDENTITY, |_, _| {});
            ensure!(
                whole.submitted_triangles == count as u64,
                "Incomplete hierarchy coverage"
            );
            let mid = mesh.aabb().center().x;
            let half = hierarchy.select(
                &[Vec4::new(1.0, 0.0, 0.0, -mid); 6],
                Mat4::IDENTITY,
                |_, _| {},
            );
            mesh.dragon_geometry = Some(settings);
            report.push(json!({
                "mesh": mesh.name, "triangles": count, "vertices": mesh.vertices.len(),
                "nodes": hierarchy.nodes.len(), "leaves": hierarchy.nodes.iter().enumerate()
                    .filter(|(i, node)| node.subtree_end as usize == i + 1).count(),
                "pages": mesh.indices.len().div_ceil(engine_assets::cooked::DRAGON_PAGE_INDICES),
                "build_ms": build.elapsed().as_secs_f64() * 1000.0,
                "half_space_submitted": half.submitted_triangles, "half_space_nodes": half.visited_nodes,
            }));
        } else {
            report.push(json!({"mesh": mesh.name, "triangles": count, "fallback": reason}));
        }
        let mut transforms = imported
            .node_instances
            .iter()
            .filter(|node| node.mesh_names.contains(&mesh.name))
            .map(|node| Mat4::from_cols_array_2d(&node.world_matrix))
            .peekable();
        let baked = transforms.peek().is_none();
        for (instance, matrix) in transforms
            .chain(baked.then_some(Mat4::IDENTITY))
            .enumerate()
        {
            let (scale, rotation, position) = matrix.to_scale_rotation_translation();
            let mut entity = Entity::new(format!("{} #{instance}", mesh.name))
                .with_mesh(&mesh.name, &mesh.material_name);
            entity.transform.scale = scale;
            entity.transform.rotation = rotation;
            entity.transform.position = position;
            world.spawn(entity);
            instanced_triangles += count;
            let box_ = mesh.aabb();
            let min = box_.min;
            let max = box_.max;
            for x in [min.x, max.x] {
                for y in [min.y, max.y] {
                    for z in [min.z, max.z] {
                        bounds.expand(matrix.transform_point3(Vec3::new(x, y, z)));
                    }
                }
            }
        }
        meshes.insert(mesh.name.clone(), mesh);
    }
    ensure!(!meshes.is_empty(), "No drawable primitives were imported");
    let cooking = Instant::now();
    engine_assets::cooked::write_packaged_meshes(&output, &meshes)?;
    let cook_ms = cooking.elapsed().as_secs_f64() * 1000.0;
    let mesh_dir = output.join("Content/Cooked/Meshes");
    let mut cooked_bytes = 0u64;
    let mut verified_page_files = 0;
    for entry in std::fs::read_dir(&mesh_dir)? {
        let path = entry?.path();
        if path.extension().is_some_and(|ext| ext == "emesh") {
            cooked_bytes += path.metadata()?.len();
        }
    }
    let manifest: serde_json::Value =
        serde_json::from_slice(&std::fs::read(mesh_dir.join("manifest.json"))?)?;
    let page_check_started = Instant::now();
    for (name, mesh) in meshes
        .iter()
        .filter(|(_, mesh)| mesh.dragon_geometry.is_some())
    {
        let digest = manifest["meshes"][name]
            .as_str()
            .context("Missing cooked mesh digest")?;
        let mut file = std::fs::File::open(mesh_dir.join(format!("{digest}.emesh")))?;
        let page_size = engine_assets::cooked::DRAGON_PAGE_INDICES;
        let last = (mesh.indices.len() - 1) / page_size;
        let decoded = engine_assets::cooked::read_dragon_index_page(&mut file, last)?;
        ensure!(
            decoded == mesh.indices[last * page_size..],
            "Random-access index page mismatch"
        );
        verified_page_files += 1;
    }
    let page_check_ms = page_check_started.elapsed().as_secs_f64() * 1000.0;
    world.save_to_file(&output.join("game.scene.json"))?;
    std::fs::write(
        output.join("game.materials.json"),
        serde_json::to_vec(&imported.materials)?,
    )?;
    let target = bounds.center();
    let position = target + bounds.extents().length().max(0.1) * Vec3::new(0.40, 0.25, 0.60);
    std::fs::write(
        output.join("capture-view.json"),
        serde_json::to_vec_pretty(&json!({
            "position": position, "target": target, "fov": 55.0
        }))?,
    )?;
    let stats = json!({
        "leaf_triangles": leaf_triangles, "source_triangles_after_import": source_triangles,
        "instanced_triangles": instanced_triangles, "import_ms": import_ms, "cook_ms": cook_ms,
        "raw_vertex_index_bytes": meshes.values().map(|mesh| mesh.vertices.len() * std::mem::size_of::<engine_core::mesh::Vertex>() + mesh.indices.len() * 4).sum::<usize>(),
        "verified_page_files": verified_page_files, "page_check_ms": page_check_ms,
        "cooked_mesh_bytes": cooked_bytes, "primitives": report, "import_warnings": imported.warnings,
    });
    std::fs::write(
        output.join("cooking.json"),
        serde_json::to_vec_pretty(&stats)?,
    )?;
    println!("Cooked {source_triangles} unique imported triangles, {instanced_triangles} instanced, {cooked_bytes} bytes in {}", output.display());
    Ok(())
}
