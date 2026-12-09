# Advanced Audio Engine, Spatial Audio & Procedural Sound System (Mandato Operativo 06)

## 1. Audit Iniziale & Architettura Prima / Dopo
- **Prima**:
  - `LiveAudioMixer` (`crates/engine_audio/src/mixer.rs`) allocava/droppava `Vec<f32>` nella callback WASAPI (`st.voices.retain(...)`), aveva un limite fisso di 32 voci con steal FIFO, nessun resampling sul sample rate, nessun switching dinamico del dispositivo e nessun bus reverb/delay real-time.
  - `engine_core` non esponeva componenti o code comandi audio (`AudioSourceComponent`, `AudioListenerComponent`, `AudioCommandQueue`).
  - Formati compressi (OGG/FLAC/MP3) e streaming ring-buffered erano assenti; 3-band EQ era solo offline.
  - Mancavano HRTF binaurale (ITD/ILD), Acoustic LOD con budget cache, sintesi multi-layer per veicoli con prospettiva abitacolo, sistema dialoghi con visemi/lip-sync e spettro/telemetria RT nell'editor.
- **Dopo**:
  - **Audio Core & RT Mixer (`mixer.rs`, `device.rs`, `dsp_rack.rs`)**:
    - Pool preallocato `MAX_RT_VOICES = 64` con coda di retirement differita (`retired_buffers`, zero deallocazioni nel thread audio real-time).
    - Stealing basato su priorità + **Voice Virtualization** con avanzamento del cursore temporale e ri-promozione automatica.
    - DSP per-bus real-time zero-alloc (`RtBiquad` Low/High shelf, `RtReverbTank` Schroeder stereo, `RtDelayLine`, `soft_saturate`, sidechain ducking Voice -> Music).
    - Telemetria lock-free (`AudioRtTelemetry`: callback µs, max µs, underrun, voci attive/virtuali, spettro a 8 bande).
    - Enumerazione/switch dispositivi (`device.rs`) con fallback automatico `NullHeadlessFallback`.
  - **Streaming & Formati (`streaming.rs`)**:
    - Decoder `symphonia` (WAV, OGG Vorbis, FLAC, MP3), resampler stereo, normalizzazione, analisi loudness/picchi a 64 bin, `StreamingRingBuffer`, e formato cooked `.eaudio`.
  - **Spazializzazione 3D & Acustica (`middleware/spatial.rs`, `acoustics.rs`)**:
    - Coni di emissione, spread, raggio volumetrico, emettitori su polilinea/AABB (`closest_point_on_polyline`, `closest_point_on_aabb`), HRTF binaurale (ITD + head-shadow ILD).
    - `AcousticLodTier` + `AcousticBudgetCache` + propagazione subacquea (`underwater`).
  - **Sistemi di Dominio & Dialoghi (`domain_systems.rs`, `dialogue_audio.rs`)**:
    - `PhysicsAudioCoordinator` (deduplicazione contatti + cooldown), `CharacterAudioRig` (passi per superficie/velocità/peso/calzature), `VehicleAudioRig` (motore multi-layer RPM + prospettive `InteriorClosed`/`Exterior`/ecc.), `CombatAudioDirector`, `OpenWorldAmbienceDirector`, `MusicStemDirector` (Quartz BPM/beat/bar), `DialogueVoicePlayer` (visemi real-time + `FormantOfflineTts`).
  - **Libreria Preset (§19)**: 32 preset procedurali license-clean in `MetaSoundPatch::default_library()`.
  - **Integrazione Cross-Crate**:
    - `crates/engine_core/src/audio_types.rs` (`AudioSourceComponent`, `AudioListenerComponent`, `AcousticMaterialKind`, `AudioCommandQueue` su `EngineContext`).
    - Editor (`middleware_panel.rs` con spettro 8 bande + telemetria + sends + device switcher; `main.rs` con hook `audio.play_3d` e `audio.set_portal`; `pie_loop.rs` con `VehicleAudioRig`).
    - MCP (`engine.audio_list_patches` aggiornato + `AudioCommandQueue`).

## 2. Benchmark & Validazione (Release)
- `engine-cli bench-audio --out docs/benchmarks/audio_after.json`:
  - Mixer RT (512 frame @ 48 kHz, 96 voci sottomesse): `avg_block_us = 211.38 µs` (`1.98%` CPU rispetto al budget di `10,666.67 µs`), `p95 = 557.30 µs`, `p99 = 738.20 µs`.
  - Acoustic LOD (1,000 emitter): `230.50 µs` (cold) -> `45.30 µs` (warm cached) = **5.09x speedup**.
  - Cook `.eaudio` + resample 48kHz->44.1kHz + analisi: `12.58 ms` (`476,292` byte).
- `engine-cli validate-audio --out docs/benchmarks/audio_validation_report.json`:
  - Verifica tutte le **11 scene indipendenti** (§23) + discovery dinamica dei progetti su disco (`ProjectManifest::list_existing_projects()`).
