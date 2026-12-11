//! UE5-Style Material Expression Catalog, Colors, Tooltips & Right-Side Searchable Palette
//! (`material_editor/palette.rs`).

use egui::{Color32, Rounding};
use engine_core::material::MatNodeKind;

pub(super) fn mat_node_header_color(kind: &MatNodeKind) -> Color32 {
    match kind {
        MatNodeKind::MasterOutput => Color32::from_rgb(52, 118, 62),
        MatNodeKind::ConstantScalar(_)
        | MatNodeKind::Constant2Vector(_)
        | MatNodeKind::Constant3Color(_)
        | MatNodeKind::Constant4Vector(_) => Color32::from_rgb(48, 118, 96),
        MatNodeKind::ScalarParam { .. }
        | MatNodeKind::VectorParam { .. }
        | MatNodeKind::StaticSwitchParam { .. } => Color32::from_rgb(36, 134, 122),
        MatNodeKind::TextureSample { .. } => Color32::from_rgb(46, 92, 158),
        MatNodeKind::TexCoord { .. }
        | MatNodeKind::Panner { .. }
        | MatNodeKind::Rotator { .. }
        | MatNodeKind::WorldPosition
        | MatNodeKind::VertexNormalWS
        | MatNodeKind::CameraVectorWS => Color32::from_rgb(138, 68, 52),
        MatNodeKind::Time { .. }
        | MatNodeKind::Sine
        | MatNodeKind::Cosine
        | MatNodeKind::Noise { .. }
        | MatNodeKind::VoronoiNoise { .. }
        | MatNodeKind::CheckerPattern { .. } => Color32::from_rgb(132, 74, 148),
        MatNodeKind::Fresnel { .. }
        | MatNodeKind::Desaturate { .. }
        | MatNodeKind::HueShift { .. }
        | MatNodeKind::FlattenNormal { .. }
        | MatNodeKind::BlackBody { .. } => Color32::from_rgb(148, 102, 42),
        _ => Color32::from_rgb(72, 112, 74),
    }
}

