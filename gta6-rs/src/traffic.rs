//! AI traffic on the road grid and the wanted level (offences + decay).
//!
//! Interface contract for the traffic/wanted worker:
//! - keep `TrafficPlugin` public with this name;
//! - traffic cars carry `core::TrafficCar` and drive along the road grid;
//! - the wanted level lives in `core::Wanted`; raise it when the player's car
//!   (core::PlayerCar) hits traffic, and decay it over time;
//! - never edit other modules' files, `core.rs`, `main.rs` or `Cargo.toml`.
//!
//! How it works
//! ------------
//! Every car drives a route of straight lane legs and quarter-circle turns
//! through the intersections of the `core::GRID` road network. A car always
//! keeps to the right-hand lane (`core::lane_offset`), so the only place two
//! routes cross is inside an intersection, where the turns are drawn as arcs
//! that stay within the road surface.
//!
//! A car looks for blockers in a narrow cone ahead of it (other traffic, the
//! player's car, and the character on foot) and brakes behind them. Two cars
//! that stop nose to nose at a crossroads would wait forever, so when both are
//! stalled and facing different ways the one with the higher entity index goes
//! first.
//!
//! Contact with the player's car is measured on the car bodies themselves (a
//! 1.9 x 4.2 box each), so a shunt always separates the two and stops the player
//! instead of letting one drive through the other. The wanted level only rises
//! when the player drove into the car; being nudged or scraping is not an
//! offence.

use bevy::prelude::*;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

use crate::core::*;

// ---------------------------------------------------------------------------
// Tunables
// ---------------------------------------------------------------------------

/// How many AI cars circulate.
const TRAFFIC_COUNT: usize = 14;
/// Spawn sites keep this far away from the player and their car (m).
const SPAWN_CLEARANCE: f32 = 25.0;
/// Minimum distance between two spawned traffic cars (m).
const SPAWN_GAP: f32 = 12.0;
/// Cruise speed range (m/s).
const CRUISE_MIN: f32 = 8.0;
const CRUISE_MAX: f32 = 13.0;
/// Speed a car aims for while negotiating an intersection (m/s).
const TURN_SPEED: f32 = 5.0;
/// Radius of the quarter circle a car takes through an intersection (m).
const TURN_RADIUS: f32 = 5.0;
/// A car picks its next direction once it is this close to a waypoint (m).
const DECIDE_DIST: f32 = 14.0;
/// Longitudinal acceleration and braking (m/s²).
const ACCEL: f32 = 6.0;
const BRAKE: f32 = 16.0;
/// Maximum yaw rate while lining up on a target point (rad/s).
const YAW_RATE: f32 = 2.6;
/// Cone used to look for a car ahead: range (m) and cosine of the half angle.
const LOOKAHEAD_RANGE: f32 = 10.0;
const LOOKAHEAD_COS: f32 = 0.5;
/// Centre-to-centre gap a car keeps from the car ahead (m).
const SAFE_GAP: f32 = 5.0;
/// Queue creep: after sitting still this long, close up to `CREEP_GAP` (m).
const CREEP_DELAY: f32 = 1.2;
const CREEP_GAP: f32 = 4.6;
const CREEP_SPEED: f32 = 0.7;
/// Car body half extents on the ground plane: (sideways, forward), from BODY_SIZE.
const BODY_HALF: Vec2 = Vec2::new(BODY_SIZE.x * 0.5, BODY_SIZE.z * 0.5);
/// Two bodies count as touching while both surface gaps are inside this (m).
const CONTACT_PAD: f32 = 0.3;
/// Separation left behind after pushing two overlapping bodies apart (m).
const PUSH_MARGIN: f32 = 0.05;
/// Player speed above which a contact counts as a shunt (m/s).
const SHOVE_SPEED: f32 = 1.0;
/// Player speed above which they are the aggressor and earn a star (m/s).
const IMPACT_SPEED: f32 = 4.0;
const HIT_COOLDOWN: f32 = 2.5;
const STUN_SECS: f32 = 1.5;
const KNOCK_SIDEWAYS: f32 = 2.5;
const KNOCK_RECOVER: f32 = 0.6;
const PLAYER_SPEED_CUT: f32 = 0.35;
/// A player car slower than this counts as parked rather than as a hazard (m/s).
const PARKED_SPEED: f32 = 0.8;
/// A parked car, or the character on foot, only holds up traffic from this narrow
/// cone (range in m, cosine of the half angle) so it cannot jam a crossroads.
const STILL_RANGE: f32 = 6.5;
const STILL_COS: f32 = 0.9;
/// Centre distance cars hold from the character on foot (m). It sits just inside
/// the cone's own cut-off, so a pedestrian beside a lane slows traffic down
/// instead of stopping it for good.
const PED_GAP: f32 = 3.0;
/// Longest step we integrate, so a stalled frame cannot fling cars about (s).
const MAX_STEP: f32 = 0.05;
/// How often a car carries straight on when it reaches an intersection.
const STRAIGHT_CHANCE: f32 = 0.6;
/// Fixed seed, so every session starts with the same traffic.
const SEED: u64 = 0x5EED_0BAD_C0FF_EE01;

// Car model, built from primitives (metres, model forward is +Z).
const BODY_SIZE: Vec3 = Vec3::new(1.9, 0.55, 4.2);
const BODY_Y: f32 = 0.62;
const CABIN_SIZE: Vec3 = Vec3::new(1.62, 0.5, 1.95);
const CABIN_Y: f32 = 1.13;
const CABIN_Z: f32 = -0.25;
const WHEEL_RADIUS: f32 = 0.34;
const WHEEL_WIDTH: f32 = 0.26;
const WHEEL_X: f32 = 0.88;
const WHEEL_Z: f32 = 1.32;

// ---------------------------------------------------------------------------
// Plugin
// ---------------------------------------------------------------------------

pub struct TrafficPlugin;

impl Plugin for TrafficPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Wanted>()
            .init_resource::<TrafficRng>()
            .add_systems(Startup, spawn_traffic)
            .add_systems(Update, (move_traffic, register_impacts, decay_wanted).chain());
    }
}

// ---------------------------------------------------------------------------
// Deterministic randomness
// ---------------------------------------------------------------------------

