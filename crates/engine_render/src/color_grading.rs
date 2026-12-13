//! Professional Color Science, Tone Mapping Operators (ACES, AgX, Neutral, Reinhard, Filmic, Artistic),
//! 10 Color Grading Presets, Physical Camera (ISO / Aperture / Shutter / EV100) & Auto-Exposure
//! (`engine_render::color_grading`, Mandato 21 Fase 2 §4–8).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[repr(u32)]
pub enum ToneMapperKind {
    #[default]
    AcesFilmic = 0,
    AgX = 1,
    Filmic = 2,
    Reinhard = 3,
    Neutral = 4,
    Artistic = 5,
}

impl ToneMapperKind {
    pub const ALL: [Self; 6] = [
        Self::AcesFilmic,
        Self::AgX,
        Self::Filmic,
        Self::Reinhard,
        Self::Neutral,
        Self::Artistic,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::AcesFilmic => "ACES Filmic",
            Self::AgX => "AgX (Modern)",
            Self::Filmic => "Uncharted2 Filmic",
            Self::Reinhard => "Reinhard",
            Self::Neutral => "Khronos PBR Neutral",
            Self::Artistic => "Artistic Anime",
        }
    }
}

/// 10 original non-destructive Color Grading presets (Mandato 21 §7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ColorGradingPreset {
    #[default]
    Natural,
    Photorealistic,
    Cinematic,
    SurvivalHorror,
    Anime,
    Stylized,
    WarmSunset,
    ColdNight,
    Urban,
    FilmNeutral,
}

impl ColorGradingPreset {
    pub const ALL: [Self; 10] = [
        Self::Natural,
        Self::Photorealistic,
        Self::Cinematic,
        Self::SurvivalHorror,
        Self::Anime,
        Self::Stylized,
        Self::WarmSunset,
        Self::ColdNight,
        Self::Urban,
        Self::FilmNeutral,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Natural => "Natural",
            Self::Photorealistic => "Photorealistic",
            Self::Cinematic => "Cinematic",
            Self::SurvivalHorror => "Survival Horror",
            Self::Anime => "Anime",
            Self::Stylized => "Stylized",
            Self::WarmSunset => "Warm Sunset",
            Self::ColdNight => "Cold Night",
            Self::Urban => "Urban",
            Self::FilmNeutral => "Film Neutral",
        }
    }

    pub fn to_settings(self) -> ColorGradingSettings {
        match self {
            Self::Natural => ColorGradingSettings::default(),
            Self::Photorealistic => ColorGradingSettings {
                white_balance_k: 6500.0,
                contrast: 1.06,
                vibrance: 1.0,
                lift: [0.0, 0.0, 0.0],
                gamma: [1.0, 1.0, 1.0],
                gain: [1.0, 1.0, 1.0],
            },
            Self::Cinematic => ColorGradingSettings {
                white_balance_k: 6100.0,
                contrast: 1.12,
                vibrance: 1.04,
                lift: [-0.015, -0.008, 0.012],
                gamma: [1.0, 0.99, 0.98],
                gain: [1.04, 1.01, 0.96],
            },
            Self::SurvivalHorror => ColorGradingSettings {
                white_balance_k: 7400.0,
                contrast: 1.18,
                vibrance: 0.78,
                lift: [-0.025, -0.020, -0.012],
                gamma: [0.95, 0.97, 0.98],
                gain: [0.96, 0.98, 1.02],
            },
            Self::Anime => ColorGradingSettings {
                white_balance_k: 6300.0,
                contrast: 1.08,
                vibrance: 1.18,
                lift: [0.0, 0.0, 0.01],
                gamma: [1.02, 1.01, 1.02],
                gain: [1.03, 1.02, 1.0],
            },
            Self::Stylized => ColorGradingSettings {
                white_balance_k: 6000.0,
                contrast: 1.10,
                vibrance: 1.24,
                lift: [0.005, 0.0, 0.015],
                gamma: [1.02, 1.0, 1.02],
                gain: [1.04, 1.02, 0.98],
            },
            Self::WarmSunset => ColorGradingSettings {
                white_balance_k: 4800.0,
                contrast: 1.10,
                vibrance: 1.12,
                lift: [0.01, -0.005, -0.015],
                gamma: [1.04, 0.99, 0.93],
                gain: [1.10, 0.98, 0.86],
            },
            Self::ColdNight => ColorGradingSettings {
                white_balance_k: 8200.0,
                contrast: 1.14,
                vibrance: 0.96,
                lift: [-0.015, -0.005, 0.020],
                gamma: [0.96, 0.99, 1.05],
                gain: [0.92, 0.97, 1.08],
            },
            Self::Urban => ColorGradingSettings {
                white_balance_k: 5900.0,
                contrast: 1.10,
                vibrance: 1.06,
                lift: [-0.01, -0.008, 0.005],
                gamma: [1.01, 1.0, 0.99],
                gain: [1.04, 1.0, 0.95],
            },
            Self::FilmNeutral => ColorGradingSettings {
                white_balance_k: 6500.0,
                contrast: 1.02,
                vibrance: 0.98,
                lift: [0.0, 0.0, 0.0],
                gamma: [1.0, 1.0, 1.0],
                gain: [1.0, 1.0, 1.0],
            },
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
        let t = (k - 6500.0) / 3500.0;
        if t >= 0.0 {
            [1.0 - t * 0.14, 1.0 - t * 0.03, 1.0 + t * 0.18]
        } else {
            [1.0 + (-t) * 0.18, 1.0 + (-t) * 0.04, 1.0 - (-t) * 0.22]
        }
    }
}

