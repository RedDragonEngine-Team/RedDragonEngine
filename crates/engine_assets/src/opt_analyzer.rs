//! Automatic Optimization Analyzer, Screen-Space Error LOD & HLOD Cluster Planner (`engine_assets::opt_analyzer`).
//!
//! Covers §29–§30, §61:
//! - Screen-space projected coverage LOD selection with hysteresis (replaces naive fixed-distance-only switching)
//! - Spatial HLOD Cluster Planner grouping distant static props into merged proxy clusters
//! - Non-destructive `OptimizationAnalyzer` identifying oversized textures, missing mipmaps, missing LODs,
//!   high-poly meshes, duplicate content hashes, and unreferenced assets with severity & measured cost

use engine_core::asset_governance::AssetCatalog;
use engine_core::mesh::MeshData;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

// ============================================================================
// 1. SCREEN-SPACE COVERAGE LOD SELECTOR WITH HYSTERESIS (§29)
// ============================================================================

/// Selects LOD index (`0..=max_lod`) based on projected vertical screen fraction (0.0..1.0)
/// derived from bounding sphere radius, distance, and camera vertical FOV, with ±12% hysteresis.
pub fn select_lod_by_screen_coverage(
    bounding_radius_m: f32,
    distance_m: f32,
    fov_y_deg: f32,
    thresholds: &[f32], // Descending screen fraction thresholds e.g. [0.45, 0.20, 0.08]
    current_lod: usize,
) -> usize {
    if thresholds.is_empty() {
        return 0;
    }
    let half_tan = (fov_y_deg.clamp(10.0, 150.0).to_radians() * 0.5)
        .tan()
        .max(0.01);
    let projected_fraction =
        (bounding_radius_m.max(0.01) / (distance_m.max(0.05) * half_tan)).clamp(0.0, 2.0);

    let mut desired = thresholds.len();
    for (i, &thr) in thresholds.iter().enumerate() {
        if projected_fraction >= thr {
            desired = i;
            break;
        }
    }

    // Apply ±12% hysteresis around the active threshold to prevent LOD popping
    if desired != current_lod && current_lod <= thresholds.len() {
        let boundary = if desired > current_lod {
            thresholds.get(current_lod).copied().unwrap_or(0.0) * 0.88
        } else {
            thresholds.get(desired).copied().unwrap_or(1.0) * 1.12
        };
        if (desired > current_lod && projected_fraction > boundary)
            || (desired < current_lod && projected_fraction < boundary)
        {
            return current_lod;
        }
    }
    desired
}

// ============================================================================
// 2. HIERARCHICAL LOD (HLOD) SPATIAL CLUSTER PLANNER (§30)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HlodStaticItem {
    pub entity_id: u64,
    pub position: [f32; 3],
    pub triangle_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HlodCluster {
    pub cell: (i32, i32),
    pub entity_ids: Vec<u64>,
    pub total_triangles: usize,
    pub estimated_draw_calls_saved: usize,
}

/// Groups static scene objects into spatial HLOD clusters (`cluster_size_m`) for proxy baking & draw-call reduction.
pub fn build_hlod_clusters(
    items: &[HlodStaticItem],
    cluster_size_m: f32,
    min_items: usize,
) -> Vec<HlodCluster> {
    let size = cluster_size_m.max(10.0);
    let mut buckets: BTreeMap<(i32, i32), Vec<&HlodStaticItem>> = BTreeMap::new();
    for it in items {
        let cx = (it.position[0] / size).floor() as i32;
        let cz = (it.position[2] / size).floor() as i32;
        buckets.entry((cx, cz)).or_default().push(it);
    }

    buckets
        .into_iter()
        .filter(|(_, list)| list.len() >= min_items.max(2))
        .map(|(cell, list)| {
            let total_triangles: usize = list.iter().map(|i| i.triangle_count).sum();
            let count = list.len();
            HlodCluster {
                cell,
                entity_ids: list.into_iter().map(|i| i.entity_id).collect(),
                total_triangles,
                estimated_draw_calls_saved: count.saturating_sub(1),
            }
        })
        .collect()
}

