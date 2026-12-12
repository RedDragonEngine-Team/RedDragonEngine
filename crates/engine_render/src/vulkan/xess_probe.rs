//! Optional single-frame XeSS-SR diagnostic for a static, full-frame camera.
//! Layouts mirror Intel XeSS-SR 2.0.2 xess_vk.h (8-byte packing, Windows x64).
//! The production camera continues to use the native resolve on failure.
use super::*;
use anyhow::{ensure, bail};
use libloading::Library;
use std::ffi::c_void;
use std::path::Path;

type Handle = *mut c_void;
type Destroy = unsafe extern "C" fn(Handle) -> i32;

#[repr(C)]
#[derive(Default,Copy,Clone)]
struct ImageInfo {
    view: vk::ImageView,
    image: vk::Image,
    range: vk::ImageSubresourceRange,
    format: vk::Format,
    extent: vk::Extent2D,
}

#[repr(C)]
#[derive(Default)]
struct Init {
    output: vk::Extent2D,
    quality: i32,
    flags: u32,
    node_masks: [u32;2],
    heaps_offsets_cache: [u64;5],
}

#[repr(C)]
#[derive(Default)]
struct Execute {
    color: ImageInfo,
    velocity: ImageInfo,
    depth: ImageInfo,
    exposure: ImageInfo,
    responsive: ImageInfo,
    output: ImageInfo,
    jitter: [f32;2],
    scale: f32,
    reset: u32,
    input: vk::Extent2D,
    offsets: [[u32;2];6],
}

struct Probe<'a> {
    renderer: &'a VulkanRenderer,
    context: Handle,
    destroy: Destroy,
    command: vk::CommandBuffer,
    images: Vec<(vk::Image, vk::DeviceMemory, vk::ImageView)>,
    staging: Option<GpuBuffer>,
}

impl Drop for Probe<'_> {
    fn drop(&mut self) {
        unsafe {
            let d=&self.renderer.device;
            let _=d.device_wait_idle();
            if !self.context.is_null() {
                let code=(self.destroy)(self.context);
                eprintln!("xessDestroyContext = {code}");
            }
            if self.command != vk::CommandBuffer::null() {
                d.free_command_buffers(self.renderer.command_pool,&[self.command]);
            }
            if let Some(b)=self.staging.take() { destroy_buffer(d,b); }
            for (image,memory,view) in self.images.drain(..) {
                d.destroy_image_view(view,None);
                d.destroy_image(image,None);
                d.free_memory(memory,None);
            }
        }
    }
}

fn check(call:&str, result:i32)->Result<()> {
    eprintln!("{call} = {result}");
    ensure!(result>=0,"{call} failed ({result})");
    Ok(())
}

