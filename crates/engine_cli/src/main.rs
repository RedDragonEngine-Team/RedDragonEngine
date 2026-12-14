#![recursion_limit = "256"]
//! `engine-cli`: Full AI-Native Command-Line Interface, MCP Stdio/HTTP Server & One-Click Client Setup.
//! Connects seamlessly with Google Antigravity, Claude Code, OpenAI Codex, LM Studio, Ollama, and Unsloth.

mod bench;
mod bench_anim;
mod bench_arch;
mod bench_audio;
mod bench_bp;
mod bench_camera;
mod bench_collision;
mod bench_env;
mod bench_gameplay;
mod bench_locomotion;
mod bench_physics;
mod bench_pipeline;
mod bench_render;
mod bench_ui;
mod bench_vfx;
mod bench_vulkan;
mod bench_world_sim;
mod certify_m62;
mod headless_studio;
mod m63_studio;
mod m63_ui_studio;
mod m64_geo_studio;
mod m65_studio;
mod m66_studio;
mod blueprint_file;
mod dragon_geometry;
mod dragonscript_cmd;
mod project_scaffold;
mod showcase_cmd;
mod validate_ai_world;
mod validate_audio;
mod validate_decision_asset;
mod validate_gameplay;
mod validate_locomotion;
mod validate_physics;
mod validate_pipeline;
mod validate_projects;
mod validate_render;
mod validate_rig;
mod validate_world_sim;
mod vault_cmd;
mod world_packager;

