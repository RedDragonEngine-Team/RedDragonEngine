//! Mandato 48 — Fase B (`WS05–WS15`): DragonGI Production Architecture & Shared Radiance Cache.
//!
//! Implements the production Global Illumination architecture shared across hardware RTX and non-RTX fallback:
//! - `WS05`: Consolidated 8-corner trilinear DDGI with Chebyshev distance moments, normal/view bias,
//!           temporal hysteresis, explicit probe validity & confidence (zero arbitrary light from invalid probes).
//! - `WS06`: Probe Relocation (pushing probes out of solid geometry and away from thin walls/floors/ceilings,
//!           tracking original vs relocated position and invalidation reason).
//! - `WS07`: Dynamic Probe Classification (`Inactive`, `Active`, `Relocated`, `InsideGeometry`,
//!           `RecentlyInvalidated`, `PendingUpdate`, `HighPriority`, `LowPriority`) with ray-saving metrics
//!           and automatic reactivation when geometry changes.
//! - `WS08`: 3-level camera-centered toroidal Cascaded GI Clipmaps (`Near`, `Mid`, `Far`) with incremental
//!           slab scrolling and probe recycling (zero global grid wipes on camera movement).
//! - `WS09`: Multi-volume Global Illumination supporting concurrent authored OBB volumes (apartment, building,
//!           street, district, underground, vehicle interior, cinematic zone) with priority & overlap blending.
//! - `WS10`: Adaptive Dynamic GI Update Scheduler with priority scoring and non-oscillating GPU-ms / ray / probe
//!           hysteresis budget controller.
//! - `WS11`: Configurable physical Multi-Bounce GI (`1..=4` bounces) with strict albedo energy conservation.
//! - `WS12`: Thin-wall Light Leaking Prevention (relocation + normal/view bias + zero-floor cubic plane
//!           rejection + 4th-power Chebyshev + minimum occluder distance guard).
//! - `WS13`: Localized Dynamic GI Invalidation for light toggle/color/intensity/move, object/door motion,
//!           emissive material changes, and HDRI changes without unnecessary global resets.
//! - `WS14`: Shared `DEVICE_LOCAL` World-Space Spatial-Hash Radiance Cache consumed by GI, RTX reflections,
//!           secondary rays, and ReSTIR GI, with confidence, age eviction, dirty-AABB invalidation, and hit/miss telemetry.
//! - `WS15`: Non-RTX GI Fallback combining multi-bounce irradiance volumes, environment probes, and SSGI/GTAO.

use crate::ddgi::DdgiSceneBox;
use bytemuck::{Pod, Zeroable};
use glam::{IVec3, Mat3, Quat, Vec3};
use serde::{Deserialize, Serialize};

pub const DRAGON_GI_GRID_X: usize = 8;
pub const DRAGON_GI_GRID_Y: usize = 4;
pub const DRAGON_GI_GRID_Z: usize = 8;
pub const PROBES_PER_VOLUME: usize = DRAGON_GI_GRID_X * DRAGON_GI_GRID_Y * DRAGON_GI_GRID_Z; // 256
pub const MAX_GI_VOLUMES: usize = 8; // 3 toroidal clipmaps + up to 5 authored OBB volumes
pub const MAX_TOTAL_GI_PROBES: usize = MAX_GI_VOLUMES * PROBES_PER_VOLUME; // 2,048
pub const MAX_DIRTY_REGIONS: usize = 16;
pub const RADIANCE_CACHE_CELLS: usize = 65_536; // 2^16 spatial-hash cells (2.0 MB DEVICE_LOCAL)

/// Dynamic probe classification states (`WS07`).
#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum DragonGiProbeClass {
    #[default]
    PendingUpdate = 0,
    Active = 1,
    Relocated = 2,
    InsideGeometry = 3,
    Inactive = 4,
    RecentlyInvalidated = 5,
}

/// Priority tier assigned by the adaptive GI scheduler (`WS07`, `WS10`).
#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum DragonGiPriorityTier {
    Skip = 0,
    LowPriority = 1,
    #[default]
    HighPriority = 2,
}

/// Explicit probe invalidation reason (`WS06`, `WS13`).
#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum GiInvalidationReason {
    #[default]
    None = 0,
    ToroidalScroll = 1,
    LightToggleOrIntensity = 2,
    LightColorOrMove = 3,
    ObjectOrDoorMove = 4,
    GeometryChange = 5,
    EmissiveMaterialChange = 6,
    HdriEnvironmentChange = 7,
    EmbeddedBackface = 8,
}

impl GiInvalidationReason {
    pub fn label(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::ToroidalScroll => "Toroidal Clipmap Scroll",
            Self::LightToggleOrIntensity => "Light Toggle / Intensity",
            Self::LightColorOrMove => "Light Color / Movement",
            Self::ObjectOrDoorMove => "Dynamic Object / Door",
            Self::GeometryChange => "Geometry Mutation",
            Self::EmissiveMaterialChange => "Emissive Material",
            Self::HdriEnvironmentChange => "HDRI Environment",
            Self::EmbeddedBackface => "Inside Solid Geometry",
        }
    }
}

/// Generic semantic preset category for authored multi-volume GI (`WS09`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum GiVolumePresetKind {
    #[default]
    Apartment,
    Building,
    Street,
    District,
    Underground,
    VehicleInterior,
    CinematicZone,
}

impl GiVolumePresetKind {
    pub const ALL: [Self; 7] = [
        Self::Apartment,
        Self::Building,
        Self::Street,
        Self::District,
        Self::Underground,
        Self::VehicleInterior,
        Self::CinematicZone,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Apartment => "Apartment (Interior Fine)",
            Self::Building => "Building",
            Self::Street => "Street Corridor",
            Self::District => "Urban District",
            Self::Underground => "Underground / Bunker",
            Self::VehicleInterior => "Vehicle Interior",
            Self::CinematicZone => "Cinematic Focus Zone",
        }
    }

    pub fn default_half_extents(self) -> Vec3 {
        match self {
            Self::Apartment => Vec3::new(6.0, 2.2, 6.0),
            Self::Building => Vec3::new(16.0, 8.0, 16.0),
            Self::Street => Vec3::new(14.0, 6.0, 32.0),
            Self::District => Vec3::new(48.0, 18.0, 48.0),
            Self::Underground => Vec3::new(12.0, 3.5, 20.0),
            Self::VehicleInterior => Vec3::new(1.4, 0.9, 2.4),
            Self::CinematicZone => Vec3::new(4.5, 2.5, 4.5),
        }
    }

    pub fn default_priority(self) -> i32 {
        match self {
            Self::VehicleInterior => 40,
            Self::CinematicZone => 35,
            Self::Apartment => 25,
            Self::Underground => 20,
            Self::Building => 15,
            Self::Street => 10,
            Self::District => 5,
        }
    }
}

/// Authored Oriented Bounding Box (OBB) GI Volume (`WS09`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthoredGiVolume {
    pub name: String,
    pub kind: GiVolumePresetKind,
    pub center: [f32; 3],
    pub half_extents: [f32; 3],
    pub rotation_euler_deg: [f32; 3],
    pub priority: i32,
    pub blend_distance_m: f32,
    pub enabled: bool,
}

impl AuthoredGiVolume {
    pub fn from_preset(name: impl Into<String>, kind: GiVolumePresetKind, center: Vec3) -> Self {
        let he = kind.default_half_extents();
        Self {
            name: name.into(),
            kind,
            center: center.to_array(),
            half_extents: he.to_array(),
            rotation_euler_deg: [0.0, 0.0, 0.0],
            priority: kind.default_priority(),
            blend_distance_m: (he.min_element() * 0.25).clamp(0.25, 4.0),
            enabled: true,
        }
    }

    pub fn rotation_quat(&self) -> Quat {
        Quat::from_euler(
            glam::EulerRot::YXZ,
            self.rotation_euler_deg[1].to_radians(),
            self.rotation_euler_deg[0].to_radians(),
            self.rotation_euler_deg[2].to_radians(),
        )
    }
}

/// Serializable DragonGI production settings integrated into `RenderSettings` (`WS05–WS15`, `WS46`, `WS48`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct DragonGiSettings {
    pub clipmaps_enabled: bool,
    pub near_spacing_m: f32,
    pub mid_spacing_m: f32,
    pub far_spacing_m: f32,
    pub relocation_enabled: bool,
    pub classification_enabled: bool,
    pub adaptive_scheduler_enabled: bool,
    pub radiance_cache_enabled: bool,
    pub anti_leak_visibility_enabled: bool,
    pub multi_bounce_count: u32,
    pub normal_bias: f32,
    pub view_bias: f32,
    pub hysteresis: f32,
    pub max_probes_per_frame: u32,
    pub max_probe_rays_per_frame: u32,
    /// Target GPU budget in milliseconds for GI probe updates (`0.0` = fixed `max_probes_per_frame`).
    pub target_gi_gpu_ms: f32,
    pub radiance_cache_cell_base_m: f32,
    pub radiance_cache_max_age_frames: u32,
    pub authored_volumes: Vec<AuthoredGiVolume>,
}

impl Default for DragonGiSettings {
    fn default() -> Self {
        Self {
            clipmaps_enabled: true,
            near_spacing_m: 1.5,
            mid_spacing_m: 4.5,
            far_spacing_m: 14.0,
            relocation_enabled: true,
            classification_enabled: true,
            adaptive_scheduler_enabled: true,
            radiance_cache_enabled: true,
            anti_leak_visibility_enabled: true,
            multi_bounce_count: 2,
            normal_bias: 0.18,
            view_bias: 0.12,
            hysteresis: 0.86,
            max_probes_per_frame: 96,
            max_probe_rays_per_frame: 3072,
            target_gi_gpu_ms: 1.35,
            radiance_cache_cell_base_m: 0.45,
            radiance_cache_max_age_frames: 64,
            authored_volumes: Vec::new(),
        }
    }
}

// ============================================================================
// GPU POD LAYOUTS (16-byte aligned, shared between Vulkan Rust and WGSL)
// ============================================================================

/// GPU GI Volume descriptor (`96 B = 6 × vec4`).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct GpuGiVolumeDesc {
    /// For toroidal clipmap: `xyz = snapped world origin of cell (0,0,0)`, `w = fade_margin_m`.
    /// For authored OBB: `xyz = world center`, `w = blend_distance_m`.
    pub origin_or_center: [f32; 4],
    /// `xyz = probe spacing (m)`, `w = bitcast<f32>(flags_u32)`:
    /// bit 0 = enabled, bit 1 = is_obb, bits 8..23 = `(priority + 1024) as u32`.
    pub spacing_and_flags: [f32; 4],
    /// `xyz = integer anchor_cell` (for toroidal modulo addressing & scroll detection), `w = probe_base_index`.
    pub anchor_and_base: [i32; 4],
    /// OBB local unit X axis in `xyz`, `half_extent.x` in `w`.
    pub obb_axis_x: [f32; 4],
    /// OBB local unit Y axis in `xyz`, `half_extent.y` in `w`.
    pub obb_axis_y: [f32; 4],
    /// OBB local unit Z axis in `xyz`, `half_extent.z` in `w`.
    pub obb_axis_z: [f32; 4],
}
const _: () = assert!(std::mem::size_of::<GpuGiVolumeDesc>() == 96);

/// Localized dirty world AABB for dynamic GI & Radiance Cache invalidation (`32 B = 2 × vec4`, `WS13`).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct GpuGiDirtyRegion {
    /// `xyz = world_min`, `w = bitcast<f32>(reason_u32)`.
    pub bmin_reason: [f32; 4],
    /// `xyz = world_max`, `w = hysteresis_drop_strength [0..1]`.
    pub bmax_strength: [f32; 4],
}
const _: () = assert!(std::mem::size_of::<GpuGiDirtyRegion>() == 32);

/// Uniform/Storage header uploaded each frame (`1360 B`, `WS05–WS14`).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct GpuDragonGiHeader {
    /// `x = volume_count`, `y = max_probes_budget`, `z = rays_per_probe (32 or 64)`, `w = dirty_region_count`.
    pub counts: [u32; 4],
    /// `x = normal_bias`, `y = view_bias`, `z = hysteresis`, `w = multi_bounce_count as f32`.
    pub params0: [f32; 4],
    /// `x = feature_flags` (`bit0=reloc, bit1=classify, bit2=rad_cache, bit3=global_hdri_dirty, bit4=adaptive_sched`),
    /// `y = frame_generation`, `z = rc_max_age_frames`, `w = debug_view_mode`.
    pub flags_frame: [u32; 4],
    /// `x = rc_base_cell_m`, `y = cam_pos.x`, `z = cam_pos.y`, `w = cam_pos.z`.
    pub rc_and_cam: [f32; 4],
    /// `xyz = cam_forward`, `w = max_probe_ray_dist`.
    pub cam_fwd_dist: [f32; 4],
    pub volumes: [GpuGiVolumeDesc; MAX_GI_VOLUMES],
    pub dirty_regions: [GpuGiDirtyRegion; MAX_DIRTY_REGIONS],
}
const _: () = assert!(std::mem::size_of::<GpuDragonGiHeader>() == 80 + 96 * 8 + 32 * 16);

/// GPU-driven scheduler output + indirect dispatch arguments + atomic telemetry (`8288 B`, `WS10`, `WS40`).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct GpuDragonGiScheduleBuf {
    /// Passed directly to `vkCmdDispatchIndirect` (`x = scheduled_probes, y = 1, z = 1, w = tier_a_count`).
    pub indirect_dispatch: [u32; 4],
    /// `[0]=active, [1]=relocated, [2]=inside_geom, [3]=inactive, [4]=recently_invalidated, [5]=pending_update,
    ///  [6]=high_prio, [7]=low_prio, [8]=probe_rays_traced, [9]=rays_saved, [10]=rc_hits, [11]=rc_misses`.
    pub telemetry: [u32; 12],
    /// `[0]=rc_active_cells, [1]=rc_evicted_cells, [2]=rc_inserted_cells, [3]=tier_b_count`.
    pub rc_telemetry: [u32; 4],
    /// Compacted global probe indices `[0..2047]` selected for update this frame.
    pub scheduled_probes: [u32; MAX_TOTAL_GI_PROBES],
}
const _: () = assert!(std::mem::size_of::<GpuDragonGiScheduleBuf>() == 80 + 4 * MAX_TOTAL_GI_PROBES);

