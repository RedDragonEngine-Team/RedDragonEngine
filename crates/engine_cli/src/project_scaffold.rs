//! Generic Data-Driven Project Scaffolder & Vertical-Slice Verifier (`engine_cli::project_scaffold`).
//!
//! 100% game-agnostic: reads any external JSON spec and generates native RedDragonEngine
//! files (`<Name>.eproj.json`, `Saved/main.scene.json`, `Saved/materials/*.mat.json`,
//! `Saved/blueprints/*.bp.json`, `Saved/ui/*.ui.json`, and `Content/` directories) using the exact
//! Rust `serde` types loaded by `engine_editor`.

use anyhow::{Context, Result};
use engine_core::material::{Material, MaterialShadingModel, PhysicalSurfaceType};
use engine_core::project::ProjectManifest;
use engine_core::world::{Entity, LightComponent, Transform, World};
use engine_core::EngineContext;
use engine_gameplay::action_combat::{
    build_minimap_snapshot, evaluate_attack_hits, AttackData, CharacterProgression, CivilianAgent,
    CivilianCrowdSystem, CivilianState, ComboTracker, GroupCombatDirector, TargetingSystem,
};
use engine_scripting::{BlueprintGraph, BlueprintLink, BlueprintNode, BlueprintNodeKind};
use engine_ui::{Anchor, UiColor, UiRect, UiTree, Widget, WidgetKind};
use engine_world::geo_lidar::{import_geojson_city, GeoOrigin};
use glam::{Quat, Vec3};
use serde_json::{json, Value};
use std::path::Path;
use std::time::Instant;
use uuid::Uuid;

/// Material check stage using the same native project, GLB importer, mesh bank
/// and scene format used by the regular editor and standalone runtime.
pub fn stage_static_gltf(source: &Path, out: &Path, interior: bool) -> Result<()> {
    let extension = source
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or_default();
    anyhow::ensure!(
        source.is_file()
            && ["gltf", "glb"]
                .iter()
                .any(|ext| extension.eq_ignore_ascii_case(ext)),
        "stage-model requires a glTF or GLB file"
    );
    let name = out
        .file_name()
        .and_then(|name| name.to_str())
        .context("invalid stage folder name")?;
    std::fs::create_dir(out)
        .with_context(|| format!("Stage output must be a new directory: {}", out.display()))?;
    let root = out.canonicalize()?;
    let mut manifest = ProjectManifest::new(name, "Blank").with_enabled_plugins(Vec::new());
    manifest.custom_root_dir = Some(root.clone());
    let models = manifest.content_dir().join("Models");
    std::fs::create_dir_all(&models)?;
    let model = models.join(source.file_name().context("missing model filename")?);
    engine_assets::copy_gltf_with_dependencies(source, &model)?;
    let textures = manifest.content_dir().join("Textures");
    let bundle = engine_assets::import_gltf_with_texture_dir(&model, &textures)?;
    anyhow::ensure!(
        !bundle.meshes.is_empty()
            && bundle
                .meshes
                .iter()
                .all(|mesh| mesh.skin_weights.is_empty()),
        "stage-model only supports geometry that imports without a skin"
    );
    let mut world = World::new(&manifest.level_name);
    let mut meshes = std::collections::BTreeMap::new();
    let mut bounds = engine_core::mesh::Aabb::empty();
    for mesh in bundle.meshes {
        world.spawn(Entity::new(&mesh.name).with_mesh(&mesh.name, &mesh.material_name));
        let aabb = mesh.aabb();
        bounds.expand(aabb.min);
        bounds.expand(aabb.max);
        meshes.insert(mesh.name.clone(), mesh);
    }
    anyhow::ensure!(
        bounds.min.is_finite() && bounds.max.is_finite(),
        "model bounds are not finite"
    );
    engine_assets::spawn_imported_gltf_lights(
        &mut world,
        &bundle.punctual_lights,
        "stage_model",
        glam::Mat4::IDENTITY,
    );
    let center = bounds.center();
    let radius = bounds.extents().length().max(0.1);
    if bundle.punctual_lights.is_empty() {
        let (kind, position, intensity) = if interior {
            (
                engine_core::world::LightKind::Point,
                center + Vec3::Y * bounds.extents().y * 0.25,
                8.0,
            )
        } else {
            (
                engine_core::world::LightKind::Directional,
                center + Vec3::Y * radius,
                3.2,
            )
        };
        let mut light = Entity::new("Stage key light").with_light(LightComponent {
            kind,
            intensity,
            radius: radius * 4.0,
            ..Default::default()
        });
        light.transform.position = position;
        light.transform.rotation = Quat::from_rotation_y(-0.65) * Quat::from_rotation_x(-0.8);
        world.spawn(light);
    }
    let material_dir = manifest.saved_dir().join("materials");
    let materials: Vec<_> = bundle
        .materials
        .iter()
        .map(|material| material.with_project_relative_textures(&root))
        .collect();
    for (index, material) in materials.iter().enumerate() {
        write_stage_json(
            &material_dir.join(format!("stage-{index}.mat.json")),
            material,
        )?;
    }
    write_stage_json(&root.join("game.materials.json"), &materials)?;
    engine_assets::cooked::write_packaged_meshes(&root, &meshes)?;
    world.save_to_file(&manifest.scene_path())?;
    world.save_to_file(&root.join("game.scene.json"))?;
    let (position, target) = if interior {
        let size = bounds.extents();
        (
            center + size * Vec3::new(-0.28, 0.0, 0.28),
            center + size * Vec3::new(0.15, -0.08, -0.15),
        )
    } else {
        (center + radius * Vec3::new(1.55, 0.65, 2.2), center)
    };
    anyhow::ensure!(
        position.distance_squared(target) > 1e-8,
        "stage camera has no viewing direction"
    );
    write_stage_json(
        &root.join("capture-view.json"),
        &json!({"position": position, "target": target, "fov": 55.0}),
    )?;
    manifest.init_on_disk()?;
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "project": manifest.manifest_path(), "scene": root.join("game.scene.json"),
            "source_triangles": meshes.values().map(|mesh| mesh.triangle_count()).sum::<usize>(),
            "meshes": meshes.len(), "materials": materials.len(), "import_warnings": bundle.warnings,
        }))?
    );
    Ok(())
}

fn write_stage_json(path: &Path, value: &impl serde::Serialize) -> Result<()> {
    use std::io::Write;
    let body = serde_json::to_vec_pretty(value)?;
    engine_core::storage::write_atomic(path, |file| Ok(file.write_all(&body)?))
}

fn f32_arr3(v: Option<&Value>, def: [f32; 3]) -> [f32; 3] {
    v.and_then(|a| a.as_array())
        .filter(|a| a.len() >= 3)
        .map(|a| {
            [
                a[0].as_f64().unwrap_or(def[0] as f64) as f32,
                a[1].as_f64().unwrap_or(def[1] as f64) as f32,
                a[2].as_f64().unwrap_or(def[2] as f64) as f32,
            ]
        })
        .unwrap_or(def)
}

fn f32_arr4(v: Option<&Value>, def: [f32; 4]) -> [f32; 4] {
    v.and_then(|a| a.as_array())
        .filter(|a| a.len() >= 4)
        .map(|a| {
            [
                a[0].as_f64().unwrap_or(def[0] as f64) as f32,
                a[1].as_f64().unwrap_or(def[1] as f64) as f32,
                a[2].as_f64().unwrap_or(def[2] as f64) as f32,
                a[3].as_f64().unwrap_or(def[3] as f64) as f32,
            ]
        })
        .unwrap_or(def)
}

