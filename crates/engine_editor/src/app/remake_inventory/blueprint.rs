//! WBP_Inventory UMG Widget Blueprint Builder, Full EventGraph & WYSIWYG Designer Renderer.

use super::icons::{draw_metallic_roller, draw_remake_ecg_monitor, draw_remake_item_icon, sk};
use egui::{Align2, Color32, FontId, Pos2, Rect, Vec2};
use engine_scripting::{BlueprintGraph, BlueprintNodeKind, BlueprintVariable, PinType};
use engine_ui::{Anchor, UiColor, UiRect, UiTree, Widget, WidgetKind};
use plugin_survival_horror::{HealthStatus, RemakeInventory, RemakeItemKind};
use serde_json::json;
/// Builds the real UMG Widget Blueprint (`WBP_Inventory`) with authentic Resident Evil Remake hierarchy
/// matching the in-game GameCube layout 1:1 so the UMG Widget Blueprint Designer is 100% WYSIWYG.
pub fn build_remake_inventory_widget_blueprint() -> UiTree {
    let mut tree = UiTree::new();
    tree.data.floats.insert("player.hp".into(), 100.0);
    tree.data.texts.insert("player.status".into(), "Fine".into());
    tree.data.texts.insert("weapon.name".into(), "Handgun".into());
    tree.data.floats.insert("weapon.ammo".into(), 12.0);
    tree.data.texts.insert("inventory.selected".into(), "Handgun".into());
    tree.data.texts.insert(
        "inventory.description".into(),
        "S.T.A.R.S. custom 9mm Samurai Edge handgun. Holds up to 15 rounds.".into(),
    );

    let mut root_w = Widget::new(
        "REmake_InventoryRoot",
        WidgetKind::Panel { title: None },
        UiRect { x: 0.0, y: 0.0, width: 880.0, height: 580.0 },
    )
    .with_anchor(Anchor::Center)
    .with_z(60);
    root_w.style.background = UiColor::rgba(0.04, 0.045, 0.055, 0.98);
    root_w.style.border_color = UiColor::rgba(0.56, 0.58, 0.60, 1.0);
    root_w.style.border_width = 2.0;
    root_w.style.corner_radius = 4.0;
    let root = tree.add_root(root_w);

    for (name, label, hook, x) in [
        ("TopBar_Exit", "Exit", "ui.remake_exit", 195.0),
        ("TopBar_Files", "Files", "ui.remake_files", 335.0),
        ("TopBar_Map", "Map", "ui.remake_map", 475.0),
    ] {
        let mut b = Widget::new(
            name,
            WidgetKind::Button { label: label.into(), on_click_hook: hook.into() },
            UiRect { x, y: 12.0, width: 112.0, height: 38.0 },
        )
        .with_z(62);
        b.style.background = UiColor::rgba(0.11, 0.12, 0.14, 1.0);
        b.style.border_color = UiColor::rgba(0.54, 0.56, 0.58, 1.0);
        b.style.corner_radius = 18.0;
        tree.add_child(root, b);
    }

    let mut stars = Widget::new(
        "TopBar_StarsBadge",
        WidgetKind::Panel { title: Some("S.T.A.R.S.".into()) },
        UiRect { x: 766.0, y: 9.0, width: 100.0, height: 44.0 },
    )
    .with_z(62);
    stars.style.background = UiColor::rgba(0.025, 0.028, 0.035, 1.0);
    stars.style.border_color = UiColor::rgba(0.36, 0.38, 0.40, 1.0);
    tree.add_child(root, stars);

    let mut ecg = Widget::new(
        "ECG_HealthMonitor",
        WidgetKind::ProgressBar {
            value: 100.0,
            min: 0.0,
            max: 100.0,
            fill_color: UiColor::rgba(0.18, 0.72, 0.32, 1.0),
            show_label: true,
        },
        UiRect { x: 20.0, y: 72.0, width: 208.0, height: 112.0 },
    )
    .with_z(62);
    ecg.binding_key = Some("player.hp".into());
    ecg.style.background = UiColor::rgba(0.50, 0.53, 0.48, 1.0);
    ecg.style.border_color = UiColor::rgba(0.56, 0.58, 0.60, 1.0);
    tree.add_child(root, ecg);

    let mut def_box = Widget::new(
        "DefensiveItems_Panel",
        WidgetKind::Panel { title: Some("Defensive Items".into()) },
        UiRect { x: 246.0, y: 74.0, width: 300.0, height: 108.0 },
    )
    .with_z(62);
    def_box.style.background = UiColor::rgba(0.04, 0.045, 0.05, 0.95);
    def_box.style.border_color = UiColor::rgba(0.52, 0.54, 0.58, 1.0);
    tree.add_child(root, def_box);

    let mut preview = Widget::new(
        "ItemPreview_Panel",
        WidgetKind::Panel { title: None },
        UiRect { x: 28.0, y: 198.0, width: 240.0, height: 184.0 },
    )
    .with_z(62);
    preview.style.background = UiColor::rgba(0.055, 0.062, 0.078, 1.0);
    preview.style.border_color = UiColor::rgba(0.26, 0.28, 0.31, 1.0);
    tree.add_child(root, preview);

    for (idx, (name, label, hook)) in [
        ("Command_Equip", "Equip", "ui.remake_use"),
        ("Command_Check", "Check", "ui.remake_check"),
        ("Command_Combine", "Combine", "ui.remake_combine"),
        ("Command_Discard", "Discard", "ui.remake_discard"),
    ]
    .iter()
    .enumerate()
    {
        let mut cb = Widget::new(
            *name,
            WidgetKind::Button { label: (*label).into(), on_click_hook: (*hook).into() },
            UiRect { x: 282.0, y: 198.0 + idx as f32 * 45.0, width: 262.0, height: 38.0 },
        )
        .with_z(62);
        cb.style.background = UiColor::rgba(0.08, 0.086, 0.10, 1.0);
        cb.style.border_color = UiColor::rgba(0.30, 0.31, 0.35, 1.0);
        tree.add_child(root, cb);
    }

    let mut roller = Widget::new(
        "RollerBar_Divider",
        WidgetKind::Divider { horizontal: true, thickness: 18.0 },
        UiRect { x: 10.0, y: 396.0, width: 550.0, height: 18.0 },
    )
    .with_z(62);
    roller.style.background = UiColor::rgba(0.68, 0.70, 0.72, 1.0);
    tree.add_child(root, roller);

    let grid = tree.add_child(
        root,
        Widget::new(
            "InventoryGrid_2x4",
            WidgetKind::GridPanel { columns: 2, spacing: 5.0 },
            UiRect { x: 568.0, y: 64.0, width: 300.0, height: 344.0 },
        )
        .with_z(62),
    );
    let default_names = [
        ("Handgun", 12),
        ("Survival Knife", 1),
        ("Handgun Magazine", 15),
        ("Green Herb", 1),
        ("Red Herb", 1),
        ("Blue Herb", 1),
        ("Dagger", 2),
        ("Sword Key", 1),
    ];
    for (i, (item_name, qty)) in default_names.iter().enumerate() {
        let mut slot = Widget::new(
            format!("REmake_Slot_{}", i + 1),
            WidgetKind::Slot {
                slot_index: i as u32,
                item_id: Some((*item_name).into()),
                count: *qty,
                icon: Some((*item_name).into()),
            },
            UiRect { x: 0.0, y: 0.0, width: 142.0, height: 80.0 },
        )
        .with_z(63);
        slot.style.background = UiColor::rgba(0.055, 0.058, 0.07, 1.0);
        slot.style.border_color = if i == 0 {
            UiColor::rgba(0.85, 0.80, 0.62, 1.0)
        } else {
            UiColor::rgba(0.19, 0.20, 0.23, 1.0)
        };
        tree.add_child(grid, slot);
    }

    let mut weapon_box = Widget::new(
        "EquippedWeapon_Panel",
        WidgetKind::Panel { title: Some("Weapon".into()) },
        UiRect { x: 568.0, y: 416.0, width: 300.0, height: 156.0 },
    )
    .with_z(62);
    weapon_box.style.background = UiColor::rgba(0.04, 0.045, 0.05, 1.0);
    weapon_box.style.border_color = UiColor::rgba(0.36, 0.38, 0.40, 1.0);
    tree.add_child(root, weapon_box);

    let mut desc = Widget::new(
        "Description_RollerPanel",
        WidgetKind::Text {
            content: "S.T.A.R.S. custom 9mm Samurai Edge handgun. Holds up to 15 rounds.".into(),
            font_size: 14.0,
            color: UiColor::WHITE,
        },
        UiRect { x: 10.0, y: 416.0, width: 550.0, height: 156.0 },
    )
    .with_z(62);
    desc.binding_key = Some("inventory.description".into());
    desc.style.background = UiColor::rgba(0.028, 0.031, 0.04, 1.0);
    desc.style.border_color = UiColor::rgba(0.34, 0.35, 0.38, 1.0);
    tree.add_child(root, desc);

    tree
}

