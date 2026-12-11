//! Real Vulkan 1.3 End-to-End Persistent GPU Particle Compute + Alive Compaction + Indirect Graphics Pass
//! (`GpuVfxComputePass`, Mandato 15 §4 + Mandato 15B P0 §4).
//!
//! Full GPU-resident pipeline (ZERO per-frame CPU->GPU particle uploads!):
//!   1. `cs_vfx_simulate` (Compute): GPU respawn, gravity, drag, vortex, turbulence, floor bounce,
//!      HDR color-over-life -> atomically compacts surviving particle indices into `alive_indices_ssbo[slot]`
//!      and increments `indirect_cmd.instance_count`!
//!   2. Compute-to-Graphics `vkCmdPipelineBarrier` (COMPUTE_SHADER -> DRAW_INDIRECT | VERTEX_SHADER).
//!   3. `vs_vfx_billboard` + `fs_vfx_billboard` (Graphics): `vkCmdDrawIndirect(indirect_cmd_ssbo)` reads
//!      ONLY compacted `particles[alive_indices[instance_idx]]` so dead particles are NEVER rendered!

use crate::vulkan_helpers::{create_buffer, destroy_buffer, upload_to_buffer};
use crate::vulkan_renderer::GpuBuffer;
use anyhow::Result;
use ash::vk;

/// 64-byte GPU-resident particle struct (16-byte aligned, matches compute & graphics WGSL).
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub struct GpuVfxParticle {
    pub pos_age: [f32; 4],         // xyz = world pos, w = age_s
    pub vel_life: [f32; 4],        // xyz = velocity, w = lifetime_s
    pub color_hdr: [f32; 4],       // rgb = HDR emissive color, a = alpha
    pub size_seed_flags: [f32; 4], // x = size, y = seed, z = alive_flag (>0.5 alive), w = pad
}

/// 96-byte per-frame simulation parameter UBO.
#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct GpuVfxSimUniforms {
    pub dt_time_count_spawn: [f32; 4], // x=dt, y=time, z=particle_count_f32, w=emitter_radius
    pub emitter_origin_height: [f32; 4], // xyz=origin, w=emitter_height
    pub gravity_drag: [f32; 4],        // xyz=gravity, w=drag
    pub vortex_turb_bounce: [f32; 4], // x=vortex_strength, y=turb_strength, z=floor_y, w=restitution
    pub color_start_hdr: [f32; 4],
    pub color_end_hdr: [f32; 4],
}

/// 16-byte `VkDrawIndirectCommand` populated atomically on GPU by `cs_vfx_simulate`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub struct GpuVfxIndirectCmd {
    pub vertex_count: u32,
    pub instance_count: u32,
    pub first_vertex: u32,
    pub first_instance: u32,
}

/// 96-byte push constants for the GPU indirect billboard graphics pass.
#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct GpuVfxDrawPush {
    pub view_proj: [[f32; 4]; 4],
    pub cam_right: [f32; 4],
    pub cam_up: [f32; 4],
}

pub const GPU_VFX_COMPUTE_WGSL: &str = r#"
struct GpuVfxParticle {
    pos_age: vec4<f32>,
    vel_life: vec4<f32>,
    color_hdr: vec4<f32>,
    size_seed_flags: vec4<f32>,
};

struct GpuVfxSimUniforms {
    dt_time_count_spawn: vec4<f32>,
    emitter_origin_height: vec4<f32>,
    gravity_drag: vec4<f32>,
    vortex_turb_bounce: vec4<f32>,
    color_start_hdr: vec4<f32>,
    color_end_hdr: vec4<f32>,
};

struct GpuVfxIndirectCmd {
    vertex_count: u32,
    instance_count: atomic<u32>,
    first_vertex: u32,
    first_instance: u32,
};

@group(0) @binding(0) var<uniform> u_sim: GpuVfxSimUniforms;
@group(0) @binding(1) var<storage, read_write> particles: array<GpuVfxParticle>;
@group(0) @binding(2) var<storage, read_write> indirect_cmd: GpuVfxIndirectCmd;
@group(0) @binding(3) var<storage, read_write> alive_indices: array<u32>;

fn hash_u32(v: u32) -> f32 {
    var x = v;
    x = x ^ (x >> 16u);
    x = x * 0x7feb352du;
    x = x ^ (x >> 15u);
    x = x * 0x846ca68bu;
    x = x ^ (x >> 16u);
    return f32(x & 0x00FFFFFFu) / 16777215.0;
}

@compute @workgroup_size(64, 1, 1)
fn cs_vfx_simulate(@builtin(global_invocation_id) gid: vec3<u32>) {
    let idx = gid.x;
    let total = u32(u_sim.dt_time_count_spawn.z);
    if (idx >= total) {
        return;
    }

    let dt = clamp(u_sim.dt_time_count_spawn.x, 0.0001, 0.05);
    let time = u_sim.dt_time_count_spawn.y;
    var p = particles[idx];

    var pos = p.pos_age.xyz;
    var age = p.pos_age.w + dt;
    var vel = p.vel_life.xyz;
    var life = p.vel_life.w;

    if (life <= 0.001 || age >= life) {
        let s0 = hash_u32(idx * 747796405u + u32(time * 1000.0) + 1u);
        let s1 = hash_u32(idx * 2891336453u + u32(time * 1000.0) + 17u);
        let s2 = hash_u32(idx * 1664525u + 1013904223u);
        let angle = s0 * 6.2831853;
        let rad = sqrt(s1) * u_sim.dt_time_count_spawn.w;
        pos = u_sim.emitter_origin_height.xyz + vec3<f32>(cos(angle) * rad, s2 * u_sim.emitter_origin_height.w, sin(angle) * rad);
        vel = vec3<f32>(cos(angle) * 1.5, 2.5 + s1 * 4.0, sin(angle) * 1.5);
        life = 1.2 + s2 * 2.5;
        age = s0 * 0.25;
        p.size_seed_flags = vec4<f32>(0.08 + s1 * 0.14, s0, 1.0, 0.0);
    }

    let grav = u_sim.gravity_drag.xyz;
    let drag = max(0.0, 1.0 - u_sim.gravity_drag.w * dt);
    let rel = pos - u_sim.emitter_origin_height.xyz;
    let tang = vec3<f32>(-rel.z, 0.0, rel.x);
    let vortex = tang * u_sim.vortex_turb_bounce.x;
    let turb = vec3<f32>(
        sin(pos.y * 3.1 + time * 4.0),
        cos(pos.x * 2.7 + time * 3.5),
        sin(pos.z * 3.3 - time * 4.2)
    ) * u_sim.vortex_turb_bounce.y;

    vel = (vel + (grav + vortex + turb) * dt) * drag;
    pos = pos + vel * dt;

    let floor_y = u_sim.vortex_turb_bounce.z;
    if (pos.y < floor_y) {
        pos.y = floor_y;
        vel.y = abs(vel.y) * u_sim.vortex_turb_bounce.w;
    }

    let t_norm = clamp(age / max(life, 0.001), 0.0, 1.0);
    p.pos_age = vec4<f32>(pos, age);
    p.vel_life = vec4<f32>(vel, life);
    p.color_hdr = mix(u_sim.color_start_hdr, u_sim.color_end_hdr, t_norm);
    particles[idx] = p;

    // Compact ONLY alive particle indices into `alive_indices` so dead slots are never rendered!
    if (age < life && p.size_seed_flags.z > 0.5) {
        let out_slot = atomicAdd(&indirect_cmd.instance_count, 1u);
        alive_indices[out_slot] = idx;
    }
}
"#;

