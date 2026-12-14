use super::*;
use crate::gpu_skinning::{
    GpuSkinningUniform, PackedSkinWeight, GPU_SKINNING_COMPUTE_WGSL, MAX_GPU_MORPH_TARGETS,
    MAX_SKIN_BONES, SKIN_POSITION_STRIDE,
};
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex, Weak};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SkinningMode {
    #[default]
    Auto,
    Cpu,
    Gpu,
}

impl SkinningMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Cpu => "CPU",
            Self::Gpu => "GPU (with fallback)",
        }
    }

    pub(super) fn from_environment() -> Self {
        match std::env::var("RDE_SKINNING").as_deref() {
            Ok("cpu") => Self::Cpu,
            Ok("gpu") => Self::Gpu,
            _ => Self::Auto,
        }
    }
}

#[derive(Clone, Copy, Default)]
pub struct ComputeSkinningStats {
    pub meshes: usize,
    pub dispatches: usize,
    pub vertices: usize,
    pub dispatched_vertices: usize,
    pub palette_matrices: usize,
    pub buffer_bytes: u64,
    pub shared_source_bindings: usize,
    pub record_cpu_ms: f64,
}

/// Selects the backend on sustained workload changes, never during a submitted frame.
/// The defaults leave one 21k-vertex Remy on CPU and move crowds to Vulkan compute.
#[derive(Default)]
pub(super) struct AutoSkinning {
    vertices: usize,
    stable_frames: u8,
    prefers_gpu: bool,
}

impl AutoSkinning {
    const ENTER_GPU: usize = 40_000;
    const LEAVE_GPU: usize = 28_000;
    const STABLE_FRAMES: u8 = 12;

    fn observe(&mut self, vertices: usize) {
        self.vertices = self.vertices.saturating_add(vertices);
    }

    fn finish_frame(&mut self, auto: bool) {
        let vertices = std::mem::take(&mut self.vertices);
        if !auto {
            self.stable_frames = 0;
            return;
        }
        let switch = if self.prefers_gpu {
            vertices < Self::LEAVE_GPU
        } else {
            vertices >= Self::ENTER_GPU
        };
        if switch {
            self.stable_frames += 1;
            if self.stable_frames >= Self::STABLE_FRAMES {
                self.prefers_gpu = !self.prefers_gpu;
                self.stable_frames = 0;
            }
        } else {
            self.stable_frames = 0;
        }
    }
}

const BINDINGS: [vk::DescriptorType; 6] = [
    vk::DescriptorType::UNIFORM_BUFFER,
    vk::DescriptorType::STORAGE_BUFFER,
    vk::DescriptorType::STORAGE_BUFFER,
    vk::DescriptorType::STORAGE_BUFFER,
    vk::DescriptorType::UNIFORM_BUFFER,
    vk::DescriptorType::STORAGE_BUFFER,
];

pub(super) struct ComputeSkinningPipeline {
    device: ash::Device,
    descriptors: vk::DescriptorSetLayout,
    pub(super) layout: vk::PipelineLayout,
    pub(super) pipeline: vk::Pipeline,
}

impl ComputeSkinningPipeline {
    unsafe fn new(device: &ash::Device, cache: vk::PipelineCache) -> Result<Self> {
        let bindings: Vec<_> = BINDINGS
            .into_iter()
            .enumerate()
            .map(|(index, kind)| {
                vk::DescriptorSetLayoutBinding::default()
                    .binding(index as u32)
                    .descriptor_count(1)
                    .descriptor_type(kind)
                    .stage_flags(vk::ShaderStageFlags::COMPUTE)
            })
            .collect();
        let descriptors = device.create_descriptor_set_layout(
            &vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings),
            None,
        )?;
        match live_passes::create_compute_pipeline(
            device,
            GPU_SKINNING_COMPUTE_WGSL,
            "cs_skin_mesh",
            descriptors,
            cache,
        ) {
            Ok((layout, pipeline)) => Ok(Self {
                device: device.clone(),
                descriptors,
                layout,
                pipeline,
            }),
            Err(error) => {
                device.destroy_descriptor_set_layout(descriptors, None);
                Err(error)
            }
        }
    }
}

impl Drop for ComputeSkinningPipeline {
    fn drop(&mut self) {
        unsafe {
            self.device.destroy_pipeline(self.pipeline, None);
            self.device.destroy_pipeline_layout(self.layout, None);
            self.device
                .destroy_descriptor_set_layout(self.descriptors, None);
        }
    }
}

