struct Resolve {
    clip_to_previous: mat4x4<f32>,
    viewport: vec4<f32>,
    // History valid, sharpening, mode (1 FXAA, 2 temporal, 3 velocity, 4 rejection, 5 SSR diagnostic), SSR available.
    options: vec4<f32>,
    output_viewport: vec4<f32>,
    // internal.xy = internal size, internal.z = hybrid_blend_weight, internal.w = vfx_upsample_blend_weight
    internal: vec4<f32>,
}
var<immediate> params: Resolve;
@group(0) @binding(0) var scene: texture_2d<f32>;
@group(0) @binding(1) var depth: texture_depth_2d;
@group(0) @binding(2) var history: texture_2d<f32>;
@group(0) @binding(3) var object_motion: texture_2d<f32>;
@group(0) @binding(8) var normal_rough: texture_2d<f32>;
@group(0) @binding(9) var environment: texture_2d<f32>;
@group(0) @binding(10) var specular: texture_2d<f32>;
@group(0) @binding(11) var diffuse: texture_2d<f32>;
@group(0) @binding(4) var ssr_tex: texture_2d<f32>;
@group(0) @binding(5) var hybrid_tex: texture_2d<f32>;
@group(0) @binding(6) var vfx_upsampled_tex: texture_2d<f32>;

@vertex
fn vs_resolve(@builtin(vertex_index) id: u32) -> @builtin(position) vec4<f32> {
    let v = vec2<f32>(f32(id & 1u), f32(id >> 1u));
    return vec4<f32>(v * 4.0 - 1.0, 0.0, 1.0);
}
struct Resolved {
    @location(0) display: vec4<f32>,
    @location(1) next_history: vec4<f32>,
}
fn luma(rgb: vec3<f32>) -> f32 { return dot(rgb, vec3<f32>(0.299, 0.587, 0.114)); }

fn rgb_to_ycocg(c: vec3<f32>) -> vec3<f32> {
    let y  = 0.25 * c.r + 0.5 * c.g + 0.25 * c.b;
    let co = 0.5  * c.r - 0.5 * c.b;
    let cg = -0.25 * c.r + 0.5 * c.g - 0.25 * c.b;
    return vec3<f32>(y, co, cg);
}

fn ycocg_to_rgb(ycc: vec3<f32>) -> vec3<f32> {
    let tmp = ycc.x - ycc.z;
    return max(vec3<f32>(tmp + ycc.y, ycc.x + ycc.z, tmp - ycc.y), vec3<f32>(0.0));
}

fn karis_weight(c: vec3<f32>) -> f32 {
    return 1.0 / (1.0 + luma(c));
}

fn fxaa_sample(pixel: vec2<f32>, lo: vec2<i32>, hi: vec2<i32>) -> vec3<f32> {
    let base = vec2<i32>(floor(pixel));
    let f = fract(pixel);
    return mix(mix(textureLoad(scene, clamp(base, lo, hi), 0).rgb,
                   textureLoad(scene, clamp(base + vec2<i32>(1,0), lo, hi), 0).rgb, f.x),
               mix(textureLoad(scene, clamp(base + vec2<i32>(0,1), lo, hi), 0).rgb,
                   textureLoad(scene, clamp(base + vec2<i32>(1,1), lo, hi), 0).rgb, f.x), f.y);
}

fn world_at(p: vec2<i32>, z: f32) -> vec3<f32> {
    let uv = (vec2<f32>(p) + 0.5 - params.viewport.xy) / params.viewport.zw;
    let h = settings.inverse_vp * vec4<f32>(uv * 2.0 - 1.0, z, 1.0);
    return h.xyz / max(h.w, 1e-6);
}

fn surface_normal(p: vec2<i32>) -> vec3<f32> {
    let xy = textureLoad(normal_rough, p, 0).rg * 2.0 - 1.0;
    let z = 1.0 - abs(xy.x) - abs(xy.y);
    let s = select(vec2<f32>(-1.0), vec2<f32>(1.0), xy >= vec2<f32>(0.0));
    return normalize(vec3<f32>(select(xy, (1.0 - abs(xy.yx)) * s, z < 0.0), z));
}