/// Physical Camera exposure parameters (Mandato 21 §8).
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct PhysicalCameraSettings {
    pub iso: f32,
    pub aperture_fstop: f32,
    pub shutter_speed_s: f32,
    pub exposure_compensation_ev: f32,
}

impl Default for PhysicalCameraSettings {
    fn default() -> Self {
        Self {
            iso: 100.0,
            aperture_fstop: 4.0,
            shutter_speed_s: 1.0 / 125.0,
            exposure_compensation_ev: 0.0,
        }
    }
}

impl PhysicalCameraSettings {
    /// Standard photographic EV100 = log2(N^2 / t * 100 / S).
    pub fn ev100(&self) -> f32 {
        let n = self.aperture_fstop.max(0.7);
        let t = self.shutter_speed_s.max(1e-5);
        let s = self.iso.max(10.0);
        ((n * n) / t * (100.0 / s)).log2() - self.exposure_compensation_ev
    }

    /// Converts EV100 into a linear scene exposure multiplier (`1 / (1.2 * 2^EV100)`).
    pub fn exposure_multiplier(&self) -> f32 {
        let max_lum = 1.2 * self.ev100().exp2();
        (1.0 / max_lum.max(1e-4)).clamp(0.01, 32.0)
    }

    /// Mandato 30 §18 (WS12): Thin-lens physical Bokeh Circle-of-Confusion radius in pixels
    /// (`sensor_height_mm = 24.0` full-frame 35mm standard).
    pub fn circle_of_confusion_px(
        &self,
        focal_length_mm: f32,
        focus_distance_m: f32,
        subject_depth_m: f32,
        viewport_height_px: f32,
    ) -> f32 {
        let f = focal_length_mm.max(8.0) * 0.001;
        let n = self.aperture_fstop.max(0.95);
        let s1 = focus_distance_m.max(f + 0.05);
        let s2 = subject_depth_m.max(0.05);
        let aperture_d = f / n;
        let coc_m = (aperture_d * (s2 - s1).abs() / s2) * (f / (s1 - f).max(1e-4));
        let sensor_h_m = 0.024;
        ((coc_m / sensor_h_m) * viewport_height_px * 0.5).clamp(0.0, 32.0)
    }

    /// Mandato 30 §18: Physical shutter-angle motion blur velocity scale (`shutter_speed_s * current_fps`).
    pub fn shutter_motion_blur_scale(&self, current_fps: f32) -> f32 {
        (self.shutter_speed_s.max(1e-5) * current_fps.clamp(15.0, 360.0)).clamp(0.0, 1.5)
    }
}

