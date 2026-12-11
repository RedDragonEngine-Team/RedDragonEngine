//! Spatial Acoustic Rooms, Dynamic Portals, Material-Dependent Audio Dispatch,
//! Multi-Listener Mixing, and High-Scale Voice Virtualization (thousands of logical sources).

use engine_core::surface_material::{SurfaceDynamicState, SurfaceKind, UnifiedMaterialAsset};
use glam::Vec3;
use serde::{Deserialize, Serialize};

/// 13 environmental acoustic presets with reverberation (RT60), early reflections, and low-pass cutoff.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AcousticEnvironmentPreset {
    Room,
    Corridor,
    Tunnel,
    Gallery,
    Cave,
    Church,
    Warehouse,
    Street,
    Plaza,
    Forest,
    VehicleCabin,
    OpenAir,
    Underwater,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ReverbParams {
    /// Reverberation decay time (RT60) in seconds.
    pub rt60_s: f32,
    pub wet_gain: f32,
    pub early_reflection_gain: f32,
    pub low_pass_hz: f32,
}

impl AcousticEnvironmentPreset {
    pub fn reverb_params(&self) -> ReverbParams {
        match self {
            Self::Room => ReverbParams {
                rt60_s: 0.65,
                wet_gain: 0.28,
                early_reflection_gain: 0.40,
                low_pass_hz: 14_000.0,
            },
            Self::Corridor => ReverbParams {
                rt60_s: 1.15,
                wet_gain: 0.42,
                early_reflection_gain: 0.55,
                low_pass_hz: 12_500.0,
            },
            Self::Tunnel => ReverbParams {
                rt60_s: 2.80,
                wet_gain: 0.68,
                early_reflection_gain: 0.65,
                low_pass_hz: 9_500.0,
            },
            Self::Gallery => ReverbParams {
                rt60_s: 2.10,
                wet_gain: 0.55,
                early_reflection_gain: 0.50,
                low_pass_hz: 13_000.0,
            },
            Self::Cave => ReverbParams {
                rt60_s: 3.40,
                wet_gain: 0.72,
                early_reflection_gain: 0.60,
                low_pass_hz: 8_000.0,
            },
            Self::Church => ReverbParams {
                rt60_s: 4.50,
                wet_gain: 0.78,
                early_reflection_gain: 0.45,
                low_pass_hz: 11_000.0,
            },
            Self::Warehouse => ReverbParams {
                rt60_s: 2.40,
                wet_gain: 0.60,
                early_reflection_gain: 0.52,
                low_pass_hz: 12_000.0,
            },
            Self::Street => ReverbParams {
                rt60_s: 0.85,
                wet_gain: 0.22,
                early_reflection_gain: 0.30,
                low_pass_hz: 16_000.0,
            },
            Self::Plaza => ReverbParams {
                rt60_s: 1.10,
                wet_gain: 0.25,
                early_reflection_gain: 0.24,
                low_pass_hz: 16_500.0,
            },
            Self::Forest => ReverbParams {
                rt60_s: 0.50,
                wet_gain: 0.16,
                early_reflection_gain: 0.18,
                low_pass_hz: 13_500.0,
            },
            Self::VehicleCabin => ReverbParams {
                rt60_s: 0.22,
                wet_gain: 0.18,
                early_reflection_gain: 0.48,
                low_pass_hz: 11_500.0,
            },
            Self::OpenAir => ReverbParams {
                rt60_s: 0.18,
                wet_gain: 0.06,
                early_reflection_gain: 0.08,
                low_pass_hz: 20_000.0,
            },
            Self::Underwater => ReverbParams {
                rt60_s: 1.60,
                wet_gain: 0.70,
                early_reflection_gain: 0.30,
                low_pass_hz: 950.0,
            },
        }
    }
}

/// Spatial acoustic room volume.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AcousticRoom {
    pub id: u32,
    pub name: String,
    pub preset: AcousticEnvironmentPreset,
    pub min: Vec3,
    pub max: Vec3,
    pub wall_material: SurfaceKind,
}