fn compact_weights(data: &MeshData) -> Option<(Vec<usize>, Vec<PackedSkinWeight>)> {
    if data.vertices.is_empty() || data.morph_targets.len() > MAX_GPU_MORPH_TARGETS {
        return None;
    }
    let secondary = &data.secondary_skin_weights;
    if data.skin_weights.is_empty() && secondary.is_empty() && !data.morph_targets.is_empty() {
        return Some((
            Vec::new(),
            vec![PackedSkinWeight::zeroed(); data.vertices.len()],
        ));
    }
    if data.skin_weights.len() != data.vertices.len()
        || (!secondary.is_empty() && secondary.len() != data.vertices.len())
    {
        return None;
    }
    let mut joints = Vec::new();
    let mut weights = Vec::with_capacity(data.skin_weights.len() + secondary.len());
    for (i, vertex) in data.skin_weights.iter().enumerate() {
        let sets = std::iter::once(vertex).chain(secondary.get(i));
        let all_weights = sets.clone().flat_map(|set| set.weights);
        let sum: f32 = all_weights.clone().sum();
        if !sum.is_finite() || sum <= 0.0 || all_weights.clone().any(|w| w < 0.0) {
            return None;
        }
        for set in sets {
            let mut packed = PackedSkinWeight::zeroed();
            for (index, (&joint, &weight)) in set.joints.iter().zip(&set.weights).enumerate() {
                if weight == 0.0 {
                    continue;
                }
                let joint = usize::from(joint);
                let slot = match joints.iter().position(|&other| other == joint) {
                    Some(slot) => slot,
                    None if joints.len() < MAX_SKIN_BONES => {
                        joints.push(joint);
                        joints.len() - 1
                    }
                    None => return None,
                };
                packed.joints |= (slot as u32) << (8 * index);
                packed.weights[index] = weight / sum;
            }
            weights.push(packed);
        }
    }
    Some((joints, weights))
}

#[derive(Default)]
pub(super) struct SkinSourceCache {
    sources: Mutex<HashMap<u64, Weak<SkinSource>>>,
}

struct SkinSource {
    device: ash::Device,
    buffer: Option<GpuBuffer>,
    bytes: Box<[u8]>,
}

impl Drop for SkinSource {
    fn drop(&mut self) {
        if let Some(buffer) = self.buffer.take() {
            unsafe { destroy_buffer(&self.device, buffer) };
        }
    }
}

pub(super) struct ComputeSkinMesh {
    device: ash::Device,
    pool: vk::DescriptorPool,
    sets: Vec<vk::DescriptorSet>,
    rest_source: Option<Arc<SkinSource>>,
    weights: Option<Arc<SkinSource>>,
    slots: [ComputeSlot; MAX_FRAMES_IN_FLIGHT],
    previous_position_bytes: u64,
    ray_vertex_input: bool,
    morph_count: usize,
    secondary_weights: bool,
    joints: Vec<usize>,
    latest: GpuSkinningUniform,
    revision: u64,
    submitted: Option<(u64, GpuSkinningUniform)>,
    slot_poses: [Option<(u64, u64)>; MAX_FRAMES_IN_FLIGHT],
}

#[derive(Default)]
struct ComputeSlot {
    palette: Option<GpuBuffer>,
    output: Option<GpuBuffer>,
    previous_palette: Option<GpuBuffer>,
    previous_output: Option<GpuBuffer>,
}

impl ComputeSlot {
    fn buffers(&self) -> [&GpuBuffer; 4] {
        [
            self.palette.as_ref().unwrap(),
            self.output.as_ref().unwrap(),
            self.previous_palette.as_ref().unwrap(),
            self.previous_output.as_ref().unwrap(),
        ]
    }

    fn buffer_bytes(&self) -> u64 {
        [
            &self.palette,
            &self.output,
            &self.previous_palette,
            &self.previous_output,
        ]
        .into_iter()
        .filter_map(Option::as_ref)
        .map(|buffer| buffer.size)
        .sum()
    }

    unsafe fn clear(&mut self, device: &ash::Device) {
        for buffer in [
            self.palette.take(),
            self.output.take(),
            self.previous_palette.take(),
            self.previous_output.take(),
        ]
        .into_iter()
        .flatten()
        {
            destroy_buffer(device, buffer);
        }
    }
}

