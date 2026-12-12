//! Advanced Style Engine, State-Based Styling, Nine-Slice & Design Token Theme System (`engine_ui::style`).

use crate::UiColor;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Per-side edge spacing (CSS/UMG order: top, right, bottom, left).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EdgeInsets {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

impl EdgeInsets {
    pub const ZERO: Self = Self {
        top: 0.0,
        right: 0.0,
        bottom: 0.0,
        left: 0.0,
    };
    pub const fn all(v: f32) -> Self {
        Self {
            top: v,
            right: v,
            bottom: v,
            left: v,
        }
    }
    pub const fn symmetric(v: f32, h: f32) -> Self {
        Self {
            top: v,
            right: h,
            bottom: v,
            left: h,
        }
    }
    pub const fn horizontal(self) -> f32 {
        self.left + self.right
    }
    pub const fn vertical(self) -> f32 {
        self.top + self.bottom
    }
}

impl Default for EdgeInsets {
    fn default() -> Self {
        Self::ZERO
    }
}

/// Independent corner radii (top-left, top-right, bottom-right, bottom-left).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CornerRadii {
    pub tl: f32,
    pub tr: f32,
    pub br: f32,
    pub bl: f32,
}

impl CornerRadii {
    pub const ZERO: Self = Self {
        tl: 0.0,
        tr: 0.0,
        br: 0.0,
        bl: 0.0,
    };
    pub const fn all(r: f32) -> Self {
        Self {
            tl: r,
            tr: r,
            br: r,
            bl: r,
        }
    }
}

impl Default for CornerRadii {
    fn default() -> Self {
        Self::all(6.0)
    }
}

/// Nine-slice texture margins in pixels so resizable panels/buttons preserve sharp corners & borders.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct NineSlice {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub tile_center: bool,
}

/// Flexible multi-mode widget background (Solid, Gradient, Texture, Nine-Slice).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum UiBackground {
    Transparent,
    Solid(UiColor),
    LinearGradient {
        start: UiColor,
        end: UiColor,
        angle_deg: f32,
    },
    RadialGradient {
        center: UiColor,
        edge: UiColor,
    },
    Texture {
        asset_path: String,
        tint: UiColor,
        fit: ImageFit,
    },
    NineSlice {
        asset_path: String,
        tint: UiColor,
        slice: NineSlice,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ImageFit {
    Stretch,
    Contain,
    Cover,
    Tile,
}

/// Bitflag set of simultaneously active widget interaction & semantic states (30 states).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WidgetStateFlags(u32);

impl WidgetStateFlags {
    pub const DEFAULT: Self = Self(0);
    pub const HOVERED: Self = Self(1 << 0);
    pub const PRESSED: Self = Self(1 << 1);
    pub const FOCUSED: Self = Self(1 << 2);
    pub const FOCUS_VISIBLE: Self = Self(1 << 3);
    pub const DISABLED: Self = Self(1 << 4);
    pub const SELECTED: Self = Self(1 << 5);
    pub const CHECKED: Self = Self(1 << 6);
    pub const EXPANDED: Self = Self(1 << 7);
    pub const DRAGGING: Self = Self(1 << 8);
    pub const DRAG_OVER: Self = Self(1 << 9);
    pub const ERROR: Self = Self(1 << 10);
    pub const WARNING: Self = Self(1 << 11);
    pub const SUCCESS: Self = Self(1 << 12);
    pub const LOADING: Self = Self(1 << 13);
    pub const ACTIVE: Self = Self(1 << 14);
    pub const INDETERMINATE: Self = Self(1 << 15);
    pub const READ_ONLY: Self = Self(1 << 16);
    pub const INVALID: Self = Self(1 << 17);
    pub const REQUIRED: Self = Self(1 << 18);
    pub const COLLAPSED: Self = Self(1 << 19);
    pub const HIGHLIGHTED: Self = Self(1 << 20);
    pub const LOCKED: Self = Self(1 << 21);
    pub const UNLOCKED: Self = Self(1 << 22);
    pub const COOLDOWN: Self = Self(1 << 23);
    pub const EMPTY: Self = Self(1 << 24);
    pub const FILLED: Self = Self(1 << 25);
    pub const CUSTOM_0: Self = Self(1 << 26);
    pub const CUSTOM_1: Self = Self(1 << 27);
    pub const CUSTOM_2: Self = Self(1 << 28);
    pub const CUSTOM_3: Self = Self(1 << 29);

    #[inline]
    pub const fn contains(self, flag: Self) -> bool {
        (self.0 & flag.0) == flag.0
    }
    #[inline]
    pub const fn with(self, flag: Self) -> Self {
        Self(self.0 | flag.0)
    }
    #[inline]
    pub const fn without(self, flag: Self) -> Self {
        Self(self.0 & !flag.0)
    }
    #[inline]
    pub const fn bits(self) -> u32 {
        self.0
    }
}

/// Optional visual overrides applied when a specific widget state is active.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StateStyleOverride {
    pub background: Option<UiColor>,
    pub border_color: Option<UiColor>,
    pub text_color: Option<UiColor>,
    pub opacity: Option<f32>,
    pub scale: Option<[f32; 2]>,
    pub border_width: Option<f32>,
}

