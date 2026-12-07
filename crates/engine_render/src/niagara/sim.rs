//! Real-Time Modular Niagara VFX Simulator, Object Pool (`AC_VFXController`) & Billboard/Ribbon Builder.
//! Executes `NiagaraModuleScript`s (Curl Noise, Point Attraction, Ground Collision + BP Export, Distance Fade),
//! enforces `NiagaraEffectType` scalability & distance culling, and pools instances for zero-stall gameplay.

use super::assets::{
    ExportedParticleEvent, NiagaraDataInterface, NiagaraEmitterAsset, NiagaraModuleScript,
    NiagaraSystemAsset, NiagaraUserParams, ScalabilityTier, SurfaceVfxTable, VfxImpactEvent,
};
use engine_core::mesh::{MeshData, Vertex};
use glam::Vec3;
use rand::Rng;
use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct SimParticle {
    pub position: Vec3,
    pub velocity: Vec3,
    pub age: f32,
    pub lifetime: f32,
    pub size_mul: f32,
    pub sub_uv_frame: u32,
}

#[derive(Debug, Clone)]
struct LiveEmitterState {
    asset: NiagaraEmitterAsset,
    particles: Vec<SimParticle>,
    spawn_accum: f32,
    burst_fired: bool,
}

/// Active or Pooled runtime instance of a `NiagaraSystemAsset` (analogous to `UNiagaraComponent`).
#[derive(Debug, Clone)]
pub struct NiagaraComponentInstance {
    pub id: u64,
    pub tag: String,
    pub system_name: String,
    pub world_pos: Vec3,
    pub scale: f32,
    pub params: NiagaraUserParams,
    pub active: bool,
    pub pooled: bool,
    pub looping: bool,
    pub elapsed: f32,
    pub duration: f32,
    pub max_cull_distance: f32,
    emitters: Vec<LiveEmitterState>,
}

impl NiagaraComponentInstance {
    pub fn particle_count(&self) -> usize {
        self.emitters.iter().map(|e| e.particles.len()).sum()
    }

    fn reset_from_asset(&mut self, asset: &NiagaraSystemAsset, pos: Vec3, scale: f32, params: NiagaraUserParams) {
        self.system_name = asset.name.clone();
        self.world_pos = pos;
        self.scale = scale;
        self.params = params;
        self.active = true;
        self.pooled = false;
        self.looping = asset.looping;
        self.elapsed = 0.0;
        self.duration = asset.duration;
        self.max_cull_distance = asset.effect_type.max_cull_distance;
        self.emitters = asset
            .emitters
            .iter()
            .map(|e| LiveEmitterState {
                asset: e.clone(),
                particles: Vec::new(),
                spawn_accum: 0.0,
                burst_fired: false,
            })
            .collect();
    }
}

/// Equivalent of UE5 `BP_BaseVFXManager` / `AC_VFXController`:
/// owns the `NiagaraSystemAsset` library, `DT_SurfaceVFX`, pooled `NiagaraComponentInstance`s,
/// scalability tier, and exported Blueprint collision events.
pub struct VfxController {
    pub library: HashMap<String, NiagaraSystemAsset>,
    pub surface_table: SurfaceVfxTable,
    pub scalability: ScalabilityTier,
    pub instances: Vec<NiagaraComponentInstance>,
    pub exported_events: Vec<ExportedParticleEvent>,
    next_id: u64,
}

impl Default for VfxController {
    fn default() -> Self {
        let mut library = HashMap::new();
        for sys in NiagaraSystemAsset::default_library() {
            library.insert(sys.name.clone(), sys);
        }
        Self {
            library,
            surface_table: SurfaceVfxTable::default(),
            scalability: ScalabilityTier::High,
            instances: Vec::new(),
            exported_events: Vec::new(),
            next_id: 1,
        }
    }
}

impl VfxController {
    pub fn active_instance_count(&self) -> usize {
        self.instances.iter().filter(|i| i.active && !i.pooled).count()
    }

    pub fn pooled_instance_count(&self) -> usize {
        self.instances.iter().filter(|i| i.pooled).count()
    }

    pub fn total_particles(&self) -> usize {
        self.instances.iter().filter(|i| !i.pooled).map(|i| i.particle_count()).sum()
    }

    /// Spawns (or reuses from pool!) a `NiagaraSystemAsset` respecting `NiagaraEffectType` instance budgets.
    pub fn spawn_system_at_location(
        &mut self,
        system_name: &str,
        location: Vec3,
        scale: f32,
        tag: impl Into<String>,
        override_params: Option<NiagaraUserParams>,
    ) -> Option<u64> {
        let asset = self.library.get(system_name)?.clone();
        let active_same = self
            .instances
            .iter()
            .filter(|i| !i.pooled && i.system_name == system_name)
            .count();
        if active_same >= asset.effect_type.max_active_instances {
            return None; // Scalability budget enforced!
        }

        let params = override_params.unwrap_or_else(|| asset.default_params.clone());
        let tag_s = tag.into();

        // Pool reuse first (zero allocation churn!)
        if let Some(slot) = self.instances.iter_mut().find(|i| i.pooled) {
            slot.tag = tag_s;
            slot.reset_from_asset(&asset, location, scale, params);
            return Some(slot.id);
        }

        let id = self.next_id;
        self.next_id += 1;
        let mut inst = NiagaraComponentInstance {
            id,
            tag: tag_s,
            system_name: asset.name.clone(),
            world_pos: location,
            scale,
            params: params.clone(),
            active: true,
            pooled: false,
            looping: asset.looping,
            elapsed: 0.0,
            duration: asset.duration,
            max_cull_distance: asset.effect_type.max_cull_distance,
            emitters: Vec::new(),
        };
        inst.reset_from_asset(&asset, location, scale, params);
        self.instances.push(inst);
        Some(id)
    }

