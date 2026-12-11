//! In-Editor Urban World Editor Panel.
//!
//! Allows inspecting, selecting, modifying, locking, selectively regenerating,
//! undoing/redoing, and saving/loading `UrbanWorldModel` directly in the Editor
//! without pressing Play.

use engine_world::urban_model::{
    TrafficLightPhase, UrbanBalconyStyle, UrbanId, UrbanRoofStyle, UrbanWorldModel,
};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum UrbanSelectionKind {
    Building(UrbanId),
    Road(UrbanId),
    TrafficLight(UrbanId),
    TrafficSign(UrbanId),
    Prop(UrbanId),
}

#[derive(Debug, Clone)]
pub struct UrbanLayerToggles {
    pub show_buildings: bool,
    pub show_roads: bool,
    pub show_parking: bool,
    pub show_traffic_lights: bool,
    pub show_signs: bool,
    pub show_props: bool,
}

impl Default for UrbanLayerToggles {
    fn default() -> Self {
        Self {
            show_buildings: true,
            show_roads: true,
            show_parking: true,
            show_traffic_lights: true,
            show_signs: true,
            show_props: true,
        }
    }
}

pub struct UrbanWorldEditorState {
    pub open: bool,
    pub model: UrbanWorldModel,
    pub selection: Option<UrbanSelectionKind>,
    pub layers: UrbanLayerToggles,
    pub search_filter: String,
    pub undo_stack: Vec<UrbanWorldModel>,
    pub redo_stack: Vec<UrbanWorldModel>,
    pub status_message: String,
    pub storage_path: Option<PathBuf>,
}

impl Default for UrbanWorldEditorState {
    fn default() -> Self {
        Self {
            open: false,
            model: UrbanWorldModel::new(),
            selection: None,
            layers: UrbanLayerToggles::default(),
            search_filter: String::new(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            status_message: "Urban World Editor ready (Edit Mode)".into(),
            storage_path: None,
        }
    }
}

impl UrbanWorldEditorState {
    pub fn push_undo(&mut self) {
        self.undo_stack.push(self.model.clone());
        if self.undo_stack.len() > 32 {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    pub fn undo(&mut self) {
        if let Some(prev) = self.undo_stack.pop() {
            self.redo_stack.push(self.model.clone());
            self.model = prev;
            self.status_message = "Undo applied".into();
        }
    }

    pub fn redo(&mut self) {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack.push(self.model.clone());
            self.model = next;
            self.status_message = "Redo applied".into();
        }
    }

    pub fn draw_window(&mut self, ctx: &egui::Context) {
        if !self.open {
            return;
        }
        let mut open = self.open;
        egui::Window::new("Urban World Editor")
            .open(&mut open)
            .default_size([460.0, 560.0])
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui.button("Undo").clicked() {
                        self.undo();
                    }
                    if ui.button("Redo").clicked() {
                        self.redo();
                    }
                    if ui.button("Save Urban JSON").clicked() {
                        if let Some(path) = &self.storage_path {
                            match self.model.save_to_json(path) {
                                Ok(()) => self.status_message = format!("Saved to {}", path.display()),
                                Err(e) => self.status_message = format!("Save error: {e}"),
                            }
                        } else {
                            self.status_message = "No project urban_world.json path set".into();
                        }
                    }
                    if ui.button("Reload").clicked() {
                        if let Some(path) = &self.storage_path {
                            match UrbanWorldModel::load_from_json(path) {
                                Ok(m) => {
                                    self.model = m;
                                    self.status_message = "Reloaded urban_world.json".into();
                                }
                                Err(e) => self.status_message = format!("Reload error: {e}"),
                            }
                        }
                    }
                });

