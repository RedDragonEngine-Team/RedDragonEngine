//! Mandato 34 — RTX 3060 benchmark / validation / showcase harness.
//!
//! `dragon_graphics_ultimate --mandato34 <cmd> --user-assets-dir D:\materiale-per-engine [--tag T] [--minutes N]`
//!
//! Commands: `baseline` (scene x mode x resolution matrix with full frame-time distributions),
//! `scale` (100K..50M triangle ladder with real assets), `soak` (timed multi-subsystem soak),
//! `hdri` (HDRI Studio: EXR import, stats, thumbnails, IBL renders), `validate` (short stress run
//! intended to be executed under `VK_LAYER_KHRONOS_validation`).
//!
//! The user asset directory is opened strictly read-only: assets are resolved by file name with a
//! recursive directory walk and only ever passed to the glTF/EXR decoders.

use crate::production_slices::{
    register_polyhaven_pbr_materials, spawn_real_gltf_asset, ImportedModelStats, PACK_ROOT,
};
use crate::ShowcaseApp;
use engine_core::material::{Material, PhysicalSurfaceType};
use engine_core::world::{Entity, LightComponent, LightKind, World};
use engine_core::EngineContext;
use engine_gameplay::camera::Camera;
use engine_render::color_grading::ToneMapperKind;
use engine_render::graphics_profiles::GraphicsProfileKind;
use engine_render::vulkan_renderer::rtx_production::RayBudgetPreset;
use glam::{Quat, Vec3};
use serde::Serialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Instant;

pub const OUT_ROOT: &str = "docs/benchmarks/mandato34";

// ---------------------------------------------------------------------------------------------
// Statistics
// ---------------------------------------------------------------------------------------------

/// Frame-time distribution. `low_1pct_fps` = 1000 / mean of the slowest 1% frame times
/// (the common "1% low" definition); `low_01pct_fps` likewise for the slowest 0.1%.
#[derive(Debug, Clone, Default, Serialize)]
pub struct FrameStats {
    pub frames: usize,
    pub avg_ms: f64,
    pub median_ms: f64,
    pub p95_ms: f64,
    pub p99_ms: f64,
    pub p999_ms: f64,
    pub min_ms: f64,
    pub max_ms: f64,
    pub avg_fps: f64,
    pub low_1pct_fps: f64,
    pub low_01pct_fps: f64,
    /// Frames slower than 2x the median.
    pub stutter_frames: usize,
}

pub fn frame_stats(samples: &[f64]) -> FrameStats {
    if samples.is_empty() {
        return FrameStats::default();
    }
    let mut s: Vec<f64> = samples.iter().copied().filter(|v| v.is_finite()).collect();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let n = s.len();
    let pct = |p: f64| s[(((n as f64) * p).ceil() as usize).clamp(1, n) - 1];
    let avg = s.iter().sum::<f64>() / n as f64;
    let median = pct(0.5);
    let worst_mean = |frac: f64| {
        let k = ((n as f64 * frac).ceil() as usize).clamp(1, n);
        s[n - k..].iter().sum::<f64>() / k as f64
    };
    FrameStats {
        frames: n,
        avg_ms: avg,
        median_ms: median,
        p95_ms: pct(0.95),
        p99_ms: pct(0.99),
        p999_ms: pct(0.999),
        min_ms: s[0],
        max_ms: s[n - 1],
        avg_fps: 1000.0 / avg.max(1e-6),
        low_1pct_fps: 1000.0 / worst_mean(0.01).max(1e-6),
        low_01pct_fps: 1000.0 / worst_mean(0.001).max(1e-6),
        stutter_frames: s.iter().filter(|&&v| v > 2.0 * median).count(),
    }
}

// ---------------------------------------------------------------------------------------------
// Host telemetry (read-only)
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Default, Serialize)]
pub struct HostSnapshot {
    pub nvidia_smi: String,
    pub gpu_util_pct: Option<f64>,
    pub gpu_mem_used_mib: Option<f64>,
    pub temp_c: Option<f64>,
    pub clock_gr_mhz: Option<f64>,
    pub power_w: Option<f64>,
    pub process_working_set_mib: Option<f64>,
}

pub fn host_snapshot() -> HostSnapshot {
    let out = std::process::Command::new("nvidia-smi")
        .args([
            "--query-gpu=utilization.gpu,memory.used,temperature.gpu,clocks.current.graphics,power.draw,pstate",
            "--format=csv,noheader,nounits",
        ])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    let f: Vec<Option<f64>> = out
        .split(',')
        .map(|x| x.trim().parse::<f64>().ok())
        .collect();
    let get = |i: usize| f.get(i).copied().flatten();
    HostSnapshot {
        nvidia_smi: out.clone(),
        gpu_util_pct: get(0),
        gpu_mem_used_mib: get(1),
        temp_c: get(2),
        clock_gr_mhz: get(3),
        power_w: get(4),
        process_working_set_mib: process_working_set_mib(),
    }
}

/// Working set of this process via `tasklist` (no extra crates; sampled sparsely).
pub fn process_working_set_mib() -> Option<f64> {
    let pid = std::process::id();
    let out = std::process::Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/FO", "CSV", "/NH"])
        .output()
        .ok()?;
    let line = String::from_utf8_lossy(&out.stdout).to_string();
    let last = line
        .trim()
        .rsplit("\",\"")
        .next()?
        .trim_matches('"')
        .to_string();
    let digits: String = last.chars().filter(|c| c.is_ascii_digit()).collect();
    digits.parse::<f64>().ok().map(|kib| kib / 1024.0)
}

/// External load heuristic: other processes using > 3000 MiB VRAM (beyond ours) or GPU busy > 10%
/// before our workload starts.
pub fn contaminated(before: &HostSnapshot, own_usage_mib: f64) -> bool {
    let ext_mem = before.gpu_mem_used_mib.unwrap_or(0.0) - own_usage_mib;
    ext_mem > 3000.0 || before.gpu_util_pct.unwrap_or(0.0) > 10.0
}

// ---------------------------------------------------------------------------------------------
// Asset resolution (read-only)
// ---------------------------------------------------------------------------------------------

pub fn find_user_file(root: &Path, file_name: &str) -> Option<PathBuf> {
    let target = file_name.to_lowercase();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p
                .file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.to_lowercase())
                == Some(target.clone())
            {
                return Some(p);
            }
        }
    }
    None
}

#[allow(dead_code)]
pub fn list_user_files(root: &Path, ext: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p
                .extension()
                .and_then(|x| x.to_str())
                .map(|x| x.eq_ignore_ascii_case(ext))
                == Some(true)
            {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

// ---------------------------------------------------------------------------------------------
// Scenes
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Default, Serialize)]
pub struct SceneManifest {
    pub name: String,
    pub models: Vec<ImportedModelStats>,
    pub unique_source_triangles: usize,
    pub instanced_triangles: usize,
    pub entities: usize,
    pub lights: usize,
    pub build_ms: f64,
    pub hdri: Option<String>,
    pub notes: Vec<String>,
}

fn ensure_m34_materials(ctx: &EngineContext) {
    let mut mats = ctx.materials.write();
    let mk = |name: &str, surf: PhysicalSurfaceType, c: [f32; 3], met: f32, rough: f32| {
        let mut m = Material::preset(name, surf);
        m.base_color = [c[0], c[1], c[2], 1.0];
        m.linear_color_factors = true;
        m.metallic = met;
        m.roughness = rough;
        m
    };
    mats.insert(mk(
        "m34_gray18",
        PhysicalSurfaceType::Concrete,
        [0.18, 0.18, 0.18],
        0.0,
        0.7,
    ));
    mats.insert(mk(
        "m34_chrome",
        PhysicalSurfaceType::Iron,
        [0.95, 0.95, 0.97],
        1.0,
        0.03,
    ));
    mats.insert(mk(
        "m34_studio_floor",
        PhysicalSurfaceType::Concrete,
        [0.32, 0.32, 0.33],
        0.0,
        0.55,
    ));
    mats.insert(mk(
        "m34_cyclorama",
        PhysicalSurfaceType::Concrete,
        [0.55, 0.56, 0.58],
        0.0,
        0.9,
    ));
    mats.insert(mk(
        "m34_grass_ground",
        PhysicalSurfaceType::Dirt,
        [0.20, 0.24, 0.12],
        0.0,
        0.92,
    ));
}

fn light(
    w: &mut World,
    name: &str,
    pos: Vec3,
    rot: Quat,
    kind: LightKind,
    color: [f32; 3],
    intensity: f32,
    radius: f32,
    shadows: bool,
) {
    let mut e = Entity::new(name);
    e.transform.position = pos;
    e.transform.rotation = rot;
    e.light = Some(LightComponent {
        kind,
        color,
        intensity,
        radius,
        cast_shadows: shadows,
        inner_cone_deg: 24.0,
        outer_cone_deg: 46.0,
        source_radius: 0.25,
        ..Default::default()
    });
    w.spawn(e);
}

fn boxe(w: &mut World, name: &str, mesh: &str, mat: &str, pos: Vec3, scale: Vec3) {
    let mut e = Entity::new(name).with_mesh(mesh, mat);
    e.transform.position = pos;
    e.transform.scale = scale;
    w.spawn(e);
}

fn spawn(
    ctx: &EngineContext,
    w: &mut World,
    man: &mut SceneManifest,
    id: &str,
    path: Option<PathBuf>,
    pos: Vec3,
    yaw: f32,
    height: f32,
) {
    match path {
        Some(p) => match spawn_real_gltf_asset(ctx, w, id, &p, pos, yaw, height, None) {
            Ok(st) => {
                man.unique_source_triangles += st.triangles;
                man.models.push(st);
            }
            Err(e) => man.notes.push(format!("{id}: import failed: {e:#}")),
        },
        None => man
            .notes
            .push(format!("{id}: asset not found in user directory")),
    }
}

/// World-space AABB of all mesh entities whose name starts with `prefix` (mesh-local AABB x transform).
/// Entities whose own world extent exceeds `max_extent_m` (e.g. a 2 km sky sphere shipped inside an
/// Unreal-exported interior) are excluded so cameras frame the actual architecture.
pub fn entities_aabb(ctx: &EngineContext, w: &World, prefix: &str) -> Option<(Vec3, Vec3)> {
    entities_aabb_filtered(ctx, w, prefix, f32::INFINITY).map(|(a, b, _)| (a, b))
}

pub fn entities_aabb_filtered(
    ctx: &EngineContext,
    w: &World,
    prefix: &str,
    max_extent_m: f32,
) -> Option<(Vec3, Vec3, Vec<String>)> {
    let reg = ctx.asset_registry.read();
    let mut mn = Vec3::splat(f32::INFINITY);
    let mut mx = Vec3::splat(f32::NEG_INFINITY);
    let mut skipped = Vec::new();
    for e in w.entities.values() {
        if !e.name.starts_with(prefix) {
            continue;
        }
        let Some(mesh_name) = e.mesh.as_ref() else {
            continue;
        };
        let Some(md) = reg.peek_mesh_by_name(mesh_name) else {
            continue;
        };
        let b = md.aabb();
        if !b.min.x.is_finite() {
            continue;
        }
        let m = glam::Mat4::from_scale_rotation_translation(
            e.transform.scale,
            e.transform.rotation,
            e.transform.position,
        );
        let mut emn = Vec3::splat(f32::INFINITY);
        let mut emx = Vec3::splat(f32::NEG_INFINITY);
        for i in 0..8 {
            let c = Vec3::new(
                if i & 1 == 0 { b.min.x } else { b.max.x },
                if i & 2 == 0 { b.min.y } else { b.max.y },
                if i & 4 == 0 { b.min.z } else { b.max.z },
            );
            let wc = m.transform_point3(c);
            emn = emn.min(wc);
            emx = emx.max(wc);
        }
        if (emx - emn).max_element() > max_extent_m {
            skipped.push(format!(
                "{} ({} tris, extent {:.0} m)",
                e.name,
                md.triangle_count(),
                (emx - emn).max_element()
            ));
            continue;
        }
        mn = mn.min(emn);
        mx = mx.max(emx);
    }
    mn.x.is_finite().then_some((mn, mx, skipped))
}

