use engine_core::mesh::{MeshData, Vertex};
use glam::{Vec2, Vec3};
use serde_json::Value;

#[derive(Clone, Copy)]
pub(super) struct TrafficFace {
    cell: usize,
    quarter_turns: u8,
}

impl TrafficFace {
    pub fn from_source(sign: &Value) -> Option<Self> {
        let id = sign["sid"]
            .as_str()
            .or(sign["kind"].as_str())
            .or(sign["k"].as_str())?;
        let (cell, quarter_turns) = match id {
            "priority.stop" | "stop" => (0, 0),
            "priority.give-way" | "give_way" | "yield" => (1, 0),
            "mandatory.left" => (2, 0),
            "mandatory.right" => (3, 0),
            "mandatory.straight" => (2, 1),
            "prohibition.no-entry" | "no_entry" => (4, 0),
            "information.one-way-front" => (5, 0),
            "information.crossing" => (6, 0),
            "prohibition.speed-limit" => {
                match sign["v"]
                    .as_u64()
                    .or_else(|| sign["v"].as_str()?.parse().ok())?
                {
                    30 => (7, 0),
                    50 => (8, 0),
                    _ => return None,
                }
            }
            "information.parking" | "parking" => (9, 0),
            "information.one-way" => (10, 0),
            "information.one-way-left" => (5, 3),
            "warning.pedestrian-crossing" => (11, 0),
            "mandatory.keep-left" => (12, 0),
            "mandatory.keep-right" => (13, 0),
            "prohibition.no-parking" => (14, 0),
            "prohibition.no-stopping" => (15, 0),
            _ => return None,
        };
        Some(Self {
            cell,
            quarter_turns,
        })
    }

    pub const STOP: Self = Self {
        cell: 0,
        quarter_turns: 0,
    };

    pub fn append(self, mesh: &mut MeshData, center: Vec3, normal: Vec3) {
        let square = [[-1., -1.], [1., -1.], [1., 1.], [-1., 1.]];
        let c = std::f32::consts::SQRT_2 - 1.0;
        let octagon = [
            [-c, -1.],
            [c, -1.],
            [1., -c],
            [1., c],
            [c, 1.],
            [-c, 1.],
            [-1., c],
            [-1., -c],
        ];
        let circle: [[f32; 2]; 24] = std::array::from_fn(|i| {
            let (y, x) = (i as f32 * std::f32::consts::TAU / 24.).sin_cos();
            [x, y]
        });
        let (outline, half): (&[[f32; 2]], Vec2) = match self.cell {
            0 => (&octagon, Vec2::splat(0.30)),
            1 => (&[[0., -1.], [1., 1.], [-1., 1.]], Vec2::new(0.45, 0.39)),
            11 => (&[[-1., -1.], [1., -1.], [0., 1.]], Vec2::new(0.45, 0.39)),
            10 => (&square, Vec2::new(0.40, 0.125)),
            5 if self.quarter_turns == 3 => (&square, Vec2::new(0.40, 0.125)),
            5 | 6 | 9 => (&square, Vec2::splat(0.30)),
            _ => (&circle, Vec2::splat(0.30)),
        };
        let tangent = Vec3::Y.cross(normal).normalize_or_zero();
        let base = mesh.vertices.len() as u32;
        // Two slightly separated silhouettes prevent the face from reading backwards
        // through a double-sided plate. The rear samples bare galvanized metal.
        for back in [false, true] {
            for &[x, y] in outline {
                let position = center
                    + tangent * (x * half.x)
                    + Vec3::Y * (y * half.y)
                    + normal * if back { -0.014 } else { 0.014 };
                let mut uv = Vec2::new(x, -y);
                for _ in 0..self.quarter_turns {
                    uv = Vec2::new(uv.y, -uv.x);
                }
                let gutter = 3.5 / 256.0;
                let local = uv * (0.5 - gutter) + Vec2::splat(0.5);
                let uv = if back {
                    Vec2::splat(0.001)
                } else {
                    (local + Vec2::new((self.cell % 4) as f32, (self.cell / 4) as f32)) / 4.0
                };
                mesh.vertices.push(Vertex {
                    position: position.to_array(),
                    normal: (if back { -normal } else { normal }).to_array(),
                    uv: uv.to_array(),
                    color: [1.; 4],
                });
            }
            let start = if back {
                base + outline.len() as u32
            } else {
                base
            };
            for i in 1..outline.len() as u32 - 1 {
                mesh.indices.extend(if back {
                    [start, start + i + 1, start + i]
                } else {
                    [start, start + i, start + i + 1]
                });
            }
        }
        let count = outline.len() as u32;
        for i in 0..count {
            let j = (i + 1) % count;
            mesh.indices.extend([
                base + i,
                base + i + count,
                base + j + count,
                base + i,
                base + j + count,
                base + j,
            ]);
        }
    }
}

