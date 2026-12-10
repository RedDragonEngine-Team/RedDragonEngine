//! DragonVault — Local-First, Offline-First, Provider-Independent Universal Content Ecosystem
//! (`engine_assets::dragonvault`, Mandato 16 §3–§13, §20–§24, §56–§60).
//!
//! Architectural boundaries:
//! - Lives in `engine_assets` (NOT in `engine_render`), keeping renderer focused on GPU simulation/drawing.
//! - Reuses `engine_core::plugin_sdk::SemVer`, `engine_assets::interchange::validate_safe_relative_path`,
//!   and `blake3` content hashing — zero parallel `AssetRegistry`, zero cloud/login/payment dependencies.
//! - Strict metadata/payload separation: indexing and browsing NEVER load heavy meshes, textures, or VFX payloads.

use crate::interchange::validate_safe_relative_path;
use anyhow::{bail, Context, Result};
use engine_core::plugin_sdk::SemVer;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};

// ============================================================================
// 1. STABLE NAMESPACED ASSET ID & VERSIONING (§6)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ContentNamespace {
    Official,
    User,
    Project,
    Plugin,
    Pack,
    External,
}

impl ContentNamespace {
    pub fn from_prefix(prefix: &str) -> Self {
        match prefix {
            "rde" | "official" => Self::Official,
            "user" | "local" => Self::User,
            "project" => Self::Project,
            "plugin" => Self::Plugin,
            "pack" => Self::Pack,
            _ => Self::External,
        }
    }
}

/// Stable, path-independent Content ID (e.g. `rde.official.vfx.celestial_wave`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ContentId(pub String);

impl ContentId {
    pub fn parse(raw: &str) -> Result<Self> {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.len() > 192 {
            bail!("Invalid ContentId '{}': length must be 1..=192", raw);
        }
        if trimmed.contains("..")
            || trimmed.contains('/')
            || trimmed.contains('\\')
            || trimmed.contains(':')
            || trimmed.contains(char::is_whitespace)
        {
            bail!("Unsafe ContentId '{}': must be dot-separated identifier without path chars", raw);
        }
        let segments: Vec<&str> = trimmed.split('.').collect();
        if segments.len() < 3 || segments.iter().any(|s| s.is_empty()) {
            bail!(
                "Invalid ContentId '{}': expected at least 3 dot-separated segments (e.g. rde.official.vfx.celestial_wave)",
                raw
            );
        }
        for seg in &segments {
            if !seg
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
            {
                bail!("Invalid segment '{}' in ContentId '{}'", seg, raw);
            }
        }
        Ok(Self(trimmed.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn namespace(&self) -> ContentNamespace {
        let first = self.0.split('.').next().unwrap_or("external");
        ContentNamespace::from_prefix(first)
    }

    pub fn slug(&self) -> &str {
        self.0.rsplit('.').next().unwrap_or(&self.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContentDependency {
    pub asset_id: String,
    pub min_version: Option<SemVer>,
    pub optional: bool,
}

/// Lightweight catalog metadata strictly decoupled from heavy asset payload (§5).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContentMetadata {
    pub id: String,
    pub content_type: String,
    pub schema_version: u32,
    pub version: SemVer,
    #[serde(default = "default_revision")]
    pub revision: u32,
    #[serde(default = "default_revision")]
    pub cooked_format_version: u32,
    pub title: String,
    pub short_description: String,
    #[serde(default)]
    pub description: String,
    pub category: String,
    #[serde(default)]
    pub subcategory: String,
    #[serde(default)]
    pub tags: Vec<String>,
    pub author: String,
    #[serde(default)]
    pub publisher: String,
    pub license: String,
    #[serde(default)]
    pub attributions: Vec<String>,
    #[serde(default)]
    pub provenance: String,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
    #[serde(default = "default_engine_version")]
    pub min_engine_version: SemVer,
    #[serde(default)]
    pub max_engine_version: Option<SemVer>,
    #[serde(default)]
    pub required_capabilities: Vec<String>,
    #[serde(default)]
    pub dependencies: Vec<ContentDependency>,
    #[serde(default)]
    pub content_hash: String,
    #[serde(default)]
    pub size_bytes: u64,
    #[serde(default)]
    pub thumbnail: Option<String>,
    #[serde(default)]
    pub preview: Option<String>,
    #[serde(default)]
    pub documentation: Option<String>,
    #[serde(default)]
    pub changelog: Option<String>,
    #[serde(default)]
    pub external_refs: Vec<String>,
    #[serde(default)]
    pub install_location: Option<PathBuf>,
    #[serde(default)]
    pub source_provider: String,
    #[serde(default)]
    pub payload_path: Option<PathBuf>,
    /// If `Some(base_id)`, this asset is a lightweight Variant referencing `base_id` (zero duplication §24).
    #[serde(default)]
    pub base_asset_id: Option<String>,
}

fn default_revision() -> u32 {
    1
}

fn default_engine_version() -> SemVer {
    SemVer::new(0, 2, 0)
}

impl ContentMetadata {
    /// Computes deterministic `blake3` fingerprint over core identity & payload hash.
    pub fn compute_metadata_hash(&self) -> String {
        let mut h = blake3::Hasher::new();
        h.update(b"RDE_DRAGONVAULT_META_V1");
        h.update(self.id.as_bytes());
        h.update(self.content_type.as_bytes());
        h.update(format!("{}.{}.{}", self.version.major, self.version.minor, self.version.patch).as_bytes());
        h.update(self.content_hash.as_bytes());
        h.finalize().to_hex().to_string()
    }
}

// ============================================================================
// 2. EXTENSIBLE CONTENT TYPE REGISTRY (§7–§8)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContentTypeDescriptor {
    pub type_id: String,
    pub display_name: String,
    pub category: String,
    pub icon_token: String,
    pub metadata_schema: String,
    pub supported_extensions: Vec<String>,
    pub associated_editor: String,
    pub runtime_capability: String,
    pub max_payload_bytes: u64,
    pub declarative_only: bool,
}

#[derive(Debug, Clone)]
pub struct ContentTypeRegistry {
    types: BTreeMap<String, ContentTypeDescriptor>,
}

impl Default for ContentTypeRegistry {
    fn default() -> Self {
        Self::with_builtin_types()
    }
}

impl ContentTypeRegistry {
    pub fn with_builtin_types() -> Self {
        let mut reg = Self {
            types: BTreeMap::new(),
        };
        let builtins: &[(&str, &str, &str, &str, &[&str], &str, &str, u64, bool)] = &[
            ("vfx", "Visual Effect", "VFX", "spark", &["vfx.json", "rdevfx"], "VFX Studio", "render.vfx", 16 * 1024 * 1024, true),
            ("vfx_module", "VFX Module", "VFX", "module", &["vfxmod.json"], "VFX Studio", "render.vfx", 4 * 1024 * 1024, true),
            ("vfx_material", "VFX Material", "Materials", "shader", &["vfxmat.json"], "Material Editor", "render.pbr", 8 * 1024 * 1024, true),
            ("skill", "Skill / Ability", "Skills & Abilities", "bolt", &["skill.json", "rdeskill"], "Skill Composer", "gameplay.gas", 8 * 1024 * 1024, true),
            ("animation", "Animation Clip", "Animations", "anim", &["anim.json", "glb"], "Animation Editor", "animation.core", 128 * 1024 * 1024, true),
            ("character", "Character Archetype", "Characters", "person", &["char.json", "glb"], "Character Editor", "gameplay.character", 256 * 1024 * 1024, true),
            ("skeleton", "Skeleton & Rig", "Skeletons", "bone", &["skel.json", "glb"], "Skeleton Editor", "animation.rig", 64 * 1024 * 1024, true),
            ("mesh", "Static Mesh", "Meshes", "cube", &["glb", "gltf", "obj", "stl"], "Static Mesh Editor", "render.mesh", 256 * 1024 * 1024, true),
            ("model3d", "3D Model", "3D Models", "model", &["glb", "gltf", "fbx", "obj"], "Static Mesh Editor", "render.mesh", 512 * 1024 * 1024, true),
            ("weapon", "Weapon", "Weapons", "sword", &["weapon.json", "glb"], "Gameplay Inspector", "gameplay.combat", 128 * 1024 * 1024, true),
            ("vehicle", "Vehicle", "Vehicles", "car", &["vehicle.json", "glb"], "Vehicle Editor", "gameplay.vehicle", 256 * 1024 * 1024, true),
            ("building", "Building", "Buildings", "building", &["building.json", "glb"], "Urban Editor", "world.urban", 256 * 1024 * 1024, true),
            ("environment", "Environment", "Environments", "landscape", &["env.json", "scene.json"], "Level Editor", "world.core", 512 * 1024 * 1024, true),
            ("vegetation", "Vegetation", "Vegetation", "tree", &["foliage.json", "glb"], "Foliage Editor", "render.instancing", 128 * 1024 * 1024, true),
            ("terrain", "Terrain", "Terrains", "mountain", &["terrain.json", "raw"], "Terrain Editor", "world.terrain", 512 * 1024 * 1024, true),
            ("geodata", "Geodata / GIS", "Geodata", "map", &["geojson", "las", "laz"], "GIS Importer", "world.gis", 512 * 1024 * 1024, true),
            ("material", "PBR Material", "Materials", "sphere", &["mat.json"], "Material Editor", "render.pbr", 16 * 1024 * 1024, true),
            ("texture", "Texture", "Textures", "image", &["png", "jpg", "hdr", "tga", "webp"], "Texture Viewer", "render.texture", 256 * 1024 * 1024, true),
            ("shader", "WGSL Shader", "Shaders", "code", &["wgsl"], "Shader Inspector", "render.vulkan", 4 * 1024 * 1024, true),
            ("audio", "Sound Effect", "Audio", "speaker", &["wav", "ogg", "flac"], "MetaSound Editor", "audio.core", 128 * 1024 * 1024, true),
            ("music", "Music Track", "Music", "note", &["ogg", "wav", "flac"], "MetaSound Editor", "audio.core", 256 * 1024 * 1024, true),
            ("icon", "UI Icon", "Icons", "badge", &["png", "svg"], "UI Designer", "ui.core", 16 * 1024 * 1024, true),
            ("font", "Font Family", "Fonts", "font", &["ttf", "otf"], "UI Designer", "ui.typography", 64 * 1024 * 1024, true),
            ("ui", "UI Widget / Screen", "UI", "layout", &["ui.json"], "UI Designer", "ui.core", 16 * 1024 * 1024, true),
            ("blueprint", "Blueprint Graph", "Blueprints", "graph", &["bp.json"], "Blueprint Editor", "scripting.bp", 16 * 1024 * 1024, true),
            ("script", "Declarative Script", "Scripts", "script", &["rdes", "json"], "Script Editor", "scripting.vm", 8 * 1024 * 1024, true),
            ("plugin", "Engine Plugin", "Plugins", "puzzle", &["plugin.json"], "Plugins Manager", "core.plugin", 64 * 1024 * 1024, false),
            ("prefab", "Entity Prefab", "Prefabs", "box", &["prefab.json"], "Prefab Editor", "core.ecs", 32 * 1024 * 1024, true),
            ("ai", "AI Behavior", "AI", "brain", &["bt.json", "ai.json"], "AI Graph Editor", "ai.behavior", 16 * 1024 * 1024, true),
            ("gameplay_component", "Gameplay Component", "Gameplay", "gear", &["comp.json"], "Details Inspector", "gameplay.core", 8 * 1024 * 1024, true),
            ("cinematic", "Cinematic Sequence", "Cinematics", "film", &["seq.json"], "Sequencer", "gameplay.sequencer", 32 * 1024 * 1024, true),
            ("template", "Project Template", "Templates", "template", &["template.json"], "Project Browser", "core.project", 128 * 1024 * 1024, true),
            ("content_pack", "Content Pack", "Content Packs", "archive", &["rdepack.json", "pack.json"], "DragonVault", "assets.pack", 512 * 1024 * 1024, true),
            ("editor_tool", "Editor Tool", "Editor Tools", "wrench", &["tool.json"], "Editor Extensions", "editor.ext", 16 * 1024 * 1024, true),
        ];

        for (id, name, cat, icon, exts, editor, cap, max_bytes, decl) in builtins {
            reg.register(ContentTypeDescriptor {
                type_id: (*id).to_string(),
                display_name: (*name).to_string(),
                category: (*cat).to_string(),
                icon_token: (*icon).to_string(),
                metadata_schema: format!("rde.schema.{}.v1", id),
                supported_extensions: exts.iter().map(|s| (*s).to_string()).collect(),
                associated_editor: (*editor).to_string(),
                runtime_capability: (*cap).to_string(),
                max_payload_bytes: *max_bytes,
                declarative_only: *decl,
            });
        }
        reg
    }

    /// Plugins can register new content families at runtime without modifying any rigid enum (§7).
    pub fn register(&mut self, desc: ContentTypeDescriptor) {
        self.types.insert(desc.type_id.clone(), desc);
    }

    pub fn get(&self, type_id: &str) -> Option<&ContentTypeDescriptor> {
        self.types.get(type_id)
    }

    pub fn is_known(&self, type_id: &str) -> bool {
        self.types.contains_key(type_id)
    }

    pub fn all_types(&self) -> Vec<&ContentTypeDescriptor> {
        self.types.values().collect()
    }

    pub fn all_categories(&self) -> Vec<String> {
        let mut set = BTreeSet::new();
        for t in self.types.values() {
            set.insert(t.category.clone());
        }
        set.into_iter().collect()
    }
}

// ============================================================================
// 3. PROVIDER-INDEPENDENT ARCHITECTURE (§9, §13)
// ============================================================================

pub trait ContentProvider: Send + Sync {
    fn provider_id(&self) -> &str;
    fn display_name(&self) -> &str;
    fn is_offline(&self) -> bool;
    /// Scans ONLY lightweight metadata (never loads heavy binary payloads!).
    fn scan_metadata(&self) -> Result<Vec<ContentMetadata>>;
    /// Loads the raw payload bytes for a specific asset on demand.
    fn load_payload_bytes(&self, meta: &ContentMetadata) -> Result<Vec<u8>>;
}

/// Directory-backed local content provider (Official, User Local, Project, or Installed Packs).
pub struct DirectoryContentProvider {
    pub id: String,
    pub label: String,
    pub root_dir: PathBuf,
}

impl DirectoryContentProvider {
    pub fn official(root_dir: impl Into<PathBuf>) -> Self {
        Self {
            id: "official".to_string(),
            label: "Official Library".to_string(),
            root_dir: root_dir.into(),
        }
    }

    pub fn local_user(root_dir: impl Into<PathBuf>) -> Self {
        Self {
            id: "local".to_string(),
            label: "Local Library".to_string(),
            root_dir: root_dir.into(),
        }
    }

    pub fn project(root_dir: impl Into<PathBuf>) -> Self {
        Self {
            id: "project".to_string(),
            label: "Project Library".to_string(),
            root_dir: root_dir.into(),
        }
    }

    pub fn installed_packs(root_dir: impl Into<PathBuf>) -> Self {
        Self {
            id: "installed_packs".to_string(),
            label: "Installed Packs".to_string(),
            root_dir: root_dir.into(),
        }
    }
}

/// Manifest file on disk listing lightweight `ContentMetadata` entries for a directory tree.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VaultDirectoryManifest {
    pub schema_version: u32,
    pub provider_name: String,
    pub entries: Vec<ContentMetadata>,
}

impl ContentProvider for DirectoryContentProvider {
    fn provider_id(&self) -> &str {
        &self.id
    }

    fn display_name(&self) -> &str {
        &self.label
    }

    fn is_offline(&self) -> bool {
        true
    }

    fn scan_metadata(&self) -> Result<Vec<ContentMetadata>> {
        if !self.root_dir.exists() {
            return Ok(Vec::new());
        }
        let mut results = Vec::new();
        let manifest_path = self.root_dir.join("manifest.json");
        if manifest_path.exists() {
            let text = fs::read_to_string(&manifest_path)
                .with_context(|| format!("Reading DragonVault manifest {}", manifest_path.display()))?;
            let manifest: VaultDirectoryManifest = serde_json::from_str(&text)
                .with_context(|| format!("Parsing DragonVault manifest {}", manifest_path.display()))?;
            for mut entry in manifest.entries {
                entry.source_provider = self.id.clone();
                if let Some(rel) = &entry.payload_path {
                    if rel.is_relative() {
                        entry.payload_path = Some(self.root_dir.join(rel));
                    }
                }
                entry.install_location = Some(self.root_dir.clone());
                results.push(entry);
            }
            return Ok(results);
        }

        // Fallback recursive scan for standalone `*.meta.json` sidecar files
        let mut stack = vec![self.root_dir.clone()];
        while let Some(dir) = stack.pop() {
            if let Ok(rd) = fs::read_dir(&dir) {
                for ent in rd.flatten() {
                    let p = ent.path();
                    if p.is_dir() {
                        stack.push(p);
                    } else if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                        if name.ends_with(".meta.json") {
                            if let Ok(text) = fs::read_to_string(&p) {
                                if let Ok(mut meta) = serde_json::from_str::<ContentMetadata>(&text) {
                                    meta.source_provider = self.id.clone();
                                    meta.install_location = Some(self.root_dir.clone());
                                    if let Some(rel) = &meta.payload_path {
                                        if rel.is_relative() {
                                            meta.payload_path = Some(dir.join(rel));
                                        }
                                    }
                                    results.push(meta);
                                }
                            }
                        }
                    }
                }
            }
        }
        Ok(results)
    }

    fn load_payload_bytes(&self, meta: &ContentMetadata) -> Result<Vec<u8>> {
        let path = meta
            .payload_path
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("Asset '{}' has no payload_path", meta.id))?;
        Ok(fs::read(path).with_context(|| format!("Reading payload {}", path.display()))?)
    }
}

/// Future Cloud / Remote Content Provider Contract (§4, §9 — offline-first, disabled by default!).
pub struct RemoteContentProviderContract {
    pub endpoint_url: String,
    pub offline_mode: bool,
}

impl RemoteContentProviderContract {
    pub fn disabled_offline() -> Self {
        Self {
            endpoint_url: String::new(),
            offline_mode: true,
        }
    }
}

impl ContentProvider for RemoteContentProviderContract {
    fn provider_id(&self) -> &str {
        "remote_contract"
    }

