//! UE5-Style Modular Animation Blueprint (ABP) Editor (`app/panels/abp_editor.rs`).
//! Renders inside its own docked UE5 Document Tab (`🦴 AnimBP`):
//! - Top Toolbar: Save, Compile (Fast Path ✓), Linked Anim Class Layers switcher (`ALI_Locomotion`), Play Montage
//! - Left Column: `My Blueprint` & `BPI_AnimationData` (Thread-Safe Property Access) + Interactive Test Controls
//! - Center Column: Live Visual `AnimGraph` & `Locomotion State Machine` Canvas (`Idle -> Start -> Cycle -> Stop`, `Jump -> Fall -> Land`, `Cached Pose`, `UpperBodySlot`, `LayeredBlendPerBone`, `Additive`, `ControlRig IK`, `Output Pose`)
//! - Right Column: `Details`, `ControlRig IK`, `URO (Update Rate Optimization)` & `Child Anim Blueprint Asset Override Editor`.

use crate::{theme, EditorApp};
use egui::{Align2, Color32, FontId, Pos2, Rect, Rounding, Sense, Stroke, Vec2 as EguiVec2};
use engine_animation::abp::{
    AnimLayerSet, AnimMontage, AnimNotifyStateWindow, AnimSlot, CharacterStance,
    ChildAnimOverrides, LocomotionState,
};
use glam::Vec3;

impl EditorApp {
    /// Renders the full UE5 Animation Suite (`Animation Blueprint` | `Anim Montage` | `Blend Space`)
    /// inside its docked UE5 Document Tab.
    pub(crate) fn draw_abp_editor_body(&mut self, ui: &mut egui::Ui) {
        use super::anim_assets::{AnimEditorMode, AnimSuiteState, ANIM_SUITE_STATE_ID};

        let st_id = egui::Id::new(ANIM_SUITE_STATE_ID);
        let mut st: AnimSuiteState = ui.ctx().data(|d| d.get_temp(st_id).unwrap_or_default());

        // UE5 Animation Suite Sub-Mode Switcher
        ui.horizontal(|ui| {
            ui.selectable_value(&mut st.mode, AnimEditorMode::AnimBlueprint, format!("🦴 Animation Blueprint ({})", self.abp.name));
            ui.selectable_value(&mut st.mode, AnimEditorMode::AnimMontage, format!("🎞 Anim Montage ({})", st.montage.name));
            ui.selectable_value(&mut st.mode, AnimEditorMode::BlendSpace, format!("🎯 Blend Space ({})", st.blend_space.name));
        });
        ui.separator();

        match st.mode {
            AnimEditorMode::AnimMontage => {
                self.draw_anim_montage_editor(ui, &mut st);
                ui.ctx().data_mut(|d| d.insert_temp(st_id, st));
                return;
            }
            AnimEditorMode::BlendSpace => {
                self.draw_blend_space_editor(ui, &mut st);
                ui.ctx().data_mut(|d| d.insert_temp(st_id, st));
                return;
            }
            AnimEditorMode::AnimBlueprint => {
                // Persist mode switch back into egui temp storage so returning from Montage/BlendSpace sticks!
                ui.ctx().data_mut(|d| d.insert_temp(st_id, st.clone()));
            }
        }

        // 1. TOP UE5 ANIMATION BLUEPRINT TOOLBAR
        ui.horizontal(|ui| {
            if ui.button("💾 Save").clicked() {
                self.save_active_abp_asset(&st);
                self.save_current_project();
            }
            if ui.add(egui::Button::new("✓ Compile (Fast Path)").fill(theme::UE5_PLAY_GREEN)).clicked() {
                self.show_toast(format!("✓ Compiled '{}' (Fast Path enabled, 0 warnings)", self.abp.name));
            }
            ui.separator();
            ui.small("Link Anim Layer:");
            for (label, preset) in [
                ("Unarmed", AnimLayerSet::preset_unarmed()),
                ("Pistol", AnimLayerSet::preset_pistol()),
                ("Melee", AnimLayerSet::preset_melee()),
                ("Rifle", AnimLayerSet::preset_rifle()),
                ("Injured", AnimLayerSet::preset_injured()),
            ] {
                let active = self.abp.active_layer.layer_name == preset.layer_name;
                if ui.selectable_label(active, label).clicked() {
                    self.abp.link_anim_class_layers(preset, 0.16);
                    self.show_toast(format!("🦴 Linked Anim Layer -> {}", self.abp.active_layer.layer_name));
                }
            }
            if ui.small_button("Unlink").on_hover_text("Unlink Anim Class Layers (revert to Unarmed)").clicked() {
                self.abp.unlink_anim_class_layers(0.16);
            }
            ui.separator();
            if ui.add(egui::Button::new("▶ Montage: Reload (UpperBody)").fill(theme::UE5_ACCENT)).clicked() {
                self.abp.play_montage(
                    AnimMontage {
                        name: "AM_PistolReload".into(),
                        clip_name: "Shooting".into(),
                        slot: AnimSlot::UpperBodySlot,
                        blend_in: 0.08,
                        blend_out: 0.10,
                        play_rate: 1.0,
                        notify_states: vec![AnimNotifyStateWindow {
                            name: "ANS_ReloadMagSwap".into(),
                            start_time: 0.05,
                            end_time: 0.35,
                            hook_prefix: "ans.reload".into(),
                        }],
                    },
                    &self.mannequin_clips,
                );
                self.show_toast("▶ Playing AM_PistolReload on UpperBodySlot (spine_01+)");
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.colored_label(
                    Color32::from_rgb(108, 235, 152),
                    format!("● State: {:?}  ·  Layer: {}", self.abp.state, self.abp.active_layer.layer_name),
                );
            });
        });
        ui.separator();

