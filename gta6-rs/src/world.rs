//! The city: ground, roads, blocks, buildings, palms, beach, water, sun and
//! the day/night cycle. Fills in `core::Obstacles` with building footprints.
//!
//! Everything is built from Bevy's primitive meshes over one small palette of
//! shared meshes and materials, so the whole world is a few dozen assets and a
//! few hundred entities: the ground/beach/water planes, 14 road strips, 36
//! pavement pads, 1-3 buildings per block, the palms, the beach props, the
//! street lamps and the sun. Lane dashes, palm crowns, window panes, entrance
//! bands and beach furniture are merged into single meshes, so each of those
//! costs one entity instead of one per dash, leaf or window.
//!
//! Interface contract for the world worker:
//! - keep `WorldPlugin` public with this name (main.rs adds it);
//! - `Obstacles` must contain every building footprint (XZ `Aabb2`);
//! - advance `TimeOfDay` every frame and drive sunlight/sky colours from it;
//! - never edit `core.rs`, `main.rs`, `Cargo.toml` or other modules' files.

use std::f32::consts::{PI, TAU};

use bevy::pbr::CascadeShadowConfigBuilder;
use bevy::prelude::*;

use crate::core::*;

// ---------------------------------------------------------------------------
// Plugin
// ---------------------------------------------------------------------------

pub struct WorldPlugin;

impl Plugin for WorldPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Obstacles>()
            .init_resource::<TimeOfDay>()
            .init_resource::<LampState>()
            .init_resource::<AmbientLight>()
            .add_systems(Startup, setup_city)
            .add_systems(Update, advance_day_night);
    }
}

/// The one directional light that stands in for the sun.
#[derive(Component)]
struct Sun;

/// The point light of a street lamp (its pole and bulb are separate entities).
#[derive(Component)]
struct StreetLamp;

/// Whether the street lamps are lit. The shared lamp materials are only edited
/// when this flips, not every frame.
#[derive(Resource, Default)]
struct LampState {
    lit: bool,
}

// ---------------------------------------------------------------------------
// World dimensions
// ---------------------------------------------------------------------------

/// Half-size of the pale ground plane (m).
const GROUND_HALF: f32 = 700.0;
/// The ground stops here (north of the beach) so it never hides the sea.
const GROUND_CENTRE_Z: f32 = -350.0;

/// Height of the road surface (m). Actors stand at y = 0, so the surfaces stay
/// only a couple of centimetres proud of the ground instead of swallowing them.
const ROAD_H: f32 = 0.02;
/// Height of a pavement pad (m).
const PAD_H: f32 = 0.04;
/// How far the road and pavement boxes reach below y = 0, so their undersides
/// never z-fight with the ground plane (m).
const SURFACE_SKIRT: f32 = 0.06;
/// Sand top and water surface heights (m).
const SAND_Y: f32 = 0.02;
const WATER_Y: f32 = -0.2;
/// Width of the beach and the sea (m).
const BEACH_WIDTH: f32 = 1400.0;
const WATER_WIDTH: f32 = 1400.0;
const WATER_DEPTH: f32 = 700.0;
const SHORE_DEPTH: f32 = 10.0;

/// Lane dashes: length, spacing and height above the asphalt (m).
const DASH_LEN: f32 = 5.0;
const DASH_STEP: f32 = 14.0;
const DASH_Y: f32 = ROAD_H + 0.012;

/// Buildings keep at least this far inside the pavement pad (m).
const BLOCK_MARGIN: f32 = 7.0;
/// Usable half-size of a block interior (m).
const INTERIOR_HALF: f32 = BLOCK * 0.5 - BLOCK_MARGIN;
/// Gap left between two buildings sharing a block (m).
const SLOT_GAP: f32 = 2.0;
/// Smallest and largest building footprint side (m).
const MIN_FOOT: f32 = 18.0;
const MAX_FOOT: f32 = 44.0;
/// Breathing room kept between a footprint and its slot edge (m).
const MIN_INSET: f32 = 1.25;
/// Height of the ground-floor entrance band around a building (m).
const BASE_H: f32 = 0.95;
/// Vertical pitch and height of one window row on a facade (m).
const WINDOW_PITCH: f32 = 3.4;
const WINDOW_H: f32 = 1.6;
/// Distance from a block edge to the palm standing at its corner (m).
const PALM_CORNER_INSET: f32 = 2.6;

/// Collision half-size of a palm trunk and a lamp post (m).
const PALM_HALF: f32 = 0.35;
const LAMP_HALF: f32 = 0.15;

/// Street lamp output (lumens) and reach (m).
const LAMP_LUMENS: f32 = 160_000.0;
const LAMP_RANGE: f32 = 30.0;

// ---------------------------------------------------------------------------
// Sun, sky and the day/night cycle (pure helpers, unit tested below)
// ---------------------------------------------------------------------------

/// Hour the sun rises.
pub const SUNRISE: f32 = 6.0;
/// Hour the sun sets.
pub const SUNSET: f32 = 19.0;
/// Sun altitude at noon, in radians (~65 degrees).
const MAX_SUN_ELEVATION: f32 = 1.13;
/// Illuminance of the sun when it is straight up (lux).
///
/// Kept well under real full daylight: with a weak constant fill light the
/// default sun:ambient ratio leaves unlit faces and shadows pitch black.
const SUN_PEAK_LUX: f32 = 24_000.0;

const NIGHT_AMBIENT: [f32; 3] = [0.36, 0.44, 0.80];
const DAY_AMBIENT: [f32; 3] = [0.78, 0.85, 0.97];
const WARM_AMBIENT: [f32; 3] = [0.95, 0.70, 0.52];

const SUN_LOW: [f32; 3] = [1.00, 0.48, 0.22];
const SUN_HIGH: [f32; 3] = [1.00, 0.96, 0.88];

/// Sky colour keyframes over a day: (hour, linear-ish sRGB triple).
const SKY_KEYS: [(f32, [f32; 3]); 12] = [
    (0.0, [0.03, 0.04, 0.11]),  // midnight navy
    (4.6, [0.05, 0.07, 0.17]),  // last of the night
    (5.9, [0.55, 0.38, 0.42]),  // first light
    (6.5, [0.98, 0.66, 0.42]),  // sunrise orange
    (7.8, [0.78, 0.78, 0.92]),  // morning haze
    (9.6, [0.44, 0.70, 0.98]),  // morning blue
    (12.5, [0.36, 0.63, 0.98]), // noon
    (16.5, [0.45, 0.70, 0.97]), // afternoon
    (18.6, [0.99, 0.62, 0.34]), // sunset orange
    (19.4, [0.93, 0.44, 0.47]), // pink dusk
    (20.6, [0.26, 0.19, 0.40]), // violet evening
    (22.4, [0.05, 0.06, 0.16]), // night
];

