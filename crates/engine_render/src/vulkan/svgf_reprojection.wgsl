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
