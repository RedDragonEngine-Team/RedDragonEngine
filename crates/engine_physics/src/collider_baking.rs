//! Automatic Geometry-Aware Collider Strategy, Seamless Mesh Audit, Collision LOD & `.ecol` DDC Baking (`engine_physics::collider_baking`).

use crate::precision::{PrecisionProfile, PrecisionTier};
use anyhow::{bail, Result};
use engine_core::mesh::MeshData;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const ECOL_MAGIC: [u8; 4] = *b"ECOL";
pub const ECOL_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AutoColliderStrategy {
    PrimitiveBox,
    ConvexHull,
    VhacdCompound,
    ExactTriMesh,
}

/// Automatically selects the most appropriate collider strategy based on `PrecisionTier`,
/// mobility (`is_dynamic`), and triangle budget (never assigns raw high-poly TriMesh to dynamic bodies!).
pub fn select_collider_strategy(
    mesh: &MeshData,
    is_dynamic: bool,
    tier: PrecisionTier,
) -> AutoColliderStrategy {
    let tris = mesh.triangle_count();
    if is_dynamic {
        if tris <= 24 {
            AutoColliderStrategy::PrimitiveBox
        } else if tier == PrecisionTier::Standard || tris <= 256 {
            AutoColliderStrategy::ConvexHull
        } else {
            AutoColliderStrategy::VhacdCompound
        }
    } else if tris <= 12 && tier == PrecisionTier::Standard {
        AutoColliderStrategy::PrimitiveBox
    } else {
        AutoColliderStrategy::ExactTriMesh
    }
}

/// Offline Seamless Triangle Mesh Collision Audit (catches degenerate triangles, NaN/Inf, slivers).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CollisionMeshAudit {
    pub vertex_count: usize,
    pub triangle_count: usize,
    pub nan_vertices: usize,
    pub degenerate_triangles: usize,
    pub out_of_bounds_indices: usize,
}

impl CollisionMeshAudit {
    pub fn is_clean(&self) -> bool {
        self.nan_vertices == 0 && self.degenerate_triangles == 0 && self.out_of_bounds_indices == 0
    }
}

pub fn audit_collision_mesh(mesh: &MeshData, profile: &PrecisionProfile) -> CollisionMeshAudit {
    let mut rep = CollisionMeshAudit {
        vertex_count: mesh.vertices.len(),
        triangle_count: mesh.indices.len() / 3,
        ..Default::default()
    };
    for v in &mesh.vertices {
        if !v.position.iter().all(|c| c.is_finite()) {
            rep.nan_vertices += 1;
        }
    }
    let min_area2 = (profile.geometry_epsilon_m * profile.geometry_epsilon_m).max(1e-12);
    for tri in mesh.indices.as_chunks::<3>().0 {
        let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if i0 >= mesh.vertices.len() || i1 >= mesh.vertices.len() || i2 >= mesh.vertices.len() {
            rep.out_of_bounds_indices += 1;
            continue;
        }
        let a = Vec3::from_array(mesh.vertices[i0].position);
        let b = Vec3::from_array(mesh.vertices[i1].position);
        let c = Vec3::from_array(mesh.vertices[i2].position);
        if (b - a).cross(c - a).length_squared() < min_area2 {
            rep.degenerate_triangles += 1;
        }
    }
    rep
}

/// Collision LOD Policy with ±15% distance hysteresis and active-contact lock (never swaps collider mid-contact!).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CollisionLodLevel {
    Detailed = 0,
    Simplified = 1,
    Primitive = 2,
    QueryOnly = 3,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct CollisionLodPolicy {
    pub simplified_dist_m: f32,
    pub primitive_dist_m: f32,
    pub query_only_dist_m: f32,
}

impl Default for CollisionLodPolicy {
    fn default() -> Self {
        Self {
            simplified_dist_m: 35.0,
            primitive_dist_m: 90.0,
            query_only_dist_m: 200.0,
        }
    }
}