/// Sun altitude in radians: positive by day, negative at night.
///
/// The day runs from [`SUNRISE`] to [`SUNSET`] on a half sine, so the sun is on
/// the horizon at both ends and reaches [`MAX_SUN_ELEVATION`] around noon; the
/// night is the mirrored half sine, which keeps the curve continuous.
pub fn sun_elevation(hours: f32) -> f32 {
    let h = hours.rem_euclid(24.0);
    if (SUNRISE..=SUNSET).contains(&h) {
        (MAX_SUN_ELEVATION * (PI * (h - SUNRISE) / (SUNSET - SUNRISE)).sin()).max(0.0)
    } else {
        let night_len = 24.0 - SUNSET + SUNRISE;
        let t = (h - SUNSET).rem_euclid(24.0) / night_len;
        -MAX_SUN_ELEVATION * (PI * t).sin()
    }
}

/// Azimuth of the sun in radians: 0 at sunrise (east), `PI` at sunset (west),
/// continuing around the far side of the world overnight.
fn sun_azimuth(hours: f32) -> f32 {
    let h = hours.rem_euclid(24.0);
    if (SUNRISE..=SUNSET).contains(&h) {
        PI * (h - SUNRISE) / (SUNSET - SUNRISE)
    } else {
        let night_len = 24.0 - SUNSET + SUNRISE;
        PI + PI * (h - SUNSET).rem_euclid(24.0) / night_len
    }
}

/// Unit vector from the world towards the sun.
pub fn sun_direction(hours: f32) -> Vec3 {
    let elevation = sun_elevation(hours);
    let azimuth = sun_azimuth(hours);
    let horizontal = elevation.cos();
    Vec3::new(
        azimuth.cos() * horizontal,
        elevation.sin(),
        azimuth.sin() * horizontal,
    )
}

/// How hard the sun lights the city, in lux. Zero once it is below the horizon.
pub fn sun_illuminance(hours: f32) -> f32 {
    let height = sun_elevation(hours).sin();
    if height <= 0.0 {
        0.0
    } else {
        let t = ease(height / 0.55);
        400.0 + (SUN_PEAK_LUX - 400.0) * t
    }
}

/// Tint of the sunlight: deep orange on the horizon, white-yellow overhead.
pub fn sun_rgb(hours: f32) -> [f32; 3] {
    let height = sun_elevation(hours).sin();
    mix3(SUN_LOW, SUN_HIGH, ease((height - 0.02) / 0.5))
}

/// The sky itself: bright blue by day, orange/pink around sunset, navy at night.
pub fn sky_rgb(hours: f32) -> [f32; 3] {
    let h = hours.rem_euclid(24.0);
    let n = SKY_KEYS.len();
    for i in 0..n {
        let (t0, c0) = SKY_KEYS[i];
        let (t1, c1) = SKY_KEYS[(i + 1) % n];
        // The last key wraps around to the first one across midnight.
        let (span, t) = if t1 > t0 {
            (t1 - t0, h - t0)
        } else {
            let t = if h >= t0 { h - t0 } else { h + 24.0 - t0 };
            (t1 + 24.0 - t0, t)
        };
        if (0.0..=span).contains(&t) {
            return mix3(c0, c1, t / span);
        }
    }
    SKY_KEYS[0].1
}

/// Sky colour as used by the camera clear colour.
pub fn sky_color(hours: f32) -> Color {
    let c = sky_rgb(hours);
    Color::srgb(c[0], c[1], c[2])
}

/// Soft fill light: (colour, brightness) for the [`AmbientLight`] resource.
pub fn ambient_rgb(hours: f32) -> ([f32; 3], f32) {
    let height = sun_elevation(hours).sin();
    let up = ease((height + 0.10) / 0.45);
    // Warm the fill near the horizon (dawn, dusk) and drop it once it is dark.
    let warmth = ease((height + 0.12) / 0.14) * (1.0 - ease((height - 0.02) / 0.32));
    let base = mix3(NIGHT_AMBIENT, DAY_AMBIENT, up);
    // Night keeps a little moonlight about it, so the skyline still reads.
    (mix3(base, WARM_AMBIENT, warmth * 0.7), 90.0 + 800.0 * up)
}

/// Ambient light colour and brightness, ready for the resource.
pub fn ambient_for(hours: f32) -> (Color, f32) {
    let (c, brightness) = ambient_rgb(hours);
    (Color::srgb(c[0], c[1], c[2]), brightness)
}

/// Street lamps burn from dusk to the morning.
pub fn lamps_on(hours: f32) -> bool {
    let h = hours.rem_euclid(24.0);
    !(6.5..19.0).contains(&h)
}

/// Smooth 0..1 ramp (Hermite).
fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mix3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

// ---------------------------------------------------------------------------
// Startup: assets and world geometry
// ---------------------------------------------------------------------------

/// Shared meshes and materials. Built once, then kept alive by this resource.
#[derive(Resource)]
struct CityAssets {
    cube: Handle<Mesh>,
    cylinder: Handle<Mesh>,
    sphere: Handle<Mesh>,
    ground_plane: Handle<Mesh>,
    beach_plane: Handle<Mesh>,
    water_plane: Handle<Mesh>,
    dashes: Handle<Mesh>,
    crowns: [Handle<Mesh>; 2],

    ground: Handle<StandardMaterial>,
    asphalt: Handle<StandardMaterial>,
    sidewalk: Handle<StandardMaterial>,
    sand: Handle<StandardMaterial>,
    shore: Handle<StandardMaterial>,
    water: Handle<StandardMaterial>,
    lane: Handle<StandardMaterial>,
    roof: Handle<StandardMaterial>,
    metal: Handle<StandardMaterial>,
    bark: Handle<StandardMaterial>,
    leaves: [Handle<StandardMaterial>; 2],
    neon: [Handle<StandardMaterial>; 2],
    bulb: Handle<StandardMaterial>,
    pastel: [Handle<StandardMaterial>; 6],
    plinth: Handle<StandardMaterial>,
    window: Handle<StandardMaterial>,
    window_lit: Handle<StandardMaterial>,
    awning: [Handle<StandardMaterial>; 3],
}

