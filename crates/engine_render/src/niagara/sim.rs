//! Unified High-Throughput SoA VFX Simulator, Object Pool (`AC_VFXController`),
//! Multi-Phase Composition Runner, Socket Attachment, Audio/Camera Cue Dispatcher,
//! Budget/LOD Coordinator & Dual-Pipeline (Alpha + Additive) Vulkan Geometry Builder
//! (`engine_render::niagara::sim`, §3, §7, §8, §9, §11, §12, §13, §15, §16, §19, §20, §21, §24).

use super::assets::{
    EmitterBlendMode, EmitterRenderTopology, ExportedParticleEvent, NiagaraDataInterface,
    NiagaraEmitterAsset, NiagaraModuleScript, NiagaraSystemAsset, NiagaraUserParams,
    ScalabilityTier, SurfaceVfxTable, VfxImpactEvent,
};
use super::budget::{ActiveEffectSlot, VfxBudgetManager, VfxLodPolicy, VfxLodTier, VfxPriority};
use super::geometry_vfx::{
    append_beam_segments, append_octahedron_mesh_particle, append_sdf_ring_or_magic_circle,
    generate_lightning_bolt, vfx_shader_mode, DecalBudgetManager, RibbonTrail, SurfaceDecal,
};
use super::preset_catalog::{
    build_complete_vfx_preset_catalog, resolve_surface_vfx_by_properties, SurfaceInteractionKind,
    VfxEffectComposition, VfxPresetDescriptor,
};
use super::soa_sim::{
    pack_rgba8, EmissionShape, FastRng, ParticleCollisionHit, SoaParticleBuffer,
    VfxCollisionStrategy, VfxForceField,
};
use super::stylized_presets::{AfterimageTrail, DualSocketWeaponTrail, VfxAccessibilitySettings};
use crate::gi::PointLight;
use engine_core::material::PhysicalSurfaceProperties;
use engine_core::mesh::{MeshData, Vertex};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::time::Instant;

/// Legacy compatibility struct re-exported by `niagara::mod`.
#[derive(Debug, Clone)]
pub struct SimParticle {
    pub position: Vec3,
    pub velocity: Vec3,
    pub age: f32,
    pub lifetime: f32,
    pub size_mul: f32,
    pub sub_uv_frame: u32,
}

/// Global environmental conditions reacted to dynamically by Fire, Smoke, Rain & Leaves (§7, §10, §11).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VfxEnvironmentState {
    pub wind_velocity: Vec3,
    pub rain_intensity_01: f32,
    pub ambient_temp_kelvin: f32,
    pub global_gravity: Vec3,
    pub floor_height_y: f32,
}

impl Default for VfxEnvironmentState {
    fn default() -> Self {
        Self {
            wind_velocity: Vec3::new(0.45, 0.0, 0.15),
            rain_intensity_01: 0.0,
            ambient_temp_kelvin: 293.15,
            global_gravity: Vec3::new(0.0, -9.81, 0.0),
            floor_height_y: 0.0,
        }
    }
}

/// Decoupled Attachment Target for linking effects to Entities, Bones, Weapons, Vehicles or World (§13).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub enum VfxAttachmentTarget {
    #[default]
    WorldFixed,
    EntitySocket {
        entity_name: String,
        socket_name: String,
        local_offset: Vec3,
    },
}

/// Synchronized Audio & Cinematographic Feedback Cues emitted by VFX stages (§16).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum VfxCinematicCue {
    Audio {
        sound_tag: String,
        world_pos: Vec3,
        volume: f32,
    },
    CameraShake {
        intensity: f32,
    },
    Hitstop {
        duration_s: f32,
    },
    SlowMotion {
        time_scale: f32,
        duration_s: f32,
    },
    ScreenFlash {
        color: [f32; 3],
        strength: f32,
    },
}

/// Generic Combat & Animation Events driving decoupled VFX triggers (§13).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CombatAnimVfxEvent {
    AttackStart,
    AttackActive,
    Hit,
    Block,
    Parry,
    Dodge,
    Landing,
    Death,
    SkillCharge,
    SkillRelease,
    Footstep,
    WeaponSwing,
}

#[derive(Debug, Clone)]
struct LiveSoaEmitterState {
    asset: NiagaraEmitterAsset,
    soa: SoaParticleBuffer,
    ribbon: RibbonTrail,
    forces_scratch: Vec<VfxForceField>,
    collisions_scratch: Vec<VfxCollisionStrategy>,
    spawn_accum: f32,
    burst_fired: bool,
    last_emitter_pos: Vec3,
}

/// Active or Pooled runtime instance of a `NiagaraSystemAsset`.
#[derive(Debug, Clone)]
pub struct NiagaraComponentInstance {
    pub id: u64,
    pub tag: String,
    pub system_name: String,
    pub world_pos: Vec3,
    pub direction: Vec3,
    pub scale: f32,
    pub params: NiagaraUserParams,
    pub priority: VfxPriority,
    pub lod_tier: VfxLodTier,
    pub attachment: VfxAttachmentTarget,
    pub active: bool,
    pub paused: bool,
    pub pooled: bool,
    pub looping: bool,
    pub elapsed: f32,
    pub duration: f32,
    pub max_cull_distance: f32,
    pub sub_spawn_depth: u8,
    pub frame_tick_counter: u32,
    emitters: Vec<LiveSoaEmitterState>,
}

impl NiagaraComponentInstance {
    pub fn particle_count(&self) -> usize {
        self.emitters.iter().map(|e| e.soa.len()).sum()
    }

    pub fn inject_stress_particles(&mut self, count: usize, seed: u32) {
        if let Some(em) = self.emitters.first_mut() {
            let mut buf = SoaParticleBuffer::with_capacity(count);
            let mut rng = FastRng::new(seed);
            buf.spawn_burst(
                count,
                self.world_pos,
                Vec3::new(8.0, 4.5, 8.0),
                Vec3::new(0.0, 1.5, 0.0),
                10.0,
                0.04,
                &mut rng,
            );
            em.soa = buf;
        }
    }

    pub fn emitter_count(&self) -> usize {
        self.emitters.len()
    }

    pub fn set_emitter_enabled(&mut self, emitter_name: &str, enabled: bool) -> bool {
        let mut hit = false;
        for em in &mut self.emitters {
            if em.asset.name == emitter_name {
                em.asset.enabled = enabled;
                hit = true;
            }
        }
        hit
    }

    pub fn trigger_manual_burst(&mut self, count_override: Option<u32>, rng: &mut FastRng) {
        for em in &mut self.emitters {
            if !em.asset.enabled {
                continue;
            }
            let c = count_override.unwrap_or_else(|| em.asset.burst_count.max(16)) as usize;
            let room = em.asset.max_particles.saturating_sub(em.soa.len());
            let to_spawn = c.min(room);
            if to_spawn > 0 {
                em.soa.spawn_shaped(
                    to_spawn,
                    self.world_pos,
                    &EmissionShape::Sphere {
                        radius: (self.params.radius * 0.28).max(0.03),
                        surface_only: false,
                    },
                    em.asset.initial_velocity * self.scale,
                    em.asset.velocity_spread * self.scale,
                    em.asset.lifetime,
                    em.asset.start_size * self.scale,
                    em.asset.temperature_kelvin,
                    self.params.intensity,
                    1.0,
                    pack_rgba8(em.asset.start_color),
                    rng,
                );
            }
        }
    }

