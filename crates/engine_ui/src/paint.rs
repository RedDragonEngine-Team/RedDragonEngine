//! Retained Batched UI Paint Engine (`engine_ui::paint`).
//!
//! Compiles resolved `UiDrawCommand`s into compact GPU-ready vertex/index buffers and minimal
//! `UiPaintBatch` draw calls by coalescing adjacent primitives sharing the same `(clip_rect, texture_id)`.
//! Supports buffer reuse across frames (zero per-frame heap reallocations once warmed up) and
//! 9-slice quad subdivision preserving sharp corners at arbitrary sizes.

use crate::style::NineSlice;
use crate::{ShapeKind, UiColor, UiDrawCommand, UiRect, WidgetKind};
use serde::{Deserialize, Serialize};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::num::NonZeroU64;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_GEOMETRY_REVISION: AtomicU64 = AtomicU64::new(1);

fn next_geometry_revision() -> NonZeroU64 {
    let mut revision = NEXT_GEOMETRY_REVISION.load(Ordering::Relaxed);
    loop {
        let next = revision
            .checked_add(1)
            .expect("UI geometry revision exhausted");
        match NEXT_GEOMETRY_REVISION.compare_exchange_weak(
            revision,
            next,
            Ordering::Relaxed,
            Ordering::Relaxed,
        ) {
            Ok(_) => {
                return NonZeroU64::new(revision).expect("UI geometry revision must be nonzero")
            }
            Err(current) => revision = current,
        }
    }
}

/// Compact GPU UI vertex with gamma-encoded premultiplied RGBA8 color.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct UiPaintVertex {
    pub pos: [f32; 2],
    pub uv: [f32; 2],
    pub color: [u8; 4],
}

/// Coalesced GPU draw batch sharing clip rect and texture binding.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct UiPaintBatch {
    pub clip_rect: UiRect,
    pub texture_id: u32,
    pub index_offset: u32,
    pub index_count: u32,
}

/// Telemetry emitted by `UiPaintCompiler` for the UI Profiler & benchmarks.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct UiPaintStats {
    pub input_commands: usize,
    pub culled_commands: usize,
    pub draw_calls: usize,
    pub batch_merges: usize,
    pub vertex_count: usize,
    pub index_count: usize,
    /// Bytes emitted into CPU geometry for this compile. GPU writes are measured by the renderer.
    pub upload_bytes: usize,
    pub paint_us: u64,
    pub cache_hits: u64,
    pub cache_misses: u64,
}

/// Subdivides a `NineSlice` rectangle into 9 `(screen_rect, [u0, v0, u1, v1])` quads so corners
/// never distort when stretched to any target size.
pub fn subdivide_nine_slice(
    rect: UiRect,
    slice: NineSlice,
    tex_w: f32,
    tex_h: f32,
) -> [(UiRect, [f32; 4]); 9] {
    let tw = tex_w.max(1.0);
    let th = tex_h.max(1.0);
    let l = slice.left.min(rect.width * 0.5).max(0.0);
    let r = slice.right.min(rect.width * 0.5).max(0.0);
    let t = slice.top.min(rect.height * 0.5).max(0.0);
    let b = slice.bottom.min(rect.height * 0.5).max(0.0);

    let xs = [
        rect.x,
        rect.x + l,
        rect.x + rect.width - r,
        rect.x + rect.width,
    ];
    let ys = [
        rect.y,
        rect.y + t,
        rect.y + rect.height - b,
        rect.y + rect.height,
    ];
    let us = [
        0.0,
        (slice.left / tw).clamp(0.0, 0.5),
        (1.0 - slice.right / tw).clamp(0.5, 1.0),
        1.0,
    ];
    let vs = [
        0.0,
        (slice.top / th).clamp(0.0, 0.5),
        (1.0 - slice.bottom / th).clamp(0.5, 1.0),
        1.0,
    ];

    let mut out = [(
        UiRect {
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: 0.0,
        },
        [0.0; 4],
    ); 9];
    let mut idx = 0;
    for row in 0..3 {
        for col in 0..3 {
            out[idx] = (
                UiRect {
                    x: xs[col],
                    y: ys[row],
                    width: (xs[col + 1] - xs[col]).max(0.0),
                    height: (ys[row + 1] - ys[row]).max(0.0),
                },
                [us[col], vs[row], us[col + 1], vs[row + 1]],
            );
            idx += 1;
        }
    }
    out
}

