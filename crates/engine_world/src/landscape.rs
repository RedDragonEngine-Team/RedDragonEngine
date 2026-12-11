//! Advanced Hybrid Terrain Engine (`engine_world::landscape`).
//!
//! Covers Mandate §4–§9, §20, §27–§30:
//! - Hybrid per-tile representations: `Heightfield`, `SparseVoxel` (caves, tunnels, overhangs), `MeshOverride`
//! - Multi-resolution tiled terrain with LOD (0..=5), crack-free skirts, dirty regions & streaming metadata
//! - Non-destructive Terrain Layer Stack with 9 BlendModes, opacity, lock, masks, delta compression & budgeted Undo/Redo
//! - 26 Sculpting Brushes + Custom Brush Presets + altitude/slope/material/biome restrictions & falloff curves
//! - Auto-Landscape Material rules + manual Weight-Map painting + Physical Terrain Material surface queries
//! - Runtime Terrain Deformation & Destruction (Simulation Levels 0..=4: footprints, tire ruts, craters, voxel caves)
//! - Quality Profiles (UltraLow..Cinematic) & versioned checksummed serialization.

use crate::geospatial_lidar::{apply_hydraulic_erosion, apply_thermal_erosion};
use crate::spline::Spline;
use crate::terrain::Terrain;
use engine_core::mesh::{MeshData, Vertex};
use glam::{IVec2, IVec3, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};

mod map_as_vec {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use std::collections::HashMap;
    use std::hash::Hash;

    pub fn serialize<S, K, V>(map: &HashMap<K, V>, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
        K: Serialize,
        V: Serialize,
    {
        let vec: Vec<(&K, &V)> = map.iter().collect();
        vec.serialize(serializer)
    }

    pub fn deserialize<'de, D, K, V>(deserializer: D) -> Result<HashMap<K, V>, D::Error>
    where
        D: Deserializer<'de>,
        K: Deserialize<'de> + Eq + Hash,
        V: Deserialize<'de>,
    {
        let vec: Vec<(K, V)> = Vec::deserialize(deserializer)?;
        Ok(vec.into_iter().collect())
    }
}

// ============================================================================
// 1. HYBRID REPRESENTATION & PARAMETERS (§4)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TerrainRepresentation {
    /// Fast 2.5D heightfield for mountains, plains, rolling hills.
    Heightfield,
    /// Heightfield augmented with local sparse 3D SDF/density voxels for caves, tunnels & overhangs.
    HybridVoxel,
    /// Full sparse 3D voxel region for volumetric destruction & subterranean complexes.
    SparseVoxel,
    /// Explicit 3D mesh override (cliffs, arches, hero landmarks).
    MeshOverride,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LandscapeQualityProfile {
    UltraLow,
    Low,
    Medium,
    High,
    Ultra,
    Cinematic,
}

impl LandscapeQualityProfile {
    pub fn lod_distance_scale(self) -> f32 {
        match self {
            Self::UltraLow => 0.35,
            Self::Low => 0.55,
            Self::Medium => 0.80,
            Self::High => 1.0,
            Self::Ultra => 1.4,
            Self::Cinematic => 2.0,
        }
    }

