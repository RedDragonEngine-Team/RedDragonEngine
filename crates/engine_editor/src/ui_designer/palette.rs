//! Complete UE5-Style UMG Widget Palette (`ui_designer/palette.rs`).
//! 7 full searchable categories covering all UE5 UMG controls, layouts, containers,
//! gameplay HUD widgets, vector shapes, and 1-click composite UI screen presets.

use super::widgets::palette_item;
use crate::theme;
use egui::Color32;
use engine_ui::{Anchor, ShapeKind, UiColor, UiRect, UiTree, Widget, WidgetId, WidgetKind};

pub(super) enum PaletteAction {
    None,
    SpawnWidget(Widget),
    SpawnInventoryModal,
    SpawnPreset(&'static str),
}

/// Renders the full searchable UE5 UMG Palette and returns any triggered spawn action.
pub(super) fn draw_umg_palette(ui: &mut egui::Ui, search: &str, max_height: f32) -> PaletteAction {
    let q = search.trim().to_lowercase();
    let searching = !q.is_empty();
    let show = |name: &str, kw: &str| {
        q.is_empty() || name.to_lowercase().contains(&q) || kw.to_lowercase().contains(&q)
    };

    let mut action = PaletteAction::None;

    egui::ScrollArea::vertical()
        .id_salt("umg_palette_scroll")
        .max_height(max_height)
        .show(ui, |ui| {
            // 1. COMMON
            egui::CollapsingHeader::new("Common")
                .default_open(true)
                .open(searching.then_some(true))
                .show(ui, |ui| {
                    if show("Button", "btn click")
                        && palette_item(ui, "Btn", theme::UE5_PLAY_GREEN, "Button")
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "Button",
                                WidgetKind::Button {
                                    label: "Action".into(),
                                    on_click_hook: "ui.custom_click".into(),
                                },
                                UiRect {
                                    x: 40.0,
                                    y: 120.0,
                                    width: 150.0,
                                    height: 36.0,
                                },
                            )
                            .with_z(20),
                        );
                    }
                    if show("Text Block", "txt label")
                        && palette_item(ui, "Txt", Color32::LIGHT_GRAY, "Text Block")
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "TextBlock",
                                WidgetKind::Text {
                                    content: "OBJECTIVE: Explore".into(),
                                    font_size: 16.0,
                                    color: UiColor::WHITE,
                                },
                                UiRect {
                                    x: 40.0,
                                    y: 168.0,
                                    width: 220.0,
                                    height: 24.0,
                                },
                            )
                            .with_z(20),
                        );
                    }
                    if show("Rich Text Block", "rich format highlight")
                        && palette_item(
                            ui,
                            "RTx",
                            Color32::from_rgb(242, 212, 132),
                            "Rich Text Block",
                        )
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "RichTextBlock",
                                WidgetKind::RichText {
                                    content: "Press [E] to Interact".into(),
                                    font_size: 15.0,
                                    color: UiColor::WHITE,
                                    highlight_color: UiColor::rgba(0.98, 0.78, 0.22, 1.0),
                                },
                                UiRect {
                                    x: 40.0,
                                    y: 196.0,
                                    width: 240.0,
                                    height: 26.0,
                                },
                            )
                            .with_z(20),
                        );
                    }
                    if show("Image", "img texture icon")
                        && palette_item(ui, "Img", theme::UE5_ASSET_AUDIO, "Image")
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "Image",
                                WidgetKind::Image {
                                    asset_path: "UI/Icon_Default".into(),
                                    tint: UiColor::rgba(0.22, 0.48, 0.88, 0.85),
                                },
                                UiRect {
                                    x: 260.0,
                                    y: 180.0,
                                    width: 64.0,
                                    height: 64.0,
                                },
                            )
                            .with_z(15),
                        );
                    }
                    if show("Progress Bar", "bar hp stamina")
                        && palette_item(ui, "Bar", theme::UE5_ASSET_MAT, "Progress Bar")
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "ProgressBar",
                                WidgetKind::ProgressBar {
                                    value: 75.0,
                                    min: 0.0,
                                    max: 100.0,
                                    fill_color: UiColor::ACCENT,
                                    show_label: true,
                                },
                                UiRect {
                                    x: 40.0,
                                    y: 86.0,
                                    width: 210.0,
                                    height: 22.0,
                                },
                            )
                            .with_z(20),
                        );
                    }
                    if show("Radial Gauge", "circle progress")
                        && palette_item(ui, "Rad", theme::UE5_ASSET_MAT, "Radial Gauge")
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "RadialGauge",
                                WidgetKind::RadialGauge {
                                    value: 80.0,
                                    min: 0.0,
                                    max: 100.0,
                                    fill_color: UiColor::rgba(0.2, 0.85, 0.45, 1.0),
                                    thickness: 9.0,
                                    label: "HP".into(),
                                },
                                UiRect {
                                    x: 260.0,
                                    y: 80.0,
                                    width: 88.0,
                                    height: 88.0,
                                },
                            )
                            .with_binding("player.hp")
                            .with_z(20),
                        );
                    }
                    if show("Check Box", "chk bool")
                        && palette_item(ui, "Chk", theme::UE5_ASSET_MESH, "Check Box")
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "CheckBox",
                                WidgetKind::Checkbox {
                                    checked: true,
                                    label: "Enable Option".into(),
                                    on_toggle_hook: "ui.checkbox_toggled".into(),
                                },
                                UiRect {
                                    x: 40.0,
                                    y: 312.0,
                                    width: 160.0,
                                    height: 24.0,
                                },
                            )
                            .with_z(20),
                        );
                    }
                    if show("Toggle Switch", "switch on off")
                        && palette_item(ui, "Swt", Color32::from_rgb(76, 214, 148), "Toggle Switch")
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "ToggleSwitch",
                                WidgetKind::ToggleSwitch {
                                    on: true,
                                    label: "V-Sync".into(),
                                    on_color: UiColor::rgba(0.18, 0.82, 0.48, 1.0),
                                    on_toggle_hook: "ui.toggle_changed".into(),
                                },
                                UiRect {
                                    x: 40.0,
                                    y: 342.0,
                                    width: 185.0,
                                    height: 26.0,
                                },
                            )
                            .with_z(20),
                        );
                    }
                    if show("Slider", "range volume")
                        && palette_item(ui, "Sld", theme::UE5_ASSET_MESH, "Slider")
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "Slider",
                                WidgetKind::Slider {
                                    value: 0.65,
                                    min: 0.0,
                                    max: 1.0,
                                    on_change_hook: "ui.slider_changed".into(),
                                },
                                UiRect {
                                    x: 40.0,
                                    y: 280.0,
                                    width: 180.0,
                                    height: 24.0,
                                },
                            )
                            .with_z(20),
                        );
                    }
                    if show("Circular Throbber", "spinner loading")
                        && palette_item(
                            ui,
                            "Spn",
                            Color32::from_rgb(122, 198, 248),
                            "Circular Throbber",
                        )
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "LoadingSpinner",
                                WidgetKind::CircularThrobber {
                                    speed: 4.5,
                                    radius: 18.0,
                                    color: UiColor::ACCENT,
                                    label: "Loading...".into(),
                                },
                                UiRect {
                                    x: 580.0,
                                    y: 320.0,
                                    width: 110.0,
                                    height: 64.0,
                                },
                            )
                            .with_z(25),
                        );
                    }
                    if show("Divider Line", "separator")
                        && palette_item(ui, "Div", Color32::GRAY, "Divider Line")
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "Divider",
                                WidgetKind::Divider {
                                    horizontal: true,
                                    thickness: 2.0,
                                },
                                UiRect {
                                    x: 40.0,
                                    y: 374.0,
                                    width: 220.0,
                                    height: 4.0,
                                },
                            )
                            .with_z(15),
                        );
                    }
                    if show("Spacer", "gap empty")
                        && palette_item(ui, "Spc", Color32::DARK_GRAY, "Spacer")
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "Spacer",
                                WidgetKind::Spacer,
                                UiRect {
                                    x: 0.0,
                                    y: 0.0,
                                    width: 24.0,
                                    height: 24.0,
                                },
                            )
                            .with_z(5),
                        );
                    }
                });

            // 2. INPUT
            egui::CollapsingHeader::new("Input")
                .default_open(false)
                .open(searching.then_some(true))
                .show(ui, |ui| {
                    if show("Editable Text Box", "input text field")
                        && palette_item(ui, "Inp", theme::UE5_ASSET_MESH, "Editable Text Box")
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "TextInput",
                                WidgetKind::TextInput {
                                    text: String::new(),
                                    placeholder: "Type here...".into(),
                                    on_submit_hook: "ui.input_submit".into(),
                                },
                                UiRect {
                                    x: 40.0,
                                    y: 200.0,
                                    width: 210.0,
                                    height: 32.0,
                                },
                            )
                            .with_z(20),
                        );
                    }
                    if show("Spin Box", "number numeric float")
                        && palette_item(
                            ui,
                            "Num",
                            Color32::from_rgb(138, 198, 245),
                            "Spin Box (Numeric)",
                        )
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "SpinBox",
                                WidgetKind::SpinBox {
                                    value: 75.0,
                                    min: 0.0,
                                    max: 120.0,
                                    step: 5.0,
                                    on_change_hook: "ui.spinbox_changed".into(),
                                },
                                UiRect {
                                    x: 40.0,
                                    y: 238.0,
                                    width: 145.0,
                                    height: 30.0,
                                },
                            )
                            .with_z(20),
                        );
                    }
                    if show("Combo Box", "dropdown select")
                        && palette_item(ui, "Cmb", theme::UE5_ASSET_MESH, "Combo Box (Dropdown)")
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "ComboBox",
                                WidgetKind::ComboBox {
                                    options: vec![
                                        "Ultra".into(),
                                        "High".into(),
                                        "Medium".into(),
                                        "Low".into(),
                                    ],
                                    selected_index: 0,
                                    on_change_hook: "ui.combo_change".into(),
                                },
                                UiRect {
                                    x: 40.0,
                                    y: 274.0,
                                    width: 190.0,
                                    height: 30.0,
                                },
                            )
                            .with_z(20),
                        );
                    }
                    if show("Input Key Selector", "keybind controls")
                        && palette_item(
                            ui,
                            "Key",
                            Color32::from_rgb(235, 168, 72),
                            "Input Key Selector",
                        )
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "KeybindSelector",
                                WidgetKind::KeybindButton {
                                    action_name: "Interact".into(),
                                    key_label: "E".into(),
                                    on_rebind_hook: "ui.keybind_rebind".into(),
                                },
                                UiRect {
                                    x: 40.0,
                                    y: 310.0,
                                    width: 220.0,
                                    height: 32.0,
                                },
                            )
                            .with_z(20),
                        );
                    }
                });

            // 3. PANEL & LAYOUT CONTAINERS
            egui::CollapsingHeader::new("Panel & Layout")
                .default_open(false)
                .open(searching.then_some(true))
                .show(ui, |ui| {
                    if show("Canvas Panel", "root layout")
                        && palette_item(ui, "Cnv", theme::UE5_ACCENT, "Canvas Panel")
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "CanvasPanel",
                                WidgetKind::Canvas,
                                UiRect {
                                    x: 60.0,
                                    y: 60.0,
                                    width: 420.0,
                                    height: 260.0,
                                },
                            )
                            .with_z(8),
                        );
                    }
                    if show("Horizontal Box", "hbox row")
                        && palette_item(ui, "HBox", theme::UE5_ASSET_PROP, "Horizontal Box")
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "HorizontalBox",
                                WidgetKind::HorizontalBox { spacing: 8.0 },
                                UiRect {
                                    x: 40.0,
                                    y: 280.0,
                                    width: 280.0,
                                    height: 56.0,
                                },
                            )
                            .with_z(10),
                        );
                    }
                    if show("Vertical Box", "vbox column")
                        && palette_item(ui, "VBox", theme::UE5_ASSET_PROP, "Vertical Box")
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "VerticalBox",
                                WidgetKind::VerticalBox { spacing: 6.0 },
                                UiRect {
                                    x: 320.0,
                                    y: 40.0,
                                    width: 200.0,
                                    height: 200.0,
                                },
                            )
                            .with_z(10),
                        );
                    }
                    if show("Grid Panel", "grid table")
                        && palette_item(ui, "Grid", theme::UE5_ASSET_PROP, "Grid Panel")
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "GridPanel",
                                WidgetKind::GridPanel {
                                    columns: 3,
                                    spacing: 6.0,
                                },
                                UiRect {
                                    x: 320.0,
                                    y: 240.0,
                                    width: 220.0,
                                    height: 150.0,
                                },
                            )
                            .with_z(10),
                        );
                    }
                    if show("Scroll Box", "scroll list")
                        && palette_item(ui, "Scr", Color32::from_rgb(102, 186, 224), "Scroll Box")
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "ScrollBox",
                                WidgetKind::ScrollBox {
                                    horizontal: false,
                                    spacing: 6.0,
                                },
                                UiRect {
                                    x: 280.0,
                                    y: 80.0,
                                    width: 240.0,
                                    height: 220.0,
                                },
                            )
                            .with_z(12),
                        );
                    }
                    if show("Overlay", "stack layer")
                        && palette_item(ui, "Ovl", Color32::from_rgb(162, 132, 224), "Overlay")
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "Overlay",
                                WidgetKind::Overlay,
                                UiRect {
                                    x: 220.0,
                                    y: 120.0,
                                    width: 180.0,
                                    height: 120.0,
                                },
                            )
                            .with_z(12),
                        );
                    }
                    if show("Border", "frame box")
                        && palette_item(ui, "Brd", Color32::from_rgb(142, 168, 204), "Border")
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "Border",
                                WidgetKind::Border { padding: 8.0 },
                                UiRect {
                                    x: 200.0,
                                    y: 100.0,
                                    width: 220.0,
                                    height: 140.0,
                                },
                            )
                            .with_z(11),
                        );
                    }
                    if show("Scale Box", "responsive fit")
                        && palette_item(ui, "Scl", Color32::from_rgb(138, 178, 132), "Scale Box")
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "ScaleBox",
                                WidgetKind::ScaleBox {
                                    stretch_mode: "ScaleToFit".into(),
                                },
                                UiRect {
                                    x: 180.0,
                                    y: 90.0,
                                    width: 240.0,
                                    height: 160.0,
                                },
                            )
                            .with_z(10),
                        );
                    }
                    if show("Size Box", "min max size")
                        && palette_item(ui, "Siz", Color32::from_rgb(138, 178, 132), "Size Box")
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "SizeBox",
                                WidgetKind::SizeBox {
                                    min_width: 180.0,
                                    min_height: 80.0,
                                },
                                UiRect {
                                    x: 180.0,
                                    y: 90.0,
                                    width: 200.0,
                                    height: 100.0,
                                },
                            )
                            .with_z(10),
                        );
                    }
                    if show("Wrap Box", "flow wrap")
                        && palette_item(ui, "Wrp", theme::UE5_ASSET_PROP, "Wrap Box")
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "WrapBox",
                                WidgetKind::WrapBox { spacing: 8.0 },
                                UiRect {
                                    x: 200.0,
                                    y: 140.0,
                                    width: 260.0,
                                    height: 140.0,
                                },
                            )
                            .with_z(10),
                        );
                    }
                    if show("Widget Switcher", "tabs pages")
                        && palette_item(
                            ui,
                            "Swi",
                            Color32::from_rgb(218, 146, 78),
                            "Widget Switcher",
                        )
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "WidgetSwitcher",
                                WidgetKind::WidgetSwitcher { active_index: 0 },
                                UiRect {
                                    x: 240.0,
                                    y: 100.0,
                                    width: 320.0,
                                    height: 220.0,
                                },
                            )
                            .with_z(14),
                        );
                    }
                    if show("Background Blur", "glass frosted")
                        && palette_item(
                            ui,
                            "Blr",
                            Color32::from_rgb(142, 206, 238),
                            "Background Blur",
                        )
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "BackgroundBlur",
                                WidgetKind::BackgroundBlur {
                                    blur_strength: 8.0,
                                    tint: UiColor::rgba(0.08, 0.11, 0.18, 0.55),
                                },
                                UiRect {
                                    x: 180.0,
                                    y: 90.0,
                                    width: 340.0,
                                    height: 200.0,
                                },
                            )
                            .with_z(9),
                        );
                    }
                });

            // 4. WINDOWS & LISTS
            egui::CollapsingHeader::new("Windows & Lists")
                .default_open(false)
                .open(searching.then_some(true))
                .show(ui, |ui| {
                    if show("Panel", "card box")
                        && palette_item(ui, "Pnl", Color32::from_rgb(130, 150, 180), "Panel / Card")
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "StatusPanel",
                                WidgetKind::Panel {
                                    title: Some("Status".into()),
                                },
                                UiRect {
                                    x: 260.0,
                                    y: 40.0,
                                    width: 220.0,
                                    height: 130.0,
                                },
                            )
                            .with_z(12),
                        );
                    }
                    if show("Window", "draggable frame")
                        && palette_item(ui, "Win", theme::UE5_ASSET_BP, "Window")
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "CharacterWindow",
                                WidgetKind::Window {
                                    title: "Character Sheet".into(),
                                    draggable: true,
                                    closable: true,
                                },
                                UiRect {
                                    x: 280.0,
                                    y: 70.0,
                                    width: 280.0,
                                    height: 190.0,
                                },
                            )
                            .with_z(25),
                        );
                    }
                    if show("Modal Dialog", "popup confirm")
                        && palette_item(ui, "Mdl", theme::UE5_ASSET_UI, "Modal Dialog")
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "ConfirmModal",
                                WidgetKind::Modal {
                                    title: "Confirm Action".into(),
                                    backdrop_opacity: 0.45,
                                },
                                UiRect {
                                    x: 0.0,
                                    y: 0.0,
                                    width: 320.0,
                                    height: 165.0,
                                },
                            )
                            .with_anchor(Anchor::Center)
                            .with_z(60),
                        );
                    }
                    if show("List View", "items saves quests")
                        && palette_item(ui, "Lst", Color32::from_rgb(112, 188, 224), "List View")
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "ListView",
                                WidgetKind::ListView {
                                    items: vec![
                                        "Save Slot 01 — Mansion".into(),
                                        "Save Slot 02 — Courtyard".into(),
                                        "Save Slot 03 — Crypt".into(),
                                    ],
                                    selected_index: 0,
                                    on_select_hook: "ui.list_selected".into(),
                                },
                                UiRect {
                                    x: 260.0,
                                    y: 120.0,
                                    width: 250.0,
                                    height: 140.0,
                                },
                            )
                            .with_z(20),
                        );
                    }
                    if show("Tab Bar", "navigation menu")
                        && palette_item(ui, "Tab", Color32::from_rgb(218, 162, 72), "Tab Bar")
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "TabBar",
                                WidgetKind::TabBar {
                                    tabs: vec![
                                        "Video".into(),
                                        "Audio".into(),
                                        "Controls".into(),
                                        "Gameplay".into(),
                                    ],
                                    active_tab: 0,
                                    on_tab_hook: "ui.tab_changed".into(),
                                },
                                UiRect {
                                    x: 200.0,
                                    y: 50.0,
                                    width: 380.0,
                                    height: 34.0,
                                },
                            )
                            .with_z(22),
                        );
                    }
                });

            // 5. GAME HUD & GAMEPLAY
            egui::CollapsingHeader::new("Game HUD & Gameplay")
                .default_open(false)
                .open(searching.then_some(true))
                .show(ui, |ui| {
                    if show("Inventory Slot", "item slot")
                        && palette_item(ui, "Slt", theme::UE5_ASSET_MAP, "Inventory Slot")
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "ItemSlot",
                                WidgetKind::Slot {
                                    slot_index: 5,
                                    item_id: Some("Medkit".into()),
                                    count: 2,
                                    icon: None,
                                },
                                UiRect {
                                    x: 280.0,
                                    y: 210.0,
                                    width: 56.0,
                                    height: 56.0,
                                },
                            )
                            .with_z(20),
                        );
                    }
                    if show("Action Hotbar", "skills weapons bar")
                        && palette_item(
                            ui,
                            "Hot",
                            Color32::from_rgb(235, 148, 56),
                            "Action Hotbar (1-6)",
                        )
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "ActionHotbar",
                                WidgetKind::ActionHotbar {
                                    slot_count: 6,
                                    active_slot: 0,
                                },
                                UiRect {
                                    x: 0.0,
                                    y: -22.0,
                                    width: 348.0,
                                    height: 56.0,
                                },
                            )
                            .with_anchor(Anchor::BottomCenter)
                            .with_z(25),
                        );
                    }
                    if show("Minimap", "radar map")
                        && palette_item(
                            ui,
                            "Map",
                            Color32::from_rgb(82, 206, 152),
                            "Minimap / Radar",
                        )
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "Minimap",
                                WidgetKind::Minimap {
                                    zoom: 1.0,
                                    show_player_arrow: true,
                                    show_grid: true,
                                    radar_color: UiColor::rgba(0.18, 0.88, 0.62, 1.0),
                                },
                                UiRect {
                                    x: -24.0,
                                    y: 24.0,
                                    width: 156.0,
                                    height: 156.0,
                                },
                            )
                            .with_anchor(Anchor::TopRight)
                            .with_z(25),
                        );
                    }
                    if show("Crosshair", "reticle aim fps")
                        && palette_item(
                            ui,
                            "Aim",
                            Color32::from_rgb(235, 92, 92),
                            "Crosshair / Reticle",
                        )
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "Crosshair",
                                WidgetKind::Crosshair {
                                    style: "Cross".into(),
                                    size: 14.0,
                                    gap: 5.0,
                                    thickness: 2.0,
                                    color: UiColor::rgba(1.0, 1.0, 1.0, 0.92),
                                },
                                UiRect {
                                    x: 0.0,
                                    y: 0.0,
                                    width: 48.0,
                                    height: 48.0,
                                },
                            )
                            .with_anchor(Anchor::Center)
                            .with_z(30),
                        );
                    }
                    if show("Compass Bar", "north direction hud")
                        && palette_item(ui, "Cmp", Color32::from_rgb(238, 198, 72), "Compass Bar")
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "CompassBar",
                                WidgetKind::CompassBar {
                                    heading_deg: 0.0,
                                    show_markers: true,
                                    accent_color: UiColor::rgba(0.95, 0.78, 0.28, 1.0),
                                },
                                UiRect {
                                    x: 0.0,
                                    y: 18.0,
                                    width: 380.0,
                                    height: 30.0,
                                },
                            )
                            .with_anchor(Anchor::TopCenter)
                            .with_z(25),
                        );
                    }
                    if show("Notification Toast", "quest pickup banner")
                        && palette_item(
                            ui,
                            "Tst",
                            Color32::from_rgb(138, 192, 245),
                            "Notification Toast",
                        )
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "NotificationToast",
                                WidgetKind::NotificationToast {
                                    title: "ITEM ACQUIRED".into(),
                                    subtitle: "Sword Key added to Inventory".into(),
                                    accent_color: UiColor::rgba(0.92, 0.72, 0.25, 1.0),
                                },
                                UiRect {
                                    x: -24.0,
                                    y: -92.0,
                                    width: 270.0,
                                    height: 58.0,
                                },
                            )
                            .with_anchor(Anchor::BottomRight)
                            .with_z(35),
                        );
                    }
                    if show("Inventory Modal", "bag grid")
                        && palette_item(ui, "Inv", theme::UE5_ASSET_UI, "Inventory Modal")
                    {
                        action = PaletteAction::SpawnInventoryModal;
                    }
                });

            // 6. VECTOR SHAPES
            egui::CollapsingHeader::new("Vector Shapes")
                .default_open(false)
                .open(searching.then_some(true))
                .show(ui, |ui| {
                    if show("Circle", "shape")
                        && palette_item(ui, "Shp", theme::UE5_ASSET_VFX, "Circle")
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "CircleShape",
                                WidgetKind::Shape {
                                    kind: ShapeKind::Circle { radius: 28.0 },
                                    fill: UiColor::rgba(0.1, 0.6, 0.95, 0.45),
                                    stroke: UiColor::WHITE,
                                    stroke_width: 2.0,
                                },
                                UiRect {
                                    x: 60.0,
                                    y: 200.0,
                                    width: 60.0,
                                    height: 60.0,
                                },
                            )
                            .with_z(20),
                        );
                    }
                    if show("Rounded Rect", "shape box")
                        && palette_item(ui, "Shp", theme::UE5_ASSET_VFX, "Rounded Rect")
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "RoundedRect",
                                WidgetKind::Shape {
                                    kind: ShapeKind::RoundedRect { radius: 10.0 },
                                    fill: UiColor::rgba(0.95, 0.45, 0.15, 0.5),
                                    stroke: UiColor::WHITE,
                                    stroke_width: 2.0,
                                },
                                UiRect {
                                    x: 130.0,
                                    y: 200.0,
                                    width: 96.0,
                                    height: 52.0,
                                },
                            )
                            .with_z(20),
                        );
                    }
                    if show("Ellipse", "shape oval")
                        && palette_item(ui, "Shp", theme::UE5_ASSET_VFX, "Ellipse")
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "EllipseShape",
                                WidgetKind::Shape {
                                    kind: ShapeKind::Ellipse,
                                    fill: UiColor::rgba(0.55, 0.35, 0.95, 0.45),
                                    stroke: UiColor::WHITE,
                                    stroke_width: 2.0,
                                },
                                UiRect {
                                    x: 180.0,
                                    y: 200.0,
                                    width: 96.0,
                                    height: 54.0,
                                },
                            )
                            .with_z(20),
                        );
                    }
                    if show("Line", "shape stroke")
                        && palette_item(ui, "Shp", theme::UE5_ASSET_VFX, "Line")
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "LineShape",
                                WidgetKind::Shape {
                                    kind: ShapeKind::Line {
                                        end_offset: [120.0, 20.0],
                                        thickness: 3.0,
                                    },
                                    fill: UiColor::TRANSPARENT,
                                    stroke: UiColor::rgba(0.2, 0.95, 0.5, 1.0),
                                    stroke_width: 3.0,
                                },
                                UiRect {
                                    x: 60.0,
                                    y: 270.0,
                                    width: 120.0,
                                    height: 24.0,
                                },
                            )
                            .with_z(20),
                        );
                    }
                    if show("Polygon", "diamond shape")
                        && palette_item(ui, "Shp", theme::UE5_ASSET_VFX, "Polygon / Diamond")
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "DiamondShape",
                                WidgetKind::Shape {
                                    kind: ShapeKind::Polygon {
                                        points: vec![
                                            [30.0, 0.0],
                                            [60.0, 30.0],
                                            [30.0, 60.0],
                                            [0.0, 30.0],
                                        ],
                                    },
                                    fill: UiColor::rgba(0.95, 0.80, 0.15, 0.55),
                                    stroke: UiColor::WHITE,
                                    stroke_width: 2.0,
                                },
                                UiRect {
                                    x: 240.0,
                                    y: 200.0,
                                    width: 60.0,
                                    height: 60.0,
                                },
                            )
                            .with_z(20),
                        );
                    }
                });

            // 7. DRAGONUI ADVANCED GAME & LAYOUT WIDGETS (Mandato 50 WS04/WS05/WS07)
            egui::CollapsingHeader::new("DragonUI Game & Gauges")
                .default_open(true)
                .open(searching.then_some(true))
                .show(ui, |ui| {
                    if show("Trapezoid HP GaugeBar", "gauge hp health trail trapezoid")
                        && palette_item(ui, "Gge", Color32::from_rgb(243, 33, 69), "Trapezoid HP GaugeBar")
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "Hero_HP_Gauge",
                                WidgetKind::GaugeBar {
                                    config: engine_ui::advanced_system::GaugeConfig::default(),
                                },
                                UiRect {
                                    x: 136.0,
                                    y: 28.0,
                                    width: 360.0,
                                    height: 26.0,
                                },
                            )
                            .with_z(25),
                        );
                    }
                    if show("5-Segment Energy Bar", "energy mana stamina segmented")
                        && palette_item(ui, "Seg", Color32::from_rgb(54, 223, 255), "5-Segment Energy Bar")
                    {
                        let mut cfg = engine_ui::advanced_system::GaugeConfig::default();
                        cfg.segments = 5;
                        cfg.skew_x = -8.0;
                        cfg.fill_color = UiColor::rgba(0.0, 0.55, 1.0, 1.0);
                        cfg.fill_gradient = vec![
                            engine_ui::advanced_system::GradientStop::new(
                                0.0,
                                UiColor::rgba(0.0, 0.55, 1.0, 1.0),
                            ),
                            engine_ui::advanced_system::GradientStop::new(
                                1.0,
                                UiColor::rgba(0.21, 0.87, 1.0, 1.0),
                            ),
                        ];
                        cfg.label_mode = engine_ui::advanced_system::GaugeLabelMode::None;
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "Hero_Energy_5Seg",
                                WidgetKind::GaugeBar { config: cfg },
                                UiRect {
                                    x: 132.0,
                                    y: 62.0,
                                    width: 260.0,
                                    height: 16.0,
                                },
                            )
                            .with_z(25),
                        );
                    }
                    if show("Character Portrait", "portrait avatar hero")
                        && palette_item(ui, "Prt", Color32::from_rgb(163, 44, 255), "Character Portrait")
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "Protagonist_Portrait",
                                WidgetKind::CharacterPortrait {
                                    portrait_asset: String::new(),
                                    frame_border_color: UiColor::rgba(0.64, 0.17, 1.0, 1.0),
                                    hair_overflow_px: 10.0,
                                    mood: "normal".into(),
                                    level_badge: Some(1),
                                },
                                UiRect {
                                    x: 18.0,
                                    y: 16.0,
                                    width: 104.0,
                                    height: 104.0,
                                },
                            )
                            .with_z(26),
                        );
                    }
                    if show("Ability Slot", "skill cooldown hotbar")
                        && palette_item(ui, "Abl", Color32::from_rgb(163, 44, 255), "Ability Slot")
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "Ability_Slot",
                                WidgetKind::AbilitySlot {
                                    slot_index: 0,
                                    ability_id: "ability.primary".into(),
                                    display_name: "Strike".into(),
                                    icon_asset: String::new(),
                                    cooldown_remaining: 0.0,
                                    cooldown_total: 6.0,
                                    energy_cost: 20.0,
                                    action_name: "Ability1".into(),
                                    ready: true,
                                },
                                UiRect {
                                    x: 40.0,
                                    y: 300.0,
                                    width: 60.0,
                                    height: 60.0,
                                },
                            )
                            .with_z(25),
                        );
                    }
                    if show("Target Panel", "lock-on boss target frame")
                        && palette_item(ui, "Tgt", Color32::from_rgb(255, 215, 64), "Target Panel")
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "Target_Panel",
                                WidgetKind::TargetPanel {
                                    target_name: "Target".into(),
                                    level: 10,
                                    portrait_asset: String::new(),
                                    hp: 80.0,
                                    max_hp: 100.0,
                                    trail_hp: 95.0,
                                    is_boss: false,
                                    locked_on: true,
                                },
                                UiRect {
                                    x: -330.0,
                                    y: 22.0,
                                    width: 308.0,
                                    height: 74.0,
                                },
                            )
                            .with_anchor(Anchor::TopRight)
                            .with_z(25),
                        );
                    }
                    if show("Enemy Nameplate", "enemy world bar overhead")
                        && palette_item(ui, "Nmp", Color32::from_rgb(243, 33, 69), "Enemy Nameplate")
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "Enemy_Nameplate",
                                WidgetKind::EnemyNameplate {
                                    entity_id: 0,
                                    name: "Hostile".into(),
                                    level: 5,
                                    hp: 75.0,
                                    max_hp: 100.0,
                                    trail_hp: 90.0,
                                    is_elite: false,
                                    is_boss: false,
                                    locked_on: false,
                                    status_tags: Vec::new(),
                                },
                                UiRect {
                                    x: 200.0,
                                    y: 160.0,
                                    width: 156.0,
                                    height: 36.0,
                                },
                            )
                            .with_z(22),
                        );
                    }
                    if show("Ability Banner", "special attack banner slash")
                        && palette_item(ui, "Bnr", Color32::from_rgb(163, 44, 255), "Ability Banner")
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "Special_Ability_Banner",
                                WidgetKind::AbilityBanner {
                                    ability_name: "SPECIAL STRIKE".into(),
                                    input_hint: "LB + RB".into(),
                                    accent_color: UiColor::rgba(0.64, 0.17, 1.0, 1.0),
                                    slide_progress: 1.0,
                                },
                                UiRect {
                                    x: -410.0,
                                    y: 36.0,
                                    width: 386.0,
                                    height: 62.0,
                                },
                            )
                            .with_anchor(Anchor::TopRight)
                            .with_z(35),
                        );
                    }
                    if show("Interaction Prompt", "prompt interact hold ring")
                        && palette_item(ui, "Int", Color32::from_rgb(54, 223, 255), "Interaction Prompt")
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "Interaction_Prompt",
                                WidgetKind::InteractionPrompt {
                                    action_name: "Interact".into(),
                                    key_glyph: String::new(),
                                    label: "Interagisci".into(),
                                    hold_progress: 0.0,
                                    secondary_options: Vec::new(),
                                },
                                UiRect {
                                    x: 0.0,
                                    y: -150.0,
                                    width: 250.0,
                                    height: 42.0,
                                },
                            )
                            .with_anchor(Anchor::BottomCenter)
                            .with_z(30),
                        );
                    }
                    if show("Quest Tracker", "mission objective tracker")
                        && palette_item(ui, "Qst", Color32::from_rgb(255, 215, 64), "Quest Tracker")
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "Active_Quest_Tracker",
                                WidgetKind::QuestTracker {
                                    quest_title: "Missione Attiva".into(),
                                    category: "PRINCIPALE".into(),
                                    objectives: vec![("Completa obiettivo".into(), 0, 1, false)],
                                },
                                UiRect {
                                    x: -330.0,
                                    y: 112.0,
                                    width: 308.0,
                                    height: 108.0,
                                },
                            )
                            .with_anchor(Anchor::TopRight)
                            .with_z(24),
                        );
                    }
                    if show("Dialogue Panel", "npc conversation choices typewriter")
                        && palette_item(ui, "Dlg", Color32::from_rgb(54, 223, 255), "Dialogue Panel")
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "Dialogue_Panel",
                                WidgetKind::DialoguePanel {
                                    speaker_name: "Interlocutore".into(),
                                    speaker_title: String::new(),
                                    protagonist_portrait: String::new(),
                                    speaker_portrait: String::new(),
                                    rich_text: "Seleziona una risposta per proseguire.".into(),
                                    visible_chars: 0,
                                    choices: vec![
                                        ("Accetta".into(), true, None),
                                        ("Chiedi dettagli".into(), true, None),
                                        ("Rifiuta".into(), true, None),
                                    ],
                                    selected_choice: 0,
                                    template_variant: "anime".into(),
                                },
                                UiRect {
                                    x: 0.0,
                                    y: -250.0,
                                    width: 960.0,
                                    height: 224.0,
                                },
                            )
                            .with_anchor(Anchor::BottomCenter)
                            .with_z(60),
                        );
                    }
                    if show("World Map", "map cartography fullscreen")
                        && palette_item(ui, "WMp", Color32::from_rgb(82, 206, 152), "World Map")
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "World_Map_View",
                                WidgetKind::WorldMap {
                                    zoom: 1.0,
                                    pan_xz: [0.0, 0.0],
                                    show_street_names: true,
                                    show_legend: true,
                                },
                                UiRect {
                                    x: 0.0,
                                    y: 0.0,
                                    width: 920.0,
                                    height: 620.0,
                                },
                            )
                            .with_anchor(Anchor::Center)
                            .with_z(70),
                        );
                    }
                    if show("FlexBox Container", "flex row column wrap")
                        && palette_item(ui, "Flx", theme::UE5_ASSET_PROP, "FlexBox Container")
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "FlexBox",
                                WidgetKind::FlexBox {
                                    config: engine_ui::layout::FlexConfig::default(),
                                },
                                UiRect {
                                    x: 40.0,
                                    y: 40.0,
                                    width: 360.0,
                                    height: 120.0,
                                },
                            )
                            .with_z(15),
                        );
                    }
                    if show("Virtualized Grid", "virtual inventory 10000")
                        && palette_item(ui, "VGr", theme::UE5_ASSET_PROP, "Virtualized Grid")
                    {
                        action = PaletteAction::SpawnWidget(
                            Widget::new(
                                "VirtualGrid",
                                WidgetKind::VirtualizedGrid {
                                    total_items: 256,
                                    columns: 6,
                                    cell_width: 58.0,
                                    cell_height: 58.0,
                                    spacing: 6.0,
                                    scroll_offset_y: 0.0,
                                },
                                UiRect {
                                    x: 40.0,
                                    y: 40.0,
                                    width: 400.0,
                                    height: 300.0,
                                },
                            )
                            .with_z(15),
                        );
                    }
                });

            // 8. QUICK COMPOSITE SCREEN PRESETS (1-Click UE5 Templates!)
            egui::CollapsingHeader::new("Quick UI Presets")
                .default_open(false)
                .open(searching.then_some(true))
                .show(ui, |ui| {
                    if show("Main Menu Screen", "preset title")
                        && palette_item(ui, "Pre", theme::UE5_ACCENT, "Main Menu Screen")
                    {
                        action = PaletteAction::SpawnPreset("main_menu");
                    }
                    if show("FPS Combat HUD", "preset shooter")
                        && palette_item(ui, "Pre", Color32::from_rgb(235, 92, 92), "FPS Combat HUD")
                    {
                        action = PaletteAction::SpawnPreset("fps_hud");
                    }
                    if show("Settings Panel", "preset options")
                        && palette_item(
                            ui,
                            "Pre",
                            Color32::from_rgb(82, 206, 152),
                            "Settings Panel",
                        )
                    {
                        action = PaletteAction::SpawnPreset("settings");
                    }
                });
        });

    action
}