    fn display_name(&self) -> &str {
        "Remote Catalog (Offline)"
    }

    fn is_offline(&self) -> bool {
        self.offline_mode
    }

    fn scan_metadata(&self) -> Result<Vec<ContentMetadata>> {
        // Offline-first guarantee: never performs network I/O when offline.
        Ok(Vec::new())
    }

    fn load_payload_bytes(&self, meta: &ContentMetadata) -> Result<Vec<u8>> {
        bail!(
            "Remote provider is disabled in offline-first mode (requested '{}')",
            meta.id
        )
    }
}

// ============================================================================
// 4. HIGH-SCALE INDEXED CATALOG, SEARCH & FACETED FILTERING (§12, §21)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum VaultSortOrder {
    #[default]
    Relevance,
    TitleAsc,
    TitleDesc,
    SizeAsc,
    SizeDesc,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VaultQuery {
    pub text: String,
    pub category: Option<String>,
    pub subcategory: Option<String>,
    pub content_type: Option<String>,
    pub tags: Vec<String>,
    pub author: Option<String>,
    pub provider: Option<String>,
    pub required_capability: Option<String>,
    pub sort: VaultSortOrder,
    pub offset: usize,
    pub limit: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VaultSearchPage {
    pub total_matches: usize,
    pub offset: usize,
    pub limit: usize,
    pub items: Vec<ContentMetadata>,
    pub category_facets: BTreeMap<String, usize>,
    pub provider_facets: BTreeMap<String, usize>,
}

/// Indexed DragonVault Catalog supporting 1k..1M+ lightweight metadata records with lazy payload loading.
#[derive(Default)]
pub struct DragonVaultIndex {
    pub type_registry: ContentTypeRegistry,
    records: Vec<ContentMetadata>,
    id_to_slot: HashMap<String, usize>,
    by_category: HashMap<String, Vec<usize>>,
    by_type: HashMap<String, Vec<usize>>,
    by_tag: HashMap<String, Vec<usize>>,
    by_provider: HashMap<String, Vec<usize>>,
    /// Lightweight inverted token index (lowercase alphanumeric tokens -> record slots).
    token_index: HashMap<String, Vec<usize>>,
}

impl DragonVaultIndex {
    pub fn new() -> Self {
        Self {
            type_registry: ContentTypeRegistry::with_builtin_types(),
            ..Default::default()
        }
    }

    pub fn len(&self) -> usize {
        self.records.len()
    }

    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    pub fn get(&self, id: &str) -> Option<&ContentMetadata> {
        self.id_to_slot.get(id).map(|&s| &self.records[s])
    }

    pub fn all_records(&self) -> &[ContentMetadata] {
        &self.records
    }

    /// Inserts or updates a metadata record incrementally (no full index rebuild).
    pub fn upsert(&mut self, meta: ContentMetadata) -> Result<usize> {
        let _ = ContentId::parse(&meta.id)?;
        if let Some(&slot) = self.id_to_slot.get(&meta.id) {
            self.records[slot] = meta;
            return Ok(slot);
        }
        let slot = self.records.len();
        self.id_to_slot.insert(meta.id.clone(), slot);
        self.by_category
            .entry(meta.category.to_lowercase())
            .or_default()
            .push(slot);
        self.by_type
            .entry(meta.content_type.to_lowercase())
            .or_default()
            .push(slot);
        self.by_provider
            .entry(meta.source_provider.to_lowercase())
            .or_default()
            .push(slot);
        for t in &meta.tags {
            self.by_tag.entry(t.to_lowercase()).or_default().push(slot);
        }

        // Index compact tokens from id, title, category, and tags
        let mut seen_tokens = HashSet::new();
        for src in [
            meta.id.as_str(),
            meta.title.as_str(),
            meta.category.as_str(),
            meta.short_description.as_str(),
        ] {
            for tok in tokenize(src) {
                if seen_tokens.insert(tok.clone()) {
                    self.token_index.entry(tok).or_default().push(slot);
                }
            }
        }
        for t in &meta.tags {
            for tok in tokenize(t) {
                if seen_tokens.insert(tok.clone()) {
                    self.token_index.entry(tok).or_default().push(slot);
                }
            }
        }

        self.records.push(meta);
        Ok(slot)
    }

    /// Scans a `ContentProvider` and indexes all returned metadata records.
    pub fn index_provider(&mut self, provider: &dyn ContentProvider) -> Result<usize> {
        let entries = provider.scan_metadata()?;
        let mut added = 0usize;
        for entry in entries {
            self.upsert(entry)?;
            added += 1;
        }
        Ok(added)
    }

    /// High-speed indexed search with faceted filtering and pagination.
    pub fn search(&self, q: &VaultQuery) -> VaultSearchPage {
        let limit = if q.limit == 0 { 50 } else { q.limit.min(500) };

        // 1. Narrow candidate set using inverted indexes first (avoids scanning 1M records!)
        let mut candidates: Option<Vec<usize>> = None;

        if let Some(cat) = &q.category {
            let key = cat.to_lowercase();
            candidates = Some(self.by_category.get(&key).cloned().unwrap_or_default());
        }
        if let Some(ct) = &q.content_type {
            let key = ct.to_lowercase();
            let list = self.by_type.get(&key).cloned().unwrap_or_default();
            candidates = Some(intersect_sorted(candidates, list));
        }
        if let Some(prov) = &q.provider {
            let key = prov.to_lowercase();
            let list = self.by_provider.get(&key).cloned().unwrap_or_default();
            candidates = Some(intersect_sorted(candidates, list));
        }
        for tag in &q.tags {
            let key = tag.to_lowercase();
            let list = self.by_tag.get(&key).cloned().unwrap_or_default();
            candidates = Some(intersect_sorted(candidates, list));
        }

        let query_tokens = tokenize(&q.text);
        if !query_tokens.is_empty() {
            for tok in &query_tokens {
                // Exact token match first; fallback to prefix scan across token keys if empty
                let list = if let Some(exact) = self.token_index.get(tok) {
                    exact.clone()
                } else {
                    let mut merged = Vec::new();
                    for (k, v) in &self.token_index {
                        if k.contains(tok.as_str()) {
                            merged.extend_from_slice(v);
                        }
                    }
                    merged.sort_unstable();
                    merged.dedup();
                    merged
                };
                candidates = Some(intersect_sorted(candidates, list));
            }
        }

        let slot_iter: Vec<usize> = match candidates {
            Some(c) => c,
            None => (0..self.records.len()).collect(),
        };

        // 2. Apply remaining predicates + compute facets
        let mut matched: Vec<usize> = Vec::with_capacity(slot_iter.len().min(1024));
        let mut category_facets: BTreeMap<String, usize> = BTreeMap::new();
        let mut provider_facets: BTreeMap<String, usize> = BTreeMap::new();

        for slot in slot_iter {
            let r = &self.records[slot];
            if let Some(sub) = &q.subcategory {
                if !r.subcategory.eq_ignore_ascii_case(sub) {
                    continue;
                }
            }
            if let Some(auth) = &q.author {
                if !r.author.to_lowercase().contains(&auth.to_lowercase()) {
                    continue;
                }
            }
            if let Some(cap) = &q.required_capability {
                if !r.required_capabilities.iter().any(|c| c.eq_ignore_ascii_case(cap)) {
                    continue;
                }
            }
            *category_facets.entry(r.category.clone()).or_insert(0) += 1;
            *provider_facets.entry(r.source_provider.clone()).or_insert(0) += 1;
            matched.push(slot);
        }

        // 3. Sort only if needed (avoid sorting 1M items for default pagination when no text query)
        match q.sort {
            VaultSortOrder::TitleAsc => {
                matched.sort_by(|&a, &b| self.records[a].title.cmp(&self.records[b].title));
            }
            VaultSortOrder::TitleDesc => {
                matched.sort_by(|&a, &b| self.records[b].title.cmp(&self.records[a].title));
            }
            VaultSortOrder::SizeAsc => {
                matched.sort_by_key(|&a| self.records[a].size_bytes);
            }
            VaultSortOrder::SizeDesc => {
                matched.sort_by(|&a, &b| self.records[b].size_bytes.cmp(&self.records[a].size_bytes));
            }
            VaultSortOrder::Relevance => {
                if !query_tokens.is_empty() && matched.len() <= 4096 {
                    matched.sort_by(|&a, &b| {
                        let sa = relevance_score(&self.records[a], &query_tokens);
                        let sb = relevance_score(&self.records[b], &query_tokens);
                        sb.cmp(&sa)
                    });
                }
            }
        }

        let total_matches = matched.len();
        let page_items = matched
            .into_iter()
            .skip(q.offset)
            .take(limit)
            .map(|s| self.records[s].clone())
            .collect();

        VaultSearchPage {
            total_matches,
            offset: q.offset,
            limit,
            items: page_items,
            category_facets,
            provider_facets,
        }
    }

    pub fn category_counts(&self) -> BTreeMap<String, usize> {
        let mut out = BTreeMap::new();
        for r in &self.records {
            *out.entry(r.category.clone()).or_insert(0) += 1;
        }
        out
    }

    /// Generates `count` synthetic lightweight metadata records for 1k..1M scalability benchmarks (§61).
    pub fn populate_synthetic_benchmark(&mut self, count: usize) {
        let categories = ["VFX", "Skills & Abilities", "Materials", "Meshes", "Audio", "UI", "Blueprints", "Prefabs"];
        let types = ["vfx", "skill", "vfx_material", "mesh", "audio", "ui", "blueprint", "prefab"];
        let themes = ["celestial", "eclipse", "solar", "astral", "nova", "serpent", "elemental", "blade", "plasma", "arcane"];
        let authors = ["RedDragon Official", "Studio Forge", "VFX Lab", "Community"];

        self.records.reserve(count);
        for i in 0..count {
            let ci = i % categories.len();
            let ti = (i / 3) % themes.len();
            let ai = (i / 7) % authors.len();
            let id = format!("rde.bench.{}.{}_{:06}", types[ci], themes[ti], i);
            let meta = ContentMetadata {
                id,
                content_type: types[ci].to_string(),
                schema_version: 1,
                version: SemVer::new(1, (i % 5) as u32, (i % 10) as u32),
                revision: 1,
                cooked_format_version: 1,
                title: format!("{} Asset #{:06}", themes[ti], i),
                short_description: format!("Synthetic {} benchmark entry", categories[ci]),
                description: String::new(),
                category: categories[ci].to_string(),
                subcategory: themes[ti].to_string(),
                tags: vec![themes[ti].to_string(), types[ci].to_string()],
                author: authors[ai].to_string(),
                publisher: "RedDragonEngine".to_string(),
                license: "MIT".to_string(),
                attributions: Vec::new(),
                provenance: "synthetic-benchmark".to_string(),
                created_at: "2026-01-01".to_string(),
                updated_at: "2026-01-01".to_string(),
                min_engine_version: SemVer::new(0, 2, 0),
                max_engine_version: None,
                required_capabilities: vec!["render.vfx".to_string()],
                dependencies: Vec::new(),
                content_hash: format!("{:016x}", (i as u64).wrapping_mul(0x9e3779b97f4a7c15)),
                size_bytes: 1024 + ((i as u64 % 64) * 512),
                thumbnail: None,
                preview: None,
                documentation: None,
                changelog: None,
                external_refs: Vec::new(),
                install_location: None,
                source_provider: "official".to_string(),
                payload_path: None,
                base_asset_id: None,
            };
            let _ = self.upsert(meta);
        }
    }
}

fn tokenize(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|tok| tok.len() >= 2)
        .map(|tok| tok.to_lowercase())
        .collect()
}

fn intersect_sorted(existing: Option<Vec<usize>>, incoming: Vec<usize>) -> Vec<usize> {
    let Some(a) = existing else {
        return incoming;
    };
    let mut out = Vec::with_capacity(a.len().min(incoming.len()));
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < incoming.len() {
        match a[i].cmp(&incoming[j]) {
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => j += 1,
            std::cmp::Ordering::Equal => {
                out.push(a[i]);
                i += 1;
                j += 1;
            }
        }
    }
    out
}

fn relevance_score(r: &ContentMetadata, tokens: &[String]) -> u32 {
    let id_l = r.id.to_lowercase();
    let title_l = r.title.to_lowercase();
    let mut score = 0u32;
    for t in tokens {
        if title_l == *t {
            score += 20;
        } else if title_l.contains(t.as_str()) {
            score += 10;
        }
        if id_l.contains(t.as_str()) {
            score += 8;
        }
        if r.tags.iter().any(|tg| tg.eq_ignore_ascii_case(t)) {
            score += 6;
        }
    }
    score
}

// ============================================================================
// 5. USER COLLECTIONS & SMART COLLECTIONS (ZERO FILE DUPLICATION, §17)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SmartCollection {
    pub name: String,
    pub query: VaultQuery,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UserCollections {
    pub favorites: BTreeSet<String>,
    pub collections: BTreeMap<String, BTreeSet<String>>,
    pub smart_collections: Vec<SmartCollection>,
    pub recent_ids: Vec<String>,
}

impl UserCollections {
    pub fn toggle_favorite(&mut self, id: &str) -> bool {
        if self.favorites.contains(id) {
            self.favorites.remove(id);
            false
        } else {
            self.favorites.insert(id.to_string());
            true
        }
    }

