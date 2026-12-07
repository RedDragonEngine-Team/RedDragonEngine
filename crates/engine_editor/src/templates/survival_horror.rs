//! Survival Horror Template: Resident Evil 3D fixed security camera (active in PIE),
//! SurvivalHorror + PreRenderedBG plugins, atmospheric 3D Mansion Hallway, dramatic SpotLight + Lantern,
//! non-blocking WBP_MainHUD + Tab-toggled WBP_Inventory modal.

use super::ProjectTemplateBuilder;
use crate::EditorApp;
use engine_core::world::{Entity, LightComponent, Transform};
use engine_gameplay::player_controller::ControlScheme;
use engine_physics::{BodyKind, ColliderShapeDesc, RigidBodyDesc};
use engine_ui::UiTree;
use glam::{Quat, Vec3};

pub struct SurvivalHorrorTemplate;

impl ProjectTemplateBuilder for SurvivalHorrorTemplate {
    fn content_folders(&self) -> &'static [&'static str] {
        &["Blueprints", "Meshes", "Materials", "Audio", "UI"]
    }

    fn required_plugins(&self) -> &'static [&'static str] {
        &["official.prerendered_bg", "genre.survival_horror"]
    }

    fn build(&self, app: &mut EditorApp) {
        app.ctx.world.write().level_name = format!("{}_Horror", app.project_name);
        app.re_fixed_camera_mode = true;
        app.player_ctrl.scheme = ControlScheme::TankSurvivalHorror;

        // Main non-blocking HUD active by default; Inventory opens on Tab in PIE!
        let mut hud = UiTree::new();
        hud.create_default_hud();
        app.ui_widgets.insert("WBP_MainHUD".into(), hud);
        app.widget_graphs.insert("WBP_MainHUD".into(), EditorApp::make_default_widget_graph("WBP_MainHUD"));

        // Resident Evil Remake (GameCube / HD Remaster) Inventory exposed as BOTH:
        // - UMG Widget Blueprint (`WBP_Inventory` + full EventGraph & Functions)
        // - Standalone Blueprint Controller (`BP_REmakeInventoryController` in `Blueprints` folder!)
        let inv_bp = crate::app::remake_inventory_ui::build_remake_inventory_widget_blueprint();
        let inv_graph = crate::app::remake_inventory_ui::make_remake_inventory_widget_graph();
        app.ui_widgets.insert("WBP_Inventory".into(), inv_bp);
        app.widget_graphs.insert("WBP_Inventory".into(), inv_graph.clone());
        {
            let mut ctrl_bp = inv_graph;
            ctrl_bp.name = "BP_REmakeInventoryController".into();
            app.blueprints.write().insert(ctrl_bp);
        }
        app.remake_inventory = plugin_survival_horror::RemakeInventory::default_mansion_loadout();
        app.active_widget_name = "WBP_MainHUD".into();

        if let Some(r) = app.renderer.as_mut() {
            r.prerendered_mode = false;
            r.settings.vignette = 0.42;
            r.settings.saturation = 0.78;
            r.settings.bloom_intensity = 0.25;
            r.settings.gi_intensity = 0.45;
        }

        // Mansion Hallway 3D Architecture (Floor, Side Walls, Back Wall, Pillars, Locked Door, Table)
        let floor = app.ctx.world.write().spawn(
            Entity::new("Mansion_Floor")
                .with_class("StaticMeshActor")
                .with_transform(Transform::from_xyz(0.0, 0.0, 0.0))
                .with_mesh("plane", "stone"),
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

        let arch_pieces = [
            ("Mansion_Wall_Left", Vec3::new(-5.2, 2.5, 0.0), Vec3::new(0.4, 5.0, 14.0), "stone"),
            ("Mansion_Wall_Right", Vec3::new(5.2, 2.5, 0.0), Vec3::new(0.4, 5.0, 14.0), "stone"),
            ("Mansion_Wall_Back", Vec3::new(0.0, 2.5, -6.8), Vec3::new(10.8, 5.0, 0.4), "stone"),
            ("Locked_Mansion_Door", Vec3::new(0.0, 1.4, -6.55), Vec3::new(1.8, 2.8, 0.18), "wood"),
            ("Mansion_Pillar_FL", Vec3::new(-4.5, 2.5, 2.8), Vec3::new(0.65, 5.0, 0.65), "stone"),
            ("Mansion_Pillar_FR", Vec3::new(4.5, 2.5, 2.8), Vec3::new(0.65, 5.0, 0.65), "stone"),
            ("Mansion_Pillar_BL", Vec3::new(-4.5, 2.5, -3.2), Vec3::new(0.65, 5.0, 0.65), "stone"),
            ("Mansion_Pillar_BR", Vec3::new(4.5, 2.5, -3.2), Vec3::new(0.65, 5.0, 0.65), "stone"),
            ("Hallway_Table", Vec3::new(-3.4, 0.45, -1.2), Vec3::new(1.1, 0.9, 1.8), "wood"),
            ("Old_Save_Typewriter", Vec3::new(-3.4, 1.02, -1.2), Vec3::new(0.45, 0.25, 0.4), "iron"),
        ];
        for (name, pos, scale, mat) in arch_pieces {
            app.ctx.world.write().spawn(
                Entity::new(name)
                    .with_class("StaticMeshActor")
                    .with_transform(Transform { position: pos, rotation: Quat::IDENTITY, scale })
                    .with_mesh("cube", mat),
            );
        }

        // Player Character rig (hidden in Editor; spawns at UE5 `PlayerStart` on Play-In-Editor!)
        let (parts, rscale, skel, clips, sm) = EditorApp::load_remy_or_fallback_rig(&app.ctx);
        app.player_rig_parts = parts;
        app.player_rig_scale = rscale;
        app.mannequin_skel = skel;
        app.mannequin_clips = clips;
        app.mannequin_sm = sm;
        let _hero = EditorApp::spawn_player_character_into_world(
            &app.ctx,
            &app.player_rig_parts,
            app.player_rig_scale,
            Vec3::new(0.0, 0.0, 2.0),
        );
        app.player_ctrl.position = Vec3::new(0.0, 0.0, 2.0);
        if let Some(r) = app.renderer.as_mut() {
            EditorApp::load_remy_gpu_textures(&app.ctx, r);
        }
        app.configure_survival_horror_anim_mode();
        app.install_third_person_character_blueprint();
        app.set_player_visible_in_world(false);

        // Place UE5 PlayerStart where Remy will spawn on Play (PIE)
        let ps_id = app.spawn_player_start(Vec3::new(0.0, 0.0, 2.0), Quat::IDENTITY);
        app.selected_entity = Some(ps_id);

        // Register & spawn 2 reusable `BP_ZombieEnemy` Blueprint units + BT exclusively in Survival Horror!
        app.bt_editor.install_zombie_behavior_tree();
        app.install_zombie_enemy_blueprint();
        let _ = app.spawn_zombie_enemy_at(Vec3::new(-1.1, 0.0, -3.6));
        let _ = app.spawn_zombie_enemy_at(Vec3::new(1.4, 0.0, -4.8));

        // Moody Survival Horror Lighting (Moonlight + Night Sky + Dramatic Overhead Spot + Warm Table Lantern)
        let moon_rot = Quat::from_euler(glam::EulerRot::YXZ, 0.45, -0.78, 0.0);
        app.spawn_light_actor(
            "DirectionalLight_Moon",
            Vec3::new(0.0, 12.0, 0.0),
            moon_rot,
            LightComponent {
                color: [0.58, 0.68, 0.92],
                intensity: 0.75,
                ..LightComponent::directional()
            },
        );
        app.spawn_light_actor(
            "SkyLight_Night",
            Vec3::new(0.0, 14.0, 0.0),
            Quat::IDENTITY,
            LightComponent::sky_light([0.16, 0.22, 0.36], 0.42),
        );
        let spot_rot = Quat::from_euler(glam::EulerRot::YXZ, 0.15, -1.05, 0.0);
        app.spawn_light_actor(
            "SpotLight_Mansion",
            Vec3::new(0.8, 4.6, 2.2),
            spot_rot,
            LightComponent::spot([0.92, 0.95, 1.0], 7.5, 18.0, 22.0, 44.0),
        );
        app.spawn_light_actor(
            "PointLight_Lantern",
            Vec3::new(-3.1, 1.45, -1.2),
            Quat::IDENTITY,
            LightComponent::point([1.0, 0.68, 0.32], 3.2, 9.0),
        );

        // Apply Survival Horror Engine Settings preset (Tank + Fixed Camera)
        app.engine_settings = engine_core::settings::EngineSettings::survival_horror_preset();
        app.apply_engine_settings_live();

        // Frame the Mansion Hallway & Remy cleanly on open
        app.camera.position = Vec3::new(3.8, 3.1, 6.2);
        app.camera.target = Vec3::new(0.0, 1.2, 0.5);
        app.camera.fov_degrees = 48.0;
    }
}
