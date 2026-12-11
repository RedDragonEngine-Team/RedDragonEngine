//! Advanced In-Editor Vehicle Editor, Material Lab, Crash Test Lab & Asset Cooker (`engine_editor`).
//!
//! Supports the 4 High-Fidelity Deliverable Vehicles (Automobile, Urban Bus, Motorcycle, Electric Scooter),
//! modular part hierarchy, X-Ray / Interior LOD inspection, Automotive Paint PBR,
//! Multilayer Physical Material Lab, Kinetic Crash Test Lab, and 3D Viewport Spawning without Play.

use engine_assets::ddc::BinaryPackage;
use engine_core::mesh::MeshData;
use engine_core::surface_material::{AutomotiveFinishKind, AutomotivePaintProfile};
use engine_gameplay::vehicle::{
    step_vehicle_physics, DrivingProfile, SeatKind, VehicleInput, VehicleKind, VehicleState,
};
use engine_gameplay::vehicle_hierarchy::{
    HighFidelityVehiclePrefab, IndicatorLightMode, InteriorStreamingLod, VehiclePartCategory,
};
use engine_physics::material_physics::{DestructionBudgetManager, LayeredCompositeMaterial};
use engine_physics::materials::{MaterialInteractionMatrix, MaterialKind, PhysicalMaterial};
use engine_world::geometry_kernel::LoftStation;
use engine_world::vehicle_mesh_builder::{
    synthesize_curved_assembly_mesh, SubPartArticulation, SubPartMeshDesc, SubPartShape,
};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VehicleEditorTab {
    HierarchyAndPaint,
    DrivingAndSurfaceBench,
    MaterialLab,
    CrashTestLab,
}

pub struct VehicleEditorState {
    pub open: bool,
    pub active_tab: VehicleEditorTab,
    pub prefab: HighFidelityVehiclePrefab,
    pub selected_lod: u8,
    pub xray_hide_coachwork: bool,
    pub active_camera_idx: usize,
    pub pending_viewport_spawn: bool,
    pub library_cooked: bool,
    pub status_line: String,

    // Driving & Surface Bench
    pub test_state: VehicleState,
    pub test_surface: MaterialKind,
    pub test_running: bool,
    pub test_throttle: f32,
    pub test_brake: f32,
    pub test_steer: f32,
    pub test_handbrake: bool,
    pub battery_or_fuel_pct: f32,
    pub peak_speed_kmh: f32,
    pub zero_to_60_sec: Option<f32>,
    pub elapsed_sec: f32,

    // Material Lab
    pub mat_lab_energy_j: f32,
    pub mat_lab_selected_stack: usize,
    pub mat_lab_result: String,

    // Crash Test Lab
    pub crash_speed_kmh: f32,
    pub crash_scenario: usize, // 0 Frontal, 1 SideDoor, 2 Rear, 3 RolloverGlass
    pub last_crash_summary: String,
}

impl Default for VehicleEditorState {
    fn default() -> Self {
        Self {
            open: false,
            active_tab: VehicleEditorTab::HierarchyAndPaint,
            prefab: HighFidelityVehiclePrefab::build_reference_automobile(),
            selected_lod: 0,
            xray_hide_coachwork: false,
            active_camera_idx: 0,
            pending_viewport_spawn: false,
            library_cooked: false,
            status_line: "High-Fidelity Vehicle Editor ready (4 Reference Assets available)".into(),
            test_state: VehicleState::default(),
            test_surface: MaterialKind::Asphalt,
            test_running: false,
            test_throttle: 0.0,
            test_brake: 0.0,
            test_steer: 0.0,
            test_handbrake: false,
            battery_or_fuel_pct: 90.0,
            peak_speed_kmh: 0.0,
            zero_to_60_sec: None,
            elapsed_sec: 0.0,
            mat_lab_energy_j: 450.0,
            mat_lab_selected_stack: 0,
            mat_lab_result: "Adjust impact energy to test multilayer penetration.".into(),
            crash_speed_kmh: 65.0,
            crash_scenario: 0,
            last_crash_summary: "No crash test executed yet.".into(),
        }
    }
}

/// Converts a data-driven `HighFidelityVehiclePrefab` into a curved multi-LOD `MeshData`.
pub fn build_prefab_mesh(
    prefab: &HighFidelityVehiclePrefab,
    lod: u8,
    xray_hide_coachwork: bool,
) -> MeshData {
    build_prefab_mesh_filtered(prefab, lod, xray_hide_coachwork, false)
}

/// Builds the static coachwork/interior mesh for a runtime vehicle actor;
/// articulated components are emitted as separate child meshes.
pub fn build_prefab_chassis_mesh(prefab: &HighFidelityVehiclePrefab) -> MeshData {
    build_prefab_mesh_filtered(prefab, 0, false, true)
}

