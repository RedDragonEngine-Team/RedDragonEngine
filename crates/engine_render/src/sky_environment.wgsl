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
