// Analytic sky and ground radiance shared by the Raster backdrop and environment reflections.
// The passed sky, sun and ground colors are authored colors in linear space.
fn environment_day_weight(sun_elevation: f32, sun_intensity: f32) -> f32 {
    return smoothstep(-0.25, 0.10, sun_elevation) * smoothstep(0.08, 0.65, sun_intensity);
}

fn environment_gradient(
    elevation: f32,
    sun_elevation: f32,
    sun_intensity: f32,
    sky_color: vec3<f32>,
    sun_color: vec3<f32>,
    ground_color: vec3<f32>,
    horizon_width: f32,
) -> vec3<f32> {
    let day = environment_day_weight(sun_elevation, sun_intensity);
    let sunlight = max(sun_intensity, 0.0);
    let twilight = day * (1.0 - smoothstep(0.04, 0.48, sun_elevation));
    let horizon = sky_color * (1.0 + 0.24 * day)
        + sun_color * (0.18 * twilight * sunlight / (1.0 + sunlight));
    let zenith = sky_color * 0.68;
    let sky_band = mix(horizon, zenith, sqrt(clamp(elevation, 0.0, 1.0)));
    let ground_band = mix(horizon, ground_color, clamp(-elevation * 2.0, 0.0, 1.0));
    return mix(ground_band, sky_band, smoothstep(-horizon_width, horizon_width, elevation))
        * mix(0.12, 1.0, day);
}

// ============================================================================
// MANDATO 58: DRAGONSKY PHYSICAL + ANIME ATMOSPHERE, 3D VOLUMETRIC CLOUDS
// & COHERENT WORLD-SPACE CLOUD SHADOWS
// ============================================================================

fn ds_hash31(p: vec3<f32>) -> f32 {
    var q = fract(p * 0.1031);
    q = q + dot(q, q.yzx + vec3<f32>(33.33));
    return fract((q.x + q.y) * q.z);
}

fn ds_value_noise3(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (vec3<f32>(3.0) - 2.0 * f);
    let n000 = ds_hash31(i + vec3<f32>(0.0, 0.0, 0.0));
    let n100 = ds_hash31(i + vec3<f32>(1.0, 0.0, 0.0));
    let n010 = ds_hash31(i + vec3<f32>(0.0, 1.0, 0.0));
    let n110 = ds_hash31(i + vec3<f32>(1.0, 1.0, 0.0));
    let n001 = ds_hash31(i + vec3<f32>(0.0, 0.0, 1.0));
    let n101 = ds_hash31(i + vec3<f32>(1.0, 0.0, 1.0));
    let n011 = ds_hash31(i + vec3<f32>(0.0, 1.0, 1.0));
    let n111 = ds_hash31(i + vec3<f32>(1.0, 1.0, 1.0));
    let nx00 = mix(n000, n100, u.x);
    let nx10 = mix(n010, n110, u.x);
    let nx01 = mix(n001, n101, u.x);
    let nx11 = mix(n011, n111, u.x);
    let nxy0 = mix(nx00, nx10, u.y);
    let nxy1 = mix(nx01, nx11, u.y);
    return mix(nxy0, nxy1, u.z);
}

fn ds_cloud_fbm3(p: vec3<f32>) -> f32 {
    var acc = 0.0;
    var amp = 0.54;
    var q = p;
    for (var i = 0; i < 4; i = i + 1) {
        acc = acc + amp * ds_value_noise3(q);
        q = q * 2.07 + vec3<f32>(13.7, 7.3, 19.1);
        amp = amp * 0.48;
    }
    return acc;
}

fn ds_hg_phase(cos_t: f32, g: f32) -> f32 {
    let g2 = g * g;
    let d = max(1.0 + g2 - 2.0 * g * clamp(cos_t, -1.0, 1.0), 1e-4);
    return (1.0 - g2) / (12.56637 * d * sqrt(d));
}

/// Shared deterministic 3D volumetric cloud density field used by both sky raymarching and world cloud shadows.
fn dragon_cloud_density(
    world_pos: vec3<f32>,
    wind_xz: vec2<f32>,
    time_s: f32,
    coverage: f32,
) -> f32 {
    let h_frac = clamp((world_pos.y - 1200.0) / 2200.0, 0.0, 1.0);
    let alt_profile = smoothstep(0.0, 0.16, h_frac) * smoothstep(1.0, 0.58, h_frac);
    if (alt_profile <= 0.001 || coverage <= 0.005) {
        return 0.0;
    }
    let advect = vec3<f32>(wind_xz.x * time_s * 0.85, time_s * 2.4, wind_xz.y * time_s * 0.85);
    let base_p = (world_pos + advect) * 0.00042;
    let base_shape = ds_cloud_fbm3(base_p);
    // Detail erosion (billowy Worley-like ridges) evolving over time
    let detail_p = (world_pos + advect * 1.35) * 0.00165 + vec3<f32>(0.0, time_s * 0.015, 0.0);
    let erode = 1.0 - abs(ds_value_noise3(detail_p) * 2.0 - 1.0);
    let shaped = base_shape - erode * 0.24 * (1.0 - coverage * 0.45);
    let thresh = mix(0.76, 0.22, clamp(coverage, 0.0, 1.0));
    return max((shaped - thresh) / max(1.0 - thresh, 0.12), 0.0) * alt_profile;
}