pub(super) fn build_mat_node_catalog() -> Vec<(&'static str, &'static str, MatNodeKind)> {
    vec![
        // Parameters (Material Instance Overridable!)
        (
            "Parameters",
            "Scalar Parameter [S]",
            MatNodeKind::ScalarParam {
                name: "ScalarParam".into(),
                value: 0.5,
            },
        ),
        (
            "Parameters",
            "Vector Parameter (RGB) [V]",
            MatNodeKind::VectorParam {
                name: "ColorParam".into(),
                value: [0.85, 0.35, 0.2],
            },
        ),
        (
            "Parameters",
            "Static Switch Parameter",
            MatNodeKind::StaticSwitchParam {
                name: "UseFeature".into(),
                value: true,
            },
        ),
        (
            "Parameters",
            "Texture Sample 2D [T]",
            MatNodeKind::TextureSample {
                path: "textures/albedo.png".into(),
                uv_tiling: 1.0,
            },
        ),
        // Constants
        (
            "Constants",
            "Constant (1-Vector) [1]",
            MatNodeKind::ConstantScalar(0.5),
        ),
        (
            "Constants",
            "Constant2Vector (RG) [2]",
            MatNodeKind::Constant2Vector([0.5, 0.5]),
        ),
        (
            "Constants",
            "Constant3Vector (RGB) [3]",
            MatNodeKind::Constant3Color([0.3, 0.65, 0.95]),
        ),
        (
            "Constants",
            "Constant4Vector (RGBA) [4]",
            MatNodeKind::Constant4Vector([1.0, 1.0, 1.0, 1.0]),
        ),
        // Math
        ("Math", "Add (A + B) [A]", MatNodeKind::Add),
        ("Math", "Subtract (A - B)", MatNodeKind::Subtract),
        ("Math", "Multiply (A * B) [M]", MatNodeKind::Multiply),
        ("Math", "Divide (A / B)", MatNodeKind::Divide),
        ("Math", "Linear Interpolate (Lerp) [L]", MatNodeKind::Lerp),
        ("Math", "OneMinus (1 - x) [O]", MatNodeKind::OneMinus),
        ("Math", "Abs (|x|)", MatNodeKind::Abs),
        ("Math", "Frac (Repeat 0..1)", MatNodeKind::Frac),
        ("Math", "Floor", MatNodeKind::Floor),
        ("Math", "Ceil", MatNodeKind::Ceil),
        ("Math", "Min (A, B)", MatNodeKind::Min),
        ("Math", "Max (A, B)", MatNodeKind::Max),
        ("Math", "Saturate (Clamp 0..1)", MatNodeKind::Saturate),
        (
            "Math",
            "Clamp (Min / Max)",
            MatNodeKind::Clamp { min: 0.0, max: 1.0 },
        ),
        (
            "Math",
            "SmoothStep",
            MatNodeKind::SmoothStep { min: 0.0, max: 1.0 },
        ),
        ("Math", "Power (Base ^ Exp)", MatNodeKind::Power),
        ("Math", "Dot Product (A · B)", MatNodeKind::DotProduct),
        ("Math", "Normalize", MatNodeKind::Normalize),
        // Vector & Color
        (
            "Vector & Color",
            "Append Vector (A, B)",
            MatNodeKind::AppendVector,
        ),
        (
            "Vector & Color",
            "Component Mask (R/G/B)",
            MatNodeKind::ComponentMask {
                r: true,
                g: true,
                b: false,
            },
        ),
        (
            "Vector & Color",
            "Fresnel (Rim Glow)",
            MatNodeKind::Fresnel {
                exponent: 3.0,
                base_reflect: 0.04,
            },
        ),
        (
            "Vector & Color",
            "Desaturate",
            MatNodeKind::Desaturate { fraction: 0.5 },
        ),
        (
            "Vector & Color",
            "Hue Shift (Degrees)",
            MatNodeKind::HueShift { degrees: 90.0 },
        ),
        (
            "Vector & Color",
            "Flatten Normal",
            MatNodeKind::FlattenNormal { flatness: 0.5 },
        ),
        (
            "Vector & Color",
            "BlackBody (Kelvin Glow)",
            MatNodeKind::BlackBody {
                temperature_k: 3200.0,
            },
        ),
        // Procedural & Animated
        (
            "Procedural & Time",
            "Time (Animated)",
            MatNodeKind::Time { speed: 1.5 },
        ),
        ("Procedural & Time", "Sine Wave (0..1)", MatNodeKind::Sine),
        (
            "Procedural & Time",
            "Cosine Wave (0..1)",
            MatNodeKind::Cosine,
        ),
        (
            "Procedural & Time",
            "Procedural Noise",
            MatNodeKind::Noise { scale: 6.0 },
        ),
        (
            "Procedural & Time",
            "Voronoi Cellular Noise",
            MatNodeKind::VoronoiNoise { scale: 5.0 },
        ),
        (
            "Procedural & Time",
            "Checker Pattern",
            MatNodeKind::CheckerPattern { scale: 8.0 },
        ),
        // Coordinates & World
        (
            "Coordinates & World",
            "Texture Coordinate (UV) [U]",
            MatNodeKind::TexCoord {
                u_tiling: 1.0,
                v_tiling: 1.0,
            },
        ),
        (
            "Coordinates & World",
            "Panner (Scrolling UV) [P]",
            MatNodeKind::Panner {
                speed_u: 0.25,
                speed_v: 0.0,
            },
        ),
        (
            "Coordinates & World",
            "Rotator (Spinning UV)",
            MatNodeKind::Rotator {
                speed: 1.0,
                center_u: 0.5,
                center_v: 0.5,
            },
        ),
        (
            "Coordinates & World",
            "Absolute World Position",
            MatNodeKind::WorldPosition,
        ),
        (
            "Coordinates & World",
            "Vertex Normal WS",
            MatNodeKind::VertexNormalWS,
        ),
        (
            "Coordinates & World",
            "Camera Vector WS",
            MatNodeKind::CameraVectorWS,
        ),
    ]
}