#[inline]
fn pack_color(c: UiColor, opacity: f32) -> [u8; 4] {
    let quantize = |channel: f32| (channel.clamp(0.0, 1.0) * 255.0) as u8;
    ecolor::Color32::from_rgba_unmultiplied(
        quantize(c.r),
        quantize(c.g),
        quantize(c.b),
        quantize(c.a * opacity),
    )
    .to_array()
}

/// Retained batched UI paint compiler with reusable vertex/index buffers and dirty-skipping cache.
#[derive(Debug, Default)]
pub struct UiPaintCompiler {
    vertices: Vec<UiPaintVertex>,
    indices: Vec<u32>,
    batches: Vec<UiPaintBatch>,
    pub stats: UiPaintStats,
    last_revision: u64,
    last_viewport: Option<UiRect>,
    geometry_revision: Option<NonZeroU64>,
    dirty: bool,
}

impl UiPaintCompiler {
    pub fn new() -> Self {
        Self {
            dirty: true,
            ..Default::default()
        }
    }

    pub fn invalidate(&mut self) {
        self.dirty = true;
    }

    pub fn vertices(&self) -> &[UiPaintVertex] {
        &self.vertices
    }

    pub fn indices(&self) -> &[u32] {
        &self.indices
    }

    pub fn batches(&self) -> &[UiPaintBatch] {
        &self.batches
    }

    /// Identifies this compiled geometry across compiler instances and renderer frame slots.
    pub fn geometry_revision(&self) -> Option<NonZeroU64> {
        self.geometry_revision
    }

