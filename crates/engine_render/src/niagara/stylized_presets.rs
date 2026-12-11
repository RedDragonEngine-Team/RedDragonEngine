//! Stylized Anime/Energy VFX, Dual-Socket Weapon Trails, VFX Accessibility,
//! 20+ Official Parametric Presets & VFX Playground (`engine_render::niagara::stylized_presets`).
//!
//! Built strictly on top of `engine_render::niagara` (`soa_sim`, `budget`, `geometry_vfx`)
//! with zero hardcoded gameplay decisions (e.g. beam clash balance is strictly an external parameter).

use crate::niagara::budget::VfxPriority;
use engine_core::mesh::{MeshData, Vertex};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};
use std::f32::consts::TAU;

// ============================================================================
// 1. VFX ACCESSIBILITY CONTROLLER (§30)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VfxAccessibilitySettings {
    pub reduced_motion: bool,
    /// Disables stroboscopic flashes & caps HDR emissive bloom while keeping GameplayCritical cues readable.
    pub photosensitivity_safe_mode: bool,
    pub particle_density_scale: f32,
    pub max_emissive_multiplier: f32,
    pub screen_shake_scale: f32,
    pub other_players_vfx_opacity: f32,
}

impl Default for VfxAccessibilitySettings {
    fn default() -> Self {
        Self {
            reduced_motion: false,
            photosensitivity_safe_mode: false,
            particle_density_scale: 1.0,
            max_emissive_multiplier: 10.0,
            screen_shake_scale: 1.0,
            other_players_vfx_opacity: 1.0,
        }
    }
}

impl VfxAccessibilitySettings {
    pub fn photosensitivity_preset() -> Self {
        Self {
            reduced_motion: true,
            photosensitivity_safe_mode: true,
            particle_density_scale: 0.6,
            max_emissive_multiplier: 2.0,
            screen_shake_scale: 0.0,
            other_players_vfx_opacity: 0.5,
        }
    }

    /// Computes effective emission multiplier — never zeroes out `GameplayCritical` indicators (§30).
    pub fn effective_density(&self, priority: VfxPriority) -> f32 {
        let base = self.particle_density_scale.clamp(0.1, 1.0);
        if priority == VfxPriority::GameplayCritical {
            base.max(0.5)
        } else {
            base
        }
    }

    pub fn effective_emissive(&self, requested_emissive: f32) -> f32 {
        let cap = if self.photosensitivity_safe_mode {
            self.max_emissive_multiplier.min(2.0)
        } else {
            self.max_emissive_multiplier
        };
        requested_emissive.clamp(0.0, cap)
    }

    pub fn allow_impact_flash(&self) -> bool {
        !self.photosensitivity_safe_mode && !self.reduced_motion
    }
}

// ============================================================================
// 2. STYLIZED ANIME / ENERGY VFX: AURA, BEAM CLASH, AFTERIMAGES, DUAL-SOCKET TRAIL (§8, §11)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnergyAuraConfig {
    pub base_color: [f32; 4],
    pub core_color: [f32; 4],
    pub radius_m: f32,
    pub height_m: f32,
    pub layers: u32,
    pub pulse_hz: f32,
    pub intensity: f32,
    pub lift_ground_debris: bool,
    pub lightning_arcs: bool,
}

impl Default for EnergyAuraConfig {
    fn default() -> Self {
        Self {
            base_color: [1.0, 0.78, 0.15, 0.75],
            core_color: [1.0, 0.96, 0.72, 0.95],
            radius_m: 0.85,
            height_m: 2.1,
            layers: 3,
            pulse_hz: 4.5,
            intensity: 1.0,
            lift_ground_debris: true,
            lightning_arcs: true,
        }
    }
}