impl ComputeSkinMesh {
    unsafe fn new(
        renderer: &VulkanRenderer,
        rest_vertices: &[engine_core::mesh::Vertex],
        joints: Vec<usize>,
        weights: &[PackedSkinWeight],
        morphs: &[engine_core::mesh::MorphTargetDelta],
        vertex_count: usize,
    ) -> Result<Self> {
        let device = &renderer.device;
        let frames = MAX_FRAMES_IN_FLIGHT as u32;
        let sizes = [
            vk::DescriptorPoolSize::default()
                .ty(vk::DescriptorType::UNIFORM_BUFFER)
                .descriptor_count(2 * frames),
            vk::DescriptorPoolSize::default()
                .ty(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(4 * frames),
        ];
        let mut mesh = Self {
            device: device.clone(),
            pool: device.create_descriptor_pool(
                &vk::DescriptorPoolCreateInfo::default()
                    .pool_sizes(&sizes)
                    .max_sets(frames),
                None,
            )?,
            sets: Vec::new(),
            rest_source: None,
            weights: None,
            slots: Default::default(),
            previous_position_bytes: vertex_count as u64 * u64::from(SKIN_POSITION_STRIDE),
            ray_vertex_input: renderer.rtx_dynamic_geometry,
            morph_count: morphs.len(),
            secondary_weights: weights.len() > vertex_count,
            joints,
            latest: GpuSkinningUniform::identity(),
            revision: 0,
            submitted: None,
            slot_poses: Default::default(),
        };
        let instance = &renderer.instance;
        let pd = renderer.physical_device;
        let mut with_morphs = Vec::new();
        let mut bytes = bytemuck::cast_slice(weights);
        if !morphs.is_empty() {
            with_morphs.extend_from_slice(bytes);
            for morph in morphs {
                for deltas in [&morph.position_deltas, &morph.normal_deltas] {
                    anyhow::ensure!(
                        (deltas.is_empty() || deltas.len() == vertex_count)
                            && deltas.iter().flatten().all(|value| value.is_finite()),
                        "Invalid GPU morph delta stream"
                    );
                }
                for index in 0..vertex_count {
                    let position = morph
                        .position_deltas
                        .get(index)
                        .copied()
                        .unwrap_or([0.0; 3]);
                    let normal = morph.normal_deltas.get(index).copied().unwrap_or([0.0; 3]);
                    with_morphs.extend_from_slice(bytemuck::bytes_of(&position));
                    with_morphs.extend_from_slice(bytemuck::bytes_of(&normal));
                }
            }
            bytes = &with_morphs;
        }
        mesh.rest_source = Some(renderer.compute_skin_source(bytemuck::cast_slice(rest_vertices))?);
        mesh.weights = Some(renderer.compute_skin_source(bytes)?);
        let layout = renderer.compute_skinning.as_ref().unwrap().descriptors;
        mesh.sets = device.allocate_descriptor_sets(
            &vk::DescriptorSetAllocateInfo::default()
                .descriptor_pool(mesh.pool)
                .set_layouts(&[layout; MAX_FRAMES_IN_FLIGHT]),
        )?;
        for slot in 0..renderer.active_frames_in_flight {
            mesh.allocate_slot(instance, pd, slot)?;
        }
        Ok(mesh)
    }

    unsafe fn allocate_slot(
        &mut self,
        instance: &ash::Instance,
        pd: vk::PhysicalDevice,
        index: usize,
    ) -> Result<()> {
        let device = &self.device;
        let slot = &mut self.slots[index];
        if slot.output.is_some() {
            return Ok(());
        }
        let set = self.sets[index];
        let rest_buf = self.rest_source.as_ref().unwrap().buffer.as_ref().unwrap();
        let weights = self.weights.as_ref().unwrap().buffer.as_ref().unwrap();
        let palette_size = std::mem::size_of::<GpuSkinningUniform>() as u64;
        let output_usage = vk::BufferUsageFlags::STORAGE_BUFFER
            | vk::BufferUsageFlags::VERTEX_BUFFER
            | vk::BufferUsageFlags::TRANSFER_SRC;
        let current_usage = if self.ray_vertex_input {
            output_usage
                | vk::BufferUsageFlags::SHADER_DEVICE_ADDRESS
                | vk::BufferUsageFlags::ACCELERATION_STRUCTURE_BUILD_INPUT_READ_ONLY_KHR
        } else {
            output_usage
        };
        let result = (|| {
            slot.palette = Some(create_buffer(
                instance,
                pd,
                device,
                palette_size,
                vk::BufferUsageFlags::UNIFORM_BUFFER,
            )?);
            slot.previous_palette = Some(create_buffer(
                instance,
                pd,
                device,
                palette_size,
                vk::BufferUsageFlags::UNIFORM_BUFFER,
            )?);
            slot.output = Some(create_buffer_with_memory(
                instance,
                pd,
                device,
                rest_buf.size,
                current_usage,
                vk::MemoryPropertyFlags::DEVICE_LOCAL,
            )?);
            slot.previous_output = Some(create_buffer_with_memory(
                instance,
                pd,
                device,
                self.previous_position_bytes,
                output_usage,
                vk::MemoryPropertyFlags::DEVICE_LOCAL,
            )?);
            let [palette, output, previous_palette, previous_output] = slot.buffers();
            let buffers = [
                palette.buffer,
                rest_buf.buffer,
                weights.buffer,
                output.buffer,
                previous_palette.buffer,
                previous_output.buffer,
            ];
            let infos = buffers.map(|buffer| {
                [vk::DescriptorBufferInfo::default()
                    .buffer(buffer)
                    .range(vk::WHOLE_SIZE)]
            });
            let writes: Vec<_> = BINDINGS
                .into_iter()
                .zip(&infos)
                .enumerate()
                .map(|(index, (kind, info))| {
                    vk::WriteDescriptorSet::default()
                        .dst_set(set)
                        .dst_binding(index as u32)
                        .descriptor_type(kind)
                        .buffer_info(info)
                })
                .collect();
            device.update_descriptor_sets(&writes, &[]);
            Ok(())
        })();
        if result.is_err() {
            slot.clear(device);
        }
        result
    }

    unsafe fn trim_slots(&mut self, active: usize) {
        for index in active..MAX_FRAMES_IN_FLIGHT {
            self.slots[index].clear(&self.device);
            self.slot_poses[index] = None;
        }
    }

    fn set_pose(&mut self, matrices: &[Mat4], count: u32, morph_weights: &[f32]) -> bool {
        let mut palette = [Mat4::IDENTITY; MAX_SKIN_BONES];
        for (&joint, target) in self.joints.iter().zip(&mut palette) {
            let Some(&matrix) = matrices.get(joint).filter(|matrix| matrix.is_finite()) else {
                return false;
            };
            *target = matrix;
        }
        let mut latest = GpuSkinningUniform::for_compute(&palette[..self.joints.len()], count)
            .expect("compacted palette within compute limit");
        if std::env::var_os("RDE_DISABLE_GPU_DQS").is_none() {
            latest.enable_dqs_if_rigid(&palette[..self.joints.len()]);
        }
        latest.flags[3] = self.morph_count as u32;
        if self.secondary_weights {
            latest.flags[0] |= 2;
        }
        latest.morph_weights[..morph_weights.len()].copy_from_slice(morph_weights);
        if latest != self.latest {
            self.latest = latest;
            self.revision = self.revision.wrapping_add(1);
        }
        true
    }

    pub(super) fn buffer(&self, slot: usize) -> vk::Buffer {
        self.slots[slot].output.as_ref().unwrap().buffer
    }

    pub(super) fn previous_positions(&self, slot: usize) -> Option<vk::Buffer> {
        self.has_previous_motion()
            .then(|| self.slots[slot].previous_output.as_ref().unwrap().buffer)
    }

    fn pose_pair(&self) -> (u64, u64) {
        (
            self.revision,
            self.submitted.map_or(self.revision, |pose| pose.0),
        )
    }

    fn has_previous_motion(&self) -> bool {
        self.submitted
            .as_ref()
            .is_some_and(|pose| pose.0 != self.revision)
    }

    pub(super) unsafe fn record(
        &self,
        slot: usize,
        cmd: vk::CommandBuffer,
        layout: vk::PipelineLayout,
    ) -> Result<()> {
        let [palette, _, previous_palette, _] = self.slots[slot].buffers();
        // First GPU frame (or a backend switch) uses the current pose in both streams.
        let previous = self.submitted.as_ref().map_or(&self.latest, |pose| &pose.1);
        upload_to_buffer(&self.device, palette, bytemuck::bytes_of(&self.latest))?;
        upload_to_buffer(&self.device, previous_palette, bytemuck::bytes_of(previous))?;
        self.device.cmd_bind_descriptor_sets(
            cmd,
            vk::PipelineBindPoint::COMPUTE,
            layout,
            0,
            &[self.sets[slot]],
            &[],
        );
        self.device
            .cmd_dispatch(cmd, self.latest.flags[2].div_ceil(64), 1, 1);
        Ok(())
    }
}

impl Drop for ComputeSkinMesh {
    fn drop(&mut self) {
        unsafe {
            self.device.destroy_descriptor_pool(self.pool, None);
            for slot in &mut self.slots {
                slot.clear(&self.device);
            }
        }
    }
}

impl VulkanRenderer {
    unsafe fn compute_skin_source(&self, bytes: &[u8]) -> Result<Arc<SkinSource>> {
        let key = self.compute_skin_sources.as_ref().map(|cache| {
            let mut hash = std::collections::hash_map::DefaultHasher::new();
            bytes.hash(&mut hash);
            (cache, hash.finish())
        });
        if let Some((cache, digest)) = key {
            if let Some(source) = cache
                .sources
                .lock()
                .expect("skin source cache mutex poisoned")
                .get(&digest)
                .and_then(Weak::upgrade)
                .filter(|source| source.bytes.as_ref() == bytes)
            {
                return Ok(source);
            }
        }
        let source = Arc::new(SkinSource {
            device: self.device.clone(),
            buffer: Some(create_buffer(
                &self.instance,
                self.physical_device,
                &self.device,
                bytes.len() as u64,
                vk::BufferUsageFlags::STORAGE_BUFFER,
            )?),
            bytes: if key.is_some() {
                bytes.into()
            } else {
                Box::default()
            },
        });
        upload_to_buffer(&self.device, source.buffer.as_ref().unwrap(), bytes)?;
        if let Some((cache, digest)) = key {
            cache
                .sources
                .lock()
                .expect("skin source cache mutex poisoned")
                .insert(digest, Arc::downgrade(&source));
        }
        Ok(source)
    }