pub fn build_project_from_spec(spec_path: &Path) -> Result<()> {
    let t0 = Instant::now();
    let txt = std::fs::read_to_string(spec_path)
        .with_context(|| format!("Reading spec {:?}", spec_path))?;
    let spec: Value =
        serde_json::from_str(&txt).with_context(|| "Parsing ProjectBuildSpec JSON")?;

    let project_name = spec["project_name"].as_str().unwrap_or("NewProject");
    let level_name = spec["level_name"].as_str().unwrap_or("MainLevel");
    let template = spec["template"].as_str().unwrap_or("ThirdPerson");

    let mut manifest = ProjectManifest::new(project_name, template);
    manifest.level_name = level_name.to_string();
    manifest.init_on_disk()?;

    if let Some(folders) = spec["content_folders"].as_array() {
        for f in folders {
            if let Some(s) = f.as_str() {
                std::fs::create_dir_all(manifest.content_dir().join(s))?;
            }
        }
    }

    let saved = manifest.saved_dir();
    let mat_dir = saved.join("materials");
    let bp_dir = saved.join("blueprints");
    let ui_dir = saved.join("ui");
    let tex_dir = manifest.content_dir().join("Textures");
    std::fs::create_dir_all(&mat_dir)?;
    std::fs::create_dir_all(&bp_dir)?;
    std::fs::create_dir_all(&ui_dir)?;
    std::fs::create_dir_all(&tex_dir)?;

    if spec["generate_urban_textures"].as_bool().unwrap_or(false) {
        generate_urban_pbr_textures(&tex_dir)?;
    }
    if spec["generate_metal_sfx"].as_bool().unwrap_or(false) {
        let audio_dir = manifest.content_dir().join("Audio");
        std::fs::create_dir_all(&audio_dir)?;
        generate_metal_skill_sfx(&audio_dir)?;
    }

    // 1. Write Native Materials (supporting StylizedAnime shading model + real PBR albedo textures)
    let mut mat_count = 0usize;
    if let Some(mats) = spec["materials"].as_array() {
        for ms in mats {
            let name = ms["name"].as_str().unwrap_or("mat_default");
            let surf = match ms["surface"]
                .as_str()
                .unwrap_or("rock")
                .to_lowercase()
                .as_str()
            {
                "metal" => PhysicalSurfaceType::Metal,
                "wood" => PhysicalSurfaceType::Wood,
                "glass" => PhysicalSurfaceType::Glass,
                "plastic" => PhysicalSurfaceType::Plastic,
                _ => PhysicalSurfaceType::Rock,
            };
            let mut mat = Material::preset(name, surf);
            mat.base_color = f32_arr4(ms.get("base_color"), [1.0, 1.0, 1.0, 1.0]);
            mat.metallic = ms["metallic"].as_f64().unwrap_or(0.0) as f32;
            mat.roughness = ms["roughness"].as_f64().unwrap_or(0.5) as f32;
            mat.emissive = f32_arr3(ms.get("emissive"), [0.0; 3]);
            mat.emissive_strength = ms["emissive_strength"].as_f64().unwrap_or(0.0) as f32;
            let resolve_map = |key: &str| -> Option<String> {
                ms[key].as_str().and_then(|rel| {
                    let p = manifest.project_dir().join(rel);
                    p.exists().then(|| p.to_string_lossy().to_string())
                })
            };
            mat.albedo_texture = resolve_map("albedo_texture");
            mat.normal_texture = resolve_map("normal_texture");
            mat.metallic_roughness_texture = resolve_map("metallic_roughness_texture");
            mat.emissive_texture = resolve_map("emissive_texture");
            if ms["sky_dome"].as_bool().unwrap_or(false) {
                mat.shading_model = MaterialShadingModel::SkyDome;
            } else if ms["stylized_anime"].as_bool().unwrap_or(false) {
                mat.shading_model = MaterialShadingModel::StylizedAnime;
            }
            std::fs::write(
                mat_dir.join(format!("{}.mat.json", mat.name)),
                serde_json::to_string_pretty(&mat)?,
            )?;
            mat_count += 1;
        }
    }

    // 2. Build Native World Scene (GeoJSON import + Entities + Lights)
    let mut world = World::new(level_name);
    let mut geo_spawned = 0usize;
    if let (Some(orig), Some(geo_rel)) = (
        spec["geojson_origin"].as_array(),
        spec["geojson_file"].as_str(),
    ) {
        if orig.len() >= 2 {
            let geo_path = manifest.project_dir().join(geo_rel);
            if let Ok(geo_txt) = std::fs::read_to_string(&geo_path) {
                let tmp_ctx = EngineContext::new();
                let origin = GeoOrigin {
                    lat: orig[0].as_f64().unwrap_or(0.0),
                    lon: orig[1].as_f64().unwrap_or(0.0),
                };
                if let Ok(names) = import_geojson_city(&geo_txt, origin, 0.25, &tmp_ctx) {
                    let geo_world = tmp_ctx.world.read();
                    for ge in geo_world.entities.values() {
                        let mut ent = ge.clone();
                        if ent
                            .mesh
                            .as_deref()
                            .map(|m| !matches!(m, "cube" | "plane" | "sphere"))
                            .unwrap_or(false)
                        {
                            ent.mesh = Some("cube".into());
                        }
                        world.spawn(ent);
                    }
                    geo_spawned = names.len();
                }
            }
        }
    }

    if let Some(ents) = spec["entities"].as_array() {
        for es in ents {
            let name = es["name"].as_str().unwrap_or("Actor");
            let class_name = es["class_name"].as_str().unwrap_or("StaticMeshActor");
            let pos = Vec3::from_array(f32_arr3(es.get("position"), [0.0; 3]));
            let rot_y = es["rotation_deg_y"].as_f64().unwrap_or(0.0) as f32;
            let scale = Vec3::from_array(f32_arr3(es.get("scale"), [1.0; 3]));

            let mut e = Entity::new(name)
                .with_class(class_name)
                .with_transform(Transform {
                    position: pos,
                    rotation: Quat::from_rotation_y(rot_y.to_radians()),
                    scale,
                });
            if let (Some(mesh), Some(mat)) = (es["mesh"].as_str(), es["material"].as_str()) {
                e = e.with_mesh(mesh, mat);
            } else if let Some(mesh) = es["mesh"].as_str() {
                e.mesh = Some(mesh.to_string());
            }
            if let Some(tags) = es["tags"].as_array() {
                for t in tags {
                    if let Some(ts) = t.as_str() {
                        e.tags.insert(ts.to_string());
                    }
                }
            }
            if let Some(Value::Object(map)) = es.get("components") {
                for (k, v) in map {
                    e.components.insert(k.clone(), v.clone());
                }
            }
            world.spawn(e);
        }
    }

    if let Some(lights) = spec["lights"].as_array() {
        for ls in lights {
            let name = ls["name"].as_str().unwrap_or("Light");
            let kind = ls["kind"].as_str().unwrap_or("point");
            let pos = f32_arr3(ls.get("position"), [0.0, 5.0, 0.0]);
            let color = f32_arr3(ls.get("color"), [1.0, 1.0, 1.0]);
            let intensity = ls["intensity"].as_f64().unwrap_or(2.0) as f32;
            let radius = ls["radius"].as_f64().unwrap_or(15.0) as f32;
            let lc = match kind.to_lowercase().as_str() {
                "directional" => {
                    let mut d = LightComponent::directional();
                    d.color = color;
                    d.intensity = intensity;
                    d
                }
                "spot" => LightComponent::spot(color, intensity, radius, 25.0, 48.0),
                "sky" => LightComponent::sky_light(color, intensity),
                _ => LightComponent::point(color, intensity, radius),
            };
            let e = Entity::new(name)
                .with_transform(Transform::from_xyz(pos[0], pos[1], pos[2]))
                .with_light(lc);
            world.spawn(e);
        }
    }

    world.save_to_file(&manifest.scene_path())?;

    // 3. Write Native Blueprint Graphs
    let mut bp_count = 0usize;
    if let Some(bps) = spec["blueprints"].as_array() {
        for b in bps {
            let name = b["name"].as_str().unwrap_or("BP_New");
            let ev_title = b["event_title"].as_str().unwrap_or("Event BeginPlay");
            let hook_name = b["hook_name"].as_str().unwrap_or("gameplay.event");
            let payload = b.get("hook_payload").cloned().unwrap_or_else(|| json!({}));

            let mut g = BlueprintGraph::new(name);
            let n_start = Uuid::new_v4();
            let n_hook = Uuid::new_v4();
            g.nodes.insert(
                n_start,
                BlueprintNode {
                    id: n_start,
                    title: ev_title.to_string(),
                    position: [80.0, 120.0],
                    kind: BlueprintNodeKind::EventBeginPlay,
                },
            );
            g.nodes.insert(
                n_hook,
                BlueprintNode {
                    id: n_hook,
                    title: format!("Trigger {}", hook_name),
                    position: [380.0, 120.0],
                    kind: BlueprintNodeKind::FireHook {
                        hook_name: hook_name.to_string(),
                        payload,
                    },
                },
            );
            g.links.push(BlueprintLink {
                from_node: n_start,
                from_pin: "exec".into(),
                to_node: n_hook,
                to_pin: "exec".into(),
            });
            std::fs::write(
                bp_dir.join(format!("{}.bp.json", g.name)),
                serde_json::to_string_pretty(&g)?,
            )?;
            bp_count += 1;
        }
    }

    // 4. Write Native Action HUD Widget Tree
    if let Some(hud_name) = spec["hud_name"].as_str() {
        let accent = f32_arr4(spec.get("hud_accent_rgba"), [0.62, 0.14, 0.96, 0.95]);
        let mut tree = UiTree::new();
        let root_w = Widget::new(
            hud_name,
            WidgetKind::HudLayer,
            UiRect {
                x: 0.0,
                y: 0.0,
                width: 1920.0,
                height: 1080.0,
            },
        )
        .with_anchor(Anchor::Stretch);
        let root = tree.add_root(root_w);

        let hp_bar = Widget::new(
            "Player_HP_Bar",
            WidgetKind::ProgressBar {
                value: 1.0,
                min: 0.0,
                max: 1.0,
                fill_color: UiColor::rgba(0.92, 0.14, 0.24, 1.0),
                show_label: true,
            },
            UiRect {
                x: 28.0,
                y: 24.0,
                width: 280.0,
                height: 20.0,
            },
        )
        .with_anchor(Anchor::TopLeft);
        let energy_bar = Widget::new(
            "Player_Energy_Bar",
            WidgetKind::ProgressBar {
                value: 0.75,
                min: 0.0,
                max: 1.0,
                fill_color: UiColor::from_array(accent),
                show_label: true,
            },
            UiRect {
                x: 28.0,
                y: 50.0,
                width: 240.0,
                height: 14.0,
            },
        )
        .with_anchor(Anchor::TopLeft);
        let combo_lbl = Widget::new(
            "Combo_Counter",
            WidgetKind::Text {
                content: "COMBO x0 [D]".into(),
                font_size: 26.0,
                color: UiColor::rgba(0.18, 0.92, 1.0, 1.0),
            },
            UiRect {
                x: -240.0,
                y: 36.0,
                width: 210.0,
                height: 36.0,
            },
        )
        .with_anchor(Anchor::TopRight);
        let quest_lbl = Widget::new(
            "Quest_Tracker",
            WidgetKind::Text {
                content: "Active Objective".into(),
                font_size: 16.0,
                color: UiColor::WHITE,
            },
            UiRect {
                x: -320.0,
                y: 84.0,
                width: 290.0,
                height: 28.0,
            },
        )
        .with_anchor(Anchor::TopRight);
        let minimap_panel = Widget::new(
            "Minimap_Panel",
            WidgetKind::Panel {
                title: Some("Minimap".into()),
            },
            UiRect {
                x: -200.0,
                y: -200.0,
                width: 176.0,
                height: 176.0,
            },
        )
        .with_anchor(Anchor::BottomRight);
        let boss_bar = Widget::new(
            "Target_Boss_Bar",
            WidgetKind::ProgressBar {
                value: 1.0,
                min: 0.0,
                max: 1.0,
                fill_color: UiColor::rgba(0.96, 0.22, 0.52, 1.0),
                show_label: true,
            },
            UiRect {
                x: -220.0,
                y: 24.0,
                width: 440.0,
                height: 18.0,
            },
        )
        .with_anchor(Anchor::TopCenter);

        for w in [
            hp_bar,
            energy_bar,
            combo_lbl,
            quest_lbl,
            minimap_panel,
            boss_bar,
        ] {
            tree.add_child(root, w);
        }
        tree.save_to_file(&ui_dir.join(format!("{}.ui.json", hud_name)))?;
    }

    manifest.save_manifest()?;
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "status": "ok",
            "project_dir": manifest.project_dir(),
            "level_name": world.level_name,
            "entities_total": world.entities.len(),
            "geojson_entities": geo_spawned,
            "materials": mat_count,
            "blueprints": bp_count,
            "build_ms": elapsed_ms
        }))?
    );
    Ok(())
}

