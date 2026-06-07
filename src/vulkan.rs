use std::{any::Any, ffi::CString};

use anyhow::Context;
use ash::{
    khr::{display, surface, swapchain},
    vk::{
        self, ClearColorValue, CommandBuffer, CommandPool, DebugUtilsMessageSeverityFlagsEXT,
        DebugUtilsMessageTypeFlagsEXT, DebugUtilsMessengerEXT, Fence, ImageView,
        InstanceCreateInfo, Semaphore, make_version,
    },
};
use raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use rspirv::{binary::Assemble, dr::Module};
use winit::window::Window;
const FRAMES_IN_FLIGHT: usize = 2;

#[repr(C)]
pub struct PushConstants {
    pub view_proj_inv: [[f32; 4]; 4],
    pub camera_pos: [f32; 3],
    pub _pad0: f32,
    pub resolution: [f32; 2],
    pub _pad1: [f32; 2],
}

pub struct VulkanBackend {
    entry: ash::Entry,
    image_available_semaphore: Vec<Semaphore>,
    physical_device: ash::vk::PhysicalDevice,
    in_flight_fence: Vec<Fence>,
    command_buffer: Vec<Vec<CommandBuffer>>,
    command_pool: CommandPool,
    instance: ash::Instance,
    debug_utils_loader: ash::ext::debug_utils::Instance,
    debug_messenger: DebugUtilsMessengerEXT,
    logical_device: ash::Device,
    surface_loader: surface::Instance,
    surface: vk::SurfaceKHR,
    graphics_queue: vk::Queue,
    present_queue: vk::Queue,
    graphics_queue_family: u32,
    render_finished_semaphore: Vec<Semaphore>,
    present_queue_family: u32,
    swapchain_loader: swapchain::Device,
    swapchain: vk::SwapchainKHR,
    swapchain_images: Vec<vk::Image>,
    swapchain_format: vk::Format,
    swapchain_extent: vk::Extent2D,
    swapchain_imageview: Vec<vk::ImageView>,
    pipeline_layout: vk::PipelineLayout,
    pipeline: vk::Pipeline,
    current_frame: u32,
}

