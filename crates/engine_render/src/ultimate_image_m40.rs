//! MANDATO 40 — Checkpoints 40-C & 40-D Core:
//! Temporal CAS/Dilation, Hit-Distance Guided Denoising, HDR10 PQ Color Science,
//! Froxel Volumetrics, Owen-Scrambled Sobol Sampling, Unified Pass Invariants,
//! RTX 3060 12 GB Adaptive Quality Controller & 9 Consolidated Quality Profiles (WS12–WS20).

use glam::Vec3;
use serde::{Deserialize, Serialize};

// ─── 1. WS12 & WS13: Hit-Distance Guided Specular Denoising & CAS ────────────

/// NRD-inspired hit-distance guided specular filter radius:
/// Contact reflections (short hit_dist) stay razor sharp; distant rough reflections widen smoothly.
pub fn hit_distance_specular_radius(hit_dist: f32, roughness: f32, view_dist: f32) -> f32 {
    let r = roughness.clamp(0.045, 1.0);
    let parallax_ratio = (hit_dist / (hit_dist + view_dist.max(0.1))).clamp(0.0, 1.0);
    (0.5 + 8.0 * r * r * parallax_ratio).clamp(0.5, 8.5)
}

/// Contrast Adaptive Sharpening (AMD FFX CAS-style) weight avoiding ringing on high-contrast edges.
pub fn cas_sharpen_luma(center: f32, min_neighbor: f32, max_neighbor: f32, sharpness: f32) -> f32 {
    let s = sharpness.clamp(0.0, 1.0);
    let soft_min = min_neighbor.min(center);
    let soft_max = max_neighbor.max(center).max(1e-5);
    let amp = ((soft_min.min(1.0 - soft_max)) / soft_max).clamp(0.0, 1.0).sqrt();
    let w = -amp * (0.125 + 0.075 * s);
    let avg = 0.5 * (min_neighbor + max_neighbor);
    ((center + 4.0 * w * avg) / (1.0 + 4.0 * w)).clamp(0.0, 1.0)
}

// ─── 2. WS14 & WS15: HDR10 ST.2084 PQ & Froxel Exponential Depth ─────────────

/// SMPTE ST.2084 (PQ) OETF for HDR10 display output (input in linear nits normalized to 10,000 nits).
pub fn linear_nits_to_pq_st2084(nits: f32) -> f32 {
    let y = (nits / 10_000.0).clamp(0.0, 1.0);
    let m1: f32 = 2610.0 / 16384.0;
    let m2: f32 = (2523.0 / 4096.0) * 128.0;
    let c1: f32 = 3424.0 / 4096.0;
    let c2: f32 = (2413.0 / 4096.0) * 32.0;
    let c3: f32 = (2392.0 / 4096.0) * 32.0;
    let ym = y.powf(m1);
    ((c1 + c2 * ym) / (1.0 + c3 * ym)).powf(m2).clamp(0.0, 1.0)
}

/// Exponential Froxel Z-slice depth for high near-field volumetric light-shaft resolution.
pub fn froxel_slice_depth(slice: u32, total_slices: u32, near_m: f32, far_m: f32) -> f32 {
    let u = (slice as f32 / total_slices.max(1) as f32).clamp(0.0, 1.0);
    near_m.max(0.05) * (far_m.max(near_m + 1.0) / near_m.max(0.05)).powf(u)
}

// ─── 3. WS17: Owen-Scrambled 2D Sobol Low-Discrepancy Sampler ────────────────

fn reverse_bits_32(x: u32) -> u32 {
    x.reverse_bits()
}

fn owen_scramble_u32(mut x: u32, seed: u32) -> u32 {
    x = reverse_bits_32(x);
    x ^= x.wrapping_mul(0x3d20_adea);
    x = x.wrapping_add(seed);
    x = x.wrapping_mul((seed >> 16) | 1);
    x ^= x.wrapping_mul(0x0552_6c56);
    x ^= x.wrapping_mul(0x53a2_2864);
    reverse_bits_32(x)
}

