//! Universal Data-Driven 3D Combat, Combo Graph, Swept Hitbox/Hurtbox, Defense/Parry,
//! Character Lifecycle States, Configurable Weapons & Tactical Combat AI (`engine_gameplay`).
//!
//! 100% game-agnostic: zero hardcoded game weapons, characters, factions, or storylines.
//! Builds cleanly on `action_combat` and `engine_physics::materials::MaterialKind`.

use engine_physics::materials::{MaterialInteractionMatrix, MaterialKind};
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::Path;

// ============================================================================
// 1. CHARACTER LIFECYCLE & DEATH STATES (§2.3)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum CharacterLifeState {
    #[default]
    Alive,
    Injured,
    Stunned,
    KnockedDown,
    Recovering,
    Dying,
    Dead,
}

impl CharacterLifeState {
    pub fn can_act(self) -> bool {
        matches!(self, Self::Alive | Self::Injured)
    }

    pub fn is_dead_or_dying(self) -> bool {
        matches!(self, Self::Dying | Self::Dead)
    }
}

// ============================================================================
// 2. DIRECTIONAL & ZONAL HIT REACTIONS (§2.4)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HurtboxZone {
    Head,
    Torso,
    Legs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DirectionalHitReaction {
    FrontLight,
    BackLight,
    LeftLight,
    RightLight,
    HeadSnap,
    TorsoFold,
    LegSweepKnockdown,
    HeavyStagger,
    KnockbackSlide,
    KnockdownFall,
    AirLaunch,
    DeathFront,
    DeathBack,
}

pub fn classify_directional_reaction(
    victim_pos: Vec3,
    victim_yaw: f32,
    attacker_pos: Vec3,
    zone: HurtboxZone,
    damage: f32,
    knockback_force: f32,
    launch_up: f32,
    lethal: bool,
) -> DirectionalHitReaction {
    let fwd = Vec3::new(victim_yaw.sin(), 0.0, victim_yaw.cos());
    let right = Vec3::new(fwd.z, 0.0, -fwd.x);
    let to_atk = Vec3::new(
        attacker_pos.x - victim_pos.x,
        0.0,
        attacker_pos.z - victim_pos.z,
    )
    .normalize_or_zero();
    let f_dot = fwd.dot(to_atk);
    let r_dot = right.dot(to_atk);

    if lethal {
        return if f_dot >= 0.0 {
            DirectionalHitReaction::DeathBack // Hit from front -> falls backward (`DeathBackward`)
        } else {
            DirectionalHitReaction::DeathFront
        };
    }
    if launch_up >= 4.5 {
        return DirectionalHitReaction::AirLaunch;
    }
    if zone == HurtboxZone::Legs && knockback_force >= 5.0 {
        return DirectionalHitReaction::LegSweepKnockdown;
    }
    if knockback_force >= 8.5 || damage >= 55.0 {
        return DirectionalHitReaction::KnockdownFall;
    }
    if damage >= 30.0 {
        return match zone {
            HurtboxZone::Head => DirectionalHitReaction::HeadSnap,
            HurtboxZone::Torso => DirectionalHitReaction::HeavyStagger,
            HurtboxZone::Legs => DirectionalHitReaction::LegSweepKnockdown,
        };
    }
    if f_dot >= 0.45 {
        if zone == HurtboxZone::Head {
            DirectionalHitReaction::HeadSnap
        } else {
            DirectionalHitReaction::FrontLight
        }
    } else if f_dot <= -0.45 {
        DirectionalHitReaction::BackLight
    } else if r_dot >= 0.0 {
        DirectionalHitReaction::RightLight
    } else {
        DirectionalHitReaction::LeftLight
    }
}

// ============================================================================
// 3. CONFIGURABLE MELEE WEAPON & PROP ASSETS (§2.2, §3.2)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WeaponGripStyle {
    UnarmedFist,
    UnarmedKick,
    OneHandedRight,
    TwoHandedHeavy,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeleeWeaponAsset {
    pub id: String,
    pub display_name: String,
    pub grip_style: WeaponGripStyle,
    pub socket_bone_hint: String,
    pub grip_local_offset: [f32; 3],
    pub grip_local_euler_rad: [f32; 3],
    pub mass_kg: f32,
    pub length_m: f32,
    pub reach_m: f32,
    pub base_damage: f32,
    pub attack_speed_mult: f32,
    pub stamina_cost: f32,
    pub material: MaterialKind,
    pub durability: f32,
    pub max_durability: f32,
    pub breakable: bool,
    pub primary_anim_clip: String,
    pub combo_graph_id: String,
}

impl MeleeWeaponAsset {
    pub fn preset_unarmed_martial() -> Self {
        Self {
            id: "wpn_unarmed_martial".into(),
            display_name: "Bare Hands & Kicks".into(),
            grip_style: WeaponGripStyle::UnarmedFist,
            socket_bone_hint: "RightHand".into(),
            grip_local_offset: [0.0, 0.0, 0.0],
            grip_local_euler_rad: [0.0, 0.0, 0.0],
            mass_kg: 1.0,
            length_m: 0.65,
            reach_m: 1.45,
            base_damage: 16.0,
            attack_speed_mult: 1.25,
            stamina_cost: 7.0,
            material: MaterialKind::Leather,
            durability: 100.0,
            max_durability: 100.0,
            breakable: false,
            primary_anim_clip: "MeleeHorizontal".into(),
            combo_graph_id: "combo_unarmed_brawler".into(),
        }
    }

    /// Generic configurable two-handed heavy blunt/blade weapon (used by game projects for guitars, bats, axes, swords).
    pub fn preset_two_handed_instrument_weapon(
        id: impl Into<String>,
        display_name: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            display_name: display_name.into(),
            grip_style: WeaponGripStyle::TwoHandedHeavy,
            socket_bone_hint: "RightHand".into(),
            grip_local_offset: [0.02, -0.44, 0.06],
            grip_local_euler_rad: [0.18, 0.15, -0.12],
            mass_kg: 4.2,
            length_m: 1.15,
            reach_m: 2.25,
            base_damage: 32.0,
            attack_speed_mult: 1.0,
            stamina_cost: 12.0,
            material: MaterialKind::WoodHard,
            durability: 180.0,
            max_durability: 180.0,
            breakable: false,
            primary_anim_clip: "MeleeHorizontal".into(),
            combo_graph_id: "combo_heavy_weapon".into(),
        }
    }

    pub fn preset_wooden_club_or_bat() -> Self {
        Self {
            id: "wpn_heavy_bat".into(),
            display_name: "Heavy Bat".into(),
            grip_style: WeaponGripStyle::TwoHandedHeavy,
            socket_bone_hint: "RightHand".into(),
            grip_local_offset: [0.02, 0.04, 0.08],
            grip_local_euler_rad: [0.15, 1.25, 0.10],
            mass_kg: 1.8,
            length_m: 0.92,
            reach_m: 1.95,
            base_damage: 26.0,
            attack_speed_mult: 1.12,
            stamina_cost: 10.0,
            material: MaterialKind::WoodHard,
            durability: 80.0,
            max_durability: 80.0,
            breakable: true,
            primary_anim_clip: "MeleeHorizontal".into(),
            combo_graph_id: "combo_heavy_weapon".into(),
        }
    }
}