    /// `BPI_SurfaceReaction`: looks up `DT_SurfaceVFX` and spawns the matching Niagara System oriented to `normal`.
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
        let id = self.spawn_system_at_location(&row.system_name, ev.location, row.scale, "SurfaceImpact", Some(params))?;
        Some((id, row.audio_surface_hook))
    }

    /// Live Blueprint `Set Variable` update by instance tag or system name.
    pub fn set_user_param_float(&mut self, tag_or_sys: &str, param: &str, value: f32) {
        for inst in &mut self.instances {
            if !inst.pooled && (inst.tag == tag_or_sys || inst.system_name == tag_or_sys) {
                match param {
                    "Intensity" | "User.Intensity" => inst.params.intensity = value,
                    "Radius" | "User.Radius" => inst.params.radius = value,
                    "SpawnRate" | "User.SpawnRate" => inst.params.spawn_rate_scale = value,
                    other => {
                        inst.params.custom_floats.insert(other.into(), value);
                    }
                }
            }
        }
    }

    /// Steps every active Niagara instance with distance culling, custom Module Scripts & BP collision export.
    pub fn update(&mut self, dt: f32, camera_pos: Vec3) {
        self.exported_events.clear();
        let mut rng = rand::thread_rng();
        let tier_mul = self.scalability.spawn_multiplier();

        for inst in &mut self.instances {
            if inst.pooled || !inst.active {
                continue;
            }
            inst.elapsed += dt;

            let dist = inst.world_pos.distance(camera_pos);
            let culled = dist > inst.max_cull_distance;

            let inst_pos = inst.world_pos;
            let inst_scale = inst.scale;
            let inst_radius = inst.params.radius;
            for em in &mut inst.emitters {
                if !em.asset.enabled {
                    continue;
                }
                let spawn_scale = tier_mul * inst.params.spawn_rate_scale.max(0.0);

                // 1. Particle Spawn (Burst + Rate)
                if !culled {
                    if !em.burst_fired && em.asset.burst_count > 0 {
                        em.burst_fired = true;
                        let count = ((em.asset.burst_count as f32) * spawn_scale).round().max(1.0) as usize;
                        for _ in 0..count {
                            if em.particles.len() < em.asset.max_particles {
                                em.particles.push(spawn_particle(&em.asset, inst_pos, inst_scale, inst_radius, &mut rng));
                            }
                        }
                    }
                    if em.asset.spawn_rate > 0.0 {
                        em.spawn_accum += em.asset.spawn_rate * spawn_scale * dt;
                        while em.spawn_accum >= 1.0 && em.particles.len() < em.asset.max_particles {
                            em.spawn_accum -= 1.0;
                            em.particles.push(spawn_particle(&em.asset, inst_pos, inst_scale, inst_radius, &mut rng));
                        }
                    }
                }

                // Determine BP export hook if Data Interface is bound
                let export_hook = em.asset.data_interfaces.iter().find_map(|di| match di {
                    NiagaraDataInterface::ExportParticleDataToBP { hook_name, max_events_per_frame } => {
                        Some((hook_name.clone(), *max_events_per_frame))
                    }
                    _ => None,
                });
                let mut exported_this_em = 0usize;

                // 2. Particle Update + Custom Niagara Module Scripts
                for p in &mut em.particles {
                    p.age += dt;
                    p.velocity += em.asset.gravity * dt;
                    p.velocity *= (1.0 - em.asset.drag * dt).clamp(0.0, 1.0);

                    for m in &em.asset.modules {
                        match m {
                            NiagaraModuleScript::CurlNoiseTurbulence { strength, frequency } => {
                                let t = p.position * *frequency + Vec3::splat(inst.elapsed * 1.7);
                                let curl = Vec3::new(t.y.sin() - t.z.cos(), t.z.sin() - t.x.cos(), t.x.sin() - t.y.cos());
                                p.velocity += curl * (*strength * dt);
                            }
                            NiagaraModuleScript::PointAttraction { strength, falloff_radius } => {
                                let delta = inst.params.target_location - p.position;
                                let d = delta.length();
                                if d > 0.05 && d < *falloff_radius {
                                    p.velocity += (delta / d) * (*strength * dt);
                                }
                            }
                            NiagaraModuleScript::GroundCollisionBounce { floor_y, restitution, export_to_bp } => {
                                if p.position.y + p.velocity.y * dt < *floor_y {
                                    p.position.y = *floor_y;
                                    if p.velocity.y < -0.2 {
                                        p.velocity.y = -p.velocity.y * *restitution;
                                        p.velocity.x *= 0.82;
                                        p.velocity.z *= 0.82;
                                        if *export_to_bp {
                                            if let Some((ref hname, max_ev)) = export_hook {
                                                if exported_this_em < max_ev {
                                                    exported_this_em += 1;
                                                    self.exported_events.push(ExportedParticleEvent {
                                                        hook_name: hname.clone(),
                                                        system_name: inst.system_name.clone(),
                                                        position: p.position,
                                                        velocity: p.velocity,
                                                    });
                                                }
                                            }
                                        }
                                    } else {
                                        p.velocity.y = 0.0;
                                    }
                                }
                            }
                            NiagaraModuleScript::SubUvAnimation { grid_cols, grid_rows, fps } => {
                                let total = (*grid_cols * *grid_rows).max(1);
                                p.sub_uv_frame = ((p.age * *fps) as u32) % total;
                            }
                            NiagaraModuleScript::AlignToVelocity { .. }
                            | NiagaraModuleScript::DistanceFade { .. } => {}
                        }
                    }
                    p.position += p.velocity * dt;
                }
                em.particles.retain(|p| p.age < p.lifetime);
            }

            // Auto-return finished non-looping instances to the Object Pool!
            if !inst.looping && inst.elapsed >= inst.duration && inst.particle_count() == 0 {
                inst.active = false;
                inst.pooled = true;
            }
        }
    }

    /// Appends camera-facing & velocity-stretched billboards for all active pooled Niagara instances.
    pub fn append_billboards(&self, cam_right: Vec3, cam_up: Vec3, vertices: &mut Vec<Vertex>, indices: &mut Vec<u32>) {
        for inst in &self.instances {
            if inst.pooled || !inst.active {
                continue;
            }
            for em in &inst.emitters {
                let stretch = em.asset.modules.iter().find_map(|m| match m {
                    NiagaraModuleScript::AlignToVelocity { stretch_factor } => Some(*stretch_factor),
                    _ => None,
                });
                for p in &em.particles {
                    let t = (p.age / p.lifetime.max(0.001)).clamp(0.0, 1.0);
                    let size = (em.asset.start_size + (em.asset.end_size - em.asset.start_size) * t)
                        * inst.scale
                        * p.size_mul;
                    let c0 = em.asset.start_color;
                    let c1 = em.asset.end_color;
                    let intensity = inst.params.intensity.clamp(0.1, 4.0);
                    let color = [
                        ((c0[0] + (c1[0] - c0[0]) * t) * inst.params.color[0] * intensity).min(2.0),
                        ((c0[1] + (c1[1] - c0[1]) * t) * inst.params.color[1] * intensity).min(2.0),
                        ((c0[2] + (c1[2] - c0[2]) * t) * inst.params.color[2] * intensity).min(2.0),
                        (c0[3] + (c1[3] - c0[3]) * t) * inst.params.color[3],
                    ];
                    let r = cam_right * size;
                    let u = if let Some(sf) = stretch {
                        let vdir = p.velocity.normalize_or_zero();
                        if vdir.length_squared() > 0.1 { vdir * (size * sf) } else { cam_up * size }
                    } else {
                        cam_up * size
                    };
                    let base = vertices.len() as u32;
                    for (pos, uv) in [
                        (p.position - r - u, [0.0, 1.0]),
                        (p.position + r - u, [1.0, 1.0]),
                        (p.position + r + u, [1.0, 0.0]),
                        (p.position - r + u, [0.0, 0.0]),
                    ] {
                        vertices.push(Vertex { position: pos.to_array(), normal: [0.0, 1.0, 0.0], uv, color });
                    }
                    indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
                }
            }
        }
    }

    pub fn build_billboard_mesh(&self, cam_right: Vec3, cam_up: Vec3) -> MeshData {
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        self.append_billboards(cam_right, cam_up, &mut vertices, &mut indices);
        MeshData::new("NiagaraVfxBillboards", vertices, indices)
    }
}

fn spawn_particle(
    em: &NiagaraEmitterAsset,
    world_pos: Vec3,
    scale: f32,
    radius: f32,
    rng: &mut impl Rng,
) -> SimParticle {
    let jitter = Vec3::new(
        rng.gen_range(-1.0..=1.0) * em.velocity_spread.x,
        rng.gen_range(-1.0..=1.0) * em.velocity_spread.y,
        rng.gen_range(-1.0..=1.0) * em.velocity_spread.z,
    );
    let offset = Vec3::new(
        rng.gen_range(-1.0..=1.0),
        rng.gen_range(-0.5..=0.5),
        rng.gen_range(-1.0..=1.0),
    ) * (radius * 0.25);
    SimParticle {
        position: world_pos + offset,
        velocity: (em.initial_velocity + jitter) * scale,
        age: 0.0,
        lifetime: em.lifetime * rng.gen_range(0.8..=1.2),
        size_mul: rng.gen_range(0.85..=1.15),
        sub_uv_frame: 0,
    }
}
