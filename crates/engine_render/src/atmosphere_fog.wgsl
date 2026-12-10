// Integral of exp(-falloff * max(y, 0)); end_y is the distance-clipped endpoint.
fn fog_height_optical_length(start_y: f32, end_y: f32, path_length: f32, falloff: f32) -> f32 {
    let low = min(start_y, end_y);
    let high = max(start_y, end_y);
    let k = max(falloff, 0.0);
    if (high <= 0.0 || k == 0.0) {
        return path_length;
    }

    let base = max(low, 0.0);
    let x = k * (high - base);
    var mean: f32;
    if (x < 0.05) {
        // Taylor series for (1 - exp(-x)) / x, including the horizontal limit.
        mean = 1.0 + x * (-0.5 + x * (1.0 / 6.0 - x / 24.0));
    } else {
        mean = (1.0 - exp(-x)) / x;
    }
    mean *= exp(-k * base);
    if (low < 0.0) {
        let span = high - low;
        return path_length * ((-low / span) + (high / span) * mean);
    }
    return path_length * mean;
}