// ============================================================================
// 4. ATTACK TIMELINE, FRAME WINDOWS & NODE-BASED COMBO GRAPH (§4, §5)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AttackPhase {
    Startup,
    Anticipation,
    Active,
    Impact,
    Recovery,
    Exit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ComboInputKind {
    LightAttack,
    HeavyAttack,
    KickOrSpecial,
    DodgeCounter,
    AirAttack,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CombatAttackNode {
    pub node_id: String,
    pub display_name: String,
    pub animation_clip: String,
    pub socket_bone: String,
    pub total_duration_s: f32,
    pub hitbox_start_s: f32,
    pub hitbox_end_s: f32,
    pub combo_window_start_s: f32,
    pub combo_window_end_s: f32,
    pub dodge_cancel_start_s: f32,
    pub super_armor: bool,
    pub base_damage: f32,
    pub stamina_cost: f32,
    pub knockback_force: f32,
    pub launch_up: f32,
    pub hitstop_s: f32,
    pub camera_shake: f32,
    pub max_targets: usize,
    pub target_zone: HurtboxZone,
    /// Transitions: `input_kind -> (next_node_id, requires_hit_confirm)`
    pub transitions: HashMap<ComboInputKind, (String, bool)>,
}

impl CombatAttackNode {
    pub fn phase_at(&self, t: f32) -> AttackPhase {
        if t < self.hitbox_start_s * 0.5 {
            AttackPhase::Startup
        } else if t < self.hitbox_start_s {
            AttackPhase::Anticipation
        } else if t <= self.hitbox_end_s {
            let mid = (self.hitbox_start_s + self.hitbox_end_s) * 0.5;
            if (t - mid).abs() <= (self.hitbox_end_s - self.hitbox_start_s) * 0.25 {
                AttackPhase::Impact
            } else {
                AttackPhase::Active
            }
        } else if t < self.total_duration_s {
            AttackPhase::Recovery
        } else {
            AttackPhase::Exit
        }
    }

    pub fn is_hitbox_active(&self, t: f32) -> bool {
        t >= self.hitbox_start_s && t <= self.hitbox_end_s
    }

    pub fn is_combo_window_open(&self, t: f32) -> bool {
        t >= self.combo_window_start_s && t <= self.combo_window_end_s
    }

    pub fn can_dodge_cancel(&self, t: f32) -> bool {
        t >= self.dodge_cancel_start_s
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComboGraphAsset {
    pub id: String,
    pub entry_light: String,
    pub entry_heavy: String,
    /// Optional explicit entry node for `ComboInputKind::KickOrSpecial` (Mandato 11 P11).
    /// When `None`, `resolve_entry_node()` routes `KickOrSpecial` to a dedicated kick/special node
    /// or `entry_heavy` rather than aliasing `entry_light` (punch).
    #[serde(default)]
    pub entry_kick: Option<String>,
    pub nodes: HashMap<String, CombatAttackNode>,
}

#[derive(Serialize, Deserialize)]
struct StoredComboGraph {
    schema_version: u32,
    graph: ComboGraphAsset,
}

impl ComboGraphAsset {
    /// Resolves the starting attack node for a combo input from idle (Mandato 11 P11).
    /// Ensures `KickOrSpecial` never silently aliases `entry_light` when a kick or heavy node exists.
    pub fn resolve_entry_node(&self, input: ComboInputKind) -> &str {
        match input {
            ComboInputKind::LightAttack => &self.entry_light,
            ComboInputKind::HeavyAttack => &self.entry_heavy,
            ComboInputKind::KickOrSpecial => {
                if let Some(ref kick) = self.entry_kick {
                    if self.nodes.contains_key(kick) {
                        return kick;
                    }
                }
                if let Some(light_node) = self.nodes.get(&self.entry_light) {
                    if let Some((next_id, _)) =
                        light_node.transitions.get(&ComboInputKind::KickOrSpecial)
                    {
                        if self.nodes.contains_key(next_id) {
                            return next_id;
                        }
                    }
                }
                if let Some((id, _)) = self.nodes.iter().find(|(k, n)| {
                    *k != &self.entry_light
                        && (k.to_lowercase().contains("kick")
                            || n.display_name.to_lowercase().contains("kick")
                            || n.display_name.to_lowercase().contains("calcio"))
                }) {
                    return id;
                }
                if self.entry_heavy != self.entry_light
                    && self.nodes.contains_key(&self.entry_heavy)
                {
                    return &self.entry_heavy;
                }
                &self.entry_light
            }
            _ => {
                if self.nodes.contains_key(&self.entry_heavy) {
                    &self.entry_heavy
                } else {
                    &self.entry_light
                }
            }
        }
    }

    /// Validate references and attack windows before accepting authored data.
    pub fn validate(&self) -> Result<(), String> {
        if self.id.trim().is_empty() || self.nodes.is_empty() {
            return Err("A combo graph needs an id and at least one node".into());
        }
        for entry in [&self.entry_light, &self.entry_heavy] {
            if !self.nodes.contains_key(entry) {
                return Err(format!("Missing entry node '{entry}'"));
            }
        }
        if let Some(ref kick) = self.entry_kick {
            if !self.nodes.contains_key(kick) {
                return Err(format!("Missing kick entry node '{kick}'"));
            }
        }
        let mut keys: Vec<_> = self.nodes.keys().collect();
        keys.sort();
        for key in keys {
            let node = &self.nodes[key];
            if key.trim().is_empty() || node.node_id != *key {
                return Err(format!("Node key '{key}' does not match its node_id"));
            }
            if node.animation_clip.trim().is_empty() || node.socket_bone.trim().is_empty() {
                return Err(format!("Node '{key}' needs an animation clip and socket"));
            }
            let duration = node.total_duration_s;
            let valid_window = |start: f32, end: f32| {
                start.is_finite()
                    && end.is_finite()
                    && start >= 0.0
                    && start <= end
                    && end <= duration
            };
            if !duration.is_finite()
                || duration <= 0.0
                || !valid_window(node.hitbox_start_s, node.hitbox_end_s)
                || !valid_window(node.combo_window_start_s, node.combo_window_end_s)
                || !valid_window(node.dodge_cancel_start_s, node.dodge_cancel_start_s)
            {
                return Err(format!(
                    "Node '{key}' has invalid duration or timing windows"
                ));
            }
            if [
                node.base_damage,
                node.stamina_cost,
                node.knockback_force,
                node.hitstop_s,
                node.camera_shake,
            ]
            .iter()
            .any(|v| !v.is_finite() || *v < 0.0)
                || !node.launch_up.is_finite()
                || node.max_targets == 0
            {
                return Err(format!("Node '{key}' has invalid attack values"));
            }
            for (target, _) in node.transitions.values() {
                if !self.nodes.contains_key(target) {
                    return Err(format!(
                        "Node '{key}' references missing transition '{target}'"
                    ));
                }
            }
        }
        Ok(())
    }

    pub fn load_from_file(path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let stored: StoredComboGraph =
            serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        if stored.schema_version != 1 {
            return Err(format!(
                "{}: unsupported combo schema {}",
                path.display(),
                stored.schema_version
            ));
        }
        stored.graph.validate()?;
        Ok(stored.graph)
    }

    /// Write a validated graph to a temporary sibling before replacing the target.
    pub fn save_to_file(&self, path: &Path) -> Result<(), String> {
        self.validate()?;
        let stored = StoredComboGraph {
            schema_version: 1,
            graph: self.clone(),
        };
        let json =
            serde_json::to_vec_pretty(&serde_json::to_value(stored).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let filename = path
            .file_name()
            .ok_or_else(|| "Combo path has no file name".to_string())?;
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        let temp = parent.join(format!(
            ".{}.{}.tmp",
            filename.to_string_lossy(),
            uuid::Uuid::new_v4()
        ));
        let result = (|| -> Result<(), String> {
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temp)
                .map_err(|e| format!("{}: {e}", temp.display()))?;
            file.write_all(&json)
                .and_then(|_| file.sync_all())
                .map_err(|e| format!("{}: {e}", temp.display()))?;
            drop(file);
            std::fs::rename(&temp, path).map_err(|e| format!("{}: {e}", path.display()))?;
            Ok(())
        })();
        if result.is_err() {
            let _ = std::fs::remove_file(&temp);
        }
        result
    }

    /// Default unarmed martial arts / street-brawler branching combo graph:
    /// Light -> Light -> Heavy (Jab -> Cross -> Uppercut) OR Light -> Heavy (Jab -> Roundhouse Kick)!
    pub fn preset_unarmed_brawler() -> Self {
        let mut nodes = HashMap::new();
        let mut t1 = HashMap::new();
        t1.insert(ComboInputKind::LightAttack, ("unarmed_cross".into(), false));
        t1.insert(
            ComboInputKind::HeavyAttack,
            ("unarmed_roundhouse_kick".into(), false),
        );
        nodes.insert(
            "unarmed_jab".into(),
            CombatAttackNode {
                node_id: "unarmed_jab".into(),
                display_name: "Direct Jab".into(),
                animation_clip: "MeleeHorizontal".into(),
                socket_bone: "LeftHand".into(),
                total_duration_s: 0.36,
                hitbox_start_s: 0.08,
                hitbox_end_s: 0.20,
                combo_window_start_s: 0.14,
                combo_window_end_s: 0.34,
                dodge_cancel_start_s: 0.16,
                super_armor: false,
                base_damage: 14.0,
                stamina_cost: 6.0,
                knockback_force: 2.2,
                launch_up: 0.0,
                hitstop_s: 0.025,
                camera_shake: 0.07,
                max_targets: 2,
                target_zone: HurtboxZone::Head,
                transitions: t1,
            },
        );

        let mut t2 = HashMap::new();
        t2.insert(
            ComboInputKind::LightAttack,
            ("unarmed_roundhouse_kick".into(), false),
        );
        t2.insert(
            ComboInputKind::HeavyAttack,
            ("unarmed_uppercut_launch".into(), false),
        );
        nodes.insert(
            "unarmed_cross".into(),
            CombatAttackNode {
                node_id: "unarmed_cross".into(),
                display_name: "Right Cross Hook".into(),
                animation_clip: "MeleeHorizontal".into(),
                socket_bone: "RightHand".into(),
                total_duration_s: 0.42,
                hitbox_start_s: 0.10,
                hitbox_end_s: 0.24,
                combo_window_start_s: 0.18,
                combo_window_end_s: 0.40,
                dodge_cancel_start_s: 0.18,
                super_armor: false,
                base_damage: 19.0,
                stamina_cost: 8.0,
                knockback_force: 3.6,
                launch_up: 0.0,
                hitstop_s: 0.035,
                camera_shake: 0.11,
                max_targets: 2,
                target_zone: HurtboxZone::Torso,
                transitions: t2,
            },
        );

        nodes.insert(
            "unarmed_roundhouse_kick".into(),
            CombatAttackNode {
                node_id: "unarmed_roundhouse_kick".into(),
                display_name: "Spinning Roundhouse Kick".into(),
                animation_clip: "MeleeHorizontal".into(),
                socket_bone: "RightFoot".into(),
                total_duration_s: 0.56,
                hitbox_start_s: 0.14,
                hitbox_end_s: 0.34,
                combo_window_start_s: 0.28,
                combo_window_end_s: 0.52,
                dodge_cancel_start_s: 0.24,
                super_armor: true,
                base_damage: 31.0,
                stamina_cost: 14.0,
                knockback_force: 8.8,
                launch_up: 0.0,
                hitstop_s: 0.055,
                camera_shake: 0.20,
                max_targets: 4,
                target_zone: HurtboxZone::Legs,
                transitions: HashMap::new(),
            },
        );

        nodes.insert(
            "unarmed_uppercut_launch".into(),
            CombatAttackNode {
                node_id: "unarmed_uppercut_launch".into(),
                display_name: "Rising Uppercut Finisher".into(),
                animation_clip: "MeleeHorizontal".into(),
                socket_bone: "RightHand".into(),
                total_duration_s: 0.54,
                hitbox_start_s: 0.12,
                hitbox_end_s: 0.28,
                combo_window_start_s: 0.24,
                combo_window_end_s: 0.50,
                dodge_cancel_start_s: 0.22,
                super_armor: true,
                base_damage: 36.0,
                stamina_cost: 16.0,
                knockback_force: 5.5,
                launch_up: 5.2,
                hitstop_s: 0.065,
                camera_shake: 0.24,
                max_targets: 2,
                target_zone: HurtboxZone::Head,
                transitions: HashMap::new(),
            },
        );

        Self {
            id: "combo_unarmed_brawler".into(),
            entry_light: "unarmed_jab".into(),
            entry_heavy: "unarmed_roundhouse_kick".into(),
            entry_kick: Some("unarmed_roundhouse_kick".into()),
            nodes,
        }
    }

    /// Two-handed melee weapon branching combo graph using the sword/horizontal slash animation (`MeleeHorizontal`)!
    pub fn preset_heavy_weapon() -> Self {
        let mut nodes = HashMap::new();
        let mut t1 = HashMap::new();
        t1.insert(
            ComboInputKind::LightAttack,
            ("wpn_reverse_cleave".into(), false),
        );
        t1.insert(
            ComboInputKind::HeavyAttack,
            ("wpn_overhead_slam".into(), false),
        );
        nodes.insert(
            "wpn_horizontal_slash".into(),
            CombatAttackNode {
                node_id: "wpn_horizontal_slash".into(),
                display_name: "Horizontal Wide Slash".into(),
                animation_clip: "MeleeHorizontal".into(),
                socket_bone: "RightHand".into(),
                total_duration_s: 0.52,
                hitbox_start_s: 0.12,
                hitbox_end_s: 0.34,
                combo_window_start_s: 0.22,
                combo_window_end_s: 0.49,
                dodge_cancel_start_s: 0.20,
                super_armor: false,
                base_damage: 32.0,
                stamina_cost: 11.0,
                knockback_force: 4.8,
                launch_up: 0.0,
                hitstop_s: 0.04,
                camera_shake: 0.14,
                max_targets: 4,
                target_zone: HurtboxZone::Torso,
                transitions: t1,
            },
        );

        let mut t2 = HashMap::new();
        t2.insert(
            ComboInputKind::LightAttack,
            ("wpn_whirlwind_finisher".into(), false),
        );
        t2.insert(
            ComboInputKind::HeavyAttack,
            ("wpn_overhead_slam".into(), false),
        );
        nodes.insert(
            "wpn_reverse_cleave".into(),
            CombatAttackNode {
                node_id: "wpn_reverse_cleave".into(),
                display_name: "Reverse Backhand Cleave".into(),
                animation_clip: "MeleeHorizontal".into(),
                socket_bone: "RightHand".into(),
                total_duration_s: 0.54,
                hitbox_start_s: 0.12,
                hitbox_end_s: 0.35,
                combo_window_start_s: 0.24,
                combo_window_end_s: 0.50,
                dodge_cancel_start_s: 0.20,
                super_armor: false,
                base_damage: 38.0,
                stamina_cost: 13.0,
                knockback_force: 6.2,
                launch_up: 0.0,
                hitstop_s: 0.045,
                camera_shake: 0.16,
                max_targets: 4,
                target_zone: HurtboxZone::Torso,
                transitions: t2,
            },
        );

        nodes.insert(
            "wpn_overhead_slam".into(),
            CombatAttackNode {
                node_id: "wpn_overhead_slam".into(),
                display_name: "Crushing Overhead Slam".into(),
                animation_clip: "MeleeHorizontal".into(),
                socket_bone: "RightHand".into(),
                total_duration_s: 0.68,
                hitbox_start_s: 0.18,
                hitbox_end_s: 0.42,
                combo_window_start_s: 0.38,
                combo_window_end_s: 0.64,
                dodge_cancel_start_s: 0.32,
                super_armor: true,
                base_damage: 56.0,
                stamina_cost: 20.0,
                knockback_force: 10.5,
                launch_up: 0.0,
                hitstop_s: 0.075,
                camera_shake: 0.28,
                max_targets: 5,
                target_zone: HurtboxZone::Head,
                transitions: HashMap::new(),
            },
        );

        nodes.insert(
            "wpn_whirlwind_finisher".into(),
            CombatAttackNode {
                node_id: "wpn_whirlwind_finisher".into(),
                display_name: "360° Cyclone Finisher".into(),
                animation_clip: "MeleeHorizontal".into(),
                socket_bone: "RightHand".into(),
                total_duration_s: 0.66,
                hitbox_start_s: 0.12,
                hitbox_end_s: 0.48,
                combo_window_start_s: 0.44,
                combo_window_end_s: 0.62,
                dodge_cancel_start_s: 0.30,
                super_armor: true,
                base_damage: 62.0,
                stamina_cost: 22.0,
                knockback_force: 11.0,
                launch_up: 4.8,
                hitstop_s: 0.08,
                camera_shake: 0.30,
                max_targets: 8,
                target_zone: HurtboxZone::Torso,
                transitions: HashMap::new(),
            },
        );

        Self {
            id: "combo_heavy_weapon".into(),
            entry_light: "wpn_horizontal_slash".into(),
            entry_heavy: "wpn_overhead_slam".into(),
            entry_kick: Some("wpn_overhead_slam".into()),
            nodes,
        }
    }
}

// ============================================================================
// 5. SWEPT HITBOX / HURTBOX SOLVER (ANTI-TUNNELING & ANTI-DOUBLE-HIT, §6)
// ============================================================================

#[derive(Debug, Clone)]
pub struct CharacterHurtbox {
    pub owner_id: u64,
    pub zone: HurtboxZone,
    pub center: Vec3,
    pub radius: f32,
}

impl CharacterHurtbox {
    /// Generates Head, Torso, and Legs hurtboxes for a humanoid at `foot_pos`.
    pub fn humanoid_set(owner_id: u64, foot_pos: Vec3) -> [Self; 3] {
        [
            Self {
                owner_id,
                zone: HurtboxZone::Head,
                center: foot_pos + Vec3::Y * 1.58,
                radius: 0.28,
            },
            Self {
                owner_id,
                zone: HurtboxZone::Torso,
                center: foot_pos + Vec3::Y * 1.05,
                radius: 0.42,
            },
            Self {
                owner_id,
                zone: HurtboxZone::Legs,
                center: foot_pos + Vec3::Y * 0.48,
                radius: 0.36,
            },
        ]
    }
}

/// Closest distance squared between 3D line segment `a..b` and point `p`.
pub fn segment_point_dist_sq(a: Vec3, b: Vec3, p: Vec3) -> (f32, Vec3) {
    let ab = b - a;
    let len_sq = ab.length_squared();
    if len_sq < 1e-8 {
        return ((p - a).length_squared(), a);
    }
    let t = ((p - a).dot(ab) / len_sq).clamp(0.0, 1.0);
    let closest = a + ab * t;
    ((p - closest).length_squared(), closest)
}

#[derive(Debug, Clone)]
pub struct SweptHitResult {
    pub target_id: u64,
    pub zone: HurtboxZone,
    pub impact_point: Vec3,
}

/// Sweeps the complete weapon capsule from its previous pose to its current pose against
/// candidate hurtboxes, strictly excluding `attacker_id` and `already_hit_this_swing`.
/// Adaptive temporal samples cover the shaft's rotational arc as well as tip translation.
pub fn evaluate_swept_capsule_hits(
    attacker_id: u64,
    prev_base: Vec3,
    curr_base: Vec3,
    prev_tip: Vec3,
    curr_tip: Vec3,
    hitbox_radius: f32,
    max_targets: usize,
    hurtboxes: &[CharacterHurtbox],
    already_hit_this_swing: &mut HashSet<u64>,
) -> Vec<SweptHitResult> {
    let mut results = Vec::new();
    let max_endpoint_travel = prev_base
        .distance(curr_base)
        .max(prev_tip.distance(curr_tip));
    let sample_spacing = (hitbox_radius.max(0.01) * 0.45).max(0.01);
    let sample_steps = (max_endpoint_travel / sample_spacing)
        .ceil()
        .clamp(1.0, 96.0) as usize;
    for hb in hurtboxes {
        if already_hit_this_swing.len() >= max_targets {
            break;
        }
        if hb.owner_id == attacker_id || already_hit_this_swing.contains(&hb.owner_id) {
            continue;
        }
        let combined_r = hitbox_radius + hb.radius;
        let r_sq = combined_r * combined_r;
        let mut closest_dist_sq = f32::INFINITY;
        let mut closest_point = curr_tip;
        for sample in 0..=sample_steps {
            let t = sample as f32 / sample_steps as f32;
            let base = prev_base.lerp(curr_base, t);
            let tip = prev_tip.lerp(curr_tip, t);
            let (dist_sq, point) = segment_point_dist_sq(base, tip, hb.center);
            if dist_sq < closest_dist_sq {
                closest_dist_sq = dist_sq;
                closest_point = point;
            }
        }
        if closest_dist_sq <= r_sq {
            already_hit_this_swing.insert(hb.owner_id);
            results.push(SweptHitResult {
                target_id: hb.owner_id,
                zone: hb.zone,
                impact_point: closest_point,
            });
        }
    }
    results
}

// ============================================================================
// 6. DEFENSE, PARRY, DODGE & RUNTIME COMBAT CONTROLLER (§7, §8)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum DefenseActionState {
    #[default]
    None,
    Blocking,
    PerfectParryWindow,
    DodgeInvulnerable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DefenseOutcome {
    DirectHit,
    BlockedReduced,
    GuardBroken,
    PerfectParryCounter,
    PerfectDodgeEvaded,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CombatController {
    pub entity_uid: u64,
    pub life_state: CharacterLifeState,
    pub stamina: f32,
    pub max_stamina: f32,
    pub posture: f32,
    pub max_posture: f32,
    pub defense: DefenseActionState,
    pub block_held_time_s: f32,
    pub dodge_timer_s: f32,
    pub dodge_dir: Vec3,
    pub death_timer_s: f32,
    pub stun_timer_s: f32,
    pub active_node_id: Option<String>,
    pub node_elapsed_s: f32,
    pub hit_confirmed: bool,
    pub buffered_input: Option<(ComboInputKind, f32)>,
    pub hit_targets_this_swing: HashSet<u64>,
    pub weapon_in_inventory: Option<MeleeWeaponAsset>,
    pub weapon_drawn_in_hand: bool,
}

impl CombatController {
    /// Resolve the active attack against the same graph used for combat timing.
    pub fn active_attack_node<'a>(
        &self,
        graph: &'a ComboGraphAsset,
    ) -> Option<&'a CombatAttackNode> {
        graph.nodes.get(self.active_node_id.as_ref()?)
    }

    /// Interrupts the current attack cleanly when an external state takes priority (for example
    /// a stagger or knockdown reaction), dropping buffered inputs and this swing's hit budget.
    pub fn interrupt_attack(&mut self) {
        self.active_node_id = None;
        self.node_elapsed_s = 0.0;
        self.buffered_input = None;
        self.hit_targets_this_swing.clear();
        self.hit_confirmed = false;
    }

    pub fn new(entity_uid: u64) -> Self {
        Self {
            entity_uid,
            life_state: CharacterLifeState::Alive,
            stamina: 100.0,
            max_stamina: 100.0,
            posture: 100.0,
            max_posture: 100.0,
            defense: DefenseActionState::None,
            block_held_time_s: 0.0,
            dodge_timer_s: 0.0,
            dodge_dir: Vec3::ZERO,
            death_timer_s: 0.0,
            stun_timer_s: 0.0,
            active_node_id: None,
            node_elapsed_s: 0.0,
            hit_confirmed: false,
            buffered_input: None,
            hit_targets_this_swing: HashSet::new(),
            weapon_in_inventory: None,
            weapon_drawn_in_hand: false,
        }
    }

    pub fn active_weapon_or_unarmed(&self) -> MeleeWeaponAsset {
        if self.weapon_drawn_in_hand {
            if let Some(ref w) = self.weapon_in_inventory {
                return w.clone();
            }
        }
        MeleeWeaponAsset::preset_unarmed_martial()
    }

    pub fn request_attack(
        &mut self,
        input: ComboInputKind,
        graph: &ComboGraphAsset,
    ) -> Option<String> {
        if !self.life_state.can_act() || self.dodge_timer_s > 0.05 {
            return None;
        }
        if let Some(ref cur_id) = self.active_node_id {
            if let Some(node) = graph.nodes.get(cur_id) {
                if node.is_combo_window_open(self.node_elapsed_s) {
                    if let Some((next_id, need_hit)) = node.transitions.get(&input) {
                        if !*need_hit || self.hit_confirmed {
                            return self.start_node(next_id, graph);
                        }
                    }
                }
                // Buffer input for 0.22s until combo window opens!
                self.buffered_input = Some((input, 0.22));
                return None;
            }
        }
        let entry = graph.resolve_entry_node(input);
        self.start_node(entry, graph)
    }

    fn start_node(&mut self, node_id: &str, graph: &ComboGraphAsset) -> Option<String> {
        let node = graph.nodes.get(node_id)?;
        if self.stamina < node.stamina_cost * 0.4 {
            return None;
        }
        self.stamina = (self.stamina - node.stamina_cost).max(0.0);
        self.active_node_id = Some(node_id.to_string());
        self.node_elapsed_s = 0.0;
        self.hit_confirmed = false;
        self.buffered_input = None;
        self.hit_targets_this_swing.clear();
        Some(node_id.to_string())
    }

    pub fn try_dodge(&mut self, move_dir: Vec3, facing_fwd: Vec3, graph: &ComboGraphAsset) -> bool {
        if !self.life_state.can_act() || self.dodge_timer_s > 0.0 || self.stamina < 15.0 {
            return false;
        }
        if let Some(ref cur_id) = self.active_node_id {
            if let Some(node) = graph.nodes.get(cur_id) {
                if !node.can_dodge_cancel(self.node_elapsed_s) {
                    return false;
                }
            }
        }
        self.active_node_id = None;
        self.stamina = (self.stamina - 15.0).max(0.0);
        self.dodge_timer_s = 0.36;
        self.dodge_dir = if move_dir.length_squared() > 0.01 {
            move_dir.normalize()
        } else {
            -facing_fwd
        };
        self.defense = DefenseActionState::DodgeInvulnerable;
        true
    }

    pub fn update_block(&mut self, block_held: bool, dt: f32) {
        if !self.life_state.can_act() || self.dodge_timer_s > 0.0 || self.active_node_id.is_some() {
            if self.dodge_timer_s <= 0.0 {
                self.defense = DefenseActionState::None;
                self.block_held_time_s = 0.0;
            }
            return;
        }
        if block_held && self.stamina > 4.0 {
            self.block_held_time_s += dt;
            // First 0.18s of raising guard is the Perfect Parry window!
            self.defense = if self.block_held_time_s <= 0.18 {
                DefenseActionState::PerfectParryWindow
            } else {
                DefenseActionState::Blocking
            };
        } else {
            self.defense = DefenseActionState::None;
            self.block_held_time_s = 0.0;
        }
    }

    pub fn resolve_incoming_hit(&mut self, raw_damage: f32) -> (DefenseOutcome, f32) {
        if self.life_state.is_dead_or_dying() {
            return (DefenseOutcome::DirectHit, 0.0);
        }
        match self.defense {
            DefenseActionState::DodgeInvulnerable => (DefenseOutcome::PerfectDodgeEvaded, 0.0),
            DefenseActionState::PerfectParryWindow => {
                self.stamina = (self.stamina + 18.0).min(self.max_stamina);
                (DefenseOutcome::PerfectParryCounter, 0.0)
            }
            DefenseActionState::Blocking => {
                let stam_drain = raw_damage * 0.65;
                if self.stamina >= stam_drain {
                    self.stamina -= stam_drain;
                    (DefenseOutcome::BlockedReduced, raw_damage * 0.15)
                } else {
                    self.stamina = 0.0;
                    self.life_state = CharacterLifeState::Stunned;
                    self.stun_timer_s = 0.95;
                    self.defense = DefenseActionState::None;
                    (DefenseOutcome::GuardBroken, raw_damage * 0.55)
                }
            }
            DefenseActionState::None => (DefenseOutcome::DirectHit, raw_damage),
        }
    }

    pub fn trigger_death(&mut self) {
        self.life_state = CharacterLifeState::Dying;
        self.active_node_id = None;
        self.buffered_input = None;
        self.defense = DefenseActionState::None;
        self.dodge_timer_s = 0.0;
        self.death_timer_s = 2.6;
    }

    /// Begin the death lifecycle once when the owner has no health remaining.
    /// Returns true only for the transition, so callers can emit one-shot effects.
    pub fn begin_death_if_out_of_health(&mut self, health: f32) -> bool {
        if health <= 0.0 && !self.life_state.is_dead_or_dying() {
            self.trigger_death();
            true
        } else {
            false
        }
    }

    pub fn tick(&mut self, dt: f32, graph: &ComboGraphAsset) -> Option<String> {
        if !dt.is_finite() || dt < 0.0 {
            return None;
        }
        if self.life_state == CharacterLifeState::Dying {
            self.death_timer_s = (self.death_timer_s - dt).max(0.0);
            if self.death_timer_s <= 0.0 {
                self.life_state = CharacterLifeState::Dead;
            }
            return None;
        }
        if self.life_state == CharacterLifeState::Dead {
            return None;
        }
        if self.stun_timer_s > 0.0 {
            self.stun_timer_s = (self.stun_timer_s - dt).max(0.0);
            if self.stun_timer_s <= 0.0 {
                self.life_state = CharacterLifeState::Alive;
            }
        }
        if self.dodge_timer_s > 0.0 {
            self.dodge_timer_s = (self.dodge_timer_s - dt).max(0.0);
            if self.dodge_timer_s <= 0.08 && self.defense == DefenseActionState::DodgeInvulnerable {
                self.defense = DefenseActionState::None;
            }
        }
        if self.active_node_id.is_none()
            && self.defense == DefenseActionState::None
            && self.dodge_timer_s <= 0.0
        {
            self.stamina = (self.stamina + 22.0 * dt).min(self.max_stamina);
        }

        let buffered = self.buffered_input.take();
        let mut chained = None;
        if let Some(cur_id) = self.active_node_id.clone() {
            let previous_time = self.node_elapsed_s;
            self.node_elapsed_s += dt;
            if let Some(node) = graph.nodes.get(&cur_id) {
                if let Some((buf_in, remaining)) = buffered {
                    // A long frame may cross the whole window or the buffer's
                    // expiry. Process the input if the two intervals overlap.
                    let eligible_time = previous_time.max(node.combo_window_start_s);
                    if eligible_time <= self.node_elapsed_s
                        && eligible_time <= node.combo_window_end_s
                        && eligible_time - previous_time < remaining
                    {
                        if let Some((next_id, need_hit)) = node.transitions.get(&buf_in) {
                            if !*need_hit || self.hit_confirmed {
                                let next_owned = next_id.clone();
                                chained = self.start_node(&next_owned, graph);
                            }
                        }
                    }
                }
                if chained.is_none() && self.node_elapsed_s >= node.total_duration_s {
                    self.active_node_id = None;
                    self.node_elapsed_s = 0.0;
                    self.hit_targets_this_swing.clear();
                }
            } else {
                self.active_node_id = None;
            }
        }
        if chained.is_none() {
            if let Some((input, remaining)) = buffered {
                let remaining = remaining - dt;
                if remaining > 0.0 {
                    self.buffered_input = Some((input, remaining));
                }
            }
        }
        chained
    }
}

/// Evaluates material-coupled physical impact audio/VFX scale between weapon material and target surface.
pub fn compute_material_combat_feedback(
    weapon_mat: MaterialKind,
    target_mat: MaterialKind,
    matrix: &MaterialInteractionMatrix,
) -> (f32, &'static str) {
    let inter = matrix.resolve(weapon_mat, target_mat);
    let hardness_boost = (1.15 - inter.impact_absorption * 0.5).clamp(0.5, 1.3);
    let tag = match inter.effect {
        engine_physics::materials::ImpactEffectProfile::MetalSparks => "metal_clash_sparks",
        engine_physics::materials::ImpactEffectProfile::WoodSplinters => "wood_crack_splinters",
        engine_physics::materials::ImpactEffectProfile::GlassShatter => "glass_shatter_burst",
        engine_physics::materials::ImpactEffectProfile::StoneDust => "heavy_stone_dust",
        _ => "flesh_blunt_impact",
    };
    (hardness_boost, tag)
}

/// Computes exact 3D world transform of an equipped weapon attached to a skeletal bone socket.
pub fn compute_bone_socket_transform(
    character_pos: Vec3,
    character_rot: Quat,
    rig_scale: f32,
    bone_model_matrix: Option<glam::Mat4>,
    grip_offset: [f32; 3],
    grip_euler_rad: [f32; 3],
) -> (Vec3, Quat) {
    let grip_rot = Quat::from_euler(
        glam::EulerRot::YXZ,
        grip_euler_rad[1],
        grip_euler_rad[0],
        grip_euler_rad[2],
    );
    if let Some(bm) = bone_model_matrix {
        let (_, bone_rot, bone_trans) = bm.to_scale_rotation_translation();
        let socket_world_pos = character_pos + character_rot * (bone_trans * rig_scale);
        let socket_world_rot = (character_rot * bone_rot * grip_rot).normalize();
        let final_pos = socket_world_pos + socket_world_rot * Vec3::from_array(grip_offset);
        (final_pos, socket_world_rot)
    } else {
        let fallback_pos = character_pos + character_rot * Vec3::new(0.34, 1.05, 0.28);
        (fallback_pos, (character_rot * grip_rot).normalize())
    }
}

/// Generic reusable combat style archetypes (Mandato 63 §12, WS082).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CombatStyleKind {
    BalancedFighter,
    StreetBoxer,
    HeavyBrawler,
    AgileFighter,
    WeaponFighter,
    BossFighter,
    NonCombatant,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CombatStyleProfile {
    pub style: CombatStyleKind,
    pub block_reduction: f32,
    pub parry_window_s: f32,
    pub dodge_speed_scale: f32,
    pub super_armor_threshold: f32,
    pub preferred_range_m: f32,
    pub reaction_intensity_scale: f32,
    pub can_attack: bool,
}

impl CombatStyleProfile {
    pub fn preset(style: CombatStyleKind) -> Self {
        match style {
            CombatStyleKind::BalancedFighter => Self {
                style,
                block_reduction: 0.85,
                parry_window_s: 0.18,
                dodge_speed_scale: 1.0,
                super_armor_threshold: 0.0,
                preferred_range_m: 1.75,
                reaction_intensity_scale: 1.0,
                can_attack: true,
            },
            CombatStyleKind::StreetBoxer => Self {
                style,
                block_reduction: 0.80,
                parry_window_s: 0.16,
                dodge_speed_scale: 1.1,
                super_armor_threshold: 0.0,
                preferred_range_m: 1.55,
                reaction_intensity_scale: 1.0,
                can_attack: true,
            },
            CombatStyleKind::HeavyBrawler => Self {
                style,
                block_reduction: 0.90,
                parry_window_s: 0.12,
                dodge_speed_scale: 0.8,
                super_armor_threshold: 25.0,
                preferred_range_m: 1.95,
                reaction_intensity_scale: 0.75,
                can_attack: true,
            },
            CombatStyleKind::AgileFighter => Self {
                style,
                block_reduction: 0.70,
                parry_window_s: 0.22,
                dodge_speed_scale: 1.35,
                super_armor_threshold: 0.0,
                preferred_range_m: 1.65,
                reaction_intensity_scale: 1.15,
                can_attack: true,
            },
            CombatStyleKind::WeaponFighter => Self {
                style,
                block_reduction: 0.88,
                parry_window_s: 0.18,
                dodge_speed_scale: 0.95,
                super_armor_threshold: 10.0,
                preferred_range_m: 2.35,
                reaction_intensity_scale: 0.95,
                can_attack: true,
            },
            CombatStyleKind::BossFighter => Self {
                style,
                block_reduction: 0.92,
                parry_window_s: 0.15,
                dodge_speed_scale: 0.90,
                super_armor_threshold: 45.0,
                preferred_range_m: 2.20,
                reaction_intensity_scale: 0.55,
                can_attack: true,
            },
            CombatStyleKind::NonCombatant => Self {
                style,
                block_reduction: 0.50,
                parry_window_s: 0.0,
                dodge_speed_scale: 1.10,
                super_armor_threshold: 0.0,
                preferred_range_m: 0.0,
                reaction_intensity_scale: 1.35,
                can_attack: false,
            },
        }
    }
}

/// Anatomical & directional hit reaction selection (Mandato 63 WS110–WS112, §14).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AnatomicalHitReactionKind {
    LightHead,
    BackOfHead,
    LightTorso,
    HeavySideBody,
    Backstab,
    LegSweep,
    ShoulderFall,
    GuardImpact,
    GuardBreak,
}

impl AnatomicalHitReactionKind {
    pub fn canonical_clip_name(self) -> &'static str {
        match self {
            Self::LightHead => "Head Hit.fbx",
            Self::BackOfHead => "Hit On Back Of Head.fbx",
            Self::LightTorso => "Getting Hit.fbx",
            Self::HeavySideBody => "Hit On Side Of Body.fbx",
            Self::Backstab => "Hit On The Back.fbx",
            Self::LegSweep => "Hit On Legs.fbx",
            Self::ShoulderFall => "Shoulder Hit And Fall.fbx",
            Self::GuardImpact => "Reaction.fbx",
            Self::GuardBreak => "Hit Reaction.fbx",
        }
    }
}

