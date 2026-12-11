//! Content Packs, Unified Package Manager, Asset Processing Graph & Incremental Cooking (`engine_assets::content_packs`).
//!
//! Features:
//! - `ContentPackManifest`: versioned, checksum-verified (`blake3`), license-tracked asset bundles (strictly non-executable)
//! - `PackageManager`: reuses `engine_core::plugin_sdk::resolve_plugins` for SemVer dependency & conflict resolution,
//!   deterministic `PackageLockfile`, shared local cache, and per-project asset override isolation
//! - `AssetProcessingGraph` (DAG): composable asset pipeline stages with content-addressable DDC keys
//! - `CookManifest` & `CookDiff`: platform-aware incremental cooking & patch delta computation

use crate::cooked::cook_mesh_to_bytes;
use crate::interchange::{
    analyze_mesh, normalize_mesh_coordinates, repair_mesh_with_report,
    validate_archive_entry_limits, validate_safe_relative_path, AssetSecurityPolicy,
    CoordinateSystem, LinearUnit,
};
use crate::mesh_opt::{generate_qem_lods, optimize_mesh_topology};
use anyhow::{bail, Result};
use engine_core::asset_governance::{
    AssetCatalog, AssetGuid, AssetRecord, AssetTypeId, LicenseInfo,
};
use engine_core::mesh::MeshData;
use engine_core::plugin_sdk::{
    resolve_plugins, PluginCategory, PluginDependency, PluginDescriptor, SemVer,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// Target runtime platform for cooking & DDC key derivation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CookTargetPlatform {
    WindowsVulkan,
    LinuxVulkan,
    MacOsMetal,
    AndroidVulkan,
    WebWasm,
}

impl CookTargetPlatform {
    pub fn tag(self) -> &'static str {
        match self {
            Self::WindowsVulkan => "win64-vulkan",
            Self::LinuxVulkan => "linux64-vulkan",
            Self::MacOsMetal => "macos-metal",
            Self::AndroidVulkan => "android-arm64",
            Self::WebWasm => "wasm32-webgpu",
        }
    }
}

/// Asset entry inside a `ContentPackManifest`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContentPackAssetEntry {
    pub relative_path: String,
    pub logical_path: String,
    pub asset_type: AssetTypeId,
    pub content_hash_hex: String,
    pub compressed_bytes: u64,
    pub uncompressed_bytes: u64,
    pub tags: Vec<String>,
}

/// Self-describing, checksum-verified Content Pack (never executes arbitrary code on install).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContentPackManifest {
    pub id: String,
    pub display_name: String,
    pub version: SemVer,
    pub author: String,
    pub license: LicenseInfo,
    pub provenance_uri: String,
    pub required_packs: Vec<PluginDependency>,
    pub optional_plugins: Vec<String>,
    pub assets: Vec<ContentPackAssetEntry>,
    pub manifest_checksum_hex: String,
}

impl ContentPackManifest {
    /// Computes deterministic `blake3` checksum over pack identity, version, license, and asset entries.
    pub fn compute_checksum(&self) -> String {
        let mut hasher = blake3::Hasher::new();
        hasher.update(b"RDE_CONTENT_PACK_V1");
        hasher.update(self.id.as_bytes());
        hasher.update(
            format!(
                "{}.{}.{}",
                self.version.major, self.version.minor, self.version.patch
            )
            .as_bytes(),
        );
        hasher.update(self.license.spdx_id.as_bytes());
        for a in &self.assets {
            hasher.update(a.relative_path.as_bytes());
            hasher.update(a.content_hash_hex.as_bytes());
            hasher.update(&a.uncompressed_bytes.to_le_bytes());
        }
        blake3::Hash::from(*hasher.finalize().as_bytes())
            .to_hex()
            .to_string()
    }

    pub fn finalize_checksum(&mut self) {
        self.manifest_checksum_hex = self.compute_checksum();
    }

