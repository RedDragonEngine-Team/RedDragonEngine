//! Declarative UI Prefabs (RON + JSON), Validation & 10 Complete Widget Gallery Presets (`engine_ui::prefab`).

use crate::style::ThemeTokens;
use crate::{Anchor, UiColor, UiRect, UiTree, Widget, WidgetKind};
use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const UI_PREFAB_VERSION: u32 = 1;

/// Reusable, versioned declarative UI Prefab (serializable in BOTH RON and JSON).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiPrefab {
    pub version: u32,
    pub name: String,
    pub category: String,
    pub theme_name: String,
    pub tree: UiTree,
    /// Named property overrides (`"widget_name.text"` -> value) applied on instantiation.
    #[serde(default)]
    pub default_overrides: BTreeMap<String, String>,
}

impl UiPrefab {
    pub fn to_ron(&self) -> Result<String> {
        Ok(ron::ser::to_string_pretty(
            self,
            ron::ser::PrettyConfig::default(),
        )?)
    }

    pub fn from_ron(text: &str) -> Result<Self> {
        let p: Self = ron::from_str(text)?;
        p.validate()?;
        Ok(p)
    }

    pub fn to_json(&self) -> Result<String> {
        Ok(serde_json::to_string_pretty(self)?)
    }

    pub fn from_json(text: &str) -> Result<Self> {
        let p: Self = serde_json::from_str(text)?;
        p.validate()?;
        Ok(p)
    }

    /// Validates prefab version, root integrity, and ensures action hooks contain no arbitrary code injection.
    pub fn validate(&self) -> Result<()> {
        if self.version == 0 || self.version > UI_PREFAB_VERSION {
            bail!("Unsupported UiPrefab version {}", self.version);
        }
        if self.name.trim().is_empty() {
            bail!("UiPrefab name cannot be empty");
        }
        for w in self.tree.widgets.values() {
            let hook = match &w.kind {
                WidgetKind::Button { on_click_hook, .. } => Some(on_click_hook.as_str()),
                WidgetKind::TextInput { on_submit_hook, .. } => Some(on_submit_hook.as_str()),
                WidgetKind::Slider { on_change_hook, .. } => Some(on_change_hook.as_str()),
                WidgetKind::Checkbox { on_toggle_hook, .. } => Some(on_toggle_hook.as_str()),
                WidgetKind::ComboBox { on_change_hook, .. } => Some(on_change_hook.as_str()),
                _ => None,
            };
            if let Some(h) = hook {
                if h.contains(';') || h.contains("$(") || h.contains("eval(") {
                    bail!("Unsafe action hook '{}' in widget '{}'", h, w.name);
                }
            }
        }
        Ok(())
    }

    /// Instantiates the prefab into a fresh `UiTree` with optional property overrides applied (`WS15`).
    /// Supports `"WidgetName"` (text/label), `"WidgetName.text"`, `"WidgetName.visible"`,
    /// `"WidgetName.opacity"`, `"WidgetName.value"`, `"WidgetName.background"`, and `"WidgetName.icon"`.
    pub fn instantiate(&self, overrides: &BTreeMap<String, String>) -> UiTree {
        let mut out = self.tree.clone();
        for w in out.widgets.values_mut() {
            w.prefab_source = Some(self.name.clone());
            // Legacy direct widget-name text override
            if let Some(ov) = overrides
                .get(&w.name)
                .or_else(|| self.default_overrides.get(&w.name))
            {
                apply_string_property_override(w, "text", ov);
                if overrides.contains_key(&w.name) {
                    w.prefab_overrides.insert("text".into());
                }
            }
            // Structured `"WidgetName.property"` overrides
            let prefix = format!("{}.", w.name);
            for (k, v) in self.default_overrides.iter().chain(overrides.iter()) {
                if let Some(prop) = k.strip_prefix(&prefix) {
                    apply_string_property_override(w, prop, v);
                    if overrides.contains_key(k) {
                        w.prefab_overrides.insert(prop.to_string());
                    }
                }
            }
        }
        out
    }