/// Persistent per-probe GPU state (`224 B = 14 × vec4`, `2,048` probes = `458.75 KB` `DEVICE_LOCAL`).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct GpuDragonGiProbe {
    /// `xyz = relocated world offset (m)`, `w = confidence [0.0 .. 1.0]` (`0.0` = uninitialized/invalid!).
    pub reloc_conf: [f32; 4],
    /// `x = DragonGiProbeClass`, `y = DragonGiPriorityTier`,
    /// `z = reason | (reactive_frames << 8) | (age_frames << 16)`, `w = cell_coordinate_tag`.
    pub state_meta: [u32; 4],
    /// 6 cardinal faces (`+X, -X, +Y, -Y, +Z, -Z`): `xyz = linear RGB irradiance`, `w = temporal_luma_delta`.
    pub irrad: [[f32; 4]; 6],
    /// 6 cardinal faces: `x = E[d]`, `y = E[d^2]`, `z = min_front_hit_d`, `w = backface_ratio`.
    pub moments: [[f32; 4]; 6],
}
const _: () = assert!(std::mem::size_of::<GpuDragonGiProbe>() == 224);

impl GpuDragonGiProbe {
    pub fn uninitialized() -> Self {
        Self {
            reloc_conf: [0.0, 0.0, 0.0, 0.0], // confidence = 0.0 -> strictly zero contribution until updated!
            state_meta: [
                DragonGiProbeClass::PendingUpdate as u32,
                DragonGiPriorityTier::HighPriority as u32,
                0,
                0,
            ],
            irrad: [[0.0; 4]; 6],
            moments: [[16.0, 256.0, 16.0, 0.0]; 6],
        }
    }
}

/// Persistent World-Space Spatial-Hash Radiance Cache Cell (`32 B = 8 × u32`, `65,536` cells = `2.0 MB`, `WS14`).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct GpuRadianceCacheCell {
    pub tag_key: u32,
    pub cell_meta: u32,
    pub rad_rg: u32,
    pub rad_b_conf: u32,
    pub wx_bits: u32,
    pub wy_bits: u32,
    pub wz_bits: u32,
    pub normal_oct_lod: u32,
}
const _: () = assert!(std::mem::size_of::<GpuRadianceCacheCell>() == 32);

/// Readback/UI telemetry snapshot for DragonGI & Shared Radiance Cache (`WS07`, `WS10`, `WS14`, `WS46`).
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct DragonGiTelemetrySnapshot {
    pub active_volumes: u32,
    pub total_resident_probes: u32,
    pub active_probes: u32,
    pub relocated_probes: u32,
    pub inside_geometry_probes: u32,
    pub inactive_probes: u32,
    pub recently_invalidated_probes: u32,
    pub pending_update_probes: u32,
    pub high_priority_probes: u32,
    pub low_priority_probes: u32,
    pub scheduled_probes_this_frame: u32,
    pub probe_budget_this_frame: u32,
    pub probe_rays_traced: u32,
    pub probe_rays_saved_by_classification: u32,
    pub dirty_regions_this_frame: u32,
    pub toroidal_scrolled_probes: u32,
    pub radiance_cache_active_cells: u32,
    pub radiance_cache_evicted_cells: u32,
    pub radiance_cache_hits: u32,
    pub radiance_cache_misses: u32,
    pub smoothed_gi_gpu_ms: f32,
}

impl DragonGiTelemetrySnapshot {
    pub fn radiance_cache_hit_rate(&self) -> f32 {
        let tot = self.radiance_cache_hits + self.radiance_cache_misses;
        if tot == 0 {
            0.0
        } else {
            self.radiance_cache_hits as f32 / tot as f32
        }
    }
}

// ============================================================================
// TOROIDAL CLIPMAP, ADAPTIVE SCHEDULER & LOCALIZED INVALIDATION CONTROLLERS
// ============================================================================

#[derive(Debug, Clone, Copy)]
pub struct ToroidalClipmapLevel {
    pub spacing: f32,
    pub anchor_cell: IVec3,
    pub initialized: bool,
}

impl ToroidalClipmapLevel {
    pub fn new(spacing: f32) -> Self {
        Self {
            spacing: spacing.max(0.25),
            anchor_cell: IVec3::ZERO,
            initialized: false,
        }
    }

    /// Updates the camera-centered grid anchor in integer `spacing` increments.
    /// Returns the number of newly uncovered probe slots (`0..=256`) caused by incremental scrolling (`WS08`).
    pub fn update_camera(&mut self, focus_pos: Vec3, spacing: f32) -> u32 {
        let s = spacing.max(0.25);
        let spacing_changed = (s - self.spacing).abs() > 1e-3;
        self.spacing = s;
        let half_cells = IVec3::new(
            (DRAGON_GI_GRID_X / 2) as i32,
            (DRAGON_GI_GRID_Y / 2) as i32,
            (DRAGON_GI_GRID_Z / 2) as i32,
        );
        let new_anchor = (focus_pos / s).floor().as_ivec3() - half_cells;
        if !self.initialized || spacing_changed {
            self.anchor_cell = new_anchor;
            self.initialized = true;
            return PROBES_PER_VOLUME as u32;
        }
        let delta = (new_anchor - self.anchor_cell).abs();
        self.anchor_cell = new_anchor;
        if delta == IVec3::ZERO {
            return 0;
        }
        if delta.x >= DRAGON_GI_GRID_X as i32
            || delta.y >= DRAGON_GI_GRID_Y as i32
            || delta.z >= DRAGON_GI_GRID_Z as i32
        {
            return PROBES_PER_VOLUME as u32;
        }
        let keep_x = (DRAGON_GI_GRID_X as i32 - delta.x).max(0) as u32;
        let keep_y = (DRAGON_GI_GRID_Y as i32 - delta.y).max(0) as u32;
        let keep_z = (DRAGON_GI_GRID_Z as i32 - delta.z).max(0) as u32;
        (PROBES_PER_VOLUME as u32).saturating_sub(keep_x * keep_y * keep_z)
    }

    #[inline]
    pub fn world_origin(&self) -> Vec3 {
        self.anchor_cell.as_vec3() * self.spacing
    }
}

/// Damped hysteresis budget controller (`WS10`) that adjusts the per-frame probe update budget
/// smoothly from measured GPU milliseconds without frame-to-frame quality oscillation.
#[derive(Debug, Clone)]
pub struct AdaptiveGiSchedulerController {
    pub current_probe_budget: u32,
    pub smoothed_gi_gpu_ms: f32,
    cooldown_frames: u32,
}

impl Default for AdaptiveGiSchedulerController {
    fn default() -> Self {
        Self {
            current_probe_budget: 96,
            smoothed_gi_gpu_ms: 0.0,
            cooldown_frames: 0,
        }
    }
}

impl AdaptiveGiSchedulerController {
    pub fn step(&mut self, settings: &DragonGiSettings, measured_gi_gpu_ms: Option<f32>, total_probes: u32) -> u32 {
        let max_by_rays = (settings.max_probe_rays_per_frame / 32).max(8);
        let ceiling = settings.max_probes_per_frame.clamp(8, MAX_TOTAL_GI_PROBES as u32).min(max_by_rays).min(total_probes.max(8));
        if !settings.adaptive_scheduler_enabled || settings.target_gi_gpu_ms <= 0.05 {
            self.current_probe_budget = ceiling;
            return ceiling;
        }
        let Some(ms) = measured_gi_gpu_ms.filter(|m| m.is_finite() && *m > 0.0) else {
            self.current_probe_budget = ceiling;
            return self.current_probe_budget;
        };
        if self.smoothed_gi_gpu_ms <= 0.0 {
            self.smoothed_gi_gpu_ms = ms;
        } else {
            self.smoothed_gi_gpu_ms = self.smoothed_gi_gpu_ms * 0.82 + ms * 0.18;
        }
        if self.cooldown_frames > 0 {
            self.cooldown_frames -= 1;
            self.current_probe_budget = self.current_probe_budget.clamp(16, ceiling);
            return self.current_probe_budget;
        }
        let target = settings.target_gi_gpu_ms.max(0.20);
        // +/- 12% deadband prevents limit-cycle oscillation between consecutive frames!
        if self.smoothed_gi_gpu_ms > target * 1.12 {
            let step = ((self.current_probe_budget as f32 * 0.12).ceil() as u32).clamp(4, 16);
            self.current_probe_budget = self.current_probe_budget.saturating_sub(step).max(16);
            self.cooldown_frames = 3;
        } else if self.smoothed_gi_gpu_ms < target * 0.85 && self.current_probe_budget < ceiling {
            let step = ((self.current_probe_budget as f32 * 0.08).ceil() as u32).clamp(4, 12);
            self.current_probe_budget = (self.current_probe_budget + step).min(ceiling);
            self.cooldown_frames = 3;
        }
        self.current_probe_budget = self.current_probe_budget.clamp(16, ceiling);
        self.current_probe_budget
    }
}

#[derive(Debug, Clone, Copy)]
pub struct TrackedLightSnapshot {
    pub id_hash: u64,
    pub pos: Vec3,
    pub range: f32,
    pub color: Vec3,
    pub intensity: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct TrackedObjectSnapshot {
    pub id_hash: u64,
    pub center: Vec3,
    pub half_extents: Vec3,
    pub emissive: Vec3,
}

/// Localized dynamic invalidation tracker (`WS13`) detecting light toggle/color/intensity/move,
/// dynamic object/door motion, geometry additions/removals, emissive material mutations, and HDRI swaps.
#[derive(Debug, Clone, Default)]
pub struct DynamicGiInvalidationTracker {
    prev_lights: Vec<TrackedLightSnapshot>,
    prev_objects: Vec<TrackedObjectSnapshot>,
    prev_hdri_sig: u64,
    initialized: bool,
}

impl DynamicGiInvalidationTracker {
    pub fn reset(&mut self) {
        self.prev_lights.clear();
        self.prev_objects.clear();
        self.prev_hdri_sig = 0;
        self.initialized = false;
    }

    pub fn diff_frame(
        &mut self,
        lights: &[TrackedLightSnapshot],
        objects: &[TrackedObjectSnapshot],
        hdri_sig: u64,
    ) -> (Vec<GpuGiDirtyRegion>, bool) {
        let mut dirty = Vec::new();
        let mut global_hdri_dirty = false;

        if !self.initialized {
            self.prev_lights = lights.to_vec();
            self.prev_objects = objects.to_vec();
            self.prev_hdri_sig = hdri_sig;
            self.initialized = true;
            return (dirty, false);
        }

        if hdri_sig != self.prev_hdri_sig {
            global_hdri_dirty = true;
            self.prev_hdri_sig = hdri_sig;
        }

        let push_region = |out: &mut Vec<GpuGiDirtyRegion>, min: Vec3, max: Vec3, reason: GiInvalidationReason, strength: f32| {
            if out.len() < MAX_DIRTY_REGIONS {
                out.push(GpuGiDirtyRegion {
                    bmin_reason: [min.x, min.y, min.z, f32::from_bits(reason as u32)],
                    bmax_strength: [max.x, max.y, max.z, strength.clamp(0.1, 1.0)],
                });
            } else if let Some(last) = out.last_mut() {
                // Merge overflow into last region rather than triggering a global wipe!
                last.bmin_reason[0] = last.bmin_reason[0].min(min.x);
                last.bmin_reason[1] = last.bmin_reason[1].min(min.y);
                last.bmin_reason[2] = last.bmin_reason[2].min(min.z);
                last.bmax_strength[0] = last.bmax_strength[0].max(max.x);
                last.bmax_strength[1] = last.bmax_strength[1].max(max.y);
                last.bmax_strength[2] = last.bmax_strength[2].max(max.z);
                last.bmax_strength[3] = last.bmax_strength[3].max(strength);
            }
        };

        // Preserve input order for stable dirty-region merging. Avoid two quadratic
        // scans when thousands of local lights are tracked.
        let mut previous = std::collections::HashMap::with_capacity(self.prev_lights.len());
        for light in &self.prev_lights {
            previous.entry(light.id_hash).or_insert(light);
        }
        let current: std::collections::HashSet<_> = lights.iter().map(|l| l.id_hash).collect();
        // 1. Check added / modified lights
        for cur in lights {
            if let Some(prev) = previous.get(&cur.id_hash) {
                let moved = cur.pos.distance(prev.pos) > 0.08;
                let int_delta = (cur.intensity - prev.intensity).abs() > prev.intensity.abs().max(0.1) * 0.08;
                let col_delta = (cur.color - prev.color).length() > 0.06;
                if moved || int_delta || col_delta {
                    let r = cur.range.max(prev.range).clamp(1.5, 28.0);
                    let bmin = cur.pos.min(prev.pos) - Vec3::splat(r);
                    let bmax = cur.pos.max(prev.pos) + Vec3::splat(r);
                    let reason = if int_delta {
                        GiInvalidationReason::LightToggleOrIntensity
                    } else {
                        GiInvalidationReason::LightColorOrMove
                    };
                    push_region(&mut dirty, bmin, bmax, reason, if cur.intensity <= 0.0 { 1.0 } else { 0.85 });
                }
            } else {
                let r = cur.range.clamp(1.5, 28.0);
                push_region(
                    &mut dirty,
                    cur.pos - Vec3::splat(r),
                    cur.pos + Vec3::splat(r),
                    GiInvalidationReason::LightToggleOrIntensity,
                    0.95,
                );
            }
        }
        // Check turned-off / removed lights
        for prev in &self.prev_lights {
            if !current.contains(&prev.id_hash) {
                let r = prev.range.clamp(1.5, 28.0);
                push_region(
                    &mut dirty,
                    prev.pos - Vec3::splat(r),
                    prev.pos + Vec3::splat(r),
                    GiInvalidationReason::LightToggleOrIntensity,
                    1.0,
                );
            }
        }

        // 2. Check moved objects / doors / emissive mutations / destroyed geometry (`O(N)` hash lookup)
        let prev_obj_map: std::collections::HashMap<u64, TrackedObjectSnapshot> =
            self.prev_objects.iter().map(|p| (p.id_hash, *p)).collect();
        let cur_obj_ids: std::collections::HashSet<u64> =
            objects.iter().map(|c| c.id_hash).collect();
        for cur in objects {
            if let Some(prev) = prev_obj_map.get(&cur.id_hash) {
                let moved = cur.center.distance(prev.center) > 0.04
                    || (cur.half_extents - prev.half_extents).length() > 0.04;
                let emiss_changed = (cur.emissive - prev.emissive).length() > 0.08;
                if moved || emiss_changed {
                    let pad = if emiss_changed { 8.0 } else { 3.5 };
                    let bmin = (cur.center - cur.half_extents).min(prev.center - prev.half_extents)
                        - Vec3::splat(pad);
                    let bmax = (cur.center + cur.half_extents).max(prev.center + prev.half_extents)
                        + Vec3::splat(pad);
                    let reason = if emiss_changed {
                        GiInvalidationReason::EmissiveMaterialChange
                    } else {
                        GiInvalidationReason::ObjectOrDoorMove
                    };
                    push_region(&mut dirty, bmin, bmax, reason, 0.85);
                }
            } else {
                let pad = if cur.emissive.length() > 0.05 { 8.0 } else { 3.5 };
                push_region(
                    &mut dirty,
                    cur.center - cur.half_extents - Vec3::splat(pad),
                    cur.center + cur.half_extents + Vec3::splat(pad),
                    GiInvalidationReason::GeometryChange,
                    0.90,
                );
            }
        }
        for prev in &self.prev_objects {
            if !cur_obj_ids.contains(&prev.id_hash) {
                push_region(
                    &mut dirty,
                    prev.center - prev.half_extents - Vec3::splat(3.5),
                    prev.center + prev.half_extents + Vec3::splat(3.5),
                    GiInvalidationReason::GeometryChange,
                    0.90,
                );
            }
        }

        self.prev_lights.clear();
        self.prev_lights.extend_from_slice(lights);
        self.prev_objects.clear();
        self.prev_objects.extend_from_slice(objects);

        (dirty, global_hdri_dirty)
    }
}

/// Master DragonGI runtime controller coordinating toroidal clipmaps (`WS08`), multi-volume OBBs (`WS09`),
/// adaptive scheduling (`WS10`), local invalidation (`WS13`), and non-RTX fallback (`WS15`).
#[derive(Debug, Clone)]
pub struct DragonGiController {
    pub clipmaps: [ToroidalClipmapLevel; 3],
    pub scheduler: AdaptiveGiSchedulerController,
    pub invalidation: DynamicGiInvalidationTracker,
    pub frame_generation: u32,
    pub last_telemetry: DragonGiTelemetrySnapshot,
    /// Persistent CPU probe mirror used by the non-RTX fallback (`WS15`) and deterministic unit tests.
    pub cpu_probes: Vec<GpuDragonGiProbe>,
}

impl Default for DragonGiController {
    fn default() -> Self {
        Self::new()
    }
}

impl DragonGiController {
    pub fn new() -> Self {
        Self {
            clipmaps: [
                ToroidalClipmapLevel::new(1.5),
                ToroidalClipmapLevel::new(4.5),
                ToroidalClipmapLevel::new(14.0),
            ],
            scheduler: AdaptiveGiSchedulerController::default(),
            invalidation: DynamicGiInvalidationTracker::default(),
            frame_generation: 0,
            last_telemetry: DragonGiTelemetrySnapshot::default(),
            cpu_probes: vec![GpuDragonGiProbe::uninitialized(); MAX_TOTAL_GI_PROBES],
        }
    }

