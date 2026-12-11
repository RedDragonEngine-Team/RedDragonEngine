use std::collections::HashMap;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::{Context, Result};
use gltf::image::{Data, Format};
use image::ImageEncoder;

static TEMP_ID: AtomicU64 = AtomicU64::new(0);

/// Decoded source images, keyed by glTF image index so shared textures are
/// written once per import. Content-addressed paths also survive reimports.
pub(crate) struct GltfImages<'a> {
    images: &'a [Data],
    paths: HashMap<(usize, bool), String>,
    directory: PathBuf,
}

impl<'a> GltfImages<'a> {
    pub(crate) fn new(images: &'a [Data], directory: PathBuf) -> Self {
        Self {
            images,
            paths: HashMap::new(),
            directory,
        }
    }

    pub(crate) fn texture_path(&mut self, index: usize, force_opaque: bool) -> Result<String> {
        let key = (index, force_opaque);
        if let Some(path) = self.paths.get(&key) {
            return Ok(path.clone());
        }
        let mut rgba = rgba8(&self.images[index]);
        if force_opaque {
            for pixel in rgba.pixels_mut() {
                pixel[3] = 255;
            }
        }
        let path = write_image(&self.directory, &rgba)
            .with_context(|| format!("Caching glTF image {index}"))?
            .to_string_lossy()
            .into_owned();
        self.paths.insert(key, path.clone());
        Ok(path)
    }
}

pub(crate) fn material_sampler(
    sampler: gltf::texture::Sampler<'_>,
) -> engine_core::material::MaterialSampler {
    use engine_core::material::{MaterialSampler, TextureFilter, TextureMipFilter, TextureWrap};
    use gltf::texture::{MagFilter, MinFilter, WrappingMode};

    let wrap = |value| match value {
        WrappingMode::Repeat => TextureWrap::Repeat,
        WrappingMode::ClampToEdge => TextureWrap::ClampToEdge,
        WrappingMode::MirroredRepeat => TextureWrap::MirroredRepeat,
    };
    let (min_filter, mip_filter) = match sampler.min_filter() {
        Some(MinFilter::Nearest) => (TextureFilter::Nearest, TextureMipFilter::Disabled),
        Some(MinFilter::Linear) => (TextureFilter::Linear, TextureMipFilter::Disabled),
        Some(MinFilter::NearestMipmapNearest) => {
            (TextureFilter::Nearest, TextureMipFilter::Nearest)
        }
        Some(MinFilter::LinearMipmapNearest) => (TextureFilter::Linear, TextureMipFilter::Nearest),
        Some(MinFilter::NearestMipmapLinear) => (TextureFilter::Nearest, TextureMipFilter::Linear),
        Some(MinFilter::LinearMipmapLinear) | None => {
            (TextureFilter::Linear, TextureMipFilter::Linear)
        }
    };
    MaterialSampler {
        wrap_u: wrap(sampler.wrap_s()),
        wrap_v: wrap(sampler.wrap_t()),
        mag_filter: match sampler.mag_filter() {
            Some(MagFilter::Nearest) => TextureFilter::Nearest,
            Some(MagFilter::Linear) | None => TextureFilter::Linear,
        },
        min_filter,
        mip_filter,
    }
}

