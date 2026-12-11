//! MANDATO 39 — Checkpoint 39-A: Material & Image Fidelity (WS01, WS02, WS03, WS04).
//!
//! Consolidates physically based material calibration (17 reference material classes),
//! microgeometry/POM/triplanar/anti-tiling profiles, temporal reconstruction & honest
//! upscaler capability auditing, and roughness-aware RTX/SVGF denoising profiles.

use serde::{Deserialize, Serialize};

// ─── 1. WS01: 17 Physically Calibrated Reference Material Classes ────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum M39MaterialClass {
    Wood,
    Marble,
    Concrete,
    Asphalt,
    Brick,
    Plaster,
    Metals,
    HumanSkin,
    Fabric,
    Glass,
    Plastic,
    Ceramic,
    Rubber,
    AutomotivePaint,
    Foliage,
    Terrain,
    WetSurfaces,
}

impl M39MaterialClass {
    pub const ALL: [Self; 17] = [
        Self::Wood,
        Self::Marble,
        Self::Concrete,
        Self::Asphalt,
        Self::Brick,
        Self::Plaster,
        Self::Metals,
        Self::HumanSkin,
        Self::Fabric,
        Self::Glass,
        Self::Plastic,
        Self::Ceramic,
        Self::Rubber,
        Self::AutomotivePaint,
        Self::Foliage,
        Self::Terrain,
        Self::WetSurfaces,
    ];
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct M39MaterialCalibration {
    pub class: M39MaterialClass,
    pub display_name: String,
    pub base_color_linear: [f32; 3],
    pub metallic: f32,
    pub roughness: f32,
    pub ior: f32,
    pub clear_coat: f32,
    pub clear_coat_roughness: f32,
    pub sheen: f32,
    pub sheen_roughness: f32,
    pub anisotropy: f32,
    pub sss_thickness: f32,
    pub transmission: f32,
    pub specular_ao_strength: f32,
}

impl M39MaterialCalibration {
    pub fn reference(class: M39MaterialClass) -> Self {
        match class {
            M39MaterialClass::Wood => Self {
                class,
                display_name: "Oak Timber (Satin)".into(),
                base_color_linear: [0.24, 0.14, 0.07],
                metallic: 0.0,
                roughness: 0.58,
                ior: 1.50,
                clear_coat: 0.18,
                clear_coat_roughness: 0.25,
                sheen: 0.0,
                sheen_roughness: 0.5,
                anisotropy: 0.25,
                sss_thickness: 0.0,
                transmission: 0.0,
                specular_ao_strength: 0.9,
            },
            M39MaterialClass::Marble => Self {
                class,
                display_name: "Carrara Marble".into(),
                base_color_linear: [0.72, 0.71, 0.68],
                metallic: 0.0,
                roughness: 0.18,
                ior: 1.49,
                clear_coat: 0.35,
                clear_coat_roughness: 0.10,
                sheen: 0.0,
                sheen_roughness: 0.5,
                anisotropy: 0.0,
                sss_thickness: 0.15,
                transmission: 0.0,
                specular_ao_strength: 0.85,
            },
            M39MaterialClass::Concrete => Self {
                class,
                display_name: "Architectural Concrete".into(),
                base_color_linear: [0.32, 0.33, 0.34],
                metallic: 0.0,
                roughness: 0.86,
                ior: 1.50,
                clear_coat: 0.0,
                clear_coat_roughness: 0.5,
                sheen: 0.0,
                sheen_roughness: 0.5,
                anisotropy: 0.0,
                sss_thickness: 0.0,
                transmission: 0.0,
                specular_ao_strength: 1.0,
            },
            M39MaterialClass::Asphalt => Self {
                class,
                display_name: "Weathered Urban Asphalt".into(),
                base_color_linear: [0.06, 0.06, 0.065],
                metallic: 0.0,
                roughness: 0.82,
                ior: 1.50,
                clear_coat: 0.0,
                clear_coat_roughness: 0.5,
                sheen: 0.0,
                sheen_roughness: 0.5,
                anisotropy: 0.0,
                sss_thickness: 0.0,
                transmission: 0.0,
                specular_ao_strength: 1.0,
            },
            M39MaterialClass::Brick => Self {
                class,
                display_name: "Kiln Clay Brick".into(),
                base_color_linear: [0.30, 0.11, 0.08],
                metallic: 0.0,
                roughness: 0.84,
                ior: 1.50,
                clear_coat: 0.0,
                clear_coat_roughness: 0.5,
                sheen: 0.0,
                sheen_roughness: 0.5,
                anisotropy: 0.0,
                sss_thickness: 0.0,
                transmission: 0.0,
                specular_ao_strength: 1.0,
            },
            M39MaterialClass::Plaster => Self {
                class,
                display_name: "Matte Lime Plaster".into(),
                base_color_linear: [0.64, 0.59, 0.51],
                metallic: 0.0,
                roughness: 0.90,
                ior: 1.48,
                clear_coat: 0.0,
                clear_coat_roughness: 0.5,
                sheen: 0.05,
                sheen_roughness: 0.85,
                anisotropy: 0.0,
                sss_thickness: 0.0,
                transmission: 0.0,
                specular_ao_strength: 1.0,
            },
            M39MaterialClass::Metals => Self {
                class,
                display_name: "Brushed Titanium Steel".into(),
                base_color_linear: [0.68, 0.70, 0.73],
                metallic: 1.0,
                roughness: 0.28,
                ior: 1.50,
                clear_coat: 0.0,
                clear_coat_roughness: 0.1,
                sheen: 0.0,
                sheen_roughness: 0.5,
                anisotropy: 0.55,
                sss_thickness: 0.0,
                transmission: 0.0,
                specular_ao_strength: 0.85,
            },
            M39MaterialClass::HumanSkin => Self {
                class,
                display_name: "Human Skin (Dual-Lobe SSS)".into(),
                base_color_linear: [0.46, 0.27, 0.20],
                metallic: 0.0,
                roughness: 0.44,
                ior: 1.40,
                clear_coat: 0.06,
                clear_coat_roughness: 0.28,
                sheen: 0.12,
                sheen_roughness: 0.65,
                anisotropy: 0.0,
                sss_thickness: 0.45,
                transmission: 0.0,
                specular_ao_strength: 0.95,
            },
            M39MaterialClass::Fabric => Self {
                class,
                display_name: "Woven Wool / Velvet Fabric".into(),
                base_color_linear: [0.16, 0.18, 0.26],
                metallic: 0.0,
                roughness: 0.88,
                ior: 1.45,
                clear_coat: 0.0,
                clear_coat_roughness: 0.5,
                sheen: 0.85,
                sheen_roughness: 0.42,
                anisotropy: 0.15,
                sss_thickness: 0.05,
                transmission: 0.0,
                specular_ao_strength: 1.0,
            },
            M39MaterialClass::Glass => Self {
                class,
                display_name: "Architectural Clear Glass".into(),
                base_color_linear: [0.94, 0.98, 0.97],
                metallic: 0.0,
                roughness: 0.05,
                ior: 1.52,
                clear_coat: 0.0,
                clear_coat_roughness: 0.05,
                sheen: 0.0,
                sheen_roughness: 0.5,
                anisotropy: 0.0,
                sss_thickness: 0.0,
                transmission: 0.96,
                specular_ao_strength: 0.2,
            },
            M39MaterialClass::Plastic => Self {
                class,
                display_name: "Matte ABS Polymer".into(),
                base_color_linear: [0.18, 0.20, 0.22],
                metallic: 0.0,
                roughness: 0.42,
                ior: 1.46,
                clear_coat: 0.0,
                clear_coat_roughness: 0.3,
                sheen: 0.0,
                sheen_roughness: 0.5,
                anisotropy: 0.0,
                sss_thickness: 0.0,
                transmission: 0.0,
                specular_ao_strength: 0.9,
            },
            M39MaterialClass::Ceramic => Self {
                class,
                display_name: "Glazed Porcelain Ceramic".into(),
                base_color_linear: [0.76, 0.75, 0.72],
                metallic: 0.0,
                roughness: 0.14,
                ior: 1.54,
                clear_coat: 0.65,
                clear_coat_roughness: 0.06,
                sheen: 0.0,
                sheen_roughness: 0.5,
                anisotropy: 0.0,
                sss_thickness: 0.08,
                transmission: 0.0,
                specular_ao_strength: 0.85,
            },
            M39MaterialClass::Rubber => Self {
                class,
                display_name: "Vulcanized Tire Rubber".into(),
                base_color_linear: [0.035, 0.035, 0.038],
                metallic: 0.0,
                roughness: 0.74,
                ior: 1.52,
                clear_coat: 0.0,
                clear_coat_roughness: 0.5,
                sheen: 0.04,
                sheen_roughness: 0.8,
                anisotropy: 0.0,
                sss_thickness: 0.0,
                transmission: 0.0,
                specular_ao_strength: 1.0,
            },
            M39MaterialClass::AutomotivePaint => Self {
                class,
                display_name: "Metallic Flake Clear-Coat Car Paint".into(),
                base_color_linear: [0.42, 0.04, 0.05],
                metallic: 0.72,
                roughness: 0.24,
                ior: 1.52,
                clear_coat: 1.0,
                clear_coat_roughness: 0.05,
                sheen: 0.0,
                sheen_roughness: 0.5,
                anisotropy: 0.0,
                sss_thickness: 0.0,
                transmission: 0.0,
                specular_ao_strength: 0.85,
            },
            M39MaterialClass::Foliage => Self {
                class,
                display_name: "Two-Sided Translucent Foliage".into(),
                base_color_linear: [0.11, 0.26, 0.06],
                metallic: 0.0,
                roughness: 0.52,
                ior: 1.42,
                clear_coat: 0.08,
                clear_coat_roughness: 0.35,
                sheen: 0.15,
                sheen_roughness: 0.6,
                anisotropy: 0.0,
                sss_thickness: 0.22,
                transmission: 0.35,
                specular_ao_strength: 0.9,
            },
            M39MaterialClass::Terrain => Self {
                class,
                display_name: "Layered Loam / Rock Terrain".into(),
                base_color_linear: [0.17, 0.13, 0.09],
                metallic: 0.0,
                roughness: 0.92,
                ior: 1.48,
                clear_coat: 0.0,
                clear_coat_roughness: 0.5,
                sheen: 0.0,
                sheen_roughness: 0.5,
                anisotropy: 0.0,
                sss_thickness: 0.0,
                transmission: 0.0,
                specular_ao_strength: 1.0,
            },
            M39MaterialClass::WetSurfaces => Self {
                class,
                display_name: "Rain-Slicked Wet Asphalt".into(),
                base_color_linear: [0.025, 0.025, 0.028],
                metallic: 0.0,
                roughness: 0.09,
                ior: 1.333,
                clear_coat: 0.90,
                clear_coat_roughness: 0.05,
                sheen: 0.0,
                sheen_roughness: 0.5,
                anisotropy: 0.0,
                sss_thickness: 0.0,
                transmission: 0.0,
                specular_ao_strength: 0.7,
            },
        }
    }