    fn reset_from_asset(
        &mut self,
        asset: &NiagaraSystemAsset,
        pos: Vec3,
        scale: f32,
        params: NiagaraUserParams,
        priority: VfxPriority,
    ) {
        self.system_name = asset.name.clone();
        self.world_pos = if pos.is_finite() { pos } else { Vec3::ZERO };
        self.direction = Vec3::Z;
        self.scale = if scale.is_finite() {
            scale.clamp(0.05, 50.0)
        } else {
            1.0
        };
        self.params = params;
        self.priority = priority;
        self.lod_tier = VfxLodTier::High;
        self.attachment = VfxAttachmentTarget::WorldFixed;
        self.active = true;
        self.paused = false;
        self.pooled = false;
        self.looping = asset.looping;
        self.elapsed = 0.0;
        self.duration = asset.duration.max(0.05);
        self.max_cull_distance = asset.effect_type.max_cull_distance.max(5.0);
        self.sub_spawn_depth = 0;
        self.frame_tick_counter = 0;

        self.emitters.clear();
        for e in &asset.emitters {
            let mut ribbon = RibbonTrail::new(48, e.lifetime.max(0.15), 0.03);
            ribbon.start_color = e.start_color;
            ribbon.end_color = e.end_color;
            self.emitters.push(LiveSoaEmitterState {
                asset: e.clone(),
                soa: SoaParticleBuffer::with_capacity(e.max_particles.min(2048)),
                ribbon,
                forces_scratch: Vec::with_capacity(6),
                collisions_scratch: Vec::with_capacity(2),
                spawn_accum: 0.0,
                burst_fired: false,
                last_emitter_pos: self.world_pos,
            });
        }
    }
}

#[derive(Debug, Clone)]
pub struct ActiveCompositionInstance {
    pub id: u64,
    pub composition_id: String,
    pub world_pos: Vec3,
    pub scale: f32,
    pub elapsed_s: f32,
}

/// Central Real-Time VFX Runtime Manager (`VfxController`):
/// - Owns the 129-preset `NiagaraSystemAsset` library + `VfxPresetDescriptor` catalog + `VfxEffectComposition`s
/// - Simulates all emitters on cache-friendly parallel `SoaParticleBuffer`s
/// - Enforces `VfxBudgetManager`, 5-Tier `VfxLodPolicy`, `DecalBudgetManager` & `VfxAccessibilitySettings`
/// - Dispatches Blueprint `ExportedParticleEvent`s and `VfxCinematicCue`s (Audio, Shake, Hitstop, Flash)
/// - Emits separated Alpha & Order-Independent Additive Vulkan meshes + Dynamic PBR/GI Point Lights!
pub struct VfxController {
    pub library: HashMap<String, NiagaraSystemAsset>,
    project_assets: HashMap<String, (String, std::path::PathBuf)>,
    pub preset_catalog: BTreeMap<String, VfxPresetDescriptor>,
    pub compositions: HashMap<String, VfxEffectComposition>,
    pub active_compositions: Vec<ActiveCompositionInstance>,
    pub surface_table: SurfaceVfxTable,
    pub scalability: ScalabilityTier,
    pub environment: VfxEnvironmentState,
    pub budget: VfxBudgetManager,
    pub lod_policy: VfxLodPolicy,
    pub decals: DecalBudgetManager,
    pub accessibility: VfxAccessibilitySettings,
    pub weapon_trails: HashMap<String, DualSocketWeaponTrail>,
    pub afterimages: AfterimageTrail,
    pub instances: Vec<NiagaraComponentInstance>,
    pub exported_events: Vec<ExportedParticleEvent>,
    pub cinematic_cues: Vec<VfxCinematicCue>,
    pub finished_instance_ids: Vec<(u64, String)>,
    rng: FastRng,
    next_id: u64,
}

impl Default for VfxController {
    fn default() -> Self {
        let mut library = HashMap::with_capacity(140);
        for sys in NiagaraSystemAsset::default_library() {
            library.insert(sys.name.clone(), sys);
        }
        let (preset_catalog, full_systems) = build_complete_vfx_preset_catalog();
        for sys in full_systems {
            library.insert(sys.name.clone(), sys);
        }
        let mut compositions = HashMap::new();
        let blast = VfxEffectComposition::preset_cinematic_energy_blast();
        compositions.insert(blast.id.clone(), blast);

        Self {
            library,
            preset_catalog,
            compositions,
            ..Self::empty()
        }
    }
}

impl VfxController {
    /// Isolated controller for preview or simulation of explicitly supplied systems.
    pub fn empty() -> Self {
        Self {
            library: HashMap::new(),
            project_assets: HashMap::new(),
            preset_catalog: BTreeMap::new(),
            compositions: HashMap::new(),
            active_compositions: Vec::new(),
            surface_table: SurfaceVfxTable::default(),
            scalability: ScalabilityTier::High,
            environment: VfxEnvironmentState::default(),
            budget: VfxBudgetManager::default(),
            lod_policy: VfxLodPolicy::default(),
            decals: DecalBudgetManager::default(),
            accessibility: VfxAccessibilitySettings::default(),
            weapon_trails: HashMap::new(),
            afterimages: AfterimageTrail::new(12, 0.36),
            instances: Vec::new(),
            exported_events: Vec::new(),
            cinematic_cues: Vec::new(),
            finished_instance_ids: Vec::new(),
            rng: FastRng::new(0x517C_C1B7),
            next_id: 1,
        }
    }
}

impl VfxController {
    pub(super) fn register_project_system(
        &mut self,
        asset_id: String,
        asset: NiagaraSystemAsset,
        path: &std::path::Path,
    ) -> anyhow::Result<()> {
        anyhow::ensure!(
            !asset_id.trim().is_empty(),
            "missing Niagara asset identifier"
        );
        anyhow::ensure!(
            !self.project_assets.contains_key(&asset_id)
                && !self.project_assets.contains_key(&asset.name)
                && self.project_system_source(&asset.name).is_none()
                && (asset_id == asset.name || !self.library.contains_key(&asset_id)),
            "duplicate Niagara asset identifier or system name"
        );
        self.project_assets
            .insert(asset_id, (asset.name.clone(), path.to_owned()));
        self.library.insert(asset.name.clone(), asset);
        Ok(())
    }

    pub fn project_system_source(&self, system_name: &str) -> Option<(&str, &std::path::Path)> {
        self.project_assets.iter().find_map(|(id, (name, path))| {
            (name == system_name).then_some((id.as_str(), path.as_path()))
        })
    }

