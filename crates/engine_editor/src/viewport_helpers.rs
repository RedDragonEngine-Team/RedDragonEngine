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
    let orig = world.get(id)?.clone();
    let mut copy = Entity::new(format!("{}_Copy", orig.name));
    copy.class_name = orig.class_name.clone();
    copy.transform = orig.transform;
    copy.transform.position += Vec3::new(1.5, 0.0, 0.0);
    copy.mesh = orig.mesh.clone();
    copy.material = orig.material.clone();
    copy.light = orig.light.clone();
    copy.tags = orig.tags.clone();
    copy.active = orig.active;
    let new_root = world.spawn(copy);

    // Also duplicate composite children (e.g. Remy parts) attached to this root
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
        ccopy.mesh = ch.mesh;
        ccopy.material = ch.material;
        ccopy.tags = ch.tags;
        ccopy.active = ch.active;
        ccopy.parent = Some(new_root);
        world.spawn(ccopy);
    }
    Some(new_root)
}

/// Intersects a screen ray with the `Y = 0` ground plane for viewport drag-and-drop & terrain brushes.
pub fn raycast_ground(camera: &Camera, local_x: f32, local_y: f32, vp_w: f32, vp_h: f32) -> Option<Vec3> {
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