// Local diffuse transfer from visible surfaces. Fixed quadrature avoids frame-varying noise.
// Reject foreground silhouettes at the segment midpoint and fall back to probe light off screen.
fn local_bounce(p: vec2<i32>) -> vec3<f32> {
    let rho = textureLoad(diffuse,p,0).rgb;
    if max(rho.r,max(rho.g,rho.b)) < 0.001 { return vec3<f32>(0.0); }
    let origin = world_at(p,textureLoad(depth,p,0));
    let n = surface_normal(p);
    var sum = vec3<f32>(0.0);
    let taps = select(select(6, 10, settings.gi_px.w > 2.5), 6, params.viewport.w > 1500.0);
    for (var i = 0; i < taps; i++) {
        let angle = f32(i) * 2.399963;
        let radius = (0.008 + 0.078 * f32(i) / f32(taps)) * params.viewport.w;
        let q = p + vec2<i32>(round(vec2<f32>(cos(angle),sin(angle)) * radius));
        if any(q < vec2<i32>(params.viewport.xy)) || any(q >= vec2<i32>(params.viewport.xy + params.viewport.zw)) { continue; }
        let z = textureLoad(depth,q,0);
        if z >= 1.0 { continue; }
        let delta = world_at(q,z) - origin;
        let d2 = dot(delta,delta);
        if d2 < 0.0001 || d2 > 2.56 { continue; }
        let wi = delta * inverseSqrt(d2);
        let form = max(dot(n,wi)-0.035,0.0) * max(dot(surface_normal(q),-wi),0.0);
        if form <= 0.0 { continue; }
        let mid = (p+q)/2;
        let blocker = world_at(mid,textureLoad(depth,mid,0));
        let eye = settings.cam_pos_exp.xyz;
        if distance(eye,blocker)+0.04 < min(distance(eye,origin),distance(eye,origin+delta)) { continue; }
        // Mandato 43 WS02: Distance-complementary near-field weight prevents double-counting with 3D World-Space GI Probes
        let near_w = 1.0 - smoothstep(0.45, 1.60, sqrt(d2));
        let incoming = max(textureLoad(scene,q,0).rgb - textureLoad(environment,q,0).rgb,vec3<f32>(0.0));
        sum += incoming * (form * near_w / (1.0 + d2));
    }
    return rho * sum * (clamp(settings.gi_pz.w,0.0,1.0) / f32(taps));
}

fn gtao_multi_bounce_resolve(ao: f32, albedo: vec3<f32>) -> vec3<f32> {
    let a =  2.0404 * albedo - vec3<f32>(0.3324);
    let b = -4.7951 * albedo + vec3<f32>(0.6417);
    let c =  2.7552 * albedo + vec3<f32>(0.6903);
    return max(vec3<f32>(ao), ((ao * a + b) * ao + c) * ao);
}

