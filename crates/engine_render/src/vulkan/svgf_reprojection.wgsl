fn svgf_ndc_to_pixel(ndc: vec2<f32>, dims: vec2<u32>) -> vec2<f32> {
    // Inverse of primary-ray NDC mapping: image Y increases downward.
    return vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5) * vec2<f32>(dims);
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
