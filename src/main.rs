use rspirv::binary::{Assemble, Disassemble};
use std::{fs::File, io::Write, path::Path};
use winit::{
    self,
    application::ApplicationHandler,
    dpi::{LogicalSize, Size},
    event::WindowEvent,
    event_loop::ActiveEventLoop,
    window::{Window, WindowAttributes, WindowId},
};

use crate::DAG::Parser;

mod DAG;
mod vulkan;

#[derive(Default)]
struct App {
    vk: Option<vulkan::VulkanBackend>,
    window: Option<Window>,
    pub width: u32,
    pub height: u32,
}
impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let window = event_loop
            .create_window(
                Window::default_attributes()
                    .with_title("something")
                    .with_inner_size(LogicalSize::new(self.width, self.height)),
            )
            .unwrap();
        let vk = vulkan::VulkanBackend::new(&window, self.width, self.height);
        self.window = Some(window);
        self.vk = Some(vk);
    }
    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => {
                event_loop.exit();
            }
            WindowEvent::RedrawRequested => {
                if let Some(vk) = &self.vk {
                    unsafe {
                        self.vk.as_mut().unwrap().draw_frame().unwrap();
                    }
                }

                //self.window.as_ref().unwrap().request_redraw();
            }
            _ => {}
        }
    }
    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }
}

fn main() {
    let eventloop = winit::event_loop::EventLoop::new().unwrap();
    eventloop.set_control_flow(winit::event_loop::ControlFlow::Poll);
    let mut app = App::default();
    app.width = 720;
    app.height = 1280;
    eventloop.run_app(&mut app);
    /*
    let mut parser = Parser::new(
        "nanfill(sin(x) + cos(y) + tan(z) + asin(x) + acos(y) + atan(z) + atan2(sin(x), cos(y)) + log(abs(x) + 1.0) + exp(y) + sqrt(abs(z) + 1.0) + square(x) + square(y) + square(z) + min(sin(x), cos(y)) + max(cos(y), tan(z)) + min(square(x), square(y)) + max(square(y), square(z)) + pow(abs(x) + 1.0, 2.0) + pow(abs(y) + 1.0, 3.0) + pow(abs(z) + 1.0, 0.5) + x * y + y * z + x * z + x * y * z + x / (abs(y) + 1.0) + y / (abs(z) + 1.0) + z / (abs(x) + 1.0) + x % 0.5 + y % 0.3 + z % 0.7 + -x + -y + -z + -(sin(x)) + -(cos(y)) + -(tan(z)) + sin(x + y) + cos(y + z) + tan(x + z) + sin(x * y) + cos(y * z) + log(abs(sin(x)) + 1.0) + exp(cos(y)) + sqrt(abs(tan(z)) + 1.0) + sin(square(x)) + cos(square(y)) + tan(square(z)) + pow(abs(sin(x)) + 1.0, 2.0) + min(sin(x + y), cos(y + z)) + max(tan(x + z), sin(x * y)) + atan2(sin(x + y), cos(y + z)) + nanfill(log(abs(x - y) + 1.0), 0.0) + nanfill(sqrt(abs(y - z) + 1.0), 0.0) + nanfill(pow(abs(sin(x)), 0.5), 0.0), 0.0)",
    );
    let _root = parser.parse().unwrap();
    let s = parser.dag.generate_spirv();

    for x in &s {
        print!("0x{:x} ", x);
    }

    let mut loader = rspirv::dr::Loader::new();
    rspirv::binary::parse_words(&s, &mut loader).unwrap();
    let module = loader.module();
    let mut f = File::create(Path::new("parserspv.spv")).unwrap();
    let mut words = module.assemble();
    let bytes: Vec<u8> = unsafe {
        let ptr = words.as_mut_ptr() as *mut u8;
        let len = words.len() * 4;
        let cap = words.capacity() * 4;
        std::mem::forget(words);
        Vec::from_raw_parts(ptr, len, cap)
    };
    f.write(&bytes[0..]).unwrap();
    println!("{}", module.disassemble());*/
}
