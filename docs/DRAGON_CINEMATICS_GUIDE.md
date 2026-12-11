# DragonCinematics & DragonCamera Guide (WS31–WS33)

## DragonCamera (`crates/engine_gameplay/src/dragon_cinematics_suite.rs`, `cinematic/director.rs`)
- **11 Modes**: `FirstPerson`, `ThirdPerson`, `OverTheShoulder`, `TopDown`, `Isometric`, `SideScrolling`, `Fighting`, `Racing`, `Free`, `Spectator`, `Cinematic`.
- Smooth follow/lag, trauma shake, recoil pitch decay, multi-target framing (`frame_multi_target`), and decoupled `CameraCollisionAdapter` trait (zero Vulkan/TAA/motion-vector edits).

## Cinematic Sequencer & 10 Templates
- `DragonSequencerPlayer`: multi-track timeline (`CameraCut`, `Transform`, `AnimationCue`, `AudioCue`, `DialogueCue`, `Subtitle`, `UiToggle`, `GameplayEvent`, `VfxCue`, `Property`), scrub, frame step, playback, input locking, skip (fires mandatory gameplay events), and guaranteed `PreSequenceRestoreState` restoration.
- **10 Templates** (`CinematicTemplateKind::ALL`): `GameIntro`, `CinematicConversation`, `CharacterPresentation`, `BossEntrance`, `SceneTransition`, `QuestCompletion`, `CameraFlyThrough`, `VehiclePresentation`, `CombatSequence`, `NarrativeEnding`.

## Verification
```powershell
$env:CARGO_TARGET_DIR = "D:\rde-p01-target"
cargo test -p engine_gameplay dragon_cinematics_suite
```
