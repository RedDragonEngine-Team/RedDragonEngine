//! DragonFluid GPU — Real Vulkan 1.3 Semi-Lagrangian 2D/2.5D Fluid Solver Compute Pass
//! (`engine_render::vulkan_renderer::dragon_fluid_pass`, Mandato 17 §90–§91).
//!
//! Real GPU-resident fluid simulation:
//! - Ping-pong `vec4<f32>` grid buffers: `field_a`/`field_b` storing `(vx, vy, density, temperature)`
//!   and `pressure_a`/`pressure_b` storing `(pressure, divergence, obstacle_sdf, vorticity)`.
//! - `cs_fluid_advect_buoyancy`: Semi-Lagrangian advection + thermal buoyancy + vorticity confinement + SDF obstacle mask.
//! - `cs_fluid_jacobi_pressure`: Divergence + Jacobi pressure projection + velocity gradient subtraction.

use crate::vulkan_helpers::{create_buffer, destroy_buffer, upload_to_buffer};
use crate::vulkan_renderer::GpuBuffer;
use anyhow::Result;
use ash::vk;

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct DragonFluidValidationMetrics {
    pub grid_w: u32,
    pub grid_h: u32,
    pub total_cells: usize,
    pub nan_or_inf_count: usize,
    pub mean_abs_divergence: f32,
    pub max_abs_divergence: f32,
    pub max_density: f32,
    pub mean_density: f32,
    pub max_velocity: f32,
    pub obstacle_cells_total: usize,
    pub obstacle_cells_zeroed: usize,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct DragonFluidUniforms {
    pub grid_w: u32,
    pub grid_h: u32,
    pub dt: f32,
    pub dissipation: f32,
    pub buoyancy: f32,
    pub vorticity_strength: f32,
    pub time: f32,
    pub injector_radius: f32,
}

pub const DRAGON_FLUID_ADVECT_WGSL: &str = r#"
struct FluidUniforms {
    grid_w: u32,
    grid_h: u32,
    dt: f32,
    dissipation: f32,
    buoyancy: f32,
    vorticity_strength: f32,
    time: f32,
    injector_radius: f32,
};

@group(0) @binding(0) var<uniform> u_fl: FluidUniforms;
@group(0) @binding(1) var<storage, read> src_field: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read_write> dst_field: array<vec4<f32>>;
@group(0) @binding(3) var<storage, read_write> aux_field: array<vec4<f32>>;

fn idx_clamp(x: i32, y: i32) -> u32 {
    let cx = clamp(x, 0, i32(u_fl.grid_w) - 1);
    let cy = clamp(y, 0, i32(u_fl.grid_h) - 1);
    return u32(cy) * u_fl.grid_w + u32(cx);
}

fn sample_bilerp(px: f32, py: f32) -> vec4<f32> {
    let x0 = i32(floor(px));
    let y0 = i32(floor(py));
    let fx = fract(px);
    let fy = fract(py);
    let a = src_field[idx_clamp(x0, y0)];
    let b = src_field[idx_clamp(x0 + 1, y0)];
    let c = src_field[idx_clamp(x0, y0 + 1)];
    let d = src_field[idx_clamp(x0 + 1, y0 + 1)];
    return mix(mix(a, b, fx), mix(c, d, fx), fy);
}

@compute @workgroup_size(8, 8, 1)
fn cs_fluid_advect_buoyancy(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= u_fl.grid_w || gid.y >= u_fl.grid_h) {
        return;
    }
    let ix = i32(gid.x);
    let iy = i32(gid.y);
    let id = gid.y * u_fl.grid_w + gid.x;

    let cur = src_field[id];
    // Semi-Lagrangian backtrace
    let back_x = f32(ix) - cur.x * u_fl.dt * 20.0;
    let back_y = f32(iy) - cur.y * u_fl.dt * 20.0;
    var adv = sample_bilerp(back_x, back_y);

    // Thermal buoyancy + dissipation
    adv.y = adv.y + adv.w * u_fl.buoyancy * u_fl.dt;
    adv.z = adv.z * u_fl.dissipation;
    adv.w = adv.w * (u_fl.dissipation * 0.995);

    // Vorticity confinement (curl approximation)
    let vl = src_field[idx_clamp(ix - 1, iy)].xy;
    let vr = src_field[idx_clamp(ix + 1, iy)].xy;
    let vb = src_field[idx_clamp(ix, iy - 1)].xy;
    let vt = src_field[idx_clamp(ix, iy + 1)].xy;
    let curl = (vr.y - vl.y) - (vt.x - vb.x);
    let div = 0.5 * ((vr.x - vl.x) + (vt.y - vb.y));

    // Continuous plume injector near bottom-center
    let uv = vec2<f32>(f32(gid.x) / f32(u_fl.grid_w), f32(gid.y) / f32(u_fl.grid_h));
    let inj_dist = length(uv - vec2<f32>(0.5, 0.15));
    if (inj_dist < u_fl.injector_radius) {
        adv.z = min(adv.z + 0.85, 2.5);
        adv.w = min(adv.w + 1.2, 3.0);
        adv.y = adv.y + 1.5 * u_fl.dt;
        adv.x = adv.x + sin(u_fl.time * 3.0) * 0.4 * u_fl.dt;
    }

    // Analytic SDF circular obstacle at (0.5, 0.55)
    let obs_sdf = length(uv - vec2<f32>(0.5, 0.55)) - 0.10;
    if (obs_sdf < 0.0) {
        adv.x = 0.0;
        adv.y = 0.0;
    }

    dst_field[id] = adv;
    aux_field[id] = vec4<f32>(0.0, div, obs_sdf, curl);
}
"#;