impl CityAssets {
    fn new(meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>) -> Self {
        // A unit cylinder with its base on y = 0, so a transform can scale it
        // into lamp posts and palm trunks straight from the ground.
        let mut cylinder = Mesh::from(Cylinder::new(1.0, 1.0));
        cylinder.translate_by(Vec3::Y * 0.5);

        Self {
            cube: meshes.add(Cuboid::new(1.0, 1.0, 1.0)),
            cylinder: meshes.add(cylinder),
            sphere: meshes.add(Sphere::new(1.0)),
            ground_plane: meshes.add(
                Plane3d::default()
                    .mesh()
                    .size(GROUND_HALF * 2.0, GROUND_HALF * 2.0),
            ),
            beach_plane: meshes.add(
                Plane3d::default()
                    .mesh()
                    .size(BEACH_WIDTH, WATER_START_Z - BEACH_START_Z),
            ),
            water_plane: meshes.add(Plane3d::default().mesh().size(WATER_WIDTH, WATER_DEPTH)),
            dashes: meshes.add(lane_markings_mesh()),
            crowns: [
                meshes.add(palm_crown_mesh(7, 0.42)),
                meshes.add(palm_crown_mesh(6, 0.62)),
            ],

            ground: solid(materials, Color::srgb(0.72, 0.70, 0.63), 0.95, 0.0),
            asphalt: solid(materials, Color::srgb(0.10, 0.10, 0.12), 0.92, 0.0),
            // Warm limestone pavement: it has to read against the asphalt.
            sidewalk: solid(materials, Color::srgb(0.87, 0.80, 0.67), 0.9, 0.0),
            sand: solid(materials, Color::srgb(0.93, 0.85, 0.66), 1.0, 0.0),
            shore: solid(materials, Color::srgb(0.97, 0.95, 0.88), 0.75, 0.0),
            water: solid(materials, Color::srgb(0.05, 0.42, 0.52), 0.10, 0.25),
            lane: solid(materials, Color::srgb(0.94, 0.94, 0.90), 0.8, 0.0),
            roof: solid(materials, Color::srgb(0.83, 0.81, 0.78), 0.9, 0.0),
            metal: solid(materials, Color::srgb(0.30, 0.31, 0.34), 0.45, 0.7),
            bark: solid(materials, Color::srgb(0.42, 0.30, 0.20), 1.0, 0.0),
            leaves: [
                solid(materials, Color::srgb(0.16, 0.55, 0.27), 0.85, 0.0),
                solid(materials, Color::srgb(0.22, 0.64, 0.33), 0.85, 0.0),
            ],
            // Neon and lamps start in daylight, so build them from the same
            // glow helpers the day/night system uses.
            neon: [
                glow(
                    materials,
                    Color::srgb(0.05, 0.03, 0.06),
                    neon_glow(0, false),
                ),
                glow(
                    materials,
                    Color::srgb(0.03, 0.05, 0.06),
                    neon_glow(1, false),
                ),
            ],
            bulb: glow(materials, Color::srgb(0.08, 0.07, 0.06), bulb_glow(false)),
            pastel: VICE_PASTELS
                .map(|c| solid(materials, Color::srgb(c[0], c[1], c[2]), 0.85, 0.0)),
            plinth: solid(materials, Color::srgb(0.34, 0.32, 0.31), 0.9, 0.0),
            window: solid(materials, Color::srgb(0.07, 0.11, 0.16), 0.18, 0.25),
            window_lit: glow(materials, Color::srgb(0.24, 0.18, 0.12), window_glow(false)),
            awning: AWNING_COLOURS
                .map(|c| solid(materials, Color::srgb(c[0], c[1], c[2]), 0.85, 0.0)),
        }
    }
}

/// Parasol and towel colours: bright enough to read from the road.
const AWNING_COLOURS: [[f32; 3]; 3] = [[0.93, 0.26, 0.30], [0.18, 0.72, 0.84], [0.98, 0.78, 0.24]];

/// Vice City building palette: pink, peach, mint, cream, lavender, coral.
const VICE_PASTELS: [[f32; 3]; 6] = [
    [0.97, 0.62, 0.70],
    [0.98, 0.78, 0.58],
    [0.64, 0.90, 0.78],
    [0.97, 0.93, 0.78],
    [0.76, 0.72, 0.93],
    [0.98, 0.58, 0.52],
];

fn solid(
    materials: &mut Assets<StandardMaterial>,
    color: Color,
    roughness: f32,
    metallic: f32,
) -> Handle<StandardMaterial> {
    materials.add(StandardMaterial {
        base_color: color,
        perceptual_roughness: roughness,
        metallic,
        ..default()
    })
}

fn glow(
    materials: &mut Assets<StandardMaterial>,
    base_color: Color,
    emissive: LinearRgba,
) -> Handle<StandardMaterial> {
    materials.add(StandardMaterial {
        base_color,
        emissive,
        perceptual_roughness: 0.5,
        ..default()
    })
}

fn setup_city(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut obstacles: ResMut<Obstacles>,
) {
    let assets = CityAssets::new(&mut meshes, &mut materials);

    spawn_ground(&mut commands, &assets);
    spawn_roads(&mut commands, &assets);
    spawn_blocks(&mut commands, &mut meshes, &assets, &mut obstacles);
    spawn_palms(&mut commands, &assets, &mut obstacles);
    spawn_beach_props(&mut commands, &mut meshes, &assets, &mut obstacles);
    spawn_street_lamps(&mut commands, &assets, &mut obstacles);
    spawn_sun(&mut commands);

    commands.insert_resource(assets);
}

/// Spawn a box of unit-mesh scale `size` centred on `translation`.
fn spawn_box(
    commands: &mut Commands,
    mesh: &Handle<Mesh>,
    material: &Handle<StandardMaterial>,
    translation: Vec3,
    size: Vec3,
) {
    commands.spawn((
        Mesh3d(mesh.clone()),
        MeshMaterial3d(material.clone()),
        Transform::from_translation(translation).with_scale(size),
    ));
}

fn spawn_plane(
    commands: &mut Commands,
    mesh: &Handle<Mesh>,
    material: &Handle<StandardMaterial>,
    translation: Vec3,
) {
    commands.spawn((
        Mesh3d(mesh.clone()),
        MeshMaterial3d(material.clone()),
        Transform::from_translation(translation),
    ));
}

fn spawn_ground(commands: &mut Commands, a: &CityAssets) {
    // The city sits on a big pale apron; it ends before the sea so it can
    // never occlude the water plane.
    spawn_plane(
        commands,
        &a.ground_plane,
        &a.ground,
        Vec3::new(0.0, 0.0, GROUND_CENTRE_Z),
    );

    // Sand between the last road line and the water.
    spawn_plane(
        commands,
        &a.beach_plane,
        &a.sand,
        Vec3::new(0.0, SAND_Y, (BEACH_START_Z + WATER_START_Z) * 0.5),
    );

    // Wet shoreline: a strip that bridges the step from sand down to the sea
    // and hides the near edge of the water plane.
    let top = SAND_Y + 0.01;
    let bottom = WATER_Y - 0.12;
    spawn_box(
        commands,
        &a.cube,
        &a.shore,
        Vec3::new(0.0, (top + bottom) * 0.5, WATER_START_Z - SHORE_DEPTH * 0.5),
        Vec3::new(BEACH_WIDTH, top - bottom, SHORE_DEPTH),
    );

    spawn_plane(
        commands,
        &a.water_plane,
        &a.water,
        Vec3::new(0.0, WATER_Y, WATER_START_Z + WATER_DEPTH * 0.5),
    );

    // Centre dashes for every road, merged into a single mesh.
    commands.spawn((
        Mesh3d(a.dashes.clone()),
        MeshMaterial3d(a.lane.clone()),
        Transform::IDENTITY,
    ));
}

