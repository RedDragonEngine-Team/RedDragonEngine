//! First-Person Shooter / Explorer Template: First-Person mouse-look controller, target pillars, stairs & BP_ThirdPersonCharacter.

use super::ProjectTemplateBuilder;
use crate::EditorApp;
use engine_core::world::{Entity, LightComponent, Transform};
use engine_gameplay::player_controller::ControlScheme;
use engine_physics::{BodyKind, ColliderShapeDesc, RigidBodyDesc};
use engine_ui::UiTree;
use glam::{Quat, Vec3};

pub struct FirstPersonTemplate;

impl ProjectTemplateBuilder for FirstPersonTemplate {
    fn content_folders(&self) -> &'static [&'static str] {
        &["Blueprints", "Meshes", "Materials", "Audio", "UI"]
    }

    fn build(&self, app: &mut EditorApp) {
        app.ctx.world.write().level_name = format!("{}_FirstPerson", app.project_name);
        app.spawn_default_level_lights();
        app.player_ctrl.scheme = ControlScheme::FirstPerson;

        let mut hud = UiTree::new();
        hud.create_default_hud();
        app.ui_widgets.insert("WBP_MainHUD".into(), hud);
        app.active_widget_name = "WBP_MainHUD".into();

        let floor = app.ctx.world.write().spawn(
            Entity::new("FPS_Arena_Floor")
                .with_class("StaticMeshActor")
                .with_transform(Transform::from_xyz(0.0, 0.0, 0.0))
                .with_mesh("plane", "rock"),
        );
        app.physics.add_body(
            floor,
            Vec3::new(0.0, -0.5, 0.0),
            Quat::IDENTITY,
            &RigidBodyDesc {
                kind: BodyKind::Static,
                shape: ColliderShapeDesc::Box { half_extents: [25.0, 0.5, 25.0] },
                ..Default::default()
            },
        );

        let (parts, rscale, skel, clips, sm) = EditorApp::load_remy_or_fallback_rig(&app.ctx);
        app.player_rig_parts = parts;
        app.player_rig_scale = rscale;
        app.mannequin_skel = skel;
        app.mannequin_clips = clips;
        app.mannequin_sm = sm;
        let _hero = EditorApp::spawn_player_character_into_world(&app.ctx, &app.player_rig_parts, app.player_rig_scale, Vec3::new(0.0, 0.0, 5.0));
        if let Some(r) = app.renderer.as_mut() {
            EditorApp::load_remy_gpu_textures(&app.ctx, r);
        }
        app.install_third_person_character_blueprint();
        app.set_player_visible_in_world(false);
        let ps = app.spawn_player_start(Vec3::new(0.0, 0.0, 5.0), Quat::IDENTITY);
        app.selected_entity = Some(ps);

        // Target range pillars + warm spot light
        for (i, x) in [-4.5_f32, -1.5, 1.5, 4.5].iter().enumerate() {
            let pos = Vec3::new(*x, 1.2, -5.0);
            let tid = app.ctx.world.write().spawn(
                Entity::new(format!("Target_Pillar_{}", i + 1))
                    .with_class("StaticMeshActor")
                    .with_transform(Transform { position: pos, rotation: Quat::IDENTITY, scale: Vec3::new(0.9, 2.4, 0.9) })
                    .with_mesh("cube", "metal"),
            );
            app.physics.add_body(tid, pos, Quat::IDENTITY, &RigidBodyDesc::default());
        }
        app.ctx.world.write().spawn(
            Entity::new("Blockout_Stairs_Range")
                .with_class("StaticMeshActor")
                .with_transform(Transform::from_xyz(-5.5, 0.0, 0.0))
                .with_mesh("stairs", "iron"),
        );
        let spot_rot = Quat::from_euler(glam::EulerRot::YXZ, 0.0, -0.6, 0.0);
        app.spawn_light_actor("SpotLight_Range", Vec3::new(0.0, 5.5, -1.0), spot_rot, LightComponent::spot([1.0, 0.92, 0.78], 5.5, 18.0, 22.0, 42.0));
    }
}
