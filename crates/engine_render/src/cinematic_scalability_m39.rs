//! MANDATO 39 — Checkpoint 39-C: Filmic Camera, Stylized/Anime, Asset Texture Policy & 8 Quality Profiles
//! (WS09, WS10, WS11, WS12, WS13).
//!
//! Strictly rendering/optical/scalability contracts — zero gameplay/sequencer/UI framework edits.

use serde::{Deserialize, Serialize};

// ─── 1. WS09: Physical Camera Lens & Optional Filmic Post-Processing ─────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct M39PhysicalCameraLens {
    pub focal_length_mm: f32,
    pub sensor_width_mm: f32,
    pub aperture_f_stop: f32,
    pub shutter_speed_s: f32,
    pub iso: f32,
    pub focus_distance_m: f32,
    pub white_balance_kelvin: f32,
    pub dof_enabled: bool,
    pub motion_blur_enabled: bool,
    pub bloom_intensity: f32,
    pub vignette_intensity: f32,
    pub chromatic_aberration: f32,
    pub film_grain: f32,
    pub post_fx_enabled: bool,
}

impl Default for M39PhysicalCameraLens {
    fn default() -> Self {
        Self {
            focal_length_mm: 35.0,
            sensor_width_mm: 36.0,
            aperture_f_stop: 2.8,
            shutter_speed_s: 1.0 / 125.0,
            iso: 100.0,
            focus_distance_m: 6.0,
            white_balance_kelvin: 6500.0,
            dof_enabled: true,
            motion_blur_enabled: true,
            bloom_intensity: 0.06,
            vignette_intensity: 0.14,
            chromatic_aberration: 0.002,
            film_grain: 0.015,
            post_fx_enabled: true,
        }
    }
}

impl M39PhysicalCameraLens {
    /// Physical EV100 = log2(N^2 / t) - log2(ISO / 100).
    pub fn ev100(&self) -> f32 {
        let n = self.aperture_f_stop.max(0.7);
        let t = self.shutter_speed_s.max(1e-5);
        let iso = self.iso.max(25.0);
        ((n * n) / t).log2() - (iso / 100.0).log2()
    }

    /// Physical linear exposure multiplier (Lagarde / Frostbite convention).
    pub fn exposure_multiplier(&self) -> f32 {
        let max_lum = 1.2 * 2.0f32.powf(self.ev100());
        1.0 / max_lum.max(1e-5)
    }

    /// Horizontal field of view in degrees derived from focal length and sensor width.
    pub fn horizontal_fov_deg(&self) -> f32 {
        2.0 * (self.sensor_width_mm / (2.0 * self.focal_length_mm.max(4.0)))
            .atan()
            .to_degrees()
    }

    /// Approximate Circle of Confusion diameter in millimeters at object distance `depth_m`.
    pub fn circle_of_confusion_mm(&self, depth_m: f32) -> f32 {
        if !self.dof_enabled || !self.post_fx_enabled {
            return 0.0;
        }
        let f = self.focal_length_mm * 0.001;
        let s1 = self.focus_distance_m.max(0.1);
        let s2 = depth_m.max(0.05);
        let coc_m = ((s2 - s1).abs() / s2) * (f * f / (self.aperture_f_stop.max(0.7) * (s1 - f).max(0.05)));
        (coc_m * 1000.0).clamp(0.0, 2.5)
    }
}

// ─── 2. WS10: Stylized & Anime Rendering Profile (Coexists with PBR) ─────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StylizedAnimeProfile {
    /// 0.0 = pure PBR, 1.0 = full stylized anime cel shading (can vary per material in same scene).
    pub stylized_weight: f32,
    pub shadow_threshold: f32,
    pub mid_threshold: f32,
    pub terminator_softness: f32,
    pub shadow_tint_linear: [f32; 3],
    pub rim_light_strength: f32,
    pub rim_light_power: f32,
    pub outline_width_px: f32,
    pub outline_color: [f32; 3],
    pub hair_angel_ring_strength: f32,
    pub face_shadow_softness: f32,
}

impl Default for StylizedAnimeProfile {
    fn default() -> Self {
        Self {
            stylized_weight: 1.0,
            shadow_threshold: 0.12,
            mid_threshold: 0.58,
            terminator_softness: 0.035,
            shadow_tint_linear: [0.16, 0.18, 0.34],
            rim_light_strength: 0.75,
            rim_light_power: 3.2,
            outline_width_px: 1.5,
            outline_color: [0.04, 0.03, 0.05],
            hair_angel_ring_strength: 0.85,
            face_shadow_softness: 0.08,
        }
    }
}

