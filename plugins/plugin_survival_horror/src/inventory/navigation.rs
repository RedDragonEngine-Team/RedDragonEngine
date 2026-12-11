//! Resident Evil Remake Arrow-Key Navigation, Typewriter Text & Defensive Item Cycling.

use super::*;

impl RemakeInventory {
    /// Starts the iconic REmake character-by-character typewriter text reveal below the roller bar.
    pub fn set_typewriter(&mut self, text: impl Into<String>) {
        let s = text.into();
        self.status_message = s.clone();
        self.typewriter_target = s;
        self.typewriter_progress = 0.0;
    }

    pub fn tick_typewriter(&mut self, dt: f32) {
        let max_len = self.typewriter_target.chars().count() as f32;
        if self.typewriter_progress < max_len {
            self.typewriter_progress = (self.typewriter_progress + dt * 52.0).min(max_len);
        }
    }

    pub fn visible_typewriter_text(&self) -> String {
        let n = self.typewriter_progress.ceil() as usize;
        self.typewriter_target.chars().take(n).collect()
    }

    /// Returns the Italian/REmake caption for the currently focused element (matches HD Remaster video!).
    pub fn refresh_focus_caption(&mut self) {
        let txt = match self.focus_zone {
            RemakeFocusZone::TopBar(0) => "Esci dalla schermata di stato.".to_string(),
            RemakeFocusZone::TopBar(1) => "Visualizza i file raccolti.".to_string(),
            RemakeFocusZone::TopBar(_) => "Visualizza la mappa dell'area.".to_string(),
            RemakeFocusZone::DefensiveItems => {
                if self.defensive_drawer_open {
                    "Seleziona un oggetto tattico difensivo (Su/Giù + Invio).".to_string()
                } else {
                    "Oggetti tattici — Premi Invio per equipaggiare o cambiare.".to_string()
                }
            }
            RemakeFocusZone::Grid => {
                if let Some(src) = self.combine_source {
                    format!(
                        "Combina {} con un altro slot (Freccette + Invio).",
                        self.slots[src]
                            .as_ref()
                            .map(|i| i.kind.display_name())
                            .unwrap_or("Oggetto")
                    )
                } else if let Some(it) = self.selected_item() {
                    it.kind.display_name().to_string()
                } else {
                    "Slot vuoto".to_string()
                }
            }
            RemakeFocusZone::CommandMenu(idx) => match idx {
                0 => {
                    if self.equipped_weapon_slot == Some(self.selected_slot) {
                        "Riponi l'arma.".to_string()
                    } else if self
                        .selected_item()
                        .map(|i| i.kind.is_weapon() || i.kind.is_defensive())
                        .unwrap_or(false)
                    {
                        "Equipaggia".to_string()
                    } else {
                        "Usa oggetto".to_string()
                    }
                }
                1 => "Esamina l'oggetto in dettaglio.".to_string(),
                _ => "Combina con un altro oggetto dell'inventario.".to_string(),
            },
            RemakeFocusZone::Examine => self
                .examining_slot
                .and_then(|s| self.slots[s].as_ref())
                .map(|i| i.kind.examine_secret().to_string())
                .unwrap_or_default(),
            RemakeFocusZone::Files => {
                "Leggi i documenti raccolti (Su/Giù cambia file, Invio pagina successiva)."
                    .to_string()
            }
            RemakeFocusZone::Map => {
                "Mappa del 1° Piano — Spencer Mansion (Esc/Backspace per tornare).".to_string()
            }
        };
        self.set_typewriter(txt);
    }

