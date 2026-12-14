//! Winit ApplicationHandler, Main/External Window Event Loop & Multi-Window UI Renderer (pp/events.rs).

use crate::{
    blueprint_editor, gizmo, landscape_tools, material_editor, theme, ue5_panels, ui_designer,
    viewport_helpers, DetachablePanel, EditorApp, EditorMode, ExternalPanelWindow, GizmoTool,
};
use engine_core::world::EntityId;
use engine_render::vulkan_renderer::VulkanRenderer;
use glam::Vec3;
use serde_json::json;
use std::sync::Arc;
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{
    DeviceEvent, DeviceId, ElementState, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent,
};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};

fn update_pie_mouse_button_state(
    button: MouseButton,
    state: ElementState,
    left_mouse_down: &mut bool,
    right_mouse_down: &mut bool,
) {
    let down = state == ElementState::Pressed;
    match button {
        MouseButton::Left => *left_mouse_down = down,
        MouseButton::Right => *right_mouse_down = down,
        _ => {}
    }
}

impl EditorApp {
    /// Context-aware `Ctrl+Z` Undo across EVERY section of the engine (Scene, Blueprints, VFX, Materials, MetaSound, Anim, BT, UI, Settings).
    pub(crate) fn perform_undo(&mut self) {
        self.perform_universal_undo();
    }

    /// Context-aware `Ctrl+Y` / `Ctrl+Shift+Z` Redo across EVERY section of the engine.
    pub(crate) fn perform_redo(&mut self) {
        self.perform_universal_redo();
    }

    fn current_egui_modifiers(&self) -> egui::Modifiers {
        let ctrl = self.keys_held.contains(&KeyCode::ControlLeft)
            || self.keys_held.contains(&KeyCode::ControlRight);
        let shift = self.keys_held.contains(&KeyCode::ShiftLeft)
            || self.keys_held.contains(&KeyCode::ShiftRight);
        let alt = self.keys_held.contains(&KeyCode::AltLeft)
            || self.keys_held.contains(&KeyCode::AltRight);
        egui::Modifiers {
            alt,
            ctrl,
            shift,
            mac_cmd: false,
            command: ctrl,
        }
    }

    /// Returns true when the active mapping editor has taken ownership of a key press.
    fn route_enhanced_key(
        &self,
        key: engine_core::enhanced_input::InputKey,
        state: ElementState,
        synthesized: bool,
    ) -> bool {
        let pressed = state == ElementState::Pressed;
        if pressed && !self.pie_mouse_captured && !self.horror_main_menu.is_open() {
            if let super::editor_tabs::EditorTab::InputMappingContextEditor(context) =
                &self.active_tab
            {
                if crate::enhanced_input_editor::is_capturing_mapping_key(
                    &self.egui_ctx,
                    &self.current_project.content_dir(),
                    context,
                ) {
                    if !synthesized {
                        self.ctx
                            .enhanced_input
                            .write()
                            .last_pressed_key
                            .get_or_insert(key);
                    }
                    return true;
                }
            }
        }
        self.ctx.enhanced_input.write().set_digital(key, pressed);
        false
    }