fn spawn_roads(commands: &mut Commands, a: &CityAssets) {
    // The north-south roads run on to the beach, the east-west ones stop at
    // the city edge; both keep half a road width beyond the outer line.
    let north = -CITY_HALF - ROAD_W * 0.5;
    let south = BEACH_START_Z;
    let mid_z = (north + south) * 0.5;
    let span_x = CITY_HALF * 2.0 + ROAD_W;
    // Sunk a little below the ground so the box has no face on y = 0.
    let y = (ROAD_H - SURFACE_SKIRT) * 0.5;
    let thick = ROAD_H + SURFACE_SKIRT;

    for i in 0..=GRID {
        let line = road_line(i);

        spawn_box(
            commands,
            &a.cube,
            &a.asphalt,
            Vec3::new(line, y, mid_z),
            Vec3::new(ROAD_W, thick, south - north),
        );
        spawn_box(
            commands,
            &a.cube,
            &a.asphalt,
            Vec3::new(0.0, y, line),
            Vec3::new(span_x, thick, ROAD_W),
        );
    }
}

/// Detail merged into a few static meshes while the blocks are built: the
/// ground-floor band of every building, its dark windows and the panes that
/// light up after dark.
#[derive(Default)]
struct Facades {
    bases: Option<Mesh>,
    panes: Option<Mesh>,
    lit: Option<Mesh>,
}

impl Facades {
    /// Entrance band around the foot of a building, a little proud of the wall.
    fn add_base(&mut self, pos: Vec2, footprint: Vec2) {
        let slab = Mesh::from(Cuboid::new(1.0, 1.0, 1.0)).transformed_by(
            Transform::from_translation(Vec3::new(pos.x, PAD_H + BASE_H * 0.5, pos.y))
                .with_scale(Vec3::new(footprint.x + 0.5, BASE_H, footprint.y + 0.5)),
        );
        merge_part(&mut self.bases, slab);
    }

    /// A grid of window panes on all four facades, above the entrance band.
    fn add_windows(&mut self, rng: &mut Rng, pos: Vec2, footprint: Vec2, height: f32) {
        // (outward normal, pane yaw, distance from centre to the wall, facade width)
        let faces = [
            (Vec2::Y, 0.0, footprint.y * 0.5, footprint.x),
            (Vec2::NEG_Y, PI, footprint.y * 0.5, footprint.x),
            (Vec2::X, PI * 0.5, footprint.x * 0.5, footprint.y),
            (Vec2::NEG_X, -PI * 0.5, footprint.x * 0.5, footprint.y),
        ];

        for (normal, yaw, wall, width) in faces {
            let (columns, rows) = facade_grid(width, height);
            let pitch = width / columns as f32;
            let pane_w = (pitch * 0.55).min(1.5);
            let tangent = Vec2::new(-normal.y, normal.x);
            let rotation = Quat::from_rotation_y(yaw);

            for row in 0..rows {
                let y = PAD_H + BASE_H + 1.5 + row as f32 * WINDOW_PITCH;
                for column in 0..columns {
                    let lateral = (column as f32 + 0.5) * pitch - width * 0.5;
                    let at = pos + normal * (wall + 0.03) + tangent * lateral;
                    let pane = Mesh::from(Cuboid::new(pane_w, WINDOW_H, 0.12)).transformed_by(
                        Transform::from_translation(Vec3::new(at.x, y, at.y))
                            .with_rotation(rotation),
                    );
                    // Some of the windows are lit from inside after dark.
                    if rng.chance(0.18) {
                        merge_part(&mut self.lit, pane);
                    } else {
                        merge_part(&mut self.panes, pane);
                    }
                }
            }
        }
    }

    /// Spawn the merged meshes: three entities for the whole city.
    fn spawn(self, commands: &mut Commands, meshes: &mut Assets<Mesh>, a: &CityAssets) {
        for (mesh, material) in [
            (self.bases, &a.plinth),
            (self.panes, &a.window),
            (self.lit, &a.window_lit),
        ] {
            if let Some(mesh) = mesh {
                commands.spawn((
                    Mesh3d(meshes.add(mesh)),
                    MeshMaterial3d(material.clone()),
                    Transform::IDENTITY,
                ));
            }
        }
    }
}

fn spawn_blocks(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    a: &CityAssets,
    obstacles: &mut Obstacles,
) {
    let mut rng = Rng::seed(0x0BEE_F00D);
    let mut facades = Facades::default();

    for gx in 0..GRID {
        for gz in 0..GRID {
            let centre = Vec2::new(road_line(gx) + CELL * 0.5, road_line(gz) + CELL * 0.5);

            // Raised limestone pavement pad filling the block.
            spawn_box(
                commands,
                &a.cube,
                &a.sidewalk,
                Vec3::new(centre.x, (PAD_H - SURFACE_SKIRT) * 0.5, centre.y),
                Vec3::new(BLOCK, PAD_H + SURFACE_SKIRT, BLOCK),
            );

            let count = 1 + rng.below(3);
            let along_x = rng.coin();
            let ratio = rng.range(0.4, 0.6);
            for slot in block_slots(count, along_x, ratio) {
                spawn_building(commands, a, obstacles, &mut facades, &mut rng, centre, slot);
            }
        }
    }

    facades.spawn(commands, meshes, a);
}

fn spawn_building(
    commands: &mut Commands,
    a: &CityAssets,
    obstacles: &mut Obstacles,
    facades: &mut Facades,
    rng: &mut Rng,
    block: Vec2,
    slot: Slot,
) {
    let footprint = footprint_within(slot.half, rng);
    let slack = slot.half - footprint * 0.5;
    let jitter = Vec2::new(
        rng.range(-slack.x, slack.x) * 0.7,
        rng.range(-slack.y, slack.y) * 0.7,
    );
    let pos = block + slot.center + jitter;

    let height = height_for(pos, rng);
    let body = &a.pastel[rng.below(a.pastel.len() as u32) as usize];
    spawn_box(
        commands,
        &a.cube,
        body,
        Vec3::new(pos.x, PAD_H + height * 0.5, pos.y),
        Vec3::new(footprint.x, height, footprint.y),
    );

    // Entrance band and windows, merged into the city-wide meshes.
    facades.add_base(pos, footprint);
    facades.add_windows(rng, pos, footprint, height);

    // Roof slab, inset or slightly overhanging.
    let overhang = rng.range(-1.2, 0.9);
    let roof_h = rng.range(0.6, 1.5);
    let roof = Vec2::new(
        (footprint.x + overhang * 2.0).max(3.0),
        (footprint.y + overhang * 2.0).max(3.0),
    );
    spawn_box(
        commands,
        &a.cube,
        &a.roof,
        Vec3::new(pos.x, PAD_H + height + roof_h * 0.5, pos.y),
        Vec3::new(roof.x, roof_h, roof.y),
    );
    let roof_top = PAD_H + height + roof_h;

    // Neon accent band on the street-facing wall.
    if height > 14.0 && rng.chance(0.4) {
        let band = &a.neon[rng.below(a.neon.len() as u32) as usize];
        spawn_box(
            commands,
            &a.cube,
            band,
            // Just under the roof line, above the top row of windows.
            Vec3::new(
                pos.x,
                PAD_H + height - 1.4,
                pos.y + footprint.y * 0.5 + 0.06,
            ),
            Vec3::new(footprint.x * 0.86, 0.5, 0.14),
        );
    }

    // Rooftop plant room on the taller buildings.
    if height > 20.0 && rng.chance(0.4) {
        let w = (footprint.x * 0.32).clamp(3.0, 9.0);
        let d = (footprint.y * 0.32).clamp(3.0, 9.0);
        let h = rng.range(1.8, 3.2);
        spawn_box(
            commands,
            &a.cube,
            &a.roof,
            Vec3::new(pos.x, roof_top + h * 0.5, pos.y),
            Vec3::new(w, h, d),
        );
    }

    obstacles.push(Aabb2::new(pos, footprint * 0.5));
}