/// Graphics WGSL shader for indirect instanced GPU particle billboards reading compacted `alive_indices`.
pub const GPU_VFX_BILLBOARD_WGSL: &str = r#"
struct GpuVfxParticle {
    pos_age: vec4<f32>,
    vel_life: vec4<f32>,
    color_hdr: vec4<f32>,
    size_seed_flags: vec4<f32>,
};

struct DrawPush {
    view_proj: mat4x4<f32>,
    cam_right: vec4<f32>,
    cam_up: vec4<f32>,
};

@group(0) @binding(0) var<storage, read> particles: array<GpuVfxParticle>;
@group(0) @binding(1) var<storage, read> alive_indices: array<u32>;
@group(0) @binding(2) var<uniform> pc: DrawPush;

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) color_hdr: vec4<f32>,
    @location(1) quad_uv: vec2<f32>,
};

@vertex
fn vs_vfx_billboard(
    @builtin(vertex_index) vid: u32,
    @builtin(instance_index) iid: u32,
) -> VsOut {
    let p_idx = alive_indices[iid];
    let p = particles[p_idx];
    var corner = vec2<f32>(-1.0, -1.0);
    if (vid == 1u) { corner = vec2<f32>(1.0, -1.0); }
    else if (vid == 2u) { corner = vec2<f32>(1.0, 1.0); }
    else if (vid == 3u) { corner = vec2<f32>(-1.0, -1.0); }
    else if (vid == 4u) { corner = vec2<f32>(1.0, 1.0); }
    else if (vid == 5u) { corner = vec2<f32>(-1.0, 1.0); }

    let sz = p.size_seed_flags.x;
    let world_pos = p.pos_age.xyz
        + pc.cam_right.xyz * (corner.x * sz)
        + pc.cam_up.xyz * (corner.y * sz);

    var out: VsOut;
    out.clip_pos = pc.view_proj * vec4<f32>(world_pos, 1.0);
    out.color_hdr = p.color_hdr;
    out.quad_uv = corner;
    return out;
}

@fragment
fn fs_vfx_billboard(in: VsOut) -> @location(0) vec4<f32> {
    let r2 = dot(in.quad_uv, in.quad_uv);
    if (r2 > 1.0) {
        discard;
    }
    let falloff = pow(1.0 - r2, 1.6);
    let core = smoothstep(0.35, 0.0, r2);
    let rgb = in.color_hdr.rgb * falloff + vec3<f32>(core * 1.4);
    let a = clamp(in.color_hdr.a * falloff, 0.0, 1.0);
    return vec4<f32>(rgb, a);
}
"#;

fn compile_wgsl_to_spirv(src: &str, label: &str) -> Result<Vec<u32>> {
    let module = naga::front::wgsl::parse_str(src)
        .map_err(|e| anyhow::anyhow!("{} WGSL parse error: {}", label, e.emit_to_string(src)))?;
    let info = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(&module)?;
    let opts = naga::back::spv::Options {
        lang_version: (1, 3),
        ..Default::default()
    };
    Ok(naga::back::spv::write_vec(&module, &info, &opts, None)?)
}

pub fn compile_gpu_vfx_compute_spirv() -> Result<Vec<u32>> {
    compile_wgsl_to_spirv(GPU_VFX_COMPUTE_WGSL, "GPU VFX Compute")
}

pub fn compile_gpu_vfx_billboard_spirv() -> Result<Vec<u32>> {
    compile_wgsl_to_spirv(GPU_VFX_BILLBOARD_WGSL, "GPU VFX Billboard Graphics")
}

/// Complete Vulkan 1.3 GPU Particle Compute + Alive Compaction + Indirect Draw Graphics Pass.
pub struct GpuVfxComputePass {
    pub capacity: usize,
    pub(crate) particle_ssbo: GpuBuffer,
    pub(crate) uniform_buf: GpuBuffer,
    pub(crate) indirect_cmd_ssbo: GpuBuffer,
    pub(crate) alive_indices_ssbo: GpuBuffer,
    pub(crate) draw_ubo: GpuBuffer,
    pub desc_layout: vk::DescriptorSetLayout,
    pub gfx_desc_layout: vk::DescriptorSetLayout,
    pub desc_pool: vk::DescriptorPool,
    pub desc_set: vk::DescriptorSet,
    pub gfx_desc_set: vk::DescriptorSet,
    pub pipeline_layout: vk::PipelineLayout,
    pub pipeline: vk::Pipeline,
    pub compute_pipeline_cache: std::collections::HashMap<u64, vk::Pipeline>,
    pub active_graph_hash: u64,
    pub gfx_pipeline_layout: vk::PipelineLayout,
    pub gfx_pipeline: Option<vk::Pipeline>,
    pub last_dispatched_particles: u32,
    pub last_workgroups: u32,
    pub last_upload_bytes: usize,
}

