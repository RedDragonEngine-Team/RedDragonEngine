//! Modular 3D Viewport Helpers: Focus Camera (`F`), Duplicate Actor (`Ctrl+D`), Snap & Ground Raycast.

use engine_core::world::{Entity, EntityId, World};
use engine_gameplay::camera::Camera;
use glam::Vec3;

/// Smoothly frames the camera on the selected actor (UE5 `F` shortcut).
pub fn focus_camera_on_entity(camera: &mut Camera, world: &World, id: EntityId) -> bool {
    let Some(ent) = world.get(id) else {
        return false;
    };
    let pos = ent.transform.position;
    let dist = (ent.transform.scale.max_element() * 4.5).clamp(4.0, 16.0);
    let back = (camera.position - camera.target).normalize_or_zero();
    let dir = if back.length_squared() < 0.01 {
        Vec3::new(0.6, 0.45, 0.7).normalize()
    } else {
        back
    };
    camera.target = pos + Vec3::new(0.0, 0.8, 0.0);
    camera.position = camera.target + dir * dist;
    true
}

/// Duplicates the selected actor (and any composite child parts!) with a clean `+1.5m` offset (UE5 `Ctrl+D`).
pub fn duplicate_entity(world: &mut World, id: EntityId) -> Option<EntityId> {
    duplicate_entity_with_offset(world, id, Vec3::new(1.5, 0.0, 0.0))
}

/// Duplicates the selected actor IN PLACE (zero offset) for UE5 `Shift + Axis Drag` gizmo duplication.
pub fn duplicate_entity_in_place(world: &mut World, id: EntityId) -> Option<EntityId> {
    duplicate_entity_with_offset(world, id, Vec3::ZERO)
}

fn duplicate_entity_with_offset(world: &mut World, id: EntityId, offset: Vec3) -> Option<EntityId> {
    let orig = world.get(id)?.clone();
    // Generate clean UE5-style unique name (e.g. Cube -> Cube_2, Cube_2 -> Cube_3)
    let base = orig
        .name
        .trim_end_matches(|c: char| c.is_ascii_digit() || c == '_');
    let base = if base.is_empty() {
        orig.name.as_str()
    } else {
        base
    };
    let mut idx = 2usize;
    let mut unique_name = format!("{}_{}", base, idx);
    while world.entities.values().any(|e| e.name == unique_name) {
        idx += 1;
        unique_name = format!("{}_{}", base, idx);
    }

    let mut copy = Entity::new(unique_name.clone());
    copy.class_name = orig.class_name.clone();
    copy.transform = orig.transform;
    copy.transform.position += offset;
    copy.mesh = orig.mesh.clone();
    copy.material = orig.material.clone();
    copy.light = orig.light.clone();
    copy.components = orig.components.clone();
    copy.tags = orig.tags.clone();
    copy.active = orig.active;
    let new_root = world.spawn(copy);

    // Also duplicate composite children (e.g. imported parts) attached to this root
    let children: Vec<Entity> = world
        .entities
        .values()
        .filter(|e| e.parent == Some(id))
        .cloned()
        .collect();
    for ch in children {
        let mut ccopy = Entity::new(format!("{}_Copy", ch.name));
        ccopy.class_name = ch.class_name;
        ccopy.transform = ch.transform;
        ccopy.transform.position += offset;
        ccopy.mesh = ch.mesh;
        ccopy.material = ch.material;
        ccopy.components = ch.components;
        ccopy.tags = ch.tags;
        ccopy.active = ch.active;
        ccopy.parent = Some(new_root);
        world.spawn(ccopy);
    }
    Some(new_root)
}

/// Computes the exact world-space AABB `(min, max)` of an entity (including its mesh or child meshes).
pub fn entity_world_aabb(
    world: &World,
    meshes: &engine_core::asset_registry::AssetRegistry,
    id: EntityId,
) -> Option<(Vec3, Vec3)> {
    let root = world.get(id)?;
    let mut min_w = Vec3::splat(f32::INFINITY);
    let mut max_w = Vec3::splat(f32::NEG_INFINITY);

    let mut visit = |ent: &Entity| {
        let (lmin, lmax) = match ent.mesh.as_deref() {
            Some("cube") | Some("sphere") => (Vec3::splat(-0.5), Vec3::splat(0.5)),
            Some("plane") => (Vec3::new(-0.5, -0.02, -0.5), Vec3::new(0.5, 0.02, 0.5)),
            Some(mname) => {
                if let Some(md) = meshes
                    .peek_mesh_by_name(mname)
                    .filter(|m| !m.vertices.is_empty())
                {
                    let a = md.aabb();
                    (a.min, a.max)
                } else {
                    (Vec3::splat(-0.5), Vec3::splat(0.5))
                }
            }
            None => (Vec3::splat(-0.5), Vec3::splat(0.5)),
        };
        let m = ent.transform.matrix();
        for cx in [lmin.x, lmax.x] {
            for cy in [lmin.y, lmax.y] {
                for cz in [lmin.z, lmax.z] {
                    let p = m.transform_point3(Vec3::new(cx, cy, cz));
                    min_w = min_w.min(p);
                    max_w = max_w.max(p);
                }
            }
        }
    };

    visit(root);
    for ch in world.entities.values() {
        if ch.active && ch.parent == Some(id) && ch.mesh.is_some() {
            visit(ch);
        }
    }

    if min_w.x.is_finite() && max_w.x.is_finite() {
        Some((min_w, max_w))
    } else {
        None
    }
}