fn spawn_palms(commands: &mut Commands, a: &CityAssets, obstacles: &mut Obstacles) {
    let mut rng = Rng::seed(0x9A1F_5EED);

    // Two rows along the beach, just behind the shore.
    for row in 0..2 {
        let z = BEACH_START_Z + 24.0 + row as f32 * 72.0;
        for i in 0..9 {
            let x = -480.0 + i as f32 * 120.0 + rng.range(-16.0, 16.0);
            let z = z + rng.range(-6.0, 6.0);
            spawn_palm(commands, a, obstacles, &mut rng, Vec3::new(x, SAND_Y, z));
        }
    }

    // A few on the block pavements, at a corner of every third block.
    for gx in 0..GRID {
        for gz in 0..GRID {
            if (gx + gz) % 3 != 0 {
                continue;
            }
            let pos = block_corner(
                gx,
                gz,
                if rng.coin() { 1.0 } else { -1.0 },
                if rng.coin() { 1.0 } else { -1.0 },
            );
            spawn_palm(
                commands,
                a,
                obstacles,
                &mut rng,
                Vec3::new(pos.x, PAD_H, pos.y),
            );
        }
    }
}

fn spawn_palm(
    commands: &mut Commands,
    a: &CityAssets,
    obstacles: &mut Obstacles,
    rng: &mut Rng,
    base: Vec3,
) {
    let height = rng.range(5.0, 9.0);
    let radius = rng.range(0.25, 0.35);

    commands.spawn((
        Mesh3d(a.cylinder.clone()),
        MeshMaterial3d(a.bark.clone()),
        Transform::from_translation(base).with_scale(Vec3::new(radius, height, radius)),
    ));

    let crown = &a.crowns[rng.below(a.crowns.len() as u32) as usize];
    let leaf = &a.leaves[rng.below(a.leaves.len() as u32) as usize];
    let scale = rng.range(0.85, 1.2);
    commands.spawn((
        Mesh3d(crown.clone()),
        MeshMaterial3d(leaf.clone()),
        Transform::from_translation(base + Vec3::Y * height)
            .with_rotation(Quat::from_rotation_y(rng.range(0.0, TAU)))
            .with_scale(Vec3::splat(scale)),
    ));

    // The trunk is solid: the player and the cars have to go round it.
    obstacles.push(Aabb2::new(
        Vec2::new(base.x, base.z),
        Vec2::splat(PALM_HALF),
    ));
}

fn spawn_street_lamps(commands: &mut Commands, a: &CityAssets, obstacles: &mut Obstacles) {
    // Along both kerbs of the central avenue.
    let kerb = ROAD_W * 0.5 + 1.3;
    let avenue = road_line(GRID / 2);
    for (i, z) in [-210.0, -126.0, -42.0, 42.0, 126.0, 210.0]
        .into_iter()
        .enumerate()
    {
        let side = if i % 2 == 0 { 1.0 } else { -1.0 };
        spawn_lamp(
            commands,
            a,
            obstacles,
            Vec3::new(avenue + side * kerb, PAD_H, z),
        );
    }

    // And a line of them along the beachfront.
    for (x, dz) in [(-70.0, 6.0), (70.0, 6.0), (-70.0, 70.0), (70.0, 70.0)] {
        spawn_lamp(
            commands,
            a,
            obstacles,
            Vec3::new(x, SAND_Y, BEACH_START_Z + dz),
        );
    }
}

fn spawn_lamp(commands: &mut Commands, a: &CityAssets, obstacles: &mut Obstacles, base: Vec3) {
    spawn_box(
        commands,
        &a.cylinder,
        &a.metal,
        base,
        Vec3::new(0.11, 5.4, 0.11),
    );
    commands.spawn((
        Mesh3d(a.sphere.clone()),
        MeshMaterial3d(a.bulb.clone()),
        Transform::from_translation(base + Vec3::Y * 5.55).with_scale(Vec3::splat(0.32)),
    ));
    commands.spawn((
        PointLight {
            color: Color::srgb(1.0, 0.86, 0.62),
            intensity: 0.0,
            range: LAMP_RANGE,
            radius: 0.35,
            shadows_enabled: false,
            ..default()
        },
        Transform::from_translation(base + Vec3::Y * 5.2),
        StreetLamp,
    ));

    // The post is solid: the player and the cars have to go round it.
    obstacles.push(Aabb2::new(
        Vec2::new(base.x, base.z),
        Vec2::splat(LAMP_HALF),
    ));
}