impl GpuVfxComputePass {
    pub fn new(
        instance: &ash::Instance,
        pdevice: vk::PhysicalDevice,
        device: &ash::Device,
        render_pass: Option<vk::RenderPass>,
        capacity: usize,
    ) -> Result<Self> {
        let cap = capacity.max(64);
        let spirv = compile_gpu_vfx_compute_spirv()?;

        let particle_bytes = (cap * std::mem::size_of::<GpuVfxParticle>()) as vk::DeviceSize;
        let alive_bytes = (cap * std::mem::size_of::<u32>()) as vk::DeviceSize;
        let particle_ssbo = unsafe {
            create_buffer(
                instance,
                pdevice,
                device,
                particle_bytes,
                vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::TRANSFER_DST,
            )?
        };
        let uniform_buf = unsafe {
            create_buffer(
                instance,
                pdevice,
                device,
                std::mem::size_of::<GpuVfxSimUniforms>() as vk::DeviceSize,
                vk::BufferUsageFlags::UNIFORM_BUFFER,
            )?
        };
        let indirect_cmd_ssbo = unsafe {
            create_buffer(
                instance,
                pdevice,
                device,
                std::mem::size_of::<GpuVfxIndirectCmd>() as vk::DeviceSize,
                vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::INDIRECT_BUFFER,
            )?
        };
        let alive_indices_ssbo = unsafe {
            create_buffer(
                instance,
                pdevice,
                device,
                alive_bytes,
                vk::BufferUsageFlags::STORAGE_BUFFER,
            )?
        };
        let draw_ubo = unsafe {
            create_buffer(
                instance,
                pdevice,
                device,
                std::mem::size_of::<GpuVfxDrawPush>() as vk::DeviceSize,
                vk::BufferUsageFlags::UNIFORM_BUFFER,
            )?
        };

        // Compute Descriptor Layout (4 bindings: UBO, particles, indirect_cmd, alive_indices)
        let c_bindings = [
            vk::DescriptorSetLayoutBinding::default()
                .binding(0)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE),
            vk::DescriptorSetLayoutBinding::default()
                .binding(1)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE),
            vk::DescriptorSetLayoutBinding::default()
                .binding(2)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE),
            vk::DescriptorSetLayoutBinding::default()
                .binding(3)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE),
        ];
        let desc_layout = unsafe {
            device.create_descriptor_set_layout(
                &vk::DescriptorSetLayoutCreateInfo::default().bindings(&c_bindings),
                None,
            )?
        };

        // Graphics Descriptor Layout (3 bindings: particles, alive_indices, draw_ubo)
        let g_bindings = [
            vk::DescriptorSetLayoutBinding::default()
                .binding(0)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::VERTEX),
            vk::DescriptorSetLayoutBinding::default()
                .binding(1)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::VERTEX),
            vk::DescriptorSetLayoutBinding::default()
                .binding(2)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::VERTEX),
        ];
        let gfx_desc_layout = unsafe {
            device.create_descriptor_set_layout(
                &vk::DescriptorSetLayoutCreateInfo::default().bindings(&g_bindings),
                None,
            )?
        };

        let pool_sizes = [
            vk::DescriptorPoolSize {
                ty: vk::DescriptorType::UNIFORM_BUFFER,
                descriptor_count: 2,
            },
            vk::DescriptorPoolSize {
                ty: vk::DescriptorType::STORAGE_BUFFER,
                descriptor_count: 5,
            },
        ];
        let desc_pool = unsafe {
            device.create_descriptor_pool(
                &vk::DescriptorPoolCreateInfo::default()
                    .max_sets(2)
                    .pool_sizes(&pool_sizes),
                None,
            )?
        };
        let sets = unsafe {
            device.allocate_descriptor_sets(
                &vk::DescriptorSetAllocateInfo::default()
                    .descriptor_pool(desc_pool)
                    .set_layouts(&[desc_layout, gfx_desc_layout]),
            )?
        };
        let desc_set = sets[0];
        let gfx_desc_set = sets[1];

        let ubo_info = [vk::DescriptorBufferInfo::default()
            .buffer(uniform_buf.buffer)
            .offset(0)
            .range(vk::WHOLE_SIZE)];
        let part_info = [vk::DescriptorBufferInfo::default()
            .buffer(particle_ssbo.buffer)
            .offset(0)
            .range(vk::WHOLE_SIZE)];
        let ind_info = [vk::DescriptorBufferInfo::default()
            .buffer(indirect_cmd_ssbo.buffer)
            .offset(0)
            .range(vk::WHOLE_SIZE)];
        let alive_info = [vk::DescriptorBufferInfo::default()
            .buffer(alive_indices_ssbo.buffer)
            .offset(0)
            .range(vk::WHOLE_SIZE)];
        let draw_ubo_info = [vk::DescriptorBufferInfo::default()
            .buffer(draw_ubo.buffer)
            .offset(0)
            .range(vk::WHOLE_SIZE)];
        let writes = [
            vk::WriteDescriptorSet::default()
                .dst_set(desc_set)
                .dst_binding(0)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .buffer_info(&ubo_info),
            vk::WriteDescriptorSet::default()
                .dst_set(desc_set)
                .dst_binding(1)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .buffer_info(&part_info),
            vk::WriteDescriptorSet::default()
                .dst_set(desc_set)
                .dst_binding(2)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .buffer_info(&ind_info),
            vk::WriteDescriptorSet::default()
                .dst_set(desc_set)
                .dst_binding(3)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .buffer_info(&alive_info),
            vk::WriteDescriptorSet::default()
                .dst_set(gfx_desc_set)
                .dst_binding(0)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .buffer_info(&part_info),
            vk::WriteDescriptorSet::default()
                .dst_set(gfx_desc_set)
                .dst_binding(1)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .buffer_info(&alive_info),
            vk::WriteDescriptorSet::default()
                .dst_set(gfx_desc_set)
                .dst_binding(2)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .buffer_info(&draw_ubo_info),
        ];
        unsafe { device.update_descriptor_sets(&writes, &[]) };

        // Compute Pipeline
        let pipeline_layout = unsafe {
            device.create_pipeline_layout(
                &vk::PipelineLayoutCreateInfo::default().set_layouts(&[desc_layout]),
                None,
            )?
        };
        let shader_mod = unsafe {
            device
                .create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&spirv), None)?
        };
        let stage = vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::COMPUTE)
            .module(shader_mod)
            .name(c"cs_vfx_simulate");
        let pipeline = unsafe {
            device
                .create_compute_pipelines(
                    vk::PipelineCache::null(),
                    &[vk::ComputePipelineCreateInfo::default()
                        .stage(stage)
                        .layout(pipeline_layout)],
                    None,
                )
                .map_err(|(_, e)| e)?[0]
        };
        unsafe { device.destroy_shader_module(shader_mod, None) };

        // Graphics Indirect Billboard Pipeline (Additive HDR Blending, depth-test ON / depth-write OFF!)
        let gfx_pipeline_layout = unsafe {
            device.create_pipeline_layout(
                &vk::PipelineLayoutCreateInfo::default().set_layouts(&[gfx_desc_layout]),
                None,
            )?
        };
        let gfx_pipeline = if let Some(rp) = render_pass {
            let gfx_spv = compile_gpu_vfx_billboard_spirv()?;
            let gmod = unsafe {
                device.create_shader_module(
                    &vk::ShaderModuleCreateInfo::default().code(&gfx_spv),
                    None,
                )?
            };
            let stages = [
                vk::PipelineShaderStageCreateInfo::default()
                    .stage(vk::ShaderStageFlags::VERTEX)
                    .module(gmod)
                    .name(c"vs_vfx_billboard"),
                vk::PipelineShaderStageCreateInfo::default()
                    .stage(vk::ShaderStageFlags::FRAGMENT)
                    .module(gmod)
                    .name(c"fs_vfx_billboard"),
            ];
            let vi = vk::PipelineVertexInputStateCreateInfo::default();
            let ia = vk::PipelineInputAssemblyStateCreateInfo::default()
                .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
            let vp_state = vk::PipelineViewportStateCreateInfo::default()
                .viewport_count(1)
                .scissor_count(1);
            let dyn_states = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
            let dyn_state =
                vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dyn_states);
            let rast = vk::PipelineRasterizationStateCreateInfo::default()
                .polygon_mode(vk::PolygonMode::FILL)
                .cull_mode(vk::CullModeFlags::NONE)
                .line_width(1.0);
            let ms = vk::PipelineMultisampleStateCreateInfo::default()
                .rasterization_samples(vk::SampleCountFlags::TYPE_1);
            let ds = vk::PipelineDepthStencilStateCreateInfo::default()
                .depth_test_enable(true)
                .depth_write_enable(false)
                .depth_compare_op(vk::CompareOp::LESS_OR_EQUAL);
            let blend_att = [vk::PipelineColorBlendAttachmentState::default()
                .blend_enable(true)
                .src_color_blend_factor(vk::BlendFactor::SRC_ALPHA)
                .dst_color_blend_factor(vk::BlendFactor::ONE)
                .color_blend_op(vk::BlendOp::ADD)
                .src_alpha_blend_factor(vk::BlendFactor::ONE)
                .dst_alpha_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
                .alpha_blend_op(vk::BlendOp::ADD)
                .color_write_mask(vk::ColorComponentFlags::RGBA)];
            let cb = vk::PipelineColorBlendStateCreateInfo::default().attachments(&blend_att);
            let gp_info = [vk::GraphicsPipelineCreateInfo::default()
                .stages(&stages)
                .vertex_input_state(&vi)
                .input_assembly_state(&ia)
                .viewport_state(&vp_state)
                .rasterization_state(&rast)
                .multisample_state(&ms)
                .depth_stencil_state(&ds)
                .color_blend_state(&cb)
                .dynamic_state(&dyn_state)
                .layout(gfx_pipeline_layout)
                .render_pass(rp)
                .subpass(0)];
            let gp = unsafe {
                device
                    .create_graphics_pipelines(vk::PipelineCache::null(), &gp_info, None)
                    .map_err(|(_, e)| e)?[0]
            };
            unsafe { device.destroy_shader_module(gmod, None) };
            Some(gp)
        } else {
            None
        };

        let mut compute_pipeline_cache = std::collections::HashMap::new();
        compute_pipeline_cache.insert(0u64, pipeline);
        Ok(Self {
            capacity: cap,
            particle_ssbo,
            uniform_buf,
            indirect_cmd_ssbo,
            alive_indices_ssbo,
            draw_ubo,
            desc_layout,
            gfx_desc_layout,
            desc_pool,
            desc_set,
            gfx_desc_set,
            pipeline_layout,
            pipeline,
            compute_pipeline_cache,
            active_graph_hash: 0,
            gfx_pipeline_layout,
            gfx_pipeline,
            last_dispatched_particles: 0,
            last_workgroups: 0,
            last_upload_bytes: 0,
        })
    }

    /// Uploads 112 bytes (UBO + indirect reset), dispatches `cs_vfx_simulate` (compacting alive indices),
    /// and inserts a Compute -> DrawIndirect/VertexShader memory barrier.
    pub fn record_dispatch(
        &mut self,
        device: &ash::Device,
        cmd: vk::CommandBuffer,
        uniforms: &GpuVfxSimUniforms,
        active_count: usize,
    ) -> Result<()> {
        let count = active_count.min(self.capacity) as u32;
        let reset_ind = GpuVfxIndirectCmd {
            vertex_count: 6,
            instance_count: 0,
            first_vertex: 0,
            first_instance: 0,
        };
        unsafe {
            upload_to_buffer(device, &self.uniform_buf, bytemuck::bytes_of(uniforms))?;
            upload_to_buffer(
                device,
                &self.indirect_cmd_ssbo,
                bytemuck::bytes_of(&reset_ind),
            )?;
        }

        let groups = count.div_ceil(64).max(1);
        unsafe {
            device.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::COMPUTE, self.pipeline);
            device.cmd_bind_descriptor_sets(
                cmd,
                vk::PipelineBindPoint::COMPUTE,
                self.pipeline_layout,
                0,
                &[self.desc_set],
                &[],
            );
            device.cmd_dispatch(cmd, groups, 1, 1);

            let barrier = vk::MemoryBarrier::default()
                .src_access_mask(vk::AccessFlags::SHADER_WRITE)
                .dst_access_mask(
                    vk::AccessFlags::INDIRECT_COMMAND_READ | vk::AccessFlags::SHADER_READ,
                );
            device.cmd_pipeline_barrier(
                cmd,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::PipelineStageFlags::DRAW_INDIRECT | vk::PipelineStageFlags::VERTEX_SHADER,
                vk::DependencyFlags::empty(),
                &[barrier],
                &[],
                &[],
            );
        }
        self.last_dispatched_particles = count;
        self.last_workgroups = groups;
        self.last_upload_bytes =
            std::mem::size_of::<GpuVfxSimUniforms>() + std::mem::size_of::<GpuVfxIndirectCmd>();
        Ok(())
    }

    /// Records a REAL `vkCmdDrawIndirect` inside an active Vulkan render pass rendering ONLY the
    /// GPU-compacted `alive_indices`!
    pub fn record_indirect_draw(
        &self,
        device: &ash::Device,
        cmd: vk::CommandBuffer,
        push: &GpuVfxDrawPush,
    ) {
        let Some(gp) = self.gfx_pipeline else { return };
        unsafe {
            let _ = upload_to_buffer(device, &self.draw_ubo, bytemuck::bytes_of(push));
            device.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, gp);
            device.cmd_bind_descriptor_sets(
                cmd,
                vk::PipelineBindPoint::GRAPHICS,
                self.gfx_pipeline_layout,
                0,
                &[self.gfx_desc_set],
                &[],
            );
            device.cmd_draw_indirect(
                cmd,
                self.indirect_cmd_ssbo.buffer,
                0,
                1,
                std::mem::size_of::<GpuVfxIndirectCmd>() as u32,
            );
        }
    }

    /// Dynamically compiles a `VfxGraph` into a specialized Vulkan 1.3 Compute Pipeline (cached by
    /// graph `content_hash`) and activates it on this `GpuVfxComputePass` (Mandato 16 §27).
    /// Returns `(pipeline_cache_hit, diagnostics)`.
    pub fn swap_compute_graph(
        &mut self,
        device: &ash::Device,
        graph: &crate::niagara::graph::VfxGraph,
    ) -> Result<(bool, Vec<String>)> {
        self.swap_compute_graph_with_mode(
            device,
            graph,
            crate::niagara::dragonfx_ultra::VfxQualityMode::FixedQuality,
        )
    }

    pub fn swap_compute_graph_with_mode(
        &mut self,
        device: &ash::Device,
        graph: &crate::niagara::graph::VfxGraph,
        quality_mode: crate::niagara::dragonfx_ultra::VfxQualityMode,
    ) -> Result<(bool, Vec<String>)> {
        let mode_salt: u64 = match quality_mode {
            crate::niagara::dragonfx_ultra::VfxQualityMode::FixedQuality => 0xF1ED_0001,
            crate::niagara::dragonfx_ultra::VfxQualityMode::AdaptiveQuality => 0xADAF_0002,
        };
        let hash = graph.content_hash() ^ mode_salt;
        if let Some(&cached_pipe) = self.compute_pipeline_cache.get(&hash) {
            self.pipeline = cached_pipe;
            self.active_graph_hash = hash;
            return Ok((true, Vec::new()));
        }
        let (compiled, diagnostics) =
            graph.compile_to_gpu_vfx_pass_spirv_with_mode(quality_mode)?;
        let shader_mod = unsafe {
            device.create_shader_module(
                &vk::ShaderModuleCreateInfo::default().code(&compiled.spirv_words),
                None,
            )?
        };
        let stage = vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::COMPUTE)
            .module(shader_mod)
            .name(c"cs_vfx_simulate");
        let new_pipe = unsafe {
            device
                .create_compute_pipelines(
                    vk::PipelineCache::null(),
                    &[vk::ComputePipelineCreateInfo::default()
                        .stage(stage)
                        .layout(self.pipeline_layout)],
                    None,
                )
                .map_err(|(_, e)| e)?[0]
        };
        unsafe { device.destroy_shader_module(shader_mod, None) };
        self.compute_pipeline_cache.insert(hash, new_pipe);
        self.pipeline = new_pipe;
        self.active_graph_hash = hash;
        Ok((false, diagnostics))
    }

    pub fn vram_bytes(&self) -> usize {
        self.capacity * (std::mem::size_of::<GpuVfxParticle>() + std::mem::size_of::<u32>())
            + std::mem::size_of::<GpuVfxSimUniforms>()
            + std::mem::size_of::<GpuVfxIndirectCmd>()
    }

    pub fn destroy(self, device: &ash::Device) {
        unsafe {
            if let Some(gp) = self.gfx_pipeline {
                device.destroy_pipeline(gp, None);
            }
            device.destroy_pipeline_layout(self.gfx_pipeline_layout, None);
            for (_, pipe) in self.compute_pipeline_cache {
                device.destroy_pipeline(pipe, None);
            }
            device.destroy_pipeline_layout(self.pipeline_layout, None);
            device.destroy_descriptor_pool(self.desc_pool, None);
            device.destroy_descriptor_set_layout(self.gfx_desc_layout, None);
            device.destroy_descriptor_set_layout(self.desc_layout, None);
            destroy_buffer(device, self.particle_ssbo);
            destroy_buffer(device, self.uniform_buf);
            destroy_buffer(device, self.indirect_cmd_ssbo);
            destroy_buffer(device, self.alive_indices_ssbo);
            destroy_buffer(device, self.draw_ubo);
        }
    }
}

