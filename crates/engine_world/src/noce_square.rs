//! Photo-led details confined to the surveyed pedestrian island in Piazza Noce.
use crate::urban_surfaces::CommercialSurfaces;
use engine_core::mesh::{MeshData, Vertex};
use glam::{Quat, Vec2, Vec3};
use serde_json::Value;
use std::f32::consts::TAU;

const TREE: Vec2 = Vec2::new(-9.7, 7.2);
const COLUMN: Vec2 = Vec2::new(4.3, -3.4);

type Triangle = [Vec3; 3];

#[derive(Default)]
pub(crate) struct SquareGround {
    terrain: Vec<Triangle>,
    roads: Vec<Triangle>,
    island: Vec<Triangle>,
}

fn local_triangles(mesh: &MeshData) -> impl Iterator<Item = Triangle> + '_ {
    mesh.indices.chunks_exact(3).filter_map(|ids| {
        let tri = [ids[0], ids[1], ids[2]].map(|i| Vec3::from(mesh.vertices[i as usize].position));
        let min = tri[0].min(tri[1]).min(tri[2]);
        let max = tri[0].max(tri[1]).max(tri[2]);
        (min.x <= 27. && max.x >= -25. && min.z <= 23. && max.z >= -23.).then_some(tri)
    })
}

fn highest(hits: &[Triangle], point: Vec2, fallback: f32) -> f32 {
    let project = |v: Vec3| Vec2::new(v.x, v.z);
    hits.iter().fold(fallback, |height, &[a, b, c]| {
        let ab = project(b - a);
        let ac = project(c - a);
        let delta = point - project(a);
        let det = ab.perp_dot(ac);
        if det.abs() < 1e-6 {
            return height;
        }
        let u = delta.perp_dot(ac) / det;
        let v = ab.perp_dot(delta) / det;
        if u >= -1e-5 && v >= -1e-5 && u + v <= 1.00001 {
            height.max(a.y + u * (b.y - a.y) + v * (c.y - a.y))
        } else {
            height
        }
    })
}

impl SquareGround {
    pub(crate) fn new(terrain: &MeshData, roads: &MeshData) -> Self {
        Self {
            terrain: local_triangles(terrain).collect(),
            roads: local_triangles(roads).collect(),
            island: Vec::new(),
        }
    }
    fn terrain(&self, p: Vec2) -> f32 {
        let height = highest(&self.terrain, p, f32::NEG_INFINITY);
        if height.is_finite() {
            height
        } else {
            0.0
        }
    }
    fn road(&self, p: Vec2) -> f32 {
        highest(&self.roads, p, self.terrain(p))
    }
    fn floor(&self, p: Vec2) -> f32 {
        highest(&self.island, p, self.terrain(p) + 0.185)
    }
    pub(crate) fn register_surfaces(&mut self, finish: &mut CommercialSurfaces<'_>) {
        if let Some(road) = finish.finish("piazza_road") {
            self.roads.extend(local_triangles(road));
        }
        if let Some(island) = finish.finish("piazza_island") {
            self.island.extend(local_triangles(island));
        }
    }
}

pub(crate) fn landmark_tree(x: f32, z: f32) -> bool {
    Vec2::new(x, z).distance(TREE) < 0.6
}

fn flat_triangle(
    mesh: &mut MeshData,
    a: Vec2,
    b: Vec2,
    c: Vec2,
    y: impl Fn(Vec2) -> f32,
    scale: f32,
    color: [f32; 4],
) {
    let cross = (b - a).perp_dot(c - a);
    if cross.abs() < 0.0001 {
        return;
    }
    let base = mesh.vertices.len() as u32;
    for p in [a, b, c] {
        mesh.vertices.push(Vertex {
            position: [p.x, y(p), p.y],
            normal: [0., 1., 0.],
            uv: [p.x / scale, p.y / scale],
            color,
        });
    }
    mesh.indices.extend(if cross < 0. {
        [base, base + 1, base + 2]
    } else {
        [base, base + 2, base + 1]
    });
}