    pub fn active_instance_count(&self) -> usize {
        self.instances
            .iter()
            .filter(|i| i.active && !i.pooled)
            .count()
    }

    pub fn pooled_instance_count(&self) -> usize {
        self.instances.iter().filter(|i| i.pooled).count()
    }

    pub fn total_particles(&self) -> usize {
        self.instances
            .iter()
            .filter(|i| !i.pooled && i.active)
            .map(|i| i.particle_count())
            .sum()
    }

    /// Resolves live entity attachments before advancing particles.
    pub fn sync_entity_attachments(
        &mut self,
        world: &engine_core::world::World,
        mut socket_position: impl FnMut(&engine_core::world::Entity, &str) -> Option<Vec3>,
    ) {
        for instance in &mut self.instances {
            if instance.pooled || !instance.active {
                continue;
            }
            let VfxAttachmentTarget::EntitySocket {
                entity_name,
                socket_name,
                local_offset,
            } = &instance.attachment
            else {
                continue;
            };
            if let Some(entity) = world.find_by_name(entity_name) {
                let base =
                    socket_position(entity, socket_name).unwrap_or(entity.transform.position);
                instance.world_pos = base + entity.transform.rotation * *local_offset;
            }
        }
    }

    /// Cleanly destroys or detaches effects owned by a destroyed entity or scene unload (§24).
    pub fn cleanup_for_destroyed_entity(&mut self, entity_name: &str) {
        for inst in &mut self.instances {
            if let VfxAttachmentTarget::EntitySocket {
                entity_name: ref owner,
                ..
            } = inst.attachment
            {
                if owner == entity_name {
                    inst.active = false;
                    inst.pooled = true;
                    for em in &mut inst.emitters {
                        em.soa.clear();
                    }
                }
            }
        }
        self.weapon_trails.remove(entity_name);
    }

    pub fn clear_scene_effects(&mut self) {
        for inst in &mut self.instances {
            inst.active = false;
            inst.pooled = true;
            for em in &mut inst.emitters {
                em.soa.clear();
            }
        }
        self.active_compositions.clear();
        self.decals.decals.clear();
        self.weapon_trails.clear();
        self.afterimages.ghosts.clear();
        self.budget.slots.clear();
    }

    /// Spawns (or reuses from pool!) a `NiagaraSystemAsset` respecting `NiagaraEffectType` & `VfxBudgetManager`.
    pub fn spawn_system_at_location(
        &mut self,
        system_name: &str,
        location: Vec3,
        scale: f32,
        tag: impl Into<String>,
        override_params: Option<NiagaraUserParams>,
    ) -> Option<u64> {
        let system_name = self
            .project_assets
            .get(system_name)
            .map_or(system_name, |(name, _)| name.as_str());
        let asset = self.library.get(system_name)?.clone();
        let prio = self
            .preset_catalog
            .get(system_name)
            .map(|d| d.priority)
            .unwrap_or(VfxPriority::Near);
        let cat = self
            .preset_catalog
            .get(system_name)
            .map(|d| format!("{:?}", d.category))
            .unwrap_or_else(|| "General".into());

        let active_same = self
            .instances
            .iter()
            .filter(|i| !i.pooled && i.active && i.system_name == system_name)
            .count();
        if active_same >= asset.effect_type.max_active_instances {
            return None;
        }

        let est_particles: usize = asset
            .emitters
            .iter()
            .map(|e| (e.burst_count as usize).max((e.spawn_rate * e.lifetime.min(2.0)) as usize))
            .sum();
        let est_lights = asset
            .emitters
            .iter()
            .filter(|e| e.dynamic_light_intensity > 0.05)
            .count();

        let candidate_id = self
            .instances
            .iter()
            .find(|i| i.pooled)
            .map(|i| i.id)
            .unwrap_or(self.next_id);

        // Enforce centralized VfxBudgetManager admission (evicting lower-priority cosmetic effects if full!)
        let mut budget_slot = ActiveEffectSlot::simple(
            candidate_id,
            system_name,
            prio,
            est_particles.max(8),
            est_lights,
        );
        budget_slot.category = cat;
        budget_slot.emitter_count = asset.emitters.len();
        let evicted_ids = self.budget.admit(budget_slot)?;
        for ev_id in evicted_ids {
            if let Some(victim) = self.instances.iter_mut().find(|i| i.id == ev_id) {
                victim.active = false;
                victim.pooled = true;
                for em in &mut victim.emitters {
                    em.soa.clear();
                }
            }
        }

        let params = override_params.unwrap_or_else(|| asset.default_params.clone());
        let tag_s = tag.into();

        if let Some(slot) = self.instances.iter_mut().find(|i| i.pooled) {
            slot.tag = tag_s;
            slot.reset_from_asset(&asset, location, scale, params, prio);
            return Some(slot.id);
        }

        let id = self.next_id;
        self.next_id += 1;
        let mut inst = NiagaraComponentInstance {
            id,
            tag: tag_s,
            system_name: asset.name.clone(),
            world_pos: location,
            direction: Vec3::Z,
            scale,
            params: params.clone(),
            priority: prio,
            lod_tier: VfxLodTier::High,
            attachment: VfxAttachmentTarget::WorldFixed,
            active: true,
            paused: false,
            pooled: false,
            looping: asset.looping,
            elapsed: 0.0,
            duration: asset.duration,
            max_cull_distance: asset.effect_type.max_cull_distance,
            sub_spawn_depth: 0,
            frame_tick_counter: 0,
            emitters: Vec::new(),
        };
        inst.reset_from_asset(&asset, location, scale, params, prio);
        self.instances.push(inst);
        Some(id)
    }

    pub fn spawn_system_attached(
        &mut self,
        system_name: &str,
        entity_name: impl Into<String>,
        socket_name: impl Into<String>,
        local_offset: Vec3,
        world_pos: Vec3,
        scale: f32,
        tag: impl Into<String>,
    ) -> Option<u64> {
        let id = self.spawn_system_at_location(system_name, world_pos, scale, tag, None)?;
        if let Some(inst) = self.instances.iter_mut().find(|i| i.id == id) {
            inst.attachment = VfxAttachmentTarget::EntitySocket {
                entity_name: entity_name.into(),
                socket_name: socket_name.into(),
                local_offset,
            };
        }
        Some(id)
    }

    /// Starts a synchronized multi-phase `VfxEffectComposition` sequence (§9).
    pub fn spawn_composition(
        &mut self,
        composition_id: &str,
        world_pos: Vec3,
        scale: f32,
    ) -> Option<u64> {
        if !self.compositions.contains_key(composition_id) {
            return None;
        }
        let id = self.next_id;
        self.next_id += 1;
        self.active_compositions.push(ActiveCompositionInstance {
            id,
            composition_id: composition_id.into(),
            world_pos,
            scale,
            elapsed_s: 0.0,
        });
        // Trigger `t == 0.0` stages immediately
        self.advance_compositions(0.0, true);
        Some(id)
    }