/// Parasols and towels on the dry sand, so the beach reads as a beach from the
/// road. Every colour's furniture is merged into one mesh.
fn spawn_beach_props(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    a: &CityAssets,
    obstacles: &mut Obstacles,
) {
    let mut rng = Rng::seed(0x5EA5_1DE5);
    let mut poles: Option<Mesh> = None;
    let mut canopies: [Option<Mesh>; 3] = [None, None, None];
    let mut towels: [Option<Mesh>; 3] = [None, None, None];

    // Spread along the beach, clear of the avenue's run down to the water.
    for x in [-172.0, -94.0, 76.0, 144.0, 198.0] {
        let pos = Vec2::new(
            x + rng.range(-7.0, 7.0),
            WATER_START_Z - 46.0 + rng.range(-7.0, 7.0),
        );
        let colour = rng.below(3) as usize;
        let pole_h = rng.range(2.05, 2.35);

        merge_part(
            &mut poles,
            cylinder_at(Vec3::new(pos.x, SAND_Y, pos.y), 0.06, pole_h),
        );

        // Three stacked discs stand in for a cone canopy.
        let mut top = SAND_Y + pole_h - 0.15;
        for (radius, disc_h) in [(2.10, 0.22), (1.45, 0.20), (0.80, 0.18)] {
            merge_part(
                &mut canopies[colour],
                cylinder_at(Vec3::new(pos.x, top, pos.y), radius, disc_h),
            );
            top += disc_h * 0.9;
        }

        // A towel or two beside it.
        for _ in 0..1 + rng.below(2) {
            let spot = pos + Vec2::new(rng.range(-2.6, 2.6), rng.range(-2.6, 2.6));
            let towel = Mesh::from(Cuboid::new(0.95, 0.04, 1.9)).transformed_by(
                Transform::from_translation(Vec3::new(spot.x, SAND_Y + 0.03, spot.y))
                    .with_rotation(Quat::from_rotation_y(rng.range(0.0, TAU))),
            );
            merge_part(&mut towels[colour], towel);
        }

        // The pole is solid; the fabric is not.
        obstacles.push(Aabb2::new(pos, Vec2::splat(0.25)));
    }

    if let Some(mesh) = poles {
        commands.spawn((
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(a.metal.clone()),
            Transform::IDENTITY,
        ));
    }
    for (i, awning) in a.awning.iter().enumerate() {
        for mesh in [canopies[i].take(), towels[i].take()].into_iter().flatten() {
            commands.spawn((
                Mesh3d(meshes.add(mesh)),
                MeshMaterial3d(awning.clone()),
                Transform::IDENTITY,
            ));
        }
    }
}

/// A cylinder mesh standing on `base`, `radius` wide and `height` tall.
fn cylinder_at(base: Vec3, radius: f32, height: f32) -> Mesh {
    Mesh::from(Cylinder::new(radius, height))
        .transformed_by(Transform::from_translation(base + Vec3::Y * height * 0.5))
}

fn spawn_sun(commands: &mut Commands) {
    commands.spawn((
        DirectionalLight {
            // The day/night system fills these in on the first update.
            illuminance: 0.0,
            shadows_enabled: true,
            ..default()
        },
        CascadeShadowConfigBuilder {
            first_cascade_far_bound: 24.0,
            maximum_distance: 300.0,
            ..default()
        }
        .build(),
        Transform::from_rotation(Quat::from_rotation_x(-0.8)),
        Sun,
    ));
}

// ---------------------------------------------------------------------------
// Update: day/night cycle
// ---------------------------------------------------------------------------

fn advance_day_night(
    time: Res<Time>,
    mut tod: ResMut<TimeOfDay>,
    mut clear: ResMut<ClearColor>,
    mut ambient: ResMut<AmbientLight>,
    assets: Res<CityAssets>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut lamps_state: ResMut<LampState>,
    mut sun: Query<(&mut Transform, &mut DirectionalLight), With<Sun>>,
    mut lamps: Query<&mut PointLight, With<StreetLamp>>,
) {
    tod.advance(time.delta_secs());
    let hours = tod.hours;

    // --- Sun -------------------------------------------------------------
    let direction = sun_direction(hours);
    let tint = sun_rgb(hours);
    let illuminance = sun_illuminance(hours);
    for (mut transform, mut light) in &mut sun {
        // A directional light shines along its local -Z, so point that at the
        // ground along the line from the sun.
        transform.look_to(-direction, Vec3::Y);
        light.illuminance = illuminance;
        light.color = Color::srgb(tint[0], tint[1], tint[2]);
    }

    // --- Sky and fill light ----------------------------------------------
    clear.0 = sky_color(hours);
    let (ambient_color, ambient_brightness) = ambient_for(hours);
    ambient.color = ambient_color;
    ambient.brightness = ambient_brightness;

    // --- Street lamps ----------------------------------------------------
    let on = lamps_on(hours);
    if on != lamps_state.lit {
        lamps_state.lit = on;
        for mut lamp in &mut lamps {
            lamp.intensity = if on { LAMP_LUMENS } else { 0.0 };
        }
        if let Some(bulb) = materials.get_mut(&assets.bulb) {
            bulb.emissive = bulb_glow(on);
        }
        if let Some(window) = materials.get_mut(&assets.window_lit) {
            window.emissive = window_glow(on);
        }
        for (i, handle) in assets.neon.iter().enumerate() {
            if let Some(neon) = materials.get_mut(handle) {
                neon.emissive = neon_glow(i, on);
            }
        }
    }
}

/// Emissive of the lamp bulbs: all but dark by day, warm and bright at night.
fn bulb_glow(lit: bool) -> LinearRgba {
    if lit {
        LinearRgba::rgb(9.0, 6.4, 3.2)
    } else {
        LinearRgba::rgb(0.02, 0.015, 0.01)
    }
}

/// Emissive of the lit window panes: dark by day, warm and lived in at night.
fn window_glow(lit: bool) -> LinearRgba {
    if lit {
        LinearRgba::rgb(1.4, 0.92, 0.40)
    } else {
        LinearRgba::rgb(0.02, 0.015, 0.01)
    }
}

/// Emissive of the neon accent strips, indexed like `CityAssets::neon`.
fn neon_glow(index: usize, lit: bool) -> LinearRgba {
    const NEON: [[f32; 3]; 2] = [[2.4, 0.35, 1.9], [0.30, 2.2, 2.6]];
    let base = NEON[index.min(NEON.len() - 1)];
    let k = if lit { 1.0 } else { 0.10 };
    LinearRgba::rgb(base[0] * k, base[1] * k, base[2] * k)
}

// ---------------------------------------------------------------------------
// City layout helpers (pure, unit tested below)
// ---------------------------------------------------------------------------

/// A rectangular slot inside a block interior, relative to the block centre.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Slot {
    center: Vec2,
    half: Vec2,
}

