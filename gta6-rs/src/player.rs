//! The player character, third-person camera, the drivable car and its arcade
//! physics, plus entering/exiting the car (F).
//!
//! Interface contract for the player/cars worker:
//! - keep `PlayerPlugin` public with this name;
//! - spawn the only game camera here;
//! - the on-foot character carries `core::Player`; the drivable car carries
//!   `core::PlayerCar` and `core::Vehicle`;
//! - set `core::Driving.vehicle` when entering/exiting;
//! - the car must not pass through `core::Obstacles`;
//! - never edit other modules' files, `core.rs`, `main.rs` or `Cargo.toml`.
//!
//! Controls: WASD walks (camera relative, Shift sprints), F enters/exits the
//! car, WASD drives it and Space is the handbrake.
//!
//! Conventions used here (matching `core`):
//! - a heading `yaw` points along `(sin yaw, 0, cos yaw)`;
//! - "right" of that heading (the direction that appears on the right of a
//!   chase camera parked behind the target) is `(-cos yaw, 0, sin yaw)`.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use bevy::prelude::*;

use crate::core::*;

// ---------------------------------------------------------------------------
// Tunables (metres, seconds, radians).
// ---------------------------------------------------------------------------

/// Walking speed (m/s).
const WALK_SPEED: f32 = 5.5;
/// Sprinting speed (m/s).
const RUN_SPEED: f32 = 9.5;
/// How quickly the character swings towards its heading (1/s).
const PLAYER_TURN_RATE: f32 = 11.0;
/// Collision radius of the character (m).
const PLAYER_RADIUS: f32 = 0.4;
/// Longest frame step physics is allowed to take (s).
const MAX_DT: f32 = 0.05;

/// Forward acceleration (m/s²).
const CAR_ACCEL: f32 = 14.0;
/// Braking deceleration (m/s²).
const CAR_BRAKE: f32 = 26.0;
/// Reverse acceleration (m/s²).
const CAR_REVERSE_ACCEL: f32 = 8.0;
/// Top forward speed (m/s, ~115 km/h).
const CAR_TOP_SPEED: f32 = 32.0;
/// Top reverse speed (m/s).
const CAR_TOP_REVERSE: f32 = 9.0;
/// Speed-proportional drag (1/s).
const CAR_DRAG: f32 = 0.35;
/// Rolling resistance while coasting (m/s²).
const CAR_ROLL_DECEL: f32 = 2.5;
/// Handbrake deceleration (m/s²).
const CAR_HANDBRAKE_DECEL: f32 = 34.0;
/// Steering yaw rate at full lock (rad/s).
const CAR_YAW_RATE: f32 = 1.5;
/// How fast the steering input reaches the wheel (1/s).
const CAR_STEER_RESPONSE: f32 = 5.0;
/// Car half length along its local Z (m).
const CAR_HALF_LEN: f32 = 2.1;
/// Car half width along its local X (m).
const CAR_HALF_WID: f32 = 0.95;

/// Camera distance behind the character on foot (m).
const FOOT_CAM_DIST: f32 = 8.0;
/// Camera height on foot (m).
const FOOT_CAM_HEIGHT: f32 = 3.6;
/// Camera distance behind the car (m).
const CAR_CAM_DIST: f32 = 9.5;
/// Camera height while driving (m).
const CAR_CAM_HEIGHT: f32 = 4.2;
/// The camera never drops below this height (m).
const CAM_MIN_Y: f32 = 0.8;
/// How quickly the camera swings behind the car (1/s).
const CAM_YAW_RATE: f32 = 3.0;
/// How quickly it swings behind the character on foot (1/s). Lower, because a
/// keyboard turn then arcs instead of spinning the view.
const FOOT_CAM_YAW_RATE: f32 = 1.6;
/// Radius probed around each boom sample to keep the camera out of walls (m).
const CAM_BOOM_PROBE: f32 = 0.6;
/// How many steps the boom is marched from the target towards the ideal pose.
const CAM_BOOM_STEPS: u32 = 12;
/// Shortest boom allowed, so the camera never sits inside the character (m).
const CAM_BOOM_MIN: f32 = 2.5;
/// How fast the boom pulls in when a wall is in the way (1/s).
const CAM_BOOM_SHRINK: f32 = 20.0;
/// How fast it eases back out once the way is clear (1/s).
const CAM_BOOM_GROW: f32 = 3.0;
/// Exponential look-target smoothing (1/s).
const CAM_LOOK_RATE: f32 = 10.0;

// ---------------------------------------------------------------------------
// Plugin.
// ---------------------------------------------------------------------------

pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Driving>()
            .init_resource::<Obstacles>()
            .init_resource::<CameraTarget>()
            .add_systems(Startup, setup_player)
            // Input -> movement/physics -> camera, in that order every frame.
            .add_systems(
                Update,
                (
                    toggle_vehicle,
                    move_on_foot,
                    drive_car,
                    swing_limbs,
                    bob_body,
                    steer_wheels,
                    camera_target,
                    chase_camera,
                )
                    .chain(),
            );
    }
}

// ---------------------------------------------------------------------------
// Components and resources owned by this module.
// ---------------------------------------------------------------------------

/// The walk cycle of the character: heading, stride phase and how much of the
/// stride the limbs currently show (0 = standing, 1 = full swing).
#[derive(Component)]
struct WalkCycle {
    phase: f32,
    blend: f32,
    yaw: f32,
}

/// A swinging limb pivot: rest rotation, swing amplitude and phase offset.
#[derive(Component)]
struct Limb {
    base: Quat,
    amplitude: f32,
    offset: f32,
}

/// The torso group that bobs up and down while walking.
#[derive(Component)]
struct BodyBob {
    rest_y: f32,
}

/// One of the car's wheels; the front pair also shows the steering input.
#[derive(Component)]
struct Wheel {
    front: bool,
}

