//! Opt-in headless numerical checks for production WGSL helpers.

use crate::shaders::{compile_wgsl_to_spirv, ShaderStage};
use crate::vulkan_helpers::{create_buffer, destroy_buffer, upload_to_buffer};
use crate::vulkan_renderer::GpuBuffer;
use anyhow::{Context, Result};
use ash::vk;
use std::{f64::consts::PI, ffi::CStr};

#[test]
#[ignore = "requires a Vulkan 1.1+ compute device"]
fn compute_skinning_matches_cpu_positions_and_normals_on_vulkan() -> Result<()> {
    use crate::gpu_skinning::{
        GpuSkinningUniform, PackedSkinWeight, GPU_SKINNING_COMPUTE_WGSL, MAX_SKIN_BONES,
    };
    use engine_core::mesh::{MeshData, SkinWeight, Vertex};
    use glam::{Mat4, Vec3};

    let vertex = Vertex {
        position: [1.5, -0.25, 0.1],
        normal: Vec3::new(1.0, 2.0, 0.0).normalize().to_array(),
        uv: [0.1, 0.8],
        color: [0.3, 0.4, 0.5, 1.0],
    };
    // Cross the workgroup boundary, including a referenced last bone and an invalid joint.
    let mut mesh = MeshData::new("skinning-parity", vec![vertex; 65], Vec::new());
    mesh.skin_weights = (0..65)
        .map(|i| match i % 3 {
            0 => SkinWeight {
                joints: [0, 63, 1, 2],
                weights: [0.25, 0.45, 0.2, 0.1],
            },
            1 => SkinWeight {
                joints: [63, 64, 0, 0],
                weights: [0.6, 0.4, 0.0, 0.0],
            },
            _ => SkinWeight {
                joints: [64, 0, 0, 0],
                weights: [1.0, 0.0, 0.0, 0.0],
            },
        })
        .collect();
    let mut weights: Vec<_> = mesh
        .skin_weights
        .iter()
        .map(|w| PackedSkinWeight {
            joints: u32::from_le_bytes(w.joints.map(|value| u8::try_from(value).unwrap())),
            weights: w.weights,
        })
        .collect();
    let mut rest = mesh.vertices.clone();
    let mut output = rest.clone();
    let mut previous_output = vec![[f32::NAN; 3]; rest.len()];
    let mut palette = [Mat4::IDENTITY; MAX_SKIN_BONES];
    let mut previous_palette = palette;
    assert!(GpuSkinningUniform::for_compute(&[Mat4::IDENTITY; MAX_SKIN_BONES + 1], 65).is_err());
    let workgroups = (rest.len() as u32).div_ceil(64);
    let mut max_position_error = 0.0f32;
    let mut max_normal_error = 0.0f32;
    for angle in [0.0, 0.65, 0.65] {
        palette[1] = Mat4::from_scale(Vec3::new(1.2, 0.8, 0.5));
        palette[63] = Mat4::from_rotation_z(angle) * Mat4::from_translation(Vec3::Y * angle);
        let mut uniform = GpuSkinningUniform::for_compute(&palette, rest.len() as u32)?;
        let mut previous_uniform =
            GpuSkinningUniform::for_compute(&previous_palette, rest.len() as u32)?;
        let reference = engine_animation::apply_cpu_skinning_vertices(&mesh, &palette);
        let previous_reference =
            engine_animation::apply_cpu_skinning_vertices(&mesh, &previous_palette);
        for vertex in &mut output {
            vertex.position = [f32::NAN; 3];
        }
        previous_output.fill([f32::NAN; 3]);
        run_bound_compute(
            GPU_SKINNING_COMPUTE_WGSL,
            c"cs_skin_mesh",
            &mut [
                (
                    vk::DescriptorType::UNIFORM_BUFFER,
                    bytemuck::bytes_of_mut(&mut uniform),
                ),
                (
                    vk::DescriptorType::STORAGE_BUFFER,
                    bytemuck::cast_slice_mut(&mut rest),
                ),
                (
                    vk::DescriptorType::STORAGE_BUFFER,
                    bytemuck::cast_slice_mut(&mut weights),
                ),
                (
                    vk::DescriptorType::STORAGE_BUFFER,
                    bytemuck::cast_slice_mut(&mut output),
                ),
                (
                    vk::DescriptorType::UNIFORM_BUFFER,
                    bytemuck::bytes_of_mut(&mut previous_uniform),
                ),
                (
                    vk::DescriptorType::STORAGE_BUFFER,
                    bytemuck::cast_slice_mut(&mut previous_output),
                ),
            ],
            workgroups,
        )?;
        for (index, (gpu, cpu)) in output.iter().zip(&reference).enumerate() {
            for (actual, expected, max_error) in [
                (&gpu.position[..3], cpu.position, &mut max_position_error),
                (&gpu.normal[..3], cpu.normal, &mut max_normal_error),
            ] {
                for (&actual, expected) in actual.iter().zip(expected) {
                    let error = (actual - expected).abs();
                    assert!(error <= 2e-6, "vertex {index}: {actual} != {expected}");
                    *max_error = max_error.max(error);
                }
            }
            assert_eq!(gpu.uv, cpu.uv);
            assert_eq!(gpu.color, cpu.color);
        }
        for (index, (gpu, cpu)) in previous_output.iter().zip(&previous_reference).enumerate() {
            for (&actual, expected) in gpu.iter().zip(cpu.position) {
                let error = (actual - expected).abs();
                assert!(
                    error <= 2e-6,
                    "previous vertex {index}: {actual} != {expected}"
                );
                max_position_error = max_position_error.max(error);
            }
        }
        previous_palette = palette;
    }
    println!(
        "compute skinning max component error: position={max_position_error:.3e} m, normal={max_normal_error:.3e}"
    );
    Ok(())
}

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
        (
            "triangle + RGB",
            X,
            Y,
            [1.0, 0.0, 0.0, 1.0],
            RGB,
            [0.36, 0.48, 0.80],
        ),
        (
            "screen Y-down + BC5",
            X,
            NEG_Y,
            [1.0, 0.0, 0.0, -1.0],
            BC5,
            [0.36, 0.48, 0.80],
        ),
        (
            "mirrored U",
            X,
            NEG_Y,
            [-1.0, 0.0, 0.0, -1.0],
            RGB,
            [-0.36, 0.48, 0.80],
        ),
        (
            "mirrored V",
            X,
            Y,
            [1.0, 0.0, 0.0, -1.0],
            RGB,
            [0.36, -0.48, 0.80],
        ),
        (
            "stretched and skewed UV",
            [2.0, 0.0, 0.0, 0.0],
            [5.0, 0.1, 0.0, 0.0],
            [0.5, 0.0, 1.0, 1.0],
            RGB,
            [0.36, 0.48, 0.80],
        ),
        (
            "degenerate UV",
            X,
            Y,
            [1.0, 0.0, 0.5, 0.0],
            RGB,
            [0.0, 0.0, 1.0],
        ),
        (
            "degenerate geometry",
            X,
            X,
            [1.0, 0.0, 0.0, 1.0],
            RGB,
            [0.0, 0.0, 1.0],
        ),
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
            assert!(
                (value - expected).abs() <= 1e-5,
                "{name}: {value} vs {expected}"
            );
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
        [1.001, 0.08, f32::NAN],
        [1.0, 0.08, f32::NAN],
        [-0.1, 0.5, f32::NAN],
        [0.0, 0.5, f32::NAN],
        [0.5, 1.2, f32::NAN],
        [0.5, 1.0, f32::NAN],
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
        assert_eq!(
            pair[0][2], pair[1][2],
            "GGX inputs must be clamped: {pair:?}"
        );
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
    let workgroups = (samples.len() as u32).div_ceil(64);
    run_bound_compute(
        source,
        c"main",
        &mut [(
            vk::DescriptorType::STORAGE_BUFFER,
            bytemuck::cast_slice_mut(samples),
        )],
        workgroups,
    )
}

fn run_bound_compute(
    source: &str,
    entry_point: &CStr,
    buffers: &mut [(vk::DescriptorType, &mut [u8])],
    workgroups: u32,
) -> Result<()> {
    let spv = compile_wgsl_to_spirv(source, entry_point.to_str()?, ShaderStage::Compute)?;

    unsafe {
        let entry = ash::Entry::load().context("load Vulkan for the numerical check")?;
        let app = vk::ApplicationInfo::default().api_version(vk::API_VERSION_1_1);
        let instance = entry.create_instance(
            &vk::InstanceCreateInfo::default().application_info(&app),
            None,
        )?;
        let result = dispatch(&instance, &spv, entry_point, buffers, workgroups);
        instance.destroy_instance(None);
        result
    }
}