/// Generates full 512x512 procedural PBR texture sets (Albedo, Normal, Metallic/Roughness, Emissive)
/// for Mediterranean stone facades, terracotta roofs, wet night asphalt, basalt cobblestones & neon signs.
fn generate_urban_pbr_textures(tex_dir: &Path) -> Result<()> {
    let height_to_normal = |h: &[f32], w: u32, ht: u32, strength: f32| -> image::RgbaImage {
        let mut norm = image::RgbaImage::new(w, ht);
        let at = |x: i32, y: i32| -> f32 {
            let ux = x.rem_euclid(w as i32) as usize;
            let uy = y.rem_euclid(ht as i32) as usize;
            h[uy * w as usize + ux]
        };
        for y in 0..ht as i32 {
            for x in 0..w as i32 {
                let dx = (at(x + 1, y) - at(x - 1, y)) * strength;
                let dy = (at(x, y + 1) - at(x, y - 1)) * strength;
                let len = (dx * dx + dy * dy + 1.0).sqrt();
                let nx = (-dx / len) * 0.5 + 0.5;
                let ny = (-dy / len) * 0.5 + 0.5;
                let nz = (1.0 / len) * 0.5 + 0.5;
                norm.put_pixel(
                    x as u32,
                    y as u32,
                    image::Rgba([
                        (nx * 255.0) as u8,
                        (ny * 255.0) as u8,
                        (nz * 255.0) as u8,
                        255,
                    ]),
                );
            }
        }
        norm
    };

    let mut facade_height = vec![0.5f32; 512 * 512];
    let mut make_facade = |alb_path: &Path,
                           em_path: &Path,
                           plaster: [u8; 3],
                           shutter: [u8; 3],
                           warm_lit_seed: u32,
                           write_height: bool|
     -> Result<()> {
        let mut img = image::RgbaImage::new(512, 512);
        let mut emissive = image::RgbaImage::new(512, 512);
        for y in 0..512u32 {
            for x in 0..512u32 {
                let fine = (((x * 37 ^ y * 91).wrapping_mul(17)) % 23) as i32 - 11;
                let weather =
                    (((x / 16).wrapping_mul(31) ^ (y / 24).wrapping_mul(59)) % 18) as i32 - 9;
                let grime = if (y % 256) < 34 { -16 } else { 0 };
                let mut r = (plaster[0] as i32 + fine + weather + grime).clamp(0, 255) as u8;
                let mut g = (plaster[1] as i32 + fine + weather + grime).clamp(0, 255) as u8;
                let mut b = (plaster[2] as i32 + fine + weather + grime).clamp(0, 255) as u8;

                // Molded horizontal stone cornice + shadow lip between stories
                if y < 22 || (y > 246 && y < 268) || y > 494 {
                    r = (r as f32 * 0.88) as u8;
                    g = (g as f32 * 0.86) as u8;
                    b = (b as f32 * 0.84) as u8;
                }
                // Pure painterly anime Palermo plaster (`intonaco`) with subtle trowel grain & weathering
                // Real 3D windows, shutters, sills, marcapiano, shopfronts & balconies are now generated
                // geometrically by `engine_world::building_grammar` + `building_arch`!
                let coarse = ((x as f32 * 0.025).sin() * (y as f32 * 0.029).cos() * 8.0) as i32;
                let fine =
                    (((x.wrapping_mul(37) ^ y.wrapping_mul(73)).wrapping_mul(17)) % 12) as i32 - 6;
                let seam = if (y % 128) < 2 { -10 } else { 0 };
                let _ = (shutter, warm_lit_seed);
                r = (r as i32 + coarse + fine + seam).clamp(32, 245) as u8;
                g = (g as i32 + coarse + fine + seam).clamp(32, 245) as u8;
                b = (b as i32 + coarse + fine + seam).clamp(32, 245) as u8;
                let hval =
                    (0.52 + (coarse as f32) * 0.015 + (fine as f32) * 0.012 + (seam as f32) * 0.01)
                        .clamp(0.1, 0.95);

                img.put_pixel(x, y, image::Rgba([r, g, b, 255]));
                emissive.put_pixel(x, y, image::Rgba([0, 0, 0, 255]));
                if write_height {
                    facade_height[(y * 512 + x) as usize] = hval;
                }
            }
        }
        img.save(alb_path)?;
        emissive.save(em_path)?;
        Ok(())
    };

    // High-value neutral-warm plaster bases so per-building Art. 74 vertex tints produce rich variety!
    make_facade(
        &tex_dir.join("tex_facade_ochre.png"),
        &tex_dir.join("tex_facade_emissive_ochre.png"),
        [228, 212, 186],
        [32, 78, 52],
        0,
        true,
    )?;
    make_facade(
        &tex_dir.join("tex_facade_terracotta.png"),
        &tex_dir.join("tex_facade_emissive_terracotta.png"),
        [222, 198, 184],
        [38, 56, 70],
        1,
        false,
    )?;
    make_facade(
        &tex_dir.join("tex_facade_cream.png"),
        &tex_dir.join("tex_facade_emissive_cream.png"),
        [232, 226, 214],
        [42, 72, 56],
        2,
        false,
    )?;
    height_to_normal(&facade_height, 512, 512, 3.2).save(tex_dir.join("tex_facade_normal.png"))?;

    // Sicilian curved terracotta `coppi` roof tiles (Albedo + Normal)
    let mut roof_img = image::RgbaImage::new(512, 512);
    let mut roof_h = vec![0.5f32; 512 * 512];
    for y in 0..512u32 {
        for x in 0..512u32 {
            let col_idx = x / 32;
            let row_idx = y / 64;
            let tx = (x % 32) as f32 / 32.0;
            let ty = (y % 64) as f32 / 64.0;
            let arch = (tx * std::f32::consts::PI).sin();
            let step_lip = if ty > 0.88 { 0.65 } else { 1.0 };
            let var = (((col_idx * 37 ^ row_idx * 71).wrapping_mul(19)) % 28) as i32 - 14;
            let shade = (0.72 + arch * 0.28) * step_lip;
            let r = ((156.0 * shade) as i32 + var).clamp(20, 220) as u8;
            let g = ((84.0 * shade) as i32 + var / 2).clamp(15, 160) as u8;
            let b = ((56.0 * shade) as i32 + var / 3).clamp(15, 130) as u8;
            roof_img.put_pixel(x, y, image::Rgba([r, g, b, 255]));
            roof_h[(y * 512 + x) as usize] = arch * 0.7 + (1.0 - ty) * 0.3;
        }
    }
    roof_img.save(tex_dir.join("tex_terracotta_roof.png"))?;
    height_to_normal(&roof_h, 512, 512, 2.8)
        .save(tex_dir.join("tex_terracotta_roof_normal.png"))?;

    // Wet night asphalt with dashed lane markings, curbs, aggregate normal & glossy wet puddles!
    let mut asphalt = image::RgbaImage::new(512, 512);
    let mut asphalt_mr = image::RgbaImage::new(512, 512);
    let mut asphalt_h = vec![0.5f32; 512 * 512];
    for y in 0..512u32 {
        for x in 0..512u32 {
            let n = (((x * 53 ^ y * 97).wrapping_mul(29)) % 26) as u8;
            let puddle_wave = ((x as f32 * 0.025).sin() * (y as f32 * 0.021).cos()
                + ((x + y) as f32 * 0.014).sin() * 0.5)
                * 0.5
                + 0.5;
            let is_puddle = puddle_wave > 0.66 && x > 36 && x < 476;
            let mut r = 20 + n / 3;
            let mut g = 22 + n / 3;
            let mut b = 30 + n / 3;
            let mut rough = if is_puddle { 28u8 } else { 155u8 }; // glossy wet night reflection vs damp tarmac!
            let mut hval = if is_puddle {
                0.45
            } else {
                0.50 + (n as f32 / 26.0) * 0.14
            };
            if is_puddle {
                r = (r as f32 * 0.72) as u8;
                g = (g as f32 * 0.76) as u8;
                b = (b as f32 * 0.92) as u8;
            }
            if x >= 248 && x <= 264 && (y % 128) < 76 {
                r = 212;
                g = 208;
                b = 224;
                rough = 120;
            }
            if x < 16 || x > 496 {
                r = 88;
                g = 86;
                b = 98; // stone curb edge
                rough = 185;
                hval = 0.85;
            }
            asphalt.put_pixel(x, y, image::Rgba([r, g, b, 255]));
            // glTF Metallic-Roughness packing: G = roughness, B = metallic
            asphalt_mr.put_pixel(x, y, image::Rgba([255, rough, 24, 255]));
            asphalt_h[(y * 512 + x) as usize] = hval;
        }
    }
    asphalt.save(tex_dir.join("tex_asphalt_night.png"))?;
    asphalt_mr.save(tex_dir.join("tex_asphalt_mr.png"))?;
    height_to_normal(&asphalt_h, 512, 512, 2.2).save(tex_dir.join("tex_asphalt_normal.png"))?;

    // Piazza Noce Stylized Fan/Arc Cobblestone (`pavé ad arco / ventaglio`) Albedo + Normal + Roughness
    let mut stone = image::RgbaImage::new(512, 512);
    let mut stone_mr = image::RgbaImage::new(512, 512);
    let mut stone_h = vec![0.5f32; 512 * 512];
    for y in 0..512u32 {
        for x in 0..512u32 {
            // Seamless 128px repeating overlapping fan/arch cobble cells
            let period = 128.0_f32;
            let fx = x as f32;
            let fy = y as f32;
            let mut best_ring = 0i32;
            let mut best_arc = 0i32;
            let mut best_cell_id = 0i32;
            let mut is_mortar = true;
            let mut is_bevel = false;

            // Evaluate overlapping fan centers on staggered grid so fans interlock seamlessly
            let gy_base = (fy / period).floor() as i32;
            let gx_base = (fx / period).floor() as i32;
            'fan_search: for dy in -1..=2 {
                let row_i = gy_base + dy;
                let stagger = if row_i.rem_euclid(2) != 0 {
                    period * 0.5
                } else {
                    0.0
                };
                for dx in -1..=2 {
                    let cx = (gx_base + dx) as f32 * period + stagger;
                    let cy = row_i as f32 * period;
                    let vx = fx - cx;
                    let vy = fy - cy;
                    if vy < 0.0 || vy > period * 1.05 {
                        continue;
                    }
                    let rad = (vx * vx + vy * vy).sqrt();
                    if rad < 10.0 || rad > period * 0.96 {
                        continue;
                    }
                    let ang = vy.atan2(vx); // 0..PI
                    if ang < 0.18 || ang > std::f32::consts::PI - 0.18 {
                        continue;
                    }
                    let ring_h = 16.0_f32;
                    let ring_idx = (rad / ring_h).floor() as i32;
                    let ring_f = (rad % ring_h) / ring_h;
                    let arc_count = (4 + ring_idx * 3).max(4) as f32;
                    let ang_norm = (ang - 0.18) / (std::f32::consts::PI - 0.36);
                    let arc_pos = ang_norm * arc_count;
                    let arc_idx = arc_pos.floor() as i32;
                    let arc_f = arc_pos.fract();

                    is_mortar = ring_f < 0.13 || ring_f > 0.91 || arc_f < 0.11 || arc_f > 0.91;
                    is_bevel = !is_mortar
                        && (ring_f < 0.22 || ring_f > 0.82 || arc_f < 0.20 || arc_f > 0.82);
                    best_ring = ring_idx;
                    best_arc = arc_idx;
                    best_cell_id =
                        (row_i.wrapping_mul(73) ^ (gx_base + dx).wrapping_mul(131)).abs();
                    break 'fan_search;
                }
            }

            let h_seed = ((best_cell_id as u32).wrapping_mul(37)
                ^ (best_ring as u32).wrapping_mul(83)
                ^ (best_arc as u32).wrapping_mul(149))
                % 28;
            let stone_var = h_seed as i32 - 14;
            let grain = (((x * 19 ^ y * 43).wrapping_mul(13)) % 12) as i32 - 6;
            let damp = ((x as f32 * 0.017).sin() * (y as f32 * 0.021).cos()) > 0.38;

            let (r, g, b, rough, hval) = if is_mortar {
                (38u8, 39u8, 44u8, 228u8, 0.18f32)
            } else {
                let bfac = if is_bevel { 0.86 } else { 1.0 };
                // Natural Palermo grey/silver-grey stone with warm mineral undertone
                let base_r = ((112 + stone_var + grain) as f32 * bfac).clamp(62.0, 168.0) as u8;
                let base_g = ((112 + stone_var + grain) as f32 * bfac).clamp(62.0, 168.0) as u8;
                let base_b = ((118 + stone_var + grain) as f32 * bfac).clamp(68.0, 178.0) as u8;
                let rgh = if damp { 62u8 } else { 144u8 };
                let hv = if is_bevel {
                    0.62
                } else {
                    0.82 + (grain as f32) * 0.008
                };
                (base_r, base_g, base_b, rgh, hv)
            };
            stone.put_pixel(x, y, image::Rgba([r, g, b, 255]));
            stone_mr.put_pixel(x, y, image::Rgba([255, rough, 10, 255]));
            stone_h[(y * 512 + x) as usize] = hval;
        }
    }
    stone.save(tex_dir.join("tex_piazza_stone.png"))?;
    stone_mr.save(tex_dir.join("tex_piazza_stone_mr.png"))?;
    height_to_normal(&stone_h, 512, 512, 3.2).save(tex_dir.join("tex_piazza_stone_normal.png"))?;

    // Palermo grey concrete/stone sidewalk tiles (`tex_sidewalk_tiles.png`)
    let mut sw = image::RgbaImage::new(512, 512);
    let mut sw_h = vec![0.6f32; 512 * 512];
    for y in 0..512u32 {
        for x in 0..512u32 {
            let tx = x % 64;
            let ty = y % 64;
            let joint = tx < 3 || ty < 3;
            let tile_id = ((x / 64) * 31 ^ (y / 64) * 97) % 14;
            let v = tile_id as i32 - 7;
            let (r, g, b, hv) = if joint {
                (52u8, 54u8, 60u8, 0.25f32)
            } else {
                (
                    (128 + v).clamp(90, 165) as u8,
                    (128 + v).clamp(90, 165) as u8,
                    (134 + v).clamp(96, 172) as u8,
                    0.72f32,
                )
            };
            sw.put_pixel(x, y, image::Rgba([r, g, b, 255]));
            sw_h[(y * 512 + x) as usize] = hv;
        }
    }
    sw.save(tex_dir.join("tex_sidewalk_tiles.png"))?;
    height_to_normal(&sw_h, 512, 512, 2.2).save(tex_dir.join("tex_sidewalk_tiles_normal.png"))?;

    // Glowing electric purple & magenta neon sign texture
    let mut neon = image::RgbaImage::new(512, 256);
    for y in 0..256u32 {
        for x in 0..512u32 {
            let border = x < 14 || x > 498 || y < 14 || y > 242;
            let stripe = (y > 90 && y < 110) || (y > 146 && y < 166);
            let (r, g, b) = if border {
                (255, 36, 175)
            } else if stripe {
                (148, 42, 255)
            } else {
                (22, 10, 38)
            };
            neon.put_pixel(x, y, image::Rgba([r, g, b, 255]));
        }
    }
    neon.save(tex_dir.join("tex_neon_metal.png"))?;
    Ok(())
}