// Dual-scale (14 cm contact crevice + 68 cm architectural furniture/corner) Horizon-Based Screen-Space GTAO:
// Temporally super-sampled inside `compose_pre_temporal` so sofas, table bases, curtains, wall corners,
// boots, and spheres have deep, natural, multi-bounce color-tinted spatial grounding!
fn eval_screen_gtao(p: vec2<i32>) -> f32 {
    let z0 = textureLoad(depth, p, 0);
    if (z0 >= 0.9998 || z0 <= 0.0001) { return 1.0; }
    let origin = world_at(p, z0);
    let eye = settings.cam_pos_exp.xyz;
    let cam_dist = distance(eye, origin);
    if (cam_dist > 36.0) { return 1.0; }
    let n = surface_normal(p);
    let v_dir = normalize(eye - origin);

    let ign = fract(52.9829189 * fract(0.06711056 * f32(p.x) + 0.00583715 * f32(p.y)));
    let base_ang = ign * 3.14159265;
    // Mandato 44 WS06: Scene-scale & distance-adaptive dual-scale GTAO (4 interleaved directions, 8 taps, TAA-supersampled!)
    let dist_scale = clamp(0.65 + cam_dist * 0.085, 0.72, 2.25);
    let r_near_m = 0.14 * dist_scale;
    let r_far_m = 0.68 * dist_scale;
    let px_per_meter = params.viewport.w / max(cam_dist * 1.15, 0.35);
    let r_near_px = clamp(r_near_m * px_per_meter, 2.0, 22.0);
    let r_far_px = clamp(r_far_m * px_per_meter, 6.0, 60.0);
    let vp_lo = vec2<i32>(params.viewport.xy);
    let vp_hi = vec2<i32>(params.viewport.xy + params.viewport.zw) - vec2<i32>(1);

    var occ = 0.0;
    for (var d = 0; d < 4; d++) {
        let ang = base_ang + f32(d) * 1.57079633;
        let dir2 = vec2<f32>(cos(ang), sin(ang));
        let rad_px = select(r_near_px, r_far_px, (d & 1) == 1);
        let max_world_r = select(r_near_m * 1.70, r_far_m * 1.40, (d & 1) == 1);
        var best_h = 0.0;
        for (var s = 1; s <= 2; s++) {
            let step_px = rad_px * (f32(s) * 0.5);
            let sp = p + vec2<i32>(round(dir2 * step_px));
            if (any(sp < vp_lo) || any(sp > vp_hi) || all(sp == p)) { continue; }
            let sz = textureLoad(depth, sp, 0);
            if (sz >= 0.9998) { continue; }
            let delta = world_at(sp, sz) - origin;
            let dist2 = dot(delta, delta);
            if (dist2 < 0.0002 || dist2 > max_world_r * max_world_r) { continue; }
            let inv_d = inverseSqrt(dist2);
            let dist = dist2 * inv_d;
            let h_dir = delta * inv_d;
            // Ignore planar neighbors; measure true horizon elevation above the receiver tangent plane!
            let sin_h = dot(n, h_dir) - 0.055;
            if (sin_h > 0.0) {
                let falloff = 1.0 - smoothstep(max_world_r * 0.45, max_world_r, dist);
                // Thickness check against background halos behind foreground silhouettes
                let view_bias = clamp(1.0 - max(dot(v_dir, -h_dir), 0.0) * 0.65, 0.25, 1.0);
                best_h = max(best_h, sin_h * falloff * view_bias);
            }
        }
        occ += clamp(best_h * 1.35, 0.0, 0.92);
    }
    let ao_strength = clamp(settings.gi_nz.w, 0.0, 1.0);
    return clamp(1.0 - (occ * 0.25) * ao_strength * 0.92, 0.18, 1.0);
}
// Resolves fine contact shadows under furniture legs, rug borders, window frames, boots, and collar crevices
// below shadow-map texel resolution, temporally stabilized inside `compose_pre_temporal`!
fn screen_contact_shadow(p: vec2<i32>) -> f32 {
    let z0 = textureLoad(depth, p, 0);
    if (z0 >= 0.9998 || z0 <= 0.0001) { return 1.0; }
    let origin = world_at(p, z0);
    let eye = settings.cam_pos_exp.xyz;
    let cam_dist = distance(eye, origin);
    if (cam_dist > 28.0) { return 1.0; }
    let n = surface_normal(p);

    var l_dir = normalize(settings.sun_dir_int.xyz);
    var has_light = settings.sun_dir_int.w > 0.15;
    if (!has_light && settings.mode_snap.w > 0.5) {
        let to_key = settings.point_pos_rad[0].xyz - origin;
        let d_key = length(to_key);
        if (d_key > 0.05 && d_key < settings.point_pos_rad[0].w) {
            l_dir = to_key / d_key;
            has_light = true;
        }
    }
    if (!has_light) { return 1.0; }
    let ndl = dot(n, l_dir);
    if (ndl <= 0.03) { return 1.0; }

    let ray_len = clamp(0.08 + cam_dist * 0.018, 0.09, 0.34);
    let thick = ray_len * 0.22;
    let ign = fract(52.9829189 * fract(0.06711056 * f32(p.x) + 0.00583715 * f32(p.y)));
    let vp_lo = vec2<i32>(params.viewport.xy);
    let vp_hi = vec2<i32>(params.viewport.xy + params.viewport.zw) - vec2<i32>(1);

    for (var s = 1; s <= 6; s++) {
        let t = ((f32(s) - 0.5 + ign) / 6.0) * ray_len;
        let wp = origin + n * 0.006 + l_dir * t;
        let clip = settings.view_proj * vec4<f32>(wp, 1.0);
        if (clip.w <= 0.001) { break; }
        let ndc = clip.xyz / clip.w;
        let sp = vec2<i32>(params.viewport.xy + (ndc.xy * 0.5 + vec2<f32>(0.5)) * params.viewport.zw);
        if (any(sp < vp_lo) || any(sp > vp_hi)) { break; }
        if (all(sp == p)) { continue; }
        let sz = textureLoad(depth, sp, 0);
        if (sz >= 0.9998) { continue; }
        let sp_world = world_at(sp, sz);
        // True caster must protrude out of the receiver's tangent plane (`> 1.8 cm`), preventing flat-plane self-shadowing!
        let plane_height = dot(sp_world - origin, n);
        if (plane_height < 0.018) { continue; }
        let d_ray = distance(eye, wp);
        let d_surf = distance(eye, sp_world);
        let pen = d_ray - d_surf;
        if (pen > 0.008 && pen < thick) {
            let fade = 1.0 - smoothstep(0.50 * ray_len, ray_len, t);
            return mix(1.0, 0.48, fade * clamp(ndl * 2.0, 0.25, 1.0));
        }
    }
    return 1.0;
}

