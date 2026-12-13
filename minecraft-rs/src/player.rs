//! First-person player physics and voxel raycasting.

use glam::Vec3;

use crate::blocks::Block;
use crate::world::{chunk_of, World};

pub const PLAYER_HEIGHT: f32 = 1.8;
pub const EYE_HEIGHT: f32 = 1.62;
pub const HALF_WIDTH: f32 = 0.3;

pub struct Player {
    pub pos: Vec3,
    pub vel: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub on_ground: bool,
    pub flying: bool,
    pub in_water: bool,
}

pub struct MoveInput {
    pub forward: f32,
    pub right: f32,
    pub jump: bool,
    pub sprint: bool,
}

#[derive(Clone, Copy)]
pub struct RayHit {
    pub block: (i32, i32, i32),
    pub normal: (i32, i32, i32),
}

impl Player {
    pub fn new(pos: Vec3) -> Self {
        Self {
            pos,
            vel: Vec3::ZERO,
            yaw: 0.0,
            pitch: 0.0,
            on_ground: false,
            flying: false,
            in_water: false,
        }
    }

    pub fn eye(&self) -> Vec3 {
        self.pos + Vec3::Y * EYE_HEIGHT
    }

    pub fn forward(&self) -> Vec3 {
        Vec3::new(
            -self.yaw.sin() * self.pitch.cos(),
            self.pitch.sin(),
            -self.yaw.cos() * self.pitch.cos(),
        )
    }

    pub fn chunk(&self) -> (i32, i32) {
        chunk_of(self.pos.x.floor() as i32, self.pos.z.floor() as i32)
    }

    pub fn is_underwater(&self, world: &World) -> bool {
        let eye = self.eye();
        world.block_at(
            eye.x.floor() as i32,
            eye.y.floor() as i32,
            eye.z.floor() as i32,
        ) == Block::Water
    }

    pub fn update(&mut self, dt: f32, input: &MoveInput, world: &World) {
        if !world.is_loaded(self.pos.x.floor() as i32, self.pos.z.floor() as i32) {
            return;
        }

        self.in_water = world.block_at(
            self.pos.x.floor() as i32,
            (self.pos.y + 0.9).floor() as i32,
            self.pos.z.floor() as i32,
        ) == Block::Water;

        let forward = Vec3::new(-self.yaw.sin(), 0.0, -self.yaw.cos());
        let right = Vec3::new(self.yaw.cos(), 0.0, -self.yaw.sin());
        let mut wish = forward * input.forward + right * input.right;
        if wish.length_squared() > 1.0 {
            wish = wish.normalize();
        }

        let speed = if self.flying {
            14.0
        } else if self.in_water {
            3.2
        } else if input.sprint {
            6.6
        } else {
            4.4
        };

        if self.flying {
            self.vel.x = wish.x * speed;
            self.vel.z = wish.z * speed;
            let mut up = 0.0;
            if input.jump {
                up += 1.0;
            }
            if input.sprint {
                up -= 1.0;
            }
            self.vel.y = up * speed;
            self.on_ground = false;
        } else {
            let accel = if self.on_ground {
                16.0
            } else if self.in_water {
                8.0
            } else {
                5.0
            };
            let blend = (accel * dt).min(1.0);
            self.vel.x += (wish.x * speed - self.vel.x) * blend;
            self.vel.z += (wish.z * speed - self.vel.z) * blend;

            if self.in_water {
                self.vel.y -= 10.0 * dt;
                if input.jump {
                    self.vel.y = 3.4;
                }
                self.vel.y = self.vel.y.max(-3.5);
            } else {
                if input.jump && self.on_ground {
                    self.vel.y = 8.6;
                }
                self.vel.y -= 30.0 * dt;
                self.vel.y = self.vel.y.max(-60.0);
            }
            self.on_ground = false;
        }

        self.move_axis(1, self.vel.y * dt, world);
        self.move_axis(0, self.vel.x * dt, world);
        self.move_axis(2, self.vel.z * dt, world);

        if self.pos.y < -20.0 {
            self.pos.y = 120.0;
            self.vel = Vec3::ZERO;
        }
    }

    fn collides(&self, pos: Vec3, world: &World) -> bool {
        let min_x = (pos.x - HALF_WIDTH).floor() as i32;
        let max_x = (pos.x + HALF_WIDTH - 1e-4).floor() as i32;
        let min_y = pos.y.floor() as i32;
        let max_y = (pos.y + PLAYER_HEIGHT - 1e-4).floor() as i32;
        let min_z = (pos.z - HALF_WIDTH).floor() as i32;
        let max_z = (pos.z + HALF_WIDTH - 1e-4).floor() as i32;
        for y in min_y..=max_y {
            for z in min_z..=max_z {
                for x in min_x..=max_x {
                    if world.block_at(x, y, z).is_solid() {
                        return true;
                    }
                }
            }
        }
        false
    }

