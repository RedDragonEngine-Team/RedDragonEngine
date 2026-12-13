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

/// Mandato 60 Addendum P0-01 / P0-05 / P0-06: Summary metrics from canonical procedural urban hydration.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct HydratedDistrictMetrics {
    pub indexed_tiles: usize,
    pub active_tiles: usize,
    pub buildings_loaded: usize,
    pub roads_loaded: usize,
    pub meshes_hydrated: usize,
    pub materials_loaded: usize,
    pub sidewalks_hydrated: bool,
}

/// Canonical single-source-of-truth procedural urban world hydrator shared by CLI World Packager and Standalone Runtime.
/// Loads `Saved/materials/*.mat.json`, registers all procedural urban/vehicle prop meshes, hydrates OSM GIS sidewalks,
/// and streams the initial `[0.0, 0.0]` urban district from `game.urban.json` or `Content/Data/urban_lidar_config.json`.
pub fn hydrate_procedural_urban_district(
    ctx: &EngineContext,
    project_dir: &std::path::Path,
) -> HydratedDistrictMetrics {
    let mut metrics = HydratedDistrictMetrics::default();

    // 1. Load Saved/materials/*.mat.json if present and not already loaded
    let saved_mats = project_dir.join("Saved/materials");
    if saved_mats.is_dir() {
        if let Ok(rd) = std::fs::read_dir(&saved_mats) {
            let mut lib = ctx.materials.write();
            for entry in rd.flatten() {
                let p = entry.path();
                if p.extension().is_some_and(|e| e == "json") {
                    if let Ok(raw) = std::fs::read_to_string(&p) {
                        if let Ok(mat) = serde_json::from_str::<engine_core::material::Material>(&raw) {
                            if lib.get(&mat.name).is_none() {
                                lib.insert(mat);
                                metrics.materials_loaded += 1;
                            }
                        }
                    }
                }
            }
        }
    }
    {
        let mut lib = ctx.materials.write();
        if lib.get("mat_vehicle_cockpit_pbr").is_none() {
            let mut cockpit_mat = engine_core::material::Material::preset(
                "mat_vehicle_cockpit_pbr",
                PhysicalSurfaceType::Plastic,
            );
            cockpit_mat.base_color = [1.0, 1.0, 1.0, 1.0];
            cockpit_mat.metallic = 0.16;
            cockpit_mat.roughness = 0.34;
            cockpit_mat.shading_model = engine_core::material::MaterialShadingModel::ClearCoat;
            lib.insert(cockpit_mat);
        }
        if lib.get("mat_urban_arch_vertex").is_none() {
            let mut arch_mat = engine_core::material::Material::preset(
                "mat_urban_arch_vertex",
                PhysicalSurfaceType::Rock,
            );
            arch_mat.base_color = [1.0, 1.0, 1.0, 1.0];
            arch_mat.roughness = 0.72;
            arch_mat.metallic = 0.08;
            lib.insert(arch_mat);
        }
    }

    // 2. Register standard procedural urban & vehicle prop meshes if absent
    {
        let mut reg = ctx.asset_registry.write();
        let mut add_if_missing = |key: &str, md: MeshData| {
            if !reg.contains_mesh(key) {
                reg.register_mesh(key.to_string(), md, false);
                metrics.meshes_hydrated += 1;
            }
        };
        add_if_missing(
            "sky_dome",
            crate::urban_tile_importer::build_sky_dome_mesh(560.0),
        );
        add_if_missing(
            "mesh_city_car",
            crate::urban_tile_importer::build_city_car_mesh(),
        );
        add_if_missing(
            "SM_DemoCar_HighPoly",
            crate::urban_tile_importer::build_city_car_mesh(),
        );
        add_if_missing(
            "mesh_city_car_wheel",
            crate::urban_tile_importer::build_city_car_wheel_mesh(),
        );
        add_if_missing(
            "mesh_city_scooter",
            crate::urban_tile_importer::build_scooter_mesh(),
        );
        add_if_missing(
            "mesh_city_scooter_wheel",
            crate::urban_tile_importer::build_city_scooter_wheel_mesh(),
        );
        add_if_missing(
            "mesh_sicilian_palm",
            crate::urban_tile_importer::build_palm_tree_mesh(),
        );
        add_if_missing(
            "mesh_urban_bench",
            crate::urban_tile_importer::build_urban_bench_mesh(),
        );
        add_if_missing("mesh_bus_stop", crate::gis_fusion::build_bus_stop_mesh());
        add_if_missing(
            "mesh_racing_cockpit",
            crate::urban_tile_importer::build_city_car_cockpit_fallback_mesh(),
        );
        add_if_missing(
            "mesh_racing_steering_wheel",
            crate::urban_tile_importer::build_city_car_steering_wheel_fallback_mesh(),
        );
    }

    // 3. Hydrate OSM GIS sidewalks if `Content/Data/gis_fusion_config.json` exists
    let gis_cfg_path = project_dir.join("Content/Data/gis_fusion_config.json");
    if let Ok(gis_txt) = std::fs::read_to_string(&gis_cfg_path) {
        if let Ok(gcfg) = serde_json::from_str::<serde_json::Value>(&gis_txt) {
            let lat = gcfg["origin_wgs84"][0].as_f64().unwrap_or(0.0);
            let lon = gcfg["origin_wgs84"][1].as_f64().unwrap_or(0.0);
            let elev = gcfg["origin_elevation_m"].as_f64().unwrap_or(0.0);
            let rad = gcfg["radius_m"].as_f64().unwrap_or(280.0) as f32;
            let mut gws = crate::gis_fusion::GisFusionWorkspace::new(
                crate::gis_fusion::GeoOriginMetric::new(lat, lon, elev),
                rad,
            );
            if let Some(rel) = gcfg["osm_source"]["file"].as_str() {
                if let Ok(osm_txt) = std::fs::read_to_string(project_dir.join(rel)) {
                    let meta = crate::gis_fusion::GisSourceMetadata {
                        source_id: "osm_live".into(),
                        name: "OSM".into(),
                        url: String::new(),
                        license: "ODbL 1.0".into(),
                        share_alike_database: true,
                        publication_date: "2026".into(),
                        survey_date: "2026".into(),
                        crs: "EPSG:4326".into(),
                        status: "imported".into(),
                        features_imported: 0,
                    };
                    let _ = gws.ingest_osm_json(&osm_txt, meta);
                }
            }
            let art = gws.build_urban_artifacts("ProjectGIS", 0, 0.0);
            if !ctx.contains_mesh(&art.sidewalks_mesh.name) {
                ctx.insert_mesh(art.sidewalks_mesh.name.clone(), art.sidewalks_mesh);
                metrics.meshes_hydrated += 1;
                metrics.sidewalks_hydrated = true;
            }
        }
    }

    // 4. Hydrate multi-tile urban district (`game.urban.json` or `Content/Data/urban_lidar_config.json`)
    let urban_cfg_path = if project_dir.join("game.urban.json").is_file() {
        project_dir.join("game.urban.json")
    } else {
        project_dir.join("Content/Data/urban_lidar_config.json")
    };
    if let Ok(cfg_txt) = std::fs::read_to_string(&urban_cfg_path) {
        if let Ok(cfg) = serde_json::from_str::<serde_json::Value>(&cfg_txt) {
            if let Some(mut streamer) =
                crate::urban_tile_importer::CityStreamingManager::from_config(&cfg, project_dir)
            {
                metrics.indexed_tiles = streamer.indexed_tiles.len();
                if streamer.enabled {
                    if let Ok(district) = streamer.stream_around([0.0, 0.0]) {
                        metrics.active_tiles = streamer.active_tiles_loaded;
                        metrics.buildings_loaded = district.building_count;
                        metrics.roads_loaded = district.road_count;
                        let has_arch = !district.arch_components_mesh.vertices.is_empty();
                        let arch_name = district.arch_components_mesh.name.clone();
                        let installed = install_district(ctx, district);
                        metrics.meshes_hydrated += installed.len();
                        if has_arch {
                            let mut w = ctx.world.write();
                            let exists = w
                                .entities
                                .values()
                                .any(|e| e.mesh.as_deref() == Some(arch_name.as_str()));
                            if !exists {
                                w.spawn(
                                    Entity::new("Architettura_Urbana_Dettagli")
                                        .with_mesh(arch_name, "mat_urban_arch_vertex")
                                        .with_tag("CityLayer"),
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    metrics
}
