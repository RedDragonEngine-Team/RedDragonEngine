//! Survival horror inventory system.
//! Lives exclusively in `plugin_survival_horror` so core engine stays genre-agnostic.
//! Supports:
//! - 8-slot (2x4) tactical inventory grid
//! - Equipped Weapon slot (Handgun / Combat Knife) with magazine reload via Combine
//! - Defensive Items slot (Defense Dagger / Flash Grenade) with Auto / Manual counter-defense
//! - Full Herb Combination Matrix (G+G, G+R, G+B, G+G+G, G+R+B) + First Aid Spray
//! - Interactive `Check` (Examine with 3D rotation & hidden clue reveal)
//! - `Files` (Lore Document Reader) & `Map` tabs
//! - Dynamic ECG Health Status (`Fine`, `Caution`, `Danger`, `Poison`)

use serde::{Deserialize, Serialize};

mod navigation;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RemakeItemKind {
    Handgun,
    CombatKnife,
    HandgunAmmo,
    GreenHerb,
    RedHerb,
    BlueHerb,
    MixedHerbGG,
    MixedHerbGR,
    MixedHerbGB,
    MixedHerbGGG,
    MixedHerbGRB,
    FirstAidSpray,
    DefenseDagger,
    FlashGrenade,
    InkRibbon,
    MansionKey,
    Photo,
}