/// Unreal Engine 5-style `End` key ("Snap to Floor"):
/// Drops the selected Actor straight down so its exact bottom rests flush on the highest surface
/// of any Actor underneath (floor, table, platform, stairs, box, imported mesh) — or `Y = 0.0` if none.
pub fn snap_entity_to_floor(
    world: &mut World,
    meshes: &engine_core::asset_registry::AssetRegistry,
    id: EntityId,
) -> Option<(Vec3, glam::Quat, String, String)> {
    let (sel_min, sel_max) = entity_world_aabb(world, meshes, id)?;
    let (cur_pos, cur_rot, ent_name) = {
        let e = world.get(id)?;
        (e.transform.position, e.transform.rotation, e.name.clone())
    };
    let pivot_to_bottom = cur_pos.y - sel_min.y;
    let margin = 0.015_f32;

    let mut best_y: Option<f32> = None;
    let mut best_surface = String::from("Ground (Y=0)");

    for cand in world.entities.values() {
        if cand.id == id || cand.parent == Some(id) || !cand.active {
            continue;
        }
        if cand.light.is_some()
            || cand.tags.contains("NoCollision")
            || cand.class_name.contains("Camera")
            || cand.class_name.contains("Trigger")
            || cand.class_name.contains("Volume")
            || cand.class_name == "PlayerStart"
            || cand.mesh.is_none()
        {
            continue;
        }
        let Some((cmin, cmax)) = entity_world_aabb(world, meshes, cand.id) else {
            continue;
        };
        // Check horizontal X/Z footprint overlap (inset slightly so side-touching neighbors don't snag)
        let overlap_x = (sel_max.x - margin) >= cmin.x && (sel_min.x + margin) <= cmax.x;
        let overlap_z = (sel_max.z - margin) >= cmin.z && (sel_min.z + margin) <= cmax.z;
        if !overlap_x || !overlap_z {
            continue;
        }
        // Surface must be underneath the actor (or intersecting its lower half if slightly embedded in floor)
        let is_below =
            cmax.y <= sel_min.y + 0.25 || (cmax.y < sel_max.y - 0.05 && cmin.y < sel_min.y);
        if !is_below {
            continue;
        }
        if best_y.map(|by| cmax.y > by).unwrap_or(true) {
            best_y = Some(cmax.y);
            best_surface = cand.name.clone();
        }
    }

    let target_surface_y = best_y.unwrap_or(0.0);
    let new_y = target_surface_y + pivot_to_bottom;
    let delta_y = new_y - cur_pos.y;

    if let Some(ent) = world.get_mut(id) {
        ent.transform.position.y = new_y;
    }
    for ch in world.entities.values_mut() {
        if ch.parent == Some(id) {
            ch.transform.position.y += delta_y;
        }
    }

    let new_pos = Vec3::new(cur_pos.x, new_y, cur_pos.z);
    Some((new_pos, cur_rot, ent_name, best_surface))
}

/// Intersects a screen ray with the `Y = 0` ground plane for viewport drag-and-drop & terrain brushes.
pub fn raycast_ground(
    camera: &Camera,
    local_x: f32,
    local_y: f32,
    vp_w: f32,
    vp_h: f32,
) -> Option<Vec3> {
    let (ro, rd) = camera.screen_ray(local_x, local_y, vp_w, vp_h);
    if rd.y.abs() < 1e-4 {
        return None;
    }
    let t = -ro.y / rd.y;
    if t > 0.0 && t < 250.0 {
        Some(ro + rd * t)
    } else {
        None
    }
}

