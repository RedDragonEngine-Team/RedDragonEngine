use super::{
    build_environment, capture_raster_png, generate_and_register_official_20_pbr_materials, json,
    material_pbr_batch, Camera, EngineContext, Entity, PathBuf, ShowcaseApp, Vec3, VulkanRenderer,
};
use anyhow::{ensure, Context, Result};
use engine_core::profiler::FrameMetrics;
use engine_render::lighting_library::LightingEnvironmentPreset;
use engine_render::niagara::VfxController;
use std::path::Path;
use winit::dpi::PhysicalSize;

const WARMUP: usize = 180;
const DT: f32 = 1.0 / 60.0;
const FRAME_TAIL_MS: f64 = 9.92;
const CAPTURED_TAIL_FRAMES: usize = 16;

pub(super) struct Run {
    startup: std::time::Instant,
    output: PathBuf,
    pub(super) size: PhysicalSize<u32>,
    measured_frames: usize,
    motion: bool,
    temporal: bool,
    resolution: bool,
    geometry: Option<super::geometry_benchmark::Case>,
}

impl Run {
    pub(super) fn parse(args: &[String], startup: std::time::Instant) -> Result<Self> {
        let [output, width, height, frames, options @ ..] = args else {
            anyhow::bail!("Usage: --mandato23 OUTPUT WIDTH HEIGHT MEASURED_FRAMES [motion]");
        };
        let (motion, geometry) = match options {
            [] => (false, None),
            [flag] if flag == "temporal" || flag == "resolution" => (false, None),
            [flag] if flag == "motion" => (true, None),
            [flag, count, layout] if flag == "geometry" => (false, Some(super::geometry_benchmark::Case::parse(count, layout)?)),
            _ => anyhow::bail!("Expected motion, temporal, resolution, or geometry TRIANGLES aggregate|separate|instanced"),
        };
        let size = PhysicalSize::new(width.parse()?, height.parse()?);
        ensure!(size.width > 0 && size.height > 0, "Invalid render extent");
        Ok(Self {
            startup,
            output: output.into(),
            size,
            measured_frames: frames.parse()?,
            motion,
            temporal: matches!(options, [flag] if flag == "temporal"),
            resolution: matches!(options, [flag] if flag == "resolution"),
            geometry,
        })
    }

