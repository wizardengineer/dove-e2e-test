# rust-roguelike

A small terminal roguelike written in Rust with [crossterm]: procedurally
generated dungeons (BSP rooms joined by corridors), shadowcast field of view,
monsters with a simple chase AI, items, an inventory and save/load.

## Build and run

```sh
cargo run            # debug build
cargo run --release  # faster
```

The game writes its save to `savegame.json` in the current directory.

## Controls

| Key | Action |
| --- | --- |
| `h j k l` / arrows | move west, south, north, east |
| `y u b n` | move diagonally |
| `.` or Space | wait a turn |
| move into a monster | attack it |
| `g` | pick up what you are standing on |
| `>` | descend the stairs you are standing on |
| `i` | inventory (then `1`-`9` to use an item) |
| `S` | save |
| `?` | help |
| `Q` or `Esc` | quit |

## Layout

- `src/core.rs` — shared types: `Pos`, `Tile`, `Rect`, `Map`, `Dir`, `Command`.
- `src/dungeon.rs` — BSP room generation, corridors, stairs.
- `src/fov.rs` — recursive shadowcasting.
- `src/monsters.rs` — monster kinds, spawning and AI.
- `src/items.rs` — items, inventory, spawning.
- `src/game.rs` — game state and turn loop (headless, testable).
- `src/save.rs` — atomic JSON save/load.
- `src/render.rs` — crossterm rendering with frame diffing.
- `src/input.rs` — key mapping.
- `src/main.rs` — terminal setup, title screen and main loop.

## Built by dove in one prompt

This game was written by the agents of [dove](https://github.com/doveide/dove) (main at 438b3d1) during a
stress round ([doveide/dove#335](https://github.com/doveide/dove/issues/335)): one prompt, **Always allow**, every
agent role on Venice `deepseek-v4-1-flash-1017`. Orchestration: a team: DungeonBsp, FovMonsters, ItemsSave and TerminalUi workers, and a reviewer, while 5 other tasks ran (Rust + crossterm).

<img src="docs/gameplay.gif" width="720" alt="Gameplay">

The prompt:

> Build a terminal roguelike in Rust with crossterm: procedurally generated dungeons (BSP rooms and corridors), field of view, monsters with simple AI, items, an inventory, and save/load. Use the team.

Nothing here was edited by hand except this section and `.gitignore` entries for build output.
