//! HUD: minimap, wanted stars, speedometer, clock and control hints.
//!
//! Interface contract for the HUD worker:
//! - keep `HudPlugin` public with this name;
//! - read `Wanted`, `TimeOfDay`, `Driving`, `Vehicle`, `Player`, `PlayerCar`,
//!   `TrafficCar` from `core` only; draw the city grid from constants;
//! - never edit other modules' files, `core.rs`, `main.rs` or `Cargo.toml`.
//!
//! Everything is drawn with Bevy UI nodes and the built-in default font, so all
//! text is ASCII. Nodes are spawned once in `Startup`; the update systems only
//! move existing nodes, swap background colours or rewrite text components.

use bevy::prelude::*;

use crate::core::*;

// ---------------------------------------------------------------------------
// Layout constants (pixels)
// ---------------------------------------------------------------------------

/// Side length of the minimap panel.
const PANEL_PX: f32 = 190.0;
/// Inner drawing area of the minimap (panel minus its 1 px border).
const MAP_PX: f32 = PANEL_PX - 2.0;
/// Screen margin used by every HUD corner element.
const MARGIN: f32 = 16.0;
/// How many traffic cars the minimap can show at once.
const TRAFFIC_MARKERS: usize = 24;
/// Size of the player / hero car marker dot.
const PLAYER_MARKER_PX: f32 = 9.0;
/// Size of a traffic car marker.
const TRAFFIC_MARKER_PX: f32 = 5.0;

/// The hero car's body half extents, mirroring `CAR_HALF_WID` / `CAR_HALF_LEN`
/// in `player.rs` so the entry prompt uses the same oriented body.
const HERO_HALF_WID: f32 = 0.95;
const HERO_HALF_LEN: f32 = 2.1;

// ---------------------------------------------------------------------------
// Palette
// ---------------------------------------------------------------------------

fn col_land() -> Color {
    Color::srgb(0.13, 0.17, 0.14)
}
fn col_sea() -> Color {
    Color::srgb(0.08, 0.27, 0.46)
}
fn col_sand() -> Color {
    Color::srgb(0.76, 0.68, 0.45)
}
fn col_city() -> Color {
    Color::srgb(0.15, 0.15, 0.18)
}
fn col_block_a() -> Color {
    Color::srgb(0.21, 0.21, 0.25)
}
fn col_block_b() -> Color {
    Color::srgb(0.26, 0.26, 0.30)
}
fn col_road() -> Color {
    Color::srgba(0.62, 0.64, 0.68, 0.85)
}
fn col_player_marker() -> Color {
    Color::srgb(1.0, 1.0, 1.0)
}
fn col_hero_marker() -> Color {
    Color::srgb(0.25, 0.95, 1.0)
}
fn col_traffic_a() -> Color {
    Color::srgb(0.95, 0.25, 0.22)
}
fn col_traffic_b() -> Color {
    Color::srgb(1.0, 0.60, 0.15)
}
fn col_pip_empty() -> Color {
    Color::srgba(0.10, 0.10, 0.12, 0.9)
}
fn col_accent() -> Color {
    Color::srgb(1.0, 0.80, 0.25)
}
fn col_panel() -> Color {
    Color::srgba(0.03, 0.04, 0.06, 0.64)
}
fn col_border() -> Color {
    Color::srgba(0.85, 0.90, 0.96, 0.50)
}

// ---------------------------------------------------------------------------
// Components and cheap animation state
// ---------------------------------------------------------------------------

/// Which pool slot a minimap marker node is.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
enum MarkerKind {
    /// The on-foot character (or the driven car while driving).
    Player,
    /// The hero car, shown separately while the player is on foot.
    Hero,
    /// One of the pooled traffic markers.
    Traffic,
}

/// One of the five wanted pips, numbered from the left.
#[derive(Component)]
struct WantedPip(usize);

#[derive(Component)]
struct SpeedText;

#[derive(Component)]
struct ClockTime;

#[derive(Component)]
struct ClockPhase;