    fn build_editor_ui(
        &mut self,
        screen_w: f32,
        screen_h: f32,
        pixels_per_point: f32,
    ) -> egui::FullOutput {
        let logical_w = screen_w / pixels_per_point;
        let logical_h = screen_h / pixels_per_point;
        let raw_input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(logical_w, logical_h),
            )),
            time: Some(self.app_start.elapsed().as_secs_f64()),
            modifiers: self.current_egui_modifiers(),
            events: std::mem::take(&mut self.egui_events),
            ..Default::default()
        };

        let gpu_name = self
            .renderer
            .as_ref()
            .map(|r| r.gpu_name.clone())
            .unwrap_or_else(|| "Vulkan GPU".into());
        let latest_metrics = self.ctx.profiler.latest();
        let level_name = self.ctx.world.read().level_name.clone();

        let egui_ctx = self.egui_ctx.clone();
        egui_ctx.run(raw_input, |ui_ctx| {
            self.sync_legacy_flags_to_tabs();
            self.draw_top_and_status_bars(ui_ctx, &level_name, &gpu_name, latest_metrics.as_ref());
            if self.active_tab == crate::app::editor_tabs::EditorTab::Level {
                self.draw_side_panels(ui_ctx, &level_name);
                self.draw_bottom_drawer(ui_ctx, &level_name, latest_metrics.as_ref());
                self.draw_floating_tool_windows(ui_ctx);
                self.draw_plugins_manager_window(ui_ctx);
                self.draw_dragonvault_window(ui_ctx);
                self.draw_viewport_overlay_and_modals(ui_ctx);
            } else {
                self.draw_active_document_tab(ui_ctx);
                self.draw_global_modals(ui_ctx);
                self.draw_plugins_manager_window(ui_ctx);
                self.draw_dragonvault_window(ui_ctx);
            }
            self.tick_universal_undo(ui_ctx);

            // Global Game Export & Packaging Settings Modal (accessible from any tab)
            let proj_dir = self.current_project.project_dir();
            if let Some(crate::export_dialog::ExportDialogAction::StartExport(settings)) =
                crate::export_dialog::draw_export_dialog(ui_ctx, &mut self.export_dialog, &proj_dir)
            {
                let job = self.start_project_export(settings);
                self.export_dialog.job = Some(job);
                self.ctx.logger.info(
                    "Export",
                    "Avviata esportazione e compilazione gioco standalone...",
                );
            }
        })
    }
    pub(crate) fn start_project_export(
        &self,
        settings: crate::packager::ExportSettings,
    ) -> crate::packager::SharedExportProgress {
        let remy_dir = Some(Self::resolve_remy_dir());
        let bp_lib = self.blueprints.read();
        let proj_ctx = crate::packager::ExportProjectContext {
            project_template: self.current_project.template.clone(),
            project_content_dir: Some(self.current_project.content_dir()),
            engine_settings: self.engine_settings.clone(),
            material_interactions: self.physics.material_interactions.clone(),
            active_widget_name: self.active_widget_name.clone(),
            remy_dir,
            #[cfg(feature = "plugin_prerendered_bg")]
            prerendered_bg: self
                .prerendered_bg
                .enabled
                .then(|| self.prerendered_bg.clone()),
        };
        crate::packager::start_async_export(
            settings,
            proj_ctx,
            &self.ctx,
            &bp_lib,
            &self.ui_widgets,
        )
    }

    /// Renders the UI for a popped-out native Windows OS window (`ExternalPanelWindow`).
    fn render_external_window(&mut self, win_id: WindowId) {
        let Some(mut ext) = self.external_windows.remove(&win_id) else {
            return;
        };
        let size = ext.window.inner_size();
        if size.width > 0 && size.height > 0 {
            let ppp = ext.window.scale_factor() as f32;
            let logical_w = size.width as f32 / ppp;
            let logical_h = size.height as f32 / ppp;
            let cur_mods = self.current_egui_modifiers();
            let raw_input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(logical_w, logical_h),
                )),
                time: Some(self.app_start.elapsed().as_secs_f64()),
                modifiers: cur_mods,
                events: std::mem::take(&mut ext.egui_events),
                ..Default::default()
            };
            let mut redock_clicked = false;
            let mut create_new_widget = false;
            let panel = ext.panel;
            let full_output = ext.egui_ctx.run(raw_input, |ui_ctx| {
                egui::TopBottomPanel::top("ext_win_bar")
                    .frame(
                        egui::Frame::none()
                            .fill(theme::UE5_BG_DARK)
                            .inner_margin(egui::Margin::symmetric(8.0, 5.0)),
                    )
                    .show(ui_ctx, |ui| {
                        ui.horizontal(|ui| {
                            ui.colored_label(
                                theme::UE5_ACCENT,
                                egui::RichText::new(panel.title()).strong(),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .add(
                                            egui::Button::new("Dock Back into Editor")
                                                .fill(theme::UE5_ADD_GREEN),
                                        )
                                        .clicked()
                                    {
                                        redock_clicked = true;
                                    }
                                },
                            );
                        });
                    });

                egui::CentralPanel::default()
                    .frame(
                        egui::Frame::none()
                            .fill(theme::UE5_PANEL)
                            .inner_margin(egui::Margin::same(8.0)),
                    )
                    .show(ui_ctx, |ui| match panel {
                        DetachablePanel::BlueprintEditor => {
                            let bp_names: Vec<String> =
                                self.blueprints.read().graphs.keys().cloned().collect();
                            ui.horizontal(|ui| {
                                egui::ComboBox::from_id_salt("ext_bp_switcher")
                                    .selected_text(&self.active_blueprint_name)
                                    .show_ui(ui, |ui| {
                                        for bn in &bp_names {
                                            ui.selectable_value(
                                                &mut self.active_blueprint_name,
                                                bn.clone(),
                                                bn,
                                            );
                                        }
                                    });
                            });
                            ui.separator();
                            self.bp_state.project_content_dir = self.current_project.content_dir();
                            let mut lib = self.blueprints.write();
                            if let Some(graph) = lib.graphs.get_mut(&self.active_blueprint_name) {
                                blueprint_editor::draw_blueprint_editor(
                                    ui,
                                    graph,
                                    &mut self.bp_state,
                                    &self.ctx,
                                );
                            }
                            drop(lib);
                            if self.bp_state.save_requested {
                                self.bp_state.save_requested = false;
                                self.save_current_project();
                                self.show_toast(format!(
                                    "💾 Salvato Blueprint '{}'",
                                    self.active_blueprint_name
                                ));
                            }
                        }
                        DetachablePanel::UiDesigner => {
                            let wnames: Vec<String> = self.ui_widgets.keys().cloned().collect();
                            ui.horizontal(|ui| {
                                ui.small("Widget:");
                                egui::ComboBox::from_id_salt("ext_ui_switcher")
                                    .selected_text(&self.active_widget_name)
                                    .show_ui(ui, |ui| {
                                        for wn in &wnames {
                                            if ui
                                                .selectable_value(
                                                    &mut self.active_widget_name,
                                                    wn.clone(),
                                                    wn,
                                                )
                                                .changed()
                                            {
                                                self.ui_designer_state.selected_widget = None;
                                            }
                                        }
                                    });
                                if ui
                                    .add(
                                        egui::Button::new("+ New Widget")
                                            .fill(theme::UE5_ADD_GREEN),
                                    )
                                    .clicked()
                                {
                                    create_new_widget = true;
                                }
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let is_graph = self.ui_designer_state.mode
                                            == ui_designer::WidgetEditorMode::Graph;
                                        if ui
                                            .add(egui::Button::new("  Graph  ").fill(if is_graph {
                                                theme::UE5_ACCENT
                                            } else {
                                                theme::UE5_HEADER
                                            }))
                                            .clicked()
                                        {
                                            self.ui_designer_state.mode =
                                                ui_designer::WidgetEditorMode::Graph;
                                        }
                                        if ui
                                            .add(egui::Button::new("  Designer  ").fill(
                                                if !is_graph {
                                                    theme::UE5_ACCENT
                                                } else {
                                                    theme::UE5_HEADER
                                                },
                                            ))
                                            .clicked()
                                        {
                                            self.ui_designer_state.mode =
                                                ui_designer::WidgetEditorMode::Designer;
                                        }
                                    },
                                );
                            });
                            ui.separator();
                            match self.ui_designer_state.mode {
                                ui_designer::WidgetEditorMode::Designer => {
                                    if let Some(tree) =
                                        self.ui_widgets.get_mut(&self.active_widget_name)
                                    {
                                        self.ui_designer_state.active_widget_name =
                                            self.active_widget_name.clone();
                                        self.ui_designer_state.project_root =
                                            Some(self.current_project.project_dir());
                                        ui_designer::draw_ui_designer_window(
                                            ui,
                                            tree,
                                            &mut self.ui_designer_state,
                                            &mut self.show_hud_overlay,
                                            &self.ctx,
                                        );
                                    }
                                }
                                ui_designer::WidgetEditorMode::Graph => {
                                    let wname = self.active_widget_name.clone();
                                    let wgraph = self
                                        .widget_graphs
                                        .entry(wname.clone())
                                        .or_insert_with(|| Self::make_default_widget_graph(&wname));
                                    self.widget_bp_state.allow_viewport = false;
                                    self.widget_bp_state.project_content_dir =
                                        self.current_project.content_dir();
                                    blueprint_editor::draw_blueprint_editor(
                                        ui,
                                        wgraph,
                                        &mut self.widget_bp_state,
                                        &self.ctx,
                                    );
                                }
                            }
                        }
                        DetachablePanel::MaterialEditor => {
                            material_editor::draw_material_editor(
                                ui,
                                &mut self.mat_editor_state,
                                self.selected_entity,
                                &self.ctx,
                            );
                        }
                        DetachablePanel::Outliner => {
                            let rename_id = egui::Id::new("ext_outliner_renaming_actor");
                            let mut renaming: Option<(EntityId, String, bool)> = ui
                                .ctx()
                                .data_mut(|d| {
                                    d.get_temp::<Option<(EntityId, String, bool)>>(rename_id)
                                })
                                .flatten();
                            let mut commit_rename: Option<(EntityId, String)> = None;
                            let mut delete_id: Option<EntityId> = None;

                            let entities: Vec<(EntityId, String, bool, String)> = self
                                .ctx
                                .world
                                .read()
                                .entities
                                .values()
                                .filter(|e| {
                                    !e.tags.contains("RemyPart") && !e.tags.contains("ImportedPart")
                                })
                                .map(|e| (e.id, e.name.clone(), e.active, e.class_name.clone()))
                                .collect();
                            egui::ScrollArea::vertical().show(ui, |ui| {
                                for (id, name, active, typ) in entities {
                                    ui.horizontal(|ui| {
                                        if ui.small_button(if active { "👁" } else { "·" }).clicked()
                                        {
                                            let mut w = self.ctx.world.write();
                                            let new_active = !active;
                                            if let Some(e) = w.get_mut(id) {
                                                e.active = new_active;
                                            }
                                            for child in w.entities.values_mut() {
                                                if child.parent == Some(id) {
                                                    child.active = new_active;
                                                }
                                            }
                                        }
                                        let is_renaming = renaming
                                            .as_ref()
                                            .map(|(rid, _, _)| *rid == id)
                                            .unwrap_or(false);
                                        if is_renaming {
                                            if let Some((_, ref mut draft, ref mut needs_focus)) =
                                                renaming
                                            {
                                                let ed = ui.text_edit_singleline(draft);
                                                if *needs_focus {
                                                    ed.request_focus();
                                                    *needs_focus = false;
                                                }
                                                let enter =
                                                    ui.input(|i| i.key_pressed(egui::Key::Enter));
                                                let esc =
                                                    ui.input(|i| i.key_pressed(egui::Key::Escape));
                                                if esc {
                                                    renaming = None;
                                                } else if enter || ed.lost_focus() {
                                                    let new_n = draft.trim().to_string();
                                                    if !new_n.is_empty() && new_n != name {
                                                        commit_rename = Some((id, new_n));
                                                    }
                                                    renaming = None;
                                                }
                                            }
                                        } else {
                                            let resp = ui.selectable_label(
                                                self.selected_entity == Some(id),
                                                &name,
                                            );
                                            if resp.clicked() {
                                                self.selected_entity = Some(id);
                                            }
                                            resp.context_menu(|ui| {
                                                self.selected_entity = Some(id);
                                                if ui.button("✏ Rename (F2)").clicked() {
                                                    renaming = Some((id, name.clone(), true));
                                                    ui.close_menu();
                                                }
                                                ui.separator();
                                                if ui.button("🗑 Delete").clicked() {
                                                    delete_id = Some(id);
                                                    ui.close_menu();
                                                }
                                            });
                                        }
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                ui.small(typ);
                                            },
                                        );
                                    });
                                }
                            });
                            if let Some((rid, new_name)) = commit_rename {
                                self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
                                if let Some(ent) = self.ctx.world.write().get_mut(rid) {
                                    ent.name = new_name;
                                }
                            }
                            if let Some(del_id) = delete_id {
                                self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
                                self.ctx.world.write().despawn(del_id);
                                if self.selected_entity == Some(del_id) {
                                    self.selected_entity = None;
                                }
                            }
                            ui.ctx().data_mut(|d| d.insert_temp(rename_id, renaming));
                        }
                        DetachablePanel::Details => {
                            if let Some(sel_id) = self.selected_entity {
                                let mut w = self.ctx.world.write();
                                if let Some(ent) = w.get_mut(sel_id) {
                                    ui.strong(format!("{} ({})", ent.name, ent.class_name));
                                    ui.separator();
                                    ue5_panels::draw_ue5_vec3_row(
                                        ui,
                                        "Location",
                                        &mut ent.transform.position,
                                        0.1,
                                    );
                                    ue5_panels::draw_ue5_vec3_row(
                                        ui,
                                        "Scale",
                                        &mut ent.transform.scale,
                                        0.05,
                                    );
                                }
                            } else {
                                ui.small("Select an actor in the Outliner or 3D Viewport.");
                            }
                        }
                        DetachablePanel::PlaceActors => {
                            if ue5_panels::draw_place_actor_card(
                                ui,
                                "■",
                                "Actor (Cube)",
                                "Static Mesh Primitive",
                            ) {
                                self.spawn_actor(
                                    "SM_Cube",
                                    "cube",
                                    "plastic",
                                    Vec3::new(0.0, 1.5, 2.0),
                                    "StaticMeshActor",
                                );
                            }
                            if ue5_panels::draw_place_actor_card(
                                ui,
                                "●",
                                "Sphere",
                                "PBR Metal Sphere",
                            ) {
                                self.spawn_actor(
                                    "SM_Sphere",
                                    "sphere",
                                    "metal",
                                    Vec3::new(1.5, 1.5, 2.0),
                                    "StaticMeshActor",
                                );
                            }
                            if ue5_panels::draw_place_actor_card(
                                ui,
                                "=",
                                "Blockout Stairs",
                                "Level Prototyping",
                            ) {
                                self.spawn_actor(
                                    "Blockout_Stairs",
                                    "stairs",
                                    "iron",
                                    Vec3::new(-3.5, 0.0, 3.0),
                                    "Blockout",
                                );
                            }
                        }
                    });
            });
            let prims = ext.egui_ctx.tessellate(full_output.shapes, ppp);
            let _ = ext
                .renderer
                .update_egui_textures(&full_output.textures_delta);
            let _ = ext.renderer.render_frame(
                &self.ctx,
                &self.camera,
                Some([0.0, 0.0, 1.0, 1.0]),
                None,
                &prims,
                ppp,
                0.016,
            );
            self.handle_pending_widget_graph_event();
            if create_new_widget {
                self.create_and_open_widget();
            }
            if redock_clicked {
                self.pending_redocks.push(win_id);
            }
        }
        self.external_windows.insert(win_id, ext);
    }
}