/// xorshift64 — small, fast and reproducible; no external crate needed.
#[derive(Debug, Clone)]
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(if seed == 0 { 1 } else { seed })
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    /// Uniform value in `0.0..1.0`.
    fn unit(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }

    /// Uniform value in `lo..hi`.
    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.unit()
    }

    /// Uniform value in `0..n` (0 when `n` is 0).
    fn below(&mut self, n: u32) -> u32 {
        if n == 0 {
            0
        } else {
            ((self.next_u64() >> 32) % n as u64) as u32
        }
    }
}

/// Random numbers used while driving, so turn choices are not a set pattern.
#[derive(Resource, Debug, Clone)]
struct TrafficRng(Rng);

impl Default for TrafficRng {
    fn default() -> Self {
        Self(Rng::new(SEED ^ 0xA5A5_5A5A_1234_9876))
    }
}

// ---------------------------------------------------------------------------
// Car state
// ---------------------------------------------------------------------------

/// A quarter circle through one intersection, from the incoming lane to the
/// outgoing one. Angles are measured on the XZ plane as `(cos, sin)`.
#[derive(Debug, Clone, Copy)]
pub struct TurnArc {
    /// Centre of the circle (XZ).
    pub center: Vec2,
    pub radius: f32,
    /// Angle of the turn-in point on the circle.
    pub start: f32,
    /// Signed sweep, ±90°.
    pub sweep: f32,
    /// How far along the arc the car is, 0..1.
    pub progress: f32,
    /// Entry and exit points of the arc.
    pub entry: Vec3,
    pub exit: Vec3,
    /// Direction the car travels once the arc is done.
    pub exit_dir: IVec2,
}

/// Where a car is on its route.
#[derive(Debug, Clone, Copy)]
pub enum Mode {
    /// Straight run towards `target`, a lane point at an intersection.
    ToPoint { target: Vec3 },
    /// Straight run to the turn-in point of a turn already decided on.
    ToTurnIn(TurnArc),
    /// Following the turn arc.
    Turning(TurnArc),
}

/// Local driving state of one AI car.
#[derive(Component, Debug)]
pub struct TrafficState {
    /// Current travel direction on the grid (x is world X, y is world Z).
    pub dir: IVec2,
    /// Grid index of the intersection being approached.
    pub node: IVec2,
    pub mode: Mode,
    /// Position on the road (y is always 0).
    pub pos: Vec3,
    /// Heading in radians; forward is `(sin yaw, 0, cos yaw)`.
    pub yaw: f32,
    /// Preferred speed on a clear road (m/s).
    pub cruise: f32,
    /// Current speed (m/s).
    pub speed: f32,
    /// Seconds before this car can be hit again.
    pub hit_cooldown: f32,
    /// Seconds this car stays parked after being rammed.
    pub stun: f32,
    /// Seconds spent standing still; drives the queue creep.
    pub wait: f32,
    /// Visual sideways shove from the last impact, easing back to zero (m).
    pub knock: Vec2,
}

// ---------------------------------------------------------------------------
// Grid helpers
// ---------------------------------------------------------------------------

fn dir_vec2(dir: IVec2) -> Vec2 {
    Vec2::new(dir.x as f32, dir.y as f32)
}

fn in_grid(node: IVec2) -> bool {
    (0..=GRID).contains(&node.x) && (0..=GRID).contains(&node.y)
}

fn turn_left(dir: IVec2) -> IVec2 {
    IVec2::new(dir.y, -dir.x)
}

fn turn_right(dir: IVec2) -> IVec2 {
    IVec2::new(-dir.y, dir.x)
}

/// World position of the crossroads at grid index `node`.
fn intersection_pos(node: IVec2) -> Vec3 {
    Vec3::new(road_line(node.x), 0.0, road_line(node.y))
}

/// The lane point a car in direction `dir` drives through at intersection `node`.
fn waypoint(node: IVec2, dir: IVec2) -> Vec3 {
    let base = intersection_pos(node);
    let lane = lane_offset(dir_vec2(dir));
    Vec3::new(base.x + lane.x, 0.0, base.z + lane.y)
}

/// Pick the direction a car takes at `node`, coming in along `dir`.
/// Prefers carrying straight on, then either side; never reverses.
fn choose_direction(node: IVec2, dir: IVec2, r: f32) -> IVec2 {
    let r = r.clamp(0.0, 1.0);
    let straight_ok = in_grid(node + dir);
    if straight_ok && r < STRAIGHT_CHANCE {
        return dir;
    }

    let mut candidates = [IVec2::ZERO; 2];
    let mut count = 0usize;
    for candidate in [turn_left(dir), turn_right(dir)] {
        if in_grid(node + candidate) {
            candidates[count] = candidate;
            count += 1;
        }
    }

    if count == 0 {
        // Only reachable if a car faced out of the grid; keep it inside.
        return if straight_ok { dir } else { turn_left(dir) };
    }

    let t = if straight_ok {
        (r - STRAIGHT_CHANCE) / (1.0 - STRAIGHT_CHANCE)
    } else {
        r
    };
    candidates[((t.clamp(0.0, 0.9999)) * count as f32) as usize]
}

/// Geometry for the quarter circle joining the lane of `from` to the lane of
/// `to` through the crossroads at `intersection`.
fn turn_arc(intersection: Vec3, from: IVec2, to: IVec2) -> TurnArc {
    let from_f = dir_vec2(from);
    let to_f = dir_vec2(to);
    let lane_point = Vec2::new(intersection.x, intersection.z) + lane_offset(from_f) + lane_offset(to_f);
    let entry = lane_point - from_f * TURN_RADIUS;
    let exit = lane_point + to_f * TURN_RADIUS;

    // A right turn circles around the driver's right-hand side, a left turn
    // around the left-hand side; the tangent at `entry` is `from` either way.
    // Driving on the right, that is `(-dz, dx)` — the same side as
    // `core::lane_offset` puts the lane on.
    let right = Vec2::new(-from_f.y, from_f.x);
    let side = if to == turn_right(from) { 1.0 } else { -1.0 };
    let center = entry + right * (TURN_RADIUS * side);

    let start = (entry - center).to_angle();
    let sweep = wrap_pi((exit - center).to_angle() - start);

    TurnArc {
        center,
        radius: TURN_RADIUS,
        start,
        sweep,
        progress: 0.0,
        entry: Vec3::new(entry.x, 0.0, entry.y),
        exit: Vec3::new(exit.x, 0.0, exit.y),
        exit_dir: to,
    }
}

