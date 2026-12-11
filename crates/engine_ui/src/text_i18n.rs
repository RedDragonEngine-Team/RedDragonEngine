//! Safe Rich Text Parser, Localization Table (i18n/Plural/RTL) & Accessibility Metadata (`engine_ui::text_i18n`).
//!
//! Strictly declarative: zero script evaluation or arbitrary code execution inside rich text tags.

use crate::{UiColor, WidgetId};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

// ============================================================================
// 1. SAFE RICH TEXT PARSER
// ============================================================================

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum RichTextSpan {
    Text {
        content: String,
        bold: bool,
        italic: bool,
        underline: bool,
        color: Option<UiColor>,
        size_scale: f32,
    },
    InlineIcon {
        icon_id: String,
    },
    ActionGlyph {
        action_id: String,
    },
}

/// Parses safe declarative rich-text markup:
/// - `[b]...[/b]`, `[i]...[/i]`, `[u]...[/u]`
/// - `[color=#RRGGBB]...[/color]`
/// - `[size=1.4]...[/size]`
/// - `[icon:heart]`, `[action:interact]`
/// Never evaluates arbitrary code; unknown tags are emitted safely as plain text.
pub fn parse_rich_text(input: &str) -> Vec<RichTextSpan> {
    let mut out = Vec::new();
    let mut bold = false;
    let mut italic = false;
    let mut underline = false;
    let mut color: Option<UiColor> = None;
    let mut size_scale = 1.0f32;
    let mut buf = String::new();

    let flush = |buf: &mut String,
                 out: &mut Vec<RichTextSpan>,
                 bold: bool,
                 italic: bool,
                 underline: bool,
                 color: Option<UiColor>,
                 size_scale: f32| {
        if !buf.is_empty() {
            out.push(RichTextSpan::Text {
                content: std::mem::take(buf),
                bold,
                italic,
                underline,
                color,
                size_scale,
            });
        }
    };

    let bytes = input.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'[' {
            if let Some(rel_end) = input[i + 1..].find(']') {
                let tag = &input[i + 1..i + 1 + rel_end];
                let mut handled = true;
                match tag {
                    "b" => {
                        flush(
                            &mut buf, &mut out, bold, italic, underline, color, size_scale,
                        );
                        bold = true;
                    }
                    "/b" => {
                        flush(
                            &mut buf, &mut out, bold, italic, underline, color, size_scale,
                        );
                        bold = false;
                    }
                    "i" => {
                        flush(
                            &mut buf, &mut out, bold, italic, underline, color, size_scale,
                        );
                        italic = true;
                    }
                    "/i" => {
                        flush(
                            &mut buf, &mut out, bold, italic, underline, color, size_scale,
                        );
                        italic = false;
                    }
                    "u" => {
                        flush(
                            &mut buf, &mut out, bold, italic, underline, color, size_scale,
                        );
                        underline = true;
                    }
                    "/u" => {
                        flush(
                            &mut buf, &mut out, bold, italic, underline, color, size_scale,
                        );
                        underline = false;
                    }
                    "/color" => {
                        flush(
                            &mut buf, &mut out, bold, italic, underline, color, size_scale,
                        );
                        color = None;
                    }
                    "/size" => {
                        flush(
                            &mut buf, &mut out, bold, italic, underline, color, size_scale,
                        );
                        size_scale = 1.0;
                    }
                    _ if tag.starts_with("color=") => {
                        flush(
                            &mut buf, &mut out, bold, italic, underline, color, size_scale,
                        );
                        color = UiColor::from_hex(&tag[6..]);
                    }
                    _ if tag.starts_with("size=") => {
                        flush(
                            &mut buf, &mut out, bold, italic, underline, color, size_scale,
                        );
                        if let Ok(v) = tag[5..].parse::<f32>() {
                            size_scale = v.clamp(0.4, 4.0);
                        }
                    }
                    _ if tag.starts_with("icon:") => {
                        flush(
                            &mut buf, &mut out, bold, italic, underline, color, size_scale,
                        );
                        out.push(RichTextSpan::InlineIcon {
                            icon_id: tag[5..].trim().to_string(),
                        });
                    }
                    _ if tag.starts_with("action:") => {
                        flush(
                            &mut buf, &mut out, bold, italic, underline, color, size_scale,
                        );
                        out.push(RichTextSpan::ActionGlyph {
                            action_id: tag[7..].trim().to_string(),
                        });
                    }
                    _ => {
                        handled = false;
                    }
                }
                if handled {
                    i += rel_end + 2;
                    continue;
                }
            }
        }
        let ch = input[i..].chars().next().unwrap();
        buf.push(ch);
        i += ch.len_utf8();
    }
    flush(
        &mut buf, &mut out, bold, italic, underline, color, size_scale,
    );
    out
}