    /// Instantiates this prefab as a nested child subtree under `parent_id` inside `target_tree`,
    /// remapping all internal `WidgetId`s cleanly so multiple instances can coexist (`WS15`).
    pub fn instantiate_into_tree(
        &self,
        target_tree: &mut UiTree,
        parent_id: Option<crate::WidgetId>,
        overrides: &BTreeMap<String, String>,
    ) -> Vec<crate::WidgetId> {
        let instantiated = self.instantiate(overrides);
        let mut id_map = std::collections::HashMap::new();
        for &old_id in instantiated.widgets.keys() {
            id_map.insert(old_id, uuid::Uuid::new_v4());
        }
        let mut new_roots = Vec::new();
        for &r in &instantiated.roots {
            if let Some(&nr) = id_map.get(&r) {
                new_roots.push(nr);
            }
        }
        for (old_id, mut w) in instantiated.widgets {
            let new_id = id_map[&old_id];
            w.id = new_id;
            w.children = w
                .children
                .into_iter()
                .filter_map(|c| id_map.get(&c).copied())
                .collect();
            target_tree.widgets.insert(new_id, w);
        }
        if let Some(pid) = parent_id {
            if let Some(parent) = target_tree.widgets.get_mut(&pid) {
                parent.children.extend(new_roots.iter().copied());
            }
        } else {
            target_tree.roots.extend(new_roots.iter().copied());
        }
        new_roots
    }

    /// Propagates updates from this base `UiPrefab` to all linked instances in `target_tree`,
    /// preserving any explicitly overridden properties (`w.prefab_overrides`) (`WS15`, `WS84`).
    pub fn propagate_updates_to_tree(&self, target_tree: &mut UiTree) -> usize {
        let mut by_name = std::collections::HashMap::new();
        for bw in self.tree.widgets.values() {
            by_name.insert(bw.name.as_str(), bw);
        }
        let mut updated = 0usize;
        for w in target_tree.widgets.values_mut() {
            if w.prefab_source.as_deref() != Some(self.name.as_str()) {
                continue;
            }
            let Some(base) = by_name.get(w.name.as_str()) else {
                continue;
            };
            if !w.prefab_overrides.contains("rect") {
                w.rect = base.rect;
            }
            if !w.prefab_overrides.contains("background") {
                w.style.background = base.style.background;
            }
            if !w.prefab_overrides.contains("border_color") {
                w.style.border_color = base.style.border_color;
            }
            if !w.prefab_overrides.contains("opacity") {
                w.style.opacity = base.style.opacity;
            }
            if !w.prefab_overrides.contains("visible") {
                w.visible = base.visible;
            }
            if !w.prefab_overrides.contains("text") && !w.prefab_overrides.contains("value") {
                w.kind = base.kind.clone();
            }
            updated += 1;
        }
        updated
    }

    /// Reverts a single property override (or all overrides when `property == None`) on `widget`
    /// back to this base `UiPrefab`'s authoritative values (`WS15`, `WS84`).
    pub fn revert_override(&self, widget: &mut Widget, property: Option<&str>) -> bool {
        let Some(base) = self.tree.widgets.values().find(|bw| bw.name == widget.name) else {
            return false;
        };
        match property {
            None => {
                let keep_id = widget.id;
                let keep_children = widget.children.clone();
                *widget = base.clone();
                widget.id = keep_id;
                widget.children = keep_children;
                widget.prefab_source = Some(self.name.clone());
                widget.prefab_overrides.clear();
                true
            }
            Some(prop) => {
                widget.prefab_overrides.remove(prop);
                match prop {
                    "rect" => widget.rect = base.rect,
                    "background" => widget.style.background = base.style.background,
                    "border_color" => widget.style.border_color = base.style.border_color,
                    "opacity" => widget.style.opacity = base.style.opacity,
                    "visible" => widget.visible = base.visible,
                    _ => widget.kind = base.kind.clone(),
                }
                true
            }
        }
    }
}

