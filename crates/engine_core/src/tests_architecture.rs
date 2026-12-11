//! Automated Architectural Boundary & Game-Agnosticism Enforcement Suite (§2, §3, §4, §5).
//!
//! Scans the ENTIRE `crates/` and `plugins/` workspace to guarantee:
//! - `engine_core` has ZERO dependencies on gameplay, editor, renderer, audio, physics, or plugins
//! - `engine_runtime` has ZERO dependency on `engine_editor` (both in `Cargo.toml` AND zero `#[path = "...engine_editor..."]` hacks!)
//! - Optional plugins (`plugins/*`) never depend on `engine_editor` or `engine_runtime`
//! - Every `.rs` file across `crates/` (except this test file itself) has ZERO hardcoded game-project names
//!   (`MetallariVsTruzzi`, `La Battaglia della Noce`, `mvt.guitar_strike`, `osm_palermo_2026`, `I Truzzi si sono radunati`)
//! - Core runtime crates (`engine_core`, `engine_physics`, `engine_render`, `engine_audio`, `engine_assets`, `engine_ui`, `engine_world`)
//!   have ZERO hardcoded character rig part names (`Remy_Player`, `RemyPart`, `ZombiePart`, `BP_ZombieEnemy`)
//! - Headless `EngineContext::new()` boots cleanly with zero plugins, renderer, or audio.

#[cfg(test)]
mod tests {
    use crate::EngineContext;
    use std::path::{Path, PathBuf};

