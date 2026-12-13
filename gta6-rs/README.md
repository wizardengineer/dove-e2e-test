# gta6-rs

A small Vice City-style open world in Rust and [Bevy](https://bevyengine.org) 0.16:
pastel art-deco blocks on a road grid, palm trees and a beach, a third-person
character who can get in and out of a drivable sports car, AI traffic, a wanted
level, a minimap and a full day/night cycle.

```
cargo run --release
```

`cargo run` (debug) works too; the first build takes a while because Bevy is
compiled from source. Everything is generated in code — no asset files, no
external crates beyond Bevy.

## Controls

| Key | Action |
| --- | --- |
| `W` `A` `S` `D` | Walk / drive |
| `Shift` (hold) | Sprint on foot |
| `F` | Enter or exit the car |
| `Space` | Handbrake (car) |

The camera follows from behind and shortens its boom when a wall would get in
the way.

## What is in the city

- **World** — a 6×6 grid of city blocks (84 m pitch, 14 m roads) ringed by
  beach and water. Each block gets one to three pastel buildings with merged
  window geometry that lights up after dark, neon roof bands, sidewalks and
  kerbs. The buildings carry collision boxes, as do the palms, street lamps and
  parasols, so the player and the camera cannot walk into them.
- **Player** — a low-poly figure with a walk cycle, and a hero car with arcade
  physics: ~115 km/h top speed, strong brakes, a handbrake that lets the tail
  step out, and eight collision probes around the body that keep it on the
  asphalt and out of the buildings.
- **Traffic** — 14 AI cars that drive right-hand lanes, turn at junctions on
  quarter-circle arcs, keep their distance, and brake for the player on foot.
  Their body boxes touch rather than overlap.
- **Wanted level** — five stars. Ramming a traffic car above a speed threshold
  adds heat; stars decay after 12 seconds without an offence, with an animated
  pip row and a flash on each new star.
- **HUD** — a north-up minimap drawn from the same constants as the world (road
  grid, beach, water, traffic dots, the player and the hero car), a speedometer
  in km/h, the in-game clock and phase, contextual prompts and the control
  hints.
- **Day/night** — a 15-minute day. The sun arcs across the sky with matching
  sky colour, warm twilight, street lamps and lit windows after dusk, and
  low moonlight so the skyline stays readable at night.

## Layout

| File | Contents |
| --- | --- |
| `src/main.rs` | App setup, window, plugins |
| `src/core.rs` | Shared constants (grid geometry, spawns, lanes), components (`Player`, `Vehicle`, …), resources (`Driving`, `Wanted`, `TimeOfDay`, `Obstacles`) and the collision helpers |
| `src/world.rs` | Ground, roads, blocks, buildings, props, beach, sun, sky and lamps |
| `src/player.rs` | Character, hero car physics, camera boom, enter/exit |
| `src/traffic.rs` | Lanes, junctions, AI driving, contact and wanted bookkeeping |
| `src/hud.rs` | Minimap, speedometer, clock, wanted pips, prompts |

Most of the game's numbers are pure functions in `core.rs` and `world.rs`
(`lane_offset`, `car_body_gap`, `ambient_rgb`, `sun_illuminance`, …) so they are
unit tested without a running app: `cargo test`.

## Built by dove in one prompt

This game was written by the agents of [dove](https://github.com/doveide/dove) (main at 438b3d1) during a
stress round ([doveide/dove#335](https://github.com/doveide/dove/issues/335)): one prompt, **Always allow**, every
agent role on Venice `deepseek-v4-1-flash-1017`. Orchestration: a team: lead, World, Player, Traffic and Hud workers, and a reviewer (Rust + Bevy).

<img src="docs/gameplay.gif" width="720" alt="Gameplay">

The prompt:

> Build a GTA 6 style open-world game in Rust with Bevy: a sunny Vice City-like city grid with roads, buildings, palm trees and a beach, a third-person character who walks, runs and enters/exits cars (F), drivable cars with arcade physics, AI traffic on the roads, a wanted level that rises when you hit cars, a minimap and a day/night cycle. Use the team: split it across workers (city and world, player and cars, traffic and wanted level, HUD and minimap) and have a reviewer check it. cargo run must start it.

Nothing here was edited by hand except this section and `.gitignore` entries for build output.