/// Point on a turn arc at `t` in `0..=1`.
fn arc_point(arc: &TurnArc, t: f32) -> Vec3 {
    let angle = arc.start + arc.sweep * t;
    let p = arc.center + Vec2::new(angle.cos(), angle.sin()) * arc.radius;
    Vec3::new(p.x, 0.0, p.y)
}

/// Travel direction on a turn arc at `t` in `0..=1`.
fn arc_forward(arc: &TurnArc, t: f32) -> Vec2 {
    let angle = arc.start + arc.sweep * t;
    let tangent = Vec2::new(-angle.sin(), angle.cos());
    tangent * arc.sweep.signum()
}

// ---------------------------------------------------------------------------
// Small angle and distance helpers
// ---------------------------------------------------------------------------

fn wrap_pi(angle: f32) -> f32 {
    (angle + PI).rem_euclid(TAU) - PI
}

fn turn_towards(current: f32, want: f32, max_step: f32) -> f32 {
    current + wrap_pi(want - current).clamp(-max_step, max_step)
}

/// Forward vector for `yaw`.
fn forward_of(yaw: f32) -> Vec2 {
    Vec2::new(yaw.sin(), yaw.cos())
}

/// Heading whose forward vector is `dir`.
fn yaw_of(dir: Vec2) -> f32 {
    dir.x.atan2(dir.y)
}

fn distance_xz(a: Vec3, b: Vec3) -> f32 {
    Vec2::new(a.x - b.x, a.z - b.z).length()
}

/// True when `other` sits in a cone of half-angle `acos(min_cos)` and within
/// `range` in front of a car at `me` heading `fwd`.
fn ahead_within(me: Vec3, fwd: Vec2, other: Vec3, range: f32, min_cos: f32) -> bool {
    let delta = Vec2::new(other.x - me.x, other.z - me.z);
    let dist_sq = delta.length_squared();
    if dist_sq <= 1e-6 || dist_sq > range * range {
        return false;
    }
    delta.dot(fwd) / dist_sq.sqrt() >= min_cos
}

// ---------------------------------------------------------------------------
// Spawning
// ---------------------------------------------------------------------------

struct CarAssets {
    body: Handle<Mesh>,
    cabin: Handle<Mesh>,
    wheel: Handle<Mesh>,
    /// One paint material per body colour.
    paint: Vec<Handle<StandardMaterial>>,
    glass: Handle<StandardMaterial>,
    tyre: Handle<StandardMaterial>,
}

impl CarAssets {
    fn new(meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>) -> Self {
        let paint: Vec<Handle<StandardMaterial>> = [
            Color::srgb(0.93, 0.94, 0.97), // pearl white
            Color::srgb(0.09, 0.10, 0.12), // midnight black
            Color::srgb(0.95, 0.28, 0.62), // hot pink
            Color::srgb(0.18, 0.80, 0.86), // vice teal
            Color::srgb(0.98, 0.60, 0.16), // sunset orange
            Color::srgb(0.94, 0.84, 0.26), // taxi yellow
            Color::srgb(0.55, 0.28, 0.88), // neon purple
            Color::srgb(0.85, 0.14, 0.18), // candy red
        ]
        .into_iter()
        .map(|base_color| {
            materials.add(StandardMaterial {
                base_color,
                perceptual_roughness: 0.4,
                metallic: 0.15,
                ..default()
            })
        })
        .collect();

        Self {
            body: meshes.add(Cuboid::new(BODY_SIZE.x, BODY_SIZE.y, BODY_SIZE.z)),
            cabin: meshes.add(Cuboid::new(CABIN_SIZE.x, CABIN_SIZE.y, CABIN_SIZE.z)),
            wheel: meshes.add(Cylinder::new(WHEEL_RADIUS, WHEEL_WIDTH)),
            glass: materials.add(StandardMaterial {
                base_color: Color::srgb(0.08, 0.13, 0.20),
                perceptual_roughness: 0.15,
                metallic: 0.5,
                ..default()
            }),
            tyre: materials.add(StandardMaterial {
                base_color: Color::srgb(0.06, 0.06, 0.07),
                perceptual_roughness: 0.9,
                ..default()
            }),
            paint,
        }
    }
}

/// A place on a lane where a new traffic car may appear.
struct SpawnSite {
    pos: Vec3,
    /// Grid index of the intersection the car is heading for.
    node: IVec2,
    dir: IVec2,
}

fn pick_spawn_site(rng: &mut Rng, taken: &[Vec3]) -> Option<SpawnSite> {
    const DIRS: [IVec2; 4] = [IVec2::X, IVec2::NEG_X, IVec2::Y, IVec2::NEG_Y];
    for _ in 0..48 {
        let node = IVec2::new(
            rng.below(GRID as u32 + 1) as i32,
            rng.below(GRID as u32 + 1) as i32,
        );
        let dir = DIRS[rng.below(DIRS.len() as u32) as usize];
        if !in_grid(node + dir) {
            continue;
        }

        // Somewhere along the lane between this crossroads and the next.
        let along = rng.range(6.0, CELL - DECIDE_DIST - 2.0);
        let base = intersection_pos(node);
        let lane = lane_offset(dir_vec2(dir));
        let forward = dir_vec2(dir);
        let pos = Vec3::new(
            base.x + lane.x + forward.x * along,
            0.0,
            base.z + lane.y + forward.y * along,
        );

        if pos.distance(PLAYER_SPAWN) < SPAWN_CLEARANCE
            || pos.distance(HERO_CAR_SPAWN) < SPAWN_CLEARANCE
            || taken.iter().any(|other| other.distance(pos) < SPAWN_GAP)
        {
            continue;
        }

        return Some(SpawnSite {
            pos,
            node: node + dir,
            dir,
        });
    }
    None
}

