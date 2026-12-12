enable wgpu_ray_query;

// Mandato 48 WS16-WS22: ReSTIR DI over the RTX "tail" lights (lights beyond the 64 exact lights evaluated in cs_prod_rt).
// Entry points (same layout):
//   cs_restir_temporal : candidates (alias-table power sampling) + visibility + temporal reuse -> res_tmp
//   cs_restir_spatial  : spatial reuse + final visibility + shading added into hdr_fp16, history -> res_out
//   cs_restir_reference: brute-force shadowed sum over all tail lights (ground truth for error measurement)

const PI: f32 = 3.14159265359;

struct RtxInstance {
    normal_col0: vec4<f32>,
    normal_col1: vec4<f32>,
    normal_col2: vec4<f32>,
    inst_ids: vec4<u32>,
};
struct ProdMat {
    raw_base_met: vec4<f32>,
    raw_emiss_rough: vec4<f32>,
    f0_opacity: vec4<f32>,
    trans_ior_cut_ao: vec4<f32>,
    atten_sigma_thick: vec4<f32>,
    cc_emstr_aniso: vec4<f32>,
    tex_and_flags: vec4<u32>,
};
struct RtxLight {
    pos_range: vec4<f32>,
    col_int: vec4<f32>,
    dir_kind: vec4<f32>,
    cone_phys: vec4<f32>,
};
struct ProdParams {
    cam_pos: vec4<f32>,
    cam_right: vec4<f32>,
    cam_up: vec4<f32>,
    cam_fwd: vec4<f32>,
    prev_view_proj: mat4x4<f32>,
    sun_dir_int: vec4<f32>,
    sun_col_rad: vec4<f32>,
    sky_col_gi: vec4<f32>,
    ground_col_ao: vec4<f32>,
    area_pos_rad: vec4<f32>,
    area_col_int: vec4<f32>,
    area_size_on: vec4<f32>,
    point_pos_rad: vec4<f32>,
    point_col_int: vec4<f32>,
    point_phys_cfg: vec4<f32>,
    spot_pos_rad: vec4<f32>,
    spot_col_int: vec4<f32>,
    spot_dir_fog: vec4<f32>,
    spot_cone_phys: vec4<f32>,
    grading_wb_con: vec4<f32>,
    grading_lift_vib: vec4<f32>,
    grading_gam_vig: vec4<f32>,
    grading_gain_tm: vec4<f32>,
    dims_flags: vec4<u32>,
    geometry_bases: vec4<u32>,
    budget_cfg: vec4<u32>,
    prev_cam_pos: vec4<f32>,
    hdri_cfg: vec4<f32>,
};
// cfg0: x = tail_count, y = mode (0 off, 1 restir, 2 reference), z = candidates, w = temporal M cap
// cfg1: x = spatial taps, y = spatial radius px (f32 bits), z = flags (bit0 history valid, bit1 shadows), w = debug view
// cfg2: x = frame index, y = reference light cap, z/w reserved
struct RestirCfg {
    cfg0: vec4<u32>,
    cfg1: vec4<u32>,
    cfg2: vec4<u32>,
    grid_origin: vec4<f32>,
    grid_dims: vec4<u32>,
};

@group(0) @binding(0) var tlas: acceleration_structure;
@group(0) @binding(1) var<storage, read> params: ProdParams;
@group(0) @binding(2) var<storage, read_write> hdr_fp16: array<vec2<u32>>;
@group(0) @binding(3) var<storage, read> albedo_fp16: array<vec2<u32>>;
@group(0) @binding(4) var<storage, read> gbuf_curr: array<vec4<u32>>;
@group(0) @binding(5) var<storage, read> gbuf_prev: array<vec4<u32>>;
@group(0) @binding(6) var<storage, read> hit_positions: array<vec4<f32>>;
@group(0) @binding(7) var<storage, read> tail_lights: array<RtxLight>;
@group(0) @binding(8) var<storage, read> alias_tab: array<vec4<f32>>;
@group(0) @binding(9) var<storage, read> cfg: RestirCfg;
@group(0) @binding(10) var<storage, read_write> stats: array<atomic<u32>>;
@group(0) @binding(11) var<storage, read> res_hist: array<vec4<u32>>;
@group(0) @binding(12) var<storage, read_write> res_tmp: array<vec4<u32>>;
@group(0) @binding(13) var<storage, read_write> res_out: array<vec4<u32>>;
@group(0) @binding(14) var<storage, read> instances: array<RtxInstance>;
@group(0) @binding(15) var<storage, read> materials: array<ProdMat>;
@group(0) @binding(16) var<storage, read> grid_cells: array<vec2<u32>>;
@group(0) @binding(17) var<storage, read> grid_idx: array<u32>;

