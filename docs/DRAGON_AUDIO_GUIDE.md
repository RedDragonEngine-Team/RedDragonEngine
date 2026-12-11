# DragonAudio Professional Guide (WS11–WS16)

## Architecture
- **Real-Time Mixer & DSP** (`crates/engine_audio/src/{mixer,dsp_rack,dragon_audio_suite}.rs`): lock-free WASAPI mixer with 64 active RT voices, EQ, reverb, delay, sidechain ducking, denormal flushing (`flush_denormal`), click-free parameter smoothing (`ParamSmoother`), and soft-clipping brickwall limiter (`soft_limit`).
- **Voice Virtualization & Lifecycle** (`DragonAudioVoiceManager`): supports 32–512+ logical sources against a hard active voice budget (64), priority+distance voice stealing, pause/resume/stop, entity-destruction cleanup (`stop_owner`), and scene transition cleanup (`clear_scene_sources`).
- **Spatial Audio & Acoustics** (`acoustics.rs`, `middleware/spatial.rs`, `DirectionalCone`, `PhysicsOcclusionAdapter`): 3D attenuation, directional cones, Doppler, reverb zones, and decoupled physics occlusion adapter (zero coupling to `engine_render` or virtualized geometry).
- **DragonSoundGraph** (`metasound/`): DAG procedural audio graph (`MetaSoundPatch`, 26 DSP node types).
- **Dynamic Music** (`DynamicMusicController`, `QuartzClock`, `InteractiveMusicDirector`): BPM/bar-quantized state transitions, adaptive intensity stems, and gameplay-triggered stingers.
- **26 Original Procedural Presets**: `synthesize_audio_preset` synthesizes verified clip-free stereo PCM for all 26 WS16 categories (100% original procedural DSP, zero copyrighted third-party assets).

## Verification
```powershell
$env:CARGO_TARGET_DIR = "D:\rde-p01-target"
cargo test -p engine_audio
```