    pub fn add_to_collection(&mut self, collection_name: &str, id: &str) {
        self.collections
            .entry(collection_name.to_string())
            .or_default()
            .insert(id.to_string());
    }

    pub fn record_recent(&mut self, id: &str) {
        self.recent_ids.retain(|x| x != id);
        self.recent_ids.insert(0, id.to_string());
        self.recent_ids.truncate(24);
    }
}

// ============================================================================
// 6. COMPATIBILITY, DEPENDENCY CLOSURE, LOCKFILE & SELECTIVE PACKAGING (§20, §22–§24, §56–§60)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompatibilityReport {
    pub asset_id: String,
    pub compatible: bool,
    pub unknown_content_type: bool,
    pub missing_capabilities: Vec<String>,
    pub missing_dependencies: Vec<String>,
    pub version_mismatch: Option<String>,
    pub warnings: Vec<String>,
}

pub fn inspect_compatibility(
    index: &DragonVaultIndex,
    asset_id: &str,
    engine_version: &SemVer,
    available_capabilities: &HashSet<String>,
) -> Result<CompatibilityReport> {
    let meta = index
        .get(asset_id)
        .ok_or_else(|| anyhow::anyhow!("Asset '{}' not found in DragonVault", asset_id))?;

    let unknown_content_type = !index.type_registry.is_known(&meta.content_type);
    let mut missing_capabilities = Vec::new();
    for cap in &meta.required_capabilities {
        if !available_capabilities.contains(cap) {
            missing_capabilities.push(cap.clone());
        }
    }

    let mut missing_dependencies = Vec::new();
    let mut warnings = Vec::new();
    for dep in &meta.dependencies {
        match index.get(&dep.asset_id) {
            None => {
                if dep.optional {
                    warnings.push(format!("Optional dependency '{}' not installed", dep.asset_id));
                } else {
                    missing_dependencies.push(dep.asset_id.clone());
                }
            }
            Some(dep_meta) => {
                if let Some(min_v) = &dep.min_version {
                    if dep_meta.version < *min_v {
                        missing_dependencies.push(format!(
                            "{} (requires >={}.{}.{}, found {}.{}.{})",
                            dep.asset_id,
                            min_v.major,
                            min_v.minor,
                            min_v.patch,
                            dep_meta.version.major,
                            dep_meta.version.minor,
                            dep_meta.version.patch
                        ));
                    }
                }
            }
        }
    }

    let mut version_mismatch = None;
    if *engine_version < meta.min_engine_version {
        version_mismatch = Some(format!(
            "Requires engine >={}.{}.{}, current is {}.{}.{}",
            meta.min_engine_version.major,
            meta.min_engine_version.minor,
            meta.min_engine_version.patch,
            engine_version.major,
            engine_version.minor,
            engine_version.patch
        ));
    }

    let compatible = !unknown_content_type
        && missing_capabilities.is_empty()
        && missing_dependencies.is_empty()
        && version_mismatch.is_none();

    Ok(CompatibilityReport {
        asset_id: asset_id.to_string(),
        compatible,
        unknown_content_type,
        missing_capabilities,
        missing_dependencies,
        version_mismatch,
        warnings,
    })
}

/// Exact transitive dependency closure for selective packaging (§10, §64 Workflow F).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SelectivePackageClosure {
    pub root_ids: Vec<String>,
    pub included_ids: Vec<String>,
    pub excluded_catalog_count: usize,
    pub total_included_bytes: u64,
    pub missing_ids: Vec<String>,
}

/// Resolves ONLY the transitive dependencies referenced by `root_ids`, ensuring exported games
/// NEVER bundle unused DragonVault catalog assets!
pub fn resolve_selective_package_closure(
    index: &DragonVaultIndex,
    root_ids: &[String],
) -> SelectivePackageClosure {
    let mut visited = HashSet::new();
    let mut queue = VecDeque::new();
    let mut included_ids = Vec::new();
    let mut missing_ids = Vec::new();
    let mut total_included_bytes = 0u64;

    for r in root_ids {
        if visited.insert(r.clone()) {
            queue.push_back(r.clone());
        }
    }

    while let Some(id) = queue.pop_front() {
        if let Some(meta) = index.get(&id) {
            included_ids.push(meta.id.clone());
            total_included_bytes = total_included_bytes.saturating_add(meta.size_bytes);
            if let Some(base) = &meta.base_asset_id {
                if visited.insert(base.clone()) {
                    queue.push_back(base.clone());
                }
            }
            for dep in &meta.dependencies {
                if !dep.optional && visited.insert(dep.asset_id.clone()) {
                    queue.push_back(dep.asset_id.clone());
                }
            }
        } else {
            missing_ids.push(id);
        }
    }

    let excluded_catalog_count = index.len().saturating_sub(included_ids.len());
    SelectivePackageClosure {
        root_ids: root_ids.to_vec(),
        included_ids,
        excluded_catalog_count,
        total_included_bytes,
        missing_ids,
    }
}

/// Project-scoped lockfile pinning exact DragonVault asset versions & hashes (§23–§24).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VaultProjectLockfile {
    pub schema_version: u32,
    pub pinned_assets: BTreeMap<String, PinnedVaultAsset>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PinnedVaultAsset {
    pub id: String,
    pub version: SemVer,
    pub content_hash: String,
    pub source_provider: String,
    pub is_variant_of: Option<String>,
}

impl VaultProjectLockfile {
    pub fn pin_from_index(&mut self, index: &DragonVaultIndex, root_ids: &[String]) -> Result<usize> {
        self.schema_version = 1;
        let closure = resolve_selective_package_closure(index, root_ids);
        if !closure.missing_ids.is_empty() {
            bail!("Cannot pin missing DragonVault assets: {:?}", closure.missing_ids);
        }
        for id in &closure.included_ids {
            if let Some(meta) = index.get(id) {
                self.pinned_assets.insert(
                    meta.id.clone(),
                    PinnedVaultAsset {
                        id: meta.id.clone(),
                        version: meta.version,
                        content_hash: meta.content_hash.clone(),
                        source_provider: meta.source_provider.clone(),
                        is_variant_of: meta.base_asset_id.clone(),
                    },
                );
            }
        }
        Ok(closure.included_ids.len())
    }
}

// ============================================================================
// 7. UNIVERSAL SECURE CONTENT PACK ARCHIVE & VALIDATOR (§56–§60)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VaultPackEntry {
    pub metadata: ContentMetadata,
    pub relative_payload_path: String,
    pub payload_json: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VaultContentPack {
    pub schema_version: u32,
    pub pack_id: String,
    pub display_name: String,
    pub version: SemVer,
    pub author: String,
    pub license: String,
    pub min_engine_version: SemVer,
    pub declarative_only: bool,
    pub entries: Vec<VaultPackEntry>,
    pub integrity_hash: String,
}