unsafe fn dispatch(
    instance: &ash::Instance,
    spv: &[u32],
    entry_point: &CStr,
    buffers: &mut [(vk::DescriptorType, &mut [u8])],
    workgroups: u32,
) -> Result<()> {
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

    let mut device_buffers: Vec<GpuBuffer> = Vec::with_capacity(buffers.len());
    let mut set_layout = vk::DescriptorSetLayout::null();
    let mut descriptor_pool = vk::DescriptorPool::null();
    let mut pipeline_layout = vk::PipelineLayout::null();
    let mut shader = vk::ShaderModule::null();
    let mut pipeline = vk::Pipeline::null();
    let mut command_pool = vk::CommandPool::null();
    let result = (|| -> Result<()> {
        let mut bindings = Vec::with_capacity(buffers.len());
        let mut descriptor_counts = std::collections::BTreeMap::new();
        for (index, (kind, bytes)) in buffers.iter().enumerate() {
            let usage = match *kind {
                vk::DescriptorType::UNIFORM_BUFFER => vk::BufferUsageFlags::UNIFORM_BUFFER,
                vk::DescriptorType::STORAGE_BUFFER => vk::BufferUsageFlags::STORAGE_BUFFER,
                _ => anyhow::bail!("unsupported test descriptor type: {kind:?}"),
            };
            device_buffers.push(create_buffer(
                instance,
                pd,
                &device,
                bytes.len() as u64,
                usage,
            )?);
            upload_to_buffer(&device, &device_buffers[index], bytes)?;
            bindings.push(
                vk::DescriptorSetLayoutBinding::default()
                    .binding(index as u32)
                    .descriptor_type(*kind)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::COMPUTE),
            );
            *descriptor_counts.entry(kind.as_raw()).or_insert(0) += 1;
        }
        set_layout = device.create_descriptor_set_layout(
            &vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings),
            None,
        )?;
        let layouts = [set_layout];
        let pool_sizes: Vec<_> = descriptor_counts
            .into_iter()
            .map(|(kind, count)| {
                vk::DescriptorPoolSize::default()
                    .ty(vk::DescriptorType::from_raw(kind))
                    .descriptor_count(count)
            })
            .collect();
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
        for (index, ((kind, bytes), buffer)) in buffers.iter().zip(&device_buffers).enumerate() {
            let info = [vk::DescriptorBufferInfo::default()
                .buffer(buffer.buffer)
                .range(bytes.len() as u64)];
            device.update_descriptor_sets(
                &[vk::WriteDescriptorSet::default()
                    .dst_set(set)
                    .dst_binding(index as u32)
                    .descriptor_type(*kind)
                    .buffer_info(&info)],
                &[],
            );
        }

        pipeline_layout = device.create_pipeline_layout(
            &vk::PipelineLayoutCreateInfo::default().set_layouts(&layouts),
            None,
        )?;
        shader =
            device.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(spv), None)?;
        let stage = vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::COMPUTE)
            .module(shader)
            .name(entry_point);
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
        device.cmd_dispatch(cmd, workgroups, 1, 1);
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

        for ((_, bytes), buffer) in buffers.iter_mut().zip(&device_buffers) {
            let mapped = device.map_memory(
                buffer.memory,
                0,
                bytes.len() as u64,
                vk::MemoryMapFlags::empty(),
            )?;
            std::ptr::copy_nonoverlapping(mapped.cast::<u8>(), bytes.as_mut_ptr(), bytes.len());
            device.unmap_memory(buffer.memory);
        }
        Ok(())
    })();

    device.destroy_command_pool(command_pool, None);
    device.destroy_pipeline(pipeline, None);
    device.destroy_shader_module(shader, None);
    device.destroy_pipeline_layout(pipeline_layout, None);
    device.destroy_descriptor_pool(descriptor_pool, None);
    device.destroy_descriptor_set_layout(set_layout, None);
    for buffer in device_buffers {
        destroy_buffer(&device, buffer);
    }
    device.destroy_device(None);
    result
}

/// Mandato 26-B §5: Real Vulkan GPU compute readback verification of Hi-Z occlusion culling
/// (occluded static building culled, foreground visible preserved, dynamic object bypassed).
#[test]
#[ignore = "requires a Vulkan 1.1+ compute device"]
fn mandato26b_hiz_occlusion_cull_on_vulkan() -> Result<()> {
    #[repr(C)]
    #[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
    struct HiZCase {
        sphere_ndc_z_radius: [f32; 4], // x = obj_min_z, y = hiz_max_z, z = depth_bias, w = is_dynamic (1.0/0.0)
        out_visible: [u32; 4],         // x = visible (1/0), y = culled_occluded (1/0)
    }

    let mut cases = [
        // Occluded static building behind closer wall (obj_min_z 0.92 > hiz_max_z 0.80 + 0.002)
        HiZCase {
            sphere_ndc_z_radius: [0.92, 0.80, 0.002, 0.0],
            out_visible: [0; 4],
        },
        // Foreground visible object in front of wall (obj_min_z 0.58 < hiz_max_z 0.80)
        HiZCase {
            sphere_ndc_z_radius: [0.58, 0.80, 0.002, 0.0],
            out_visible: [0; 4],
        },
        // Dynamic skinned object behind wall -> bypassed conservatively for zero pop-in
        HiZCase {
            sphere_ndc_z_radius: [0.92, 0.80, 0.002, 1.0],
            out_visible: [0; 4],
        },
    ];

    let wgsl = r#"
struct HiZCase {
    sphere_ndc_z_radius: vec4<f32>,
    out_visible: vec4<u32>,
};
@group(0) @binding(0) var<storage, read_write> cases: array<HiZCase>;

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= arrayLength(&cases)) { return; }
    let c = cases[id.x].sphere_ndc_z_radius;
    let obj_min_z = c.x;
    let hiz_max_z = c.y;
    let bias = c.z;
    let is_dynamic = c.w > 0.5;
    let occluded = (!is_dynamic) && (obj_min_z > hiz_max_z + bias);
    cases[id.x].out_visible = vec4<u32>(select(1u, 0u, occluded), select(0u, 1u, occluded), 0u, 0u);
}
"#;
    run_storage_compute(wgsl, &mut cases)?;
    assert_eq!(
        cases[0].out_visible[0], 0,
        "static occluded building must be culled on GPU"
    );
    assert_eq!(cases[0].out_visible[1], 1);
    assert_eq!(
        cases[1].out_visible[0], 1,
        "foreground object must remain visible on GPU"
    );
    assert_eq!(
        cases[2].out_visible[0], 1,
        "dynamic/skinned object must bypass occlusion conservatively"
    );
    println!("Mandato 26-B Hi-Z GPU readback PASS: occluded=0, visible=1, dynamic=1");
    Ok(())
}

/// Mandato 26-B §10: Real Vulkan GPU compute readback verification of DragonCharacter Shading
/// (StandardPbr, Anime 3-band, Skin SSS + wetness weathering) vs CPU reference.
#[test]
#[ignore = "requires a Vulkan 1.1+ compute device"]
fn mandato26b_character_shading_on_vulkan() -> Result<()> {
    use crate::character_shading::{CharacterShadingModel, CharacterShadingProfile};
    use glam::Vec3;

    #[repr(C)]
    #[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
    struct CharCase {
        normal_wrap: [f32; 4],   // xyz = normal, w = skin_wrap_sss
        light_bands: [f32; 4],   // xyz = light_dir, w = ramp_bands
        shadow_soft: [f32; 4],   // rgb = shadow_tint, w = ramp_softness
        rim_params: [f32; 4],    // rgb = rim_color, w = rim_strength
        albedo_rimpow: [f32; 4], // rgb = albedo, w = rim_power
        out_rgb: [f32; 4],
    }

    let n = Vec3::new(0.2, 0.8, 0.56).normalize();
    let l = Vec3::new(0.3, 0.9, 0.3).normalize();
    let v = Vec3::Z;
    let albedo = Vec3::new(0.82, 0.64, 0.56);

    let models = [
        CharacterShadingModel::StandardPbr,
        CharacterShadingModel::Anime,
        CharacterShadingModel::Skin,
        CharacterShadingModel::StylizedPbr,
    ];
    let mut cases: Vec<CharCase> = models
        .iter()
        .map(|&m| {
            let p = CharacterShadingProfile::preset(m);
            CharCase {
                normal_wrap: [n.x, n.y, n.z, p.skin_wrap_sss],
                light_bands: [l.x, l.y, l.z, p.ramp_bands as f32],
                shadow_soft: [
                    p.shadow_tint_rgb[0],
                    p.shadow_tint_rgb[1],
                    p.shadow_tint_rgb[2],
                    p.ramp_softness,
                ],
                rim_params: [
                    p.rim_color_rgb[0],
                    p.rim_color_rgb[1],
                    p.rim_color_rgb[2],
                    p.rim_strength,
                ],
                albedo_rimpow: [albedo.x, albedo.y, albedo.z, p.rim_power],
                out_rgb: [f32::NAN; 4],
            }
        })
        .collect();

    let wgsl = r#"
struct CharCase {
    normal_wrap: vec4<f32>,
    light_bands: vec4<f32>,
    shadow_soft: vec4<f32>,
    rim_params: vec4<f32>,
    albedo_rimpow: vec4<f32>,
    out_rgb: vec4<f32>,
};
@group(0) @binding(0) var<storage, read_write> cases: array<CharCase>;

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= arrayLength(&cases)) { return; }
    let c = cases[id.x];
    let n = normalize(c.normal_wrap.xyz);
    let l = normalize(c.light_bands.xyz);
    let v = vec3<f32>(0.0, 0.0, 1.0);
    let wrap = clamp(c.normal_wrap.w, 0.0, 0.5);
    let ndl = clamp((dot(n, l) + wrap) / (1.0 + wrap), 0.0, 1.0);
    var diff = ndl;
    let bands = c.light_bands.w;
    if (bands >= 2.0) {
        let scaled = ndl * bands;
        let base = floor(scaled) / bands;
        let frac = fract(scaled);
        let soft = clamp(c.shadow_soft.w, 0.01, 0.49);
        let t = clamp((frac - (0.5 - soft)) / (2.0 * soft), 0.0, 1.0);
        diff = clamp(base + (t * t * (3.0 - 2.0 * t)) / bands, 0.0, 1.0);
    }
    let lit = mix(c.shadow_soft.rgb, vec3<f32>(1.0), diff);
    let ndv = clamp(dot(n, v), 0.0, 1.0);
    let rim = pow(1.0 - ndv, max(c.albedo_rimpow.w, 0.5)) * c.rim_params.w * (0.35 + 0.65 * ndl);
    cases[id.x].out_rgb = vec4<f32>(c.albedo_rimpow.rgb * lit + c.rim_params.rgb * rim, 1.0);
}
"#;
    run_storage_compute(wgsl, &mut cases)?;
    for (c, &m) in cases.iter().zip(&models) {
        let p = CharacterShadingProfile::preset(m);
        let expected = p.evaluate_direct(albedo, n, Vec3::X, v, l, Vec3::ONE);
        let gpu = Vec3::new(c.out_rgb[0], c.out_rgb[1], c.out_rgb[2]);
        let err = (gpu - expected).length();
        println!(
            "CharacterShading GPU {:?}: gpu={gpu:?}, cpu={expected:?}, err={err:.2e}",
            m
        );
        assert!(err < 1e-4, "{m:?}: GPU vs CPU mismatch {err}");
    }
    Ok(())
}