    /// Validates checksum integrity and security limits on every entry (no traversal, no bombs, no executables).
    pub fn validate(&self, policy: &AssetSecurityPolicy) -> Result<()> {
        let expected = self.compute_checksum();
        if self.manifest_checksum_hex != expected {
            bail!(
                "Content pack '{}' failed checksum verification (expected {}, got {})",
                self.id,
                expected,
                self.manifest_checksum_hex
            );
        }
        for entry in &self.assets {
            validate_archive_entry_limits(
                &entry.relative_path,
                entry.compressed_bytes,
                entry.uncompressed_bytes,
                policy,
            )?;
        }
        Ok(())
    }

    fn to_plugin_descriptor_proxy(&self) -> PluginDescriptor {
        let mut desc = PluginDescriptor::minimal(
            self.id.clone(),
            self.display_name.clone(),
            PluginCategory::Content,
        );
        desc.author = self.author.clone();
        desc.version = self.version;
        desc.license = self.license.spdx_id.clone();
        desc.dependencies = self.required_packs.clone();
        desc.capabilities_provided = vec!["content.pack".into()];
        desc.checksum_blake3 = Some(self.manifest_checksum_hex.clone());
        desc
    }
}

/// Reproducible lockfile pinned to exact pack versions and checksums.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PackageLockfile {
    pub schema_version: u32,
    pub resolved_packs: BTreeMap<String, LockedPackEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LockedPackEntry {
    pub version: SemVer,
    pub checksum_hex: String,
    pub license_spdx: String,
}

/// Project-scoped workspace mounting shared Content Packs with isolated local overrides.
#[derive(Debug, Clone, Default)]
pub struct ProjectContentMount {
    pub project_id: String,
    pub mounted_packs: Vec<String>,
    /// Local overrides (`logical_path -> overriding AssetRecord`) that never mutate the shared pack cache.
    pub local_overrides: HashMap<String, AssetRecord>,
    pub catalog: AssetCatalog,
}

/// Unified Content Pack & Package Manager backed by a shared deduplicated cache and `plugin_sdk` SemVer resolver.
#[derive(Debug, Default)]
pub struct PackageManager {
    shared_cache: BTreeMap<String, ContentPackManifest>,
    security_policy: AssetSecurityPolicy,
}

impl PackageManager {
    pub fn new(security_policy: AssetSecurityPolicy) -> Self {
        Self {
            shared_cache: BTreeMap::new(),
            security_policy,
        }
    }

    /// Registers a Content Pack into the shared local cache after verifying checksum & security rules.
    pub fn install_to_shared_cache(&mut self, pack: ContentPackManifest) -> Result<()> {
        pack.validate(&self.security_policy)?;
        self.shared_cache.insert(pack.id.clone(), pack);
        Ok(())
    }

    pub fn cached_pack_count(&self) -> usize {
        self.shared_cache.len()
    }

