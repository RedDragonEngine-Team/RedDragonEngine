//! Mandato 35 WS05, WS06, WS07, WS08, WS09, WS12 & WS30:
//! Canonical Unified Render Scene Representation, Geometric Camera Parity, Physical Material Semantics,
//! Photometric Light Extraction, BRDF Energy-Conservation Integrator & Image Quality Validation Suite 2.0.

use crate::color_grading::{srgb_to_linear_f32, ToneMapperKind};
use crate::physical_lighting::evaluate_light_component;
use engine_core::camera::Camera;
use engine_core::material::{Material, MaterialBlendMode, MaterialShadingModel};
use engine_core::world::{LightKind, World};
use glam::{Mat4, Vec2, Vec3, Vec4};
use serde::{Deserialize, Serialize};

/// Mandato 35 WS06: Single canonical camera & ray-generation rig shared across Raster, RTX, and Path Tracer.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CanonicalCameraRig {
    pub position: Vec3,
    pub target: Vec3,
    pub up: Vec3,
    pub forward: Vec3,
    pub right: Vec3,
    pub ortho_up: Vec3,
    pub vertical_fov_deg: f32,
    pub tan_half_vfov: f32,
    pub aspect: f32,
    pub near: f32,
    pub far: f32,
    pub width: u32,
    pub height: u32,
}

impl CanonicalCameraRig {
    pub fn from_camera(cam: &Camera, width: u32, height: u32) -> Self {
        let w = width.max(1);
        let h = height.max(1);
        let aspect = w as f32 / h as f32;
        let mut fwd = (cam.target - cam.position).normalize_or_zero();
        if fwd.length_squared() < 1e-6 {
            fwd = Vec3::NEG_Z;
        }
        let ref_up = if cam.up.length_squared() > 1e-6 && cam.up.normalize().dot(fwd).abs() < 0.999
        {
            cam.up.normalize()
        } else if fwd.y.abs() < 0.999 {
            Vec3::Y
        } else {
            Vec3::Z
        };
        let right = fwd.cross(ref_up).normalize();
        let ortho_up = right.cross(fwd).normalize();
        let vfov = cam.fov_degrees.clamp(5.0, 165.0);
        let tan_half_vfov = (vfov.to_radians() * 0.5).tan();
        Self {
            position: cam.position,
            target: cam.target,
            up: ref_up,
            forward: fwd,
            right,
            ortho_up,
            vertical_fov_deg: vfov,
            tan_half_vfov,
            aspect,
            near: cam.near.max(1e-3),
            far: cam.far.max(cam.near + 1.0),
            width: w,
            height: h,
        }
    }

    pub fn view_matrix(&self) -> Mat4 {
        Mat4::look_at_rh(self.position, self.position + self.forward, self.ortho_up)
    }

    /// Vulkan clip-space convention: right-handed view, Y-down clip (`proj.y_axis.y *= -1.0`), `[0, 1]` depth.
    pub fn projection_matrix_vulkan(&self) -> Mat4 {
        let mut p = Mat4::perspective_rh(
            self.vertical_fov_deg.to_radians(),
            self.aspect,
            self.near,
            self.far,
        );
        p.y_axis.y *= -1.0;
        p
    }

    /// Generates the primary world-space `(origin, unit_dir)` ray through continuous pixel sample
    /// `(sample_x, sample_y)` where pixel `(x, y)` center is `(x as f32 + 0.5, y as f32 + 0.5)` and `y = 0` is top.
    #[inline]
    pub fn generate_primary_ray(&self, sample_x: f32, sample_y: f32) -> (Vec3, Vec3) {
        let ndc_x = (sample_x / self.width as f32) * 2.0 - 1.0;
        let ndc_y = 1.0 - (sample_y / self.height as f32) * 2.0;
        let dir = (self.forward
            + self.right * (ndc_x * self.aspect * self.tan_half_vfov)
            + self.ortho_up * (ndc_y * self.tan_half_vfov))
            .normalize();
        (self.position, dir)
    }

    /// Projects a world-space point into Vulkan screen pixel coordinates `(px, py, ndc_depth_01)`.
    pub fn project_world_to_pixel(&self, world_pt: Vec3) -> Option<(Vec2, f32)> {
        let vp = self.projection_matrix_vulkan() * self.view_matrix();
        let clip = vp * Vec4::new(world_pt.x, world_pt.y, world_pt.z, 1.0);
        if clip.w <= 1e-6 {
            return None;
        }
        let ndc = clip.truncate() / clip.w;
        let px = (ndc.x * 0.5 + 0.5) * self.width as f32;
        let py = (ndc.y * 0.5 + 0.5) * self.height as f32;
        Some((Vec2::new(px, py), ndc.z))
    }
}

