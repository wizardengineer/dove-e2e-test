mod core;
mod hud;
mod player;
mod traffic;
mod world;

use bevy::prelude::*;

fn main() {
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Vice City — Rust / Bevy".into(),
                ..default()
            }),
            ..default()
        }))
        .insert_resource(ClearColor(Color::srgb(0.48, 0.76, 0.98)))
        .add_plugins((
            world::WorldPlugin,
            player::PlayerPlugin,
            traffic::TrafficPlugin,
            hud::HudPlugin,
        ))
        .run();
}