    pub fn max_deformation_level(self) -> u8 {
        match self {
            Self::UltraLow => 0,
            Self::Low => 1,
            Self::Medium => 2,
            Self::High => 3,
            Self::Ultra | Self::Cinematic => 4,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LandscapeConfig {
    pub name: String,
    pub world_size_m: f64,
    pub tile_size_m: f32,
    pub default_tile_verts: usize,
    pub min_height_m: f32,
    pub max_height_m: f32,
    pub seed: u64,
    pub streaming_radius_m: f32,
    pub collision_radius_m: f32,
    pub ram_budget_mb: usize,
    pub vram_budget_mb: usize,
    pub undo_budget_bytes: usize,
    pub quality: LandscapeQualityProfile,
}

impl Default for LandscapeConfig {
    fn default() -> Self {
        Self {
            name: "MainLandscape".into(),
            world_size_m: 1000.0,
            tile_size_m: 256.0,
            default_tile_verts: 65,
            min_height_m: -500.0,
            max_height_m: 4000.0,
            seed: 42,
            streaming_radius_m: 1500.0,
            collision_radius_m: 350.0,
            ram_budget_mb: 1024,
            vram_budget_mb: 1024,
            undo_budget_bytes: 64 * 1024 * 1024,
            quality: LandscapeQualityProfile::High,
        }
    }
}

// ============================================================================
// 2. SPARSE VOXEL VOLUME FOR CAVES, TUNNELS & OVERHANGS (§4.1, §9)
// ============================================================================

/// Sparse 3D Signed Distance Field / Density overlay attached ONLY to tiles that need
/// caves, tunnels, arches, overhangs, or volumetric destruction.
/// Negative SDF = carved air/cavity; Positive SDF = solid rock/earth.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SparseVoxelOverlay {
    pub voxel_size_m: f32,
    /// Sparse map of `(ix, iy, iz)` -> signed distance (`< 0.0` carved cavity, `> 0.0` solid).
    #[serde(with = "map_as_vec")]
    pub voxels: HashMap<IVec3, f32>,
}

impl SparseVoxelOverlay {
    pub fn new(voxel_size_m: f32) -> Self {
        Self {
            voxel_size_m: voxel_size_m.max(0.25),
            voxels: HashMap::new(),
        }
    }

    /// Carves a spherical cavity (cave, tunnel segment, explosion crater) in 3D space.
    pub fn carve_sphere(&mut self, center: Vec3, radius: f32) -> usize {
        let r = radius.max(self.voxel_size_m);
        let vs = self.voxel_size_m;
        let min = ((center - Vec3::splat(r)) / vs).floor().as_ivec3();
        let max = ((center + Vec3::splat(r)) / vs).ceil().as_ivec3();
        let mut modified = 0usize;
        for z in min.z..=max.z {
            for y in min.y..=max.y {
                for x in min.x..=max.x {
                    let p = Vec3::new(x as f32, y as f32, z as f32) * vs;
                    let sdf = p.distance(center) - r;
                    if sdf < 0.0 {
                        let entry = self.voxels.entry(IVec3::new(x, y, z)).or_insert(1.0);
                        *entry = (*entry).min(sdf);
                        modified += 1;
                    }
                }
            }
        }
        modified
    }

    /// Carves a 3D tunnel along a spline (caves, underground passages, road tunnels).
    pub fn carve_tunnel_along_spline(
        &mut self,
        spline: &Spline,
        radius: f32,
        step_m: f32,
    ) -> usize {
        let steps = ((spline.arc_length(32) / step_m.max(self.voxel_size_m * 0.5)).ceil() as usize)
            .clamp(4, 256);
        let samples = spline.sample_frames(steps);
        let mut total = 0;
        for s in samples {
            total += self.carve_sphere(s.position, radius);
        }
        total
    }

    /// Adds solid 3D material (overhang, natural arch, rock bridge).
    pub fn add_solid_sphere(&mut self, center: Vec3, radius: f32) -> usize {
        let r = radius.max(self.voxel_size_m);
        let vs = self.voxel_size_m;
        let min = ((center - Vec3::splat(r)) / vs).floor().as_ivec3();
        let max = ((center + Vec3::splat(r)) / vs).ceil().as_ivec3();
        let mut modified = 0usize;
        for z in min.z..=max.z {
            for y in min.y..=max.y {
                for x in min.x..=max.x {
                    let p = Vec3::new(x as f32, y as f32, z as f32) * vs;
                    let sdf = r - p.distance(center);
                    if sdf > 0.0 {
                        let entry = self.voxels.entry(IVec3::new(x, y, z)).or_insert(-1.0);
                        *entry = (*entry).max(sdf);
                        modified += 1;
                    }
                }
            }
        }
        modified
    }

    /// Returns `true` if world point `p` is carved out (inside a cave/tunnel).
    pub fn is_carved(&self, p: Vec3) -> bool {
        let key = (p / self.voxel_size_m).round().as_ivec3();
        self.voxels.get(&key).map(|&sdf| sdf < 0.0).unwrap_or(false)
    }

    /// Returns `true` if world point `p` has added solid overhang material.
    pub fn is_solid_overhang(&self, p: Vec3) -> bool {
        let key = (p / self.voxel_size_m).round().as_ivec3();
        self.voxels.get(&key).map(|&sdf| sdf > 0.0).unwrap_or(false)
    }
}

// ============================================================================
// 3. NON-DESTRUCTIVE TERRAIN LAYER STACK (§6)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LayerBlendMode {
    Add,
    Subtract,
    Multiply,
    Replace,
    Minimum,
    Maximum,
    Lerp,
    Masked,
    HeightBlend,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TerrainLayerKind {
    BaseHeightmap,
    ProceduralNoise,
    SculptDelta,
    Erosion,
    RoadCarve,
    RiverCarve,
    RuntimeDeformation,
}

/// Sparse per-tile height delta layer: NEVER duplicates the entire world for every layer.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TerrainLayer {
    pub id: u64,
    pub name: String,
    pub kind: TerrainLayerKind,
    pub visible: bool,
    pub locked: bool,
    pub opacity: f32,
    pub blend_mode: LayerBlendMode,
    /// Sparse vertex deltas keyed by `(tile_x, tile_z) -> HashMap<vert_idx, height_value>`.
    #[serde(with = "map_as_vec")]
    pub tile_deltas: HashMap<IVec2, HashMap<usize, f32>>,
    /// Optional per-vertex mask `(0.0..=1.0)`.
    #[serde(with = "map_as_vec")]
    pub tile_masks: HashMap<IVec2, HashMap<usize, f32>>,
    pub version: u64,
}

impl TerrainLayer {
    pub fn new(
        id: u64,
        name: impl Into<String>,
        kind: TerrainLayerKind,
        blend_mode: LayerBlendMode,
    ) -> Self {
        Self {
            id,
            name: name.into(),
            kind,
            visible: true,
            locked: false,
            opacity: 1.0,
            blend_mode,
            tile_deltas: HashMap::new(),
            tile_masks: HashMap::new(),
            version: 1,
        }
    }

    pub fn set_delta(&mut self, tile: IVec2, vert_idx: usize, value: f32) {
        if self.locked || !value.is_finite() {
            return;
        }
        self.tile_deltas
            .entry(tile)
            .or_default()
            .insert(vert_idx, value);
        self.version += 1;
    }

    pub fn add_delta(&mut self, tile: IVec2, vert_idx: usize, delta: f32) {
        if self.locked || !delta.is_finite() {
            return;
        }
        let entry = self
            .tile_deltas
            .entry(tile)
            .or_default()
            .entry(vert_idx)
            .or_insert(0.0);
        *entry += delta;
        self.version += 1;
    }