#[derive(Component)]
struct PromptRoot;

#[derive(Component)]
struct PromptText;

/// HUD-only animation state: flash remaining and the level it last saw.
#[derive(Resource, Default)]
struct HudFx {
    flash: f32,
    last_level: u32,
}

pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HudFx>()
            .add_systems(Startup, setup_hud)
            .add_systems(
                Update,
                (
                    update_minimap_markers,
                    update_wanted_display,
                    update_speedometer,
                    update_clock_time,
                    update_clock_phase,
                    update_context_prompt,
                ),
            );
    }
}

// ---------------------------------------------------------------------------
// World -> minimap mapping
// ---------------------------------------------------------------------------

/// Pixels per world metre on a minimap of `size` pixels.
fn map_scale(size: f32) -> f32 {
    size / (2.0 * MAP_EXTENT)
}

/// Map a world XZ position into minimap pixels. North (-Z) is up, +Z (the
/// beach and sea) is down. Positions outside the mapped extent are clamped so
/// markers never leave the panel.
fn world_to_map(x: f32, z: f32, size: f32) -> Vec2 {
    let scale = map_scale(size);
    Vec2::new(
        ((x + MAP_EXTENT) * scale).clamp(0.0, size),
        ((z + MAP_EXTENT) * scale).clamp(0.0, size),
    )
}

/// Minimap x pixel for a world x.
fn map_x(x: f32) -> f32 {
    world_to_map(x, 0.0, MAP_PX).x
}

/// Minimap y pixel for a world z.
fn map_y(z: f32) -> f32 {
    world_to_map(0.0, z, MAP_PX).y
}

/// Length in minimap pixels for a world length in metres.
fn map_len(metres: f32) -> f32 {
    metres * map_scale(MAP_PX)
}

/// ASCII time-of-day word for the clock, from `TimeOfDay::hours`.
fn phase_word(hours: f32) -> &'static str {
    let h = hours.rem_euclid(24.0);
    if (5.0..7.5).contains(&h) {
        "DAWN"
    } else if (7.5..17.5).contains(&h) {
        "DAY"
    } else if (17.5..20.0).contains(&h) {
        "DUSK"
    } else {
        "NIGHT"
    }
}

/// Speed in km/h, zero padded to three digits.
fn speed_label(speed_mps: f32) -> String {
    let kmh = (speed_mps.abs() * 3.6).round().clamp(0.0, 999.0) as u32;
    format!("{kmh:03} km/h")
}

/// Distance from a point to the outside of the hero car's body on the XZ plane.
///
/// This mirrors `player::car_body_gap`: `player` and `car` are world XZ points,
/// `yaw` is the car's heading with forward `(sin yaw, 0, cos yaw)`. The offset is
/// rotated into the car's local frame (local x across the width, local y along
/// the length), clamped to the body rectangle and measured back to the point.
fn car_body_gap(player: Vec2, car: Vec2, yaw: f32) -> f32 {
    let (sin, cos) = yaw.sin_cos();
    let offset = player - car;
    let local = Vec2::new(
        offset.x * cos - offset.y * sin,
        offset.x * sin + offset.y * cos,
    );
    let clamped = local.clamp(
        Vec2::new(-HERO_HALF_WID, -HERO_HALF_LEN),
        Vec2::new(HERO_HALF_WID, HERO_HALF_LEN),
    );
    local.distance(clamped)
}

// ---------------------------------------------------------------------------
// Spawning
// ---------------------------------------------------------------------------

/// An absolutely positioned rectangle inside the nearest ancestor node.
fn rect(x: f32, y: f32, w: f32, h: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: Val::Px(x),
        top: Val::Px(y),
        width: Val::Px(w.max(0.0)),
        height: Val::Px(h.max(0.0)),
        ..default()
    }
}

fn setup_hud(mut commands: Commands) {
    spawn_minimap(&mut commands);
    spawn_wanted(&mut commands);
    spawn_clock(&mut commands);
    spawn_speedometer(&mut commands);
    spawn_controls(&mut commands);
    spawn_prompt(&mut commands);
}

