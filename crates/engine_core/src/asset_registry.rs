//! Deterministic Asset Registry, Generational Handles & Budgeted LRU RAM Cache (`engine_core::asset_registry`).
//!
//! Provides:
//! - `ContentHash` (`blake3` 256-bit deterministic fingerprint for DDC & deduplication)
//! - `AssetId(u64)` stable identifier derived from `ContentHash`
//! - O(1) generational handles (`MeshHandle`, `TextureHandle`, `ColliderHandle`) via `slotmap`
//! - Size-weighted LRU RAM budget with pinning & stale-handle safety

use crate::mesh::MeshData;
use serde::{Deserialize, Serialize};
use slotmap::{new_key_type, SlotMap};
use std::collections::HashMap;
use std::sync::Arc;

new_key_type! {
    /// Generational O(1) handle to a registered 3D mesh asset.
    pub struct MeshHandle;
    /// Generational O(1) handle to a registered texture asset.
    pub struct TextureHandle;
    /// Generational O(1) handle to a precompiled collision asset.
    pub struct ColliderHandle;
}

/// 256-bit deterministic content fingerprint powered by `blake3`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct ContentHash(pub [u8; 32]);

impl ContentHash {
    pub fn from_bytes(bytes: &[u8]) -> Self {
        Self(*blake3::hash(bytes).as_bytes())
    }

    /// Computes a deterministic fingerprint for a `MeshData` (vertices, indices, skin weights, material).
    pub fn for_mesh(mesh: &MeshData) -> Self {
        let mut hasher = blake3::Hasher::new();
        hasher.update(b"EMSH_CONTENT_V1");
        hasher.update(bytemuck::cast_slice(&mesh.vertices));
        hasher.update(bytemuck::cast_slice(&mesh.indices));
        hasher.update(&(mesh.skin_weights.len() as u64).to_le_bytes());
        hasher.update(mesh.material_name.as_bytes());
        Self(*hasher.finalize().as_bytes())
    }

    /// Stable 64-bit `AssetId` derived from the first 8 bytes of the `blake3` digest.
    #[inline]
    pub fn to_asset_id(self) -> AssetId {
        let mut le = [0u8; 8];
        le.copy_from_slice(&self.0[..8]);
        AssetId(u64::from_le_bytes(le))
    }

    /// Lowercase 16-char hex prefix suitable for Derived Data Cache (DDC) filenames.
    pub fn short_hex(self) -> String {
        let mut s = String::with_capacity(16);
        for b in &self.0[..8] {
            s.push_str(&format!("{:02x}", b));
        }
        s
    }
}

/// Stable 64-bit Asset identifier (survives reloads & maps deterministically to DDC keys).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct AssetId(pub u64);

/// Metadata & residency statistics for a single cached mesh asset.
#[derive(Debug, Clone)]
pub struct MeshAssetEntry {
    pub name: String,
    pub asset_id: AssetId,
    pub content_hash: ContentHash,
    pub data: Arc<MeshData>,
    pub ram_bytes: usize,
    pub last_used_frame: u64,
    pub pinned: bool,
}

/// Memory budget & hit/miss telemetry for the Asset Registry RAM cache.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct CacheBudgetStats {
    pub max_ram_bytes: usize,
    pub used_ram_bytes: usize,
    pub mesh_count: usize,
    pub hits: u64,
    pub misses: u64,
    pub evictions: u64,
}

/// Explicit operational lifecycle state of a managed resource (Mandato 14B §4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ResourceLifecycleState {
    Unloaded,
    Queued,
    Loading,
    Decoding,
    Uploading,
    Ready,
    Evicting,
    Failed,
    Cancelled,
}

/// Real Memory & Asset Dependency Inspector snapshot emitted by `AssetRegistry` (Mandato 14 §5–§7).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MemoryInspectorSnapshot {
    pub max_ram_bytes: usize,
    pub used_ram_bytes: usize,
    pub peak_ram_bytes: usize,
    pub mesh_count: usize,
    pub named_alias_count: usize,
    pub deduplicated_aliases: usize,
    pub estimated_dedup_saved_bytes: usize,
    pub pinned_count: usize,
    pub unpinned_count: usize,
    pub in_flight_requests: usize,
    pub failed_loads: u64,
    pub cancelled_loads: u64,
    pub hits: u64,
    pub misses: u64,
    pub evictions: u64,
    /// Top costliest resident assets: `(name, ram_bytes, alias_count)`.
    pub top_costly_assets: Vec<(String, usize, usize)>,
}