impl AcousticRoom {
    pub fn contains(&self, p: Vec3) -> bool {
        p.x >= self.min.x
            && p.x <= self.max.x
            && p.y >= self.min.y
            && p.y <= self.max.y
            && p.z >= self.min.z
            && p.z <= self.max.z
    }
}

/// Dynamic acoustic portal (door, window, vent) connecting two rooms (or indoor <-> outdoor).
/// Opening a door or shattering a window updates `openness` immediately without scene rebuild.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AcousticPortal {
    pub id: u32,
    pub name: String,
    pub room_a: u32,
    pub room_b: u32,
    pub position: Vec3,
    /// `0.0` = sealed/closed (attenuated by `barrier_material`), `1.0` = wide open or shattered.
    pub openness: f32,
    pub barrier_material: SurfaceKind,
}

/// Result of spatial acoustic propagation between a sound source and listener.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AcousticPropagationResult {
    pub distance_m: f32,
    pub attenuation_gain: f32,
    pub occlusion_db: f32,
    pub low_pass_hz: f32,
    pub doppler_pitch: f32,
    pub stereo_pan: f32,
    pub reverb: ReverbParams,
}

/// World-level spatial acoustic scene with rooms, dynamic portals, and material transmission.
#[derive(Debug, Clone, Default)]
pub struct AcousticWorld {
    pub rooms: Vec<AcousticRoom>,
    pub portals: Vec<AcousticPortal>,
}

impl AcousticWorld {
    pub fn room_at(&self, pos: Vec3) -> Option<&AcousticRoom> {
        self.rooms.iter().find(|r| r.contains(pos))
    }

    pub fn set_portal_openness(&mut self, portal_id: u32, openness: f32) -> bool {
        if let Some(p) = self.portals.iter_mut().find(|p| p.id == portal_id) {
            p.openness = openness.clamp(0.0, 1.0);
            true
        } else {
            false
        }
    }

    /// Evaluate distance attenuation, Doppler pitch shift, stereo/HRTF pan, room reverb,
    /// and portal/material transmission between source and listener.
    #[allow(clippy::too_many_arguments)]
    pub fn evaluate_propagation(
        &self,
        source_pos: Vec3,
        source_vel: Vec3,
        listener_pos: Vec3,
        listener_right: Vec3,
        listener_vel: Vec3,
        max_distance_m: f32,
    ) -> AcousticPropagationResult {
        let to_src = source_pos - listener_pos;
        let dist = to_src.length().max(0.05);
        let dir = to_src / dist;

        // Smooth inverse-distance rolloff clamped at max_distance_m.
        let dist_gain = if dist >= max_distance_m {
            0.0
        } else {
            (1.0 / (1.0 + 0.18 * dist)) * (1.0 - (dist / max_distance_m).powi(2)).max(0.0)
        };

        // Physical Doppler shift (speed of sound = 343 m/s), clamped to avoid extreme artifacts.
        let v_rel = (listener_vel - source_vel).dot(dir);
        let doppler_pitch = ((343.0 + v_rel) / 343.0).clamp(0.5, 2.0);
        let stereo_pan = dir.dot(listener_right.normalize_or_zero()).clamp(-1.0, 1.0);

        let src_room = self.room_at(source_pos);
        let dst_room = self.room_at(listener_pos);
        let reverb = dst_room
            .map(|r| r.preset.reverb_params())
            .unwrap_or_else(|| AcousticEnvironmentPreset::OpenAir.reverb_params());

        let (occlusion_db, lp_hz) = match (src_room.map(|r| r.id), dst_room.map(|r| r.id)) {
            (a, b) if a == b => (0.0, reverb.low_pass_hz),
            (a, b) => {
                // Look for a portal connecting room A and room B (0 represents OpenAir).
                let ra = a.unwrap_or(0);
                let rb = b.unwrap_or(0);
                if let Some(portal) = self.portals.iter().find(|p| {
                    (p.room_a == ra && p.room_b == rb) || (p.room_a == rb && p.room_b == ra)
                }) {
                    let mat = UnifiedMaterialAsset::preset(portal.barrier_material);
                    let closed_loss = mat.acoustics.transmission_loss_db;
                    let loss_db = closed_loss * (1.0 - portal.openness.clamp(0.0, 1.0));
                    let lp = (18_000.0 - loss_db * 320.0).clamp(600.0, 20_000.0);
                    (loss_db, lp)
                } else {
                    // Solid dividing wall without portal -> strong concrete attenuation.
                    let mat_kind = src_room
                        .or(dst_room)
                        .map(|r| r.wall_material)
                        .unwrap_or(SurfaceKind::Concrete);
                    let loss_db = UnifiedMaterialAsset::preset(mat_kind)
                        .acoustics
                        .transmission_loss_db;
                    (loss_db, (16_000.0 - loss_db * 260.0).clamp(450.0, 18_000.0))
                }
            }
        };

        let trans_linear = 10.0_f32.powf(-occlusion_db / 20.0);
        AcousticPropagationResult {
            distance_m: dist,
            attenuation_gain: (dist_gain * trans_linear).clamp(0.0, 1.0),
            occlusion_db,
            low_pass_hz: lp_hz.min(reverb.low_pass_hz),
            doppler_pitch,
            stereo_pan,
            reverb,
        }
    }

