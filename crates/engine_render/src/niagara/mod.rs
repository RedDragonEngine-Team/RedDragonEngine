//! Modular, Data-Driven UE5-Style Niagara VFX Subsystem (`engine_render::niagara`).
//! Combines reusable `NiagaraEmitterAsset`s, custom `NiagaraModuleScript`s, `NiagaraDataInterface`s,
//! `NiagaraEffectType` scalability/culling, `DT_SurfaceVFX`, and pooled `VfxController` (`AC_VFXController`).

pub mod ai_authoring;
pub mod assets;
pub mod budget;
pub mod commands;
pub mod dragonfx_ultra;
pub mod geometry_vfx;
pub mod graph;
pub mod interop;
pub mod nextgen_vfx;
pub mod preset_catalog;
pub mod procedural_shape;
pub mod sim;
pub mod skill_pack;
pub mod soa_sim;
pub mod stylized_presets;
#[cfg(test)]
mod tests_vfx;
pub mod vfx_studio;

pub use ai_authoring::{
    generate_vfx_from_prompt, optimize_vfx_gpu_cost, GeneratedVfxBundle, VfxOptimizationReport,
};
pub use assets::{
    AnimNotifyVfx, EmitterBlendMode, EmitterRenderTopology, ExportedParticleEvent,
    NiagaraDataInterface, NiagaraEffectType, NiagaraEmitterAsset, NiagaraEmitterRole,
    NiagaraModuleScript, NiagaraSystemAsset, NiagaraUserParams, ScalabilityTier, SurfaceVfxTable,
    VfxImpactEvent, VfxProfileEntry,
};
pub use interop::{
    bake_procedural_fire_flipbook_rgba8, export_fga_vector_field, parse_fga_vector_field,
    ExternalVfxFormat, SparseVolumeGrid, VfxAssetProvenance, VfxSimulationCache,
    VfxVersionedEnvelope,
};
pub use preset_catalog::{
    build_complete_vfx_preset_catalog, resolve_surface_vfx_by_properties, SimpleModeControls,
    SurfaceInteractionKind, VfxCompositionStage, VfxCostRating, VfxEffectComposition,
    VfxPresetCategory, VfxPresetDescriptor, VfxVisualStyle,
};
pub use sim::{
    ActiveCompositionInstance, CombatAnimVfxEvent, NiagaraComponentInstance, SimParticle,
    VfxAttachmentTarget, VfxCinematicCue, VfxController, VfxEnvironmentState,
};

#[cfg(test)]
mod tests {
    use super::*;
    use engine_core::material::PhysicalSurfaceType;
    use glam::Vec3;

    #[test]
    fn test_niagara_modular_vfx_pooling_scalability_and_bp_export() {
        let mut ctrl = VfxController::default();
        assert!(ctrl.library.contains_key("NS_Impact_MetalSparks"));
        assert!(ctrl.library.contains_key("NS_Impact_BloodBurst"));
        assert!(ctrl.library.contains_key("NS_Impact_WoodSplinters"));
        assert!(ctrl.library.contains_key("NS_Impact_StoneDust"));
        assert!(ctrl.library.contains_key("NS_Impact_GlassShatter"));
        assert!(ctrl.library.contains_key("NS_Impact_MudSpray"));
        assert!(ctrl.library.contains_key("NS_Impact_SnowPuff"));
        assert!(ctrl.library.contains_key("NS_Impact_WaterSplash"));
        assert!(ctrl.library.contains_key("NS_Impact_SoftPuff"));
        assert!(ctrl.library.contains_key("NS_Impact_GrassChaff"));
        assert!(ctrl.library.contains_key("NS_Elemental_Fire"));

        // 1. Data-Driven Surface Reaction (`BPI_SurfaceReaction` -> `DT_SurfaceVFX`)
        let (id1, audio_hook) = ctrl
            .trigger_surface_impact(&VfxImpactEvent {
                surface: PhysicalSurfaceType::Metal,
                location: Vec3::new(0.0, 0.3, 0.0),
                normal: Vec3::Y,
                intensity: 1.5,
            })
            .expect("Metal surface should spawn NS_Impact_MetalSparks");
        assert_eq!(audio_hook.as_deref(), Some("metal"));
        assert_eq!(ctrl.active_instance_count(), 1);

        let mut mapping_ctrl = VfxController::default();
        for (surface, expected_system) in [
            (PhysicalSurfaceType::Wood, "NS_Impact_WoodSplinters"),
            (PhysicalSurfaceType::Rock, "NS_Impact_StoneDust"),
            (PhysicalSurfaceType::Glass, "NS_Impact_GlassShatter"),
            (PhysicalSurfaceType::Mud, "NS_Impact_MudSpray"),
            (PhysicalSurfaceType::Snow, "NS_Impact_SnowPuff"),
            (PhysicalSurfaceType::Water, "NS_Impact_WaterSplash"),
            (PhysicalSurfaceType::Rubber, "NS_Impact_SoftPuff"),
            (PhysicalSurfaceType::Grass, "NS_Impact_GrassChaff"),
        ] {
            let (id, _) = mapping_ctrl
                .trigger_surface_impact(&VfxImpactEvent {
                    surface,
                    location: Vec3::ZERO,
                    normal: Vec3::Y,
                    intensity: 1.0,
                })
                .unwrap();
            assert_eq!(
                mapping_ctrl
                    .instances
                    .iter()
                    .find(|instance| instance.id == id)
                    .unwrap()
                    .system_name,
                expected_system
            );
        }

        // 2. Live Blueprint `Set Variable` update
        ctrl.set_user_param_float("SurfaceImpact", "User.Intensity", 2.0);

        // 3. Step simulation -> particles burst, fall under gravity, bounce off floor & export BP events!
        let mut saw_exported_collision = false;
        for _ in 0..80 {
            ctrl.update(0.03, Vec3::new(0.0, 2.0, 5.0));
            if !ctrl.exported_events.is_empty() {
                saw_exported_collision = true;
            }
        }
        assert!(
            saw_exported_collision,
            "GroundCollisionBounce should export particle events to Blueprints"
        );

        // 4. Finished non-looping instance automatically returns to Object Pool and is reused!
        assert_eq!(ctrl.active_instance_count(), 0);
        assert_eq!(ctrl.pooled_instance_count(), 1);

        let id2 = ctrl
            .spawn_system_at_location("NS_Impact_BloodBurst", Vec3::ZERO, 1.0, "Reused", None)
            .expect("Should reuse pooled slot");
        assert_eq!(
            id1, id2,
            "Pooled NiagaraComponentInstance should be reused without reallocating"
        );
    }

    #[test]
    fn every_physical_surface_has_a_material_vfx_mapping_or_is_explicitly_custom() {
        let table = SurfaceVfxTable::default();
        let library = NiagaraSystemAsset::default_library()
            .into_iter()
            .map(|system| system.name)
            .collect::<std::collections::HashSet<_>>();
        for surface in PhysicalSurfaceType::ALL {
            if surface == PhysicalSurfaceType::Custom {
                assert!(table.lookup(surface).is_none());
                continue;
            }
            let entry = table
                .lookup(surface)
                .unwrap_or_else(|| panic!("missing VFX row for {surface:?}"));
            assert!(
                library.contains(&entry.system_name),
                "{} for {surface:?} is missing",
                entry.system_name
            );
        }
    }
}
