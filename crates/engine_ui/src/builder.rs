//! High-Level Fluent `UiBuilder`, Custom Widget SDK (`CustomWidgetRegistry`) & UI Profiler/Debugger (`engine_ui::builder`).
//!
//! Produces the EXACT same authoritative `UiTree` used by the Editor UI Designer, Widget Blueprint,
//! Runtime, CLI, and MCP — zero parallel widget tree!

use crate::layout::UiLayoutCache;
use crate::paint::UiPaintStats;
use crate::prefab::apply_theme_to_tree;
use crate::style::ThemeTokens;
use crate::{
    Anchor, ShapeKind, UiColor, UiDrawCommand, UiRect, UiTree, Widget, WidgetId, WidgetKind,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

// ============================================================================
// 1. FLUENT HIGH-LEVEL UiBuilder (LEVEL 1 -> LEVEL 3 PROGRESSIVE COMPLEXITY)
// ============================================================================

/// Ergonomic fluent builder targeting the single authoritative `UiTree`.
pub struct UiBuilder {
    tree: UiTree,
    parent_stack: Vec<WidgetId>,
    last_id: Option<WidgetId>,
}

impl Default for UiBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl UiBuilder {
    pub fn new() -> Self {
        Self {
            tree: UiTree::new(),
            parent_stack: Vec::new(),
            last_id: None,
        }
    }

    pub fn from_tree(tree: UiTree) -> Self {
        Self {
            tree,
            parent_stack: Vec::new(),
            last_id: None,
        }
    }

    fn insert_widget(&mut self, widget: Widget) -> WidgetId {
        let id = if let Some(&parent) = self.parent_stack.last() {
            self.tree.add_child(parent, widget)
        } else {
            self.tree.add_root(widget)
        };
        self.last_id = Some(id);
        id
    }

    /// Pushes a container widget onto the builder stack, executes `f`, and pops it.
    pub fn container<F>(
        &mut self,
        name: impl Into<String>,
        kind: WidgetKind,
        rect: UiRect,
        anchor: Anchor,
        f: F,
    ) -> WidgetId
    where
        F: FnOnce(&mut Self),
    {
        let id = self.insert_widget(Widget::new(name, kind, rect).with_anchor(anchor));
        self.parent_stack.push(id);
        f(self);
        self.parent_stack.pop();
        self.last_id = Some(id);
        id
    }

    pub fn hud_layer<F>(&mut self, name: impl Into<String>, f: F) -> WidgetId
    where
        F: FnOnce(&mut Self),
    {
        self.container(
            name,
            WidgetKind::HudLayer,
            UiRect {
                x: 0.0,
                y: 0.0,
                width: 1280.0,
                height: 720.0,
            },
            Anchor::Stretch,
            f,
        )
    }

    pub fn panel<F>(
        &mut self,
        name: impl Into<String>,
        title: Option<&str>,
        rect: UiRect,
        anchor: Anchor,
        f: F,
    ) -> WidgetId
    where
        F: FnOnce(&mut Self),
    {
        self.container(
            name,
            WidgetKind::Panel {
                title: title.map(String::from),
            },
            rect,
            anchor,
            f,
        )
    }

    pub fn vstack<F>(
        &mut self,
        name: impl Into<String>,
        spacing: f32,
        rect: UiRect,
        f: F,
    ) -> WidgetId
    where
        F: FnOnce(&mut Self),
    {
        self.container(
            name,
            WidgetKind::VerticalBox { spacing },
            rect,
            Anchor::TopLeft,
            f,
        )
    }

    pub fn hstack<F>(
        &mut self,
        name: impl Into<String>,
        spacing: f32,
        rect: UiRect,
        f: F,
    ) -> WidgetId
    where
        F: FnOnce(&mut Self),
    {
        self.container(
            name,
            WidgetKind::HorizontalBox { spacing },
            rect,
            Anchor::TopLeft,
            f,
        )
    }

    pub fn grid<F>(
        &mut self,
        name: impl Into<String>,
        columns: usize,
        spacing: f32,
        rect: UiRect,
        f: F,
    ) -> WidgetId
    where
        F: FnOnce(&mut Self),
    {
        self.container(
            name,
            WidgetKind::GridPanel { columns, spacing },
            rect,
            Anchor::TopLeft,
            f,
        )
    }

    pub fn text(
        &mut self,
        name: impl Into<String>,
        content: impl Into<String>,
        font_size: f32,
        color: UiColor,
        rect: UiRect,
    ) -> WidgetId {
        self.insert_widget(Widget::new(
            name,
            WidgetKind::Text {
                content: content.into(),
                font_size,
                color,
            },
            rect,
        ))
    }

    pub fn rich_text(
        &mut self,
        name: impl Into<String>,
        content: impl Into<String>,
        font_size: f32,
        color: UiColor,
        highlight: UiColor,
        rect: UiRect,
    ) -> WidgetId {
        self.insert_widget(Widget::new(
            name,
            WidgetKind::RichText {
                content: content.into(),
                font_size,
                color,
                highlight_color: highlight,
            },
            rect,
        ))
    }

    pub fn button(
        &mut self,
        name: impl Into<String>,
        label: impl Into<String>,
        hook: impl Into<String>,
        rect: UiRect,
    ) -> WidgetId {
        self.insert_widget(Widget::new(
            name,
            WidgetKind::Button {
                label: label.into(),
                on_click_hook: hook.into(),
            },
            rect,
        ))
    }

    pub fn progress_bar(
        &mut self,
        name: impl Into<String>,
        value: f32,
        max: f32,
        fill: UiColor,
        rect: UiRect,
    ) -> WidgetId {
        self.insert_widget(Widget::new(
            name,
            WidgetKind::ProgressBar {
                value,
                min: 0.0,
                max,
                fill_color: fill,
                show_label: true,
            },
            rect,
        ))
    }

    pub fn radial_gauge(
        &mut self,
        name: impl Into<String>,
        label: impl Into<String>,
        value: f32,
        max: f32,
        fill: UiColor,
        rect: UiRect,
    ) -> WidgetId {
        self.insert_widget(Widget::new(
            name,
            WidgetKind::RadialGauge {
                value,
                min: 0.0,
                max,
                fill_color: fill,
                thickness: 8.0,
                label: label.into(),
            },
            rect,
        ))
    }

    pub fn slot(
        &mut self,
        name: impl Into<String>,
        index: u32,
        item: Option<&str>,
        count: u32,
        size: f32,
    ) -> WidgetId {
        self.insert_widget(Widget::new(
            name,
            WidgetKind::Slot {
                slot_index: index,
                item_id: item.map(String::from),
                count,
                icon: None,
            },
            UiRect {
                x: 0.0,
                y: 0.0,
                width: size,
                height: size,
            },
        ))
    }

    pub fn shape(
        &mut self,
        name: impl Into<String>,
        kind: ShapeKind,
        fill: UiColor,
        stroke: UiColor,
        stroke_width: f32,
        rect: UiRect,
    ) -> WidgetId {
        self.insert_widget(Widget::new(
            name,
            WidgetKind::Shape {
                kind,
                fill,
                stroke,
                stroke_width,
            },
            rect,
        ))
    }

    pub fn bind_last(&mut self, key: impl Into<String>) -> &mut Self {
        if let Some(id) = self.last_id {
            if let Some(w) = self.tree.widgets.get_mut(&id) {
                w.binding_key = Some(key.into());
            }
        }
        self
    }

    pub fn tag_last(&mut self, semantic_tag: impl Into<String>) -> &mut Self {
        if let Some(id) = self.last_id {
            if let Some(w) = self.tree.widgets.get_mut(&id) {
                w.semantic_tag = Some(semantic_tag.into());
            }
        }
        self
    }

    pub fn anchor_last(&mut self, anchor: Anchor) -> &mut Self {
        if let Some(id) = self.last_id {
            if let Some(w) = self.tree.widgets.get_mut(&id) {
                w.anchor = anchor;
            }
        }
        self
    }

    pub fn apply_theme(&mut self, theme: &ThemeTokens) -> &mut Self {
        apply_theme_to_tree(&mut self.tree, theme);
        self
    }

    pub fn build(self) -> UiTree {
        self.tree
    }
}

// ============================================================================
// 2. CUSTOM WIDGET SDK (EXTENSIBLE WITHOUT MODIFYING engine_ui SOURCE)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomWidgetDescriptor {
    pub type_id: String,
    pub display_name: String,
    pub category: String,
    pub default_size: [f32; 2],
    pub default_properties: BTreeMap<String, String>,
    pub description: String,
}