/// State of the one chase camera. Spawned once, never respawned.
#[derive(Component)]
struct ChaseCam {
    /// Smoothed heading the camera is parked behind.
    yaw: f32,
    /// Smoothed point the camera looks at.
    look: Vec3,
    /// Smoothed length of the boom from the look origin back to the camera (m).
    boom: f32,
    /// False until the first pose has been applied.
    ready: bool,
    /// Whether the target was the car last frame (used to snap on a switch).
    was_driving: bool,
}

/// What the chase camera should follow this frame, filled by `camera_target`.
#[derive(Resource, Default)]
struct CameraTarget {
    position: Vec3,
    yaw: f32,
    distance: f32,
    height: f32,
    look_height: f32,
    /// How far ahead of the target to look (m, signed with the car's speed).
    lead: f32,
    driving: bool,
    valid: bool,
}

// ---------------------------------------------------------------------------
// Spawning.
// ---------------------------------------------------------------------------

fn setup_player(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    // Face north up the road: the camera then sits over the central
    // carriageway (never inside a block) and the car is in the opening shot.
    let player_yaw = PI;

    spawn_character(&mut commands, &mut meshes, &mut materials, player_yaw);
    spawn_car(&mut commands, &mut meshes, &mut materials);
    spawn_camera(&mut commands, player_yaw);
}

/// The on-foot character: a capsule torso, sphere head, cuboid limbs and shoes,
/// all children of a root that carries `core::Player` and its `Visibility`.
fn spawn_character(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    yaw: f32,
) -> Entity {
    let shirt = materials.add(StandardMaterial {
        base_color: Color::srgb(0.93, 0.94, 0.97),
        perceptual_roughness: 0.75,
        ..default()
    });
    let skin = materials.add(StandardMaterial {
        base_color: Color::srgb(0.86, 0.66, 0.52),
        perceptual_roughness: 0.6,
        ..default()
    });
    let denim = materials.add(StandardMaterial {
        base_color: Color::srgb(0.17, 0.24, 0.38),
        perceptual_roughness: 0.85,
        ..default()
    });
    let hair = materials.add(StandardMaterial {
        base_color: Color::srgb(0.11, 0.09, 0.08),
        perceptual_roughness: 0.5,
        ..default()
    });
    let shoe = materials.add(StandardMaterial {
        base_color: Color::srgb(0.10, 0.10, 0.12),
        perceptual_roughness: 0.7,
        ..default()
    });

    // Meshes are reused by both limbs of a pair.
    let torso_mesh = meshes.add(Capsule3d::new(0.24, 0.22));
    let head_mesh = meshes.add(Sphere::new(0.17).mesh().uv(16, 10));
    let hair_mesh = meshes.add(Sphere::new(0.175).mesh().uv(16, 10));
    let arm_mesh = meshes.add(Cuboid::new(0.15, 0.58, 0.17));
    let hand_mesh = meshes.add(Sphere::new(0.085).mesh().uv(10, 6));
    let leg_mesh = meshes.add(Cuboid::new(0.19, 0.82, 0.22));
    let shoe_mesh = meshes.add(Cuboid::new(0.20, 0.12, 0.32));

    commands
        .spawn((
            Player,
            WalkCycle {
                phase: 0.0,
                blend: 0.0,
                yaw,
            },
            Transform::from_translation(PLAYER_SPAWN).with_rotation(Quat::from_rotation_y(yaw)),
            // Carried on the root so the whole character can be hidden in one go.
            Visibility::default(),
        ))
        .with_children(|root| {
            // Torso group: chest, head and arms bob together.
            root.spawn((BodyBob { rest_y: 0.0 }, Transform::default(), Visibility::default()))
                .with_children(|body| {
                    body.spawn((
                        Mesh3d(torso_mesh),
                        MeshMaterial3d(shirt.clone()),
                        Transform::from_xyz(0.0, 1.17, 0.0),
                    ));
                    body.spawn((
                        Mesh3d(head_mesh),
                        MeshMaterial3d(skin.clone()),
                        Transform::from_xyz(0.0, 1.69, 0.0),
                    ));
                    // Hair cap: a slightly larger sphere squashed onto the skull.
                    body.spawn((
                        Mesh3d(hair_mesh),
                        MeshMaterial3d(hair),
                        Transform::from_xyz(0.0, 1.73, -0.01)
                            .with_scale(Vec3::new(1.0, 0.72, 1.02)),
                    ));

                    for side in [-1.0_f32, 1.0] {
                        body.spawn((
                            Transform::from_xyz(0.30 * side, 1.45, 0.0),
                            Visibility::default(),
                            Limb {
                                base: Quat::IDENTITY,
                                amplitude: 0.55,
                                // Arms swing against the leg on the same side.
                                offset: if side < 0.0 { PI } else { 0.0 },
                            },
                        ))
                        .with_children(|arm| {
                            arm.spawn((
                                Mesh3d(arm_mesh.clone()),
                                MeshMaterial3d(shirt.clone()),
                                Transform::from_xyz(0.0, -0.30, 0.0),
                            ));
                            arm.spawn((
                                Mesh3d(hand_mesh.clone()),
                                MeshMaterial3d(skin.clone()),
                                Transform::from_xyz(0.0, -0.62, 0.0),
                            ));
                        });
                    }
                });

            // Legs hang straight from the hips.
            for side in [-1.0_f32, 1.0] {
                root.spawn((
                    Transform::from_xyz(0.14 * side, 0.86, 0.0),
                    Visibility::default(),
                    Limb {
                        base: Quat::IDENTITY,
                        amplitude: 0.7,
                        offset: if side < 0.0 { 0.0 } else { PI },
                    },
                ))
                .with_children(|leg| {
                    leg.spawn((
                        Mesh3d(leg_mesh.clone()),
                        MeshMaterial3d(denim.clone()),
                        Transform::from_xyz(0.0, -0.41, 0.0),
                    ));
                    leg.spawn((
                        Mesh3d(shoe_mesh.clone()),
                        MeshMaterial3d(shoe.clone()),
                        Transform::from_xyz(0.0, -0.79, 0.05),
                    ));
                });
            }
        })
        .id()
}