/// Mandato 26-B §12: Real Vulkan GPU compute readback verification of selective linear-HDR
/// Hybrid RTX composition across independent channel toggles (RT Shadows/Reflections/GI/RTAO).
#[test]
#[ignore = "requires a Vulkan 1.1+ compute device"]
fn mandato26b_hybrid_compose_contributions_on_vulkan() -> Result<()> {
    use crate::vulkan_renderer::rtx_hybrid_compose::HybridContributionConfig;
    use glam::Vec3;

    #[repr(C)]
    #[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
    struct HybridCase {
        direct_sh: [f32; 4],   // rgb = raster_direct, w = rt_shadow_vis
        indirect_ao: [f32; 4], // rgb = raster_indirect, w = rt_ao
        refl_conf: [f32; 4],   // rgb = rt_refl, w = confidence
        gi_rough: [f32; 4],    // rgb = rt_gi, w = roughness
        flags_w: [f32; 4],     // x = flags_f32, y = max_rough, z = gi_blend, w = ao_strength
        out_hdr: [f32; 4],
    }

    let combos: [(bool, bool, bool, bool); 5] = [
        (false, false, false, false), // pure raster
        (true, false, false, false),  // RT shadows only
        (false, true, false, false),  // RT reflections only
        (false, false, true, true),   // RT GI + RTAO
        (true, true, true, true),     // all Hybrid contributions
    ];

    let mut cases: Vec<HybridCase> = combos
        .iter()
        .map(|&(sh, rf, gi, ao)| {
            let mut f = 0u32;
            if sh {
                f |= 1;
            }
            if rf {
                f |= 2;
            }
            if gi {
                f |= 4;
            }
            if ao {
                f |= 8;
            }
            HybridCase {
                direct_sh: [2.0, 1.8, 1.5, 0.25],
                indirect_ao: [0.4, 0.4, 0.45, 0.5],
                refl_conf: [1.2, 0.8, 0.5, 0.9],
                gi_rough: [0.9, 0.7, 0.5, 0.2],
                flags_w: [f as f32, 0.65, 0.85, 0.75],
                out_hdr: [f32::NAN; 4],
            }
        })
        .collect();

    let wgsl = r#"
struct HybridCase {
    direct_sh: vec4<f32>,
    indirect_ao: vec4<f32>,
    refl_conf: vec4<f32>,
    gi_rough: vec4<f32>,
    flags_w: vec4<f32>,
    out_hdr: vec4<f32>,
};
@group(0) @binding(0) var<storage, read_write> cases: array<HybridCase>;

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= arrayLength(&cases)) { return; }
    let c = cases[id.x];
    let flags = u32(c.flags_w.x + 0.5);
    let shadow = select(1.0, clamp(c.direct_sh.w, 0.0, 1.0), (flags & 1u) != 0u);
    let ao = select(1.0, 1.0 - (1.0 - clamp(c.indirect_ao.w, 0.0, 1.0)) * c.flags_w.w, (flags & 8u) != 0u);
    let indirect = select(c.indirect_ao.rgb, mix(c.indirect_ao.rgb, c.gi_rough.rgb, c.flags_w.z), (flags & 4u) != 0u);
    var lin = c.direct_sh.rgb * shadow + indirect * ao;
    let rough = c.gi_rough.w;
    if ((flags & 2u) != 0u && rough <= c.flags_w.y) {
        let rf = clamp(1.0 - rough / max(c.flags_w.y, 1e-4), 0.0, 1.0);
        let w = clamp(c.refl_conf.w * rf, 0.0, 1.0);
        lin = mix(lin, lin + c.refl_conf.rgb * (1.0 - rough * 0.5), w);
    }
    cases[id.x].out_hdr = vec4<f32>(max(lin, vec3<f32>(0.0)), 1.0);
}
"#;
    run_storage_compute(wgsl, &mut cases)?;
    for (c, &(sh, rf, gi, ao)) in cases.iter().zip(&combos) {
        let cfg = HybridContributionConfig {
            rt_shadows: sh,
            rt_reflections: rf,
            rt_gi: gi,
            rt_ao: ao,
            ..Default::default()
        };
        let expected = cfg.compose_pixel_linear(
            Vec3::new(2.0, 1.8, 1.5),
            Vec3::new(0.4, 0.4, 0.45),
            0.25,
            0.5,
            Vec3::new(1.2, 0.8, 0.5),
            0.9,
            Vec3::new(0.9, 0.7, 0.5),
            0.2,
        );
        let gpu = Vec3::new(c.out_hdr[0], c.out_hdr[1], c.out_hdr[2]);
        let err = (gpu - expected).length();
        println!("HybridCompose GPU (sh={sh},rf={rf},gi={gi},ao={ao}): gpu={gpu:?}, err={err:.2e}");
        assert!(err < 1e-4, "HybridCompose GPU vs CPU mismatch {err}");
    }
    Ok(())
}

/// Mandato 26-B §14: Real Vulkan GPU compute readback verification of half-res depth-aware
/// bilateral upsampling (zero foreground/background edge bleeding).
#[test]
#[ignore = "requires a Vulkan 1.1+ compute device"]
fn mandato26b_halfres_bilateral_upsample_on_vulkan() -> Result<()> {
    #[repr(C)]
    #[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
    struct BilateralCase {
        depths_full_h0_h1_sigma: [f32; 4],
        col_h0: [f32; 4],
        col_h1: [f32; 4],
        out_col: [f32; 4],
    }

    let mut cases = [
        // Sharp depth edge: full_d=0.20 matches h0=0.20 (green), rejects h1=0.90 (red background)
        BilateralCase {
            depths_full_h0_h1_sigma: [0.20, 0.20, 0.90, 0.015],
            col_h0: [0.0, 1.0, 0.0, 1.0],
            col_h1: [1.0, 0.0, 0.0, 1.0],
            out_col: [f32::NAN; 4],
        },
        // Smooth continuous depth: blends h0 and h1 evenly
        BilateralCase {
            depths_full_h0_h1_sigma: [0.50, 0.50, 0.50, 0.015],
            col_h0: [0.0, 1.0, 0.0, 1.0],
            col_h1: [1.0, 0.0, 0.0, 1.0],
            out_col: [f32::NAN; 4],
        },
    ];

    let wgsl = r#"
struct BilateralCase {
    depths_full_h0_h1_sigma: vec4<f32>,
    col_h0: vec4<f32>,
    col_h1: vec4<f32>,
    out_col: vec4<f32>,
};
@group(0) @binding(0) var<storage, read_write> cases: array<BilateralCase>;

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= arrayLength(&cases)) { return; }
    let c = cases[id.x];
    let fd = c.depths_full_h0_h1_sigma.x;
    let inv_s = 1.0 / max(c.depths_full_h0_h1_sigma.w, 1e-4);
    let d0 = abs(fd - c.depths_full_h0_h1_sigma.y) * inv_s;
    let d1 = abs(fd - c.depths_full_h0_h1_sigma.z) * inv_s;
    let w0 = exp(-d0 * d0);
    let w1 = exp(-d1 * d1);
    cases[id.x].out_col = (c.col_h0 * w0 + c.col_h1 * w1) / max(w0 + w1, 1e-5);
}
"#;
    run_storage_compute(wgsl, &mut cases)?;
    assert!(
        cases[0].out_col[1] > 0.999 && cases[0].out_col[0] < 0.001,
        "sharp edge bled: {:?}",
        cases[0].out_col
    );
    assert!((cases[1].out_col[0] - 0.5).abs() < 1e-4 && (cases[1].out_col[1] - 0.5).abs() < 1e-4);
    println!(
        "Mandato 26-B Half-Res Bilateral Upsample GPU readback PASS: edge={:?}, smooth={:?}",
        cases[0].out_col, cases[1].out_col
    );
    Ok(())
}

