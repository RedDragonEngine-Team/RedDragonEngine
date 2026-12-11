//! Configurable AI senses, entity recognition, per-target memory and NPC information sharing.
//!
//! Query callbacks keep the system independent from a particular physics/audio backend. The
//! editor/runtime supplies LOS and acoustic transmission using its physics, materials and audio
//! propagation data. The compatibility `update` method preserves existing Zombie controller use.

use super::config::{EnemyAIConfig, NpcCommunicationConfig, RecognitionConfig};
use engine_core::world::EntityId;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum StimulusKind {
    Sight,
    Hearing { loudness: f32 },
    Impact { intensity: f32 },
    Damage { amount: f32 },
}

/// Backward-compatible stimulus form used by existing combat and gameplay producers.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct PerceptionStimulus {
    pub kind: StimulusKind,
    pub location: Vec3,
}

/// Recognition metadata carried by targets and attributed stimuli.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct RecognitionMetadata {
    pub entity: Option<EntityId>,
    pub faction: Option<String>,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PerceptionTarget {
    pub entity: EntityId,
    pub position: Vec3,
    pub recognition: RecognitionMetadata,
    pub active: bool,
}

impl PerceptionTarget {
    pub fn new(entity: EntityId, position: Vec3) -> Self {
        Self {
            entity,
            position,
            recognition: RecognitionMetadata {
                entity: Some(entity),
                ..RecognitionMetadata::default()
            },
            active: true,
        }
    }
}

/// Attributed sense event. `transmission` can be populated by sound/material/portal propagation
/// (0 = inaudible, 1 = unobstructed); `source` allows hostile/friendly recognition.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SenseStimulus {
    pub kind: StimulusKind,
    pub location: Vec3,
    pub source: RecognitionMetadata,
    pub transmission: f32,
}

impl From<PerceptionStimulus> for SenseStimulus {
    fn from(value: PerceptionStimulus) -> Self {
        Self {
            kind: value.kind,
            location: value.location,
            source: RecognitionMetadata::default(),
            transmission: 1.0,
        }
    }
}

impl SenseStimulus {
    /// Builds an attributed damage event. `source` is the attacking entity when known.
    pub fn damage(source: RecognitionMetadata, location: Vec3, amount: f32) -> Self {
        Self {
            kind: StimulusKind::Damage { amount },
            location,
            source,
            transmission: 1.0,
        }
    }

    /// Builds an attributed physical impact event. Transmission is resolved by the caller's
    /// material/audio query and combined with this authored event attenuation.
    pub fn impact(
        source: RecognitionMetadata,
        location: Vec3,
        intensity: f32,
        transmission: f32,
    ) -> Self {
        Self {
            kind: StimulusKind::Impact { intensity },
            location,
            source,
            transmission,
        }
    }