/// Coherent world-space cloud shadow factor in `[0.32 .. 1.0]` projected along `sun_dir` onto the 1800m cloud deck.
fn dragon_cloud_shadow(
    world_pos: vec3<f32>,
    sun_dir: vec3<f32>,
    cloud_params: vec4<f32>,
    wind_xz: vec2<f32>,
    time_s: f32,
) -> f32 {
    // Negative y signals cloud shadows disabled; low coverage or sun below horizon skips work
    if (cloud_params.y <= 0.0 || cloud_params.x <= 0.05 || sun_dir.y <= 0.04) {
        return 1.0;
    }
    let t_cloud = max((1850.0 - world_pos.y) / max(sun_dir.y, 0.08), 0.0);
    let hit_p = world_pos + sun_dir * min(t_cloud, 18000.0);
    let d0 = dragon_cloud_density(hit_p, wind_xz, time_s, cloud_params.x);
    let d1 = dragon_cloud_density(hit_p + vec3<f32>(0.0, 420.0, 0.0), wind_xz, time_s, cloud_params.x);
    let optical = (d0 + d1) * abs(cloud_params.y) * 28.0;
    let trans = exp(-optical);
    return clamp(mix(0.34, 1.0, trans), 0.34, 1.0);
}

/// Physical Rayleigh + Mie + Ozone sky radiance blended with Anime Cinematic expressive color controls.
fn dragon_physical_sky(
    dir: vec3<f32>,
    sun_dir: vec3<f32>,
    sun_intensity: f32,
    sky_color_lin: vec3<f32>,
    sun_color_lin: vec3<f32>,
    ground_color_lin: vec3<f32>,
    style_params: vec4<f32>,
) -> vec3<f32> {
    let sun_elev = clamp(sun_dir.y, -0.35, 1.0);
    let base_grad = environment_gradient(
        dir.y,
        sun_elev,
        sun_intensity,
        sky_color_lin,
        sun_color_lin,
        ground_color_lin,
        0.032,
    );
    let day = environment_day_weight(sun_elev, sun_intensity);
    let sunset = day * (1.0 - smoothstep(-0.02, 0.34, sun_elev));
    let blue_hour = (1.0 - smoothstep(-0.06, 0.14, sun_elev)) * smoothstep(-0.26, -0.02, sun_elev);
    let cos_theta = dot(dir, sun_dir);
    let mu = max(dir.y, 0.015);
    let optical_depth = min(1.0 / (mu + 0.14 * pow(max(dir.y * 90.0 + 3.885, 0.5), -1.253)), 18.0);
    // Rayleigh + Chappuis Ozone absorption band tint
    let beta_r = vec3<f32>(0.058, 0.135, 0.331);
    let beta_o3 = vec3<f32>(0.022, 0.052, 0.004);
    let trans_r = exp(-(beta_r + beta_o3) * optical_depth * 0.42);
    let rayleigh_lobe = (3.0 / 16.0) * (1.0 + cos_theta * cos_theta);
    let mie_lobe = ds_hg_phase(cos_theta, 0.76);
    let phys_scatter = (beta_r * rayleigh_lobe * 2.2 * (vec3<f32>(1.0) - trans_r)
        + sun_color_lin * min(mie_lobe * 0.45, 1.8) * (0.35 + sunset * 1.1))
        * clamp(sun_intensity, 0.0, 3.0) * 0.32 * day;
    // Anime Cinematic expressive twilight pink/violet + vivid azure zenith boost
    let anime_pink = style_params.z;
    let horizon_band = exp(-abs(dir.y) * 6.5);
    let anime_twilight = vec3<f32>(1.0, 0.42, 0.58) * sunset * anime_pink * horizon_band * 0.48
        + vec3<f32>(0.24, 0.34, 0.78) * blue_hour * (0.4 + anime_pink * 0.6) * (1.0 - horizon_band * 0.3) * 0.32;
    let combined = max(base_grad + phys_scatter + anime_twilight, vec3<f32>(0.0));
    let luma = dot(combined, vec3<f32>(0.2126, 0.7152, 0.0722));
    let sat = max(style_params.x, 0.2);
    return max(mix(vec3<f32>(luma), combined, sat), vec3<f32>(0.0));
}

