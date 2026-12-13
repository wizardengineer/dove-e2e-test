//! Window, input and the main update/render loop.

use std::sync::Arc;
use std::time::Instant;

use glam::{Mat4, Vec3};
use winit::application::ApplicationHandler;
use winit::event::{
    DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, WindowEvent,
};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{CursorGrabMode, Window, WindowId};

use crate::blocks::{Block, HOTBAR};
use crate::player::{self, MoveInput, Player, HALF_WIDTH, PLAYER_HEIGHT};
use crate::render::{Globals, LineVertex, Renderer, UiVertex};
use crate::ui;
use crate::world::{World, CHUNK_H, SEA_LEVEL};

const DAY_SECONDS: f32 = 300.0;
const MOUSE_SENSITIVITY: f32 = 0.0022;

#[derive(Default)]
struct Input {
    forward: bool,
    back: bool,
    left: bool,
    right: bool,
    jump: bool,
    sprint: bool,
    mouse_left: bool,
    mouse_right: bool,
}

pub struct App {
    window: Option<Arc<Window>>,
    renderer: Option<Renderer>,
    world: World,
    player: Player,
    input: Input,
    captured: bool,
    look: (f64, f64),
    last_frame: Instant,
    time_of_day: f32,
    hotbar: [Block; 9],
    selected: usize,
    break_timer: f32,
    place_timer: f32,
    target: Option<player::RayHit>,
    ui_verts: Vec<UiVertex>,
    line_verts: Vec<LineVertex>,
}

fn find_spawn(world: &World) -> (i32, i32, i32) {
    for radius in 0..36i32 {
        for dx in -radius..=radius {
            for dz in -radius..=radius {
                if dx.abs() != radius && dz.abs() != radius {
                    continue;
                }
                let x = dx * 2;
                let z = dz * 2;
                let height = world.terrain_height(x, z);
                if height > SEA_LEVEL + 2 && height < 64 {
                    return (x, height + 1, z);
                }
            }
        }
    }
    (8, world.terrain_height(8, 8) + 1, 8)
}

fn block_intersects_player(player: &Player, block: (i32, i32, i32)) -> bool {
    let bx = block.0 as f32;
    let by = block.1 as f32;
    let bz = block.2 as f32;
    player.pos.x - HALF_WIDTH < bx + 1.0
        && player.pos.x + HALF_WIDTH > bx
        && player.pos.y < by + 1.0
        && player.pos.y + PLAYER_HEIGHT > by
        && player.pos.z - HALF_WIDTH < bz + 1.0
        && player.pos.z + HALF_WIDTH > bz
}

impl App {
    pub fn new() -> Self {
        let world = World::new(0x5eed_1234_abcd_0001);
        let (sx, sy, sz) = find_spawn(&world);
        let player = Player::new(Vec3::new(
            sx as f32 + 0.5,
            sy as f32 + 0.001,
            sz as f32 + 0.5,
        ));
        Self {
            window: None,
            renderer: None,
            world,
            player,
            input: Input::default(),
            captured: false,
            look: (0.0, 0.0),
            last_frame: Instant::now(),
            time_of_day: 0.32,
            hotbar: HOTBAR,
            selected: 0,
            break_timer: 0.0,
            place_timer: 0.0,
            target: None,
            ui_verts: Vec::new(),
            line_verts: Vec::new(),
        }
    }

    fn window_scale(&self) -> f32 {
        self.window
            .as_ref()
            .map(|w| w.scale_factor() as f32)
            .unwrap_or(1.0)
    }

    fn grab_cursor(&mut self) {
        let Some(window) = &self.window else {
            return;
        };
        if window.set_cursor_grab(CursorGrabMode::Locked).is_err() {
            let _ = window.set_cursor_grab(CursorGrabMode::Confined);
        }
        window.set_cursor_visible(false);
        self.captured = true;
        self.look = (0.0, 0.0);
    }

    fn release_cursor(&mut self) {
        if let Some(window) = &self.window {
            let _ = window.set_cursor_grab(CursorGrabMode::None);
            window.set_cursor_visible(true);
        }
        self.captured = false;
        self.input = Input::default();
    }

    fn break_block(&mut self, block: (i32, i32, i32)) {
        if self.world.block_at(block.0, block.1, block.2).is_breakable() {
            self.world.set_block(block.0, block.1, block.2, Block::Air);
        }
    }