/// Central Asset Registry with generational handles, content deduplication, lifecycle states, in-flight coalescing & LRU eviction.
pub struct AssetRegistry {
    meshes: SlotMap<MeshHandle, MeshAssetEntry>,
    name_to_mesh: HashMap<String, MeshHandle>,
    hash_to_mesh: HashMap<ContentHash, MeshHandle>,
    in_flight_loads: std::collections::HashSet<String>,
    resource_states: HashMap<String, ResourceLifecycleState>,
    max_ram_bytes: usize,
    used_ram_bytes: usize,
    peak_ram_bytes: usize,
    hits: u64,
    misses: u64,
    evictions: u64,
    failed_loads: u64,
    cancelled_loads: u64,
    current_frame: u64,
    mesh_version: u64,
}

impl Default for AssetRegistry {
    fn default() -> Self {
        // Default 1 GiB RAM cache budget for geometry assets
        Self::with_ram_budget(1024 * 1024 * 1024)
    }
}

impl AssetRegistry {
    pub fn with_ram_budget(max_ram_bytes: usize) -> Self {
        Self {
            meshes: SlotMap::with_key(),
            name_to_mesh: HashMap::new(),
            hash_to_mesh: HashMap::new(),
            in_flight_loads: std::collections::HashSet::new(),
            resource_states: HashMap::new(),
            max_ram_bytes: max_ram_bytes.max(1024 * 1024),
            used_ram_bytes: 0,
            peak_ram_bytes: 0,
            hits: 0,
            misses: 0,
            evictions: 0,
            failed_loads: 0,
            cancelled_loads: 0,
            current_frame: 0,
            mesh_version: 1,
        }
    }

    /// Monotonic version bumped on any mesh registration, mutation, or removal (Mandato 12 §44).
    #[inline]
    pub fn mesh_version(&self) -> u64 {
        self.mesh_version
    }

    pub fn set_ram_budget(&mut self, max_ram_bytes: usize) {
        self.max_ram_bytes = max_ram_bytes.max(1024 * 1024);
    }

    pub fn mesh_count(&self) -> usize {
        self.meshes.len()
    }

    pub fn advance_frame(&mut self) -> u64 {
        self.current_frame = self.current_frame.wrapping_add(1);
        self.current_frame
    }

    pub fn estimate_mesh_bytes(mesh: &MeshData) -> usize {
        let v_bytes = mesh.vertices.len() * std::mem::size_of::<crate::mesh::Vertex>();
        let i_bytes = mesh.indices.len() * std::mem::size_of::<u32>();
        let s_bytes = mesh.skin_weights.len() * std::mem::size_of::<crate::mesh::SkinWeight>();
        let lod_bytes: usize = mesh
            .lod_meshes
            .iter()
            .map(|(_, idx)| idx.len() * std::mem::size_of::<u32>())
            .sum();
        v_bytes + i_bytes + s_bytes + lod_bytes + 128
    }

    /// Registers a mesh (deduplicating identical geometry by `ContentHash`), returning its generational `MeshHandle`.
    pub fn register_mesh(&mut self, name: impl Into<String>, mesh: MeshData, pinned: bool) -> MeshHandle {
        let name = name.into();
        let hash = ContentHash::for_mesh(&mesh);

        // Deduplicate by content hash if an identical mesh is already resident
        if let Some(&existing_h) = self.hash_to_mesh.get(&hash) {
            if let Some(entry) = self.meshes.get_mut(existing_h) {
                entry.last_used_frame = self.current_frame;
                if pinned {
                    entry.pinned = true;
                }
                self.name_to_mesh.insert(name, existing_h);
                self.hits += 1;
                return existing_h;
            }
        }

        // If replacing an existing name with different geometry, only free the old entry
        // if no other deduplicated name alias still references `old_h` (Mandato 11 P10).
        if let Some(old_h) = self.name_to_mesh.remove(&name) {
            if !self.name_to_mesh.values().any(|&v| v == old_h) {
                self.remove_mesh_by_handle(old_h);
            }
        }

        let ram_bytes = Self::estimate_mesh_bytes(&mesh);
        let entry = MeshAssetEntry {
            name: name.clone(),
            asset_id: hash.to_asset_id(),
            content_hash: hash,
            data: Arc::new(mesh),
            ram_bytes,
            last_used_frame: self.current_frame,
            pinned,
        };
        let handle = self.meshes.insert(entry);
        self.name_to_mesh.insert(name, handle);
        self.hash_to_mesh.insert(hash, handle);
        self.used_ram_bytes = self.used_ram_bytes.saturating_add(ram_bytes);
        self.peak_ram_bytes = self.peak_ram_bytes.max(self.used_ram_bytes);
        self.misses += 1;
        self.mesh_version = self.mesh_version.wrapping_add(1).max(1);
        handle
    }