/// Owen-scrambled 2D Sobol point in `[0, 1)^2` for rapid Monte Carlo Path Tracer convergence.
pub fn owen_scrambled_sobol_2d(index: u32, seed: u32) -> [f32; 2] {
    let x0 = owen_scramble_u32(index, seed);
    let mut y = 0u32;
    let mut v = 1u32 << 31;
    let mut n = index;
    while n != 0 {
        if (n & 1) != 0 {
            y ^= v;
        }
        n >>= 1;
        v ^= v >> 1;
    }
    let y0 = owen_scramble_u32(y, seed.wrapping_mul(0x9e37_79b9));
    [
        (x0 as f32) * (1.0 / 4294967296.0),
        (y0 as f32) * (1.0 / 4294967296.0),
    ]
}

// ─── 4. WS18: Unified Frame Composition Invariant Validator ──────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RenderStageKind {
    DepthPrepass,
    GBuffer,
    ShadowMaps,
    DirectAndIndirectLighting,
    AmbientAndSpecularOcclusion,
    Reflections,
    Decals,
    TransparencyAndRefraction,
    Volumetrics,
    TemporalReconstruction,
    AutoExposure,
    PostProcessAndTonemap,
    UiComposite,
}

/// Verifies canonical pass ordering preventing double-tonemap, post-FX history contamination,
/// or UI being tone-mapped by scene display transform.
pub fn validate_unified_pass_order(passes: &[RenderStageKind]) -> Result<(), String> {
    let pos = |k: RenderStageKind| passes.iter().position(|&p| p == k);
    let count = |k: RenderStageKind| passes.iter().filter(|&&p| p == k).count();

    if count(RenderStageKind::PostProcessAndTonemap) != 1 {
        return Err("Pipeline must execute PostProcessAndTonemap exactly once (no double tonemap)".into());
    }
    if count(RenderStageKind::TemporalReconstruction) > 1 {
        return Err("Pipeline must not run TemporalReconstruction twice".into());
    }
    if let (Some(taa), Some(tm)) = (
        pos(RenderStageKind::TemporalReconstruction),
        pos(RenderStageKind::PostProcessAndTonemap),
    ) {
        if taa > tm {
            return Err("TemporalReconstruction must precede PostProcessAndTonemap (no post-FX in history)".into());
        }
    }
    if let (Some(tm), Some(ui)) = (
        pos(RenderStageKind::PostProcessAndTonemap),
        pos(RenderStageKind::UiComposite),
    ) {
        if ui < tm {
            return Err("UiComposite must execute after scene PostProcessAndTonemap".into());
        }
    }
    Ok(())
}

// ─── 5. WS19 & WS20: RTX 3060 12 GB Adaptive Quality & 9 Consolidated Profiles

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Rtx3060AdaptiveController {
    pub target_frame_ms: f32,
    pub vram_budget_mb: u32,
    pub min_scale: f32,
    pub max_scale: f32,
    pub current_scale: f32,
    pub hysteresis_frames: u32,
    over_budget_streak: u32,
    under_budget_streak: u32,
}

impl Default for Rtx3060AdaptiveController {
    fn default() -> Self {
        Self {
            target_frame_ms: 16.67,
            vram_budget_mb: 10_800, // Safe ceiling on 12 GB RTX 3060
            min_scale: 0.67,
            max_scale: 1.0,
            current_scale: 1.0,
            hysteresis_frames: 6,
            over_budget_streak: 0,
            under_budget_streak: 0,
        }
    }
}

impl Rtx3060AdaptiveController {
    /// Mandato 41 WS27: Calibrates VRAM ceiling against actual available device memory minus OS/driver headroom.
    pub fn with_available_vram_mb(available_vram_mb: u32, headroom_mb: u32) -> Self {
        let mut s = Self::default();
        s.vram_budget_mb = available_vram_mb.saturating_sub(headroom_mb).max(1024);
        s
    }