/// Computes a local-space box around attached prefab parts for the runtime
/// solver collider. Dimensions are derived from the same data as the render
/// assembly, so buses and two-wheel vehicles do not inherit sedan bounds.
pub fn vehicle_local_bounds(
    prefab: &HighFidelityVehiclePrefab,
) -> Option<(glam::Vec3, glam::Vec3)> {
    let mut min = glam::Vec3::splat(f32::INFINITY);
    let mut max = glam::Vec3::splat(f32::NEG_INFINITY);
    let mut found = false;
    for part in prefab.parts.iter().filter(|part| part.attached) {
        let center = glam::Vec3::from_array(part.local_offset);
        let extent = glam::Vec3::from_array(part.dimensions).abs() * 0.5;
        if !center.is_finite() || !extent.is_finite() {
            return None;
        }
        min = min.min(center - extent);
        max = max.max(center + extent);
        found = true;
    }
    found.then_some((min, max))
}

fn part_display_color(category: VehiclePartCategory, body_color: [f32; 4]) -> [f32; 4] {
    match category {
        VehiclePartCategory::WheelTire | VehiclePartCategory::Wiper => [0.11, 0.11, 0.13, 1.0],
        VehiclePartCategory::BrakeDisc
        | VehiclePartCategory::EngineBlock
        | VehiclePartCategory::ChainDrive
        | VehiclePartCategory::GearShifter
        | VehiclePartCategory::Pedal
        | VehiclePartCategory::Handrail
        | VehiclePartCategory::Handlebar => [0.82, 0.85, 0.90, 1.0],
        VehiclePartCategory::WindowGlass => [0.10, 0.11, 0.14, 1.0],
        VehiclePartCategory::Headlight | VehiclePartCategory::DestinationDisplay => {
            [0.98, 0.95, 0.80, 1.0]
        }
        VehiclePartCategory::Taillight => [0.95, 0.12, 0.15, 1.0],
        VehiclePartCategory::SteeringWheel => [0.58, 0.34, 0.17, 1.0],
        VehiclePartCategory::Dashboard => [0.07, 0.44, 0.92, 1.0],
        VehiclePartCategory::InstrumentCluster => [0.10, 0.84, 1.00, 1.0],
        VehiclePartCategory::InfotainmentDisplay => [0.08, 0.56, 0.96, 1.0],
        VehiclePartCategory::Seat => [0.16, 0.17, 0.22, 1.0],
        VehiclePartCategory::Mirror => [0.22, 0.25, 0.30, 1.0],
        _ => body_color,
    }
}

fn part_shape_for_category(category: VehiclePartCategory) -> SubPartShape {
    match category {
        VehiclePartCategory::Seat => SubPartShape::Seat,
        VehiclePartCategory::Handrail => SubPartShape::HandrailFrame,
        VehiclePartCategory::SteeringWheel => SubPartShape::SteeringWheel,
        VehiclePartCategory::WindowGlass => SubPartShape::WindowFrame,
        _ => SubPartShape::Box,
    }
}

/// Builds the static coachwork/exterior mesh for a runtime vehicle actor when a dedicated
/// high-poly 3D cockpit & animated steering wheel child assembly is attached!
pub fn build_prefab_exterior_shell_mesh(prefab: &HighFidelityVehiclePrefab) -> MeshData {
    build_prefab_mesh_with_options(prefab, 0, false, true, true)
}

fn build_prefab_mesh_filtered(
    prefab: &HighFidelityVehiclePrefab,
    lod: u8,
    xray_hide_coachwork: bool,
    exclude_articulated: bool,
) -> MeshData {
    build_prefab_mesh_with_options(prefab, lod, xray_hide_coachwork, exclude_articulated, false)
}