    pub(super) fn execute(self, app: &mut ShowcaseApp) -> Result<()> {
        let renderer = app
            .renderer
            .as_mut()
            .context("Vulkan renderer unavailable")?;
        ensure!(
            renderer.extent.width == self.size.width && renderer.extent.height == self.size.height,
            "Vulkan returned {}x{} for a {}x{} capture",
            renderer.extent.width,
            renderer.extent.height,
            self.size.width,
            self.size.height
        );
        std::fs::create_dir_all(&self.output)?;
        renderer.settings.raster_target_fps = 0;
        renderer.settings.render_scale = 1.0;
        renderer.settings.raster_aa = engine_render::view_mode::RasterAa::Native;
        if self.resolution {
            return self.capture_resolution(renderer, &app.ctx, &mut app.camera);
        }
        if self.temporal {
            return self.capture_temporal(renderer, &app.ctx, &mut app.camera);
        }
        let base_settings = renderer.settings.clone();
        let mut scenes = Vec::new();
        let mut first_present_ms = None;
        let mut textured_materials = None;
        let scene_list: &[(usize, &str)] = if self.geometry.is_some() {
            &[(0, "geometry_scalability")]
        } else {
            &[
                (0, "survival_horror_corridor"),
                (10, "pbr_material_studio"),
                (13, "cornell_box"),
                (3, "palermo_showcase_street"),
            ]
        };
        for &(index, name) in scene_list {
            let load_started = std::time::Instant::now();
            if index == 10 {
                let catalog = generate_and_register_official_20_pbr_materials(
                    &app.ctx,
                    &PathBuf::from("target/mandato23/reference_materials"),
                    256,
                )?;
                let batch = {
                    let materials = app.ctx.materials.read();
                    material_pbr_batch(
                        catalog
                            .iter()
                            .filter_map(|record| materials.get(&record.id)),
                    )
                };
                let upload = renderer
                    .load_material_pbr_maps_batch_detailed_with_project_root(&batch, None)?;
                textured_materials = Some(json!({
                    "requested_materials": batch.len(),
                    "uploaded_materials": upload.uploaded_materials,
                    "unresolved_texture_paths": upload.fallback_maps.len()
                }));
            }
            if let Some(case) = &self.geometry {
                case.install(&app.ctx, &mut app.camera);
            } else {
                build_environment(&app.ctx, index, &mut app.camera);
            }
            renderer.settings = base_settings.clone();
            LightingEnvironmentPreset::NeutralPbrStudio.apply_to(&mut renderer.settings);
            renderer.settings.auto_exposure = false;
            renderer.settings.use_physical_camera = false;
            renderer.settings.exposure = 1.0;
            renderer.settings.bloom_intensity = 0.0;
            renderer.settings.render_scale = 1.0;
            if let Some(light) = app
                .ctx
                .world
                .write()
                .entities
                .values_mut()
                .find(|entity| entity.name == "SkyFill")
                .and_then(|entity| entity.light.as_mut())
            {
                light.cast_shadows = false;
            }
            let scene_prepare_ms = load_started.elapsed().as_secs_f64() * 1000.0;
            for _ in 0..32 {
                renderer.render_frame(&app.ctx, &app.camera, None, None, &[], 1.0, DT)?;
                first_present_ms
                    .get_or_insert_with(|| self.startup.elapsed().as_secs_f64() * 1000.0);
            }
            let file = format!("{name}.png");
            capture_raster_png(renderer, &app.ctx, &app.camera, &self.output.join(&file))?;
            scenes.push(json!({
                "file": file,
                "scene_prepare_ms": scene_prepare_ms,
                "world": app.ctx.world.read().level_name,
                "position": app.camera.position.to_array(),
                "target": app.camera.target.to_array(),
                "exposure": renderer.settings.effective_exposure()
            }));
        }

        renderer.profile_gpu_passes = std::env::var("RDE_PROFILE_GPU_PASSES").as_deref() == Ok("1");
        let mut raster_pass_samples = Vec::new();
        let mut frames = Vec::with_capacity(self.measured_frames);
        let mut cpu_ms = Vec::with_capacity(self.measured_frames);
        let mut gpu_ms = Vec::with_capacity(self.measured_frames);
        let mut max_device_local = 0;
        let mut tail = Vec::<FrameMetrics>::with_capacity(CAPTURED_TAIL_FRAMES);
        let mut anomalous_frames = 0;
        let mut shadow_tiles = 0u64;
        let mut shadow_draws = 0u64;
        let mut draw_calls = 0u64;
        let mut triangles = 0u64;
        let mut waits = [0.0; 4];
        let mut scope_totals = std::collections::BTreeMap::<String, f64>::new();
        if self.measured_frames > 0 {
            let position = app.camera.position;
            let target = app.camera.target;
            for frame in 0..WARMUP + self.measured_frames {
                let phase = frame as f32 * DT;
                let track = Vec3::new(1.2 * phase.sin(), 0.0, -1.0 + phase.cos());
                app.ctx.profiler.begin_frame();
                app.camera.position = position + track;
                app.camera.target = target + track * 0.4;
                renderer.render_frame(&app.ctx, &app.camera, None, None, &[], 1.0, DT)?;
                let sample = app.ctx.profiler.end_frame();
                if frame >= WARMUP {
                    frames.push(sample.total_frame_ms);
                    if let Some(times) = renderer.last_raster_pass_ms {
                        raster_pass_samples.push(times);
                    }
                    cpu_ms.push(sample.cpu_active_ms);
                    gpu_ms.push(sample.gpu_frame_ms);
                    max_device_local =
                        max_device_local.max(renderer.vram_stats().device_local_bytes);
                    draw_calls += u64::from(sample.draw_calls);
                    triangles += sample.triangles;
                    shadow_tiles += u64::from(renderer.scene_cache.last_shadow_tiles_drawn);
                    shadow_draws += u64::from(renderer.scene_cache.last_shadow_draw_calls);
                    waits[0] += sample.fence_wait_ms;
                    waits[1] += sample.acquire_wait_ms;
                    waits[2] += sample.present_wait_ms;
                    waits[3] += sample.upload_wait_ms;
                    for scope in &sample.scopes {
                        if let Some(total) = scope_totals.get_mut(&scope.name) {
                            *total += scope.duration_ms;
                        } else {
                            scope_totals.insert(scope.name.clone(), scope.duration_ms);
                        }
                    }
                    if sample.total_frame_ms > FRAME_TAIL_MS {
                        anomalous_frames += 1;
                        let rank = tail
                            .partition_point(|frame| frame.total_frame_ms >= sample.total_frame_ms);
                        if rank < CAPTURED_TAIL_FRAMES {
                            if tail.len() == CAPTURED_TAIL_FRAMES {
                                tail.pop();
                            }
                            tail.insert(rank, sample);
                        }
                    }
                }
            }
        }
        let benchmark = if frames.is_empty() {
            None
        } else {
            let mut ranked_frames = frames.clone();
            ranked_frames.sort_by(f64::total_cmp);
            let average = |samples: &[f64]| samples.iter().sum::<f64>() / samples.len() as f64;
            let percentile =
                |fraction: f64| ranked_frames[(frames.len() as f64 * fraction).ceil() as usize - 1];
            let slowest = frames.len().div_ceil(100);
            let count = frames.len() as f64;
            for value in scope_totals.values_mut() {
                *value /= count;
            }
            Some(json!({
                "scene": scene_list.last().map(|(_, name)| name),
                "geometry_case": self.geometry.as_ref().map(|case| json!({"layout": case.layout, "input_triangles": case.triangles})),
                "camera_motion": true,
                "warmup_frames": WARMUP,
                "measured_frames": frames.len(),
                "avg_fps": 1000.0 / average(&frames),
                "frame_avg_ms": average(&frames),
                "frame_p50_ms": percentile(0.50),
                "frame_p95_ms": percentile(0.95),
                "frame_p99_ms": percentile(0.99),
                "one_percent_low_fps": 1000.0 / average(&ranked_frames[frames.len() - slowest..]),
                "frame_times_ms": frames,
                "raster_pass_order": ["setup_culling", "shadows", "sky", "geometry", "particles"],
                "raster_pass_samples_ms": raster_pass_samples,
                "frames_in_flight": renderer.active_frames_in_flight(),
                "cpu_active_avg_ms": average(&cpu_ms),
                "gpu_timestamp_avg_ms": average(&gpu_ms),
                "tracked_device_local_bytes_peak": max_device_local,
                "draw_calls_avg": draw_calls as f64 / count,
                "triangles_avg": triangles as f64 / count,
                "shadow_tiles_drawn": shadow_tiles,
                "shadow_draw_calls": shadow_draws,
                "waits_avg_ms": {
                    "fence": waits[0] / count,
                    "acquire": waits[1] / count,
                    "present": waits[2] / count,
                    "upload": waits[3] / count
                },
                "cpu_scopes_avg_ms": scope_totals,
                "anomaly_threshold_ms": FRAME_TAIL_MS,
                "anomalous_frames": anomalous_frames,
                "slowest_frames": tail
            }))
        };
        if self.motion {
            Self::capture_motion(&self.output, renderer, &app.ctx, &mut app.camera)?;
        }
        let project_capture = std::env::var_os("RDE_MANDATO23_PALERMO_PROJECT")
            .map(PathBuf::from)
            .map(|project| {
                Self::capture_palermo_project(&self.output, &project, renderer, &app.ctx)
            })
            .transpose()?;
        let output = json!({
            "gpu": app.gpu_caps,
            "startup_to_first_render_return_ms": first_present_ms,
            "renderer_gpu": renderer.gpu_name,
            "hardware_rt_enabled": renderer.rt_hw_enabled,
            "render_path": "Raster",
            "lighting_profile": "NeutralPbrStudio",
            "present_mode": format!("{:?}", renderer.active_present_mode),
            "internal_resolution": [self.size.width, self.size.height],
            "output_resolution": [self.size.width, self.size.height],
            "scenes": scenes,
            "textured_materials": textured_materials,
            "palermo_project": project_capture,
            "benchmark": benchmark
        });
        std::fs::write(
            self.output.join("render.json"),
            serde_json::to_string_pretty(&output)?,
        )?;
        Ok(())
    }

