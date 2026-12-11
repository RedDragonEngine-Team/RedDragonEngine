//! Reusable Survival Horror Opening Cutscene Controller (`horror_intro_cutscene.rs`).
//! Plays a cinematic wake-up-from-floor sequence after "Nuova Partita" & Loading Screen:
//! - Fade-in from black (0.0s .. 1.3s)
//! - Protagonist rises from the dark hotel floor (`RE_WakeUpFromFloor` 67-bone animation)
//! - Smooth cinematic letterbox camera sweep from floor level to shoulder height
//! - Timed dialogue subtitle ("Dove mi trovo?") with typewriter reveal
//! - Smooth cinematic fade to black (6.6s .. 8.0s) transitioning cleanly into playable control!

use egui::{Align2, Color32, FontId, Pos2, Rect, Rounding, Stroke, Vec2};
use glam::Vec3;

#[derive(Debug, Clone)]
pub struct HorrorIntroCutsceneState {
    pub active: bool,
    pub elapsed: f32,
    pub duration: f32,
    pub anchor_pos: Vec3,
    pub anchor_yaw: f32,
    pub speaker: String,
    pub dialogue_line: String,
    pub dialogue_start: f32,
    pub dialogue_end: f32,
    /// Brief fade-from-black right after cutscene ends so gameplay begins smoothly without pop.
    pub post_fade_alpha: f32,
    /// Tracks `cutscene_id`s already played in this PIE session so `play_once` never loops/replays.
    pub played_ids: std::collections::HashSet<String>,
}

impl Default for HorrorIntroCutsceneState {
    fn default() -> Self {
        Self {
            active: false,
            elapsed: 0.0,
            duration: 8.2,
            anchor_pos: Vec3::ZERO,
            anchor_yaw: 0.0,
            speaker: "PROTAGONISTA".into(),
            dialogue_line: "Dove mi trovo?".into(),
            dialogue_start: 4.1,
            dialogue_end: 6.5,
            post_fade_alpha: 0.0,
            played_ids: std::collections::HashSet::new(),
        }
    }
}

impl HorrorIntroCutsceneState {
    #[allow(dead_code)]
    pub fn start_hotel_wakeup(&mut self, pos: Vec3, yaw: f32) {
        self.active = true;
        self.elapsed = 0.0;
        self.duration = 8.2;
        self.anchor_pos = pos;
        self.anchor_yaw = yaw;
        self.speaker = "PROTAGONISTA".into();
        self.dialogue_line = "Dove mi trovo?".into();
        self.dialogue_start = 4.1;
        self.dialogue_end = 6.5;
        self.post_fade_alpha = 0.0;
    }

    /// Starts a cutscene driven directly by a `CutsceneActor` placed in the level.
    /// Respects `cs.play_once` using `self.played_ids` so cutscenes never loop or replay unintentionally.
    /// Returns `true` if the cutscene actually started.
    pub fn start_from_component(
        &mut self,
        cs: &engine_core::world::CutsceneComponent,
        pos: Vec3,
        yaw: f32,
    ) -> bool {
        if cs.play_once && !cs.cutscene_id.is_empty() && self.played_ids.contains(&cs.cutscene_id) {
            return false;
        }
        if !cs.cutscene_id.is_empty() {
            self.played_ids.insert(cs.cutscene_id.clone());
        }
        self.active = true;
        self.elapsed = 0.0;
        self.duration = cs.duration.clamp(1.5, 60.0);
        self.anchor_pos = pos;
        self.anchor_yaw = yaw;
        self.speaker = cs.speaker.clone();
        self.dialogue_line = cs.dialogue_line.clone();
        self.dialogue_start = cs.dialogue_start.clamp(0.0, self.duration);
        self.dialogue_end = cs.dialogue_end.clamp(self.dialogue_start, self.duration);
        self.post_fade_alpha = 0.0;
        true
    }

