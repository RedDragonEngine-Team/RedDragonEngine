//! Photorealistic Victorian Gothic Horror Mansion Scene Assembler (	emplates/victorian_mansion.rs).

use super::victorian_meshes::*;
use super::victorian_textures::ensure_victorian_textures;
use crate::EditorApp;
use engine_core::material::{Material, PhysicalSurfaceType};
use engine_core::world::{Entity, LightComponent, Transform};
use engine_physics::{BodyKind, ColliderShapeDesc, RigidBodyDesc};
use glam::{Quat, Vec3};

// 3. COMPLETE VICTORIAN GOTHIC HORROR MANSION SCENE ASSEMBLER
// ============================================================================

pub fn build_victorian_horror_mansion(app: &mut EditorApp) {
    // A. Generate & upload high-resolution PBR textures (Albedo + Normal + Metallic/Roughness)
    let workspace_root = crate::packager::resolve_workspace_root();
    let tex_dir = workspace_root
        .join("assets")
        .join("textures")
        .join("victorian");
    let pbr_sets = ensure_victorian_textures(&tex_dir);

    {
        let mut mats = app.ctx.materials.write();
        for (key, set) in &pbr_sets {
            let surf = match *key {
                "vic_stone" => PhysicalSurfaceType::Rock,
                "vic_portrait" => PhysicalSurfaceType::Paper,
                _ => PhysicalSurfaceType::Wood,
            };
            let mut m = Material::preset(*key, surf);
            m.base_color = [1.0, 1.0, 1.0, 1.0];
            m.roughness = match *key {
                "vic_parquet" => 0.48,
                "vic_wainscoting" => 0.44,
                "vic_carpet" => 0.88,
                "vic_stone" => 0.82,
                _ => 0.72,
            };
            m.metallic = 0.0;
            m.albedo_texture = Some(set.albedo.to_string_lossy().to_string());
            m.normal_texture = Some(set.normal.to_string_lossy().to_string());
            m.metallic_roughness_texture = Some(set.mr.to_string_lossy().to_string());
            mats.insert(m);
        }

        // Emissive candle flame material
        let mut flame = Material::preset("vic_candle_flame", PhysicalSurfaceType::Custom);
        flame.base_color = [1.0, 0.82, 0.35, 1.0];
        flame.emissive = [1.0, 0.65, 0.18];
        flame.emissive_strength = 6.5;
        flame.roughness = 0.2;
        mats.insert(flame);

        // Glowing fireplace embers
        let mut embers = Material::preset("vic_embers", PhysicalSurfaceType::Rock);
        embers.base_color = [0.22, 0.05, 0.03, 1.0];
        embers.emissive = [1.0, 0.28, 0.04];
        embers.emissive_strength = 4.2;
        embers.roughness = 0.9;
        mats.insert(embers);

        // Eerie moonlit frosted window glass
        let mut moon_glass = Material::preset("vic_moon_glass", PhysicalSurfaceType::Glass);
        moon_glass.base_color = [0.16, 0.24, 0.42, 1.0];
        moon_glass.emissive = [0.22, 0.36, 0.68];
        moon_glass.emissive_strength = 2.4;
        moon_glass.roughness = 0.18;
        mats.insert(moon_glass);

        // Ornate antique brass & dark mahogany & green herb & dark iron
        let mut brass = Material::preset("mansion_gold", PhysicalSurfaceType::Metal);
        brass.base_color = [0.92, 0.74, 0.26, 1.0];
        brass.metallic = 0.92;
        brass.roughness = 0.26;
        mats.insert(brass);

        let mut herb = Material::preset("herb_green", PhysicalSurfaceType::Dirt);
        herb.base_color = [0.14, 0.72, 0.24, 1.0];
        herb.roughness = 0.62;
        mats.insert(herb);

        let mut blood = Material::preset("vic_blood_pool", PhysicalSurfaceType::Fluid);
        blood.base_color = [0.24, 0.02, 0.025, 1.0];
        blood.roughness = 0.12;
        blood.metallic = 0.05;
        mats.insert(blood);

        let mut dark_oak = Material::preset("vic_dark_oak", PhysicalSurfaceType::Wood);
        dark_oak.base_color = [0.24, 0.14, 0.09, 1.0];
        dark_oak.roughness = 0.56;
        mats.insert(dark_oak);

        let mut wrought_iron = Material::preset("vic_wrought_iron", PhysicalSurfaceType::Iron);
        wrought_iron.base_color = [0.16, 0.16, 0.18, 1.0];
        wrought_iron.metallic = 0.88;
        wrought_iron.roughness = 0.44;
        mats.insert(wrought_iron);
    }

    // Upload all Victorian PBR texture maps (Albedo + Normal + Metallic/Roughness) to Vulkan GPU!
    if let Some(r) = app.renderer.as_mut() {
        for (key, set) in &pbr_sets {
            let _ = r.load_material_pbr_maps(
                key,
                Some(&set.albedo),
                Some(&set.normal),
                Some(&set.mr),
                None,
            );
        }
    }

    // B. Register all custom procedural Victorian Gothic 3D meshes
    {
        let mut reg = app.ctx.asset_registry.write();
        let custom_meshes = [
            ("vic_fluted_column", build_fluted_column_mesh()),
            ("vic_gothic_arch", build_gothic_arch_mesh()),
            ("vic_chandelier", build_chandelier_mesh()),
            ("vic_fireplace", build_fireplace_mesh()),
            ("vic_grandfather_clock", build_grandfather_clock_mesh()),
            ("vic_bookshelf_filled", build_packed_bookshelf_mesh()),
            ("vic_wall_sconce", build_wall_sconce_mesh()),
            ("vic_window_gothic", build_gothic_window_mesh()),
            ("vic_typewriter", build_antique_typewriter_mesh()),
            ("vic_ornate_door", build_ornate_door_mesh()),
        ];
        for (name, m) in custom_meshes {
            reg.register_mesh(name, m, false);
        }
    }

    // C. Floor (Dark Victorian Parquet) + Physics Ground
    let floor = app.ctx.world.write().spawn(
        Entity::new("Mansion_Parquet_Floor")
            .with_class("StaticMeshActor")
            .with_transform(Transform {
                position: Vec3::new(0.0, 0.0, 0.0),
                rotation: Quat::IDENTITY,
                scale: Vec3::new(0.56, 1.0, 0.72),
            })
            .with_mesh("plane", "vic_parquet"),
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

    // D. Enclosed Victorian Hallway Architecture (Lower Carved Wainscoting + Upper Damask Wallpaper + Ceiling)
    let wall_blocks: [(&str, Vec3, Vec3, &str, bool); 14] = [
        // Lower carved mahogany wainscoting (0..1.45m)
        (
            "Wainscot_Left",
            Vec3::new(-5.05, 0.72, 0.0),
            Vec3::new(0.32, 1.45, 14.0),
            "vic_wainscoting",
            true,
        ),
        (
            "Wainscot_Right",
            Vec3::new(5.05, 0.72, 0.0),
            Vec3::new(0.32, 1.45, 14.0),
            "vic_wainscoting",
            true,
        ),
        (
            "Wainscot_Back",
            Vec3::new(0.0, 0.72, -6.8),
            Vec3::new(10.5, 1.45, 0.32),
            "vic_wainscoting",
            true,
        ),
        (
            "Wainscot_Front",
            Vec3::new(0.0, 0.72, 6.8),
            Vec3::new(10.5, 1.45, 0.32),
            "vic_wainscoting",
            true,
        ),
        // Upper decaying crimson damask wallpaper (1.45..5.1m)
        (
            "Wallpaper_Left",
            Vec3::new(-5.15, 3.28, 0.0),
            Vec3::new(0.32, 3.65, 14.0),
            "vic_wallpaper",
            true,
        ),
        (
            "Wallpaper_Right",
            Vec3::new(5.15, 3.28, 0.0),
            Vec3::new(0.32, 3.65, 14.0),
            "vic_wallpaper",
            true,
        ),
        (
            "Wallpaper_Back",
            Vec3::new(0.0, 3.28, -6.88),
            Vec3::new(10.6, 3.65, 0.32),
            "vic_wallpaper",
            true,
        ),
        (
            "Wallpaper_Front",
            Vec3::new(0.0, 3.28, 6.88),
            Vec3::new(10.6, 3.65, 0.32),
            "vic_wallpaper",
            true,
        ),
        // Dark mahogany chair-rail & crown molding strips
        (
            "ChairRail_Left",
            Vec3::new(-4.92, 1.46, 0.0),
            Vec3::new(0.14, 0.10, 13.8),
            "vic_dark_oak",
            false,
        ),
        (
            "ChairRail_Right",
            Vec3::new(4.92, 1.46, 0.0),
            Vec3::new(0.14, 0.10, 13.8),
            "vic_dark_oak",
            false,
        ),
        (
            "CrownMold_Left",
            Vec3::new(-4.88, 4.92, 0.0),
            Vec3::new(0.24, 0.22, 13.8),
            "vic_dark_oak",
            false,
        ),
        (
            "CrownMold_Right",
            Vec3::new(4.88, 4.92, 0.0),
            Vec3::new(0.24, 0.22, 13.8),
            "vic_dark_oak",
            false,
        ),
        // Coffered dark wood ceiling
        (
            "Mansion_Ceiling",
            Vec3::new(0.0, 5.12, 0.0),
            Vec3::new(10.8, 0.24, 14.2),
            "vic_dark_oak",
            false,
        ),
        // Blood-stained ornate Persian carpet runner
        (
            "Mansion_Carpet_Runner",
            Vec3::new(0.0, 0.015, 0.0),
            Vec3::new(2.45, 0.02, 12.6),
            "vic_carpet",
            false,
        ),
    ];

    for (name, pos, scale, mat, add_col) in wall_blocks {
        let mut ent = Entity::new(name)
            .with_class("StaticMeshActor")
            .with_transform(Transform {
                position: pos,
                rotation: Quat::IDENTITY,
                scale,
            })
            .with_mesh("cube", mat);
        if !add_col {
            ent = ent.with_tag("NoCollision");
        }
        let eid = app.ctx.world.write().spawn(ent);
        if add_col {
            app.physics.add_body(
                eid,
                pos,
                Quat::IDENTITY,
                &RigidBodyDesc {
                    kind: BodyKind::Static,
                    shape: ColliderShapeDesc::Box {
                        half_extents: [scale.x * 0.5, scale.y * 0.5, scale.z * 0.5],
                    },
                    ..Default::default()
                },
            );
        }
    }

    // E. Fluted Corinthian Columns & Pointed Gothic Vault Arches
    let col_z = [3.6, 0.0, -3.6];
    for (idx, z) in col_z.iter().enumerate() {
        for (side, x) in [("L", -4.45), ("R", 4.45)] {
            let cid = app.ctx.world.write().spawn(
                Entity::new(format!("Gothic_Column_{}_{}", side, idx + 1))
                    .with_class("StaticMeshActor")
                    .with_transform(Transform::from_xyz(x, 0.0, *z))
                    .with_mesh("vic_fluted_column", "vic_stone"),
            );
            app.physics.add_body(
                cid,
                Vec3::new(x, 2.5, *z),
                Quat::IDENTITY,
                &RigidBodyDesc {
                    kind: BodyKind::Static,
                    shape: ColliderShapeDesc::Box {
                        half_extents: [0.42, 2.5, 0.42],
                    },
                    ..Default::default()
                },
            );
        }
        app.ctx.world.write().spawn(
            Entity::new(format!("Gothic_Arch_{}", idx + 1))
                .with_class("StaticMeshActor")
                .with_transform(Transform::from_xyz(0.0, 0.0, *z))
                .with_mesh("vic_gothic_arch", "vic_stone")
                .with_tag("NoCollision"),
        );
    }

    // F. Hanging Wrought-Iron Chandeliers (2) + Emissive Candle Flames
    for (idx, cz) in [1.8_f32, -2.2_f32].iter().enumerate() {
        app.ctx.world.write().spawn(
            Entity::new(format!("Gothic_Chandelier_{}", idx + 1))
                .with_class("StaticMeshActor")
                .with_transform(Transform::from_xyz(0.0, 3.65, *cz))
                .with_mesh("vic_chandelier", "vic_wrought_iron")
                .with_tag("NoCollision"),
        );
        // Glowing emissive flame tips around chandelier
        for k in 0..6 {
            let a = (k as f32 / 6.0) * std::f32::consts::TAU;
            app.ctx.world.write().spawn(
                Entity::new(format!("Chandelier_Flame_{}_{}", idx + 1, k))
                    .with_class("StaticMeshActor")
                    .with_transform(Transform {
                        position: Vec3::new(a.cos() * 0.72, 3.84, *cz + a.sin() * 0.72),
                        rotation: Quat::IDENTITY,
                        scale: Vec3::new(0.045, 0.09, 0.045),
                    })
                    .with_mesh("sphere", "vic_candle_flame")
                    .with_tag("NoCollision"),
            );
        }
    }

    // G. Grand Carved Stone Victorian Fireplace (Left Wall) + Glowing Embers + Niagara Embers
    let fp_id = app.ctx.world.write().spawn(
        Entity::new("Victorian_Fireplace")
            .with_class("StaticMeshActor")
            .with_transform(Transform {
                position: Vec3::new(-4.58, 0.0, 1.8),
                rotation: Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
                scale: Vec3::ONE,
            })
            .with_mesh("vic_fireplace", "vic_stone"),
    );
    app.physics.add_body(
        fp_id,
        Vec3::new(-4.58, 1.2, 1.8),
        Quat::IDENTITY,
        &RigidBodyDesc {
            kind: BodyKind::Static,
            shape: ColliderShapeDesc::Box {
                half_extents: [0.48, 1.2, 1.35],
            },
            ..Default::default()
        },
    );
    app.ctx.world.write().spawn(
        Entity::new("Fireplace_Embers_Glow")
            .with_class("StaticMeshActor")
            .with_transform(Transform {
                position: Vec3::new(-4.52, 0.24, 1.8),
                rotation: Quat::IDENTITY,
                scale: Vec3::new(0.28, 0.14, 0.72),
            })
            .with_mesh("cube", "vic_embers")
            .with_tag("NoCollision"),
    );

    // H. Antique Grandfather Clock (Left-Back Corner)
    let clk_id = app.ctx.world.write().spawn(
        Entity::new("Victorian_Grandfather_Clock")
            .with_class("StaticMeshActor")
            .with_transform(Transform {
                position: Vec3::new(-3.85, 0.0, -5.85),
                rotation: Quat::from_rotation_y(0.32),
                scale: Vec3::ONE,
            })
            .with_mesh("vic_grandfather_clock", "vic_dark_oak"),
    );
    app.physics.add_body(
        clk_id,
        Vec3::new(-3.85, 1.2, -5.85),
        Quat::IDENTITY,
        &RigidBodyDesc {
            kind: BodyKind::Static,
            shape: ColliderShapeDesc::Box {
                half_extents: [0.38, 1.2, 0.28],
            },
            ..Default::default()
        },
    );

    // I. Packed Victorian Mahogany Bookshelf (Right Wall)
    let bs_id = app.ctx.world.write().spawn(
        Entity::new("Victorian_Bookshelf")
            .with_class("StaticMeshActor")
            .with_transform(Transform {
                position: Vec3::new(4.62, 0.0, -1.8),
                rotation: Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2),
                scale: Vec3::ONE,
            })
            .with_mesh("vic_bookshelf_filled", "vic_dark_oak"),
    );
    app.physics.add_body(
        bs_id,
        Vec3::new(4.62, 1.5, -1.8),
        Quat::IDENTITY,
        &RigidBodyDesc {
            kind: BodyKind::Static,
            shape: ColliderShapeDesc::Box {
                half_extents: [0.34, 1.5, 1.0],
            },
            ..Default::default()
        },
    );

    // J. Tall Moonlit Gothic Windows (Right Wall) casting eerie blue light
    for (idx, wz) in [1.8_f32, -5.1_f32].iter().enumerate() {
        app.ctx.world.write().spawn(
            Entity::new(format!("Gothic_Window_Frame_{}", idx + 1))
                .with_class("StaticMeshActor")
                .with_transform(Transform {
                    position: Vec3::new(4.94, 2.75, *wz),
                    rotation: Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2),
                    scale: Vec3::ONE,
                })
                .with_mesh("vic_window_gothic", "vic_dark_oak")
                .with_tag("NoCollision"),
        );
        app.ctx.world.write().spawn(
            Entity::new(format!("Gothic_Window_Glass_{}", idx + 1))
                .with_class("StaticMeshActor")
                .with_transform(Transform {
                    position: Vec3::new(4.99, 2.75, *wz),
                    rotation: Quat::IDENTITY,
                    scale: Vec3::new(0.03, 2.75, 1.48),
                })
                .with_mesh("cube", "vic_moon_glass")
                .with_tag("NoCollision"),
        );
    }

    // K. Haunted Victorian Oil Portraits on the Walls + Creepy Bloodstains on Parquet
    for (idx, (pos, yaw)) in [
        (Vec3::new(-4.94, 2.65, -1.8), std::f32::consts::FRAC_PI_2),
        (Vec3::new(-4.94, 2.65, -5.1), std::f32::consts::FRAC_PI_2),
        (Vec3::new(4.94, 2.65, 5.1), -std::f32::consts::FRAC_PI_2),
    ]
    .iter()
    .enumerate()
    {
        app.ctx.world.write().spawn(
            Entity::new(format!("Haunted_Portrait_{}", idx + 1))
                .with_class("StaticMeshActor")
                .with_transform(Transform {
                    position: *pos,
                    rotation: Quat::from_rotation_y(*yaw),
                    scale: Vec3::new(1.15, 1.48, 0.05),
                })
                .with_mesh("cube", "vic_portrait")
                .with_tag("NoCollision"),
        );
    }

    // Dried blood pools / drag marks on floor near zombie patrol zone
    for (idx, (bx, bz, sx, sz)) in [
        (0.65, -3.2, 0.95, 0.65),
        (-0.45, -4.6, 1.25, 0.72),
        (2.4, -4.9, 0.68, 0.55),
    ]
    .iter()
    .enumerate()
    {
        app.ctx.world.write().spawn(
            Entity::new(format!("Blood_Stain_{}", idx + 1))
                .with_class("StaticMeshActor")
                .with_transform(Transform {
                    position: Vec3::new(*bx, 0.022, *bz),
                    rotation: Quat::from_rotation_y(idx as f32 * 0.9),
                    scale: Vec3::new(*sx, 0.01, *sz),
                })
                .with_mesh("cube", "vic_blood_pool")
                .with_tag("NoCollision"),
        );
    }

    // L. Wall Sconces (4) with Emissive Flames
    let sconce_specs = [
        (
            "Sconce_L1",
            Vec3::new(-4.95, 2.45, 5.1),
            std::f32::consts::FRAC_PI_2,
            Vec3::new(-4.75, 2.69, 5.1),
        ),
        (
            "Sconce_L2",
            Vec3::new(-4.95, 2.45, -1.8),
            std::f32::consts::FRAC_PI_2,
            Vec3::new(-4.75, 2.69, -1.8),
        ),
        (
            "Sconce_R1",
            Vec3::new(4.95, 2.45, 3.6),
            -std::f32::consts::FRAC_PI_2,
            Vec3::new(4.75, 2.69, 3.6),
        ),
        (
            "Sconce_R2",
            Vec3::new(4.95, 2.45, -3.6),
            -std::f32::consts::FRAC_PI_2,
            Vec3::new(4.75, 2.69, -3.6),
        ),
    ];
    for (name, pos, yaw, fpos) in sconce_specs {
        app.ctx.world.write().spawn(
            Entity::new(name)
                .with_class("StaticMeshActor")
                .with_transform(Transform {
                    position: pos,
                    rotation: Quat::from_rotation_y(yaw),
                    scale: Vec3::ONE,
                })
                .with_mesh("vic_wall_sconce", "mansion_gold")
                .with_tag("NoCollision"),
        );
        app.ctx.world.write().spawn(
            Entity::new(format!("{}_Flame", name))
                .with_class("StaticMeshActor")
                .with_transform(Transform {
                    position: fpos,
                    rotation: Quat::IDENTITY,
                    scale: Vec3::new(0.04, 0.08, 0.04),
                })
                .with_mesh("sphere", "vic_candle_flame")
                .with_tag("NoCollision"),
        );
    }

    // M. Furniture (Save Table, Key Pedestal, Supply Crate) with Physics Colliders
    for (name, pos, scale, mat) in [
        (
            "Hallway_Table",
            Vec3::new(-3.4, 0.45, -1.2),
            Vec3::new(1.1, 0.9, 1.8),
            "vic_dark_oak",
        ),
        (
            "Key_Pedestal",
            Vec3::new(3.6, 0.55, -5.2),
            Vec3::new(0.68, 1.1, 0.68),
            "vic_stone",
        ),
        (
            "Supply_Crate",
            Vec3::new(-3.8, 0.4, 3.8),
            Vec3::new(0.82, 0.8, 0.82),
            "vic_dark_oak",
        ),
    ] {
        let eid = app.ctx.world.write().spawn(
            Entity::new(name)
                .with_class("StaticMeshActor")
                .with_transform(Transform {
                    position: pos,
                    rotation: Quat::IDENTITY,
                    scale,
                })
                .with_mesh("cube", mat),
        );
        app.physics.add_body(
            eid,
            pos,
            Quat::IDENTITY,
            &RigidBodyDesc {
                kind: BodyKind::Static,
                shape: ColliderShapeDesc::Box {
                    half_extents: [scale.x * 0.5, scale.y * 0.5, scale.z * 0.5],
                },
                ..Default::default()
            },
        );
    }

    // N. Interactive Survival Horror Entities (Ornate Double Door, Antique Typewriter, Sword Key, Herbs, Ammo, Ink Ribbon, Diary)
    let door_id = app.ctx.world.write().spawn(
        Entity::new("Locked_Mansion_Door")
            .with_class("DoorActor")
            .with_transform(Transform::from_xyz(0.0, 1.42, -6.58))
            .with_mesh("vic_ornate_door", "vic_dark_oak")
            .with_tag("LockedMansionDoor")
            .with_tag("Interactable"),
    );
    app.physics.add_body(
        door_id,
        Vec3::new(0.0, 1.42, -6.58),
        Quat::IDENTITY,
        &RigidBodyDesc {
            kind: BodyKind::Static,
            shape: ColliderShapeDesc::Box {
                half_extents: [0.92, 1.42, 0.12],
            },
            ..Default::default()
        },
    );

    app.ctx.world.write().spawn(
        Entity::new("Old_Save_Typewriter")
            .with_class("StaticMeshActor")
            .with_transform(Transform {
                position: Vec3::new(-3.35, 0.90, -1.2),
                rotation: Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
                scale: Vec3::ONE,
            })
            .with_mesh("vic_typewriter", "vic_wrought_iron")
            .with_tag("SaveTypewriter")
            .with_tag("Interactable"),
    );

    app.ctx.world.write().spawn(
        Entity::new("Key_MansionExit")
            .with_class("StaticMeshActor")
            .with_transform(Transform {
                position: Vec3::new(3.6, 1.18, -5.2),
                rotation: Quat::from_rotation_y(0.6),
                scale: Vec3::new(0.22, 0.08, 0.36),
            })
            .with_mesh("cube", "mansion_gold")
            .with_tag("HorrorPickup")
            .with_tag("Item:MansionKey")
            .with_tag("Interactable"),
    );

    app.ctx.world.write().spawn(
        Entity::new("Pickup_GreenHerb")
            .with_class("StaticMeshActor")
            .with_transform(Transform {
                position: Vec3::new(-3.8, 0.96, 3.8),
                rotation: Quat::IDENTITY,
                scale: Vec3::new(0.26, 0.32, 0.26),
            })
            .with_mesh("cube", "herb_green")
            .with_tag("HorrorPickup")
            .with_tag("Item:GreenHerb")
            .with_tag("Interactable"),
    );

    app.ctx.world.write().spawn(
        Entity::new("Pickup_HandgunAmmo")
            .with_class("StaticMeshActor")
            .with_transform(Transform {
                position: Vec3::new(3.8, 0.14, 2.2),
                rotation: Quat::from_rotation_y(0.35),
                scale: Vec3::new(0.28, 0.16, 0.22),
            })
            .with_mesh("cube", "vic_carpet")
            .with_tag("HorrorPickup")
            .with_tag("Item:HandgunAmmo")
            .with_tag("Interactable"),
    );

    app.ctx.world.write().spawn(
        Entity::new("Pickup_InkRibbon")
            .with_class("StaticMeshActor")
            .with_transform(Transform {
                position: Vec3::new(-3.35, 0.96, -0.58),
                rotation: Quat::IDENTITY,
                scale: Vec3::new(0.18, 0.10, 0.18),
            })
            .with_mesh("cube", "vic_wrought_iron")
            .with_tag("HorrorPickup")
            .with_tag("Item:InkRibbon")
            .with_tag("Interactable"),
    );

    app.ctx.world.write().spawn(
        Entity::new("Lore_CaretakerDiary")
            .with_class("StaticMeshActor")
            .with_transform(Transform {
                position: Vec3::new(-3.2, 0.93, -1.78),
                rotation: Quat::from_rotation_y(-0.25),
                scale: Vec3::new(0.30, 0.04, 0.38),
            })
            .with_mesh("cube", "vic_portrait")
            .with_tag("HorrorNote")
            .with_tag("Interactable"),
    );

    // O. Terrifying Chiaroscuro Victorian Lighting (Oppressive Shadows + Flickering Fire/Candles + Cold Moonlight)
    let moon_rot = Quat::from_euler(glam::EulerRot::YXZ, -1.35, -0.55, 0.0);
    app.spawn_light_actor(
        "DirectionalLight_Moon",
        Vec3::new(6.0, 10.0, 0.0),
        moon_rot,
        LightComponent {
            color: [0.36, 0.48, 0.82],
            intensity: 0.42,
            ..LightComponent::directional()
        },
    );
    app.spawn_light_actor(
        "SkyLight_Night",
        Vec3::new(0.0, 14.0, 0.0),
        Quat::IDENTITY,
        LightComponent::sky_light([0.07, 0.09, 0.16], 0.18),
    );
    // Warm flickering hearth fire
    app.spawn_light_actor(
        "PointLight_Fireplace",
        Vec3::new(-3.85, 0.85, 1.8),
        Quat::IDENTITY,
        LightComponent::point([1.0, 0.42, 0.12], 4.8, 8.5),
    );
    // Warm flickering chandelier glow
    app.spawn_light_actor(
        "PointLight_Chandelier_1",
        Vec3::new(0.0, 3.45, 1.8),
        Quat::IDENTITY,
        LightComponent::point([1.0, 0.66, 0.28], 2.4, 9.0),
    );
    app.spawn_light_actor(
        "PointLight_Chandelier_2",
        Vec3::new(0.0, 3.45, -2.2),
        Quat::IDENTITY,
        LightComponent::point([0.96, 0.58, 0.24], 1.8, 8.5),
    );
    // Warm save-room typewriter lantern
    app.spawn_light_actor(
        "PointLight_Lantern",
        Vec3::new(-3.1, 1.48, -1.2),
        Quat::IDENTITY,
        LightComponent::point([1.0, 0.62, 0.24], 2.8, 6.5),
    );
    // Cold blue moonlight shaft through Gothic window onto the Key Pedestal
    let win_rot = Quat::from_euler(glam::EulerRot::YXZ, 1.45, -0.52, 0.0);
    app.spawn_light_actor(
        "SpotLight_MoonWindow",
        Vec3::new(4.5, 3.2, -5.1),
        win_rot,
        LightComponent::spot([0.42, 0.62, 1.0], 5.2, 12.0, 18.0, 38.0),
    );
    // Subtle golden gleam above the Sword Key
    app.spawn_light_actor(
        "PointLight_KeyGleam",
        Vec3::new(3.6, 1.65, -5.2),
        Quat::IDENTITY,
        LightComponent::point([1.0, 0.82, 0.34], 1.9, 4.2),
    );
    // Tactical Player Flashlight SpotLight (follows Remy in PIE, toggleable with [F]!)
    app.spawn_light_actor(
        "SpotLight_Flashlight",
        Vec3::new(0.0, 1.35, 2.0),
        Quat::IDENTITY,
        LightComponent::spot([1.0, 0.95, 0.86], 9.8, 16.0, 15.0, 30.0),
    );

    // P. Atmospheric Niagara Particles (Slow drifting horror dust + rising fireplace embers)
    app.niagara
        .add_emitter(engine_render::particles::ParticleEmitterConfig {
            name: "NS_VictorianDust".into(),
            position: Vec3::new(0.0, 2.1, -0.8),
            spawn_rate: 16.0,
            max_particles: 120,
            lifetime: 5.5,
            initial_velocity: Vec3::new(0.04, -0.05, 0.02),
            velocity_spread: Vec3::new(0.22, 0.14, 0.35),
            gravity: Vec3::new(0.0, -0.01, 0.0),
            drag: 0.65,
            start_size: 0.045,
            end_size: 0.015,
            start_color: [0.78, 0.74, 0.68, 0.35],
            end_color: [0.45, 0.48, 0.58, 0.0],
            active: true,
        });
    app.niagara
        .add_emitter(engine_render::particles::ParticleEmitterConfig {
            name: "NS_FireplaceEmbers".into(),
            position: Vec3::new(-4.45, 0.35, 1.8),
            spawn_rate: 22.0,
            max_particles: 90,
            lifetime: 1.9,
            initial_velocity: Vec3::new(0.18, 0.95, 0.0),
            velocity_spread: Vec3::new(0.25, 0.35, 0.35),
            gravity: Vec3::new(0.0, 0.25, 0.0),
            drag: 0.4,
            start_size: 0.06,
            end_size: 0.01,
            start_color: [1.0, 0.48, 0.10, 0.95],
            end_color: [0.35, 0.05, 0.02, 0.0],
            active: true,
        });

    // Q. Oppressive Horror Post-Processing & Fog Settings
    if let Some(r) = app.renderer.as_mut() {
        r.prerendered_mode = false;
        r.settings.fog_density = 0.048;
        r.settings.vignette = 0.56;
        r.settings.saturation = 0.70;
        r.settings.exposure = 0.92;
        r.settings.bloom_intensity = 0.34;
        r.settings.gi_intensity = 0.32;
        r.settings.sky_color = [0.04, 0.05, 0.09];
    }
}
