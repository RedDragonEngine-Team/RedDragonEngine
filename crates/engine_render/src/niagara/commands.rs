use super::VfxController;
use engine_core::EngineContext;
use glam::Vec3;
use serde_json::Value;

pub const HOOK_ACTIONS: [(&str, &str); 4] = [
    ("vfx.command", "vfx_command"),
    ("niagara.spawn_at_location", "niagara_spawn_at_location"),
    ("niagara.set_user_param", "niagara_set_user_param"),
    ("niagara.surface_impact", "niagara_surface_impact"),
];

pub struct HostDefaults<'a> {
    pub spawn_position: Vec3,
    pub attachment_entity: &'a str,
    pub attachment_position: Vec3,
}

/// Applies a queued DragonFX command on the host simulation thread.
pub fn apply(
    controller: &mut VfxController,
    ctx: &EngineContext,
    action: &str,
    act: &Value,
    defaults: &HostDefaults<'_>,
) {
    match action {
        "niagara_spawn_at_location" => {
            let sys = act
                .get("system_name")
                .and_then(|v| v.as_str())
                .unwrap_or("NS_Fire_Campfire");
            let sc = act.get("scale").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32;
            let tag = act.get("tag").and_then(|v| v.as_str()).unwrap_or("BpVfx");
            let loc = act
                .get("location")
                .and_then(|v| v.as_array())
                .filter(|a| a.len() >= 3)
                .map(|a| {
                    Vec3::new(
                        a[0].as_f64().unwrap_or(0.0) as f32,
                        a[1].as_f64().unwrap_or(0.0) as f32,
                        a[2].as_f64().unwrap_or(0.0) as f32,
                    )
                })
                .unwrap_or(Vec3::ZERO);
            let _ = controller.spawn_system_at_location(sys, loc, sc, tag, None);
        }
        "niagara_set_user_param" => {
            let tag = act
                .get("instance_tag")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let param = act
                .get("param_name")
                .and_then(|v| v.as_str())
                .unwrap_or("Intensity");
            let val = act.get("value").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32;
            controller.set_user_param_float(tag, param, val);
        }
        "niagara_surface_impact" => {
            let surf_s = act
                .get("surface")
                .and_then(|v| v.as_str())
                .unwrap_or("Metal");
            let surf = engine_core::material::PhysicalSurfaceType::from_name(surf_s)
                .unwrap_or(engine_core::material::PhysicalSurfaceType::Metal);
            let inten = act.get("intensity").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32;
            let loc = act
                .get("location")
                .and_then(|v| v.as_array())
                .filter(|a| a.len() >= 3)
                .map(|a| {
                    Vec3::new(
                        a[0].as_f64().unwrap_or(0.0) as f32,
                        a[1].as_f64().unwrap_or(0.0) as f32,
                        a[2].as_f64().unwrap_or(0.0) as f32,
                    )
                })
                .unwrap_or(Vec3::ZERO);
            let _ = controller.trigger_surface_impact(&super::VfxImpactEvent {
                surface: surf,
                location: loc,
                normal: Vec3::Y,
                intensity: inten,
            });
        }
        "vfx_command" => {
            let op = act.get("op").and_then(|v| v.as_str()).unwrap_or("");
            let tag = act.get("tag").and_then(|v| v.as_str()).unwrap_or("");
            match op {
                "spawn" => {
                    let sys = act
                        .get("system_name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("NS_Fire_Campfire");
                    let _ = controller.spawn_system_at_location(
                        sys,
                        defaults.spawn_position,
                        1.0,
                        tag,
                        None,
                    );
                }
                "spawn_attached" => {
                    let sys = act
                        .get("system_name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("NS_Anime_Aura");
                    let ent = act
                        .get("entity_name")
                        .and_then(|v| v.as_str())
                        .unwrap_or(defaults.attachment_entity);
                    let sock = act
                        .get("socket_name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("root");
                    let off = act
                        .get("offset")
                        .and_then(|v| v.as_array())
                        .filter(|a| a.len() >= 3)
                        .map(|a| {
                            Vec3::new(
                                a[0].as_f64().unwrap_or(0.0) as f32,
                                a[1].as_f64().unwrap_or(0.0) as f32,
                                a[2].as_f64().unwrap_or(0.0) as f32,
                            )
                        })
                        .unwrap_or(Vec3::ZERO);
                    let base_pos = ctx
                        .world
                        .read()
                        .find_by_name(ent)
                        .map(|e| e.transform.position)
                        .unwrap_or(defaults.attachment_position);
                    let _ = controller.spawn_system_attached(
                        sys,
                        ent,
                        sock,
                        off,
                        base_pos + off,
                        1.0,
                        tag,
                    );
                }
                "spawn_composition" => {
                    let cid = act
                        .get("composition_id")
                        .and_then(|v| v.as_str())
                        .unwrap_or("COMP_CinematicEnergyBlast");
                    let sc = act.get("scale").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32;
                    let loc = act
                        .get("location")
                        .and_then(|v| v.as_array())
                        .filter(|a| a.len() >= 3)
                        .map(|a| {
                            Vec3::new(
                                a[0].as_f64().unwrap_or(0.0) as f32,
                                a[1].as_f64().unwrap_or(0.0) as f32,
                                a[2].as_f64().unwrap_or(0.0) as f32,
                            )
                        })
                        .unwrap_or(defaults.spawn_position);
                    let _ = controller.spawn_composition(cid, loc, sc);
                }
                "play" => controller.set_instance_playback(tag, true, false, false),
                "pause" => controller.set_instance_playback(tag, false, true, false),
                "destroy" => controller.set_instance_playback(tag, false, false, true),
                "set_color" => {
                    if let Some(c) = act
                        .get("rgba")
                        .and_then(|v| v.as_array())
                        .filter(|a| a.len() >= 4)
                    {
                        controller.set_instance_color(
                            tag,
                            [
                                c[0].as_f64().unwrap_or(1.0) as f32,
                                c[1].as_f64().unwrap_or(1.0) as f32,
                                c[2].as_f64().unwrap_or(1.0) as f32,
                                c[3].as_f64().unwrap_or(1.0) as f32,
                            ],
                        );
                    }
                }
                "set_direction" => {
                    if let Some(d) = act
                        .get("direction")
                        .and_then(|v| v.as_array())
                        .filter(|a| a.len() >= 3)
                    {
                        controller.set_instance_direction(
                            tag,
                            Vec3::new(
                                d[0].as_f64().unwrap_or(0.0) as f32,
                                d[1].as_f64().unwrap_or(1.0) as f32,
                                d[2].as_f64().unwrap_or(0.0) as f32,
                            ),
                        );
                    }
                }
                "set_quality" => {
                    let q = act
                        .get("quality")
                        .and_then(|v| v.as_str())
                        .unwrap_or("High")
                        .to_lowercase();
                    let tier = match q.as_str() {
                        "minimal" => super::ScalabilityTier::Minimal,
                        "low" => super::ScalabilityTier::Low,
                        "medium" => super::ScalabilityTier::Medium,
                        "ultra" => super::ScalabilityTier::Ultra,
                        _ => super::ScalabilityTier::High,
                    };
                    controller.set_instance_quality(tag, tier);
                }
                "burst" => {
                    let cnt = act.get("count").and_then(|v| v.as_u64()).map(|n| n as u32);
                    controller.trigger_burst_on(tag, cnt);
                }
                "enable_emitter" => {
                    let em = act.get("emitter").and_then(|v| v.as_str()).unwrap_or("*");
                    let en = act.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true);
                    controller.set_emitter_enabled(tag, em, en);
                }
                "attach_socket" => {
                    let ent = act
                        .get("entity_name")
                        .and_then(|v| v.as_str())
                        .unwrap_or(defaults.attachment_entity);
                    let sock = act
                        .get("socket_name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("root");
                    let off = act
                        .get("offset")
                        .and_then(|v| v.as_array())
                        .filter(|a| a.len() >= 3)
                        .map(|a| {
                            Vec3::new(
                                a[0].as_f64().unwrap_or(0.0) as f32,
                                a[1].as_f64().unwrap_or(0.0) as f32,
                                a[2].as_f64().unwrap_or(0.0) as f32,
                            )
                        })
                        .unwrap_or(Vec3::ZERO);
                    controller.attach_to_socket(tag, ent, sock, off);
                }
                "set_vector_field" => {
                    let s = act.get("strength").and_then(|v| v.as_f64()).unwrap_or(1.5) as f32;
                    let f = act.get("frequency").and_then(|v| v.as_f64()).unwrap_or(1.5) as f32;
                    controller.set_instance_vector_field_turbulence(tag, s, f);
                }
                "set_collision" => {
                    let en = act.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true);
                    let r = act
                        .get("restitution")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.45) as f32;
                    controller.set_instance_collision_enabled(tag, en, r);
                }
                _ => {}
            }
        }
        _ => {}
    }
}