// ============================================================================
// MANDATO 17 PARTE II (§84, §86, §87, §118): REAL 32-BYTE COMPACT GPU VFX PASS
// (Real 32B Vulkan SSBO + GPU Frustum Culling + Tight Hexagon Cutout + Branchless Falloff)
// ============================================================================

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct GpuVfxCompactUniforms {
    pub sim: GpuVfxSimUniforms,
    pub view_proj: [[f32; 4]; 4],
}

pub const GPU_VFX_COMPACT_COMPUTE_WGSL: &str = r#"
struct CompactParticle {
    pos_age: vec4<f32>,
    color_rg_f16: u32,
    color_ba_f16: u32,
    size_life_f16: u32,
    seed_flags: u32,
};

struct CompactUniforms {
    dt_time_count_spawn: vec4<f32>,
    emitter_origin_height: vec4<f32>,
    gravity_drag: vec4<f32>,
    vortex_turb_bounce: vec4<f32>,
    color_start_hdr: vec4<f32>,
    color_end_hdr: vec4<f32>,
    view_proj: mat4x4<f32>,
};

struct GpuVfxIndirectCmd {
    vertex_count: u32,
    instance_count: atomic<u32>,
    first_vertex: u32,
    first_instance: u32,
};

@group(0) @binding(0) var<uniform> u_sim: CompactUniforms;
@group(0) @binding(1) var<storage, read_write> particles: array<CompactParticle>;
@group(0) @binding(2) var<storage, read_write> indirect_cmd: GpuVfxIndirectCmd;
@group(0) @binding(3) var<storage, read_write> alive_indices: array<u32>;

