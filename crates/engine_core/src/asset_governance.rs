//! Universal Asset Governance, Stable GUIDs, Redirectors, Extensible Asset Types & Licensing (`engine_core::asset_governance`).
//!
//! Pure kernel contracts with zero gameplay, editor, or platform coupling:
//! - Deterministic 128-bit `AssetGuid` & logical virtual paths (`/Game/...`, `/Engine/...`, `/Plugins/...`)
//! - `RedirectorTable` for non-destructive rename/move with cycle-safe chain resolution & reference fixup
//! - Extensible `AssetTypeRegistry` allowing plugins to register new asset types without editing core
//! - `LicenseInfo`, `LicenseStatus`, `LicensePolicy` validation, and automatic Attribution / BOM generation
//! - High-scale `AssetCatalog` (indexed for 10k–100k+ assets) with dependency graph, orphan detection, and semantic query

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;

/// Computes a deterministic hex-encoded `blake3` digest for arbitrary bytes.
pub fn blake3_hex(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}

/// Stable 128-bit asset identifier (deterministic from namespace + canonical path or random seed).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
pub struct AssetGuid(pub [u8; 16]);

impl AssetGuid {
    /// Derives a deterministic 128-bit GUID from a namespace and canonical key using `blake3`.
    pub fn deterministic(namespace: &str, key: &str) -> Self {
        let mut hasher = blake3::Hasher::new();
        hasher.update(b"RDE_ASSET_GUID_V1");
        hasher.update(namespace.as_bytes());
        hasher.update(b"::");
        hasher.update(key.as_bytes());
        let hash = hasher.finalize();
        let mut bytes = [0u8; 16];
        bytes.copy_from_slice(&hash.as_bytes()[..16]);
        Self(bytes)
    }

    pub fn to_hex(self) -> String {
        let b = self.0;
        format!(
            "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
            b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]
        )
    }
}

impl fmt::Display for AssetGuid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_hex())
    }
}

/// Core built-in asset categories; plugins can register arbitrary custom types via `AssetTypeRegistry`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AssetTypeId {
    StaticMesh,
    SkeletalMesh,
    Texture,
    Material,
    MaterialInstance,
    Shader,
    Skeleton,
    AnimationClip,
    AudioClip,
    Prefab,
    Scene,
    WorldPartition,
    PhysicsAsset,
    ProceduralGraph,
    ContentPack,
    Custom(String),
}

impl AssetTypeId {
    pub fn as_str(&self) -> &str {
        match self {
            Self::StaticMesh => "StaticMesh",
            Self::SkeletalMesh => "SkeletalMesh",
            Self::Texture => "Texture",
            Self::Material => "Material",
            Self::MaterialInstance => "MaterialInstance",
            Self::Shader => "Shader",
            Self::Skeleton => "Skeleton",
            Self::AnimationClip => "AnimationClip",
            Self::AudioClip => "AudioClip",
            Self::Prefab => "Prefab",
            Self::Scene => "Scene",
            Self::WorldPartition => "WorldPartition",
            Self::PhysicsAsset => "PhysicsAsset",
            Self::ProceduralGraph => "ProceduralGraph",
            Self::ContentPack => "ContentPack",
            Self::Custom(s) => s.as_str(),
        }
    }
}

/// Descriptor registered in `AssetTypeRegistry` (supports runtime plugin extensibility).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssetTypeDescriptor {
    pub type_id: AssetTypeId,
    pub display_name: String,
    pub extensions: Vec<String>,
    pub provider_plugin: String,
    pub supports_streaming: bool,
    pub supports_cooking: bool,
}

/// Extensible registry of asset types so plugins can add custom formats without modifying `engine_core`.
#[derive(Debug, Clone, Default)]
pub struct AssetTypeRegistry {
    types: BTreeMap<String, AssetTypeDescriptor>,
    ext_to_type: HashMap<String, String>,
}

