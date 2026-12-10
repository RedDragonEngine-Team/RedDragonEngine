//! Measures CPU tile preparation over a project's urban dataset. Pass the project
//! directory, then either "sync-uncached" or "background".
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
        .chain(district.buildings_by_mat.iter().map(|(_, mesh)| mesh))
        .map(|mesh| mesh.indices.len() / 3)
        .sum()
}

fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let project = PathBuf::from(args.next().context("missing project directory")?);
    let mode = args
        .next()
        .context("missing mode: sync-uncached or background")?;
    let background = mode == "background";
    ensure!(background || mode == "sync-uncached", "unknown mode");
    let config: Value = serde_json::from_slice(&std::fs::read(
        project.join("Content/Data/urban_lidar_config.json"),
    )?)?;
    let center = &config["center_xz"];
    let radius = config["radius_m"].as_f64().context("missing radius")? as f32;
    let index = CityStreamingManager::index_directory(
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
    let mut active = index.clone();
    drop(active.stream_around([0.0, 0.0])?);
    let mut worker = if background {
        Some(active.start_worker()?)
    } else {
        None
    };
    let mut samples = Vec::new();
    for center in [
        [300.0, 0.0],
        [600.0, 0.0],
        [600.0, 300.0],
        [300.0, 300.0],
        [0.0, 0.0],
    ] {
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
            "center_xz": center, "tiles": active.active_tiles_loaded, "triangles": triangles(&district),
            "buildings": district.building_count, "roads": district.road_count,
            "ready_ms": ready_ms, "max_tick_ms": max_tick_ms, "ticks": ticks
        }));
    }
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "mode": mode.to_string_lossy(), "indexed_tiles": index.indexed_tiles.len(), "samples": samples
        }))?
    );
    Ok(())
}
