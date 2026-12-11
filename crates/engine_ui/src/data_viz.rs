//! Virtualized Data Grid / Table (100k+ rows in O(visible_rows)) & Real-Time Charting Engine (`engine_ui::data_viz`).

use crate::UiColor;
use serde::{Deserialize, Serialize};
use std::collections::{HashSet, VecDeque};

// ============================================================================
// 1. VIRTUALIZED DATA TABLE / GRID
// ============================================================================

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SortOrder {
    #[default]
    None,
    Ascending,
    Descending,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum ColumnWidth {
    Fixed(f32),
    Proportional(f32),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TableColumn {
    pub id: String,
    pub title: String,
    pub width: ColumnWidth,
    pub min_width: f32,
    pub max_width: f32,
    pub sortable: bool,
    pub resizable: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum CellValue {
    Text(String),
    Number(f64),
    Progress(f32),
    Badge { label: String, color: UiColor },
    Bool(bool),
}

impl CellValue {
    pub fn as_sort_key(&self) -> (f64, String) {
        match self {
            Self::Number(n) => (*n, String::new()),
            Self::Progress(p) => (*p as f64, String::new()),
            Self::Bool(b) => (if *b { 1.0 } else { 0.0 }, String::new()),
            Self::Text(s) => (0.0, s.to_lowercase()),
            Self::Badge { label, .. } => (0.0, label.to_lowercase()),
        }
    }

    pub fn matches_filter(&self, needle_lower: &str) -> bool {
        match self {
            Self::Text(s) => s.to_lowercase().contains(needle_lower),
            Self::Badge { label, .. } => label.to_lowercase().contains(needle_lower),
            Self::Number(n) => n.to_string().contains(needle_lower),
            Self::Progress(p) => format!("{:.0}%", p * 100.0).contains(needle_lower),
            Self::Bool(b) => (if *b { "true" } else { "false" }).contains(needle_lower),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TableRow {
    pub id: u64,
    pub cells: Vec<CellValue>,
}

/// High-performance virtualized table: stores up to 100,000+ rows in data,
/// but materializes & renders ONLY the visible viewport window (`O(visible_rows)`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VirtualTable {
    pub columns: Vec<TableColumn>,
    pub rows: Vec<TableRow>,
    pub row_height: f32,
    pub sticky_header: bool,
    pub striped: bool,
    pub filter_query: String,
    pub sort_column: Option<usize>,
    pub sort_order: SortOrder,
    pub selected_rows: HashSet<u64>,
    #[serde(skip)]
    filtered_indices: Vec<usize>,
    #[serde(skip)]
    index_dirty: bool,
}

impl VirtualTable {
    pub fn new(columns: Vec<TableColumn>, row_height: f32) -> Self {
        Self {
            columns,
            rows: Vec::new(),
            row_height: row_height.max(16.0),
            sticky_header: true,
            striped: true,
            filter_query: String::new(),
            sort_column: None,
            sort_order: SortOrder::None,
            selected_rows: HashSet::new(),
            filtered_indices: Vec::new(),
            index_dirty: true,
        }
    }

    pub fn push_row(&mut self, row: TableRow) {
        self.rows.push(row);
        self.index_dirty = true;
    }

    pub fn set_filter(&mut self, query: impl Into<String>) {
        let q = query.into();
        if self.filter_query != q {
            self.filter_query = q;
            self.index_dirty = true;
        }
    }

    pub fn set_sort(&mut self, col_idx: usize, order: SortOrder) {
        self.sort_column = Some(col_idx);
        self.sort_order = order;
        self.index_dirty = true;
    }

    pub fn resize_column(&mut self, col_idx: usize, new_width: f32) -> bool {
        if let Some(col) = self.columns.get_mut(col_idx) {
            if col.resizable {
                col.width = ColumnWidth::Fixed(new_width.clamp(col.min_width, col.max_width));
                return true;
            }
        }
        false
    }

    pub fn reorder_column(&mut self, from_idx: usize, to_idx: usize) -> bool {
        if from_idx >= self.columns.len() || to_idx >= self.columns.len() || from_idx == to_idx {
            return false;
        }
        let col = self.columns.remove(from_idx);
        self.columns.insert(to_idx, col);
        for row in &mut self.rows {
            if from_idx < row.cells.len() && to_idx < row.cells.len() {
                let cell = row.cells.remove(from_idx);
                row.cells.insert(to_idx, cell);
            }
        }
        self.index_dirty = true;
        true
    }

    pub fn rebuild_view_index_if_dirty(&mut self) {
        if !self.index_dirty {
            return;
        }
        let needle = self.filter_query.trim().to_lowercase();
        self.filtered_indices.clear();
        if needle.is_empty() {
            self.filtered_indices.extend(0..self.rows.len());
        } else {
            for (i, r) in self.rows.iter().enumerate() {
                if r.cells.iter().any(|c| c.matches_filter(&needle)) {
                    self.filtered_indices.push(i);
                }
            }
        }
        if let Some(col) = self.sort_column {
            if self.sort_order != SortOrder::None {
                let rows_ref = &self.rows;
                let desc = self.sort_order == SortOrder::Descending;
                self.filtered_indices.sort_by(|&a, &b| {
                    let ka = rows_ref[a].cells.get(col).map(CellValue::as_sort_key);
                    let kb = rows_ref[b].cells.get(col).map(CellValue::as_sort_key);
                    let ord = match (ka, kb) {
                        (Some((na, sa)), Some((nb, sb))) => na
                            .partial_cmp(&nb)
                            .unwrap_or(std::cmp::Ordering::Equal)
                            .then_with(|| sa.cmp(&sb)),
                        _ => std::cmp::Ordering::Equal,
                    };
                    if desc {
                        ord.reverse()
                    } else {
                        ord
                    }
                });
            }
        }
        self.index_dirty = false;
    }

    pub fn total_filtered_rows(&mut self) -> usize {
        self.rebuild_view_index_if_dirty();
        self.filtered_indices.len()
    }

    /// Returns ONLY the visible slice of `(row_display_index, &TableRow)` for `scroll_y` & `viewport_h`!
    pub fn visible_rows(
        &mut self,
        scroll_y: f32,
        viewport_h: f32,
        overscan: usize,
    ) -> Vec<(usize, &TableRow)> {
        self.rebuild_view_index_if_dirty();
        let total = self.filtered_indices.len();
        if total == 0 || viewport_h <= 0.0 {
            return Vec::new();
        }
        let first =
            ((scroll_y.max(0.0) / self.row_height).floor() as usize).saturating_sub(overscan);
        let visible_count = (viewport_h / self.row_height).ceil() as usize + overscan * 2 + 1;
        let end = (first + visible_count).min(total);
        (first..end)
            .map(|vis_i| (vis_i, &self.rows[self.filtered_indices[vis_i]]))
            .collect()
    }
}

// ============================================================================
// 2. REAL-TIME CHARTING & DATA VISUALIZATION ENGINE
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChartKind {
    Line,
    Area,
    Bar,
    StackedBar,
    Scatter,
    Pie,
    Donut,
    Sparkline,
    ProfilerTimeline,
    Gauge,
    Radar,
    Heatmap,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChartSeries {
    pub name: String,
    pub color: UiColor,
    pub visible: bool,
    pub max_samples: usize,
    pub samples: VecDeque<f32>,
}

impl ChartSeries {
    pub fn new(name: impl Into<String>, color: UiColor, max_samples: usize) -> Self {
        Self {
            name: name.into(),
            color,
            visible: true,
            max_samples: max_samples.max(2),
            samples: VecDeque::with_capacity(max_samples.min(4096)),
        }
    }

    pub fn push(&mut self, value: f32) {
        if self.samples.len() >= self.max_samples {
            self.samples.pop_front();
        }
        self.samples.push_back(value);
    }

    /// Min/Max/Avg/P95 summary stats for live HUD & diagnostics.
    pub fn summary(&self) -> (f32, f32, f32) {
        if self.samples.is_empty() {
            return (0.0, 0.0, 0.0);
        }
        let mut min_v = f32::INFINITY;
        let mut max_v = f32::NEG_INFINITY;
        let mut sum = 0.0f64;
        for &v in &self.samples {
            min_v = min_v.min(v);
            max_v = max_v.max(v);
            sum += v as f64;
        }
        (min_v, max_v, (sum / self.samples.len() as f64) as f32)
    }

    /// Resolution-aware min-max bucket downsampler: guarantees GPU never receives more points
    /// than `max_points` (typically pixel width) even when a ring buffer holds 100,000+ samples!
    pub fn downsample(&self, max_points: usize) -> Vec<(f32, f32)> {
        let n = self.samples.len();
        if n == 0 || max_points == 0 {
            return Vec::new();
        }
        if n <= max_points {
            let denom = (n.saturating_sub(1)).max(1) as f32;
            return self
                .samples
                .iter()
                .enumerate()
                .map(|(i, &v)| (i as f32 / denom, v))
                .collect();
        }
        let buckets = (max_points / 2).max(1);
        let step = n as f32 / buckets as f32;
        let mut out = Vec::with_capacity(buckets * 2);
        for b in 0..buckets {
            let start = (b as f32 * step) as usize;
            let end = (((b + 1) as f32 * step).ceil() as usize)
                .min(n)
                .max(start + 1);
            let mut min_v = f32::INFINITY;
            let mut max_v = f32::NEG_INFINITY;
            for &v in self.samples.range(start..end) {
                if v < min_v {
                    min_v = v;
                }
                if v > max_v {
                    max_v = v;
                }
            }
            let x = (b as f32 + 0.5) / buckets as f32;
            out.push((x, min_v));
            out.push((x, max_v));
        }
        out
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LiveChart {
    pub title: String,
    pub kind: ChartKind,
    pub unit: String,
    pub auto_scale: bool,
    pub y_min: f32,
    pub y_max: f32,
    pub threshold_line: Option<(f32, UiColor, String)>,
    pub show_legend: bool,
    pub show_grid: bool,
    pub series: Vec<ChartSeries>,
}

impl LiveChart {
    pub fn new(title: impl Into<String>, kind: ChartKind, unit: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            kind,
            unit: unit.into(),
            auto_scale: true,
            y_min: 0.0,
            y_max: 100.0,
            threshold_line: None,
            show_legend: true,
            show_grid: true,
            series: Vec::new(),
        }
    }

    pub fn resolved_y_bounds(&self) -> (f32, f32) {
        if !self.auto_scale {
            return (self.y_min, self.y_max.max(self.y_min + 0.001));
        }
        let mut lo = f32::INFINITY;
        let mut hi = f32::NEG_INFINITY;
        for s in &self.series {
            if !s.visible {
                continue;
            }
            for &v in &s.samples {
                lo = lo.min(v);
                hi = hi.max(v);
            }
        }
        if !lo.is_finite() || !hi.is_finite() {
            return (self.y_min, self.y_max);
        }
        let pad = ((hi - lo) * 0.1).max(0.5);
        ((lo - pad).min(0.0), hi + pad)
    }
}
