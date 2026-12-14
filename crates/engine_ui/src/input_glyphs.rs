//! Universal Input Glyphs, Keyboard Layout Adaptation & Hysteresis Device Switching
//! (`engine_ui::input_glyphs`) — Mandato 63-UI (UI48–UI56).

use crate::dragon_icon::DragonIconRegistry;
use crate::input_bridge::{resolve_action_glyph, InputGlyph};
use engine_core::input::{DeviceKind, InputRouter};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum InputDeviceFamily {
    KeyboardMouse,
    Xbox,
    PlayStation,
    Nintendo,
    SteamDeck,
    GenericGamepad,
    Touch,
    VrController,
}

impl From<DeviceKind> for InputDeviceFamily {
    fn from(k: DeviceKind) -> Self {
        match k {
            DeviceKind::Keyboard | DeviceKind::Mouse => Self::KeyboardMouse,
            DeviceKind::GamepadXbox => Self::Xbox,
            DeviceKind::GamepadPlayStation => Self::PlayStation,
            DeviceKind::GamepadNintendo => Self::Nintendo,
            DeviceKind::GamepadGeneric => Self::GenericGamepad,
            DeviceKind::TouchScreen => Self::Touch,
            DeviceKind::XrController => Self::VrController,
            _ => Self::GenericGamepad,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum KeyboardLayout {
    #[default]
    Qwerty,
    Qwertz,
    Azerty,
    Italian,
    Ansi,
    Iso,
}

impl KeyboardLayout {
    /// Translates physical scancode label to localized keycap label when needed.
    pub fn localize_key(self, physical_key: &str) -> String {
        match (self, physical_key) {
            (Self::Azerty, "W") => "Z".to_string(),
            (Self::Azerty, "A") => "Q".to_string(),
            (Self::Qwertz, "Y") => "Z".to_string(),
            (Self::Qwertz, "Z") => "Y".to_string(),
            (Self::Italian, "\\") => "ù".to_string(),
            _ => physical_key.to_string(),
        }
    }
}

/// Prevents glyph flickering due to analog stick drift or single-frame noise.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceDetectorWithHysteresis {
    pub active_family: InputDeviceFamily,
    pub candidate_family: Option<InputDeviceFamily>,
    pub candidate_frames: u32,
    pub switch_threshold_frames: u32,
    pub manual_override: Option<InputDeviceFamily>,
}

impl Default for DeviceDetectorWithHysteresis {
    fn default() -> Self {
        Self {
            active_family: InputDeviceFamily::KeyboardMouse,
            candidate_family: None,
            candidate_frames: 0,
            switch_threshold_frames: 3,
            manual_override: None,
        }
    }
}

impl DeviceDetectorWithHysteresis {
    pub fn observe_input(&mut self, incoming: InputDeviceFamily, stick_magnitude: f32) -> InputDeviceFamily {
        if let Some(ov) = self.manual_override {
            return ov;
        }
        // Ignore tiny analog drift (< 0.25)
        if matches!(
            incoming,
            InputDeviceFamily::Xbox
                | InputDeviceFamily::PlayStation
                | InputDeviceFamily::Nintendo
                | InputDeviceFamily::SteamDeck
                | InputDeviceFamily::GenericGamepad
        ) && stick_magnitude > 0.0 && stick_magnitude < 0.25
        {
            return self.active_family;
        }
        if incoming == self.active_family {
            self.candidate_family = None;
            self.candidate_frames = 0;
            return self.active_family;
        }
        if self.candidate_family == Some(incoming) {
            self.candidate_frames += 1;
            if self.candidate_frames >= self.switch_threshold_frames {
                self.active_family = incoming;
                self.candidate_family = None;
                self.candidate_frames = 0;
            }
        } else {
            self.candidate_family = Some(incoming);
            self.candidate_frames = 1;
        }
        self.active_family
    }

    pub fn effective_family(&self) -> InputDeviceFamily {
        self.manual_override.unwrap_or(self.active_family)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResolvedPromptGlyph {
    pub action_id: String,
    pub device_family: InputDeviceFamily,
    pub keycap_label: String,
    pub icon_id: String,
    pub is_blank_keycap_fallback: bool,
    pub pack_source: String,
}

pub struct UniversalInputGlyphResolver {
    pub keyboard_layout: KeyboardLayout,
    pub preferred_pack: String,
    pub custom_glyph_map: HashMap<(InputDeviceFamily, String), String>,
}

impl Default for UniversalInputGlyphResolver {
    fn default() -> Self {
        Self {
            keyboard_layout: KeyboardLayout::Qwerty,
            preferred_pack: "kenney-input-prompts".to_string(),
            custom_glyph_map: HashMap::new(),
        }
    }
}

impl UniversalInputGlyphResolver {
    pub fn resolve(
        &self,
        router: &InputRouter,
        player_id: u32,
        action_id: &str,
        family_override: Option<InputDeviceFamily>,
        registry: &DragonIconRegistry,
    ) -> ResolvedPromptGlyph {
        let base: InputGlyph = resolve_action_glyph(router, player_id, action_id);
        let family = family_override.unwrap_or_else(|| InputDeviceFamily::from(base.device_family));
        let label = if family == InputDeviceFamily::KeyboardMouse {
            self.keyboard_layout.localize_key(&base.label)
        } else {
            base.label.clone()
        };
        let norm = label.to_ascii_lowercase().replace(' ', "_");
        let candidate_id = match family {
            InputDeviceFamily::Xbox => format!("{}:filled:xbox_button_{norm}", self.preferred_pack),
            InputDeviceFamily::PlayStation => format!("{}:filled:ps_button_{norm}", self.preferred_pack),
            InputDeviceFamily::Nintendo => format!("{}:filled:nintendo_button_{norm}", self.preferred_pack),
            InputDeviceFamily::SteamDeck => format!("xelu-prompts:filled:steamdeck_{norm}"),
            InputDeviceFamily::KeyboardMouse => format!("{}:filled:keyboard_{norm}", self.preferred_pack),
            _ => format!("{}:filled:generic_{norm}", self.preferred_pack),
        };
        let found = registry.resolve_icon(&candidate_id).is_some();
        ResolvedPromptGlyph {
            action_id: action_id.to_string(),
            device_family: family,
            keycap_label: label,
            icon_id: if found { candidate_id } else { format!("blank_keycap:{norm}") },
            is_blank_keycap_fallback: !found,
            pack_source: self.preferred_pack.clone(),
        }
    }
}
