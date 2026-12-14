//! Universal Input Glyphs, Keyboard Layout Adaptation & Hysteresis Device Switching
//! (`engine_ui::input_glyphs`) — Mandato 63-UI (UI48–UI56).

use crate::dragon_icon::DragonIconRegistry;
use crate::input_bridge::{resolve_action_glyph, InputGlyph};
use engine_core::input::{DeviceKind, InputRouter, PhysicalInput};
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

    pub fn on_device_disconnected(&mut self, disconnected: InputDeviceFamily) -> InputDeviceFamily {
        if self.active_family == disconnected {
            self.active_family = InputDeviceFamily::KeyboardMouse;
            self.candidate_family = None;
            self.candidate_frames = 0;
        }
        self.effective_family()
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
    fn find_binding_for_family<'a>(
        router: &'a InputRouter,
        player_id: u32,
        action_id: &str,
        family: InputDeviceFamily,
    ) -> Option<&'a PhysicalInput> {
        let player = router.players.get(&player_id)?;
        let want_gamepad = matches!(
            family,
            InputDeviceFamily::Xbox
                | InputDeviceFamily::PlayStation
                | InputDeviceFamily::Nintendo
                | InputDeviceFamily::SteamDeck
                | InputDeviceFamily::GenericGamepad
        );
        for ctx in player.active_contexts.iter().rev() {
            for b in &ctx.bindings {
                if b.action_id != action_id {
                    continue;
                }
                match (&b.primary, want_gamepad) {
                    (PhysicalInput::GamepadButton(_), true) => return Some(&b.primary),
                    (PhysicalInput::Key(_) | PhysicalInput::MouseButton(_), false) => return Some(&b.primary),
                    _ => {}
                }
            }
        }
        None
    }

    fn map_gamepad_button(family: InputDeviceFamily, raw_btn: &str) -> (&'static str, String) {
        match (family, raw_btn) {
            (InputDeviceFamily::Xbox, "South") => ("A", "xbox_button_a".into()),
            (InputDeviceFamily::Xbox, "East") => ("B", "xbox_button_b".into()),
            (InputDeviceFamily::Xbox, "West") => ("X", "xbox_button_x".into()),
            (InputDeviceFamily::Xbox, "North") => ("Y", "xbox_button_y".into()),
            (InputDeviceFamily::PlayStation, "South") => ("Cross", "ps_button_cross".into()),
            (InputDeviceFamily::PlayStation, "East") => ("Circle", "ps_button_circle".into()),
            (InputDeviceFamily::PlayStation, "West") => ("Square", "ps_button_square".into()),
            (InputDeviceFamily::PlayStation, "North") => ("Triangle", "ps_button_triangle".into()),
            (InputDeviceFamily::Nintendo, "South") => ("B", "nintendo_button_b".into()),
            (InputDeviceFamily::Nintendo, "East") => ("A", "nintendo_button_a".into()),
            (InputDeviceFamily::Nintendo, "West") => ("Y", "nintendo_button_y".into()),
            (InputDeviceFamily::Nintendo, "North") => ("X", "nintendo_button_x".into()),
            (InputDeviceFamily::SteamDeck, "South") => ("A", "steamdeck_a".into()),
            (InputDeviceFamily::SteamDeck, "East") => ("B", "steamdeck_b".into()),
            (InputDeviceFamily::SteamDeck, "West") => ("X", "steamdeck_x".into()),
            (InputDeviceFamily::SteamDeck, "North") => ("Y", "steamdeck_y".into()),
            _ => ("Btn", format!("generic_{}", raw_btn.to_ascii_lowercase())),
        }
    }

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
        let (label, candidate_id, pack) = match Self::find_binding_for_family(router, player_id, action_id, family) {
            Some(PhysicalInput::Key(k)) => {
                let loc = self.keyboard_layout.localize_key(k);
                let norm = loc.to_ascii_lowercase().replace(' ', "_");
                (loc, format!("{}:filled:keyboard_{norm}", self.preferred_pack), self.preferred_pack.clone())
            }
            Some(PhysicalInput::MouseButton(b)) => {
                let (lbl, tok) = match b {
                    0 => ("LMB", "mouse_left"),
                    1 => ("RMB", "mouse_right"),
                    _ => ("MMB", "mouse_middle"),
                };
                (lbl.to_string(), format!("{}:filled:{tok}", self.preferred_pack), self.preferred_pack.clone())
            }
            Some(PhysicalInput::GamepadButton(btn)) => {
                let (lbl, tok) = Self::map_gamepad_button(family, btn);
                let pk = if family == InputDeviceFamily::SteamDeck {
                    "xelu-prompts".to_string()
                } else {
                    self.preferred_pack.clone()
                };
                (lbl.to_string(), format!("{pk}:filled:{tok}"), pk)
            }
            _ => {
                let norm = base.label.to_ascii_lowercase().replace(' ', "_");
                (base.label.clone(), format!("blank_keycap:{norm}"), self.preferred_pack.clone())
            }
        };
        let found = registry.resolve_icon(&candidate_id).is_some();
        ResolvedPromptGlyph {
            action_id: action_id.to_string(),
            device_family: family,
            keycap_label: label.clone(),
            icon_id: if found { candidate_id } else { format!("blank_keycap:{}", label.to_ascii_lowercase()) },
            is_blank_keycap_fallback: !found,
            pack_source: pack,
        }
    }
}
