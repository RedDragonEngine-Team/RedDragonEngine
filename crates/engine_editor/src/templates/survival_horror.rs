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
        &[
            "SurvivalHorror/Maps",
            "SurvivalHorror/Blueprints",
            "SurvivalHorror/Characters",
            "SurvivalHorror/Animations",
            "SurvivalHorror/Mansion/Meshes",
            "SurvivalHorror/Mansion/Materials",
            "SurvivalHorror/PreRendered",
            "SurvivalHorror/Audio",
            "SurvivalHorror/UI",
        ]
    }

    fn required_plugins(&self) -> &'static [&'static str] {
        &["official.prerendered_bg", "genre.survival_horror"]
    }

    fn build(&self, app: &mut EditorApp) {
        app.ctx.world.write().level_name = format!("{}_Horror", app.project_name);
        #[cfg(feature = "plugin_prerendered_bg")]
        {
            app.prerendered_bg.enabled = false;
        }
        app.re_fixed_camera_mode = true;
        app.player_ctrl.scheme = ControlScheme::TankSurvivalHorror;

        // Main non-blocking HUD active by default; Inventory opens on Tab in PIE!
        let mut hud = UiTree::new();
        hud.create_default_hud();
        app.ui_widgets.insert("WBP_MainHUD".into(), hud);
        app.widget_graphs.insert(
            "WBP_MainHUD".into(),
            EditorApp::make_default_widget_graph("WBP_MainHUD"),
        );

        // Resident Evil Zero–style Main Menu exposed as BOTH:
        // - Full WYSIWYG Widget Blueprint (`WBP_MainMenu` + full EventGraph, 10 Functions & 2 Macros)
        // - Standalone Blueprint Controller (`BP_MainMenuController` in `Blueprints` folder!)
        #[cfg(feature = "plugin_survival_horror")]
        {
            let menu_bp = crate::app::horror_main_menu::build_horror_main_menu_widget_blueprint(
                &app.project_name,
            );
            let menu_graph = crate::app::horror_main_menu::make_horror_main_menu_widget_graph();
            app.ui_widgets.insert("WBP_MainMenu".into(), menu_bp);
            app.widget_graphs
                .insert("WBP_MainMenu".into(), menu_graph.clone());
            {
                let mut ctrl_menu = menu_graph;
                ctrl_menu.name = "BP_MainMenuController".into();
                app.blueprints.write().insert(ctrl_menu);
            }

            // Survival horror inventory exposed through both paths:
            // - UMG Widget Blueprint (`WBP_Inventory` + full EventGraph & Functions)
            // - Standalone Blueprint Controller (`BP_REmakeInventoryController` in `Blueprints` folder!)
            let inv_bp = crate::app::remake_inventory_ui::build_remake_inventory_widget_blueprint();
            let inv_graph = crate::app::remake_inventory_ui::make_remake_inventory_widget_graph();
            app.ui_widgets.insert("WBP_Inventory".into(), inv_bp);
            app.widget_graphs
                .insert("WBP_Inventory".into(), inv_graph.clone());
            {
                let mut ctrl_bp = inv_graph;
                ctrl_bp.name = "BP_REmakeInventoryController".into();
                app.blueprints.write().insert(ctrl_bp);
                app.blueprints
                    .write()
                    .insert(crate::app::horror_main_menu::make_bp_main_menu_actor());
            }
            app.remake_inventory =
                plugin_survival_horror::RemakeInventory::default_mansion_loadout();
            // Leave slots 5..8 free in the Mansion Hallway template so the player explores to pick up Sword Key, Herbs & Ink Ribbon!
            app.remake_inventory.slots[5] = None;
            app.remake_inventory.slots[7] = None;
            app.remake_inventory.equipped_weapon_slot = Some(0);
        }
        app.horror_pistol_equipped = true;
        app.active_widget_name = "WBP_MainHUD".into();

        // Apply Survival Horror Engine Settings preset first (Tank + Fixed Camera),
        // then assemble the full Photorealistic Victorian Gothic Horror Mansion (PBR textures, custom 3D meshes, lighting & fog)
        app.engine_settings = engine_core::settings::EngineSettings::survival_horror_preset();
        app.apply_engine_settings_live();
        super::victorian_mansion::build_victorian_horror_mansion(app);

        // Player Character rig (hidden in Editor; spawns at UE5 `PlayerStart` on Play-In-Editor!)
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
            Vec3::new(0.0, 0.0, 2.0),
        );
        if let Some(ent) = app.ctx.world.write().get_mut(hero) {
            ent.class_name = "BP_HorrorSurvivor".into();
        }
        app.player_ctrl.position = Vec3::new(0.0, 0.0, 2.0);
        if let Some(r) = app.renderer.as_mut() {
            EditorApp::load_remy_gpu_textures(&app.ctx, r);
        }
        app.configure_survival_horror_anim_mode();
        app.set_player_visible_in_world(false);

        // Place UE5 PlayerStart where Remy will spawn on Play (PIE)
        let ps_id = app.spawn_player_start(Vec3::new(0.0, 0.0, 2.0), Quat::IDENTITY);
        app.selected_entity = Some(ps_id);

        // Register & spawn 2 reusable `BP_ZombieEnemy` Blueprint units + BT + all Survival Horror Blueprint Actors!
        app.bt_editor.install_zombie_behavior_tree();
        app.install_zombie_enemy_blueprint();
        app.install_survival_horror_full_blueprints();
        app.engine_settings.default_game_mode = "BP_HorrorGameMode".into();
        let _ = app.spawn_zombie_enemy_at(Vec3::new(-1.1, 0.0, -3.6));
        let _ = app.spawn_zombie_enemy_at(Vec3::new(1.4, 0.0, -4.8));

        // Frame the Victorian Mansion Hallway cleanly on open
        app.camera.position = Vec3::new(3.6, 2.75, 5.6);
        app.camera.target = Vec3::new(-0.3, 1.35, -1.0);
        app.camera.fov_degrees = 46.0;
    }
}