/// Generates a multi-layer procedural flame/aura cylinder shell around `origin` reacting to `time_s` & `intensity`.
pub fn generate_energy_aura_mesh(
    cfg: &EnergyAuraConfig,
    origin: Vec3,
    time_s: f32,
    access: &VfxAccessibilitySettings,
) -> MeshData {
    let layers = cfg.layers.clamp(1, 5);
    let segs = 16usize;
    let rings = 6usize;
    let mut vertices = Vec::with_capacity(layers as usize * (segs + 1) * (rings + 1));
    let mut indices = Vec::new();
    let pulse = if access.reduced_motion {
        1.0
    } else {
        1.0 + 0.08 * (time_s * cfg.pulse_hz * TAU).sin()
    };

    for l in 0..layers {
        let layer_t = l as f32 / layers.max(1) as f32;
        let base_idx = vertices.len() as u32;
        let r_scale =
            cfg.radius_m * (0.75 + 0.35 * layer_t) * pulse * cfg.intensity.clamp(0.2, 3.0);
        let h_scale = cfg.height_m * (0.9 + 0.25 * layer_t);
        for r in 0..=rings {
            let v = r as f32 / rings as f32;
            let taper = 1.0 - 0.55 * v * v;
            let y = v * h_scale;
            for s in 0..=segs {
                let u = s as f32 / segs as f32;
                let ang = u * TAU
                    + time_s * (1.2 + layer_t) * (if access.reduced_motion { 0.0 } else { 1.0 });
                let wave = 1.0 + 0.12 * (ang * 3.0 + v * 5.0 - time_s * 6.0).sin() * v;
                let rad = r_scale * taper * wave;
                let pos = origin + Vec3::new(ang.cos() * rad, y, ang.sin() * rad);
                let nrm = Vec3::new(ang.cos(), 0.2, ang.sin()).normalize_or_zero();
                vertices.push(Vertex {
                    position: pos.to_array(),
                    normal: nrm.to_array(),
                    uv: [u, v],
                    color: cfg.base_color,
                });
            }
        }
        let row = (segs + 1) as u32;
        for r in 0..rings as u32 {
            for s in 0..segs as u32 {
                let i0 = base_idx + r * row + s;
                let i1 = i0 + 1;
                let i2 = i0 + row;
                let i3 = i2 + 1;
                indices.extend_from_slice(&[i0, i2, i1, i1, i2, i3]);
            }
        }
    }

    let mut mesh = MeshData::cube(1.0);
    mesh.name = "VFX_EnergyAura".into();
    mesh.vertices = vertices;
    mesh.indices = indices;
    mesh.material_name = "M_VFX_EnergyAura".into();
    mesh.recalculate_bounds();
    mesh
}

/// Dynamic dual-socket weapon trail (e.g. sword base + tip sockets sweeping a smooth ribbon mesh §11).
#[derive(Debug, Clone)]
pub struct DualSocketWeaponTrail {
    pub max_samples: usize,
    pub lifetime_s: f32,
    pub color: [f32; 4],
    pub samples: VecDeque<(Vec3, Vec3, f32)>, // (socket_base, socket_tip, age_s)
}

impl DualSocketWeaponTrail {
    pub fn new(max_samples: usize, lifetime_s: f32) -> Self {
        Self {
            max_samples: max_samples.max(2),
            lifetime_s: lifetime_s.max(0.05),
            color: [0.3, 0.85, 1.0, 1.0],
            samples: VecDeque::with_capacity(max_samples),
        }
    }

    pub fn push_blade_sockets(&mut self, base: Vec3, tip: Vec3) {
        if self.samples.len() >= self.max_samples {
            self.samples.pop_back();
        }
        self.samples.push_front((base, tip, 0.0));
    }

    pub fn tick(&mut self, dt: f32) {
        for s in &mut self.samples {
            s.2 += dt;
        }
        while let Some(back) = self.samples.back() {
            if back.2 >= self.lifetime_s {
                self.samples.pop_back();
            } else {
                break;
            }
        }
    }

    pub fn build_mesh(&self) -> MeshData {
        let n = self.samples.len();
        let mut vertices = Vec::with_capacity(n * 2);
        let mut indices = Vec::with_capacity(n.saturating_sub(1) * 6);
        for (i, &(base, tip, _age)) in self.samples.iter().enumerate() {
            let u = if n > 1 {
                i as f32 / (n - 1) as f32
            } else {
                0.0
            };
            let normal = [0.0, 1.0, 0.0];
            vertices.push(Vertex {
                position: base.to_array(),
                normal,
                uv: [u, 0.0],
                color: [1.0, 1.0, 1.0, self.color[3]],
            });
            vertices.push(Vertex {
                position: tip.to_array(),
                normal,
                uv: [u, 1.0],
                color: self.color,
            });
            if i + 1 < n {
                let b = (i * 2) as u32;
                indices.extend_from_slice(&[b, b + 1, b + 2, b + 1, b + 3, b + 2]);
            }
        }
        let mut m = MeshData::cube(1.0);
        m.name = "VFX_DualSocketTrail".into();
        m.vertices = vertices;
        m.indices = indices;
        m.material_name = "M_VFX_SlashTrail".into();
        m.recalculate_bounds();
        m
    }
}