fn spawn_minimap(commands: &mut Commands) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(MARGIN),
                right: Val::Px(MARGIN),
                width: Val::Px(PANEL_PX),
                height: Val::Px(PANEL_PX),
                border: UiRect::all(Val::Px(1.0)),
                overflow: Overflow::clip(),
                ..default()
            },
            BackgroundColor(col_land()),
            BorderColor(col_border()),
            BorderRadius::all(Val::Px(10.0)),
            ZIndex(50),
        ))
        .with_children(|map| {
            // Sea and beach south of the city.
            let sea_top = map_y(WATER_START_Z);
            map.spawn((
                rect(0.0, sea_top, MAP_PX, MAP_PX - sea_top),
                BackgroundColor(col_sea()),
            ));
            let beach_top = map_y(BEACH_START_Z);
            map.spawn((
                rect(0.0, beach_top, MAP_PX, sea_top - beach_top),
                BackgroundColor(col_sand()),
            ));

            // City footprint under the blocks and roads.
            let city_edge = CITY_HALF + ROAD_W * 0.5;
            let city_px = map_len(city_edge * 2.0);
            map.spawn((
                rect(map_x(-city_edge), map_y(-city_edge), city_px, city_px),
                BackgroundColor(col_city()),
            ));

            // City blocks, alternating shades so the grid reads clearly.
            for i in 0..GRID {
                for j in 0..GRID {
                    let cx = (road_line(i) + road_line(i + 1)) * 0.5;
                    let cz = (road_line(j) + road_line(j + 1)) * 0.5;
                    let side = map_len(BLOCK);
                    let shade = if (i + j) % 2 == 0 {
                        col_block_a()
                    } else {
                        col_block_b()
                    };
                    map.spawn((
                        rect(map_x(cx) - side * 0.5, map_y(cz) - side * 0.5, side, side),
                        BackgroundColor(shade),
                    ));
                }
            }

            // The 7x7 road grid.
            let road_px = map_len(ROAD_W).max(1.5);
            for i in 0..=GRID {
                let line = road_line(i);
                map.spawn((
                    rect(
                        map_x(line) - road_px * 0.5,
                        map_y(-city_edge),
                        road_px,
                        city_px,
                    ),
                    BackgroundColor(col_road()),
                ));
                map.spawn((
                    rect(
                        map_x(-city_edge),
                        map_y(line) - road_px * 0.5,
                        city_px,
                        road_px,
                    ),
                    BackgroundColor(col_road()),
                ));
            }

            // North marker.
            map.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(MAP_PX * 0.5 - 4.0),
                    top: Val::Px(3.0),
                    ..default()
                },
                Text::new("N"),
                TextFont {
                    font_size: 11.0,
                    ..default()
                },
                TextColor(Color::srgba(1.0, 1.0, 1.0, 0.9)),
            ));

            // Player and hero car markers.
            for kind in [MarkerKind::Player, MarkerKind::Hero] {
                map.spawn((
                    rect(0.0, 0.0, PLAYER_MARKER_PX, PLAYER_MARKER_PX),
                    BackgroundColor(match kind {
                        MarkerKind::Hero => col_hero_marker(),
                        _ => col_player_marker(),
                    }),
                    BorderRadius::all(Val::Px(PLAYER_MARKER_PX * 0.5)),
                    ZIndex(10),
                    kind,
                ));
            }

            // Pooled traffic markers, hidden until a traffic car needs one.
            for _ in 0..TRAFFIC_MARKERS {
                let mut node = rect(0.0, 0.0, TRAFFIC_MARKER_PX, TRAFFIC_MARKER_PX);
                node.display = Display::None;
                map.spawn((
                    node,
                    BackgroundColor(col_traffic_a()),
                    BorderRadius::all(Val::Px(1.0)),
                    ZIndex(10),
                    MarkerKind::Traffic,
                ));
            }
        });
}

