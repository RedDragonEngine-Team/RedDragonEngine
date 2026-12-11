//! VFX Asset Interoperability, External DCC Importers (Blender, Houdini, EmberGen),
//! `.fga` 3D Vector Fields, OpenVDB/NanoVDB Sparse Grids, Flipbook Baking, Provenance Registry
//! & Versioned Simulation Cache (`engine_render::niagara::interop`, §5, §17, §23).

use crate::niagara::soa_sim::{
    blackbody_temperature_rgb, curl_noise_3d, fbm_3d, CompactGpuParticle, SoaParticleBuffer,
    VectorField3D, VfxForceField,
};
use anyhow::{bail, Context, Result};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// Supported external VFX resource formats (§17).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExternalVfxFormat {
    PngFlipbook,
    ExrHdrImage,
    Ktx2Compressed,
    DdsCompressed,
    GltfMeshParticle,
    FbxMeshParticle,
    OpenVdbVolume,
    NanoVdbVolume,
    AlembicCache,
    FgaVectorField,
    FlowMap2D,
    ImageSequence,
    NativeVfxJson,
}

impl ExternalVfxFormat {
    pub fn classify(path: &Path) -> Option<Self> {
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        match ext.as_str() {
            "png" | "webp" | "tga" => Some(Self::PngFlipbook),
            "exr" | "hdr" => Some(Self::ExrHdrImage),
            "ktx2" => Some(Self::Ktx2Compressed),
            "dds" => Some(Self::DdsCompressed),
            "glb" | "gltf" => Some(Self::GltfMeshParticle),
            "fbx" => Some(Self::FbxMeshParticle),
            "vdb" => Some(Self::OpenVdbVolume),
            "nvdb" => Some(Self::NanoVdbVolume),
            "abc" => Some(Self::AlembicCache),
            "fga" | "vf" => Some(Self::FgaVectorField),
            "flow" => Some(Self::FlowMap2D),
            "vfx" | "json" => Some(Self::NativeVfxJson),
            _ => None,
        }
    }
}

/// Mandatory Provenance & License record tracked for every imported VFX resource (§17).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VfxAssetProvenance {
    pub asset_id: String,
    pub source_tool: String, // "Blender 5.3", "Houdini", "EmberGen", "Procedural Engine"
    pub source_path: String,
    pub format: ExternalVfxFormat,
    pub license: String, // "CC0-1.0", "MIT", "Proprietary Project Asset"
    pub author: String,
    pub content_hash_fnv64: u64,
}

/// Versioned, dependency-tracked standalone VFX Asset Envelope (§23).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VfxVersionedEnvelope<T> {
    pub schema_version: u32,
    pub asset_kind: String,
    pub asset_id: String,
    pub dependencies: Vec<String>,
    pub provenance: Option<VfxAssetProvenance>,
    pub payload: T,
}

impl<T: Serialize> VfxVersionedEnvelope<T> {
    pub const CURRENT_SCHEMA: u32 = 2;

    pub fn wrap(asset_kind: impl Into<String>, asset_id: impl Into<String>, payload: T) -> Self {
        Self {
            schema_version: Self::CURRENT_SCHEMA,
            asset_kind: asset_kind.into(),
            asset_id: asset_id.into(),
            dependencies: Vec::new(),
            provenance: None,
            payload,
        }
    }

    pub fn to_pretty_json(&self) -> Result<String> {
        Ok(serde_json::to_string_pretty(self)?)
    }
}