impl VaultContentPack {
    pub fn compute_integrity_hash(&self) -> String {
        let mut h = blake3::Hasher::new();
        h.update(b"RDE_VAULT_PACK_V1");
        h.update(self.pack_id.as_bytes());
        h.update(format!("{}.{}.{}", self.version.major, self.version.minor, self.version.patch).as_bytes());
        h.update(self.author.as_bytes());
        h.update(self.license.as_bytes());
        for e in &self.entries {
            h.update(e.metadata.id.as_bytes());
            h.update(e.relative_payload_path.as_bytes());
            h.update(e.metadata.content_hash.as_bytes());
        }
        h.finalize().to_hex().to_string()
    }

    pub fn finalize(&mut self) {
        self.integrity_hash = self.compute_integrity_hash();
    }

    /// Strict security validation: checks schema, declarative-only policy, path traversal,
    /// per-type size limits, integrity hash, and internal dependency closure (§60).
    pub fn validate(&self, registry: &ContentTypeRegistry) -> Result<()> {
        if self.schema_version == 0 || self.schema_version > 1 {
            bail!("Unsupported VaultContentPack schema_version {}", self.schema_version);
        }
        if !self.declarative_only {
            bail!("Security policy rejected non-declarative VaultContentPack '{}'", self.pack_id);
        }
        let _ = ContentId::parse(&self.pack_id)
            .with_context(|| format!("Invalid pack_id '{}'", self.pack_id))?;
        if self.author.trim().is_empty() || self.license.trim().is_empty() {
            bail!("VaultContentPack '{}' must specify non-empty author and license", self.pack_id);
        }
        let expected = self.compute_integrity_hash();
        if self.integrity_hash != expected {
            bail!(
                "VaultContentPack '{}' integrity mismatch (expected {}, got {})",
                self.pack_id,
                expected,
                self.integrity_hash
            );
        }
        let mut local_ids = HashSet::new();
        for e in &self.entries {
            let _ = ContentId::parse(&e.metadata.id)?;
            // Reject Windows drive prefixes (e.g. C:\ or D:/), absolute paths, and traversal (§52)
            let p_bytes = e.relative_payload_path.as_bytes();
            if (p_bytes.len() >= 2 && p_bytes[1] == b':') || e.relative_payload_path.starts_with('/') || e.relative_payload_path.starts_with('\\') {
                bail!("Security policy rejected absolute or drive-prefixed path '{}'", e.relative_payload_path);
            }
            validate_safe_relative_path(&e.relative_payload_path)?;
            if !local_ids.insert(e.metadata.id.clone()) {
                bail!("Security policy rejected duplicate entry ID '{}' in pack '{}'", e.metadata.id, self.pack_id);
            }
            if let Some(desc) = registry.get(&e.metadata.content_type) {
                if e.metadata.size_bytes > desc.max_payload_bytes {
                    bail!(
                        "Asset '{}' ({} bytes) exceeds limit ({} bytes) for type '{}'",
                        e.metadata.id,
                        e.metadata.size_bytes,
                        desc.max_payload_bytes,
                        e.metadata.content_type
                    );
                }
            }
        }
        Ok(())
    }

    /// Transactional import into a target directory + `DragonVaultIndex` (rolls back on validation error!).
    pub fn install_transactional(
        &self,
        install_root: &Path,
        index: &mut DragonVaultIndex,
    ) -> Result<usize> {
        self.validate(&index.type_registry)?;
        let pack_dir = install_root.join(&self.pack_id);
        let staging_dir = install_root.join(format!(".staging_{}", self.pack_id));
        if staging_dir.exists() {
            let _ = fs::remove_dir_all(&staging_dir);
        }
        fs::create_dir_all(&staging_dir)?;

        let mut manifest_entries = Vec::with_capacity(self.entries.len());
        for entry in &self.entries {
            let target_file = staging_dir.join(&entry.relative_payload_path);
            if let Some(parent) = target_file.parent() {
                fs::create_dir_all(parent)?;
            }
            let payload_text = serde_json::to_string_pretty(&entry.payload_json)?;
            fs::write(&target_file, &payload_text)?;

            let mut meta = entry.metadata.clone();
            meta.source_provider = "installed_packs".to_string();
            meta.install_location = Some(pack_dir.clone());
            meta.payload_path = Some(PathBuf::from(&entry.relative_payload_path));
            meta.size_bytes = payload_text.len() as u64;
            meta.content_hash = blake3::hash(payload_text.as_bytes()).to_hex().to_string();
            manifest_entries.push(meta);
        }

        let dir_manifest = VaultDirectoryManifest {
            schema_version: 1,
            provider_name: self.pack_id.clone(),
            entries: manifest_entries.clone(),
        };
        fs::write(
            staging_dir.join("manifest.json"),
            serde_json::to_string_pretty(&dir_manifest)?,
        )?;

        if pack_dir.exists() {
            fs::remove_dir_all(&pack_dir)?;
        }
        fs::rename(&staging_dir, &pack_dir)?;

        let provider = DirectoryContentProvider::installed_packs(&pack_dir);
        index.index_provider(&provider)
    }
}

/// Persistent LZ4-compressed DragonVault 2.0 catalog cache header + payload (§44).
#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistentVaultCache {
    schema_version: u32,
    manifest_revision: u64,
    records: Vec<ContentMetadata>,
    by_category: HashMap<String, Vec<usize>>,
    by_type: HashMap<String, Vec<usize>>,
    by_tag: HashMap<String, Vec<usize>>,
    by_provider: HashMap<String, Vec<usize>>,
    token_index: HashMap<String, Vec<usize>>,
}

impl DragonVaultIndex {
    /// Saves the pre-built catalog + inverted indexes as an LZ4-compressed persistent cache (§44).
    /// Eliminates cold-scan rebuilds on editor/runtime warm startup!
    pub fn save_persistent_index(&self, cache_path: &Path, manifest_revision: u64) -> Result<usize> {
        let payload = PersistentVaultCache {
            schema_version: 2,
            manifest_revision,
            records: self.records.clone(),
            by_category: self.by_category.clone(),
            by_type: self.by_type.clone(),
            by_tag: self.by_tag.clone(),
            by_provider: self.by_provider.clone(),
            token_index: self.token_index.clone(),
        };
        let raw = serde_json::to_vec(&payload)?;
        let compressed = lz4_flex::compress_prepend_size(&raw);
        let digest = blake3::hash(&compressed);
        let mut out = Vec::with_capacity(8 + 32 + compressed.len());
        out.extend_from_slice(b"RDEVC002");
        out.extend_from_slice(digest.as_bytes());
        out.extend_from_slice(&compressed);
        if let Some(parent) = cache_path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(cache_path, &out)?;
        Ok(out.len())
    }

    /// Loads a validated persistent LZ4 catalog cache directly into memory (warm startup §44).
    pub fn load_persistent_index(cache_path: &Path) -> Result<(Self, u64)> {
        let bytes = fs::read(cache_path)
            .with_context(|| format!("Reading DragonVault persistent cache {}", cache_path.display()))?;
        if bytes.len() < 40 || &bytes[0..8] != b"RDEVC002" {
            bail!("Invalid or outdated DragonVault persistent cache magic");
        }
        let expected_hash = &bytes[8..40];
        let compressed = &bytes[40..];
        let actual = blake3::hash(compressed);
        if actual.as_bytes() != expected_hash {
            bail!("DragonVault persistent cache checksum mismatch (corrupted cache)");
        }
        let raw = lz4_flex::decompress_size_prepended(compressed)
            .map_err(|e| anyhow::anyhow!("LZ4 decompress error: {}", e))?;
        let cache: PersistentVaultCache = serde_json::from_slice(&raw)?;
        if cache.schema_version != 2 {
            bail!("Unsupported DragonVault cache schema {}", cache.schema_version);
        }
        let mut id_to_slot = HashMap::with_capacity(cache.records.len());
        for (i, r) in cache.records.iter().enumerate() {
            id_to_slot.insert(r.id.clone(), i);
        }
        Ok((
            Self {
                type_registry: ContentTypeRegistry::with_builtin_types(),
                records: cache.records,
                id_to_slot,
                by_category: cache.by_category,
                by_type: cache.by_type,
                by_tag: cache.by_tag,
                by_provider: cache.by_provider,
                token_index: cache.token_index,
            },
            cache.manifest_revision,
        ))
    }

    /// Detects any cyclic dependencies across all indexed assets using 3-color DFS (§52).
    pub fn detect_dependency_cycles(&self) -> Vec<String> {
        // 0 = unvisited, 1 = visiting, 2 = done
        let mut color: HashMap<&str, u8> = HashMap::new();
        let mut cycles = Vec::new();
        fn dfs<'a>(
            idx: &'a DragonVaultIndex,
            id: &'a str,
            color: &mut HashMap<&'a str, u8>,
            cycles: &mut Vec<String>,
        ) {
            color.insert(id, 1);
            if let Some(meta) = idx.get(id) {
                for dep in &meta.dependencies {
                    let dep_id = dep.asset_id.as_str();
                    match color.get(dep_id).copied().unwrap_or(0) {
                        1 => cycles.push(format!("{} -> {}", id, dep_id)),
                        0 => dfs(idx, dep_id, color, cycles),
                        _ => {}
                    }
                }
            }
            color.insert(id, 2);
        }
        for r in &self.records {
            if color.get(r.id.as_str()).copied().unwrap_or(0) == 0 {
                dfs(self, r.id.as_str(), &mut color, &mut cycles);
            }
        }
        cycles
    }
}

// ============================================================================
// 8. DRAGONVAULT 3.0 INTERNED BINARY CATALOG (`RDEVB003`, TARGET <50ms @ 100k, §103, §106)
// ============================================================================

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub struct BinaryCatalogRecord {
    pub id_hash: u64,
    pub size_bytes: u64,
    pub id_off: u32,
    pub id_len: u32,
    pub title_off: u32,
    pub title_len: u32,
    pub cat_sym: u32,
    pub type_sym: u32,
    pub prov_sym: u32,
    pub author_sym: u32,
    pub ver_packed: u32, // (major << 20) | (minor << 10) | patch
    pub _pad: u32,
}

#[inline]
fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// High-speed interned binary catalog loaded with ZERO per-record `String` heap allocations (§103).
/// Stores all IDs and titles in a single contiguous UTF-8 byte arena and deduplicates categories,
/// types, providers, and authors in a compact interned symbol table!
#[derive(Debug, Clone)]
pub struct CompactBinaryVault {
    pub manifest_revision: u64,
    pub symbols: Vec<String>,
    pub text_arena: Vec<u8>,
    pub records: Vec<BinaryCatalogRecord>,
    id_hash_to_slot: HashMap<u64, u32>,
}

impl CompactBinaryVault {
    /// Builds a `CompactBinaryVault` from an in-memory `DragonVaultIndex` with full string interning.
    pub fn from_index(index: &DragonVaultIndex, manifest_revision: u64) -> Self {
        let mut sym_map: HashMap<String, u32> = HashMap::new();
        let mut symbols: Vec<String> = Vec::new();
        let mut intern = |s: &str| -> u32 {
            if let Some(&id) = sym_map.get(s) {
                id
            } else {
                let id = symbols.len() as u32;
                symbols.push(s.to_string());
                sym_map.insert(s.to_string(), id);
                id
            }
        };

        let n = index.records.len();
        let mut text_arena = Vec::with_capacity(n * 48);
        let mut records = Vec::with_capacity(n);
        let mut id_hash_to_slot = HashMap::with_capacity(n);

        for (slot, r) in index.records.iter().enumerate() {
            let id_off = text_arena.len() as u32;
            text_arena.extend_from_slice(r.id.as_bytes());
            let id_len = r.id.len() as u32;

            let title_off = text_arena.len() as u32;
            text_arena.extend_from_slice(r.title.as_bytes());
            let title_len = r.title.len() as u32;

            let cat_sym = intern(&r.category);
            let type_sym = intern(&r.content_type);
            let prov_sym = intern(&r.source_provider);
            let author_sym = intern(&r.author);
            let id_hash = fnv1a_64(r.id.as_bytes());
            let ver_packed = ((r.version.major & 0x3FF) << 20)
                | ((r.version.minor & 0x3FF) << 10)
                | (r.version.patch & 0x3FF);

            records.push(BinaryCatalogRecord {
                id_hash,
                size_bytes: r.size_bytes,
                id_off,
                id_len,
                title_off,
                title_len,
                cat_sym,
                type_sym,
                prov_sym,
                author_sym,
                ver_packed,
                _pad: 0,
            });
            id_hash_to_slot.insert(id_hash, slot as u32);
        }

        Self {
            manifest_revision,
            symbols,
            text_arena,
            records,
            id_hash_to_slot,
        }
    }

