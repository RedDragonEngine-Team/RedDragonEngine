//! Automated Architectural Boundary Enforcement Tests (§36 & §38).
//!
//! Directly inspects workspace `Cargo.toml` manifests to guarantee:
//! - `engine_core` has ZERO dependencies on gameplay, editor, renderer, audio, or game plugins
//! - `engine_runtime` has ZERO dependency on `engine_editor`
//! - Optional plugins (`plugins/*`) never depend on `engine_editor` or `engine_runtime`
//! - Headless `EngineContext::new()` boots cleanly with zero plugins, renderer, or audio

#[cfg(test)]
mod tests {
    use crate::EngineContext;
    use std::path::Path;

    fn read_toml(rel: &str) -> String {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap();
        std::fs::read_to_string(root.join(rel)).expect("Failed to read workspace Cargo.toml")
    }

    #[test]
    fn test_architectural_boundaries_core_runtime_and_plugins() {
        let core_toml = read_toml("crates/engine_core/Cargo.toml");
        for forbidden in [
            "engine_gameplay",
            "engine_editor",
            "engine_render",
            "engine_audio",
            "engine_physics",
            "plugin_",
        ] {
            assert!(
                !core_toml.contains(forbidden),
                "ARCHITECTURAL VIOLATION: engine_core must NOT depend on '{}'",
                forbidden
            );
        }

        let runtime_toml = read_toml("crates/engine_runtime/Cargo.toml");
        assert!(
            !runtime_toml.contains("engine_editor"),
            "ARCHITECTURAL VIOLATION: engine_runtime must NOT depend on engine_editor"
        );

        let render_toml = read_toml("crates/engine_render/Cargo.toml");
        assert!(
            !render_toml.contains("engine_gameplay"),
            "ARCHITECTURAL VIOLATION: engine_render (Level 1) must NOT depend on engine_gameplay (Level 2)"
        );
        assert!(
            !render_toml.contains("engine_editor"),
            "ARCHITECTURAL VIOLATION: engine_render must NOT depend on engine_editor"
        );

        for plugin_toml_path in [
            "plugins/plugin_prerendered_bg/Cargo.toml",
            "plugins/plugin_survival_horror/Cargo.toml",
        ] {
            let ptoml = read_toml(plugin_toml_path);
            assert!(!ptoml.contains("engine_editor"), "{} must not depend on engine_editor", plugin_toml_path);
            assert!(!ptoml.contains("engine_runtime"), "{} must not depend on engine_runtime", plugin_toml_path);
        }
    }

    #[test]
    fn test_headless_core_boots_without_renderer_audio_editor_or_gameplay() {
        let ctx = EngineContext::new();
        assert_eq!(ctx.world.read().entities.len(), 0);
        assert!(ctx.materials.read().list().len() >= 1);
    }

    #[test]
    fn test_engine_core_and_pie_are_game_agnostic() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap();
        let checked_files = [
            "crates/engine_core/src/mesh.rs",
            "crates/engine_gameplay/src/collision.rs",
            "crates/engine_physics/src/lib.rs",
            "crates/engine_physics/src/collision_system.rs",
            "crates/engine_editor/src/action_rpg_pie.rs",
            "crates/engine_world/src/cartography.rs",
            "crates/engine_animation/src/combat_reactions.rs",
            "crates/engine_render/src/niagara/preset_catalog.rs",
            "crates/engine_render/src/niagara/sim.rs",
            "crates/engine_render/src/niagara/soa_sim.rs",
            "crates/engine_render/src/niagara/graph.rs",
            "crates/engine_render/src/niagara/budget.rs",
            "crates/engine_render/src/niagara/ai_authoring.rs",
            "crates/engine_render/src/niagara/interop.rs",
        ];
        let forbidden = [
            "MetallariVsTruzzi",
            "Truzzi",
            "mvt.guitar_strike",
            "La Battaglia della Noce",
            "osm_palermo_2026",
            "Remy_Player",
            "RemyPart",
            "ZombiePart",
            "BP_ZombieEnemy",
            "MeshData::pistol",
            "Dragon Ball",
            "Naruto",
            "Bleach",
            "Jujutsu Kaisen",
            "Demon Slayer",
        ];
        for rel in checked_files {
            let txt = std::fs::read_to_string(root.join(rel)).expect("Failed to read engine source file");
            for term in forbidden {
                assert!(
                    !txt.contains(term),
                    "ARCHITECTURAL VIOLATION: generic engine file '{}' must NOT hardcode game-specific term '{}'",
                    rel,
                    term
                );
            }
        }
    }
}