    /// Compiles `commands` into coalesced GPU draw batches, culling off-screen widgets and reusing
    /// vertex/index buffers. When `revision` matches the last compiled revision and `!dirty`,
    /// skips tessellation completely in O(1) (`paint_us == 0`, `upload_bytes == 0`).
    pub fn compile(
        &mut self,
        commands: &[UiDrawCommand],
        viewport: UiRect,
        revision: u64,
    ) -> UiPaintStats {
        if !self.dirty && revision == self.last_revision && self.last_viewport == Some(viewport) {
            self.stats.paint_us = 0;
            self.stats.upload_bytes = 0;
            self.stats.cache_hits += 1;
            return self.stats;
        }

        let t0 = std::time::Instant::now();
        self.vertices.clear();
        self.indices.clear();
        self.batches.clear();

        let mut culled = 0usize;
        let mut merges = 0usize;

        for cmd in commands {
            let r = cmd.resolved_rect;
            if cmd.opacity <= 0.001 || r.width <= 0.0 || r.height <= 0.0 {
                culled += 1;
                continue;
            }
            if r.intersect(viewport).is_none() {
                culled += 1;
                continue;
            }

            let tex_id = match &cmd.kind {
                WidgetKind::Image { asset_path, .. } if !asset_path.is_empty() => {
                    let mut h = DefaultHasher::new();
                    asset_path.hash(&mut h);
                    (h.finish() as u32).max(1)
                }
                WidgetKind::Text { .. } | WidgetKind::RichText { .. } => 1, // Font atlas texture slot
                _ => 0, // Solid / vector untextured white-pixel slot
            };

            let start_idx = self.indices.len() as u32;

            // Emit background quad (or shape tessellation)
            match &cmd.kind {
                WidgetKind::Shape {
                    kind,
                    fill,
                    stroke,
                    stroke_width,
                } => {
                    self.emit_shape(r, kind, *fill, *stroke, *stroke_width, cmd.opacity);
                }
                WidgetKind::ProgressBar {
                    value,
                    min,
                    max,
                    fill_color,
                    ..
                } => {
                    self.push_quad(r, pack_color(cmd.style.background, cmd.opacity));
                    let frac = ((*value - *min) / (*max - *min).max(0.0001)).clamp(0.0, 1.0);
                    if frac > 0.0 {
                        let fill_r = UiRect {
                            width: r.width * frac,
                            ..r
                        };
                        self.push_quad(fill_r, pack_color(*fill_color, cmd.opacity));
                    }
                }
                WidgetKind::Text { content, color, .. }
                | WidgetKind::RichText { content, color, .. } => {
                    // 1 quad per non-whitespace glyph (batched on font atlas tex_id=1)
                    let col = pack_color(*color, cmd.opacity);
                    let glyphs = content
                        .chars()
                        .filter(|c| !c.is_whitespace())
                        .count()
                        .min(128);
                    let gw = (r.width / glyphs.max(1) as f32).min(12.0).max(2.0);
                    for i in 0..glyphs {
                        let gr = UiRect {
                            x: r.x + i as f32 * gw,
                            y: r.y,
                            width: gw,
                            height: r.height.min(18.0),
                        };
                        self.push_quad(gr, col);
                    }
                }
                WidgetKind::GaugeBar { config } => {
                    let poly = crate::advanced_system::build_chamfer_skew_polygon(
                        r,
                        config.chamfer,
                        config.skew_x,
                    );
                    self.push_polygon_abs(&poly, pack_color(cmd.style.background, cmd.opacity));
                    if let Some(trail) = config.trail_value {
                        let tf = config.normalized(trail).clamp(0.0, 1.0);
                        let vf = config.normalized(config.value).clamp(0.0, 1.0);
                        if tf > vf + 0.004 {
                            let tr = UiRect {
                                width: r.width * tf,
                                ..r
                            };
                            let tpoly = crate::advanced_system::build_chamfer_skew_polygon(
                                tr,
                                config.chamfer,
                                config.skew_x,
                            );
                            self.push_polygon_abs(
                                &tpoly,
                                pack_color(config.trail_color, cmd.opacity),
                            );
                        }
                    }
                    let frac = config.normalized(config.value).clamp(0.0, 1.0);
                    if frac > 0.002 {
                        let fill_c = crate::advanced_system::sample_gradient(
                            &config.fill_gradient,
                            frac,
                            config.fill_color,
                        );
                        let fr = UiRect {
                            width: r.width * frac,
                            ..r
                        };
                        let fpoly = crate::advanced_system::build_chamfer_skew_polygon(
                            fr,
                            config.chamfer,
                            config.skew_x,
                        );
                        self.push_polygon_abs(&fpoly, pack_color(fill_c, cmd.opacity));
                    }
                }
                WidgetKind::Spacer => {
                    culled += 1;
                    continue;
                }
                _ => {
                    self.push_quad(r, pack_color(cmd.style.background, cmd.opacity));
                    if cmd.style.border_width > 0.0 && cmd.style.border_color.a > 0.01 {
                        self.emit_border(
                            r,
                            cmd.style.border_width,
                            pack_color(cmd.style.border_color, cmd.opacity),
                        );
                    }
                }
            }

            let emitted = self.indices.len() as u32 - start_idx;
            if emitted == 0 {
                continue;
            }

            let eff_clip = cmd.clip_rect.unwrap_or(viewport);
            // Coalesce with previous batch if clip_rect & texture_id match!
            if let Some(last) = self.batches.last_mut() {
                if last.texture_id == tex_id && rect_eq(last.clip_rect, eff_clip) {
                    last.index_count += emitted;
                    merges += 1;
                    continue;
                }
            }
            self.batches.push(UiPaintBatch {
                clip_rect: eff_clip,
                texture_id: tex_id,
                index_offset: start_idx,
                index_count: emitted,
            });
        }

        let upload_bytes = self.vertices.len() * std::mem::size_of::<UiPaintVertex>()
            + self.indices.len() * std::mem::size_of::<u32>();

        self.last_revision = revision;
        self.last_viewport = Some(viewport);
        self.geometry_revision = Some(next_geometry_revision());
        self.dirty = false;
        self.stats = UiPaintStats {
            input_commands: commands.len(),
            culled_commands: culled,
            draw_calls: self.batches.len(),
            batch_merges: merges,
            vertex_count: self.vertices.len(),
            index_count: self.indices.len(),
            upload_bytes,
            paint_us: t0.elapsed().as_micros() as u64,
            cache_hits: self.stats.cache_hits,
            cache_misses: self.stats.cache_misses + 1,
        };
        self.stats
    }