    fn advance_compositions(&mut self, dt: f32, initial_zero_pass: bool) {
        let mut to_spawn: Vec<(String, Vec3, f32, f32, Option<String>, f32, f32)> = Vec::new();
        self.active_compositions.retain_mut(|ac| {
            let Some(comp) = self.compositions.get(&ac.composition_id) else {
                return false;
            };
            let prev = if initial_zero_pass && ac.elapsed_s == 0.0 {
                -0.001
            } else {
                ac.elapsed_s
            };
            let curr = if initial_zero_pass {
                0.001
            } else {
                ac.elapsed_s + dt
            };
            for stage in comp.triggered_stages(prev, curr) {
                to_spawn.push((
                    stage.system_id.clone(),
                    ac.world_pos,
                    ac.scale * stage.scale,
                    stage.intensity,
                    stage.audio_cue.clone(),
                    stage.camera_shake,
                    stage.hitstop_s,
                ));
            }
            if !initial_zero_pass {
                ac.elapsed_s = curr;
            }
            ac.elapsed_s < comp.total_duration_s
        });

        let shake_scale = self.accessibility.screen_shake_scale;
        for (sys_id, pos, sc, inten, audio, shake, hitstop) in to_spawn {
            let mut p = self
                .library
                .get(&sys_id)
                .map(|s| s.default_params.clone())
                .unwrap_or_default();
            p.intensity = self.accessibility.effective_emissive(inten);
            let _ = self.spawn_system_at_location(&sys_id, pos, sc, "CompositionStage", Some(p));
            if let Some(snd) = audio {
                self.cinematic_cues.push(VfxCinematicCue::Audio {
                    sound_tag: snd,
                    world_pos: pos,
                    volume: 0.9,
                });
            }
            if shake > 0.001 && shake_scale > 0.01 {
                self.cinematic_cues.push(VfxCinematicCue::CameraShake {
                    intensity: shake * shake_scale,
                });
            }
            if hitstop > 0.001 && !self.accessibility.reduced_motion {
                self.cinematic_cues.push(VfxCinematicCue::Hitstop {
                    duration_s: hitstop,
                });
            }
        }
    }

    /// `BPI_SurfaceReaction`: looks up `DT_SurfaceVFX` and spawns impact VFX + surface decal (§12).
    pub fn trigger_surface_impact(&mut self, ev: &VfxImpactEvent) -> Option<(u64, Option<String>)> {
        let row = self.surface_table.lookup(ev.surface)?.clone();
        let mut params = self
            .library
            .get(&row.system_name)
            .map(|s| s.default_params.clone())
            .unwrap_or_default();
        params.intensity = row.intensity * ev.intensity.max(0.1);
        params.impact_normal = ev.normal.normalize_or_zero();
        if let Some(c) = row.color_override {
            params.color = c;
        }
        if ev.intensity > 0.75 {
            self.decals.spawn(SurfaceDecal {
                position: ev.location,
                normal: ev.normal,
                size: (0.38 * ev.intensity).clamp(0.2, 1.8),
                material_tag: match row.audio_surface_hook.as_deref() {
                    Some("flesh") => "Blood".into(),
                    Some("water") => "WaterSplash".into(),
                    Some("rock") => "ConcreteCrack".into(),
                    _ => "Scorch".into(),
                },
                remaining_life_s: 8.0,
                fade_duration_s: 2.0,
            });
        }
        let id = self.spawn_system_at_location(
            &row.system_name,
            ev.location,
            row.scale,
            "SurfaceImpact",
            Some(params),
        )?;
        Some((id, row.audio_surface_hook))
    }

    /// Property-driven physical material VFX trigger (zero hardcoded material name switches §12!).
    pub fn trigger_material_interaction(
        &mut self,
        props: &PhysicalSurfaceProperties,
        interaction: SurfaceInteractionKind,
        location: Vec3,
        normal: Vec3,
        intensity: f32,
    ) -> Option<(u64, Option<String>)> {
        let row = resolve_surface_vfx_by_properties(props, interaction, intensity);
        let mut params = self
            .library
            .get(&row.system_name)
            .map(|s| s.default_params.clone())
            .unwrap_or_default();
        params.intensity = row.intensity * intensity.max(0.1);
        params.impact_normal = normal.normalize_or_zero();
        let id = self.spawn_system_at_location(
            &row.system_name,
            location,
            row.scale,
            "MaterialPropertyVfx",
            Some(params),
        )?;
        Some((id, row.audio_surface_hook))
    }

    /// Generic Combat/Animation Notify VFX dispatcher (§13).
    pub fn trigger_combat_anim_event(
        &mut self,
        ev: CombatAnimVfxEvent,
        world_pos: Vec3,
        direction: Vec3,
        intensity: f32,
    ) -> Option<u64> {
        let sys = match ev {
            CombatAnimVfxEvent::AttackStart | CombatAnimVfxEvent::WeaponSwing => {
                "NS_Anime_SwordTrail"
            }
            CombatAnimVfxEvent::AttackActive => "NS_Anime_SpeedLines",
            CombatAnimVfxEvent::Hit => "NS_Hit_Punch",
            CombatAnimVfxEvent::Block => "NS_Anime_EnergyShield",
            CombatAnimVfxEvent::Parry => "NS_Debris_MetalSparks",
            CombatAnimVfxEvent::Dodge => "NS_Anime_Teleport",
            CombatAnimVfxEvent::Landing => "NS_Hit_LandingDust",
            CombatAnimVfxEvent::Death => "NS_Anime_Dissolve",
            CombatAnimVfxEvent::SkillCharge => "NS_Anime_EnergyCharge",
            CombatAnimVfxEvent::SkillRelease => "NS_Anime_SpiritBlast",
            CombatAnimVfxEvent::Footstep => "NS_Smoke_Dust",
        };
        let id = self.spawn_system_at_location(
            sys,
            world_pos,
            intensity.clamp(0.5, 2.5),
            format!("Combat_{:?}", ev),
            None,
        )?;
        if let Some(inst) = self.instances.iter_mut().find(|i| i.id == id) {
            inst.direction = direction.normalize_or_zero();
        }
        Some(id)
    }

    /// Live Blueprint / Runtime parameter setters without recreating the effect (§14).
    pub fn set_user_param_float(&mut self, tag_or_sys: &str, param: &str, value: f32) {
        if !value.is_finite() {
            return;
        }
        for inst in &mut self.instances {
            if !inst.pooled && (inst.tag == tag_or_sys || inst.system_name == tag_or_sys) {
                match param {
                    "Intensity" | "User.Intensity" => {
                        inst.params.intensity = value.clamp(0.0, 20.0)
                    }
                    "Radius" | "User.Radius" => inst.params.radius = value.clamp(0.01, 50.0),
                    "SpawnRate" | "User.SpawnRate" => {
                        inst.params.spawn_rate_scale = value.clamp(0.0, 10.0)
                    }
                    "Scale" | "User.Scale" => inst.scale = value.clamp(0.05, 50.0),
                    other => {
                        inst.params.custom_floats.insert(other.into(), value);
                    }
                }
            }
        }
    }