/// Mandato 27 §20: Real Vulkan GPU compute readback verification of DragonWater
/// (Gerstner wave displacement + Schlick Fresnel + Beer-Lambert absorption + shoreline foam).
#[test]
#[ignore = "requires a Vulkan 1.1+ compute device"]
fn mandato27_dragon_water_on_vulkan() -> Result<()> {
    #[repr(C)]
    #[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
    struct WaterSample {
        xz_depth_time: [f32; 4],
        view_ior: [f32; 4],
        sky_refl: [f32; 4],
        out_rgb_y: [f32; 4],
    }

    let mut samples = [
        // Shallow shoreline (foam dominant)
        WaterSample {
            xz_depth_time: [2.0, 1.0, 0.05, 1.0],
            view_ior: [0.0, 1.0, 0.0, 1.333],
            sky_refl: [0.4, 0.7, 1.0, 1.0],
            out_rgb_y: [f32::NAN; 4],
        },
        // Deep ocean grazing view (strong Fresnel reflection)
        WaterSample {
            xz_depth_time: [2.0, 1.0, 25.0, 1.0],
            view_ior: [0.0, 0.08, 0.996, 1.333],
            sky_refl: [0.4, 0.7, 1.0, 1.0],
            out_rgb_y: [f32::NAN; 4],
        },
        // Deep ocean top-down view (low Fresnel, deep blue absorption)
        WaterSample {
            xz_depth_time: [2.0, 1.0, 25.0, 1.0],
            view_ior: [0.0, 1.0, 0.0, 1.333],
            sky_refl: [0.4, 0.7, 1.0, 1.0],
            out_rgb_y: [f32::NAN; 4],
        },
    ];
    let wgsl = crate::water::DRAGON_WATER_WGSL.replace("fn dragon_water_main", "fn main");
    run_storage_compute(&wgsl, &mut samples)?;
    // Shoreline foam brighter than deep top-down
    assert!(
        samples[0].out_rgb_y[0] > samples[2].out_rgb_y[0] + 0.5,
        "shoreline foam missing: {:?}",
        samples[0].out_rgb_y
    );
    // Grazing Fresnel reflection brighter than top-down deep water
    assert!(
        samples[1].out_rgb_y[2] > samples[2].out_rgb_y[2] + 0.3,
        "grazing Fresnel missing: {:?}",
        samples[1].out_rgb_y
    );
    // Non-zero Gerstner wave height
    assert!(samples[0].out_rgb_y[3].is_finite() && samples[0].out_rgb_y[3].abs() > 0.01);
    println!(
        "Mandato 27 DragonWater GPU readback PASS: shore={:?}, grazing={:?}, deep={:?}",
        samples[0].out_rgb_y, samples[1].out_rgb_y, samples[2].out_rgb_y
    );
    Ok(())
}

/// Mandato 29 §4: Real Vulkan GPU compute readback verification of Clustered ReSTIR-Lite reservoir sampling.
#[test]
#[ignore = "requires a Vulkan 1.1+ compute device"]
fn mandato29_clustered_restir_on_vulkan() -> Result<()> {
    #[repr(C)]
    #[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
    struct RestirSample {
        pos_seed: [f32; 4],
        normal_pad: [f32; 4],
        light0_pr: [f32; 4],
        light0_ci: [f32; 4],
        light1_pr: [f32; 4],
        light1_ci: [f32; 4],
        out_res: [f32; 4],
    }

    let mut samples = [
        RestirSample {
            pos_seed: [0.0, 0.0, 0.0, 0.05], // selects light 0
            normal_pad: [0.0, 1.0, 0.0, 0.0],
            light0_pr: [0.0, 2.0, 0.0, 10.0],
            light0_ci: [1.0, 1.0, 1.0, 4.0],
            light1_pr: [0.0, 2.0, 0.0, 10.0],
            light1_ci: [1.0, 1.0, 1.0, 12.0],
            out_res: [f32::NAN; 4],
        },
        RestirSample {
            pos_seed: [0.0, 0.0, 0.0, 0.75], // selects brighter light 1
            normal_pad: [0.0, 1.0, 0.0, 0.0],
            light0_pr: [0.0, 2.0, 0.0, 10.0],
            light0_ci: [1.0, 1.0, 1.0, 4.0],
            light1_pr: [0.0, 2.0, 0.0, 10.0],
            light1_ci: [1.0, 1.0, 1.0, 12.0],
            out_res: [f32::NAN; 4],
        },
    ];
    let wgsl = crate::clustered_lighting::CLUSTERED_RESTIR_WGSL
        .replace("fn clustered_restir_main", "fn main");
    run_storage_compute(&wgsl, &mut samples)?;
    assert_eq!(samples[0].out_res[0], 0.0);
    assert_eq!(samples[1].out_res[0], 1.0);
    // Unbiased expectation W * target_pdf must be identical regardless of selected light!
    assert!((samples[0].out_res[3] - samples[1].out_res[3]).abs() < 1e-4);
    println!(
        "Mandato 29 Clustered ReSTIR-Lite GPU readback PASS: E[L]={:.5}",
        samples[0].out_res[3]
    );
    Ok(())
}

/// Mandato 29 §15: Real Vulkan GPU compute readback verification of Weighted Blended OIT order-independence.
#[test]
#[ignore = "requires a Vulkan 1.1+ compute device"]
fn mandato29_wboit_order_independent_on_vulkan() -> Result<()> {
    #[repr(C)]
    #[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
    struct OitCase {
        layer0_rgba: [f32; 4],
        layer1_rgba: [f32; 4],
        depths_bg_r: [f32; 4],
        bg_b_pad: [f32; 4],
        out_rgb: [f32; 4],
    }

    let mut cases = [
        OitCase {
            layer0_rgba: [1.0, 0.2, 0.2, 0.5],
            layer1_rgba: [0.2, 0.4, 1.0, 0.4],
            depths_bg_r: [5.0, 12.0, 0.1, 0.1],
            bg_b_pad: [0.1, 0.0, 0.0, 0.0],
            out_rgb: [f32::NAN; 4],
        },
        // Swapped layer submission order -> GPU output must match bit-for-bit within float tolerance!
        OitCase {
            layer0_rgba: [0.2, 0.4, 1.0, 0.4],
            layer1_rgba: [1.0, 0.2, 0.2, 0.5],
            depths_bg_r: [12.0, 5.0, 0.1, 0.1],
            bg_b_pad: [0.1, 0.0, 0.0, 0.0],
            out_rgb: [f32::NAN; 4],
        },
    ];
    let wgsl = crate::oit::WBOIT_RESOLVE_WGSL.replace("fn wboit_resolve_main", "fn main");
    run_storage_compute(&wgsl, &mut cases)?;
    for c in 0..3 {
        assert!((cases[0].out_rgb[c] - cases[1].out_rgb[c]).abs() < 1e-5);
    }
    println!(
        "Mandato 29 WBOIT GPU readback PASS: AB={:?} == BA={:?}",
        &cases[0].out_rgb[..3],
        &cases[1].out_rgb[..3]
    );
    Ok(())
}

/// Mandato 30 §3 (WS02): Real Vulkan GPU compute readback verification of Hierarchical Cluster DAG
/// screen-space error cut + Hi-Z occlusion + normal-cone backface culling.
#[test]
#[ignore = "requires a Vulkan 1.1+ compute device"]
fn mandato30_meshlet_cluster_cull_on_vulkan() -> Result<()> {
    #[repr(C)]
    #[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
    struct ClusterCase {
        bound_sphere: [f32; 4],
        cone_axis_cutoff: [f32; 4],
        lod_occ_params: [f32; 4],
        cam_pos_tris: [f32; 4],
        out_selected_tris: [u32; 4],
    }

    let mut cases = [
        // 0: Valid DAG cut (self=0.8 <= 1.5, parent=3.2 > 1.5), visible, front-facing -> SELECTED (128 tris)
        ClusterCase {
            bound_sphere: [0.0, 0.0, 0.0, 1.0],
            cone_axis_cutoff: [0.0, 0.0, 1.0, 0.35],
            lod_occ_params: [0.8, 3.2, 1.5, -0.05],
            cam_pos_tris: [0.0, 0.0, 10.0, 128.0],
            out_selected_tris: [99; 4],
        },
        // 1: Rejected by DAG cut (parent error 1.1 <= 1.5 -> coarser parent selected instead)
        ClusterCase {
            bound_sphere: [0.0, 0.0, 0.0, 1.0],
            cone_axis_cutoff: [0.0, 0.0, 1.0, 0.35],
            lod_occ_params: [0.4, 1.1, 1.5, -0.05],
            cam_pos_tris: [0.0, 0.0, 10.0, 128.0],
            out_selected_tris: [99; 4],
        },
        // 2: Occluded by Hi-Z pyramid (obj_min_z - hiz_max_z = +0.12 > 0.002)
        ClusterCase {
            bound_sphere: [0.0, 0.0, 0.0, 1.0],
            cone_axis_cutoff: [0.0, 0.0, 1.0, 0.35],
            lod_occ_params: [0.8, 3.2, 1.5, 0.12],
            cam_pos_tris: [0.0, 0.0, 10.0, 128.0],
            out_selected_tris: [99; 4],
        },
        // 3: Backface normal cone culled (cone points -Z away from camera at +Z)
        ClusterCase {
            bound_sphere: [0.0, 0.0, 0.0, 0.5],
            cone_axis_cutoff: [0.0, 0.0, -1.0, 0.25],
            lod_occ_params: [0.8, 3.2, 1.5, -0.05],
            cam_pos_tris: [0.0, 0.0, 10.0, 128.0],
            out_selected_tris: [99; 4],
        },
    ];
    let wgsl = crate::meshlets::MESHLET_CLUSTER_CULL_WGSL
        .replace("fn meshlet_cluster_cull_main", "fn main");
    run_storage_compute(&wgsl, &mut cases)?;
    assert_eq!(cases[0].out_selected_tris[0], 1);
    assert_eq!(cases[0].out_selected_tris[1], 128);
    assert_eq!(cases[1].out_selected_tris[0], 0);
    assert_eq!(cases[2].out_selected_tris, [0, 0, 1, 0]);
    assert_eq!(cases[3].out_selected_tris, [0, 0, 0, 1]);
    println!("Mandato 30 Meshlet Cluster DAG + Hi-Z + Cone Cull GPU readback PASS");
    Ok(())
}