    /// Full Resident Evil Remake Arrow-Key (`↑ ↓ ← →`) + Confirm (`Enter/Space`) + Cancel (`Backspace/Esc`)
    /// navigation state machine. Returns `(RemakeInventoryAction, play_cursor_sfx)`.
    pub fn handle_nav_key(
        &mut self,
        key: RemakeNavKey,
        current_hp: f32,
    ) -> (RemakeInventoryAction, bool) {
        match self.focus_zone {
            RemakeFocusZone::Grid => match key {
                RemakeNavKey::Up => {
                    if self.selected_slot < 2 {
                        self.focus_zone = RemakeFocusZone::TopBar(2);
                    } else {
                        self.selected_slot -= 2;
                    }
                    self.refresh_focus_caption();
                    (RemakeInventoryAction::None, true)
                }
                RemakeNavKey::Down => {
                    if self.selected_slot + 2 < 8 {
                        self.selected_slot += 2;
                    } else {
                        self.selected_slot %= 2;
                    }
                    self.refresh_focus_caption();
                    (RemakeInventoryAction::None, true)
                }
                RemakeNavKey::Left => {
                    if self.selected_slot % 2 == 1 {
                        self.selected_slot -= 1;
                    } else {
                        self.focus_zone = RemakeFocusZone::DefensiveItems;
                    }
                    self.refresh_focus_caption();
                    (RemakeInventoryAction::None, true)
                }
                RemakeNavKey::Right => {
                    if self.selected_slot.is_multiple_of(2) {
                        self.selected_slot += 1;
                    } else {
                        self.selected_slot -= 1;
                    }
                    self.refresh_focus_caption();
                    (RemakeInventoryAction::None, true)
                }
                RemakeNavKey::Confirm => {
                    if let Some(src) = self.combine_source {
                        let act = self.combine_slots(src, self.selected_slot);
                        let msg = self.status_message.clone();
                        self.set_typewriter(msg);
                        return (act, true);
                    }
                    if self.slots[self.selected_slot].is_some() {
                        self.focus_zone = RemakeFocusZone::CommandMenu(0);
                        self.refresh_focus_caption();
                        return (RemakeInventoryAction::None, true);
                    }
                    (RemakeInventoryAction::None, false)
                }
                RemakeNavKey::Cancel => {
                    if self.combine_source.is_some() {
                        self.combine_source = None;
                        self.refresh_focus_caption();
                        (RemakeInventoryAction::None, true)
                    } else {
                        (RemakeInventoryAction::CloseInventory, true)
                    }
                }
            },
            RemakeFocusZone::CommandMenu(idx) => match key {
                RemakeNavKey::Up => {
                    self.focus_zone = RemakeFocusZone::CommandMenu((idx + 2) % 3);
                    self.refresh_focus_caption();
                    (RemakeInventoryAction::None, true)
                }
                RemakeNavKey::Down => {
                    self.focus_zone = RemakeFocusZone::CommandMenu((idx + 1) % 3);
                    self.refresh_focus_caption();
                    (RemakeInventoryAction::None, true)
                }
                RemakeNavKey::Confirm => match idx {
                    0 => {
                        let act = self.use_or_equip(self.selected_slot, current_hp);
                        self.focus_zone = RemakeFocusZone::Grid;
                        (act, true)
                    }
                    1 => {
                        self.check_examine(self.selected_slot);
                        self.focus_zone = RemakeFocusZone::Examine;
                        self.refresh_focus_caption();
                        (RemakeInventoryAction::None, true)
                    }
                    _ => {
                        self.combine_source = Some(self.selected_slot);
                        self.focus_zone = RemakeFocusZone::Grid;
                        self.refresh_focus_caption();
                        (RemakeInventoryAction::None, true)
                    }
                },
                RemakeNavKey::Cancel | RemakeNavKey::Left | RemakeNavKey::Right => {
                    self.focus_zone = RemakeFocusZone::Grid;
                    self.refresh_focus_caption();
                    (RemakeInventoryAction::None, true)
                }
            },
            RemakeFocusZone::DefensiveItems => match key {
                RemakeNavKey::Up => {
                    if self.defensive_drawer_open {
                        self.cycle_defensive_item(-1);
                    } else {
                        self.focus_zone = RemakeFocusZone::TopBar(1);
                    }
                    self.refresh_focus_caption();
                    (RemakeInventoryAction::None, true)
                }
                RemakeNavKey::Down => {
                    if self.defensive_drawer_open {
                        self.cycle_defensive_item(1);
                        self.refresh_focus_caption();
                        (RemakeInventoryAction::None, true)
                    } else {
                        self.focus_zone = RemakeFocusZone::Grid;
                        self.refresh_focus_caption();
                        (RemakeInventoryAction::None, true)
                    }
                }
                RemakeNavKey::Right => {
                    self.defensive_drawer_open = false;
                    self.focus_zone = RemakeFocusZone::Grid;
                    self.refresh_focus_caption();
                    (RemakeInventoryAction::None, true)
                }
                RemakeNavKey::Left => {
                    self.auto_defense = !self.auto_defense;
                    self.set_typewriter(if self.auto_defense {
                        "Difesa automatica: ATTIVA."
                    } else {
                        "Difesa automatica: MANUALE."
                    });
                    (RemakeInventoryAction::None, true)
                }
                RemakeNavKey::Confirm => {
                    self.defensive_drawer_open = !self.defensive_drawer_open;
                    self.refresh_focus_caption();
                    (RemakeInventoryAction::None, true)
                }
                RemakeNavKey::Cancel => {
                    if self.defensive_drawer_open {
                        self.defensive_drawer_open = false;
                        self.refresh_focus_caption();
                    } else {
                        self.focus_zone = RemakeFocusZone::Grid;
                        self.refresh_focus_caption();
                    }
                    (RemakeInventoryAction::None, true)
                }
            },
            RemakeFocusZone::TopBar(idx) => match key {
                RemakeNavKey::Left => {
                    self.focus_zone = RemakeFocusZone::TopBar((idx + 2) % 3);
                    self.refresh_focus_caption();
                    (RemakeInventoryAction::None, true)
                }
                RemakeNavKey::Right => {
                    self.focus_zone = RemakeFocusZone::TopBar((idx + 1) % 3);
                    self.refresh_focus_caption();
                    (RemakeInventoryAction::None, true)
                }
                RemakeNavKey::Down => {
                    self.active_tab = RemakeTab::Inventory;
                    self.focus_zone = RemakeFocusZone::Grid;
                    self.refresh_focus_caption();
                    (RemakeInventoryAction::None, true)
                }
                RemakeNavKey::Confirm => match idx {
                    0 => (RemakeInventoryAction::CloseInventory, true),
                    1 => {
                        self.active_tab = RemakeTab::Files;
                        self.focus_zone = RemakeFocusZone::Files;
                        self.refresh_focus_caption();
                        (RemakeInventoryAction::None, true)
                    }
                    _ => {
                        self.active_tab = RemakeTab::Map;
                        self.focus_zone = RemakeFocusZone::Map;
                        self.refresh_focus_caption();
                        (RemakeInventoryAction::None, true)
                    }
                },
                RemakeNavKey::Cancel => {
                    self.active_tab = RemakeTab::Inventory;
                    self.focus_zone = RemakeFocusZone::Grid;
                    self.refresh_focus_caption();
                    (RemakeInventoryAction::None, true)
                }
                RemakeNavKey::Up => (RemakeInventoryAction::None, false),
            },
            RemakeFocusZone::Examine => match key {
                RemakeNavKey::Left => {
                    self.examine_yaw -= 0.35;
                    (RemakeInventoryAction::None, false)
                }
                RemakeNavKey::Right => {
                    self.examine_yaw += 0.35;
                    (RemakeInventoryAction::None, false)
                }
                RemakeNavKey::Confirm
                | RemakeNavKey::Cancel
                | RemakeNavKey::Up
                | RemakeNavKey::Down => {
                    self.examining_slot = None;
                    self.focus_zone = RemakeFocusZone::Grid;
                    self.refresh_focus_caption();
                    (RemakeInventoryAction::None, true)
                }
            },
            RemakeFocusZone::Files => match key {
                RemakeNavKey::Up => {
                    if !self.files.is_empty() {
                        self.selected_file =
                            (self.selected_file + self.files.len() - 1) % self.files.len();
                        self.selected_file_page = 0;
                    }
                    (RemakeInventoryAction::None, true)
                }
                RemakeNavKey::Down => {
                    if !self.files.is_empty() {
                        self.selected_file = (self.selected_file + 1) % self.files.len();
                        self.selected_file_page = 0;
                    }
                    (RemakeInventoryAction::None, true)
                }
                RemakeNavKey::Right | RemakeNavKey::Confirm => {
                    if let Some(f) = self.files.get(self.selected_file) {
                        if !f.pages.is_empty() {
                            self.selected_file_page = (self.selected_file_page + 1) % f.pages.len();
                        }
                    }
                    (RemakeInventoryAction::None, true)
                }
                RemakeNavKey::Left => {
                    if let Some(f) = self.files.get(self.selected_file) {
                        if !f.pages.is_empty() {
                            self.selected_file_page =
                                (self.selected_file_page + f.pages.len() - 1) % f.pages.len();
                        }
                    }
                    (RemakeInventoryAction::None, true)
                }
                RemakeNavKey::Cancel => {
                    self.active_tab = RemakeTab::Inventory;
                    self.focus_zone = RemakeFocusZone::TopBar(1);
                    self.refresh_focus_caption();
                    (RemakeInventoryAction::None, true)
                }
            },
            RemakeFocusZone::Map => match key {
                RemakeNavKey::Cancel | RemakeNavKey::Confirm | RemakeNavKey::Down => {
                    self.active_tab = RemakeTab::Inventory;
                    self.focus_zone = RemakeFocusZone::TopBar(2);
                    self.refresh_focus_caption();
                    (RemakeInventoryAction::None, true)
                }
                _ => (RemakeInventoryAction::None, false),
            },
        }
    }

