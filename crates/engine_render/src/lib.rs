//! Pure Vulkan 1.3 Renderer, Dynamic GI, Niagara VFX, and Unreal-style Viewport Modes.

pub mod adaptive_quality;
pub mod area_lights;
pub mod character_shading;
pub mod clustered_lighting;
pub mod color_grading;
pub mod ddgi;
pub mod decals;
pub mod gi;
pub mod gpu_driven;
pub mod gpu_skinning;
pub mod graphics_profiles;
pub mod hdri_studio;
pub mod ibl;
pub mod image_metrics;
pub mod lighting_library;
pub mod lighting_presets;
pub mod material_graph;
pub mod meshlets;
pub mod nextgen_pipeline;
pub mod niagara;
pub mod oit;
pub mod particles;
pub mod path_tracer;
pub mod pbr_material_library;
pub mod physical_lighting;
pub mod post_process;
pub mod probes;
pub mod ray_tracing;
pub mod reflections;
pub mod render_graph;
pub mod shaders;
pub mod shadow_cache;
pub mod stylized_anime;
mod texture_coverage;
pub use engine_assets::texture_path;
pub mod unified_scene;
pub mod view_mode;
pub mod virtual_texture;
pub mod visual_fidelity_m39;
pub mod visual_regression;
pub mod volumetric;
pub mod vulkan_helpers;
pub mod vulkan_renderer;
pub mod water;

#[cfg(test)]
mod shader_vulkan_tests;