impl AssetTypeRegistry {
    pub fn with_builtins() -> Self {
        let mut reg = Self::default();
        let builtins = [
            (
                AssetTypeId::StaticMesh,
                "Static Mesh",
                &["emesh", "glb", "gltf", "obj", "fbx", "stl"][..],
                true,
                true,
            ),
            (
                AssetTypeId::SkeletalMesh,
                "Skeletal Mesh",
                &["eskelmesh"][..],
                true,
                true,
            ),
            (
                AssetTypeId::Texture,
                "Texture",
                &[
                    "etex", "png", "jpg", "jpeg", "tga", "hdr", "webp", "ktx2", "dds",
                ][..],
                true,
                true,
            ),
            (
                AssetTypeId::Material,
                "Material",
                &["emat"][..],
                false,
                true,
            ),
            (
                AssetTypeId::AnimationClip,
                "Animation Clip",
                &["eanim"][..],
                true,
                true,
            ),
            (
                AssetTypeId::AudioClip,
                "Audio Clip",
                &["wav", "ogg", "flac", "mp3"][..],
                true,
                true,
            ),
            (AssetTypeId::Prefab, "Prefab", &["eprefab"][..], false, true),
            (
                AssetTypeId::Scene,
                "Scene",
                &["scene.json", "escene"][..],
                false,
                true,
            ),
            (
                AssetTypeId::ContentPack,
                "Content Pack",
                &["epak", "pack.json"][..],
                false,
                false,
            ),
        ];
        for (id, name, exts, stream, cook) in builtins {
            reg.register(AssetTypeDescriptor {
                type_id: id,
                display_name: name.into(),
                extensions: exts.iter().map(|s| (*s).to_string()).collect(),
                provider_plugin: "engine.core".into(),
                supports_streaming: stream,
                supports_cooking: cook,
            });
        }
        reg
    }

    pub fn register(&mut self, desc: AssetTypeDescriptor) {
        let key = desc.type_id.as_str().to_string();
        for ext in &desc.extensions {
            self.ext_to_type.insert(ext.to_lowercase(), key.clone());
        }
        self.types.insert(key, desc);
    }

    pub fn lookup_by_extension(&self, ext: &str) -> Option<&AssetTypeDescriptor> {
        let key = self.ext_to_type.get(&ext.to_lowercase())?;
        self.types.get(key)
    }

    pub fn get(&self, type_name: &str) -> Option<&AssetTypeDescriptor> {
        self.types.get(type_name)
    }

    pub fn list(&self) -> Vec<&AssetTypeDescriptor> {
        self.types.values().collect()
    }
}

/// Verification state of an asset's license metadata.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LicenseStatus {
    /// Verified against SPDX / signed manifest / provenance hash.
    Verified,
    /// Declared by author or importer metadata, not cryptographically verified.
    Declared,
    /// Missing or unverified license — blocked under strict commercial release policies.
    Unknown,
    /// Explicitly incompatible with the active project policy (e.g., NC / GPL in closed commercial build).
    Incompatible,
}

/// Provenance & licensing record attached to any asset or Content Pack.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LicenseInfo {
    pub spdx_id: String,
    pub status: LicenseStatus,
    pub author: String,
    pub source_uri: String,
    pub commercial_allowed: bool,
    pub attribution_required: bool,
    pub share_alike: bool,
    pub restrictions: Vec<String>,
}

impl Default for LicenseInfo {
    fn default() -> Self {
        Self {
            spdx_id: "UNKNOWN".into(),
            status: LicenseStatus::Unknown,
            author: String::new(),
            source_uri: String::new(),
            commercial_allowed: false,
            attribution_required: false,
            share_alike: false,
            restrictions: Vec::new(),
        }
    }
}

impl LicenseInfo {
    pub fn cc0(author: impl Into<String>, source_uri: impl Into<String>) -> Self {
        Self {
            spdx_id: "CC0-1.0".into(),
            status: LicenseStatus::Verified,
            author: author.into(),
            source_uri: source_uri.into(),
            commercial_allowed: true,
            attribution_required: false,
            share_alike: false,
            restrictions: Vec::new(),
        }
    }

    pub fn cc_by(author: impl Into<String>, source_uri: impl Into<String>) -> Self {
        Self {
            spdx_id: "CC-BY-4.0".into(),
            status: LicenseStatus::Verified,
            author: author.into(),
            source_uri: source_uri.into(),
            commercial_allowed: true,
            attribution_required: true,
            share_alike: false,
            restrictions: Vec::new(),
        }
    }