// ─── 3. WS11: GPU Texture Compression & Color-Space Fidelity Policy ──────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TextureSemanticKind {
    AlbedoSrgb,
    NormalTangentLinear,
    OrmRoughnessMetallicAoLinear,
    EmissiveHdr,
    EnvironmentHdri,
    MaskSingleChannel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RecommendedGpuFormat {
    Bc7Srgb,
    Bc7Unorm,
    Bc5Snorm,
    Bc6hUfloat,
    Bc4Unorm,
}

pub fn recommended_gpu_format(kind: TextureSemanticKind) -> (RecommendedGpuFormat, bool) {
    match kind {
        TextureSemanticKind::AlbedoSrgb => (RecommendedGpuFormat::Bc7Srgb, true),
        TextureSemanticKind::NormalTangentLinear => (RecommendedGpuFormat::Bc5Snorm, false),
        TextureSemanticKind::OrmRoughnessMetallicAoLinear => (RecommendedGpuFormat::Bc7Unorm, false),
        TextureSemanticKind::EmissiveHdr => (RecommendedGpuFormat::Bc6hUfloat, false),
        TextureSemanticKind::EnvironmentHdri => (RecommendedGpuFormat::Bc6hUfloat, false),
        TextureSemanticKind::MaskSingleChannel => (RecommendedGpuFormat::Bc4Unorm, false),
    }
}

// ─── 4. WS13: 8-Tier Production Quality Profiles & Scalability Matrix ────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum M39QualityProfileTier {
    Low,
    Medium,
    High,
    Ultra,
    RtxHybrid,
    RtxUltra,
    Cinematic,
    PathTracingReference,
}