/// 3D Volumetric Cloud Raymarcher with Beer-Powder multiple scattering, dual-lobe HG silver lining,
/// internal sun self-shadowing, high-altitude cirrus deck, and Anime Cinematic stylized shading.
/// Returns `vec4(cloud_inscatter_linear_rgb, transmittance)`.
fn dragon_raymarch_clouds(
    dir: vec3<f32>,
    sun_dir: vec3<f32>,
    sun_col_lin: vec3<f32>,
    sky_col_lin: vec3<f32>,
    cloud_params: vec4<f32>,
    style_params: vec4<f32>,
    wind_xz: vec2<f32>,
    time_s: f32,
) -> vec4<f32> {
    let coverage = cloud_params.x;
    let density_ext = abs(cloud_params.y);
    let g_silver = cloud_params.z;
    let steps_f = cloud_params.w;
    if (dir.y <= 0.015 || coverage <= 0.01 || steps_f < 1.0) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }

    let steps = u32(clamp(steps_f, 4.0, 48.0));
    let t0 = 1200.0 / max(dir.y, 0.045);
    let t1 = min(3400.0 / max(dir.y, 0.045), 24000.0);
    let dt = max((t1 - t0) / f32(steps), 10.0);
    let cos_theta = dot(dir, sun_dir);
    let phase = 0.72 * ds_hg_phase(cos_theta, g_silver) + 0.28 * ds_hg_phase(cos_theta, -0.22);
    let day = environment_day_weight(sun_dir.y, max(sun_col_lin.r + sun_col_lin.g + sun_col_lin.b, 0.01));
    let sunset = day * (1.0 - smoothstep(-0.02, 0.34, sun_dir.y));

    var trans = 1.0;
    var acc = vec3<f32>(0.0);
    let rim_boost = style_params.y;
    let stylize = style_params.w;

    for (var s = 0u; s < steps; s = s + 1u) {
        let t = t0 + (f32(s) + 0.5) * dt;
        let wp = dir * t;
        let dens = dragon_cloud_density(wp, wind_xz, time_s, coverage);
        if (dens > 0.002) {
            // 2-tap internal self-shadowing toward sun (WS060)
            let d_sun1 = dragon_cloud_density(wp + sun_dir * 240.0, wind_xz, time_s, coverage);
            let d_sun2 = dragon_cloud_density(wp + sun_dir * 620.0, wind_xz, time_s, coverage);
            let sun_opt = (d_sun1 + d_sun2) * density_ext * 260.0;
            // Dual-octave Beer-Powder multiple scattering (WS061)
            let beer = max(exp(-sun_opt), 0.24 * exp(-sun_opt * 0.28));
            let powder = 1.0 - exp(-sun_opt * 1.9);
            var direct_term = beer * (0.48 + 0.52 * powder) * (0.85 + phase * 2.2 * rim_boost);
            // Stylized Anime Cinematic crisp illumination bands (WS072)
            if (stylize > 0.05) {
                let banded = smoothstep(0.18, 0.42, direct_term) * 0.55 + smoothstep(0.55, 0.85, direct_term) * 0.65;
                direct_term = mix(direct_term, max(banded, 0.14), stylize * 0.45);
            }
            let h_frac = clamp((wp.y - 1200.0) / 2200.0, 0.0, 1.0);
            let ambient_col = mix(sky_col_lin * 0.24, sky_col_lin * 0.72 + vec3<f32>(0.08), h_frac) * mix(0.10, 1.0, day);
            let sun_tint = mix(sun_col_lin, sun_col_lin * vec3<f32>(1.15, 0.78, 0.72), sunset * 0.6);
            let step_col = ambient_col + sun_tint * direct_term * mix(0.06, 1.35, day);

            let tau = dens * density_ext * dt * 0.032;
            let step_t = exp(-tau);
            acc = acc + trans * (1.0 - step_t) * step_col;
            trans = trans * step_t;
            if (trans < 0.03) {
                break;
            }
        }
    }

    // Secondary high-altitude wispy Cirrus layer (WS046)
    if (dir.y > 0.05 && trans > 0.08) {
        let tc = 7200.0 / max(dir.y, 0.08);
        let cp = dir * tc + vec3<f32>(wind_xz.x * time_s * 1.6, 0.0, wind_xz.y * time_s * 1.6);
        let cirrus_n = ds_value_noise3(cp * 0.00028) * 0.65 + ds_value_noise3(cp * 0.00075) * 0.35;
        let cirrus_d = smoothstep(0.58, 0.86, cirrus_n) * clamp(coverage * 0.75 + 0.15, 0.0, 0.85) * 0.24;
        let cirrus_col = mix(sky_col_lin * 0.55, sun_col_lin * 1.1, 0.45 + sunset * 0.4) * mix(0.12, 1.0, day);
        acc = acc + trans * cirrus_d * cirrus_col;
        trans = trans * (1.0 - cirrus_d * 0.65);
    }

    // Horizon aerial perspective fade so clouds blend seamlessly into the horizon (WS017 / WS071)
    let horiz_fade = smoothstep(0.015, 0.14, dir.y);
    return vec4<f32>(acc * horiz_fade, mix(1.0, clamp(trans, 0.0, 1.0), horiz_fade));
}