/// Mandato 35 WS07, WS09, WS11, WS16, WS17: Unified resolved material semantics across all 3 renderers.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CanonicalMaterialSemantic {
    pub linear_base_color: [f32; 3],
    pub dielectric_f0: [f32; 3],
    pub metallic: f32,
    pub effective_roughness: f32,
    pub linear_emissive: [f32; 3],
    pub ambient_occlusion: f32,
    pub opacity: f32,
    pub alpha_cutoff: f32,
    pub blend_mode: MaterialBlendMode,
    pub double_sided: bool,
    pub transmission: f32,
    pub ior: f32,
    pub thickness: f32,
    /// Beer-Lambert linear absorption coefficient `sigma_a` (`m^-1`) such that `T(d) = exp(-sigma_a * d)`.
    pub attenuation_sigma: [f32; 3],
    pub clearcoat: f32,
    pub clearcoat_roughness: f32,
    pub anisotropy: f32,
    pub anisotropy_rotation: f32,
    pub sheen_color: [f32; 3],
    pub sheen_roughness: f32,
    pub iridescence: f32,
    pub iridescence_ior: f32,
    pub iridescence_thickness_nm: f32,
    pub shading_model_code: u32,
    /// Compact Raster `alpha_params.w` bitfield (`bit0=sample_albedo, bit1=skip_normal, bit2=skip_mr, bit3=skip_emissive, bit4=packed_orm_ao`).
    pub raster_tex_skip_flags: u32,
}

