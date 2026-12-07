//! UE5-Style Embedded 3D Viewport for Blueprint Classes (`blueprint_viewport.rs`).
//! Renders an interactive, orbitable 3D preview of the Blueprint's skeletal/static meshes,
//! UE5 collision capsule, perspective floor grid, RGB axes, and Components hierarchy overlay.

use crate::theme;
use egui::{Align2, Color32, FontId, Pos2, Rect, Rounding, Sense, Shape, Stroke, Vec2};
use engine_core::EngineContext;
use glam::{Mat4, Vec3, Vec4};

#[derive(Debug, Clone)]
pub struct BlueprintViewportState {
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    pub target_y: f32,
    pub wireframe: bool,
    pub show_grid: bool,
    pub show_capsule: bool,
    pub selected_component: usize,
}

impl Default for BlueprintViewportState {
    fn default() -> Self {
        Self {
            yaw: 0.55,
            pitch: 0.28,
            distance: 3.4,
            target_y: 0.95,
            wireframe: false,
            show_grid: true,
            show_capsule: true,
            selected_component: 0,
        }
    }
}

/// Renders the embedded UE5 Blueprint 3D Viewport inside `ui`.
pub fn draw_blueprint_3d_viewport(
    ui: &mut egui::Ui,
    bp_name: &str,
    size: Vec2,
    state: &mut BlueprintViewportState,
    ctx: &EngineContext,
) {
    // 1. Viewport Top Controls Bar
    ui.horizontal(|ui| {
        ui.selectable_value(&mut state.wireframe, false, "Lit");
        ui.selectable_value(&mut state.wireframe, true, "Wireframe");
        ui.separator();
        ui.checkbox(&mut state.show_grid, "Grid");
        ui.checkbox(&mut state.show_capsule, "Collision Capsule");
        ui.separator();
        if ui.small_button("Reset View").clicked() {
            let wf = state.wireframe;
            *state = BlueprintViewportState { wireframe: wf, ..Default::default() };
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.small(
                egui::RichText::new("Drag: Orbit  |  Wheel: Zoom")
                    .color(Color32::from_rgb(145, 155, 170)),
            );
        });
    });
    ui.add_space(2.0);

    let vp_size = Vec2::new(size.x.max(200.0), (size.y - 26.0).max(160.0));
    let (rect, resp) = ui.allocate_exact_size(vp_size, Sense::click_and_drag());

    // Orbit & Zoom controls
    if resp.dragged() {
        let d = resp.drag_delta();
        state.yaw -= d.x * 0.012;
        state.pitch = (state.pitch + d.y * 0.010).clamp(-1.1, 1.35);
    }
    if resp.hovered() {
        let scroll = ui.input(|i| i.raw_scroll_delta.y);
        if scroll.abs() > 0.1 {
            state.distance = (state.distance * (1.0 - scroll * 0.0015)).clamp(1.2, 12.0);
        }
    }

    let p = ui.painter_at(rect);

    // UE5 Studio Gradient Background
    p.rect_filled(rect, Rounding::same(4.0), Color32::from_rgb(20, 23, 29));
    let horizon = Rect::from_min_max(rect.min, Pos2::new(rect.right(), rect.top() + rect.height() * 0.55));
    p.rect_filled(horizon, Rounding::ZERO, Color32::from_rgb(26, 31, 40));

    // Build 3D Perspective Camera
    let target = Vec3::new(0.0, state.target_y, 0.0);
    let cam_pos = target
        + Vec3::new(
            state.yaw.sin() * state.pitch.cos() * state.distance,
            state.pitch.sin() * state.distance,
            state.yaw.cos() * state.pitch.cos() * state.distance,
        );
    let aspect = (rect.width() / rect.height().max(1.0)).max(0.2);
    let view = Mat4::look_at_rh(cam_pos, target, Vec3::Y);
    let proj = Mat4::perspective_rh(48.0_f32.to_radians(), aspect, 0.1, 80.0);
    let vp = proj * view;

    let project = |wpos: Vec3| -> Option<(Pos2, f32)> {
        if !wpos.is_finite() {
            return None;
        }
        let c = vp * Vec4::new(wpos.x, wpos.y, wpos.z, 1.0);
        if c.w <= 0.20 {
            return None;
        }
        let ndc = c.truncate() / c.w;
        if !ndc.is_finite() || ndc.x.abs() > 2.2 || ndc.y.abs() > 2.2 {
            return None;
        }
        let sx = rect.left() + (ndc.x * 0.5 + 0.5) * rect.width();
        let sy = rect.top() + (0.5 - ndc.y * 0.5) * rect.height();
        Some((Pos2::new(sx, sy), ndc.z))
    };

    // 2. 3D Floor Grid + RGB Origin Axes
    if state.show_grid {
        let grid_col = Color32::from_rgba_unmultiplied(95, 108, 126, 75);
        for i in -5..=5 {
            let f = i as f32 * 0.5;
            if let (Some((a, _)), Some((b, _))) = (project(Vec3::new(f, 0.0, -2.5)), project(Vec3::new(f, 0.0, 2.5))) {
                p.line_segment([a, b], Stroke::new(1.0_f32, grid_col));
            }
            if let (Some((a, _)), Some((b, _))) = (project(Vec3::new(-2.5, 0.0, f)), project(Vec3::new(2.5, 0.0, f))) {
                p.line_segment([a, b], Stroke::new(1.0_f32, grid_col));
            }
        }
        if let Some((o, _)) = project(Vec3::ZERO) {
            if let Some((x, _)) = project(Vec3::new(1.2, 0.0, 0.0)) {
                p.line_segment([o, x], Stroke::new(2.0_f32, theme::UE5_AXIS_X));
            }
            if let Some((y, _)) = project(Vec3::new(0.0, 1.2, 0.0)) {
                p.line_segment([o, y], Stroke::new(2.0_f32, theme::UE5_AXIS_Y));
            }
            if let Some((z, _)) = project(Vec3::new(0.0, 0.0, 1.2)) {
                p.line_segment([o, z], Stroke::new(2.0_f32, theme::UE5_AXIS_Z));
            }
        }
    }

    // 3. Gather Blueprint Meshes & Component Types from `ctx.meshes` / `bp_name`
    let lower_bp = bp_name.to_lowercase();
    let is_player_start = lower_bp.contains("playerstart") || lower_bp.contains("player_start");
    let is_first_person = lower_bp.contains("firstperson") || lower_bp.contains("fps");
    let is_zombie = lower_bp.contains("zombie");
    let is_third_person = !is_first_person
        && !is_player_start
        && !is_zombie
        && (lower_bp.contains("thirdperson") || lower_bp.contains("character") || lower_bp.contains("player"));
    let is_light_bp = lower_bp.contains("lantern") || lower_bp.contains("light");
    let is_camera_zone = lower_bp.contains("camerazone") || lower_bp.contains("trigger");
    let is_prerendered_mgr = lower_bp.contains("prerenderedlevelmanager") || lower_bp.contains("levelmanager");
    let is_pickup = lower_bp.contains("pickup");
    let is_jump_pad = lower_bp.contains("jumppad");
    let is_door = lower_bp.contains("door");
    let is_typewriter = lower_bp.contains("typewriter") || lower_bp.contains("save");
    let is_target_pillar = lower_bp.contains("targetpillar") || lower_bp.contains("pillar");
    let is_character_bp = is_first_person || is_third_person || is_zombie || is_player_start;
    let is_gizmo_only_bp = is_first_person || is_light_bp || is_camera_zone || is_prerendered_mgr;

    let mut preview_meshes: Vec<(engine_core::mesh::MeshData, Color32)> = Vec::new();
    let world_mesh_match: Option<String> = {
        let w = ctx.world.read();
        w.entities
            .values()
            .find(|e| e.class_name == bp_name || e.name == bp_name)
            .and_then(|e| e.mesh.clone())
    };
    if !is_gizmo_only_bp {
        let meshes = ctx.meshes.read();
        if is_zombie {
            let prefix = meshes
                .keys()
                .find(|k| k.starts_with("Zombie_"))
                .and_then(|k| {
                    let mut parts = k.splitn(3, '_');
                    Some(format!("{}_{}_", parts.next()?, parts.next()?))
                })
                .unwrap_or_else(|| "Zombie_1_".to_string());
            for (k, m) in meshes.iter() {
                if k.starts_with(&prefix) {
                    preview_meshes.push((m.clone(), Color32::from_rgb(138, 152, 128)));
                }
            }
        } else if is_third_person {
            for (k, m) in meshes.iter() {
                if k.starts_with("Remy_") {
                    let col = if k.to_lowercase().contains("top") {
                        Color32::from_rgb(185, 130, 88)
                    } else if k.to_lowercase().contains("bottom") {
                        Color32::from_rgb(76, 98, 135)
                    } else if k.to_lowercase().contains("hair") {
                        Color32::from_rgb(65, 50, 42)
                    } else {
                        Color32::from_rgb(208, 174, 148)
                    };
                    preview_meshes.push((m.clone(), col));
                }
            }
        } else if is_pickup {
            if let Some(m) = meshes.get("sphere") {
                preview_meshes.push((m.clone(), Color32::from_rgb(232, 192, 68)));
            }
        } else if is_jump_pad {
            if let Some(m) = meshes.get("cylinder") {
                preview_meshes.push((m.clone(), Color32::from_rgb(56, 175, 228)));
            }
        } else if is_door {
            if let Some(m) = meshes.get("cube") {
                preview_meshes.push((m.clone(), Color32::from_rgb(138, 92, 58)));
            }
        } else if is_typewriter {
            if let Some(m) = meshes.get("cube") {
                preview_meshes.push((m.clone(), Color32::from_rgb(122, 132, 145)));
            }
        } else if is_target_pillar {
            if let Some(m) = meshes.get("cube") {
                preview_meshes.push((m.clone(), Color32::from_rgb(168, 162, 156)));
            }
        } else if let Some(ref wm) = world_mesh_match {
            if let Some(m) = meshes.get(wm) {
                preview_meshes.push((m.clone(), Color32::from_rgb(132, 168, 212)));
            }
        }
        if preview_meshes.is_empty() {
            if let Some(m) = meshes.get("cube") {
                preview_meshes.push((m.clone(), Color32::from_rgb(112, 158, 212)));
            }
        }
    }

    // Normalize preview meshes so they sit neatly on Y=0 with height ~1.80m
    let total_tris: usize = preview_meshes.iter().map(|(m, _)| m.indices.len() / 3).sum();
    if !preview_meshes.is_empty() {
        let mut min_b = Vec3::splat(f32::INFINITY);
        let mut max_b = Vec3::splat(f32::NEG_INFINITY);
        for (m, _) in &preview_meshes {
            let a = m.aabb();
            min_b = min_b.min(a.min);
            max_b = max_b.max(a.max);
        }
        let raw_h = (max_b.y - min_b.y).max(0.01);
        let norm_scale = 1.80 / raw_h;
        let center_xz = Vec3::new((min_b.x + max_b.x) * 0.5, min_b.y, (min_b.z + max_b.z) * 0.5);

        // Render full solid mesh without sparse confetti holes (backface culling halves triangle count)
        let light_dir = Vec3::new(0.55, 0.78, 0.48).normalize();
        let stride = if total_tris > 150_000 { 2 } else { 1 };
        let is_skinned_char = is_third_person || lower_bp.contains("zombie");
        let max_edge_sq = if is_skinned_char { 0.35 * 0.35 } else { 100.0 };
        let mut tris: Vec<(f32, [Pos2; 3], Color32)> = Vec::with_capacity((total_tris / (stride * 2)).max(256));

        for (m, base_col) in &preview_meshes {
            let tri_cnt = m.indices.len() / 3;
            for ti in (0..tri_cnt).step_by(stride) {
                let i0 = m.indices[ti * 3] as usize;
                let i1 = m.indices[ti * 3 + 1] as usize;
                let i2 = m.indices[ti * 3 + 2] as usize;
                if i0 >= m.vertices.len() || i1 >= m.vertices.len() || i2 >= m.vertices.len() {
                    continue;
                }
                let v0 = (Vec3::from_array(m.vertices[i0].position) - center_xz) * norm_scale;
                let v1 = (Vec3::from_array(m.vertices[i1].position) - center_xz) * norm_scale;
                let v2 = (Vec3::from_array(m.vertices[i2].position) - center_xz) * norm_scale;
                if !v0.is_finite()
                    || !v1.is_finite()
                    || !v2.is_finite()
                    || v0.distance_squared(v1) > max_edge_sq
                    || v1.distance_squared(v2) > max_edge_sq
                    || v2.distance_squared(v0) > max_edge_sq
                {
                    continue;
                }

                let n = (v1 - v0).cross(v2 - v0).normalize_or_zero();
                let centroid = (v0 + v1 + v2) / 3.0;
                if !state.wireframe && n.dot(cam_pos - centroid) < -0.05 {
                    continue;
                }
                let (Some((p0, z0)), Some((p1, z1)), Some((p2, z2))) = (project(v0), project(v1), project(v2)) else {
                    continue;
                };
                let avg_z = (z0 + z1 + z2) / 3.0;
                let ndl = n.dot(light_dir).max(0.0);
                let hemi = 0.28 + 0.72 * ndl;
                let col = Color32::from_rgb(
                    ((base_col.r() as f32 * hemi).min(255.0)) as u8,
                    ((base_col.g() as f32 * hemi).min(255.0)) as u8,
                    ((base_col.b() as f32 * hemi).min(255.0)) as u8,
                );
                tris.push((avg_z, [p0, p1, p2], col));
            }
        }
        tris.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));

        if state.wireframe {
            let wc = Color32::from_rgba_unmultiplied(64, 212, 255, 190);
            for (_, pts, _) in tris {
                p.line_segment([pts[0], pts[1]], Stroke::new(1.0_f32, wc));
                p.line_segment([pts[1], pts[2]], Stroke::new(1.0_f32, wc));
                p.line_segment([pts[2], pts[0]], Stroke::new(1.0_f32, wc));
            }
        } else {
            // Render all triangles in a single raw `egui::Mesh` (zero convex_polygon feather-miter ray glitches + 10x faster!)
            let mut egui_mesh = egui::epaint::Mesh::default();
            egui_mesh.vertices.reserve(tris.len() * 3);
            egui_mesh.indices.reserve(tris.len() * 3);
            let white_uv = egui::epaint::WHITE_UV;
            for (_, pts, col) in tris {
                let e1 = pts[1] - pts[0];
                let e2 = pts[2] - pts[0];
                let area2 = (e1.x * e2.y - e1.y * e2.x).abs();
                if area2 < 0.05 {
                    continue;
                }
                let base = egui_mesh.vertices.len() as u32;
                for &pt in &pts {
                    egui_mesh.vertices.push(egui::epaint::Vertex {
                        pos: pt,
                        uv: white_uv,
                        color: col,
                    });
                }
                egui_mesh.indices.extend_from_slice(&[base, base + 1, base + 2]);
            }
            if !egui_mesh.indices.is_empty() {
                p.add(Shape::mesh(egui_mesh));
            }
        }
    }

    // 3b. UE5 3D Camera Component (+ SpringArm boom for ThirdPerson, eye-level Camera for FirstPerson)
    let draw_camera_3d = |cam_origin: Vec3, forward: Vec3, label: &str| {
        let fwd = forward.normalize_or_zero();
        let right = fwd.cross(Vec3::Y).normalize_or_zero();
        let up = right.cross(fwd).normalize_or_zero();

        // Camera body wireframe box (0.26m x 0.18m x 0.34m)
        let hx = right * 0.13;
        let hy = up * 0.09;
        let hz = fwd * 0.17;
        let corners = [
            cam_origin - hx - hy - hz,
            cam_origin + hx - hy - hz,
            cam_origin + hx + hy - hz,
            cam_origin - hx + hy - hz,
            cam_origin - hx - hy + hz,
            cam_origin + hx - hy + hz,
            cam_origin + hx + hy + hz,
            cam_origin - hx + hy + hz,
        ];
        let body_stroke = Stroke::new(1.8_f32, Color32::from_rgb(225, 232, 245));
        let edges = [
            (0, 1), (1, 2), (2, 3), (3, 0),
            (4, 5), (5, 6), (6, 7), (7, 4),
            (0, 4), (1, 5), (2, 6), (3, 7),
        ];
        for (a, b) in edges {
            if let (Some((pa, _)), Some((pb, _))) = (project(corners[a]), project(corners[b])) {
                p.line_segment([pa, pb], body_stroke);
            }
        }

        // Camera lens frustum pyramid pointing along `fwd`
        let lens_tip = cam_origin + fwd * 0.18;
        let far_center = lens_tip + fwd * 0.85;
        let fw = right * 0.42;
        let fh = up * 0.25;
        let far_pts = [
            far_center - fw - fh,
            far_center + fw - fh,
            far_center + fw + fh,
            far_center - fw + fh,
        ];
        let frustum_stroke = Stroke::new(1.3_f32, Color32::from_rgba_unmultiplied(92, 198, 255, 220));
        if let Some((tip_2d, _)) = project(lens_tip) {
            for &fp in &far_pts {
                if let Some((fp_2d, _)) = project(fp) {
                    p.line_segment([tip_2d, fp_2d], frustum_stroke);
                }
            }
        }
        for i in 0..4 {
            if let (Some((a, _)), Some((b, _))) = (project(far_pts[i]), project(far_pts[(i + 1) % 4])) {
                p.line_segment([a, b], frustum_stroke);
            }
        }
        if let Some((lbl_pos, _)) = project(cam_origin + up * 0.22) {
            p.text(
                lbl_pos,
                Align2::CENTER_BOTTOM,
                label,
                FontId::proportional(11.0),
                Color32::from_rgb(130, 214, 255),
            );
        }
    };

    // 3c. UE5 3D Component Gizmos (PointLight Attenuation Sphere, Trigger Volume Box, CineCamera, Jump Arrow, SphereCollision)
    let draw_box_3d = |center: Vec3, half: Vec3, col: Color32, width: f32, label: Option<&str>| {
        let c = [
            center + Vec3::new(-half.x, -half.y, -half.z),
            center + Vec3::new( half.x, -half.y, -half.z),
            center + Vec3::new( half.x,  half.y, -half.z),
            center + Vec3::new(-half.x,  half.y, -half.z),
            center + Vec3::new(-half.x, -half.y,  half.z),
            center + Vec3::new( half.x, -half.y,  half.z),
            center + Vec3::new( half.x,  half.y,  half.z),
            center + Vec3::new(-half.x,  half.y,  half.z),
        ];
        for (a, b) in [
            (0, 1), (1, 2), (2, 3), (3, 0),
            (4, 5), (5, 6), (6, 7), (7, 4),
            (0, 4), (1, 5), (2, 6), (3, 7),
        ] {
            if let (Some((pa, _)), Some((pb, _))) = (project(c[a]), project(c[b])) {
                p.line_segment([pa, pb], Stroke::new(width, col));
            }
        }
        if let (Some(lbl), Some((top_pt, _))) = (label, project(center + Vec3::new(0.0, half.y + 0.16, 0.0))) {
            p.text(top_pt, Align2::CENTER_BOTTOM, lbl, FontId::proportional(11.0), col);
        }
    };

    let draw_sphere_3d = |center: Vec3, radius: f32, col: Color32, width: f32| {
        let segs = 28;
        for plane in 0..3 {
            let mut prev = None;
            for i in 0..=segs {
                let a = (i as f32 / segs as f32) * std::f32::consts::TAU;
                let offset = match plane {
                    0 => Vec3::new(a.cos() * radius, 0.0, a.sin() * radius),
                    1 => Vec3::new(a.cos() * radius, a.sin() * radius, 0.0),
                    _ => Vec3::new(0.0, a.sin() * radius, a.cos() * radius),
                };
                let cur = project(center + offset).map(|(pt, _)| pt);
                if let (Some(p0), Some(p1)) = (prev, cur) {
                    p.line_segment([p0, p1], Stroke::new(width, col));
                }
                prev = cur;
            }
        }
    };

    if is_first_person {
        // Eye-level FirstPersonCamera inside the capsule looking forward (-Z)
        draw_camera_3d(Vec3::new(0.0, 1.55, 0.0), -Vec3::Z, "FirstPersonCamera");
    } else if is_third_person {
        // UE5 Red SpringArm boom from shoulder pivot to over-the-shoulder FollowCamera
        let pivot = Vec3::new(0.0, 1.42, 0.0);
        let follow_cam = Vec3::new(0.35, 1.80, 1.85);
        if let (Some((a, _)), Some((b, _))) = (project(pivot), project(follow_cam)) {
            p.line_segment([a, b], Stroke::new(2.2_f32, Color32::from_rgb(235, 72, 72)));
        }
        draw_camera_3d(follow_cam, (pivot - follow_cam).normalize(), "FollowCamera");
    } else if is_light_bp {
        // UE5 PointLight Attenuation Sphere + Glowing Warm Lantern Bulb Core + Light Rays
        let bulb = Vec3::new(0.0, 1.10, 0.0);
        draw_sphere_3d(bulb, 1.25, Color32::from_rgba_unmultiplied(245, 190, 68, 155), 1.2);
        draw_sphere_3d(bulb, 0.24, Color32::from_rgb(255, 224, 128), 1.6);
        if let Some((cp, _)) = project(bulb) {
            p.circle_filled(cp, 14.0, Color32::from_rgba_unmultiplied(255, 198, 72, 85));
            p.circle_filled(cp, 6.5, Color32::from_rgb(255, 240, 185));
            p.text(
                cp + Vec2::new(0.0, -24.0),
                Align2::CENTER_BOTTOM,
                "PointLightComponent (Flicker)",
                FontId::proportional(11.0),
                Color32::from_rgb(255, 215, 115),
            );
        }
        for dir in [
            Vec3::X, -Vec3::X, Vec3::Y, -Vec3::Y, Vec3::Z, -Vec3::Z,
            Vec3::new(0.7, 0.7, 0.0), Vec3::new(-0.7, 0.7, 0.0),
        ] {
            if let (Some((a, _)), Some((b, _))) = (project(bulb + dir * 0.26), project(bulb + dir * 0.52)) {
                p.line_segment([a, b], Stroke::new(1.3_f32, Color32::from_rgb(255, 215, 102)));
            }
        }
    } else if is_camera_zone {
        // UE5 Orange BoxTrigger Volume + Fixed CineCameraComponent aimed into the zone
        let zone_center = Vec3::new(0.0, 0.90, 0.0);
        draw_box_3d(
            zone_center,
            Vec3::new(1.05, 0.90, 1.05),
            Color32::from_rgb(245, 165, 52),
            1.6,
            Some("BoxTriggerComponent"),
        );
        let cam_p = Vec3::new(1.45, 1.75, 1.45);
        draw_camera_3d(cam_p, (zone_center - cam_p).normalize(), "FixedCameraComponent");
    } else if is_prerendered_mgr {
        // UE5 CineCamera projecting onto a 2D Pre-Rendered Background Plate Frame
        let cam_p = Vec3::new(0.0, 1.15, 1.45);
        let plate_c = Vec3::new(0.0, 1.15, -0.95);
        draw_camera_3d(cam_p, (plate_c - cam_p).normalize(), "PreRenderedCineCam");
        draw_box_3d(
            plate_c,
            Vec3::new(1.25, 0.88, 0.03),
            Color32::from_rgb(82, 185, 255),
            1.8,
            Some("2D Pre-Rendered Plate + Z-Depth"),
        );
    } else if is_pickup {
        draw_sphere_3d(Vec3::new(0.0, 0.90, 0.0), 1.15, Color32::from_rgba_unmultiplied(72, 225, 132, 180), 1.3);
        if let Some((pt, _)) = project(Vec3::new(0.0, 2.15, 0.0)) {
            p.text(pt, Align2::CENTER_BOTTOM, "SphereTriggerComponent", FontId::proportional(11.0), Color32::from_rgb(95, 235, 145));
        }
    } else if is_jump_pad {
        draw_box_3d(Vec3::new(0.0, 0.90, 0.0), Vec3::new(1.05, 0.95, 1.05), Color32::from_rgb(245, 165, 52), 1.3, None);
        if let (Some((a, _)), Some((b, _))) = (project(Vec3::new(0.0, 1.0, 0.0)), project(Vec3::new(0.0, 2.35, 0.0))) {
            p.line_segment([a, b], Stroke::new(2.6_f32, Color32::from_rgb(82, 245, 128)));
            p.text(b + Vec2::new(0.0, -6.0), Align2::CENTER_BOTTOM, "Impulse ↑", FontId::proportional(11.5), Color32::from_rgb(82, 245, 128));
        }
    } else if is_door {
        draw_box_3d(Vec3::new(0.0, 0.95, 0.95), Vec3::new(0.95, 0.95, 0.65), Color32::from_rgb(245, 165, 52), 1.4, Some("DoorInteractionTrigger"));
    } else if is_typewriter {
        draw_sphere_3d(Vec3::new(0.0, 0.90, 0.0), 1.20, Color32::from_rgba_unmultiplied(82, 195, 245, 175), 1.3);
    } else if is_target_pillar {
        draw_box_3d(Vec3::new(0.0, 0.90, 0.0), Vec3::new(0.95, 0.95, 0.95), Color32::from_rgb(235, 78, 78), 1.4, Some("DestructibleCollider"));
    }

    // 4. UE5 Cyan Collision Capsule Overlay (shown on Character Blueprints)
    if state.show_capsule && is_character_bp {
        let cap_col = Color32::from_rgba_unmultiplied(72, 218, 255, 175);
        let r = 0.38_f32;
        let segs = 20;
        for y in [0.22_f32, 1.62_f32] {
            let mut prev = None;
            for i in 0..=segs {
                let a = (i as f32 / segs as f32) * std::f32::consts::TAU;
                let cur = project(Vec3::new(a.cos() * r, y, a.sin() * r)).map(|(pt, _)| pt);
                if let (Some(a0), Some(a1)) = (prev, cur) {
                    p.line_segment([a0, a1], Stroke::new(1.2_f32, cap_col));
                }
                prev = cur;
            }
        }
        for a in [0.0_f32, std::f32::consts::FRAC_PI_2, std::f32::consts::PI, 3.0 * std::f32::consts::FRAC_PI_2] {
            if let (Some((b, _)), Some((t, _))) = (
                project(Vec3::new(a.cos() * r, 0.22, a.sin() * r)),
                project(Vec3::new(a.cos() * r, 1.62, a.sin() * r)),
            ) {
                p.line_segment([b, t], Stroke::new(1.2_f32, cap_col));
            }
        }
    }

    // 5. Floating UE5 Components Hierarchy Panel (Top-Left inside Viewport)
    let comps: Vec<String> = ctx
        .classes
        .read()
        .get(bp_name)
        .map(|c| c.default_components.clone())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| {
            vec![
                "DefaultSceneRoot".into(),
                "CapsuleComponent".into(),
                "SkeletalMeshComponent".into(),
            ]
        });
    let comp_rect = Rect::from_min_size(
        rect.min + Vec2::new(8.0, 8.0),
        Vec2::new(195.0, (28.0 + comps.len() as f32 * 20.0).min(rect.height() - 16.0)),
    );
    p.rect_filled(comp_rect, Rounding::same(6.0), Color32::from_rgba_unmultiplied(18, 21, 27, 215));
    p.rect_stroke(comp_rect, Rounding::same(6.0), Stroke::new(1.0_f32, Color32::from_rgb(56, 64, 78)));
    p.text(
        comp_rect.min + Vec2::new(8.0, 6.0),
        Align2::LEFT_TOP,
        format!("Components ({})", bp_name),
        FontId::proportional(11.5),
        theme::UE5_ACCENT,
    );
    for (idx, cname) in comps.iter().enumerate() {
        let indent = if idx == 0 { 8.0 } else { 18.0 };
        let y = comp_rect.min.y + 24.0 + idx as f32 * 19.0;
        let col = if idx == state.selected_component {
            Color32::WHITE
        } else {
            Color32::from_rgb(184, 192, 206)
        };
        p.text(
            Pos2::new(comp_rect.min.x + indent, y),
            Align2::LEFT_TOP,
            format!("▸ {}", cname),
            FontId::proportional(11.0),
            col,
        );
    }

    // Bottom-right Viewport stats badge
    p.text(
        Pos2::new(rect.right() - 10.0, rect.bottom() - 10.0),
        Align2::RIGHT_BOTTOM,
        format!("{} | {} tris | {}", bp_name, total_tris, if state.wireframe { "Wireframe" } else { "Lit" }),
        FontId::monospace(10.5),
        Color32::from_rgb(155, 165, 180),
    );
    p.rect_stroke(rect, Rounding::same(4.0), Stroke::new(1.0_f32, Color32::from_rgb(52, 58, 70)));
}