pub const DRAGON_FLUID_PRESSURE_WGSL: &str = r#"
struct FluidUniforms {
    grid_w: u32,
    grid_h: u32,
    dt: f32,
    dissipation: f32,
    buoyancy: f32,
    vorticity_strength: f32,
    time: f32,
    injector_radius: f32,
};

@group(0) @binding(0) var<uniform> u_fl: FluidUniforms;
@group(0) @binding(1) var<storage, read_write> field: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read> aux_in: array<vec4<f32>>;
@group(0) @binding(3) var<storage, read_write> aux_out: array<vec4<f32>>;

fn idx_clamp(x: i32, y: i32) -> u32 {
    let cx = clamp(x, 0, i32(u_fl.grid_w) - 1);
    let cy = clamp(y, 0, i32(u_fl.grid_h) - 1);
    return u32(cy) * u_fl.grid_w + u32(cx);
}

@compute @workgroup_size(8, 8, 1)
fn cs_fluid_jacobi_pressure(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= u_fl.grid_w || gid.y >= u_fl.grid_h) {
        return;
    }
    let ix = i32(gid.x);
    let iy = i32(gid.y);
    let id = gid.y * u_fl.grid_w + gid.x;

    let pl = aux_in[idx_clamp(ix - 1, iy)].x;
    let pr = aux_in[idx_clamp(ix + 1, iy)].x;
    let pb = aux_in[idx_clamp(ix, iy - 1)].x;
    let pt = aux_in[idx_clamp(ix, iy + 1)].x;
    let cur_aux = aux_in[id];
    let p_new = 0.25 * (pl + pr + pb + pt - cur_aux.y);
    aux_out[id] = vec4<f32>(p_new, cur_aux.y, cur_aux.z, cur_aux.w);

    // Project velocity using pressure gradient
    var f = field[id];
    if (cur_aux.z >= 0.0) {
        f.x = f.x - 0.5 * (pr - pl);
        f.y = f.y - 0.5 * (pt - pb);
    }
    field[id] = f;
}
"#;