fn spawn_wanted(commands: &mut Commands) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(MARGIN + PANEL_PX + 8.0),
                right: Val::Px(MARGIN),
                width: Val::Px(PANEL_PX),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: Val::Px(6.0),
                padding: UiRect::all(Val::Px(6.0)),
                border: UiRect::all(Val::Px(1.0)),
                ..default()
            },
            BackgroundColor(col_panel()),
            BorderColor(col_border()),
            BorderRadius::all(Val::Px(8.0)),
            ZIndex(50),
        ))
        .with_children(|panel| {
            panel.spawn((
                Text::new("WANTED"),
                TextFont {
                    font_size: 13.0,
                    ..default()
                },
                TextColor(Color::srgba(0.96, 0.93, 0.86, 0.95)),
            ));
            panel
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(5.0),
                    ..default()
                })
                .with_children(|row| {
                    for i in 0..(Wanted::MAX as usize) {
                        row.spawn((
                            Node {
                                width: Val::Px(16.0),
                                height: Val::Px(16.0),
                                border: UiRect::all(Val::Px(1.0)),
                                ..default()
                            },
                            BackgroundColor(col_pip_empty()),
                            BorderColor(Color::srgba(1.0, 0.82, 0.35, 0.35)),
                            BorderRadius::all(Val::Px(2.0)),
                            WantedPip(i),
                        ));
                    }
                });
        });
}

fn spawn_clock(commands: &mut Commands) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(MARGIN),
                left: Val::Px(MARGIN),
                flex_direction: FlexDirection::Column,
                padding: UiRect {
                    left: Val::Px(12.0),
                    right: Val::Px(12.0),
                    top: Val::Px(8.0),
                    bottom: Val::Px(8.0),
                },
                border: UiRect::all(Val::Px(1.0)),
                ..default()
            },
            BackgroundColor(col_panel()),
            BorderColor(col_border()),
            BorderRadius::all(Val::Px(8.0)),
            ZIndex(50),
        ))
        .with_children(|panel| {
            panel.spawn((
                Text::new("16:30"),
                TextFont {
                    font_size: 24.0,
                    ..default()
                },
                TextColor(Color::srgb(0.96, 0.97, 1.0)),
                ClockTime,
            ));
            panel.spawn((
                Text::new("DAY"),
                TextFont {
                    font_size: 11.0,
                    ..default()
                },
                TextColor(col_accent()),
                ClockPhase,
            ));
        });
}

fn spawn_speedometer(commands: &mut Commands) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                bottom: Val::Px(MARGIN),
                right: Val::Px(MARGIN),
                width: Val::Px(148.0),
                height: Val::Px(148.0),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                border: UiRect::all(Val::Px(2.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.02, 0.03, 0.05, 0.72)),
            BorderColor(Color::srgba(0.72, 0.82, 0.95, 0.35)),
            BorderRadius::all(Val::Px(74.0)),
            ZIndex(50),
        ))
        .with_children(|panel| {
            panel.spawn((
                Text::new("ON FOOT"),
                TextFont {
                    font_size: 20.0,
                    ..default()
                },
                TextColor(Color::srgb(0.95, 0.97, 1.0)),
                SpeedText,
            ));
        });
}

fn spawn_controls(commands: &mut Commands) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                bottom: Val::Px(MARGIN),
                left: Val::Px(MARGIN),
                padding: UiRect {
                    left: Val::Px(10.0),
                    right: Val::Px(10.0),
                    top: Val::Px(6.0),
                    bottom: Val::Px(6.0),
                },
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.35)),
            BorderRadius::all(Val::Px(6.0)),
            ZIndex(50),
        ))
        .with_children(|panel| {
            panel.spawn((
                Text::new("WASD move   SHIFT sprint   F enter/exit car   SPACE handbrake"),
                TextFont {
                    font_size: 12.0,
                    ..default()
                },
                TextColor(Color::srgba(0.88, 0.92, 0.97, 0.85)),
            ));
        });
}