impl M39QualityProfileTier {
    pub const ALL: [Self; 8] = [
        Self::Low,
        Self::Medium,
        Self::High,
        Self::Ultra,
        Self::RtxHybrid,
        Self::RtxUltra,
        Self::Cinematic,
        Self::PathTracingReference,
    ];
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct M39QualityProfileSpec {
    pub tier: M39QualityProfileTier,
    pub label: String,
    pub internal_render_scale: f32,
    pub shadow_resolution: u32,
    pub gi_mode: String,
    pub reflections_mode: String,
    pub aa_mode: String,
    pub volumetric_enabled: bool,
    pub texture_anisotropy: u32,
    pub foliage_lod_scale: f32,
    pub geometry_lod_bias: f32,
    pub post_fx_enabled: bool,
    pub rtx_enabled: bool,
    pub path_tracing_spp: u32,
    pub vram_budget_mb: u32,
}

impl M39QualityProfileSpec {
    pub fn for_tier(tier: M39QualityProfileTier) -> Self {
        match tier {
            M39QualityProfileTier::Low => Self {
                tier, label: "Low".into(), internal_render_scale: 0.75, shadow_resolution: 1024,
                gi_mode: "IBL Only".into(), reflections_mode: "IBL".into(), aa_mode: "FXAA/Off".into(),
                volumetric_enabled: false, texture_anisotropy: 4, foliage_lod_scale: 0.5, geometry_lod_bias: 1.5,
                post_fx_enabled: false, rtx_enabled: false, path_tracing_spp: 0, vram_budget_mb: 3072,
            },
            M39QualityProfileTier::Medium => Self {
                tier, label: "Medium".into(), internal_render_scale: 0.85, shadow_resolution: 2048,
                gi_mode: "Probe Cube Low".into(), reflections_mode: "SSR Half-Res".into(), aa_mode: "TAA".into(),
                volumetric_enabled: false, texture_anisotropy: 8, foliage_lod_scale: 0.75, geometry_lod_bias: 0.75,
                post_fx_enabled: true, rtx_enabled: false, path_tracing_spp: 0, vram_budget_mb: 4608,
            },
            M39QualityProfileTier::High => Self {
                tier, label: "High".into(), internal_render_scale: 1.0, shadow_resolution: 2048,
                gi_mode: "Probe Cube Linear".into(), reflections_mode: "SSR Full".into(), aa_mode: "TAA + CAS".into(),
                volumetric_enabled: true, texture_anisotropy: 16, foliage_lod_scale: 1.0, geometry_lod_bias: 0.0,
                post_fx_enabled: true, rtx_enabled: false, path_tracing_spp: 0, vram_budget_mb: 6144,
            },
            M39QualityProfileTier::Ultra => Self {
                tier, label: "Ultra".into(), internal_render_scale: 1.0, shadow_resolution: 4096,
                gi_mode: "Probe Cube High".into(), reflections_mode: "SSR + IBL".into(), aa_mode: "DragonTSR".into(),
                volumetric_enabled: true, texture_anisotropy: 16, foliage_lod_scale: 1.25, geometry_lod_bias: -0.25,
                post_fx_enabled: true, rtx_enabled: false, path_tracing_spp: 0, vram_budget_mb: 8192,
            },
            M39QualityProfileTier::RtxHybrid => Self {
                tier, label: "RTX Hybrid".into(), internal_render_scale: 0.85, shadow_resolution: 2048,
                gi_mode: "RT GI 1-Bounce + SVGF".into(), reflections_mode: "RT Reflections".into(), aa_mode: "DragonTSR".into(),
                volumetric_enabled: true, texture_anisotropy: 16, foliage_lod_scale: 1.0, geometry_lod_bias: 0.0,
                post_fx_enabled: true, rtx_enabled: true, path_tracing_spp: 1, vram_budget_mb: 8192,
            },
            M39QualityProfileTier::RtxUltra => Self {
                tier, label: "RTX Ultra".into(), internal_render_scale: 1.0, shadow_resolution: 4096,
                gi_mode: "RT GI 2-Bounce + SVGF".into(), reflections_mode: "RT Reflections Full".into(), aa_mode: "DragonTSR".into(),
                volumetric_enabled: true, texture_anisotropy: 16, foliage_lod_scale: 1.25, geometry_lod_bias: -0.25,
                post_fx_enabled: true, rtx_enabled: true, path_tracing_spp: 2, vram_budget_mb: 10240,
            },
            M39QualityProfileTier::Cinematic => Self {
                tier, label: "Cinematic".into(), internal_render_scale: 1.0, shadow_resolution: 4096,
                gi_mode: "RT GI Multi-Bounce".into(), reflections_mode: "RT Glossy Full".into(), aa_mode: "DragonTSR Native".into(),
                volumetric_enabled: true, texture_anisotropy: 16, foliage_lod_scale: 1.5, geometry_lod_bias: -0.5,
                post_fx_enabled: true, rtx_enabled: true, path_tracing_spp: 4, vram_budget_mb: 11264,
            },
            M39QualityProfileTier::PathTracingReference => Self {
                tier, label: "Path Tracing Reference".into(), internal_render_scale: 1.0, shadow_resolution: 4096,
                gi_mode: "Unbiased Path Tracer".into(), reflections_mode: "Unbiased Path Tracer".into(), aa_mode: "Accumulation".into(),
                volumetric_enabled: true, texture_anisotropy: 16, foliage_lod_scale: 1.5, geometry_lod_bias: -0.5,
                post_fx_enabled: true, rtx_enabled: true, path_tracing_spp: 256, vram_budget_mb: 11264,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn physical_camera_ev100_dof_anime_textures_and_8_quality_profiles() {
        let mut cam = M39PhysicalCameraLens::default();
        assert!(cam.ev100() > 9.0 && cam.ev100() < 11.0);
        assert!(cam.horizontal_fov_deg() > 50.0 && cam.horizontal_fov_deg() < 60.0);
        assert!(cam.circle_of_confusion_mm(6.0) < 1e-4);
        assert!(cam.circle_of_confusion_mm(20.0) > 0.01);
        cam.post_fx_enabled = false;
        assert_eq!(cam.circle_of_confusion_mm(20.0), 0.0);

        assert_eq!(
            recommended_gpu_format(TextureSemanticKind::NormalTangentLinear),
            (RecommendedGpuFormat::Bc5Snorm, false)
        );
        assert_eq!(
            recommended_gpu_format(TextureSemanticKind::EnvironmentHdri),
            (RecommendedGpuFormat::Bc6hUfloat, false)
        );

        assert_eq!(M39QualityProfileTier::ALL.len(), 8);
        for tier in M39QualityProfileTier::ALL {
            let p = M39QualityProfileSpec::for_tier(tier);
            assert!(p.vram_budget_mb <= 11_264, "Profile {:?} must fit 12GB RTX 3060 budget", tier);
        }
    }
}