/// The hero car: a hot pink Vice City coupé, 4.2 m long and 1.9 m wide, facing
/// +Z (yaw 0). Its root carries `core::PlayerCar` and the `core::Vehicle` state.
fn spawn_car(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) -> Entity {
    let paint = materials.add(StandardMaterial {
        base_color: Color::srgb(0.95, 0.22, 0.55),
        metallic: 0.55,
        perceptual_roughness: 0.28,
        ..default()
    });
    let glass = materials.add(StandardMaterial {
        base_color: Color::srgb(0.06, 0.10, 0.16),
        metallic: 0.2,
        perceptual_roughness: 0.08,
        ..default()
    });
    let trim = materials.add(StandardMaterial {
        base_color: Color::srgb(0.12, 0.12, 0.14),
        metallic: 0.7,
        perceptual_roughness: 0.45,
        ..default()
    });
    let tyre = materials.add(StandardMaterial {
        base_color: Color::srgb(0.05, 0.05, 0.06),
        perceptual_roughness: 0.95,
        ..default()
    });
    let headlight = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.97, 0.85),
        emissive: LinearRgba::rgb(6.0, 5.4, 3.6),
        ..default()
    });
    let taillight = materials.add(StandardMaterial {
        base_color: Color::srgb(0.9, 0.08, 0.08),
        emissive: LinearRgba::rgb(4.5, 0.2, 0.25),
        ..default()
    });

    let body_mesh = meshes.add(Cuboid::new(1.9, 0.56, 4.2));
    let skirt_mesh = meshes.add(Cuboid::new(1.84, 0.26, 3.9));
    let cabin_mesh = meshes.add(Cuboid::new(1.56, 0.46, 1.95));
    let roof_mesh = meshes.add(Cuboid::new(1.46, 0.10, 1.55));
    let bumper_mesh = meshes.add(Cuboid::new(1.92, 0.18, 0.22));
    let wheel_mesh = meshes.add(Cylinder::new(0.36, 0.26));
    let headlight_mesh = meshes.add(Cuboid::new(0.36, 0.13, 0.08));
    let taillight_mesh = meshes.add(Cuboid::new(0.30, 0.12, 0.08));

    commands
        .spawn((
            PlayerCar,
            Vehicle::default(),
            Transform::from_translation(HERO_CAR_SPAWN),
            Visibility::default(),
        ))
        .with_children(|car| {
            car.spawn((
                Mesh3d(body_mesh),
                MeshMaterial3d(paint.clone()),
                Transform::from_xyz(0.0, 0.74, 0.0),
            ));
            car.spawn((
                Mesh3d(cabin_mesh),
                MeshMaterial3d(glass),
                Transform::from_xyz(0.0, 1.15, -0.25),
            ));
            car.spawn((
                Mesh3d(roof_mesh),
                MeshMaterial3d(paint),
                Transform::from_xyz(0.0, 1.40, -0.30),
            ));
            // Rocker panel and bumpers.
            car.spawn((
                Mesh3d(skirt_mesh),
                MeshMaterial3d(trim.clone()),
                Transform::from_xyz(0.0, 0.50, 0.0),
            ));
            for z in [2.05_f32, -2.05] {
                car.spawn((
                    Mesh3d(bumper_mesh.clone()),
                    MeshMaterial3d(trim.clone()),
                    Transform::from_xyz(0.0, 0.52, z),
                ));
            }
            // Wheels: cylinders rotated so their axis runs along X.
            for (x, z, front) in [
                (-0.92_f32, 1.35_f32, true),
                (0.92, 1.35, true),
                (-0.92, -1.35, false),
                (0.92, -1.35, false),
            ] {
                car.spawn((
                    Mesh3d(wheel_mesh.clone()),
                    MeshMaterial3d(tyre.clone()),
                    Transform::from_xyz(x, 0.36, z).with_rotation(Quat::from_rotation_z(FRAC_PI_2)),
                    Wheel { front },
                ));
            }
            // Headlights on the +Z nose, taillights on the -Z tail.
            for x in [-0.60_f32, 0.60] {
                car.spawn((
                    Mesh3d(headlight_mesh.clone()),
                    MeshMaterial3d(headlight.clone()),
                    Transform::from_xyz(x, 0.82, 2.06),
                ));
            }
            for x in [-0.62_f32, 0.62] {
                car.spawn((
                    Mesh3d(taillight_mesh.clone()),
                    MeshMaterial3d(taillight.clone()),
                    Transform::from_xyz(x, 0.86, -2.06),
                ));
            }
        })
        .id()
}

/// The game's only camera, parked behind the character on the first frame.
fn spawn_camera(commands: &mut Commands, yaw: f32) {
    let position = chase_pose(PLAYER_SPAWN, yaw, FOOT_CAM_DIST, FOOT_CAM_HEIGHT);
    let forward = Vec3::new(yaw.sin(), 0.0, yaw.cos());
    let look = PLAYER_SPAWN + Vec3::Y * 1.35 + forward * 1.2;

    commands.spawn((
        Camera3d::default(),
        Projection::Perspective(PerspectiveProjection {
            fov: 1.05,
            near: 0.1,
            far: 1600.0,
            ..default()
        }),
        Transform::from_translation(position).with_rotation(look_rotation(position, look)),
        ChaseCam {
            yaw,
            look,
            boom: FOOT_CAM_DIST,
            // False, so the first frame snaps the boom to whatever is clear.
            ready: false,
            was_driving: false,
        },
    ));
}

// ---------------------------------------------------------------------------
// Enter / exit (F).
// ---------------------------------------------------------------------------