fn spawn_prompt(commands: &mut Commands) {
    commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            bottom: Val::Px(96.0),
            left: Val::Px(0.0),
            right: Val::Px(0.0),
            justify_content: JustifyContent::Center,
            ..default()
        })
        .with_children(|row| {
            row.spawn((
                Node {
                    padding: UiRect {
                        left: Val::Px(14.0),
                        right: Val::Px(14.0),
                        top: Val::Px(8.0),
                        bottom: Val::Px(8.0),
                    },
                    border: UiRect::all(Val::Px(1.0)),
                    display: Display::None,
                    ..default()
                },
                BackgroundColor(Color::srgba(0.03, 0.04, 0.06, 0.72)),
                BorderColor(col_accent()),
                BorderRadius::all(Val::Px(8.0)),
                ZIndex(50),
                PromptRoot,
            ))
            .with_children(|panel| {
                panel.spawn((
                    Text::new("[F] ENTER CAR"),
                    TextFont {
                        font_size: 16.0,
                        ..default()
                    },
                    TextColor(col_accent()),
                    PromptText,
                ));
            });
        });
}

// ---------------------------------------------------------------------------
// Update systems
// ---------------------------------------------------------------------------

/// Move the pooled minimap markers to their world positions every frame.
fn update_minimap_markers(
    driving: Option<Res<Driving>>,
    player: Query<&Transform, (With<Player>, Without<PlayerCar>, Without<TrafficCar>)>,
    hero: Query<&Transform, (With<PlayerCar>, Without<TrafficCar>)>,
    traffic: Query<&Transform, With<TrafficCar>>,
    mut markers: Query<(&MarkerKind, &mut Node, &mut BackgroundColor)>,
) {
    let player_pos = player.iter().next().map(|t| t.translation);
    let hero_pos = hero.iter().next().map(|t| t.translation);
    let in_car = driving.map(|d| d.vehicle.is_some()).unwrap_or(false);

    let mut traffic_iter = traffic.iter();
    let mut traffic_index: usize = 0;

    for (kind, mut node, mut bg) in &mut markers {
        let (pos, size, color) = match *kind {
            MarkerKind::Player => {
                let pos = if in_car { hero_pos } else { player_pos };
                (pos, PLAYER_MARKER_PX, col_player_marker())
            }
            MarkerKind::Hero => {
                // While driving, the player marker already sits on the car.
                let pos = if in_car { None } else { hero_pos };
                (pos, PLAYER_MARKER_PX, col_hero_marker())
            }
            MarkerKind::Traffic => {
                let pos = traffic_iter.next().map(|t| t.translation);
                let color = if traffic_index % 2 == 0 {
                    col_traffic_a()
                } else {
                    col_traffic_b()
                };
                traffic_index += 1;
                (pos, TRAFFIC_MARKER_PX, color)
            }
        };

        match pos {
            Some(p) => {
                if matches!(node.display, Display::None) {
                    node.display = Display::Flex;
                }
                let m = world_to_map(p.x, p.z, MAP_PX);
                node.left = Val::Px(m.x - size * 0.5);
                node.top = Val::Px(m.y - size * 0.5);
                bg.0 = color;
            }
            None => {
                if !matches!(node.display, Display::None) {
                    node.display = Display::None;
                }
            }
        }
    }
}