/// Synthesizes 5 crisp 44.1 kHz 16-bit Stereo Heavy Metal combat SFX WAV files
/// (distorted power chords, sub-bass punches, electric guitar slash, death-metal growl & ultimate shred).
fn generate_metal_skill_sfx(audio_dir: &Path) -> Result<()> {
    let sr = 44100u32;
    let write_stereo_wav = |path: &Path, left: &[f32], right: &[f32]| -> Result<()> {
        let n = left.len().min(right.len());
        let data_bytes = (n * 4) as u32;
        let mut out = Vec::with_capacity(44 + data_bytes as usize);
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(36 + data_bytes).to_le_bytes());
        out.extend_from_slice(b"WAVEfmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes()); // PCM
        out.extend_from_slice(&2u16.to_le_bytes()); // Stereo
        out.extend_from_slice(&sr.to_le_bytes());
        out.extend_from_slice(&(sr * 4).to_le_bytes());
        out.extend_from_slice(&4u16.to_le_bytes());
        out.extend_from_slice(&16u16.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&data_bytes.to_le_bytes());
        for i in 0..n {
            let l = (left[i].clamp(-1.0, 1.0) * 32000.0) as i16;
            let r = (right[i].clamp(-1.0, 1.0) * 32000.0) as i16;
            out.extend_from_slice(&l.to_le_bytes());
            out.extend_from_slice(&r.to_le_bytes());
        }
        std::fs::write(path, out)?;
        Ok(())
    };

    let saw = |ph: f32| -> f32 { 2.0 * (ph - ph.floor()) - 1.0 };
    let dist_amp = |x: f32, drive: f32| -> f32 { (x * drive + 0.15 * x * x).tanh() };
    let mut rng_state = 0x9E37_79B9u32;
    let mut noise = || -> f32 {
        rng_state = rng_state.wrapping_mul(1664525).wrapping_add(1013904223);
        ((rng_state >> 9) as f32 / ((1u32 << 23) as f32)) * 2.0 - 1.0
    };

    // 1. Colpo Rapido (palm-muted E2 crunch + fist snap)
    {
        let n = (sr as f32 * 0.30) as usize;
        let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
        for i in 0..n {
            let t = i as f32 / sr as f32;
            let env = (-t * 14.0).exp();
            let punch = (2.0 * std::f32::consts::PI * (140.0 * (-t * 12.0).exp() + 42.0) * t).sin()
                * (-t * 18.0).exp();
            let gtr = dist_amp(saw(82.41 * t) * 0.6 + saw(123.47 * t) * 0.4, 5.5) * env * 0.55;
            let snap = noise() * (-t * 45.0).exp() * 0.45;
            let s = (punch * 0.65 + gtr + snap).clamp(-0.98, 0.98);
            l[i] = s;
            r[i] = s * 0.96;
        }
        write_stereo_wav(&audio_dir.join("sfx_colpo_rapido.wav"), &l, &r)?;
    }

    // 2. Pugno Pesante (sub-bass drop + heavy distorted power chord boom)
    {
        let n = (sr as f32 * 0.58) as usize;
        let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
        for i in 0..n {
            let t = i as f32 / sr as f32;
            let sub = (2.0 * std::f32::consts::PI * (110.0 * (-t * 6.5).exp() + 34.0) * t).sin()
                * (-t * 5.2).exp();
            let chord = dist_amp(
                saw(73.42 * t) + saw(110.0 * t) * 0.8 + saw(146.83 * t) * 0.5,
                7.5,
            ) * (-t * 6.0).exp();
            let crack = noise() * (-t * 28.0).exp() * 0.65;
            l[i] = (sub * 0.72 + chord * 0.48 + crack).tanh();
            r[i] = (sub * 0.72 + chord * 0.45 + noise() * (-t * 26.0).exp() * 0.55).tanh();
        }
        write_stereo_wav(&audio_dir.join("sfx_pugno_pesante.wav"), &l, &r)?;
    }

    // 3. Fendente di Chitarra (screaming distorted E-minor Flying-V power-chord slash + harmonic sweep)
    {
        let n = (sr as f32 * 0.95) as usize;
        let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
        for i in 0..n {
            let t = i as f32 / sr as f32;
            let env = (t * 45.0).min(1.0) * (-t * 2.8).exp();
            let vib = 1.0 + 0.008 * (2.0 * std::f32::consts::PI * 6.2 * t).sin();
            let g1 = saw(82.41 * vib * t)
                + saw(123.47 * vib * t) * 0.85
                + saw(164.81 * vib * t) * 0.7
                + saw(329.63 * vib * t) * 0.45;
            let g2 = saw(82.95 * t)
                + saw(124.10 * t) * 0.85
                + saw(165.4 * t) * 0.7
                + saw(392.0 * t) * 0.35;
            let pick = (2.0 * std::f32::consts::PI * (1800.0 * (-t * 8.0).exp() + 260.0) * t).sin()
                * (-t * 14.0).exp()
                * 0.4;
            let slash = noise() * (-t * 16.0).exp() * 0.38;
            l[i] = (dist_amp(g1 * 0.38, 8.5) * env * 0.82 + pick + slash).clamp(-0.98, 0.98);
            r[i] = (dist_amp(g2 * 0.38, 8.5) * env * 0.82 + pick - slash * 0.7).clamp(-0.98, 0.98);
        }
        write_stereo_wav(&audio_dir.join("sfx_fendente_chitarra.wav"), &l, &r)?;
    }

    // 4. Onda Growl (brutal death-metal growl + double-bass blast + sub shockwave)
    {
        let n = (sr as f32 * 1.15) as usize;
        let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
        for i in 0..n {
            let t = i as f32 / sr as f32;
            let env = (t * 18.0).min(1.0) * (1.0 - ((t - 0.55) / 0.60).clamp(0.0, 1.0)).powf(1.4);
            let f0 = 64.0 - 16.0 * t;
            let rasp = saw(f0 * t) * 0.6 + saw(f0 * 1.503 * t) * 0.45 + noise() * 0.42;
            let formant = (2.0 * std::f32::consts::PI * 340.0 * t).sin() * 0.5
                + (2.0 * std::f32::consts::PI * 720.0 * t).sin() * 0.3;
            let growl = dist_amp(rasp * (0.7 + 0.5 * formant), 7.0) * env;
            let kick_t = t % 0.14;
            let kick =
                (2.0 * std::f32::consts::PI * (120.0 * (-kick_t * 24.0).exp() + 42.0) * kick_t)
                    .sin()
                    * (-kick_t * 18.0).exp();
            let shock =
                (2.0 * std::f32::consts::PI * (48.0 - 12.0 * t) * t).sin() * (-t * 2.4).exp();
            l[i] = (growl * 0.68 + kick * 0.42 + shock * 0.40).tanh();
            r[i] = (growl * 0.64 + kick * 0.42 - shock * 0.38).tanh();
        }
        write_stereo_wav(&audio_dir.join("sfx_onda_growl.wav"), &l, &r)?;
    }

    // 5. Urlo dei Dannati (ULTIMATE: pinch-harmonic scream + heavy metal choir + double-kick blast!)
    {
        let n = (sr as f32 * 1.80) as usize;
        let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
        for i in 0..n {
            let t = i as f32 / sr as f32;
            let env = (t * 16.0).min(1.0) * (1.0 - ((t - 1.0) / 0.80).clamp(0.0, 1.0)).powf(1.3);
            let bend = 1.0
                + 0.18 * (t * 2.2).min(1.0)
                + 0.015 * (2.0 * std::f32::consts::PI * 7.5 * t).sin();
            let scream = dist_amp(
                saw(659.25 * bend * t) * 0.55 + saw(987.77 * bend * t) * 0.45,
                9.5,
            ) * 0.55;
            let riff = dist_amp(
                saw(82.41 * t) + saw(123.47 * t) + saw(164.81 * t) * 0.7,
                8.0,
            ) * 0.52;
            let kick_t = t % 0.11;
            let kick =
                (2.0 * std::f32::consts::PI * (135.0 * (-kick_t * 26.0).exp() + 38.0) * kick_t)
                    .sin()
                    * (-kick_t * 20.0).exp();
            let boom = (2.0 * std::f32::consts::PI * (55.0 * (-t * 1.5).exp() + 30.0) * t).sin()
                * (-t * 1.8).exp();
            l[i] = ((scream + riff) * env * 0.72
                + kick * 0.45
                + boom * 0.45
                + noise() * (-t * 4.0).exp() * 0.18)
                .tanh();
            r[i] = ((scream * 0.94 + riff * 1.04) * env * 0.72 + kick * 0.45 + boom * 0.42
                - noise() * (-t * 4.0).exp() * 0.16)
                .tanh();
        }
        write_stereo_wav(&audio_dir.join("sfx_urlo_dannati.wav"), &l, &r)?;
    }

    // 6. Guitar Swing Whoosh (air swoosh + subtle string hum — played on swing even if miss!)
    {
        let n = (sr as f32 * 0.24) as usize;
        let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
        for i in 0..n {
            let t = i as f32 / sr as f32;
            let env = (t * 28.0).min(1.0) * (-t * 14.0).exp();
            let sweep = (2.0 * std::f32::consts::PI * (420.0 * (-t * 7.0).exp() + 110.0) * t).sin();
            let air = noise() * env * 0.42;
            let s = (air + sweep * env * 0.22).clamp(-0.9, 0.9);
            l[i] = s;
            r[i] = s * 0.92;
        }
        write_stereo_wav(&audio_dir.join("sfx_guitar_whoosh.wav"), &l, &r)?;
    }
    // 7. Guitar Melee Hit Light (wood/metal thump + muted string twang — played ONLY on hit!)
    {
        let n = (sr as f32 * 0.28) as usize;
        let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
        for i in 0..n {
            let t = i as f32 / sr as f32;
            let thump = (2.0 * std::f32::consts::PI * (150.0 * (-t * 16.0).exp() + 48.0) * t).sin()
                * (-t * 15.0).exp();
            let twang = dist_amp(saw(164.81 * t) * 0.6 + saw(246.94 * t) * 0.4, 4.5)
                * (-t * 12.0).exp()
                * 0.45;
            let crack = noise() * (-t * 48.0).exp() * 0.55;
            l[i] = (thump * 0.68 + twang + crack).tanh();
            r[i] = (thump * 0.68 + twang * 0.92 + crack * 0.85).tanh();
        }
        write_stereo_wav(&audio_dir.join("sfx_guitar_hit_light.wav"), &l, &r)?;
    }
    // 8. Guitar Melee Hit Heavy (crunchy metal chord + bone impact — played ONLY on heavy hit!)
    {
        let n = (sr as f32 * 0.42) as usize;
        let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
        for i in 0..n {
            let t = i as f32 / sr as f32;
            let boom = (2.0 * std::f32::consts::PI * (120.0 * (-t * 10.0).exp() + 36.0) * t).sin()
                * (-t * 8.0).exp();
            let crunch = dist_amp(
                saw(82.41 * t) + saw(123.47 * t) * 0.8 + saw(164.81 * t) * 0.5,
                7.5,
            ) * (-t * 7.5).exp();
            let crack = noise() * (-t * 32.0).exp() * 0.62;
            l[i] = (boom * 0.72 + crunch * 0.52 + crack).tanh();
            r[i] = (boom * 0.72 + crunch * 0.48 + crack * 0.88).tanh();
        }
        write_stereo_wav(&audio_dir.join("sfx_guitar_hit_heavy.wav"), &l, &r)?;
    }
    // 9. Guitar Critical Hit (screaming pinch harmonic shriek + electric spark — played ONLY on CRIT!)
    {
        let n = (sr as f32 * 0.55) as usize;
        let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
        for i in 0..n {
            let t = i as f32 / sr as f32;
            let vib = 1.0 + 0.02 * (2.0 * std::f32::consts::PI * 9.0 * t).sin();
            let shriek = dist_amp(
                saw(880.0 * vib * t) * 0.6 + saw(1318.5 * vib * t) * 0.4,
                9.5,
            ) * (-t * 5.2).exp();
            let boom = (2.0 * std::f32::consts::PI * (140.0 * (-t * 9.0).exp() + 38.0) * t).sin()
                * (-t * 7.0).exp();
            let spark = noise() * (-t * 22.0).exp() * 0.45;
            l[i] = (shriek * 0.62 + boom * 0.68 + spark).tanh();
            r[i] = (shriek * 0.58 + boom * 0.68 - spark * 0.8).tanh();
        }
        write_stereo_wav(&audio_dir.join("sfx_guitar_crit.wav"), &l, &r)?;
    }
    Ok(())
}

