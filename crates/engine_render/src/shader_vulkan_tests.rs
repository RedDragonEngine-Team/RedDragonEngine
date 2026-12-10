//! Opt-in headless numerical checks for production WGSL helpers.

use crate::shaders::{compile_wgsl_to_spirv, ShaderStage};
use crate::vulkan_helpers::{create_buffer, destroy_buffer, upload_to_buffer};
use crate::vulkan_renderer::GpuBuffer;
use anyhow::{Context, Result};
use ash::vk;
use std::{f64::consts::PI, ffi::CStr};

#[test]
#[ignore = "requires a Vulkan 1.1+ compute device"]
fn shared_material_normal_on_vulkan() -> Result<()> {
    #[repr(C)]
    #[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
    struct Sample {
        dp1: [f32; 4],
        dp2: [f32; 4],
        uv_edges: [f32; 4],
        texel: [f32; 4],
        result: [f32; 4],
    }

    const X: [f32; 4] = [1.0, 0.0, 0.0, 0.0];
    const Y: [f32; 4] = [0.0, 1.0, 0.0, 0.0];
    const NEG_Y: [f32; 4] = [0.0, -1.0, 0.0, 0.0];
    const RGB: [f32; 4] = [0.68, 0.74, 0.90, 0.0];
    const BC5: [f32; 4] = [0.68, 0.74, 0.0, 0.0];
    let cases = [
        ("triangle + RGB", X, Y, [1.0, 0.0, 0.0, 1.0], RGB, [0.36, 0.48, 0.80]),
        ("screen Y-down + BC5", X, NEG_Y, [1.0, 0.0, 0.0, -1.0], BC5, [0.36, 0.48, 0.80]),
        ("mirrored U", X, NEG_Y, [-1.0, 0.0, 0.0, -1.0], RGB, [-0.36, 0.48, 0.80]),
        ("mirrored V", X, Y, [1.0, 0.0, 0.0, -1.0], RGB, [0.36, -0.48, 0.80]),
        (
            "stretched and skewed UV",
            [2.0, 0.0, 0.0, 0.0],
            [5.0, 0.1, 0.0, 0.0],
            [0.5, 0.0, 1.0, 1.0],
            RGB,
            [0.36, 0.48, 0.80],
        ),
        ("degenerate UV", X, Y, [1.0, 0.0, 0.5, 0.0], RGB, [0.0, 0.0, 1.0]),
        ("degenerate geometry", X, X, [1.0, 0.0, 0.0, 1.0], RGB, [0.0, 0.0, 1.0]),
    ];
    let mut samples = cases.map(|(_, dp1, dp2, uv_edges, texel, _)| Sample {
        dp1,
        dp2,
        uv_edges,
        texel,
        result: [f32::NAN; 4],
    });

    let source = concat!(
        include_str!("material_normal.wgsl"),
        r#"
struct NormalSample {
    dp1: vec4<f32>,
    dp2: vec4<f32>,
    uv_edges: vec4<f32>,
    texel: vec4<f32>,
    result: vec4<f32>,
}

@group(0) @binding(0) var<storage, read_write> samples: array<NormalSample>;

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= arrayLength(&samples) { return; }
    let input = samples[id.x];
    let result = perturb_material_normal(
        vec3<f32>(0.0, 0.0, 1.0), decode_material_normal(input.texel.xyz),
        input.dp1.xyz, input.dp2.xyz, input.uv_edges.xy, input.uv_edges.zw,
    );
    samples[id.x].result = vec4<f32>(result, 0.0);
}
"#
    );
    run_storage_compute(source, &mut samples)?;
    for (sample, (name, _, _, _, _, expected)) in samples.iter().zip(cases) {
        println!("{name}: {:?} (expected {expected:?})", &sample.result[..3]);
        for (&value, expected) in sample.result.iter().zip(expected) {
            assert!((value - expected).abs() <= 1e-5, "{name}: {value} vs {expected}");
        }
    }
    Ok(())
}

