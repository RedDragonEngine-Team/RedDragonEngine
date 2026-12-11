//! Advanced Deterministic Layout Engine, Flex/Wrap/Grid Solver, Clipping & Dirty-Flag Layout Cache (`engine_ui::layout`).

use crate::style::EdgeInsets;
use crate::{UiDrawCommand, UiRect, UiTree, WidgetId};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Dimension specification for width or height.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum SizeSpec {
    Fixed(f32),
    Percent(f32),
    Fill(f32), // Flex weight (default 1.0)
    FitContent,
}

impl Default for SizeSpec {
    fn default() -> Self {
        Self::Fixed(100.0)
    }
}

/// Full layout sizing & alignment constraints per widget.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LayoutConstraints {
    pub width: SizeSpec,
    pub height: SizeSpec,
    pub min_width: f32,
    pub max_width: f32,
    pub min_height: f32,
    pub max_height: f32,
    pub aspect_ratio: Option<f32>,
    pub margin: EdgeInsets,
    pub pivot: [f32; 2],
}

impl Default for LayoutConstraints {
    fn default() -> Self {
        Self {
            width: SizeSpec::Fixed(120.0),
            height: SizeSpec::Fixed(36.0),
            min_width: 0.0,
            max_width: f32::INFINITY,
            min_height: 0.0,
            max_height: f32::INFINITY,
            aspect_ratio: None,
            margin: EdgeInsets::ZERO,
            pivot: [0.0, 0.0],
        }
    }
}