fn build_prefab_mesh_with_options(
    prefab: &HighFidelityVehiclePrefab,
    lod: u8,
    xray_hide_coachwork: bool,
    exclude_articulated: bool,
    exclude_cockpit_parts: bool,
) -> MeshData {
    let stations: Vec<LoftStation> = prefab
        .coachwork_profile
        .iter()
        .map(|s| LoftStation {
            z: s.z,
            center_y: s.center_y,
            half_width: s.half_width,
            half_height: s.half_height,
            superellipse_power: s.roundness_power,
        })
        .collect();

    let pbr = prefab.paint.evaluate_pbr(0.8);
    let visible = prefab.visible_parts_for_interior_lod();
    let mut subparts: Vec<SubPartMeshDesc> = visible
        .into_iter()
        .filter(|part| !exclude_articulated || part.articulation.is_none())
        .filter(|part| {
            !exclude_cockpit_parts
                || !matches!(
                    part.category,
                    VehiclePartCategory::Dashboard
                        | VehiclePartCategory::SteeringWheel
                        | VehiclePartCategory::InstrumentCluster
                        | VehiclePartCategory::InfotainmentDisplay
                        | VehiclePartCategory::GearShifter
                        | VehiclePartCategory::Pedal
                        | VehiclePartCategory::Seat
                )
        })
        .map(|p| {
            let color = part_display_color(p.category, pbr.base_color);
            SubPartMeshDesc {
                local_offset: p.local_offset,
                dimensions: p.dimensions,
                color,
                bevel: !matches!(
                    p.category,
                    VehiclePartCategory::WheelTire | VehiclePartCategory::WindowGlass
                ),
                is_wheel: p.category == VehiclePartCategory::WheelTire,
                is_ring: p.category == VehiclePartCategory::BrakeDisc,
                shape: part_shape_for_category(p.category),
                articulation: p.articulation.as_ref().map(|art| SubPartArticulation {
                    axis: art.axis,
                    pivot: articulation_pivot(p),
                    angle_deg: art.current_deg,
                }),
            }
        })
        .collect();

    // Generate cabin seats from the bus passenger seat anchors.
    if prefab.base.spec.kind == VehicleKind::UrbanBus && lod <= 2 {
        for seat in prefab
            .base
            .seats
            .iter()
            .filter(|seat| seat.kind == SeatKind::Passenger)
        {
            subparts.push(SubPartMeshDesc {
                local_offset: seat.local_pos,
                dimensions: [0.48, 0.64, 0.44],
                color: [0.16, 0.20, 0.25, 1.0],
                bevel: true,
                is_wheel: false,
                is_ring: false,
                shape: SubPartShape::Seat,
                articulation: None,
            });
        }
    }

    synthesize_curved_assembly_mesh(
        &prefab.base.id,
        &stations,
        pbr.base_color,
        &subparts,
        lod,
        xray_hide_coachwork,
    )
}

/// Builds a centered mesh for one moving component so its entity can rotate
/// around an authored hinge pivot at runtime.
pub fn build_articulated_vehicle_part_mesh(
    prefab: &HighFidelityVehiclePrefab,
    part: &engine_gameplay::vehicle_hierarchy::VehiclePartNode,
) -> MeshData {
    let pbr = prefab.paint.evaluate_pbr(0.8);
    let color = part_display_color(part.category, pbr.base_color);
    let desc = SubPartMeshDesc {
        local_offset: [0.0; 3],
        dimensions: part.dimensions,
        color,
        bevel: !matches!(
            part.category,
            VehiclePartCategory::WheelTire | VehiclePartCategory::WindowGlass
        ),
        is_wheel: part.category == VehiclePartCategory::WheelTire,
        is_ring: part.category == VehiclePartCategory::BrakeDisc,
        shape: part_shape_for_category(part.category),
        articulation: None,
    };
    synthesize_curved_assembly_mesh(
        &format!("{}_{}", prefab.base.id, part.id),
        &[],
        pbr.base_color,
        &[desc],
        0,
        false,
    )
}

pub(crate) fn articulation_pivot(
    part: &engine_gameplay::vehicle_hierarchy::VehiclePartNode,
) -> [f32; 3] {
    engine_gameplay::vehicle_hierarchy::articulation_pivot(part)
}

/// Writes the 4 deliverable `.json` prefabs and pre-cooked multi-LOD `.rpak` packages into `assets_dir`.
pub fn cook_vehicle_asset_library(assets_dir: &Path) -> Result<usize, String> {
    let json_paths = HighFidelityVehiclePrefab::write_reference_asset_library(assets_dir)?;
    let prefabs = [
        HighFidelityVehiclePrefab::build_reference_automobile(),
        HighFidelityVehiclePrefab::build_reference_urban_bus(),
        HighFidelityVehiclePrefab::build_reference_motorcycle(),
        HighFidelityVehiclePrefab::build_reference_electric_scooter(),
    ];
    for p in &prefabs {
        let lod0 =
            serde_json::to_vec(&build_prefab_mesh(p, 0, false)).map_err(|e| e.to_string())?;
        let lod1 =
            serde_json::to_vec(&build_prefab_mesh(p, 1, false)).map_err(|e| e.to_string())?;
        let lod2 =
            serde_json::to_vec(&build_prefab_mesh(p, 2, false)).map_err(|e| e.to_string())?;
        let lod3 =
            serde_json::to_vec(&build_prefab_mesh(p, 3, false)).map_err(|e| e.to_string())?;
        let rpak_path = assets_dir.join(format!("{}.rpak", p.base.id));
        BinaryPackage::write(
            &rpak_path,
            &[
                ("mesh_lod0", &lod0),
                ("mesh_lod1", &lod1),
                ("mesh_lod2", &lod2),
                ("mesh_lod3", &lod3),
            ],
        )?;
    }
    Ok(json_paths.len())
}

