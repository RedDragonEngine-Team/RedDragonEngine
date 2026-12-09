fn d_ggx(ndh: f32, roughness: f32) -> f32 {
    let a = roughness * roughness;
    let a2 = a * a;
    let denom = ndh * ndh * (a2 - 1.0) + 1.0;
    return a2 / max(PI * denom * denom, 0.0001);
}

fn g_schlick_ggx(ndv: f32, roughness: f32) -> f32 {
    let r = roughness + 1.0;
    let k = (r * r) * 0.125;
    return ndv / max(ndv * (1.0 - k) + k, 0.0001);
}

fn g_smith(ndv: f32, ndl: f32, roughness: f32) -> f32 {
    return g_schlick_ggx(ndv, roughness) * g_schlick_ggx(ndl, roughness);
}

fn f_schlick(cos_theta: f32, f0: vec3<f32>) -> vec3<f32> {
    let t = clamp(1.0 - cos_theta, 0.0, 1.0);
    let t2 = t * t;
    return f0 + (vec3<f32>(1.0) - f0) * (t2 * t2 * t);
}


// Color textures and authored surface factors are stored in sRGB.
fn material_surface_alpha(opacity: f32, vertex_alpha: f32, texture_alpha: f32) -> f32 {
    return clamp(clamp(opacity, 0.0, 1.0) * vertex_alpha * texture_alpha, 0.0, 1.0);
}

fn material_srgb_to_linear(color: vec3<f32>) -> vec3<f32> {
    let c = clamp(color, vec3<f32>(0.0), vec3<f32>(1.0));
    return select(pow((c + 0.055) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045));
}

// Fixed dielectric coat used by the legacy ClearCoat shading model.
fn clear_coat_specular(ndh: f32, hdv: f32, ndv: f32, ndl: f32) -> vec3<f32> {
    let roughness = 0.08;
    let f = f_schlick(hdv, vec3<f32>(0.04));
    return 0.75 * d_ggx(ndh, roughness) * g_smith(ndv, ndl, roughness) * f
        / max(4.0 * ndv * ndl, 0.001);
}
