# minecraft-rs

A small Minecraft-style voxel sandbox built from scratch in Rust with wgpu and winit.

Infinite procedural terrain (noise hills, mountains, oceans, beaches, caves and trees), 16x16 chunks
streamed on background threads, face-culled chunk meshing, a procedurally generated block texture
array, first-person physics with collision, block breaking/placing with a 9-slot hotbar and a
day/night cycle with distance fog.

```sh
cargo run --release
```

## Controls

| Input | Action |
| --- | --- |
| W A S D | Move |
| Space | Jump (swim up in water) |
| Shift | Sprint (descend while flying) |
| F | Toggle flying |
| Mouse | Look |
| Left click | Break block |
| Right click | Place selected block |
| 1 - 9 / scroll wheel | Select hotbar slot |
| Esc | Release mouse, or quit when released |

## Built by dove in one prompt

This game was written by the agents of [dove](https://github.com/doveide/dove) (main at 438b3d1) during a
stress round ([doveide/dove#335](https://github.com/doveide/dove/issues/335)): one prompt, **Always allow**, every
agent role on Venice `deepseek-v4-1-flash-1017`. Orchestration: the lead alone (Rust + wgpu + winit).

<img src="docs/gameplay.gif" width="720" alt="Gameplay">

The prompt:

> Build a Minecraft clone in Rust with wgpu and winit: infinite procedurally generated voxel terrain in 16x16 chunks (noise hills, water, sand, trees, caves), greedy or face-culled chunk meshing, a texture atlas, first-person controls with mouse capture, jumping, gravity and collision, block breaking and placing with a 9-slot hotbar, and simple day/night lighting. Do it all yourself, no team. cargo run --release must start it.

Nothing here was edited by hand except this section and `.gitignore` entries for build output.