/// Resolved visual appearance after applying deterministic state precedence:
/// `Default -> Selected/Checked -> Error/Warning/Success -> Hovered -> Focused -> Pressed -> Disabled`.
#[derive(Debug, Clone, Copy)]
pub struct ResolvedVisualStyle {
    pub background: UiColor,
    pub border_color: UiColor,
    pub text_color: UiColor,
    pub opacity: f32,
    pub scale: [f32; 2],
    pub border_width: f32,
}

/// Style sheet entry supporting state-based overrides without rebuilding widgets.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StyleClass {
    pub name: String,
    pub base_bg: Option<UiColor>,
    pub base_border: Option<UiColor>,
    pub base_text: Option<UiColor>,
    pub hovered: Option<StateStyleOverride>,
    pub pressed: Option<StateStyleOverride>,
    pub focused: Option<StateStyleOverride>,
    pub selected: Option<StateStyleOverride>,
    pub checked: Option<StateStyleOverride>,
    pub disabled: Option<StateStyleOverride>,
    pub error: Option<StateStyleOverride>,
}

impl StyleClass {
    /// Deterministic state-precedence resolver when multiple states are active simultaneously
    /// (e.g., `CHECKED | HOVERED | FOCUSED`).
    pub fn resolve(
        &self,
        base: ResolvedVisualStyle,
        state: WidgetStateFlags,
    ) -> ResolvedVisualStyle {
        let mut out = base;
        if let Some(bg) = self.base_bg {
            out.background = bg;
        }
        if let Some(bc) = self.base_border {
            out.border_color = bc;
        }
        if let Some(tc) = self.base_text {
            out.text_color = tc;
        }

        let apply = |dst: &mut ResolvedVisualStyle, ov: &Option<StateStyleOverride>| {
            if let Some(o) = ov {
                if let Some(v) = o.background {
                    dst.background = v;
                }
                if let Some(v) = o.border_color {
                    dst.border_color = v;
                }
                if let Some(v) = o.text_color {
                    dst.text_color = v;
                }
                if let Some(v) = o.opacity {
                    dst.opacity = v;
                }
                if let Some(v) = o.scale {
                    dst.scale = v;
                }
                if let Some(v) = o.border_width {
                    dst.border_width = v;
                }
            }
        };

        // Strict deterministic precedence (lowest -> highest)
        if state.contains(WidgetStateFlags::SELECTED) {
            apply(&mut out, &self.selected);
        }
        if state.contains(WidgetStateFlags::CHECKED) {
            apply(&mut out, &self.checked);
        }
        if state.contains(WidgetStateFlags::ERROR) {
            apply(&mut out, &self.error);
        }
        if state.contains(WidgetStateFlags::HOVERED) {
            apply(&mut out, &self.hovered);
        }
        if state.contains(WidgetStateFlags::FOCUSED)
            || state.contains(WidgetStateFlags::FOCUS_VISIBLE)
        {
            apply(&mut out, &self.focused);
        }
        if state.contains(WidgetStateFlags::PRESSED) {
            apply(&mut out, &self.pressed);
        }
        if state.contains(WidgetStateFlags::DISABLED) {
            apply(&mut out, &self.disabled);
        }
        out
    }
}