    pub fn reset_all(&mut self) {
        for c in &mut self.clipmaps {
            c.initialized = false;
        }
        self.invalidation.reset();
        self.frame_generation = 0;
        self.cpu_probes.fill(GpuDragonGiProbe::uninitialized());
    }

    /// Builds the per-frame `GpuDragonGiHeader` containing up to 8 sorted/active GI volumes
    /// (authored priority OBBs + 3 camera-centered toroidal clipmaps) and up to 16 localized dirty regions.
    #[allow(clippy::too_many_arguments)]
    pub fn build_frame_header(
        &mut self,
        settings: &DragonGiSettings,
        cam_pos: Vec3,
        cam_fwd: Vec3,
        lights: &[TrackedLightSnapshot],
        dynamic_objects: &[TrackedObjectSnapshot],
        hdri_sig: u64,
        measured_gi_gpu_ms: Option<f32>,
        rays_per_probe: u32,
        debug_view_mode: u32,
    ) -> GpuDragonGiHeader {
        self.frame_generation = self.frame_generation.wrapping_add(1).max(1);
        let focus = cam_pos + cam_fwd.normalize_or_zero() * (settings.near_spacing_m * 1.5);

        let mut volumes = [GpuGiVolumeDesc::zeroed(); MAX_GI_VOLUMES];
        let mut vol_count = 0usize;
        let mut scrolled_probes = 0u32;

        // 1. Camera-centered 3-level toroidal clipmaps (`WS08`): slots 0, 1, 2
        if settings.clipmaps_enabled {
            let spacings = [
                settings.near_spacing_m.clamp(0.5, 8.0),
                settings.mid_spacing_m.clamp(1.5, 24.0),
                settings.far_spacing_m.clamp(4.0, 64.0),
            ];
            let clip_priorities = [0i32, -10, -20];
            for lvl in 0..3 {
                scrolled_probes += self.clipmaps[lvl].update_camera(focus, spacings[lvl]);
                let origin = self.clipmaps[lvl].world_origin();
                let anchor = self.clipmaps[lvl].anchor_cell;
                let s = self.clipmaps[lvl].spacing;
                let prio_bits = ((clip_priorities[lvl] + 1024).clamp(0, 4095) as u32) << 8;
                let flags_u = 1u32 | prio_bits; // bit0=enabled, bit1=0 (toroidal clipmap)
                let half_ext = Vec3::new(
                    (DRAGON_GI_GRID_X as f32 - 1.0) * 0.5 * s,
                    (DRAGON_GI_GRID_Y as f32 - 1.0) * 0.5 * s,
                    (DRAGON_GI_GRID_Z as f32 - 1.0) * 0.5 * s,
                );
                volumes[vol_count] = GpuGiVolumeDesc {
                    origin_or_center: [origin.x, origin.y, origin.z, s * 1.15],
                    spacing_and_flags: [s, s, s, f32::from_bits(flags_u)],
                    anchor_and_base: [anchor.x, anchor.y, anchor.z, (vol_count * PROBES_PER_VOLUME) as i32],
                    obb_axis_x: [1.0, 0.0, 0.0, half_ext.x],
                    obb_axis_y: [0.0, 1.0, 0.0, half_ext.y],
                    obb_axis_z: [0.0, 0.0, 1.0, half_ext.z],
                };
                vol_count += 1;
            }
        }

        // 2. Authored OBB Multi-Volumes (`WS09`): sorted by descending priority, up to remaining slots (`<= 8` total)
        let mut authored_indices: Vec<usize> = settings
            .authored_volumes
            .iter()
            .enumerate()
            .filter(|(_, v)| v.enabled)
            .map(|(i, _)| i)
            .collect();
        authored_indices.sort_by_key(|&i| std::cmp::Reverse(settings.authored_volumes[i].priority));

        for idx in authored_indices {
            if vol_count >= MAX_GI_VOLUMES {
                break;
            }
            let av = &settings.authored_volumes[idx];
            let rot = Mat3::from_quat(av.rotation_quat());
            let he = Vec3::from_array(av.half_extents).max(Vec3::splat(0.5));
            let spacing = Vec3::new(
                (2.0 * he.x) / (DRAGON_GI_GRID_X as f32 - 1.0),
                (2.0 * he.y) / (DRAGON_GI_GRID_Y as f32 - 1.0),
                (2.0 * he.z) / (DRAGON_GI_GRID_Z as f32 - 1.0),
            );
            let prio_bits = ((av.priority + 1024).clamp(0, 4095) as u32) << 8;
            let flags_u = 1u32 | 2u32 | prio_bits; // bit0=enabled, bit1=1 (authored OBB)
            let tag_seed = (idx as i32 + 1) * 1009;
            volumes[vol_count] = GpuGiVolumeDesc {
                origin_or_center: [
                    av.center[0],
                    av.center[1],
                    av.center[2],
                    av.blend_distance_m.clamp(0.1, he.min_element()),
                ],
                spacing_and_flags: [spacing.x, spacing.y, spacing.z, f32::from_bits(flags_u)],
                anchor_and_base: [tag_seed, 0, 0, (vol_count * PROBES_PER_VOLUME) as i32],
                obb_axis_x: [rot.x_axis.x, rot.x_axis.y, rot.x_axis.z, he.x],
                obb_axis_y: [rot.y_axis.x, rot.y_axis.y, rot.y_axis.z, he.y],
                obb_axis_z: [rot.z_axis.x, rot.z_axis.y, rot.z_axis.z, he.z],
            };
            vol_count += 1;
        }

        let total_probes = (vol_count * PROBES_PER_VOLUME) as u32;
        let budget = self
            .scheduler
            .step(settings, measured_gi_gpu_ms, total_probes);

        let (dirty_vec, global_hdri_dirty) =
            self.invalidation.diff_frame(lights, dynamic_objects, hdri_sig);
        let mut dirty_regions = [GpuGiDirtyRegion::zeroed(); MAX_DIRTY_REGIONS];
        let dirty_count = dirty_vec.len().min(MAX_DIRTY_REGIONS);
        dirty_regions[..dirty_count].copy_from_slice(&dirty_vec[..dirty_count]);

        let mut feat_flags = 0u32;
        if settings.relocation_enabled {
            feat_flags |= 1 << 0;
        }
        if settings.classification_enabled {
            feat_flags |= 1 << 1;
        }
        if settings.radiance_cache_enabled {
            feat_flags |= 1 << 2;
        }
        if global_hdri_dirty {
            feat_flags |= 1 << 3;
        }
        if settings.adaptive_scheduler_enabled {
            feat_flags |= 1 << 4;
        }
        if settings.anti_leak_visibility_enabled {
            feat_flags |= 1 << 5;
        }

        self.last_telemetry.active_volumes = vol_count as u32;
        self.last_telemetry.total_resident_probes = total_probes;
        self.last_telemetry.probe_budget_this_frame = budget;
        self.last_telemetry.dirty_regions_this_frame = dirty_count as u32;
        self.last_telemetry.toroidal_scrolled_probes = scrolled_probes;
        self.last_telemetry.smoothed_gi_gpu_ms = self.scheduler.smoothed_gi_gpu_ms;

        GpuDragonGiHeader {
            counts: [
                vol_count as u32,
                budget,
                rays_per_probe.clamp(16, 64),
                dirty_count as u32,
            ],
            params0: [
                settings.normal_bias.clamp(0.0, 1.0),
                settings.view_bias.clamp(0.0, 1.0),
                settings.hysteresis.clamp(0.0, 0.97),
                settings.multi_bounce_count.clamp(1, 4) as f32,
            ],
            flags_frame: [
                feat_flags,
                self.frame_generation,
                settings.radiance_cache_max_age_frames.clamp(4, 512),
                debug_view_mode,
            ],
            rc_and_cam: [
                settings.radiance_cache_cell_base_m.clamp(0.15, 4.0),
                cam_pos.x,
                cam_pos.y,
                cam_pos.z,
            ],
            cam_fwd_dist: [
                cam_fwd.x,
                cam_fwd.y,
                cam_fwd.z,
                (settings.far_spacing_m * 2.5).clamp(24.0, 120.0),
            ],
            volumes,
            dirty_regions,
        }
    }