fn compose_pre_temporal(base: vec3<f32>, pixel: vec2<i32>) -> vec3<f32> {
    if settings.mode_snap.x != 0.0 { return base; }
    let flags = u32(settings.grading_gain_flags.w + 0.5);
    var shaded_base = base;
    var ss_gtao = 1.0;
    // Screen-space dual-scale GTAO + sub-decimeter contact shadows (skips calibration scenes where bit 2 is off or gi_ao_strength == 0)
    if ((flags & 2u) != 0u && settings.gi_nz.w > 0.01) {
        ss_gtao = eval_screen_gtao(pixel);
        let c_sh = screen_contact_shadow(pixel);
        let env_part = textureLoad(environment, pixel, 0).rgb;
        let diffuse_sample = textureLoad(diffuse, pixel, 0);
        let direct_share = textureLoad(specular, pixel, 0).a;
        let ambient_share = min(diffuse_sample.a, 1.0 - direct_share);
        let mb_ao = gtao_multi_bounce_resolve(ss_gtao, diffuse_sample.rgb);
        let spec_ao = clamp(mix(0.28, 1.0, ss_gtao * ss_gtao), 0.28, 1.0);
        let non_env = max(shaded_base - env_part, vec3<f32>(0.0));
        // Apply contact shadows to direct lighting and GTAO to ambient lighting.
        let contact_loss = direct_share * (1.0 - c_sh);
        let ambient_loss = ambient_share * 0.72 * (vec3<f32>(1.0) - mb_ao);
        shaded_base = env_part * spec_ao + non_env * (vec3<f32>(1.0 - contact_loss) - ambient_loss);
    }
    var composed = shaded_base;
    if params.options.w > 0.001 && params.options.z != 5.0 {
        let ssr = textureLoad(ssr_tex, pixel, 0);
        let spec_ao = clamp(mix(0.28, 1.0, ss_gtao * ss_gtao), 0.28, 1.0);
        let fallback = textureLoad(environment, pixel, 0).rgb * spec_ao;
        let reflected = textureLoad(specular, pixel, 0).rgb * ssr.rgb * mix(0.65, 1.0, ss_gtao);
        let confidence = clamp(ssr.a * params.options.w, 0.0, 1.0);
        composed = max(shaded_base + confidence * (reflected - fallback), vec3<f32>(0.0));
    }
    if (flags & 128u) != 0u && settings.gi_px.w >= 1.5 {
        composed += local_bounce(pixel) * ss_gtao;
    }
    // Mandato 45 WS02+WS03+WS04: Composite GPU Compute Tiled/Clustered Lighting (32..1024 lights)
    // & Scalable GI (32..256 probes) in scene-linear HDR BEFORE DragonTemporal / Intel XeSS-SR and AgX!
    if params.internal.w > 0.001 {
        let cl = textureLoad(vfx_upsampled_tex, pixel, 0);
        composed += cl.rgb * clamp(cl.a * params.internal.w, 0.0, 1.0);
    }
    return composed;
}