fn toggle_vehicle(
    keys: Res<ButtonInput<KeyCode>>,
    mut driving: ResMut<Driving>,
    obstacles: Res<Obstacles>,
    mut vehicles: ParamSet<(
        Query<(&mut Transform, &mut Visibility, &mut WalkCycle), With<Player>>,
        Query<(Entity, &Transform, &mut Vehicle), With<PlayerCar>>,
    )>,
) {
    // `just_pressed` fires once per key press, so a frame cannot toggle twice.
    if !keys.just_pressed(KeyCode::KeyF) {
        return;
    }

    let player_pos = match vehicles.p0().single() {
        Ok((transform, _, _)) => transform.translation,
        Err(_) => return,
    };

    let car = {
        let cars = vehicles.p1();
        match cars.single() {
            Ok((entity, transform, vehicle)) => Some((entity, transform.translation, vehicle.yaw)),
            Err(_) => None,
        }
    };
    let Some((car_entity, car_pos, car_yaw)) = car else {
        return;
    };

    if driving.is_driving() {
        // Step out beside the car, on its right if there is room there.
        let spot = exit_position(car_pos, car_yaw, &obstacles);
        if let Ok((mut transform, mut visibility, mut walk)) = vehicles.p0().single_mut() {
            transform.translation = spot;
            transform.rotation = Quat::from_rotation_y(car_yaw);
            *visibility = Visibility::Visible;
            walk.yaw = car_yaw;
            walk.phase = 0.0;
            walk.blend = 0.0;
        }
        if let Ok((_, _, mut vehicle)) = vehicles.p1().single_mut() {
            vehicle.speed = 0.0;
            vehicle.steer = 0.0;
        }
        driving.vehicle = None;
    } else {
        // Measure the gap to the car's body so standing at arm's length counts.
        let gap = car_body_gap(
            Vec2::new(player_pos.x, player_pos.z),
            Vec2::new(car_pos.x, car_pos.z),
            car_yaw,
        );
        if gap >= ENTER_RADIUS {
            return;
        }
        if let Ok((_, _, mut vehicle)) = vehicles.p1().single_mut() {
            vehicle.speed = 0.0;
            vehicle.steer = 0.0;
        }
        if let Ok((_, mut visibility, _)) = vehicles.p0().single_mut() {
            *visibility = Visibility::Hidden;
        }
        driving.vehicle = Some(car_entity);
    }
}

// ---------------------------------------------------------------------------
// On foot.
// ---------------------------------------------------------------------------

fn move_on_foot(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    driving: Res<Driving>,
    obstacles: Res<Obstacles>,
    camera: Query<&ChaseCam>,
    mut players: Query<(&mut Transform, &mut WalkCycle), With<Player>>,
) {
    let dt = clamp_dt(time.delta_secs());
    let Ok((mut transform, mut walk)) = players.single_mut() else {
        return;
    };

    if driving.is_driving() {
        walk.blend = 0.0;
        return;
    }

    let mut input = Vec2::ZERO;
    if keys.pressed(KeyCode::KeyW) {
        input.y += 1.0;
    }
    if keys.pressed(KeyCode::KeyS) {
        input.y -= 1.0;
    }
    if keys.pressed(KeyCode::KeyA) {
        input.x -= 1.0;
    }
    if keys.pressed(KeyCode::KeyD) {
        input.x += 1.0;
    }

    let cam_yaw = camera.single().map(|cam| cam.yaw).unwrap_or(walk.yaw);
    let forward = Vec3::new(cam_yaw.sin(), 0.0, cam_yaw.cos());
    let right = Vec3::new(-cam_yaw.cos(), 0.0, cam_yaw.sin());
    let wish = forward * input.y + right * input.x;

    if wish.length_squared() > 1e-4 {
        let dir = wish.normalize();
        let sprinting = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
        let speed = if sprinting { RUN_SPEED } else { WALK_SPEED };

        walk.yaw = approach_angle(walk.yaw, yaw_of(dir), PLAYER_TURN_RATE, dt);
        transform.rotation = Quat::from_rotation_y(walk.yaw);

        let step = dir * (speed * dt);
        let from = Vec2::new(transform.translation.x, transform.translation.z);
        let resolved = resolve_foot_move(from, from + Vec2::new(step.x, step.z), &obstacles);
        transform.translation = Vec3::new(resolved.x, 0.0, resolved.y);

        walk.phase = (walk.phase + speed * 1.5 * dt) % TAU;
        walk.blend = approach(walk.blend, 1.0, 9.0, dt);
    } else {
        walk.blend = approach(walk.blend, 0.0, 9.0, dt);
    }
}

/// Swing the arms and legs with the walk cycle.
fn swing_limbs(players: Query<&WalkCycle, With<Player>>, mut limbs: Query<(&mut Transform, &Limb)>) {
    let Ok(walk) = players.single() else {
        return;
    };
    let blend = walk.blend.clamp(0.0, 1.0);
    for (mut transform, limb) in &mut limbs {
        let swing = (walk.phase + limb.offset).sin() * limb.amplitude * blend;
        transform.rotation = limb.base * Quat::from_rotation_x(swing);
    }
}

/// Bob the torso group up on every stride.
fn bob_body(players: Query<&WalkCycle, With<Player>>, mut bodies: Query<(&mut Transform, &BodyBob)>) {
    let Ok(walk) = players.single() else {
        return;
    };
    let lift = (walk.phase * 2.0).sin().abs() * 0.045 * walk.blend.clamp(0.0, 1.0);
    for (mut transform, bob) in &mut bodies {
        transform.translation.y = bob.rest_y + lift;
    }
}

// ---------------------------------------------------------------------------
// Driving.
// ---------------------------------------------------------------------------

