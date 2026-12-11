// Integral of exp(-falloff * max(y, 0)); end_y is the distance-clipped endpoint.
fn fog_height_optical_length(start_y: f32, end_y: f32, path_length: f32, falloff: f32) -> f32 {
    let low = min(start_y, end_y);
    let high = max(start_y, end_y);
    let k = max(falloff, 0.0);
    if (high <= 0.0 || k == 0.0) {
        return path_length;
    }

    let base = max(low, 0.0);
    let x = k * (high - base);
    var mean: f32;
    if (x < 0.05) {
        // Taylor series for (1 - exp(-x)) / x, including the horizontal limit.
        mean = 1.0 + x * (-0.5 + x * (1.0 / 6.0 - x / 24.0));
    } else {
        mean = (1.0 - exp(-x)) / x;
    }
    mean *= exp(-k * base);
    if (low < 0.0) {
        let span = high - low;
        return path_length * ((-low / span) + (high / span) * mean);
    }
    return path_length * mean;
}

// Mandato 39 WS08: Rayleigh phase function (normalized over 4*PI steradians).
fn rayleigh_phase(cos_theta: f32) -> f32 {
    let c = clamp(cos_theta, -1.0, 1.0);
    return (3.0 / (16.0 * 3.14159265)) * (1.0 + c * c);
}

// Mandato 39 WS08: Henyey-Greenstein Mie forward-scattering phase (sun halo & light shafts).
fn mie_hg_phase(cos_theta: f32, g_in: f32) -> f32 {
    let c = clamp(cos_theta, -1.0, 1.0);
    let g = clamp(g_in, -0.95, 0.95);
    let g2 = g * g;
    let denom = max(1.0 + g2 - 2.0 * g * c, 1e-4);
    return (1.0 - g2) / (4.0 * 3.14159265 * pow(denom, 1.5));
}

// Mandato 39 WS08: Energy-conserving aerial perspective inscatter + transmittance.
// Returns vec4(inscatter_rgb, transmittance).
fn aerial_perspective_inscatter(
    optical_len: f32,
    cos_theta: f32,
    sun_color: vec3<f32>,
    sky_color: vec3<f32>,
    mie_g: f32,
    density: f32,
) -> vec4<f32> {
    let tau = max(optical_len * max(density, 0.0), 0.0);
    let transmittance = exp(-tau);
    let scatter_amount = 1.0 - transmittance;
    let r_phase = rayleigh_phase(cos_theta);
    let m_phase = mie_hg_phase(cos_theta, mie_g);
    let inscatter = (sky_color * (0.75 + r_phase * 2.0) + sun_color * min(m_phase * 1.4, 3.0)) * scatter_amount;
    return vec4<f32>(max(inscatter, vec3<f32>(0.0)), clamp(transmittance, 0.0, 1.0));
}
