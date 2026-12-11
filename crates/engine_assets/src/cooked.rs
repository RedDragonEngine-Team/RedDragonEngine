//! Cooked Binary Geometry Format (`.emesh`) & Persistent Derived Data Cache (DDC) (`engine_assets::cooked`).
//!
//! Separates authoring/import formats (OBJ, GLB, FBX) from a fast, chunked, 16-byte-aligned,
//! LZ4-compressed binary runtime cache validated by `blake3` content hashes:
//! - Instant warm startup (zero text OBJ/JSON parsing on subsequent launches)
//! - Selective O(1) header/bounds reads without decompressing vertex/index payloads
//! - Automatic invalidation when source file fingerprint or `FORMAT_VERSION` changes

use anyhow::{bail, Context, Result};
use bytemuck::{Pod, Zeroable};
use engine_core::material::Material;
use engine_core::mesh::{Aabb, MeshData, MorphTargetDelta, SkinWeight, Vertex};
use glam::Vec3;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const EMSH_MAGIC: [u8; 4] = *b"EMSH";
pub const EPAK_MAGIC: [u8; 4] = *b"EPAK";
pub const COOKED_FORMAT_VERSION: u32 = 1;
const PACKAGED_MESH_MANIFEST_VERSION: u32 = 1;

#[derive(serde::Serialize, serde::Deserialize)]
struct PackagedMeshManifest {
    version: u32,
    /// Registry aliases are separate from the names stored inside `.emesh` payloads.
    meshes: BTreeMap<String, String>,
}

/// Publishes a package manifest after all content-addressed meshes have been written.
pub fn write_packaged_meshes(root: &Path, meshes: &BTreeMap<String, MeshData>) -> Result<()> {
    let dir = root.join("Content").join("Cooked").join("Meshes");
    fs::create_dir_all(&dir)?;
    let mut manifest = PackagedMeshManifest {
        version: PACKAGED_MESH_MANIFEST_VERSION,
        meshes: BTreeMap::new(),
    };
    for (name, mesh) in meshes {
        let payload = cook_mesh_to_bytes(mesh).with_context(|| format!("Cook mesh {name}"))?;
        let hash = blake3::hash(&payload).to_hex().to_string();
        let path = dir.join(format!("{hash}.emesh"));
        if fs::read(&path).ok().as_deref() != Some(payload.as_slice()) {
            fs::write(&path, &payload).with_context(|| format!("Write mesh {name}"))?;
        }
        manifest.meshes.insert(name.clone(), hash);
    }
    let path = dir.join("manifest.json");
    fs::write(path, serde_json::to_vec(&manifest)?)?;
    Ok(())
}

/// Returns `None` for pre-manifest exports and an error for an incomplete or damaged cooked export.
pub fn read_packaged_meshes(root: &Path) -> Result<Option<BTreeMap<String, MeshData>>> {
    let dir = root.join("Content").join("Cooked").join("Meshes");
    let bytes = match fs::read(dir.join("manifest.json")) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    let manifest: PackagedMeshManifest = serde_json::from_slice(&bytes)?;
    if manifest.version != PACKAGED_MESH_MANIFEST_VERSION {
        bail!(
            "Unsupported packaged mesh manifest version {}",
            manifest.version
        );
    }
    let mut meshes = BTreeMap::new();
    for (name, hash) in manifest.meshes {
        let digest = blake3::Hash::from_hex(&hash)
            .with_context(|| format!("Invalid mesh digest for {name}"))?;
        let bytes = fs::read(dir.join(format!("{digest}.emesh")))
            .with_context(|| format!("Read cooked mesh {name}"))?;
        if blake3::hash(&bytes) != digest {
            bail!("Cooked mesh {name} did not match its package digest");
        }
        let mesh = load_cooked_mesh_from_bytes(&bytes)
            .with_context(|| format!("Decode cooked mesh {name}"))?;
        meshes.insert(name, mesh);
    }
    Ok(Some(meshes))
}

const COMP_NONE: u32 = 0;
const COMP_LZ4: u32 = 1;

