//! Mandato 60 Addendum P0-01 / P0-02 / P0-05 / P0-06 — Canonical Production World Packager.
//!
//! Compiles any RedDragonEngine project into a 100% self-contained, isolated Standalone directory:
//! - Hydrates procedural urban districts, GIS sidewalks, Saved/materials, and 3D models.
//! - Cooks `game.meshes.bin` + `game.meshes.json` + `game.materials.json` + `game.scene.json` + `game.urban.json`.
//! - Packages all `EngineMixamo/*` protagonist & NPC animation clips locally inside `Content/Animations/EngineMixamo/`
//!   so Standalone works from any isolated folder without touching engine source directories.
//! - Generates `game.world_manifest.json` and runs strict `AssetDependencyValidator` certification!

use anyhow::{bail, Context, Result};
use engine_assets::cooked::write_packaged_meshes;
use engine_assets::dependency_validator::AssetDependencyValidator;
use engine_assets::{classify_asset_path, import_model, player_clips, ImportedAssetKind};
use engine_core::material::Material;
use engine_core::mesh::MeshData;
use engine_core::world::World;
use engine_core::EngineContext;
use engine_world::urban_scene::hydrate_procedural_urban_district;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(usize, u64)> {
    if !src.exists() {
        return Ok((0, 0));
    }
    std::fs::create_dir_all(dst)?;
    let mut files = 0usize;
    let mut bytes = 0u64;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let p = entry.path();
        let target = dst.join(entry.file_name());
        if p.is_dir() {
            let (f, b) = copy_dir_recursive(&p, &target)?;
            files += f;
            bytes += b;
        } else if p.is_file() {
            let b = std::fs::copy(&p, &target)?;
            files += 1;
            bytes += b;
        }
    }
    Ok((files, bytes))
}

// Keep the runtime and CLI in the same Cargo profile and target directory.
// The working directory may contain a release from another checkout.
fn runtime_for_cli(cli: &Path) -> Result<PathBuf> {
    let runtime = cli.with_file_name(format!("engine-runtime{}", std::env::consts::EXE_SUFFIX));
    if !runtime.is_file() {
        bail!("Missing runtime beside engine-cli at {}. Build both binaries in the same profile.", runtime.display());
    }
    Ok(runtime)
}

