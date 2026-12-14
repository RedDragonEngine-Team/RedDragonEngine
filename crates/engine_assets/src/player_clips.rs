use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

/// Prefix used in `Content/Data/player_clips.json` to reference a reusable animation
/// from RedDragonEngine's shared Mixamo animation library (`assets/animations/mixamo/`).
pub const ENGINE_MIXAMO_PREFIX: &str = "EngineMixamo";

/// Metadata entry for a reusable animation clip in RedDragonEngine's shared Mixamo library.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineAnimationLibraryEntry {
    pub file_name: String,
    pub relative_ref: String,
    pub category: String,
    pub suggested_tag: String,
    pub looping: bool,
    pub size_bytes: u64,
}

/// Locates RedDragonEngine's shared Mixamo animation library (`assets/animations/mixamo`)
/// from a project `Content` directory, executable directory, or workspace root.
pub fn engine_mixamo_library_dir(content: Option<&Path>) -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(c) = content {
        // Packaged standalone fallback: `Content/Animations/EngineMixamo` or `<base>/assets/animations/mixamo`
        candidates.push(c.join("Animations").join(ENGINE_MIXAMO_PREFIX));
        if let Some(proj_root) = c.parent() {
            candidates.push(proj_root.join("assets/animations/mixamo"));
            // Engine workspace root (`<engine>/projects/<game>/Content` -> `<engine>/assets/animations/mixamo`)
            if let Some(projects_dir) = proj_root.parent() {
                if let Some(engine_root) = projects_dir.parent() {
                    candidates.push(engine_root.join("assets/animations/mixamo"));
                }
            }
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            candidates.push(exe_dir.join("assets/animations/mixamo"));
        }
    }
    candidates.push(PathBuf::from("assets/animations/mixamo"));
    if let Some(ws_root) = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
    {
        candidates.push(ws_root.join("assets/animations/mixamo"));
    }
    candidates.into_iter().find(|p| p.is_dir())
}

/// Classifies a shared Mixamo FBX filename into `(category, suggested_tag, looping)` for
/// zero-code browsing and assignment in Dragon Editor / Character Studio.
pub fn classify_mixamo_clip_name(stem: &str) -> (&'static str, String, bool) {
    let lower = stem.to_ascii_lowercase();
    if lower.contains("guitar") || lower.contains("drum") || lower.contains("sing") {
        let loop_flag = lower.contains("guitar") || lower.contains("drum");
        ("Music & Performance", format!("anim.music.{}", slug(&lower)), loop_flag)
    } else if lower.contains("punch")
        || lower.contains("jab")
        || lower.contains("boxing")
        || lower.contains("elbow")
        || lower.contains("hook")
        || lower.contains("cross_right")
        || lower.contains("uppercut")
    {
        ("Melee — Punches", format!("anim.combat.{}", slug(&lower)), false)
    } else if lower.contains("kick") || lower.contains("takedown") || lower.contains("push") {
        ("Melee — Kicks & Grapples", format!("anim.combat.{}", slug(&lower)), false)
    } else if lower.contains("sword") || lower.contains("attack") || lower.contains("slash") {
        ("Weapon Attacks", format!("anim.weapon.{}", slug(&lower)), false)
    } else if lower.contains("block") {
        ("Defense & Guard", format!("anim.defense.{}", slug(&lower)), true)
    } else if ["hit", "stun", "dying", "death", "get_up", "knockdown", "stagger"]
        .iter().any(|key| lower.contains(key)) {
        let loop_flag = lower.contains("stun");
        ("Hit Reactions & Death", format!("anim.react.{}", slug(&lower)), loop_flag)
    } else if ["_run", "_sprint", "jog", "side step"].iter().any(|key| lower.contains(key)) {
        let looping = !lower.contains("start_") && !lower.contains("stop_") && !lower.contains("side step");
        ("Locomotion & Traversal", format!("anim.loco.{}", slug(&lower)), looping)
    } else if lower.contains("walk")
        || lower.contains("turn")
        || lower.contains("change direction")
        || lower.contains("shimmy")
        || lower.contains("climb")
    {
        let loop_flag = lower.contains("walk") || lower.contains("shimmy") || lower.contains("climb");
        ("Locomotion & Traversal", format!("anim.loco.{}", slug(&lower)), loop_flag)
    } else if ["jump", "roll", "cartwheel", "dodge", "landing", "land_soft"]
        .iter().any(|key| lower.contains(key)) {
        ("Jump, Dodge & Acrobatics", format!("anim.acro.{}", slug(&lower)), false)
    } else if lower.contains("idle") || lower.contains("look") || lower.contains("sit") || lower.contains("stretch") {
        let loop_flag = lower.contains("idle") || lower.contains("sit");
        ("Idle & Ambient", format!("anim.idle.{}", slug(&lower)), loop_flag)
    } else {
        ("Interaction & Emotes", format!("anim.action.{}", slug(&lower)), false)
    }
}