pub fn select_hit_reaction(
    zone: HurtboxZone,
    from_behind: bool,
    intensity: f32,
    defense: DefenseOutcome,
) -> AnatomicalHitReactionKind {
    match defense {
        DefenseOutcome::BlockedReduced => return AnatomicalHitReactionKind::GuardImpact,
        DefenseOutcome::GuardBroken => return AnatomicalHitReactionKind::GuardBreak,
        _ => {}
    }
    if intensity >= 45.0 {
        return AnatomicalHitReactionKind::ShoulderFall;
    }
    match (zone, from_behind) {
        (HurtboxZone::Head, true) => AnatomicalHitReactionKind::BackOfHead,
        (HurtboxZone::Head, false) => AnatomicalHitReactionKind::LightHead,
        (HurtboxZone::Legs, _) => AnatomicalHitReactionKind::LegSweep,
        (_, true) => AnatomicalHitReactionKind::Backstab,
        (HurtboxZone::Torso, false) if intensity >= 25.0 => AnatomicalHitReactionKind::HeavySideBody,
        _ => AnatomicalHitReactionKind::LightTorso,
    }
}

/// Bounded Motion Warping policy (Mandato 63 WS073, §10): never teleports arbitrarily.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct MotionWarpingPolicy {
    pub max_translation_m: f32,
    pub max_rotation_deg: f32,
    pub max_speed_m_s: f32,
    pub max_assist_distance_m: f32,
    pub assist_window_s: f32,
    pub respect_collisions: bool,
}