/// Clip already triangulated street surfaces, preserving all holes in the road survey.
fn clip_triangle(triangle: [Vec2; 3]) -> Vec<Vec2> {
    let mut polygon = triangle.to_vec();
    for (normal, limit) in [
        (Vec2::X, 26.),
        (-Vec2::X, 24.),
        (Vec2::Y, 22.),
        (-Vec2::Y, 22.),
    ] {
        let Some(mut previous) = polygon.last().copied() else {
            break;
        };
        let mut clipped = Vec::new();
        for &current in &polygon {
            let a = normal.dot(previous) - limit;
            let b = normal.dot(current) - limit;
            if (a <= 0.) != (b <= 0.) {
                clipped.push(previous.lerp(current, a / (a - b)));
            }
            if b <= 0. {
                clipped.push(current);
            }
            previous = current;
        }
        polygon = clipped;
    }
    polygon
}

pub(crate) fn survey(
    streets: &Value,
    origin: [f32; 2],
    finish: &mut CommercialSurfaces<'_>,
    props: &mut MeshData,
    ground: &SquareGround,
) {
    for (key, role, lift, uv_scale) in [
        ("paving", "piazza_island", 0.185, 1.35),
        ("green", "", 0.18, 1.),
        ("asphalt", "piazza_road", 0.06, 4.),
    ] {
        for polygon in streets[key].as_array().into_iter().flatten() {
            let mut points = Vec::new();
            let mut holes = Vec::new();
            for ring in polygon.as_array().into_iter().flatten() {
                let part = ring.as_array().into_iter().flatten().collect::<Vec<_>>();
                if part.len() < 6 {
                    continue;
                }
                if !points.is_empty() {
                    holes.push(points.len());
                }
                points.extend(part.chunks_exact(2).filter_map(|p| {
                    Some(Vec2::new(
                        p[0].as_f64()? as f32 - origin[0],
                        p[1].as_f64()? as f32 - origin[1],
                    ))
                }));
            }
            if points.len() < 3 {
                continue;
            }
            let min = points
                .iter()
                .copied()
                .fold(Vec2::splat(f32::INFINITY), Vec2::min);
            let max = points
                .iter()
                .copied()
                .fold(Vec2::splat(f32::NEG_INFINITY), Vec2::max);
            if min.x > 26. || min.y > 22. || max.x < -24. || max.y < -22. {
                continue;
            }
            if key != "asphalt" && (min.x < -20. || min.y < -17. || max.x > 20. || max.y > 17.) {
                continue;
            }
            let flat: Vec<_> = points
                .iter()
                .flat_map(|p| [p.x as f64, p.y as f64])
                .collect();
            let Ok(indices) = earcutr::earcut(&flat, &holes, 2) else {
                continue;
            };
            let (mesh, color) = if key == "green" {
                (&mut *props, [0.25, 0.19, 0.105, 1.])
            } else {
                let Some(mesh) = finish.finish(role) else {
                    continue;
                };
                (mesh, [1.; 4])
            };
            for tri in indices.chunks_exact(3) {
                let local = clip_triangle([points[tri[0]], points[tri[1]], points[tri[2]]]);
                let Some((&first, rest)) = local.split_first() else {
                    continue;
                };
                for tail in rest.windows(2) {
                    let height = |p| {
                        if key == "asphalt" {
                            ground.road(p) + 0.012
                        } else {
                            ground.terrain(p) + lift
                        }
                    };
                    flat_triangle(mesh, first, tail[0], tail[1], height, uv_scale, color);
                }
            }
        }
    }
}

