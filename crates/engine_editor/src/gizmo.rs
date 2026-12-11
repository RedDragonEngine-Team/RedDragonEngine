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

/// Hit-test the 3D gizmo with full tool & Local/World space awareness:
/// - `GizmoTool::Rotate`: hit-tests ONLY the 3 projected 3D rotation rings (Red X, Green Y, Blue Z).
/// - `GizmoTool::Translate` / `Scale`: hit-tests Center, Planar XY/XZ/YZ squares, and X/Y/Z axis shafts.
#[allow(clippy::too_many_arguments)]
pub fn hit_test_gizmo_ex(
    camera: &Camera,
    pos: Vec3,
    rot: Quat,
    vp: Rect,
    mouse: Pos2,
    tool: GizmoTool,
    space: GizmoSpace,
) -> Option<GizmoHandle> {
    if tool == GizmoTool::Select {
        return None;
    }
    if tool == GizmoTool::Rotate {
        let s = gizmo_world_scale(camera, pos) * 0.96;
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
            (by, bz, GizmoHandle::AxisX),
            (bx, bz, GizmoHandle::AxisY),
            (bx, by, GizmoHandle::AxisZ),
        ];
        let segs = 48;
        let mut best: Option<(f32, GizmoHandle)> = None;
        for (u, v, handle) in rings {
            let mut prev: Option<Pos2> = None;
            for i in 0..=segs {
                let a = (i as f32 / segs as f32) * std::f32::consts::TAU;
                let pt = pos + (u * a.cos() + v * a.sin()) * s;
                let cur = proj(pt);
                if let (Some(p0), Some(p1)) = (prev, cur) {
                    let d = dist_point_to_segment(mouse, p0, p1);
                    if d < 14.0 && best.map(|(bd, _)| d < bd).unwrap_or(true) {
                        best = Some((d, handle));
                    }
                }
                prev = cur;
            }
        }
        return best.map(|(_, h)| h);
    }
    hit_test_gizmo(camera, pos, vp, mouse)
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
                let (o1, d1) = camera.screen_ray(
                    prev_mouse.x - vp.left(),
                    prev_mouse.y - vp.top(),
                    vp.width(),
                    vp.height(),
                );
                let (o2, d2) = camera.screen_ray(
                    curr_mouse.x - vp.left(),
                    curr_mouse.y - vp.top(),
                    vp.width(),
                    vp.height(),
                );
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
            // Real circular angular drag around the projected 3D gizmo center!
            let angle = if let Some([ox, oy]) =
                camera.project_to_screen(*position, vp.width(), vp.height())
            {
                let center = Pos2::new(vp.left() + ox, vp.top() + oy);
                let v0 = prev_mouse - center;
                let v1 = curr_mouse - center;
                if v0.length_sq() > 16.0 && v1.length_sq() > 16.0 {
                    let a0 = v0.y.atan2(v0.x);
                    let a1 = v1.y.atan2(v1.x);
                    let mut da = a1 - a0;
                    if da > std::f32::consts::PI {
                        da -= std::f32::consts::TAU;
                    } else if da < -std::f32::consts::PI {
                        da += std::f32::consts::TAU;
                    }
                    // Align rotation sign with whether the axis points toward or away from the camera
                    let to_cam = (camera.position - *position).normalize_or_zero();
                    let sign = if to_cam.dot(axis) >= 0.0 { -1.0 } else { 1.0 };
                    da * sign
                } else {
                    (dx - dy) * 0.012
                }
            } else {
                (dx - dy) * 0.012
            };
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
        (
            Vec3::X,
            Vec3::Y,
            GizmoHandle::PlaneXY,
            Color32::from_rgba_unmultiplied(235, 200, 50, 95),
        ),
        (
            Vec3::X,
            Vec3::Z,
            GizmoHandle::PlaneXZ,
            Color32::from_rgba_unmultiplied(70, 210, 190, 95),
        ),
        (
            Vec3::Y,
            Vec3::Z,
            GizmoHandle::PlaneYZ,
            Color32::from_rgba_unmultiplied(150, 110, 240, 95),
        ),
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
                Stroke::new(
                    1.2_f32,
                    if is_act {
                        Color32::WHITE
                    } else {
                        Color32::from_rgba_unmultiplied(255, 255, 255, 110)
                    },
                ),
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
            let draw_col = if active == Some(handle) {
                Color32::YELLOW
            } else {
                col
            };
            painter.line_segment([origin, end], Stroke::new(3.0_f32, draw_col));
            match tool {
                GizmoTool::Scale => {
                    painter.rect_filled(
                        Rect::from_center_size(end, egui::vec2(9.0, 9.0)),
                        1.5,
                        draw_col,
                    );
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
    painter.circle_filled(
        origin,
        5.5,
        Color32::from_rgba_unmultiplied(25, 28, 34, 210),
    );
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
        painter.rect_filled(
            bg_rect,
            4.0,
            Color32::from_rgba_unmultiplied(15, 16, 20, 230),
        );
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

/// Draw UE5 3D Gizmo with Local/World orientation.
/// In `GizmoTool::Rotate`, renders ONLY the 3 pure 3D rotation rings (Red X, Green Y, Blue Z)
/// with front/back hemisphere depth shading and live degree HUD — no Translate arrows or plane quads!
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
    if tool == GizmoTool::Select {
        return;
    }
    if tool == GizmoTool::Rotate {
        let s = gizmo_world_scale(camera, pos) * 0.96;
        let basis = match space {
            GizmoSpace::World => Quat::IDENTITY,
            GizmoSpace::Local => rot,
        };
        let bx = (basis * Vec3::X).normalize_or_zero();
        let by = (basis * Vec3::Y).normalize_or_zero();
        let bz = (basis * Vec3::Z).normalize_or_zero();
        let to_cam = (camera.position - pos).normalize_or_zero();
        let proj = |p: Vec3| -> Option<Pos2> {
            camera
                .project_to_screen(p, vp.width(), vp.height())
                .map(|[x, y]| Pos2::new(vp.left() + x, vp.top() + y))
        };
        let Some(origin) = proj(pos) else { return };

        let rings = [
            (by, bz, GizmoHandle::AxisX, theme::UE5_AXIS_X, "X"),
            (bx, bz, GizmoHandle::AxisY, theme::UE5_AXIS_Y, "Y"),
            (bx, by, GizmoHandle::AxisZ, theme::UE5_AXIS_Z, "Z"),
        ];
        let segs = 48;
        for (u, v, handle, col, lbl) in rings {
            let is_act = active == Some(handle);
            let base_col = if is_act {
                Color32::from_rgb(255, 226, 68)
            } else {
                col
            };
            let back_col = Color32::from_rgba_unmultiplied(
                base_col.r(),
                base_col.g(),
                base_col.b(),
                if is_act { 175 } else { 88 },
            );
            let mut prev: Option<(Pos2, bool)> = None;
            let mut label_pt: Option<Pos2> = None;
            let mut best_front = f32::NEG_INFINITY;
            for i in 0..=segs {
                let a = (i as f32 / segs as f32) * std::f32::consts::TAU;
                let radial = u * a.cos() + v * a.sin();
                let pt = pos + radial * s;
                let facing = radial.dot(to_cam);
                let is_front = facing >= -0.05;
                let cur = proj(pt);
                if let (Some((p0, f0)), Some(p1)) = (prev, cur) {
                    let front = f0 || is_front;
                    let stroke_w = if is_act {
                        if front {
                            3.8_f32
                        } else {
                            2.2_f32
                        }
                    } else if front {
                        2.8_f32
                    } else {
                        1.4_f32
                    };
                    painter.line_segment(
                        [p0, p1],
                        Stroke::new(stroke_w, if front { base_col } else { back_col }),
                    );
                }
                if let Some(sp) = cur {
                    if facing > best_front {
                        best_front = facing;
                        label_pt = Some(sp);
                    }
                }
                prev = cur.map(|p| (p, is_front));
            }
            if let Some(lp) = label_pt {
                painter.text(
                    lp + egui::vec2(6.0, -6.0),
                    egui::Align2::LEFT_CENTER,
                    lbl,
                    egui::FontId::proportional(11.0),
                    base_col,
                );
            }
        }

        // Subtle center pivot dot
        painter.circle_filled(
            origin,
            3.6,
            Color32::from_rgba_unmultiplied(24, 28, 36, 220),
        );
        painter.circle_stroke(
            origin,
            4.2,
            Stroke::new(1.4_f32, Color32::from_rgb(215, 220, 230)),
        );

        // Live Euler Rotation HUD badge while dragging
        if let Some(h) = active {
            let (yaw, pitch, roll) = rot.to_euler(glam::EulerRot::YXZ);
            let badge_pos = origin + egui::vec2(18.0, -30.0);
            let text = format!(
                "[{} Rotate] P:{:.1}° Y:{:.1}° R:{:.1}°",
                h.label(),
                pitch.to_degrees(),
                yaw.to_degrees(),
                roll.to_degrees(),
            );
            let bg_rect = Rect::from_min_size(badge_pos, egui::vec2(236.0, 22.0));
            painter.rect_filled(
                bg_rect,
                4.0,
                Color32::from_rgba_unmultiplied(15, 16, 20, 235),
            );
            painter.rect_stroke(bg_rect, 4.0, Stroke::new(1.0_f32, theme::UE5_ACCENT));
            painter.text(
                bg_rect.center(),
                egui::Align2::CENTER_CENTER,
                text,
                egui::FontId::monospace(10.5),
                Color32::WHITE,
            );
        }
        return;
    }
    draw_gizmo(painter, camera, pos, vp, active, tool);
}