pub(super) fn mat_node_tooltip(kind: &MatNodeKind) -> &'static str {
    match kind {
        MatNodeKind::ScalarParam { .. } => "Parametro scalare (Float) sovrascrivibile nelle Material Instances (MI_*). Shortcut: S",
        MatNodeKind::VectorParam { .. } => "Parametro colore RGB sovrascrivibile nelle Material Instances (MI_*). Shortcut: V",
        MatNodeKind::StaticSwitchParam { .. } => "Interruttore booleano statico: sceglie il ramo True o False (stile UE5 StaticSwitchParameter).",
        MatNodeKind::TextureSample { .. } => "Campiona una texture 2D con UV personalizzabili (Panner, Rotator, TexCoord). Shortcut: T",
        MatNodeKind::ConstantScalar(_) => "Valore scalare costante (Float). Shortcut: 1",
        MatNodeKind::Constant2Vector(_) => "Vettore 2D costante (RG / UV). Shortcut: 2",
        MatNodeKind::Constant3Color(_) => "Colore / Vettore 3D costante (RGB). Shortcut: 3",
        MatNodeKind::Constant4Vector(_) => "Colore / Vettore 4D costante (RGBA). Shortcut: 4",
        MatNodeKind::Add => "Somma due valori o colori (A + B). Shortcut: A",
        MatNodeKind::Subtract => "Sottrae B da A (A - B).",
        MatNodeKind::Multiply => "Moltiplica due valori, maschere o colori (A * B). Shortcut: M",
        MatNodeKind::Divide => "Divide A per B (protetto da divisione per zero).",
        MatNodeKind::Lerp => "Interpolazione lineare tra A e B controllata da Alpha (0..1). Shortcut: L",
        MatNodeKind::OneMinus => "Inverte un valore o maschera (1 - x). Shortcut: O",
        MatNodeKind::Abs => "Valore assoluto (|x|).",
        MatNodeKind::Frac => "Parte frazionaria (0..1) — ideale per bande e pattern ripetuti.",
        MatNodeKind::Floor => "Arrotonda per difetto all'intero inferiore.",
        MatNodeKind::Ceil => "Arrotonda per eccesso all'intero superiore.",
        MatNodeKind::Min => "Restituisce il minimo componente per componente tra A e B.",
        MatNodeKind::Max => "Restituisce il massimo componente per componente tra A e B.",
        MatNodeKind::Saturate => "Forza il valore nell'intervallo [0.0, 1.0].",
        MatNodeKind::Clamp { .. } => "Limita il valore tra Min e Max.",
        MatNodeKind::SmoothStep { .. } => "Transizione morbida Hermite tra Min e Max (perfetta per maschere).",
        MatNodeKind::Power => "Elevazione a potenza (Base ^ Exp) per aumentare il contrasto.",
        MatNodeKind::DotProduct => "Prodotto scalare tra due vettori 3D (es. Normal · CameraVector).",
        MatNodeKind::Normalize => "Normalizza un vettore a lunghezza unitaria 1.0.",
        MatNodeKind::AppendVector => "Combina due canali/vettori in un vettore più grande (es. RG + B -> RGB).",
        MatNodeKind::ComponentMask { .. } => "Filtra solo i canali R, G o B selezionati (stile UE5 ComponentMask).",
        MatNodeKind::Fresnel { .. } => "Effetto Fresnel ai bordi (rim glow, vetro, scudi energetici).",
        MatNodeKind::Desaturate { .. } => "Riduce la saturazione del colore verso la scala di grigi.",
        MatNodeKind::HueShift { .. } => "Ruota la tonalità (Hue) del colore in gradi (0..360°).",
        MatNodeKind::FlattenNormal { .. } => "Attenua l'intensità di una Normal Map verso (0.5, 0.5, 1.0).",
        MatNodeKind::BlackBody { .. } => "Colore fisico da temperatura in Kelvin (fuoco, lava, lampade, stelle).",
        MatNodeKind::Time { .. } => "Tempo trascorso in secondi per animare shader (Panner, Sine, Rotator).",
        MatNodeKind::Sine => "Onda sinusoidale animata (0..1).",
        MatNodeKind::Cosine => "Onda cosinusoidale animata (0..1).",
        MatNodeKind::Noise { .. } => "Rumore procedurale morbido (nuvole, sporco, usura).",
        MatNodeKind::VoronoiNoise { .. } => "Rumore cellulare Voronoi (crepe, pietra, riflessi acqua).",
        MatNodeKind::CheckerPattern { .. } => "Scacchiera procedurale per test UV e pavimenti.",
        MatNodeKind::TexCoord { .. } => "Coordinate UV con tiling U/V personalizzabile. Shortcut: U",
        MatNodeKind::Panner { .. } => "Scorrimento continuo delle UV nel tempo (acqua, nastri, lava). Shortcut: P",
        MatNodeKind::Rotator { .. } => "Rotazione continua delle UV attorno a un centro (vortici, radar).",
        MatNodeKind::WorldPosition => "Posizione assoluta del pixel nello spazio mondo 3D.",
        MatNodeKind::VertexNormalWS => "Normale del vertice nello spazio mondo 3D.",
        MatNodeKind::CameraVectorWS => "Direzione della telecamera nello spazio mondo 3D.",
        MatNodeKind::MasterOutput => "Nodo Master di uscita PBR + Proprietà Fisiche del Materiale.",
    }
}

