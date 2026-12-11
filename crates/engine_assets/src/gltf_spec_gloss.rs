//! Convert the legacy glTF specular/glossiness workflow to the engine's shared PBR model.

use anyhow::{ensure, Result};
use engine_core::material::{Material, MaterialBlendMode, TextureFilter};
use glam::{Vec3, Vec4};
use gltf::{image::Data, material::PbrSpecularGlossiness, texture::Info};
use image::{Rgba, RgbaImage};
use std::path::Path;

use super::gltf_images::{encode_cached_image, material_sampler, rgba8};

pub(super) const EXTENSION: &str = "KHR_materials_pbrSpecularGlossiness";

/// A single material UV stream cannot represent differently mapped source textures.
pub(super) fn compatible_mapping(
    diffuse: Option<&Info<'_>>,
    specular: Option<&Info<'_>>,
    raw_extension: Option<&serde_json::Value>,
) -> bool {
    let transformed = raw_extension.is_some_and(|ext| {
        ["diffuseTexture", "specularGlossinessTexture"]
            .iter()
            .any(|name| ext[*name]["extensions"]["KHR_texture_transform"].is_object())
    });
    !transformed
        && match (diffuse, specular) {
            (Some(diffuse), Some(specular)) => {
                let diffuse_sampler = material_sampler(diffuse.texture().sampler());
                let specular_sampler = material_sampler(specular.texture().sampler());
                diffuse.tex_coord() == specular.tex_coord()
                    && diffuse_sampler.wrap_u == specular_sampler.wrap_u
                    && diffuse_sampler.wrap_v == specular_sampler.wrap_v
            }
            _ => true,
        }
}