/// Splits a block interior into `count` (1..=3) building slots.
///
/// `along_x` picks which axis the uneven split runs along, `ratio` (0.4..0.6)
/// how uneven it is. Slots never overlap and never leave the interior.
fn block_slots(count: u32, along_x: bool, ratio: f32) -> Vec<Slot> {
    let h = INTERIOR_HALF;
    let full = h * 2.0;
    let ratio = ratio.clamp(0.4, 0.6);
    let gap_half = SLOT_GAP * 0.5;

    match count {
        0 | 1 => vec![Slot {
            center: Vec2::ZERO,
            half: Vec2::splat(h),
        }],
        2 => {
            let wa = full * ratio - gap_half;
            let wb = full - wa - SLOT_GAP;
            let ca = -h + wa * 0.5;
            let cb = h - wb * 0.5;
            if along_x {
                vec![
                    Slot {
                        center: Vec2::new(ca, 0.0),
                        half: Vec2::new(wa * 0.5, h),
                    },
                    Slot {
                        center: Vec2::new(cb, 0.0),
                        half: Vec2::new(wb * 0.5, h),
                    },
                ]
            } else {
                vec![
                    Slot {
                        center: Vec2::new(0.0, ca),
                        half: Vec2::new(h, wa * 0.5),
                    },
                    Slot {
                        center: Vec2::new(0.0, cb),
                        half: Vec2::new(h, wb * 0.5),
                    },
                ]
            }
        }
        _ => {
            // One full-depth slot beside a column of two half-depth slots.
            let wa = full * ratio - gap_half;
            let wb = full - wa - SLOT_GAP;
            let ca = -h + wa * 0.5;
            let cb = h - wb * 0.5;
            let half_depth = (full - SLOT_GAP) * 0.25;
            let offset = half_depth + gap_half;
            if along_x {
                vec![
                    Slot {
                        center: Vec2::new(ca, 0.0),
                        half: Vec2::new(wa * 0.5, h),
                    },
                    Slot {
                        center: Vec2::new(cb, offset),
                        half: Vec2::new(wb * 0.5, half_depth),
                    },
                    Slot {
                        center: Vec2::new(cb, -offset),
                        half: Vec2::new(wb * 0.5, half_depth),
                    },
                ]
            } else {
                vec![
                    Slot {
                        center: Vec2::new(0.0, ca),
                        half: Vec2::new(h, wa * 0.5),
                    },
                    Slot {
                        center: Vec2::new(offset, cb),
                        half: Vec2::new(half_depth, wb * 0.5),
                    },
                    Slot {
                        center: Vec2::new(-offset, cb),
                        half: Vec2::new(half_depth, wb * 0.5),
                    },
                ]
            }
        }
    }
}

/// A building footprint that fits inside `half` with room to spare, between
/// [`MIN_FOOT`] and [`MAX_FOOT`] on each side.
fn footprint_within(half: Vec2, rng: &mut Rng) -> Vec2 {
    let max = Vec2::new(
        (half.x * 2.0 - MIN_INSET * 2.0).clamp(MIN_FOOT, MAX_FOOT),
        (half.y * 2.0 - MIN_INSET * 2.0).clamp(MIN_FOOT, MAX_FOOT),
    );
    Vec2::new(rng.range(MIN_FOOT, max.x), rng.range(MIN_FOOT, max.y))
}

/// Building height: taller towards the middle of the city, 10..55 m.
fn height_for(pos: Vec2, rng: &mut Rng) -> f32 {
    let centrality = 1.0 - (pos.length() / CITY_HALF).clamp(0.0, 1.0);
    (rng.range(10.0, 26.0) + centrality * rng.range(4.0, 28.0)).min(55.0)
}

/// True when `along` is inside a crossroads, where lane dashes are left out.
fn near_cross_street(along: f32) -> bool {
    (0..=GRID).any(|i| (along - road_line(i)).abs() < ROAD_W * 0.5 + 2.5)
}

/// Adds `part` to a merged mesh, starting the merge off with the first part.
fn merge_part(merged: &mut Option<Mesh>, part: Mesh) {
    if let Some(mesh) = merged.as_mut() {
        // All parts come from the same primitives, so the merge cannot fail.
        let _ = mesh.merge(&part);
    } else {
        *merged = Some(part);
    }
}

/// Appends one dash, baked into the merged mesh, to `merged`.
fn merge_dash(merged: &mut Option<Mesh>, base: &Mesh, at: Vec3) {
    let mut dash = base.clone();
    dash.translate_by(at);
    merge_part(merged, dash);
}

/// One mesh holding every centre-line dash on the road grid.
fn lane_markings_mesh() -> Mesh {
    let along_z = Mesh::from(Cuboid::new(0.18, 0.02, DASH_LEN));
    let along_x = Mesh::from(Cuboid::new(DASH_LEN, 0.02, 0.18));
    let mut merged: Option<Mesh> = None;

    for i in 0..=GRID {
        let line = road_line(i);

        // North-south road: dashes run along Z.
        let mut z = -CITY_HALF + DASH_STEP * 0.5;
        while z < CITY_HALF {
            if !near_cross_street(z) {
                merge_dash(&mut merged, &along_z, Vec3::new(line, DASH_Y, z));
            }
            z += DASH_STEP;
        }

        // East-west road: dashes run along X.
        let mut x = -CITY_HALF + DASH_STEP * 0.5;
        while x < CITY_HALF {
            if !near_cross_street(x) {
                merge_dash(&mut merged, &along_x, Vec3::new(x, DASH_Y, line));
            }
            x += DASH_STEP;
        }
    }

    merged.unwrap_or_else(|| Mesh::from(Cuboid::new(0.18, 0.02, DASH_LEN)))
}

/// A palm crown: `leaves` thin boxes fanned around the top of the trunk and
/// drooping by `droop` radians, merged into one mesh.
fn palm_crown_mesh(leaves: u32, droop: f32) -> Mesh {
    let mut crown: Option<Mesh> = None;

    for i in 0..leaves {
        let f = i as f32;
        let yaw = TAU * f / leaves as f32 + 0.4 * f.sin();
        let length = 2.8 + 0.7 * (f * 2.1).sin().abs();
        // Every third frond stands up instead of drooping.
        let lift = if i % 3 == 0 { 0.85 } else { 0.0 };
        let rotation = Quat::from_rotation_y(yaw) * Quat::from_rotation_x(droop - lift);
        let offset = rotation * Vec3::new(0.0, 0.12, length * 0.5);
        let leaf = Mesh::from(Cuboid::new(0.55, 0.07, length))
            .transformed_by(Transform::from_translation(offset).with_rotation(rotation));

        merge_part(&mut crown, leaf);
    }

    crown.unwrap_or_else(|| Mesh::from(Cuboid::new(0.55, 0.07, 2.8)))
}

/// One of the four corners of block `(gx, gz)`; `sx`/`sz` are -1 or 1.
fn block_corner(gx: i32, gz: i32, sx: f32, sz: f32) -> Vec2 {
    let centre = Vec2::new(road_line(gx) + CELL * 0.5, road_line(gz) + CELL * 0.5);
    centre + Vec2::new(sx, sz) * (BLOCK * 0.5 - PALM_CORNER_INSET)
}

/// Window columns and rows for a facade `width` wide and `height` tall. The
/// grid never runs past the facade edges or up through the roof.
fn facade_grid(width: f32, height: f32) -> (u32, u32) {
    let columns = ((width / 3.1).floor() as u32).clamp(1, 12);
    let usable = height - BASE_H - 2.2;
    let rows = if usable < WINDOW_PITCH * 0.5 {
        1
    } else {
        ((usable / WINDOW_PITCH).floor() as u32).clamp(1, 11)
    };
    (columns, rows)
}

/// Tiny deterministic PRNG, so the town looks the same on every run.
struct Rng(u64);

impl Rng {
    fn seed(seed: u64) -> Self {
        Self(seed ^ 0x9E37_79B9_7F4A_7C15)
    }

