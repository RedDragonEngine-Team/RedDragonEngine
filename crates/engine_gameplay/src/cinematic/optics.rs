//! Physical Cine Camera Optics, Sensor Filmback, Depth-of-Field, Exposure (EV100),
//! Anamorphic Squeeze, Lens Shift, and Vulkan 1.3 Right-Handed Projection Matrices.

use glam::{Mat4, Quat, Vec2, Vec3};
use serde::{Deserialize, Serialize};

/// Projection mode supported by physical and gameplay cameras.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProjectionKind {
    Perspective,
    Orthographic,
    Isometric,
}

/// Physical camera sensor (filmback) dimensions in millimeters.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SensorFilmback {
    pub name: SensorPreset,
    pub width_mm: f32,
    pub height_mm: f32,
    /// Circle of Confusion limit in millimeters (typically sensor diagonal / 1500).
    pub coc_limit_mm: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SensorPreset {
    FullFrame35mm,
    Super35,
    MicroFourThirds,
    Imax70mm,
    Custom,
}

impl SensorFilmback {
    pub fn full_frame() -> Self {
        Self {
            name: SensorPreset::FullFrame35mm,
            width_mm: 36.0,
            height_mm: 24.0,
            coc_limit_mm: 0.029,
        }
    }

    pub fn super35() -> Self {
        Self {
            name: SensorPreset::Super35,
            width_mm: 24.89,
            height_mm: 18.66,
            coc_limit_mm: 0.021,
        }
    }

    pub fn micro_four_thirds() -> Self {
        Self {
            name: SensorPreset::MicroFourThirds,
            width_mm: 17.3,
            height_mm: 13.0,
            coc_limit_mm: 0.015,
        }
    }

    pub fn imax_70mm() -> Self {
        Self {
            name: SensorPreset::Imax70mm,
            width_mm: 70.41,
            height_mm: 52.63,
            coc_limit_mm: 0.058,
        }
    }

    pub fn aspect_ratio(&self) -> f32 {
        (self.width_mm / self.height_mm.max(0.001)).max(0.01)
    }
}

/// Depth of Field physical range derived from thin-lens optics.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DepthOfFieldRange {
    pub hyperfocal_m: f32,
    pub near_focus_m: f32,
    pub far_focus_m: f32,
    pub coc_at_distance_mm: f32,
}

/// Physical Cine Lens & Exposure specification.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CineLensSpec {
    pub projection: ProjectionKind,
    pub sensor: SensorFilmback,
    /// Focal length in millimeters (e.g. 14, 24, 35, 50, 85, 135).
    pub focal_length_mm: f32,
    /// Aperture f-number (e.g. f/1.4, f/2.8, f/5.6, f/8.0).
    pub aperture_f_stop: f32,
    /// Focus distance in meters.
    pub focus_distance_m: f32,
    /// Shutter speed in seconds (e.g. 1/48s for 180-deg shutter at 24fps).
    pub shutter_speed_s: f32,
    /// Sensor sensitivity ISO (e.g. 100, 400, 800).
    pub iso: f32,
    /// Anamorphic horizontal squeeze factor (1.0 = spherical, 2.0 = classic anamorphic).
    pub anamorphic_squeeze: f32,
    /// Tilt-shift / lens shift in NDC fraction (-0.5..0.5).
    pub lens_shift: Vec2,
    /// Orthographic vertical half-extent in meters (used when `projection != Perspective`).
    pub ortho_half_height_m: f32,
    /// Near clipping plane in meters.
    pub near_m: f32,
    /// Far clipping plane in meters.
    pub far_m: f32,
    /// Use Vulkan Reverse-Z (near -> 1.0, far -> 0.0) for far-field depth precision.
    pub reverse_z: bool,
}

impl Default for CineLensSpec {
    fn default() -> Self {
        Self::preset_35mm()
    }
}

impl CineLensSpec {
    pub fn preset_14mm_ultra_wide() -> Self {
        Self::with_focal(14.0, 2.8, 1.0)
    }
    pub fn preset_24mm_wide() -> Self {
        Self::with_focal(24.0, 2.0, 1.0)
    }
    pub fn preset_35mm() -> Self {
        Self::with_focal(35.0, 2.0, 1.0)
    }
    pub fn preset_50mm_standard() -> Self {
        Self::with_focal(50.0, 1.4, 1.0)
    }
    pub fn preset_85mm_portrait() -> Self {
        Self::with_focal(85.0, 1.8, 1.0)
    }
    pub fn preset_135mm_telephoto() -> Self {
        Self::with_focal(135.0, 2.8, 1.0)
    }
    pub fn preset_50mm_anamorphic() -> Self {
        Self::with_focal(50.0, 2.0, 2.0)
    }

