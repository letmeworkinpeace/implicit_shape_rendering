use rspirv::{
    binary::{Assemble, Disassemble},
    dr::Operand,
};
use shaderc::ShaderKind;
use std::{fs::File, io::Write, path::Path, process::id};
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
mod shader;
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
    /*let eventloop = winit::event_loop::EventLoop::new().unwrap();
        eventloop.set_control_flow(winit::event_loop::ControlFlow::Poll);
        let mut app = App::default();
        app.width = 720;
        app.height = 1280;
        eventloop.run_app(&mut app);
    */

    let md = shader::shader2spirv(
        r#"
        #version 450

        layout(location = 0) out vec4 out_color;

        float frep(float x, float y, float z) {
            return x+y+z;
        }

        vec3 palette(float t) {
            return vec3(
                0.5 + 0.5 * sin(t),
                0.5 + 0.5 * sin(t + 2.094),
                0.5 + 0.5 * sin(t + 4.188)
            );
        }

        float checker(vec2 uv) {
            ivec2 c = ivec2(floor(uv * 10.0));
            return float((c.x + c.y) & 1);
        }

        vec3 apply_lighting(vec3 color, vec2 uv) {
            vec2 light_pos = vec2(0.7, 0.7);
            float dist = length(uv - light_pos);

            float intensity = 1.0 / (1.0 + dist * 8.0);

            return color * intensity;
        }

        void main() {
            vec2 uv = gl_FragCoord.xy / vec2(800.0, 600.0);

            float mask = frep(uv.x,uv.y,1);

            vec3 base = palette(uv.x * 8.0);

            float chk = checker(uv);

            vec3 color = mix(base, vec3(chk), 0.2);

            color = apply_lighting(color, uv);

            color *= mask;

            out_color = vec4(color, 1.0);
        }"#,
        ShaderKind::Fragment,
    );
    let mut l2 = rspirv::dr::Loader::new();
    rspirv::binary::parse_words(md, &mut l2).unwrap();
    let mut module = l2.module();
    // println!("The assembled. {}", module.disassemble());
    let mut words = module.assemble();
    let mut f = File::create(Path::new("old.spv")).unwrap();
    let mut f1 = File::create(Path::new("old.spvtext")).unwrap();
    f1.write_all(module.disassemble().as_bytes());
    let bytes: Vec<u8> = unsafe {
        let ptr = words.as_mut_ptr() as *mut u8;
        let len = words.len() * 4;
        let cap = words.capacity() * 4;
        std::mem::forget(words);
        Vec::from_raw_parts(ptr, len, cap)
    };
    f.write(&bytes[0..]).unwrap();
    /*
    let mut parser = Parser::new("nanfill(sin(x) + cos(y) + tan(z) + asin(x) + acos(y) , 0.0)");
    let _root = parser.parse().unwrap();
    let s = parser.dag.generate_spirv();*/

    /*   for x in &s {
            print!("0x{:x} ", x);
        }

        let mut loader = rspirv::dr::Loader::new();
        rspirv::binary::parse_words(&s, &mut loader).unwrap();
        let module = loader.module();
        let mut f = File::create(Path::new("parserspv.spv")).unwrap();
        let mut words = module.assemble();
    */

    let mut parser = Parser::new("nanfill(sin(x) + cos(y) + tan(z) + asin(x) + acos(y) , 0.0)");
    let _root = parser.parse().unwrap();
    let s = parser.dag.inject_spirv(&mut module);

    // println!("The assembled.New {}", module.disassemble());
    {
        let mut words = module.assemble();

        let mut f1 = File::create(Path::new("new.spvtext")).unwrap();
        f1.write_all(module.disassemble().as_bytes());
        let mut f = File::create(Path::new("new.spv")).unwrap();
        let bytes: Vec<u8> = unsafe {
            let ptr = words.as_mut_ptr() as *mut u8;
            let len = words.len() * 4;
            let cap = words.capacity() * 4;
            std::mem::forget(words);
            Vec::from_raw_parts(ptr, len, cap)
        };
        f.write(&bytes[0..]).unwrap();
    }
    /*
    let mut parser = Parser::new("nanfill(sin(x) + cos(y) + tan(z) + asin(x) + acos(y) , 0.0)");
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