    /// Uniform value in `0..1`.
    fn next_f32(&mut self) -> f32 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 40) as f32) / 16_777_216.0
    }

    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next_f32()
    }

    /// Uniform integer in `0..n`.
    fn below(&mut self, n: u32) -> u32 {
        if n == 0 {
            return 0;
        }
        ((self.next_f32() * n as f32) as u32).min(n - 1)
    }

    fn chance(&mut self, p: f32) -> bool {
        self.next_f32() < p
    }

    fn coin(&mut self) -> bool {
        self.next_f32() < 0.5
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sun_rises_at_six_sets_at_nineteen_and_hides_at_night() {
        assert!(sun_elevation(SUNRISE).abs() < 1e-3);
        assert!(sun_elevation(SUNSET).abs() < 1e-3);
        assert!(sun_elevation(12.0) > 0.9);
        assert!(sun_elevation(0.0) < -0.3);

        assert!((sun_direction(12.0).length() - 1.0).abs() < 1e-4);
        assert!(sun_direction(12.0).y > 0.8);
        assert!(sun_direction(23.0).y < -0.2);
        // Continuous through sunset.
        assert!(sun_elevation(SUNSET + 0.01).abs() < 0.01);

        assert_eq!(sun_illuminance(23.0), 0.0);
        assert!(sun_illuminance(12.0) > 15_000.0);
        // Light is warm at the horizon and pale overhead.
        let dusk = sun_rgb(18.8);
        let noon = sun_rgb(12.0);
        assert!(dusk[0] > dusk[2]);
        assert!(noon[2] > 0.8);
    }

    #[test]
    fn sky_is_blue_by_day_warm_at_dusk_and_navy_at_night() {
        let noon = sky_rgb(12.0);
        assert!(noon[2] > noon[0] && noon[2] > noon[1]);

        let dusk = sky_rgb(18.5);
        assert!(dusk[0] > dusk[2], "sunset should be warm: {dusk:?}");

        let night = sky_rgb(23.5);
        let brightest = night.iter().copied().fold(0.0, f32::max);
        assert!(brightest < 0.2, "night should be dark: {night:?}");

        // No jump across midnight.
        let late = sky_rgb(23.99);
        let early = sky_rgb(0.01);
        assert!((late[2] - early[2]).abs() < 0.05);
    }

    #[test]
    fn ambient_is_bright_by_day_and_dim_at_night() {
        let (day, day_brightness) = ambient_rgb(12.0);
        assert!(day_brightness > 600.0);
        assert!(day[2] > day[0]);

        let (night, night_brightness) = ambient_rgb(2.0);
        assert!(night_brightness < 130.0);
        assert!(night_brightness > 60.0, "night should not be pitch black");
        assert!(night[2] > night[0]);

        let (dusk, _) = ambient_rgb(18.8);
        assert!(dusk[0] > dusk[2], "twilight fill should be warm: {dusk:?}");
    }

    #[test]
    fn lamps_switch_on_around_dusk_and_dawn() {
        assert!(lamps_on(3.0));
        assert!(lamps_on(6.2));
        assert!(!lamps_on(7.0));
        assert!(!lamps_on(12.0));
        assert!(!lamps_on(18.9));
        assert!(lamps_on(19.2));
        assert!(lamps_on(23.0));
    }

    #[test]
    fn block_slots_stay_inside_the_block_and_never_overlap() {
        for count in 1..=3u32 {
            for along_x in [true, false] {
                for ratio in [0.4, 0.5, 0.6] {
                    let slots = block_slots(count, along_x, ratio);
                    assert_eq!(slots.len() as u32, count);

                    for s in &slots {
                        assert!(s.center.x - s.half.x >= -INTERIOR_HALF - 1e-3);
                        assert!(s.center.x + s.half.x <= INTERIOR_HALF + 1e-3);
                        assert!(s.center.y - s.half.y >= -INTERIOR_HALF - 1e-3);
                        assert!(s.center.y + s.half.y <= INTERIOR_HALF + 1e-3);
                    }

                    for (i, a) in slots.iter().enumerate() {
                        for b in slots.iter().skip(i + 1) {
                            let overlap_x =
                                (a.center.x - b.center.x).abs() < a.half.x + b.half.x - 1e-3;
                            let overlap_y =
                                (a.center.y - b.center.y).abs() < a.half.y + b.half.y - 1e-3;
                            assert!(
                                !(overlap_x && overlap_y),
                                "slots {a:?} and {b:?} overlap (count {count}, along_x {along_x})"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn window_grids_fit_on_the_facade() {
        for width in [MIN_FOOT, 30.0, MAX_FOOT] {
            for height in [10.0, 24.0, 55.0] {
                let (columns, rows) = facade_grid(width, height);
                assert!((1..=12).contains(&columns));
                assert!((1..=11).contains(&rows));
                assert!(width / columns as f32 >= 1.5, "panes must not overlap");

                let bottom = PAD_H + BASE_H + 1.5 - WINDOW_H * 0.5;
                assert!(
                    bottom > PAD_H + BASE_H,
                    "windows {width}x{height} hit the plinth"
                );

                let top = PAD_H + BASE_H + 1.5 + (rows - 1) as f32 * WINDOW_PITCH + WINDOW_H * 0.5;
                assert!(top < height, "windows {width}x{height} reach past the roof");
            }
        }
    }

    #[test]
    fn corner_palms_clear_the_player_spawn() {
        let spawn = Vec2::new(PLAYER_SPAWN.x, PLAYER_SPAWN.z);
        for gx in 0..GRID {
            for gz in 0..GRID {
                for sx in [-1.0, 1.0] {
                    for sz in [-1.0, 1.0] {
                        let p = block_corner(gx, gz, sx, sz);
                        assert!(
                            p.distance(spawn) > 4.0,
                            "corner palm at {p:?} crowds the player spawn"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn surfaces_stay_below_the_actors_feet() {
        // The player and the cars stand on y = 0; the road and pavement tops
        // must stay within a few centimetres of it.
        assert!(ROAD_H <= 0.03);
        assert!(PAD_H <= 0.05);
        assert!(SAND_Y <= 0.03);
        assert!(PAD_H > ROAD_H);
        assert!(DASH_Y > ROAD_H);
    }

    #[test]
    fn footprints_fit_their_slot() {
        let mut rng = Rng::seed(7);
        for half in [
            Vec2::splat(INTERIOR_HALF),
            Vec2::new(10.7, INTERIOR_HALF),
            Vec2::new(INTERIOR_HALF, 13.5),
        ] {
            for _ in 0..100 {
                let f = footprint_within(half, &mut rng);
                assert!(f.x >= MIN_FOOT - 1e-3 && f.y >= MIN_FOOT - 1e-3);
                assert!(f.x <= MAX_FOOT + 1e-3 && f.y <= MAX_FOOT + 1e-3);
                assert!(f.x <= half.x * 2.0 + 1e-3 && f.y <= half.y * 2.0 + 1e-3);
            }
        }
    }
}
