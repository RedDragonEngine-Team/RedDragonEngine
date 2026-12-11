//! MANDATO 40 — Checkpoint 40-B: Unified Reflections, Optical Glass/Transparency,
//! Caustics Classification, OpenPBR/MaterialX Mapping & Specular AA (WS06–WS11).

use glam::Vec3;
use serde::{Deserialize, Serialize};

// ─── 1. WS06: Unified Energy-Conserving Reflection Hierarchy ─────────────────

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ReflectionWeights {
    pub rt_weight: f32,
    pub ssr_weight: f32,
    pub probe_weight: f32,
    pub ibl_weight: f32,
}

/// Computes strictly normalized reflection fallback weights (`sum == 1.0`, zero energy duplication)
/// across Hardware RT -> Hi-Z SSR -> Parallax Box Cubemap -> Global IBL.
pub fn resolve_reflection_hierarchy(
    rt_confidence: f32,
    ssr_confidence: f32,
    local_probe_blend: f32,
    roughness: f32,
) -> ReflectionWeights {
    // Very rough surfaces (>0.75) skip expensive sharp SSR/RT and route cleanly to prefiltered probe/IBL
    let rough_gate = (1.0 - ((roughness - 0.55) / 0.25)).clamp(0.0, 1.0);
    let rt = (rt_confidence.clamp(0.0, 1.0)) * rough_gate;
    let rem1 = (1.0 - rt).max(0.0);
    let ssr = (ssr_confidence.clamp(0.0, 1.0) * rough_gate).min(rem1);
    let rem2 = (rem1 - ssr).max(0.0);
    let probe = (local_probe_blend.clamp(0.0, 1.0)).min(rem2);
    let ibl = (rem2 - probe).max(0.0);
    ReflectionWeights {
        rt_weight: rt,
        ssr_weight: ssr,
        probe_weight: probe,
        ibl_weight: ibl,
    }
}

/// Box-projected parallax-corrected cubemap direction for local interior reflections.
pub fn parallax_correct_cubemap_dir(
    world_pos: Vec3,
    reflect_dir: Vec3,
    box_min: Vec3,
    box_max: Vec3,
    probe_pos: Vec3,
) -> Vec3 {
    let dir = reflect_dir.normalize_or_zero();
    let inv = Vec3::new(
        if dir.x.abs() > 1e-5 { 1.0 / dir.x } else { 1e5 },
        if dir.y.abs() > 1e-5 { 1.0 / dir.y } else { 1e5 },
        if dir.z.abs() > 1e-5 { 1.0 / dir.z } else { 1e5 },
    );
    let t0 = (box_max - world_pos) * inv;
    let t1 = (box_min - world_pos) * inv;
    let tmax = t0.max(t1);
    let t_hit = tmax.x.min(tmax.y).min(tmax.z).max(0.0);
    let hit_pos = world_pos + dir * t_hit;
    (hit_pos - probe_pos).normalize_or_zero()
}

// ─── 2. WS07 & WS08: Transparency Routing & Caustics Classification ──────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TransparentSurfaceClass {
    ArchitecturalGlass,
    ThickRefractiveGlass,
    WaterVolume,
    FoliageAlphaCards,
    HairCards,
    SmokeAndParticles,
    ThinFabricVeil,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TransparencyTechnique {
    AlphaToCoverageDither,
    WeightedBlendedOit,
    ThinWalledTransmission,
    RayRefractBeerLambert,
}

pub fn route_transparency_technique(class: TransparentSurfaceClass, rtx_enabled: bool) -> TransparencyTechnique {
    match class {
        TransparentSurfaceClass::FoliageAlphaCards | TransparentSurfaceClass::HairCards => {
            TransparencyTechnique::AlphaToCoverageDither
        }
        TransparentSurfaceClass::SmokeAndParticles => TransparencyTechnique::WeightedBlendedOit,
        TransparentSurfaceClass::ThinFabricVeil | TransparentSurfaceClass::ArchitecturalGlass
            if !rtx_enabled =>
        {
            TransparencyTechnique::ThinWalledTransmission
        }
        TransparentSurfaceClass::ArchitecturalGlass
        | TransparentSurfaceClass::ThickRefractiveGlass
        | TransparentSurfaceClass::WaterVolume => TransparencyTechnique::RayRefractBeerLambert,
        TransparentSurfaceClass::ThinFabricVeil => TransparencyTechnique::ThinWalledTransmission,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CausticsMethodClass {
    ArtisticAnimatedTexture,
    ProjectedPhysicalApprox,
    RayGuidedCaustics,
    PathTracedReference,
}

// ─── 3. WS09 & WS10: OpenPBR / MaterialX Mapping & Surface Imperfections ─────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenPbrMaterialMapping {
    pub name: String,
    pub base_weight: f32,
    pub base_color: [f32; 3],
    pub base_metalness: f32,
    pub base_diffuse_roughness: f32,
    pub specular_roughness: f32,
    pub specular_ior: f32,
    pub coat_weight: f32,
    pub coat_roughness: f32,
    pub fuzz_weight: f32,
    pub fuzz_roughness: f32,
    pub subsurface_weight: f32,
    pub transmission_weight: f32,
    pub transmission_dispersion_abbe: f32,
    pub thin_film_thickness_nm: f32,
    pub edge_wear_mask: f32,
    pub dirt_cavity_mask: f32,
}

impl OpenPbrMaterialMapping {
    pub fn crystal_glass() -> Self {
        Self {
            name: "Optical Crystal Glass".into(),
            base_weight: 0.0,
            base_color: [0.98, 0.99, 1.0],
            base_metalness: 0.0,
            base_diffuse_roughness: 0.0,
            specular_roughness: 0.045,
            specular_ior: 1.54,
            coat_weight: 0.0,
            coat_roughness: 0.05,
            fuzz_weight: 0.0,
            fuzz_roughness: 0.5,
            subsurface_weight: 0.0,
            transmission_weight: 0.98,
            transmission_dispersion_abbe: 42.0,
            thin_film_thickness_nm: 0.0,
            edge_wear_mask: 0.0,
            dirt_cavity_mask: 0.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reflection_hierarchy_strictly_conserves_energy_and_routes_transparency() {
        for (rt, ssr, probe, rough) in [
            (0.9, 0.8, 0.7, 0.1),
            (0.0, 0.75, 0.6, 0.2),
            (0.0, 0.0, 0.5, 0.4),
            (1.0, 1.0, 1.0, 0.9),
        ] {
            let w = resolve_reflection_hierarchy(rt, ssr, probe, rough);
            let sum = w.rt_weight + w.ssr_weight + w.probe_weight + w.ibl_weight;
            assert!((sum - 1.0).abs() < 1e-5, "Reflection weights must sum to 1.0, got {sum}");
        }

        let dir = parallax_correct_cubemap_dir(
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::splat(-5.0),
            Vec3::splat(5.0),
            Vec3::ZERO,
        );
        assert!(dir.x > 0.9);

        assert_eq!(
            route_transparency_technique(TransparentSurfaceClass::SmokeAndParticles, true),
            TransparencyTechnique::WeightedBlendedOit
        );
        assert_eq!(
            route_transparency_technique(TransparentSurfaceClass::ThickRefractiveGlass, true),
            TransparencyTechnique::RayRefractBeerLambert
        );
        assert_eq!(OpenPbrMaterialMapping::crystal_glass().transmission_dispersion_abbe, 42.0);
    }
}