    /// Caller already waited for the entire device on the explicit pacing change.
    pub(super) unsafe fn resize_compute_skin_slots(&mut self, active: usize) -> Result<()> {
        let current = self.active_frames_in_flight;
        if active > current {
            let result = (|| {
                for mesh in self.mesh_cache.values_mut() {
                    if let Some(compute) = mesh.skin.as_mut().and_then(|skin| skin.compute.as_mut())
                    {
                        for index in current..active {
                            compute.allocate_slot(
                                &self.instance,
                                self.physical_device,
                                index,
                            )?;
                        }
                    }
                }
                Ok(())
            })();
            if result.is_ok() {
                return result;
            }
            self.trim_compute_skin_slots(current);
            return result;
        }
        self.trim_compute_skin_slots(active);
        Ok(())
    }

    unsafe fn trim_compute_skin_slots(&mut self, active: usize) {
        for mesh in self.mesh_cache.values_mut() {
            if let Some(compute) = mesh.skin.as_mut().and_then(|skin| skin.compute.as_mut()) {
                compute.trim_slots(active);
            }
        }
    }

    pub fn compute_skinning_stats(&self) -> ComputeSkinningStats {
        self.last_compute_skinning
    }

    pub fn auto_prefers_gpu_skinning(&self) -> bool {
        self.auto_skinning.prefers_gpu && !self.compute_skinning_unavailable
    }