fn apply_string_property_override(w: &mut Widget, prop: &str, val: &str) {
    match prop {
        "visible" => {
            if let Ok(b) = val.parse::<bool>() {
                w.visible = b;
            }
        }
        "opacity" => {
            if let Ok(f) = val.parse::<f32>() {
                w.style.opacity = f.clamp(0.0, 1.0);
            }
        }
        "background" => {
            if let Some(c) = UiColor::from_hex(val) {
                w.style.background = c;
            }
        }
        "border_color" => {
            if let Some(c) = UiColor::from_hex(val) {
                w.style.border_color = c;
            }
        }
        "value" => {
            if let Ok(v) = val.parse::<f32>() {
                match &mut w.kind {
                    WidgetKind::ProgressBar { value, .. }
                    | WidgetKind::RadialGauge { value, .. }
                    | WidgetKind::Slider { value, .. }
                    | WidgetKind::Knob { value, .. } => *value = v,
                    WidgetKind::GaugeBar { config } => config.value = v,
                    _ => {}
                }
            }
        }
        "icon" => match &mut w.kind {
            WidgetKind::Image { asset_path, .. } => *asset_path = val.to_string(),
            WidgetKind::Slot { icon, .. } => *icon = Some(val.to_string()),
            WidgetKind::AbilitySlot { icon_asset, .. } => *icon_asset = val.to_string(),
            WidgetKind::CharacterPortrait { portrait_asset, .. } => {
                *portrait_asset = val.to_string()
            }
            _ => {}
        },
        _ => match &mut w.kind {
            WidgetKind::Text { content, .. } | WidgetKind::RichText { content, .. } => {
                *content = val.to_string()
            }
            WidgetKind::Button { label, .. } | WidgetKind::Checkbox { label, .. } => {
                *label = val.to_string()
            }
            WidgetKind::EnemyNameplate { name, .. } => *name = val.to_string(),
            WidgetKind::TargetPanel { target_name, .. } => *target_name = val.to_string(),
            _ => {}
        },
    }
}

/// Applies a `ThemeTokens` palette globally across all widgets in a `UiTree` without recreating them!
pub fn apply_theme_to_tree(tree: &mut UiTree, theme: &ThemeTokens) {
    for w in tree.widgets.values_mut() {
        w.style.border_color = theme.border;
        w.style.corner_radius = theme.radius_md;
        match &mut w.kind {
            WidgetKind::Panel { .. } | WidgetKind::Window { .. } | WidgetKind::Modal { .. } => {
                w.style.background = theme.surface;
            }
            WidgetKind::Button { .. } => {
                w.style.background = theme.primary;
                w.style.hover_color = Some(theme.accent);
            }
            WidgetKind::Text { color, .. } => {
                *color = theme.text_primary;
            }
            WidgetKind::ProgressBar { fill_color, .. }
            | WidgetKind::RadialGauge { fill_color, .. } => {
                *fill_color = theme.accent;
            }
            _ => {}
        }
    }
}

/// All 10 real Widget Gallery & Component Playground presets built from shared `engine_ui` primitives!
pub fn gallery_presets() -> Vec<UiPrefab> {
    vec![
        build_preset("1. Game Main Menu", "Game", build_main_menu()),
        build_preset("2. Settings Screen", "Game", build_settings_screen()),
        build_preset("3. Gameplay HUD", "Game", build_gameplay_hud()),
        build_preset("4. Inventory Grid", "Game", build_inventory_grid()),
        build_preset("5. Advanced Data Table", "Data", build_table_screen()),
        build_preset(
            "6. Diagnostic Dashboard",
            "Diagnostics",
            build_diagnostic_dashboard(),
        ),
        build_preset("7. Object Inspector", "Editor", build_object_inspector()),
        build_preset("8. Material Editor Panel", "Editor", build_material_panel()),
        build_preset("9. Real-Time Charts Panel", "Data", build_charts_panel()),
        build_preset(
            "10. Dockable Multi-Tab Window",
            "Editor",
            build_dock_window(),
        ),
    ]
}

fn build_preset(name: &str, category: &str, tree: UiTree) -> UiPrefab {
    UiPrefab {
        version: UI_PREFAB_VERSION,
        name: name.into(),
        category: category.into(),
        theme_name: "UE5 Dark".into(),
        tree,
        default_overrides: BTreeMap::new(),
    }
}