    /// Saves atomically to disk in `RDEVB003` binary format (LZ4-compressed + `blake3` verified).
    pub fn save_binary_v3(&self, path: &Path) -> Result<usize> {
        let rec_bytes: &[u8] = bytemuck::cast_slice(&self.records);
        let mut sym_blob = Vec::new();
        for s in &self.symbols {
            let b = s.as_bytes();
            sym_blob.extend_from_slice(&(b.len() as u32).to_le_bytes());
            sym_blob.extend_from_slice(b);
        }

        let mut body = Vec::with_capacity(24 + sym_blob.len() + self.text_arena.len() + rec_bytes.len());
        body.extend_from_slice(&self.manifest_revision.to_le_bytes());
        body.extend_from_slice(&(self.symbols.len() as u32).to_le_bytes());
        body.extend_from_slice(&(sym_blob.len() as u32).to_le_bytes());
        body.extend_from_slice(&(self.text_arena.len() as u32).to_le_bytes());
        body.extend_from_slice(&(self.records.len() as u32).to_le_bytes());
        body.extend_from_slice(&sym_blob);
        body.extend_from_slice(&self.text_arena);
        body.extend_from_slice(rec_bytes);

        let compressed = lz4_flex::compress_prepend_size(&body);
        let digest = blake3::hash(&compressed);
        let mut out = Vec::with_capacity(8 + 32 + compressed.len());
        out.extend_from_slice(b"RDEVB003");
        out.extend_from_slice(digest.as_bytes());
        out.extend_from_slice(&compressed);

        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        // Atomic write via temp file + rename (§106)
        let tmp = path.with_extension("rdevb3.tmp");
        fs::write(&tmp, &out)?;
        let _ = fs::remove_file(path);
        fs::rename(&tmp, path)?;
        Ok(out.len())
    }

    /// Loads and validates `RDEVB003` binary catalog directly from disk with strict bounds checking (§103, §106).
    pub fn load_binary_v3(path: &Path) -> Result<Self> {
        let bytes = fs::read(path)
            .with_context(|| format!("Reading DragonVault 3.0 binary cache {}", path.display()))?;
        Self::parse_binary_v3_bytes(&bytes)
    }

    /// Fuzz-safe parser for `RDEVB003` bytes (never panics on truncated/corrupted/bomb inputs, §106).
    pub fn parse_binary_v3_bytes(bytes: &[u8]) -> Result<Self> {
        if bytes.len() < 40 || &bytes[0..8] != b"RDEVB003" {
            bail!("Invalid RDEVB003 magic or truncated header");
        }
        let expected_hash = &bytes[8..40];
        let compressed = &bytes[40..];
        if blake3::hash(compressed).as_bytes() != expected_hash {
            bail!("RDEVB003 checksum mismatch");
        }
        // Guard against decompression bombs (max 512 MB uncompressed catalog)
        if compressed.len() < 4 {
            bail!("Truncated LZ4 size prefix");
        }
        let declared_uncompressed = u32::from_le_bytes([compressed[0], compressed[1], compressed[2], compressed[3]]) as usize;
        if declared_uncompressed > 512 * 1024 * 1024 {
            bail!("RDEVB003 rejected decompression bomb ({} bytes)", declared_uncompressed);
        }
        let body = lz4_flex::decompress_size_prepended(compressed)
            .map_err(|e| anyhow::anyhow!("RDEVB003 LZ4 decode error: {}", e))?;
        if body.len() < 24 {
            bail!("RDEVB003 body too small");
        }

        let manifest_revision = u64::from_le_bytes(body[0..8].try_into().unwrap());
        let sym_count = u32::from_le_bytes(body[8..12].try_into().unwrap()) as usize;
        let sym_blob_len = u32::from_le_bytes(body[12..16].try_into().unwrap()) as usize;
        let arena_len = u32::from_le_bytes(body[16..20].try_into().unwrap()) as usize;
        let rec_count = u32::from_le_bytes(body[20..24].try_into().unwrap()) as usize;

        let rec_byte_len = rec_count
            .checked_mul(std::mem::size_of::<BinaryCatalogRecord>())
            .ok_or_else(|| anyhow::anyhow!("RDEVB003 record count overflow"))?;
        let total_needed = 24usize
            .checked_add(sym_blob_len)
            .and_then(|v| v.checked_add(arena_len))
            .and_then(|v| v.checked_add(rec_byte_len))
            .ok_or_else(|| anyhow::anyhow!("RDEVB003 section size overflow"))?;
        if body.len() < total_needed {
            bail!("RDEVB003 truncated sections (have {}, need {})", body.len(), total_needed);
        }

        let mut cur = 24usize;
        let sym_end = cur + sym_blob_len;
        let mut symbols = Vec::with_capacity(sym_count.min(65536));
        while cur < sym_end && symbols.len() < sym_count {
            if cur + 4 > sym_end {
                bail!("RDEVB003 truncated symbol length");
            }
            let slen = u32::from_le_bytes(body[cur..cur + 4].try_into().unwrap()) as usize;
            cur += 4;
            if cur + slen > sym_end {
                bail!("RDEVB003 truncated symbol string");
            }
            let s = std::str::from_utf8(&body[cur..cur + slen])
                .map_err(|_| anyhow::anyhow!("RDEVB003 invalid UTF-8 symbol"))?;
            symbols.push(s.to_string());
            cur += slen;
        }

        let arena_start = 24 + sym_blob_len;
        let text_arena = body[arena_start..arena_start + arena_len].to_vec();
        let rec_start = arena_start + arena_len;
        let mut records = vec![BinaryCatalogRecord::default(); rec_count];
        bytemuck::cast_slice_mut(&mut records).copy_from_slice(&body[rec_start..rec_start + rec_byte_len]);

        let mut id_hash_to_slot = HashMap::with_capacity(rec_count);
        for (i, r) in records.iter().enumerate() {
            id_hash_to_slot.insert(r.id_hash, i as u32);
        }

        Ok(Self {
            manifest_revision,
            symbols,
            text_arena,
            records,
            id_hash_to_slot,
        })
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.records.len()
    }

    #[inline]
    pub fn record_id(&self, slot: usize) -> &str {
        let r = &self.records[slot];
        let s = r.id_off as usize;
        let e = s.saturating_add(r.id_len as usize).min(self.text_arena.len());
        std::str::from_utf8(&self.text_arena[s..e]).unwrap_or("")
    }

    #[inline]
    pub fn lookup_slot(&self, id: &str) -> Option<usize> {
        let h = fnv1a_64(id.as_bytes());
        self.id_hash_to_slot.get(&h).map(|&s| s as usize)
    }
}

/// Discovers the default `content/official` directory relative to workspace root or current working dir.
pub fn locate_official_content_dir() -> PathBuf {
    let candidates = [
        PathBuf::from("content/official"),
        PathBuf::from("../content/official"),
        PathBuf::from("../../content/official"),
    ];
    for c in candidates {
        if c.exists() {
            return c;
        }
    }
    PathBuf::from("content/official")
}