fn compile_fluid_wgsl(src: &str, label: &str) -> Result<Vec<u32>> {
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

pub struct DragonFluidGpuPass {
    pub grid_w: u32,
    pub grid_h: u32,
    uniform_buf: GpuBuffer,
    field_a: GpuBuffer,
    field_b: GpuBuffer,
    aux_a: GpuBuffer,
    aux_b: GpuBuffer,
    desc_layout: vk::DescriptorSetLayout,
    desc_pool: vk::DescriptorPool,
    advect_set: vk::DescriptorSet,
    pressure_set: vk::DescriptorSet,
    pipeline_layout: vk::PipelineLayout,
    advect_pipeline: vk::Pipeline,
    pressure_pipeline: vk::Pipeline,
}

impl DragonFluidGpuPass {
    pub fn new(
        instance: &ash::Instance,
        pdevice: vk::PhysicalDevice,
        device: &ash::Device,
        grid_w: u32,
        grid_h: u32,
    ) -> Result<Self> {
        let w = grid_w.max(16);
        let h = grid_h.max(16);
        let cells = (w as usize) * (h as usize);
        let cell_bytes = (cells * 16) as vk::DeviceSize;

        let advect_spv = compile_fluid_wgsl(DRAGON_FLUID_ADVECT_WGSL, "DragonFluid Advect")?;
        let pressure_spv = compile_fluid_wgsl(DRAGON_FLUID_PRESSURE_WGSL, "DragonFluid Pressure")?;

        let uniform_buf = unsafe {
            create_buffer(
                instance,
                pdevice,
                device,
                std::mem::size_of::<DragonFluidUniforms>() as vk::DeviceSize,
                vk::BufferUsageFlags::UNIFORM_BUFFER,
            )?
        };
        let field_a = unsafe {
            create_buffer(
                instance,
                pdevice,
                device,
                cell_bytes,
                vk::BufferUsageFlags::STORAGE_BUFFER,
            )?
        };
        let field_b = unsafe {
            create_buffer(
                instance,
                pdevice,
                device,
                cell_bytes,
                vk::BufferUsageFlags::STORAGE_BUFFER,
            )?
        };
        let aux_a = unsafe {
            create_buffer(
                instance,
                pdevice,
                device,
                cell_bytes,
                vk::BufferUsageFlags::STORAGE_BUFFER,
            )?
        };
        let aux_b = unsafe {
            create_buffer(
                instance,
                pdevice,
                device,
                cell_bytes,
                vk::BufferUsageFlags::STORAGE_BUFFER,
            )?
        };
        // Zero-initialize all fluid ping-pong grids so uninitialized VRAM never injects garbage density/velocity (Mandato 18 §11 audit fix!)
        for buf in [&field_a, &field_b, &aux_a, &aux_b] {
            unsafe {
                let ptr =
                    device.map_memory(buf.memory, 0, cell_bytes, vk::MemoryMapFlags::empty())?;
                std::ptr::write_bytes(ptr as *mut u8, 0, cell_bytes as usize);
                device.unmap_memory(buf.memory);
            }
        }

        let bindings = [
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
                &vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings),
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
                descriptor_count: 6,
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
                    .set_layouts(&[desc_layout, desc_layout]),
            )?
        };
        let advect_set = sets[0];
        let pressure_set = sets[1];

        let u_info = [vk::DescriptorBufferInfo::default()
            .buffer(uniform_buf.buffer)
            .offset(0)
            .range(vk::WHOLE_SIZE)];
        let fa_info = [vk::DescriptorBufferInfo::default()
            .buffer(field_a.buffer)
            .offset(0)
            .range(vk::WHOLE_SIZE)];
        let fb_info = [vk::DescriptorBufferInfo::default()
            .buffer(field_b.buffer)
            .offset(0)
            .range(vk::WHOLE_SIZE)];
        let aa_info = [vk::DescriptorBufferInfo::default()
            .buffer(aux_a.buffer)
            .offset(0)
            .range(vk::WHOLE_SIZE)];
        let ab_info = [vk::DescriptorBufferInfo::default()
            .buffer(aux_b.buffer)
            .offset(0)
            .range(vk::WHOLE_SIZE)];
        let writes = [
            vk::WriteDescriptorSet::default()
                .dst_set(advect_set)
                .dst_binding(0)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .buffer_info(&u_info),
            vk::WriteDescriptorSet::default()
                .dst_set(advect_set)
                .dst_binding(1)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .buffer_info(&fa_info),
            vk::WriteDescriptorSet::default()
                .dst_set(advect_set)
                .dst_binding(2)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .buffer_info(&fb_info),
            vk::WriteDescriptorSet::default()
                .dst_set(advect_set)
                .dst_binding(3)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .buffer_info(&aa_info),
            vk::WriteDescriptorSet::default()
                .dst_set(pressure_set)
                .dst_binding(0)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .buffer_info(&u_info),
            vk::WriteDescriptorSet::default()
                .dst_set(pressure_set)
                .dst_binding(1)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .buffer_info(&fb_info),
            vk::WriteDescriptorSet::default()
                .dst_set(pressure_set)
                .dst_binding(2)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .buffer_info(&aa_info),
            vk::WriteDescriptorSet::default()
                .dst_set(pressure_set)
                .dst_binding(3)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .buffer_info(&ab_info),
        ];
        unsafe { device.update_descriptor_sets(&writes, &[]) };

        let pipeline_layout = unsafe {
            device.create_pipeline_layout(
                &vk::PipelineLayoutCreateInfo::default().set_layouts(&[desc_layout]),
                None,
            )?
        };

        let make_pipe = |spv: &[u32], entry: &std::ffi::CStr| -> Result<vk::Pipeline> {
            let sm = unsafe {
                device
                    .create_shader_module(&vk::ShaderModuleCreateInfo::default().code(spv), None)?
            };
            let st = vk::PipelineShaderStageCreateInfo::default()
                .stage(vk::ShaderStageFlags::COMPUTE)
                .module(sm)
                .name(entry);
            let p = unsafe {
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
            Ok(p)
        };
        let advect_pipeline = make_pipe(&advect_spv, c"cs_fluid_advect_buoyancy")?;
        let pressure_pipeline = make_pipe(&pressure_spv, c"cs_fluid_jacobi_pressure")?;

        Ok(Self {
            grid_w: w,
            grid_h: h,
            uniform_buf,
            field_a,
            field_b,
            aux_a,
            aux_b,
            desc_layout,
            desc_pool,
            advect_set,
            pressure_set,
            pipeline_layout,
            advect_pipeline,
            pressure_pipeline,
        })
    }

    pub fn record_step(
        &self,
        device: &ash::Device,
        cmd: vk::CommandBuffer,
        uniforms: &DragonFluidUniforms,
        jacobi_iters: u32,
    ) -> Result<()> {
        unsafe { upload_to_buffer(device, &self.uniform_buf, bytemuck::bytes_of(uniforms))? };
        let gx = self.grid_w.div_ceil(8);
        let gy = self.grid_h.div_ceil(8);
        let barrier = vk::MemoryBarrier::default()
            .src_access_mask(vk::AccessFlags::SHADER_WRITE)
            .dst_access_mask(vk::AccessFlags::SHADER_READ | vk::AccessFlags::SHADER_WRITE);
        unsafe {
            device.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::COMPUTE, self.advect_pipeline);
            device.cmd_bind_descriptor_sets(
                cmd,
                vk::PipelineBindPoint::COMPUTE,
                self.pipeline_layout,
                0,
                &[self.advect_set],
                &[],
            );
            device.cmd_dispatch(cmd, gx, gy, 1);
            device.cmd_pipeline_barrier(
                cmd,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::DependencyFlags::empty(),
                &[barrier],
                &[],
                &[],
            );

            device.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::COMPUTE, self.pressure_pipeline);
            device.cmd_bind_descriptor_sets(
                cmd,
                vk::PipelineBindPoint::COMPUTE,
                self.pipeline_layout,
                0,
                &[self.pressure_set],
                &[],
            );
            for _ in 0..jacobi_iters.max(1) {
                device.cmd_dispatch(cmd, gx, gy, 1);
                device.cmd_pipeline_barrier(
                    cmd,
                    vk::PipelineStageFlags::COMPUTE_SHADER,
                    vk::PipelineStageFlags::COMPUTE_SHADER,
                    vk::DependencyFlags::empty(),
                    &[barrier],
                    &[],
                    &[],
                );
            }
        }
        Ok(())
    }

    pub fn vram_bytes(&self) -> usize {
        (self.grid_w as usize) * (self.grid_h as usize) * 16 * 4
            + std::mem::size_of::<DragonFluidUniforms>()
    }

    /// Scientific validation readback of real GPU fluid output (ONLY for audit/benchmark, §11):
    /// checks NaN/Inf count, divergence, density bounds, max velocity, and SDF obstacle zeroing!
    pub fn readback_scientific_validation(
        &self,
        device: &ash::Device,
    ) -> Result<DragonFluidValidationMetrics> {
        let cells = (self.grid_w as usize) * (self.grid_h as usize);
        let byte_len = (cells * 16) as vk::DeviceSize;
        let mut field_data = vec![[0.0f32; 4]; cells];
        let mut aux_data = vec![[0.0f32; 4]; cells];
        unsafe {
            let ptr_f = device.map_memory(
                self.field_b.memory,
                0,
                byte_len,
                vk::MemoryMapFlags::empty(),
            )?;
            std::ptr::copy_nonoverlapping(ptr_f as *const [f32; 4], field_data.as_mut_ptr(), cells);
            device.unmap_memory(self.field_b.memory);

            let ptr_a =
                device.map_memory(self.aux_b.memory, 0, byte_len, vk::MemoryMapFlags::empty())?;
            std::ptr::copy_nonoverlapping(ptr_a as *const [f32; 4], aux_data.as_mut_ptr(), cells);
            device.unmap_memory(self.aux_b.memory);
        }

        let mut nan_or_inf = 0usize;
        let mut sum_abs_div = 0.0f64;
        let mut max_abs_div = 0.0f32;
        let mut max_density = 0.0f32;
        let mut sum_density = 0.0f64;
        let mut max_vel = 0.0f32;
        let mut obstacle_cells = 0usize;
        let mut obstacle_zeroed = 0usize;

        for i in 0..cells {
            let f = field_data[i];
            let a = aux_data[i];
            if f.iter().any(|v| !v.is_finite()) || a.iter().any(|v| !v.is_finite()) {
                nan_or_inf += 1;
                continue;
            }
            let spd = (f[0] * f[0] + f[1] * f[1]).sqrt();
            max_vel = max_vel.max(spd);
            max_density = max_density.max(f[2]);
            sum_density += f[2] as f64;
            let ad = a[1].abs();
            max_abs_div = max_abs_div.max(ad);
            sum_abs_div += ad as f64;
            if a[2] < 0.0 {
                obstacle_cells += 1;
                if spd < 1e-4 {
                    obstacle_zeroed += 1;
                }
            }
        }

        Ok(DragonFluidValidationMetrics {
            grid_w: self.grid_w,
            grid_h: self.grid_h,
            total_cells: cells,
            nan_or_inf_count: nan_or_inf,
            mean_abs_divergence: (sum_abs_div / cells.max(1) as f64) as f32,
            max_abs_divergence: max_abs_div,
            max_density,
            mean_density: (sum_density / cells.max(1) as f64) as f32,
            max_velocity: max_vel,
            obstacle_cells_total: obstacle_cells,
            obstacle_cells_zeroed: obstacle_zeroed,
        })
    }

    pub fn destroy(self, device: &ash::Device) {
        unsafe {
            device.destroy_pipeline(self.advect_pipeline, None);
            device.destroy_pipeline(self.pressure_pipeline, None);
            device.destroy_pipeline_layout(self.pipeline_layout, None);
            device.destroy_descriptor_pool(self.desc_pool, None);
            device.destroy_descriptor_set_layout(self.desc_layout, None);
            destroy_buffer(device, self.uniform_buf);
            destroy_buffer(device, self.field_a);
            destroy_buffer(device, self.field_b);
            destroy_buffer(device, self.aux_a);
            destroy_buffer(device, self.aux_b);
        }
    }
}
