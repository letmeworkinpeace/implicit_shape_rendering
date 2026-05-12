use ash::vk::{self, InstanceCreateInfo, make_version};

pub struct VulkanBackend {
    entry: ash::Entry,
    instance: ash::Instance,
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
        let instance_create_info = InstanceCreateInfo {
            p_application_info: &app_info,
            ..Default::default()
        };

        let instance = unsafe { entry.create_instance(&instance_create_info, None).unwrap() };

        VulkanBackend { entry, instance }
    }
}
impl Drop for VulkanBackend {
    fn drop(&mut self) {
        unsafe {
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