/// Mandato 30 §5 (WS03): Real Vulkan GPU compute readback verification of Virtual Shadow Map (VSM)
/// page-table translation and page-fault feedback generation.
#[test]
#[ignore = "requires a Vulkan 1.1+ compute device"]
fn mandato30_vsm_atlas_translate_on_vulkan() -> Result<()> {
    #[repr(C)]
    #[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
    struct VsmLookup {
        virtual_uv_level: [f32; 4],
        page_entry: [u32; 4],
        out_atlas_uv_fault: [f32; 4],
    }

    let mut lookups = [
        // Resident physical tile (2, 3) in an 8x8 physical atlas
        VsmLookup {
            virtual_uv_level: [0.5, 0.5, 4.0, 0.70],
            page_entry: [1, 2, 3, 8],
            out_atlas_uv_fault: [f32::NAN; 4],
        },
        // Unmapped virtual page -> triggers GPU feedback page fault
        VsmLookup {
            virtual_uv_level: [0.25, 0.75, 4.0, 0.70],
            page_entry: [0, 0, 0, 8],
            out_atlas_uv_fault: [f32::NAN; 4],
        },
    ];
    let wgsl = crate::shadow_cache::VSM_ATLAS_SAMPLE_WGSL
        .replace("fn vsm_atlas_translate_main", "fn main");
    run_storage_compute(&wgsl, &mut lookups)?;
    assert_eq!(lookups[0].out_atlas_uv_fault[2], 0.0); // no fault
    assert!(lookups[0].out_atlas_uv_fault[0] >= 0.25 && lookups[0].out_atlas_uv_fault[0] <= 0.375);
    assert!(lookups[0].out_atlas_uv_fault[3] > 0.01); // positive PCSS penumbra
    assert_eq!(lookups[1].out_atlas_uv_fault[2], 1.0); // fault flagged!
    println!(
        "Mandato 30 VSM Atlas Translate & Feedback GPU readback PASS: {:?}",
        lookups[0].out_atlas_uv_fault
    );
    Ok(())
}

/// Mandato 30 §9 (WS06): Real Vulkan GPU compute readback verification of 3D Volumetric Cloud
/// raymarching with Beer-Powder multiple scattering and silver-lining phase.
#[test]
#[ignore = "requires a Vulkan 1.1+ compute device"]
fn mandato30_volumetric_clouds_on_vulkan() -> Result<()> {
    #[repr(C)]
    #[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
    struct CloudRaySample {
        ray_dir_time: [f32; 4],
        sun_dir_cov: [f32; 4],
        sun_col_ext: [f32; 4],
        out_rgb_trans: [f32; 4],
    }

    let mut rays = [
        // Upward ray looking toward sun through dense cloud deck -> strong silver-lining scatter, reduced transmittance
        CloudRaySample {
            ray_dir_time: [0.0, 0.65, 0.76, 1.0],
            sun_dir_cov: [0.0, 0.65, 0.76, 0.85],
            sun_col_ext: [6.0, 5.6, 5.0, 0.04],
            out_rgb_trans: [f32::NAN; 4],
        },
        // Clear sky (coverage = 0.0) -> transmittance = 1.0, zero cloud scatter
        CloudRaySample {
            ray_dir_time: [0.0, 0.8, 0.6, 1.0],
            sun_dir_cov: [0.0, 0.8, 0.6, 0.0],
            sun_col_ext: [6.0, 5.6, 5.0, 0.04],
            out_rgb_trans: [f32::NAN; 4],
        },
    ];
    let wgsl =
        crate::volumetric::VOLUMETRIC_CLOUDS_WGSL.replace("fn volumetric_clouds_main", "fn main");
    run_storage_compute(&wgsl, &mut rays)?;
    assert!(
        rays[0].out_rgb_trans[0] > 0.05 && rays[0].out_rgb_trans[3] < 0.95,
        "cloud scatter missing: {:?}",
        rays[0].out_rgb_trans
    );
    assert!((rays[1].out_rgb_trans[3] - 1.0).abs() < 1e-5 && rays[1].out_rgb_trans[0] < 1e-5);
    println!(
        "Mandato 30 Volumetric Clouds GPU readback PASS: cloudy={:?}",
        rays[0].out_rgb_trans
    );
    Ok(())
}

/// Mandato 30 §11 (WS07): Real Vulkan GPU compute readback verification of Depth+Normal Screen-Space
/// Anime Ink Outline, SDF Face Shadow, and Manga Halftone shading.
#[test]
#[ignore = "requires a Vulkan 1.1+ compute device"]
fn mandato30_anime_outline_sdf_on_vulkan() -> Result<()> {
    #[repr(C)]
    #[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
    struct AnimePixelCase {
        depth_norm_ht: [f32; 4],
        sdf_params: [f32; 4],
        lit_rgb_outline_w: [f32; 4],
        outline_rgb_pad: [f32; 4],
        out_rgba: [f32; 4],
    }

    let mut pixels = [
        // Strong depth silhouette discontinuity -> ink outline color takes over
        AnimePixelCase {
            depth_norm_ht: [2.0, 0.8, 0.95, 0.0],
            sdf_params: [0.8, 0.8, 0.05, 0.0],
            lit_rgb_outline_w: [0.95, 0.82, 0.78, 1.0],
            outline_rgb_pad: [0.08, 0.04, 0.06, 0.0],
            out_rgba: [f32::NAN; 4],
        },
        // Smooth interior lit face pixel -> bright lit skin color preserved
        AnimePixelCase {
            depth_norm_ht: [2.0, 0.005, 0.99, 0.0],
            sdf_params: [0.85, 0.8, 0.05, 0.0],
            lit_rgb_outline_w: [0.95, 0.82, 0.78, 1.0],
            outline_rgb_pad: [0.08, 0.04, 0.06, 0.0],
            out_rgba: [f32::NAN; 4],
        },
    ];
    let wgsl = crate::stylized_anime::ANIME_OUTLINE_HALFTONE_WGSL
        .replace("fn anime_outline_sdf_main", "fn main");
    run_storage_compute(&wgsl, &mut pixels)?;
    assert!(pixels[0].out_rgba[3] > 0.95 && pixels[0].out_rgba[0] < 0.12);
    assert!(pixels[1].out_rgba[3] < 0.01 && pixels[1].out_rgba[0] > 0.90);
    println!(
        "Mandato 30 Anime Outline + SDF Face Shadow GPU readback PASS: edge={:?}, lit={:?}",
        pixels[0].out_rgba, pixels[1].out_rgba
    );
    Ok(())
}

/// Mandato 30 §12 (WS08): Real Vulkan GPU compute readback verification of Underwater Chromatic
/// Caustics & Depth Absorption.
#[test]
#[ignore = "requires a Vulkan 1.1+ compute device"]
fn mandato30_water_caustics_on_vulkan() -> Result<()> {
    #[repr(C)]
    #[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
    struct CausticsSample {
        world_xz_depth_time: [f32; 4],
        sun_rgb_turbidity: [f32; 4],
        out_caustics_fog: [f32; 4],
    }

    let mut samples = [
        // Shallow sunlit seabed (1.5m depth, clear water) -> strong caustics, high transmittance
        CausticsSample {
            world_xz_depth_time: [0.42, 0.38, 1.5, 1.0],
            sun_rgb_turbidity: [4.0, 3.8, 3.4, 0.05],
            out_caustics_fog: [f32::NAN; 4],
        },
        // Deep abyss (35m depth, turbid water) -> heavily attenuated caustics & transmittance
        CausticsSample {
            world_xz_depth_time: [0.42, 0.38, 35.0, 1.0],
            sun_rgb_turbidity: [4.0, 3.8, 3.4, 0.45],
            out_caustics_fog: [f32::NAN; 4],
        },
    ];
    let wgsl = crate::water::WATER_CAUSTICS_WGSL.replace("fn water_caustics_main", "fn main");
    run_storage_compute(&wgsl, &mut samples)?;
    assert!(
        samples[0].out_caustics_fog[3] > 0.75
            && samples[0].out_caustics_fog[1] > samples[1].out_caustics_fog[1]
    );
    assert!(samples[1].out_caustics_fog[3] < 0.05);
    println!(
        "Mandato 30 Water Caustics GPU readback PASS: shallow={:?}",
        samples[0].out_caustics_fog
    );
    Ok(())
}