fn grid_lookup(p: vec3<f32>) -> vec2<u32> {
    let rel = (p - cfg.grid_origin.xyz) / max(cfg.grid_origin.w, 0.01);
    let c = vec3<i32>(floor(rel));
    let d = vec3<i32>(cfg.grid_dims.xyz);
    if (any(c < vec3<i32>(0)) || any(c >= d)) { return vec2<u32>(0u, 0u); }
    let idx = (u32(c.z) * cfg.grid_dims.y + u32(c.y)) * cfg.grid_dims.x + u32(c.x);
    return grid_cells[idx];
}

// ---- G-buffer helpers (layout shared with svgf_reprojection.wgsl) ----
fn g_valid_range(value: f32) -> bool {
    let bits = bitcast<u32>(value);
    return bits > 0u && bits < 0x7f800000u;
}
fn g_normal(surface: vec4<u32>) -> vec3<f32> {
    return vec3<f32>(unpack2x16snorm(surface.x), unpack2x16snorm(surface.y).x);
}
fn g_metallic(surface: vec4<u32>) -> f32 {
    return clamp(unpack2x16snorm(surface.y).y, 0.0, 1.0);
}
fn g_range(surface: vec4<u32>) -> f32 { return bitcast<f32>(surface.z); }
fn unpack_hdr16_w(p: vec2<u32>) -> vec4<f32> {
    let rg = unpack2x16float(p.x);
    let ba = unpack2x16float(p.y);
    return vec4<f32>(rg.x, rg.y, ba.x, ba.y);
}
fn pack_hdr16_w(c: vec3<f32>, w: f32) -> vec2<u32> {
    let clamped = clamp(c, vec3<f32>(0.0), vec3<f32>(65000.0));
    return vec2<u32>(pack2x16float(clamped.rg), pack2x16float(vec2<f32>(clamped.b, w)));
}
fn luma(c: vec3<f32>) -> f32 { return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722)); }

fn pcg(v_in: u32) -> u32 {
    let state = v_in * 747796405u + 2891336453u;
    let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}
fn rnd(seed: ptr<function, u32>) -> f32 {
    *seed = pcg(*seed);
    return f32(*seed) / 4294967295.0;
}
fn build_onb(n: vec3<f32>) -> mat3x3<f32> {
    let up = select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(n.y) > 0.92);
    let t = normalize(cross(up, n));
    let b = cross(n, t);
    return mat3x3<f32>(t, b, n);
}