/// Time/distance-sampled anime afterimage/ghost trail for high-speed dash & flash-step (§8).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AfterimageSnapshot {
    pub position: [f32; 3],
    pub yaw_rad: f32,
    pub opacity: f32,
    pub tint: [f32; 3],
}

#[derive(Debug, Clone)]
pub struct AfterimageTrail {
    pub max_ghosts: usize,
    pub ghost_lifetime_s: f32,
    pub ghosts: VecDeque<(AfterimageSnapshot, f32)>,
}

impl AfterimageTrail {
    pub fn new(max_ghosts: usize, ghost_lifetime_s: f32) -> Self {
        Self {
            max_ghosts: max_ghosts.max(1),
            ghost_lifetime_s: ghost_lifetime_s.max(0.05),
            ghosts: VecDeque::with_capacity(max_ghosts),
        }
    }

    pub fn spawn_ghost(&mut self, pos: Vec3, yaw_rad: f32, tint: [f32; 3]) {
        if self.ghosts.len() >= self.max_ghosts {
            self.ghosts.pop_back();
        }
        self.ghosts.push_front((
            AfterimageSnapshot {
                position: pos.to_array(),
                yaw_rad,
                opacity: 0.85,
                tint,
            },
            0.0,
        ));
    }

    pub fn tick(&mut self, dt: f32) {
        for (snap, age) in &mut self.ghosts {
            *age += dt;
            snap.opacity = (1.0 - (*age / self.ghost_lifetime_s)).clamp(0.0, 1.0) * 0.85;
        }
        while let Some((_, age)) = self.ghosts.back() {
            if *age >= self.ghost_lifetime_s {
                self.ghosts.pop_back();
            } else {
                break;
            }
        }
    }
}

// ============================================================================
// 3. OFFICIAL PARAMETRIC VFX PRESET CATALOG (20+ PRESETS + VARIANTS) (§25, §31)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VfxCategory {
    AnimeEnergy,
    Elemental,
    Combat,
    EnvironmentalCinematic,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VfxEffectPreset {
    pub id: String,
    pub display_name: String,
    pub category: VfxCategory,
    pub priority: VfxPriority,
    pub base_preset_id: Option<String>,
    pub spawn_rate: f32,
    pub burst_count: u32,
    pub lifetime_s: f32,
    pub primary_color: [f32; 4],
    pub secondary_color: [f32; 4],
    pub emissive_strength: f32,
    pub has_beam: bool,
    pub has_trail: bool,
    pub has_aura_shell: bool,
    pub uses_gravity: bool,
    pub uses_vortex: bool,
    pub max_recursive_sub_spawns: u8, // Prevents infinite recursive spawns (§27, §34)
}

/// Official reusable VFX library covering Anime/Energy, Elemental, Combat & Environmental presets (§31).
#[derive(Debug, Clone)]
pub struct OfficialVfxLibrary {
    pub presets: BTreeMap<String, VfxEffectPreset>,
}

