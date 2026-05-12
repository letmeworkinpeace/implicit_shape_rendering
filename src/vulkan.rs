use std::ffi::CString;

use ash::vk::{
    self, DebugUtilsMessageSeverityFlagsEXT, DebugUtilsMessageTypeFlagsEXT, DebugUtilsMessengerEXT,
    InstanceCreateInfo, make_version,
};

pub struct VulkanBackend {
    entry: ash::Entry,
    instance: ash::Instance,
    debug_utils: ash::ext::debug_utils::Instance,
    utils_messenger: DebugUtilsMessengerEXT,
}

impl VulkanBackend {
    pub fn new() -> VulkanBackend {
        let entry = unsafe { ash::Entry::load().unwrap() };
        let enginename = std::ffi::CString::new("CADEngine").unwrap();
        let appname = std::ffi::CString::new("Simple FREP CAD").unwrap();
        let app_info = vk::ApplicationInfo {
            p_application_name: appname.as_ptr(),
            p_engine_name: enginename.as_ptr(),
            engine_version: make_version(0, 1, 0),
            application_version: make_version(0, 1, 0),
            api_version: vk::make_version(1, 4, 0),
            ..Default::default()
        };

        let layer_name: Vec<std::ffi::CString> =
            vec![CString::new("VK_LAYER_KHRONOS_validation").unwrap()];
        let layer_name_ptrs: Vec<*const i8> = layer_name.iter().map(|ln| ln.as_ptr()).collect();
        let extn_ptr: Vec<*const i8> = vec![vk::EXT_DEBUG_UTILS_NAME.as_ptr()];

        let instance_create_info = InstanceCreateInfo {
            p_application_info: &app_info,
            pp_enabled_layer_names: layer_name_ptrs.as_ptr(),
            enabled_layer_count: layer_name_ptrs.len() as u32,
            pp_enabled_extension_names: extn_ptr.as_ptr(),
            enabled_extension_count: extn_ptr.len() as u32,
            ..Default::default()
        };

        let instance = unsafe { entry.create_instance(&instance_create_info, None).unwrap() };
        let debug_utils = ash::ext::debug_utils::Instance::new(&entry, &instance);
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
        let utils_messenger = unsafe {
            debug_utils
                .create_debug_utils_messenger(&debug_create_info, None)
                .unwrap()
        };
        VulkanBackend {
            entry,
            instance,
            debug_utils,
            utils_messenger,
        }
    }
}
impl Drop for VulkanBackend {
    fn drop(&mut self) {
        unsafe {
            self.debug_utils
                .destroy_debug_utils_messenger(self.utils_messenger, None);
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
