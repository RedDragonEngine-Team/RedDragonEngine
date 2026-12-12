//! Mandato 48 WS16–WS22 — ReSTIR DI (Reservoir-based Spatiotemporal Importance Resampling) for the RTX path.
//!
//! Audit of the M47 ReSTIR-Lite (`clustered_lighting.rs`): `LightReservoir` implements correct weighted reservoir
//! sampling (update / combine / unbiased weight / visibility zeroing) and was verified (see tests below), but its
//! WGSL (`CLUSTERED_RESTIR_WGSL`) is a 2-light CPU-fed toy that was never dispatched in the frame
//! (`GPU_IMPLEMENTED_NOT_CONNECTED`). This module reuses the *same* reservoir mathematics on the GPU:
//!
//! * lights `0..64` are evaluated exactly in `cs_prod_rt` (unchanged, preserves M47 quality),
//! * every further light (the "tail": previously **silently dropped** by the RTX path) is sampled with ReSTIR DI:
//!   alias-table (power) candidate generation, shadow-ray visibility, temporal reuse via reprojection with
//!   entity/range/normal rejection, spatial reuse with geometric rejection, final visibility and shading.
//!
//! Documented bias: spatial reuse uses the "biased" combination (no MIS re-weighting of neighbour pdfs);
//! geometric rejection (depth 5%, normal > 0.9) bounds it. Glass/translucent instances do not block tail-light
//! shadow rays (no colored transmittance for tail lights).

use serde::{Deserialize, Serialize};

pub const RESTIR_DI_WGSL: &str = include_str!("vulkan/restir_di.wgsl");
/// Lights beyond the exact budget handled by ReSTIR (`16,384` registered tail lights).
pub const MAX_RESTIR_TAIL_LIGHTS: usize = 16_384;
/// Number of exact (non-resampled) lights evaluated in `cs_prod_rt`.
pub const EXACT_RTX_LIGHTS: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum RestirDiMode {
    /// Traditional path: only the 64 exact lights contribute; the tail is dropped (M47 behaviour, measured as loss).
    #[default]
    Off,
    /// ReSTIR DI over the tail lights (hybrid with the 64 exact lights).
    Restir,
    /// Brute-force shadowed sum over the tail lights (ground truth, `<= reference_light_cap` lights).
    Reference,
}