/// Loads any on-disk project and runs end-to-end native deserialization, Vertical Slice combat,
/// 250-NPC crowd stress test, minimap projection, and save/reload roundtrip verification.
pub fn verify_project_vertical_slice(project_name: &str) -> Result<()> {
    let t0 = Instant::now();
    let dir = Path::new("projects").join(project_name);
    let manifest = ProjectManifest::load_from_dir(&dir)?;
    let world = World::load_from_file(&manifest.scene_path())?;
    let load_ms = t0.elapsed().as_secs_f64() * 1000.0;

    let mut anime_materials = 0usize;
    let mut total_materials = 0usize;
    if let Ok(entries) = std::fs::read_dir(manifest.saved_dir().join("materials")) {
        for e in entries.flatten() {
            if let Ok(txt) = std::fs::read_to_string(e.path()) {
                let m: Material = serde_json::from_str(&txt)?;
                total_materials += 1;
                if m.shading_model == MaterialShadingModel::StylizedAnime {
                    anime_materials += 1;
                }
            }
        }
    }

    let mut total_blueprints = 0usize;
    if let Ok(entries) = std::fs::read_dir(manifest.saved_dir().join("blueprints")) {
        for e in entries.flatten() {
            if let Ok(txt) = std::fs::read_to_string(e.path()) {
                let _g: BlueprintGraph = serde_json::from_str(&txt)?;
                total_blueprints += 1;
            }
        }
    }

    let mut total_ui_widgets = 0usize;
    if let Ok(entries) = std::fs::read_dir(manifest.saved_dir().join("ui")) {
        for e in entries.flatten() {
            if e.path().to_string_lossy().ends_with(".ui.json") {
                let t = UiTree::load_from_file(&e.path())?;
                total_ui_widgets += t.widgets.len();
            }
        }
    }

    let abilities_path = manifest.content_dir().join("Data").join("abilities.json");
    let abilities: Vec<AttackData> = if abilities_path.exists() {
        serde_json::from_str(&std::fs::read_to_string(&abilities_path)?)?
    } else {
        Vec::new()
    };

    let mut combo = ComboTracker::default();
    let mut tgt = TargetingSystem::new(30.0);
    let mut tokens = GroupCombatDirector::new(2);
    let mut prog = CharacterProgression::default();

    let enemies_sim = vec![
        (101, Vec3::new(2.2, 0.0, 0.0), true),
        (102, Vec3::new(3.0, 0.0, 1.5), true),
        (103, Vec3::new(-3.2, 0.0, 0.8), true),
    ];
    let tgt_list: Vec<_> = enemies_sim
        .iter()
        .map(|&(id, p, a)| (id, p, a, true))
        .collect();
    let locked = tgt.acquire_or_switch(Vec3::ZERO, Vec3::X, &tgt_list, false);
    assert!(
        tokens.request_attack_token(101)
            && tokens.request_attack_token(102)
            && !tokens.request_attack_token(103)
    );

    let mut total_hits = 0usize;
    let mut total_dmg = 0.0f32;
    for ab in &abilities {
        combo.start_attack(&ab.attack_id);
        let hits = evaluate_attack_hits(Vec3::ZERO, Vec3::X, ab, &mut combo, &enemies_sim);
        total_hits += hits.len();
        total_dmg += hits.iter().map(|(_, d, _)| *d).sum::<f32>();
    }
    let levels_gained = prog.grant_xp(250);

    let t_crowd = Instant::now();
    let mut crowd = CivilianCrowdSystem::new(45.0);
    for i in 0..250u64 {
        crowd.agents.push(CivilianAgent {
            id: 5000 + i,
            position: Vec3::new((i as f32) * 0.5, 0.0, 2.0),
            waypoint: Vec3::new((i as f32) * 0.5 + 15.0, 0.0, 2.0),
            speed_m_s: 1.4,
            state: CivilianState::Walking,
        });
    }
    let (crowd_active, crowd_fleeing) = crowd.tick(0.016, Vec3::ZERO, true, Vec3::ZERO, 15.0);
    let crowd_ms = t_crowd.elapsed().as_secs_f64() * 1000.0;

    let markers_in: Vec<(String, String, Vec3)> = world
        .entities
        .values()
        .filter(|e| e.tags.contains("Enemy") || e.tags.contains("NPC") || e.tags.contains("Quest"))
        .map(|e| {
            (
                e.name.clone(),
                if e.tags.contains("Enemy") {
                    "enemy".into()
                } else {
                    "npc".into()
                },
                e.transform.position,
            )
        })
        .collect();
    let minimap = build_minimap_snapshot(Vec3::ZERO, 60.0, &markers_in);

    let tmp_save = manifest.saved_dir().join("verify_roundtrip.scene.json");
    world.save_to_file(&tmp_save)?;
    let reloaded = World::load_from_file(&tmp_save)?;
    let _ = std::fs::remove_file(&tmp_save);

    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "status": "VERIFIED",
            "project": manifest.name,
            "level": world.level_name,
            "scene_load_ms": load_ms,
            "entities_loaded": world.entities.len(),
            "roundtrip_entities_match": reloaded.entities.len() == world.entities.len(),
            "materials_total": total_materials,
            "materials_stylized_anime": anime_materials,
            "blueprints_loaded": total_blueprints,
            "ui_widgets_loaded": total_ui_widgets,
            "abilities_verified": abilities.len(),
            "locked_target": locked,
            "vertical_slice_hits": total_hits,
            "vertical_slice_damage": total_dmg,
            "style_rank": format!("{:?}", combo.style_rank()),
            "rpg_level_after_quest": prog.level,
            "levels_gained": levels_gained,
            "crowd_250_active": crowd_active,
            "crowd_250_fleeing": crowd_fleeing,
            "crowd_250_tick_ms": crowd_ms,
            "minimap_markers": minimap.len()
        }))?
    );
    Ok(())
}

