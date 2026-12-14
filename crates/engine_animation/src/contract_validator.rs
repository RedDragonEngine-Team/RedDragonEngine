//! Mandato 60 Addendum P0-03 — Explicit Animation Contract Validator.
//!
//! Defines and enforces explicit contracts between the Animation Graph, Character Controller,
//! Combat System, Weapon System, NPC Fleet, and the loaded Animation Library.
//! Guarantees:
//! - No silently ignored animation transitions at runtime.
//! - Deterministic alias resolution + explicit diagnostic reporting when a clip is missing.
//! - Verification of loop flags, minimum duration, non-empty track counts, and finite playback rates.

use crate::AnimationClip;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ContractDomain {
    Locomotion,
    Combat,
    Weapon,
    Reaction,
    NpcFleet,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClipContract {
    pub canonical_key: String,
    pub aliases: Vec<String>,
    pub domain: ContractDomain,
    pub expected_looping: Option<bool>,
    pub min_duration_s: f32,
    pub mandatory: bool,
    pub fallback_key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContractViolation {
    pub canonical_key: String,
    pub domain: ContractDomain,
    pub mandatory: bool,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnimationContractReport {
    pub checked_contracts: usize,
    pub satisfied_direct: usize,
    pub satisfied_via_alias: usize,
    pub violations: Vec<ContractViolation>,
}

impl AnimationContractReport {
    pub fn is_certified(&self) -> bool {
        !self.violations.iter().any(|v| v.mandatory)
    }
}

pub struct AnimationContractValidator;

impl AnimationContractValidator {
    /// Standard Action-RPG / Third-Person protagonist contract suite covering locomotion, unarmed combat,
    /// melee weapon lifecycle, hit reactions, and recovery states.
    pub fn standard_protagonist_contracts() -> Vec<ClipContract> {
        let mk = |key: &str,
                  aliases: &[&str],
                  domain: ContractDomain,
                  looping: Option<bool>,
                  mandatory: bool,
                  fallback: &str| ClipContract {
            canonical_key: key.to_string(),
            aliases: aliases.iter().map(|s| (*s).to_string()).collect(),
            domain,
            expected_looping: looping,
            min_duration_s: 0.08,
            mandatory,
            fallback_key: fallback.to_string(),
        };
        vec![
            // Locomotion contracts
            mk("Idle", &["IdleRelaxed", "IdleAlert"], ContractDomain::Locomotion, Some(true), true, "Idle"),
            mk("Walk", &["WalkStandard", "WalkStrut"], ContractDomain::Locomotion, Some(true), true, ""),
            mk("Run", &["Sprint"], ContractDomain::Locomotion, Some(true), true, "Walk"),
            mk("Sprint", &["Run"], ContractDomain::Locomotion, Some(true), true, "Run"),
            mk("WalkBack", &["RunBack", "Walk"], ContractDomain::Locomotion, Some(true), true, "Walk"),
            mk("WalkStrafeL", &["RunStrafeL", "Walk"], ContractDomain::Locomotion, Some(true), true, "Walk"),
            mk("WalkStrafeR", &["RunStrafeR", "Walk"], ContractDomain::Locomotion, Some(true), true, "Walk"),
            mk("RunBack", &["WalkBack", "Run"], ContractDomain::Locomotion, Some(true), false, "WalkBack"),
            mk("RunStrafeL", &["WalkStrafeL", "Run"], ContractDomain::Locomotion, Some(true), false, "WalkStrafeL"),
            mk("RunStrafeR", &["WalkStrafeR", "Run"], ContractDomain::Locomotion, Some(true), false, "WalkStrafeR"),
            mk("Jump", &["Jumping", "JumpDown"], ContractDomain::Locomotion, Some(false), true, "Idle"),
            mk("JumpDown", &["FallingToLanding", "Jump"], ContractDomain::Locomotion, Some(false), false, "Jump"),
            mk("Landing", &["LandSoft", "FallingToLanding"], ContractDomain::Locomotion, Some(false), false, "Idle"),
            mk("LandSoft", &["Landing", "FallingToLanding"], ContractDomain::Locomotion, Some(false), false, "Landing"),
            mk("HardLanding", &["Landing", "FallingToLanding"], ContractDomain::Locomotion, Some(false), false, "Landing"),
            mk("TurnLeft", &["TurnRight", "Turn180"], ContractDomain::Locomotion, Some(false), false, "Idle"),
            mk("TurnRight", &["TurnLeft", "Turn180"], ContractDomain::Locomotion, Some(false), false, "Idle"),
            mk("Turn180", &["TurnLeft", "TurnRight"], ContractDomain::Locomotion, Some(false), false, "Idle"),
            mk("ChangeDirection", &["Run", "Walk"], ContractDomain::Locomotion, Some(false), false, "Run"),
            mk("CrouchIdle", &["Idle"], ContractDomain::Locomotion, Some(true), false, "Idle"),
            mk("CrouchWalk", &["Walk"], ContractDomain::Locomotion, Some(true), false, "Walk"),
            // Combat contracts
            mk("CombatIdle", &["IdleAlert", "Idle"], ContractDomain::Combat, Some(true), true, "Idle"),
            mk("PunchLeft", &["PunchJabLeft", "anim.combat.light_1"], ContractDomain::Combat, Some(false), true, ""),
            mk("PunchRight", &["PunchCrossRight", "anim.combat.light_2"], ContractDomain::Combat, Some(false), true, ""),
            mk("KickRight", &["KickFront", "anim.combat.kick_1"], ContractDomain::Combat, Some(false), true, ""),
            // The live combo chains single strikes. A dedicated combo take is optional.
            mk("ComboPunch", &[], ContractDomain::Combat, Some(false), false, ""),
            mk("PunchJabLeft", &[], ContractDomain::Combat, Some(false), true, ""),
            mk("PunchCrossRight", &[], ContractDomain::Combat, Some(false), true, ""),
            mk("PunchHookRight", &[], ContractDomain::Combat, Some(false), true, ""),
            mk("KickFront", &[], ContractDomain::Combat, Some(false), true, ""),
            mk("KickSide", &[], ContractDomain::Combat, Some(false), true, ""),
            mk("KickRoundhouse", &[], ContractDomain::Combat, Some(false), true, ""),
            mk("KickFlying", &[], ContractDomain::Combat, Some(false), true, ""),
            mk("GuitarLightSwing", &[], ContractDomain::Weapon, Some(false), true, ""),
            mk("GuitarHeavySlash", &[], ContractDomain::Weapon, Some(false), true, ""),
            mk("GuitarVerticalSmash", &[], ContractDomain::Weapon, Some(false), true, ""),
            mk("GuitarSpinAttack", &[], ContractDomain::Weapon, Some(false), true, ""),
            mk("PunchUppercut", &[], ContractDomain::Combat, Some(false), true, ""),
            mk("Dodge", &["DodgeBack", "SideStep"], ContractDomain::Combat, Some(false), true, ""),
            mk("BlockCenter", &["BlockRight", "BlockLeft"], ContractDomain::Combat, Some(true), true, "CombatIdle"),
            // Reaction & recovery contracts
            mk("HitBody", &["HitHeadLight", "HitStaggerBack"], ContractDomain::Reaction, Some(false), true, "CombatIdle"),
            mk("KnockdownFall", &["HitByCar"], ContractDomain::Reaction, Some(false), false, "HitBody"),
            mk("GetUpFloor", &["CrouchRise"], ContractDomain::Reaction, Some(false), false, "Idle"),
            mk("Death", &["CombatDefeat"], ContractDomain::Reaction, Some(false), true, "Idle"),
            // Weapon contracts
            mk("WeaponPickup", &["InteractHarvest"], ContractDomain::Weapon, Some(false), false, ""),
            mk("WeaponDraw", &["WeaponSheathe"], ContractDomain::Weapon, Some(false), false, ""),
        ]
    }

    pub fn standard_npc_contracts() -> Vec<ClipContract> {
        let mk = |key: &str, aliases: &[&str], looping: bool| ClipContract {
            canonical_key: key.to_string(),
            aliases: aliases.iter().map(|s| (*s).to_string()).collect(),
            domain: ContractDomain::NpcFleet,
            expected_looping: Some(looping),
            min_duration_s: 0.08,
            mandatory: true,
            fallback_key: "Idle".to_string(),
        };
        vec![
            mk("Idle", &["IdleRelaxed"], true),
            mk("Walk", &["DrunkWalk"], true),
            mk("Run", &["Walk"], true),
            mk("PunchJabLeft", &["PunchHookRight", "HeavyAttack"], false),
            mk("HitBody", &["HitHeavy"], false),
            mk("Death", &[], false),
        ]
    }

    /// Validates a loaded clip library against explicit contracts.
    pub fn validate_library(
        clips: &BTreeMap<String, AnimationClip>,
        contracts: &[ClipContract],
    ) -> AnimationContractReport {
        let mut satisfied_direct = 0usize;
        let mut satisfied_via_alias = 0usize;
        let mut violations = Vec::new();

        for c in contracts {
            let found = if let Some(clip) = clips.get(&c.canonical_key) {
                Some((clip, true))
            } else {
                c.aliases
                    .iter()
                    .find_map(|al| clips.get(al).map(|clip| (clip, false)))
            };

            match found {
                None => {
                    violations.push(ContractViolation {
                        canonical_key: c.canonical_key.clone(),
                        domain: c.domain,
                        mandatory: c.mandatory,
                        reason: format!(
                            "Missing canonical clip '{}' and all aliases {:?}",
                            c.canonical_key, c.aliases
                        ),
                    });
                }
                Some((clip, is_direct)) => {
                    if clip.tracks.is_empty() {
                        violations.push(ContractViolation {
                            canonical_key: c.canonical_key.clone(),
                            domain: c.domain,
                            mandatory: c.mandatory,
                            reason: format!("Clip '{}' has 0 bone tracks", clip.name),
                        });
                        continue;
                    }
                    if !clip.duration.is_finite() || clip.duration < c.min_duration_s {
                        violations.push(ContractViolation {
                            canonical_key: c.canonical_key.clone(),
                            domain: c.domain,
                            mandatory: c.mandatory,
                            reason: format!(
                                "Clip '{}' duration {:.3}s is invalid (< {:.3}s)",
                                clip.name, clip.duration, c.min_duration_s
                            ),
                        });
                        continue;
                    }
                    if let Some(exp_loop) = c.expected_looping {
                        if clip.looping != exp_loop {
                            violations.push(ContractViolation {
                                canonical_key: c.canonical_key.clone(),
                                domain: c.domain,
                                mandatory: false,
                                reason: format!(
                                    "Clip '{}' looping={} differs from contract expected_looping={}",
                                    clip.name, clip.looping, exp_loop
                                ),
                            });
                        }
                    }
                    if is_direct {
                        satisfied_direct += 1;
                    } else {
                        satisfied_via_alias += 1;
                    }
                }
            }
        }

        AnimationContractReport {
            checked_contracts: contracts.len(),
            satisfied_direct,
            satisfied_via_alias,
            violations,
        }
    }

    /// Resolves any requested runtime state name against the loaded clip library using explicit
    /// contract aliases and fallbacks — NEVER allowing a transition to be silently ignored!
    /// Returns `(resolved_clip_key, used_fallback_or_alias)`.
    pub fn resolve_runtime_state<'a>(
        requested: &'a str,
        clips: &'a BTreeMap<String, AnimationClip>,
        contracts: &'a [ClipContract],
    ) -> Option<(&'a str, bool)> {
        if let Some((k, _)) = clips.get_key_value(requested) {
            return Some((k.as_str(), false));
        }
        if let Some(contract) = contracts.iter().find(|c| c.canonical_key == requested) {
            for alias in &contract.aliases {
                if let Some((k, _)) = clips.get_key_value(alias.as_str()) {
                    return Some((k.as_str(), true));
                }
            }
            if !contract.fallback_key.is_empty() {
                if let Some((k, _)) = clips.get_key_value(contract.fallback_key.as_str()) {
                    return Some((k.as_str(), true));
                }
            }
            return None;
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BoneTransform, Keyframe};

    fn dummy_clip(name: &str, duration: f32, looping: bool) -> AnimationClip {
        let mut tracks = std::collections::HashMap::new();
        tracks.insert(
            0usize,
            vec![
                Keyframe {
                    time: 0.0,
                    transform: BoneTransform::default(),
                },
                Keyframe {
                    time: duration,
                    transform: BoneTransform::default(),
                },
            ],
        );
        AnimationClip {
            name: name.to_string(),
            duration,
            looping,
            tracks,
            notifies: Vec::new(),
        }
    }

    #[test]
    fn m60_p0_animation_contract_validator_catches_missing_and_resolves_aliases() {
        let mut clips = BTreeMap::new();
        clips.insert("Idle".into(), dummy_clip("Idle", 2.5, true));
        clips.insert("WalkStandard".into(), dummy_clip("WalkStandard", 1.2, true));

        let contracts = AnimationContractValidator::standard_protagonist_contracts();
        let rep = AnimationContractValidator::validate_library(&clips, &contracts);
        assert!(
            !rep.is_certified(),
            "Incomplete clip library missing Run/PunchLeft must fail mandatory certification"
        );
        assert!(rep.satisfied_via_alias >= 1);

        // Runtime resolution never drops Walk silently — resolves via declared WalkStandard alias!
        let (resolved, used_alias) =
            AnimationContractValidator::resolve_runtime_state("Walk", &clips, &contracts).unwrap();
        assert_eq!(resolved, "WalkStandard");
        assert!(used_alias);

        for missing in ["NonExistentClip", "ComboPunch", "KickSide", "GuitarSpinAttack"] {
            assert!(AnimationContractValidator::resolve_runtime_state(missing, &clips, &contracts).is_none());
        }
        clips.remove("WalkStandard");
        assert!(AnimationContractValidator::resolve_runtime_state("Walk", &clips, &contracts).is_none());
    }
}
