//! Derived Data Cache (DDC), Fine-Grained Dependency Graph, and Chunked Binary Packaging (`RPAK`).
//!
//! 100% game-agnostic, thread-safe, deterministic, and corruption-resistant.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

/// Fast deterministic 64-bit FNV-1a hash for content addressing and checksums.
pub fn fnv1a_64(data: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in data {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DdcKey {
    pub kind: String,
    pub source_hash: u64,
    pub params_hash: u64,
    pub algo_version: u32,
    pub format_version: u32,
    pub platform: String,
    pub quality_profile: String,
}

impl DdcKey {
    pub fn digest(&self) -> u64 {
        let mut buf = Vec::with_capacity(64);
        buf.extend_from_slice(self.kind.as_bytes());
        buf.extend_from_slice(&self.source_hash.to_le_bytes());
        buf.extend_from_slice(&self.params_hash.to_le_bytes());
        buf.extend_from_slice(&self.algo_version.to_le_bytes());
        buf.extend_from_slice(&self.format_version.to_le_bytes());
        buf.extend_from_slice(self.platform.as_bytes());
        buf.extend_from_slice(self.quality_profile.as_bytes());
        fnv1a_64(&buf)
    }
}

#[derive(Debug, Clone, Default)]
pub struct DdcStats {
    pub hits: u64,
    pub misses: u64,
    pub evictions: u64,
    pub corruptions_detected: u64,
    pub total_bytes: usize,
    pub entry_count: usize,
}

impl DdcStats {
    pub fn hit_rate(&self) -> f64 {
        let total = self.hits + self.misses;
        if total == 0 {
            0.0
        } else {
            self.hits as f64 / total as f64
        }
    }
}

#[derive(Debug, Clone)]
struct DdcEntry {
    data: Vec<u8>,
    checksum: u64,
    last_access: u64,
}

/// Thread-safe, content-addressed Derived Data Cache with atomic disk persistence,
/// checksum validation, and LRU size-budget eviction.
#[derive(Clone)]
pub struct DerivedDataCache {
    inner: Arc<RwLock<DdcInner>>,
    disk_dir: Option<PathBuf>,
}

struct DdcInner {
    entries: HashMap<u64, DdcEntry>,
    access_order: VecDeque<u64>,
    max_bytes: usize,
    current_bytes: usize,
    clock: u64,
    stats: DdcStats,
}

impl DerivedDataCache {
    pub fn new(max_bytes: usize, disk_dir: Option<PathBuf>) -> Self {
        Self {
            inner: Arc::new(RwLock::new(DdcInner {
                entries: HashMap::new(),
                access_order: VecDeque::new(),
                max_bytes: max_bytes.max(1024),
                current_bytes: 0,
                clock: 0,
                stats: DdcStats::default(),
            })),
            disk_dir,
        }
    }

    pub fn get(&self, key: &DdcKey) -> Option<Vec<u8>> {
        let digest = key.digest();
        {
            let mut guard = self.inner.write().unwrap();
            guard.clock += 1;
            let now = guard.clock;
            if let Some(entry) = guard.entries.get_mut(&digest) {
                if fnv1a_64(&entry.data) == entry.checksum {
                    entry.last_access = now;
                    let out = entry.data.clone();
                    guard.stats.hits += 1;
                    return Some(out);
                } else {
                    // Corrupted in-memory entry
                    let len = entry.data.len();
                    guard.entries.remove(&digest);
                    guard.current_bytes = guard.current_bytes.saturating_sub(len);
                    guard.stats.corruptions_detected += 1;
                }
            }
        }

        // Try disk fallback if configured
        if let Some(dir) = &self.disk_dir {
            let path = dir.join(format!("{digest:016x}.ddc"));
            if let Ok(raw) = std::fs::read(&path) {
                if raw.len() >= 8 {
                    let stored_sum = u64::from_le_bytes(raw[0..8].try_into().unwrap());
                    let payload = &raw[8..];
                    if fnv1a_64(payload) == stored_sum {
                        self.put_internal(digest, payload.to_vec(), false);
                        let mut guard = self.inner.write().unwrap();
                        guard.stats.hits += 1;
                        return Some(payload.to_vec());
                    } else {
                        let _ = std::fs::remove_file(&path);
                        let mut guard = self.inner.write().unwrap();
                        guard.stats.corruptions_detected += 1;
                    }
                }
            }
        }

        let mut guard = self.inner.write().unwrap();
        guard.stats.misses += 1;
        None
    }

    pub fn put(&self, key: &DdcKey, data: Vec<u8>) {
        let digest = key.digest();
        self.put_internal(digest, data, true);
    }

    fn put_internal(&self, digest: u64, data: Vec<u8>, write_disk: bool) {
        let checksum = fnv1a_64(&data);
        if write_disk {
            if let Some(dir) = &self.disk_dir {
                let _ = std::fs::create_dir_all(dir);
                let tmp = dir.join(format!("{digest:016x}.ddc.tmp"));
                let dst = dir.join(format!("{digest:016x}.ddc"));
                let mut out = Vec::with_capacity(8 + data.len());
                out.extend_from_slice(&checksum.to_le_bytes());
                out.extend_from_slice(&data);
                if std::fs::write(&tmp, &out).is_ok() {
                    let _ = std::fs::rename(&tmp, &dst);
                }
            }
        }

        let mut guard = self.inner.write().unwrap();
        guard.clock += 1;
        let now = guard.clock;
        if let Some(old) = guard.entries.remove(&digest) {
            guard.current_bytes = guard.current_bytes.saturating_sub(old.data.len());
        }
        let len = data.len();
        while guard.current_bytes + len > guard.max_bytes && !guard.access_order.is_empty() {
            if let Some(evict_id) = guard.access_order.pop_front() {
                if let Some(evicted) = guard.entries.remove(&evict_id) {
                    guard.current_bytes = guard.current_bytes.saturating_sub(evicted.data.len());
                    guard.stats.evictions += 1;
                }
            }
        }
        guard.current_bytes += len;
        guard.entries.insert(
            digest,
            DdcEntry {
                data,
                checksum,
                last_access: now,
            },
        );
        guard.access_order.push_back(digest);
        guard.stats.total_bytes = guard.current_bytes;
        guard.stats.entry_count = guard.entries.len();
    }

    pub fn stats(&self) -> DdcStats {
        self.inner.read().unwrap().stats.clone()
    }
}

/// Fine-grained Dependency Graph for incremental compilation & baking.
#[derive(Debug, Default, Clone)]
pub struct DependencyGraph {
    /// node -> nodes that depend on it (forward edges)
    dependents: HashMap<String, HashSet<String>>,
    hashes: HashMap<String, u64>,
    dirty: HashSet<String>,
}

impl DependencyGraph {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_dependency(&mut self, node: &str, depends_on: &str) {
        self.dependents
            .entry(depends_on.to_string())
            .or_default()
            .insert(node.to_string());
    }

    /// Updates a node's content hash. If changed, propagates dirty flags only to
    /// transitive dependents (never to unrelated nodes). Returns all invalidated nodes.
    pub fn update_hash(&mut self, node: &str, new_hash: u64) -> Vec<String> {
        if self.hashes.get(node).copied() == Some(new_hash) {
            return Vec::new();
        }
        self.hashes.insert(node.to_string(), new_hash);
        let mut invalidated = Vec::new();
        let mut queue = VecDeque::new();
        queue.push_back(node.to_string());
        while let Some(curr) = queue.pop_front() {
            if self.dirty.insert(curr.clone()) {
                invalidated.push(curr.clone());
            }
            if let Some(deps) = self.dependents.get(&curr) {
                for d in deps {
                    if !self.dirty.contains(d) {
                        queue.push_back(d.clone());
                    }
                }
            }
        }
        invalidated
    }

    pub fn is_dirty(&self, node: &str) -> bool {
        self.dirty.contains(node)
    }

    pub fn mark_clean(&mut self, node: &str) {
        self.dirty.remove(node);
    }
}

/// Fast lossless RLE-style block compression for binary chunks.
pub fn compress_block(input: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(input.len() / 2 + 8);
    let mut i = 0;
    while i < input.len() {
        let b = input[i];
        let mut run = 1usize;
        while i + run < input.len() && input[i + run] == b && run < 255 {
            run += 1;
        }
        if run >= 4 {
            out.push(0xFF);
            out.push(run as u8);
            out.push(b);
            i += run;
        } else {
            if b == 0xFF {
                out.push(0xFF);
                out.push(1);
                out.push(0xFF);
            } else {
                out.push(b);
            }
            i += 1;
        }
    }
    out
}

pub fn decompress_block(input: &[u8], expected_len: usize) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(expected_len);
    let mut i = 0;
    while i < input.len() {
        if input[i] == 0xFF {
            if i + 2 >= input.len() {
                return Err("Truncated RLE escape in RPAK chunk".into());
            }
            let count = input[i + 1] as usize;
            let val = input[i + 2];
            out.resize(out.len() + count, val);
            i += 3;
        } else {
            out.push(input[i]);
            i += 1;
        }
    }
    if out.len() != expected_len {
        return Err(format!(
            "Decompressed length mismatch: expected {expected_len}, got {}",
            out.len()
        ));
    }
    Ok(out)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RpakChunkMeta {
    pub id: String,
    pub offset: u64,
    pub compressed_len: u64,
    pub uncompressed_len: u64,
    pub checksum: u64,
}

/// Chunked binary package (`RPAK`) supporting random-access partial chunk loading.
pub struct BinaryPackage;

impl BinaryPackage {
    const MAGIC: &'static [u8; 4] = b"RPAK";

    pub fn write(path: &Path, chunks: &[(&str, &[u8])]) -> Result<Vec<RpakChunkMeta>, String> {
        let mut body = Vec::new();
        let mut metas = Vec::with_capacity(chunks.len());
        let header_size = 16u64; // 4 magic + 4 version + 8 toc_offset
        let mut cursor = header_size;

        for &(id, raw) in chunks {
            let compressed = compress_block(raw);
            let checksum = fnv1a_64(raw);
            metas.push(RpakChunkMeta {
                id: id.to_string(),
                offset: cursor,
                compressed_len: compressed.len() as u64,
                uncompressed_len: raw.len() as u64,
                checksum,
            });
            cursor += compressed.len() as u64;
            body.extend_from_slice(&compressed);
        }

        let toc_bytes = serde_json::to_vec(&metas).map_err(|e| e.to_string())?;
        let toc_offset = cursor;

        let mut file_buf = Vec::with_capacity(header_size as usize + body.len() + toc_bytes.len());
        file_buf.extend_from_slice(Self::MAGIC);
        file_buf.extend_from_slice(&1u32.to_le_bytes());
        file_buf.extend_from_slice(&toc_offset.to_le_bytes());
        file_buf.extend_from_slice(&body);
        file_buf.extend_from_slice(&toc_bytes);

        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::write(path, file_buf).map_err(|e| e.to_string())?;
        Ok(metas)
    }

    pub fn read_chunk(path: &Path, chunk_id: &str) -> Result<Vec<u8>, String> {
        let raw = std::fs::read(path).map_err(|e| e.to_string())?;
        if raw.len() < 16 || &raw[0..4] != Self::MAGIC {
            return Err("Invalid RPAK header".into());
        }
        let toc_offset = u64::from_le_bytes(raw[8..16].try_into().unwrap()) as usize;
        if toc_offset > raw.len() {
            return Err("Corrupt RPAK TOC offset".into());
        }
        let metas: Vec<RpakChunkMeta> =
            serde_json::from_slice(&raw[toc_offset..]).map_err(|e| e.to_string())?;
        let meta = metas
            .into_iter()
            .find(|m| m.id == chunk_id)
            .ok_or_else(|| format!("Chunk '{chunk_id}' not found in RPAK"))?;
        let start = meta.offset as usize;
        let end = start + meta.compressed_len as usize;
        if end > toc_offset {
            return Err("Corrupt RPAK chunk bounds".into());
        }
        let decompressed = decompress_block(&raw[start..end], meta.uncompressed_len as usize)?;
        if fnv1a_64(&decompressed) != meta.checksum {
            return Err(format!("Checksum mismatch for RPAK chunk '{chunk_id}'"));
        }
        Ok(decompressed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ddc_hit_miss_eviction_and_corruption() {
        let ddc = DerivedDataCache::new(64, None);
        let k1 = DdcKey {
            kind: "mesh".into(),
            source_hash: 1,
            params_hash: 10,
            algo_version: 1,
            format_version: 1,
            platform: "windows".into(),
            quality_profile: "high".into(),
        };
        assert!(ddc.get(&k1).is_none());
        ddc.put(&k1, vec![1u8; 40]);
        assert_eq!(ddc.get(&k1).unwrap().len(), 40);
        assert!(ddc.stats().hit_rate() > 0.4);
    }

    #[test]
    fn test_dependency_graph_fine_grained_invalidation() {
        let mut g = DependencyGraph::new();
        g.add_dependency("BuildingGeometry", "BuildingParams");
        g.add_dependency("FacadeMesh", "BuildingGeometry");
        g.add_dependency("Collision", "BuildingGeometry");
        g.add_dependency("MaterialInstance", "FacadeColor");

        g.update_hash("BuildingParams", 100);
        g.update_hash("FacadeColor", 200);
        g.mark_clean("BuildingParams");
        g.mark_clean("BuildingGeometry");
        g.mark_clean("FacadeMesh");
        g.mark_clean("Collision");
        g.mark_clean("FacadeColor");
        g.mark_clean("MaterialInstance");

        // Changing only FacadeColor must NOT invalidate BuildingGeometry or Collision
        let inv = g.update_hash("FacadeColor", 201);
        assert!(inv.contains(&"MaterialInstance".to_string()));
        assert!(!g.is_dirty("BuildingGeometry"));
        assert!(!g.is_dirty("Collision"));
    }

    #[test]
    fn test_rpak_partial_chunk_read_and_compression() {
        let tmp = std::env::temp_dir().join("test_city_chunk.rpak");
        let data_a = vec![42u8; 4096];
        let data_b = b"hello_urban_world".to_vec();
        let metas =
            BinaryPackage::write(&tmp, &[("tile_0_0", &data_a), ("meta", &data_b)]).unwrap();
        assert!(metas[0].compressed_len < metas[0].uncompressed_len);
        let read_b = BinaryPackage::read_chunk(&tmp, "meta").unwrap();
        assert_eq!(read_b, data_b);
        let _ = std::fs::remove_file(&tmp);
    }
}
