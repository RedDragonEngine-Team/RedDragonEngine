//! Shallow-Water Heightfield Fluid, Bounded Spatial Thermal/Fire & Force Fields (`engine_physics::fluids_thermal`) — §18–§23.

use glam::Vec3;
use serde::{Deserialize, Serialize};

/// Local 2D heightfield shallow-water wave & vehicle/character wake simulation (§18, §19).
#[derive(Debug, Clone)]
pub struct ShallowWaterGrid {
    pub width: usize,
    pub height: usize,
    pub cell_size_m: f32,
    pub origin_xz: [f32; 2],
    pub base_y: f32,
    h: Vec<f32>,
    vel: Vec<f32>,
    pub damping: f32,
    pub wave_speed: f32,
}

impl ShallowWaterGrid {
    pub fn new(
        width: usize,
        height: usize,
        cell_size_m: f32,
        origin_xz: [f32; 2],
        base_y: f32,
    ) -> Self {
        let n = width * height;
        Self {
            width,
            height,
            cell_size_m: cell_size_m.max(0.1),
            origin_xz,
            base_y,
            h: vec![0.0; n],
            vel: vec![0.0; n],
            damping: 0.985,
            wave_speed: 3.5,
        }
    }

    pub fn add_splash(&mut self, world_xz: [f32; 2], radius_m: f32, impulse: f32) {
        let gx = ((world_xz[0] - self.origin_xz[0]) / self.cell_size_m).round() as isize;
        let gz = ((world_xz[1] - self.origin_xz[1]) / self.cell_size_m).round() as isize;
        let r_cells = (radius_m / self.cell_size_m).ceil() as isize;
        for dz in -r_cells..=r_cells {
            for dx in -r_cells..=r_cells {
                let x = gx + dx;
                let z = gz + dz;
                if x >= 0 && z >= 0 && (x as usize) < self.width && (z as usize) < self.height {
                    let dist = ((dx * dx + dz * dz) as f32).sqrt() * self.cell_size_m;
                    if dist <= radius_m {
                        let w = 1.0 - dist / radius_m.max(0.01);
                        self.vel[z as usize * self.width + x as usize] += impulse * w;
                    }
                }
            }
        }
    }

    pub fn step(&mut self, dt: f32) {
        let dt = dt.clamp(0.0, 0.033);
        if dt <= 0.0 || self.width < 3 || self.height < 3 {
            return;
        }
        let c2 = (self.wave_speed * self.wave_speed) / (self.cell_size_m * self.cell_size_m);
        for z in 1..(self.height - 1) {
            for x in 1..(self.width - 1) {
                let idx = z * self.width + x;
                let lap = self.h[idx - 1]
                    + self.h[idx + 1]
                    + self.h[idx - self.width]
                    + self.h[idx + self.width]
                    - 4.0 * self.h[idx];
                self.vel[idx] = (self.vel[idx] + lap * c2 * dt) * self.damping;
            }
        }
        for i in 0..self.h.len() {
            self.h[i] = (self.h[i] + self.vel[i] * dt).clamp(-2.5, 2.5);
        }
    }

    pub fn sample_height(&self, world_xz: [f32; 2]) -> f32 {
        let x = ((world_xz[0] - self.origin_xz[0]) / self.cell_size_m).round() as isize;
        let z = ((world_xz[1] - self.origin_xz[1]) / self.cell_size_m).round() as isize;
        if x >= 0 && z >= 0 && (x as usize) < self.width && (z as usize) < self.height {
            self.base_y + self.h[z as usize * self.width + x as usize]
        } else {
            self.base_y
        }
    }
}

/// Bounded spatial thermal & fire propagation grid with fuel cap and rain extinguishing (§21).
#[derive(Debug, Clone)]
pub struct ThermalPropagationGrid {
    pub width: usize,
    pub height: usize,
    pub temp_c: Vec<f32>,
    pub fuel: Vec<f32>,
    pub burning: Vec<bool>,
    pub ignition_temp_c: f32,
}