    /// The CPU fallback output, if the most recent pose was generated on the CPU.
    pub fn queued_cpu_skin_vertices(&self, name: &str) -> Option<&[engine_core::mesh::Vertex]> {
        let skin = self.mesh_cache.get(name)?.skin.as_ref()?;
        (!skin.gpu_active && !skin.latest.is_empty()).then_some(skin.latest.as_slice())
    }

    /// Selects compute or the existing per-slot CPU upload for the same mesh.
    pub fn queue_skin_pose(&mut self, name: &str, data: &MeshData, matrices: &[Mat4]) -> bool {
        self.queue_skin_pose_with_morphs(name, data, matrices, &data.default_morph_weights)
    }

    /// Queue morph weights in mesh target order (empty means neutral morphs).
    /// Morphs affect both the current and previously submitted GPU pose.
    /// Optional CPU constraint pass after animation blending and IK. Explicit
    /// compute selection and morph targets keep their existing backend.
    pub fn queue_character_pose(
        &mut self,
        name: &str,
        data: &MeshData,
        matrices: &[Mat4],
        morph_weights: &[f32],
        limiter: Option<&mut engine_animation::player_skin::StrainLimiter>,
    ) -> bool {
        if self.skinning_mode != SkinningMode::Gpu && morph_weights.is_empty() {
            if let Some(limiter) = limiter {
                if let Some(out) = self.pending_skin_vertices(name, data.vertices.len()) {
                    // Use volume-preserving Dual Quaternion Skinning instead of LBS so joints never candy-wrapper collapse!
                    engine_animation::skinning::skin_vertices_dqs_into(data, matrices, out);
                    limiter.apply(out);
                    return true;
                }
            }
        }
        self.queue_skin_pose_with_morphs(name, data, matrices, morph_weights)
    }

    pub fn queue_skin_pose_with_morphs(
        &mut self,
        name: &str,
        data: &MeshData,
        matrices: &[Mat4],
        morph_weights: &[f32],
    ) -> bool {
        if (!morph_weights.is_empty() && morph_weights.len() != data.morph_targets.len())
            || !morph_weights.iter().all(|value| value.is_finite())
        {
            return false;
        }
        if self.skinning_mode == SkinningMode::Auto
            && !self.compute_skinning_unavailable
            && self.settings.rtx_production_mode == rtx_production::RtxProductionMode::Raster
        {
            if let Some(skin) = self
                .mesh_cache
                .get_mut(name)
                .and_then(|mesh| mesh.skin.as_mut())
            {
                if !skin.compute_unsupported
                    && data.morph_targets.len() <= MAX_GPU_MORPH_TARGETS
                    && data.vertices.len() <= self.max_compute_skin_vertices
                    && skin.auto_frame != Some(self.frame_counter)
                {
                    skin.auto_frame = Some(self.frame_counter);
                    self.auto_skinning.observe(data.vertices.len());
                }
            }
        }
        let wants_gpu = match self.skinning_mode {
            SkinningMode::Auto => {
                self.auto_prefers_gpu_skinning() || self.uses_rtx_dynamic_geometry()
            }
            SkinningMode::Cpu => false,
            SkinningMode::Gpu => true,
        };
        if wants_gpu && self.try_queue_compute_skin(name, data, matrices, morph_weights) {
            return true;
        }
        if let Some(output) = self.pending_skin_vertices(name, data.vertices.len()) {
            if morph_weights.is_empty() {
                engine_animation::skin_vertices_into(data, matrices, output);
            } else {
                engine_animation::skin_morphed_vertices_into(data, matrices, morph_weights, output);
            }
            true
        } else {
            false
        }
    }