    /// Builds an attributed sound event with an optional material/environment attenuation.
    pub fn sound(
        source: RecognitionMetadata,
        location: Vec3,
        loudness: f32,
        transmission: f32,
    ) -> Self {
        Self {
            kind: StimulusKind::Hearing { loudness },
            location,
            source,
            transmission,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PerceptionMemory {
    pub target: EntityId,
    pub last_known_location: Vec3,
    pub faction: Option<String>,
    pub tags: Vec<String>,
    pub confidence: f32,
    /// Seconds since the latest direct or communicated observation.
    pub age_sec: f32,
    pub visible: bool,
    pub threat: f32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PerceptionUpdate {
    pub sees_target: bool,
    pub heard_noise: bool,
    pub took_damage: bool,
    pub perceived_impact: bool,
    pub target: Option<EntityId>,
    pub last_known_location: Option<Vec3>,
    pub threat_score: f32,
    pub recognized_entities: Vec<EntityId>,
    pub memories_updated: usize,
}

/// Reusable perception component with per-target memory and gradual forgetting.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AIPerceptionComponent {
    pub threat_score: f32,
    pub currently_sees_target: bool,
    pub last_known_location: Option<Vec3>,
    #[serde(default)]
    memories: HashMap<EntityId, PerceptionMemory>,
    #[serde(default)]
    pub selected_target: Option<EntityId>,
    #[serde(default)]
    anonymous_confidence: f32,
    #[serde(default)]
    anonymous_age_sec: f32,
}

impl AIPerceptionComponent {
    pub fn new() -> Self {
        Self::default()
    }

    /// Existing simple API: uses one optional target and assumes LOS is unobstructed; it still
    /// applies configured range/FOV and maps old un-attributed stimuli into the richer implementation.
    pub fn update(
        &mut self,
        dt: f32,
        self_pos: Vec3,
        self_fwd: Vec3,
        target_pos: Option<Vec3>,
        stimuli: &[PerceptionStimulus],
        cfg: &EnemyAIConfig,
    ) -> PerceptionUpdate {
        let target = target_pos.map(|position| {
            let entity = self
                .selected_target
                .unwrap_or_else(|| EntityId::from_u128(0));
            PerceptionTarget::new(entity, position)
        });
        let targets = target.into_iter().collect::<Vec<_>>();
        let rich_stimuli = stimuli
            .iter()
            .copied()
            .map(SenseStimulus::from)
            .collect::<Vec<_>>();
        self.update_with_queries(
            dt,
            self_pos,
            self_fwd,
            &targets,
            &rich_stimuli,
            cfg,
            |_, _| true,
            |_, _| 1.0,
        )
    }

    /// Single-target compatibility API that preserves the actual target identity in memory.
    /// New gameplay callers should prefer `update_with_queries` to supply physics/audio queries.
    pub fn update_for_target(
        &mut self,
        dt: f32,
        self_pos: Vec3,
        self_fwd: Vec3,
        target_id: EntityId,
        target_pos: Option<Vec3>,
        stimuli: &[PerceptionStimulus],
        cfg: &EnemyAIConfig,
    ) -> PerceptionUpdate {
        let targets = target_pos
            .map(|position| PerceptionTarget::new(target_id, position))
            .into_iter()
            .collect::<Vec<_>>();
        let rich_stimuli = stimuli
            .iter()
            .copied()
            .map(SenseStimulus::from)
            .collect::<Vec<_>>();
        self.update_with_queries(
            dt,
            self_pos,
            self_fwd,
            &targets,
            &rich_stimuli,
            cfg,
            |_, _| true,
            |_, _| 1.0,
        )
    }

    /// Evaluates senses against all candidate entities. The LOS callback returns true when the
    /// physics world has no blocking collider; the acoustic callback returns material/environment
    /// transmission for the sound path.
    #[allow(clippy::too_many_arguments)]
    pub fn update_with_queries<LOS, Acoustic>(
        &mut self,
        dt: f32,
        self_pos: Vec3,
        self_fwd: Vec3,
        targets: &[PerceptionTarget],
        stimuli: &[SenseStimulus],
        cfg: &EnemyAIConfig,
        mut line_of_sight: LOS,
        acoustic_transmission: Acoustic,
    ) -> PerceptionUpdate
    where
        LOS: FnMut(Vec3, Vec3) -> bool,
        Acoustic: FnMut(Vec3, Vec3) -> f32,
    {
        self.update_with_entity_queries(
            dt,
            self_pos,
            self_fwd,
            targets,
            stimuli,
            cfg,
            |_, from, to| line_of_sight(from, to),
            acoustic_transmission,
        )
    }

    /// Entity-aware query variant. The target id lets physics callers ignore the target's own
    /// collider while still treating every intervening collider as an occluder.
    #[allow(clippy::too_many_arguments)]
    pub fn update_with_entity_queries<LOS, Acoustic>(
        &mut self,
        dt: f32,
        self_pos: Vec3,
        self_fwd: Vec3,
        targets: &[PerceptionTarget],
        stimuli: &[SenseStimulus],
        cfg: &EnemyAIConfig,
        mut line_of_sight: LOS,
        mut acoustic_transmission: Acoustic,
    ) -> PerceptionUpdate
    where
        LOS: FnMut(EntityId, Vec3, Vec3) -> bool,
        Acoustic: FnMut(Vec3, Vec3) -> f32,
    {
        let dt = if dt.is_finite() { dt.max(0.0) } else { 0.0 };
        let previously_visible = self
            .memories
            .iter()
            .filter_map(|(id, memory)| memory.visible.then_some(*id))
            .collect::<HashSet<_>>();
        self.advance_memories(dt, cfg);
        for memory in self.memories.values_mut() {
            memory.visible = false;
        }
        let mut out = PerceptionUpdate::default();
        let mut best_target: Option<(EntityId, f32, Vec3)> = None;
        let forward = Vec3::new(self_fwd.x, 0.0, self_fwd.z).normalize_or_zero();
        let fov_cos = (cfg.sight_fov_deg.clamp(1.0, 360.0) * 0.5)
            .to_radians()
            .cos();

        for target in targets.iter().filter(|target| {
            target.active && recognized_as_hostile(&target.recognition, &cfg.recognition)
        }) {
            let delta = target.position - self_pos;
            let horizontal = Vec3::new(delta.x, 0.0, delta.z);
            let distance = horizontal.length();
            let recently_seen = self.memories.get(&target.entity).is_some_and(|memory| {
                previously_visible.contains(&target.entity)
                    || memory.age_sec <= cfg.memory.sight_hysteresis_sec.max(0.0)
            });
            let sight_radius = if recently_seen {
                cfg.lose_sight_radius
            } else {
                cfg.sight_radius
            };
            if distance > sight_radius.max(0.0) {
                continue;
            }
            let direction = horizontal.normalize_or_zero();
            let inside_fov = distance <= 1e-3
                || forward.length_squared() <= 1e-4
                || forward.dot(direction) >= fov_cos;
            if !inside_fov {
                continue;
            }
            let eye = self_pos + Vec3::Y * 1.55;
            let target_eye = target.position + Vec3::Y * 0.9;
            if !line_of_sight(target.entity, eye, target_eye) {
                continue;
            }

            let memory = self
                .memories
                .entry(target.entity)
                .or_insert_with(|| PerceptionMemory {
                    target: target.entity,
                    last_known_location: target.position,
                    faction: target.recognition.faction.clone(),
                    tags: target.recognition.tags.clone(),
                    confidence: 0.0,
                    age_sec: 0.0,
                    visible: false,
                    threat: 0.0,
                });
            memory.last_known_location = target.position;
            memory.faction = target.recognition.faction.clone();
            memory.tags.clone_from(&target.recognition.tags);
            memory.confidence = 1.0;
            memory.age_sec = 0.0;
            memory.visible = true;
            memory.threat = (memory.threat + 45.0 * dt).min(100.0);
            out.sees_target = true;
            out.memories_updated += 1;
            out.recognized_entities.push(target.entity);
            let score = memory.threat + (sight_radius - distance).max(0.0) * 0.05;
            if best_target.map_or(true, |(_, best, _)| score > best) {
                best_target = Some((target.entity, score, target.position));
            }
        }

        for memory in self.memories.values_mut() {
            if !out.recognized_entities.contains(&memory.target) {
                memory.visible = false;
            }
        }

        for stimulus in stimuli {
            let attributed_hostile = stimulus.source.entity.is_none()
                || recognized_as_hostile(&stimulus.source, &cfg.recognition);
            if !attributed_hostile {
                continue;
            }
            match stimulus.kind {
                StimulusKind::Hearing { loudness } => {
                    let transmission = acoustic_transmission(self_pos, stimulus.location)
                        .clamp(0.0, 1.0)
                        * stimulus.transmission.clamp(0.0, 1.0);
                    let effective_loudness = loudness.max(0.0) * transmission;
                    let range = cfg.hearing_radius * effective_loudness.sqrt();
                    if transmission >= cfg.acoustics.minimum_transmission.clamp(0.0, 1.0)
                        && self_pos.distance(stimulus.location) <= range
                    {
                        out.heard_noise = true;
                        self.remember_anonymous(
                            stimulus.location,
                            (effective_loudness * 0.45).clamp(0.0, 1.0),
                        );
                        self.remember_attributed_source(
                            &stimulus.source,
                            stimulus.location,
                            effective_loudness * 30.0,
                        );
                        self.threat_score =
                            (self.threat_score + 42.0 * effective_loudness).min(100.0);
                    }
                }
                StimulusKind::Impact { intensity } => {
                    let transmission = acoustic_transmission(self_pos, stimulus.location)
                        .clamp(0.0, 1.0)
                        * stimulus.transmission.clamp(0.0, 1.0);
                    let range = cfg.hearing_radius
                        * cfg.acoustics.impact_radius_multiplier.max(0.0)
                        * (intensity.max(0.0) * transmission).sqrt();
                    if transmission >= cfg.acoustics.minimum_transmission.clamp(0.0, 1.0)
                        && self_pos.distance(stimulus.location) <= range
                    {
                        out.perceived_impact = true;
                        self.remember_anonymous(
                            stimulus.location,
                            (intensity * transmission).clamp(0.0, 1.0),
                        );
                        self.remember_attributed_source(
                            &stimulus.source,
                            stimulus.location,
                            intensity * transmission * 45.0,
                        );
                        self.threat_score = (self.threat_score
                            + 28.0 * intensity.max(0.0) * transmission)
                            .min(100.0);
                    }
                }
                StimulusKind::Damage { amount } => {
                    out.took_damage = true;
                    self.remember_anonymous(stimulus.location, 1.0);
                    self.remember_attributed_source(&stimulus.source, stimulus.location, 100.0);
                    self.threat_score =
                        (self.threat_score + (amount.max(0.0) * 2.5).max(55.0)).min(100.0);
                }
                StimulusKind::Sight => {
                    // A sight stimulus from an upstream sensor carries an already-tested LOS.
                    out.sees_target = true;
                    if let Some(id) = stimulus.source.entity {
                        let memory = self.memories.entry(id).or_insert_with(|| PerceptionMemory {
                            target: id,
                            last_known_location: stimulus.location,
                            faction: stimulus.source.faction.clone(),
                            tags: stimulus.source.tags.clone(),
                            confidence: 0.0,
                            age_sec: 0.0,
                            visible: true,
                            threat: 0.0,
                        });
                        memory.last_known_location = stimulus.location;
                        memory.confidence = 1.0;
                        memory.age_sec = 0.0;
                        memory.visible = true;
                        memory.threat = 100.0;
                        out.recognized_entities.push(id);
                        out.memories_updated += 1;
                        best_target = Some((id, 100.0, stimulus.location));
                    } else {
                        self.remember_anonymous(stimulus.location, 1.0);
                    }
                    self.threat_score = 100.0;
                }
            }
        }

        if let Some((id, threat, location)) = best_target {
            self.selected_target = Some(id);
            self.last_known_location = Some(location);
            self.threat_score = self.threat_score.max(threat.min(100.0));
        }
        self.currently_sees_target = out.sees_target;

        if !out.sees_target && !out.heard_noise && !out.perceived_impact && !out.took_damage {
            self.threat_score =
                (self.threat_score - cfg.threat_decay_per_sec.max(0.0) * dt).max(0.0);
        }
        if !self.currently_sees_target {
            if self
                .selected_target
                .is_some_and(|id| !self.memories.contains_key(&id))
            {
                self.selected_target = None;
            }
            if let Some((id, memory)) = self
                .memories
                .iter()
                .filter(|(_, memory)| memory.confidence >= cfg.memory.forget_confidence_below)
                .max_by(|a, b| {
                    a.1.confidence
                        .partial_cmp(&b.1.confidence)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
            {
                self.selected_target = Some(*id);
                self.last_known_location = Some(memory.last_known_location);
                // Memory itself carries confidence/age; global threat continues to decay at
                // `threat_decay_per_sec` above instead of being multiplied down every frame.
            } else if self.memories.is_empty() {
                self.selected_target = None;
            }
        }
        if self.memories.is_empty()
            && self.anonymous_confidence < cfg.memory.forget_confidence_below
        {
            self.last_known_location = None;
            self.selected_target = None;
        }

        out.target = self.selected_target;
        out.last_known_location = self.last_known_location;
        out.threat_score = self.threat_score;
        out
    }

    pub fn memory(&self, target: EntityId) -> Option<&PerceptionMemory> {
        self.memories.get(&target)
    }

    pub fn memories(&self) -> impl Iterator<Item = &PerceptionMemory> {
        self.memories.values()
    }

    pub fn ingest_communication(
        &mut self,
        message: &NpcPerceptionMessage,
        cfg: &EnemyAIConfig,
    ) -> bool {
        if !cfg.communication.enabled
            || message.confidence < cfg.communication.min_confidence_to_share
        {
            return false;
        }
        let confidence = (message.confidence - cfg.communication.confidence_loss).clamp(0.0, 1.0);
        if confidence < cfg.memory.forget_confidence_below {
            return false;
        }
        let memory = self
            .memories
            .entry(message.target)
            .or_insert_with(|| PerceptionMemory {
                target: message.target,
                last_known_location: message.location,
                faction: message.target_faction.clone(),
                tags: message.target_tags.clone(),
                confidence,
                age_sec: 0.0,
                visible: false,
                threat: message.threat,
            });
        if confidence >= memory.confidence || memory.age_sec > 1.0 {
            memory.last_known_location = message.location;
            memory.faction = message.target_faction.clone();
            memory.tags.clone_from(&message.target_tags);
            memory.confidence = confidence;
            memory.age_sec = 0.0;
            memory.visible = false;
            memory.threat = memory.threat.max(message.threat);
            self.last_known_location = Some(message.location);
            self.selected_target = Some(message.target);
            self.threat_score = self.threat_score.max(message.threat * confidence);
        }
        true
    }

    fn remember_anonymous(&mut self, location: Vec3, confidence: f32) {
        self.last_known_location = Some(location);
        self.anonymous_confidence = self.anonymous_confidence.max(confidence);
        self.anonymous_age_sec = 0.0;
        if let Some(id) = self.selected_target {
            if let Some(memory) = self.memories.get_mut(&id) {
                memory.last_known_location = location;
                memory.confidence = memory.confidence.max(confidence);
                memory.age_sec = 0.0;
                memory.visible = false;
            }
        }
    }

    fn remember_attributed_source(
        &mut self,
        source: &RecognitionMetadata,
        location: Vec3,
        threat: f32,
    ) {
        let Some(id) = source.entity else { return };
        let memory = self.memories.entry(id).or_insert_with(|| PerceptionMemory {
            target: id,
            last_known_location: location,
            faction: source.faction.clone(),
            tags: source.tags.clone(),
            confidence: 0.0,
            age_sec: 0.0,
            visible: false,
            threat: 0.0,
        });
        memory.last_known_location = location;
        memory.faction = source.faction.clone();
        memory.tags.clone_from(&source.tags);
        memory.confidence = 1.0;
        memory.age_sec = 0.0;
        memory.threat = memory.threat.max(threat.clamp(0.0, 100.0));
        self.selected_target = Some(id);
        self.last_known_location = Some(location);
    }

    fn advance_memories(&mut self, dt: f32, cfg: &EnemyAIConfig) {
        let decay = cfg.memory.confidence_decay_per_sec.max(0.0) * dt;
        for memory in self.memories.values_mut() {
            memory.age_sec += dt;
            memory.confidence = (memory.confidence - decay).max(0.0);
            memory.threat = (memory.threat - cfg.threat_decay_per_sec.max(0.0) * dt).max(0.0);
        }
        self.anonymous_age_sec += dt;
        self.anonymous_confidence = (self.anonymous_confidence - decay).max(0.0);
        self.memories.retain(|_, memory| {
            memory.age_sec <= cfg.memory.max_memory_age_sec.max(0.0)
                && memory.confidence >= cfg.memory.forget_confidence_below.max(0.0)
        });
    }
}

/// Case-insensitive recognition rule used for both visual entities and attributed stimuli.
pub fn recognized_as_hostile(metadata: &RecognitionMetadata, config: &RecognitionConfig) -> bool {
    let has_tag = |needles: &[String]| {
        metadata.tags.iter().any(|tag| {
            needles
                .iter()
                .any(|needle| needle.eq_ignore_ascii_case(tag))
        })
    };
    if has_tag(&config.ignored_tags) {
        return false;
    }
    if has_tag(&config.hostile_tags) {
        return true;
    }
    if let Some(faction) = &metadata.faction {
        if !config.hostile_factions.is_empty() {
            return config
                .hostile_factions
                .iter()
                .any(|hostile| hostile.eq_ignore_ascii_case(faction));
        }
        return config.allow_unknown_faction;
    }
    config.allow_unknown_faction
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NpcPerceptionMessage {
    pub source: EntityId,
    pub target: EntityId,
    pub location: Vec3,
    pub target_faction: Option<String>,
    pub target_tags: Vec<String>,
    pub confidence: f32,
    pub threat: f32,
    pub ttl_sec: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NpcCommunicationEndpoint {
    pub entity: EntityId,
    pub position: Vec3,
    pub faction: Option<String>,
    pub config: NpcCommunicationConfig,
}

#[derive(Debug, Clone)]
struct QueuedMessage {
    recipient: EntityId,
    message: NpcPerceptionMessage,
}

/// Bounded, spatial, group-aware communication bus. The caller supplies endpoint positions each
/// simulation step, so the bus does not own entity lifetime or duplicate world transforms.
#[derive(Debug, Clone)]
pub struct NpcPerceptionBus {
    endpoints: HashMap<EntityId, NpcCommunicationEndpoint>,
    queue: VecDeque<QueuedMessage>,
    pub max_queued_messages: usize,
    pub dropped_messages: u64,
    sent_this_tick: HashMap<EntityId, usize>,
}

impl Default for NpcPerceptionBus {
    fn default() -> Self {
        Self {
            endpoints: HashMap::new(),
            queue: VecDeque::new(),
            max_queued_messages: 1024,
            dropped_messages: 0,
            sent_this_tick: HashMap::new(),
        }
    }
}

impl NpcPerceptionBus {
    pub fn register(&mut self, endpoint: NpcCommunicationEndpoint) {
        self.endpoints.insert(endpoint.entity, endpoint);
    }

    pub fn unregister(&mut self, entity: EntityId) {
        self.endpoints.remove(&entity);
        self.sent_this_tick.remove(&entity);
        self.queue
            .retain(|entry| entry.recipient != entity && entry.message.source != entity);
    }

    pub fn broadcast(&mut self, message: NpcPerceptionMessage) -> usize {
        let Some(source) = self.endpoints.get(&message.source).cloned() else {
            return 0;
        };
        if !source.config.enabled || message.confidence < source.config.min_confidence_to_share {
            return 0;
        }
        let cap = self.max_queued_messages.max(1);
        let mut recipients = self
            .endpoints
            .values()
            .filter(|target| {
                if target.entity == source.entity
                    || !target.config.enabled
                    || target.config.group_id != source.config.group_id
                {
                    return false;
                }
                if source.config.require_same_faction || target.config.require_same_faction {
                    if source.faction.is_none()
                        || source.faction.as_deref() != target.faction.as_deref()
                    {
                        return false;
                    }
                }
                let range = source
                    .config
                    .max_range_m
                    .min(target.config.max_range_m)
                    .max(0.0);
                source.position.distance(target.position) <= range
            })
            .map(|target| {
                let distance = source.position.distance(target.position);
                let range = source
                    .config
                    .max_range_m
                    .min(target.config.max_range_m)
                    .max(0.01);
                let confidence = (message.confidence
                    - source.config.confidence_loss
                    - target.config.confidence_loss
                    - distance / range * 0.08)
                    .clamp(0.0, 1.0);
                (target.entity, confidence)
            })
            .collect::<Vec<_>>();
        recipients.sort_by_key(|(entity, _)| *entity);

        let mut queued = 0;
        let already_sent = self
            .sent_this_tick
            .get(&source.entity)
            .copied()
            .unwrap_or(0);
        let remaining_budget = source
            .config
            .max_messages_per_tick
            .saturating_sub(already_sent);
        for (recipient, confidence) in recipients.into_iter().take(remaining_budget) {
            if confidence
                < self
                    .endpoints
                    .get(&recipient)
                    .map(|e| e.config.min_confidence_to_share)
                    .unwrap_or(1.0)
            {
                continue;
            }
            if self.queue.len() >= cap {
                self.dropped_messages = self.dropped_messages.saturating_add(1);
                continue;
            }
            let mut forwarded = message.clone();
            forwarded.confidence = confidence;
            forwarded.ttl_sec = forwarded.ttl_sec.max(0.0).min(30.0);
            self.queue.push_back(QueuedMessage {
                recipient,
                message: forwarded,
            });
            queued += 1;
        }
        if queued > 0 {
            *self.sent_this_tick.entry(source.entity).or_default() += queued;
        }
        queued
    }

    pub fn drain_for(&mut self, recipient: EntityId) -> Vec<NpcPerceptionMessage> {
        let mut delivered = Vec::new();
        self.queue.retain(|entry| {
            if entry.recipient == recipient {
                delivered.push(entry.message.clone());
                false
            } else {
                true
            }
        });
        delivered
    }

    pub fn tick(&mut self, dt: f32) {
        self.sent_this_tick.clear();
        let dt = if dt.is_finite() { dt.max(0.0) } else { 0.0 };
        for entry in &mut self.queue {
            entry.message.ttl_sec -= dt;
        }
        self.queue.retain(|entry| {
            entry.message.ttl_sec > 0.0
                && self.endpoints.contains_key(&entry.recipient)
                && self.endpoints.contains_key(&entry.message.source)
        });
    }

    pub fn pending_count(&self) -> usize {
        self.queue.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(id: u128, position: Vec3, faction: Option<&str>, tags: &[&str]) -> PerceptionTarget {
        PerceptionTarget {
            entity: EntityId::from_u128(id),
            position,
            recognition: RecognitionMetadata {
                entity: Some(EntityId::from_u128(id)),
                faction: faction.map(str::to_string),
                tags: tags.iter().map(|tag| (*tag).into()).collect(),
            },
            active: true,
        }
    }

    #[test]
    fn sight_respects_fov_occlusion_and_hostile_recognition() {
        let mut cfg = EnemyAIConfig::melee_zombie();
        cfg.recognition.hostile_factions = vec!["raiders".into()];
        cfg.recognition.allow_unknown_faction = false;
        let mut ai = AIPerceptionComponent::new();
        let candidates = [
            target(1, Vec3::new(0.0, 0.0, 6.0), Some("Raiders"), &[]),
            target(2, Vec3::new(0.0, 0.0, 4.0), Some("civilians"), &["Hostile"]),
            target(3, Vec3::new(0.0, 0.0, 2.0), Some("raiders"), &["Friendly"]),
        ];
        let occluded = ai.update_with_queries(
            0.1,
            Vec3::ZERO,
            Vec3::Z,
            &candidates,
            &[],
            &cfg,
            |_, _| false,
            |_, _| 1.0,
        );
        assert!(!occluded.sees_target);
        assert_eq!(occluded.recognized_entities.len(), 0);

        let visible = ai.update_with_queries(
            0.1,
            Vec3::ZERO,
            Vec3::Z,
            &candidates,
            &[],
            &cfg,
            |_, _| true,
            |_, _| 1.0,
        );
        assert!(visible.sees_target);
        assert!(visible
            .recognized_entities
            .contains(&EntityId::from_u128(1)));
        assert!(visible
            .recognized_entities
            .contains(&EntityId::from_u128(2)));
        assert!(!visible
            .recognized_entities
            .contains(&EntityId::from_u128(3)));
    }

    #[test]
    fn attributed_damage_and_sound_preserve_instigator_and_acoustic_transmission() {
        let source_id = EntityId::from_u128(77);
        let cfg = EnemyAIConfig::melee_zombie();
        let source = RecognitionMetadata {
            entity: Some(source_id),
            faction: Some("hostile".into()),
            tags: vec!["Enemy".into()],
        };
        let mut ai = AIPerceptionComponent::new();
        let damage = [SenseStimulus::damage(
            source.clone(),
            Vec3::new(1.0, 0.0, 2.0),
            12.0,
        )];
        let result = ai.update_with_entity_queries(
            0.1,
            Vec3::ZERO,
            Vec3::Z,
            &[],
            &damage,
            &cfg,
            |_, _, _| true,
            |_, _| 1.0,
        );
        assert!(result.took_damage);
        assert_eq!(result.target, Some(source_id));
        assert_eq!(
            ai.memory(source_id).unwrap().last_known_location,
            Vec3::new(1.0, 0.0, 2.0)
        );

        let sound = [SenseStimulus::sound(
            source,
            Vec3::new(0.0, 0.0, 8.0),
            1.0,
            1.0,
        )];
        let mut query_called = false;
        let result = ai.update_with_entity_queries(
            0.1,
            Vec3::ZERO,
            Vec3::Z,
            &[],
            &sound,
            &cfg,
            |_, _, _| true,
            |_, _| {
                query_called = true;
                0.5
            },
        );
        assert!(
            query_called,
            "audio/material transmission query must participate in hearing"
        );
        assert!(result.heard_noise);
        assert_eq!(result.target, Some(source_id));
        assert_eq!(
            ai.memory(source_id).unwrap().last_known_location,
            Vec3::new(0.0, 0.0, 8.0)
        );
    }

    #[test]
    fn target_memory_confidence_decays_and_is_forgotten() {
        let mut cfg = EnemyAIConfig::melee_zombie();
        cfg.memory.confidence_decay_per_sec = 0.5;
        cfg.memory.forget_confidence_below = 0.2;
        let mut ai = AIPerceptionComponent::new();
        let candidate = [target(10, Vec3::new(0.0, 0.0, 5.0), Some("enemy"), &[])];
        ai.update_with_queries(
            0.0,
            Vec3::ZERO,
            Vec3::Z,
            &candidate,
            &[],
            &cfg,
            |_, _| true,
            |_, _| 1.0,
        );
        assert_eq!(ai.memory(EntityId::from_u128(10)).unwrap().confidence, 1.0);
        ai.update_with_queries(
            1.0,
            Vec3::ZERO,
            -Vec3::Z,
            &candidate,
            &[],
            &cfg,
            |_, _| true,
            |_, _| 1.0,
        );
        // A 180-degree turn makes the target unseen; its memory degrades rather than disappearing.
        let memory = ai.memory(EntityId::from_u128(10)).unwrap();
        assert!(!memory.visible);
        assert!((memory.confidence - 0.5).abs() < 1e-5);
        ai.update_with_queries(
            1.0,
            Vec3::ZERO,
            -Vec3::Z,
            &candidate,
            &[],
            &cfg,
            |_, _| true,
            |_, _| 1.0,
        );
        assert!(ai.memory(EntityId::from_u128(10)).is_none());
        assert_eq!(ai.last_known_location, None);
    }

    #[test]
    fn impact_hearing_uses_environment_transmission() {
        let mut ai = AIPerceptionComponent::new();
        let cfg = EnemyAIConfig::melee_zombie();
        let event = [SenseStimulus {
            kind: StimulusKind::Impact { intensity: 1.0 },
            location: Vec3::new(0.0, 0.0, 5.0),
            source: RecognitionMetadata::default(),
            transmission: 1.0,
        }];
        let blocked = ai.update_with_queries(
            0.1,
            Vec3::ZERO,
            Vec3::Z,
            &[],
            &event,
            &cfg,
            |_, _| true,
            |_, _| 0.01,
        );
        assert!(!blocked.perceived_impact);
        let audible = ai.update_with_queries(
            0.1,
            Vec3::ZERO,
            Vec3::Z,
            &[],
            &event,
            &cfg,
            |_, _| true,
            |_, _| 0.7,
        );
        assert!(audible.perceived_impact);
    }

    #[test]
    fn communication_is_group_range_and_faction_scoped() {
        let a = EntityId::from_u128(20);
        let b = EntityId::from_u128(21);
        let c = EntityId::from_u128(22);
        let mut bus = NpcPerceptionBus::default();
        let mut comm = NpcCommunicationConfig {
            enabled: true,
            max_range_m: 12.0,
            ..Default::default()
        };
        bus.register(NpcCommunicationEndpoint {
            entity: a,
            position: Vec3::ZERO,
            faction: Some("guards".into()),
            config: comm.clone(),
        });
        bus.register(NpcCommunicationEndpoint {
            entity: b,
            position: Vec3::X * 5.0,
            faction: Some("guards".into()),
            config: comm.clone(),
        });
        comm.group_id = "other".into();
        bus.register(NpcCommunicationEndpoint {
            entity: c,
            position: Vec3::X * 4.0,
            faction: Some("guards".into()),
            config: comm,
        });
        let message = NpcPerceptionMessage {
            source: a,
            target: EntityId::from_u128(99),
            location: Vec3::Z * 8.0,
            target_faction: Some("hostile".into()),
            target_tags: vec!["Enemy".into()],
            confidence: 0.95,
            threat: 80.0,
            ttl_sec: 3.0,
        };
        assert_eq!(bus.broadcast(message.clone()), 1);
        assert_eq!(bus.drain_for(b).len(), 1);
        assert!(bus.drain_for(c).is_empty());

        let mut cfg = EnemyAIConfig::melee_zombie();
        cfg.communication.enabled = true;
        let mut ai = AIPerceptionComponent::new();
        assert!(ai.ingest_communication(&message, &cfg));
        assert_eq!(ai.selected_target, Some(message.target));
    }
}
