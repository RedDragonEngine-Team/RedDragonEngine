//! Mandato 49 (WS03) & Mandato 50 (WS01–WS18) — `DragonUI`: Canonical Retained-Mode UI Runtime.
//!
//! Single authoritative UI controller shared across:
//! - **Dragon UI Designer** (live authoring, multi-resolution/simulated-data preview, event trace)
//! - **Dragon Editor Play In Editor (PIE)**
//! - **Standalone Game Runtime (`engine_runtime`)**
//!
//! Unifies:
//! - Screen-space, layer-stacked (`UiLayerStack`), entity/bone-anchored (`FloatingAnchorManager`),
//!   and 3D interactive planar (`WorldSpaceUiSurface`) UI
//! - Observable MVVM `PropertyPath` Data Binding (`MvvmViewModelStore`) with incremental dirty push
//! - Central Design Tokens & Theme inheritance (`ThemeRegistry` + `DesignTokenStore`)
//! - Composable Widget State Machine (`WidgetStateMachine`, standard + custom semantic states)
//! - Keyframe Timeline & Cubic-Bézier / Spring UI Animation Sequencer (`UiTimelinePlayer`)
//! - 60+ Typed UI Event Model with `Capture -> Target -> Bubble` propagation, pointer capture,
//!   modal blocking on `DragonInput`, and panic-safe deferred mutations
//! - Command-driven Validated Drag & Drop (`TypedDragPayload` -> `UiGameplayCommand`)
//! - Game-agnostic Cartographic Vector Data (`CartographicViewData`) for Minimap & WorldMap.

use crate::advanced_system::{
    BindingTargetProperty, CanonicalUiEventType, CartographicViewData, HitTestVisibility,
    MvvmViewModelStore, TimelineProperty, TypedDragPayload, UiEventBindingAction,
    UiEventPayload, UiEventTraceEntry, UiGameplayCommand, UiTimelinePlayer, WidgetStateMachine,
};
use crate::input_bridge::{UiLayerEntry, UiLayerKind, UiLayerStack};
use crate::interaction::{ancestor_path, FocusManager, NavDirection, PointerButton};
use crate::paint::{UiPaintCompiler, UiPaintStats};
use crate::responsive::ViewportProfile;
use crate::style::{DesignTokenStore, DesignTokenValue, ThemeRegistry, WidgetStateFlags};
use crate::world_space::{FloatingAnchorManager, WorldRayHit, WorldSpaceUiSurface};
use crate::{ShapeKind, UiColor, UiDrawCommand, UiTree, WidgetId, WidgetKind};
use engine_core::dragon_input::{DragonInput, InputContextKind};
use engine_core::EngineContext;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::Instant;

/// Per-frame telemetry distinguishing logical, visible, and rendered widgets (`WS86`).
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct DragonUiTelemetry {
    pub logical_widgets: usize,
    pub visible_widgets: usize,
    pub rendered_commands: usize,
    pub mvvm_dirty_updates: usize,
    pub active_animations: usize,
    pub layout_us: u64,
    pub event_dispatch_us: u64,
    pub paint_stats: UiPaintStats,
}

#[derive(Debug, Clone)]
enum DeferredTreeMutation {
    OpenScreen(String, UiLayerKind),
    CloseScreen(String),
    DestroyWidget(WidgetId),
    SetWidgetProperty {
        screen: Option<String>,
        widget_name: String,
        property: String,
        value: serde_json::Value,
    },
}

/// Canonical runtime UI manager shared by Dragon Editor, PIE, and Standalone.
pub struct DragonUiRuntime {
    /// Primary HUD / root screen tree.
    pub tree: UiTree,
    /// Additional named UI screens (`"MainMenu"`, `"Inventory"`, `"NpcDialogue"`, `"QuestJournal"`,
    /// `"Pause"`, `"Shop"`, `"WorldMap"`, `"Victory"`, `"Defeat"`, or custom user screens).
    pub screens: BTreeMap<String, UiTree>,
    /// Active visibility order & modal/focus blocking stack.
    pub layers: UiLayerStack,
    /// Incremental observable MVVM ViewModel store (`WS14`).
    pub viewmodel: MvvmViewModelStore,
    /// Central Theme registry & live Design Token store (`WS09`).
    pub themes: ThemeRegistry,
    pub tokens: DesignTokenStore,
    /// Keyframe timeline & spring physics player (`WS13`).
    pub timeline: UiTimelinePlayer,
    /// Focus, hover, press, and modal focus-trap manager (`WS11`, `WS18`).
    pub focus: FocusManager,
    /// Per-widget standard + custom semantic state machines (`WS12`).
    pub states: HashMap<WidgetId, WidgetStateMachine>,
    /// World-to-screen floating anchors for enemy nameplates, quest markers & damage numbers (`WS03`, `WS46`).
    pub world_anchors: FloatingAnchorManager,
    /// Interactive 3D diegetic planar UI surfaces (`WS03`).
    pub world_surfaces: Vec<(WorldSpaceUiSurface, UiTree)>,
    /// Shared cartographic vector streets/buildings/markers for Minimap & WorldMap (`WS63`, `WS72`).
    pub cartography: CartographicViewData,
    /// Active drag-and-drop operation (`WS16`).
    pub active_drag: Option<(WidgetId, TypedDragPayload)>,
    pub pointer_pos: [f32; 2],
    pub pointer_captured_by: Option<WidgetId>,
    last_click_widget: Option<(WidgetId, f64)>,
    clock_s: f64,
    /// Validated gameplay commands emitted by UI interactions (`WS16`).
    pub pending_commands: Vec<UiGameplayCommand>,
    /// Ring buffer of Capture/Target/Bubble event traces for the UI Debugger (`WS22`).
    pub event_trace: Vec<UiEventTraceEntry>,
    trace_seq: u64,
    pub record_event_trace: bool,
    deferred_mutations: Vec<DeferredTreeMutation>,
    pub paint_compiler: UiPaintCompiler,
    pub telemetry: DragonUiTelemetry,
}

impl Default for DragonUiRuntime {
    fn default() -> Self {
        Self::new()
    }
}

impl DragonUiRuntime {
    pub fn new() -> Self {
        let themes = ThemeRegistry::with_builtin_themes();
        let tokens = DesignTokenStore::from_theme(themes.active());
        Self {
            tree: UiTree::new(),
            screens: BTreeMap::new(),
            layers: UiLayerStack::default(),
            viewmodel: MvvmViewModelStore::default(),
            themes,
            tokens,
            timeline: UiTimelinePlayer::default(),
            focus: FocusManager::default(),
            states: HashMap::new(),
            world_anchors: FloatingAnchorManager::new(128),
            world_surfaces: Vec::new(),
            cartography: CartographicViewData {
                zoom_meters_radius: 95.0,
                ..Default::default()
            },
            active_drag: None,
            pointer_pos: [0.0, 0.0],
            pointer_captured_by: None,
            last_click_widget: None,
            clock_s: 0.0,
            pending_commands: Vec::new(),
            event_trace: Vec::new(),
            trace_seq: 0,
            record_event_trace: true,
            deferred_mutations: Vec::new(),
            paint_compiler: UiPaintCompiler::new(),
            telemetry: DragonUiTelemetry::default(),
        }
    }

    pub fn clock_seconds(&self) -> f32 {
        self.clock_s as f32
    }

    /// Registers a named UI screen asset (e.g. loaded from `Content/UI/*.ui.json` or `Saved/ui/*.ui.json`).
    pub fn register_screen(&mut self, name: impl Into<String>, mut screen_tree: UiTree) {
        let name = name.into();
        self.index_token_subscriptions(&screen_tree);
        self.apply_tokens_to_tree(&mut screen_tree);
        self.screens.insert(name, screen_tree);
        self.paint_compiler.invalidate();
    }

    pub fn set_hud_tree(&mut self, mut hud_tree: UiTree) {
        if let Some(ref tname) = hud_tree.theme_name.clone() {
            if let Some(theme) = self.themes.set_active(tname).cloned() {
                self.tokens.load_theme(&theme);
            }
        }
        self.index_token_subscriptions(&hud_tree);
        self.apply_tokens_to_tree(&mut hud_tree);
        self.tree = hud_tree;
        self.paint_compiler.invalidate();
    }

    fn index_token_subscriptions(&mut self, tree: &UiTree) {
        for (&wid, w) in &tree.widgets {
            for token_name in w.style.token_bindings.values() {
                self.tokens.bind_widget(token_name.clone(), wid);
            }
        }
    }

