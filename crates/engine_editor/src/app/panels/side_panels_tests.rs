use super::*;
use engine_core::project::ProjectManifest;
use engine_core::world::{LightComponent, World};

struct TestUi {
    ctx: egui::Context,
    details: bool,
    labels: Vec<(String, egui::Pos2)>,
}

impl TestUi {
    fn frame(&mut self, app: &mut EditorApp, events: Vec<egui::Event>) {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(900.0, 1700.0),
            )),
            events,
            ..Default::default()
        };
        let output = self.ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                if self.details {
                    app.draw_details_contents(ui);
                } else {
                    app.draw_outliner_contents(ui, "Test");
                }
            });
        });
        self.labels = output
            .shapes
            .iter()
            .filter_map(|s| {
                if let egui::Shape::Text(t) = &s.shape {
                    let rect = s.clip_rect.intersect(t.visual_bounding_rect());
                    if rect.is_positive() {
                        return Some((t.galley.text().to_owned(), rect.center()));
                    }
                }
                None
            })
            .collect();
    }

    fn click(&mut self, app: &mut EditorApp, label: &str) {
        self.frame(app, vec![]);
        let pos = self
            .labels
            .iter()
            .find(|(text, _)| text == label)
            .unwrap_or_else(|| panic!("missing {label} in {:?}", self.labels))
            .1;
        self.frame(app, vec![egui::Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            self.frame(
                app,
                vec![egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                }],
            );
        }
    }
}

#[test]
fn outliner_and_inspector_edits_survive_undo_redo_and_project_reopen() {
    let mut app = EditorApp::new(&[], false);
    let mut project = ProjectManifest::new("InspectorFixture", "Empty");
    let root = std::env::temp_dir().join(format!("rde-inspector-{}", EntityId::new_v4()));
    project.custom_root_dir = Some(root.clone());
    project.init_on_disk().unwrap();
    let mut world = World::new("InspectorFixture");
    let obj = world.spawn(Entity::new("Fixture Object").with_mesh("cube", "default"));
    let lamp = world
        .spawn(Entity::new("Fixture Lamp").with_light(LightComponent::point([1.0; 3], 8.0, 14.0)));
    let shadows = world
        .get(lamp)
        .unwrap()
        .light
        .as_ref()
        .unwrap()
        .cast_shadows;
    world.save_to_file(&project.scene_path()).unwrap();
    app.load_project(project.clone());
    let mut ui = TestUi {
        ctx: Default::default(),
        details: false,
        labels: Vec::new(),
    };
    ui.ctx.style_mut(|s| s.animation_time = 0.0);
    ui.click(&mut app, "Fixture Object");
    assert_eq!(app.selected_entity, Some(obj));
    ui.details = true;
    ui.click(&mut app, "default");
    ui.click(&mut app, "aluminum");
    let material = |app: &EditorApp| {
        app.ctx
            .world
            .read()
            .get(obj)
            .unwrap()
            .material
            .clone()
            .unwrap()
    };
    assert_eq!(material(&app), "aluminum");
    app.perform_undo();
    assert_eq!(material(&app), "default");
    app.perform_redo();
    assert_eq!(material(&app), "aluminum");
    ui.details = false;
    ui.click(&mut app, "Fixture Lamp");
    assert_eq!(app.selected_entity, Some(lamp));
    ui.details = true;
    ui.click(&mut app, "Ombre Dinamiche");
    let casts = |app: &EditorApp| {
        app.ctx
            .world
            .read()
            .get(lamp)
            .unwrap()
            .light
            .as_ref()
            .unwrap()
            .cast_shadows
    };
    assert_eq!(casts(&app), !shadows);
    app.perform_undo();
    assert_eq!(casts(&app), shadows);
    app.perform_redo();
    assert_eq!(casts(&app), !shadows);
    app.save_current_project();
    let reopened = ProjectManifest::load_from_manifest_file(&project.manifest_path()).unwrap();
    app.load_project(reopened);
    assert_eq!(material(&app), "aluminum");
    assert_eq!(casts(&app), !shadows);
    std::fs::remove_dir_all(root).unwrap();
}
