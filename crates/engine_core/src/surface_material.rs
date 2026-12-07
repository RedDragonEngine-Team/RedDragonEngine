//! Unified Cross-Subsystem Material, Reactive Surface State, and Shared Event Contracts.
//!
//! Bridges Visual PBR, SI Physics, Acoustics, Thermal/Environmental Reactivity,
//! and Destruction without circular dependencies between engine crates.

use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// Stable content-independent identifier for a unified material asset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct UnifiedMaterialId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PbrWorkflow {
    MetallicRoughness,
    SpecularGlossiness,
}

/// High-level surface category used for acoustic/physical dispatch and defaults.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SurfaceKind {
    Asphalt,
    Concrete,
    Glass,
    Steel,
    Wood,
    Soil,
    Snow,
    Ice,
    Water,
    Fabric,
    Plastic,
    Foliage,
    Flesh,
}

/// Full Physically Based Rendering parameters (aligned with glTF 2.0 / OpenPBR / MaterialX subsets).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PbrVisualProps {
    pub workflow: PbrWorkflow,
    pub base_color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    pub normal_scale: f32,
    pub ao_strength: f32,
    pub height_scale: f32,
    pub emissive: [f32; 3],
    pub opacity: f32,
    pub alpha_cutoff: f32,
    pub ior: f32,
    pub clear_coat: f32,
    pub clear_coat_roughness: f32,
    pub anisotropy: f32,
    pub subsurface: f32,
    pub transmission: f32,
    pub sheen: f32,
    pub double_sided: bool,
}

impl Default for PbrVisualProps {
    fn default() -> Self {
        Self {
            workflow: PbrWorkflow::MetallicRoughness,
            base_color: [0.5, 0.5, 0.5, 1.0],
            metallic: 0.0,
            roughness: 0.55,
            normal_scale: 1.0,
            ao_strength: 1.0,
            height_scale: 0.02,
            emissive: [0.0; 3],
            opacity: 1.0,
            alpha_cutoff: 0.5,
            ior: 1.5,
            clear_coat: 0.0,
            clear_coat_roughness: 0.1,
            anisotropy: 0.0,
            subsurface: 0.0,
            transmission: 0.0,
            sheen: 0.0,
            double_sided: false,
        }
    }
}

/// Documented SI physical & destruction properties (approximate engineering reference values).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SurfacePhysicalProps {
    /// Density in kg/m^3.
    pub density_kg_m3: f32,
    /// Dry static friction coefficient (dimensionless).
    pub static_friction: f32,
    /// Dry dynamic friction coefficient (dimensionless).
    pub dynamic_friction: f32,
    /// Elastic restitution coefficient (0.0..=1.0).
    pub restitution: f32,
    /// Brittleness index (0.0 = ductile steel, 1.0 = brittle glass).
    pub brittleness: f32,
    /// Minimum impact energy (Joules) to cause permanent plastic deformation.
    pub deform_threshold_j: f32,
    /// Minimum impact energy (Joules) to initiate fracture / shattering.
    pub fracture_threshold_j: f32,
    /// Surface porosity (0.0 = impermeable glass/metal, 1.0 = porous soil/wood).
    pub porosity: f32,
    /// Thermal resistance (0.0 = conductive metal, 1.0 = insulator).
    pub thermal_resistance: f32,
    /// Parametric flammability (0.0 = non-flammable, 1.0 = highly flammable).
    pub flammability: f32,
}

/// Acoustic material parameters used by the spatial propagation & material-audio engines.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SurfaceAcousticProps {
    /// Average sound absorption coefficient across speech/impact bands (0.0..=1.0).
    pub absorption: f32,
    /// Transmission attenuation in dB when sound passes through a nominal panel of this material.
    pub transmission_loss_db: f32,
    /// Relative acoustic brightness / resonance pitch factor (0.5..=2.0).
    pub pitch_resonance: f32,
}

/// Static asset definition of a unified material (immutable across instances).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnifiedMaterialAsset {
    pub id: UnifiedMaterialId,
    pub name: String,
    pub kind: SurfaceKind,
    pub parent_id: Option<UnifiedMaterialId>,
    pub visual: PbrVisualProps,
    pub physics: SurfacePhysicalProps,
    pub acoustics: SurfaceAcousticProps,
    /// Whether environmental weather (rain/snow/ice) dynamically alters this material.
    pub weather_reactive: bool,
}