impl RestirDiMode {
    pub fn from_env_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "1" | "on" | "restir" | "hybrid" => Self::Restir,
            "2" | "ref" | "reference" => Self::Reference,
            _ => Self::Off,
        }
    }
    pub fn gpu_code(self) -> u32 {
        match self {
            Self::Off => 0,
            Self::Restir => 1,
            Self::Reference => 2,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct RestirDiConfig {
    pub mode: RestirDiMode,
    pub candidates: u32,
    pub temporal_m_cap: u32,
    pub spatial_taps: u32,
    pub spatial_radius_px: f32,
    pub visibility_rays: bool,
    pub reference_light_cap: u32,
    pub temporal_reuse: bool,
    pub uniform_candidates: bool,
    /// Candidates drawn from the receiver's light-grid cell (default) instead of the global power alias table.
    pub use_light_grid: bool,
    pub emissive_proxies: bool,
    pub emissive_nee_filter: bool,
}

impl Default for RestirDiConfig {
    fn default() -> Self {
        Self {
            mode: RestirDiMode::Off,
            candidates: 8,
            temporal_m_cap: 20,
            spatial_taps: 3,
            spatial_radius_px: 10.0,
            visibility_rays: true,
            reference_light_cap: 2048,
            temporal_reuse: true,
            uniform_candidates: false,
            use_light_grid: true,
            emissive_proxies: true,
            emissive_nee_filter: true,
        }
    }
}

/// GPU `RestirCfg` (5 × `vec4`).
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct RestirCfgGpu {
    pub cfg0: [u32; 4],
    pub cfg1: [u32; 4],
    pub cfg2: [u32; 4],
    /// xyz = grid origin, w = cell size (m).
    pub grid_origin: [f32; 4],
    /// xyz = grid dims, w = 1 when the light grid is the candidate source (else alias table).
    pub grid_dims: [u32; 4],
}

impl RestirCfgGpu {
    pub fn build(
        cfg: &RestirDiConfig,
        tail_count: u32,
        history_valid: bool,
        debug_view: u32,
        frame: u32,
    ) -> Self {
        let mut flags = 0u32;
        if history_valid {
            flags |= 1;
        }
        if cfg.visibility_rays {
            flags |= 2;
        }
        Self {
            cfg0: [tail_count, cfg.mode.gpu_code(), cfg.candidates.clamp(1, 32), cfg.temporal_m_cap.clamp(1, 64)],
            cfg1: [cfg.spatial_taps.min(8), cfg.spatial_radius_px.clamp(1.0, 64.0).to_bits(), flags, debug_view],
            cfg2: [frame, cfg.reference_light_cap.max(1), u32::from(cfg.uniform_candidates), 0],
            grid_origin: [0.0; 4],
            grid_dims: [0; 4],
        }
    }

    pub fn with_grid(mut self, grid: Option<&LightGrid>) -> Self {
        if let Some(g) = grid {
            self.grid_origin = [g.origin[0], g.origin[1], g.origin[2], g.cell];
            self.grid_dims = [g.dims[0], g.dims[1], g.dims[2], 1];
        }
        self
    }
}

/// Uniform world-space light grid in CSR form: every cell lists *all* tail lights whose range sphere intersects it,
/// so drawing candidates from the pixel's cell keeps RIS unbiased (lights outside the list contribute exactly 0 there)
/// while making nearly every candidate useful (WS22 clustered selection + ReSTIR integration).
#[derive(Debug, Clone, Default)]
pub struct LightGrid {
    pub origin: [f32; 3],
    pub cell: f32,
    pub dims: [u32; 3],
    /// `(offset, count)` per cell.
    pub cells: Vec<[u32; 2]>,
    pub indices: Vec<u32>,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct LightGridStats {
    pub cells_total: u32,
    pub cells_occupied: u32,
    pub index_entries: u32,
    pub max_lights_per_cell: u32,
    pub avg_lights_per_occupied_cell: f32,
}

pub const MAX_GRID_CELLS: usize = 262_144;
pub const MAX_GRID_INDICES: usize = 2_097_152;

impl LightGrid {
    /// `lights`: `(position, range)`. Returns `None` when the grid would exceed the cell / index budgets
    /// (the caller then falls back to alias-table candidate sampling for that frame).
    pub fn build(lights: &[([f32; 3], f32)], max_cells: usize, max_indices: usize) -> Option<Self> {
        if lights.is_empty() {
            return None;
        }
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        for (p, r) in lights {
            for a in 0..3 {
                lo[a] = lo[a].min(p[a] - r);
                hi[a] = hi[a].max(p[a] + r);
            }
        }
        let ext = [(hi[0] - lo[0]).max(0.5), (hi[1] - lo[1]).max(0.5), (hi[2] - lo[2]).max(0.5)];
        let mut cell = 2.0f32;
        let dims_for = |c: f32| -> [u32; 3] {
            [
                (ext[0] / c).ceil().max(1.0) as u32,
                (ext[1] / c).ceil().max(1.0) as u32,
                (ext[2] / c).ceil().max(1.0) as u32,
            ]
        };
        let mut dims = dims_for(cell);
        while (dims[0] as usize) * (dims[1] as usize) * (dims[2] as usize) > max_cells {
            cell *= 1.25;
            dims = dims_for(cell);
        }
        let n_cells = (dims[0] * dims[1] * dims[2]) as usize;
        let cell_range = |p: &[f32; 3], r: f32| -> ([i32; 3], [i32; 3]) {
            let mut a = [0i32; 3];
            let mut b = [0i32; 3];
            for k in 0..3 {
                a[k] = (((p[k] - r - lo[k]) / cell).floor() as i32).clamp(0, dims[k] as i32 - 1);
                b[k] = (((p[k] + r - lo[k]) / cell).floor() as i32).clamp(0, dims[k] as i32 - 1);
            }
            (a, b)
        };
        let touches = |p: &[f32; 3], r: f32, ix: i32, iy: i32, iz: i32| -> bool {
            let c = [ix, iy, iz];
            let mut d2 = 0.0f32;
            for k in 0..3 {
                let cmin = lo[k] + c[k] as f32 * cell;
                let cmax = cmin + cell;
                let d = if p[k] < cmin { cmin - p[k] } else if p[k] > cmax { p[k] - cmax } else { 0.0 };
                d2 += d * d;
            }
            d2 <= r * r
        };
        let idx_of = |ix: i32, iy: i32, iz: i32| -> usize {
            ((iz as usize * dims[1] as usize) + iy as usize) * dims[0] as usize + ix as usize
        };
        let mut counts = vec![0u32; n_cells];
        let mut total = 0usize;
        for (p, r) in lights {
            let (a, b) = cell_range(p, *r);
            for iz in a[2]..=b[2] {
                for iy in a[1]..=b[1] {
                    for ix in a[0]..=b[0] {
                        if touches(p, *r, ix, iy, iz) {
                            counts[idx_of(ix, iy, iz)] += 1;
                            total += 1;
                        }
                    }
                }
            }
            if total > max_indices {
                return None;
            }
        }
        let mut cells = vec![[0u32; 2]; n_cells];
        let mut off = 0u32;
        for (i, c) in counts.iter().enumerate() {
            cells[i] = [off, 0];
            off += *c;
        }
        let mut indices = vec![0u32; total];
        for (li, (p, r)) in lights.iter().enumerate() {
            let (a, b) = cell_range(p, *r);
            for iz in a[2]..=b[2] {
                for iy in a[1]..=b[1] {
                    for ix in a[0]..=b[0] {
                        if touches(p, *r, ix, iy, iz) {
                            let ci = idx_of(ix, iy, iz);
                            let slot = cells[ci][0] + cells[ci][1];
                            indices[slot as usize] = li as u32;
                            cells[ci][1] += 1;
                        }
                    }
                }
            }
        }
        Some(Self { origin: lo, cell, dims, cells, indices })
    }

    pub fn cell_of(&self, p: [f32; 3]) -> Option<usize> {
        let mut c = [0i32; 3];
        for k in 0..3 {
            c[k] = ((p[k] - self.origin[k]) / self.cell).floor() as i32;
            if c[k] < 0 || c[k] >= self.dims[k] as i32 {
                return None;
            }
        }
        Some(((c[2] as usize * self.dims[1] as usize) + c[1] as usize) * self.dims[0] as usize + c[0] as usize)
    }

    pub fn stats(&self) -> LightGridStats {
        let occupied = self.cells.iter().filter(|c| c[1] > 0).count() as u32;
        let max = self.cells.iter().map(|c| c[1]).max().unwrap_or(0);
        LightGridStats {
            cells_total: self.cells.len() as u32,
            cells_occupied: occupied,
            index_entries: self.indices.len() as u32,
            max_lights_per_cell: max,
            avg_lights_per_occupied_cell: if occupied > 0 { self.indices.len() as f32 / occupied as f32 } else { 0.0 },
        }
    }
}

/// Vose alias table (`O(N)` build, `O(1)` sampling). GPU layout per entry: `[prob, alias_index_bits, pdf, 0]`.
#[derive(Debug, Clone, Default)]
pub struct AliasTable {
    pub prob: Vec<f32>,
    pub alias: Vec<u32>,
    pub pdf: Vec<f32>,
}

impl AliasTable {
    pub fn build(weights: &[f32]) -> Self {
        let n = weights.len();
        if n == 0 {
            return Self::default();
        }
        let total: f64 = weights.iter().map(|&w| f64::from(w.max(0.0))).sum();
        let uniform = total <= 0.0;
        let pdf: Vec<f32> = weights
            .iter()
            .map(|&w| if uniform { 1.0 / n as f32 } else { (f64::from(w.max(0.0)) / total) as f32 })
            .collect();
        let mut scaled: Vec<f64> = pdf.iter().map(|&p| f64::from(p) * n as f64).collect();
        let mut prob = vec![1.0f32; n];
        let mut alias: Vec<u32> = (0..n as u32).collect();
        let mut small = Vec::new();
        let mut large = Vec::new();
        for (i, &s) in scaled.iter().enumerate() {
            if s < 1.0 {
                small.push(i);
            } else {
                large.push(i);
            }
        }
        while let (Some(&s), Some(&l)) = (small.last(), large.last()) {
            small.pop();
            large.pop();
            prob[s] = scaled[s] as f32;
            alias[s] = l as u32;
            scaled[l] = (scaled[l] + scaled[s]) - 1.0;
            if scaled[l] < 1.0 {
                small.push(l);
            } else {
                large.push(l);
            }
        }
        for i in large.into_iter().chain(small) {
            prob[i] = 1.0;
        }
        Self { prob, alias, pdf }
    }

    pub fn len(&self) -> usize {
        self.prob.len()
    }
    pub fn is_empty(&self) -> bool {
        self.prob.is_empty()
    }

    /// `u1 -> column`, `u2 -> accept/alias`, returns the sampled light index.
    pub fn sample(&self, u1: f32, u2: f32) -> usize {
        let n = self.len();
        let col = ((u1 * n as f32) as usize).min(n - 1);
        if u2 < self.prob[col] {
            col
        } else {
            self.alias[col] as usize
        }
    }

    pub fn to_gpu(&self) -> Vec<[f32; 4]> {
        (0..self.len())
            .map(|i| [self.prob[i], f32::from_bits(self.alias[i]), self.pdf[i], 0.0])
            .collect()
    }
}

/// Per-frame ReSTIR DI telemetry read back from the GPU stats buffer (host-visible, no stall beyond the frame fence).
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct RestirDiTelemetry {
    pub mode: u32,
    /// Lights registered beyond the 64 exact lights (before the 16,384 cap).
    pub tail_lights_registered: u32,
    /// Tail lights uploaded to the GPU (`min(registered, 16384)`), 0 when the mode is Off.
    pub tail_lights_uploaded: u32,
    /// Tail lights silently dropped by the traditional RTX path (Off mode) — the measured light loss.
    pub tail_lights_dropped_traditional: u32,
    pub pixels_processed: u32,
    pub rays_traced: u32,
    pub temporal_reuse_hits: u32,
    pub spatial_samples_accepted: u32,
    pub occluded_final_samples: u32,
    pub pixels_shaded: u32,
    pub rays_per_pixel: f32,
    pub gpu_ms: f32,
    pub history_valid: bool,
    /// Light-grid candidate source in use (false = alias-table fallback).
    pub grid_enabled: bool,
    pub grid_cells_total: u32,
    pub grid_cells_occupied: u32,
    pub grid_index_entries: u32,
    pub grid_max_lights_per_cell: u32,
    pub grid_avg_lights_per_occupied_cell: f32,
}

/// Minimum emissive luminance for an entity to become a light proxy (same threshold as the shader-side NEE filter).
pub const EMISSIVE_PROXY_MIN_LUMINANCE: f32 = 0.5;
/// Strongest emissive proxies that occupy exact RTX light slots (shaded by cs_prod_rt AND the GI probes).
pub const EMISSIVE_EXACT_SLOTS: usize = 16;

/// Area/power-weighted emissive proxy of an AABB emitter.
///
/// * Flat emitters (smallest extent <= 25% of the middle one: signs, screens, panels, windows) become a two-sided
///   `Rect` light (kind 3) with `I = L * A_face`, which reproduces the exact far-field irradiance `L A cos cos / d^2`.
/// * Volumetric emitters (bulbs, lamps, neon tubes) become an isotropic `Sphere` light (kind 5) with
///   `I = L * A_total / 4` (`A/4` is the orientation-averaged projected area of a convex body, Cauchy).
#[derive(Debug, Clone, Copy)]
pub struct EmissiveProxy {
    pub kind: u32,
    pub color: [f32; 3],
    pub intensity: f32,
    pub range: f32,
    /// Rect: half sizes along the light's `t`/`b` axes (see `rect_axes_for_normal`); Sphere: sample radius in both.
    pub half_u: f32,
    pub half_v: f32,
    pub source_radius: f32,
    /// Emission axis (rect normal); unused for spheres.
    pub axis: [f32; 3],
}

/// Index (0=X,1=Y,2=Z) of the axes mapped to the rect's `hw` (t) and `hh` (b) by the shader's `build_onb`.
fn rect_axes_for_normal(normal_axis: usize) -> (usize, usize) {
    match normal_axis {
        0 => (2, 1), // n = X: t = -Z, b = Y
        1 => (2, 0), // n = Y: t = Z,  b = X
        _ => (0, 1), // n = Z: t = X,  b = Y
    }
}

pub fn emissive_proxy(emission_rgb: [f32; 3], extents: [f32; 3]) -> EmissiveProxy {
    let lum = (0.2126 * emission_rgb[0] + 0.7152 * emission_rgb[1] + 0.0722 * emission_rgb[2]).max(1e-6);
    let color = [emission_rgb[0] / lum, emission_rgb[1] / lum, emission_rgb[2] / lum];
    let mut order = [0usize, 1, 2];
    order.sort_by(|&a, &b| extents[a].total_cmp(&extents[b]));
    let (smin, smid) = (extents[order[0]], extents[order[1]]);
    if smin <= 0.25 * smid {
        let n_axis = order[0];
        let (iu, iv) = rect_axes_for_normal(n_axis);
        let face = extents[iu] * extents[iv];
        let intensity = lum * face;
        let mut axis = [0.0f32; 3];
        axis[n_axis] = 1.0;
        EmissiveProxy {
            kind: 3,
            color,
            intensity,
            range: (intensity * 2.0 / 0.002).sqrt().clamp(2.0, 60.0),
            half_u: (extents[iu] * 0.5).max(0.05),
            half_v: (extents[iv] * 0.5).max(0.05),
            // For planar proxies this field locates the emitting face, not a softening radius.
            source_radius: 0.5 * smin,
            axis,
        }
    } else {
        let area = 2.0 * (extents[0] * extents[1] + extents[1] * extents[2] + extents[0] * extents[2]);
        let intensity = lum * area * 0.25;
        let r = (0.25 * (extents[0] + extents[1] + extents[2]) / 3.0).max(0.03);
        EmissiveProxy {
            kind: 5,
            color,
            intensity,
            range: (intensity / 0.002).sqrt().clamp(2.0, 60.0),
            half_u: r,
            half_v: r,
            source_radius: r,
            axis: [0.0, 1.0, 0.0],
        }
    }
}

/// Candidate-sampling importance of one tail light (`flux` proxy; strictly positive so no light is unreachable).
pub fn light_importance(color: [f32; 3], intensity: f32, range: f32, physical: bool, kind: u32) -> f32 {
    let lum = 0.2126 * color[0] + 0.7152 * color[1] + 0.0722 * color[2];
    let scale = if physical { 1.0 } else if kind == 2 { std::f32::consts::PI * 1.35 } else { std::f32::consts::PI };
    (lum * intensity.max(0.0) * scale * (1.0 + range.clamp(0.25, 64.0)).ln()).max(1e-6)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clustered_lighting::LightReservoir;
    use crate::shaders::compile_wgsl_to_spirv_rtx;

    fn lcg(state: &mut u64) -> f32 {
        *state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((*state >> 40) as f32) / (1u64 << 24) as f32
    }

    #[test]
    fn restir_di_wgsl_entry_points_compile_to_spirv() {
        for entry in ["cs_restir_temporal", "cs_restir_spatial", "cs_restir_reference"] {
            let spv = compile_wgsl_to_spirv_rtx(RESTIR_DI_WGSL, entry, naga::ShaderStage::Compute)
                .unwrap_or_else(|e| panic!("{entry} must compile: {e:?}"));
            assert!(spv.len() > 100, "{entry}");
        }
    }

    #[test]
    fn alias_table_reproduces_light_power_distribution() {
        let weights: Vec<f32> = (0..257).map(|i| 0.01 + (i % 17) as f32 * if i % 5 == 0 { 40.0 } else { 1.0 }).collect();
        let t = AliasTable::build(&weights);
        let total: f32 = weights.iter().sum();
        let mut hist = vec![0u32; weights.len()];
        let mut st = 0x1234_5678_9abc_def0u64;
        let n = 400_000;
        for _ in 0..n {
            hist[t.sample(lcg(&mut st), lcg(&mut st))] += 1;
        }
        let mut max_err = 0.0f32;
        for i in 0..weights.len() {
            let expect = weights[i] / total;
            let got = hist[i] as f32 / n as f32;
            if expect > 0.002 {
                max_err = max_err.max((got - expect).abs() / expect);
            }
            assert!((t.pdf[i] - expect).abs() < 1e-5);
        }
        assert!(max_err < 0.12, "alias sampling relative error {max_err}");
    }

    /// RIS with the target `p_hat = luminance` and the unbiased contribution weight must reproduce the
    /// brute-force sum in expectation (single-pixel, all lights unoccluded).
    #[test]
    fn ris_estimator_matches_brute_force_sum_in_expectation() {
        let contrib: Vec<f32> = (0..64).map(|i| if i < 3 { 50.0 } else { 0.05 + (i % 7) as f32 * 0.02 }).collect();
        let truth: f32 = contrib.iter().sum();
        let table = AliasTable::build(&contrib.iter().map(|c| c.sqrt()).collect::<Vec<_>>());
        let mut st = 42u64;
        let trials = 60_000;
        let mut acc = 0.0f64;
        for _ in 0..trials {
            let mut r = LightReservoir::default();
            let mut wsum_ris = 0.0f32;
            for _ in 0..8 {
                let li = table.sample(lcg(&mut st), lcg(&mut st));
                let w = contrib[li] / table.pdf[li];
                wsum_ris += w;
                r.update(li as u32, w, contrib[li], lcg(&mut st));
            }
            let _ = wsum_ris;
            // W = wsum / (M * p_hat)
            let wgt = r.unbiased_weight();
            acc += f64::from(contrib[r.selected_light as usize] * wgt);
        }
        let est = (acc / trials as f64) as f32;
        assert!((est - truth).abs() / truth < 0.03, "RIS expectation {est} vs {truth}");
    }

    #[test]
    fn temporal_m_cap_and_visibility_zeroing_follow_restir_rules() {
        let mut r = LightReservoir::default();
        for i in 0..40u32 {
            r.update(i % 4, 1.0, 1.0, 0.3);
        }
        r.clamp_history_m(20);
        assert_eq!(r.m_samples, 20);
        r.validate_visibility(false);
        assert_eq!(r.unbiased_weight(), 0.0);
    }

    #[test]
    fn light_grid_cells_list_every_light_that_reaches_them_and_ris_stays_unbiased() {
        let mut st = 77u64;
        let lights: Vec<([f32; 3], f32)> = (0..600)
            .map(|_| ([lcg(&mut st) * 40.0 - 20.0, lcg(&mut st) * 6.0, lcg(&mut st) * 30.0 - 15.0], 1.0 + lcg(&mut st) * 4.0))
            .collect();
        let g = LightGrid::build(&lights, MAX_GRID_CELLS, MAX_GRID_INDICES).expect("grid");
        let s = g.stats();
        assert!(s.cells_occupied > 0 && s.max_lights_per_cell >= 1);
        // Completeness: any point inside any light's range must find that light in its cell's list.
        for _ in 0..4000 {
            let li = (lcg(&mut st) * lights.len() as f32) as usize % lights.len();
            let (p, r) = lights[li];
            let q = [
                p[0] + (lcg(&mut st) * 2.0 - 1.0) * r * 0.55,
                p[1] + (lcg(&mut st) * 2.0 - 1.0) * r * 0.55,
                p[2] + (lcg(&mut st) * 2.0 - 1.0) * r * 0.55,
            ];
            let d2 = (q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2) + (q[2] - p[2]).powi(2);
            if d2 >= r * r {
                continue;
            }
            let ci = g.cell_of(q).expect("point inside grid bounds");
            let [off, cnt] = g.cells[ci];
            assert!(g.indices[off as usize..(off + cnt) as usize].contains(&(li as u32)), "light {li} missing in its cell");
        }
        // Unbiasedness: uniform draw from the cell list, w = contrib * count, estimates the in-range sum.
        let q = [1.0f32, 1.5, 2.0];
        let ci = g.cell_of(q).unwrap();
        let [off, cnt] = g.cells[ci];
        let list = &g.indices[off as usize..(off + cnt) as usize];
        let contrib = |li: u32| -> f32 {
            let (p, r) = lights[li as usize];
            let d = ((q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2) + (q[2] - p[2]).powi(2)).sqrt();
            if d >= r { 0.0 } else { (1.0 - d / r).powi(2) / (0.25 + d * d) }
        };
        let truth: f32 = (0..lights.len() as u32).map(contrib).sum();
        let mut acc = 0.0f64;
        let trials = 200_000;
        for _ in 0..trials {
            let li = list[((lcg(&mut st) * cnt as f32) as usize).min(cnt as usize - 1)];
            acc += f64::from(contrib(li) * cnt as f32);
        }
        let est = (acc / trials as f64) as f32;
        assert!((est - truth).abs() / truth.max(1e-6) < 0.03, "grid estimate {est} vs {truth}");
    }

    #[test]
    fn emissive_proxies_match_exact_far_field_irradiance_and_are_power_weighted() {
        let mut st = 5u64;
        // (1) Flat emitter (sign/screen): Rect proxy I = L*A_face reproduces the exact far-field irradiance.
        let l = 40.0f32;
        let ext = [0.1f32, 1.2, 0.5]; // thin along X
        let p = emissive_proxy([l; 3], ext);
        assert_eq!(p.kind, 3, "flat emitter must be a rect proxy");
        assert_eq!(p.axis, [1.0, 0.0, 0.0]);
        assert_eq!(p.source_radius, ext[0] * 0.5);
        for &d in &[3.0f32, 6.0] {
            let n = 200_000;
            let mut e = 0.0f64;
            for _ in 0..n {
                let y = (lcg(&mut st) - 0.5) * ext[1];
                let z = (lcg(&mut st) - 0.5) * ext[2];
                let r2 = d * d + y * y + z * z;
                let cos = d / r2.sqrt();
                e += f64::from(l * cos * cos / r2 * (ext[1] * ext[2]));
            }
            let exact = (e / n as f64) as f32;
            let proxy = p.intensity / (d * d);
            assert!((proxy - exact).abs() / exact < 0.05, "d={d}: rect proxy {proxy} exact {exact}");
        }
        // (2) Volumetric emitter: sphere proxy intensity equals the orientation-averaged projected area times L.
        let ext = [0.6f32, 0.5, 0.7];
        let s = emissive_proxy([l; 3], ext);
        assert_eq!(s.kind, 5);
        let mut acc = 0.0f64;
        let n = 400_000;
        for _ in 0..n {
            let z = 1.0 - 2.0 * lcg(&mut st);
            let phi = 2.0 * std::f32::consts::PI * lcg(&mut st);
            let r = (1.0 - z * z).max(0.0).sqrt();
            let (dx, dy, dz) = (r * phi.cos(), r * phi.sin(), z);
            acc += f64::from(dx.abs() * ext[1] * ext[2] + dy.abs() * ext[0] * ext[2] + dz.abs() * ext[0] * ext[1]);
        }
        let mean_proj = (acc / n as f64) as f32;
        assert!((s.intensity - l * mean_proj).abs() / s.intensity < 0.02, "{} vs {}", s.intensity, l * mean_proj);
        // (3) Power weighting.
        let a = emissive_proxy([1.0; 3], [1.0, 1.0, 1.0]);
        let b = emissive_proxy([2.0; 3], [1.0, 1.0, 1.0]);
        assert!((b.intensity / a.intensity - 2.0).abs() < 1e-5);
    }
    #[test]
    fn cfg_pod_layout_is_80_bytes_and_clamps() {
        assert_eq!(std::mem::size_of::<RestirCfgGpu>(), 80);
        let c = RestirCfgGpu::build(&RestirDiConfig { candidates: 99, spatial_taps: 99, ..Default::default() }, 1000, true, 34, 7);
        assert_eq!(c.cfg0[2], 32);
        assert_eq!(c.cfg1[0], 8);
        assert_eq!(c.cfg1[2] & 1, 1);
        assert_eq!(c.cfg1[3], 34);
        assert_eq!(RestirDiMode::from_env_str("ReSTIR"), RestirDiMode::Restir);
        assert_eq!(RestirDiMode::from_env_str("reference"), RestirDiMode::Reference);
        assert_eq!(RestirDiMode::from_env_str("off"), RestirDiMode::Off);
    }
}