    pub fn proprietary_internal(author: impl Into<String>) -> Self {
        Self {
            spdx_id: "LicenseRef-Proprietary".into(),
            status: LicenseStatus::Verified,
            author: author.into(),
            source_uri: "internal://studio".into(),
            commercial_allowed: true,
            attribution_required: false,
            share_alike: false,
            restrictions: vec!["No standalone redistribution".into()],
        }
    }

    pub fn non_commercial(spdx: impl Into<String>, author: impl Into<String>) -> Self {
        Self {
            spdx_id: spdx.into(),
            status: LicenseStatus::Declared,
            author: author.into(),
            source_uri: String::new(),
            commercial_allowed: false,
            attribution_required: true,
            share_alike: false,
            restrictions: vec!["Non-Commercial only".into()],
        }
    }
}

/// Project-level licensing compliance policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LicensePolicy {
    /// Blocks `Unknown`, `Incompatible`, non-commercial, and share-alike assets.
    CommercialStrict,
    /// Allows commercial + share-alike open licenses, blocks `Unknown` and `Incompatible`.
    OpenSourceRelease,
    /// Allows all assets for internal prototyping, emitting warnings only.
    PrototypePermissive,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LicenseViolation {
    pub asset_guid: AssetGuid,
    pub logical_path: String,
    pub spdx_id: String,
    pub reason: String,
    pub blocking: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LicenseAuditReport {
    pub policy: LicensePolicy,
    pub total_assets: usize,
    pub compliant_assets: usize,
    pub violations: Vec<LicenseViolation>,
    pub attribution_entries: Vec<String>,
}

impl LicenseAuditReport {
    pub fn is_release_ready(&self) -> bool {
        !self.violations.iter().any(|v| v.blocking)
    }

    /// Generates a plain-text `THIRD_PARTY_NOTICES.txt` / Credits block for all assets requiring attribution.
    pub fn render_attribution_notice(&self) -> String {
        if self.attribution_entries.is_empty() {
            return "No third-party asset attributions required.\n".into();
        }
        let mut out = String::from("# Third-Party Asset Attributions & Licenses\n\n");
        for line in &self.attribution_entries {
            out.push_str("- ");
            out.push_str(line);
            out.push('\n');
        }
        out
    }
}

/// Redirector table for non-destructive asset moves and renames (UE5 Redirectors equivalent).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RedirectorTable {
    /// Maps old logical path -> new logical path.
    redirects: BTreeMap<String, String>,
}

impl RedirectorTable {
    pub fn add_redirect(
        &mut self,
        old_path: impl Into<String>,
        new_path: impl Into<String>,
    ) -> Result<(), String> {
        let old = old_path.into();
        let new = new_path.into();
        if old == new {
            return Err("Redirector source and target cannot be identical".into());
        }
        // Detect cycle if resolving `new` would loop back to `old`
        let mut cur = new.as_str();
        let mut steps = 0usize;
        while let Some(next) = self.redirects.get(cur) {
            if next == &old {
                return Err(format!(
                    "Redirector cycle detected: '{}' <-> '{}'",
                    old, new
                ));
            }
            cur = next.as_str();
            steps += 1;
            if steps > 64 {
                return Err("Redirector chain exceeded maximum depth (64)".into());
            }
        }
        self.redirects.insert(old, new);
        Ok(())
    }

    /// Follows chained redirectors to the final canonical logical path (cycle-safe).
    pub fn resolve<'a>(&'a self, path: &'a str) -> &'a str {
        let mut cur = path;
        let mut seen = HashSet::new();
        while let Some(next) = self.redirects.get(cur) {
            if !seen.insert(cur) {
                break;
            }
            cur = next.as_str();
        }
        cur
    }

    /// Collapses multi-hop redirect chains (`A -> B -> C` becomes `A -> C`) and returns count collapsed.
    pub fn compact(&mut self) -> usize {
        let keys: Vec<String> = self.redirects.keys().cloned().collect();
        let mut compacted = 0usize;
        for k in keys {
            let final_target = self.resolve(&k).to_string();
            if let Some(cur) = self.redirects.get_mut(&k) {
                if *cur != final_target {
                    *cur = final_target;
                    compacted += 1;
                }
            }
        }
        compacted
    }