// ---- Light model: identical attenuation to eval_direct_split in cs_prod_rt ----
struct LightSample {
    dir: vec3<f32>,
    dist: f32,
    radiance: vec3<f32>, // incident radiance scale (without N.L), zero when out of range / cone
};
fn eval_light(lg: RtxLight, pos: vec3<f32>, sample_p: vec3<f32>) -> LightSample {
    var out: LightSample;
    out.dir = vec3<f32>(0.0, 1.0, 0.0);
    out.dist = 1.0;
    out.radiance = vec3<f32>(0.0);
    let lint = lg.col_int.w;
    if (lint <= 0.0005) { return out; }
    let lrange = max(lg.pos_range.w, 0.25);
    let kind = u32(lg.dir_kind.w + 0.5);
    let lflags = u32(lg.cone_phys.w + 0.5);
    let is_phys = (lflags & 1u) != 0u;
    let two_sided = (lflags & 4u) != 0u;
    let sr = max(lg.cone_phys.z, 0.03);
    let to_l = sample_p - pos;
    let dist = length(to_l);
    if (dist >= lrange || dist <= 0.002) { return out; }
    let ldir = to_l / dist;
    var cone = 1.0;
    var ecos = 1.0;
    if (kind == 2u) {
        let sfwd = normalize(lg.dir_kind.xyz + vec3<f32>(0.0, 1e-6, 0.0));
        let cos_ang = dot(-ldir, sfwd);
        cone = smoothstep(lg.cone_phys.y, max(lg.cone_phys.x, lg.cone_phys.y + 0.001), cos_ang);
        if (cone <= 0.0001) { return out; }
    } else if (kind == 3u || kind == 4u) {
        let afwd = normalize(lg.dir_kind.xyz + vec3<f32>(0.0, -1e-6, 0.0));
        let raw_e = dot(-ldir, afwd);
        ecos = select(max(raw_e, 0.0), abs(raw_e), two_sided);
        if (ecos <= 0.005) { return out; }
    }
    var att: f32;
    if (is_phys) {
        let ratio = dist / lrange;
        let ratio2 = ratio * ratio;
        let win = clamp(1.0 - ratio2 * ratio2, 0.0, 1.0);
        att = ((win * win) / select(max(dist * dist, sr * sr), dist * dist, kind == 3u || kind == 4u)) * cone * ecos;
    } else {
        let fall = clamp(1.0 - dist / lrange, 0.0, 1.0);
        att = ((fall * fall) / (1.0 + dist * dist * 0.16)) * cone * ecos;
    }
    let scale = select(PI * 1.35, 1.0, is_phys);
    out.dir = ldir;
    out.dist = dist;
    out.radiance = lg.col_int.xyz * (lint * att * scale);
    return out;
}
// Stochastic point on an area light (same sampling as cs_prod_rt); point/spot lights use their center.
fn light_sample_point(lg: RtxLight, receiver: vec3<f32>, seed: ptr<function, u32>) -> vec3<f32> {
    let kind = u32(lg.dir_kind.w + 0.5);
    let lpos = lg.pos_range.xyz;
    if (kind < 3u) { return lpos; }
    let hw = max(lg.cone_phys.x, 0.05);
    let hh = max(lg.cone_phys.y, 0.05);
    let u1 = rnd(seed);
    let u2 = rnd(seed);
    let area_axis = normalize(lg.dir_kind.xyz + vec3<f32>(0.0, -1e-6, 0.0));
    let onb = build_onb(area_axis);
    if (kind == 3u) {
        let offset = select(-lg.cone_phys.z, lg.cone_phys.z, dot(receiver - lpos, lg.dir_kind.xyz) > 0.0);
        let plane = lpos + lg.dir_kind.xyz * select(0.0, offset, (u32(lg.cone_phys.w + 0.5) & 8u) != 0u);
        return plane + onb * vec3<f32>((u1 * 2.0 - 1.0) * hw, (u2 * 2.0 - 1.0) * hh, 0.0);
    } else if (kind == 4u) {
        let r_d = sqrt(u1) * hw;
        let phi_d = 2.0 * PI * u2;
        return lpos + onb * vec3<f32>(r_d * cos(phi_d), r_d * sin(phi_d), 0.0);
    } else if (kind == 5u) {
        let z_s = 1.0 - 2.0 * u1;
        let r_s = sqrt(max(1.0 - z_s * z_s, 0.0));
        let phi_s = 2.0 * PI * u2;
        return lpos + vec3<f32>(r_s * cos(phi_s), z_s, r_s * sin(phi_s)) * hw;
    }
    let phi_t = 2.0 * PI * u2;
    return lpos + onb * vec3<f32>((u1 * 2.0 - 1.0) * hw, hh * cos(phi_t), hh * sin(phi_t));
}


// Visibility: glass / translucent instances do not block (same policy as the exact shadow path, without tint).
fn visible(origin: vec3<f32>, dir: vec3<f32>, tmax: f32) -> bool {
    var query: ray_query;
    rayQueryInitialize(&query, tlas, RayDesc(RAY_FLAG_TERMINATE_ON_FIRST_HIT, 0xFFu, 0.003, tmax, origin, dir));
    while (rayQueryProceed(&query)) {
        let candidate = rayQueryGetCandidateIntersection(&query);
        if (candidate.kind == RAY_QUERY_INTERSECTION_TRIANGLE) {
            let inst = instances[candidate.instance_index];
            let mat = materials[inst.inst_ids.y];
            let blend_mode = (mat.tex_and_flags.w >> 1u) & 3u;
            if (mat.trans_ior_cut_ao.x > 0.05 || blend_mode == 2u) { continue; }
            rayQueryConfirmIntersection(&query);
        }
    }
    let h = rayQueryGetCommittedIntersection(&query);
    return h.kind == 0u;
}