fn load_dragon_window_icon() -> Option<winit::window::Icon> {
    let candidates = [
        std::path::PathBuf::from("assets/icons/engine_dragon.png"),
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/icons/engine_dragon.png"),
    ];
    for p in candidates {
        if p.exists() {
            if let Ok(img) = image::open(&p) {
                let small = img
                    .resize_exact(64, 64, image::imageops::FilterType::Lanczos3)
                    .to_rgba8();
                let (w, h) = small.dimensions();
                if let Ok(icon) = winit::window::Icon::from_rgba(small.into_raw(), w, h) {
                    return Some(icon);
                }
            }
        }
    }
    None
}

impl ApplicationHandler for EditorApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_none() {
            let mut attrs = Window::default_attributes()
                .with_title("Red Dragon Engine")
                .with_inner_size(LogicalSize::new(1520.0, 920.0));
            if let Some(icon) = load_dragon_window_icon() {
                attrs = attrs.with_window_icon(Some(icon));
            }
            let win = Arc::new(event_loop.create_window(attrs).expect("create_window"));
            let size = win.inner_size();
            let mut renderer = VulkanRenderer::new_with_pacing(
                win.as_ref(),
                size.width,
                size.height,
                self.engine_settings.frame_pacing.clone(),
            )
            .expect("Failed to initialize Vulkan 1.3 Renderer");
            Self::load_remy_gpu_textures(&self.ctx, &mut renderer);
            // Queue maps from the project opened via CLI or file association.
            let pbr_batch = engine_render::vulkan_renderer::material_pbr_batch(
                self.ctx.materials.read().list(),
            );
            renderer
                .queue_scene_material_maps(pbr_batch, Some(&self.current_project.project_dir()));
            super::panels::engine_settings_window::apply_render_settings(
                &mut renderer.settings,
                &self.engine_settings,
                &self.atmosphere_director,
            );
            self.ctx.logger.info(
                "Vulkan",
                format!("Initialized Vulkan 1.3 on {}", renderer.gpu_name),
            );
            win.request_redraw();
            self.window = Some(win);
            self.renderer = Some(renderer);
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        // Spawn any requested real native Windows OS Pop-Out windows!
        let popouts: Vec<DetachablePanel> = std::mem::take(&mut self.pending_popouts);
        for panel in popouts {
            if self.is_panel_external(panel) {
                continue;
            }
            let (w, h) = panel.default_size();
            let attrs = Window::default_attributes()
                .with_title(panel.title())
                .with_inner_size(LogicalSize::new(w, h));
            if let Ok(win) = event_loop.create_window(attrs) {
                let win = Arc::new(win);
                let sz = win.inner_size();
                if let Ok(renderer) =
                    VulkanRenderer::new(win.as_ref(), sz.width.max(1), sz.height.max(1))
                {
                    let egui_ctx = egui::Context::default();
                    theme::apply_ue5_theme(&egui_ctx);
                    let wid = win.id();
                    win.request_redraw();
                    self.external_windows.insert(
                        wid,
                        ExternalPanelWindow {
                            panel,
                            window: win,
                            renderer,
                            egui_ctx,
                            egui_events: Vec::new(),
                            mouse_pos: egui::Pos2::ZERO,
                        },
                    );
                }
            }
        }

        // Re-dock any closed or re-attached OS windows back into the main Editor!
        let redocks: Vec<WindowId> = std::mem::take(&mut self.pending_redocks);
        for wid in redocks {
            if let Some(ext) = self.external_windows.remove(&wid) {
                match ext.panel {
                    DetachablePanel::PlaceActors => self.show_place_actors = true,
                    DetachablePanel::Details => self.show_details = true,
                    DetachablePanel::Outliner => self.show_outliner = true,
                    DetachablePanel::BlueprintEditor => self.show_blueprint_window = true,
                    DetachablePanel::UiDesigner => self.show_ui_designer_window = true,
                    DetachablePanel::MaterialEditor => self.show_material_editor = true,
                }
            }
        }

