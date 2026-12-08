//! Generic Data-Driven Action RPG Combat Runtime, 4-Hit Melee Weapon Combo, Sweep Hitboxes,
//! Weapon Ribbon Trail, World-Space Pooled Floating Combat Text, Combo Style Rank UI,
//! Compact MMORPG Action Bar (46x46 px + Radial Cooldown + Tooltips), Overhead Enemy HUD,
//! and Urban Radar Minimap (`engine_editor::action_rpg_pie`).
//!
//! 100% game-agnostic: activates automatically for any project shipping `Content/Data/abilities.json`.

use engine_core::camera::Camera;
use engine_gameplay::action_combat::{
    evaluate_attack_hits, AttackData, CharacterProgression, CinematicAbilityState, ComboTracker,
    StyleRank, TargetingSystem,
};
use glam::{Quat, Vec3, Vec4};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// Visual category for World-Space Floating Combat Text palette.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CombatTextKind {
    Normal,
    Heavy,
    Critical,
    Energy,
    Heal,
    EnergyGain,
    Blocked,
}

impl CombatTextKind {
    pub fn color(self) -> egui::Color32 {
        match self {
            Self::Normal => egui::Color32::WHITE,
            Self::Heavy => egui::Color32::from_rgb(255, 162, 52),
            Self::Critical => egui::Color32::from_rgb(255, 232, 48),
            Self::Energy => egui::Color32::from_rgb(198, 108, 255),
            Self::Heal => egui::Color32::from_rgb(82, 255, 138),
            Self::EnergyGain => egui::Color32::from_rgb(56, 232, 255),
            Self::Blocked => egui::Color32::from_rgb(172, 178, 194),
        }
    }
}

#[derive(Debug, Clone)]
pub struct FloatingCombatText {
    pub active: bool,
    pub text: String,
    pub world_pos: Vec3,
    pub vel: Vec3,
    pub age_s: f32,
    pub duration_s: f32,
    pub kind: CombatTextKind,
    pub scale_mult: f32,
}

impl Default for FloatingCombatText {
    fn default() -> Self {
        Self {
            active: false,
            text: String::new(),
            world_pos: Vec3::ZERO,
            vel: Vec3::ZERO,
            age_s: 0.0,
            duration_s: 1.0,
            kind: CombatTextKind::Normal,
            scale_mult: 1.0,
        }
    }
}

/// 3D Weapon Ribbon Trail sample captured strictly during active swing/skill windows.
#[derive(Debug, Clone, Copy)]
pub struct WeaponTrailSample {
    pub base: Vec3,
    pub tip: Vec3,
    pub age_s: f32,
    pub max_age_s: f32,
    pub color: [f32; 3],
}

/// 4-Hit LMB Melee Weapon Combo State Machine with input buffering, active-frame sweep window,
/// duplicate-hit prevention (`attack_instance_id`) and smooth socket/stance interpolation.
#[derive(Debug, Clone, Default)]
pub struct MeleeComboState {
    /// 0 = idle/sheathed, 1..=4 = active combo step (1: Right Slash, 2: Left Backhand, 3: Overhead Slam, 4: 360 Finisher)
    pub step: u8,
    pub elapsed_s: f32,
    pub duration_s: f32,
    pub active_start_s: f32,
    pub active_end_s: f32,
    pub combo_window_s: f32,
    pub buffered_next: bool,
    pub attack_instance_id: u64,
    pub hit_enemies_this_swing: HashSet<u64>,
    pub prev_weapon_tip: Option<Vec3>,
    pub combat_stance_timer_s: f32,
    pub current_weapon_pos: Vec3,
    pub current_weapon_rot: Quat,
    pub initialized_weapon_pose: bool,
    pub hitstop_remaining_s: f32,
    pub debug_draw_hitbox: bool,
}

impl MeleeComboState {
    pub fn step_spec(step: u8) -> (&'static str, f32, f32, f32, f32, f32, [f32; 3]) {
        // (name, duration, active_start, active_end, base_damage, crit_chance, trail_rgb)
        match step {
            1 => ("Fendente Destro", 0.34, 0.08, 0.22, 24.0, 0.16, [0.92, 0.88, 1.0]),
            2 => ("Rovescio Sinistro", 0.36, 0.09, 0.24, 28.0, 0.18, [0.85, 0.65, 1.0]),
            3 => ("Fendente Verticale", 0.44, 0.12, 0.29, 42.0, 0.24, [0.68, 0.22, 1.0]),
            _ => ("Vortice Metal", 0.56, 0.14, 0.40, 64.0, 0.36, [1.0, 0.16, 0.72]),
        }
    }

    pub fn is_swinging(&self) -> bool {
        self.step > 0 && self.elapsed_s < self.duration_s
    }

    pub fn is_hitbox_active(&self) -> bool {
        self.step > 0 && self.elapsed_s >= self.active_start_s && self.elapsed_s <= self.active_end_s
    }

    /// Triggers or buffers the next hit of the 4-hit melee combo. Returns `Some(step)` if a new swing started.
    pub fn request_attack(&mut self) -> Option<u8> {
        if self.is_swinging() {
            if self.elapsed_s >= self.active_start_s * 0.75 {
                self.buffered_next = true;
            }
            return None;
        }
        let next_step = if self.combo_window_s > 0.0 && self.step > 0 && self.step < 4 {
            self.step + 1
        } else {
            1
        };
        self.start_step(next_step);
        Some(next_step)
    }

    pub fn start_step(&mut self, step: u8) {
        let (_, dur, a0, a1, _, _, _) = Self::step_spec(step);
        self.step = step;
        self.elapsed_s = 0.0;
        self.duration_s = dur;
        self.active_start_s = a0;
        self.active_end_s = a1;
        self.combo_window_s = 1.05;
        self.buffered_next = false;
        self.attack_instance_id = self.attack_instance_id.wrapping_add(1);
        self.hit_enemies_this_swing.clear();
        self.prev_weapon_tip = None;
        self.combat_stance_timer_s = 4.5;
    }

    pub fn tick(&mut self, dt: f32) -> Option<u8> {
        if self.hitstop_remaining_s > 0.0 {
            self.hitstop_remaining_s = (self.hitstop_remaining_s - dt).max(0.0);
        }
        self.combat_stance_timer_s = (self.combat_stance_timer_s - dt).max(0.0);
        if self.is_swinging() {
            self.elapsed_s += dt;
            if self.elapsed_s >= self.duration_s {
                self.prev_weapon_tip = None;
                if self.buffered_next {
                    let next = if self.step < 4 { self.step + 1 } else { 1 };
                    self.start_step(next);
                    return Some(next);
                }
            }
        } else {
            self.combo_window_s = (self.combo_window_s - dt).max(0.0);
            if self.combo_window_s <= 0.0 {
                self.step = 0;
            }
        }
        None
    }
}