/// Centralized Design Token Theme (Editor & In-Game switchable without touching individual widgets).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThemeTokens {
    pub name: String,
    pub primary: UiColor,
    pub secondary: UiColor,
    pub surface: UiColor,
    pub background: UiColor,
    pub text_primary: UiColor,
    pub text_secondary: UiColor,
    pub border: UiColor,
    pub accent: UiColor,
    pub error: UiColor,
    pub warning: UiColor,
    pub success: UiColor,
    pub spacing_sm: f32,
    pub spacing_md: f32,
    pub spacing_lg: f32,
    pub radius_sm: f32,
    pub radius_md: f32,
    pub radius_lg: f32,
    pub reduced_motion: bool,
    pub ui_scale: f32,
    pub classes: BTreeMap<String, StyleClass>,
}

impl ThemeTokens {
    pub fn ue5_dark() -> Self {
        let mut classes = BTreeMap::new();
        classes.insert(
            "button.primary".into(),
            StyleClass {
                name: "button.primary".into(),
                base_bg: Some(UiColor::from_hex("#1780F5").unwrap_or(UiColor::ACCENT)),
                base_border: Some(UiColor::from_hex("#4BA3FF").unwrap_or(UiColor::WHITE)),
                base_text: Some(UiColor::WHITE),
                hovered: Some(StateStyleOverride {
                    background: UiColor::from_hex("#2B8FFF"),
                    scale: Some([1.02, 1.02]),
                    ..Default::default()
                }),
                pressed: Some(StateStyleOverride {
                    background: UiColor::from_hex("#0E62C4"),
                    scale: Some([0.98, 0.98]),
                    ..Default::default()
                }),
                focused: Some(StateStyleOverride {
                    border_color: UiColor::from_hex("#99CCFF"),
                    border_width: Some(2.0),
                    ..Default::default()
                }),
                disabled: Some(StateStyleOverride {
                    opacity: Some(0.45),
                    ..Default::default()
                }),
                ..Default::default()
            },
        );
        Self {
            name: "UE5 Dark".into(),
            primary: UiColor::from_hex("#1780F5").unwrap(),
            secondary: UiColor::from_hex("#2A303C").unwrap(),
            surface: UiColor::from_hex("#1C1F26").unwrap(),
            background: UiColor::from_hex("#111318").unwrap(),
            text_primary: UiColor::from_hex("#EAECEF").unwrap(),
            text_secondary: UiColor::from_hex("#98A2B3").unwrap(),
            border: UiColor::from_hex("#384050").unwrap(),
            accent: UiColor::from_hex("#3BA4FF").unwrap(),
            error: UiColor::from_hex("#E5484D").unwrap(),
            warning: UiColor::from_hex("#F5A524").unwrap(),
            success: UiColor::from_hex("#30A46C").unwrap(),
            spacing_sm: 4.0,
            spacing_md: 8.0,
            spacing_lg: 16.0,
            radius_sm: 3.0,
            radius_md: 6.0,
            radius_lg: 10.0,
            reduced_motion: false,
            ui_scale: 1.0,
            classes,
        }
    }

    pub fn high_contrast() -> Self {
        let mut t = Self::ue5_dark();
        t.name = "High Contrast".into();
        t.background = UiColor::BLACK;
        t.surface = UiColor::from_hex("#0D0D0D").unwrap();
        t.text_primary = UiColor::WHITE;
        t.border = UiColor::from_hex("#FFE600").unwrap();
        t.primary = UiColor::from_hex("#00E5FF").unwrap();
        t.accent = UiColor::from_hex("#FFE600").unwrap();
        t
    }

    pub fn studio_light() -> Self {
        let mut t = Self::ue5_dark();
        t.name = "Studio Light".into();
        t.background = UiColor::from_hex("#F2F4F8").unwrap();
        t.surface = UiColor::WHITE;
        t.secondary = UiColor::from_hex("#E4E8F0").unwrap();
        t.text_primary = UiColor::from_hex("#141820").unwrap();
        t.text_secondary = UiColor::from_hex("#4E5869").unwrap();
        t.border = UiColor::from_hex("#C4CCD9").unwrap();
        t
    }

