//! 3D World-Space Raycast UI Surfaces, Floating World-to-Screen Anchors & Generic Minimap Adapter (`engine_ui::world_space`).
//!
//! 100% game-agnostic: zero dependency on specific games, cities, or characters.

use crate::interaction::hit_test;
use crate::{UiDrawCommand, UiRect, WidgetId};
use serde::{Deserialize, Serialize};

// ============================================================================
// 1. 3D WORLD-SPACE UI SURFACE WITH EXACT RAY -> QUAD -> WIDGET INTERSECTION
// ============================================================================

/// A 3D planar UI surface (diegetic monitor, terminal, hologram, vehicle dashboard).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorldSpaceUiSurface {
    pub id: String,
    pub center: [f32; 3],
    pub right: [f32; 3], // unit right axis in world space
    pub up: [f32; 3],    // unit up axis in world space
    pub width_m: f32,
    pub height_m: f32,
    pub pixel_width: f32,
    pub pixel_height: f32,
    pub max_interaction_distance_m: f32,
    pub max_update_distance_m: f32,
    pub double_sided: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WorldRayHit {
    pub distance_m: f32,
    pub world_point: [f32; 3],
    pub uv: [f32; 2],        // [0..1, 0..1] top-left origin
    pub pixel_pos: [f32; 2], // [0..pixel_width, 0..pixel_height]
}

impl WorldSpaceUiSurface {
    pub fn new(
        id: impl Into<String>,
        center: [f32; 3],
        width_m: f32,
        height_m: f32,
        pixel_width: f32,
        pixel_height: f32,
    ) -> Self {
        Self {
            id: id.into(),
            center,
            right: [1.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            width_m: width_m.max(0.01),
            height_m: height_m.max(0.01),
            pixel_width: pixel_width.max(1.0),
            pixel_height: pixel_height.max(1.0),
            max_interaction_distance_m: 6.0,
            max_update_distance_m: 35.0,
            double_sided: false,
        }
    }

    /// Surface normal = cross(right, up).
    pub fn normal(&self) -> [f32; 3] {
        cross3(self.right, self.up)
    }

    /// Returns true if the camera is within update budget distance so distant surfaces can sleep.
    pub fn should_update(&self, camera_pos: [f32; 3]) -> bool {
        let d = sub3(self.center, camera_pos);
        dot3(d, d) <= self.max_update_distance_m * self.max_update_distance_m
    }

    /// Intersects a 3D world ray `(origin, dir_unit)` with this UI quad, returning local UV and pixel coordinates.
    pub fn raycast(&self, ray_origin: [f32; 3], ray_dir: [f32; 3]) -> Option<WorldRayHit> {
        let n = self.normal();
        let denom = dot3(ray_dir, n);
        if denom.abs() < 1e-6 {
            return None;
        }
        // Front-face check unless double-sided (ray must face against normal)
        if !self.double_sided && denom > 0.0 {
            return None;
        }
        let t = dot3(sub3(self.center, ray_origin), n) / denom;
        if t < 0.0 || t > self.max_interaction_distance_m {
            return None;
        }
        let p = [
            ray_origin[0] + ray_dir[0] * t,
            ray_origin[1] + ray_dir[1] * t,
            ray_origin[2] + ray_dir[2] * t,
        ];
        let rel = sub3(p, self.center);
        let local_x = dot3(rel, self.right);
        let local_y = dot3(rel, self.up);
        let u = (local_x / self.width_m) + 0.5;
        let v = 0.5 - (local_y / self.height_m); // top-left = (0, 0)
        if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
            return None;
        }
        Some(WorldRayHit {
            distance_m: t,
            world_point: p,
            uv: [u, v],
            pixel_pos: [u * self.pixel_width, v * self.pixel_height],
        })
    }

    /// Full 3D ray -> quad -> UI widget hit-test in one call.
    pub fn raycast_widget(
        &self,
        ray_origin: [f32; 3],
        ray_dir: [f32; 3],
        draw_list: &[UiDrawCommand],
    ) -> Option<(WorldRayHit, WidgetId)> {
        let hit = self.raycast(ray_origin, ray_dir)?;
        let wid = hit_test(draw_list, hit.pixel_pos[0], hit.pixel_pos[1])?;
        Some((hit, wid))
    }
}

// ============================================================================
// 2. FLOATING WORLD-TO-SCREEN ANCHORS (HEALTH BARS, QUEST MARKERS, DAMAGE NUMBERS)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FloatingAnchor {
    pub id: u64,
    pub label: String,
    pub world_pos: [f32; 3],
    pub max_distance_m: f32,
    pub clamp_to_edge: bool,
    pub priority: u8,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProjectedAnchor {
    pub id: u64,
    pub screen_x: f32,
    pub screen_y: f32,
    pub distance_m: f32,
    pub scale: f32,
    pub alpha: f32,
    pub offscreen: bool,
}

/// Projects 3D world anchors into 2D viewport coordinates with edge clamping, distance fade, and pooling.
#[derive(Debug, Default)]
pub struct FloatingAnchorManager {
    pub anchors: Vec<FloatingAnchor>,
    pub edge_margin_px: f32,
    pub max_visible: usize,
    projected_buf: Vec<ProjectedAnchor>,
}