pub(super) fn facing(source: &Value) -> Option<Vec3> {
    let dir = &source["dir"];
    let angle = dir.as_f64().map(|n| n as f32).or_else(|| {
        let s = dir.as_str()?.trim().to_ascii_lowercase();
        match s.as_str() {
            "n" | "north" => Some(0.),
            "ne" | "northeast" => Some(45.),
            "e" | "east" => Some(90.),
            "se" | "southeast" => Some(135.),
            "s" | "south" => Some(180.),
            "sw" | "southwest" => Some(225.),
            "w" | "west" => Some(270.),
            "nw" | "northwest" => Some(315.),
            _ => s.parse().ok(),
        }
    })?;
    angle.is_finite().then(|| {
        let (x, z) = angle.to_radians().sin_cos();
        Vec3::new(x, 0., -z)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn authored_stop_and_lane_arrows_follow_lane_direction() {
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        for mark in [
            serde_json::json!({"k":"stop","width":3.0,"dx":0,"dz":1}),
            serde_json::json!({"k":"give_way","width":3.0,"dx":0,"dz":1}),
            serde_json::json!({"k":"arrow","turns":["straight","right"],"dx":0,"dz":1}),
        ] {
            let before = indices.len();
            road_marking(&mark, Vec3::new(20., 1., 30.), &mut vertices, &mut indices);
            assert!(indices.len() > before);
        }
        assert!(vertices.iter().all(|v| v.position[1] == 1.));
        let before = indices.len();
        road_marking(
            &serde_json::json!({"k":"arrow","turns":["unsupported"],"dx":0,"dz":1}),
            Vec3::ZERO,
            &mut vertices,
            &mut indices,
        );
        assert_eq!(indices.len(), before);
    }

    #[test]
    fn supported_signs_keep_silhouette_uvs_and_recorded_orientation() {
        let source = serde_json::json!({"sid":"priority.stop","dir":"NW"});
        let normal = facing(&source).unwrap();
        assert!(normal.x < 0. && normal.z < 0.);
        let mut mesh = MeshData::new("sign", vec![], vec![]);
        TrafficFace::from_source(&source)
            .unwrap()
            .append(&mut mesh, Vec3::ZERO, normal);
        assert_eq!(mesh.vertices.len(), 16);
        assert!(mesh.vertices[..8]
            .iter()
            .all(|v| v.uv.iter().all(|c| *c > 0. && *c < 0.25)));
        assert!(TrafficFace::from_source(
            &serde_json::json!({"sid":"prohibition.speed-limit","v":90})
        )
        .is_none());
    }
}
pub(super) fn road_marking(
    mark: &Value,
    origin: Vec3,
    verts: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    let (Some(dx), Some(dz)) = (mark["dx"].as_f64(), mark["dz"].as_f64()) else {
        return;
    };
    let forward = Vec3::new(dx as f32, 0., dz as f32).normalize_or_zero();
    if forward.length_squared() < 0.5 {
        return;
    }
    let right = forward.cross(Vec3::Y);
    let mut triangle = |a: Vec2, b: Vec2, c: Vec2| {
        let start = verts.len() as u32;
        for v in [a, b, c] {
            verts.push(Vertex {
                position: (origin + right * v.x + forward * v.y).to_array(),
                normal: [0., 1., 0.],
                color: [0.94, 0.94, 0.89, 1.],
                uv: [0., 0.],
            });
        }
        indices.extend([start, start + 1, start + 2]);
    };
    let mut stroke = |a: Vec2, b: Vec2, w: f32| {
        let n = (b - a).normalize_or_zero().perp() * w * 0.5;
        triangle(a - n, b - n, b + n);
        triangle(a - n, b + n, a + n);
    };
    match mark["k"].as_str() {
        Some("stop") => {
            let width = mark["width"].as_f64().unwrap_or(3.).clamp(1.2, 6.) as f32;
            stroke(
                Vec2::new(-width * 0.5, 0.),
                Vec2::new(width * 0.5, 0.),
                0.32,
            );
            let glyphs: [&[(f32, f32)]; 4] = [
                &[
                    (1., 1.),
                    (0., 1.),
                    (0., 0.53),
                    (1., 0.53),
                    (1., 0.),
                    (0., 0.),
                ],
                &[(0., 1.), (1., 1.)],
                &[(0., 0.), (0., 1.), (1., 1.), (1., 0.), (0., 0.)],
                &[(0., 0.), (0., 1.), (1., 1.), (1., 0.5), (0., 0.5)],
            ];
            let step = (width * 0.19).min(0.55);
            for (i, glyph) in glyphs.iter().enumerate() {
                let position = |p: (f32, f32)| {
                    Vec2::new((i as f32 - 1.85 + p.0 * 0.70) * step, -2.0 + 1.15 * p.1)
                };
                for edge in glyph.windows(2) {
                    stroke(position(edge[0]), position(edge[1]), step * 0.17);
                }
                if i == 1 {
                    stroke(position((0.5, 0.)), position((0.5, 1.)), step * 0.17);
                }
            }
        }
        Some("give_way") => {
            let width = mark["width"].as_f64().unwrap_or(3.).clamp(1.2, 6.) as f32;
            let teeth = (width / 0.55).floor() as u32;
            for i in 0..teeth {
                let x = (i as f32 + 0.5) * width / teeth as f32 - width * 0.5;
                triangle(
                    Vec2::new(x - 0.18, 0.),
                    Vec2::new(x + 0.18, 0.),
                    Vec2::new(x, -0.43),
                );
            }
        }
        Some("arrow") => {
            let turns = mark["turns"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str);
            for turn in turns {
                let tip = match turn {
                    "left" => Vec2::new(-0.74, 0.75),
                    "right" => Vec2::new(0.74, 0.75),
                    "straight" => Vec2::new(0., 1.4),
                    _ => continue,
                };
                let elbow = Vec2::new(0., 0.18);
                stroke(Vec2::new(0., -1.35), elbow, 0.16);
                stroke(elbow, tip, 0.16);
                let heading = (tip - elbow).normalize();
                stroke(tip - heading * 0.49 + heading.perp() * 0.22, tip, 0.15);
                stroke(tip - heading * 0.49 - heading.perp() * 0.22, tip, 0.15);
            }
        }
        _ => {}
    }
}
