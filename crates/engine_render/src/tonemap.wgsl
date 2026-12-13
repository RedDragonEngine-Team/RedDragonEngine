// Shared display transforms (tonemappers + sRGB-ish gamma) used by the raster scene pass and the
// HDRI sky backdrop so both are graded identically (Mandato 34 WS17 / WS21).
fn aces_tonemap(x: vec3<f32>) -> vec3<f32> {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn agx_tonemap(x: vec3<f32>) -> vec3<f32> {
    // Complete Troy Sobotka AgX transform: Inset -> Log2 -> 6th-order Sigmoid -> Outset -> Linearize!
    // Matches Blender 4.0 / IOLite reference so primaries keep rich saturation and never wash out to gray.
    let c = max(x, vec3<f32>(0.0));
    let inset = vec3<f32>(
        0.84247906 * c.r + 0.07843360 * c.g + 0.07922375 * c.b,
        0.04232824 * c.r + 0.87846864 * c.g + 0.07916613 * c.b,
        0.04237565 * c.r + 0.07843360 * c.g + 0.87914297 * c.b,
    );
    let log_v = clamp((log2(max(inset, vec3<f32>(1e-6))) + 12.47393) / 16.5, vec3<f32>(0.0), vec3<f32>(1.0));
    let x2 = log_v * log_v;
    let x4 = x2 * x2;
    let s = clamp(
        15.5 * x4 * x2 - 40.14 * x4 * log_v + 31.96 * x4 - 6.868 * x2 * log_v + 0.4298 * x2 + 0.1191 * log_v - 0.00232,
        vec3<f32>(0.0),
        vec3<f32>(1.0),
    );
    let outset = vec3<f32>(
        1.19687900 * s.r - 0.09802088 * s.g - 0.09902974 * s.b,
        -0.05289685 * s.r + 1.15190313 * s.g - 0.09896118 * s.b,
        -0.05297164 * s.r - 0.09804345 * s.g + 1.15107367 * s.b,
    );
    return pow(clamp(outset, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(2.2));
}

fn filmic_tonemap(x: vec3<f32>) -> vec3<f32> {
    let c = max(x - vec3<f32>(0.004), vec3<f32>(0.0));
    let mapped = (c * (6.2 * c + 0.5)) / (c * (6.2 * c + 1.7) + 0.06);
    return clamp(pow(mapped, vec3<f32>(2.2)), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn reinhard_tonemap(x: vec3<f32>) -> vec3<f32> {
    let c = max(x, vec3<f32>(0.0));
    return clamp(c / (vec3<f32>(1.0) + c), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn neutral_tonemap(c_in: vec3<f32>) -> vec3<f32> {
    let start_comp = 0.76;
    let c = max(c_in, vec3<f32>(0.0));
    let mn = min(c.r, min(c.g, c.b));
    let off = select(0.04, mn - 6.25 * mn * mn, mn < 0.08);
    var col = c - vec3<f32>(off);
    let peak = max(col.r, max(col.g, col.b));
    if (peak < start_comp) {
        return clamp(col, vec3<f32>(0.0), vec3<f32>(1.0));
    }
    let d = 1.0 - start_comp;
    let new_peak = 1.0 - (d * d) / (peak + d - start_comp);
    col = col * (new_peak / max(peak, 0.0001));
    return clamp(col, vec3<f32>(0.0), vec3<f32>(1.0));
}

fn apply_tonemap(x: vec3<f32>, tm_id: u32) -> vec3<f32> {
    if (tm_id == 1u) {
        return agx_tonemap(x);
    }
    if (tm_id == 2u) {
        return filmic_tonemap(x);
    }
    if (tm_id == 3u) {
        return reinhard_tonemap(x);
    }
    if (tm_id == 4u) {
        return neutral_tonemap(x);
    }
    if (tm_id == 5u) {
        // Mandato 59 WS017–WS024: DarkAnimeCinematic (mature high-contrast cinematic anime transform)
        // AgX hue-preserving base + controlled Obsidian toe (no black crush) + cool Midnight shadow tint + selective chroma.
        let rolled = filmic_highlight_rolloff(x * 1.10, 0.85, 6.5);
        let base = agx_tonemap(rolled);
        let luma = dot(base, vec3<f32>(0.2126, 0.7152, 0.0722));
        // Selective saturation: boost expressive hues (crimson/violet/sky) while keeping urban neutrals restrained
        let max_c = max(base.r, max(base.g, base.b));
        let min_c = min(base.r, min(base.g, base.b));
        let chroma = (max_c - min_c) / max(max_c, 0.001);
        let sel_sat = mix(1.04, 1.24, smoothstep(0.14, 0.52, chroma));
        var graded = mix(vec3<f32>(luma), base, sel_sat);
        // Deep readable Obsidian blacks + subtle Midnight Blue shadow tint (#18283F) + Warm Amber highlights (#E8A45D)
        let shadow_w = 1.0 - smoothstep(0.02, 0.28, luma);
        let hi_w = smoothstep(0.62, 0.96, luma);
        graded = graded * mix(vec3<f32>(1.0), vec3<f32>(0.88, 0.93, 1.06), shadow_w * 0.42);
        graded = graded * mix(vec3<f32>(1.0), vec3<f32>(1.03, 0.99, 0.94), hi_w * 0.28);
        // Gentle S-curve cinematic contrast preserving shadow detail
        let s_curve = graded * graded * (vec3<f32>(3.0) - 2.0 * graded);
        return clamp(mix(graded, s_curve, 0.18), vec3<f32>(0.0), vec3<f32>(1.0));
    }
    return aces_tonemap(x);
}

fn srgb_to_linear_ch(c: f32) -> f32 {
    let x = max(c, 0.0);
    return select(pow((x + 0.055) / 1.055, 2.4), x / 12.92, x <= 0.04045);
}

fn linear_to_srgb_ch(c: f32) -> f32 {
    let x = clamp(c, 0.0, 1.0);
    return select(1.055 * pow(x, 1.0 / 2.4) - 0.055, x * 12.92, x <= 0.0031308);
}

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(srgb_to_linear_ch(c.r), srgb_to_linear_ch(c.g), srgb_to_linear_ch(c.b));
}

fn linear_to_srgb(c: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(linear_to_srgb_ch(c.r), linear_to_srgb_ch(c.g), linear_to_srgb_ch(c.b));
}

// Mandato 39 WS09: Smooth highlight roll-off + local contrast preservation before display transform.
fn filmic_highlight_rolloff(hdr: vec3<f32>, knee: f32, max_white: f32) -> vec3<f32> {
    let c = max(hdr, vec3<f32>(0.0));
    let k = max(knee, 0.25);
    let m = max(max_white, k + 0.5);
    let excess = max(c - vec3<f32>(k), vec3<f32>(0.0));
    let rolled = vec3<f32>(k) + (excess * (m - k)) / (excess + vec3<f32>(m - k));
    return min(c, rolled);
}

// Mandato 39 WS10: Stylized anime multi-band cel ramp with smooth artist-controlled terminator softness.
fn eval_anime_cel_ramp(ndl: f32, shadow_threshold: f32, mid_threshold: f32, softness: f32) -> f32 {
    let s = max(softness, 0.005);
    let band1 = smoothstep(shadow_threshold - s, shadow_threshold + s, ndl);
    let band2 = smoothstep(mid_threshold - s, mid_threshold + s, ndl);
    return clamp(0.18 + 0.44 * band1 + 0.38 * band2, 0.0, 1.0);
}