/// Colour the wanted pips from `Wanted`, flashing them when a star is added.
fn update_wanted_display(
    time: Res<Time>,
    wanted: Option<Res<Wanted>>,
    mut fx: ResMut<HudFx>,
    mut pips: Query<(&WantedPip, &mut BackgroundColor)>,
) {
    let level = wanted.as_ref().map(|w| w.level).unwrap_or(0);
    let heat = wanted.as_ref().map(|w| w.heat).unwrap_or(0.0);

    let dt = time.delta_secs();
    if level > fx.last_level {
        fx.flash = 1.0;
    }
    fx.last_level = level;
    fx.flash = (fx.flash - dt * 2.2).max(0.0);

    // Stars dim as the decay timer runs out, hinting at the next lost star.
    let decay = (heat / Wanted::DECAY_SECS).clamp(0.0, 1.0);
    let dim = 1.0 - 0.55 * decay;
    // A short white pulse right after a new offence.
    let pulse = if fx.flash > 0.0 {
        (fx.flash * std::f32::consts::TAU * 3.0).sin().abs()
    } else {
        0.0
    };
    let lift = 0.6 * pulse * fx.flash;

    let gold = Vec3::new(1.0, 0.78, 0.18);
    let lit = (gold * dim).lerp(Vec3::ONE, lift);

    for (pip, mut bg) in &mut pips {
        bg.0 = if (pip.0 as u32) < level {
            Color::srgb(
                lit.x.clamp(0.0, 1.0),
                lit.y.clamp(0.0, 1.0),
                lit.z.clamp(0.0, 1.0),
            )
        } else {
            col_pip_empty()
        };
    }
}

/// Show the driven car's speed, or `ON FOOT`.
fn update_speedometer(
    driving: Option<Res<Driving>>,
    vehicles: Query<&Vehicle>,
    mut text: Query<&mut Text, With<SpeedText>>,
) {
    let label = driving
        .as_ref()
        .and_then(|d| d.vehicle)
        .and_then(|e| vehicles.get(e).ok())
        .map(|v| speed_label(v.speed))
        .unwrap_or_else(|| "ON FOOT".to_string());

    for mut t in &mut text {
        if t.0 != label {
            *t = Text::new(label.clone());
        }
    }
}

fn update_clock_time(tod: Option<Res<TimeOfDay>>, mut text: Query<&mut Text, With<ClockTime>>) {
    let Some(tod) = tod else {
        return;
    };
    let clock = tod.clock_string();
    if let Some(mut t) = text.iter_mut().next() {
        if t.0 != clock {
            *t = Text::new(clock);
        }
    }
}

fn update_clock_phase(tod: Option<Res<TimeOfDay>>, mut text: Query<&mut Text, With<ClockPhase>>) {
    let Some(tod) = tod else {
        return;
    };
    let phase = phase_word(tod.hours);
    if let Some(mut t) = text.iter_mut().next() {
        if t.0 != phase {
            *t = Text::new(phase);
        }
    }
}