fn solid(
    mesh: &mut MeshData,
    shape: &MeshData,
    center: Vec3,
    scale: Vec3,
    rotation: Quat,
    color: [f32; 4],
) {
    let base = mesh.vertices.len() as u32;
    for v in &shape.vertices {
        mesh.vertices.push(Vertex {
            position: (center + rotation * (Vec3::from(v.position) * scale)).to_array(),
            normal: (rotation * (Vec3::from(v.normal) / scale))
                .normalize_or_zero()
                .to_array(),
            color,
            uv: v.uv,
        });
    }
    mesh.indices.extend(shape.indices.iter().map(|&i| i + base));
}

pub(crate) fn landmarks(
    finish: &mut CommercialSurfaces<'_>,
    props: &mut MeshData,
    ground: &SquareGround,
) {
    let circle = crate::geometry_core::primitive_cylinder("column", 1., 1., 24, "");
    let ball = MeshData::sphere(1., 8, 12);
    let cube = MeshData::cube(1.);
    let stone = Vec3::new(COLUMN.x, ground.floor(COLUMN), COLUMN.y);
    // Single crossing from the south approach to the island. Its length stays within the surveyed asphalt.
    for stripe in 0..8 {
        let z = 15.0 + stripe as f32 * 0.91;
        flat_triangle(
            props,
            Vec2::new(-9.8, z),
            Vec2::new(-6.3, z),
            Vec2::new(-6.3, z + 0.44),
            |p| ground.road(p) + 0.025,
            1.,
            [0.83, 0.82, 0.74, 1.],
        );
        flat_triangle(
            props,
            Vec2::new(-9.8, z),
            Vec2::new(-6.3, z + 0.44),
            Vec2::new(-9.8, z + 0.44),
            |p| ground.road(p) + 0.025,
            1.,
            [0.83, 0.82, 0.74, 1.],
        );
    }
    if let Some(setts) = finish.finish("piazza_setts") {
        for i in 0..56 {
            let radial = |j| Vec2::from_angle(TAU * j as f32 / 56.);
            let a = COLUMN + radial(i) * 2.65;
            let b = COLUMN + radial(i + 1) * 2.65;
            let c = COLUMN + radial(i + 1) * 3.35;
            let d = COLUMN + radial(i) * 3.35;
            flat_triangle(setts, a, b, c, |p| ground.floor(p) + 0.014, 2., [1.; 4]);
            flat_triangle(setts, a, c, d, |p| ground.floor(p) + 0.014, 2., [1.; 4]);
        }
    }
    if let Some(monument) = finish.finish("piazza_monument") {
        let stone_color = [0.92, 0.90, 0.80, 1.];
        for (height, half, depth) in [
            (0.10, 1.50, 0.20),
            (0.29, 1.24, 0.18),
            (0.45, 0.96, 0.14),
            (0.90, 0.67, 0.76),
            (1.34, 0.76, 0.12),
        ] {
            solid(
                monument,
                &cube,
                stone + Vec3::Y * height,
                Vec3::new(half * 2., depth, half * 2.),
                Quat::IDENTITY,
                stone_color,
            );
        }
        for (height, radius, depth) in [
            (1.48, 0.49, 0.16),
            (1.61, 0.40, 0.10),
            (3.10, 0.315, 2.88),
            (4.59, 0.38, 0.15),
            (4.75, 0.51, 0.17),
        ] {
            solid(
                monument,
                &circle,
                stone + Vec3::Y * height,
                Vec3::new(radius, depth, radius),
                Quat::IDENTITY,
                stone_color,
            );
        }
        // Draped votive figure; individual robe, face, mantle and arms retain their silhouette.
        let statuette = [0.65, 0.66, 0.60, 1.];
        for (offset, scale, tilt) in [
            ([0., 5.06, 0.], [0.24, 0.34, 0.19], 0.),
            ([0., 5.41, 0.], [0.17, 0.27, 0.13], 0.),
            ([0., 5.72, 0.], [0.115, 0.14, 0.105], 0.),
            ([-0.16, 5.40, 0.02], [0.065, 0.21, 0.065], -0.44),
            ([0.16, 5.39, 0.04], [0.065, 0.19, 0.065], 0.50),
        ] {
            solid(
                monument,
                &ball,
                stone + Vec3::from(offset),
                Vec3::from(scale),
                Quat::from_rotation_z(tilt),
                statuette,
            );
        }
    }
    let trunk = Vec3::new(TREE.x, ground.terrain(TREE) + 0.18, TREE.y);
    let branch = |mesh: &mut MeshData, start: Vec3, end: Vec3, radius| {
        let d = end - start;
        solid(
            mesh,
            &circle,
            (start + end) * 0.5,
            Vec3::new(radius, d.length(), radius),
            Quat::from_rotation_arc(Vec3::Y, d.normalize()),
            [0.29, 0.22, 0.145, 1.],
        );
    };
    branch(props, trunk, trunk + Vec3::new(0.26, 3.4, -0.1), 0.49);
    for i in 0..11 {
        let angle = i as f32 * 2.39996;
        let radial = Vec3::new(angle.cos(), 0., angle.sin());
        let span = 2.2 + (i % 3) as f32 * 0.68;
        let root = trunk + Vec3::new(0.18, 2.1 + (i % 3) as f32 * 0.25, -0.08);
        let elbow = trunk + radial * (span * 0.52) + Vec3::Y * 3.7;
        let top = trunk + radial * span + Vec3::Y * (4.15 + (i % 4) as f32 * 0.34);
        branch(props, root, elbow, 0.20);
        branch(props, elbow, top, 0.11);
        let tint = (i % 4) as f32 * 0.018;
        let mut crown = ball.clone();
        for vertex in &mut crown.vertices {
            let p = Vec3::from(vertex.position);
            let ripple = (p.x * 9. + angle).sin() * (p.z * 8. - angle).cos()
                + (p.y * 11. + angle).cos() * 0.5;
            vertex.position = (p * (1. + 0.14 * ripple)).to_array();
        }
        crown.recalculate_normals();
        solid(
            props,
            &crown,
            top + Vec3::Y * 0.7,
            Vec3::new(2.35, 1.30, 1.96),
            Quat::from_rotation_y(angle),
            [0.12 + tint, 0.24 + tint, 0.09 + tint, 1.],
        );
        solid(
            props,
            &crown,
            top + Vec3::Y * 1.52 - radial * 0.85,
            Vec3::new(1.86, 1.05, 1.83),
            Quat::from_rotation_y(angle + 0.7),
            [0.17 + tint, 0.31 + tint, 0.12 + tint, 1.],
        );
        for tuft in 0..7 {
            let phase = angle + tuft as f32 * TAU / 7.;
            let tip = top
                + Vec3::new(
                    1.82 * phase.cos(),
                    0.89 + 0.65 * (phase * 2.).sin(),
                    1.66 * phase.sin(),
                );
            let light = (0.5 + 0.5 * phase.sin()) * 0.055;
            solid(
                props,
                &crown,
                tip,
                Vec3::new(0.74, 0.66, 0.83),
                Quat::from_rotation_y(phase),
                [
                    0.12 + tint + light,
                    0.25 + tint + light,
                    0.08 + tint + light,
                    1.,
                ],
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crossing_tracks_the_highest_overlapping_road_and_the_sloped_ground() {
        let triangle = |y| {
            [
                Vec3::new(-8., y, 14.),
                Vec3::new(-4., y, 14.),
                Vec3::new(-8., y + 0.2, 22.),
            ]
        };
        let ground = SquareGround {
            terrain: vec![triangle(0.16)],
            roads: vec![triangle(0.20), triangle(0.22)],
            island: vec![triangle(0.46)],
        };
        let p = Vec2::new(-7.5, 18.);
        assert!((ground.road(p) - 0.32).abs() < 0.0001);
        assert!((ground.floor(p) - 0.56).abs() < 0.0001);
        assert_eq!(ground.terrain(Vec2::ZERO), 0.);
    }
}
