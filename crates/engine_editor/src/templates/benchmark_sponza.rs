//! Crytek Sponza PBR Benchmark Template:
//! - In-memory `OnceLock` parsed mesh/material cache (instant re-creation & reload!)
//! - Multi-core `rayon` parallel TGA decoding + single-stall Vulkan batch upload (`load_material_pbr_maps_batch`)
//! - ~260k tris, Albedo + Normal Maps, 6 UE5 Light Actors, Remy `BP_ThirdPersonCharacter` & 12s Sequencer.

use super::ProjectTemplateBuilder;
use crate::{BottomTab, EditorApp};
use engine_core::material::Material;
use engine_core::mesh::MeshData;
use engine_core::world::{Entity, LightComponent, Transform};
use engine_gameplay::camera::{CameraKeyframe, CutsceneTimeline};
use engine_physics::{BodyKind, ColliderShapeDesc, RigidBodyDesc};
use glam::{Quat, Vec3};
use std::path::Path;
use std::sync::OnceLock;
use std::time::Instant;

pub(crate) type SponzaAssetBundle = (Vec<MeshData>, Vec<Material>);
static SPONZA_CACHE: OnceLock<Result<SponzaAssetBundle, String>> = OnceLock::new();

pub(crate) fn load_sponza_cached(obj_path: &Path) -> Result<SponzaAssetBundle, String> {
    SPONZA_CACHE
        .get_or_init(|| {
            let ddc = engine_assets::cooked::DerivedDataCache::default_local();
            let src_hash = engine_assets::cooked::source_file_fingerprint(obj_path, "sponza_scale_0.01").ok();
            if let Some(h) = src_hash {
                if let Ok(Some(hit)) = ddc.try_load_bundle("sponza", &h) {
                    return Ok(hit);
                }
            }
            let mut bundle = engine_assets::import_obj(obj_path).map_err(|e| e.to_string())?;
            let opts = engine_assets::ImportOptions {
                uniform_scale: 0.01,
                rotation_deg: [0.0, 0.0, 0.0],
                recalculate_normals: false,
                ..Default::default()
            };
            engine_assets::apply_import_options(&mut bundle, &opts);
            let merged_meshes = engine_assets::merge_meshes_by_material(bundle.meshes, "Sponza");
            if let Some(h) = src_hash {
                let _ = ddc.save_bundle("sponza", &h, &merged_meshes, &bundle.materials);
            }
            Ok((merged_meshes, bundle.materials))
        })
        .clone()
}

pub struct BenchmarkSponzaTemplate;

