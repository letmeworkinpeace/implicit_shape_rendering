use ash::vk::FUCHSIA_EXTERNAL_SEMAPHORE_NAME;
use glam::{Mat4, Vec3};

pub struct Camera {
    pub position: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub fov: f32,
    pub aspect: f32,
    pub near: f32,
    pub far: f32,

    pub mov_fwd: bool,
    pub mov_bck: bool,
    pub mov_lft: bool,
    pub mov_rgt: bool,
    pub mov_up: bool,
    pub mov_dn: bool,
    pub speed: f32,
    pub sensitivity: f32,
}
impl Camera {
    pub fn new(aspect: f32) -> Self {
        Self {
            position: Vec3::new(0.0, -3.0, -3.0),
            yaw: 0.0,
            pitch: 0.0,
            fov: 60_f32.to_radians(),
            aspect,
            near: 0.01,
            far: 1000.0,
            mov_bck: false,
            mov_dn: false,
            mov_fwd: false,
            mov_lft: false,
            mov_rgt: false,
            mov_up: false,
            speed: 5.0,
            sensitivity: 0.002,
        }
    }
    pub fn forward(&self) -> Vec3 {
        Vec3::new(
            self.yaw.sin() * self.pitch.cos(),
            -self.pitch.sin(),
            self.yaw.cos() * self.pitch.cos(),
        )
    }
    pub fn right(&self) -> Vec3 {
        self.forward().cross(Vec3::Y).normalize()
    }
    pub fn view_matrix(&self) -> Mat4 {
        Mat4::look_to_rh(self.position, self.forward(), Vec3::Y)
    }
    pub fn proj_matrix(&self) -> Mat4 {
        let mut p = Mat4::perspective_rh(self.fov, self.aspect, self.near, self.far);
        p.y_axis.y *= -1.0;
        p
    }
    pub fn view_proj_inv(&self) -> Mat4 {
        (self.proj_matrix() * self.view_matrix()).inverse()
    }
    pub fn update(&mut self, dt: f32) {
        let fwd = self.forward();
        let right = self.right();
        let spd = self.speed * dt;
        if self.mov_fwd {
            self.position += fwd * spd;
        }
        if self.mov_bck {
            self.position -= fwd * spd;
        }

        if self.mov_rgt {
            self.position += right * spd;
        }

        if self.mov_lft {
            self.position -= right * spd;
        }
        if self.mov_up {
            self.position += Vec3::Y * spd;
        }
        if self.mov_dn {
            self.position -= Vec3::Y * spd;
        }
    }
    pub fn handle_mouse(&mut self, dx: f64, dy: f64) {
        self.yaw += dx as f32 * self.sensitivity;
        self.pitch = (self.pitch + dy as f32 * self.sensitivity).clamp(-1.5, 1.5);
    }
}