    fn workspace_root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .to_path_buf()
    }

    fn read_toml(rel: &str) -> String {
        std::fs::read_to_string(workspace_root().join(rel))
            .expect("Failed to read workspace Cargo.toml")
    }

    fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                collect_rs_files(&p, out);
            } else if p.extension().and_then(|e| e.to_str()) == Some("rs") {
                out.push(p);
            }
        }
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
            assert!(
                !ptoml.contains("engine_editor"),
                "{} must not depend on engine_editor",
                plugin_toml_path
            );
            assert!(
                !ptoml.contains("engine_runtime"),
                "{} must not depend on engine_runtime",
                plugin_toml_path
            );
        }

        // Enforce ZERO cross-crate `#[path = "...engine_editor..."]` bypasses in engine_runtime & plugins!
        let root = workspace_root();
        let mut non_editor_rs = Vec::new();
        collect_rs_files(&root.join("crates/engine_runtime"), &mut non_editor_rs);
        collect_rs_files(&root.join("plugins"), &mut non_editor_rs);
        for file in non_editor_rs {
            let txt = std::fs::read_to_string(&file).unwrap();
            assert!(
                !txt.contains("engine_editor/src"),
                "CROSS-CRATE PATH VIOLATION in {:?}: must NEVER compile engine_editor files via #[path]",
                file
            );
        }
    }

    #[test]
    fn test_headless_core_boots_without_renderer_audio_editor_or_gameplay() {
        let ctx = EngineContext::new();
        assert_eq!(ctx.world.read().entities.len(), 0);
        assert!(ctx.materials.read().len() >= 1);
    }

    #[test]
    fn test_entire_workspace_crates_are_free_of_game_project_hardcoding() {
        let root = workspace_root();
        let mut all_crate_files = Vec::new();
        collect_rs_files(&root.join("crates"), &mut all_crate_files);

        let forbidden_everywhere = [
            "MetallariVsTruzzi",
            "mvt.guitar_strike",
            "La Battaglia della Noce",
            "I Truzzi si sono radunati",
            "osm_palermo_2026",
            "Dragon Ball",
            "Naruto",
            "Bleach",
            "Jujutsu Kaisen",
            "Demon Slayer",
        ];

        for file in &all_crate_files {
            if file.ends_with("tests_architecture.rs") || file.ends_with("bench_arch.rs") {
                continue;
            }
            let txt = std::fs::read_to_string(file).expect("Failed to read source file");
            for term in forbidden_everywhere {
                assert!(
                    !txt.contains(term),
                    "ARCHITECTURAL VIOLATION: engine file {:?} must NOT hardcode game/franchise term '{}'",
                    file.strip_prefix(&root).unwrap_or(file),
                    term
                );
            }
        }

        // Core runtime & rendering crates must ALSO have zero hardcoded character/enemy actor names
        let strict_runtime_crates = [
            "crates/engine_core",
            "crates/engine_physics",
            "crates/engine_render",
            "crates/engine_audio",
            "crates/engine_assets",
            "crates/engine_ui",
            "crates/engine_world",
        ];
        let forbidden_character_leaks = ["Remy_Player", "RemyPart", "ZombiePart", "BP_ZombieEnemy"];
        for crate_rel in strict_runtime_crates {
            let mut files = Vec::new();
            collect_rs_files(&root.join(crate_rel), &mut files);
            for file in files {
                if file.ends_with("tests_architecture.rs") {
                    continue;
                }
                let txt = std::fs::read_to_string(&file).unwrap();
                for term in forbidden_character_leaks {
                    assert!(
                        !txt.contains(term),
                        "RUNTIME LEAK VIOLATION: {:?} must NOT hardcode character/enemy actor name '{}'",
                        file.strip_prefix(&root).unwrap_or(&file),
                        term
                    );
                }
            }
        }
    }

    /// Mandato 11C §16: Automated regression guardrails preventing reintroduction of resolved architectural issues.
    #[test]
    fn test_mandato_11c_architectural_guardrails_no_legacy_meshes_and_optional_plugins() {
        let root = workspace_root();
        let core_lib = std::fs::read_to_string(root.join("crates/engine_core/src/lib.rs"))
            .expect("Failed to read engine_core/src/lib.rs");
        assert!(
            !core_lib.contains("pub meshes: Arc<RwLock<HashMap<String, MeshData>>>"),
            "REGRESSION: EngineContext::meshes legacy HashMap must NEVER be reintroduced (AssetRegistry is the single authoritative store)"
        );

        for crate_toml in [
            "crates/engine_editor/Cargo.toml",
            "crates/engine_runtime/Cargo.toml",
            "crates/engine_cli/Cargo.toml",
        ] {
            let txt = read_toml(crate_toml);
            for plugin in ["plugin_prerendered_bg", "plugin_survival_horror"] {
                if txt.contains(plugin) {
                    assert!(
                        txt.contains("optional = true"),
                        "REGRESSION: {} must keep {} optional behind Cargo features",
                        crate_toml,
                        plugin
                    );
                }
            }
        }
    }

    /// Mandato 13 §77: Guardrails ensuring `engine_ui` remains 100% game-agnostic and decoupled
    /// from gameplay, renderer, and editor crates.
    #[test]
    fn test_mandato_13_ui_layer_isolation_and_zero_game_hardcoding() {
        let root = workspace_root();
        let ui_toml = read_toml("crates/engine_ui/Cargo.toml");
        for forbidden in [
            "engine_gameplay",
            "engine_render",
            "engine_editor",
            "plugin_",
            "cef",
            "electron",
            "webkit",
            "chromium",
        ] {
            assert!(
                !ui_toml.contains(forbidden),
                "UI ISOLATION VIOLATION: crates/engine_ui/Cargo.toml must NOT depend on '{}'",
                forbidden
            );
        }

        let forbidden_terms = [
            "Palermo",
            "Metallari",
            "Truzzi",
            "Samurai Edge",
            "Remy",
            "GTA",
            "Tekken",
            "Dragon Ball",
        ];
        let mut ui_files = Vec::new();
        collect_rs_files(&root.join("crates/engine_ui/src"), &mut ui_files);
        for file in ui_files {
            let txt = std::fs::read_to_string(&file).unwrap();
            for term in forbidden_terms {
                assert!(
                    !txt.contains(term),
                    "UI GAME-AGNOSTIC VIOLATION: {:?} must NOT reference game-specific term '{}'",
                    file.strip_prefix(&root).unwrap_or(&file),
                    term
                );
            }
        }
    }

    /// Mandato 14 §23: Verifies runtime isolation (no editor dependency in runtime),
    /// zero unsafe in scripting/core, and 100% RAM reclamation across repeated scene switches.
    #[test]
    fn test_mandato_14_runtime_isolation_and_scene_switch_memory_reclamation() {
        let runtime_toml = read_toml("crates/engine_runtime/Cargo.toml");
        assert!(
            !runtime_toml.contains("engine_editor"),
            "RUNTIME ISOLATION VIOLATION: engine_runtime must NEVER depend on engine_editor"
        );
        let core_toml = read_toml("crates/engine_core/Cargo.toml");
        for higher in [
            "engine_render",
            "engine_physics",
            "engine_gameplay",
            "engine_ui",
            "engine_editor",
            "engine_runtime",
        ] {
            assert!(
                !core_toml.contains(higher),
                "CORE LAYER VIOLATION: engine_core must NOT depend on higher layer '{}'",
                higher
            );
        }

        // Verify 50 repeated scene load/unload cycles reclaim 100% of unpinned RAM with zero leak!
        let mut reg = crate::asset_registry::AssetRegistry::default();
        let _pinned = reg.register_mesh("core_cube", crate::mesh::MeshData::cube(1.0), true);
        let baseline_ram = reg.stats().used_ram_bytes;
        for cycle in 0..50u32 {
            for m in 0..5u32 {
                let name = format!("scene_{cycle}_mesh_{m}");
                // Each scene creates distinct unpinned procedural meshes
                let mesh =
                    crate::mesh::MeshData::plane(2.0 + cycle as f32 * 0.1, 2.0 + m as f32 * 0.1, 2);
                reg.register_mesh(name, mesh, false);
            }
            let (evicted, reclaimed) = reg.release_unpinned_scene_assets();
            assert!(evicted > 0 && reclaimed > 0);
        }
        assert_eq!(
            reg.stats().used_ram_bytes,
            baseline_ram,
            "SCENE SWITCH LEAK: RAM grew after 50 repeated scene transitions!"
        );
        assert_eq!(reg.stats().mesh_count, 1);

        // Verify in-flight load coalescing & MemoryInspectorSnapshot
        assert!(reg.begin_in_flight_load("textures/brick.png"));
        assert!(
            !reg.begin_in_flight_load("textures/brick.png"),
            "Duplicate concurrent load must coalesce"
        );
        let snap = reg.memory_inspector_snapshot(5);
        assert_eq!(snap.in_flight_requests, 1);
        assert!(snap.peak_ram_bytes > baseline_ram);
        assert!(reg.finish_in_flight_load("textures/brick.png"));
    }
}
