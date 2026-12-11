//! Adaptive Visual Quality Controller & Hardware Capability Detection
//! (`engine_render::adaptive_quality`).
//!
//! Scales graphics quality independently per subsystem without ever altering gameplay or physics!

use crate::gi::GiQuality;
use crate::view_mode::RenderSettings;
use serde::{Deserialize, Deserializer, Serialize};

pub use engine_core::settings::QualityTier;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HardwareCapabilityProfile {
    pub gpu_name: String,
    pub vram_mb: u64,
    pub supports_compute: bool,
    pub supports_ray_tracing: bool,
    pub supports_mesh_shaders: bool,
    pub supports_hdr_output: bool,
    pub recommended_tier: QualityTier,
}

impl HardwareCapabilityProfile {
    pub fn classify(
        gpu_name: impl Into<String>,
        vram_mb: u64,
        supports_rt: bool,
        supports_mesh: bool,
    ) -> Self {
        let recommended_tier = if vram_mb >= 12_288 && supports_rt {
            QualityTier::Ultra
        } else if vram_mb >= 8_192 {
            QualityTier::High
        } else if vram_mb >= 4_096 {
            QualityTier::Medium
        } else {
            QualityTier::Low
        };
        Self {
            gpu_name: gpu_name.into(),
            vram_mb,
            supports_compute: true,
            supports_ray_tracing: supports_rt,
            supports_mesh_shaders: supports_mesh,
            supports_hdr_output: true,
            recommended_tier,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdaptiveQualityController {
    pub auto_enabled: bool,
    /// Desired frame rate for opt-in adaptation. Zero disables the target.
    #[serde(deserialize_with = "deserialize_target_fps")]
    pub target_fps: u32,
    pub min_render_scale: f32,
    pub max_render_scale: f32,
    pub current_tier: QualityTier,
    pub current_render_scale: f32,
    pub cooldown_frames: u32,
    pub decisions_log: Vec<String>,
}

fn deserialize_target_fps<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u32, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Input {
        Rate(u32),
        Legacy(String),
    }

    match Input::deserialize(deserializer)? {
        Input::Rate(rate) => Ok(rate),
        Input::Legacy(label) if label == "Uncapped" => Ok(0),
        Input::Legacy(label) => label
            .strip_prefix("Fps")
            .and_then(|rate| rate.parse().ok())
            .ok_or_else(|| serde::de::Error::custom("Expected a numeric target frame rate")),
    }
}

impl Default for AdaptiveQualityController {
    fn default() -> Self {
        Self {
            auto_enabled: false,
            target_fps: 60,
            min_render_scale: 0.65,
            max_render_scale: 1.0,
            current_tier: QualityTier::High,
            current_render_scale: 1.0,
            cooldown_frames: 0,
            decisions_log: Vec::new(),
        }
    }
}

impl AdaptiveQualityController {
    pub fn apply_tier(tier: QualityTier, settings: &mut RenderSettings) {
        if tier != QualityTier::Custom {
            settings.raster_target_fps = 0;
            settings.raster_detail = Default::default();
        }
        match tier {
            QualityTier::IntegratedGpu => {
                settings.gi_quality = GiQuality::Low;
                settings.gi_ao_strength = 0.35;
                settings.bloom_intensity = 0.05;
                settings.fog_density = 0.002;
                settings.render_scale = 0.85;
                settings.raster_target_fps = 30;
                settings.raster_detail.shadow_quality = Some(GiQuality::Low);
                settings.raster_detail.lod_bias = 0.5;
                settings.raster_detail.texture_mip_bias = 0.5;
                settings.raster_detail.reflections = false;
                settings.raster_aa = crate::view_mode::RasterAa::Native;
            }
            QualityTier::VeryLow | QualityTier::Low => {
                settings.gi_quality = GiQuality::Low;
                settings.gi_ao_strength = 0.35;
                settings.bloom_intensity = 0.05;
                settings.fog_density = 0.002;
                settings.render_scale = if tier == QualityTier::VeryLow {
                    0.70
                } else {
                    0.85
                };
            }
            QualityTier::Medium => {
                settings.gi_quality = GiQuality::Medium;
                settings.gi_ao_strength = 0.55;
                settings.bloom_intensity = 0.16;
                settings.fog_density = 0.006;
                settings.render_scale = 0.95;
            }
            QualityTier::High => {
                settings.gi_quality = GiQuality::High;
                settings.gi_ao_strength = 0.72;
                settings.bloom_intensity = 0.22;
                settings.fog_density = 0.008;
                settings.render_scale = 1.0;
            }
            QualityTier::Ultra | QualityTier::Cinematic => {
                settings.gi_quality = GiQuality::Ultra;
                settings.gi_ao_strength = 0.85;
                settings.bloom_intensity = 0.28;
                settings.fog_density = 0.010;
                settings.render_scale = if tier == QualityTier::Cinematic {
                    1.25
                } else {
                    1.0
                };
            }
            QualityTier::Custom => {}
        }
    }

    /// Evaluates frame telemetry with hysteresis + cooldown to avoid quality ping-ponging.
    pub fn step(&mut self, gpu_frame_ms: f32, settings: &mut RenderSettings) {
        self.step_impl(gpu_frame_ms, Some(settings));
    }

    /// The raster resolution controller can change sampling independently of GI.
    pub fn resolution(&mut self, max_scale: f32, target: u32, gpu_ms: Option<f64>) -> f32 {
        let max_scale = if max_scale.is_finite() {
            max_scale.clamp(0.5, 1.0)
        } else {
            1.0
        };
        if target == 0
            || !self.auto_enabled
            || self.max_render_scale != max_scale
            || self.target_fps != target
        {
            self.auto_enabled = target != 0;
            self.target_fps = target;
            self.max_render_scale = max_scale;
            self.min_render_scale = 0.5;
            self.current_render_scale = max_scale;
            self.cooldown_frames = 8;
        }
        if let Some(ms) = gpu_ms.filter(|ms| ms.is_finite() && *ms > 0.0) {
            self.step_impl(ms as f32, None);
        }
        self.current_render_scale
    }

    fn step_impl(&mut self, gpu_frame_ms: f32, mut settings: Option<&mut RenderSettings>) {
        if !self.auto_enabled || self.target_fps == 0 || !gpu_frame_ms.is_finite() {
            return;
        }
        if self.cooldown_frames > 0 {
            self.cooldown_frames -= 1;
            return;
        }
        if self.decisions_log.len() >= 128 {
            self.decisions_log.drain(..32);
        }
        let target_ms = 1000.0 / self.target_fps as f32;
        if gpu_frame_ms > target_ms * 1.15 {
            // Over budget: gently step down render scale first, then GI quality
            if self.current_render_scale > self.min_render_scale + 0.02 {
                self.current_render_scale =
                    (self.current_render_scale - 0.05).max(self.min_render_scale);
                if let Some(settings) = settings.as_deref_mut() {
                    settings.render_scale = self.current_render_scale;
                }
                self.decisions_log.push(format!(
                    "GPU {:.2}ms > {:.2}ms -> scale {:.2}",
                    gpu_frame_ms, target_ms, self.current_render_scale
                ));
            } else if let Some(settings) = settings
                .as_deref_mut()
                .filter(|s| s.gi_quality != GiQuality::Low)
            {
                settings.gi_quality = match settings.gi_quality {
                    GiQuality::Ultra => GiQuality::High,
                    GiQuality::High => GiQuality::Medium,
                    GiQuality::Medium | GiQuality::Low => GiQuality::Low,
                };
                self.decisions_log.push(format!(
                    "GPU {:.2}ms -> GI {:?}",
                    gpu_frame_ms, settings.gi_quality
                ));
            }
            self.cooldown_frames = 30;
        } else if gpu_frame_ms < target_ms * 0.72
            && self.current_render_scale < self.max_render_scale - 0.02
        {
            self.current_render_scale =
                (self.current_render_scale + 0.05).min(self.max_render_scale);
            if let Some(settings) = settings.as_deref_mut() {
                settings.render_scale = self.current_render_scale;
            }
            self.decisions_log.push(format!(
                "Headroom {:.2}ms -> scale {:.2}",
                gpu_frame_ms, self.current_render_scale
            ));
            self.cooldown_frames = 45;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_scale_ignores_gpu_pressure_and_dynamic_scale_has_a_dead_band() {
        let mut controller = AdaptiveQualityController::default();
        for _ in 0..100 {
            assert_eq!(controller.resolution(0.75, 0, Some(90.0)), 0.75);
        }
        for _ in 0..40 {
            assert_eq!(controller.resolution(0.85, 30, Some(33.0)), 0.85);
        }
        let lower = controller.resolution(0.85, 30, Some(48.0));
        assert!(lower < 0.85);
        for _ in 0..30 {
            assert_eq!(controller.resolution(0.85, 30, Some(10.0)), lower);
        }
        assert!(controller.resolution(0.85, 30, Some(10.0)) > lower);
        assert_eq!(controller.resolution(1.0, 0, None), 1.0);
    }

    #[test]
    fn adaptive_target_accepts_custom_rates_and_reads_legacy_settings() {
        let mut settings = serde_json::to_value(AdaptiveQualityController::default()).unwrap();
        settings["target_fps"] = serde_json::json!("Fps144");
        let mut controller: AdaptiveQualityController = serde_json::from_value(settings).unwrap();
        assert_eq!(controller.target_fps, 144);
        controller.target_fps = 237;
        assert_eq!(serde_json::to_value(controller).unwrap()["target_fps"], 237);
    }

    #[test]
    fn test_adaptive_quality_hysteresis_never_oscillates() {
        let hw = HardwareCapabilityProfile::classify("NVIDIA GeForce RTX 3060", 12288, true, true);
        assert_eq!(hw.recommended_tier, QualityTier::Ultra);

        let mut ctrl = AdaptiveQualityController {
            auto_enabled: true,
            ..Default::default()
        };
        let mut settings = RenderSettings::default();
        // Simulate GPU spike > 19.2ms (over 60 FPS 16.6ms * 1.15)
        ctrl.step(24.0, &mut settings);
        assert!(settings.render_scale < 1.0);
        // Immediate next frame should respect cooldown
        let prev = settings.render_scale;
        ctrl.step(24.0, &mut settings);
        assert_eq!(settings.render_scale, prev);
    }
}

// ============================================================================
// MANDATO 31 WS20 & WS27 — EXPLICIT PER-PASS GPU MILLISECOND BUDGET CONTROLLER
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ResolutionTargetClass {
    Hd1080p120Fps,
    Qhd1440p90Fps,
    Uhd4kReconstructed60Fps,
    Uhd4kNative45Fps,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct FramePassBudgetsMs {
    pub target_class: ResolutionTargetClass,
    pub total_frame_ms: f32,
    pub shadow_vsm_ms: f32,
    pub gi_ddgi_restir_ms: f32,
    pub main_shading_or_rtx_ms: f32,
    pub temporal_denoise_tsr_ms: f32,
    pub vfx_particles_ms: f32,
    pub post_tonemap_ms: f32,
}

impl FramePassBudgetsMs {
    pub fn for_target(target_class: ResolutionTargetClass) -> Self {
        match target_class {
            ResolutionTargetClass::Hd1080p120Fps => Self {
                target_class,
                total_frame_ms: 8.33,
                shadow_vsm_ms: 1.10,
                gi_ddgi_restir_ms: 1.40,
                main_shading_or_rtx_ms: 3.60,
                temporal_denoise_tsr_ms: 0.90,
                vfx_particles_ms: 0.75,
                post_tonemap_ms: 0.58,
            },
            ResolutionTargetClass::Qhd1440p90Fps => Self {
                target_class,
                total_frame_ms: 11.11,
                shadow_vsm_ms: 1.45,
                gi_ddgi_restir_ms: 1.85,
                main_shading_or_rtx_ms: 5.10,
                temporal_denoise_tsr_ms: 1.25,
                vfx_particles_ms: 0.85,
                post_tonemap_ms: 0.61,
            },
            ResolutionTargetClass::Uhd4kReconstructed60Fps => Self {
                target_class,
                total_frame_ms: 16.67,
                shadow_vsm_ms: 1.80,
                gi_ddgi_restir_ms: 2.30,
                main_shading_or_rtx_ms: 8.20,
                temporal_denoise_tsr_ms: 2.10,
                vfx_particles_ms: 1.25,
                post_tonemap_ms: 1.02,
            },
            ResolutionTargetClass::Uhd4kNative45Fps => Self {
                target_class,
                total_frame_ms: 22.22,
                shadow_vsm_ms: 2.20,
                gi_ddgi_restir_ms: 2.90,
                main_shading_or_rtx_ms: 12.00,
                temporal_denoise_tsr_ms: 2.80,
                vfx_particles_ms: 1.30,
                post_tonemap_ms: 1.02,
            },
        }
    }

    /// Recommends deterministic controlled degradation step when a specific pass exceeds budget (`WS20`, `WS27`).
    pub fn recommend_mitigation(
        &self,
        measured_rtx_ms: f32,
        measured_denoise_ms: f32,
        measured_vfx_ms: f32,
    ) -> Option<&'static str> {
        let total = measured_rtx_ms + measured_denoise_ms + measured_vfx_ms;
        if total <= self.total_frame_ms {
            return None;
        }
        if measured_denoise_ms > self.temporal_denoise_tsr_ms * 1.25 {
            Some("Switch wide SVGF Pass-B to disocclusion-only & activate DragonTSR 0.67x internal scale")
        } else if measured_rtx_ms > self.main_shading_or_rtx_ms * 1.20 {
            Some("Step RayBudgetPreset down to Performance1Spp & lower reflection roughness cutoff to 0.50")
        } else if measured_vfx_ms > self.vfx_particles_ms * 1.25 {
            Some("Route translucent particles to Half-Resolution Bilateral VFX target")
        } else {
            Some("Lower TSR internal render scale by 0.08 within [0.50..1.00]")
        }
    }
}