impl VulkanBackend {
    pub fn new(window: &Window, width: u32, height: u32) -> VulkanBackend {
        let entry = unsafe { ash::Entry::load().unwrap() };
        let enginename = std::ffi::CString::new("CADEngine").unwrap();
        let appname = std::ffi::CString::new("Simple FREP CAD").unwrap();
        let app_info = vk::ApplicationInfo {
            p_application_name: appname.as_ptr(),
            p_engine_name: enginename.as_ptr(),
            engine_version: make_version(0, 1, 0),
            application_version: make_version(0, 1, 0),
            api_version: vk::make_version(1, 3, 0),
            ..Default::default()
        };

        let display_handle = window.display_handle().unwrap().as_raw();
        let layer_name: Vec<std::ffi::CString> =
            vec![CString::new("VK_LAYER_KHRONOS_validation").unwrap()];
        let layer_name_ptrs: Vec<*const i8> = layer_name.iter().map(|ln| ln.as_ptr()).collect();
        let mut extn_ptr: Vec<*const i8> = vec![vk::EXT_DEBUG_UTILS_NAME.as_ptr()];
        let mut en: Vec<*const i8> = ash_window::enumerate_required_extensions(display_handle)
            .unwrap()
            .to_vec();
        extn_ptr.append(&mut en);
        let instance_create_info = InstanceCreateInfo {
            p_application_info: &app_info,
            pp_enabled_layer_names: layer_name_ptrs.as_ptr(),
            enabled_layer_count: layer_name_ptrs.len() as u32,
            pp_enabled_extension_names: extn_ptr.as_ptr(),
            enabled_extension_count: extn_ptr.len() as u32,
            ..Default::default()
        };

        let instance = unsafe { entry.create_instance(&instance_create_info, None).unwrap() };
        let debug_utils_loader = ash::ext::debug_utils::Instance::new(&entry, &instance);
        let debug_create_info = vk::DebugUtilsMessengerCreateInfoEXT {
            message_severity: DebugUtilsMessageSeverityFlagsEXT::WARNING
                | DebugUtilsMessageSeverityFlagsEXT::VERBOSE
                | DebugUtilsMessageSeverityFlagsEXT::INFO
                | DebugUtilsMessageSeverityFlagsEXT::ERROR,
            message_type: DebugUtilsMessageTypeFlagsEXT::GENERAL
                | DebugUtilsMessageTypeFlagsEXT::PERFORMANCE
                | DebugUtilsMessageTypeFlagsEXT::VALIDATION,
            pfn_user_callback: Some(vulkan_debug_utils_callback),
            ..Default::default()
        };
        let debug_messenger = unsafe {
            debug_utils_loader
                .create_debug_utils_messenger(&debug_create_info, None)
                .unwrap()
        };

        let surface = unsafe {
            ash_window::create_surface(
                &entry,
                &instance,
                display_handle,
                window.window_handle().unwrap().as_raw(),
                None,
            )
            .unwrap()
        };
        let surface_loader = surface::Instance::new(&entry, &instance);
        let physical_devices = unsafe { instance.enumerate_physical_devices().unwrap() };

        let Ok((physical_device, graphics_queue_family, present_queue_family)) = physical_devices
            .iter()
            .find_map(|pd| {
                let props = unsafe { instance.get_physical_device_queue_family_properties(*pd) };
                let mut graphics = None;
                let mut present = None;
                for (i, p) in props.iter().enumerate() {
                    if p.queue_flags.contains(vk::QueueFlags::GRAPHICS) {
                        graphics = Some(i as u32);
                    }
                    let support = unsafe {
                        surface_loader
                            .get_physical_device_surface_support(*pd, i as u32, surface)
                            .ok()
                            .unwrap()
                    };
                    if support {
                        present = Some(i as u32);
                    }
                }
                match (graphics, present) {
                    (Some(g), Some(p)) => Some((Some(*pd), Some(g), Some(p))),
                    _ => None,
                }
            })
            .context("No suitable GPU")
        else {
            unreachable!()
        };
        let priorities = [1.0f32];
        let mut queue_infos = vec![
            vk::DeviceQueueCreateInfo::default()
                .queue_family_index(graphics_queue_family.unwrap())
                .queue_priorities(&priorities),
        ];
        if graphics_queue_family != present_queue_family {
            queue_infos.push(
                vk::DeviceQueueCreateInfo::default()
                    .queue_family_index(present_queue_family.unwrap())
                    .queue_priorities(&priorities),
            );
        }
        let device_extensions = [swapchain::NAME.as_ptr()];
        let mut dynamic_rendering_features =
            vk::PhysicalDeviceDynamicRenderingFeatures::default().dynamic_rendering(true);
        let mut sync2_features =
            vk::PhysicalDeviceSynchronization2Features::default().synchronization2(true);
        let mut features2 = vk::PhysicalDeviceFeatures2::default()
            .push_next(&mut dynamic_rendering_features)
            .push_next(&mut sync2_features);

        let device_info = vk::DeviceCreateInfo::default()
            .queue_create_infos(&queue_infos)
            .enabled_extension_names(&device_extensions)
            .push_next(&mut features2);
        let logical_device = unsafe {
            instance
                .create_device(physical_device.unwrap(), &device_info, None)
                .unwrap()
        };
        let graphics_queue =
            unsafe { logical_device.get_device_queue(graphics_queue_family.unwrap(), 0) };
        let present_queue =
            unsafe { logical_device.get_device_queue(present_queue_family.unwrap(), 0) };

        let surface_caps = unsafe {
            surface_loader
                .get_physical_device_surface_capabilities(physical_device.unwrap(), surface)
                .unwrap()
        };
        let formats = unsafe {
            surface_loader
                .get_physical_device_surface_formats(physical_device.unwrap(), surface)
                .unwrap()
        };
        let surface_format = formats
            .iter()
            .find(|f| {
                f.format == vk::Format::B8G8R8A8_SRGB
                    && f.color_space == vk::ColorSpaceKHR::SRGB_NONLINEAR
            })
            .copied()
            .unwrap_or(formats[0]);
        let extent = match surface_caps.current_extent.width {
            u32::MAX => vk::Extent2D { width, height },
            _ => surface_caps.current_extent,
        };
        let present_modes = unsafe {
            surface_loader
                .get_physical_device_surface_present_modes(physical_device.unwrap(), surface)
                .unwrap()
        };
        let present_mode = present_modes
            .iter()
            .copied()
            .find(|m| *m == vk::PresentModeKHR::FIFO)
            .unwrap_or(vk::PresentModeKHR::FIFO);

        let mut image_count = surface_caps.min_image_count + 1;
        if surface_caps.max_image_count > 0 {
            image_count = image_count.min(surface_caps.max_image_count);
        }
        //let image_count =
        //    (surface_caps.min_image_count + 1).min(surface_caps.min_image_count.max(u32::MAX));

        let queue_family_indices = [
            graphics_queue_family.unwrap(),
            present_queue_family.unwrap(),
        ];

        let sharing_mode = if graphics_queue_family != present_queue_family {
            vk::SharingMode::CONCURRENT
        } else {
            vk::SharingMode::EXCLUSIVE
        };
        let swapchain_info = vk::SwapchainCreateInfoKHR::default()
            .surface(surface)
            .min_image_count(image_count)
            .image_format(surface_format.format)
            .image_color_space(surface_format.color_space)
            .image_extent(extent)
            .image_array_layers(1)
            .image_usage(vk::ImageUsageFlags::COLOR_ATTACHMENT)
            .image_sharing_mode(sharing_mode)
            .queue_family_indices(&queue_family_indices)
            .pre_transform(surface_caps.current_transform)
            .composite_alpha(vk::CompositeAlphaFlagsKHR::OPAQUE)
            .present_mode(present_mode)
            .clipped(true);
        let swapchain_loader = swapchain::Device::new(&instance, &logical_device);
        let swapchain = unsafe {
            swapchain_loader
                .create_swapchain(&swapchain_info, None)
                .unwrap()
        };
        let swapchain_images = unsafe { swapchain_loader.get_swapchain_images(swapchain).unwrap() };
        let mut swapchain_imageview: Vec<vk::ImageView> = swapchain_images
            .iter()
            .map(|image| {
                let create_info = vk::ImageViewCreateInfo::default()
                    .image(*image)
                    .view_type(vk::ImageViewType::TYPE_2D)
                    .format(surface_format.format)
                    .components(vk::ComponentMapping {
                        r: vk::ComponentSwizzle::IDENTITY,
                        g: vk::ComponentSwizzle::IDENTITY,
                        b: vk::ComponentSwizzle::IDENTITY,
                        a: vk::ComponentSwizzle::IDENTITY,
                    })
                    .subresource_range(
                        vk::ImageSubresourceRange::default()
                            .aspect_mask(vk::ImageAspectFlags::COLOR)
                            .base_mip_level(0)
                            .level_count(1)
                            .base_array_layer(0)
                            .layer_count(1),
                    );
                unsafe {
                    logical_device
                        .create_image_view(&create_info, None)
                        .unwrap()
                }
            })
            .collect::<Vec<ImageView>>();
        let pool_create_info = vk::CommandPoolCreateInfo::default()
            .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER)
            .queue_family_index(graphics_queue_family.unwrap());
        let command_pool = unsafe {
            logical_device
                .create_command_pool(&pool_create_info, None)
                .unwrap()
        };
        let mut image_available_semaphore = Vec::new();
        let mut render_finished_semaphore = Vec::new();
        let mut in_flight_fence = Vec::new();
        let mut command_buffer = Vec::new();
        for i in 0..swapchain_images.len() {
            let semaphore_create_info = vk::SemaphoreCreateInfo::default();
            let render_finished = unsafe {
                logical_device
                    .create_semaphore(&semaphore_create_info, None)
                    .unwrap()
            };
            render_finished_semaphore.push(render_finished);
        }
        for i in 0..FRAMES_IN_FLIGHT {
            let semaphore_create_info = vk::SemaphoreCreateInfo::default();
            let image_available = unsafe {
                logical_device
                    .create_semaphore(&semaphore_create_info, None)
                    .unwrap()
            };
            image_available_semaphore.push(image_available);
            let fence_create_info =
                vk::FenceCreateInfo::default().flags(vk::FenceCreateFlags::SIGNALED);
            let fence = unsafe {
                logical_device
                    .create_fence(&fence_create_info, None)
                    .unwrap()
            };
            in_flight_fence.push(fence);
            let command_buffer_allocate_info = vk::CommandBufferAllocateInfo::default()
                .command_pool(command_pool)
                .level(vk::CommandBufferLevel::PRIMARY)
                .command_buffer_count(1); // fix this, one useless command buffer
            let cmd = unsafe {
                logical_device
                    .allocate_command_buffers(&command_buffer_allocate_info)
                    .unwrap()
            };
            command_buffer.push(cmd);
        }
        let vert_bytes = std::fs::read("vert.spv").unwrap();
        let frag_bytes = std::fs::read("frag.spv").unwrap();
        let vert_module = create_shader_module(&logical_device, &vert_bytes);
        let frag_module = create_shader_module(&logical_device, &frag_bytes);

