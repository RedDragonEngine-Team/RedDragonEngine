//! Modular UE5-Style Animation Blueprint (ABP) Subsystem (`engine_animation::abp`).
//! Implements Thread-Safe Fast-Path Updates, Linked Anim Layers (`ALI_Locomotion` / `ALI_UpperBodyActions`),
//! BlendSpace2D, Montage Slots + `LayeredBlendPerBone`, `AnimNotifyState`, Control Rig IK,
//! Child Anim Blueprint Asset Overrides, and Update Rate Optimization (URO).

pub mod data;
pub mod graph;

pub use data::{
    AdditiveWeights, AnimLayerSet, AnimProfileAsset, BlendSample2D, BlendSpace2D, CharacterStance,
    ChildAnimOverrides, LocomotionData, ThreadSafeAnimVars, UpdateRateOptimization,
    WarpingSettings,
};
pub use graph::{
    AnimMontage, AnimNotifyStateWindow, AnimSlot, AnimationBlueprint, ControlRigIK, LocomotionState,
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::create_demo_mannequin_rig;
    use engine_core::EngineContext;
    use glam::Vec3;
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };

    #[test]
    fn test_ue5_abp_layers_slots_ik_uro_and_child_overrides() {
        let (_mesh, skel, clips, _sm) = create_demo_mannequin_rig();
        let ctx = EngineContext::new();

        // 1. BlendSpace2D evaluation (Direction x Speed)
        let mut bs2d = BlendSpace2D::new("BS_Locomotion_2D");
        bs2d.add_sample(0.0, 0.0, "Idle");
        bs2d.add_sample(0.0, 2.0, "Walk");
        bs2d.add_sample(0.0, 5.0, "Run");
        let w = bs2d.evaluate_weights(0.0, 2.0);
        assert_eq!(w[0].0, "Walk");
        assert!((w[0].1 - 1.0).abs() < 1e-4);

        // 2. AnimationBlueprint + Fast-Path Locomotion State Machine + Runtime Linked Anim Layers
        let mut abp = AnimationBlueprint::new("ABP_BaseCharacter", AnimLayerSet::preset_unarmed());
        let mut loc = LocomotionData::default();
        let p0 = abp.evaluate(&skel, &clips, &loc, 0.016, 5.0, true, Some(&ctx));
        assert_eq!(p0.len(), skel.bones.len());
        assert_eq!(abp.state, LocomotionState::Idle);

        // Accelerate forward -> Idle -> Start -> Cycle
        loc.velocity = Vec3::new(0.0, 0.0, 2.5);
        loc.is_accelerating = true;
        abp.evaluate(&skel, &clips, &loc, 0.05, 5.0, true, Some(&ctx));
        assert_eq!(abp.state, LocomotionState::Start);
        abp.evaluate(&skel, &clips, &loc, 0.20, 5.0, true, Some(&ctx));
        assert_eq!(abp.state, LocomotionState::Cycle);

        // Runtime Link Anim Class Layers (`Unarmed` -> `Pistol`) with Inertialization
        abp.link_anim_class_layers(AnimLayerSet::preset_pistol(), 0.16);
        assert_eq!(abp.active_layer.layer_name, "ABP_Layer_Pistol");

        // 3. AnimMontage on UpperBodySlot + AnimNotifyState Begin/End hooks
        let hit_begin = Arc::new(AtomicUsize::new(0));
        let hit_end = Arc::new(AtomicUsize::new(0));
        let hb = Arc::clone(&hit_begin);
        let he = Arc::clone(&hit_end);
        ctx.hooks
            .add_action("ans.melee_hit.begin", 10, "test_begin", move |_, _| {
                hb.fetch_add(1, Ordering::SeqCst);
            });
        ctx.hooks
            .add_action("ans.melee_hit.end", 10, "test_end", move |_, _| {
                he.fetch_add(1, Ordering::SeqCst);
            });
        abp.play_montage(
            AnimMontage {
                name: "AM_PistolReload".into(),
                clip_name: "Walk".into(),
                slot: AnimSlot::UpperBodySlot,
                blend_in: 0.08,
                blend_out: 0.08,
                play_rate: 1.0,
                notify_states: vec![AnimNotifyStateWindow {
                    name: "ANS_MeleeHitWindow".into(),
                    start_time: 0.05,
                    end_time: 0.25,
                    hook_prefix: "ans.melee_hit".into(),
                }],
            },
            &clips,
        );
        abp.evaluate(&skel, &clips, &loc, 0.10, 5.0, true, Some(&ctx));
        abp.evaluate(&skel, &clips, &loc, 0.22, 5.0, true, Some(&ctx));
        assert_eq!(hit_begin.load(Ordering::SeqCst), 1);
        assert_eq!(hit_end.load(Ordering::SeqCst), 1);

        // 4. Child Anim Blueprint Asset Override Editor
        let mut child_ov = ChildAnimOverrides {
            child_name: "ABP_Zombie_Child".into(),
            ..Default::default()
        };
        child_ov
            .clip_overrides
            .insert("RE_Walk".into(), "ZombieWalk".into());
        assert_eq!(child_ov.resolve("RE_Walk"), "ZombieWalk");
        assert_eq!(child_ov.resolve("Idle"), "Idle");

        // 5. Update Rate Optimization (URO): skips off-screen skeletons
        assert!(abp.uro.should_tick(0.016, 10.0, false).is_none());
    }
}
