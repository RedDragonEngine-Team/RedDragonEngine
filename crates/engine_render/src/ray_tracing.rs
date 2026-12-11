//! DragonRTX — Vulkan GPU Capability Auto-Detection, Hardware Ray Tracing Extension Probe,
//! and BLAS/TLAS Acceleration Structure Lifecycle Manager (`engine_render::ray_tracing`).
//!
//! Automatically inspects the real Vulkan physical device (e.g. NVIDIA GeForce RTX 3060),
//! VRAM budget, driver version, ray tracing / ray query / mesh shader extensions, and
//! provides clean fallback metadata for AMD, Intel, and non-RT GPUs without mandatory
//! vendor SDK dependencies in the Rust core.

use ash::vk;
use glam::{Mat4, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::ffi::CStr;

/// Auto-detected hardware & Vulkan 1.3 / RTX capability report.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpuCapabilitiesReport {
    pub detected_vulkan: bool,
    pub device_name: String,
    pub vendor_name: String,
    pub vendor_id: u32,
    pub device_type: String,
    pub vram_mb: u64,
    pub vulkan_api_version: String,
    pub driver_version_raw: u32,
    pub supports_ray_tracing_pipeline: bool,
    pub supports_ray_query: bool,
    pub supports_acceleration_structure: bool,
    pub supports_deferred_host_ops: bool,
    pub supports_buffer_device_address: bool,
    pub supports_mesh_shader: bool,
    pub supports_compute_queue: bool,
    pub supports_dlss_sr_capable_hw: bool,
    /// Explicitly false on RTX 30-series (Ampere lacks Ada Optical Flow Accelerator for DLSS 3 FG).
    pub supports_dlss_frame_gen_hw: bool,
    pub max_image_dimension_2d: u32,
    pub timestamp_period_ns: f32,
    pub recommended_profile: String,
}

impl Default for GpuCapabilitiesReport {
    fn default() -> Self {
        Self {
            detected_vulkan: false,
            device_name: "Software/Headless Fallback".into(),
            vendor_name: "Generic".into(),
            vendor_id: 0,
            device_type: "Other".into(),
            vram_mb: 0,
            vulkan_api_version: "0.0.0".into(),
            driver_version_raw: 0,
            supports_ray_tracing_pipeline: false,
            supports_ray_query: false,
            supports_acceleration_structure: false,
            supports_deferred_host_ops: false,
            supports_buffer_device_address: false,
            supports_mesh_shader: false,
            supports_compute_queue: false,
            supports_dlss_sr_capable_hw: false,
            supports_dlss_frame_gen_hw: false,
            max_image_dimension_2d: 4096,
            timestamp_period_ns: 1.0,
            recommended_profile: "Low".into(),
        }
    }
}