    fn try_queue_compute_skin(
        &mut self,
        name: &str,
        data: &MeshData,
        matrices: &[Mat4],
        morph_weights: &[f32],
    ) -> bool {
        if self.skinning_mode == SkinningMode::Cpu
            || self.compute_skinning_unavailable
            || (self.settings.rtx_production_mode != rtx_production::RtxProductionMode::Raster
                && !self.uses_rtx_dynamic_geometry())
        {
            return false;
        }
        let Some(mesh) = self.mesh_cache.get(name) else {
            return false;
        };
        let Some(skin) = mesh.skin.as_ref() else {
            return false;
        };
        if skin.compute_unsupported
            || data.morph_targets.len() > MAX_GPU_MORPH_TARGETS
            || data.vertices.len() != skin.vertex_count
            || data.vertices.len() > self.max_compute_skin_vertices
            || (data.vertices.len() + data.secondary_skin_weights.len()) * 20
                + data.vertices.len() * 24 * data.morph_targets.len()
                > self.max_compute_skin_vertices * std::mem::size_of::<engine_core::mesh::Vertex>()
        {
            return false;
        }
        if skin.compute.is_none() {
            let Some((joints, weights)) = compact_weights(data) else {
                self.mesh_cache
                    .get_mut(name)
                    .unwrap()
                    .skin
                    .as_mut()
                    .unwrap()
                    .compute_unsupported = true;
                return false;
            };
            if self.compute_skinning.is_none() {
                match unsafe { ComputeSkinningPipeline::new(&self.device, self.pipeline_cache) } {
                    Ok(pipeline) => self.compute_skinning = Some(pipeline),
                    Err(error) => {
                        self.compute_skinning_unavailable = true;
                        eprintln!("Vulkan compute skinning unavailable: {error:#}");
                        return false;
                    }
                }
            }
            let result = unsafe {
                ComputeSkinMesh::new(
                    self,
                    &data.vertices,
                    joints,
                    &weights,
                    &data.morph_targets,
                    data.vertices.len(),
                )
            };
            let skin = self
                .mesh_cache
                .get_mut(name)
                .unwrap()
                .skin
                .as_mut()
                .unwrap();
            match result {
                Ok(compute) => skin.compute = Some(Box::new(compute)),
                Err(error) => {
                    skin.compute_unsupported = true;
                    eprintln!("Vulkan compute skinning fallback for {name}: {error:#}");
                    return false;
                }
            }
        }
        let skin = self
            .mesh_cache
            .get_mut(name)
            .unwrap()
            .skin
            .as_mut()
            .unwrap();
        let queued = skin.compute.as_mut().unwrap().set_pose(
            matrices,
            skin.vertex_count as u32,
            morph_weights,
        );
        if queued {
            if !skin.gpu_active && !skin.latest.is_empty() {
                skin.backend_history_cut = true;
            }
            skin.gpu_active = true;
        }
        queued
    }

    pub(super) unsafe fn record_compute_skinning(
        &mut self,
        slot: usize,
        cmd: vk::CommandBuffer,
        query: u32,
    ) -> Result<ComputeSkinningStats> {
        let mut stats = ComputeSkinningStats::default();
        let Some(pipeline) = &self.compute_skinning else {
            return Ok(stats);
        };
        let mut changed = false;
        let mut counted_sources = self
            .compute_skin_sources
            .as_ref()
            .map(|_| std::collections::HashSet::new());
        let started = std::time::Instant::now();
        for skin in self
            .mesh_cache
            .values()
            .filter_map(|mesh| mesh.skin.as_ref())
            .filter(|skin| skin.gpu_active)
        {
            let compute = skin.compute.as_ref().unwrap();
            if compute.slot_poses[slot] != Some(compute.pose_pair()) {
                if stats.dispatches == 0 {
                    self.device.cmd_write_timestamp(
                        cmd,
                        vk::PipelineStageFlags::TOP_OF_PIPE,
                        self.timestamp_query_pool,
                        query,
                    );
                    self.device.cmd_bind_pipeline(
                        cmd,
                        vk::PipelineBindPoint::COMPUTE,
                        pipeline.pipeline,
                    );
                }
                compute.record(slot, cmd, pipeline.layout)?;
                stats.dispatches += 1;
                stats.dispatched_vertices += skin.vertex_count;
            }
            changed |= compute.submitted.is_none() || compute.has_previous_motion();
            stats.meshes += 1;
            stats.vertices += skin.vertex_count;
            stats.palette_matrices += compute.joints.len();
            let weights = compute.weights.as_ref().unwrap().buffer.as_ref().unwrap();
            if counted_sources
                .as_mut()
                .is_none_or(|sources| sources.insert(weights.buffer))
            {
                stats.buffer_bytes += weights.size;
            } else {
                stats.shared_source_bindings += 1;
            }
            stats.buffer_bytes += compute
                .slots
                .iter()
                .map(ComputeSlot::buffer_bytes)
                .sum::<u64>();
        }
        if stats.dispatches != 0 {
            self.device.cmd_write_timestamp(
                cmd,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                self.timestamp_query_pool,
                query + 1,
            );
            let barrier = vk::MemoryBarrier::default()
                .src_access_mask(vk::AccessFlags::SHADER_WRITE)
                .dst_access_mask(vk::AccessFlags::VERTEX_ATTRIBUTE_READ);
            self.device.cmd_pipeline_barrier(
                cmd,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::PipelineStageFlags::VERTEX_INPUT,
                vk::DependencyFlags::empty(),
                &[barrier],
                &[],
                &[],
            );
        }
        if changed {
            self.shadow_cache.invalidate_all();
        }
        if stats.meshes != 0 {
            stats.record_cpu_ms = started.elapsed().as_secs_f64() * 1000.0;
        }
        Ok(stats)
    }