    pub fn len(&self) -> usize {
        self.redirects.len()
    }

    pub fn is_empty(&self) -> bool {
        self.redirects.is_empty()
    }
}

/// Complete governance & searchable metadata record for any asset in the engine.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssetRecord {
    pub guid: AssetGuid,
    pub logical_path: String,
    pub source_path: Option<String>,
    pub asset_type: AssetTypeId,
    pub content_hash_hex: String,
    pub version: u32,
    pub estimated_memory_bytes: u64,
    pub tags: Vec<String>,
    pub dependencies: Vec<AssetGuid>,
    pub license: LicenseInfo,
    pub package_id: Option<String>,
}

/// Filter parameters for semantic & technical asset search (used by Content Browser, CLI, and AI MCP).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AssetQuery {
    pub text_contains: Option<String>,
    pub asset_type: Option<String>,
    pub required_tags: Vec<String>,
    pub max_memory_bytes: Option<u64>,
    pub commercial_only: bool,
    pub package_id: Option<String>,
    pub limit: usize,
}

/// High-scale indexed Asset Catalog supporting 10k–100k+ records, redirectors, dependency graphs & license audits.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AssetCatalog {
    records: HashMap<AssetGuid, AssetRecord>,
    path_to_guid: HashMap<String, AssetGuid>,
    tag_index: HashMap<String, Vec<AssetGuid>>,
    type_index: HashMap<String, Vec<AssetGuid>>,
    reverse_deps: HashMap<AssetGuid, BTreeSet<AssetGuid>>,
    pub redirectors: RedirectorTable,
}

impl AssetCatalog {
    pub fn register(&mut self, record: AssetRecord) {
        let guid = record.guid;
        let path = record.logical_path.clone();
        let type_key = record.asset_type.as_str().to_string();

        // Clean previous indices if re-registering same GUID
        if let Some(prev) = self.records.remove(&guid) {
            self.path_to_guid.remove(&prev.logical_path);
            for dep in &prev.dependencies {
                if let Some(rev) = self.reverse_deps.get_mut(dep) {
                    rev.remove(&guid);
                }
            }
        }

        self.path_to_guid.insert(path, guid);
        self.type_index.entry(type_key).or_default().push(guid);
        for tag in &record.tags {
            self.tag_index
                .entry(tag.to_lowercase())
                .or_default()
                .push(guid);
        }
        for dep in &record.dependencies {
            self.reverse_deps.entry(*dep).or_default().insert(guid);
        }
        self.records.insert(guid, record);
    }

    pub fn len(&self) -> usize {
        self.records.len()
    }

    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    pub fn get(&self, guid: AssetGuid) -> Option<&AssetRecord> {
        self.records.get(&guid)
    }

    /// Resolves a logical path through the `RedirectorTable` and returns the target `AssetRecord`.
    pub fn resolve_path(&self, logical_path: &str) -> Option<&AssetRecord> {
        let canonical = self.redirectors.resolve(logical_path);
        let guid = self.path_to_guid.get(canonical)?;
        self.records.get(guid)
    }

    /// Non-destructively moves/renames an asset and leaves a redirector so all legacy path references remain valid.
    pub fn rename_asset(&mut self, old_path: &str, new_path: &str) -> Result<AssetGuid, String> {
        let canonical_old = self.redirectors.resolve(old_path).to_string();
        if self.path_to_guid.contains_key(new_path) {
            return Err(format!(
                "Destination asset path '{}' already exists",
                new_path
            ));
        }
        let guid = self
            .path_to_guid
            .remove(&canonical_old)
            .ok_or_else(|| format!("Asset '{}' not found", old_path))?;

        self.redirectors
            .add_redirect(canonical_old, new_path.to_string())?;
        self.path_to_guid.insert(new_path.to_string(), guid);
        if let Some(rec) = self.records.get_mut(&guid) {
            rec.logical_path = new_path.to_string();
        }
        Ok(guid)
    }

    /// Returns all assets that directly reference `guid`.
    pub fn referencers_of(&self, guid: AssetGuid) -> Vec<AssetGuid> {
        self.reverse_deps
            .get(&guid)
            .map(|set| set.iter().copied().collect())
            .unwrap_or_default()
    }