    pub fn low_resolution_horror() -> Self {
        let mut t = Self::ue5_dark();
        t.name = "Low-Resolution Horror".into();
        t.background = UiColor::from_hex("#090B10").unwrap();
        t.surface = UiColor::from_hex("#141822").unwrap();
        t.primary = UiColor::from_hex("#B8292F").unwrap();
        t.accent = UiColor::from_hex("#D4AF37").unwrap();
        t.border = UiColor::from_hex("#5A6270").unwrap();
        t.radius_sm = 0.0;
        t.radius_md = 0.0;
        t.radius_lg = 2.0;
        t
    }

    pub fn anime_vibrant() -> Self {
        let mut t = Self::ue5_dark();
        t.name = "Anime".into();
        t.background = UiColor::from_hex("#0B0E1A").unwrap();
        t.surface = UiColor::from_hex("#161B33").unwrap();
        t.primary = UiColor::from_hex("#FF2E63").unwrap();
        t.accent = UiColor::from_hex("#08D9D6").unwrap();
        t.border = UiColor::from_hex("#EAEAEA").unwrap();
        t.radius_sm = 0.0;
        t.radius_md = 2.0;
        t.radius_lg = 4.0;
        t
    }

    pub fn fantasy_parchment() -> Self {
        let mut t = Self::ue5_dark();
        t.name = "Fantasy".into();
        t.background = UiColor::from_hex("#1B140E").unwrap();
        t.surface = UiColor::from_hex("#2C2118").unwrap();
        t.primary = UiColor::from_hex("#C9963B").unwrap();
        t.accent = UiColor::from_hex("#E8C56E").unwrap();
        t.text_primary = UiColor::from_hex("#F5EAD6").unwrap();
        t.border = UiColor::from_hex("#8C6A32").unwrap();
        t
    }

    pub fn scifi_holo() -> Self {
        let mut t = Self::ue5_dark();
        t.name = "Sci-Fi".into();
        t.background = UiColor::from_hex("#050A14").unwrap();
        t.surface = UiColor::from_hex("#0A192F").unwrap();
        t.primary = UiColor::from_hex("#00E5FF").unwrap();
        t.accent = UiColor::from_hex("#64FFDA").unwrap();
        t.border = UiColor::from_hex("#1D4E89").unwrap();
        t.radius_md = 2.0;
        t
    }

    pub fn horror_minimal() -> Self {
        let mut t = Self::low_resolution_horror();
        t.name = "Horror".into();
        t.background = UiColor::from_hex("#060608").unwrap();
        t.surface = UiColor::from_hex("#111014").unwrap();
        t.primary = UiColor::from_hex("#8B1E24").unwrap();
        t.accent = UiColor::from_hex("#C2A878").unwrap();
        t
    }

    pub fn minimal_clean() -> Self {
        let mut t = Self::studio_light();
        t.name = "Minimal".into();
        t.primary = UiColor::from_hex("#111111").unwrap();
        t.accent = UiColor::from_hex("#444444").unwrap();
        t.radius_sm = 2.0;
        t.radius_md = 4.0;
        t
    }

    pub fn industrial_steel() -> Self {
        let mut t = Self::ue5_dark();
        t.name = "Industrial".into();
        t.background = UiColor::from_hex("#181A1B").unwrap();
        t.surface = UiColor::from_hex("#242729").unwrap();
        t.primary = UiColor::from_hex("#E67E22").unwrap();
        t.accent = UiColor::from_hex("#F1C40F").unwrap();
        t.border = UiColor::from_hex("#5D6368").unwrap();
        t.radius_md = 1.0;
        t
    }