    fn place_block(&mut self, hit: &player::RayHit) {
        let (nx, ny, nz) = hit.normal;
        if nx == 0 && ny == 0 && nz == 0 {
            return;
        }
        let x = hit.block.0 + nx;
        let y = hit.block.1 + ny;
        let z = hit.block.2 + nz;
        if y < 0 || y >= CHUNK_H {
            return;
        }
        let existing = self.world.block_at(x, y, z);
        if existing != Block::Air && existing != Block::Water {
            return;
        }
        if block_intersects_player(&self.player, (x, y, z)) {
            return;
        }
        self.world.set_block(x, y, z, self.hotbar[self.selected]);
    }

    fn tick(&mut self) {
        let now = Instant::now();
        let dt = (now - self.last_frame).as_secs_f32().clamp(0.0, 0.05);
        self.last_frame = now;

        if self.captured {
            let (dx, dy) = self.look;
            self.look = (0.0, 0.0);
            self.player.yaw -= dx as f32 * MOUSE_SENSITIVITY;
            self.player.pitch =
                (self.player.pitch - dy as f32 * MOUSE_SENSITIVITY).clamp(-1.55, 1.55);
        } else {
            self.look = (0.0, 0.0);
        }

        self.time_of_day = (self.time_of_day + dt / DAY_SECONDS).rem_euclid(1.0);

        let movement = MoveInput {
            forward: (self.input.forward as i32 - self.input.back as i32) as f32,
            right: (self.input.right as i32 - self.input.left as i32) as f32,
            jump: self.input.jump,
            sprint: self.input.sprint,
        };
        self.player.update(dt, &movement, &self.world);

        self.target = player::raycast(&self.world, self.player.eye(), self.player.forward(), 6.0);

        self.break_timer = (self.break_timer - dt).max(0.0);
        self.place_timer = (self.place_timer - dt).max(0.0);
        if self.captured {
            if let Some(hit) = self.target {
                if self.input.mouse_left && self.break_timer <= 0.0 {
                    self.break_block(hit.block);
                    self.break_timer = 0.22;
                }
                if self.input.mouse_right && self.place_timer <= 0.0 {
                    self.place_block(&hit);
                    self.place_timer = 0.25;
                }
            }
        }

        let center = self.player.chunk();
        let (uploads, removals) = self.world.update(center);
        if let Some(renderer) = self.renderer.as_mut() {
            for (pos, mesh) in uploads {
                renderer.upload_chunk(pos, &mesh);
            }
            for pos in removals {
                renderer.remove_chunk(pos);
            }
        }
    }

    fn sky_state(&self, underwater: bool) -> (Vec3, f32, Vec3, f32, f32) {
        let angle = self.time_of_day * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
        let sun_height = angle.sin();
        let daylight = ((sun_height + 0.12) / 0.45).clamp(0.0, 1.0);
        let sun_intensity = daylight * 0.95;
        let horizon = (1.0 - (sun_height.abs() / 0.30).min(1.0)).clamp(0.0, 1.0);
        let sky_srgb = Vec3::new(0.02, 0.03, 0.08)
            .lerp(Vec3::new(0.55, 0.73, 0.98), daylight)
            .lerp(Vec3::new(0.95, 0.50, 0.30), horizon * 0.5 * daylight);
        let sky = Vec3::new(
            sky_srgb.x.powf(2.2),
            sky_srgb.y.powf(2.2),
            sky_srgb.z.powf(2.2),
        );
        let sun_dir = Vec3::new(angle.cos() * 0.4, sun_height.max(0.15), 0.7).normalize();

        if underwater {
            (
                Vec3::new(0.0, 0.6, 1.0),
                sun_intensity * 0.6,
                Vec3::new(0.02, 0.10, 0.16),
                0.5,
                18.0,
            )
        } else {
            (sun_dir, sun_intensity, sky, 80.0, 124.0)
        }
    }