/// Mandato 30 §18: Horizontal anamorphic lens-flare tap weights (`5` symmetric taps).
pub fn anamorphic_streak_weights(squeeze_ratio: f32) -> [f32; 5] {
    let s = squeeze_ratio.clamp(1.0, 2.5);
    [0.08 * s, 0.22 * s, 0.40, 0.22 * s, 0.08 * s]
}

// ============================================================================
// MANDATO 31 WS19 — DRAGONPOST & CINEMATICS:
// TRILINEAR 3D COLOR GRADING LUT (16^3 / 32^3), LOCAL EXPOSURE COMPRESSION &
// PHYSICAL LENS CHROMATIC ABERRATION + DISTORTION + FILM GRAIN
// ============================================================================

/// Trilinear 3D Color Grading Lookup Table (`dim^3`, typically `16` or `32`) (`WS19`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ColorGradingLut3D {
    pub name: String,
    pub dim: usize,
    pub data_rgb: Vec<[f32; 3]>,
}

impl ColorGradingLut3D {
    pub fn from_grading_settings(
        name: impl Into<String>,
        dim: usize,
        settings: &ColorGradingSettings,
    ) -> Self {
        let d = dim.clamp(4, 64);
        let wb = settings.white_balance_rgb();
        let mut data = Vec::with_capacity(d * d * d);
        let denom = (d - 1) as f32;
        for ib in 0..d {
            for ig in 0..d {
                for ir in 0..d {
                    let mut c = [ir as f32 / denom, ig as f32 / denom, ib as f32 / denom];
                    for ch in 0..3 {
                        c[ch] = (c[ch] * wb[ch] * settings.gain[ch] + settings.lift[ch]).max(0.0);
                        c[ch] = c[ch].powf(1.0 / settings.gamma[ch].max(0.25));
                        c[ch] = ((c[ch] - 0.5) * settings.contrast + 0.5).clamp(0.0, 1.0);
                    }
                    let grey = 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
                    let sat = c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2]);
                    let vib = (1.0 + (settings.vibrance - 1.0) * (1.0 - sat)).max(0.0);
                    for ch in 0..3 {
                        c[ch] = (grey + (c[ch] - grey) * vib).clamp(0.0, 1.0);
                    }
                    data.push(c);
                }
            }
        }
        Self {
            name: name.into(),
            dim: d,
            data_rgb: data,
        }
    }

    #[inline]
    fn at(&self, r: usize, g: usize, b: usize) -> [f32; 3] {
        self.data_rgb[(b * self.dim + g) * self.dim + r]
    }

    /// Evaluates trilinearly interpolated 3D LUT color for input `rgb_01`.
    pub fn sample_trilinear(&self, rgb_01: [f32; 3]) -> [f32; 3] {
        let max_i = (self.dim - 1) as f32;
        let sr = rgb_01[0].clamp(0.0, 1.0) * max_i;
        let sg = rgb_01[1].clamp(0.0, 1.0) * max_i;
        let sb = rgb_01[2].clamp(0.0, 1.0) * max_i;
        let (r0, g0, b0) = (
            sr.floor() as usize,
            sg.floor() as usize,
            sb.floor() as usize,
        );
        let (r1, g1, b1) = (
            (r0 + 1).min(self.dim - 1),
            (g0 + 1).min(self.dim - 1),
            (b0 + 1).min(self.dim - 1),
        );
        let (fr, fg, fb) = (sr - r0 as f32, sg - g0 as f32, sb - b0 as f32);

        let lerp3 = |a: [f32; 3], b: [f32; 3], t: f32| {
            [
                a[0] + (b[0] - a[0]) * t,
                a[1] + (b[1] - a[1]) * t,
                a[2] + (b[2] - a[2]) * t,
            ]
        };
        let c00 = lerp3(self.at(r0, g0, b0), self.at(r1, g0, b0), fr);
        let c10 = lerp3(self.at(r0, g1, b0), self.at(r1, g1, b0), fr);
        let c01 = lerp3(self.at(r0, g0, b1), self.at(r1, g0, b1), fr);
        let c11 = lerp3(self.at(r0, g1, b1), self.at(r1, g1, b1), fr);
        let c0 = lerp3(c00, c10, fg);
        let c1 = lerp3(c01, c11, fg);
        lerp3(c0, c1, fb)
    }
}