pub struct ActionRpgPieState {
    pub enabled: bool,
    pub project_title: String,
    pub protagonist_name: String,
    pub protagonist_subtitle: String,
    pub minimap_title: String,
    pub minimap_subtitle: String,
    pub quest_title: String,
    pub quest_objective: String,
    pub enemies_total: usize,
    pub enemies_defeated: usize,
    pub quest_completed: bool,
    pub abilities: Vec<AttackData>,
    pub cooldowns: HashMap<String, f32>,
    pub combo: ComboTracker,
    pub combo_total_damage: f32,
    pub combo_variety_score: f32,
    pub last_attack_tag: String,
    pub targeting: TargetingSystem,
    pub progression: CharacterProgression,
    pub cinematic: CinematicAbilityState,
    pub melee: MeleeComboState,
    pub minimap_roads: Vec<([f32; 2], [f32; 2])>,
    pub minimap_buildings: Vec<Vec<[f32; 2]>>,
    pub fct_pool: Vec<FloatingCombatText>,
    pub weapon_trail: Vec<WeaponTrailSample>,
    pub last_vfx_flash_s: f32,
    pub last_vfx_color: [f32; 3],
    pub guitar_entity_id: Option<engine_core::world::EntityId>,
    pub portrait_icon_path: Option<PathBuf>,
    pub skill_icon_paths: HashMap<String, PathBuf>,
    pub skill_sfx: HashMap<String, engine_audio::StereoBuffer>,
    pub ui_scale: f32,
    portrait_tex: Option<egui::TextureHandle>,
    skill_tex: HashMap<String, egui::TextureHandle>,
    icons_attempted: bool,
    key_was_down: [bool; 6],
    rng_seed: u64,
}

impl Default for ActionRpgPieState {
    fn default() -> Self {
        Self {
            enabled: false,
            project_title: String::new(),
            protagonist_name: String::new(),
            protagonist_subtitle: String::new(),
            minimap_title: String::new(),
            minimap_subtitle: String::new(),
            quest_title: String::new(),
            quest_objective: String::new(),
            enemies_total: 0,
            enemies_defeated: 0,
            quest_completed: false,
            abilities: Vec::new(),
            cooldowns: HashMap::new(),
            combo: ComboTracker::default(),
            combo_total_damage: 0.0,
            combo_variety_score: 0.0,
            last_attack_tag: String::new(),
            targeting: TargetingSystem::new(28.0),
            progression: CharacterProgression::default(),
            cinematic: CinematicAbilityState::default(),
            melee: MeleeComboState::default(),
            minimap_roads: Vec::new(),
            minimap_buildings: Vec::new(),
            fct_pool: vec![FloatingCombatText::default(); 48],
            weapon_trail: Vec::with_capacity(64),
            last_vfx_flash_s: 0.0,
            last_vfx_color: [0.65, 0.16, 1.0],
            guitar_entity_id: None,
            portrait_icon_path: None,
            skill_icon_paths: HashMap::new(),
            skill_sfx: HashMap::new(),
            ui_scale: 1.0,
            portrait_tex: None,
            skill_tex: HashMap::new(),
            icons_attempted: false,
            key_was_down: [false; 6],
            rng_seed: 0x1337_BEEF_CAFE_0042,
        }
    }
}

fn load_wav_stereo_buffer(path: &Path) -> Option<engine_audio::StereoBuffer> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }
    let channels = u16::from_le_bytes([bytes[22], bytes[23]]) as usize;
    let sr = u32::from_le_bytes([bytes[24], bytes[25], bytes[26], bytes[27]]);
    let mut off = 12usize;
    while off + 8 <= bytes.len() {
        let id = &bytes[off..off + 4];
        let sz = u32::from_le_bytes([bytes[off + 4], bytes[off + 5], bytes[off + 6], bytes[off + 7]]) as usize;
        off += 8;
        if id == b"data" {
            let end = (off + sz).min(bytes.len());
            let pcm = &bytes[off..end];
            let frame_bytes = (channels.max(1)) * 2;
            let n = pcm.len() / frame_bytes;
            let mut left = Vec::with_capacity(n);
            let mut right = Vec::with_capacity(n);
            for i in 0..n {
                let p = i * frame_bytes;
                let l = i16::from_le_bytes([pcm[p], pcm[p + 1]]) as f32 / 32768.0;
                let r = if channels >= 2 {
                    i16::from_le_bytes([pcm[p + 2], pcm[p + 3]]) as f32 / 32768.0
                } else {
                    l
                };
                left.push(l);
                right.push(r);
            }
            let peak_l = left.iter().fold(0.0_f32, |m, &s| m.max(s.abs()));
            let peak_r = right.iter().fold(0.0_f32, |m, &s| m.max(s.abs()));
            return Some(engine_audio::StereoBuffer { left, right, sample_rate: sr, peak_l, peak_r });
        }
        off += sz;
    }
    None
}

fn load_egui_icon_texture(ui_ctx: &egui::Context, key: &str, path: &Path) -> Option<egui::TextureHandle> {
    let img = image::open(path).ok()?;
    let small = img.resize_exact(128, 128, image::imageops::FilterType::Triangle).to_rgba8();
    let (w, h) = small.dimensions();
    let color_img = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], small.as_raw());
    Some(ui_ctx.load_texture(key, color_img, egui::TextureOptions::LINEAR))
}

fn project_world_to_viewport(world_pos: Vec3, camera: &Camera, vp: egui::Rect) -> Option<egui::Pos2> {
    let aspect = (vp.width() / vp.height().max(1.0)).max(0.01);
    let vp_mat = camera.projection_matrix_vulkan(aspect) * camera.view_matrix();
    let clip: Vec4 = vp_mat * world_pos.extend(1.0);
    if clip.w <= 0.05 {
        return None;
    }
    let ndc = clip.truncate() / clip.w;
    if ndc.z < 0.0 || ndc.z > 1.0 || ndc.x.abs() > 1.35 || ndc.y.abs() > 1.35 {
        return None;
    }
    let sx = vp.left() + (ndc.x * 0.5 + 0.5) * vp.width();
    let sy = vp.top() + (ndc.y * 0.5 + 0.5) * vp.height();
    Some(egui::pos2(sx, sy))
}