// Direct shading of one light sample (diffuse + GGX specular), returned as (diffuse_without_albedo, specular).
struct Shade { diff: vec3<f32>, spec: vec3<f32> };
fn shade_light(lg: RtxLight, pos: vec3<f32>, n: vec3<f32>, v: vec3<f32>, f0: vec3<f32>, metallic: f32, roughness: f32,
               sample_p: vec3<f32>) -> Shade {
    var out: Shade;
    out.diff = vec3<f32>(0.0);
    out.spec = vec3<f32>(0.0);
    let s = eval_light(lg, pos, sample_p);
    let ndl = max(dot(n, s.dir), 0.0);
    if (ndl <= 0.0005) { return out; }
    let ndv = max(dot(n, v), 0.001);
    let h = normalize(s.dir + v);
    let ndh = max(dot(n, h), 0.0);
    let hdv = max(dot(h, v), 0.0);
    let t = pow(1.0 - hdv, 5.0);
    let f = f0 + (vec3<f32>(1.0) - f0) * t;
    let r = max(roughness, 0.06);
    let a = r * r;
    let a2 = a * a;
    let dd = (1.0 - ndh * ndh) + a2 * ndh * ndh;
    let d_ggx = a2 / (PI * dd * dd);
    let gv = ndl * sqrt(ndv * ndv * (1.0 - a2) + a2);
    let gl = ndv * sqrt(ndl * ndl * (1.0 - a2) + a2);
    let vis = 0.5 / max(gv + gl, 1e-5);
    let kd = (vec3<f32>(1.0) - f) * (1.0 - metallic);
    let li = s.radiance * ndl;
    out.diff = kd * (1.0 / PI) * li;
    out.spec = d_ggx * vis * f * li;
    if ((u32(lg.cone_phys.w + 0.5) & 8u) != 0u) { out.spec = vec3<f32>(0.0); } // emissive proxies are diffuse-only
    return out;
}

fn add_shade(idx: u32, sh: Shade) {
    let hw = unpack_hdr16_w(hdr_fp16[idx]);
    let aw = unpack_hdr16_w(albedo_fp16[idx]);
    let surf_alb = max(aw.xyz, vec3<f32>(0.04));
    let demod = aw.w > 0.5;
    var rad = hw.xyz;
    if (demod) {
        rad += sh.diff + sh.spec / surf_alb;
    } else {
        rad += sh.diff * surf_alb + sh.spec;
    }
    hdr_fp16[idx] = pack_hdr16_w(rad, hw.w);
}

fn alias_sample(seed: ptr<function, u32>, n_tail: u32) -> vec2<f32> {
    // returns (light index as f32 bits packed via u32 -> use separate path), pdf
    let u1 = rnd(seed);
    let u2 = rnd(seed);
    let col = min(u32(u1 * f32(n_tail)), n_tail - 1u);
    if ((cfg.cfg2.z & 1u) != 0u) { return vec2<f32>(bitcast<f32>(col), 1.0 / f32(n_tail)); }
    let e = alias_tab[col];
    var chosen = col;
    if (u2 >= e.x) { chosen = bitcast<u32>(e.y); }
    return vec2<f32>(bitcast<f32>(chosen), alias_tab[chosen].z);
}

struct Surf { ok: bool, pos: vec3<f32>, n: vec3<f32>, v: vec3<f32>, metallic: f32, roughness: f32, f0: vec3<f32>, alb: vec3<f32> };
fn load_surface(idx: u32) -> Surf {
    var s: Surf;
    s.ok = false;
    let hp = hit_positions[idx];
    let g = gbuf_curr[idx];
    if (!g_valid_range(g_range(g)) || hp.w <= 0.5) { return s; }
    s.ok = true;
    s.pos = hp.xyz;
    s.n = g_normal(g);
    s.v = normalize(params.cam_pos.xyz - hp.xyz);
    s.metallic = g_metallic(g);
    s.roughness = clamp(hp.w - 1.0, 0.045, 1.0);
    let aw = unpack_hdr16_w(albedo_fp16[idx]);
    let alb = clamp(aw.xyz, vec3<f32>(0.04), vec3<f32>(1.0));
    s.f0 = mix(vec3<f32>(0.04), alb, s.metallic);
    s.alb = alb;
    return s;
}

// Target function p_hat: luminance of the *unshadowed full-BRDF* contribution (diffuse*albedo + GGX specular) at the
// receiver, evaluated at the light center. Including the specular lobe makes glossy-surface glints sampleable.
fn target_pdf(li: u32, s: Surf) -> f32 {
    let lg = tail_lights[li];
    let sh = shade_light(lg, s.pos, s.n, s.v, s.f0, s.metallic, s.roughness, lg.pos_range.xyz);
    return luma(sh.diff * s.alb + sh.spec);
}

