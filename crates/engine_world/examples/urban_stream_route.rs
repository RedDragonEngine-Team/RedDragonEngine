//! Measures CPU tile preparation over a project's urban dataset. Pass the project
//! directory, then "inspect", "sync-uncached" or "background", and optionally the lap count.
use anyhow::{ensure, Context, Result};
use engine_world::urban_tile_importer::{CityStreamingManager, ImportedUrbanDistrict};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::{Duration, Instant};

fn triangles(district: &ImportedUrbanDistrict) -> usize {
    let layers = [
        &district.terrain_mesh,
        &district.roofs_mesh,
        &district.roads_mesh,
        &district.props_mesh,
        &district.fences_mesh,
        &district.arch_components_mesh,
    ];
    layers
        .into_iter()
        .chain(district.surface_meshes.iter())
        .chain(district.buildings_by_mat.iter().map(|(_, mesh)| mesh))
        .map(|mesh| mesh.indices.len() / 3)
        .sum()
}

fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let project = PathBuf::from(args.next().context("missing project directory")?);
    let mode = args
        .next()
        .context("missing mode: inspect, sync-uncached or background")?;
    let background = mode == "background";
    let laps = args
        .next()
        .map(|value| value.to_string_lossy().parse::<usize>())
        .transpose()?
        .unwrap_or(1);
    ensure!(
        (1..=100).contains(&laps),
        "lap count must be between 1 and 100"
    );
    ensure!(
        background || mode == "sync-uncached" || mode == "inspect",
        "unknown mode"
    );
    let config: Value = serde_json::from_slice(&std::fs::read(
        project.join("Content/Data/urban_lidar_config.json"),
    )?)?;
    let center = &config["center_xz"];
    let radius = config["radius_m"].as_f64().context("missing radius")? as f32;
    let mut index = CityStreamingManager::index_directory(
        project.join(
            config["tiles_dir"]
                .as_str()
                .context("missing tile directory")?,
        ),
        [
            center[0].as_f64().context("missing origin X")? as f32,
            center[1].as_f64().context("missing origin Z")? as f32,
        ],
        config["tile_size_m"]
            .as_f64()
            .context("missing tile size")? as f32,
        radius,
        config["max_buildings"]
            .as_u64()
            .context("missing building budget")? as usize,
    );
    ensure!(index.enabled, "empty tile index");
    index.surface_materials =
        engine_world::urban_surfaces::UrbanSurfaceMaterials::from_config(&config, &project);
    if mode == "inspect" {
        let district = index.stream_around([0.0, 0.0])?;
        let surfaces: Vec<_> = district.surface_meshes.iter().map(|mesh| {
            let grid = match mesh.name.as_str() {
                "urban_shop_signs" => Some([4,5]),
                "urban_entrances" => Some([4,2]),
                "urban_shop_windows" | "urban_shop_shutters" => Some([2,2]),
                _ => None,
            };
            let mut cells = std::collections::BTreeMap::new();
            let mut fronts = std::collections::BTreeMap::new();
            if let Some([columns,rows]) = grid {
                for quad in mesh.vertices.chunks_exact(4) {
                    let cell = (quad[0].uv[0] * columns as f32) as usize
                        + columns * (quad[0].uv[1] * rows as f32) as usize;
                    *cells.entry(cell).or_insert(0_u32) += 1;
                    let center = quad.iter().map(|v| glam::Vec3::from_array(v.position)).sum::<glam::Vec3>() / 4.0;
                    let d = center.x.hypot(center.z);
                    let entry = fronts.entry(cell).or_insert((f32::INFINITY, serde_json::Value::Null));
                    if d < entry.0 {
                        *entry = (d, json!({"center":center.to_array(),"normal":quad[0].normal}));
                    }
                }
            }
            json!({"cells": cells, "nearest_fronts":fronts,"mesh": mesh.name, "material": mesh.material_name,
                "triangles": mesh.triangle_count(),
                "center": mesh.aabb().center().to_array(), "first_face_normal": mesh.vertices.first().map(|v| v.normal),
                "first_uv": mesh.vertices.iter().take(4).map(|v| v.uv).collect::<Vec<_>>()})
        }).collect();
        println!(
            "{}",
            serde_json::to_string_pretty(
                &json!({ "buildings": district.building_count, "surfaces": surfaces, "architecture": {
                    "analyzed":district.arch_audit.buildings_analyzed, "components":district.arch_audit.components_analyzed,
                    "floating":district.arch_audit.floating_objects_detected, "duplicate":district.arch_audit.duplicate_components_detected,
                    "orphan":district.arch_audit.orphan_components_detected, "shared_walls":district.arch_audit.shared_walls_detected,
                    "manual_review":district.arch_audit.manual_review_required}})
            )?
        );
        return Ok(());
    }
    let mut active = index.clone();
    drop(active.stream_around([0.0, 0.0])?);
    let mut worker = if background {
        Some(active.start_worker()?)
    } else {
        None
    };
    let mut samples = Vec::new();
    let route = [
        [300.0, 0.0],
        [600.0, 0.0],
        [600.0, 300.0],
        [300.0, 300.0],
        [0.0, 0.0],
    ];
    for (sample, center) in route
        .into_iter()
        .cycle()
        .take(route.len() * laps)
        .enumerate()
    {
        let mut ticks = 0;
        let mut max_tick_ms = 0.0_f64;
        if !background {
            active = index.clone();
        }
        let start = Instant::now();
        let district = if let Some(worker) = worker.as_mut() {
            loop {
                let tick = Instant::now();
                let ready = worker.tick(&mut active, center, 0.016, 220.0_f32.min(radius * 0.5))?;
                max_tick_ms = max_tick_ms.max(tick.elapsed().as_secs_f64() * 1000.0);
                ticks += 1;
                if let Some(district) = ready {
                    break district;
                }
                ensure!(
                    start.elapsed() < Duration::from_secs(120),
                    "tile worker timeout"
                );
                std::thread::sleep(Duration::from_millis(1));
            }
        } else {
            let district = active.stream_around(center)?;
            max_tick_ms = start.elapsed().as_secs_f64() * 1000.0;
            ticks = 1;
            district
        };
        let ready_ms = start.elapsed().as_secs_f64() * 1000.0;
        ensure!(
            active.last_stream_local_xz == center,
            "incorrect committed center"
        );
        samples.push(json!({
            "lap": sample / route.len() + 1,
            "center_xz": center, "tiles": active.active_tiles_loaded, "triangles": triangles(&district),
            "buildings": district.building_count, "roads": district.road_count,
            "ready_ms": ready_ms, "max_tick_ms": max_tick_ms, "ticks": ticks
        }));
    }
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "mode": mode.to_string_lossy(), "indexed_tiles": index.indexed_tiles.len(), "laps": laps, "samples": samples
        }))?
    );
    Ok(())
}