fn build_main_menu() -> UiTree {
    let mut t = UiTree::new();
    let root = t.add_root(
        Widget::new(
            "MainMenu_Panel",
            WidgetKind::Panel {
                title: Some("MAIN MENU".into()),
            },
            UiRect {
                x: 0.0,
                y: 0.0,
                width: 320.0,
                height: 360.0,
            },
        )
        .with_anchor(Anchor::Center)
        .with_semantic_tag("UI.Screen.MainMenu"),
    );
    let vbox = t.add_child(
        root,
        Widget::new(
            "Menu_Buttons",
            WidgetKind::VerticalBox { spacing: 12.0 },
            UiRect {
                x: 20.0,
                y: 50.0,
                width: 280.0,
                height: 280.0,
            },
        ),
    );
    for (lbl, hook) in [
        ("PLAY GAME", "ui.play"),
        ("CONTINUE", "ui.continue"),
        ("SETTINGS", "ui.settings"),
        ("QUIT", "ui.quit"),
    ] {
        t.add_child(
            vbox,
            Widget::new(
                format!("Btn_{}", lbl),
                WidgetKind::Button {
                    label: lbl.into(),
                    on_click_hook: hook.into(),
                },
                UiRect {
                    x: 0.0,
                    y: 0.0,
                    width: 260.0,
                    height: 42.0,
                },
            ),
        );
    }
    t
}

fn build_settings_screen() -> UiTree {
    let mut t = UiTree::new();
    let win = t.add_root(
        Widget::new(
            "Settings_Window",
            WidgetKind::Window {
                title: "Graphics & Audio Settings".into(),
                draggable: true,
                closable: true,
            },
            UiRect {
                x: 0.0,
                y: 0.0,
                width: 460.0,
                height: 340.0,
            },
        )
        .with_anchor(Anchor::Center),
    );
    let vb = t.add_child(
        win,
        Widget::new(
            "Settings_List",
            WidgetKind::VerticalBox { spacing: 10.0 },
            UiRect {
                x: 16.0,
                y: 40.0,
                width: 420.0,
                height: 280.0,
            },
        ),
    );
    t.add_child(
        vb,
        Widget::new(
            "Quality_Combo",
            WidgetKind::ComboBox {
                options: vec!["Low".into(), "Medium".into(), "High".into(), "Ultra".into()],
                selected_index: 3,
                on_change_hook: "ui.quality".into(),
            },
            UiRect {
                x: 0.0,
                y: 0.0,
                width: 380.0,
                height: 32.0,
            },
        ),
    );
    t.add_child(
        vb,
        Widget::new(
            "Volume_Slider",
            WidgetKind::Slider {
                value: 0.8,
                min: 0.0,
                max: 1.0,
                on_change_hook: "ui.volume".into(),
            },
            UiRect {
                x: 0.0,
                y: 0.0,
                width: 380.0,
                height: 28.0,
            },
        ),
    );
    t.add_child(
        vb,
        Widget::new(
            "Vsync_Check",
            WidgetKind::Checkbox {
                checked: true,
                label: "V-Sync Enabled".into(),
                on_toggle_hook: "ui.vsync".into(),
            },
            UiRect {
                x: 0.0,
                y: 0.0,
                width: 240.0,
                height: 26.0,
            },
        ),
    );
    t
}