fn depth_normal_match(idx_a: u32, idx_b: u32, pos_a: vec3<f32>, n_a: vec3<f32>) -> bool {
    let gb = gbuf_curr[idx_b];
    if (!g_valid_range(g_range(gb))) { return false; }
    let ra = g_range(gbuf_curr[idx_a]);
    let rb = g_range(gb);
    if (abs(ra - rb) > max(ra * 0.05, 0.05)) { return false; }
    if (dot(n_a, g_normal(gb)) < 0.9) { return false; }
    return true;
}

// ================= Pass 1: candidates + visibility + temporal reuse =================
@compute @workgroup_size(8, 8, 1)
fn cs_restir_temporal(@builtin(global_invocation_id) gid: vec3<u32>) {
    let w = params.dims_flags.x;
    let h = params.dims_flags.y;
    if (gid.x >= w || gid.y >= h) { return; }
    let idx = gid.y * w + gid.x;
    let n_tail = cfg.cfg0.x;
    let s = load_surface(idx);
    if (!s.ok || n_tail == 0u) {
        res_tmp[idx] = vec4<u32>(0u, 0u, 0u, 0u);
        return;
    }
    var seed = pcg(gid.x * 1973u + gid.y * 9277u + cfg.cfg2.x * 26699u + 4021u);
    let n_cand = max(cfg.cfg0.z, 1u);

    // RIS over alias-sampled candidates.
    var sel = 0u;
    var sel_phat = 0.0;
    var wsum = 0.0;
    var m_count = 0u;
    // Candidate source: the receiver's light-grid cell (every tail light that can reach it) or the power alias table.
    let use_grid = cfg.grid_dims.w != 0u;
    var cell = vec2<u32>(0u, 0u);
    if (use_grid) { cell = grid_lookup(s.pos); }
    for (var c = 0u; c < n_cand; c++) {
        var li = 0u;
        var pdf_src = 1.0;
        if (use_grid) {
            if (cell.y == 0u) { break; }
            let k = min(u32(rnd(&seed) * f32(cell.y)), cell.y - 1u);
            li = grid_idx[cell.x + k];
            pdf_src = 1.0 / f32(cell.y);
        } else {
            let sm = alias_sample(&seed, n_tail);
            li = bitcast<u32>(sm.x);
            pdf_src = max(sm.y, 1e-12);
        }
        let phat = target_pdf(li, s);
        m_count += 1u;
        let wi = phat / pdf_src;
        if (wi <= 0.0) { continue; }
        wsum += wi;
        if (rnd(&seed) * wsum < wi) {
            sel = li;
            sel_phat = phat;
        }
    }
    // Visibility reuse: occluded candidate selection contributes nothing.
    var rays = 0u;
    if (sel_phat > 0.0 && (cfg.cfg1.z & 2u) != 0u) {
        let lg = tail_lights[sel];
        let to_l = lg.pos_range.xyz - s.pos;
        let d = length(to_l);
        rays = 1u;
        if (!visible(s.pos + s.n * 0.004, to_l / max(d, 1e-4), max(d - 0.02, 0.01))) {
            sel_phat = 0.0;
            wsum = 0.0;
        }
    }

    // Temporal reuse.
    var temporal_hit = 0u;
    if ((cfg.cfg1.z & 1u) != 0u) {
        let prev_clip = params.prev_view_proj * vec4<f32>(s.pos, 1.0);
        if (prev_clip.w > 0.001) {
            let ndc = prev_clip.xy / prev_clip.w;
            let pp = vec2<f32>(ndc.x * 0.5 + 0.5, ndc.y * 0.5 + 0.5) * vec2<f32>(f32(w), f32(h));
            if (pp.x >= 0.0 && pp.x < f32(w) && pp.y >= 0.0 && pp.y < f32(h)) {
                let pidx = u32(pp.y) * w + u32(pp.x);
                let curr_g = gbuf_curr[idx];
                let prev_g = gbuf_prev[pidx];
                // same entity, matching ray range from previous eye, matching normal (identical policy to SVGF history)
                let exp_range = distance(s.pos, params.prev_cam_pos.xyz);
                let pr = g_range(prev_g);
                if (curr_g.w != 0u && prev_g.w == curr_g.w && g_valid_range(pr)
                    && abs(exp_range - pr) < max(exp_range * 0.08, 0.07)
                    && dot(s.n, g_normal(prev_g)) > 0.9) {
                    let pr_res = res_hist[pidx];
                    let p_li = pr_res.x;
                    let p_m = min(pr_res.z, cfg.cfg0.w);
                    if (p_li < n_tail && p_m > 0u) {
                        let p_W = bitcast<f32>(pr_res.y);
                        let phat_cur = target_pdf(p_li, s);
                        let wi = phat_cur * p_W * f32(p_m);
                        m_count += p_m;
                        temporal_hit = 1u;
                        if (wi > 0.0) {
                            wsum += wi;
                            if (rnd(&seed) * wsum < wi) {
                                sel = p_li;
                                sel_phat = phat_cur;
                            }
                        }
                    }
                }
            }
        }
    }
    var W = 0.0;
    if (sel_phat > 0.0 && m_count > 0u) {
        W = wsum / (f32(m_count) * sel_phat);
    }
    res_tmp[idx] = vec4<u32>(sel, bitcast<u32>(W), m_count, bitcast<u32>(sel_phat));
    atomicAdd(&stats[0], 1u);
    atomicAdd(&stats[1], rays);
    atomicAdd(&stats[2], temporal_hit);
}

