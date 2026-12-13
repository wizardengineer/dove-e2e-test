# bodycam-cpp

## Built by dove in one prompt

This game was written by the agents of [dove](https://github.com/doveide/dove) (main at 438b3d1) during a
stress round ([doveide/dove#335](https://github.com/doveide/dove/issues/335)): one prompt, **Always allow**, every
agent role on Venice `deepseek-v4-1-flash-1017`. Orchestration: a task on a new branch in its own worktree, merged into main (C++17 + raylib). dove's merge committed the agent's build/ folder (#353); it's removed from this history.

<img src="docs/gameplay.gif" width="720" alt="Gameplay">

The prompt:

> Build a Bodycam-style realistic first-person shooter in C++17 with raylib (fetch it with CMake FetchContent): a body-camera look as a post-process shader (fisheye distortion, chromatic aberration, film grain, vignette, a timestamp and 'AXON BODY 4' overlay, head bob and sway), a small warehouse level with crates and corridors, WASD + mouse look, lean with Q/E, a rifle with recoil, muzzle flash, reload and ammo count, and enemy bots that patrol and shoot back. Use the team if it helps. cmake -B build && cmake --build build must succeed and the game must start.

Nothing here was edited by hand except this section and `.gitignore` entries for build output.