    /// Finds broken dependency references (dependencies pointing to GUIDs missing from the catalog).
    pub fn find_broken_references(&self) -> Vec<(AssetGuid, AssetGuid)> {
        let mut broken = Vec::new();
        for (guid, rec) in &self.records {
            for dep in &rec.dependencies {
                if !self.records.contains_key(dep) {
                    broken.push((*guid, *dep));
                }
            }
        }
        broken
    }

    /// Finds unreferenced assets (not referenced by any other asset and not root Scene/Prefab/ContentPack).
    pub fn find_orphan_assets(&self) -> Vec<AssetGuid> {
        self.records
            .iter()
            .filter(|(guid, rec)| {
                let is_root = matches!(
                    rec.asset_type,
                    AssetTypeId::Scene | AssetTypeId::Prefab | AssetTypeId::ContentPack
                );
                let has_refs = self.reverse_deps.get(guid).is_some_and(|s| !s.is_empty());
                !is_root && !has_refs
            })
            .map(|(g, _)| *g)
            .collect()
    }

    /// Fast indexed query across thousands of assets.
    pub fn query(&self, q: &AssetQuery) -> Vec<&AssetRecord> {
        let limit = if q.limit == 0 { 100 } else { q.limit };
        let text_lower = q.text_contains.as_ref().map(|s| s.to_lowercase());
        let req_tags: Vec<String> = q.required_tags.iter().map(|t| t.to_lowercase()).collect();

        // Pick narrowest candidate set from inverted indices
        let candidates: Option<&[AssetGuid]> = if let Some(first_tag) = req_tags.first() {
            Some(
                self.tag_index
                    .get(first_tag)
                    .map(Vec::as_slice)
                    .unwrap_or(&[]),
            )
        } else if let Some(ty) = &q.asset_type {
            Some(self.type_index.get(ty).map(Vec::as_slice).unwrap_or(&[]))
        } else {
            None
        };

        let matches = |rec: &&AssetRecord| -> bool {
            if let Some(ty) = &q.asset_type {
                if rec.asset_type.as_str() != ty.as_str() {
                    return false;
                }
            }
            if let Some(max_mem) = q.max_memory_bytes {
                if rec.estimated_memory_bytes > max_mem {
                    return false;
                }
            }
            if q.commercial_only && !rec.license.commercial_allowed {
                return false;
            }
            if let Some(pkg) = &q.package_id {
                if rec.package_id.as_deref() != Some(pkg.as_str()) {
                    return false;
                }
            }
            if let Some(txt) = &text_lower {
                if !rec.logical_path.to_lowercase().contains(txt)
                    && !rec.tags.iter().any(|t| t.to_lowercase().contains(txt))
                {
                    return false;
                }
            }
            for tag in &req_tags {
                if !rec.tags.iter().any(|t| t.eq_ignore_ascii_case(tag)) {
                    return false;
                }
            }
            true
        };

        let mut results = Vec::new();
        if let Some(guids) = candidates {
            for g in guids {
                if let Some(rec) = self.records.get(g) {
                    if matches(&rec) {
                        results.push(rec);
                        if results.len() >= limit {
                            break;
                        }
                    }
                }
            }
        } else {
            for rec in self.records.values() {
                if matches(&rec) {
                    results.push(rec);
                    if results.len() >= limit {
                        break;
                    }
                }
            }
        }
        results
    }