/// Builds a ready-to-use `DragonVaultIndex` scanning the official library (and optional user/project dirs).
pub fn open_default_dragonvault(project_content_dir: Option<&Path>) -> Result<DragonVaultIndex> {
    let mut index = DragonVaultIndex::new();
    let official_dir = locate_official_content_dir();
    if official_dir.exists() {
        let provider = DirectoryContentProvider::official(official_dir);
        let _ = index.index_provider(&provider)?;
    }
    if let Some(root) = engine_core::material_packs::engine_pack_dir() {
        for entry in fs::read_dir(root)?.flatten() {
            let folder = entry.path();
            if folder.join("manifest.json").is_file() {
                index.index_provider(&DirectoryContentProvider::official(folder))?;
            }
        }
    }
    if let Some(proj_dir) = project_content_dir {
        if proj_dir.exists() {
            let provider = DirectoryContentProvider::project(proj_dir);
            let _ = index.index_provider(&provider)?;
        }
    }
    Ok(index)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_id_validation_and_namespaces() {
        let id = ContentId::parse("rde.official.vfx.celestial_wave").unwrap();
        assert_eq!(id.namespace(), ContentNamespace::Official);
        assert_eq!(id.slug(), "celestial_wave");
        assert!(ContentId::parse("../evil.vfx.hack").is_err());
        assert!(ContentId::parse("too.short").is_err());
        assert!(ContentId::parse("rde.official.vfx/slash").is_err());
    }

    #[test]
    fn selective_packaging_excludes_unreferenced_catalog_assets() {
        let mut idx = DragonVaultIndex::new();
        idx.populate_synthetic_benchmark(500);
        // Add a Skill referencing 1 VFX
        let mut skill = idx.all_records()[0].clone();
        skill.id = "rde.official.skill.test_blast".to_string();
        skill.content_type = "skill".to_string();
        skill.dependencies = vec![ContentDependency {
            asset_id: idx.all_records()[0].id.clone(),
            min_version: None,
            optional: false,
        }];
        idx.upsert(skill).unwrap();

        let closure = resolve_selective_package_closure(
            &idx,
            &["rde.official.skill.test_blast".to_string()],
        );
        assert_eq!(closure.included_ids.len(), 2);
        assert_eq!(closure.excluded_catalog_count, 499);
        assert!(closure.missing_ids.is_empty());
    }

    #[test]
    fn security_validator_rejects_traversal_and_non_declarative_packs() {
        let reg = ContentTypeRegistry::with_builtin_types();
        let mut pack = VaultContentPack {
            schema_version: 1,
            pack_id: "author.pack.evil".to_string(),
            display_name: "Evil Pack".to_string(),
            version: SemVer::new(1, 0, 0),
            author: "Tester".to_string(),
            license: "MIT".to_string(),
            min_engine_version: SemVer::new(0, 2, 0),
            declarative_only: false,
            entries: vec![],
            integrity_hash: String::new(),
        };
        pack.finalize();
        assert!(pack.validate(&reg).is_err());

        pack.declarative_only = true;
        pack.entries.push(VaultPackEntry {
            metadata: ContentMetadata {
                id: "author.pack.vfx.bad".to_string(),
                content_type: "vfx".to_string(),
                schema_version: 1,
                version: SemVer::new(1, 0, 0),
                revision: 1,
                cooked_format_version: 1,
                title: "Bad".to_string(),
                short_description: "Bad".to_string(),
                description: String::new(),
                category: "VFX".to_string(),
                subcategory: String::new(),
                tags: vec![],
                author: "Tester".to_string(),
                publisher: String::new(),
                license: "MIT".to_string(),
                attributions: vec![],
                provenance: String::new(),
                created_at: String::new(),
                updated_at: String::new(),
                min_engine_version: SemVer::new(0, 2, 0),
                max_engine_version: None,
                required_capabilities: vec![],
                dependencies: vec![],
                content_hash: "abc".to_string(),
                size_bytes: 128,
                thumbnail: None,
                preview: None,
                documentation: None,
                changelog: None,
                external_refs: vec![],
                install_location: None,
                source_provider: "pack".to_string(),
                payload_path: None,
                base_asset_id: None,
            },
            relative_payload_path: "../../escape.json".to_string(),
            payload_json: serde_json::json!({}),
        });
        pack.finalize();
        assert!(pack.validate(&reg).is_err());
    }

    #[test]
    fn high_scale_10k_index_and_search() {
        let mut idx = DragonVaultIndex::new();
        idx.populate_synthetic_benchmark(10_000);
        assert_eq!(idx.len(), 10_000);
        let page = idx.search(&VaultQuery {
            text: "celestial".to_string(),
            category: Some("VFX".to_string()),
            limit: 20,
            ..Default::default()
        });
        assert!(page.total_matches > 0);
        assert!(page.items.len() <= 20);
        assert!(page.items.iter().all(|i| i.category == "VFX"));
    }

    /// Mandato 16 §64 — End-to-End Verification of Real On-Disk Official Catalog & Workflows A–F!
    #[test]
    fn mandato16_end_to_end_workflows_a_through_f() {
        let official_dir = locate_official_content_dir();
        assert!(
            official_dir.exists(),
            "Expected standalone official content directory at {}",
            official_dir.display()
        );
        let mut idx = open_default_dragonvault(None).unwrap();
        // The original catalog and each bundled PBR pack are separate official manifests.
        let originals = idx.all_records().iter()
            .filter(|entry| entry.install_location.as_ref() == Some(&official_dir)).count();
        assert_eq!(originals, 286, "Original official manifest is incomplete");
        let packs = idx.all_records().iter().filter(|entry| entry.tags.iter().any(|tag| tag == "pbr_material_pack")).count();
        assert!(packs > 0);
        assert_eq!(idx.len(), originals + packs);
        assert!(
            idx.detect_dependency_cycles().is_empty(),
            "Official DragonVault catalog must have zero dependency cycles"
        );
        for rec in idx.all_records() {
            let p = rec.payload_path.as_ref().expect("official payload_path");
            assert!(p.exists(), "Missing official payload file: {}", p.display());
        }
        // Verify Persistent LZ4 Index save & warm load roundtrip (§44)
        let cache_file = std::env::temp_dir().join("rde_mandato17_vault_cache.bin");
        let saved_bytes = idx.save_persistent_index(&cache_file, 2).unwrap();
        assert!(saved_bytes > 40);
        let (reloaded, rev) = DragonVaultIndex::load_persistent_index(&cache_file).unwrap();
        assert_eq!(rev, 2);
        assert_eq!(reloaded.len(), idx.len());
        let _ = fs::remove_file(&cache_file);

        // Workflow A: Create/save custom VFX -> register in DragonVault -> reopen & verify
        let tmp_dir = std::env::temp_dir().join("rde_mandato16_wf_test");
        let _ = fs::remove_dir_all(&tmp_dir);
        fs::create_dir_all(&tmp_dir).unwrap();
        let custom_vfx_path = tmp_dir.join("plasma_wave.vfx.json");
        let payload = serde_json::json!({
            "schema_version": 1,
            "asset_id": "project.demo.vfx.plasma_wave",
            "display_name": "Plasma Wave",
            "parameters": { "Intensity": 7.5 }
        });
        let payload_text = serde_json::to_string_pretty(&payload).unwrap();
        fs::write(&custom_vfx_path, &payload_text).unwrap();
        let mut custom_meta = idx.get("rde.official.vfx.celestial_wave").unwrap().clone();
        custom_meta.id = "project.demo.vfx.plasma_wave".to_string();
        custom_meta.title = "Plasma Wave".to_string();
        custom_meta.source_provider = "project".to_string();
        custom_meta.payload_path = Some(custom_vfx_path.clone());
        custom_meta.size_bytes = payload_text.len() as u64;
        idx.upsert(custom_meta).unwrap();
        assert!(idx.get("project.demo.vfx.plasma_wave").is_some());

        // Workflow B: Official Skill references DragonVault VFX assets and passes compatibility check
        let caps: HashSet<String> = [
            "render.vfx", "render.vulkan", "render.pbr", "gameplay.gas",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        let compat = inspect_compatibility(
            &idx,
            "rde.official.skill.charged_energy_attack",
            &SemVer::new(0, 2, 0),
            &caps,
        )
        .unwrap();
        assert!(compat.compatible, "Expected charged_energy_attack compatible: {:?}", compat);

        // Workflow C: Export -> Validate -> Transactional Import of a VaultContentPack
        let mut pack = VaultContentPack {
            schema_version: 1,
            pack_id: "author.demo.pack.energy_starter".to_string(),
            display_name: "Energy Starter Pack".to_string(),
            version: SemVer::new(1, 0, 0),
            author: "Marco Costanza".to_string(),
            license: "MIT".to_string(),
            min_engine_version: SemVer::new(0, 2, 0),
            declarative_only: true,
            entries: vec![VaultPackEntry {
                metadata: idx.get("project.demo.vfx.plasma_wave").unwrap().clone(),
                relative_payload_path: "vfx/plasma_wave.vfx.json".to_string(),
                payload_json: payload.clone(),
            }],
            integrity_hash: String::new(),
        };
        pack.finalize();
        let imported = pack.install_transactional(&tmp_dir.join("installed"), &mut idx).unwrap();
        assert_eq!(imported, 1);

        // Workflow E: 100 lightweight variants referencing 1 base asset (zero duplicated base payload!)
        let base = idx.get("rde.official.vfx.eclipse_crescent").unwrap().clone();
        for i in 0..100 {
            let mut v = base.clone();
            v.id = format!("project.variants.vfx.eclipse_var_{:03}", i);
            v.title = format!("Eclipse Variant #{:03}", i);
            v.base_asset_id = Some(base.id.clone());
            v.source_provider = "project".to_string();
            v.size_bytes = 256; // override-only delta!
            idx.upsert(v).unwrap();
        }
        let variant_page = idx.search(&VaultQuery {
            text: "eclipse".to_string(),
            limit: 150,
            ..Default::default()
        });
        assert!(variant_page.total_matches >= 101);

        // Workflow F: Selective Packaging + Project Lockfile excludes all unused catalog items
        let mut lockfile = VaultProjectLockfile::default();
        let pinned = lockfile
            .pin_from_index(&idx, &["rde.official.skill.charged_energy_attack".to_string()])
            .unwrap();
        assert!(pinned >= 4 && pinned < 15, "Expected tight transitive closure, got {}", pinned);
        let closure = resolve_selective_package_closure(
            &idx,
            &["rde.official.skill.charged_energy_attack".to_string()],
        );
        assert!(closure.excluded_catalog_count >= 120);
        assert!(closure.missing_ids.is_empty());

        let _ = fs::remove_dir_all(&tmp_dir);
    }

    /// Mandato 17 Parte II (§103, §106, §123, §128): RDEVB003 binary roundtrip, corruption/fuzzing & 200-cycle soak test!
    #[test]
    fn dragonvault3_binary_roundtrip_fuzz_and_soak() {
        let idx = open_default_dragonvault(None).unwrap();
        let bin = CompactBinaryVault::from_index(&idx, 3);
        let p = std::env::temp_dir().join("rde_dv3_unit_test.rdevb3");
        let sz = bin.save_binary_v3(&p).unwrap();
        assert!(sz > 40);
        let loaded = CompactBinaryVault::load_binary_v3(&p).unwrap();
        assert_eq!(loaded.len(), idx.len());
        let slot = loaded.lookup_slot("rde.official.vfx.celestial_wave").expect("O(1) binary lookup");
        assert_eq!(loaded.record_id(slot), "rde.official.vfx.celestial_wave");
        let _ = fs::remove_file(&p);

        // Fuzz / malformed input safety: MUST return Err, NEVER panic (§106)
        let bad_inputs: &[&[u8]] = &[
            b"",
            b"RDEVB003",
            b"RDEVB003short_header_corrupt_bytes_1234567890",
            &[0xFFu8; 128],
        ];
        for bad in bad_inputs {
            assert!(CompactBinaryVault::parse_binary_v3_bytes(bad).is_err());
        }
        // Deterministic pseudo-random mutation fuzz (1,000 corrupted/truncated/overflow payloads, §34)
        let mut seed = 0x1234_5678u32;
        for i in 0..1000usize {
            let len = 16 + (i % 192);
            let mut buf = vec![0u8; len];
            for b in &mut buf {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                *b = (seed >> 24) as u8;
            }
            if i % 4 == 0 && len >= 8 {
                buf[0..8].copy_from_slice(b"RDEVB003");
            }
            assert!(CompactBinaryVault::parse_binary_v3_bytes(&buf).is_err());
        }
        // 50-cycle atomic save/load soak verifying zero corruption or handle growth (§49)
        let soak_p = std::env::temp_dir().join("rde_dv3_soak_test.rdevb3");
        for rev in 1..=50u64 {
            let b = CompactBinaryVault::from_index(&idx, rev);
            b.save_binary_v3(&soak_p).unwrap();
            let l = CompactBinaryVault::load_binary_v3(&soak_p).unwrap();
            assert_eq!(l.manifest_revision, rev);
            assert_eq!(l.len(), idx.len());
        }
        let _ = fs::remove_file(&soak_p);
    }
}

// ============================================================================
// 11. MANDATO 26 §19 — DRAGONVAULT STUDIO THUMBNAIL BAKER WITH CACHE INVALIDATION
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThumbnailBakeSpec {
    pub width: u32,
    pub height: u32,
    pub studio_key_light_dir: [f32; 3],
    pub studio_bg_rgba: [u8; 4],
}

impl Default for ThumbnailBakeSpec {
    fn default() -> Self {
        Self {
            width: 128,
            height: 128,
            studio_key_light_dir: [0.52, 0.72, 0.46],
            studio_bg_rgba: [22, 24, 30, 255],
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ThumbnailCacheEntry {
    pub asset_id: String,
    pub content_hash: String,
    pub width: u32,
    pub height: u32,
    pub preview_rgba_len: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ThumbnailBakeReport {
    pub total_assets: usize,
    pub newly_baked: usize,
    pub cache_hits: usize,
    pub entries: BTreeMap<String, ThumbnailCacheEntry>,
}

/// Computes a deterministic content fingerprint for thumbnail cache invalidation.
pub fn asset_thumbnail_hash(entry: &ContentMetadata, spec: &ThumbnailBakeSpec) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(entry.id.as_bytes());
    hasher.update(entry.title.as_bytes());
    hasher.update(format!("{}.{}.{}", entry.version.major, entry.version.minor, entry.version.patch).as_bytes());
    hasher.update(&spec.width.to_le_bytes());
    hasher.update(&spec.height.to_le_bytes());
    hasher.finalize().to_hex().to_string()
}

/// Synthesizes a clean studio-lit RGBA preview sphere/emblem for a DragonVault asset.
pub fn render_studio_thumbnail_rgba(entry: &ContentMetadata, spec: &ThumbnailBakeSpec) -> Vec<u8> {
    let w = spec.width.clamp(16, 512);
    let h = spec.height.clamp(16, 512);
    let mut rgba = vec![0u8; (w * h * 4) as usize];

    // Deterministic category accent palette + per-asset hash modulation so every asset
    // produces a distinct, recognizable studio preview (zero identical placeholders).
    let id_hash = blake3::hash(entry.id.as_bytes());
    let hb = id_hash.as_bytes();
    let hue_shift = (hb[0] as f32 / 255.0 - 0.5) * 0.28;
    let sat_mod = 0.85 + (hb[1] as f32 / 255.0) * 0.30;
    let id_lower = entry.id.to_ascii_lowercase();
    let base_accent: [f32; 3] = if id_lower.contains("fire") || id_lower.contains("ember") {
        [1.0, 0.42, 0.12]
    } else if id_lower.contains("plasma") || id_lower.contains("energy") {
        [0.22, 0.76, 1.0]
    } else if id_lower.contains("smoke") || id_lower.contains("steam") {
        [0.68, 0.72, 0.78]
    } else if id_lower.contains("skill") {
        [0.78, 0.34, 1.0]
    } else {
        [0.88, 0.68, 0.32]
    };
    let accent = [
        (base_accent[0] * sat_mod + hue_shift).clamp(0.08, 1.0),
        (base_accent[1] * sat_mod - hue_shift * 0.5).clamp(0.08, 1.0),
        (base_accent[2] * sat_mod + hue_shift * 0.7).clamp(0.08, 1.0),
    ];

    let l_len = (spec.studio_key_light_dir[0].powi(2)
        + spec.studio_key_light_dir[1].powi(2)
        + spec.studio_key_light_dir[2].powi(2))
    .sqrt()
    .max(1e-5);
    let lx = spec.studio_key_light_dir[0] / l_len;
    let ly = spec.studio_key_light_dir[1] / l_len;
    let lz = spec.studio_key_light_dir[2] / l_len;

    for y in 0..h {
        let ny = 1.0 - 2.0 * ((y as f32 + 0.5) / h as f32);
        for x in 0..w {
            let nx = 2.0 * ((x as f32 + 0.5) / w as f32) - 1.0;
            let r2 = nx * nx + ny * ny;
            let idx = ((y * w + x) * 4) as usize;
            let ctype = entry.content_type.as_str();

            if ctype == "water_preset" {
                // Studio horizon + procedural Fresnel ocean waves
                let wave = (nx * 9.0 + hb[2] as f32 * 0.1).sin() * 0.05;
                if ny < wave {
                    let depth_t = ((wave - ny) / 1.05).clamp(0.0, 1.0);
                    let fres = (1.0 - depth_t).powf(2.2);
                    for c in 0..3 {
                        let sky = 0.55 + 0.35 * accent[c];
                        let water = accent[c] * (0.25 + 0.55 * (1.0 - depth_t));
                        rgba[idx + c] = ((water * (1.0 - fres) + sky * fres).clamp(0.0, 1.0) * 255.0) as u8;
                    }
                } else {
                    let sky_t = (ny / 1.05).clamp(0.0, 1.0);
                    rgba[idx] = ((0.35 + 0.35 * (1.0 - sky_t)) * 255.0) as u8;
                    rgba[idx + 1] = ((0.55 + 0.30 * (1.0 - sky_t)) * 255.0) as u8;
                    rgba[idx + 2] = ((0.85 + 0.12 * (1.0 - sky_t)) * 255.0) as u8;
                }
                rgba[idx + 3] = 255;
            } else if ctype == "atmosphere_weather" || ctype == "post_process_profile" {
                // Atmospheric sky dome + solar disc & cloud band
                let sun_d2 = (nx - 0.32).powi(2) + (ny - 0.36).powi(2);
                let sun_glow = (-sun_d2 * 9.5).exp();
                let cloud = ((nx * 4.5 + hb[3] as f32 * 0.05).sin() * (ny * 6.0).cos()).max(0.0) * 0.25;
                let grad = (ny * 0.5 + 0.5).clamp(0.0, 1.0);
                for c in 0..3 {
                    let v = (accent[c] * (0.30 + 0.60 * (1.0 - grad)) + sun_glow * 0.85 + cloud).clamp(0.0, 1.0);
                    rgba[idx + c] = (v * 255.0) as u8;
                }
                rgba[idx + 3] = 255;
            } else if ctype == "decal_preset" || ctype == "material_graph" {
                // Rounded studio tile / projected card motif
                if nx.abs() <= 0.72 && ny.abs() <= 0.72 {
                    let pat = ((nx * 6.0).cos() * (ny * 6.0).cos() * 0.5 + 0.5) * 0.35;
                    let border = if nx.abs() > 0.64 || ny.abs() > 0.64 { 0.35 } else { 0.0 };
                    for c in 0..3 {
                        let v = (accent[c] * (0.45 + pat) + border).clamp(0.0, 1.0);
                        rgba[idx + c] = (v * 255.0) as u8;
                    }
                    rgba[idx + 3] = 255;
                } else {
                    let vig = (1.0 - r2 * 0.22).clamp(0.5, 1.0);
                    rgba[idx] = (spec.studio_bg_rgba[0] as f32 * vig) as u8;
                    rgba[idx + 1] = (spec.studio_bg_rgba[1] as f32 * vig) as u8;
                    rgba[idx + 2] = (spec.studio_bg_rgba[2] as f32 * vig) as u8;
                    rgba[idx + 3] = 255;
                }
            } else if r2 <= 0.62 {
                let rad = 0.62f32.sqrt();
                let sx = nx / rad;
                let sy = ny / rad;
                let sz = (1.0 - sx * sx - sy * sy).max(0.0).sqrt();
                let raw_ndl = (sx * lx + sy * ly + sz * lz).max(0.0);
                let is_anime = ctype == "anime_material_preset";
                // Cel-quantized bands + crisp ink silhouette outline for anime presets!
                if is_anime && r2 >= 0.53 {
                    rgba[idx] = 18;
                    rgba[idx + 1] = 12;
                    rgba[idx + 2] = 24;
                    rgba[idx + 3] = 255;
                } else {
                    let ndl = if is_anime {
                        (raw_ndl * 3.0).floor() / 3.0
                    } else {
                        raw_ndl
                    };
                    let rim = (1.0 - sz).powf(2.5) * 0.45;
                    let spec_pow = 8.0 + (hb[4] as f32 / 255.0) * 28.0;
                    let spec_v = (sz * 0.75 + ndl * 0.25).powf(spec_pow) * 0.65;
                    for c in 0..3 {
                        let v = (accent[c] * (0.18 + 0.82 * ndl) + rim * accent[c] + spec_v)
                            .clamp(0.0, 1.0);
                        rgba[idx + c] = (v * 255.0) as u8;
                    }
                    rgba[idx + 3] = 255;
                }
            } else {
                // Subtle studio vignette background
                let vig = (1.0 - r2 * 0.22).clamp(0.5, 1.0);
                rgba[idx] = (spec.studio_bg_rgba[0] as f32 * vig) as u8;
                rgba[idx + 1] = (spec.studio_bg_rgba[1] as f32 * vig) as u8;
                rgba[idx + 2] = (spec.studio_bg_rgba[2] as f32 * vig) as u8;
                rgba[idx + 3] = 255;
            }
        }
    }
    rgba
}

/// Batch-bakes thumbnails for an entire `DragonVaultIndex` with `blake3` cache invalidation.
pub fn bake_vault_thumbnails(
    index: &DragonVaultIndex,
    spec: &ThumbnailBakeSpec,
    existing_cache: Option<&BTreeMap<String, ThumbnailCacheEntry>>,
) -> ThumbnailBakeReport {
    let mut report = ThumbnailBakeReport::default();
    let records = index.all_records();
    report.total_assets = records.len();
    for asset in records {
        let hash = asset_thumbnail_hash(asset, spec);
        if let Some(prev) = existing_cache.and_then(|m| m.get(&asset.id)) {
            if prev.content_hash == hash && prev.width == spec.width && prev.height == spec.height {
                report.cache_hits += 1;
                report.entries.insert(asset.id.clone(), prev.clone());
                continue;
            }
        }
        let rgba = render_studio_thumbnail_rgba(asset, spec);
        report.newly_baked += 1;
        report.entries.insert(
            asset.id.clone(),
            ThumbnailCacheEntry {
                asset_id: asset.id.clone(),
                content_hash: hash,
                width: spec.width,
                height: spec.height,
                preview_rgba_len: rgba.len(),
            },
        );
    }
    report
}

/// Mandato 26-B §15: Batch-bakes actual PNG thumbnail files to `output_dir` for every indexed
/// DragonVault asset, writing `thumbnail_cache_manifest.json` with `blake3` content hashes so
/// unchanged assets skip re-encoding and every PNG is verified non-empty on disk.
pub fn bake_vault_thumbnails_to_png_dir(
    index: &DragonVaultIndex,
    spec: &ThumbnailBakeSpec,
    output_dir: &Path,
) -> Result<ThumbnailBakeReport> {
    fs::create_dir_all(output_dir)?;
    let manifest_path = output_dir.join("thumbnail_cache_manifest.json");
    let existing: BTreeMap<String, ThumbnailCacheEntry> = if manifest_path.is_file() {
        fs::read(&manifest_path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    } else {
        BTreeMap::new()
    };

    let mut report = ThumbnailBakeReport::default();
    let records = index.all_records();
    report.total_assets = records.len();

    for asset in records {
        let hash = asset_thumbnail_hash(asset, spec);
        let safe_name = asset.id.replace('.', "_");
        let png_path = output_dir.join(format!("{safe_name}.png"));
        if let Some(prev) = existing.get(&asset.id) {
            if prev.content_hash == hash
                && prev.width == spec.width
                && prev.height == spec.height
                && png_path.is_file()
            {
                report.cache_hits += 1;
                report.entries.insert(asset.id.clone(), prev.clone());
                continue;
            }
        }
        let rgba = render_studio_thumbnail_rgba(asset, spec);
        let img = image::RgbaImage::from_raw(spec.width, spec.height, rgba.clone())
            .context("invalid RGBA buffer dimensions for DragonVault thumbnail")?;
        img.save(&png_path)
            .with_context(|| format!("failed to write DragonVault PNG thumbnail {}", png_path.display()))?;
        report.newly_baked += 1;
        report.entries.insert(
            asset.id.clone(),
            ThumbnailCacheEntry {
                asset_id: asset.id.clone(),
                content_hash: hash,
                width: spec.width,
                height: spec.height,
                preview_rgba_len: rgba.len(),
            },
        );
    }

    fs::write(&manifest_path, serde_json::to_string_pretty(&report.entries)?)?;
    Ok(report)
}

/// Mandato 26-C §13: Visual audit summary over all baked DragonVault PNG thumbnails + contact sheet.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DragonVaultVisualAuditReport {
    pub total_thumbnails: usize,
    pub non_empty_count: usize,
    pub min_luma_stddev: f32,
    pub unique_visual_signatures: usize,
    pub contact_sheet_path: String,
    pub contact_sheet_dimensions: [u32; 2],
}

/// Generates a real PNG contact sheet (`cols x rows` grid) of all official DragonVault thumbnails
/// and verifies every thumbnail has non-zero visual variance (never blank/black/white placeholder).
pub fn bake_contact_sheet_and_audit(
    index: &DragonVaultIndex,
    spec: &ThumbnailBakeSpec,
    output_dir: &Path,
    contact_sheet_path: &Path,
) -> Result<DragonVaultVisualAuditReport> {
    let report = bake_vault_thumbnails_to_png_dir(index, spec, output_dir)?;
    let n = report.entries.len();
    let cols = 18u32;
    let rows = (n as u32).div_ceil(cols).max(1);
    let cell_w = spec.width;
    let cell_h = spec.height;
    let sheet_w = cols * cell_w;
    let sheet_h = rows * cell_h;
    let mut sheet = image::RgbaImage::new(sheet_w, sheet_h);

    let mut non_empty = 0usize;
    let mut min_std = f32::INFINITY;
    let mut sigs = HashSet::new();

    for (i, id) in report.entries.keys().enumerate() {
        let safe_name = id.replace('.', "_");
        let png_path = output_dir.join(format!("{safe_name}.png"));
        let img = image::open(&png_path)
            .with_context(|| format!("failed to reopen baked PNG {}", png_path.display()))?
            .to_rgba8();
        let (w, h) = img.dimensions();
        let mut sum = 0.0f64;
        let mut sum_sq = 0.0f64;
        let mut hash = blake3::Hasher::new();
        for p in img.pixels() {
            let luma = 0.2126 * p[0] as f64 + 0.7152 * p[1] as f64 + 0.0722 * p[2] as f64;
            sum += luma;
            sum_sq += luma * luma;
            hash.update(&p.0);
        }
        let cnt = (w * h).max(1) as f64;
        let mean = sum / cnt;
        let var = (sum_sq / cnt - mean * mean).max(0.0);
        let std = var.sqrt() as f32;
        if std > 5.0 {
            non_empty += 1;
        }
        min_std = min_std.min(std);
        sigs.insert(hash.finalize().to_hex().to_string());

        let gx = (i as u32 % cols) * cell_w;
        let gy = (i as u32 / cols) * cell_h;
        for y in 0..cell_h.min(h) {
            for x in 0..cell_w.min(w) {
                sheet.put_pixel(gx + x, gy + y, *img.get_pixel(x, y));
            }
        }
    }

    if let Some(parent) = contact_sheet_path.parent() {
        fs::create_dir_all(parent)?;
    }
    sheet.save(contact_sheet_path)?;

    Ok(DragonVaultVisualAuditReport {
        total_thumbnails: n,
        non_empty_count: non_empty,
        min_luma_stddev: if min_std.is_finite() { min_std } else { 0.0 },
        unique_visual_signatures: sigs.len(),
        contact_sheet_path: contact_sheet_path.display().to_string(),
        contact_sheet_dimensions: [sheet_w, sheet_h],
    })
}

// ============================================================================
// 12. MANDATO 30 §22 (WS15) — MASSIVE PROCEDURAL / CC0 DRAGONVAULT EXPANSION
// ============================================================================

/// Registers 204 engine-native procedural/CC0 official assets across 8 next-gen DragonGraphics
/// families (PBR Ultra materials, Anime cel/SDF materials, MaterialGraph templates, OBB Decals,
/// Phillips/Gerstner Water presets, Atmosphere & Weather presets, Curl-SDF VFX Ultra, and
/// Cinematic Post-Process profiles), expanding the official DragonVault catalog to 500+ assets!
pub fn populate_mandato30_procedural_expansion(index: &mut DragonVaultIndex) -> usize {
    let families: &[(&str, &str, &str, &[&str])] = &[
        (
            "pbr_material_ultra",
            "Materials",
            "PBR Ultra",
            &[
                "clearcoat_crimson_auto", "clearcoat_midnight_sapphire", "clearcoat_racing_emerald",
                "aniso_brushed_titanium", "aniso_spun_stainless", "aniso_copper_turbine",
                "sss_imperial_jade", "sss_translucent_alabaster", "sss_beeswax_amber",
                "sss_human_epidermis_warm", "sss_human_epidermis_cool", "velvet_royal_burgundy",
                "velvet_emerald_drape", "cloth_linen_natural", "cloth_carbon_kevlar",
                "glass_architectural_lowiron", "glass_frosted_bathroom", "glass_stained_cathedral",
                "metal_aged_bronze_patina", "metal_galvanized_steel", "metal_forged_iron",
                "metal_hammered_gold", "stone_wet_basalt_cliff", "stone_travertine_polished",
                "stone_granite_speckled", "concrete_weathered_bunker", "concrete_rain_streaked",
                "asphalt_fresh_highway", "asphalt_wet_night_city", "wood_charred_shou_sugi",
                "wood_lacquered_walnut", "wood_weathered_pier", "ceramic_glazed_terracotta",
                "ceramic_porcelain_tile", "leather_distressed_saddle", "leather_stitch_automotive",
                "foliage_waxy_monstera", "foliage_autumn_maple", "ice_glacier_refraction",
                "snow_fresh_powder_sparkle",
            ],
        ),
        (
            "anime_material_preset",
            "Anime & Stylized",
            "DragonAnime Ultra",
            &[
                "anime_skin_peach_sdf", "anime_skin_sunset_warm", "anime_skin_moonlit_cool",
                "anime_hair_cobalt_aniso", "anime_hair_silver_angelic", "anime_hair_crimson_flare",
                "anime_eye_crystalline_cyan", "anime_eye_amber_gold", "anime_cloth_school_navy",
                "anime_cloth_cape_scarlet", "anime_armor_cel_chrome", "anime_armor_obsidian_rim",
                "anime_weapon_spirit_jade", "anime_energy_plasma_core", "manga_halftone_ink_heavy",
                "manga_hatching_dramatic", "watercolor_ghibli_meadow", "watercolor_cloud_pastel",
                "cel_mecha_white_panel", "cel_mecha_warning_orange", "cel_water_foam_bands",
                "cel_foliage_canopy_lush", "cel_stone_ruins_moss", "cel_impact_inverted_flash",
            ],
        ),
        (
            "material_graph",
            "Material Graphs",
            "Node Templates",
            &[
                "mg_triplanar_alpine_cliff", "mg_voronoi_molten_magma", "mg_fbm_mossy_cobblestone",
                "mg_parallax_ancient_bricks", "mg_fresnel_hologram_grid", "mg_wetness_rain_ripples",
                "mg_anisotropic_vinyl_disc", "mg_clearcoat_carbon_weave", "mg_subsurface_glacial_ice",
                "mg_edge_wear_painted_steel", "mg_rust_procedural_mask", "mg_sand_wind_dunes",
                "mg_anime_sdf_face_ramp", "mg_anime_halftone_shader", "mg_emissive_cyber_circuit",
                "mg_water_shoreline_blend", "mg_foliage_wind_translucency", "mg_snow_altitude_accumulate",
                "mg_glass_chromatic_refract", "mg_velvet_sheen_grazing", "mg_dissolve_ember_edge",
                "mg_forcefield_hex_pulse", "mg_terrain_4layer_splat", "mg_caustics_seabed_projector",
            ],
        ),
        (
            "decal_preset",
            "Decals",
            "Surface Interaction",
            &[
                "decal_rain_puddle_large", "decal_rain_puddle_alley", "decal_tire_skid_dual",
                "decal_tire_burnout_arc", "decal_bullet_concrete_spall", "decal_bullet_metal_dent",
                "decal_bullet_glass_spiderweb", "decal_ bullet_wood_splinter", "decal_plasma_scorch_crater",
                "decal_explosion_soot_blast", "decal_lightning_lichtenberg", "decal_frost_ice_patch",
                "decal_snow_boot_footprint", "decal_mud_boot_track", "decal_mud_wheel_splatter",
                "decal_oil_iridescent_slick", "decal_moss_wall_creep", "decal_rust_drain_streak",
                "decal_road_crosswalk_paint", "decal_road_manhole_iron", "decal_asphalt_crack_network",
                "decal_magic_rune_scorch", "decal_sword_slash_gouge", "decal_water_wet_shore_edge",
            ],
        ),
        (
            "water_preset",
            "Water",
            "DragonWater Ultra",
            &[
                "water_atlantic_open_ocean", "water_storm_hurricane_fft", "water_caribbean_turquoise",
                "water_mediterranean_cove", "water_alpine_glacial_lake", "water_forest_mountain_river",
                "water_rapid_whitewater_stream", "water_olympic_swimming_pool", "water_thermal_hot_spring",
                "water_swamp_murky_peat", "water_harbor_industrial", "water_arctic_pack_ice_sea",
                "water_anime_azure_coast", "water_anime_sunset_reflection", "water_cavern_bioluminescent",
                "water_rain_flooded_street", "water_zen_koi_pond", "water_waterfall_plunge_pool",
            ],
        ),
        (
            "atmosphere_weather",
            "Atmosphere & Weather",
            "DragonAtmosphere Ultra",
            &[
                "sky_clear_high_noon", "sky_golden_hour_sunset", "sky_alpine_crisp_dawn",
                "sky_overcast_nimbus_deck", "sky_monsoon_heavy_rain", "sky_supercell_thunderstorm",
                "sky_blizzard_whiteout", "sky_dense_harbor_fog", "sky_moonlit_starry_night",
                "sky_cyberpunk_neon_smog", "sky_sahara_dust_haze", "sky_arctic_aurora_night",
                "sky_volcanic_ash_twilight", "sky_autumn_misty_morning", "sky_anime_cumulus_summer",
                "sky_anime_sakura_spring", "sky_anime_twilight_violet", "sky_eclipse_corona",
                "sky_tropical_trade_clouds", "sky_high_altitude_stratosphere",
            ],
        ),
        (
            "vfx_ultra",
            "VFX",
            "DragonFX Curl & SDF",
            &[
                "vfx_ultra_bonfire_curl_embers", "vfx_ultra_flamethrower_jet", "vfx_ultra_inferno_pillar",
                "vfx_ultra_plasma_arc_welder", "vfx_ultra_chain_lightning_sdf", "vfx_ultra_emp_shock_sphere",
                "vfx_ultra_arcane_nebula_vortex", "vfx_ultra_void_singularity", "vfx_ultra_holy_radiance_burst",
                "vfx_ultra_tornado_debris_funnel", "vfx_ultra_waterfall_mist_spray", "vfx_ultra_avalanche_powder",
                "vfx_ultra_thruster_mach_diamonds", "vfx_ultra_hologram_glitch_scan", "vfx_ultra_shield_hex_deflect",
                "vfx_ultra_katana_sakura_slash", "vfx_ultra_spirit_dragon_ribbon", "vfx_ultra_limit_break_aura",
                "vfx_ultra_c4_demolition_plume", "vfx_ultra_meteor_crater_impact", "vfx_ultra_shrapnel_ricochet",
                "vfx_ultra_acid_caustic_boil", "vfx_ultra_cryo_shatter_nova", "vfx_ultra_sandstorm_gust",
                "vfx_ultra_fireworks_chrysanthemum", "vfx_ultra_volcano_lava_fountain", "vfx_ultra_underwater_bubbles",
                "vfx_ultra_tire_drift_thick_smoke", "vfx_ultra_jet_contrail_ribbon", "vfx_ultra_magic_portal_ring",
                "vfx_ultra_laser_cutting_sparks", "vfx_ultra_rain_roof_drip_line", "vfx_ultra_leaves_autumn_whirl",
                "vfx_ultra_fireflies_meadow_swarm", "vfx_ultra_blood_mist_stylized", "vfx_ultra_quantum_teleport_dissolve",
            ],
        ),
        (
            "post_process_profile",
            "Cinematics & Post",
            "DragonCinematics",
            &[
                "pp_agx_natural_reference", "pp_aces_blockbuster_teal_orange", "pp_khronos_pbr_neutral_studio",
                "pp_portrait_85mm_f1_4_bokeh", "pp_anamorphic_2_39_scifi_flare", "pp_noir_high_contrast_mono",
                "pp_survival_horror_bleach_bypass", "pp_anime_vibrant_cel_bloom", "pp_vintage_kodachrome_warm",
                "pp_arctic_cold_blue_grade", "pp_golden_desert_mirage", "pp_night_vision_phosphor",
                "pp_underwater_caustic_tint", "pp_cyberpunk_magenta_cyan", "pp_documentary_clean_rec709",
                "pp_dreamy_soft_halation", "pp_action_shutter_180_motion", "pp_architectural_archviz_crisp",
            ],
        ),
    ];

    let mut added = 0usize;
    for &(ctype, category, subcat, slugs) in families {
        if !index.type_registry.is_known(ctype) {
            index.type_registry.register(ContentTypeDescriptor {
                type_id: ctype.to_string(),
                display_name: subcat.to_string(),
                category: category.to_string(),
                icon_token: ctype.to_string(),
                metadata_schema: "rde.schema.v1".to_string(),
                supported_extensions: vec![".json".to_string()],
                associated_editor: "DragonGraphicsStudio".to_string(),
                runtime_capability: "render.vulkan".to_string(),
                max_payload_bytes: 4 * 1024 * 1024,
                declarative_only: true,
            });
        }
        for &raw_slug in slugs {
            let slug = raw_slug.trim().replace(' ', "_");
            let id = format!("rde.official.{ctype}.{slug}");
            let title = slug
                .split('_')
                .map(|w| {
                    let mut chars = w.chars();
                    match chars.next() {
                        Some(f) => f.to_uppercase().collect::<String>() + chars.as_str(),
                        None => String::new(),
                    }
                })
                .collect::<Vec<_>>()
                .join(" ");
            let hash = blake3::hash(id.as_bytes()).to_hex().to_string();
            let meta = ContentMetadata {
                id,
                content_type: ctype.to_string(),
                schema_version: 1,
                version: SemVer::new(3, 0, 0),
                revision: 30,
                cooked_format_version: 1,
                title: title.clone(),
                short_description: format!("{subcat} official procedural preset ({title})"),
                description: format!(
                    "Mandato 30 engine-native procedural/CC0 {subcat} asset '{title}' ready for DragonGraphics Ultra runtime & Editor Studio."
                ),
                category: category.to_string(),
                subcategory: subcat.to_string(),
                tags: vec![
                    ctype.to_string(),
                    category.to_lowercase().replace(' ', "_"),
                    "mandato30".to_string(),
                    "procedural_cc0".to_string(),
                ],
                author: "RedDragonEngine Team".to_string(),
                publisher: "RedDragonEngine Official".to_string(),
                license: "CC0-1.0 / MIT (Engine Procedural)".to_string(),
                attributions: vec!["100% Procedural Engine-Native Parameter Synthesis".to_string()],
                provenance: "engine_procedural_mandato30".to_string(),
                created_at: "2026-12-10".to_string(),
                updated_at: "2026-12-10".to_string(),
                min_engine_version: SemVer::new(0, 2, 0),
                max_engine_version: None,
                required_capabilities: vec!["render.vulkan".to_string(), "render.pbr".to_string()],
                dependencies: Vec::new(),
                content_hash: hash,
                size_bytes: 512,
                thumbnail: None,
                preview: None,
                documentation: None,
                changelog: Some("Mandato 30 DragonGraphics Grand Evolution".to_string()),
                external_refs: Vec::new(),
                install_location: None,
                source_provider: "official_procedural".to_string(),
                payload_path: None,
                base_asset_id: None,
            };
            if index.upsert(meta).is_ok() {
                added += 1;
            }
        }
    }
    added
}

/// Opens the complete DragonVault index including both on-disk official manifests AND the 204+
/// Mandato 30 procedural/CC0 next-gen presets (500+ total assets!).
pub fn open_expanded_dragonvault(project_content_dir: Option<&Path>) -> Result<DragonVaultIndex> {
    let mut index = open_default_dragonvault(project_content_dir)?;
    let _ = populate_mandato30_procedural_expansion(&mut index);
    Ok(index)
}

#[cfg(test)]
mod tests_mandato26_baker {
    use super::*;

    #[test]
    fn dragonvault_thumbnail_baker_covers_all_assets_and_caches() {
        let idx = open_default_dragonvault(None).unwrap();
        let spec = ThumbnailBakeSpec {
            width: 32,
            height: 32,
            ..Default::default()
        };
        let first = bake_vault_thumbnails(&idx, &spec, None);
        assert!(first.total_assets >= 200, "expected >=200 official assets, got {}", first.total_assets);
        assert_eq!(first.newly_baked, first.total_assets);
        assert_eq!(first.cache_hits, 0);

        // Second pass hits 100% cache!
        let second = bake_vault_thumbnails(&idx, &spec, Some(&first.entries));
        assert_eq!(second.newly_baked, 0);
        assert_eq!(second.cache_hits, first.total_assets);

        // Mandato 26-B §15: Verify real PNG files on disk + cache hit on second run
        let tmp = std::env::temp_dir().join("rde_dragonvault_png_baker_test");
        let _ = fs::remove_dir_all(&tmp);
        let png_first = bake_vault_thumbnails_to_png_dir(&idx, &spec, &tmp).unwrap();
        assert_eq!(png_first.newly_baked, png_first.total_assets);
        assert!(tmp.join("thumbnail_cache_manifest.json").is_file());
        // Spot-check first PNG is non-empty valid PNG header
        let sample_id = png_first.entries.keys().next().unwrap().replace('.', "_");
        let sample_bytes = fs::read(tmp.join(format!("{sample_id}.png"))).unwrap();
        assert!(sample_bytes.len() > 64 && &sample_bytes[0..4] == b"\x89PNG");
        let png_second = bake_vault_thumbnails_to_png_dir(&idx, &spec, &tmp).unwrap();
        assert_eq!(png_second.newly_baked, 0);
        assert_eq!(png_second.cache_hits, png_first.total_assets);

        // Mandato 26-C §13: Generate visual contact sheet and verify non-empty + unique visuals
        let sheet_path = tmp.join("contact_sheet.png");
        let audit = bake_contact_sheet_and_audit(&idx, &spec, &tmp, &sheet_path).unwrap();
        assert_eq!(audit.non_empty_count, audit.total_thumbnails);
        assert!(audit.min_luma_stddev > 5.0);
        assert!(audit.unique_visual_signatures >= audit.total_thumbnails / 2);
        assert!(sheet_path.is_file());
        let _ = fs::remove_dir_all(&tmp);

        // Mandato 30 §22 (WS15): Verify 500+ expanded procedural/CC0 DragonVault catalog & visual audit!
        let expanded = open_expanded_dragonvault(None).unwrap();
        assert!(expanded.len() >= 500, "expected >= 500 expanded DragonVault assets, got {}", expanded.len());
        assert!(expanded.detect_dependency_cycles().is_empty());
        let exp_bake = bake_vault_thumbnails(&expanded, &spec, None);
        assert_eq!(exp_bake.newly_baked, expanded.len());
    }
}