/// Loads the editor's saved Niagara systems from a project or packaged Content directory.
pub fn load_project_systems(
    controller: &mut super::VfxController,
    content_dir: &std::path::Path,
    logger: &engine_core::logging::Logger,
) {
    let directory = content_dir.join("Particles");
    let entries = match std::fs::read_dir(&directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return,
        Err(error) => {
            logger.warn("DragonFX", format!("{}: {error}", directory.display()));
            return;
        }
    };
    let mut paths = Vec::new();
    for entry in entries {
        match entry {
            Ok(entry) if entry.file_name().to_string_lossy().ends_with(".vfx.json") => {
                paths.push(entry.path());
            }
            Ok(_) => {}
            Err(error) => logger.warn("DragonFX", format!("{}: {error}", directory.display())),
        }
    }
    paths.sort();
    for path in paths {
        let result = (|| -> Result<_> {
            let file = std::fs::File::open(&path)?;
            let asset: VfxVersionedEnvelope<super::NiagaraSystemAsset> =
                serde_json::from_reader(std::io::BufReader::new(file))?;
            anyhow::ensure!(
                asset.asset_kind == "NiagaraSystemAsset",
                "unexpected asset kind {}",
                asset.asset_kind
            );
            anyhow::ensure!(
                (1..=VfxVersionedEnvelope::<super::NiagaraSystemAsset>::CURRENT_SCHEMA)
                    .contains(&asset.schema_version),
                "unsupported schema {}",
                asset.schema_version
            );
            anyhow::ensure!(
                !asset.payload.name.trim().is_empty(),
                "missing Niagara system name"
            );
            controller.register_project_system(asset.asset_id, asset.payload, &path)
        })();
        if let Err(error) = result {
            logger.warn("DragonFX", format!("{}: {error:#}", path.display()));
        }
    }
}

// ============================================================================
// 1. UNREAL / HOUDINI / EMBERGEN `.fga` 3D VECTOR FIELD IMPORTER & EXPORTER (§17)
// ============================================================================

/// Parses standard ASCII `.fga` (Fluid Grid ASCII) 3D Vector Field files exported by Houdini,
/// EmberGen, or Blender (`nx, ny, nz`, `min_x, min_y, min_z`, `max_x, max_y, max_z`, `vx, vy, vz...`).
pub fn parse_fga_vector_field(text: &str) -> Result<VectorField3D> {
    let nums: Vec<f32> = text
        .split(|c: char| c == ',' || c.is_whitespace())
        .filter(|tok| !tok.is_empty() && !tok.starts_with('#'))
        .map(|tok| tok.parse::<f32>())
        .collect::<std::result::Result<Vec<_>, _>>()
        .context("Invalid float token in .fga vector field")?;

    if nums.len() < 9 {
        bail!(".fga header requires at least 9 numbers (dims + bounds)");
    }
    let nx = (nums[0].round() as usize).clamp(1, 128);
    let ny = (nums[1].round() as usize).clamp(1, 128);
    let nz = (nums[2].round() as usize).clamp(1, 128);
    let bounds_min = Vec3::new(nums[3], nums[4], nums[5]);
    let bounds_max = Vec3::new(nums[6], nums[7], nums[8]);
    let expected = nx * ny * nz;
    let body = &nums[9..];
    if body.len() < expected * 3 {
        bail!(
            ".fga body too short: expected {} vector components, got {}",
            expected * 3,
            body.len()
        );
    }
    let mut vectors = Vec::with_capacity(expected);
    for chunk in body.chunks_exact(3).take(expected) {
        vectors.push([
            if chunk[0].is_finite() { chunk[0] } else { 0.0 },
            if chunk[1].is_finite() { chunk[1] } else { 0.0 },
            if chunk[2].is_finite() { chunk[2] } else { 0.0 },
        ]);
    }
    Ok(VectorField3D {
        dims: [nx, ny, nz],
        bounds_min,
        bounds_max,
        vectors,
    })
}

pub fn export_fga_vector_field(vf: &VectorField3D) -> String {
    let mut out = format!(
        "{}, {}, {},\n{:.4}, {:.4}, {:.4},\n{:.4}, {:.4}, {:.4},\n",
        vf.dims[0],
        vf.dims[1],
        vf.dims[2],
        vf.bounds_min.x,
        vf.bounds_min.y,
        vf.bounds_min.z,
        vf.bounds_max.x,
        vf.bounds_max.y,
        vf.bounds_max.z
    );
    for v in &vf.vectors {
        out.push_str(&format!("{:.4}, {:.4}, {:.4},\n", v[0], v[1], v[2]));
    }
    out
}