#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChunkKind {
    Metadata = 1,
    Vertices = 2,
    Indices = 3,
    SkinWeights = 4,
    LodTable = 5,
    SecondarySkinWeights = 6,
    Tangents = 7,
    Uv1 = 8,
    MorphTargets = 9,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct CookedMeshHeader {
    magic: [u8; 4],
    version: u32,
    chunk_count: u32,
    _reserved: u32,
    content_hash: [u8; 32],
    aabb_min: [f32; 3],
    _pad0: f32,
    aabb_max: [f32; 3],
    _pad1: f32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct ChunkEntry {
    kind: u32,
    compression: u32,
    offset: u64,
    uncompressed_size: u32,
    compressed_size: u32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct SkinWeightPod {
    joints: [u16; 4],
    weights: [f32; 4],
}

#[derive(serde::Serialize, serde::Deserialize)]
struct MeshMetaChunk {
    name: String,
    material_name: String,
    lod_distances: Vec<f32>,
    lod_index_counts: Vec<u32>,
}

fn align16(n: usize) -> usize {
    (n + 15) & !15
}

/// Computes a deterministic `blake3` source fingerprint using actual file byte content + `COOKED_FORMAT_VERSION` + salt
/// so unchanged assets are NEVER recompiled even across git checkouts or timestamp changes (`§3`).
pub fn source_file_fingerprint(path: &Path, extra_salt: &str) -> Result<[u8; 32]> {
    let bytes =
        fs::read(path).with_context(|| format!("read source asset '{}'", path.display()))?;
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"DDC_SRC_V3");
    hasher.update(&COOKED_FORMAT_VERSION.to_le_bytes());
    hasher.update(extra_salt.as_bytes());
    hasher.update(&(bytes.len() as u64).to_le_bytes());
    hasher.update(&bytes);
    Ok(*hasher.finalize().as_bytes())
}

/// Serializes a single `MeshData` into the chunked, 16-byte-aligned, LZ4-compressed `.emesh` binary format.
pub fn cook_mesh_to_bytes(mesh: &MeshData) -> Result<Vec<u8>> {
    let aabb = mesh.aabb();

    let meta = MeshMetaChunk {
        name: mesh.name.clone(),
        material_name: mesh.material_name.clone(),
        lod_distances: mesh.lod_meshes.iter().map(|(d, _)| *d).collect(),
        lod_index_counts: mesh
            .lod_meshes
            .iter()
            .map(|(_, idx)| idx.len() as u32)
            .collect(),
    };
    let meta_bytes = serde_json::to_vec(&meta)?;
    let vert_bytes: &[u8] = bytemuck::cast_slice(&mesh.vertices);
    let idx_bytes: &[u8] = bytemuck::cast_slice(&mesh.indices);
    let lod_flat: Vec<u32> = mesh
        .lod_meshes
        .iter()
        .flat_map(|(_, idx)| idx.iter().copied())
        .collect();
    let lod_bytes: &[u8] = bytemuck::cast_slice(&lod_flat);

    let mut raw_chunks: Vec<(ChunkKind, Vec<u8>, bool)> = vec![
        (ChunkKind::Metadata, meta_bytes, false),
        (ChunkKind::Vertices, vert_bytes.to_vec(), true),
        (ChunkKind::Indices, idx_bytes.to_vec(), true),
    ];
    for (kind, skin) in [
        (ChunkKind::SkinWeights, &mesh.skin_weights),
        (
            ChunkKind::SecondarySkinWeights,
            &mesh.secondary_skin_weights,
        ),
    ] {
        if !skin.is_empty() {
            let pods: Vec<_> = skin
                .iter()
                .map(|sw| SkinWeightPod {
                    joints: sw.joints,
                    weights: sw.weights,
                })
                .collect();
            raw_chunks.push((kind, bytemuck::cast_slice(&pods).to_vec(), true));
        }
    }
    if !lod_bytes.is_empty() {
        raw_chunks.push((ChunkKind::LodTable, lod_bytes.to_vec(), true));
    }
    if !mesh.tangents.is_empty() {
        raw_chunks.push((
            ChunkKind::Tangents,
            bytemuck::cast_slice(&mesh.tangents).to_vec(),
            true,
        ));
    }
    if !mesh.uv1.is_empty() {
        raw_chunks.push((
            ChunkKind::Uv1,
            bytemuck::cast_slice(&mesh.uv1).to_vec(),
            true,
        ));
    }
    if !mesh.morph_targets.is_empty() || !mesh.default_morph_weights.is_empty() {
        raw_chunks.push((
            ChunkKind::MorphTargets,
            serde_json::to_vec(&(&mesh.default_morph_weights, &mesh.morph_targets))?,
            true,
        ));
    }

    let header_size = std::mem::size_of::<CookedMeshHeader>();
    let table_size = raw_chunks.len() * std::mem::size_of::<ChunkEntry>();
    let mut cursor = align16(header_size + table_size);

    let mut entries = Vec::with_capacity(raw_chunks.len());
    let mut payloads = Vec::with_capacity(raw_chunks.len());
    let mut payload_hasher = blake3::Hasher::new();

    for (kind, raw, allow_lz4) in raw_chunks {
        let uncompressed_size = raw.len() as u32;
        let (compression, data) = if allow_lz4 && raw.len() >= 256 {
            let comp = lz4_flex::compress(&raw);
            if comp.len() < raw.len() {
                (COMP_LZ4, comp)
            } else {
                (COMP_NONE, raw)
            }
        } else {
            (COMP_NONE, raw)
        };
        payload_hasher.update(&(kind as u32).to_le_bytes());
        payload_hasher.update(&data);
        let compressed_size = data.len() as u32;
        entries.push(ChunkEntry {
            kind: kind as u32,
            compression,
            offset: cursor as u64,
            uncompressed_size,
            compressed_size,
        });
        cursor = align16(cursor + data.len());
        payloads.push(data);
    }

    let header = CookedMeshHeader {
        magic: EMSH_MAGIC,
        version: COOKED_FORMAT_VERSION,
        chunk_count: entries.len() as u32,
        _reserved: 0,
        content_hash: *payload_hasher.finalize().as_bytes(),
        aabb_min: aabb.min.to_array(),
        _pad0: 0.0,
        aabb_max: aabb.max.to_array(),
        _pad1: 0.0,
    };

    let mut out = vec![0u8; cursor];
    out[..header_size].copy_from_slice(bytemuck::bytes_of(&header));
    let entry_bytes: &[u8] = bytemuck::cast_slice(&entries);
    out[header_size..header_size + entry_bytes.len()].copy_from_slice(entry_bytes);
    for (entry, data) in entries.iter().zip(payloads.iter()) {
        let start = entry.offset as usize;
        out[start..start + data.len()].copy_from_slice(data);
    }
    Ok(out)
}

/// O(1) selective header read: returns the cached `Aabb` without decompressing vertex/index chunks.
pub fn read_cooked_mesh_bounds(bytes: &[u8]) -> Result<Aabb> {
    let header_size = std::mem::size_of::<CookedMeshHeader>();
    if bytes.len() < header_size {
        bail!("Cooked mesh buffer too small ({} bytes)", bytes.len());
    }
    let header: CookedMeshHeader = bytemuck::pod_read_unaligned(&bytes[..header_size]);
    if header.magic != EMSH_MAGIC || header.version != COOKED_FORMAT_VERSION {
        bail!("Invalid or outdated .emesh header");
    }
    Ok(Aabb {
        min: Vec3::from_array(header.aabb_min),
        max: Vec3::from_array(header.aabb_max),
    })
}

fn decode_pod_chunk<T: bytemuck::Pod>(raw: &[u8]) -> Result<Vec<T>> {
    let size = std::mem::size_of::<T>();
    if !raw.len().is_multiple_of(size) {
        bail!("Incomplete cooked mesh element");
    }
    let mut values = vec![T::zeroed(); raw.len() / size];
    bytemuck::cast_slice_mut(&mut values).copy_from_slice(raw);
    Ok(values)
}

/// Loads & validates a `.emesh` binary buffer back into `MeshData` (verifying `blake3` integrity).
pub fn load_cooked_mesh_from_bytes(bytes: &[u8]) -> Result<MeshData> {
    let header_size = std::mem::size_of::<CookedMeshHeader>();
    if bytes.len() < header_size {
        bail!("Cooked mesh truncated");
    }
    let header: CookedMeshHeader = bytemuck::pod_read_unaligned(&bytes[..header_size]);
    if header.magic != EMSH_MAGIC {
        bail!("Bad .emesh magic");
    }
    if header.version != COOKED_FORMAT_VERSION {
        bail!("Unsupported .emesh version {}", header.version);
    }
    let entry_size = std::mem::size_of::<ChunkEntry>();
    let table_end = header_size + header.chunk_count as usize * entry_size;
    if bytes.len() < table_end {
        bail!("Cooked mesh chunk table truncated");
    }
    let entries: Vec<ChunkEntry> = bytes[header_size..table_end]
        .chunks_exact(entry_size)
        .map(bytemuck::pod_read_unaligned)
        .collect();

    // Verify full payload integrity via blake3
    let mut hasher = blake3::Hasher::new();
    for e in &entries {
        let start = e.offset as usize;
        let end = start.saturating_add(e.compressed_size as usize);
        if end > bytes.len() {
            bail!("Cooked chunk out of bounds");
        }
        hasher.update(&e.kind.to_le_bytes());
        hasher.update(&bytes[start..end]);
    }
    if *hasher.finalize().as_bytes() != header.content_hash {
        bail!("Cooked .emesh blake3 integrity check failed (corrupted cache)");
    }

    let decode_chunk = |e: &ChunkEntry| -> Result<Vec<u8>> {
        let slice = &bytes[e.offset as usize..(e.offset as usize + e.compressed_size as usize)];
        match e.compression {
            COMP_NONE => Ok(slice.to_vec()),
            COMP_LZ4 => lz4_flex::decompress(slice, e.uncompressed_size as usize)
                .map_err(|err| anyhow::anyhow!("LZ4 decompress error: {}", err)),
            other => bail!("Unknown chunk compression {}", other),
        }
    };

    let mut meta: Option<MeshMetaChunk> = None;
    let mut vertices: Vec<Vertex> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    let mut skin_weights: Vec<SkinWeight> = Vec::new();
    let mut secondary_skin_weights = Vec::new();
    let mut tangents = Vec::new();
    let mut uv1 = Vec::new();
    let mut default_morph_weights = Vec::<f32>::new();
    let mut morph_targets = Vec::<MorphTargetDelta>::new();
    let mut lod_flat: Vec<u32> = Vec::new();

    for e in &entries {
        let raw = decode_chunk(e)?;
        match e.kind {
            k if k == ChunkKind::Metadata as u32 => {
                meta = Some(serde_json::from_slice(&raw)?);
            }
            k if k == ChunkKind::Vertices as u32 => {
                vertices = decode_pod_chunk(&raw)?;
            }
            k if k == ChunkKind::Indices as u32 => {
                indices = decode_pod_chunk(&raw)?;
            }
            k if k == ChunkKind::SkinWeights as u32
                || k == ChunkKind::SecondarySkinWeights as u32 =>
            {
                let weights = decode_pod_chunk::<SkinWeightPod>(&raw)?
                    .into_iter()
                    .map(|p| SkinWeight {
                        joints: p.joints,
                        weights: p.weights,
                    })
                    .collect();
                if k == ChunkKind::SkinWeights as u32 {
                    skin_weights = weights;
                } else {
                    secondary_skin_weights = weights;
                }
            }
            k if k == ChunkKind::LodTable as u32 => {
                lod_flat = decode_pod_chunk(&raw)?;
            }
            k if k == ChunkKind::Tangents as u32 => tangents = decode_pod_chunk(&raw)?,
            k if k == ChunkKind::Uv1 as u32 => uv1 = decode_pod_chunk(&raw)?,
            k if k == ChunkKind::MorphTargets as u32 => {
                (default_morph_weights, morph_targets) = serde_json::from_slice(&raw)?;
            }
            _ => {}
        }
    }

    let meta = meta.ok_or_else(|| anyhow::anyhow!("Cooked .emesh missing metadata chunk"))?;
    let mut mesh = MeshData::new(meta.name, vertices, indices);
    mesh.material_name = meta.material_name;
    mesh.skin_weights = skin_weights;
    mesh.secondary_skin_weights = secondary_skin_weights;
    mesh.tangents = tangents;
    mesh.uv1 = uv1;
    mesh.default_morph_weights = default_morph_weights;
    mesh.morph_targets = morph_targets;
    let mut lod_cursor = 0usize;
    for (dist, count) in meta.lod_distances.into_iter().zip(meta.lod_index_counts) {
        let c = count as usize;
        if lod_cursor + c <= lod_flat.len() {
            mesh.lod_meshes
                .push((dist, lod_flat[lod_cursor..lod_cursor + c].to_vec()));
            lod_cursor += c;
        }
    }
    Ok(mesh)
}

/// Persistent Derived Data Cache (DDC) on disk for multi-mesh cooked packages (`.epak`).
pub struct DerivedDataCache {
    pub root_dir: PathBuf,
}

impl DerivedDataCache {
    pub fn new(root_dir: impl Into<PathBuf>) -> Self {
        Self {
            root_dir: root_dir.into(),
        }
    }

    /// Shared runtime DDC path (`RDE_DDC_DIR` or `Saved/DDC`).
    pub fn default_local() -> Self {
        Self::new(engine_core::storage::derived_data_cache_dir())
    }

    pub fn bundle_path(&self, key_name: &str, source_hash: &[u8; 32]) -> PathBuf {
        let mut hex = String::with_capacity(16);
        for b in &source_hash[..8] {
            hex.push_str(&format!("{:02x}", b));
        }
        self.root_dir.join(format!("{}_{}.epak", key_name, hex))
    }

    /// Saves a cooked bundle of meshes + materials as a single `.epak` archive on disk.
    pub fn save_bundle(
        &self,
        key_name: &str,
        source_hash: &[u8; 32],
        meshes: &[MeshData],
        materials: &[Material],
    ) -> Result<PathBuf> {
        fs::create_dir_all(&self.root_dir)?;
        let path = self.bundle_path(key_name, source_hash);

        let mat_json = serde_json::to_vec(materials)?;
        let mat_comp = lz4_flex::compress_prepend_size(&mat_json);

        let mut cooked_meshes = Vec::with_capacity(meshes.len());
        for m in meshes {
            cooked_meshes.push(cook_mesh_to_bytes(m)?);
        }

        let mut out = Vec::with_capacity(
            64 + mat_comp.len() + cooked_meshes.iter().map(|v| v.len() + 4).sum::<usize>(),
        );
        out.extend_from_slice(&EPAK_MAGIC);
        out.extend_from_slice(&COOKED_FORMAT_VERSION.to_le_bytes());
        out.extend_from_slice(source_hash);
        out.extend_from_slice(&(mat_comp.len() as u32).to_le_bytes());
        out.extend_from_slice(&mat_comp);
        out.extend_from_slice(&(cooked_meshes.len() as u32).to_le_bytes());
        for cm in &cooked_meshes {
            out.extend_from_slice(&(cm.len() as u32).to_le_bytes());
            out.extend_from_slice(cm);
        }
        engine_core::storage::write_atomic(&path, |writer| {
            std::io::Write::write_all(writer, &out)?;
            Ok(())
        })?;
        Ok(path)
    }

    /// Attempts to load a valid `.epak` bundle from the DDC; returns `Ok(None)` on cache miss or version mismatch.
    pub fn try_load_bundle(
        &self,
        key_name: &str,
        expected_source_hash: &[u8; 32],
    ) -> Result<Option<(Vec<MeshData>, Vec<Material>)>> {
        let path = self.bundle_path(key_name, expected_source_hash);
        if !path.exists() {
            return Ok(None);
        }
        let bytes = fs::read(&path)?;
        if bytes.len() < 44 || bytes[0..4] != EPAK_MAGIC {
            return Ok(None);
        }
        let ver = u32::from_le_bytes(bytes[4..8].try_into()?);
        if ver != COOKED_FORMAT_VERSION || &bytes[8..40] != expected_source_hash {
            return Ok(None);
        }
        let mut cur = 40usize;
        let mat_len = u32::from_le_bytes(bytes[cur..cur + 4].try_into()?) as usize;
        cur += 4;
        if cur + mat_len + 4 > bytes.len() {
            return Ok(None);
        }
        let mat_raw = lz4_flex::decompress_size_prepended(&bytes[cur..cur + mat_len])
            .map_err(|e| anyhow::anyhow!("EPAK materials decompress failed: {}", e))?;
        let materials: Vec<Material> = serde_json::from_slice(&mat_raw)?;
        cur += mat_len;

        let mesh_count = u32::from_le_bytes(bytes[cur..cur + 4].try_into()?) as usize;
        cur += 4;
        let mut meshes = Vec::with_capacity(mesh_count);
        for _ in 0..mesh_count {
            if cur + 4 > bytes.len() {
                return Ok(None);
            }
            let len = u32::from_le_bytes(bytes[cur..cur + 4].try_into()?) as usize;
            cur += 4;
            if cur + len > bytes.len() {
                return Ok(None);
            }
            meshes.push(load_cooked_mesh_from_bytes(&bytes[cur..cur + len])?);
            cur += len;
        }
        Ok(Some((meshes, materials)))
    }
}

/// Cooks a `CompressedAnimationClip` into LZ4-compressed `.eanim` bytes (`§3`, `§10`).
pub fn cook_animation_clip_to_bytes(
    clip: &engine_animation::AnimationClip,
    pos_tol_m: f32,
    rot_tol_deg: f32,
) -> Result<Vec<u8>> {
    let comp = engine_animation::compression::CompressedAnimationClip::from_clip(
        clip,
        pos_tol_m,
        rot_tol_deg,
    );
    let json = serde_json::to_vec(&comp)?;
    let comp_bytes = lz4_flex::compress_prepend_size(&json);
    let mut out = Vec::with_capacity(12 + comp_bytes.len());
    out.extend_from_slice(b"EANI");
    out.extend_from_slice(&COOKED_FORMAT_VERSION.to_le_bytes());
    out.extend_from_slice(&(comp_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&comp_bytes);
    Ok(out)
}

/// Cooks a compiled shader payload (SPIR-V or WGSL) into `.eshader` DDC bytes (`§3`).
pub fn cook_shader_to_bytes(name: &str, spirv_words: &[u32]) -> Result<Vec<u8>> {
    let raw: &[u8] = bytemuck::cast_slice(spirv_words);
    let comp_bytes = lz4_flex::compress_prepend_size(raw);
    let mut out = Vec::with_capacity(16 + name.len() + comp_bytes.len());
    out.extend_from_slice(b"ESHD");
    out.extend_from_slice(&COOKED_FORMAT_VERSION.to_le_bytes());
    out.extend_from_slice(&(name.len() as u32).to_le_bytes());
    out.extend_from_slice(name.as_bytes());
    out.extend_from_slice(&(comp_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&comp_bytes);
    Ok(out)
}

/// Cooks a serialized World/Map JSON into LZ4-compressed `.escene` DDC bytes (`§3`).
pub fn cook_scene_json_to_bytes(scene_json: &[u8]) -> Result<Vec<u8>> {
    let hash = blake3::hash(scene_json);
    let comp_bytes = lz4_flex::compress_prepend_size(scene_json);
    let mut out = Vec::with_capacity(44 + comp_bytes.len());
    out.extend_from_slice(b"ESCN");
    out.extend_from_slice(&COOKED_FORMAT_VERSION.to_le_bytes());
    out.extend_from_slice(hash.as_bytes());
    out.extend_from_slice(&(comp_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&comp_bytes);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packaged_mesh_manifest_preserves_aliases_and_detects_a_damaged_payload() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("rde-cooked-{}-{unique}", std::process::id()));
        assert!(read_packaged_meshes(&root).unwrap().is_none());
        let mesh = MeshData::cube(1.0);
        let meshes = BTreeMap::from([
            ("my/mesh".to_string(), mesh.clone()),
            ("my_mesh".to_string(), mesh.clone()),
        ]);
        write_packaged_meshes(&root, &meshes).unwrap();
        let loaded = read_packaged_meshes(&root).unwrap().unwrap();
        assert_eq!(
            loaded.keys().collect::<Vec<_>>(),
            meshes.keys().collect::<Vec<_>>()
        );
        assert_eq!(loaded["my/mesh"].name, mesh.name);
        assert_eq!(loaded["my_mesh"].indices, mesh.indices);
        let dir = root.join("Content").join("Cooked").join("Meshes");
        let mut payloads = fs::read_dir(&dir)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "emesh"));
        let payload = payloads.next().unwrap();
        assert!(payloads.next().is_none());
        fs::write(payload, b"damaged").unwrap();
        assert!(read_packaged_meshes(&root).is_err());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn empty_district_mesh_roundtrips_both_cooked_and_legacy_formats() {
        let mesh = MeshData::new("unused facade", vec![], vec![]);
        let restored = load_cooked_mesh_from_bytes(&cook_mesh_to_bytes(&mesh).unwrap()).unwrap();
        assert_eq!(restored.name, mesh.name);
        let json = serde_json::to_value(&mesh).unwrap();
        let loaded: MeshData = serde_json::from_value(json).unwrap();
        assert!(loaded.vertices.is_empty());
        assert_eq!(loaded.aabb().min, mesh.aabb().min);
    }

    #[test]
    fn test_cooked_emesh_roundtrip_and_selective_bounds() {
        let mut mesh = MeshData::sphere(2.5, 16, 24);
        mesh.material_name = "stone_pbr".into();
        mesh.lod_meshes
            .push((20.0, mesh.indices[..mesh.indices.len() / 2].to_vec()));
        let count = mesh.vertices.len();
        mesh.skin_weights = vec![
            SkinWeight {
                joints: [0; 4],
                weights: [0.75, 0.0, 0.0, 0.0]
            };
            count
        ];
        mesh.secondary_skin_weights = vec![
            SkinWeight {
                joints: [270; 4],
                weights: [0.25, 0.0, 0.0, 0.0]
            };
            count
        ];
        mesh.tangents = vec![[1.0, 0.0, 0.0, -1.0]; count];
        mesh.uv1 = vec![[0.1, 0.2]; count];
        mesh.default_morph_weights = vec![0.3];
        mesh.morph_targets.push(MorphTargetDelta {
            name: "Lift".into(),
            position_deltas: vec![[0.0, 0.1, 0.0]; count],
            tangent_deltas: vec![[0.0, 0.2, 0.0]; count],
            ..Default::default()
        });

        let bytes = cook_mesh_to_bytes(&mesh).expect("cook .emesh");
        let bounds = read_cooked_mesh_bounds(&bytes).expect("selective bounds read");
        assert!((bounds.max.y - 2.5).abs() < 1e-3);

        let loaded = load_cooked_mesh_from_bytes(&bytes).expect("load .emesh");
        assert_eq!(loaded.name, mesh.name);
        assert_eq!(loaded.material_name, "stone_pbr");
        assert_eq!(loaded.vertices.len(), mesh.vertices.len());
        assert_eq!(loaded.indices.len(), mesh.indices.len());
        assert_eq!(loaded.lod_meshes.len(), 1);
        assert_eq!(loaded.secondary_skin_weights.len(), count);
        assert_eq!(loaded.secondary_skin_weights[0].joints, [270; 4]);
        assert_eq!(loaded.tangents, mesh.tangents);
        assert_eq!(loaded.uv1, mesh.uv1);
        assert_eq!(loaded.default_morph_weights, [0.3]);
        assert_eq!(
            loaded.morph_targets[0].tangent_deltas,
            mesh.morph_targets[0].tangent_deltas
        );
    }

    #[test]
    fn test_cooked_emesh_detects_corruption() {
        let mesh = MeshData::cube(1.0);
        let mut bytes = cook_mesh_to_bytes(&mesh).expect("cook");
        let last = bytes.len() - 1;
        bytes[last] ^= 0xFF;
        assert!(load_cooked_mesh_from_bytes(&bytes).is_err());
    }
}