fn spawn_traffic(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let assets = CarAssets::new(&mut meshes, &mut materials);
    let mut rng = Rng::new(SEED);
    let mut taken: Vec<Vec3> = Vec::with_capacity(TRAFFIC_COUNT);

    for _ in 0..TRAFFIC_COUNT {
        // A full grid always has room; stop early rather than loop forever.
        let Some(site) = pick_spawn_site(&mut rng, &taken) else {
            break;
        };
        taken.push(site.pos);

        let cruise = rng.range(CRUISE_MIN, CRUISE_MAX);
        let paint = assets.paint[rng.below(assets.paint.len() as u32) as usize].clone();
        let yaw = yaw_of(dir_vec2(site.dir));
        let state = TrafficState {
            dir: site.dir,
            node: site.node,
            mode: Mode::ToPoint {
                target: waypoint(site.node, site.dir),
            },
            pos: site.pos,
            yaw,
            cruise,
            speed: cruise,
            hit_cooldown: 0.0,
            stun: 0.0,
            wait: 0.0,
            knock: Vec2::ZERO,
        };

        commands
            .spawn((
                TrafficCar,
                state,
                Transform::from_translation(site.pos).with_rotation(Quat::from_rotation_y(yaw)),
                Visibility::default(),
            ))
            .with_children(|car| {
                car.spawn((
                    Mesh3d(assets.body.clone()),
                    MeshMaterial3d(paint.clone()),
                    Transform::from_xyz(0.0, BODY_Y, 0.0),
                ));
                car.spawn((
                    Mesh3d(assets.cabin.clone()),
                    MeshMaterial3d(assets.glass.clone()),
                    Transform::from_xyz(0.0, CABIN_Y, CABIN_Z),
                ));
                for (x, z) in [
                    (WHEEL_X, WHEEL_Z),
                    (-WHEEL_X, WHEEL_Z),
                    (WHEEL_X, -WHEEL_Z),
                    (-WHEEL_X, -WHEEL_Z),
                ] {
                    car.spawn((
                        Mesh3d(assets.wheel.clone()),
                        MeshMaterial3d(assets.tyre.clone()),
                        Transform::from_xyz(x, WHEEL_RADIUS, z)
                            .with_rotation(Quat::from_rotation_z(FRAC_PI_2)),
                    ));
                }
            });
    }
}

// ---------------------------------------------------------------------------
// Driving
// ---------------------------------------------------------------------------

/// Something in front of a car that it has to keep clear of.
#[derive(Debug, Clone, Copy)]
struct Blocker {
    /// Centre-to-centre distance to it (m).
    gap: f32,
    /// Centre-to-centre distance to hold (m).
    keep: f32,
}

/// The nearer of two blockers.
fn closer(best: Option<Blocker>, candidate: Blocker) -> Option<Blocker> {
    match best {
        Some(best) if best.gap <= candidate.gap => Some(best),
        _ => Some(candidate),
    }
}

fn move_traffic(
    time: Res<Time>,
    mut rng: ResMut<TrafficRng>,
    driving: Option<Res<Driving>>,
    player: Query<(&Transform, Option<&Vehicle>), (With<PlayerCar>, Without<TrafficCar>)>,
    on_foot: Query<&Transform, (With<Player>, Without<PlayerCar>, Without<TrafficCar>)>,
    mut cars: Query<
        (&mut Transform, &mut TrafficState, Entity),
        (With<TrafficCar>, Without<PlayerCar>),
    >,
) {
    let dt = time.delta_secs().clamp(0.0, MAX_STEP);
    if dt <= 0.0 {
        return;
    }

    // Snapshot everyone first so each car can look for a blocker ahead of it.
    let others: Vec<(u32, Vec3, Vec2, f32)> = cars
        .iter()
        .map(|(transform, state, entity)| {
            (
                entity.index(),
                transform.translation,
                forward_of(state.yaw),
                state.speed,
            )
        })
        .collect();

    let player_car = player
        .single()
        .ok()
        .map(|(transform, vehicle)| {
            let speed = vehicle.map_or(0.0, |v| v.speed.abs());
            (transform.translation, speed)
        });

    // The character on foot is a pedestrian: cars slow for it and stop short, but
    // walking into traffic never earns a wanted level.
    let walking = driving.as_ref().map_or(true, |driving| !driving.is_driving());
    let pedestrian = if walking {
        on_foot.single().ok().map(|transform| transform.translation)
    } else {
        None
    };

    for (mut transform, mut state, entity) in &mut cars {
        let pos = transform.translation;
        let fwd = forward_of(state.yaw);
        let mut blocker: Option<Blocker> = None;

        // A moving player car is an obstacle like any other; a parked one only
        // counts when it stands right in the lane, so it cannot jam a crossroads.
        if let Some((player_pos, player_speed)) = player_car {
            let (range, min_cos) = if player_speed > PARKED_SPEED {
                (LOOKAHEAD_RANGE, LOOKAHEAD_COS)
            } else {
                (STILL_RANGE, STILL_COS)
            };
            if ahead_within(pos, fwd, player_pos, range, min_cos) {
                blocker = closer(
                    blocker,
                    Blocker {
                        gap: distance_xz(pos, player_pos),
                        keep: SAFE_GAP,
                    },
                );
            }
        }

        if let Some(pedestrian_pos) = pedestrian {
            if ahead_within(pos, fwd, pedestrian_pos, STILL_RANGE, STILL_COS) {
                blocker = closer(
                    blocker,
                    Blocker {
                        gap: distance_xz(pos, pedestrian_pos),
                        keep: PED_GAP,
                    },
                );
            }
        }

        for (other_id, other_pos, other_fwd, other_speed) in &others {
            if *other_id == entity.index() {
                continue;
            }
            if !ahead_within(pos, fwd, *other_pos, LOOKAHEAD_RANGE, LOOKAHEAD_COS) {
                continue;
            }
            // Two cars stalled nose to nose across a crossroads: the higher
            // entity index goes first. A queue in our own lane always waits.
            let crossing = fwd.dot(*other_fwd) < 0.7;
            let stalled = state.speed < 0.2 && *other_speed < 0.2;
            if crossing && stalled && entity.index() > *other_id {
                continue;
            }
            blocker = closer(
                blocker,
                Blocker {
                    gap: distance_xz(pos, *other_pos),
                    keep: SAFE_GAP,
                },
            );
        }

        drive(&mut transform, &mut state, dt, blocker, &mut rng.0);
    }
}