fn hash_u32(v: u32) -> f32 {
    var x = v;
    x = x ^ (x >> 16u);
    x = x * 0x7feb352du;
    x = x ^ (x >> 15u);
    x = x * 0x846ca68bu;
    x = x ^ (x >> 16u);
    return f32(x & 0x00FFFFFFu) / 16777215.0;
}

@compute @workgroup_size(64, 1, 1)
fn cs_vfx_compact_simulate(@builtin(global_invocation_id) gid: vec3<u32>) {
    let idx = gid.x;
    let total = u32(u_sim.dt_time_count_spawn.z);
    if (idx >= total) {
        return;
    }

    let dt = clamp(u_sim.dt_time_count_spawn.x, 0.0001, 0.05);
    let time = u_sim.dt_time_count_spawn.y;
    var p = particles[idx];

    let sl = unpack2x16float(p.size_life_f16);
    var sz = sl.x;
    var life = sl.y;
    var pos = p.pos_age.xyz;
    var age = p.pos_age.w + dt;
    let seed_u = idx * 747796405u + 1u;

    if (life <= 0.001 || age >= life) {
        let s0 = hash_u32(seed_u + u32(time * 1000.0));
        let s1 = hash_u32(idx * 2891336453u + u32(time * 1000.0) + 17u);
        let s2 = hash_u32(idx * 1664525u + 1013904223u);
        let angle = s0 * 6.2831853;
        let rad = sqrt(s1) * u_sim.dt_time_count_spawn.w;
        pos = u_sim.emitter_origin_height.xyz + vec3<f32>(cos(angle) * rad, s2 * u_sim.emitter_origin_height.w, sin(angle) * rad);
        life = 1.2 + s2 * 2.5;
        age = s0 * 0.25;
        // STRICT Fixed Quality size (identical to 64B baseline, zero silent shrinking!)
        sz = 0.08 + s1 * 0.14;
        p.seed_flags = (seed_u & 0x00FFFFFFu) | 0x80000000u;
    } else {
        // Stateless-assisted analytical vortex + buoyancy drift (zero 16B velocity attribute needed!)
        let rel = pos - u_sim.emitter_origin_height.xyz;
        let swirl = vec3<f32>(-rel.z, 0.0, rel.x) * (u_sim.vortex_turb_bounce.x * 0.25);
        let drift = vec3<f32>(
            sin(pos.y * 2.5 + time * 3.0) * 0.6,
            2.2 + u_sim.gravity_drag.y * 0.12,
            cos(pos.x * 2.5 - time * 3.0) * 0.6
        );
        pos = pos + (swirl + drift) * dt;
        if (pos.y < u_sim.vortex_turb_bounce.z) {
            pos.y = u_sim.vortex_turb_bounce.z;
        }
    }

    let t_norm = clamp(age / max(life, 0.001), 0.0, 1.0);
    let col = mix(u_sim.color_start_hdr, u_sim.color_end_hdr, t_norm);

    p.pos_age = vec4<f32>(pos, age);
    p.color_rg_f16 = pack2x16float(col.rg);
    p.color_ba_f16 = pack2x16float(col.ba);
    p.size_life_f16 = pack2x16float(vec2<f32>(sz, life));
    particles[idx] = p;

    // Alive check + GPU Frustum Culling before compacting into alive_indices (§84)
    if (age < life && (p.seed_flags & 0x80000000u) != 0u) {
        let clip = u_sim.view_proj * vec4<f32>(pos, 1.0);
        let w_pad = clip.w * 1.15 + sz;
        if (clip.w > 0.05 && abs(clip.x) <= w_pad && abs(clip.y) <= w_pad && clip.z >= -sz && clip.z <= clip.w) {
            let out_slot = atomicAdd(&indirect_cmd.instance_count, 1u);
            alive_indices[out_slot] = idx;
        }
    }
}
"#;