// ================= Pass 2: spatial reuse + final visibility + shading =================
@compute @workgroup_size(8, 8, 1)
fn cs_restir_spatial(@builtin(global_invocation_id) gid: vec3<u32>) {
    let w = params.dims_flags.x;
    let h = params.dims_flags.y;
    if (gid.x >= w || gid.y >= h) { return; }
    let idx = gid.y * w + gid.x;
    let n_tail = cfg.cfg0.x;
    let s = load_surface(idx);
    if (!s.ok || n_tail == 0u) {
        res_out[idx] = vec4<u32>(0u, 0u, 0u, 0u);
        return;
    }
    var seed = pcg(gid.x * 7919u + gid.y * 6151u + cfg.cfg2.x * 32749u + 11u);
    let own = res_tmp[idx];
    var sel = own.x;
    var sel_phat = bitcast<f32>(own.w);
    var m_total = own.z;
    // Own reservoir weight (re-expressed as RIS weight).
    var wsum = sel_phat * bitcast<f32>(own.y) * f32(own.z);

    let taps = cfg.cfg1.x;
    let radius = bitcast<f32>(cfg.cfg1.y);
    var spatial_ok = 0u;
    for (var k = 0u; k < taps; k++) {
        let ang = (f32(k) + rnd(&seed)) * (2.0 * PI / f32(max(taps, 1u)));
        let rr = radius * sqrt(rnd(&seed));
        let q = vec2<i32>(vec2<f32>(gid.xy) + vec2<f32>(cos(ang), sin(ang)) * rr);
        if (q.x < 0 || q.y < 0 || q.x >= i32(w) || q.y >= i32(h)) { continue; }
        let qidx = u32(q.y) * w + u32(q.x);
        if (qidx == idx) { continue; }
        if (!depth_normal_match(idx, qidx, s.pos, s.n)) { continue; }
        let nb = res_tmp[qidx];
        if (nb.x >= n_tail || nb.z == 0u) { continue; }
        let nb_W = bitcast<f32>(nb.y);
        if (nb_W <= 0.0) { m_total += nb.z; continue; }
        let phat_here = target_pdf(nb.x, s);
        let wi = phat_here * nb_W * f32(nb.z);
        m_total += nb.z;
        spatial_ok += 1u;
        if (wi > 0.0) {
            wsum += wi;
            if (rnd(&seed) * wsum < wi) {
                sel = nb.x;
                sel_phat = phat_here;
            }
        }
    }
    var W = 0.0;
    if (sel_phat > 0.0 && m_total > 0u) {
        W = wsum / (f32(m_total) * sel_phat);
    }
    // Final visibility on the selected sample (zero weight when occluded; stored so history never keeps occluded lights).
    var rays = 0u;
    var shade_ok = false;
    var sample_p = vec3<f32>(0.0);
    if (W > 0.0) {
        let lg = tail_lights[sel];
        sample_p = light_sample_point(lg, s.pos, &seed);
        let to_l = sample_p - s.pos;
        let d = length(to_l);
        if ((cfg.cfg1.z & 2u) != 0u) {
            rays = 1u;
            if (visible(s.pos + s.n * 0.004, to_l / max(d, 1e-4), max(d - 0.02, 0.01))) {
                shade_ok = true;
            } else {
                W = 0.0;
                atomicAdd(&stats[4], 1u);
            }
        } else {
            shade_ok = true;
        }
    }
    let age_m = min(m_total, 255u);
    res_out[idx] = vec4<u32>(sel, bitcast<u32>(W), age_m, bitcast<u32>(sel_phat));

    let dbg = cfg.cfg1.w;
    if (dbg == 34u || dbg == 35u || dbg == 36u || dbg == 37u) {
        var col = vec3<f32>(0.0);
        if (dbg == 37u) {
            let cnt = f32(grid_lookup(s.pos).y);
            col = vec3<f32>(clamp(cnt / 32.0, 0.0, 1.0), clamp(cnt / 128.0, 0.0, 1.0) * 0.7, clamp(cnt / 512.0, 0.0, 1.0));
        }
        if (dbg == 37u) { }
        else if (dbg == 34u) { col = vec3<f32>(clamp(W * 8.0, 0.0, 1.0), clamp(W * 2.0, 0.0, 1.0), clamp(W * 0.5, 0.0, 1.0)); }
        else if (dbg == 35u) { let t = clamp(f32(age_m) / 64.0, 0.0, 1.0); col = vec3<f32>(t, 1.0 - abs(t - 0.5) * 2.0, 1.0 - t); }
        else {
            let hsh = pcg(sel * 2654435761u + 17u);
            col = vec3<f32>(f32(hsh & 255u), f32((hsh >> 8u) & 255u), f32((hsh >> 16u) & 255u)) / 255.0;
            if (W <= 0.0) { col = vec3<f32>(0.0); }
        }
        let hw0 = unpack_hdr16_w(hdr_fp16[idx]);
        hdr_fp16[idx] = pack_hdr16_w(col, 0.0);
        atomicAdd(&stats[5], 1u);
        return;
    }
    if (cfg.cfg1.w != 0u) { return; }
    if (shade_ok) {
        let lg = tail_lights[sel];
        let sh = shade_light(lg, s.pos, s.n, s.v, s.f0, s.metallic, s.roughness, sample_p);
        add_shade(idx, Shade(sh.diff * W, sh.spec * W));
    }
    atomicAdd(&stats[1], rays);
    atomicAdd(&stats[3], spatial_ok);
    atomicAdd(&stats[6], select(0u, 1u, shade_ok));
}