/// Renders the right-side UE5 searchable Material Expression `Palette`.
/// Returns `Some((title, kind))` when the user clicks an expression to spawn it.
pub(super) fn draw_material_palette_panel(
    ui: &mut egui::Ui,
    palette_search: &mut String,
) -> Option<(String, MatNodeKind)> {
    let mut spawn_req: Option<(String, MatNodeKind)> = None;

    egui::Frame::none()
        .fill(Color32::from_rgb(32, 35, 42))
        .inner_margin(egui::Margin::symmetric(8.0, 4.0))
        .rounding(Rounding {
            nw: 4.0,
            ne: 4.0,
            sw: 0.0,
            se: 0.0,
        })
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("Palette (45 Expressions)")
                        .small()
                        .strong()
                        .color(Color32::from_rgb(228, 232, 240)),
                );
            });
        });

    egui::Frame::none()
        .fill(Color32::from_rgb(19, 21, 26))
        .stroke(egui::Stroke::new(1.0_f32, Color32::from_rgb(42, 46, 56)))
        .inner_margin(egui::Margin::same(5.0))
        .show(ui, |ui| {
            ui.add(
                egui::TextEdit::singleline(palette_search)
                    .hint_text("🔍 Search Expressions...")
                    .desired_width(ui.available_width()),
            );
            ui.add_space(3.0);

            let q = palette_search.trim().to_lowercase();
            let catalog = build_mat_node_catalog();
            let categories = [
                "Parameters",
                "Constants",
                "Math",
                "Vector & Color",
                "Procedural & Time",
                "Coordinates & World",
            ];

            egui::ScrollArea::vertical()
                .id_salt("ue5_mat_palette_scroll")
                .show(ui, |ui| {
                    for cat in categories {
                        let items: Vec<_> = catalog
                            .iter()
                            .filter(|(c, lbl, _)| {
                                *c == cat
                                    && (q.is_empty()
                                        || lbl.to_lowercase().contains(&q)
                                        || c.to_lowercase().contains(&q))
                            })
                            .collect();
                        if items.is_empty() {
                            continue;
                        }
                        egui::CollapsingHeader::new(
                            egui::RichText::new(cat)
                                .small()
                                .strong()
                                .color(Color32::from_rgb(178, 190, 210)),
                        )
                        .default_open(!q.is_empty() || cat == "Parameters" || cat == "Math")
                        .show(ui, |ui| {
                            for (_, lbl, kind) in items {
                                ui.horizontal(|ui| {
                                    ui.colored_label(mat_node_header_color(kind), "▪");
                                    if ui
                                        .selectable_label(false, egui::RichText::new(*lbl).small())
                                        .on_hover_text(mat_node_tooltip(kind))
                                        .clicked()
                                    {
                                        spawn_req = Some((lbl.to_string(), kind.clone()));
                                    }
                                });
                            }
                        });
                    }
                });
        });

    spawn_req
}