impl CanonicalMaterialSemantic {
    pub fn from_material(m: &Material) -> Self {
        let decode_chan = |c: f32| -> f32 {
            if m.linear_color_factors {
                c.max(0.0)
            } else {
                srgb_to_linear_f32(c.clamp(0.0, 1.0))
            }
        };
        let linear_base_color = [
            decode_chan(m.base_color[0]),
            decode_chan(m.base_color[1]),
            decode_chan(m.base_color[2]),
        ];
        let linear_emissive = [
            decode_chan(m.emissive[0]) * m.emissive_strength.max(0.0),
            decode_chan(m.emissive[1]) * m.emissive_strength.max(0.0),
            decode_chan(m.emissive[2]) * m.emissive_strength.max(0.0),
        ];

        let ior = m.pbr_ext.ior.clamp(1.0, 2.6);
        let base_dielectric = ((ior - 1.0) / (ior + 1.0)).powi(2);
        let sf = m.pbr_ext.specular_factor.clamp(0.0, 1.0);
        let dielectric_f0 = if m.shading_model == MaterialShadingModel::Subsurface {
            [0.028, 0.028, 0.028]
        } else {
            [
                (base_dielectric * m.pbr_ext.specular_color[0]).min(1.0) * sf,
                (base_dielectric * m.pbr_ext.specular_color[1]).min(1.0) * sf,
                (base_dielectric * m.pbr_ext.specular_color[2]).min(1.0) * sf,
            ]
        };

        // WS16/WS17: Unified transparency vs transmission classification:
        // Explicit `KHR_materials_transmission` uses `pbr_ext.transmission`; legacy `Glass`/`Water` presets
        // with `Translucent` blend_mode and low roughness + low opacity infer physical dielectric transmission
        // only when `transmission` was left at 0 and `metallic < 0.1`.
        let mut transmission = m.pbr_ext.transmission.clamp(0.0, 1.0);
        if transmission <= 0.01
            && m.blend_mode == MaterialBlendMode::Translucent
            && m.metallic < 0.1
            && m.effective_roughness() <= 0.15
            && m.opacity < 0.75
        {
            transmission = (1.0 - m.opacity).clamp(0.25, 0.92);
        }

        let att_d = m.pbr_ext.attenuation_distance.max(1e-3);
        let sigma_chan = |c: f32| -> f32 {
            if att_d >= 999_999.0 {
                0.0
            } else {
                -(c.clamp(1e-4, 1.0).ln()) / att_d
            }
        };
        let attenuation_sigma = [
            sigma_chan(m.pbr_ext.attenuation_color[0]),
            sigma_chan(m.pbr_ext.attenuation_color[1]),
            sigma_chan(m.pbr_ext.attenuation_color[2]),
        ];

        let has_sheen = m.pbr_ext.sheen_color[0]
            .max(m.pbr_ext.sheen_color[1])
            .max(m.pbr_ext.sheen_color[2])
            > 0.05;
        let shading_model_code = match m.shading_model {
            MaterialShadingModel::DefaultLit => {
                if transmission > 0.05 {
                    10
                } else if m.pbr_ext.clearcoat > 0.05 && m.pbr_ext.iridescence > 0.05 {
                    12
                } else if m.pbr_ext.clearcoat > 0.05 {
                    2
                } else if m.pbr_ext.iridescence > 0.05 {
                    9
                } else if m.pbr_ext.anisotropy.abs() > 0.05 {
                    7
                } else if has_sheen {
                    8
                } else {
                    0
                }
            }
            MaterialShadingModel::Unlit => 1,
            MaterialShadingModel::ClearCoat => {
                if m.pbr_ext.iridescence > 0.05 {
                    12
                } else {
                    2
                }
            }
            MaterialShadingModel::Subsurface => 3,
            MaterialShadingModel::TwoSidedFoliage => 11,
            MaterialShadingModel::StylizedAnime => 4,
            MaterialShadingModel::SkyDome => 5,
        };

        let mut skip_flags = 0u32;
        if !m.linear_color_factors || m.albedo_texture.is_some() {
            skip_flags |= 1 << 0; // sample_albedo
        }
        if m.normal_texture.is_none() {
            skip_flags |= 1 << 1; // skip_normal_tex
        }
        if m.metallic_roughness_texture.is_none() {
            skip_flags |= 1 << 2; // skip_mr_tex
        }
        if m.emissive_texture.is_none() || m.emissive_strength <= 0.0 {
            skip_flags |= 1 << 3; // skip_emissive_tex
        }
        let has_packed_orm = m.metallic_roughness_texture.as_deref().is_some_and(|p| {
            let l = p.to_ascii_lowercase();
            l.contains("orm") || l.contains("arm") || m.pbr_ext.occlusion_texture.is_some()
        });
        if has_packed_orm {
            skip_flags |= 1 << 4; // mr_tex.r holds valid ORM Ambient Occlusion
        }

        Self {
            linear_base_color,
            dielectric_f0,
            metallic: m.metallic.clamp(0.0, 1.0),
            effective_roughness: m.effective_roughness().clamp(0.045, 1.0),
            linear_emissive,
            ambient_occlusion: m.ambient_occlusion.clamp(0.05, 1.0),
            opacity: m.opacity.clamp(0.0, 1.0),
            alpha_cutoff: m.alpha_cutoff.clamp(0.0, 1.0),
            blend_mode: m.blend_mode,
            double_sided: m.double_sided,
            transmission,
            ior,
            thickness: m.pbr_ext.thickness.max(0.0),
            attenuation_sigma,
            clearcoat: m.pbr_ext.clearcoat.clamp(0.0, 1.0),
            clearcoat_roughness: m.pbr_ext.clearcoat_roughness.clamp(0.045, 1.0),
            anisotropy: m.pbr_ext.anisotropy.clamp(-1.0, 1.0),
            anisotropy_rotation: m.pbr_ext.anisotropy_rotation,
            sheen_color: m.pbr_ext.sheen_color,
            sheen_roughness: m.pbr_ext.sheen_roughness.clamp(0.07, 1.0),
            iridescence: m.pbr_ext.iridescence.clamp(0.0, 1.0),
            iridescence_ior: m.pbr_ext.iridescence_ior.clamp(1.0, 2.5),
            iridescence_thickness_nm: m.pbr_ext.iridescence_thickness_nm.clamp(0.0, 1200.0),
            shading_model_code,
            raster_tex_skip_flags: skip_flags,
        }
    }
}

/// Mandato 35 WS12: Canonical punctual/directional light extracted identically for Raster, RTX & Path Tracer.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CanonicalPunctualLight {
    pub kind: LightKind,
    pub position: Vec3,
    /// Unit emission direction (`Spot` beam axis; for `Directional`, `to_light_dir = -emission_dir`).
    pub emission_dir: Vec3,
    /// Decoded linear RGB color (including Kelvin temperature tint when enabled).
    pub linear_color: Vec3,
    /// Scene-calibrated intensity matching `SCENE_WGSL` & `PersistentRtxEngine`.
    pub scene_intensity: f32,
    pub physical_mode: bool,
    pub range: f32,
    pub source_radius: f32,
    pub cos_inner: f32,
    pub cos_outer: f32,
    #[serde(default)]
    pub rect_size: [f32; 2],
    #[serde(default)]
    pub two_sided: bool,
    pub cast_shadows: bool,
}