    /// Validates physical PBR energy conservation & albedo sanity (rejects impossible values that cause plastic look).
    pub fn validate_physical_plausibility(&self) -> Result<(), String> {
        let luma = 0.2126 * self.base_color_linear[0]
            + 0.7152 * self.base_color_linear[1]
            + 0.0722 * self.base_color_linear[2];
        if self.metallic < 0.5 && self.transmission < 0.5 && (luma < 0.015 || luma > 0.85) {
            return Err(format!(
                "Dielectric '{}' linear albedo luma {:.3} out of physical range [0.015..0.85]",
                self.display_name, luma
            ));
        }
        if !(0.045..=1.0).contains(&self.roughness) {
            return Err(format!(
                "Material '{}' roughness {:.3} violates GGX stability floor [0.045..1.0]",
                self.display_name, self.roughness
            ));
        }
        if !(1.0..=2.6).contains(&self.ior) {
            return Err(format!("Material '{}' IOR {:.3} out of physical range", self.display_name, self.ior));
        }
        Ok(())
    }
}

// ─── 2. WS02: Microgeometry, POM, Triplanar & Anti-Tiling Profile ────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MicrogeometryProfile {
    pub pom_enabled: bool,
    pub pom_min_steps: u32,
    pub pom_max_steps: u32,
    pub pom_height_scale: f32,
    pub pom_self_shadow: bool,
    pub detail_normal_fade_start_m: f32,
    pub detail_normal_fade_end_m: f32,
    pub triplanar_sharpness: f32,
    pub stochastic_anti_tiling: bool,
    pub macro_variation_strength: f32,
    pub lod_dither_transition: bool,
}

