//! UE5 MetaSound 46-Node Searchable DSP Palette (`metasound/palette.rs`).

use egui::{Color32, RichText};
use engine_audio::DspNodeKind;

pub struct DspPaletteEntry {
    pub title: &'static str,
    pub category: &'static str,
    pub tooltip: &'static str,
    pub make_kind: fn() -> DspNodeKind,
}

pub fn category_accent_color(category: &str) -> Color32 {
    match category {
        "Generator" => Color32::from_rgb(28, 138, 168),
        "Envelope / Mod" => Color32::from_rgb(184, 130, 32),
        "Filter" => Color32::from_rgb(46, 102, 196),
        "Time / Space FX" => Color32::from_rgb(128, 66, 186),
        "Dynamics / FX" => Color32::from_rgb(186, 68, 68),
        _ => Color32::from_rgb(46, 148, 86),
    }
}

pub const CATEGORIES: [&str; 6] = [
    "Generator",
    "Envelope / Mod",
    "Filter",
    "Time / Space FX",
    "Dynamics / FX",
    "Routing / Output",
];

pub fn dsp_palette_entries() -> Vec<DspPaletteEntry> {
    vec![
        // --- Generator ---
        DspPaletteEntry {
            title: "Sine Oscillator",
            category: "Generator",
            tooltip: "Oscillatore sinusoidale puro (sub-bass, toni puliti, modulazione FM).",
            make_kind: || DspNodeKind::SineOsc { freq_hz: 220.0, gain: 0.55 },
        },
        DspPaletteEntry {
            title: "Saw Oscillator",
            category: "Generator",
            tooltip: "Onda a dente di sega ricca di armoniche (lead, brass, pad analogici).",
            make_kind: || DspNodeKind::SawOsc { freq_hz: 220.0, gain: 0.45 },
        },
        DspPaletteEntry {
            title: "Square Oscillator",
            category: "Generator",
            tooltip: "Onda quadra/pulse con Duty Cycle regolabile (chiptune, bassi, clarinetto).",
            make_kind: || DspNodeKind::SquareOsc { freq_hz: 220.0, duty: 0.5, gain: 0.4 },
        },
        DspPaletteEntry {
            title: "Triangle Oscillator",
            category: "Generator",
            tooltip: "Onda triangolare morbida con armoniche dispari attenuate.",
            make_kind: || DspNodeKind::TriangleOsc { freq_hz: 220.0, gain: 0.55 },
        },
        DspPaletteEntry {
            title: "SuperSaw (7-Voice)",
            category: "Generator",
            tooltip: "Fino a 7 oscillatori Saw detunati e distribuiti in stereo (pad e synth epici).",
            make_kind: || DspNodeKind::SuperSaw { freq_hz: 110.0, detune_cents: 18.0, voices: 7, gain: 0.55 },
        },
        DspPaletteEntry {
            title: "Sub Oscillator",
            category: "Generator",
            tooltip: "Oscillatore sub-armonico (-1/-2/-3 ottave) con blend Sine+Triangle per bassi profondi.",
            make_kind: || DspNodeKind::SubOscillator { freq_hz: 110.0, octave_down: 1, gain: 0.65 },
        },
        DspPaletteEntry {
            title: "White Noise",
            category: "Generator",
            tooltip: "Rumore bianco uniforme (transienti, impatti, rullanti, vento).",
            make_kind: || DspNodeKind::WhiteNoise { gain: 0.35, seed: 1337 },
        },
        DspPaletteEntry {
            title: "Pink Noise",
            category: "Generator",
            tooltip: "Rumore rosa -3dB/ottava (esplosioni, cascate, atmosfera naturale).",
            make_kind: || DspNodeKind::PinkNoise { gain: 0.5, seed: 777 },
        },
        DspPaletteEntry {
            title: "Brown Noise",
            category: "Generator",
            tooltip: "Rumore marrone -6dB/ottava (tuoni, rombi sismici, droni profondi).",
            make_kind: || DspNodeKind::BrownNoise { gain: 0.6, seed: 404 },
        },
        DspPaletteEntry {
            title: "FM Synthesizer",
            category: "Generator",
            tooltip: "Sintesi a modulazione di frequenza 2-operatori (campane, sci-fi, bassi metallici).",
            make_kind: || DspNodeKind::FmSynth { carrier_hz: 220.0, mod_hz: 110.0, mod_index: 3.0, gain: 0.5 },
        },
        DspPaletteEntry {
            title: "Karplus-Strong String",
            category: "Generator",
            tooltip: "Modello fisico a corda pizzicata (chitarra, liuto, arpa, pizzicati).",
            make_kind: || DspNodeKind::KarplusStrong { freq_hz: 220.0, decay: 0.994, damping: 0.35, gain: 0.8 },
        },
        DspPaletteEntry {
            title: "Additive Bell",
            category: "Generator",
            tooltip: "Sintesi additiva a 7 parziali inarmoniche (campane gotiche, gong, campane tubolari).",
            make_kind: || DspNodeKind::AdditiveBell { fundamental_hz: 196.0, inharmonicity: 0.4, decay_s: 2.0, gain: 0.8 },
        },
        DspPaletteEntry {
            title: "Wave Player",
            category: "Generator",
            tooltip: "Riproduce un sample WAV caricato nella libreria audio con pitch e loop.",
            make_kind: || DspNodeKind::WavePlayer { sample_name: "default".into(), pitch_ratio: 1.0, looping: false, gain: 0.85 },
        },
        DspPaletteEntry {
            title: "Pitch Envelope",
            category: "Generator",
            tooltip: "Sinusoide con sweep esponenziale di frequenza (kick, impatti, laser).",
            make_kind: || DspNodeKind::PitchEnvelope { start_hz: 600.0, end_hz: 60.0, decay_s: 0.2, gain: 0.7 },
        },
        // --- Envelope / Mod ---
        DspPaletteEntry {
            title: "ADSR Envelope",
            category: "Envelope / Mod",
            tooltip: "Inviluppo di ampiezza Attack-Decay-Sustain-Release per modellare la dinamica.",
            make_kind: || DspNodeKind::AdsrEnvelope { attack_s: 0.01, decay_s: 0.25, sustain: 0.5, release_s: 0.2 },
        },
        DspPaletteEntry {
            title: "LFO Modulator",
            category: "Envelope / Mod",
            tooltip: "Oscillatore a bassa frequenza (Float) per modulare Cutoff, Freq o Gain.",
            make_kind: || DspNodeKind::Lfo { rate_hz: 3.5, depth: 120.0, center: 600.0 },
        },
        DspPaletteEntry {
            title: "Trigger Repeat",
            category: "Envelope / Mod",
            tooltip: "Genera impulsi Trigger ritmici con jitter casuale (arpeggi, gocce, passi).",
            make_kind: || DspNodeKind::TriggerRepeat { rate_hz: 4.0, jitter: 0.15 },
        },
        DspPaletteEntry {
            title: "Random Float",
            category: "Envelope / Mod",
            tooltip: "Genera un valore Float deterministico nel range [min, max] per variazioni procedurali.",
            make_kind: || DspNodeKind::RandomFloat { min: 180.0, max: 440.0, seed: 42 },
        },
        DspPaletteEntry {
            title: "MIDI To Freq",
            category: "Envelope / Mod",
            tooltip: "Converte una nota MIDI (es. 69 = A4) nella corrispondente frequenza in Hz.",
            make_kind: || DspNodeKind::MidiToFreq { midi_note: 60.0 },
        },
        DspPaletteEntry {
            title: "Map Range",
            category: "Envelope / Mod",
            tooltip: "Rimappa linearmente un segnale Float da [in_min..in_max] a [out_min..out_max].",
            make_kind: || DspNodeKind::MapRange { in_min: 0.0, in_max: 1.0, out_min: 200.0, out_max: 4000.0 },
        },
        // --- Filter ---
        DspPaletteEntry {
            title: "Biquad LowPass",
            category: "Filter",
            tooltip: "Filtro passa-basso Biquad 12dB/oct con risonanza Q e ingresso Cutoff modulabile.",
            make_kind: || DspNodeKind::BiquadLowPass { cutoff_hz: 1800.0, q: 0.85 },
        },
        DspPaletteEntry {
            title: "Biquad HighPass",
            category: "Filter",
            tooltip: "Filtro passa-alto Biquad 12dB/oct per rimuovere basse frequenze indesiderate.",
            make_kind: || DspNodeKind::BiquadHighPass { cutoff_hz: 320.0, q: 0.707 },
        },
        DspPaletteEntry {
            title: "Biquad BandPass",
            category: "Filter",
            tooltip: "Filtro passa-banda Biquad (effetto radio, megafono, risonatori vocali).",
            make_kind: || DspNodeKind::BiquadBandPass { center_hz: 900.0, q: 1.5 },
        },
        DspPaletteEntry {
            title: "4-Pole Ladder LP",
            category: "Filter",
            tooltip: "Filtro analogico Moog-style a 4 poli (24dB/oct) con saturazione Drive e risonanza calda.",
            make_kind: || DspNodeKind::LadderLowPass { cutoff_hz: 1200.0, resonance: 1.4, drive: 1.8 },
        },
        DspPaletteEntry {
            title: "Parametric EQ Band",
            category: "Filter",
            tooltip: "Banda EQ parametrica Peaking (+/-24dB) con frequenza centrale e fattore Q.",
            make_kind: || DspNodeKind::ParametricEqBand { freq_hz: 1000.0, q: 1.2, gain_db: 4.0 },
        },
        DspPaletteEntry {
            title: "State Variable Filter",
            category: "Filter",
            tooltip: "Filtro SVF multi-modo (0=LP, 1=HP, 2=BP, 3=Notch) con sweep Cutoff fluido per campione.",
            make_kind: || DspNodeKind::StateVariableFilter { cutoff_hz: 1500.0, resonance: 0.5, mode: 0 },
        },
        DspPaletteEntry {
            title: "Comb Filter",
            category: "Filter",
            tooltip: "Filtro a pettine con feedback positivo/negativo (risonanze metalliche, flanging fisso).",
            make_kind: || DspNodeKind::CombFilter { delay_ms: 14.0, feedback: 0.65, wet: 0.5 },
        },
        // --- Time / Space FX ---
        DspPaletteEntry {
            title: "Stereo Delay",
            category: "Time / Space FX",
            tooltip: "Delay stereo indipendente L/R con feedback e controllo Wet/Dry.",
            make_kind: || DspNodeKind::StereoDelay { delay_l_ms: 180.0, delay_r_ms: 240.0, feedback: 0.42, wet: 0.35 },
        },
        DspPaletteEntry {
            title: "Ping-Pong Delay",
            category: "Time / Space FX",
            tooltip: "Delay stereo incrociato che rimbalza alternativamente tra canale Sinistro e Destro.",
            make_kind: || DspNodeKind::PingPongDelay { delay_ms: 220.0, feedback: 0.45, wet: 0.35 },
        },
        DspPaletteEntry {
            title: "Schroeder Reverb",
            category: "Time / Space FX",
            tooltip: "Riverbero algoritmico stereo (stanze, cattedrali, caverne) con Room Size e Damping.",
            make_kind: || DspNodeKind::SchroederReverb { room_size: 0.75, damping: 0.35, wet: 0.45 },
        },
        DspPaletteEntry {
            title: "Stereo Chorus",
            category: "Time / Space FX",
            tooltip: "Chorus stereo in quadratura per ispessire pad, archi e synth.",
            make_kind: || DspNodeKind::Chorus { rate_hz: 0.8, depth_ms: 4.0, wet: 0.45 },
        },
        DspPaletteEntry {
            title: "Stereo Flanger",
            category: "Time / Space FX",
            tooltip: "Flanger modulato con feedback (effetto jet, metallo liquido, psy-fx).",
            make_kind: || DspNodeKind::Flanger { rate_hz: 0.35, depth_ms: 4.5, feedback: 0.55, wet: 0.45 },
        },
        DspPaletteEntry {
            title: "Stereo Phaser",
            category: "Time / Space FX",
            tooltip: "Phaser stereo a 4 stadi All-Pass con sweep LFO (chitarre, pad spaziali, sci-fi).",
            make_kind: || DspNodeKind::Phaser { rate_hz: 0.45, depth: 0.8, wet: 0.5 },
        },
        DspPaletteEntry {
            title: "Stereo Widener",
            category: "Time / Space FX",
            tooltip: "Processore Mid/Side per allargare o stringere l'immagine stereo (0=Mono, 1=Norm, 2=Extra Wide).",
            make_kind: || DspNodeKind::StereoWidener { width: 1.4 },
        },
        // --- Dynamics / FX ---
        DspPaletteEntry {
            title: "Soft Clipper",
            category: "Dynamics / FX",
            tooltip: "Saturazione analogica tanh (overdrive morbido, calore da nastro).",
            make_kind: || DspNodeKind::SoftClipper { drive: 3.5, mix: 0.65 },
        },
        DspPaletteEntry {
            title: "WaveFolder",
            category: "Dynamics / FX",
            tooltip: "Distorsione West-Coast che ripiega la forma d'onda generando armoniche complesse.",
            make_kind: || DspNodeKind::WaveFolder { drive: 3.0, symmetry: 0.0, mix: 0.5 },
        },
        DspPaletteEntry {
            title: "BitCrusher",
            category: "Dynamics / FX",
            tooltip: "Riduzione di bit-depth e sample-rate per effetti lo-fi e glitch.",
            make_kind: || DspNodeKind::BitCrusher { bits: 6, downsample: 4 },
        },
        DspPaletteEntry {
            title: "Compressor",
            category: "Dynamics / FX",
            tooltip: "Compressore dinamico stereo con Threshold, Ratio e Makeup Gain.",
            make_kind: || DspNodeKind::Compressor { threshold_db: -12.0, ratio: 4.0, makeup_db: 3.0 },
        },
        DspPaletteEntry {
            title: "Brickwall Limiter",
            category: "Dynamics / FX",
            tooltip: "Limiter di picco ad attacco istantaneo per prevenire il clipping sul Master.",
            make_kind: || DspNodeKind::Limiter { ceiling_db: -0.5, release_ms: 80.0 },
        },
        DspPaletteEntry {
            title: "Noise Gate",
            category: "Dynamics / FX",
            tooltip: "Attenua automaticamente il segnale sotto la soglia Threshold dB.",
            make_kind: || DspNodeKind::NoiseGate { threshold_db: -40.0, attenuation_db: -60.0 },
        },
        DspPaletteEntry {
            title: "Ring Modulator",
            category: "Dynamics / FX",
            tooltip: "Modulazione ad anello per timbri robotici, horror e alieni.",
            make_kind: || DspNodeKind::RingModulator { freq_hz: 45.0, mix: 0.5 },
        },
        // --- Routing / Output ---
        DspPaletteEntry {
            title: "4-Ch Audio Mixer",
            category: "Routing / Output",
            tooltip: "Somma fino a 4 segnali audio stereo con guadagni indipendenti A/B/C/D.",
            make_kind: || DspNodeKind::AudioMixer { gain_a: 0.8, gain_b: 0.8, gain_c: 0.5, gain_d: 0.5 },
        },
        DspPaletteEntry {
            title: "Stereo Panner",
            category: "Routing / Output",
            tooltip: "Posiziona il segnale nel panorama stereo (-1.0 Left .. +1.0 Right) a potenza costante.",
            make_kind: || DspNodeKind::StereoPanner { pan: 0.0 },
        },
        DspPaletteEntry {
            title: "Gain",
            category: "Routing / Output",
            tooltip: "Controllo di volume lineare con pin Gain modulabile via LFO o Parametro.",
            make_kind: || DspNodeKind::Gain { gain: 1.0 },
        },
        DspPaletteEntry {
            title: "Param Input",
            category: "Routing / Output",
            tooltip: "Espone un MetaSoundParam del patch come segnale Float controllabile da Blueprint/UI.",
            make_kind: || DspNodeKind::ParamInput { param_name: "Cutoff".into() },
        },
        DspPaletteEntry {
            title: "Stereo Output",
            category: "Routing / Output",
            tooltip: "Nodo finale di uscita stereo del MetaSound Graph verso il Submix Bus.",
            make_kind: || DspNodeKind::AudioOutput { master_gain: 0.85 },
        },
    ]
}