impl CanonicalPunctualLight {
    /// One uniform sample on an analytic emitter. Intensity already includes
    /// the area (radiance times area), so 1/pdf_A cancels that conversion.
    pub fn sample_incident_at(&self, receiver: Vec3, uv: [f32; 2]) -> Option<(Vec3, f32, Vec3)> {
        let n = self.emission_dir;
        let [u, v] = uv;
        let (x, y) = match self.kind {
            LightKind::Rect => ((u - 0.5) * self.rect_size[0], (v - 0.5) * self.rect_size[1]),
            LightKind::Disk => {
                let r = u.sqrt() * self.source_radius;
                let (sin, cos) = (v * std::f32::consts::TAU).sin_cos();
                (r * cos, r * sin)
            }
            _ => return self.evaluate_incident_at(receiver),
        };
        let up = if n.y.abs() > 0.92 { Vec3::X } else { Vec3::Y };
        let t = up.cross(n).normalize_or_zero();
        let delta = self.position + t * x + n.cross(t) * y - receiver;
        let dist = delta.length();
        if dist <= 0.002 || dist >= self.range {
            return None;
        }
        let wi = delta / dist;
        let projected = -n.dot(wi);
        let cosine = if self.two_sided { projected.abs() } else { projected.max(0.0) };
        if cosine <= 0.0 {
            return None;
        }
        let q = dist / self.range;
        let attenuation = if self.physical_mode {
            // A finite uniform area has already been sampled. Softening the
            // distance by the emitter radius would count its size twice.
            (1.0 - q.powi(4)).powi(2) / delta.length_squared()
        } else {
            (1.0 - q).powi(2) * std::f32::consts::PI * 1.35 / (1.0 + 0.16 * delta.length_squared())
        };
        Some((wi, dist, self.linear_color * (self.scene_intensity * attenuation * cosine)))
    }

    /// Evaluates incident radiance `Li` and direction `wi` (surface -> light) + distance `dist` at `world_pos`,
    /// using the exact same attenuation law as `SCENE_WGSL` (`shaders.rs:1024-1063`).
    pub fn evaluate_incident_at(&self, world_pos: Vec3) -> Option<(Vec3, f32, Vec3)> {
        match self.kind {
            LightKind::Directional => {
                let wi = (-self.emission_dir).normalize_or_zero();
                if wi.length_squared() < 1e-6 {
                    return None;
                }
                let horizon_fade = ((wi.y + 0.08) / 0.16).clamp(0.0, 1.0);
                let horizon_smooth = horizon_fade * horizon_fade * (3.0 - 2.0 * horizon_fade);
                let li = self.linear_color
                    * (self.scene_intensity * std::f32::consts::PI * 1.15 * horizon_smooth);
                Some((wi, 1.0e5, li))
            }
            LightKind::Point
            | LightKind::Spot
            | LightKind::Rect
            | LightKind::Disk
            | LightKind::Sphere
            | LightKind::Tube => {
                let to_l = self.position - world_pos;
                let dist2 = to_l.length_squared();
                if dist2 < 1e-8 {
                    return None;
                }
                let dist = dist2.sqrt();
                if dist >= self.range {
                    return None;
                }
                let wi = to_l / dist;
                let mut att = if self.physical_mode {
                    let dr = (dist / self.range.max(0.05)).clamp(0.0, 1.0);
                    let dr2 = dr * dr;
                    let win = (1.0 - dr2 * dr2).max(0.0);
                    let sr = self.source_radius.max(0.02);
                    (win * win) / (dist2 + sr * sr)
                } else {
                    let fall = (1.0 - dist / self.range.max(0.05)).max(0.0);
                    (fall * fall) / (1.0 + 0.16 * dist2)
                };
                if self.kind == LightKind::Spot {
                    let cd = (-wi).dot(self.emission_dir);
                    let cone = ((cd - self.cos_outer)
                        / (self.cos_inner - self.cos_outer).max(1e-4))
                    .clamp(0.0, 1.0);
                    att *= cone * cone * (3.0 - 2.0 * cone);
                }
                if att <= 1e-6 {
                    return None;
                }
                let scale = if self.physical_mode {
                    self.scene_intensity * att
                } else {
                    self.scene_intensity * att * std::f32::consts::PI * 1.35
                };
                Some((wi, dist, self.linear_color * scale))
            }
            LightKind::SkyLight => None,
        }
    }
}