impl Default for MicrogeometryProfile {
    fn default() -> Self {
        Self {
            pom_enabled: true,
            pom_min_steps: 8,
            pom_max_steps: 24,
            pom_height_scale: 0.035,
            pom_self_shadow: true,
            detail_normal_fade_start_m: 12.0,
            detail_normal_fade_end_m: 45.0,
            triplanar_sharpness: 6.0,
            stochastic_anti_tiling: true,
            macro_variation_strength: 0.18,
            lod_dither_transition: true,
        }
    }
}

impl MicrogeometryProfile {
    pub fn detail_fade_weight(&self, distance_m: f32) -> f32 {
        let span = (self.detail_normal_fade_end_m - self.detail_normal_fade_start_m).max(0.1);
        1.0 - ((distance_m - self.detail_normal_fade_start_m) / span).clamp(0.0, 1.0)
    }
}

// ─── 3. WS03: Temporal Quality, Halton Jitter & Honest Upscaler Audit ────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum UpscalerBackendKind {
    Native,
    DragonTsr,
    DlssSuperResolution,
    Fsr3,
    XeSS,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpscalerAuditEntry {
    pub backend: UpscalerBackendKind,
    pub hardware_capable_rtx3060: bool,
    pub sdk_linked: bool,
    pub renderer_integrated: bool,
    pub verified_live: bool,
    pub note: String,
}