    /// Game-agnostic angular Action-RPG / Fighting theme (`WS09`, `WS68`).
    pub fn metal_anime() -> Self {
        let mut t = Self::ue5_dark();
        t.name = "Metal Anime".into();
        t.background = UiColor::from_hex("#101018").unwrap();
        t.surface = UiColor::from_hex("#171926").unwrap();
        t.secondary = UiColor::from_hex("#24293A").unwrap();
        t.primary = UiColor::from_hex("#F32145").unwrap();
        t.accent = UiColor::from_hex("#A32CFF").unwrap();
        t.border = UiColor::from_hex("#A8B4C4").unwrap();
        t.text_primary = UiColor::from_hex("#F4F4F8").unwrap();
        t.text_secondary = UiColor::from_hex("#A8B4C4").unwrap();
        t.warning = UiColor::from_hex("#FFD740").unwrap();
        t.success = UiColor::from_hex("#36DFFF").unwrap();
        t.error = UiColor::from_hex("#F32145").unwrap();
        t.radius_sm = 0.0;
        t.radius_md = 2.0;
        t.radius_lg = 3.0;
        t.classes.insert(
            "button.metal".into(),
            StyleClass {
                name: "button.metal".into(),
                base_bg: UiColor::from_hex("#171926"),
                base_border: UiColor::from_hex("#A8B4C4"),
                base_text: UiColor::from_hex("#F4F4F8"),
                hovered: Some(StateStyleOverride {
                    background: UiColor::from_hex("#2B1A44"),
                    border_color: UiColor::from_hex("#A32CFF"),
                    scale: Some([1.03, 1.03]),
                    border_width: Some(2.0),
                    ..Default::default()
                }),
                focused: Some(StateStyleOverride {
                    border_color: UiColor::from_hex("#36DFFF"),
                    border_width: Some(2.2),
                    ..Default::default()
                }),
                pressed: Some(StateStyleOverride {
                    background: UiColor::from_hex("#F32145"),
                    border_color: UiColor::from_hex("#FFD740"),
                    scale: Some([0.98, 0.98]),
                    ..Default::default()
                }),
                ..Default::default()
            },
        );
        t
    }

    pub fn save_to_file(&self, path: &std::path::Path) -> anyhow::Result<()> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        std::fs::write(path, serde_json::to_string_pretty(self)?)?;
        Ok(())
    }

    pub fn load_from_file(path: &std::path::Path) -> anyhow::Result<Self> {
        Ok(serde_json::from_str(&std::fs::read_to_string(path)?)?)
    }
}

/// Typed Design Token value supporting colors, spacing, radii, typography sizes, durations & z-index.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum DesignTokenValue {
    Color(UiColor),
    Scalar(f32),
    ZIndex(i32),
    String(String),
}

/// Centralized Design Token Store with targeted dependency tracking: updating a token returns
/// ONLY the `WidgetId`s subscribed to that token so unrelated widgets are never invalidated!
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DesignTokenStore {
    pub tokens: BTreeMap<String, DesignTokenValue>,
    #[serde(skip)]
    subscribers: BTreeMap<String, Vec<crate::WidgetId>>,
}

impl DesignTokenStore {
    pub fn from_theme(theme: &ThemeTokens) -> Self {
        let mut s = Self::default();
        s.load_theme(theme);
        s
    }

    pub fn load_theme(&mut self, theme: &ThemeTokens) -> Vec<crate::WidgetId> {
        let mut affected = Vec::new();
        for (k, v) in [
            ("color.primary", DesignTokenValue::Color(theme.primary)),
            ("color.secondary", DesignTokenValue::Color(theme.secondary)),
            ("color.surface", DesignTokenValue::Color(theme.surface)),
            (
                "color.background",
                DesignTokenValue::Color(theme.background),
            ),
            (
                "color.text.primary",
                DesignTokenValue::Color(theme.text_primary),
            ),
            (
                "color.text.secondary",
                DesignTokenValue::Color(theme.text_secondary),
            ),
            ("color.border", DesignTokenValue::Color(theme.border)),
            ("color.accent", DesignTokenValue::Color(theme.accent)),
            ("color.error", DesignTokenValue::Color(theme.error)),
            ("color.warning", DesignTokenValue::Color(theme.warning)),
            ("color.success", DesignTokenValue::Color(theme.success)),
            ("spacing.sm", DesignTokenValue::Scalar(theme.spacing_sm)),
            ("spacing.md", DesignTokenValue::Scalar(theme.spacing_md)),
            ("spacing.lg", DesignTokenValue::Scalar(theme.spacing_lg)),
            ("radius.sm", DesignTokenValue::Scalar(theme.radius_sm)),
            ("radius.md", DesignTokenValue::Scalar(theme.radius_md)),
            ("radius.lg", DesignTokenValue::Scalar(theme.radius_lg)),
        ] {
            affected.extend(self.set_token(k, v));
        }
        affected.sort();
        affected.dedup();
        affected
    }

    pub fn bind_widget(&mut self, token_name: impl Into<String>, widget_id: crate::WidgetId) {
        let list = self.subscribers.entry(token_name.into()).or_default();
        if !list.contains(&widget_id) {
            list.push(widget_id);
        }
    }

