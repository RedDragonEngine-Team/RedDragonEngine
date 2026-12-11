//! Procedural 3D Hotel Room ("Stanza 204") Asset Library & Dark-Readable Scene Builder (`templates/hotel_room.rs`).
//! Generates custom multi-part 3D meshes (bed, pillows, nightstands, bedside lamp, desk, chair,
//! wardrobe, retro CRT TV, rotary phone, armchair, suitcase, pleated curtains, framed window,
//! hotel doors, wall mirror, painting) and PBR materials calibrated for ultra-low-light visibility.

use crate::EditorApp;
use engine_core::material::{Material, PhysicalSurfaceType};
use engine_core::mesh::{MeshData, Vertex};
use engine_core::world::{Entity, LightComponent, Transform};
use engine_core::EngineContext;
use engine_physics::{BodyKind, ColliderShapeDesc, RigidBodyDesc};
use glam::{Quat, Vec3};

fn push_box(verts: &mut Vec<Vertex>, indices: &mut Vec<u32>, center: Vec3, half: Vec3) {
    let min = center - half;
    let max = center + half;
    let faces: [([Vec3; 4], Vec3); 6] = [
        // +Z
        (
            [
                Vec3::new(min.x, min.y, max.z),
                Vec3::new(max.x, min.y, max.z),
                Vec3::new(max.x, max.y, max.z),
                Vec3::new(min.x, max.y, max.z),
            ],
            Vec3::Z,
        ),
        // -Z
        (
            [
                Vec3::new(max.x, min.y, min.z),
                Vec3::new(min.x, min.y, min.z),
                Vec3::new(min.x, max.y, min.z),
                Vec3::new(max.x, max.y, min.z),
            ],
            -Vec3::Z,
        ),
        // +X
        (
            [
                Vec3::new(max.x, min.y, max.z),
                Vec3::new(max.x, min.y, min.z),
                Vec3::new(max.x, max.y, min.z),
                Vec3::new(max.x, max.y, max.z),
            ],
            Vec3::X,
        ),
        // -X
        (
            [
                Vec3::new(min.x, min.y, min.z),
                Vec3::new(min.x, min.y, max.z),
                Vec3::new(min.x, max.y, max.z),
                Vec3::new(min.x, max.y, min.z),
            ],
            -Vec3::X,
        ),
        // +Y
        (
            [
                Vec3::new(min.x, max.y, max.z),
                Vec3::new(max.x, max.y, max.z),
                Vec3::new(max.x, max.y, min.z),
                Vec3::new(min.x, max.y, min.z),
            ],
            Vec3::Y,
        ),
        // -Y
        (
            [
                Vec3::new(min.x, min.y, min.z),
                Vec3::new(max.x, min.y, min.z),
                Vec3::new(max.x, min.y, max.z),
                Vec3::new(min.x, min.y, max.z),
            ],
            -Vec3::Y,
        ),
    ];
    let uvs = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
    for (pts, n) in faces {
        let base = verts.len() as u32;
        for (i, p) in pts.iter().enumerate() {
            verts.push(Vertex {
                position: p.to_array(),
                normal: n.to_array(),
                uv: uvs[i],
                color: [1.0, 1.0, 1.0, 1.0],
            });
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

fn push_cylinder(
    verts: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    center: Vec3,
    r_bot: f32,
    r_top: f32,
    h: f32,
    segs: usize,
) {
    let y0 = center.y - h * 0.5;
    let y1 = center.y + h * 0.5;
    for i in 0..segs {
        let a0 = (i as f32 / segs as f32) * std::f32::consts::TAU;
        let a1 = ((i + 1) as f32 / segs as f32) * std::f32::consts::TAU;
        let (c0, s0) = (a0.cos(), a0.sin());
        let (c1, s1) = (a1.cos(), a1.sin());
        let p00 = Vec3::new(center.x + c0 * r_bot, y0, center.z + s0 * r_bot);
        let p10 = Vec3::new(center.x + c1 * r_bot, y0, center.z + s1 * r_bot);
        let p11 = Vec3::new(center.x + c1 * r_top, y1, center.z + s1 * r_top);
        let p01 = Vec3::new(center.x + c0 * r_top, y1, center.z + s0 * r_top);
        let n0 = Vec3::new(c0, 0.12, s0).normalize();
        let n1 = Vec3::new(c1, 0.12, s1).normalize();
        let base = verts.len() as u32;
        verts.push(Vertex {
            position: p00.to_array(),
            normal: n0.to_array(),
            uv: [0.0, 1.0],
            color: [1.0; 4],
        });
        verts.push(Vertex {
            position: p10.to_array(),
            normal: n1.to_array(),
            uv: [1.0, 1.0],
            color: [1.0; 4],
        });
        verts.push(Vertex {
            position: p11.to_array(),
            normal: n1.to_array(),
            uv: [1.0, 0.0],
            color: [1.0; 4],
        });
        verts.push(Vertex {
            position: p01.to_array(),
            normal: n0.to_array(),
            uv: [0.0, 0.0],
            color: [1.0; 4],
        });
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    // Top cap
    let tc = verts.len() as u32;
    verts.push(Vertex {
        position: [center.x, y1, center.z],
        normal: [0.0, 1.0, 0.0],
        uv: [0.5, 0.5],
        color: [1.0; 4],
    });
    for i in 0..segs {
        let a0 = (i as f32 / segs as f32) * std::f32::consts::TAU;
        let a1 = ((i + 1) as f32 / segs as f32) * std::f32::consts::TAU;
        let b = verts.len() as u32;
        verts.push(Vertex {
            position: [center.x + a0.cos() * r_top, y1, center.z + a0.sin() * r_top],
            normal: [0.0, 1.0, 0.0],
            uv: [0.5, 0.5],
            color: [1.0; 4],
        });
        verts.push(Vertex {
            position: [center.x + a1.cos() * r_top, y1, center.z + a1.sin() * r_top],
            normal: [0.0, 1.0, 0.0],
            uv: [0.5, 0.5],
            color: [1.0; 4],
        });
        indices.extend_from_slice(&[tc, b + 1, b]);
    }
}

fn build_mesh(name: &str, f: impl FnOnce(&mut Vec<Vertex>, &mut Vec<u32>)) -> MeshData {
    let mut v = Vec::new();
    let mut idx = Vec::new();
    f(&mut v, &mut idx);
    MeshData::new(name, v, idx)
}

/// Registers all custom 3D Hotel Room meshes & calibrated dark-readable PBR materials into `EngineContext`.
/// Safe to call repeatedly (idempotent) when opening any project or scene that uses `SM_Hotel_*` assets.
pub fn register_hotel_room_assets(ctx: &EngineContext) {
    {
        let mut meshes = std::collections::HashMap::<String, MeshData>::new();

        // 1. Double Hotel Bed Frame (headboard, footboard, rails, 4 legs)
        meshes
            .entry("SM_Hotel_Bed_Frame".into())
            .or_insert_with(|| {
                build_mesh("SM_Hotel_Bed_Frame", |v, i| {
                    // Base frame box
                    push_box(v, i, Vec3::new(0.0, 0.28, 0.0), Vec3::new(0.96, 0.14, 1.12));
                    // Tall vintage headboard + top molding rail
                    push_box(
                        v,
                        i,
                        Vec3::new(0.0, 0.72, -1.08),
                        Vec3::new(0.98, 0.52, 0.05),
                    );
                    push_box(
                        v,
                        i,
                        Vec3::new(0.0, 1.25, -1.08),
                        Vec3::new(1.03, 0.05, 0.07),
                    );
                    // Footboard
                    push_box(
                        v,
                        i,
                        Vec3::new(0.0, 0.40, 1.10),
                        Vec3::new(0.98, 0.22, 0.04),
                    );
                    // 4 wooden legs
                    for (lx, lz) in [(-0.88, -1.04), (0.88, -1.04), (-0.88, 1.04), (0.88, 1.04)] {
                        push_box(v, i, Vec3::new(lx, 0.10, lz), Vec3::new(0.05, 0.10, 0.05));
                    }
                })
            });

        // 2. Bed Mattress & Slightly Rumpled Blanket
        meshes
            .entry("SM_Hotel_Bed_Mattress".into())
            .or_insert_with(|| {
                build_mesh("SM_Hotel_Bed_Mattress", |v, i| {
                    push_box(v, i, Vec3::new(0.0, 0.52, 0.0), Vec3::new(0.91, 0.13, 1.05));
                    // Folded blanket covering lower 70% of mattress
                    push_box(
                        v,
                        i,
                        Vec3::new(0.0, 0.57, 0.26),
                        Vec3::new(0.94, 0.10, 0.76),
                    );
                    // Fold lip
                    push_box(
                        v,
                        i,
                        Vec3::new(0.0, 0.65, -0.44),
                        Vec3::new(0.93, 0.04, 0.10),
                    );
                })
            });

        // 3. Soft 3D Pillow
        meshes.entry("SM_Hotel_Pillow".into()).or_insert_with(|| {
            build_mesh("SM_Hotel_Pillow", |v, i| {
                push_box(v, i, Vec3::new(0.0, 0.06, 0.0), Vec3::new(0.32, 0.06, 0.20));
                push_box(v, i, Vec3::new(0.0, 0.09, 0.0), Vec3::new(0.26, 0.04, 0.15));
            })
        });

        // 4. Bedside Nightstand (cabinet + 2 drawers + brass knobs + legs)
        meshes
            .entry("SM_Hotel_Nightstand".into())
            .or_insert_with(|| {
                build_mesh("SM_Hotel_Nightstand", |v, i| {
                    push_box(v, i, Vec3::new(0.0, 0.36, 0.0), Vec3::new(0.28, 0.26, 0.24));
                    push_box(
                        v,
                        i,
                        Vec3::new(0.0, 0.63, 0.0),
                        Vec3::new(0.31, 0.025, 0.27),
                    );
                    // Drawer fronts
                    push_box(
                        v,
                        i,
                        Vec3::new(0.0, 0.48, 0.245),
                        Vec3::new(0.24, 0.09, 0.015),
                    );
                    push_box(
                        v,
                        i,
                        Vec3::new(0.0, 0.25, 0.245),
                        Vec3::new(0.24, 0.09, 0.015),
                    );
                    // Knobs
                    push_box(
                        v,
                        i,
                        Vec3::new(0.0, 0.48, 0.27),
                        Vec3::new(0.02, 0.02, 0.02),
                    );
                    push_box(
                        v,
                        i,
                        Vec3::new(0.0, 0.25, 0.27),
                        Vec3::new(0.02, 0.02, 0.02),
                    );
                    for (lx, lz) in [(-0.23, -0.19), (0.23, -0.19), (-0.23, 0.19), (0.23, 0.19)] {
                        push_box(v, i, Vec3::new(lx, 0.06, lz), Vec3::new(0.03, 0.06, 0.03));
                    }
                })
            });

        // 5. Vintage Bedside Lamp Base & Tapered Shade
        meshes
            .entry("SM_Hotel_Lamp_Base".into())
            .or_insert_with(|| {
                build_mesh("SM_Hotel_Lamp_Base", |v, i| {
                    push_cylinder(v, i, Vec3::new(0.0, 0.025, 0.0), 0.10, 0.08, 0.05, 14);
                    push_cylinder(v, i, Vec3::new(0.0, 0.17, 0.0), 0.035, 0.022, 0.26, 12);
                })
            });
        meshes
            .entry("SM_Hotel_Lamp_Shade".into())
            .or_insert_with(|| {
                build_mesh("SM_Hotel_Lamp_Shade", |v, i| {
                    push_cylinder(v, i, Vec3::new(0.0, 0.36, 0.0), 0.16, 0.10, 0.22, 16);
                })
            });

        // 6. Vintage Hotel Desk
        meshes.entry("SM_Hotel_Desk".into()).or_insert_with(|| {
            build_mesh("SM_Hotel_Desk", |v, i| {
                // Tabletop
                push_box(
                    v,
                    i,
                    Vec3::new(0.0, 0.76, 0.0),
                    Vec3::new(0.82, 0.035, 0.38),
                );
                // Right drawer pedestal
                push_box(
                    v,
                    i,
                    Vec3::new(0.56, 0.38, 0.0),
                    Vec3::new(0.22, 0.36, 0.34),
                );
                // Left side legs
                push_box(
                    v,
                    i,
                    Vec3::new(-0.74, 0.38, -0.30),
                    Vec3::new(0.04, 0.36, 0.04),
                );
                push_box(
                    v,
                    i,
                    Vec3::new(-0.74, 0.38, 0.30),
                    Vec3::new(0.04, 0.36, 0.04),
                );
                // Back modesty panel
                push_box(
                    v,
                    i,
                    Vec3::new(-0.12, 0.48, -0.32),
                    Vec3::new(0.58, 0.24, 0.025),
                );
            })
        });

        // 7. Wooden Desk Chair
        meshes.entry("SM_Hotel_Chair".into()).or_insert_with(|| {
            build_mesh("SM_Hotel_Chair", |v, i| {
                push_box(v, i, Vec3::new(0.0, 0.45, 0.0), Vec3::new(0.24, 0.03, 0.24));
                for (lx, lz) in [(-0.20, -0.20), (0.20, -0.20), (-0.20, 0.20), (0.20, 0.20)] {
                    push_box(v, i, Vec3::new(lx, 0.22, lz), Vec3::new(0.025, 0.22, 0.025));
                }
                // Backrest posts + slats
                push_box(
                    v,
                    i,
                    Vec3::new(-0.20, 0.72, -0.20),
                    Vec3::new(0.025, 0.27, 0.025),
                );
                push_box(
                    v,
                    i,
                    Vec3::new(0.20, 0.72, -0.20),
                    Vec3::new(0.025, 0.27, 0.025),
                );
                push_box(
                    v,
                    i,
                    Vec3::new(0.0, 0.92, -0.20),
                    Vec3::new(0.22, 0.05, 0.025),
                );
                push_box(
                    v,
                    i,
                    Vec3::new(0.0, 0.70, -0.20),
                    Vec3::new(0.18, 0.04, 0.02),
                );
            })
        });

        // 8. Retro CRT Television + Screen
        meshes.entry("SM_Hotel_CRT_TV".into()).or_insert_with(|| {
            build_mesh("SM_Hotel_CRT_TV", |v, i| {
                // Main box chassis
                push_box(v, i, Vec3::new(0.0, 0.24, 0.0), Vec3::new(0.30, 0.22, 0.22));
                // Rear CRT tube bulge
                push_box(
                    v,
                    i,
                    Vec3::new(0.0, 0.24, -0.26),
                    Vec3::new(0.18, 0.14, 0.09),
                );
                // Pedestal base
                push_box(v, i, Vec3::new(0.0, 0.02, 0.0), Vec3::new(0.24, 0.02, 0.16));
            })
        });
        meshes
            .entry("SM_Hotel_CRT_Screen".into())
            .or_insert_with(|| {
                build_mesh("SM_Hotel_CRT_Screen", |v, i| {
                    push_box(
                        v,
                        i,
                        Vec3::new(0.0, 0.25, 0.225),
                        Vec3::new(0.23, 0.16, 0.012),
                    );
                })
            });

        // 9. Classic Hotel Desk Telephone
        meshes.entry("SM_Hotel_Phone".into()).or_insert_with(|| {
            build_mesh("SM_Hotel_Phone", |v, i| {
                push_box(v, i, Vec3::new(0.0, 0.04, 0.0), Vec3::new(0.11, 0.04, 0.09));
                // Handset resting on cradle
                push_box(
                    v,
                    i,
                    Vec3::new(0.0, 0.10, -0.02),
                    Vec3::new(0.13, 0.022, 0.025),
                );
                push_box(
                    v,
                    i,
                    Vec3::new(-0.11, 0.085, -0.02),
                    Vec3::new(0.03, 0.03, 0.03),
                );
                push_box(
                    v,
                    i,
                    Vec3::new(0.11, 0.085, -0.02),
                    Vec3::new(0.03, 0.03, 0.03),
                );
            })
        });

        // 10. Tall Wooden Hotel Wardrobe
        meshes.entry("SM_Hotel_Wardrobe".into()).or_insert_with(|| {
            build_mesh("SM_Hotel_Wardrobe", |v, i| {
                push_box(v, i, Vec3::new(0.0, 1.05, 0.0), Vec3::new(0.62, 1.02, 0.34));
                // Top crown molding
                push_box(
                    v,
                    i,
                    Vec3::new(0.0, 2.10, 0.02),
                    Vec3::new(0.68, 0.06, 0.38),
                );
                // Twin front doors
                push_box(
                    v,
                    i,
                    Vec3::new(-0.30, 1.05, 0.345),
                    Vec3::new(0.28, 0.94, 0.02),
                );
                push_box(
                    v,
                    i,
                    Vec3::new(0.30, 1.05, 0.345),
                    Vec3::new(0.28, 0.94, 0.02),
                );
                // Handles
                push_box(
                    v,
                    i,
                    Vec3::new(-0.05, 1.06, 0.38),
                    Vec3::new(0.015, 0.07, 0.02),
                );
                push_box(
                    v,
                    i,
                    Vec3::new(0.05, 1.06, 0.38),
                    Vec3::new(0.015, 0.07, 0.02),
                );
            })
        });

        // 11. Vintage Lounge Armchair
        meshes.entry("SM_Hotel_Armchair".into()).or_insert_with(|| {
            build_mesh("SM_Hotel_Armchair", |v, i| {
                // Seat cushion
                push_box(
                    v,
                    i,
                    Vec3::new(0.0, 0.34, 0.04),
                    Vec3::new(0.38, 0.14, 0.36),
                );
                // Backrest
                push_box(
                    v,
                    i,
                    Vec3::new(0.0, 0.72, -0.32),
                    Vec3::new(0.38, 0.34, 0.10),
                );
                // Left & Right armrests
                push_box(
                    v,
                    i,
                    Vec3::new(-0.42, 0.50, 0.0),
                    Vec3::new(0.08, 0.22, 0.38),
                );
                push_box(
                    v,
                    i,
                    Vec3::new(0.42, 0.50, 0.0),
                    Vec3::new(0.08, 0.22, 0.38),
                );
                for (lx, lz) in [(-0.38, -0.32), (0.38, -0.32), (-0.38, 0.32), (0.38, 0.32)] {
                    push_box(v, i, Vec3::new(lx, 0.10, lz), Vec3::new(0.04, 0.10, 0.04));
                }
            })
        });

        // 12. Round Coffee Table
        meshes
            .entry("SM_Hotel_CoffeeTable".into())
            .or_insert_with(|| {
                build_mesh("SM_Hotel_CoffeeTable", |v, i| {
                    push_cylinder(v, i, Vec3::new(0.0, 0.48, 0.0), 0.36, 0.36, 0.04, 18);
                    push_cylinder(v, i, Vec3::new(0.0, 0.24, 0.0), 0.045, 0.045, 0.44, 10);
                    push_cylinder(v, i, Vec3::new(0.0, 0.03, 0.0), 0.22, 0.16, 0.05, 14);
                })
            });

        // 13. Vintage Leather Suitcase
        meshes.entry("SM_Hotel_Suitcase".into()).or_insert_with(|| {
            build_mesh("SM_Hotel_Suitcase", |v, i| {
                push_box(v, i, Vec3::new(0.0, 0.22, 0.0), Vec3::new(0.34, 0.22, 0.11));
                push_box(v, i, Vec3::new(0.0, 0.47, 0.0), Vec3::new(0.09, 0.03, 0.02));
                push_box(
                    v,
                    i,
                    Vec3::new(-0.16, 0.22, 0.0),
                    Vec3::new(0.025, 0.225, 0.118),
                );
                push_box(
                    v,
                    i,
                    Vec3::new(0.16, 0.22, 0.0),
                    Vec3::new(0.025, 0.225, 0.118),
                );
            })
        });

        // 14. Recessed Night Window Frame + Mullions
        meshes
            .entry("SM_Hotel_Window_Frame".into())
            .or_insert_with(|| {
                build_mesh("SM_Hotel_Window_Frame", |v, i| {
                    // Outer frame (2.0m wide x 1.8m tall)
                    push_box(v, i, Vec3::new(0.0, 0.95, 0.0), Vec3::new(1.06, 0.06, 0.10));
                    push_box(
                        v,
                        i,
                        Vec3::new(0.0, -0.95, 0.03),
                        Vec3::new(1.12, 0.07, 0.16),
                    ); // Sill
                    push_box(
                        v,
                        i,
                        Vec3::new(-1.00, 0.0, 0.0),
                        Vec3::new(0.06, 0.95, 0.10),
                    );
                    push_box(v, i, Vec3::new(1.00, 0.0, 0.0), Vec3::new(0.06, 0.95, 0.10));
                    // Cross mullions
                    push_box(v, i, Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.035, 0.92, 0.06));
                    push_box(
                        v,
                        i,
                        Vec3::new(0.0, 0.08, 0.0),
                        Vec3::new(0.96, 0.035, 0.06),
                    );
                })
            });

        // 15. Pleated Draped Velvet Curtain Panel
        meshes.entry("SM_Hotel_Curtain".into()).or_insert_with(|| {
            build_mesh("SM_Hotel_Curtain", |v, i| {
                for fold in 0..5 {
                    let fx = -0.26 + fold as f32 * 0.13;
                    let fz = if fold % 2 == 0 { 0.04 } else { -0.03 };
                    push_box(v, i, Vec3::new(fx, 0.0, fz), Vec3::new(0.068, 1.18, 0.04));
                }
            })
        });

        // 16. Paneled Hotel Room Door
        meshes.entry("SM_Hotel_Door".into()).or_insert_with(|| {
            build_mesh("SM_Hotel_Door", |v, i| {
                push_box(
                    v,
                    i,
                    Vec3::new(0.0, 1.08, 0.0),
                    Vec3::new(0.50, 1.08, 0.035),
                );
                // Frame jambs
                push_box(
                    v,
                    i,
                    Vec3::new(-0.54, 1.08, 0.0),
                    Vec3::new(0.05, 1.12, 0.07),
                );
                push_box(
                    v,
                    i,
                    Vec3::new(0.54, 1.08, 0.0),
                    Vec3::new(0.05, 1.12, 0.07),
                );
                push_box(v, i, Vec3::new(0.0, 2.20, 0.0), Vec3::new(0.59, 0.06, 0.07));
                // Recessed trim panels
                push_box(
                    v,
                    i,
                    Vec3::new(0.0, 1.52, 0.04),
                    Vec3::new(0.34, 0.38, 0.015),
                );
                push_box(
                    v,
                    i,
                    Vec3::new(0.0, 0.62, 0.04),
                    Vec3::new(0.34, 0.38, 0.015),
                );
                // Doorknob
                push_box(
                    v,
                    i,
                    Vec3::new(0.38, 0.98, 0.07),
                    Vec3::new(0.035, 0.035, 0.04),
                );
            })
        });

        // 17. Framed Wall Painting / Mirror
        meshes.entry("SM_Hotel_Frame".into()).or_insert_with(|| {
            build_mesh("SM_Hotel_Frame", |v, i| {
                push_box(v, i, Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.58, 0.42, 0.025));
                push_box(
                    v,
                    i,
                    Vec3::new(0.0, 0.40, 0.025),
                    Vec3::new(0.62, 0.04, 0.03),
                );
                push_box(
                    v,
                    i,
                    Vec3::new(0.0, -0.40, 0.025),
                    Vec3::new(0.62, 0.04, 0.03),
                );
                push_box(
                    v,
                    i,
                    Vec3::new(-0.58, 0.0, 0.025),
                    Vec3::new(0.04, 0.42, 0.03),
                );
                push_box(
                    v,
                    i,
                    Vec3::new(0.58, 0.0, 0.025),
                    Vec3::new(0.04, 0.42, 0.03),
                );
            })
        });
        let mut reg = ctx.asset_registry.write();
        for (name, md) in meshes {
            if !reg.contains_mesh(&name) {
                reg.register_mesh(name, md, false);
            }
        }
    }

    // Calibrated PBR Materials for Dark-Readable Psychological Horror Hotel Room
    {
        let mut mats = ctx.materials.write();
        let mut reg = |name: &str,
                       surf: PhysicalSurfaceType,
                       col: [f32; 4],
                       rough: f32,
                       met: f32,
                       emissive: [f32; 3]| {
            if mats.get(name).is_none() {
                let mut m = Material::preset(name, surf);
                m.base_color = col;
                m.roughness = rough;
                m.metallic = met;
                m.emissive = emissive;
                mats.insert(m);
            }
        };

        reg(
            "hotel_carpet",
            PhysicalSurfaceType::Wood,
            [0.24, 0.16, 0.15, 1.0],
            0.92,
            0.0,
            [0.0; 3],
        );
        reg(
            "hotel_rug",
            PhysicalSurfaceType::Wood,
            [0.34, 0.22, 0.20, 1.0],
            0.90,
            0.0,
            [0.0; 3],
        );
        reg(
            "hotel_wallpaper",
            PhysicalSurfaceType::Rock,
            [0.34, 0.32, 0.28, 1.0],
            0.86,
            0.0,
            [0.0; 3],
        );
        reg(
            "hotel_ceiling",
            PhysicalSurfaceType::Rock,
            [0.30, 0.30, 0.32, 1.0],
            0.94,
            0.0,
            [0.0; 3],
        );
        reg(
            "hotel_dark_wood",
            PhysicalSurfaceType::Wood,
            [0.22, 0.14, 0.10, 1.0],
            0.62,
            0.04,
            [0.0; 3],
        );
        reg(
            "hotel_bedsheet",
            PhysicalSurfaceType::Wood,
            [0.58, 0.56, 0.52, 1.0],
            0.88,
            0.0,
            [0.0; 3],
        );
        reg(
            "hotel_pillow",
            PhysicalSurfaceType::Wood,
            [0.68, 0.66, 0.62, 1.0],
            0.86,
            0.0,
            [0.0; 3],
        );
        reg(
            "hotel_curtain",
            PhysicalSurfaceType::Wood,
            [0.26, 0.14, 0.16, 1.0],
            0.90,
            0.0,
            [0.0; 3],
        );
        reg(
            "hotel_armchair",
            PhysicalSurfaceType::Wood,
            [0.28, 0.20, 0.18, 1.0],
            0.84,
            0.0,
            [0.0; 3],
        );
        reg(
            "hotel_leather",
            PhysicalSurfaceType::Wood,
            [0.26, 0.16, 0.11, 1.0],
            0.52,
            0.05,
            [0.0; 3],
        );
        reg(
            "hotel_brass",
            PhysicalSurfaceType::Metal,
            [0.68, 0.54, 0.28, 1.0],
            0.34,
            0.82,
            [0.0; 3],
        );
        reg(
            "hotel_tv_chassis",
            PhysicalSurfaceType::Metal,
            [0.16, 0.16, 0.18, 1.0],
            0.55,
            0.18,
            [0.0; 3],
        );
        reg(
            "hotel_tv_screen",
            PhysicalSurfaceType::Glass,
            [0.14, 0.20, 0.28, 1.0],
            0.18,
            0.05,
            [0.06, 0.11, 0.18],
        );
        reg(
            "hotel_lampshade_glow",
            PhysicalSurfaceType::Glass,
            [0.85, 0.66, 0.40, 1.0],
            0.65,
            0.0,
            [0.95, 0.58, 0.24],
        );
        reg(
            "hotel_glass_night",
            PhysicalSurfaceType::Glass,
            [0.18, 0.24, 0.38, 1.0],
            0.12,
            0.05,
            [0.12, 0.18, 0.30],
        );
        reg(
            "hotel_mirror",
            PhysicalSurfaceType::Glass,
            [0.46, 0.50, 0.56, 1.0],
            0.08,
            0.72,
            [0.02, 0.03, 0.04],
        );
        reg(
            "hotel_painting",
            PhysicalSurfaceType::Wood,
            [0.30, 0.25, 0.22, 1.0],
            0.75,
            0.0,
            [0.0; 3],
        );
    }
}

/// Builds a complete 3D dark-readable Hotel Room ("HotelRoom_204") into `app`'s active World
/// and returns the serialized JSON so it can be persisted cleanly into any local project.
pub fn build_hotel_room_204_into_world(app: &mut EditorApp) -> String {
    register_hotel_room_assets(&app.ctx);
    app.ctx.world.write().entities.clear();
    app.zombie_enemies.clear();
    app.selected_entity = None;
    app.ctx.world.write().level_name = "HotelRoom_204".into();
    app.re_fixed_camera_mode = false;
    #[cfg(feature = "plugin_prerendered_bg")]
    {
        app.prerendered_bg.enabled = false;
    }

    let mut spawn_prop = |name: &str,
                          mesh: &str,
                          mat: &str,
                          pos: Vec3,
                          yaw_deg: f32,
                          scale: Vec3,
                          solid: bool,
                          half_ext: Option<[f32; 3]>| {
        let rot = Quat::from_rotation_y(yaw_deg.to_radians());
        let id = app.ctx.world.write().spawn(
            Entity::new(name)
                .with_class("StaticMeshActor")
                .with_transform(Transform {
                    position: pos,
                    rotation: rot,
                    scale,
                })
                .with_mesh(mesh, mat)
                .with_tag("HotelRoom"),
        );
        if solid {
            if let Some(he) = half_ext {
                app.physics.add_body(
                    id,
                    pos,
                    rot,
                    &RigidBodyDesc {
                        kind: BodyKind::Static,
                        shape: ColliderShapeDesc::Box { half_extents: he },
                        ..Default::default()
                    },
                );
            }
        }
        id
    };

    // 1. Architecture (7.6m x 3.2m x 8.6m Hotel Room 204)
    spawn_prop(
        "Hotel_Floor_Carpet",
        "cube",
        "hotel_carpet",
        Vec3::new(0.0, -0.05, 0.0),
        0.0,
        Vec3::new(7.6, 0.10, 8.6),
        true,
        Some([3.8, 0.05, 4.3]),
    );
    spawn_prop(
        "Hotel_Bedside_Rug",
        "cube",
        "hotel_rug",
        Vec3::new(-0.3, 0.008, 0.2),
        0.0,
        Vec3::new(2.8, 0.014, 2.2),
        false,
        None,
    );
    spawn_prop(
        "Hotel_Ceiling",
        "cube",
        "hotel_ceiling",
        Vec3::new(0.0, 3.25, 0.0),
        0.0,
        Vec3::new(7.8, 0.12, 8.8),
        false,
        None,
    );

    // 4 Walls + Dark Wood Baseboards
    spawn_prop(
        "Hotel_Wall_Back_Left",
        "cube",
        "hotel_wallpaper",
        Vec3::new(-2.45, 1.60, -4.3),
        0.0,
        Vec3::new(2.9, 3.2, 0.18),
        true,
        Some([1.45, 1.6, 0.09]),
    );
    spawn_prop(
        "Hotel_Wall_Back_Right",
        "cube",
        "hotel_wallpaper",
        Vec3::new(2.45, 1.60, -4.3),
        0.0,
        Vec3::new(2.9, 3.2, 0.18),
        true,
        Some([1.45, 1.6, 0.09]),
    );
    spawn_prop(
        "Hotel_Wall_Back_Bottom",
        "cube",
        "hotel_wallpaper",
        Vec3::new(0.0, 0.42, -4.3),
        0.0,
        Vec3::new(2.1, 0.84, 0.18),
        true,
        Some([1.05, 0.42, 0.09]),
    );
    spawn_prop(
        "Hotel_Wall_Back_Top",
        "cube",
        "hotel_wallpaper",
        Vec3::new(0.0, 2.94, -4.3),
        0.0,
        Vec3::new(2.1, 0.54, 0.18),
        false,
        None,
    );
    spawn_prop(
        "Hotel_Wall_Front",
        "cube",
        "hotel_wallpaper",
        Vec3::new(0.0, 1.60, 4.3),
        0.0,
        Vec3::new(7.8, 3.2, 0.18),
        true,
        Some([3.9, 1.6, 0.09]),
    );
    spawn_prop(
        "Hotel_Wall_Left",
        "cube",
        "hotel_wallpaper",
        Vec3::new(-3.8, 1.60, 0.0),
        0.0,
        Vec3::new(0.18, 3.2, 8.6),
        true,
        Some([0.09, 1.6, 4.3]),
    );
    spawn_prop(
        "Hotel_Wall_Right",
        "cube",
        "hotel_wallpaper",
        Vec3::new(3.8, 1.60, 0.0),
        0.0,
        Vec3::new(0.18, 3.2, 8.6),
        true,
        Some([0.09, 1.6, 4.3]),
    );

    // Baseboards
    spawn_prop(
        "Hotel_Baseboard_Left",
        "cube",
        "hotel_dark_wood",
        Vec3::new(-3.69, 0.08, 0.0),
        0.0,
        Vec3::new(0.05, 0.16, 8.5),
        false,
        None,
    );
    spawn_prop(
        "Hotel_Baseboard_Right",
        "cube",
        "hotel_dark_wood",
        Vec3::new(3.69, 0.08, 0.0),
        0.0,
        Vec3::new(0.05, 0.16, 8.5),
        false,
        None,
    );
    spawn_prop(
        "Hotel_Baseboard_Front",
        "cube",
        "hotel_dark_wood",
        Vec3::new(0.0, 0.08, 4.19),
        0.0,
        Vec3::new(7.5, 0.16, 0.05),
        false,
        None,
    );
    spawn_prop(
        "Hotel_Baseboard_Back",
        "cube",
        "hotel_dark_wood",
        Vec3::new(0.0, 0.08, -4.19),
        0.0,
        Vec3::new(7.5, 0.16, 0.05),
        false,
        None,
    );

    // 2. Back Night Window + Moonlight Glass Pane + Draped Curtains + Rod
    spawn_prop(
        "Hotel_Window_Frame",
        "SM_Hotel_Window_Frame",
        "hotel_dark_wood",
        Vec3::new(0.0, 1.75, -4.22),
        0.0,
        Vec3::ONE,
        false,
        None,
    );
    spawn_prop(
        "Hotel_Window_Glass",
        "cube",
        "hotel_glass_night",
        Vec3::new(0.0, 1.75, -4.28),
        0.0,
        Vec3::new(1.96, 1.82, 0.03),
        false,
        None,
    );
    spawn_prop(
        "Hotel_Curtain_Rod",
        "cube",
        "hotel_brass",
        Vec3::new(0.0, 2.86, -4.08),
        0.0,
        Vec3::new(2.75, 0.04, 0.04),
        false,
        None,
    );
    spawn_prop(
        "Hotel_Curtain_Left",
        "SM_Hotel_Curtain",
        "hotel_curtain",
        Vec3::new(-1.05, 1.62, -4.04),
        0.0,
        Vec3::ONE,
        false,
        None,
    );
    spawn_prop(
        "Hotel_Curtain_Right",
        "SM_Hotel_Curtain",
        "hotel_curtain",
        Vec3::new(1.05, 1.62, -4.04),
        0.0,
        Vec3::ONE,
        false,
        None,
    );

    // 3. Double Hotel Bed against Left Wall + 2 Pillows + Wall Painting above
    spawn_prop(
        "Hotel_Bed_Frame",
        "SM_Hotel_Bed_Frame",
        "hotel_dark_wood",
        Vec3::new(-2.45, 0.0, -0.35),
        90.0,
        Vec3::ONE,
        true,
        Some([1.15, 0.45, 0.98]),
    );
    spawn_prop(
        "Hotel_Bed_Mattress",
        "SM_Hotel_Bed_Mattress",
        "hotel_bedsheet",
        Vec3::new(-2.45, 0.0, -0.35),
        90.0,
        Vec3::ONE,
        false,
        None,
    );
    spawn_prop(
        "Hotel_Pillow_1",
        "SM_Hotel_Pillow",
        "hotel_pillow",
        Vec3::new(-3.20, 0.65, -0.76),
        92.0,
        Vec3::ONE,
        false,
        None,
    );
    spawn_prop(
        "Hotel_Pillow_2",
        "SM_Hotel_Pillow",
        "hotel_pillow",
        Vec3::new(-3.20, 0.65, 0.06),
        86.0,
        Vec3::ONE,
        false,
        None,
    );
    spawn_prop(
        "Hotel_Bed_Painting",
        "SM_Hotel_Frame",
        "hotel_painting",
        Vec3::new(-3.68, 1.88, -0.35),
        90.0,
        Vec3::new(1.25, 1.15, 1.0),
        false,
        None,
    );

    // 4. Nightstands + Dim Bedside Lamp (sole warm interior light source!)
    spawn_prop(
        "Hotel_Nightstand_North",
        "SM_Hotel_Nightstand",
        "hotel_dark_wood",
        Vec3::new(-3.36, 0.0, -1.78),
        90.0,
        Vec3::ONE,
        true,
        Some([0.28, 0.34, 0.32]),
    );
    spawn_prop(
        "Hotel_Nightstand_South",
        "SM_Hotel_Nightstand",
        "hotel_dark_wood",
        Vec3::new(-3.36, 0.0, 1.08),
        90.0,
        Vec3::ONE,
        true,
        Some([0.28, 0.34, 0.32]),
    );
    spawn_prop(
        "Hotel_Bedside_Lamp_Base",
        "SM_Hotel_Lamp_Base",
        "hotel_brass",
        Vec3::new(-3.34, 0.65, -1.78),
        0.0,
        Vec3::ONE,
        false,
        None,
    );
    spawn_prop(
        "Hotel_Bedside_Lamp_Shade",
        "SM_Hotel_Lamp_Shade",
        "hotel_lampshade_glow",
        Vec3::new(-3.34, 0.65, -1.78),
        0.0,
        Vec3::ONE,
        false,
        None,
    );

    // 5. Right Wall: Vintage Desk, Chair, Retro CRT TV, Hotel Phone & Wall Mirror
    spawn_prop(
        "Hotel_Desk",
        "SM_Hotel_Desk",
        "hotel_dark_wood",
        Vec3::new(3.26, 0.0, -0.55),
        -90.0,
        Vec3::ONE,
        true,
        Some([0.40, 0.40, 0.85]),
    );
    spawn_prop(
        "Hotel_Desk_Chair",
        "SM_Hotel_Chair",
        "hotel_dark_wood",
        Vec3::new(2.55, 0.0, -0.82),
        -108.0,
        Vec3::ONE,
        false,
        None,
    );
    spawn_prop(
        "Hotel_CRT_TV",
        "SM_Hotel_CRT_TV",
        "hotel_tv_chassis",
        Vec3::new(3.25, 0.79, -0.05),
        -96.0,
        Vec3::ONE,
        false,
        None,
    );
    spawn_prop(
        "Hotel_CRT_Screen",
        "SM_Hotel_CRT_Screen",
        "hotel_tv_screen",
        Vec3::new(3.25, 0.79, -0.05),
        -96.0,
        Vec3::ONE,
        false,
        None,
    );
    spawn_prop(
        "Hotel_Desk_Phone",
        "SM_Hotel_Phone",
        "hotel_tv_chassis",
        Vec3::new(3.26, 0.79, -0.98),
        -82.0,
        Vec3::ONE,
        false,
        None,
    );
    spawn_prop(
        "Hotel_Wall_Mirror",
        "SM_Hotel_Frame",
        "hotel_mirror",
        Vec3::new(3.68, 1.72, -0.60),
        -90.0,
        Vec3::new(1.10, 1.35, 1.0),
        false,
        None,
    );

    // 6. Corner Lounge Armchair + Coffee Table by the Window
    spawn_prop(
        "Hotel_Armchair",
        "SM_Hotel_Armchair",
        "hotel_armchair",
        Vec3::new(2.35, 0.0, -3.10),
        -38.0,
        Vec3::ONE,
        true,
        Some([0.48, 0.45, 0.46]),
    );
    spawn_prop(
        "Hotel_CoffeeTable",
        "SM_Hotel_CoffeeTable",
        "hotel_dark_wood",
        Vec3::new(1.45, 0.0, -2.55),
        0.0,
        Vec3::ONE,
        true,
        Some([0.36, 0.25, 0.36]),
    );

    // 7. Tall Wardrobe + Vintage Leather Suitcase + Entry Door (Room 204) + Bathroom Door
    spawn_prop(
        "Hotel_Wardrobe",
        "SM_Hotel_Wardrobe",
        "hotel_dark_wood",
        Vec3::new(-2.95, 0.0, 3.72),
        180.0,
        Vec3::ONE,
        true,
        Some([0.64, 1.08, 0.36]),
    );
    spawn_prop(
        "Hotel_Suitcase",
        "SM_Hotel_Suitcase",
        "hotel_leather",
        Vec3::new(-1.62, 0.0, 3.68),
        162.0,
        Vec3::ONE,
        false,
        None,
    );
    spawn_prop(
        "Hotel_Door_Room204",
        "SM_Hotel_Door",
        "hotel_dark_wood",
        Vec3::new(0.45, 0.0, 4.18),
        180.0,
        Vec3::ONE,
        false,
        None,
    );
    spawn_prop(
        "Hotel_Door_Bathroom",
        "SM_Hotel_Door",
        "hotel_dark_wood",
        Vec3::new(3.68, 0.0, 2.35),
        -90.0,
        Vec3::ONE,
        false,
        None,
    );

    // 8. Almost-Zero Light Yet Clearly Readable Dark Hotel Atmosphere!
    // (1 dim warm bedside lamp + 1 faint moonlight rim through the window + calibrated cool-night GI SkyLight)
    app.spawn_light_actor(
        "PointLight_BedsideLamp",
        Vec3::new(-3.26, 1.12, -1.78),
        Quat::IDENTITY,
        LightComponent::point([1.0, 0.72, 0.42], 1.25, 6.2),
    );
    app.spawn_light_actor(
        "SpotLight_WindowMoonlight",
        Vec3::new(0.0, 2.35, -3.95),
        Quat::from_euler(glam::EulerRot::YXZ, std::f32::consts::PI, -0.32, 0.0),
        LightComponent::spot([0.46, 0.60, 0.88], 0.75, 9.5, 22.0, 48.0),
    );
    app.spawn_light_actor(
        "SkyLight_HotelNight",
        Vec3::new(0.0, 2.95, 0.0),
        Quat::IDENTITY,
        LightComponent::sky_light([0.26, 0.32, 0.46], 0.34),
    );
    // Subtle directional moon bounce (very low intensity so 3D silhouettes remain readable in the dark!)
    let mut moon_lc = LightComponent::directional();
    moon_lc.color = [0.42, 0.52, 0.72];
    moon_lc.intensity = 0.24;
    app.spawn_light_actor(
        "DirectionalLight_MoonAmbient",
        Vec3::new(0.0, 6.0, -4.5),
        Quat::from_euler(glam::EulerRot::YXZ, 0.15, -0.55, 0.0),
        moon_lc,
    );

    // 9. Spawn Remy (`BP_HorrorSurvivor`) + `PlayerStart` right on the bedside rug where the wake-up cutscene begins!
    let wake_pos = Vec3::new(-0.35, 0.0, 0.20);
    let wake_rot = Quat::from_rotation_y(0.45);
    let hero = EditorApp::spawn_player_character_into_world(
        &app.ctx,
        &app.player_rig_parts,
        app.player_rig_scale,
        wake_pos,
    );
    if let Some(ent) = app.ctx.world.write().get_mut(hero) {
        ent.class_name = "BP_HorrorSurvivor".into();
        ent.transform.rotation = wake_rot;
    }
    app.set_player_visible_in_world(false);
    let ps_id = app.spawn_player_start(wake_pos, wake_rot);
    app.selected_entity = Some(ps_id);

    // 10. Install 4 atmospheric Resident Evil / Silent Hill 2-style Cameras + linked TriggerVolumes
    //     (automatically activate ONLY after the opening wake-up cutscene concludes!)
    spawn_hotel_room_204_cameras_and_triggers(&mut app.ctx.world.write());

    // Frame the dark 3D hotel room cleanly in Editor viewport
    app.camera.position = Vec3::new(2.6, 2.15, 3.2);
    app.camera.target = Vec3::new(-0.8, 1.05, -0.9);
    app.camera.fov_degrees = 48.0;

    serde_json::to_string_pretty(&*app.ctx.world.read()).unwrap_or_default()
}

/// Spawns 4 linked `CameraActor` + `TriggerVolume` zones covering the entire 3D Hotel Room 204:
/// 1. `Cam_Hotel_Bedside`   (Initial, Semi-Movente ±32° — frames the bed, lamp & wake-up rug)
/// 2. `Cam_Hotel_Window`    (Fixed — frames the rain-streaked night window, curtains & armchair)
/// 3. `Cam_Hotel_DeskTV`    (Semi-Movente ±40° — frames the vintage desk, CRT TV, phone & mirror)
/// 4. `Cam_Hotel_EntryDoor` (Fixed — frames Room 204 entry door, wardrobe, suitcase & bathroom door)
/// Because `SceneCameraDirector` is paused while `horror_intro_cutscene.active` is true, these
/// cameras engage seamlessly right after the opening wake-up cutscene fades to black!
pub fn spawn_hotel_room_204_cameras_and_triggers(world: &mut engine_core::world::World) {
    use engine_core::world::{CameraComponent, SceneCameraMode, TriggerComponent};

    let look_rot = |from: Vec3, to: Vec3| -> Quat {
        let fwd = (to - from).normalize_or_zero();
        if fwd.length_squared() < 1e-4 {
            return Quat::IDENTITY;
        }
        let yaw = (-fwd.x).atan2(-fwd.z);
        let pitch = fwd.y.clamp(-0.999, 0.999).asin();
        Quat::from_euler(glam::EulerRot::YXZ, yaw, pitch, 0.0)
    };

    struct CamZoneDef {
        cam_name: &'static str,
        trig_name: &'static str,
        cam_pos: Vec3,
        cam_look: Vec3,
        mode: SceneCameraMode,
        fov: f32,
        blend: f32,
        is_initial: bool,
        max_yaw: f32,
        max_pitch: f32,
        trig_pos: Vec3,
        trig_scale: Vec3,
        priority: i32,
    }

    let zones = [
        CamZoneDef {
            cam_name: "Cam_Hotel_Bedside",
            trig_name: "Trigger_Hotel_Bedside",
            cam_pos: Vec3::new(2.55, 2.38, 2.35),
            cam_look: Vec3::new(-1.35, 0.85, -0.45),
            mode: SceneCameraMode::LookAtPlayer,
            fov: 48.0,
            blend: 0.0,
            is_initial: true,
            max_yaw: 32.0,
            max_pitch: 22.0,
            trig_pos: Vec3::new(-0.95, 1.10, 0.25),
            trig_scale: Vec3::new(3.40, 2.40, 3.30),
            priority: 1,
        },
        CamZoneDef {
            cam_name: "Cam_Hotel_Window",
            trig_name: "Trigger_Hotel_Window",
            cam_pos: Vec3::new(-2.80, 2.22, -2.55),
            cam_look: Vec3::new(1.15, 1.05, -3.15),
            mode: SceneCameraMode::Fixed,
            fov: 46.0,
            blend: 0.0,
            is_initial: false,
            max_yaw: 25.0,
            max_pitch: 20.0,
            trig_pos: Vec3::new(0.20, 1.10, -2.95),
            trig_scale: Vec3::new(5.80, 2.40, 2.50),
            priority: 2,
        },
        CamZoneDef {
            cam_name: "Cam_Hotel_DeskTV",
            trig_name: "Trigger_Hotel_DeskTV",
            cam_pos: Vec3::new(-0.65, 2.08, -2.70),
            cam_look: Vec3::new(2.95, 1.02, -0.55),
            mode: SceneCameraMode::LookAtPlayer,
            fov: 46.0,
            blend: 0.0,
            is_initial: false,
            max_yaw: 40.0,
            max_pitch: 25.0,
            trig_pos: Vec3::new(2.05, 1.10, -0.45),
            trig_scale: Vec3::new(2.70, 2.40, 3.10),
            priority: 2,
        },
        CamZoneDef {
            cam_name: "Cam_Hotel_EntryDoor",
            trig_name: "Trigger_Hotel_EntryDoor",
            cam_pos: Vec3::new(2.85, 2.46, 0.15),
            cam_look: Vec3::new(-0.55, 1.05, 3.65),
            mode: SceneCameraMode::Fixed,
            fov: 50.0,
            blend: 0.0,
            is_initial: false,
            max_yaw: 25.0,
            max_pitch: 20.0,
            trig_pos: Vec3::new(0.25, 1.10, 2.85),
            trig_scale: Vec3::new(5.80, 2.40, 2.40),
            priority: 2,
        },
    ];

    for z in zones {
        if world.find_by_name(z.cam_name).is_none() {
            let mut cam_c = CameraComponent::default();
            cam_c.mode = z.mode;
            cam_c.fov_degrees = z.fov;
            cam_c.blend_time_sec = z.blend;
            cam_c.is_initial_camera = z.is_initial;
            cam_c.priority = z.priority;
            cam_c.tracking_speed = 3.8;
            cam_c.target_offset_y = 1.22;
            cam_c.max_yaw_deg = z.max_yaw;
            cam_c.max_pitch_deg = z.max_pitch;

            let cam_ent = Entity::new(z.cam_name)
                .with_camera(cam_c)
                .with_transform(Transform {
                    position: z.cam_pos,
                    rotation: look_rot(z.cam_pos, z.cam_look),
                    scale: Vec3::ONE,
                })
                .with_tag("HotelCamera");
            world.spawn(cam_ent);
        }

        if world.find_by_name(z.trig_name).is_none() {
            let mut trig_c = TriggerComponent::default();
            trig_c.linked_camera = Some(z.cam_name.into());
            trig_c.priority = z.priority;
            trig_c.hysteresis_margin = 0.22;

            let trig_ent = Entity::new(z.trig_name)
                .with_trigger(trig_c)
                .with_transform(Transform {
                    position: z.trig_pos,
                    rotation: Quat::IDENTITY,
                    scale: z.trig_scale,
                })
                .with_tag("HotelCameraTrigger");
            world.spawn(trig_ent);
        }
    }

    // Place the UE5 Level Sequence Cutscene Actor (`Cutscene_HotelWakeUp`) directly in the scene
    // so the user can toggle `AutoPlay`, edit dialogue/duration in Details, or trigger it from the Level Blueprint!
    if world.find_by_name("Cutscene_HotelWakeUp").is_none() {
        let cs_ent = Entity::new("Cutscene_HotelWakeUp")
            .with_class("CutsceneActor")
            .with_cutscene(engine_core::world::CutsceneComponent::default())
            .with_transform(Transform::from_xyz(-0.8, 1.4, -0.4))
            .with_tag("CutsceneActor");
        world.spawn(cs_ent);
    }
}

/// Builds the UE5 Level Blueprint (`BP_Level_HotelRoom204`) exposing the Cutscene Actor playback graph.
pub fn make_hotel_room_level_blueprint() -> engine_scripting::BlueprintGraph {
    use engine_scripting::{BlueprintGraph, BlueprintNodeKind, BlueprintVariable, PinType};
    use serde_json::json;

    let mut g = BlueprintGraph::new("BP_Level_HotelRoom204");
    g.parent_class = "LevelScriptActor".into();
    let mut v_auto = BlueprintVariable::new("AutoPlayIntroCutscene", PinType::Bool);
    v_auto.default_value = json!(true);
    v_auto.category = "Cutscene".into();
    v_auto.instance_editable = true;
    g.add_variable(v_auto);

    g.add_comment(
        "Level Blueprint — Gestione Cutscene Iniziale (Cutscene_HotelWakeUp)",
        [20.0, 20.0],
        [780.0, 220.0],
        [168, 112, 34],
    );
    let n_beg = g.add_node(
        "Event BeginPlay",
        [48.0, 80.0],
        BlueprintNodeKind::EventBeginPlay,
    );
    let n_get = g.add_node(
        "Get AutoPlayIntroCutscene",
        [48.0, 160.0],
        BlueprintNodeKind::GetVariable {
            name: "AutoPlayIntroCutscene".into(),
        },
    );
    let n_br = g.add_node("Branch", [272.0, 80.0], BlueprintNodeKind::Branch);
    let n_play = g.add_node(
        "Play Cutscene (Cutscene_HotelWakeUp)",
        [512.0, 80.0],
        BlueprintNodeKind::PlayCutscene {
            cutscene_actor: "Cutscene_HotelWakeUp".into(),
        },
    );
    g.connect(n_beg, "exec_out", n_br, "exec_in");
    g.connect(n_get, "value", n_br, "condition");
    g.connect(n_br, "true", n_play, "exec_in");
    g.compile();
    g
}