    fn render(&mut self) {
        let scale = self.window_scale();
        let (width, height) = match self.renderer.as_ref() {
            Some(renderer) => renderer.size(),
            None => return,
        };
        if width == 0 || height == 0 {
            return;
        }

        let eye = self.player.eye();
        let forward = self.player.forward();
        let view = Mat4::look_to_rh(eye, forward, Vec3::Y);
        let projection = Mat4::perspective_rh(
            70f32.to_radians(),
            width as f32 / height as f32,
            0.08,
            400.0,
        );
        let view_proj = projection * view;

        let underwater = self.player.is_underwater(&self.world);
        let (sun_dir, sun_intensity, sky, fog_start, fog_end) = self.sky_state(underwater);

        let globals = Globals {
            view_proj: view_proj.to_cols_array_2d(),
            camera: [eye.x, eye.y, eye.z, self.time_of_day],
            sun: [sun_dir.x, sun_dir.y, sun_dir.z, sun_intensity],
            sky: [sky.x, sky.y, sky.z, 0.0],
            params: [if underwater { 1.0 } else { 0.0 }, fog_start, fog_end, 0.0],
        };

        ui::build_ui(
            &mut self.ui_verts,
            width as f32,
            height as f32,
            &self.hotbar,
            self.selected,
            underwater,
            scale,
        );
        self.line_verts.clear();
        if let Some(hit) = &self.target {
            ui::push_block_outline(&mut self.line_verts, hit.block);
        }

        if let Some(renderer) = self.renderer.as_mut() {
            if let Err(err) = renderer.render(globals, &self.ui_verts, &self.line_verts) {
                eprintln!("render error: {err}");
            }
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attributes = Window::default_attributes()
            .with_title(
                "minecraft-rs — WASD move · Space jump · F fly · click break/place · 1-9 hotbar · Esc release mouse",
            )
            .with_inner_size(winit::dpi::LogicalSize::new(1280.0, 720.0));
        let window = Arc::new(
            event_loop
                .create_window(attributes)
                .expect("failed to create window"),
        );
        window.focus_window();
        self.renderer = Some(Renderer::new(window.clone()));
        self.window = Some(window);
        self.last_frame = Instant::now();
        self.grab_cursor();
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        if self.window.as_ref().map(|w| w.id()) != Some(window_id) {
            return;
        }

        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if let Some(renderer) = self.renderer.as_mut() {
                    renderer.resize(size.width, size.height);
                }
            }
            WindowEvent::Focused(false) => self.input = Input::default(),
            WindowEvent::RedrawRequested => {
                self.tick();
                self.render();
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if event.repeat {
                    return;
                }
                let pressed = event.state == ElementState::Pressed;
                match event.physical_key {
                    PhysicalKey::Code(KeyCode::Escape) => {
                        if pressed {
                            if self.captured {
                                self.release_cursor();
                            } else {
                                event_loop.exit();
                            }
                        }
                    }
                    PhysicalKey::Code(code) => match code {
                        KeyCode::KeyW => self.input.forward = pressed,
                        KeyCode::KeyS => self.input.back = pressed,
                        KeyCode::KeyA => self.input.left = pressed,
                        KeyCode::KeyD => self.input.right = pressed,
                        KeyCode::Space => self.input.jump = pressed,
                        KeyCode::ShiftLeft | KeyCode::ShiftRight => self.input.sprint = pressed,
                        KeyCode::KeyF => {
                            if pressed {
                                self.player.flying = !self.player.flying;
                                self.player.vel.y = 0.0;
                            }
                        }
                        KeyCode::Digit1 => {
                            if pressed {
                                self.selected = 0;
                            }
                        }
                        KeyCode::Digit2 => {
                            if pressed {
                                self.selected = 1;
                            }
                        }
                        KeyCode::Digit3 => {
                            if pressed {
                                self.selected = 2;
                            }
                        }
                        KeyCode::Digit4 => {
                            if pressed {
                                self.selected = 3;
                            }
                        }
                        KeyCode::Digit5 => {
                            if pressed {
                                self.selected = 4;
                            }
                        }
                        KeyCode::Digit6 => {
                            if pressed {
                                self.selected = 5;
                            }
                        }
                        KeyCode::Digit7 => {
                            if pressed {
                                self.selected = 6;
                            }
                        }
                        KeyCode::Digit8 => {
                            if pressed {
                                self.selected = 7;
                            }
                        }
                        KeyCode::Digit9 => {
                            if pressed {
                                self.selected = 8;
                            }
                        }
                        _ => {}
                    },
                    _ => {}
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if state == ElementState::Pressed && !self.captured {
                    self.grab_cursor();
                    return;
                }
                let pressed = state == ElementState::Pressed;
                match button {
                    MouseButton::Left => self.input.mouse_left = pressed,
                    MouseButton::Right => self.input.mouse_right = pressed,
                    _ => {}
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let amount = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(pos) => (pos.y as f32) / 40.0,
                };
                if amount > 0.0 {
                    self.selected = (self.selected + 8) % 9;
                } else if amount < 0.0 {
                    self.selected = (self.selected + 1) % 9;
                }
            }
            _ => {}
        }
    }

    fn device_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        _device_id: DeviceId,
        event: DeviceEvent,
    ) {
        if let DeviceEvent::MouseMotion { delta } = event {
            if self.captured {
                self.look.0 += delta.0;
                self.look.1 += delta.1;
            }
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }
}