/// Probes the live Vulkan physical device on this workstation (gracefully returns fallback if headless).
pub fn probe_vulkan_hardware() -> GpuCapabilitiesReport {
    let entry = match unsafe { ash::Entry::load() } {
        Ok(e) => e,
        Err(_) => return GpuCapabilitiesReport::default(),
    };
    let app_info = vk::ApplicationInfo::default()
        .application_name(c"RedDragonEngine_Probe")
        .api_version(vk::make_api_version(0, 1, 3, 0));
    let create_info = vk::InstanceCreateInfo::default().application_info(&app_info);
    let instance = match unsafe { entry.create_instance(&create_info, None) } {
        Ok(i) => i,
        Err(_) => return GpuCapabilitiesReport::default(),
    };

    let mut report = GpuCapabilitiesReport::default();
    if let Ok(pdevices) = unsafe { instance.enumerate_physical_devices() } {
        let mut best_score = -1i32;
        for pd in pdevices {
            let props = unsafe { instance.get_physical_device_properties(pd) };
            let score = match props.device_type {
                vk::PhysicalDeviceType::DISCRETE_GPU => 3,
                vk::PhysicalDeviceType::INTEGRATED_GPU => 2,
                _ => 1,
            };
            if score <= best_score {
                continue;
            }
            best_score = score;

            let name = unsafe { CStr::from_ptr(props.device_name.as_ptr()) }
                .to_string_lossy()
                .into_owned();
            let vendor_name = match props.vendor_id {
                0x10DE => "NVIDIA",
                0x1002 => "AMD",
                0x8086 => "Intel",
                0x106B => "Apple",
                _ => "Other",
            }
            .to_string();
            let device_type = match props.device_type {
                vk::PhysicalDeviceType::DISCRETE_GPU => "DiscreteGPU",
                vk::PhysicalDeviceType::INTEGRATED_GPU => "IntegratedGPU",
                vk::PhysicalDeviceType::VIRTUAL_GPU => "VirtualGPU",
                vk::PhysicalDeviceType::CPU => "CPU",
                _ => "Other",
            }
            .to_string();

            let mem = unsafe { instance.get_physical_device_memory_properties(pd) };
            let mut vram_bytes = 0u64;
            for i in 0..mem.memory_heap_count as usize {
                let heap = mem.memory_heaps[i];
                if heap.flags.contains(vk::MemoryHeapFlags::DEVICE_LOCAL) {
                    vram_bytes = vram_bytes.max(heap.size);
                }
            }

            let exts =
                unsafe { instance.enumerate_device_extension_properties(pd) }.unwrap_or_default();
            let has_ext = |target: &str| {
                exts.iter().any(|e| {
                    let s = unsafe { CStr::from_ptr(e.extension_name.as_ptr()) }.to_string_lossy();
                    s == target
                })
            };

            let rt_pipe = has_ext("VK_KHR_ray_tracing_pipeline");
            let rt_query = has_ext("VK_KHR_ray_query");
            let accel = has_ext("VK_KHR_acceleration_structure");
            let def_ops = has_ext("VK_KHR_deferred_host_operations");
            let bda = has_ext("VK_KHR_buffer_device_address")
                || vk::api_version_minor(props.api_version) >= 2;
            let mesh_sh = has_ext("VK_EXT_mesh_shader");

            let qfamilies = unsafe { instance.get_physical_device_queue_family_properties(pd) };
            let supports_compute = qfamilies
                .iter()
                .any(|q| q.queue_flags.contains(vk::QueueFlags::COMPUTE));

            let low_name = name.to_lowercase();
            let is_nvidia_rtx = props.vendor_id == 0x10DE && low_name.contains("rtx");
            // Strictly honor Mandato 21 §57: RTX 30-series (Ampere) supports DLSS SR/RR, NOT DLSS 3 FG!
            let is_ada_or_newer = is_nvidia_rtx
                && (low_name.contains("40") || low_name.contains("50") || low_name.contains("ada"));

            let recommended = if rt_pipe && accel && vram_bytes >= 6 * 1024 * 1024 * 1024 {
                "RtxHybrid"
            } else if props.device_type == vk::PhysicalDeviceType::DISCRETE_GPU {
                "High"
            } else {
                "Low"
            };

            report = GpuCapabilitiesReport {
                detected_vulkan: true,
                device_name: name,
                vendor_name,
                vendor_id: props.vendor_id,
                device_type,
                vram_mb: vram_bytes / (1024 * 1024),
                vulkan_api_version: format!(
                    "{}.{}.{}",
                    vk::api_version_major(props.api_version),
                    vk::api_version_minor(props.api_version),
                    vk::api_version_patch(props.api_version)
                ),
                driver_version_raw: props.driver_version,
                supports_ray_tracing_pipeline: rt_pipe,
                supports_ray_query: rt_query,
                supports_acceleration_structure: accel,
                supports_deferred_host_ops: def_ops,
                supports_buffer_device_address: bda,
                supports_mesh_shader: mesh_sh,
                supports_compute_queue: supports_compute,
                supports_dlss_sr_capable_hw: is_nvidia_rtx,
                supports_dlss_frame_gen_hw: is_ada_or_newer,
                max_image_dimension_2d: props.limits.max_image_dimension2_d,
                timestamp_period_ns: props.limits.timestamp_period,
                recommended_profile: recommended.into(),
            };
        }
    }

    unsafe { instance.destroy_instance(None) };
    report
}

/// Bottom-Level Acceleration Structure (BLAS) metadata entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlasEntry {
    pub mesh_key: String,
    pub triangle_count: u32,
    pub is_dynamic: bool,
    pub compacted_bytes: u64,
    pub dirty: bool,
}

/// Top-Level Acceleration Structure (TLAS) instance entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TlasInstance {
    pub instance_id: u32,
    pub mesh_key: String,
    pub transform: [f32; 16],
    pub mask: u8,
    pub casts_rt_shadows: bool,
}

/// Manages BLAS/TLAS updates (incremental refit vs full rebuild) and ray budgets.
#[derive(Debug, Default, Clone)]
pub struct RayTracingSceneManager {
    pub capabilities: GpuCapabilitiesReport,
    pub blas_cache: HashMap<String, BlasEntry>,
    pub tlas_instances: Vec<TlasInstance>,
    pub scratch_budget_mb: u64,
    pub refits_count: u64,
    pub rebuilds_count: u64,
}