fn drive_car(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    driving: Res<Driving>,
    obstacles: Res<Obstacles>,
    mut cars: Query<(&mut Transform, &mut Vehicle), With<PlayerCar>>,
) {
    let Some(entity) = driving.vehicle else {
        return;
    };
    let Ok((mut transform, mut vehicle)) = cars.get_mut(entity) else {
        return;
    };
    let dt = clamp_dt(time.delta_secs());

    // A bad frame must never poison the car's state.
    if !vehicle.speed.is_finite() {
        vehicle.speed = 0.0;
    }
    if !vehicle.yaw.is_finite() {
        vehicle.yaw = 0.0;
    }
    if !vehicle.steer.is_finite() {
        vehicle.steer = 0.0;
    }

    let throttle = (keys.pressed(KeyCode::KeyW) as i32 - keys.pressed(KeyCode::KeyS) as i32) as f32;
    let steer_input =
        (keys.pressed(KeyCode::KeyD) as i32 - keys.pressed(KeyCode::KeyA) as i32) as f32;
    let handbrake = keys.pressed(KeyCode::Space);

    // Steering input eases in and out instead of snapping to full lock.
    vehicle.steer = move_towards(vehicle.steer, steer_input, CAR_STEER_RESPONSE * dt);

    // Longitudinal: W drives forward, S brakes and then reverses.
    if throttle > 0.0 {
        if vehicle.speed < -0.1 {
            vehicle.speed = (vehicle.speed + CAR_BRAKE * dt).min(0.0);
        } else {
            vehicle.speed = (vehicle.speed + CAR_ACCEL * dt).min(CAR_TOP_SPEED);
        }
    } else if throttle < 0.0 {
        if vehicle.speed > 0.1 {
            vehicle.speed = (vehicle.speed - CAR_BRAKE * dt).max(0.0);
        } else {
            vehicle.speed = (vehicle.speed - CAR_REVERSE_ACCEL * dt).max(-CAR_TOP_REVERSE);
        }
    } else {
        vehicle.speed = move_towards(vehicle.speed, 0.0, CAR_ROLL_DECEL * dt);
    }
    vehicle.speed -= vehicle.speed * CAR_DRAG * dt;

    if handbrake {
        vehicle.speed = move_towards(vehicle.speed, 0.0, CAR_HANDBRAKE_DECEL * dt);
    }
    vehicle.speed = vehicle.speed.clamp(-CAR_TOP_REVERSE, CAR_TOP_SPEED);

    // Steering: yaw rate scales with speed, dies out at a standstill and is
    // damped a little at top speed. Positive steer is to the right, which is a
    // decreasing yaw (heading rotates from +Z towards -X), hence the sign.
    let speed_abs = vehicle.speed.abs();
    let grip = (speed_abs / 6.0).clamp(0.0, 1.0);
    let high_speed_damp = 1.0 - 0.35 * (speed_abs / CAR_TOP_SPEED).clamp(0.0, 1.0);
    let travel = if vehicle.speed >= 0.0 { 1.0 } else { -1.0 };
    let yaw_rate = -CAR_YAW_RATE * vehicle.steer * grip * high_speed_damp * travel;

    let previous_pos = transform.translation;
    let previous_yaw = vehicle.yaw;

    if yaw_rate != 0.0 && dt > 0.0 {
        let candidate = wrap_angle(vehicle.yaw + yaw_rate * dt);
        if car_pose_clear(previous_pos, candidate, &obstacles) {
            vehicle.yaw = candidate;
        }
    }

    let forward = Vec3::new(vehicle.yaw.sin(), 0.0, vehicle.yaw.cos());
    let candidate = previous_pos + forward * (vehicle.speed * dt);
    if car_pose_clear(candidate, vehicle.yaw, &obstacles) {
        transform.translation = Vec3::new(candidate.x, 0.0, candidate.z);
    } else {
        // Hit a building, the sea or the edge of the world: stay put and bounce.
        transform.translation = Vec3::new(previous_pos.x, 0.0, previous_pos.z);
        vehicle.yaw = previous_yaw;
        vehicle.speed *= -0.2;
    }

    if !transform.translation.is_finite() {
        transform.translation = Vec3::new(HERO_CAR_SPAWN.x, 0.0, HERO_CAR_SPAWN.z);
        vehicle.speed = 0.0;
    }
    transform.rotation = Quat::from_rotation_y(vehicle.yaw);
}

/// Point the front wheels where the driver is steering.
fn steer_wheels(
    driving: Res<Driving>,
    cars: Query<&Vehicle, With<PlayerCar>>,
    mut wheels: Query<(&mut Transform, &Wheel)>,
) {
    let steer = driving
        .vehicle
        .and_then(|entity| cars.get(entity).ok())
        .map(|vehicle| vehicle.steer)
        .unwrap_or(0.0);
    let base = Quat::from_rotation_z(FRAC_PI_2);
    for (mut transform, wheel) in &mut wheels {
        transform.rotation = if wheel.front {
            Quat::from_rotation_y(-steer * 0.5) * base
        } else {
            base
        };
    }
}

// ---------------------------------------------------------------------------
// Chase camera.
// ---------------------------------------------------------------------------

/// Decide what the camera should look at and where it should sit.
fn camera_target(
    driving: Res<Driving>,
    mut target: ResMut<CameraTarget>,
    cars: Query<(&Transform, &Vehicle), With<PlayerCar>>,
    players: Query<(&Transform, &WalkCycle), With<Player>>,
) {
    if let Some(entity) = driving.vehicle {
        if let Ok((transform, vehicle)) = cars.get(entity) {
            target.position = Vec3::new(transform.translation.x, 0.0, transform.translation.z);
            target.yaw = if vehicle.yaw.is_finite() { vehicle.yaw } else { 0.0 };
            target.distance = CAR_CAM_DIST;
            target.height = CAR_CAM_HEIGHT;
            target.look_height = 1.5;
            // Look further ahead the faster the car goes (backwards in reverse).
            target.lead = (vehicle.speed * 0.12).clamp(-2.5, 4.0);
            target.driving = true;
            target.valid = true;
            return;
        }
    }
    if let Ok((transform, walk)) = players.single() {
        target.position = Vec3::new(transform.translation.x, 0.0, transform.translation.z);
        target.yaw = walk.yaw;
        target.distance = FOOT_CAM_DIST;
        target.height = FOOT_CAM_HEIGHT;
        target.look_height = 1.35;
        target.lead = 1.2;
        target.driving = false;
        target.valid = true;
        return;
    }
    target.valid = false;
}