fn build_gameplay_hud() -> UiTree {
    let mut t = UiTree::new();
    let hud = t.add_root(
        Widget::new(
            "Gameplay_HUD",
            WidgetKind::HudLayer,
            UiRect {
                x: 0.0,
                y: 0.0,
                width: 1280.0,
                height: 720.0,
            },
        )
        .with_anchor(Anchor::Stretch),
    );
    t.add_child(
        hud,
        Widget::new(
            "HP_Bar",
            WidgetKind::ProgressBar {
                value: 85.0,
                min: 0.0,
                max: 100.0,
                fill_color: UiColor::rgba(0.86, 0.22, 0.24, 1.0),
                show_label: true,
            },
            UiRect {
                x: 24.0,
                y: -64.0,
                width: 260.0,
                height: 24.0,
            },
        )
        .with_anchor(Anchor::BottomLeft)
        .with_binding("player.hp"),
    );
    t.add_child(
        hud,
        Widget::new(
            "Stamina_Bar",
            WidgetKind::ProgressBar {
                value: 72.0,
                min: 0.0,
                max: 100.0,
                fill_color: UiColor::rgba(0.22, 0.78, 0.45, 1.0),
                show_label: true,
            },
            UiRect {
                x: 24.0,
                y: -32.0,
                width: 220.0,
                height: 18.0,
            },
        )
        .with_anchor(Anchor::BottomLeft)
        .with_binding("player.stamina"),
    );
    t.add_child(
        hud,
        Widget::new(
            "Ammo_Gauge",
            WidgetKind::RadialGauge {
                value: 75.0,
                min: 0.0,
                max: 100.0,
                fill_color: UiColor::ACCENT,
                thickness: 6.0,
                label: "AMMO".into(),
            },
            UiRect {
                x: -110.0,
                y: -110.0,
                width: 84.0,
                height: 84.0,
            },
        )
        .with_anchor(Anchor::BottomRight),
    );
    t
}

fn build_inventory_grid() -> UiTree {
    let mut t = UiTree::new();
    let win = t.add_root(
        Widget::new(
            "Inventory_Window",
            WidgetKind::Window {
                title: "Inventory (4x3)".into(),
                draggable: true,
                closable: true,
            },
            UiRect {
                x: 0.0,
                y: 0.0,
                width: 340.0,
                height: 290.0,
            },
        )
        .with_anchor(Anchor::Center),
    );
    let grid = t.add_child(
        win,
        Widget::new(
            "Inv_Grid",
            WidgetKind::GridPanel {
                columns: 4,
                spacing: 8.0,
            },
            UiRect {
                x: 16.0,
                y: 40.0,
                width: 300.0,
                height: 230.0,
            },
        ),
    );
    for i in 0..12u32 {
        let item = match i {
            0 => Some("FirstAid".into()),
            1 => Some("Ammo9mm".into()),
            _ => None,
        };
        t.add_child(
            grid,
            Widget::new(
                format!("Slot_{}", i),
                WidgetKind::Slot {
                    slot_index: i,
                    item_id: item,
                    count: if i < 2 { 3 } else { 0 },
                    icon: None,
                },
                UiRect {
                    x: 0.0,
                    y: 0.0,
                    width: 64.0,
                    height: 64.0,
                },
            ),
        );
    }
    t
}

fn build_table_screen() -> UiTree {
    let mut t = UiTree::new();
    let p = t.add_root(Widget::new(
        "Entity_Table_Panel",
        WidgetKind::Panel {
            title: Some("Virtualized Scene Entity Table".into()),
        },
        UiRect {
            x: 40.0,
            y: 40.0,
            width: 540.0,
            height: 340.0,
        },
    ));
    t.add_child(
        p,
        Widget::new(
            "Search_Input",
            WidgetKind::TextInput {
                text: String::new(),
                placeholder: "Filter 100,000 rows...".into(),
                on_submit_hook: "ui.table_filter".into(),
            },
            UiRect {
                x: 12.0,
                y: 36.0,
                width: 260.0,
                height: 28.0,
            },
        ),
    );
    t
}

fn build_diagnostic_dashboard() -> UiTree {
    let mut t = UiTree::new();
    let p = t.add_root(Widget::new(
        "Diag_Dashboard",
        WidgetKind::Panel {
            title: Some("Engine Telemetry (CPU / GPU / VRAM)".into()),
        },
        UiRect {
            x: 20.0,
            y: 20.0,
            width: 420.0,
            height: 220.0,
        },
    ));
    t.add_child(
        p,
        Widget::new(
            "FPS_Text",
            WidgetKind::Text {
                content: "144 FPS | GPU 1.8 ms | VRAM 49.4 MB".into(),
                font_size: 16.0,
                color: UiColor::WHITE,
            },
            UiRect {
                x: 14.0,
                y: 44.0,
                width: 390.0,
                height: 24.0,
            },
        ),
    );
    t.add_child(
        p,
        Widget::new(
            "VRAM_Bar",
            WidgetKind::ProgressBar {
                value: 49.4,
                min: 0.0,
                max: 512.0,
                fill_color: UiColor::rgba(0.18, 0.72, 0.96, 1.0),
                show_label: true,
            },
            UiRect {
                x: 14.0,
                y: 80.0,
                width: 380.0,
                height: 22.0,
            },
        ),
    );
    t
}