/// Removes parts of an imported asset that lie far outside its main body (e.g. the 2 km sky sphere and
/// sky-anchored helpers shipped inside an Unreal-exported interior) and re-grounds the rest at y = 0.
/// Returns `(removed descriptions, aabb_min, aabb_max)` of the kept geometry.
pub fn prune_outliers_and_ground(
    ctx: &EngineContext,
    w: &mut World,
    prefix: &str,
    keep_radius_m: f32,
) -> Option<(Vec<String>, Vec3, Vec3)> {
    let mut boxes: Vec<(engine_core::world::EntityId, String, Vec3, Vec3)> = Vec::new();
    {
        let reg = ctx.asset_registry.read();
        for (id, e) in w.entities.iter() {
            if !e.name.starts_with(prefix) {
                continue;
            }
            let Some(mesh_name) = e.mesh.as_ref() else {
                continue;
            };
            let Some(md) = reg.peek_mesh_by_name(mesh_name) else {
                continue;
            };
            let b = md.aabb();
            if !b.min.x.is_finite() {
                continue;
            }
            let m = glam::Mat4::from_scale_rotation_translation(
                e.transform.scale,
                e.transform.rotation,
                e.transform.position,
            );
            let mut emn = Vec3::splat(f32::INFINITY);
            let mut emx = Vec3::splat(f32::NEG_INFINITY);
            for i in 0..8 {
                let c = Vec3::new(
                    if i & 1 == 0 { b.min.x } else { b.max.x },
                    if i & 2 == 0 { b.min.y } else { b.max.y },
                    if i & 4 == 0 { b.min.z } else { b.max.z },
                );
                let wc = m.transform_point3(c);
                emn = emn.min(wc);
                emx = emx.max(wc);
            }
            boxes.push((
                *id,
                format!("{} ({} tris)", e.name, md.triangle_count()),
                emn,
                emx,
            ));
        }
    }
    if boxes.is_empty() {
        return None;
    }
    let mut cs: Vec<[f32; 3]> = boxes
        .iter()
        .map(|b| ((b.2 + b.3) * 0.5).to_array())
        .collect();
    let med = |k: usize, cs: &mut Vec<[f32; 3]>| {
        cs.sort_by(|a, b| a[k].partial_cmp(&b[k]).unwrap_or(std::cmp::Ordering::Equal));
        cs[cs.len() / 2][k]
    };
    let center = Vec3::new(med(0, &mut cs), med(1, &mut cs), med(2, &mut cs));
    let mut removed = Vec::new();
    let mut mn = Vec3::splat(f32::INFINITY);
    let mut mx = Vec3::splat(f32::NEG_INFINITY);
    for (id, desc, bmn, bmx) in &boxes {
        let far = (*bmx - *bmn).max_element() > keep_radius_m * 2.0
            || (((*bmn + *bmx) * 0.5) - center).length() > keep_radius_m;
        if far {
            w.despawn(*id);
            removed.push(desc.clone());
        } else {
            mn = mn.min(*bmn);
            mx = mx.max(*bmx);
        }
    }
    if !mn.x.is_finite() {
        return None;
    }
    let dy = -mn.y;
    for e in w.entities.values_mut() {
        if e.name.starts_with(prefix) {
            e.transform.position.y += dy;
        }
    }
    Some((removed, mn + Vec3::Y * dy, mx + Vec3::Y * dy))
}

fn finalize(ctx: &EngineContext, w: World, man: &mut SceneManifest, t0: Instant) {
    man.entities = w.entities.len();
    man.lights = w.entities.values().filter(|e| e.light.is_some()).count();
    if man.instanced_triangles == 0 {
        man.instanced_triangles = man.unique_source_triangles;
    }
    *ctx.world.write() = w;
    man.build_ms = t0.elapsed().as_secs_f64() * 1e3;
}

/// Interior: Unreal-exported modern living room (2.05M tris, 156 materials, clearcoat/ior/specular/texture_transform).
pub fn build_interior(ctx: &EngineContext, user: &Path, cam: &mut Camera) -> SceneManifest {
    let t0 = Instant::now();
    ensure_m34_materials(ctx);
    let mut man = SceneManifest {
        name: "interior_living_room".into(),
        ..Default::default()
    };
    let mut w = World::new("M34_Interior");
    spawn(
        ctx,
        &mut w,
        &mut man,
        "m34_livingroom",
        find_user_file(user, "modernlivingroom.glb"),
        Vec3::ZERO,
        0.0,
        0.0,
    );
    // Native glTF scale (metres per spec) is kept (target height 0 = no rescale) so architecture is 1:1.
    let bb = prune_outliers_and_ground(ctx, &mut w, "m34_livingroom", 40.0);
    if let Some((mn, mx, removed)) = bb.map(|(r, a, b)| (a, b, r)) {
        man.notes.push(format!(
            "removed outlier parts (sky sphere / far helpers): {removed:?}"
        ));
        let c = (mn + mx) * 0.5;
        man.notes.push(format!(
            "aabb min {:?} max {:?}",
            mn.to_array(),
            mx.to_array()
        ));
        let h = (mx.y - mn.y).max(2.0);
        cam.position = Vec3::new(
            c.x - (mx.x - mn.x) * 0.30,
            mn.y + h.min(3.5) * 0.48,
            c.z + (mx.z - mn.z) * 0.30,
        );
        cam.target = Vec3::new(
            c.x + (mx.x - mn.x) * 0.10,
            mn.y + h.min(3.5) * 0.35,
            c.z - (mx.z - mn.z) * 0.10,
        );
        light(
            &mut w,
            "M34_Sun",
            c + Vec3::new(8.0, 12.0, 6.0),
            Quat::from_euler(glam::EulerRot::YXZ, -0.7, -0.75, 0.0),
            LightKind::Directional,
            [1.0, 0.95, 0.88],
            4.0,
            80.0,
            true,
        );
        light(
            &mut w,
            "M34_CeilingWarm",
            Vec3::new(c.x, mn.y + h.min(3.5) * 0.85, c.z),
            Quat::IDENTITY,
            LightKind::Point,
            [1.0, 0.86, 0.70],
            18.0,
            10.0,
            true,
        );
        light(
            &mut w,
            "M34_FillCool",
            Vec3::new(c.x - 1.5, mn.y + 1.6, c.z + 1.5),
            Quat::IDENTITY,
            LightKind::Point,
            [0.78, 0.86, 1.0],
            8.0,
            8.0,
            false,
        );
    } else {
        cam.position = Vec3::new(0.0, 1.6, 4.0);
        cam.target = Vec3::new(0.0, 1.0, 0.0);
    }
    finalize(ctx, w, &mut man, t0);
    man
}

