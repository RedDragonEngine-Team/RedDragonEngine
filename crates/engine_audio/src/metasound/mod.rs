//! Modular UE5-style MetaSound Audio Graph Subsystem.
//! Organized cleanly into:
//! - `nodes`  : Typed pins, AudioBus, MetaSoundParam, StereoBuffer, and 26 DSP node definitions
//! - `dsp`    : Pure-Rust DSP kernels (Biquad filters, Comb, AllPass, Schroeder Reverb, Chorus)
//! - `graph`  : `MetaSoundPatch` DAG topological compiler & stereo PCM block renderer
//! - `presets`: 9 built-in procedural MetaSound patches

pub mod dsp;
pub mod graph;
pub mod nodes;
pub mod presets;

pub use graph::MetaSoundPatch;
pub use nodes::{
    AudioBus, DspNode, DspNodeKind, MetaSoundParam, SoundLink, SoundNodeId, SoundPinDef,
    SoundPinType, StereoBuffer,
};