    /// Updates a single design token and returns ONLY the widgets subscribed to it.
    pub fn set_token(
        &mut self,
        token_name: impl Into<String>,
        value: DesignTokenValue,
    ) -> Vec<crate::WidgetId> {
        let key = token_name.into();
        if self.tokens.get(&key) == Some(&value) {
            return Vec::new();
        }
        self.tokens.insert(key.clone(), value);
        self.subscribers.get(&key).cloned().unwrap_or_default()
    }

    pub fn get_color(&self, token_name: &str) -> Option<UiColor> {
        match self.tokens.get(token_name) {
            Some(DesignTokenValue::Color(c)) => Some(*c),
            _ => None,
        }
    }

    pub fn get_scalar(&self, token_name: &str) -> Option<f32> {
        match self.tokens.get(token_name) {
            Some(DesignTokenValue::Scalar(v)) => Some(*v),
            _ => None,
        }
    }
}

/// Registry of all built-in and game-defined themes with runtime switching & inheritance/override.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThemeRegistry {
    pub active_theme: String,
    pub themes: BTreeMap<String, ThemeTokens>,
}

impl Default for ThemeRegistry {
    fn default() -> Self {
        Self::with_builtin_themes()
    }
}

impl ThemeRegistry {
    pub fn with_builtin_themes() -> Self {
        let mut themes = BTreeMap::new();
        for t in [
            ThemeTokens::ue5_dark(),
            ThemeTokens::studio_light(),
            ThemeTokens::anime_vibrant(),
            ThemeTokens::fantasy_parchment(),
            ThemeTokens::horror_minimal(),
            ThemeTokens::scifi_holo(),
            ThemeTokens::low_resolution_horror(),
            ThemeTokens::minimal_clean(),
            ThemeTokens::industrial_steel(),
            ThemeTokens::high_contrast(),
            ThemeTokens::metal_anime(),
        ] {
            themes.insert(t.name.clone(), t);
        }
        Self {
            active_theme: "UE5 Dark".into(),
            themes,
        }
    }

    pub fn register_theme(&mut self, theme: ThemeTokens) {
        self.themes.insert(theme.name.clone(), theme);
    }

    pub fn set_active(&mut self, name: &str) -> Option<&ThemeTokens> {
        if self.themes.contains_key(name) {
            self.active_theme = name.to_string();
            self.themes.get(name)
        } else {
            None
        }
    }

    pub fn active(&self) -> &ThemeTokens {
        self.themes
            .get(&self.active_theme)
            .or_else(|| self.themes.values().next())
            .expect("ThemeRegistry always has at least one theme")
    }
}