    pub fn set_instance_color(&mut self, tag_or_sys: &str, rgba: [f32; 4]) {
        for inst in &mut self.instances {
            if !inst.pooled && (inst.tag == tag_or_sys || inst.system_name == tag_or_sys) {
                inst.params.color = rgba;
            }
        }
    }

    pub fn set_instance_direction(&mut self, tag_or_sys: &str, dir: Vec3) {
        let d = dir.normalize_or_zero();
        if d.length_squared() < 0.01 {
            return;
        }
        for inst in &mut self.instances {
            if !inst.pooled && (inst.tag == tag_or_sys || inst.system_name == tag_or_sys) {
                inst.direction = d;
            }
        }
    }

    pub fn set_instance_playback(
        &mut self,
        tag_or_sys: &str,
        play: bool,
        pause: bool,
        stop_destroy: bool,
    ) {
        for inst in &mut self.instances {
            if !inst.pooled && (inst.tag == tag_or_sys || inst.system_name == tag_or_sys) {
                if stop_destroy {
                    inst.active = false;
                    inst.pooled = true;
                    for em in &mut inst.emitters {
                        em.soa.clear();
                    }
                } else {
                    inst.active = play || inst.active;
                    inst.paused = pause;
                }
            }
        }
    }

    pub fn trigger_burst_on(&mut self, tag_or_sys: &str, count: Option<u32>) {
        let mut rng = self.rng;
        for inst in &mut self.instances {
            if !inst.pooled
                && inst.active
                && (inst.tag == tag_or_sys || inst.system_name == tag_or_sys)
            {
                inst.trigger_manual_burst(count, &mut rng);
            }
        }
        self.rng = rng;
    }

    pub fn set_emitter_enabled(&mut self, tag_or_sys: &str, emitter_name: &str, enabled: bool) {
        for inst in &mut self.instances {
            if !inst.pooled && (inst.tag == tag_or_sys || inst.system_name == tag_or_sys) {
                for em in &mut inst.emitters {
                    if emitter_name.is_empty()
                        || emitter_name == "*"
                        || em.asset.name == emitter_name
                    {
                        em.asset.enabled = enabled;
                    }
                }
            }
        }
    }

    pub fn attach_to_socket(
        &mut self,
        tag_or_sys: &str,
        entity_name: impl Into<String>,
        socket_name: impl Into<String>,
        local_offset: Vec3,
    ) {
        let ent = entity_name.into();
        let sock = socket_name.into();
        for inst in &mut self.instances {
            if !inst.pooled && (inst.tag == tag_or_sys || inst.system_name == tag_or_sys) {
                inst.attachment = VfxAttachmentTarget::EntitySocket {
                    entity_name: ent.clone(),
                    socket_name: sock.clone(),
                    local_offset,
                };
            }
        }
    }

    pub fn set_instance_quality(&mut self, tag_or_sys: &str, tier: ScalabilityTier) {
        if tag_or_sys.is_empty() || tag_or_sys == "*" || tag_or_sys.eq_ignore_ascii_case("global") {
            self.scalability = tier;
            return;
        }
        let mult = tier.spawn_multiplier();
        for inst in &mut self.instances {
            if !inst.pooled && (inst.tag == tag_or_sys || inst.system_name == tag_or_sys) {
                inst.params.spawn_rate_scale = mult;
            }
        }
    }

    pub fn set_instance_collision_enabled(
        &mut self,
        tag_or_sys: &str,
        enabled: bool,
        restitution: f32,
    ) {
        for inst in &mut self.instances {
            if !inst.pooled && (inst.tag == tag_or_sys || inst.system_name == tag_or_sys) {
                for em in &mut inst.emitters {
                    if enabled {
                        let has_col = em.asset.modules.iter().any(|m| {
                            matches!(m, NiagaraModuleScript::GroundCollisionBounce { .. })
                        });
                        if !has_col {
                            em.asset
                                .modules
                                .push(NiagaraModuleScript::GroundCollisionBounce {
                                    floor_y: 0.02,
                                    restitution: restitution.clamp(0.0, 0.98),
                                    export_to_bp: true,
                                });
                        }
                    } else {
                        em.asset.modules.retain(|m| {
                            !matches!(m, NiagaraModuleScript::GroundCollisionBounce { .. })
                        });
                    }
                }
            }
        }
    }

    pub fn set_instance_vector_field_turbulence(
        &mut self,
        tag_or_sys: &str,
        strength: f32,
        frequency: f32,
    ) {
        for inst in &mut self.instances {
            if !inst.pooled && (inst.tag == tag_or_sys || inst.system_name == tag_or_sys) {
                for em in &mut inst.emitters {
                    let mut updated = false;
                    for m in &mut em.asset.modules {
                        if let NiagaraModuleScript::CurlNoiseTurbulence {
                            strength: s,
                            frequency: f,
                        } = m
                        {
                            *s = strength.clamp(0.0, 50.0);
                            *f = frequency.clamp(0.05, 25.0);
                            updated = true;
                        }
                    }
                    if !updated && strength > 0.001 {
                        em.asset
                            .modules
                            .push(NiagaraModuleScript::CurlNoiseTurbulence {
                                strength: strength.clamp(0.0, 50.0),
                                frequency: frequency.clamp(0.05, 25.0),
                            });
                    }
                }
            }
        }
    }

    pub fn get_instance_status(&self, tag_or_sys: &str) -> (bool, usize, f32) {
        for inst in &self.instances {
            if !inst.pooled && (inst.tag == tag_or_sys || inst.system_name == tag_or_sys) {
                return (
                    inst.active && !inst.paused,
                    inst.particle_count(),
                    inst.elapsed,
                );
            }
        }
        (false, 0, 0.0)
    }

    /// Steps every active Niagara instance using `SoaParticleBuffer`, dynamic 5-tier LOD,
    /// environmental wind/rain reactivity, custom Module Scripts, and budget telemetry!
    pub fn update(&mut self, dt: f32, camera_pos: Vec3) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        let dt = dt.clamp(0.0, 0.1);
        let t_start = Instant::now();
        self.exported_events.clear();
        self.cinematic_cues.clear();
        self.finished_instance_ids.clear();

        self.advance_compositions(dt, false);
        self.decals.tick(dt);
        self.afterimages.tick(dt);
        for trail in self.weapon_trails.values_mut() {
            trail.tick(dt);
        }

        let tier_mul = self.scalability.spawn_multiplier();
        let pressure = self.budget.compute_pressure();
        let env = self.environment.clone();
        let access = self.accessibility.clone();
        let mut collisions_this_frame = 0usize;
        let mut hits_scratch = Vec::with_capacity(16);