    pub(super) fn finish_compute_skinning(
        &mut self,
        slot: usize,
        stats: ComputeSkinningStats,
        dispatch_in_rtx: bool,
    ) {
        self.last_compute_skinning = stats;
        if self.frame_counter % 300 == 0 {
            if let Some(cache) = &self.compute_skin_sources {
                cache
                    .sources
                    .lock()
                    .expect("skin source cache mutex poisoned")
                    .retain(|_, source| source.strong_count() != 0);
            }
        }
        self.auto_skinning
            .finish_frame(self.skinning_mode == SkinningMode::Auto);
        for skin in self
            .mesh_cache
            .values_mut()
            .filter_map(|mesh| mesh.skin.as_mut())
        {
            skin.backend_history_cut = false;
            if !skin.gpu_active {
                continue;
            }
            let compute = skin.compute.as_mut().unwrap();
            compute.slot_poses[slot] = if dispatch_in_rtx {
                None
            } else {
                Some(compute.pose_pair())
            };
            compute.submitted = Some((compute.revision, compute.latest));
        }
    }

    pub(super) fn deactivate_compute_skinning(skin: &mut SkinVertexUpdates) {
        if skin.gpu_active {
            skin.backend_history_cut = true;
            skin.gpu_active = false;
            skin.compute.as_mut().unwrap().submitted = None;
            skin.previous_pose.clear();
            skin.latest.clear();
        }
    }