impl Default for OfficialVfxLibrary {
    fn default() -> Self {
        let mut presets = BTreeMap::new();
        let list = [
            // Anime & Energy
            (
                "VFX_Anime_EnergyAura",
                "Multi-Layer Energy Aura",
                VfxCategory::AnimeEnergy,
                VfxPriority::Player,
                120.0,
                0,
                1.2,
                [1.0, 0.8, 0.15, 0.9],
                [1.0, 0.98, 0.7, 0.0],
                6.0,
                false,
                false,
                true,
                false,
                true,
            ),
            (
                "VFX_Anime_PowerTransform",
                "Energy Transformation Burst",
                VfxCategory::AnimeEnergy,
                VfxPriority::GameplayCritical,
                240.0,
                180,
                2.0,
                [0.3, 0.85, 1.0, 1.0],
                [1.0, 1.0, 1.0, 0.0],
                8.0,
                false,
                false,
                true,
                false,
                true,
            ),
            (
                "VFX_Anime_ChargeSphere",
                "Chargeable Energy Sphere",
                VfxCategory::AnimeEnergy,
                VfxPriority::Player,
                90.0,
                40,
                1.5,
                [0.2, 0.7, 1.0, 1.0],
                [0.8, 0.95, 1.0, 0.0],
                7.0,
                false,
                true,
                true,
                false,
                true,
            ),
            (
                "VFX_Anime_MegaBeam",
                "Continuous Energy Beam",
                VfxCategory::AnimeEnergy,
                VfxPriority::GameplayCritical,
                300.0,
                100,
                1.8,
                [0.15, 0.75, 1.0, 1.0],
                [1.0, 1.0, 1.0, 0.0],
                9.0,
                true,
                true,
                false,
                false,
                false,
            ),
            (
                "VFX_Anime_BeamClash",
                "Dual Beam Clash Shockwave",
                VfxCategory::AnimeEnergy,
                VfxPriority::GameplayCritical,
                350.0,
                150,
                2.5,
                [1.0, 0.9, 0.3, 1.0],
                [0.2, 0.8, 1.0, 0.0],
                9.5,
                true,
                false,
                true,
                false,
                true,
            ),
            (
                "VFX_Anime_FlashStep",
                "Flash-Step Teleport & Afterimage",
                VfxCategory::AnimeEnergy,
                VfxPriority::Player,
                0.0,
                60,
                0.45,
                [0.6, 0.9, 1.0, 0.8],
                [0.1, 0.2, 0.8, 0.0],
                4.0,
                false,
                true,
                false,
                false,
                false,
            ),
            // Elemental
            (
                "VFX_Elem_StylizedFire",
                "Stylized Cel-Shaded Fire",
                VfxCategory::Elemental,
                VfxPriority::Near,
                80.0,
                0,
                1.1,
                [1.0, 0.45, 0.08, 0.95],
                [0.2, 0.05, 0.02, 0.0],
                5.0,
                false,
                false,
                false,
                false,
                false,
            ),
            (
                "VFX_Elem_TornadoVortex",
                "Wind Tornado Vortex",
                VfxCategory::Elemental,
                VfxPriority::Ambient,
                200.0,
                0,
                3.0,
                [0.75, 0.8, 0.85, 0.45],
                [0.5, 0.55, 0.6, 0.0],
                0.5,
                false,
                true,
                false,
                false,
                true,
            ),
            (
                "VFX_Elem_WaterVortex",
                "Water Splash & Vortex",
                VfxCategory::Elemental,
                VfxPriority::Near,
                150.0,
                80,
                1.4,
                [0.2, 0.65, 0.95, 0.8],
                [0.85, 0.95, 1.0, 0.0],
                1.2,
                false,
                true,
                false,
                true,
                true,
            ),
            (
                "VFX_Elem_IceBurst",
                "Crystalline Ice Shatter",
                VfxCategory::Elemental,
                VfxPriority::Near,
                0.0,
                120,
                1.3,
                [0.65, 0.92, 1.0, 0.95],
                [0.2, 0.5, 0.9, 0.0],
                3.0,
                false,
                false,
                false,
                true,
                false,
            ),
            (
                "VFX_Elem_LightningArc",
                "Procedural Branching Lightning",
                VfxCategory::Elemental,
                VfxPriority::GameplayCritical,
                40.0,
                30,
                0.35,
                [0.7, 0.88, 1.0, 1.0],
                [0.3, 0.4, 1.0, 0.0],
                8.5,
                true,
                false,
                false,
                false,
                false,
            ),
            (
                "VFX_Elem_PoisonCloud",
                "Toxic Poison Cloud",
                VfxCategory::Elemental,
                VfxPriority::Near,
                60.0,
                0,
                2.8,
                [0.25, 0.85, 0.2, 0.55],
                [0.1, 0.35, 0.08, 0.0],
                2.0,
                false,
                false,
                false,
                false,
                false,
            ),
            // Combat
            (
                "VFX_Combat_SwordSlash",
                "Dual-Socket Sword Arc",
                VfxCategory::Combat,
                VfxPriority::GameplayCritical,
                0.0,
                45,
                0.30,
                [0.95, 0.95, 1.0, 1.0],
                [0.25, 0.65, 1.0, 0.0],
                6.0,
                false,
                true,
                false,
                false,
                false,
            ),
            (
                "VFX_Combat_PunchImpact",
                "Stylized Punch Shockwave",
                VfxCategory::Combat,
                VfxPriority::GameplayCritical,
                0.0,
                80,
                0.40,
                [1.0, 0.85, 0.35, 1.0],
                [1.0, 0.3, 0.05, 0.0],
                7.0,
                false,
                false,
                false,
                true,
                false,
            ),
            (
                "VFX_Combat_MetalParry",
                "Metal Parry Sparks",
                VfxCategory::Combat,
                VfxPriority::GameplayCritical,
                0.0,
                95,
                0.55,
                [1.0, 0.88, 0.45, 1.0],
                [1.0, 0.4, 0.05, 0.0],
                8.0,
                false,
                true,
                false,
                true,
                false,
            ),
            (
                "VFX_Combat_MultiExplosion",
                "Multi-Stage Explosion & Shockwave",
                VfxCategory::Combat,
                VfxPriority::GameplayCritical,
                0.0,
                250,
                2.2,
                [1.0, 0.55, 0.1, 1.0],
                [0.12, 0.12, 0.12, 0.0],
                9.0,
                false,
                false,
                false,
                true,
                false,
            ),
            // Environmental & Cinematic
            (
                "VFX_Env_Rain",
                "Atmospheric Rain Sheet",
                VfxCategory::EnvironmentalCinematic,
                VfxPriority::Ambient,
                500.0,
                0,
                1.2,
                [0.7, 0.82, 0.95, 0.45],
                [0.6, 0.7, 0.8, 0.0],
                0.2,
                false,
                true,
                false,
                true,
                false,
            ),
            (
                "VFX_Env_Snow",
                "Drifting Snowflakes",
                VfxCategory::EnvironmentalCinematic,
                VfxPriority::Ambient,
                220.0,
                0,
                4.5,
                [0.95, 0.98, 1.0, 0.85],
                [0.85, 0.9, 1.0, 0.0],
                0.3,
                false,
                false,
                false,
                true,
                false,
            ),
            (
                "VFX_Env_WindLeaves",
                "Wind-Driven Autumn Leaves",
                VfxCategory::EnvironmentalCinematic,
                VfxPriority::Cosmetic,
                40.0,
                0,
                5.0,
                [0.85, 0.42, 0.12, 1.0],
                [0.55, 0.22, 0.08, 0.0],
                0.0,
                false,
                false,
                false,
                true,
                true,
            ),
            (
                "VFX_Env_DimensionalPortal",
                "Dimensional Energy Portal",
                VfxCategory::EnvironmentalCinematic,
                VfxPriority::Near,
                140.0,
                0,
                2.0,
                [0.55, 0.2, 1.0, 0.95],
                [0.1, 0.85, 1.0, 0.0],
                7.5,
                false,
                true,
                true,
                false,
                true,
            ),
        ];

        for (id, name, cat, prio, rate, burst, life, c1, c2, em, beam, trail, aura, grav, vortex) in
            list
        {
            presets.insert(
                id.to_string(),
                VfxEffectPreset {
                    id: id.into(),
                    display_name: name.into(),
                    category: cat,
                    priority: prio,
                    base_preset_id: None,
                    spawn_rate: rate,
                    burst_count: burst,
                    lifetime_s: life,
                    primary_color: c1,
                    secondary_color: c2,
                    emissive_strength: em,
                    has_beam: beam,
                    has_trail: trail,
                    has_aura_shell: aura,
                    uses_gravity: grav,
                    uses_vortex: vortex,
                    max_recursive_sub_spawns: 2,
                },
            );
        }
        Self { presets }
    }
}