#[test]
#[ignore = "requires a Vulkan 1.1+ compute device"]
fn shared_d_ggx_on_vulkan() -> Result<()> {
    const PEAK_ROUGHNESSES: [f32; 8] = [0.0, 0.02, 0.045, 0.05, 0.08, 0.25, 0.5, 1.0];
    const INTEGRAL_ROUGHNESSES: [f32; 3] = [0.0, 0.25, 1.0];
    const STEPS: usize = 4096;
    const CLAMP_INPUTS: [[f32; 3]; 6] = [
        [1.001, 0.08, f32::NAN], [1.0, 0.08, f32::NAN],
        [-0.1, 0.5, f32::NAN], [0.0, 0.5, f32::NAN],
        [0.5, 1.2, f32::NAN], [0.5, 1.0, f32::NAN],
    ];

    let mut samples: Vec<[f32; 3]> = PEAK_ROUGHNESSES
        .into_iter()
        .map(|roughness| [1.0, roughness, f32::NAN])
        .collect();
    // With t = NdotH^2 the projected integral is pi * integral D(sqrt(t)) dt.
    // Use t = 1 - u^4 to resolve the narrow lobe at the roughness floor.
    let quadrature: Vec<_> = (0..STEPS)
        .map(|i| {
            let u = (i as f64 + 0.5) / STEPS as f64;
            let ndh = (1.0 - u.powi(4)).sqrt() as f32;
            let weight = PI * 4.0 * u.powi(3) / STEPS as f64;
            (ndh, weight)
        })
        .collect();
    for roughness in INTEGRAL_ROUGHNESSES {
        samples.extend(
            quadrature
                .iter()
                .map(|&(ndh, _)| [ndh, roughness, f32::NAN]),
        );
    }
    samples.extend(CLAMP_INPUTS);

    evaluate_on_vulkan(&mut samples)?;

    let (peaks, remaining) = samples.split_at(PEAK_ROUGHNESSES.len());
    let (integrals, clamp_pairs) = remaining.split_at(STEPS * INTEGRAL_ROUGHNESSES.len());
    for pair in clamp_pairs.chunks_exact(2) {
        assert!(pair[0][2].is_finite());
        assert_eq!(pair[0][2], pair[1][2], "GGX inputs must be clamped: {pair:?}");
    }
    for &[_, roughness, measured] in peaks {
        let alpha = f64::from(roughness).powi(2).max(0.002025);
        let expected = 1.0 / (PI * alpha * alpha);
        let relative_error = (f64::from(measured) / expected - 1.0).abs();
        println!("d_ggx peak r={roughness:.3}: Vulkan={measured:.6}, analytic={expected:.6}, relative error={relative_error:.3e}");
        assert!(
            relative_error < 1e-4,
            "incorrect d_ggx peak at r={roughness}"
        );
    }
    for (roughness, samples) in INTEGRAL_ROUGHNESSES
        .into_iter()
        .zip(integrals.chunks_exact(STEPS))
    {
        let integral: f64 = samples
            .iter()
            .zip(&quadrature)
            .map(|(sample, &(_, weight))| f64::from(sample[2]) * weight)
            .sum();
        println!("d_ggx projected integral r={roughness:.3}: Vulkan={integral:.8}, analytic=1");
        assert!(
            (integral - 1.0).abs() < 0.002,
            "d_ggx is not normalized at r={roughness}"
        );
    }
    Ok(())
}

fn evaluate_on_vulkan(samples: &mut [[f32; 3]]) -> Result<()> {
    let source = concat!(
        "const PI: f32 = 3.14159265359;\n",
        include_str!("material_brdf.wgsl"),
        r#"
struct Sample {
    ndh: f32,
    roughness: f32,
    value: f32,
}
@group(0) @binding(0) var<storage, read_write> samples: array<Sample>;
@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x < arrayLength(&samples) {
        samples[id.x].value = d_ggx(samples[id.x].ndh, samples[id.x].roughness);
    }
}
"#,
    );
    run_storage_compute(source, samples)
}

pub(crate) fn run_storage_compute<T: bytemuck::Pod>(source: &str, samples: &mut [T]) -> Result<()> {
    let spv = compile_wgsl_to_spirv(source, "main", ShaderStage::Compute)?;

    unsafe {
        let entry = ash::Entry::load().context("load Vulkan for the numerical check")?;
        let app = vk::ApplicationInfo::default().api_version(vk::API_VERSION_1_1);
        let instance = entry.create_instance(
            &vk::InstanceCreateInfo::default().application_info(&app),
            None,
        )?;
        let result = dispatch(&instance, &spv, samples);
        instance.destroy_instance(None);
        result
    }
}