/// Tight 4-triangle hexagon cutout billboard reading 32B `CompactParticle` (13.4% less overdraw area + no pow()!).
pub const GPU_VFX_COMPACT_BILLBOARD_WGSL: &str = r#"
struct CompactParticle {
    pos_age: vec4<f32>,
    color_rg_f16: u32,
    color_ba_f16: u32,
    size_life_f16: u32,
    seed_flags: u32,
};

struct DrawPush {
    view_proj: mat4x4<f32>,
    cam_right: vec4<f32>,
    cam_up: vec4<f32>,
};

@group(0) @binding(0) var<storage, read> particles: array<CompactParticle>;
@group(0) @binding(1) var<storage, read> alive_indices: array<u32>;
@group(0) @binding(2) var<uniform> pc: DrawPush;

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) color_hdr: vec4<f32>,
    @location(1) quad_uv: vec2<f32>,
};

// 12-vertex tight regular hexagon circumscribing the unit disc (radius = 1.1547)
fn hex_corner(vid: u32) -> vec2<f32> {
    let r = 1.1547005;
    let c60 = 0.57735027;
    let s60 = 1.0;
    // Fan from v0=(r,0): (0,1,2), (0,2,3), (0,3,4), (0,4,5)
    var idx = 0u;
    if (vid == 1u) { idx = 1u; }
    else if (vid == 2u || vid == 4u) { idx = 2u; }
    else if (vid == 5u || vid == 7u) { idx = 3u; }
    else if (vid == 8u || vid == 10u) { idx = 4u; }
    else if (vid == 11u) { idx = 5u; }
    if (idx == 0u) { return vec2<f32>(r, 0.0); }
    if (idx == 1u) { return vec2<f32>(c60, s60); }
    if (idx == 2u) { return vec2<f32>(-c60, s60); }
    if (idx == 3u) { return vec2<f32>(-r, 0.0); }
    if (idx == 4u) { return vec2<f32>(-c60, -s60); }
    return vec2<f32>(c60, -s60);
}

@vertex
fn vs_vfx_compact_billboard(
    @builtin(vertex_index) vid: u32,
    @builtin(instance_index) iid: u32,
) -> VsOut {
    let p_idx = alive_indices[iid];
    let p = particles[p_idx];
    let corner = hex_corner(vid);
    let sz = unpack2x16float(p.size_life_f16).x;
    let rg = unpack2x16float(p.color_rg_f16);
    let ba = unpack2x16float(p.color_ba_f16);

    let world_pos = p.pos_age.xyz
        + pc.cam_right.xyz * (corner.x * sz)
        + pc.cam_up.xyz * (corner.y * sz);

    var out: VsOut;
    out.clip_pos = pc.view_proj * vec4<f32>(world_pos, 1.0);
    out.color_hdr = vec4<f32>(rg.x, rg.y, ba.x, ba.y);
    out.quad_uv = corner;
    return out;
}

@fragment
fn fs_vfx_compact_billboard(in: VsOut) -> @location(0) vec4<f32> {
    let r2 = dot(in.quad_uv, in.quad_uv);
    let inv = max(0.0, 1.0 - r2);
    // Branchless quadratic falloff (zero discard stall, zero transcendental pow()!)
    let falloff = inv * inv;
    let core = max(0.0, 1.0 - r2 * 2.85);
    let rgb = in.color_hdr.rgb * falloff + vec3<f32>(core * core * 1.4);
    let a = clamp(in.color_hdr.a * falloff, 0.0, 1.0);
    return vec4<f32>(rgb, a);
}
"#;

/// REAL 32-Byte Compact Vulkan 1.3 GPU VFX Pipeline (Fixed Quality Optimized, Mandato 17 §84, §87).
pub struct GpuVfxCompactPass {
    pub capacity: usize,
    particle_ssbo: GpuBuffer,
    uniform_buf: GpuBuffer,
    indirect_cmd_ssbo: GpuBuffer,
    alive_indices_ssbo: GpuBuffer,
    draw_ubo: GpuBuffer,
    desc_layout: vk::DescriptorSetLayout,
    gfx_desc_layout: vk::DescriptorSetLayout,
    desc_pool: vk::DescriptorPool,
    desc_set: vk::DescriptorSet,
    gfx_desc_set: vk::DescriptorSet,
    pipeline_layout: vk::PipelineLayout,
    pipeline: vk::Pipeline,
    gfx_pipeline_layout: vk::PipelineLayout,
    gfx_pipeline: Option<vk::Pipeline>,
}