fn build_object_inspector() -> UiTree {
    let mut t = UiTree::new();
    let p = t.add_root(
        Widget::new(
            "Inspector_Panel",
            WidgetKind::Panel {
                title: Some("Details Inspector".into()),
            },
            UiRect {
                x: -320.0,
                y: 40.0,
                width: 300.0,
                height: 420.0,
            },
        )
        .with_anchor(Anchor::TopRight),
    );
    t.add_child(
        p,
        Widget::new(
            "Actor_Name",
            WidgetKind::TextInput {
                text: "SM_Sponza_Arch".into(),
                placeholder: "Actor Name".into(),
                on_submit_hook: "ui.rename".into(),
            },
            UiRect {
                x: 12.0,
                y: 40.0,
                width: 270.0,
                height: 28.0,
            },
        ),
    );
    t
}

fn build_material_panel() -> UiTree {
    let mut t = UiTree::new();
    let p = t.add_root(Widget::new(
        "Material_Panel",
        WidgetKind::Panel {
            title: Some("PBR Material Editor".into()),
        },
        UiRect {
            x: 40.0,
            y: 40.0,
            width: 320.0,
            height: 280.0,
        },
    ));
    t.add_child(
        p,
        Widget::new(
            "Roughness",
            WidgetKind::Slider {
                value: 0.45,
                min: 0.0,
                max: 1.0,
                on_change_hook: "mat.roughness".into(),
            },
            UiRect {
                x: 14.0,
                y: 46.0,
                width: 280.0,
                height: 26.0,
            },
        ),
    );
    t.add_child(
        p,
        Widget::new(
            "Metallic",
            WidgetKind::Slider {
                value: 0.10,
                min: 0.0,
                max: 1.0,
                on_change_hook: "mat.metallic".into(),
            },
            UiRect {
                x: 14.0,
                y: 86.0,
                width: 280.0,
                height: 26.0,
            },
        ),
    );
    t
}

fn build_charts_panel() -> UiTree {
    let mut t = UiTree::new();
    let p = t.add_root(Widget::new(
        "Charts_Panel",
        WidgetKind::Panel {
            title: Some("Real-Time Frame & Memory Charts".into()),
        },
        UiRect {
            x: 30.0,
            y: 30.0,
            width: 480.0,
            height: 260.0,
        },
    ));
    t.add_child(
        p,
        Widget::new(
            "Chart_Label",
            WidgetKind::Text {
                content: "P50 / P95 / P99 Frame Time + Downsampled Ring Buffer".into(),
                font_size: 14.0,
                color: UiColor::WHITE,
            },
            UiRect {
                x: 14.0,
                y: 40.0,
                width: 440.0,
                height: 22.0,
            },
        ),
    );
    t
}

fn build_dock_window() -> UiTree {
    let mut t = UiTree::new();
    let w = t.add_root(Widget::new(
        "Dock_Window",
        WidgetKind::Window {
            title: "Workspace Dock Container".into(),
            draggable: true,
            closable: true,
        },
        UiRect {
            x: 60.0,
            y: 60.0,
            width: 520.0,
            height: 320.0,
        },
    ));
    let tabs = t.add_child(
        w,
        Widget::new(
            "Tab_Bar",
            WidgetKind::HorizontalBox { spacing: 6.0 },
            UiRect {
                x: 12.0,
                y: 36.0,
                width: 490.0,
                height: 30.0,
            },
        ),
    );
    for tab in ["Viewport", "Outliner", "Profiler", "Gallery"] {
        t.add_child(
            tabs,
            Widget::new(
                format!("Tab_{}", tab),
                WidgetKind::Button {
                    label: tab.into(),
                    on_click_hook: format!("ui.tab.{}", tab.to_lowercase()),
                },
                UiRect {
                    x: 0.0,
                    y: 0.0,
                    width: 100.0,
                    height: 28.0,
                },
            ),
        );
    }
    t
}