    /// Registers a dedicated mutable/dynamic mesh (e.g. skinned character, sculpted terrain, edited geometry).
    /// Always pinned and excluded from `hash_to_mesh` deduplication so in-place updates never alias shared assets.
    pub fn register_mutable_mesh(&mut self, name: impl Into<String>, mesh: MeshData) -> MeshHandle {
        let name = name.into();
        if let Some(old_h) = self.name_to_mesh.remove(&name) {
            if !self.name_to_mesh.values().any(|&v| v == old_h) {
                self.remove_mesh_by_handle(old_h);
            }
        }
        let hash = ContentHash::for_mesh(&mesh);
        let ram_bytes = Self::estimate_mesh_bytes(&mesh);
        let entry = MeshAssetEntry {
            name: name.clone(),
            asset_id: hash.to_asset_id(),
            content_hash: hash,
            data: Arc::new(mesh),
            ram_bytes,
            last_used_frame: self.current_frame,
            pinned: true,
        };
        let handle = self.meshes.insert(entry);
        self.name_to_mesh.insert(name, handle);
        self.used_ram_bytes = self.used_ram_bytes.saturating_add(ram_bytes);
        self.peak_ram_bytes = self.peak_ram_bytes.max(self.used_ram_bytes);
        self.misses += 1;
        self.mesh_version = self.mesh_version.wrapping_add(1).max(1);
        handle
    }

    /// Copy-on-write mutable access to a named mesh. If other deduplicated names share this handle,
    /// detaches a private entry for `name` before invoking `f`, preserving all other aliases.
    pub fn with_mesh_mut(&mut self, name: &str, f: impl FnOnce(&mut MeshData)) -> bool {
        let Some(&handle) = self.name_to_mesh.get(name) else {
            return false;
        };
        let alias_count = self.name_to_mesh.values().filter(|&&v| v == handle).count();
        let target_handle = if alias_count > 1 {
            let cloned = match self.meshes.get(handle) {
                Some(e) => (*e.data).clone(),
                None => return false,
            };
            self.register_mutable_mesh(name, cloned)
        } else {
            if let Some(e) = self.meshes.get(handle) {
                self.hash_to_mesh.remove(&e.content_hash);
            }
            handle
        };
        if let Some(entry) = self.meshes.get_mut(target_handle) {
            let old_bytes = entry.ram_bytes;
            let mesh_mut = Arc::make_mut(&mut entry.data);
            f(mesh_mut);
            let new_bytes = Self::estimate_mesh_bytes(mesh_mut);
            entry.ram_bytes = new_bytes;
            entry.last_used_frame = self.current_frame;
            self.used_ram_bytes = self
                .used_ram_bytes
                .saturating_sub(old_bytes)
                .saturating_add(new_bytes);
            self.mesh_version = self.mesh_version.wrapping_add(1).max(1);
            true
        } else {
            false
        }
    }

    pub fn contains_mesh(&self, name: &str) -> bool {
        self.name_to_mesh.contains_key(name)
    }

    pub fn named_mesh_count(&self) -> usize {
        self.name_to_mesh.len()
    }

    pub fn mesh_names(&self) -> Vec<String> {
        self.name_to_mesh.keys().cloned().collect()
    }

    pub fn iter_named_meshes(&self) -> Vec<(String, Arc<MeshData>)> {
        self.name_to_mesh
            .iter()
            .filter_map(|(k, &h)| self.meshes.get(h).map(|e| (k.clone(), Arc::clone(&e.data))))
            .collect()
    }