#[test]
fn shared_optional_clips_are_searchable_with_correct_loop_modes() {
    for (stem, group, loops) in [
        ("Local_Salvo_run_sprint", "loco", true),
        ("Local_Salvo_stop_from_run", "loco", false),
        ("Local_Salvo_start_sprint", "loco", false),
        ("Local_MixamoM56_Right Hook", "combat", false),
        ("Local_Salvo_dodge_left", "acro", false),
        ("Local_Salvo_knockdown_fall", "react", false),
    ] {
        let (_, tag, looping) = classify_mixamo_clip_name(stem);
        assert!(tag.starts_with(&format!("anim.{group}.")), "{tag}");
        assert_eq!(looping, loops, "{tag}");
    }
}

fn slug(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_sep = false;
    for ch in s.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
            prev_sep = false;
        } else if !prev_sep && !out.is_empty() {
            out.push('_');
            prev_sep = true;
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    out
}

/// Enumerates all `.fbx` clips available in RedDragonEngine's shared Mixamo animation library.
pub fn list_engine_mixamo_library(content: Option<&Path>) -> Vec<EngineAnimationLibraryEntry> {
    let Some(dir) = engine_mixamo_library_dir(content) else {
        return Vec::new();
    };
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut entries = Vec::new();
    for entry in rd.flatten() {
        let path = entry.path();
        if !path.is_file()
            || !path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("fbx"))
        {
            continue;
        }
        let Some(fname) = path.file_name().and_then(|s| s.to_str()).map(String::from) else {
            continue;
        };
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(&fname);
        let (cat, tag, looping) = classify_mixamo_clip_name(stem);
        let size_bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
        entries.push(EngineAnimationLibraryEntry {
            relative_ref: format!("{ENGINE_MIXAMO_PREFIX}/{fname}"),
            file_name: fname,
            category: cat.to_string(),
            suggested_tag: tag,
            looping,
            size_bytes,
        });
    }
    entries.sort_by(|a, b| a.file_name.cmp(&b.file_name));
    entries
}

/// Resolves a validated relative clip path (`rel`) either inside `content/Animations/`
/// or, when prefixed with `EngineMixamo/`, inside the shared engine Mixamo library.
pub fn resolve_clip_source(content: &Path, rel: &Path) -> Result<PathBuf, String> {
    if !rel.components().all(|c| matches!(c, Component::Normal(_)))
        || !rel
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("fbx"))
    {
        return Err(format!("Invalid animation path {}", rel.display()));
    }
    let mut comps = rel.components();
    if let Some(Component::Normal(first)) = comps.next() {
        if first.to_string_lossy().eq_ignore_ascii_case(ENGINE_MIXAMO_PREFIX) {
            let sub: PathBuf = comps.collect();
            if sub.as_os_str().is_empty() {
                return Err(format!("Missing clip filename in {}", rel.display()));
            }
            // 1) Check project/packaged `Content/Animations/EngineMixamo/<sub_path>` first
            let local_pkg = content.join("Animations").join(ENGINE_MIXAMO_PREFIX);
            if local_pkg.is_dir() {
                if let Ok(root) = local_pkg.canonicalize() {
                    if let Ok(file) = root.join(&sub).canonicalize() {
                        if file.starts_with(&root) && file.is_file() {
                            return Ok(file);
                        }
                    }
                }
            }
            // 2) Resolve from shared RedDragonEngine `assets/animations/mixamo/` library
            if let Some(lib_dir) = engine_mixamo_library_dir(Some(content)) {
                let root = lib_dir
                    .canonicalize()
                    .map_err(|e| format!("{}: {e}", lib_dir.display()))?;
                let file = root
                    .join(&sub)
                    .canonicalize()
                    .map_err(|e| format!("{}: {e}", rel.display()))?;
                if file.starts_with(&root) && file.is_file() {
                    return Ok(file);
                }
            }
            return Err(format!(
                "Shared EngineMixamo clip not found: {}",
                rel.display()
            ));
        }
    }

    let root = content
        .join("Animations")
        .canonicalize()
        .map_err(|e| e.to_string())?;
    let file = root
        .join(rel)
        .canonicalize()
        .map_err(|e| format!("{}: {e}", rel.display()))?;
    if !file.starts_with(&root) || !file.is_file() {
        return Err(format!("Invalid animation source {}", rel.display()));
    }
    Ok(file)
}