impl UnifiedMaterialAsset {
    pub fn preset(kind: SurfaceKind) -> Self {
        match kind {
            SurfaceKind::Asphalt => Self {
                id: UnifiedMaterialId(1),
                name: "M_Asphalt".into(),
                kind,
                parent_id: None,
                visual: PbrVisualProps {
                    base_color: [0.16, 0.16, 0.17, 1.0],
                    roughness: 0.82,
                    ..Default::default()
                },
                physics: SurfacePhysicalProps {
                    density_kg_m3: 2350.0,
                    static_friction: 0.90,
                    dynamic_friction: 0.78,
                    restitution: 0.15,
                    brittleness: 0.65,
                    deform_threshold_j: 25_000.0,
                    fracture_threshold_j: 40_000.0,
                    porosity: 0.35,
                    thermal_resistance: 0.6,
                    flammability: 0.05,
                },
                acoustics: SurfaceAcousticProps {
                    absorption: 0.08,
                    transmission_loss_db: 45.0,
                    pitch_resonance: 0.85,
                },
                weather_reactive: true,
            },
            SurfaceKind::Concrete => Self {
                id: UnifiedMaterialId(2),
                name: "M_Concrete".into(),
                kind,
                parent_id: None,
                visual: PbrVisualProps {
                    base_color: [0.52, 0.52, 0.50, 1.0],
                    roughness: 0.88,
                    ..Default::default()
                },
                physics: SurfacePhysicalProps {
                    density_kg_m3: 2400.0,
                    static_friction: 0.85,
                    dynamic_friction: 0.70,
                    restitution: 0.12,
                    brittleness: 0.80,
                    deform_threshold_j: 30_000.0,
                    fracture_threshold_j: 35_000.0,
                    porosity: 0.40,
                    thermal_resistance: 0.7,
                    flammability: 0.0,
                },
                acoustics: SurfaceAcousticProps {
                    absorption: 0.05,
                    transmission_loss_db: 52.0,
                    pitch_resonance: 0.92,
                },
                weather_reactive: true,
            },
            SurfaceKind::Glass => Self {
                id: UnifiedMaterialId(3),
                name: "M_TemperedGlass".into(),
                kind,
                parent_id: None,
                visual: PbrVisualProps {
                    base_color: [0.92, 0.97, 0.98, 0.25],
                    roughness: 0.06,
                    opacity: 0.25,
                    ior: 1.52,
                    transmission: 0.92,
                    clear_coat: 0.8,
                    ..Default::default()
                },
                physics: SurfacePhysicalProps {
                    density_kg_m3: 2500.0,
                    static_friction: 0.40,
                    dynamic_friction: 0.25,
                    restitution: 0.45,
                    brittleness: 0.98,
                    deform_threshold_j: 22.0,
                    fracture_threshold_j: 25.0,
                    porosity: 0.0,
                    thermal_resistance: 0.45,
                    flammability: 0.0,
                },
                acoustics: SurfaceAcousticProps {
                    absorption: 0.04,
                    transmission_loss_db: 26.0,
                    pitch_resonance: 1.65,
                },
                weather_reactive: true,
            },
            SurfaceKind::Steel => Self {
                id: UnifiedMaterialId(4),
                name: "M_AutomotiveSteel".into(),
                kind,
                parent_id: None,
                visual: PbrVisualProps {
                    base_color: [0.74, 0.76, 0.79, 1.0],
                    metallic: 0.95,
                    roughness: 0.28,
                    clear_coat: 0.4,
                    ..Default::default()
                },
                physics: SurfacePhysicalProps {
                    density_kg_m3: 7850.0,
                    static_friction: 0.58,
                    dynamic_friction: 0.44,
                    restitution: 0.38,
                    brittleness: 0.12,
                    deform_threshold_j: 450.0,
                    fracture_threshold_j: 18_000.0,
                    porosity: 0.0,
                    thermal_resistance: 0.10,
                    flammability: 0.0,
                },
                acoustics: SurfaceAcousticProps {
                    absorption: 0.03,
                    transmission_loss_db: 42.0,
                    pitch_resonance: 1.35,
                },
                weather_reactive: true,
            },
            SurfaceKind::Wood => Self {
                id: UnifiedMaterialId(5),
                name: "M_OakWood".into(),
                kind,
                parent_id: None,
                visual: PbrVisualProps {
                    base_color: [0.45, 0.30, 0.18, 1.0],
                    roughness: 0.72,
                    ..Default::default()
                },
                physics: SurfacePhysicalProps {
                    density_kg_m3: 700.0,
                    static_friction: 0.62,
                    dynamic_friction: 0.48,
                    restitution: 0.25,
                    brittleness: 0.45,
                    deform_threshold_j: 220.0,
                    fracture_threshold_j: 850.0,
                    porosity: 0.65,
                    thermal_resistance: 0.85,
                    flammability: 0.75,
                },
                acoustics: SurfaceAcousticProps {
                    absorption: 0.18,
                    transmission_loss_db: 22.0,
                    pitch_resonance: 0.95,
                },
                weather_reactive: true,
            },
            other => {
                let mut base = Self::preset(SurfaceKind::Concrete);
                base.id = UnifiedMaterialId(100 + other as u64);
                base.name = format!("M_{other:?}");
                base.kind = other;
                if other == SurfaceKind::Snow || other == SurfaceKind::Ice {
                    base.visual.base_color = [0.92, 0.95, 0.98, 1.0];
                    base.visual.roughness = if other == SurfaceKind::Ice { 0.08 } else { 0.78 };
                    base.physics.static_friction = if other == SurfaceKind::Ice { 0.12 } else { 0.35 };
                    base.physics.dynamic_friction = if other == SurfaceKind::Ice { 0.07 } else { 0.28 };
                    base.acoustics.absorption = if other == SurfaceKind::Snow { 0.68 } else { 0.04 };
                }
                base
            }
        }
    }