impl VulkanRenderer {
    /// Dispatch XeSS Ultra Quality on the current scene attachment, before DragonTemporal.
    /// No history reuse or motion is claimed. This probe uses a reset and zero velocities.
    ///
    /// # Safety
    /// The caller must supply a trusted Intel XeSS-SR 2.0.2 DLL and dependencies.
    pub unsafe fn probe_xess_static(&mut self, runtime:&Path, path:&Path)->Result<()> {
        ensure!(self.xess_capable,"XeSS device features unavailable");
        ensure!(runtime.is_absolute(),"Expected absolute Intel SDK path");
        let d=&self.device;
        d.device_wait_idle()?;
        let source=self.raster_resolve.as_ref().context("Raster HDR unavailable")?;
        let input=self.raster_internal_extent;
        ensure!(input==source.extent() && self.settings.view_mode==crate::view_mode::ViewportMode::Lit,
            "Requires full size Lit scene");
        let lib=Library::new(runtime)?;
        let version=lib.get::<unsafe extern "C" fn(*mut [u16;4])->i32>(b"xessGetVersion")?;
        let mut v=[0;4];
        check("xessGetVersion",version(&mut v))?;
        ensure!(v[..3]==[2,0,2],"Unverified XeSS ABI {v:?}");
        let create=lib.get::<unsafe extern "C" fn(vk::Instance,vk::PhysicalDevice,vk::Device,*mut Handle)->i32>(b"xessVKCreateContext")?;
        let init=lib.get::<unsafe extern "C" fn(Handle,*const Init)->i32>(b"xessVKInit")?;
        let execute=lib.get::<unsafe extern "C" fn(Handle,vk::CommandBuffer,*const Execute)->i32>(b"xessVKExecute")?;
        let mut probe=Probe{renderer:self,context:std::ptr::null_mut(),
            destroy:*lib.get::<Destroy>(b"xessDestroyContext")?,command:vk::CommandBuffer::null(),
            images:Vec::new(),staging:None};
        check("xessVKCreateContext",create(self.instance.handle(),self.physical_device,d.handle(),&mut probe.context))?;
        let output=vk::Extent2D{width:input.width*3/2,height:input.height*3/2};
        let config=Init{output,quality:104,flags:1,..Default::default()};
        let get_input=lib.get::<unsafe extern "C" fn(Handle,*const vk::Extent2D,i32,*mut vk::Extent2D)->i32>(b"xessGetInputResolution")?;
        let mut required=vk::Extent2D::default();
        check("xessGetInputResolution",get_input(probe.context,&output,config.quality,&mut required))?;
        if required!=input {bail!("XeSS expected {required:?} for {output:?}, got {input:?}");}
        check("xessVKInit",init(probe.context,&config))?;
        let range=vk::ImageSubresourceRange::default().aspect_mask(vk::ImageAspectFlags::COLOR).level_count(1).layer_count(1);
        let fp16=vk::Format::R16G16B16A16_SFLOAT;
        let mut allocate=|format,usage|->Result<ImageInfo>{
            let (image,memory,view)=create_attachment(&self.instance,self.physical_device,d,output,format,usage,vk::ImageAspectFlags::COLOR)?;
            probe.images.push((image,memory,view));
            Ok(ImageInfo{image,view,range,format,extent:output})
        };
        let velocity=allocate(vk::Format::R16G16_SFLOAT,vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::SAMPLED)?;
        let dst=allocate(fp16,vk::ImageUsageFlags::STORAGE | vk::ImageUsageFlags::TRANSFER_SRC | vk::ImageUsageFlags::SAMPLED)?;
        let size=u64::from(output.width)*u64::from(output.height)*8;
        probe.staging=Some(create_buffer(&self.instance,self.physical_device,d,size,vk::BufferUsageFlags::TRANSFER_DST)?);
        let buffer=probe.staging.as_ref().unwrap();
        let cmd=d.allocate_command_buffers(&vk::CommandBufferAllocateInfo::default().command_pool(self.command_pool)
            .level(vk::CommandBufferLevel::PRIMARY).command_buffer_count(1))?[0];
        probe.command=cmd;
        d.begin_command_buffer(cmd,&vk::CommandBufferBeginInfo::default().flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT))?;
        let barrier=|image,old,new,src,dest| {
            d.cmd_pipeline_barrier(cmd,vk::PipelineStageFlags::ALL_COMMANDS,vk::PipelineStageFlags::ALL_COMMANDS,
                vk::DependencyFlags::empty(),&[],&[],&[vk::ImageMemoryBarrier::default()
                .image(image).subresource_range(range).old_layout(old).new_layout(new)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED).dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .src_access_mask(src).dst_access_mask(dest)]);
        };
        use vk::{ImageLayout as L,AccessFlags as A};
        barrier(velocity.image,L::UNDEFINED,L::TRANSFER_DST_OPTIMAL,A::empty(),A::TRANSFER_WRITE);
        d.cmd_clear_color_image(cmd,velocity.image,L::TRANSFER_DST_OPTIMAL,&vk::ClearColorValue{float32:[0.0;4]},&[range]);
        barrier(velocity.image,L::TRANSFER_DST_OPTIMAL,L::SHADER_READ_ONLY_OPTIMAL,A::TRANSFER_WRITE,A::SHADER_READ);
        barrier(dst.image,L::UNDEFINED,L::GENERAL,A::empty(),A::SHADER_WRITE);
        let color=ImageInfo{image:source.hdr_image().context("HDR source unavailable")?,view:source.scene_color_view(),range,format:fp16,extent:input};
        barrier(color.image,L::SHADER_READ_ONLY_OPTIMAL,L::SHADER_READ_ONLY_OPTIMAL,A::COLOR_ATTACHMENT_WRITE,A::SHADER_READ);
        let params=Execute{color,velocity,output:dst,scale:1.0,reset:1,input,..Default::default()};
        check("xessVKExecute",execute(probe.context,cmd,&params))?;
        barrier(dst.image,L::GENERAL,L::TRANSFER_SRC_OPTIMAL,A::SHADER_WRITE,A::TRANSFER_READ);
        d.cmd_copy_image_to_buffer(cmd,dst.image,L::TRANSFER_SRC_OPTIMAL,buffer.buffer,&[vk::BufferImageCopy::default()
            .image_subresource(vk::ImageSubresourceLayers::default().aspect_mask(vk::ImageAspectFlags::COLOR).layer_count(1))
            .image_extent(vk::Extent3D{width:output.width,height:output.height,depth:1})]);
        d.cmd_pipeline_barrier(cmd,vk::PipelineStageFlags::TRANSFER,vk::PipelineStageFlags::HOST,
            vk::DependencyFlags::empty(),&[vk::MemoryBarrier::default().src_access_mask(A::TRANSFER_WRITE)
            .dst_access_mask(A::HOST_READ)],&[],&[]);
        d.end_command_buffer(cmd)?;
        d.queue_submit(self.graphics_queue,&[vk::SubmitInfo::default().command_buffers(&[cmd])],vk::Fence::null())?;
        d.queue_wait_idle(self.graphics_queue)?;
        let ptr=d.map_memory(buffer.memory,0,size,vk::MemoryMapFlags::empty())?;
        let rgb=std::slice::from_raw_parts(ptr.cast::<u16>(),size as usize/2).chunks_exact(4)
            .flat_map(|p|p[..3].iter().map(|&x|half::f16::from_bits(x).to_f32())).collect::<Vec<_>>();
        d.unmap_memory(buffer.memory);
        ensure!(rgb.iter().all(|v|v.is_finite()) && rgb.iter().any(|v|*v>0.0),"Invalid XeSS result");
        image::save_buffer_with_format(path,bytemuck::cast_slice(&rgb),output.width,output.height,
            image::ColorType::Rgb32F,image::ImageFormat::OpenExr)?;
        Ok(())
    }
}