/// Typewriter / progressive reveal helper for dialogue boxes: truncates parsed spans to `visible_chars`.
pub fn reveal_rich_text(spans: &[RichTextSpan], visible_chars: usize) -> Vec<RichTextSpan> {
    let mut rem = visible_chars;
    let mut out = Vec::new();
    for sp in spans {
        if rem == 0 {
            break;
        }
        match sp {
            RichTextSpan::Text {
                content,
                bold,
                italic,
                underline,
                color,
                size_scale,
            } => {
                let count = content.chars().count();
                if count <= rem {
                    out.push(sp.clone());
                    rem -= count;
                } else {
                    let slice: String = content.chars().take(rem).collect();
                    out.push(RichTextSpan::Text {
                        content: slice,
                        bold: *bold,
                        italic: *italic,
                        underline: *underline,
                        color: *color,
                        size_scale: *size_scale,
                    });
                    rem = 0;
                }
            }
            RichTextSpan::InlineIcon { .. } | RichTextSpan::ActionGlyph { .. } => {
                out.push(sp.clone());
                rem = rem.saturating_sub(1);
            }
        }
    }
    out
}

// ============================================================================
// 2. LOCALIZATION TABLE (i18n + PARAMETERS + PLURALIZATION + RTL)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocaleBundle {
    pub locale_code: String,
    pub rtl: bool,
    pub strings: BTreeMap<String, String>,
    pub plurals: BTreeMap<String, (String, String)>, // (singular, plural)
}

impl LocaleBundle {
    pub fn new(locale_code: impl Into<String>, rtl: bool) -> Self {
        Self {
            locale_code: locale_code.into(),
            rtl,
            strings: BTreeMap::new(),
            plurals: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalizationTable {
    pub active_locale: String,
    pub fallback_locale: String,
    pub bundles: BTreeMap<String, LocaleBundle>,
}

impl Default for LocalizationTable {
    fn default() -> Self {
        let mut bundles = BTreeMap::new();
        bundles.insert("en".into(), LocaleBundle::new("en", false));
        Self {
            active_locale: "en".into(),
            fallback_locale: "en".into(),
            bundles,
        }
    }
}

impl LocalizationTable {
    pub fn add_bundle(&mut self, bundle: LocaleBundle) {
        self.bundles.insert(bundle.locale_code.clone(), bundle);
    }

    pub fn set_locale(&mut self, code: &str) -> bool {
        if self.bundles.contains_key(code) {
            self.active_locale = code.to_string();
            true
        } else {
            false
        }
    }

    pub fn is_rtl(&self) -> bool {
        self.bundles
            .get(&self.active_locale)
            .map(|b| b.rtl)
            .unwrap_or(false)
    }

    pub fn tr(&self, key: &str) -> String {
        self.bundles
            .get(&self.active_locale)
            .and_then(|b| b.strings.get(key))
            .or_else(|| {
                self.bundles
                    .get(&self.fallback_locale)
                    .and_then(|b| b.strings.get(key))
            })
            .cloned()
            .unwrap_or_else(|| key.to_string())
    }

    pub fn tr_params(&self, key: &str, params: &[(&str, &str)]) -> String {
        let mut s = self.tr(key);
        for (k, v) in params {
            s = s.replace(&format!("{{{}}}", k), v);
        }
        s
    }

    pub fn tr_plural(&self, key: &str, count: usize) -> String {
        let pair = self
            .bundles
            .get(&self.active_locale)
            .and_then(|b| b.plurals.get(key))
            .or_else(|| {
                self.bundles
                    .get(&self.fallback_locale)
                    .and_then(|b| b.plurals.get(key))
            });
        match pair {
            Some((s, p)) => (if count == 1 { s } else { p }).replace("{count}", &count.to_string()),
            None => format!("{} ({})", key, count),
        }
    }
}

// ============================================================================
// 3. ACCESSIBILITY METADATA & TREE
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AccessibilityRole {
    Region,
    Button,
    Checkbox,
    Slider,
    TextInput,
    List,
    ListItem,
    Table,
    Dialog,
    Alert,
    ProgressBar,
    Tab,
    Menu,
    Generic,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccessibilityNode {
    pub widget_id: WidgetId,
    pub role: AccessibilityRole,
    pub label: String,
    pub description: Option<String>,
    pub shortcut: Option<String>,
    pub focusable: bool,
    pub live_polite: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AccessibilitySettings {
    pub text_scale: f32,
    pub high_contrast: bool,
    pub reduced_motion: bool,
    pub screen_reader_hints: bool,
    pub subtitles_enabled: bool,
    pub subtitle_scale: f32,
    pub colorblind_mode: Option<String>,
}