    /// Resolves dependencies via `engine_core::plugin_sdk::resolve_plugins`, mounts requested packs into a
    /// project's isolated `ProjectContentMount`, and returns a deterministic `PackageLockfile`.
    pub fn mount_for_project(
        &self,
        project_id: impl Into<String>,
        requested_pack_ids: &[&str],
    ) -> Result<(ProjectContentMount, PackageLockfile)> {
        let mut manifests = Vec::new();
        for id in requested_pack_ids {
            let pack = self.shared_cache.get(*id).ok_or_else(|| {
                anyhow::anyhow!("Requested Content Pack '{}' not found in shared cache", id)
            })?;
            manifests.push(pack.to_plugin_descriptor_proxy());
            // Also include transitive required packs if present in cache
            for dep in &pack.required_packs {
                if !manifests.iter().any(|m| m.id == dep.plugin_id) {
                    if let Some(dep_pack) = self.shared_cache.get(&dep.plugin_id) {
                        manifests.push(dep_pack.to_plugin_descriptor_proxy());
                    }
                }
            }
        }

        let plan = resolve_plugins(&manifests, SemVer::new(0, 1, 0), "windows")
            .map_err(|e| anyhow::anyhow!("Content Pack dependency resolution failed: {}", e))?;

        let project_id = project_id.into();
        let mut mount = ProjectContentMount {
            project_id: project_id.clone(),
            mounted_packs: plan.load_order.clone(),
            local_overrides: HashMap::new(),
            catalog: AssetCatalog::default(),
        };
        let mut lockfile = PackageLockfile {
            schema_version: 1,
            resolved_packs: BTreeMap::new(),
        };

        for pack_id in &plan.load_order {
            if let Some(pack) = self.shared_cache.get(pack_id) {
                lockfile.resolved_packs.insert(
                    pack.id.clone(),
                    LockedPackEntry {
                        version: pack.version,
                        checksum_hex: pack.manifest_checksum_hex.clone(),
                        license_spdx: pack.license.spdx_id.clone(),
                    },
                );
                for entry in &pack.assets {
                    let guid = AssetGuid::deterministic(&pack.id, &entry.logical_path);
                    mount.catalog.register(AssetRecord {
                        guid,
                        logical_path: entry.logical_path.clone(),
                        source_path: Some(entry.relative_path.clone()),
                        asset_type: entry.asset_type.clone(),
                        content_hash_hex: entry.content_hash_hex.clone(),
                        version: pack.version.major,
                        estimated_memory_bytes: entry.uncompressed_bytes,
                        tags: entry.tags.clone(),
                        dependencies: Vec::new(),
                        license: pack.license.clone(),
                        package_id: Some(pack.id.clone()),
                    });
                }
            }
        }

        Ok((mount, lockfile))
    }

    /// Applies a project-local asset override without touching the shared cache or any other project.
    pub fn apply_project_override(mount: &mut ProjectContentMount, override_record: AssetRecord) {
        mount.local_overrides.insert(
            override_record.logical_path.clone(),
            override_record.clone(),
        );
        mount.catalog.register(override_record);
    }
}

/// Deterministic content-addressable Derived Data Cache (DDC) key.
pub fn compute_ddc_key(
    source_hash_hex: &str,
    pipeline_version: u32,
    platform: CookTargetPlatform,
    settings_salt: &str,
) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"RDE_DDC_KEY_V1");
    hasher.update(source_hash_hex.as_bytes());
    hasher.update(&pipeline_version.to_le_bytes());
    hasher.update(platform.tag().as_bytes());
    hasher.update(settings_salt.as_bytes());
    blake3::Hash::from(*hasher.finalize().as_bytes())
        .to_hex()
        .to_string()
}

/// Configurable stage in the Asset Processing Graph (DAG).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ProcessingStage {
    NormalizeCoordinates {
        src_coords: CoordinateSystem,
        src_unit: LinearUnit,
    },
    ValidateAndRepair,
    OptimizeTopology,
    GenerateQemLods {
        levels: Vec<(f32, f32)>,
    },
    CookBinaryEmesh,
}

/// Result of running an `AssetProcessingGraph` over a source mesh.
#[derive(Debug, Clone)]
pub struct ProcessingGraphOutput {
    pub ddc_key: String,
    pub stages_executed: Vec<String>,
    pub cooked_bytes: Option<Vec<u8>>,
    pub final_triangle_count: usize,
    pub lod_count: usize,
    pub warnings: Vec<String>,
}

/// Deterministic, composable Asset Processing Graph (DAG) for mesh ingestion & cooking.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssetProcessingGraph {
    pub pipeline_version: u32,
    pub target_platform: CookTargetPlatform,
    pub stages: Vec<ProcessingStage>,
}