impl VehicleEditorState {
    pub fn reset_bench(&mut self) {
        self.test_state = VehicleState::default();
        self.peak_speed_kmh = 0.0;
        self.zero_to_60_sec = None;
        self.elapsed_sec = 0.0;
    }

    pub fn draw_window(&mut self, ctx: &egui::Context) {
        if !self.open {
            return;
        }
        let articulation_dt = ctx.input(|input| input.unstable_dt).clamp(0.0, 0.1);
        self.prefab.step_articulations(articulation_dt);
        if !self.library_cooked {
            let dir = Path::new("Saved/DDC/vehicles");
            if let Ok(cnt) = cook_vehicle_asset_library(dir) {
                self.status_line = format!("Cooked {cnt} vehicle prefabs + multi-LOD .rpak packages in Saved/DDC/vehicles/");
            }
            self.library_cooked = true;
        }

        if self.test_running {
            let dt = 1.0 / 60.0;
            let matrix = MaterialInteractionMatrix::default();
            let inter = matrix.resolve(MaterialKind::TireRubber, self.test_surface);
            let penalties = self.prefab.evaluate_functional_damage();
            let mut effective_spec = self.prefab.base.spec.clone();
            effective_spec.acceleration *=
                penalties.engine_torque_mult * inter.dynamic_friction.clamp(0.08, 1.2);
            effective_spec.brake_force *=
                penalties.tire_grip_mult * inter.static_friction.clamp(0.08, 1.2);

            let input = VehicleInput {
                throttle: self.test_throttle,
                brake: self.test_brake,
                steer: (self.test_steer + penalties.steering_pull_bias).clamp(-1.0, 1.0),
                handbrake: self.test_handbrake,
                horn: false,
            };
            step_vehicle_physics(&effective_spec, &mut self.test_state, &input, dt);

            // Electric regenerative braking vs fuel consumption
            if self.prefab.base.powertrain.is_electric
                && self.test_brake > 0.1
                && self.test_state.speed_kmh() > 3.0
            {
                self.battery_or_fuel_pct = (self.battery_or_fuel_pct + 0.02 * dt).min(100.0);
            } else if self.test_throttle > 0.05 {
                self.battery_or_fuel_pct =
                    (self.battery_or_fuel_pct - 0.08 * self.test_throttle * dt).max(0.0);
            }

            let rpm = if self.prefab.base.powertrain.is_electric {
                self.test_state.speed_kmh() * 110.0
            } else {
                (self.prefab.base.powertrain.idle_rpm + self.test_state.speed_kmh() * 45.0)
                    .min(self.prefab.base.powertrain.redline_rpm)
            };
            let gear = ((self.test_state.speed_kmh() / 28.0) as i32 + 1).clamp(1, 6);
            self.prefab.sync_cockpit_telemetry(
                self.test_state.speed_kmh(),
                rpm,
                gear,
                self.test_throttle,
                self.test_brake,
                self.test_steer,
                self.test_handbrake,
                self.battery_or_fuel_pct,
            );

            self.elapsed_sec += dt;
            let kmh = self.test_state.speed_kmh();
            if kmh > self.peak_speed_kmh {
                self.peak_speed_kmh = kmh;
            }
            if self.zero_to_60_sec.is_none() && kmh >= 60.0 {
                self.zero_to_60_sec = Some(self.elapsed_sec);
            }
            ctx.request_repaint();
        }

        let mut open = self.open;
        egui::Window::new("Advanced Vehicle Editor, Material Lab & Crash Lab")
            .open(&mut open)
            .default_size([580.0, 640.0])
            .show(ctx, |ui| {
                // Top Deliverable Asset Bar
                ui.horizontal_wrapped(|ui| {
                    ui.strong("Deliverable Assets:");
                    if ui.button("001 Automobile").clicked() {
                        self.prefab = HighFidelityVehiclePrefab::build_reference_automobile();
                        self.reset_bench();
                    }
                    if ui.button("002 Urban Bus").clicked() {
                        self.prefab = HighFidelityVehiclePrefab::build_reference_urban_bus();
                        self.reset_bench();
                    }
                    if ui.button("003 Motorcycle").clicked() {
                        self.prefab = HighFidelityVehiclePrefab::build_reference_motorcycle();
                        self.reset_bench();
                    }
                    if ui.button("004 E-Scooter").clicked() {
                        self.prefab = HighFidelityVehiclePrefab::build_reference_electric_scooter();
                        self.reset_bench();
                    }
                    if ui.button("Spawn 3D in Viewport").clicked() {
                        self.pending_viewport_spawn = true;
                    }
                    if ui.button("Save & Cook .rpak").clicked() {
                        match cook_vehicle_asset_library(Path::new("assets/vehicles")) {
                            Ok(n) => {
                                self.status_line =
                                    format!("Saved & cooked {n} assets to assets/vehicles/")
                            }
                            Err(e) => self.status_line = format!("Cook error: {e}"),
                        }
                    }
                });

                ui.separator();
                ui.horizontal(|ui| {
                    ui.selectable_value(
                        &mut self.active_tab,
                        VehicleEditorTab::HierarchyAndPaint,
                        "Hierarchy, Paint & Interior",
                    );
                    ui.selectable_value(
                        &mut self.active_tab,
                        VehicleEditorTab::DrivingAndSurfaceBench,
                        "Driving & Surface Bench",
                    );
                    ui.selectable_value(
                        &mut self.active_tab,
                        VehicleEditorTab::MaterialLab,
                        "Material Lab",
                    );
                    ui.selectable_value(
                        &mut self.active_tab,
                        VehicleEditorTab::CrashTestLab,
                        "Crash Test Lab",
                    );
                });
                ui.separator();

                match self.active_tab {
                    VehicleEditorTab::HierarchyAndPaint => self.draw_hierarchy_and_paint(ui),
                    VehicleEditorTab::DrivingAndSurfaceBench => self.draw_driving_bench(ui),
                    VehicleEditorTab::MaterialLab => self.draw_material_lab(ui),
                    VehicleEditorTab::CrashTestLab => self.draw_crash_lab(ui),
                }

                ui.separator();
                ui.small(&self.status_line);
            });
        self.open = open;
    }

