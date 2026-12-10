fn d_ggx(ndh: f32, roughness: f32) -> f32 {
    let r = clamp(roughness, 0.045, 1.0);
    let a = r * r;
    let a2 = a * a;
    let nh = clamp(ndh, 0.0, 1.0);
    let nh2 = nh * nh;
    // Floor roughness, not the denominator: clipping it destroys the smooth lobe.
    let denom = (1.0 - nh2) + a2 * nh2;
    return a2 / (PI * denom * denom);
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


// Decode values authored in sRGB, leaving alpha and other data channels untouched.
fn material_srgb_to_linear(color: vec3<f32>) -> vec3<f32> {
    let c = clamp(color, vec3<f32>(0.0), vec3<f32>(1.0));
    return select(pow((c + 0.055) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045));
}

fn material_linear_to_srgb(color: vec3<f32>) -> vec3<f32> {
    let c = clamp(color, vec3<f32>(0.0), vec3<f32>(1.0));
    return select(1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055, 12.92 * c, c <= vec3<f32>(0.0031308));
}

// In the linear convention, the texture view has already decoded sRGB.
fn material_albedo(factor: vec3<f32>, vertex: vec3<f32>, texel: vec3<f32>, linear_factors: bool) -> vec3<f32> {
    let product = factor * vertex * texel;
    if (linear_factors) {
        return product;
    }
    return material_srgb_to_linear(product);
}

fn material_emissive(factor: vec3<f32>, texel: vec3<f32>, strength: f32, linear_factors: bool) -> vec3<f32> {
    if (linear_factors) {
        return factor * texel * strength;
    }
    return material_srgb_to_linear(factor) * material_srgb_to_linear(texel) * strength;
}

// Fixed dielectric coat used by the legacy ClearCoat shading model.
fn clear_coat_specular(ndh: f32, hdv: f32, ndv: f32, ndl: f32) -> vec3<f32> {
    let roughness = 0.08;
    let f = f_schlick(hdv, vec3<f32>(0.04));
    return 0.75 * d_ggx(ndh, roughness) * g_smith(ndv, ndl, roughness) * f
        / max(4.0 * ndv * ndl, 0.001);
}