    /// Updates internal render scale smoothly with hysteresis so image resolution never oscillates.
    pub fn update(&mut self, gpu_frame_ms: f32) -> f32 {
        if gpu_frame_ms > self.target_frame_ms * 1.08 {
            self.over_budget_streak += 1;
            self.under_budget_streak = 0;
            if self.over_budget_streak >= self.hysteresis_frames {
                self.current_scale = (self.current_scale - 0.05).max(self.min_scale);
                self.over_budget_streak = 0;
            }
        } else if gpu_frame_ms < self.target_frame_ms * 0.85 {
            self.under_budget_streak += 1;
            self.over_budget_streak = 0;
            if self.under_budget_streak >= self.hysteresis_frames * 2 {
                self.current_scale = (self.current_scale + 0.03).min(self.max_scale);
                self.under_budget_streak = 0;
            }
        } else {
            self.over_budget_streak = 0;
            self.under_budget_streak = 0;
        }
        self.current_scale
    }

    /// Mandato 41 WS27: Updates render scale considering both GPU frame time and real VRAM pressure.
    pub fn update_with_vram(&mut self, gpu_frame_ms: f32, used_vram_mb: u32) -> f32 {
        if used_vram_mb > self.vram_budget_mb {
            self.current_scale = (self.current_scale - 0.05).max(self.min_scale);
            self.over_budget_streak = 0;
            self.under_budget_streak = 0;
            return self.current_scale;
        }
        self.update(gpu_frame_ms)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum M40ProfileKind {
    RasterHigh,
    RasterUltra,
    RtxPerformance,
    RtxBalanced,
    RtxQuality,
    RtxUltra,
    Cinematic,
    PathTracingReference,
    AnimeCinematic,
}

impl M40ProfileKind {
    pub const ALL: [Self; 9] = [
        Self::RasterHigh,
        Self::RasterUltra,
        Self::RtxPerformance,
        Self::RtxBalanced,
        Self::RtxQuality,
        Self::RtxUltra,
        Self::Cinematic,
        Self::PathTracingReference,
        Self::AnimeCinematic,
    ];
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct M40ProfileSpec {
    pub kind: M40ProfileKind,
    pub label: String,
    pub internal_scale: f32,
    pub target_frame_ms_1080p: f32,
    pub vram_budget_mb: u32,
    pub rtx_rays_per_pixel: f32,
    pub shadow_res: u32,
    pub upscaler: String,
    pub stylized_weight: f32,
}

impl M40ProfileSpec {
    pub fn for_kind(kind: M40ProfileKind) -> Self {
        match kind {
            M40ProfileKind::RasterHigh => Self {
                kind, label: "Raster High".into(), internal_scale: 1.0, target_frame_ms_1080p: 11.0,
                vram_budget_mb: 5_500, rtx_rays_per_pixel: 0.0, shadow_res: 2048, upscaler: "Native + TAA".into(), stylized_weight: 0.0,
            },
            M40ProfileKind::RasterUltra => Self {
                kind, label: "Raster Ultra".into(), internal_scale: 1.0, target_frame_ms_1080p: 16.6,
                vram_budget_mb: 7_500, rtx_rays_per_pixel: 0.0, shadow_res: 4096, upscaler: "DragonTSR".into(), stylized_weight: 0.0,
            },
            M40ProfileKind::RtxPerformance => Self {
                kind, label: "RTX Performance".into(), internal_scale: 0.72, target_frame_ms_1080p: 16.6,
                vram_budget_mb: 7_800, rtx_rays_per_pixel: 0.5, shadow_res: 2048, upscaler: "DragonTSR Perf".into(), stylized_weight: 0.0,
            },
            M40ProfileKind::RtxBalanced => Self {
                kind, label: "RTX Balanced".into(), internal_scale: 0.80, target_frame_ms_1080p: 18.5,
                vram_budget_mb: 8_800, rtx_rays_per_pixel: 1.0, shadow_res: 2048, upscaler: "DragonTSR Balanced".into(), stylized_weight: 0.0,
            },
            M40ProfileKind::RtxQuality => Self {
                kind, label: "RTX Quality".into(), internal_scale: 0.88, target_frame_ms_1080p: 24.0,
                vram_budget_mb: 9_800, rtx_rays_per_pixel: 1.5, shadow_res: 4096, upscaler: "DragonTSR Quality".into(), stylized_weight: 0.0,
            },
            M40ProfileKind::RtxUltra => Self {
                kind, label: "RTX Ultra".into(), internal_scale: 1.0, target_frame_ms_1080p: 33.3,
                vram_budget_mb: 10_600, rtx_rays_per_pixel: 2.0, shadow_res: 4096, upscaler: "DragonTSR Native".into(), stylized_weight: 0.0,
            },
            M40ProfileKind::Cinematic => Self {
                kind, label: "Cinematic".into(), internal_scale: 1.0, target_frame_ms_1080p: 50.0,
                vram_budget_mb: 10_800, rtx_rays_per_pixel: 4.0, shadow_res: 4096, upscaler: "Native".into(), stylized_weight: 0.0,
            },
            M40ProfileKind::PathTracingReference => Self {
                kind, label: "Path Tracing Reference".into(), internal_scale: 1.0, target_frame_ms_1080p: 100.0,
                vram_budget_mb: 10_800, rtx_rays_per_pixel: 64.0, shadow_res: 4096, upscaler: "Accumulation".into(), stylized_weight: 0.0,
            },
            M40ProfileKind::AnimeCinematic => Self {
                kind, label: "Anime Cinematic".into(), internal_scale: 1.0, target_frame_ms_1080p: 14.0,
                vram_budget_mb: 6_500, rtx_rays_per_pixel: 0.5, shadow_res: 2048, upscaler: "DragonTSR + Outline".into(), stylized_weight: 1.0,
            },
        }
    }
}

/// Lift / Gamma / Gain 3-way color grading helper (WS14).
pub fn apply_lift_gamma_gain(rgb: Vec3, lift: Vec3, gamma: Vec3, gain: Vec3) -> Vec3 {
    let lifted = (rgb * gain + lift).max(Vec3::ZERO);
    Vec3::new(
        lifted.x.powf(1.0 / gamma.x.max(0.1)),
        lifted.y.powf(1.0 / gamma.y.max(0.1)),
        lifted.z.powf(1.0 / gamma.z.max(0.1)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ws12_to_ws20_denoise_sobol_pq_pass_order_adaptive_and_9_profiles() {
        assert!(hit_distance_specular_radius(0.05, 0.2, 5.0) < hit_distance_specular_radius(10.0, 0.7, 5.0));
        assert!(linear_nits_to_pq_st2084(1000.0) > 0.70 && linear_nits_to_pq_st2084(100.0) > 0.45);
        assert!(froxel_slice_depth(1, 64, 0.1, 200.0) < 0.2);

        let p0 = owen_scrambled_sobol_2d(0, 42);
        let p1 = owen_scrambled_sobol_2d(1, 42);
        assert!(p0[0] >= 0.0 && p0[0] < 1.0 && p0 != p1);

        let valid = [
            RenderStageKind::DepthPrepass,
            RenderStageKind::GBuffer,
            RenderStageKind::DirectAndIndirectLighting,
            RenderStageKind::TemporalReconstruction,
            RenderStageKind::PostProcessAndTonemap,
            RenderStageKind::UiComposite,
        ];
        assert!(validate_unified_pass_order(&valid).is_ok());

        let bad_double_tm = [
            RenderStageKind::PostProcessAndTonemap,
            RenderStageKind::PostProcessAndTonemap,
        ];
        assert!(validate_unified_pass_order(&bad_double_tm).is_err());

        let mut ctrl = Rtx3060AdaptiveController::default();
        for _ in 0..6 {
            ctrl.update(22.0);
        }
        assert!(ctrl.current_scale < 1.0 && ctrl.current_scale >= ctrl.min_scale);

        assert_eq!(M40ProfileKind::ALL.len(), 9);
        for k in M40ProfileKind::ALL {
            assert!(M40ProfileSpec::for_kind(k).vram_budget_mb <= 10_800);
        }
    }
}
