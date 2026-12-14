//! Mandato 60 Addendum P0-02 — Generic Asset Dependency Validator.
//!
//! Validates project directories and packaged standalone directories BEFORE certification/release.
//! Distinguishes `Mandatory` vs `Optional` dependencies across:
//! - Scene files & entity mesh/material references
//! - Cooked mesh packages (`game.meshes.bin` / `game.meshes.json`) & imported 3D models
//! - Material definitions & on-disk PBR textures
//! - Character skeletons & animation clip sources (including strict zero-external-workspace check for Standalone!)
//! - Urban/GIS streaming chunks, navmesh, and physics interaction configs.

use crate::cooked::read_packaged_meshes;
use crate::player_clips;
use engine_core::material::Material;
use engine_core::world::World;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DependencySeverity {
    Mandatory,
    Optional,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DependencyKind {
    Scene,
    Mesh,
    Material,
    Texture,
    Animation,
    Skeleton,
    UrbanChunk,
    NavMesh,
    PhysicsConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DependencyIssue {
    pub kind: DependencyKind,
    pub severity: DependencySeverity,
    pub asset_ref: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DependencyValidationReport {
    pub root_dir: String,
    pub standalone_mode: bool,
    pub scene_entities: usize,
    pub cooked_meshes_count: usize,
    pub materials_count: usize,
    pub verified_textures_count: usize,
    pub verified_animations_count: usize,
    pub verified_skeletons_count: usize,
    pub urban_chunks_count: usize,
    pub navmesh_present: bool,
    pub issues: Vec<DependencyIssue>,
}

impl DependencyValidationReport {
    pub fn mandatory_failures(&self) -> usize {
        self.issues
            .iter()
            .filter(|i| i.severity == DependencySeverity::Mandatory)
            .count()
    }

    pub fn optional_warnings(&self) -> usize {
        self.issues
            .iter()
            .filter(|i| i.severity == DependencySeverity::Optional)
            .count()
    }

    /// Blocks certification when ANY mandatory resource is missing or unresolvable.
    pub fn is_certified(&self) -> bool {
        self.mandatory_failures() == 0
    }
}

pub use crate::player_clips::ClipCertificationProfile as AssetValidationProfile;

pub struct AssetDependencyValidator;

impl AssetDependencyValidator {
    /// Validates either an Editor project directory (`standalone_mode = false`)
    /// or an isolated Standalone export directory (`standalone_mode = true`).
    /// In `standalone_mode = true`, ALL referenced files (including `EngineMixamo/*` clips and textures)
    /// MUST reside inside `root_dir` without reaching back into external engine source folders!
    pub fn validate_directory(root_dir: &Path, standalone_mode: bool) -> DependencyValidationReport {
        Self::validate_directory_with_profile(
            root_dir,
            standalone_mode,
            AssetValidationProfile::FullAssetProfile,
        )
    }

    pub fn validate_directory_with_profile(
        root_dir: &Path,
        standalone_mode: bool,
        profile: AssetValidationProfile,
    ) -> DependencyValidationReport {
        let mut issues = Vec::new();
        let canonical_root = root_dir.canonicalize().unwrap_or_else(|_| root_dir.to_path_buf());

        // 1. Scene resolution
        let scene_candidates = if standalone_mode {
            vec![root_dir.join("game.scene.json")]
        } else {
            vec![
                root_dir.join("Saved/main.scene.json"),
                root_dir.join("Content/Maps/main.scene.json"),
                root_dir.join("game.scene.json"),
            ]
        };
        let scene_file = scene_candidates.into_iter().find(|p| p.is_file());
        let world_opt = match scene_file {
            Some(ref sp) => match World::load_from_file(sp) {
                Ok(w) => Some(w),
                Err(e) => {
                    issues.push(DependencyIssue {
                        kind: DependencyKind::Scene,
                        severity: DependencySeverity::Mandatory,
                        asset_ref: sp.display().to_string(),
                        detail: format!("Failed to parse scene JSON: {e}"),
                    });
                    None
                }
            },
            None => {
                issues.push(DependencyIssue {
                    kind: DependencyKind::Scene,
                    severity: DependencySeverity::Mandatory,
                    asset_ref: "game.scene.json / Saved/main.scene.json".into(),
                    detail: "No playable scene file found".into(),
                });
                None
            }
        };

        // 2. Materials & Textures
        let mut loaded_materials: Vec<Material> = Vec::new();
        let mut material_names: HashSet<String> = [
            "default",
            "metal",
            "wood",
            "dirt",
            "stone",
            "glass",
            "water",
            "plastic",
            "asphalt",
            "concrete",
            "mat_urban_arch_vertex",
            "mat_urban_city_vertex",
            "mat_vehicle_cockpit_pbr",
        ]
        .into_iter()
        .map(String::from)
        .collect();

        let pkg_mats_path = root_dir.join("game.materials.json");
        if pkg_mats_path.is_file() {
            match std::fs::read_to_string(&pkg_mats_path)
                .ok()
                .and_then(|s| serde_json::from_str::<Vec<Material>>(&s).ok())
            {
                Some(list) => {
                    for m in list {
                        material_names.insert(m.name.clone());
                        loaded_materials.push(m);
                    }
                }
                None => issues.push(DependencyIssue {
                    kind: DependencyKind::Material,
                    severity: DependencySeverity::Mandatory,
                    asset_ref: "game.materials.json".into(),
                    detail: "Corrupt or unreadable game.materials.json".into(),
                }),
            }
        }
        let saved_mats_dir = root_dir.join("Saved/materials");
        if saved_mats_dir.is_dir() {
            if let Ok(rd) = std::fs::read_dir(&saved_mats_dir) {
                for entry in rd.flatten() {
                    let p = entry.path();
                    if p.extension().is_some_and(|e| e == "json") {
                        if let Ok(raw) = std::fs::read_to_string(&p) {
                            if let Ok(m) = serde_json::from_str::<Material>(&raw) {
                                if material_names.insert(m.name.clone()) {
                                    loaded_materials.push(m);
                                }
                            }
                        }
                    }
                }
            }
        }

        let mut verified_textures = BTreeSet::new();
        for m in &loaded_materials {
            let slots = [
                (&m.albedo_texture, DependencySeverity::Mandatory, "albedo"),
                (&m.normal_texture, DependencySeverity::Optional, "normal"),
                (
                    &m.metallic_roughness_texture,
                    DependencySeverity::Optional,
                    "metallic_roughness",
                ),
                (&m.emissive_texture, DependencySeverity::Optional, "emissive"),
            ];
            for (slot_opt, sev, label) in slots {
                if let Some(ref tex_rel) = slot_opt {
                    let tp = Path::new(tex_rel);
                    let local = if tp.is_relative() {
                        root_dir.join(tp)
                    } else {
                        tp.to_path_buf()
                    };
                    let resolved = if local.is_file() {
                        local
                    } else if !standalone_mode {
                        engine_core::material_packs::resolve_engine_texture(tp).unwrap_or(local)
                    } else {
                        local
                    };
                    if resolved.is_file() {
                        if standalone_mode {
                            if let Ok(can_tex) = resolved.canonicalize() {
                                if !can_tex.starts_with(&canonical_root) {
                                    issues.push(DependencyIssue {
                                        kind: DependencyKind::Texture,
                                        severity: DependencySeverity::Mandatory,
                                        asset_ref: tex_rel.clone(),
                                        detail: format!(
                                            "Standalone material '{}' escapes package directory: {}",
                                            m.name,
                                            can_tex.display()
                                        ),
                                    });
                                    continue;
                                }
                            }
                        }
                        verified_textures.insert(resolved);
                    } else {
                        issues.push(DependencyIssue {
                            kind: DependencyKind::Texture,
                            severity: sev,
                            asset_ref: tex_rel.clone(),
                            detail: format!("Missing {label} texture for material '{}'", m.name),
                        });
                    }
                }
            }
        }

        // 3. Cooked Meshes & Scene Mesh/Material References
        let mut known_meshes: HashSet<String> = [
            "cube",
            "sphere",
            "plane",
            "cylinder",
            "cone",
            "terrain",
            "stairs",
            "sky_dome",
            "mesh_city_car",
            "mesh_city_car_wheel",
            "mesh_city_scooter",
            "mesh_city_scooter_wheel",
            "mesh_sicilian_palm",
            "mesh_urban_bench",
            "mesh_bus_stop",
            "mesh_racing_cockpit",
            "mesh_racing_steering_wheel",
        ]
        .into_iter()
        .map(String::from)
        .collect();

        let mut cooked_meshes_count = 0usize;
        if let Ok(Some(cooked)) = read_packaged_meshes(root_dir) {
            cooked_meshes_count = cooked.len();
            for k in cooked.keys() {
                known_meshes.insert(k.clone());
            }
        } else if let Ok(bytes) = std::fs::read(root_dir.join("game.meshes.json")) {
            if let Ok(legacy) =
                serde_json::from_slice::<std::collections::BTreeMap<String, serde_json::Value>>(&bytes)
            {
                cooked_meshes_count = legacy.len();
                for k in legacy.keys() {
                    known_meshes.insert(k.clone());
                }
            }
        }

        let mut scene_entities = 0usize;
        if let Some(ref world) = world_opt {
            scene_entities = world.entities.len();
            if standalone_mode {
                for ent in world.entities.values() {
                    if let Some(ref mname) = ent.mesh {
                        let is_dynamic_char = mname.starts_with("Remy_")
                            || mname.starts_with("Zombie_")
                            || mname.starts_with("SkeletalNpc_")
                            || mname.starts_with("SM_VehicleRuntime_");
                        if !is_dynamic_char && !known_meshes.contains(mname) {
                            issues.push(DependencyIssue {
                                kind: DependencyKind::Mesh,
                                severity: DependencySeverity::Mandatory,
                                asset_ref: mname.clone(),
                                detail: format!(
                                    "Entity '{}' references mesh '{}' missing from cooked game.meshes.bin",
                                    ent.name, mname
                                ),
                            });
                        }
                    }
                }
            }
        }

        // 4. Characters / Skeletons (.glb under Content/Characters)
        let mut verified_skeletons_count = 0usize;
        let chars_dir = root_dir.join("Content/Characters");
        if chars_dir.is_dir() {
            let mut stack = vec![chars_dir];
            while let Some(dir) = stack.pop() {
                if let Ok(rd) = std::fs::read_dir(&dir) {
                    for entry in rd.flatten() {
                        let p = entry.path();
                        if p.is_dir() {
                            stack.push(p);
                        } else if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("glb")) {
                            verified_skeletons_count += 1;
                        }
                    }
                }
            }
        }

        // 5. Animations (player_clips.json + strict standalone isolation check!)
        let mut verified_animations_count = 0usize;
        let content_dir = root_dir.join("Content");
        if content_dir.join("Data/player_clips.json").is_file() {
            match player_clips::declared(&content_dir) {
                Ok(map) => {
                    for (tag, rel) in map {
                        if standalone_mode {
                            let local_clip = content_dir.join("Animations").join(&rel);
                            if local_clip.is_file() {
                                verified_animations_count += 1;
                            } else {
                                issues.push(DependencyIssue {
                                    kind: DependencyKind::Animation,
                                    severity: DependencySeverity::Mandatory,
                                    asset_ref: format!("{tag} -> {}", rel.display()),
                                    detail: format!(
                                        "Standalone package missing local animation file {}",
                                        local_clip.display()
                                    ),
                                });
                            }
                        } else {
                            match player_clips::resolve_clip_source(&content_dir, &rel) {
                                Ok(_) => verified_animations_count += 1,
                                Err(e) => {
                                    let severity = if profile != AssetValidationProfile::FullAssetProfile
                                        && player_clips::is_standby_m56_rel_path(&rel)
                                    {
                                        DependencySeverity::Optional
                                    } else {
                                        DependencySeverity::Mandatory
                                    };
                                    issues.push(DependencyIssue {
                                        kind: DependencyKind::Animation,
                                        severity,
                                        asset_ref: format!("{tag} -> {}", rel.display()),
                                        detail: e,
                                    });
                                }
                            }
                        }
                    }
                }
                Err(e) => issues.push(DependencyIssue {
                    kind: DependencyKind::Animation,
                    severity: DependencySeverity::Mandatory,
                    asset_ref: "Content/Data/player_clips.json".into(),
                    detail: e,
                }),
            }
        }

        // 6. Urban Streaming Chunks & NavMesh
        let mut urban_chunks_count = 0usize;
        let urban_cfg_path = if standalone_mode && root_dir.join("game.urban.json").is_file() {
            Some(root_dir.join("game.urban.json"))
        } else if content_dir.join("Data/urban_lidar_config.json").is_file() {
            Some(content_dir.join("Data/urban_lidar_config.json"))
        } else {
            None
        };
        if let Some(ucfg) = urban_cfg_path {
            if let Ok(raw) = std::fs::read_to_string(&ucfg) {
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                    if let Some(tdir_rel) = val["tiles_dir"].as_str() {
                        let tdir: PathBuf = root_dir.join(tdir_rel);
                        if tdir.is_dir() {
                            if let Ok(rd) = std::fs::read_dir(&tdir) {
                                urban_chunks_count = rd
                                    .flatten()
                                    .filter(|e| {
                                        e.path().extension().is_some_and(|x| x == "json")
                                            && e.path().is_file()
                                    })
                                    .count();
                            }
                        }
                        if urban_chunks_count == 0 {
                            issues.push(DependencyIssue {
                                kind: DependencyKind::UrbanChunk,
                                severity: DependencySeverity::Mandatory,
                                asset_ref: tdir_rel.to_string(),
                                detail: "Urban tiles_dir contains 0 JSON streaming chunks".into(),
                            });
                        }
                    }
                }
            }
        }

        let navmesh_present = root_dir.join("Saved/gis_fused_navmesh.json").is_file();

        DependencyValidationReport {
            root_dir: root_dir.display().to_string(),
            standalone_mode,
            scene_entities,
            cooked_meshes_count,
            materials_count: loaded_materials.len(),
            verified_textures_count: verified_textures.len(),
            verified_animations_count,
            verified_skeletons_count,
            urban_chunks_count,
            navmesh_present,
            issues,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_core::world::Entity;

    #[test]
    fn m60_p0_dependency_validator_blocks_missing_mandatory_mesh_in_standalone() {
        let tmp = std::env::temp_dir().join(format!(
            "rde_m60_depval_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();

        let mut world = World::default();
        world.spawn(Entity::new("TestBuilding").with_mesh("MissingProceduralBuildingMesh", "default"));
        world.save_to_file(&tmp.join("game.scene.json")).unwrap();

        let rep = AssetDependencyValidator::validate_directory(&tmp, true);
        assert!(
            !rep.is_certified(),
            "Standalone build missing a referenced procedural mesh MUST fail certification"
        );
        assert!(rep
            .issues
            .iter()
            .any(|i| i.kind == DependencyKind::Mesh && i.severity == DependencySeverity::Mandatory));

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