    /// Removes a name mapping and frees the underlying mesh only if no other alias references it.
    pub fn remove_mesh_by_name(&mut self, name: &str) -> bool {
        if let Some(h) = self.name_to_mesh.remove(name) {
            if !self.name_to_mesh.values().any(|&v| v == h) {
                self.remove_mesh_by_handle(h);
            }
            true
        } else {
            false
        }
    }

    pub fn lookup_mesh_handle(&self, name: &str) -> Option<MeshHandle> {
        self.name_to_mesh.get(name).copied()
    }

    pub fn get_mesh(&mut self, handle: MeshHandle) -> Option<Arc<MeshData>> {
        if let Some(entry) = self.meshes.get_mut(handle) {
            entry.last_used_frame = self.current_frame;
            self.hits += 1;
            Some(Arc::clone(&entry.data))
        } else {
            self.misses += 1;
            None
        }
    }

    pub fn get_mesh_by_name(&mut self, name: &str) -> Option<Arc<MeshData>> {
        let h = self.name_to_mesh.get(name).copied()?;
        self.get_mesh(h)
    }

    /// Read-only shared lookup returning `Arc<MeshData>` without requiring a write lock (Mandato 11 P10).
    pub fn peek_mesh_by_name(&self, name: &str) -> Option<Arc<MeshData>> {
        let h = self.name_to_mesh.get(name).copied()?;
        self.meshes.get(h).map(|e| Arc::clone(&e.data))
    }

    pub fn get_mesh_entry(&self, handle: MeshHandle) -> Option<&MeshAssetEntry> {
        self.meshes.get(handle)
    }

    pub fn set_mesh_pinned(&mut self, handle: MeshHandle, pinned: bool) {
        if let Some(entry) = self.meshes.get_mut(handle) {
            entry.pinned = pinned;
        }
    }

    /// Invalidates a mesh by name (invalidating any previously issued generational handles).
    pub fn invalidate_mesh_by_name(&mut self, name: &str) -> bool {
        if let Some(h) = self.name_to_mesh.remove(name) {
            self.remove_mesh_by_handle(h)
        } else {
            false
        }
    }

    fn remove_mesh_by_handle(&mut self, handle: MeshHandle) -> bool {
        if let Some(removed) = self.meshes.remove(handle) {
            self.used_ram_bytes = self.used_ram_bytes.saturating_sub(removed.ram_bytes);
            self.hash_to_mesh.remove(&removed.content_hash);
            self.name_to_mesh.retain(|_, v| *v != handle);
            true
        } else {
            false
        }
    }

