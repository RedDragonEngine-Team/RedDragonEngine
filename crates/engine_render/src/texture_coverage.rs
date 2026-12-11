use engine_core::material::{Material, MaterialBlendMode};

/// Effective UNORM8 texture cutoff for a masked material with unit vertex alpha.
/// Zero means ordinary mips. Vertex alpha still participates in shading at runtime.
pub fn alpha_coverage_cutoff(material: &Material) -> u8 {
    let opacity = material.opacity.clamp(0.0, 1.0);
    let cutoff = material.alpha_cutoff.clamp(0.0, 1.0);
    if material.blend_mode != MaterialBlendMode::Masked || cutoff <= 0.0 || cutoff > opacity {
        return 0;
    }
    ((cutoff / opacity) * 255.0).ceil() as u8
}

/// Build RGBA8 mips whose passing texel fraction is as close to level zero as
/// the mip histogram permits. Keep an unadjusted chain for downsampling so
/// corrections at one level cannot compound at subsequent levels.
pub(crate) fn coverage_mips(image: image::RgbaImage, cutoff: u8, srgb: bool) -> Vec<Vec<u8>> {
    debug_assert!(cutoff > 0);
    let dimensions = image.dimensions();
    let base_count = u64::from(dimensions.0) * u64::from(dimensions.1);
    let base_covered = image.pixels().filter(|pixel| pixel[3] >= cutoff).count() as u64;
    let mut mips = Vec::new();
    let mut source = image;
    while source.width() > 1 || source.height() > 1 {
        let w = (source.width() / 2).max(1);
        let h = (source.height() / 2).max(1);
        let next = downsample(&source, w, h, srgb);
        mips.push(source.into_raw());
        source = next;
    }
    mips.push(source.into_raw());

    for mip in mips.iter_mut().skip(1) {
        let mut histogram = [0u64; 256];
        for pixel in mip.chunks_exact(4) {
            histogram[pixel[3] as usize] += 1;
        }
        let target = base_covered * (mip.len() as u64 / 4);
        let mut covered = 0u64;
        // A threshold of 256 rejects the whole mip, and zero-alpha texels
        // never become opaque through rescaling.
        let mut best = (target, 256u16.abs_diff(u16::from(cutoff)));
        let mut threshold = 256u16;
        for alpha in (1u16..=255).rev() {
            covered += histogram[alpha as usize];
            let candidate = (
                (covered * base_count).abs_diff(target),
                alpha.abs_diff(u16::from(cutoff)),
            );
            if candidate < best {
                best = candidate;
                threshold = alpha;
            }
        }
        for pixel in mip.chunks_exact_mut(4) {
            pixel[3] = ((u16::from(pixel[3]) * u16::from(cutoff)) / threshold).min(255) as u8;
        }
    }
    mips
}

fn downsample(source: &image::RgbaImage, width: u32, height: u32, srgb: bool) -> image::RgbaImage {
    let filter = image::imageops::FilterType::Triangle;
    if !srgb {
        return image::imageops::resize(source, width, height, filter);
    }

    let linear = image::Rgba32FImage::from_fn(source.width(), source.height(), |x, y| {
        let [r, g, b, a] = source
            .get_pixel(x, y)
            .0
            .map(|value| f32::from(value) / 255.0);
        let decode = |value: f32| {
            if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        image::Rgba([decode(r), decode(g), decode(b), a])
    });
    let resized = image::imageops::resize(&linear, width, height, filter);
    image::RgbaImage::from_fn(width, height, |x, y| {
        let [r, g, b, a] = resized.get_pixel(x, y).0;
        let byte = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
        let encode = |value: f32| {
            byte(if value <= 0.0031308 {
                12.92 * value
            } else {
                1.055 * value.powf(1.0 / 2.4) - 0.055
            })
        };
        image::Rgba([encode(r), encode(g), encode(b), byte(a)])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn srgb_mip_filters_rgb_in_linear_space_and_preserves_linear_alpha() {
        let source = image::RgbaImage::from_fn(2, 1, |x, _| {
            if x == 0 {
                image::Rgba([0, 0, 0, 128])
            } else {
                image::Rgba([255, 255, 255, 128])
            }
        });
        assert_eq!(
            downsample(&source, 1, 1, true).get_pixel(0, 0).0,
            [188, 188, 188, 128]
        );
    }

    #[test]
    fn coverage_mips_keep_opaque_detail_that_average_filtering_loses() {
        let base = image::RgbaImage::from_fn(8, 8, |x, y| {
            image::Rgba([90, 150, 42, if x < 4 && (x + y) % 2 == 0 { 255 } else { 0 }])
        });
        let cutoff = 166;
        let ordinary = image::imageops::resize(&base, 4, 4, image::imageops::FilterType::Triangle);
        assert!(ordinary.pixels().all(|pixel| pixel[3] < cutoff));

        let reference = base.as_raw().clone();
        let mips = coverage_mips(base, cutoff, false);
        assert_eq!(mips[0], reference);
        let first = &mips[1];
        let covered = first
            .chunks_exact(4)
            .filter(|pixel| pixel[3] >= cutoff)
            .count();
        assert_eq!(covered, 4);
        assert_eq!(
            mips.iter().map(Vec::len).collect::<Vec<_>>(),
            [256, 64, 16, 4]
        );
    }
}