use clap::{Parser, Subcommand};
use engine_ai::{integrations, McpServer, MultiAgentCoordinator};
use engine_core::EngineContext;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Parser)]
#[command(
    name = "engine-cli",
    version = "0.2.0",
    about = "AI-Native Rust + Vulkan 1.3 Game Engine CLI, MCP Server & Local LLM Bridge"
)]
struct Cli {
    /// Live Editor multi-protocol bridge address (default 127.0.0.1:7777).
    #[arg(long, default_value = "127.0.0.1:7777")]
    addr: String,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Run standard MCP JSON-RPC 2.0 over stdin/stdout (auto-proxies to live Editor if running).
    McpStdio,
    /// Run a standalone Multi-Protocol HTTP + MCP + OpenAI Tools server (no GUI required).
    ServeHttp {
        #[arg(long, default_value = "127.0.0.1:7777")]
        bind: String,
    },
    /// Check live Editor AI bridge status, active level, entity count, and endpoints.
    Status,
    /// Generate ready-to-use configs for Antigravity, Claude Code, Codex, LM Studio, and Unsloth.
    Setup {
        /// Target client: all | antigravity | claude | codex | lmstudio | unsloth
        #[arg(default_value = "all")]
        target: String,
        /// Write config files (.mcp.json and ai_configs/*) into the current workspace.
        #[arg(long)]
        write: bool,
    },
    /// List all available MCP tools (use --openai for LM Studio / Unsloth Function Calling schema).
    Tools {
        #[arg(long)]
        openai: bool,
    },
    /// Call any MCP tool directly by name (e.g. `engine-cli call engine.get_scene_snapshot`).
    Call {
        tool: String,
        #[arg(long, default_value = "{}")]
        args: String,
    },
    /// Print a compact live scene snapshot (actors, lights, blueprints, materials, FPS).
    Scene,
    /// Spawn a 3D entity in the live Vulkan Editor viewport.
    Spawn {
        name: String,
        #[arg(long, default_value = "cube")]
        mesh: String,
        #[arg(long, default_value = "metal")]
        material: String,
        #[arg(long, default_value_t = 0.0)]
        x: f32,
        #[arg(long, default_value_t = 1.0)]
        y: f32,
        #[arg(long, default_value_t = 0.0)]
        z: f32,
    },
    /// Spawn a dynamic Light Actor (Directional | Point | Spot | Rect | SkyLight) with shadows.
    Light {
        /// Directional | Point | Spot | Rect | SkyLight
        kind: String,
        name: String,
        #[arg(long, default_value_t = 0.0)]
        x: f32,
        #[arg(long, default_value_t = 3.5)]
        y: f32,
        #[arg(long, default_value_t = 2.0)]
        z: f32,
        #[arg(long, default_value_t = 3.5)]
        intensity: f32,
        #[arg(long, default_value_t = 14.0)]
        radius: f32,
        #[arg(long)]
        no_shadows: bool,
    },
    /// Tune Dynamic 6-Axis GI & Post-Processing live.
    Gi {
        #[arg(long)]
        quality: Option<String>,
        #[arg(long)]
        sun_yaw: Option<f32>,
        #[arg(long)]
        sun_pitch: Option<f32>,
        #[arg(long)]
        bounce: Option<f32>,
        #[arg(long)]
        exposure: Option<f32>,
        #[arg(long)]
        ao: Option<f32>,
    },
    /// Move the live Vulkan viewport camera.
    Camera {
        #[arg(long, default_value_t = 6.0)]
        x: f32,
        #[arg(long, default_value_t = 4.0)]
        y: f32,
        #[arg(long, default_value_t = 8.0)]
        z: f32,
        #[arg(long, default_value_t = 0.0)]
        tx: f32,
        #[arg(long, default_value_t = 1.0)]
        ty: f32,
        #[arg(long, default_value_t = 0.0)]
        tz: f32,
        #[arg(long, default_value_t = 60.0)]
        fov: f32,
    },
    /// Start or stop Play-In-Editor (PIE) live (`start` | `stop`).
    Pie { state: String },
    /// Switch the live Vulkan viewport mode (Lit, Unlit, Wireframe, LightingOnly, Normals, Depth, GI, AO).
    ViewMode { mode: String },
    /// Change individual video effects in the live editor. Zero disables an effect.
    VideoEffects {
        #[arg(long)]
        vertex_snap_grid: Option<f32>,
        #[arg(long)]
        color_levels: Option<f32>,
        #[arg(long)]
        crt_scanlines: Option<f32>,
    },
    /// Import GeoJSON city data (defaults to Palermo sample if no path given).
    ImportGeojson { path: Option<PathBuf> },
    /// List entities in the live Engine world.
    Entities,
    /// Run repeatable Release benchmark suite (Sponza DDC, BCn VRAM, 10k scaling, Physics, Streaming).
    Bench,
    /// Cook a glTF/GLB into a standalone DragonGeometry scene with lossless index pages.
    DragonGeometry {
        source: PathBuf,
        output: PathBuf,
        #[arg(long, default_value_t = 128)]
        leaf_triangles: u32,
    },
    /// Run repeatable Release UI Framework benchmark suite (100..10k widgets, Layout Cache, Paint Batching, 1M Table, 100k Chart).
    BenchUi {
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Run repeatable Release Physics Framework benchmark suite (1k bodies P50/P95/P99, Raycasts, Sweeps, Vehicles, Destruction).
    BenchPhysics,
    /// Run repeatable Release Collision Precision & Scalability benchmark suite (10k colliders, 50km accuracy, .ecol DDC).
    BenchCollision,
    /// Run repeatable Release VFX Engine benchmark suite (500k SoA particles, VFX Graph SPIR-V compile, Ribbons, Lightning).
    BenchVfx,
    /// Run repeatable Release Animation benchmark suite (Test L: 1..1,000 characters, LBS vs DQS, IK, Motion Matching).
    BenchAnim,
    /// Inspect live profiler frame timings and bottlenecks.
    Profiler,
    /// Fire a WordPress-style hook action in the live Engine.
    FireHook {
        hook_name: String,
        #[arg(long, default_value = "{}")]
        payload: String,
    },
    /// List all registered WordPress-style hooks & recent hook activity.
    Hooks,
    /// List all Blueprint graphs in the live Engine.
    BpList,
    /// Create a new Blueprint graph in the live Engine.
    BpCreate { name: String },
    /// Inspect all variables of a Blueprint (e.g. BP_ThirdPersonCharacter).
    BpVars {
        #[arg(default_value = "BP_ThirdPersonCharacter")]
        blueprint: String,
    },
    /// Set a Blueprint variable live (e.g. `engine-cli bp-set-var BP_ThirdPersonCharacter WalkSpeed 7.5`).
    BpSetVar {
        blueprint: String,
        name: String,
        value: String,
    },
    /// Compile and validate a Blueprint graph.
    BpCompile { blueprint: String },
    /// Validate a standalone Blueprint graph JSON file without running the editor.
    BpValidateFile { path: PathBuf },
    /// Export the versioned machine-readable Engine Blueprint Schema JSON (Mandato 20 §54).
    BpSchema {
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Generate the Official 100-Blueprint Content Pack on disk (Mandato 20 §61).
    BpPackGenerate {
        #[arg(long, default_value = "content/official/blueprints")]
        dir: PathBuf,
    },
    /// Compile and runtime-verify every Blueprint in a Content Pack directory (Mandato 20 §61).
    BpPackVerify {
        #[arg(long, default_value = "content/official/blueprints")]
        dir: PathBuf,
    },
    /// Run real DragonScript & Blueprint 2.0 runtime and graph scalability benchmarks (Mandato 20 §66–§70).
    BenchDragonscript {
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Trigger an event (e.g. BeginPlay or custom event) on a Blueprint.
    BpTrigger {
        blueprint: String,
        event_name: String,
    },
    /// Export a Blueprint graph as JSON.
    BpExport { blueprint: String },
    /// Capture a PNG screenshot of the live Vulkan Editor viewport.
    Screenshot {
        #[arg(default_value = "screenshots/viewport.png")]
        path: String,
    },
    /// Validate and inspect an external 3D asset (glTF/GLB, OBJ, FBX, STL).
    InspectAsset { path: PathBuf },
    /// Headless UI Agent automation: inspect, validate (16:9/21:9/16:10/4:3), or apply a PDA_UITheme to a .ui.json file.
    Ui {
        /// inspect | validate | apply-theme
        action: String,
        /// Path to a .ui.json Widget Blueprint file
        path: String,
        /// Theme preset when action=apply-theme (ue5_dark | survival_horror | high_contrast)
        #[arg(long, default_value = "ue5_dark")]
        theme: String,
    },
    /// Headless Asset Cooking Pipeline: cook mesh (.emesh), declarative recipe (RON/JSON -> .emesh), or BCn texture (.etex).
    Cook {
        /// Kind: mesh | recipe | texture
        kind: String,
        /// Input path (or `building` / `vehicle` preset name for `recipe`)
        input: String,
        /// Output cooked binary path (`.emesh` or `.etex`)
        #[arg(long)]
        out: PathBuf,
        /// Texture BCn profile for `texture`: albedo | normal | mask
        #[arg(long, default_value = "albedo")]
        profile: String,
    },
    /// Run repeatable Release benchmarks for the Camera, Cinematic, Director, Sequencer & Replay Engine.
    BenchCamera,
    /// Run repeatable Release benchmarks and all 5 integrated scenarios for Environment, Material, Audio & Destruction.
    BenchEnv,
    /// Run repeatable Release benchmarks for the Full Rust-to-Node UE5 Blueprint System (Borrow Checker, Codegen, IR VM).
    BenchBp,
    /// Run repeatable Release Architecture & Subsystem Consolidation benchmarks (ECS, Messaging, Blueprints, Plugins, Hotpaths).
    BenchArch {
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Run repeatable Release Universal Gameplay Framework benchmarks (Attributes, Tags/Effects, GAS+Combat, Spatial Interactions, Inventory).
    BenchGameplay {
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Run REAL live Vulkan 1.3 GPU FPS & frame-pacing benchmarks (V-Sync ON/OFF, Unlimited, 1/2/3 FIF, GPU-Driven Indirect vs Traditional).
    BenchVulkan {
        #[arg(long)]
        out: Option<PathBuf>,
        /// Short hidden-window smoke covering frame reuse, resize, and resource transfers.
        #[arg(long)]
        validation_smoke: bool,
    },
    /// Build a native RedDragonEngine project on disk from a data-driven ProjectBuildSpec JSON.
    BuildProject {
        #[arg(long)]
        spec: PathBuf,
    },
    /// Load and verify an on-disk project end-to-end (Scene, Materials, Blueprints, UI, Combat, Crowd, Save/Reload).
    VerifyProject {
        #[arg(long)]
        project: String,
    },
    /// Generic Multi-Source GIS Fusion (OSM + GTFS + LiDAR/Volumetric + Manual Overrides -> Persistent World + Reports).
    GisFuse {
        #[arg(long)]
        config: PathBuf,
    },
    /// Generic Universal POI & Procedural Business Generator (Anonymized signs, facade snapping, batched GPU meshes, report).
    PoiGenerate {
        #[arg(long)]
        config: PathBuf,
    },
    /// Generic Architectural Building Audit, Floating-Object Detection, Auto-Repair & 10..10k Stress Benchmark.
    BuildingAudit {
        #[arg(long)]
        project: String,
    },
    /// Create, simulate, reload, and export-verify all 7 independent genre validation projects + on-disk user projects (§9).
    ValidateProjects {
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Run full Universal Gameplay Framework validation across user projects (all 11 §10 scenarios) + independent SciFiTacticalArena showcase.
    ValidateGameplay {
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Validate a headless AI decision asset from JSON or RON.
    ValidateDecisionAsset { path: PathBuf },
    /// Run independent headless AI navigation, combat, crowd, traffic and urban simulation scenes.
    ValidateAiWorld {
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Run Release Character Controller, Locomotion, Compression, 4-Tier Crowd LOD/URO, IK & Ragdoll benchmark suite (§10).
    BenchLocomotion {
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Execute a CommandProcessor action (`spawn_entity`, `undo`, `redo`, etc.) with optional `--dry-run`.
    Cmd {
        action: String,
        #[arg(long, default_value = "{}")]
        args: String,
        #[arg(long)]
        dry_run: bool,
    },
    /// Run full Advanced Character Controller & Locomotion validation across 4 skeletons/profiles, Two-Handed Grip IK, Vehicle Wheel IK & Ragdoll (§11).
    ValidateLocomotion {
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Run Release Editor, Asset Registry, DDC, Nested Prefab & AI Workflow benchmark suite (§11).
    BenchPipeline {
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Validate source meshes and their material texture dependencies. Prints JSON.
    ValidateMesh {
        source: PathBuf,
        #[arg(long)]
        project_root: Option<PathBuf>,
        /// Audit a glTF/GLB using its source inverse bind matrices before automatic repair.
        #[arg(long)]
        preserve_inverse_bind_matrices: bool,
    },
    /// Validate humanoid GLB/glTF rig(s) against the Dragon Humanoid Rig Standard (Basic/Standard/Advanced/Cinematic).
    ValidateRig {
        /// Path to a .glb/.gltf file or directory of character assets.
        path: PathBuf,
        /// Target profile: auto | basic | standard | advanced | cinematic.
        #[arg(long, default_value = "auto")]
        profile: String,
        /// Emit full JSON validation report.
        #[arg(long)]
        json: bool,
    },
    /// Run End-to-End Professional Editor, Asset Pipeline & AI-Native Workflow validation (`PipelineShowcase` + on-disk projects) (§11).
    ValidatePipeline {
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Run Release Advanced Audio Engine benchmark suite (RT Mixer, Acoustic LOD, Streaming/Cooking) (§21, §24).
    BenchAudio {
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Run 11-scene Advanced Audio Engine & Perceptual Validation suite + dynamic project discovery (§23, §24).
    ValidateAudio {
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Run Release Next-Gen Renderer benchmark suite (RenderGraph, SPIR-V Cache, GPU Cull, Meshlets, VirtualTexturing) (§45).
    BenchRender {
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Run Automated Visual Parity, Shader SPIR-V & Rendering Pipeline validation suite (§47, §51).
    ValidateRender {
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Validate 14-scene Advanced Destruction, 3D Voronoi, Deformation, Hair/Cloth, Shallow-Water & Thermal validation (§38, §40).
    ValidatePhysics {
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Mandato 60 Addendum P0: Cook & package a complete self-contained Standalone world with strict dependency certification.
    PackageWorld {
        #[arg(long)]
        project: PathBuf,
        #[arg(long)]
        out: PathBuf,
        #[arg(long)]
        exe_name: Option<String>,
    },
    /// Run Release World Simulation & Incremental Save System benchmark suite (10k deltas, async snapshot, 1k offscreen NPCs) (§47).
    BenchWorldSim {
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Run End-to-End World Simulation, Region Reload Persistence, Crash Recovery & Schema Migration validation (§49, §50).
    ValidateWorldSim {
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Mandato 62: Run headless gameplay, skeleton, animation, combat, physics, AI & 1h soak certification.
    CertifyM62 {
        #[arg(long, default_value = ".")]
        project: PathBuf,
        #[arg(long, default_value = "C:\\Users\\USER1\\Documents\\github\\rde-m62-evidence")]
        out_dir: PathBuf,
    },
    /// Mandato 62-BIS: Dragon Headless Studio — windowless Vulkan offscreen capture, real CPU/GPU skinning parity, C01-C25 & 1..100 NPC scalability.
    CertifyM62Bis {
        #[arg(long, default_value = ".")]
        project: PathBuf,
        #[arg(long, default_value = "target/m62bis-evidence")]
        out_dir: PathBuf,
    },
    /// Mandato 63: DragonCombat Ultimate, Precision Motion, Anatomical Contact & Headless Certification.
    CertifyM63 {
        #[arg(long, default_value = ".")]
        project: PathBuf,
        #[arg(long, default_value = "C:\\Users\\USER1\\Documents\\github\\rde-m63-evidence")]
        out_dir: PathBuf,
    },
    /// Mandato 63-UI: DragonIcon Library, Universal Input Glyphs & Headless UI Certification.
    CertifyM63Ui {
        #[arg(long, default_value = "C:\\Users\\USER1\\Documents\\github\\rde-m63-ui-evidence")]
        out_dir: PathBuf,
    },
    /// Mandato 64-GEO: Dragon Procedural Studio & Native Geometry Kernel Certification.
    CertifyM64Geo {
        #[arg(long, default_value = "C:\\Users\\USER1\\Documents\\github\\rde-m64geo-evidence")]
        out_dir: PathBuf,
    },
    /// Mandato 65: DragonCity Ultimate, Advanced Native Geometry & Full Palermo Reconstruction Certification.
    CertifyM65 {
        #[arg(long, default_value = "D:\\Storage\\Project\\Engine MC\\rde-m65-evidence\\m65_run")]
        out_dir: PathBuf,
        #[arg(long, default_value = ".")]
        project: PathBuf,
    },
    /// Mandato 66: DragonCity Palermo Production World & Fully Editable Open World Certification.
    CertifyM66 {
        #[arg(long, default_value = "D:\\Storage\\Project\\Engine MC\\rde-m66-evidence")]
        out_dir: PathBuf,
        #[arg(long, default_value = ".")]
        project: PathBuf,
    },
    /// Generic DragonMaterial PBR texture collection importer, quality analyzer & map synthesizer.
    ImportMaterialCollection {
        #[arg(long)]
        source: PathBuf,
        #[arg(long)]
        out_textures: PathBuf,
        #[arg(long)]
        out_materials: PathBuf,
        #[arg(long, default_value_t = 2048)]
        target_size: u32,
        #[arg(long, default_value_t = 1024)]
        aux_size: u32,
        #[arg(long, default_value = "Content/Textures/DragonMaterialLib")]
        tex_prefix: String,
        #[arg(long, default_value = "Content/materials/dragon_material_lib")]
        mat_prefix: String,
    },
    /// Operational command (WS03): build or validate the canonical EditableWorldDocument (.rde_world.json) for a project.
    BuildProductionWorld {
        #[arg(long)]
        project: PathBuf,
        #[arg(long, default_value_t = false)]
        force: bool,
    },
    /// Mandato 64-GEO: Dragon Native Geometry MCP Server (JSON-RPC 2.0 over stdio).
    McpServer,
    /// DragonVault local-first content ecosystem commands (list, search, inspect, dependencies, validate, bench).
    Vault {
        #[command(subcommand)]
        action: vault_cmd::VaultAction,
    },
    /// DragonVault versioned collection distribution (`assets list|install|verify|update`).
    Assets {
        #[command(subcommand)]
        action: vault_cmd::AssetsAction,
    },
    /// DragonFX Showcase 3.0 dynamic catalog & 14-environment launcher.
    Showcase {
        #[arg(long)]
        env: Option<String>,
        #[arg(long)]
        list: bool,
    },
    /// Mandato 33 (WS02/WS29): Recursively scan any user 3D asset folder (read-only) with BLAKE3, mesh/texture/glTF extension audit.
    ScanAssets {
        /// Source folder containing GLB/glTF/OBJ/FBX/STL/ZIP assets (never modified).
        #[arg(long)]
        dir: PathBuf,
        /// Optional JSON inventory output file.
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Prepare an editable project and native standalone scene from one static glTF/GLB.
    StageModel {
        source: PathBuf,
        /// New project directory. Existing directories are never overwritten.
        #[arg(long)]
        out: PathBuf,
        /// Frame the scene from inside its bounds, for enclosed environments.
        #[arg(long)]
        interior: bool,
    },
    /// Mandato 33 (WS03/WS25/WS29): Run multi-threaded incremental asset import & DDC verification on any folder.
    ImportAssets {
        /// Source folder containing 3D assets (read-only).
        #[arg(long)]
        dir: PathBuf,
        /// Worker threads (default 4).
        #[arg(long, default_value_t = 4)]
        workers: usize,
        /// Force reimport even if BLAKE3 hash is unchanged.
        #[arg(long, default_value_t = false)]
        force: bool,
        /// Optional JSON batch progress report path.
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Mandato 50 (WS23/WS80): Author & round-trip validate complete data-driven DragonUI screens,
    /// theme tokens, and reusable UI prefabs for any project directory.
    UiScaffold {
        /// Project root directory containing Content/ and Saved/.
        #[arg(long)]
        project_dir: PathBuf,
        /// Primary HUD asset stem (default: WBP_MainHUD).
        #[arg(long, default_value = "WBP_MainHUD")]
        hud_name: String,
    },
}

fn send_live_rpc(addr: &str, req: &Value) -> anyhow::Result<Value> {
    let mut stream = TcpStream::connect(addr)?;
    writeln!(stream, "{}", serde_json::to_string(req)?)?;
    stream.flush()?;
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    Ok(serde_json::from_str(&line)?)
}

fn call_live_tool(addr: &str, tool: &str, arguments: Value) -> anyhow::Result<Value> {
    send_live_rpc(
        addr,
        &json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {
                "name": tool,
                "arguments": arguments
            }
        }),
    )
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Commands::McpStdio => {
            // Strict MCP stdio loop:
            // - Auto-proxies to the live Vulkan Editor if listening on `cli.addr`
            // - Falls back to standalone in-memory MCP server otherwise
            // - Properly ignores JSON-RPC notifications (requests with no `id`) so Antigravity / Claude Code / Codex / LM Studio never desync!
            let standalone = if TcpStream::connect(&cli.addr).is_err() {
                let ctx = EngineContext::new();
                ctx.logger.set_stdout(false);
                let coord = Arc::new(MultiAgentCoordinator::new());
                Some(McpServer::new(ctx, coord))
            } else {
                None
            };

            let stdin = std::io::stdin();
            let mut stdout = std::io::stdout();
            for line in stdin.lock().lines() {
                let line = line?;
                if line.trim().is_empty() {
                    continue;
                }
                if let Ok(req) = serde_json::from_str::<Value>(&line) {
                    let is_notification =
                        req.get("id").is_none() || req.get("id") == Some(&Value::Null);
                    let resp = if let Some(srv) = standalone.as_ref() {
                        srv.handle_jsonrpc(&req)
                    } else {
                        match send_live_rpc(&cli.addr, &req) {
                            Ok(r) => r,
                            Err(e) => json!({
                                "jsonrpc": "2.0",
                                "id": req.get("id").cloned().unwrap_or(Value::Null),
                                "error": { "code": -32001, "message": format!("Live Editor bridge unavailable ({}): {}", cli.addr, e) }
                            }),
                        }
                    };
                    if !is_notification {
                        writeln!(stdout, "{}", serde_json::to_string(&resp)?)?;
                        stdout.flush()?;
                    }
                }
            }
        }
        Commands::ServeHttp { bind } => {
            let ctx = EngineContext::new();
            let coord = Arc::new(MultiAgentCoordinator::new());
            let server = Arc::new(McpServer::new(ctx, coord));
            server.spawn_live_tcp_bridge(&bind)?;
            println!(
                "Standalone Multi-Protocol AI Bridge running on http://{}",
                bind
            );
            println!("  MCP HTTP      : POST http://{}/mcp", bind);
            println!("  OpenAI Tools  : GET  http://{}/openai/tools", bind);
            println!("  Tool Call     : POST http://{}/openai/tool_call", bind);
            println!("  Scene Snapshot: GET  http://{}/resources/scene", bind);
            println!("Press Ctrl+C to stop.");
            loop {
                std::thread::sleep(std::time::Duration::from_secs(60));
            }
        }
        Commands::Status => match TcpStream::connect(&cli.addr) {
            Ok(mut s) => {
                let _ = s.write_all(b"GET /health HTTP/1.1\r\nHost: localhost\r\n\r\n");
                let mut buf = String::new();
                use std::io::Read;
                let _ = s.read_to_string(&mut buf);
                if let Some((_, body)) = buf.split_once("\r\n\r\n") {
                    if let Ok(v) = serde_json::from_str::<Value>(body) {
                        println!("{}", serde_json::to_string_pretty(&v)?);
                    } else {
                        println!("{}", body);
                    }
                } else {
                    println!("Connected to {}, raw response: {}", cli.addr, buf);
                }
            }
            Err(e) => {
                println!(
                    "Live Editor AI Bridge is NOT running on {} ({}).",
                    cli.addr, e
                );
                println!("Start engine-editor.exe or run `engine-cli serve-http`.");
            }
        },
        Commands::Setup { target, write } => {
            let cwd = std::env::current_dir()?;
            let cli_exe = integrations::detect_cli_exe(&cwd);
            if write {
                let written = integrations::write_all_ai_configs(&cwd, &cli_exe, &cli.addr)?;
                println!("Generated AI Agent integration configs:");
                for p in written {
                    println!("  ✓ {}", p.display());
                }
            } else {
                match target.to_lowercase().as_str() {
                    "antigravity" => println!(
                        "{}",
                        integrations::antigravity_mcp_json(&cli_exe, &cli.addr)
                    ),
                    "claude" | "claude-code" => println!(
                        "{}",
                        integrations::claude_code_mcp_json(&cli_exe, &cli.addr)
                    ),
                    "codex" => println!("{}", integrations::codex_config_toml(&cli_exe, &cli.addr)),
                    "lmstudio" | "lm-studio" => {
                        println!("{}", integrations::lmstudio_mcp_json(&cli_exe, &cli.addr))
                    }
                    "unsloth" | "python" => {
                        println!("{}", integrations::unsloth_lmstudio_python_agent(&cli.addr))
                    }
                    _ => {
                        println!(
                            "=== Google Antigravity (mcp_config.json) ===\n{}\n",
                            integrations::antigravity_mcp_json(&cli_exe, &cli.addr)
                        );
                        println!(
                            "=== Claude Code (.mcp.json) ===\n{}\n",
                            integrations::claude_code_mcp_json(&cli_exe, &cli.addr)
                        );
                        println!(
                            "=== OpenAI Codex (~/.codex/config.toml) ===\n{}\n",
                            integrations::codex_config_toml(&cli_exe, &cli.addr)
                        );
                        println!(
                            "=== LM Studio (~/.lmstudio/mcp.json) ===\n{}\n",
                            integrations::lmstudio_mcp_json(&cli_exe, &cli.addr)
                        );
                        println!("Tip: Run `engine-cli setup all --write` to write .mcp.json and ai_configs/* (including Unsloth/LM Studio Python agent)!");
                    }
                }
            }
        }
        Commands::Tools { openai } => {
            let ctx = EngineContext::new();
            let srv = McpServer::new(ctx, Arc::new(MultiAgentCoordinator::new()));
            let out = if openai {
                srv.openai_tools_manifest()
            } else {
                srv.tools_manifest()
            };
            println!("{}", serde_json::to_string_pretty(&out)?);
        }
        Commands::Call { tool, args } => {
            let parsed: Value = serde_json::from_str(&args)?;
            let resp = call_live_tool(&cli.addr, &tool, parsed)?;
            println!("{}", serde_json::to_string_pretty(&resp)?);
        }
        Commands::Scene => {
            let resp = call_live_tool(&cli.addr, "engine.get_scene_snapshot", json!({}))?;
            println!("{}", serde_json::to_string_pretty(&resp)?);
        }
        Commands::Spawn {
            name,
            mesh,
            material,
            x,
            y,
            z,
        } => {
            let resp = call_live_tool(
                &cli.addr,
                "engine.spawn_entity",
                json!({ "agent_id": "engine-cli", "name": name, "mesh": mesh, "material": material, "position": [x, y, z] }),
            )?;
            println!("{}", serde_json::to_string_pretty(&resp)?);
        }
        Commands::Light {
            kind,
            name,
            x,
            y,
            z,
            intensity,
            radius,
            no_shadows,
        } => {
            let resp = call_live_tool(
                &cli.addr,
                "engine.spawn_light",
                json!({
                    "agent_id": "engine-cli",
                    "kind": kind,
                    "name": name,
                    "position": [x, y, z],
                    "intensity": intensity,
                    "radius": radius,
                    "cast_shadows": !no_shadows
                }),
            )?;
            println!("{}", serde_json::to_string_pretty(&resp)?);
        }
        Commands::Gi {
            quality,
            sun_yaw,
            sun_pitch,
            bounce,
            exposure,
            ao,
        } => {
            let mut args = json!({ "agent_id": "engine-cli" });
            if let Some(q) = quality {
                args["quality"] = json!(q);
            }
            if let Some(v) = sun_yaw {
                args["sun_yaw"] = json!(v);
            }
            if let Some(v) = sun_pitch {
                args["sun_pitch"] = json!(v);
            }
            if let Some(v) = bounce {
                args["bounce_intensity"] = json!(v);
            }
            if let Some(v) = exposure {
                args["exposure"] = json!(v);
            }
            if let Some(v) = ao {
                args["ao_strength"] = json!(v);
            }
            let resp = call_live_tool(&cli.addr, "engine.set_gi_settings", args)?;
            println!("{}", serde_json::to_string_pretty(&resp)?);
        }
        Commands::Camera {
            x,
            y,
            z,
            tx,
            ty,
            tz,
            fov,
        } => {
            let resp = call_live_tool(
                &cli.addr,
                "engine.set_camera",
                json!({ "position": [x, y, z], "target": [tx, ty, tz], "fov": fov }),
            )?;
            println!("{}", serde_json::to_string_pretty(&resp)?);
        }
        Commands::Pie { state } => {
            let start = matches!(
                state.to_lowercase().as_str(),
                "start" | "play" | "on" | "true" | "1"
            );
            let resp = call_live_tool(
                &cli.addr,
                "engine.pie_control",
                json!({ "playing": start, "pie_active": start }),
            )?;
            println!("{}", serde_json::to_string_pretty(&resp)?);
        }
        Commands::ViewMode { mode } => {
            let resp = call_live_tool(
                &cli.addr,
                "engine.set_viewport_mode",
                json!({ "mode": mode }),
            )?;
            println!("{}", serde_json::to_string_pretty(&resp)?);
        }
        Commands::VideoEffects {
            vertex_snap_grid,
            color_levels,
            crt_scanlines,
        } => {
            let mut effects = serde_json::Map::new();
            for (name, value) in [
                ("vertex_snap_grid", vertex_snap_grid),
                ("color_levels", color_levels),
                ("crt_scanlines", crt_scanlines),
            ] {
                if let Some(value) = value {
                    anyhow::ensure!(
                        value.is_finite() && value >= 0.0,
                        "{name} must be finite and nonnegative"
                    );
                    effects.insert(name.to_string(), json!(value));
                }
            }
            anyhow::ensure!(!effects.is_empty(), "Specify at least one video effect");
            let resp = call_live_tool(
                &cli.addr,
                "engine.set_video_effects",
                Value::Object(effects),
            )?;
            println!("{}", serde_json::to_string_pretty(&resp)?);
        }
        Commands::ImportGeojson { path } => {
            let geo = match path {
                Some(p) => Some(std::fs::read_to_string(p)?),
                None => None,
            };
            let mut args = json!({ "agent_id": "engine-cli" });
            if let Some(g) = geo {
                args["geojson"] = Value::String(g);
            }
            let resp = call_live_tool(&cli.addr, "engine.import_geojson", args)?;
            println!("{}", serde_json::to_string_pretty(&resp)?);
        }
        Commands::Entities => {
            let resp = call_live_tool(&cli.addr, "engine.list_entities", json!({}))?;
            println!("{}", serde_json::to_string_pretty(&resp)?);
        }
        Commands::Bench => {
            bench::run_all_benchmarks()?;
        }
        Commands::DragonGeometry {
            source,
            output,
            leaf_triangles,
        } => {
            dragon_geometry::cook(&source, &output, leaf_triangles)?;
        }
        Commands::BenchUi { out } => {
            bench_ui::run_ui_benchmarks(out.as_deref())?;
        }
        Commands::BenchPhysics => {
            bench_physics::run_physics_benchmarks()?;
        }
        Commands::BenchCollision => {
            bench_collision::run_collision_benchmarks()?;
        }
        Commands::BenchVfx => {
            bench_vfx::run_vfx_benchmarks()?;
        }
        Commands::BenchAnim => {
            bench_anim::run_animation_benchmarks()?;
        }
        Commands::Profiler => {
            let resp = call_live_tool(&cli.addr, "engine.get_profiler", json!({}))?;
            println!("{}", serde_json::to_string_pretty(&resp)?);
        }
        Commands::FireHook { hook_name, payload } => {
            let parsed: Value = serde_json::from_str(&payload).unwrap_or(Value::Null);
            let resp = call_live_tool(
                &cli.addr,
                "engine.fire_hook",
                json!({ "hook_name": hook_name, "payload": parsed }),
            )?;
            println!("{}", serde_json::to_string_pretty(&resp)?);
        }
        Commands::Hooks => {
            let resp = call_live_tool(&cli.addr, "engine.list_hooks", json!({}))?;
            println!("{}", serde_json::to_string_pretty(&resp)?);
        }
        Commands::BpList => {
            let resp = call_live_tool(&cli.addr, "engine.bp_list", json!({}))?;
            println!("{}", serde_json::to_string_pretty(&resp)?);
        }
        Commands::BpCreate { name } => {
            let resp = call_live_tool(&cli.addr, "engine.bp_create", json!({ "name": name }))?;
            println!("{}", serde_json::to_string_pretty(&resp)?);
        }
        Commands::BpVars { blueprint } => {
            let resp = call_live_tool(
                &cli.addr,
                "engine.bp_get_variables",
                json!({ "blueprint": blueprint }),
            )?;
            println!("{}", serde_json::to_string_pretty(&resp)?);
        }
        Commands::BpSetVar {
            blueprint,
            name,
            value,
        } => {
            let parsed: Value = serde_json::from_str(&value).unwrap_or(Value::String(value));
            let resp = call_live_tool(
                &cli.addr,
                "engine.bp_set_variable",
                json!({ "blueprint": blueprint, "name": name, "value": parsed }),
            )?;
            println!("{}", serde_json::to_string_pretty(&resp)?);
        }
        Commands::BpCompile { blueprint } => {
            let resp = call_live_tool(
                &cli.addr,
                "engine.bp_compile",
                json!({ "blueprint": blueprint }),
            )?;
            println!("{}", serde_json::to_string_pretty(&resp)?);
        }
        Commands::BpValidateFile { path } => {
            blueprint_file::validate(&path)?;
        }
        Commands::BpSchema { out } => {
            dragonscript_cmd::export_schema(out.as_deref())?;
        }
        Commands::BpPackGenerate { dir } => {
            dragonscript_cmd::generate_official_pack(&dir)?;
        }
        Commands::BpPackVerify { dir } => {
            dragonscript_cmd::verify_official_pack(&dir)?;
        }
        Commands::BenchDragonscript { out } => {
            dragonscript_cmd::run_dragonscript_benchmarks(out.as_deref())?;
        }
        Commands::BpTrigger {
            blueprint,
            event_name,
        } => {
            let resp = call_live_tool(
                &cli.addr,
                "engine.bp_trigger",
                json!({ "blueprint": blueprint, "event_name": event_name }),
            )?;
            println!("{}", serde_json::to_string_pretty(&resp)?);
        }
        Commands::BpExport { blueprint } => {
            let resp = call_live_tool(
                &cli.addr,
                "engine.bp_export_json",
                json!({ "blueprint": blueprint }),
            )?;
            println!("{}", serde_json::to_string_pretty(&resp)?);
        }
        Commands::Screenshot { path } => {
            let resp = call_live_tool(
                &cli.addr,
                "engine.capture_screenshot",
                json!({ "agent_id": "engine-cli", "path": path }),
            )?;
            println!("{}", serde_json::to_string_pretty(&resp)?);
        }
        Commands::InspectAsset { path } => {
            let bundle = engine_assets::import_model(&path)?;
            println!(
                "Asset '{}': {} meshes, {} materials, {} skeletons, warnings: {:?}",
                bundle.source_path,
                bundle.meshes.len(),
                bundle.materials.len(),
                bundle.skeletons.len(),
                bundle.warnings
            );
        }
        Commands::Ui {
            action,
            path,
            theme,
        } => {
            let ctx = EngineContext::new();
            ctx.logger.set_stdout(false);
            let srv = McpServer::new(ctx, Arc::new(MultiAgentCoordinator::new()));
            let (tool, args) = match action.as_str() {
                "inspect" => ("ui.inspect_tree", json!({ "path": path })),
                "validate" => ("ui.validate_layout", json!({ "path": path })),
                "apply-theme" => ("ui.apply_theme", json!({ "path": path, "theme": theme })),
                other => anyhow::bail!(
                    "Unknown UI action '{}'. Use: inspect | validate | apply-theme",
                    other
                ),
            };
            let res = srv.call_tool(tool, &args)?;
            println!("{}", serde_json::to_string_pretty(&res)?);
        }
        Commands::Cook {
            kind,
            input,
            out,
            profile,
        } => match kind.as_str() {
            "mesh" => {
                let bundle = engine_assets::import_model(std::path::Path::new(&input))?;
                let mut mesh = bundle
                    .meshes
                    .into_iter()
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("No meshes found in '{}'", input))?;
                engine_assets::mesh_opt::optimize_mesh_topology(&mut mesh);
                engine_assets::mesh_opt::generate_qem_lods(
                    &mut mesh,
                    &[(15.0, 0.50), (35.0, 0.22), (70.0, 0.10)],
                );
                let q = engine_assets::mesh_opt::evaluate_quantization_quality(&mesh);
                let cooked = engine_assets::cooked::cook_mesh_to_bytes(&mesh)?;
                if let Some(p) = out.parent() {
                    if !p.as_os_str().is_empty() {
                        std::fs::create_dir_all(p)?;
                    }
                }
                std::fs::write(&out, &cooked)?;
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "status": "cooked_mesh",
                        "out": out,
                        "triangles": mesh.triangle_count(),
                        "lods": mesh.lod_meshes.len(),
                        "uses_u16_ib": q.uses_u16_indices,
                        "cooked_bytes": cooked.len(),
                        "compact_vb_bytes": q.compact_vb_bytes,
                    }))?
                );
            }
            "recipe" => {
                let recipe = match input.as_str() {
                    "building" => engine_core::recipe::ObjectRecipe::preset_modular_building(),
                    "vehicle" => engine_core::recipe::ObjectRecipe::preset_modular_vehicle(),
                    path => {
                        let txt = std::fs::read_to_string(path)?;
                        if path.ends_with(".json") {
                            engine_core::recipe::ObjectRecipe::from_json(&txt)?
                        } else {
                            engine_core::recipe::ObjectRecipe::from_ron(&txt)?
                        }
                    }
                };
                let (mut mesh, vrep) =
                    engine_world::recipe_builder::build_mesh_from_recipe(&recipe)?;
                engine_assets::mesh_opt::optimize_mesh_topology(&mut mesh);
                engine_assets::mesh_opt::generate_qem_lods(
                    &mut mesh,
                    &[(18.0, 0.50), (45.0, 0.22)],
                );
                let cooked = engine_assets::cooked::cook_mesh_to_bytes(&mesh)?;
                if let Some(p) = out.parent() {
                    if !p.as_os_str().is_empty() {
                        std::fs::create_dir_all(p)?;
                    }
                }
                std::fs::write(&out, &cooked)?;
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "status": "cooked_recipe",
                        "recipe": recipe.name,
                        "out": out,
                        "triangles": mesh.triangle_count(),
                        "lods": mesh.lod_meshes.len(),
                        "sockets": recipe.sockets.sockets.len(),
                        "topology_clean": !vrep.has_hard_errors(),
                        "cooked_bytes": cooked.len(),
                    }))?
                );
            }
            "texture" => {
                let img = image::open(&input)?.to_rgba8();
                let (w, h) = img.dimensions();
                let prof = match profile.as_str() {
                    "normal" => engine_assets::texture_bcn::TextureProfile::NormalMap,
                    "mask" => engine_assets::texture_bcn::TextureProfile::LinearMask,
                    _ => engine_assets::texture_bcn::TextureProfile::AlbedoSrgb,
                };
                let bcn = engine_assets::texture_bcn::cook_rgba_to_bcn(img.as_raw(), w, h, prof)?;
                engine_assets::texture_bcn::save_cooked_bcn_file(&out, &bcn)?;
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "status": "cooked_bcn_texture",
                        "out": out,
                        "width": w,
                        "height": h,
                        "format": format!("{:?}", bcn.format),
                        "mips": bcn.mips.len(),
                        "vram_bytes": bcn.total_vram_bytes(),
                    }))?
                );
            }
            other => anyhow::bail!(
                "Unknown cook kind '{}'. Use: mesh | recipe | texture",
                other
            ),
        },
        Commands::BenchCamera => {
            bench_camera::run_camera_benchmark();
        }
        Commands::BenchEnv => {
            bench_env::run_environment_material_audio_destruction_benchmark();
        }
        Commands::BenchBp => {
            bench_bp::run_rust_blueprint_benchmark();
        }
        Commands::BenchArch { out } => {
            bench_arch::run_architecture_benchmarks(out.as_deref())?;
        }
        Commands::BenchGameplay { out } => {
            bench_gameplay::run_gameplay_benchmarks(out.as_deref())?;
        }
        Commands::BenchVulkan {
            out,
            validation_smoke,
        } => {
            bench_vulkan::run_vulkan_live_benchmark(out.as_deref(), validation_smoke)?;
        }
        Commands::BuildProject { spec } => {
            project_scaffold::build_project_from_spec(&spec)?;
        }
        Commands::VerifyProject { project } => {
            project_scaffold::verify_project_vertical_slice(&project)?;
        }
        Commands::GisFuse { config } => {
            project_scaffold::fuse_project_gis(&config)?;
        }
        Commands::PoiGenerate { config } => {
            project_scaffold::generate_project_poi_businesses(&config)?;
        }
        Commands::BuildingAudit { project } => {
            project_scaffold::audit_project_buildings(&project)?;
        }
        Commands::ValidateProjects { out } => {
            validate_projects::run_independent_projects_validation(out.as_deref())?;
        }
        Commands::ValidateGameplay { out } => {
            validate_gameplay::run_gameplay_validation(out.as_deref())?;
        }
        Commands::ValidateDecisionAsset { path } => {
            validate_decision_asset::validate(&path)?;
        }
        Commands::ValidateAiWorld { out } => {
            validate_ai_world::run(out.as_deref())?;
        }
        Commands::BenchLocomotion { out } => {
            bench_locomotion::run_locomotion_benchmarks(out.as_deref())?;
        }
        Commands::Cmd {
            action,
            args,
            dry_run,
        } => {
            let mut payload: Value = serde_json::from_str(&args)?;
            if let Some(obj) = payload.as_object_mut() {
                obj.insert("action".to_string(), json!(action));
                obj.insert("dry_run".to_string(), json!(dry_run));
            }
            let resp = call_live_tool(&cli.addr, "engine.command_execute", payload)?;
            println!("{}", serde_json::to_string_pretty(&resp)?);
        }
        Commands::ValidateLocomotion { out } => {
            validate_locomotion::run_locomotion_validation(out.as_deref())?;
        }
        Commands::BenchPipeline { out } => {
            bench_pipeline::run_pipeline_benchmarks(out.as_deref())?;
        }
        Commands::ValidateMesh {
            source,
            project_root,
            preserve_inverse_bind_matrices,
        } => {
            let bundle = if preserve_inverse_bind_matrices {
                let extension = source
                    .extension()
                    .and_then(|extension| extension.to_str())
                    .unwrap_or_default();
                anyhow::ensure!(
                    extension.eq_ignore_ascii_case("gltf") || extension.eq_ignore_ascii_case("glb"),
                    "--preserve-inverse-bind-matrices requires a glTF or GLB source"
                );
                engine_assets::import_gltf_preserving_inverse_bind_matrices(&source)?
            } else {
                engine_assets::import_model(&source)?
            };
            let report = engine_assets::interchange::validate_imported_bundle(
                &bundle,
                project_root.as_deref(),
            );
            println!("{}", serde_json::to_string_pretty(&report)?);
            anyhow::ensure!(report.valid, "Asset validation failed");
        }
        Commands::ValidateRig {
            path,
            profile,
            json,
        } => {
            validate_rig::run(&path, &profile, json)?;
        }
        Commands::ValidatePipeline { out } => {
            validate_pipeline::run_pipeline_validation(out.as_deref())?;
        }
        Commands::BenchAudio { out } => {
            bench_audio::run_audio_benchmarks(out.as_deref())?;
        }
        Commands::ValidateAudio { out } => {
            validate_audio::run_audio_validation(out.as_deref())?;
        }
        Commands::BenchRender { out } => {
            bench_render::run_render_benchmarks(out.as_deref())?;
        }
        Commands::ValidateRender { out } => {
            validate_render::run_render_validation(out.as_deref())?;
        }
        Commands::ValidatePhysics { out } => {
            validate_physics::run_physics_validation(out.as_deref())?;
        }
        Commands::BenchWorldSim { out } => {
            bench_world_sim::run_world_sim_benchmarks(out.as_deref())?;
        }
        Commands::ValidateWorldSim { out } => {
            validate_world_sim::run_world_sim_validation(out.as_deref())?;
        }
        Commands::Vault { action } => {
            vault_cmd::run_vault_command(action)?;
        }
        Commands::Assets { action } => {
            vault_cmd::run_assets_command(action)?;
        }
        Commands::Showcase { env, list } => {
            showcase_cmd::run_showcase(env.as_deref(), list)?;
        }
        Commands::StageModel {
            source,
            out,
            interior,
        } => {
            project_scaffold::stage_static_gltf(&source, &out, interior)?;
        }
        Commands::ScanAssets { dir, out } => {
            let inv = engine_assets::import_manager::scan_asset_directory(&dir)?;
            let text = serde_json::to_string_pretty(&inv)?;
            if let Some(p) = out {
                if let Some(parent) = p.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                std::fs::write(&p, &text)?;
            }
            println!("{text}");
        }
        Commands::ImportAssets {
            dir,
            workers,
            force,
            out,
        } => {
            let inv = engine_assets::import_manager::scan_asset_directory(&dir)?;
            let jobs: Vec<_> = inv
                .assets
                .iter()
                .map(|a| engine_assets::import_manager::ImportJobRequest {
                    path: PathBuf::from(&a.source_path),
                    priority: engine_assets::import_manager::ImportPriority::Normal,
                    force_reimport: force,
                    cook_runtime: true,
                })
                .collect();
            let mut mgr = engine_assets::import_manager::AssetImportManager::new(
                PathBuf::from("Saved/DDC/mandato33_import_index.json"),
                workers,
            );
            let prog = mgr.execute_incremental_batch(jobs)?;
            let text = serde_json::to_string_pretty(&prog)?;
            if let Some(p) = out {
                if let Some(parent) = p.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                std::fs::write(&p, &text)?;
            }
            println!("{text}");
        }
        Commands::UiScaffold {
            project_dir,
            hud_name,
        } => {
            use engine_ui::prefab::{UiPrefab, UI_PREFAB_VERSION};
            use engine_ui::screen_templates::{
                build_action_hud_tree, build_inventory_tree, build_main_menu_tree,
                build_npc_dialogue_tree, build_quest_journal_tree, build_shop_tree,
                build_world_map_tree, UiScreenWizardParams,
            };
            use engine_ui::style::ThemeTokens;
            use engine_ui::UiTree;
            use std::collections::BTreeMap;

            let mut params = UiScreenWizardParams::default();
            params.theme = ThemeTokens::metal_anime();
            if let Some(stem) = project_dir.file_name().and_then(|s| s.to_str()) {
                params.title = stem.to_uppercase();
            }

            let protag_path = project_dir.join("Content/Data/protagonist.json");
            if let Ok(txt) = std::fs::read_to_string(&protag_path) {
                if let Ok(v) = serde_json::from_str::<Value>(&txt) {
                    if let Some(p) = v.get("portrait_icon").and_then(|x| x.as_str()) {
                        params.portrait_asset = p.to_string();
                    }
                    if let Some(sub) = v.get("minimap_title").and_then(|x| x.as_str()) {
                        params.subtitle = sub.to_string();
                    }
                    if let Some(icons) = v.get("skill_icons").and_then(|x| x.as_object()) {
                        for (idx, (_, iv)) in icons.iter().take(4).enumerate() {
                            if let Some(ip) = iv.as_str() {
                                params.skill_icons[idx] = ip.to_string();
                            }
                        }
                    }
                }
            }
            let abil_path = project_dir.join("Content/Data/abilities.json");
            if let Ok(txt) = std::fs::read_to_string(&abil_path) {
                if let Ok(arr) = serde_json::from_str::<Vec<Value>>(&txt) {
                    let specials: Vec<&Value> = arr.iter().skip(1).take(4).collect();
                    for (idx, ab) in specials.into_iter().enumerate() {
                        if let Some(dn) = ab.get("display_name").and_then(|x| x.as_str()) {
                            params.skill_names[idx] = dn.to_string();
                        }
                    }
                }
            }

            let content_ui = project_dir.join("Content/UI");
            let saved_ui = project_dir.join("Saved/ui");
            let themes_dir = content_ui.join("Themes");
            let prefabs_dir = content_ui.join("Prefabs");
            std::fs::create_dir_all(&themes_dir)?;
            std::fs::create_dir_all(&prefabs_dir)?;
            std::fs::create_dir_all(&saved_ui)?;

            params
                .theme
                .save_to_file(&themes_dir.join("metal_anime.theme.json"))?;

            let screens = [
                (hud_name.as_str(), build_action_hud_tree(&params)),
                ("WBP_MainMenu", build_main_menu_tree(&params)),
                ("WBP_Inventory", build_inventory_tree(&params)),
                ("WBP_NpcDialogue", build_npc_dialogue_tree(&params)),
                ("WBP_QuestJournal", build_quest_journal_tree(&params)),
                ("WBP_Shop", build_shop_tree(&params)),
                ("WBP_WorldMap", build_world_map_tree(&params)),
            ];

            for (sname, tree) in screens {
                let cpath = content_ui.join(format!("{}.ui.json", sname));
                let spath = saved_ui.join(format!("{}.ui.json", sname));
                tree.save_to_file(&cpath)?;
                tree.save_to_file(&spath)?;
                // Round-trip verification (load -> build_draw_list)
                let reloaded = UiTree::load_from_file(&cpath)?;
                let cmds = reloaded.build_draw_list(1920.0, 1080.0);
                println!(
                    "[UI-Scaffold] ✓ {} ({} widgets, {} draw cmds) -> {}",
                    sname,
                    reloaded.widgets.len(),
                    cmds.len(),
                    cpath.display()
                );

                let prefab = UiPrefab {
                    version: UI_PREFAB_VERSION,
                    name: sname.to_string(),
                    category: "ProjectScreens".into(),
                    theme_name: params.theme.name.clone(),
                    tree: reloaded,
                    default_overrides: BTreeMap::new(),
                };
                std::fs::write(
                    prefabs_dir.join(format!("{}.uiprefab.json", sname)),
                    prefab.to_json()?,
                )?;
            }
        }
        Commands::PackageWorld {
            project,
            out,
            exe_name,
        } => {
            world_packager::package_project_world(&project, &out, exe_name.as_deref())?;
        }
        Commands::CertifyM62 { project, out_dir } => {
            certify_m62::run(&project, &out_dir)?;
        }
        Commands::CertifyM62Bis { project, out_dir } => {
            headless_studio::run_m62bis(&project, &out_dir)?;
        }
        Commands::CertifyM63 { project, out_dir } => {
            m63_studio::run_m63(&project, &out_dir)?;
        }
        Commands::CertifyM63Ui { out_dir } => {
            m63_ui_studio::run_m63_ui(&out_dir)?;
        }
        Commands::CertifyM64Geo { out_dir } => {
            m64_geo_studio::run_m64_geo(&out_dir)?;
        }
        Commands::CertifyM65 { out_dir, project } => {
            m65_studio::run_m65_certification(&out_dir, &project)?;
        }
        Commands::CertifyM66 { out_dir, project } => {
            m66_studio::run_m66_certification(&out_dir, &project)?;
        }
        Commands::ImportMaterialCollection {
            source,
            out_textures,
            out_materials,
            target_size,
            aux_size,
            tex_prefix,
            mat_prefix,
        } => {
            let opts = engine_assets::dragon_material_pipeline::DragonMaterialProcessOptions {
                target_resolution: target_size,
                aux_resolution: aux_size,
                portable_tex_prefix: tex_prefix,
                portable_mat_prefix: mat_prefix,
                ..Default::default()
            };
            let report = engine_assets::dragon_material_pipeline::process_texture_collection(
                &source,
                &out_textures,
                &out_materials,
                &opts,
            )?;
            println!(
                "DRAGON_MATERIAL_IMPORT {}",
                serde_json::json!({
                    "total_originals_analyzed": report.total_originals_analyzed,
                    "exact_duplicates": report.exact_duplicates,
                    "visually_similar_pairs": report.visually_similar_pairs,
                    "corrupt_images": report.corrupt_images,
                    "materials_identified": report.materials_identified,
                    "textures_corrected": report.textures_corrected,
                    "textures_discarded": report.textures_discarded,
                    "discarded": report.discarded,
                    "normal_maps_generated": report.normal_maps_generated,
                    "roughness_maps_generated": report.roughness_maps_generated,
                    "ao_maps_generated": report.ao_maps_generated,
                    "metallic_maps_generated": report.metallic_maps_generated,
                    "orm_packed_maps_generated": report.orm_packed_maps_generated,
                    "height_maps_generated": report.height_maps_generated,
                    "final_materials_usable": report.final_materials_usable,
                    "source_mb": (report.source_total_bytes as f64 / (1024.0 * 1024.0) * 100.0).round() / 100.0,
                    "output_mb": (report.output_total_bytes as f64 / (1024.0 * 1024.0) * 100.0).round() / 100.0,
                    "elapsed_ms": report.elapsed_ms,
                    "category_counts": report.category_counts,
                })
            );
        }
        Commands::BuildProductionWorld { project, force } => {
            let (doc_path, rebuilt, b_cnt, r_cnt) =
                engine_world::world_doc_m66::EditableWorldDocument::ensure_project_world_up_to_date(
                    &project,
                    force,
                )?;
            let idx_dir = project.join("Content/Data");
            let idx_path = idx_dir.join("palermo_citywide_index.rde_index.json");
            let idx = engine_world::world_doc_m66::CitywideWorldIndexM67H::build_from_palermo_tiles(&idx_dir)?;
            std::fs::write(&idx_path, serde_json::to_vec(&idx)?)?;
            println!(
                "PRODUCTION_WORLD_READY {}",
                serde_json::json!({
                    "world_doc": doc_path.display().to_string(),
                    "rebuilt": rebuilt,
                    "doc_buildings": b_cnt,
                    "doc_roads": r_cnt,
                    "citywide_tiles": idx.tiles.len(),
                    "citywide_buildings": idx.buildings.len(),
                    "citywide_roads": idx.roads.len(),
                })
            );
        }
        Commands::McpServer => {
            m64_geo_studio::run_mcp_stdio_server()?;
        }
    }
    Ok(())
}
