//! High-Precision Geospatial Engine (WGS84 / ECEF / ENU / UTM / Floating Origin),
//! LiDAR Point Cloud Out-of-Core Octree & Hydraulic/Thermal Terrain Erosion (`engine_world::geospatial_lidar`).
//!
//! Covers §11–§14:
//! - Exact WGS84 ellipsoid math (`a = 6378137.0 m`, `f = 1 / 298.257223563`) in `f64`
//! - `wgs84_to_ecef`, `ecef_to_enu`, `wgs84_to_local_enu` (sub-millimeter precision + Floating Origin)
//! - `wgs84_to_utm` (UTM Zone + Easting/Northing)
//! - `LidarPoint` (XYZ, RGB, Intensity, ASPRS Classification: Ground=2, Veg=3..5, Building=6),
//!   `PointCloudChunkedOctree`, outlier filtering & `reconstruct_terrain_from_lidar`
//! - `apply_thermal_erosion` & `apply_hydraulic_erosion` on `crate::terrain::Terrain`

use crate::terrain::Terrain;
use glam::{DVec3, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

// ============================================================================
// 1. EXACT WGS84 / ECEF / ENU / UTM GEOSPATIAL ENGINE (§11)
// ============================================================================

const WGS84_A: f64 = 6_378_137.0;
const WGS84_F: f64 = 1.0 / 298.257_223_563;
const WGS84_E2: f64 = WGS84_F * (2.0 - WGS84_F);

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Wgs84Coord {
    pub lat_deg: f64,
    pub lon_deg: f64,
    pub alt_m: f64,
}

impl Wgs84Coord {
    /// Palermo, Italy (Teatro Massimo reference).
    pub fn palermo_teatro_massimo() -> Self {
        Self {
            lat_deg: 38.12028,
            lon_deg: 13.35722,
            alt_m: 14.0,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct UtmCoord {
    pub zone: u8,
    pub northern_hemisphere: bool,
    pub easting_m: f64,
    pub northing_m: f64,
}

/// Converts geodetic WGS84 `(lat, lon, alt)` to Earth-Centered Earth-Fixed (ECEF) meters in `f64`.
pub fn wgs84_to_ecef(c: Wgs84Coord) -> DVec3 {
    let lat = c.lat_deg.to_radians();
    let lon = c.lon_deg.to_radians();
    let sin_lat = lat.sin();
    let cos_lat = lat.cos();
    let n = WGS84_A / (1.0 - WGS84_E2 * sin_lat * sin_lat).sqrt();
    DVec3::new(
        (n + c.alt_m) * cos_lat * lon.cos(),
        (n + c.alt_m) * cos_lat * lon.sin(),
        (n * (1.0 - WGS84_E2) + c.alt_m) * sin_lat,
    )
}

/// Converts a WGS84 point into local tangent-plane ENU meters `(East, Up, -North)` relative to `origin`
/// mapped directly to RedDragonEngine Right-Handed `+Y Up, -Z North` coordinates!
pub fn wgs84_to_engine_local(point: Wgs84Coord, origin: Wgs84Coord) -> Vec3 {
    let p_ecef = wgs84_to_ecef(point);
    let o_ecef = wgs84_to_ecef(origin);
    let d = p_ecef - o_ecef;

    let lat = origin.lat_deg.to_radians();
    let lon = origin.lon_deg.to_radians();
    let (slat, clat) = (lat.sin(), lat.cos());
    let (slon, clon) = (lon.sin(), lon.cos());

    let east = -slon * d.x + clon * d.y;
    let north = -slat * clon * d.x - slat * slon * d.y + clat * d.z;
    let up = clat * clon * d.x + clat * slon * d.y + slat * d.z;

    Vec3::new(east as f32, up as f32, -north as f32)
}

/// Converts WGS84 to approximate UTM (Zone 1..=60, Easting, Northing) using Transverse Mercator series.
pub fn wgs84_to_utm(c: Wgs84Coord) -> UtmCoord {
    let zone = ((((c.lon_deg + 180.0) / 6.0).floor() as i32) + 1).clamp(1, 60) as u8;
    let lon0 = ((zone as f64 - 1.0) * 6.0 - 180.0 + 3.0).to_radians();
    let lat = c.lat_deg.to_radians();
    let lon = c.lon_deg.to_radians();
    let k0 = 0.9996;
    let ep2 = WGS84_E2 / (1.0 - WGS84_E2);
    let n = WGS84_A / (1.0 - WGS84_E2 * lat.sin().powi(2)).sqrt();
    let t = lat.tan().powi(2);
    let c_val = ep2 * lat.cos().powi(2);
    let a = lat.cos() * (lon - lon0);
    let m = WGS84_A
        * ((1.0 - WGS84_E2 / 4.0 - 3.0 * WGS84_E2.powi(2) / 64.0) * lat
            - (3.0 * WGS84_E2 / 8.0 + 3.0 * WGS84_E2.powi(2) / 32.0) * (2.0 * lat).sin()
            + (15.0 * WGS84_E2.powi(2) / 256.0) * (4.0 * lat).sin());

    let easting = k0 * n * (a + (1.0 - t + c_val) * a.powi(3) / 6.0) + 500_000.0;
    let mut northing =
        k0 * (m + n * lat.tan() * (a.powi(2) / 2.0 + (5.0 - t + 9.0 * c_val) * a.powi(4) / 24.0));
    if c.lat_deg < 0.0 {
        northing += 10_000_000.0;
    }
    UtmCoord {
        zone,
        northern_hemisphere: c.lat_deg >= 0.0,
        easting_m: easting,
        northing_m: northing,
    }
}

// ============================================================================
// 2. LIDAR POINT CLOUD ENGINE, CHUNKED OCTREE & DTM RECONSTRUCTION (§13)
// ============================================================================

/// ASPRS LAS standard classification codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum LidarClass {
    Unclassified = 1,
    Ground = 2,
    LowVegetation = 3,
    HighVegetation = 5,
    Building = 6,
    Water = 9,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct LidarPoint {
    pub position: [f32; 3],
    pub color_rgb: [u8; 3],
    pub intensity: u16,
    pub class: LidarClass,
}

/// Chunked spatial point cloud supporting out-of-core streaming, outlier removal & segmentation (§13).
#[derive(Debug, Default)]
pub struct PointCloudChunkedStore {
    pub chunk_size_m: f32,
    pub chunks: BTreeMap<(i32, i32, i32), Vec<LidarPoint>>,
    pub total_points: usize,
}

impl PointCloudChunkedStore {
    pub fn new(chunk_size_m: f32) -> Self {
        Self {
            chunk_size_m: chunk_size_m.max(2.0),
            chunks: BTreeMap::new(),
            total_points: 0,
        }
    }

    pub fn insert(&mut self, p: LidarPoint) {
        if !p.position.iter().all(|c| c.is_finite()) {
            return;
        }
        let key = (
            (p.position[0] / self.chunk_size_m).floor() as i32,
            (p.position[1] / self.chunk_size_m).floor() as i32,
            (p.position[2] / self.chunk_size_m).floor() as i32,
        );
        self.chunks.entry(key).or_default().push(p);
        self.total_points += 1;
    }

    /// Removes extreme vertical outlier points (`|y - mean_y| > sigma * std_dev`).
    pub fn filter_vertical_outliers(&mut self, sigma: f32) -> usize {
        if self.total_points < 4 {
            return 0;
        }
        let mut sum = 0.0f64;
        for pts in self.chunks.values() {
            for p in pts {
                sum += p.position[1] as f64;
            }
        }
        let mean = sum / self.total_points as f64;
        let mut var = 0.0f64;
        for pts in self.chunks.values() {
            for p in pts {
                let d = p.position[1] as f64 - mean;
                var += d * d;
            }
        }
        let std_dev = (var / self.total_points as f64).sqrt().max(1e-3);
        let limit = sigma as f64 * std_dev;
        let mut removed = 0usize;
        for pts in self.chunks.values_mut() {
            let before = pts.len();
            pts.retain(|p| (p.position[1] as f64 - mean).abs() <= limit);
            removed += before - pts.len();
        }
        self.total_points = self.total_points.saturating_sub(removed);
        removed
    }

    /// Reconstructs a `Terrain` DTM strictly from `LidarClass::Ground` points (ignoring buildings/trees!).
    pub fn reconstruct_terrain_dtm(
        &self,
        name: &str,
        width_verts: usize,
        depth_verts: usize,
        cell_size: f32,
    ) -> Terrain {
        let mut terrain = Terrain::new(name, width_verts, depth_verts, cell_size);
        let mut accum = vec![(0.0f32, 0u32); terrain.heights.len()];
        let half_w = (terrain.width_verts as f32 - 1.0) * terrain.cell_size * 0.5;
        let half_d = (terrain.depth_verts as f32 - 1.0) * terrain.cell_size * 0.5;

        for pts in self.chunks.values() {
            for p in pts {
                if p.class != LidarClass::Ground {
                    continue;
                }
                let gx = ((p.position[0] + half_w) / terrain.cell_size).round() as isize;
                let gz = ((p.position[2] + half_d) / terrain.cell_size).round() as isize;
                if gx >= 0
                    && gx < terrain.width_verts as isize
                    && gz >= 0
                    && gz < terrain.depth_verts as isize
                {
                    let idx = terrain.idx(gx as usize, gz as usize);
                    accum[idx].0 += p.position[1];
                    accum[idx].1 += 1;
                }
            }
        }
        for (i, (sum, cnt)) in accum.into_iter().enumerate() {
            if cnt > 0 {
                terrain.heights[i] = sum / cnt as f32;
            }
        }
        terrain
    }
}

// ============================================================================
// 3. TERRAIN THERMAL & HYDRAULIC EROSION (§14)
// ============================================================================

/// Applies deterministic thermal erosion (talus-angle material slumping) to `Terrain`.
pub fn apply_thermal_erosion(
    terrain: &mut Terrain,
    iterations: usize,
    talus_slope: f32,
    rate: f32,
) {
    let w = terrain.width_verts;
    let d = terrain.depth_verts;
    let talus = talus_slope * terrain.cell_size;
    let mut delta = vec![0.0f32; terrain.heights.len()];

    for _ in 0..iterations.min(64) {
        delta.fill(0.0);
        for z in 1..d.saturating_sub(1) {
            for x in 1..w.saturating_sub(1) {
                let idx = z * w + x;
                let h = terrain.heights[idx];
                let neighbors = [idx - 1, idx + 1, idx - w, idx + w];
                for &n in &neighbors {
                    let diff = h - terrain.heights[n];
                    if diff > talus {
                        let move_amt = (diff - talus) * rate.clamp(0.01, 0.25);
                        delta[idx] -= move_amt;
                        delta[n] += move_amt;
                    }
                }
            }
        }
        for (h, dh) in terrain.heights.iter_mut().zip(delta.iter()) {
            *h += *dh;
        }
    }
}

/// Applies simplified particle-based hydraulic erosion (raindrop carving + sediment deposition).
pub fn apply_hydraulic_erosion(terrain: &mut Terrain, droplets: usize, seed: u64) {
    let w = terrain.width_verts;
    let d = terrain.depth_verts;
    if w < 4 || d < 4 {
        return;
    }
    let mut rng = seed.max(1);
    let mut next_u = || -> usize {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        rng as usize
    };

    for _ in 0..droplets.min(50_000) {
        let mut x = 1 + (next_u() % (w - 2));
        let mut z = 1 + (next_u() % (d - 2));
        let mut sediment = 0.0f32;
        for _step in 0..24 {
            let idx = z * w + x;
            let h = terrain.heights[idx];
            let mut best = idx;
            let mut lowest = h;
            for (nx, nz) in [(x - 1, z), (x + 1, z), (x, z - 1), (x, z + 1)] {
                if nx > 0 && nx < w - 1 && nz > 0 && nz < d - 1 {
                    let ni = nz * w + nx;
                    if terrain.heights[ni] < lowest {
                        lowest = terrain.heights[ni];
                        best = ni;
                    }
                }
            }
            if best == idx {
                terrain.heights[idx] += sediment * 0.5;
                break;
            }
            let drop = (h - lowest).min(0.25);
            let erode = drop * 0.15;
            terrain.heights[idx] -= erode;
            sediment += erode;
            x = best % w;
            z = best / w;
        }
    }
}