// ============================================================================
// 2. SPARSE VOLUMETRIC GRID & VDB / NANOVDB HEADER BRIDGE (§7, §10, §17)
// ============================================================================

/// Lightweight Sparse Volumetric Voxel Brick (`8x8x8`) storing density + temperature (Kelvin)
/// for localized fire/smoke plumes and OpenVDB/NanoVDB baked volume playback (§7, §10).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SparseVolumeGrid {
    pub voxel_size_m: f32,
    pub active_voxels: BTreeMap<[i32; 3], (f32, f32)>, // [ix, iy, iz] -> (density 0..1, temp_kelvin)
}

impl Default for SparseVolumeGrid {
    fn default() -> Self {
        Self {
            voxel_size_m: 0.15,
            active_voxels: BTreeMap::new(),
        }
    }
}

impl SparseVolumeGrid {
    /// Generates a procedural rising turbulent fire/smoke sparse volume plume without dense 3D RAM waste!
    pub fn bake_procedural_fire_plume(
        height_m: f32,
        radius_m: f32,
        voxel_size_m: f32,
        time_s: f32,
        seed: u32,
    ) -> Self {
        let vs = voxel_size_m.max(0.05);
        let mut active_voxels = BTreeMap::new();
        let nx = (radius_m / vs).ceil() as i32;
        let ny = (height_m / vs).ceil() as i32;

        for iy in 0..=ny {
            let y = iy as f32 * vs;
            let h_frac = (y / height_m.max(0.1)).clamp(0.0, 1.0);
            let cone_r = radius_m * (1.0 - 0.55 * h_frac);
            for iz in -nx..=nx {
                for ix in -nx..=nx {
                    let x = ix as f32 * vs;
                    let z = iz as f32 * vs;
                    let radial = (x * x + z * z).sqrt();
                    if radial > cone_r * 1.25 {
                        continue;
                    }
                    let curl = curl_noise_3d(Vec3::new(x, y - time_s * 1.8, z) * 1.8, seed);
                    let turb = fbm_3d(
                        Vec3::new(x, y - time_s * 2.2, z) * 2.4 + curl * 0.25,
                        seed,
                        3,
                        2.0,
                        0.5,
                    );
                    let density = ((1.0 - radial / cone_r.max(0.05)) * (1.0 - h_frac * 0.65)
                        + turb * 0.35)
                        .clamp(0.0, 1.0);
                    if density > 0.08 {
                        let temp_k = 3400.0 * (1.0 - h_frac).powf(1.3) + 550.0;
                        active_voxels.insert([ix, iy, iz], (density, temp_k));
                    }
                }
            }
        }
        Self {
            voxel_size_m: vs,
            active_voxels,
        }
    }

    /// Inspects an OpenVDB (`.vdb`) or NanoVDB (`.nvdb`) binary header magic & converts/validates it.
    pub fn inspect_vdb_magic(bytes: &[u8]) -> Result<&'static str> {
        if bytes.len() < 8 {
            bail!("VDB buffer shorter than 8-byte magic header");
        }
        // OpenVDB magic: 0x20 0x42 0x44 0x56 (" BDN"/" B DV" LE: 0x56444220)
        if &bytes[0..4] == b" BDV" {
            return Ok("OpenVDB");
        }
        if bytes.windows(7).take(32).any(|w| w == b"NanoVDB") {
            return Ok("NanoVDB");
        }
        bail!("Unrecognized VDB/NanoVDB magic signature")
    }
}

// ============================================================================
// 3. PROCEDURAL FLIPBOOK ATLAS BAKER & TIMELINE SCRUB SIMULATION CACHE (§5, §7, §23)
// ============================================================================