    /// Evicts unpinned least-recently-used meshes until `used_ram_bytes <= max_ram_bytes`.
    /// Returns the number of evicted meshes.
    pub fn evict_lru_to_budget(&mut self) -> usize {
        if self.used_ram_bytes <= self.max_ram_bytes {
            return 0;
        }
        let mut candidates: Vec<(MeshHandle, u64, usize)> = self
            .meshes
            .iter()
            .filter(|(_, e)| !e.pinned)
            .map(|(h, e)| (h, e.last_used_frame, e.ram_bytes))
            .collect();
        // Oldest last_used_frame first; break ties by evicting larger assets first
        candidates.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| b.2.cmp(&a.2)));

        let mut evicted = 0usize;
        for (h, _, _) in candidates {
            if self.used_ram_bytes <= self.max_ram_bytes {
                break;
            }
            if self.remove_mesh_by_handle(h) {
                evicted += 1;
                self.evictions += 1;
            }
        }
        evicted
    }

    pub fn stats(&self) -> CacheBudgetStats {
        CacheBudgetStats {
            max_ram_bytes: self.max_ram_bytes,
            used_ram_bytes: self.used_ram_bytes,
            mesh_count: self.meshes.len(),
            hits: self.hits,
            misses: self.misses,
            evictions: self.evictions,
        }
    }

    /// Coalesces concurrent async load requests: returns `true` if the caller acquired the load slot,
    /// `false` if another system is already loading `asset_key` in-flight.
    pub fn begin_in_flight_load(&mut self, asset_key: impl Into<String>) -> bool {
        let key = asset_key.into();
        if self.in_flight_loads.insert(key.clone()) {
            self.resource_states.insert(key, ResourceLifecycleState::Loading);
            true
        } else {
            false
        }
    }

    pub fn set_resource_state(&mut self, asset_key: impl Into<String>, state: ResourceLifecycleState) {
        self.resource_states.insert(asset_key.into(), state);
    }

    pub fn resource_state(&self, asset_key: &str) -> ResourceLifecycleState {
        if let Some(&s) = self.resource_states.get(asset_key) {
            return s;
        }
        if self.name_to_mesh.contains_key(asset_key) {
            ResourceLifecycleState::Ready
        } else {
            ResourceLifecycleState::Unloaded
        }
    }

    pub fn finish_in_flight_load(&mut self, asset_key: &str) -> bool {
        let removed = self.in_flight_loads.remove(asset_key);
        if removed {
            self.resource_states.insert(asset_key.to_string(), ResourceLifecycleState::Ready);
        }
        removed
    }

    /// Marks an in-flight load as failed and guarantees it is removed from `in_flight_loads`
    /// so no asset can ever remain permanently stuck in-flight (Mandato 14B §4).
    pub fn fail_in_flight_load(&mut self, asset_key: &str) -> bool {
        let removed = self.in_flight_loads.remove(asset_key);
        if removed {
            self.failed_loads += 1;
            self.resource_states.insert(asset_key.to_string(), ResourceLifecycleState::Failed);
        }
        removed
    }

    /// Cancels an in-flight load cleanly (e.g. on scene transition or streaming cancel).
    pub fn cancel_in_flight_load(&mut self, asset_key: &str) -> bool {
        let removed = self.in_flight_loads.remove(asset_key);
        if removed {
            self.cancelled_loads += 1;
            self.resource_states.insert(asset_key.to_string(), ResourceLifecycleState::Cancelled);
        }
        removed
    }

    /// Releases all unpinned scene assets on scene unload/transition, reclaiming RAM cleanly.
    /// Returns `(evicted_mesh_count, reclaimed_bytes)`.
    pub fn release_unpinned_scene_assets(&mut self) -> (usize, usize) {
        self.release_unreferenced_scene_assets(&std::collections::HashSet::new())
    }

    /// Releases unpinned scene assets that are NOT referenced by any name in `active_mesh_names`,
    /// ensuring shared resources still used by the incoming/current scene are never destroyed!
    pub fn release_unreferenced_scene_assets(
        &mut self,
        active_mesh_names: &std::collections::HashSet<String>,
    ) -> (usize, usize) {
        let before_bytes = self.used_ram_bytes;
        let active_handles: std::collections::HashSet<MeshHandle> = active_mesh_names
            .iter()
            .filter_map(|name| self.name_to_mesh.get(name).copied())
            .collect();
        let to_remove: Vec<MeshHandle> = self
            .meshes
            .iter()
            .filter(|(h, e)| !e.pinned && !active_handles.contains(h))
            .map(|(h, _)| h)
            .collect();
        let mut evicted = 0usize;
        for h in to_remove {
            if let Some(name) = self.meshes.get(h).map(|e| e.name.clone()) {
                self.resource_states.insert(name, ResourceLifecycleState::Unloaded);
            }
            if self.remove_mesh_by_handle(h) {
                evicted += 1;
                self.evictions += 1;
            }
        }
        if evicted > 0 {
            self.mesh_version = self.mesh_version.wrapping_add(1).max(1);
        }
        (evicted, before_bytes.saturating_sub(self.used_ram_bytes))
    }

    /// Captures a real Memory & Asset Dependency Inspector snapshot for Editor/CLI/benchmarks.
    pub fn memory_inspector_snapshot(&self, top_n: usize) -> MemoryInspectorSnapshot {
        let mut alias_counts: HashMap<MeshHandle, usize> = HashMap::new();
        for &h in self.name_to_mesh.values() {
            *alias_counts.entry(h).or_insert(0) += 1;
        }
        let mut pinned_count = 0usize;
        let mut unpinned_count = 0usize;
        let mut dedup_saved_bytes = 0usize;
        let mut costly: Vec<(String, usize, usize)> = Vec::with_capacity(self.meshes.len());
        for (h, e) in &self.meshes {
            if e.pinned { pinned_count += 1; } else { unpinned_count += 1; }
            let aliases = alias_counts.get(&h).copied().unwrap_or(1);
            if aliases > 1 {
                dedup_saved_bytes = dedup_saved_bytes.saturating_add(e.ram_bytes * (aliases - 1));
            }
            costly.push((e.name.clone(), e.ram_bytes, aliases));
        }
        costly.sort_by(|a, b| b.1.cmp(&a.1));
        costly.truncate(top_n);
        let named_alias_count = self.name_to_mesh.len();
        let deduplicated_aliases = named_alias_count.saturating_sub(self.meshes.len());
        MemoryInspectorSnapshot {
            max_ram_bytes: self.max_ram_bytes,
            used_ram_bytes: self.used_ram_bytes,
            peak_ram_bytes: self.peak_ram_bytes,
            mesh_count: self.meshes.len(),
            named_alias_count,
            deduplicated_aliases,
            estimated_dedup_saved_bytes: dedup_saved_bytes,
            pinned_count,
            unpinned_count,
            in_flight_requests: self.in_flight_loads.len(),
            failed_loads: self.failed_loads,
            cancelled_loads: self.cancelled_loads,
            hits: self.hits,
            misses: self.misses,
            evictions: self.evictions,
            top_costly_assets: costly,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_generational_handles_and_content_deduplication() {
        let mut reg = AssetRegistry::default();
        let h1 = reg.register_mesh("cube_a", MeshData::cube(1.0), false);
        let h2 = reg.register_mesh("cube_b", MeshData::cube(1.0), false);
        // Identical geometry deduplicates to the exact same handle!
        assert_eq!(h1, h2);
        assert_eq!(reg.stats().mesh_count, 1);

        assert!(reg.invalidate_mesh_by_name("cube_a"));
        // Stale handle is rejected safely (generational protection!)
        assert!(reg.get_mesh(h1).is_none());
    }

    #[test]
    fn test_lru_budget_eviction_respects_pinned_assets() {
        let mut reg = AssetRegistry::with_ram_budget(1024 * 1024);
        // Set a tight budget after construction via test helper
        reg.max_ram_bytes = 3500;
        let h_pinned = reg.register_mesh("pinned_cube", MeshData::cube(1.0), true);
        reg.advance_frame();
        let h_old = reg.register_mesh("old_sphere", MeshData::sphere(1.0, 12, 16), false);
        reg.advance_frame();
        let h_recent = reg.register_mesh("recent_plane", MeshData::plane(4.0, 4.0, 2), false);

        let evicted = reg.evict_lru_to_budget();
        assert!(evicted >= 1, "Expected at least 1 unpinned mesh evicted");
        assert!(reg.get_mesh(h_pinned).is_some(), "Pinned asset must never be evicted");
        assert!(reg.get_mesh(h_old).is_none(), "Oldest unpinned mesh should be evicted first");
        assert!(reg.get_mesh(h_recent).is_some() || reg.stats().used_ram_bytes <= reg.stats().max_ram_bytes);
    }

    #[test]
    fn test_cow_mutation_isolates_shared_aliases_and_reclaims_ram() {
        let mut reg = AssetRegistry::default();
        let base_cube = MeshData::cube(1.0);
        let orig_v0_x = base_cube.vertices[0].position[0];

        let h1 = reg.register_mesh("window_a", base_cube.clone(), false);
        let h2 = reg.register_mesh("window_b", base_cube, false);
        assert_eq!(h1, h2, "identical content must deduplicate to 1 handle");
        assert_eq!(reg.stats().mesh_count, 1);
        let ram_single = reg.stats().used_ram_bytes;
        assert!(ram_single > 0);

        // Mutating window_a via copy-on-write MUST NOT alter window_b!
        assert!(reg.with_mesh_mut("window_a", |m| {
            m.vertices[0].position[0] = 999.0;
        }));
        assert_eq!(reg.stats().mesh_count, 2);
        assert!((reg.peek_mesh_by_name("window_a").unwrap().vertices[0].position[0] - 999.0).abs() < 1e-4);
        assert!((reg.peek_mesh_by_name("window_b").unwrap().vertices[0].position[0] - orig_v0_x).abs() < 1e-4);

        // Unloading both reclaims all tracked RAM
        assert!(reg.remove_mesh_by_name("window_a"));
        assert!(reg.remove_mesh_by_name("window_b"));
        assert_eq!(reg.stats().mesh_count, 0);
        assert_eq!(reg.stats().used_ram_bytes, 0);
    }
}