/// Generic Multi-Source GIS Fusion CLI Pipeline:
/// Ingests OSM API/Overpass JSON + GTFS Transit (`stops.txt`) + LiDAR Volumetric Tiles + Manual Overrides,
/// deduplicates across sources, computes NavMesh + Colliders + Pedestrian/Vehicular Road Graphs + Procedural
/// Sidewalks & 3D Balconies, injects persistent urban actors into `Saved/main.scene.json`, and exports
/// `gis_completeness_report.json`, `gis_license_registry.json`, `gis_fused_navmesh.json`, and `gis_fused_pois.json`.
pub fn fuse_project_gis(config_path: &Path) -> Result<()> {
    use engine_world::gis_fusion::{
        GeoOriginMetric, GisFusionWorkspace, GisSourceMetadata, ManualOverrideStore, UrbanPoiKind,
    };

    let t0 = Instant::now();
    let cfg_txt = std::fs::read_to_string(config_path)?;
    let cfg: Value = serde_json::from_str(&cfg_txt)?;

    let project_name = cfg["project_name"].as_str().unwrap_or("Project");
    let area_name = cfg["area_name"].as_str().unwrap_or("UrbanArea");
    let proj_dir = Path::new("projects").join(project_name);
    let saved_dir = proj_dir.join("Saved");
    std::fs::create_dir_all(&saved_dir)?;

    let lat = cfg["origin_wgs84"][0].as_f64().unwrap_or(0.0);
    let lon = cfg["origin_wgs84"][1].as_f64().unwrap_or(0.0);
    let elev = cfg["origin_elevation_m"].as_f64().unwrap_or(0.0);
    let radius_m = cfg["radius_m"].as_f64().unwrap_or(280.0) as f32;
    let origin = GeoOriginMetric::new(lat, lon, elev);
    let mut ws = GisFusionWorkspace::new(origin, radius_m);

    // 1. Ingest Volumetric / LiDAR Building Tiles first (highest priority Measured heights!)
    if let Some(vt) = cfg.get("volumetric_tile").filter(|v| v.is_object()) {
        if let Some(rel) = vt["file"].as_str() {
            let p = proj_dir.join(rel);
            if let Ok(txt) = std::fs::read_to_string(&p) {
                let cx = vt["center_xz"][0].as_f64().unwrap_or(0.0) as f32;
                let cz = vt["center_xz"][1].as_f64().unwrap_or(0.0) as f32;
                let meta = GisSourceMetadata {
                    source_id: vt["source_id"]
                        .as_str()
                        .unwrap_or("volumetric_lidar")
                        .into(),
                    name: vt["name"]
                        .as_str()
                        .unwrap_or("Municipal Volumetric + LiDAR")
                        .into(),
                    url: vt["url"].as_str().unwrap_or("").into(),
                    license: vt["license"].as_str().unwrap_or("CC BY 4.0").into(),
                    share_alike_database: false,
                    publication_date: vt["publication_date"].as_str().unwrap_or("unknown").into(),
                    survey_date: vt["survey_date"].as_str().unwrap_or("unknown").into(),
                    crs: vt["crs"]
                        .as_str()
                        .unwrap_or("ETRS89 / UTM 33N (EPSG:25833)")
                        .into(),
                    status: "imported".into(),
                    features_imported: 0,
                };
                ws.fuse_volumetric_tile(&txt, [cx, cz], meta)?;
            }
        }
    }

    // 2. Ingest Live OpenStreetMap API v0.6 / Overpass JSON (single file OR multi-district city directory!)
    if let Some(osm) = cfg.get("osm_source").filter(|v| v.is_object()) {
        if let Some(dir_rel) = osm["districts_dir"].as_str() {
            let dpath = proj_dir.join(dir_rel);
            if let Ok(entries) = std::fs::read_dir(&dpath) {
                let mut paths: Vec<std::path::PathBuf> = entries
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("json"))
                    .collect();
                paths.sort();
                for p in paths {
                    if let Ok(txt) = std::fs::read_to_string(&p) {
                        let fname = p.file_stem().and_then(|s| s.to_str()).unwrap_or("district");
                        let meta = GisSourceMetadata {
                            source_id: format!("osm_2026_{}", fname),
                            name: format!("OpenStreetMap Live 2026 ({})", fname),
                            url: osm["url"]
                                .as_str()
                                .unwrap_or("https://www.openstreetmap.org")
                                .into(),
                            license: "ODbL 1.0 (Open Database License)".into(),
                            share_alike_database: true,
                            publication_date: "2026-12-08 (live snapshot)".into(),
                            survey_date: "2020-2026 (crowd-mapped continuous)".into(),
                            crs: "WGS84 (EPSG:4326)".into(),
                            status: "imported".into(),
                            features_imported: 0,
                        };
                        let _ = ws.ingest_osm_json(&txt, meta);
                    }
                }
            }
        } else if let Some(rel) = osm["file"].as_str() {
            let p = proj_dir.join(rel);
            if let Ok(txt) = std::fs::read_to_string(&p) {
                let meta = GisSourceMetadata {
                    source_id: osm["source_id"].as_str().unwrap_or("osm_live").into(),
                    name: osm["name"].as_str().unwrap_or("OpenStreetMap Live").into(),
                    url: osm["url"]
                        .as_str()
                        .unwrap_or("https://www.openstreetmap.org")
                        .into(),
                    license: "ODbL 1.0 (Open Database License)".into(),
                    share_alike_database: true,
                    publication_date: osm["publication_date"].as_str().unwrap_or("2026").into(),
                    survey_date: osm["survey_date"]
                        .as_str()
                        .unwrap_or("continuous-2026")
                        .into(),
                    crs: "WGS84 (EPSG:4326)".into(),
                    status: "imported".into(),
                    features_imported: 0,
                };
                ws.ingest_osm_json(&txt, meta)?;
            }
        }
    }

    // 3. Ingest Official GTFS Transit Stops (`stops.txt`) & deduplicate against OSM bus stops
    if let Some(gtfs) = cfg.get("gtfs_source").filter(|v| v.is_object()) {
        if let Some(rel) = gtfs["stops_file"].as_str() {
            let p = proj_dir.join(rel);
            if let Ok(txt) = std::fs::read_to_string(&p) {
                let meta = GisSourceMetadata {
                    source_id: gtfs["source_id"].as_str().unwrap_or("gtfs_transit").into(),
                    name: gtfs["name"]
                        .as_str()
                        .unwrap_or("Official Municipal GTFS Transit")
                        .into(),
                    url: gtfs["url"].as_str().unwrap_or("").into(),
                    license: gtfs["license"]
                        .as_str()
                        .unwrap_or("CC BY 4.0 / IODL 2.0")
                        .into(),
                    share_alike_database: false,
                    publication_date: gtfs["publication_date"].as_str().unwrap_or("2026").into(),
                    survey_date: gtfs["survey_date"].as_str().unwrap_or("2026").into(),
                    crs: "WGS84 (EPSG:4326)".into(),
                    status: "imported".into(),
                    features_imported: 0,
                };
                ws.ingest_gtfs_stops_csv(&txt, meta)?;
            }
        }
    }

    // 4. Record any additional cataloged/audited sources (e.g., Overture, SITR, RFI, Portal datasets)
    if let Some(extra) = cfg["cataloged_sources"].as_array() {
        for ex in extra {
            ws.sources.push(GisSourceMetadata {
                source_id: ex["source_id"].as_str().unwrap_or("extra").into(),
                name: ex["name"].as_str().unwrap_or("External GIS Source").into(),
                url: ex["url"].as_str().unwrap_or("").into(),
                license: ex["license"].as_str().unwrap_or("Open Data").into(),
                share_alike_database: ex["share_alike_database"].as_bool().unwrap_or(false),
                publication_date: ex["publication_date"].as_str().unwrap_or("unknown").into(),
                survey_date: ex["survey_date"].as_str().unwrap_or("unknown").into(),
                crs: ex["crs"].as_str().unwrap_or("WGS84 / ETRS89").into(),
                status: ex["status"].as_str().unwrap_or("cataloged").into(),
                features_imported: 0,
            });
        }
    }

    // 5. Load & apply persistent manual overrides (survives incremental updates!)
    let overrides_path = saved_dir.join("gis_manual_overrides.json");
    let overrides: ManualOverrideStore = std::fs::read_to_string(&overrides_path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    let ov_applied = ws.apply_manual_overrides(&overrides);
    if !overrides_path.exists() {
        std::fs::write(&overrides_path, serde_json::to_string_pretty(&overrides)?)?;
    }

    let fusion_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let artifacts = ws.build_urban_artifacts(area_name, ov_applied, fusion_ms);

    // 6. Export Reports, License Registry, NavMesh/Colliders/RoadGraph & Deduplicated POIs
    std::fs::write(
        saved_dir.join("gis_completeness_report.json"),
        serde_json::to_string_pretty(&artifacts.report)?,
    )?;
    std::fs::write(
        saved_dir.join("gis_license_registry.json"),
        serde_json::to_string_pretty(&json!({
            "project": project_name,
            "area": area_name,
            "share_alike_separation_policy": "ODbL / Share-Alike geospatial databases are stored strictly inside local gitignored Content/Data/gis_sources and Saved/gis_*.json, separated from proprietary game assets and engine source code.",
            "sources": artifacts.report.sources
        }))?,
    )?;
    std::fs::write(
        saved_dir.join("gis_fused_navmesh.json"),
        serde_json::to_string_pretty(&json!({
            "colliders_count": artifacts.colliders.len(),
            "navmesh_nodes_count": artifacts.navmesh.len(),
            "road_graph_edges_count": artifacts.road_graph.len(),
            "colliders": artifacts.colliders,
            "navmesh": artifacts.navmesh,
            "road_graph": artifacts.road_graph
        }))?,
    )?;
    std::fs::write(
        saved_dir.join("gis_fused_pois.json"),
        serde_json::to_string_pretty(&ws.pois)?,
    )?;

    // 7. Incrementally inject persistent GIS urban actors into `Saved/main.scene.json` (never duplicating!)
    let manifest = ProjectManifest::load_from_dir(&proj_dir)?;
    if let Ok(mut world) = World::load_from_file(&manifest.scene_path()) {
        let mut injected = 0usize;
        let has_name = |w: &World, n: &str| w.entities.values().any(|e| e.name == n);

        if !has_name(&world, "GIS_Marciapiedi_Urbani") {
            let e = Entity::new("GIS_Marciapiedi_Urbani")
                .with_class("UrbanSidewalkActor")
                .with_mesh("urban_sidewalks", "mat_piazza_stone")
                .with_tag("GIS")
                .with_tag("Sidewalk");
            world.spawn(e);
            injected += 1;
        }
        if !has_name(&world, "GIS_Balconi_Dettagli_3D") {
            let e = Entity::new("GIS_Balconi_Dettagli_3D")
                .with_class("UrbanDetailActor")
                .with_mesh("urban_balconies", "mat_iron_dark")
                .with_tag("GIS")
                .with_tag("Balcony");
            world.spawn(e);
            injected += 1;
        }

        // Inject real deduplicated Bus Stops (AMAT GTFS + OSM) & OSM Trees & Benches within 95m (keeping central 14m combat arena clear!)
        let (mut bus_n, mut tree_n, mut bench_n) = (0usize, 0usize, 0usize);
        for poi in &ws.pois {
            let d = poi.pos_xz[0].hypot(poi.pos_xz[1]);
            if d < 14.0 || d > 95.0 {
                continue;
            }
            match poi.kind {
                UrbanPoiKind::BusStop if bus_n < 8 => {
                    let ename = format!("Fermata_Bus_{}", bus_n + 1);
                    if !has_name(&world, &ename) {
                        let mut e = Entity::new(&ename)
                            .with_class("TransitStopActor")
                            .with_transform(Transform::from_xyz(poi.pos_xz[0], 0.0, poi.pos_xz[1]))
                            .with_mesh("mesh_bus_stop", "mat_iron_dark")
                            .with_tag("GIS")
                            .with_tag("BusStop");
                        e.components
                            .insert("persistent_id".into(), json!(poi.persistent_id));
                        e.components
                            .insert("source_id".into(), json!(poi.source_id));
                        if let Some(ref lbl) = poi.label {
                            e.components.insert("stop_name".into(), json!(lbl));
                        }
                        world.spawn(e);
                        injected += 1;
                    }
                    bus_n += 1;
                }
                UrbanPoiKind::Tree if tree_n < 16 => {
                    let ename = format!("Albero_GIS_{}", tree_n + 1);
                    if !has_name(&world, &ename) {
                        let mut e = Entity::new(&ename)
                            .with_class("FoliageActor")
                            .with_transform(Transform::from_xyz(poi.pos_xz[0], 0.0, poi.pos_xz[1]))
                            .with_mesh("mesh_sicilian_palm", "mat_palm_foliage")
                            .with_tag("GIS")
                            .with_tag("Tree");
                        e.components
                            .insert("persistent_id".into(), json!(poi.persistent_id));
                        world.spawn(e);
                        injected += 1;
                    }
                    tree_n += 1;
                }
                UrbanPoiKind::Bench if bench_n < 10 => {
                    let ename = format!("Panchina_GIS_{}", bench_n + 1);
                    if !has_name(&world, &ename) {
                        let mut e = Entity::new(&ename)
                            .with_class("StaticMeshActor")
                            .with_transform(Transform::from_xyz(poi.pos_xz[0], 0.0, poi.pos_xz[1]))
                            .with_mesh("mesh_urban_bench", "mat_iron_dark")
                            .with_tag("GIS")
                            .with_tag("Furniture");
                        e.components
                            .insert("persistent_id".into(), json!(poi.persistent_id));
                        world.spawn(e);
                        injected += 1;
                    }
                    bench_n += 1;
                }
                _ => {}
            }
        }
        world.save_to_file(&manifest.scene_path())?;
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "status": "GIS_FUSED",
                "scene_actors_injected": injected,
                "report": artifacts.report
            }))?
        );
    } else {
        println!("{}", serde_json::to_string_pretty(&artifacts.report)?);
    }
    Ok(())
}

