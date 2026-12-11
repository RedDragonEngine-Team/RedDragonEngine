struct Matrices {
    current: mat4x4<f32>,
    previous: mat4x4<f32>,
}
var<immediate> matrices: Matrices;
@group(0) @binding(1) var depth: texture_depth_2d;
struct Varyings {
    @builtin(position) position: vec4<f32>,
    @location(0) previous_clip: vec4<f32>,
    @location(1) current_clip: vec4<f32>,
}
@vertex
fn vs_motion(@location(0) position: vec3<f32>, @location(1) previous_position: vec3<f32>) -> Varyings {
    var out: Varyings;
    out.position = matrices.current * vec4<f32>(position, 1);
    out.current_clip = out.position;
    out.previous_clip = matrices.previous * vec4<f32>(previous_position, 1);
    return out;
}
@fragment
fn fs_motion(in: Varyings) -> @location(0) vec4<f32> {
    let z = textureLoad(depth, vec2<i32>(in.position.xy), 0);
    if abs(z-in.position.z) > max(0.000002, (1.0-z)*0.0005) {
        discard;
    }
    // A zero previous matrix marks a newly visible or teleported entity.
    if in.previous_clip.w <= 0.00001 {
        return vec4<f32>(0.0, 0.0, 0.0, 3.0);
    }
    let ndc = in.previous_clip.xyz/in.previous_clip.w;
    return vec4<f32>(ndc.xy-in.current_clip.xy/in.current_clip.w, 1.0-ndc.z, 1.0);
}

@fragment
fn fs_reactive(in: Varyings) -> @location(0) vec4<f32> {
    let z = textureLoad(depth, vec2<i32>(in.position.xy), 0);
    if in.position.z > z + max(0.00002, (1.0-z)*0.001) {
        discard;
    }
    // Alpha > 1 marks a visible translucent surface for reduced TAA history feedback.
    return vec4<f32>(0.0, 0.0, 0.0, 2.0);
}