    fn apply_tokens_to_tree(&self, tree: &mut UiTree) {
        for w in tree.widgets.values_mut() {
            for (prop, token_name) in &w.style.token_bindings {
                match prop.as_str() {
                    "background" => {
                        if let Some(c) = self.tokens.get_color(token_name) {
                            w.style.background = c;
                        }
                    }
                    "border_color" => {
                        if let Some(c) = self.tokens.get_color(token_name) {
                            w.style.border_color = c;
                        }
                    }
                    "glow_color" => {
                        if let Some(c) = self.tokens.get_color(token_name) {
                            w.style.glow_color = Some(c);
                        }
                    }
                    "corner_radius" => {
                        if let Some(r) = self.tokens.get_scalar(token_name) {
                            w.style.corner_radius = r;
                        }
                    }
                    "fill_color" => {
                        if let Some(c) = self.tokens.get_color(token_name) {
                            match &mut w.kind {
                                WidgetKind::ProgressBar { fill_color, .. }
                                | WidgetKind::RadialGauge { fill_color, .. } => *fill_color = c,
                                WidgetKind::GaugeBar { config } => config.fill_color = c,
                                _ => {}
                            }
                        }
                    }
                    "text_color" => {
                        if let Some(c) = self.tokens.get_color(token_name) {
                            match &mut w.kind {
                                WidgetKind::Text { color, .. }
                                | WidgetKind::RichText { color, .. } => *color = c,
                                _ => {}
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    /// Switches global theme and automatically propagates all updated design tokens (`WS09`).
    pub fn switch_theme(&mut self, theme_name: &str) -> bool {
        let Some(theme) = self.themes.set_active(theme_name).cloned() else {
            return false;
        };
        self.tokens.load_theme(&theme);
        let mut hud = std::mem::take(&mut self.tree);
        self.apply_tokens_to_tree(&mut hud);
        self.tree = hud;
        let mut screens = std::mem::take(&mut self.screens);
        for st in screens.values_mut() {
            self.apply_tokens_to_tree(st);
        }
        self.screens = screens;
        self.paint_compiler.invalidate();
        true
    }

    /// Modifies a single global design token and automatically updates every subscribed widget (`WS09`).
    pub fn update_global_token(
        &mut self,
        token_name: impl Into<String>,
        value: DesignTokenValue,
    ) -> usize {
        let affected: HashSet<WidgetId> = self
            .tokens
            .set_token(token_name, value)
            .into_iter()
            .collect();
        if affected.is_empty() {
            return 0;
        }
        let mut hud = std::mem::take(&mut self.tree);
        self.apply_tokens_to_tree(&mut hud);
        self.tree = hud;
        let mut screens = std::mem::take(&mut self.screens);
        for st in screens.values_mut() {
            self.apply_tokens_to_tree(st);
        }
        self.screens = screens;
        self.paint_compiler.invalidate();
        affected.len()
    }

    /// Returns true when a modal, pause menu, inventory, dialogue, or focused `TextInput`
    /// is active and should block gameplay movement/combat in `DragonInput` (`WS11`).
    pub fn blocks_gameplay_input(&self) -> bool {
        self.layers.layers.iter().any(|l| l.blocks_gameplay_input)
            || self.focus.blocks_gameplay_input(&self.tree)
    }

    pub fn is_layer_open(&self, id: &str) -> bool {
        self.layers.layers.iter().any(|l| l.id == id)
    }

    pub fn push_layer(&mut self, id: impl Into<String>, kind: UiLayerKind) {
        let id_str = id.into();
        if self.is_layer_open(&id_str) {
            return;
        }
        let blocks = matches!(
            kind,
            UiLayerKind::Menu | UiLayerKind::Modal | UiLayerKind::Popup | UiLayerKind::Dialogue
        );
        let prev_focus = self.focus.focused;
        let default_focus = self
            .screens
            .get(&id_str)
            .and_then(|st| st.widgets.values().find(|w| w.visible && w.focusable))
            .map(|w| w.id);
        self.layers.push_layer(UiLayerEntry {
            id: id_str,
            kind,
            blocks_gameplay_input: blocks,
            traps_focus: blocks,
            previous_focus: prev_focus,
            default_focus,
        });
        if let Some(df) = default_focus {
            self.focus.set_focus(Some(df));
        }
        self.paint_compiler.invalidate();
    }

    pub fn pop_layer(&mut self, id: &str) {
        let restore = self
            .layers
            .layers
            .iter()
            .find(|l| l.id == id)
            .and_then(|l| l.previous_focus);
        self.layers.pop_layer(id);
        if restore.is_some() {
            self.focus.set_focus(restore);
        }
        self.paint_compiler.invalidate();
    }

    pub fn toggle_layer(&mut self, id: &str, kind: UiLayerKind) -> bool {
        if self.is_layer_open(id) {
            self.pop_layer(id);
            false
        } else {
            self.push_layer(id.to_string(), kind);
            true
        }
    }

    /// Synchronizes modal/dialogue/pause UI blocking and pointer/keyboard consumption with `DragonInput`.
    pub fn sync_input_blocking(&self, dragon_input: &mut DragonInput) {
        let has_dialogue = self
            .layers
            .layers
            .iter()
            .any(|l| l.kind == UiLayerKind::Dialogue);
        let has_pause = self.is_layer_open("Pause");
        let has_ui_modal = self.blocks_gameplay_input();

        dragon_input.set_context_active(InputContextKind::Dialogue, has_dialogue);
        dragon_input.set_context_active(InputContextKind::Pause, has_pause);
        dragon_input.set_context_active(InputContextKind::Ui, has_ui_modal && !has_dialogue);
    }

    pub fn drain_commands(&mut self) -> Vec<UiGameplayCommand> {
        std::mem::take(&mut self.pending_commands)
    }

    /// Advances MVVM dirty bindings, delayed damage trails, widget state machines, and timeline/spring animations.
    pub fn tick(&mut self, dt: f32) {
        self.clock_s += dt.max(0.0) as f64;
        let mut dirty_updates = 0usize;

        if self.viewmodel.has_dirty() {
            let dirty_paths = self.viewmodel.drain_dirty();
            let vm = self.viewmodel.clone();
            dirty_updates += apply_mvvm_to_tree(&vm, &dirty_paths, &mut self.tree, &mut self.states);
            for screen_tree in self.screens.values_mut() {
                dirty_updates +=
                    apply_mvvm_to_tree(&vm, &dirty_paths, screen_tree, &mut self.states);
            }
            if dirty_updates > 0 {
                self.viewmodel.push_count += dirty_updates as u64;
                self.paint_compiler.invalidate();
            }
        }

        // Smooth frame-rate-independent delayed damage trails & semantic state auto-update (`WS07`, `WS12`)
        tick_gauge_trails_and_states(&mut self.tree, &mut self.states, dt);
        for st in self.screens.values_mut() {
            tick_gauge_trails_and_states(st, &mut self.states, dt);
        }
        for sm in self.states.values_mut() {
            sm.tick_transitions(dt, 9.0);
        }

        // Step keyframe timeline clips & springs (`WS13`)
        let reduced_motion = self.themes.active().reduced_motion;
        let mut all_clips = self.tree.animations.clone();
        for st in self.screens.values() {
            for (k, v) in &st.animations {
                all_clips.entry(k.clone()).or_insert_with(|| v.clone());
            }
        }
        let finished = self.timeline.step(dt, &all_clips, reduced_motion);
        if !self.timeline.active_clips.is_empty()
            || !self.timeline.springs.is_empty()
            || !finished.is_empty()
        {
            self.paint_compiler.invalidate();
        }

        self.flush_deferred_mutations();
        self.telemetry.mvvm_dirty_updates = dirty_updates;
        self.telemetry.active_animations =
            self.timeline.active_clips.len() + self.timeline.springs.len();
    }

    pub fn build_draw_list(&self, viewport_w: f32, viewport_h: f32) -> Vec<UiDrawCommand> {
        let profile = ViewportProfile::new(
            viewport_w.max(1.0) as u32,
            viewport_h.max(1.0) as u32,
            1.0,
        );
        self.build_composite_draw_list(profile).0
    }

    /// Resolves the full layered UI draw list across the root HUD + active screen layers,
    /// applying `WidgetStateMachine` visual overrides and `UiTimelinePlayer` animated channels.
    pub fn build_composite_draw_list(
        &self,
        profile: ViewportProfile,
    ) -> (Vec<UiDrawCommand>, DragonUiTelemetry) {
        let t0 = Instant::now();
        let mut logical_widgets = self.tree.widgets.len();
        let mut visible_widgets = self.tree.widgets.values().filter(|w| w.visible).count();

        let mut list = self.tree.build_draw_list_with_profile(profile);

        for (layer_idx, entry) in self.layers.layers.iter().enumerate() {
            if let Some(screen_tree) = self.screens.get(&entry.id) {
                logical_widgets += screen_tree.widgets.len();
                visible_widgets += screen_tree.widgets.values().filter(|w| w.visible).count();
                let z_boost = ((layer_idx + 1) as i32) * 500;
                let mut cmds = screen_tree.build_draw_list_with_profile(profile);
                for c in &mut cmds {
                    c.z_index += z_boost;
                }
                list.extend(cmds);
            }
        }

        // Apply state machine & timeline/spring overrides non-destructively onto draw commands
        for cmd in &mut list {
            if let Some(sm) = self.states.get(&cmd.widget_id) {
                let mut sm_full = sm.clone();
                if self.focus.hovered == Some(cmd.widget_id) {
                    sm_full.standard_flags = sm_full.standard_flags.with(WidgetStateFlags::HOVERED);
                }
                if self.focus.focused == Some(cmd.widget_id) {
                    sm_full.standard_flags = sm_full.standard_flags.with(WidgetStateFlags::FOCUSED);
                }
                if self.focus.pressed == Some(cmd.widget_id) {
                    sm_full.standard_flags = sm_full.standard_flags.with(WidgetStateFlags::PRESSED);
                }
                if !cmd.enabled {
                    sm_full.standard_flags =
                        sm_full.standard_flags.with(WidgetStateFlags::DISABLED);
                }
                let overrides = cmd.style.state_overrides.clone();
                sm_full.apply_overrides(
                    &overrides,
                    &mut cmd.style.background,
                    &mut cmd.style.border_color,
                    &mut cmd.opacity,
                    &mut cmd.style.scale,
                    &mut cmd.style.border_width,
                );
            } else if !cmd.enabled {
                cmd.opacity *= 0.45;
            }

            // Timeline & Spring property overrides
            let get_anim = |prop: TimelineProperty| -> Option<f32> {
                self.timeline
                    .evaluated_overrides
                    .get(&(cmd.name.clone(), prop))
                    .copied()
            };
            if let Some(dx) = get_anim(TimelineProperty::PosX) {
                cmd.resolved_rect.x += dx;
            }
            if let Some(dy) = get_anim(TimelineProperty::PosY) {
                cmd.resolved_rect.y += dy;
            }
            if let Some(w) = get_anim(TimelineProperty::Width) {
                cmd.resolved_rect.width = w.max(1.0);
            }
            if let Some(h) = get_anim(TimelineProperty::Height) {
                cmd.resolved_rect.height = h.max(1.0);
            }
            if let Some(sx) = get_anim(TimelineProperty::ScaleX) {
                cmd.style.scale[0] = sx;
            }
            if let Some(sy) = get_anim(TimelineProperty::ScaleY) {
                cmd.style.scale[1] = sy;
            }
            if let Some(rot) = get_anim(TimelineProperty::RotationDeg) {
                cmd.style.rotation_deg = rot;
            }
            if let Some(op) = get_anim(TimelineProperty::Opacity) {
                cmd.opacity = (cmd.opacity * op).clamp(0.0, 1.0);
            }
            if let Some(gr) = get_anim(TimelineProperty::GlowRadius) {
                cmd.style.glow_radius = gr.max(0.0);
            }
            if let Some(gv) = get_anim(TimelineProperty::GaugeValue) {
                if let WidgetKind::GaugeBar { ref mut config } = cmd.kind {
                    config.value = gv;
                }
            }
            if let Some(tp) = get_anim(TimelineProperty::TypewriterProgress) {
                if let WidgetKind::DialoguePanel {
                    ref rich_text,
                    ref mut visible_chars,
                    ..
                } = cmd.kind
                {
                    *visible_chars =
                        ((rich_text.chars().count() as f32) * tp.clamp(0.0, 1.0)).round() as usize;
                }
            }
        }

        list.sort_by_key(|c| c.z_index);
        let mut tel = self.telemetry;
        tel.logical_widgets = logical_widgets;
        tel.visible_widgets = visible_widgets;
        tel.rendered_commands = list.len();
        tel.layout_us = t0.elapsed().as_micros() as u64;
        (list, tel)
    }

    /// Hit-tests `draw_list` back-to-front respecting `HitTestVisibility`, `enabled`, `clip_rect`,
    /// chamfer/polygon shapes, and active modal layer focus trapping (`WS11`).
    pub fn hit_test_interactive(
        &self,
        draw_list: &[UiDrawCommand],
        x: f32,
        y: f32,
    ) -> Option<WidgetId> {
        let min_z = self
            .layers
            .layers
            .iter()
            .enumerate()
            .rev()
            .find(|(_, l)| l.traps_focus)
            .map(|(idx, _)| ((idx + 1) as i32) * 500)
            .unwrap_or(i32::MIN);

        for cmd in draw_list.iter().rev() {
            if cmd.z_index < min_z || !cmd.enabled {
                continue;
            }
            if matches!(
                cmd.hit_test_mode,
                HitTestVisibility::SelfHitTestInvisible | HitTestVisibility::HitTestInvisible
            ) {
                continue;
            }
            if matches!(cmd.kind, WidgetKind::HudLayer | WidgetKind::Canvas | WidgetKind::Spacer) {
                continue;
            }
            if let Some(clip) = cmd.clip_rect {
                if !clip.contains_point(x, y) {
                    continue;
                }
            }
            let hit = match &cmd.kind {
                WidgetKind::Shape { kind, .. } => kind.hit_test_point(cmd.resolved_rect, x, y),
                _ if !cmd.style.custom_polygon.is_empty() => {
                    let pts: Vec<[f32; 2]> = cmd
                        .style
                        .custom_polygon
                        .iter()
                        .map(|p| [p[0] * cmd.resolved_rect.width, p[1] * cmd.resolved_rect.height])
                        .collect();
                    ShapeKind::Polygon { points: pts }.hit_test_point(cmd.resolved_rect, x, y)
                }
                _ => cmd.resolved_rect.contains_point(x, y),
            };
            if hit {
                return Some(cmd.widget_id);
            }
        }
        None
    }

    /// Routes pointer movement, hover enter/leave transitions, drag move, and `DragonInput` consumption (`WS10`, `WS11`).
    pub fn route_pointer_move(
        &mut self,
        draw_list: &[UiDrawCommand],
        x: f32,
        y: f32,
        ctx: Option<&EngineContext>,
    ) -> Option<WidgetId> {
        self.pointer_pos = [x, y];
        let hit = self
            .pointer_captured_by
            .or_else(|| self.hit_test_interactive(draw_list, x, y));

        if hit != self.focus.hovered {
            if let Some(old_id) = self.focus.hovered {
                self.states
                    .entry(old_id)
                    .or_default()
                    .standard_flags = self
                    .states
                    .get(&old_id)
                    .map(|s| s.standard_flags.without(WidgetStateFlags::HOVERED))
                    .unwrap_or_default();
                let payload = UiEventPayload {
                    pointer_pos: Some([x, y]),
                    ..Default::default()
                };
                self.dispatch_canonical_event(
                    old_id,
                    CanonicalUiEventType::OnPointerLeave,
                    &payload,
                    ctx,
                );
                self.dispatch_canonical_event(
                    old_id,
                    CanonicalUiEventType::OnHoverEnd,
                    &payload,
                    ctx,
                );
                if self.active_drag.is_some() {
                    self.dispatch_canonical_event(
                        old_id,
                        CanonicalUiEventType::OnDragLeave,
                        &payload,
                        ctx,
                    );
                }
            }
            self.focus.hovered = hit;
            if let Some(new_id) = hit {
                self.states
                    .entry(new_id)
                    .or_default()
                    .standard_flags = self
                    .states
                    .get(&new_id)
                    .map(|s| s.standard_flags.with(WidgetStateFlags::HOVERED))
                    .unwrap_or(WidgetStateFlags::HOVERED);
                let payload = UiEventPayload {
                    pointer_pos: Some([x, y]),
                    ..Default::default()
                };
                self.dispatch_canonical_event(
                    new_id,
                    CanonicalUiEventType::OnPointerEnter,
                    &payload,
                    ctx,
                );
                self.dispatch_canonical_event(
                    new_id,
                    CanonicalUiEventType::OnHoverStart,
                    &payload,
                    ctx,
                );
                if let Some((_, ref drag)) = self.active_drag.clone() {
                    self.dispatch_canonical_event(
                        new_id,
                        CanonicalUiEventType::OnDragEnter,
                        &UiEventPayload {
                            pointer_pos: Some([x, y]),
                            drag_payload: Some(drag.clone()),
                            ..Default::default()
                        },
                        ctx,
                    );
                }
            }
        }

        if let Some(target_id) = hit {
            let payload = UiEventPayload {
                pointer_pos: Some([x, y]),
                ..Default::default()
            };
            self.dispatch_canonical_event(
                target_id,
                CanonicalUiEventType::OnPointerMove,
                &payload,
                ctx,
            );
        }
        self.flush_deferred_mutations();
        hit
    }

    /// Routes pointer press/release, click/double-click/right-click, pointer capture, drag drop,
    /// focus transfer, and returns `true` when consumed by UI (blocking accidental 3D clicks!).
    pub fn route_pointer_button(
        &mut self,
        draw_list: &[UiDrawCommand],
        x: f32,
        y: f32,
        button: PointerButton,
        pressed: bool,
        ctx: Option<&EngineContext>,
    ) -> bool {
        self.pointer_pos = [x, y];
        let hit = self
            .pointer_captured_by
            .or_else(|| self.hit_test_interactive(draw_list, x, y));

        let modal_blocks = self.blocks_gameplay_input();
        let Some(target_id) = hit else {
            if pressed {
                self.focus.set_focus(None);
                if self.active_drag.take().is_some() {
                    self.pointer_captured_by = None;
                }
            } else {
                self.focus.pressed = None;
                self.pointer_captured_by = None;
                if let Some((src_wid, _)) = self.active_drag.take() {
                    let cancel_payload = UiEventPayload {
                        pointer_pos: Some([x, y]),
                        ..Default::default()
                    };
                    self.dispatch_canonical_event(
                        src_wid,
                        CanonicalUiEventType::OnDragCancel,
                        &cancel_payload,
                        ctx,
                    );
                    self.flush_deferred_mutations();
                    return true;
                }
            }
            return modal_blocks;
        };

        let payload = UiEventPayload {
            pointer_pos: Some([x, y]),
            ..Default::default()
        };

        if pressed {
            self.focus.pressed = Some(target_id);
            if self.focus.focused != Some(target_id) {
                if let Some(prev) = self.focus.focused {
                    self.dispatch_canonical_event(
                        prev,
                        CanonicalUiEventType::OnFocusLost,
                        &payload,
                        ctx,
                    );
                }
                self.focus.set_focus(Some(target_id));
                self.dispatch_canonical_event(
                    target_id,
                    CanonicalUiEventType::OnFocus,
                    &payload,
                    ctx,
                );
            }
            self.pointer_captured_by = Some(target_id);
            self.dispatch_canonical_event(
                target_id,
                CanonicalUiEventType::OnPointerDown,
                &payload,
                ctx,
            );
        } else {
            self.dispatch_canonical_event(
                target_id,
                CanonicalUiEventType::OnPointerUp,
                &payload,
                ctx,
            );
            let was_pressed_here = self.focus.pressed == Some(target_id);
            self.focus.pressed = None;
            self.pointer_captured_by = None;

            // Handle Drag & Drop completion (`WS16`)
            if let Some((src_wid, drag_payload)) = self.active_drag.take() {
                if let Some(drop_wid) = self.hit_test_interactive(draw_list, x, y) {
                    self.complete_validated_drop(src_wid, drop_wid, drag_payload, ctx);
                } else {
                    self.dispatch_canonical_event(
                        src_wid,
                        CanonicalUiEventType::OnDragCancel,
                        &payload,
                        ctx,
                    );
                }
                self.flush_deferred_mutations();
                return true;
            }

            if was_pressed_here {
                let evt = match button {
                    PointerButton::Primary => CanonicalUiEventType::OnClick,
                    PointerButton::Secondary => CanonicalUiEventType::OnRightClick,
                    PointerButton::Middle => CanonicalUiEventType::OnMiddleClick,
                };
                let default_prevented =
                    self.dispatch_canonical_event(target_id, evt, &payload, ctx);

                if button == PointerButton::Primary {
                    if let Some((last_id, last_t)) = self.last_click_widget {
                        if last_id == target_id && (self.clock_s - last_t) <= 0.35 {
                            self.dispatch_canonical_event(
                                target_id,
                                CanonicalUiEventType::OnDoubleClick,
                                &payload,
                                ctx,
                            );
                        }
                    }
                    self.last_click_widget = Some((target_id, self.clock_s));

                    if !default_prevented {
                        let hit_rect = draw_list
                            .iter()
                            .find(|c| c.widget_id == target_id)
                            .map(|c| c.resolved_rect);
                        self.execute_default_widget_activation(target_id, hit_rect, ctx);
                    }
                }
            }
        }

        self.flush_deferred_mutations();
        true
    }

    /// Starts a typed Drag & Drop operation (`WS16`).
    pub fn begin_drag(
        &mut self,
        source_widget: WidgetId,
        payload: TypedDragPayload,
        ctx: Option<&EngineContext>,
    ) {
        self.states
            .entry(source_widget)
            .or_default()
            .standard_flags = WidgetStateFlags::DRAGGING;
        self.active_drag = Some((source_widget, payload.clone()));
        self.dispatch_canonical_event(
            source_widget,
            CanonicalUiEventType::OnDragStart,
            &UiEventPayload {
                pointer_pos: Some(self.pointer_pos),
                drag_payload: Some(payload),
                ..Default::default()
            },
            ctx,
        );
        self.flush_deferred_mutations();
    }

    fn complete_validated_drop(
        &mut self,
        src_wid: WidgetId,
        drop_wid: WidgetId,
        drag: TypedDragPayload,
        ctx: Option<&EngineContext>,
    ) {
        if let Some(sm) = self.states.get_mut(&src_wid) {
            sm.standard_flags = sm.standard_flags.without(WidgetStateFlags::DRAGGING);
        }
        let drop_widget = self.find_widget(drop_wid).cloned();
        let mut accepted = false;

        if let Some(dw) = drop_widget {
            match (&drag, &dw.kind) {
                (
                    TypedDragPayload::InventoryItem {
                        container_id,
                        slot_index,
                        item_id,
                        quantity,
                        split_half,
                    },
                    WidgetKind::Slot {
                        slot_index: dst_slot,
                        item_id: dst_item,
                        ..
                    },
                ) => {
                    accepted = true;
                    if *split_half && *quantity > 1 && dst_item.is_none() {
                        self.pending_commands
                            .push(UiGameplayCommand::SplitInventoryStack {
                                from_slot: *slot_index,
                                to_slot: *dst_slot,
                                quantity: quantity / 2,
                            });
                    } else if dst_item.as_deref() == Some(item_id.as_str())
                        && slot_index != dst_slot
                    {
                        self.pending_commands
                            .push(UiGameplayCommand::MergeInventoryStack {
                                from_slot: *slot_index,
                                to_slot: *dst_slot,
                                quantity: *quantity,
                            });
                    } else if dw.semantic_tag.as_deref() == Some("UI.Slot.Equipment") {
                        self.pending_commands
                            .push(UiGameplayCommand::EquipFromInventory {
                                from_slot: *slot_index,
                                equip_slot: dw.name.clone(),
                                item_id: item_id.clone(),
                            });
                    } else {
                        self.pending_commands
                            .push(UiGameplayCommand::MoveOrSwapInventorySlot {
                                from_container: container_id.clone(),
                                from_slot: *slot_index,
                                to_container: "player_inventory".into(),
                                to_slot: *dst_slot,
                            });
                    }
                }
                (
                    TypedDragPayload::AbilityAsset { ability_id, .. },
                    WidgetKind::AbilitySlot { slot_index, .. },
                ) => {
                    accepted = true;
                    self.pending_commands
                        .push(UiGameplayCommand::AssignHotbarAbility {
                            hotbar_slot: *slot_index,
                            ability_id: ability_id.clone(),
                        });
                }
                _ => {}
            }
        }

        let evt_payload = UiEventPayload {
            pointer_pos: Some(self.pointer_pos),
            drag_payload: Some(drag),
            bool_value: Some(accepted),
            ..Default::default()
        };
        if accepted {
            self.dispatch_canonical_event(
                drop_wid,
                CanonicalUiEventType::OnDrop,
                &evt_payload,
                ctx,
            );
            self.dispatch_canonical_event(
                src_wid,
                CanonicalUiEventType::OnDragEnd,
                &evt_payload,
                ctx,
            );
        } else {
            self.dispatch_canonical_event(
                src_wid,
                CanonicalUiEventType::OnDragCancel,
                &evt_payload,
                ctx,
            );
        }
    }

    /// Keyboard & Gamepad focus navigation without mouse (`WS18`).
    pub fn route_navigation(
        &mut self,
        dir: NavDirection,
        ctx: Option<&EngineContext>,
    ) -> Option<WidgetId> {
        let active_screen_id = self.layers.layers.last().map(|l| l.id.clone());
        if matches!(dir, NavDirection::Cancel) {
            if let Some(top_id) = active_screen_id {
                self.pop_layer(&top_id);
                return self.focus.focused;
            }
        }
        if matches!(dir, NavDirection::Confirm) {
            if let Some(fid) = self.focus.focused {
                let default_prevented = self.dispatch_canonical_event(
                    fid,
                    CanonicalUiEventType::OnSubmit,
                    &UiEventPayload::default(),
                    ctx,
                );
                if !default_prevented {
                    self.execute_default_widget_activation(fid, None, ctx);
                }
                self.flush_deferred_mutations();
                return Some(fid);
            }
        }

        let nav_evt = match dir {
            NavDirection::Up => CanonicalUiEventType::OnNavigateUp,
            NavDirection::Down => CanonicalUiEventType::OnNavigateDown,
            NavDirection::Left => CanonicalUiEventType::OnNavigateLeft,
            NavDirection::Right => CanonicalUiEventType::OnNavigateRight,
            _ => CanonicalUiEventType::OnNavigationEnter,
        };
        if let Some(prev) = self.focus.focused {
            self.dispatch_canonical_event(prev, nav_evt, &UiEventPayload::default(), ctx);
            self.dispatch_canonical_event(
                prev,
                CanonicalUiEventType::OnFocusLost,
                &UiEventPayload::default(),
                ctx,
            );
        }

        let target_tree_next = if let Some(ref sid) = active_screen_id {
            self.screens
                .get(sid)
                .and_then(|st| self.focus.navigate(st, dir))
        } else {
            self.focus.navigate(&self.tree, dir)
        };

        if let Some(next_id) = target_tree_next {
            self.dispatch_canonical_event(
                next_id,
                CanonicalUiEventType::OnFocus,
                &UiEventPayload::default(),
                ctx,
            );
        }
        self.flush_deferred_mutations();
        target_tree_next
    }

    /// 3D world-space planar UI raycast & click routing (`WS03`).
    pub fn raycast_world_surface(
        &self,
        ray_origin: [f32; 3],
        ray_dir: [f32; 3],
    ) -> Option<(usize, WorldRayHit, WidgetId)> {
        for (idx, (surf, tree)) in self.world_surfaces.iter().enumerate() {
            let cmds = tree.build_draw_list(surf.pixel_width, surf.pixel_height);
            if let Some((hit, wid)) = surf.raycast_widget(ray_origin, ray_dir, &cmds) {
                return Some((idx, hit, wid));
            }
        }
        None
    }

    /// Dispatches `event_type` through **`Capture -> Target -> Bubble`** across the owning tree's
    /// ancestor hierarchy, executing declarative `WidgetEventRule`s and returning `true` if `PreventDefault` fired.
    pub fn dispatch_canonical_event(
        &mut self,
        target: WidgetId,
        event_type: CanonicalUiEventType,
        payload: &UiEventPayload,
        ctx: Option<&EngineContext>,
    ) -> bool {
        let t0 = Instant::now();
        let (owner_screen, path) = self.resolve_ancestor_path(target);
        if path.is_empty() {
            return false;
        }

        let mut stopped = false;
        let mut default_prevented = false;

        // 1. CAPTURE PHASE (root -> parent)
        for &wid in &path[..path.len().saturating_sub(1)] {
            self.execute_widget_rules(
                owner_screen.as_deref(),
                wid,
                target,
                event_type,
                true,
                "Capture",
                payload,
                ctx,
                &mut stopped,
                &mut default_prevented,
            );
            if stopped {
                self.telemetry.event_dispatch_us = t0.elapsed().as_micros() as u64;
                return default_prevented;
            }
        }

        // 2. TARGET PHASE
        self.execute_widget_rules(
            owner_screen.as_deref(),
            target,
            target,
            event_type,
            false,
            "Target",
            payload,
            ctx,
            &mut stopped,
            &mut default_prevented,
        );
        if stopped {
            self.telemetry.event_dispatch_us = t0.elapsed().as_micros() as u64;
            return default_prevented;
        }

        // 3. BUBBLE PHASE (parent -> root)
        for &wid in path[..path.len().saturating_sub(1)].iter().rev() {
            self.execute_widget_rules(
                owner_screen.as_deref(),
                wid,
                target,
                event_type,
                false,
                "Bubble",
                payload,
                ctx,
                &mut stopped,
                &mut default_prevented,
            );
            if stopped {
                break;
            }
        }

        self.telemetry.event_dispatch_us = t0.elapsed().as_micros() as u64;
        default_prevented
    }

    #[allow(clippy::too_many_arguments)]
    fn execute_widget_rules(
        &mut self,
        owner_screen: Option<&str>,
        current_wid: WidgetId,
        target_wid: WidgetId,
        event_type: CanonicalUiEventType,
        in_capture: bool,
        phase_name: &str,
        payload: &UiEventPayload,
        ctx: Option<&EngineContext>,
        stopped: &mut bool,
        default_prevented: &mut bool,
    ) {
        let Some((w_name, rules)) = self
            .find_widget(current_wid)
            .map(|w| (w.name.clone(), w.event_rules.clone()))
        else {
            return;
        };

        if self.record_event_trace && (phase_name == "Target" || !rules.is_empty()) {
            self.trace_seq += 1;
            if self.event_trace.len() >= 128 {
                self.event_trace.remove(0);
            }
            self.event_trace.push(UiEventTraceEntry {
                sequence: self.trace_seq,
                event_type,
                target_widget: target_wid,
                current_widget: current_wid,
                phase: phase_name.to_string(),
                stopped: *stopped,
            });
        }

        for rule in rules {
            if rule.event_type != event_type || rule.capture_phase != in_capture {
                continue;
            }
            for action in rule.actions {
                match action {
                    UiEventBindingAction::StopPropagation => {
                        *stopped = true;
                    }
                    UiEventBindingAction::PreventDefault => {
                        *default_prevented = true;
                    }
                    UiEventBindingAction::PlayUiAnimation { clip_name } => {
                        self.timeline.play_clip(clip_name, 1.0);
                    }
                    UiEventBindingAction::PlayAudioCue { cue_id } => {
                        if let Some(c) = ctx {
                            c.emit_canonical_event(
                                "audio.play_ui_cue",
                                "DragonUI",
                                &serde_json::json!({ "cue": cue_id, "widget": w_name }),
                            );
                        }
                    }
                    UiEventBindingAction::BlueprintGraphEvent { event_node } => {
                        if let Some(c) = ctx {
                            c.emit_canonical_event(
                                format!("ui.graph.{}", event_node),
                                "DragonUI",
                                &serde_json::json!({
                                    "widget_id": current_wid.to_string(),
                                    "widget_name": w_name,
                                    "event_node": event_node,
                                    "float_value": payload.float_value,
                                    "bool_value": payload.bool_value,
                                    "text": payload.text,
                                }),
                            );
                        }
                    }
                    UiEventBindingAction::GameplayCommand { command, argument } => {
                        match command.as_str() {
                            "open_screen" => {
                                self.deferred_mutations.push(DeferredTreeMutation::OpenScreen(
                                    argument,
                                    UiLayerKind::Menu,
                                ));
                            }
                            "open_modal" => {
                                self.deferred_mutations.push(DeferredTreeMutation::OpenScreen(
                                    argument,
                                    UiLayerKind::Modal,
                                ));
                            }
                            "close_screen" => {
                                self.deferred_mutations
                                    .push(DeferredTreeMutation::CloseScreen(argument));
                            }
                            "destroy_widget" => {
                                self.deferred_mutations
                                    .push(DeferredTreeMutation::DestroyWidget(current_wid));
                            }
                            "activate_ability" => {
                                if let Ok(slot) = argument.parse::<u32>() {
                                    self.pending_commands.push(
                                        UiGameplayCommand::ActivateAbilitySlot { slot_index: slot },
                                    );
                                }
                            }
                            "dialogue_choice" => {
                                if let Ok(idx) = argument.parse::<usize>() {
                                    self.pending_commands.push(
                                        UiGameplayCommand::SelectDialogueChoice {
                                            choice_index: idx,
                                        },
                                    );
                                }
                            }
                            _ => {
                                self.pending_commands.push(UiGameplayCommand::CustomHook {
                                    hook_name: command,
                                    payload: serde_json::json!({ "arg": argument, "widget": w_name }),
                                });
                            }
                        }
                    }
                    UiEventBindingAction::SetWidgetProperty {
                        target_widget_name,
                        property,
                        value,
                    } => {
                        self.deferred_mutations
                            .push(DeferredTreeMutation::SetWidgetProperty {
                                screen: owner_screen.map(|s| s.to_string()),
                                widget_name: target_widget_name.unwrap_or_else(|| w_name.clone()),
                                property,
                                value,
                            });
                    }
                    UiEventBindingAction::EmitCustomEvent { topic, payload: p } => {
                        if let Some(c) = ctx {
                            c.emit_canonical_event(&topic, "DragonUI", &p);
                        }
                        self.pending_commands.push(UiGameplayCommand::CustomHook {
                            hook_name: topic,
                            payload: p,
                        });
                    }
                }
            }
        }
    }

    fn execute_default_widget_activation(
        &mut self,
        widget_id: WidgetId,
        resolved_rect: Option<crate::UiRect>,
        ctx: Option<&EngineContext>,
    ) {
        let ptr_y = self.pointer_pos[1];
        let Some(w) = self.find_widget_mut(widget_id) else {
            return;
        };
        let w_name = w.name.clone();
        let w_rect = resolved_rect.unwrap_or(w.rect);
        let bindings = w.bindings.clone();
        match &mut w.kind {
            WidgetKind::Button {
                label,
                on_click_hook,
            } => {
                let hook = on_click_hook.clone();
                let lbl = label.clone();
                if !hook.is_empty() {
                    if let Some(c) = ctx {
                        c.emit_canonical_event(
                            &hook,
                            "DragonUI",
                            &serde_json::json!({
                                "widget_id": widget_id.to_string(),
                                "name": w_name,
                                "label": lbl
                            }),
                        );
                    }
                    self.pending_commands.push(UiGameplayCommand::CustomHook {
                        hook_name: hook,
                        payload: serde_json::json!({ "widget": w_name, "label": lbl }),
                    });
                }
            }
            WidgetKind::DialoguePanel {
                choices,
                selected_choice,
                ..
            } => {
                if !choices.is_empty() {
                    let choice_base_y =
                        (w_rect.y + w_rect.height) - ((choices.len() as f32) * 28.0 + 10.0);
                    if ptr_y >= choice_base_y - 2.0 {
                        let idx = (((ptr_y - choice_base_y) / 27.0).floor().max(0.0) as usize)
                            .min(choices.len() - 1);
                        if choices[idx].1 {
                            *selected_choice = idx;
                            self.pending_commands
                                .push(UiGameplayCommand::SelectDialogueChoice {
                                    choice_index: idx,
                                });
                        }
                    } else {
                        self.pending_commands.push(UiGameplayCommand::CustomHook {
                            hook_name: "ui.dialogue.advance".into(),
                            payload: serde_json::json!({ "widget": w_name }),
                        });
                    }
                } else {
                    self.pending_commands.push(UiGameplayCommand::CustomHook {
                        hook_name: "ui.dialogue.advance".into(),
                        payload: serde_json::json!({ "widget": w_name }),
                    });
                }
            }
            WidgetKind::ListView {
                items,
                selected_index,
                on_select_hook,
            } => {
                if !items.is_empty() {
                    let rel_y = (ptr_y - (w_rect.y + 6.0)).max(0.0);
                    let idx = ((rel_y / 28.0).floor() as usize).min(items.len() - 1);
                    *selected_index = idx;
                    let hook = if on_select_hook.is_empty() {
                        "ui.list.select".to_string()
                    } else {
                        on_select_hook.clone()
                    };
                    let item_str = items[idx].clone();
                    self.pending_commands.push(UiGameplayCommand::CustomHook {
                        hook_name: hook,
                        payload: serde_json::json!({
                            "widget": w_name,
                            "index": idx,
                            "item": item_str
                        }),
                    });
                }
            }
            WidgetKind::VirtualizedList {
                total_items,
                item_height,
                scroll_offset_y,
            } => {
                if *total_items > 0 {
                    let rh = item_height.max(16.0);
                    let rel_y = (ptr_y - w_rect.y + *scroll_offset_y).max(0.0);
                    let idx = ((rel_y / rh).floor() as usize).min(*total_items - 1);
                    self.pending_commands.push(UiGameplayCommand::CustomHook {
                        hook_name: "ui.vlist.select".into(),
                        payload: serde_json::json!({
                            "widget": w_name,
                            "index": idx
                        }),
                    });
                }
            }
            WidgetKind::Slot {
                slot_index,
                item_id,
                count,
                ..
            } => {
                let sidx = *slot_index;
                let iid = item_id.clone();
                let cnt = *count;
                self.pending_commands.push(UiGameplayCommand::CustomHook {
                    hook_name: "ui.inventory.select_slot".into(),
                    payload: serde_json::json!({
                        "widget": w_name,
                        "slot_index": sidx,
                        "item_id": iid,
                        "count": cnt
                    }),
                });
            }
            WidgetKind::Checkbox {
                checked,
                label,
                on_toggle_hook,
            } => {
                *checked = !*checked;
                let new_val = *checked;
                let hook = on_toggle_hook.clone();
                let lbl = label.clone();
                for b in &bindings {
                    if b.mode == crate::binding::BindingMode::TwoWay {
                        self.viewmodel
                            .write_two_way(&b.path, serde_json::json!(new_val));
                    }
                }
                if !hook.is_empty() {
                    if let Some(c) = ctx {
                        c.emit_canonical_event(
                            &hook,
                            "DragonUI",
                            &serde_json::json!({ "name": w_name, "label": lbl, "checked": new_val }),
                        );
                    }
                }
            }
            WidgetKind::ToggleSwitch {
                on,
                on_toggle_hook,
                ..
            } => {
                *on = !*on;
                let new_val = *on;
                let hook = on_toggle_hook.clone();
                for b in &bindings {
                    if b.mode == crate::binding::BindingMode::TwoWay {
                        self.viewmodel
                            .write_two_way(&b.path, serde_json::json!(new_val));
                    }
                }
                if !hook.is_empty() {
                    if let Some(c) = ctx {
                        c.emit_canonical_event(
                            &hook,
                            "DragonUI",
                            &serde_json::json!({ "name": w_name, "on": new_val }),
                        );
                    }
                }
            }
            WidgetKind::Accordion { expanded, .. } => {
                *expanded = !*expanded;
            }
            WidgetKind::AbilitySlot { slot_index, .. } => {
                let slot = *slot_index;
                self.pending_commands
                    .push(UiGameplayCommand::ActivateAbilitySlot { slot_index: slot });
            }
            _ => {}
        }
        self.paint_compiler.invalidate();
    }

    fn flush_deferred_mutations(&mut self) {
        if self.deferred_mutations.is_empty() {
            return;
        }
        let batch = std::mem::take(&mut self.deferred_mutations);
        for m in batch {
            match m {
                DeferredTreeMutation::OpenScreen(name, kind) => {
                    self.push_layer(name, kind);
                }
                DeferredTreeMutation::CloseScreen(name) => {
                    self.pop_layer(&name);
                }
                DeferredTreeMutation::DestroyWidget(wid) => {
                    if self.focus.hovered == Some(wid) {
                        self.focus.hovered = None;
                    }
                    if self.focus.focused == Some(wid) {
                        self.focus.set_focus(None);
                    }
                    if self.focus.pressed == Some(wid) {
                        self.focus.pressed = None;
                    }
                    if self.pointer_captured_by == Some(wid) {
                        self.pointer_captured_by = None;
                    }
                    self.states.remove(&wid);
                    self.tree.remove_widget(wid);
                    for st in self.screens.values_mut() {
                        st.remove_widget(wid);
                    }
                    self.paint_compiler.invalidate();
                }
                DeferredTreeMutation::SetWidgetProperty {
                    screen,
                    widget_name,
                    property,
                    value,
                } => {
                    let target_tree = screen
                        .as_deref()
                        .and_then(|s| self.screens.get_mut(s))
                        .unwrap_or(&mut self.tree);
                    if let Some(w) = target_tree
                        .widgets
                        .values_mut()
                        .find(|w| w.name == widget_name)
                    {
                        match property.as_str() {
                            "visible" => {
                                if let Some(b) = value.as_bool() {
                                    w.visible = b;
                                }
                            }
                            "enabled" => {
                                if let Some(b) = value.as_bool() {
                                    w.enabled = b;
                                }
                            }
                            "opacity" => {
                                if let Some(f) = value.as_f64() {
                                    w.style.opacity = (f as f32).clamp(0.0, 1.0);
                                }
                            }
                            "text" => {
                                if let Some(s) = value.as_str() {
                                    match &mut w.kind {
                                        WidgetKind::Text { content, .. }
                                        | WidgetKind::RichText { content, .. } => {
                                            *content = s.to_string()
                                        }
                                        WidgetKind::Button { label, .. } => *label = s.to_string(),
                                        _ => {}
                                    }
                                }
                            }
                            _ => {}
                        }
                        self.paint_compiler.invalidate();
                    }
                }
            }
        }
    }

    fn resolve_ancestor_path(&self, target: WidgetId) -> (Option<String>, Vec<WidgetId>) {
        if self.tree.widgets.contains_key(&target) {
            return (None, ancestor_path(&self.tree, target));
        }
        for (sname, st) in &self.screens {
            if st.widgets.contains_key(&target) {
                return (Some(sname.clone()), ancestor_path(st, target));
            }
        }
        (None, Vec::new())
    }

    pub fn find_widget(&self, id: WidgetId) -> Option<&crate::Widget> {
        self.tree
            .widgets
            .get(&id)
            .or_else(|| self.screens.values().find_map(|st| st.widgets.get(&id)))
    }

    pub fn find_widget_mut(&mut self, id: WidgetId) -> Option<&mut crate::Widget> {
        if self.tree.widgets.contains_key(&id) {
            return self.tree.widgets.get_mut(&id);
        }
        for st in self.screens.values_mut() {
            if st.widgets.contains_key(&id) {
                return st.widgets.get_mut(&id);
            }
        }
        None
    }
}

fn apply_mvvm_to_tree(
    vm: &MvvmViewModelStore,
    dirty_paths: &HashSet<String>,
    tree: &mut UiTree,
    states: &mut HashMap<WidgetId, WidgetStateMachine>,
) -> usize {
    let mut updated = 0usize;
    // Also mirror scalar floats/texts into legacy `tree.data` for backward compatibility
    for p in dirty_paths {
        if let Some(f) = vm.get_f32(p) {
            tree.data.floats.insert(p.clone(), f);
        }
        if let Some(t) = vm.get_text(p) {
            tree.data.texts.insert(p.clone(), t);
        }
    }

    for w in tree.widgets.values_mut() {
        let mut touched = false;
        if let Some(ref legacy_key) = w.binding_key {
            if dirty_paths.contains(legacy_key) {
                touched = true;
            }
        }
        for spec in &w.bindings {
            let denom_dirty = match &spec.converter {
                crate::advanced_system::BindingConverter::DivideByPath(d) => {
                    dirty_paths.contains(d)
                }
                _ => false,
            };
            if !dirty_paths.contains(&spec.path) && !denom_dirty {
                continue;
            }
            touched = true;
            match spec.target {
                BindingTargetProperty::Value => {
                    if let Some(v) = vm.evaluate_float(spec) {
                        match &mut w.kind {
                            WidgetKind::ProgressBar { value, .. }
                            | WidgetKind::RadialGauge { value, .. }
                            | WidgetKind::Slider { value, .. }
                            | WidgetKind::Knob { value, .. } => *value = v,
                            WidgetKind::GaugeBar { config } => config.value = v,
                            WidgetKind::TargetPanel { hp, .. }
                            | WidgetKind::EnemyNameplate { hp, .. } => *hp = v,
                            WidgetKind::ComboCounter { hits, .. } => *hits = v.max(0.0) as u32,
                            _ => {}
                        }
                    }
                }
                BindingTargetProperty::MaxValue => {
                    if let Some(v) = vm.evaluate_float(spec) {
                        match &mut w.kind {
                            WidgetKind::ProgressBar { max, .. }
                            | WidgetKind::RadialGauge { max, .. } => *max = v.max(1.0),
                            WidgetKind::GaugeBar { config } => config.max = v.max(1.0),
                            WidgetKind::TargetPanel { max_hp, .. }
                            | WidgetKind::EnemyNameplate { max_hp, .. } => *max_hp = v.max(1.0),
                            _ => {}
                        }
                    }
                }
                BindingTargetProperty::TrailValue => {
                    if let Some(v) = vm.evaluate_float(spec) {
                        match &mut w.kind {
                            WidgetKind::GaugeBar { config } => config.trail_value = Some(v),
                            WidgetKind::TargetPanel { trail_hp, .. }
                            | WidgetKind::EnemyNameplate { trail_hp, .. } => *trail_hp = v,
                            _ => {}
                        }
                    }
                }
                BindingTargetProperty::ShieldValue => {
                    if let Some(v) = vm.evaluate_float(spec) {
                        if let WidgetKind::GaugeBar { config } = &mut w.kind {
                            config.shield_value = if v > 0.01 { Some(v) } else { None };
                        }
                    }
                }
                BindingTargetProperty::CooldownFrac => {
                    if let Some(v) = vm.evaluate_float(spec) {
                        if let WidgetKind::AbilitySlot {
                            cooldown_remaining,
                            ready,
                            ..
                        } = &mut w.kind
                        {
                            *cooldown_remaining = v.max(0.0);
                            *ready = *cooldown_remaining <= 0.01;
                        }
                    }
                }
                BindingTargetProperty::Text => {
                    if let Some(t) = vm.evaluate_text(spec) {
                        match &mut w.kind {
                            WidgetKind::Text { content, .. }
                            | WidgetKind::RichText { content, .. } => *content = t,
                            WidgetKind::Button { label, .. }
                            | WidgetKind::Checkbox { label, .. }
                            | WidgetKind::InteractionPrompt { label, .. } => *label = t,
                            WidgetKind::TargetPanel { target_name, .. } => *target_name = t,
                            WidgetKind::EnemyNameplate { name, .. } => *name = t,
                            WidgetKind::AbilityBanner { ability_name, .. } => *ability_name = t,
                            WidgetKind::QuestTracker { quest_title, .. } => *quest_title = t,
                            WidgetKind::DialoguePanel { rich_text, .. } => *rich_text = t,
                            WidgetKind::ComboCounter { rank_label, .. } => *rank_label = t,
                            _ => {}
                        }
                    }
                }
                BindingTargetProperty::Subtitle => {
                    if let Some(t) = vm.evaluate_text(spec) {
                        match &mut w.kind {
                            WidgetKind::NotificationToast { subtitle, .. } => *subtitle = t,
                            WidgetKind::DialoguePanel { speaker_name, .. } => *speaker_name = t,
                            WidgetKind::AbilityBanner { input_hint, .. } => *input_hint = t,
                            WidgetKind::InteractionPrompt { key_glyph, .. } => *key_glyph = t,
                            WidgetKind::CharacterPortrait { mood, .. } => *mood = t,
                            _ => {}
                        }
                    }
                }
                BindingTargetProperty::Visible => {
                    if let Some(b) = vm
                        .evaluate_float(spec)
                        .map(|f| f.abs() > 1e-5)
                        .or_else(|| vm.get_bool(&spec.path))
                    {
                        w.visible = b;
                    }
                }
                BindingTargetProperty::Enabled => {
                    if let Some(b) = vm
                        .evaluate_float(spec)
                        .map(|f| f.abs() > 1e-5)
                        .or_else(|| vm.get_bool(&spec.path))
                    {
                        w.enabled = b;
                    }
                }
                BindingTargetProperty::ImageAsset => {
                    if let Some(t) = vm.evaluate_text(spec) {
                        match &mut w.kind {
                            WidgetKind::Image { asset_path, .. } => *asset_path = t,
                            WidgetKind::Slot { icon, .. } => {
                                *icon = if t.is_empty() { None } else { Some(t) }
                            }
                            WidgetKind::AbilitySlot { icon_asset, .. } => *icon_asset = t,
                            WidgetKind::CharacterPortrait { portrait_asset, .. }
                            | WidgetKind::TargetPanel { portrait_asset, .. } => {
                                *portrait_asset = t
                            }
                            _ => {}
                        }
                    }
                }
                BindingTargetProperty::TintColor => {
                    if let Some(t) = vm.evaluate_text(spec) {
                        if let Some(c) = UiColor::from_hex(&t) {
                            w.style.background = c;
                        }
                    }
                }
                BindingTargetProperty::CustomState(slot) => {
                    if let Some(active) = vm.get_bool(&spec.path) {
                        states
                            .entry(w.id)
                            .or_default()
                            .set_custom_state(format!("Custom_{}", slot), active);
                    }
                }
                BindingTargetProperty::CollectionItems => {
                    if let Some(items) = vm.collections.get(&spec.path) {
                        match &mut w.kind {
                            WidgetKind::ListView {
                                items: dst_items, ..
                            } => {
                                *dst_items = items
                                    .iter()
                                    .map(|m| {
                                        m.get("label")
                                            .and_then(|v| v.as_str())
                                            .unwrap_or("Item")
                                            .to_string()
                                    })
                                    .collect();
                            }
                            WidgetKind::QuestTracker { objectives, .. } => {
                                *objectives = items
                                    .iter()
                                    .map(|m| {
                                        let desc = m
                                            .get("description")
                                            .or_else(|| m.get("label"))
                                            .and_then(|v| v.as_str())
                                            .unwrap_or("")
                                            .to_string();
                                        let cur = m
                                            .get("current")
                                            .and_then(|v| v.as_u64())
                                            .unwrap_or(0)
                                            as u32;
                                        let req = m
                                            .get("required")
                                            .and_then(|v| v.as_u64())
                                            .unwrap_or(1)
                                            as u32;
                                        let done = m
                                            .get("completed")
                                            .and_then(|v| v.as_bool())
                                            .unwrap_or(cur >= req);
                                        (desc, cur, req, done)
                                    })
                                    .collect();
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
        // Remove OneTime bindings after first push
        w.bindings
            .retain(|b| !(dirty_paths.contains(&b.path) && b.mode == crate::binding::BindingMode::OneTime));
        if touched {
            updated += 1;
        }
    }
    updated
}

fn tick_gauge_trails_and_states(
    tree: &mut UiTree,
    states: &mut HashMap<WidgetId, WidgetStateMachine>,
    dt: f32,
) {
    let decay_speed = 38.0 * dt.clamp(0.0, 0.1);
    for w in tree.widgets.values_mut() {
        match &mut w.kind {
            WidgetKind::GaugeBar { config } => {
                let cur_trail = config.trail_value.unwrap_or(config.value);
                if cur_trail > config.value + 0.05 {
                    let span = (config.max - config.min).abs().max(1.0);
                    config.trail_value =
                        Some((cur_trail - span * 0.55 * dt.clamp(0.0, 0.1)).max(config.value));
                } else {
                    config.trail_value = Some(config.value);
                }
                let is_crit = config.is_critical();
                let is_low = config.normalized(config.value) <= 0.45;
                let sm = states.entry(w.id).or_default();
                sm.set_custom_state("CriticalHealth", is_crit);
                sm.set_custom_state("LowHealth", is_low);
            }
            WidgetKind::TargetPanel {
                hp,
                trail_hp,
                max_hp,
                locked_on,
                ..
            } => {
                if *trail_hp > *hp + 0.05 {
                    *trail_hp = (*trail_hp - max_hp.max(1.0) * 0.55 * dt.clamp(0.0, 0.1)).max(*hp);
                } else {
                    *trail_hp = *hp;
                }
                states
                    .entry(w.id)
                    .or_default()
                    .set_custom_state("TargetLocked", *locked_on);
            }
            WidgetKind::EnemyNameplate {
                hp,
                trail_hp,
                max_hp,
                ..
            } => {
                if *trail_hp > *hp + 0.05 {
                    *trail_hp =
                        (*trail_hp - (max_hp.max(1.0) * 0.015 * decay_speed)).max(*hp);
                } else {
                    *trail_hp = *hp;
                }
            }
            WidgetKind::AbilitySlot { ready, .. } => {
                let sm = states.entry(w.id).or_default();
                sm.set_custom_state("AbilityReady", *ready);
                sm.set_custom_state("AbilityCooldown", !*ready);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::advanced_system::{
        BindingConverter, PropertyBindingSpec, UiAnimationClip, UiAnimationTrack, UiKeyframe,
        WidgetEventRule,
    };
    use crate::{Anchor, UiRect, Widget};

    #[test]
    fn dragon_ui_runtime_reports_gameplay_input_blocking_on_modals() {
        let mut ui = DragonUiRuntime::new();
        assert!(!ui.blocks_gameplay_input());
        ui.push_layer("inventory", UiLayerKind::Menu);
        assert!(ui.blocks_gameplay_input());
        ui.pop_layer("inventory");
        assert!(!ui.blocks_gameplay_input());
    }

    #[test]
    fn capture_target_bubble_propagation_and_safe_destroy_during_callback() {
        let mut ui = DragonUiRuntime::new();
        let win = ui.tree.add_root(Widget::new(
            "ContainerWin",
            WidgetKind::Panel { title: None },
            UiRect {
                x: 10.0,
                y: 10.0,
                width: 300.0,
                height: 200.0,
            },
        ));
        let mut btn = Widget::new(
            "SelfDestructBtn",
            WidgetKind::Button {
                label: "Click".into(),
                on_click_hook: String::new(),
            },
            UiRect {
                x: 20.0,
                y: 20.0,
                width: 120.0,
                height: 40.0,
            },
        );
        btn.event_rules.push(WidgetEventRule {
            event_type: CanonicalUiEventType::OnClick,
            capture_phase: false,
            actions: vec![
                UiEventBindingAction::GameplayCommand {
                    command: "destroy_widget".into(),
                    argument: String::new(),
                },
                UiEventBindingAction::StopPropagation,
            ],
        });
        let btn_id = ui.tree.add_child(win, btn);

        let cmds = ui.build_draw_list(1280.0, 720.0);
        assert!(ui.route_pointer_button(&cmds, 40.0, 40.0, PointerButton::Primary, true, None));
        assert!(ui.route_pointer_button(&cmds, 40.0, 40.0, PointerButton::Primary, false, None));
        // Widget safely destroyed via deferred queue without panic, and Bubble stopped!
        assert!(ui.tree.widgets.get(&btn_id).is_none());
        assert!(ui
            .event_trace
            .iter()
            .any(|t| t.event_type == CanonicalUiEventType::OnClick && t.phase == "Target"));
        assert!(!ui
            .event_trace
            .iter()
            .any(|t| t.event_type == CanonicalUiEventType::OnClick && t.phase == "Bubble"));
    }

    #[test]
    fn mvvm_incremental_binding_timeline_and_validated_drag_drop_commands() {
        let mut ui = DragonUiRuntime::new();
        let root = ui.tree.add_root(
            Widget::new(
                "HUD",
                WidgetKind::HudLayer,
                UiRect {
                    x: 0.0,
                    y: 0.0,
                    width: 1920.0,
                    height: 1080.0,
                },
            )
            .with_anchor(Anchor::Stretch),
        );
        let hp_widget = Widget::new(
            "HeroHP",
            WidgetKind::GaugeBar {
                config: crate::advanced_system::GaugeConfig::default(),
            },
            UiRect {
                x: 100.0,
                y: 30.0,
                width: 340.0,
                height: 24.0,
            },
        )
        .with_property_binding(PropertyBindingSpec {
            target: BindingTargetProperty::Value,
            path: "Player.Health".into(),
            mode: crate::binding::BindingMode::OneWay,
            converter: BindingConverter::Identity,
            fallback_text: None,
            fallback_float: None,
        })
        .with_property_binding(PropertyBindingSpec {
            target: BindingTargetProperty::MaxValue,
            path: "Player.MaxHealth".into(),
            mode: crate::binding::BindingMode::OneWay,
            converter: BindingConverter::Identity,
            fallback_text: None,
            fallback_float: None,
        });
        let hp_id = ui.tree.add_child(root, hp_widget);

        let slot0 = ui.tree.add_child(
            root,
            Widget::new(
                "InvSlot0",
                WidgetKind::Slot {
                    slot_index: 0,
                    item_id: Some("wpn.guitar".into()),
                    count: 1,
                    icon: None,
                },
                UiRect {
                    x: 100.0,
                    y: 200.0,
                    width: 64.0,
                    height: 64.0,
                },
            ),
        );
        let _slot1 = ui.tree.add_child(
            root,
            Widget::new(
                "InvSlot1",
                WidgetKind::Slot {
                    slot_index: 1,
                    item_id: None,
                    count: 0,
                    icon: None,
                },
                UiRect {
                    x: 180.0,
                    y: 200.0,
                    width: 64.0,
                    height: 64.0,
                },
            ),
        );

        ui.viewmodel.set_f32("Player.MaxHealth", 200.0);
        ui.viewmodel.set_f32("Player.Health", 35.0);
        ui.tree.animations.insert(
            "SlideIn".into(),
            UiAnimationClip {
                name: "SlideIn".into(),
                duration_s: 0.4,
                delay_s: 0.0,
                looping: false,
                ping_pong: false,
                tracks: vec![UiAnimationTrack {
                    widget_name: "HeroHP".into(),
                    property: TimelineProperty::PosX,
                    keyframes: vec![
                        UiKeyframe {
                            time_s: 0.0,
                            value: -100.0,
                            curve: crate::advanced_system::CurveMode::default(),
                            notify_event: None,
                        },
                        UiKeyframe {
                            time_s: 0.4,
                            value: 0.0,
                            curve: crate::advanced_system::CurveMode::default(),
                            notify_event: None,
                        },
                    ],
                }],
            },
        );
        ui.timeline.play_clip("SlideIn", 1.0);
        ui.tick(0.2);

        // CriticalHealth state auto-triggered since 35/200 = 17.5% <= 25%!
        assert!(ui
            .states
            .get(&hp_id)
            .unwrap()
            .has_custom_state("CriticalHealth"));

        // Second tick with no ViewModel changes performs 0 dirty pushes!
        ui.tick(0.25);
        assert_eq!(ui.telemetry.mvvm_dirty_updates, 0);

        // Validated Drag & Drop from InvSlot0 -> InvSlot1 emits command without mutating inventory directly
        let cmds = ui.build_draw_list(1920.0, 1080.0);
        ui.begin_drag(
            slot0,
            TypedDragPayload::InventoryItem {
                container_id: "player_inventory".into(),
                slot_index: 0,
                item_id: "wpn.guitar".into(),
                quantity: 1,
                split_half: false,
            },
            None,
        );
        ui.route_pointer_button(&cmds, 200.0, 220.0, PointerButton::Primary, false, None);
        let emitted = ui.drain_commands();
        assert_eq!(
            emitted,
            vec![UiGameplayCommand::MoveOrSwapInventorySlot {
                from_container: "player_inventory".into(),
                from_slot: 0,
                to_container: "player_inventory".into(),
                to_slot: 1,
            }]
        );
    }
}