/// Smoothly park the camera behind whatever `camera_target` chose.
fn chase_camera(
    time: Res<Time>,
    target: Res<CameraTarget>,
    obstacles: Res<Obstacles>,
    mut cams: Query<(&mut Transform, &mut ChaseCam)>,
) {
    if !target.valid {
        return;
    }
    let dt = clamp_dt(time.delta_secs());
    let Ok((mut transform, mut cam)) = cams.single_mut() else {
        return;
    };

    let was_ready = cam.ready;
    let switched = cam.was_driving != target.driving;
    if switched {
        // Entering or leaving the car: swing behind the new target at once.
        cam.was_driving = target.driving;
        cam.yaw = target.yaw;
    } else {
        // On foot the walking direction is derived from the camera, so only
        // swing behind headings that point away from it; otherwise pressing S
        // (or strafing) would chase the camera round in a circle.
        let alignment = wrap_angle(target.yaw - cam.yaw);
        let rate = camera_follow_rate(alignment, target.driving);
        cam.yaw = approach_angle(cam.yaw, target.yaw, rate, dt);
    }
    let forward = Vec3::new(cam.yaw.sin(), 0.0, cam.yaw.cos());

    // Ideal boom: from the point above the target back and up to the chase spot.
    let look_origin = target.position + Vec3::Y * target.look_height;
    let ideal = chase_pose(target.position, cam.yaw, target.distance, target.height);
    let ideal = Vec3::new(ideal.x, ideal.y.max(CAM_MIN_Y), ideal.z);
    if !ideal.is_finite() {
        return;
    }

    // Pull the boom in when a building would swallow the camera: shrinking is
    // quick so the camera never trails through a wall, growing is slow so it
    // does not pop back and forth along a kerb.
    let clear = clear_boom_length(look_origin, ideal, &obstacles);
    if !was_ready || switched {
        cam.boom = clear;
    } else {
        let rate = if clear < cam.boom {
            CAM_BOOM_SHRINK
        } else {
            CAM_BOOM_GROW
        };
        cam.boom = approach(cam.boom, clear, rate, dt);
    }

    let boom_dir = (ideal - look_origin).normalize_or_zero();
    let position = look_origin + boom_dir * cam.boom;
    transform.translation = Vec3::new(position.x, position.y.max(CAM_MIN_Y), position.z);
    if !transform.translation.is_finite() {
        return;
    }

    let look_desired = look_origin + forward * target.lead;
    if was_ready {
        let blend = 1.0 - (-CAM_LOOK_RATE * dt).exp();
        cam.look = cam.look.lerp(look_desired, blend);
    } else {
        cam.look = look_desired;
    }
    cam.ready = true;

    transform.rotation = look_rotation(transform.translation, cam.look);
}

// ---------------------------------------------------------------------------
// Pure helpers (unit tested below).
// ---------------------------------------------------------------------------

/// Clamp a frame step so physics never explodes on a hitch or a NaN.
fn clamp_dt(dt: f32) -> f32 {
    if dt.is_finite() {
        dt.clamp(0.0, MAX_DT)
    } else {
        0.0
    }
}

/// Wrap an angle into `[-PI, PI]`.
fn wrap_angle(angle: f32) -> f32 {
    (angle + PI).rem_euclid(TAU) - PI
}

/// Move an angle towards another one the short way round, framerate independent.
fn approach_angle(current: f32, target: f32, rate: f32, dt: f32) -> f32 {
    let difference = wrap_angle(target - current);
    wrap_angle(current + difference * (1.0 - (-rate * dt).exp()))
}

/// Exponential approach of a scalar towards a target.
fn approach(current: f32, target: f32, rate: f32, dt: f32) -> f32 {
    current + (target - current) * (1.0 - (-rate * dt).exp())
}

/// Move a scalar towards a target by at most `max_delta`.
fn move_towards(current: f32, target: f32, max_delta: f32) -> f32 {
    let difference = target - current;
    if difference.abs() <= max_delta.max(0.0) {
        target
    } else {
        current + difference.signum() * max_delta.max(0.0)
    }
}

/// Heading of a horizontal direction.
fn yaw_of(direction: Vec3) -> f32 {
    direction.x.atan2(direction.z)
}

/// Rotation for a camera at `from` looking at `to` (cameras look along -Z).
fn look_rotation(from: Vec3, to: Vec3) -> Quat {
    let direction = (to - from).normalize_or_zero();
    if direction.length_squared() < 1e-6 {
        return Quat::IDENTITY;
    }
    let yaw = (-direction.x).atan2(-direction.z);
    let pitch = direction.y.clamp(-1.0, 1.0).asin();
    Quat::from_euler(EulerRot::YXZ, yaw, pitch, 0.0)
}

/// Where a chase camera parks behind a target with the given heading.
fn chase_pose(target: Vec3, yaw: f32, distance: f32, height: f32) -> Vec3 {
    let forward = Vec3::new(yaw.sin(), 0.0, yaw.cos());
    target - forward * distance + Vec3::Y * height
}

/// How fast the camera should swing behind a heading `diff` radians away. The
/// car steers itself, so its camera always follows; on foot the camera only
/// chases headings that point away from it (see `chase_camera`).
fn camera_follow_rate(diff: f32, driving: bool) -> f32 {
    if driving {
        CAM_YAW_RATE
    } else {
        FOOT_CAM_YAW_RATE * wrap_angle(diff).cos().max(0.0)
    }
}

/// Longest camera boom from `look_origin` towards `ideal` that stays out of the
/// buildings. The segment is marched in `CAM_BOOM_STEPS` steps and the boom
/// stops one step short of the first blocked sample, never below
/// `CAM_BOOM_MIN`.
fn clear_boom_length(look_origin: Vec3, ideal: Vec3, obstacles: &Obstacles) -> f32 {
    let boom = ideal - look_origin;
    let raw_len = boom.length();
    if raw_len < 1e-3 {
        return CAM_BOOM_MIN;
    }
    let from = Vec2::new(look_origin.x, look_origin.z);
    let flat = Vec2::new(boom.x, boom.z);
    let step = 1.0 / CAM_BOOM_STEPS as f32;
    let mut fraction = 1.0;
    for index in 1..=CAM_BOOM_STEPS {
        let sample = from + flat * (index as f32 * step);
        if obstacles.blocked(sample, CAM_BOOM_PROBE) {
            fraction = (index as f32 * step - step).max(0.0);
            break;
        }
    }
    (raw_len * fraction).max(CAM_BOOM_MIN)
}

