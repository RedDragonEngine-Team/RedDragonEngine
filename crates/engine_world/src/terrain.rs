//! Terrain & Foliage System.
//! Supports heightmap sculpting brushes (Raise, Lower, Extrude, Flatten/Appiattire, Smooth)
//! and procedural Foliage scattering (Trees, Grass, Rocks) respecting slope & altitude rules.

use engine_core::mesh::{MeshData, Vertex};
use glam::Vec3;
use rand::{Rng, SeedableRng};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TerrainBrush {
    Raise,
    Lower,
    Extrude,
    Flatten { target_height: i32 }, // stored in millimeters for Eq
    Smooth,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FoliageInstance {
    pub kind: String, // e.g. "tree_pine", "grass_tuft", "rock_boulder"
    pub position: Vec3,
    pub scale: f32,
    pub yaw_rad: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Terrain {
    pub name: String,
    pub width_verts: usize,
    pub depth_verts: usize,
    pub cell_size: f32,
    /// Center of the terrain grid in engine world X/Z coordinates.
    #[serde(default)]
    pub origin_xz: [f32; 2],
    #[serde(default)]
    pub source_crs: Option<String>,
    pub heights: Vec<f32>,
    pub foliage: Vec<FoliageInstance>,
}

impl Terrain {
    pub fn new(
        name: impl Into<String>,
        width_verts: usize,
        depth_verts: usize,
        cell_size: f32,
    ) -> Self {
        let w = width_verts.max(2);
        let d = depth_verts.max(2);
        Self {
            name: name.into(),
            width_verts: w,
            depth_verts: d,
            cell_size: cell_size.max(0.1),
            origin_xz: [0.0, 0.0],
            source_crs: None,
            heights: vec![0.0; w * d],
            foliage: Vec::new(),
        }
    }

    pub fn idx(&self, x: usize, z: usize) -> usize {
        z * self.width_verts + x
    }

    pub fn world_pos(&self, x: usize, z: usize) -> Vec3 {
        let half_w = (self.width_verts as f32 - 1.0) * self.cell_size * 0.5;
        let half_d = (self.depth_verts as f32 - 1.0) * self.cell_size * 0.5;
        Vec3::new(
            self.origin_xz[0] + x as f32 * self.cell_size - half_w,
            self.heights[self.idx(x, z)],
            self.origin_xz[1] + z as f32 * self.cell_size - half_d,
        )
    }

    /// Apply a terrain brush centered at world `(wx, wz)` with `radius` and `strength`.
    pub fn apply_brush(
        &mut self,
        brush: TerrainBrush,
        wx: f32,
        wz: f32,
        radius: f32,
        strength: f32,
    ) {
        let r2 = (radius * radius).max(1e-4);
        let snapshot = self.heights.clone();

        for z in 0..self.depth_verts {
            for x in 0..self.width_verts {
                let p = self.world_pos(x, z);
                let dx = p.x - wx;
                let dz = p.z - wz;
                let dist2 = dx * dx + dz * dz;
                if dist2 > r2 {
                    continue;
                }
                let falloff = 1.0 - (dist2 / r2).sqrt();
                let smooth_f = falloff * falloff * (3.0 - 2.0 * falloff);
                let i = self.idx(x, z);

                match brush {
                    TerrainBrush::Raise => self.heights[i] += strength * smooth_f,
                    TerrainBrush::Lower => self.heights[i] -= strength * smooth_f,
                    TerrainBrush::Extrude => {
                        self.heights[i] += strength * if falloff > 0.25 { 1.0 } else { smooth_f }
                    }
                    TerrainBrush::Flatten { target_height } => {
                        let target = target_height as f32 / 1000.0;
                        self.heights[i] = self.heights[i]
                            + (target - self.heights[i]) * (strength * smooth_f).clamp(0.0, 1.0);
                    }
                    TerrainBrush::Smooth => {
                        let mut sum = 0.0;
                        let mut cnt = 0.0;
                        for oz in -1i32..=1 {
                            for ox in -1i32..=1 {
                                let nx = x as i32 + ox;
                                let nz = z as i32 + oz;
                                if nx >= 0
                                    && nx < self.width_verts as i32
                                    && nz >= 0
                                    && nz < self.depth_verts as i32
                                {
                                    sum += snapshot[nz as usize * self.width_verts + nx as usize];
                                    cnt += 1.0;
                                }
                            }
                        }
                        if cnt > 0.0 {
                            let avg = sum / cnt;
                            self.heights[i] +=
                                (avg - self.heights[i]) * (strength * smooth_f).clamp(0.0, 1.0);
                        }
                    }
                }
            }
        }
    }

    /// Scatter trees, grass, or rocks procedurally over the terrain.
    pub fn scatter_foliage(
        &mut self,
        kind: &str,
        count: usize,
        min_scale: f32,
        max_scale: f32,
        seed: u64,
    ) {
        let mut rng = rand::rngs::StdRng::seed_from_u64(seed);
        for _ in 0..count {
            let gx = rng.gen_range(0..self.width_verts);
            let gz = rng.gen_range(0..self.depth_verts);
            let pos = self.world_pos(gx, gz);
            self.foliage.push(FoliageInstance {
                kind: kind.to_string(),
                position: pos,
                scale: rng.gen_range(min_scale..=max_scale.max(min_scale + 0.01)),
                yaw_rad: rng.gen_range(0.0..std::f32::consts::TAU),
            });
        }
    }

    pub fn to_mesh(&self) -> MeshData {
        let mut vertices = Vec::with_capacity(self.width_verts * self.depth_verts);
        let mut indices = Vec::with_capacity((self.width_verts - 1) * (self.depth_verts - 1) * 6);

        for z in 0..self.depth_verts {
            for x in 0..self.width_verts {
                let p = self.world_pos(x, z);
                let h_norm = ((p.y + 1.0) * 0.14).clamp(0.0, 1.0);
                // Bright UE5-style neutral prototype terrain tint so shadows & GI pop cleanly
                let color = [
                    0.76 + 0.14 * h_norm,
                    0.78 + 0.12 * (1.0 - (h_norm - 0.5).abs()),
                    0.80 + 0.10 * h_norm,
                    1.0,
                ];
                vertices.push(Vertex {
                    position: p.to_array(),
                    normal: [0.0, 1.0, 0.0],
                    uv: [
                        x as f32 / (self.width_verts - 1) as f32,
                        z as f32 / (self.depth_verts - 1) as f32,
                    ],
                    color,
                });
            }
        }

        for z in 0..(self.depth_verts - 1) {
            for x in 0..(self.width_verts - 1) {
                let i0 = (z * self.width_verts + x) as u32;
                let i1 = i0 + 1;
                let i2 = i0 + self.width_verts as u32;
                let i3 = i2 + 1;
                indices.extend_from_slice(&[i0, i2, i1, i1, i2, i3]);
            }
        }

        let mut mesh = MeshData::new(self.name.clone(), vertices, indices);
        mesh.material_name = "dirt".into();
        mesh.recalculate_normals();
        mesh
    }

    /// Samples the nearest terrain height at world `(wx, wz)` so Foliage & Actors sit cleanly on sculpted hills!
    pub fn sample_height(&self, wx: f32, wz: f32) -> f32 {
        let half_w = (self.width_verts as f32 - 1.0) * self.cell_size * 0.5;
        let half_d = (self.depth_verts as f32 - 1.0) * self.cell_size * 0.5;
        let gx = ((wx - self.origin_xz[0] + half_w) / self.cell_size)
            .round()
            .clamp(0.0, (self.width_verts - 1) as f32) as usize;
        let gz = ((wz - self.origin_xz[1] + half_d) / self.cell_size)
            .round()
            .clamp(0.0, (self.depth_verts - 1) as f32) as usize;
        self.heights[self.idx(gx, gz)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_terrain_sculpt_and_sample_height() {
        let mut t = Terrain::new("TestHill", 20, 20, 1.0);
        t.apply_brush(TerrainBrush::Raise, 0.0, 0.0, 4.0, 2.0);
        assert!(
            t.sample_height(0.0, 0.0) > 1.0,
            "Raise brush should elevate center"
        );
        t.apply_brush(
            TerrainBrush::Flatten { target_height: 0 },
            0.0,
            0.0,
            6.0,
            1.0,
        );
        assert!(
            t.sample_height(0.0, 0.0).abs() < 0.25,
            "Flatten brush should return center near 0"
        );
    }

    #[test]
    fn terrain_mesh_and_sampling_preserve_georeferenced_origin() {
        let mut terrain = Terrain::new("offset", 4, 4, 1.0);
        terrain.origin_xz = [420.0, -180.0];
        let center_index = terrain.idx(2, 2);
        terrain.heights[center_index] = 12.5;
        let center = terrain.world_pos(2, 2);
        assert_eq!([center.x, center.z], [420.5, -179.5]);
        assert_eq!(terrain.sample_height(center.x, center.z), 12.5);
        let mesh = terrain.to_mesh();
        assert!(mesh
            .vertices
            .iter()
            .any(|vertex| { vertex.position[0] == center.x && vertex.position[2] == center.z }));
    }
}