impl CollisionLodPolicy {
    pub fn select(
        &self,
        dist_m: f32,
        current: CollisionLodLevel,
        in_active_contact: bool,
    ) -> CollisionLodLevel {
        if in_active_contact {
            return current;
        }
        let thresholds = [
            0.0,
            self.simplified_dist_m,
            self.primitive_dist_m,
            self.query_only_dist_m,
        ];
        let mut idx = current as usize;
        while idx < 3 && dist_m > thresholds[idx + 1] * 1.15 {
            idx += 1;
        }
        while idx > 0 && dist_m < thresholds[idx] * 0.85 {
            idx -= 1;
        }
        match idx {
            0 => CollisionLodLevel::Detailed,
            1 => CollisionLodLevel::Simplified,
            2 => CollisionLodLevel::Primitive,
            _ => CollisionLodLevel::QueryOnly,
        }
    }
}

/// Pre-baked lossless binary collider payload stored in DDC (`.ecol`: LZ4 + `blake3` integrity hash).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BakedColliderAsset {
    pub strategy: AutoColliderStrategy,
    pub precision_tier: PrecisionTier,
    pub positions: Vec<[f32; 3]>,
    pub indices: Vec<[u32; 3]>,
    pub aabb_min: [f32; 3],
    pub aabb_max: [f32; 3],
}

impl BakedColliderAsset {
    /// Losslessly extracts & filters degenerate triangles from `MeshData` according to `profile`.
    pub fn bake_from_mesh(mesh: &MeshData, is_dynamic: bool, profile: &PrecisionProfile) -> Self {
        let strategy = select_collider_strategy(mesh, is_dynamic, profile.tier);
        let positions: Vec<[f32; 3]> = mesh.vertices.iter().map(|v| v.position).collect();
        let min_area2 = (profile.geometry_epsilon_m * profile.geometry_epsilon_m).max(1e-12);
        let mut indices = Vec::with_capacity(mesh.indices.len() / 3);
        for tri in mesh.indices.as_chunks::<3>().0 {
            let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
            if i0 < positions.len() && i1 < positions.len() && i2 < positions.len() {
                let a = Vec3::from_array(positions[i0]);
                let b = Vec3::from_array(positions[i1]);
                let c = Vec3::from_array(positions[i2]);
                if (b - a).cross(c - a).length_squared() >= min_area2 {
                    indices.push([tri[0], tri[1], tri[2]]);
                }
            }
        }
        let aabb = mesh.aabb();
        Self {
            strategy,
            precision_tier: profile.tier,
            positions,
            indices,
            aabb_min: aabb.min.to_array(),
            aabb_max: aabb.max.to_array(),
        }
    }

    pub fn to_ecol_bytes(&self) -> Result<Vec<u8>> {
        let raw = serde_json::to_vec(self)?;
        let comp = lz4_flex::compress_prepend_size(&raw);
        let hash = blake3::hash(&comp);
        let mut out = Vec::with_capacity(40 + comp.len());
        out.extend_from_slice(&ECOL_MAGIC);
        out.extend_from_slice(&ECOL_VERSION.to_le_bytes());
        out.extend_from_slice(hash.as_bytes());
        out.extend_from_slice(&comp);
        Ok(out)
    }

    pub fn from_ecol_bytes(bytes: &[u8]) -> Result<Self> {
        if bytes.len() < 40 || bytes[0..4] != ECOL_MAGIC {
            bail!("Invalid .ecol magic");
        }
        let ver = u32::from_le_bytes(bytes[4..8].try_into()?);
        if ver != ECOL_VERSION {
            bail!("Unsupported .ecol version {}", ver);
        }
        let comp = &bytes[40..];
        let hash = blake3::hash(comp);
        if hash.as_bytes() != &bytes[8..40] {
            bail!(".ecol blake3 integrity check failed");
        }
        let raw = lz4_flex::decompress_size_prepended(comp)?;
        Ok(serde_json::from_slice(&raw)?)
    }

    pub fn save_to_file(&self, path: &Path) -> Result<()> {
        if let Some(p) = path.parent() {
            if !p.as_os_str().is_empty() {
                std::fs::create_dir_all(p)?;
            }
        }
        std::fs::write(path, self.to_ecol_bytes()?)?;
        Ok(())
    }

    pub fn load_from_file(path: &Path) -> Result<Self> {
        Self::from_ecol_bytes(&std::fs::read(path)?)
    }
}
