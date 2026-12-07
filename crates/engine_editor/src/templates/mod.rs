//! Modular OOP Project Template System (`templates/`).
//! Each template lives in its own self-contained file implementing `ProjectTemplateBuilder`,
//! declaring its required Content folders, Plugins, World actors, Lights, Blueprints & HUD.

pub(crate) mod benchmark_sponza;
mod first_person;
mod starter_base;
pub mod survival_horror;
mod template_blueprints;
mod third_person;

use crate::{project_browser::ProjectTemplate, EditorApp};

/// Object-oriented builder interface implemented by every Project Template.
pub trait ProjectTemplateBuilder {
    /// Content/ subfolders created automatically on disk.
    fn content_folders(&self) -> &'static [&'static str];
    /// Plugin IDs enabled automatically when creating a project from this template.
    fn required_plugins(&self) -> &'static [&'static str] {
        &[]
    }
    /// Populate the World, Lights, Physics, Blueprints, Audio & HUD for this template.
    fn build(&self, app: &mut EditorApp);
}

/// Dispatches the selected `ProjectTemplate` to its dedicated OOP builder class.
pub fn apply_modular_template(app: &mut EditorApp, template: ProjectTemplate) {
    let builder: Option<Box<dyn ProjectTemplateBuilder>> = match template {
        ProjectTemplate::Blank => {
            app.ctx.world.write().level_name = format!("{}_Blank", app.project_name);
            None
        }
        ProjectTemplate::StarterBase => Some(Box::new(starter_base::StarterBaseTemplate)),
        ProjectTemplate::ThirdPerson => Some(Box::new(third_person::ThirdPersonTemplate)),
        ProjectTemplate::FirstPerson => Some(Box::new(first_person::FirstPersonTemplate)),
        ProjectTemplate::SurvivalHorror => Some(Box::new(survival_horror::SurvivalHorrorTemplate)),
        ProjectTemplate::BenchmarkSponza => Some(Box::new(benchmark_sponza::BenchmarkSponzaTemplate)),
    };

    if let Some(b) = builder {
        for f in b.content_folders() {
            let _ = app.current_project.create_content_folder(f);
        }
        for pid in b.required_plugins() {
            let _ = app.plugins.set_enabled_with_ctx(pid, true, &app.ctx);
        }
        b.build(app);
    }
}
