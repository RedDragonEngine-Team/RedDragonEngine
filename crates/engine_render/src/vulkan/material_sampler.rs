use ash::vk;
use engine_core::material::{MaterialSampler, TextureFilter, TextureMipFilter, TextureWrap};

pub(crate) fn sampler_info(sampler: MaterialSampler) -> vk::SamplerCreateInfo<'static> {
    let filter = |value| match value {
        TextureFilter::Nearest => vk::Filter::NEAREST,
        TextureFilter::Linear => vk::Filter::LINEAR,
    };
    let address = |value| match value {
        TextureWrap::Repeat => vk::SamplerAddressMode::REPEAT,
        TextureWrap::ClampToEdge => vk::SamplerAddressMode::CLAMP_TO_EDGE,
        TextureWrap::MirroredRepeat => vk::SamplerAddressMode::MIRRORED_REPEAT,
    };
    let (mipmap_mode, max_lod) = match sampler.mip_filter {
        // With nearest mip selection this keeps level zero while permitting
        // minification to use a different filter than magnification.
        TextureMipFilter::Disabled => (vk::SamplerMipmapMode::NEAREST, 0.25),
        TextureMipFilter::Nearest => (vk::SamplerMipmapMode::NEAREST, vk::LOD_CLAMP_NONE),
        TextureMipFilter::Linear => (vk::SamplerMipmapMode::LINEAR, vk::LOD_CLAMP_NONE),
    };
    vk::SamplerCreateInfo::default()
        .mag_filter(filter(sampler.mag_filter))
        .min_filter(filter(sampler.min_filter))
        .mipmap_mode(mipmap_mode)
        .address_mode_u(address(sampler.wrap_u))
        .address_mode_v(address(sampler.wrap_v))
        .address_mode_w(vk::SamplerAddressMode::REPEAT)
        .max_lod(max_lod)
}