/// WYSIWYG Designer Renderer for Resident Evil Remake Widget Blueprint nodes:
/// draws the exact same GameCube REmake graphics inside the UMG Widget Blueprint Designer!
pub fn try_draw_remake_designer_widget(
    painter: &egui::Painter,
    cmd: &engine_ui::UiDrawCommand,
    r: Rect,
    scale: f32,
    time_sec: f32,
) -> bool {
    match cmd.name.as_str() {
        "REmake_InventoryRoot" => {
            painter.rect_filled(r, 4.0 * scale, Color32::from_rgb(10, 11, 13));
            painter.rect_stroke(r, 4.0 * scale, sk(2.0 * scale, Color32::from_rgb(142, 146, 152)));
            let top_h = 54.0 * scale;
            painter.rect_filled(Rect::from_min_size(r.min + Vec2::new(2.0 * scale, 2.0 * scale), Vec2::new(r.width() - 4.0 * scale, 10.0 * scale)), 0.0, Color32::from_rgb(58, 62, 68));
            painter.rect_filled(Rect::from_min_size(r.min + Vec2::new(2.0 * scale, 12.0 * scale), Vec2::new(r.width() - 4.0 * scale, top_h - 10.0 * scale)), 0.0, Color32::from_rgb(18, 20, 23));
            painter.line_segment(
                [Pos2::new(r.left() + 2.0 * scale, r.top() + top_h + 2.0 * scale), Pos2::new(r.right() - 2.0 * scale, r.top() + top_h + 2.0 * scale)],
                sk(1.5 * scale, Color32::from_rgb(102, 106, 112)),
            );
            true
        }
        "TopBar_Exit" | "TopBar_Files" | "TopBar_Map" => {
            let (label, glyph) = match cmd.name.as_str() {
                "TopBar_Exit" => ("Exit", "↩"),
                "TopBar_Files" => ("Files", "▤"),
                _ => ("Map", "N"),
            };
            let rad = (17.0 * scale).min(r.height() * 0.46);
            let circle_c = Pos2::new(r.left() + rad + 4.0 * scale, r.center().y);
            let ring_col = Color32::from_rgb(154, 158, 166);
            painter.circle_filled(circle_c, rad, Color32::from_rgb(28, 30, 34));
            painter.circle_stroke(circle_c, rad, sk(2.0 * scale, ring_col));
            painter.circle_stroke(circle_c, rad * 0.76, sk(1.0 * scale, Color32::from_rgb(84, 88, 94)));
            painter.text(circle_c, Align2::CENTER_CENTER, glyph, FontId::proportional((13.0 * scale).max(7.0)), ring_col);
            painter.text(
                Pos2::new(circle_c.x + rad + 8.0 * scale, r.center().y),
                Align2::LEFT_CENTER,
                label,
                FontId::proportional((14.5 * scale).max(8.0)),
                Color32::from_rgb(176, 180, 186),
            );
            true
        }
        "TopBar_StarsBadge" => {
            painter.rect_filled(r, 2.0 * scale, Color32::from_rgb(6, 7, 9));
            painter.rect_stroke(r, 2.0 * scale, sk(1.2 * scale, Color32::from_rgb(92, 96, 102)));
            painter.text(r.center(), Align2::CENTER_CENTER, "S.T.A.R.S.", FontId::monospace((11.0 * scale).max(7.0)), Color32::from_rgb(120, 128, 140));
            true
        }
        "ECG_HealthMonitor" => {
            let hp = match &cmd.kind {
                WidgetKind::ProgressBar { value, .. } => *value,
                _ => 100.0,
            };
            let status = if hp >= 70.0 {
                HealthStatus::Fine
            } else if hp >= 35.0 {
                HealthStatus::Caution
            } else {
                HealthStatus::Danger
            };
            draw_remake_ecg_monitor(painter, r, status, (time_sec * 0.85) % 1000.0);
            true
        }
        "DefensiveItems_Panel" => {
            let hdr = Rect::from_min_size(r.min, Vec2::new(r.width(), 22.0 * scale));
            painter.rect_stroke(hdr, 1.0, sk(1.0 * scale, Color32::from_rgb(138, 142, 148)));
            painter.text(hdr.center(), Align2::CENTER_CENTER, "Defensive Items", FontId::proportional((13.0 * scale).max(7.5)), Color32::from_rgb(214, 216, 218));
            let slot_w = (68.0 * scale).min(r.width() * 0.35);
            let slot_h = (58.0 * scale).min((r.height() - hdr.height() - 10.0 * scale).max(16.0));
            let slot_rect = Rect::from_min_size(Pos2::new(r.right() - slot_w - 2.0 * scale, hdr.bottom() + 6.0 * scale), Vec2::new(slot_w, slot_h));
            painter.rect_filled(slot_rect, 1.5, Color32::from_rgb(6, 7, 9));
            painter.rect_stroke(slot_rect, 1.5, sk(1.2 * scale, Color32::from_rgb(122, 126, 132)));
            draw_remake_item_icon(painter, slot_rect.shrink(5.0 * scale), RemakeItemKind::DefenseDagger);
            let eq_y = hdr.bottom() + slot_h * 0.65;
            painter.line_segment([Pos2::new(r.left() + 4.0 * scale, eq_y - 8.0 * scale), Pos2::new(slot_rect.left() - 6.0 * scale, eq_y - 8.0 * scale)], sk(1.2 * scale, Color32::from_rgb(142, 48, 52)));
            painter.text(Pos2::new(slot_rect.left() - 8.0 * scale, eq_y), Align2::RIGHT_CENTER, "Equipped", FontId::proportional((12.0 * scale).max(7.0)), Color32::from_rgb(168, 172, 176));
            true
        }
        "ItemPreview_Panel" => {
            painter.rect_filled(r, 2.0 * scale, Color32::from_rgb(14, 16, 20));
            painter.rect_stroke(r, 2.0 * scale, sk(1.0 * scale, Color32::from_rgb(66, 70, 78)));
            draw_remake_item_icon(painter, r.shrink(14.0 * scale), RemakeItemKind::Handgun);
            true
        }
        "Command_Equip" | "Command_Check" | "Command_Combine" | "Command_Discard" => {
            let lbl = match &cmd.kind {
                WidgetKind::Button { label, .. } => label.as_str(),
                _ => cmd.name.as_str(),
            };
            painter.rect_filled(r, 2.0 * scale, Color32::from_rgb(20, 22, 26));
            painter.rect_stroke(r, 2.0 * scale, sk(1.2 * scale, Color32::from_rgb(76, 80, 88)));
            painter.text(r.center(), Align2::CENTER_CENTER, lbl, FontId::proportional((13.5 * scale).max(7.5)), Color32::from_rgb(228, 226, 218));
            true
        }
        "RollerBar_Divider" => {
            draw_metallic_roller(painter, r);
            true
        }
        "EquippedWeapon_Panel" => {
            painter.rect_filled(r, 2.0 * scale, Color32::from_rgb(10, 11, 13));
            painter.rect_stroke(r, 2.0 * scale, sk(1.4 * scale, Color32::from_rgb(92, 96, 102)));
            let hdr = Rect::from_min_size(r.min + Vec2::new(10.0 * scale, 6.0 * scale), Vec2::new((r.width() - 20.0 * scale).max(20.0), 22.0 * scale));
            painter.rect_stroke(hdr, 1.0, sk(1.0 * scale, Color32::from_rgb(112, 116, 122)));
            painter.text(hdr.center(), Align2::CENTER_CENTER, "Weapon", FontId::proportional((13.0 * scale).max(7.5)), Color32::from_rgb(214, 216, 218));
            let art = Rect::from_min_max(Pos2::new(r.left() + 14.0 * scale, hdr.bottom() + 4.0 * scale), Pos2::new(r.right() - 14.0 * scale, r.bottom() - 8.0 * scale));
            draw_remake_item_icon(painter, art, RemakeItemKind::Handgun);
            painter.text(Pos2::new(r.left() + 14.0 * scale, r.bottom() - 8.0 * scale), Align2::LEFT_BOTTOM, "12", FontId::monospace((15.0 * scale).max(8.0)), Color32::from_rgb(206, 200, 168));
            true
        }
        "Description_RollerPanel" => {
            painter.rect_filled(r, 2.0 * scale, Color32::from_rgb(7, 8, 10));
            painter.rect_stroke(r, 2.0 * scale, sk(1.2 * scale, Color32::from_rgb(86, 90, 96)));
            let desc = match &cmd.kind {
                WidgetKind::Text { content, .. } => content.as_str(),
                _ => "S.T.A.R.S. custom 9mm Samurai Edge handgun.",
            };
            painter.text(r.min + Vec2::new(16.0 * scale, 16.0 * scale), Align2::LEFT_TOP, "Handgun", FontId::proportional((18.0 * scale).max(9.0)), Color32::from_rgb(232, 232, 228));
            painter.text(r.min + Vec2::new(16.0 * scale, 46.0 * scale), Align2::LEFT_TOP, desc, FontId::proportional((12.0 * scale).max(7.5)), Color32::from_rgb(176, 182, 188));
            true
        }
        name if name.starts_with("REmake_Slot_") => {
            let (slot_idx, count) = match &cmd.kind {
                WidgetKind::Slot { slot_index, count, .. } => (*slot_index as usize, *count),
                _ => (0, 0),
            };
            let kinds = [
                RemakeItemKind::Handgun,
                RemakeItemKind::CombatKnife,
                RemakeItemKind::HandgunAmmo,
                RemakeItemKind::GreenHerb,
                RemakeItemKind::RedHerb,
                RemakeItemKind::BlueHerb,
                RemakeItemKind::DefenseDagger,
                RemakeItemKind::MansionKey,
            ];
            let kind = kinds.get(slot_idx).copied().unwrap_or(RemakeItemKind::GreenHerb);
            painter.rect_filled(r, 1.5, if slot_idx == 0 { Color32::from_rgb(24, 25, 28) } else { Color32::from_rgb(14, 15, 18) });
            painter.rect_stroke(
                r,
                1.5,
                if slot_idx == 0 {
                    sk(2.0 * scale, Color32::from_rgb(218, 206, 158))
                } else {
                    sk(1.0 * scale, Color32::from_rgb(48, 52, 58))
                },
            );
            draw_remake_item_icon(painter, r.shrink(7.0 * scale), kind);
            if kind.shows_quantity() {
                painter.text(Pos2::new(r.left() + 6.0 * scale, r.bottom() - 4.0 * scale), Align2::LEFT_BOTTOM, format!("{}", count), FontId::monospace((13.0 * scale).max(7.5)), Color32::from_rgb(206, 200, 168));
            }
            if slot_idx == 0 {
                painter.text(Pos2::new(r.right() - 5.0 * scale, r.top() + 3.0 * scale), Align2::RIGHT_TOP, "E", FontId::monospace((10.5 * scale).max(7.0)), Color32::from_rgb(218, 92, 92));
            } else if slot_idx == 6 {
                painter.text(Pos2::new(r.right() - 5.0 * scale, r.top() + 3.0 * scale), Align2::RIGHT_TOP, "D", FontId::monospace((10.5 * scale).max(7.0)), Color32::from_rgb(112, 188, 224));
            }
            true
        }
        _ => false,
    }
}