/// Bakes an `cols x rows` RGBA8 fire/explosion flipbook sprite sheet from the engine's
/// Curl-Noise + Blackbody Thermal radiation model (zero copyrighted external textures §7, §8, §23!).
pub fn bake_procedural_fire_flipbook_rgba8(
    cols: u32,
    rows: u32,
    frame_px: u32,
    seed: u32,
) -> (u32, u32, Vec<u8>) {
    let cols = cols.clamp(1, 16);
    let rows = rows.clamp(1, 16);
    let fp = frame_px.clamp(8, 256);
    let width = cols * fp;
    let height = rows * fp;
    let total_frames = (cols * rows).max(1);
    let mut rgba = vec![0u8; (width * height * 4) as usize];

    for frame in 0..total_frames {
        let fx_tile = frame % cols;
        let fy_tile = frame / cols;
        let phase = frame as f32 / total_frames as f32;

        for py in 0..fp {
            let v = 1.0 - (py as f32 / (fp - 1).max(1) as f32); // 0 bottom -> 1 top
            for px in 0..fp {
                let u = (px as f32 / (fp - 1).max(1) as f32) * 2.0 - 1.0; // -1..1
                let n = fbm_3d(
                    Vec3::new(u * 2.4, v * 3.0 - phase * 4.0, phase * 2.0),
                    seed,
                    3,
                    2.0,
                    0.5,
                );
                let taper = 1.0 - v * 0.68;
                let shape = (1.0 - (u.abs() / taper.max(0.15))).clamp(0.0, 1.0);
                let density = (shape * (1.0 - v * 0.55) + n * 0.32 * shape).clamp(0.0, 1.0);
                if density > 0.03 {
                    let temp_k = 700.0 + density * (1.0 - v * 0.45) * 2800.0;
                    let rgb = blackbody_temperature_rgb(temp_k);
                    let gx = fx_tile * fp + px;
                    let gy = fy_tile * fp + py;
                    let off = ((gy * width + gx) * 4) as usize;
                    rgba[off] = (rgb[0] * 255.0).clamp(0.0, 255.0) as u8;
                    rgba[off + 1] = (rgb[1] * 255.0).clamp(0.0, 255.0) as u8;
                    rgba[off + 2] = (rgb[2] * 255.0).clamp(0.0, 255.0) as u8;
                    rgba[off + 3] = (density.powf(0.8) * 255.0).clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
    (width, height, rgba)
}

/// Deterministic Frame-Indexed Simulation Cache enabling instant forward/backward Timeline Scrubbing
/// in the VFX Editor without re-simulating from `t = 0` on every drag (§5, §23).
#[derive(Debug, Clone, Default)]
pub struct VfxSimulationCache {
    pub step_dt: f32,
    pub frames: Vec<(f32, Vec<CompactGpuParticle>)>,
    pub max_cached_frames: usize,
}

impl VfxSimulationCache {
    pub fn new(step_dt: f32, max_cached_frames: usize) -> Self {
        Self {
            step_dt: step_dt.max(1.0 / 120.0),
            frames: Vec::new(),
            max_cached_frames: max_cached_frames.clamp(8, 600),
        }
    }

    pub fn bake_from_buffer(
        &mut self,
        mut buf: SoaParticleBuffer,
        forces: &[VfxForceField],
        duration_s: f32,
    ) {
        self.frames.clear();
        let steps = ((duration_s / self.step_dt).ceil() as usize).min(self.max_cached_frames);
        let mut t = 0.0f32;
        for _ in 0..=steps {
            let mut packed = Vec::new();
            buf.pack_gpu_particles(&mut packed);
            self.frames.push((t, packed));
            buf.step(self.step_dt, forces);
            t += self.step_dt;
        }
    }

    /// O(1) scrub lookup returning the nearest cached particle snapshot at `target_time_s`.
    pub fn sample_at(&self, target_time_s: f32) -> &[CompactGpuParticle] {
        if self.frames.is_empty() {
            return &[];
        }
        let idx =
            ((target_time_s.max(0.0) / self.step_dt).round() as usize).min(self.frames.len() - 1);
        &self.frames[idx].1
    }
}