        let push_constant_range = vk::PushConstantRange::default()
            .stage_flags(vk::ShaderStageFlags::FRAGMENT)
            .offset(0)
            .size(std::mem::size_of::<PushConstants>() as u32);
        let push_ranges = [push_constant_range];

        let pipeline_layout_info =
            vk::PipelineLayoutCreateInfo::default().push_constant_ranges(&push_ranges);
        let pipeline_layout = unsafe {
            logical_device
                .create_pipeline_layout(&pipeline_layout_info, None)
                .unwrap()
        };
        let dynamic_states = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
        let dynamic_state =
            vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dynamic_states);

        let en = CString::new("main").unwrap();
        let shader_stages = [
            vk::PipelineShaderStageCreateInfo::default()
                .module(vert_module)
                .name(&en)
                .stage(vk::ShaderStageFlags::VERTEX),
            vk::PipelineShaderStageCreateInfo::default()
                .module(frag_module)
                .name(&en)
                .stage(vk::ShaderStageFlags::FRAGMENT),
        ];
        let vertex_input = vk::PipelineVertexInputStateCreateInfo::default();
        let input_assembly = (vk::PipelineInputAssemblyStateCreateInfo::default()
            .topology(vk::PrimitiveTopology::TRIANGLE_LIST));
        let viewport_state = vk::PipelineViewportStateCreateInfo::default()
            .viewport_count(1)
            .scissor_count(1);
        let rasterizer = vk::PipelineRasterizationStateCreateInfo::default()
            .polygon_mode(vk::PolygonMode::FILL)
            .line_width(1.0)
            .cull_mode(vk::CullModeFlags::BACK)
            .front_face(vk::FrontFace::CLOCKWISE);

        let multisample = vk::PipelineMultisampleStateCreateInfo::default()
            .rasterization_samples(vk::SampleCountFlags::TYPE_1);
        let color_attachment = vk::PipelineColorBlendAttachmentState::default()
            .color_write_mask(vk::ColorComponentFlags::RGBA);
        let color_attachments = [color_attachment];
        let color_blend =
            vk::PipelineColorBlendStateCreateInfo::default().attachments(&color_attachments);

        let color_formats = [surface_format.format];
        let mut rendering_info =
            vk::PipelineRenderingCreateInfo::default().color_attachment_formats(&color_formats);
        let pipeline_info = vk::GraphicsPipelineCreateInfo::default()
            .stages(&shader_stages)
            .vertex_input_state(&vertex_input)
            .input_assembly_state(&input_assembly)
            .rasterization_state(&rasterizer)
            .multisample_state(&multisample)
            .color_blend_state(&color_blend)
            .dynamic_state(&dynamic_state)
            .viewport_state(&viewport_state)
            .layout(pipeline_layout)
            .push_next(&mut rendering_info);
        let pipeline = unsafe {
            logical_device
                .create_graphics_pipelines(vk::PipelineCache::null(), &[pipeline_info], None)
                .unwrap()[0]
        };

        VulkanBackend {
            in_flight_fence,
            current_frame: 0,
            image_available_semaphore,
            command_buffer,
            command_pool,
            entry,
            pipeline,
            pipeline_layout,
            physical_device: physical_device.unwrap(),
            swapchain_imageview,
            instance,
            debug_utils_loader,
            debug_messenger,
            surface_loader,
            surface,
            logical_device,
            render_finished_semaphore,
            graphics_queue,
            present_queue,
            graphics_queue_family: graphics_queue_family.unwrap(),
            present_queue_family: present_queue_family.unwrap(),
            swapchain_loader,
            swapchain,
            swapchain_images,
            swapchain_format: surface_format.format,
            swapchain_extent: extent,
        }
    }
    pub unsafe fn resize(&mut self, width: u32, height: u32) {
        self.logical_device.device_wait_idle().unwrap();
        for view in &self.swapchain_imageview {
            self.logical_device.destroy_image_view(*view, None);
        }
        let surface_caps = self
            .surface_loader
            .get_physical_device_surface_capabilities(self.physical_device, self.surface)
            .unwrap();
        let extent = match surface_caps.current_extent.width {
            u32::MAX => vk::Extent2D { width, height },
            _ => surface_caps.current_extent,
        };
        let queue_family_indices = [self.graphics_queue_family, self.present_queue_family];
        let sharing_mode = if self.graphics_queue_family != self.present_queue_family {
            vk::SharingMode::CONCURRENT
        } else {
            vk::SharingMode::EXCLUSIVE
        };
        let swapchain_info = vk::SwapchainCreateInfoKHR::default()
            .surface(self.surface)
            .min_image_count(self.swapchain_images.len() as u32)
            .image_format(self.swapchain_format)
            .image_color_space(vk::ColorSpaceKHR::SRGB_NONLINEAR)
            .image_extent(extent)
            .image_array_layers(1)
            .image_usage(vk::ImageUsageFlags::COLOR_ATTACHMENT)
            .image_sharing_mode(sharing_mode)
            .queue_family_indices(&queue_family_indices)
            .pre_transform(surface_caps.current_transform)
            .composite_alpha(vk::CompositeAlphaFlagsKHR::OPAQUE)
            .present_mode(vk::PresentModeKHR::FIFO)
            .clipped(true)
            .old_swapchain(self.swapchain);
        let new_swapchain = self
            .swapchain_loader
            .create_swapchain(&swapchain_info, None)
            .unwrap();
        self.swapchain_loader
            .destroy_swapchain(self.swapchain, None);
        self.swapchain = new_swapchain;
        self.swapchain_extent = extent;
        self.swapchain_images = self
            .swapchain_loader
            .get_swapchain_images(self.swapchain)
            .unwrap();
        self.swapchain_imageview = self
            .swapchain_images
            .iter()
            .map(|image| {
                let create_info = vk::ImageViewCreateInfo::default()
                    .image(*image)
                    .view_type(vk::ImageViewType::TYPE_2D)
                    .format(self.swapchain_format)
                    .components(vk::ComponentMapping {
                        r: vk::ComponentSwizzle::IDENTITY,
                        g: vk::ComponentSwizzle::IDENTITY,
                        b: vk::ComponentSwizzle::IDENTITY,
                        a: vk::ComponentSwizzle::IDENTITY,
                    })
                    .subresource_range(
                        vk::ImageSubresourceRange::default()
                            .aspect_mask(vk::ImageAspectFlags::COLOR)
                            .base_mip_level(0)
                            .level_count(1)
                            .base_array_layer(0)
                            .layer_count(1),
                    );
                self.logical_device
                    .create_image_view(&create_info, None)
                    .unwrap()
            })
            .collect();
    }
    pub unsafe fn draw_frame(&mut self, push: &PushConstants) -> Result<(), ()> {
        //        self.logical_device.device_wait_idle().unwrap(); //THIS IS WRONG.

        self.logical_device
            .wait_for_fences(
                &[self.in_flight_fence[self.current_frame as usize]],
                true,
                u64::MAX,
            )
            .unwrap();
        self.logical_device
            .reset_fences(&[self.in_flight_fence[self.current_frame as usize]])
            .unwrap();

        let (image_index, _) = self
            .swapchain_loader
            .acquire_next_image(
                self.swapchain,
                u64::MAX,
                self.image_available_semaphore[self.current_frame as usize],
                vk::Fence::null(),
            )
            .unwrap();

        let command_buffer = &self.command_buffer[self.current_frame as usize][0];
        let cmd = &self.command_buffer[self.current_frame as usize][0];
        self.logical_device
            .reset_command_buffer(*command_buffer, vk::CommandBufferResetFlags::empty())
            .unwrap();
        let begin_info = vk::CommandBufferBeginInfo::default();

        unsafe {
            self.logical_device
                .begin_command_buffer(*command_buffer, &begin_info)
                .unwrap();
        }
        {
            let barrier = vk::ImageMemoryBarrier2::default()
                .src_stage_mask(vk::PipelineStageFlags2::COLOR_ATTACHMENT_OUTPUT)
                .src_access_mask(vk::AccessFlags2::empty())
                .dst_stage_mask(vk::PipelineStageFlags2::COLOR_ATTACHMENT_OUTPUT)
                .dst_access_mask(vk::AccessFlags2::COLOR_ATTACHMENT_WRITE)
                .old_layout(vk::ImageLayout::UNDEFINED)
                .new_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
                .image(self.swapchain_images[image_index as usize])
                .subresource_range(vk::ImageSubresourceRange {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    base_mip_level: 0,
                    level_count: 1,
                    base_array_layer: 0,
                    layer_count: 1,
                })
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED);
            let barriers = [barrier];
            let dep_info = vk::DependencyInfo::default().image_memory_barriers(&barriers);
            self.logical_device.cmd_pipeline_barrier2(*cmd, &dep_info);
        }
        {
            let clear = vk::ClearValue {
                color: vk::ClearColorValue {
                    float32: [0.0, 0.0, 1.0, 1.0],
                },
            };
            let color_attachment = vk::RenderingAttachmentInfo::default()
                .image_view(self.swapchain_imageview[image_index as usize])
                .image_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
                .load_op(vk::AttachmentLoadOp::CLEAR)
                .store_op(vk::AttachmentStoreOp::STORE)
                .clear_value(clear);
            let color_attachments = [color_attachment];

            let rendering_info = vk::RenderingInfo::default()
                .render_area(vk::Rect2D {
                    offset: vk::Offset2D { x: 0, y: 0 },
                    extent: self.swapchain_extent,
                })
                .layer_count(1)
                .color_attachments(&color_attachments);

            self.logical_device.cmd_push_constants(
                *cmd,
                self.pipeline_layout,
                vk::ShaderStageFlags::FRAGMENT,
                0,
                std::slice::from_raw_parts(
                    push as *const PushConstants as *const u8,
                    std::mem::size_of::<PushConstants>(),
                ),
            );

            self.logical_device
                .cmd_begin_rendering(*cmd, &rendering_info);
            self.logical_device.cmd_bind_pipeline(
                *cmd,
                vk::PipelineBindPoint::GRAPHICS,
                self.pipeline,
            );
            let viewport = vk::Viewport {
                x: 0.0,
                y: 0.0,
                width: self.swapchain_extent.width as f32,
                height: self.swapchain_extent.height as f32,
                min_depth: 0.0,
                max_depth: 1.0,
            };
            self.logical_device.cmd_set_viewport(*cmd, 0, &[viewport]);
            let scissor = vk::Rect2D {
                offset: vk::Offset2D { x: 0, y: 0 },
                extent: self.swapchain_extent,
            };
            self.logical_device.cmd_set_scissor(*cmd, 0, &[scissor]);
            self.logical_device.cmd_draw(*cmd, 3, 1, 0, 0);
            self.logical_device.cmd_end_rendering(*cmd);
        }
        {
            let barrier = vk::ImageMemoryBarrier2::default()
                .src_stage_mask(vk::PipelineStageFlags2::COLOR_ATTACHMENT_OUTPUT)
                .src_access_mask(vk::AccessFlags2::COLOR_ATTACHMENT_WRITE)
                .dst_stage_mask(vk::PipelineStageFlags2::BOTTOM_OF_PIPE)
                .dst_access_mask(vk::AccessFlags2::empty())
                .old_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
                .new_layout(vk::ImageLayout::PRESENT_SRC_KHR)
                .image(self.swapchain_images[image_index as usize])
                .subresource_range(vk::ImageSubresourceRange {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    base_mip_level: 0,
                    level_count: 1,
                    base_array_layer: 0,
                    layer_count: 1,
                })
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED);
            let barriers = [barrier];
            let dep_info = vk::DependencyInfo::default().image_memory_barriers(&barriers);
            self.logical_device.cmd_pipeline_barrier2(*cmd, &dep_info);
        }
        self.logical_device.end_command_buffer(*cmd).unwrap();
        {
            let wait_info = vk::SemaphoreSubmitInfo::default()
                .semaphore(self.image_available_semaphore[self.current_frame as usize])
                .stage_mask(vk::PipelineStageFlags2::COLOR_ATTACHMENT_OUTPUT);
            let signal_info = vk::SemaphoreSubmitInfo::default()
                .semaphore(self.render_finished_semaphore[image_index as usize])
                .stage_mask(vk::PipelineStageFlags2::ALL_GRAPHICS);
            let cmd_info = vk::CommandBufferSubmitInfo::default().command_buffer(*cmd);
            let wait_infos = [wait_info];
            let signal_infos = [signal_info];
            let cmd_infos = [cmd_info];

            let submit = vk::SubmitInfo2::default()
                .wait_semaphore_infos(&wait_infos)
                .command_buffer_infos(&cmd_infos)
                .signal_semaphore_infos(&signal_infos);
            self.logical_device
                .queue_submit2(
                    self.graphics_queue,
                    &[submit],
                    self.in_flight_fence[self.current_frame as usize],
                )
                .unwrap();
        }
        {
            let wait_semaphores = [self.render_finished_semaphore[image_index as usize]];
            let swapchains = [self.swapchain];
            let image_indices = [image_index];
            let present_info = vk::PresentInfoKHR::default()
                .wait_semaphores(&wait_semaphores)
                .swapchains(&swapchains)
                .image_indices(&image_indices);
            self.swapchain_loader
                .queue_present(self.present_queue, &present_info)
                .unwrap();
        }
        self.current_frame = (self.current_frame + 1) % FRAMES_IN_FLIGHT as u32;
        Ok(())
    }

    pub unsafe fn reload_frag(&mut self, module: &Module) {
        self.logical_device.device_wait_idle().unwrap();
        let spv: Vec<u8> = module
            .assemble()
            .into_iter()
            .flat_map(|x| x.to_le_bytes()) // Converts u32 to [u8; 4]
            .collect();

        self.logical_device.destroy_pipeline(self.pipeline, None);
        self.logical_device
            .destroy_pipeline_layout(self.pipeline_layout, None);
        let frag_module = create_shader_module(&self.logical_device, &spv);
        let vert_bytes = std::fs::read("vert.spv").unwrap();
        let vert_module = create_shader_module(&self.logical_device, &vert_bytes);

        let push_constant_range = vk::PushConstantRange::default()
            .stage_flags(vk::ShaderStageFlags::FRAGMENT)
            .offset(0)
            .size(std::mem::size_of::<PushConstants>() as u32);
        let push_ranges = [push_constant_range];

        let pipeline_layout_info =
            vk::PipelineLayoutCreateInfo::default().push_constant_ranges(&push_ranges);
        let pipeline_layout = unsafe {
            self.logical_device
                .create_pipeline_layout(&pipeline_layout_info, None)
                .unwrap()
        };
        let dynamic_states = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
        let dynamic_state =
            vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dynamic_states);

        let en = CString::new("main").unwrap();
        let shader_stages = [
            vk::PipelineShaderStageCreateInfo::default()
                .module(vert_module)
                .name(&en)
                .stage(vk::ShaderStageFlags::VERTEX),
            vk::PipelineShaderStageCreateInfo::default()
                .module(frag_module)
                .name(&en)
                .stage(vk::ShaderStageFlags::FRAGMENT),
        ];
        let vertex_input = vk::PipelineVertexInputStateCreateInfo::default();
        let input_assembly = (vk::PipelineInputAssemblyStateCreateInfo::default()
            .topology(vk::PrimitiveTopology::TRIANGLE_LIST));
        let viewport_state = vk::PipelineViewportStateCreateInfo::default()
            .viewport_count(1)
            .scissor_count(1);
        let rasterizer = vk::PipelineRasterizationStateCreateInfo::default()
            .polygon_mode(vk::PolygonMode::FILL)
            .line_width(1.0)
            .cull_mode(vk::CullModeFlags::BACK)
            .front_face(vk::FrontFace::CLOCKWISE);

        let multisample = vk::PipelineMultisampleStateCreateInfo::default()
            .rasterization_samples(vk::SampleCountFlags::TYPE_1);
        let color_attachment = vk::PipelineColorBlendAttachmentState::default()
            .color_write_mask(vk::ColorComponentFlags::RGBA);
        let color_attachments = [color_attachment];
        let color_blend =
            vk::PipelineColorBlendStateCreateInfo::default().attachments(&color_attachments);

        let color_formats = [self.swapchain_format];
        let mut rendering_info =
            vk::PipelineRenderingCreateInfo::default().color_attachment_formats(&color_formats);
        let pipeline_info = vk::GraphicsPipelineCreateInfo::default()
            .stages(&shader_stages)
            .vertex_input_state(&vertex_input)
            .input_assembly_state(&input_assembly)
            .rasterization_state(&rasterizer)
            .multisample_state(&multisample)
            .color_blend_state(&color_blend)
            .dynamic_state(&dynamic_state)
            .viewport_state(&viewport_state)
            .layout(pipeline_layout)
            .push_next(&mut rendering_info);
        let pipeline = unsafe {
            self.logical_device
                .create_graphics_pipelines(vk::PipelineCache::null(), &[pipeline_info], None)
                .unwrap()[0]
        };
        self.pipeline_layout = self
            .logical_device
            .create_pipeline_layout(&pipeline_layout_info, None)
            .unwrap();

        self.pipeline = self
            .logical_device
            .create_graphics_pipelines(vk::PipelineCache::null(), &[pipeline_info], None)
            .unwrap()[0];
    }
}
fn create_shader_module(device: &ash::Device, bytes: &[u8]) -> vk::ShaderModule {
    let code = ash::util::read_spv(&mut std::io::Cursor::new(bytes)).unwrap();
    let info = vk::ShaderModuleCreateInfo::default().code(&code);
    unsafe { device.create_shader_module(&info, None).unwrap() }
}
impl Drop for VulkanBackend {
    fn drop(&mut self) {
        unsafe {
            self.logical_device.device_wait_idle().unwrap();
            self.logical_device.destroy_pipeline(self.pipeline, None);
            self.logical_device
                .destroy_pipeline_layout(self.pipeline_layout, None);

            for view in &self.swapchain_imageview {
                self.logical_device.destroy_image_view(*view, None);
            }
            for x in self.image_available_semaphore.iter() {
                self.logical_device.destroy_semaphore(*x, None);
            }
            for x in self.render_finished_semaphore.iter() {
                self.logical_device.destroy_semaphore(*x, None);
            }
            for x in self.in_flight_fence.iter() {
                self.logical_device.destroy_fence(*x, None);
            }
            self.logical_device
                .destroy_command_pool(self.command_pool, None);

            self.swapchain_loader
                .destroy_swapchain(self.swapchain, None);
            self.logical_device.destroy_device(None);
            self.surface_loader.destroy_surface(self.surface, None);
            self.debug_utils_loader
                .destroy_debug_utils_messenger(self.debug_messenger, None);
            self.instance.destroy_instance(None);
        }
    }
}

unsafe extern "system" fn vulkan_debug_utils_callback(
    message_severity: vk::DebugUtilsMessageSeverityFlagsEXT,
    message_type: vk::DebugUtilsMessageTypeFlagsEXT,
    p_callback_data: *const vk::DebugUtilsMessengerCallbackDataEXT,
    _p_user_data: *mut std::ffi::c_void,
) -> vk::Bool32 {
    let message = std::ffi::CStr::from_ptr((*p_callback_data).p_message);
    let severity = format!("{:?}", message_severity).to_lowercase();
    let ty = format!("{:?}", message_type).to_lowercase();
    println!("[DEBUG][{}][{}] {:?}", severity, ty, message);
    vk::FALSE
}