// ============================================================================
// 3. AUTOMATIC OPTIMIZATION ANALYZER (§61)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FindingSeverity {
    Info,
    Warning,
    Critical,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OptimizationFinding {
    pub asset_or_target: String,
    pub category: String,
    pub severity: FindingSeverity,
    pub measured_cost: String,
    pub recommendation: String,
    pub quality_risk: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TextureAuditInput {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub mip_count: u32,
    pub is_compressed_bcn: bool,
}

/// Non-destructive analyzer inspecting meshes, textures & catalog for concrete optimization opportunities (§61).
pub fn run_optimization_analyzer(
    meshes: &[&MeshData],
    textures: &[TextureAuditInput],
    catalog: Option<&AssetCatalog>,
) -> Vec<OptimizationFinding> {
    let mut findings = Vec::new();

    for m in meshes {
        let tris = m.triangle_count();
        if tris >= 5_000 && m.lod_meshes.is_empty() {
            findings.push(OptimizationFinding {
                asset_or_target: m.name.clone(),
                category: "MissingLOD".into(),
                severity: if tris >= 25_000 { FindingSeverity::Critical } else { FindingSeverity::Warning },
                measured_cost: format!("{} triangles with 0 LODs", tris),
                recommendation: "Run mesh_opt::generate_qem_lods() to generate 2–3 attribute-preserving QEM LODs".into(),
                quality_risk: "Low (LockBorder preserves silhouettes)".into(),
            });
        }
    }

    for t in textures {
        let max_dim = t.width.max(t.height);
        if max_dim >= 4096 {
            findings.push(OptimizationFinding {
                asset_or_target: t.name.clone(),
                category: "OversizedTexture".into(),
                severity: FindingSeverity::Warning,
                measured_cost: format!("{}x{} ({} mips)", t.width, t.height, t.mip_count),
                recommendation: "Downscale to 2048x2048 or enable mip streaming unless hero asset"
                    .into(),
                quality_risk: "Low at normal viewing distances".into(),
            });
        }
        if max_dim >= 128 && t.mip_count <= 1 {
            findings.push(OptimizationFinding {
                asset_or_target: t.name.clone(),
                category: "MissingMipmaps".into(),
                severity: FindingSeverity::Critical,
                measured_cost: format!(
                    "{}x{} with only {} mip level(s)",
                    t.width, t.height, t.mip_count
                ),
                recommendation:
                    "Generate full mipmap chain to prevent texture aliasing & VRAM cache thrashing"
                        .into(),
                quality_risk: "None (improves visual stability)".into(),
            });
        }
        if max_dim >= 256 && !t.is_compressed_bcn {
            findings.push(OptimizationFinding {
                asset_or_target: t.name.clone(),
                category: "UncompressedTexture".into(),
                severity: FindingSeverity::Warning,
                measured_cost: format!(
                    "Uncompressed RGBA8 (~{:.1} MB)",
                    (t.width as f64 * t.height as f64 * 4.0) / 1_048_576.0
                ),
                recommendation: "Cook to BC1/BC4/BC5 (.etex) for 75%–87.5% VRAM reduction".into(),
                quality_risk: "Minimal with sRGB/Normal-aware BCn compression".into(),
            });
        }
    }

    if let Some(cat) = catalog {
        let orphans = cat.find_orphan_assets();
        if !orphans.is_empty() {
            findings.push(OptimizationFinding {
                asset_or_target: "AssetCatalog".into(),
                category: "OrphanAssets".into(),
                severity: FindingSeverity::Info,
                measured_cost: format!("{} unreferenced assets in catalog", orphans.len()),
                recommendation: "Review and strip unused assets during shipping cooking".into(),
                quality_risk: "None (verify dynamic Blueprint/script references first)".into(),
            });
        }
        // Detect duplicate content hashes across different logical paths
        let mut by_hash: HashMap<&str, usize> = HashMap::new();
        for rec in cat.query(&engine_core::asset_governance::AssetQuery {
            limit: 10_000,
            ..Default::default()
        }) {
            *by_hash.entry(rec.content_hash_hex.as_str()).or_insert(0) += 1;
        }
        let dup_groups = by_hash.values().filter(|&&c| c > 1).count();
        if dup_groups > 0 {
            findings.push(OptimizationFinding {
                asset_or_target: "AssetCatalog".into(),
                category: "DuplicateContentHash".into(),
                severity: FindingSeverity::Warning,
                measured_cost: format!("{} duplicate content hash group(s)", dup_groups),
                recommendation:
                    "Consolidate duplicate assets via Redirectors to reduce RAM/VRAM & package size"
                        .into(),
                quality_risk: "None (identical content)".into(),
            });
        }
    }

    let _ = Vec3::ZERO; // keep glam linked cleanly
    findings
}

// ============================================================================
// 4. MANDATO 31 WS22 — GUIDED ASSET IMPORT PRESETS, AUTOMATED MESHLET / LOD /
//    IMPOSTOR PLANNER & INCREMENTAL DDC FINGERPRINT
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GuidedImportPreset {
    PhotorealArchitecture,
    SkeletalCharacter,
    AlphaMaskedFoliage,
    StylizedAnime,
    HeroVehicle,
    LargeTerrain,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GuidedImportExecutionPlan {
    pub preset: GuidedImportPreset,
    pub generate_meshlets: bool,
    pub qem_lod_levels: u8,
    pub bake_octahedral_impostor: bool,
    pub enable_virtual_texturing: bool,
    pub recommended_bcn_format: &'static str,
    pub max_texture_resolution: u32,
    pub auto_repair_normals_tangents_uvs: bool,
    pub validate_skeleton_weights: bool,
    pub incremental_ddc_key_hex: String,
}

impl GuidedImportPreset {
    pub const ALL: [Self; 6] = [
        Self::PhotorealArchitecture,
        Self::SkeletalCharacter,
        Self::AlphaMaskedFoliage,
        Self::StylizedAnime,
        Self::HeroVehicle,
        Self::LargeTerrain,
    ];

    /// Builds a deterministic, guided import & cooking plan with incremental `blake3` DDC key (`WS22`).
    pub fn build_plan(
        self,
        asset_name: &str,
        source_triangles: usize,
        max_tex_dim: u32,
    ) -> GuidedImportExecutionPlan {
        let (meshlets, lods, impostor, vt, bcn, cap_res, skel) = match self {
            Self::PhotorealArchitecture => (
                true,
                4,
                source_triangles >= 15_000,
                max_tex_dim >= 4096,
                "BC7_SRGB + BC5_NORMAL",
                4096,
                false,
            ),
            Self::SkeletalCharacter => (
                true,
                4,
                false,
                max_tex_dim >= 4096,
                "BC7_SRGB + BC5_MICRO_NORMAL",
                4096,
                true,
            ),
            Self::AlphaMaskedFoliage => {
                (true, 4, true, false, "BC7_ALPHA_COVERAGE_MIPS", 2048, false)
            }
            Self::StylizedAnime => (true, 3, false, false, "BC7_CRISP_RAMP_SDF", 2048, true),
            Self::HeroVehicle => (
                true,
                4,
                true,
                max_tex_dim >= 4096,
                "BC7_CLEARCOAT + BC5_FLAKES",
                4096,
                false,
            ),
            Self::LargeTerrain => (true, 5, false, true, "RVT_BC7_BC5_STREAMED", 8192, false),
        };
        let key_payload = format!("{self:?}:{asset_name}:{source_triangles}:{max_tex_dim}:v31");
        let ddc_hex = blake3::hash(key_payload.as_bytes()).to_hex()[..24].to_string();
        GuidedImportExecutionPlan {
            preset: self,
            generate_meshlets: meshlets,
            qem_lod_levels: lods,
            bake_octahedral_impostor: impostor,
            enable_virtual_texturing: vt,
            recommended_bcn_format: bcn,
            max_texture_resolution: max_tex_dim.min(cap_res).max(256),
            auto_repair_normals_tangents_uvs: true,
            validate_skeleton_weights: skel,
            incremental_ddc_key_hex: ddc_hex,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_screen_space_lod_with_hysteresis_and_hlod_clusters() {
        let thresholds = [0.40, 0.15, 0.05];
        // Close object (r=2m, d=3m, fov=60) -> high screen coverage -> LOD 0
        assert_eq!(
            select_lod_by_screen_coverage(2.0, 3.0, 60.0, &thresholds, 0),
            0
        );
        // Very far object (r=1m, d=200m) -> tiny coverage -> LOD 3
        assert_eq!(
            select_lod_by_screen_coverage(1.0, 200.0, 60.0, &thresholds, 0),
            3
        );

        let items = vec![
            HlodStaticItem {
                entity_id: 1,
                position: [10.0, 0.0, 10.0],
                triangle_count: 1200,
            },
            HlodStaticItem {
                entity_id: 2,
                position: [18.0, 0.0, 15.0],
                triangle_count: 800,
            },
            HlodStaticItem {
                entity_id: 3,
                position: [22.0, 0.0, 12.0],
                triangle_count: 500,
            },
            HlodStaticItem {
                entity_id: 4,
                position: [500.0, 0.0, 500.0],
                triangle_count: 1000,
            },
        ];
        let clusters = build_hlod_clusters(&items, 50.0, 2);
        assert_eq!(clusters.len(), 1);
        assert_eq!(clusters[0].entity_ids.len(), 3);
        assert_eq!(clusters[0].estimated_draw_calls_saved, 2);
    }

    #[test]
    fn test_optimization_analyzer_detects_missing_lods_mips_and_uncompressed_textures() {
        let high_poly = MeshData::sphere(1.0, 64, 64); // > 8000 tris, 0 LODs
        let texs = vec![TextureAuditInput {
            name: "T_HeroWall_4K.png".into(),
            width: 4096,
            height: 4096,
            mip_count: 1,
            is_compressed_bcn: false,
        }];
        let findings = run_optimization_analyzer(&[&high_poly], &texs, None);
        assert!(findings.iter().any(|f| f.category == "MissingLOD"));
        assert!(findings.iter().any(|f| f.category == "OversizedTexture"));
        assert!(findings.iter().any(|f| f.category == "MissingMipmaps"));
        assert!(findings.iter().any(|f| f.category == "UncompressedTexture"));

        // Mandato 31 WS22: Guided import presets & deterministic incremental DDC key
        for preset in GuidedImportPreset::ALL {
            let p1 = preset.build_plan("SM_CathedralArch", 48_000, 4096);
            let p2 = preset.build_plan("SM_CathedralArch", 48_000, 4096);
            assert_eq!(p1.incremental_ddc_key_hex, p2.incremental_ddc_key_hex);
            assert!(p1.generate_meshlets && p1.qem_lod_levels >= 3);
        }
    }
}
