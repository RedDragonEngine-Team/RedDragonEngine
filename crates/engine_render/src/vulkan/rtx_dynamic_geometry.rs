//! RTX acceleration input and hit attributes generated from one submitted skinning stream.

use super::*;

pub(super) const DYNAMIC_BUILD_FLAGS: vk::BuildAccelerationStructureFlagsKHR =
    vk::BuildAccelerationStructureFlagsKHR::from_raw(
        vk::BuildAccelerationStructureFlagsKHR::ALLOW_UPDATE.as_raw()
            | vk::BuildAccelerationStructureFlagsKHR::PREFER_FAST_BUILD.as_raw(),
    );

pub(in crate::vulkan_renderer) struct RtxSkinning<'a> {
    pub slot: usize,
    pub meshes: &'a HashMap<String, crate::vulkan_renderer::GpuMesh>,
    pub pipeline: &'a crate::vulkan_renderer::compute_skinning::ComputeSkinningPipeline,
    pub force_rebuild: bool,
}

impl RtxSkinning<'_> {
    pub(super) fn signature(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        self.meshes
            .iter()
            .filter(|(_, mesh)| mesh.skin.as_ref().is_some_and(|skin| skin.gpu_active))
            .fold(0, |signature, (name, mesh)| {
                let mut hash = std::collections::hash_map::DefaultHasher::new();
                name.hash(&mut hash);
                (mesh.source.as_ptr() as usize).hash(&mut hash);
                signature.wrapping_add(hash.finish())
            })
    }

    pub(super) fn source(
        &self,
        name: &str,
        mesh_pointer: usize,
    ) -> Option<&crate::vulkan_renderer::compute_skinning::ComputeSkinMesh> {
        let mesh = self.meshes.get(name)?;
        let skin = mesh.skin.as_ref()?;
        if !skin.gpu_active || mesh.source.as_ptr() as usize != mesh_pointer {
            return None;
        }
        skin.compute.as_deref()
    }
}

const GATHER: &str = r#"
struct Vertex {
    position: array<f32, 3>,
    normal: array<f32, 3>,
    uv: array<f32, 2>,
    color: array<f32, 4>,
}
struct MeshTri {
    p0: vec4<f32>, p1: vec4<f32>, p2: vec4<f32>,
    n0: vec4<f32>, n1: vec4<f32>, n2: vec4<f32>,
    uv01: vec4<f32>, colors: vec4<u32>,
}
@group(0) @binding(0) var<storage, read> vertices: array<Vertex>;
@group(0) @binding(1) var<storage, read> indices: array<u32>;
@group(0) @binding(2) var<storage, read_write> triangles: array<MeshTri>;
@group(0) @binding(3) var<uniform> triangle_range: vec4<u32>;

fn make_channel(value: array<f32, 3>, w: f32) -> vec4<f32> {
    return vec4<f32>(value[0], value[1], value[2], w);
}

@compute @workgroup_size(64)
fn gather(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= triangle_range.y { return; }
    let base = id.x * 3;
    let a = vertices[indices[base]];
    let b = vertices[indices[base + 1]];
    let c = vertices[indices[base + 2]];
    let index = triangle_range.x + id.x;
    let rest = triangles[index];
    triangles[index] = MeshTri(
        make_channel(a.position, rest.p0.w),
        make_channel(b.position, rest.p1.w),
        make_channel(c.position, rest.p2.w),
        make_channel(a.normal, rest.n0.w),
        make_channel(b.normal, rest.n1.w),
        make_channel(c.normal, rest.n2.w),
        rest.uv01, rest.colors,
    );
}
"#;

pub(super) struct GatherPipeline {
    device: ash::Device,
    set_layout: vk::DescriptorSetLayout,
    layout: vk::PipelineLayout,
    pipeline: vk::Pipeline,
}

impl GatherPipeline {
    pub(super) unsafe fn new(device: &ash::Device) -> Result<Self> {
        let bindings = [0, 1, 2, 3].map(|binding| {
            vk::DescriptorSetLayoutBinding::default()
                .binding(binding)
                .descriptor_count(1)
                .descriptor_type(descriptor_kind(binding))
                .stage_flags(vk::ShaderStageFlags::COMPUTE)
        });
        let set_layout = device.create_descriptor_set_layout(
            &vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings),
            None,
        )?;
        match crate::vulkan_renderer::live_passes::create_compute_pipeline(
            device,
            GATHER,
            "gather",
            set_layout,
            vk::PipelineCache::null(),
        ) {
            Ok((layout, pipeline)) => Ok(Self {
                device: device.clone(),
                set_layout,
                layout,
                pipeline,
            }),
            Err(error) => {
                device.destroy_descriptor_set_layout(set_layout, None);
                Err(error)
            }
        }
    }
}

impl Drop for GatherPipeline {
    fn drop(&mut self) {
        unsafe {
            self.device.destroy_pipeline(self.pipeline, None);
            self.device.destroy_pipeline_layout(self.layout, None);
            self.device
                .destroy_descriptor_set_layout(self.set_layout, None);
        }
    }
}

fn descriptor_kind(binding: u32) -> vk::DescriptorType {
    if binding == 3 {
        vk::DescriptorType::UNIFORM_BUFFER
    } else {
        vk::DescriptorType::STORAGE_BUFFER
    }
}

pub(super) struct DynamicBlasGeometry {
    device: ash::Device,
    pool: vk::DescriptorPool,
    set: vk::DescriptorSet,
    pub indices: AllocatedBuffer,
    params: AllocatedBuffer,
    index_address: u64,
    vertex_count: u32,
    triangle_count: u32,
    pub scratch_bytes: u64,
    pub built: bool,
}

