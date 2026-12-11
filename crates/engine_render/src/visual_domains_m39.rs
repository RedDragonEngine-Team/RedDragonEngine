//! MANDATO 39 — Checkpoint 39-B: Character, Automotive, Nature & Atmosphere Rendering
//! (WS05, WS06, WS07, WS08).
//!
//! Strictly graphical shading/lookdev profiles — zero gameplay/input/UI/physics logic.

use serde::{Deserialize, Serialize};

// ─── 1. WS05: DragonCharacter Rendering (Skin, Eyes, Hair, Cloth) ────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EyeShadingParams {
    pub cornea_ior: f32,
    pub iris_depth_mm: f32,
    pub sclera_roughness: f32,
    pub cornea_roughness: f32,
    pub limbus_darkening: f32,
    pub eyelid_ao_strength: f32,
}

impl Default for EyeShadingParams {
    fn default() -> Self {
        Self {
            cornea_ior: 1.376,
            iris_depth_mm: 2.8,
            sclera_roughness: 0.14,
            cornea_roughness: 0.045,
            limbus_darkening: 0.35,
            eyelid_ao_strength: 0.65,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HairCardShadingParams {
    pub primary_shift: f32,
    pub secondary_shift: f32,
    pub longitudinal_roughness: f32,
    pub azimuthal_roughness: f32,
    pub alpha_hash_cutoff: f32,
    pub shadow_density: f32,
    pub temporal_dither_aa: bool,
}

impl Default for HairCardShadingParams {
    fn default() -> Self {
        Self {
            primary_shift: -0.06,
            secondary_shift: 0.12,
            longitudinal_roughness: 0.28,
            azimuthal_roughness: 0.42,
            alpha_hash_cutoff: 0.38,
            shadow_density: 0.78,
            temporal_dither_aa: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharacterLookDevRig {
    pub skin_sss_radius_mm: [f32; 3],
    pub pore_micro_normal_strength: f32,
    pub ear_translucency: f32,
    pub eye: EyeShadingParams,
    pub hair: HairCardShadingParams,
    pub cloth_sheen_weight: f32,
    pub cloth_sheen_roughness: f32,
}

impl Default for CharacterLookDevRig {
    fn default() -> Self {
        Self {
            // Red scatters farthest in human dermis (RGB mm)
            skin_sss_radius_mm: [3.67, 1.37, 0.68],
            pore_micro_normal_strength: 0.35,
            ear_translucency: 0.72,
            eye: EyeShadingParams::default(),
            hair: HairCardShadingParams::default(),
            cloth_sheen_weight: 0.65,
            cloth_sheen_roughness: 0.45,
        }
    }
}

// ─── 2. WS06: Automotive & Advanced Hard-Surface Rendering ───────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AutomotivePresetKind {
    MetallicFlakeClearCoat,
    PearlescentIridescent,
    BrushedAluminum,
    PolishedChrome,
    TintedAutomotiveGlass,
    TireRubber,
    PerforatedLeather,
    AlcantaraSuede,
    CarbonFiberWeave,
    LedHeadlightEmissive,
}

impl AutomotivePresetKind {
    pub const ALL: [Self; 10] = [
        Self::MetallicFlakeClearCoat,
        Self::PearlescentIridescent,
        Self::BrushedAluminum,
        Self::PolishedChrome,
        Self::TintedAutomotiveGlass,
        Self::TireRubber,
        Self::PerforatedLeather,
        Self::AlcantaraSuede,
        Self::CarbonFiberWeave,
        Self::LedHeadlightEmissive,
    ];
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutomotiveSurfaceSpec {
    pub kind: AutomotivePresetKind,
    pub base_color: [f32; 3],
    pub metallic: f32,
    pub roughness: f32,
    pub clear_coat: f32,
    pub clear_coat_roughness: f32,
    pub flake_density: f32,
    pub thin_film_nm: f32,
    pub anisotropy: f32,
    pub emissive_nits: f32,
}

impl AutomotiveSurfaceSpec {
    pub fn preset(kind: AutomotivePresetKind) -> Self {
        match kind {
            AutomotivePresetKind::MetallicFlakeClearCoat => Self {
                kind, base_color: [0.45, 0.03, 0.04], metallic: 0.78, roughness: 0.22,
                clear_coat: 1.0, clear_coat_roughness: 0.045, flake_density: 0.65, thin_film_nm: 0.0, anisotropy: 0.0, emissive_nits: 0.0,
            },
            AutomotivePresetKind::PearlescentIridescent => Self {
                kind, base_color: [0.68, 0.72, 0.78], metallic: 0.55, roughness: 0.20,
                clear_coat: 1.0, clear_coat_roughness: 0.05, flake_density: 0.50, thin_film_nm: 460.0, anisotropy: 0.0, emissive_nits: 0.0,
            },
            AutomotivePresetKind::BrushedAluminum => Self {
                kind, base_color: [0.80, 0.82, 0.85], metallic: 1.0, roughness: 0.26,
                clear_coat: 0.0, clear_coat_roughness: 0.1, flake_density: 0.0, thin_film_nm: 0.0, anisotropy: 0.72, emissive_nits: 0.0,
            },
            AutomotivePresetKind::PolishedChrome => Self {
                kind, base_color: [0.92, 0.93, 0.95], metallic: 1.0, roughness: 0.05,
                clear_coat: 0.0, clear_coat_roughness: 0.05, flake_density: 0.0, thin_film_nm: 0.0, anisotropy: 0.0, emissive_nits: 0.0,
            },
            AutomotivePresetKind::TintedAutomotiveGlass => Self {
                kind, base_color: [0.06, 0.08, 0.09], metallic: 0.0, roughness: 0.045,
                clear_coat: 0.2, clear_coat_roughness: 0.045, flake_density: 0.0, thin_film_nm: 0.0, anisotropy: 0.0, emissive_nits: 0.0,
            },
            AutomotivePresetKind::TireRubber => Self {
                kind, base_color: [0.03, 0.03, 0.032], metallic: 0.0, roughness: 0.76,
                clear_coat: 0.0, clear_coat_roughness: 0.5, flake_density: 0.0, thin_film_nm: 0.0, anisotropy: 0.0, emissive_nits: 0.0,
            },
            AutomotivePresetKind::PerforatedLeather => Self {
                kind, base_color: [0.09, 0.06, 0.05], metallic: 0.0, roughness: 0.52,
                clear_coat: 0.10, clear_coat_roughness: 0.35, flake_density: 0.0, thin_film_nm: 0.0, anisotropy: 0.0, emissive_nits: 0.0,
            },
            AutomotivePresetKind::AlcantaraSuede => Self {
                kind, base_color: [0.06, 0.06, 0.07], metallic: 0.0, roughness: 0.88,
                clear_coat: 0.0, clear_coat_roughness: 0.5, flake_density: 0.0, thin_film_nm: 0.0, anisotropy: 0.1, emissive_nits: 0.0,
            },
            AutomotivePresetKind::CarbonFiberWeave => Self {
                kind, base_color: [0.05, 0.05, 0.055], metallic: 0.25, roughness: 0.30,
                clear_coat: 0.95, clear_coat_roughness: 0.06, flake_density: 0.0, thin_film_nm: 0.0, anisotropy: 0.65, emissive_nits: 0.0,
            },
            AutomotivePresetKind::LedHeadlightEmissive => Self {
                kind, base_color: [0.95, 0.97, 1.0], metallic: 0.0, roughness: 0.08,
                clear_coat: 0.5, clear_coat_roughness: 0.05, flake_density: 0.0, thin_film_nm: 0.0, anisotropy: 0.0, emissive_nits: 18_000.0,
            },
        }
    }
}

// ─── 3. WS07: DragonNature (Foliage, Terrain Blending, Water Presets) ────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DragonNatureProfile {
    pub foliage_two_sided_transmission: f32,
    pub foliage_alpha_cutoff: f32,
    pub foliage_lod_dither: bool,
    pub foliage_impostor_distance_m: f32,
    pub wind_motion_vectors_enabled: bool,
    pub terrain_height_blend_contrast: f32,
    pub terrain_triplanar_slope_deg: f32,
    pub water_depth_absorption_rgb: [f32; 3],
    pub water_shore_foam_depth_m: f32,
    pub water_choppy_roughness: f32,
}

impl Default for DragonNatureProfile {
    fn default() -> Self {
        Self {
            foliage_two_sided_transmission: 0.42,
            foliage_alpha_cutoff: 0.45,
            foliage_lod_dither: true,
            foliage_impostor_distance_m: 140.0,
            wind_motion_vectors_enabled: true,
            terrain_height_blend_contrast: 0.18,
            terrain_triplanar_slope_deg: 38.0,
            water_depth_absorption_rgb: [0.42, 0.14, 0.07],
            water_shore_foam_depth_m: 0.45,
            water_choppy_roughness: 0.12,
        }
    }
}

/// Computes height-based 2-layer terrain blend weights (e.g. grass vs rock) avoiding soft muddy transitions.
pub fn height_blend_2layer(h_a: f32, w_a: f32, h_b: f32, w_b: f32, contrast: f32) -> [f32; 2] {
    let c = contrast.clamp(0.02, 0.5);
    let ma = h_a + w_a;
    let mb = h_b + w_b;
    let max_h = ma.max(mb) - c;
    let ba = (ma - max_h).max(0.0);
    let bb = (mb - max_h).max(0.0);
    let s = (ba + bb).max(1e-5);
    [ba / s, bb / s]
}

// ─── 4. WS08: Coherent Atmospheric & Weather Wetness Model ───────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AtmosphereTimePreset {
    ClearDaylight,
    GoldenSunset,
    BlueHourDawn,
    OvercastRain,
    ClearNight,
}

impl AtmosphereTimePreset {
    pub const ALL: [Self; 5] = [
        Self::ClearDaylight,
        Self::GoldenSunset,
        Self::BlueHourDawn,
        Self::OvercastRain,
        Self::ClearNight,
    ];
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AtmosphericCoherenceState {
    pub preset: AtmosphereTimePreset,
    pub sun_elevation_deg: f32,
    pub sun_color_linear: [f32; 3],
    pub sun_intensity_lux: f32,
    pub sky_zenith_linear: [f32; 3],
    pub mie_anisotropy_g: f32,
    pub fog_density: f32,
    pub fog_height_falloff: f32,
    pub exposure_ev100: f32,
    pub weather_wetness: f32,
}

impl AtmosphericCoherenceState {
    pub fn for_preset(preset: AtmosphereTimePreset) -> Self {
        match preset {
            AtmosphereTimePreset::ClearDaylight => Self {
                preset, sun_elevation_deg: 52.0, sun_color_linear: [1.0, 0.96, 0.90],
                sun_intensity_lux: 95_000.0, sky_zenith_linear: [0.14, 0.34, 0.78],
                mie_anisotropy_g: 0.76, fog_density: 0.0012, fog_height_falloff: 0.025,
                exposure_ev100: 14.5, weather_wetness: 0.0,
            },
            AtmosphereTimePreset::GoldenSunset => Self {
                preset, sun_elevation_deg: 7.0, sun_color_linear: [1.0, 0.48, 0.18],
                sun_intensity_lux: 22_000.0, sky_zenith_linear: [0.10, 0.14, 0.36],
                mie_anisotropy_g: 0.84, fog_density: 0.0028, fog_height_falloff: 0.032,
                exposure_ev100: 11.8, weather_wetness: 0.0,
            },
            AtmosphereTimePreset::BlueHourDawn => Self {
                preset, sun_elevation_deg: 3.0, sun_color_linear: [0.95, 0.62, 0.42],
                sun_intensity_lux: 8_500.0, sky_zenith_linear: [0.06, 0.12, 0.30],
                mie_anisotropy_g: 0.78, fog_density: 0.0035, fog_height_falloff: 0.04,
                exposure_ev100: 10.2, weather_wetness: 0.15,
            },
            AtmosphereTimePreset::OvercastRain => Self {
                preset, sun_elevation_deg: 35.0, sun_color_linear: [0.76, 0.80, 0.86],
                sun_intensity_lux: 14_000.0, sky_zenith_linear: [0.24, 0.27, 0.32],
                mie_anisotropy_g: 0.62, fog_density: 0.0055, fog_height_falloff: 0.02,
                exposure_ev100: 11.4, weather_wetness: 0.92,
            },
            AtmosphereTimePreset::ClearNight => Self {
                preset, sun_elevation_deg: -18.0, sun_color_linear: [0.32, 0.44, 0.72],
                sun_intensity_lux: 0.35, sky_zenith_linear: [0.004, 0.007, 0.018],
                mie_anisotropy_g: 0.65, fog_density: 0.0022, fog_height_falloff: 0.03,
                exposure_ev100: 2.5, weather_wetness: 0.35,
            },
        }
    }

    /// Modulates dry surface roughness & albedo darkening coherently with active weather wetness.
    pub fn apply_wetness(&self, dry_roughness: f32, dry_albedo: [f32; 3]) -> (f32, [f32; 3]) {
        let w = self.weather_wetness.clamp(0.0, 1.0);
        let wet_rough = dry_roughness * (1.0 - 0.78 * w) + 0.07 * w;
        let darken = 1.0 - 0.42 * w;
        (
            wet_rough.clamp(0.045, 1.0),
            [
                dry_albedo[0] * darken,
                dry_albedo[1] * darken,
                dry_albedo[2] * darken,
            ],
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn character_automotive_nature_and_atmosphere_presets_are_physically_coherent() {
        let rig = CharacterLookDevRig::default();
        assert!(rig.skin_sss_radius_mm[0] > rig.skin_sss_radius_mm[1]);
        assert!(rig.eye.cornea_ior > 1.35 && rig.eye.cornea_roughness >= 0.045);

        assert_eq!(AutomotivePresetKind::ALL.len(), 10);
        for k in AutomotivePresetKind::ALL {
            let s = AutomotiveSurfaceSpec::preset(k);
            assert!(s.roughness >= 0.045 && s.roughness <= 1.0);
        }

        let [wa, wb] = height_blend_2layer(0.9, 0.5, 0.2, 0.5, 0.15);
        assert!((wa + wb - 1.0).abs() < 1e-5 && wa > 0.9);

        let rain = AtmosphericCoherenceState::for_preset(AtmosphereTimePreset::OvercastRain);
        let (wet_r, wet_a) = rain.apply_wetness(0.85, [0.4, 0.4, 0.4]);
        assert!(wet_r < 0.35 && wet_a[0] < 0.3);
    }
}