/// Only explicitly selected clips may cross the editor/runtime package boundary.
/// Supports both project-local `Content/Animations/...` clips and shared `EngineMixamo/...` library clips!
pub fn selected(content: &Path) -> Result<BTreeMap<String, PathBuf>, String> {
    let clips = declared(content)?;
    for path in clips.values() {
        resolve_clip_source(content, path)?;
    }
    Ok(clips)
}

/// Certification profile distinguishing full-asset packaging from standby-aware headless runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ClipCertificationProfile {
    FullAssetProfile,
    AvailableAssetProfile,
    StandbyFeatureProfile,
}

/// Structured audit of `player_clips.json` separating available, standby, and mandatory-missing clips.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct ClipAuditReport {
    pub total_declared: usize,
    pub available_tags: Vec<String>,
    pub standby_tags: Vec<(String, String)>,
    pub missing_mandatory_tags: Vec<(String, String)>,
}

/// Returns `true` for M56 Mixamo clips that are tracked in standby when absent on a second workstation.
pub fn is_standby_m56_rel_path(rel: &Path) -> bool {
    rel.components()
        .next()
        .and_then(|c| c.as_os_str().to_str())
        .is_some_and(|first| first.eq_ignore_ascii_case("MixamoM56"))
}

/// Audits all declared clips in `content/Data/player_clips.json` without failing on standby M56 clips.
pub fn audit_clips(content: &Path, profile: ClipCertificationProfile) -> Result<ClipAuditReport, String> {
    let clips = declared(content)?;
    let mut rep = ClipAuditReport {
        total_declared: clips.len(),
        ..Default::default()
    };
    for (tag, rel) in clips {
        match resolve_clip_source(content, &rel) {
            Ok(_) => rep.available_tags.push(tag),
            Err(err) => {
                if profile != ClipCertificationProfile::FullAssetProfile && is_standby_m56_rel_path(&rel) {
                    rep.standby_tags.push((tag, rel.display().to_string()));
                } else {
                    rep.missing_mandatory_tags.push((tag, format!("{}: {err}", rel.display())));
                }
            }
        }
    }
    Ok(rep)
}

/// Read declarations independently of file availability. Consumers must resolve
/// each path before opening it. Packaging still uses the strict selected() API.
pub fn declared(content: &Path) -> Result<BTreeMap<String, PathBuf>, String> {
    let manifest = content.join("Data/player_clips.json");
    if !manifest.exists() {
        return Ok(BTreeMap::new());
    }
    let bytes = std::fs::read(&manifest).map_err(|e| e.to_string())?;
    let clips: BTreeMap<String, PathBuf> =
        serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", manifest.display()))?;
    for (tag, path) in &clips {
        if tag.trim().is_empty() {
            return Err(format!("Empty animation tag for {}", path.display()));
        }
        if !path.components().all(|c| matches!(c, Component::Normal(_)))
            || !path.extension().is_some_and(|s| s.eq_ignore_ascii_case("fbx"))
        {
            return Err(format!("Invalid animation path {}", path.display()));
        }
    }
    Ok(clips)
}

#[test]
fn missing_clip_does_not_discard_valid_peers_or_allow_incomplete_packages() {
    let root = std::env::temp_dir().join(format!("rde-clips-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    std::fs::create_dir(root.join("Data")).unwrap();
    std::fs::create_dir(root.join("Animations")).unwrap();
    let file = root.join("Data/player_clips.json");
    let idle = root.join("Animations/idle.fbx");
    std::fs::write(&idle, b"fixture").unwrap();
    std::fs::write(&file, r#"{"Idle":"idle.fbx","Emote":"missing.fbx"}"#).unwrap();
    let clips = declared(&root).unwrap();
    assert!(resolve_clip_source(&root, &clips["Idle"]).is_ok());
    assert!(resolve_clip_source(&root, &clips["Emote"]).is_err());
    assert!(selected(&root).is_err());
    std::fs::write(&file, r#"{"Idle":"../outside.fbx"}"#).unwrap();
    assert!(declared(&root).is_err());
    std::fs::remove_file(file).unwrap();
    std::fs::remove_file(idle).unwrap();
    std::fs::remove_dir(root.join("Data")).unwrap();
    std::fs::remove_dir(root.join("Animations")).unwrap();
    std::fs::remove_dir(root).unwrap();
}