impl RayTracingSceneManager {
    pub fn new_probed() -> Self {
        let caps = probe_vulkan_hardware();
        let scratch = (caps.vram_mb / 32).clamp(32, 256);
        Self {
            capabilities: caps,
            blas_cache: HashMap::new(),
            tlas_instances: Vec::new(),
            scratch_budget_mb: scratch,
            refits_count: 0,
            rebuilds_count: 0,
        }
    }

    pub fn hardware_rt_ready(&self) -> bool {
        self.capabilities.supports_acceleration_structure
            && (self.capabilities.supports_ray_query
                || self.capabilities.supports_ray_tracing_pipeline)
    }

    pub fn register_blas(&mut self, mesh_key: impl Into<String>, triangles: u32, is_dynamic: bool) {
        let key = mesh_key.into();
        let bytes = (triangles as u64).saturating_mul(if is_dynamic { 96 } else { 52 });
        self.blas_cache.insert(
            key.clone(),
            BlasEntry {
                mesh_key: key,
                triangle_count: triangles,
                is_dynamic,
                compacted_bytes: bytes,
                dirty: true,
            },
        );
    }

    /// Updates TLAS incrementally (refits dynamic BLASes instead of rebuilding static geometry).
    pub fn sync_tlas(&mut self, instances: Vec<(u32, String, Mat4, u8, bool)>) -> (u32, u32) {
        let mut refitted = 0u32;
        let mut rebuilt = 0u32;
        for b in self.blas_cache.values_mut() {
            if b.dirty {
                if b.is_dynamic {
                    refitted += 1;
                    self.refits_count += 1;
                } else {
                    rebuilt += 1;
                    self.rebuilds_count += 1;
                }
                b.dirty = false;
            }
        }
        self.tlas_instances = instances
            .into_iter()
            .map(|(id, mesh_key, m, mask, sh)| TlasInstance {
                instance_id: id,
                mesh_key,
                transform: m.to_cols_array(),
                mask,
                casts_rt_shadows: sh,
            })
            .collect();
        (refitted, rebuilt)
    }

    pub fn total_blas_vram_bytes(&self) -> u64 {
        self.blas_cache.values().map(|b| b.compacted_bytes).sum()
    }

    /// Evaluates a world-space occlusion/reflection ray against a list of AABBs (software fallback
    /// for GPUs without `VK_KHR_ray_query` or headless verification).
    pub fn trace_aabb_ray_fallback(
        origin: Vec3,
        dir: Vec3,
        max_dist: f32,
        aabbs: &[(Vec3, Vec3)],
    ) -> Option<(usize, f32)> {
        let inv = Vec3::new(
            if dir.x.abs() > 1e-6 { 1.0 / dir.x } else { 1e9 },
            if dir.y.abs() > 1e-6 { 1.0 / dir.y } else { 1e9 },
            if dir.z.abs() > 1e-6 { 1.0 / dir.z } else { 1e9 },
        );
        let mut best_t = max_dist;
        let mut best_idx = None;
        for (i, &(bmin, bmax)) in aabbs.iter().enumerate() {
            let t0 = (bmin - origin) * inv;
            let t1 = (bmax - origin) * inv;
            let tmin = t0.min(t1).max_element().max(1e-4);
            let tmax = t0.max(t1).min_element().min(best_t);
            if tmax >= tmin {
                best_t = tmin;
                best_idx = Some(i);
            }
        }
        best_idx.map(|i| (i, best_t))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_vulkan_gpu_probe_and_blas_tlas_incremental_refit() {
        let mut mgr = RayTracingSceneManager::new_probed();
        // Probe must never panic on any GPU or headless CI
        assert!(!mgr.capabilities.device_name.is_empty());
        mgr.register_blas("static_palermo_block", 12_000, false);
        mgr.register_blas("dynamic_character", 8_500, true);
        let (refit1, rebuild1) = mgr.sync_tlas(vec![
            (1, "static_palermo_block".into(), Mat4::IDENTITY, 0xFF, true),
            (
                2,
                "dynamic_character".into(),
                Mat4::from_translation(Vec3::X * 2.0),
                0xFF,
                true,
            ),
        ]);
        assert_eq!(refit1, 1);
        assert_eq!(rebuild1, 1);
        // Second frame with no dirty static BLAS: zero rebuilds!
        let (refit2, rebuild2) = mgr.sync_tlas(vec![(
            1,
            "static_palermo_block".into(),
            Mat4::IDENTITY,
            0xFF,
            true,
        )]);
        assert_eq!(refit2, 0);
        assert_eq!(rebuild2, 0);
        assert!(mgr.total_blas_vram_bytes() > 0);
    }
}