    pub fn to_ron_string(&self) -> Result<String, String> {
        ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default())
            .map_err(|e| e.to_string())
    }

    pub fn from_ron_str(s: &str) -> Result<Self, String> {
        ron::from_str(s).map_err(|e| e.to_string())
    }
}

/// Per-instance / per-surface dynamic environmental & damage state separated from static material data.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct SurfaceDynamicState {
    /// 0.0 = dry, 1.0 = fully saturated / wet film.
    pub wetness: f32,
    /// Standing water puddle depth in meters.
    pub puddle_depth_m: f32,
    /// Accumulated snow thickness in meters.
    pub snow_depth_m: f32,
    /// Surface ice glazing factor (0.0..=1.0).
    pub ice_layer: f32,
    /// Dirt / dust / mud accumulation (0.0..=1.0).
    pub dirt_mud: f32,
    /// Structural damage ratio (0.0 = intact, 1.0 = shattered/destroyed).
    pub damage_ratio: f32,
    /// Surface temperature in Celsius.
    pub temperature_c: f32,
}

/// Evaluated effective visual + physical + acoustic surface properties at runtime.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ResolvedSurfaceProps {
    pub base_color: [f32; 4],
    pub roughness: f32,
    pub clear_coat: f32,
    pub static_friction: f32,
    pub dynamic_friction: f32,
    pub acoustic_absorption: f32,
}

impl UnifiedMaterialAsset {
    /// Combine static material properties with dynamic weather/wear state without mutating the asset.
    pub fn resolve_dynamic(&self, state: &SurfaceDynamicState) -> ResolvedSurfaceProps {
        if !self.weather_reactive {
            return ResolvedSurfaceProps {
                base_color: self.visual.base_color,
                roughness: self.visual.roughness,
                clear_coat: self.visual.clear_coat,
                static_friction: self.physics.static_friction,
                dynamic_friction: self.physics.dynamic_friction,
                acoustic_absorption: self.acoustics.absorption,
            };
        }

        let wet = state.wetness.clamp(0.0, 1.0);
        let ice = state.ice_layer.clamp(0.0, 1.0);
        let snow = (state.snow_depth_m / 0.08).clamp(0.0, 1.0);
        let puddle = (state.puddle_depth_m / 0.015).clamp(0.0, 1.0);

        // Porous materials darken significantly when wet; snow brightens toward white.
        let darken = 1.0 - wet * (0.15 + 0.35 * self.physics.porosity);
        let mut color = [
            (self.visual.base_color[0] * darken) * (1.0 - snow) + 0.92 * snow,
            (self.visual.base_color[1] * darken) * (1.0 - snow) + 0.94 * snow,
            (self.visual.base_color[2] * darken) * (1.0 - snow) + 0.97 * snow,
            self.visual.base_color[3],
        ];
        // Dirt/mud tint
        let dirt = state.dirt_mud.clamp(0.0, 1.0) * 0.45;
        color[0] = color[0] * (1.0 - dirt) + 0.28 * dirt;
        color[1] = color[1] * (1.0 - dirt) + 0.22 * dirt;
        color[2] = color[2] * (1.0 - dirt) + 0.16 * dirt;

        // Roughness drops sharply on wet/puddle/ice surfaces, increases slightly on fresh snow.
        let wet_rough = self.visual.roughness * (1.0 - 0.72 * wet.max(puddle));
        let ice_rough = wet_rough * (1.0 - ice) + 0.06 * ice;
        let roughness = (ice_rough * (1.0 - snow) + 0.78 * snow).clamp(0.04, 1.0);

        let clear_coat = self.visual.clear_coat.max(wet * 0.65).max(puddle * 0.95).max(ice * 0.9);

        // Friction: wet asphalt loses ~30-40% grip; ice drops toward 0.10.
        let wet_fric_scale = 1.0 - 0.35 * wet - 0.15 * puddle;
        let mut s_fric = (self.physics.static_friction * wet_fric_scale).max(0.18);
        let mut d_fric = (self.physics.dynamic_friction * wet_fric_scale).max(0.14);
        s_fric = s_fric * (1.0 - ice) + 0.11 * ice;
        d_fric = d_fric * (1.0 - ice) + 0.06 * ice;
        s_fric = s_fric * (1.0 - snow) + 0.32 * snow;
        d_fric = d_fric * (1.0 - snow) + 0.24 * snow;

        let acoustic_absorption =
            (self.acoustics.absorption * (1.0 - snow) + 0.68 * snow).clamp(0.01, 0.99);

        ResolvedSurfaceProps {
            base_color: color,
            roughness,
            clear_coat,
            static_friction: s_fric,
            dynamic_friction: d_fric,
            acoustic_absorption,
        }
    }
}

