use anyhow::{bail, Context, Result};
use serde::Serialize;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Instant;

#[derive(Debug, Serialize)]
struct FbxRecord {
    path: String,
    bytes: u64,
    format: &'static str,
    version: Option<u32>,
    status: &'static str,
    asset_class: &'static str,
    clip_name: Option<String>,
    transform_nodes: usize,
    limb_nodes: usize,
    animated_limb_nodes: usize,
    tracks: usize,
    model_type_counts: BTreeMap<String, usize>,
    keyed_model_type_counts: BTreeMap<String, usize>,
    tracks_with_multiple_samples: usize,
    tracks_with_transform_change: usize,
    keyframes: usize,
    rotation_order_counts: BTreeMap<u32, usize>,
    unsupported_rotation_order_nodes: usize,
    source_duration_s: Option<f32>,
    estimated_fps: Option<f32>,
    has_root_motion: Option<bool>,
    elapsed_ms: u64,
    error: Option<String>,
}

#[derive(Debug, Serialize)]
struct Inventory {
    source_root: String,
    files_scanned: usize,
    status_counts: BTreeMap<String, usize>,
    version_counts: BTreeMap<String, usize>,
    files: Vec<FbxRecord>,
}

fn has_temporal_clip(
    track_count: usize,
    multi_sample_tracks: usize,
    moving_tracks: usize,
    span_s: f32,
) -> bool {
    track_count > 0 && multi_sample_tracks > 0 && moving_tracks > 0 && span_s > 0.001
}

fn collect_fbx_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    for entry in fs::read_dir(dir).with_context(|| format!("Reading {}", dir.display()))? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let path = entry.path();
        if ty.is_dir() {
            collect_fbx_files(&path, out)?;
        } else if ty.is_file()
            && path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("fbx"))
        {
            out.push(path);
        }
    }
    Ok(())
}

fn inspect_file(root: &Path, path: &Path) -> Result<FbxRecord> {
    let relative = path
        .strip_prefix(root)
        .context("FBX escaped the selected source root")?
        .to_string_lossy()
        .replace('\\', "/");
    let bytes = fs::metadata(path)?.len();
    let mut file = File::open(path)?;
    let mut header = [0u8; 27];
    let header_len = file.read(&mut header)?;
    let binary = header_len == header.len() && header.starts_with(b"Kaydara FBX Binary");
    if !binary {
        return Ok(FbxRecord {
            path: relative,
            bytes,
            format: "ascii_or_unknown",
            version: None,
            status: "not_binary_fbx",
            asset_class: "unclassified",
            clip_name: None,
            transform_nodes: 0,
            limb_nodes: 0,
            animated_limb_nodes: 0,
            tracks: 0,
            model_type_counts: BTreeMap::new(),
            keyed_model_type_counts: BTreeMap::new(),
            tracks_with_multiple_samples: 0,
            tracks_with_transform_change: 0,
            keyframes: 0,
            rotation_order_counts: BTreeMap::new(),
            unsupported_rotation_order_nodes: 0,
            source_duration_s: None,
            estimated_fps: None,
            has_root_motion: None,
            elapsed_ms: 0,
            error: None,
        });
    }

    let version = u32::from_le_bytes(header[23..27].try_into().unwrap());
    let started = Instant::now();
    match engine_assets::fbx_binary_anim::import_binary_fbx_animation(path, None, None) {
        Ok((skeleton, clip, report)) => {
            let has_keyed_curves = report.animated_tracks > 0 && !clip.tracks.is_empty();
            let has_clip = has_temporal_clip(
                clip.tracks.len(),
                report.tracks_with_multiple_samples,
                report.tracks_with_transform_change,
                report.source_duration_s,
            );
            let has_mesh = report.model_type_counts.contains_key("Mesh");
            let has_limb = report.model_type_counts.contains_key("LimbNode");
            let (status, asset_class) = if has_clip {
                let class = if has_mesh {
                    "animated_model_or_scene"
                } else if has_limb {
                    "animation_only_skeleton"
                } else {
                    "animated_transform_scene"
                };
                ("animation_clip_parsed", class)
            } else if has_keyed_curves {
                ("pose_or_static_curves", "rigged_pose_or_static_curves")
            } else if has_mesh {
                ("skeleton_without_animation", "static_model_or_scene")
            } else if !skeleton.bones.is_empty() {
                ("skeleton_without_animation", "transform_scene")
            } else {
                ("no_skeleton_or_animation", "unclassified")
            };
            Ok(FbxRecord {
                path: relative,
                bytes,
                format: "binary_fbx",
                version: Some(version),
                status,
                asset_class,
                clip_name: has_clip.then_some(clip.name),
                transform_nodes: skeleton.bones.len(),
                limb_nodes: report
                    .model_type_counts
                    .get("LimbNode")
                    .copied()
                    .unwrap_or(0),
                animated_limb_nodes: report
                    .keyed_model_type_counts
                    .get("LimbNode")
                    .copied()
                    .unwrap_or(0),
                tracks: report.animated_tracks,
                model_type_counts: report.model_type_counts,
                keyed_model_type_counts: report.keyed_model_type_counts,
                tracks_with_multiple_samples: report.tracks_with_multiple_samples,
                tracks_with_transform_change: report.tracks_with_transform_change,
                keyframes: report.total_keyframes,
                rotation_order_counts: report.rotation_order_counts,
                unsupported_rotation_order_nodes: report.unsupported_rotation_order_nodes,
                source_duration_s: has_keyed_curves.then_some(report.source_duration_s),
                estimated_fps: has_clip.then_some(report.estimated_fps),
                has_root_motion: has_clip.then_some(report.has_root_motion),
                elapsed_ms: started.elapsed().as_millis().min(u128::from(u64::MAX)) as u64,
                error: None,
            })
        }
        Err(error) => Ok(FbxRecord {
            path: relative,
            bytes,
            format: "binary_fbx",
            version: Some(version),
            status: "native_parser_failed",
            asset_class: "unclassified",
            clip_name: None,
            transform_nodes: 0,
            limb_nodes: 0,
            animated_limb_nodes: 0,
            tracks: 0,
            model_type_counts: BTreeMap::new(),
            keyed_model_type_counts: BTreeMap::new(),
            tracks_with_multiple_samples: 0,
            tracks_with_transform_change: 0,
            keyframes: 0,
            rotation_order_counts: BTreeMap::new(),
            unsupported_rotation_order_nodes: 0,
            source_duration_s: None,
            estimated_fps: None,
            has_root_motion: None,
            elapsed_ms: started.elapsed().as_millis().min(u128::from(u64::MAX)) as u64,
            error: Some(format!("{error:#}")),
        }),
    }
}