    fn capture_palermo_project(
        output: &Path,
        project: &Path,
        renderer: &mut VulkanRenderer,
        ctx: &EngineContext,
    ) -> Result<serde_json::Value> {
        let (entities, player) = ShowcaseApp::hydrate_full_metallari_vs_truzzi_world(ctx, project)?;
        let batch = {
            let world = ctx.world.read();
            let materials = ctx.materials.read();
            let names: std::collections::BTreeSet<_> = world
                .entities
                .values()
                .filter(|entity| entity.active && entity.mesh.is_some())
                .filter_map(|entity| entity.material.as_deref())
                .collect();
            material_pbr_batch(names.into_iter().filter_map(|name| materials.get(name)))
        };
        let maps = renderer
            .load_material_pbr_maps_batch_detailed_with_project_root(&batch, Some(project))?;
        let camera = Camera {
            position: player + Vec3::new(0.0, 4.2, 11.5),
            target: player + Vec3::new(0.0, 2.2, -12.0),
            ..Default::default()
        };
        for _ in 0..32 {
            renderer.render_frame(ctx, &camera, None, None, &[], 1.0, DT)?;
        }
        let file = "metallari_vs_truzzi.png";
        capture_raster_png(renderer, ctx, &camera, &output.join(file))?;
        Ok(json!({
            "file": file,
            "position": camera.position.to_array(),
            "target": camera.target.to_array(),
            "exposure": renderer.settings.effective_exposure(),
            "entities": entities,
            "uploaded_materials": maps.uploaded_materials,
            "unresolved_texture_paths": maps.fallback_maps.len()
        }))
    }