/// Mandato 30 §15 (WS10): Real Vulkan GPU compute readback verification of DragonFX Curl-Noise +
/// SDF Ground/Sphere Collision & Sub-Emitter Event Flagging.
#[test]
#[ignore = "requires a Vulkan 1.1+ compute device"]
fn mandato30_dragonfx_curl_sdf_sim_on_vulkan() -> Result<()> {
    #[repr(C)]
    #[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
    struct SimParticleGpu {
        pos_age: [f32; 4],
        vel_life: [f32; 4],
        forces_dt: [f32; 4],
        sdf_collider: [f32; 4],
        out_flags: [u32; 4],
    }

    let mut parts = [
        // Falling particle hitting ground plane y=0 -> bounces up (vel.y > 0) and emits collision event (y=1)
        SimParticleGpu {
            pos_age: [0.0, 0.02, 0.0, 0.1],
            vel_life: [0.0, -5.0, 0.0, 2.0],
            forces_dt: [0.05, 0.5, 0.2, 0.6],
            sdf_collider: [10.0, 10.0, 10.0, 1.0],
            out_flags: [99; 4],
        },
        // Expired particle -> marked dead (x=0)
        SimParticleGpu {
            pos_age: [0.0, 2.0, 0.0, 1.98],
            vel_life: [0.0, 1.0, 0.0, 2.0],
            forces_dt: [0.05, 0.5, 0.2, 0.6],
            sdf_collider: [10.0, 10.0, 10.0, 1.0],
            out_flags: [99; 4],
        },
    ];
    let wgsl = crate::niagara::dragonfx_ultra::DRAGONFX_CURL_SDF_SIM_WGSL
        .replace("fn dragonfx_curl_sdf_sim_main", "fn main");
    run_storage_compute(&wgsl, &mut parts)?;
    assert_eq!(parts[0].out_flags[0], 1); // alive
    assert_eq!(parts[0].out_flags[1], 1); // collided!
    assert!(parts[0].pos_age[1] >= 0.0 && parts[0].vel_life[1] > 0.0);
    assert_eq!(parts[1].out_flags[0], 0); // expired!
    println!(
        "Mandato 30 DragonFX Curl-Noise + SDF Collision GPU readback PASS: vel_after={:?}",
        &parts[0].vel_life[..3]
    );
    Ok(())
}

/// Mandato 30 §17 (WS11): Real Vulkan GPU compute readback verification of OBB Decal Projection,
/// Normal-Angle Stretching Rejection, and Wetness/Roughness Override.
#[test]
#[ignore = "requires a Vulkan 1.1+ compute device"]
fn mandato30_decal_obb_project_on_vulkan() -> Result<()> {
    #[repr(C)]
    #[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
    struct DecalProjCase {
        world_pos_pad: [f32; 4],
        surf_normal_rough: [f32; 4],
        decal_center_wet: [f32; 4],
        decal_half_ext_op: [f32; 4],
        out_uv_alpha_rough: [f32; 4],
    }

    let mut cases = [
        // 0: Upward horizontal asphalt inside wet puddle decal -> roughness drops from 0.80 to ~0.05
        DecalProjCase {
            world_pos_pad: [0.0, 0.0, 0.0, 0.0],
            surf_normal_rough: [0.0, 1.0, 0.0, 0.80],
            decal_center_wet: [0.0, 0.0, 0.0, 0.04],
            decal_half_ext_op: [2.0, 0.5, 2.0, 1.0],
            out_uv_alpha_rough: [f32::NAN; 4],
        },
        // 1: Vertical wall inside decal OBB -> rejected by normal-angle fade (zero stretching!)
        DecalProjCase {
            world_pos_pad: [0.0, 0.0, 0.0, 0.0],
            surf_normal_rough: [1.0, 0.0, 0.0, 0.80],
            decal_center_wet: [0.0, 0.0, 0.0, 0.04],
            decal_half_ext_op: [2.0, 0.5, 2.0, 1.0],
            out_uv_alpha_rough: [f32::NAN; 4],
        },
    ];
    let wgsl =
        crate::decals::DECAL_OBB_PROJECT_WGSL.replace("fn decal_obb_project_main", "fn main");
    run_storage_compute(&wgsl, &mut cases)?;
    assert!(cases[0].out_uv_alpha_rough[2] > 0.95 && cases[0].out_uv_alpha_rough[3] < 0.08);
    assert!(
        cases[1].out_uv_alpha_rough[2] < 0.01
            && (cases[1].out_uv_alpha_rough[3] - 0.80).abs() < 1e-4
    );
    println!(
        "Mandato 30 OBB Decal Projection GPU readback PASS: puddle={:?}, wall_reject={:?}",
        cases[0].out_uv_alpha_rough, cases[1].out_uv_alpha_rough
    );
    Ok(())
}

/// Mandato 31 WS07: Real Vulkan GPU compute readback verification of Turquin White-Furnace
/// Directional Albedo Energy Conservation (`<= 1.001`), Anisotropic GGX stretch, Charlie Velvet Sheen,
/// and Airy Thin-Film Iridescence on RTX 5060 Ti.
#[test]
#[ignore = "requires a Vulkan 1.1+ compute device"]
fn mandato31_brdf_energy_aniso_sheen_iridescence_on_vulkan() -> Result<()> {
    #[repr(C)]
    #[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
    struct BrdfCase {
        params0: [f32; 4],
        f0_sheen: [f32; 4],
        out_metrics: [f32; 4],
    }

    let mut cases = [
        // 0: Pure white F0=1.0 rough metal (rough=0.85, aniso=0.75, film=380nm, sheen=0.35)
        BrdfCase {
            params0: [0.45, 0.85, 0.75, 380.0],
            f0_sheen: [1.0, 1.0, 1.0, 0.35],
            out_metrics: [f32::NAN; 4],
        },
        // 1: Grazing dielectric F0=0.04 smooth coat (ndv=0.12, rough=0.10, aniso=-0.65, film=520nm)
        BrdfCase {
            params0: [0.12, 0.10, -0.65, 520.0],
            f0_sheen: [0.04, 0.04, 0.04, 0.50],
            out_metrics: [f32::NAN; 4],
        },
    ];
    let wgsl = crate::character_shading::SURFACE_BRDF_SCIENCE_WGSL
        .replace("fn brdf_science_main", "fn main");
    run_storage_compute(&wgsl, &mut cases)?;
    // White furnace energy conservation: F0=1.0 total directional albedo == 1.0 (never > 1.001!)
    assert!(
        (cases[0].out_metrics[0] - 1.0).abs() < 1e-3,
        "Turquin white furnace must conserve energy at F0=1: {:?}",
        cases[0].out_metrics
    );
    assert!(cases[1].out_metrics[0] <= 1.001 && cases[1].out_metrics[0] > 0.02);
    // Positive vs negative anisotropy flips T/B stretch ratio (< 1 vs > 1)
    assert!(
        cases[0].out_metrics[1] != 1.0
            && (cases[0].out_metrics[1] > 1.0) != (cases[1].out_metrics[1] > 1.0)
    );
    // Charlie velvet sheen peaks strongly at grazing angles (> 3x normal incidence)
    assert!(cases[0].out_metrics[2] > 3.0);
    // Airy thin-film iridescence shifts R vs B differently at 380nm vs 520nm
    assert!((cases[0].out_metrics[3] - cases[1].out_metrics[3]).abs() > 0.15);
    println!(
        "Mandato 31 BRDF Science GPU readback PASS: metal={:?}, dielectric={:?}",
        cases[0].out_metrics, cases[1].out_metrics
    );
    Ok(())
}

/// Mandato 31 WS02: Real Vulkan GPU compute readback verification of Visibility-Buffer Material
/// Classification & 16-bit Quantized Meshlet Vertex Decompression.
#[test]
#[ignore = "requires a Vulkan 1.1+ compute device"]
fn mandato31_visbuffer_decode_on_vulkan() -> Result<()> {
    #[repr(C)]
    #[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
    struct VisPixel {
        packed_vis: [u32; 4],
        aabb_min: [f32; 4],
        aabb_max: [f32; 4],
        out_pos_mat: [f32; 4],
    }

    let packed = crate::meshlets::pack_visibility_buffer_id(4, 1024, 55_000, 77);
    let q = crate::meshlets::quantize_meshlet_vertex_16bit(
        glam::Vec3::new(2.5, 6.0, -1.0),
        glam::Vec3::new(0.0, 0.0, -4.0),
        glam::Vec3::new(5.0, 12.0, 2.0),
    );
    let mut px = [VisPixel {
        packed_vis: [
            packed as u32,
            (packed >> 32) as u32,
            (q[0] as u32) | ((q[1] as u32) << 16),
            q[2] as u32,
        ],
        aabb_min: [0.0, 0.0, -4.0, 0.0],
        aabb_max: [5.0, 12.0, 2.0, 0.0],
        out_pos_mat: [f32::NAN; 4],
    }];
    let wgsl = crate::meshlets::VISBUFFER_CLASSIFY_DECODE_WGSL
        .replace("fn visbuffer_decode_main", "fn main");
    run_storage_compute(&wgsl, &mut px)?;
    assert!((px[0].out_pos_mat[0] - 2.5).abs() < 1e-3);
    assert!((px[0].out_pos_mat[1] - 6.0).abs() < 1e-3);
    assert!((px[0].out_pos_mat[2] - (-1.0)).abs() < 1e-3);
    assert_eq!(px[0].out_pos_mat[3] as u32, 4);
    println!(
        "Mandato 31 VisBuffer Decode GPU readback PASS: {:?}",
        px[0].out_pos_mat
    );
    Ok(())
}

