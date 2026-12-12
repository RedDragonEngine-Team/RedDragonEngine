fn svgf_ndc_to_pixel(ndc: vec2<f32>, dims: vec2<u32>) -> vec2<f32> {
    // Vulkan clip-space already has Y-down (`proj.y_axis.y *= -1.0`), so NDC [-1, +1] maps directly to [0, dims].
    return vec2<f32>(ndc.x * 0.5 + 0.5, ndc.y * 0.5 + 0.5) * vec2<f32>(dims);
}

fn svgf_motion_px(prev_pixel: vec2<f32>, pixel: vec2<u32>) -> f32 {
    return distance(prev_pixel, vec2<f32>(pixel) + vec2<f32>(0.5));
}

fn svgf_is_moving(motion_px: f32) -> bool {
    return motion_px > 0.65;
}

fn svgf_valid_range(value: f32) -> bool {
    // Positive finite IEEE-754 values, excluding zero and the miss sentinel.
    let bits = bitcast<u32>(value);
    return bits > 0u && bits < 0x7f800000u;
}

fn svgf_history_depth_matches(hit_pos: vec3<f32>, prev_eye: vec3<f32>, history_range: f32) -> bool {
    if (!svgf_valid_range(history_range)) { return false; }
    // The previous G-buffer stores ray length from the previous eye, not view-space Z.
    let expected_range = distance(hit_pos, prev_eye);
    return svgf_valid_range(expected_range)
        && abs(expected_range - history_range) < max(expected_range * 0.08, 0.07);
}

// Store a signed 16-bit normal, full f32 ray range, and entity ID in the existing 16-byte record.
fn svgf_pack_surface(normal: vec3<f32>, ray_range: f32, entity_id: u32) -> vec4<u32> {
    return vec4<u32>(pack2x16snorm(normal.xy), pack2x16snorm(vec2<f32>(normal.z, 0.0)),
        bitcast<u32>(ray_range), entity_id);
}

fn svgf_surface_normal(surface: vec4<u32>) -> vec3<f32> {
    return vec3<f32>(unpack2x16snorm(surface.x), unpack2x16snorm(surface.y).x);
}

fn svgf_surface_range(surface: vec4<u32>) -> f32 {
    return bitcast<f32>(surface.z);
}

fn svgf_same_entity(surface: vec4<u32>, sample_surface: vec4<u32>) -> bool {
    return surface.w != 0u && sample_surface.w == surface.w;
}

fn svgf_history_matches(surface: vec4<u32>, history: vec4<u32>, normal: vec3<f32>,
    hit_pos: vec3<f32>, prev_eye: vec3<f32>) -> bool {
    return svgf_same_entity(surface, history)
        && svgf_history_depth_matches(hit_pos, prev_eye, svgf_surface_range(history))
        && dot(normal, svgf_surface_normal(history)) > 0.88;
}

// M48 ReSTIR DI: the second 16-bit snorm lane (previously always 0) carries the primary-hit metallic factor.
fn svgf_pack_surface_m(normal: vec3<f32>, ray_range: f32, entity_id: u32, metallic: f32) -> vec4<u32> {
    return vec4<u32>(pack2x16snorm(normal.xy), pack2x16snorm(vec2<f32>(normal.z, clamp(metallic, 0.0, 1.0))),
        bitcast<u32>(ray_range), entity_id);
}