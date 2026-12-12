//! Mandato 22.01 / 22.01B / 22.01 Final (Fase A) — DragonLighting Ultimate:
//! Unified Photometric Units (Lux / Lumen / Candela / Nits), Exact Smoothstep Spot Solid-Angle Integral,
//! Luminance-Preserving Kelvin + Tint Chromaticity, Karis/Frostbite `1/d²` Attenuation & Legacy Migration.
//!
//! Shared identically across CPU, Vulkan Raster (`shaders.rs` + `render_frame.rs`) and Hardware RTX (`rtx_production.rs`).

use engine_core::world::{EntityId, LightComponent, LightKind, LightPhotometricUnit, World};
use glam::Vec3;
use serde::{Deserialize, Serialize};

/// Unified photometric reference: `1.0` scene irradiance unit = `100.0 Lux` (`100 cd` at `1.0 m`).
pub const SCENE_LUX_PER_UNIT: f32 = 100.0;

/// Directional sun reference scale when using fixed indoor/studio exposure (`100,000 Lux` -> `4.0`).
/// Equivalent to `SCENE_LUX_PER_UNIT * 250.0` (`+7.97 EV` outdoor-to-indoor calibration).
pub const DIRECTIONAL_LUX_SCALE: f32 = 1.0 / 25_000.0;

/// Reference calibration for Candela -> scene linear luminous intensity scale (`100 cd` = `1.0` at 1 m).
pub const CANDELA_TO_SCENE_SCALE: f32 = 1.0 / SCENE_LUX_PER_UNIT;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum PhotometricUnit {
    #[default]
    Unitless,
    Lux,
    Lumen,
    Candela,
    Nits,
}

