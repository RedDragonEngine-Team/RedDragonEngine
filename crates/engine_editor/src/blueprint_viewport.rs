//! UE5-Style Embedded 3D Viewport for Blueprint Classes (`blueprint_viewport.rs`).
//! Renders an interactive, orbitable 3D preview of the Blueprint's skeletal/static meshes,
//! ALL editable `BlueprintComponent`s (Camera, SpringArm, Lights, Triggers, Capsules, Audio,
//! Arrows, Pre-Rendered Plates, Meshes), click-to-select picking, and interactive UE5
//! 3D Transform Gizmos (Move `W`, Rotate `E`, Scale `R`).

use crate::theme;
use egui::{Align2, Color32, FontId, Pos2, Rect, Rounding, Sense, Shape, Stroke, Vec2};
use engine_core::EngineContext;
use engine_scripting::{BlueprintComponent, BlueprintComponentKind, BlueprintGraph};
use glam::{EulerRot, Mat4, Quat, Vec3, Vec4};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BpGizmoMode {
    Translate,
    Rotate,
    Scale,
}

#[derive(Debug, Clone)]
pub struct BlueprintViewportState {
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    pub target_y: f32,
    pub wireframe: bool,
    pub show_grid: bool,
    pub show_capsule: bool,
    pub gizmo_mode: BpGizmoMode,
    /// Currently dragged gizmo handle: 0=X, 1=Y, 2=Z, 3=Center/Free.
    pub active_gizmo_axis: Option<u8>,
}

impl Default for BlueprintViewportState {
    fn default() -> Self {
        Self {
            yaw: 0.55,
            pitch: 0.28,
            distance: 3.6,
            target_y: 0.95,
            wireframe: false,
            show_grid: true,
            show_capsule: true,
            gizmo_mode: BpGizmoMode::Translate,
            active_gizmo_axis: None,
        }
    }
}

fn comp_quat(comp: &BlueprintComponent) -> Quat {
    Quat::from_euler(
        EulerRot::YXZ,
        comp.rotation_deg[1].to_radians(),
        comp.rotation_deg[0].to_radians(),
        comp.rotation_deg[2].to_radians(),
    )
}

fn dist_to_segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let len_sq = ab.length_sq();
    if len_sq < 1e-4 {
        return p.distance(a);
    }
    let t = ((p - a).dot(ab) / len_sq).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

fn color32_from_rgb(rgb: [f32; 3], alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(
        (rgb[0].clamp(0.0, 1.0) * 255.0) as u8,
        (rgb[1].clamp(0.0, 1.0) * 255.0) as u8,
        (rgb[2].clamp(0.0, 1.0) * 255.0) as u8,
        alpha,
    )
}