    fn capture_resolution(
        &self,
        renderer: &mut VulkanRenderer,
        ctx: &EngineContext,
        camera: &mut Camera,
    ) -> Result<()> {
        use engine_render::view_mode::RasterAa;
        build_environment(ctx, 3, camera);
        let ui = egui::Context::default();
        let screen = egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(self.size.width as f32, self.size.height as f32),
        );
        let base = renderer.settings.clone();
        let mut cases = Vec::new();
        let mut native_hud = None;
        for (name, aa, scale, target) in [
            ("native-fixed", RasterAa::Native, 1.0, 0),
            ("spatial-fixed", RasterAa::Native, 0.75, 0),
            ("fxaa-scaled", RasterAa::Fxaa, 0.75, 0),
            ("taa-scaled", RasterAa::Taa, 0.75, 0),
            ("adaptive-stress", RasterAa::Native, 1.0, 240),
            ("integrated", RasterAa::Native, 0.85, 30),
        ] {
            renderer.settings = base.clone();
            if name == "integrated" {
                use engine_render::adaptive_quality::{AdaptiveQualityController, QualityTier};
                AdaptiveQualityController::apply_tier(
                    QualityTier::IntegratedGpu,
                    &mut renderer.settings,
                );
            }
            renderer.settings.raster_aa = aa;
            renderer.settings.render_scale = scale;
            renderer.settings.raster_target_fps = target;
            let path = self.output.join(format!("{name}.png"));
            if path.exists() {
                std::fs::remove_file(&path)?;
            }
            let mut timings = Vec::new();
            let mut extents = Vec::new();
            let n = self.measured_frames.max(32);
            for frame in 0..(32 + n + 5) {
                let paint = ui.run(
                    egui::RawInput {
                        screen_rect: Some(screen),
                        ..Default::default()
                    },
                    |ui| {
                        egui::TopBottomPanel::top("resolution-hud").show(ui, |ui| {
                            ui.label("DragonGraphics  |  Resolution");
                        });
                    },
                );
                renderer.update_egui_textures(&paint.textures_delta)?;
                let primitives = ui.tessellate(paint.shapes, 1.0);
                if frame == 32 + n {
                    renderer.request_screenshot_png(ctx, &path)?;
                }
                renderer.render_frame(ctx, camera, None, None, &primitives, 1.0, 0.0)?;
                ensure!(
                    renderer.raster_resolve_error().is_none(),
                    "{:?}",
                    renderer.raster_resolve_error()
                );
                let size = renderer.raster_internal_extent;
                let dims = [size.width, size.height];
                if extents.last().is_none_or(|(_, prev)| *prev != dims) {
                    extents.push((frame, dims));
                }
                if (32..32 + n).contains(&frame) {
                    timings.push(renderer.last_gpu_frame_ms);
                }
            }
            ensure!(
                target != 0 || extents.len() == 1,
                "Fixed benchmark changed resolution"
            );
            ensure!(
                timings.iter().all(|n| n.is_finite() && *n > 0.0),
                "Missing GPU timestamps"
            );
            let img = image::open(path)?.into_rgb8();
            let hud = image::imageops::crop_imm(&img, 0, 0, img.width(), 16).to_image();
            if let Some(expected) = &native_hud {
                ensure!(*expected == hud, "Scaled mode changed the opaque HUD");
            } else {
                native_hud = Some(hud);
            }
            timings.sort_by(f64::total_cmp);
            cases.push(json!({"case":name,"maximum_scale":scale,"target_fps":target,"aa":aa,"samples":n,
                "gpu_ms_median":timings[n/2],"gpu_ms_p95":timings[n*95/100],"internal_sizes":extents}));
        }
        std::fs::write(
            self.output.join("resolution.json"),
            serde_json::to_string_pretty(&json!({
                "gpu":renderer.gpu_name, "output":[self.size.width,self.size.height], "warmup":32,
                "validation_layer":renderer.validation_layers_active,"hud_comparison":"identical first 16 output rows","cases":cases
            }))?,
        )?;
        Ok(())
    }

    fn capture_temporal(
        &self,
        renderer: &mut VulkanRenderer,
        ctx: &EngineContext,
        camera: &mut Camera,
    ) -> Result<()> {
        use engine_render::view_mode::RasterAa;
        build_environment(ctx, 3, camera);
        let start = camera.clone();
        let mut moving = Entity::new("Temporal moving instance").with_mesh("cube", "lab_red");
        moving.transform.position =
            camera.position + (camera.target - camera.position).normalize() * 5.0;
        moving.transform.scale = Vec3::new(0.35, 0.7, 0.35);
        let initial_transform = moving.transform;
        let moving_id = ctx.world.write().spawn(moving);
        let mut moving_draws = 0;
        let ui = egui::Context::default();
        let screen = egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(self.size.width as f32, self.size.height as f32),
        );
        for (name, mode) in [
            ("native", RasterAa::Native),
            ("fxaa", RasterAa::Fxaa),
            ("taa", RasterAa::Taa),
        ] {
            renderer.settings.raster_aa = mode;
            *camera = start.clone();
            let mut captures = Vec::new();
            for frame in 0..28 {
                let mut transform = initial_transform;
                transform.position.x += ((frame as f32 - 7.0) * 0.08).clamp(0.0, 0.72);
                ctx.world.write().set_transform(moving_id, transform);
                if (8..16).contains(&frame) {
                    camera.position.x += 0.015;
                    camera.target.x += 0.015;
                }
                if frame == 16 {
                    camera.position.z += 4.0;
                    camera.target.z += 4.0;
                }
                let paint = ui.run(
                    egui::RawInput {
                        screen_rect: Some(screen),
                        ..Default::default()
                    },
                    |ui| {
                        egui::TopBottomPanel::top("resolve-hud").show(ui, |ui| {
                            ui.label("DragonTemporal  |  Raster capture");
                        });
                    },
                );
                renderer.update_egui_textures(&paint.textures_delta)?;
                let primitives = ui.tessellate(paint.shapes, 1.0);
                let path = self.output.join(format!("{name}-{frame:02}.png"));
                let capture = matches!(frame, 6 | 7 | 14 | 15 | 16 | 23);
                if capture {
                    if path.exists() {
                        std::fs::remove_file(&path)?;
                    }
                    renderer.request_screenshot_png(ctx, &path)?;
                    captures.push(path);
                }
                renderer.render_frame(ctx, camera, None, None, &primitives, 1.0, 0.0)?;
                ensure!(
                    renderer.raster_resolve_error().is_none(),
                    "{:?}",
                    renderer.raster_resolve_error()
                );
                if mode == RasterAa::Taa {
                    let stats = renderer.raster_resolve_stats();
                    ensure!(
                        stats.history_used == (frame != 0 && frame != 16),
                        "Unexpected history state at frame {frame}"
                    );
                    moving_draws += stats.moving_draws;
                }
            }
            ensure!(
                captures.iter().all(|path| path.is_file()),
                "Missing {name} capture"
            );
        }
        let native = image::open(self.output.join("native-07.png"))?.into_rgb8();
        let mut comparisons = Vec::new();
        for mode in ["fxaa", "taa"] {
            let resolved = image::open(self.output.join(format!("{mode}-07.png")))?.into_rgb8();
            let mut changed_scene = 0u64;
            let mut changed_hud = 0u64;
            for (x, y, color) in native.enumerate_pixels() {
                if color != resolved.get_pixel(x, y) {
                    if y < 16 {
                        changed_hud += 1;
                    } else if y >= 32 {
                        changed_scene += 1;
                    }
                }
            }
            ensure!(changed_scene > 0, "{mode} did not change any scene pixels");
            ensure!(
                changed_hud == 0,
                "{mode} changed {changed_hud} pixels inside the opaque HUD"
            );
            comparisons.push(json!({"mode":mode, "changed_scene_pixels":changed_scene, "changed_hud_pixels":changed_hud}));
        }
        ensure!(moving_draws > 0, "No moving instance wrote motion vectors");
        Self::capture_motion(&self.output, renderer, ctx, camera)?;
        std::fs::write(
            self.output.join("temporal.json"),
            serde_json::to_string_pretty(&json!({
                "size":[self.size.width,self.size.height], "scene":"Palermo showcase street",
                "validation_layer":renderer.validation_layers_active,"comparisons":comparisons, "gpu":renderer.gpu_name,
                "moving_draws":moving_draws, "skinned_sequence":"motion/motion.json",
                "trajectory":"Static frames 0–7, camera and instance translation 8–15, camera cut at 16, static through 27"
            }))?,
        )?;
        Ok(())
    }

    fn capture_motion(
        output: &Path,
        renderer: &mut VulkanRenderer,
        ctx: &EngineContext,
        camera: &mut Camera,
    ) -> Result<()> {
        let output = output.join("motion");
        std::fs::create_dir_all(&output)?;
        build_environment(ctx, 0, camera);
        let assets = Path::new("assets/characters/zombie");
        let zombie = engine_assets::import_gltf(&assets.join("Zombie.glb"))?;
        let skeleton = zombie.skeletons.first().context("Zombie skeleton")?;
        let clips = engine_assets::import_gltf_animations_for_skeleton(
            &assets.join("ZombieWalk.glb"),
            skeleton,
        )?;
        let walk = clips.first().context("Zombie walk animation")?;
        ensure!(walk.duration > 0.0, "Empty walk animation");
        let mut parts = Vec::new();
        for mesh in zombie
            .meshes
            .into_iter()
            .filter(|mesh| !mesh.skin_weights.is_empty())
        {
            let key = format!("mandato23_zombie_{}", parts.len());
            ctx.asset_registry
                .write()
                .register_mesh(&key, mesh.clone(), true);
            let mut actor = Entity::new(&key).with_mesh(&key, "pbr_pelle");
            actor.transform.position = Vec3::new(0.0, 0.0, 3.5);
            ctx.world.write().spawn(actor);
            parts.push((key, mesh));
        }
        ensure!(!parts.is_empty(), "No skinned zombie meshes");

        let mut vfx = VfxController::default();
        let ui = egui::Context::default();
        let viewport = egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(renderer.extent.width as f32, renderer.extent.height as f32),
        );
        let mut pose = Vec::new();
        let mut captures = Vec::new();
        let mut particle_peak = 0;
        let mut skinned_motion_draws = 0u64;
        for frame in 0..96 {
            let phase = frame as f32 * DT;
            camera.position = Vec3::new(0.44 * (phase * 2.8).sin(), 1.58, 8.2 - phase * 0.5);
            camera.target = Vec3::new(0.0, 1.15, 2.5);
            walk.sample_pose_into(phase % walk.duration, skeleton, &mut pose);
            let matrices = skeleton.compute_skin_matrices(&pose);
            for (key, mesh) in &parts {
                let vertices = engine_animation::apply_cpu_skinning_vertices(mesh, &matrices);
                renderer.update_mesh_vertices_in_place(key, &vertices);
            }
            if frame % 24 == 0 {
                vfx.spawn_system_at_location(
                    "NS_Impact_MetalSparks",
                    Vec3::new(0.65, 1.15, 3.4),
                    1.0,
                    "motion",
                    None,
                )
                .context("Metal sparks emitter")?;
            }
            vfx.update(DT, camera.position);
            particle_peak = particle_peak.max(vfx.total_particles());
            let forward = (camera.target - camera.position).normalize();
            let right = forward.cross(Vec3::Y).normalize();
            let particles = vfx.build_billboard_mesh(right, right.cross(forward));
            let paint = ui.run(
                egui::RawInput {
                    screen_rect: Some(viewport),
                    time: Some(f64::from(phase)),
                    ..Default::default()
                },
                |ui| {
                    egui::TopBottomPanel::top("motion_hud").show(ui, |ui| {
                        ui.label(format!("Survival Horror  ·  {phase:.2} s"));
                    });
                },
            );
            renderer.update_egui_textures(&paint.textures_delta)?;
            let primitives = ui.tessellate(paint.shapes, 1.0);
            if frame > 0 && frame <= 72 && frame % 6 == 0 {
                let path = output.join(format!("frame-{frame:03}.png"));
                renderer.request_screenshot_png(ctx, &path)?;
                captures.push(path);
            }
            renderer.render_frame(ctx, camera, None, Some(&particles), &primitives, 1.0, DT)?;
            skinned_motion_draws += u64::from(renderer.raster_resolve_stats().skinned_draws);
        }
        ensure!(particle_peak > 0, "VFX did not emit particles");
        if renderer.settings.raster_aa == engine_render::view_mode::RasterAa::Taa {
            ensure!(
                skinned_motion_draws > 0,
                "No animated mesh wrote per-vertex motion vectors"
            );
        }
        ensure!(
            captures.iter().all(|path| path.is_file()),
            "Missing motion capture"
        );
        std::fs::write(
            output.join("motion.json"),
            serde_json::to_string_pretty(&json!({
                "scene": "survival_horror_corridor",
                "sample_rate_hz": 60,
                "skinned_motion_draws":skinned_motion_draws,
                "capture_stride": 6,
                "frames": captures.len(),
                "animated_meshes": parts.len(),
                "animation": "ZombieWalk.glb",
                "particle_system": "NS_Impact_MetalSparks",
                "peak_particles": particle_peak,
                "ui": "egui HUD"
            }))?,
        )?;
        Ok(())
    }
}
