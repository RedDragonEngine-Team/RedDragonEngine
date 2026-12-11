//! Responsive UI System: Breakpoints, DPI Scaling, Safe Areas & Viewport Profiles (`engine_ui::responsive`).

use crate::layout::FlexDirection;
use crate::style::EdgeInsets;
use crate::UiRect;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BreakpointKind {
    Portrait,  // aspect < 0.95 (vertical / mobile)
    Compact,   // width < 960 logical px (handheld / split)
    Medium,    // 960..1440 (720p..1080p)
    Expanded,  // 1440..2400 (1440p..4K scaled)
    Ultrawide, // aspect >= 2.1 (21:9 / 32:9)
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ViewportProfile {
    pub physical_width: u32,
    pub physical_height: u32,
    pub dpi_scale: f32,
    pub safe_area: EdgeInsets,
    pub text_scale: f32,
}

impl ViewportProfile {
    pub fn new(physical_width: u32, physical_height: u32, dpi_scale: f32) -> Self {
        Self {
            physical_width: physical_width.max(1),
            physical_height: physical_height.max(1),
            dpi_scale: dpi_scale.clamp(0.5, 4.0),
            safe_area: EdgeInsets::ZERO,
            text_scale: 1.0,
        }
    }

    pub fn hd_720p() -> Self {
        Self::new(1280, 720, 1.0)
    }
    pub fn fhd_1080p() -> Self {
        Self::new(1920, 1080, 1.0)
    }
    pub fn qhd_1440p() -> Self {
        Self::new(2560, 1440, 1.25)
    }
    pub fn uhd_4k() -> Self {
        Self::new(3840, 2160, 2.0)
    }
    pub fn ultrawide_21_9() -> Self {
        Self::new(3440, 1440, 1.0)
    }
    pub fn portrait_mobile() -> Self {
        let mut p = Self::new(1080, 1920, 2.5);
        p.safe_area = EdgeInsets {
            top: 44.0,
            right: 0.0,
            bottom: 34.0,
            left: 0.0,
        };
        p
    }
    pub fn handheld_800p() -> Self {
        Self::new(1280, 800, 1.25)
    }

    pub fn logical_width(self) -> f32 {
        self.physical_width as f32 / self.dpi_scale
    }

    pub fn logical_height(self) -> f32 {
        self.physical_height as f32 / self.dpi_scale
    }

    pub fn aspect_ratio(self) -> f32 {
        self.physical_width as f32 / self.physical_height.max(1) as f32
    }

    pub fn breakpoint(self) -> BreakpointKind {
        let ar = self.aspect_ratio();
        if ar < 0.95 {
            BreakpointKind::Portrait
        } else if ar >= 2.1 {
            BreakpointKind::Ultrawide
        } else {
            let lw = self.logical_width();
            if lw < 960.0 {
                BreakpointKind::Compact
            } else if lw < 1440.0 {
                BreakpointKind::Medium
            } else {
                BreakpointKind::Expanded
            }
        }
    }

    /// Logical safe-area rect (inset by notch/overscan margins).
    pub fn safe_rect(self) -> UiRect {
        let lw = self.logical_width();
        let lh = self.logical_height();
        UiRect {
            x: self.safe_area.left,
            y: self.safe_area.top,
            width: (lw - self.safe_area.horizontal()).max(1.0),
            height: (lh - self.safe_area.vertical()).max(1.0),
        }
    }

    /// Converts a viewport-relative unit (`vw` / `vh` in 0..100) to logical pixels.
    pub fn vw(self, pct: f32) -> f32 {
        self.logical_width() * (pct * 0.01)
    }
    pub fn vh(self, pct: f32) -> f32 {
        self.logical_height() * (pct * 0.01)
    }
}

/// Declarative per-breakpoint override allowing layout reflow instead of naive uniform scaling.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResponsiveOverride {
    pub breakpoint: BreakpointKind,
    pub visible: Option<bool>,
    pub columns: Option<usize>,
    pub flex_direction: Option<FlexDirection>,
    pub width_pct: Option<f32>,
    pub scale: Option<f32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ResponsiveRules {
    pub rules: Vec<ResponsiveOverride>,
}

impl ResponsiveRules {
    pub fn with_rule(mut self, rule: ResponsiveOverride) -> Self {
        self.rules.push(rule);
        self
    }

    pub fn resolve(&self, profile: ViewportProfile) -> Option<&ResponsiveOverride> {
        let bp = profile.breakpoint();
        self.rules.iter().find(|r| r.breakpoint == bp)
    }
}
