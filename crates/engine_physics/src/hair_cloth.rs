//! Hair Chain Dynamics & Anime/Realistic Cloth Aerodynamics (`engine_physics::hair_cloth`) — §15, §16, §17.

use glam::Vec3;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HairSimStyle {
    Short,
    Long,
    Ponytail,
    AnimeStylized,
    Fur,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HairSimProfile {
    pub style: HairSimStyle,
    pub stiffness: f32, // 0..1 silhouette preservation
    pub damping: f32,   // 0..1 velocity damping
    pub gravity_scale: f32,
    pub wind_response: f32,
    pub max_stretch_ratio: f32,
}

impl HairSimProfile {
    pub fn preset(style: HairSimStyle) -> Self {
        match style {
            HairSimStyle::Short => Self {
                style,
                stiffness: 0.82,
                damping: 0.25,
                gravity_scale: 0.6,
                wind_response: 0.35,
                max_stretch_ratio: 1.04,
            },
            HairSimStyle::Long => Self {
                style,
                stiffness: 0.45,
                damping: 0.16,
                gravity_scale: 1.0,
                wind_response: 0.85,
                max_stretch_ratio: 1.08,
            },
            HairSimStyle::Ponytail => Self {
                style,
                stiffness: 0.55,
                damping: 0.14,
                gravity_scale: 1.05,
                wind_response: 0.95,
                max_stretch_ratio: 1.06,
            },
            HairSimStyle::AnimeStylized => Self {
                style,
                stiffness: 0.72,
                damping: 0.22,
                gravity_scale: 0.55,
                wind_response: 1.15,
                max_stretch_ratio: 1.03,
            },
            HairSimStyle::Fur => Self {
                style,
                stiffness: 0.90,
                damping: 0.35,
                gravity_scale: 0.35,
                wind_response: 0.45,
                max_stretch_ratio: 1.02,
            },
        }
    }
}

#[derive(Debug, Clone)]
pub struct HairNode {
    pub pos: Vec3,
    pub prev_pos: Vec3,
    pub rest_local_offset: Vec3,
    pub seg_len: f32,
}

#[derive(Debug, Clone)]
pub struct HairStrandChain {
    pub profile: HairSimProfile,
    pub root_pos: Vec3,
    pub nodes: Vec<HairNode>,
}

impl HairStrandChain {
    pub fn new(
        root_pos: Vec3,
        seg_count: usize,
        seg_len: f32,
        dir: Vec3,
        profile: HairSimProfile,
    ) -> Self {
        let d = dir.normalize_or_zero();
        let mut nodes = Vec::with_capacity(seg_count);
        for i in 0..seg_count {
            let p = root_pos + d * (seg_len * (i + 1) as f32);
            nodes.push(HairNode {
                pos: p,
                prev_pos: p,
                rest_local_offset: d * seg_len,
                seg_len,
            });
        }
        Self {
            profile,
            root_pos,
            nodes,
        }
    }

    pub fn step(
        &mut self,
        dt: f32,
        new_root_pos: Vec3,
        wind: Vec3,
        head_center: Vec3,
        head_radius: f32,
    ) {
        if dt <= 0.0 || !dt.is_finite() || self.nodes.is_empty() {
            return;
        }
        self.root_pos = new_root_pos;
        let damp = (1.0 - self.profile.damping).clamp(0.5, 0.995);
        let gravity = Vec3::new(0.0, -9.81 * self.profile.gravity_scale, 0.0);
        let ext_acc = gravity + wind * self.profile.wind_response;

        for i in 0..self.nodes.len() {
            let parent_pos = if i == 0 {
                self.root_pos
            } else {
                self.nodes[i - 1].pos
            };
            let target_rest = parent_pos + self.nodes[i].rest_local_offset;
            let n = &mut self.nodes[i];
            let vel = (n.pos - n.prev_pos) * damp;
            n.prev_pos = n.pos;
            n.pos += vel + ext_acc * (dt * dt);
            // Silhouette stiffness pull toward rest pose
            n.pos = n.pos.lerp(target_rest, self.profile.stiffness * 0.25);

            // Head/shoulder sphere collision
            let delta = n.pos - head_center;
            let d = delta.length();
            if d < head_radius && d > 1e-5 {
                n.pos = head_center + (delta / d) * head_radius;
            }
        }

        // Distance constraint projection (3 iterations)
        for _ in 0..3 {
            for i in 0..self.nodes.len() {
                let parent_pos = if i == 0 {
                    self.root_pos
                } else {
                    self.nodes[i - 1].pos
                };
                let diff = self.nodes[i].pos - parent_pos;
                let dist = diff.length().max(1e-5);
                let max_l = self.nodes[i].seg_len * self.profile.max_stretch_ratio;
                let target_l = dist.min(max_l);
                self.nodes[i].pos = parent_pos + (diff / dist) * target_l;
            }
        }
    }
}