    pub fn cycle_defensive_item(&mut self, dir: i32) {
        let def_slots: Vec<usize> = self
            .slots
            .iter()
            .enumerate()
            .filter_map(|(i, s)| s.as_ref().filter(|it| it.kind.is_defensive()).map(|_| i))
            .collect();
        if def_slots.is_empty() {
            self.equipped_defensive_slot = None;
            return;
        }
        // Options: None + each defensive slot
        let cur_pos = self
            .equipped_defensive_slot
            .and_then(|s| def_slots.iter().position(|&x| x == s).map(|p| p + 1))
            .unwrap_or(0);
        let total = def_slots.len() + 1;
        let next = ((cur_pos as i32 + dir).rem_euclid(total as i32)) as usize;
        self.equipped_defensive_slot = if next == 0 {
            None
        } else {
            Some(def_slots[next - 1])
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_remake_arrow_key_navigation_flow() {
        let mut inv = RemakeInventory::default_mansion_loadout();
        assert_eq!(inv.focus_zone, RemakeFocusZone::Grid);
        assert_eq!(inv.selected_slot, 0);

        // Right -> Slot 1 (CombatKnife)
        inv.handle_nav_key(RemakeNavKey::Right, 100.0);
        assert_eq!(inv.selected_slot, 1);

        // Confirm -> Opens CommandMenu(0) ("Equipaggia")
        inv.handle_nav_key(RemakeNavKey::Confirm, 100.0);
        assert_eq!(inv.focus_zone, RemakeFocusZone::CommandMenu(0));

        // Down -> CommandMenu(1) ("Esamina")
        inv.handle_nav_key(RemakeNavKey::Down, 100.0);
        assert_eq!(inv.focus_zone, RemakeFocusZone::CommandMenu(1));

        // Cancel -> Back to Grid
        inv.handle_nav_key(RemakeNavKey::Cancel, 100.0);
        assert_eq!(inv.focus_zone, RemakeFocusZone::Grid);

        // Left -> Slot 0 -> Left -> DefensiveItems -> Confirm opens drawer!
        inv.handle_nav_key(RemakeNavKey::Left, 100.0);
        inv.handle_nav_key(RemakeNavKey::Left, 100.0);
        assert_eq!(inv.focus_zone, RemakeFocusZone::DefensiveItems);
        inv.handle_nav_key(RemakeNavKey::Confirm, 100.0);
        assert!(inv.defensive_drawer_open);

        // Up from Grid top row -> TopBar -> Left -> Esci -> Confirm closes!
        inv.handle_nav_key(RemakeNavKey::Cancel, 100.0);
        inv.handle_nav_key(RemakeNavKey::Up, 100.0);
        assert_eq!(inv.focus_zone, RemakeFocusZone::TopBar(1));
        inv.handle_nav_key(RemakeNavKey::Left, 100.0);
        assert_eq!(inv.focus_zone, RemakeFocusZone::TopBar(0));
        let (act, _) = inv.handle_nav_key(RemakeNavKey::Confirm, 100.0);
        assert_eq!(act, RemakeInventoryAction::CloseInventory);
    }

    #[test]
    fn test_remake_herb_combinations_and_reload() {
        let mut inv = RemakeInventory::default_mansion_loadout();
        assert_eq!(inv.health_status(100.0), HealthStatus::Fine);
        assert_eq!(inv.health_status(50.0), HealthStatus::Caution);
        assert_eq!(inv.health_status(20.0), HealthStatus::Danger);

        // Combine Green (3) + Red (4) -> MixedHerbGR in slot 4
        inv.combine_slots(3, 4);
        assert_eq!(
            inv.slots[4].as_ref().unwrap().kind,
            RemakeItemKind::MixedHerbGR
        );
        assert!(inv.slots[3].is_none());

        // Combine MixedHerbGR (4) + Blue (5) -> MixedHerbGRB in slot 5
        inv.combine_slots(4, 5);
        assert_eq!(
            inv.slots[5].as_ref().unwrap().kind,
            RemakeItemKind::MixedHerbGRB
        );

        // Use MixedHerbGRB while poisoned & low HP -> full 100 HP + cured poison + defense boost
        inv.poisoned = true;
        assert_eq!(inv.health_status(25.0), HealthStatus::Poison);
        let act = inv.use_or_equip(5, 25.0);
        assert_eq!(
            act,
            RemakeInventoryAction::Healed {
                new_hp: 100.0,
                cured_poison: true,
                defense_boost: true,
            }
        );
        assert!(!inv.poisoned);

        // Combine Handgun (0: 12 rounds) + HandgunAmmo (2: 15 rounds) -> 15/15 loaded, 12 ammo left
        let rel = inv.combine_slots(2, 0);
        assert_eq!(rel, RemakeInventoryAction::Reloaded { new_ammo: 15 });
        assert_eq!(inv.slots[0].as_ref().unwrap().quantity, 15);
        assert_eq!(inv.slots[2].as_ref().unwrap().quantity, 12);

        // Defensive counter consumes 1 Dagger
        assert_eq!(
            inv.trigger_defensive_counter(),
            Some(RemakeItemKind::DefenseDagger)
        );
        assert_eq!(inv.slots[6].as_ref().unwrap().quantity, 1);

        // Key items cannot be discarded
        inv.discard_slot(7);
        assert!(inv.slots[7].is_some());
    }
}