fn compose_live_outputs(base: vec3<f32>, pixel: vec2<i32>) -> vec3<f32> {
    var composed = base;
    if params.internal.z > 0.001 {
        let hybrid = textureLoad(hybrid_tex, pixel, 0).rgb;
        composed = mix(composed, hybrid, clamp(params.internal.z, 0.0, 1.0));
    }
    return composed;
}

@group(0) @binding(7) var<uniform> settings: SceneUniforms;

// History remains unexposed. Apply the display transform exactly once after composition.
fn display_rgb(base: vec3<f32>, pixel: vec2<i32>, frag: vec4<f32>) -> vec3<f32> {
    if settings.mode_snap.x != 0.0 { return base; }
    var color = compose_live_outputs(base, pixel);
    if settings.post_fx.x > 0.001 {
        // Sparse cross kernel in radiance space, excluding the center highlight.
        let lo = vec2<i32>(params.viewport.xy);
        let hi = vec2<i32>(params.viewport.xy + params.viewport.zw) - 1;
        var glow = vec3<f32>(0.0);
        for (var i = 0; i < 8; i++) {
            let axis = select(vec2<i32>(1,0), vec2<i32>(0,1), (i & 2) != 0);
            let d = select(-1, 1, (i & 1) != 0) * select(2, 5, i >= 4);
            let c = textureLoad(scene, clamp(pixel + axis*d, lo, hi), 0).rgb;
            glow += c * max(1.0 - 1.0 / max(luma(c), 0.001), 0.0);
        }
        color += glow * (settings.post_fx.x / 8.0);
    }
    color *= max(settings.cam_pos_exp.w, 0.05);
    let tm_id = u32(floor(max(settings.sun_color_sh.w, 0.0) / 10.0));
    let ab_split_x = settings.grading_gamma_ab.w;
    let is_ab_legacy_left = ab_split_x >= 0.0 && frag.x < ab_split_x;
    if (!is_ab_legacy_left) {
        // Linear White Balance + Lift/Gain/Gamma grading + Mandato 41 WS17 Filmic Highlight Roll-Off
        color = max(color * settings.grading_wb_contrast.xyz * settings.grading_gain_flags.xyz + settings.grading_lift_vib.xyz, vec3<f32>(0.0));
        color = pow(color, vec3<f32>(1.0) / max(settings.grading_gamma_ab.xyz, vec3<f32>(0.25)));
        color = apply_tonemap(color, tm_id);
    } else {
        color = reinhard_tonemap(color);
    }
    color = linear_to_srgb(color);

    if (!is_ab_legacy_left) {
        // Filmic Contrast around mid-grey (0.5)
        color = clamp((color - vec3<f32>(0.5)) * settings.grading_wb_contrast.w + vec3<f32>(0.5), vec3<f32>(0.0), vec3<f32>(1.0));
        // Saturation & Vibrance
        let grey = vec3<f32>(dot(color, vec3<f32>(0.299, 0.587, 0.114)));
        let max_c = max(color.r, max(color.g, color.b));
        let min_c = min(color.r, min(color.g, color.b));
        let sat_est = max_c - min_c;
        let vib_boost = 1.0 + (settings.grading_lift_vib.w - 1.0) * (1.0 - sat_est);
        color = clamp(mix(grey, color, max(settings.post_fx.z * vib_boost, 0.0)), vec3<f32>(0.0), vec3<f32>(1.0));
        // Real Screen-Space Vignette (`settings.post_fx.y`)
        if (settings.post_fx.y > 0.005) {
            let vp_uv = frag.xy / max(settings.rt_and_viewport.xy, vec2<f32>(1.0));
            let dv = vp_uv - vec2<f32>(0.5, 0.5);
            let vig = clamp(1.0 - dot(dv, dv) * settings.post_fx.y * 1.45, 0.25, 1.0);
            color = color * vig;
        }
    }

    // Crisp 2px golden split-screen divider when A/B comparison is active!
    if (ab_split_x >= 0.0 && abs(frag.x - ab_split_x) < 1.5) {
        color = vec3<f32>(0.98, 0.78, 0.24);
    }

    if (settings.post_fx.w > 0.01) {
        let scan = 1.0 - settings.post_fx.w * (0.5 + 0.5 * sin(frag.y * 3.14159));
        color = color * scan;
    }

    // Optional per-channel color quantization
    if (settings.ground_and_color_levels.w > 1.0) {
        let levels = settings.ground_and_color_levels.w;
        color = floor(color * levels + 0.5) / levels;
    }

    return color;
}