impl RemakeItemKind {
    pub fn display_name(self) -> &'static str {
        match self {
            Self::Handgun => "Handgun",
            Self::CombatKnife => "Survival Knife",
            Self::HandgunAmmo => "Handgun Magazine",
            Self::GreenHerb => "Green Herb",
            Self::RedHerb => "Red Herb",
            Self::BlueHerb => "Blue Herb",
            Self::MixedHerbGG => "Mixed Herbs (G+G)",
            Self::MixedHerbGR => "Mixed Herbs (G+R)",
            Self::MixedHerbGB => "Mixed Herbs (G+B)",
            Self::MixedHerbGGG => "Mixed Herbs (G+G+G)",
            Self::MixedHerbGRB => "Mixed Herbs (G+R+B)",
            Self::FirstAidSpray => "First Aid Spray",
            Self::DefenseDagger => "Dagger",
            Self::FlashGrenade => "Flash Grenade",
            Self::InkRibbon => "Ink Ribbon",
            Self::MansionKey => "Sword Key",
            Self::Photo => "Foto di una Persona",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Handgun => "S.T.A.R.S. custom 9mm Samurai Edge handgun. Holds up to 15 rounds.",
            Self::CombatKnife => "Standard-issue military survival knife. Reliable close-quarters backup.",
            Self::HandgunAmmo => "9mm Parabellum ammunition. Combine with Handgun to reload.",
            Self::GreenHerb => "A medicinal herb native to the Arklay Mountains. Restores some vitality.",
            Self::RedHerb => "Has no effect alone, but greatly enhances a Green Herb when combined.",
            Self::BlueHerb => "A fragrant herb that neutralizes venom and cures Poison status.",
            Self::MixedHerbGG => "Two Green Herbs blended together. Restores a large amount of vitality.",
            Self::MixedHerbGR => "Green and Red Herbs combined. Completely restores vitality to Fine.",
            Self::MixedHerbGB => "Green and Blue Herbs combined. Restores vitality and neutralizes Poison.",
            Self::MixedHerbGGG => "Three Green Herbs blended together. Completely restores vitality.",
            Self::MixedHerbGRB => "Ultimate herbal blend. Full vitality, cures Poison & boosts defense.",
            Self::FirstAidSpray => "Emergency medical spray. Completely restores vitality immediately.",
            Self::DefenseDagger => "Defensive item. Automatically stabs an attacking enemy when grabbed.",
            Self::FlashGrenade => "Defensive item. Shoves a blinding stun charge into an enemy's jaws.",
            Self::InkRibbon => "Used with a Typewriter to record your progress in the Spencer Mansion.",
            Self::MansionKey => "An ornate brass key embossed with a sword emblem. Unlocks Mansion doors.",
            Self::Photo => "Una vecchia fotografia leggermente spiegazzata. Ritrae il volto di una persona a te familiare, ma non riesci a ricordare il suo nome.",
        }
    }

    pub fn examine_secret(self) -> &'static str {
        match self {
            Self::Handgun => "Engraved on the slide: 'S.T.A.R.S. R.P.D. Special Team — Kendo Custom Shop'.",
            Self::CombatKnife => "The matte carbon blade is razor sharp. No serial number stamped.",
            Self::HandgunAmmo => "Stamped on the box flap: '9x19mm Luger — Standard Ballistic Load'.",
            Self::GreenHerb => "Fresh green leaves with a crisp botanical scent.",
            Self::RedHerb => "Deep crimson petals. Research notes mention synergy with Green Herbs.",
            Self::BlueHerb => "Cool indigo leaves. Effective antidote against local bio-toxins.",
            Self::MixedHerbGG | Self::MixedHerbGR | Self::MixedHerbGB | Self::MixedHerbGGG | Self::MixedHerbGRB => {
                "Finely ground herbal powder wrapped in medicinal paper."
            }
            Self::FirstAidSpray => "Pressurized canister manufactured by Umbrella Pharmaceuticals.",
            Self::DefenseDagger => "Compact single-use defensive blade strapped to the tactical rig.",
            Self::FlashGrenade => "High-intensity magnesium flash charge. Handle with extreme care.",
            Self::InkRibbon => "Spool of black cloth typewriter ribbon. Still moist with ink.",
            Self::MansionKey => "Inspecting the back of the handle reveals a tiny engraving: 'WEST WING — 1F'.",
            Self::Photo => "Sul retro della fotografia c'è una scritta a penna sbiadita: 'Stanza 204 — Non dimenticare'.",
        }
    }

    pub fn is_weapon(self) -> bool {
        matches!(self, Self::Handgun | Self::CombatKnife)
    }

    pub fn is_defensive(self) -> bool {
        matches!(self, Self::DefenseDagger | Self::FlashGrenade)
    }

    pub fn is_key_item(self) -> bool {
        matches!(self, Self::MansionKey | Self::InkRibbon)
    }

    pub fn is_heal(self) -> bool {
        matches!(
            self,
            Self::GreenHerb
                | Self::BlueHerb
                | Self::MixedHerbGG
                | Self::MixedHerbGR
                | Self::MixedHerbGB
                | Self::MixedHerbGGG
                | Self::MixedHerbGRB
                | Self::FirstAidSpray
        )
    }

    pub fn shows_quantity(self) -> bool {
        matches!(
            self,
            Self::Handgun
                | Self::HandgunAmmo
                | Self::DefenseDagger
                | Self::FlashGrenade
                | Self::InkRibbon
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InventoryItem {
    pub kind: RemakeItemKind,
    pub quantity: u32,
    pub examined: bool,
}

impl InventoryItem {
    pub fn new(kind: RemakeItemKind, quantity: u32) -> Self {
        Self {
            kind,
            quantity,
            examined: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HealthStatus {
    Fine,
    Caution,
    Danger,
    Poison,
}

impl HealthStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Fine => "Fine",
            Self::Caution => "Caution",
            Self::Danger => "Danger",
            Self::Poison => "Poison",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RemakeTab {
    Inventory,
    Files,
    Map,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RemakeFocusZone {
    /// Top bar circular buttons: 0 = Esci, 1 = File, 2 = Mappa
    TopBar(usize),
    /// Defensive items drawer (`Oggetti tattici`)
    DefensiveItems,
    /// Main 2x4 inventory grid (uses `selected_slot`)
    Grid,
    /// Pop-up vertical command menu (`Equipaggia/Usa`, `Esamina`, `Combina`)
    CommandMenu(usize),
    /// 3D-style interactive Examine view
    Examine,
    /// Lore Files reader
    Files,
    /// Mansion Map viewer
    Map,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemakeNavKey {
    Up,
    Down,
    Left,
    Right,
    Confirm,
    Cancel,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoreFile {
    pub title: String,
    pub author: String,
    pub pages: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum RemakeInventoryAction {
    None,
    Healed {
        new_hp: f32,
        cured_poison: bool,
        defense_boost: bool,
    },
    WeaponEquipped {
        is_handgun: bool,
        ammo: u32,
    },
    Reloaded {
        new_ammo: u32,
    },
    CloseInventory,
    SavedGame,
}

/// Eight-slot survival horror inventory controller.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemakeInventory {
    pub slots: [Option<InventoryItem>; 8],
    pub selected_slot: usize,
    pub combine_source: Option<usize>,
    pub equipped_weapon_slot: Option<usize>,
    pub equipped_defensive_slot: Option<usize>,
    pub auto_defense: bool,
    pub poisoned: bool,
    pub defense_boost_timer: f32,
    pub active_tab: RemakeTab,
    pub focus_zone: RemakeFocusZone,
    pub defensive_drawer_open: bool,
    pub examining_slot: Option<usize>,
    pub examine_yaw: f32,
    pub selected_file: usize,
    pub selected_file_page: usize,
    pub status_message: String,
    pub typewriter_target: String,
    pub typewriter_progress: f32,
    pub ecg_phase: f32,
    pub green_herb_heal: f32,
    pub files: Vec<LoreFile>,
}

impl Default for RemakeInventory {
    fn default() -> Self {
        Self::default_mansion_loadout()
    }
}

impl RemakeInventory {
    pub const HANDGUN_MAX_MAG: u32 = 15;

    /// Minimalist psychological survival horror opening loadout:
    /// the protagonist wakes up with NOTHING except a single mysterious Photo of a person.
    pub fn hotel_intro_loadout() -> Self {
        let mut inv = Self::default_mansion_loadout();
        inv.slots = [
            Some(InventoryItem::new(RemakeItemKind::Photo, 1)),
            None,
            None,
            None,
            None,
            None,
            None,
            None,
        ];
        inv.selected_slot = 0;
        inv.equipped_weapon_slot = None;
        inv.equipped_defensive_slot = None;
        inv.files.clear();
        inv.status_message = "Hai solo una vecchia fotografia in tasca.".into();
        inv.typewriter_target = RemakeItemKind::Photo.description().into();
        inv.typewriter_progress = inv.typewriter_target.len() as f32;
        inv
    }

    pub fn default_mansion_loadout() -> Self {
        let slots: [Option<InventoryItem>; 8] = [
            Some(InventoryItem::new(RemakeItemKind::Handgun, 12)),
            Some(InventoryItem::new(RemakeItemKind::CombatKnife, 1)),
            Some(InventoryItem::new(RemakeItemKind::HandgunAmmo, 15)),
            Some(InventoryItem::new(RemakeItemKind::GreenHerb, 1)),
            Some(InventoryItem::new(RemakeItemKind::RedHerb, 1)),
            Some(InventoryItem::new(RemakeItemKind::BlueHerb, 1)),
            Some(InventoryItem::new(RemakeItemKind::DefenseDagger, 2)),
            Some(InventoryItem::new(RemakeItemKind::MansionKey, 1)),
        ];
        Self {
            slots,
            selected_slot: 0,
            combine_source: None,
            equipped_weapon_slot: None,
            equipped_defensive_slot: Some(6),
            auto_defense: true,
            poisoned: false,
            defense_boost_timer: 0.0,
            active_tab: RemakeTab::Inventory,
            focus_zone: RemakeFocusZone::Grid,
            defensive_drawer_open: false,
            examining_slot: None,
            examine_yaw: 0.45,
            selected_file: 0,
            selected_file_page: 0,
            status_message: String::new(),
            typewriter_target: "Pistola".into(),
            typewriter_progress: 100.0,
            ecg_phase: 0.0,
            green_herb_heal: 35.0,
            files: vec![
                LoreFile {
                    title: "Keeper's Diary".into(),
                    author: "Arklay Research Facility".into(),
                    pages: vec![
                        "May 9, 1998\nAt night, we played poker with Scott the guard, Alias and Steve the researcher.\nSteve was really lucky, but I think he was cheating. What a scumbag.".into(),
                        "May 14, 1998\nWhen I woke up this morning, I found another blister on my foot.\nIt was annoying and I ended up dragging my foot as I went to the dogs' pen.".into(),
                        "May 19, 1998\nFever gone but itchy. Hungry and eat doggy food.\nItchy Itchy Scott came. Ugly face so killed him. Tasty.\n4 // Itchy. Tasty.".into(),
                    ],
                },
                LoreFile {
                    title: "Botany Report: Arklay Herbs".into(),
                    author: "Medical Division".into(),
                    pages: vec![
                        "Three native species of medicinal herbs grow around the Spencer Estate:\n• GREEN HERB — Restores physical vitality.\n• RED HERB — Inert alone, amplifies Green Herb potency.\n• BLUE HERB — Neutralizes biological toxins (Poison).".into(),
                        "RECOMMENDED MIXTURES:\n• Green + Green = High Recovery\n• Green + Red = Full Vitality Recovery\n• Green + Blue = Recovery + Antidote\n• Green + Red + Blue = Full Recovery + Antidote + Resilience".into(),
                    ],
                },
                LoreFile {
                    title: "Mansion Security Memo".into(),
                    author: "S.T.A.R.S. Bravo Team".into(),
                    pages: vec![
                        "Emergency protocol is in effect across the Main Hall.\nConserve 9mm ammunition — aim carefully and use Defense Daggers if cornered.\nSave Typewriters require an Ink Ribbon.".into(),
                    ],
                },
            ],
        }
    }

    pub fn health_status(&self, hp: f32) -> HealthStatus {
        if self.poisoned {
            HealthStatus::Poison
        } else if hp >= 70.0 {
            HealthStatus::Fine
        } else if hp >= 35.0 {
            HealthStatus::Caution
        } else {
            HealthStatus::Danger
        }
    }

    pub fn selected_item(&self) -> Option<&InventoryItem> {
        self.slots.get(self.selected_slot).and_then(|s| s.as_ref())
    }

    /// Adds a world pickup into an existing stack (for stackable ammo/ink/daggers) or the first empty slot.
    /// Returns `true` if added, `false` if inventory is full.
    pub fn add_pickup(&mut self, kind: RemakeItemKind, qty: u32) -> bool {
        if kind.shows_quantity() {
            for item in self.slots.iter_mut().flatten() {
                if item.kind == kind {
                    item.quantity = item.quantity.saturating_add(qty);
                    return true;
                }
            }
        }
        for slot in &mut self.slots {
            if slot.is_none() {
                *slot = Some(InventoryItem::new(kind, qty));
                return true;
            }
        }
        false
    }

    /// Returns true if the player currently carries at least one item of `kind`.
    pub fn has_kind(&self, kind: RemakeItemKind) -> bool {
        self.slots
            .iter()
            .flatten()
            .any(|i| i.kind == kind && i.quantity > 0)
    }

    /// Consumes 1 unit of `kind` from inventory (removes slot when quantity reaches 0).
    pub fn consume_one(&mut self, kind: RemakeItemKind) -> bool {
        for slot in &mut self.slots {
            if let Some(item) = slot {
                if item.kind == kind && item.quantity > 0 {
                    item.quantity -= 1;
                    if item.quantity == 0 {
                        *slot = None;
                    }
                    return true;
                }
            }
        }
        false
    }

    pub fn equipped_weapon(&self) -> Option<&InventoryItem> {
        self.equipped_weapon_slot
            .and_then(|idx| self.slots.get(idx))
            .and_then(|s| s.as_ref())
    }

    pub fn equipped_defensive(&self) -> Option<&InventoryItem> {
        self.equipped_defensive_slot
            .and_then(|idx| self.slots.get(idx))
            .and_then(|s| s.as_ref())
    }

    pub fn sync_ammo_from_game(&mut self, live_ammo: u32) {
        if let Some(slot_idx) = self.equipped_weapon_slot {
            if let Some(item) = self.slots[slot_idx].as_mut() {
                if item.kind == RemakeItemKind::Handgun {
                    item.quantity = live_ammo.min(Self::HANDGUN_MAX_MAG);
                    return;
                }
            }
        }
        for slot in self.slots.iter_mut().flatten() {
            if slot.kind == RemakeItemKind::Handgun {
                slot.quantity = live_ammo.min(Self::HANDGUN_MAX_MAG);
                break;
            }
        }
    }

    pub fn equipped_handgun_ammo(&self) -> u32 {
        if let Some(w) = self.equipped_weapon() {
            if w.kind == RemakeItemKind::Handgun {
                return w.quantity;
            }
        }
        for slot in self.slots.iter().flatten() {
            if slot.kind == RemakeItemKind::Handgun {
                return slot.quantity;
            }
        }
        0
    }

    /// Returns whether two item kinds have a special REmake combination recipe.
    pub fn can_combine(a: RemakeItemKind, b: RemakeItemKind) -> bool {
        Self::herb_combination(a, b).is_some()
            || matches!(
                (a, b),
                (RemakeItemKind::Handgun, RemakeItemKind::HandgunAmmo)
                    | (RemakeItemKind::HandgunAmmo, RemakeItemKind::Handgun)
            )
    }

    fn herb_combination(a: RemakeItemKind, b: RemakeItemKind) -> Option<RemakeItemKind> {
        use RemakeItemKind::*;
        match (a, b) {
            (GreenHerb, GreenHerb) => Some(MixedHerbGG),
            (GreenHerb, RedHerb) | (RedHerb, GreenHerb) => Some(MixedHerbGR),
            (GreenHerb, BlueHerb) | (BlueHerb, GreenHerb) => Some(MixedHerbGB),
            (MixedHerbGG, GreenHerb) | (GreenHerb, MixedHerbGG) => Some(MixedHerbGGG),
            (MixedHerbGR, BlueHerb) | (BlueHerb, MixedHerbGR) => Some(MixedHerbGRB),
            (MixedHerbGB, RedHerb) | (RedHerb, MixedHerbGB) => Some(MixedHerbGRB),
            (MixedHerbGG, BlueHerb) | (BlueHerb, MixedHerbGG) => Some(MixedHerbGRB),
            _ => None,
        }
    }

    /// Executes `USE` / `EQUIP` on the specified slot.
    pub fn use_or_equip(&mut self, slot_idx: usize, current_hp: f32) -> RemakeInventoryAction {
        let Some(item) = self.slots.get(slot_idx).and_then(|s| s.clone()) else {
            return RemakeInventoryAction::None;
        };
        self.combine_source = None;
        self.examining_slot = None;

        if item.kind.is_weapon() {
            if self.equipped_weapon_slot == Some(slot_idx) {
                self.equipped_weapon_slot = None;
                self.set_typewriter("Riponi l'arma.");
                return RemakeInventoryAction::WeaponEquipped {
                    is_handgun: false,
                    ammo: 0,
                };
            }
            self.equipped_weapon_slot = Some(slot_idx);
            let is_handgun = item.kind == RemakeItemKind::Handgun;
            self.set_typewriter(format!("Equipaggiato: {}.", item.kind.display_name()));
            return RemakeInventoryAction::WeaponEquipped {
                is_handgun,
                ammo: item.quantity,
            };
        }

        if item.kind.is_defensive() {
            if self.equipped_defensive_slot == Some(slot_idx) {
                self.equipped_defensive_slot = None;
                self.status_message = format!("Unequipped {}.", item.kind.display_name());
            } else {
                self.equipped_defensive_slot = Some(slot_idx);
                self.status_message =
                    format!("Equipped {} as Defensive Item.", item.kind.display_name());
            }
            return RemakeInventoryAction::None;
        }

        if item.kind.is_heal() {
            let (heal_amt, cure_poison, def_boost) = match item.kind {
                RemakeItemKind::GreenHerb => (self.green_herb_heal, false, false),
                RemakeItemKind::BlueHerb => (0.0, true, false),
                RemakeItemKind::MixedHerbGG => (self.green_herb_heal * 2.0, false, false),
                RemakeItemKind::MixedHerbGR => (100.0, false, false),
                RemakeItemKind::MixedHerbGB => (35.0, true, false),
                RemakeItemKind::MixedHerbGGG => (100.0, false, false),
                RemakeItemKind::MixedHerbGRB => (100.0, true, true),
                RemakeItemKind::FirstAidSpray => (100.0, false, false),
                _ => (0.0, false, false),
            };
            if heal_amt > 0.0
                && current_hp >= 99.5
                && (!cure_poison || !self.poisoned)
                && !def_boost
            {
                self.status_message = "Vitality is already Fine — no need to use this now.".into();
                return RemakeInventoryAction::None;
            }
            if cure_poison && heal_amt == 0.0 && !self.poisoned {
                self.status_message = "You are not poisoned.".into();
                return RemakeInventoryAction::None;
            }
            let new_hp = (current_hp + heal_amt).clamp(0.0, 100.0);
            if cure_poison {
                self.poisoned = false;
            }
            if def_boost {
                self.defense_boost_timer = 45.0;
            }
            self.slots[slot_idx] = None;
            self.status_message = format!(
                "Used {}. Vitality: {:.0}%.",
                item.kind.display_name(),
                new_hp
            );
            return RemakeInventoryAction::Healed {
                new_hp,
                cured_poison: cure_poison,
                defense_boost: def_boost,
            };
        }

        match item.kind {
            RemakeItemKind::RedHerb => {
                self.status_message =
                    "Cannot use Red Herb alone. Combine it with a Green Herb!".into();
            }
            RemakeItemKind::HandgunAmmo => {
                self.status_message = "Combine Handgun Magazine with the Handgun to reload.".into();
            }
            RemakeItemKind::InkRibbon => {
                self.status_message =
                    "Use Ink Ribbon at the Hallway Typewriter to save progress.".into();
                return RemakeInventoryAction::SavedGame;
            }
            RemakeItemKind::MansionKey => {
                self.status_message =
                    "Use the Sword Key near a locked Spencer Mansion door.".into();
            }
            _ => {}
        }
        RemakeInventoryAction::None
    }

    /// Combines `src` and `dst` slots (Herbs, Handgun Reload, or Swap positions).
    pub fn combine_slots(&mut self, src: usize, dst: usize) -> RemakeInventoryAction {
        self.combine_source = None;
        if src == dst || src >= 8 || dst >= 8 {
            return RemakeInventoryAction::None;
        }
        let Some(a) = self.slots[src].clone() else {
            return RemakeInventoryAction::None;
        };
        let Some(b) = self.slots[dst].clone() else {
            // Move item into empty slot
            self.slots[dst] = self.slots[src].take();
            self.remap_equipped_after_move(src, dst);
            self.selected_slot = dst;
            self.status_message = format!("Moved {}.", a.kind.display_name());
            return RemakeInventoryAction::None;
        };

        // 1. Herb combination
        if let Some(mixed) = Self::herb_combination(a.kind, b.kind) {
            self.slots[src] = None;
            self.slots[dst] = Some(InventoryItem::new(mixed, 1));
            self.selected_slot = dst;
            self.status_message = format!(
                "Combined {} + {} -> {}!",
                a.kind.display_name(),
                b.kind.display_name(),
                mixed.display_name()
            );
            return RemakeInventoryAction::None;
        }

        // 2. Handgun + HandgunAmmo reload
        let reload_pair = match (a.kind, b.kind) {
            (RemakeItemKind::Handgun, RemakeItemKind::HandgunAmmo) => Some((src, dst)),
            (RemakeItemKind::HandgunAmmo, RemakeItemKind::Handgun) => Some((dst, src)),
            _ => None,
        };
        if let Some((gun_idx, ammo_idx)) = reload_pair {
            let gun_qty = self.slots[gun_idx]
                .as_ref()
                .map(|g| g.quantity)
                .unwrap_or(0);
            let ammo_qty = self.slots[ammo_idx]
                .as_ref()
                .map(|m| m.quantity)
                .unwrap_or(0);
            let needed = Self::HANDGUN_MAX_MAG.saturating_sub(gun_qty);
            if needed == 0 {
                self.status_message = "Handgun magazine is already full (15/15).".into();
                return RemakeInventoryAction::None;
            }
            let loaded = needed.min(ammo_qty);
            let new_gun_qty = gun_qty + loaded;
            let rem_ammo = ammo_qty - loaded;
            if let Some(g) = self.slots[gun_idx].as_mut() {
                g.quantity = new_gun_qty;
            }
            if rem_ammo == 0 {
                self.slots[ammo_idx] = None;
            } else if let Some(m) = self.slots[ammo_idx].as_mut() {
                m.quantity = rem_ammo;
            }
            self.selected_slot = gun_idx;
            self.status_message = format!(
                "Reloaded Handgun (+{} rounds -> {}/15).",
                loaded, new_gun_qty
            );
            return RemakeInventoryAction::Reloaded {
                new_ammo: new_gun_qty,
            };
        }

        // 3. Fallback: Swap slots cleanly (REmake inventory organization)
        self.slots.swap(src, dst);
        self.remap_equipped_after_swap(src, dst);
        self.selected_slot = dst;
        self.status_message = format!(
            "Swapped {} and {}.",
            a.kind.display_name(),
            b.kind.display_name()
        );
        RemakeInventoryAction::None
    }

    pub fn check_examine(&mut self, slot_idx: usize) {
        self.combine_source = None;
        if let Some(item) = self.slots.get_mut(slot_idx).and_then(|s| s.as_mut()) {
            item.examined = true;
            self.examining_slot = Some(slot_idx);
            self.status_message = item.kind.examine_secret().into();
        }
    }

    pub fn discard_slot(&mut self, slot_idx: usize) {
        self.combine_source = None;
        self.examining_slot = None;
        let Some(item) = self.slots.get(slot_idx).and_then(|s| s.as_ref()) else {
            return;
        };
        if item.kind.is_key_item() || item.kind.is_weapon() {
            self.status_message = format!("Cannot discard {}!", item.kind.display_name());
            return;
        }
        let name = item.kind.display_name();
        self.slots[slot_idx] = None;
        if self.equipped_defensive_slot == Some(slot_idx) {
            self.equipped_defensive_slot = None;
        }
        self.status_message = format!("Discarded {}.", name);
    }

    /// Attempts to consume an equipped Defensive Item (Dagger / Flash Grenade) when a Zombie attacks!
    pub fn trigger_defensive_counter(&mut self) -> Option<RemakeItemKind> {
        if !self.auto_defense {
            return None;
        }
        let idx = self.equipped_defensive_slot?;
        let kind = {
            let item = self.slots[idx].as_mut()?;
            if !item.kind.is_defensive() || item.quantity == 0 {
                return None;
            }
            item.quantity -= 1;
            let k = item.kind;
            if item.quantity == 0 {
                self.slots[idx] = None;
                self.equipped_defensive_slot = None;
            }
            k
        };
        self.status_message = format!("Defensive Counter! Used {}.", kind.display_name());
        Some(kind)
    }

    fn remap_equipped_after_move(&mut self, from: usize, to: usize) {
        if self.equipped_weapon_slot == Some(from) {
            self.equipped_weapon_slot = Some(to);
        }
        if self.equipped_defensive_slot == Some(from) {
            self.equipped_defensive_slot = Some(to);
        }
    }

    fn remap_equipped_after_swap(&mut self, a: usize, b: usize) {
        if self.equipped_weapon_slot == Some(a) {
            self.equipped_weapon_slot = Some(b);
        } else if self.equipped_weapon_slot == Some(b) {
            self.equipped_weapon_slot = Some(a);
        }
        if self.equipped_defensive_slot == Some(a) {
            self.equipped_defensive_slot = Some(b);
        } else if self.equipped_defensive_slot == Some(b) {
            self.equipped_defensive_slot = Some(a);
        }
    }
}
