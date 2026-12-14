//! DragonVault Versioned Material Collection Distribution, SHA-256 Verification & ZIP Installer
//! (`engine_assets::dragonvault_collections`, Mandato 68-LIB WS02–WS05).
//!
//! Responsibilities:
//! - Discover official versioned material collections under `assets/DragonVault/Materials/collections.json`
//! - Index collection materials into `DragonVaultIndex` with stable IDs (`dragonvault.material.<collection>.<cat>.<slug>`)
//! - Verify installed texture & material payloads on disk using FIPS 180-4 SHA-256
//! - Download only missing/corrupt category ZIP archives from official GitHub Releases (or an offline mirror folder)
//! - Safely extract Store/Deflate ZIP entries with strict `validate_safe_relative_path` traversal protection

use crate::dragonvault::{ContentMetadata, DragonVaultIndex};
use crate::interchange::validate_safe_relative_path;
use anyhow::{bail, ensure, Context, Result};
use engine_core::material::Material;
use engine_core::plugin_sdk::SemVer;
use flate2::read::DeflateDecoder;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::Command;

pub const COLLECTIONS_REL_DIR: &str = "assets/DragonVault/Materials";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VaultCollectionRegistry {
    pub schema_version: u32,
    pub collections: Vec<VaultCollectionSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VaultCollectionSummary {
    pub slug: String,
    pub name: String,
    pub version: String,
    pub manifest_path: String,
    pub manifest_sha256: String,
    pub material_count: usize,
    pub texture_count: usize,
    pub total_texture_bytes: u64,
    #[serde(default)]
    pub distribution: String,
    #[serde(default)]
    pub release_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VaultCollectionManifest {
    pub schema_version: u32,
    pub slug: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub engine_min_version: String,
    #[serde(default)]
    pub description: String,
    pub collection_root: String,
    #[serde(default)]
    pub distribution_method: String,
    #[serde(default)]
    pub github_release_tag: String,
    #[serde(default)]
    pub license: String,
    #[serde(default)]
    pub provenance: String,
    pub material_count: usize,
    pub texture_count: usize,
    pub total_uncompressed_texture_bytes: u64,
    pub total_compressed_archive_bytes: u64,
    #[serde(default)]
    pub archives: Vec<VaultArchiveAsset>,
    #[serde(default)]
    pub materials: Vec<VaultCollectionMaterialEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VaultArchiveAsset {
    pub name: String,
    pub category_folder: String,
    pub url: String,
    pub sha256: String,
    pub size_bytes: u64,
    pub texture_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VaultCollectionMaterialEntry {
    pub content_id: String,
    pub legacy_id: String,
    pub display_name: String,
    pub category: String,
    pub category_folder: String,
    pub category_slug: String,
    #[serde(default)]
    pub surface_type: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub description: String,
    pub material_json_path: String,
    pub material_json_sha256: String,
    pub archive_name: String,
    #[serde(default)]
    pub physical_scale_m: f32,
    #[serde(default)]
    pub uv_scale: Vec<f32>,
    #[serde(default)]
    pub normal_strength: f32,
    #[serde(default)]
    pub roughness: f32,
    #[serde(default)]
    pub roughness_range: Vec<f32>,
    #[serde(default)]
    pub metallic: f32,
    #[serde(default)]
    pub height_scale: f32,
    #[serde(default)]
    pub provenance: String,
    #[serde(default)]
    pub artistic_origin_note: String,
    #[serde(default)]
    pub license: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub synthesized_pbr_estimate: bool,
    #[serde(default)]
    pub source_blake3: Option<String>,
    pub maps: BTreeMap<String, Option<VaultTextureMapRef>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VaultTextureMapRef {
    pub relative_path: String,
    pub engine_relative_path: String,
    pub resolution: [u32; 2],
    pub color_space: String,
    #[serde(default)]
    pub normal_convention: Option<String>,
    pub sha256: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CollectionVerifyReport {
    pub slug: String,
    pub name: String,
    pub version: String,
    pub collection_dir: PathBuf,
    pub total_materials: usize,
    pub valid_materials: usize,
    pub total_textures: usize,
    pub valid_textures: usize,
    pub missing_files: Vec<String>,
    pub corrupt_files: Vec<String>,
    pub needed_archives: Vec<String>,
    pub archives_downloaded: usize,
    pub archives_reused_from_cache: usize,
    pub files_extracted: usize,
    pub complete_and_verified: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct InstalledCollectionState {
    slug: String,
    version: String,
    verified_materials: usize,
    verified_textures: usize,
    installed_at_unix_s: u64,
}

// ============================================================================
// FIPS 180-4 SHA-256 (Pure Rust, zero external crate dependencies)
// ============================================================================

const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

struct Sha256Hasher {
    state: [u32; 8],
    len_bits: u64,
    buf: [u8; 64],
    buf_len: usize,
}

impl Sha256Hasher {
    fn new() -> Self {
        Self {
            state: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
                0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
            ],
            len_bits: 0,
            buf: [0u8; 64],
            buf_len: 0,
        }
    }

    fn compress(state: &mut [u32; 8], block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        state[0] = state[0].wrapping_add(a);
        state[1] = state[1].wrapping_add(b);
        state[2] = state[2].wrapping_add(c);
        state[3] = state[3].wrapping_add(d);
        state[4] = state[4].wrapping_add(e);
        state[5] = state[5].wrapping_add(f);
        state[6] = state[6].wrapping_add(g);
        state[7] = state[7].wrapping_add(h);
    }

    fn update(&mut self, mut data: &[u8]) {
        self.len_bits = self.len_bits.wrapping_add((data.len() as u64) * 8);
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                let blk = self.buf;
                Self::compress(&mut self.state, &blk);
                self.buf_len = 0;
            }
        }
        while data.len() >= 64 {
            let blk: &[u8; 64] = data[..64].try_into().unwrap();
            Self::compress(&mut self.state, blk);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }

    fn finalize_hex(mut self) -> String {
        let len_bits = self.len_bits;
        self.update(&[0x80]);
        if self.buf_len > 56 {
            let pad = [0u8; 64];
            let rem = 64 - self.buf_len;
            self.buf[self.buf_len..64].copy_from_slice(&pad[..rem]);
            let blk = self.buf;
            Self::compress(&mut self.state, &blk);
            self.buf_len = 0;
        }
        while self.buf_len < 56 {
            self.buf[self.buf_len] = 0;
            self.buf_len += 1;
        }
        self.buf[56..64].copy_from_slice(&len_bits.to_be_bytes());
        let blk = self.buf;
        Self::compress(&mut self.state, &blk);

        let mut hex = String::with_capacity(64);
        for word in self.state {
            use std::fmt::Write;
            let _ = write!(&mut hex, "{word:08x}");
        }
        hex
    }
}

pub fn sha256_bytes(data: &[u8]) -> String {
    let mut h = Sha256Hasher::new();
    h.update(data);
    h.finalize_hex()
}

pub fn sha256_file(path: &Path) -> Result<String> {
    let f = File::open(path).with_context(|| format!("Opening {} for SHA-256", path.display()))?;
    let mut reader = BufReader::with_capacity(256 * 1024, f);
    let mut h = Sha256Hasher::new();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize_hex())
}

// ============================================================================
// Safe Pure-Rust ZIP Extractor (Central Directory + Store/Deflate + Path Guard)
// ============================================================================

fn read_u16_le(slice: &[u8], off: usize) -> Result<u16> {
    let b: [u8; 2] = slice
        .get(off..off + 2)
        .and_then(|s| s.try_into().ok())
        .context("Truncated ZIP u16")?;
    Ok(u16::from_le_bytes(b))
}

fn read_u32_le(slice: &[u8], off: usize) -> Result<u32> {
    let b: [u8; 4] = slice
        .get(off..off + 4)
        .and_then(|s| s.try_into().ok())
        .context("Truncated ZIP u32")?;
    Ok(u32::from_le_bytes(b))
}

/// Safely extracts entries from a ZIP archive into `dest_root`.
/// If `wanted_rel_paths` is `Some`, only extracts matching paths; otherwise extracts all files.
pub fn extract_zip_safely(
    zip_path: &Path,
    dest_root: &Path,
    wanted_rel_paths: Option<&BTreeSet<String>>,
) -> Result<usize> {
    let bytes = fs::read(zip_path).with_context(|| format!("Reading ZIP {}", zip_path.display()))?;
    ensure!(bytes.len() >= 22, "Invalid ZIP (too short): {}", zip_path.display());

    // Locate End of Central Directory (PK\x05\x06) scanning backwards in last 65KB
    let min_off = bytes.len().saturating_sub(65_536 + 22);
    let eocd_off = (min_off..=bytes.len() - 22)
        .rev()
        .find(|&i| bytes[i..i + 4] == [0x50, 0x4b, 0x05, 0x06])
        .context("ZIP EOCD signature missing")?;

    let entry_count = read_u16_le(&bytes, eocd_off + 10)? as usize;
    let cd_size = read_u32_le(&bytes, eocd_off + 12)? as usize;
    let cd_off = read_u32_le(&bytes, eocd_off + 16)? as usize;
    ensure!(
        cd_off.checked_add(cd_size).is_some_and(|e| e <= eocd_off),
        "Corrupt ZIP central directory bounds"
    );

    let mut pos = cd_off;
    let mut extracted = 0usize;
    for _ in 0..entry_count {
        ensure!(
            bytes.get(pos..pos + 4) == Some(&[0x50, 0x4b, 0x01, 0x02]),
            "Invalid ZIP central directory header at {pos}"
        );
        let method = read_u16_le(&bytes, pos + 10)?;
        let comp_size = read_u32_le(&bytes, pos + 20)? as usize;
        let uncomp_size = read_u32_le(&bytes, pos + 24)? as usize;
        let name_len = read_u16_le(&bytes, pos + 28)? as usize;
        let extra_len = read_u16_le(&bytes, pos + 30)? as usize;
        let comment_len = read_u16_le(&bytes, pos + 32)? as usize;
        let local_off = read_u32_le(&bytes, pos + 42)? as usize;
        let raw_name = bytes
            .get(pos + 46..pos + 46 + name_len)
            .context("Truncated ZIP entry name")?;
        let name_str = std::str::from_utf8(raw_name).context("Non-UTF8 ZIP entry name")?;
        pos += 46 + name_len + extra_len + comment_len;

        if name_str.ends_with('/') {
            continue;
        }
        let safe_rel = validate_safe_relative_path(name_str)?;
        if let Some(filter) = wanted_rel_paths {
            if !filter.contains(&safe_rel) {
                continue;
            }
        }
        ensure!(
            bytes.get(local_off..local_off + 4) == Some(&[0x50, 0x4b, 0x03, 0x04]),
            "Invalid ZIP local file header for {safe_rel}"
        );
        let l_name_len = read_u16_le(&bytes, local_off + 26)? as usize;
        let l_extra_len = read_u16_le(&bytes, local_off + 28)? as usize;
        let data_start = local_off + 30 + l_name_len + l_extra_len;
        let data_end = data_start
            .checked_add(comp_size)
            .filter(|&e| e <= cd_off)
            .context("Truncated ZIP entry payload")?;
        let compressed = &bytes[data_start..data_end];

        let out_bytes: Vec<u8> = match method {
            0 => compressed.to_vec(),
            8 => {
                let mut dec = DeflateDecoder::new(compressed);
                let mut buf = Vec::with_capacity(uncomp_size.min(64 * 1024 * 1024));
                dec.read_to_end(&mut buf)
                    .with_context(|| format!("Deflate decode failed for {safe_rel}"))?;
                ensure!(
                    buf.len() == uncomp_size,
                    "ZIP size mismatch for {safe_rel}: expected {uncomp_size}, got {}",
                    buf.len()
                );
                buf
            }
            other => bail!("Unsupported ZIP compression method {other} for {safe_rel}"),
        };

        let out_path = dest_root.join(&safe_rel);
        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let tmp_path = out_path.with_extension("tmp_extract");
        fs::write(&tmp_path, &out_bytes)?;
        fs::rename(&tmp_path, &out_path)?;
        extracted += 1;
    }
    Ok(extracted)
}

// ============================================================================
// Collection Discovery, Verification & Selective Download/Repair
// ============================================================================

pub fn load_collection_registry(engine_root: &Path) -> Result<VaultCollectionRegistry> {
    let reg_path = engine_root.join(COLLECTIONS_REL_DIR).join("collections.json");
    let raw = fs::read_to_string(&reg_path)
        .with_context(|| format!("Reading DragonVault registry {}", reg_path.display()))?;
    serde_json::from_str::<VaultCollectionRegistry>(&raw)
        .with_context(|| format!("Parsing DragonVault registry {}", reg_path.display()))
}

pub fn load_collection_manifest(
    engine_root: &Path,
    slug: &str,
) -> Result<VaultCollectionManifest> {
    let reg = load_collection_registry(engine_root)?;
    let summary = reg
        .collections
        .iter()
        .find(|c| c.slug.eq_ignore_ascii_case(slug))
        .with_context(|| format!("Unknown DragonVault collection '{slug}'"))?;
    let safe_manifest = validate_safe_relative_path(&summary.manifest_path)?;
    let full = engine_root.join(COLLECTIONS_REL_DIR).join(safe_manifest);
    let raw = fs::read_to_string(&full)
        .with_context(|| format!("Reading collection manifest {}", full.display()))?;
    serde_json::from_str::<VaultCollectionManifest>(&raw)
        .with_context(|| format!("Parsing collection manifest {}", full.display()))
}

pub fn discover_collections(
    engine_root: &Path,
) -> Result<Vec<(VaultCollectionSummary, CollectionVerifyReport)>> {
    let reg_path = engine_root.join(COLLECTIONS_REL_DIR).join("collections.json");
    if !reg_path.is_file() {
        return Ok(Vec::new());
    }
    let reg = load_collection_registry(engine_root)?;
    let mut out = Vec::with_capacity(reg.collections.len());
    for summary in reg.collections {
        let rep = verify_collection(engine_root, &summary.slug, false)?;
        out.push((summary, rep));
    }
    Ok(out)
}

/// Verifies collection `.mat.json` files and PNG textures.
/// When `verify_sha256` is `true`, validates exact cryptographic SHA-256 of every file.
pub fn verify_collection(
    engine_root: &Path,
    slug: &str,
    verify_sha256: bool,
) -> Result<CollectionVerifyReport> {
    let manifest = load_collection_manifest(engine_root, slug)?;
    let coll_dir = engine_root.join(&manifest.collection_root);

    let mut valid_materials = 0usize;
    let mut total_textures = 0usize;
    let mut valid_textures = 0usize;
    let mut missing_files = Vec::new();
    let mut corrupt_files = Vec::new();
    let mut needed_archives = BTreeSet::new();

    for mat in &manifest.materials {
        let mat_rel = validate_safe_relative_path(&mat.material_json_path)?;
        let mat_disk = coll_dir.join(&mat_rel);
        if !mat_disk.is_file() {
            missing_files.push(mat_rel);
        } else if verify_sha256 {
            let actual = sha256_file(&mat_disk)?;
            if actual != mat.material_json_sha256 {
                corrupt_files.push(mat_rel);
            } else {
                valid_materials += 1;
            }
        } else {
            valid_materials += 1;
        }

        for map_ref in mat.maps.values().flatten() {
            total_textures += 1;
            let tex_rel = validate_safe_relative_path(&map_ref.relative_path)?;
            let tex_disk = coll_dir.join(&tex_rel);
            if !tex_disk.is_file() {
                missing_files.push(tex_rel);
                needed_archives.insert(mat.archive_name.clone());
            } else if verify_sha256 {
                let actual = sha256_file(&tex_disk)?;
                if actual != map_ref.sha256 {
                    corrupt_files.push(tex_rel);
                    needed_archives.insert(mat.archive_name.clone());
                } else {
                    valid_textures += 1;
                }
            } else if fs::metadata(&tex_disk).is_ok_and(|m| m.len() == map_ref.size_bytes) {
                valid_textures += 1;
            } else {
                corrupt_files.push(tex_rel);
                needed_archives.insert(mat.archive_name.clone());
            }
        }
    }

    let complete = missing_files.is_empty() && corrupt_files.is_empty();
    Ok(CollectionVerifyReport {
        slug: manifest.slug,
        name: manifest.name,
        version: manifest.version,
        collection_dir: coll_dir,
        total_materials: manifest.material_count,
        valid_materials,
        total_textures,
        valid_textures,
        missing_files,
        corrupt_files,
        needed_archives: needed_archives.into_iter().collect(),
        archives_downloaded: 0,
        archives_reused_from_cache: 0,
        files_extracted: 0,
        complete_and_verified: complete,
    })
}

fn download_archive_resumable(url: &str, dest_zip: &Path) -> Result<()> {
    if let Some(parent) = dest_zip.parent() {
        fs::create_dir_all(parent)?;
    }
    let part = dest_zip.with_extension("zip.part");
    let status = Command::new("curl")
        .args([
            "-fSL",
            "-C",
            "-",
            "--retry",
            "3",
            "--retry-delay",
            "2",
            "--connect-timeout",
            "20",
            "-o",
        ])
        .arg(&part)
        .arg(url)
        .status()
        .context("Failed to execute curl for DragonVault archive download")?;
    if !status.success() {
        bail!("Download failed (exit={status}) for {url}");
    }
    if dest_zip.exists() {
        let _ = fs::remove_file(dest_zip);
    }
    fs::rename(&part, dest_zip)?;
    Ok(())
}

/// Installs or updates/repairs a collection into `engine_root`.
/// Only downloads archives containing missing or SHA-256-mismatched textures (supports offline archive dirs & download cache).
pub fn install_or_update_collection(
    engine_root: &Path,
    slug: &str,
    cache_dir: &Path,
    offline_archive_dir: Option<&Path>,
    force: bool,
) -> Result<CollectionVerifyReport> {
    let manifest = load_collection_manifest(engine_root, slug)?;
    let initial = verify_collection(engine_root, slug, true)?;
    if initial.complete_and_verified && !force {
        return Ok(initial);
    }

    let coll_dir = engine_root.join(&manifest.collection_root);
    let wanted_archives: BTreeSet<String> = if force {
        manifest.archives.iter().map(|a| a.name.clone()).collect()
    } else {
        initial.needed_archives.iter().cloned().collect()
    };
    let mut bad_rel_paths: BTreeSet<String> = initial
        .missing_files
        .iter()
        .chain(initial.corrupt_files.iter())
        .cloned()
        .collect();

    let mut archives_downloaded = 0usize;
    let mut archives_reused = 0usize;
    let mut files_extracted = 0usize;

    let archive_cache_dir = cache_dir.join(&manifest.slug).join(&manifest.version);
    fs::create_dir_all(&archive_cache_dir)?;

    for arc in &manifest.archives {
        if !wanted_archives.contains(&arc.name) {
            continue;
        }
        let cached_zip = archive_cache_dir.join(&arc.name);
        let mut have_valid_zip = false;
        if cached_zip.is_file() {
            if sha256_file(&cached_zip)? == arc.sha256 {
                have_valid_zip = true;
                archives_reused += 1;
            } else {
                let _ = fs::remove_file(&cached_zip);
            }
        }
        if !have_valid_zip {
            if let Some(off_dir) = offline_archive_dir {
                let src = off_dir.join(&arc.name);
                if src.is_file() {
                    fs::copy(&src, &cached_zip).with_context(|| {
                        format!("Copying offline archive {}", src.display())
                    })?;
                    archives_reused += 1;
                } else {
                    download_archive_resumable(&arc.url, &cached_zip)?;
                    archives_downloaded += 1;
                }
            } else {
                download_archive_resumable(&arc.url, &cached_zip)?;
                archives_downloaded += 1;
            }
            let got_sha = sha256_file(&cached_zip)?;
            if got_sha != arc.sha256 {
                let _ = fs::remove_file(&cached_zip);
                bail!(
                    "Archive SHA-256 mismatch for {}: expected {}, got {}",
                    arc.name,
                    arc.sha256,
                    got_sha
                );
            }
        }
        let filter = if force || bad_rel_paths.is_empty() {
            None
        } else {
            Some(&bad_rel_paths)
        };
        let n = extract_zip_safely(&cached_zip, &coll_dir, filter)?;
        files_extracted += n;
    }
    bad_rel_paths.clear();

    let mut final_report = verify_collection(engine_root, slug, true)?;
    final_report.archives_downloaded = archives_downloaded;
    final_report.archives_reused_from_cache = archives_reused;
    final_report.files_extracted = files_extracted;

    if final_report.complete_and_verified {
        let now_s = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let state = InstalledCollectionState {
            slug: manifest.slug,
            version: manifest.version,
            verified_materials: final_report.valid_materials,
            verified_textures: final_report.valid_textures,
            installed_at_unix_s: now_s,
        };
        let _ = fs::write(
            coll_dir.join(".installed_state.json"),
            serde_json::to_string_pretty(&state).unwrap_or_default(),
        );
    }

    Ok(final_report)
}

/// Resolves a collection material by its `dragonvault.material.*` ID OR `legacy_id`.
pub fn load_collection_material(
    engine_root: &Path,
    id_or_legacy: &str,
) -> Result<Option<(VaultCollectionManifest, VaultCollectionMaterialEntry, Material)>> {
    let reg_path = engine_root.join(COLLECTIONS_REL_DIR).join("collections.json");
    if !reg_path.is_file() {
        return Ok(None);
    }
    let reg = load_collection_registry(engine_root)?;
    for summary in reg.collections {
        let Ok(manifest) = load_collection_manifest(engine_root, &summary.slug) else {
            continue;
        };
        if let Some(entry_cloned) = manifest
            .materials
            .iter()
            .find(|m| {
                m.content_id.eq_ignore_ascii_case(id_or_legacy)
                    || m.legacy_id.eq_ignore_ascii_case(id_or_legacy)
            })
            .cloned()
        {
            let mat_disk = engine_root
                .join(&manifest.collection_root)
                .join(&entry_cloned.material_json_path);
            if mat_disk.is_file() {
                let raw = fs::read_to_string(&mat_disk)?;
                let mut mat = serde_json::from_str::<Material>(&raw)?;
                let coll_dir = engine_root.join(&manifest.collection_root);
                let resolve_slot = |slot: &mut Option<String>, map_key: &str| {
                    if let Some(mref) = entry_cloned.maps.get(map_key).and_then(|o| o.as_ref()) {
                        let p = coll_dir.join(&mref.relative_path);
                        if p.is_file() {
                            *slot = Some(p.to_string_lossy().replace('\\', "/"));
                        }
                    }
                };
                resolve_slot(&mut mat.albedo_texture, "basecolor");
                resolve_slot(&mut mat.normal_texture, "normal");
                resolve_slot(&mut mat.metallic_roughness_texture, "orm");
                return Ok(Some((manifest, entry_cloned, mat)));
            }
        }
    }
    Ok(None)
}

/// Indexes all official DragonVault material collections into `DragonVaultIndex` cleanly (zero PNG loads!).
pub fn index_collections_into_vault(
    index: &mut DragonVaultIndex,
    engine_root: &Path,
) -> Result<usize> {
    let reg_path = engine_root.join(COLLECTIONS_REL_DIR).join("collections.json");
    if !reg_path.is_file() {
        return Ok(0);
    }
    let reg = load_collection_registry(engine_root)?;
    let mut added = 0usize;
    for summary in reg.collections {
        let Ok(manifest) = load_collection_manifest(engine_root, &summary.slug) else {
            continue;
        };
        let coll_dir = engine_root.join(&manifest.collection_root);
        let ver = parse_semver_str(&manifest.version);
        let min_eng = parse_semver_str(&manifest.engine_min_version);
        for entry in &manifest.materials {
            let payload_abs = coll_dir.join(&entry.material_json_path);
            let mut ext_refs = Vec::with_capacity(4);
            let mut total_bytes = fs::metadata(&payload_abs).map(|m| m.len()).unwrap_or(0);
            for mref in entry.maps.values().flatten() {
                ext_refs.push(mref.engine_relative_path.clone());
                total_bytes += mref.size_bytes;
            }
            let meta = ContentMetadata {
                id: entry.content_id.clone(),
                content_type: "material".to_string(),
                schema_version: 1,
                version: ver.clone(),
                revision: 1,
                cooked_format_version: 1,
                title: entry.display_name.clone(),
                short_description: format!(
                    "{} · Scale {:.1}m · Rough {:.2}",
                    entry.category, entry.physical_scale_m, entry.roughness
                ),
                description: entry.description.clone(),
                category: "Materials".to_string(),
                subcategory: format!("{} / {}", manifest.name, entry.category),
                tags: entry.tags.clone(),
                author: "RedDragonEngine Official".to_string(),
                publisher: "DragonVault Official".to_string(),
                license: entry.license.clone(),
                attributions: vec![entry.artistic_origin_note.clone()],
                provenance: entry.provenance.clone(),
                created_at: String::new(),
                updated_at: String::new(),
                min_engine_version: min_eng.clone(),
                max_engine_version: None,
                required_capabilities: vec!["render.pbr".to_string()],
                dependencies: Vec::new(),
                content_hash: entry.material_json_sha256.clone(),
                size_bytes: total_bytes,
                thumbnail: None,
                preview: None,
                documentation: None,
                changelog: None,
                external_refs: ext_refs,
                install_location: Some(coll_dir.clone()),
                source_provider: "official".to_string(),
                payload_path: Some(payload_abs),
                base_asset_id: None,
            };
            if index.upsert(meta).is_ok() {
                added += 1;
            }
        }
    }
    Ok(added)
}

fn parse_semver_str(s: &str) -> SemVer {
    let mut parts = s.trim().split('.').filter_map(|p| p.parse::<u32>().ok());
    SemVer::new(
        parts.next().unwrap_or(1),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn sha256_matches_nist_test_vectors() {
        assert_eq!(
            sha256_bytes(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_bytes(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn zip_extractor_handles_store_and_rejects_traversal() {
        let tmp = std::env::temp_dir().join(format!("rde_dv_zip_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        // Build a minimal valid Store ZIP with 1 safe file
        let zip_path = tmp.join("test.zip");
        let name = b"Facades/test.txt";
        let data = b"hello dragonvault";
        let crc = 0u32;
        let mut buf = Vec::new();
        // Local file header
        buf.extend_from_slice(&[0x50, 0x4b, 0x03, 0x04]);
        buf.extend_from_slice(&20u16.to_le_bytes());
        buf.extend_from_slice(&0u16.to_le_bytes());
        buf.extend_from_slice(&0u16.to_le_bytes()); // store
        buf.extend_from_slice(&0u16.to_le_bytes());
        buf.extend_from_slice(&0u16.to_le_bytes());
        buf.extend_from_slice(&crc.to_le_bytes());
        buf.extend_from_slice(&(data.len() as u32).to_le_bytes());
        buf.extend_from_slice(&(data.len() as u32).to_le_bytes());
        buf.extend_from_slice(&(name.len() as u16).to_le_bytes());
        buf.extend_from_slice(&0u16.to_le_bytes());
        buf.extend_from_slice(name);
        buf.extend_from_slice(data);
        let cd_off = buf.len() as u32;
        // Central directory header (46 bytes before filename)
        buf.extend_from_slice(&[0x50, 0x4b, 0x01, 0x02]);
        buf.extend_from_slice(&20u16.to_le_bytes()); // version made by
        buf.extend_from_slice(&20u16.to_le_bytes()); // version needed
        buf.extend_from_slice(&0u16.to_le_bytes());  // flags
        buf.extend_from_slice(&0u16.to_le_bytes());  // method (store)
        buf.extend_from_slice(&0u16.to_le_bytes());  // mod time
        buf.extend_from_slice(&0u16.to_le_bytes());  // mod date
        buf.extend_from_slice(&crc.to_le_bytes());
        buf.extend_from_slice(&(data.len() as u32).to_le_bytes());
        buf.extend_from_slice(&(data.len() as u32).to_le_bytes());
        buf.extend_from_slice(&(name.len() as u16).to_le_bytes());
        buf.extend_from_slice(&0u16.to_le_bytes());  // extra len
        buf.extend_from_slice(&0u16.to_le_bytes());  // comment len
        buf.extend_from_slice(&0u16.to_le_bytes());  // disk start
        buf.extend_from_slice(&0u16.to_le_bytes());  // internal attrs
        buf.extend_from_slice(&0u32.to_le_bytes());  // external attrs
        buf.extend_from_slice(&0u32.to_le_bytes());  // local header offset
        buf.extend_from_slice(name);
        let cd_size = (buf.len() as u32) - cd_off;
        // EOCD
        buf.extend_from_slice(&[0x50, 0x4b, 0x05, 0x06]);
        buf.extend_from_slice(&0u16.to_le_bytes());
        buf.extend_from_slice(&0u16.to_le_bytes());
        buf.extend_from_slice(&1u16.to_le_bytes());
        buf.extend_from_slice(&1u16.to_le_bytes());
        buf.extend_from_slice(&cd_size.to_le_bytes());
        buf.extend_from_slice(&cd_off.to_le_bytes());
        buf.extend_from_slice(&0u16.to_le_bytes());

        File::create(&zip_path).unwrap().write_all(&buf).unwrap();
        let out_dir = tmp.join("out");
        let n = extract_zip_safely(&zip_path, &out_dir, None).unwrap();
        assert_eq!(n, 1);
        assert_eq!(fs::read(out_dir.join("Facades/test.txt")).unwrap(), data);
        assert!(validate_safe_relative_path("../escape.png").is_err());
        let _ = fs::remove_dir_all(&tmp);
    }
}