impl DynamicBlasGeometry {
    #[allow(clippy::too_many_arguments)]
    pub(super) unsafe fn new(
        device: &ash::Device,
        mem: &mut VulkanMemoryManager,
        command_pool: vk::CommandPool,
        queue: vk::Queue,
        pipeline: &GatherPipeline,
        indices: &[u32],
        vertex_count: u32,
    ) -> Result<Self> {
        let counts = [
            vk::DescriptorPoolSize::default()
                .ty(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(3),
            vk::DescriptorPoolSize::default()
                .ty(vk::DescriptorType::UNIFORM_BUFFER)
                .descriptor_count(1),
        ];
        let pool = device.create_descriptor_pool(
            &vk::DescriptorPoolCreateInfo::default()
                .max_sets(1)
                .pool_sizes(&counts),
            None,
        )?;
        let result = (|| {
            let set = device.allocate_descriptor_sets(
                &vk::DescriptorSetAllocateInfo::default()
                    .descriptor_pool(pool)
                    .set_layouts(&[pipeline.set_layout]),
            )?[0];
            let index_buffer = mem.create_device_local_buffer(
                device,
                command_pool,
                queue,
                "rtx_dynamic_indices",
                bytemuck::cast_slice(indices),
                vk::BufferUsageFlags::STORAGE_BUFFER
                    | vk::BufferUsageFlags::SHADER_DEVICE_ADDRESS
                    | vk::BufferUsageFlags::ACCELERATION_STRUCTURE_BUILD_INPUT_READ_ONLY_KHR,
            )?;
            let params = match mem.create_host_buffer(
                device,
                "rtx_dynamic_range",
                &[0; 16],
                vk::BufferUsageFlags::UNIFORM_BUFFER,
            ) {
                Ok(buffer) => buffer,
                Err(error) => {
                    mem.free_buffer_immediate(device, index_buffer);
                    return Err(error);
                }
            };
            Ok(Self {
                device: device.clone(),
                pool,
                set,
                index_address: bda(device, index_buffer.buffer),
                indices: index_buffer,
                params,
                vertex_count,
                triangle_count: (indices.len() / 3) as u32,
                scratch_bytes: 0,
                built: false,
            })
        })();
        if result.is_err() {
            device.destroy_descriptor_pool(pool, None);
        }
        result
    }

    pub(super) fn geometry(
        &self,
        vertex_address: u64,
    ) -> vk::AccelerationStructureGeometryKHR<'static> {
        let triangles = vk::AccelerationStructureGeometryTrianglesDataKHR::default()
            .vertex_format(vk::Format::R32G32B32_SFLOAT)
            .vertex_stride(std::mem::size_of::<engine_core::mesh::Vertex>() as u64)
            .max_vertex(self.vertex_count - 1)
            .index_type(vk::IndexType::UINT32)
            .vertex_data(vk::DeviceOrHostAddressConstKHR {
                device_address: vertex_address,
            })
            .index_data(vk::DeviceOrHostAddressConstKHR {
                device_address: self.index_address,
            });
        vk::AccelerationStructureGeometryKHR::default()
            .geometry_type(vk::GeometryTypeKHR::TRIANGLES)
            .flags(vk::GeometryFlagsKHR::NO_DUPLICATE_ANY_HIT_INVOCATION)
            .geometry(vk::AccelerationStructureGeometryDataKHR { triangles })
    }

    /// Prior RTX dispatch is fenced before updating descriptors or mapped state.
    pub(super) unsafe fn bind(
        &mut self,
        vertices: vk::Buffer,
        arena: vk::Buffer,
        offset_in_triangles: u32,
    ) -> Result<()> {
        anyhow::ensure!(
            self.params.write_mapped(bytemuck::cast_slice(&[
                offset_in_triangles,
                self.triangle_count,
                0,
                0
            ])),
            "Dynamic RTX shading range has no host mapping"
        );
        // Frame pacing and scene eviction can replace buffers even if driver
        // handle values are reused. Rewrite the fenced set with current objects.
        let buffers = [vertices, self.indices.buffer, arena, self.params.buffer];
        let infos = buffers.map(|buffer| {
            [vk::DescriptorBufferInfo::default()
                .buffer(buffer)
                .range(vk::WHOLE_SIZE)]
        });
        let writes = std::array::from_fn::<_, 4, _>(|index| {
            vk::WriteDescriptorSet::default()
                .dst_set(self.set)
                .dst_binding(index as u32)
                .descriptor_type(descriptor_kind(index as u32))
                .buffer_info(&infos[index])
        });
        self.device.update_descriptor_sets(&writes, &[]);
        Ok(())
    }

    pub(super) unsafe fn record_gather(&self, cmd: vk::CommandBuffer, pipeline: &GatherPipeline) {
        self.device
            .cmd_bind_pipeline(cmd, vk::PipelineBindPoint::COMPUTE, pipeline.pipeline);
        self.device.cmd_bind_descriptor_sets(
            cmd,
            vk::PipelineBindPoint::COMPUTE,
            pipeline.layout,
            0,
            &[self.set],
            &[],
        );
        self.device
            .cmd_dispatch(cmd, self.triangle_count.div_ceil(64), 1, 1);
    }

    pub(super) unsafe fn destroy(self, mem: &mut VulkanMemoryManager) {
        self.device.destroy_descriptor_pool(self.pool, None);
        mem.free_buffer_immediate(&self.device, self.params);
        mem.free_buffer_immediate(&self.device, self.indices);
    }

    pub(super) fn buffer_bytes(&self) -> u64 {
        self.indices.size + self.params.size
    }
}