impl ActionRpgPieState {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn next_rand_01(&mut self) -> f32 {
        self.rng_seed = self.rng_seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.rng_seed >> 40) as f32) / ((1u64 << 24) as f32)
    }

    /// Spawns a pooled World-Space Floating Combat Text entry (zero per-hit heap allocations!).
    pub fn spawn_fct(&mut self, world_pos: Vec3, text: impl Into<String>, kind: CombatTextKind, scale_mult: f32) {
        let jitter_x = (self.next_rand_01() - 0.5) * 0.9;
        let jitter_z = (self.next_rand_01() - 0.5) * 0.9;
        let slot_idx = self
            .fct_pool
            .iter()
            .position(|f| !f.active)
            .unwrap_or_else(|| {
                self.fct_pool
                    .iter()
                    .enumerate()
                    .max_by(|a, b| a.1.age_s.partial_cmp(&b.1.age_s).unwrap_or(std::cmp::Ordering::Equal))
                    .map(|(i, _)| i)
                    .unwrap_or(0)
            });
        let slot = &mut self.fct_pool[slot_idx];
        slot.active = true;
        slot.text = text.into();
        slot.world_pos = world_pos + Vec3::new(jitter_x * 0.35, 0.25, jitter_z * 0.35);
        slot.vel = Vec3::new(jitter_x * 0.8, 1.85, jitter_z * 0.8);
        slot.age_s = 0.0;
        slot.duration_s = if kind == CombatTextKind::Critical { 1.35 } else { 1.05 };
        slot.kind = kind;
        slot.scale_mult = scale_mult;
    }

    pub fn record_combo_hit(&mut self, attack_tag: &str, actual_damage: f32) {
        if self.combo.hit_count == 0 {
            self.combo_total_damage = 0.0;
            self.combo_variety_score = 0.0;
        }
        self.combo.start_attack(attack_tag);
        self.combo.hit_count += 1;
        self.combo.decay_timer_s = 4.2;
        self.combo_total_damage += actual_damage;
        // Variety-aware Style Rank: repeating the exact same attack gives diminishing style points!
        let gain = if self.last_attack_tag == attack_tag { 0.35 } else { 1.25 };
        self.combo_variety_score = (self.combo_variety_score + gain).min(18.0);
        self.last_attack_tag = attack_tag.to_string();
    }

    pub fn style_rank_label(&self) -> (StyleRank, &'static str, egui::Color32) {
        let s = self.combo_variety_score;
        if s >= 14.0 {
            (StyleRank::SSS, "SSS — LEGENDARY METAL", egui::Color32::from_rgb(255, 38, 175))
        } else if s >= 11.0 {
            (StyleRank::SS, "SS — EXTREME METAL", egui::Color32::from_rgb(212, 58, 255))
        } else if s >= 8.0 {
            (StyleRank::S, "S — METAL", egui::Color32::from_rgb(255, 72, 92))
        } else if s >= 5.5 {
            (StyleRank::A, "A — SAVAGE", egui::Color32::from_rgb(255, 168, 42))
        } else if s >= 3.5 {
            (StyleRank::B, "B — BRUTAL", egui::Color32::from_rgb(0, 224, 255))
        } else if s >= 1.8 {
            (StyleRank::C, "C — HEAVY", egui::Color32::from_rgb(130, 235, 145))
        } else {
            (StyleRank::D, "D — WEAK", egui::Color32::from_rgb(185, 192, 210))
        }
    }

    pub fn load_from_project_dir(&mut self, project_dir: &Path, project_name: &str) {
        self.reset();
        let data_dir = project_dir.join("Content").join("Data");
        let ab_path = data_dir.join("abilities.json");
        if let Ok(txt) = std::fs::read_to_string(&ab_path) {
            if let Ok(list) = serde_json::from_str::<Vec<AttackData>>(&txt) {
                if !list.is_empty() {
                    self.abilities = list;
                    self.enabled = true;
                    self.project_title = project_name.to_string();
                }
            }
        }
        let protag_path = data_dir.join("protagonist.json");
        if let Ok(txt) = std::fs::read_to_string(&protag_path) {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&txt) {
                if let Some(n) = v["name"].as_str() { self.protagonist_name = n.into(); }
                if let Some(sub) = v["subtitle"].as_str() { self.protagonist_subtitle = sub.into(); }
                if let Some(mt) = v["minimap_title"].as_str() { self.minimap_title = mt.into(); }
                if let Some(ms) = v["minimap_subtitle"].as_str() { self.minimap_subtitle = ms.into(); }
                if let Some(rel) = v["portrait_icon"].as_str() {
                    let p = project_dir.join(rel);
                    if p.exists() { self.portrait_icon_path = Some(p); }
                }
                if let Some(icons) = v["skill_icons"].as_object() {
                    for (ab_id, val) in icons {
                        if let Some(rel) = val.as_str() {
                            let p = project_dir.join(rel);
                            if p.exists() { self.skill_icon_paths.insert(ab_id.clone(), p); }
                        }
                    }
                }
                if let Some(sfx_map) = v["skill_audio"].as_object() {
                    for (ab_id, val) in sfx_map {
                        if let Some(rel) = val.as_str() {
                            let p = project_dir.join(rel);
                            if let Some(buf) = load_wav_stereo_buffer(&p) {
                                self.skill_sfx.insert(ab_id.clone(), buf);
                            }
                        }
                    }
                }
                if let Some(max_hp) = v["starting_progression"]["max_hp"].as_f64() {
                    self.progression.max_hp = max_hp as f32;
                }
            }
        }
        if let Ok(entries) = std::fs::read_dir(&data_dir) {
            for e in entries.flatten() {
                let fname = e.file_name().to_string_lossy().to_string();
                if fname.starts_with("quest_") && fname.ends_with(".json") {
                    if let Ok(txt) = std::fs::read_to_string(e.path()) {
                        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&txt) {
                            self.quest_title = v["title"].as_str().unwrap_or("Missione Attiva").into();
                            self.quest_objective = v["objectives"][0]["desc"]
                                .as_str()
                                .unwrap_or("Sconfiggi i nemici nell'area")
                                .into();
                        }
                    }
                    break;
                }
            }
        }
    }

    fn ensure_icons_loaded(&mut self, ui_ctx: &egui::Context) {
        if self.icons_attempted {
            return;
        }
        self.icons_attempted = true;
        if let Some(ref p) = self.portrait_icon_path {
            self.portrait_tex = load_egui_icon_texture(ui_ctx, "action_rpg_portrait", p);
        }
        for (ab_id, p) in &self.skill_icon_paths {
            let key = format!("action_rpg_skill_{}", ab_id);
            if let Some(tex) = load_egui_icon_texture(ui_ctx, &key, p) {
                self.skill_tex.insert(ab_id.clone(), tex);
            }
        }
    }

    pub fn try_cast_ability(
        &mut self,
        slot_index: usize,
        player_pos: Vec3,
        player_fwd: Vec3,
        candidates: &[(u64, Vec3, bool)],
    ) -> Option<(AttackData, Vec<(u64, f32, Vec3)>)> {
        let ab = self.abilities.get(slot_index)?.clone();
        let cd = self.cooldowns.get(&ab.attack_id).copied().unwrap_or(0.0);
        if cd > 0.01 {
            self.spawn_fct(player_pos + Vec3::Y * 2.0, format!("Ricarica {:.1}s", cd), CombatTextKind::Blocked, 0.9);
            return None;
        }
        if self.progression.energy < ab.energy_cost {
            self.spawn_fct(player_pos + Vec3::Y * 2.0, "Furia insufficiente!", CombatTextKind::Blocked, 0.9);
            return None;
        }

        self.progression.energy = (self.progression.energy - ab.energy_cost).max(0.0);
        self.cooldowns.insert(ab.attack_id.clone(), ab.cooldown_s);
        let hits = evaluate_attack_hits(player_pos, player_fwd, &ab, &mut self.combo, candidates);
        if !hits.is_empty() {
            let sum_d: f32 = hits.iter().map(|(_, d, _)| *d).sum();
            self.record_combo_hit(&ab.attack_id, sum_d);
        }

        // Major skill presentation banner (ONLY for skills [1]..[4], never basic melee!)
        if slot_index >= 1 {
            let dur = if slot_index == 4 { 1.35 } else { 0.85 };
            let fov = ab.cinematic_fov_deg.unwrap_or(56.0);
            let ts = ab.cinematic_time_scale.unwrap_or(0.55);
            self.cinematic.trigger(&ab.display_name, dur, fov, ts, ab.hitstop_s);
        }
        self.melee.combat_stance_timer_s = 5.0;
        self.last_vfx_flash_s = if slot_index == 4 { 0.65 } else { 0.45 };
        self.last_vfx_color = match slot_index {
            1 => [0.08, 0.86, 1.0],
            2 => [1.0, 0.14, 0.42],
            3 => [0.62, 0.18, 1.0],
            4 => [0.95, 0.12, 0.85],
            _ => [0.20, 0.90, 1.0],
        };
        Some((ab, hits))
    }

    pub fn edge_trigger(&mut self, idx: usize, down: bool) -> bool {
        let was = self.key_was_down[idx];
        self.key_was_down[idx] = down;
        down && !was
    }

    pub fn tick_timers(&mut self, dt_s: f32) {
        self.combo.tick(dt_s);
        if self.combo.hit_count == 0 {
            self.combo_total_damage = 0.0;
            self.combo_variety_score = 0.0;
        }
        self.cinematic.tick(dt_s);
        self.progression.energy = (self.progression.energy + dt_s * 9.5).min(self.progression.max_energy);
        for v in self.cooldowns.values_mut() {
            *v = (*v - dt_s).max(0.0);
        }
        self.last_vfx_flash_s = (self.last_vfx_flash_s - dt_s).max(0.0);
        // Step pooled world-space Floating Combat Text
        for f in &mut self.fct_pool {
            if f.active {
                f.age_s += dt_s;
                f.world_pos += f.vel * dt_s;
                f.vel.y *= (1.0 - dt_s * 2.4).max(0.0);
                if f.age_s >= f.duration_s {
                    f.active = false;
                }
            }
        }
        // Step 3D weapon ribbon trail
        for tr in &mut self.weapon_trail {
            tr.age_s += dt_s;
        }
        self.weapon_trail.retain(|tr| tr.age_s < tr.max_age_s);
    }

    /// Draws the complete Stylized Anime Action HUD, 3D Weapon Ribbon Trail, Overhead Enemy Bars,
    /// World-Space Floating Combat Text, Combo Style Rank UI, Compact MMORPG Action Bar + Tooltips,
    /// and Urban Radar Minimap!
    #[allow(clippy::too_many_arguments)]
    pub fn draw_hud(
        &mut self,
        ui_ctx: &egui::Context,
        viewport_rect: egui::Rect,
        camera: &Camera,
        player_pos: Vec3,
        player_yaw: f32,
        player_hp: f32,
        enemies: &[(u64, String, Vec3, f32, f32, bool)],
        npcs: &[(String, Vec3)],
    ) {
        if !self.enabled || viewport_rect.width() < 240.0 || viewport_rect.height() < 180.0 {
            return;
        }
        self.ensure_icons_loaded(ui_ctx);

        let painter = ui_ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("action_rpg_anime_hud"),
        ));
        let vp = viewport_rect;
        let t_now = ui_ctx.input(|i| i.time) as f32;
        let pointer_pos = ui_ctx.input(|i| i.pointer.hover_pos());

        // 0a. Stylized 3D Weapon Ribbon Trail (projected live from actual Explorer guitar trajectory!)
        if self.weapon_trail.len() >= 2 {
            for win in self.weapon_trail.windows(2) {
                let (a, b) = (win[0], win[1]);
                if let (Some(ab), Some(at), Some(bb), Some(bt)) = (
                    project_world_to_viewport(a.base, camera, vp),
                    project_world_to_viewport(a.tip, camera, vp),
                    project_world_to_viewport(b.base, camera, vp),
                    project_world_to_viewport(b.tip, camera, vp),
                ) {
                    let fade = (1.0 - (a.age_s / a.max_age_s)).clamp(0.0, 1.0);
                    let col = egui::Color32::from_rgba_unmultiplied(
                        (a.color[0] * 255.0) as u8,
                        (a.color[1] * 255.0) as u8,
                        (a.color[2] * 255.0) as u8,
                        (fade * 175.0) as u8,
                    );
                    painter.add(egui::Shape::convex_polygon(vec![ab, at, bt, bb], col, egui::Stroke::NONE));
                    painter.line_segment(
                        [at, bt],
                        egui::Stroke::new(2.5_f32 * fade, egui::Color32::from_rgba_unmultiplied(255, 255, 255, (fade * 230.0) as u8)),
                    );
                }
            }
        }

        // 0b. Overhead 3D-Projected Enemy Health Bars (culled by distance < 32m!)
        for &(eid, ref ename, epos, ehp, emax, alive) in enemies {
            if !alive {
                continue;
            }
            let dist = epos.distance(player_pos);
            if dist > 32.0 {
                continue;
            }
            let is_boss = ename.to_lowercase().contains("boss") || ename.to_lowercase().contains("capo");
            let is_locked = self.targeting.locked_target == Some(eid);
            if let Some(sp) = project_world_to_viewport(epos + Vec3::Y * if is_boss { 2.35 } else { 2.05 }, camera, vp) {
                if !vp.contains(sp) {
                    continue;
                }
                let bw = if is_boss { 104.0 } else { 78.0 };
                let bar_r = egui::Rect::from_center_size(sp, egui::vec2(bw, 7.0));
                painter.rect_filled(bar_r.expand(1.5), egui::Rounding::same(2.0), egui::Color32::from_rgba_unmultiplied(10, 8, 20, 215));
                let frac = (ehp / emax.max(1.0)).clamp(0.0, 1.0);
                if frac > 0.005 {
                    painter.rect_filled(
                        egui::Rect::from_min_size(bar_r.min, egui::vec2(bw * frac, bar_r.height())),
                        egui::Rounding::same(1.5),
                        if is_boss { egui::Color32::from_rgb(255, 175, 38) } else { egui::Color32::from_rgb(245, 42, 92) },
                    );
                }
                if is_locked {
                    painter.rect_stroke(bar_r.expand(2.0), egui::Rounding::same(2.0), egui::Stroke::new(1.3_f32, egui::Color32::from_rgb(0, 238, 255)));
                }
                let tag = if is_boss { format!("★ {}", ename) } else { format!("Lv.1 {}", ename) };
                painter.text(
                    egui::pos2(sp.x, bar_r.top() - 4.0),
                    egui::Align2::CENTER_BOTTOM,
                    tag,
                    egui::FontId::proportional(9.5),
                    if is_boss { egui::Color32::from_rgb(255, 224, 110) } else { egui::Color32::from_rgb(240, 238, 248) },
                );
            }
        }

        // 0c. Pooled World-Space Floating Combat Text (real damage numbers projected from 3D impact!)
        for (idx, f) in self.fct_pool.iter().enumerate() {
            if !f.active {
                continue;
            }
            if let Some(mut sp) = project_world_to_viewport(f.world_pos, camera, vp) {
                // Mild deterministic vertical stagger to prevent overlapping numbers
                sp.y -= (idx % 3) as f32 * 5.0;
                let progress = (f.age_s / f.duration_s).clamp(0.0, 1.0);
                let pop = if progress < 0.14 { 1.38 - (progress / 0.14) * 0.38 } else { 1.0 };
                let alpha = ((1.0 - ((progress - 0.62) / 0.38).clamp(0.0, 1.0)) * 255.0) as u8;
                let base_col = f.kind.color();
                let col = egui::Color32::from_rgba_unmultiplied(base_col.r(), base_col.g(), base_col.b(), alpha);
                let shadow = egui::Color32::from_rgba_unmultiplied(8, 6, 16, alpha);
                let sz = (16.5 * f.scale_mult * pop).clamp(11.0, 30.0);
                painter.text(sp + egui::vec2(1.5, 1.5), egui::Align2::CENTER_CENTER, &f.text, egui::FontId::proportional(sz), shadow);
                painter.text(sp, egui::Align2::CENTER_CENTER, &f.text, egui::FontId::proportional(sz), col);
            }
        }

        // Subtle purple/magenta impact border flash on signature skills
        if self.last_vfx_flash_s > 0.01 {
            let a = ((self.last_vfx_flash_s / 0.55) * 120.0).clamp(0.0, 120.0) as u8;
            let col = egui::Color32::from_rgba_unmultiplied(
                (self.last_vfx_color[0] * 255.0) as u8,
                (self.last_vfx_color[1] * 255.0) as u8,
                (self.last_vfx_color[2] * 255.0) as u8,
                a,
            );
            painter.rect_stroke(vp.shrink(3.0), 0.0, egui::Stroke::new(5.0_f32, col));
        }

        // 1. TOP-LEFT: Protagonist Portrait, Name, Salute, Furia Metal & Livello
        let tl = vp.min + egui::vec2(16.0, 56.0);
        let card = egui::Rect::from_min_size(tl, egui::vec2(336.0, 92.0));
        painter.rect_filled(card, egui::Rounding::same(8.0), egui::Color32::from_rgba_unmultiplied(11, 9, 22, 232));
        painter.rect_stroke(card, egui::Rounding::same(8.0), egui::Stroke::new(1.6_f32, egui::Color32::from_rgb(154, 48, 255)));

        let port_r = egui::Rect::from_min_size(tl + egui::vec2(10.0, 10.0), egui::vec2(72.0, 72.0));
        painter.rect_filled(port_r, egui::Rounding::same(6.0), egui::Color32::from_rgb(28, 14, 48));
        if let Some(ref tex) = self.portrait_tex {
            painter.image(tex.id(), port_r.shrink(1.5), egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
        }
        painter.rect_stroke(port_r, egui::Rounding::same(6.0), egui::Stroke::new(1.8_f32, egui::Color32::from_rgb(255, 38, 132)));
        let lvl_pill = egui::Rect::from_min_size(egui::pos2(port_r.left() + 4.0, port_r.bottom() - 15.0), egui::vec2(port_r.width() - 8.0, 16.0));
        painter.rect_filled(lvl_pill, egui::Rounding::same(3.5), egui::Color32::from_rgb(138, 28, 230));
        painter.text(lvl_pill.center(), egui::Align2::CENTER_CENTER, format!("LIV.{} • {} ESP", self.progression.level, self.progression.xp), egui::FontId::proportional(8.8), egui::Color32::WHITE);

        let p_name = if self.protagonist_name.is_empty() { "Protagonista" } else { &self.protagonist_name };
        painter.text(tl + egui::vec2(90.0, 9.0), egui::Align2::LEFT_TOP, p_name, egui::FontId::proportional(13.0), egui::Color32::WHITE);

        let hp_frac = (player_hp / self.progression.max_hp.max(1.0)).clamp(0.0, 1.0);
        let hp_bg = egui::Rect::from_min_size(tl + egui::vec2(90.0, 29.0), egui::vec2(234.0, 19.0));
        painter.rect_filled(hp_bg, egui::Rounding::same(4.0), egui::Color32::from_rgb(38, 12, 22));
        if hp_frac > 0.005 {
            painter.rect_filled(egui::Rect::from_min_size(hp_bg.min, egui::vec2(hp_bg.width() * hp_frac, hp_bg.height())), egui::Rounding::same(4.0), egui::Color32::from_rgb(232, 28, 62));
        }
        painter.rect_stroke(hp_bg, egui::Rounding::same(4.0), egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(255, 90, 120)));
        painter.text(hp_bg.center(), egui::Align2::CENTER_CENTER, format!("SALUTE   {:.0} / {:.0}", player_hp.max(0.0), self.progression.max_hp), egui::FontId::proportional(10.8), egui::Color32::WHITE);

        let en_frac = (self.progression.energy / self.progression.max_energy.max(1.0)).clamp(0.0, 1.0);
        let en_bg = egui::Rect::from_min_size(tl + egui::vec2(90.0, 53.0), egui::vec2(234.0, 14.0));
        painter.rect_filled(en_bg, egui::Rounding::same(3.0), egui::Color32::from_rgb(22, 12, 44));
        if en_frac > 0.005 {
            painter.rect_filled(egui::Rect::from_min_size(en_bg.min, egui::vec2(en_bg.width() * en_frac, en_bg.height())), egui::Rounding::same(3.0), egui::Color32::from_rgb(154, 44, 255));
        }
        painter.rect_stroke(en_bg, egui::Rounding::same(3.0), egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(186, 108, 255)));
        painter.text(en_bg.center(), egui::Align2::CENTER_CENTER, format!("FURIA METAL   {:.0}%", en_frac * 100.0), egui::FontId::proportional(9.2), egui::Color32::WHITE);
        painter.text(tl + egui::vec2(90.0, 73.0), egui::Align2::LEFT_TOP, "WASD Muovi • Click Chitarra (4-Hit) • 1-4 Skill • F Aggancia", egui::FontId::proportional(8.8), egui::Color32::from_rgb(180, 190, 215));

        // 2. TOP-CENTER: Dedicated Boss / Locked Target Bar
        let focused = self
            .targeting
            .locked_target
            .and_then(|tid| enemies.iter().find(|e| e.0 == tid && e.5))
            .or_else(|| enemies.iter().find(|e| e.5 && (e.1.to_lowercase().contains("boss") || e.1.to_lowercase().contains("capo"))))
            .or_else(|| enemies.iter().find(|e| e.5));
        if let Some((_, ename, _, ehp, emax, _)) = focused {
            let is_boss = ename.to_lowercase().contains("boss") || ename.to_lowercase().contains("capo");
            let bw = 330.0;
            let bx = vp.center().x - bw * 0.5;
            let by = vp.top() + 56.0;
            let accent = if is_boss { egui::Color32::from_rgb(255, 190, 40) } else { egui::Color32::from_rgb(255, 38, 138) };
            let bar_card = egui::Rect::from_min_size(egui::pos2(bx - 10.0, by - 4.0), egui::vec2(bw + 20.0, 44.0));
            painter.rect_filled(bar_card, egui::Rounding::same(6.0), egui::Color32::from_rgba_unmultiplied(15, 9, 25, 228));
            painter.rect_stroke(bar_card, egui::Rounding::same(6.0), egui::Stroke::new(1.5_f32, accent));
            painter.text(egui::pos2(bx, by + 2.0), egui::Align2::LEFT_TOP, if is_boss { format!("★ {}", ename) } else { format!("BERSAGLIO: {}", ename) }, egui::FontId::proportional(11.2), if is_boss { egui::Color32::from_rgb(255, 225, 115) } else { egui::Color32::from_rgb(255, 195, 232) });
            painter.text(egui::pos2(bx + bw, by + 2.0), egui::Align2::RIGHT_TOP, format!("{:.0} / {:.0}", ehp.max(0.0), emax), egui::FontId::proportional(10.2), egui::Color32::from_rgb(215, 210, 230));
            let e_bg = egui::Rect::from_min_size(egui::pos2(bx, by + 21.0), egui::vec2(bw, 12.0));
            painter.rect_filled(e_bg, egui::Rounding::same(3.0), egui::Color32::from_rgb(44, 14, 28));
            let frac = (*ehp / (*emax).max(1.0)).clamp(0.0, 1.0);
            if frac > 0.005 {
                painter.rect_filled(egui::Rect::from_min_size(e_bg.min, egui::vec2(bw * frac, 12.0)), egui::Rounding::same(3.0), egui::Color32::from_rgb(255, 42, 128));
            }
        }

        // 3. TOP-RIGHT: Missione Attiva + Non-Invasive Stylized Combo UI (`D..SSS Legendary Metal`)
        let q_w = 256.0;
        let tr = egui::pos2(vp.right() - q_w - 16.0, vp.top() + 56.0);
        let q_card = egui::Rect::from_min_size(tr, egui::vec2(q_w, 68.0));
        painter.rect_filled(q_card, egui::Rounding::same(7.0), egui::Color32::from_rgba_unmultiplied(11, 11, 24, 228));
        painter.rect_stroke(q_card, egui::Rounding::same(7.0), egui::Stroke::new(1.4_f32, egui::Color32::from_rgb(0, 220, 255)));
        painter.text(tr + egui::vec2(10.0, 6.0), egui::Align2::LEFT_TOP, "MISSIONE ATTIVA", egui::FontId::proportional(8.8), egui::Color32::from_rgb(130, 215, 255));
        painter.text(tr + egui::vec2(10.0, 18.0), egui::Align2::LEFT_TOP, if self.quest_title.is_empty() { "La Battaglia della Noce" } else { &self.quest_title }, egui::FontId::proportional(12.5), egui::Color32::WHITE);
        let total = self.enemies_total.max(1);
        painter.text(tr + egui::vec2(10.0, 36.0), egui::Align2::LEFT_TOP, if self.quest_completed { "COMPLETATA! (+250 ESP)".into() } else { format!("Truzzi sconfitti: {} / {}", self.enemies_defeated, total) }, egui::FontId::proportional(10.5), if self.quest_completed { egui::Color32::from_rgb(95, 255, 140) } else { egui::Color32::from_rgb(220, 228, 245) });
        let qp_bg = egui::Rect::from_min_size(tr + egui::vec2(10.0, 53.0), egui::vec2(q_w - 20.0, 6.0));
        painter.rect_filled(qp_bg, egui::Rounding::same(3.0), egui::Color32::from_rgb(22, 32, 52));
        let q_frac = (self.enemies_defeated as f32 / total as f32).clamp(0.0, 1.0);
        if q_frac > 0.005 {
            painter.rect_filled(egui::Rect::from_min_size(qp_bg.min, egui::vec2(qp_bg.width() * q_frac, qp_bg.height())), egui::Rounding::same(3.0), egui::Color32::from_rgb(0, 224, 255));
        }

        // Stylized Combo & Style Rank Panel (`D — WEAK` .. `SSS — LEGENDARY METAL`)
        if self.combo.hit_count > 0 {
            let (_, rank_lbl, rank_col) = self.style_rank_label();
            let c_rect = egui::Rect::from_min_size(egui::pos2(vp.right() - 226.0, tr.y + 78.0), egui::vec2(210.0, 64.0));
            painter.rect_filled(c_rect, egui::Rounding::same(6.0), egui::Color32::from_rgba_unmultiplied(16, 8, 28, 224));
            painter.rect_stroke(c_rect, egui::Rounding::same(6.0), egui::Stroke::new(1.6_f32, rank_col));
            painter.text(c_rect.min + egui::vec2(10.0, 6.0), egui::Align2::LEFT_TOP, format!("{} COLPI", self.combo.hit_count), egui::FontId::proportional(20.0), egui::Color32::WHITE);
            painter.text(egui::pos2(c_rect.right() - 10.0, c_rect.top() + 10.0), egui::Align2::RIGHT_TOP, format!("{:.0} DANNO", self.combo_total_damage), egui::FontId::proportional(10.5), egui::Color32::from_rgb(255, 210, 120));
            painter.text(c_rect.min + egui::vec2(10.0, 32.0), egui::Align2::LEFT_TOP, rank_lbl, egui::FontId::proportional(11.5), rank_col);
            let t_frac = (self.combo.decay_timer_s / 4.2).clamp(0.0, 1.0);
            let tb = egui::Rect::from_min_size(c_rect.min + egui::vec2(10.0, 52.0), egui::vec2(190.0, 5.0));
            painter.rect_filled(tb, egui::Rounding::same(2.0), egui::Color32::from_rgb(35, 24, 52));
            painter.rect_filled(egui::Rect::from_min_size(tb.min, egui::vec2(tb.width() * t_frac, 5.0)), egui::Rounding::same(2.0), rank_col);
        }

        // 4. BOTTOM-CENTER: Compact MMORPG Action Bar (46x46 px Square Slots + Radial Cooldown + Hover Tooltips!)
        let skill_slots: Vec<(usize, &AttackData)> = self.abilities.iter().enumerate().skip(1).take(4).collect();
        if !skill_slots.is_empty() {
            let icon_px = (46.0 * self.ui_scale).clamp(40.0, 54.0);
            let gap = 5.0;
            let n_slots = 1 + skill_slots.len(); // [LMB] Melee + [1..4] Skills
            let bar_w = n_slots as f32 * icon_px + (n_slots - 1) as f32 * gap + 16.0;
            let bar_h = icon_px + 14.0;
            let bar_rect = egui::Rect::from_min_size(
                egui::pos2(vp.center().x - bar_w * 0.5, vp.bottom() - bar_h - 12.0),
                egui::vec2(bar_w, bar_h),
            );
            painter.rect_filled(bar_rect, egui::Rounding::same(6.0), egui::Color32::from_rgba_unmultiplied(10, 8, 20, 236));
            painter.rect_stroke(bar_rect, egui::Rounding::same(6.0), egui::Stroke::new(1.5_f32, egui::Color32::from_rgb(138, 52, 235)));

            let mut hovered_tooltip: Option<(egui::Pos2, String, String, f32, f32, f32, String)> = None;

            // Slot 0: LMB 4-Hit Explorer Guitar Melee
            let s0 = egui::Rect::from_min_size(bar_rect.min + egui::vec2(8.0, 7.0), egui::vec2(icon_px, icon_px));
            let s0_hov = pointer_pos.map(|p| s0.contains(p)).unwrap_or(false);
            painter.rect_filled(s0, egui::Rounding::same(4.0), egui::Color32::from_rgb(20, 14, 34));
            if let Some(tex) = self.skill_tex.get("mvt.guitar_strike") {
                painter.image(tex.id(), s0.shrink(1.5), egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::from_rgb(215, 210, 235));
            }
            painter.rect_stroke(s0, egui::Rounding::same(4.0), egui::Stroke::new(if s0_hov { 2.0_f32 } else { 1.3_f32 }, egui::Color32::from_rgb(205, 195, 235)));
            painter.text(s0.min + egui::vec2(3.0, 2.0), egui::Align2::LEFT_TOP, "LMB", egui::FontId::proportional(8.2), egui::Color32::from_rgb(255, 228, 120));
            if self.melee.step > 0 {
                painter.text(s0.max - egui::vec2(3.0, 2.0), egui::Align2::RIGHT_BOTTOM, format!("{}/4", self.melee.step), egui::FontId::proportional(9.0), egui::Color32::from_rgb(0, 235, 255));
            }
            if s0_hov {
                hovered_tooltip = Some((s0.center_top(), "Combo Chitarra Explorer (4 Colpi)".into(), "Fendente Destro -> Rovescio -> Verticale -> Vortice Metal (Finisher critico)".into(), 24.0, 0.0, 0.0, "Click Sinistro / J".into()));
            }

            // Slots 1..4: Signature Skills (`[1]..[4]`) with radial cooldown sweep & tooltips
            for (vis_idx, (ab_idx, ab)) in skill_slots.iter().enumerate() {
                let x = bar_rect.left() + 8.0 + (vis_idx + 1) as f32 * (icon_px + gap);
                let sr = egui::Rect::from_min_size(egui::pos2(x, bar_rect.top() + 7.0), egui::vec2(icon_px, icon_px));
                let hov = pointer_pos.map(|p| sr.contains(p)).unwrap_or(false);
                let cd = self.cooldowns.get(&ab.attack_id).copied().unwrap_or(0.0);
                let enough_en = self.progression.energy >= ab.energy_cost;
                let ready = cd <= 0.01 && enough_en;
                let is_ult = *ab_idx == 4;
                let accent = match *ab_idx {
                    4 => egui::Color32::from_rgb(255, 42, 185),
                    3 => egui::Color32::from_rgb(168, 60, 255),
                    2 => egui::Color32::from_rgb(255, 58, 96),
                    _ => egui::Color32::from_rgb(0, 220, 255),
                };

                painter.rect_filled(sr, egui::Rounding::same(4.0), egui::Color32::from_rgb(18, 12, 32));
                if let Some(tex) = self.skill_tex.get(&ab.attack_id) {
                    let tint = if ready {
                        egui::Color32::WHITE
                    } else if !enough_en {
                        egui::Color32::from_rgba_unmultiplied(95, 95, 165, 210)
                    } else {
                        egui::Color32::from_rgba_unmultiplied(110, 110, 125, 200)
                    };
                    painter.image(tex.id(), sr.shrink(1.5), egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), tint);
                }

                // Radial/Pie Cooldown Sweep + Numeric Countdown
                if cd > 0.01 && ab.cooldown_s > 0.01 {
                    let frac = (cd / ab.cooldown_s).clamp(0.0, 1.0);
                    let steps = 16usize;
                    let mut pie = Vec::with_capacity(steps + 2);
                    let c = sr.center();
                    let rad = icon_px * 0.68;
                    pie.push(c);
                    let max_ang = frac * std::f32::consts::TAU;
                    for k in 0..=steps {
                        let a = -std::f32::consts::FRAC_PI_2 + (k as f32 / steps as f32) * max_ang;
                        pie.push(c + egui::vec2(a.cos() * rad, a.sin() * rad));
                    }
                    let cp = painter.with_clip_rect(sr);
                    cp.add(egui::Shape::convex_polygon(pie, egui::Color32::from_rgba_unmultiplied(6, 5, 16, 185), egui::Stroke::NONE));
                    painter.text(c, egui::Align2::CENTER_CENTER, format!("{:.1}", cd), egui::FontId::proportional(13.0), egui::Color32::from_rgb(255, 224, 115));
                }

                let border_w = if hov { 2.2_f32 } else if is_ult && ready { 2.0_f32 } else { 1.3_f32 };
                let border_col = if ready {
                    if is_ult {
                        let p = 0.72 + 0.28 * (t_now * 5.0).sin();
                        egui::Color32::from_rgb((255.0 * p) as u8, 52, (210.0 * p) as u8)
                    } else {
                        accent
                    }
                } else {
                    egui::Color32::from_rgb(72, 72, 92)
                };
                painter.rect_stroke(sr, egui::Rounding::same(4.0), egui::Stroke::new(border_w, border_col));

                // Compact keybind badge
                painter.text(sr.min + egui::vec2(3.5, 2.0), egui::Align2::LEFT_TOP, format!("{}", vis_idx + 1), egui::FontId::proportional(9.5), egui::Color32::WHITE);
                painter.text(sr.max - egui::vec2(3.0, 1.5), egui::Align2::RIGHT_BOTTOM, format!("{:.0}", ab.energy_cost), egui::FontId::proportional(8.2), if enough_en { egui::Color32::from_rgb(190, 145, 255) } else { egui::Color32::from_rgb(255, 85, 110) });

                if hov {
                    hovered_tooltip = Some((
                        sr.center_top(),
                        ab.display_name.clone(),
                        format!("Abilità Metal • Impatto {:.0} • Raggio/Arco attivo", ab.base_damage),
                        ab.base_damage,
                        ab.energy_cost,
                        ab.cooldown_s,
                        format!("Tasto {}", vis_idx + 1),
                    ));
                }
            }

            // Dynamic Ability Tooltip directly from AttackData on hover!
            if let Some((anchor, title, desc, dmg, en, cd_s, key)) = hovered_tooltip {
                let tw = 248.0;
                let th = 78.0;
                let tr_box = egui::Rect::from_min_size(
                    egui::pos2((anchor.x - tw * 0.5).clamp(vp.left() + 8.0, vp.right() - tw - 8.0), anchor.y - th - 10.0),
                    egui::vec2(tw, th),
                );
                painter.rect_filled(tr_box, egui::Rounding::same(6.0), egui::Color32::from_rgba_unmultiplied(12, 9, 24, 246));
                painter.rect_stroke(tr_box, egui::Rounding::same(6.0), egui::Stroke::new(1.5_f32, egui::Color32::from_rgb(176, 72, 255)));
                painter.text(tr_box.min + egui::vec2(8.0, 6.0), egui::Align2::LEFT_TOP, title, egui::FontId::proportional(11.8), egui::Color32::WHITE);
                painter.text(egui::pos2(tr_box.right() - 8.0, tr_box.top() + 7.0), egui::Align2::RIGHT_TOP, key, egui::FontId::proportional(9.5), egui::Color32::from_rgb(255, 220, 110));
                painter.text(tr_box.min + egui::vec2(8.0, 24.0), egui::Align2::LEFT_TOP, desc, egui::FontId::proportional(9.2), egui::Color32::from_rgb(185, 195, 220));
                painter.text(tr_box.min + egui::vec2(8.0, 56.0), egui::Align2::LEFT_TOP, format!("DANNO {:.0}  •  FURIA {:.0}  •  CD {:.1}s", dmg, en, cd_s), egui::FontId::proportional(9.5), egui::Color32::from_rgb(0, 228, 255));
            }
        }

        // 5. BOTTOM-RIGHT: Urban Radar Minimap (Real Buildings + Streets + Compass + FOV Cone)
        let mm_w = 180.0;
        let mm_h = 198.0;
        let mm_panel = egui::Rect::from_min_size(
            egui::pos2(vp.right() - mm_w - 16.0, vp.bottom() - mm_h - 12.0),
            egui::vec2(mm_w, mm_h),
        );
        painter.rect_filled(mm_panel, egui::Rounding::same(10.0), egui::Color32::from_rgba_unmultiplied(10, 10, 22, 236));
        painter.rect_stroke(mm_panel, egui::Rounding::same(10.0), egui::Stroke::new(1.6_f32, egui::Color32::from_rgb(154, 48, 255)));
        let map_title = if self.minimap_title.is_empty() { "PIAZZA NOCE — PALERMO" } else { &self.minimap_title };
        painter.text(egui::pos2(mm_panel.center().x, mm_panel.top() + 6.0), egui::Align2::CENTER_TOP, map_title, egui::FontId::proportional(9.8), egui::Color32::from_rgb(225, 225, 245));

        let radar_r = 71.0_f32;
        let mm_c = egui::pos2(mm_panel.center().x, mm_panel.top() + 23.0 + radar_r);
        let clip_rect = egui::Rect::from_center_size(mm_c, egui::vec2(radar_r * 2.0, radar_r * 2.0));
        let map_painter = painter.with_clip_rect(clip_rect);
        map_painter.circle_filled(mm_c, radar_r, egui::Color32::from_rgb(14, 15, 30));
        for frac in [0.33_f32, 0.66_f32] {
            map_painter.circle_stroke(mm_c, radar_r * frac, egui::Stroke::new(0.7_f32, egui::Color32::from_rgba_unmultiplied(85, 95, 145, 70)));
        }
        let zoom_m = 72.0_f32;
        let to_mm = |wx: f32, wz: f32| -> egui::Pos2 {
            let rx = (wx - player_pos.x) / zoom_m;
            let rz = -(wz - player_pos.z) / zoom_m;
            egui::pos2(mm_c.x + rx * radar_r, mm_c.y + rz * radar_r)
        };
        let b_fill = egui::Color32::from_rgba_unmultiplied(44, 46, 78, 215);
        let b_stroke = egui::Stroke::new(0.8_f32, egui::Color32::from_rgb(92, 98, 146));
        for poly in &self.minimap_buildings {
            if poly.len() < 3 { continue; }
            let pts: Vec<egui::Pos2> = poly.iter().map(|p| to_mm(p[0], p[1])).collect();
            if pts.iter().any(|p| p.distance(mm_c) <= radar_r + 14.0) {
                map_painter.add(egui::Shape::convex_polygon(pts, b_fill, b_stroke));
            }
        }
        let road_outer = egui::Stroke::new(5.0_f32, egui::Color32::from_rgb(30, 32, 54));
        let road_inner = egui::Stroke::new(2.8_f32, egui::Color32::from_rgb(104, 114, 158));
        for &(a, b) in &self.minimap_roads {
            let (pa, pb) = (to_mm(a[0], a[1]), to_mm(b[0], b[1]));
            if pa.distance(mm_c) <= radar_r + 24.0 || pb.distance(mm_c) <= radar_r + 24.0 {
                map_painter.line_segment([pa, pb], road_outer);
                map_painter.line_segment([pa, pb], road_inner);
            }
        }
        let cone_len = 26.0_f32;
        let c_left = mm_c + egui::vec2((player_yaw - 0.44).sin(), -(player_yaw - 0.44).cos()) * cone_len;
        let c_right = mm_c + egui::vec2((player_yaw + 0.44).sin(), -(player_yaw + 0.44).cos()) * cone_len;
        map_painter.add(egui::Shape::convex_polygon(vec![mm_c, c_left, c_right], egui::Color32::from_rgba_unmultiplied(0, 224, 255, 42), egui::Stroke::NONE));

        for (_, npos) in npcs {
            let p = to_mm(npos.x, npos.z);
            if p.distance(mm_c) <= radar_r - 4.0 { map_painter.circle_filled(p, 3.2, egui::Color32::from_rgb(0, 230, 255)); }
        }
        for (eid, ename, epos, _, _, alive) in enemies {
            if !alive { continue; }
            let mut p = to_mm(epos.x, epos.z);
            let off = p - mm_c;
            if off.length() > radar_r - 6.0 { p = mm_c + off.normalized() * (radar_r - 6.0); }
            let is_boss = ename.to_lowercase().contains("boss") || ename.to_lowercase().contains("capo");
            if self.targeting.locked_target == Some(*eid) {
                let pr = 6.2 + 2.0 * (t_now * 6.0).sin().abs();
                map_painter.circle_stroke(p, pr, egui::Stroke::new(1.4_f32, egui::Color32::from_rgb(0, 240, 255)));
            }
            if is_boss {
                let d = 5.2_f32;
                map_painter.add(egui::Shape::convex_polygon(vec![p + egui::vec2(0.0, -d), p + egui::vec2(d, 0.0), p + egui::vec2(0.0, d), p + egui::vec2(-d, 0.0)], egui::Color32::from_rgb(255, 30, 155), egui::Stroke::new(1.2_f32, egui::Color32::from_rgb(255, 225, 90))));
            } else {
                map_painter.circle_filled(p, 3.6, egui::Color32::from_rgb(255, 52, 68));
            }
        }
        let p_dir = egui::vec2(player_yaw.sin(), -player_yaw.cos());
        let p_perp = egui::vec2(-p_dir.y, p_dir.x);
        map_painter.add(egui::Shape::convex_polygon(vec![mm_c + p_dir * 7.0, mm_c - p_dir * 4.2 + p_perp * 4.8, mm_c - p_dir * 4.2 - p_perp * 4.8], egui::Color32::from_rgb(255, 225, 65), egui::Stroke::new(1.1_f32, egui::Color32::from_rgb(18, 12, 28))));

        painter.circle_stroke(mm_c, radar_r, egui::Stroke::new(1.8_f32, egui::Color32::from_rgb(154, 48, 255)));
        let n_pos = egui::pos2(mm_c.x, mm_c.y - radar_r);
        painter.circle_filled(n_pos, 7.0, egui::Color32::from_rgb(230, 32, 68));
        painter.text(n_pos, egui::Align2::CENTER_CENTER, "N", egui::FontId::proportional(9.0), egui::Color32::WHITE);
        for (lbl, off) in [("S", egui::vec2(0.0, radar_r)), ("E", egui::vec2(radar_r, 0.0)), ("O", egui::vec2(-radar_r, 0.0))] {
            let pos = mm_c + off;
            painter.circle_filled(pos, 5.8, egui::Color32::from_rgb(26, 22, 46));
            painter.text(pos, egui::Align2::CENTER_CENTER, lbl, egui::FontId::proportional(8.2), egui::Color32::from_rgb(190, 198, 230));
        }
        if !self.minimap_subtitle.is_empty() {
            painter.text(egui::pos2(mm_panel.center().x, mm_panel.bottom() - 7.0), egui::Align2::CENTER_BOTTOM, &self.minimap_subtitle, egui::FontId::proportional(8.8), egui::Color32::from_rgb(150, 210, 255));
        }

        // 6. CENTER-SCREEN: Stylized Skill Presentation Banner (manga brushstroke accent for skills [1]..[4]!)
        if self.cinematic.active {
            let ban = egui::Rect::from_center_size(egui::pos2(vp.center().x, vp.top() + vp.height() * 0.22), egui::vec2(440.0, 50.0));
            painter.rect_filled(ban, egui::Rounding::same(4.0), egui::Color32::from_rgba_unmultiplied(20, 6, 42, 232));
            painter.rect_stroke(ban, egui::Rounding::same(4.0), egui::Stroke::new(2.4_f32, egui::Color32::from_rgb(255, 36, 175)));
            painter.text(ban.center(), egui::Align2::CENTER_CENTER, self.cinematic.ability_title.to_uppercase(), egui::FontId::proportional(22.0), egui::Color32::WHITE);
        }
    }
}
