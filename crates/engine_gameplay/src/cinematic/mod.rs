//! Advanced Camera, Physical Cinematography, Spline Rigs, Automated Director,
//! Multi-Track Sequencer, Replay Recorder & Photo Mode Subsystem.

pub mod director;
pub mod optics;
pub mod sequencer;
pub mod spline_rig;

#[cfg(test)]
mod tests_cinematic;

pub use director::{
    generate_shot_list_from_prompt, AutoDirector, BlendCurve, CameraStack, CameraZone,
    DirectorCandidate, DirectorConfig, ShotType, VirtualCamera,
};
pub use optics::{
    CameraPose, CineLensSpec, DepthOfFieldRange, ProjectionKind, SensorFilmback, SensorPreset,
};
pub use sequencer::{
    CameraCutSegment, CinematicSequence, CurveInterpolation, FloatKeyframe, FloatTrack, FrameRate,
    PhotoModeController, ReplayEntityState, ReplayFrame, ReplayRecorder, SequenceEvalOutput,
    SequenceEvent, SequencePlayer, TransformKeyframe, TransformTrack,
};
pub use spline_rig::{
    CameraShakeInstance, CameraShakeStack, CameraSplinePath, SplineControlPoint, SpringArmRig,
};