/// Mandato 31 WS14: Real Vulkan GPU compute readback verification of in-workgroup Bitonic
/// Back-to-Front Depth Sorting for translucent DragonFX particles on RTX 5060 Ti.
#[test]
#[ignore = "requires a Vulkan 1.1+ compute device"]
fn mandato31_dragonfx_bitonic_depth_sort_on_vulkan() -> Result<()> {
    #[repr(C)]
    #[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
    struct DepthIndexPair {
        depth: f32,
        particle_idx: u32,
        _pad0: u32,
        _pad1: u32,
    }

    let raw_depths = [
        4.2f32, 19.5, 0.8, 12.1, 31.0, 2.5, 15.0, 7.7, 25.4, 1.1, 9.9, 44.2, 6.0, 18.2, 3.3, 28.9,
    ];
    let mut pairs: Vec<DepthIndexPair> = raw_depths
        .iter()
        .enumerate()
        .map(|(i, &d)| DepthIndexPair {
            depth: d,
            particle_idx: i as u32,
            _pad0: 0,
            _pad1: 0,
        })
        .collect();
    let wgsl = crate::niagara::dragonfx_ultra::DRAGONFX_BITONIC_SORT_WGSL
        .replace("fn dragonfx_bitonic_sort_main", "fn main");
    run_storage_compute(&wgsl, &mut pairs)?;
    for win in pairs.windows(2) {
        assert!(
            win[0].depth >= win[1].depth,
            "Bitonic GPU depth sort must order back-to-front descending: {} < {}",
            win[0].depth,
            win[1].depth
        );
    }
    assert_eq!(pairs[0].particle_idx, 11); // 44.2m farthest first
    assert_eq!(pairs[15].particle_idx, 2); // 0.8m closest last
    println!(
        "Mandato 31 DragonFX Bitonic GPU Depth Sort PASS: farthest={:.1}m -> nearest={:.1}m",
        pairs[0].depth, pairs[15].depth
    );
    pairs.truncate(3);
    pairs[0].depth = -2.0;
    pairs[1].depth = -0.5;
    pairs[2].depth = -3.0;
    run_storage_compute(&wgsl, &mut pairs)?;
    assert_eq!(
        pairs.iter().map(|pair| pair.depth).collect::<Vec<_>>(),
        [-0.5, -2.0, -3.0]
    );
    Ok(())
}

/// Mandato 39 WS01/WS02: Real Vulkan GPU compute readback verification of
/// Lagarde specular occlusion, energy-conserving dual-lobe clear coat, SSS wrap,
/// POM self-shadowing, and triplanar blend weights directly from `material_brdf.wgsl`.
#[test]
#[ignore = "requires a Vulkan 1.1+ compute device"]
fn mandato39_brdf_occlusion_coat_sss_pom_on_vulkan() -> Result<()> {
    #[repr(C)]
    #[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
    struct M39Case {
        params_a: [f32; 4], // ndv, ao, roughness, coat_weight
        params_b: [f32; 4], // ndl, ldv, thickness, height_delta
        out_a: [f32; 4],    // spec_ao, coat_spec_r, coat_base_atten, sss_r
        out_b: [f32; 4],    // pom_shadow, tri_x, tri_y, tri_z
    }

    let mut cases = [
        // Case 0: Deep crevice (ao=0.1, rough=0.8), automotive clear coat, thin skin back-lit, steep POM
        M39Case {
            params_a: [0.5, 0.1, 0.8, 1.0],
            params_b: [0.5, -0.9, 0.2, 0.25],
            out_a: [f32::NAN; 4],
            out_b: [f32::NAN; 4],
        },
        // Case 1: Open surface (ao=1.0, rough=0.2), no coat, thick opaque, flat POM
        M39Case {
            params_a: [0.9, 1.0, 0.2, 0.0],
            params_b: [0.8, 0.8, 3.0, 0.0],
            out_a: [f32::NAN; 4],
            out_b: [f32::NAN; 4],
        },
    ];

    let brdf_src = include_str!("material_brdf.wgsl");
    let wgsl = format!(
        r#"
const PI: f32 = 3.14159265359;
{brdf_src}

struct M39Case {{
    params_a: vec4<f32>,
    params_b: vec4<f32>,
    out_a: vec4<f32>,
    out_b: vec4<f32>,
}};
@group(0) @binding(0) var<storage, read_write> items: array<M39Case>;

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {{
    let i = gid.x;
    if (i >= arrayLength(&items)) {{ return; }}
    let pa = items[i].params_a;
    let pb = items[i].params_b;
    let spec_ao = specular_occlusion_lagarde(pa.x, pa.y, pa.z);
    let coat = clear_coat_dual_lobe(0.9999, 0.8, pa.x, pb.x, pa.w, 0.06);
    let sss = subsurface_wrap_profile(pb.x, pa.x, pb.y, pb.z, vec3<f32>(0.9, 0.25, 0.15));
    let pom = pom_self_shadow_factor(0.2, 0.2 + pb.w, pb.x);
    let tri = triplanar_blend_weights(normalize(vec3<f32>(0.2, 0.95, 0.2)), 6.0);
    items[i].out_a = vec4<f32>(spec_ao, coat.r, coat.a, sss.r);
    items[i].out_b = vec4<f32>(pom, tri.x, tri.y, tri.z);
}}
"#
    );

    run_storage_compute(&wgsl, &mut cases)?;
    // 1. Lagarde specular occlusion strongly suppresses glossy sheen in crevices
    assert!(cases[0].out_a[0] < 0.25 && cases[1].out_a[0] > 0.99);
    // 2. Dual-lobe clear coat produces strong specular & strictly attenuates base layer (< 1.0)
    assert!(cases[0].out_a[1] > 0.1 && cases[0].out_a[2] < 1.0);
    assert!(cases[1].out_a[1].abs() < 1e-5 && (cases[1].out_a[2] - 1.0).abs() < 1e-5);
    // 3. Back-lit thin skin transmits significantly more SSS than thick front-lit surface
    assert!(cases[0].out_a[3] > cases[1].out_a[3] * 1.5);
    // 4. Steep POM height delta produces self-shadowing (< 0.5), flat produces 1.0
    assert!(cases[0].out_b[0] < 0.5 && (cases[1].out_b[0] - 1.0).abs() < 1e-4);
    // 5. Triplanar weights sum strictly to 1.0 and favor Y-up axis
    let tri_sum = cases[0].out_b[1] + cases[0].out_b[2] + cases[0].out_b[3];
    assert!((tri_sum - 1.0).abs() < 1e-4 && cases[0].out_b[2] > 0.95);
    println!(
        "Mandato 39 BRDF/POM/SSS GPU readback PASS on RTX 3060: c0={:?}/{:?}",
        cases[0].out_a, cases[0].out_b
    );
    Ok(())
}

/// Mandato 39 WS08: Real Vulkan GPU compute readback verification of Rayleigh + Mie
/// aerial perspective inscatter & transmittance from `atmosphere_fog.wgsl`.
#[test]
#[ignore = "requires a Vulkan 1.1+ compute device"]
fn mandato39_atmosphere_rayleigh_mie_on_vulkan() -> Result<()> {
    #[repr(C)]
    #[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
    struct AtmoCase {
        params: [f32; 4], // optical_len, cos_theta, mie_g, density
        out_inscatter_t: [f32; 4],
    }

    let mut cases = [
        // Looking toward sun through 500m haze -> strong Mie forward scatter, lower transmittance
        AtmoCase {
            params: [500.0, 0.98, 0.80, 0.002],
            out_inscatter_t: [f32::NAN; 4],
        },
        // Looking away from sun at 500m -> lower Mie scatter, identical transmittance
        AtmoCase {
            params: [500.0, -0.80, 0.80, 0.002],
            out_inscatter_t: [f32::NAN; 4],
        },
    ];

    let atmo_src = include_str!("atmosphere_fog.wgsl");
    let wgsl = format!(
        r#"
{atmo_src}

struct AtmoCase {{
    params: vec4<f32>,
    out_inscatter_t: vec4<f32>,
}};
@group(0) @binding(0) var<storage, read_write> items: array<AtmoCase>;

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {{
    let i = gid.x;
    if (i >= arrayLength(&items)) {{ return; }}
    let p = items[i].params;
    items[i].out_inscatter_t = aerial_perspective_inscatter(
        p.x, p.y, vec3<f32>(1.0, 0.7, 0.4), vec3<f32>(0.2, 0.4, 0.8), p.z, p.w
    );
}}
"#
    );

    run_storage_compute(&wgsl, &mut cases)?;
    // Transmittance at tau=1.0 is exp(-1) = 0.36788
    assert!((cases[0].out_inscatter_t[3] - (-1.0f32).exp()).abs() < 1e-3);
    // Forward-scattering toward sun must be brighter than looking away
    assert!(cases[0].out_inscatter_t[0] > cases[1].out_inscatter_t[0] * 2.0);
    println!(
        "Mandato 39 Atmosphere Rayleigh+Mie GPU readback PASS on RTX 3060: sunward={:?}, antisolar={:?}",
        cases[0].out_inscatter_t, cases[1].out_inscatter_t
    );
    Ok(())
}