@fragment
fn fs_resolve(@builtin(position) frag: vec4<f32>) -> Resolved {
    let output_dimensions = vec2<i32>(textureDimensions(history));
    let dimensions = vec2<i32>(params.internal.xy);
    let sample_pos = frag.xy * params.internal.xy / vec2<f32>(output_dimensions);
    let pixel = clamp(vec2<i32>(sample_pos), vec2<i32>(0), dimensions - 1);
    let lo = clamp(vec2<i32>(ceil(params.viewport.xy - 0.5)), vec2<i32>(0), dimensions - 1);
    let hi = clamp(vec2<i32>(ceil(params.viewport.xy + params.viewport.zw - 0.5)) - 1, lo, dimensions - 1);
    let output_lo = clamp(vec2<i32>(ceil(params.output_viewport.xy - 0.5)), vec2<i32>(0), output_dimensions - 1);
    let output_hi = clamp(vec2<i32>(ceil(params.output_viewport.xy + params.output_viewport.zw - 0.5)) - 1, output_lo, output_dimensions - 1);
    let z = textureLoad(depth, pixel, 0);
    var out: Resolved;
    if params.options.z == 5.0 {
        let confidence = select(0.0, textureLoad(ssr_tex, pixel, 0).a, params.options.w > 0.0);
        out.next_history = vec4<f32>(vec3<f32>(confidence), 1.0 - z);
        out.display = vec4<f32>(vec3<f32>(confidence), 1.0);
        return out;
    }
    if any(vec2<i32>(frag.xy) < output_lo) || any(vec2<i32>(frag.xy) > output_hi) {
        out.next_history = vec4<f32>(0.0);
        out.display = vec4<f32>(0.0, 0.0, 0.0, 1.0);
        return out;
    }
    // Mode 6.0 = Intel XeSS-SR Live Upscaled Linear HDR Output bound at `hybrid_tex` (@binding 5)!
    // Evaluated once (avoiding duplicate pre-temporal GTAO/contact/bounce work on 4K upscaled frames).
    if params.options.z == 6.0 {
        let xess_scene = textureLoad(hybrid_tex, vec2<i32>(frag.xy), 0).rgb;
        let composed_xess = compose_pre_temporal(xess_scene, pixel);
        out.next_history = vec4<f32>(composed_xess, 1.0 - z);
        out.display = vec4<f32>(display_rgb(composed_xess, pixel, frag), 1.0);
        return out;
    }
    let raw_center = textureLoad(scene, pixel, 0);
    let pre_composed_center = compose_pre_temporal(raw_center.rgb, pixel);
    let pre_extra_hdr = pre_composed_center - raw_center.rgb;
    var now = vec4<f32>(pre_composed_center, raw_center.a);
    out.next_history = vec4<f32>(now.rgb, 1.0 - z);
    out.display = now;
    if any(dimensions != output_dimensions) {
        let upsampled_hdr = max(fxaa_sample(sample_pos - 0.5, lo, hi) + pre_extra_hdr, vec3<f32>(0.0));
        now = vec4<f32>(upsampled_hdr, now.a);
        out.display = now;
        out.next_history = vec4<f32>(now.rgb, 1.0 - z);
    }
    if params.options.z == 0.0 {
        out.display = vec4<f32>(display_rgb(now.rgb, pixel, frag), now.a);
        return out;
    }

    // 3x3 neighborhood stats in both RGB (for final clamp) and YCoCg (for DragonTemporal 2.0 variance clipping)
    // + closest-depth dilation for clean silhouette velocity reprojection!
    var lower = now.rgb;
    var upper = now.rgb;
    var mean = vec3<f32>(0.0);
    var ycc_min = rgb_to_ycocg(now.rgb);
    var ycc_max = ycc_min;
    var ycc_m1 = vec3<f32>(0.0);
    var ycc_m2 = vec3<f32>(0.0);
    var closest_z = z;
    var closest_px = pixel;

    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let sp = clamp(pixel + vec2<i32>(x, y), lo, hi);
            let c = max(textureLoad(scene, sp, 0).rgb + pre_extra_hdr, vec3<f32>(0.0));
            let sz = textureLoad(depth, sp, 0);
            if sz < closest_z {
                closest_z = sz;
                closest_px = sp;
            }
            lower = min(lower, c);
            upper = max(upper, c);
            mean += c;
            let ycc = rgb_to_ycocg(c);
            ycc_min = min(ycc_min, ycc);
            ycc_max = max(ycc_max, ycc);
            ycc_m1 += ycc;
            ycc_m2 += ycc * ycc;
        }
    }
    mean /= 9.0;
    ycc_m1 /= 9.0;
    let ycc_sigma = sqrt(max(ycc_m2 / 9.0 - ycc_m1 * ycc_m1, vec3<f32>(0.0)));

    let min_g = luma(lower);
    let max_g = luma(upper);
    let cas_amp = clamp(min_g / max(max_g, 0.0001), 0.0, 1.0);
    let cas_weight = sqrt(cas_amp) * clamp(params.options.y, 0.0, 1.0);
    let now_sharp = clamp(now.rgb + cas_weight * (now.rgb - mean), lower, upper);

    var resolved = now_sharp;
    var debug_velocity = vec3<f32>(0.5, 0.5, 0.0);
    var debug_rejection = vec3<f32>(1.0, 0.0, 0.0);
    if params.options.z == 1.0 {
        let q = sample_pos - 0.5;
        let nw = luma(fxaa_sample(q + vec2<f32>(-1.0, -1.0), lo, hi));
        let ne = luma(fxaa_sample(q + vec2<f32>(1.0, -1.0), lo, hi));
        let sw = luma(fxaa_sample(q + vec2<f32>(-1.0, 1.0), lo, hi));
        let se = luma(fxaa_sample(q + vec2<f32>(1.0, 1.0), lo, hi));
        let low = min(luma(now.rgb), min(min(nw, ne), min(sw, se)));
        let high = max(luma(now.rgb), max(max(nw, ne), max(sw, se)));
        if high - low > max(0.0312, high * 0.125) {
            var dir = vec2<f32>(-(nw + ne - sw - se), nw + sw - ne - se);
            let reduce = max((nw + ne + sw + se) * 0.03125, 0.0078125);
            dir = clamp(dir / (min(abs(dir.x), abs(dir.y)) + reduce), vec2<f32>(-8.0), vec2<f32>(8.0));
            let a = 0.5 * (fxaa_sample(q - dir / 6.0, lo, hi) + fxaa_sample(q + dir / 6.0, lo, hi));
            let b = a * 0.5 + 0.25 * (fxaa_sample(q - dir * 0.5, lo, hi) + fxaa_sample(q + dir * 0.5, lo, hi));
            resolved = select(b, a, luma(b) < low || luma(b) > high);
        }
    } else if params.options.x > 0.5 {
        let ndc = 2.0 * (sample_pos - params.viewport.xy) / params.viewport.zw - 1.0;
        var prev = params.clip_to_previous * vec4<f32>(ndc, z, 1.0);
        let motion = textureLoad(object_motion, closest_px, 0);
        let center_motion = textureLoad(object_motion, pixel, 0);
        let reactive = max(motion.a, center_motion.a) > 1.5;
        let history_cut = max(motion.a, center_motion.a) > 2.5;
        debug_velocity.z = select(0.0, 1.0, reactive);
        debug_rejection.z = debug_velocity.z;
        if motion.a > 0.5 && motion.a <= 1.5 {
            prev = vec4<f32>(ndc + motion.xy, 1.0 - motion.z, 1.0);
        }
        if !history_cut && prev.w > 0.00001 {
            let prev_ndc = prev.xy / prev.w;
            let velocity = (prev_ndc - ndc) * 0.5 * params.output_viewport.zw;
            let vel_px = length(velocity);
            debug_velocity = vec3<f32>(clamp(vec2<f32>(0.5) + velocity / 32.0, vec2<f32>(0.0), vec2<f32>(1.0)), debug_velocity.z);
            let pos = params.output_viewport.xy + (prev_ndc * 0.5 + 0.5) * params.output_viewport.zw - 0.5;
            let prev_z = prev.z / prev.w;
            let base = vec2<i32>(floor(pos));
            let frac = fract(pos);
            // Mandato 45 WS14: Separate moving-reactive pixels from stationary translucent glass/curtains!
            // Stationary glass (`vel_px <= 0.08`) converges cleanly without jitter flickering (< 0.25 static MAD),
            // while moving translucent surfaces (`vel_px > 0.08`) retain full reactive history rejection (zero ghosting!).
            let moving_reactive = reactive && vel_px > 0.08;
            let stationary = clamp(1.0 - vel_px * 8.0, 0.0, 1.0) * select(1.0, 0.0, moving_reactive);
            let tolerance = max(0.00002, abs(1.0 - prev_z) * 0.03);
            var weight = 0.0;
            var sum = vec3<f32>(0.0);
            for (var y = 0; y < 2; y++) {
                for (var x = 0; x < 2; x++) {
                    let p = base + vec2<i32>(x, y);
                    if all(p >= output_lo) && all(p <= output_hi) {
                        let h = textureLoad(history, p, 0);
                        // Disocclusion depth rejection applies ONLY under motion/reactive pixels;
                        // when stationary (vel_px ~ 0, non-reactive), subpixel foreground/background depth toggles
                        // ARE the silhouette edges that Halton TAA super-samples!
                        if stationary > 0.85 || abs(h.a - (1.0 - prev_z)) <= tolerance {
                            let w = select(1.0 - frac.x, frac.x, x == 1) * select(1.0 - frac.y, frac.y, y == 1);
                            sum += w * h.rgb;
                            weight += w;
                        }
                    }
                }
            }
            if weight > 0.001 {
                debug_rejection = vec3<f32>(1.0 - weight, weight, debug_rejection.z);
                let h_rgb = sum / weight;
                // Mandato 44 WS11: Ultra-stable stationary convergence (< 0.25 static MAD without blur or motion ghosting!).
                // Stationary non-reactive pixels blend raw `now.rgb` (avoiding CAS jitter amplification) with 0.986 feedback
                // and wide variance window so Halton 16x + GTAO/SSR/ContactShadows converge rock-solid; motion keeps 1.20 sigma & 0.85 alpha!
                let clip_gamma = mix(1.20, 4.20, stationary);
                let subpx_pad = ycc_sigma * (0.85 * stationary);
                let h_ycc = rgb_to_ycocg(h_rgb);
                let clip_lo = max(ycc_min - subpx_pad, ycc_m1 - clip_gamma * ycc_sigma);
                let clip_hi = min(ycc_max + subpx_pad, ycc_m1 + clip_gamma * ycc_sigma);
                let clipped = ycocg_to_rgb(clamp(h_ycc, clip_lo, clip_hi));

                let motion_damp = clamp(vel_px * 0.04, 0.0, 0.25);
                let reactive_weight = select(1.0, mix(0.98, 0.12, smoothstep(0.04, 1.0, vel_px)), reactive);
                let target_alpha = mix(0.86 - motion_damp, 0.986, stationary);
                let base_alpha = target_alpha * weight * reactive_weight;
                let cur_sample = mix(now_sharp, now.rgb, stationary);
                let w_cur = (1.0 - base_alpha) * karis_weight(cur_sample);
                let w_his = base_alpha * karis_weight(clipped);
                resolved = (cur_sample * w_cur + clipped * w_his) / max(w_cur + w_his, 0.0001);
            }
        }
    }
    // History and the clipping neighborhood must describe the same pre-composite
    // signal. Do not accumulate transient overlays or clip them to base-scene RGB.
    out.next_history = vec4<f32>(resolved, 1.0 - z);
    out.display = vec4<f32>(display_rgb(resolved, pixel, frag), now.a);
    if params.options.z == 3.0 {
        out.display = vec4<f32>(debug_velocity, 1.0);
    } else if params.options.z == 4.0 {
        out.display = vec4<f32>(debug_rejection, 1.0);
    }
    return out;
}