impl AssetProcessingGraph {
    pub fn default_mesh_pipeline(target_platform: CookTargetPlatform) -> Self {
        Self {
            pipeline_version: 1,
            target_platform,
            stages: vec![
                ProcessingStage::NormalizeCoordinates {
                    src_coords: CoordinateSystem::RightHandedYUp,
                    src_unit: LinearUnit::Meters,
                },
                ProcessingStage::ValidateAndRepair,
                ProcessingStage::OptimizeTopology,
                ProcessingStage::GenerateQemLods {
                    levels: vec![(15.0, 0.5), (35.0, 0.25)],
                },
                ProcessingStage::CookBinaryEmesh,
            ],
        }
    }

    pub fn execute_on_mesh(
        &self,
        mesh: &mut MeshData,
        source_hash_hex: &str,
    ) -> Result<ProcessingGraphOutput> {
        let settings_salt = serde_json::to_string(&self.stages).unwrap_or_default();
        let ddc_key = compute_ddc_key(
            source_hash_hex,
            self.pipeline_version,
            self.target_platform,
            &settings_salt,
        );

        let mut stages_executed = Vec::new();
        let mut cooked_bytes = None;
        let mut warnings = Vec::new();

        for stage in &self.stages {
            match stage {
                ProcessingStage::NormalizeCoordinates {
                    src_coords,
                    src_unit,
                } => {
                    normalize_mesh_coordinates(mesh, *src_coords, *src_unit);
                    stages_executed.push("NormalizeCoordinates".into());
                }
                ProcessingStage::ValidateAndRepair => {
                    let pre = analyze_mesh(mesh);
                    if !pre.is_valid()
                        || pre.zero_length_normals > 0
                        || pre.degenerate_triangles > 0
                    {
                        let rep = repair_mesh_with_report(mesh, false);
                        warnings.push(format!(
                            "Auto-repaired: {} non-finite, {} oob tris, {} degen tris",
                            rep.sanitized_non_finite_vertices,
                            rep.removed_oob_triangles,
                            rep.removed_degenerate_triangles
                        ));
                    }
                    stages_executed.push("ValidateAndRepair".into());
                }
                ProcessingStage::OptimizeTopology => {
                    optimize_mesh_topology(mesh);
                    stages_executed.push("OptimizeTopology".into());
                }
                ProcessingStage::GenerateQemLods { levels } => {
                    let _ = generate_qem_lods(mesh, levels);
                    stages_executed.push("GenerateQemLods".into());
                }
                ProcessingStage::CookBinaryEmesh => {
                    cooked_bytes = Some(cook_mesh_to_bytes(mesh)?);
                    stages_executed.push("CookBinaryEmesh".into());
                }
            }
        }

        Ok(ProcessingGraphOutput {
            ddc_key,
            stages_executed,
            cooked_bytes,
            final_triangle_count: mesh.triangle_count(),
            lod_count: mesh.lod_meshes.len(),
            warnings,
        })
    }
}

/// Platform cooking manifest tracking cooked artifact hashes for incremental builds & patches.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CookManifest {
    pub platform: CookTargetPlatform,
    pub build_id: String,
    pub entries: BTreeMap<String, String>, // logical_path -> ddc_key / cooked_hash
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CookDiff {
    pub added: Vec<String>,
    pub modified: Vec<String>,
    pub removed: Vec<String>,
    pub unchanged_count: usize,
}

impl CookManifest {
    pub fn new(platform: CookTargetPlatform, build_id: impl Into<String>) -> Self {
        Self {
            platform,
            build_id: build_id.into(),
            entries: BTreeMap::new(),
        }
    }

    pub fn insert(
        &mut self,
        logical_path: impl Into<String>,
        ddc_key: impl Into<String>,
    ) -> Result<()> {
        let lp = logical_path.into();
        let trimmed = lp.trim_start_matches('/');
        validate_safe_relative_path(trimmed)?;
        self.entries.insert(lp, ddc_key.into());
        Ok(())
    }