/// `[F] ENTER CAR` next to the hero car, `[F] EXIT CAR` while driving.
fn update_context_prompt(
    driving: Option<Res<Driving>>,
    player: Query<&Transform, (With<Player>, Without<PlayerCar>)>,
    hero: Query<(&Transform, Option<&Vehicle>), With<PlayerCar>>,
    mut root: Query<&mut Node, With<PromptRoot>>,
    mut text: Query<&mut Text, With<PromptText>>,
) {
    let in_car = driving.map(|d| d.vehicle.is_some()).unwrap_or(false);
    let prompt = if in_car {
        Some("[F] EXIT CAR")
    } else {
        let p = player.iter().next().map(|t| t.translation);
        match (p, hero.iter().next()) {
            (Some(p), Some((t, vehicle))) => {
                let player_xz = Vec2::new(p.x, p.z);
                let car_xz = Vec2::new(t.translation.x, t.translation.z);
                // Same oriented-body gap player.rs uses to accept the entry.
                let gap = match vehicle {
                    Some(v) => car_body_gap(player_xz, car_xz, v.yaw),
                    None => player_xz.distance(car_xz),
                };
                if gap < ENTER_RADIUS {
                    Some("[F] ENTER CAR")
                } else {
                    None
                }
            }
            _ => None,
        }
    };

    for mut node in &mut root {
        let shown = matches!(node.display, Display::None);
        if prompt.is_some() && shown {
            node.display = Display::Flex;
        } else if prompt.is_none() && !shown {
            node.display = Display::None;
        }
    }

    if let Some(label) = prompt {
        for mut t in &mut text {
            if t.0 != label {
                *t = Text::new(label);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_close(actual: Vec2, expected: Vec2) {
        assert!(
            actual.abs_diff_eq(expected, 1e-3),
            "expected {expected:?}, got {actual:?}"
        );
    }

    #[test]
    fn minimap_centre_and_corners() {
        let size = 188.0;
        assert_close(world_to_map(-MAP_EXTENT, -MAP_EXTENT, size), Vec2::ZERO);
        assert_close(
            world_to_map(MAP_EXTENT, MAP_EXTENT, size),
            Vec2::splat(size),
        );
        assert_close(world_to_map(0.0, 0.0, size), Vec2::splat(size * 0.5));
        // North-east (-Z) is the top-right corner: the beach side is down.
        assert_close(
            world_to_map(MAP_EXTENT, -MAP_EXTENT, size),
            Vec2::new(size, 0.0),
        );
    }

    #[test]
    fn minimap_is_linear_and_clamped() {
        let size = 100.0;
        let p = world_to_map(MAP_EXTENT * 0.5, -MAP_EXTENT * 0.5, size);
        assert!((p.x - 75.0).abs() < 1e-3);
        assert!((p.y - 25.0).abs() < 1e-3);
        assert_close(
            world_to_map(10_000.0, -10_000.0, size),
            Vec2::new(size, 0.0),
        );
    }

    #[test]
    fn beach_and_sea_sit_south_of_the_city() {
        assert!(map_y(CITY_HALF) < map_y(BEACH_START_Z));
        assert!(map_y(BEACH_START_Z) < map_y(WATER_START_Z));
        assert!(map_y(WATER_START_Z) < map_y(MAP_EXTENT));
        assert!((map_y(BEACH_START_Z) - map_y(WATER_START_Z)).abs() > 5.0);
    }

    #[test]
    fn phase_words_follow_the_clock() {
        assert_eq!(phase_word(6.0), "DAWN");
        assert_eq!(phase_word(12.0), "DAY");
        assert_eq!(phase_word(18.5), "DUSK");
        assert_eq!(phase_word(3.0), "NIGHT");
        assert_eq!(phase_word(23.5), "NIGHT");
        assert_eq!(phase_word(30.0), "DAWN");
    }

    #[test]
    fn car_body_gap_matches_the_entry_test() {
        // Standing beside a door: just outside the 0.95 m half width.
        let door = car_body_gap(Vec2::new(1.2, 0.0), Vec2::ZERO, 0.0);
        assert!((door - 0.25).abs() < 1e-5, "door gap was {door}");
        // The shipped spawn gap used by player.rs.
        let spawn = car_body_gap(Vec2::new(3.0, 5.0), Vec2::ZERO, 0.0);
        assert!((spawn - 3.551).abs() < 1e-2, "spawn gap was {spawn}");
        // Far in front of the bumper is well out of reach.
        let far = car_body_gap(Vec2::new(0.0, 20.0), Vec2::ZERO, 0.0);
        assert!(far >= ENTER_RADIUS, "far gap was {far}");
        // A diagonal point is farther than either single axis would be.
        let diagonal = car_body_gap(Vec2::new(3.0, 3.0), Vec2::ZERO, 0.0);
        assert!(diagonal > car_body_gap(Vec2::new(3.0, 0.0), Vec2::ZERO, 0.0));
        assert!(diagonal > car_body_gap(Vec2::new(0.0, 3.0), Vec2::ZERO, 0.0));
        // The body rotates with yaw: a quarter turn puts its length along X.
        let rotated = car_body_gap(
            Vec2::new(3.0, 0.0),
            Vec2::ZERO,
            std::f32::consts::FRAC_PI_2,
        );
        assert!((rotated - 0.9).abs() < 1e-4, "rotated gap was {rotated}");
    }

    #[test]
    fn speed_label_is_zero_padded_and_unsigned() {
        assert_eq!(speed_label(0.0), "000 km/h");
        assert_eq!(speed_label(-(25.0 / 3.6)), "025 km/h");
        assert_eq!(speed_label(250.0), "900 km/h");
        assert_eq!(speed_label(10_000.0), "999 km/h");
    }
}