/// Draws Unreal Engine 5-style 3D Editor Viewport visualizers in Edit Mode (hidden in PIE):
/// - Trigger Volumes & Pre-Rendered Fixed Camera Zones (3D orange wireframe AABBs + CineCamera frustums)
/// - PointLight / SpotLight / DirectionalLight / SkyLight billboard icons & attenuation radius spheres
/// - Camera Actors, Level Managers, PlayerStart forward arrow, and Blueprint Actor gizmos
pub fn draw_ue5_scene_visualizers(
    painter: &egui::Painter,
    camera: &Camera,
    vp_rect: egui::Rect,
    world: &World,
    selected_entity: Option<EntityId>,
    #[cfg(feature = "plugin_prerendered_bg")]
    prerendered_bg: &plugin_prerendered_bg::PreRenderedBgPlugin,
) {
    use egui::{Align2, Color32, FontId, Pos2, Stroke, Vec2};
    use engine_core::world::LightKind;

    let proj = |p: Vec3| -> Option<Pos2> {
        camera
            .project_to_screen(p, vp_rect.width(), vp_rect.height())
            .map(|[x, y]| Pos2::new(vp_rect.left() + x, vp_rect.top() + y))
    };

    let draw_box_aabb = |min_b: Vec3, max_b: Vec3, col: Color32, width: f32| {
        let c = [
            Vec3::new(min_b.x, min_b.y, min_b.z),
            Vec3::new(max_b.x, min_b.y, min_b.z),
            Vec3::new(max_b.x, max_b.y, min_b.z),
            Vec3::new(min_b.x, max_b.y, min_b.z),
            Vec3::new(min_b.x, min_b.y, max_b.z),
            Vec3::new(max_b.x, min_b.y, max_b.z),
            Vec3::new(max_b.x, max_b.y, max_b.z),
            Vec3::new(min_b.x, max_b.y, max_b.z),
        ];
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
            if let (Some(pa), Some(pb)) = (proj(c[a]), proj(c[b])) {
                painter.line_segment([pa, pb], Stroke::new(width, col));
            }
        }
    };

    let draw_sphere_rings = |center: Vec3, radius: f32, col: Color32, width: f32| {
        let segs = 24;
        for plane in 0..3 {
            let mut prev = None;
            for i in 0..=segs {
                let a = (i as f32 / segs as f32) * std::f32::consts::TAU;
                let off = match plane {
                    0 => Vec3::new(a.cos() * radius, 0.0, a.sin() * radius),
                    1 => Vec3::new(a.cos() * radius, a.sin() * radius, 0.0),
                    _ => Vec3::new(0.0, a.sin() * radius, a.cos() * radius),
                };
                let cur = proj(center + off);
                if let (Some(p0), Some(p1)) = (prev, cur) {
                    painter.line_segment([p0, p1], Stroke::new(width, col));
                }
                prev = cur;
            }
        }
    };

    let draw_camera_frustum = |origin: Vec3, target: Vec3, col: Color32, label: &str| {
        let fwd = (target - origin).normalize_or_zero();
        if fwd.length_squared() < 1e-4 {
            return;
        }
        let right = fwd.cross(Vec3::Y).normalize_or_zero();
        let up = right.cross(fwd).normalize_or_zero();
        let len = 0.85_f32;
        let hw = 0.42_f32;
        let hh = 0.28_f32;
        let tip = origin + fwd * len;
        let f_pts = [
            tip - right * hw - up * hh,
            tip + right * hw - up * hh,
            tip + right * hw + up * hh,
            tip - right * hw + up * hh,
        ];
        if let Some(po) = proj(origin) {
            painter.circle_filled(po, 4.5, col);
            for fp in &f_pts {
                if let Some(pf) = proj(*fp) {
                    painter.line_segment([po, pf], Stroke::new(1.3_f32, col));
                }
            }
            for (a, b) in [(0, 1), (1, 2), (2, 3), (3, 0)] {
                if let (Some(pa), Some(pb)) = (proj(f_pts[a]), proj(f_pts[b])) {
                    painter.line_segment([pa, pb], Stroke::new(1.4_f32, col));
                }
            }
            // Subtle sightline toward camera target
            if let Some(pt) = proj(target) {
                painter.line_segment(
                    [po, pt],
                    Stroke::new(
                        1.0_f32,
                        Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 85),
                    ),
                );
            }
            painter.text(
                po + Vec2::new(0.0, -12.0),
                Align2::CENTER_BOTTOM,
                label,
                FontId::proportional(10.5),
                col,
            );
        }
    };

    let draw_badge = |pos: Pos2, bg: Color32, fg: Color32, text: &str| {
        let pill = egui::Rect::from_center_size(
            pos,
            Vec2::new((text.len() as f32 * 6.0 + 12.0).max(28.0), 17.0),
        );
        painter.rect_filled(pill, 4.0, bg);
        painter.rect_stroke(pill, 4.0, Stroke::new(1.0_f32, fg));
        painter.text(
            pill.center(),
            Align2::CENTER_CENTER,
            text,
            FontId::proportional(10.0),
            fg,
        );
    };

    // UE5-style 3D-projected Editor Billboard Sprite (distance-scaled medallion + crisp vector icon + selection halo)
    let draw_billboard = |world_pos: Vec3,
                          kind: crate::ue5_panels::ActorIconKind,
                          accent: Color32,
                          is_sel: bool,
                          label: Option<&str>| {
        if let Some(sp) = proj(world_pos) {
            let dist = (camera.position - world_pos).length().max(1.0);
            let base_r = (26.0 / (0.65 + dist * 0.085)).clamp(12.5, 20.0);
            let r = if is_sel { base_r + 2.5 } else { base_r };
            let halo_col = if is_sel {
                Color32::from_rgba_unmultiplied(255, 168, 36, 95)
            } else {
                Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 48)
            };
            painter.circle_filled(sp, r + 4.5, halo_col);
            painter.circle_filled(sp, r, Color32::from_rgba_unmultiplied(18, 22, 28, 222));
            let ring_col = if is_sel {
                Color32::from_rgb(255, 188, 46)
            } else {
                Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 210)
            };
            painter.circle_stroke(
                sp,
                r,
                Stroke::new(if is_sel { 2.2_f32 } else { 1.3_f32 }, ring_col),
            );

            let icon_rect = egui::Rect::from_center_size(sp, Vec2::splat(r * 1.42));
            crate::ue5_panels::paint_actor_vector_icon(painter, icon_rect, kind, accent);

            if let Some(lbl) = label {
                draw_badge(
                    sp + Vec2::new(0.0, -(r + 12.0)),
                    Color32::from_rgba_unmultiplied(18, 22, 28, 215),
                    ring_col,
                    lbl,
                );
            }
        }
    };

    // Precompute which entities are composite parent containers (have active child meshes)
    let mut parents_with_child_meshes: std::collections::HashSet<EntityId> =
        std::collections::HashSet::new();
    for e in world.entities.values() {
        if e.active && e.mesh.is_some() {
            if let Some(pid) = e.parent {
                parents_with_child_meshes.insert(pid);
            }
        }
    }

    // 1. Pre-Rendered Fixed Camera Zones (3D Orange Trigger AABBs + Fixed CineCamera Frustums)
    #[cfg(feature = "plugin_prerendered_bg")]
    if prerendered_bg.enabled {
        for z in &prerendered_bg.zones {
            let is_active = prerendered_bg.active_zone_id.as_deref() == Some(z.id.as_str());
            let box_col = if is_active {
                Color32::from_rgba_unmultiplied(255, 195, 65, 210)
            } else {
                Color32::from_rgba_unmultiplied(235, 145, 48, 125)
            };
            let min_b = Vec3::new(z.trigger_min.x, 0.05, z.trigger_min.z);
            let max_b = Vec3::new(z.trigger_max.x, 2.4, z.trigger_max.z);
            draw_box_aabb(min_b, max_b, box_col, if is_active { 1.7 } else { 1.1 });

            let center = (min_b + max_b) * 0.5;
            if let Some(cp) = proj(center) {
                draw_badge(
                    cp,
                    Color32::from_rgba_unmultiplied(32, 22, 10, 185),
                    box_col,
                    &format!("TRIGGER: {}", z.id),
                );
            }
            let cam_col = if is_active {
                Color32::from_rgb(95, 215, 255)
            } else {
                Color32::from_rgba_unmultiplied(110, 185, 235, 175)
            };
            draw_camera_frustum(
                z.camera_pos,
                z.camera_target,
                cam_col,
                &format!("CAM {}", z.id),
            );
        }
    }

    // 2. Scene Entity UE5 Billboards & 3D Helpers (Lights, Cameras, PlayerStart, Triggers, Niagara, Audio, Blueprints)
    for ent in world.entities.values() {
        if !ent.active {
            continue;
        }
        let is_sel = selected_entity == Some(ent.id);
        let pos = ent.transform.position;
        let cls = ent.class_name.as_str();
        let low_name = ent.name.to_lowercase();

        // A. Lights (Point, Spot, Directional, Rect, SkyLight) — dedicated UE5 Light Billboards!
        if let Some(ref lc) = ent.light {
            let col = Color32::from_rgb(
                (lc.color[0].clamp(0.28, 1.0) * 255.0) as u8,
                (lc.color[1].clamp(0.28, 1.0) * 255.0) as u8,
                (lc.color[2].clamp(0.28, 1.0) * 255.0) as u8,
            );
            let icon_kind = match lc.kind {
                LightKind::Directional => crate::ue5_panels::ActorIconKind::DirectionalLight,
                LightKind::Point => crate::ue5_panels::ActorIconKind::PointLight,
                LightKind::Spot => crate::ue5_panels::ActorIconKind::SpotLight,
                LightKind::Rect | LightKind::Disk | LightKind::Sphere | LightKind::Tube => {
                    crate::ue5_panels::ActorIconKind::RectLight
                }
                LightKind::SkyLight => crate::ue5_panels::ActorIconKind::SkyLight,
            };
            draw_billboard(
                pos,
                icon_kind,
                col,
                is_sel,
                if is_sel {
                    Some(ent.name.as_str())
                } else {
                    None
                },
            );

            match lc.kind {
                LightKind::Point if is_sel => {
                    draw_sphere_rings(
                        pos,
                        lc.radius.clamp(1.0, 14.0),
                        Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 140),
                        1.1,
                    );
                }
                LightKind::Spot => {
                    let fwd = (ent.transform.rotation * -Vec3::Z).normalize_or_zero();
                    let right = (ent.transform.rotation * Vec3::X).normalize_or_zero();
                    let up = (ent.transform.rotation * Vec3::Y).normalize_or_zero();
                    let cone_len = if is_sel {
                        lc.radius.clamp(1.5, 8.0)
                    } else {
                        2.0
                    };
                    let cone_r =
                        lc.outer_cone_deg.clamp(6.0, 82.0).to_radians().tan() * cone_len * 0.55;
                    let base_c = pos + fwd * cone_len;
                    if let (Some(a), Some(b)) = (proj(pos), proj(base_c)) {
                        painter.line_segment(
                            [a, b],
                            Stroke::new(
                                1.5_f32,
                                Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 170),
                            ),
                        );
                    }
                    if is_sel {
                        let segs = 20;
                        let mut prev = None;
                        for i in 0..=segs {
                            let a = (i as f32 / segs as f32) * std::f32::consts::TAU;
                            let pt = base_c + right * (a.cos() * cone_r) + up * (a.sin() * cone_r);
                            let cur = proj(pt);
                            if let (Some(p0), Some(p1)) = (prev, cur) {
                                painter.line_segment([p0, p1], Stroke::new(1.3_f32, col));
                            }
                            if i % 5 == 0 {
                                if let (Some(o), Some(p1)) = (proj(pos), cur) {
                                    painter.line_segment(
                                        [o, p1],
                                        Stroke::new(
                                            1.1_f32,
                                            Color32::from_rgba_unmultiplied(
                                                col.r(),
                                                col.g(),
                                                col.b(),
                                                165,
                                            ),
                                        ),
                                    );
                                }
                            }
                            prev = cur;
                        }
                    }
                }
                LightKind::Directional => {
                    let fwd = (ent.transform.rotation * -Vec3::Z).normalize_or_zero();
                    if let (Some(a), Some(b)) = (proj(pos), proj(pos + fwd * 2.8)) {
                        painter.line_segment([a, b], Stroke::new(2.2_f32, col));
                        painter.circle_filled(b, 3.5, col);
                    }
                }
                LightKind::Rect => {
                    let fwd = (ent.transform.rotation * -Vec3::Z).normalize_or_zero();
                    let right = (ent.transform.rotation * Vec3::X).normalize_or_zero();
                    let up = (ent.transform.rotation * Vec3::Y).normalize_or_zero();
                    let hw = (lc.rect_width * 0.5).clamp(0.25, 3.0);
                    let hh = (lc.rect_height * 0.5).clamp(0.2, 2.5);
                    let corners = [
                        pos - right * hw - up * hh,
                        pos + right * hw - up * hh,
                        pos + right * hw + up * hh,
                        pos - right * hw + up * hh,
                    ];
                    for (ia, ib) in [(0, 1), (1, 2), (2, 3), (3, 0)] {
                        if let (Some(pa), Some(pb)) = (proj(corners[ia]), proj(corners[ib])) {
                            painter.line_segment(
                                [pa, pb],
                                Stroke::new(if is_sel { 1.8_f32 } else { 1.2_f32 }, col),
                            );
                        }
                    }
                    if let (Some(a), Some(b)) = (proj(pos), proj(pos + fwd * 1.6)) {
                        painter.line_segment([a, b], Stroke::new(1.5_f32, col));
                    }
                }
                _ => {}
            }
            continue;
        }

        // B. Trigger Volumes & Invisible Walls — UE5 Volume Billboard + 3D Wireframe Box
        if cls == "TriggerVolume"
            || cls == "BP_PreRenderedCameraZone"
            || low_name.contains("trigger")
        {
            let is_wall = ent.tags.iter().any(|t| t == "InvisibleWall");
            if is_wall && !is_sel {
                continue;
            }
            let half = ent.transform.scale.abs().max(Vec3::splat(0.6)) * 0.5;
            let col = if is_wall {
                Color32::from_rgba_unmultiplied(72, 208, 255, 180)
            } else if is_sel {
                Color32::from_rgb(255, 210, 75)
            } else {
                Color32::from_rgb(176, 126, 248)
            };
            draw_box_aabb(pos - half, pos + half, col, if is_sel { 2.0 } else { 1.3 });
            // If this TriggerVolume is linked to a CameraActor, draw a crisp 3D connection arrow!
            let linked_label = if let Some(ref trig) = ent.trigger {
                if let Some(ref cam_name) = trig.linked_camera {
                    if let Some(cam_ent) = world.entities.values().find(|c| c.name == *cam_name) {
                        let cam_sel = selected_entity == Some(cam_ent.id);
                        let link_col = if is_sel || cam_sel {
                            Color32::from_rgb(92, 232, 255)
                        } else {
                            Color32::from_rgba_unmultiplied(128, 198, 245, 135)
                        };
                        if let (Some(a), Some(b)) = (proj(pos), proj(cam_ent.transform.position)) {
                            // Dashed 3D link line from Trigger -> Linked CameraActor
                            let segs = 10;
                            for s in 0..segs {
                                if s % 2 == 0 {
                                    let t0 = s as f32 / segs as f32;
                                    let t1 = ((s + 1) as f32 / segs as f32).min(1.0);
                                    let p0 = a.lerp(b, t0);
                                    let p1 = a.lerp(b, t1);
                                    painter.line_segment(
                                        [p0, p1],
                                        Stroke::new(
                                            if is_sel || cam_sel { 2.0_f32 } else { 1.2_f32 },
                                            link_col,
                                        ),
                                    );
                                }
                            }
                            painter.circle_filled(
                                b,
                                if is_sel || cam_sel { 4.2 } else { 2.8 },
                                link_col,
                            );
                        }
                    }
                    Some(format!("{} -> {}", ent.name, cam_name))
                } else {
                    None
                }
            } else {
                None
            };
            draw_billboard(
                pos,
                crate::ue5_panels::ActorIconKind::Volume,
                col,
                is_sel,
                if is_sel {
                    Some(linked_label.as_deref().unwrap_or(if is_wall {
                        "COLLIDER"
                    } else {
                        ent.name.as_str()
                    }))
                } else {
                    None
                },
            );
            continue;
        }

        // C. PlayerStart — UE5 Green PlayerStart Billboard + Spawn Arrow + Footprint Ring
        if cls == "PlayerStart" || ent.tags.iter().any(|t| t == "PlayerStart") {
            let fwd = (ent.transform.rotation * Vec3::Z).normalize_or_zero();
            let col = Color32::from_rgb(72, 232, 130);
            let bpos = pos + Vec3::new(0.0, 0.95, 0.0);
            if let (Some(a), Some(b)) = (proj(bpos), proj(bpos + fwd * 1.45)) {
                painter.line_segment([a, b], Stroke::new(2.4_f32, col));
                painter.circle_filled(b, 3.8, col);
            }
            draw_billboard(
                bpos,
                crate::ue5_panels::ActorIconKind::PlayerStart,
                col,
                is_sel,
                Some("PlayerStart"),
            );
            continue;
        }

        // D. Camera Actors & PreRendered Level Manager — UE5 Camera Billboard + 3D Frustum + Mode Badge
        if cls == "CameraActor" || cls == "BP_PreRenderedLevelManager" || ent.camera.is_some() {
            let fwd = (ent.transform.rotation * -Vec3::Z).normalize_or_zero();
            let col = if is_sel {
                Color32::from_rgb(115, 230, 255)
            } else {
                Color32::from_rgb(76, 174, 248)
            };
            draw_camera_frustum(pos, pos + fwd * 2.4, col, "");
            let badge_txt = if let Some(ref cc) = ent.camera {
                let m = match cc.mode {
                    engine_core::world::SceneCameraMode::Fixed => "FISSA",
                    engine_core::world::SceneCameraMode::LookAtPlayer => "TRACK",
                };
                if cc.use_prerendered {
                    format!("{} [{} · 2D]", ent.name, m)
                } else {
                    format!("{} [{}]", ent.name, m)
                }
            } else {
                ent.name.clone()
            };
            draw_billboard(
                pos,
                crate::ue5_panels::ActorIconKind::Camera,
                col,
                is_sel,
                Some(&badge_txt),
            );
            continue;
        }

        // E. Niagara VFX Actors — UE5 Niagara Sparkle Billboard
        if cls == "NiagaraActor" || ent.tags.contains("Niagara") {
            let col = crate::theme::UE5_ASSET_VFX;
            draw_billboard(
                pos,
                crate::ue5_panels::ActorIconKind::Niagara,
                col,
                is_sel,
                if is_sel {
                    Some(ent.name.as_str())
                } else {
                    None
                },
            );
            if is_sel {
                draw_sphere_rings(
                    pos,
                    0.85,
                    Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 145),
                    1.1,
                );
            }
            continue;
        }

        // F. Ambient Sound / Audio Actors — UE5 Speaker Billboard + Attenuation Radius
        if cls == "AmbientSound" || cls == "AudioActor" || ent.tags.contains("Audio") {
            let col = Color32::from_rgb(176, 120, 245);
            draw_billboard(
                pos,
                crate::ue5_panels::ActorIconKind::Audio,
                col,
                is_sel,
                if is_sel {
                    Some(ent.name.as_str())
                } else {
                    None
                },
            );
            if is_sel {
                draw_sphere_rings(
                    pos,
                    4.5,
                    Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 135),
                    1.1,
                );
            }
            continue;
        }

        // G. Interactive Template Blueprint Actors (Pickup, JumpPad, LockedDoor, SaveTypewriter, Lantern)
        if cls == "BP_FlickeringLantern" {
            let col = Color32::from_rgb(255, 196, 68);
            draw_billboard(
                pos + Vec3::Y * 0.25,
                crate::ue5_panels::ActorIconKind::PointLight,
                col,
                is_sel,
                if is_sel {
                    Some(ent.name.as_str())
                } else {
                    None
                },
            );
            if is_sel {
                draw_sphere_rings(
                    pos,
                    3.5,
                    Color32::from_rgba_unmultiplied(255, 196, 68, 130),
                    1.1,
                );
            }
            continue;
        } else if cls == "BP_PickupItem" {
            let col = Color32::from_rgb(78, 228, 136);
            draw_sphere_rings(
                pos,
                0.55,
                Color32::from_rgba_unmultiplied(78, 228, 136, 140),
                1.0,
            );
            if is_sel {
                draw_billboard(
                    pos + Vec3::Y * 0.65,
                    crate::ue5_panels::ActorIconKind::EmptyActor,
                    col,
                    true,
                    Some(ent.name.as_str()),
                );
            }
            continue;
        } else if cls == "BP_JumpPad" {
            let col = Color32::from_rgb(72, 238, 132);
            if let (Some(a), Some(b)) = (proj(pos), proj(pos + Vec3::new(0.0, 1.8, 0.0))) {
                painter.line_segment([a, b], Stroke::new(2.4_f32, col));
                draw_badge(
                    b + Vec2::new(0.0, -10.0),
                    Color32::from_rgba_unmultiplied(12, 32, 20, 200),
                    col,
                    "JumpPad ↑",
                );
            }
            continue;
        } else if cls == "BP_LockedDoor" || cls == "BP_SaveTypewriter" {
            let col = Color32::from_rgb(245, 172, 62);
            if is_sel {
                let half = Vec3::new(0.95, 1.0, 0.85);
                draw_box_aabb(pos - half, pos + half, col, 1.4);
            }
            continue;
        }

        // H. Generic Empty / Blueprint Actors (no mesh and no child meshes) — UE5 Empty Actor Billboard!
        if ent.mesh.is_none()
            && !parents_with_child_meshes.contains(&ent.id)
            && !ent.tags.contains("ZombiePart")
            && !ent.tags.contains("RemyPart")
            && !ent.tags.contains("PlayerPart")
        {
            let col = Color32::from_rgb(118, 174, 232);
            draw_billboard(
                pos,
                crate::ue5_panels::ActorIconKind::EmptyActor,
                col,
                is_sel,
                if is_sel {
                    Some(ent.name.as_str())
                } else {
                    None
                },
            );
        }
    }
}

