fn material_surface_alpha(opacity: f32, vertex_alpha: f32, texture_alpha: f32) -> f32 {
    return clamp(clamp(opacity, 0.0, 1.0) * vertex_alpha * texture_alpha, 0.0, 1.0);
}