        for inst in &mut self.instances {
            if inst.pooled || !inst.active || inst.paused {
                continue;
            }
            inst.elapsed += dt;
            inst.frame_tick_counter = inst.frame_tick_counter.wrapping_add(1);

            let dist = inst.world_pos.distance(camera_pos);
            let screen_cov = (inst.params.radius * inst.scale / dist.max(0.5)).clamp(0.0, 1.0);
            inst.lod_tier = self.lod_policy.select_full(
                dist,
                screen_cov,
                dist <= inst.max_cull_distance,
                pressure,
                inst.lod_tier,
                inst.priority,
            );
            let culled = inst.lod_tier == VfxLodTier::Culled || dist > inst.max_cull_distance;
            let substep_div = inst.lod_tier.sim_substep_divider();
            if substep_div > 1 && (inst.frame_tick_counter % substep_div) != 0 {
                continue;
            }
            let eff_dt = dt * substep_div as f32;

            let lod_mul = inst.lod_tier.spawn_rate_multiplier();
            let access_mul = access.effective_density(inst.priority);
            // Rain dampens fire emission slightly while boosting steam/smoke (§7)!
            let is_fire_sys =
                inst.system_name.contains("Fire") || inst.system_name.contains("Brazier");
            let rain_fire_damp = if is_fire_sys {
                (1.0 - env.rain_intensity_01 * 0.45).clamp(0.35, 1.0)
            } else {
                1.0
            };

            let inst_pos = inst.world_pos;
            let inst_scale = inst.scale;
            let inst_radius = inst.params.radius;
            let target_loc = inst.params.target_location;

            for (ei, em) in inst.emitters.iter_mut().enumerate() {
                if !em.asset.enabled {
                    continue;
                }
                if ei > 0 && !inst.lod_tier.allows_secondary_emitters() {
                    continue;
                }
                let spawn_scale = tier_mul
                    * lod_mul
                    * access_mul
                    * rain_fire_damp
                    * inst.params.spawn_rate_scale.max(0.0);

                // 1. Particle Spawn (Burst + Continuous + Motion-Interpolated Ribbon)
                if !culled && spawn_scale > 0.001 {
                    let shape = EmissionShape::Sphere {
                        radius: (inst_radius * 0.25).max(0.02),
                        surface_only: false,
                    };
                    let rgba8 = pack_rgba8(em.asset.start_color);
                    if !em.burst_fired && em.asset.burst_count > 0 {
                        em.burst_fired = true;
                        let count = ((em.asset.burst_count as f32) * spawn_scale)
                            .round()
                            .max(1.0) as usize;
                        let room = em.asset.max_particles.saturating_sub(em.soa.len());
                        em.soa.spawn_shaped(
                            count.min(room),
                            inst_pos,
                            &shape,
                            em.asset.initial_velocity * inst_scale,
                            em.asset.velocity_spread * inst_scale,
                            em.asset.lifetime,
                            em.asset.start_size * inst_scale,
                            em.asset.temperature_kelvin,
                            inst.params.intensity,
                            1.0,
                            rgba8,
                            &mut self.rng,
                        );
                    }
                    if em.asset.spawn_rate > 0.0 {
                        em.spawn_accum += em.asset.spawn_rate * spawn_scale * eff_dt;
                        let count = em.spawn_accum.floor() as usize;
                        if count > 0 {
                            em.spawn_accum -= count as f32;
                            let room = em.asset.max_particles.saturating_sub(em.soa.len());
                            em.soa.spawn_shaped(
                                count.min(room),
                                inst_pos,
                                &shape,
                                em.asset.initial_velocity * inst_scale,
                                em.asset.velocity_spread * inst_scale,
                                em.asset.lifetime,
                                em.asset.start_size * inst_scale,
                                em.asset.temperature_kelvin,
                                inst.params.intensity,
                                1.0,
                                rgba8,
                                &mut self.rng,
                            );
                        }
                    }
                    if em.asset.topology == EmitterRenderTopology::RibbonTrail {
                        em.ribbon
                            .push_sample(inst_pos, em.asset.start_size * inst_scale * 2.0);
                    }
                }
                em.ribbon.update(eff_dt);
                em.last_emitter_pos = inst_pos;

                if em.soa.is_empty() {
                    continue;
                }

                // 2. Assemble flat SoA force & collision slices (zero per-particle allocations!)
                em.forces_scratch.clear();
                em.collisions_scratch.clear();
                if em.asset.gravity.length_squared() > 1e-5 {
                    em.forces_scratch
                        .push(VfxForceField::Gravity(em.asset.gravity));
                }
                if em.asset.drag > 1e-4 || env.wind_velocity.length_squared() > 1e-4 {
                    let wind_factor = if is_fire_sys
                        || em.asset.role == super::assets::NiagaraEmitterRole::LightSubUvSmoke
                    {
                        1.0
                    } else {
                        0.25
                    };
                    em.forces_scratch.push(VfxForceField::Wind {
                        velocity: env.wind_velocity * wind_factor,
                        drag: em.asset.drag.max(0.05),
                    });
                }
                if em.asset.topology == EmitterRenderTopology::RealisticFire {
                    em.forces_scratch.push(VfxForceField::ThermalBuoyancy {
                        ambient_kelvin: env.ambient_temp_kelvin,
                        buoyancy_coeff: 0.85,
                        cooling_rate: 1.35 + env.rain_intensity_01 * 1.5,
                    });
                }

                let export_hook = em.asset.data_interfaces.iter().find_map(|di| match di {
                    NiagaraDataInterface::ExportParticleDataToBP {
                        hook_name,
                        max_events_per_frame,
                    } => Some((hook_name.clone(), *max_events_per_frame)),
                    _ => None,
                });
                let mut max_ev = 0usize;
                for m in &em.asset.modules {
                    match *m {
                        NiagaraModuleScript::CurlNoiseTurbulence {
                            strength,
                            frequency,
                        } => {
                            em.forces_scratch.push(VfxForceField::CurlTurbulence {
                                frequency,
                                strength,
                                seed: (inst.id as u32).wrapping_mul(7919),
                            });
                        }
                        NiagaraModuleScript::PointAttraction {
                            strength,
                            falloff_radius,
                        } => {
                            em.forces_scratch.push(VfxForceField::Radial {
                                center: target_loc,
                                strength: -strength,
                                radius: falloff_radius,
                            });
                        }
                        NiagaraModuleScript::GroundCollisionBounce {
                            floor_y,
                            restitution,
                            export_to_bp,
                        } if inst.lod_tier.allows_collisions() => {
                            em.collisions_scratch.push(VfxCollisionStrategy::Plane {
                                plane_y: floor_y.max(env.floor_height_y),
                                restitution,
                                friction: 0.18,
                            });
                            if export_to_bp {
                                if let Some((_, cap)) = export_hook {
                                    max_ev = cap;
                                }
                            }
                        }
                        _ => {}
                    }
                }

                hits_scratch.clear();
                em.soa.step_with_collisions(
                    eff_dt,
                    &em.forces_scratch,
                    &em.collisions_scratch,
                    max_ev,
                    &mut hits_scratch,
                );
                collisions_this_frame += hits_scratch.len();
                if let Some((ref hname, _)) = export_hook {
                    for hit in &hits_scratch {
                        let ParticleCollisionHit {
                            position, velocity, ..
                        } = *hit;
                        self.exported_events.push(ExportedParticleEvent {
                            hook_name: hname.clone(),
                            system_name: inst.system_name.clone(),
                            position,
                            velocity,
                        });
                    }
                }
            }

            if !inst.looping && inst.elapsed >= inst.duration && inst.particle_count() == 0 {
                self.finished_instance_ids
                    .push((inst.id, inst.system_name.clone()));
                inst.active = false;
                inst.pooled = true;
                self.budget.slots.retain(|s| s.id != inst.id);
            }
        }