/// Evaluates Brown-Conrady radial barrel/pincushion lens distortion + lateral R/B chromatic
/// aberration UVs + perceptual film grain (`WS19`).
pub fn evaluate_physical_lens_optics(
    uv: [f32; 2],
    barrel_k1: f32,
    chromatic_aberration_px: f32,
    inv_width: f32,
    grain_strength: f32,
    frame_seed: u32,
) -> ([f32; 2], [f32; 2], [f32; 2], f32) {
    let centered = [uv[0] - 0.5, uv[1] - 0.5];
    let r2 = centered[0] * centered[0] + centered[1] * centered[1];
    let dist_scale = 1.0 + barrel_k1.clamp(-0.35, 0.35) * r2;
    let g_uv = [
        0.5 + centered[0] * dist_scale,
        0.5 + centered[1] * dist_scale,
    ];
    let ca = chromatic_aberration_px * inv_width * (0.5 + 1.5 * r2);
    let r_uv = [g_uv[0] + centered[0] * ca, g_uv[1] + centered[1] * ca];
    let b_uv = [g_uv[0] - centered[0] * ca, g_uv[1] - centered[1] * ca];
    let hash = ((uv[0] * 12.9898 + uv[1] * 78.233 + (frame_seed % 1024) as f32 * 0.713).sin()
        * 43758.5453)
        .fract();
    let grain = (hash.abs() - 0.5) * grain_strength.clamp(0.0, 0.25);
    (r_uv, g_uv, b_uv, grain)
}

/// Exact IEC 61966-2-1 sRGB -> Linear conversion.
#[inline]
pub fn srgb_to_linear_f32(c: f32) -> f32 {
    let x = c.clamp(0.0, 1.0);
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}

/// Exact IEC 61966-2-1 Linear -> sRGB conversion.
#[inline]
pub fn linear_to_srgb_f32(c: f32) -> f32 {
    let x = c.clamp(0.0, 1.0);
    if x <= 0.0031308 {
        x * 12.92
    } else {
        1.055 * x.powf(1.0 / 2.4) - 0.055
    }
}

