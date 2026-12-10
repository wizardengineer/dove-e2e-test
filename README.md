# skate3-cpp

## Built by dove in one prompt

This game was written by the agents of [dove](https://github.com/doveide/dove) (main at 438b3d1) during a
stress round ([doveide/dove#335](https://github.com/doveide/dove/issues/335)): one prompt, **Always allow**, every
agent role on Venice `deepseek-v4-1-flash-1017`. Orchestration: a team: lead, Park, Skater and Score workers, and a reviewer (C++17 + raylib). The first build drew the park see-through; one follow-up describing that got a 4-line fix. docs/skate3-cpp-gameplay.gif is the first build.

<img src="docs/gameplay.gif" width="720" alt="Gameplay">

The prompt:

> Build a Skate 3 style skateboarding game in C++17 with raylib (fetch it with CMake FetchContent): a 3D skatepark with ramps, rails, ledges and a bowl, a third-person skater with push, ollie, kickflip, heelflip, grind, manual and bails, flick-it style tricks on mouse drag, a combo score with multipliers, and a 2-minute session timer. Use the team: split it across workers (park and camera, skater physics and tricks, scoring and HUD) and have a reviewer check it. cmake -B build && cmake --build build must succeed and the game must start.

Nothing here was edited by hand except this section and `.gitignore` entries for build output.