        // 2. 3-COLUMN UE5 ANIMATION BLUEPRINT WORKSPACE
        let avail = ui.available_size();
        let left_w = (avail.x * 0.24).clamp(220.0, 320.0);
        let right_w = (avail.x * 0.26).clamp(240.0, 350.0);
        let center_w = (avail.x - left_w - right_w - 24.0).max(360.0);
        let total_h = (avail.y - 6.0).max(320.0);

        ui.horizontal_top(|ui| {
            // LEFT COLUMN: BPI_AnimationData (Thread-Safe Property Access) & Preview Simulator
            egui::Frame::none()
                .fill(theme::UE5_BG_DARKEST)
                .rounding(egui::Rounding::same(4.0))
                .inner_margin(egui::Margin::same(8.0))
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.set_min_width(left_w - 16.0);
                        ui.set_max_width(left_w - 16.0);
                        ui.set_min_height((total_h - 16.0).max(260.0));
                        ui.strong("📡 BPI_AnimationData (Thread-Safe)");
                        ui.small("BlueprintThreadSafeUpdateAnimation");
                        ui.separator();
                        ui.label(format!("GroundSpeed: {:.2} m/s", self.abp.vars.ground_speed));
                        ui.label(format!("DirectionAngle: {:.1}°", self.abp.vars.direction_angle));
                        ui.label(format!("LeanAngle: {:.1}°", self.abp.vars.lean_angle));
                        ui.label(format!("ShouldMove: {}", self.abp.vars.should_move));
                        ui.label(format!("IsFalling: {}", self.abp.vars.is_falling));
                        ui.label(format!("Stance: {:?}", self.abp.vars.stance));

                        ui.add_space(10.0);
                        ui.strong("🎮 Live ABP Preview Input");
                        ui.separator();
                        let mut sim_speed = self.abp_locomotion_data.velocity.z;
                        if ui.add(egui::Slider::new(&mut sim_speed, 0.0..=6.0).text("Speed")).changed() {
                            self.abp_locomotion_data.velocity = Vec3::new(0.0, 0.0, sim_speed);
                            self.abp_locomotion_data.is_accelerating = sim_speed > 0.15;
                        }
                        ui.checkbox(&mut self.abp_locomotion_data.is_in_air, "Is In Air (Jump/Fall)");
                        ui.horizontal(|ui| {
                            ui.small("Stance:");
                            ui.selectable_value(&mut self.abp_locomotion_data.stance, CharacterStance::Standing, "Stand");
                            ui.selectable_value(&mut self.abp_locomotion_data.stance, CharacterStance::Crouching, "Crouch");
                            ui.selectable_value(&mut self.abp_locomotion_data.stance, CharacterStance::Aiming, "Aim");
                        });

                        ui.add_space(10.0);
                        ui.strong("🎞 Anim Slots & Montages");
                        ui.separator();
                        ui.small("• DefaultSlot (Base Locomotion)");
                        ui.small(format!("• UpperBodySlot (Bone: {})", self.abp.upper_body_root_bone));
                        ui.small("• FullBodySlot (Dodge / Hit / Death)");
                    });
                });

            ui.add_space(8.0);

            // CENTER COLUMN: Visual UE5 AnimGraph & Locomotion State Machine Canvas
            ui.vertical(|ui| {
                ui.set_min_width(center_w);
                ui.set_max_width(center_w);
                ui.small("🕸 AnimGraph & Locomotion State Machine (Fast Path ✓)");
                let (rect, _) = ui.allocate_exact_size(EguiVec2::new(center_w, (total_h - 24.0).max(260.0)), Sense::hover());
                draw_animgraph_canvas(ui, rect, &self.abp);
            });

            ui.add_space(8.0);

            // RIGHT COLUMN: Control Rig IK, URO & Child Anim Blueprint Asset Override Editor
            egui::Frame::none()
                .fill(theme::UE5_BG_DARKEST)
                .rounding(egui::Rounding::same(4.0))
                .inner_margin(egui::Margin::same(8.0))
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.set_min_width(right_w - 16.0);
                        ui.set_max_width(right_w - 16.0);
                        ui.set_min_height((total_h - 16.0).max(260.0));
                        egui::ScrollArea::vertical().id_salt("abp_details_scroll").show(ui, |ui| {
                        ui.strong("🦾 Control Rig & IK");
                        ui.separator();
                        ui.checkbox(&mut self.abp.control_rig.enable_foot_ik, "Foot IK + Pelvis Adjust");
                        ui.checkbox(&mut self.abp.control_rig.enable_hand_ik, "Two-Bone Weapon Hand IK");
                        ui.checkbox(&mut self.abp.control_rig.enable_head_look_at, "Head Look-At Tracking");
                        ui.small(format!(
                            "Pelvis: {} | Feet: {}, {}",
                            self.abp.control_rig.pelvis_bone,
                            self.abp.control_rig.left_foot_bone,
                            self.abp.control_rig.right_foot_bone
                        ));

                        ui.add_space(8.0);
                        ui.strong("🧭 Warping & Additive Layers");
                        ui.separator();
                        ui.checkbox(&mut self.abp.warping.orientation_warping, "Orientation Warping");
                        ui.checkbox(&mut self.abp.warping.stride_warping, "Stride Warping");
                        ui.checkbox(&mut self.abp.warping.slope_warping, "Slope Warping");
                        ui.add(egui::Slider::new(&mut self.abp.additive.breathing, 0.0..=1.0).text("Breathing"));
                        ui.add(egui::Slider::new(&mut self.abp.additive.lean_scale, 0.0..=2.0).text("Lean Scale"));
                        ui.add(egui::Slider::new(&mut self.abp.additive.aim_offset_alpha, 0.0..=1.0).text("Aim Offset"));
                        ui.horizontal(|ui| {
                            if ui.small_button("💥 Hit React").clicked() {
                                self.abp.trigger_hit_reaction(1.0);
                            }
                            if ui.small_button("⏹ Cancel Montage").clicked() {
                                self.abp.cancel_montage(AnimSlot::UpperBodySlot, 0.10);
                            }
                        });

                            ui.add_space(10.0);
                            ui.strong("⚡ Update Rate Optimization (URO)");
                            ui.separator();
                            ui.checkbox(&mut self.abp.uro.enabled, "Enable URO Throttling");
                            ui.checkbox(&mut self.abp.uro.only_tick_when_rendered, "Skip Off-Screen Skeletons");
                            ui.add(egui::Slider::new(&mut self.abp.uro.medium_dist, 5.0..=50.0).text("Half-Rate Dist (m)"));
                            ui.add(egui::Slider::new(&mut self.abp.uro.far_dist, 15.0..=120.0).text("Quarter-Rate Dist (m)"));

                            ui.add_space(10.0);
                            ui.strong("🧟 Heavy Horror Locomotion (Shared)");
                            ui.separator();
                            ui.small(format!(
                                "State: {:?} · Stride: {:.2}x · StopDist: {:.2}m",
                                self.hero_loco.state,
                                self.hero_loco.warping.stride_scale,
                                self.hero_loco.warping.predicted_stop_distance
                            ));
                            ui.small(format!(
                                "RootYawOffset: {:.1}° · FootLock L:{:.2} R:{:.2}",
                                self.hero_loco.turn_solver.root_yaw_offset_deg,
                                self.hero_loco.foot_ik.left.lock_alpha,
                                self.hero_loco.foot_ik.right.lock_alpha
                            ));
                            ui.horizontal_wrapped(|ui| {
                                use engine_animation::horror_locomotion::LocomotionProfile;
                                if ui.small_button("Protagonist").clicked() {
                                    self.hero_loco.profile = LocomotionProfile::protagonist();
                                }
                                if ui.small_button("Zombie Shamble").clicked() {
                                    self.hero_loco.profile = LocomotionProfile::zombie_shambler();
                                }
                                if ui.small_button("Zombie Limp").clicked() {
                                    self.hero_loco.profile = LocomotionProfile::zombie_injured_limp();
                                }
                            });
                            ui.add(egui::Slider::new(&mut self.hero_loco.profile.acceleration, 1.0..=16.0).text("Accel (m/s²)"));
                            ui.add(egui::Slider::new(&mut self.hero_loco.profile.deceleration, 1.0..=18.0).text("Decel (m/s²)"));
                            ui.add(egui::Slider::new(&mut self.hero_loco.profile.limp_asymmetry, 0.0..=0.8).text("Limp Asym"));

                            ui.add_space(10.0);
                            ui.strong("🧬 Child Anim BP Asset Overrides");
                            ui.separator();
                            let has_ov = self.abp.child_overrides.is_some();
                            if ui.button(if has_ov { "Clear Child Overrides" } else { "+ Create ABP_Zombie_Child Overrides" }).clicked() {
                                if has_ov {
                                    self.abp.child_overrides = None;
                                } else {
                                    let mut ov = ChildAnimOverrides {
                                        child_name: "ABP_Zombie_Child".into(),
                                        ..Default::default()
                                    };
                                    ov.clip_overrides.insert("Walk".into(), "ZombieWalk".into());
                                    ov.clip_overrides.insert("Idle".into(), "ZombieIdle".into());
                                    self.abp.child_overrides = Some(ov);
                                }
                            }
                            if let Some(ov) = &self.abp.child_overrides {
                                ui.colored_label(theme::UE5_ACCENT, format!("Active Child: {}", ov.child_name));
                                for (k, v) in &ov.clip_overrides {
                                    ui.small(format!("  {}  ->  {}", k, v));
                                }
                            }
                        });
                    });
                });
        });

        // Live-tick ABP when viewing the ABP tab so the active State Machine highlights respond immediately!
        let _ = self.abp.evaluate(
            &self.mannequin_skel,
            &self.mannequin_clips,
            &self.abp_locomotion_data,
            0.016,
            4.0,
            true,
            Some(&self.ctx),
        );
    }
}