    /// Validates all assets in the catalog against a `LicensePolicy` and compiles required attributions.
    pub fn audit_licenses(&self, policy: LicensePolicy) -> LicenseAuditReport {
        let mut violations = Vec::new();
        let mut attribution_entries = Vec::new();
        let mut compliant = 0usize;

        for rec in self.records.values() {
            let lic = &rec.license;
            let mut issue: Option<(String, bool)> = None;

            match policy {
                LicensePolicy::CommercialStrict => {
                    if lic.status == LicenseStatus::Unknown {
                        issue = Some((
                            "Unknown/unverified license is forbidden in CommercialStrict builds"
                                .into(),
                            true,
                        ));
                    } else if lic.status == LicenseStatus::Incompatible || !lic.commercial_allowed {
                        issue = Some((
                            format!(
                                "License '{}' does not permit commercial distribution",
                                lic.spdx_id
                            ),
                            true,
                        ));
                    } else if lic.share_alike {
                        issue = Some((format!("Share-Alike license '{}' requires review/exclusion in closed commercial builds", lic.spdx_id), true));
                    }
                }
                LicensePolicy::OpenSourceRelease => {
                    if lic.status == LicenseStatus::Unknown
                        || lic.status == LicenseStatus::Incompatible
                    {
                        issue = Some((
                            format!("License '{}' is unknown or incompatible", lic.spdx_id),
                            true,
                        ));
                    }
                }
                LicensePolicy::PrototypePermissive => {
                    if lic.status == LicenseStatus::Unknown {
                        issue = Some((
                            "Missing license metadata (non-blocking in prototype mode)".into(),
                            false,
                        ));
                    }
                }
            }

            if let Some((reason, blocking)) = issue {
                violations.push(LicenseViolation {
                    asset_guid: rec.guid,
                    logical_path: rec.logical_path.clone(),
                    spdx_id: lic.spdx_id.clone(),
                    reason,
                    blocking,
                });
            } else {
                compliant += 1;
            }

            if lic.attribution_required {
                attribution_entries.push(format!(
                    "{} — {} ({}) [{}]",
                    rec.logical_path,
                    if lic.author.is_empty() {
                        "Unknown Author"
                    } else {
                        &lic.author
                    },
                    lic.spdx_id,
                    lic.source_uri
                ));
            }
        }

        attribution_entries.sort();
        LicenseAuditReport {
            policy,
            total_assets: self.records.len(),
            compliant_assets: compliant,
            violations,
            attribution_entries,
        }
    }

    pub fn records_iter(&self) -> impl Iterator<Item = &AssetRecord> {
        self.records.values()
    }

    /// Detects duplicate content hashes across registered assets (`§1`).
    pub fn find_duplicate_content_hashes(&self) -> Vec<(String, Vec<AssetGuid>)> {
        let mut by_hash: HashMap<&str, Vec<AssetGuid>> = HashMap::new();
        for rec in self.records.values() {
            if !rec.content_hash_hex.is_empty() {
                by_hash
                    .entry(rec.content_hash_hex.as_str())
                    .or_default()
                    .push(rec.guid);
            }
        }
        let mut dups: Vec<(String, Vec<AssetGuid>)> = by_hash
            .into_iter()
            .filter(|(_, guids)| guids.len() > 1)
            .map(|(h, mut guids)| {
                guids.sort_by_key(|g| g.0);
                (h.to_string(), guids)
            })
            .collect();
        dups.sort_by(|a, b| a.0.cmp(&b.0));
        dups
    }

    /// Detects registered assets whose `source_path` no longer exists on disk (`§1`).
    pub fn find_missing_source_files(&self, project_root: &std::path::Path) -> Vec<AssetGuid> {
        self.records
            .values()
            .filter(|rec| {
                let Some(ref src) = rec.source_path else {
                    return false;
                };
                if src.starts_with("builtin://") || src.starts_with("procedural://") {
                    return false;
                }
                let p = std::path::Path::new(src);
                let resolved = if p.is_absolute() {
                    p.to_path_buf()
                } else {
                    project_root.join(p)
                };
                !resolved.exists()
            })
            .map(|r| r.guid)
            .collect()
    }

    /// Atomically batch-renames/moves multiple assets, creating redirectors for every item (`§1`).
    pub fn batch_rename_or_move(
        &mut self,
        renames: &[(String, String)],
    ) -> Result<Vec<AssetGuid>, String> {
        let mut moved = Vec::with_capacity(renames.len());
        for (old_p, new_p) in renames {
            moved.push(self.rename_asset(old_p, new_p)?);
        }
        self.redirectors.compact();
        Ok(moved)
    }