    /// Evaluates propagation with Acoustic LOD + budget caching so distant sources skip full portal/material lookups (§6).
    #[allow(clippy::too_many_arguments)]
    pub fn evaluate_propagation_cached(
        &self,
        source_id: u64,
        source_pos: Vec3,
        source_vel: Vec3,
        listener_pos: Vec3,
        listener_right: Vec3,
        listener_vel: Vec3,
        max_distance_m: f32,
        underwater: bool,
        frame_index: u64,
        cache: &mut AcousticBudgetCache,
    ) -> AcousticPropagationResult {
        let dist = source_pos.distance(listener_pos);
        let tier = AcousticLodTier::from_distance(dist, max_distance_m);
        let refresh_interval = match tier {
            AcousticLodTier::Full => 1,
            AcousticLodTier::PortalCached => 4,
            AcousticLodTier::DistanceOnly => 12,
            AcousticLodTier::Virtualized => 30,
        };
        if let Some(entry) = cache.entries.get(&source_id) {
            if frame_index.saturating_sub(entry.last_frame) < refresh_interval {
                return entry.result.clone();
            }
        }
        let mut res =
            if tier == AcousticLodTier::DistanceOnly || tier == AcousticLodTier::Virtualized {
                let dist_gain = if dist >= max_distance_m {
                    0.0
                } else {
                    (1.0 / (1.0 + 0.18 * dist)) * (1.0 - (dist / max_distance_m).powi(2)).max(0.0)
                };
                AcousticPropagationResult {
                    distance_m: dist.max(0.05),
                    attenuation_gain: dist_gain,
                    occlusion_db: 0.0,
                    low_pass_hz: (16_000.0
                        * (1.0 - (dist / max_distance_m.max(1.0)).clamp(0.0, 1.0) * 0.7))
                        .max(500.0),
                    doppler_pitch: 1.0,
                    stereo_pan: (source_pos - listener_pos)
                        .normalize_or_zero()
                        .dot(listener_right.normalize_or_zero())
                        .clamp(-1.0, 1.0),
                    reverb: AcousticEnvironmentPreset::OpenAir.reverb_params(),
                }
            } else {
                self.evaluate_propagation(
                    source_pos,
                    source_vel,
                    listener_pos,
                    listener_right,
                    listener_vel,
                    max_distance_m,
                )
            };
        if underwater {
            res.low_pass_hz = res.low_pass_hz.min(680.0);
            res.reverb = AcousticEnvironmentPreset::Underwater.reverb_params();
        }
        cache.entries.insert(
            source_id,
            CachedAcousticEntry {
                last_frame: frame_index,
                tier,
                result: res.clone(),
            },
        );
        res
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AcousticLodTier {
    Full,
    PortalCached,
    DistanceOnly,
    Virtualized,
}

impl AcousticLodTier {
    pub fn from_distance(dist: f32, max_distance: f32) -> Self {
        let ratio = dist / max_distance.max(1.0);
        if ratio < 0.35 {
            Self::Full
        } else if ratio < 0.65 {
            Self::PortalCached
        } else if ratio < 1.0 {
            Self::DistanceOnly
        } else {
            Self::Virtualized
        }
    }
}

#[derive(Debug, Clone)]
pub struct CachedAcousticEntry {
    pub last_frame: u64,
    pub tier: AcousticLodTier,
    pub result: AcousticPropagationResult,
}

#[derive(Debug, Default, Clone)]
pub struct AcousticBudgetCache {
    pub entries: std::collections::HashMap<u64, CachedAcousticEntry>,
}

/// Material-pair sound interaction categories.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AcousticInteractionKind {
    Footstep,
    Impact,
    SlideScrape,
    Roll,
    Fracture,
    DebrisFall,
}

/// Resolved procedural/sample audio cue parameters produced from material pair + physics energy + weather.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MaterialAudioCue {
    pub cue_id: String,
    pub gain: f32,
    pub pitch: f32,
    pub low_pass_hz: f32,
    pub splash_layer_gain: f32,
}