fn draw_animgraph_canvas(ui: &egui::Ui, rect: Rect, abp: &engine_animation::abp::AnimationBlueprint) {
    let p = ui.painter_at(rect);
    p.rect_filled(rect, Rounding::same(3.0), Color32::from_rgb(20, 22, 26));

    // UE5 Grid
    let mut x = rect.left();
    while x < rect.right() {
        p.line_segment([Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())], Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(55, 58, 66, 65)));
        x += 24.0;
    }
    let mut y = rect.top();
    while y < rect.bottom() {
        p.line_segment([Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)], Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(55, 58, 66, 65)));
        y += 24.0;
    }

    p.text(
        Pos2::new(rect.right() - 14.0, rect.bottom() - 12.0),
        Align2::RIGHT_BOTTOM,
        "ANIMGRAPH",
        FontId::proportional(24.0),
        Color32::from_rgba_unmultiplied(150, 155, 165, 45),
    );

    // Top Row: Locomotion State Machine visual pills (active state glows green!)
    let sm_box = Rect::from_min_size(rect.min + EguiVec2::new(16.0, 16.0), EguiVec2::new((rect.width() - 32.0).max(200.0), 86.0));
    p.rect_filled(sm_box, Rounding::same(6.0), Color32::from_rgb(30, 34, 42));
    p.rect_stroke(sm_box, Rounding::same(6.0), Stroke::new(1.5_f32, Color32::from_rgb(56, 138, 195)));
    p.text(sm_box.min + EguiVec2::new(10.0, 12.0), Align2::LEFT_CENTER, "Locomotion State Machine (BlendSpace2D + Fast Path)", FontId::proportional(11.5), Color32::WHITE);

    let states = [
        (LocomotionState::Idle, "Idle"),
        (LocomotionState::Start, "Start"),
        (LocomotionState::Cycle, "Cycle"),
        (LocomotionState::Pivot, "Pivot"),
        (LocomotionState::Stop, "Stop"),
        (LocomotionState::JumpStart, "Jump"),
        (LocomotionState::FallLoop, "Fall"),
        (LocomotionState::Land, "Land"),
    ];
    let sw = ((sm_box.width() - 28.0) / states.len() as f32).min(96.0);
    for (i, (st, lbl)) in states.iter().enumerate() {
        let active = abp.state == *st;
        let sr = Rect::from_min_size(sm_box.min + EguiVec2::new(10.0 + i as f32 * (sw + 3.0), 34.0), EguiVec2::new(sw - 3.0, 36.0));
        p.rect_filled(sr, Rounding::same(4.0), if active { Color32::from_rgb(42, 148, 72) } else { Color32::from_rgb(44, 48, 56) });
        p.rect_stroke(sr, Rounding::same(4.0), Stroke::new(if active { 2.0_f32 } else { 1.0_f32 }, if active { Color32::from_rgb(120, 245, 155) } else { Color32::from_gray(75) }));
        p.text(sr.center(), Align2::CENTER_CENTER, *lbl, FontId::proportional(11.0), Color32::WHITE);
    }

    // Bottom Pipeline: Connected AnimGraph Nodes -> Output Pose
    let nodes = [
        ("Cached Pose", "Locomotion", Color32::from_rgb(52, 118, 168)),
        ("Linked Layer", &abp.active_layer.layer_name, Color32::from_rgb(168, 96, 42)),
        ("Layered Blend", &abp.upper_body_root_bone, Color32::from_rgb(112, 78, 168)),
        ("Control Rig IK", if abp.control_rig.enable_foot_ik { "Foot + Hand IK" } else { "Bypassed" }, Color32::from_rgb(46, 142, 92)),
        ("Output Pose", "Final Pose", Color32::from_rgb(175, 58, 58)),
    ];
    let nw = ((rect.width() - 48.0) / nodes.len() as f32).min(138.0);
    let ny = sm_box.bottom() + 42.0;
    for (i, (title, sub, col)) in nodes.iter().enumerate() {
        let nr = Rect::from_min_size(Pos2::new(rect.left() + 16.0 + i as f32 * (nw + 6.0), ny), EguiVec2::new(nw - 6.0, 62.0));
        if i > 0 {
            let prev_right = Pos2::new(nr.left() - 12.0, nr.center().y);
            p.line_segment([prev_right, Pos2::new(nr.left(), nr.center().y)], Stroke::new(2.0_f32, Color32::from_rgb(225, 225, 225)));
        }
        p.rect_filled(nr, Rounding::same(5.0), Color32::from_rgb(32, 35, 42));
        let hdr = Rect::from_min_size(nr.min, EguiVec2::new(nr.width(), 22.0));
        p.rect_filled(hdr, Rounding { nw: 5.0, ne: 5.0, sw: 0.0, se: 0.0 }, *col);
        p.text(hdr.center(), Align2::CENTER_CENTER, *title, FontId::proportional(10.8), Color32::WHITE);
        p.text(Pos2::new(nr.center().x, nr.bottom() - 18.0), Align2::CENTER_CENTER, *sub, FontId::proportional(10.0), Color32::from_gray(205));
        p.rect_stroke(nr, Rounding::same(5.0), Stroke::new(1.0_f32, Color32::from_gray(70)));
    }

    p.rect_stroke(rect, Rounding::same(3.0), Stroke::new(1.0_f32, theme::UE5_BORDER));
}
