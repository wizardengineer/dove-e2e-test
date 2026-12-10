//! Shared world layout, components and resources. Owned by the lead:
//! every module builds against these definitions, so keep them stable.

use bevy::prelude::*;

// ---------------------------------------------------------------------------
// City geometry: a GRID x GRID block city, roads on every block boundary.
// ---------------------------------------------------------------------------

/// Number of city blocks per axis (so GRID + 1 road lines per axis).
pub const GRID: i32 = 6;
/// Size of one building block (m).
pub const BLOCK: f32 = 70.0;
/// Width of every road (m).
pub const ROAD_W: f32 = 14.0;
/// Distance between two neighbouring road centre lines (m).
pub const CELL: f32 = BLOCK + ROAD_W;
/// Half the city span, i.e. the outermost road centre line (m).
pub const CITY_HALF: f32 = GRID as f32 * CELL * 0.5;

/// Distance from a road centre line to the centre of a driving lane (m).
pub const LANE_OFFSET: f32 = 3.5;

/// The city runs `-CITY_HALF..=CITY_HALF` on both axes; the beach is south of it.
pub const BEACH_START_Z: f32 = CITY_HALF + ROAD_W * 0.5 + 8.0;
pub const WATER_START_Z: f32 = BEACH_START_Z + 130.0;
/// World extent used for the minimap and ground planes (m).
pub const MAP_EXTENT: f32 = 560.0;

/// X/Z of road line `i` (0..=GRID). Roads run along the other axis.
pub fn road_line(i: i32) -> f32 {
    -CITY_HALF + i as f32 * CELL
}

/// Right-hand driving lane offset for a travel direction on the XZ plane.
/// For a forward vector `dir`, the driver's right is `(-dir.y, dir.x)`.
pub fn lane_offset(dir: Vec2) -> Vec2 {
    Vec2::new(-dir.y, dir.x) * LANE_OFFSET
}

/// Where the player starts: on the central crossroads, at the kerb side so no
/// traffic lane runs through the character.
pub const PLAYER_SPAWN: Vec3 = Vec3::new(5.6, 0.0, 5.0);
/// Where the player's car starts: a few metres from the player, same crossroads.
pub const HERO_CAR_SPAWN: Vec3 = Vec3::new(0.0, 0.0, 0.0);
/// How close the player must be to a car to enter it (m).
pub const ENTER_RADIUS: f32 = 5.5;

// ---------------------------------------------------------------------------
// Entity markers and shared gameplay state.
// ---------------------------------------------------------------------------

/// The on-foot character.
#[derive(Component)]
pub struct Player;

/// The one car the player can drive.
#[derive(Component)]
pub struct PlayerCar;

/// An AI traffic car.
#[derive(Component)]
pub struct TrafficCar;

/// Motion state of a drivable (player) car.
#[derive(Component, Debug, Default)]
pub struct Vehicle {
    /// Forward speed, m/s (negative is reverse).
    pub speed: f32,
    /// Heading in radians: forward is `(sin yaw, 0, cos yaw)`.
    pub yaw: f32,
    /// Current steering input, -1..1.
    pub steer: f32,
}

/// Which vehicle the player is currently driving, if any.
#[derive(Resource, Default)]
pub struct Driving {
    pub vehicle: Option<Entity>,
}

impl Driving {
    pub fn is_driving(&self) -> bool {
        self.vehicle.is_some()
    }
}

/// Wanted level: 0..=5 stars, each star decays after a quiet spell.
#[derive(Resource, Default, Debug)]
pub struct Wanted {
    pub level: u32,
    /// Seconds since the last offence (drives the decay).
    pub heat: f32,
}

impl Wanted {
    pub const MAX: u32 = 5;
    /// Seconds without a new offence before one star is lost.
    pub const DECAY_SECS: f32 = 12.0;

    /// Register a fresh offence: one more star, capped, decay timer reset.
    pub fn offense(&mut self) {
        self.level = (self.level + 1).min(Self::MAX);
        self.heat = 0.0;
    }

