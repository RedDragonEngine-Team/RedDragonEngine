//! Live Raster SSR confidence: geometric motion and material eligibility.

use super::ShowcaseApp;
use anyhow::{ensure, Context, Result};
use engine_core::camera::Camera;
use engine_core::material::{Material, PhysicalSurfaceType};
use engine_core::world::{Entity, World};
use engine_render::view_mode::{RasterAa, ViewportMode};
use glam::Vec3;
use serde_json::json;

pub(super) fn run(app: &mut ShowcaseApp, tag: &str) -> Result<()> {
    let output = crate::mandato36::unique_output_dir(tag)?;
    let mut reflector = Material::preset("ssr_floor", PhysicalSurfaceType::Metal);
    reflector.roughness = 0.045;
    let mut target = Material::preset("ssr_target", PhysicalSurfaceType::Custom);
    target.roughness = 1.0;
    {
        let mut materials = app.ctx.materials.write();
        materials.insert(reflector);
        materials.insert(target);
    }
    let camera = Camera {
        position: Vec3::new(0.0, 2.4, 5.0),
        target: Vec3::new(0.0, 0.5, 0.0),
        fov_degrees: 50.0,
        ..Default::default()
    };
    let mut world = World::new("SSR confidence");
    let mut floor = Entity::new("Reflector").with_mesh("cube", "ssr_floor");
    floor.transform.position.y = -0.12;
    floor.transform.scale = Vec3::new(9.0, 0.24, 9.0);
    world.spawn(floor);
    let mut block = Entity::new("Reflection target").with_mesh("cube", "ssr_target");
    block.transform.position = Vec3::new(0.0, 0.9, -1.0);
    block.transform.scale = Vec3::new(1.4, 1.8, 0.9);
    let block_id = world.spawn(block);
    *app.ctx.world.write() = world;
    let renderer = app
        .renderer
        .as_mut()
        .context("Vulkan renderer unavailable")?;
    renderer.settings.raster_aa = RasterAa::Native;
    renderer.settings.show_editor_floor_grid = false;
    renderer.settings.raster_target_fps = 0;
    // Freeze indirect illumination for the beauty round-trip comparison:
    // the Raster probe cache is otherwise still warming up in this fixture.
    renderer.settings.gi_enabled = false;
    renderer.settings.gi_intensity = 0.0;
    let mut samples = Vec::new();
    for (case, mode, roughness, x) in [
        ("beauty-before", ViewportMode::Lit, 0.045, 0.0),
        ("smooth", ViewportMode::SsrConfidence, 0.045, 0.0),
        ("target-moved", ViewportMode::SsrConfidence, 0.045, 1.6),
        ("rough", ViewportMode::SsrConfidence, 0.9, 0.0),
        ("beauty-after", ViewportMode::Lit, 0.045, 0.0),
    ] {
        app.ctx
            .materials
            .write()
            .get_mut("ssr_floor")
            .context("Missing reflector")?
            .roughness = roughness;
        app.ctx
            .world
            .write()
            .get_mut(block_id)
            .context("Missing target")?
            .transform
            .position
            .x = x;
        renderer.settings.view_mode = mode;
        let path = output.join(format!("{case}.png"));
        renderer.request_screenshot_png(&app.ctx, &path)?;
        renderer.render_frame(&app.ctx, &camera, None, None, &[], 1.0, 1.0 / 60.0)?;
        renderer.flush_frame_captures()?;
        let dispatched = renderer.last_frame_signature.features.ssr_pass;
        ensure!(
            dispatched == (mode == ViewportMode::SsrConfidence),
            "Incorrect SSR dispatch for {case}"
        );
        if dispatched {
            let image = image::open(&path)?.to_rgb8();
            let mut hits = 0u64;
            let mut sum_x = 0u64;
            for (x, _, rgb) in image.enumerate_pixels() {
                if rgb[0] > 16 {
                    hits += 1;
                    sum_x += u64::from(x);
                }
            }
            samples.push((case, hits, sum_x as f64 / hits.max(1) as f64));
        }
    }
    ensure!(
        samples[0].1 > 100 && samples[1].1 > 100 && samples[2].1 == 0,
        "Expected valid hits for the smooth reflector only: {samples:?}"
    );
    ensure!(
        samples[1].2 > samples[0].2 + 8.0,
        "Reflected hits did not move right with the target: {samples:?}"
    );
    let before = image::open(output.join("beauty-before.png"))?.to_rgb8();
    let after = image::open(output.join("beauty-after.png"))?.to_rgb8();
    ensure!(
        before.dimensions() == after.dimensions(),
        "Beauty extent changed"
    );
    let beauty_changed_pixels = before
        .pixels()
        .zip(after.pixels())
        .filter(|(a, b)| a != b)
        .count();
    let beauty_max_channel_delta = before
        .as_raw()
        .iter()
        .zip(after.as_raw())
        .map(|(&a, &b)| a.abs_diff(b))
        .max()
        .unwrap_or(0);
    ensure!(
        beauty_max_channel_delta <= 1,
        "Beauty differed by {beauty_max_channel_delta} code values in {beauty_changed_pixels} pixels"
    );
    let validation = renderer.validation_counts();
    ensure!(
        validation.is_none_or(|(errors, _, _)| errors == 0),
        "Vulkan errors: {validation:?}"
    );
    std::fs::write(
        output.join("ssr-confidence.json"),
        serde_json::to_vec_pretty(&json!({
            "validation": validation,
            "beauty_changed_pixels": beauty_changed_pixels,
            "beauty_max_channel_delta": beauty_max_channel_delta,
            "cases": samples.iter().map(|(case, hits, x)| json!({"case":case, "pixels_gt_16":hits, "centroid_x_px":x})).collect::<Vec<_>>()
        }))?,
    )?;
    Ok(())
}
