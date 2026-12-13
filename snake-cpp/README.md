# snake-cpp

## Built by dove in one prompt

This game was written by the agents of [dove](https://github.com/doveide/dove) (main at 438b3d1) during a
stress round ([doveide/dove#335](https://github.com/doveide/dove/issues/335)): one prompt, **Always allow**, every
agent role on Venice `deepseek-v4-1-flash-1017`. Orchestration: the lead alone, C++17 + SDL3.

<img src="docs/gameplay.gif" width="720" alt="Gameplay">

The prompt:

> Build a polished Snake game in C++17 with SDL3 (installed with Homebrew under /opt/homebrew): smooth movement, a wall-wrap toggle, speed levels, a high score saved to a file, sound effects, and a pause menu, with a CMakeLists.txt. cmake -B build && cmake --build build must succeed and the game must start.

Nothing here was edited by hand except this section and `.gitignore` entries for build output.