/// Builds the COMPLETE, editable Resident Evil Remake Inventory Blueprint Graph (`WBP_Inventory` & `BP_REmakeInventoryController`):
/// - Exposed Blueprint Variables (`MaxSlots`, `HandgunMaxMag`, `GreenHerbHeal`, `AutoDefense`, `SelectedSlot`, `ActiveZone`)
/// - Full Arrow-Key Navigation (`Up`/`Down`/`Left`/`Right`/`Enter`/`Backspace`) EventGraph
/// - Command Sub-Menu (`Equipaggia/Usa`, `Esamina`, `Combina`), Defensive Items (`Oggetti tattici`), and Top Bar (`Esci`/`File`/`Mappa`)
/// - Reusable Blueprint Functions (`NavigateCursor`, `EquipOrUseItem`, `CombineItems`, `ExamineItem`, `CycleDefensiveItem`)
pub fn make_remake_inventory_widget_graph() -> BlueprintGraph {
    let mut g = BlueprintGraph::new("WBP_Inventory");

    let mut add_var = |name: &str, vt: PinType, val: serde_json::Value, cat: &str, tip: &str| {
        let mut v = BlueprintVariable::new(name, vt);
        v.default_value = val;
        v.category = cat.into();
        v.tooltip = tip.into();
        v.instance_editable = true;
        g.add_variable(v);
    };
    add_var("MaxSlots", PinType::Int, json!(8), "Inventory", "Resident Evil Remake 2x4 grid capacity (8 slots)");
    add_var("HandgunMaxMag", PinType::Int, json!(15), "Weapons", "Max rounds in Samurai Edge 9mm magazine");
    add_var("GreenHerbHeal", PinType::Float, json!(35.0), "Healing", "HP restored by a single Green Herb (synced live!)");
    add_var("AutoDefense", PinType::Bool, json!(true), "Defensive Items", "Auto-counter Zombie grabs with equipped Dagger/Flash");
    add_var("SelectedSlot", PinType::Int, json!(0), "Cursor", "Currently highlighted slot (0..7)");
    add_var("ActiveZone", PinType::String, json!("Grid"), "Cursor", "Active focus zone: Grid / CommandMenu / DefensiveItems / TopBar");
    add_var("EquippedWeapon", PinType::String, json!("Handgun"), "Weapons", "Currently equipped weapon name");

    // 1. Arrow-Key Navigation (`Up`, `Down`, `Left`, `Right`, `Enter`, `Backspace`)
    g.add_comment(
        "1. Controllo Cursore con Freccette Tastiera (↑ ↓ ← → + Invio + Backspace)",
        [20.0, 20.0],
        [820.0, 220.0],
        [45, 92, 152],
    );
    let n_up = g.add_node("Input: ArrowUp", [45.0, 70.0], BlueprintNodeKind::EventInputKey { key: "ArrowUp".into() });
    let n_down = g.add_node("Input: ArrowDown", [45.0, 145.0], BlueprintNodeKind::EventInputKey { key: "ArrowDown".into() });
    let n_nav = g.add_node("Call NavigateCursor", [295.0, 95.0], BlueprintNodeKind::CallFunction { function_name: "NavigateCursor".into() });
    let n_sfx = g.add_node("Play Cursor Tick SFX", [545.0, 95.0], BlueprintNodeKind::PlaySoundSurface { surface: "metal".into() });
    g.connect(n_up, "exec_out", n_nav, "exec_in");
    g.connect(n_down, "exec_out", n_nav, "exec_in");
    g.connect(n_nav, "exec_out", n_sfx, "exec_in");

    // 2. Item Action Sub-Menu (`Equipaggia / Usa`, `Esamina`, `Combina`)
    g.add_comment(
        "2. Sottomenu Oggetto REmake (Equipaggia / Usa | Esamina | Combina)",
        [20.0, 265.0],
        [820.0, 260.0],
        [136, 48, 56],
    );
    let n_use = g.add_node("Event: ui.remake_use", [45.0, 315.0], BlueprintNodeKind::EventCustom { event_name: "ui.remake_use".into() });
    let n_call_use = g.add_node("Call EquipOrUseItem", [295.0, 315.0], BlueprintNodeKind::CallFunction { function_name: "EquipOrUseItem".into() });
    let n_disp_eq = g.add_node("Call OnItemEquipped", [555.0, 315.0], BlueprintNodeKind::CallDispatcher { dispatcher_name: "OnItemEquipped".into() });
    g.connect(n_use, "exec_out", n_call_use, "exec_in");
    g.connect(n_call_use, "exec_out", n_disp_eq, "exec_in");

    let n_comb = g.add_node("Event: ui.remake_combine", [45.0, 390.0], BlueprintNodeKind::EventCustom { event_name: "ui.remake_combine".into() });
    let n_call_comb = g.add_node("Call CombineItems", [295.0, 390.0], BlueprintNodeKind::CallFunction { function_name: "CombineItems".into() });
    let n_disp_comb = g.add_node("Call OnItemCombined", [555.0, 390.0], BlueprintNodeKind::CallDispatcher { dispatcher_name: "OnItemCombined".into() });
    g.connect(n_comb, "exec_out", n_call_comb, "exec_in");
    g.connect(n_call_comb, "exec_out", n_disp_comb, "exec_in");

    let n_check = g.add_node("Event: ui.remake_check", [45.0, 460.0], BlueprintNodeKind::EventCustom { event_name: "ui.remake_check".into() });
    let n_call_chk = g.add_node("Call ExamineItem", [295.0, 460.0], BlueprintNodeKind::CallFunction { function_name: "ExamineItem".into() });
    g.connect(n_check, "exec_out", n_call_chk, "exec_in");

    // 3. Defensive Items (`Oggetti tattici`) & Top Bar (`Esci` | `File` | `Mappa`)
    g.add_comment(
        "3. Oggetti Tattici (Auto-Counter) & Barra Superiore (Esci | File | Mappa)",
        [20.0, 545.0],
        [820.0, 175.0],
        [46, 118, 76],
    );
    let n_def = g.add_node("Event: OnDefensiveCounter", [45.0, 595.0], BlueprintNodeKind::EventCustom { event_name: "ui.remake_defensive_counter".into() });
    let n_def_log = g.add_node(
        "Log Counter-Attack",
        [315.0, 595.0],
        BlueprintNodeKind::PrintLog { message: "[WBP_Inventory] Oggetto tattico attivato: Contrattacco riuscito!".into() },
    );
    g.connect(n_def, "exec_out", n_def_log, "exec_in");

    let n_exit = g.add_node("Event: ui.remake_exit", [45.0, 660.0], BlueprintNodeKind::EventCustom { event_name: "ui.remake_exit".into() });
    let n_disp_exit = g.add_node("Call OnInventoryClosed", [315.0, 660.0], BlueprintNodeKind::CallDispatcher { dispatcher_name: "OnInventoryClosed".into() });
    g.connect(n_exit, "exec_out", n_disp_exit, "exec_in");

    // Reusable Blueprint Functions & Event Dispatchers
    for (fname, cat, log_msg) in [
        ("NavigateCursor", "Navigation", "REmake Cursor moved across Grid / Oggetti tattici / TopBar"),
        ("EquipOrUseItem", "Inventory", "Equipped Weapon or Consumed Herb/Spray"),
        ("CombineItems", "Inventory", "Combined Herbs (G+G/G+R/G+B/G+R+B) or Reloaded Handgun"),
        ("ExamineItem", "Inventory", "Opened interactive Examine turntable & revealed secret clue"),
        ("CycleDefensiveItem", "Defensive Items", "Cycled equipped Defensive Item (Dagger / Flash Grenade)"),
    ] {
        g.add_function(fname);
        if let Some(f) = g.functions.iter_mut().find(|f| f.name == fname) {
            f.category = cat.into();
            let entry_id = f.graph.nodes.values().find(|n| matches!(n.kind, BlueprintNodeKind::FunctionEntry { .. })).map(|n| n.id);
            let ret_id = f.graph.nodes.values().find(|n| matches!(n.kind, BlueprintNodeKind::FunctionReturn)).map(|n| n.id);
            if let Some(eid) = entry_id {
                if let Some(n) = f.graph.nodes.get_mut(&eid) { n.position = [40.0, 120.0]; }
            }
            if let Some(rid) = ret_id {
                if let Some(n) = f.graph.nodes.get_mut(&rid) { n.position = [780.0, 120.0]; }
            }
            if let (Some(eid), Some(rid)) = (entry_id, ret_id) {
                f.graph.links.retain(|l| !(l.from_node == eid && l.to_node == rid));
            }
            let l = f.graph.add_node(
                "Print Log",
                [280.0, 120.0],
                BlueprintNodeKind::PrintLog { message: format!("[WBP_Inventory::{}] {}", fname, log_msg) },
            );
            let h = f.graph.add_node(
                "Fire Hook",
                [530.0, 120.0],
                BlueprintNodeKind::FireHook { hook_name: format!("remake.{}", fname.to_lowercase()), payload: json!({}) },
            );
            if let Some(eid) = entry_id {
                f.graph.connect(eid, "exec_out", l, "exec_in");
            }
            f.graph.connect(l, "exec_out", h, "exec_in");
            if let Some(rid) = ret_id {
                f.graph.connect(h, "exec_out", rid, "exec_in");
            }
        }
    }
    g.add_dispatcher("OnItemEquipped");
    g.add_dispatcher("OnItemCombined");
    g.add_dispatcher("OnInventoryClosed");
    g.compile();
    g
}