/// Can a circle of the character's radius stand at `p` (x = world X, y = world
/// Z)? Buildings, the sea and the map edge all say no.
fn foot_clear(p: Vec2, obstacles: &Obstacles) -> bool {
    p.y < WATER_START_Z - 2.0
        && p.x.abs() < MAP_EXTENT - 5.0
        && p.y.abs() < MAP_EXTENT - 5.0
        && !obstacles.blocked(p, PLAYER_RADIUS)
}

/// Try to step from `from` to `to`, sliding along whatever is in the way.
fn resolve_foot_move(from: Vec2, to: Vec2, obstacles: &Obstacles) -> Vec2 {
    if foot_clear(to, obstacles) {
        return to;
    }
    let slide_x = Vec2::new(to.x, from.y);
    if foot_clear(slide_x, obstacles) {
        return slide_x;
    }
    let slide_z = Vec2::new(from.x, to.y);
    if foot_clear(slide_z, obstacles) {
        return slide_z;
    }
    from
}

/// Can the car sit at `pos` with heading `yaw`? Tests the four body corners
/// against the buildings, the water line and the map edge.
fn car_pose_clear(pos: Vec3, yaw: f32, obstacles: &Obstacles) -> bool {
    let (sin, cos) = yaw.sin_cos();
    let samples = [
        // Corners.
        Vec2::new(CAR_HALF_WID, CAR_HALF_LEN),
        Vec2::new(-CAR_HALF_WID, CAR_HALF_LEN),
        Vec2::new(CAR_HALF_WID, -CAR_HALF_LEN),
        Vec2::new(-CAR_HALF_WID, -CAR_HALF_LEN),
        // Edge midpoints, so a building corner cannot poke into a flank.
        Vec2::new(0.0, CAR_HALF_LEN),
        Vec2::new(0.0, -CAR_HALF_LEN),
        Vec2::new(CAR_HALF_WID, 0.0),
        Vec2::new(-CAR_HALF_WID, 0.0),
    ];
    for sample in samples {
        // Rotate the local sample into the world (x' = x cos + z sin).
        let x = pos.x + sample.x * cos + sample.y * sin;
        let z = pos.z - sample.x * sin + sample.y * cos;
        if z > WATER_START_Z - 1.0 {
            return false;
        }
        if x.abs() > MAP_EXTENT - 5.0 || z.abs() > MAP_EXTENT - 5.0 {
            return false;
        }
        if obstacles.blocked(Vec2::new(x, z), 0.2) {
            return false;
        }
    }
    true
}

/// Distance from a point to the outside of the car's body on the XZ plane.
fn car_body_gap(player: Vec2, car: Vec2, yaw: f32) -> f32 {
    let (sin, cos) = yaw.sin_cos();
    let offset = player - car;
    // World -> car local space (inverse of the corner rotation above).
    let local = Vec2::new(offset.x * cos - offset.y * sin, offset.x * sin + offset.y * cos);
    let clamped = local.clamp(
        Vec2::new(-CAR_HALF_WID, -CAR_HALF_LEN),
        Vec2::new(CAR_HALF_WID, CAR_HALF_LEN),
    );
    local.distance(clamped)
}

/// Where the character steps out: its right, then left, behind, ahead, and the
/// car's own position as a last resort.
fn exit_position(car: Vec3, yaw: f32, obstacles: &Obstacles) -> Vec3 {
    let forward = Vec3::new(yaw.sin(), 0.0, yaw.cos());
    let right = Vec3::new(-yaw.cos(), 0.0, yaw.sin());
    let candidates = [
        car + right * 3.0,
        car - right * 3.0,
        car - forward * 3.4,
        car + forward * 3.4,
    ];
    for candidate in candidates {
        if foot_clear(Vec2::new(candidate.x, candidate.z), obstacles) {
            return Vec3::new(candidate.x, 0.0, candidate.z);
        }
    }
    Vec3::new(car.x, 0.0, car.z)
}