fn run() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let root = args.next().map(PathBuf::from).context(
        "Usage: cargo run --offline -p engine_assets --bin fbx_animation_inventory -- <fbx-root> <output.json>",
    )?;
    let output = args.next().map(PathBuf::from).context(
        "Usage: cargo run --offline -p engine_assets --bin fbx_animation_inventory -- <fbx-root> <output.json>",
    )?;
    if args.next().is_some() {
        bail!("Unexpected extra argument; pass exactly a source root and output JSON path");
    }
    let root = fs::canonicalize(root).context("Resolving FBX source root")?;
    anyhow::ensure!(root.is_dir(), "FBX source root is not a directory");
    let output = if output.exists() {
        fs::canonicalize(output)?
    } else {
        let parent = output
            .parent()
            .context("Output path needs a parent directory")?;
        fs::canonicalize(parent)?.join(output.file_name().context("Output path needs a filename")?)
    };
    anyhow::ensure!(
        !output.starts_with(&root),
        "Refusing to write an inventory under the read-only source tree"
    );

    let mut paths = Vec::new();
    collect_fbx_files(&root, &mut paths)?;
    paths.sort();
    let mut files = Vec::with_capacity(paths.len());
    for (index, path) in paths.iter().enumerate() {
        let record = inspect_file(&root, path)
            .with_context(|| format!("Inspecting FBX {}", path.display()))?;
        if (index + 1) % 100 == 0 || index + 1 == paths.len() {
            eprintln!("Inspected {} / {} FBX files", index + 1, paths.len());
        }
        files.push(record);
    }

    let mut status_counts = BTreeMap::new();
    let mut version_counts = BTreeMap::new();
    for record in &files {
        *status_counts.entry(record.status.to_string()).or_insert(0) += 1;
        if let Some(version) = record.version {
            *version_counts.entry(version.to_string()).or_insert(0) += 1;
        }
    }
    let inventory = Inventory {
        source_root: root.to_string_lossy().into_owned(),
        files_scanned: files.len(),
        status_counts,
        version_counts,
        files,
    };
    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&output, serde_json::to_vec_pretty(&inventory)?)
        .with_context(|| format!("Writing inventory to {}", output.display()))?;
    eprintln!(
        "Wrote {} FBX records to {}",
        inventory.files_scanned,
        output.display()
    );
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("FBX inventory failed: {error:#}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::has_temporal_clip;

    #[test]
    fn static_single_sample_pose_is_not_classified_as_an_animation_clip() {
        assert!(!has_temporal_clip(119, 0, 0, 0.0));
        assert!(!has_temporal_clip(119, 119, 0, 1.0));
        assert!(has_temporal_clip(119, 119, 118, 1.0));
    }
}
