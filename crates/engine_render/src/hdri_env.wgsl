// Mandato 34 WS21: raster HDRI image-based lighting helpers (shared by the scene pass and the sky backdrop).
// Requires `scene.env_sh`, `scene.env_params`, `scene.env_params2`, `env_tex` (binding 12) and
// `env_sampler` (binding 13). Equirect convention identical to the RTX miss shader and the path tracer:
// rd = (x cos a - z sin a, y, x sin a + z cos a), u = atan2(rd.z, rd.x) / 2pi + 0.5, v = acos(rd.y) / pi.

const ENV_PI: f32 = 3.14159265;

fn env_enabled() -> bool {
    return scene.env_params.x > 0.5;
}

fn env_rotate(d: vec3<f32>) -> vec3<f32> {
    let a = scene.env_params.z;
    let ca = cos(a);
    let sa = sin(a);
    return vec3<f32>(d.x * ca - d.z * sa, d.y, d.x * sa + d.z * ca);
}

fn env_uv(d: vec3<f32>) -> vec2<f32> {
    let r = env_rotate(normalize(d));
    return vec2<f32>(fract(atan2(r.z, r.x) * (0.5 / ENV_PI) + 0.5), acos(clamp(r.y, -1.0, 1.0)) / ENV_PI);
}

// Cosine-convolved irradiance E(n) from L2 SH (Ramamoorthi & Hanrahan 2001), basis ordering identical to
// `ibl::Sh9Irradiance::from_hdri` (y, z, x, xy, yz, 3z^2-1, xz, x^2-y^2).
fn env_sh_irradiance(n_world: vec3<f32>) -> vec3<f32> {
    let d = env_rotate(normalize(n_world));
    let k1 = 0.488603 * (2.0 * ENV_PI / 3.0);
    let k2 = ENV_PI / 4.0;
    var e = scene.env_sh[0].xyz * (0.282095 * ENV_PI);
    e = e + scene.env_sh[1].xyz * (k1 * d.y);
    e = e + scene.env_sh[2].xyz * (k1 * d.z);
    e = e + scene.env_sh[3].xyz * (k1 * d.x);
    e = e + scene.env_sh[4].xyz * (1.092548 * k2 * d.x * d.y);
    e = e + scene.env_sh[5].xyz * (1.092548 * k2 * d.y * d.z);
    e = e + scene.env_sh[6].xyz * (0.315392 * k2 * (3.0 * d.z * d.z - 1.0));
    e = e + scene.env_sh[7].xyz * (1.092548 * k2 * d.x * d.z);
    e = e + scene.env_sh[8].xyz * (0.546274 * k2 * (d.x * d.x - d.y * d.y));
    return max(e, vec3<f32>(0.0));
}

// GGX-prefiltered radiance: mip k holds perceptual roughness k / max_mip.
fn env_specular(dir: vec3<f32>, roughness: f32) -> vec3<f32> {
    let lod = clamp(roughness, 0.0, 1.0) * scene.env_params.w;
    return textureSampleLevel(env_tex, env_sampler, env_uv(dir), lod).rgb;
}

fn env_background(dir: vec3<f32>) -> vec3<f32> {
    return textureSampleLevel(env_tex, env_sampler, env_uv(dir), 0.0).rgb;
}