/// Shared environmental query result consumed by Materials, Audio, Physics, and Renderer.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct EnvironmentSample {
    pub rain_intensity: f32,
    pub snow_intensity: f32,
    pub wind_vector_mps: Vec3,
    pub temperature_c: f32,
    pub humidity: f32,
    pub visibility_m: f32,
    pub sun_direction: Vec3,
    pub sun_intensity: f32,
    pub lightning_flash: f32,
    /// `0.0` = completely indoors/sheltered, `1.0` = fully exposed outdoors.
    pub outdoor_exposure: f32,
}

/// Generic cross-subsystem damage event connecting Physics, Destruction, Materials, and Audio.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DamageEvent {
    pub source_entity: Option<u64>,
    pub target_entity: u64,
    pub impact_point: Vec3,
    pub impact_direction: Vec3,
    pub surface_normal: Vec3,
    pub force_n: f32,
    pub impulse_ns: f32,
    pub energy_j: f32,
    pub relative_speed_mps: f32,
    pub material_a: SurfaceKind,
    pub material_b: SurfaceKind,
    pub affected_radius_m: f32,
    pub timestamp_s: f64,
}

/// Validates a directed material node graph for cyclic dependencies before shader compilation.
pub fn validate_graph_acyclic(edges: &[(u32, u32)]) -> Result<(), String> {
    let mut adj: HashMap<u32, Vec<u32>> = HashMap::new();
    let mut nodes: HashSet<u32> = HashSet::new();
    for &(u, v) in edges {
        adj.entry(u).or_default().push(v);
        nodes.insert(u);
        nodes.insert(v);
    }
    fn dfs(
        u: u32,
        adj: &HashMap<u32, Vec<u32>>,
        visiting: &mut HashSet<u32>,
        visited: &mut HashSet<u32>,
    ) -> Result<(), String> {
        if visiting.contains(&u) {
            return Err(format!("cyclic material graph dependency at node {u}"));
        }
        if visited.contains(&u) {
            return Ok(());
        }
        visiting.insert(u);
        if let Some(nexts) = adj.get(&u) {
            for &v in nexts {
                dfs(v, adj, visiting, visited)?;
            }
        }
        visiting.remove(&u);
        visited.insert(u);
        Ok(())
    }
    let mut visiting = HashSet::new();
    let mut visited = HashSet::new();
    for &n in &nodes {
        dfs(n, &adj, &mut visiting, &mut visited)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_reactive_asphalt_wet_and_ice_and_cycle_validation() {
        let asphalt = UnifiedMaterialAsset::preset(SurfaceKind::Asphalt);
        let dry = asphalt.resolve_dynamic(&SurfaceDynamicState::default());
        let wet = asphalt.resolve_dynamic(&SurfaceDynamicState {
            wetness: 1.0,
            puddle_depth_m: 0.015,
            ..Default::default()
        });
        let icy = asphalt.resolve_dynamic(&SurfaceDynamicState {
            ice_layer: 1.0,
            ..Default::default()
        });
        assert!(wet.roughness < dry.roughness * 0.4);
        assert!(wet.dynamic_friction < dry.dynamic_friction);
        assert!(icy.dynamic_friction < 0.10);

        let ron = asphalt.to_ron_string().unwrap();
        let rt = UnifiedMaterialAsset::from_ron_str(&ron).unwrap();
        assert_eq!(rt.id, asphalt.id);

        assert!(validate_graph_acyclic(&[(1, 2), (2, 3)]).is_ok());
        assert!(validate_graph_acyclic(&[(1, 2), (2, 3), (3, 1)]).is_err());
    }
}