        // Refresh Budget Manager live telemetry & progressive degradation (§21, §22)
        let cpu_ms = t_start.elapsed().as_secs_f32() * 1000.0;
        let mut active_part = 0usize;
        let mut active_em = 0usize;
        let mut active_eff = 0usize;
        let mut ram_b = 0usize;
        let mut lights_n = 0usize;
        for inst in &self.instances {
            if !inst.pooled && inst.active {
                let pc = inst.particle_count();
                active_part += pc;
                active_em += inst.emitters.len();
                active_eff += 1;
                for em in &inst.emitters {
                    ram_b += em.soa.estimated_ram_bytes();
                    if em.asset.dynamic_light_intensity > 0.05
                        && inst.lod_tier.allows_dynamic_lights()
                    {
                        lights_n += 1;
                    }
                }
                if let Some(slot) = self.budget.slots.iter_mut().find(|s| s.id == inst.id) {
                    slot.particle_count = pc;
                    slot.lod_tier = inst.lod_tier;
                }
            }
        }
        self.budget.telemetry.active_particles = active_part;
        self.budget.telemetry.active_emitters = active_em;
        self.budget.telemetry.active_effects = active_eff;
        self.budget.telemetry.cpu_sim_ms = cpu_ms;
        self.budget.telemetry.ram_bytes = ram_b;
        self.budget.telemetry.vram_bytes = active_part * 4 * std::mem::size_of::<Vertex>();
        self.budget.telemetry.collisions_resolved = collisions_this_frame;
        self.budget.telemetry.dynamic_lights_active = lights_n.min(self.budget.max_dynamic_lights);
        self.budget.telemetry.shader_cache_hits = super::graph::VfxCompilerCache::global()
            .hits
            .load(std::sync::atomic::Ordering::Relaxed);
        self.budget.telemetry.shader_cache_misses = super::graph::VfxCompilerCache::global()
            .misses
            .load(std::sync::atomic::Ordering::Relaxed);
        let _ = self.budget.apply_progressive_degradation();
    }

    /// Collects flickering/pulsing dynamic Vulkan PBR/GI point lights for active hero VFX (§7, §9, §15).
    pub fn collect_dynamic_lights(&self, time_s: f32) -> Vec<PointLight> {
        let mut out = Vec::new();
        for inst in &self.instances {
            if inst.pooled || !inst.active || !inst.lod_tier.allows_dynamic_lights() {
                continue;
            }
            for em in &inst.emitters {
                if !em.asset.enabled || em.asset.dynamic_light_intensity <= 0.05 {
                    continue;
                }
                let flicker = if em.asset.topology == EmitterRenderTopology::RealisticFire {
                    0.86 + 0.14 * (time_s * 13.7 + inst.id as f32).sin()
                } else {
                    1.0
                };
                let c = em.asset.start_color;
                out.push(PointLight {
                    position: inst.world_pos + Vec3::Y * (0.35 * inst.scale),
                    color: [
                        (c[0] * inst.params.color[0]).clamp(0.0, 1.5),
                        (c[1] * inst.params.color[1]).clamp(0.0, 1.5),
                        (c[2] * inst.params.color[2]).clamp(0.0, 1.5),
                    ],
                    intensity: self.accessibility.effective_emissive(
                        em.asset.dynamic_light_intensity * inst.params.intensity * flicker,
                    ),
                    radius: (3.2 * inst.scale + inst.params.radius * 2.5).clamp(1.5, 18.0),
                });
                if out.len() >= self.budget.max_dynamic_lights {
                    return out;
                }
            }
        }
        out
    }

    /// Appends separated **Alpha** (`pipeline_vfx_alpha`) and **Additive** (`pipeline_vfx_additive`)
    /// vertex/index streams across all 10 emitter topologies (Billboards, Realistic Fire, Streaks,
    /// Ribbons, Branched Electric Beams, 3D Mesh Particles, SDF Rings, Magic Circles, Speed-Lines & Decals!).
    pub fn append_alpha_and_additive_batches(
        &self,
        cam_pos: Vec3,
        cam_right: Vec3,
        cam_up: Vec3,
        alpha_verts: &mut Vec<Vertex>,
        alpha_idx: &mut Vec<u32>,
        add_verts: &mut Vec<Vertex>,
        add_idx: &mut Vec<u32>,
    ) {
        // 1. Bounded Surface Decals -> Alpha Batch
        self.decals.append_decal_quads(alpha_verts, alpha_idx);

        // 2. Dual-Socket Weapon Trails -> Additive Batch
        for trail in self.weapon_trails.values() {
            let m = trail.build_mesh();
            if !m.vertices.is_empty() {
                let base = add_verts.len() as u32;
                for mut v in m.vertices {
                    v.normal = [vfx_shader_mode::ANIME_RIBBON_SLASH, 1.0, 0.0];
                    add_verts.push(v);
                }
                add_idx.extend(m.indices.into_iter().map(|i| base + i));
            }
        }

        // 3. Active SoA Emitters
        for inst in &self.instances {
            if inst.pooled || !inst.active || inst.lod_tier == VfxLodTier::Culled {
                continue;
            }
            let intensity = self
                .accessibility
                .effective_emissive(inst.params.intensity.clamp(0.1, 8.0));

            for em in &inst.emitters {
                if !em.asset.enabled {
                    continue;
                }
                let (verts, indices) = match em.asset.blend_mode {
                    EmitterBlendMode::Alpha => (&mut *alpha_verts, &mut *alpha_idx),
                    EmitterBlendMode::Additive => (&mut *add_verts, &mut *add_idx),
                };

                if em.asset.topology == EmitterRenderTopology::RibbonTrail
                    && em.ribbon.nodes.len() >= 2
                {
                    em.ribbon.append_ribbon_geometry(cam_pos, verts, indices);
                }

                let stretch = em.asset.modules.iter().find_map(|m| match m {
                    NiagaraModuleScript::AlignToVelocity { stretch_factor } => {
                        Some(*stretch_factor)
                    }
                    _ => None,
                });

                let c0 = em.asset.start_color;
                let c1 = em.asset.end_color;
                let n = em.soa.len();

                for i in 0..n {
                    let pos = Vec3::new(em.soa.pos_x[i], em.soa.pos_y[i], em.soa.pos_z[i]);
                    let vel = Vec3::new(em.soa.vel_x[i], em.soa.vel_y[i], em.soa.vel_z[i]);
                    let t = (em.soa.age[i] / em.soa.lifetime[i].max(0.001)).clamp(0.0, 1.0);
                    let size = (em.asset.start_size
                        + (em.asset.end_size - em.asset.start_size) * t)
                        * inst.scale;
                    let color = [
                        ((c0[0] + (c1[0] - c0[0]) * t) * inst.params.color[0] * intensity).min(2.5),
                        ((c0[1] + (c1[1] - c0[1]) * t) * inst.params.color[1] * intensity).min(2.5),
                        ((c0[2] + (c1[2] - c0[2]) * t) * inst.params.color[2] * intensity).min(2.5),
                        (c0[3] + (c1[3] - c0[3]) * t) * inst.params.color[3],
                    ];

                    match em.asset.topology {
                        EmitterRenderTopology::MeshOctahedron => {
                            append_octahedron_mesh_particle(
                                pos,
                                size,
                                em.soa.rotation[i] + em.soa.age[i] * 3.5,
                                1.35,
                                color,
                                verts,
                                indices,
                            );
                        }
                        EmitterRenderTopology::SdfRing => {
                            append_sdf_ring_or_magic_circle(
                                pos,
                                inst.params.impact_normal,
                                size.max(0.1),
                                em.soa.rotation[i],
                                0.0,
                                color,
                                verts,
                                indices,
                            );
                        }
                        EmitterRenderTopology::SdfMagicCircle => {
                            append_sdf_ring_or_magic_circle(
                                pos,
                                inst.params.impact_normal,
                                size.max(0.25),
                                inst.elapsed * 0.9,
                                1.0,
                                color,
                                verts,
                                indices,
                            );
                        }
                        EmitterRenderTopology::ElectricBeam => {
                            let end = pos
                                + if vel.length_squared() > 0.25 {
                                    vel.normalize() * (size * 4.5).max(0.6)
                                } else {
                                    Vec3::Y * (size * 4.0).max(0.6)
                                };
                            let segs = generate_lightning_bolt(
                                pos,
                                end,
                                3,
                                size * 0.85,
                                0.22,
                                em.soa.seed[i].wrapping_add((inst.elapsed * 24.0) as u32),
                            );
                            append_beam_segments(&segs, cam_pos, color, verts, indices);
                        }
                        topo => {
                            let shader_id = match topo {
                                EmitterRenderTopology::RealisticFire => {
                                    vfx_shader_mode::REALISTIC_FIRE
                                }
                                EmitterRenderTopology::VelocityStreak => {
                                    vfx_shader_mode::SPARK_STREAK
                                }
                                EmitterRenderTopology::RibbonTrail => {
                                    vfx_shader_mode::ANIME_RIBBON_SLASH
                                }
                                EmitterRenderTopology::SurfaceDecal => {
                                    vfx_shader_mode::SURFACE_DECAL
                                }
                                EmitterRenderTopology::SpeedLineWedge => {
                                    vfx_shader_mode::SPEEDLINE_DISTORTION
                                }
                                _ => vfx_shader_mode::SOFT_VOLUMETRIC,
                            };
                            let vdir = vel.normalize_or_zero();
                            let (r, u) = if let Some(sf) = stretch
                                .or((topo == EmitterRenderTopology::VelocityStreak
                                    || topo == EmitterRenderTopology::SpeedLineWedge)
                                    .then_some(2.6))
                            {
                                if vdir.length_squared() > 0.05 {
                                    let to_cam = (cam_pos - pos).normalize_or_zero();
                                    let mut side = vdir.cross(to_cam);
                                    if side.length_squared() < 1e-4 {
                                        side = vdir.cross(cam_up);
                                    }
                                    let side = if side.length_squared() > 1e-4 {
                                        side.normalize()
                                    } else {
                                        cam_right
                                    };
                                    (side * size, vdir * (size * sf))
                                } else {
                                    (cam_right * size, cam_up * size)
                                }
                            } else {
                                (cam_right * size, cam_up * size)
                            };
                            let nrm = [
                                shader_id,
                                em.soa.temperature_k[i] * 0.001,
                                (em.soa.seed[i] & 255) as f32 / 255.0,
                            ];
                            let base = verts.len() as u32;
                            for (p_corner, uv) in [
                                (pos - r - u, [0.0, 1.0]),
                                (pos + r - u, [1.0, 1.0]),
                                (pos + r + u, [1.0, 0.0]),
                                (pos - r + u, [0.0, 0.0]),
                            ] {
                                verts.push(Vertex {
                                    position: p_corner.to_array(),
                                    normal: nrm,
                                    uv,
                                    color,
                                });
                            }
                            indices.extend_from_slice(&[
                                base,
                                base + 1,
                                base + 2,
                                base,
                                base + 2,
                                base + 3,
                            ]);
                        }
                    }
                }
            }
        }
    }

    /// Legacy unified billboard mesh helper (merges alpha + additive into one `MeshData`).
    pub fn append_billboards(
        &self,
        cam_right: Vec3,
        cam_up: Vec3,
        vertices: &mut Vec<Vertex>,
        indices: &mut Vec<u32>,
    ) {
        let mut add_v = Vec::new();
        let mut add_i = Vec::new();
        self.append_alpha_and_additive_batches(
            Vec3::new(0.0, 2.0, 6.0),
            cam_right,
            cam_up,
            vertices,
            indices,
            &mut add_v,
            &mut add_i,
        );
        let base = vertices.len() as u32;
        vertices.extend(add_v);
        indices.extend(add_i.into_iter().map(|i| base + i));
    }

    pub fn build_billboard_mesh(&self, cam_right: Vec3, cam_up: Vec3) -> MeshData {
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        self.append_billboards(cam_right, cam_up, &mut vertices, &mut indices);
        MeshData::new("NiagaraVfxBillboards", vertices, indices)
    }

    /// Builds separated `(alpha_mesh, additive_mesh)` directly for `pipeline_vfx_alpha` + `pipeline_vfx_additive`.
    pub fn build_dual_vfx_meshes(
        &self,
        cam_pos: Vec3,
        cam_right: Vec3,
        cam_up: Vec3,
    ) -> (MeshData, MeshData) {
        let mut alpha_v = Vec::new();
        let mut alpha_i = Vec::new();
        let mut add_v = Vec::new();
        let mut add_i = Vec::new();
        self.append_alpha_and_additive_batches(
            cam_pos,
            cam_right,
            cam_up,
            &mut alpha_v,
            &mut alpha_i,
            &mut add_v,
            &mut add_i,
        );
        (
            MeshData::new("NiagaraVfxAlpha", alpha_v, alpha_i),
            MeshData::new("NiagaraVfxAdditive", add_v, add_i),
        )
    }
}