impl Default for MotionWarpingPolicy {
    fn default() -> Self {
        Self {
            max_translation_m: 1.4,
            max_rotation_deg: 95.0,
            max_speed_m_s: 8.5,
            max_assist_distance_m: 2.6,
            assist_window_s: 0.22,
            respect_collisions: true,
        }
    }
}

pub fn compute_motion_warp_step(
    attacker_pos: Vec3,
    target_pos: Vec3,
    desired_stop_distance_m: f32,
    dt_s: f32,
    policy: &MotionWarpingPolicy,
) -> Vec3 {
    let to_target = Vec3::new(target_pos.x - attacker_pos.x, 0.0, target_pos.z - attacker_pos.z);
    let dist = to_target.length();
    if dist <= desired_stop_distance_m || dist > policy.max_assist_distance_m || dist < 1e-4 {
        return Vec3::ZERO;
    }
    let gap = (dist - desired_stop_distance_m).min(policy.max_translation_m);
    let max_step = policy.max_speed_m_s * dt_s.max(0.0);
    to_target / dist * gap.min(max_step)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum GrapplingState {
    #[default]
    None,
    Initiating,
    Locked,
    Releasing,
    StandbyUnsupported,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AirCombatState {
    #[default]
    Grounded,
    Launched,
    Juggled,
    Recovering,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combo_assets_round_trip_and_reject_invalid_overwrites() {
        let dir =
            std::env::temp_dir().join(format!("red-dragon-combo-test-{}", uuid::Uuid::new_v4()));
        let path = dir.join("combo.json");
        let mut graph = ComboGraphAsset::preset_unarmed_brawler();
        ComboGraphAsset::preset_heavy_weapon().validate().unwrap();
        graph
            .nodes
            .get_mut(&graph.entry_light)
            .unwrap()
            .animation_clip = "CustomPunch".into();
        graph.save_to_file(&path).unwrap();
        let loaded = ComboGraphAsset::load_from_file(&path).unwrap();
        assert_eq!(
            loaded.nodes[&loaded.entry_light].animation_clip,
            "CustomPunch"
        );

        // A second valid save replaces the original, including on Windows.
        graph
            .nodes
            .get_mut(&graph.entry_light)
            .unwrap()
            .animation_clip = "SecondPunch".into();
        graph.save_to_file(&path).unwrap();
        let before_invalid_save = std::fs::read(&path).unwrap();
        assert_eq!(
            ComboGraphAsset::load_from_file(&path).unwrap().nodes[&graph.entry_light]
                .animation_clip,
            "SecondPunch"
        );
        graph
            .nodes
            .get_mut(&graph.entry_light)
            .unwrap()
            .hitbox_end_s = -1.0;
        assert!(graph.save_to_file(&path).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), before_invalid_save);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);

        let mut stored: serde_json::Value = serde_json::from_slice(&before_invalid_save).unwrap();
        stored["schema_version"] = 999.into();
        std::fs::write(&path, serde_json::to_vec(&stored).unwrap()).unwrap();
        assert!(ComboGraphAsset::load_from_file(&path)
            .unwrap_err()
            .contains("unsupported combo schema"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn combo_validation_rejects_dangling_transitions_and_nonfinite_values() {
        let mut graph = ComboGraphAsset::preset_unarmed_brawler();
        graph.entry_light = "missing".into();
        assert!(graph.validate().is_err());
        graph = ComboGraphAsset::preset_unarmed_brawler();
        graph
            .nodes
            .get_mut(&graph.entry_light)
            .unwrap()
            .transitions
            .insert(ComboInputKind::HeavyAttack, ("missing".into(), false));
        assert!(graph.validate().is_err());
        graph = ComboGraphAsset::preset_unarmed_brawler();
        graph.nodes.get_mut(&graph.entry_light).unwrap().base_damage = f32::NAN;
        assert!(graph.validate().is_err());
    }

    #[test]
    fn zero_health_begins_death_once_and_does_not_restart_the_timer() {
        let graph = ComboGraphAsset::preset_unarmed_brawler();
        let mut ctrl = CombatController::new(1);
        assert!(!ctrl.begin_death_if_out_of_health(1.0));
        ctrl.request_attack(ComboInputKind::LightAttack, &graph);
        assert!(ctrl.begin_death_if_out_of_health(0.0));
        assert_eq!(ctrl.life_state, CharacterLifeState::Dying);
        assert!(ctrl.active_node_id.is_none());
        assert!(ctrl
            .request_attack(ComboInputKind::LightAttack, &graph)
            .is_none());
        ctrl.tick(1.0, &graph);
        let remaining = ctrl.death_timer_s;
        assert!(!ctrl.begin_death_if_out_of_health(0.0));
        assert_eq!(ctrl.death_timer_s, remaining);
        ctrl.tick(remaining + 0.01, &graph);
        assert_eq!(ctrl.life_state, CharacterLifeState::Dead);
        assert!(!ctrl.begin_death_if_out_of_health(0.0));
    }

    #[test]
    fn active_attack_node_uses_the_graph_supplied_by_the_caller() {
        let mut first = ComboGraphAsset::preset_unarmed_brawler();
        let mut second = first.clone();
        let id = first.entry_light.clone();
        first.nodes.get_mut(&id).unwrap().animation_clip = "Punch".into();
        second.nodes.get_mut(&id).unwrap().animation_clip = "WeaponSwing".into();
        let mut ctrl = CombatController::new(1);
        assert!(ctrl.active_attack_node(&first).is_none());
        ctrl.request_attack(ComboInputKind::LightAttack, &first);
        assert_eq!(
            ctrl.active_attack_node(&first).unwrap().animation_clip,
            "Punch"
        );
        assert_eq!(
            ctrl.active_attack_node(&second).unwrap().animation_clip,
            "WeaponSwing"
        );
        second.nodes.remove(&id);
        assert!(ctrl.active_attack_node(&second).is_none());
    }
    use crate::camera::Camera;
    use crate::player_controller::{PlayerController, PlayerInput};

    #[test]
    fn test_swept_hitbox_no_double_hit_and_excludes_owner() {
        let mut hit_set = HashSet::new();
        let mut hbs = Vec::new();
        hbs.extend(CharacterHurtbox::humanoid_set(1, Vec3::ZERO)); // attacker
        hbs.extend(CharacterHurtbox::humanoid_set(2, Vec3::new(0.0, 0.0, 1.2))); // enemy

        let hits = evaluate_swept_capsule_hits(
            1,
            Vec3::new(0.0, 1.1, 0.2),
            Vec3::new(0.0, 1.1, 0.2),
            Vec3::new(-1.2, 1.1, 1.2),
            Vec3::new(1.2, 1.1, 1.2),
            0.25,
            4,
            &hbs,
            &mut hit_set,
        );
        assert_eq!(
            hits.len(),
            1,
            "Must hit enemy exactly once across its 3 hurtboxes and ignore owner"
        );
        assert_eq!(hits[0].target_id, 2);

        // Second frame of same swing must NOT damage target 2 again!
        let hits_frame_2 = evaluate_swept_capsule_hits(
            1,
            Vec3::new(0.0, 1.1, 0.2),
            Vec3::new(0.0, 1.1, 0.2),
            Vec3::new(-0.5, 1.1, 1.2),
            Vec3::new(1.2, 1.1, 1.2),
            0.25,
            4,
            &hbs,
            &mut hit_set,
        );
        assert!(
            hits_frame_2.is_empty(),
            "Single attack swing must not multi-hit same enemy"
        );
    }

    #[test]
    fn swing_target_limit_is_shared_across_frames() {
        let mut hit_set = HashSet::new();
        let target_a = CharacterHurtbox::humanoid_set(2, Vec3::new(-1.0, 0.0, 1.0));
        let target_b = CharacterHurtbox::humanoid_set(3, Vec3::new(1.0, 0.0, 1.0));
        let first = evaluate_swept_capsule_hits(
            1,
            Vec3::new(-1.0, 1.0, 0.8),
            Vec3::new(-1.0, 1.0, 0.8),
            Vec3::new(-1.0, 1.0, 0.8),
            Vec3::new(-1.0, 1.0, 1.0),
            0.2,
            1,
            &target_a,
            &mut hit_set,
        );
        assert_eq!(first.len(), 1);
        let second = evaluate_swept_capsule_hits(
            1,
            Vec3::new(1.0, 1.0, 0.8),
            Vec3::new(1.0, 1.0, 0.8),
            Vec3::new(1.0, 1.0, 0.8),
            Vec3::new(1.0, 1.0, 1.0),
            0.2,
            1,
            &target_b,
            &mut hit_set,
        );
        assert!(
            second.is_empty(),
            "the target budget applies to the whole swing, not each frame"
        );
        assert_eq!(hit_set.len(), 1);
        hit_set.clear(); // A new attack has its own budget.
        let next_swing = evaluate_swept_capsule_hits(
            1,
            Vec3::new(1.0, 1.0, 0.8),
            Vec3::new(1.0, 1.0, 0.8),
            Vec3::new(1.0, 1.0, 0.8),
            Vec3::new(1.0, 1.0, 1.0),
            0.2,
            1,
            &target_b,
            &mut hit_set,
        );
        assert_eq!(next_swing.len(), 1);
    }

    #[test]
    fn swept_weapon_capsule_detects_targets_along_rotational_arc() {
        let mut hit_set = HashSet::new();
        let target = CharacterHurtbox {
            owner_id: 2,
            zone: HurtboxZone::Torso,
            center: Vec3::new(1.06, 1.1, 1.06),
            radius: 0.10,
        };
        let hits = evaluate_swept_capsule_hits(
            1,
            Vec3::new(1.5, 1.1, 0.0),
            Vec3::new(0.0, 1.1, 1.5),
            Vec3::new(3.0, 1.1, 0.0),
            Vec3::new(0.0, 1.1, 3.0),
            0.08,
            1,
            &[target],
            &mut hit_set,
        );

        assert_eq!(
            hits.len(),
            1,
            "rotating shaft must hit a hurtbox on its swept arc"
        );
        assert_eq!(hits[0].target_id, 2);
    }

    #[test]
    fn interrupt_attack_clears_combo_buffer_and_swing_hit_state() {
        let mut controller = CombatController::new(1);
        controller.active_node_id = Some("jab".into());
        controller.node_elapsed_s = 0.3;
        controller.buffered_input = Some((ComboInputKind::HeavyAttack, 0.2));
        controller.hit_targets_this_swing.insert(2);
        controller.hit_confirmed = true;

        controller.interrupt_attack();

        assert!(controller.active_node_id.is_none());
        assert_eq!(controller.node_elapsed_s, 0.0);
        assert!(controller.buffered_input.is_none());
        assert!(controller.hit_targets_this_swing.is_empty());
        assert!(!controller.hit_confirmed);
    }

    #[test]
    fn test_combo_input_buffering_parry_dodge_and_death_lockout() {
        let graph = ComboGraphAsset::preset_heavy_weapon();
        let mut ctrl = CombatController::new(1);

        let started = ctrl.request_attack(ComboInputKind::LightAttack, &graph);
        assert_eq!(started.as_deref(), Some("wpn_horizontal_slash"));

        // Buffer next LightAttack early at t=0.05s (before combo_window_start_s = 0.22s)
        ctrl.tick(0.05, &graph);
        assert!(ctrl
            .request_attack(ComboInputKind::LightAttack, &graph)
            .is_none());
        assert!(ctrl.buffered_input.is_some());

        // Advance into combo window -> buffered input automatically chains to `wpn_reverse_cleave`!
        let chained = ctrl.tick(0.20, &graph);
        assert_eq!(chained.as_deref(), Some("wpn_reverse_cleave"));

        // Death locks out all attacks & dodges
        ctrl.trigger_death();
        assert!(ctrl.life_state.is_dead_or_dying());
        assert!(ctrl
            .request_attack(ComboInputKind::LightAttack, &graph)
            .is_none());
        assert!(!ctrl.try_dodge(Vec3::Z, Vec3::Z, &graph));
    }

    #[test]
    fn buffered_combo_uses_window_crossed_during_a_long_frame() {
        let mut graph = ComboGraphAsset::preset_heavy_weapon();
        let entry = graph.entry_light.clone();
        let next = graph.nodes[&entry].transitions[&ComboInputKind::LightAttack]
            .0
            .clone();
        let node = graph.nodes.get_mut(&entry).unwrap();
        node.total_duration_s = 0.8;
        node.combo_window_start_s = 0.20;
        node.combo_window_end_s = 0.25;

        let mut ctrl = CombatController::new(1);
        ctrl.request_attack(ComboInputKind::LightAttack, &graph);
        ctrl.tick(0.05, &graph);
        ctrl.request_attack(ComboInputKind::LightAttack, &graph);
        // The input expires at attack time .27, but the window opens at .20.
        assert_eq!(ctrl.tick(0.30, &graph).as_deref(), Some(next.as_str()));

        // Expiration before the window must not create a late combo.
        graph.nodes.get_mut(&entry).unwrap().combo_window_start_s = 0.30;
        graph.nodes.get_mut(&entry).unwrap().combo_window_end_s = 0.35;
        let mut ctrl = CombatController::new(2);
        ctrl.request_attack(ComboInputKind::LightAttack, &graph);
        ctrl.tick(0.05, &graph);
        ctrl.request_attack(ComboInputKind::LightAttack, &graph);
        assert!(ctrl.tick(0.30, &graph).is_none());
        assert_eq!(ctrl.active_node_id.as_deref(), Some(entry.as_str()));

        // A hit-confirm transition must still wait for a confirmed hit.
        let node = graph.nodes.get_mut(&entry).unwrap();
        node.combo_window_start_s = 0.20;
        node.combo_window_end_s = 0.35;
        node.transitions
            .get_mut(&ComboInputKind::LightAttack)
            .unwrap()
            .1 = true;
        let mut ctrl = CombatController::new(3);
        ctrl.request_attack(ComboInputKind::LightAttack, &graph);
        ctrl.tick(0.05, &graph);
        ctrl.request_attack(ComboInputKind::LightAttack, &graph);
        assert!(ctrl.tick(0.16, &graph).is_none());
        ctrl.hit_confirmed = true;
        assert_eq!(ctrl.tick(0.01, &graph).as_deref(), Some(next.as_str()));
    }

    #[test]
    fn test_jump_apex_consistency_across_30_60_120_144_fps() {
        let measure_apex = |fps: f32| -> f32 {
            let mut pc = PlayerController::default();
            let mut cam = Camera::default();
            let dt = 1.0 / fps;
            let mut max_y = 0.0_f32;
            for frame in 0..(fps as usize * 2) {
                let input = PlayerInput {
                    forward: 0.0,
                    right: 0.0,
                    jump: frame < (fps as usize / 2), // hold Space for 0.5s: must jump ONCE, never fly!
                    sprint: false,
                };
                pc.update(input, dt, &mut cam);
                max_y = max_y.max(pc.position.y);
            }
            max_y
        };

        let h30 = measure_apex(30.0);
        let h60 = measure_apex(60.0);
        let h120 = measure_apex(120.0);
        let h144 = measure_apex(144.0);

        assert!(
            h60 > 0.8 && h60 < 1.35,
            "Natural jump height expected (~1.0m), got {h60}"
        );
        assert!(
            (h30 - h144).abs() < 0.02,
            "Jump height must match across 30..144 FPS: 30={h30}, 144={h144}"
        );
        assert!((h60 - h120).abs() < 0.01, "60={h60}, 120={h120}");
    }

    #[test]
    fn test_100_combatants_benchmark() {
        let graph = ComboGraphAsset::preset_unarmed_brawler();
        let mut fighters: Vec<CombatController> = (0..100).map(CombatController::new).collect();
        for f in &mut fighters {
            f.request_attack(ComboInputKind::LightAttack, &graph);
        }
        let start = std::time::Instant::now();
        for _ in 0..10 {
            for f in &mut fighters {
                f.tick(1.0 / 60.0, &graph);
            }
        }
        let avg_frame = start.elapsed() / 10;
        assert!(
            avg_frame.as_micros() < 2_000,
            "100 combatants tick took {:?}",
            avg_frame
        );
    }

    #[test]
    fn npc_vs_npc_and_group_combat_share_the_same_combat_framework() {
        let unarmed = ComboGraphAsset::preset_unarmed_brawler();
        let weapon = ComboGraphAsset::preset_heavy_weapon();
        let mut npc_a = CombatController::new(101);
        let mut npc_b = CombatController::new(202);
        npc_b.weapon_in_inventory = Some(MeleeWeaponAsset::preset_two_handed_instrument_weapon(
            "guitar", "Explorer",
        ));
        npc_b.weapon_drawn_in_hand = true;

        // NPC A attacks NPC B using the exact same CombatController API (zero player controller!)
        assert!(npc_a
            .request_attack(ComboInputKind::LightAttack, &unarmed)
            .is_some());
        npc_a.tick(0.12, &unarmed); // advance into active hitbox frames
        let node = npc_a.active_attack_node(&unarmed).unwrap().clone();
        assert!(node.is_hitbox_active(npc_a.node_elapsed_s));

        let hurtboxes = CharacterHurtbox::humanoid_set(202, Vec3::new(0.0, 0.0, 1.1));
        let hits = evaluate_swept_capsule_hits(
            101,
            Vec3::new(0.0, 1.1, 0.2),
            Vec3::new(0.0, 1.1, 0.4),
            Vec3::new(0.0, 1.1, 1.0),
            Vec3::new(0.0, 1.1, 1.4),
            0.35,
            node.max_targets,
            &hurtboxes,
            &mut npc_a.hit_targets_this_swing,
        );
        assert_eq!(hits.len(), 1);
        // NPC B blocks -> reduced damage via same defense resolver
        npc_b.update_block(true, 0.25);
        let (outcome, dmg) = npc_b.resolve_incoming_hit(node.base_damage);
        assert_eq!(outcome, DefenseOutcome::BlockedReduced);
        assert!(dmg < node.base_damage);

        // NPC B counter-attacks with weapon combo
        assert!(npc_b
            .request_attack(ComboInputKind::LightAttack, &weapon)
            .is_some());
        assert!(npc_b.active_attack_node(&weapon).is_some());
    }

    #[test]
    fn kick_and_punch_resolve_to_distinct_attack_nodes() {
        let mut graph = ComboGraphAsset::preset_unarmed_brawler();
        let mut ctrl = CombatController::new(1);
        let punch = ctrl
            .request_attack(ComboInputKind::LightAttack, &graph)
            .expect("punch must start");
        ctrl.interrupt_attack();
        let kick = ctrl
            .request_attack(ComboInputKind::KickOrSpecial, &graph)
            .expect("kick must start");
        assert_ne!(punch, kick, "KickOrSpecial must not alias LightAttack");

        // Even for legacy JSON graphs without `entry_kick`, KickOrSpecial must still pick a distinct kick/heavy node
        graph.entry_kick = None;
        ctrl.interrupt_attack();
        let legacy_kick = ctrl
            .request_attack(ComboInputKind::KickOrSpecial, &graph)
            .expect("legacy kick must start");
        assert_ne!(
            punch, legacy_kick,
            "Legacy graph KickOrSpecial must not alias LightAttack"
        );
    }

    #[test]
    fn combat_styles_hit_reactions_and_motion_warp_bounds() {
        let boss = CombatStyleProfile::preset(CombatStyleKind::BossFighter);
        let civ = CombatStyleProfile::preset(CombatStyleKind::NonCombatant);
        assert!(boss.can_attack && boss.super_armor_threshold > 0.0);
        assert!(!civ.can_attack);

        assert_eq!(
            select_hit_reaction(HurtboxZone::Head, true, 15.0, DefenseOutcome::DirectHit),
            AnatomicalHitReactionKind::BackOfHead
        );
        assert_eq!(
            select_hit_reaction(HurtboxZone::Legs, false, 15.0, DefenseOutcome::DirectHit),
            AnatomicalHitReactionKind::LegSweep
        );
        assert_eq!(
            select_hit_reaction(HurtboxZone::Torso, false, 50.0, DefenseOutcome::DirectHit),
            AnatomicalHitReactionKind::ShoulderFall
        );

        let policy = MotionWarpingPolicy::default();
        // Beyond max_assist_distance_m -> zero warp (allows whiff!)
        let far = compute_motion_warp_step(Vec3::ZERO, Vec3::new(0.0, 0.0, 5.0), 1.0, 0.016, &policy);
        assert_eq!(far, Vec3::ZERO);
        // Within assist range -> bounded step
        let near = compute_motion_warp_step(Vec3::ZERO, Vec3::new(0.0, 0.0, 2.0), 1.0, 0.016, &policy);
        assert!(near.z > 0.0 && near.z <= policy.max_speed_m_s * 0.016 + 1e-5);
    }
}
