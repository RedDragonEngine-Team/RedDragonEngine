//! First-Person Shooter / Explorer Template: True First-Person eye-level mouse-look controller,
//! target pillars, stairs & BP_FirstPersonCharacter (no third-person body mesh).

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
        &[
            "FirstPerson/Maps",
            "FirstPerson/Blueprints",
            "FirstPerson/Weapons",
            "FirstPerson/Meshes",
            "FirstPerson/Materials",
            "FirstPerson/Audio",
            "FirstPerson/UI",
        ]
    }

    fn build(&self, app: &mut EditorApp) {
        app.ctx.world.write().level_name = format!("{}_FirstPerson", app.project_name);
        app.spawn_default_level_lights();

        // Configure true First-Person Engine Settings & Controller (persisted into PIE!)
        app.engine_settings = engine_core::settings::EngineSettings::first_person_preset();
        app.apply_engine_settings_live();
        app.player_ctrl.scheme = ControlScheme::FirstPerson;
        app.player_ctrl.position = Vec3::new(0.0, 0.0, 5.0);
        app.player_ctrl.cam_yaw = 0.0;
        app.player_ctrl.cam_pitch = 0.0;

        let mut hud = UiTree::new();
        hud.create_default_hud();
        app.ui_widgets.insert("WBP_MainHUD".into(), hud);
        app.widget_graphs.insert(
            "WBP_MainHUD".into(),
            EditorApp::make_default_widget_graph("WBP_MainHUD"),
        );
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
                shape: ColliderShapeDesc::Box {
                    half_extents: [25.0, 0.5, 25.0],
                },
                ..Default::default()
            },
        );

        app.install_first_person_full_blueprints();
        app.engine_settings.default_game_mode = "BP_FirstPersonGameMode".into();
        let ps = app.spawn_player_start(Vec3::new(0.0, 0.0, 5.0), Quat::IDENTITY);
        app.selected_entity = Some(ps);

        // Target range pillars + warm spot light
        for (i, x) in [-4.5_f32, -1.5, 1.5, 4.5].iter().enumerate() {
            let pos = Vec3::new(*x, 1.2, -5.0);
            let tid = app.ctx.world.write().spawn(
                Entity::new(format!("Target_Pillar_{}", i + 1))
                    .with_class("StaticMeshActor")
                    .with_transform(Transform {
                        position: pos,
                        rotation: Quat::IDENTITY,
                        scale: Vec3::new(0.9, 2.4, 0.9),
                    })
                    .with_mesh("cube", "metal"),
            );
            app.physics.add_body(
                tid,
                pos,
                Quat::IDENTITY,
                &RigidBodyDesc {
                    kind: BodyKind::Dynamic,
                    shape: ColliderShapeDesc::Box {
                        half_extents: [0.45, 1.2, 0.45],
                    },
                    ..Default::default()
                },
            );
        }
        app.ctx.world.write().spawn(
            Entity::new("Blockout_Stairs_Range")
                .with_class("StaticMeshActor")
                .with_transform(Transform::from_xyz(-5.5, 0.0, 0.0))
                .with_mesh("stairs", "iron"),
        );
        let spot_rot = Quat::from_euler(glam::EulerRot::YXZ, 0.0, -0.6, 0.0);
        app.spawn_light_actor(
            "SpotLight_Range",
            Vec3::new(0.0, 5.5, -1.0),
            spot_rot,
            LightComponent::spot([1.0, 0.92, 0.78], 5.5, 18.0, 22.0, 42.0),
        );

        // Eye-level initial Editor camera framing the target range
        app.camera.position = Vec3::new(0.0, 2.4, 8.5);
        app.camera.target = Vec3::new(0.0, 1.4, -4.0);
        app.camera.fov_degrees = 75.0;
    }
}