/// Renders the UE5-style searchable categorized DSP Node Palette in the right dock.
/// Returns `Some((title, kind))` when the user clicks a node to spawn it.
pub fn draw_metasound_palette_panel(
    ui: &mut egui::Ui,
    search: &mut String,
) -> Option<(&'static str, DspNodeKind)> {
    let entries = dsp_palette_entries();
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("🎛 Palette")
                .strong()
                .color(Color32::from_rgb(220, 226, 236)),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.small(
                RichText::new(format!("{} DSP nodes", entries.len()))
                    .color(Color32::from_rgb(135, 145, 160)),
            );
        });
    });

    ui.horizontal(|ui| {
        ui.add_sized(
            [ui.available_width() - 24.0, 20.0],
            egui::TextEdit::singleline(search).hint_text("🔍 Search DSP nodes..."),
        );
        if ui
            .small_button("✕")
            .on_hover_text("Pulisci ricerca")
            .clicked()
        {
            search.clear();
        }
    });
    ui.add_space(3.0);

    let q = search.trim().to_lowercase();
    let mut spawn: Option<(&'static str, DspNodeKind)> = None;

    egui::ScrollArea::vertical()
        .id_salt("ms_ue5_palette_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for cat in CATEGORIES {
                let matching: Vec<&DspPaletteEntry> = entries
                    .iter()
                    .filter(|e| e.category == cat)
                    .filter(|e| {
                        q.is_empty()
                            || e.title.to_lowercase().contains(&q)
                            || e.category.to_lowercase().contains(&q)
                            || e.tooltip.to_lowercase().contains(&q)
                    })
                    .collect();
                if matching.is_empty() {
                    continue;
                }
                let accent = category_accent_color(cat);
                egui::CollapsingHeader::new(
                    RichText::new(format!("{} ({})", cat, matching.len()))
                        .strong()
                        .size(11.5)
                        .color(accent),
                )
                .id_salt(format!("ms_pal_cat_{}", cat))
                .default_open(!q.is_empty() || cat == "Generator" || cat == "Filter")
                .show(ui, |ui| {
                    for entry in matching {
                        let resp = ui
                            .horizontal(|ui| {
                                let (dot_rect, _) = ui.allocate_exact_size(
                                    egui::vec2(7.0, 14.0),
                                    egui::Sense::hover(),
                                );
                                ui.painter().circle_filled(dot_rect.center(), 3.2, accent);
                                ui.selectable_label(false, RichText::new(entry.title).size(11.5))
                            })
                            .inner;
                        if resp.on_hover_text(entry.tooltip).clicked() {
                            spawn = Some((entry.title, (entry.make_kind)()));
                        }
                    }
                });
            }
        });

    spawn
}
