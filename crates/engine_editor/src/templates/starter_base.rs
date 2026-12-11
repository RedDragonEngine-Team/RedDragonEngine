//! Starter Content (Base 3D Template): sculpted terrain, lights, physics crate, Remy BP_ThirdPersonCharacter, Niagara VFX & HUD.

use super::ProjectTemplateBuilder;
use crate::EditorApp;
use engine_core::world::{Entity, LightComponent, Transform};
use engine_physics::{BodyKind, ColliderShapeDesc, RigidBodyDesc};
use engine_scripting::{BlueprintGraph, BlueprintNodeKind, BlueprintVariable, PinType};
use engine_ui::UiTree;
use glam::{Quat, Vec3};

pub struct StarterBaseTemplate;

impl ProjectTemplateBuilder for StarterBaseTemplate {
    fn content_folders(&self) -> &'static [&'static str] {
        &[
            "StarterBase/Maps",
            "StarterBase/Blueprints",
            "StarterBase/Characters",
            "StarterBase/Meshes",
            "StarterBase/Materials",
            "StarterBase/Audio",
            "StarterBase/Particles",
            "StarterBase/UI",
            "StarterBase/Props",
        ]
    }

    fn build(&self, app: &mut EditorApp) {
        app.spawn_default_level_lights();
        {
            let mut w = app.ctx.world.write();
            w.level_name = format!("{}_Starter", app.project_name);
            let floor = w.spawn(
                Entity::new("Floor_Terrain")
                    .with_class("StaticMeshActor")
                    .with_transform(Transform::from_xyz(0.0, 0.0, 0.0))
                    .with_mesh("terrain", "default")
                    .with_tag("Landscape"),
            );
            app.physics.add_body(
                floor,
                Vec3::new(0.0, -0.5, 0.0),
                Quat::IDENTITY,
                &RigidBodyDesc {
                    kind: BodyKind::Static,
                    shape: ColliderShapeDesc::Box {
                        half_extents: [30.0, 0.5, 30.0],
                    },
                    ..Default::default()
                },
            );
            w.spawn(
                Entity::new("SM_Chrome_Orb")
                    .with_class("StaticMeshActor")
                    .with_transform(Transform {
                        position: Vec3::new(-2.2, 1.2, 0.0),
                        rotation: Quat::IDENTITY,
                        scale: Vec3::splat(1.6),
                    })
                    .with_mesh("sphere", "metal"),
            );
            let crate_id = w.spawn(
                Entity::new("BP_Physics_Crate")
                    .with_class("StaticMeshActor")
                    .with_transform(Transform::from_xyz(0.0, 3.4, 0.0))
                    .with_mesh("cube", "wood"),
            );
            app.physics.add_body(
                crate_id,
                Vec3::new(0.0, 3.4, 0.0),
                Quat::IDENTITY,
                &RigidBodyDesc::default(),
            );
            app.selected_entity = Some(crate_id);
            w.spawn(
                Entity::new("BP_Spinning_Obelisk")
                    .with_class("Actor")
                    .with_transform(Transform {
                        position: Vec3::new(2.8, 1.4, -0.6),
                        rotation: Quat::IDENTITY,
                        scale: Vec3::new(1.1, 2.2, 1.1),
                    })
                    .with_mesh("cube", "rock"),
            );
        }

        let (parts, rscale, skel, clips, sm) = EditorApp::load_remy_or_fallback_rig(&app.ctx);
        app.player_rig_parts = parts;
        app.player_rig_scale = rscale;
        app.set_mannequin_skeleton(skel);
        app.mannequin_clips = clips;
        app.mannequin_sm = sm;
        let hero = EditorApp::spawn_player_character_into_world(
            &app.ctx,
            &app.player_rig_parts,
            app.player_rig_scale,
            Vec3::new(0.0, 0.0, 2.5),
        );
        if let Some(ent) = app.ctx.world.write().get_mut(hero) {
            ent.class_name = "BP_StarterCharacter".into();
        }
        if let Some(r) = app.renderer.as_mut() {
            EditorApp::load_remy_gpu_textures(&app.ctx, r);
        }
        app.install_starter_base_blueprints();
        app.engine_settings.default_game_mode = "BP_StarterGameMode".into();
        app.set_player_visible_in_world(false);
        let ps = app.spawn_player_start(Vec3::new(0.0, 0.0, 2.5), Quat::IDENTITY);
        app.selected_entity = Some(ps);

        // Realistic 4-Layer Niagara Hero Asset (`NS_Brazier_CinematicFire`) + Iron Brazier + Dynamic Firelight!
        let brazier_pos = Vec3::new(-2.2, 0.0, 2.2);
        let fire_pos = Vec3::new(-2.2, 0.85, 2.2);
        {
            let mut w = app.ctx.world.write();
            w.spawn(
                Entity::new("SM_Iron_Brazier")
                    .with_class("StaticMeshActor")
                    .with_transform(Transform {
                        position: brazier_pos + Vec3::new(0.0, 0.35, 0.0),
                        rotation: Quat::IDENTITY,
                        scale: Vec3::new(0.95, 0.70, 0.95),
                    })
                    .with_mesh("cube", "metal")
                    .with_tag("Prop"),
            );
            let mut vfx_actor = Entity::new("NS_Brazier_CinematicFire")
                .with_class("NiagaraActor")
                .with_transform(Transform::from_xyz(fire_pos.x, fire_pos.y, fire_pos.z))
                .with_tag("NiagaraVFX");
            vfx_actor.components.insert(
                "niagara_system".into(),
                serde_json::json!("NS_Brazier_CinematicFire"),
            );
            w.spawn(vfx_actor);
        }
        app.spawn_light_actor(
            "PointLight_BrazierGlow",
            fire_pos + Vec3::new(0.0, 0.65, 0.0),
            Quat::IDENTITY,
            LightComponent::point([1.0, 0.56, 0.18], 5.5, 11.0),
        );
        let _ = app.niagara.vfx.spawn_system_at_location(
            "NS_Brazier_CinematicFire",
            fire_pos,
            1.0,
            "StarterBrazier",
            None,
        );
        app.active_niagara_system = "NS_Brazier_CinematicFire".into();
        app.playing = true;

        let mut bp = BlueprintGraph::new("BP_MinimalDefault");
        let n_tick = bp.add_node("Event Tick", [20.0, 40.0], BlueprintNodeKind::EventTick);
        let n_rot = bp.add_node(
            "Rotate Yaw",
            [240.0, 40.0],
            BlueprintNodeKind::RotateEntityYaw {
                entity_name: "BP_Spinning_Obelisk".into(),
                degrees_per_sec: 35.0,
            },
        );
        bp.connect(n_tick, "exec_out", n_rot, "exec_in");
        bp.add_variable(BlueprintVariable::new("RotationSpeed", PinType::Float));
        bp.add_function("PulseObelisk");
        if let Some(f) = bp.functions.iter_mut().find(|f| f.name == "PulseObelisk") {
            f.category = "Effects".into();
            let entry_id = f
                .graph
                .nodes
                .values()
                .find(|n| matches!(n.kind, BlueprintNodeKind::FunctionEntry { .. }))
                .map(|n| n.id);
            let ret_id = f
                .graph
                .nodes
                .values()
                .find(|n| matches!(n.kind, BlueprintNodeKind::FunctionReturn))
                .map(|n| n.id);
            if let Some(eid) = entry_id {
                if let Some(n) = f.graph.nodes.get_mut(&eid) {
                    n.position = [40.0, 120.0];
                }
            }
            if let Some(rid) = ret_id {
                if let Some(n) = f.graph.nodes.get_mut(&rid) {
                    n.position = [760.0, 120.0];
                }
            }
            if let (Some(eid), Some(rid)) = (entry_id, ret_id) {
                f.graph
                    .links
                    .retain(|l| !(l.from_node == eid && l.to_node == rid));
            }
            let rot = f.graph.add_node(
                "Boost Obelisk Spin",
                [280.0, 120.0],
                BlueprintNodeKind::RotateEntityYaw {
                    entity_name: "BP_Spinning_Obelisk".into(),
                    degrees_per_sec: 90.0,
                },
            );
            let log = f.graph.add_node(
                "Print Pulse",
                [520.0, 120.0],
                BlueprintNodeKind::PrintLog {
                    message: "Obelisk Pulse Activated!".into(),
                },
            );
            if let Some(eid) = entry_id {
                f.graph.connect(eid, "exec_out", rot, "exec_in");
            }
            f.graph.connect(rot, "exec_out", log, "exec_in");
            if let Some(rid) = ret_id {
                f.graph.connect(log, "exec_out", rid, "exec_in");
            }
        }
        bp.compile();
        app.blueprints.write().insert(bp);
        app.install_third_person_character_blueprint();

        let mut hud = UiTree::new();
        hud.create_default_hud();
        app.ui_widgets.insert("WBP_MainHUD".into(), hud);
        app.widget_graphs.insert(
            "WBP_MainHUD".into(),
            EditorApp::make_default_widget_graph("WBP_MainHUD"),
        );
        let mut inv = UiTree::new();
        inv.create_inventory_modal();
        app.ui_widgets.insert("WBP_Inventory".into(), inv);
        app.widget_graphs.insert(
            "WBP_Inventory".into(),
            EditorApp::make_default_widget_graph("WBP_Inventory"),
        );
        app.active_widget_name = "WBP_MainHUD".into();
    }
}
