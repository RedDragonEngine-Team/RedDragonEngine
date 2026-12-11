//! Modular UE5-Style MetaSound Audio Middleware Editor (`metasound/`).
//! Tabs:
//! - `🎛 DSP Graph` : Interactive node graph, waveform oscilloscope, parameters & WASAPI audition
//! - `🎚 Middleware`: Audio Mix Snapshots, Submix Rack (Solo/EQ/Ducking/Limiter), Quartz Music Director, 3D Spatial & SoundCues

pub mod graph_view;
pub mod inspector;
pub mod middleware_panel;
pub mod palette;
pub mod sound_wave_editor;

use engine_audio::LiveAudioMixer;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MetaSoundTab {
    DspGraph,
    SoundWave,
    Attenuation,
    Middleware,
}

pub struct MetaSoundEditorState {
    pub active_tab: MetaSoundTab,
    pub graph: graph_view::MetaSoundGraphViewState,
    pub sound_wave: sound_wave_editor::SoundWaveEditorState,
    pub attenuation: sound_wave_editor::SoundAttenuationEditorState,
    pub middleware: middleware_panel::MiddlewarePanelState,
}

impl Default for MetaSoundEditorState {
    fn default() -> Self {
        Self {
            active_tab: MetaSoundTab::DspGraph,
            graph: graph_view::MetaSoundGraphViewState::default(),
            sound_wave: sound_wave_editor::SoundWaveEditorState::default(),
            attenuation: sound_wave_editor::SoundAttenuationEditorState::default(),
            middleware: middleware_panel::MiddlewarePanelState::default(),
        }
    }
}

pub fn draw_metasound_editor(
    ui: &mut egui::Ui,
    state: &mut MetaSoundEditorState,
    mixer: &LiveAudioMixer,
    samples_lib: &HashMap<String, Vec<f32>>,
) {
    let dt = ui.input(|i| i.unstable_dt).clamp(0.001, 0.05);
    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(
            &mut state.active_tab,
            MetaSoundTab::DspGraph,
            "🎛 MetaSound DSP Graph",
        );
        ui.selectable_value(
            &mut state.active_tab,
            MetaSoundTab::SoundWave,
            "🔊 Sound Wave Editor",
        );
        ui.selectable_value(
            &mut state.active_tab,
            MetaSoundTab::Attenuation,
            "📡 Sound Attenuation",
        );
        ui.selectable_value(
            &mut state.active_tab,
            MetaSoundTab::Middleware,
            "🎚 Audio Middleware (SoundCues · Sound Mix · Submix EQ · Quartz)",
        );
    });
    ui.separator();

    match state.active_tab {
        MetaSoundTab::DspGraph => {
            graph_view::draw_metasound_graph_view(ui, &mut state.graph, mixer, samples_lib);
        }
        MetaSoundTab::SoundWave => {
            if let Some(new_patch) = sound_wave_editor::draw_sound_wave_editor(
                ui,
                &mut state.sound_wave,
                mixer,
                samples_lib,
            ) {
                state.graph.patches.push(new_patch);
                state.graph.active_idx = state.graph.patches.len() - 1;
                state.graph.selected_node = None;
                state.active_tab = MetaSoundTab::DspGraph;
            }
        }
        MetaSoundTab::Attenuation => {
            sound_wave_editor::draw_sound_attenuation_editor(ui, &mut state.attenuation);
        }
        MetaSoundTab::Middleware => {
            middleware_panel::draw_middleware_panel(
                ui,
                &mut state.middleware,
                &state.graph.patches,
                state.graph.active_idx,
                mixer,
                samples_lib,
                dt,
            );
        }
    }
}
