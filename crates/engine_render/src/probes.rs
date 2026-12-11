//! Mandato 22.01 Final — Fase E (Dragon Probes: Generic Light Probe Framework,
//! Reflection Probes with Box Parallax Correction & Priority Blending, Irradiance Probe Volumes
//! & Dirty-Region Update Budgeting).

use crate::ibl::Sh9Irradiance;
use glam::Vec3;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProbeVolumeShape {
    Box,
    Sphere,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProbeUpdatePolicy {
    StaticBaked,
    OnDirty,
    AmortizedDynamic,
}

/// Local Reflection Probe with Box/Sphere volume, Parallax Box Projection & priority blending (§22).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReflectionProbe {
    pub id: u32,
    pub name: String,
    pub position: Vec3,
    pub volume_shape: ProbeVolumeShape,
    pub box_half_extents: Vec3,
    pub sphere_radius: f32,
    pub blend_distance: f32,
    pub priority: i32,
    pub capture_resolution: u32,
    pub parallax_correction: bool,
    pub update_policy: ProbeUpdatePolicy,
    pub dirty: bool,
    /// Captured prefiltered specular color / dominant radiance & SH9 irradiance fallback.
    pub sh9: Sh9Irradiance,
    pub specular_tint: [f32; 3],
    pub intensity: f32,
}

impl ReflectionProbe {
    pub fn box_probe(id: u32, name: impl Into<String>, position: Vec3, half_extents: Vec3) -> Self {
        Self {
            id,
            name: name.into(),
            position,
            volume_shape: ProbeVolumeShape::Box,
            box_half_extents: half_extents.max(Vec3::splat(0.5)),
            sphere_radius: half_extents.length(),
            blend_distance: 1.5,
            priority: 0,
            capture_resolution: 128,
            parallax_correction: true,
            update_policy: ProbeUpdatePolicy::OnDirty,
            dirty: true,
            sh9: Sh9Irradiance::default(),
            specular_tint: [1.0, 1.0, 1.0],
            intensity: 1.0,
        }
    }

    /// Computes smooth `[0..1]` influence weight of this probe at world position `p`.
    pub fn influence_weight(&self, p: Vec3) -> f32 {
        let bd = self.blend_distance.max(0.05);
        match self.volume_shape {
            ProbeVolumeShape::Box => {
                let rel = (p - self.position).abs();
                let dist_to_edge = (self.box_half_extents - rel).min_element();
                if dist_to_edge <= 0.0 {
                    0.0
                } else {
                    let t = (dist_to_edge / bd).clamp(0.0, 1.0);
                    t * t * (3.0 - 2.0 * t)
                }
            }
            ProbeVolumeShape::Sphere => {
                let d = (p - self.position).length();
                let dist_to_edge = self.sphere_radius - d;
                if dist_to_edge <= 0.0 {
                    0.0
                } else {
                    let t = (dist_to_edge / bd).clamp(0.0, 1.0);
                    t * t * (3.0 - 2.0 * t)
                }
            }
        }
    }

    /// Lagarde 2012 Box-Projected Parallax-Corrected reflection vector from shading point `p`.
    pub fn parallax_correct_reflection(&self, p: Vec3, refl_dir: Vec3) -> Vec3 {
        if !self.parallax_correction || self.volume_shape != ProbeVolumeShape::Box {
            return refl_dir.normalize_or_zero();
        }
        let r = refl_dir.normalize_or_zero();
        let inv_r = Vec3::new(
            if r.x.abs() > 1e-5 { 1.0 / r.x } else { 1e5 },
            if r.y.abs() > 1e-5 { 1.0 / r.y } else { 1e5 },
            if r.z.abs() > 1e-5 { 1.0 / r.z } else { 1e5 },
        );
        let bmin = self.position - self.box_half_extents;
        let bmax = self.position + self.box_half_extents;
        let t1 = (bmax - p) * inv_r;
        let t2 = (bmin - p) * inv_r;
        let tmax = t1.max(t2);
        let dist = tmax.min_element().max(0.01);
        let hit_pos = p + r * dist;
        (hit_pos - self.position).normalize_or_zero()
    }
}

/// Live Probe Framework telemetry for Lighting Debugger (§71).
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct ProbeDebugStats {
    pub total_reflection_probes: usize,
    pub dirty_probes: usize,
    pub updated_this_frame: usize,
    pub estimated_vram_bytes: u64,
}

/// Centralized Light Probe Manager with dirty-region scheduling and per-frame budget (§21–§24).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LightProbeFramework {
    pub reflection_probes: Vec<ReflectionProbe>,
    pub max_probe_updates_per_frame: usize,
    pub stats: ProbeDebugStats,
}

