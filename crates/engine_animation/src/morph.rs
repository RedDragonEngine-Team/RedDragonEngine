//! Sampling glTF-style blendshape weight tracks without baking their curves.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub enum WeightInterpolation {
    Step,
    Linear,
    CubicSpline,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(try_from = "SerializedTrack")]
pub struct MorphWeightTrack {
    times: Vec<f32>,
    values: Vec<f32>,
    targets: usize,
    interpolation: WeightInterpolation,
}

#[derive(Deserialize)]
struct SerializedTrack {
    times: Vec<f32>,
    values: Vec<f32>,
    targets: usize,
    interpolation: WeightInterpolation,
}

impl TryFrom<SerializedTrack> for MorphWeightTrack {
    type Error = &'static str;

    fn try_from(track: SerializedTrack) -> Result<Self, Self::Error> {
        Self::new(
            track.times,
            track.values,
            track.targets,
            track.interpolation,
        )
        .ok_or("invalid morph weight track")
    }
}

impl MorphWeightTrack {
    pub fn new(
        times: Vec<f32>,
        values: Vec<f32>,
        targets: usize,
        interpolation: WeightInterpolation,
    ) -> Option<Self> {
        let records = if matches!(interpolation, WeightInterpolation::CubicSpline) {
            3
        } else {
            1
        };
        let expected = times.len().checked_mul(targets)?.checked_mul(records)?;
        if times.is_empty()
            || targets == 0
            || values.len() != expected
            || !times.iter().all(|time| time.is_finite() && *time >= 0.0)
            || !times.windows(2).all(|keys| keys[0] < keys[1])
            || !values.iter().all(|weight| weight.is_finite())
        {
            return None;
        }
        Some(Self {
            times,
            values,
            targets,
            interpolation,
        })
    }

    pub fn duration(&self) -> f32 {
        *self.times.last().unwrap()
    }

    /// Sample with glTF endpoint clamping. Looping is a property of the caller.
    pub fn sample_into(&self, time: f32, weights: &mut Vec<f32>) {
        let upper = self.times.partition_point(|&key| key <= time);
        let left = upper.saturating_sub(1);
        let right = upper.min(self.times.len() - 1);
        weights.resize(self.targets, 0.0);
        if left == right || matches!(self.interpolation, WeightInterpolation::Step) {
            let key = if matches!(self.interpolation, WeightInterpolation::CubicSpline) {
                left * 3 + 1
            } else {
                left
            };
            weights.copy_from_slice(&self.values[key * self.targets..(key + 1) * self.targets]);
            return;
        }
        let dt = self.times[right] - self.times[left];
        let t = (time - self.times[left]) / dt;
        if matches!(self.interpolation, WeightInterpolation::Linear) {
            for (i, weight) in weights.iter_mut().enumerate() {
                let a = self.values[left * self.targets + i];
                let b = self.values[right * self.targets + i];
                *weight = a * (1.0 - t) + b * t;
            }
        } else {
            let t2 = t * t;
            let t3 = t2 * t;
            for (i, weight) in weights.iter_mut().enumerate() {
                let a = (left * 3 + 1) * self.targets + i;
                let b = (right * 3 + 1) * self.targets + i;
                *weight = (2.0 * t3 - 3.0 * t2 + 1.0) * self.values[a]
                    + (t3 - 2.0 * t2 + t) * dt * self.values[a + self.targets]
                    + (-2.0 * t3 + 3.0 * t2) * self.values[b]
                    + (t3 - t2) * dt * self.values[b - self.targets];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_multiple_weights_and_scales_spline_derivatives_by_key_duration() {
        let mut actual = Vec::new();
        for (mode, values, expected) in [
            (
                WeightInterpolation::Step,
                vec![0.0, 1.0, 1.0, 0.0],
                [0.0, 1.0],
            ),
            (
                WeightInterpolation::Linear,
                vec![0.0, 1.0, 1.0, 0.0],
                [0.5, 0.5],
            ),
            (
                WeightInterpolation::CubicSpline,
                vec![0.0, 0.0, 0.0, 1.0, 2.0, -2.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0],
                [1.0, 0.0],
            ),
        ] {
            let track = MorphWeightTrack::new(vec![1.0, 3.0], values, 2, mode).unwrap();
            track.sample_into(2.0, &mut actual);
            assert_eq!(actual, expected);
            track.sample_into(0.0, &mut actual);
            assert_eq!(actual, [0.0, 1.0]);
            track.sample_into(4.0, &mut actual);
            assert_eq!(actual, [1.0, 0.0]);
        }
    }
}