impl ThermalPropagationGrid {
    pub fn new(width: usize, height: usize, default_fuel: f32) -> Self {
        let n = width * height;
        Self {
            width,
            height,
            temp_c: vec![20.0; n],
            fuel: vec![default_fuel; n],
            burning: vec![false; n],
            ignition_temp_c: 260.0,
        }
    }

    pub fn ignite(&mut self, x: usize, y: usize, temp_c: f32) {
        if x < self.width && y < self.height {
            let idx = y * self.width + x;
            self.temp_c[idx] = self.temp_c[idx].max(temp_c);
            if self.fuel[idx] > 0.01 {
                self.burning[idx] = true;
            }
        }
    }

    pub fn step(&mut self, dt: f32, wind_dir_2d: [f32; 2], rain_intensity: f32) {
        let dt = dt.clamp(0.0, 0.1);
        let mut next_temp = self.temp_c.clone();
        for y in 0..self.height {
            for x in 0..self.width {
                let idx = y * self.width + x;
                if self.burning[idx] {
                    self.fuel[idx] = (self.fuel[idx] - dt * 0.25 - rain_intensity * dt).max(0.0);
                    next_temp[idx] = (next_temp[idx] + 180.0 * dt).min(850.0);
                    if self.fuel[idx] <= 0.01 || rain_intensity > 0.75 {
                        self.burning[idx] = false;
                    }
                    // Transfer heat to neighbors biased by wind
                    for (dx, dy) in [(1isize, 0isize), (-1, 0), (0, 1), (0, -1)] {
                        let nx = x as isize + dx;
                        let ny = y as isize + dy;
                        if nx >= 0
                            && ny >= 0
                            && (nx as usize) < self.width
                            && (ny as usize) < self.height
                        {
                            let nidx = ny as usize * self.width + nx as usize;
                            let wind_bias = 1.0
                                + (dx as f32 * wind_dir_2d[0] + dy as f32 * wind_dir_2d[1])
                                    .max(0.0)
                                    * 1.5;
                            next_temp[nidx] += 95.0 * wind_bias * dt;
                        }
                    }
                } else {
                    next_temp[idx] =
                        (next_temp[idx] - (25.0 + rain_intensity * 240.0) * dt).max(20.0);
                }
                if next_temp[idx] >= self.ignition_temp_c
                    && self.fuel[idx] > 0.05
                    && rain_intensity < 0.6
                {
                    self.burning[idx] = true;
                }
            }
        }
        self.temp_c = next_temp;
    }

    pub fn active_fire_cells(&self) -> usize {
        self.burning.iter().filter(|&&b| b).count()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ForceFieldKind {
    RadialBlast,
    Vortex,
    DirectionalWind,
    GravityZone,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShockwaveForceField {
    pub kind: ForceFieldKind,
    pub origin: Vec3,
    pub direction: Vec3,
    pub radius_m: f32,
    pub strength_n: f32,
    pub max_energy_cap: f32,
}

impl ShockwaveForceField {
    pub fn evaluate_impulse(&self, target_pos: Vec3) -> Vec3 {
        let delta = target_pos - self.origin;
        let dist = delta.length();
        if dist >= self.radius_m || self.radius_m <= 0.01 {
            return Vec3::ZERO;
        }
        let falloff = (1.0 - dist / self.radius_m).powi(2);
        let mag = (self.strength_n * falloff).min(self.max_energy_cap);
        match self.kind {
            ForceFieldKind::RadialBlast => delta.normalize_or(Vec3::Y) * mag,
            ForceFieldKind::DirectionalWind => self.direction.normalize_or_zero() * mag,
            ForceFieldKind::GravityZone => self.direction.normalize_or(Vec3::NEG_Y) * mag,
            ForceFieldKind::Vortex => {
                let tangent = Vec3::Y.cross(delta).normalize_or_zero();
                (tangent * 0.8 - delta.normalize_or_zero() * 0.2).normalize_or_zero() * mag
            }
        }
    }
}