pub fn package_project_world(
    project_dir: &Path,
    out_dir: &Path,
    exe_name_opt: Option<&str>,
) -> Result<Value> {
    if !project_dir.is_dir() {
        bail!("Project directory does not exist: {}", project_dir.display());
    }

    let rt_exe = runtime_for_cli(&std::env::current_exe()?)?;
    // 1. Pre-flight source project dependency validation (P0-02)
    let src_val = AssetDependencyValidator::validate_directory(project_dir, false);
    if !src_val.is_certified() {
        bail!(
            "Source project failed AssetDependencyValidator ({} mandatory failures): {:?}",
            src_val.mandatory_failures(),
            src_val.issues
        );
    }

    std::fs::create_dir_all(out_dir)?;
    let ctx = EngineContext::new();

    // 2. Load project scene
    let scene_src = [
        project_dir.join("Saved/main.scene.json"),
        project_dir.join("Content/Maps/main.scene.json"),
        project_dir.join("game.scene.json"),
    ]
    .into_iter()
    .find(|p| p.is_file())
    .context("No playable scene JSON found in project")?;
    let loaded_world = World::load_from_file(&scene_src)?;
    *ctx.world.write() = loaded_world;

    // 3. Hydrate procedural urban buildings, roads, roofs, sidewalks, Saved/materials & 3D static models
    // WS03: Ensure canonical EditableWorldDocument (.rde_world.json) exists, is valid & up-to-date
    // before copying Content/ into the standalone package!
    if project_dir.join("Content/Data/palermo_tiles").is_dir()
        || engine_world::world_doc_m66::EditableWorldDocument::find_project_world_path(project_dir)
            .is_some()
    {
        let (doc_path, rebuilt, b_cnt, r_cnt) =
            engine_world::world_doc_m66::EditableWorldDocument::ensure_project_world_up_to_date(
                project_dir,
                false,
            )?;
        eprintln!(
            "[WorldPackager] Canonical EditableWorldDocument ready: {} (rebuilt={}, buildings={}, roads={})",
            doc_path.display(),
            rebuilt,
            b_cnt,
            r_cnt
        );
    }
    let hydrated = hydrate_procedural_urban_district(&ctx, project_dir);
    let _dm_pkg = engine_assets::dragon_material_pipeline::apply_project_material_libraries(
        &ctx,
        project_dir,
    );

    let content_src = project_dir.join("Content");
    if content_src.is_dir() {
        if let Ok(folders) = std::fs::read_dir(&content_src) {
            for f_entry in folders.flatten() {
                let fpath = f_entry.path();
                let fname = f_entry.file_name().to_string_lossy().to_ascii_lowercase();
                if fpath.is_dir() && fname != "characters" && fname != "animations" {
                    if let Ok(files) = std::fs::read_dir(&fpath) {
                        for file in files.flatten() {
                            let fp = file.path();
                            if classify_asset_path(&fp) == ImportedAssetKind::Model3D {
                                if let Ok(bundle) = import_model(&fp) {
                                    let mut mats = ctx.materials.write();
                                    for m in bundle.materials {
                                        if mats.get(&m.name).is_none() {
                                            mats.insert(m);
                                        }
                                    }
                                    drop(mats);
                                    let mut reg = ctx.asset_registry.write();
                                    for md in bundle.meshes {
                                        if !reg.contains_mesh(&md.name) {
                                            reg.register_mesh(md.name.clone(), md, false);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // Hydrate item socket attachment meshes (e.g. weapons/instruments from Content/Data/items.json)
    let items_json_path = content_src.join("Data/items.json");
    if let Ok(raw_items) = std::fs::read_to_string(&items_json_path) {
        if let Ok(val) = serde_json::from_str::<Value>(&raw_items) {
            if let Some(items) = val["items"].as_array() {
                for item in items {
                    if let (Some(mkey), Some(rel_p)) = (
                        item["socket_attachment"]["mesh_key"].as_str(),
                        item["socket_attachment"]["mesh_asset_path"].as_str(),
                    ) {
                        if !ctx.contains_mesh(mkey) {
                            let full = project_dir.join(rel_p);
                            if let Ok(bundle) = import_model(&full) {
                                let mut mats = ctx.materials.write();
                                for m in bundle.materials {
                                    if mats.get(&m.name).is_none() {
                                        mats.insert(m);
                                    }
                                }
                                drop(mats);
                                if let Some(mut md) = bundle.meshes.into_iter().next() {
                                    md.name = mkey.to_string();
                                    if let Some(mat_name) =
                                        item["socket_attachment"]["material_name"].as_str()
                                    {
                                        md.material_name = mat_name.to_string();
                                    }
                                    ctx.insert_mesh(mkey.to_string(), md);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // 4. Copy Content/ and Saved GIS/NavMesh/UI/MetaSound artifacts
    let (copied_content_files, copied_content_bytes) =
        copy_dir_recursive(&content_src, &out_dir.join("Content"))?;

    let saved_src = project_dir.join("Saved");
    let saved_dst = out_dir.join("Saved");
    std::fs::create_dir_all(&saved_dst)?;
    for sf in [
        "gis_fused_navmesh.json",
        "gis_fused_pois.json",
        "poi_businesses_catalog.json",
        "urban_world_model.json",
    ] {
        let p = saved_src.join(sf);
        if p.is_file() {
            let _ = std::fs::copy(&p, saved_dst.join(sf));
        }
    }
    if saved_src.join("metasound_patches.json").is_file() {
        let _ = std::fs::copy(
            saved_src.join("metasound_patches.json"),
            out_dir.join("metasound_patches.json"),
        );
    }
    if saved_src.join("ui").is_dir() {
        let _ = copy_dir_recursive(&saved_src.join("ui"), &saved_dst.join("ui"));
    }

    // 5. Package urban streaming config (`game.urban.json`)
    let urban_cfg_src = content_src.join("Data/urban_lidar_config.json");
    if urban_cfg_src.is_file() {
        let mut ucfg: Value = serde_json::from_str(&std::fs::read_to_string(&urban_cfg_src)?)?;
        if let Some(obj) = ucfg.as_object_mut() {
            obj.remove("tile_file");
        }
        std::fs::write(
            out_dir.join("game.urban.json"),
            serde_json::to_string_pretty(&ucfg)?,
        )?;
    }

    // 6. Package ALL EngineMixamo/* clips locally (protagonist + NPC fleet fallback clips)
    // so Standalone is 100% isolated from engine source directories (P0-06)!
    let mut required_clips: BTreeSet<PathBuf> = BTreeSet::new();
    if content_src.join("Data/player_clips.json").is_file() {
        // Preserve the editor's FastRun fallback when the catalog Run is a jog.
        let fast = std::iter::once(PathBuf::from("assets/characters/remy/FastRun.glb")).chain(project_dir.ancestors().map(|a| a.join("assets/characters/remy/FastRun.glb"))).find(|p| p.is_file());
        let dst = out_dir.join("Content/Animations/FastRun.glb");
        if !content_src.join("Animations/FastRun.glb").is_file() { let fast = fast.ok_or_else(|| anyhow::anyhow!("Required FastRun.glb animation fallback not found under assets/characters/remy/FastRun.glb"))?;
            std::fs::create_dir_all(out_dir.join("Content/Animations"))?;
            std::fs::copy(fast, dst)?;
        }
        for rel in player_clips::selected(&content_src)
            .map_err(|e| anyhow::anyhow!(e))?
            .into_values()
        {
            required_clips.insert(rel);
        }
    }
    for npc_fb in [
        "EngineMixamo/Idle.fbx",
        "EngineMixamo/Idle2.fbx",
        "EngineMixamo/Boxing.fbx",
        "EngineMixamo/Standard Walk.fbx",
        "EngineMixamo/Lead Jab.fbx",
        "EngineMixamo/Hook Punch.fbx",
        "EngineMixamo/Illegal Elbow Punch.fbx",
        "EngineMixamo/Light Hit To Head.fbx",
        "EngineMixamo/Head Hit.fbx",
        "EngineMixamo/Dying.fbx",
        "EngineMixamo/Guitar Playing.fbx",
        "EngineMixamo/Playing Drums.fbx",
    ] {
        required_clips.insert(PathBuf::from(npc_fb));
    }
    let mut packaged_anim_files = 0usize;
    for rel in &required_clips {
        if let Ok(src_clip) = player_clips::resolve_clip_source(&content_src, rel) {
            let dst_clip = out_dir.join("Content/Animations").join(rel);
            if !dst_clip.is_file() {
                if let Some(parent) = dst_clip.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::copy(&src_clip, &dst_clip)?;
            }
            packaged_anim_files += 1;
        }
    }

    // 7. Snapshot & cook ALL custom meshes referenced by the hydrated world (`game.meshes.bin` + `game.meshes.json`)
    let builtin = ["cube", "sphere", "plane", "cylinder", "cone", "terrain", "stairs"];
    let world_snap = ctx.world.read().clone();
    let mut custom_meshes: BTreeMap<String, MeshData> = BTreeMap::new();
    {
        let reg_ro = ctx.asset_registry.read();
        for ent in world_snap.entities.values() {
            if let Some(ref mname) = ent.mesh {
                if builtin.contains(&mname.as_str())
                    || mname.starts_with("Remy_")
                    || mname.starts_with("Zombie_")
                    || mname.starts_with("SkeletalNpc_")
                    || custom_meshes.contains_key(mname)
                {
                    continue;
                }
                if let Some(md) = reg_ro.peek_mesh_by_name(mname) {
                    custom_meshes.insert(mname.clone(), (*md).clone());
                }
            }
        }
        // Always include articulated vehicle wheel/cockpit meshes used by runtime child hydration
        for extra in [
            "mesh_city_car",
            "mesh_city_car_wheel",
            "mesh_city_scooter",
            "mesh_city_scooter_wheel",
            "mesh_racing_cockpit",
            "mesh_racing_steering_wheel",
        ] {
            if !custom_meshes.contains_key(extra) {
                if let Some(md) = reg_ro.peek_mesh_by_name(extra) {
                    custom_meshes.insert(extra.to_string(), (*md).clone());
                }
            }
        }
    }

    world_snap.save_to_file(&out_dir.join("game.scene.json"))?;
    write_packaged_meshes(out_dir, &custom_meshes)?;
    std::fs::write(
        out_dir.join("game.meshes.json"),
        serde_json::to_string(&custom_meshes)?,
    )?;

    // 8. Load Saved/materials/*.mat.json & selectively package materials actually used by scene/meshes/project (`game.materials.json`)
    let mut used_mat_names: BTreeSet<String> = BTreeSet::new();
    for ent in world_snap.entities.values() {
        if let Some(ref mn) = ent.material {
            used_mat_names.insert(mn.clone());
        }
    }
    for md in custom_meshes.values() {
        if !md.material_name.is_empty() {
            used_mat_names.insert(md.material_name.clone());
        }
    }
    let saved_mats_dir = saved_src.join("materials");
    if let Ok(rd) = std::fs::read_dir(&saved_mats_dir) {
        let mut libs = ctx.materials.write();
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().is_some_and(|ext| ext == "json") {
                if let Ok(raw) = std::fs::read_to_string(&p) {
                    if let Ok(m) = serde_json::from_str::<Material>(&raw) {
                        used_mat_names.insert(m.name.clone());
                        libs.insert(m);
                    }
                }
            }
        }
    }
    let content_mats_dir = content_src.join("materials");
    if content_mats_dir.is_dir() {
        let mut stack = vec![content_mats_dir];
        while let Some(d) = stack.pop() {
            if let Ok(rd) = std::fs::read_dir(&d) {
                for ent in rd.flatten() {
                    let p = ent.path();
                    if p.is_dir() {
                        stack.push(p);
                    } else if let Some(fname) = p.file_name().and_then(|s| s.to_str()) {
                        if fname.ends_with(".mat.json") {
                            if let Ok(raw) = std::fs::read_to_string(&p) {
                                if let Ok(m) = serde_json::from_str::<Material>(&raw) {
                                    used_mat_names.insert(m.name);
                                }
                            }
                        } else if fname == "material_bindings.json" {
                            if let Ok(raw) = std::fs::read_to_string(&p) {
                                if let Ok(cfg) = serde_json::from_str::<
                                    engine_assets::dragon_material_pipeline::ProjectMaterialBindings,
                                >(&raw)
                                {
                                    for (k, v) in cfg.bindings {
                                        used_mat_names.insert(k);
                                        used_mat_names.insert(v);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let mut materials: Vec<Material> = ctx
        .materials
        .read()
        .list()
        .into_iter()
        .filter(|m| used_mat_names.contains(&m.name))
        .cloned()
        .collect();
    for m in &mut materials {
        for slot in [
            &mut m.albedo_texture,
            &mut m.normal_texture,
            &mut m.metallic_roughness_texture,
            &mut m.emissive_texture,
        ] {
            if let Some(tex_str) = slot.clone() {
                let tp = Path::new(&tex_str);
                if tp.is_relative() && out_dir.join(tp).is_file() {
                    *slot = Some(tex_str.replace('\\', "/"));
                } else {
                    let candidate_opt = if tp.is_relative() && project_dir.join(tp).is_file() {
                        Some(project_dir.join(tp))
                    } else if tp.is_file() {
                        Some(tp.to_path_buf())
                    } else {
                        engine_core::material_packs::resolve_engine_texture(tp)
                    };
                    if let Some(candidate) = candidate_opt.filter(|c| c.is_file()) {
                        if let Ok(rel_c) = candidate.strip_prefix(&content_src) {
                            let rel_dst = PathBuf::from("Content").join(rel_c);
                            let dst = out_dir.join(&rel_dst);
                            if !dst.is_file() {
                                if let Some(p) = dst.parent() {
                                    let _ = std::fs::create_dir_all(p);
                                }
                                let _ = std::fs::copy(&candidate, &dst);
                            }
                            *slot = Some(rel_dst.to_string_lossy().replace('\\', "/"));
                        } else if let Some(fname) = candidate.file_name() {
                            let rel_dst = PathBuf::from("Content/Textures/Packaged").join(fname);
                            let dst = out_dir.join(&rel_dst);
                            if !dst.is_file() {
                                if let Some(p) = dst.parent() {
                                    let _ = std::fs::create_dir_all(p);
                                }
                                let _ = std::fs::copy(&candidate, &dst);
                            }
                            *slot = Some(rel_dst.to_string_lossy().replace('\\', "/"));
                        }
                    }
                }
            }
        }
    }
    std::fs::write(
        out_dir.join("game.materials.json"),
        serde_json::to_string_pretty(&materials)?,
    )?;

    // 9. Copy Standalone runtime executable
    let project_stem = exe_name_opt
        .map(String::from)
        .or_else(|| {
            project_dir
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
        })
        .unwrap_or_else(|| "StandaloneGame".to_string());
    {
        let exe_dst = out_dir.join(format!("{project_stem}.exe"));
        std::fs::copy(&rt_exe, &exe_dst)?;
        let bat = format!(
            "@echo off\r\ncd /d \"%~dp0\"\r\nstart \"\" \"{project_stem}.exe\"\r\n"
        );
        std::fs::write(out_dir.join(format!("PLAY_{project_stem}.bat")), bat)?;
    }

    // 10. Write compiled World Integrity Manifest (`game.world_manifest.json`) for P0-05 cross-check
    let manifest = json!({
        "schema_version": 60,
        "project_name": project_stem,
        "expected_buildings": hydrated.buildings_loaded,
        "expected_roads": hydrated.roads_loaded,
        "expected_tiles": hydrated.indexed_tiles,
        "active_initial_tiles": hydrated.active_tiles,
        "scene_entities": world_snap.entities.len(),
        "cooked_meshes": custom_meshes.len(),
        "packaged_materials": materials.len(),
        "packaged_animations": packaged_anim_files,
        "copied_content_files": copied_content_files,
        "copied_content_mb": (copied_content_bytes as f64 / (1024.0 * 1024.0) * 100.0).round() / 100.0,
    });
    std::fs::write(
        out_dir.join("game.world_manifest.json"),
        serde_json::to_string_pretty(&manifest)?,
    )?;

    // 11. Final strict Standalone AssetDependencyValidator gate (P0-02 / P0-06)
    let pkg_val = AssetDependencyValidator::validate_directory(out_dir, true);
    if !pkg_val.is_certified() {
        bail!(
            "Packaged Standalone failed strict AssetDependencyValidator ({} mandatory failures): {:?}",
            pkg_val.mandatory_failures(),
            pkg_val.issues
        );
    }

    let summary = json!({
        "status": "CERTIFIED_STANDALONE_PACKAGE",
        "out_dir": out_dir.display().to_string(),
        "world_manifest": manifest,
        "dependency_validation": {
            "mandatory_failures": pkg_val.mandatory_failures(),
            "optional_warnings": pkg_val.optional_warnings(),
            "cooked_meshes_count": pkg_val.cooked_meshes_count,
            "materials_count": pkg_val.materials_count,
            "verified_textures_count": pkg_val.verified_textures_count,
            "verified_animations_count": pkg_val.verified_animations_count,
            "verified_skeletons_count": pkg_val.verified_skeletons_count,
            "urban_chunks_count": pkg_val.urban_chunks_count,
            "navmesh_present": pkg_val.navmesh_present,
        }
    });
    println!("{}", serde_json::to_string_pretty(&summary)?);
    Ok(summary)
}

#[test]
fn packaging_requires_the_runtime_beside_the_cli() -> Result<()> {
    let dir = std::env::temp_dir().join(format!("rde-package-{}", std::process::id()));
    std::fs::create_dir(&dir)?;
    let cli = dir.join("engine-cli");
    assert!(runtime_for_cli(&cli).is_err());
    let expected = dir.join(format!("engine-runtime{}", std::env::consts::EXE_SUFFIX));
    std::fs::write(&expected, b"fixture")?;
    assert_eq!(runtime_for_cli(&cli)?, expected);
    std::fs::remove_file(expected)?;
    std::fs::remove_dir(dir)?;
    Ok(())
}