impl ProjectTemplateBuilder for BenchmarkSponzaTemplate {
    fn content_folders(&self) -> &'static [&'static str] {
        &["Levels", "Meshes", "Materials", "Textures", "Blueprints", "UI"]
    }

    fn build(&self, app: &mut EditorApp) {
        let t0 = Instant::now();
        app.ctx.world.write().level_name = format!("{}_SponzaBenchmark", app.project_name);
        let sponza_dir = EditorApp::resolve_sponza_dir();
        let obj_path = sponza_dir.join("sponza.obj");

        match load_sponza_cached(&obj_path) {
            Ok((merged_meshes, materials)) => {
                {
                    let mut mats = app.ctx.materials.write();
                    for m in &materials {
                        mats.insert(m.clone());
                    }
                }

                // Multi-core parallel TGA decode + single-stall Vulkan batch upload!
                let mut loaded_tex = 0usize;
                if let Some(r) = app.renderer.as_mut() {
                    let batch = engine_render::vulkan_renderer::material_pbr_batch(materials.iter());
                    if let Ok(cnt) = r.load_material_pbr_maps_batch(&batch) {
                        loaded_tex = cnt;
                    }
                    r.settings.sun_direction = Vec3::new(0.48, 0.74, 0.46).normalize();
                    r.settings.sun_intensity = 2.8;
                    r.settings.gi_intensity = 0.82;
                    r.settings.gi_ao_strength = 0.85;
                    r.settings.bloom_intensity = 0.22;
                }

                let total_tris: usize = merged_meshes.iter().map(|m| m.indices.len() / 3).sum();
                let mesh_count = merged_meshes.len();
                {
                    let mut meshes = app.ctx.meshes.write();
                    for md in &merged_meshes {
                        meshes.insert(md.name.clone(), md.clone());
                    }
                }
                let root_id = app.ctx.world.write().spawn(
                    Entity::new("Sponza_Atrium")
                        .with_class("StaticMeshActor")
                        .with_transform(Transform::from_xyz(0.0, 0.0, 0.0))
                        .with_tag("Benchmark"),
                );
                for md in merged_meshes {
                    let mut part = Entity::new(md.name.clone())
                        .with_class("StaticMeshComponent")
                        .with_transform(Transform::default())
                        .with_mesh(md.name, md.material_name)
                        .with_tag("ImportedPart");
                    part.parent = Some(root_id);
                    app.ctx.world.write().spawn(part);
                }
                app.physics.add_body(
                    root_id,
                    Vec3::new(0.0, -0.5, 0.0),
                    Quat::IDENTITY,
                    &RigidBodyDesc {
                        kind: BodyKind::Static,
                        shape: ColliderShapeDesc::Box { half_extents: [25.0, 0.5, 16.0] },
                        ..Default::default()
                    },
                );

                let (parts, rscale, skel, clips, sm) = EditorApp::load_remy_or_fallback_rig(&app.ctx);
                app.player_rig_parts = parts;
                app.player_rig_scale = rscale;
                app.set_mannequin_skeleton(skel);
                app.mannequin_clips = clips;
                app.mannequin_sm = sm;
                let _rid = EditorApp::spawn_player_character_into_world(&app.ctx, &app.player_rig_parts, app.player_rig_scale, Vec3::ZERO);
                if let Some(r) = app.renderer.as_mut() {
                    EditorApp::load_remy_gpu_textures(&app.ctx, r);
                }
                app.player_ctrl.position = Vec3::ZERO;
                app.set_player_visible_in_world(false);
                let ps = app.spawn_player_start(Vec3::ZERO, Quat::IDENTITY);
                app.selected_entity = Some(ps);
                app.install_third_person_character_blueprint();

                let sun_rot = Quat::from_euler(glam::EulerRot::YXZ, 0.62, -0.84, 0.0);
                app.spawn_light_actor("DirectionalLight_Sun", Vec3::new(0.0, 14.0, 0.0), sun_rot, LightComponent::directional());
                app.spawn_light_actor("SkyLight_Atmosphere", Vec3::new(0.0, 16.0, 0.0), Quat::IDENTITY, LightComponent::sky_light([0.34, 0.54, 0.84], 0.82));
                for (i, pos) in [
                    Vec3::new(-4.8, 2.2, -1.6),
                    Vec3::new(4.8, 2.2, -1.6),
                    Vec3::new(-4.8, 2.2, 1.6),
                    Vec3::new(4.8, 2.2, 1.6),
                ]
                .iter()
                .enumerate()
                {
                    app.spawn_light_actor(
                        &format!("PointLight_Torch_{}", i + 1),
                        *pos,
                        Quat::IDENTITY,
                        LightComponent::point([1.0, 0.80, 0.58], 2.0, 7.0),
                    );
                }

                app.camera.position = Vec3::new(-9.5, 2.8, 0.2);
                app.camera.target = Vec3::new(2.0, 3.2, 0.0);
                app.sequencer = CutsceneTimeline::new("Sponza_Benchmark_Flythrough", 12.0);
                app.sequencer.looping = true;
                app.sequencer.camera_track = vec![
                    CameraKeyframe { time: 0.0, position: Vec3::new(-10.5, 2.4, 0.0), target: Vec3::new(4.0, 3.0, 0.0), fov_degrees: 62.0 },
                    CameraKeyframe { time: 4.0, position: Vec3::new(0.0, 2.2, 2.6), target: Vec3::new(6.0, 4.2, -1.5), fov_degrees: 62.0 },
                    CameraKeyframe { time: 8.0, position: Vec3::new(9.5, 6.2, -1.8), target: Vec3::new(-4.0, 2.8, 0.5), fov_degrees: 62.0 },
                    CameraKeyframe { time: 12.0, position: Vec3::new(-10.5, 2.4, 0.0), target: Vec3::new(4.0, 3.0, 0.0), fov_degrees: 62.0 },
                ];
                app.bottom_tab = BottomTab::Profiler;

                let elapsed_ms = t0.elapsed().as_millis();
                let msg = format!(
                    "⚡ Sponza Benchmark pronto in {} ms! {} batches | {}k tris | {} materiali PBR",
                    elapsed_ms,
                    mesh_count,
                    total_tris / 1000,
                    loaded_tex
                );
                app.ctx.logger.info("Benchmark", &msg);
                app.status_toast = Some((msg, Instant::now()));
            }
            Err(e) => {
                let msg = format!("Impossibile caricare Sponza ({}): {}", obj_path.display(), e);
                app.ctx.logger.error("Benchmark", &msg);
                app.status_toast = Some((msg, Instant::now()));
            }
        }
    }
}