// ---------------------------------------------------------------------------
// Tests.
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn angle_helpers_take_the_short_way() {
        assert!(wrap_angle(0.0).abs() < 1e-6);
        assert!((wrap_angle(1.5 * PI) + 0.5 * PI).abs() < 1e-5);
        assert!((wrap_angle(-1.5 * PI) - 0.5 * PI).abs() < 1e-5);
        assert!((wrap_angle(TAU + 0.5) - 0.5).abs() < 1e-5);

        // Closing in on the equivalent -PI/2 must not go the long way round.
        let reached = approach_angle(0.0, 1.5 * PI, 1000.0, 1.0);
        assert!((reached + 0.5 * PI).abs() < 1e-3);
    }

    #[test]
    fn scalar_helpers_clamp_and_approach() {
        assert_eq!(move_towards(0.0, 10.0, 3.0), 3.0);
        assert_eq!(move_towards(10.0, 0.0, 3.0), 7.0);
        assert_eq!(move_towards(1.0, 2.0, 5.0), 2.0);
        assert_eq!(move_towards(-5.0, 5.0, 2.0), -3.0);

        assert!((approach(0.0, 1.0, 10.0, 1.0) - (1.0 - (-10.0_f32).exp())).abs() < 1e-5);
        assert_eq!(approach(0.5, 1.0, 10.0, 0.0), 0.5);
        assert_eq!(clamp_dt(f32::NAN), 0.0);
        assert_eq!(clamp_dt(5.0), MAX_DT);
    }

    #[test]
    fn car_pose_rejects_buildings_water_and_edges() {
        // A wall spanning z = 4..8 straight ahead of the car.
        let wall = Aabb2::new(Vec2::new(0.0, 6.0), Vec2::new(6.0, 2.0));
        let blocked = Obstacles(vec![wall]);
        let empty = Obstacles::default();
        assert!(car_pose_clear(Vec3::ZERO, 0.0, &blocked));
        // Nose at 2.0 + 2.1 = 4.1 reaches the wall.
        assert!(!car_pose_clear(Vec3::new(0.0, 0.0, 2.0), 0.0, &blocked));

        assert!(!car_pose_clear(
            Vec3::new(0.0, 0.0, WATER_START_Z),
            0.0,
            &empty
        ));
        assert!(!car_pose_clear(
            Vec3::new(MAP_EXTENT, 0.0, 0.0),
            0.0,
            &empty
        ));
        // Turned 90 degrees the car is narrow: it fits where it did not before.
        assert!(car_pose_clear(
            Vec3::new(0.0, 0.0, 2.0),
            FRAC_PI_2,
            &blocked
        ));

        // A building corner poking in between two corners is caught by the
        // edge midpoints (the corners alone all clear it).
        let flank = Aabb2::new(Vec2::new(3.0, 0.0), Vec2::new(2.0, 1.0));
        assert!(!car_pose_clear(Vec3::ZERO, 0.0, &Obstacles(vec![flank])));
    }

    #[test]
    fn walking_blocks_slides_and_stops_at_the_sea() {
        let wall = Aabb2::new(Vec2::ZERO, Vec2::splat(2.0));
        let obstacles = Obstacles(vec![wall]);
        let empty = Obstacles::default();
        assert!(!foot_clear(Vec2::new(1.5, 0.0), &obstacles));
        assert!(foot_clear(Vec2::new(4.0, 0.0), &obstacles));
        assert!(!foot_clear(Vec2::new(0.0, WATER_START_Z), &empty));
        assert!(!foot_clear(Vec2::new(0.0, MAP_EXTENT), &empty));

        // Walking diagonally into the wall keeps the sideways part of the step.
        let from = Vec2::new(0.0, 3.0);
        let to = Vec2::new(1.5, 1.5);
        assert_eq!(resolve_foot_move(from, to, &obstacles), Vec2::new(1.5, 3.0));
        // Fully boxed in: stay where we are.
        let boxed = Obstacles(vec![Aabb2::new(Vec2::ZERO, Vec2::new(10.0, 1.0))]);
        assert_eq!(
            resolve_foot_move(Vec2::new(0.0, 0.0), Vec2::new(1.0, 0.0), &boxed),
            Vec2::new(0.0, 0.0)
        );
    }

    #[test]
    fn entering_and_leaving_the_car() {
        // The shipped spawns are 5.8 m apart centre to centre, but only ~3.5 m
        // from the car's body, so F works from where the game starts.
        let gap = car_body_gap(Vec2::new(3.0, 5.0), Vec2::ZERO, 0.0);
        assert!(gap < ENTER_RADIUS);
        assert!((gap - 3.551).abs() < 1e-2);
        assert!(car_body_gap(Vec2::new(0.0, 20.0), Vec2::ZERO, 0.0) >= ENTER_RADIUS);

        // Step out on the right when there is room...
        let right = exit_position(Vec3::ZERO, 0.0, &Obstacles::default());
        assert!((right.x + 3.0).abs() < 1e-5 && right.z.abs() < 1e-5);
        // ...and on the other side when the right is blocked.
        let blocked = Obstacles(vec![Aabb2::new(Vec2::new(-3.0, 0.0), Vec2::splat(1.0))]);
        let left = exit_position(Vec3::ZERO, 0.0, &blocked);
        assert!((left.x - 3.0).abs() < 1e-5 && left.z.abs() < 1e-5);
    }

    #[test]
    fn camera_parks_behind_and_looks_at_the_target() {
        let target = Vec3::new(1.0, 0.0, 2.0);
        let behind = chase_pose(target, 0.0, 8.0, 3.6);
        assert!((behind - Vec3::new(1.0, 3.6, -6.0)).length() < 1e-5);

        let look = target + Vec3::Y * 1.35;
        let from = Vec3::new(1.0, 3.6, -6.0);
        let forward = look_rotation(from, look) * Vec3::NEG_Z;
        let wanted = (look - from).normalize();
        assert!(forward.distance(wanted) < 1e-5);
        assert!(forward.y < 0.0, "the camera looks slightly downwards");

        // Walking towards the camera must not turn the camera round with it.
        assert!((camera_follow_rate(0.0, false) - FOOT_CAM_YAW_RATE).abs() < 1e-6);
        assert!(camera_follow_rate(PI, false).abs() < 1e-6);
        assert!(camera_follow_rate(0.5 * PI, false).abs() < 1e-6);
        // The car always gets the full follow rate, even after a U-turn.
        assert!((camera_follow_rate(PI, true) - CAM_YAW_RATE).abs() < 1e-6);
    }

    #[test]
    fn boom_shrinks_against_buildings() {
        let look = Vec3::new(0.0, 1.35, 0.0);
        let ideal = Vec3::new(0.0, 4.2, -30.0);
        let full = (ideal - look).length();
        // An empty street gives the camera the whole boom.
        assert!((clear_boom_length(look, ideal, &Obstacles::default()) - full).abs() < 1e-3);

        // A wall at z = -10..-14 stops the boom one march step short of it.
        let wall = Obstacles(vec![Aabb2::new(
            Vec2::new(0.0, -12.0),
            Vec2::new(10.0, 2.0),
        )]);
        let shortened = clear_boom_length(look, ideal, &wall);
        assert!((shortened - full * 0.25).abs() < 1e-2);
        assert!(shortened < full);

        // A wall right behind the target leaves only the minimum boom.
        let close = Obstacles(vec![Aabb2::new(
            Vec2::new(0.0, -2.0),
            Vec2::new(10.0, 2.0),
        )]);
        assert!((clear_boom_length(look, ideal, &close) - CAM_BOOM_MIN).abs() < 1e-4);
    }
}