    /// Dispatches real GPU compute skinning (`ComputeSkinMesh` + `gpu_skinning.rs`) headlessly
    /// and reads back the GPU-computed `Vertex` buffer (positions & normals) to CPU.
    pub fn dispatch_compute_skinning_readback(
        &mut self,
        mesh: &MeshData,
        palette: &[Mat4],
        use_dqs: bool,
    ) -> Result<Vec<engine_core::mesh::Vertex>> {
        let (joints, weights) = compact_weights(mesh)
            .ok_or_else(|| anyhow::anyhow!("Mesh not eligible for GPU compute skinning"))?;
        if self.compute_skinning.is_none() {
            self.compute_skinning = Some(unsafe {
                ComputeSkinningPipeline::new(&self.device, self.pipeline_cache)?
            });
        }
        let mut csm = unsafe {
            ComputeSkinMesh::new(
                self,
                &mesh.vertices,
                joints,
                &weights,
                &mesh.morph_targets,
                mesh.vertices.len(),
            )?
        };
        let prev_dqs = std::env::var_os("RDE_DISABLE_GPU_DQS");
        if use_dqs {
            std::env::remove_var("RDE_DISABLE_GPU_DQS");
        } else {
            std::env::set_var("RDE_DISABLE_GPU_DQS", "1");
        }
        csm.set_pose(palette, mesh.vertices.len() as u32, &[]);
        match prev_dqs {
            Some(v) => std::env::set_var("RDE_DISABLE_GPU_DQS", v),
            None => std::env::remove_var("RDE_DISABLE_GPU_DQS"),
        }

        let vert_bytes =
            (mesh.vertices.len() * std::mem::size_of::<engine_core::mesh::Vertex>()) as u64;
        let staging = unsafe {
            create_buffer(
                &self.instance,
                self.physical_device,
                &self.device,
                vert_bytes,
                vk::BufferUsageFlags::TRANSFER_DST,
            )?
        };
        let pipeline = self.compute_skinning.as_ref().unwrap();
        unsafe {
            let cmd = self.device.allocate_command_buffers(
                &vk::CommandBufferAllocateInfo::default()
                    .command_pool(self.command_pool)
                    .level(vk::CommandBufferLevel::PRIMARY)
                    .command_buffer_count(1),
            )?[0];
            self.device.begin_command_buffer(
                cmd,
                &vk::CommandBufferBeginInfo::default()
                    .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
            )?;
            self.device.cmd_bind_pipeline(
                cmd,
                vk::PipelineBindPoint::COMPUTE,
                pipeline.pipeline,
            );
            csm.record(0, cmd, pipeline.layout)?;
            let barrier = vk::MemoryBarrier::default()
                .src_access_mask(vk::AccessFlags::SHADER_WRITE)
                .dst_access_mask(vk::AccessFlags::TRANSFER_READ);
            self.device.cmd_pipeline_barrier(
                cmd,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::PipelineStageFlags::TRANSFER,
                vk::DependencyFlags::empty(),
                &[barrier],
                &[],
                &[],
            );
            let out_buf = csm.buffer(0);
            let copy_region = vk::BufferCopy::default().size(vert_bytes);
            self.device
                .cmd_copy_buffer(cmd, out_buf, staging.buffer, &[copy_region]);
            let host_barrier = vk::MemoryBarrier::default()
                .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                .dst_access_mask(vk::AccessFlags::HOST_READ);
            self.device.cmd_pipeline_barrier(
                cmd,
                vk::PipelineStageFlags::TRANSFER,
                vk::PipelineStageFlags::HOST,
                vk::DependencyFlags::empty(),
                &[host_barrier],
                &[],
                &[],
            );
            self.device.end_command_buffer(cmd)?;
            let fence = self
                .device
                .create_fence(&vk::FenceCreateInfo::default(), None)?;
            let cmds = [cmd];
            self.device.queue_submit(
                self.graphics_queue,
                &[vk::SubmitInfo::default().command_buffers(&cmds)],
                fence,
            )?;
            self.device.wait_for_fences(&[fence], true, u64::MAX)?;
            self.device.destroy_fence(fence, None);
            self.device.free_command_buffers(self.command_pool, &[cmd]);

            let ptr = self.device.map_memory(
                staging.memory,
                0,
                vert_bytes,
                vk::MemoryMapFlags::empty(),
            )?;
            let slice = std::slice::from_raw_parts(
                ptr as *const engine_core::mesh::Vertex,
                mesh.vertices.len(),
            );
            let out = slice.to_vec();
            self.device.unmap_memory(staging.memory);
            self.device.destroy_buffer(staging.buffer, None);
            self.device.free_memory(staging.memory, None);
            self.retired_compute_skins.push((self.frame_counter, Box::new(csm)));
            Ok(out)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_core::mesh::SkinWeight;

    #[test]
    fn auto_skinning_waits_for_stable_workload_and_has_separate_thresholds() {
        let mut policy = AutoSkinning::default();
        for _ in 0..60 {
            policy.observe(21_459);
            policy.finish_frame(true);
        }
        assert!(!policy.prefers_gpu);
        for _ in 0..11 {
            policy.observe(42_918);
            policy.finish_frame(true);
        }
        assert!(!policy.prefers_gpu);
        policy.observe(42_918);
        policy.finish_frame(true);
        assert!(policy.prefers_gpu);
        for _ in 0..60 {
            policy.observe(32_000);
            policy.finish_frame(true);
        }
        assert!(policy.prefers_gpu);
        for _ in 0..12 {
            policy.observe(21_459);
            policy.finish_frame(true);
        }
        assert!(!policy.prefers_gpu);
    }

    #[test]
    fn compact_palette_keeps_sparse_joint_indices_and_normalizes_weights() {
        let mut mesh = MeshData::cube(1.0);
        mesh.skin_weights = vec![
            SkinWeight {
                joints: [114, 42, 511, 0],
                weights: [0.3, 0.2, 0.0, 0.0],
            };
            mesh.vertices.len()
        ];
        let (joints, weights) = compact_weights(&mesh).unwrap();
        assert_eq!(joints, [114, 42]);
        assert_eq!(weights[0].joints.to_le_bytes(), [0, 1, 0, 0]);
        assert!((weights[0].weights[0] - 0.6).abs() < 1e-6);
        assert!((weights[0].weights[1] - 0.4).abs() < 1e-6);
        mesh.skin_weights.fill(SkinWeight {
            joints: [114, 42, 6, 7],
            weights: [0.3, 0.2, 0.1, 0.1],
        });
        mesh.secondary_skin_weights = vec![
            SkinWeight {
                joints: [260, 261, 262, 263],
                weights: [0.1, 0.05, 0.1, 0.05],
            };
            mesh.vertices.len()
        ];
        let (joints, weights) = compact_weights(&mesh).unwrap();
        assert_eq!(joints, [114, 42, 6, 7, 260, 261, 262, 263]);
        assert_eq!(weights[1].joints.to_le_bytes(), [4, 5, 6, 7]);
        assert_eq!(weights.len(), 2 * mesh.vertices.len());
        assert!(
            (weights[0]
                .weights
                .iter()
                .chain(&weights[1].weights)
                .sum::<f32>()
                - 1.0)
                .abs()
                < 1e-6
        );
        mesh.secondary_skin_weights.clear();
        let source = mesh.vertices[0];
        mesh.vertices.resize(65, source);
        mesh.skin_weights = (0..65)
            .map(|joint| SkinWeight {
                joints: [joint, 0, 0, 0],
                weights: [1.0, 0.0, 0.0, 0.0],
            })
            .collect();
        assert!(compact_weights(&mesh).is_none());
    }
}
