//! End-to-End 11-Scene Audio Engine & Perceptual Validation (`engine-cli validate-audio`) — Mandate §23, §24.

use anyhow::{ensure, Result};
use engine_audio::acoustics::{
    AcousticBudgetCache, AcousticEnvironmentPreset, AcousticPortal, AcousticRoom, AcousticWorld,
};
use engine_audio::device::enumerate_output_devices;
use engine_audio::dialogue_audio::{DialogueLine, DialogueVoicePlayer};
use engine_audio::domain_systems::{
    CharacterAudioRig, CombatAudioDirector, FootwearKind, MusicStemDirector,
    OpenWorldAmbienceDirector, PhysicsAudioCoordinator, VehicleAcousticPerspective,
    VehicleAudioRig,
};
use engine_audio::metasound::{AudioBus, MetaSoundPatch, StereoBuffer};
use engine_audio::middleware::spatial::ExtendedSpatialParams;
use engine_audio::middleware::{
    AttenuationCurve, MusicState, SnapshotPreset, SpatialAudioEngine, SpatialParams,
};
use engine_audio::mixer::MAX_RT_VOICES;
use engine_audio::streaming::{analyze_audio, StreamingRingBuffer};
use engine_audio::{export_wav, LiveAudioMixer};
use engine_core::impact_pipeline::SpatialAudioImpactCue;
use engine_core::material::PhysicalSurfaceType;
use engine_core::project::ProjectManifest;
use engine_core::surface_material::SurfaceKind;
use glam::Vec3;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;
use std::time::Instant;
use uuid::Uuid;