    fn draw_hierarchy_and_paint(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.xray_hide_coachwork, "X-Ray (Hide Coachwork)");
            ui.add(egui::Slider::new(&mut self.selected_lod, 0..=4).text("Mesh LOD"));
            egui::ComboBox::from_label("Interior LOD")
                .selected_text(format!("{:?}", self.prefab.interior_lod))
                .show_ui(ui, |ui| {
                    for ilod in [
                        InteriorStreamingLod::FullCabin0,
                        InteriorStreamingLod::SimplifiedCabin1,
                        InteriorStreamingLod::GlassSilhouette2,
                        InteriorStreamingLod::Minimal3,
                    ] {
                        ui.selectable_value(
                            &mut self.prefab.interior_lod,
                            ilod,
                            format!("{ilod:?}"),
                        );
                    }
                });
        });

        let preview_mesh =
            build_prefab_mesh(&self.prefab, self.selected_lod, self.xray_hide_coachwork);
        ui.label(format!(
            "Asset '{}' | Mass: {:.1} kg | Modular Parts: {} (Visible at InteriorLOD: {}) | Triangles: {}",
            self.prefab.base.id,
            self.prefab.base.mass_kg,
            self.prefab.parts.len(),
            self.prefab.visible_parts_for_interior_lod().len(),
            preview_mesh.indices.len() / 3
        ));

        ui.collapsing("Automotive Paint, Clear Coat & Weather Dirt", |ui| {
            ui.horizontal(|ui| {
                ui.label("Color:");
                ui.color_edit_button_rgba_unmultiplied(&mut self.prefab.paint.base_color);
                egui::ComboBox::from_label("Finish")
                    .selected_text(format!("{:?}", self.prefab.paint.finish))
                    .show_ui(ui, |ui| {
                        for f in [
                            AutomotiveFinishKind::MetallicFlake,
                            AutomotiveFinishKind::GlossClearCoat,
                            AutomotiveFinishKind::Pearlescent,
                            AutomotiveFinishKind::Iridescent,
                            AutomotiveFinishKind::Matte,
                            AutomotiveFinishKind::Satin,
                            AutomotiveFinishKind::Chrome,
                            AutomotiveFinishKind::BrushedMetal,
                            AutomotiveFinishKind::CarbonWeave,
                        ] {
                            if ui.selectable_value(&mut self.prefab.paint.finish, f, format!("{f:?}")).clicked() {
                                let rgb = [
                                    self.prefab.paint.base_color[0],
                                    self.prefab.paint.base_color[1],
                                    self.prefab.paint.base_color[2],
                                ];
                                self.prefab.paint = AutomotivePaintProfile::preset(f, rgb);
                            }
                        }
                    });
            });
            ui.add(egui::Slider::new(&mut self.prefab.paint.micro_scratch_wear, 0.0..=1.0).text("Micro-Scratch Wear"));
            ui.add(egui::Slider::new(&mut self.prefab.paint.dirt_amount, 0.0..=1.0).text("Road Dirt / Mud"));
            ui.add(egui::Slider::new(&mut self.prefab.paint.wetness, 0.0..=1.0).text("Rain Wetness"));
            let pbr = self.prefab.paint.evaluate_pbr(0.75);
            ui.small(format!(
                "Resolved PBR -> Metallic: {:.2} | Roughness: {:.2} | ClearCoat: {:.2} (CC Rough: {:.2}) | Anisotropy: {:.2}",
                pbr.metallic, pbr.roughness, pbr.clear_coat, pbr.clear_coat_roughness, pbr.anisotropy
            ));
        });

        ui.collapsing("Cameras & Mirrors", |ui| {
            ui.horizontal_wrapped(|ui| {
                for (ci, cam) in self.prefab.cameras.iter().enumerate() {
                    ui.selectable_value(&mut self.active_camera_idx, ci, &cam.id);
                }
            });
            ui.checkbox(
                &mut self.prefab.mirrors.enabled,
                "Planar / RTT Mirrors Enabled",
            );
            ui.label(format!(
                "Mirror Budget: {}x{} @ {} Hz (Cull: {:.0}m)",
                self.prefab.mirrors.resolution_px[0],
                self.prefab.mirrors.resolution_px[1],
                self.prefab.mirrors.update_hz,
                self.prefab.mirrors.cull_distance_m
            ));
        });

        ui.collapsing("Cockpit Instruments & Infotainment", |ui| {
            ui.horizontal_wrapped(|ui| {
                for g in &self.prefab.gauges {
                    ui.label(format!("[{}: {:.0} {}]", g.id, g.current_value, g.unit));
                }
            });
            ui.horizontal_wrapped(|ui| {
                for (k, mode) in &self.prefab.indicators {
                    if *mode != IndicatorLightMode::Off {
                        ui.colored_label(egui::Color32::YELLOW, format!("WARN {k} ({mode:?})"));
                    }
                }
            });
            ui.label(format!(
                "Steering Wheel: {:.1} deg | Pedals T:{:.2} B:{:.2} | Infotainment: {} ({})",
                self.prefab.controls.steering_wheel_deg,
                self.prefab.controls.throttle_pedal,
                self.prefab.controls.brake_pedal,
                self.prefab.infotainment.source,
                self.prefab.infotainment.active_station_or_track
            ));
        });

        ui.separator();
        ui.strong("Modular Parts, Physical Materials & Articulated Doors/Ramps/Stems:");
        egui::ScrollArea::vertical()
            .max_height(210.0)
            .show(ui, |ui| {
                for idx in 0..self.prefab.parts.len() {
                    let p = &self.prefab.parts[idx];
                    let status = if !p.attached {
                        "DETACHED".to_string()
                    } else {
                        format!(
                            "{:.0}% ({:.1}mm dent)",
                            p.damage.integrity * 100.0,
                            p.damage.plastic_dent_mm
                        )
                    };
                    let row_label = format!(
                        "{} [{:?} | {:?}] — {}",
                        p.id, p.physical_material, p.collider_role, status
                    );
                    let art_state = p
                        .articulation
                        .as_ref()
                        .map(|a| (a.jammed, a.current_deg > 1.0));
                    let pid = p.id.clone();
                    ui.horizontal(|ui| {
                        ui.label(row_label);
                        if let Some((jammed, is_open)) = art_state {
                            let btn = if jammed {
                                "JAMMED"
                            } else if is_open {
                                "Close"
                            } else {
                                "Open"
                            };
                            if ui.small_button(btn).clicked() && !jammed {
                                self.prefab.set_part_open(&pid, !is_open);
                            }
                        }
                    });
                }
            });
    }

    fn draw_driving_bench(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Surface:");
            for surf in [
                MaterialKind::Asphalt,
                MaterialKind::AsphaltWet,
                MaterialKind::Gravel,
                MaterialKind::Sand,
                MaterialKind::Mud,
                MaterialKind::Ice,
            ] {
                ui.selectable_value(&mut self.test_surface, surf, format!("{surf:?}"));
            }
        });
        ui.horizontal(|ui| {
            ui.label("Profile:");
            for p in [
                DrivingProfile::Arcade,
                DrivingProfile::SemiRealistic,
                DrivingProfile::Simulation,
            ] {
                ui.selectable_value(&mut self.prefab.base.profile, p, format!("{p:?}"));
            }
            ui.checkbox(&mut self.prefab.base.assists.abs, "ABS");
            ui.checkbox(&mut self.prefab.base.assists.traction_control, "TC");
            ui.checkbox(&mut self.prefab.base.assists.esc, "ESC");
        });

        ui.horizontal(|ui| {
            if ui
                .button(if self.test_running {
                    "Pause"
                } else {
                    "Start Simulation"
                })
                .clicked()
            {
                self.test_running = !self.test_running;
            }
            if ui.button("Full Throttle").clicked() {
                self.test_running = true;
                self.test_throttle = 1.0;
                self.test_brake = 0.0;
                self.test_handbrake = false;
            }
            if ui.button("Brake / Regen").clicked() {
                self.test_throttle = 0.0;
                self.test_brake = 1.0;
            }
            if ui.button("Reset").clicked() {
                self.reset_bench();
            }
        });
        ui.add(egui::Slider::new(&mut self.test_throttle, 0.0..=1.0).text("Throttle"));
        ui.add(egui::Slider::new(&mut self.test_brake, 0.0..=1.0).text("Brake"));
        ui.add(egui::Slider::new(&mut self.test_steer, -1.0..=1.0).text("Steer"));

        let mat_info = PhysicalMaterial::preset(self.test_surface);
        ui.label(format!(
            "Surface '{}' -> Static Friction: {:.2}, Dynamic: {:.2}, Rolling Res: {:.3}",
            mat_info.name,
            mat_info.static_friction,
            mat_info.dynamic_friction,
            mat_info.rolling_resistance
        ));
        ui.label(format!(
            "Speed: {:.1} km/h (Peak: {:.1}) | Energy: {:.1}% | 0-60 km/h: {}",
            self.test_state.speed_kmh(),
            self.peak_speed_kmh,
            self.battery_or_fuel_pct,
            self.zero_to_60_sec
                .map(|s| format!("{s:.2}s"))
                .unwrap_or_else(|| "--".into())
        ));
    }

    fn draw_material_lab(&mut self, ui: &mut egui::Ui) {
        ui.heading("Physical & Multilayer Composite Material Lab");
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.mat_lab_selected_stack, 0, "Car Body (4-Layer)");
            ui.selectable_value(
                &mut self.mat_lab_selected_stack,
                1,
                "Laminated Glass (3-Layer)",
            );
            ui.selectable_value(
                &mut self.mat_lab_selected_stack,
                2,
                "Seat Upholstery (4-Layer)",
            );
            ui.selectable_value(&mut self.mat_lab_selected_stack, 3, "Radial Tire (4-Layer)");
        });
        ui.add(
            egui::Slider::new(&mut self.mat_lab_energy_j, 10.0..=15000.0)
                .logarithmic(true)
                .text("Impact Energy (J)"),
        );
        if ui.button("Simulate Multilayer Penetration").clicked() {
            let mut stack = match self.mat_lab_selected_stack {
                0 => LayeredCompositeMaterial::car_body_panel(),
                1 => LayeredCompositeMaterial::laminated_windshield(),
                2 => LayeredCompositeMaterial::upholstered_seat(),
                _ => LayeredCompositeMaterial::radial_tire_assembly(),
            };
            let exposed = stack.apply_surface_penetration(self.mat_lab_energy_j);
            let layers_desc: Vec<String> = stack
                .layers
                .iter()
                .map(|l| format!("{}:{:.0}%", l.name, l.integrity * 100.0))
                .collect();
            self.mat_lab_result = format!(
                "Stack '{}' @ {:.0} J -> Exposed: {:?} | Layers: [{}]",
                stack.name,
                self.mat_lab_energy_j,
                exposed.unwrap_or_else(|| "FULL_BREACH".into()),
                layers_desc.join(", ")
            );
        }
        ui.label(&self.mat_lab_result);
        ui.separator();
        ui.strong("SI Physical Material Reference Catalog:");
        egui::ScrollArea::vertical().max_height(190.0).show(ui, |ui| {
            for kind in [
                MaterialKind::HighStrengthSteel,
                MaterialKind::StructuralSteel,
                MaterialKind::Aluminum,
                MaterialKind::CarbonFiber,
                MaterialKind::LaminatedGlass,
                MaterialKind::TemperedGlass,
                MaterialKind::Polycarbonate,
                MaterialKind::TireRubber,
                MaterialKind::Leather,
                MaterialKind::FoamPadding,
            ] {
                let pm = PhysicalMaterial::preset(kind);
                ui.label(format!(
                    "{:<24} | {:>5.0} kg/m³ | Yield: {:>5.1} MPa | Frac: {:>6.0} J | mu_s: {:.2}",
                    pm.name, pm.density_kg_m3, pm.yield_strength_mpa, pm.fracture_energy_j, pm.static_friction
                ));
            }
        });
    }

    fn draw_crash_lab(&mut self, ui: &mut egui::Ui) {
        ui.heading("Controlled Kinetic Crash Test Lab");
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.crash_scenario, 0, "Frontal Barrier");
            ui.selectable_value(&mut self.crash_scenario, 1, "Lateral Side Impact");
            ui.selectable_value(&mut self.crash_scenario, 2, "Rear Impact");
            ui.selectable_value(&mut self.crash_scenario, 3, "Rollover / Roof & Glass");
        });
        ui.add(
            egui::Slider::new(&mut self.crash_speed_kmh, 10.0..=180.0).text("Impact Speed (km/h)"),
        );

        let v_mps = self.crash_speed_kmh / 3.6;
        let kinetic_j = 0.5 * self.prefab.base.mass_kg * v_mps * v_mps;
        let impulse_ns = self.prefab.base.mass_kg * v_mps;
        ui.label(format!(
            "Kinetic Energy E_k: {:.0} J ({:.1} kJ) | Linear Impulse: {:.0} N·s",
            kinetic_j,
            kinetic_j * 0.001,
            impulse_ns
        ));

        ui.horizontal(|ui| {
            if ui.button("Execute Crash Impact").clicked() {
                let mut budget = DestructionBudgetManager::default();
                let target_ids: Vec<String> = self
                    .prefab
                    .parts
                    .iter()
                    .filter(|p| match self.crash_scenario {
                        0 => p.local_offset[2] > 0.35,
                        1 => p.local_offset[0] < -0.15 || p.category == VehiclePartCategory::Door,
                        2 => p.local_offset[2] < -0.35,
                        _ => matches!(p.category, VehiclePartCategory::WindowGlass | VehiclePartCategory::Mirror | VehiclePartCategory::Handlebar),
                    })
                    .map(|p| p.id.clone())
                    .collect();
                let share = (kinetic_j / (target_ids.len().max(1) as f32 * 3.2)).max(250.0);
                for pid in &target_ids {
                    self.prefab.apply_localized_impact(pid, share, &mut budget);
                }
                let pen = self.prefab.evaluate_functional_damage();
                self.last_crash_summary = format!(
                    "Impacted {} parts @ {:.0} km/h -> Detached: {}, Jammed Doors: {}, Engine Mult: {:.2}, Grip Mult: {:.2}, Visibility: {:.0}%",
                    target_ids.len(),
                    self.crash_speed_kmh,
                    pen.detached_parts,
                    pen.jammed_doors,
                    pen.engine_torque_mult,
                    pen.tire_grip_mult,
                    pen.windshield_visibility * 100.0
                );
            }
            if ui.button("Repair & Restore Vehicle").clicked() {
                self.prefab.repair_all();
                self.last_crash_summary = "All vehicle parts, layers, glass, and hinges restored to 100%.".into();
            }
        });

        ui.label(&self.last_crash_summary);
    }
}