fn rgba8(data: &Data) -> image::RgbaImage {
    let (channels, bytes_per_channel) = match data.format {
        Format::R8 => (1, 1),
        Format::R8G8 => (2, 1),
        Format::R8G8B8 => (3, 1),
        Format::R8G8B8A8 => (4, 1),
        Format::R16 => (1, 2),
        Format::R16G16 => (2, 2),
        Format::R16G16B16 => (3, 2),
        Format::R16G16B16A16 => (4, 2),
        Format::R32G32B32FLOAT => (3, 4),
        Format::R32G32B32A32FLOAT => (4, 4),
    };
    let mut rgba = Vec::with_capacity(data.width as usize * data.height as usize * 4);
    for pixel in data.pixels.chunks_exact(channels * bytes_per_channel) {
        let read = |channel: usize| {
            let start = channel * bytes_per_channel;
            match bytes_per_channel {
                1 => pixel[start],
                2 => {
                    let encoded = u16::from_ne_bytes([pixel[start], pixel[start + 1]]);
                    ((u32::from(encoded) + 128) / 257) as u8
                }
                _ => {
                    let encoded = f32::from_ne_bytes(pixel[start..start + 4].try_into().unwrap());
                    (encoded.clamp(0.0, 1.0) * 255.0).round() as u8
                }
            }
        };
        let red = read(0);
        let rgb = if channels < 3 {
            [red; 3]
        } else {
            [red, read(1), read(2)]
        };
        let alpha = match channels {
            2 => read(1),
            4 => read(3),
            _ => 255,
        };
        rgba.extend_from_slice(&[rgb[0], rgb[1], rgb[2], alpha]);
    }
    image::RgbaImage::from_raw(data.width, data.height, rgba)
        .expect("glTF decoded image dimensions")
}

fn write_image(directory: &Path, image: &image::RgbaImage) -> Result<PathBuf> {
    let (w, h) = image.dimensions();
    let mut hash = blake3::Hasher::new();
    hash.update(&w.to_le_bytes());
    hash.update(&h.to_le_bytes());
    hash.update(image.as_raw());
    std::fs::create_dir_all(directory)?;
    let path = directory.join(format!("{}.png", hash.finalize()));
    if path.is_file() {
        return Ok(path);
    }

    write_atomic(&path, |writer| {
        image::codecs::png::PngEncoder::new(writer).write_image(
            image.as_raw(),
            w,
            h,
            image::ExtendedColorType::Rgba8,
        )?;
        Ok(())
    })?;
    Ok(path)
}

pub(crate) fn write_atomic(
    path: &Path,
    write: impl FnOnce(&mut BufWriter<std::fs::File>) -> Result<()>,
) -> Result<()> {
    let directory = path
        .parent()
        .context("Asset path has no parent directory")?;
    std::fs::create_dir_all(directory)?;
    let id = TEMP_ID.fetch_add(1, Ordering::Relaxed);
    let temp = directory.join(format!(".gltf-{}-{id}.tmp", std::process::id()));
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)?;
    let result = (|| -> Result<()> {
        let mut writer = BufWriter::new(file);
        write(&mut writer)?;
        writer.flush()?;
        drop(writer);
        std::fs::rename(&temp, path)?;
        Ok(())
    })();
    let _ = std::fs::remove_file(temp);
    result
}