/// Registry allowing games and plugins to register custom widget types with declarative properties
/// and instantiate them directly into any `UiTree` without touching `engine_ui`.
#[derive(Debug, Default)]
pub struct CustomWidgetRegistry {
    descriptors: BTreeMap<String, CustomWidgetDescriptor>,
}

impl CustomWidgetRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, desc: CustomWidgetDescriptor) {
        self.descriptors.insert(desc.type_id.clone(), desc);
    }

    pub fn get(&self, type_id: &str) -> Option<&CustomWidgetDescriptor> {
        self.descriptors.get(type_id)
    }

    pub fn list(&self) -> Vec<&CustomWidgetDescriptor> {
        self.descriptors.values().collect()
    }

    /// Instantiates a registered custom widget into `tree` as a tagged composable Panel subtree.
    pub fn instantiate(
        &self,
        type_id: &str,
        name: impl Into<String>,
        pos: [f32; 2],
        tree: &mut UiTree,
    ) -> Option<WidgetId> {
        let d = self.descriptors.get(type_id)?;
        let w = Widget::new(
            name,
            WidgetKind::Panel {
                title: Some(d.display_name.clone()),
            },
            UiRect {
                x: pos[0],
                y: pos[1],
                width: d.default_size[0],
                height: d.default_size[1],
            },
        )
        .with_semantic_tag(format!("UI.Custom.{}", d.type_id));
        Some(tree.add_root(w))
    }
}