// ============================================================================
// COMPILED CSS-INSPIRED STYLE SELECTORS & DESIGN SYSTEM VARIANTS
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ControlVariant {
    Primary,
    Secondary,
    Ghost,
    Outline,
    Danger,
    Custom(u16),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ControlSize {
    Small,
    Medium,
    Large,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ControlDensity {
    Compact,
    Comfortable,
}

/// Pre-compiled selector matching widget type, class, semantic tag, required state bitmask,
/// variant, size, and breakpoint with deterministic CSS-style specificity scoring.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StyleSelector {
    pub widget_type: Option<String>,
    pub class_name: Option<String>,
    pub semantic_tag: Option<String>,
    pub required_states: WidgetStateFlags,
    pub variant: Option<ControlVariant>,
    pub size: Option<ControlSize>,
    pub breakpoint: Option<crate::responsive::BreakpointKind>,
}

impl StyleSelector {
    /// Deterministic specificity score `(id/tag, class/variant/state, type)`.
    pub fn specificity(&self) -> u32 {
        let mut s = 0u32;
        if self.semantic_tag.is_some() {
            s += 1000;
        }
        if self.class_name.is_some() {
            s += 100;
        }
        if self.variant.is_some() {
            s += 50;
        }
        if self.size.is_some() {
            s += 25;
        }
        if self.breakpoint.is_some() {
            s += 20;
        }
        s += self.required_states.bits().count_ones() * 10;
        if self.widget_type.is_some() {
            s += 1;
        }
        s
    }

    pub fn matches(
        &self,
        widget_type: &str,
        class_name: Option<&str>,
        semantic_tag: Option<&str>,
        state: WidgetStateFlags,
        variant: Option<ControlVariant>,
        size: Option<ControlSize>,
        breakpoint: Option<crate::responsive::BreakpointKind>,
    ) -> bool {
        if let Some(wt) = &self.widget_type {
            if wt != widget_type {
                return false;
            }
        }
        if let Some(cn) = &self.class_name {
            if class_name != Some(cn.as_str()) {
                return false;
            }
        }
        if let Some(tag) = &self.semantic_tag {
            if semantic_tag != Some(tag.as_str()) {
                return false;
            }
        }
        if !state.contains(self.required_states) {
            return false;
        }
        if self.variant.is_some() && self.variant != variant {
            return false;
        }
        if self.size.is_some() && self.size != size {
            return false;
        }
        if self.breakpoint.is_some() && self.breakpoint != breakpoint {
            return false;
        }
        true
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StyleRule {
    pub selector: StyleSelector,
    pub override_style: StateStyleOverride,
    pub order: u32,
}

/// Pre-sorted compiled StyleSheet avoiding string parsing on every frame.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CompiledStyleSheet {
    rules: Vec<StyleRule>,
}

impl CompiledStyleSheet {
    pub fn add_rule(&mut self, selector: StyleSelector, override_style: StateStyleOverride) {
        let order = self.rules.len() as u32;
        self.rules.push(StyleRule {
            selector,
            override_style,
            order,
        });
        self.rules
            .sort_by_key(|r| (r.selector.specificity(), r.order));
    }

    /// Resolves all matching rules in ascending `(specificity, source_order)` so higher-specificity
    /// rules deterministically override lower-specificity rules!
    pub fn resolve(
        &self,
        mut base: ResolvedVisualStyle,
        widget_type: &str,
        class_name: Option<&str>,
        semantic_tag: Option<&str>,
        state: WidgetStateFlags,
        variant: Option<ControlVariant>,
        size: Option<ControlSize>,
        breakpoint: Option<crate::responsive::BreakpointKind>,
    ) -> ResolvedVisualStyle {
        for r in &self.rules {
            if r.selector.matches(
                widget_type,
                class_name,
                semantic_tag,
                state,
                variant,
                size,
                breakpoint,
            ) {
                let o = &r.override_style;
                if let Some(v) = o.background {
                    base.background = v;
                }
                if let Some(v) = o.border_color {
                    base.border_color = v;
                }
                if let Some(v) = o.text_color {
                    base.text_color = v;
                }
                if let Some(v) = o.opacity {
                    base.opacity = v;
                }
                if let Some(v) = o.scale {
                    base.scale = v;
                }
                if let Some(v) = o.border_width {
                    base.border_width = v;
                }
            }
        }
        base
    }
}

/// Hex & sRGB/Linear color helpers on `UiColor`.
impl UiColor {
    /// Parses `#RGB`, `#RRGGBB`, or `#RRGGBBAA` hex color strings.
    pub fn from_hex(hex: &str) -> Option<Self> {
        let s = hex.trim().strip_prefix('#').unwrap_or(hex.trim());
        match s.len() {
            6 => {
                let r = u8::from_str_radix(&s[0..2], 16).ok()? as f32 / 255.0;
                let g = u8::from_str_radix(&s[2..4], 16).ok()? as f32 / 255.0;
                let b = u8::from_str_radix(&s[4..6], 16).ok()? as f32 / 255.0;
                Some(Self::rgba(r, g, b, 1.0))
            }
            8 => {
                let r = u8::from_str_radix(&s[0..2], 16).ok()? as f32 / 255.0;
                let g = u8::from_str_radix(&s[2..4], 16).ok()? as f32 / 255.0;
                let b = u8::from_str_radix(&s[4..6], 16).ok()? as f32 / 255.0;
                let a = u8::from_str_radix(&s[6..8], 16).ok()? as f32 / 255.0;
                Some(Self::rgba(r, g, b, a))
            }
            _ => None,
        }
    }

    pub fn to_linear(self) -> Self {
        let f = |c: f32| {
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        Self::rgba(f(self.r), f(self.g), f(self.b), self.a)
    }

    pub fn lerp(self, other: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        Self::rgba(
            self.r + (other.r - self.r) * t,
            self.g + (other.g - self.g) * t,
            self.b + (other.b - self.b) * t,
            self.a + (other.a - self.a) * t,
        )
    }
}