/// Draws an Unreal Engine 5-style glowing orange silhouette outline around the selected Actor
/// (and its attached child mesh parts) in the 3D Editor Viewport.
/// Computes true 3D front/back-facing silhouette boundary edges so ONLY the outer sides/contour
/// of the selected Actor are highlighted (never cluttered interior wireframe lines).
pub fn draw_ue5_selection_outline(
    painter: &egui::Painter,
    camera: &Camera,
    vp_rect: egui::Rect,
    world: &World,
    meshes: &engine_core::asset_registry::AssetRegistry,
    selected_entity: Option<EntityId>,
) {
    use egui::{Color32, Pos2, Stroke};
    use std::collections::HashMap;

    let Some(sel_id) = selected_entity else {
        return;
    };
    let Some(root_ent) = world.get(sel_id) else {
        return;
    };
    if !root_ent.active {
        return;
    }

    let glow_stroke = Stroke::new(4.5_f32, Color32::from_rgba_unmultiplied(255, 140, 12, 115));
    let core_stroke = Stroke::new(2.0_f32, Color32::from_rgb(255, 188, 46));

    let proj = |p: Vec3| -> Option<Pos2> {
        camera
            .project_to_screen(p, vp_rect.width(), vp_rect.height())
            .map(|[x, y]| Pos2::new(vp_rect.left() + x, vp_rect.top() + y))
    };

    let mut segs: Vec<(Pos2, Pos2)> = Vec::new();

    // Helper: draw true silhouette contour of an Oriented Bounding Box (exact 6-face front/back test)
    let push_obb_silhouette =
        |out: &mut Vec<(Pos2, Pos2)>, model: glam::Mat4, min_l: Vec3, max_l: Vec3| {
            let local_corners = [
                Vec3::new(min_l.x, min_l.y, min_l.z), // 0
                Vec3::new(max_l.x, min_l.y, min_l.z), // 1
                Vec3::new(max_l.x, max_l.y, min_l.z), // 2
                Vec3::new(min_l.x, max_l.y, min_l.z), // 3
                Vec3::new(min_l.x, min_l.y, max_l.z), // 4
                Vec3::new(max_l.x, min_l.y, max_l.z), // 5
                Vec3::new(max_l.x, max_l.y, max_l.z), // 6
                Vec3::new(min_l.x, max_l.y, max_l.z), // 7
            ];
            let wc: [Vec3; 8] = std::array::from_fn(|i| model.transform_point3(local_corners[i]));
            // 6 outward-facing CCW quads: [a, b, c, d]
            let faces: [[usize; 4]; 6] = [
                [0, 3, 2, 1], // -Z
                [4, 5, 6, 7], // +Z
                [0, 1, 5, 4], // -Y
                [3, 7, 6, 2], // +Y
                [0, 4, 7, 3], // -X
                [1, 2, 6, 5], // +X
            ];
            let mut edge_flags: HashMap<(usize, usize), (bool, bool)> = HashMap::with_capacity(12);
            for f in &faces {
                let n = (wc[f[1]] - wc[f[0]]).cross(wc[f[2]] - wc[f[0]]);
                let center = (wc[f[0]] + wc[f[1]] + wc[f[2]] + wc[f[3]]) * 0.25;
                let front = n.dot(camera.position - center) > 0.0;
                for k in 0..4 {
                    let a = f[k];
                    let b = f[(k + 1) % 4];
                    let key = if a < b { (a, b) } else { (b, a) };
                    let entry = edge_flags.entry(key).or_insert((false, false));
                    if front {
                        entry.0 = true;
                    } else {
                        entry.1 = true;
                    }
                }
            }
            for ((a, b), (has_front, has_back)) in edge_flags {
                if has_front && has_back {
                    if let (Some(pa), Some(pb)) = (proj(wc[a]), proj(wc[b])) {
                        out.push((pa, pb));
                    }
                }
            }
        };

    // Collect active mesh targets: if the selected actor is a composite root (e.g. `BP_ZombieEnemy`,
    // `Remy_Player`, imported GLB/FBX) with no mesh of its own, outline ONLY its real descendant meshes
    // in world space (never draw a fake 1x1x1m invisible box at the root's feet!).
    let mut targets: Vec<&engine_core::world::Entity> = Vec::new();
    if root_ent.mesh.is_some() {
        targets.push(root_ent);
    }
    for e in world.entities.values() {
        if !e.active || e.mesh.is_none() || e.id == sel_id {
            continue;
        }
        // Walk up parent chain (up to 8 levels) to catch direct children & nested sub-meshes
        let mut cur_parent = e.parent;
        let mut depth = 0;
        while let Some(pid) = cur_parent {
            if pid == sel_id {
                targets.push(e);
                break;
            }
            depth += 1;
            if depth >= 8 {
                break;
            }
            cur_parent = world.get(pid).and_then(|p| p.parent);
        }
    }
    // Only fall back to root entity when it truly has no mesh and no child meshes (Lights, PlayerStart, Cameras, empty Triggers)
    if targets.is_empty() {
        targets.push(root_ent);
    }

    for ent in targets {
        let model = world.world_matrix(ent.id);
        let mesh_name = ent.mesh.as_deref().unwrap_or("");

        // 1. Sphere primitive: exact view-aligned silhouette rim circle
        if mesh_name == "sphere" {
            let (scale_w, _rot_w, center) = model.to_scale_rotation_translation();
            let s = scale_w.abs();
            let radius = 0.5 * s.x.max(s.y).max(s.z);
            let to_cam = (camera.position - center).normalize_or_zero();
            if to_cam.length_squared() > 1e-4 {
                let up_ref = if to_cam.y.abs() > 0.95 {
                    Vec3::X
                } else {
                    Vec3::Y
                };
                let right = up_ref.cross(to_cam).normalize_or_zero();
                let up = to_cam.cross(right).normalize_or_zero();
                let steps = 40;
                let mut prev: Option<Pos2> = None;
                for i in 0..=steps {
                    let a = (i as f32 / steps as f32) * std::f32::consts::TAU;
                    let p = center + (right * a.cos() + up * a.sin()) * radius;
                    let cur = proj(p);
                    if let (Some(p0), Some(p1)) = (prev, cur) {
                        segs.push((p0, p1));
                    }
                    prev = cur;
                }
            }
            continue;
        }

        // 2. Cube / Plane primitives: fast exact OBB silhouette (only outer sides!)
        if mesh_name == "cube" {
            push_obb_silhouette(&mut segs, model, Vec3::splat(-0.5), Vec3::splat(0.5));
            continue;
        }
        if mesh_name == "plane" {
            push_obb_silhouette(
                &mut segs,
                model,
                Vec3::new(-0.5, -0.02, -0.5),
                Vec3::new(0.5, 0.02, 0.5),
            );
            continue;
        }

        // 3. Real 3D MeshData (including high-poly Skinned Characters like Zombies & Remy!):
        // true mesh silhouette contour edges (quantized so flat-shaded / UV-split faces share edges!)
        if let Some(mdata) = meshes.peek_mesh_by_name(mesh_name) {
            if !mdata.vertices.is_empty()
                && mdata.indices.len() >= 3
                && mdata.indices.len() <= 150_000
            {
                let qkey = |p: Vec3| -> (i32, i32, i32) {
                    (
                        (p.x * 500.0).round() as i32,
                        (p.y * 500.0).round() as i32,
                        (p.z * 500.0).round() as i32,
                    )
                };
                type EdgeKey = ((i32, i32, i32), (i32, i32, i32));
                let mut edges: HashMap<EdgeKey, (bool, bool, u8, Vec3, Vec3)> =
                    HashMap::with_capacity(mdata.indices.len().min(65_536));
                for tri in mdata.indices.chunks_exact(3) {
                    let (Some(v0), Some(v1), Some(v2)) = (
                        mdata.vertices.get(tri[0] as usize),
                        mdata.vertices.get(tri[1] as usize),
                        mdata.vertices.get(tri[2] as usize),
                    ) else {
                        continue;
                    };
                    let p0 = model.transform_point3(Vec3::from_array(v0.position));
                    let p1 = model.transform_point3(Vec3::from_array(v1.position));
                    let p2 = model.transform_point3(Vec3::from_array(v2.position));
                    let n = (p1 - p0).cross(p2 - p0);
                    if n.length_squared() < 1e-10 {
                        continue;
                    }
                    let front = n.dot(camera.position - p0) > 0.0;
                    let pts = [p0, p1, p2];
                    let keys = [qkey(p0), qkey(p1), qkey(p2)];
                    for k in 0..3 {
                        let ka = keys[k];
                        let kb = keys[(k + 1) % 3];
                        if ka == kb {
                            continue;
                        }
                        let (ek, pa, pb) = if ka < kb {
                            ((ka, kb), pts[k], pts[(k + 1) % 3])
                        } else {
                            ((kb, ka), pts[(k + 1) % 3], pts[k])
                        };
                        let entry = edges.entry(ek).or_insert((false, false, 0, pa, pb));
                        entry.2 = entry.2.saturating_add(1);
                        if front {
                            entry.0 = true;
                        } else {
                            entry.1 = true;
                        }
                    }
                }
                let is_char_part = ent.tags.contains("ZombiePart")
                    || ent.tags.contains("RemyPart")
                    || ent.tags.contains("CharacterVisual");
                for (_, (has_front, has_back, count, pa, pb)) in edges {
                    if (has_front && has_back) || (!is_char_part && has_front && count == 1) {
                        if let (Some(sa), Some(sb)) = (proj(pa), proj(pb)) {
                            segs.push((sa, sb));
                        }
                    }
                }
                continue;
            } else if !mdata.vertices.is_empty() {
                // Ultra-high-poly mesh (>150k indices): use exact world-space Mesh AABB silhouette
                let aabb = mdata.aabb();
                push_obb_silhouette(&mut segs, model, aabb.min, aabb.max);
                continue;
            }
        }

        // 4. Fallback for non-mesh actors (Lights, PlayerStart, Cameras, empty Blueprints): clean OBB silhouette
        push_obb_silhouette(&mut segs, model, Vec3::splat(-0.5), Vec3::splat(0.5));
    }

    // Two-pass UE5 glow rendering: soft orange outer halo first, then crisp bright gold-orange inner edge
    for &(a, b) in &segs {
        painter.line_segment([a, b], glow_stroke);
    }
    for &(a, b) in &segs {
        painter.line_segment([a, b], core_stroke);
    }
}