                ui.separator();
                ui.collapsing("Layers", |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.checkbox(&mut self.layers.show_buildings, "Buildings");
                        ui.checkbox(&mut self.layers.show_roads, "Roads");
                        ui.checkbox(&mut self.layers.show_parking, "Parking");
                        ui.checkbox(&mut self.layers.show_traffic_lights, "Traffic Lights");
                        ui.checkbox(&mut self.layers.show_signs, "Signs");
                        ui.checkbox(&mut self.layers.show_props, "Props");
                    });
                });

                ui.horizontal(|ui| {
                    ui.label("Filter:");
                    ui.text_edit_singleline(&mut self.search_filter);
                });

                ui.separator();
                egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| {
                    if self.layers.show_buildings {
                        for b in &self.model.buildings {
                            if !self.search_filter.is_empty()
                                && !b.name.to_lowercase().contains(&self.search_filter.to_lowercase())
                            {
                                continue;
                            }
                            let selected = self.selection == Some(UrbanSelectionKind::Building(b.id));
                            let label = format!("[B#{}] {} ({}F)", b.id, b.name, b.floors);
                            if ui.selectable_label(selected, label).clicked() {
                                self.selection = Some(UrbanSelectionKind::Building(b.id));
                            }
                        }
                    }
                    if self.layers.show_roads {
                        for r in &self.model.roads {
                            let selected = self.selection == Some(UrbanSelectionKind::Road(r.id));
                            let label = format!("[R#{}] {} ({} lanes)", r.id, r.name, r.lanes);
                            if ui.selectable_label(selected, label).clicked() {
                                self.selection = Some(UrbanSelectionKind::Road(r.id));
                            }
                        }
                    }
                    if self.layers.show_traffic_lights {
                        for tl in &self.model.traffic_lights {
                            let selected = self.selection == Some(UrbanSelectionKind::TrafficLight(tl.id));
                            let label = format!("[TL#{}] Group {} ({:?})", tl.id, tl.group_id, tl.current_phase);
                            if ui.selectable_label(selected, label).clicked() {
                                self.selection = Some(UrbanSelectionKind::TrafficLight(tl.id));
                            }
                        }
                    }
                });

                ui.separator();
                self.draw_inspector(ui);
                ui.separator();
                ui.collapsing("Resource & Streaming Inspector", |ui| {
                    ui.label(format!(
                        "Urban Entities: {} buildings, {} roads, {} traffic lights, {} parking stalls",
                        self.model.buildings.len(),
                        self.model.roads.len(),
                        self.model.traffic_lights.len(),
                        self.model.parking_stalls.len()
                    ));
                    ui.label(format!(
                        "Active Manual Overrides: {} floor, {} color, {} roof, {} locked",
                        self.model.overrides.building_floors.len(),
                        self.model.overrides.building_wall_color.len(),
                        self.model.overrides.building_roof_style.len(),
                        self.model.overrides.locked_ids.len()
                    ));
                });
                ui.separator();
                ui.label(&self.status_message);
            });
        self.open = open;
    }

    fn draw_inspector(&mut self, ui: &mut egui::Ui) {
        match self.selection {
            Some(UrbanSelectionKind::Building(id)) => {
                let Some(idx) = self.model.buildings.iter().position(|b| b.id == id) else {
                    return;
                };
                let mut floors = self.model.buildings[idx].floors;
                let mut locked = self.model.buildings[idx].locked;
                let mut roof = self.model.buildings[idx].roof_style;
                let mut wall_color = self.model.buildings[idx].wall_color;

                ui.heading(format!("Building: {}", self.model.buildings[idx].name));
                if ui.checkbox(&mut locked, "Lock Building").changed() {
                    self.push_undo();
                    self.model.buildings[idx].locked = locked;
                    if locked {
                        self.model.overrides.locked_ids.insert(id);
                    } else {
                        self.model.overrides.locked_ids.remove(&id);
                    }
                }
                if ui
                    .add(egui::Slider::new(&mut floors, 1..=30).text("Floors"))
                    .changed()
                {
                    self.push_undo();
                    self.model.set_building_floors(id, floors);
                }
                ui.horizontal(|ui| {
                    ui.label("Wall Color:");
                    if ui
                        .color_edit_button_rgba_unmultiplied(&mut wall_color)
                        .changed()
                    {
                        self.push_undo();
                        self.model.set_building_wall_color(id, wall_color);
                    }
                });
                egui::ComboBox::from_label("Roof Style")
                    .selected_text(format!("{roof:?}"))
                    .show_ui(ui, |ui| {
                        for opt in [
                            UrbanRoofStyle::Flat,
                            UrbanRoofStyle::Gable,
                            UrbanRoofStyle::Hip,
                            UrbanRoofStyle::Terrace,
                            UrbanRoofStyle::Dome,
                        ] {
                            if ui
                                .selectable_value(&mut roof, opt, format!("{opt:?}"))
                                .clicked()
                            {
                                self.push_undo();
                                self.model.buildings[idx].roof_style = opt;
                                self.model.overrides.building_roof_style.insert(id, opt);
                            }
                        }
                    });
                ui.horizontal(|ui| {
                    if ui.button("Add Balcony").clicked() {
                        self.push_undo();
                        self.model.add_balcony_to_building(
                            id,
                            1,
                            0,
                            UrbanBalconyStyle::WroughtIron,
                        );
                        self.status_message = format!("Added balcony to Building #{id}");
                    }
                    if ui.button("Regenerate Selected").clicked() {
                        self.push_undo();
                        self.model.regenerate_building(id);
                        self.status_message =
                            format!("Regenerated Building #{id} (overrides kept)");
                    }
                    if ui.button("Reset Procedural").clicked() {
                        self.push_undo();
                        self.model.reset_building_to_procedural(id);
                        self.status_message = format!("Reset Building #{id} to procedural");
                    }
                });
            }
            Some(UrbanSelectionKind::Road(id)) => {
                let Some(idx) = self.model.roads.iter().position(|r| r.id == id) else {
                    return;
                };
                let mut width = self.model.roads[idx].width;
                let mut lanes = self.model.roads[idx].lanes;
                let mut one_way = self.model.roads[idx].one_way;
                ui.heading(format!("Road: {}", self.model.roads[idx].name));
                if ui
                    .add(egui::Slider::new(&mut width, 3.0..=30.0).text("Width (m)"))
                    .changed()
                {
                    self.push_undo();
                    self.model.roads[idx].width = width;
                    self.model.overrides.road_width.insert(id, width);
                }
                if ui
                    .add(egui::Slider::new(&mut lanes, 1..=8).text("Lanes"))
                    .changed()
                {
                    self.push_undo();
                    self.model.roads[idx].lanes = lanes;
                    self.model.overrides.road_lanes.insert(id, lanes);
                }
                if ui.checkbox(&mut one_way, "One-Way").changed() {
                    self.push_undo();
                    self.model.roads[idx].one_way = one_way;
                    self.model.overrides.road_one_way.insert(id, one_way);
                }
            }
            Some(UrbanSelectionKind::TrafficLight(id)) => {
                let Some(_idx) = self.model.traffic_lights.iter().position(|t| t.id == id) else {
                    return;
                };
                ui.heading(format!("Traffic Light #{id}"));
                ui.horizontal(|ui| {
                    for phase in [
                        TrafficLightPhase::Red,
                        TrafficLightPhase::Yellow,
                        TrafficLightPhase::Green,
                    ] {
                        if ui.button(format!("{phase:?}")).clicked() {
                            self.push_undo();
                            self.model.set_traffic_light_phase(id, phase);
                        }
                    }
                });
            }
            _ => {
                ui.label("Select a building, road, or traffic light above to inspect & edit.");
            }
        }
    }
}