impl FloatingAnchorManager {
    pub fn new(max_visible: usize) -> Self {
        Self {
            anchors: Vec::new(),
            edge_margin_px: 28.0,
            max_visible: max_visible.max(1),
            projected_buf: Vec::with_capacity(max_visible.min(256)),
        }
    }

    /// Projects all registered anchors using a column-major 4x4 `view_proj` matrix into `viewport`.
    pub fn project(
        &mut self,
        view_proj: &[[f32; 4]; 4],
        camera_pos: [f32; 3],
        viewport: UiRect,
    ) -> &[ProjectedAnchor] {
        self.projected_buf.clear();
        for a in &self.anchors {
            let d = sub3(a.world_pos, camera_pos);
            let dist = dot3(d, d).sqrt();
            if dist > a.max_distance_m {
                continue;
            }
            let clip = mul_mat4_vec4(
                view_proj,
                [a.world_pos[0], a.world_pos[1], a.world_pos[2], 1.0],
            );
            let behind = clip[3] <= 0.0001;
            let inv_w = if clip[3].abs() > 1e-5 {
                1.0 / clip[3].abs()
            } else {
                1.0
            };
            let mut ndc_x = clip[0] * inv_w;
            let mut ndc_y = clip[1] * inv_w;
            if behind {
                ndc_x = -ndc_x;
                ndc_y = -1.2;
            }
            let raw_x = viewport.x + (ndc_x * 0.5 + 0.5) * viewport.width;
            let raw_y = viewport.y + (0.5 - ndc_y * 0.5) * viewport.height;
            let offscreen = behind
                || raw_x < viewport.x
                || raw_x > viewport.x + viewport.width
                || raw_y < viewport.y
                || raw_y > viewport.y + viewport.height;
            if offscreen && !a.clamp_to_edge {
                continue;
            }
            let sx = raw_x.clamp(
                viewport.x + self.edge_margin_px,
                viewport.x + viewport.width - self.edge_margin_px,
            );
            let sy = raw_y.clamp(
                viewport.y + self.edge_margin_px,
                viewport.y + viewport.height - self.edge_margin_px,
            );
            let fade_start = a.max_distance_m * 0.7;
            let alpha = if dist > fade_start {
                (1.0 - (dist - fade_start) / (a.max_distance_m - fade_start).max(0.01))
                    .clamp(0.0, 1.0)
            } else {
                1.0
            };
            let scale = (1.0 / (1.0 + dist * 0.04)).clamp(0.55, 1.15);
            self.projected_buf.push(ProjectedAnchor {
                id: a.id,
                screen_x: sx,
                screen_y: sy,
                distance_m: dist,
                scale,
                alpha,
                offscreen,
            });
        }
        self.projected_buf
            .sort_by(|a, b| a.distance_m.total_cmp(&b.distance_m));
        if self.projected_buf.len() > self.max_visible {
            self.projected_buf.truncate(self.max_visible);
        }
        &self.projected_buf
    }
}

// ============================================================================
// 3. GENERIC MINIMAP DATA SOURCE ADAPTER (ZERO GAME-SPECIFIC COUPLING)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MinimapBlip {
    pub id: u64,
    pub category: String,
    pub world_xz: [f32; 2],
    pub color: crate::UiColor,
    pub icon: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MinimapModel {
    pub player_xz: [f32; 2],
    pub player_heading_rad: f32,
    pub world_radius_m: f32,
    pub rotate_with_player: bool,
    pub blips: Vec<MinimapBlip>,
}

impl MinimapModel {
    /// Maps a world `(x, z)` position into normalized minimap `[-1..1, -1..1]` coordinates.
    pub fn world_to_minimap_norm(&self, world_xz: [f32; 2]) -> [f32; 2] {
        let r = self.world_radius_m.max(1.0);
        let dx = (world_xz[0] - self.player_xz[0]) / r;
        let dz = (world_xz[1] - self.player_xz[1]) / r;
        if self.rotate_with_player {
            let c = (-self.player_heading_rad).cos();
            let s = (-self.player_heading_rad).sin();
            [dx * c - dz * s, dx * s + dz * c]
        } else {
            [dx, dz]
        }
    }
}

#[inline]
fn sub3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
#[inline]
fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
#[inline]
fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
#[inline]
fn mul_mat4_vec4(m: &[[f32; 4]; 4], v: [f32; 4]) -> [f32; 4] {
    [
        m[0][0] * v[0] + m[1][0] * v[1] + m[2][0] * v[2] + m[3][0] * v[3],
        m[0][1] * v[0] + m[1][1] * v[1] + m[2][1] * v[2] + m[3][1] * v[3],
        m[0][2] * v[0] + m[1][2] * v[1] + m[2][2] * v[2] + m[3][2] * v[3],
        m[0][3] * v[0] + m[1][3] * v[1] + m[2][3] * v[2] + m[3][3] * v[3],
    ]
}