    fn push_quad(&mut self, r: UiRect, color: [u8; 4]) {
        let base = self.vertices.len() as u32;
        self.vertices.extend_from_slice(&[
            UiPaintVertex {
                pos: [r.x, r.y],
                uv: [0.0, 0.0],
                color,
            },
            UiPaintVertex {
                pos: [r.x + r.width, r.y],
                uv: [1.0, 0.0],
                color,
            },
            UiPaintVertex {
                pos: [r.x + r.width, r.y + r.height],
                uv: [1.0, 1.0],
                color,
            },
            UiPaintVertex {
                pos: [r.x, r.y + r.height],
                uv: [0.0, 1.0],
                color,
            },
        ]);
        self.indices
            .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    fn push_polygon_abs(&mut self, pts: &[[f32; 2]], color: [u8; 4]) {
        if pts.len() < 3 {
            return;
        }
        let tris = crate::advanced_system::triangulate_polygon_2d(pts);
        if tris.is_empty() {
            return;
        }
        let base = self.vertices.len() as u32;
        for &p in pts {
            self.vertices.push(UiPaintVertex {
                pos: p,
                uv: [0.5, 0.5],
                color,
            });
        }
        for idx in tris {
            self.indices.push(base + idx);
        }
    }

    fn emit_border(&mut self, r: UiRect, bw: f32, color: [u8; 4]) {
        self.push_quad(
            UiRect {
                x: r.x,
                y: r.y,
                width: r.width,
                height: bw,
            },
            color,
        );
        self.push_quad(
            UiRect {
                x: r.x,
                y: r.y + r.height - bw,
                width: r.width,
                height: bw,
            },
            color,
        );
        self.push_quad(
            UiRect {
                x: r.x,
                y: r.y + bw,
                width: bw,
                height: (r.height - 2.0 * bw).max(0.0),
            },
            color,
        );
        self.push_quad(
            UiRect {
                x: r.x + r.width - bw,
                y: r.y + bw,
                width: bw,
                height: (r.height - 2.0 * bw).max(0.0),
            },
            color,
        );
    }

    fn emit_shape(
        &mut self,
        r: UiRect,
        kind: &ShapeKind,
        fill: UiColor,
        stroke: UiColor,
        stroke_width: f32,
        opacity: f32,
    ) {
        let fcol = pack_color(fill, opacity);
        let scol = pack_color(stroke, opacity);
        let cx = r.x + r.width * 0.5;
        let cy = r.y + r.height * 0.5;
        match kind {
            ShapeKind::Rectangle | ShapeKind::RoundedRect { .. } => {
                self.push_quad(r, fcol);
                if stroke_width > 0.0 {
                    self.emit_border(r, stroke_width, scol);
                }
            }
            ShapeKind::Circle { radius } => {
                self.push_fan(cx, cy, *radius, *radius, 0.0, 360.0, 20, fcol);
            }
            ShapeKind::Ellipse => {
                self.push_fan(cx, cy, r.width * 0.5, r.height * 0.5, 0.0, 360.0, 20, fcol);
            }
            ShapeKind::Sector {
                radius,
                start_deg,
                end_deg,
            } => {
                self.push_fan(cx, cy, *radius, *radius, *start_deg, *end_deg, 16, fcol);
            }
            ShapeKind::Ring {
                inner_radius,
                outer_radius,
            } => {
                self.push_ring(cx, cy, *inner_radius, *outer_radius, 0.0, 360.0, 24, fcol);
            }
            ShapeKind::Arc {
                radius,
                start_deg,
                end_deg,
                thickness,
            } => {
                let half = (thickness * 0.5).max(0.5);
                self.push_ring(
                    cx,
                    cy,
                    (radius - half).max(0.0),
                    radius + half,
                    *start_deg,
                    *end_deg,
                    20,
                    scol,
                );
            }
            ShapeKind::Polygon { points } => {
                if points.len() >= 3 {
                    let abs_pts: Vec<[f32; 2]> =
                        points.iter().map(|&[px, py]| [r.x + px, r.y + py]).collect();
                    self.push_polygon_abs(&abs_pts, fcol);
                }
            }
            ShapeKind::Line {
                end_offset,
                thickness,
            } => {
                self.push_segment(
                    [r.x, r.y],
                    [r.x + end_offset[0], r.y + end_offset[1]],
                    *thickness,
                    scol,
                );
            }
            ShapeKind::Polyline {
                points,
                thickness,
                closed,
            } => {
                for w in points.windows(2) {
                    self.push_segment(
                        [r.x + w[0][0], r.y + w[0][1]],
                        [r.x + w[1][0], r.y + w[1][1]],
                        *thickness,
                        scol,
                    );
                }
                if *closed && points.len() >= 2 {
                    let a = points[points.len() - 1];
                    let b = points[0];
                    self.push_segment(
                        [r.x + a[0], r.y + a[1]],
                        [r.x + b[0], r.y + b[1]],
                        *thickness,
                        scol,
                    );
                }
            }
            ShapeKind::Bezier {
                p0,
                p1,
                p2,
                p3,
                thickness,
            } => {
                let mut prev = [r.x + p0[0], r.y + p0[1]];
                for i in 1..=16 {
                    let p = crate::eval_cubic_bezier(*p0, *p1, *p2, *p3, i as f32 / 16.0);
                    let cur = [r.x + p[0], r.y + p[1]];
                    self.push_segment(prev, cur, *thickness, scol);
                    prev = cur;
                }
            }
        }
    }

    fn push_fan(
        &mut self,
        cx: f32,
        cy: f32,
        rx: f32,
        ry: f32,
        start_deg: f32,
        end_deg: f32,
        segs: usize,
        color: [u8; 4],
    ) {
        let base = self.vertices.len() as u32;
        self.vertices.push(UiPaintVertex {
            pos: [cx, cy],
            uv: [0.5, 0.5],
            color,
        });
        for i in 0..=segs {
            let a = (start_deg + (end_deg - start_deg) * (i as f32 / segs as f32)).to_radians();
            self.vertices.push(UiPaintVertex {
                pos: [cx + a.cos() * rx, cy + a.sin() * ry],
                uv: [0.5, 0.5],
                color,
            });
        }
        for i in 0..segs as u32 {
            self.indices
                .extend_from_slice(&[base, base + 1 + i, base + 2 + i]);
        }
    }

    fn push_ring(
        &mut self,
        cx: f32,
        cy: f32,
        r_in: f32,
        r_out: f32,
        start_deg: f32,
        end_deg: f32,
        segs: usize,
        color: [u8; 4],
    ) {
        let base = self.vertices.len() as u32;
        for i in 0..=segs {
            let a = (start_deg + (end_deg - start_deg) * (i as f32 / segs as f32)).to_radians();
            let (c, s) = (a.cos(), a.sin());
            self.vertices.push(UiPaintVertex {
                pos: [cx + c * r_in, cy + s * r_in],
                uv: [0.0, 0.0],
                color,
            });
            self.vertices.push(UiPaintVertex {
                pos: [cx + c * r_out, cy + s * r_out],
                uv: [1.0, 1.0],
                color,
            });
        }
        for i in 0..segs as u32 {
            let k = base + i * 2;
            self.indices
                .extend_from_slice(&[k, k + 1, k + 3, k, k + 3, k + 2]);
        }
    }

    fn push_segment(&mut self, a: [f32; 2], b: [f32; 2], thickness: f32, color: [u8; 4]) {
        let dx = b[0] - a[0];
        let dy = b[1] - a[1];
        let len = dx.hypot(dy).max(0.001);
        let nx = -dy / len * (thickness * 0.5).max(0.5);
        let ny = dx / len * (thickness * 0.5).max(0.5);
        let base = self.vertices.len() as u32;
        self.vertices.extend_from_slice(&[
            UiPaintVertex {
                pos: [a[0] + nx, a[1] + ny],
                uv: [0.0, 0.0],
                color,
            },
            UiPaintVertex {
                pos: [b[0] + nx, b[1] + ny],
                uv: [1.0, 0.0],
                color,
            },
            UiPaintVertex {
                pos: [b[0] - nx, b[1] - ny],
                uv: [1.0, 1.0],
                color,
            },
            UiPaintVertex {
                pos: [a[0] - nx, a[1] - ny],
                uv: [0.0, 1.0],
                color,
            },
        ]);
        self.indices
            .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

#[inline]
fn rect_eq(a: UiRect, b: UiRect) -> bool {
    (a.x - b.x).abs() < 0.5
        && (a.y - b.y).abs() < 0.5
        && (a.width - b.width).abs() < 0.5
        && (a.height - b.height).abs() < 0.5
}