fn drive(
    transform: &mut Transform,
    state: &mut TrafficState,
    dt: f32,
    blocker: Option<Blocker>,
    rng: &mut Rng,
) {
    state.hit_cooldown = (state.hit_cooldown - dt).max(0.0);

    // The shove from the last impact eases out even while the car sits out its
    // stun, so a shunt reads as one motion, and the re-hit immunity starts
    // running from the moment of the hit.
    state.knock *= (1.0 - (KNOCK_RECOVER * dt).min(1.0)).max(0.0);
    if state.knock.length_squared() < 1e-3 {
        state.knock = Vec2::ZERO;
    }

    if state.stun > 0.0 {
        state.stun = (state.stun - dt).max(0.0);
        state.speed = 0.0;
        transform.translation = state.pos + Vec3::new(state.knock.x, 0.0, state.knock.y);
        transform.rotation = Quat::from_rotation_y(state.yaw);
        return;
    }

    let desired = desired_speed(state, blocker);
    if state.speed < desired {
        state.speed = (state.speed + ACCEL * dt).min(desired);
    } else {
        state.speed = (state.speed - BRAKE * dt).max(desired);
    }

    match state.mode {
        Mode::ToPoint { target } => {
            if distance_xz(state.pos, target) < DECIDE_DIST {
                decide_next(state, rng);
            } else {
                advance_straight(state, target, dt);
            }
        }
        Mode::ToTurnIn(arc) => {
            let to_entry = Vec2::new(arc.entry.x - state.pos.x, arc.entry.z - state.pos.z);
            if to_entry.dot(dir_vec2(state.dir)) <= 0.25 {
                state.pos = arc.entry;
                state.yaw = yaw_of(dir_vec2(state.dir));
                state.mode = Mode::Turning(arc);
            } else {
                advance_straight(state, arc.entry, dt);
            }
        }
        Mode::Turning(mut arc) => {
            let length = (arc.radius * arc.sweep.abs()).max(1e-3);
            arc.progress = (arc.progress + state.speed * dt / length).min(1.0);
            state.pos = arc_point(&arc, arc.progress);
            state.yaw = yaw_of(arc_forward(&arc, arc.progress));
            if arc.progress >= 1.0 {
                state.pos = arc.exit;
                state.dir = arc.exit_dir;
                state.node += arc.exit_dir;
                state.yaw = yaw_of(dir_vec2(state.dir));
                state.mode = Mode::ToPoint {
                    target: waypoint(state.node, state.dir),
                };
            } else {
                state.mode = Mode::Turning(arc);
            }
        }
    }

    if state.speed < 0.3 {
        state.wait += dt;
    } else {
        state.wait = 0.0;
    }

    if !state.pos.is_finite() {
        state.pos = waypoint(state.node, state.dir);
        state.mode = Mode::ToPoint { target: state.pos };
    }
    if !state.yaw.is_finite() {
        state.yaw = yaw_of(dir_vec2(state.dir));
    }

    transform.translation = state.pos + Vec3::new(state.knock.x, 0.0, state.knock.y);
    transform.rotation = Quat::from_rotation_y(state.yaw);
}

/// Speed the car wants right now: cruise, capped for the junction ahead and for
/// whatever is in front of it.
fn desired_speed(state: &TrafficState, blocker: Option<Blocker>) -> f32 {
    let mut desired = match state.mode {
        Mode::ToPoint { target } => {
            let run_in = (distance_xz(state.pos, target) - TURN_RADIUS - LANE_OFFSET).max(0.0);
            state.cruise.min(TURN_SPEED + run_in * 0.5)
        }
        Mode::ToTurnIn(_) | Mode::Turning(_) => state.cruise.min(TURN_SPEED),
    };

    if let Some(blocker) = blocker {
        let stopping = (2.0 * BRAKE * (blocker.gap - blocker.keep).max(0.0)).sqrt();
        // Standing still behind someone: after a moment, creep up to their bumper.
        let limit = if state.wait > CREEP_DELAY && blocker.gap > CREEP_GAP {
            stopping.max(CREEP_SPEED)
        } else {
            stopping
        };
        desired = desired.min(limit);
    }

    desired.clamp(0.0, state.cruise)
}

fn advance_straight(state: &mut TrafficState, target: Vec3, dt: f32) {
    let to = Vec2::new(target.x - state.pos.x, target.z - state.pos.z);
    if to.length_squared() > 1e-4 {
        state.yaw = turn_towards(state.yaw, yaw_of(to), YAW_RATE * dt);
    }
    let fwd = forward_of(state.yaw);
    state.pos.x += fwd.x * state.speed * dt;
    state.pos.z += fwd.y * state.speed * dt;
    state.pos.y = 0.0;
}

/// Choose what to do at the intersection the car is arriving at.
fn decide_next(state: &mut TrafficState, rng: &mut Rng) {
    let from = state.dir;
    let to = choose_direction(state.node, from, rng.unit());
    if to == from {
        state.node += from;
        state.mode = Mode::ToPoint {
            target: waypoint(state.node, state.dir),
        };
    } else {
        state.mode = Mode::ToTurnIn(turn_arc(intersection_pos(state.node), from, to));
    }
}

// ---------------------------------------------------------------------------
// Impacts and the wanted level
// ---------------------------------------------------------------------------

/// Gaps between the two car bodies measured on the player's own axes, as
/// (sideways, forward). Both are surface-to-surface, so a negative value means
/// the bodies overlap on that axis.
fn body_gap(player_pos: Vec3, player_fwd: Vec2, car_pos: Vec3, car_fwd: Vec2) -> Vec2 {
    let fwd = player_fwd.normalize_or_zero();
    let fwd = if fwd == Vec2::ZERO { Vec2::Y } else { fwd };
    let right = Vec2::new(-fwd.y, fwd.x);
    let target = car_fwd.normalize_or_zero();
    let target_right = Vec2::new(-target.y, target.x);
    let delta = Vec2::new(car_pos.x - player_pos.x, car_pos.z - player_pos.z);

    // The traffic car's half extents, projected onto the player's own axes.
    let car_side = target_right.dot(right).abs() * BODY_HALF.x + target.dot(right).abs() * BODY_HALF.y;
    let car_long = target_right.dot(fwd).abs() * BODY_HALF.x + target.dot(fwd).abs() * BODY_HALF.y;

    Vec2::new(
        delta.dot(right).abs() - (BODY_HALF.x + car_side),
        delta.dot(fwd).abs() - (BODY_HALF.y + car_long),
    )
}