    /// Reference CPU / Non-RTX Fallback solver (`WS15`, and exact CPU oracle for `WS05–WS13` validation tests).
    /// Updates `self.cpu_probes` using the exact same toroidal addressing, relocation, classification,
    /// priority budget scheduling, localized invalidation, and multi-bounce Chebyshev feedback as the GPU kernels!
    pub fn step_cpu_fallback(
        &mut self,
        header: &GpuDragonGiHeader,
        boxes: &[DdgiSceneBox],
        local_lights: &[TrackedLightSnapshot],
        sun_dir: Vec3,
        sun_radiance: Vec3,
        sky_radiance: Vec3,
    ) {
        let vol_count = (header.counts[0] as usize).min(MAX_GI_VOLUMES);
        let budget = header.counts[1] as usize;
        let dirty_count = (header.counts[3] as usize).min(MAX_DIRTY_REGIONS);
        let reloc_on = (header.flags_frame[0] & 1) != 0;
        let classify_on = (header.flags_frame[0] & 2) != 0;
        let global_dirty = (header.flags_frame[0] & 8) != 0;
        let cam_pos = Vec3::new(header.rc_and_cam[1], header.rc_and_cam[2], header.rc_and_cam[3]);
        let bounces = (header.params0[3].round() as u32).clamp(1, 4);

        // 1. Toroidal scroll detection, localized dirty-AABB invalidation & priority scoring
        let mut candidates: Vec<(f32, usize, usize, [usize; 3])> = Vec::with_capacity(vol_count * PROBES_PER_VOLUME);
        let mut active_c = 0u32;
        let mut reloc_c = 0u32;
        let mut inside_c = 0u32;
        let mut inact_c = 0u32;
        let mut inv_c = 0u32;
        let mut pend_c = 0u32;
        let mut high_c = 0u32;
        let mut low_c = 0u32;
        let mut rays_saved = 0u32;

        for v_idx in 0..vol_count {
            let vol = &header.volumes[v_idx];
            let base = vol.anchor_and_base[3] as usize;
            let spacing = Vec3::new(
                vol.spacing_and_flags[0],
                vol.spacing_and_flags[1],
                vol.spacing_and_flags[2],
            );
            for lz in 0..DRAGON_GI_GRID_Z {
                for ly in 0..DRAGON_GI_GRID_Y {
                    for lx in 0..DRAGON_GI_GRID_X {
                        let (slot, cell_tag, base_pos) =
                            volume_logical_to_slot_and_world(vol, [lx, ly, lz]);
                        let p_idx = base + slot;
                        let probe = &mut self.cpu_probes[p_idx];

                        // Toroidal scroll wrap check (`WS08`)
                        if probe.state_meta[3] != cell_tag {
                            *probe = GpuDragonGiProbe::uninitialized();
                            probe.state_meta[3] = cell_tag;
                            probe.state_meta[2] = GiInvalidationReason::ToroidalScroll as u32;
                        } else if global_dirty {
                            probe.state_meta[0] = DragonGiProbeClass::RecentlyInvalidated as u32;
                            probe.state_meta[2] = (GiInvalidationReason::HdriEnvironmentChange as u32) | (6 << 8);
                        }

                        let world_p = base_pos + Vec3::from_slice(&probe.reloc_conf[0..3]);
                        let influence_r = spacing.max_element() * 1.75;

                        // Localized dirty-AABB check (`WS13`)
                        for d_i in 0..dirty_count {
                            let dr = &header.dirty_regions[d_i];
                            let bmin = Vec3::from_slice(&dr.bmin_reason[0..3]) - Vec3::splat(influence_r);
                            let bmax = Vec3::from_slice(&dr.bmax_strength[0..3]) + Vec3::splat(influence_r);
                            if world_p.cmpge(bmin).all() && world_p.cmple(bmax).all() {
                                let reason_u = dr.bmin_reason[3].to_bits();
                                probe.state_meta[0] = DragonGiProbeClass::RecentlyInvalidated as u32;
                                // Removed lights must not re-enter the next bounce through stale history.
                                if reason_u == GiInvalidationReason::LightToggleOrIntensity as u32
                                    && dr.bmax_strength[3] >= 1.0
                                {
                                    probe.reloc_conf[3] = 0.0;
                                }
                                probe.state_meta[2] = (reason_u & 0xFF) | (6 << 8);
                                break;
                            }
                        }

                        // Increment age
                        let reason_byte = probe.state_meta[2] & 0xFF;
                        let reactive = (probe.state_meta[2] >> 8) & 0xFF;
                        let age = ((probe.state_meta[2] >> 16) + 1).min(4095);
                        probe.state_meta[2] = reason_byte | (reactive << 8) | (age << 16);

                        let cls = probe.state_meta[0];
                        let conf = probe.reloc_conf[3];

                        // Classification skip check (`WS07`): skip InsideGeometry / Inactive except periodic reactivation probe!
                        if classify_on
                            && (cls == DragonGiProbeClass::InsideGeometry as u32
                                || cls == DragonGiProbeClass::Inactive as u32)
                            && reactive == 0
                            && ((p_idx as u32 + header.flags_frame[1]) & 15) != 0
                        {
                            probe.state_meta[1] = DragonGiPriorityTier::Skip as u32;
                            rays_saved += header.counts[2];
                            if cls == DragonGiProbeClass::InsideGeometry as u32 {
                                inside_c += 1;
                            } else {
                                inact_c += 1;
                            }
                            continue;
                        }

                        // Priority score (`WS10`): distance, confidence deficit, invalidation, temporal error, age
                        let dist = world_p.distance(cam_pos);
                        let near_w = 1.0 / (1.0 + dist * 0.08);
                        let uninit_boost = if conf < 0.05 { 100.0 } else { (1.0 - conf) * 8.0 };
                        let invalid_boost = if cls == DragonGiProbeClass::RecentlyInvalidated as u32 || reactive > 0 {
                            40.0
                        } else {
                            0.0
                        };
                        let temp_err = probe.irrad.iter().map(|f| f[3]).fold(0.0f32, f32::max);
                        let score = uninit_boost + invalid_boost + near_w * 6.0 + temp_err * 4.0 + (age as f32) * 0.35;

                        let tier = if score >= 12.0 {
                            high_c += 1;
                            DragonGiPriorityTier::HighPriority
                        } else {
                            low_c += 1;
                            DragonGiPriorityTier::LowPriority
                        };
                        probe.state_meta[1] = tier as u32;

                        match cls {
                            x if x == DragonGiProbeClass::PendingUpdate as u32 => pend_c += 1,
                            x if x == DragonGiProbeClass::Relocated as u32 => reloc_c += 1,
                            x if x == DragonGiProbeClass::InsideGeometry as u32 => inside_c += 1,
                            x if x == DragonGiProbeClass::Inactive as u32 => inact_c += 1,
                            x if x == DragonGiProbeClass::RecentlyInvalidated as u32 => inv_c += 1,
                            _ => active_c += 1,
                        }

                        candidates.push((score, p_idx, v_idx, [lx, ly, lz]));
                    }
                }
            }
        }

        candidates.sort_by(|a, b| b.0.total_cmp(&a.0));
        let selected_count = candidates.len().min(budget);
        let prev_probes = self.cpu_probes.clone();

        // 24 spherical Fibonacci directions for CPU/non-RTX fallback
        let mut dirs = [Vec3::ZERO; 24];
        let golden = std::f32::consts::PI * (3.0 - 5.0_f32.sqrt());
        for (i, slot) in dirs.iter_mut().enumerate() {
            let y = 1.0 - ((i as f32 + 0.5) / 24.0) * 2.0;
            let r = (1.0 - y * y).max(0.0).sqrt();
            let phi = golden * i as f32;
            *slot = Vec3::new(phi.cos() * r, y, phi.sin() * r);
        }

        let sun_n = sun_dir.normalize_or_zero();
        let max_ray_d = header.cam_fwd_dist[3].max(16.0);

        for &(_score, p_idx, v_idx, logical_xyz) in &candidates[..selected_count] {
            let vol = &header.volumes[v_idx];
            let spacing = Vec3::new(
                vol.spacing_and_flags[0],
                vol.spacing_and_flags[1],
                vol.spacing_and_flags[2],
            );
            let (_slot, cell_tag, base_pos) = volume_logical_to_slot_and_world(vol, logical_xyz);

            // Step A: Relocation (`WS06`) against solid AABBs + proximity clearance
            let mut reloc = Vec3::from_slice(&prev_probes[p_idx].reloc_conf[0..3]);
            let mut embedded = false;
            if reloc_on {
                let max_off = spacing * 0.45;
                let min_clear = spacing.min_element() * 0.22;
                let mut push = Vec3::ZERO;
                for b in boxes {
                    let p_test = base_pos + reloc;
                    let rel = p_test - b.center;
                    let pen = b.half_extents - rel.abs();
                    if pen.x > 0.0 && pen.y > 0.0 && pen.z > 0.0 {
                        // Inside solid box -> push out along minimum penetration axis
                        if pen.x <= pen.y && pen.x <= pen.z {
                            let sgn = if rel.x >= 0.0 { 1.0 } else { -1.0 };
                            push.x += sgn * (pen.x + min_clear);
                        } else if pen.y <= pen.z {
                            let sgn = if rel.y >= 0.0 { 1.0 } else { -1.0 };
                            push.y += sgn * (pen.y + min_clear);
                        } else {
                            let sgn = if rel.z >= 0.0 { 1.0 } else { -1.0 };
                            push.z += sgn * (pen.z + min_clear);
                        }
                    } else {
                        // Outside box, but check if closer than `min_clear` to thin wall surface!
                        let closest = p_test.clamp(b.center - b.half_extents, b.center + b.half_extents);
                        let diff = p_test - closest;
                        let d = diff.length();
                        if d > 1e-4 && d < min_clear {
                            push += (diff / d) * (min_clear - d);
                        }
                    }
                }
                reloc = (reloc + push).clamp(-max_off, max_off);
                // Re-verify whether still trapped inside solid geometry after clamped relocation
                let final_p = base_pos + reloc;
                for b in boxes {
                    let pen = b.half_extents - (final_p - b.center).abs();
                    if pen.x > 0.02 && pen.y > 0.02 && pen.z > 0.02 {
                        embedded = true;
                        break;
                    }
                }
            } else {
                reloc = Vec3::ZERO;
            }

            let probe_out = &mut self.cpu_probes[p_idx];
            probe_out.state_meta[3] = cell_tag;
            if embedded && classify_on {
                probe_out.reloc_conf = [reloc.x, reloc.y, reloc.z, 0.0]; // zero confidence -> never leaks!
                probe_out.state_meta[0] = DragonGiProbeClass::InsideGeometry as u32;
                probe_out.state_meta[2] = GiInvalidationReason::EmbeddedBackface as u32;
                continue;
            }

            let ro = base_pos + reloc;
            let mut irr_acc = [Vec3::ZERO; 6];
            let mut d_acc = [0.0f32; 6];
            let mut d2_acc = [0.0f32; 6];
            let mut min_d = [max_ray_d; 6];
            let mut w_acc = [0.0f32; 6];
            let mut any_hit = false;

            for &rd in &dirs {
                let mut best_t = max_ray_d;
                let mut hit_box: Option<(DdgiSceneBox, Vec3)> = None;
                for &b in boxes {
                    if let Some((t, n_hit)) =
                        cpu_ray_aabb_hit(ro, rd, b.center - b.half_extents, b.center + b.half_extents)
                    {
                        if t > 0.02 && t < best_t {
                            best_t = t;
                            hit_box = Some((b, n_hit));
                        }
                    }
                }

                let rad = if let Some((b, n_hit)) = hit_box {
                    any_hit = true;
                    let hit_p = ro + rd * best_t;
                    // Sun shadow check against boxes
                    let mut sun_vis = 1.0f32;
                    let ndl_sun = n_hit.dot(sun_n).max(0.0);
                    if ndl_sun > 0.0 && sun_radiance.max_element() > 1e-4 {
                        for &occ in boxes {
                            if let Some((st, _)) = cpu_ray_aabb_hit(
                                hit_p + n_hit * 0.03,
                                sun_n,
                                occ.center - occ.half_extents,
                                occ.center + occ.half_extents,
                            ) {
                                if st > 0.01 && st < 64.0 {
                                    sun_vis = 0.0;
                                    break;
                                }
                            }
                        }
                    }
                    let mut direct = b.albedo * (1.0 / std::f32::consts::PI) * sun_radiance * (ndl_sun * sun_vis);

                    // Local punctual lights with shadow check against boxes (`WS12` two-room accuracy!)
                    for lg in local_lights {
                        let to_l = lg.pos - hit_p;
                        let dist_sq = to_l.length_squared();
                        let dist = dist_sq.sqrt().max(0.05);
                        if dist < lg.range {
                            let ldir = to_l / dist;
                            let ndl = n_hit.dot(ldir).max(0.0);
                            if ndl > 0.0 {
                                let mut l_vis = 1.0f32;
                                for &occ in boxes {
                                    if let Some((lt, _)) = cpu_ray_aabb_hit(
                                        hit_p + n_hit * 0.03,
                                        ldir,
                                        occ.center - occ.half_extents,
                                        occ.center + occ.half_extents,
                                    ) {
                                        if lt > 0.01 && lt < dist - 0.04 {
                                            l_vis = 0.0;
                                            break;
                                        }
                                    }
                                }
                                if l_vis > 0.0 {
                                    let ratio2 = (dist / lg.range.max(0.1)).powi(2);
                                    let win = (1.0 - ratio2 * ratio2).clamp(0.0, 1.0).powi(2);
                                    let att = win / (dist_sq + 0.04);
                                    direct += b.albedo * (1.0 / std::f32::consts::PI) * lg.color * (lg.intensity * att * ndl);
                                }
                            }
                        }
                    }

                    // Physical multi-bounce feedback (`WS11`): strictly energy-conserving (`albedo <= 0.88`, 1/PI Lambertian)!
                    let mut multi_b = Vec3::ZERO;
                    if bounces >= 2 {
                        let prev_irr = sample_cpu_hierarchy(header, &prev_probes, hit_p, n_hit, -rd);
                        let safe_albedo = b.albedo.clamp(Vec3::ZERO, Vec3::splat(0.88));
                        multi_b = safe_albedo * (1.0 / std::f32::consts::PI) * prev_irr;
                    }
                    direct + b.emissive + multi_b
                } else if rd.y > 0.0 {
                    sky_radiance * (0.4 + 0.6 * rd.y)
                } else {
                    sky_radiance * 0.12
                };

                let axes = [
                    (0, rd.x.max(0.0)),
                    (1, (-rd.x).max(0.0)),
                    (2, rd.y.max(0.0)),
                    (3, (-rd.y).max(0.0)),
                    (4, rd.z.max(0.0)),
                    (5, (-rd.z).max(0.0)),
                ];
                for (ax, w) in axes {
                    if w > 1e-4 {
                        // Cosine-weighted irradiance integral normalization (`PI` over hemisphere average)
                        irr_acc[ax] += rad * (w * std::f32::consts::PI);
                        d_acc[ax] += best_t * w;
                        d2_acc[ax] += (best_t * best_t) * w;
                        if w > 0.35 {
                            min_d[ax] = min_d[ax].min(best_t);
                        }
                        w_acc[ax] += w;
                    }
                }
            }

            let prev_conf = prev_probes[p_idx].reloc_conf[3];
            let reason_byte = prev_probes[p_idx].state_meta[2] & 0xFF;
            let reactive = ((prev_probes[p_idx].state_meta[2] >> 8) & 0xFF).saturating_sub(1);
            let eff_hyst = if prev_conf < 0.05 {
                0.0
            } else if reactive > 0 {
                0.20
            } else {
                header.params0[2].clamp(0.0, 0.96)
            };
            let alpha = 1.0 - eff_hyst;

            for ax in 0..6 {
                if w_acc[ax] > 1e-4 {
                    let new_irr = irr_acc[ax] / w_acc[ax];
                    let new_d = d_acc[ax] / w_acc[ax];
                    let new_d2 = d2_acc[ax] / w_acc[ax];
                    let old_irr = Vec3::from_slice(&prev_probes[p_idx].irrad[ax][0..3]);
                    let blended = if prev_conf < 0.05 {
                        new_irr
                    } else {
                        old_irr.lerp(new_irr, alpha)
                    };
                    let err = (new_irr - old_irr).length();
                    probe_out.irrad[ax] = [blended.x, blended.y, blended.z, err];

                    let old_m = prev_probes[p_idx].moments[ax];
                    let bd = if prev_conf < 0.05 { new_d } else { old_m[0] + (new_d - old_m[0]) * alpha };
                    let bd2 = if prev_conf < 0.05 { new_d2 } else { old_m[1] + (new_d2 - old_m[1]) * alpha };
                    let bmin_d = if prev_conf < 0.05 || reactive > 0 {
                        min_d[ax]
                    } else {
                        old_m[2] + (min_d[ax] - old_m[2]) * alpha.max(0.35)
                    };
                    probe_out.moments[ax] = [bd, bd2, bmin_d, 0.0];
                }
            }

            let new_conf = (prev_conf + 0.34).clamp(0.34, 1.0);
            probe_out.reloc_conf = [reloc.x, reloc.y, reloc.z, new_conf];
            let max_irr = probe_out
                .irrad
                .iter()
                .map(|c| c[0].max(c[1]).max(c[2]))
                .fold(0.0f32, f32::max);
            let new_cls = if !any_hit && max_irr < 1e-5 && classify_on {
                DragonGiProbeClass::Inactive
            } else if reloc.length() > 0.02 {
                DragonGiProbeClass::Relocated
            } else {
                DragonGiProbeClass::Active
            };
            probe_out.state_meta[0] = new_cls as u32;
            probe_out.state_meta[2] = reason_byte | (reactive << 8); // age reset to 0!
        }

        self.last_telemetry.active_probes = active_c;
        self.last_telemetry.relocated_probes = reloc_c;
        self.last_telemetry.inside_geometry_probes = inside_c;
        self.last_telemetry.inactive_probes = inact_c;
        self.last_telemetry.recently_invalidated_probes = inv_c;
        self.last_telemetry.pending_update_probes = pend_c;
        self.last_telemetry.high_priority_probes = high_c;
        self.last_telemetry.low_priority_probes = low_c;
        self.last_telemetry.scheduled_probes_this_frame = selected_count as u32;
        self.last_telemetry.probe_rays_traced = (selected_count as u32) * 24;
        self.last_telemetry.probe_rays_saved_by_classification = rays_saved;
    }