    /// Computes an incremental patch diff between a previous build manifest and this new manifest.
    pub fn diff_against(&self, previous: &CookManifest) -> CookDiff {
        let mut diff = CookDiff::default();
        for (path, hash) in &self.entries {
            match previous.entries.get(path) {
                None => diff.added.push(path.clone()),
                Some(old_hash) if old_hash != hash => diff.modified.push(path.clone()),
                Some(_) => diff.unchanged_count += 1,
            }
        }
        for old_path in previous.entries.keys() {
            if !self.entries.contains_key(old_path) {
                diff.removed.push(old_path.clone());
            }
        }
        diff
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_core::asset_governance::AssetQuery;
    use std::time::Instant;

    fn sample_pack(id: &str, version: SemVer) -> ContentPackManifest {
        let mut pack = ContentPackManifest {
            id: id.into(),
            display_name: format!("Pack {}", id),
            version,
            author: "RedDragon Studio".into(),
            license: LicenseInfo::cc0("RedDragon Studio", "https://example.com/packs"),
            provenance_uri: "https://registry.example.com/packs".into(),
            required_packs: Vec::new(),
            optional_plugins: Vec::new(),
            assets: vec![ContentPackAssetEntry {
                relative_path: "meshes/pillar.emesh".into(),
                logical_path: format!("/Packs/{}/Meshes/Pillar", id),
                asset_type: AssetTypeId::StaticMesh,
                content_hash_hex: "abc123".into(),
                compressed_bytes: 12_000,
                uncompressed_bytes: 48_000,
                tags: vec!["architecture".into(), "stone".into()],
            }],
            manifest_checksum_hex: String::new(),
        };
        pack.finalize_checksum();
        pack
    }

    #[test]
    fn test_shared_content_pack_across_two_projects_with_isolated_overrides() {
        let mut pm = PackageManager::new(AssetSecurityPolicy::default());
        pm.install_to_shared_cache(sample_pack("pack.arch_stone", SemVer::new(1, 2, 0)))
            .unwrap();
        assert_eq!(pm.cached_pack_count(), 1);

        let (mut proj_a, lock_a) = pm
            .mount_for_project("ProjectAlpha", &["pack.arch_stone"])
            .unwrap();
        let (proj_b, lock_b) = pm
            .mount_for_project("ProjectBeta", &["pack.arch_stone"])
            .unwrap();

        assert_eq!(lock_a.resolved_packs.len(), 1);
        assert_eq!(
            lock_a.resolved_packs["pack.arch_stone"].checksum_hex,
            lock_b.resolved_packs["pack.arch_stone"].checksum_hex
        );

        // Override the pillar asset ONLY in ProjectAlpha
        let base_rec = proj_a
            .catalog
            .resolve_path("/Packs/pack.arch_stone/Meshes/Pillar")
            .unwrap()
            .clone();
        let mut custom_rec = base_rec.clone();
        custom_rec.content_hash_hex = "project_alpha_custom_hash".into();
        PackageManager::apply_project_override(&mut proj_a, custom_rec);

        assert_eq!(
            proj_a
                .catalog
                .resolve_path("/Packs/pack.arch_stone/Meshes/Pillar")
                .unwrap()
                .content_hash_hex,
            "project_alpha_custom_hash"
        );
        // ProjectBeta remains completely unaffected
        assert_eq!(
            proj_b
                .catalog
                .resolve_path("/Packs/pack.arch_stone/Meshes/Pillar")
                .unwrap()
                .content_hash_hex,
            "abc123"
        );
    }

    #[test]
    fn test_content_pack_rejects_tampered_checksum_and_malicious_entries() {
        let mut pm = PackageManager::new(AssetSecurityPolicy::default());
        let mut tampered = sample_pack("pack.tampered", SemVer::new(1, 0, 0));
        tampered.assets[0].content_hash_hex = "tampered_after_signing".into();
        assert!(pm.install_to_shared_cache(tampered).is_err());

        let mut malicious = sample_pack("pack.malicious", SemVer::new(1, 0, 0));
        malicious.assets[0].relative_path = "../../evil.dll".into();
        malicious.finalize_checksum();
        assert!(pm.install_to_shared_cache(malicious).is_err());
    }

    #[test]
    fn test_processing_graph_dag_and_incremental_cook_diff() {
        let graph = AssetProcessingGraph::default_mesh_pipeline(CookTargetPlatform::WindowsVulkan);
        let mut sphere = MeshData::sphere(1.0, 20, 24);
        let out1 = graph.execute_on_mesh(&mut sphere, "src_hash_v1").unwrap();
        assert_eq!(out1.stages_executed.len(), 5);
        assert!(out1.cooked_bytes.as_ref().unwrap().len() > 64);
        assert_eq!(out1.lod_count, 2);

        let mut build_v1 = CookManifest::new(CookTargetPlatform::WindowsVulkan, "build-001");
        build_v1
            .insert("/Game/Meshes/Sphere", &out1.ddc_key)
            .unwrap();
        build_v1.insert("/Game/Meshes/OldProp", "hash_old").unwrap();

        let mut sphere2 = MeshData::sphere(1.0, 20, 24);
        let out2 = graph.execute_on_mesh(&mut sphere2, "src_hash_v2").unwrap();
        assert_ne!(out1.ddc_key, out2.ddc_key);

        let mut build_v2 = CookManifest::new(CookTargetPlatform::WindowsVulkan, "build-002");
        build_v2
            .insert("/Game/Meshes/Sphere", &out2.ddc_key)
            .unwrap();
        build_v2
            .insert("/Game/Meshes/NewHero", "hash_hero")
            .unwrap();

        let diff = build_v2.diff_against(&build_v1);
        assert_eq!(diff.added, vec!["/Game/Meshes/NewHero"]);
        assert_eq!(diff.modified, vec!["/Game/Meshes/Sphere"]);
        assert_eq!(diff.removed, vec!["/Game/Meshes/OldProp"]);
        assert_eq!(diff.unchanged_count, 0);
    }

    #[test]
    fn test_large_asset_library_scalability_10000_assets() {
        let mut catalog = AssetCatalog::default();
        let t_index = Instant::now();
        for i in 0..10_000u32 {
            let logical_path = format!("/Game/Library/Env_{:02}/Asset_{:05}", i % 50, i);
            let tag = if i % 100 == 0 {
                "hero_prop"
            } else {
                "env_prop"
            };
            catalog.register(AssetRecord {
                guid: AssetGuid::deterministic("bench", &logical_path),
                logical_path,
                source_path: None,
                asset_type: if i % 2 == 0 {
                    AssetTypeId::StaticMesh
                } else {
                    AssetTypeId::Texture
                },
                content_hash_hex: format!("{:08x}", i),
                version: 1,
                estimated_memory_bytes: ((i as u64) % 1024 + 1) * 1024,
                tags: vec![tag.into(), format!("biome_{}", i % 10)],
                dependencies: Vec::new(),
                license: LicenseInfo::cc0("Studio", "internal://bench"),
                package_id: Some("pack.mega_library".into()),
            });
        }
        let index_ms = t_index.elapsed().as_millis();
        assert_eq!(catalog.len(), 10_000);

        let t_query = Instant::now();
        let hits = catalog.query(&AssetQuery {
            text_contains: None,
            asset_type: Some("StaticMesh".into()),
            required_tags: vec!["hero_prop".into()],
            max_memory_bytes: Some(512 * 1024),
            commercial_only: true,
            package_id: Some("pack.mega_library".into()),
            limit: 50,
        });
        let query_us = t_query.elapsed().as_micros();
        assert!(!hits.is_empty());
        assert!(
            index_ms < 5_000,
            "10k indexing should finish well under 5s (took {} ms)",
            index_ms
        );
        assert!(
            query_us < 50_000,
            "Indexed tag+type query over 10k assets should be < 50ms (took {} us)",
            query_us
        );
    }
}
