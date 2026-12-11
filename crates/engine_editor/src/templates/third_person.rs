//! Third-Person Character Template: playable Remy with BP_ThirdPersonCharacter, physics arena & cover boxes.

use super::ProjectTemplateBuilder;
use crate::EditorApp;
use engine_core::world::{Entity, Transform};
use engine_gameplay::player_controller::ControlScheme;
use engine_physics::{BodyKind, ColliderShapeDesc, RigidBodyDesc};
use engine_ui::UiTree;
use glam::{Quat, Vec3};

pub struct ThirdPersonTemplate;

impl ProjectTemplateBuilder for ThirdPersonTemplate {
    fn content_folders(&self) -> &'static [&'static str] {
        &[
            "ThirdPerson/Maps",
            "ThirdPerson/Blueprints",
            "ThirdPerson/Characters",
            "ThirdPerson/Animations",
            "ThirdPerson/Meshes",
            "ThirdPerson/Materials",
            "ThirdPerson/Audio",
            "ThirdPerson/UI",
        ]
    }

    fn build(&self, app: &mut EditorApp) {
        app.ctx.world.write().level_name = format!("{}_ThirdPerson", app.project_name);
        app.spawn_default_level_lights();
        app.player_ctrl.scheme = ControlScheme::ThirdPerson;

        let mut hud = UiTree::new();
        hud.create_default_hud();
        app.ui_widgets.insert("WBP_MainHUD".into(), hud);
        app.active_widget_name = "WBP_MainHUD".into();

        let floor = app.ctx.world.write().spawn(
            Entity::new("Arena_Floor")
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

        let (parts, rscale, skel, clips, sm) = EditorApp::load_remy_or_fallback_rig(&app.ctx);
        app.player_rig_parts = parts;
        app.player_rig_scale = rscale;
        app.set_mannequin_skeleton(skel);
        app.mannequin_clips = clips;
        app.mannequin_sm = sm;
        let _hero = EditorApp::spawn_player_character_into_world(
            &app.ctx,
            &app.player_rig_parts,
            app.player_rig_scale,
            Vec3::ZERO,
        );
        if let Some(r) = app.renderer.as_mut() {
            EditorApp::load_remy_gpu_textures(&app.ctx, r);
        }
        app.install_third_person_full_blueprints();
        app.engine_settings.default_game_mode = "BP_ThirdPersonGameMode".into();
        app.set_player_visible_in_world(false);
        let ps = app.spawn_player_start(Vec3::ZERO, Quat::IDENTITY);
        app.selected_entity = Some(ps);

        for (i, x) in [-3.0_f32, 0.0, 3.0].iter().enumerate() {
            let pos = Vec3::new(*x, 1.0, -4.0);
            let bid = app.ctx.world.write().spawn(
                Entity::new(format!("Cover_Box_{}", i))
                    .with_class("StaticMeshActor")
                    .with_transform(Transform::from_xyz(pos.x, pos.y, pos.z))
                    .with_mesh("cube", "wood"),
            );
            app.physics
                .add_body(bid, pos, Quat::IDENTITY, &RigidBodyDesc::default());
        }
    }
}