// ================= Reference: brute-force shadowed sum over tail lights =================
@compute @workgroup_size(8, 8, 1)
fn cs_restir_reference(@builtin(global_invocation_id) gid: vec3<u32>) {
    let w = params.dims_flags.x;
    let h = params.dims_flags.y;
    if (gid.x >= w || gid.y >= h) { return; }
    let idx = gid.y * w + gid.x;
    let s = load_surface(idx);
    let n_tail = min(cfg.cfg0.x, cfg.cfg2.y);
    if (!s.ok || n_tail == 0u) { return; }
    if (cfg.cfg1.w != 0u) { return; }
    var seed = pcg(gid.x * 7919u + gid.y * 6151u + cfg.cfg2.x * 32749u + 99u);
    var acc_d = vec3<f32>(0.0);
    var acc_s = vec3<f32>(0.0);
    var rays = 0u;
    for (var li = 0u; li < n_tail; li++) {
        let lg = tail_lights[li];
        let center = eval_light(lg, s.pos, lg.pos_range.xyz);
        if (luma(center.radiance) * max(dot(s.n, center.dir), 0.0) <= 1e-6) { continue; }
        let sp = light_sample_point(lg, s.pos, &seed);
        let to_l = sp - s.pos;
        let d = length(to_l);
        rays += 1u;
        if (!visible(s.pos + s.n * 0.004, to_l / max(d, 1e-4), max(d - 0.02, 0.01))) { continue; }
        let sh = shade_light(lg, s.pos, s.n, s.v, s.f0, s.metallic, s.roughness, sp);
        acc_d += sh.diff;
        acc_s += sh.spec;
    }
    add_shade(idx, Shade(acc_d, acc_s));
    atomicAdd(&stats[1], rays);
    atomicAdd(&stats[0], 1u);
}