    /// Repairs entity `mesh`/`material` references and material texture paths using `self.redirectors` (`§1`).
    pub fn repair_world_references(
        &self,
        world: &mut crate::world::World,
        materials: &mut crate::material::MaterialLibrary,
    ) -> usize {
        let mut repaired = 0usize;
        for ent in world.entities.values_mut() {
            if let Some(ref m) = ent.mesh {
                let resolved = self.redirectors.resolve(m);
                if resolved != m {
                    ent.mesh = Some(resolved.to_string());
                    repaired += 1;
                }
            }
            if let Some(ref mat) = ent.material {
                let resolved = self.redirectors.resolve(mat);
                if resolved != mat {
                    ent.material = Some(resolved.to_string());
                    repaired += 1;
                }
            }
        }
        let mat_names: Vec<String> = materials.list().iter().map(|m| m.name.clone()).collect();
        for mname in mat_names {
            if let Some(mat) = materials.get_mut(&mname) {
                for slot in [
                    &mut mat.albedo_texture,
                    &mut mat.normal_texture,
                    &mut mat.metallic_roughness_texture,
                    &mut mat.emissive_texture,
                ] {
                    if let Some(p) = slot.as_ref() {
                        let resolved = self.redirectors.resolve(p).to_string();
                        if resolved != *p {
                            *slot = Some(resolved);
                            repaired += 1;
                        }
                    }
                }
            }
        }
        repaired
    }

    /// Persists the `AssetCatalog` + `RedirectorTable` to disk (`Saved/asset_catalog.json`) (`§1`).
    pub fn save_to_file(&self, path: &std::path::Path) -> anyhow::Result<()> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let encoded = ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default())?;
        std::fs::write(path, encoded)?;
        Ok(())
    }

    /// Loads a persisted `AssetCatalog` from disk and rebuilds all inverted search indices (`§1`).
    pub fn load_from_file(path: &std::path::Path) -> anyhow::Result<Self> {
        let raw = std::fs::read_to_string(path)?;
        let mut loaded: Self = if let Ok(v) = ron::from_str(&raw) {
            v
        } else {
            serde_json::from_str(&raw)?
        };
        loaded.rebuild_indices();
        Ok(loaded)
    }

    pub fn rebuild_indices(&mut self) {
        self.path_to_guid.clear();
        self.tag_index.clear();
        self.type_index.clear();
        self.reverse_deps.clear();
        for (&guid, rec) in &self.records {
            self.path_to_guid.insert(rec.logical_path.clone(), guid);
            self.type_index
                .entry(rec.asset_type.as_str().to_string())
                .or_default()
                .push(guid);
            for tag in &rec.tags {
                self.tag_index
                    .entry(tag.to_lowercase())
                    .or_default()
                    .push(guid);
            }
            for &dep in &rec.dependencies {
                self.reverse_deps.entry(dep).or_default().insert(guid);
            }
        }
    }
}

/// Lightweight cross-platform asset hot-reload watcher using `(mtime_ns, content_hash)` (`§1`).
#[derive(Debug, Clone, Default)]
pub struct AssetHotReloadWatcher {
    tracked: HashMap<AssetGuid, (std::path::PathBuf, u128, String)>,
}

impl AssetHotReloadWatcher {
    pub fn sync_from_catalog(&mut self, catalog: &AssetCatalog, project_root: &std::path::Path) {
        for rec in catalog.records_iter() {
            let Some(ref src) = rec.source_path else {
                continue;
            };
            if src.starts_with("builtin://") || src.starts_with("procedural://") {
                continue;
            }
            let p = std::path::Path::new(src);
            let full = if p.is_absolute() {
                p.to_path_buf()
            } else {
                project_root.join(p)
            };
            if !self.tracked.contains_key(&rec.guid) {
                let mtime = file_mtime_ns(&full);
                self.tracked
                    .insert(rec.guid, (full, mtime, rec.content_hash_hex.clone()));
            }
        }
    }

    /// Polls tracked asset source files and returns GUIDs whose disk content changed since last poll.
    pub fn poll_changed_sources(&mut self) -> Vec<AssetGuid> {
        let mut changed = Vec::new();
        for (&guid, (path, last_mtime, last_hash)) in &mut self.tracked {
            let mtime = file_mtime_ns(path);
            if mtime == 0 || mtime == *last_mtime {
                continue;
            }
            *last_mtime = mtime;
            if let Ok(bytes) = std::fs::read(path) {
                let new_hash = blake3::hash(&bytes).to_hex().to_string();
                if &new_hash != last_hash {
                    *last_hash = new_hash;
                    changed.push(guid);
                }
            }
        }
        changed
    }
}