#[cfg(test)]
mod runtime_articulation_tests {
    use super::*;

    #[test]
    fn runtime_chassis_mesh_separates_articulated_doors() {
        let prefab = HighFidelityVehiclePrefab::build_reference_automobile();
        let full = build_prefab_mesh(&prefab, 0, false);
        let chassis = build_prefab_chassis_mesh(&prefab);
        let door = prefab
            .parts
            .iter()
            .find(|part| part.id == "door_front_left")
            .unwrap();
        let door_mesh = build_articulated_vehicle_part_mesh(&prefab, door);
        assert!(
            full.indices.len() > chassis.indices.len(),
            "the static runtime mesh must omit moving part geometry"
        );
        assert!(!door_mesh.vertices.is_empty() && !door_mesh.indices.is_empty());
        let max_x = door_mesh
            .vertices
            .iter()
            .map(|vertex| vertex.position[0].abs())
            .fold(0.0_f32, f32::max);
        assert!(
            max_x <= door.dimensions[0] * 0.6,
            "moving part mesh must be centered at its local pivot frame"
        );
        assert_eq!(articulation_pivot(door), [0.0, 0.0, 0.53]);
        let hood = prefab
            .parts
            .iter()
            .find(|part| part.id == "hood_front")
            .unwrap();
        assert_eq!(articulation_pivot(hood), [0.0, 0.0, -0.625]);
    }