pub fn extract_canonical_lights(world: &World) -> Vec<CanonicalPunctualLight> {
    let mut out = Vec::new();
    for ent in world.entities.values() {
        if !ent.active {
            continue;
        }
        let Some(ref lc) = ent.light else { continue };
        if lc.kind == LightKind::SkyLight {
            continue;
        }
        let ev = evaluate_light_component(lc);
        let model = world.world_matrix(ent.id);
        let pos = model.w_axis.truncate();
        let mut emit_dir = model.transform_vector3(-Vec3::Z).normalize_or_zero();
        if emit_dir.length_squared() < 1e-6 {
            emit_dir = ent.transform.forward();
        }
        let outer = lc.outer_cone_deg.clamp(1.0, 89.5).to_radians();
        let inner = lc
            .inner_cone_deg
            .clamp(0.0, lc.outer_cone_deg - 0.5)
            .to_radians();
        out.push(CanonicalPunctualLight {
            kind: lc.kind,
            position: pos,
            emission_dir: emit_dir,
            linear_color: Vec3::from_array(ev.linear_color),
            scene_intensity: ev.intensity,
            physical_mode: ev.physical_mode,
            range: lc.radius.max(0.25),
            source_radius: ev.source_radius,
            cos_inner: inner.cos(),
            cos_outer: outer.cos(),
            rect_size: [lc.rect_width.max(0.1), lc.rect_height.max(0.1)],
            two_sided: lc.two_sided,
            cast_shadows: lc.cast_shadows,
        });
    }
    out
}

/// Mandato 35 WS30: Scientific Image Quality Validation Suite 2.0 with Pre-Flight Alignment Guards.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScientificComparisonDescriptor {
    pub width: u32,
    pub height: u32,
    pub cam_pos: [f32; 3],
    pub cam_target: [f32; 3],
    pub vertical_fov_deg: f32,
    pub exposure: f32,
    pub tone_mapper: ToneMapperKind,
    pub overlays_disabled: bool,
    pub is_scene_linear_hdr: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ImageQualityReport20 {
    pub alignment_valid: bool,
    pub psnr_db: f64,
    pub ssim: f64,
    pub rmse: f64,
    pub mae: f64,
    pub mean_luminance_a: f64,
    pub mean_luminance_b: f64,
    pub luminance_error: f64,
    /// HDR-aware perceptual log2-stops RMSE (`sqrt(mean((log2((Y_a+1e-4)/(Y_b+1e-4)))^2))`).
    pub log2_stops_rmse: f64,
    /// Foreground silhouette Intersection-over-Union against background (detects FOV/crop/geometry mismatch!).
    pub silhouette_iou: f64,
}

pub fn validate_scientific_alignment(
    a: &ScientificComparisonDescriptor,
    b: &ScientificComparisonDescriptor,
) -> anyhow::Result<()> {
    anyhow::ensure!(
        a.width == b.width && a.height == b.height,
        "Resolution mismatch: {}x{} vs {}x{}",
        a.width,
        a.height,
        b.width,
        b.height
    );
    anyhow::ensure!(
        a.overlays_disabled && b.overlays_disabled,
        "Scientific comparison rejected: editor grid/HUD overlays must be disabled"
    );
    anyhow::ensure!(
        a.is_scene_linear_hdr == b.is_scene_linear_hdr,
        "Color-space mismatch: scene-linear HDR vs display-referred sRGB"
    );
    anyhow::ensure!(
        (a.vertical_fov_deg - b.vertical_fov_deg).abs() <= 0.05,
        "FOV mismatch: {} vs {}",
        a.vertical_fov_deg,
        b.vertical_fov_deg
    );
    let dp = Vec3::from_array(a.cam_pos).distance(Vec3::from_array(b.cam_pos));
    let dt = Vec3::from_array(a.cam_target).distance(Vec3::from_array(b.cam_target));
    anyhow::ensure!(
        dp <= 1e-3 && dt <= 1e-3,
        "Camera pose mismatch (dp={dp}, dt={dt})"
    );
    anyhow::ensure!(
        (a.exposure - b.exposure).abs() <= 1e-3,
        "Exposure mismatch: {} vs {}",
        a.exposure,
        b.exposure
    );
    anyhow::ensure!(
        a.tone_mapper == b.tone_mapper,
        "ToneMapper mismatch: {:?} vs {:?}",
        a.tone_mapper,
        b.tone_mapper
    );
    Ok(())
}