/// Offset on the XZ plane that shoves a traffic car out of the player's body
/// along the axis the two overlap least. `gap` comes from `body_gap`; nothing is
/// returned while the boxes only sit within `CONTACT_PAD` of each other.
fn separate(gap: Vec2, player_pos: Vec3, player_fwd: Vec2, car_pos: Vec3) -> Option<Vec2> {
    if gap.x >= 0.0 || gap.y >= 0.0 {
        return None;
    }
    let delta = Vec2::new(car_pos.x - player_pos.x, car_pos.z - player_pos.z);
    let (axis, depth) = if gap.x.abs() <= gap.y.abs() {
        let right = Vec2::new(-player_fwd.y, player_fwd.x);
        let side = if delta.dot(right) < 0.0 { -1.0 } else { 1.0 };
        (right * side, gap.x.abs())
    } else {
        let side = if delta.dot(player_fwd) < 0.0 { -1.0 } else { 1.0 };
        (player_fwd * side, gap.y.abs())
    };
    Some(axis * (depth + PUSH_MARGIN))
}

fn register_impacts(
    mut player: Query<(&Transform, Option<&mut Vehicle>), (With<PlayerCar>, Without<TrafficCar>)>,
    mut cars: Query<(&mut Transform, &mut TrafficState), (With<TrafficCar>, Without<PlayerCar>)>,
    mut wanted: ResMut<Wanted>,
) {
    let Ok((player_tf, vehicle)) = player.single_mut() else {
        return;
    };
    let Some(mut vehicle) = vehicle else {
        return;
    };

    let player_pos = player_tf.translation;
    let player_fwd = forward_of(vehicle.yaw);
    let player_speed = vehicle.speed;
    let moving = player_speed.abs() > SHOVE_SPEED;
    let mut touching = false;
    let mut aggressor = false;
    let mut struck_aggressor = false;

    for (mut transform, mut state) in &mut cars {
        let car_pos = transform.translation;
        let car_fwd = forward_of(state.yaw);
        let gap = body_gap(player_pos, player_fwd, car_pos, car_fwd);
        if gap.x >= CONTACT_PAD || gap.y >= CONTACT_PAD {
            continue;
        }
        touching = true;

        // Bodies never stay inside each other, however slowly the player creeps
        // up on the car: the traffic car is what gets pushed aside.
        if let Some(push) = separate(gap, player_pos, player_fwd, car_pos) {
            state.pos += Vec3::new(push.x, 0.0, push.y);
            state.pos.y = 0.0;
            transform.translation = state.pos + Vec3::new(state.knock.x, 0.0, state.knock.y);
        }

        let to_car = Vec2::new(car_pos.x - player_pos.x, car_pos.z - player_pos.z);
        let to_car = if to_car.length_squared() > 1e-6 {
            to_car.normalize()
        } else {
            player_fwd
        };
        // Only a player who drives into the car is the aggressor; being nudged
        // from the side or shunted from behind is not an offence.
        let player_aggressor = player_speed >= IMPACT_SPEED && player_fwd.dot(to_car) > 0.2;
        aggressor |= player_aggressor;

        if state.hit_cooldown > 0.0 || (!moving && state.speed.abs() <= SHOVE_SPEED) {
            continue;
        }

        // Shove the struck car aside, away from the player, and knock it out.
        let right = Vec2::new(-car_fwd.y, car_fwd.x);
        let side = if to_car.dot(right) < 0.0 { -1.0 } else { 1.0 };
        state.knock = (state.knock + right * (KNOCK_SIDEWAYS * side)).clamp_length_max(KNOCK_SIDEWAYS);
        state.speed = 0.0;
        state.stun = STUN_SECS;
        state.hit_cooldown = HIT_COOLDOWN;
        state.wait = 0.0;
        transform.translation = state.pos + Vec3::new(state.knock.x, 0.0, state.knock.y);
        struck_aggressor |= player_aggressor;
    }

    if struck_aggressor {
        // One offence per frame, however many cars were caught in the shunt.
        wanted.offense();
    }
    if aggressor {
        vehicle.speed *= PLAYER_SPEED_CUT;
    } else if touching && moving {
        // A side-swipe still brings the player to a stop rather than letting them
        // creep through the car, but it costs no stars.
        vehicle.speed = 0.0;
    }
}