/// Exterior: Cozy Stone Village House (405K tris) on a ground plane with CC0 rocks when available.
pub fn build_village(ctx: &EngineContext, user: &Path, cam: &mut Camera) -> SceneManifest {
    let t0 = Instant::now();
    ensure_m34_materials(ctx);
    let pbr = register_polyhaven_pbr_materials(ctx);
    let mut man = SceneManifest {
        name: "exterior_stone_village_house".into(),
        ..Default::default()
    };
    let mut w = World::new("M34_Village");
    let ground = if pbr.iter().any(|m| m == "ph_forest_ground_04") {
        "ph_forest_ground_04"
    } else {
        "m34_grass_ground"
    };
    boxe(
        &mut w,
        "Ground",
        "cube",
        ground,
        Vec3::new(0.0, -0.1, 0.0),
        Vec3::new(60.0, 0.2, 60.0),
    );
    spawn(
        ctx,
        &mut w,
        &mut man,
        "m34_village_house",
        find_user_file(user, "Cozy Stone Village House.glb"),
        Vec3::ZERO,
        20.0,
        0.0,
    );
    let ph = PathBuf::from(PACK_ROOT).join("polyhaven_models");
    for (i, (rel, pos, h)) in [
        ("boulder_01/boulder_01.gltf", Vec3::new(-7.0, 0.0, 6.0), 1.2),
        (
            "coast_rocks_01/coast_rocks_01.gltf",
            Vec3::new(8.0, 0.0, 5.0),
            0.9,
        ),
        (
            "dead_tree_trunk/dead_tree_trunk.gltf",
            Vec3::new(-9.0, 0.0, -3.0),
            3.5,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let p = ph.join(rel);
        if p.is_file() {
            spawn(
                ctx,
                &mut w,
                &mut man,
                &format!("m34_village_cc0_{i}"),
                Some(p),
                pos,
                30.0 * i as f32,
                h,
            );
        }
    }
    if let Some((mn, mx)) = entities_aabb(ctx, &w, "m34_village_house") {
        man.notes.push(format!(
            "house aabb min {:?} max {:?}",
            mn.to_array(),
            mx.to_array()
        ));
        let c = (mn + mx) * 0.5;
        let r = (mx - mn).length() * 0.5;
        cam.position = c + Vec3::new(r * 0.9, r * 0.25, r * 1.25);
        cam.target = c + Vec3::new(0.0, -(mx.y - mn.y) * 0.15, 0.0);
    } else {
        cam.position = Vec3::new(10.0, 4.0, 14.0);
        cam.target = Vec3::new(0.0, 2.0, 0.0);
    }
    light(
        &mut w,
        "M34_Sun",
        Vec3::new(20.0, 25.0, 15.0),
        Quat::from_euler(glam::EulerRot::YXZ, -0.8, -0.62, 0.0),
        LightKind::Directional,
        [1.0, 0.93, 0.82],
        4.6,
        150.0,
        true,
    );
    light(
        &mut w,
        "M34_DoorLamp",
        Vec3::new(0.0, 2.4, 3.0),
        Quat::IDENTITY,
        LightKind::Point,
        [1.0, 0.75, 0.45],
        10.0,
        10.0,
        false,
    );
    finalize(ctx, w, &mut man, t0);
    man
}

/// Character studio: two rigged user characters + sword prop + calibration spheres.
pub fn build_characters(ctx: &EngineContext, user: &Path, cam: &mut Camera) -> SceneManifest {
    let t0 = Instant::now();
    ensure_m34_materials(ctx);
    let mut man = SceneManifest {
        name: "character_studio".into(),
        ..Default::default()
    };
    let mut w = World::new("M34_Characters");
    boxe(
        &mut w,
        "StudioFloor",
        "cube",
        "m34_studio_floor",
        Vec3::new(0.0, -0.05, 0.0),
        Vec3::new(14.0, 0.1, 10.0),
    );
    boxe(
        &mut w,
        "Cyclorama",
        "cube",
        "m34_cyclorama",
        Vec3::new(0.0, 3.0, -3.5),
        Vec3::new(14.0, 6.0, 0.2),
    );
    boxe(
        &mut w,
        "CalibGray",
        "sphere",
        "m34_gray18",
        Vec3::new(-2.2, 0.2, 1.4),
        Vec3::splat(0.4),
    );
    boxe(
        &mut w,
        "CalibChrome",
        "sphere",
        "m34_chrome",
        Vec3::new(2.2, 0.2, 1.4),
        Vec3::splat(0.4),
    );
    spawn(
        ctx,
        &mut w,
        &mut man,
        "m34_char_operator",
        find_user_file(user, "fsb_operator.glb"),
        Vec3::new(-0.8, 0.0, 0.0),
        10.0,
        1.82,
    );
    spawn(
        ctx,
        &mut w,
        &mut man,
        "m34_char_basemesh",
        find_user_file(user, "base_mesh.glb"),
        Vec3::new(0.8, 0.0, 0.0),
        -10.0,
        1.78,
    );
    spawn(
        ctx,
        &mut w,
        &mut man,
        "m34_prop_sword",
        find_user_file(user, "sword_08.glb"),
        Vec3::new(0.0, 0.0, 1.2),
        90.0,
        1.0,
    );
    light(
        &mut w,
        "M34_Key",
        Vec3::new(2.6, 3.2, 3.2),
        Quat::from_euler(glam::EulerRot::YXZ, -0.58, -0.55, 0.0),
        LightKind::Directional,
        [1.0, 0.96, 0.91],
        3.8,
        30.0,
        true,
    );
    light(
        &mut w,
        "M34_Fill",
        Vec3::new(-3.0, 2.0, 2.5),
        Quat::IDENTITY,
        LightKind::Point,
        [0.70, 0.84, 1.0],
        12.0,
        14.0,
        false,
    );
    light(
        &mut w,
        "M34_Rim",
        Vec3::new(0.0, 2.6, -2.4),
        Quat::IDENTITY,
        LightKind::Point,
        [1.0, 0.80, 0.56],
        20.0,
        12.0,
        false,
    );
    cam.position = Vec3::new(0.0, 1.35, 4.2);
    cam.target = Vec3::new(0.0, 0.95, 0.0);
    finalize(ctx, w, &mut man, t0);
    man
}

/// Massive-geometry ladder: instances real imported meshes on a grid until `target_tris` is reached.
/// Uses all three source scenes' meshes (different assets & materials, not one duplicated object).
pub fn build_massive(
    ctx: &EngineContext,
    user: &Path,
    cam: &mut Camera,
    target_tris: usize,
) -> SceneManifest {
    let t0 = Instant::now();
    ensure_m34_materials(ctx);
    let mut man = SceneManifest {
        name: format!("massive_{target_tris}"),
        ..Default::default()
    };
    let mut w = World::new("M34_Massive");
    boxe(
        &mut w,
        "Ground",
        "cube",
        "m34_grass_ground",
        Vec3::new(0.0, -0.1, 0.0),
        Vec3::new(2000.0, 0.2, 2000.0),
    );
    // Unique source set ordered smallest-to-largest so scale rungs 100K..50M hit their real budgets.
    let sources = [
        ("m34_mass_sword", "sword_08.glb", 1.0f32),
        ("m34_mass_base", "base_mesh.glb", 1.8),
        ("m34_mass_operator", "fsb_operator.glb", 1.8),
        ("m34_mass_room", "modernlivingroom.glb", 0.0),
        ("m34_mass_house", "Cozy Stone Village House.glb", 0.0),
    ];
    let mut src_w = World::new("tmp");
    let mut unique_sets: Vec<(Vec<Entity>, usize, f32)> = Vec::new();
    for (id, file, h) in sources {
        let mut m2 = SceneManifest::default();
        spawn(
            ctx,
            &mut src_w,
            &mut m2,
            id,
            find_user_file(user, file),
            Vec3::ZERO,
            0.0,
            h,
        );
        if id == "m34_mass_room" {
            let _ = prune_outliers_and_ground(ctx, &mut src_w, id, 40.0);
        }
        let tris = m2.unique_source_triangles;
        man.unique_source_triangles += tris;
        man.models.extend(m2.models);
        man.notes.extend(m2.notes);
        let ents: Vec<Entity> = src_w
            .entities
            .values()
            .filter(|e| e.name.starts_with(id))
            .cloned()
            .collect();
        let span = entities_aabb(ctx, &src_w, id)
            .map(|(a, b)| (b.x - a.x).max(b.z - a.z))
            .unwrap_or(4.0);
        if tris > 0 && !ents.is_empty() {
            unique_sets.push((ents, tris, span.clamp(1.0, 28.0)));
        }
    }
    let eligible: Vec<&(Vec<Entity>, usize, f32)> = {
        let mut v: Vec<_> = unique_sets
            .iter()
            .filter(|s| s.1 <= target_tris.saturating_mul(2))
            .collect();
        if v.is_empty() {
            v = unique_sets.iter().take(1).collect();
        }
        v
    };
    let mut placed = 0usize;
    let mut k = 0usize;
    let cell = eligible.iter().map(|s| s.2).fold(4.0f32, f32::max) * 1.15;
    let est_items =
        (target_tris / eligible.iter().map(|s| s.1).min().unwrap_or(100_000).max(1)).clamp(1, 64);
    let side = ((est_items as f64).sqrt().ceil() as usize).max(2);
    while placed < target_tris && !eligible.is_empty() {
        let (ents, tris, _) = eligible[k % eligible.len()];
        let gx = (k % side) as f32 - side as f32 * 0.5;
        let gz = (k / side) as f32 - side as f32 * 0.5;
        let off = Vec3::new(gx * cell, 0.0, gz * cell);
        for e in ents {
            let mut d = Entity::new(format!("{}_i{k}", e.name));
            d.mesh = e.mesh.clone();
            d.material = e.material.clone();
            d.transform = e.transform;
            d.transform.position += off;
            w.spawn(d);
        }
        placed += *tris;
        k += 1;
    }
    man.instanced_triangles = placed;
    man.notes.push(format!(
        "{k} instances of {} unique assets on a {side}x{side} grid, cell {cell:.1} m",
        unique_sets.len()
    ));
    let extent = side as f32 * cell * 0.5;
    cam.position = Vec3::new(-extent * 0.55, (extent * 0.22).max(6.0), extent * 0.65);
    cam.target = Vec3::new(0.0, 1.5, 0.0);
    light(
        &mut w,
        "M34_Sun",
        Vec3::new(50.0, 80.0, 40.0),
        Quat::from_euler(glam::EulerRot::YXZ, -0.8, -0.7, 0.0),
        LightKind::Directional,
        [1.0, 0.94, 0.85],
        4.4,
        500.0,
        true,
    );
    finalize(ctx, w, &mut man, t0);
    man
}

// ---------------------------------------------------------------------------------------------
// Benchmark execution
// ---------------------------------------------------------------------------------------------

impl ShowcaseApp {
    fn m34_user_dir(&self) -> anyhow::Result<PathBuf> {
        self.user_assets_dir
            .clone()
            .ok_or_else(|| anyhow::anyhow!("--user-assets-dir <PATH> is required for --mandato34"))
    }

    fn m34_reset_gpu_scene(&mut self) {
        if let Some(r) = self.renderer.as_mut() {
            r.clear_managed_textures();
            r.reset_rtx_temporal_history();
        }
    }

    /// Called after a new world has been installed: frees everything the previous scene left on the GPU.
    fn m34_release_after_build(
        &mut self,
    ) -> Option<engine_render::vulkan_renderer::SceneReleaseReport> {
        let ctx = &self.ctx;
        self.renderer
            .as_mut()
            .map(|r| r.release_scene_gpu_resources(ctx))
    }

    fn m34_resize_window(&mut self, w: u32, h: u32) -> (u32, u32) {
        if let Some(win) = self.window.as_ref() {
            let _ = win.request_inner_size(winit::dpi::PhysicalSize::new(w, h));
            let sz = win.inner_size();
            if let Some(r) = self.renderer.as_mut() {
                let _ = r.resize(sz.width, sz.height);
            }
            return (sz.width, sz.height);
        }
        (0, 0)
    }

    /// Full runtime frames through `render_frame` (shadows, culling, main pass, resolve, present).
    fn m34_runtime_frames(
        &mut self,
        cam: &Camera,
        warmup: usize,
        frames: usize,
        orbit: bool,
    ) -> anyhow::Result<Value> {
        let r = self
            .renderer
            .as_mut()
            .ok_or_else(|| anyhow::anyhow!("renderer missing"))?;
        let mut cpu_wall = Vec::with_capacity(frames);
        let mut cpu_work = Vec::with_capacity(frames);
        let mut gpu = Vec::with_capacity(frames);
        let mut c = cam.clone();
        let (draws, tris);
        let mut last = Instant::now();
        let first_t0 = Instant::now();
        r.render_frame(&self.ctx, &c, None, None, &[], 1.0, 1.0 / 60.0)?;
        let first_frame_ms = first_t0.elapsed().as_secs_f64() * 1e3;
        for i in 0..(warmup + frames) {
            if orbit {
                let a = i as f32 * 0.004;
                let off = cam.position - cam.target;
                c.position = cam.target + Quat::from_rotation_y(a) * off;
            }
            let t = Instant::now();
            r.render_frame(&self.ctx, &c, None, None, &[], 1.0, 1.0 / 60.0)?;
            let work = t.elapsed().as_secs_f64() * 1e3
                - r.last_fence_wait_ms
                - r.last_acquire_wait_ms
                - r.last_present_wait_ms;
            let now = Instant::now();
            let wall = (now - last).as_secs_f64() * 1e3;
            last = now;
            if i >= warmup {
                cpu_wall.push(wall);
                cpu_work.push(work.max(0.0));
                if r.last_gpu_frame_ms > 0.0 {
                    gpu.push(r.last_gpu_frame_ms);
                }
            }
        }
        draws = r.last_frame_signature.draw_calls;
        tris = r.last_frame_signature.triangles;
        Ok(json!({
            "extent": [r.extent.width, r.extent.height],
            "internal_extent": [r.raster_internal_extent.width, r.raster_internal_extent.height],
            "first_frame_ms_incl_uploads": first_frame_ms,
            "wall_frame": frame_stats(&cpu_wall),
            "cpu_work_frame": frame_stats(&cpu_work),
            "gpu_frame": frame_stats(&gpu),
            "draw_calls": draws,
            "triangles_rendered": tris,
            "present_mode": format!("{:?}", r.active_present_mode),
            "device_local_usage_mib": r.device_local_usage_mib(),
        }))
    }

    fn m34_offscreen(
        &mut self,
        cam: &Camera,
        w: u32,
        h: u32,
        iters: usize,
        png: Option<&Path>,
    ) -> anyhow::Result<Value> {
        let r = self
            .renderer
            .as_mut()
            .ok_or_else(|| anyhow::anyhow!("renderer missing"))?;
        let m = r.benchmark_offscreen_raster_native(&self.ctx, cam, w, h, 8, iters, png)?;
        Ok(json!({
            "resolution": [w, h],
            "gpu": frame_stats(&r.last_offscreen_gpu_samples_ms),
            "cpu_record_avg_ms": m.avg_cpu_record_ms,
            "draw_calls": m.draw_calls,
            "triangles_submitted": m.triangles_submitted,
            "engine_counter_vram_mb": m.vram_allocated_mb,
            "device_local_usage_mib": r.device_local_usage_mib(),
            "png": png.map(|p| p.to_string_lossy().replace('\\', "/")),
        }))
    }

    fn m34_rtx(
        &mut self,
        cam: &Camera,
        w: u32,
        h: u32,
        frames: usize,
        budget: RayBudgetPreset,
        png: Option<&Path>,
    ) -> anyhow::Result<Value> {
        let r = self
            .renderer
            .as_mut()
            .ok_or_else(|| anyhow::anyhow!("renderer missing"))?;
        if !r.rt_hw_enabled {
            return Ok(json!({"skipped": "rt_hw_disabled"}));
        }
        r.reset_rtx_temporal_history();
        let mut gpu = Vec::new();
        let mut wall = Vec::new();
        let mut last = None;
        let warm = 12;
        for f in 0..(warm + frames) {
            let t = Instant::now();
            let m =
                r.render_production_rtx_frame(&self.ctx, cam, w, h, budget, true, false, None)?;
            if f >= warm {
                wall.push(t.elapsed().as_secs_f64() * 1e3);
                gpu.push(m.gpu_total_ms);
            }
            last = Some(m);
        }
        if let Some(p) = png {
            let _ =
                r.render_production_rtx_frame(&self.ctx, cam, w, h, budget, true, false, Some(p))?;
        }
        let m = last.unwrap_or_default();
        Ok(json!({
            "resolution": [w, h],
            "budget": format!("{budget:?}"),
            "gpu": frame_stats(&gpu),
            "wall_incl_sync": frame_stats(&wall),
            "gpu_blas_tlas_ms": m.gpu_blas_tlas_ms,
            "gpu_rayquery_ms": m.gpu_rayquery_ms,
            "gpu_denoise_ms": m.gpu_temporal_denoise_ms,
            "gpu_resolve_ms": m.gpu_hdr_resolve_ms,
            "rays_per_pixel": m.actual_rays_per_pixel,
            "rays": m.gpu_actual_rays_traced,
            "scene_triangles": m.scene_triangles,
            "blas_tlas_vram_mib": m.blas_tlas_vram_bytes as f64 / 1048576.0,
            "device_local_usage_mib": r.device_local_usage_mib(),
            "png": png.map(|p| p.to_string_lossy().replace('\\', "/")),
        }))
    }

    fn m34_tsr(
        &mut self,
        cam: &Camera,
        w: u32,
        h: u32,
        scale: f32,
        frames: usize,
        png: Option<&Path>,
    ) -> anyhow::Result<Value> {
        let r = self
            .renderer
            .as_mut()
            .ok_or_else(|| anyhow::anyhow!("renderer missing"))?;
        if !r.rt_hw_enabled {
            return Ok(json!({"skipped": "rt_hw_disabled"}));
        }
        r.reset_rtx_temporal_history();
        let mut gpu = Vec::new();
        let mut last = None;
        let warm = 10;
        for f in 0..(warm + frames) {
            let save = if f + 1 == warm + frames { png } else { None };
            let m = r.render_production_rtx_tsr_reconstructed_frame(
                &self.ctx,
                cam,
                w,
                h,
                scale,
                0.22,
                RayBudgetPreset::Performance1Spp,
                save,
            )?;
            if f >= warm {
                gpu.push(m.gpu_total_ms);
            }
            last = Some(m);
        }
        let m = last.unwrap_or_default();
        Ok(json!({
            "output": [m.output_width, m.output_height],
            "internal": [m.internal_width, m.internal_height],
            "internal_scale": scale,
            "gpu": frame_stats(&gpu),
            "gpu_rtx_internal_ms": m.gpu_rtx_internal_ms,
            "gpu_tsr_ms": m.gpu_tsr_reconstruct_ms,
            "device_local_usage_mib": r.device_local_usage_mib(),
            "png": png.map(|p| p.to_string_lossy().replace('\\', "/")),
        }))
    }

    fn m34_apply_quality(&mut self) {
        if let Some(r) = self.renderer.as_mut() {
            r.settings.apply_graphics_profile(GraphicsProfileKind::High);
            r.settings.tone_mapper = ToneMapperKind::AgX;
            r.settings.exposure = 1.05;
        }
    }

    /// WS01 / WS36: baseline matrix on the real-asset scenes.
    pub fn run_mandato34_baseline(&mut self, tag: &str) -> anyhow::Result<()> {
        let user = self.m34_user_dir()?;
        let out = PathBuf::from(OUT_ROOT).join(tag);
        let shots = out.join("screens");
        std::fs::create_dir_all(&shots)?;
        let git = std::process::Command::new("git")
            .args(["rev-parse", "--short", "HEAD"])
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default();
        let mut scenes_json = Vec::new();
        let mut csv = vec!["scene,mode,resolution,internal,avg_ms,median_ms,p95_ms,p99_ms,p999_ms,avg_fps,low1_fps,low01_fps,draws,tris,vram_mib,contaminated".to_string()];
        type Builder = fn(&EngineContext, &Path, &mut Camera) -> SceneManifest;
        let builders: [(&str, Builder); 3] = [
            ("interior", build_interior),
            ("village", build_village),
            ("characters", build_characters),
        ];
        for (slug, build) in builders {
            self.m34_reset_gpu_scene();
            let host_before = host_snapshot();
            let own_before = self
                .renderer
                .as_ref()
                .and_then(|r| r.device_local_usage_mib())
                .unwrap_or(0.0);
            let mut cam = Camera::default();
            let man = build(&self.ctx, &user, &mut cam);
            let release = self.m34_release_after_build();
            eprintln!("[M34][{tag}] scene {slug}: {} unique tris, {} entities, build {:.0} ms, release {:?}, notes {:?}", man.unique_source_triangles, man.entities, man.build_ms, release, man.notes);
            self.m34_apply_quality();
            let contam = contaminated(&host_before, own_before);
            let mut modes = serde_json::Map::new();
            let push_row = |mode: &str,
                            res: String,
                            internal: String,
                            v: &Value,
                            gpu_key: &str,
                            csv: &mut Vec<String>| {
                let g = &v[gpu_key];
                csv.push(format!(
                    "{slug},{mode},{res},{internal},{:.3},{:.3},{:.3},{:.3},{:.3},{:.1},{:.1},{:.1},{},{},{:.0},{contam}",
                    g["avg_ms"].as_f64().unwrap_or(0.0), g["median_ms"].as_f64().unwrap_or(0.0), g["p95_ms"].as_f64().unwrap_or(0.0),
                    g["p99_ms"].as_f64().unwrap_or(0.0), g["p999_ms"].as_f64().unwrap_or(0.0), g["avg_fps"].as_f64().unwrap_or(0.0),
                    g["low_1pct_fps"].as_f64().unwrap_or(0.0), g["low_01pct_fps"].as_f64().unwrap_or(0.0),
                    v["draw_calls"].as_u64().unwrap_or(0), v["triangles_rendered"].as_u64().or(v["triangles_submitted"].as_u64()).or(v["scene_triangles"].as_u64()).unwrap_or(0),
                    v["device_local_usage_mib"].as_f64().unwrap_or(0.0)
                ));
            };
            // Runtime (window swapchain) at 720p and 1080p.
            for (w, h) in [(1280u32, 720u32), (1920, 1080)] {
                let (aw, ah) = self.m34_resize_window(w, h);
                let v = self.m34_runtime_frames(&cam, 60, 300, true)?;
                push_row(
                    "raster_runtime_gpu",
                    format!("{aw}x{ah}"),
                    format!("{aw}x{ah}"),
                    &v,
                    "gpu_frame",
                    &mut csv,
                );
                push_row(
                    "raster_runtime_wall",
                    format!("{aw}x{ah}"),
                    format!("{aw}x{ah}"),
                    &v,
                    "wall_frame",
                    &mut csv,
                );
                modes.insert(format!("raster_runtime_{aw}x{ah}"), v);
            }
            self.m34_resize_window(1280, 720);
            // Offscreen raster forward pass at 4 resolutions.
            for (w, h) in [(1280u32, 720u32), (1920, 1080), (2560, 1440), (3840, 2160)] {
                let png = (w == 1920).then(|| shots.join(format!("{slug}_raster_1080p.png")));
                let v = self.m34_offscreen(&cam, w, h, 120, png.as_deref())?;
                push_row(
                    "raster_offscreen",
                    format!("{w}x{h}"),
                    format!("{w}x{h}"),
                    &v,
                    "gpu",
                    &mut csv,
                );
                modes.insert(format!("raster_offscreen_{w}x{h}"), v);
            }
            // Hardware RTX production path.
            for (w, h) in [(1280u32, 720u32), (1920, 1080), (2560, 1440)] {
                let png = (w == 1920).then(|| shots.join(format!("{slug}_rtx_1080p.png")));
                let v = self.m34_rtx(&cam, w, h, 90, RayBudgetPreset::Balanced, png.as_deref())?;
                push_row(
                    "rtx_balanced",
                    format!("{w}x{h}"),
                    format!("{w}x{h}"),
                    &v,
                    "gpu",
                    &mut csv,
                );
                modes.insert(format!("rtx_balanced_{w}x{h}"), v);
            }
            // DragonTSR reconstruction profiles.
            for (lbl, w, h, s) in [
                ("quality", 2560u32, 1440u32, 0.667f32),
                ("balanced", 2560, 1440, 0.58),
                ("performance", 2560, 1440, 0.5),
                ("performance", 3840, 2160, 0.5),
            ] {
                let png = (w == 3840).then(|| shots.join(format!("{slug}_tsr_4k_perf.png")));
                let v = self.m34_tsr(&cam, w, h, s, 60, png.as_deref())?;
                let internal = format!("{}x{}", v["internal"][0], v["internal"][1]);
                push_row(
                    &format!("tsr_{lbl}"),
                    format!("{w}x{h}"),
                    internal,
                    &v,
                    "gpu",
                    &mut csv,
                );
                modes.insert(format!("tsr_{lbl}_{w}x{h}"), v);
            }
            let host_after = host_snapshot();
            scenes_json.push(json!({
                "slug": slug,
                "manifest": man,
                "camera": {"position": cam.position.to_array(), "target": cam.target.to_array(), "fov": cam.fov_degrees},
                "host_before": host_before,
                "host_after": host_after,
                "contaminated": contam,
                "modes": modes,
            }));
            eprintln!("[M34][{tag}] scene {slug} done");
        }
        let gpu_name = self.gpu_caps.device_name.clone();
        let report = json!({
            "mandato": "MANDATO_34_WS01_WS36_BENCHMARK_MATRIX",
            "tag": tag,
            "git_commit": git,
            "gpu": gpu_name,
            "validation_layers_active": self.renderer.as_ref().map(|r| r.validation_layers_active),
            "memory_budget": self.renderer.as_ref().and_then(|r| r.query_memory_budget()),
            "methodology": {
                "raster_runtime": "render_frame loop on the window swapchain (shadows, culling, main pass, resolve when enabled, present). 60 warm-up + 300 measured frames with slow camera orbit. gpu_frame = timestamp(frame start..frame end) of completed frames; wall_frame = CPU wall time between frames; cpu_work_frame = wall minus fence/acquire/present waits.",
                "raster_offscreen": "benchmark_offscreen_raster_native: sky + forward PBR geometry into a DEVICE_LOCAL target at the exact resolution; no shadow pass / post chain inside the timed region (shadow map reused from warm-up frames). 8 warm-up + 120 measured submissions, fence-serialized.",
                "rtx": "render_production_rtx_frame (ray-query compute, Balanced budget, temporal on). 12 warm-up + 90 measured; synchronous submit+wait per frame.",
                "tsr": "render_production_rtx_tsr_reconstructed_frame, Performance1Spp internal budget, sharpening 0.22. 10 warm-up + 60 measured.",
                "fps": "avg_fps = 1000/avg_ms; low_1pct_fps = 1000/mean(slowest 1%); GPU-time FPS is GPU-bound throughput, not presented FPS.",
            },
            "scenes": scenes_json,
        });
        std::fs::write(
            out.join("benchmark_matrix.json"),
            serde_json::to_string_pretty(&report)?,
        )?;
        std::fs::write(out.join("benchmark_matrix.csv"), csv.join("\n"))?;
        eprintln!("[M34][{tag}] wrote {}", out.display());
        Ok(())
    }

    /// Quick visual check: one 1080p offscreen raster + one RTX frame per scene.
    pub fn run_mandato34_preview(&mut self, tag: &str) -> anyhow::Result<()> {
        let user = self.m34_user_dir()?;
        let out = PathBuf::from(OUT_ROOT).join(tag);
        std::fs::create_dir_all(&out)?;
        type Builder = fn(&EngineContext, &Path, &mut Camera) -> SceneManifest;
        let builders: [(&str, Builder); 3] = [
            ("interior", build_interior),
            ("village", build_village),
            ("characters", build_characters),
        ];
        let mut rep = Vec::new();
        for (slug, build) in builders {
            self.m34_reset_gpu_scene();
            let mut cam = Camera::default();
            let man = build(&self.ctx, &user, &mut cam);
            let _ = self.m34_release_after_build();
            self.m34_apply_quality();
            let ras = self.m34_offscreen(
                &cam,
                1920,
                1080,
                4,
                Some(&out.join(format!("{slug}_raster.png"))),
            )?;
            let rtx = self.m34_rtx(
                &cam,
                1280,
                720,
                8,
                RayBudgetPreset::Balanced,
                Some(&out.join(format!("{slug}_rtx.png"))),
            )?;
            eprintln!(
                "[M34][preview] {slug}: {} tris, notes {:?}",
                man.unique_source_triangles, man.notes
            );
            rep.push(json!({"slug": slug, "manifest": man, "camera": [cam.position.to_array(), cam.target.to_array()], "raster": ras, "rtx": rtx}));
        }
        std::fs::write(
            out.join("preview.json"),
            serde_json::to_string_pretty(&rep)?,
        )?;
        Ok(())
    }

    /// WS21 HDRI Studio: EXR import statistics, DDC, thumbnails, sun extraction and raster/RTX IBL renders.
    pub fn run_mandato34_hdri(&mut self, tag: &str) -> anyhow::Result<()> {
        use engine_render::hdri_studio;
        let user = self.m34_user_dir()?;
        let out = PathBuf::from(OUT_ROOT).join(tag);
        let thumbs = out.join("thumbs");
        std::fs::create_dir_all(&thumbs)?;
        let files = engine_assets::semantic_classifier::find_verified_hdri_files(&user);
        let ddc = hdri_studio::default_ddc_dir();
        let mut rows = Vec::new();
        // 1. Import statistics + DDC cold/warm + thumbnails (CPU only).
        for f in &files {
            let slug: String = f
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("hdri")
                .chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() {
                        c.to_ascii_lowercase()
                    } else {
                        '_'
                    }
                })
                .collect();
            let t = Instant::now();
            let (full, bad) = hdri_studio::decode_hdri_file(f)?;
            let decode_full_ms = t.elapsed().as_secs_f64() * 1e3;
            let stats_full = hdri_studio::compute_stats(
                &hdri_studio::downsample_equirect(&full, 2048, 1024),
                bad,
            );
            drop(full);
            // Cold (DDC entry removed first) and warm loads at 1024x512.
            let key_probe = hdri_studio::load_hdri_cached(f, 1024, Some(&ddc))?;
            if let Some(p) = key_probe.1.ddc_path.as_ref() {
                let _ = std::fs::remove_file(p);
            }
            let (img, cold) = hdri_studio::load_hdri_cached(f, 1024, Some(&ddc))?;
            let (_, warm) = hdri_studio::load_hdri_cached(f, 1024, Some(&ddc))?;
            let thumb = thumbs.join(format!("{slug}.png"));
            hdri_studio::write_thumbnail_png(&img, &thumb, 512, 0.0)?;
            let vault_thumb =
                PathBuf::from("Saved/DDC/thumbnails").join(format!("hdri_{slug}.png"));
            let _ = hdri_studio::write_thumbnail_png(&img, &vault_thumb, 256, 0.0);
            let mut sun_img = img.clone();
            let sun = hdri_studio::extract_sun(&mut sun_img, 3.0);
            eprintln!("[M34][hdri] {slug}: decode {decode_full_ms:.0} ms, cold {:.0} ms, warm {:.1} ms, DR {:.1} stops, sun {:?}",
                cold.total_ms, warm.total_ms, stats_full.dynamic_range_stops, sun.as_ref().map(|s| s.energy_fraction));
            rows.push(json!({
                "slug": slug, "file": f.display().to_string(),
                "bytes": std::fs::metadata(f).map(|m| m.len()).unwrap_or(0),
                "decode_full_res_ms": decode_full_ms,
                "stats_2048": stats_full,
                "cold_load": cold, "warm_load": warm,
                "sun_extraction": sun,
                "thumbnail": thumb.to_string_lossy().replace('\\', "/"),
            }));
        }
        // 2. GPU: studio scene lit by each HDRI (raster IBL + RTX), sun extracted into the key light.
        let mut renders = Vec::new();
        let mut cam = Camera::default();
        let _ = build_characters(&self.ctx, &user, &mut cam);
        {
            // Calibration spheres closer to camera for reflections.
            let mut w = self.ctx.world.write();
            let ids: Vec<engine_core::world::EntityId> = w.entities.keys().copied().collect();
            for id in ids {
                let Some(e) = w.get_mut(id) else { continue };
                if e.name == "CalibChrome" {
                    e.transform.position = Vec3::new(1.2, 0.35, 1.8);
                    e.transform.scale = Vec3::splat(0.7);
                }
                if e.name == "CalibGray" {
                    e.transform.position = Vec3::new(-1.2, 0.35, 1.8);
                    e.transform.scale = Vec3::splat(0.7);
                }
                if e.name == "Cyclorama" {
                    e.active = false;
                }
                if e.name.starts_with("M34_Fill") || e.name.starts_with("M34_Rim") {
                    e.active = false;
                }
            }
        }
        self.m34_apply_quality();
        let gpu_out = out.join("renders");
        std::fs::create_dir_all(&gpu_out)?;
        for (i, f) in files.iter().enumerate() {
            let slug = rows[i]["slug"].as_str().unwrap_or("hdri").to_string();
            let rot = 0.0f32;
            let rep = {
                let r = self
                    .renderer
                    .as_mut()
                    .ok_or_else(|| anyhow::anyhow!("renderer missing"))?;
                r.load_hdri_environment(f, rot, 1.0, true)?
            };
            self.m34_apply_sun_from_report(&rep, rot);
            let ras_png = gpu_out.join(format!("{slug}_raster_1080p.png"));
            let ras = self.m34_offscreen(&cam, 1920, 1080, 6, Some(&ras_png))?;
            let rtx_png = gpu_out.join(format!("{slug}_rtx_1080p.png"));
            let rtx = self.m34_rtx(
                &cam,
                1920,
                1080,
                16,
                RayBudgetPreset::Balanced,
                Some(&rtx_png),
            )?;
            renders.push(json!({"slug": slug, "bake": rep, "raster": ras, "rtx": rtx}));
        }
        // 3. Rotation proof on the first HDRI (raster): 0 vs 120 degrees must differ.
        let mut rotation = json!(null);
        if let Some(f) = files.first() {
            let mut pngs = Vec::new();
            for rot in [0.0f32, 120.0] {
                let rep = self
                    .renderer
                    .as_mut()
                    .unwrap()
                    .load_hdri_environment(f, rot, 1.0, true)?;
                self.m34_apply_sun_from_report(&rep, rot.to_radians());
                let p = gpu_out.join(format!("rotation_{}.png", rot as i32));
                self.m34_offscreen(&cam, 960, 540, 4, Some(&p))?;
                pngs.push(p);
            }
            let a = image::open(&pngs[0])?.into_rgba8();
            let b = image::open(&pngs[1])?.into_rgba8();
            rotation = json!({"psnr_0_vs_120_db": engine_render::image_metrics::compute_psnr_rgba8(a.as_raw(), b.as_raw())});
        }
        if let Some(r) = self.renderer.as_mut() {
            r.clear_hdri_environment();
        }
        std::fs::write(
            out.join("hdri_studio.json"),
            serde_json::to_string_pretty(&json!({
                "files": rows, "renders": renders, "rotation": rotation,
            }))?,
        )?;
        Ok(())
    }

    /// Drives the scene's first directional light from an extracted HDRI sun (direction, colour, intensity).
    pub fn m34_apply_sun_from_report(
        &mut self,
        rep: &engine_render::hdri_studio::HdriEnvironmentBakeReport,
        rotation_rad: f32,
    ) {
        let Some(sun) = rep.sun.as_ref() else { return };
        let (dir, col, intensity) =
            engine_render::hdri_studio::sun_to_directional_light(sun, rotation_rad);
        let mut w = self.ctx.world.write();
        let ids: Vec<engine_core::world::EntityId> = w
            .entities
            .iter()
            .filter(|(_, e)| {
                e.light
                    .as_ref()
                    .is_some_and(|l| l.kind == LightKind::Directional)
            })
            .map(|(id, _)| *id)
            .collect();
        if let Some(id) = ids.first() {
            // `get_mut` journals the change so the raster light cache and RTX scene signature refresh.
            if let Some(e) = w.get_mut(*id) {
                e.transform.rotation = Quat::from_rotation_arc(Vec3::NEG_Z, -dir);
                if let Some(l) = e.light.as_mut() {
                    l.color = col;
                    l.intensity = intensity;
                    l.cast_shadows = true;
                }
            }
        }
    }

    /// WS25/WS26: short lifetime stress intended to run under `VK_LAYER_KHRONOS_validation`
    /// (scene switches with full GPU release, HDRI swaps, swapchain resizes, raster + RTX + TSR frames).
    pub fn run_mandato34_validate(&mut self, tag: &str) -> anyhow::Result<()> {
        let user = self.m34_user_dir()?;
        let out = PathBuf::from(OUT_ROOT).join(tag);
        std::fs::create_dir_all(&out)?;
        let hdris = engine_assets::semantic_classifier::find_verified_hdri_files(&user);
        let validation = self
            .renderer
            .as_ref()
            .map(|r| r.validation_layers_active)
            .unwrap_or(false);
        let mut steps = Vec::new();
        type Builder = fn(&EngineContext, &Path, &mut Camera) -> SceneManifest;
        let builders: [(&str, Builder); 2] =
            [("characters", build_characters), ("village", build_village)];
        for cycle in 0..2usize {
            for (si, (slug, build)) in builders.iter().enumerate() {
                let mut cam = Camera::default();
                let _ = build(&self.ctx, &user, &mut cam);
                let rel = self.m34_release_after_build();
                self.m34_apply_quality();
                if let Some(h) = hdris.get((cycle * 2 + si) % hdris.len().max(1)) {
                    let rep = self.renderer.as_mut().unwrap().load_hdri_environment(
                        h,
                        30.0 * si as f32,
                        1.0,
                        true,
                    )?;
                    self.m34_apply_sun_from_report(&rep, (30.0 * si as f32).to_radians());
                }
                for (w, h) in [(1280u32, 720u32), (960, 540), (1600, 900)] {
                    self.m34_resize_window(w, h);
                    let _ = self.m34_runtime_frames(&cam, 2, 10, true)?;
                }
                let _ = self.m34_offscreen(&cam, 1280, 720, 3, None)?;
                let _ = self.m34_rtx(&cam, 960, 540, 4, RayBudgetPreset::Performance1Spp, None)?;
                let _ = self.m34_tsr(&cam, 1280, 720, 0.5, 3, None)?;
                let vram = self
                    .renderer
                    .as_ref()
                    .and_then(|r| r.device_local_usage_mib());
                eprintln!(
                    "[M34][validate] cycle {cycle} {slug}: release {rel:?}, vram {vram:?} MiB"
                );
                steps
                    .push(json!({"cycle": cycle, "scene": slug, "release": rel, "vram_mib": vram}));
            }
        }
        if let Some(r) = self.renderer.as_mut() {
            r.clear_hdri_environment();
        }
        self.m34_resize_window(1280, 720);
        let counts = self.renderer.as_ref().and_then(|r| r.validation_counts());
        std::fs::write(
            out.join("validate_run.json"),
            serde_json::to_string_pretty(&json!({
                "validation_layers_active": validation,
                "validation_counts_err_warn_perf": counts,
                "steps": steps,
            }))?,
        )?;
        anyhow::ensure!(
            counts.map(|c| c.0 == 0).unwrap_or(true),
            "Vulkan validation reported errors: {counts:?}"
        );
        Ok(())
    }

    /// WS37: timed soak cycling scenes, HDRIs, resolutions, RTX/TSR toggles and GPU release, sampling
    /// frame times, VRAM (VK_EXT_memory_budget), process working set, deferred queue and NaN checks.
    pub fn run_mandato34_soak(&mut self, tag: &str, minutes: f64) -> anyhow::Result<()> {
        let user = self.m34_user_dir()?;
        let out = PathBuf::from(OUT_ROOT).join(tag);
        std::fs::create_dir_all(&out)?;
        let hdris = engine_assets::semantic_classifier::find_verified_hdri_files(&user);
        let target = std::time::Duration::from_secs_f64((minutes * 60.0).max(10.0));
        let t0 = Instant::now();
        type Builder = fn(&EngineContext, &Path, &mut Camera) -> SceneManifest;
        let builders: [(&str, Builder); 3] = [
            ("characters", build_characters),
            ("village", build_village),
            ("interior", build_interior),
        ];
        let mut csv = vec!["elapsed_s,frames,scene_switches,scene,hdri_loads,resizes,gpu_ms,wall_ms,vram_mib,working_set_mib,deferred_pending,live_buffers,live_images,nan_inf,errors".to_string()];
        let (mut frames, mut switches, mut hdri_loads, mut resizes, mut nan_inf, mut errors) =
            (0u64, 0u64, 0u64, 0u64, 0u64, 0u64);
        let mut scene_idx = 0usize;
        let mut cam = Camera::default();
        let mut cur = builders[0].0;
        let _ = (builders[0].1)(&self.ctx, &user, &mut cam);
        let _ = self.m34_release_after_build();
        self.m34_apply_quality();
        let mut last_sample = Instant::now() - std::time::Duration::from_secs(60);
        let mut gpu_window: Vec<f64> = Vec::new();
        let mut wall_window: Vec<f64> = Vec::new();
        let mut phase = 0u64;
        while t0.elapsed() < target {
            phase += 1;
            // Every ~45 s: next scene (full release); every phase: HDRI / resolution / mode rotation.
            if phase % 6 == 0 {
                scene_idx = (scene_idx + 1) % builders.len();
                cur = builders[scene_idx].0;
                cam = Camera::default();
                let _ = (builders[scene_idx].1)(&self.ctx, &user, &mut cam);
                let _ = self.m34_release_after_build();
                self.m34_apply_quality();
                switches += 1;
            }
            if cur != "interior" && !hdris.is_empty() && phase % 2 == 0 {
                let h = &hdris[(phase as usize / 2) % hdris.len()];
                let rot = (phase as f32 * 37.0) % 360.0;
                match self
                    .renderer
                    .as_mut()
                    .unwrap()
                    .load_hdri_environment(h, rot, 1.0, true)
                {
                    Ok(rep) => {
                        self.m34_apply_sun_from_report(&rep, rot.to_radians());
                        hdri_loads += 1;
                    }
                    Err(e) => {
                        errors += 1;
                        eprintln!("[M34][soak] hdri error {e:#}");
                    }
                }
            } else if cur == "interior" {
                if let Some(r) = self.renderer.as_mut() {
                    r.clear_hdri_environment();
                }
            }
            let sizes = [(1280u32, 720u32), (1600, 900), (1920, 1080), (1024, 576)];
            let (w, h) = sizes[(phase as usize) % sizes.len()];
            self.m34_resize_window(w, h);
            resizes += 1;
            // Raster runtime burst with camera motion.
            let r = self.renderer.as_mut().unwrap();
            let base = cam.clone();
            for i in 0..240u32 {
                let mut c = base.clone();
                let a = (frames as f32 + i as f32) * 0.004;
                c.position = base.target + Quat::from_rotation_y(a) * (base.position - base.target);
                let t = Instant::now();
                if let Err(e) = r.render_frame(&self.ctx, &c, None, None, &[], 1.0, 1.0 / 60.0) {
                    errors += 1;
                    eprintln!("[M34][soak] render_frame error {e:#}");
                    break;
                }
                wall_window.push(t.elapsed().as_secs_f64() * 1e3);
                if r.last_gpu_frame_ms > 0.0 {
                    gpu_window.push(r.last_gpu_frame_ms);
                }
                frames += 1;
            }
            // RTX + TSR burst (toggle) with NaN/Inf probe on the HDR buffer.
            if r.rt_hw_enabled {
                let tsr = phase % 3 == 0;
                for _ in 0..20 {
                    let res = if tsr {
                        r.render_production_rtx_tsr_reconstructed_frame(
                            &self.ctx,
                            &cam,
                            1920,
                            1080,
                            0.5,
                            0.22,
                            RayBudgetPreset::Performance1Spp,
                            None,
                        )
                        .map(|_| ())
                    } else {
                        r.render_production_rtx_frame(
                            &self.ctx,
                            &cam,
                            1280,
                            720,
                            RayBudgetPreset::Performance1Spp,
                            true,
                            false,
                            None,
                        )
                        .map(|_| ())
                    };
                    if let Err(e) = res {
                        errors += 1;
                        eprintln!("[M34][soak] rtx error {e:#}");
                        break;
                    }
                    frames += 1;
                }
                if !tsr {
                    if let Ok((_, _, bad)) = r.readback_rtx_hdr_linear_patch(0.5, 0.5, 8) {
                        nan_inf += bad as u64;
                    }
                }
            }
            if last_sample.elapsed().as_secs_f64() >= 15.0 {
                last_sample = Instant::now();
                let r = self.renderer.as_ref().unwrap();
                let st = r.vram_stats();
                let gs = frame_stats(&gpu_window);
                let ws = frame_stats(&wall_window);
                let row = format!(
                    "{:.1},{frames},{switches},{cur},{hdri_loads},{resizes},{:.3},{:.3},{:.0},{:.0},{},{},{},{nan_inf},{errors}",
                    t0.elapsed().as_secs_f64(), gs.avg_ms, ws.avg_ms,
                    r.device_local_usage_mib().unwrap_or(-1.0), process_working_set_mib().unwrap_or(-1.0),
                    st.deferred_pending, st.live_buffers, st.live_images,
                );
                eprintln!("[M34][soak] {row}");
                csv.push(row);
                gpu_window.clear();
                wall_window.clear();
                std::fs::write(out.join("soak_timeline.csv"), csv.join("\n"))?;
            }
        }
        let summary = json!({
            "requested_minutes": minutes,
            "elapsed_s": t0.elapsed().as_secs_f64(),
            "frames": frames, "scene_switches": switches, "hdri_loads": hdri_loads, "resizes": resizes,
            "nan_inf_pixels": nan_inf, "errors": errors,
            "validation_layers_active": self.renderer.as_ref().map(|r| r.validation_layers_active),
            "host_end": host_snapshot(),
        });
        std::fs::write(out.join("soak_timeline.csv"), csv.join("\n"))?;
        std::fs::write(
            out.join("soak_summary.json"),
            serde_json::to_string_pretty(&summary)?,
        )?;
        anyhow::ensure!(
            errors == 0 && nan_inf == 0,
            "soak finished with {errors} errors and {nan_inf} NaN/Inf pixels"
        );
        Ok(())
    }

    /// WS32: Builds and renders all 10 curated Dragon Graphics Showcase vertical slices (1080p Raster + RTX)
    /// using `D:\materiale-per-engine` (read-only) + licence-verified CC0/Khronos assets where user categories are absent.
    pub fn run_mandato34_showcase(&mut self, tag: &str) -> anyhow::Result<()> {
        let user = self.m34_user_dir()?;
        let out = PathBuf::from(OUT_ROOT).join(tag);
        let shots = out.join("slices");
        std::fs::create_dir_all(&shots)?;
        let kh = PathBuf::from(PACK_ROOT).join("khronos_gltf");
        let ph = PathBuf::from(PACK_ROOT).join("polyhaven_models");
        let mut results = Vec::new();

        for idx in 0..10usize {
            let mut cam = Camera::default();
            let mut hdri_file: Option<PathBuf> = None;
            let mut hdri_int = 1.0f32;
            let hdri_rot = 0.0f32;
            let mut fog_density = 0.004f32;
            let mut tonemap = ToneMapperKind::AgX;

            let (slug, provenance, man) = match idx {
                0 => {
                    let m = build_interior(&self.ctx, &user, &mut cam);
                    (
                        "01_architectural_interior",
                        "USER_LOCAL (modernlivingroom.glb)",
                        m,
                    )
                }
                1 => {
                    let t0 = Instant::now();
                    ensure_m34_materials(&self.ctx);
                    let pbr = register_polyhaven_pbr_materials(&self.ctx);
                    let mut m = SceneManifest {
                        name: "02_automotive_studio".into(),
                        ..Default::default()
                    };
                    let mut w = World::new("M34_02_AutoStudio");
                    let floor = if pbr.iter().any(|x| x == "ph_marble_01") {
                        "ph_marble_01"
                    } else {
                        "m34_studio_floor"
                    };
                    boxe(
                        &mut w,
                        "MarbleFloor",
                        "cube",
                        floor,
                        Vec3::new(0.0, -0.05, 0.0),
                        Vec3::new(16.0, 0.1, 14.0),
                    );
                    boxe(
                        &mut w,
                        "CalibGray",
                        "sphere",
                        "m34_gray18",
                        Vec3::new(-2.8, 0.3, 1.6),
                        Vec3::splat(0.6),
                    );
                    boxe(
                        &mut w,
                        "CalibChrome",
                        "sphere",
                        "m34_chrome",
                        Vec3::new(2.8, 0.3, 1.6),
                        Vec3::splat(0.6),
                    );
                    spawn(
                        &self.ctx,
                        &mut w,
                        &mut m,
                        "m34_auto_toycar",
                        Some(kh.join("ToyCar.glb")),
                        Vec3::new(-0.6, 0.0, 0.2),
                        -32.0,
                        1.45,
                    );
                    spawn(
                        &self.ctx,
                        &mut w,
                        &mut m,
                        "m34_auto_truck",
                        Some(kh.join("CesiumMilkTruck.glb")),
                        Vec3::new(2.0, 0.0, -1.6),
                        -140.0,
                        2.3,
                    );
                    light(
                        &mut w,
                        "KeySun",
                        Vec3::new(-3.0, 5.0, 4.0),
                        Quat::from_euler(glam::EulerRot::YXZ, 0.5, -0.7, 0.0),
                        LightKind::Directional,
                        [1.0, 0.97, 0.93],
                        3.4,
                        50.0,
                        true,
                    );
                    cam.position = Vec3::new(-2.4, 1.6, 4.8);
                    cam.target = Vec3::new(0.2, 0.8, -0.3);
                    finalize(&self.ctx, w, &mut m, t0);
                    hdri_file = find_user_file(&user, "docklands_02_4k.exr");
                    (
                        "02_automotive_studio",
                        "CC0/Khronos (ToyCar, CesiumMilkTruck, PH marble) + USER_LOCAL EXR",
                        m,
                    )
                }
                2 => {
                    let m = build_characters(&self.ctx, &user, &mut cam);
                    {
                        let mut w = self.ctx.world.write();
                        let ids: Vec<_> = w.entities.keys().copied().collect();
                        for id in ids {
                            if let Some(e) = w.get_mut(id) {
                                if e.name == "Cyclorama" {
                                    e.active = false;
                                }
                            }
                        }
                    }
                    hdri_file = find_user_file(&user, "bellapais_abbey_cloister_4k.exr");
                    (
                        "03_character_portrait_studio",
                        "USER_LOCAL (fsb_operator, base_mesh, sword_08, bellapais EXR)",
                        m,
                    )
                }
                3 => {
                    let mut m = build_village(&self.ctx, &user, &mut cam);
                    {
                        let mut w = self.ctx.world.write();
                        for (i, (rel, pos, h)) in [
                            (
                                "anthurium_botany_01/anthurium_botany_01.gltf",
                                Vec3::new(-3.5, 0.0, 6.2),
                                1.2,
                            ),
                            (
                                "calathea_orbifolia_01/calathea_orbifolia_01.gltf",
                                Vec3::new(3.8, 0.0, 6.0),
                                1.1,
                            ),
                            (
                                "celandine_01/celandine_01.gltf",
                                Vec3::new(0.5, 0.0, 7.0),
                                0.7,
                            ),
                            (
                                "dead_quiver_trunk/dead_quiver_trunk.gltf",
                                Vec3::new(10.0, 0.0, -2.0),
                                4.2,
                            ),
                        ]
                        .into_iter()
                        .enumerate()
                        {
                            let p = ph.join(rel);
                            if p.is_file() {
                                let _ = spawn_real_gltf_asset(&self.ctx, &mut w, &format!("m34_forest_veg_{i}"), &p, pos, 40.0 * i as f32, h, Some(engine_core::material::MaterialShadingModel::TwoSidedFoliage));
                            }
                        }
                        m.entities = w.entities.len();
                    }
                    hdri_file = find_user_file(&user, "valley_of_desolation_4k.exr");
                    fog_density = 0.012;
                    ("04_forest_and_nature", "USER_LOCAL (Cozy Stone Village House, valley EXR) + CC0 Poly Haven foliage/rocks", m)
                }
                4 => {
                    let t0 = Instant::now();
                    ensure_m34_materials(&self.ctx);
                    let pbr = register_polyhaven_pbr_materials(&self.ctx);
                    let mut m = SceneManifest {
                        name: "05_urban_environment".into(),
                        ..Default::default()
                    };
                    let mut w = World::new("M34_05_Urban");
                    let road = if pbr.iter().any(|x| x == "ph_asphalt_wet") {
                        "ph_asphalt_wet"
                    } else {
                        "m34_studio_floor"
                    };
                    let walk = if pbr.iter().any(|x| x == "ph_cobblestone_floor_05") {
                        "ph_cobblestone_floor_05"
                    } else {
                        "m34_gray18"
                    };
                    boxe(
                        &mut w,
                        "Road",
                        "cube",
                        road,
                        Vec3::new(0.0, -0.05, 5.0),
                        Vec3::new(40.0, 0.1, 10.0),
                    );
                    boxe(
                        &mut w,
                        "Sidewalk",
                        "cube",
                        walk,
                        Vec3::new(0.0, 0.04, -4.0),
                        Vec3::new(40.0, 0.18, 12.0),
                    );
                    spawn(
                        &self.ctx,
                        &mut w,
                        &mut m,
                        "m34_urb_house",
                        find_user_file(&user, "Cozy Stone Village House.glb"),
                        Vec3::new(0.0, 0.12, -5.0),
                        0.0,
                        0.0,
                    );
                    spawn(
                        &self.ctx,
                        &mut w,
                        &mut m,
                        "m34_urb_truck",
                        Some(kh.join("CesiumMilkTruck.glb")),
                        Vec3::new(5.5, 0.0, 5.2),
                        -160.0,
                        2.4,
                    );
                    spawn(
                        &self.ctx,
                        &mut w,
                        &mut m,
                        "m34_urb_car",
                        Some(kh.join("ToyCar.glb")),
                        Vec3::new(-4.5, 0.0, 6.2),
                        20.0,
                        1.4,
                    );
                    light(
                        &mut w,
                        "Sun",
                        Vec3::new(14.0, 18.0, 14.0),
                        Quat::from_euler(glam::EulerRot::YXZ, -0.7, -0.6, 0.0),
                        LightKind::Directional,
                        [1.0, 0.94, 0.84],
                        4.2,
                        120.0,
                        true,
                    );
                    light(
                        &mut w,
                        "Street1",
                        Vec3::new(-6.0, 3.8, 2.5),
                        Quat::IDENTITY,
                        LightKind::Point,
                        [1.0, 0.80, 0.52],
                        18.0,
                        16.0,
                        false,
                    );
                    light(
                        &mut w,
                        "Street2",
                        Vec3::new(6.0, 3.8, 2.5),
                        Quat::IDENTITY,
                        LightKind::Point,
                        [1.0, 0.80, 0.52],
                        18.0,
                        16.0,
                        false,
                    );
                    cam.position = Vec3::new(-9.0, 3.0, 14.0);
                    cam.target = Vec3::new(0.0, 2.0, -2.0);
                    finalize(&self.ctx, w, &mut m, t0);
                    hdri_file = find_user_file(&user, "docklands_02_4k.exr");
                    ("05_urban_environment", "USER_LOCAL (Cozy Stone Village House, docklands EXR) + CC0/Khronos vehicles & PBR", m)
                }
                5 => {
                    let t0 = Instant::now();
                    ensure_m34_materials(&self.ctx);
                    {
                        let mut mats = self.ctx.materials.write();
                        let mut water =
                            Material::preset("m34_water_mirror", PhysicalSurfaceType::Water);
                        water.base_color = [0.06, 0.22, 0.28, 0.82];
                        water.linear_color_factors = true;
                        water.metallic = 0.0;
                        water.roughness = 0.04;
                        water.pbr_ext.transmission = 0.78;
                        water.pbr_ext.ior = 1.333;
                        mats.insert(water);
                        let mut glass =
                            Material::preset("m34_crystal_glass", PhysicalSurfaceType::Glass);
                        glass.base_color = [0.90, 0.96, 1.0, 0.45];
                        glass.linear_color_factors = true;
                        glass.roughness = 0.03;
                        glass.pbr_ext.transmission = 0.94;
                        glass.pbr_ext.ior = 1.52;
                        mats.insert(glass);
                    }
                    let mut m = SceneManifest {
                        name: "06_water_and_reflections".into(),
                        ..Default::default()
                    };
                    let mut w = World::new("M34_06_Water");
                    boxe(
                        &mut w,
                        "PoolBed",
                        "cube",
                        "m34_gray18",
                        Vec3::new(0.0, -0.5, 0.0),
                        Vec3::new(18.0, 0.2, 18.0),
                    );
                    boxe(
                        &mut w,
                        "WaterSurface",
                        "cube",
                        "m34_water_mirror",
                        Vec3::new(0.0, 0.0, 0.0),
                        Vec3::new(18.0, 0.04, 18.0),
                    );
                    boxe(
                        &mut w,
                        "GlassOrb",
                        "sphere",
                        "m34_crystal_glass",
                        Vec3::new(-1.3, 0.55, 0.4),
                        Vec3::splat(1.1),
                    );
                    boxe(
                        &mut w,
                        "ChromeOrb",
                        "sphere",
                        "m34_chrome",
                        Vec3::new(1.3, 0.55, 0.4),
                        Vec3::splat(1.1),
                    );
                    spawn(
                        &self.ctx,
                        &mut w,
                        &mut m,
                        "m34_water_dragon",
                        Some(kh.join("DragonAttenuation.glb")),
                        Vec3::new(0.0, 0.04, -0.6),
                        25.0,
                        1.35,
                    );
                    spawn(
                        &self.ctx,
                        &mut w,
                        &mut m,
                        "m34_water_sword",
                        find_user_file(&user, "sword_08.glb"),
                        Vec3::new(0.0, 0.05, 1.3),
                        75.0,
                        1.0,
                    );
                    light(
                        &mut w,
                        "Sun",
                        Vec3::new(8.0, 10.0, 8.0),
                        Quat::from_euler(glam::EulerRot::YXZ, -0.7, -0.55, 0.0),
                        LightKind::Directional,
                        [1.0, 0.92, 0.80],
                        4.0,
                        80.0,
                        true,
                    );
                    cam.position = Vec3::new(0.0, 1.65, 4.4);
                    cam.target = Vec3::new(0.0, 0.65, 0.0);
                    finalize(&self.ctx, w, &mut m, t0);
                    hdri_file = find_user_file(&user, "sundowner_overlook_4k.exr");
                    ("06_water_and_reflections", "USER_LOCAL (sword_08, sundowner EXR) + Khronos DragonAttenuation + refractive PBR", m)
                }
                6 => {
                    let t0 = Instant::now();
                    ensure_m34_materials(&self.ctx);
                    {
                        let mut mats = self.ctx.materials.write();
                        let mut neon =
                            Material::preset("m34_neon_cyan", PhysicalSurfaceType::Custom);
                        neon.base_color = [0.05, 0.85, 1.0, 1.0];
                        neon.emissive = [0.1, 0.9, 1.0];
                        neon.emissive_strength = 6.0;
                        mats.insert(neon);
                        let mut amber =
                            Material::preset("m34_neon_amber", PhysicalSurfaceType::Custom);
                        amber.base_color = [1.0, 0.55, 0.1, 1.0];
                        amber.emissive = [1.0, 0.52, 0.12];
                        amber.emissive_strength = 6.0;
                        mats.insert(amber);
                    }
                    let mut m = SceneManifest {
                        name: "07_night_lighting_stress".into(),
                        ..Default::default()
                    };
                    let mut w = World::new("M34_07_NightStress");
                    boxe(
                        &mut w,
                        "NightFloor",
                        "cube",
                        "m34_studio_floor",
                        Vec3::new(0.0, -0.05, 0.0),
                        Vec3::new(22.0, 0.1, 22.0),
                    );
                    spawn(
                        &self.ctx,
                        &mut w,
                        &mut m,
                        "m34_night_op",
                        find_user_file(&user, "fsb_operator.glb"),
                        Vec3::new(-0.9, 0.0, 0.0),
                        15.0,
                        1.82,
                    );
                    spawn(
                        &self.ctx,
                        &mut w,
                        &mut m,
                        "m34_night_base",
                        find_user_file(&user, "base_mesh.glb"),
                        Vec3::new(0.9, 0.0, 0.0),
                        -15.0,
                        1.78,
                    );
                    // 8 dynamic multi-color lights + emissive pylons
                    let colors = [
                        [1.0, 0.35, 0.15],
                        [0.15, 0.75, 1.0],
                        [1.0, 0.85, 0.35],
                        [0.85, 0.25, 1.0],
                        [0.2, 1.0, 0.5],
                        [1.0, 0.25, 0.45],
                        [0.35, 0.65, 1.0],
                        [1.0, 0.65, 0.25],
                    ];
                    for i in 0..8usize {
                        let a = (i as f32) * std::f32::consts::TAU / 8.0;
                        let p = Vec3::new(a.cos() * 4.2, 2.2, a.sin() * 4.2);
                        light(
                            &mut w,
                            &format!("NightLight_{i}"),
                            p,
                            Quat::IDENTITY,
                            LightKind::Point,
                            colors[i],
                            14.0,
                            12.0,
                            i < 3,
                        );
                        boxe(
                            &mut w,
                            &format!("Pylon_{i}"),
                            "cube",
                            if i % 2 == 0 {
                                "m34_neon_cyan"
                            } else {
                                "m34_neon_amber"
                            },
                            Vec3::new(p.x, 1.1, p.z),
                            Vec3::new(0.18, 2.2, 0.18),
                        );
                    }
                    light(
                        &mut w,
                        "MoonDim",
                        Vec3::new(8.0, 12.0, 8.0),
                        Quat::from_euler(glam::EulerRot::YXZ, -0.6, -0.7, 0.0),
                        LightKind::Directional,
                        [0.35, 0.48, 0.78],
                        0.35,
                        60.0,
                        true,
                    );
                    cam.position = Vec3::new(0.0, 1.8, 6.2);
                    cam.target = Vec3::new(0.0, 1.0, 0.0);
                    finalize(&self.ctx, w, &mut m, t0);
                    hdri_file = find_user_file(&user, "aarfontein_dawn_4k.exr");
                    hdri_int = 0.22;
                    fog_density = 0.018;
                    (
                        "07_night_lighting_stress",
                        "USER_LOCAL (fsb_operator, base_mesh, aarfontein EXR) + 8 dynamic lights",
                        m,
                    )
                }
                7 => {
                    let m = build_massive(&self.ctx, &user, &mut cam, 5_000_000);
                    hdri_file = find_user_file(&user, "bellapais_abbey_ruins_4k.exr");
                    (
                        "08_massive_geometry_streaming",
                        "USER_LOCAL (all 5 GLBs instanced >5M tris, bellapais ruins EXR)",
                        m,
                    )
                }
                8 => {
                    let t0 = Instant::now();
                    ensure_m34_materials(&self.ctx);
                    let mut m = SceneManifest {
                        name: "09_anime_and_stylized".into(),
                        ..Default::default()
                    };
                    let mut w = World::new("M34_09_Anime");
                    boxe(
                        &mut w,
                        "AnimeFloor",
                        "cube",
                        "m34_studio_floor",
                        Vec3::new(0.0, -0.05, 0.0),
                        Vec3::new(14.0, 0.1, 12.0),
                    );
                    if let Some(p) = find_user_file(&user, "base_mesh.glb") {
                        if let Ok(st) = spawn_real_gltf_asset(
                            &self.ctx,
                            &mut w,
                            "m34_anime_hero",
                            &p,
                            Vec3::new(-0.7, 0.0, 0.0),
                            14.0,
                            1.8,
                            Some(engine_core::material::MaterialShadingModel::StylizedAnime),
                        ) {
                            m.unique_source_triangles += st.triangles;
                            m.models.push(st);
                        }
                    }
                    let fox = kh.join("Fox.glb");
                    if fox.is_file() {
                        if let Ok(st) = spawn_real_gltf_asset(
                            &self.ctx,
                            &mut w,
                            "m34_anime_fox",
                            &fox,
                            Vec3::new(1.1, 0.0, 0.4),
                            -35.0,
                            0.95,
                            Some(engine_core::material::MaterialShadingModel::StylizedAnime),
                        ) {
                            m.unique_source_triangles += st.triangles;
                            m.models.push(st);
                        }
                    }
                    light(
                        &mut w,
                        "AnimeKey",
                        Vec3::new(3.0, 4.0, 3.0),
                        Quat::from_euler(glam::EulerRot::YXZ, -0.6, -0.5, 0.0),
                        LightKind::Directional,
                        [1.0, 0.96, 0.90],
                        4.0,
                        40.0,
                        true,
                    );
                    cam.position = Vec3::new(0.1, 1.25, 3.8);
                    cam.target = Vec3::new(0.1, 0.95, 0.0);
                    finalize(&self.ctx, w, &mut m, t0);
                    tonemap = ToneMapperKind::Artistic;
                    hdri_file = find_user_file(&user, "sundowner_overlook_4k.exr");
                    (
                        "09_anime_and_stylized",
                        "USER_LOCAL (base_mesh cel-shaded, sundowner EXR) + Khronos Fox",
                        m,
                    )
                }
                _ => {
                    let t0 = Instant::now();
                    ensure_m34_materials(&self.ctx);
                    let mut m = SceneManifest {
                        name: "10_pbr_material_laboratory".into(),
                        ..Default::default()
                    };
                    let mut w = World::new("M34_10_PbrLab");
                    boxe(
                        &mut w,
                        "LabFloor",
                        "cube",
                        "m34_studio_floor",
                        Vec3::new(0.0, -0.05, 0.0),
                        Vec3::new(16.0, 0.1, 12.0),
                    );
                    // 5x2 Roughness x Metallic sweep + 6 specialized BRDF spheres (ClearCoat, Aniso, Sheen, Iridescence, Glass, Pearl)
                    {
                        let mut mats = self.ctx.materials.write();
                        for r_i in 0..5usize {
                            for m_i in 0..2usize {
                                let name = format!("m34_lab_r{r_i}_m{m_i}");
                                let mut mat = Material::preset(&name, PhysicalSurfaceType::Metal);
                                mat.base_color = if m_i == 1 {
                                    [0.95, 0.78, 0.36, 1.0]
                                } else {
                                    [0.75, 0.16, 0.14, 1.0]
                                };
                                mat.linear_color_factors = true;
                                mat.metallic = m_i as f32;
                                mat.roughness = 0.08 + r_i as f32 * 0.22;
                                mats.insert(mat);
                            }
                        }
                        let mut cc =
                            Material::preset("m34_lab_clearcoat", PhysicalSurfaceType::Metal);
                        cc.base_color = [0.72, 0.06, 0.08, 1.0];
                        cc.linear_color_factors = true;
                        cc.metallic = 0.35;
                        cc.roughness = 0.25;
                        cc.pbr_ext.clearcoat = 1.0;
                        mats.insert(cc);
                        let mut an = Material::preset("m34_lab_aniso", PhysicalSurfaceType::Iron);
                        an.base_color = [0.85, 0.86, 0.88, 1.0];
                        an.linear_color_factors = true;
                        an.metallic = 1.0;
                        an.roughness = 0.28;
                        an.pbr_ext.anisotropy = 0.85;
                        mats.insert(an);
                        let mut sh = Material::preset("m34_lab_sheen", PhysicalSurfaceType::Fabric);
                        sh.base_color = [0.22, 0.08, 0.38, 1.0];
                        sh.linear_color_factors = true;
                        sh.metallic = 0.0;
                        sh.roughness = 0.72;
                        sh.pbr_ext.sheen_color = [0.85, 0.72, 1.0];
                        mats.insert(sh);
                        let mut ir = Material::preset("m34_lab_irid", PhysicalSurfaceType::Metal);
                        ir.base_color = [0.18, 0.22, 0.26, 1.0];
                        ir.linear_color_factors = true;
                        ir.metallic = 0.85;
                        ir.roughness = 0.14;
                        ir.pbr_ext.iridescence = 1.0;
                        mats.insert(ir);
                        let mut gl = Material::preset("m34_lab_glass", PhysicalSurfaceType::Glass);
                        gl.base_color = [0.92, 0.98, 1.0, 0.35];
                        gl.linear_color_factors = true;
                        gl.metallic = 0.0;
                        gl.roughness = 0.03;
                        gl.pbr_ext.transmission = 0.95;
                        gl.pbr_ext.ior = 1.52;
                        mats.insert(gl);
                        let mut pr = Material::preset("m34_lab_pearl", PhysicalSurfaceType::Metal);
                        pr.base_color = [0.06, 0.24, 0.52, 1.0];
                        pr.linear_color_factors = true;
                        pr.metallic = 0.65;
                        pr.roughness = 0.18;
                        pr.pbr_ext.clearcoat = 1.0;
                        pr.pbr_ext.iridescence = 0.85;
                        mats.insert(pr);
                    }
                    for r_i in 0..5usize {
                        for m_i in 0..2usize {
                            boxe(
                                &mut w,
                                &format!("Sweep_{r_i}_{m_i}"),
                                "sphere",
                                &format!("m34_lab_r{r_i}_m{m_i}"),
                                Vec3::new((r_i as f32 - 2.0) * 1.05, 0.5 + m_i as f32 * 1.1, -1.2),
                                Vec3::splat(0.75),
                            );
                        }
                    }
                    let specials = [
                        "m34_lab_clearcoat",
                        "m34_lab_aniso",
                        "m34_lab_sheen",
                        "m34_lab_irid",
                        "m34_lab_glass",
                        "m34_lab_pearl",
                    ];
                    for (i, mat_n) in specials.iter().enumerate() {
                        boxe(
                            &mut w,
                            &format!("Special_{i}"),
                            "sphere",
                            mat_n,
                            Vec3::new((i as f32 - 2.5) * 1.05, 0.45, 0.7),
                            Vec3::splat(0.75),
                        );
                    }
                    light(
                        &mut w,
                        "LabKey",
                        Vec3::new(3.0, 5.0, 4.0),
                        Quat::from_euler(glam::EulerRot::YXZ, -0.5, -0.6, 0.0),
                        LightKind::Directional,
                        [1.0, 0.96, 0.92],
                        3.8,
                        40.0,
                        true,
                    );
                    cam.position = Vec3::new(0.0, 1.75, 5.4);
                    cam.target = Vec3::new(0.0, 0.85, -0.2);
                    finalize(&self.ctx, w, &mut m, t0);
                    hdri_file = find_user_file(&user, "sundowner_overlook_4k.exr");
                    (
                        "10_pbr_material_laboratory",
                        "Engine PBR Calibration Grid (16 BRDF lobes) + USER_LOCAL EXR",
                        m,
                    )
                }
            };

            let _ = self.m34_release_after_build();
            self.m34_apply_quality();
            if let Some(r) = self.renderer.as_mut() {
                r.settings.tone_mapper = tonemap;
                r.settings.fog_density = fog_density;
            }
            if let Some(ref hf) = hdri_file {
                let rep = self
                    .renderer
                    .as_mut()
                    .unwrap()
                    .load_hdri_environment(hf, hdri_rot, hdri_int, true)?;
                if idx != 6 {
                    self.m34_apply_sun_from_report(&rep, hdri_rot.to_radians());
                }
            } else if let Some(r) = self.renderer.as_mut() {
                r.clear_hdri_environment();
            }
            let ras_png = shots.join(format!("{slug}_raster_1080p.png"));
            let ras = self.m34_offscreen(&cam, 1920, 1080, 6, Some(&ras_png))?;
            let rtx_png = shots.join(format!("{slug}_rtx_1080p.png"));
            let rtx = if idx == 7 {
                json!({"skipped": "5M massive geometry benchmarked in scale ladder"})
            } else {
                self.m34_rtx(
                    &cam,
                    1920,
                    1080,
                    16,
                    RayBudgetPreset::Balanced,
                    Some(&rtx_png),
                )?
            };
            eprintln!(
                "[M34][showcase {}/10] {}: raster {:.2} ms | rtx {:?}",
                idx + 1,
                slug,
                ras["gpu"]["avg_ms"].as_f64().unwrap_or(0.0),
                rtx["gpu"]["avg_ms"].as_f64()
            );
            results.push(json!({
                "index": idx + 1, "slug": slug, "provenance": provenance,
                "manifest": man, "raster": ras, "rtx": rtx,
            }));
        }
        if let Some(r) = self.renderer.as_mut() {
            r.clear_hdri_environment();
        }
        std::fs::write(
            out.join("showcase_10_slices.json"),
            serde_json::to_string_pretty(&json!({"slices": results}))?,
        )?;
        Ok(())
    }

    /// WS34 + WS35: Shared-World Path Tracer Convergence (64 / 128 / 256 SPP) vs Raster HDRI IBL vs Hardware RTX,
    /// with PSNR, SSIM, RMSE and amplified RGB difference heatmaps.
    pub fn run_mandato34_pathtracer(&mut self, tag: &str) -> anyhow::Result<()> {
        let user = self.m34_user_dir()?;
        let out = PathBuf::from(OUT_ROOT).join(tag);
        std::fs::create_dir_all(&out)?;
        ensure_m34_materials(&self.ctx);
        let mut cam = Camera::default();
        {
            let mut w = World::new("M34_SharedPTReference");
            boxe(
                &mut w,
                "Floor",
                "cube",
                "m34_gray18",
                Vec3::new(0.0, -0.1, 0.0),
                Vec3::new(10.0, 0.2, 10.0),
            );
            boxe(
                &mut w,
                "Wall",
                "cube",
                "m34_cyclorama",
                Vec3::new(0.0, 2.0, -2.6),
                Vec3::new(10.0, 4.0, 0.2),
            );
            boxe(
                &mut w,
                "GrayBall",
                "sphere",
                "m34_gray18",
                Vec3::new(-1.1, 0.55, 0.0),
                Vec3::splat(1.1),
            );
            boxe(
                &mut w,
                "ChromeBall",
                "sphere",
                "m34_chrome",
                Vec3::new(0.0, 0.55, 0.0),
                Vec3::splat(1.1),
            );
            {
                let mut mats = self.ctx.materials.write();
                let mut red = Material::preset("m34_pt_red", PhysicalSurfaceType::Plastic);
                red.base_color = [0.78, 0.10, 0.08, 1.0];
                red.linear_color_factors = true;
                red.roughness = 0.22;
                mats.insert(red);
            }
            boxe(
                &mut w,
                "RedBall",
                "sphere",
                "m34_pt_red",
                Vec3::new(1.1, 0.55, 0.0),
                Vec3::splat(1.1),
            );
            light(
                &mut w,
                "Key",
                Vec3::new(2.5, 3.6, 2.8),
                Quat::IDENTITY,
                LightKind::Point,
                [1.0, 0.94, 0.86],
                18.0,
                20.0,
                true,
            );
            *self.ctx.world.write() = w;
            cam.position = Vec3::new(0.0, 1.25, 3.4);
            cam.target = Vec3::new(0.0, 0.58, 0.0);
        }
        let _ = self.m34_release_after_build();
        self.m34_apply_quality();
        let hdri = find_user_file(&user, "bellapais_abbey_cloister_4k.exr");
        if let Some(ref hf) = hdri {
            let _ = self
                .renderer
                .as_mut()
                .unwrap()
                .load_hdri_environment(hf, 0.0, 1.0, false)?;
        }
        let p_ras = out.join("ref_raster_512.png");
        let p_rtx = out.join("ref_rtx_512.png");
        let _ = self.m34_offscreen(&cam, 512, 512, 4, Some(&p_ras))?;
        let _ = self.m34_rtx(
            &cam,
            512,
            512,
            24,
            RayBudgetPreset::HighQuality,
            Some(&p_rtx),
        )?;
        if let Some(r) = self.renderer.as_mut() {
            r.clear_hdri_environment();
        }
        let mut pt = engine_render::path_tracer::build_pt_scene_from_world(&self.ctx, &cam, 16_384);
        if let Some(ref hf) = hdri {
            let _ = pt.load_hdri(hf, 0.0, 1.0);
        }
        let mut spp_runs = Vec::new();
        let mut p_pt_last = out.join("ref_pt_256spp_512.png");
        for spp in [64u32, 128, 256] {
            let p = out.join(format!("ref_pt_{spp}spp_512.png"));
            let t0 = Instant::now();
            pt.render_to_png(&p, 512, 512, spp, 5, 1.05, ToneMapperKind::AgX)?;
            let sec = t0.elapsed().as_secs_f64();
            eprintln!("[M34][pathtracer] {spp} SPP -> {sec:.2} s");
            spp_runs.push(json!({"spp": spp, "elapsed_s": sec, "png": p.to_string_lossy().replace('\\', "/")}));
            p_pt_last = p;
        }
        let metrics_and_diff = |a_path: &Path,
                                b_path: &Path,
                                diff_path: &Path|
         -> anyhow::Result<Value> {
            let a = image::open(a_path)?.into_rgba8();
            let b = image::open(b_path)?.into_rgba8();
            let psnr = engine_render::image_metrics::compute_psnr_rgba8(a.as_raw(), b.as_raw());
            let ssim = engine_render::image_metrics::compute_ssim_rgba8(a.as_raw(), b.as_raw());
            let mut mse = 0.0f64;
            let mut diff_buf = vec![0u8; a.as_raw().len()];
            for i in (0..a.as_raw().len()).step_by(4) {
                let mut dmax = 0u8;
                for c in 0..3 {
                    let d =
                        (a.as_raw()[i + c] as i32 - b.as_raw()[i + c] as i32).unsigned_abs() as u8;
                    mse += (d as f64 / 255.0).powi(2);
                    dmax = dmax.max(d);
                    diff_buf[i + c] = d.saturating_mul(4);
                }
                diff_buf[i + 3] = 255;
            }
            let rmse = (mse / ((a.width() * a.height() * 3) as f64)).sqrt();
            image::save_buffer_with_format(
                diff_path,
                &diff_buf,
                a.width(),
                a.height(),
                image::ColorType::Rgba8,
                image::ImageFormat::Png,
            )?;
            Ok(
                json!({"psnr_db": psnr, "ssim": ssim, "rmse": rmse, "diff_heatmap": diff_path.to_string_lossy().replace('\\', "/")}),
            )
        };
        let p64 = out.join("ref_pt_64spp_512.png");
        let p128 = out.join("ref_pt_128spp_512.png");
        let rep = json!({
            "spp_runs": spp_runs,
            "convergence_64_vs_256": metrics_and_diff(&p64, &p_pt_last, &out.join("diff_pt64_vs_pt256.png"))?,
            "convergence_128_vs_256": metrics_and_diff(&p128, &p_pt_last, &out.join("diff_pt128_vs_pt256.png"))?,
            "rtx_vs_pt256": metrics_and_diff(&p_rtx, &p_pt_last, &out.join("diff_rtx_vs_pt256.png"))?,
            "raster_vs_pt256": metrics_and_diff(&p_ras, &p_pt_last, &out.join("diff_raster_vs_pt256.png"))?,
            "raster_vs_rtx": metrics_and_diff(&p_ras, &p_rtx, &out.join("diff_raster_vs_rtx.png"))?,
        });
        std::fs::write(
            out.join("pathtracer_validation.json"),
            serde_json::to_string_pretty(&rep)?,
        )?;
        Ok(())
    }

    /// WS04: triangle ladder with real assets.
    pub fn run_mandato34_scale(&mut self, tag: &str) -> anyhow::Result<()> {
        let user = self.m34_user_dir()?;
        let out = PathBuf::from(OUT_ROOT).join(tag);
        std::fs::create_dir_all(&out)?;
        let mut rows = Vec::new();
        let mut csv = vec!["target_tris,instanced_tris,unique_tris,runtime_gpu_avg_ms,runtime_gpu_p99_ms,runtime_wall_avg_ms,cpu_work_avg_ms,draws,tris_rendered,offscreen1080_avg_ms,vram_mib,rtx1080_avg_ms,blas_tlas_mib".to_string()];
        let budget_mib = self
            .renderer
            .as_ref()
            .and_then(|r| r.query_memory_budget())
            .map(|h| {
                h.iter()
                    .filter(|x| x.device_local)
                    .map(|x| x.budget_bytes as f64)
                    .sum::<f64>()
                    / 1048576.0
            })
            .unwrap_or(11000.0);
        for target in [
            100_000usize,
            500_000,
            1_000_000,
            2_000_000,
            5_000_000,
            10_000_000,
            25_000_000,
            50_000_000,
        ] {
            self.m34_reset_gpu_scene();
            let mut cam = Camera::default();
            let man = build_massive(&self.ctx, &user, &mut cam, target);
            let _ = self.m34_release_after_build();
            self.m34_apply_quality();
            self.m34_resize_window(1280, 720);
            let rt = match self.m34_runtime_frames(&cam, 30, 120, false) {
                Ok(v) => v,
                Err(e) => {
                    rows.push(json!({"target": target, "error": format!("{e:#}")}));
                    eprintln!("[M34][scale] {target}: runtime error {e:#} — stopping ladder");
                    break;
                }
            };
            let vram = rt["device_local_usage_mib"].as_f64().unwrap_or(0.0);
            let off = self.m34_offscreen(&cam, 1920, 1080, 30, None)?;
            // RTX only while BLAS/TLAS memory stays comfortably within budget (< 70%).
            let rtx = if vram < budget_mib * 0.55 && man.instanced_triangles <= 25_000_000 {
                match self.m34_rtx(&cam, 1920, 1080, 20, RayBudgetPreset::Performance1Spp, None) {
                    Ok(v) => v,
                    Err(e) => json!({"error": format!("{e:#}")}),
                }
            } else {
                json!({"skipped": format!("VRAM guard: {vram:.0} MiB used of {budget_mib:.0} MiB budget")})
            };
            csv.push(format!(
                "{target},{},{},{:.3},{:.3},{:.3},{:.3},{},{},{:.3},{:.0},{:.3},{:.1}",
                man.instanced_triangles,
                man.unique_source_triangles,
                rt["gpu_frame"]["avg_ms"].as_f64().unwrap_or(0.0),
                rt["gpu_frame"]["p99_ms"].as_f64().unwrap_or(0.0),
                rt["wall_frame"]["avg_ms"].as_f64().unwrap_or(0.0),
                rt["cpu_work_frame"]["avg_ms"].as_f64().unwrap_or(0.0),
                rt["draw_calls"],
                rt["triangles_rendered"],
                off["gpu"]["avg_ms"].as_f64().unwrap_or(0.0),
                vram,
                rtx["gpu"]["avg_ms"].as_f64().unwrap_or(0.0),
                rtx["blas_tlas_vram_mib"].as_f64().unwrap_or(0.0),
            ));
            eprintln!("[M34][scale] {target}: {}", csv.last().unwrap());
            rows.push(json!({"target": target, "manifest": man, "runtime_720p": rt, "offscreen_1080p": off, "rtx_1080p": rtx}));
            if vram > budget_mib * 0.80 {
                eprintln!("[M34][scale] stopping: VRAM {vram:.0} MiB > 80% of budget");
                break;
            }
        }
        std::fs::write(
            out.join("geometry_scale.json"),
            serde_json::to_string_pretty(&json!({"budget_mib": budget_mib, "rows": rows}))?,
        )?;
        std::fs::write(out.join("geometry_scale.csv"), csv.join("\n"))?;
        Ok(())
    }

    pub fn run_mandato34(&mut self, cmd: &str) -> anyhow::Result<()> {
        let mut parts = cmd.splitn(3, ':');
        let sub = parts.next().unwrap_or("");
        let tag = parts
            .next()
            .filter(|t| !t.is_empty())
            .unwrap_or("run")
            .to_string();
        let minutes: f64 = parts.next().and_then(|m| m.parse().ok()).unwrap_or(5.0);
        match sub {
            "baseline" => self.run_mandato34_baseline(&tag),
            "scale" => self.run_mandato34_scale(&tag),
            "preview" => self.run_mandato34_preview(&tag),
            "hdri" => self.run_mandato34_hdri(&tag),
            "validate" => self.run_mandato34_validate(&tag),
            "soak" => self.run_mandato34_soak(&tag, minutes),
            "showcase" => self.run_mandato34_showcase(&tag),
            "pathtracer" => self.run_mandato34_pathtracer(&tag),
            other => anyhow::bail!("unknown --mandato34 command '{other}'"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_stats_percentiles_and_lows() {
        let mut v: Vec<f64> = vec![10.0; 990];
        v.extend(std::iter::repeat(40.0).take(10));
        let s = frame_stats(&v);
        assert_eq!(s.frames, 1000);
        assert!((s.median_ms - 10.0).abs() < 1e-9);
        assert!((s.p99_ms - 10.0).abs() < 1e-9);
        assert!((s.p999_ms - 40.0).abs() < 1e-9);
        assert!((s.low_1pct_fps - 25.0).abs() < 1e-6);
        assert_eq!(s.stutter_frames, 10);
    }
}