impl GpuVfxCompactPass {
    pub fn new(
        instance: &ash::Instance,
        pdevice: vk::PhysicalDevice,
        device: &ash::Device,
        render_pass: Option<vk::RenderPass>,
        capacity: usize,
    ) -> Result<Self> {
        let cap = capacity.max(64);
        let comp_spv =
            compile_wgsl_to_spirv(GPU_VFX_COMPACT_COMPUTE_WGSL, "GPU VFX Compact 32B Compute")?;

        let particle_bytes = (cap
            * std::mem::size_of::<crate::niagara::dragonfx_ultra::CompactGpuVfxParticle>())
            as vk::DeviceSize;
        let alive_bytes = (cap * std::mem::size_of::<u32>()) as vk::DeviceSize;
        let particle_ssbo = unsafe {
            create_buffer(
                instance,
                pdevice,
                device,
                particle_bytes,
                vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::TRANSFER_DST,
            )?
        };
        // Zero-initialize particle SSBO so uninitialized VRAM never leaves garbage life/flags (Mandato 18 §4 audit fix!)
        unsafe {
            let ptr = device.map_memory(
                particle_ssbo.memory,
                0,
                particle_bytes,
                vk::MemoryMapFlags::empty(),
            )?;
            std::ptr::write_bytes(ptr as *mut u8, 0, particle_bytes as usize);
            device.unmap_memory(particle_ssbo.memory);
        }
        let uniform_buf = unsafe {
            create_buffer(
                instance,
                pdevice,
                device,
                std::mem::size_of::<GpuVfxCompactUniforms>() as vk::DeviceSize,
                vk::BufferUsageFlags::UNIFORM_BUFFER,
            )?
        };
        let indirect_cmd_ssbo = unsafe {
            create_buffer(
                instance,
                pdevice,
                device,
                std::mem::size_of::<GpuVfxIndirectCmd>() as vk::DeviceSize,
                vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::INDIRECT_BUFFER,
            )?
        };
        let alive_indices_ssbo = unsafe {
            create_buffer(
                instance,
                pdevice,
                device,
                alive_bytes,
                vk::BufferUsageFlags::STORAGE_BUFFER,
            )?
        };
        let draw_ubo = unsafe {
            create_buffer(
                instance,
                pdevice,
                device,
                std::mem::size_of::<GpuVfxDrawPush>() as vk::DeviceSize,
                vk::BufferUsageFlags::UNIFORM_BUFFER,
            )?
        };

        let c_bindings = [
            vk::DescriptorSetLayoutBinding::default()
                .binding(0)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE),
            vk::DescriptorSetLayoutBinding::default()
                .binding(1)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE),
            vk::DescriptorSetLayoutBinding::default()
                .binding(2)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE),
            vk::DescriptorSetLayoutBinding::default()
                .binding(3)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE),
        ];
        let desc_layout = unsafe {
            device.create_descriptor_set_layout(
                &vk::DescriptorSetLayoutCreateInfo::default().bindings(&c_bindings),
                None,
            )?
        };
        let g_bindings = [
            vk::DescriptorSetLayoutBinding::default()
                .binding(0)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::VERTEX),
            vk::DescriptorSetLayoutBinding::default()
                .binding(1)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::VERTEX),
            vk::DescriptorSetLayoutBinding::default()
                .binding(2)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::VERTEX),
        ];
        let gfx_desc_layout = unsafe {
            device.create_descriptor_set_layout(
                &vk::DescriptorSetLayoutCreateInfo::default().bindings(&g_bindings),
                None,
            )?
        };

        let pool_sizes = [
            vk::DescriptorPoolSize {
                ty: vk::DescriptorType::UNIFORM_BUFFER,
                descriptor_count: 2,
            },
            vk::DescriptorPoolSize {
                ty: vk::DescriptorType::STORAGE_BUFFER,
                descriptor_count: 5,
            },
        ];
        let desc_pool = unsafe {
            device.create_descriptor_pool(
                &vk::DescriptorPoolCreateInfo::default()
                    .max_sets(2)
                    .pool_sizes(&pool_sizes),
                None,
            )?
        };
        let sets = unsafe {
            device.allocate_descriptor_sets(
                &vk::DescriptorSetAllocateInfo::default()
                    .descriptor_pool(desc_pool)
                    .set_layouts(&[desc_layout, gfx_desc_layout]),
            )?
        };
        let (desc_set, gfx_desc_set) = (sets[0], sets[1]);

        let ubo_info = [vk::DescriptorBufferInfo::default()
            .buffer(uniform_buf.buffer)
            .offset(0)
            .range(vk::WHOLE_SIZE)];
        let part_info = [vk::DescriptorBufferInfo::default()
            .buffer(particle_ssbo.buffer)
            .offset(0)
            .range(vk::WHOLE_SIZE)];
        let ind_info = [vk::DescriptorBufferInfo::default()
            .buffer(indirect_cmd_ssbo.buffer)
            .offset(0)
            .range(vk::WHOLE_SIZE)];
        let alive_info = [vk::DescriptorBufferInfo::default()
            .buffer(alive_indices_ssbo.buffer)
            .offset(0)
            .range(vk::WHOLE_SIZE)];
        let draw_ubo_info = [vk::DescriptorBufferInfo::default()
            .buffer(draw_ubo.buffer)
            .offset(0)
            .range(vk::WHOLE_SIZE)];
        let writes = [
            vk::WriteDescriptorSet::default()
                .dst_set(desc_set)
                .dst_binding(0)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .buffer_info(&ubo_info),
            vk::WriteDescriptorSet::default()
                .dst_set(desc_set)
                .dst_binding(1)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .buffer_info(&part_info),
            vk::WriteDescriptorSet::default()
                .dst_set(desc_set)
                .dst_binding(2)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .buffer_info(&ind_info),
            vk::WriteDescriptorSet::default()
                .dst_set(desc_set)
                .dst_binding(3)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .buffer_info(&alive_info),
            vk::WriteDescriptorSet::default()
                .dst_set(gfx_desc_set)
                .dst_binding(0)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .buffer_info(&part_info),
            vk::WriteDescriptorSet::default()
                .dst_set(gfx_desc_set)
                .dst_binding(1)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .buffer_info(&alive_info),
            vk::WriteDescriptorSet::default()
                .dst_set(gfx_desc_set)
                .dst_binding(2)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .buffer_info(&draw_ubo_info),
        ];
        unsafe { device.update_descriptor_sets(&writes, &[]) };

        let pipeline_layout = unsafe {
            device.create_pipeline_layout(
                &vk::PipelineLayoutCreateInfo::default().set_layouts(&[desc_layout]),
                None,
            )?
        };
        let sm = unsafe {
            device.create_shader_module(
                &vk::ShaderModuleCreateInfo::default().code(&comp_spv),
                None,
            )?
        };
        let st = vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::COMPUTE)
            .module(sm)
            .name(c"cs_vfx_compact_simulate");
        let pipeline = unsafe {
            device
                .create_compute_pipelines(
                    vk::PipelineCache::null(),
                    &[vk::ComputePipelineCreateInfo::default()
                        .stage(st)
                        .layout(pipeline_layout)],
                    None,
                )
                .map_err(|(_, e)| e)?[0]
        };
        unsafe { device.destroy_shader_module(sm, None) };

        let gfx_pipeline_layout = unsafe {
            device.create_pipeline_layout(
                &vk::PipelineLayoutCreateInfo::default().set_layouts(&[gfx_desc_layout]),
                None,
            )?
        };
        let gfx_pipeline = if let Some(rp) = render_pass {
            let gfx_spv = compile_wgsl_to_spirv(
                GPU_VFX_COMPACT_BILLBOARD_WGSL,
                "GPU VFX Compact 32B Billboard",
            )?;
            let gmod = unsafe {
                device.create_shader_module(
                    &vk::ShaderModuleCreateInfo::default().code(&gfx_spv),
                    None,
                )?
            };
            let stages = [
                vk::PipelineShaderStageCreateInfo::default()
                    .stage(vk::ShaderStageFlags::VERTEX)
                    .module(gmod)
                    .name(c"vs_vfx_compact_billboard"),
                vk::PipelineShaderStageCreateInfo::default()
                    .stage(vk::ShaderStageFlags::FRAGMENT)
                    .module(gmod)
                    .name(c"fs_vfx_compact_billboard"),
            ];
            let vi = vk::PipelineVertexInputStateCreateInfo::default();
            let ia = vk::PipelineInputAssemblyStateCreateInfo::default()
                .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
            let vp_state = vk::PipelineViewportStateCreateInfo::default()
                .viewport_count(1)
                .scissor_count(1);
            let rast = vk::PipelineRasterizationStateCreateInfo::default()
                .polygon_mode(vk::PolygonMode::FILL)
                .cull_mode(vk::CullModeFlags::NONE)
                .line_width(1.0);
            let ms = vk::PipelineMultisampleStateCreateInfo::default()
                .rasterization_samples(vk::SampleCountFlags::TYPE_1);
            let ds = vk::PipelineDepthStencilStateCreateInfo::default()
                .depth_test_enable(true)
                .depth_write_enable(false)
                .depth_compare_op(vk::CompareOp::LESS_OR_EQUAL);
            let att = [vk::PipelineColorBlendAttachmentState::default()
                .blend_enable(true)
                .src_color_blend_factor(vk::BlendFactor::SRC_ALPHA)
                .dst_color_blend_factor(vk::BlendFactor::ONE)
                .color_blend_op(vk::BlendOp::ADD)
                .src_alpha_blend_factor(vk::BlendFactor::ONE)
                .dst_alpha_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
                .alpha_blend_op(vk::BlendOp::ADD)
                .color_write_mask(vk::ColorComponentFlags::RGBA)];
            let cb = vk::PipelineColorBlendStateCreateInfo::default().attachments(&att);
            let dyn_states = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
            let dyn_ci = vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dyn_states);
            let gp_ci = vk::GraphicsPipelineCreateInfo::default()
                .stages(&stages)
                .vertex_input_state(&vi)
                .input_assembly_state(&ia)
                .viewport_state(&vp_state)
                .rasterization_state(&rast)
                .multisample_state(&ms)
                .depth_stencil_state(&ds)
                .color_blend_state(&cb)
                .dynamic_state(&dyn_ci)
                .layout(gfx_pipeline_layout)
                .render_pass(rp)
                .subpass(0);
            let gp = unsafe {
                device
                    .create_graphics_pipelines(vk::PipelineCache::null(), &[gp_ci], None)
                    .map_err(|(_, e)| e)?[0]
            };
            unsafe { device.destroy_shader_module(gmod, None) };
            Some(gp)
        } else {
            None
        };

        Ok(Self {
            capacity: cap,
            particle_ssbo,
            uniform_buf,
            indirect_cmd_ssbo,
            alive_indices_ssbo,
            draw_ubo,
            desc_layout,
            gfx_desc_layout,
            desc_pool,
            desc_set,
            gfx_desc_set,
            pipeline_layout,
            pipeline,
            gfx_pipeline_layout,
            gfx_pipeline,
        })
    }

    pub fn record_dispatch(
        &self,
        device: &ash::Device,
        cmd: vk::CommandBuffer,
        uniforms: &GpuVfxCompactUniforms,
        active_particles: usize,
    ) -> Result<u32> {
        let count = active_particles.min(self.capacity) as u32;
        if count == 0 {
            return Ok(0);
        }
        // 12 vertices per tight regular hexagon cutout (4 triangles)
        let reset_cmd = GpuVfxIndirectCmd {
            vertex_count: 12,
            instance_count: 0,
            first_vertex: 0,
            first_instance: 0,
        };
        unsafe {
            upload_to_buffer(device, &self.uniform_buf, bytemuck::bytes_of(uniforms))?;
            upload_to_buffer(
                device,
                &self.indirect_cmd_ssbo,
                bytemuck::bytes_of(&reset_cmd),
            )?;
        }
        let groups = count.div_ceil(64);
        unsafe {
            device.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::COMPUTE, self.pipeline);
            device.cmd_bind_descriptor_sets(
                cmd,
                vk::PipelineBindPoint::COMPUTE,
                self.pipeline_layout,
                0,
                &[self.desc_set],
                &[],
            );
            device.cmd_dispatch(cmd, groups, 1, 1);
            let barrier = vk::MemoryBarrier::default()
                .src_access_mask(vk::AccessFlags::SHADER_WRITE)
                .dst_access_mask(
                    vk::AccessFlags::INDIRECT_COMMAND_READ | vk::AccessFlags::SHADER_READ,
                );
            device.cmd_pipeline_barrier(
                cmd,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::PipelineStageFlags::DRAW_INDIRECT | vk::PipelineStageFlags::VERTEX_SHADER,
                vk::DependencyFlags::empty(),
                &[barrier],
                &[],
                &[],
            );
        }
        Ok(groups)
    }

    pub fn record_indirect_draw(
        &self,
        device: &ash::Device,
        cmd: vk::CommandBuffer,
        push: &GpuVfxDrawPush,
    ) {
        let Some(gp) = self.gfx_pipeline else { return };
        unsafe {
            let _ = upload_to_buffer(device, &self.draw_ubo, bytemuck::bytes_of(push));
            device.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, gp);
            device.cmd_bind_descriptor_sets(
                cmd,
                vk::PipelineBindPoint::GRAPHICS,
                self.gfx_pipeline_layout,
                0,
                &[self.gfx_desc_set],
                &[],
            );
            device.cmd_draw_indirect(
                cmd,
                self.indirect_cmd_ssbo.buffer,
                0,
                1,
                std::mem::size_of::<GpuVfxIndirectCmd>() as u32,
            );
        }
    }

    /// Real allocated Vulkan VRAM bytes (32B particle SSBO + 4B alive index SSBO + UBOs).
    pub fn real_vram_bytes(&self) -> usize {
        self.capacity
            * (std::mem::size_of::<crate::niagara::dragonfx_ultra::CompactGpuVfxParticle>()
                + std::mem::size_of::<u32>())
            + std::mem::size_of::<GpuVfxCompactUniforms>()
            + std::mem::size_of::<GpuVfxIndirectCmd>()
            + std::mem::size_of::<GpuVfxDrawPush>()
    }

    /// Reads back the exact GPU-compacted visible `instance_count` after fence completion (audit/benchmark ONLY, §4).
    pub fn readback_visible_count(&self, device: &ash::Device) -> Result<u32> {
        let mut cmd_out = GpuVfxIndirectCmd::default();
        let sz = std::mem::size_of::<GpuVfxIndirectCmd>() as vk::DeviceSize;
        unsafe {
            let ptr = device.map_memory(
                self.indirect_cmd_ssbo.memory,
                0,
                sz,
                vk::MemoryMapFlags::empty(),
            )?;
            std::ptr::copy_nonoverlapping(ptr as *const GpuVfxIndirectCmd, &mut cmd_out, 1);
            device.unmap_memory(self.indirect_cmd_ssbo.memory);
        }
        Ok(cmd_out.instance_count)
    }

    pub fn destroy(self, device: &ash::Device) {
        unsafe {
            if let Some(gp) = self.gfx_pipeline {
                device.destroy_pipeline(gp, None);
            }
            device.destroy_pipeline_layout(self.gfx_pipeline_layout, None);
            device.destroy_pipeline(self.pipeline, None);
            device.destroy_pipeline_layout(self.pipeline_layout, None);
            device.destroy_descriptor_pool(self.desc_pool, None);
            device.destroy_descriptor_set_layout(self.gfx_desc_layout, None);
            device.destroy_descriptor_set_layout(self.desc_layout, None);
            destroy_buffer(device, self.particle_ssbo);
            destroy_buffer(device, self.uniform_buf);
            destroy_buffer(device, self.indirect_cmd_ssbo);
            destroy_buffer(device, self.alive_indices_ssbo);
            destroy_buffer(device, self.draw_ubo);
        }
    }
}