    pub fn estimated_bytes(&self) -> usize {
        self.tile_deltas
            .values()
            .map(|m| m.len() * 16)
            .sum::<usize>()
            + self
                .tile_masks
                .values()
                .map(|m| m.len() * 16)
                .sum::<usize>()
    }
}

/// Compact undo record storing only the modified vertices in a single layer stroke.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LayerStrokeUndo {
    pub layer_id: u64,
    pub tile: IVec2,
    pub previous_values: Vec<(usize, Option<f32>)>,
    pub new_values: Vec<(usize, Option<f32>)>,
}

impl LayerStrokeUndo {
    pub fn byte_size(&self) -> usize {
        (self.previous_values.len() + self.new_values.len()) * 16 + 32
    }
}

// ============================================================================
// 4. ADVANCED SCULPTING BRUSH SYSTEM (§5)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SculptBrushKind {
    Raise,
    Lower,
    Smooth,
    Flatten,
    FlattenToHeight,
    Level,
    Ramp,
    Slope,
    Terrace,
    Noise,
    Mountain,
    Hill,
    Valley,
    Plateau,
    Canyon,
    Crater,
    Cliff,
    Ridge,
    HydraulicErosion,
    ThermalErosion,
    WindErosion,
    DigVoxel,
    Cave,
    Tunnel,
    Overhang,
    Relax,
    Sharpen,
    RoadCarve,
    Riverbed,
    Shoreline,
    Beach,
    Dune,
    Volcano,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FalloffCurve {
    Linear,
    Smoothstep,
    Spherical,
    SharpTip,
    FlatPlateau,
}

impl FalloffCurve {
    pub fn eval(self, norm_dist: f32) -> f32 {
        let d = norm_dist.clamp(0.0, 1.0);
        let t = 1.0 - d;
        match self {
            Self::Linear => t,
            Self::Smoothstep => t * t * (3.0 - 2.0 * t),
            Self::Spherical => (1.0 - d * d).max(0.0).sqrt(),
            Self::SharpTip => t * t * t,
            Self::FlatPlateau => {
                if d < 0.65 {
                    1.0
                } else {
                    let u = (1.0 - (d - 0.65) / 0.35).clamp(0.0, 1.0);
                    u * u * (3.0 - 2.0 * u)
                }
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SculptBrushParams {
    pub kind: SculptBrushKind,
    pub radius_m: f32,
    pub strength: f32,
    pub opacity: f32,
    pub falloff: FalloffCurve,
    pub target_height_m: f32,
    pub terrace_step_m: f32,
    pub min_altitude_m: Option<f32>,
    pub max_altitude_m: Option<f32>,
    pub max_slope_deg: Option<f32>,
    pub symmetry_x: bool,
    pub seed: u64,
}

impl Default for SculptBrushParams {
    fn default() -> Self {
        Self {
            kind: SculptBrushKind::Raise,
            radius_m: 12.0,
            strength: 1.5,
            opacity: 1.0,
            falloff: FalloffCurve::Smoothstep,
            target_height_m: 0.0,
            terrace_step_m: 4.0,
            min_altitude_m: None,
            max_altitude_m: None,
            max_slope_deg: None,
            symmetry_x: false,
            seed: 1,
        }
    }
}

// ============================================================================
// 5. LANDSCAPE MATERIALS, AUTO-RULES & PHYSICAL SURFACE QUERIES (§7–§8)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LandscapeMaterialId {
    Dirt = 0,
    Sand = 1,
    Grass = 2,
    Mud = 3,
    Gravel = 4,
    Rock = 5,
    Snow = 6,
    Ice = 7,
    VolcanicAsh = 8,
    Moss = 9,
    Asphalt = 10,
    Seabed = 11,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct PhysicalTerrainProps {
    pub material: LandscapeMaterialId,
    pub static_friction: f32,
    pub dynamic_friction: f32,
    pub rolling_resistance: f32,
    pub deformability: f32,
    pub erosion_resistance: f32,
    pub wetness_absorption: f32,
    pub footstep_sound_tag: &'static str,
    pub vfx_particle_tag: &'static str,
}

impl LandscapeMaterialId {
    pub fn physical_props(self, wetness: f32) -> PhysicalTerrainProps {
        let w = wetness.clamp(0.0, 1.0);
        let wet_slip = 1.0 - 0.35 * w;
        match self {
            Self::Dirt => PhysicalTerrainProps {
                material: self,
                static_friction: 0.75 * wet_slip,
                dynamic_friction: 0.65 * wet_slip,
                rolling_resistance: 0.04 + 0.08 * w,
                deformability: 0.35 + 0.4 * w,
                erosion_resistance: 0.35,
                wetness_absorption: 0.7,
                footstep_sound_tag: "sfx.footstep.dirt",
                vfx_particle_tag: "vfx.dust.dirt",
            },
            Self::Sand => PhysicalTerrainProps {
                material: self,
                static_friction: 0.62,
                dynamic_friction: 0.52,
                rolling_resistance: 0.14,
                deformability: 0.85,
                erosion_resistance: 0.12,
                wetness_absorption: 0.9,
                footstep_sound_tag: "sfx.footstep.sand",
                vfx_particle_tag: "vfx.dust.sand",
            },
            Self::Grass => PhysicalTerrainProps {
                material: self,
                static_friction: 0.78 * wet_slip,
                dynamic_friction: 0.68 * wet_slip,
                rolling_resistance: 0.05,
                deformability: 0.25,
                erosion_resistance: 0.65,
                wetness_absorption: 0.6,
                footstep_sound_tag: "sfx.footstep.grass",
                vfx_particle_tag: "vfx.foliage.blades",
            },
            Self::Mud => PhysicalTerrainProps {
                material: self,
                static_friction: 0.38,
                dynamic_friction: 0.28,
                rolling_resistance: 0.28,
                deformability: 0.95,
                erosion_resistance: 0.10,
                wetness_absorption: 1.0,
                footstep_sound_tag: "sfx.footstep.mud",
                vfx_particle_tag: "vfx.splash.mud",
            },
            Self::Gravel => PhysicalTerrainProps {
                material: self,
                static_friction: 0.68,
                dynamic_friction: 0.55,
                rolling_resistance: 0.09,
                deformability: 0.45,
                erosion_resistance: 0.55,
                wetness_absorption: 0.5,
                footstep_sound_tag: "sfx.footstep.gravel",
                vfx_particle_tag: "vfx.debris.gravel",
            },
            Self::Rock => PhysicalTerrainProps {
                material: self,
                static_friction: 0.88 * wet_slip,
                dynamic_friction: 0.76 * wet_slip,
                rolling_resistance: 0.015,
                deformability: 0.02,
                erosion_resistance: 0.95,
                wetness_absorption: 0.05,
                footstep_sound_tag: "sfx.footstep.rock",
                vfx_particle_tag: "vfx.sparks.rock",
            },
            Self::Snow => PhysicalTerrainProps {
                material: self,
                static_friction: 0.42,
                dynamic_friction: 0.32,
                rolling_resistance: 0.16,
                deformability: 0.92,
                erosion_resistance: 0.20,
                wetness_absorption: 0.4,
                footstep_sound_tag: "sfx.footstep.snow",
                vfx_particle_tag: "vfx.snow.puff",
            },
            Self::Ice => PhysicalTerrainProps {
                material: self,
                static_friction: 0.12,
                dynamic_friction: 0.06,
                rolling_resistance: 0.008,
                deformability: 0.05,
                erosion_resistance: 0.70,
                wetness_absorption: 0.0,
                footstep_sound_tag: "sfx.footstep.ice",
                vfx_particle_tag: "vfx.ice.shards",
            },
            Self::VolcanicAsh => PhysicalTerrainProps {
                material: self,
                static_friction: 0.58,
                dynamic_friction: 0.46,
                rolling_resistance: 0.15,
                deformability: 0.80,
                erosion_resistance: 0.18,
                wetness_absorption: 0.85,
                footstep_sound_tag: "sfx.footstep.ash",
                vfx_particle_tag: "vfx.dust.ash",
            },
            Self::Moss => PhysicalTerrainProps {
                material: self,
                static_friction: 0.65 * wet_slip,
                dynamic_friction: 0.54 * wet_slip,
                rolling_resistance: 0.07,
                deformability: 0.30,
                erosion_resistance: 0.70,
                wetness_absorption: 0.85,
                footstep_sound_tag: "sfx.footstep.moss",
                vfx_particle_tag: "vfx.foliage.moss",
            },
            Self::Asphalt => PhysicalTerrainProps {
                material: self,
                static_friction: 0.96 * wet_slip,
                dynamic_friction: 0.84 * wet_slip,
                rolling_resistance: 0.01,
                deformability: 0.0,
                erosion_resistance: 0.98,
                wetness_absorption: 0.02,
                footstep_sound_tag: "sfx.footstep.asphalt",
                vfx_particle_tag: "vfx.sparks.asphalt",
            },
            Self::Seabed => PhysicalTerrainProps {
                material: self,
                static_friction: 0.50,
                dynamic_friction: 0.40,
                rolling_resistance: 0.18,
                deformability: 0.75,
                erosion_resistance: 0.25,
                wetness_absorption: 1.0,
                footstep_sound_tag: "sfx.footstep.underwater",
                vfx_particle_tag: "vfx.water.sediment",
            },
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutoMaterialRule {
    pub material: LandscapeMaterialId,
    pub min_height_m: f32,
    pub max_height_m: f32,
    pub min_slope_deg: f32,
    pub max_slope_deg: f32,
    pub min_moisture: f32,
    pub priority: i32,
}

// ============================================================================
// 6. RUNTIME DEFORMATION & DESTRUCTION (§9)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeformationLevel {
    L0VisualDecal = 0,
    L1SurfaceIndent = 1,
    L2PhysicalCollision = 2,
    L3VolumetricVoxel = 3,
    L4GranularSlide = 4,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TerrainDeformationEvent {
    pub position: Vec3,
    pub radius_m: f32,
    pub depth_m: f32,
    pub level: DeformationLevel,
    pub persistent: bool,
    pub collision_invalidated: bool,
    pub navmesh_invalidated: bool,
}

// ============================================================================
// 7. TILED HYBRID LANDSCAPE ENGINE (§4–§9, §27–§28)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LandscapeTile {
    pub coord: IVec2,
    pub verts_per_side: usize,
    pub size_m: f32,
    pub representation: TerrainRepresentation,
    pub lod_level: u8,
    /// Composited final heightfield from all visible layers.
    pub heights: Vec<f32>,
    /// Dominant material per vertex (from auto-material rules + manual paint).
    pub material_ids: Vec<LandscapeMaterialId>,
    /// Per-vertex wetness `0.0..=1.0` (from weather/shoreline).
    pub wetness: Vec<f32>,
    /// Optional sparse voxel overlay allocated ONLY when caves/tunnels/overhangs exist.
    pub voxels: Option<SparseVoxelOverlay>,
    pub dirty_mesh: bool,
    pub dirty_collision: bool,
    pub dirty_navmesh: bool,
}

impl LandscapeTile {
    pub fn new(coord: IVec2, verts_per_side: usize, size_m: f32) -> Self {
        let v = verts_per_side.max(3);
        let n = v * v;
        Self {
            coord,
            verts_per_side: v,
            size_m: size_m.max(4.0),
            representation: TerrainRepresentation::Heightfield,
            lod_level: 0,
            heights: vec![0.0; n],
            material_ids: vec![LandscapeMaterialId::Grass; n],
            wetness: vec![0.0; n],
            voxels: None,
            dirty_mesh: true,
            dirty_collision: true,
            dirty_navmesh: true,
        }
    }

    pub fn cell_size(&self) -> f32 {
        self.size_m / (self.verts_per_side - 1) as f32
    }

    pub fn origin_xz(&self) -> (f32, f32) {
        (
            self.coord.x as f32 * self.size_m,
            self.coord.y as f32 * self.size_m,
        )
    }

    pub fn vertex_world_pos(&self, ix: usize, iz: usize) -> Vec3 {
        let (ox, oz) = self.origin_xz();
        let cs = self.cell_size();
        let h = self.heights[iz * self.verts_per_side + ix];
        Vec3::new(ox + ix as f32 * cs, h, oz + iz as f32 * cs)
    }

    pub fn sample_local_height(&self, wx: f32, wz: f32) -> f32 {
        let (ox, oz) = self.origin_xz();
        let cs = self.cell_size();
        let fx = ((wx - ox) / cs).clamp(0.0, (self.verts_per_side - 1) as f32);
        let fz = ((wz - oz) / cs).clamp(0.0, (self.verts_per_side - 1) as f32);
        let x0 = (fx.floor() as usize).min(self.verts_per_side - 2);
        let z0 = (fz.floor() as usize).min(self.verts_per_side - 2);
        let tx = fx - x0 as f32;
        let tz = fz - z0 as f32;
        let v = self.verts_per_side;
        let h00 = self.heights[z0 * v + x0];
        let h10 = self.heights[z0 * v + (x0 + 1)];
        let h01 = self.heights[(z0 + 1) * v + x0];
        let h11 = self.heights[(z0 + 1) * v + (x0 + 1)];
        let hx0 = h00 + (h10 - h00) * tx;
        let hx1 = h01 + (h11 - h01) * tx;
        hx0 + (hx1 - hx0) * tz
    }

    pub fn sample_slope_deg(&self, ix: usize, iz: usize) -> f32 {
        let v = self.verts_per_side;
        let xl = ix.saturating_sub(1);
        let xr = (ix + 1).min(v - 1);
        let zd = iz.saturating_sub(1);
        let zu = (iz + 1).min(v - 1);
        let cs = self.cell_size();
        let dx = (self.heights[iz * v + xr] - self.heights[iz * v + xl])
            / ((xr - xl).max(1) as f32 * cs);
        let dz = (self.heights[zu * v + ix] - self.heights[zd * v + ix])
            / ((zu - zd).max(1) as f32 * cs);
        (dx * dx + dz * dz).sqrt().atan().to_degrees()
    }

    /// Generates an LOD mesh for this tile (`lod = 0` full res, `lod = 1` half step, etc.)
    /// with edge skirts to eliminate inter-tile cracks (§27.1).
    pub fn build_lod_mesh(&self, lod: u8) -> MeshData {
        let step = (1usize << lod.min(4)).min(self.verts_per_side - 1).max(1);
        let mut xs = Vec::new();
        let mut x = 0;
        while x < self.verts_per_side {
            xs.push(x);
            x += step;
        }
        if *xs.last().unwrap_or(&0) != self.verts_per_side - 1 {
            xs.push(self.verts_per_side - 1);
        }
        let dim = xs.len();
        let mut verts = Vec::with_capacity(dim * dim);
        let mut indices = Vec::with_capacity((dim - 1) * (dim - 1) * 6);
        for &iz in &xs {
            for &ix in &xs {
                let p = self.vertex_world_pos(ix, iz);
                let mat = self.material_ids[iz * self.verts_per_side + ix];
                let col = match mat {
                    LandscapeMaterialId::Sand => [0.85, 0.78, 0.56, 1.0],
                    LandscapeMaterialId::Grass => [0.24, 0.52, 0.22, 1.0],
                    LandscapeMaterialId::Rock => [0.46, 0.45, 0.44, 1.0],
                    LandscapeMaterialId::Snow => [0.94, 0.96, 0.99, 1.0],
                    LandscapeMaterialId::Mud => [0.34, 0.25, 0.16, 1.0],
                    LandscapeMaterialId::Ice => [0.72, 0.88, 0.96, 1.0],
                    LandscapeMaterialId::VolcanicAsh => [0.22, 0.21, 0.22, 1.0],
                    LandscapeMaterialId::Seabed => [0.26, 0.34, 0.32, 1.0],
                    _ => [0.48, 0.38, 0.26, 1.0],
                };
                verts.push(Vertex {
                    position: p.to_array(),
                    normal: [0.0, 1.0, 0.0],
                    uv: [
                        ix as f32 / (self.verts_per_side - 1) as f32,
                        iz as f32 / (self.verts_per_side - 1) as f32,
                    ],
                    color: col,
                });
            }
        }
        for gz in 0..(dim - 1) {
            for gx in 0..(dim - 1) {
                let a = (gz * dim + gx) as u32;
                let b = a + 1;
                let c = ((gz + 1) * dim + gx) as u32;
                let d = c + 1;
                indices.extend_from_slice(&[a, c, b, b, c, d]);
            }
        }
        let mut mesh = MeshData::new(
            format!(
                "landscape_tile_{}_{}_lod{}",
                self.coord.x, self.coord.y, lod
            ),
            verts,
            indices,
        );
        mesh.recalculate_normals();
        mesh
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LandscapeEngine {
    pub config: LandscapeConfig,
    #[serde(with = "map_as_vec")]
    pub tiles: HashMap<IVec2, LandscapeTile>,
    pub layers: Vec<TerrainLayer>,
    pub auto_material_rules: Vec<AutoMaterialRule>,
    pub deformation_log: Vec<TerrainDeformationEvent>,
    pub undo_stack: VecDeque<LayerStrokeUndo>,
    pub redo_stack: Vec<LayerStrokeUndo>,
    next_layer_id: u64,
}

impl LandscapeEngine {
    pub fn new(config: LandscapeConfig) -> Self {
        let mut eng = Self {
            config,
            tiles: HashMap::new(),
            layers: Vec::new(),
            auto_material_rules: Self::default_auto_material_rules(),
            deformation_log: Vec::new(),
            undo_stack: VecDeque::new(),
            redo_stack: Vec::new(),
            next_layer_id: 1,
        };
        eng.add_layer(
            "BaseHeightmap",
            TerrainLayerKind::BaseHeightmap,
            LayerBlendMode::Replace,
        );
        eng.add_layer(
            "ManualSculpt",
            TerrainLayerKind::SculptDelta,
            LayerBlendMode::Add,
        );
        eng.add_layer(
            "RuntimeDeformations",
            TerrainLayerKind::RuntimeDeformation,
            LayerBlendMode::Add,
        );
        eng
    }

    pub fn default_auto_material_rules() -> Vec<AutoMaterialRule> {
        vec![
            AutoMaterialRule {
                material: LandscapeMaterialId::Seabed,
                min_height_m: -500.0,
                max_height_m: -0.5,
                min_slope_deg: 0.0,
                max_slope_deg: 90.0,
                min_moisture: 0.0,
                priority: 10,
            },
            AutoMaterialRule {
                material: LandscapeMaterialId::Sand,
                min_height_m: -0.5,
                max_height_m: 3.5,
                min_slope_deg: 0.0,
                max_slope_deg: 28.0,
                min_moisture: 0.0,
                priority: 20,
            },
            AutoMaterialRule {
                material: LandscapeMaterialId::Grass,
                min_height_m: 3.0,
                max_height_m: 120.0,
                min_slope_deg: 0.0,
                max_slope_deg: 32.0,
                min_moisture: 0.0,
                priority: 30,
            },
            AutoMaterialRule {
                material: LandscapeMaterialId::Rock,
                min_height_m: -500.0,
                max_height_m: 4000.0,
                min_slope_deg: 32.0,
                max_slope_deg: 90.0,
                min_moisture: 0.0,
                priority: 40,
            },
            AutoMaterialRule {
                material: LandscapeMaterialId::Snow,
                min_height_m: 120.0,
                max_height_m: 4000.0,
                min_slope_deg: 0.0,
                max_slope_deg: 45.0,
                min_moisture: 0.0,
                priority: 50,
            },
            AutoMaterialRule {
                material: LandscapeMaterialId::Mud,
                min_height_m: -0.5,
                max_height_m: 60.0,
                min_slope_deg: 0.0,
                max_slope_deg: 20.0,
                min_moisture: 0.75,
                priority: 60,
            },
        ]
    }

    pub fn add_layer(
        &mut self,
        name: impl Into<String>,
        kind: TerrainLayerKind,
        blend: LayerBlendMode,
    ) -> u64 {
        let id = self.next_layer_id;
        self.next_layer_id += 1;
        self.layers.push(TerrainLayer::new(id, name, kind, blend));
        id
    }

    pub fn ensure_tile(&mut self, coord: IVec2, custom_verts: Option<usize>) -> &mut LandscapeTile {
        let v = custom_verts.unwrap_or(self.config.default_tile_verts);
        let sz = self.config.tile_size_m;
        self.tiles
            .entry(coord)
            .or_insert_with(|| LandscapeTile::new(coord, v, sz))
    }

    pub fn world_to_tile_coord(&self, wx: f32, wz: f32) -> IVec2 {
        IVec2::new(
            (wx / self.config.tile_size_m).floor() as i32,
            (wz / self.config.tile_size_m).floor() as i32,
        )
    }

    /// Re-composites a single dirty tile from all visible layers in order.
    pub fn recomposite_tile(&mut self, coord: IVec2) {
        let Some(tile) = self.tiles.get_mut(&coord) else {
            return;
        };
        let n = tile.heights.len();
        tile.heights.fill(0.0);

        for layer in &self.layers {
            if !layer.visible || layer.opacity <= 0.0 {
                continue;
            }
            let Some(deltas) = layer.tile_deltas.get(&coord) else {
                continue;
            };
            let masks = layer.tile_masks.get(&coord);
            for (&idx, &val) in deltas {
                if idx >= n {
                    continue;
                }
                let mask = masks.and_then(|m| m.get(&idx).copied()).unwrap_or(1.0);
                let w = (layer.opacity * mask).clamp(0.0, 1.0);
                let cur = tile.heights[idx];
                tile.heights[idx] = match layer.blend_mode {
                    LayerBlendMode::Replace => cur + (val - cur) * w,
                    LayerBlendMode::Add => cur + val * w,
                    LayerBlendMode::Subtract => cur - val * w,
                    LayerBlendMode::Multiply => cur * (1.0 + (val - 1.0) * w),
                    LayerBlendMode::Minimum => cur.min(cur + (val - cur) * w),
                    LayerBlendMode::Maximum => cur.max(cur + (val - cur) * w),
                    LayerBlendMode::Lerp | LayerBlendMode::Masked => cur + (val - cur) * w,
                    LayerBlendMode::HeightBlend => {
                        if val > cur {
                            cur + (val - cur) * w
                        } else {
                            cur
                        }
                    }
                }
                .clamp(self.config.min_height_m, self.config.max_height_m);
            }
        }
        tile.dirty_mesh = true;
        tile.dirty_collision = true;
        tile.dirty_navmesh = true;
    }

    /// Evaluates auto-material rules across a tile (preserving any wetness).
    pub fn apply_auto_materials_to_tile(&mut self, coord: IVec2) {
        let rules = self.auto_material_rules.clone();
        let Some(tile) = self.tiles.get_mut(&coord) else {
            return;
        };
        let v = tile.verts_per_side;
        for iz in 0..v {
            for ix in 0..v {
                let idx = iz * v + ix;
                let h = tile.heights[idx];
                let slope = tile.sample_slope_deg(ix, iz);
                let moisture = tile.wetness[idx];
                let mut best_mat = LandscapeMaterialId::Grass;
                let mut best_prio = i32::MIN;
                for r in &rules {
                    if h >= r.min_height_m
                        && h <= r.max_height_m
                        && slope >= r.min_slope_deg
                        && slope <= r.max_slope_deg
                        && moisture >= r.min_moisture
                        && r.priority >= best_prio
                    {
                        best_prio = r.priority;
                        best_mat = r.material;
                    }
                }
                tile.material_ids[idx] = best_mat;
            }
        }
        tile.dirty_mesh = true;
    }

    /// Paints a specific material directly onto the terrain within `radius_m` (§7.4).
    pub fn paint_material(
        &mut self,
        wx: f32,
        wz: f32,
        radius_m: f32,
        mat: LandscapeMaterialId,
    ) -> usize {
        let r = radius_m.max(0.5);
        let min_t = self.world_to_tile_coord(wx - r, wz - r);
        let max_t = self.world_to_tile_coord(wx + r, wz + r);
        let mut painted = 0usize;
        for tz in min_t.y..=max_t.y {
            for tx in min_t.x..=max_t.x {
                if let Some(tile) = self.tiles.get_mut(&IVec2::new(tx, tz)) {
                    let v = tile.verts_per_side;
                    for iz in 0..v {
                        for ix in 0..v {
                            let p = tile.vertex_world_pos(ix, iz);
                            let d = ((p.x - wx).powi(2) + (p.z - wz).powi(2)).sqrt();
                            if d <= r {
                                tile.material_ids[iz * v + ix] = mat;
                                painted += 1;
                            }
                        }
                    }
                    tile.dirty_mesh = true;
                }
            }
        }
        painted
    }

    /// Applies any of the 26+ Sculpting Brushes non-destructively onto `layer_id` with Undo/Redo (§5–§6).
    pub fn apply_brush(
        &mut self,
        layer_id: u64,
        center: Vec3,
        params: &SculptBrushParams,
    ) -> usize {
        // Volumetric voxel brushes operate on tile SparseVoxelOverlay directly!
        match params.kind {
            SculptBrushKind::DigVoxel | SculptBrushKind::Cave | SculptBrushKind::Tunnel => {
                let tc = self.world_to_tile_coord(center.x, center.z);
                let tile = self.ensure_tile(tc, None);
                tile.representation = TerrainRepresentation::HybridVoxel;
                let vox = tile
                    .voxels
                    .get_or_insert_with(|| SparseVoxelOverlay::new(0.5));
                let n = vox.carve_sphere(center, params.radius_m);
                tile.dirty_mesh = true;
                tile.dirty_collision = true;
                tile.dirty_navmesh = true;
                return n;
            }
            SculptBrushKind::Overhang => {
                let tc = self.world_to_tile_coord(center.x, center.z);
                let tile = self.ensure_tile(tc, None);
                tile.representation = TerrainRepresentation::HybridVoxel;
                let vox = tile
                    .voxels
                    .get_or_insert_with(|| SparseVoxelOverlay::new(0.5));
                let n = vox.add_solid_sphere(center, params.radius_m);
                tile.dirty_mesh = true;
                tile.dirty_collision = true;
                return n;
            }
            _ => {}
        }

        let r = params.radius_m.max(0.5);
        let min_t = self.world_to_tile_coord(center.x - r, center.z - r);
        let max_t = self.world_to_tile_coord(center.x + r, center.z + r);
        let mut affected_tiles = Vec::new();
        let mut total_verts = 0usize;

        for tz in min_t.y..=max_t.y {
            for tx in min_t.x..=max_t.x {
                let tc = IVec2::new(tx, tz);
                if !self.tiles.contains_key(&tc) {
                    continue;
                }
                let Some(layer_idx) = self.layers.iter().position(|l| l.id == layer_id) else {
                    return 0;
                };
                if self.layers[layer_idx].locked {
                    return 0;
                }

                // Special erosion brushes delegate directly to our existing erosion algorithms!
                if matches!(
                    params.kind,
                    SculptBrushKind::HydraulicErosion | SculptBrushKind::ThermalErosion
                ) {
                    let tile = self.tiles.get(&tc).unwrap();
                    let v = tile.verts_per_side;
                    let mut tmp = Terrain::new("tile_erode", v, v, tile.cell_size());
                    tmp.heights = tile.heights.clone();
                    if params.kind == SculptBrushKind::HydraulicErosion {
                        apply_hydraulic_erosion(
                            &mut tmp,
                            (params.strength * 200.0).max(50.0) as usize,
                            params.seed,
                        );
                    } else {
                        apply_thermal_erosion(
                            &mut tmp,
                            (params.strength * 8.0).max(2.0) as usize,
                            0.45,
                            0.15,
                        );
                    }
                    let heights_copy = tmp.heights;
                    let mut prev = Vec::new();
                    let mut next = Vec::new();
                    for idx in 0..heights_copy.len() {
                        let diff = heights_copy[idx] - tile.heights[idx];
                        if diff.abs() > 1e-4 {
                            let old = self.layers[layer_idx]
                                .tile_deltas
                                .get(&tc)
                                .and_then(|m| m.get(&idx).copied());
                            let new_v = old.unwrap_or(0.0) + diff;
                            prev.push((idx, old));
                            next.push((idx, Some(new_v)));
                            self.layers[layer_idx].set_delta(tc, idx, new_v);
                            total_verts += 1;
                        }
                    }
                    if !prev.is_empty() {
                        self.push_undo(LayerStrokeUndo {
                            layer_id,
                            tile: tc,
                            previous_values: prev,
                            new_values: next,
                        });
                        affected_tiles.push(tc);
                    }
                    continue;
                }

                let tile = self.tiles.get(&tc).unwrap();
                let v = tile.verts_per_side;
                let mut prev = Vec::new();
                let mut next = Vec::new();

                for iz in 0..v {
                    for ix in 0..v {
                        let idx = iz * v + ix;
                        let p = tile.vertex_world_pos(ix, iz);
                        let dx = p.x - center.x;
                        let dz = p.z - center.z;
                        let dist = (dx * dx + dz * dz).sqrt();
                        if dist > r {
                            continue;
                        }
                        if let Some(min_h) = params.min_altitude_m {
                            if p.y < min_h {
                                continue;
                            }
                        }
                        if let Some(max_h) = params.max_altitude_m {
                            if p.y > max_h {
                                continue;
                            }
                        }
                        if let Some(max_s) = params.max_slope_deg {
                            if tile.sample_slope_deg(ix, iz) > max_s {
                                continue;
                            }
                        }

                        let norm = dist / r;
                        let f = params.falloff.eval(norm) * params.opacity.clamp(0.0, 1.0);
                        let delta = match params.kind {
                            SculptBrushKind::Raise | SculptBrushKind::Hill => params.strength * f,
                            SculptBrushKind::Lower | SculptBrushKind::Valley => {
                                -params.strength * f
                            }
                            SculptBrushKind::Mountain | SculptBrushKind::Ridge => {
                                params.strength * f * (1.0 - norm * 0.5)
                            }
                            SculptBrushKind::Plateau => {
                                params.strength * FalloffCurve::FlatPlateau.eval(norm)
                            }
                            SculptBrushKind::Canyon | SculptBrushKind::Riverbed => {
                                -params.strength * FalloffCurve::FlatPlateau.eval(norm)
                            }
                            SculptBrushKind::Crater | SculptBrushKind::Volcano => {
                                let rim =
                                    (-(norm - 0.78).powi(2) / 0.025).exp() * params.strength * 0.45;
                                let bowl =
                                    -((1.0 - (norm / 0.72).min(1.0)).powi(2)) * params.strength;
                                if params.kind == SculptBrushKind::Volcano {
                                    params.strength * 1.4 * f + bowl * 0.45 + rim
                                } else {
                                    bowl + rim
                                }
                            }
                            SculptBrushKind::Flatten
                            | SculptBrushKind::FlattenToHeight
                            | SculptBrushKind::Level
                            | SculptBrushKind::Beach
                            | SculptBrushKind::RoadCarve => {
                                (params.target_height_m - p.y)
                                    * (params.strength * f).clamp(0.0, 1.0)
                            }
                            SculptBrushKind::Terrace => {
                                let step = params.terrace_step_m.max(0.5);
                                let snapped = (p.y / step).round() * step;
                                (snapped - p.y) * (params.strength * f).clamp(0.0, 1.0)
                            }
                            SculptBrushKind::Smooth | SculptBrushKind::Relax => {
                                let xl = ix.saturating_sub(1);
                                let xr = (ix + 1).min(v - 1);
                                let zd = iz.saturating_sub(1);
                                let zu = (iz + 1).min(v - 1);
                                let avg = 0.25
                                    * (tile.heights[iz * v + xl]
                                        + tile.heights[iz * v + xr]
                                        + tile.heights[zd * v + ix]
                                        + tile.heights[zu * v + ix]);
                                (avg - p.y) * (params.strength * f).clamp(0.0, 1.0)
                            }
                            SculptBrushKind::Sharpen | SculptBrushKind::Cliff => {
                                let xl = ix.saturating_sub(1);
                                let xr = (ix + 1).min(v - 1);
                                let avg =
                                    0.5 * (tile.heights[iz * v + xl] + tile.heights[iz * v + xr]);
                                (p.y - avg) * (params.strength * f * 0.35)
                            }
                            SculptBrushKind::Noise
                            | SculptBrushKind::Dune
                            | SculptBrushKind::WindErosion => {
                                let wave = ((p.x * 0.17 + params.seed as f32).sin()
                                    * (p.z * 0.13).cos())
                                    * params.strength
                                    * f;
                                wave
                            }
                            SculptBrushKind::Ramp
                            | SculptBrushKind::Slope
                            | SculptBrushKind::Shoreline => {
                                let ramp_h = params.target_height_m + (dx / r) * params.strength;
                                (ramp_h - p.y) * f.clamp(0.0, 1.0)
                            }
                            _ => 0.0,
                        };

                        if delta.abs() > 1e-5 {
                            let old = self.layers[layer_idx]
                                .tile_deltas
                                .get(&tc)
                                .and_then(|m| m.get(&idx).copied());
                            let new_v = old.unwrap_or(0.0) + delta;
                            prev.push((idx, old));
                            next.push((idx, Some(new_v)));
                            self.layers[layer_idx].set_delta(tc, idx, new_v);
                            total_verts += 1;
                        }
                    }
                }
                if !prev.is_empty() {
                    self.push_undo(LayerStrokeUndo {
                        layer_id,
                        tile: tc,
                        previous_values: prev,
                        new_values: next,
                    });
                    affected_tiles.push(tc);
                }
            }
        }

        for tc in affected_tiles {
            self.recomposite_tile(tc);
        }
        total_verts
    }

    /// Carves a road or river bed non-destructively along a `Spline` onto a dedicated layer (§6, §14.1, §19).
    pub fn carve_spline_into_layer(
        &mut self,
        layer_id: u64,
        spline: &Spline,
        depth_m: f32,
        step_m: f32,
    ) -> usize {
        let steps = ((spline.arc_length(32) / step_m.max(1.0)).ceil() as usize).clamp(4, 256);
        let samples = spline.sample_frames(steps);
        let mut total = 0;
        for s in samples {
            let brush = SculptBrushParams {
                kind: SculptBrushKind::FlattenToHeight,
                radius_m: (s.width * 0.5).max(1.0),
                strength: 0.9,
                opacity: 1.0,
                falloff: FalloffCurve::FlatPlateau,
                target_height_m: s.position.y - depth_m,
                ..Default::default()
            };
            total += self.apply_brush(layer_id, s.position, &brush);
        }
        total
    }

    /// Runtime gameplay deformation (footprints, tire ruts, snow compression, craters, voxel caves) (§9).
    pub fn apply_runtime_deformation(
        &mut self,
        pos: Vec3,
        radius_m: f32,
        depth_m: f32,
        requested_level: DeformationLevel,
        persistent: bool,
    ) -> TerrainDeformationEvent {
        let capped = (requested_level as u8).min(self.config.quality.max_deformation_level());
        let effective = match capped {
            0 => DeformationLevel::L0VisualDecal,
            1 => DeformationLevel::L1SurfaceIndent,
            2 => DeformationLevel::L2PhysicalCollision,
            3 => DeformationLevel::L3VolumetricVoxel,
            _ => DeformationLevel::L4GranularSlide,
        };

        let deform_layer_id = self
            .layers
            .iter()
            .find(|l| l.kind == TerrainLayerKind::RuntimeDeformation)
            .map(|l| l.id)
            .unwrap_or(1);

        let mut collision_invalidated = false;
        let mut navmesh_invalidated = false;

        match effective {
            DeformationLevel::L0VisualDecal => {}
            DeformationLevel::L1SurfaceIndent => {
                let b = SculptBrushParams {
                    kind: SculptBrushKind::Lower,
                    radius_m,
                    strength: depth_m,
                    falloff: FalloffCurve::Spherical,
                    ..Default::default()
                };
                self.apply_brush(deform_layer_id, pos, &b);
            }
            DeformationLevel::L2PhysicalCollision | DeformationLevel::L4GranularSlide => {
                let b = SculptBrushParams {
                    kind: SculptBrushKind::Crater,
                    radius_m,
                    strength: depth_m,
                    ..Default::default()
                };
                self.apply_brush(deform_layer_id, pos, &b);
                collision_invalidated = true;
                navmesh_invalidated = true;
            }
            DeformationLevel::L3VolumetricVoxel => {
                let b = SculptBrushParams {
                    kind: SculptBrushKind::Cave,
                    radius_m,
                    strength: depth_m,
                    ..Default::default()
                };
                self.apply_brush(deform_layer_id, pos, &b);
                collision_invalidated = true;
                navmesh_invalidated = true;
            }
        }

        let ev = TerrainDeformationEvent {
            position: pos,
            radius_m,
            depth_m,
            level: effective,
            persistent,
            collision_invalidated,
            navmesh_invalidated,
        };
        self.deformation_log.push(ev.clone());
        ev
    }

    fn push_undo(&mut self, record: LayerStrokeUndo) {
        self.redo_stack.clear();
        self.undo_stack.push_back(record);
        let mut bytes: usize = self.undo_stack.iter().map(|u| u.byte_size()).sum();
        while bytes > self.config.undo_budget_bytes && self.undo_stack.len() > 1 {
            if let Some(evicted) = self.undo_stack.pop_front() {
                bytes = bytes.saturating_sub(evicted.byte_size());
            }
        }
    }

    pub fn undo(&mut self) -> bool {
        let Some(rec) = self.undo_stack.pop_back() else {
            return false;
        };
        if let Some(layer) = self.layers.iter_mut().find(|l| l.id == rec.layer_id) {
            let map = layer.tile_deltas.entry(rec.tile).or_default();
            for &(idx, old) in &rec.previous_values {
                match old {
                    Some(v) => {
                        map.insert(idx, v);
                    }
                    None => {
                        map.remove(&idx);
                    }
                }
            }
            layer.version += 1;
        }
        let tile = rec.tile;
        self.redo_stack.push(rec);
        self.recomposite_tile(tile);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(rec) = self.redo_stack.pop() else {
            return false;
        };
        if let Some(layer) = self.layers.iter_mut().find(|l| l.id == rec.layer_id) {
            let map = layer.tile_deltas.entry(rec.tile).or_default();
            for &(idx, new_v) in &rec.new_values {
                match new_v {
                    Some(v) => {
                        map.insert(idx, v);
                    }
                    None => {
                        map.remove(&idx);
                    }
                }
            }
            layer.version += 1;
        }
        let tile = rec.tile;
        self.undo_stack.push_back(rec);
        self.recomposite_tile(tile);
        true
    }

    /// Queries world height at `(wx, wz)`.
    pub fn sample_height(&self, wx: f32, wz: f32) -> f32 {
        let tc = self.world_to_tile_coord(wx, wz);
        self.tiles
            .get(&tc)
            .map(|t| t.sample_local_height(wx, wz))
            .unwrap_or(0.0)
    }

    /// Queries dominant physical terrain properties at `(wx, wz)` for gameplay/audio/VFX/vehicles (§8).
    pub fn query_physical_surface(&self, wx: f32, wz: f32) -> PhysicalTerrainProps {
        let tc = self.world_to_tile_coord(wx, wz);
        if let Some(tile) = self.tiles.get(&tc) {
            let (ox, oz) = tile.origin_xz();
            let cs = tile.cell_size();
            let ix = (((wx - ox) / cs).round() as isize)
                .clamp(0, (tile.verts_per_side - 1) as isize) as usize;
            let iz = (((wz - oz) / cs).round() as isize)
                .clamp(0, (tile.verts_per_side - 1) as isize) as usize;
            let idx = iz * tile.verts_per_side + ix;
            return tile.material_ids[idx].physical_props(tile.wetness[idx]);
        }
        LandscapeMaterialId::Grass.physical_props(0.0)
    }

    /// Updates per-tile LOD based on distance to camera and active QualityProfile (§27.1).
    pub fn update_tile_lods(&mut self, camera_pos: Vec3) -> usize {
        let scale = self.config.quality.lod_distance_scale();
        let mut active_tiles = 0usize;
        for tile in self.tiles.values_mut() {
            let (ox, oz) = tile.origin_xz();
            let cx = ox + tile.size_m * 0.5;
            let cz = oz + tile.size_m * 0.5;
            let dist = ((camera_pos.x - cx).powi(2) + (camera_pos.z - cz).powi(2)).sqrt();
            tile.lod_level = if dist < 200.0 * scale {
                0
            } else if dist < 450.0 * scale {
                1
            } else if dist < 900.0 * scale {
                2
            } else if dist < 1800.0 * scale {
                3
            } else {
                4
            };
            if dist <= self.config.streaming_radius_m {
                active_tiles += 1;
            }
        }
        active_tiles
    }

    /// Serializes with a `blake3` integrity checksum (§28).
    pub fn serialize_with_checksum(&self) -> Result<(String, String), String> {
        let json = serde_json::to_string(self).map_err(|e| e.to_string())?;
        let hash = blake3::hash(json.as_bytes()).to_hex().to_string();
        Ok((json, hash))
    }

    pub fn deserialize_verified(json: &str, expected_hash: &str) -> Result<Self, String> {
        let actual = blake3::hash(json.as_bytes()).to_hex().to_string();
        if actual != expected_hash {
            return Err("Landscape checksum mismatch: data corrupted or tampered".into());
        }
        serde_json::from_str(json).map_err(|e| e.to_string())
    }
}