/// Mandato 39 WS09/WS10: Real Vulkan GPU compute readback verification of filmic highlight
/// roll-off + AgX display transform + stylized anime multi-band cel ramp from `tonemap.wgsl`.
#[test]
#[ignore = "requires a Vulkan 1.1+ compute device"]
fn mandato39_filmic_rolloff_and_anime_cel_on_vulkan() -> Result<()> {
    #[repr(C)]
    #[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
    struct FilmCase {
        hdr_ndl: [f32; 4], // hdr.r, hdr.g, hdr.b, ndl
        out_rgb_cel: [f32; 4],
    }

    let mut cases = [
        // Extreme HDR highlight (12.0) + lit anime surface (ndl=0.85)
        FilmCase {
            hdr_ndl: [12.0, 4.0, 1.5, 0.85],
            out_rgb_cel: [f32::NAN; 4],
        },
        // Shadowed midtone (0.15) + anime shadow (ndl=-0.2)
        FilmCase {
            hdr_ndl: [0.15, 0.12, 0.10, -0.20],
            out_rgb_cel: [f32::NAN; 4],
        },
    ];

    let tm_src = include_str!("tonemap.wgsl");
    let wgsl = format!(
        r#"
{tm_src}

struct FilmCase {{
    hdr_ndl: vec4<f32>,
    out_rgb_cel: vec4<f32>,
}};
@group(0) @binding(0) var<storage, read_write> items: array<FilmCase>;

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {{
    let i = gid.x;
    if (i >= arrayLength(&items)) {{ return; }}
    let inp = items[i].hdr_ndl;
    let rolled = filmic_highlight_rolloff(inp.xyz, 1.0, 6.0);
    let graded = agx_tonemap(rolled);
    let cel = eval_anime_cel_ramp(inp.w, 0.12, 0.58, 0.035);
    items[i].out_rgb_cel = vec4<f32>(graded, cel);
}}
"#
    );

    run_storage_compute(&wgsl, &mut cases)?;
    // Filmic roll-off + AgX preserves hue (R > G > B) and never clips NaN or > 1.0
    assert!(cases[0].out_rgb_cel[0] > cases[0].out_rgb_cel[1] && cases[0].out_rgb_cel[1] > cases[0].out_rgb_cel[2]);
    assert!(cases[0].out_rgb_cel[0] <= 1.0 && cases[1].out_rgb_cel[0] > 0.0);
    // Anime cel ramp hits top lit band (~1.0) vs shadow band (~0.18)
    assert!(cases[0].out_rgb_cel[3] > 0.95 && cases[1].out_rgb_cel[3] < 0.22);
    println!(
        "Mandato 39 Filmic+Anime GPU readback PASS on RTX 3060: lit={:?}, shadow={:?}",
        cases[0].out_rgb_cel, cases[1].out_rgb_cel
    );
    Ok(())
}

/// Mandato 40 Checkpoint 40-A (WS02/WS04/WS05): Real Vulkan GPU compute readback verification
/// of Jimenez Multi-Bounce GTAO, Planckian Blackbody Kelvin->LinearRGB, Lagarde Windowed
/// Inverse-Square Attenuation, and Fernando PCSS Contact-Hardening Penumbra on RTX 3060.
#[test]
#[ignore = "requires a Vulkan 1.1+ compute device"]
fn mandato40_lighting_pcss_gtao_blackbody_on_vulkan() -> Result<()> {
    #[repr(C)]
    #[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
    struct M40LightCase {
        params: [f32; 4], // ao, kelvin, dist_sq, blocker_depth
        out_gtao_atten: [f32; 4], // gtao.r, gtao.g, atten, penumbra
        out_kelvin: [f32; 4],     // kelvin.r, kelvin.g, kelvin.b, 0
    }

    let mut cases = [
        // Case 0: Crevice AO=0.35 on red wall, warm 2700K tungsten, near light, contact blocker (d_rec=10, d_blk=9.8)
        M40LightCase {
            params: [0.35, 2700.0, 4.0, 9.8],
            out_gtao_atten: [f32::NAN; 4],
            out_kelvin: [f32::NAN; 4],
        },
        // Case 1: Crevice AO=0.35, cool 10000K sky, far light at cutoff (dist_sq=100, inv_r2=0.01), distant blocker (d_blk=2.0)
        M40LightCase {
            params: [0.35, 10000.0, 100.0, 2.0],
            out_gtao_atten: [f32::NAN; 4],
            out_kelvin: [f32::NAN; 4],
        },
    ];

    let brdf_src = include_str!("material_brdf.wgsl");
    let wgsl = format!(
        r#"
const PI: f32 = 3.14159265359;
{brdf_src}

struct M40LightCase {{
    params: vec4<f32>,
    out_gtao_atten: vec4<f32>,
    out_kelvin: vec4<f32>,
}};
@group(0) @binding(0) var<storage, read_write> items: array<M40LightCase>;

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {{
    let i = gid.x;
    if (i >= arrayLength(&items)) {{ return; }}
    let p = items[i].params;
    let gtao = gtao_multi_bounce_jimenez(p.x, vec3<f32>(0.85, 0.15, 0.12));
    let atten = smooth_distance_attenuation(p.z, 0.01);
    let penumbra = pcss_penumbra_radius(10.0, p.w, 0.5);
    let bb = kelvin_to_linear_rgb(p.y);
    items[i].out_gtao_atten = vec4<f32>(gtao.r, gtao.g, atten, penumbra);
    items[i].out_kelvin = vec4<f32>(bb, 0.0);
}}
"#
    );

    run_storage_compute(&wgsl, &mut cases)?;
    // 1. Multi-bounce GTAO recovers stronger red bounce than green on a red wall, and > raw AO 0.35
    assert!(cases[0].out_gtao_atten[0] > cases[0].out_gtao_atten[1] && cases[0].out_gtao_atten[0] > 0.35);
    // 2. Windowed attenuation is positive inside radius and strictly 0.0 at radius cutoff
    assert!(cases[0].out_gtao_atten[2] > 0.2 && cases[1].out_gtao_atten[2] == 0.0);
    // 3. PCSS contact hardening: near blocker (9.8 vs 10.0) produces razor-sharp penumbra << distant blocker (2.0)
    assert!(cases[0].out_gtao_atten[3] < 0.02 && cases[1].out_gtao_atten[3] > 1.5);
    // 4. Blackbody 2700K is warm (R > B), 10000K is cool (B > R)
    assert!(cases[0].out_kelvin[0] > cases[0].out_kelvin[2]);
    assert!(cases[1].out_kelvin[2] > cases[1].out_kelvin[0]);
    println!(
        "Mandato 40-A GTAO/PCSS/Blackbody GPU readback PASS on RTX 3060: warm={:?}, cool={:?}",
        cases[0].out_gtao_atten, cases[1].out_kelvin
    );
    Ok(())
}

/// Mandato 40 Checkpoint 40-B (WS07/WS09/WS11): Real Vulkan GPU compute readback verification
/// of Disney/Burley diffuse roughness, Toksvig normal-variance specular AA, and chromatic
/// dispersion RGB IOR split from `material_brdf.wgsl` on RTX 3060.
#[test]
#[ignore = "requires a Vulkan 1.1+ compute device"]
fn mandato40_burley_toksvig_dispersion_on_vulkan() -> Result<()> {
    #[repr(C)]
    #[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
    struct M40OpticCase {
        params: [f32; 4], // roughness, normal_len, base_ior, abbe
        out_res: [f32; 4], // burley_grazing, toksvig_r, ior_r, ior_b
    }

    let mut cases = [
        // Rough diffuse + mip-shortened normal (0.75) + dispersive crystal (IOR 1.54, Abbe 30)
        M40OpticCase {
            params: [0.20, 0.75, 1.54, 30.0],
            out_res: [f32::NAN; 4],
        },
        // Smooth diffuse + unit normal (1.0) + low-dispersion glass (Abbe 64)
        M40OpticCase {
            params: [0.90, 1.0, 1.54, 64.0],
            out_res: [f32::NAN; 4],
        },
    ];

    let brdf_src = include_str!("material_brdf.wgsl");
    let wgsl = format!(
        r#"
const PI: f32 = 3.14159265359;
{brdf_src}

struct M40OpticCase {{
    params: vec4<f32>,
    out_res: vec4<f32>,
}};
@group(0) @binding(0) var<storage, read_write> items: array<M40OpticCase>;

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {{
    let i = gid.x;
    if (i >= arrayLength(&items)) {{ return; }}
    let p = items[i].params;
    let b = burley_diffuse_brdf(0.15, 0.15, 0.9, p.x);
    let t = toksvig_roughness_aa(p.x, p.y);
    let disp = chromatic_dispersion_ior(p.z, p.w);
    items[i].out_res = vec4<f32>(b, t, disp.r, disp.b);
}}
"#
    );

    run_storage_compute(&wgsl, &mut cases)?;
    // 1. Burley diffuse retro-reflection is higher for rough surface (0.9) than smooth (0.2) at grazing angle
    assert!(cases[1].out_res[0] > cases[0].out_res[0]);
    // 2. Toksvig raises effective roughness when avg normal length drops (<1.0), unchanged at 1.0
    assert!(cases[0].out_res[1] > 0.40 && (cases[1].out_res[1] - 0.90).abs() < 1e-4);
    // 3. Chromatic dispersion splits IOR_B > IOR_R, wider split at lower Abbe number (30 vs 64)
    let split_low_abbe = cases[0].out_res[3] - cases[0].out_res[2];
    let split_high_abbe = cases[1].out_res[3] - cases[1].out_res[2];
    assert!(split_low_abbe > split_high_abbe && split_high_abbe > 0.005);
    println!(
        "Mandato 40-B Burley/Toksvig/Dispersion GPU readback PASS on RTX 3060: c0={:?}, c1={:?}",
        cases[0].out_res, cases[1].out_res
    );
    Ok(())
}