/// Spawns a complete composite UI preset directly under `parent` and returns the root container ID.
pub(super) fn spawn_composite_preset(
    tree: &mut UiTree,
    parent: WidgetId,
    preset: &str,
) -> WidgetId {
    match preset {
        "main_menu" => {
            let blur = tree.add_child(
                parent,
                Widget::new(
                    "MenuBackdrop",
                    WidgetKind::BackgroundBlur {
                        blur_strength: 10.0,
                        tint: UiColor::rgba(0.05, 0.07, 0.12, 0.72),
                    },
                    UiRect {
                        x: 0.0,
                        y: 0.0,
                        width: 380.0,
                        height: 340.0,
                    },
                )
                .with_anchor(Anchor::Center)
                .with_z(40),
            );
            tree.add_child(
                blur,
                Widget::new(
                    "GameTitle",
                    WidgetKind::Text {
                        content: "RED DRAGON ENGINE".into(),
                        font_size: 24.0,
                        color: UiColor::WHITE,
                    },
                    UiRect {
                        x: 56.0,
                        y: 28.0,
                        width: 280.0,
                        height: 36.0,
                    },
                )
                .with_z(42),
            );
            tree.add_child(
                blur,
                Widget::new(
                    "Btn_Play",
                    WidgetKind::Button {
                        label: "NEW GAME".into(),
                        on_click_hook: "ui.menu.new_game".into(),
                    },
                    UiRect {
                        x: 70.0,
                        y: 95.0,
                        width: 240.0,
                        height: 42.0,
                    },
                )
                .with_z(42),
            );
            tree.add_child(
                blur,
                Widget::new(
                    "Btn_Continue",
                    WidgetKind::Button {
                        label: "CONTINUE".into(),
                        on_click_hook: "ui.menu.continue".into(),
                    },
                    UiRect {
                        x: 70.0,
                        y: 150.0,
                        width: 240.0,
                        height: 42.0,
                    },
                )
                .with_z(42),
            );
            tree.add_child(
                blur,
                Widget::new(
                    "Btn_Settings",
                    WidgetKind::Button {
                        label: "SETTINGS".into(),
                        on_click_hook: "ui.menu.settings".into(),
                    },
                    UiRect {
                        x: 70.0,
                        y: 205.0,
                        width: 240.0,
                        height: 42.0,
                    },
                )
                .with_z(42),
            );
            tree.add_child(
                blur,
                Widget::new(
                    "Btn_Quit",
                    WidgetKind::Button {
                        label: "QUIT".into(),
                        on_click_hook: "ui.menu.quit".into(),
                    },
                    UiRect {
                        x: 70.0,
                        y: 260.0,
                        width: 240.0,
                        height: 42.0,
                    },
                )
                .with_z(42),
            );
            blur
        }
        "fps_hud" => {
            let aim = tree.add_child(
                parent,
                Widget::new(
                    "FPS_Crosshair",
                    WidgetKind::Crosshair {
                        style: "Cross".into(),
                        size: 14.0,
                        gap: 5.0,
                        thickness: 2.0,
                        color: UiColor::rgba(1.0, 1.0, 1.0, 0.92),
                    },
                    UiRect {
                        x: 0.0,
                        y: 0.0,
                        width: 48.0,
                        height: 48.0,
                    },
                )
                .with_anchor(Anchor::Center)
                .with_z(30),
            );
            tree.add_child(
                parent,
                Widget::new(
                    "FPS_Compass",
                    WidgetKind::CompassBar {
                        heading_deg: 0.0,
                        show_markers: true,
                        accent_color: UiColor::rgba(0.95, 0.78, 0.28, 1.0),
                    },
                    UiRect {
                        x: 0.0,
                        y: 16.0,
                        width: 380.0,
                        height: 30.0,
                    },
                )
                .with_anchor(Anchor::TopCenter)
                .with_z(25),
            );
            tree.add_child(
                parent,
                Widget::new(
                    "FPS_Minimap",
                    WidgetKind::Minimap {
                        zoom: 1.0,
                        show_player_arrow: true,
                        show_grid: true,
                        radar_color: UiColor::rgba(0.18, 0.88, 0.62, 1.0),
                    },
                    UiRect {
                        x: -20.0,
                        y: 20.0,
                        width: 148.0,
                        height: 148.0,
                    },
                )
                .with_anchor(Anchor::TopRight)
                .with_z(25),
            );
            tree.add_child(
                parent,
                Widget::new(
                    "FPS_Hotbar",
                    WidgetKind::ActionHotbar {
                        slot_count: 5,
                        active_slot: 0,
                    },
                    UiRect {
                        x: 0.0,
                        y: -20.0,
                        width: 295.0,
                        height: 54.0,
                    },
                )
                .with_anchor(Anchor::BottomCenter)
                .with_z(25),
            );
            aim
        }
        _ => {
            let win = tree.add_child(
                parent,
                Widget::new(
                    "SettingsWindow",
                    WidgetKind::Window {
                        title: "Game Settings".into(),
                        draggable: true,
                        closable: true,
                    },
                    UiRect {
                        x: 0.0,
                        y: 0.0,
                        width: 420.0,
                        height: 300.0,
                    },
                )
                .with_anchor(Anchor::Center)
                .with_z(45),
            );
            tree.add_child(
                win,
                Widget::new(
                    "SettingsTabs",
                    WidgetKind::TabBar {
                        tabs: vec!["Graphics".into(), "Audio".into(), "Controls".into()],
                        active_tab: 0,
                        on_tab_hook: "ui.settings.tab".into(),
                    },
                    UiRect {
                        x: 16.0,
                        y: 40.0,
                        width: 388.0,
                        height: 30.0,
                    },
                )
                .with_z(46),
            );
            tree.add_child(
                win,
                Widget::new(
                    "QualityCombo",
                    WidgetKind::ComboBox {
                        options: vec!["Ultra".into(), "High".into(), "Medium".into()],
                        selected_index: 0,
                        on_change_hook: "ui.settings.quality".into(),
                    },
                    UiRect {
                        x: 20.0,
                        y: 88.0,
                        width: 200.0,
                        height: 30.0,
                    },
                )
                .with_z(46),
            );
            tree.add_child(
                win,
                Widget::new(
                    "VSyncToggle",
                    WidgetKind::ToggleSwitch {
                        on: true,
                        label: "V-Sync Enabled".into(),
                        on_color: UiColor::rgba(0.18, 0.82, 0.48, 1.0),
                        on_toggle_hook: "ui.settings.vsync".into(),
                    },
                    UiRect {
                        x: 20.0,
                        y: 132.0,
                        width: 220.0,
                        height: 26.0,
                    },
                )
                .with_z(46),
            );
            tree.add_child(
                win,
                Widget::new(
                    "FovSpinBox",
                    WidgetKind::SpinBox {
                        value: 75.0,
                        min: 45.0,
                        max: 110.0,
                        step: 5.0,
                        on_change_hook: "ui.settings.fov".into(),
                    },
                    UiRect {
                        x: 20.0,
                        y: 170.0,
                        width: 150.0,
                        height: 30.0,
                    },
                )
                .with_z(46),
            );
            tree.add_child(
                win,
                Widget::new(
                    "InteractKey",
                    WidgetKind::KeybindButton {
                        action_name: "Interact".into(),
                        key_label: "E".into(),
                        on_rebind_hook: "ui.settings.rebind".into(),
                    },
                    UiRect {
                        x: 20.0,
                        y: 212.0,
                        width: 240.0,
                        height: 30.0,
                    },
                )
                .with_z(46),
            );
            win
        }
    }
}