impl From<LightPhotometricUnit> for PhotometricUnit {
    fn from(u: LightPhotometricUnit) -> Self {
        match u {
            LightPhotometricUnit::Unitless => Self::Unitless,
            LightPhotometricUnit::Lux => Self::Lux,
            LightPhotometricUnit::Lumen => Self::Lumen,
            LightPhotometricUnit::Candela => Self::Candela,
            LightPhotometricUnit::Nits => Self::Nits,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum PhysicalLightShape {
    Directional,
    #[default]
    Point,
    Spot,
    RectArea,
    DiskArea,
    SphereArea,
    TubeArea,
}

/// Result of evaluating a `LightComponent` for GPU upload (shared by Raster and RTX).
#[derive(Debug, Clone, Copy)]
pub struct EvaluatedLight {
    /// Scene intensity for injecting local indirect lighting, before direct gain.
    pub indirect_intensity: f32,
    /// Linear sRGB color (with luminance-normalized Kelvin + Tint applied if `use_temperature == true`).
    pub linear_color: [f32; 3],
    /// sRGB-encoded color (for legacy consumers expecting sRGB input before shader decode).
    pub srgb_color: [f32; 3],
    /// Calibrated GPU intensity (raw legacy intensity if `!physical_mode`, or photometric scene intensity if `physical_mode`).
    pub intensity: f32,
    /// Luminous intensity in physical Candela (`cd`) for local/area lights, or Lux for Directional.
    pub physical_candela_or_lux: f32,
    /// Whether shaders must evaluate Karis/Frostbite `smooth_inverse_square_attenuation` (`true`) or legacy (`false`).
    pub physical_mode: bool,
    /// Clamped physical source radius in meters (`>= 0.03` m).
    pub source_radius: f32,
    /// Direct, indirect, specular and volumetric scaling factors.
    pub direct_scale: f32,
    pub indirect_scale: f32,
    pub specular_scale: f32,
    pub volumetric_scale: f32,
}

#[inline]
pub fn srgb_to_linear_f32(c: f32) -> f32 {
    let x = c.clamp(0.0, 1.0);
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}

#[inline]
pub fn linear_to_srgb_f32(c: f32) -> f32 {
    let x = c.clamp(0.0, 1.0);
    if x <= 0.0031308 {
        x * 12.92
    } else {
        1.055 * x.powf(1.0 / 2.4) - 0.055
    }
}

/// Rec.709 / sRGB linear luminance `Y = 0.2126 R + 0.7152 G + 0.0722 B`.
#[inline]
pub fn linear_luminance(rgb: [f32; 3]) -> f32 {
    0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]
}

/// Converts correlated color temperature in Kelvin `[1500K .. 15000K]` into linear sRGB multiplier
/// using Tanner Helland's Planckian locus approximation + IEC sRGB-to-linear decoding.
pub fn kelvin_to_linear_rgb(kelvin: f32) -> [f32; 3] {
    let temp = kelvin.clamp(1500.0, 15000.0) / 100.0;
    let r = if temp <= 66.0 {
        1.0
    } else {
        (329.698727446 * (temp - 60.0).powf(-0.1332047592) / 255.0).clamp(0.0, 1.0)
    };
    let g = if temp <= 66.0 {
        ((99.4708025861 * temp.ln() - 161.1195681661) / 255.0).clamp(0.0, 1.0)
    } else {
        (288.1221695283 * (temp - 60.0).powf(-0.0755148492) / 255.0).clamp(0.0, 1.0)
    };
    let b = if temp >= 66.0 {
        1.0
    } else if temp <= 19.0 {
        0.0
    } else {
        ((138.5177312231 * (temp - 10.0).ln() - 305.0447927307) / 255.0).clamp(0.0, 1.0)
    };
    [
        srgb_to_linear_f32(r),
        srgb_to_linear_f32(g),
        srgb_to_linear_f32(b),
    ]
}

/// Mandato 22.01 Final §5: Kelvin + green-magenta Tint (`[-1..+1]`) with optional Rec.709 luminance normalization
/// so changing color temperature preserves nominal luminous flux (`Y == 1.0`).
pub fn kelvin_tint_to_linear_rgb(kelvin: f32, tint: f32, normalize_luminance: bool) -> [f32; 3] {
    let mut rgb = kelvin_to_linear_rgb(kelvin);
    let t = tint.clamp(-1.0, 1.0);
    // Negative tint = green shift, positive tint = magenta shift (Duv photographic convention)
    rgb[1] = (rgb[1] * (1.0 - t * 0.22)).max(0.0);
    rgb[0] = (rgb[0] * (1.0 + t * 0.10)).max(0.0);
    rgb[2] = (rgb[2] * (1.0 + t * 0.10)).max(0.0);
    if normalize_luminance {
        let y = linear_luminance(rgb).max(1e-4);
        rgb = [rgb[0] / y, rgb[1] / y, rgb[2] / y];
    }
    rgb
}

/// Converts directional illuminance in Lux to scene-calibrated linear radiance scale.
#[inline]
pub fn directional_lux_to_scene_intensity(lux: f32) -> f32 {
    lux.max(0.0) * DIRECTIONAL_LUX_SCALE
}

/// Mandato 22.01 Final §4: Exact analytical effective solid angle of a Spot light with smoothstep falloff
/// between `inner_cone_deg` and `outer_cone_deg`:
/// `Omega_eff = 2*PI * int_0^{theta_o} smoothstep(cos_o, cos_i, cos(theta)) * sin(theta) dtheta = PI * (2 - cos_i - cos_o)`.
#[inline]
pub fn spot_effective_solid_angle(inner_cone_deg: f32, outer_cone_deg: f32) -> f32 {
    let [cos_i, cos_o] = physical_spot_cosines(inner_cone_deg, outer_cone_deg);
    (std::f32::consts::PI * (2.0 - cos_i - cos_o)).max(1e-4)
}

/// The same nonzero smoothstep interval used to normalize flux and shade it.
pub fn physical_spot_cosines(inner_cone_deg: f32, outer_cone_deg: f32) -> [f32; 2] {
    let inner = inner_cone_deg.clamp(1.0, 88.5);
    let outer = outer_cone_deg.clamp(inner + 0.5, 89.5);
    [inner.to_radians().cos(), outer.to_radians().cos()]
}

/// Converts Spot light luminous flux (Lumen) into peak on-axis luminous intensity (Candela)
/// accounting for BOTH inner cone, outer cone, and smoothstep angular falloff (§4).
#[inline]
pub fn spot_lumen_to_candela(lumens: f32, inner_cone_deg: f32, outer_cone_deg: f32) -> f32 {
    lumens.max(0.0) / spot_effective_solid_angle(inner_cone_deg, outer_cone_deg)
}

/// Effective projected emitting area in `m²` for Area lights (used for `Nits -> Candela`).
#[inline]
pub fn light_emitter_area_m2(lc: &LightComponent) -> f32 {
    match lc.kind {
        LightKind::Rect => lc.rect_width.max(0.05) * lc.rect_height.max(0.05),
        LightKind::Disk => std::f32::consts::PI * lc.source_radius.max(0.05).powi(2),
        LightKind::Sphere => std::f32::consts::PI * lc.source_radius.max(0.05).powi(2),
        LightKind::Tube => 2.0 * lc.source_radius.max(0.03) * lc.tube_length.max(0.1),
        _ => 1.0,
    }
}

/// Converts photometric intensity to luminous intensity (candela-equivalent) for inverse-square evaluation.
pub fn photometric_to_candela(intensity: f32, unit: PhotometricUnit, area_m2: f32) -> f32 {
    let val = intensity.max(0.0);
    match unit {
        PhotometricUnit::Unitless => val,
        PhotometricUnit::Candela => val,
        PhotometricUnit::Lumen => val / (4.0 * std::f32::consts::PI),
        PhotometricUnit::Lux => val,
        PhotometricUnit::Nits => val * area_m2.max(0.0025),
    }
}

/// Evaluates a `LightComponent` into calibrated linear color & intensity for Raster and RTX shaders.
/// - When `physical_mode == false`, preserves legacy intensity unchanged (100% backwards-compatible).
/// - When `use_temperature == true`, applies luminance-preserving Kelvin + Tint chromaticity.
pub fn evaluate_light_component(lc: &LightComponent) -> EvaluatedLight {
    let base_lin = [
        srgb_to_linear_f32(lc.color[0]),
        srgb_to_linear_f32(lc.color[1]),
        srgb_to_linear_f32(lc.color[2]),
    ];
    let linear_color = if lc.use_temperature {
        let kt = kelvin_tint_to_linear_rgb(
            lc.color_temperature_k,
            lc.color_tint,
            lc.normalize_temperature_luminance,
        );
        [
            base_lin[0] * kt[0],
            base_lin[1] * kt[1],
            base_lin[2] * kt[2],
        ]
    } else {
        base_lin
    };
    let srgb_color = if lc.use_temperature {
        let peak = linear_color[0]
            .max(linear_color[1])
            .max(linear_color[2])
            .max(1.0);
        [
            linear_to_srgb_f32(linear_color[0] / peak),
            linear_to_srgb_f32(linear_color[1] / peak),
            linear_to_srgb_f32(linear_color[2] / peak),
        ]
    } else {
        lc.color
    };

    let raw = lc.intensity.max(0.0);
    let area = light_emitter_area_m2(lc);
    let (intensity, physical_candela_or_lux) = if !lc.physical_mode {
        (raw, raw)
    } else {
        match lc.kind {
            LightKind::Directional | LightKind::SkyLight => match lc.photometric_unit {
                LightPhotometricUnit::Lux => (directional_lux_to_scene_intensity(raw), raw),
                _ => (raw, raw / DIRECTIONAL_LUX_SCALE),
            },
            LightKind::Point => match lc.photometric_unit {
                LightPhotometricUnit::Unitless => (raw, raw * SCENE_LUX_PER_UNIT),
                LightPhotometricUnit::Candela => (raw * CANDELA_TO_SCENE_SCALE, raw),
                LightPhotometricUnit::Lumen => {
                    let cd = raw / (4.0 * std::f32::consts::PI);
                    (cd * CANDELA_TO_SCENE_SCALE, cd)
                }
                LightPhotometricUnit::Lux | LightPhotometricUnit::Nits => {
                    (raw * CANDELA_TO_SCENE_SCALE, raw)
                }
            },
            LightKind::Spot => match lc.photometric_unit {
                LightPhotometricUnit::Unitless => (raw, raw * SCENE_LUX_PER_UNIT),
                LightPhotometricUnit::Candela => (raw * CANDELA_TO_SCENE_SCALE, raw),
                LightPhotometricUnit::Lumen => {
                    let cd = spot_lumen_to_candela(raw, lc.inner_cone_deg, lc.outer_cone_deg);
                    (cd * CANDELA_TO_SCENE_SCALE, cd)
                }
                LightPhotometricUnit::Lux | LightPhotometricUnit::Nits => {
                    (raw * CANDELA_TO_SCENE_SCALE, raw)
                }
            },
            LightKind::Rect | LightKind::Disk => {
                let side_factor = if lc.two_sided { 2.0 } else { 1.0 };
                match lc.photometric_unit {
                    LightPhotometricUnit::Unitless => (raw, raw * SCENE_LUX_PER_UNIT),
                    LightPhotometricUnit::Candela => (raw * CANDELA_TO_SCENE_SCALE, raw),
                    LightPhotometricUnit::Lumen => {
                        // Lambertian planar emitter: Omega_eff = PI (single-sided) or 2*PI (two-sided)
                        let cd = raw / (std::f32::consts::PI * side_factor);
                        (cd * CANDELA_TO_SCENE_SCALE, cd)
                    }
                    LightPhotometricUnit::Nits => {
                        let cd = raw * area;
                        (cd * CANDELA_TO_SCENE_SCALE, cd)
                    }
                    LightPhotometricUnit::Lux => (raw * CANDELA_TO_SCENE_SCALE, raw),
                }
            }
            LightKind::Sphere | LightKind::Tube => match lc.photometric_unit {
                LightPhotometricUnit::Unitless => (raw, raw * SCENE_LUX_PER_UNIT),
                LightPhotometricUnit::Candela => (raw * CANDELA_TO_SCENE_SCALE, raw),
                LightPhotometricUnit::Lumen => {
                    let cd = raw / (4.0 * std::f32::consts::PI);
                    (cd * CANDELA_TO_SCENE_SCALE, cd)
                }
                LightPhotometricUnit::Nits => {
                    let cd = raw * area;
                    (cd * CANDELA_TO_SCENE_SCALE, cd)
                }
                LightPhotometricUnit::Lux => (raw * CANDELA_TO_SCENE_SCALE, raw),
            },
        }
    };

    let direct_scale = lc.direct_intensity_scale.clamp(0.0, 10.0);
    let final_int = intensity * direct_scale;
    let indirect_scale = lc.indirect_intensity_scale.clamp(0.0, 10.0);
    let indirect = intensity * indirect_scale;
    EvaluatedLight {
        indirect_intensity: if indirect.is_finite() { indirect } else { 0.0 },
        linear_color,
        srgb_color,
        intensity: if final_int.is_finite() {
            final_int
        } else {
            0.0
        },
        physical_candela_or_lux: if physical_candela_or_lux.is_finite() {
            physical_candela_or_lux
        } else {
            0.0
        },
        physical_mode: lc.physical_mode,
        source_radius: lc.source_radius.clamp(0.03, 5.0),
        direct_scale,
        indirect_scale,
        specular_scale: lc.specular_intensity_scale.clamp(0.0, 10.0),
        volumetric_scale: lc.volumetric_intensity_scale.clamp(0.0, 10.0),
    }
}

/// Smoothly windowed inverse-square attenuation (Karis 2013 / Frostbite):
/// `1 / max(d^2, r_min^2) * clamp(1 - (d/R)^4, 0, 1)^2` — zero singularity at d=0 and C1-smooth at d=R.
/// Identical formula is implemented in WGSL in both `shaders.rs` and `rtx_production.rs`.
#[inline]
pub fn smooth_inverse_square_attenuation(distance: f32, radius: f32, source_radius: f32) -> f32 {
    let d = distance.max(0.0);
    let r = radius.max(0.05);
    if d >= r {
        return 0.0;
    }
    let ratio = d / r;
    let ratio2 = ratio * ratio;
    let window = (1.0 - ratio2 * ratio2).clamp(0.0, 1.0);
    let min_d2 = (source_radius.max(0.03)).powi(2);
    (window * window) / (d * d).max(min_d2)
}

/// Evaluates Spot light angular cone attenuation with smoothstep between outer and inner cone.
#[inline]
pub fn spot_cone_attenuation(
    light_to_frag_dir: Vec3,
    spot_forward: Vec3,
    inner_deg: f32,
    outer_deg: f32,
) -> f32 {
    let cos_ang = light_to_frag_dir
        .normalize_or_zero()
        .dot(spot_forward.normalize_or_zero());
    let cos_inner = inner_deg.clamp(1.0, 89.0).to_radians().cos();
    let cos_outer = outer_deg.clamp(inner_deg + 0.5, 89.5).to_radians().cos();
    let t = ((cos_ang - cos_outer) / (cos_inner - cos_outer).max(1e-4)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Mandato 22.01 Final §7: Controlled, reversible Legacy -> Physical light migration snapshot.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LightMigrationEntry {
    pub entity_id: EntityId,
    pub entity_name: String,
    pub before: LightComponent,
    pub after: LightComponent,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LightMigrationReport {
    pub migrated_count: usize,
    pub skipped_already_physical: usize,
    pub entries: Vec<LightMigrationEntry>,
}

/// Converts a single Legacy `LightComponent` into calibrated Physical units preserving perceived brightness
/// at a typical 2.5 m reference distance without altering existing scenes unless explicitly invoked.
pub fn migrate_legacy_light(lc: &LightComponent) -> LightComponent {
    if lc.physical_mode {
        return lc.clone();
    }
    let mut out = lc.clone();
    out.physical_mode = true;
    match lc.kind {
        LightKind::Directional => {
            out.photometric_unit = LightPhotometricUnit::Lux;
            out.intensity = (lc.intensity / DIRECTIONAL_LUX_SCALE).clamp(0.0, 150_000.0);
        }
        LightKind::SkyLight => {
            out.photometric_unit = LightPhotometricUnit::Unitless;
        }
        LightKind::Point | LightKind::Sphere | LightKind::Tube => {
            // Legacy at d=2.5m: att_leg ≈ 1/(1+1)=0.5, scale = PI*1.35 ≈ 4.24 -> eff ≈ 2.12*I.
            // Physical at d=2.5m: att_phys = 1/6.25 = 0.16, scale = 0.01/4PI -> match lm ≈ I * 1650.
            out.photometric_unit = LightPhotometricUnit::Lumen;
            out.intensity = (lc.intensity * 1650.0).clamp(50.0, 50_000.0);
        }
        LightKind::Spot => {
            let omega = spot_effective_solid_angle(lc.inner_cone_deg, lc.outer_cone_deg);
            let cd = lc.intensity * 130.0;
            out.photometric_unit = LightPhotometricUnit::Lumen;
            out.intensity = (cd * omega).clamp(50.0, 50_000.0);
        }
        LightKind::Rect | LightKind::Disk => {
            out.photometric_unit = LightPhotometricUnit::Lumen;
            out.intensity = (lc.intensity * 750.0).clamp(50.0, 50_000.0);
            out.source_radius = out.source_radius.max(0.25);
        }
    }
    out
}

/// Migrates all Legacy lights in a `World` to Physical mode and returns a reversible `LightMigrationReport`.
pub fn migrate_world_lights(world: &mut World) -> LightMigrationReport {
    let mut report = LightMigrationReport::default();
    let ids: Vec<EntityId> = world.entities.keys().copied().collect();
    for id in ids {
        if let Some(ent) = world.get_mut(id) {
            if let Some(ref lc) = ent.light {
                if lc.physical_mode {
                    report.skipped_already_physical += 1;
                } else {
                    let before = lc.clone();
                    let after = migrate_legacy_light(&before);
                    let name = ent.name.clone();
                    ent.light = Some(after.clone());
                    report.migrated_count += 1;
                    report.entries.push(LightMigrationEntry {
                        entity_id: id,
                        entity_name: name,
                        before,
                        after,
                    });
                }
            }
        }
    }
    report
}

/// Reverts a previous `migrate_world_lights` operation bit-for-bit.
pub fn revert_world_lights(world: &mut World, report: &LightMigrationReport) -> usize {
    let mut reverted = 0usize;
    for entry in &report.entries {
        if let Some(ent) = world.get_mut(entry.entity_id) {
            ent.light = Some(entry.before.clone());
            reverted += 1;
        }
    }
    reverted
}

/// Optional graph parameter, stored in the existing material format.
/// A zero value selects the legacy RGB offsets.
pub fn optical_abbe(graph: &engine_core::material::MaterialGraph) -> f32 {
    use engine_core::material::MatNodeKind;
    graph
        .nodes
        .iter()
        .find_map(|node| match &node.kind {
            MatNodeKind::ScalarParam { name, value } if name == "OpticalAbbe" => {
                Some(if value.is_finite() && *value > 0.0 {
                    value.clamp(10.0, 100.0)
                } else {
                    0.0
                })
            }
            _ => None,
        })
        .unwrap_or(0.0)
}

pub fn set_optical_abbe(graph: &mut engine_core::material::MaterialGraph, abbe: f32) {
    use engine_core::material::MatNodeKind;
    let v = if abbe.is_finite() && abbe > 0.0 {
        abbe.clamp(10.0, 100.0)
    } else {
        0.0
    };
    for node in &mut graph.nodes {
        if let MatNodeKind::ScalarParam { name, value } = &mut node.kind {
            if name == "OpticalAbbe" {
                *value = v;
                return;
            }
        }
    }
    graph.add_node(
        "Optical Abbe",
        [40.0, 530.0],
        MatNodeKind::ScalarParam {
            name: "OpticalAbbe".into(),
            value: v,
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direct_and_indirect_gains_are_independent_and_spot_interval_is_finite() {
        let light = LightComponent {
            direct_intensity_scale: 0.5,
            indirect_intensity_scale: 2.0,
            ..LightComponent::point([1.0; 3], 8.0, 12.0)
        };
        let evaluated = evaluate_light_component(&light);
        assert_eq!(evaluated.intensity, 4.0);
        assert_eq!(evaluated.indirect_intensity, 16.0);
        for (inner, outer) in [(35.0, 35.0), (89.0, 10.0), (0.0, 0.0)] {
            let [ci, co] = physical_spot_cosines(inner, outer);
            assert!(ci > co);
            assert!(
                (spot_effective_solid_angle(inner, outer) - std::f32::consts::PI * (2.0 - ci - co))
                    .abs()
                    < 1e-6
            );
        }
    }

    #[test]
    fn optical_parameter_preserves_unrelated_graph_nodes() {
        let mut graph = engine_core::material::MaterialGraph::default();
        assert_eq!(super::optical_abbe(&graph), 0.0);
        super::set_optical_abbe(&mut graph, 56.0);
        assert_eq!(super::optical_abbe(&graph), 56.0);
        super::set_optical_abbe(&mut graph, f32::NAN);
        assert_eq!(super::optical_abbe(&graph), 0.0);
        assert_eq!(graph.nodes.len(), 1);
    }

    #[test]
    fn test_kelvin_temperature_luminance_preservation_and_inverse_square() {
        let warm = kelvin_to_linear_rgb(2800.0);
        let neutral_warm = kelvin_to_linear_rgb(4500.0);
        let d65 = kelvin_to_linear_rgb(6500.0);
        let cool = kelvin_to_linear_rgb(10000.0);
        assert!(
            warm[0] > warm[2] * 2.0,
            "2800K must be warm amber: {warm:?}"
        );
        assert!(
            neutral_warm[0] > neutral_warm[2],
            "4500K must be slightly warm: {neutral_warm:?}"
        );
        assert!(
            (d65[0] - d65[2]).abs() < 0.12,
            "6500K must be near neutral: {d65:?}"
        );
        assert!(cool[2] > cool[0], "10000K must be cool blue: {cool:?}");

        // §5: Luminance-normalized Kelvin must keep Rec.709 luminance == 1.0 across full range!
        for &k in &[2000.0_f32, 2800.0, 4500.0, 6500.0, 10000.0, 14000.0] {
            let norm = kelvin_tint_to_linear_rgb(k, 0.0, true);
            let y = linear_luminance(norm);
            assert!(
                (y - 1.0).abs() < 1e-4,
                "Kelvin {k}K luminance must be 1.0, got {y}"
            );
        }

        // Inverse-square law at 1, 2, 4, 8 meters (large radius R=200m so window ~1)
        let a1 = smooth_inverse_square_attenuation(1.0, 200.0, 0.05);
        let a2 = smooth_inverse_square_attenuation(2.0, 200.0, 0.05);
        let a4 = smooth_inverse_square_attenuation(4.0, 200.0, 0.05);
        let a8 = smooth_inverse_square_attenuation(8.0, 200.0, 0.05);
        assert!(
            (a1 / a2 - 4.0).abs() < 0.01,
            "1m/2m ratio must be ~4.0, got {}",
            a1 / a2
        );
        assert!(
            (a2 / a4 - 4.0).abs() < 0.01,
            "2m/4m ratio must be ~4.0, got {}",
            a2 / a4
        );
        assert!(
            (a4 / a8 - 4.0).abs() < 0.02,
            "4m/8m ratio must be ~4.0, got {}",
            a4 / a8
        );

        // Continuity at radius boundary & singularity safety at d=0
        let eps_before = smooth_inverse_square_attenuation(9.999, 10.0, 0.05);
        let at_rad = smooth_inverse_square_attenuation(10.0, 10.0, 0.05);
        let at_zero = smooth_inverse_square_attenuation(0.0, 10.0, 0.05);
        assert!(
            eps_before < 1e-6 && at_rad == 0.0,
            "must be C1 continuous at radius: {eps_before}"
        );
        assert!(
            at_zero.is_finite() && at_zero > 0.0,
            "d=0 must be finite: {at_zero}"
        );
    }

    #[test]
    fn test_spot_smoothstep_numerical_flux_integration_and_si_units() {
        // §4: Verify analytical `spot_effective_solid_angle` against 10,000-step numerical integration!
        for &(inner_deg, outer_deg) in &[
            (5.0_f32, 20.0),
            (15.0, 35.0),
            (25.0, 60.0),
            (30.0, 30.5),
            (10.0, 80.0),
        ] {
            let analytical = spot_effective_solid_angle(inner_deg, outer_deg);
            let steps = 10_000usize;
            let theta_max = outer_deg.to_radians();
            let dtheta = theta_max / steps as f32;
            let cos_i = inner_deg.to_radians().cos();
            let cos_o = outer_deg.to_radians().cos();
            let mut numeric = 0.0_f64;
            for s in 0..steps {
                let th = (s as f32 + 0.5) * dtheta;
                let c = th.cos();
                let t = ((c - cos_o) / (cos_i - cos_o).max(1e-6)).clamp(0.0, 1.0);
                let falloff = t * t * (3.0 - 2.0 * t);
                numeric += (2.0 * std::f64::consts::PI)
                    * (falloff as f64)
                    * (th.sin() as f64)
                    * (dtheta as f64);
            }
            let rel_err = ((analytical as f64 - numeric) / numeric.max(1e-9)).abs();
            assert!(
                rel_err < 1e-4,
                "Spot ({inner_deg},{outer_deg}): analytical {analytical} vs numeric {numeric} (rel_err {rel_err})"
            );
        }

        // §3: SI unit consistency: Nits * Area == Candela, Two-sided halves per-side Candela
        let mut rect1 = LightComponent::rect([1.0; 3], 1000.0, 15.0, 2.0, 1.0)
            .with_physical(LightPhotometricUnit::Nits, 200.0);
        let ev1 = evaluate_light_component(&rect1);
        assert!(
            (ev1.physical_candela_or_lux - 400.0).abs() < 0.01,
            "200 nits * 2m^2 = 400 cd"
        );
        rect1.photometric_unit = LightPhotometricUnit::Lumen;
        rect1.intensity = 1000.0;
        let cd_one = evaluate_light_component(&rect1).physical_candela_or_lux;
        rect1.two_sided = true;
        let cd_two = evaluate_light_component(&rect1).physical_candela_or_lux;
        assert!(
            (cd_one / cd_two - 2.0).abs() < 1e-4,
            "Two-sided must split luminous flux equally"
        );
    }

    #[test]
    fn test_spot_cone_and_light_component_persistence_and_migration() {
        let fwd = Vec3::NEG_Y;
        assert!((spot_cone_attenuation(Vec3::NEG_Y, fwd, 15.0, 35.0) - 1.0).abs() < 1e-5);
        let mid_dir = Vec3::new(
            25.0_f32.to_radians().sin(),
            -25.0_f32.to_radians().cos(),
            0.0,
        );
        let mid_att = spot_cone_attenuation(mid_dir, fwd, 15.0, 35.0);
        assert!(
            mid_att > 0.1 && mid_att < 0.9,
            "mid-cone must smoothly fall off: {mid_att}"
        );
        let out_dir = Vec3::new(
            45.0_f32.to_radians().sin(),
            -45.0_f32.to_radians().cos(),
            0.0,
        );
        assert_eq!(spot_cone_attenuation(out_dir, fwd, 15.0, 35.0), 0.0);

        // Legacy JSON (without new fields) must deserialize safely with physical_mode == false
        let legacy_json = r#"{"kind":"Point","color":[1.0,0.8,0.6],"intensity":3.5,"radius":12.0,"inner_cone_deg":25.0,"outer_cone_deg":40.0,"rect_width":2.0,"rect_height":1.0,"cast_shadows":true}"#;
        let legacy_lc: LightComponent =
            serde_json::from_str(legacy_json).expect("legacy json deserialize");
        assert!(!legacy_lc.physical_mode);
        assert!(!legacy_lc.use_temperature);
        assert!(legacy_lc.normalize_temperature_luminance);
        assert_eq!(legacy_lc.photometric_unit, LightPhotometricUnit::Unitless);

        // Controlled Legacy -> Physical migration + exact revert (§7)
        let mut w = World::new("MigrationTest");
        let mut e = engine_core::world::Entity::new("LegacyLamp");
        e.light = Some(legacy_lc.clone());
        let id = w.spawn(e);
        let rep = migrate_world_lights(&mut w);
        assert_eq!(rep.migrated_count, 1);
        assert!(w.entities[&id].light.as_ref().unwrap().physical_mode);
        assert_eq!(revert_world_lights(&mut w, &rep), 1);
        assert!(!w.entities[&id].light.as_ref().unwrap().physical_mode);
        assert!((w.entities[&id].light.as_ref().unwrap().intensity - 3.5).abs() < 1e-5);
    }
}