impl LayoutConstraints {
    pub fn resolve_size(
        self,
        parent_w: f32,
        parent_h: f32,
        fallback_w: f32,
        fallback_h: f32,
    ) -> (f32, f32) {
        let mut w = match self.width {
            SizeSpec::Fixed(v) => v,
            SizeSpec::Percent(p) => (parent_w * (p * 0.01)).max(0.0),
            SizeSpec::Fill(_) => (parent_w - self.margin.horizontal()).max(0.0),
            SizeSpec::FitContent => fallback_w,
        };
        let mut h = match self.height {
            SizeSpec::Fixed(v) => v,
            SizeSpec::Percent(p) => (parent_h * (p * 0.01)).max(0.0),
            SizeSpec::Fill(_) => (parent_h - self.margin.vertical()).max(0.0),
            SizeSpec::FitContent => fallback_h,
        };
        w = w.clamp(self.min_width, self.max_width);
        h = h.clamp(self.min_height, self.max_height);
        if let Some(ar) = self.aspect_ratio {
            if ar > 0.001 {
                h = (w / ar).clamp(self.min_height, self.max_height);
            }
        }
        (w, h)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FlexDirection {
    Row,
    Column,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum JustifyContent {
    Start,
    Center,
    End,
    SpaceBetween,
    SpaceAround,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AlignItems {
    Start,
    Center,
    End,
    Stretch,
}

/// Deterministic Flexbox / Wrap layout parameters.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FlexConfig {
    pub direction: FlexDirection,
    pub justify: JustifyContent,
    pub align: AlignItems,
    pub wrap: bool,
    pub gap: f32,
    pub cross_gap: f32,
}

impl Default for FlexConfig {
    fn default() -> Self {
        Self {
            direction: FlexDirection::Row,
            justify: JustifyContent::Start,
            align: AlignItems::Start,
            wrap: false,
            gap: 8.0,
            cross_gap: 8.0,
        }
    }
}

/// Solves deterministic child rects inside `container` using `FlexConfig` (supports Row, Column,
/// Wrap, SpaceBetween, SpaceAround, Center, Stretch, and weighted Fill).
pub fn solve_flex_layout(
    container: UiRect,
    cfg: FlexConfig,
    children: &[(WidgetId, f32, f32, f32)], // (id, desired_w, desired_h, flex_weight)
) -> Vec<(WidgetId, UiRect)> {
    if children.is_empty() {
        return Vec::new();
    }
    let is_row = cfg.direction == FlexDirection::Row;
    let main_avail = if is_row {
        container.width
    } else {
        container.height
    };
    let cross_avail = if is_row {
        container.height
    } else {
        container.width
    };

    // Partition into lines (single line when wrap == false)
    let mut lines: Vec<Vec<(WidgetId, f32, f32, f32)>> = Vec::new();
    if cfg.wrap {
        let mut cur_line = Vec::new();
        let mut cur_main = 0.0f32;
        for &ch in children {
            let item_main = if is_row { ch.1 } else { ch.2 };
            let add = if cur_line.is_empty() {
                item_main
            } else {
                cfg.gap + item_main
            };
            if !cur_line.is_empty() && cur_main + add > main_avail {
                lines.push(cur_line);
                cur_line = vec![ch];
                cur_main = item_main;
            } else {
                cur_line.push(ch);
                cur_main += add;
            }
        }
        if !cur_line.is_empty() {
            lines.push(cur_line);
        }
    } else {
        lines.push(children.to_vec());
    }

    let mut out = Vec::with_capacity(children.len());
    let mut cross_cursor = if is_row { container.y } else { container.x };

    for line in &lines {
        let count = line.len();
        let total_gaps = cfg.gap * (count.saturating_sub(1) as f32);
        let mut fixed_main = 0.0f32;
        let mut total_weight = 0.0f32;
        let mut line_cross = 0.0f32;
        for &(_, w, h, weight) in line {
            let m = if is_row { w } else { h };
            let c = if is_row { h } else { w };
            if weight > 0.0 {
                total_weight += weight;
            } else {
                fixed_main += m;
            }
            line_cross = line_cross.max(c);
        }
        if !cfg.wrap {
            line_cross = cross_avail;
        }

        let free_main = (main_avail - fixed_main - total_gaps).max(0.0);
        let (mut main_cursor, step_gap) = if total_weight > 0.0 {
            (if is_row { container.x } else { container.y }, cfg.gap)
        } else {
            let start = if is_row { container.x } else { container.y };
            match cfg.justify {
                JustifyContent::Start => (start, cfg.gap),
                JustifyContent::Center => (start + free_main * 0.5, cfg.gap),
                JustifyContent::End => (start + free_main, cfg.gap),
                JustifyContent::SpaceBetween => {
                    let g = if count > 1 {
                        (main_avail - fixed_main).max(0.0) / (count - 1) as f32
                    } else {
                        0.0
                    };
                    (start, g)
                }
                JustifyContent::SpaceAround => {
                    let pad = (main_avail - fixed_main).max(0.0) / (count as f32 * 2.0);
                    (start + pad, pad * 2.0)
                }
            }
        };

        for &(id, w, h, weight) in line {
            let item_main = if weight > 0.0 {
                free_main * (weight / total_weight)
            } else if is_row {
                w
            } else {
                h
            };
            let raw_cross = if is_row { h } else { w };
            let (item_cross, cross_off) = match cfg.align {
                AlignItems::Start => (raw_cross, 0.0),
                AlignItems::Center => (raw_cross, (line_cross - raw_cross) * 0.5),
                AlignItems::End => (raw_cross, line_cross - raw_cross),
                AlignItems::Stretch => (line_cross, 0.0),
            };
            let rect = if is_row {
                UiRect {
                    x: main_cursor,
                    y: cross_cursor + cross_off,
                    width: item_main,
                    height: item_cross,
                }
            } else {
                UiRect {
                    x: cross_cursor + cross_off,
                    y: main_cursor,
                    width: item_cross,
                    height: item_main,
                }
            };
            out.push((id, rect));
            main_cursor += item_main + step_gap;
        }
        cross_cursor += line_cross + cfg.cross_gap;
    }

    out
}

/// Granular dirty flags distinguishing layout, style, paint, data, text, geometry, transform,
/// visibility, interaction, and resource invalidation.
///
/// Local paint and data changes can patch cached draw commands without rebuilding layout.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct UiDirtyFlags(u16);

impl UiDirtyFlags {
    pub const CLEAN: Self = Self(0);
    pub const LAYOUT: Self = Self(1 << 0);
    pub const STYLE: Self = Self(1 << 1);
    pub const PAINT: Self = Self(1 << 2);
    pub const DATA: Self = Self(1 << 3);
    pub const TEXT: Self = Self(1 << 4);
    pub const GEOMETRY: Self = Self(1 << 5);
    pub const TRANSFORM: Self = Self(1 << 6);
    pub const VISIBILITY: Self = Self(1 << 7);
    pub const INTERACTION: Self = Self(1 << 8);
    pub const RESOURCE: Self = Self(1 << 9);
    pub const ALL: Self = Self(0x03FF);

    /// Flags that require re-running the layout pass.
    pub const LAYOUT_MASK: Self = Self(
        Self::LAYOUT.0 | Self::GEOMETRY.0 | Self::TRANSFORM.0 | Self::VISIBILITY.0 | Self::TEXT.0,
    );

    pub const fn is_clean(self) -> bool {
        self.0 == 0
    }
    pub const fn has(self, f: Self) -> bool {
        (self.0 & f.0) != 0
    }
    pub const fn needs_layout(self) -> bool {
        (self.0 & Self::LAYOUT_MASK.0) != 0
    }
    pub const fn is_compositing_only(self) -> bool {
        !self.is_clean() && !self.needs_layout()
    }
    pub fn mark(&mut self, f: Self) {
        self.0 |= f.0;
    }
    pub fn clear(&mut self) {
        self.0 = 0;
    }
}

/// Retained incremental draw-list cache avoiding full tree rebuilds when static UI hasn't changed,
/// and supporting O(dirty_widgets) patches for changes that leave layout intact.
#[derive(Debug, Default)]
pub struct UiLayoutCache {
    last_viewport: Option<[f32; 2]>,
    dirty: UiDirtyFlags,
    global_dirty: bool,
    dirty_widgets: HashMap<WidgetId, UiDirtyFlags>,
    cached_commands: Vec<UiDrawCommand>,
    command_index: HashMap<WidgetId, usize>,
    cached_rects: HashMap<WidgetId, UiRect>,
    pub cache_hits: u64,
    pub cache_misses: u64,
    pub layout_rebuilds: u64,
    pub partial_patches: u64,
    pub last_layout_us: u64,
}

impl UiLayoutCache {
    pub fn invalidate(&mut self, flags: UiDirtyFlags) {
        self.dirty.mark(flags);
        self.global_dirty |= !flags.is_clean();
    }

    /// Marks a single widget dirty. Local visual changes may be patched in place.
    pub fn invalidate_widget(&mut self, id: WidgetId, flags: UiDirtyFlags) {
        if flags.is_clean() {
            return;
        }
        self.dirty.mark(flags);
        self.dirty_widgets.entry(id).or_default().mark(flags);
    }

    pub fn dirty_widget_count(&self) -> usize {
        self.dirty_widgets.len()
    }

    pub fn resolved_rect(&self, id: WidgetId) -> Option<UiRect> {
        self.cached_rects.get(&id).copied()
    }

    /// Returns the cached draw list in O(1) when clean, patches dirty widgets in O(k) when
    /// compositing-only flags are set, or rebuilds layout when structural/layout flags are set.
    /// Call `invalidate(UiDirtyFlags::ALL)` before using a cache with a different tree.
    pub fn get_or_build(
        &mut self,
        tree: &UiTree,
        viewport_w: f32,
        viewport_h: f32,
    ) -> &[UiDrawCommand] {
        let vp_key = [viewport_w, viewport_h];
        let resized = self.last_viewport != Some(vp_key);

        if self.dirty.is_clean() && !resized {
            self.cache_hits += 1;
            self.last_layout_us = 0;
            return &self.cached_commands;
        }

        let t0 = std::time::Instant::now();

        // Fast path: compositing/data/style-only invalidation on specific widgets -> O(dirty_widgets)!
        if !resized
            && !self.global_dirty
            && self.dirty.is_compositing_only()
            && !self.dirty_widgets.is_empty()
        {
            let patched = self.dirty_widgets.keys().all(|id| {
                self.command_index
                    .get(id)
                    .zip(tree.widgets.get(id))
                    .is_some_and(|(&index, widget)| {
                        // A parent can affect child coordinates and opacity. Full layout also
                        // preserves tree order when a changed z-index creates a tie.
                        let command = &mut self.cached_commands[index];
                        if !widget.visible
                            || !widget.children.is_empty()
                            || widget.style.opacity != command.style.opacity
                            || widget.style.z_index != command.z_index
                        {
                            return false;
                        }
                        command.name.clone_from(&widget.name);
                        command.style = widget.style.clone();
                        let mut kind = widget.kind.clone();
                        if let Some(key) = &widget.binding_key {
                            match &mut kind {
                                crate::WidgetKind::ProgressBar { value, .. }
                                | crate::WidgetKind::RadialGauge { value, .. }
                                | crate::WidgetKind::Slider { value, .. } => {
                                    if let Some(&v) = tree.data.floats.get(key) {
                                        *value = v;
                                    }
                                }
                                crate::WidgetKind::Text { content, .. } => {
                                    if let Some(txt) = tree.data.texts.get(key) {
                                        *content = txt.clone();
                                    } else if let Some(&v) = tree.data.floats.get(key) {
                                        *content = format!("{:.0}", v);
                                    }
                                }
                                _ => {}
                            }
                        }
                        command.kind = kind;
                        true
                    })
            });
            if patched {
                self.dirty.clear();
                self.dirty_widgets.clear();
                self.partial_patches += 1;
                self.last_layout_us = t0.elapsed().as_micros() as u64;
                return &self.cached_commands;
            }
        }

        // Full layout pass (structural change, resize, or first build)
        self.cached_commands = tree.build_draw_list(viewport_w, viewport_h);
        self.cached_rects.clear();
        self.command_index.clear();
        for (i, cmd) in self.cached_commands.iter().enumerate() {
            self.cached_rects.insert(cmd.widget_id, cmd.resolved_rect);
            self.command_index.insert(cmd.widget_id, i);
        }
        self.last_viewport = Some(vp_key);
        self.dirty.clear();
        self.global_dirty = false;
        self.dirty_widgets.clear();
        self.cache_misses += 1;
        self.layout_rebuilds += 1;
        self.last_layout_us = t0.elapsed().as_micros() as u64;
        &self.cached_commands
    }
}

impl UiRect {
    pub fn contains_point(self, x: f32, y: f32) -> bool {
        x >= self.x && x <= self.x + self.width && y >= self.y && y <= self.y + self.height
    }

    pub fn intersect(self, other: Self) -> Option<Self> {
        let x0 = self.x.max(other.x);
        let y0 = self.y.max(other.y);
        let x1 = (self.x + self.width).min(other.x + other.width);
        let y1 = (self.y + self.height).min(other.y + other.height);
        if x1 > x0 && y1 > y0 {
            Some(Self {
                x: x0,
                y: y0,
                width: x1 - x0,
                height: y1 - y0,
            })
        } else {
            None
        }
    }
}