/// Honest upscaler capability matrix — never claims SDK integration merely because GPU hardware supports it.
pub fn audit_upscaler_capabilities() -> Vec<UpscalerAuditEntry> {
    vec![
        UpscalerAuditEntry {
            backend: UpscalerBackendKind::Native,
            hardware_capable_rtx3060: true,
            sdk_linked: true,
            renderer_integrated: true,
            verified_live: true,
            note: "Native resolution Vulkan raster & RTX path".into(),
        },
        UpscalerAuditEntry {
            backend: UpscalerBackendKind::DragonTsr,
            hardware_capable_rtx3060: true,
            sdk_linked: true,
            renderer_integrated: true,
            verified_live: true,
            note: "Built-in temporal accumulation + Halton jitter + reactive mask + variance clipping".into(),
        },
        UpscalerAuditEntry {
            backend: UpscalerBackendKind::DlssSuperResolution,
            hardware_capable_rtx3060: true,
            sdk_linked: false,
            renderer_integrated: false,
            verified_live: false,
            note: "RTX 3060 hardware supports DLSS, but NVIDIA Streamline/NGX SDK is NOT linked in this repo".into(),
        },
        UpscalerAuditEntry {
            backend: UpscalerBackendKind::Fsr3,
            hardware_capable_rtx3060: true,
            sdk_linked: false,
            renderer_integrated: false,
            verified_live: false,
            note: "Hardware supports FSR, but AMD FidelityFX SDK binary is NOT linked; falls back to DragonTsr".into(),
        },
        UpscalerAuditEntry {
            backend: UpscalerBackendKind::XeSS,
            hardware_capable_rtx3060: true,
            sdk_linked: false,
            renderer_integrated: false,
            verified_live: false,
            note: "Hardware supports DP4a XeSS, but Intel XeSS SDK is NOT linked; falls back to DragonTsr".into(),
        },
    ]
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TemporalQualityConfig {
    pub jitter_phase_count: u32,
    pub variance_clip_gamma: f32,
    pub reactive_glass_weight: f32,
    pub reactive_foliage_weight: f32,
    pub adaptive_cas_sharpening: f32,
    pub dynamic_res_min_scale: f32,
    pub dynamic_res_max_scale: f32,
}

impl Default for TemporalQualityConfig {
    fn default() -> Self {
        Self {
            jitter_phase_count: 16,
            variance_clip_gamma: 1.15,
            reactive_glass_weight: 0.85,
            reactive_foliage_weight: 0.45,
            adaptive_cas_sharpening: 0.22,
            dynamic_res_min_scale: 0.67,
            dynamic_res_max_scale: 1.0,
        }
    }
}

/// Generates low-discrepancy Halton(2, 3) subpixel jitter in `[-0.5, 0.5]`.
pub fn halton_jitter_2d(frame_index: u32, phase_count: u32) -> [f32; 2] {
    fn radical_inverse(mut n: u32, base: u32) -> f32 {
        let mut f = 1.0f32;
        let mut r = 0.0f32;
        while n > 0 {
            f /= base as f32;
            r += f * (n % base) as f32;
            n /= base;
        }
        r
    }
    let idx = (frame_index % phase_count.max(1)) + 1;
    [radical_inverse(idx, 2) - 0.5, radical_inverse(idx, 3) - 0.5]
}

// ─── 4. WS04: Roughness-Aware RTX/SVGF Denoising Profile ─────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RtxDenoiseProfile {
    pub atrous_iterations: u32,
    pub normal_phi: f32,
    pub depth_phi: f32,
    pub luminance_phi: f32,
    pub firefly_max_luminance: f32,
    pub roughness_kernel_scale: f32,
    pub disocclusion_depth_threshold: f32,
    pub max_history_frames: u32,
}