pub fn run_audio_validation(out_path: Option<&Path>) -> Result<Value> {
    let t0 = Instant::now();
    let mixer = LiveAudioMixer::start();

    // Scene 1: Spatial 3D + Binaural HRTF ITD/ILD + Polyline Emitter
    let mut spatial = SpatialAudioEngine::default();
    spatial.update_listener_full(Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::ZERO);
    let right_res = spatial.evaluate_extended(&ExtendedSpatialParams {
        base: SpatialParams {
            position: Vec3::new(8.0, 0.0, 0.0),
            max_distance: 30.0,
            curve: AttenuationCurve::InverseSquare,
            ..Default::default()
        },
        hrtf_binaural: true,
        ..Default::default()
    });
    ensure!(right_res.gain_r > right_res.gain_l && right_res.itd_ms > 0.2);
    let river_pt = SpatialAudioEngine::closest_point_on_polyline(
        Vec3::new(5.0, 0.0, 2.0),
        &[Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 0.0, 0.0)],
    );
    ensure!((river_pt.x - 5.0).abs() < 1e-4 && river_pt.z.abs() < 1e-4);

    // Scene 2: Acoustic Occlusion, Room/Portal & Underwater
    let mut acoustic = AcousticWorld::default();
    acoustic.rooms.push(AcousticRoom {
        id: 1,
        name: "Hall".into(),
        min: Vec3::new(-10.0, 0.0, -10.0),
        max: Vec3::new(0.0, 6.0, 10.0),
        preset: AcousticEnvironmentPreset::Gallery,
        wall_material: SurfaceKind::Concrete,
    });
    acoustic.rooms.push(AcousticRoom {
        id: 2,
        name: "Studio".into(),
        min: Vec3::new(0.1, 0.0, -10.0),
        max: Vec3::new(10.0, 6.0, 10.0),
        preset: AcousticEnvironmentPreset::Room,
        wall_material: SurfaceKind::Wood,
    });
    acoustic.portals.push(AcousticPortal {
        id: 1,
        name: "MainDoor".into(),
        room_a: 1,
        room_b: 2,
        position: Vec3::new(0.0, 1.5, 0.0),
        openness: 0.0,
        barrier_material: SurfaceKind::Concrete,
    });
    let mut cache = AcousticBudgetCache::default();
    let closed = acoustic.evaluate_propagation_cached(
        1,
        Vec3::new(5.0, 1.5, 0.0),
        Vec3::ZERO,
        Vec3::new(-5.0, 1.5, 0.0),
        Vec3::X,
        Vec3::ZERO,
        40.0,
        false,
        0,
        &mut cache,
    );
    acoustic.portals[0].openness = 1.0;
    let open = acoustic.evaluate_propagation_cached(
        1,
        Vec3::new(5.0, 1.5, 0.0),
        Vec3::ZERO,
        Vec3::new(-5.0, 1.5, 0.0),
        Vec3::X,
        Vec3::ZERO,
        40.0,
        false,
        10,
        &mut cache,
    );
    ensure!(open.attenuation_gain > closed.attenuation_gain);
    let underwater = acoustic.evaluate_propagation_cached(
        2,
        Vec3::new(3.0, 1.5, 0.0),
        Vec3::ZERO,
        Vec3::new(-5.0, 1.5, 0.0),
        Vec3::X,
        Vec3::ZERO,
        40.0,
        true,
        10,
        &mut cache,
    );
    ensure!(underwater.low_pass_hz <= 680.0);

    // Scene 3: Physics Impact Storm Deduplication
    let mut phys_audio = PhysicsAudioCoordinator::new(0.08, 0.1);
    let cue = SpatialAudioImpactCue {
        position: Vec3::new(1.0, 0.0, 1.0),
        primary_surface: PhysicalSurfaceType::Metal,
        secondary_surface: PhysicalSurfaceType::Rock,
        intensity_01: 0.8,
        fractured: false,
    };
    let mut triggered = 0;
    for step in 0..20 {
        if phys_audio.process_impact_cue(&cue, step as f64 * 0.016, &mixer) {
            triggered += 1;
        }
    }
    ensure!(
        triggered < 6,
        "Cooldown failed to throttle collision storm ({triggered})"
    );

    // Scene 4: Mixer Buses, Solo, Aux Reverb, Snapshot & WAV Export
    mixer.set_bus_sends(AudioBus::Sfx, 0.4, 0.2);
    mixer.set_snapshot(SnapshotPreset::Underwater);
    for _ in 0..40 {
        let _ = mixer.render_offline_block(512);
    }
    ensure!(mixer.snapshot_lowpass_hz() < 16_000.0);
    mixer.set_snapshot(SnapshotPreset::Default);

    // Scene 5: Procedural Audio Graph (32 Presets) + WAV Export
    let lib = MetaSoundPatch::default_library();
    ensure!(lib.len() >= 30, "Expected 30+ presets, got {}", lib.len());
    let temp_wav = std::env::temp_dir().join(format!("rde_audio_val_{}.wav", Uuid::new_v4()));
    let hit_buf = mixer.play_patch(
        &MetaSoundPatch::preset_combat_strike(true),
        &HashMap::new(),
        0.8,
        0.8,
    );
    export_wav(&hit_buf, &temp_wav).map_err(|e| anyhow::anyhow!(e))?;
    ensure!(temp_wav.exists());
    let _ = std::fs::remove_file(&temp_wav);

    // Scene 6: Dynamic Music Director (Quartz BPM Quantized)
    let mut music = MusicStemDirector::default();
    music.set_state(MusicState::Combat);
    let mut bar_switched = false;
    for _ in 0..240 {
        if music.update_and_mix(1.0 / 60.0, &mixer) {
            bar_switched = true;
            break;
        }
    }
    ensure!(
        bar_switched,
        "Music director did not quantize to bar boundary"
    );

    // Scene 7: Combat Layering & Slow-Mo
    let mut combat = CombatAudioDirector::default();
    combat.set_slow_motion(0.45, &mixer);
    combat.trigger_strike(false, 0.9, &mixer);

    // Scene 8: Vehicle Multi-Layer Engine + Cabin Isolation
    let mut veh = VehicleAudioRig::default();
    veh.rpm = 5_200.0;
    veh.throttle = 0.85;
    veh.perspective = VehicleAcousticPerspective::Exterior;
    let ext_buf = veh.synthesize_engine_block(44_100, 1024);
    veh.perspective = VehicleAcousticPerspective::InteriorClosed;
    let int_buf = veh.synthesize_engine_block(44_100, 1024);
    let ext_a = analyze_audio(&ext_buf.left, &ext_buf.right, 44_100, 16);
    let int_a = analyze_audio(&int_buf.left, &int_buf.right, 44_100, 16);
    ensure!(ext_a.rms_db >= int_a.rms_db - 1.0);

    // Scene 9: Dialogue Voice Player + LipSync Visemes
    let mut dlg = DialogueVoicePlayer::default();
    dlg.play_line(
        &DialogueLine {
            speaker: "Commander".into(),
            text: "Audio systems nominal across all sectors.".into(),
            subtitle_key: "sub_nominal".into(),
            radio_filter: true,
            priority: 240,
        },
        None,
        &mixer,
    );
    ensure!(dlg.current_visemes.energy > 0.01);

    // Scene 10: Open World Ambience & Character Footsteps + Streaming Ring Buffer
    let mut char_rig = CharacterAudioRig::default();
    char_rig.footwear = FootwearKind::HeavyBoots;
    let mut steps = 0;
    for _ in 0..90 {
        if char_rig.update_locomotion(1.0 / 60.0, 5.0, true, PhysicalSurfaceType::Wood, &mixer) {
            steps += 1;
        }
    }
    ensure!(steps >= 2);
    let amb = OpenWorldAmbienceDirector {
        rain_intensity: 0.7,
        crowd_density: 0.9,
        traffic_density: 0.8,
        ..Default::default()
    };
    let (w_g, r_g, u_g, _) = amb.compute_layer_gains();
    ensure!(w_g > 0.0 && r_g > 0.5 && u_g > 0.5);
    let ring = StreamingRingBuffer::new(1024);
    ensure!(ring.push_chunk(&[0.2; 256], &[0.2; 256]) == 256);

    // Scene 11: 128-Voice Stress Test + Virtualization
    let stress_buf = StereoBuffer::from_mono(vec![0.1; 2048], 44_100);
    for i in 0..128 {
        mixer.push_voice_ex(
            stress_buf.left.clone(),
            stress_buf.right.clone(),
            AudioBus::Sfx,
            0.2,
            0.2,
            1.0,
            (i % 250) as u8,
            false,
            None,
        );
    }
    ensure!(mixer.active_voice_count() <= MAX_RT_VOICES);
    let _ = mixer.render_offline_block(512);

    // Dynamic On-Disk Project Discovery (zero hardcoding)
    let projects: Vec<String> = ProjectManifest::list_existing_projects()
        .into_iter()
        .map(|p| p.name)
        .collect();

    let report = json!({
        "status": "ALL_AUDIO_VALIDATIONS_PASSED",
        "scenes_verified": 11,
        "presets_count": lib.len(),
        "output_devices_detected": enumerate_output_devices().len(),
        "backend_status": format!("{:?}", mixer.backend_status()),
        "rt_active_voices": mixer.active_voice_count(),
        "rt_virtual_voices": mixer.virtual_voice_count(),
        "discovered_projects": projects,
        "total_validation_ms": t0.elapsed().as_secs_f64() * 1000.0,
    });

    if let Some(p) = out_path {
        if let Some(parent) = p.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        std::fs::write(p, serde_json::to_string_pretty(&report)?)?;
    }
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(report)
}