    pub fn stop(&mut self) {
        self.active = false;
        self.elapsed = 0.0;
        self.post_fade_alpha = 0.0;
    }

    pub fn reset_session(&mut self) {
        self.stop();
        self.played_ids.clear();
    }

    /// Computes the cinematic camera `(position, target, fov_deg)` for the current cutscene timestamp.
    pub fn sample_camera(&self) -> (Vec3, Vec3, f32) {
        let u = (self.elapsed / self.duration.max(0.1)).clamp(0.0, 1.0);
        // Smooth cubic ease
        let ease = u * u * (3.0 - 2.0 * u);
        let fwd = Vec3::new(self.anchor_yaw.sin(), 0.0, self.anchor_yaw.cos());
        let right = Vec3::new(self.anchor_yaw.cos(), 0.0, -self.anchor_yaw.sin());

        // Start low near the hotel carpet beside the lying protagonist, then crane up & orbit
        // into an intimate medium shot as they stand up and look around the dark room.
        let cam_start = self.anchor_pos + right * 1.45 + fwd * 0.95 + Vec3::Y * 0.52;
        let cam_end = self.anchor_pos + right * 0.85 + fwd * 1.75 + Vec3::Y * 1.54;
        let cam_pos = cam_start.lerp(cam_end, ease);

        let tgt_start = self.anchor_pos + Vec3::Y * 0.28;
        let tgt_end = self.anchor_pos + Vec3::Y * 1.44;
        let cam_tgt = tgt_start.lerp(tgt_end, (ease * 1.15).clamp(0.0, 1.0));

        let fov = 44.0 - ease * 4.0;
        (cam_pos, cam_tgt, fov)
    }

    /// Returns black-fade alpha `[0.0 ..= 1.0]` for the intro fade-in and ending fade-to-black.
    pub fn fade_alpha(&self) -> f32 {
        if !self.active {
            return self.post_fade_alpha.clamp(0.0, 1.0);
        }
        let fade_in_end = 1.35_f32.min(self.duration * 0.25);
        if self.elapsed < fade_in_end {
            return (1.0 - (self.elapsed / fade_in_end.max(0.1))).clamp(0.0, 1.0);
        }
        let fade_out_start = (self.duration - 1.60).max(fade_in_end + 0.1);
        let fade_out_len = (self.duration - fade_out_start - 0.30).max(0.35);
        if self.elapsed >= fade_out_start {
            return ((self.elapsed - fade_out_start) / fade_out_len).clamp(0.0, 1.0);
        }
        0.0
    }

    /// Steps the cutscene clock. Returns `true` on the exact frame the cutscene finishes.
    pub fn tick(&mut self, dt: f32) -> bool {
        let dt = dt.clamp(0.0, 0.05);
        if self.active {
            self.elapsed += dt;
            if self.elapsed >= self.duration {
                self.active = false;
                self.post_fade_alpha = 1.0;
                return true;
            }
        } else if self.post_fade_alpha > 0.0 {
            self.post_fade_alpha = (self.post_fade_alpha - dt * 1.8).max(0.0);
        }
        false
    }
}

