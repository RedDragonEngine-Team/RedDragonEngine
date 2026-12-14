use anyhow::{bail, Context, Result};
use engine_animation::rig_standard::{
    validate_dragon_humanoid_rig, DragonHumanoidProfile, DragonRigValidationReport,
    ValidationSeverity,
};
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Serialize)]
pub struct RigFileValidationResult {
    pub path: String,
    pub report: Option<DragonRigValidationReport>,
    pub import_error: Option<String>,
}

pub fn parse_profile(raw: &str) -> Result<Option<DragonHumanoidProfile>> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "" | "auto" => Ok(None),
        "basic" => Ok(Some(DragonHumanoidProfile::Basic)),
        "standard" => Ok(Some(DragonHumanoidProfile::Standard)),
        "advanced" => Ok(Some(DragonHumanoidProfile::Advanced)),
        "cinematic" => Ok(Some(DragonHumanoidProfile::Cinematic)),
        other => bail!(
            "Unknown rig profile '{other}'. Expected one of: auto | basic | standard | advanced | cinematic"
        ),
    }
}

fn collect_rig_files(target: &Path) -> Result<Vec<PathBuf>> {
    if target.is_file() {
        return Ok(vec![target.to_path_buf()]);
    }
    if !target.is_dir() {
        bail!("Rig path does not exist: {}", target.display());
    }
    let mut stack = vec![target.to_path_buf()];
    let mut out = Vec::new();
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir)
            .with_context(|| format!("reading directory {}", dir.display()))?
        {
            let entry = entry?;
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "glb" | "gltf"))
            {
                out.push(path);
            }
        }
    }
    out.sort();
    Ok(out)
}

pub fn run(path: &Path, profile_arg: &str, as_json: bool) -> Result<()> {
    let requested_profile = parse_profile(profile_arg)?;
    let files = collect_rig_files(path)?;
    if files.is_empty() {
        bail!("No .glb/.gltf files found under {}", path.display());
    }

    let mut results = Vec::with_capacity(files.len());
    let mut total_errors = 0usize;

    for file in &files {
        match engine_assets::import_gltf_preserving_inverse_bind_matrices(file) {
            Ok(bundle) => {
                if bundle.skeletons.is_empty() {
                    total_errors += 1;
                    results.push(RigFileValidationResult {
                        path: file.display().to_string(),
                        report: None,
                        import_error: Some("No skeleton found in GLB/glTF".into()),
                    });
                    continue;
                }

                for (skel_idx, skel) in bundle.skeletons.iter().enumerate() {
                    let meshes: Vec<_> = if bundle.mesh_skeleton_bindings.is_empty() {
                        bundle.meshes.clone()
                    } else {
                        bundle
                            .meshes
                            .iter()
                            .filter(|m| {
                                bundle
                                    .mesh_skeleton_bindings
                                    .get(&m.name)
                                    .copied()
                                    .unwrap_or(0)
                                    == skel_idx
                            })
                            .cloned()
                            .collect()
                    };
                    let clips: Vec<_> = if bundle.animation_skeleton_bindings.len()
                        == bundle.animations.len()
                    {
                        bundle
                            .animations
                            .iter()
                            .enumerate()
                            .filter(|(i, _)| bundle.animation_skeleton_bindings[*i] == skel_idx)
                            .map(|(_, c)| c.clone())
                            .collect()
                    } else {
                        bundle.animations.clone()
                    };

                    let report = validate_dragon_humanoid_rig(
                        skel,
                        &meshes,
                        &clips,
                        requested_profile,
                    );
                    total_errors += report.error_count();
                    results.push(RigFileValidationResult {
                        path: file.display().to_string(),
                        report: Some(report),
                        import_error: None,
                    });
                }
            }
            Err(err) => {
                total_errors += 1;
                results.push(RigFileValidationResult {
                    path: file.display().to_string(),
                    report: None,
                    import_error: Some(err.to_string()),
                });
            }
        }
    }

    if as_json {
        println!("{}", serde_json::to_string_pretty(&results)?);
    } else {
        for r in &results {
            if let Some(err) = &r.import_error {
                println!("[FAIL] {} — {err}", r.path);
                continue;
            }
            if let Some(rep) = &r.report {
                let status = if rep.passes_profile() { "PASS" } else { "FAIL" };
                let stature = rep
                    .stature_height_m
                    .map(|h| format!("{h:.2}m"))
                    .unwrap_or_else(|| "n/a".into());
                println!(
                    "[{status}] {} | rig='{}' | detected={:?} | target={:?} | bones={} (weighted={}) | fingers={}/{} | twists={}/{} | facial={} | max_inf={} | ibm_err={:.4}m | height={} | errs={} warns={}",
                    r.path,
                    rep.rig_name,
                    rep.detected_profile,
                    rep.requested_profile.unwrap_or(rep.detected_profile),
                    rep.bone_count,
                    rep.weighted_joint_count,
                    rep.weighted_finger_bone_count,
                    rep.finger_bone_count,
                    rep.weighted_twist_bone_count,
                    rep.twist_bone_count,
                    rep.facial_bone_count,
                    rep.max_influences_per_vertex,
                    rep.max_inverse_bind_origin_error_m,
                    stature,
                    rep.error_count(),
                    rep.warning_count(),
                );
                for f in &rep.findings {
                    let sev = match f.severity {
                        ValidationSeverity::Error => "ERROR",
                        ValidationSeverity::Warning => "WARN",
                        ValidationSeverity::Info => "INFO",
                    };
                    println!("       [{sev}] {}: {}", f.code, f.message);
                }
            }
        }
    }

    if total_errors > 0 {
        bail!("Dragon Humanoid Rig validation failed with {total_errors} blocking error(s)");
    }
    Ok(())
}
