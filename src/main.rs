use ash::vk::PushConstantsInfoKHR;
use rspirv::{
    binary::Assemble,
    binary::Disassemble,
    dr::Operand,
};
use shaderc::ShaderKind;
use std::{
    fs::File,
    io::{Read, Write},
    path::Path,
    process::id,
    sync::{Arc, Mutex},
    time::Instant,
};
use winit::{
    self,
    application::ApplicationHandler,
    dpi::{LogicalSize, Size},
    event::{DeviceEvent, ElementState, WindowEvent},
    event_loop::ActiveEventLoop,
    keyboard::{KeyCode, PhysicalKey},
    window::{Window, WindowAttributes, WindowId},
};
use spfrep::SpirvAsm;
use crate::{DAG::Parser, camera::Camera, vulkan::PushConstants};

mod DAG;
mod camera;
mod shader;
mod vulkan;
struct App {
    vk: Option<vulkan::VulkanBackend>,
    window: Option<Window>,
    camera: Camera,
    last_ts: Instant,
    mouse_captured: bool,
    frep_jit:DAG::SpirvAsm,
    fs: Vec<u8>,
    state: Arc<Mutex<SharedState>>,
    pub width: u32,
    pub height: u32,
}
impl App {
    pub fn new(width: u32, height: u32, state: Arc<Mutex<SharedState>>) -> Self {
        let mut fs = std::fs::read("./frag.spv").unwrap();

        let mut l2 = rspirv::dr::Loader::new();
        rspirv::binary::parse_bytes(&fs, &mut l2);
        let mut module = l2.module();
        let frep_jit =  DAG::SpirvAsm::new(module,"frep(f1;f1;f1;" );

        Self {
            window: None,
            vk: None,
            width,frep_jit,
            height,
            fs,
            camera: Camera::new(width as f32 / height as f32),
            last_ts: Instant::now(),
            mouse_captured: false,
            state,
        }
    }
    pub fn capture_mouse(&mut self, captured: bool) {
        if let Some(w) = &self.window {
            if captured {
                let _ = w.set_cursor_grab(winit::window::CursorGrabMode::Confined);
                w.set_cursor_visible(false);
            } else {
                let _ = w.set_cursor_grab(winit::window::CursorGrabMode::None);
                w.set_cursor_visible(true);
            }
            self.mouse_captured = captured;
        }
    }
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
            WindowEvent::Resized(size) => unsafe {
                if size.width == 0 || size.height == 0 {
                    return;
                }

                self.vk.as_mut().unwrap().resize(size.width, size.height);
                self.camera.aspect = size.width as f32 / size.height as f32;
            },
            WindowEvent::KeyboardInput { event: ke, .. } => {
                let pressed = ke.state == ElementState::Pressed;
                match ke.physical_key {
                    PhysicalKey::Code(KeyCode::KeyW) => self.camera.mov_fwd = pressed,
                    PhysicalKey::Code(KeyCode::KeyS) => self.camera.mov_bck = pressed,
                    PhysicalKey::Code(KeyCode::KeyA) => self.camera.mov_lft = pressed,
                    PhysicalKey::Code(KeyCode::KeyD) => self.camera.mov_rgt = pressed,
                    PhysicalKey::Code(KeyCode::Space) => self.camera.mov_up = pressed,
                    PhysicalKey::Code(KeyCode::ShiftLeft) => self.camera.mov_dn = pressed,

                    PhysicalKey::Code(KeyCode::Escape) if pressed => {
                        self.capture_mouse(false);
                    }
                    _ => {}
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                ..
            } => {
                if !self.mouse_captured {
                    self.capture_mouse(true);
                }
            }
            WindowEvent::RedrawRequested => {
                let now = Instant::now();
                let dt = now.duration_since(self.last_ts).as_secs_f32();
                self.last_ts = now;
                self.camera.update(dt);
                let vp_inv = self.camera.view_proj_inv();
                let pos = self.camera.position;
                let (w, h) = if let Some(win) = &self.window {
                    let s = win.inner_size();
                    (s.width as f32, s.height as f32)
                } else {
                    (self.width as f32, self.height as f32)
                };
                let push = PushConstants {
                    view_proj_inv: vp_inv.to_cols_array_2d(),
                    camera_pos: pos.into(),
                    _pad0: 0.0,
                    resolution: [w, h],
                    _pad1: [0.0, 0.0],
                };

                if let Ok(mut s) = self.state.try_lock() {
                    if let Some(eq) = s.eqn.take() {
                        let mut l2 = rspirv::dr::Loader::new();
                        rspirv::binary::parse_bytes(&self.fs, &mut l2);
                        let mut module = l2.module();

                        let mut parser = Parser::new(&eq);
                        let _root = parser.parse();
                        match _root{
                            Ok(root)=>{


                                parser.dag.inject_spirv(&mut self.frep_jit);

                                println!("Injected!");

                                unsafe {
                                    self.vk.as_mut().unwrap().reload_frag(&self.frep_jit.module);
                                }


                                println!("Reloaded!");
                            },
                            Err(e)=>{}
                        }
                    }
                }

                if let Some(vk) = &mut self.vk {
                    unsafe {
                        vk.draw_frame(&push).ok();
                    }
                }
                if let Some(win) = &self.window {
                    win.request_redraw();
                }

                //self.window.as_ref().unwrap().request_redraw();
            }
            _ => {}
        }
    }
    fn device_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        device_id: winit::event::DeviceId,
        event: winit::event::DeviceEvent,
    ) {
        if self.mouse_captured {
            if let DeviceEvent::MouseMotion { delta: (dx, dy) } = event {
                self.camera.handle_mouse(dx, dy);
            }
        }
    }
    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }
}
#[derive(Default)]
pub struct SharedState {
    pub eqn: Option<String>,
}

fn main() {
    let state = Arc::new(Mutex::new(SharedState::default()));
    let state_input = Arc::clone(&state);

    std::thread::spawn(move || {
        loop {
            let mut input = String::new();
            println!("enter equation:");
            std::io::stdin().read_line(&mut input).unwrap();
            let eq = input.trim().to_string();
            state_input.lock().unwrap().eqn = Some(eq);
        }
    });

    let eventloop = winit::event_loop::EventLoop::new().unwrap();
    eventloop.set_control_flow(winit::event_loop::ControlFlow::Poll);
    let mut app = App::new(720, 1280, state);

    eventloop.run_app(&mut app);

    /*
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

    let mut parser = Parser::new(
        "nanfill((sin(x) + cos(y) + tan(z) + asin(x) + acos(y))^(sin(cos(tan((x*y*z)^(z^(z*y*z*x)))))) , 0.0)",
    );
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
    println!("{}", module.disassemble());*/*/
}