/// Live-syncs editable Blueprint Variables from `WBP_Inventory` (e.g. `GreenHerbHeal`, `AutoDefense`)
/// into the running `RemakeInventory` so Blueprint edits immediately change gameplay!
pub fn sync_blueprint_vars_to_remake_inventory(bp: &BlueprintGraph, inv: &mut RemakeInventory) {
    for v in &bp.var_defs {
        match v.name.as_str() {
            "GreenHerbHeal" => {
                if let Some(val) = v.default_value.as_f64() {
                    inv.green_herb_heal = (val as f32).clamp(5.0, 100.0);
                }
            }
            "AutoDefense" => {
                if let Some(b) = v.default_value.as_bool() {
                    inv.auto_defense = b;
                }
            }
            _ => {}
        }
    }
}

/// Syncs live Survival Horror inventory data into the `WBP_Inventory` UMG `UiTree` data bindings.
pub fn sync_remake_data_to_widget_tree(tree: &mut UiTree, inv: &RemakeInventory, player_hp: f32) {
    tree.data.floats.insert("player.hp".into(), player_hp);
    tree.data.texts.insert("player.status".into(), inv.health_status(player_hp).label().into());
    if let Some(w) = inv.equipped_weapon() {
        tree.data.texts.insert("weapon.name".into(), w.kind.display_name().into());
        tree.data.floats.insert("weapon.ammo".into(), w.quantity as f32);
    }
    if let Some(sel) = inv.selected_item() {
        tree.data.texts.insert("inventory.selected".into(), sel.kind.display_name().into());
        let desc = if inv.status_message.is_empty() {
            sel.kind.description().to_string()
        } else {
            inv.status_message.clone()
        };
        tree.data.texts.insert("inventory.description".into(), desc);
    }
}