/// Builds and loads the **Victorian Library** level
/// powered by `PreRenderedBgPlugin` with 3 fixed-camera angles, automatic zone switching,
/// real-time Vulkan dynamic Shadow-Catcher floor, flickering lantern/fireplace lights, and Zombie encounters!
#[allow(dead_code)]
pub fn load_victorian_library_prerendered_level(app: &mut EditorApp) {
    // Clear existing world entities & zombies cleanly
    app.ctx.world.write().entities.clear();
    app.zombie_enemies.clear();
    app.selected_entity = None;
    app.ctx.world.write().level_name = "VictorianLibrary_PreRendered".into();
    app.current_project.template = "SurvivalHorror".into();
    app.re_fixed_camera_mode = true;
    app.player_ctrl.scheme = ControlScheme::TankSurvivalHorror;

    // Install Survival Horror HUD + REmake Inventory if not already present
    if !app.ui_widgets.contains_key("WBP_MainHUD") {
        let mut hud = UiTree::new();
        hud.create_default_hud();
        app.ui_widgets.insert("WBP_MainHUD".into(), hud);
        app.widget_graphs.insert(
            "WBP_MainHUD".into(),
            EditorApp::make_default_widget_graph("WBP_MainHUD"),
        );
    }
    #[cfg(feature = "plugin_survival_horror")]
    {
        if !app.ui_widgets.contains_key("WBP_Inventory") {
            let inv_bp = crate::app::remake_inventory_ui::build_remake_inventory_widget_blueprint();
            let inv_graph = crate::app::remake_inventory_ui::make_remake_inventory_widget_graph();
            app.ui_widgets.insert("WBP_Inventory".into(), inv_bp);
            app.widget_graphs.insert("WBP_Inventory".into(), inv_graph);
        }
        app.remake_inventory = plugin_survival_horror::RemakeInventory::default_mansion_loadout();
    }
    app.active_widget_name = "WBP_MainHUD".into();

    // Activate 3-camera Victorian Library Pre-Rendered Backgrounds preset!
    #[cfg(feature = "plugin_prerendered_bg")]
    {
        app.prerendered_bg = plugin_prerendered_bg::PreRenderedBgPlugin::victorian_library_preset();
    }
    #[cfg(feature = "plugin_prerendered_bg")]
    let workspace_root = crate::packager::resolve_workspace_root();

    // Register invisible real-time Vulkan Shadow-Catcher material (`base_color.a < 0.05`)
    {
        let mut mat = engine_core::material::Material::preset(
            "shadow_catcher",
            engine_core::material::PhysicalSurfaceType::Rock,
        );
        mat.base_color = [0.0, 0.0, 0.0, 0.03];
        mat.opacity = 0.03;
        mat.blend_mode = engine_core::material::MaterialBlendMode::Translucent;
        mat.roughness = 1.0;
        mat.metallic = 0.0;
        app.ctx.materials.write().insert(mat);
    }

    // Spawn invisible Shadow-Catcher Floor covering all 3 Victorian Library zones (receives real-time 3D shadows onto the 2D plate!)
    let floor = app.ctx.world.write().spawn(
        Entity::new("Victorian_ShadowCatcher_Floor")
            .with_class("StaticMeshActor")
            .with_transform(Transform {
                position: Vec3::new(0.0, 0.0, -2.0),
                rotation: Quat::IDENTITY,
                scale: Vec3::new(2.2, 1.0, 2.8),
            })
            .with_mesh("plane", "shadow_catcher")
            .with_tag("ShadowCatcher"),
    );
    app.physics.add_body(
        floor,
        Vec3::new(0.0, -0.5, -2.0),
        Quat::IDENTITY,
        &RigidBodyDesc {
            kind: BodyKind::Static,
            shape: ColliderShapeDesc::Box {
                half_extents: [12.0, 0.5, 16.0],
            },
            ..Default::default()
        },
    );

    // Spawn invisible 3D room collision boundaries matching the Victorian Library walls/bookcases
    let bounds = [
        (
            "Library_Bound_Left",
            Vec3::new(-4.8, 2.0, -2.0),
            [0.4, 3.0, 10.0],
        ),
        (
            "Library_Bound_Right",
            Vec3::new(4.8, 2.0, -2.0),
            [0.4, 3.0, 10.0],
        ),
        (
            "Library_Bound_Front",
            Vec3::new(0.0, 2.0, 6.4),
            [5.2, 3.0, 0.4],
        ),
        (
            "Library_Bound_Back",
            Vec3::new(0.0, 2.0, -10.2),
            [5.2, 3.0, 0.4],
        ),
    ];
    for (name, pos, he) in bounds {
        let id = app.ctx.world.write().spawn(
            Entity::new(name)
                .with_class("TriggerVolume")
                .with_transform(Transform::from_xyz(pos.x, pos.y, pos.z))
                .with_tag("InvisibleWall"),
        );
        app.physics.add_body(
            id,
            pos,
            Quat::IDENTITY,
            &RigidBodyDesc {
                kind: BodyKind::Static,
                shape: ColliderShapeDesc::Box { half_extents: he },
                ..Default::default()
            },
        );
    }

    // Load & Spawn Remy + PlayerStart in Zone 1 (Entrance & Oil Lantern)
    let (parts, rscale, skel, clips, sm) = EditorApp::load_remy_or_fallback_rig(&app.ctx);
    app.player_rig_parts = parts;
    app.player_rig_scale = rscale;
    app.set_mannequin_skeleton(skel);
    app.mannequin_clips = clips;
    app.mannequin_sm = sm;
    let spawn_pos = Vec3::new(-0.3, 0.0, 3.1);
    let hero = EditorApp::spawn_player_character_into_world(
        &app.ctx,
        &app.player_rig_parts,
        app.player_rig_scale,
        spawn_pos,
    );
    if let Some(ent) = app.ctx.world.write().get_mut(hero) {
        ent.class_name = "BP_HorrorSurvivor".into();
    }
    app.player_ctrl.position = spawn_pos;
    if let Some(r) = app.renderer.as_mut() {
        EditorApp::load_remy_gpu_textures(&app.ctx, r);
        r.prerendered_mode = true;
        r.settings.vignette = 0.36;
        r.settings.saturation = 0.88;
        r.settings.bloom_intensity = 0.22;
        r.settings.gi_intensity = 0.42;
        #[cfg(feature = "plugin_prerendered_bg")]
        if let Some(z) = app.prerendered_bg.active_zone() {
            let plate = workspace_root.join(&z.background_plate_path);
            let depth = z.depth_mask_path.as_ref().map(|d| workspace_root.join(d));
            let _ = r.load_prerendered_plate(&plate, depth.as_deref());
        }
    }
    app.configure_survival_horror_anim_mode();
    app.install_horror_survivor_character_blueprint();
    app.set_player_visible_in_world(true);

    let ps_id = app.spawn_player_start(spawn_pos, Quat::from_rotation_y(std::f32::consts::PI));
    app.selected_entity = Some(ps_id);

    // Spawn 2 Zombie Enemies in Zone 2 (Fireplace) & Zone 3 (Gothic Window Corridor) + Reusable Blueprint Actors!
    app.bt_editor.install_zombie_behavior_tree();
    app.install_zombie_enemy_blueprint();
    app.install_survival_horror_blueprint_actors();
    let _ = app.spawn_zombie_enemy_at(Vec3::new(0.9, 0.0, -2.2));
    let _ = app.spawn_zombie_enemy_at(Vec3::new(-0.6, 0.0, -7.2));

    // Spawn reusable Blueprint Actor instances in the Outliner for full UE5-style scene customization!
    {
        let mut w = app.ctx.world.write();
        w.spawn(
            Entity::new("BP_PreRenderedLevelManager")
                .with_class("BP_PreRenderedLevelManager")
                .with_transform(Transform::from_xyz(0.0, 2.8, 0.0))
                .with_tag("PreRenderedManager"),
        );
        #[cfg(feature = "plugin_prerendered_bg")]
        for (i, z) in app.prerendered_bg.zones.iter().enumerate() {
            let center = (z.trigger_min + z.trigger_max) * 0.5;
            w.spawn(
                Entity::new(format!("BP_PreRenderedCameraZone_{:02}_{}", i + 1, z.id))
                    .with_class("BP_PreRenderedCameraZone")
                    .with_transform(Transform::from_xyz(center.x, 1.5, center.z))
                    .with_tag("CameraZone"),
            );
        }
        w.spawn(
            Entity::new("BP_FlickeringLantern_01")
                .with_class("BP_FlickeringLantern")
                .with_transform(Transform::from_xyz(2.2, 1.35, 2.2))
                .with_tag("Lantern"),
        );
    }

    // Dynamic Shadow-Casting Lights matching the Victorian Library plates (Oil Lantern, Fireplace, Moonlight)
    let moon_rot = Quat::from_euler(glam::EulerRot::YXZ, 0.55, -0.72, 0.0);
    app.spawn_light_actor(
        "DirectionalLight_VictorianMoon",
        Vec3::new(0.0, 12.0, 0.0),
        moon_rot,
        LightComponent {
            color: [0.76, 0.80, 0.94],
            intensity: 1.05,
            ..LightComponent::directional()
        },
    );
    app.spawn_light_actor(
        "SkyLight_VictorianAmbient",
        Vec3::new(0.0, 14.0, 0.0),
        Quat::IDENTITY,
        LightComponent::sky_light([0.28, 0.24, 0.22], 0.55),
    );
    app.spawn_light_actor(
        "PointLight_Lantern",
        Vec3::new(2.2, 1.35, 2.2),
        Quat::IDENTITY,
        LightComponent::point([1.0, 0.76, 0.42], 4.8, 9.5),
    );
    app.spawn_light_actor(
        "PointLight_Fireplace",
        Vec3::new(3.6, 0.95, -2.0),
        Quat::IDENTITY,
        LightComponent::point([1.0, 0.52, 0.22], 5.5, 10.0),
    );
    app.spawn_light_actor(
        "PointLight_GothicMoon",
        Vec3::new(-3.2, 3.2, -7.2),
        Quat::IDENTITY,
        LightComponent::point([0.62, 0.76, 1.0], 5.2, 13.0),
    );

    // Apply Survival Horror Engine Settings (Tank + Fixed Camera) & Frame Camera 01
    app.engine_settings = engine_core::settings::EngineSettings::survival_horror_preset();
    app.apply_engine_settings_live();
    #[cfg(feature = "plugin_prerendered_bg")]
    if let Some(z) = app.prerendered_bg.active_zone() {
        app.camera.position = z.camera_pos;
        app.camera.target = z.camera_target;
        app.camera.fov_degrees = z.fov_degrees;
    }
    app.invalidate_collision_cache();
    app.show_toast(
        "🏛 Biblioteca Vittoriana caricata (3 Inquadrature Pre-Renderizzate GC + Ombre Dinamiche)",
    );
}
