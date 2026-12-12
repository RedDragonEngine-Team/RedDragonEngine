struct SurfaceOutput {
    @location(0) color: vec4<f32>,
    @location(1) normal_rough: vec4<f32>,
    @location(2) environment: vec4<f32>,
    @location(3) specular: vec4<f32>,
    @location(4) diffuse: vec4<f32>,
}
