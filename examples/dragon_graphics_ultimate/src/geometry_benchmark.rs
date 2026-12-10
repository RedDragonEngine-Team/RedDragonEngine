use super::{Camera, EngineContext, Entity, MeshData, Vec3, Vertex, World};
use anyhow::{bail, ensure, Result};

/// All layouts cover the same tiled surface at the same density. Shared edges,
/// winding and vertex attributes match across layouts.
pub(super) struct Case {
    pub triangles: usize,
    pub layout: String,
}

impl Case {
    pub fn parse(count: &str, layout: &str) -> Result<Self> {
        let triangles: usize = count.parse()?;
        ensure!(
            (200..=10_000_000).contains(&triangles) && triangles % 200 == 0,
            "Expected 200 to 10,000,000 triangles, divisible by 200"
        );
        if !matches!(layout, "aggregate" | "separate" | "instanced") {
            bail!("Expected aggregate, separate or instanced");
        }
        Ok(Self {
            triangles,
            layout: layout.to_owned(),
        })
    }

    pub fn install(&self, ctx: &EngineContext, camera: &mut Camera) {
        let mut world = ctx.world.write();
        *world = World::new("Geometry scalability");
        camera.position = Vec3::new(0.0, 7.0, 16.0);
        camera.target = Vec3::new(0.0, 0.0, -4.0);
        let cells = self.triangles / 200;
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        for tile in 0..100 {
            let origin = Vec3::new(
                (tile % 10) as f32 * 4.0 - 20.0,
                0.0,
                (tile / 10) as f32 * 4.0 - 20.0,
            );
            let mesh_name = if self.layout == "instanced" {
                "grid".into()
            } else {
                format!("grid-{tile}")
            };
            if self.layout != "instanced" || tile == 0 {
                let offset = if self.layout == "aggregate" {
                    origin
                } else {
                    Vec3::ZERO
                };
                append_tile(cells, offset, &mut vertices, &mut indices);
                if self.layout != "aggregate" {
                    let mesh = MeshData::new(
                        &mesh_name,
                        std::mem::take(&mut vertices),
                        std::mem::take(&mut indices),
                    );
                    ctx.insert_mesh(&mesh_name, mesh);
                }
            }
            if self.layout != "aggregate" {
                let mut entity =
                    Entity::new(format!("Tile-{tile}")).with_mesh(&mesh_name, "default");
                entity.transform.position = origin;
                world.spawn(entity);
            }
        }
        if self.layout == "aggregate" {
            ctx.insert_mesh("grid", MeshData::new("grid", vertices, indices));
            world.spawn(Entity::new("Surface").with_mesh("grid", "default"));
        }
    }
}

fn append_tile(cells: usize, origin: Vec3, vertices: &mut Vec<Vertex>, indices: &mut Vec<u32>) {
    // Choose near-square row counts while preserving the requested triangle count.
    let mut width = (cells as f64).sqrt() as usize;
    while cells % width != 0 {
        width -= 1;
    }
    let height = cells / width;
    let base = vertices.len() as u32;
    for z in 0..=height {
        for x in 0..=width {
            let u = x as f32 / width as f32;
            let v = z as f32 / height as f32;
            vertices.push(Vertex {
                position: (origin + Vec3::new(4.0 * u, 0.0, 4.0 * v)).to_array(),
                normal: Vec3::Y.to_array(),
                uv: [u, v],
                color: [0.7, 0.8, 0.65, 1.0],
            });
        }
    }
    let stride = width as u32 + 1;
    for z in 0..height {
        for x in 0..width {
            let a = base + z as u32 * stride + x as u32;
            indices.extend_from_slice(&[a, a + stride, a + 1, a + 1, a + stride, a + stride + 1]);
        }
    }
}
