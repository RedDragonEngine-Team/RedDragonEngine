//! Procedural Victorian Gothic 3D Mesh Library (	emplates/victorian_meshes.rs).

use engine_core::mesh::{MeshData, Vertex};
use glam::Vec3;

// 2. PROCEDURAL VICTORIAN GOTHIC 3D MESH BUILDER
// ============================================================================

struct MeshBuilder {
    verts: Vec<Vertex>,
    indices: Vec<u32>,
}

impl MeshBuilder {
    fn new() -> Self {
        Self {
            verts: Vec::new(),
            indices: Vec::new(),
        }
    }

    fn add_box(&mut self, center: Vec3, half: Vec3, color: [f32; 4]) {
        let c = center;
        let h = half;
        let faces: [([f32; 3], [[f32; 3]; 4]); 6] = [
            (
                [0.0, 0.0, 1.0],
                [
                    [c.x - h.x, c.y - h.y, c.z + h.z],
                    [c.x + h.x, c.y - h.y, c.z + h.z],
                    [c.x + h.x, c.y + h.y, c.z + h.z],
                    [c.x - h.x, c.y + h.y, c.z + h.z],
                ],
            ),
            (
                [0.0, 0.0, -1.0],
                [
                    [c.x + h.x, c.y - h.y, c.z - h.z],
                    [c.x - h.x, c.y - h.y, c.z - h.z],
                    [c.x - h.x, c.y + h.y, c.z - h.z],
                    [c.x + h.x, c.y + h.y, c.z - h.z],
                ],
            ),
            (
                [1.0, 0.0, 0.0],
                [
                    [c.x + h.x, c.y - h.y, c.z + h.z],
                    [c.x + h.x, c.y - h.y, c.z - h.z],
                    [c.x + h.x, c.y + h.y, c.z - h.z],
                    [c.x + h.x, c.y + h.y, c.z + h.z],
                ],
            ),
            (
                [-1.0, 0.0, 0.0],
                [
                    [c.x - h.x, c.y - h.y, c.z - h.z],
                    [c.x - h.x, c.y - h.y, c.z + h.z],
                    [c.x - h.x, c.y + h.y, c.z + h.z],
                    [c.x - h.x, c.y + h.y, c.z - h.z],
                ],
            ),
            (
                [0.0, 1.0, 0.0],
                [
                    [c.x - h.x, c.y + h.y, c.z + h.z],
                    [c.x + h.x, c.y + h.y, c.z + h.z],
                    [c.x + h.x, c.y + h.y, c.z - h.z],
                    [c.x - h.x, c.y + h.y, c.z - h.z],
                ],
            ),
            (
                [0.0, -1.0, 0.0],
                [
                    [c.x - h.x, c.y - h.y, c.z - h.z],
                    [c.x + h.x, c.y - h.y, c.z - h.z],
                    [c.x + h.x, c.y - h.y, c.z + h.z],
                    [c.x - h.x, c.y - h.y, c.z + h.z],
                ],
            ),
        ];
        let uvs = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
        for (n, corners) in faces {
            let base = self.verts.len() as u32;
            for (p, uv) in corners.iter().zip(uvs.iter()) {
                self.verts.push(Vertex {
                    position: *p,
                    normal: n,
                    uv: *uv,
                    color,
                });
            }
            self.indices
                .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }

    fn add_cylinder(
        &mut self,
        base_center: Vec3,
        r_bot: f32,
        r_top: f32,
        height: f32,
        segs: u32,
        flute: f32,
        color: [f32; 4],
    ) {
        let base_idx = self.verts.len() as u32;
        for i in 0..=segs {
            let u = i as f32 / segs as f32;
            let a = u * std::f32::consts::TAU;
            let f_mod = 1.0 - flute * (a * 10.0).cos().abs();
            let (ca, sa) = (a.cos(), a.sin());
            let rb = r_bot * f_mod;
            let rt = r_top * f_mod;
            self.verts.push(Vertex {
                position: [
                    base_center.x + ca * rb,
                    base_center.y,
                    base_center.z + sa * rb,
                ],
                normal: [ca, 0.0, sa],
                uv: [u * 2.0, 1.0],
                color,
            });
            self.verts.push(Vertex {
                position: [
                    base_center.x + ca * rt,
                    base_center.y + height,
                    base_center.z + sa * rt,
                ],
                normal: [ca, 0.0, sa],
                uv: [u * 2.0, 0.0],
                color,
            });
        }
        for i in 0..segs {
            let b = base_idx + i * 2;
            self.indices
                .extend_from_slice(&[b, b + 2, b + 3, b, b + 3, b + 1]);
        }
    }

    fn finish(self, name: &str) -> MeshData {
        MeshData::new(name, self.verts, self.indices)
    }
}

pub(super) fn build_fluted_column_mesh() -> MeshData {
    let mut b = MeshBuilder::new();
    let c = [1.0; 4];
    // Stepped Victorian plinth
    b.add_box(Vec3::new(0.0, 0.16, 0.0), Vec3::new(0.46, 0.16, 0.46), c);
    b.add_box(Vec3::new(0.0, 0.38, 0.0), Vec3::new(0.38, 0.08, 0.38), c);
    // Fluted cylindrical shaft
    b.add_cylinder(Vec3::new(0.0, 0.46, 0.0), 0.30, 0.27, 4.10, 20, 0.06, c);
    // Layered Corinthian capital
    b.add_box(Vec3::new(0.0, 4.62, 0.0), Vec3::new(0.36, 0.08, 0.36), c);
    b.add_box(Vec3::new(0.0, 4.80, 0.0), Vec3::new(0.48, 0.12, 0.48), c);
    b.finish("vic_fluted_column")
}

pub(super) fn build_gothic_arch_mesh() -> MeshData {
    let mut b = MeshBuilder::new();
    let c = [1.0; 4];
    let span = 4.9;
    let steps = 12;
    for i in 0..steps {
        let t0 = i as f32 / steps as f32;
        let t1 = (i + 1) as f32 / steps as f32;
        let tm = 0.5 * (t0 + t1);
        let x = (tm * 2.0 - 1.0) * span;
        // Pointed Gothic lancet profile
        let arch_y = 3.55 + (1.0 - (tm * 2.0 - 1.0).abs().powf(1.45)) * 1.38;
        b.add_box(
            Vec3::new(x, arch_y, 0.0),
            Vec3::new(span / steps as f32 + 0.08, 0.22, 0.24),
            c,
        );
    }
    b.finish("vic_gothic_arch")
}

pub(super) fn build_chandelier_mesh() -> MeshData {
    let mut b = MeshBuilder::new();
    let iron = [0.22, 0.22, 0.24, 1.0];
    let wax = [0.95, 0.90, 0.76, 1.0];
    // Hanging chain & central finial
    b.add_cylinder(Vec3::new(0.0, 0.0, 0.0), 0.04, 0.04, 1.55, 8, 0.0, iron);
    b.add_cylinder(Vec3::new(0.0, -0.25, 0.0), 0.14, 0.06, 0.35, 10, 0.0, iron);
    // Wrought-iron ring & 6 candle arms
    for k in 0..6 {
        let a = (k as f32 / 6.0) * std::f32::consts::TAU;
        let (ca, sa) = (a.cos(), a.sin());
        let tip = Vec3::new(ca * 0.72, -0.08, sa * 0.72);
        // Arm spoke
        b.add_box(
            tip * 0.5 + Vec3::new(0.0, -0.08, 0.0),
            Vec3::new(0.36 * ca.abs().max(0.08), 0.03, 0.36 * sa.abs().max(0.08)),
            iron,
        );
        // Candle cup
        b.add_cylinder(
            tip - Vec3::new(0.0, 0.04, 0.0),
            0.07,
            0.09,
            0.04,
            8,
            0.0,
            iron,
        );
        // Wax candle
        b.add_cylinder(tip, 0.032, 0.028, 0.22, 8, 0.0, wax);
    }
    b.finish("vic_chandelier")
}

pub(super) fn build_fireplace_mesh() -> MeshData {
    let mut b = MeshBuilder::new();
    let stone = [1.0; 4];
    let dark = [0.10, 0.08, 0.08, 1.0];
    // Left & right carved stone jambs
    b.add_box(
        Vec3::new(-0.92, 0.85, 0.0),
        Vec3::new(0.32, 0.85, 0.42),
        stone,
    );
    b.add_box(
        Vec3::new(0.92, 0.85, 0.0),
        Vec3::new(0.32, 0.85, 0.42),
        stone,
    );
    // Hearth floor slab & dark firebox back
    b.add_box(
        Vec3::new(0.0, 0.08, 0.08),
        Vec3::new(1.38, 0.08, 0.56),
        stone,
    );
    b.add_box(
        Vec3::new(0.0, 0.75, -0.26),
        Vec3::new(0.68, 0.72, 0.14),
        dark,
    );
    // Grand mantel frieze & projecting top shelf
    b.add_box(
        Vec3::new(0.0, 1.62, 0.02),
        Vec3::new(1.32, 0.24, 0.46),
        stone,
    );
    b.add_box(
        Vec3::new(0.0, 1.92, 0.08),
        Vec3::new(1.48, 0.10, 0.54),
        stone,
    );
    // Tall chimney breast up to ceiling
    b.add_box(
        Vec3::new(0.0, 3.45, -0.08),
        Vec3::new(1.12, 1.48, 0.36),
        stone,
    );
    // Charred logs inside firebox
    b.add_box(
        Vec3::new(-0.12, 0.24, 0.02),
        Vec3::new(0.32, 0.07, 0.08),
        [0.16, 0.09, 0.06, 1.0],
    );
    b.add_box(
        Vec3::new(0.10, 0.32, -0.02),
        Vec3::new(0.28, 0.07, 0.08),
        [0.18, 0.09, 0.06, 1.0],
    );
    b.finish("vic_fireplace")
}

pub(super) fn build_grandfather_clock_mesh() -> MeshData {
    let mut b = MeshBuilder::new();
    let wood = [0.32, 0.19, 0.12, 1.0];
    let brass = [0.85, 0.68, 0.24, 1.0];
    let dial = [0.90, 0.86, 0.74, 1.0];
    // Plinth base
    b.add_box(Vec3::new(0.0, 0.22, 0.0), Vec3::new(0.36, 0.22, 0.24), wood);
    // Waist case
    b.add_box(Vec3::new(0.0, 1.05, 0.0), Vec3::new(0.27, 0.62, 0.20), wood);
    // Brass pendulum disk visible on front
    b.add_cylinder(Vec3::new(0.0, 0.82, 0.21), 0.06, 0.06, 0.02, 10, 0.0, brass);
    // Hood & crown pediment
    b.add_box(Vec3::new(0.0, 1.96, 0.0), Vec3::new(0.34, 0.32, 0.24), wood);
    b.add_box(Vec3::new(0.0, 2.34, 0.0), Vec3::new(0.38, 0.08, 0.26), wood);
    // Clock dial face
    b.add_box(
        Vec3::new(0.0, 1.96, 0.245),
        Vec3::new(0.20, 0.20, 0.015),
        dial,
    );
    // Clock hands
    b.add_box(
        Vec3::new(0.0, 2.02, 0.262),
        Vec3::new(0.012, 0.08, 0.008),
        [0.05, 0.05, 0.05, 1.0],
    );
    b.add_box(
        Vec3::new(0.05, 1.96, 0.262),
        Vec3::new(0.06, 0.012, 0.008),
        [0.05, 0.05, 0.05, 1.0],
    );
    b.finish("vic_grandfather_clock")
}

pub(super) fn build_packed_bookshelf_mesh() -> MeshData {
    let mut b = MeshBuilder::new();
    let wood = [0.28, 0.16, 0.10, 1.0];
    // Frame (sides, back, top crown, 5 shelves)
    b.add_box(
        Vec3::new(-0.92, 1.45, 0.0),
        Vec3::new(0.06, 1.45, 0.26),
        wood,
    );
    b.add_box(
        Vec3::new(0.92, 1.45, 0.0),
        Vec3::new(0.06, 1.45, 0.26),
        wood,
    );
    b.add_box(
        Vec3::new(0.0, 1.45, -0.22),
        Vec3::new(0.92, 1.45, 0.04),
        wood,
    );
    b.add_box(
        Vec3::new(0.0, 2.94, 0.03),
        Vec3::new(1.04, 0.09, 0.31),
        wood,
    );
    let book_colors: [[f32; 4]; 5] = [
        [0.42, 0.10, 0.10, 1.0],
        [0.12, 0.24, 0.16, 1.0],
        [0.14, 0.16, 0.30, 1.0],
        [0.36, 0.24, 0.10, 1.0],
        [0.24, 0.14, 0.20, 1.0],
    ];
    for s in 0..5 {
        let sy = 0.22 + s as f32 * 0.56;
        b.add_box(Vec3::new(0.0, sy, 0.0), Vec3::new(0.88, 0.035, 0.24), wood);
        // Pack antique leather-bound books along each shelf
        let mut bx = -0.78;
        let mut bi = s * 7;
        while bx < 0.76 {
            let bw = 0.045 + (bi % 3) as f32 * 0.015;
            let bh = 0.28 + ((bi * 3) % 4) as f32 * 0.035;
            if bi % 9 != 4 {
                let col = book_colors[bi % book_colors.len()];
                b.add_box(
                    Vec3::new(bx, sy + 0.035 + bh * 0.5, 0.02),
                    Vec3::new(bw * 0.5, bh * 0.5, 0.16),
                    col,
                );
            }
            bx += bw + 0.012;
            bi += 1;
        }
    }
    b.finish("vic_bookshelf_filled")
}

pub(super) fn build_wall_sconce_mesh() -> MeshData {
    let mut b = MeshBuilder::new();
    let brass = [0.68, 0.52, 0.20, 1.0];
    let wax = [0.95, 0.90, 0.75, 1.0];
    // Backplate, curved arm, bobeche cup & candle
    b.add_box(
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(0.07, 0.16, 0.025),
        brass,
    );
    b.add_box(
        Vec3::new(0.0, -0.02, 0.11),
        Vec3::new(0.02, 0.02, 0.11),
        brass,
    );
    b.add_cylinder(Vec3::new(0.0, 0.0, 0.20), 0.055, 0.07, 0.03, 10, 0.0, brass);
    b.add_cylinder(Vec3::new(0.0, 0.03, 0.20), 0.026, 0.022, 0.18, 8, 0.0, wax);
    b.finish("vic_wall_sconce")
}

pub(super) fn build_gothic_window_mesh() -> MeshData {
    let mut b = MeshBuilder::new();
    let frame = [0.16, 0.13, 0.12, 1.0];
    // Tall Gothic stone/wood frame + vertical & horizontal mullions
    b.add_box(
        Vec3::new(-0.78, 0.0, 0.0),
        Vec3::new(0.08, 1.45, 0.10),
        frame,
    );
    b.add_box(
        Vec3::new(0.78, 0.0, 0.0),
        Vec3::new(0.08, 1.45, 0.10),
        frame,
    );
    b.add_box(
        Vec3::new(0.0, -1.42, 0.0),
        Vec3::new(0.86, 0.08, 0.12),
        frame,
    );
    b.add_box(
        Vec3::new(0.0, 1.42, 0.0),
        Vec3::new(0.86, 0.10, 0.12),
        frame,
    );
    b.add_box(
        Vec3::new(0.0, 0.0, 0.02),
        Vec3::new(0.04, 1.40, 0.05),
        frame,
    );
    b.add_box(
        Vec3::new(0.0, 0.45, 0.02),
        Vec3::new(0.76, 0.04, 0.05),
        frame,
    );
    b.add_box(
        Vec3::new(0.0, -0.45, 0.02),
        Vec3::new(0.76, 0.04, 0.05),
        frame,
    );
    b.finish("vic_window_gothic")
}

pub(super) fn build_antique_typewriter_mesh() -> MeshData {
    let mut b = MeshBuilder::new();
    let iron = [0.14, 0.14, 0.16, 1.0];
    let keys = [0.85, 0.82, 0.72, 1.0];
    let paper = [0.92, 0.89, 0.78, 1.0];
    // Heavy cast-iron body
    b.add_box(Vec3::new(0.0, 0.08, 0.0), Vec3::new(0.22, 0.08, 0.18), iron);
    // Sloped keybank
    b.add_box(
        Vec3::new(0.0, 0.07, 0.14),
        Vec3::new(0.18, 0.035, 0.08),
        keys,
    );
    // Carriage roller
    b.add_box(
        Vec3::new(0.0, 0.18, -0.07),
        Vec3::new(0.26, 0.045, 0.045),
        iron,
    );
    // Paper sheet sticking up from carriage
    b.add_box(
        Vec3::new(0.0, 0.28, -0.09),
        Vec3::new(0.13, 0.10, 0.008),
        paper,
    );
    b.finish("vic_typewriter")
}

pub(super) fn build_ornate_door_mesh() -> MeshData {
    let mut b = MeshBuilder::new();
    let oak = [0.30, 0.18, 0.11, 1.0];
    let trim = [0.22, 0.13, 0.08, 1.0];
    let brass = [0.85, 0.68, 0.22, 1.0];
    // Main double-leaf slab
    b.add_box(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.92, 1.42, 0.08), oak);
    // Carved recessed panel moldings (4 panels)
    for sx in [-0.44, 0.44] {
        for sy in [-0.62, 0.56] {
            b.add_box(Vec3::new(sx, sy, 0.09), Vec3::new(0.30, 0.44, 0.025), trim);
        }
    }
    // Center stile + brass handles
    b.add_box(Vec3::new(0.0, 0.0, 0.09), Vec3::new(0.04, 1.40, 0.02), trim);
    b.add_box(
        Vec3::new(-0.12, -0.08, 0.12),
        Vec3::new(0.035, 0.12, 0.04),
        brass,
    );
    b.add_box(
        Vec3::new(0.12, -0.08, 0.12),
        Vec3::new(0.035, 0.12, 0.04),
        brass,
    );
    b.finish("vic_ornate_door")
}