    fn move_axis(&mut self, axis: usize, delta: f32, world: &World) {
        if delta == 0.0 {
            return;
        }
        let steps = ((delta.abs() / 0.4).ceil() as i32).max(1);
        let step = delta / steps as f32;
        for _ in 0..steps {
            let mut probe = self.pos;
            match axis {
                0 => probe.x += step,
                1 => probe.y += step,
                _ => probe.z += step,
            }
            if !self.collides(probe, world) {
                self.pos = probe;
            } else {
                if axis == 1 && step < 0.0 {
                    self.on_ground = true;
                }
                match axis {
                    0 => self.vel.x = 0.0,
                    1 => self.vel.y = 0.0,
                    _ => self.vel.z = 0.0,
                }
                break;
            }
        }
    }
}

pub fn raycast(world: &World, origin: Vec3, direction: Vec3, max_distance: f32) -> Option<RayHit> {
    let dir = direction.normalize_or_zero();
    if dir == Vec3::ZERO {
        return None;
    }

    let mut x = origin.x.floor() as i32;
    let mut y = origin.y.floor() as i32;
    let mut z = origin.z.floor() as i32;

    let step_x = if dir.x > 0.0 { 1 } else { -1 };
    let step_y = if dir.y > 0.0 { 1 } else { -1 };
    let step_z = if dir.z > 0.0 { 1 } else { -1 };

    let delta_x = if dir.x.abs() < 1e-8 {
        f32::INFINITY
    } else {
        (1.0 / dir.x).abs()
    };
    let delta_y = if dir.y.abs() < 1e-8 {
        f32::INFINITY
    } else {
        (1.0 / dir.y).abs()
    };
    let delta_z = if dir.z.abs() < 1e-8 {
        f32::INFINITY
    } else {
        (1.0 / dir.z).abs()
    };

    let mut t_max_x = if dir.x > 0.0 {
        (x as f32 + 1.0 - origin.x) / dir.x
    } else if dir.x < 0.0 {
        (origin.x - x as f32) / -dir.x
    } else {
        f32::INFINITY
    };
    let mut t_max_y = if dir.y > 0.0 {
        (y as f32 + 1.0 - origin.y) / dir.y
    } else if dir.y < 0.0 {
        (origin.y - y as f32) / -dir.y
    } else {
        f32::INFINITY
    };
    let mut t_max_z = if dir.z > 0.0 {
        (z as f32 + 1.0 - origin.z) / dir.z
    } else if dir.z < 0.0 {
        (origin.z - z as f32) / -dir.z
    } else {
        f32::INFINITY
    };

    let mut normal = (0, 1, 0);
    let mut travelled = 0.0;
    while travelled <= max_distance {
        if world.block_at(x, y, z).is_solid() {
            return Some(RayHit {
                block: (x, y, z),
                normal,
            });
        }
        if t_max_x < t_max_y && t_max_x < t_max_z {
            travelled = t_max_x;
            t_max_x += delta_x;
            x += step_x;
            normal = (-step_x, 0, 0);
        } else if t_max_y < t_max_z {
            travelled = t_max_y;
            t_max_y += delta_y;
            y += step_y;
            normal = (0, -step_y, 0);
        } else {
            travelled = t_max_z;
            t_max_z += delta_z;
            z += step_z;
            normal = (0, 0, -step_z);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{Terrain, CHUNK_W, SEA_LEVEL};
    use std::thread::sleep;
    use std::time::{Duration, Instant};

    const IDLE: MoveInput = MoveInput {
        forward: 0.0,
        right: 0.0,
        jump: false,
        sprint: false,
    };

    /// A world with `center` and its neighbours generated by the worker pool.
    fn loaded_world(center: (i32, i32)) -> World {
        let mut world = World::new(2024);
        let (x, z) = (center.0 * CHUNK_W, center.1 * CHUNK_W);
        let deadline = Instant::now() + Duration::from_secs(15);
        while Instant::now() < deadline {
            world.update(center);
            if world.is_loaded(x, z)
                && world.is_loaded(x + CHUNK_W - 1, z + CHUNK_W - 1)
                && world.is_loaded(x - 1, z - 1)
            {
                return world;
            }
            sleep(Duration::from_millis(2));
        }
        panic!("chunks around {center:?} did not generate");
    }

    /// A flat, open grass column: (x, top block height, z), plus its world.
    fn test_site() -> (World, (i32, i32, i32)) {
        let terrain = Terrain::new(2024);
        let mut center = None;
        for cz in -4..4 {
            for cx in -4..4 {
                let h = terrain.height_at(cx * CHUNK_W + 8, cz * CHUNK_W + 8);
                if h > SEA_LEVEL + 5 && h < 64 {
                    center = Some((cx, cz));
                }
            }
        }
        let center = center.expect("world should contain dry land");
        let world = loaded_world(center);
        for lz in 2..CHUNK_W - 2 {
            for lx in 2..CHUNK_W - 2 {
                let x = center.0 * CHUNK_W + lx;
                let z = center.1 * CHUNK_W + lz;
                let h = world.terrain_height(x, z);
                if h > SEA_LEVEL + 4
                    && world.block_at(x, h, z) == Block::Grass
                    && world.block_at(x, h + 1, z) == Block::Air
                    && world.block_at(x, h + 2, z) == Block::Air
                    && world.block_at(x, h - 1, z).is_solid()
                {
                    return (world, (x, h, z));
                }
            }
        }
        panic!("no open grass column in chunk {center:?}");
    }

    fn settle(player: &mut Player, world: &World) {
        for _ in 0..240 {
            player.update(1.0 / 60.0, &IDLE, world);
        }
    }

    #[test]
    fn player_falls_lands_and_can_jump() {
        let (world, (x, height, z)) = test_site();
        let floor = height as f32 + 1.0;
        let mut player = Player::new(Vec3::new(x as f32 + 0.5, floor + 5.0, z as f32 + 0.5));

        settle(&mut player, &world);
        assert!(player.on_ground, "player should land");
        assert!(
            (player.pos.y - floor).abs() < 0.05,
            "player should rest on the surface, y = {} floor = {floor}",
            player.pos.y
        );

        player.update(
            1.0 / 60.0,
            &MoveInput {
                jump: true,
                ..IDLE
            },
            &world,
        );
        assert!(
            player.vel.y > 0.0 && player.pos.y > floor,
            "jump should lift the player"
        );

        settle(&mut player, &world);
        assert!(player.on_ground && (player.pos.y - floor).abs() < 0.05);
    }

    #[test]
    fn player_does_not_walk_through_walls() {
        let (mut world, (x, height, z)) = test_site();
        let floor = height as f32 + 1.0;
        world.set_block(x, height + 1, z - 1, Block::Stone);
        world.set_block(x, height + 2, z - 1, Block::Stone);

        // yaw 0 faces -Z, straight at the wall.
        let mut player = Player::new(Vec3::new(x as f32 + 0.5, floor, z as f32 + 0.5));
        let walk = MoveInput {
            forward: 1.0,
            ..IDLE
        };
        for _ in 0..120 {
            player.update(1.0 / 60.0, &walk, &world);
        }
        let wall_face = z as f32;
        assert!(
            player.pos.z >= wall_face + HALF_WIDTH - 0.01,
            "player pushed into the wall, z = {} face = {wall_face}",
            player.pos.z
        );
        assert!(
            (player.pos.y - floor).abs() < 0.1,
            "walking should not lift the player"
        );
    }

    #[test]
    fn breaking_and_placing_blocks_changes_the_world() {
        let (mut world, (x, height, z)) = test_site();
        let eye = Vec3::new(x as f32 + 0.5, height as f32 + 2.5, z as f32 + 0.5);
        let down = Vec3::new(0.0, -1.0, 0.0);

        let hit = raycast(&world, eye, down, 6.0).expect("looking down should hit the ground");
        assert_eq!(hit.block, (x, height, z));
        assert_eq!(hit.normal, (0, 1, 0));

        assert!(world.set_block(hit.block.0, hit.block.1, hit.block.2, Block::Air));
        assert_eq!(world.block_at(x, height, z), Block::Air);
        let deeper = raycast(&world, eye, down, 6.0).expect("the hole should lead to more ground");
        assert_eq!(deeper.block, (x, height - 1, z));

        let target = (
            deeper.block.0 + deeper.normal.0,
            deeper.block.1 + deeper.normal.1,
            deeper.block.2 + deeper.normal.2,
        );
        assert!(world.set_block(target.0, target.1, target.2, Block::Stone));
        assert_eq!(world.block_at(target.0, target.1, target.2), Block::Stone);
        assert_eq!(
            raycast(&world, eye, down, 6.0).map(|h| h.block),
            Some(target)
        );
    }
}