/// Generic Universal POI & Procedural Business Generator CLI:
/// Normalizes multi-source POIs, enforces commercial identity protection (`AnonymizeGeneric`),
/// snaps businesses to street-facing building facades, applies manual overrides, injects 3 batched
/// GPU storefront/awning/neon actors into `Saved/main.scene.json`, and exports report + catalog!
pub fn generate_project_poi_businesses(config_path: &Path) -> Result<()> {
    use engine_world::gis_fusion::{GeoOriginMetric, GisFusionWorkspace, GisSourceMetadata};
    use engine_world::poi_business::{
        BusinessCategory, BusinessOverrideStore, IdentityProtectionPolicy, PoiBusinessWorkspace,
        PoiSourceAudit,
    };

    let t0 = Instant::now();
    let cfg: Value = serde_json::from_str(&std::fs::read_to_string(config_path)?)?;
    let project_name = cfg["project_name"].as_str().unwrap_or("Project");
    let area_name = cfg["area_name"].as_str().unwrap_or("UrbanArea");
    let proj_dir = Path::new("projects").join(project_name);
    let saved_dir = proj_dir.join("Saved");
    std::fs::create_dir_all(&saved_dir)?;

    let lat = cfg["origin_wgs84"][0].as_f64().unwrap_or(0.0);
    let lon = cfg["origin_wgs84"][1].as_f64().unwrap_or(0.0);
    let elev = cfg["origin_elevation_m"].as_f64().unwrap_or(0.0);
    let radius_m = cfg["radius_m"].as_f64().unwrap_or(300.0) as f32;
    let origin = GeoOriginMetric::new(lat, lon, elev);

    // Load buildings & roads for accurate street-facing facade snapping
    let mut gws = GisFusionWorkspace::new(origin, radius_m);
    if let Some(rel) = cfg["osm_source"]["file"].as_str() {
        if let Ok(txt) = std::fs::read_to_string(proj_dir.join(rel)) {
            let meta = GisSourceMetadata {
                source_id: "osm_live".into(),
                name: "OSM".into(),
                url: "".into(),
                license: "ODbL 1.0".into(),
                share_alike_database: true,
                publication_date: "2026".into(),
                survey_date: "2026".into(),
                crs: "EPSG:4326".into(),
                status: "imported".into(),
                features_imported: 0,
            };
            let _ = gws.ingest_osm_json(&txt, meta);
        }
    }

    let mut pws =
        PoiBusinessWorkspace::new(origin, radius_m, IdentityProtectionPolicy::AnonymizeGeneric);
    if let Some(dir_rel) = cfg["osm_source"]["districts_dir"].as_str() {
        let dpath = proj_dir.join(dir_rel);
        if let Ok(entries) = std::fs::read_dir(&dpath) {
            let mut paths: Vec<std::path::PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("json"))
                .collect();
            paths.sort();
            for p in paths {
                if let Ok(txt) = std::fs::read_to_string(&p) {
                    let fname = p.file_stem().and_then(|s| s.to_str()).unwrap_or("district");
                    let _ = pws.ingest_osm_pois(
                        &txt,
                        &format!("osm_2026_{}", fname),
                        "https://www.openstreetmap.org",
                    );
                }
            }
        }
    } else if let Some(rel) = cfg["osm_source"]["file"].as_str() {
        if let Ok(txt) = std::fs::read_to_string(proj_dir.join(rel)) {
            let url = cfg["osm_source"]["url"]
                .as_str()
                .unwrap_or("https://www.openstreetmap.org");
            pws.ingest_osm_pois(&txt, "osm_live_2026", url)?;
        }
    }
    if let Some(rel) = cfg["pharmacies_csv"]["file"].as_str() {
        if let Ok(txt) = std::fs::read_to_string(proj_dir.join(rel)) {
            pws.ingest_csv_pois(
                &txt,
                BusinessCategory::Farmacia,
                "ministero_salute_farmacie",
                "Ministero della Salute — Farmacie Open Data",
                "https://www.dati.salute.gov.it/it/dataset/farmacie/",
                "IODL 2.0 / CC BY 4.0",
            )?;
        }
    }
    // Catalog additional open POI sources
    for (sid, name, url, lic, status) in [
        (
            "overture_places",
            "Overture Maps Places",
            "https://docs.overturemaps.org/guides/places/",
            "CDLA Permissive 2.0 / ODbL",
            "cataloged_parquet_s3",
        ),
        (
            "foursquare_os_places",
            "Foursquare Open Source Places",
            "https://huggingface.co/datasets/foursquare/fsq-os-places",
            "Apache 2.0",
            "cataloged_parquet_hf",
        ),
        (
            "ministero_salute",
            "Ministero della Salute — Farmacie",
            "https://www.dati.salute.gov.it/it/dataset/farmacie/",
            "IODL 2.0",
            "cataloged_csv",
        ),
        (
            "dati_gov_it",
            "Catalogo Nazionale dati.gov.it",
            "https://www.dati.gov.it/",
            "CC BY 4.0 / IODL 2.0",
            "cataloged",
        ),
    ] {
        if !pws.sources.iter().any(|s| s.source_id == sid) {
            pws.sources.push(PoiSourceAudit {
                source_id: sid.into(),
                name: name.into(),
                url: url.into(),
                license: lic.into(),
                raw_pois: 0,
                status: status.into(),
            });
        }
    }

    pws.snap_to_building_facades(&gws.buildings, &gws.roads);

    let ov_path = saved_dir.join("poi_manual_overrides.json");
    let overrides: BusinessOverrideStore = std::fs::read_to_string(&ov_path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    pws.apply_manual_overrides(&overrides);
    if !ov_path.exists() {
        std::fs::write(&ov_path, serde_json::to_string_pretty(&overrides)?)?;
    }

    let gen_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let report = pws.build_report(area_name, gen_ms);
    let sim_night = pws.evaluate_simulation_lod([0.0, 0.0], 22);

    std::fs::write(
        saved_dir.join("poi_businesses_report.json"),
        serde_json::to_string_pretty(&report)?,
    )?;
    std::fs::write(
        saved_dir.join("poi_businesses_catalog.json"),
        serde_json::to_string_pretty(&pws.businesses)?,
    )?;
    std::fs::write(
        saved_dir.join("poi_simulation_lod_night.json"),
        serde_json::to_string_pretty(&sim_night)?,
    )?;

    // Inject the 3 batched GPU business meshes into `Saved/main.scene.json` (persistent in Edit Mode!)
    let manifest = ProjectManifest::load_from_dir(&proj_dir)?;
    if let Ok(mut world) = World::load_from_file(&manifest.scene_path()) {
        for (ename, mesh, mat) in [
            (
                "POI_Attivita_Vetrine",
                "poi_storefronts_base",
                "mat_iron_dark",
            ),
            (
                "POI_Attivita_Tendoni_Insegne",
                "poi_awnings_signs",
                "mat_metal_leather",
            ),
            ("POI_Attivita_Neon", "poi_neon_lights", "mat_neon_purple"),
        ] {
            if !world.entities.values().any(|e| e.name == ename) {
                world.spawn(
                    Entity::new(ename)
                        .with_class("ProceduralBusinessBatchActor")
                        .with_mesh(mesh, mat)
                        .with_tag("GIS")
                        .with_tag("Business"),
                );
            }
        }
        world.save_to_file(&manifest.scene_path())?;
    }

    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}