impl Default for RtxDenoiseProfile {
    fn default() -> Self {
        Self {
            atrous_iterations: 4,
            normal_phi: 128.0,
            depth_phi: 1.2,
            luminance_phi: 3.5,
            firefly_max_luminance: 16.0,
            roughness_kernel_scale: 1.0,
            disocclusion_depth_threshold: 0.025,
            max_history_frames: 24,
        }
    }
}

impl RtxDenoiseProfile {
    /// Computes roughness-aware spatial filter radius: mirror surfaces stay sharp, rough surfaces denoise wider.
    pub fn spatial_kernel_radius(&self, roughness: f32) -> f32 {
        let r = roughness.clamp(0.045, 1.0);
        (0.5 + 3.5 * r * r) * self.roughness_kernel_scale
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_17_reference_materials_pass_physical_energy_conservation() {
        assert_eq!(M39MaterialClass::ALL.len(), 17);
        for class in M39MaterialClass::ALL {
            let mat = M39MaterialCalibration::reference(class);
            mat.validate_physical_plausibility()
                .unwrap_or_else(|e| panic!("Material {:?} failed: {e}", class));
        }
    }

    #[test]
    fn halton_jitter_upscaler_audit_and_roughness_aware_denoise() {
        let mut xs = Vec::new();
        for f in 0..16 {
            let [jx, jy] = halton_jitter_2d(f, 16);
            assert!((-0.5..=0.5).contains(&jx) && (-0.5..=0.5).contains(&jy));
            xs.push(jx);
        }
        let mean_x: f32 = xs.iter().sum::<f32>() / xs.len() as f32;
        assert!(mean_x.abs() < 0.1, "Halton jitter should be well-centered");

        let audit = audit_upscaler_capabilities();
        let dlss = audit.iter().find(|e| e.backend == UpscalerBackendKind::DlssSuperResolution).unwrap();
        assert!(dlss.hardware_capable_rtx3060);
        assert!(!dlss.sdk_linked, "Must honestly report DLSS SDK not linked");

        let denoise = RtxDenoiseProfile::default();
        assert!(denoise.spatial_kernel_radius(0.05) < denoise.spatial_kernel_radius(0.85));
    }
}
