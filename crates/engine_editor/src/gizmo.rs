//! Dynamic Multi-Axis 3D Transform Gizmo (Unreal Engine 5 style).
//! Supports single-axis (X, Y, Z), dual-axis planar handles (XY, XZ, YZ),
//! and camera-plane free movement (Center handle) with exact 3D ray-plane intersection
//! and optional grid snapping.

use crate::theme;
use egui::{Color32, Pos2, Rect, Shape, Stroke};
use engine_gameplay::camera::Camera;
use glam::{Quat, Vec3};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GizmoTool {
    Select,
    Translate,
    Rotate,
    Scale,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GizmoSpace {
    World,
    Local,
}

impl GizmoSpace {
    pub fn label(self) -> &'static str {
        match self {
            GizmoSpace::World => "World",
            GizmoSpace::Local => "Local",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct GizmoSnapSettings {
    pub space: GizmoSpace,
    pub grid_snap: f32,
    pub rot_snap_deg: f32,
    pub scale_snap: f32,
}

impl Default for GizmoSnapSettings {
    fn default() -> Self {
        Self {
            space: GizmoSpace::World,
            grid_snap: 0.0,
            rot_snap_deg: 0.0,
            scale_snap: 0.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GizmoHandle {
    AxisX,
    AxisY,
    AxisZ,
    PlaneXY,
    PlaneXZ,
    PlaneYZ,
    CenterFree,
}

impl GizmoHandle {
    pub fn label(self) -> &'static str {
        match self {
            GizmoHandle::AxisX => "X",
            GizmoHandle::AxisY => "Y",
            GizmoHandle::AxisZ => "Z",
            GizmoHandle::PlaneXY => "XY",
            GizmoHandle::PlaneXZ => "XZ",
            GizmoHandle::PlaneYZ => "YZ",
            GizmoHandle::CenterFree => "XYZ Free",
        }
    }
}

/// Ray-plane intersection returning the 3D hit point on `(plane_origin, plane_normal)`.
pub fn ray_plane_intersect(
    ray_origin: Vec3,
    ray_dir: Vec3,
    plane_origin: Vec3,
    plane_normal: Vec3,
) -> Option<Vec3> {
    let denom = ray_dir.dot(plane_normal);
    if denom.abs() < 1e-5 {
        return None;
    }
    let t = (plane_origin - ray_origin).dot(plane_normal) / denom;
    if t < 0.0 {
        return None;
    }
    Some(ray_origin + ray_dir * t)
}

/// Compute gizmo scale in world units so it stays visually consistent at any camera distance.
pub fn gizmo_world_scale(camera: &Camera, pos: Vec3) -> f32 {
    (camera.position.distance(pos) * 0.16).clamp(0.6, 8.0)
}

fn dist_point_to_segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let len2 = ab.length_sq();
    if len2 < 1e-4 {
        return p.distance(a);
    }
    let t = ((p - a).dot(ab) / len2).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

/// Hit-test the multi-axis 3D gizmo (Center, Planar XY/XZ/YZ squares, and full X/Y/Z axis segments).
pub fn hit_test_gizmo(camera: &Camera, pos: Vec3, vp: Rect, mouse: Pos2) -> Option<GizmoHandle> {
    let s = gizmo_world_scale(camera, pos);
    let proj = |p: Vec3| -> Option<Pos2> {
        camera
            .project_to_screen(p, vp.width(), vp.height())
            .map(|[x, y]| Pos2::new(vp.left() + x, vp.top() + y))
    };

    let origin = proj(pos)?;

    // 1. Center free-move handle
    if origin.distance(mouse) < 13.0 {
        return Some(GizmoHandle::CenterFree);
    }

    // 2. Dual-axis planar handles (XY, XZ, YZ)
    let p_off = s * 0.40;
    let planes = [
        (pos + (Vec3::X + Vec3::Y) * p_off, GizmoHandle::PlaneXY),
        (pos + (Vec3::X + Vec3::Z) * p_off, GizmoHandle::PlaneXZ),
        (pos + (Vec3::Y + Vec3::Z) * p_off, GizmoHandle::PlaneYZ),
    ];
    for (pt, handle) in planes {
        if let Some(sp) = proj(pt) {
            if sp.distance(mouse) < 16.0 {
                return Some(handle);
            }
        }
    }

    // 3. Single-axis handles (X, Y, Z) — test entire shaft from origin to tip!
    let axes = [
        (pos + Vec3::X * s, GizmoHandle::AxisX),
        (pos + Vec3::Y * s, GizmoHandle::AxisY),
        (pos + Vec3::Z * s, GizmoHandle::AxisZ),
    ];
    let mut best: Option<(f32, GizmoHandle)> = None;
    for (tip, handle) in axes {
        if let Some(sp) = proj(tip) {
            let d = dist_point_to_segment(mouse, origin, sp);
            if d < 14.0 && best.map(|(bd, _)| d < bd).unwrap_or(true) {
                best = Some((d, handle));
            }
        }
    }
    best.map(|(_, h)| h)
}

/// UE5 Extended Transform Gizmo Drag supporting Local/World coordinate space + independent
/// Location Grid Snap, Rotation Degree Snap, and Scale Snap.
#[allow(clippy::too_many_arguments)]
pub fn apply_gizmo_drag_ex(
    handle: GizmoHandle,
    tool: GizmoTool,
    camera: &Camera,
    vp: Rect,
    prev_mouse: Pos2,
    curr_mouse: Pos2,
    position: &mut Vec3,
    rotation: &mut Quat,
    scale: &mut Vec3,
    snaps: GizmoSnapSettings,
) {
    let basis = match snaps.space {
        GizmoSpace::World => Quat::IDENTITY,
        GizmoSpace::Local => *rotation,
    };
    let bx = (basis * Vec3::X).normalize_or_zero();
    let by = (basis * Vec3::Y).normalize_or_zero();
    let bz = (basis * Vec3::Z).normalize_or_zero();
    let dx = curr_mouse.x - prev_mouse.x;
    let dy = curr_mouse.y - prev_mouse.y;
    let cam_fwd = (camera.target - camera.position).normalize_or_zero();

    match tool {
        GizmoTool::Select => {}
        GizmoTool::Translate => {
            let mut delta = Vec3::ZERO;
            let plane_normal = match handle {
                GizmoHandle::PlaneXY => Some(bz),
                GizmoHandle::PlaneXZ => Some(by),
                GizmoHandle::PlaneYZ => Some(bx),
                GizmoHandle::CenterFree => Some(cam_fwd),
                _ => None,
            };
            if let Some(normal) = plane_normal {
                let (o1, d1) = camera.screen_ray(prev_mouse.x - vp.left(), prev_mouse.y - vp.top(), vp.width(), vp.height());
                let (o2, d2) = camera.screen_ray(curr_mouse.x - vp.left(), curr_mouse.y - vp.top(), vp.width(), vp.height());
                if let (Some(h1), Some(h2)) = (
                    ray_plane_intersect(o1, d1, *position, normal),
                    ray_plane_intersect(o2, d2, *position, normal),
                ) {
                    delta = h2 - h1;
                }
            } else {
                let axis = match handle {
                    GizmoHandle::AxisX => bx,
                    GizmoHandle::AxisY => by,
                    _ => bz,
                };
                if let (Some([ox, oy]), Some([ex, ey])) = (
                    camera.project_to_screen(*position, vp.width(), vp.height()),
                    camera.project_to_screen(*position + axis, vp.width(), vp.height()),
                ) {
                    let sdir = egui::vec2(ex - ox, ey - oy);
                    let len = sdir.length().max(1.0);
                    let proj_px = (dx * sdir.x + dy * sdir.y) / len;
                    let dist_scale = (camera.position.distance(*position) * 0.0028).max(0.005);
                    delta = axis * (proj_px * dist_scale);
                }
            }
            *position += delta;
            if snaps.grid_snap > 0.001 {
                position.x = (position.x / snaps.grid_snap).round() * snaps.grid_snap;
                position.y = (position.y / snaps.grid_snap).round() * snaps.grid_snap;
                position.z = (position.z / snaps.grid_snap).round() * snaps.grid_snap;
            }
        }
        GizmoTool::Rotate => {
            let axis = match handle {
                GizmoHandle::AxisX | GizmoHandle::PlaneYZ => bx,
                GizmoHandle::AxisY | GizmoHandle::PlaneXZ => by,
                GizmoHandle::AxisZ | GizmoHandle::PlaneXY => bz,
                GizmoHandle::CenterFree => cam_fwd,
            };
            let angle = (dx - dy) * 0.012;
            *rotation = (Quat::from_axis_angle(axis, angle) * *rotation).normalize();
            if snaps.rot_snap_deg > 0.1 {
                let (yaw, pitch, roll) = rotation.to_euler(glam::EulerRot::YXZ);
                let step = snaps.rot_snap_deg.to_radians();
                let sy = (yaw / step).round() * step;
                let sp = (pitch / step).round() * step;
                let sr = (roll / step).round() * step;
                *rotation = Quat::from_euler(glam::EulerRot::YXZ, sy, sp, sr).normalize();
            }
        }
        GizmoTool::Scale => {
            let amt = (dx - dy) * 0.01;
            let mask = match handle {
                GizmoHandle::AxisX => Vec3::X,
                GizmoHandle::AxisY => Vec3::Y,
                GizmoHandle::AxisZ => Vec3::Z,
                GizmoHandle::PlaneXY => Vec3::new(1.0, 1.0, 0.0),
                GizmoHandle::PlaneXZ => Vec3::new(1.0, 0.0, 1.0),
                GizmoHandle::PlaneYZ => Vec3::new(0.0, 1.0, 1.0),
                GizmoHandle::CenterFree => Vec3::ONE,
            };
            *scale = (*scale + mask * amt).max(Vec3::splat(0.05));
            if snaps.scale_snap > 0.001 {
                scale.x = ((scale.x / snaps.scale_snap).round() * snaps.scale_snap).max(0.05);
                scale.y = ((scale.y / snaps.scale_snap).round() * snaps.scale_snap).max(0.05);
                scale.z = ((scale.z / snaps.scale_snap).round() * snaps.scale_snap).max(0.05);
            }
        }
    }
}

/// Draw the full multi-axis UE5 3D Gizmo (X/Y/Z axes + translucent XY/XZ/YZ planar quads + center sphere).
pub fn draw_gizmo(
    painter: &egui::Painter,
    camera: &Camera,
    pos: Vec3,
    vp: Rect,
    active: Option<GizmoHandle>,
    tool: GizmoTool,
) {
    let s = gizmo_world_scale(camera, pos);
    let proj = |p: Vec3| -> Option<Pos2> {
        camera
            .project_to_screen(p, vp.width(), vp.height())
            .map(|[x, y]| Pos2::new(vp.left() + x, vp.top() + y))
    };
    let Some(origin) = proj(pos) else { return };

    // 1. Planar dual-axis squares (XY, XZ, YZ)
    let p_min = s * 0.22;
    let p_max = s * 0.56;
    let planes = [
        (Vec3::X, Vec3::Y, GizmoHandle::PlaneXY, Color32::from_rgba_unmultiplied(235, 200, 50, 95)),
        (Vec3::X, Vec3::Z, GizmoHandle::PlaneXZ, Color32::from_rgba_unmultiplied(70, 210, 190, 95)),
        (Vec3::Y, Vec3::Z, GizmoHandle::PlaneYZ, Color32::from_rgba_unmultiplied(150, 110, 240, 95)),
    ];
    for (u, v, handle, fill) in planes {
        if let (Some(p0), Some(p1), Some(p2), Some(p3)) = (
            proj(pos + u * p_min + v * p_min),
            proj(pos + u * p_max + v * p_min),
            proj(pos + u * p_max + v * p_max),
            proj(pos + u * p_min + v * p_max),
        ) {
            let is_act = active == Some(handle);
            let fcol = if is_act {
                Color32::from_rgba_unmultiplied(255, 225, 64, 190)
            } else {
                fill
            };
            painter.add(Shape::convex_polygon(
                vec![p0, p1, p2, p3],
                fcol,
                Stroke::new(1.2_f32, if is_act { Color32::WHITE } else { Color32::from_rgba_unmultiplied(255, 255, 255, 110) }),
            ));
        }
    }

    // 2. Single-axis arms (X, Y, Z)
    let axes = [
        (Vec3::X * s, GizmoHandle::AxisX, theme::UE5_AXIS_X, "X"),
        (Vec3::Y * s, GizmoHandle::AxisY, theme::UE5_AXIS_Y, "Y"),
        (Vec3::Z * s, GizmoHandle::AxisZ, theme::UE5_AXIS_Z, "Z"),
    ];
    for (dir, handle, col, lbl) in axes {
        if let Some(end) = proj(pos + dir) {
            let draw_col = if active == Some(handle) { Color32::YELLOW } else { col };
            painter.line_segment([origin, end], Stroke::new(3.0_f32, draw_col));
            match tool {
                GizmoTool::Scale => {
                    painter.rect_filled(Rect::from_center_size(end, egui::vec2(9.0, 9.0)), 1.5, draw_col);
                }
                _ => {
                    painter.circle_filled(end, 5.5, draw_col);
                }
            }
            painter.text(
                end + egui::vec2(7.0, -7.0),
                egui::Align2::LEFT_CENTER,
                lbl,
                egui::FontId::proportional(11.0),
                draw_col,
            );
        }
    }

    // 3. Center Free-Move handle
    let center_col = if active == Some(GizmoHandle::CenterFree) {
        Color32::YELLOW
    } else {
        Color32::WHITE
    };
    painter.circle_filled(origin, 5.5, Color32::from_rgba_unmultiplied(25, 28, 34, 210));
    painter.circle_stroke(origin, 6.0, Stroke::new(1.8_f32, center_col));

    // 4. Live coordinate HUD badge while dragging
    if let Some(h) = active {
        let badge_pos = origin + egui::vec2(16.0, -28.0);
        let text = format!(
            "[{} {:?}] X:{:.2} Y:{:.2} Z:{:.2}",
            h.label(),
            tool,
            pos.x,
            pos.y,
            pos.z
        );
        let bg_rect = Rect::from_min_size(badge_pos, egui::vec2(215.0, 22.0));
        painter.rect_filled(bg_rect, 4.0, Color32::from_rgba_unmultiplied(15, 16, 20, 230));
        painter.rect_stroke(bg_rect, 4.0, Stroke::new(1.0_f32, theme::UE5_ACCENT));
        painter.text(
            bg_rect.center(),
            egui::Align2::CENTER_CENTER,
            text,
            egui::FontId::monospace(10.5),
            Color32::WHITE,
        );
    }
}

/// Draw UE5 3D Gizmo with Local/World orientation + 3D Rotation Rings when `tool == GizmoTool::Rotate`.
#[allow(clippy::too_many_arguments)]
pub fn draw_gizmo_ex(
    painter: &egui::Painter,
    camera: &Camera,
    pos: Vec3,
    rot: Quat,
    vp: Rect,
    active: Option<GizmoHandle>,
    tool: GizmoTool,
    space: GizmoSpace,
) {
    if tool == GizmoTool::Rotate {
        let s = gizmo_world_scale(camera, pos) * 0.92;
        let basis = match space {
            GizmoSpace::World => Quat::IDENTITY,
            GizmoSpace::Local => rot,
        };
        let bx = (basis * Vec3::X).normalize_or_zero();
        let by = (basis * Vec3::Y).normalize_or_zero();
        let bz = (basis * Vec3::Z).normalize_or_zero();
        let proj = |p: Vec3| -> Option<Pos2> {
            camera
                .project_to_screen(p, vp.width(), vp.height())
                .map(|[x, y]| Pos2::new(vp.left() + x, vp.top() + y))
        };
        let rings = [
            (by, bz, GizmoHandle::AxisX, theme::UE5_AXIS_X),
            (bx, bz, GizmoHandle::AxisY, theme::UE5_AXIS_Y),
            (bx, by, GizmoHandle::AxisZ, theme::UE5_AXIS_Z),
        ];
        let segs = 36;
        for (u, v, handle, col) in rings {
            let draw_col = if active == Some(handle) { Color32::YELLOW } else { col };
            let mut prev: Option<Pos2> = None;
            for i in 0..=segs {
                let a = (i as f32 / segs as f32) * std::f32::consts::TAU;
                let pt = pos + (u * a.cos() + v * a.sin()) * s;
                let cur = proj(pt);
                if let (Some(p0), Some(p1)) = (prev, cur) {
                    painter.line_segment([p0, p1], Stroke::new(2.2_f32, draw_col));
                }
                prev = cur;
            }
        }
    }
    draw_gizmo(painter, camera, pos, vp, active, tool);
}