fn decay_wanted(time: Res<Time>, mut wanted: ResMut<Wanted>) {
    wanted.tick(time.delta_secs().clamp(0.0, 0.25));
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waypoints_sit_on_the_right_hand_lane() {
        let node = IVec2::new(2, 3);
        let base = intersection_pos(node);

        for dir in [IVec2::X, IVec2::NEG_X, IVec2::Y, IVec2::NEG_Y] {
            let d = dir_vec2(dir);
            let point = waypoint(node, dir);
            let delta = Vec2::new(point.x - base.x, point.z - base.z);
            // Exactly one lane over, on the driver's right: `(-dz, dx)`.
            let right = Vec2::new(-d.y, d.x);
            assert!((delta - right * LANE_OFFSET).length() < 1e-4, "{dir:?}");
            assert!((delta.length() - LANE_OFFSET).abs() < 1e-4, "{dir:?}");
            assert!((delta - lane_offset(d)).length() < 1e-4, "{dir:?}");
        }

        // The straight leg on to the next crossroads keeps that same offset.
        let mid = IVec2::new(3, 3);
        for dir in [IVec2::X, IVec2::NEG_X, IVec2::Y, IVec2::NEG_Y] {
            let d = dir_vec2(dir);
            let right = Vec2::new(-d.y, d.x);
            let here = waypoint(mid, dir);
            let next = waypoint(mid + dir, dir);
            let along = Vec2::new(next.x - here.x, next.z - here.z);
            assert!((along - d * CELL).length() < 1e-3, "{dir:?}");
            for point in [here, next] {
                // Offset from the road centre line it runs beside: exactly one
                // lane, on the right-hand side of travel.
                let across = Vec2::new(
                    point.x - road_line(((point.x + CITY_HALF) / CELL).round() as i32),
                    point.z - road_line(((point.z + CITY_HALF) / CELL).round() as i32),
                )
                .dot(right);
                assert!((across - LANE_OFFSET).abs() < 1e-4, "{dir:?}");
            }
        }

        // Explicit world directions: north-bound traffic keeps to -X, east-bound
        // to +Z, exactly as `core::lane_offset` lays the lanes out.
        assert!((waypoint(node, IVec2::Y).x - (road_line(2) - LANE_OFFSET)).abs() < 1e-4);
        assert!((waypoint(node, IVec2::Y).z - road_line(3)).abs() < 1e-4);
        assert!((waypoint(node, IVec2::NEG_X).z - (road_line(3) - LANE_OFFSET)).abs() < 1e-4);
        assert!((waypoint(node, IVec2::X).z - (road_line(3) + LANE_OFFSET)).abs() < 1e-4);
    }

    #[test]
    fn direction_choice_stays_on_the_grid_and_never_reverses() {
        let dirs = [IVec2::X, IVec2::NEG_X, IVec2::Y, IVec2::NEG_Y];
        for i in 0..=GRID {
            for j in 0..=GRID {
                let node = IVec2::new(i, j);
                for dir in dirs {
                    for step in 0..20 {
                        let r = step as f32 / 19.0;
                        let next = choose_direction(node, dir, r);
                        assert!(
                            in_grid(node + next),
                            "{node:?} heading {dir:?} left the grid via {next:?}"
                        );
                        assert_ne!(next, -dir, "{node:?} heading {dir:?} reversed");
                    }
                }
            }
        }
    }

    #[test]
    fn turns_are_quarter_circles_between_the_lane_lines() {
        let node = IVec2::new(3, 2);
        let centre = intersection_pos(node);

        for (from, to, right_turn) in [
            (IVec2::X, IVec2::Y, true),      // eastbound, right onto +Z
            (IVec2::X, IVec2::NEG_Y, false), // eastbound, left onto -Z
            (IVec2::NEG_Y, IVec2::NEG_X, false),
            (IVec2::NEG_Y, IVec2::X, true),
        ] {
            let expected = if right_turn { turn_right(from) } else { turn_left(from) };
            assert_eq!(expected, to, "{from:?} -> {to:?} is on the wrong side");
            let arc = turn_arc(centre, from, to);
            let entry = arc_point(&arc, 0.0);
            let exit = arc_point(&arc, 1.0);
            assert!((entry - arc.entry).length() < 1e-3);
            assert!((exit - arc.exit).length() < 1e-3);
            assert_eq!(arc.exit_dir, to);

            // Entry lies on the incoming lane line, exit on the outgoing one:
            // the offset from the lane anchor is purely along the travel direction.
            let from_lane = lane_offset(dir_vec2(from));
            let to_lane = lane_offset(dir_vec2(to));
            let entry_delta =
                Vec2::new(entry.x - centre.x, entry.z - centre.z) - from_lane;
            assert!(entry_delta.perp_dot(dir_vec2(from)).abs() < 1e-3);
            let exit_delta = Vec2::new(exit.x - centre.x, exit.z - centre.z) - to_lane;
            assert!(exit_delta.perp_dot(dir_vec2(to)).abs() < 1e-3);

            // Headings line up with the travel directions.
            assert!((arc_forward(&arc, 0.0) - dir_vec2(from)).length() < 1e-3);
            assert!((arc_forward(&arc, 1.0) - dir_vec2(to)).length() < 1e-3);

            // Quarter circle: radius and length are the tuned ones, and a right
            // turn sweeps the opposite way round from a left turn.
            let length = arc.radius * arc.sweep.abs();
            assert!((length - FRAC_PI_2 * TURN_RADIUS).abs() < 1e-3);
            let sweep = if right_turn { FRAC_PI_2 } else { -FRAC_PI_2 };
            assert!((arc.sweep - sweep).abs() < 1e-4, "{from:?} -> {to:?}");

            // No part of the arc leaves the two roads it joins.
            for step in 0..=16 {
                let point = arc_point(&arc, step as f32 / 16.0);
                let across = (point.x - centre.x).abs().min((point.z - centre.z).abs());
                assert!(across <= ROAD_W * 0.5 + 1e-3, "{from:?} -> {to:?} left the road");
            }
        }
    }

    #[test]
    fn the_cone_only_sees_what_is_in_front() {
        let me = Vec3::ZERO;
        let fwd = Vec2::Y; // heading +Z

        assert!(ahead_within(me, fwd, Vec3::new(0.5, 0.0, 6.0), 10.0, 0.5));
        assert!(!ahead_within(me, fwd, Vec3::new(0.5, 0.0, -6.0), 10.0, 0.5));
        assert!(!ahead_within(me, fwd, Vec3::new(9.0, 0.0, 1.0), 10.0, 0.5));
        assert!(!ahead_within(me, fwd, Vec3::new(0.0, 0.0, 12.0), 10.0, 0.5));
        assert!(!ahead_within(me, fwd, me, 10.0, 0.5));
    }

    #[test]
    fn yaw_smoothing_takes_the_short_way() {
        assert!((turn_towards(0.0, 3.0, 0.5) - 0.5).abs() < 1e-5);
        assert!((turn_towards(0.0, 0.1, 0.5) - 0.1).abs() < 1e-5);
        // 3.0 -> -3.0 is a short hop across ±π, not most of the way round.
        assert!((turn_towards(3.0, -3.0, 0.5) - 3.2832).abs() < 1e-3);
        assert!((wrap_pi(TAU + 0.3) - 0.3).abs() < 1e-4);
    }

    #[test]
    fn rng_stays_in_range_and_repeats() {
        let mut a = Rng::new(SEED);
        let mut b = Rng::new(SEED);
        for _ in 0..64 {
            let value = a.unit();
            assert!((0.0..1.0).contains(&value));
            assert_eq!(value, b.unit());
        }

        let mut c = Rng::new(SEED);
        for _ in 0..64 {
            assert!(c.below(4) < 4);
            assert_eq!(c.below(1), 0);
        }
    }

    #[test]
    fn traffic_spawns_on_the_roads_clear_of_the_player() {
        let mut rng = Rng::new(SEED);
        let mut taken: Vec<Vec3> = Vec::new();
        let mut placed = 0;

        while placed < TRAFFIC_COUNT {
            let Some(site) = pick_spawn_site(&mut rng, &taken) else {
                break;
            };
            assert!(
                site.pos.distance(PLAYER_SPAWN) >= SPAWN_CLEARANCE,
                "spawned beside the player at {:?}",
                site.pos
            );
            assert!(
                site.pos.distance(HERO_CAR_SPAWN) >= SPAWN_CLEARANCE,
                "spawned beside the hero car at {:?}",
                site.pos
            );
            assert!(taken.iter().all(|other| other.distance(site.pos) >= SPAWN_GAP));
            assert!(in_grid(site.node));

            // On the right-hand lane of `dir`, between the two crossroads it
            // drives between.
            let d = dir_vec2(site.dir);
            let lane = lane_offset(d);
            let base = intersection_pos(site.node - site.dir);
            let delta = Vec2::new(site.pos.x - base.x, site.pos.z - base.z);
            assert!((delta - lane).perp_dot(d).abs() < 1e-3);
            let along = delta.dot(d);
            assert!(along > 0.0 && along < CELL, "spawned off the lane at {:?}", site.pos);

            taken.push(site.pos);
            placed += 1;
        }

        assert_eq!(placed, TRAFFIC_COUNT, "the grid should fit every car");
    }

    #[test]
    fn bodies_only_touch_when_the_boxes_overlap() {
        let player = Vec3::ZERO;
        let north = Vec2::Y; // heading +Z
        let touch = |car_pos: Vec3| {
            let gap = body_gap(player, north, car_pos, north);
            gap.x < CONTACT_PAD && gap.y < CONTACT_PAD
        };

        // Nose to tail: two 4.2 m bodies with centres 4.2 m apart just touch.
        assert!(touch(Vec3::new(0.0, 0.0, 4.45)));
        assert!(!touch(Vec3::new(0.0, 0.0, 4.6)));
        // Traffic one lane over is clear, even right beside the player.
        assert!(!touch(Vec3::new(LANE_OFFSET, 0.0, 0.4)));

        // Touching while the boxes have not closed yet moves nothing...
        let beside = Vec3::new(2.0, 0.0, 0.0);
        assert!(touch(beside));
        assert!(separate(body_gap(player, north, beside, north), player, north, beside).is_none());

        // ...and a real overlap pushes the car out along the short axis.
        let overlapping = Vec3::new(0.0, 0.0, 4.0);
        let gap = body_gap(player, north, overlapping, north);
        let push = separate(gap, player, north, overlapping).expect("bodies overlap");
        assert!(push.y > 0.0 && push.x.abs() < 1e-4, "pushed sideways: {push:?}");
        assert!((gap.y + push.y - PUSH_MARGIN).abs() < 1e-3);
    }

    #[test]
    fn a_blocker_sets_the_speed_the_car_will_hold() {
        let state = TrafficState {
            dir: IVec2::Y,
            node: IVec2::new(3, 4),
            mode: Mode::ToPoint {
                target: waypoint(IVec2::new(3, 4), IVec2::Y),
            },
            pos: Vec3::new(-LANE_OFFSET, 0.0, road_line(3)),
            yaw: 0.0,
            cruise: 12.0,
            speed: 12.0,
            hit_cooldown: 0.0,
            stun: 0.0,
            wait: 0.0,
            knock: Vec2::ZERO,
        };

        // Clear road: the junction ahead caps the speed, not the cruise.
        let clear = desired_speed(&state, None);
        assert!(clear > 0.0 && clear <= 12.0);
        // A pedestrian right ahead brings the car to a stop short of them...
        let stopped = desired_speed(
            &state,
            Some(Blocker {
                gap: PED_GAP,
                keep: PED_GAP,
            }),
        );
        assert!(stopped <= 1e-4, "still driving at a pedestrian: {stopped}");
        // ...and traffic further up the lane leaves a positive holding speed.
        let held = desired_speed(
            &state,
            Some(Blocker {
                gap: SAFE_GAP + 2.0,
                keep: SAFE_GAP,
            }),
        );
        assert!(held > 0.0 && held < 12.0, "holding speed {held}");
    }

    #[test]
    fn a_car_circles_the_grid_on_the_roads() {
        let start = IVec2::new(3, 3);
        let dir = IVec2::Y;
        let lane = lane_offset(dir_vec2(dir));
        let node = start + dir;
        let mut state = TrafficState {
            dir,
            node,
            mode: Mode::ToPoint {
                target: waypoint(node, dir),
            },
            pos: intersection_pos(start) + Vec3::new(lane.x, 0.0, lane.y),
            yaw: yaw_of(dir_vec2(dir)),
            cruise: 10.0,
            speed: 10.0,
            hit_cooldown: 0.0,
            stun: 0.0,
            wait: 0.0,
            knock: Vec2::ZERO,
        };
        let mut transform = Transform::from_translation(state.pos);
        let mut rng = Rng::new(SEED);
        let step = 1.0 / 60.0;
        let mut travelled = 0.0;
        let mut previous = state.pos;

        for frame in 0..(60 * 90) {
            drive(&mut transform, &mut state, step, None, &mut rng);

            assert!(state.pos.is_finite() && state.yaw.is_finite(), "frame {frame}");
            assert!(in_grid(state.node), "frame {frame} left the grid");
            assert!(state.speed >= TURN_SPEED * 0.99, "frame {frame} stalled");

            // Always on one of the roads, and never teleporting.
            let across = Vec2::new(
                state.pos.x - road_line(((state.pos.x + CITY_HALF) / CELL).round() as i32),
                state.pos.z - road_line(((state.pos.z + CITY_HALF) / CELL).round() as i32),
            );
            assert!(
                across.x.abs().min(across.y.abs()) <= ROAD_W * 0.5 + 1e-3,
                "frame {frame} left the road at {:?}",
                state.pos
            );
            let moved = distance_xz(previous, state.pos);
            assert!(moved < 0.5, "frame {frame} jumped {moved} m");
            travelled += moved;
            previous = state.pos;
        }

        assert!(travelled > 400.0, "only covered {travelled} m");
    }
}
