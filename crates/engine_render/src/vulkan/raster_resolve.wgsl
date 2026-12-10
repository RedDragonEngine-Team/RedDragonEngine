struct Resolve {
    clip_to_previous: mat4x4<f32>,
    viewport: vec4<f32>,
    // History valid, sharpening, AA mode (1 FXAA, 2 temporal), reserved.
    options: vec4<f32>,
    output_viewport: vec4<f32>,
    internal: vec4<f32>,
}
var<immediate> params: Resolve;
@group(0) @binding(0) var scene: texture_2d<f32>;
@group(0) @binding(1) var depth: texture_depth_2d;
@group(0) @binding(2) var history: texture_2d<f32>;

@group(0) @binding(3) var object_motion: texture_2d<f32>;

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
fn fxaa_sample(pixel: vec2<f32>, lo: vec2<i32>, hi: vec2<i32>) -> vec3<f32> {
    let base = vec2<i32>(floor(pixel));
    let f = fract(pixel);
    return mix(mix(textureLoad(scene, clamp(base, lo, hi), 0).rgb,
                   textureLoad(scene, clamp(base + vec2<i32>(1,0), lo, hi), 0).rgb, f.x),
               mix(textureLoad(scene, clamp(base + vec2<i32>(0,1), lo, hi), 0).rgb,
                   textureLoad(scene, clamp(base + vec2<i32>(1,1), lo, hi), 0).rgb, f.x), f.y);
}
@fragment
fn fs_resolve(@builtin(position) frag: vec4<f32>) -> Resolved {
    let output_dimensions = vec2<i32>(textureDimensions(history));
    let dimensions = vec2<i32>(params.internal.xy);
    let sample_pos = frag.xy * params.internal.xy / vec2<f32>(output_dimensions);
    let pixel = clamp(vec2<i32>(sample_pos), vec2<i32>(0), dimensions-1);
    let lo = clamp(vec2<i32>(ceil(params.viewport.xy - 0.5)), vec2<i32>(0), dimensions - 1);
    let hi = clamp(vec2<i32>(ceil(params.viewport.xy + params.viewport.zw - 0.5)) - 1, lo, dimensions - 1);
    let output_lo = clamp(vec2<i32>(ceil(params.output_viewport.xy-0.5)), vec2<i32>(0), output_dimensions-1);
    let output_hi = clamp(vec2<i32>(ceil(params.output_viewport.xy+params.output_viewport.zw-0.5))-1, output_lo, output_dimensions-1);
    var now = textureLoad(scene, pixel, 0);
    let z = textureLoad(depth, pixel, 0);
    var out: Resolved;
    out.next_history = vec4<f32>(now.rgb, 1.0 - z);
    out.display = now;
    if any(vec2<i32>(frag.xy) < output_lo) || any(vec2<i32>(frag.xy) > output_hi) { return out; }
    if any(dimensions != output_dimensions) {
        now = vec4<f32>(fxaa_sample(sample_pos-0.5, lo, hi),now.a);
        out.display = now;
        out.next_history = vec4<f32>(now.rgb,1.0-z);
    }
    if params.options.z == 0.0 { return out; }
    var lower = now.rgb;
    var upper = now.rgb;
    var mean = vec3<f32>(0);
    var squares = vec3<f32>(0);
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let c = textureLoad(scene, clamp(pixel + vec2<i32>(x,y), lo, hi), 0).rgb;
            lower = min(lower, c);
            upper = max(upper, c);
            mean += c;
            squares += c*c;
        }
    }
    mean /= 9.0;
    var resolved = now.rgb;
    if params.options.z == 1.0 {
        let q = sample_pos-0.5;
        let nw = luma(fxaa_sample(q + vec2<f32>(-1,-1), lo, hi));
        let ne = luma(fxaa_sample(q + vec2<f32>(1,-1), lo, hi));
        let sw = luma(fxaa_sample(q + vec2<f32>(-1,1), lo, hi));
        let se = luma(fxaa_sample(q + vec2<f32>(1,1), lo, hi));
        let low = min(luma(now.rgb), min(min(nw,ne),min(sw,se)));
        let high = max(luma(now.rgb), max(max(nw,ne),max(sw,se)));
        if high-low > max(0.0312, high * 0.125) {
            var dir = vec2<f32>(-(nw + ne - sw - se), nw + sw - ne - se);
            let reduce = max((nw+ne+sw+se)*0.03125, 0.0078125);
            dir = clamp(dir/(min(abs(dir.x),abs(dir.y))+reduce), vec2<f32>(-8), vec2<f32>(8));
            let a = 0.5*(fxaa_sample(q-dir/6.0,lo,hi) + fxaa_sample(q+dir/6.0,lo,hi));
            let b = a*0.5 + 0.25*(fxaa_sample(q-dir*0.5,lo,hi) + fxaa_sample(q+dir*0.5,lo,hi));
            resolved = select(b, a, luma(b)<low || luma(b)>high);
        }
    } else if params.options.x > 0.5 {
        let ndc = 2.0 * (sample_pos - params.viewport.xy) / params.viewport.zw - 1.0;
        var prev = params.clip_to_previous * vec4<f32>(ndc, z, 1);
        let motion = textureLoad(object_motion,pixel,0);
        if motion.a > 0.5 { prev = vec4<f32>(ndc+motion.xy,1.0-motion.z,1.0); }
        if prev.w > 0.00001 {
            let pos = params.output_viewport.xy + (prev.xy/prev.w * 0.5 + 0.5) * params.output_viewport.zw - 0.5;
            let prev_z = prev.z/prev.w;
            let base = vec2<i32>(floor(pos));
            let frac = fract(pos);
            let tolerance = max(0.000015, abs(1.0 - prev_z) * 0.025);
            var weight = 0.0;
            var sum = vec3<f32>(0);
            for (var y=0;y<2;y++) {
                for (var x=0;x<2;x++) {
                    let p = base+vec2<i32>(x,y);
                    if all(p>=output_lo) && all(p<=output_hi) {
                        let h = textureLoad(history,p,0);
                        if abs(h.a-(1.0-prev_z)) <= tolerance {
                            let w = select(1.0-frac.x,frac.x,x==1)*select(1.0-frac.y,frac.y,y==1);
                            sum += w*h.rgb;
                            weight += w;
                        }
                    }
                }
            }
            if weight > 0.001 {
                let h = sum/weight;
                let sigma = sqrt(max(squares/9.0-mean*mean,vec3<f32>(0)));
                let clipped = clamp(h, max(lower,mean-1.5*sigma), min(upper,mean+1.5*sigma));
                let change = abs(luma(h)-luma(now.rgb)) / max(0.08,luma(upper));
                let reactive = smoothstep(0.15,0.65,change);
                resolved = mix(now.rgb,clipped,0.9*weight*(1.0-reactive));
            }
        }
    }
    out.next_history = vec4<f32>(resolved,1.0-z);
    out.display = vec4<f32>(clamp(resolved + params.options.y*(now.rgb-mean),lower,upper),now.a);
    return out;
}