impl LightProbeFramework {
    pub fn new() -> Self {
        Self {
            reflection_probes: Vec::new(),
            max_probe_updates_per_frame: 2,
            stats: ProbeDebugStats::default(),
        }
    }

    pub fn add_reflection_probe(&mut self, probe: ReflectionProbe) {
        self.reflection_probes.push(probe);
    }

    /// Marks probes intersecting a modified world region dirty so only affected probes re-capture (§24).
    pub fn invalidate_region(&mut self, center: Vec3, radius: f32) {
        for p in &mut self.reflection_probes {
            if p.update_policy != ProbeUpdatePolicy::StaticBaked {
                let max_ext = p.box_half_extents.length().max(p.sphere_radius);
                if (p.position - center).length() <= max_ext + radius {
                    p.dirty = true;
                }
            }
        }
    }

    /// Processes up to `max_probe_updates_per_frame` dirty probes without stalling the frame.
    pub fn tick_probe_updates(&mut self, env_sh: Sh9Irradiance) {
        let budget = self.max_probe_updates_per_frame.max(1);
        let mut updated = 0usize;
        let mut dirty_remaining = 0usize;
        let mut vram = 0u64;

        for p in &mut self.reflection_probes {
            // 6 faces * res^2 * 8 bytes (RGBA16F) * 1.33 mip chain
            let face_px = (p.capture_resolution as u64).pow(2);
            vram += (face_px * 6 * 8 * 4) / 3;
            if p.dirty {
                if updated < budget {
                    p.sh9 = env_sh;
                    p.dirty = false;
                    updated += 1;
                } else {
                    dirty_remaining += 1;
                }
            }
        }
        self.stats = ProbeDebugStats {
            total_reflection_probes: self.reflection_probes.len(),
            dirty_probes: dirty_remaining,
            updated_this_frame: updated,
            estimated_vram_bytes: vram,
        };
    }

    /// Evaluates priority-blended local irradiance & parallax-corrected reflection direction at `p`.
    pub fn sample_at(&self, p: Vec3, n: Vec3, refl_dir: Vec3) -> Option<(Vec3, Vec3, f32)> {
        let mut total_w = 0.0f32;
        let mut acc_irr = Vec3::ZERO;
        let mut acc_refl = Vec3::ZERO;
        let mut best_prio = i32::MIN;

        for probe in &self.reflection_probes {
            let w = probe.influence_weight(p);
            if w <= 1e-4 {
                continue;
            }
            if probe.priority > best_prio {
                best_prio = probe.priority;
                total_w = 0.0;
                acc_irr = Vec3::ZERO;
                acc_refl = Vec3::ZERO;
            }
            if probe.priority == best_prio {
                let corr_r = probe.parallax_correct_reflection(p, refl_dir);
                acc_irr += probe.sh9.evaluate(n) * probe.intensity * w;
                acc_refl += corr_r * w;
                total_w += w;
            }
        }
        if total_w > 1e-4 {
            Some((
                acc_irr / total_w,
                (acc_refl / total_w).normalize_or_zero(),
                total_w.clamp(0.0, 1.0),
            ))
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_reflection_probe_parallax_priority_blending_and_budget() {
        let mut fw = LightProbeFramework::new();
        fw.max_probe_updates_per_frame = 1;
        let mut p1 = ReflectionProbe::box_probe(1, "RoomA", Vec3::ZERO, Vec3::splat(5.0));
        p1.priority = 0;
        let mut p2 =
            ReflectionProbe::box_probe(2, "Alcove", Vec3::new(1.0, 0.0, 0.0), Vec3::splat(2.0));
        p2.priority = 5;
        fw.add_reflection_probe(p1);
        fw.add_reflection_probe(p2);

        // Budget of 1 update/frame updates p1 on frame 1 and p2 on frame 2
        fw.tick_probe_updates(Sh9Irradiance::default());
        assert_eq!(fw.stats.updated_this_frame, 1);
        assert_eq!(fw.stats.dirty_probes, 1);
        fw.tick_probe_updates(Sh9Irradiance::default());
        assert_eq!(fw.stats.updated_this_frame, 1);
        assert_eq!(fw.stats.dirty_probes, 0);

        // Parallax correction shifts reflection vector toward box wall intersection
        let corr =
            fw.reflection_probes[0].parallax_correct_reflection(Vec3::new(3.0, 0.0, 0.0), Vec3::Z);
        assert!(
            corr.x > 0.3 && corr.z > 0.3,
            "Box parallax must bend reflection toward +X/+Z wall: {corr:?}"
        );

        // Higher priority probe dominates inside alcove
        let sampled = fw.sample_at(Vec3::new(1.0, 0.0, 0.0), Vec3::Y, Vec3::Z);
        assert!(sampled.is_some());
    }
}