fn srgb_to_linear(value: f32) -> f32 {
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb(value: f32) -> f32 {
    if value <= 0.0031308 {
        12.92 * value
    } else {
        1.055 * value.powf(1.0 / 2.4) - 0.055
    }
}

fn srgb_pixel(image: &RgbaImage, x: u32, y: u32) -> Vec4 {
    let [red, green, blue, alpha] = image.get_pixel(x, y).0.map(|v| f32::from(v) / 255.0);
    Vec4::new(
        srgb_to_linear(red),
        srgb_to_linear(green),
        srgb_to_linear(blue),
        alpha,
    )
}

fn sample(
    image: Option<&RgbaImage>,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    nearest: bool,
) -> Vec4 {
    let Some(image) = image else { return Vec4::ONE };
    if image.dimensions() == (width, height) {
        return srgb_pixel(image, x, y);
    }
    // Resample in linear light, preserving the linear alpha/gloss channel.
    let u = ((x as f32 + 0.5) * image.width() as f32 / width as f32 - 0.5)
        .clamp(0.0, (image.width() - 1) as f32);
    let v = ((y as f32 + 0.5) * image.height() as f32 / height as f32 - 0.5)
        .clamp(0.0, (image.height() - 1) as f32);
    if nearest {
        return srgb_pixel(image, u.round() as u32, v.round() as u32);
    }
    let (i, j) = (u as u32, v as u32);
    let (right, bottom) = (
        (i + 1).min(image.width() - 1),
        (j + 1).min(image.height() - 1),
    );
    srgb_pixel(image, i, j)
        .lerp(srgb_pixel(image, right, j), u.fract())
        .lerp(
            srgb_pixel(image, i, bottom).lerp(srgb_pixel(image, right, bottom), u.fract()),
            v.fract(),
        )
}

/// Khronos metallic/roughness approximation. The diffuse contribution is scaled
/// by the specular strength before solving for the equivalent metallic factor.
fn convert(diffuse: Vec3, specular: Vec3, gloss: f32) -> (Vec3, f32, f32) {
    let perceptual = |v: Vec3| (v * v).dot(Vec3::new(0.299, 0.587, 0.114)).sqrt();
    const F0: f32 = 0.04;
    const EPS: f32 = 1e-6;
    let specular_brightness = perceptual(specular);
    let remaining_light = 1.0 - specular.max_element();
    let metallic = if specular_brightness < F0 {
        0.0
    } else {
        let b = perceptual(diffuse) * remaining_light / (1.0 - F0) + specular_brightness - 2.0 * F0;
        let c = F0 - specular_brightness;
        ((-b + (b * b - 4.0 * F0 * c).max(0.0).sqrt()) / (2.0 * F0)).clamp(0.0, 1.0)
    };
    let diffuse_base = diffuse * (remaining_light / (1.0 - F0) / (1.0 - metallic).max(EPS));
    let specular_base = (specular - Vec3::splat(F0 * (1.0 - metallic))) / metallic.max(EPS);
    let base = diffuse_base
        .lerp(specular_base, metallic * metallic)
        .clamp(Vec3::ZERO, Vec3::ONE);
    (base, metallic, 1.0 - gloss)
}

pub(super) fn apply(
    material: &mut Material,
    pbr: PbrSpecularGlossiness<'_>,
    images: &[Data],
    directory: &Path,
) -> Result<Option<u32>> {
    let diffuse = pbr.diffuse_texture();
    let specular = pbr.specular_glossiness_texture();
    let diffuse_factor = Vec4::from_array(pbr.diffuse_factor()).clamp(Vec4::ZERO, Vec4::ONE);
    let specular_factor = Vec3::from_array(pbr.specular_factor()).clamp(Vec3::ZERO, Vec3::ONE);
    let gloss = pbr.glossiness_factor().clamp(0.0, 1.0);
    let opaque = material.blend_mode == MaterialBlendMode::Opaque;
    let Some(info) = diffuse.as_ref().or(specular.as_ref()) else {
        let (base, metallic, roughness) =
            convert(diffuse_factor.truncate(), specular_factor, gloss);
        let alpha = if opaque { 1.0 } else { diffuse_factor.w };
        material.base_color = base.extend(alpha).to_array();
        material.opacity = alpha;
        material.metallic = metallic;
        material.roughness = roughness;
        return Ok(None);
    };
    let nearest = |texture: Option<&Info<'_>>| {
        texture.is_some_and(|texture| {
            material_sampler(texture.texture().sampler()).mag_filter == TextureFilter::Nearest
        })
    };
    let nearest_diffuse = nearest(diffuse.as_ref());
    let nearest_specular = nearest(specular.as_ref());
    let decode =
        |info: Option<&Info<'_>>| info.map(|info| &images[info.texture().source().index()]);
    let diffuse = decode(diffuse.as_ref());
    let specular = decode(specular.as_ref());
    let width = diffuse
        .iter()
        .chain(&specular)
        .map(|image| image.width)
        .max()
        .unwrap_or(1);
    let height = diffuse
        .iter()
        .chain(&specular)
        .map(|image| image.height)
        .max()
        .unwrap_or(1);
    // Bound the two derived maps even when source textures have different aspect ratios.
    ensure!(
        u64::from(width) * u64::from(height) <= 8192 * 8192,
        "spec/gloss conversion exceeds 64 Mi texels"
    );
    let mut hash = blake3::Hasher::new();
    hash.update(b"spec-gloss-conversion-v2");
    for val in diffuse_factor
        .to_array()
        .into_iter()
        .chain(specular_factor.to_array())
        .chain([gloss])
    {
        hash.update(&val.to_le_bytes());
    }
    hash.update(&[
        u8::from(opaque),
        u8::from(nearest_diffuse),
        u8::from(nearest_specular),
    ]);
    for input in [diffuse, specular] {
        if let Some(data) = input {
            hash.update(&[1, data.format as u8]);
            hash.update(&data.width.to_le_bytes());
            hash.update(&data.height.to_le_bytes());
            hash.update(blake3::hash(&data.pixels).as_bytes());
        } else {
            hash.update(&[0]);
        }
    }
    let key = hash.finalize();
    let albedo_path = directory.join(format!("spec-gloss-{key}-base.png"));
    let mr_path = directory.join(format!("spec-gloss-{key}-mr.png"));
    if !(albedo_path.is_file() && mr_path.is_file()) {
        let diffuse = diffuse.map(rgba8);
        let specular = specular.map(rgba8);
        let mut albedo = RgbaImage::new(width, height);
        let mut mr = RgbaImage::new(width, height);
        let to_byte = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
        for (x, y, texel) in albedo.enumerate_pixels_mut() {
            let diffuse =
                sample(diffuse.as_ref(), x, y, width, height, nearest_diffuse) * diffuse_factor;
            let specular = sample(specular.as_ref(), x, y, width, height, nearest_specular);
            let (base, metallic, roughness) = convert(
                diffuse.truncate(),
                specular.truncate() * specular_factor,
                specular.w * gloss,
            );
            let alpha = if opaque { 1.0 } else { diffuse.w };
            let [r, g, b] = base.to_array().map(|v| to_byte(linear_to_srgb(v)));
            *texel = Rgba([r, g, b, to_byte(alpha)]);
            mr.put_pixel(
                x,
                y,
                Rgba([255, to_byte(roughness), to_byte(metallic), 255]),
            );
        }
        encode_cached_image(&albedo_path, &albedo)?;
        encode_cached_image(&mr_path, &mr)?;
    }
    let sampler = material_sampler(info.texture().sampler());
    material.texture_samplers[0] = Some(sampler);
    material.texture_samplers[2] = Some(sampler);
    material.albedo_texture = Some(albedo_path.to_string_lossy().into_owned());
    material.metallic_roughness_texture = Some(mr_path.to_string_lossy().into_owned());
    material.base_color = [1.0; 4];
    material.opacity = 1.0;
    material.metallic = 1.0;
    material.roughness = 1.0;
    Ok(Some(info.tex_coord()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spec_gloss_preserves_dielectric_base_and_linear_gloss() {
        let diffuse = Vec3::new(0.4, 0.2, 0.1);
        let (base, metallic, roughness) = convert(diffuse, Vec3::splat(0.04), 0.75);
        assert!(base.abs_diff_eq(diffuse, 1e-6));
        assert!(metallic.abs() <= 1e-6);
        assert_eq!(roughness, 0.25);
        let encoded = RgbaImage::from_pixel(1, 1, Rgba([128, 128, 128, 128]));
        let linear = srgb_pixel(&encoded, 0, 0);
        assert!((linear.x - 0.21586).abs() < 1e-5);
        assert!((linear.w - 128.0 / 255.0).abs() < 1e-6);
    }

    #[test]
    fn spec_gloss_rejects_texture_transforms_it_cannot_preserve() {
        let source = serde_json::json!({
            "diffuseTexture": { "extensions": { "KHR_texture_transform": { "offset": [0.1, 0.0] } } }
        });
        assert!(!compatible_mapping(None, None, Some(&source)));
    }
}