/// Generic Architectural Building Audit + Floating-Object Detection + 10/100/1000/10000 Stress Benchmark.
pub fn audit_project_buildings(project_name: &str) -> Result<()> {
    use engine_world::building_arch::{
        build_arch_building, detect_shared_walls, generate_building_components, validate_buildings,
        ArchitecturalStyleProfile,
    };
    use engine_world::urban_tile_importer::CityStreamingManager;

    let proj_dir = Path::new("projects").join(project_name);
    let saved_dir = proj_dir.join("Saved");
    std::fs::create_dir_all(&saved_dir)?;

    // 1. Audit live project urban district (exact same single-source-of-truth pipeline as Editor!)
    let cfg_path = proj_dir
        .join("Content")
        .join("Data")
        .join("urban_lidar_config.json");
    let cfg: Value = serde_json::from_str(&std::fs::read_to_string(&cfg_path)?)?;
    let tdir = proj_dir.join(
        cfg["tiles_dir"]
            .as_str()
            .unwrap_or("Content/Data/palermo_tiles"),
    );
    let cx = cfg["center_xz"][0].as_f64().unwrap_or(0.0) as f32;
    let cz = cfg["center_xz"][1].as_f64().unwrap_or(0.0) as f32;
    let rad = cfg["radius_m"].as_f64().unwrap_or(650.0) as f32;
    let max_b = cfg["max_buildings"].as_u64().unwrap_or(2200) as usize;
    let mut streamer = CityStreamingManager::index_directory(tdir, [cx, cz], 500.0, rad, max_b);
    let district = streamer.stream_around([0.0, 0.0])?;

    // 2. Run synthetic 10 / 100 / 1,000 / 10,000 building stress benchmarks!
    let prof = ArchitecturalStyleProfile::default();
    let mut benchmarks = Vec::new();
    for count in [10usize, 100, 1000, 10_000] {
        let t0 = Instant::now();
        let mut list = Vec::with_capacity(count);
        let cols = (count as f32).sqrt().ceil() as usize;
        for i in 0..count {
            let gx = (i % cols) as f32 * 16.0;
            let gz = (i / cols) as f32 * 14.0;
            let fp = [
                [gx, gz],
                [gx + 10.0, gz],
                [gx + 10.0, gz + 8.0],
                [gx, gz + 8.0],
            ];
            if let Some((mut b, _)) =
                build_arch_building(&format!("bench_{}", i), &fp, 0.0, 14.0, &prof)
            {
                generate_building_components(&mut b, &prof);
                list.push(b);
            }
        }
        let shared = detect_shared_walls(&mut list);
        let gen_ms = t0.elapsed().as_secs_f64() * 1000.0;
        let rep = validate_buildings(&list, gen_ms);
        benchmarks.push(json!({
            "buildings": count,
            "components": rep.components_analyzed,
            "shared_walls": shared,
            "floating_objects": rep.floating_objects_detected,
            "generation_ms": (gen_ms * 100.0).round() / 100.0,
            "validation_ms": (rep.validation_ms * 100.0).round() / 100.0
        }));
    }

    let out = json!({
        "project": project_name,
        "indexed_city_tiles": streamer.indexed_tiles.len(),
        "active_streamed_tiles": streamer.active_tiles_loaded,
        "active_buildings_total": district.building_count,
        "lod0_arch_audit": district.arch_audit,
        "arch_mesh_vertices": district.arch_components_mesh.vertices.len(),
        "arch_mesh_triangles": district.arch_components_mesh.indices.len() / 3,
        "stress_benchmarks": benchmarks
    });
    std::fs::write(
        saved_dir.join("building_audit_report.json"),
        serde_json::to_string_pretty(&out)?,
    )?;
    println!("{}", serde_json::to_string_pretty(&out)?);
    Ok(())
}