    pub fn with_focal(focal_length_mm: f32, aperture_f_stop: f32, anamorphic_squeeze: f32) -> Self {
        Self {
            projection: ProjectionKind::Perspective,
            sensor: SensorFilmback::full_frame(),
            focal_length_mm: focal_length_mm.max(1.0),
            aperture_f_stop: aperture_f_stop.clamp(0.7, 64.0),
            focus_distance_m: 5.0,
            shutter_speed_s: 1.0 / 48.0,
            iso: 100.0,
            anamorphic_squeeze: anamorphic_squeeze.clamp(1.0, 2.5),
            lens_shift: Vec2::ZERO,
            ortho_half_height_m: 10.0,
            near_m: 0.1,
            far_m: 5_000.0,
            reverse_z: false,
        }
    }

    /// Exact physical vertical field-of-view in radians: `2 * atan(sensor_h / (2 * f))`.
    pub fn vertical_fov_rad(&self) -> f32 {
        let f = self.focal_length_mm.max(1.0);
        2.0 * (self.sensor.height_mm / (2.0 * f)).atan()
    }

    /// Exact physical vertical field-of-view in degrees.
    pub fn vertical_fov_deg(&self) -> f32 {
        self.vertical_fov_rad().to_degrees()
    }

    /// Exact physical horizontal field-of-view in radians (accounting for anamorphic squeeze).
    pub fn horizontal_fov_rad(&self) -> f32 {
        let f = self.focal_length_mm.max(1.0);
        let eff_w = self.sensor.width_mm * self.anamorphic_squeeze.max(1.0);
        2.0 * (eff_w / (2.0 * f)).atan()
    }

    /// Set focal length from a desired vertical FOV in degrees.
    pub fn set_vertical_fov_deg(&mut self, fov_deg: f32) {
        let rad = fov_deg.clamp(1.0, 175.0).to_radians();
        self.focal_length_mm = (self.sensor.height_mm / (2.0 * (rad * 0.5).tan())).max(1.0);
    }

    /// Compute EV100 exposure value: `log2(N^2 / t) - log2(ISO / 100)`.
    pub fn ev100(&self) -> f32 {
        let n2 = self.aperture_f_stop * self.aperture_f_stop;
        let t = self.shutter_speed_s.max(1e-6);
        let iso_ratio = (self.iso / 100.0).max(0.01);
        (n2 / t).log2() - iso_ratio.log2()
    }

    /// Compute thin-lens Depth of Field range and Circle of Confusion at a probe distance.
    pub fn depth_of_field(&self, probe_distance_m: f32) -> DepthOfFieldRange {
        let f_mm = self.focal_length_mm.max(1.0);
        let n = self.aperture_f_stop.max(0.7);
        let c = self.sensor.coc_limit_mm.max(0.001);
        // Hyperfocal distance in mm: H = f^2 / (N * c) + f
        let h_mm = (f_mm * f_mm) / (n * c) + f_mm;
        let s_mm = (self.focus_distance_m.max(0.05)) * 1000.0;
        let near_mm = (h_mm * s_mm) / (h_mm + (s_mm - f_mm)).max(1.0);
        let far_mm = if s_mm < h_mm {
            (h_mm * s_mm) / (h_mm - (s_mm - f_mm)).max(1.0)
        } else {
            f32::INFINITY
        };
        let d_mm = probe_distance_m.max(0.05) * 1000.0;
        let coc_mm =
            ((d_mm - s_mm).abs() / d_mm.max(1.0)) * (f_mm * f_mm) / (n * (s_mm - f_mm).max(1.0));
        DepthOfFieldRange {
            hyperfocal_m: h_mm * 0.001,
            near_focus_m: near_mm * 0.001,
            far_focus_m: if far_mm.is_finite() {
                far_mm * 0.001
            } else {
                f32::INFINITY
            },
            coc_at_distance_mm: coc_mm,
        }
    }

    /// Dolly-zoom helper: returns the exact focal length (mm) needed at `new_distance_m`
    /// to preserve the apparent vertical screen height of a subject originally framed at `ref_distance_m`.
    pub fn dolly_zoom_focal_mm(&self, ref_distance_m: f32, new_distance_m: f32) -> f32 {
        let ratio = new_distance_m.max(0.1) / ref_distance_m.max(0.1);
        (self.focal_length_mm * ratio).clamp(5.0, 600.0)
    }

    /// Build a Vulkan 1.3 right-handed projection matrix (Y-flipped, depth 0..1 or Reverse-Z 1..0).
    pub fn projection_matrix_vulkan(&self, viewport_aspect: f32) -> Mat4 {
        let aspect = viewport_aspect.max(0.01);
        let mut proj = match self.projection {
            ProjectionKind::Perspective => {
                let vfov = self.vertical_fov_rad().clamp(0.02, 3.05);
                let eff_aspect = aspect / self.anamorphic_squeeze.max(1.0);
                if self.reverse_z {
                    Mat4::perspective_infinite_reverse_rh(vfov, eff_aspect, self.near_m.max(0.001))
                } else {
                    Mat4::perspective_rh(
                        vfov,
                        eff_aspect,
                        self.near_m.max(0.001),
                        self.far_m.max(self.near_m + 0.1),
                    )
                }
            }
            ProjectionKind::Orthographic | ProjectionKind::Isometric => {
                let hh = self.ortho_half_height_m.max(0.1);
                let hw = hh * aspect;
                Mat4::orthographic_rh(
                    -hw,
                    hw,
                    -hh,
                    hh,
                    self.near_m,
                    self.far_m.max(self.near_m + 0.1),
                )
            }
        };
        // Apply tilt/shift lens offset in NDC.
        proj.z_axis.x += self.lens_shift.x * 2.0;
        proj.z_axis.y += self.lens_shift.y * 2.0;
        // Vulkan clip-space Y inversion.
        proj.y_axis.y *= -1.0;
        proj
    }