/// Renders cinema letterbox bars, timed typewriter dialogue subtitle ("Dove mi trovo?"),
/// skip hint, and smooth fade-in / fade-to-black overlay over `vp_rect`.
pub fn draw_horror_intro_cutscene_overlay(
    ui_ctx: &egui::Context,
    vp_rect: Rect,
    state: &mut HorrorIntroCutsceneState,
) -> bool {
    let mut skipped = false;
    let fade = state.fade_alpha();
    if !state.active && fade <= 0.005 {
        return false;
    }

    if state.active && ui_ctx.input(|i| i.key_pressed(egui::Key::Space)) {
        // Fast-forward cleanly to the ending fade-to-black, or exit immediately if already fading out
        let fade_out_start = (state.duration - 1.60).max(1.40);
        if state.elapsed < fade_out_start {
            state.elapsed = fade_out_start;
        } else {
            state.active = false;
            state.post_fade_alpha = 0.6;
            skipped = true;
        }
    }

    egui::Area::new(egui::Id::new("re_horror_intro_cutscene_overlay"))
        .fixed_pos(vp_rect.min)
        .order(egui::Order::Foreground)
        .interactable(false)
        .show(ui_ctx, |ui| {
            let p = ui.painter_at(vp_rect);

            if state.active {
                // Classic 2.39:1 cinematic black letterbox bars
                let bar_h = (vp_rect.height() * 0.105).clamp(28.0, 76.0);
                p.rect_filled(
                    Rect::from_min_max(
                        vp_rect.min,
                        Pos2::new(vp_rect.right(), vp_rect.top() + bar_h),
                    ),
                    Rounding::ZERO,
                    Color32::from_rgb(4, 4, 6),
                );
                p.rect_filled(
                    Rect::from_min_max(
                        Pos2::new(vp_rect.left(), vp_rect.bottom() - bar_h),
                        vp_rect.max,
                    ),
                    Rounding::ZERO,
                    Color32::from_rgb(4, 4, 6),
                );

                // Timed Dialogue Subtitle ("Dove mi trovo?")
                if state.elapsed >= state.dialogue_start
                    && state.elapsed <= state.dialogue_end + 0.4
                {
                    let local_t = (state.elapsed - state.dialogue_start).max(0.0);
                    let chars_visible =
                        ((local_t * 24.0) as usize).min(state.dialogue_line.chars().count());
                    let shown: String = state.dialogue_line.chars().take(chars_visible).collect();
                    let sub_alpha = if state.elapsed > state.dialogue_end {
                        (1.0 - (state.elapsed - state.dialogue_end) / 0.4).clamp(0.0, 1.0)
                    } else {
                        (local_t / 0.25).clamp(0.0, 1.0)
                    };
                    let a_u8 = (sub_alpha * 245.0) as u8;
                    let sub_y = vp_rect.bottom() - bar_h - 44.0;
                    let pill = Rect::from_center_size(
                        Pos2::new(vp_rect.center().x, sub_y),
                        Vec2::new(360.0, 56.0),
                    );
                    p.rect_filled(
                        pill,
                        Rounding::same(4.0),
                        Color32::from_rgba_unmultiplied(8, 8, 12, (sub_alpha * 195.0) as u8),
                    );
                    p.rect_stroke(
                        pill,
                        Rounding::same(4.0),
                        Stroke::new(
                            1.0_f32,
                            Color32::from_rgba_unmultiplied(142, 42, 48, (sub_alpha * 140.0) as u8),
                        ),
                    );
                    p.text(
                        Pos2::new(pill.center().x, pill.top() + 14.0),
                        Align2::CENTER_CENTER,
                        &state.speaker,
                        FontId::proportional(10.5),
                        Color32::from_rgba_unmultiplied(212, 92, 92, a_u8),
                    );
                    p.text(
                        Pos2::new(pill.center().x, pill.bottom() - 18.0),
                        Align2::CENTER_CENTER,
                        format!("«{}»", shown),
                        FontId::proportional(17.5),
                        Color32::from_rgba_unmultiplied(245, 240, 234, a_u8),
                    );
                }

                // Subtle skip hint in bottom-right letterbox bar
                p.text(
                    Pos2::new(vp_rect.right() - 18.0, vp_rect.bottom() - bar_h * 0.5),
                    Align2::RIGHT_CENTER,
                    "[SPAZIO] Salta",
                    FontId::proportional(10.5),
                    Color32::from_rgba_unmultiplied(150, 146, 152, 165),
                );
            }

            // Fullscreen smooth black fade (intro fade-in & ending fade-to-black)
            if fade > 0.005 {
                p.rect_filled(
                    vp_rect,
                    Rounding::ZERO,
                    Color32::from_rgba_unmultiplied(0, 0, 0, (fade * 255.0).round() as u8),
                );
            }
        });

    skipped
}