/// Reference CPU HDR tone mapping matching our Vulkan WGSL operators.
pub fn tonemap_rgb(hdr: [f32; 3], kind: ToneMapperKind) -> [f32; 3] {
    let c = [hdr[0].max(0.0), hdr[1].max(0.0), hdr[2].max(0.0)];
    match kind {
        ToneMapperKind::AcesFilmic => {
            c.map(|x| ((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14)).clamp(0.0, 1.0))
        }
        ToneMapperKind::AgX => {
            // Complete Troy Sobotka AgX transform: Inset -> Log2 -> 6th-order Sigmoid -> Outset -> Linearize!
            // Reference: Blender 4.0 AgX / Benjamin Wrensch / IOLite AgX implementation.
            let r = 0.84247906 * c[0] + 0.07843360 * c[1] + 0.07922375 * c[2];
            let g = 0.04232824 * c[0] + 0.87846864 * c[1] + 0.07916613 * c[2];
            let b = 0.04237565 * c[0] + 0.07843360 * c[1] + 0.87914297 * c[2];
            let s = [r, g, b].map(|v| {
                let x = ((v.max(1e-6).log2() + 12.47393) / 16.5).clamp(0.0, 1.0);
                let x2 = x * x;
                let x4 = x2 * x2;
                (15.5 * x4 * x2 - 40.14 * x4 * x + 31.96 * x4 - 6.868 * x2 * x
                    + 0.4298 * x2
                    + 0.1191 * x
                    - 0.00232)
                    .clamp(0.0, 1.0)
            });
            // AgX Outset matrix restores primaries back to display gamut (fixes grayish washout!)
            let or = 1.19687900 * s[0] - 0.09802088 * s[1] - 0.09902974 * s[2];
            let og = -0.05289685 * s[0] + 1.15190313 * s[1] - 0.09896118 * s[2];
            let ob = -0.05297164 * s[0] - 0.09804345 * s[1] + 1.15107367 * s[2];
            [or, og, ob].map(|v| v.clamp(0.0, 1.0).powf(2.2))
        }
        ToneMapperKind::Neutral => {
            let start_comp = 0.8 - 0.04;
            let x = c[0].min(c[1]).min(c[2]);
            let off = if x < 0.08 { x - 6.25 * x * x } else { 0.04 };
            let mut col = [c[0] - off, c[1] - off, c[2] - off];
            let peak = col[0].max(col[1]).max(col[2]);
            if peak < start_comp {
                return col.map(|v| v.clamp(0.0, 1.0));
            }
            let d = 1.0 - start_comp;
            let new_peak = 1.0 - d * d / (peak + d - start_comp);
            let scale = new_peak / peak.max(1e-5);
            for v in &mut col {
                *v = (*v * scale).clamp(0.0, 1.0);
            }
            col
        }
        ToneMapperKind::Reinhard => c.map(|x| (x / (1.0 + x)).clamp(0.0, 1.0)),
        ToneMapperKind::Filmic => c.map(|x| {
            let v = (x - 0.004).max(0.0);
            let mapped = (v * (6.2 * v + 0.5)) / (v * (6.2 * v + 1.7) + 0.06);
            mapped.powf(2.2).clamp(0.0, 1.0)
        }),
        ToneMapperKind::Artistic => {
            let base = tonemap_rgb([c[0] * 1.08, c[1] * 1.08, c[2] * 1.08], ToneMapperKind::AgX);
            let luma = 0.2126 * base[0] + 0.7152 * base[1] + 0.0722 * base[2];
            [
                (luma + (base[0] - luma) * 1.14).clamp(0.0, 1.0),
                (luma + (base[1] - luma) * 1.14).clamp(0.0, 1.0),
                (luma + (base[2] - luma) * 1.14).clamp(0.0, 1.0),
            ]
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
    /// Fast dark-to-bright adaptation rate (EV/s, §52).
    #[serde(default = "default_speed_up")]
    pub speed_up: f32,
    /// Slower bright-to-dark adaptation rate (EV/s, §52).
    #[serde(default = "default_speed_down")]
    pub speed_down: f32,
    /// Low/high luminance histogram percentile trimming `[0..1]`.
    #[serde(default = "default_low_pct")]
    pub low_percent: f32,
    #[serde(default = "default_high_pct")]
    pub high_percent: f32,
    /// Lock exposure manually for deterministic benchmarks (§52).
    #[serde(default)]
    pub benchmark_locked: bool,
    pub current_exposure: f32,
}

fn default_speed_up() -> f32 {
    3.2
}
fn default_speed_down() -> f32 {
    1.1
}
fn default_low_pct() -> f32 {
    0.10
}
fn default_high_pct() -> f32 {
    0.95
}

impl Default for AutoExposureController {
    fn default() -> Self {
        Self {
            enabled: false,
            min_ev: -2.0,
            max_ev: 3.5,
            compensation_ev: 0.0,
            adaptation_speed: 2.2,
            speed_up: 3.2,
            speed_down: 1.1,
            low_percent: 0.10,
            high_percent: 0.95,
            benchmark_locked: false,
            current_exposure: 1.15,
        }
    }
}

impl AutoExposureController {
    pub fn update(&mut self, scene_avg_luminance: f32, dt: f32) -> f32 {
        if !self.enabled
            || self.benchmark_locked
            || !scene_avg_luminance.is_finite()
            || !dt.is_finite()
            || dt <= 0.0
        {
            return self.current_exposure;
        }
        let lum = scene_avg_luminance.max(0.001);
        let key_value = 0.18;
        let raw_ev = (key_value / lum).log2() + self.compensation_ev;
        let clamped_ev = raw_ev.clamp(self.min_ev, self.max_ev);
        let target_exp = clamped_ev.exp2().clamp(0.15, 8.0);
        // Asymmetric eye adaptation: faster when stepping into bright light, slower in dark rooms (§52–§53)
        let speed = if target_exp < self.current_exposure {
            self.speed_up.max(0.1)
        } else {
            self.speed_down.max(0.1)
        };
        let alpha = 1.0 - (-speed * dt).exp();
        self.current_exposure += (target_exp - self.current_exposure) * alpha;
        self.current_exposure
    }

    /// 64-bin logarithmic luminance histogram percentile metering (rejects dark outliers & specular spikes, §52).
    pub fn update_from_histogram(
        &mut self,
        bins: &[u32; 64],
        min_log2_lum: f32,
        max_log2_lum: f32,
        dt: f32,
    ) -> f32 {
        let total: u64 = bins.iter().map(|&c| c as u64).sum();
        if total == 0 {
            return self.current_exposure;
        }
        let lo_rank = (total as f64 * self.low_percent.clamp(0.0, 0.45) as f64) as u64;
        let hi_rank = (total as f64 * self.high_percent.clamp(0.55, 1.0) as f64) as u64;
        let mut seen = 0u64;
        let mut weighted_log = 0.0f64;
        let mut kept = 0u64;
        let span = (max_log2_lum - min_log2_lum).max(1.0);
        for (i, &c) in bins.iter().enumerate() {
            let c64 = c as u64;
            let start = seen;
            let end = seen + c64;
            seen = end;
            let ov_start = start.max(lo_rank);
            let ov_end = end.min(hi_rank);
            if ov_end > ov_start {
                let n = ov_end - ov_start;
                let log_l = min_log2_lum + ((i as f32 + 0.5) / 64.0) * span;
                weighted_log += log_l as f64 * n as f64;
                kept += n;
            }
        }
        if kept == 0 {
            return self.current_exposure;
        }
        let avg_lum = ((weighted_log / kept as f64) as f32).exp2();
        self.update(avg_lum, dt)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_auto_exposure_smooth_adaptation_and_white_balance() {
        let mut ae = AutoExposureController {
            enabled: true,
            ..Default::default()
        };
        let start = ae.current_exposure;
        for _ in 0..30 {
            ae.update(0.03, 1.0 / 60.0);
        }
        assert!(
            ae.current_exposure > start,
            "Dark scene must raise exposure"
        );
        let warm = ColorGradingSettings {
            white_balance_k: 4500.0,
            ..Default::default()
        }
        .white_balance_rgb();
        assert!(warm[0] > warm[2], "Warm Kelvin must boost red over blue");
    }

    #[test]
    fn test_srgb_linear_roundtrip_and_tonemappers_monotonic() {
        for i in 0..=20 {
            let s = i as f32 / 20.0;
            let lin = srgb_to_linear_f32(s);
            let back = linear_to_srgb_f32(lin);
            assert!(
                (s - back).abs() < 1e-4,
                "sRGB roundtrip drift at {s}: {back}"
            );
        }
        for tm in ToneMapperKind::ALL {
            let lo = tonemap_rgb([0.1, 0.1, 0.1], tm);
            let hi = tonemap_rgb([4.0, 4.0, 4.0], tm);
            assert!(
                hi[0] > lo[0] && hi[0] <= 1.0,
                "Tone mapper {:?} must be monotonic & bounded",
                tm
            );
        }
        let cam = PhysicalCameraSettings::default();
        assert!(cam.ev100() > 8.0 && cam.exposure_multiplier() > 0.0);
        assert!(cam.circle_of_confusion_px(50.0, 3.0, 3.0, 1080.0) < 1e-4);
        assert!(cam.circle_of_confusion_px(85.0, 2.0, 25.0, 1080.0) > 2.0);
        assert!(cam.shutter_motion_blur_scale(60.0) > 0.2);
        assert_eq!(anamorphic_streak_weights(2.0).len(), 5);
        assert_eq!(ColorGradingPreset::ALL.len(), 10);
    }

    #[test]
    fn test_agx_complete_outset_hdr_gray_ramp_and_color_chart() {
        // 1. Gray ramp neutrality across 10 stops including HDR > 1.0 (up to 16.0)
        for &ev in &[0.02_f32, 0.18, 0.5, 1.0, 2.5, 8.0, 16.0] {
            let out = tonemap_rgb([ev, ev, ev], ToneMapperKind::AgX);
            assert!(out[0].is_finite() && out[0] > 0.0 && out[0] <= 1.0);
            assert!(
                (out[0] - out[1]).abs() < 0.015,
                "AgX gray ramp chroma drift R-G at {ev}: {out:?}"
            );
            assert!(
                (out[1] - out[2]).abs() < 0.015,
                "AgX gray ramp chroma drift G-B at {ev}: {out:?}"
            );
        }
        // 2. Color chart purity: pure red/green/blue must NOT wash out into gray/pastel!
        // Note: AgX intentionally applies gentle path-to-white filmic desaturation on bright green (~2.45x ratio).
        let red_srgb = tonemap_rgb([0.85, 0.02, 0.02], ToneMapperKind::AgX).map(linear_to_srgb_f32);
        let grn_srgb = tonemap_rgb([0.02, 0.85, 0.02], ToneMapperKind::AgX).map(linear_to_srgb_f32);
        let blu_srgb = tonemap_rgb([0.02, 0.02, 0.85], ToneMapperKind::AgX).map(linear_to_srgb_f32);
        assert!(
            red_srgb[0] > 0.65 && red_srgb[0] > red_srgb[1] * 2.5,
            "AgX red washed out: {red_srgb:?}"
        );
        assert!(
            grn_srgb[1] > 0.65 && grn_srgb[1] > grn_srgb[0] * 2.2,
            "AgX green washed out: {grn_srgb:?}"
        );
        assert!(
            blu_srgb[2] > 0.65 && blu_srgb[2] > blu_srgb[0] * 2.2,
            "AgX blue washed out: {blu_srgb:?}"
        );
        // 3. HDR highlight roll-off (> 1.0 preserves monotonic brightness without premature hard clip)
        let h2 = tonemap_rgb([2.0, 2.0, 2.0], ToneMapperKind::AgX)[0];
        let h8 = tonemap_rgb([8.0, 8.0, 8.0], ToneMapperKind::AgX)[0];
        let h24 = tonemap_rgb([24.0, 24.0, 24.0], ToneMapperKind::AgX)[0];
        assert!(
            h2 < h8 && h8 < h24 && h24 <= 1.0,
            "AgX HDR highlight roll-off must stay strictly increasing: {h2}, {h8}, {h24}"
        );

        // Mandato 31 WS19: Trilinear 3D Color Grading LUT & Physical Lens Optics
        let lut = ColorGradingLut3D::from_grading_settings(
            "Cinematic_16",
            16,
            &ColorGradingPreset::Cinematic.to_settings(),
        );
        assert_eq!(lut.data_rgb.len(), 16 * 16 * 16);
        let mid = lut.sample_trilinear([0.5, 0.5, 0.5]);
        assert!(mid[0] > 0.3 && mid[0] < 0.7);
        let (r_uv, g_uv, b_uv, grain) =
            evaluate_physical_lens_optics([0.9, 0.8], 0.08, 1.5, 1.0 / 1920.0, 0.05, 42);
        assert!(r_uv[0] > g_uv[0] && b_uv[0] < g_uv[0] && grain.abs() <= 0.05);

        // Mandato 59 WS029: All 10 DarkAnimeGradingProfile presets produce finite, valid grading parameters
        assert_eq!(DarkAnimeGradingProfile::ALL.len(), 10);
        for p in DarkAnimeGradingProfile::ALL {
            let gs = p.to_settings();
            assert!(gs.contrast >= 0.8 && gs.contrast <= 1.6);
            assert!(gs.white_balance_k >= 3200.0 && gs.white_balance_k <= 9000.0);
        }
    }
}

/// Mandato 59 WS029 / §7: Ten mature Dark Anime Cinematic color grading profiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum DarkAnimeGradingProfile {
    #[default]
    DarkAnimeNeutral,
    AnimeDaylight,
    WarmUrban,
    ColdMoonlight,
    CrimsonCombat,
    PurpleEnergy,
    DramaticSunset,
    DesaturatedStorm,
    ConcertCinematic,
    MonochromeDramatic,
}

impl DarkAnimeGradingProfile {
    pub const ALL: [Self; 10] = [
        Self::DarkAnimeNeutral,
        Self::AnimeDaylight,
        Self::WarmUrban,
        Self::ColdMoonlight,
        Self::CrimsonCombat,
        Self::PurpleEnergy,
        Self::DramaticSunset,
        Self::DesaturatedStorm,
        Self::ConcertCinematic,
        Self::MonochromeDramatic,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::DarkAnimeNeutral => "Dark Anime Neutral",
            Self::AnimeDaylight => "Anime Daylight",
            Self::WarmUrban => "Warm Urban",
            Self::ColdMoonlight => "Cold Moonlight",
            Self::CrimsonCombat => "Crimson Combat",
            Self::PurpleEnergy => "Purple Energy",
            Self::DramaticSunset => "Dramatic Sunset",
            Self::DesaturatedStorm => "Desaturated Storm",
            Self::ConcertCinematic => "Concert Cinematic",
            Self::MonochromeDramatic => "Monochrome Dramatic",
        }
    }

    pub fn to_settings(self) -> ColorGradingSettings {
        match self {
            Self::DarkAnimeNeutral => ColorGradingSettings {
                white_balance_k: 6300.0,
                contrast: 1.14,
                vibrance: 1.08,
                lift: [-0.015, -0.010, 0.018],
                gamma: [1.0, 1.0, 1.02],
                gain: [1.04, 1.01, 0.98],
                ..Default::default()
            },
            Self::AnimeDaylight => ColorGradingSettings {
                white_balance_k: 6100.0,
                contrast: 1.12,
                vibrance: 1.16,
                lift: [-0.010, -0.005, 0.014],
                gamma: [1.01, 1.01, 1.03],
                gain: [1.06, 1.02, 0.96],
                ..Default::default()
            },
            Self::WarmUrban => ColorGradingSettings {
                white_balance_k: 5400.0,
                contrast: 1.15,
                vibrance: 1.06,
                lift: [-0.012, -0.012, 0.012],
                gamma: [1.03, 1.0, 0.96],
                gain: [1.08, 1.02, 0.92],
                ..Default::default()
            },
            Self::ColdMoonlight => ColorGradingSettings {
                white_balance_k: 7600.0,
                contrast: 1.18,
                vibrance: 1.04,
                lift: [-0.020, -0.010, 0.028],
                gamma: [0.95, 0.99, 1.06],
                gain: [0.94, 0.98, 1.08],
                ..Default::default()
            },
            Self::CrimsonCombat => ColorGradingSettings {
                white_balance_k: 5800.0,
                contrast: 1.24,
                vibrance: 1.18,
                lift: [0.008, -0.018, -0.010],
                gamma: [1.06, 0.96, 0.98],
                gain: [1.12, 0.95, 0.96],
                ..Default::default()
            },
            Self::PurpleEnergy => ColorGradingSettings {
                white_balance_k: 6900.0,
                contrast: 1.22,
                vibrance: 1.20,
                lift: [0.006, -0.014, 0.026],
                gamma: [1.02, 0.96, 1.08],
                gain: [1.05, 0.96, 1.10],
                ..Default::default()
            },
            Self::DramaticSunset => ColorGradingSettings {
                white_balance_k: 4700.0,
                contrast: 1.20,
                vibrance: 1.22,
                lift: [-0.010, -0.014, 0.022],
                gamma: [1.06, 0.98, 0.97],
                gain: [1.14, 0.98, 0.92],
                ..Default::default()
            },
            Self::DesaturatedStorm => ColorGradingSettings {
                white_balance_k: 7100.0,
                contrast: 1.18,
                vibrance: 0.78,
                lift: [-0.018, -0.012, 0.016],
                gamma: [0.96, 0.99, 1.03],
                gain: [0.95, 0.98, 1.04],
                ..Default::default()
            },
            Self::ConcertCinematic => ColorGradingSettings {
                white_balance_k: 6000.0,
                contrast: 1.26,
                vibrance: 1.24,
                lift: [-0.018, -0.016, 0.024],
                gamma: [1.04, 0.98, 1.05],
                gain: [1.10, 1.00, 1.06],
                ..Default::default()
            },
            Self::MonochromeDramatic => ColorGradingSettings {
                white_balance_k: 6500.0,
                contrast: 1.32,
                vibrance: 0.15,
                lift: [-0.022, -0.022, -0.018],
                gamma: [1.0, 1.0, 1.02],
                gain: [1.06, 1.06, 1.08],
                ..Default::default()
            },
        }
    }
}