// ============================================================================
// 3. UI PROFILER & DEBUGGER SNAPSHOT (EDITOR, CLI & MCP)
// ============================================================================

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UiDebuggerSnapshot {
    pub total_widgets: usize,
    pub visible_widgets: usize,
    pub dirty_widgets: usize,
    pub layout_rebuilds: u64,
    pub partial_patches: u64,
    pub layout_cache_hits: u64,
    pub last_layout_us: u64,
    pub draw_calls: usize,
    pub batch_merges: usize,
    pub vertex_count: usize,
    pub upload_bytes: usize,
    pub paint_us: u64,
    pub overdraw_ratio: f32,
}

impl UiDebuggerSnapshot {
    pub fn capture(
        tree: &UiTree,
        cache: &UiLayoutCache,
        draw_list: &[UiDrawCommand],
        paint_stats: UiPaintStats,
        viewport: UiRect,
    ) -> Self {
        let vp_area = (viewport.width * viewport.height).max(1.0);
        let covered_area: f32 = draw_list
            .iter()
            .filter_map(|c| c.resolved_rect.intersect(viewport))
            .map(|r| r.width * r.height)
            .sum();
        Self {
            total_widgets: tree.widgets.len(),
            visible_widgets: draw_list.len(),
            dirty_widgets: cache.dirty_widget_count(),
            layout_rebuilds: cache.layout_rebuilds,
            partial_patches: cache.partial_patches,
            layout_cache_hits: cache.cache_hits,
            last_layout_us: cache.last_layout_us,
            draw_calls: paint_stats.draw_calls,
            batch_merges: paint_stats.batch_merges,
            vertex_count: paint_stats.vertex_count,
            upload_bytes: paint_stats.upload_bytes,
            paint_us: paint_stats.paint_us,
            overdraw_ratio: covered_area / vp_area,
        }
    }
}