unsafe fn dispatch<T: bytemuck::Pod>(instance: &ash::Instance, spv: &[u32], samples: &mut [T]) -> Result<()> {
    let (pd, props, family) = instance
        .enumerate_physical_devices()?
        .into_iter()
        .filter_map(|pd| {
            let props = instance.get_physical_device_properties(pd);
            if props.api_version < vk::API_VERSION_1_1 {
                return None;
            }
            let family = instance
                .get_physical_device_queue_family_properties(pd)
                .iter()
                .position(|q| {
                    q.queue_count > 0 && q.queue_flags.contains(vk::QueueFlags::COMPUTE)
                })?;
            Some((pd, props, family as u32))
        })
        .max_by_key(|(_, props, _)| match props.device_type {
            vk::PhysicalDeviceType::DISCRETE_GPU => 2,
            vk::PhysicalDeviceType::CPU => 0,
            _ => 1,
        })
        .context("no Vulkan 1.1+ compute device for the numerical check")?;
    println!(
        "numerical check Vulkan device: {} ({:?})",
        CStr::from_ptr(props.device_name.as_ptr()).to_string_lossy(),
        props.device_type
    );

    let queues = [vk::DeviceQueueCreateInfo::default()
        .queue_family_index(family)
        .queue_priorities(&[1.0])];
    let device = instance.create_device(
        pd,
        &vk::DeviceCreateInfo::default().queue_create_infos(&queues),
        None,
    )?;
    let queue = device.get_device_queue(family, 0);

    let mut buffer: Option<GpuBuffer> = None;
    let mut set_layout = vk::DescriptorSetLayout::null();
    let mut descriptor_pool = vk::DescriptorPool::null();
    let mut pipeline_layout = vk::PipelineLayout::null();
    let mut shader = vk::ShaderModule::null();
    let mut pipeline = vk::Pipeline::null();
    let mut command_pool = vk::CommandPool::null();
    let result = (|| -> Result<()> {
        let size = std::mem::size_of_val(samples) as vk::DeviceSize;
        let storage = buffer.insert(create_buffer(
            instance,
            pd,
            &device,
            size,
            vk::BufferUsageFlags::STORAGE_BUFFER,
        )?);
        upload_to_buffer(&device, storage, bytemuck::cast_slice(samples))?;

        let bindings = [vk::DescriptorSetLayoutBinding::default()
            .binding(0)
            .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
            .descriptor_count(1)
            .stage_flags(vk::ShaderStageFlags::COMPUTE)];
        set_layout = device.create_descriptor_set_layout(
            &vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings),
            None,
        )?;
        let layouts = [set_layout];
        let pool_sizes = [vk::DescriptorPoolSize::default()
            .ty(vk::DescriptorType::STORAGE_BUFFER)
            .descriptor_count(1)];
        descriptor_pool = device.create_descriptor_pool(
            &vk::DescriptorPoolCreateInfo::default()
                .max_sets(1)
                .pool_sizes(&pool_sizes),
            None,
        )?;
        let set = device.allocate_descriptor_sets(
            &vk::DescriptorSetAllocateInfo::default()
                .descriptor_pool(descriptor_pool)
                .set_layouts(&layouts),
        )?[0];
        let info = [vk::DescriptorBufferInfo::default()
            .buffer(storage.buffer)
            .range(size)];
        device.update_descriptor_sets(
            &[vk::WriteDescriptorSet::default()
                .dst_set(set)
                .dst_binding(0)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .buffer_info(&info)],
            &[],
        );

        pipeline_layout = device.create_pipeline_layout(
            &vk::PipelineLayoutCreateInfo::default().set_layouts(&layouts),
            None,
        )?;
        shader =
            device.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(spv), None)?;
        let stage = vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::COMPUTE)
            .module(shader)
            .name(c"main");
        let create_info = vk::ComputePipelineCreateInfo::default()
            .stage(stage)
            .layout(pipeline_layout);
        pipeline = device
            .create_compute_pipelines(vk::PipelineCache::null(), &[create_info], None)
            .map_err(|(partial, error)| {
                for handle in partial {
                    device.destroy_pipeline(handle, None);
                }
                error
            })?[0];

        command_pool = device.create_command_pool(
            &vk::CommandPoolCreateInfo::default().queue_family_index(family),
            None,
        )?;
        let commands = device.allocate_command_buffers(
            &vk::CommandBufferAllocateInfo::default()
                .command_pool(command_pool)
                .level(vk::CommandBufferLevel::PRIMARY)
                .command_buffer_count(1),
        )?;
        let cmd = commands[0];
        device.begin_command_buffer(
            cmd,
            &vk::CommandBufferBeginInfo::default()
                .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
        )?;
        device.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::COMPUTE, pipeline);
        device.cmd_bind_descriptor_sets(
            cmd,
            vk::PipelineBindPoint::COMPUTE,
            pipeline_layout,
            0,
            &[set],
            &[],
        );
        device.cmd_dispatch(cmd, (samples.len() as u32).div_ceil(64), 1, 1);
        let barrier = vk::MemoryBarrier::default()
            .src_access_mask(vk::AccessFlags::SHADER_WRITE)
            .dst_access_mask(vk::AccessFlags::HOST_READ);
        device.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::COMPUTE_SHADER,
            vk::PipelineStageFlags::HOST,
            vk::DependencyFlags::empty(),
            &[barrier],
            &[],
            &[],
        );
        device.end_command_buffer(cmd)?;
        device.queue_submit(
            queue,
            &[vk::SubmitInfo::default().command_buffers(&commands)],
            vk::Fence::null(),
        )?;
        device.queue_wait_idle(queue)?;

        let mapped = device.map_memory(storage.memory, 0, size, vk::MemoryMapFlags::empty())?;
        std::ptr::copy_nonoverlapping(
            mapped.cast::<T>(),
            samples.as_mut_ptr(),
            samples.len(),
        );
        device.unmap_memory(storage.memory);
        Ok(())
    })();

    device.destroy_command_pool(command_pool, None);
    device.destroy_pipeline(pipeline, None);
    device.destroy_shader_module(shader, None);
    device.destroy_pipeline_layout(pipeline_layout, None);
    device.destroy_descriptor_pool(descriptor_pool, None);
    device.destroy_descriptor_set_layout(set_layout, None);
    if let Some(buffer) = buffer {
        destroy_buffer(&device, buffer);
    }
    device.destroy_device(None);
    result
}