/// Selects and modulates sound cues based on material pair, impact energy, surface wetness/snow, and deterministic variation.
pub fn resolve_material_audio(
    kind: AcousticInteractionKind,
    mat_a: SurfaceKind,
    mat_b: SurfaceKind,
    energy_j: f32,
    surface_state: &SurfaceDynamicState,
    variation_seed: u32,
) -> MaterialAudioCue {
    let a = UnifiedMaterialAsset::preset(mat_a);
    let b = UnifiedMaterialAsset::preset(mat_b);
    let base_pitch = (a.acoustics.pitch_resonance + b.acoustics.pitch_resonance) * 0.5;
    // Deterministic +/- 6% pitch micro-variation to prevent machine-gun repetition.
    let jitter = ((variation_seed
        .wrapping_mul(1664525)
        .wrapping_add(1013904223)
        % 120) as f32
        / 1000.0)
        - 0.06;
    let energy_gain = (energy_j.max(0.1).ln().max(0.0) / 8.5 + 0.25).clamp(0.1, 1.0);
    let snow_muffle = (surface_state.snow_depth_m / 0.1).clamp(0.0, 1.0);
    let wet_splash = surface_state
        .wetness
        .max((surface_state.puddle_depth_m / 0.015).clamp(0.0, 1.0));

    let tag = if wet_splash > 0.45 && kind == AcousticInteractionKind::Footstep {
        "Wet"
    } else if snow_muffle > 0.35 {
        "Snow"
    } else {
        "Dry"
    };

    MaterialAudioCue {
        cue_id: format!("SFX_{kind:?}_{mat_a:?}_{mat_b:?}_{tag}"),
        gain: (energy_gain * (1.0 - 0.35 * snow_muffle)).clamp(0.05, 1.0),
        pitch: (base_pitch + jitter).clamp(0.5, 2.2),
        low_pass_hz: (18_000.0 - 11_000.0 * snow_muffle).clamp(1_500.0, 20_000.0),
        splash_layer_gain: wet_splash * energy_gain,
    }
}

/// Logical sound emitter managed by `VoiceVirtualizer`.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct LogicalAudioSource {
    pub id: u32,
    pub position: Vec3,
    pub base_priority: f32,
    pub max_distance_m: f32,
    pub looping: bool,
}

/// High-scale Audio Virtualizer: selects top-N physical voices out of thousands of logical sources.
#[derive(Debug, Clone)]
pub struct VoiceVirtualizer {
    pub max_physical_voices: usize,
    pub sources: Vec<LogicalAudioSource>,
}