    /// Advance the decay timer. Returns true when a star was just lost.
    pub fn tick(&mut self, dt: f32) -> bool {
        if self.level == 0 {
            self.heat = 0.0;
            return false;
        }
        self.heat += dt;
        if self.heat >= Self::DECAY_SECS {
            self.heat = 0.0;
            self.level -= 1;
            true
        } else {
            false
        }
    }
}

/// In-game clock. `hours` is 0..24 and wraps.
#[derive(Resource, Debug, Clone)]
pub struct TimeOfDay {
    pub hours: f32,
}

impl Default for TimeOfDay {
    fn default() -> Self {
        Self { hours: 10.5 }
    }
}

impl TimeOfDay {
    /// Real seconds for one full in-game day.
    pub const DAY_LEN_SECS: f32 = 900.0;

    pub fn advance(&mut self, dt: f32) {
        self.hours = (self.hours + dt * 24.0 / Self::DAY_LEN_SECS) % 24.0;
    }

    pub fn clock_string(&self) -> String {
        let h = self.hours.floor() as u32 % 24;
        let m = (self.hours.fract() * 60.0) as u32;
        format!("{h:02}:{m:02}")
    }
}

// ---------------------------------------------------------------------------
// Static collision helpers shared by city and vehicles.
// ---------------------------------------------------------------------------

/// Axis-aligned box on the XZ plane.
#[derive(Clone, Copy, Debug)]
pub struct Aabb2 {
    pub center: Vec2,
    pub half: Vec2,
}

impl Aabb2 {
    pub fn new(center: Vec2, half: Vec2) -> Self {
        Self { center, half }
    }

    /// True when a circle of radius `r` around `p` overlaps this box.
    pub fn blocks_circle(&self, p: Vec2, r: f32) -> bool {
        let min = self.center - self.half;
        let max = self.center + self.half;
        let closest = p.clamp(min, max);
        closest.distance_squared(p) < r * r
    }
}

/// Building footprints and other solid obstacles the city exposes.
#[derive(Resource, Default, Deref, DerefMut)]
pub struct Obstacles(pub Vec<Aabb2>);

impl Obstacles {
    pub fn blocked(&self, p: Vec2, r: f32) -> bool {
        self.0.iter().any(|b| b.blocks_circle(p, r))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn road_lines_span_the_city() {
        assert_eq!(road_line(0), -CITY_HALF);
        assert_eq!(road_line(GRID), CITY_HALF);
        assert!((road_line(1) - road_line(0) - CELL).abs() < 1e-4);
    }

    #[test]
    fn lane_offset_is_half_a_road_to_the_right() {
        // Driving towards +Z, the right-hand lane is towards -X.
        assert_eq!(lane_offset(Vec2::Y), Vec2::NEG_X * LANE_OFFSET);
        assert_eq!(lane_offset(Vec2::X), Vec2::Y * LANE_OFFSET);
    }

    #[test]
    fn wanted_rises_caps_and_decays() {
        let mut w = Wanted::default();
        for _ in 0..10 {
            w.offense();
        }
        assert_eq!(w.level, Wanted::MAX);
        assert!(!w.tick(Wanted::DECAY_SECS - 0.1));
        assert!(w.tick(0.2));
        assert_eq!(w.level, Wanted::MAX - 1);
        for _ in 0..10 {
            w.tick(Wanted::DECAY_SECS);
        }
        assert_eq!(w.level, 0);
        assert!(!w.tick(100.0));
    }

    #[test]
    fn aabb_blocks_circles() {
        let b = Aabb2::new(Vec2::ZERO, Vec2::splat(1.0));
        assert!(b.blocks_circle(Vec2::new(1.4, 0.0), 0.5));
        assert!(!b.blocks_circle(Vec2::new(2.0, 0.0), 0.5));
        assert!(b.blocks_circle(Vec2::new(0.2, 0.2), 0.1));
    }
}