    /// Validate that all optical parameters are finite and physically sane.
    pub fn validate(&self) -> Result<(), String> {
        if !self.focal_length_mm.is_finite() || self.focal_length_mm < 1.0 {
            return Err(format!("invalid focal_length_mm: {}", self.focal_length_mm));
        }
        if !self.near_m.is_finite() || self.near_m <= 0.0 {
            return Err(format!("invalid near_m: {}", self.near_m));
        }
        if !self.far_m.is_finite() || self.far_m <= self.near_m {
            return Err(format!(
                "invalid far_m ({}) <= near_m ({})",
                self.far_m, self.near_m
            ));
        }
        if !self.aperture_f_stop.is_finite() || self.aperture_f_stop <= 0.0 {
            return Err(format!("invalid aperture_f_stop: {}", self.aperture_f_stop));
        }
        Ok(())
    }
}

/// Complete camera pose in world space with unit-quaternion orientation (no gimbal lock).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CameraPose {
    pub position: Vec3,
    pub rotation: Quat,
    pub lens: CineLensSpec,
}

impl Default for CameraPose {
    fn default() -> Self {
        Self {
            position: Vec3::new(0.0, 2.0, 6.0),
            rotation: Quat::IDENTITY,
            lens: CineLensSpec::default(),
        }
    }
}

impl CameraPose {
    /// Construct a stable right-handed look-at quaternion (camera forward = -Z).
    pub fn look_at(position: Vec3, target: Vec3, up_hint: Vec3, lens: CineLensSpec) -> Self {
        let forward = (target - position).normalize_or_zero();
        let forward = if forward.length_squared() < 1e-6 {
            -Vec3::Z
        } else {
            forward
        };
        let mut up = up_hint.normalize_or_zero();
        if up.length_squared() < 1e-6 || forward.dot(up).abs() > 0.9995 {
            up = if forward.y.abs() > 0.99 {
                Vec3::X
            } else {
                Vec3::Y
            };
        }
        let right = forward.cross(up).normalize();
        let true_up = right.cross(forward).normalize();
        let rot = Quat::from_mat3(&glam::Mat3::from_cols(right, true_up, -forward)).normalize();
        Self {
            position,
            rotation: rot,
            lens,
        }
    }

    pub fn forward(&self) -> Vec3 {
        self.rotation * -Vec3::Z
    }

    pub fn up(&self) -> Vec3 {
        self.rotation * Vec3::Y
    }

    pub fn right(&self) -> Vec3 {
        self.rotation * Vec3::X
    }

    pub fn view_matrix(&self) -> Mat4 {
        Mat4::look_to_rh(self.position, self.forward(), self.up())
    }

    /// Interpolate smoothly between two camera poses (shortest-arc slerp + focal/focus lerp).
    pub fn lerp(&self, other: &Self, t: f32) -> Self {
        let alpha = t.clamp(0.0, 1.0);
        let mut lens = self.lens;
        lens.focal_length_mm = self.lens.focal_length_mm
            + (other.lens.focal_length_mm - self.lens.focal_length_mm) * alpha;
        lens.aperture_f_stop = self.lens.aperture_f_stop
            + (other.lens.aperture_f_stop - self.lens.aperture_f_stop) * alpha;
        lens.focus_distance_m = self.lens.focus_distance_m
            + (other.lens.focus_distance_m - self.lens.focus_distance_m) * alpha;
        lens.lens_shift = self.lens.lens_shift.lerp(other.lens.lens_shift, alpha);
        Self {
            position: self.position.lerp(other.position, alpha),
            rotation: self
                .rotation
                .normalize()
                .slerp(other.rotation.normalize(), alpha)
                .normalize(),
            lens,
        }
    }

    /// Synchronize this physical pose into the engine's existing `crate::camera::Camera`.
    pub fn apply_to_camera(&self, cam: &mut crate::camera::Camera) {
        cam.position = self.position;
        cam.target = self.position + self.forward() * self.lens.focus_distance_m.max(1.0);
        cam.up = self.up();
        cam.fov_degrees = self.lens.vertical_fov_deg();
        cam.near = self.lens.near_m;
        cam.far = self.lens.far_m;
    }
}