impl VoiceVirtualizer {
    pub fn new(max_physical_voices: usize) -> Self {
        Self {
            max_physical_voices: max_physical_voices.max(1),
            sources: Vec::new(),
        }
    }

    /// Evaluate all logical sources against `listener_pos` and return the top `max_physical_voices`
    /// `(source_id, relevance_score)` sorted descending. Culled/virtualized sources cost zero DSP voices.
    pub fn select_active_voices(&self, listener_pos: Vec3) -> Vec<(u32, f32)> {
        let mut scored: Vec<(u32, f32)> = self
            .sources
            .iter()
            .filter_map(|s| {
                let d2 = s.position.distance_squared(listener_pos);
                let max_d2 = s.max_distance_m * s.max_distance_m;
                if d2 >= max_d2 {
                    return None;
                }
                let dist = d2.sqrt();
                let atten = 1.0 - (dist / s.max_distance_m.max(0.1));
                Some((s.id, s.base_priority * atten * atten))
            })
            .collect();

        if scored.len() > self.max_physical_voices {
            scored.select_nth_unstable_by(self.max_physical_voices, |a, b| b.1.total_cmp(&a.1));
            scored.truncate(self.max_physical_voices);
        }
        scored.sort_by(|a, b| b.1.total_cmp(&a.1));
        scored
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_portal_window_break_changes_sound_propagation_and_virtualization() {
        let mut world = AcousticWorld::default();
        world.rooms.push(AcousticRoom {
            id: 1,
            name: "LivingRoom".into(),
            preset: AcousticEnvironmentPreset::Room,
            min: Vec3::new(-5.0, 0.0, -5.0),
            max: Vec3::new(5.0, 4.0, 5.0),
            wall_material: SurfaceKind::Concrete,
        });
        world.portals.push(AcousticPortal {
            id: 10,
            name: "FrontWindow".into(),
            room_a: 1,
            room_b: 0, // OpenAir
            position: Vec3::new(5.0, 1.5, 0.0),
            openness: 0.0,
            barrier_material: SurfaceKind::Glass,
        });

        let closed = world.evaluate_propagation(
            Vec3::new(10.0, 1.5, 0.0),
            Vec3::ZERO,
            Vec3::new(0.0, 1.5, 0.0),
            Vec3::Z,
            Vec3::ZERO,
            50.0,
        );
        assert!(closed.occlusion_db > 20.0);

        // Shatter window -> openness = 1.0 -> occlusion drops to 0 dB immediately!
        assert!(world.set_portal_openness(10, 1.0));
        let broken = world.evaluate_propagation(
            Vec3::new(10.0, 1.5, 0.0),
            Vec3::ZERO,
            Vec3::new(0.0, 1.5, 0.0),
            Vec3::Z,
            Vec3::ZERO,
            50.0,
        );
        assert_eq!(broken.occlusion_db, 0.0);
        assert!(broken.attenuation_gain > closed.attenuation_gain * 5.0);

        // Material audio: wet asphalt footstep activates splash layer
        let cue = resolve_material_audio(
            AcousticInteractionKind::Footstep,
            SurfaceKind::Plastic,
            SurfaceKind::Asphalt,
            18.0,
            &SurfaceDynamicState {
                wetness: 0.9,
                ..Default::default()
            },
            7,
        );
        assert!(cue.cue_id.contains("Wet"));
        assert!(cue.splash_layer_gain > 0.2);

        // Virtualizer caps 2,000 logical sources to 32 active physical voices
        let mut virt = VoiceVirtualizer::new(32);
        for i in 0..2_000 {
            virt.sources.push(LogicalAudioSource {
                id: i,
                position: Vec3::new((i % 50) as f32 * 2.0, 0.0, (i / 50) as f32 * 2.0),
                base_priority: 1.0,
                max_distance_m: 80.0,
                looping: true,
            });
        }
        let active = virt.select_active_voices(Vec3::ZERO);
        assert_eq!(active.len(), 32);
    }
}
