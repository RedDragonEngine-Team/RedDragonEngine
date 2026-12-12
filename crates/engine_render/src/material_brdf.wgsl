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

// Mandato 48 WS04: Exact Height-Correlated Smith GGX visibility V = G2 / (4 * ndv * ndl).
// Matches `v_smith_ggx_aniso` continuously at `anisotropy = 0.0`.
fn v_smith_ggx_correlated(ndv: f32, ndl: f32, roughness: f32) -> f32 {
    let r = clamp(roughness, 0.045, 1.0);
    let a = r * r;
    let a2 = a * a;
    let nv = clamp(ndv, 1e-4, 1.0);
    let nl = clamp(ndl, 1e-4, 1.0);
    let gv = nl * sqrt(nv * nv * (1.0 - a2) + a2);
    let gl = nv * sqrt(nl * nl * (1.0 - a2) + a2);
    return 0.5 / max(gv + gl, 1e-5);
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

// Mandato 31 WS07: Anisotropic GGX NDF (Burley / Disney Principled BRDF).
fn d_ggx_aniso(ndh: f32, tdh: f32, bdh: f32, roughness: f32, anisotropy: f32) -> f32 {
    let r = clamp(roughness, 0.045, 1.0);
    let a = r * r;
    let aspect = sqrt(1.0 - 0.9 * clamp(anisotropy, -1.0, 1.0));
    let ax = max(a / max(aspect, 0.1), 0.002);
    let ay = max(a * aspect, 0.002);
    let tx = tdh / ax;
    let by = bdh / ay;
    let nh = clamp(ndh, 0.0, 1.0);
    let denom = tx * tx + by * by + nh * nh;
    return 1.0 / max(PI * ax * ay * denom * denom, 1e-6);
}

// Mandato 31 WS07/WS12: Estevez & Kulla "Charlie" sheen NDF for velvet, satin, and cloth fibers.
fn d_charlie_sheen(ndh: f32, sheen_roughness: f32) -> f32 {
    let r = clamp(sheen_roughness, 0.07, 1.0);
    let inv_r = 1.0 / r;
    let cos2h = clamp(ndh * ndh, 0.0, 1.0);
    let sin2h = max(1.0 - cos2h, 1e-4);
    return (2.0 + inv_r) * pow(sin2h, inv_r * 0.5) / (2.0 * PI);
}

// Mandato 31 WS07: Airy thin-film interference iridescence (soap, oil slick, automotive pearl, beetle shell).
fn eval_thin_film_iridescence(cos_theta: f32, film_nm: f32, film_ior: f32) -> vec3<f32> {
    let c = clamp(cos_theta, 0.0, 1.0);
    let sin2_t = (1.0 - c * c) / max(film_ior * film_ior, 1.0);
    let cos_t = sqrt(max(1.0 - sin2_t, 0.0));
    let opd = 2.0 * film_ior * max(film_nm, 0.0) * cos_t;
    let phase = vec3<f32>(opd / 650.0, opd / 532.0, opd / 460.0) * (2.0 * PI);
    return clamp(vec3<f32>(0.5) + 0.5 * cos(phase + vec3<f32>(PI)), vec3<f32>(0.0), vec3<f32>(1.0));
}

// Mandato 31 WS07: Turquin / Karis analytical single-scatter directional albedo estimate & energy-conserving
// multi-scatter compensation factor (`F_ss_albedo + F_ms_albedo <= 1.0` strictly!).
fn approx_ggx_directional_albedo(ndv: f32, roughness: f32) -> vec2<f32> {
    let r = clamp(roughness, 0.045, 1.0);
    let a = r * r;
    let c0 = vec4<f32>(-1.0, -0.0275, -0.572, 0.022);
    let c1 = vec4<f32>(1.0, 0.0425, 1.04, -0.04);
    let r4 = a * c0 + c1;
    let a004 = min(r4.x * r4.x, exp2(-9.28 * clamp(ndv, 0.001, 1.0))) * r4.x + r4.y;
    return clamp(vec2<f32>(-1.04, 1.04) * a004 + r4.zw, vec2<f32>(0.0), vec2<f32>(1.0));
}

// Directional single-scattering albedo is A+B for a unit reflector.
// Including material F0 in this denominator would amplify smooth dielectrics twice.
fn turquin_multiscatter_from_ab(ab: vec2<f32>, f0: vec3<f32>) -> vec3<f32> {
    let ess = clamp(ab.x + ab.y, 0.25, 1.0);
    return 1.0 + clamp(f0, vec3<f32>(0.0), vec3<f32>(1.0)) * (1.0 / ess - 1.0);
}

fn turquin_multiscatter_comp(ndv: f32, roughness: f32, f0: vec3<f32>) -> vec3<f32> {
    let r = clamp(roughness, 0.045, 1.0);
    let nv = clamp(ndv, 0.001, 1.0);
    let e_loss_r1 = nv * log(1.0 + 1.0 / nv);
    let ess = clamp(1.0 - pow(r, 2.35 + 0.65 * nv) * e_loss_r1, 0.25, 1.0);
    return 1.0 + clamp(f0, vec3<f32>(0.0), vec3<f32>(1.0)) * (1.0 / ess - 1.0);
}

fn directional_specular_reflectance_m48(ndv: f32, roughness: f32, f0: vec3<f32>) -> vec3<f32> {
    let r = clamp(roughness, 0.045, 1.0);
    let nv = clamp(ndv, 0.001, 1.0);
    let e_loss_r1 = nv * log(1.0 + 1.0 / nv);
    let ess = clamp(1.0 - pow(r, 2.35 + 0.65 * nv) * e_loss_r1, 0.25, 1.0);
    let f0c = clamp(f0, vec3<f32>(0.0), vec3<f32>(1.0));
    let hdv_eff = clamp(sqrt(nv * nv + 0.45 * r * r * (1.0 - nv)), 0.0, 1.0);
    let om = 1.0 - hdv_eff;
    let om2 = om * om;
    let f5 = clamp(om2 * om2 * om + 0.042 * r * r, 0.0, 1.0);
    let f_avg = f0c + (vec3<f32>(1.0) - f0c) * f5;
    let ms = vec3<f32>(1.0) + f0c * (1.0 / ess - 1.0);
    return clamp(f_avg * ess * ms, vec3<f32>(0.0), vec3<f32>(1.0));
}

fn hemispherical_average_specular_reflectance_m48(roughness: f32, f0: vec3<f32>) -> vec3<f32> {
    return 0.5 * (
        directional_specular_reflectance_m48(0.45970084, roughness, f0)
        + directional_specular_reflectance_m48(0.88807383, roughness, f0)
    );
}

fn compensated_ibl(ab: vec2<f32>, f0: vec3<f32>) -> vec3<f32> {
    let energy = (f0 * ab.x + ab.y) * turquin_multiscatter_from_ab(ab, f0);
    return clamp(energy, vec3<f32>(0.0), vec3<f32>(1.0));
}

// Mandato 35 WS08: Height-correlated anisotropic Smith GGX visibility `V = G / (4 * ndv * ndl)`.
fn v_smith_ggx_aniso(
    ndv: f32,
    ndl: f32,
    tdv: f32,
    bdv: f32,
    tdl: f32,
    bdl: f32,
    roughness: f32,
    anisotropy: f32,
) -> f32 {
    let r = clamp(roughness, 0.045, 1.0);
    let a = r * r;
    let aspect = sqrt(1.0 - 0.9 * clamp(anisotropy, -1.0, 1.0));
    let ax = max(a / max(aspect, 0.1), 0.002);
    let ay = max(a * aspect, 0.002);
    let lv = ndl * length(vec3<f32>(ax * tdv, ay * bdv, ndv));
    let ll = ndv * length(vec3<f32>(ax * tdl, ay * bdl, ndl));
    return 0.5 / max(lv + ll, 1e-4);
}

// Mandato 35 WS08/WS17: Exact unpolarized dielectric Fresnel reflectance with Total Internal Reflection (`1.0`).
fn f_dielectric_exact(cos_theta_i: f32, eta_i_over_t: f32) -> f32 {
    let ci = clamp(cos_theta_i, 0.0, 1.0);
    let sin2_t = eta_i_over_t * eta_i_over_t * max(1.0 - ci * ci, 0.0);
    if (sin2_t >= 1.0) {
        return 1.0;
    }
    let ct = sqrt(max(1.0 - sin2_t, 0.0));
    let rs = (eta_i_over_t * ci - ct) / max(eta_i_over_t * ci + ct, 1e-5);
    let rp = (ci - eta_i_over_t * ct) / max(ci + eta_i_over_t * ct, 1e-5);
    return clamp(0.5 * (rs * rs + rp * rp), 0.0, 1.0);
}

// Mandato 39 WS01: Lagarde & de Rousiers specular micro-occlusion (prevents plastic sheen in crevices).
fn specular_occlusion_lagarde(ndv: f32, ao: f32, roughness: f32) -> f32 {
    let nv = clamp(ndv, 0.0, 1.0);
    let occ = clamp(ao, 0.0, 1.0);
    let r = clamp(roughness, 0.045, 1.0);
    return clamp(pow(nv + occ, exp2(-16.0 * r - 1.0)) - 1.0 + occ, 0.0, 1.0);
}

// Mandato 39 WS01/WS06: Energy-conserving dual-lobe clear coat (automotive paint, varnished wood, lacquered ceramic).
// Returns vec4(coat_spec_rgb, base_attenuation) so base layer is strictly attenuated by (1 - coat_weight * F_coat).
fn clear_coat_dual_lobe(
    ndh: f32,
    hdv: f32,
    ndv: f32,
    ndl: f32,
    coat_weight: f32,
    coat_roughness: f32,
) -> vec4<f32> {
    let w = clamp(coat_weight, 0.0, 1.0);
    let r = clamp(coat_roughness, 0.045, 1.0);
    let f_coat = f_schlick(hdv, vec3<f32>(0.04));
    let spec = w * d_ggx(ndh, r) * g_smith(ndv, ndl, r) * f_coat / max(4.0 * ndv * ndl, 0.001);
    let base_atten = clamp(1.0 - w * f_coat.r, 0.0, 1.0);
    return vec4<f32>(spec, base_atten);
}

// Mandato 39 WS01/WS05/WS07: Energy-conserving subsurface scattering & foliage wrap/transmission profile.
fn subsurface_wrap_profile(
    ndl: f32,
    ndv: f32,
    ldv: f32,
    thickness: f32,
    scatter_color: vec3<f32>,
) -> vec3<f32> {
    let wrap = 0.35;
    let wrap_diff = clamp((ndl + wrap) / ((1.0 + wrap) * (1.0 + wrap)), 0.0, 1.0);
    let back_scatter = pow(clamp(-ldv, 0.0, 1.0), 3.0) * clamp(1.0 - ndv * 0.5, 0.2, 1.0);
    let atten = exp(-max(thickness, 0.0) * 2.5);
    return scatter_color * (wrap_diff * 0.45 + back_scatter * atten * 0.85);
}

// Mandato 39 WS02: Parallax Occlusion Mapping micro self-shadowing factor.
fn pom_self_shadow_factor(height_center: f32, height_toward_light: f32, ndl: f32) -> f32 {
    let delta = max(height_toward_light - height_center, 0.0);
    let slope_occ = clamp(delta * 3.5 / max(ndl, 0.15), 0.0, 0.85);
    return clamp(1.0 - slope_occ, 0.15, 1.0);
}

// Mandato 39 WS02: Triplanar blend weights with controllable sharpness (eliminates UV stretching on cliffs/walls).
fn triplanar_blend_weights(world_normal: vec3<f32>, sharpness: f32) -> vec3<f32> {
    let p = pow(abs(world_normal), vec3<f32>(max(sharpness, 1.0)));
    let s = max(p.x + p.y + p.z, 1e-5);
    return p / s;
}

// Mandato 40 WS05: Jimenez et al. (SIGGRAPH 2016) Multi-Bounce GTAO recovering colored crevice bounce.
fn gtao_multi_bounce_jimenez(ao: f32, albedo: vec3<f32>) -> vec3<f32> {
    let x = clamp(ao, 0.0, 1.0);
    let a = 2.0404 * albedo - vec3<f32>(0.3324);
    let b = -4.7951 * albedo + vec3<f32>(0.6417);
    let c = 2.7552 * albedo + vec3<f32>(0.6903);
    return clamp(x * ((x * a + b) * x + c), vec3<f32>(0.0), vec3<f32>(1.0));
}

// Mandato 40 WS02: Lagarde windowed inverse-square attenuation (zero hard cutoff pop).
fn smooth_distance_attenuation(dist_sq: f32, inv_radius_sq: f32) -> f32 {
    let factor = dist_sq * max(inv_radius_sq, 1e-8);
    let smooth_f = clamp(1.0 - factor * factor, 0.0, 1.0);
    return (smooth_f * smooth_f) / max(dist_sq, 0.01);
}

// Mandato 40 WS02: Approximate Planckian blackbody color temperature (1500K..15000K) in linear RGB.
fn kelvin_to_linear_rgb(kelvin: f32) -> vec3<f32> {
    let t = clamp(kelvin, 1500.0, 15000.0) * 0.01;
    var r: f32 = 1.0;
    var g: f32 = 1.0;
    var b: f32 = 1.0;
    if (t > 66.0) {
        r = clamp(1.292936 * pow(t - 60.0, -0.13320476), 0.0, 1.0);
        g = clamp(1.129891 * pow(t - 60.0, -0.07551485), 0.0, 1.0);
    } else {
        g = clamp(0.39008158 * log(max(t, 1.0)) - 0.63184144, 0.0, 1.0);
    }
    if (t < 66.0) {
        if (t <= 19.0) {
            b = 0.0;
        } else {
            b = clamp(0.54320679 * log(t - 10.0) - 1.19625408, 0.0, 1.0);
        }
    }
    return material_srgb_to_linear(vec3<f32>(r, g, b));
}

// Mandato 40 WS04: Fernando PCSS contact-hardening penumbra radius estimator.
fn pcss_penumbra_radius(receiver_depth: f32, avg_blocker_depth: f32, light_radius: f32) -> f32 {
    let d_rec = max(receiver_depth, 1e-4);
    let d_blk = clamp(avg_blocker_depth, 1e-4, d_rec);
    return max(((d_rec - d_blk) / d_blk) * max(light_radius, 0.0), 0.0);
}

// Mandato 48 WS04: Frostbite / Lagarde energy-normalized Disney Burley diffuse BRDF.
// Renormalizes grazing retro-reflection so hemispherical White Furnace reflectance never exceeds 1.0.
fn burley_diffuse_brdf(ndv: f32, ndl: f32, ldh: f32, roughness: f32) -> f32 {
    let r = clamp(roughness, 0.045, 1.0);
    let nv = clamp(ndv, 0.0, 1.0);
    let nl = clamp(ndl, 0.0, 1.0);
    let lh = clamp(ldh, 0.0, 1.0);
    let energy_bias = 0.5 * r;
    let energy_factor = 1.0 + r * (1.0 / 1.51 - 1.0);
    let fd90 = energy_bias + 2.0 * lh * lh * r;
    let light_scatter = 1.0 + (fd90 - 1.0) * pow(1.0 - nl, 5.0);
    let view_scatter = 1.0 + (fd90 - 1.0) * pow(1.0 - nv, 5.0);
    return (light_scatter * view_scatter * energy_factor) / PI;
}

// Mandato 40 WS11: Toksvig normal-variance specular anti-aliasing (suppresses specular shimmering on distant mips).
fn toksvig_roughness_aa(roughness: f32, avg_normal_len: f32) -> f32 {
    let r = clamp(roughness, 0.045, 1.0);
    let nlen = clamp(avg_normal_len, 0.1, 1.0);
    let variance = max((1.0 - nlen) / nlen, 0.0);
    return clamp(sqrt(r * r + variance * 0.5), 0.045, 1.0);
}

// Mandato 40 WS07/WS08: Chromatic dispersion RGB IOR split from base IOR and Abbe number.
fn chromatic_dispersion_ior(base_ior: f32, abbe_number: f32) -> vec3<f32> {
    let n = clamp(base_ior, 1.05, 2.5);
    let v = max(abbe_number, 10.0);
    let delta = (n - 1.0) / (2.0 * v);
    return vec3<f32>(n - delta, n, n + delta);
}

// Reciprocal diffuse coupling shared with light_transport::eval_standard_surface_bsdf.
// Return a BRDF (1/sr), leaving cosine and source units to the caller.
fn coupled_lambert_m48(nv: f32, nl: f32, r: f32, f0: vec3<f32>) -> vec3<f32> {
    let one = vec3<f32>(1.0);
    let ev = directional_specular_reflectance_m48(nv, r, f0);
    let el = directional_specular_reflectance_m48(nl, r, f0);
    let avg = hemispherical_average_specular_reflectance_m48(r, f0);
    return (one - ev) * (one - el) / max(one - avg, vec3<f32>(0.05)) / 3.14159265359;
}
