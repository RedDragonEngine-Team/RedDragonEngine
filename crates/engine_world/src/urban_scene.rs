//! Commit one prepared urban district to the scene and identify replaced collider and GPU meshes.
use crate::urban_tile_importer::ImportedUrbanDistrict;
use engine_core::{material::PhysicalSurfaceType, mesh::MeshData, world::Entity, EngineContext};

pub fn register_streamed_surfaces(ctx: &engine_core::EngineContext, surfaces: Vec<MeshData>) {
    for mesh in surfaces {
        let name = mesh.name.clone();
        let material = mesh.material_name.clone();
        ctx.insert_mesh(name.clone(), mesh);
        let mut world = ctx.world.write();
        if !world
            .entities
            .values()
            .any(|e| e.mesh.as_deref() == Some(&name))
        {
            let visual_only = matches!(
                name.as_str(),
                "urban_shop_signs"
                    | "urban_shop_windows"
                    | "urban_shop_shutters"
                    | "urban_entrances"
            );
            let mut entity = Entity::new(name.clone())
                .with_mesh(name, material)
                .with_tag("CityLayer");
            if visual_only {
                entity = entity.with_tag("NoCollision");
            }
            world.spawn(entity);
        }
    }
}

pub fn register_urban_detail_mesh(
    ctx: &engine_core::EngineContext,
    mesh: MeshData,
    entity_name: &str,
) {
    let mesh_name = mesh.name.clone();
    let visible = !mesh.vertices.is_empty() && !mesh.indices.is_empty();
    ctx.insert_mesh(mesh_name.clone(), mesh);
    if !visible {
        return;
    }
    let mut material =
        engine_core::material::Material::preset("mat_urban_city_vertex", PhysicalSurfaceType::Rock);
    material.base_color = [1.0; 4];
    material.roughness = 0.82;
    ctx.materials.write().insert(material);
    let mut world = ctx.world.write();
    if world.find_by_name(entity_name).is_none() {
        world.spawn(
            Entity::new(entity_name)
                .with_mesh(mesh_name, "mat_urban_city_vertex")
                .with_tag("CityLayer"),
        );
    }
}

pub fn install_district(ctx: &EngineContext, district: ImportedUrbanDistrict) -> Vec<String> {
    let mut names = vec![
        district.props_mesh.name.clone(),
        district.fences_mesh.name.clone(),
    ];
    names.extend(district.surface_meshes.iter().map(|mesh| mesh.name.clone()));
    register_streamed_surfaces(ctx, district.surface_meshes);
    register_urban_detail_mesh(ctx, district.props_mesh, "Urban_Tile_Props");
    register_urban_detail_mesh(ctx, district.fences_mesh, "Urban_Tile_Fences");
    let mut assets = ctx.asset_registry.write();
    for mesh in [
        district.terrain_mesh,
        district.roofs_mesh,
        district.roads_mesh,
        district.arch_components_mesh,
    ]
    .into_iter()
    .chain(district.buildings_by_mat.into_iter().map(|(_, mesh)| mesh))
    {
        names.push(mesh.name.clone());
        assets.register_mesh(mesh.name.clone(), mesh, false);
    }
    names
}