impl OfficialVfxLibrary {
    /// Creates a parameterized variant inheriting from any base preset without duplicating engine code (§25).
    pub fn create_variant(
        &mut self,
        base_id: &str,
        new_id: impl Into<String>,
        new_name: impl Into<String>,
        new_color: [f32; 4],
        emissive_scale: f32,
    ) -> Result<&VfxEffectPreset, String> {
        let base = self
            .presets
            .get(base_id)
            .ok_or_else(|| format!("Base VFX preset '{}' not found", base_id))?
            .clone();
        let nid = new_id.into();
        let variant = VfxEffectPreset {
            id: nid.clone(),
            display_name: new_name.into(),
            base_preset_id: Some(base_id.to_string()),
            primary_color: new_color,
            emissive_strength: (base.emissive_strength * emissive_scale).clamp(0.0, 20.0),
            ..base
        };
        self.presets.insert(nid.clone(), variant);
        Ok(&self.presets[&nid])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::niagara::soa_sim::{FastRng, SoaParticleBuffer, VfxForceField};
    use std::time::Instant;

    #[test]
    fn test_stylized_anime_aura_weapon_trail_afterimages_and_accessibility() {
        let access_safe = VfxAccessibilitySettings::photosensitivity_preset();
        assert!(!access_safe.allow_impact_flash());
        assert!(access_safe.effective_emissive(9.0) <= 2.0);
        // GameplayCritical indicators remain readable even under reduced density
        assert!(access_safe.effective_density(VfxPriority::GameplayCritical) >= 0.5);

        let aura_mesh =
            generate_energy_aura_mesh(&EnergyAuraConfig::default(), Vec3::ZERO, 0.5, &access_safe);
        assert!(aura_mesh.vertices.len() > 100);
        assert!(aura_mesh.indices.len() > 200);

        let mut slash = DualSocketWeaponTrail::new(16, 0.35);
        for i in 0..8 {
            let t = i as f32 * 0.2;
            slash.push_blade_sockets(Vec3::new(t, 1.0, 0.0), Vec3::new(t, 2.2, 0.3));
        }
        let slash_mesh = slash.build_mesh();
        assert_eq!(slash_mesh.vertices.len(), 16);
        assert_eq!(slash_mesh.indices.len(), 7 * 6);

        let mut ghosts = AfterimageTrail::new(6, 0.4);
        ghosts.spawn_ghost(Vec3::ZERO, 0.0, [0.2, 0.8, 1.0]);
        ghosts.tick(0.2);
        assert_eq!(ghosts.ghosts.len(), 1);
        ghosts.tick(0.25);
        assert!(ghosts.ghosts.is_empty());
    }

    #[test]
    fn test_official_20_vfx_preset_library_and_variant_inheritance() {
        let mut lib = OfficialVfxLibrary::default();
        assert!(
            lib.presets.len() >= 20,
            "Library must contain >= 20 official presets"
        );
        let dark_aura = lib
            .create_variant(
                "VFX_Anime_EnergyAura",
                "VFX_Anime_DarkAura",
                "Dark Void Aura",
                [0.45, 0.05, 0.75, 0.95],
                1.2,
            )
            .unwrap();
        assert_eq!(
            dark_aura.base_preset_id.as_deref(),
            Some("VFX_Anime_EnergyAura")
        );
        assert!(dark_aura.has_aura_shell);
        assert!(dark_aura.uses_vortex);
    }

    fn step_burst(count: usize) -> (SoaParticleBuffer, f64) {
        let mut buf = SoaParticleBuffer::with_capacity(count);
        let mut rng = FastRng::new(0xCAFE_BABE);
        buf.spawn_burst(
            count,
            Vec3::Y,
            Vec3::splat(2.0),
            Vec3::new(0.0, 3.0, 0.0),
            2.5,
            0.15,
            &mut rng,
        );
        assert_eq!(buf.len(), count);

        let forces = vec![
            VfxForceField::Gravity(Vec3::new(0.0, -9.81, 0.0)),
            VfxForceField::Vortex {
                center: Vec3::ZERO,
                axis: Vec3::Y,
                strength: 6.0,
                pull: 1.0,
            },
            VfxForceField::PlaneBounce {
                plane_y: 0.0,
                restitution: 0.5,
                friction: 0.2,
            },
        ];

        let t0 = Instant::now();
        buf.step(1.0 / 60.0, &forces);
        let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
        (buf, elapsed_ms)
    }

    #[test]
    fn particle_forces_preserve_finite_state_for_entire_burst() {
        let (buf, _) = step_burst(100_000);
        assert_eq!(buf.len(), 100_000);
        for component in [
            &buf.pos_x, &buf.pos_y, &buf.pos_z, &buf.vel_x, &buf.vel_y, &buf.vel_z,
        ] {
            assert!(component.iter().all(|value| value.is_finite()));
        }
    }

    #[test]
    #[ignore = "Release timing benchmark; run separately with --ignored --test-threads=1 --nocapture"]
    fn benchmark_particle_forces() {
        for count in [1_000, 10_000] {
            let (_, elapsed_ms) = step_burst(count);
            println!("{count} particles: {elapsed_ms:.3} ms");
        }
        let (_, elapsed_ms) = step_burst(100_000);
        println!("100000 particles: {elapsed_ms:.3} ms");
        assert!(
            elapsed_ms < 80.0,
            "100k SoA particle step with Vortex + Floor collision exceeded 80ms: {:.2}ms",
            elapsed_ms
        );
    }
}