/// Make a project-local copy without retaining authored external URI paths.
pub fn copy_gltf_with_dependencies(source: &Path, target: &Path) -> Result<()> {
    let bytes = std::fs::read(source)?;
    let gltf::Gltf { document, blob } = gltf::Gltf::from_slice(&bytes)?;
    let external = |uri: &str| !uri.starts_with("data:");
    let external_buffers: Vec<_> = document
        .buffers()
        .filter_map(|buffer| match buffer.source() {
            gltf::buffer::Source::Uri(uri) if external(uri) => Some(buffer.index()),
            _ => None,
        })
        .collect();
    let external_images: Vec<_> = document
        .images()
        .filter_map(|image| match image.source() {
            gltf::image::Source::Uri { uri, .. } if external(uri) => Some(image.index()),
            _ => None,
        })
        .collect();

    if external_buffers.is_empty() && external_images.is_empty() {
        return write_atomic(target, |writer| Ok(writer.write_all(&bytes)?));
    }

    let binary = bytes.starts_with(b"glTF");
    let glb = binary
        .then(|| gltf::binary::Glb::from_slice(&bytes))
        .transpose()?;
    let json_bytes = glb
        .as_ref()
        .map_or(bytes.as_slice(), |glb| glb.json.as_ref());
    let mut json: serde_json::Value = serde_json::from_slice(json_bytes)?;
    let dependencies = "_gltf_sources";
    let directory = target
        .parent()
        .context("Model target has no parent directory")?
        .join(dependencies);
    let buffers = gltf::import_buffers(&document, source.parent(), blob)?;
    for index in external_buffers {
        let buffer = &buffers[index].0;
        let name = format!("{}.bin", blake3::hash(buffer));
        let path = directory.join(&name);
        if !path.is_file() {
            write_atomic(&path, |writer| Ok(writer.write_all(buffer)?))?;
        }
        json["buffers"][index]["uri"] = format!("{dependencies}/{name}").into();
    }

    if !external_images.is_empty() {
        let images = gltf::import_images(&document, source.parent(), &buffers)?;
        for index in external_images {
            let path = write_image(&directory, &rgba8(&images[index]))?;
            let name = path
                .file_name()
                .context("Generated glTF image has no name")?
                .to_string_lossy();
            json["images"][index]["uri"] = format!("{dependencies}/{name}").into();
            json["images"][index]["mimeType"] = "image/png".into();
        }
    }

    write_atomic(target, |writer| {
        if let Some(mut glb) = glb {
            glb.json = std::borrow::Cow::Owned(serde_json::to_vec(&json)?);
            glb.to_writer(writer)?;
        } else {
            serde_json::to_writer(writer, &json)?;
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_core::material::{
        MaterialBlendMode, MaterialSampler, TextureFilter, TextureMipFilter, TextureWrap,
    };
    use serde_json::json;

    #[test]
    fn copied_gltf_and_glb_bind_local_pbr_images_and_masked_alpha() -> Result<()> {
        let root = std::env::temp_dir().join(format!(
            "dragon-gltf-test-{}-{}",
            std::process::id(),
            TEMP_ID.fetch_add(1, Ordering::Relaxed),
        ));
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let source = root.join("source");
        let project = root.join("project");
        std::fs::create_dir(&root)?;
        let _cleanup = Cleanup(root.clone());
        std::fs::create_dir(&source)?;

        let values = [
            0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.5, 0.0, 0.0, 0.5, 0.25,
            0.25, 0.75, 0.25, 0.25, 0.75, 1.0, 1.0, 1.0, 0.4, 1.0, 1.0, 1.0, 0.4, 1.0, 1.0, 1.0,
            0.4,
        ];
        let bytes: Vec<_> = values.into_iter().flat_map(f32::to_le_bytes).collect();
        std::fs::write(source.join("geometry.bin"), &bytes)?;
        image::RgbaImage::from_pixel(2, 2, image::Rgba([90, 160, 220, 47]))
            .save(source.join("color map.png"))?;
        let model = json!({
            "asset": { "version": "2.0" },
            "buffers": [{ "uri": "geometry.bin", "byteLength": bytes.len() }],
            "bufferViews": [
                { "buffer": 0, "byteOffset": 0, "byteLength": 36 },
                { "buffer": 0, "byteOffset": 36, "byteLength": 24 },
                { "buffer": 0, "byteOffset": 60, "byteLength": 24 },
                { "buffer": 0, "byteOffset": 84, "byteLength": 48 }
            ],
            "accessors": [
                { "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3", "min": [0,0,0], "max": [1,1,0] },
                { "bufferView": 1, "componentType": 5126, "count": 3, "type": "VEC2" },
                { "bufferView": 2, "componentType": 5126, "count": 3, "type": "VEC2" },
                { "bufferView": 3, "componentType": 5126, "count": 3, "type": "VEC4" }
            ],
            "images": [{ "uri": "color%20map.png" }],
            "samplers": [
                { "wrapS": 33071, "wrapT": 33648, "magFilter": 9728, "minFilter": 9985 },
                { "wrapS": 10497, "wrapT": 10497, "magFilter": 9729, "minFilter": 9728 }
            ],
            "textures": [{ "source": 0, "sampler": 0 }, { "source": 0, "sampler": 1 }],
            "materials": [{
                "name": "MaskedLeaf",
                "alphaMode": "MASK",
                "alphaCutoff": 0.65,
                "doubleSided": true,
                "pbrMetallicRoughness": {
                    "baseColorFactor": [1, 1, 1, 0.8],
                    "baseColorTexture": { "index": 0, "texCoord": 1 },
                    "metallicRoughnessTexture": { "index": 1, "texCoord": 1 }
                },
                "normalTexture": { "index": 0, "texCoord": 0 },
                "emissiveFactor": [0.2, 0.4, 0.5],
                "emissiveTexture": { "index": 0, "texCoord": 1 }
            }, {
                "name": "OpaqueLeaf",
                "pbrMetallicRoughness": {
                    "baseColorFactor": [1, 1, 1, 0.8],
                    "baseColorTexture": { "index": 0 }
                }
            }],
            "meshes": [{ "primitives": [
                { "attributes": { "POSITION": 0, "TEXCOORD_0": 1, "TEXCOORD_1": 2, "COLOR_0": 3 }, "material": 0 },
                { "attributes": { "POSITION": 0, "TEXCOORD_0": 1, "TEXCOORD_1": 2, "COLOR_0": 3 }, "material": 1 }
            ]}]
        });
        let json_bytes = serde_json::to_vec(&model)?;
        let glb = gltf::binary::Glb {
            header: gltf::binary::Header {
                magic: *b"glTF",
                version: 2,
                length: 0,
            },
            json: std::borrow::Cow::Borrowed(&json_bytes),
            bin: None,
        };
        std::fs::write(source.join("leaf.gltf"), &json_bytes)?;
        std::fs::write(source.join("leaf.glb"), glb.to_vec()?)?;
        for file in ["leaf.gltf", "leaf.glb"] {
            copy_gltf_with_dependencies(&source.join(file), &project.join(file))?;
        }
        std::fs::rename(&source, root.join("relocated"))?;

        for file in ["leaf.gltf", "leaf.glb"] {
            let bundle =
                crate::import_gltf_with_texture_dir(&project.join(file), &project.join("maps"))?;
            let masked = &bundle.materials[0];
            assert_eq!(masked.blend_mode, MaterialBlendMode::Masked);
            assert_eq!(masked.opacity, 0.8);
            assert_eq!(masked.alpha_cutoff, 0.65);
            assert!(masked.double_sided);
            assert_eq!(masked.albedo_texture, masked.metallic_roughness_texture);
            assert_eq!(masked.albedo_texture, masked.emissive_texture);
            assert_eq!(
                masked.texture_samplers[0],
                Some(MaterialSampler {
                    wrap_u: TextureWrap::ClampToEdge,
                    wrap_v: TextureWrap::MirroredRepeat,
                    mag_filter: TextureFilter::Nearest,
                    min_filter: TextureFilter::Linear,
                    mip_filter: TextureMipFilter::Nearest,
                })
            );
            assert!(masked.texture_samplers[1].is_none());
            assert_eq!(
                masked.texture_samplers[2].unwrap().mip_filter,
                TextureMipFilter::Disabled
            );
            assert_eq!(masked.texture_samplers[3], masked.texture_samplers[0]);
            assert!(
                masked.normal_texture.is_none(),
                "Unsupported UV stream must be reported"
            );
            assert!(bundle
                .warnings
                .iter()
                .any(|message| message.contains("TEXCOORD_0")));
            assert_eq!(bundle.meshes[0].vertices[0].uv, [0.25, 0.25]);
            assert_eq!(bundle.meshes[0].vertices[0].color[3], 0.4);

            let image = |path: &str| image::open(path).unwrap().to_rgba8();
            assert_eq!(
                image(masked.albedo_texture.as_deref().unwrap())
                    .get_pixel(0, 0)
                    .0,
                [90, 160, 220, 47]
            );
            let opaque = &bundle.materials[1];
            assert_eq!(opaque.blend_mode, MaterialBlendMode::Opaque);
            assert_eq!(opaque.opacity, 1.0);
            assert_eq!(
                image(opaque.albedo_texture.as_deref().unwrap()).get_pixel(0, 0)[3],
                255
            );
            assert_eq!(bundle.meshes[1].vertices[0].color[3], 1.0);
        }
        assert_eq!(std::fs::read_dir(project.join("maps"))?.count(), 2);
        Ok(())
    }
}
