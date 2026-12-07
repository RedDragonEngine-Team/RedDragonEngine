//! Professional Color Science, Tone Mapping Operators, Color Grading & Auto-Exposure
//! (`engine_render::color_grading`).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[repr(u32)]
pub enum ToneMapperKind {
    #[default]
    AcesFilmic = 0,
    AgX = 1,
    Filmic = 2,
    Reinhard = 3,
}

impl ToneMapperKind {
    pub const ALL: [Self; 4] = [Self::AcesFilmic, Self::AgX, Self::Filmic, Self::Reinhard];

    pub fn label(self) -> &'static str {
        match self {
            Self::AcesFilmic => "ACES Filmic",
            Self::AgX => "AgX (Modern)",
            Self::Filmic => "Uncharted2 Filmic",
            Self::Reinhard => "Reinhard",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ColorGradingSettings {
    /// Color temperature in Kelvin (2500K warm .. 6500K D65 neutral .. 10000K cool).
    pub white_balance_k: f32,
    pub contrast: f32,
    pub vibrance: f32,
    pub lift: [f32; 3],
    pub gamma: [f32; 3],
    pub gain: [f32; 3],
}

impl Default for ColorGradingSettings {
    fn default() -> Self {
        Self {
            white_balance_k: 6500.0,
            contrast: 1.0,
            vibrance: 1.05,
            lift: [0.0, 0.0, 0.0],
            gamma: [1.0, 1.0, 1.0],
            gain: [1.0, 1.0, 1.0],
        }
    }
}

impl ColorGradingSettings {
    /// Converts `white_balance_k` into an approximate linear RGB multiplier relative to D65 (6500K).
    pub fn white_balance_rgb(&self) -> [f32; 3] {
        let k = self.white_balance_k.clamp(2500.0, 10000.0);
        let t = (k - 6500.0) / 3500.0; // -1.14 .. +1.0
        if t >= 0.0 {
            [1.0 - t * 0.14, 1.0 - t * 0.03, 1.0 + t * 0.18]
        } else {
            [1.0 + (-t) * 0.18, 1.0 + (-t) * 0.04, 1.0 - (-t) * 0.22]
        }
    }
}

/// Smooth logarithmic auto-exposure adaptation controller with EV clamping.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct AutoExposureController {
    pub enabled: bool,
    pub min_ev: f32,
    pub max_ev: f32,
    pub compensation_ev: f32,
    pub adaptation_speed: f32,
    pub current_exposure: f32,
}

impl Default for AutoExposureController {
    fn default() -> Self {
        Self {
            enabled: false,
            min_ev: -2.0,
            max_ev: 3.5,
            compensation_ev: 0.0,
            adaptation_speed: 2.2,
            current_exposure: 1.15,
        }
    }
}

impl AutoExposureController {
    /// Adapts `current_exposure` toward the target exposure derived from `scene_avg_luminance`.
    pub fn update(&mut self, scene_avg_luminance: f32, dt: f32) -> f32 {
        if !self.enabled || !scene_avg_luminance.is_finite() || !dt.is_finite() || dt <= 0.0 {
            return self.current_exposure;
        }
        let lum = scene_avg_luminance.max(0.001);
        let key_value = 0.18;
        let raw_ev = (key_value / lum).log2() + self.compensation_ev;
        let clamped_ev = raw_ev.clamp(self.min_ev, self.max_ev);
        let target_exp = clamped_ev.exp2().clamp(0.15, 8.0);
        let alpha = 1.0 - (-self.adaptation_speed.max(0.1) * dt).exp();
        self.current_exposure += (target_exp - self.current_exposure) * alpha;
        self.current_exposure
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_auto_exposure_smooth_adaptation_and_white_balance() {
        let mut ae = AutoExposureController { enabled: true, ..Default::default() };
        let start = ae.current_exposure;
        // Dark room (lum = 0.03) should smoothly raise exposure
        for _ in 0..30 {
            ae.update(0.03, 1.0 / 60.0);
        }
        assert!(ae.current_exposure > start, "Dark scene must raise exposure");

        let warm = ColorGradingSettings { white_balance_k: 3200.0, ..Default::default() }.white_balance_rgb();
        let cool = ColorGradingSettings { white_balance_k: 9000.0, ..Default::default() }.white_balance_rgb();
        assert!(warm[0] > warm[2] && cool[2] > cool[0]);
    }
}