    #[test]
    fn runtime_vehicle_bounds_follow_each_reference_prefab_geometry() {
        let prefabs = [
            HighFidelityVehiclePrefab::build_reference_automobile(),
            HighFidelityVehiclePrefab::build_reference_urban_bus(),
            HighFidelityVehiclePrefab::build_reference_motorcycle(),
            HighFidelityVehiclePrefab::build_reference_electric_scooter(),
        ];
        let mut lengths = Vec::new();
        for prefab in &prefabs {
            let (min, max) =
                vehicle_local_bounds(prefab).expect("reference prefab should have bounds");
            assert!(
                min.cmplt(max).all(),
                "{} bounds must have positive extent",
                prefab.base.id
            );
            for part in prefab.parts.iter().filter(|part| part.attached) {
                let center = glam::Vec3::from_array(part.local_offset);
                let extent = glam::Vec3::from_array(part.dimensions).abs() * 0.5;
                assert!(min.cmple(center - extent).all() && max.cmpge(center + extent).all());
            }
            lengths.push((max.z - min.z).abs());
        }
        assert!(
            lengths[1] > lengths[0] * 2.0,
            "bus bounds should reflect its longer body"
        );
        assert!(
            lengths[3] < lengths[0] * 0.5,
            "scooter bounds should reflect its compact frame"
        );
    }
}