        // Smart render-on-demand vs continuous uncapped PIE (Mandato 11 P12):
        // - During PIE/Playing or active viewport manipulation: Poll + immediate redraw (uncapped)
        // - During static idle Editor: WaitUntil(50ms) to avoid 100% idle CPU/GPU spin while waking immediately on any input
        let continuous_render = self.pie_active
            || self.playing
            || self.right_mouse_down
            || self.middle_mouse_down
            || self.left_mouse_down
            || !self.keys_held.is_empty();
        if continuous_render {
            event_loop.set_control_flow(winit::event_loop::ControlFlow::Poll);
            if let Some(win) = &self.window {
                win.request_redraw();
            }
            for ext in self.external_windows.values() {
                ext.window.request_redraw();
            }
        } else {
            event_loop.set_control_flow(winit::event_loop::ControlFlow::WaitUntil(
                Instant::now() + std::time::Duration::from_millis(50),
            ));
            if let Some(win) = &self.window {
                win.request_redraw();
            }
        }
    }

    fn device_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        _device_id: DeviceId,
        event: DeviceEvent,
    ) {
        if let DeviceEvent::MouseMotion { delta: (dx, dy) } = event {
            if self.pie_active {
                self.ctx
                    .enhanced_input
                    .write()
                    .add_mouse_delta(dx as f32, dy as f32);
            }
            if self.pie_active && self.pie_mouse_captured {
                self.player_ctrl.look(dx as f32, dy as f32);
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        // Route events for any popped-out native OS window!
        if self.external_windows.contains_key(&id) {
            match event {
                WindowEvent::CloseRequested => {
                    self.pending_redocks.push(id);
                }
                WindowEvent::Resized(size) => {
                    if let Some(ext) = self.external_windows.get_mut(&id) {
                        let _ = ext.renderer.resize(size.width, size.height);
                    }
                }
                WindowEvent::CursorMoved { position, .. } => {
                    if let Some(ext) = self.external_windows.get_mut(&id) {
                        let ppp = ext.window.scale_factor() as f32;
                        let pos = egui::pos2(position.x as f32 / ppp, position.y as f32 / ppp);
                        ext.mouse_pos = pos;
                        ext.egui_events.push(egui::Event::PointerMoved(pos));
                    }
                }
                WindowEvent::MouseInput { state, button, .. } => {
                    if let Some(ext) = self.external_windows.get_mut(&id) {
                        let pressed = state == ElementState::Pressed;
                        let btn = match button {
                            MouseButton::Left => Some(egui::PointerButton::Primary),
                            MouseButton::Right => Some(egui::PointerButton::Secondary),
                            MouseButton::Middle => Some(egui::PointerButton::Middle),
                            _ => None,
                        };
                        if let Some(b) = btn {
                            ext.egui_events.push(egui::Event::PointerButton {
                                pos: ext.mouse_pos,
                                button: b,
                                pressed,
                                modifiers: egui::Modifiers::NONE,
                            });
                        }
                    }
                }
                WindowEvent::MouseWheel { delta, .. } => {
                    if let Some(ext) = self.external_windows.get_mut(&id) {
                        let dy = match delta {
                            MouseScrollDelta::LineDelta(_, y) => y * 24.0,
                            MouseScrollDelta::PixelDelta(p) => p.y as f32,
                        };
                        ext.egui_events.push(egui::Event::MouseWheel {
                            unit: egui::MouseWheelUnit::Point,
                            delta: egui::vec2(0.0, dy),
                            modifiers: egui::Modifiers::NONE,
                        });
                    }
                }
                WindowEvent::KeyboardInput {
                    event:
                        KeyEvent {
                            physical_key: PhysicalKey::Code(code),
                            state: ElementState::Pressed,
                            text,
                            ..
                        },
                    ..
                } => {
                    if let Some(ext) = self.external_windows.get_mut(&id) {
                        if let Some(t) = text {
                            let s = t.as_str();
                            if !s.is_empty() && !s.chars().all(|c| c.is_control()) {
                                ext.egui_events.push(egui::Event::Text(s.to_string()));
                            }
                        }
                        if let Some(ek) = map_winit_key(code) {
                            ext.egui_events.push(egui::Event::Key {
                                key: ek,
                                physical_key: None,
                                pressed: true,
                                repeat: false,
                                modifiers: egui::Modifiers::NONE,
                            });
                        }
                    }
                }
                WindowEvent::RedrawRequested => {
                    self.render_external_window(id);
                }
                _ => {}
            }
            return;
        }

        match event {
            WindowEvent::CloseRequested => {
                self.refresh_project_dirty();
                if self.project_dirty && !self.confirmed_exit {
                    self.show_exit_save_dialog = true;
                } else {
                    self.plugins.unload_all(&self.ctx);
                    event_loop.exit();
                }
            }
            WindowEvent::Resized(size) => {
                if let Some(r) = self.renderer.as_mut() {
                    let _ = r.resize(size.width, size.height);
                }
            }
            WindowEvent::Focused(focused) => {
                self.window_focused = focused;
                if !focused {
                    self.keys_held.clear();
                    self.ctx.enhanced_input.write().clear_physical_input();
                    self.right_mouse_down = false;
                    self.middle_mouse_down = false;
                    self.left_mouse_down = false;
                }
            }
            WindowEvent::ModifiersChanged(mods) => {
                let st = mods.state();
                if st.control_key() {
                    self.keys_held.insert(KeyCode::ControlLeft);
                } else {
                    self.keys_held.remove(&KeyCode::ControlLeft);
                    self.keys_held.remove(&KeyCode::ControlRight);
                }
                if st.shift_key() {
                    self.keys_held.insert(KeyCode::ShiftLeft);
                } else {
                    self.keys_held.remove(&KeyCode::ShiftLeft);
                    self.keys_held.remove(&KeyCode::ShiftRight);
                }
                if st.alt_key() {
                    self.keys_held.insert(KeyCode::AltLeft);
                } else {
                    self.keys_held.remove(&KeyCode::AltLeft);
                    self.keys_held.remove(&KeyCode::AltRight);
                }
            }
            WindowEvent::DroppedFile(path) => {
                self.import_dialog.queue_path(path);
            }
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        physical_key: PhysicalKey::Code(code),
                        state,
                        text,
                        repeat,
                        ..
                    },
                is_synthetic,
                ..
            } => {
                if map_winit_to_enhanced_key(code)
                    .is_some_and(|key| self.route_enhanced_key(key, state, repeat || is_synthetic))
                {
                    return;
                }
                if state == ElementState::Pressed {
                    self.keys_held.insert(code);
                    if let Some(t) = text {
                        let s = t.as_str();
                        if !s.is_empty() && !s.chars().all(|c| c.is_control()) {
                            self.egui_events.push(egui::Event::Text(s.to_string()));
                        }
                    }
                    let ctrl_held = self.keys_held.contains(&KeyCode::ControlLeft)
                        || self.keys_held.contains(&KeyCode::ControlRight);
                    let shift_held = self.keys_held.contains(&KeyCode::ShiftLeft)
                        || self.keys_held.contains(&KeyCode::ShiftRight);
                    let alt_held = self.keys_held.contains(&KeyCode::AltLeft)
                        || self.keys_held.contains(&KeyCode::AltRight);
                    let egui_mods = egui::Modifiers {
                        alt: alt_held,
                        ctrl: ctrl_held,
                        shift: shift_held,
                        mac_cmd: false,
                        command: ctrl_held,
                    };
                    if let Some(ek) = map_winit_key(code) {
                        self.egui_events.push(egui::Event::Key {
                            key: ek,
                            physical_key: None,
                            pressed: true,
                            repeat: false,
                            modifiers: egui_mods,
                        });
                    }
                    let cutscene_or_loading_locked = self.pie_active
                        && (self.horror_intro_cutscene.active
                            || self.horror_main_menu.screen
                                == crate::app::horror_main_menu::HorrorMenuScreen::Loading);
                    if code == KeyCode::KeyP && ctrl_held && !self.pie_active {
                        self.pro_editor.show_command_palette =
                            !self.pro_editor.show_command_palette;
                    } else if code == KeyCode::F1 && shift_held && self.pie_active {
                        // UE5 Signature Shortcut: Shift+F1 releases/re-captures mouse cursor to edit live during PIE!
                        let next = !self.pie_mouse_captured;
                        self.set_pie_mouse_capture(next);
                        let msg = if next {
                            "Mouse ricatturato (controllo gioco attivo) — Shift+F1 per editare"
                        } else {
                            "Cursore liberato (Edit-in-PIE attivo) — Shift+F1 per tornare al controllo mouse"
                        };
                        self.status_toast = Some((msg.into(), Instant::now()));
                        self.ctx.logger.info("PIE", msg);
                    } else if cutscene_or_loading_locked {
                        // During Cutscenes & Loading Screens, block ALL menus, inventory, weapons & gameplay inputs!
                    } else if (code == KeyCode::Tab || code == KeyCode::KeyI)
                        && self.pie_active
                        && !self.horror_main_menu.is_open()
                        && self.ui_widgets.contains_key("WBP_Inventory")
                    {
                        if self.active_widget_name == "WBP_Inventory" {
                            self.active_widget_name = "WBP_MainHUD".into();
                            if self.horror_weapon_enabled {
                                self.show_hud_overlay = false;
                            }
                            self.set_pie_mouse_capture(true);
                        } else {
                            self.active_widget_name = "WBP_Inventory".into();
                            self.show_hud_overlay = true;
                            self.set_pie_mouse_capture(false);
                        }
                    } else if code == KeyCode::F8 {
                        self.character_debug.show_window = !self.character_debug.show_window;
                        self.character_debug.overlay_enabled = self.character_debug.show_window;
                        self.show_toast(if self.character_debug.show_window {
                            "Character, Locomotion & IK 3D Debugger: ATTIVO [F8]"
                        } else {
                            "Character, Locomotion & IK 3D Debugger: CHIUSO [F8]"
                        });
                    } else if code == KeyCode::Escape
                        && self.pie_active
                        && !self.horror_main_menu.is_open()
                    {
                        if self.active_widget_name == "WBP_Inventory"
                            && self.ui_widgets.contains_key("WBP_MainHUD")
                        {
                            self.active_widget_name = "WBP_MainHUD".into();
                            if self.horror_weapon_enabled {
                                self.show_hud_overlay = false;
                            }
                            self.set_pie_mouse_capture(true);
                        } else {
                            self.pie_active = false;
                            self.show_hud_overlay = false;
                            self.active_widget_name = "WBP_MainHUD".into();
                            self.set_pie_mouse_capture(false);
                            self.exit_pie_restore_player_start();
                            self.ctx.logger.info("PIE", "Exited Play-In-Editor");
                        }
                    } else if code == KeyCode::KeyQ
                        && self.pie_active
                        && self.horror_weapon_enabled
                        && self.active_widget_name != "WBP_Inventory"
                        && self.quick_turn_remaining <= 0.01
                    {
                        // Classic Resident Evil Remake 180-degree Quick-Turn!
                        self.quick_turn_remaining = std::f32::consts::PI;
                    } else if code == KeyCode::KeyF
                        && self.pie_active
                        && self.horror_weapon_enabled
                        && self.active_widget_name != "WBP_Inventory"
                    {
                        self.fire_horror_pistol();
                    } else if code == KeyCode::KeyV
                        && self.pie_active
                        && self.horror_weapon_enabled
                        && self.active_widget_name != "WBP_Inventory"
                    {
                        self.try_manual_defensive_dagger_stab();
                    } else if code == KeyCode::KeyR && self.pie_active && self.horror_weapon_enabled
                    {
                        self.horror_ammo = 12;
                        self.show_toast("Reloaded! Ammo: 12/12");
                    } else if self.pie_active {
                        let key_str = format!("{:?}", code);
                        let short_key = key_str.strip_prefix("Key").unwrap_or(&key_str);
                        let hook = format!("Input:{}", short_key);
                        let menu_open = self.horror_main_menu.is_open();
                        let inv_open = self.show_hud_overlay
                            && self.active_widget_name == "WBP_Inventory"
                            && !menu_open
                            && !self.horror_intro_cutscene.active;
                        let mut bps = self.blueprints.write();
                        let enabled_map = bps.enabled.clone();
                        for (bp_name, graph) in &mut bps.graphs {
                            if !*enabled_map.get(bp_name).unwrap_or(&true) {
                                continue;
                            }
                            if (bp_name == "BP_MainMenuController" || bp_name == "WBP_MainMenu")
                                && !menu_open
                            {
                                continue;
                            }
                            if (bp_name == "BP_REmakeInventoryController"
                                || bp_name == "WBP_Inventory")
                                && !inv_open
                            {
                                continue;
                            }
                            graph.execute_event(&hook, 0.016, &self.ctx);
                        }
                        bps.flush_pending_messages(&self.ctx);
                    }
                    // Global Ctrl+Z / Ctrl+Y / Ctrl+Shift+Z Undo & Redo (works reliably even after clicking Details/DragValues!)
                    if !self.pie_active && ctrl_held {
                        match code {
                            KeyCode::KeyZ if !shift_held => {
                                self.perform_undo();
                            }
                            KeyCode::KeyY | KeyCode::KeyZ
                                if shift_held || code == KeyCode::KeyY =>
                            {
                                self.perform_redo();
                            }
                            _ => {}
                        }
                    }
                    if !self.right_mouse_down
                        && !self.pie_active
                        && !self.egui_ctx.wants_keyboard_input()
                    {
                        let ctrl = ctrl_held;
                        match code {
                            KeyCode::KeyD | KeyCode::KeyW if ctrl => {
                                if let Some(sel) = self.selected_entity {
                                    self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
                                    let dup = viewport_helpers::duplicate_entity(
                                        &mut self.ctx.world.write(),
                                        sel,
                                    );
                                    if let Some(new_id) = dup {
                                        self.selected_entity = Some(new_id);
                                        self.show_toast("Duplicated actor (Ctrl+D / Ctrl+W)");
                                        self.ctx.logger.info(
                                            "Viewport",
                                            "Duplicated selected actor (Ctrl+D/W)",
                                        );
                                    }
                                }
                            }
                            KeyCode::KeyQ => self.gizmo_tool = GizmoTool::Select,
                            KeyCode::KeyW => self.gizmo_tool = GizmoTool::Translate,
                            KeyCode::KeyE => self.gizmo_tool = GizmoTool::Rotate,
                            KeyCode::KeyR => self.gizmo_tool = GizmoTool::Scale,
                            KeyCode::KeyF => {
                                if let Some(sel) = self.selected_entity {
                                    let w = self.ctx.world.read();
                                    if viewport_helpers::focus_camera_on_entity(
                                        &mut self.camera,
                                        &w,
                                        sel,
                                    ) {
                                        self.ctx.logger.info(
                                            "Viewport",
                                            "Focused camera on selected actor (F)",
                                        );
                                    }
                                }
                            }
                            KeyCode::End => {
                                if let Some(sel) = self.selected_entity {
                                    self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
                                    let snapped = {
                                        let meshes = self.ctx.asset_registry.read();
                                        let mut w = self.ctx.world.write();
                                        viewport_helpers::snap_entity_to_floor(&mut w, &meshes, sel)
                                    };
                                    if let Some((p, r, name, surface)) = snapped {
                                        self.physics.set_body_transform(sel, p, r);
                                        self.invalidate_collision_cache();
                                        self.show_toast(format!(
                                            "⬇ '{}' ancorato su '{}' (Y={:.2})",
                                            name, surface, p.y
                                        ));
                                    }
                                }
                            }
                            KeyCode::Delete => {
                                if let Some(sel) = self.selected_entity {
                                    self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
                                    let name = self
                                        .ctx
                                        .world
                                        .read()
                                        .get(sel)
                                        .map(|e| e.name.clone())
                                        .unwrap_or_default();
                                    let mut w = self.ctx.world.write();
                                    let children: Vec<EntityId> = w
                                        .entities
                                        .values()
                                        .filter(|e| e.parent == Some(sel))
                                        .map(|e| e.id)
                                        .collect();
                                    for cid in children {
                                        w.entities.remove(&cid);
                                    }
                                    w.entities.remove(&sel);
                                    drop(w);
                                    self.zombie_enemies.retain(|z| z.entity_id != sel);
                                    self.selected_entity = None;
                                    self.show_toast(format!("Deleted '{}' (Del)", name));
                                }
                            }
                            _ => {}
                        }
                    }
                } else {
                    self.keys_held.remove(&code);
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let ppp = self
                    .window
                    .as_ref()
                    .map(|w| w.scale_factor() as f32)
                    .unwrap_or(1.0);
                let pos = egui::pos2(position.x as f32 / ppp, position.y as f32 / ppp);
                let prev_logical = self.prev_mouse_logical;
                self.mouse_pos = pos;
                if !(self.pie_active && self.pie_mouse_captured) {
                    self.egui_events.push(egui::Event::PointerMoved(pos));
                }

                if let Some((lx, ly)) = self.last_mouse {
                    let dx = (position.x - lx) as f32;
                    let dy = (position.y - ly) as f32;
                    if self.pie_active && self.pie_mouse_captured {
                        // Handled by raw DeviceEvent::MouseMotion for true infinite 360° look!
                    } else if self.pie_active && self.right_mouse_down {
                        // RMB rotates the gameplay camera even when the cursor is uncaptured (Shift+F1)!
                        self.player_ctrl.look(dx, dy);
                    } else if self.right_mouse_down {
                        self.camera.orbit(dx * 0.008, dy * 0.008);
                    } else if self.middle_mouse_down {
                        self.camera.pan(dx, dy);
                    } else if self.left_mouse_down {
                        if let (Some(handle), Some(sel_id)) =
                            (self.active_gizmo_handle, self.selected_entity)
                        {
                            let mut synced = None;
                            if let Some(ent) = self.ctx.world.write().get_mut(sel_id) {
                                gizmo::apply_gizmo_drag_ex(
                                    handle,
                                    self.gizmo_tool,
                                    &self.camera,
                                    self.viewport_rect_logical,
                                    prev_logical,
                                    pos,
                                    &mut ent.transform.position,
                                    &mut ent.transform.rotation,
                                    &mut ent.transform.scale,
                                    gizmo::GizmoSnapSettings {
                                        space: self.gizmo_space,
                                        grid_snap: self.grid_snap,
                                        rot_snap_deg: self.rot_snap_deg,
                                        scale_snap: self.scale_snap,
                                    },
                                );
                                synced = Some((ent.transform.position, ent.transform.rotation));
                            }
                            if let Some((p, r)) = synced {
                                self.physics.set_body_transform(sel_id, p, r);
                                self.invalidate_collision_cache();
                            }
                            self.quests.notify_event("gizmo_moved", 1, &self.ctx);
                        } else if self.landscape_state.mode != landscape_tools::LandscapeMode::Off
                            && self.pointer_in_3d_viewport
                        {
                            let vp = self.viewport_rect_logical;
                            if let Some(hit) = viewport_helpers::raycast_ground(
                                &self.camera,
                                pos.x - vp.left(),
                                pos.y - vp.top(),
                                vp.width(),
                                vp.height(),
                            ) {
                                if landscape_tools::apply_viewport_brush(
                                    &mut self.landscape_state,
                                    &mut self.terrain,
                                    &self.ctx,
                                    hit.x,
                                    hit.z,
                                ) {
                                    if let Some(r) = self.renderer.as_mut() {
                                        r.invalidate_mesh("terrain");
                                    }
                                }
                            }
                        } else if self.editor_mode == EditorMode::Landscape
                            && self.pointer_in_3d_viewport
                        {
                            self.sculpt_terrain_at_mouse(pos);
                        }
                    }
                }
                self.prev_mouse_logical = pos;
                self.last_mouse = Some((position.x, position.y));
            }
            WindowEvent::MouseInput { state, button, .. } => {
                use engine_core::enhanced_input::InputKey;
                let key = match button {
                    MouseButton::Left => Some(InputKey::MouseLeft),
                    MouseButton::Right => Some(InputKey::MouseRight),
                    MouseButton::Middle => Some(InputKey::MouseMiddle),
                    MouseButton::Back => Some(InputKey::MouseX1),
                    MouseButton::Forward => Some(InputKey::MouseX2),
                    _ => None,
                };
                if key.is_some_and(|key| self.route_enhanced_key(key, state, false)) {
                    return;
                }
                if self.pie_active && self.pie_mouse_captured {
                    update_pie_mouse_button_state(
                        button,
                        state,
                        &mut self.left_mouse_down,
                        &mut self.right_mouse_down,
                    );
                    if button == MouseButton::Right {
                        // In Action RPG / M50 PIE, RMB triggers Heavy Attack when pressed (Horror aims with RMB).
                        if state == ElementState::Pressed && !self.horror_weapon_enabled {
                            self.pie_rmb_attack_queued = true;
                        }
                    } else if button == MouseButton::Left {
                        // PIE captures the cursor, but gameplay still needs the primary
                        // mouse button state for Action RPG attacks (LMB) and shooting.
                        // Latch LMB presses so sub-frame click taps are NEVER dropped between ticks!
                        if state == ElementState::Pressed {
                            self.pie_lmb_attack_queued = true;
                        }
                        if state == ElementState::Pressed
                            && self.horror_weapon_enabled
                            && self.active_widget_name != "WBP_Inventory"
                        {
                            if !self.horror_pistol_equipped {
                                self.show_toast("Nessuna arma equipaggiata! Apri l'inventario [Tab / I] per equipaggiare la Pistola.");
                            } else if self.right_mouse_down {
                                self.fire_horror_pistol();
                            } else {
                                self.show_toast("Tieni premuto [Tasto Destro] per mirare, poi [Tasto Sinistro] per sparare!");
                            }
                        }
                    }
                    return;
                }
                if button == MouseButton::Right {
                    self.right_mouse_down = state == ElementState::Pressed;
                    if self.pie_active
                        && state == ElementState::Pressed
                        && !self.horror_weapon_enabled
                        && self.pointer_in_3d_viewport
                        && !self.egui_ctx.wants_pointer_input()
                    {
                        self.pie_rmb_attack_queued = true;
                        return;
                    }
                }
                if button == MouseButton::Middle {
                    self.middle_mouse_down = state == ElementState::Pressed;
                }
                if button == MouseButton::Left {
                    self.left_mouse_down = state == ElementState::Pressed;
                    if self.pie_active
                        && state == ElementState::Pressed
                        && self.pointer_in_3d_viewport
                        && !self.egui_ctx.wants_pointer_input()
                    {
                        self.pie_lmb_attack_queued = true;
                        return;
                    }
                    if state == ElementState::Released {
                        self.active_gizmo_handle = None;
                    } else if self.pointer_in_3d_viewport {
                        if self.landscape_state.mode != landscape_tools::LandscapeMode::Off {
                            let vp = self.viewport_rect_logical;
                            if let Some(hit) = viewport_helpers::raycast_ground(
                                &self.camera,
                                self.mouse_pos.x - vp.left(),
                                self.mouse_pos.y - vp.top(),
                                vp.width(),
                                vp.height(),
                            ) {
                                if landscape_tools::apply_viewport_brush(
                                    &mut self.landscape_state,
                                    &mut self.terrain,
                                    &self.ctx,
                                    hit.x,
                                    hit.z,
                                ) {
                                    if let Some(r) = self.renderer.as_mut() {
                                        r.invalidate_mesh("terrain");
                                    }
                                }
                            }
                        } else if self.editor_mode == EditorMode::Landscape {
                            self.sculpt_terrain_at_mouse(self.mouse_pos);
                        } else {
                            let hit_gizmo =
                                if self.show_gizmo {
                                    self.selected_entity
                                        .and_then(|id| {
                                            self.ctx.world.read().get(id).map(|e| {
                                                (e.transform.position, e.transform.rotation)
                                            })
                                        })
                                        .and_then(|(pos, rot)| {
                                            gizmo::hit_test_gizmo_ex(
                                                &self.camera,
                                                pos,
                                                rot,
                                                self.viewport_rect_logical,
                                                self.mouse_pos,
                                                self.gizmo_tool,
                                                self.gizmo_space,
                                            )
                                        })
                                } else {
                                    None
                                };
                            if let Some(handle) = hit_gizmo {
                                self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
                                // UE5 Shift + Axis Drag (or Alt + Axis Drag): duplicate Actor in place and drag the copy!
                                let dup_mod = self.keys_held.contains(&KeyCode::ShiftLeft)
                                    || self.keys_held.contains(&KeyCode::ShiftRight)
                                    || self.keys_held.contains(&KeyCode::AltLeft)
                                    || self.keys_held.contains(&KeyCode::AltRight);
                                if dup_mod {
                                    if let Some(sel) = self.selected_entity {
                                        let dup = viewport_helpers::duplicate_entity_in_place(
                                            &mut self.ctx.world.write(),
                                            sel,
                                        );
                                        if let Some(new_id) = dup {
                                            self.selected_entity = Some(new_id);
                                            self.invalidate_collision_cache();
                                            self.show_toast("📋 Duplicato su asse (Shift + Drag)");
                                        }
                                    }
                                }
                                self.active_gizmo_handle = Some(handle);
                            } else {
                                self.pick_entity_in_viewport(self.mouse_pos);
                            }
                        }
                    }
                }
                let egui_btn = match button {
                    MouseButton::Left => Some(egui::PointerButton::Primary),
                    MouseButton::Right => Some(egui::PointerButton::Secondary),
                    MouseButton::Middle => Some(egui::PointerButton::Middle),
                    _ => None,
                };
                if let Some(btn) = egui_btn {
                    let cur_mods = self.current_egui_modifiers();
                    self.egui_events.push(egui::Event::PointerButton {
                        pos: self.mouse_pos,
                        button: btn,
                        pressed: state == ElementState::Pressed,
                        modifiers: cur_mods,
                    });
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let y = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 * 0.05,
                };
                if self.pie_active {
                    self.ctx.enhanced_input.write().set_mouse_wheel(y);
                }
                if self.pointer_in_3d_viewport {
                    if self.pie_active {
                        self.player_ctrl.zoom(y);
                        // Two-way sync back to BP_ThirdPersonCharacter's CameraDistance variable
                        if let Some(bp) = self
                            .blueprints
                            .write()
                            .graphs
                            .get_mut("BP_ThirdPersonCharacter")
                        {
                            if let Some(v) =
                                bp.var_defs.iter_mut().find(|v| v.name == "CameraDistance")
                            {
                                v.default_value =
                                    json!((self.player_ctrl.cam_distance * 100.0).round() / 100.0);
                            }
                        }
                    } else {
                        self.camera.zoom(if y > 0.0 { 0.9 } else { 1.1 });
                    }
                } else {
                    self.egui_events.push(egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Line,
                        delta: egui::vec2(0.0, y),
                        modifiers: egui::Modifiers::NONE,
                    });
                }
            }
            WindowEvent::RedrawRequested => {
                let (w, h, ppp) = match self.window.as_ref() {
                    Some(win) => {
                        let s = win.inner_size();
                        if s.width == 0 || s.height == 0 {
                            return;
                        }
                        (s.width as f32, s.height as f32, win.scale_factor() as f32)
                    }
                    None => return,
                };

                let now = Instant::now();
                let dt = (now - self.last_frame).as_secs_f32().clamp(0.0001, 0.05);
                self.last_frame = now;
                self.ctx.profiler.begin_frame();
                self.ctx.profiler.set_sim_dt_ms(dt as f64 * 1000.0);
                let profiler = self.ctx.profiler.clone();
                {
                    let _scope = profiler.scope("editor.simulation", "Editor");
                    self.step_pie_and_simulation(dt);
                }

                let full_out = {
                    let _scope = profiler.scope("editor.egui_layout", "Editor");
                    self.build_editor_ui(w, h, ppp)
                };
                if self.confirmed_exit {
                    self.ctx.profiler.end_frame();
                    self.plugins.unload_all(&self.ctx);
                    event_loop.exit();
                    return;
                }
                let prims = {
                    let _scope = profiler.scope("editor.egui_tessellate", "Editor");
                    self.egui_ctx.tessellate(full_out.shapes, ppp)
                };

                let vp = self.viewport_rect_logical;
                let phys_vp = [
                    (vp.left() * ppp).max(0.0),
                    (vp.top() * ppp).max(0.0),
                    (vp.width() * ppp).max(1.0),
                    (vp.height() * ppp).max(1.0),
                ];

                let need_3d_vfx = self.pie_active
                    || self.playing
                    || self.active_tab == crate::app::editor_tabs::EditorTab::Level;
                let (vfx_alpha_mesh, vfx_add_mesh, vfx_lights) = if need_3d_vfx {
                    let forward = (self.camera.target - self.camera.position).normalize_or_zero();
                    let cam_right = forward.cross(Vec3::Y).normalize_or_zero();
                    let cam_up = cam_right.cross(forward).normalize_or_zero();
                    let (alpha, add) =
                        self.niagara
                            .build_dual_vfx_meshes(self.camera.position, cam_right, cam_up);
                    let lights = self
                        .niagara
                        .vfx
                        .collect_dynamic_lights(self.niagara_ui.timeline_time);
                    (Some(alpha), Some(add), lights)
                } else {
                    (None, None, Vec::new())
                };

                if let Some(r) = self.renderer.as_mut() {
                    if let Some(ref sess) = self.m50_session {
                        for (mkey, base_md, skin_mats) in sess.skeletal_npcs.skin_queue_items() {
                            r.queue_skin_pose(mkey, base_md, skin_mats);
                        }
                    }
                    // Sync FramePacingConfig (V-Sync, PresentMode, Frames-in-Flight) live if modified
                    if r.frame_pacing != self.engine_settings.frame_pacing {
                        if let Err(error) =
                            r.set_frame_pacing(self.engine_settings.frame_pacing.clone())
                        {
                            self.ctx
                                .logger
                                .warn("Render", format!("Impostazioni di presentazione: {error}"));
                        }
                    }
                    r.vfx_additive_mesh = vfx_add_mesh;
                    r.vfx_dynamic_lights = vfx_lights;
                    if let Err(e) = r.update_egui_textures(&full_out.textures_delta) {
                        self.ctx
                            .logger
                            .error("Vulkan", format!("egui texture error: {}", e));
                    }
                    // Keep the preview out of shared renderer state between frames, including PIE transitions.
                    let previous_fog_density =
                        super::panels::engine_settings_window::apply_biome_fog_preview(
                            &mut r.settings,
                            &self.atmosphere_director,
                            self.preview_biome_fog,
                            self.pie_active,
                        );
                    let result = r.render_frame(
                        &self.ctx,
                        &self.camera,
                        Some(phys_vp),
                        vfx_alpha_mesh.as_ref(),
                        &prims,
                        ppp,
                        dt,
                    );
                    if let Some(density) = previous_fog_density {
                        r.settings.fog_density = density;
                    }
                    if let Err(e) = result {
                        self.ctx
                            .logger
                            .error("Vulkan", format!("render_frame error: {}", e));
                    }
                }
                let effective_cap = self
                    .engine_settings
                    .frame_pacing
                    .effective_fps_cap(self.window_focused);
                let sleep_ms = engine_core::perf_budget::pace_frame_limiter(now, effective_cap);
                self.ctx.profiler.set_frame_limiter_sleep_ms(sleep_ms);
                self.ctx.profiler.end_frame();

                if self.pie_active || self.playing {
                    if let Some(win) = &self.window {
                        win.request_redraw();
                    }
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod captured_mouse_tests {
    use super::*;

    #[test]
    fn captured_left_mouse_press_reaches_melee_edge_and_release_rearms_it() {
        let mut action = crate::action_rpg_pie::ActionRpgPieState::default();
        let mut left_down = false;
        let mut right_down = false;

        update_pie_mouse_button_state(
            MouseButton::Left,
            ElementState::Pressed,
            &mut left_down,
            &mut right_down,
        );
        assert!(action.edge_trigger(0, left_down));
        update_pie_mouse_button_state(
            MouseButton::Left,
            ElementState::Pressed,
            &mut left_down,
            &mut right_down,
        );
        assert!(
            !action.edge_trigger(0, left_down),
            "a held button must not restart an attack"
        );
        update_pie_mouse_button_state(
            MouseButton::Left,
            ElementState::Released,
            &mut left_down,
            &mut right_down,
        );
        assert!(!action.edge_trigger(0, left_down));
        update_pie_mouse_button_state(
            MouseButton::Left,
            ElementState::Pressed,
            &mut left_down,
            &mut right_down,
        );
        assert!(
            action.edge_trigger(0, left_down),
            "release must rearm the next attack"
        );
        assert!(!right_down);
    }
}

fn map_winit_key(code: KeyCode) -> Option<egui::Key> {
    match code {
        KeyCode::Enter => Some(egui::Key::Enter),
        KeyCode::Backspace => Some(egui::Key::Backspace),
        KeyCode::Delete => Some(egui::Key::Delete),
        KeyCode::Escape => Some(egui::Key::Escape),
        KeyCode::Tab => Some(egui::Key::Tab),
        KeyCode::Space => Some(egui::Key::Space),
        KeyCode::Home => Some(egui::Key::Home),
        KeyCode::End => Some(egui::Key::End),
        KeyCode::PageUp => Some(egui::Key::PageUp),
        KeyCode::PageDown => Some(egui::Key::PageDown),
        KeyCode::ArrowLeft => Some(egui::Key::ArrowLeft),
        KeyCode::ArrowRight => Some(egui::Key::ArrowRight),
        KeyCode::ArrowUp => Some(egui::Key::ArrowUp),
        KeyCode::ArrowDown => Some(egui::Key::ArrowDown),
        KeyCode::KeyA => Some(egui::Key::A),
        KeyCode::KeyB => Some(egui::Key::B),
        KeyCode::KeyC => Some(egui::Key::C),
        KeyCode::KeyD => Some(egui::Key::D),
        KeyCode::KeyE => Some(egui::Key::E),
        KeyCode::KeyF => Some(egui::Key::F),
        KeyCode::KeyG => Some(egui::Key::G),
        KeyCode::KeyH => Some(egui::Key::H),
        KeyCode::KeyI => Some(egui::Key::I),
        KeyCode::KeyJ => Some(egui::Key::J),
        KeyCode::KeyK => Some(egui::Key::K),
        KeyCode::KeyL => Some(egui::Key::L),
        KeyCode::KeyM => Some(egui::Key::M),
        KeyCode::KeyN => Some(egui::Key::N),
        KeyCode::KeyO => Some(egui::Key::O),
        KeyCode::KeyP => Some(egui::Key::P),
        KeyCode::KeyQ => Some(egui::Key::Q),
        KeyCode::KeyR => Some(egui::Key::R),
        KeyCode::KeyS => Some(egui::Key::S),
        KeyCode::KeyT => Some(egui::Key::T),
        KeyCode::KeyU => Some(egui::Key::U),
        KeyCode::KeyV => Some(egui::Key::V),
        KeyCode::KeyW => Some(egui::Key::W),
        KeyCode::KeyX => Some(egui::Key::X),
        KeyCode::KeyY => Some(egui::Key::Y),
        KeyCode::KeyZ => Some(egui::Key::Z),
        KeyCode::Digit0 => Some(egui::Key::Num0),
        KeyCode::Digit1 => Some(egui::Key::Num1),
        KeyCode::Digit2 => Some(egui::Key::Num2),
        KeyCode::Digit3 => Some(egui::Key::Num3),
        KeyCode::Digit4 => Some(egui::Key::Num4),
        KeyCode::Digit5 => Some(egui::Key::Num5),
        KeyCode::Digit6 => Some(egui::Key::Num6),
        KeyCode::Digit7 => Some(egui::Key::Num7),
        KeyCode::Digit8 => Some(egui::Key::Num8),
        KeyCode::Digit9 => Some(egui::Key::Num9),
        KeyCode::F1 => Some(egui::Key::F1),
        KeyCode::F2 => Some(egui::Key::F2),
        KeyCode::F3 => Some(egui::Key::F3),
        KeyCode::F4 => Some(egui::Key::F4),
        KeyCode::F5 => Some(egui::Key::F5),
        KeyCode::F6 => Some(egui::Key::F6),
        KeyCode::F7 => Some(egui::Key::F7),
        KeyCode::F8 => Some(egui::Key::F8),
        KeyCode::F9 => Some(egui::Key::F9),
        KeyCode::F10 => Some(egui::Key::F10),
        KeyCode::F11 => Some(egui::Key::F11),
        KeyCode::F12 => Some(egui::Key::F12),
        _ => None,
    }
}

/// Maps `winit::keyboard::KeyCode` to `engine_core::enhanced_input::InputKey` for UE5 Enhanced Input.
fn map_winit_to_enhanced_key(code: KeyCode) -> Option<engine_core::enhanced_input::InputKey> {
    use engine_core::enhanced_input::InputKey as IK;
    Some(match code {
        KeyCode::KeyA => IK::KeyA,
        KeyCode::KeyB => IK::KeyB,
        KeyCode::KeyC => IK::KeyC,
        KeyCode::KeyD => IK::KeyD,
        KeyCode::KeyE => IK::KeyE,
        KeyCode::KeyF => IK::KeyF,
        KeyCode::KeyG => IK::KeyG,
        KeyCode::KeyH => IK::KeyH,
        KeyCode::KeyI => IK::KeyI,
        KeyCode::KeyJ => IK::KeyJ,
        KeyCode::KeyK => IK::KeyK,
        KeyCode::KeyL => IK::KeyL,
        KeyCode::KeyM => IK::KeyM,
        KeyCode::KeyN => IK::KeyN,
        KeyCode::KeyO => IK::KeyO,
        KeyCode::KeyP => IK::KeyP,
        KeyCode::KeyQ => IK::KeyQ,
        KeyCode::KeyR => IK::KeyR,
        KeyCode::KeyS => IK::KeyS,
        KeyCode::KeyT => IK::KeyT,
        KeyCode::KeyU => IK::KeyU,
        KeyCode::KeyV => IK::KeyV,
        KeyCode::KeyW => IK::KeyW,
        KeyCode::KeyX => IK::KeyX,
        KeyCode::KeyY => IK::KeyY,
        KeyCode::KeyZ => IK::KeyZ,
        KeyCode::Digit0 => IK::Digit0,
        KeyCode::Digit1 => IK::Digit1,
        KeyCode::Digit2 => IK::Digit2,
        KeyCode::Digit3 => IK::Digit3,
        KeyCode::Digit4 => IK::Digit4,
        KeyCode::Digit5 => IK::Digit5,
        KeyCode::Digit6 => IK::Digit6,
        KeyCode::Digit7 => IK::Digit7,
        KeyCode::Digit8 => IK::Digit8,
        KeyCode::Digit9 => IK::Digit9,
        KeyCode::Space => IK::Space,
        KeyCode::Enter => IK::Enter,
        KeyCode::Escape => IK::Escape,
        KeyCode::Tab => IK::Tab,
        KeyCode::Backspace => IK::Backspace,
        KeyCode::Delete => IK::Delete,
        KeyCode::Insert => IK::Insert,
        KeyCode::Home => IK::Home,
        KeyCode::End => IK::End,
        KeyCode::PageUp => IK::PageUp,
        KeyCode::PageDown => IK::PageDown,
        KeyCode::ShiftLeft => IK::ShiftLeft,
        KeyCode::ShiftRight => IK::ShiftRight,
        KeyCode::ControlLeft => IK::ControlLeft,
        KeyCode::ControlRight => IK::ControlRight,
        KeyCode::AltLeft => IK::AltLeft,
        KeyCode::AltRight => IK::AltRight,
        KeyCode::ArrowUp => IK::ArrowUp,
        KeyCode::ArrowDown => IK::ArrowDown,
        KeyCode::ArrowLeft => IK::ArrowLeft,
        KeyCode::ArrowRight => IK::ArrowRight,
        KeyCode::F1 => IK::F1,
        KeyCode::F2 => IK::F2,
        KeyCode::F3 => IK::F3,
        KeyCode::F4 => IK::F4,
        KeyCode::F5 => IK::F5,
        KeyCode::F6 => IK::F6,
        KeyCode::F7 => IK::F7,
        KeyCode::F8 => IK::F8,
        KeyCode::F9 => IK::F9,
        KeyCode::F10 => IK::F10,
        KeyCode::F11 => IK::F11,
        KeyCode::F12 => IK::F12,
        _ => return None,
    })
}