/// Computes full Image Quality Suite 2.0 metrics on two aligned `RGBA8` buffers (+ 4× difference heatmap RGBA8).
pub fn evaluate_rgba8_quality_20(
    desc_a: &ScientificComparisonDescriptor,
    rgba_a: &[u8],
    desc_b: &ScientificComparisonDescriptor,
    rgba_b: &[u8],
) -> anyhow::Result<(ImageQualityReport20, Vec<u8>)> {
    validate_scientific_alignment(desc_a, desc_b)?;
    let n_px = (desc_a.width as usize) * (desc_a.height as usize);
    anyhow::ensure!(
        rgba_a.len() == n_px * 4 && rgba_b.len() == n_px * 4,
        "RGBA8 buffer size mismatch"
    );

    let mut sq_sum = 0.0f64;
    let mut abs_sum = 0.0f64;
    let mut lum_a_sum = 0.0f64;
    let mut lum_b_sum = 0.0f64;
    let mut stops_sq_sum = 0.0f64;
    let mut heat = vec![0u8; n_px * 4];

    // Estimate background luma from median of the 4 image corners for foreground silhouette IoU check
    let corner_indices = [
        0usize,
        (desc_a.width as usize).saturating_sub(1),
        ((desc_a.height as usize).saturating_sub(1)) * (desc_a.width as usize),
        n_px.saturating_sub(1),
    ];
    let mut corner_lumas = corner_indices.map(|ci| {
        let p = &rgba_a[ci * 4..ci * 4 + 4];
        (0.2126 * p[0] as f64 + 0.7152 * p[1] as f64 + 0.0722 * p[2] as f64) / 255.0
    });
    corner_lumas.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let corner_luma = 0.5 * (corner_lumas[1] + corner_lumas[2]);
    let mut fg_inter = 0usize;
    let mut fg_union = 0usize;

    let mut lum_a_vec = Vec::with_capacity(n_px);
    let mut lum_b_vec = Vec::with_capacity(n_px);

    for i in 0..n_px {
        let o = i * 4;
        let (ar, ag, ab) = (
            rgba_a[o] as f64 / 255.0,
            rgba_a[o + 1] as f64 / 255.0,
            rgba_a[o + 2] as f64 / 255.0,
        );
        let (br, bg, bb) = (
            rgba_b[o] as f64 / 255.0,
            rgba_b[o + 1] as f64 / 255.0,
            rgba_b[o + 2] as f64 / 255.0,
        );
        let (dr, dg, db) = ((ar - br).abs(), (ag - bg).abs(), (ab - bb).abs());
        sq_sum += dr * dr + dg * dg + db * db;
        abs_sum += dr + dg + db;

        let ya = 0.2126 * ar + 0.7152 * ag + 0.0722 * ab;
        let yb = 0.2126 * br + 0.7152 * bg + 0.0722 * bb;
        lum_a_sum += ya;
        lum_b_sum += yb;
        lum_a_vec.push(ya);
        lum_b_vec.push(yb);

        // Linearize each RGB channel prior to Rec.709 luminance weighting (avoids Jensen's inequality bias)
        let la_lin = 0.2126 * srgb_to_linear_f32(ar as f32) as f64
            + 0.7152 * srgb_to_linear_f32(ag as f32) as f64
            + 0.0722 * srgb_to_linear_f32(ab as f32) as f64;
        let lb_lin = 0.2126 * srgb_to_linear_f32(br as f32) as f64
            + 0.7152 * srgb_to_linear_f32(bg as f32) as f64
            + 0.0722 * srgb_to_linear_f32(bb as f32) as f64;
        let d_stops = ((la_lin + 1e-3) / (lb_lin + 1e-3)).log2();
        stops_sq_sum += d_stops * d_stops;

        let fg_a = (ya - corner_luma).abs() > 0.06;
        let fg_b = (yb - corner_luma).abs() > 0.06;
        if fg_a && fg_b {
            fg_inter += 1;
        }
        if fg_a || fg_b {
            fg_union += 1;
        }

        let err4 = ((dr + dg + db) / 3.0 * 4.0).clamp(0.0, 1.0);
        // Viridis/Inferno-like perceptual false-color 4x error heatmap
        heat[o] = (err4.sqrt() * 255.0) as u8;
        heat[o + 1] = ((err4 * (1.0 - err4) * 3.5).clamp(0.0, 1.0) * 255.0) as u8;
        heat[o + 2] = (((1.0 - err4) * err4 * 2.0).clamp(0.0, 1.0) * 180.0) as u8;
        heat[o + 3] = 255;
    }

    let denom = (n_px * 3).max(1) as f64;
    let mse = sq_sum / denom;
    let rmse = mse.sqrt();
    let mae = abs_sum / denom;
    let psnr_db = if mse <= 1e-12 {
        99.0
    } else {
        -10.0 * mse.log10()
    };

    // Windowed 8x8 block SSIM on luminance
    let w = desc_a.width as usize;
    let h = desc_a.height as usize;
    let (c1, c2) = (0.01f64 * 0.01, 0.03f64 * 0.03);
    let mut ssim_sum = 0.0f64;
    let mut blocks = 0usize;
    let step = 8usize;
    let mut by = 0usize;
    while by < h {
        let mut bx = 0usize;
        while bx < w {
            let bw = (bx + step).min(w) - bx;
            let bh = (by + step).min(h) - by;
            if bw < 2 || bh < 2 {
                bx += step;
                continue;
            }
            let cnt = (bw * bh) as f64;
            let (mut ma, mut mb) = (0.0, 0.0);
            for yy in by..by + bh {
                for xx in bx..bx + bw {
                    ma += lum_a_vec[yy * w + xx];
                    mb += lum_b_vec[yy * w + xx];
                }
            }
            ma /= cnt;
            mb /= cnt;
            let (mut va, mut vb, mut cov) = (0.0, 0.0, 0.0);
            for yy in by..by + bh {
                for xx in bx..bx + bw {
                    let da = lum_a_vec[yy * w + xx] - ma;
                    let db = lum_b_vec[yy * w + xx] - mb;
                    va += da * da;
                    vb += db * db;
                    cov += da * db;
                }
            }
            va /= cnt;
            vb /= cnt;
            cov /= cnt;
            let num = (2.0 * ma * mb + c1) * (2.0 * cov + c2);
            let den = (ma * ma + mb * mb + c1) * (va + vb + c2);
            ssim_sum += num / den.max(1e-12);
            blocks += 1;
            bx += step;
        }
        by += step;
    }

    let mean_a = lum_a_sum / n_px.max(1) as f64;
    let mean_b = lum_b_sum / n_px.max(1) as f64;
    let rep = ImageQualityReport20 {
        alignment_valid: true,
        psnr_db,
        ssim: ssim_sum / blocks.max(1) as f64,
        rmse,
        mae,
        mean_luminance_a: mean_a,
        mean_luminance_b: mean_b,
        luminance_error: (mean_a - mean_b).abs(),
        log2_stops_rmse: (stops_sq_sum / n_px.max(1) as f64).sqrt(),
        silhouette_iou: if fg_union == 0 {
            1.0
        } else {
            fg_inter as f64 / fg_union as f64
        },
    };
    Ok((rep, heat))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_camera_ray_projection_roundtrip_subpixel_exact() {
        let mut cam = Camera::default();
        cam.position = Vec3::new(1.5, 2.2, 4.8);
        cam.target = Vec3::new(-0.3, 0.9, -1.2);
        cam.fov_degrees = 60.0;
        let rig = CanonicalCameraRig::from_camera(&cam, 1920, 1080);

        for (px, py) in [
            (960.5f32, 540.5f32),
            (120.5, 85.5),
            (1810.5, 990.5),
            (0.5, 0.5),
        ] {
            let (ro, rd) = rig.generate_primary_ray(px, py);
            let world_pt = ro + rd * 7.5;
            let (proj_px, depth) = rig
                .project_world_to_pixel(world_pt)
                .expect("in front of camera");
            assert!(
                (proj_px.x - px).abs() < 1e-2,
                "px mismatch: got {}, expected {px}",
                proj_px.x
            );
            assert!(
                (proj_px.y - py).abs() < 1e-2,
                "py mismatch: got {}, expected {py}",
                proj_px.y
            );
            assert!((0.0..=1.0).contains(&depth), "depth out of [0,1]: {depth}");
        }
    }

    #[test]
    fn brdf_hemisphere_energy_conservation_and_no_nan() {
        // Numerical integration over upper hemisphere (WS08): E(wo) = \int f(wo, wi) cos(theta_i) dwi <= 1.0
        for &metallic in &[0.0f32, 0.5, 1.0] {
            for &roughness in &[0.05f32, 0.25, 0.6, 1.0] {
                for &cos_o in &[0.02f32, 0.25, 0.7, 1.0] {
                    let sin_o = (1.0 - cos_o * cos_o).max(0.0).sqrt();
                    let v = Vec3::new(sin_o, 0.0, cos_o);
                    let n = Vec3::Z;
                    let f0 = Vec3::splat(0.04).lerp(Vec3::splat(0.95), metallic);
                    let n_theta = 48usize;
                    let n_phi = 96usize;
                    let mut integral = Vec3::ZERO;
                    for it in 0..n_theta {
                        let theta =
                            ((it as f32 + 0.5) / n_theta as f32) * std::f32::consts::FRAC_PI_2;
                        let (st, ct) = (theta.sin(), theta.cos());
                        let d_omega = (std::f32::consts::FRAC_PI_2 / n_theta as f32)
                            * (2.0 * std::f32::consts::PI / n_phi as f32)
                            * st;
                        for ip in 0..n_phi {
                            let phi =
                                ((ip as f32 + 0.5) / n_phi as f32) * 2.0 * std::f32::consts::PI;
                            let l = Vec3::new(st * phi.cos(), st * phi.sin(), ct);
                            let hv = l + v;
                            let h = if hv.length_squared() > 1e-8 {
                                hv.normalize()
                            } else {
                                n
                            };
                            let ndh = n.dot(h).max(0.0);
                            let hdv = h.dot(v).max(0.0);
                            let ndv = cos_o.max(0.001);
                            let ndl = ct.max(0.001);

                            let a = roughness * roughness;
                            let a2 = a * a;
                            let denom = (1.0 - ndh * ndh) + a2 * ndh * ndh;
                            let d = a2 / (std::f32::consts::PI * denom * denom);
                            let k = (roughness + 1.0).powi(2) * 0.125;
                            let gv = ndv / (ndv * (1.0 - k) + k);
                            let gl = ndl / (ndl * (1.0 - k) + k);
                            let f = f0 + (Vec3::ONE - f0) * (1.0 - hdv).powi(5);
                            let spec = (d * gv * gl * f) / (4.0 * ndv * ndl);
                            let kd = (Vec3::ONE - f) * (1.0 - metallic);
                            let diff = kd * (1.0 / std::f32::consts::PI);
                            let f_total = diff + spec;
                            assert!(f_total.is_finite(), "NaN/Inf in BRDF!");
                            integral += f_total * ct * d_omega;
                        }
                    }
                    assert!(
                        integral.max_element() <= 1.03,
                        "Energy violation met={metallic} rough={roughness} cos_o={cos_o}: {integral:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn scientific_alignment_rejects_fov_or_overlay_mismatch() {
        let base = ScientificComparisonDescriptor {
            width: 512,
            height: 512,
            cam_pos: [0.0, 1.25, 3.4],
            cam_target: [0.0, 0.55, 0.0],
            vertical_fov_deg: 60.0,
            exposure: 1.0,
            tone_mapper: ToneMapperKind::AgX,
            overlays_disabled: true,
            is_scene_linear_hdr: false,
        };
        let mut bad_fov = base.clone();
        bad_fov.vertical_fov_deg = 45.0;
        assert!(validate_scientific_alignment(&base, &bad_fov).is_err());

        let mut bad_grid = base.clone();
        bad_grid.overlays_disabled = false;
        assert!(validate_scientific_alignment(&base, &bad_grid).is_err());
    }
}

#[cfg(test)]
mod planar_receiver_tests {
    use super::*;

    #[test]
    fn disk_irradiance_matches_solid_angle_and_rejects_back_face() {
        let mut light = CanonicalPunctualLight {
            kind: LightKind::Disk,
            position: Vec3::Y,
            emission_dir: Vec3::NEG_Y,
            linear_color: Vec3::ONE,
            scene_intensity: std::f32::consts::PI,
            physical_mode: true,
            range: 1e5,
            source_radius: 1.0,
            rect_size: [2.0; 2],
            two_sided: false,
            cos_inner: 0.0,
            cos_outer: 0.0,
            cast_shadows: false,
        };
        for d in [0.25_f32, 1.0, 4.0] {
            light.position = Vec3::Y * d;
            let mut integral = 0.0_f64;
            for k in 0..4096 {
                let u = (k as f32 + 0.5) / 4096.0;
                let (wi, _, li) = light.sample_incident_at(Vec3::ZERO, [u, 0.125]).unwrap();
                integral += (wi.y * li.x) as f64;
            }
            let expected = std::f64::consts::PI / (1.0 + (d as f64).powi(2));
            assert!((integral / 4096.0 / expected - 1.0).abs() < 1e-5);
        }
        light.kind = LightKind::Rect;
        assert!(light.sample_incident_at(Vec3::Y * 5.0, [0.5; 2]).is_none());
        light.two_sided = true;
        assert!(light.sample_incident_at(Vec3::Y * 5.0, [0.5; 2]).is_some());
    }
}