/// Renders the embedded UE5 Blueprint 3D Viewport with selectable & transformable Components.
pub fn draw_blueprint_3d_viewport(
    ui: &mut egui::Ui,
    graph: &mut BlueprintGraph,
    selected_comp_id: &mut Option<u64>,
    size: Vec2,
    state: &mut BlueprintViewportState,
    ctx: &EngineContext,
) {
    let bp_name = graph.name.clone();

    // 1. Viewport Top Controls Bar (Lit/Wireframe + UE5 W/E/R Transform Gizmo Modes)
    ui.horizontal(|ui| {
        ui.selectable_value(&mut state.wireframe, false, "Lit");
        ui.selectable_value(&mut state.wireframe, true, "Wireframe");
        ui.separator();
        ui.selectable_value(&mut state.gizmo_mode, BpGizmoMode::Translate, "✥ Move (W)");
        ui.selectable_value(&mut state.gizmo_mode, BpGizmoMode::Rotate, "↻ Rotate (E)");
        ui.selectable_value(&mut state.gizmo_mode, BpGizmoMode::Scale, "⤢ Scale (R)");
        ui.separator();
        ui.checkbox(&mut state.show_grid, "Grid");
        ui.checkbox(&mut state.show_capsule, "Colliders");
        if ui.small_button("Reset View").clicked() {
            let wf = state.wireframe;
            let gm = state.gizmo_mode;
            *state = BlueprintViewportState {
                wireframe: wf,
                gizmo_mode: gm,
                ..Default::default()
            };
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.small(
                egui::RichText::new("Click: Seleziona  |  Assi: Sposta/Ruota  |  Sfondo: Orbita")
                    .color(Color32::from_rgb(145, 155, 170)),
            );
        });
    });
    ui.add_space(2.0);

    let vp_size = Vec2::new(size.x.max(200.0), (size.y - 26.0).max(160.0));
    let (rect, resp) = ui.allocate_exact_size(vp_size, Sense::click_and_drag());

    // Keyboard shortcuts W / E / R when viewport is hovered and not typing in text fields
    if resp.hovered() && !ui.ctx().wants_keyboard_input() {
        if ui.input(|i| i.key_pressed(egui::Key::W)) {
            state.gizmo_mode = BpGizmoMode::Translate;
        } else if ui.input(|i| i.key_pressed(egui::Key::E)) {
            state.gizmo_mode = BpGizmoMode::Rotate;
        } else if ui.input(|i| i.key_pressed(egui::Key::R)) {
            state.gizmo_mode = BpGizmoMode::Scale;
        }
    }

    // Zoom with scroll wheel
    if resp.hovered() {
        let scroll = ui.input(|i| i.raw_scroll_delta.y);
        if scroll.abs() > 0.1 {
            state.distance = (state.distance * (1.0 - scroll * 0.0015)).clamp(1.2, 14.0);
        }
    }

    // Build 3D Perspective Camera
    let target = Vec3::new(0.0, state.target_y, 0.0);
    let cam_pos = target
        + Vec3::new(
            state.yaw.sin() * state.pitch.cos() * state.distance,
            state.pitch.sin() * state.distance,
            state.yaw.cos() * state.pitch.cos() * state.distance,
        );
    let cam_fwd = (target - cam_pos).normalize_or_zero();
    let cam_right = cam_fwd.cross(Vec3::Y).normalize_or_zero();
    let cam_up = cam_right.cross(cam_fwd).normalize_or_zero();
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

    // 1b. Interactive Gizmo Hit-Test & Dragging BEFORE camera orbit!
    let pointer_pos = ui.input(|i| i.pointer.hover_pos().or(i.pointer.interact_pos()));
    let gizmo_len = (state.distance * 0.24).clamp(0.45, 1.35);
    let mut hovered_axis: Option<u8> = None;

    if let Some(sel_id) = *selected_comp_id {
        if let Some(sel_comp) = graph.components.iter().find(|c| c.id == sel_id) {
            let origin = Vec3::from_array(sel_comp.location);
            if let Some((p_orig, _)) = project(origin) {
                if let Some(mpos) = pointer_pos {
                    if rect.contains(mpos) {
                        match state.gizmo_mode {
                            BpGizmoMode::Translate | BpGizmoMode::Scale => {
                                if mpos.distance(p_orig) < 11.0 {
                                    hovered_axis = Some(3);
                                } else {
                                    let axes = [Vec3::X, Vec3::Y, Vec3::Z];
                                    let mut best_d = 12.0_f32;
                                    for (ai, axis) in axes.iter().enumerate() {
                                        if let Some((p_tip, _)) =
                                            project(origin + *axis * gizmo_len)
                                        {
                                            let d = dist_to_segment(mpos, p_orig, p_tip);
                                            if d < best_d {
                                                best_d = d;
                                                hovered_axis = Some(ai as u8);
                                            }
                                        }
                                    }
                                }
                            }
                            BpGizmoMode::Rotate => {
                                let ring_r = gizmo_len * 0.85;
                                let segs = 28;
                                let mut best_d = 11.0_f32;
                                for ai in 0..3u8 {
                                    let mut prev: Option<Pos2> = None;
                                    for s in 0..=segs {
                                        let a = (s as f32 / segs as f32) * std::f32::consts::TAU;
                                        let off = match ai {
                                            0 => Vec3::new(0.0, a.cos() * ring_r, a.sin() * ring_r),
                                            1 => Vec3::new(a.cos() * ring_r, 0.0, a.sin() * ring_r),
                                            _ => Vec3::new(a.cos() * ring_r, a.sin() * ring_r, 0.0),
                                        };
                                        let cur = project(origin + off).map(|(pt, _)| pt);
                                        if let (Some(p0), Some(p1)) = (prev, cur) {
                                            let d = dist_to_segment(mpos, p0, p1);
                                            if d < best_d {
                                                best_d = d;
                                                hovered_axis = Some(ai);
                                            }
                                        }
                                        prev = cur;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    if resp.drag_started() {
        state.active_gizmo_axis = hovered_axis;
    }
    if resp.drag_stopped() || !resp.dragged() {
        state.active_gizmo_axis = None;
    }

    // Apply gizmo drag to the selected component OR orbit camera if dragging empty space
    if resp.dragged() {
        let delta = resp.drag_delta();
        if let (Some(axis), Some(sel_id)) = (state.active_gizmo_axis, *selected_comp_id) {
            if let Some(comp) = graph.components.iter_mut().find(|c| c.id == sel_id) {
                let origin = Vec3::from_array(comp.location);
                match state.gizmo_mode {
                    BpGizmoMode::Translate => {
                        if axis == 3 {
                            let speed = state.distance * 0.0022;
                            let mv = cam_right * (delta.x * speed) - cam_up * (delta.y * speed);
                            comp.location[0] += mv.x;
                            comp.location[1] += mv.y;
                            comp.location[2] += mv.z;
                        } else {
                            let w_axis = match axis {
                                0 => Vec3::X,
                                1 => Vec3::Y,
                                _ => Vec3::Z,
                            };
                            if let (Some((p0, _)), Some((p1, _))) =
                                (project(origin), project(origin + w_axis * gizmo_len))
                            {
                                let screen_v = p1 - p0;
                                let len_sq = screen_v.length_sq();
                                if len_sq > 4.0 {
                                    let proj_step = (delta.dot(screen_v) / len_sq) * gizmo_len;
                                    comp.location[axis as usize] += proj_step;
                                }
                            }
                        }
                    }
                    BpGizmoMode::Rotate => {
                        let deg = (delta.x - delta.y) * 0.72;
                        comp.rotation_deg[axis as usize] =
                            (comp.rotation_deg[axis as usize] + deg).rem_euclid(360.0);
                    }
                    BpGizmoMode::Scale => {
                        if axis == 3 {
                            let ds = (delta.x - delta.y) * 0.008;
                            for s in &mut comp.scale {
                                *s = (*s + ds).clamp(0.05, 20.0);
                            }
                        } else {
                            let w_axis = match axis {
                                0 => Vec3::X,
                                1 => Vec3::Y,
                                _ => Vec3::Z,
                            };
                            if let (Some((p0, _)), Some((p1, _))) =
                                (project(origin), project(origin + w_axis * gizmo_len))
                            {
                                let screen_v = p1 - p0;
                                let len_sq = screen_v.length_sq();
                                if len_sq > 4.0 {
                                    let ds = (delta.dot(screen_v) / len_sq) * gizmo_len;
                                    comp.scale[axis as usize] =
                                        (comp.scale[axis as usize] + ds).clamp(0.05, 20.0);
                                }
                            }
                        }
                    }
                }
                graph.compile_report.status = engine_scripting::CompileStatus::Dirty;
            }
        } else {
            // Orbit Blueprint viewport camera
            state.yaw -= delta.x * 0.012;
            state.pitch = (state.pitch + delta.y * 0.010).clamp(-1.1, 1.35);
        }
    }

    // Click-to-select any component directly inside the 3D Viewport!
    if resp.clicked() && hovered_axis.is_none() {
        if let Some(mpos) = resp.interact_pointer_pos() {
            let mut best_id: Option<u64> = None;
            let mut best_dist = 28.0_f32;
            for c in &graph.components {
                if !c.visible || c.kind == BlueprintComponentKind::SceneRoot {
                    continue;
                }
                if let Some((cp, _)) = project(Vec3::from_array(c.location)) {
                    let d = mpos.distance(cp);
                    if d < best_dist {
                        best_dist = d;
                        best_id = Some(c.id);
                    }
                }
            }
            if let Some(cid) = best_id {
                *selected_comp_id = Some(cid);
            }
        }
    }

    let p = ui.painter_at(rect);

    // UE5 Studio Gradient Background
    p.rect_filled(rect, Rounding::same(4.0), Color32::from_rgb(20, 23, 29));
    let horizon = Rect::from_min_max(
        rect.min,
        Pos2::new(rect.right(), rect.top() + rect.height() * 0.55),
    );
    p.rect_filled(horizon, Rounding::ZERO, Color32::from_rgb(26, 31, 40));

    // 2. 3D Floor Grid + RGB Origin Axes
    if state.show_grid {
        let grid_col = Color32::from_rgba_unmultiplied(95, 108, 126, 75);
        for i in -5..=5 {
            let f = i as f32 * 0.5;
            if let (Some((a, _)), Some((b, _))) = (
                project(Vec3::new(f, 0.0, -2.5)),
                project(Vec3::new(f, 0.0, 2.5)),
            ) {
                p.line_segment([a, b], Stroke::new(1.0_f32, grid_col));
            }
            if let (Some((a, _)), Some((b, _))) = (
                project(Vec3::new(-2.5, 0.0, f)),
                project(Vec3::new(2.5, 0.0, f)),
            ) {
                p.line_segment([a, b], Stroke::new(1.0_f32, grid_col));
            }
        }
        if let Some((o, _)) = project(Vec3::ZERO) {
            if let Some((x, _)) = project(Vec3::new(1.2, 0.0, 0.0)) {
                p.line_segment([o, x], Stroke::new(1.6_f32, theme::UE5_AXIS_X));
            }
            if let Some((y, _)) = project(Vec3::new(0.0, 1.2, 0.0)) {
                p.line_segment([o, y], Stroke::new(1.6_f32, theme::UE5_AXIS_Y));
            }
            if let Some((z, _)) = project(Vec3::new(0.0, 0.0, 1.2)) {
                p.line_segment([o, z], Stroke::new(1.6_f32, theme::UE5_AXIS_Z));
            }
        }
    }

    // 3. Render Primary Mesh Preview (from SkeletalMesh / StaticMesh component if visible)
    let lower_bp = bp_name.to_lowercase();
    let is_zombie = lower_bp.contains("zombie");
    let is_third_person = !lower_bp.contains("firstperson")
        && !lower_bp.contains("fps")
        && !lower_bp.contains("playerstart")
        && !is_zombie
        && (lower_bp.contains("thirdperson")
            || lower_bp.contains("character")
            || lower_bp.contains("survivor")
            || lower_bp.contains("player")
            || graph.parent_class == "Character");
    let mesh_comp = graph.components.iter().find(|c| {
        c.visible
            && matches!(
                c.kind,
                BlueprintComponentKind::SkeletalMesh | BlueprintComponentKind::StaticMesh
            )
    });

    let mut preview_meshes: Vec<(engine_core::mesh::MeshData, Color32)> = Vec::new();
    let mut mesh_xform_loc = Vec3::ZERO;
    let mut mesh_xform_rot = Quat::IDENTITY;
    let mut mesh_xform_scl = Vec3::ONE;

    if let Some(mc) = mesh_comp {
        mesh_xform_loc = Vec3::from_array(mc.location);
        mesh_xform_rot = comp_quat(mc);
        mesh_xform_scl = Vec3::from_array(mc.scale);

        let world_mesh_match: Option<String> = {
            let w = ctx.world.read();
            w.entities
                .values()
                .find(|e| e.class_name == bp_name || e.name == bp_name)
                .and_then(|e| e.mesh.clone())
        };
        let reg = ctx.asset_registry.read();
        if mc.kind == BlueprintComponentKind::SkeletalMesh && is_zombie {
            let names = reg.mesh_names();
            let prefix = names
                .iter()
                .find(|k| k.starts_with("Zombie_"))
                .and_then(|k| {
                    let mut parts = k.splitn(3, '_');
                    Some(format!("{}_{}_", parts.next()?, parts.next()?))
                })
                .unwrap_or_else(|| "Zombie_1_".to_string());
            for (k, m) in reg.iter_named_meshes() {
                if k.starts_with(&prefix) {
                    preview_meshes.push(((*m).clone(), Color32::from_rgb(138, 152, 128)));
                }
            }
        } else if mc.kind == BlueprintComponentKind::SkeletalMesh && is_third_person {
            for (k, m) in reg.iter_named_meshes() {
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
                    preview_meshes.push(((*m).clone(), col));
                }
            }
        } else if !mc.asset_path.is_empty() {
            if let Some(m) = reg.peek_mesh_by_name(&mc.asset_path) {
                preview_meshes.push(((*m).clone(), color32_from_rgb(mc.color, 255)));
            }
        } else if let Some(ref wm) = world_mesh_match {
            if let Some(m) = reg.peek_mesh_by_name(wm) {
                preview_meshes.push(((*m).clone(), Color32::from_rgb(132, 168, 212)));
            }
        }
        if preview_meshes.is_empty() && mc.kind == BlueprintComponentKind::StaticMesh {
            if let Some(m) = reg.peek_mesh_by_name("cube") {
                preview_meshes.push(((*m).clone(), Color32::from_rgb(112, 158, 212)));
            }
        }
    }

    let total_tris: usize = preview_meshes
        .iter()
        .map(|(m, _)| m.indices.len() / 3)
        .sum();
    if !preview_meshes.is_empty() {
        let mut min_b = Vec3::splat(f32::INFINITY);
        let mut max_b = Vec3::splat(f32::NEG_INFINITY);
        for (m, _) in &preview_meshes {
            let a = m.aabb();
            min_b = min_b.min(a.min);
            max_b = max_b.max(a.max);
        }
        let raw_h = (max_b.y - min_b.y).max(0.01);
        let target_h = if is_third_person || is_zombie {
            1.80
        } else {
            1.0
        };
        let norm_scale = target_h / raw_h;
        let center_xz = Vec3::new(
            (min_b.x + max_b.x) * 0.5,
            min_b.y,
            (min_b.z + max_b.z) * 0.5,
        );

        let light_dir = Vec3::new(0.55, 0.78, 0.48).normalize();
        let stride = if total_tris > 150_000 { 2 } else { 1 };
        let is_skinned_char = is_third_person || is_zombie;
        let max_edge_sq = if is_skinned_char { 0.35 * 0.35 } else { 100.0 };
        let mut tris: Vec<(f32, [Pos2; 3], Color32)> =
            Vec::with_capacity((total_tris / (stride * 2)).max(256));

        for (m, base_col) in &preview_meshes {
            let tri_cnt = m.indices.len() / 3;
            for ti in (0..tri_cnt).step_by(stride) {
                let i0 = m.indices[ti * 3] as usize;
                let i1 = m.indices[ti * 3 + 1] as usize;
                let i2 = m.indices[ti * 3 + 2] as usize;
                if i0 >= m.vertices.len() || i1 >= m.vertices.len() || i2 >= m.vertices.len() {
                    continue;
                }
                let xform = |raw: [f32; 3]| -> Vec3 {
                    let local = (Vec3::from_array(raw) - center_xz) * norm_scale * mesh_xform_scl;
                    mesh_xform_rot * local + mesh_xform_loc
                };
                let v0 = xform(m.vertices[i0].position);
                let v1 = xform(m.vertices[i1].position);
                let v2 = xform(m.vertices[i2].position);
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
                let (Some((p0, z0)), Some((p1, z1)), Some((p2, z2))) =
                    (project(v0), project(v1), project(v2))
                else {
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
            let mut egui_mesh = egui::epaint::Mesh::default();
            egui_mesh.vertices.reserve(tris.len() * 3);
            egui_mesh.indices.reserve(tris.len() * 3);
            let white_uv = egui::epaint::WHITE_UV;
            for (_, pts, col) in tris {
                let e1 = pts[1] - pts[0];
                let e2 = pts[2] - pts[0];
                if (e1.x * e2.y - e1.y * e2.x).abs() < 0.05 {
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
                egui_mesh
                    .indices
                    .extend_from_slice(&[base, base + 1, base + 2]);
            }
            if !egui_mesh.indices.is_empty() {
                p.add(Shape::mesh(egui_mesh));
            }
        }
    }

    // 4. 3D Drawing Primitives for ALL Blueprint Components
    let draw_oriented_box = |center: Vec3, rot: Quat, half: Vec3, col: Color32, width: f32| {
        let local_c = [
            Vec3::new(-half.x, -half.y, -half.z),
            Vec3::new(half.x, -half.y, -half.z),
            Vec3::new(half.x, half.y, -half.z),
            Vec3::new(-half.x, half.y, -half.z),
            Vec3::new(-half.x, -half.y, half.z),
            Vec3::new(half.x, -half.y, half.z),
            Vec3::new(half.x, half.y, half.z),
            Vec3::new(-half.x, half.y, half.z),
        ];
        let c: [Vec3; 8] = local_c.map(|v| center + rot * v);
        for (a, b) in [
            (0, 1),
            (1, 2),
            (2, 3),
            (3, 0),
            (4, 5),
            (5, 6),
            (6, 7),
            (7, 4),
            (0, 4),
            (1, 5),
            (2, 6),
            (3, 7),
        ] {
            if let (Some((pa, _)), Some((pb, _))) = (project(c[a]), project(c[b])) {
                p.line_segment([pa, pb], Stroke::new(width, col));
            }
        }
    };

    let draw_sphere = |center: Vec3, radius: f32, col: Color32, width: f32| {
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

    // Render every visible BlueprintComponent with its live Transform!
    for comp in &graph.components {
        if !comp.visible {
            continue;
        }
        let is_sel = *selected_comp_id == Some(comp.id);
        let pos = Vec3::from_array(comp.location);
        let rot = comp_quat(comp);
        let scl = Vec3::from_array(comp.scale);
        let fwd = (rot * (-Vec3::Z)).normalize_or_zero();
        let right = (rot * Vec3::X).normalize_or_zero();
        let up = (rot * Vec3::Y).normalize_or_zero();
        let stroke_w = if is_sel { 2.2_f32 } else { 1.35_f32 };
        let hi_col = Color32::from_rgb(255, 224, 92);

        match comp.kind {
            BlueprintComponentKind::SceneRoot => {
                if let Some((cp, _)) = project(pos) {
                    p.circle_stroke(
                        cp,
                        if is_sel { 7.0 } else { 4.5 },
                        Stroke::new(
                            1.5_f32,
                            if is_sel {
                                hi_col
                            } else {
                                Color32::from_rgb(160, 172, 190)
                            },
                        ),
                    );
                }
            }
            BlueprintComponentKind::Camera => {
                let body_col = if is_sel {
                    hi_col
                } else {
                    Color32::from_rgb(225, 232, 245)
                };
                draw_oriented_box(
                    pos,
                    rot,
                    Vec3::new(0.13, 0.09, 0.17) * scl,
                    body_col,
                    stroke_w,
                );
                let fov_rad = comp.fov_degrees.clamp(20.0, 120.0).to_radians();
                let frust_len = 0.90;
                let half_h = (fov_rad * 0.5).tan() * frust_len * 0.65;
                let half_w = half_h * 1.6;
                let tip = pos + fwd * 0.18;
                let far_c = tip + fwd * frust_len;
                let far_pts = [
                    far_c - right * half_w - up * half_h,
                    far_c + right * half_w - up * half_h,
                    far_c + right * half_w + up * half_h,
                    far_c - right * half_w + up * half_h,
                ];
                let fcol = if is_sel {
                    Color32::from_rgba_unmultiplied(255, 224, 92, 235)
                } else {
                    Color32::from_rgba_unmultiplied(92, 198, 255, 210)
                };
                if let Some((tip_2d, _)) = project(tip) {
                    for &fp in &far_pts {
                        if let Some((fp_2d, _)) = project(fp) {
                            p.line_segment([tip_2d, fp_2d], Stroke::new(1.3_f32, fcol));
                        }
                    }
                }
                for i in 0..4 {
                    if let (Some((a, _)), Some((b, _))) =
                        (project(far_pts[i]), project(far_pts[(i + 1) % 4]))
                    {
                        p.line_segment([a, b], Stroke::new(1.3_f32, fcol));
                    }
                }
            }
            BlueprintComponentKind::SpringArm => {
                let end = pos - fwd * comp.arm_length;
                let col = if is_sel {
                    hi_col
                } else {
                    Color32::from_rgb(235, 72, 72)
                };
                if let (Some((a, _)), Some((b, _))) = (project(pos), project(end)) {
                    p.line_segment(
                        [a, b],
                        Stroke::new(if is_sel { 3.0_f32 } else { 2.2_f32 }, col),
                    );
                    p.circle_filled(a, 4.0, col);
                    p.circle_stroke(b, 5.0, Stroke::new(1.5_f32, col));
                }
            }
            BlueprintComponentKind::PointLight => {
                let c_outer = if is_sel {
                    hi_col
                } else {
                    color32_from_rgb(comp.color, 165)
                };
                let c_core = color32_from_rgb(comp.color, 255);
                draw_sphere(
                    pos,
                    comp.radius * scl.max_element(),
                    c_outer,
                    if is_sel { 1.7 } else { 1.1 },
                );
                draw_sphere(pos, 0.22, c_core, 1.5);
                if let Some((cp, _)) = project(pos) {
                    p.circle_filled(cp, 13.0, color32_from_rgb(comp.color, 80));
                    p.circle_filled(cp, 6.0, Color32::from_rgb(255, 244, 195));
                }
            }
            BlueprintComponentKind::SpotLight => {
                let col = if is_sel {
                    hi_col
                } else {
                    color32_from_rgb(comp.color, 215)
                };
                let cone_len = comp.radius.clamp(0.6, 5.0);
                let cone_r = (comp.fov_degrees.clamp(10.0, 110.0) * 0.5)
                    .to_radians()
                    .tan()
                    * cone_len
                    * 0.55;
                let base_c = pos + fwd * cone_len;
                let segs = 20;
                let mut prev = None;
                for i in 0..=segs {
                    let a = (i as f32 / segs as f32) * std::f32::consts::TAU;
                    let pt = base_c + right * (a.cos() * cone_r) + up * (a.sin() * cone_r);
                    let cur = project(pt).map(|(sp, _)| sp);
                    if let (Some(p0), Some(p1)) = (prev, cur) {
                        p.line_segment([p0, p1], Stroke::new(stroke_w, col));
                    }
                    if i % 5 == 0 {
                        if let (Some((o2, _)), Some(p1)) = (project(pos), cur) {
                            p.line_segment([o2, p1], Stroke::new(1.2_f32, col));
                        }
                    }
                    prev = cur;
                }
                if let Some((cp, _)) = project(pos) {
                    p.circle_filled(cp, 6.5, color32_from_rgb(comp.color, 255));
                }
            }
            BlueprintComponentKind::BoxTrigger => {
                if state.show_capsule || is_sel {
                    let col = if is_sel {
                        hi_col
                    } else {
                        color32_from_rgb(comp.color, 220)
                    };
                    draw_oriented_box(
                        pos,
                        rot,
                        Vec3::from_array(comp.extents) * scl,
                        col,
                        stroke_w,
                    );
                }
            }
            BlueprintComponentKind::SphereTrigger => {
                if state.show_capsule || is_sel {
                    let col = if is_sel {
                        hi_col
                    } else {
                        color32_from_rgb(comp.color, 210)
                    };
                    draw_sphere(pos, comp.radius * scl.max_element(), col, stroke_w);
                }
            }
            BlueprintComponentKind::CapsuleCollision => {
                if state.show_capsule || is_sel {
                    let col = if is_sel {
                        hi_col
                    } else {
                        Color32::from_rgba_unmultiplied(72, 218, 255, 195)
                    };
                    let r = comp.radius * scl.x.max(scl.z);
                    let hh = (comp.arm_length * scl.y).max(0.2);
                    let segs = 20;
                    for dy in [-hh * 0.7, hh * 0.7] {
                        let mut prev = None;
                        for i in 0..=segs {
                            let a = (i as f32 / segs as f32) * std::f32::consts::TAU;
                            let local = Vec3::new(a.cos() * r, dy, a.sin() * r);
                            let cur = project(pos + rot * local).map(|(pt, _)| pt);
                            if let (Some(a0), Some(a1)) = (prev, cur) {
                                p.line_segment([a0, a1], Stroke::new(stroke_w, col));
                            }
                            prev = cur;
                        }
                    }
                    for a in [
                        0.0_f32,
                        std::f32::consts::FRAC_PI_2,
                        std::f32::consts::PI,
                        3.0 * std::f32::consts::FRAC_PI_2,
                    ] {
                        let b = pos + rot * Vec3::new(a.cos() * r, -hh * 0.7, a.sin() * r);
                        let t = pos + rot * Vec3::new(a.cos() * r, hh * 0.7, a.sin() * r);
                        if let (Some((pb, _)), Some((pt, _))) = (project(b), project(t)) {
                            p.line_segment([pb, pt], Stroke::new(stroke_w, col));
                        }
                    }
                }
            }
            BlueprintComponentKind::StaticMesh | BlueprintComponentKind::SkeletalMesh => {
                if is_sel {
                    draw_oriented_box(
                        pos + Vec3::new(0.0, 0.5, 0.0),
                        rot,
                        Vec3::new(0.55, 0.55, 0.55) * scl,
                        hi_col,
                        1.4,
                    );
                }
            }
            BlueprintComponentKind::Audio => {
                let col = if is_sel {
                    hi_col
                } else {
                    color32_from_rgb(comp.color, 215)
                };
                draw_sphere(pos, (comp.radius * 0.45).clamp(0.35, 2.0), col, 1.1);
                if let Some((cp, _)) = project(pos) {
                    p.circle_filled(cp, 6.0, col);
                    p.circle_stroke(cp, 12.0, Stroke::new(1.3_f32, col));
                }
            }
            BlueprintComponentKind::Arrow => {
                let col = if is_sel {
                    hi_col
                } else {
                    color32_from_rgb(comp.color, 240)
                };
                let tip = pos + fwd * comp.arm_length.max(0.3);
                if let (Some((a, _)), Some((b, _))) = (project(pos), project(tip)) {
                    p.line_segment(
                        [a, b],
                        Stroke::new(if is_sel { 3.2_f32 } else { 2.4_f32 }, col),
                    );
                    let head_l = tip - fwd * 0.18 + right * 0.10;
                    let head_r = tip - fwd * 0.18 - right * 0.10;
                    if let Some((hl, _)) = project(head_l) {
                        p.line_segment([b, hl], Stroke::new(2.2_f32, col));
                    }
                    if let Some((hr, _)) = project(head_r) {
                        p.line_segment([b, hr], Stroke::new(2.2_f32, col));
                    }
                }
            }
            BlueprintComponentKind::PreRenderedPlate => {
                let col = if is_sel {
                    hi_col
                } else {
                    Color32::from_rgb(82, 185, 255)
                };
                draw_oriented_box(
                    pos,
                    rot,
                    Vec3::from_array(comp.extents) * scl,
                    col,
                    stroke_w,
                );
            }
            BlueprintComponentKind::CustomBlueprintComponent => {
                let col = if is_sel {
                    hi_col
                } else {
                    Color32::from_rgb(234, 152, 68)
                };
                draw_oriented_box(pos, rot, Vec3::splat(0.28) * scl, col, stroke_w);
            }
        }

        // Draw component pick dot & floating name label
        if comp.kind != BlueprintComponentKind::SceneRoot {
            if let Some((cp, _)) = project(pos) {
                p.circle_filled(
                    cp,
                    if is_sel { 5.0 } else { 3.2 },
                    if is_sel {
                        hi_col
                    } else {
                        Color32::from_rgb(175, 210, 255)
                    },
                );
                p.text(
                    cp + Vec2::new(0.0, -14.0),
                    Align2::CENTER_BOTTOM,
                    format!("{} {}", comp.kind.icon(), comp.name),
                    FontId::proportional(if is_sel { 11.5 } else { 10.0 }),
                    if is_sel {
                        hi_col
                    } else {
                        Color32::from_rgb(185, 205, 228)
                    },
                );
            }
        }
    }

    // 5. Draw Interactive UE5 3D Transform Gizmo on Selected Component!
    if let Some(sel_id) = *selected_comp_id {
        if let Some(sel_comp) = graph.components.iter().find(|c| c.id == sel_id) {
            let origin = Vec3::from_array(sel_comp.location);
            let active_ax = state.active_gizmo_axis.or(hovered_axis);
            let axis_cols = [theme::UE5_AXIS_X, theme::UE5_AXIS_Y, theme::UE5_AXIS_Z];
            let axis_vecs = [Vec3::X, Vec3::Y, Vec3::Z];
            let axis_lbls = ["X", "Y", "Z"];

            if let Some((p_orig, _)) = project(origin) {
                match state.gizmo_mode {
                    BpGizmoMode::Translate | BpGizmoMode::Scale => {
                        for ai in 0..3usize {
                            let is_hi = active_ax == Some(ai as u8);
                            let col = if is_hi {
                                Color32::from_rgb(255, 235, 85)
                            } else {
                                axis_cols[ai]
                            };
                            if let Some((p_tip, _)) = project(origin + axis_vecs[ai] * gizmo_len) {
                                p.line_segment(
                                    [p_orig, p_tip],
                                    Stroke::new(if is_hi { 3.6_f32 } else { 2.6_f32 }, col),
                                );
                                if state.gizmo_mode == BpGizmoMode::Translate {
                                    // Arrowhead
                                    let dir = (p_tip - p_orig).normalized();
                                    let perp = Vec2::new(-dir.y, dir.x);
                                    p.add(Shape::convex_polygon(
                                        vec![
                                            p_tip + dir * 4.0,
                                            p_tip - dir * 8.0 + perp * 4.5,
                                            p_tip - dir * 8.0 - perp * 4.5,
                                        ],
                                        col,
                                        Stroke::NONE,
                                    ));
                                } else {
                                    // Scale cube tip
                                    p.rect_filled(
                                        Rect::from_center_size(p_tip, Vec2::splat(8.0)),
                                        Rounding::same(1.5),
                                        col,
                                    );
                                }
                                p.text(
                                    p_tip + Vec2::new(6.0, -6.0),
                                    Align2::LEFT_CENTER,
                                    axis_lbls[ai],
                                    FontId::proportional(10.5),
                                    col,
                                );
                            }
                        }
                        let c_hi = active_ax == Some(3);
                        p.rect_filled(
                            Rect::from_center_size(
                                p_orig,
                                Vec2::splat(if c_hi { 11.0 } else { 8.5 }),
                            ),
                            Rounding::same(2.0),
                            if c_hi {
                                Color32::from_rgb(255, 245, 130)
                            } else {
                                Color32::from_rgb(235, 200, 72)
                            },
                        );
                    }
                    BpGizmoMode::Rotate => {
                        let ring_r = gizmo_len * 0.85;
                        let segs = 32;
                        for (ai, &axis_col) in axis_cols.iter().enumerate() {
                            let is_hi = active_ax == Some(ai as u8);
                            let col = if is_hi {
                                Color32::from_rgb(255, 235, 85)
                            } else {
                                axis_col
                            };
                            let mut prev: Option<Pos2> = None;
                            for s in 0..=segs {
                                let a = (s as f32 / segs as f32) * std::f32::consts::TAU;
                                let off = match ai {
                                    0 => Vec3::new(0.0, a.cos() * ring_r, a.sin() * ring_r),
                                    1 => Vec3::new(a.cos() * ring_r, 0.0, a.sin() * ring_r),
                                    _ => Vec3::new(a.cos() * ring_r, a.sin() * ring_r, 0.0),
                                };
                                let cur = project(origin + off).map(|(pt, _)| pt);
                                if let (Some(p0), Some(p1)) = (prev, cur) {
                                    p.line_segment(
                                        [p0, p1],
                                        Stroke::new(if is_hi { 3.2_f32 } else { 2.0_f32 }, col),
                                    );
                                }
                                prev = cur;
                            }
                        }
                        if let Some(ax) = state.active_gizmo_axis {
                            if (ax as usize) < 3 {
                                let ax_name = ["Pitch (X)", "Yaw (Y)", "Roll (Z)"][ax as usize];
                                let deg = sel_comp.rotation_deg[ax as usize];
                                p.text(
                                    p_orig + Vec2::new(14.0, -18.0),
                                    Align2::LEFT_BOTTOM,
                                    format!("{}: {:.1}°", ax_name, deg),
                                    FontId::monospace(11.5),
                                    Color32::from_rgb(255, 238, 105),
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    // Bottom-right Viewport stats badge
    p.text(
        Pos2::new(rect.right() - 10.0, rect.bottom() - 10.0),
        Align2::RIGHT_BOTTOM,
        format!(
            "{} | {} comp | {} tris | {}",
            bp_name,
            graph.components.len(),
            total_tris,
            if state.wireframe { "Wireframe" } else { "Lit" }
        ),
        FontId::monospace(10.5),
        Color32::from_rgb(155, 165, 180),
    );
    p.rect_stroke(
        rect,
        Rounding::same(4.0),
        Stroke::new(1.0_f32, Color32::from_rgb(52, 58, 70)),
    );
}