    /// Evaluates blended multi-volume / multi-clipmap irradiance at `world_pos` (`WS05`, `WS08`, `WS09`, `WS12`).
    pub fn sample_cpu_irradiance(&self, header: &GpuDragonGiHeader, world_pos: Vec3, normal: Vec3, view_dir: Vec3) -> Vec3 {
        sample_cpu_hierarchy(header, &self.cpu_probes, world_pos, normal, view_dir)
    }
}

/// Maps logical volume cell `[lx, ly, lz]` (`0..8, 0..4, 0..8`) to `(physical_slot_0..255, cell_tag, world_base_pos)`.
pub fn volume_logical_to_slot_and_world(vol: &GpuGiVolumeDesc, l: [usize; 3]) -> (usize, u32, Vec3) {
    let flags = vol.spacing_and_flags[3].to_bits();
    let is_obb = (flags & 2) != 0;
    let spacing = Vec3::new(
        vol.spacing_and_flags[0],
        vol.spacing_and_flags[1],
        vol.spacing_and_flags[2],
    );
    if is_obb {
        let slot = (l[2] * DRAGON_GI_GRID_Y + l[1]) * DRAGON_GI_GRID_X + l[0];
        let center = Vec3::from_slice(&vol.origin_or_center[0..3]);
        let ax = Vec3::from_slice(&vol.obb_axis_x[0..3]);
        let ay = Vec3::from_slice(&vol.obb_axis_y[0..3]);
        let az = Vec3::from_slice(&vol.obb_axis_z[0..3]);
        let he = Vec3::new(vol.obb_axis_x[3], vol.obb_axis_y[3], vol.obb_axis_z[3]);
        let local_off = Vec3::new(
            -he.x + l[0] as f32 * spacing.x,
            -he.y + l[1] as f32 * spacing.y,
            -he.z + l[2] as f32 * spacing.z,
        );
        let wp = center + ax * local_off.x + ay * local_off.y + az * local_off.z;
        let tag = pcg_hash_u32(
            (vol.anchor_and_base[0] as u32)
                .wrapping_mul(73_856_093)
                .wrapping_add((slot as u32).wrapping_mul(19_349_663).wrapping_add(17)),
        )
        .max(1);
        (slot, tag, wp)
    } else {
        let wx = vol.anchor_and_base[0] + l[0] as i32;
        let wy = vol.anchor_and_base[1] + l[1] as i32;
        let wz = vol.anchor_and_base[2] + l[2] as i32;
        let tx = wx.rem_euclid(DRAGON_GI_GRID_X as i32) as usize;
        let ty = wy.rem_euclid(DRAGON_GI_GRID_Y as i32) as usize;
        let tz = wz.rem_euclid(DRAGON_GI_GRID_Z as i32) as usize;
        let slot = (tz * DRAGON_GI_GRID_Y + ty) * DRAGON_GI_GRID_X + tx;
        let wp = Vec3::new(
            wx as f32 * spacing.x,
            wy as f32 * spacing.y,
            wz as f32 * spacing.z,
        );
        let h = (wx as u32)
            .wrapping_mul(73856093)
            ^ (wy as u32).wrapping_mul(19349663)
            ^ (wz as u32).wrapping_mul(83492791)
            ^ ((vol.anchor_and_base[3] as u32).wrapping_mul(2654435761));
        let tag = pcg_hash_u32(h).max(1);
        (slot, tag, wp)
    }
}

#[inline]
fn pcg_hash_u32(v: u32) -> u32 {
    let state = v.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
    let word = ((state >> ((state >> 28) + 4)) ^ state).wrapping_mul(277_803_737);
    (word >> 22) ^ word
}

fn eval_single_probe_irradiance(probe: &GpuDragonGiProbe, n: Vec3) -> Vec3 {
    let d = n.normalize_or_zero();
    let n2 = d * d;
    let ix = if d.x >= 0.0 {
        Vec3::from_slice(&probe.irrad[0][0..3])
    } else {
        Vec3::from_slice(&probe.irrad[1][0..3])
    };
    let iy = if d.y >= 0.0 {
        Vec3::from_slice(&probe.irrad[2][0..3])
    } else {
        Vec3::from_slice(&probe.irrad[3][0..3])
    };
    let iz = if d.z >= 0.0 {
        Vec3::from_slice(&probe.irrad[4][0..3])
    } else {
        Vec3::from_slice(&probe.irrad[5][0..3])
    };
    ix * n2.x + iy * n2.y + iz * n2.z
}

/// Sharpened Chebyshev + `min_hit_d` thin-wall anti-leak visibility (`WS12`).
fn eval_probe_anti_leak_visibility(probe: &GpuDragonGiProbe, dir_from_probe: Vec3, dist: f32) -> f32 {
    let d = dir_from_probe.normalize_or_zero();
    let n2 = d * d;
    let mx = if d.x >= 0.0 { probe.moments[0] } else { probe.moments[1] };
    let my = if d.y >= 0.0 { probe.moments[2] } else { probe.moments[3] };
    let mz = if d.z >= 0.0 { probe.moments[4] } else { probe.moments[5] };

    let mean = mx[0] * n2.x + my[0] * n2.y + mz[0] * n2.z;
    let mean2 = mx[1] * n2.x + my[1] * n2.y + mz[1] * n2.z;
    let min_hit = mx[2] * n2.x + my[2] * n2.y + mz[2] * n2.z;

    let mut vis = 1.0f32;
    if dist > mean {
        let variance = (mean2 - mean * mean).max(0.0004);
        let gap = dist - mean;
        let cheb = variance / (variance + gap * gap);
        // 4th power crushes thin-wall tail leakage without the classic 0.02 floor leak!
        vis *= cheb * cheb * cheb * cheb;
    }
    // Hard minimum-occluder-distance guard: if a solid wall along `dir_from_probe` is strictly closer
    // than `dist`, attenuate rapidly across the wall thickness!
    if dist > min_hit + 0.06 {
        let wall_pen = ((dist - (min_hit + 0.06)) / 0.22).clamp(0.0, 1.0);
        let min_guard = 1.0 - wall_pen;
        vis *= min_guard * min_guard;
    }
    vis.clamp(0.0, 1.0)
}

/// Samples a single volume (either toroidal clipmap or authored OBB), returning `(irradiance, coverage_weight [0..1])`.
pub fn sample_cpu_single_volume(
    vol: &GpuGiVolumeDesc,
    probes: &[GpuDragonGiProbe],
    world_pos: Vec3,
    normal: Vec3,
    view_dir: Vec3,
    normal_bias_scale: f32,
    view_bias_scale: f32,
) -> (Vec3, f32) {
    let flags = vol.spacing_and_flags[3].to_bits();
    if (flags & 1) == 0 {
        return (Vec3::ZERO, 0.0);
    }
    let is_obb = (flags & 2) != 0;
    let spacing = Vec3::new(
        vol.spacing_and_flags[0],
        vol.spacing_and_flags[1],
        vol.spacing_and_flags[2],
    )
    .max(Vec3::splat(0.1));
    let min_s = spacing.min_element();
    let biased = world_pos
        + normal * (normal_bias_scale * min_s)
        + view_dir * (view_bias_scale * min_s);

    let (grid_coord, border_weight) = if is_obb {
        let center = Vec3::from_slice(&vol.origin_or_center[0..3]);
        let blend_d = vol.origin_or_center[3].max(0.1);
        let ax = Vec3::from_slice(&vol.obb_axis_x[0..3]);
        let ay = Vec3::from_slice(&vol.obb_axis_y[0..3]);
        let az = Vec3::from_slice(&vol.obb_axis_z[0..3]);
        let he = Vec3::new(vol.obb_axis_x[3], vol.obb_axis_y[3], vol.obb_axis_z[3]);
        let rel = biased - center;
        let local = Vec3::new(rel.dot(ax), rel.dot(ay), rel.dot(az));
        let margin = he - local.abs();
        if margin.min_element() <= 0.0 {
            return (Vec3::ZERO, 0.0);
        }
        let bw = (margin.min_element() / blend_d).clamp(0.0, 1.0);
        let bw_smooth = bw * bw * (3.0 - 2.0 * bw);
        let gc = (local + he) / spacing;
        (gc, bw_smooth)
    } else {
        let origin = Vec3::from_slice(&vol.origin_or_center[0..3]);
        let fade_d = vol.origin_or_center[3].max(0.1);
        let max_ext = Vec3::new(
            (DRAGON_GI_GRID_X as f32 - 1.0) * spacing.x,
            (DRAGON_GI_GRID_Y as f32 - 1.0) * spacing.y,
            (DRAGON_GI_GRID_Z as f32 - 1.0) * spacing.z,
        );
        let local = biased - origin;
        if local.x < 0.0
            || local.y < 0.0
            || local.z < 0.0
            || local.x > max_ext.x
            || local.y > max_ext.y
            || local.z > max_ext.z
        {
            return (Vec3::ZERO, 0.0);
        }
        let margin = local.min(max_ext - local).min_element();
        let bw = (margin / fade_d).clamp(0.0, 1.0);
        let bw_smooth = bw * bw * (3.0 - 2.0 * bw);
        (local / spacing, bw_smooth)
    };

    let bx = (grid_coord.x.floor() as isize).clamp(0, DRAGON_GI_GRID_X as isize - 2) as usize;
    let by = (grid_coord.y.floor() as isize).clamp(0, DRAGON_GI_GRID_Y as isize - 2) as usize;
    let bz = (grid_coord.z.floor() as isize).clamp(0, DRAGON_GI_GRID_Z as isize - 2) as usize;
    let fx = (grid_coord.x - bx as f32).clamp(0.0, 1.0);
    let fy = (grid_coord.y - by as f32).clamp(0.0, 1.0);
    let fz = (grid_coord.z - bz as f32).clamp(0.0, 1.0);

    let base_idx = vol.anchor_and_base[3] as usize;
    let mut acc = Vec3::ZERO;
    let mut w_sum = 0.0f32;

    for dz in 0..=1 {
        for dy in 0..=1 {
            for dx in 0..=1 {
                let (slot, expected_tag, probe_base_pos) =
                    volume_logical_to_slot_and_world(vol, [bx + dx, by + dy, bz + dz]);
                let probe = &probes[base_idx + slot];
                let conf = probe.reloc_conf[3];
                let cls = probe.state_meta[0];

                // WS05 strict validity & confidence gate: uninitialized, scrolled, or embedded probes NEVER leak arbitrary values!
                if conf <= 0.001
                    || probe.state_meta[3] != expected_tag
                    || cls == DragonGiProbeClass::InsideGeometry as u32
                    || cls == DragonGiProbeClass::Inactive as u32
                {
                    continue;
                }

                let trilin = (if dx == 1 { fx } else { 1.0 - fx })
                    * (if dy == 1 { fy } else { 1.0 - fy })
                    * (if dz == 1 { fz } else { 1.0 - fz });
                if trilin <= 1e-6 {
                    continue;
                }

                let probe_pos = probe_base_pos + Vec3::from_slice(&probe.reloc_conf[0..3]);
                // True unbiased receiver position for geometric plane & Chebyshev occlusion test (`WS12`)!
                let true_to_probe = probe_pos - world_pos;
                let true_dist = true_to_probe.length().max(1e-4);
                let dir_to_probe = true_to_probe / true_dist;

                // Zero-floor cubic wrap-normal geometric plane rejection (`dot <= -0.05` -> strictly 0.0!)
                let ndp = dir_to_probe.dot(normal);
                if ndp <= -0.05 {
                    continue;
                }
                let wrap = ((ndp + 0.05) / 1.05).clamp(0.0, 1.0);
                let geom_w = wrap * wrap * wrap;

                let biased_vec = biased - probe_pos;
                let biased_dist = biased_vec.length().max(1e-4);
                let vis = eval_probe_anti_leak_visibility(probe, biased_vec / biased_dist, biased_dist);

                let w = trilin * geom_w * vis * conf;
                if w > 1e-7 {
                    acc += eval_single_probe_irradiance(probe, normal) * w;
                    w_sum += w;
                }
            }
        }
    }

    if w_sum > 1e-6 {
        (acc / w_sum, border_weight)
    } else {
        (Vec3::ZERO, 0.0)
    }
}

/// Evaluates priority-ordered authored OBB GI volumes blended smoothly over the 3-level toroidal clipmap hierarchy (`WS08`, `WS09`).
pub fn sample_cpu_hierarchy(
    header: &GpuDragonGiHeader,
    probes: &[GpuDragonGiProbe],
    world_pos: Vec3,
    normal: Vec3,
    view_dir: Vec3,
) -> Vec3 {
    let vol_count = (header.counts[0] as usize).min(MAX_GI_VOLUMES);
    let nb = header.params0[0];
    let vb = header.params0[1];
    let mut accum = Vec3::ZERO;
    let mut remaining = 1.0f32;

    // 1. Authored OBB volumes first (already sorted by descending priority in `build_frame_header`)
    for i in 0..vol_count {
        let vol = &header.volumes[i];
        let is_obb = (vol.spacing_and_flags[3].to_bits() & 2) != 0;
        if !is_obb {
            continue;
        }
        let (irr, cov) = sample_cpu_single_volume(vol, probes, world_pos, normal, view_dir, nb, vb);
        if cov > 1e-4 {
            let take = remaining * cov;
            accum += irr * take;
            remaining *= 1.0 - cov;
            if remaining < 0.01 {
                return accum / (1.0 - remaining).max(1e-4);
            }
        }
    }

    // 2. Camera-centered toroidal clipmaps (`Near -> Mid -> Far`)
    for i in 0..vol_count {
        let vol = &header.volumes[i];
        let is_obb = (vol.spacing_and_flags[3].to_bits() & 2) != 0;
        if is_obb {
            continue;
        }
        let (irr, cov) = sample_cpu_single_volume(vol, probes, world_pos, normal, view_dir, nb, vb);
        if cov > 1e-4 {
            let take = remaining * cov;
            accum += irr * take;
            remaining *= 1.0 - cov;
            if remaining < 0.01 {
                break;
            }
        }
    }

    let total_cov = 1.0 - remaining;
    if total_cov > 1e-4 {
        accum / total_cov
    } else {
        Vec3::ZERO
    }
}

fn cpu_ray_aabb_hit(ro: Vec3, rd: Vec3, bmin: Vec3, bmax: Vec3) -> Option<(f32, Vec3)> {
    let inv = Vec3::new(
        if rd.x.abs() > 1e-6 { 1.0 / rd.x } else { 1e9 * rd.x.signum() },
        if rd.y.abs() > 1e-6 { 1.0 / rd.y } else { 1e9 * rd.y.signum() },
        if rd.z.abs() > 1e-6 { 1.0 / rd.z } else { 1e9 * rd.z.signum() },
    );
    let t0 = (bmin - ro) * inv;
    let t1 = (bmax - ro) * inv;
    let tmin_v = t0.min(t1);
    let tmax_v = t0.max(t1);
    let tmin = tmin_v.max_element();
    let tmax = tmax_v.min_element();
    if tmax < 0.0 || tmin > tmax || tmin <= 0.0 {
        return None;
    }
    let n = if tmin_v.x >= tmin_v.y && tmin_v.x >= tmin_v.z {
        Vec3::new(-rd.x.signum(), 0.0, 0.0)
    } else if tmin_v.y >= tmin_v.z {
        Vec3::new(0.0, -rd.y.signum(), 0.0)
    } else {
        Vec3::new(0.0, 0.0, -rd.z.signum())
    };
    Some((tmin, n))
}

// ============================================================================
// SHARED WGSL LIBRARY FOR VULKAN GPU PIPELINES (RTX + RASTER + COMPUTE)
// ============================================================================

/// Shared WGSL structs and sampling/caching functions included into `PROD_RT_WGSL`,
/// `DRAGON_GI_SCHEDULE_WGSL`, and `PROD_HDR_RESOLVE_WGSL`.
pub const DRAGON_GI_WGSL_TYPES_AND_SAMPLING: &str = r#"
const DGI_GRID_X: i32 = 8;
const DGI_GRID_Y: i32 = 4;
const DGI_GRID_Z: i32 = 8;
const DGI_PROBES_PER_VOL: u32 = 256u;
const DGI_RC_MASK: u32 = 65535u;

const DGI_CLASS_PENDING: u32 = 0u;
const DGI_CLASS_ACTIVE: u32 = 1u;
const DGI_CLASS_RELOCATED: u32 = 2u;
const DGI_CLASS_INSIDE_GEOM: u32 = 3u;
const DGI_CLASS_INACTIVE: u32 = 4u;
const DGI_CLASS_INVALIDATED: u32 = 5u;

struct GiVolumeDescGpu {
    origin_or_center: vec4<f32>,
    spacing_and_flags: vec4<f32>,
    anchor_and_base: vec4<i32>,
    obb_axis_x: vec4<f32>,
    obb_axis_y: vec4<f32>,
    obb_axis_z: vec4<f32>,
};

struct GiDirtyRegionGpu {
    bmin_reason: vec4<f32>,
    bmax_strength: vec4<f32>,
};

struct DragonGiHeaderGpu {
    counts: vec4<u32>,
    params0: vec4<f32>,
    flags_frame: vec4<u32>,
    rc_and_cam: vec4<f32>,
    cam_fwd_dist: vec4<f32>,
    volumes: array<GiVolumeDescGpu, 8>,
    dirty_regions: array<GiDirtyRegionGpu, 16>,
};

struct DragonGiScheduleGpu {
    indirect_dispatch: array<atomic<u32>, 4>,
    telemetry: array<atomic<u32>, 12>,
    rc_telemetry: array<atomic<u32>, 4>,
    scheduled_probes: array<u32, 2048>,
};

struct DragonGiProbeGpu {
    reloc_conf: vec4<f32>,
    state_meta: vec4<u32>,
    irrad: array<vec4<f32>, 6>,
    moments: array<vec4<f32>, 6>,
};

struct RadianceCacheCellGpu {
    tag_key: atomic<u32>,
    cell_meta: atomic<u32>,
    rad_rg: atomic<u32>,
    rad_b_conf: atomic<u32>,
    wx_bits: atomic<u32>,
    wy_bits: atomic<u32>,
    wz_bits: atomic<u32>,
    normal_oct_lod: atomic<u32>,
};

fn dgi_pcg(v_in: u32) -> u32 {
    let state = v_in * 747796405u + 2891336453u;
    let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}

fn dgi_pos_mod(a: i32, m: i32) -> i32 {
    let r = a % m;
    return select(r, r + m, r < 0);
}

struct DgiSlotInfo {
    slot: u32,
    tag: u32,
    base_pos: vec3<f32>,
};

fn dgi_logical_to_slot(vol: GiVolumeDescGpu, lx: i32, ly: i32, lz: i32) -> DgiSlotInfo {
    let flags = bitcast<u32>(vol.spacing_and_flags.w);
    let is_obb = (flags & 2u) != 0u;
    let spacing = vol.spacing_and_flags.xyz;
    if (is_obb) {
        let slot = u32((lz * DGI_GRID_Y + ly) * DGI_GRID_X + lx);
        let he = vec3<f32>(vol.obb_axis_x.w, vol.obb_axis_y.w, vol.obb_axis_z.w);
        let local_off = vec3<f32>(
            -he.x + f32(lx) * spacing.x,
            -he.y + f32(ly) * spacing.y,
            -he.z + f32(lz) * spacing.z,
        );
        let wp = vol.origin_or_center.xyz
            + vol.obb_axis_x.xyz * local_off.x
            + vol.obb_axis_y.xyz * local_off.y
            + vol.obb_axis_z.xyz * local_off.z;
        let tag = max(dgi_pcg(u32(vol.anchor_and_base.x) * 73856093u + slot * 19349663u + 17u), 1u);
        return DgiSlotInfo(slot, tag, wp);
    } else {
        let wx = vol.anchor_and_base.x + lx;
        let wy = vol.anchor_and_base.y + ly;
        let wz = vol.anchor_and_base.z + lz;
        let tx = dgi_pos_mod(wx, DGI_GRID_X);
        let ty = dgi_pos_mod(wy, DGI_GRID_Y);
        let tz = dgi_pos_mod(wz, DGI_GRID_Z);
        let slot = u32((tz * DGI_GRID_Y + ty) * DGI_GRID_X + tx);
        let wp = vec3<f32>(f32(wx) * spacing.x, f32(wy) * spacing.y, f32(wz) * spacing.z);
        let h = (bitcast<u32>(wx) * 73856093u)
            ^ (bitcast<u32>(wy) * 19349663u)
            ^ (bitcast<u32>(wz) * 83492791u)
            ^ (bitcast<u32>(vol.anchor_and_base.w) * 2654435761u);
        let tag = max(dgi_pcg(h), 1u);
        return DgiSlotInfo(slot, tag, wp);
    }
}

fn dgi_slot_to_logical(vol: GiVolumeDescGpu, slot: u32) -> vec3<i32> {
    let flags = bitcast<u32>(vol.spacing_and_flags.w);
    let is_obb = (flags & 2u) != 0u;
    let sx = i32(slot % 8u);
    let sy = i32((slot / 8u) % 4u);
    let sz = i32(slot / 32u);
    if (is_obb) {
        return vec3<i32>(sx, sy, sz);
    }
    // Inverse toroidal mapping: find logical `l in [0..dim)` such that `(anchor + l) mod dim == s`
    let ax = dgi_pos_mod(vol.anchor_and_base.x, DGI_GRID_X);
    let ay = dgi_pos_mod(vol.anchor_and_base.y, DGI_GRID_Y);
    let az = dgi_pos_mod(vol.anchor_and_base.z, DGI_GRID_Z);
    return vec3<i32>(
        dgi_pos_mod(sx - ax, DGI_GRID_X),
        dgi_pos_mod(sy - ay, DGI_GRID_Y),
        dgi_pos_mod(sz - az, DGI_GRID_Z),
    );
}

fn dgi_eval_probe_irrad(p: DragonGiProbeGpu, n: vec3<f32>) -> vec3<f32> {
    let n2 = n * n;
    let ix = select(p.irrad[1].xyz, p.irrad[0].xyz, n.x >= 0.0);
    let iy = select(p.irrad[3].xyz, p.irrad[2].xyz, n.y >= 0.0);
    let iz = select(p.irrad[5].xyz, p.irrad[4].xyz, n.z >= 0.0);
    return ix * n2.x + iy * n2.y + iz * n2.z;
}

fn dgi_eval_probe_vis(p: DragonGiProbeGpu, dir_from_probe: vec3<f32>, dist: f32) -> f32 {
    let n2 = dir_from_probe * dir_from_probe;
    let mx = select(p.moments[1], p.moments[0], dir_from_probe.x >= 0.0);
    let my = select(p.moments[3], p.moments[2], dir_from_probe.y >= 0.0);
    let mz = select(p.moments[5], p.moments[4], dir_from_probe.z >= 0.0);
    let mean = mx.x * n2.x + my.x * n2.y + mz.x * n2.z;
    let mean2 = mx.y * n2.x + my.y * n2.y + mz.y * n2.z;
    let min_hit = mx.z * n2.x + my.z * n2.y + mz.z * n2.z;

    var vis = 1.0;
    if (dist > mean) {
        let variance = max(mean2 - mean * mean, 0.0004);
        let gap = dist - mean;
        let cheb = variance / (variance + gap * gap);
        let c2 = cheb * cheb;
        vis = c2 * c2;
    }
    if (dist > min_hit + 0.06) {
        let pen = clamp((dist - (min_hit + 0.06)) / 0.22, 0.0, 1.0);
        let g = 1.0 - pen;
        vis = vis * g * g;
    }
    return clamp(vis, 0.0, 1.0);
}
"#;

/// Dedicated GPU Compute Shader for **Radiance Cache Maintenance** (`cs_radiance_cache_maintain`)
/// and **GPU-driven Adaptive GI Probe Scheduling & Classification** (`cs_dragon_gi_schedule`, `WS07/WS08/WS10/WS13/WS14/WS40`).
pub const DRAGON_GI_MAINTENANCE_AND_SCHEDULE_WGSL: &str = concat!(
    r#"
@group(0) @binding(0) var<storage, read> dgi_hdr: DragonGiHeaderGpu;
@group(0) @binding(1) var<storage, read_write> dgi_sched: DragonGiScheduleGpu;
@group(0) @binding(2) var<storage, read_write> dgi_probes: array<DragonGiProbeGpu>;
@group(0) @binding(3) var<storage, read_write> dgi_rc: array<RadianceCacheCellGpu>;

@compute @workgroup_size(256, 1, 1)
fn cs_radiance_cache_maintain(@builtin(global_invocation_id) gid: vec3<u32>) {
    let idx = gid.x;
    if (idx >= 65536u) { return; }
    let tag = atomicLoad(&dgi_rc[idx].tag_key);
    if (tag == 0u) { return; }

    let global_dirty = (dgi_hdr.flags_frame.x & 8u) != 0u;
    let curr_frame16 = dgi_hdr.flags_frame.y & 0xFFFFu;
    let max_age = dgi_hdr.flags_frame.z;
    let cmeta = atomicLoad(&dgi_rc[idx].cell_meta);
    let last_frame16 = (cmeta >> 16u) & 0xFFFFu;
    let age = (curr_frame16 + 65536u - last_frame16) & 0xFFFFu;

    var evict = global_dirty || (age > max_age);
    if (!evict && dgi_hdr.counts.w > 0u) {
        let wp = vec3<f32>(
            bitcast<f32>(atomicLoad(&dgi_rc[idx].wx_bits)),
            bitcast<f32>(atomicLoad(&dgi_rc[idx].wy_bits)),
            bitcast<f32>(atomicLoad(&dgi_rc[idx].wz_bits)),
        );
        let dc = min(dgi_hdr.counts.w, 16u);
        for (var i = 0u; i < dc; i++) {
            let bmin = dgi_hdr.dirty_regions[i].bmin_reason.xyz;
            let bmax = dgi_hdr.dirty_regions[i].bmax_strength.xyz;
            if (all(wp >= bmin) && all(wp <= bmax)) {
                evict = true;
                break;
            }
        }
    }

    if (evict) {
        atomicStore(&dgi_rc[idx].tag_key, 0u);
        atomicStore(&dgi_rc[idx].cell_meta, 0u);
        atomicAdd(&dgi_sched.rc_telemetry[3], 1u);
    } else {
        atomicAdd(&dgi_sched.rc_telemetry[2], 1u);
    }
}

@compute @workgroup_size(64, 1, 1)
fn cs_dragon_gi_schedule(@builtin(global_invocation_id) gid: vec3<u32>) {
    let p_idx = gid.x;
    let vol_count = min(dgi_hdr.counts.x, 8u);
    let total_probes = vol_count * DGI_PROBES_PER_VOL;
    if (p_idx >= total_probes) { return; }

    let v_idx = p_idx / DGI_PROBES_PER_VOL;
    let slot = p_idx % DGI_PROBES_PER_VOL;
    let vol = dgi_hdr.volumes[v_idx];
    let l = dgi_slot_to_logical(vol, slot);
    let sinfo = dgi_logical_to_slot(vol, l.x, l.y, l.z);

    var p = dgi_probes[p_idx];
    let global_dirty = (dgi_hdr.flags_frame.x & 8u) != 0u;
    let classify_on = (dgi_hdr.flags_frame.x & 2u) != 0u;
    let adaptive_on = (dgi_hdr.flags_frame.x & 16u) != 0u;
    let frame_gen = dgi_hdr.flags_frame.y;

    // 1. Toroidal scroll wrap recycle (`WS08`)
    if (p.state_meta.w != sinfo.tag) {
        p.reloc_conf = vec4<f32>(0.0, 0.0, 0.0, 0.0);
        p.state_meta = vec4<u32>(DGI_CLASS_PENDING, 2u, 1u, sinfo.tag);
        for (var f = 0u; f < 6u; f++) {
            p.irrad[f] = vec4<f32>(0.0);
            p.moments[f] = vec4<f32>(16.0, 256.0, 16.0, 0.0);
        }
    } else if (global_dirty) {
        p.state_meta.x = DGI_CLASS_INVALIDATED;
        p.state_meta.z = 7u | (6u << 8u);
    }

    let spacing = vol.spacing_and_flags.xyz;
    let world_p = sinfo.base_pos + p.reloc_conf.xyz;
    let influence_r = max(spacing.x, max(spacing.y, spacing.z)) * 1.75;

    // 2. Localized dirty-AABB invalidation (`WS13`)
    let dc = min(dgi_hdr.counts.w, 16u);
    for (var i = 0u; i < dc; i++) {
        let bmin = dgi_hdr.dirty_regions[i].bmin_reason.xyz - vec3<f32>(influence_r);
        let bmax = dgi_hdr.dirty_regions[i].bmax_strength.xyz + vec3<f32>(influence_r);
        if (all(world_p >= bmin) && all(world_p <= bmax)) {
            let reason = bitcast<u32>(dgi_hdr.dirty_regions[i].bmin_reason.w) & 0xFFu;
            p.state_meta.x = DGI_CLASS_INVALIDATED;
            if (reason == 2u && dgi_hdr.dirty_regions[i].bmax_strength.w >= 1.0) {
                p.reloc_conf.w = 0.0;
            }
            p.state_meta.z = reason | (6u << 8u);
            break;
        }
    }

    let reason_b = p.state_meta.z & 0xFFu;
    let reactive = (p.state_meta.z >> 8u) & 0xFFu;
    let age = min((p.state_meta.z >> 16u) + 1u, 4095u);
    p.state_meta.z = reason_b | (reactive << 8u) | (age << 16u);

    let cls = p.state_meta.x;
    if (cls == DGI_CLASS_PENDING) { atomicAdd(&dgi_sched.telemetry[5], 1u); }
    else if (cls == DGI_CLASS_RELOCATED) { atomicAdd(&dgi_sched.telemetry[1], 1u); }
    else if (cls == DGI_CLASS_INSIDE_GEOM) { atomicAdd(&dgi_sched.telemetry[2], 1u); }
    else if (cls == DGI_CLASS_INACTIVE) { atomicAdd(&dgi_sched.telemetry[3], 1u); }
    else if (cls == DGI_CLASS_INVALIDATED) { atomicAdd(&dgi_sched.telemetry[4], 1u); }
    else { atomicAdd(&dgi_sched.telemetry[0], 1u); }

    // 3. Classification skip (`WS07`) with periodic 1-in-16 reactivation probe check
    if (classify_on && (cls == DGI_CLASS_INSIDE_GEOM || cls == DGI_CLASS_INACTIVE) && reactive == 0u && ((p_idx + frame_gen) & 15u) != 0u) {
        p.state_meta.y = 0u;
        dgi_probes[p_idx] = p;
        atomicAdd(&dgi_sched.telemetry[9], dgi_hdr.counts.z);
        return;
    }

    // 4. Adaptive priority score & 2-tier budget reservation (`WS10`, `WS40`)
    let cam_pos = dgi_hdr.rc_and_cam.yzw;
    let cam_fwd = normalize(dgi_hdr.cam_fwd_dist.xyz);
    let to_p = world_p - cam_pos;
    let dist = length(to_p);
    let in_front = select(0.55, 1.0, dist < spacing.x * 2.5 || dot(to_p / max(dist, 0.01), cam_fwd) > -0.25);
    let conf = p.reloc_conf.w;
    let max_err = max(max(p.irrad[0].w, p.irrad[1].w), max(max(p.irrad[2].w, p.irrad[3].w), max(p.irrad[4].w, p.irrad[5].w)));

    let urgent = (conf < 0.15)
        || (cls == DGI_CLASS_PENDING)
        || (cls == DGI_CLASS_INVALIDATED)
        || (reactive > 0u)
        || (v_idx == 0u && age >= 3u)
        || (max_err > 0.35 && age >= 2u);

    let budget = max(dgi_hdr.counts.y, 16u);
    var should_schedule = false;
    if (!adaptive_on) {
        should_schedule = ((p_idx + frame_gen * 64u) % max(total_probes / budget, 1u)) == 0u;
    } else if (urgent) {
        atomicAdd(&dgi_sched.telemetry[6], 1u);
        p.state_meta.y = 2u;
        let slot_out = atomicAdd(&dgi_sched.indirect_dispatch[0], 1u);
        if (slot_out < budget) {
            dgi_sched.scheduled_probes[slot_out] = p_idx;
            atomicAdd(&dgi_sched.indirect_dispatch[3], 1u);
            should_schedule = true;
        } else {
            // Clamp indirect_dispatch.x back to budget
            atomicMin(&dgi_sched.indirect_dispatch[0], budget);
        }
    } else {
        atomicAdd(&dgi_sched.telemetry[7], 1u);
        p.state_meta.y = 1u;
        // Maintenance cadence proportional to cascade level & age (`in_front` prioritized)
        let cadence = select(select(10u, 6u, v_idx <= 1u), 4u, in_front > 0.8 && v_idx == 0u);
        if (age >= cadence || ((p_idx + frame_gen * 37u) % cadence) == 0u) {
            let slot_out = atomicAdd(&dgi_sched.indirect_dispatch[0], 1u);
            if (slot_out < budget) {
                dgi_sched.scheduled_probes[slot_out] = p_idx;
                atomicAdd(&dgi_sched.rc_telemetry[3], 1u);
                should_schedule = true;
            } else {
                atomicMin(&dgi_sched.indirect_dispatch[0], budget);
            }
        }
    }

    if (!adaptive_on && should_schedule) {
        let slot_out = atomicAdd(&dgi_sched.indirect_dispatch[0], 1u);
        if (slot_out < budget) {
            dgi_sched.scheduled_probes[slot_out] = p_idx;
        } else {
            atomicMin(&dgi_sched.indirect_dispatch[0], budget);
        }
    }

    dgi_probes[p_idx] = p;
}
"#,
    r#"
const DGI_GRID_X: i32 = 8;
const DGI_GRID_Y: i32 = 4;
const DGI_GRID_Z: i32 = 8;
const DGI_PROBES_PER_VOL: u32 = 256u;
const DGI_RC_MASK: u32 = 65535u;
const DGI_CLASS_PENDING: u32 = 0u;
const DGI_CLASS_ACTIVE: u32 = 1u;
const DGI_CLASS_RELOCATED: u32 = 2u;
const DGI_CLASS_INSIDE_GEOM: u32 = 3u;
const DGI_CLASS_INACTIVE: u32 = 4u;
const DGI_CLASS_INVALIDATED: u32 = 5u;

struct GiVolumeDescGpu {
    origin_or_center: vec4<f32>,
    spacing_and_flags: vec4<f32>,
    anchor_and_base: vec4<i32>,
    obb_axis_x: vec4<f32>,
    obb_axis_y: vec4<f32>,
    obb_axis_z: vec4<f32>,
};
struct GiDirtyRegionGpu {
    bmin_reason: vec4<f32>,
    bmax_strength: vec4<f32>,
};
struct DragonGiHeaderGpu {
    counts: vec4<u32>,
    params0: vec4<f32>,
    flags_frame: vec4<u32>,
    rc_and_cam: vec4<f32>,
    cam_fwd_dist: vec4<f32>,
    volumes: array<GiVolumeDescGpu, 8>,
    dirty_regions: array<GiDirtyRegionGpu, 16>,
};
struct DragonGiScheduleGpu {
    indirect_dispatch: array<atomic<u32>, 4>,
    telemetry: array<atomic<u32>, 12>,
    rc_telemetry: array<atomic<u32>, 4>,
    scheduled_probes: array<u32, 2048>,
};
struct DragonGiProbeGpu {
    reloc_conf: vec4<f32>,
    state_meta: vec4<u32>,
    irrad: array<vec4<f32>, 6>,
    moments: array<vec4<f32>, 6>,
};
struct RadianceCacheCellGpu {
    tag_key: atomic<u32>,
    cell_meta: atomic<u32>,
    rad_rg: atomic<u32>,
    rad_b_conf: atomic<u32>,
    wx_bits: atomic<u32>,
    wy_bits: atomic<u32>,
    wz_bits: atomic<u32>,
    normal_oct_lod: atomic<u32>,
};
fn dgi_pcg(v_in: u32) -> u32 {
    let state = v_in * 747796405u + 2891336453u;
    let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}
fn dgi_pos_mod(a: i32, m: i32) -> i32 {
    let r = a % m;
    return select(r, r + m, r < 0);
}
struct DgiSlotInfo {
    slot: u32,
    tag: u32,
    base_pos: vec3<f32>,
};
fn dgi_logical_to_slot(vol: GiVolumeDescGpu, lx: i32, ly: i32, lz: i32) -> DgiSlotInfo {
    let flags = bitcast<u32>(vol.spacing_and_flags.w);
    let is_obb = (flags & 2u) != 0u;
    let spacing = vol.spacing_and_flags.xyz;
    if (is_obb) {
        let slot = u32((lz * DGI_GRID_Y + ly) * DGI_GRID_X + lx);
        let he = vec3<f32>(vol.obb_axis_x.w, vol.obb_axis_y.w, vol.obb_axis_z.w);
        let local_off = vec3<f32>(
            -he.x + f32(lx) * spacing.x,
            -he.y + f32(ly) * spacing.y,
            -he.z + f32(lz) * spacing.z,
        );
        let wp = vol.origin_or_center.xyz
            + vol.obb_axis_x.xyz * local_off.x
            + vol.obb_axis_y.xyz * local_off.y
            + vol.obb_axis_z.xyz * local_off.z;
        let tag = max(dgi_pcg(u32(vol.anchor_and_base.x) * 73856093u + slot * 19349663u + 17u), 1u);
        return DgiSlotInfo(slot, tag, wp);
    } else {
        let wx = vol.anchor_and_base.x + lx;
        let wy = vol.anchor_and_base.y + ly;
        let wz = vol.anchor_and_base.z + lz;
        let tx = dgi_pos_mod(wx, DGI_GRID_X);
        let ty = dgi_pos_mod(wy, DGI_GRID_Y);
        let tz = dgi_pos_mod(wz, DGI_GRID_Z);
        let slot = u32((tz * DGI_GRID_Y + ty) * DGI_GRID_X + tx);
        let wp = vec3<f32>(f32(wx) * spacing.x, f32(wy) * spacing.y, f32(wz) * spacing.z);
        let h = (bitcast<u32>(wx) * 73856093u)
            ^ (bitcast<u32>(wy) * 19349663u)
            ^ (bitcast<u32>(wz) * 83492791u)
            ^ (bitcast<u32>(vol.anchor_and_base.w) * 2654435761u);
        let tag = max(dgi_pcg(h), 1u);
        return DgiSlotInfo(slot, tag, wp);
    }
}
fn dgi_slot_to_logical(vol: GiVolumeDescGpu, slot: u32) -> vec3<i32> {
    let flags = bitcast<u32>(vol.spacing_and_flags.w);
    let is_obb = (flags & 2u) != 0u;
    let sx = i32(slot % 8u);
    let sy = i32((slot / 8u) % 4u);
    let sz = i32(slot / 32u);
    if (is_obb) { return vec3<i32>(sx, sy, sz); }
    let ax = dgi_pos_mod(vol.anchor_and_base.x, DGI_GRID_X);
    let ay = dgi_pos_mod(vol.anchor_and_base.y, DGI_GRID_Y);
    let az = dgi_pos_mod(vol.anchor_and_base.z, DGI_GRID_Z);
    return vec3<i32>(
        dgi_pos_mod(sx - ax, DGI_GRID_X),
        dgi_pos_mod(sy - ay, DGI_GRID_Y),
        dgi_pos_mod(sz - az, DGI_GRID_Z),
    );
}
"#
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lower_hemisphere_constant_radiance_integrates_to_pi_l() {
        let mut ctrl = DragonGiController::new();
        let settings = DragonGiSettings::default();
        let hdr = ctrl.build_frame_header(
            &settings, Vec3::ZERO, Vec3::NEG_Z, &[], &[], 1, None, 32, 0,
        );
        let sky = Vec3::new(0.25, 1.0, 3.0);
        ctrl.step_cpu_fallback(&hdr, &[], &[], Vec3::Y, Vec3::ZERO, sky);
        // The CPU sky model returns constant 0.12 * sky below the horizon.
        // Every ray contributing to the -Y lobe sees that same radiance.
        let expected = sky * (0.12 * std::f32::consts::PI);
        let mut checked = 0;
        for probe in &ctrl.cpu_probes {
            if probe.reloc_conf[3] > 0.0 {
                let actual = eval_single_probe_irradiance(probe, Vec3::NEG_Y);
                assert!((actual - expected).abs().max_element() < 1e-5, "{actual:?}");
                checked += 1;
            }
        }
        assert!(checked > 0);
    }

    #[test]
    fn ws05_uninitialized_and_invalid_probes_contribute_strictly_zero_light() {
        let mut ctrl = DragonGiController::new();
        let settings = DragonGiSettings::default();
        let hdr = ctrl.build_frame_header(
            &settings,
            Vec3::ZERO,
            Vec3::NEG_Z,
            &[],
            &[],
            1,
            None,
            32,
            0,
        );
        // Before any probe updates run, every probe has confidence == 0.0:
        let sample = ctrl.sample_cpu_irradiance(&hdr, Vec3::new(0.5, 1.0, -1.0), Vec3::Y, Vec3::Z);
        assert_eq!(
            sample,
            Vec3::ZERO,
            "Uninitialized probes MUST contribute strictly zero arbitrary light!"
        );
    }

    #[test]
    fn ws06_ws07_probe_relocation_classification_and_reactivation() {
        let mut ctrl = DragonGiController::new();
        let mut settings = DragonGiSettings::default();
        settings.max_probes_per_frame = 2048;
        settings.max_probe_rays_per_frame = 65536;
        let hdr = ctrl.build_frame_header(
            &settings,
            Vec3::ZERO,
            Vec3::NEG_Z,
            &[],
            &[],
            1,
            None,
            32,
            0,
        );
        // Place a thin wall overlapping grid probes near `x = 0` and a solid 3m block trapping probes near `(0, 0, -3.0)`
        let boxes = vec![
            DdgiSceneBox {
                center: Vec3::new(0.05, 0.0, 0.0),
                half_extents: Vec3::new(0.20, 2.0, 2.0),
                albedo: Vec3::splat(0.75),
                emissive: Vec3::ZERO,
            },
            DdgiSceneBox {
                center: Vec3::new(0.0, 0.0, -3.0),
                half_extents: Vec3::splat(2.6),
                albedo: Vec3::splat(0.5),
                emissive: Vec3::ZERO,
            },
        ];
        ctrl.step_cpu_fallback(&hdr, &boxes, &[], Vec3::Y, Vec3::splat(3.0), Vec3::splat(0.4));
        assert!(
            ctrl.last_telemetry.relocated_probes > 0 || ctrl.cpu_probes.iter().any(|p| p.state_meta[0] == DragonGiProbeClass::Relocated as u32),
            "Probes overlapping thin wall must relocate!"
        );
        assert!(
            ctrl.cpu_probes.iter().any(|p| p.state_meta[0] == DragonGiProbeClass::InsideGeometry as u32 && p.reloc_conf[3] == 0.0),
            "Probes deeply buried inside solid geometry must classify as InsideGeometry with 0 confidence!"
        );

        // Next frame: InsideGeometry probes must be skipped by classification (saving rays!)
        let hdr2 = ctrl.build_frame_header(
            &settings,
            Vec3::ZERO,
            Vec3::NEG_Z,
            &[],
            &[],
            1,
            None,
            32,
            0,
        );
        ctrl.step_cpu_fallback(&hdr2, &boxes, &[], Vec3::Y, Vec3::splat(3.0), Vec3::splat(0.4));
        assert!(
            ctrl.last_telemetry.probe_rays_saved_by_classification > 0,
            "Classification must skip rays on deep InsideGeometry/Inactive probes!"
        );
    }

    #[test]
    fn ws08_toroidal_clipmap_scrolling_preserves_87_percent_of_probes() {
        let mut level = ToroidalClipmapLevel::new(2.0);
        assert_eq!(level.update_camera(Vec3::new(0.5, 0.5, 0.5), 2.0), 256);
        // Sub-cell movement inside `[0..2.0)` -> 0 scrolled probes!
        assert_eq!(level.update_camera(Vec3::new(1.4, 0.8, 1.2), 2.0), 0);
        // 1-cell movement along X (`+2.0 m` into `[2.0..4.0)`) -> recycles only 1 X-slab = `1 * 4 * 8 = 32` probes (224 preserved = 87.5%!)
        let recycled = level.update_camera(Vec3::new(2.4, 0.8, 1.2), 2.0);
        assert_eq!(recycled, 32, "1-cell X scroll must recycle only 32 of 256 probes!");
    }

    #[test]
    fn ws09_multi_volume_obb_priority_and_smooth_blending() {
        let mut ctrl = DragonGiController::new();
        let mut settings = DragonGiSettings::default();
        settings.max_probes_per_frame = 2048;
        settings.max_probe_rays_per_frame = 65536;
        settings.authored_volumes.push(AuthoredGiVolume::from_preset(
            "RedApartment",
            GiVolumePresetKind::Apartment,
            Vec3::new(0.0, 1.5, 0.0),
        ));
        let hdr = ctrl.build_frame_header(
            &settings,
            Vec3::ZERO,
            Vec3::NEG_Z,
            &[],
            &[],
            1,
            None,
            32,
            0,
        );
        assert_eq!(hdr.counts[0], 4, "3 clipmaps + 1 authored Apartment OBB = 4 active GI volumes");

        // Warm interior emissive wall inside the Apartment OBB
        let boxes = vec![DdgiSceneBox {
            center: Vec3::new(0.0, 1.5, -2.5),
            half_extents: Vec3::new(4.0, 2.5, 0.25),
            albedo: Vec3::new(0.8, 0.2, 0.1),
            emissive: Vec3::new(4.0, 0.4, 0.1),
        }];
        ctrl.step_cpu_fallback(&hdr, &boxes, &[], Vec3::Y, Vec3::ZERO, Vec3::new(0.05, 0.1, 0.3));
        let inside_apt = ctrl.sample_cpu_irradiance(&hdr, Vec3::new(0.0, 1.5, -0.8), Vec3::NEG_Z, Vec3::Z);
        let far_outside = ctrl.sample_cpu_irradiance(&hdr, Vec3::new(25.0, 2.0, 25.0), Vec3::Y, Vec3::NEG_X);
        assert!(
            inside_apt.x > inside_apt.z * 3.0 && inside_apt.x > far_outside.x * 4.0 && far_outside.z > 0.05,
            "High-priority Apartment OBB must resolve local red interior GI while far exterior uses outer clipmap: inside={inside_apt:?} far={far_outside:?}"
        );
    }

    #[test]
    fn ws10_adaptive_scheduler_hysteresis_never_oscillates() {
        let mut sched = AdaptiveGiSchedulerController::default();
        let mut settings = DragonGiSettings::default();
        settings.target_gi_gpu_ms = 1.50;
        settings.max_probes_per_frame = 192;

        // Within +/-12% deadband (`1.35..1.65 ms`), budget must remain 100% rock-steady!
        let b0 = sched.step(&settings, Some(1.48), 768);
        for ms in [1.54, 1.44, 1.58, 1.41, 1.51, 1.49] {
            let b = sched.step(&settings, Some(ms), 768);
            assert_eq!(b, b0, "Scheduler oscillated inside deadband at {ms} ms!");
        }
        // Sustained GPU overload (`2.4 ms`) -> controlled step-down without sudden collapse
        for _ in 0..8 {
            sched.step(&settings, Some(2.40), 768);
        }
        assert!(sched.current_probe_budget < b0 && sched.current_probe_budget >= 16);
    }

    #[test]
    fn ws11_ws12_ws13_multi_bounce_convergence_two_room_leak_prevention_and_local_invalidation() {
        let mut ctrl = DragonGiController::new();
        let mut settings = DragonGiSettings::default();
        settings.clipmaps_enabled = false;
        let mut lab_vol = AuthoredGiVolume::from_preset(
            "TwoRoomLeakLab",
            GiVolumePresetKind::Apartment,
            Vec3::new(0.0, 1.5, 0.0),
        );
        lab_vol.half_extents = [6.0, 2.0, 3.5];
        settings.authored_volumes.push(lab_vol);
        settings.max_probes_per_frame = 512;
        settings.max_probe_rays_per_frame = 65536;
        settings.multi_bounce_count = 3;

        // Two closed rooms separated by a thin 0.16m wall at `x = 0.0`!
        // Room A (`x in [-5.8, -0.08]`): intense 60.0 linear light!
        // Room B (`x in [+0.08, +5.8]`): completely dark (`0` lights, `0` sky)!
        let boxes = vec![
            // Thin central dividing wall (`x = 0`, thickness `0.16m`)
            DdgiSceneBox {
                center: Vec3::new(0.0, 1.5, 0.0),
                half_extents: Vec3::new(0.08, 2.2, 3.8),
                albedo: Vec3::splat(0.75),
                emissive: Vec3::ZERO,
            },
            // Floor, Ceiling, Front/Back/Left/Right outer enclosure
            DdgiSceneBox {
                center: Vec3::new(0.0, -0.2, 0.0),
                half_extents: Vec3::new(6.2, 0.2, 3.8),
                albedo: Vec3::splat(0.75),
                emissive: Vec3::ZERO,
            },
            DdgiSceneBox {
                center: Vec3::new(0.0, 3.4, 0.0),
                half_extents: Vec3::new(6.2, 0.2, 3.8),
                albedo: Vec3::splat(0.75),
                emissive: Vec3::ZERO,
            },
            DdgiSceneBox {
                center: Vec3::new(-6.0, 1.5, 0.0),
                half_extents: Vec3::new(0.2, 2.2, 3.8),
                albedo: Vec3::new(0.85, 0.15, 0.12), // Red wall in Room A for color bleeding!
                emissive: Vec3::ZERO,
            },
            DdgiSceneBox {
                center: Vec3::new(6.0, 1.5, 0.0),
                half_extents: Vec3::new(0.2, 2.2, 3.8),
                albedo: Vec3::splat(0.75),
                emissive: Vec3::ZERO,
            },
            DdgiSceneBox {
                center: Vec3::new(0.0, 1.5, -3.7),
                half_extents: Vec3::new(6.2, 2.2, 0.2),
                albedo: Vec3::splat(0.75),
                emissive: Vec3::ZERO,
            },
            DdgiSceneBox {
                center: Vec3::new(0.0, 1.5, 3.7),
                half_extents: Vec3::new(6.2, 2.2, 0.2),
                albedo: Vec3::splat(0.75),
                emissive: Vec3::ZERO,
            },
        ];
        let mut lights = vec![TrackedLightSnapshot {
            id_hash: 101,
            pos: Vec3::new(-2.8, 2.2, 0.0),
            range: 14.0,
            color: Vec3::ONE,
            intensity: 85.0,
        }];

        let mut prev_luma = 0.0f32;
        let mut last_hdr = GpuDragonGiHeader::zeroed();
        for _ in 0..8 {
            last_hdr = ctrl.build_frame_header(
                &settings,
                Vec3::new(-2.5, 1.5, 2.0),
                Vec3::NEG_Z,
                &lights,
                &[],
                1,
                None,
                32,
                0,
            );
            ctrl.step_cpu_fallback(&last_hdr, &boxes, &lights, Vec3::Y, Vec3::ZERO, Vec3::ZERO);
            let lit_irr = ctrl.sample_cpu_irradiance(
                &last_hdr,
                Vec3::new(-1.2, 1.2, 0.0),
                Vec3::NEG_X,
                Vec3::NEG_X,
            );
            assert!(lit_irr.is_finite() && lit_irr.max_element() < 500.0, "No multi-bounce energy explosion!");
            prev_luma = lit_irr.length();
        }
        assert!(prev_luma > 0.25, "Lit Room A must receive strong multi-bounce GI: luma={prev_luma}");

        // WS12 Quantitative leak check right against the dark side of the thin 0.16m wall (`x = +0.22m`, Room B)!
        let dark_near_wall = ctrl.sample_cpu_irradiance(
            &last_hdr,
            Vec3::new(0.22, 1.2, 0.0),
            Vec3::X,
            Vec3::X,
        );
        let dark_mid_room = ctrl.sample_cpu_irradiance(
            &last_hdr,
            Vec3::new(2.2, 1.2, 0.0),
            Vec3::NEG_X,
            Vec3::X,
        );
        let leak_ratio = dark_near_wall.length() / prev_luma.max(1e-4);
        assert!(
            leak_ratio < 0.015 && dark_mid_room.length() < 1e-3,
            "WS12 Light leak through thin 0.16m wall must be < 1.5% of lit room! lit={prev_luma:.4}, dark_wall={dark_near_wall:?} (ratio={leak_ratio:.5}), dark_mid={dark_mid_room:?}"
        );

        // WS13 Dynamic GI Invalidation: turn off Room A light -> localized dirty region emitted & rapid decay in <= 4 frames!
        lights.clear();
        let hdr_off = ctrl.build_frame_header(
            &settings,
            Vec3::new(-2.5, 1.5, 2.0),
            Vec3::NEG_Z,
            &lights,
            &[],
            1,
            None,
            32,
            0,
        );
        assert_eq!(hdr_off.counts[3], 1, "Turning off light must emit 1 localized dirty AABB (not global reset)");
        ctrl.step_cpu_fallback(&hdr_off, &boxes, &lights, Vec3::Y, Vec3::ZERO, Vec3::ZERO);
        for _ in 0..3 {
            let h = ctrl.build_frame_header(
                &settings,
                Vec3::new(-2.5, 1.5, 2.0),
                Vec3::NEG_Z,
                &lights,
                &[],
                1,
                None,
                32,
                0,
            );
            ctrl.step_cpu_fallback(&h, &boxes, &lights, Vec3::Y, Vec3::ZERO, Vec3::ZERO);
        }
        let after_off = ctrl.sample_cpu_irradiance(
            &hdr_off,
            Vec3::new(-1.2, 1.2, 0.0),
            Vec3::NEG_X,
            Vec3::NEG_X,
        );
        assert!(
            after_off.length() < prev_luma * 0.08,
            "Localized dynamic GI invalidation must converge rapidly within 4 frames after light switch-off: {prev_luma:.4} -> {:.4}",
            after_off.length()
        );
    }

    #[test]
    fn dragon_gi_maintenance_and_schedule_wgsl_compiles_to_spirv() {
        for entry in ["cs_radiance_cache_maintain", "cs_dragon_gi_schedule"] {
            let spv = crate::shaders::compile_wgsl_to_spirv(
                DRAGON_GI_MAINTENANCE_AND_SCHEDULE_WGSL,
                entry,
                naga::ShaderStage::Compute,
            )
            .unwrap_or_else(|e| panic!("WGSL compile failed for {entry}: {e:#}"));
            assert!(!spv.is_empty());
        }
    }
}