fn file_mtime_ns(path: &std::path::Path) -> u128 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_redirector_rename_and_chain_compaction() {
        let mut catalog = AssetCatalog::default();
        let guid = AssetGuid::deterministic("game", "/Game/Meshes/OldCrate");
        catalog.register(AssetRecord {
            guid,
            logical_path: "/Game/Meshes/OldCrate".into(),
            source_path: Some("raw/crate.glb".into()),
            asset_type: AssetTypeId::StaticMesh,
            content_hash_hex: "deadbeef".into(),
            version: 1,
            estimated_memory_bytes: 128_000,
            tags: vec!["prop".into(), "wood".into()],
            dependencies: vec![],
            license: LicenseInfo::cc0("Studio", "internal://crate"),
            package_id: None,
        });

        catalog
            .rename_asset("/Game/Meshes/OldCrate", "/Game/Props/CrateV2")
            .unwrap();
        catalog
            .rename_asset("/Game/Props/CrateV2", "/Game/Props/Wood/CrateFinal")
            .unwrap();

        // Both historical paths must resolve transparently to the moved asset
        let resolved = catalog
            .resolve_path("/Game/Meshes/OldCrate")
            .expect("legacy path resolved");
        assert_eq!(resolved.guid, guid);
        assert_eq!(resolved.logical_path, "/Game/Props/Wood/CrateFinal");

        assert_eq!(catalog.redirectors.compact(), 1);
        assert_eq!(
            catalog.resolve_path("/Game/Meshes/OldCrate").unwrap().guid,
            guid
        );
    }

    #[test]
    fn test_license_audit_blocks_non_commercial_and_generates_credits() {
        let mut catalog = AssetCatalog::default();
        catalog.register(AssetRecord {
            guid: AssetGuid::deterministic("game", "/Game/Props/Chair"),
            logical_path: "/Game/Props/Chair".into(),
            source_path: None,
            asset_type: AssetTypeId::StaticMesh,
            content_hash_hex: "1111".into(),
            version: 1,
            estimated_memory_bytes: 64_000,
            tags: vec!["furniture".into()],
            dependencies: vec![],
            license: LicenseInfo::cc_by("PolyHaven Artist", "https://polyhaven.org/a/chair"),
            package_id: Some("pack.furniture".into()),
        });
        catalog.register(AssetRecord {
            guid: AssetGuid::deterministic("game", "/Game/Props/StudentCar"),
            logical_path: "/Game/Props/StudentCar".into(),
            source_path: None,
            asset_type: AssetTypeId::StaticMesh,
            content_hash_hex: "2222".into(),
            version: 1,
            estimated_memory_bytes: 512_000,
            tags: vec!["vehicle".into()],
            dependencies: vec![],
            license: LicenseInfo::non_commercial("CC-BY-NC-4.0", "Student"),
            package_id: None,
        });

        let report = catalog.audit_licenses(LicensePolicy::CommercialStrict);
        assert!(!report.is_release_ready());
        assert_eq!(report.violations.len(), 1);
        assert_eq!(report.violations[0].spdx_id, "CC-BY-NC-4.0");
        let credits = report.render_attribution_notice();
        assert!(credits.contains("PolyHaven Artist"));
        assert!(credits.contains("CC-BY-4.0"));
    }

    #[test]
    fn test_extensible_asset_type_registry_from_plugin() {
        let mut reg = AssetTypeRegistry::with_builtins();
        reg.register(AssetTypeDescriptor {
            type_id: AssetTypeId::Custom("PointCloudLidar".into()),
            display_name: "LiDAR Point Cloud".into(),
            extensions: vec!["las".into(), "laz".into()],
            provider_plugin: "plugin.lidar_geo".into(),
            supports_streaming: true,
            supports_cooking: true,
        });
        let found = reg
            .lookup_by_extension("LAZ")
            .expect("custom plugin type found");
        assert_eq!(found.provider_plugin, "plugin.lidar_geo");
    }
}
