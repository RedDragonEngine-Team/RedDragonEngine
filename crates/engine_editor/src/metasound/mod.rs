//! Modular UE5-Style MetaSound Audio Middleware Editor (`metasound/`).
//! Tabs:
//! - `🎛 DSP Graph` : Interactive node graph, waveform oscilloscope, parameters & WASAPI audition
//! - `🎚 Middleware`: Audio Mix Snapshots, Submix Rack (Solo/EQ/Ducking/Limiter), Quartz Music Director, 3D Spatial & SoundCues

pub mod graph_view;
pub mod inspector;
pub mod middleware_panel;
pub mod palette;

use engine_audio::LiveAudioMixer;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MetaSoundTab {
    DspGraph,
    Middleware,
}

pub struct MetaSoundEditorState {
    pub active_tab: MetaSoundTab,
    pub graph: graph_view::MetaSoundGraphViewState,
    pub middleware: middleware_panel::MiddlewarePanelState,
}

impl Default for MetaSoundEditorState {
    fn default() -> Self {
        Self {
            active_tab: MetaSoundTab::DspGraph,
            graph: graph_view::MetaSoundGraphViewState::default(),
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
    ui.horizontal(|ui| {
        ui.selectable_value(&mut state.active_tab, MetaSoundTab::DspGraph, "🎛 DSP Node Graph");
        ui.selectable_value(
            &mut state.active_tab,
            MetaSoundTab::Middleware,
            "🎚 Audio Middleware (Mix Snapshots · Submix EQ · Quartz Music · 3D Spatial · SoundCues)",
        );
    });
    ui.separator();

    match state.active_tab {
        MetaSoundTab::DspGraph => {
            graph_view::draw_metasound_graph_view(ui, &mut state.graph, mixer, samples_lib);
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
